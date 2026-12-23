// SPDX-License-Identifier: MIT OR Apache-2.0
//! Compositor state, the Wayland protocol handlers, and one redraw (docs/01).

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use serde_json::{Map, Value, json};
use smithay::backend::renderer::utils::on_commit_buffer_handler;
use smithay::desktop::{PopupKind, PopupManager, Space, Window};
use smithay::input::pointer::CursorImageStatus;
use smithay::input::{Seat, SeatHandler, SeatState};
use smithay::output::{Mode as OutputMode, Output, PhysicalProperties, Subpixel};
use smithay::reexports::wayland_protocols::xdg::decoration::zv1::server::zxdg_toplevel_decoration_v1::Mode as DecorationMode;
use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel;
use smithay::reexports::wayland_server::backend::{ClientData, ClientId, DisconnectReason};
use smithay::reexports::wayland_server::protocol::wl_buffer::WlBuffer;
use smithay::reexports::wayland_server::protocol::wl_output::WlOutput;
use smithay::reexports::wayland_server::protocol::wl_seat::WlSeat;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::reexports::wayland_server::{Client, DisplayHandle, Resource};
use smithay::utils::{SERIAL_COUNTER, Serial, Transform};
use smithay::wayland::buffer::BufferHandler;
use smithay::wayland::compositor::{
    CompositorClientState, CompositorHandler, CompositorState, get_parent, is_sync_subsurface,
    with_states,
};
use smithay::wayland::output::{OutputHandler, OutputManagerState};
use smithay::wayland::selection::SelectionHandler;
use smithay::wayland::selection::data_device::{
    ClientDndGrabHandler, DataDeviceHandler, DataDeviceState, ServerDndGrabHandler,
    set_data_device_focus,
};
use smithay::wayland::shell::xdg::decoration::{XdgDecorationHandler, XdgDecorationState};
use smithay::wayland::shell::xdg::{
    PopupSurface, PositionerState, ToplevelSurface, XdgPopupSurfaceData, XdgShellHandler,
    XdgShellState, XdgToplevelSurfaceData,
};
use smithay::wayland::shm::{ShmHandler, ShmState};
use smithay::{
    delegate_compositor, delegate_data_device, delegate_output, delegate_seat, delegate_shm,
    delegate_xdg_decoration, delegate_xdg_shell,
};

use inkmap::{ColorMode, Lut, Quality, Rect, Tone};

use crate::draw::Draw;
use crate::ipc::{ColorSetting, Mode};
use crate::policy::{RefreshClass, Scheduler};
use crate::present::Presenter;
use crate::screen::Screen;

/// Most commits kept in [`CommitLog`].
const COMMIT_LOG_LIMIT: usize = 100_000;

/// The areas committed to the panel and when. Used by tests and `get-state`.
#[derive(Debug, Default)]
pub struct CommitLog {
    /// Commits, oldest first.
    pub entries: Vec<(Duration, Vec<Rect>)>,
    /// Commits since the start, including ones dropped from `entries`.
    pub total: u64,
}

impl CommitLog {
    fn push(&mut self, at: Duration, rects: Vec<Rect>) {
        if self.entries.len() >= COMMIT_LOG_LIMIT {
            self.entries.drain(..COMMIT_LOG_LIMIT / 2);
        }
        self.entries.push((at, rects));
        self.total += 1;
    }
}

/// Settings changed through the control socket.
#[derive(Debug, Clone, Default)]
pub struct Settings {
    /// `set-color`.
    pub color: Option<ColorSetting>,
    /// `set-tone` for all apps.
    pub tone: Tone,
    /// `set-mode` for all apps. Used by the policy from M3.
    pub mode: Mode,
    /// Modes and tones remembered per app. Used from M3.
    pub app_modes: HashMap<String, Mode>,
    /// Tones per app. Used from M3.
    pub app_tones: HashMap<String, Tone>,
}

impl Settings {
    /// The tone the table is built for: Gray when color is off.
    pub fn effective_tone(&self) -> Tone {
        match self.color {
            Some(ColorSetting::Off) => Tone {
                mode: ColorMode::Gray,
                ..self.tone
            },
            _ => self.tone,
        }
    }
}

/// Why the compositor could not start.
#[derive(Debug)]
pub enum StateError {
    /// The keyboard map could not be created.
    Keyboard(String),
    /// Pixman failed.
    Draw(crate::draw::DrawError),
}

/// The whole compositor state, passed to every Smithay handler.
#[derive(Debug)]
pub struct Koreink {
    /// The Wayland display.
    pub dh: DisplayHandle,
    compositor: CompositorState,
    xdg_shell: XdgShellState,
    _xdg_decoration: XdgDecorationState,
    shm: ShmState,
    _output_manager: OutputManagerState,
    seat_state: SeatState<Koreink>,
    data_device: DataDeviceState,
    /// The one seat.
    pub seat: Seat<Koreink>,
    /// Windows, bottom first.
    pub space: Space<Window>,
    popups: PopupManager,
    /// The panel as a Wayland output.
    pub output: Output,
    /// Shadow, mapped and shown frames.
    pub screen: Screen,
    draw: Draw,
    presenter: Box<dyn Presenter>,
    /// Show `inkmap::simulate` of the frame instead of the frame.
    pub simulate: bool,
    scheduler: Scheduler,
    /// Clients committed since the last redraw.
    pending: bool,
    /// Map the whole shadow again at the next redraw (after a table change).
    remap: bool,
    /// Settings from the control socket.
    pub settings: Settings,
    /// Committed areas.
    pub commits: CommitLog,
    /// Set when `get-state` would answer differently; the control socket tells subscribers.
    pub state_changed: bool,
    /// A table for this tone is wanted; the event loop builds it off the main thread.
    pub table_wanted: Option<Tone>,
    /// The event loop should stop.
    pub stop: bool,
    /// Control socket clients.
    pub control: crate::control::Control,
    /// A refresh adapter that takes hints (docs/03), if one is connected.
    pub adapter: Option<crate::refresh::Link>,
    /// The next commit is a full clean refresh.
    full: bool,
}

impl Koreink {
    /// Create the globals and an output the size of `screen`.
    pub fn new(
        dh: &DisplayHandle,
        screen: Screen,
        presenter: Box<dyn Presenter>,
        simulate: bool,
    ) -> Result<Koreink, StateError> {
        let compositor = CompositorState::new::<Koreink>(dh);
        let xdg_shell = XdgShellState::new::<Koreink>(dh);
        let xdg_decoration = XdgDecorationState::new::<Koreink>(dh);
        let shm = ShmState::new::<Koreink>(dh, vec![]);
        let output_manager = OutputManagerState::new_with_xdg_output::<Koreink>(dh);
        let mut seat_state = SeatState::new();
        let data_device = DataDeviceState::new::<Koreink>(dh);
        let mut seat = seat_state.new_wl_seat(dh, "seat0");
        seat.add_keyboard(Default::default(), 600, 25)
            .map_err(|e| StateError::Keyboard(e.to_string()))?;
        seat.add_pointer();

        let (w, h) = screen.size();
        let size = (
            i32::try_from(w).unwrap_or(i32::MAX),
            i32::try_from(h).unwrap_or(i32::MAX),
        );
        let output = Output::new(
            "koreink-0".into(),
            PhysicalProperties {
                size: (0, 0).into(),
                subpixel: Subpixel::Unknown,
                make: "Kore Ink".into(),
                model: screen.panel().name.clone(),
            },
        );
        let mode = OutputMode {
            size: size.into(),
            refresh: 60_000,
        };
        output.change_current_state(
            Some(mode),
            Some(Transform::Normal),
            None,
            Some((0, 0).into()),
        );
        output.set_preferred(mode);
        let _global = output.create_global::<Koreink>(dh);
        let mut space = Space::default();
        space.map_output(&output, (0, 0));

        let draw = Draw::new(&output, w, h).map_err(StateError::Draw)?;
        let min_interval = Duration::from_millis(u64::from(screen.panel().refresh.min_interval_ms));
        Ok(Koreink {
            dh: dh.clone(),
            compositor,
            xdg_shell,
            _xdg_decoration: xdg_decoration,
            shm,
            _output_manager: output_manager,
            seat_state,
            data_device,
            seat,
            space,
            popups: PopupManager::default(),
            output,
            screen,
            draw,
            presenter,
            simulate,
            scheduler: Scheduler::new(min_interval),
            pending: true,
            remap: true,
            settings: Settings::default(),
            commits: CommitLog::default(),
            state_changed: false,
            table_wanted: None,
            stop: false,
            control: crate::control::Control::default(),
            adapter: None,
            full: false,
        })
    }

    /// How long the event loop may sleep before [`Koreink::tick`] has work, or `None` for "until
    /// something happens".
    pub fn next_wake(&self, now: Duration) -> Option<Duration> {
        let draw = self
            .pending
            .then(|| self.scheduler.due(now).saturating_sub(now));
        // Replies waiting for a slow reader: try again soon.
        let write = self
            .control
            .has_output()
            .then_some(Duration::from_millis(50));
        match (draw, write) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    /// Redraw if changes are waiting and the scheduler says it is time.
    pub fn tick(&mut self, now: Duration) {
        if self.pending && now >= self.scheduler.due(now) {
            self.redraw(now);
        }
    }

    /// Combine, map, compare, present, then send frame callbacks.
    fn redraw(&mut self, now: Duration) {
        self.pending = false;
        self.scheduler.drew(now);
        let mut damage = self
            .draw
            .render(&self.output, &self.space, self.screen.shadow_mut())
            .unwrap_or_default();
        if std::mem::take(&mut self.remap) {
            damage = vec![self.screen.full()];
        }
        let changed = self.screen.update(&damage, Quality::Full);
        let class = if std::mem::take(&mut self.full) {
            RefreshClass::Full
        } else {
            RefreshClass::Text
        };
        if !changed.is_empty() {
            if let Some(a) = self.adapter.as_mut()
                && a.hint(class, &changed).is_err()
            {
                // Adapter gone: keep drawing without hints (docs/01 "Failure behavior").
                self.adapter = None;
            }
            self.presenter
                .present(&self.screen, &changed, class, self.simulate);
            self.commits.push(now, changed);
        }
        let output = self.output.clone();
        for window in self.space.elements() {
            window.send_frame(&output, now, Some(Duration::ZERO), |_, _| {
                Some(output.clone())
            });
        }
        self.space.refresh();
        self.popups.cleanup();
    }

    /// Size of the space absolute pointer positions arrive in.
    pub fn input_area(&self) -> (i32, i32) {
        self.presenter.input_area().unwrap_or_else(|| {
            let (w, h) = self.screen.size();
            (
                i32::try_from(w).unwrap_or(i32::MAX),
                i32::try_from(h).unwrap_or(i32::MAX),
            )
        })
    }

    /// Panel position for a position in [`Koreink::input_area`].
    pub fn to_panel(
        &self,
        x: f64,
        y: f64,
    ) -> Option<smithay::utils::Point<f64, smithay::utils::Logical>> {
        self.presenter.to_panel(x, y).map(Into::into)
    }

    /// An adapter connected: a bridge goes to the presenter, which then needs everything again;
    /// a hint adapter is kept for hints.
    pub fn adapter_connected(&mut self, link: crate::refresh::Link) {
        if link.hello.present.is_some() {
            if self.presenter.attach_bridge(link) {
                self.full_refresh();
            }
        } else {
            self.adapter = Some(link);
        }
    }

    /// Show the last frame again (the nested window was uncovered or resized).
    pub fn presenter_redraw(&mut self) {
        self.presenter.redraw();
    }

    /// The seat was taken away: stop touching the screen and input devices.
    pub fn session_paused(&mut self) {
        self.presenter.pause();
    }

    /// The seat is back: draw everything again, since another program used the screen.
    pub fn session_resumed(&mut self) {
        if self.presenter.resume() {
            self.full_refresh();
        }
    }

    /// Switch to virtual terminal `vt`, on backends that have them.
    pub fn change_vt(&mut self, vt: i32) {
        self.presenter.change_vt(vt);
    }

    /// A full clean refresh: everything is mapped and committed again.
    pub fn full_refresh(&mut self) {
        self.full = true;
        self.screen.forget_shown();
        self.draw.reset();
        self.remap = true;
        self.pending = true;
    }

    /// Ask for a table for the current settings. The event loop builds it.
    pub fn settings_changed(&mut self) {
        let tone = self.settings.effective_tone();
        if self.screen.lut().tone() != tone {
            self.table_wanted = Some(tone);
        }
        self.state_changed = true;
    }

    /// A table built off the main thread is ready.
    pub fn table_ready(&mut self, lut: Lut) {
        if lut.tone() != self.settings.effective_tone() {
            return;
        }
        self.screen.set_lut(lut);
        self.remap = true;
        self.pending = true;
    }

    /// The answer to `get-state`.
    pub fn state_json(&self) -> Map<String, Value> {
        let panel = self.screen.panel();
        let kind = match panel.kind {
            inkmap::Kind::Mono => "mono",
            inkmap::Kind::Cfa => "cfa",
            inkmap::Kind::Palette => "palette",
        };
        let levels: Vec<f64> = panel
            .level_reflectances()
            .iter()
            .map(|v| (v * 10_000.0).round() / 10_000.0)
            .collect();
        let tone = self.settings.tone;
        let tone_mode = match tone.mode {
            ColorMode::Natural => "natural",
            ColorMode::Vivid => "vivid",
            ColorMode::Gray => "gray",
        };
        let color = match (panel.kind, self.settings.color) {
            (inkmap::Kind::Mono, _) => "none",
            (_, Some(ColorSetting::Off)) => "off",
            _ => "auto",
        };
        let focused = self.seat.get_keyboard().and_then(|k| k.current_focus());
        let windows: Vec<Value> = self
            .space
            .elements()
            .filter_map(|w| {
                let toplevel = w.toplevel()?;
                let (app_id, title) = with_states(toplevel.wl_surface(), |states| {
                    states
                        .data_map
                        .get::<XdgToplevelSurfaceData>()
                        .and_then(|d| d.lock().ok())
                        .map(|d| (d.app_id.clone(), d.title.clone()))
                        .unwrap_or_default()
                });
                Some(json!({
                    "app_id": app_id,
                    "title": title,
                    "focused": focused.as_ref() == Some(toplevel.wl_surface()),
                }))
            })
            .collect();
        let (w, h) = self.screen.size();
        let mut m = Map::new();
        m.insert("panel".into(), json!(panel.name));
        m.insert("kind".into(), json!(kind));
        m.insert("levels".into(), json!(levels));
        m.insert("color".into(), json!(color));
        m.insert("mode".into(), json!(self.settings.mode.as_str()));
        m.insert(
            "tone".into(),
            json!({"value": tone_mode, "strength": tone.strength, "contrast": tone.contrast}),
        );
        m.insert("rotation".into(), json!(0));
        m.insert("size".into(), json!([w, h]));
        m.insert("simulate".into(), json!(self.simulate));
        m.insert("commits".into(), json!(self.commits.total));
        m.insert("windows".into(), Value::Array(windows));
        m
    }

    /// The window of `app_id`, or the top one.
    pub fn find_window(&self, app_id: Option<&str>) -> Option<Window> {
        let mut windows = self.space.elements().rev();
        match app_id {
            None => windows.next().cloned(),
            Some(id) => windows
                .find(|w| {
                    w.toplevel().is_some_and(|t| {
                        with_states(t.wl_surface(), |states| {
                            states
                                .data_map
                                .get::<XdgToplevelSurfaceData>()
                                .and_then(|d| d.lock().ok())
                                .is_some_and(|d| d.app_id.as_deref() == Some(id))
                        })
                    })
                })
                .cloned(),
        }
    }

    /// Raise `window` and give it keyboard focus.
    pub fn focus(&mut self, window: Option<Window>) {
        let serial = SERIAL_COUNTER.next_serial();
        if let Some(w) = &window {
            self.space.raise_element(w, true);
        }
        let surface = window.and_then(|w| w.toplevel().map(|t| t.wl_surface().clone()));
        if let Some(keyboard) = self.seat.get_keyboard() {
            keyboard.set_focus(self, surface, serial);
        }
        self.pending = true;
        self.state_changed = true;
    }

    /// Size and states every app window gets: the whole panel, maximized and active.
    fn configure_full(&self, toplevel: &ToplevelSurface) {
        let (w, h) = self.screen.size();
        let size = (
            i32::try_from(w).unwrap_or(i32::MAX),
            i32::try_from(h).unwrap_or(i32::MAX),
        );
        toplevel.with_pending_state(|s| {
            s.size = Some(size.into());
            s.states.set(xdg_toplevel::State::Maximized);
            s.states.set(xdg_toplevel::State::Activated);
            s.decoration_mode = Some(DecorationMode::ServerSide);
        });
    }

    fn send_initial_configure(&mut self, surface: &WlSurface) {
        if let Some(window) = self
            .space
            .elements()
            .find(|w| w.toplevel().is_some_and(|t| t.wl_surface() == surface))
            .cloned()
        {
            let sent = with_states(surface, |states| {
                states
                    .data_map
                    .get::<XdgToplevelSurfaceData>()
                    .and_then(|d| d.lock().ok())
                    .is_some_and(|d| d.initial_configure_sent)
            });
            if !sent && let Some(t) = window.toplevel() {
                t.send_configure();
            }
            return;
        }
        if let Some(PopupKind::Xdg(popup)) = self.popups.find_popup(surface) {
            let sent = with_states(surface, |states| {
                states
                    .data_map
                    .get::<XdgPopupSurfaceData>()
                    .and_then(|d| d.lock().ok())
                    .is_some_and(|d| d.initial_configure_sent)
            });
            if !sent {
                let _ = popup.send_configure();
            }
        }
    }
}

/// Per-client data Smithay needs.
#[derive(Debug, Default)]
pub struct ClientState {
    compositor: CompositorClientState,
}

impl ClientData for ClientState {
    fn initialized(&self, _: ClientId) {}
    fn disconnected(&self, _: ClientId, _: DisconnectReason) {}
}

/// Data for a new client connection.
pub fn client_data() -> Arc<ClientState> {
    Arc::new(ClientState::default())
}

impl CompositorHandler for Koreink {
    fn compositor_state(&mut self) -> &mut CompositorState {
        &mut self.compositor
    }

    fn client_compositor_state<'a>(&self, client: &'a Client) -> &'a CompositorClientState {
        match client.get_data::<ClientState>() {
            Some(d) => &d.compositor,
            None => {
                // Every client is inserted with ClientState, so this does not happen.
                static FALLBACK: std::sync::OnceLock<CompositorClientState> =
                    std::sync::OnceLock::new();
                FALLBACK.get_or_init(CompositorClientState::default)
            }
        }
    }

    fn commit(&mut self, surface: &WlSurface) {
        on_commit_buffer_handler::<Self>(surface);
        if !is_sync_subsurface(surface) {
            let mut root = surface.clone();
            while let Some(parent) = get_parent(&root) {
                root = parent;
            }
            if let Some(window) = self
                .space
                .elements()
                .find(|w| w.toplevel().is_some_and(|t| t.wl_surface() == &root))
            {
                window.on_commit();
            }
        }
        self.send_initial_configure(surface);
        self.popups.commit(surface);
        self.pending = true;
    }
}

impl BufferHandler for Koreink {
    fn buffer_destroyed(&mut self, _: &WlBuffer) {}
}

impl ShmHandler for Koreink {
    fn shm_state(&self) -> &ShmState {
        &self.shm
    }
}

impl XdgShellHandler for Koreink {
    fn xdg_shell_state(&mut self) -> &mut XdgShellState {
        &mut self.xdg_shell
    }

    fn new_toplevel(&mut self, surface: ToplevelSurface) {
        self.configure_full(&surface);
        let window = Window::new_wayland_window(surface);
        self.space.map_element(window.clone(), (0, 0), true);
        self.focus(Some(window));
    }

    fn new_popup(&mut self, surface: PopupSurface, positioner: PositionerState) {
        surface.with_pending_state(|s| s.geometry = positioner.get_geometry());
        let _ = self.popups.track_popup(PopupKind::Xdg(surface));
    }

    fn reposition_request(
        &mut self,
        surface: PopupSurface,
        positioner: PositionerState,
        token: u32,
    ) {
        surface.with_pending_state(|s| {
            s.geometry = positioner.get_geometry();
            s.positioner = positioner;
        });
        surface.send_repositioned(token);
    }

    fn grab(&mut self, _: PopupSurface, _: WlSeat, _: Serial) {}

    fn maximize_request(&mut self, surface: ToplevelSurface) {
        self.configure_full(&surface);
        surface.send_configure();
    }

    fn fullscreen_request(&mut self, surface: ToplevelSurface, _: Option<WlOutput>) {
        self.configure_full(&surface);
        surface.send_configure();
    }

    fn toplevel_destroyed(&mut self, surface: ToplevelSurface) {
        let gone = self
            .space
            .elements()
            .find(|w| w.toplevel().is_some_and(|t| t == &surface))
            .cloned();
        if let Some(w) = gone {
            self.space.unmap_elem(&w);
        }
        let top = self.space.elements().next_back().cloned();
        self.focus(top);
    }
}

impl XdgDecorationHandler for Koreink {
    fn new_decoration(&mut self, toplevel: ToplevelSurface) {
        toplevel.with_pending_state(|s| s.decoration_mode = Some(DecorationMode::ServerSide));
    }

    fn request_mode(&mut self, toplevel: ToplevelSurface, _: DecorationMode) {
        // Apps never draw their own frame: the bar shows title and close (docs/01 "Windows").
        toplevel.with_pending_state(|s| s.decoration_mode = Some(DecorationMode::ServerSide));
        if toplevel.is_initial_configure_sent() {
            toplevel.send_configure();
        }
    }

    fn unset_mode(&mut self, toplevel: ToplevelSurface) {
        self.request_mode(toplevel, DecorationMode::ServerSide);
    }
}

impl SeatHandler for Koreink {
    type KeyboardFocus = WlSurface;
    type PointerFocus = WlSurface;
    type TouchFocus = WlSurface;

    fn seat_state(&mut self) -> &mut SeatState<Self> {
        &mut self.seat_state
    }

    fn focus_changed(&mut self, seat: &Seat<Self>, focused: Option<&WlSurface>) {
        let client = focused.and_then(|s| self.dh.get_client(s.id()).ok());
        set_data_device_focus(&self.dh, seat, client);
    }

    fn cursor_image(&mut self, _: &Seat<Self>, _: CursorImageStatus) {}
}

impl SelectionHandler for Koreink {
    type SelectionUserData = ();
}

impl DataDeviceHandler for Koreink {
    fn data_device_state(&self) -> &DataDeviceState {
        &self.data_device
    }
}

impl ClientDndGrabHandler for Koreink {}

impl ServerDndGrabHandler for Koreink {
    fn send(&mut self, _: String, _: std::os::fd::OwnedFd, _: Seat<Self>) {}
}

impl OutputHandler for Koreink {}

delegate_compositor!(Koreink);
delegate_shm!(Koreink);
delegate_xdg_shell!(Koreink);
delegate_xdg_decoration!(Koreink);
delegate_seat!(Koreink);
delegate_data_device!(Koreink);
delegate_output!(Koreink);
