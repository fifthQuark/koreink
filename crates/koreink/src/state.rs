// SPDX-License-Identifier: MIT OR Apache-2.0
//! Compositor state, the Wayland protocol handlers, and one redraw (docs/01).

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use serde_json::{Map, Value, json};
use smithay::backend::renderer::utils::on_commit_buffer_handler;
use smithay::desktop::{PopupKind, PopupManager, Space, Window};

use crate::app_window::AppWindow;
use smithay::backend::input::KeyState;
use smithay::input::keyboard::FilterResult;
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
use smithay::utils::{Logical, Point, SERIAL_COUNTER, Serial, Transform};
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
    delegate_compositor, delegate_data_device, delegate_layer_shell, delegate_output,
    delegate_seat, delegate_shm, delegate_tablet_manager, delegate_text_input_manager,
    delegate_xdg_decoration, delegate_xdg_shell,
};
use smithay::desktop::{LayerSurface, WindowSurfaceType, layer_map_for_output};
use smithay::utils::Rectangle;
use smithay::wayland::input_method::{
    InputMethodHandler, InputMethodManagerState, PopupSurface as ImPopupSurface,
};
use smithay::wayland::shell::wlr_layer::{
    KeyboardInteractivity, Layer, LayerSurface as WlrLayerSurface, WlrLayerShellHandler, WlrLayerShellState,
};
use smithay::wayland::fractional_scale::{
    FractionalScaleHandler, FractionalScaleManagerState, with_fractional_scale,
};
use smithay::wayland::text_input::TextInputManagerState;
use smithay::wayland::viewporter::ViewporterState;
use smithay::wayland::cursor_shape::CursorShapeManagerState;
use smithay::backend::allocator::dmabuf::Dmabuf;
use smithay::reexports::calloop::{Interest, LoopHandle};
use smithay::wayland::compositor::{BufferAssignment, SurfaceAttributes, add_blocker};
use smithay::wayland::dmabuf::{
    DmabufFeedbackBuilder, DmabufGlobal, DmabufHandler, DmabufState, ImportNotifier, get_dmabuf,
};
use smithay::wayland::virtual_keyboard::VirtualKeyboardManagerState;

use inkmap::{ColorMode, Lut, Quality, Rect, Tone};

use crate::buttons::{Buttons, Meaning, Page, Presses, Send, Situation};
use crate::draw::Draw;
use crate::gesture::{Action, Geometry, Matcher, Out, Table, Touch};
use crate::ipc::{ColorSetting, Mode};
use crate::policy::{Break, Change, Config, Input, Policy, Refresh, RefreshClass};
use crate::present::Presenter;
use crate::rotation::Rotation;
use crate::run::Clock;
use crate::screen::Screen;
use smithay::backend::input::{TabletToolDescriptor, TabletToolType};
use smithay::wayland::tablet_manager::{
    TabletDescriptor, TabletHandle, TabletManagerState, TabletSeatHandler, TabletSeatTrait,
    TabletToolHandle,
};

/// How long "Set up by pressing" listens for keys at most.
const LEARN_FOR: Duration = Duration::from_secs(60);
/// After this long without touch, keys or pen the person counts as away, and reading time stops
/// (docs/10, Reading stats: 5 minutes).
pub const IDLE_AFTER: Duration = Duration::from_secs(5 * 60);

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
    /// `set-pen` for all apps: the panel is ready for pen drawing from the start (D102).
    pub pen: bool,
    /// Pen drawing per app (D102).
    pub app_pen: HashMap<String, bool>,
    /// `set-pen-boost` off: no extra speed, and so no extra battery, while the pen is near (D108).
    pub pen_saves_battery: bool,
    /// `set-app-size`: how much larger or smaller an app is drawn than everything else (D102).
    pub app_sizes: HashMap<String, crate::size::Scale>,
}

impl Settings {
    /// The tone the table is built for, for the app in front: its own tone if it has one, else
    /// the one for all apps. Gray when color is off.
    pub fn effective_tone(&self, app: Option<&str>) -> Tone {
        let tone = app
            .and_then(|a| self.app_tones.get(a))
            .copied()
            .unwrap_or(self.tone);
        match self.color {
            Some(ColorSetting::Off) => Tone {
                mode: ColorMode::Gray,
                ..tone
            },
            _ => tone,
        }
    }

    /// The refresh mode for the app in front: its own if it has one, else the one for all apps.
    pub fn effective_mode(&self, app: Option<&str>) -> Mode {
        app.and_then(|a| self.app_modes.get(a))
            .copied()
            .unwrap_or(self.mode)
    }

    /// Pen drawing for the app in front: its own choice if it has one, else the one for all apps.
    pub fn effective_pen(&self, app: Option<&str>) -> bool {
        app.and_then(|a| self.app_pen.get(a))
            .copied()
            .unwrap_or(self.pen)
    }

    /// How much larger an app is drawn than everything else: 1 unless it has its own size.
    pub fn app_size(&self, app: Option<&str>) -> f64 {
        app.and_then(|a| self.app_sizes.get(a))
            .map_or(1.0, |s| s.scale())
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

/// What a pen event carries besides its position. `None` means unchanged or not reported.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PenAxes {
    /// 0 to 1.
    pub pressure: Option<f64>,
    /// Degrees, x and y.
    pub tilt: Option<(f64, f64)>,
    /// 0 to 1.
    pub distance: Option<f64>,
}

/// Linux `BTN_STYLUS`, the lower side button, which toolkits treat as a right click (docs/06).
const BTN_STYLUS: u32 = 0x14b;

/// The eraser end of `pen`: the same pen to apps, as an eraser (docs/06 "Side button").
fn eraser_of(pen: &TabletToolDescriptor) -> TabletToolDescriptor {
    let mut t = pen.clone();
    t.tool_type = TabletToolType::Eraser;
    t
}
/// How long after the pen last touched the parts of the page away from it are drawn (D107).
const PEN_REST: Duration = Duration::from_millis(400);

/// The least speed while the pen is near, of 1024. More made no difference on the Boox (D107).
const PEN_SPEED: u32 = 700;

/// How long the speed stays after the pen has left, for the next word.
const PEN_SPEED_HOLD: Duration = Duration::from_secs(2);

/// How far around the pen's path ink is expected, in panel pixels.
const PEN_MARGIN: f64 = 64.0;

/// Pixels per millimetre for gesture distances. Panels do not report their size to Kore Ink yet;
/// e-paper tablets are close to 300 pixels per inch.
const PX_PER_MM: f64 = 300.0 / 25.4;
/// Linux `KEY_BACK`, which keyboard maps turn into `XF86Back` (docs/04 "Back").
const KEY_BACK: u32 = 158;
/// Shell actions kept until the shell takes them.
const MAX_SHELL_ASKS: usize = 32;
/// A finger held still this long on an app is a right click (docs/04, "Press and hold"), counted
/// from when the touch reaches the app, which is up to 150 ms after it began.
pub const LONG_PRESS: Duration = Duration::from_millis(500);
/// Movement still counted as holding still, in millimetres.
const HOLD_STILL_MM: f64 = 2.0;
/// Linux `BTN_RIGHT`.
const BTN_RIGHT: u32 = 0x111;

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
    _tablet_manager: TabletManagerState,
    _text_input: TextInputManagerState,
    _input_method: InputMethodManagerState,
    _virtual_keyboard: VirtualKeyboardManagerState,
    _fractional_scale: FractionalScaleManagerState,
    _viewporter: ViewporterState,
    _cursor_shape: CursorShapeManagerState,
    layer_shell: WlrLayerShellState,
    gpu_windows: DmabufState,
    /// The event loop, to wait there for the GPU. Set when windows drawn by the GPU are accepted.
    gpu_loop: Option<LoopHandle<'static, Koreink>>,
    /// On-screen keyboard keys and the input method's keyboard grab (docs/15).
    pub(crate) typing: crate::typing::Typing,
    /// The area windows get: the panel minus what layer surfaces such as the on-screen keyboard
    /// keep for themselves.
    window_zone: Rectangle<i32, Logical>,
    /// The surface a pen tip is down on, with its origin: it keeps the pen until the tip lifts.
    pen_grab: Option<(WlSurface, Point<f64, Logical>)>,
    data_device: DataDeviceState,
    /// The one seat.
    pub seat: Seat<Koreink>,
    /// Windows, bottom first.
    pub space: Space<AppWindow>,
    popups: PopupManager,
    /// The panel as a Wayland output.
    pub output: Output,
    /// Shadow, mapped and shown frames.
    pub screen: Screen,
    draw: Draw,
    /// Where the pen was in the last moments, in panel pixels (D107).
    pen_trail: std::collections::VecDeque<(Duration, (f64, f64))>,
    /// The processes asked to run fast for the pen, and until when, once it has left (D107).
    pen_speed: Vec<i32>,
    pen_speed_until: Option<Duration>,
    presenter: Box<dyn Presenter>,
    /// Show `inkmap::simulate` of the frame instead of the frame.
    pub simulate: bool,
    /// Where time comes from.
    pub clock: Clock,
    /// The refresh policy (docs/03).
    pub policy: Policy,
    /// Areas drawn `fast`, redrawn in full quality when the policy settles.
    fast_rects: Vec<Rect>,
    /// Areas committed with a `fast` hint though mapped in full quality (the draw that starts
    /// motion, pen strokes). Their pixels already match a full-quality map, so the settle pass
    /// commits them again as they are: the panel drew them with a fast waveform.
    fast_again: Vec<Rect>,
    /// App id of the window with keyboard focus.
    focused_app: Option<String>,
    /// How far the picture is turned.
    pub rotation: Rotation,
    /// Size of everything: how many panel pixels each pixel of the layout takes (docs/10).
    pub size: crate::size::Scale,
    /// Settings > Sleep after: no input for this long asks the shell to sleep (docs/04).
    pub sleep_after: Option<Duration>,
    /// The shell was asked to sleep since the last input.
    sleep_asked: bool,
    /// The cover: `Some(true)` when closed, `None` when the device has shown no cover sensor.
    pub cover: Option<bool>,
    /// Surfaces whose layer surface was destroyed, until they get a new one. See
    /// [`Koreink::new_surface`].
    dead_layers: Vec<WlSurface>,
    /// Touch points down now, by slot, and whether each goes to an app.
    touches: HashMap<i32, bool>,
    /// The gestures settings file (docs/04).
    pub gestures: Table,
    /// Gestures on touches that reach the app.
    matcher: Matcher,
    /// Touches were given to the app since the last touch frame.
    frame_wanted: bool,
    /// Gesture actions for the shell, oldest first, sent to subscribers as `ask` events.
    pub shell_asks: Vec<Action>,
    /// Presses while a panel of the shell is open, as the namespace of the layer pressed (or
    /// `None` for anything else), so the shell can close a panel pressed outside (docs/04).
    pub panel_presses: Vec<Option<String>>,
    /// "Set up by pressing" listens: key presses go to the shell (docs/04). When it started, and
    /// how many presses it took. It stops by itself after two presses or a minute, so keys can
    /// never stay taken.
    pub learning: Option<(Duration, u8)>,
    /// Keys pressed while listening, waiting to go to the shell.
    pub learned: Vec<(String, u32)>,
    /// Keys taken while listening and still held, so their release is taken too.
    learned_held: std::collections::HashSet<(String, u32)>,
    /// The power key is down: `true` once it took a screenshot with Page Down, so letting it go
    /// does not sleep (docs/25).
    power_held: Option<bool>,
    /// Page Down buttons held now, for Power and Page Down.
    page_down_held: std::collections::HashSet<(String, u32)>,
    /// Page Down presses that took a screenshot: their release goes nowhere either.
    chord_keys: std::collections::HashSet<(String, u32)>,
    /// Input devices with keys that are connected now, by name.
    pub key_devices: std::collections::BTreeSet<String>,
    /// Books readers said they opened, with the app in front then, sent to subscribers as
    /// `reading` events (docs/10, Reading stats).
    pub reading_reports: Vec<(String, Option<String>)>,
    /// When the person last touched, pressed or drew.
    last_input: Duration,
    /// No input for [`IDLE_AFTER`]; reading time stops counting (docs/10).
    pub idle: bool,
    /// Page turn buttons (docs/04).
    pub buttons: Buttons,
    /// Page buttons held down.
    presses: Presses,
    /// A right-to-left book is open (told by the reader, M4R).
    pub rtl_book: bool,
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
    /// Plain screens still to commit before the picture, for a full refresh on a `clean = blank`
    /// or `clean = flash` panel (D79, D83), first one first.
    clean_screens: Vec<u32>,
    /// A clean is under way: from the request until its last picture is committed. Reported in
    /// the state as `cleaning`, so the shell can wait for it before the device sleeps.
    cleaning: bool,
    /// The picture comes back after the blank screen at this time.
    blank_until: Option<Duration>,
    /// A finger resting on an app: slot, where, and since when. Held still long enough, it
    /// becomes a right click (docs/04, "Press and hold").
    long_press: Option<(i32, Point<f64, Logical>, Duration)>,
    /// The next commit of the window in front is committed over the whole screen.
    whole_on_commit: bool,
    /// Pen devices, the person's pen choices and calibration (docs/06, D95).
    pub pens: crate::pen::Pens,
    /// The side button is held with Side Button set to Erase: the pen is an eraser.
    erasing: bool,
    /// Where the pen is, while it is near.
    pen_at: Option<Point<f64, Logical>>,
    /// The pen tip is on the panel.
    pen_down: bool,
    /// Settings > USB > Drawing Tablet: the pen goes to the computer (docs/25).
    pub pen_out: Option<crate::pen_out::PenOut>,
    /// Reading mode's lock (docs/18).
    pub lock: crate::lock::Lock,
    /// The cursor, pointer devices and their settings (D96).
    pub mouse: crate::mouse::Mouse,
    /// Where the cursor was drawn last, in panel pixels.
    cursor_rect: Option<Rect>,
    /// libinput's mice and touchpads, so changed settings reach them (D96).
    #[cfg(feature = "kms")]
    pub libinput_pointers: Vec<smithay::reexports::input::Device>,
}

impl Koreink {
    /// Create the globals and an output the size of `screen`.
    pub fn new(
        dh: &DisplayHandle,
        screen: Screen,
        presenter: Box<dyn Presenter>,
        simulate: bool,
        clock: Clock,
    ) -> Result<Koreink, StateError> {
        let compositor = CompositorState::new::<Koreink>(dh);
        let xdg_shell = XdgShellState::new::<Koreink>(dh);
        let xdg_decoration = XdgDecorationState::new::<Koreink>(dh);
        let shm = ShmState::new::<Koreink>(dh, vec![]);
        let output_manager = OutputManagerState::new_with_xdg_output::<Koreink>(dh);
        let mut seat_state = SeatState::new();
        let data_device = DataDeviceState::new::<Koreink>(dh);
        let tablet_manager = TabletManagerState::new::<Koreink>(dh);
        // Typing (docs/15): apps ask for text, an input method (fcitx5) or an on-screen keyboard
        // (squeekboard) gives it. Any client may be the input method; there is one seat.
        let text_input = TextInputManagerState::new::<Koreink>(dh);
        let input_method = InputMethodManagerState::new::<Koreink, _>(dh, |_| true);
        let virtual_keyboard = VirtualKeyboardManagerState::new::<Koreink, _>(dh, |_| true);
        let layer_shell = WlrLayerShellState::new::<Koreink>(dh);
        // Size of everything (docs/10): apps draw at the output's fractional scale, so their
        // buffers match the panel's pixels and nothing is stretched.
        let fractional_scale = FractionalScaleManagerState::new::<Koreink>(dh);
        let viewporter = ViewporterState::new::<Koreink>(dh);
        let mut seat = seat_state.new_wl_seat(dh, "seat0");
        // The layout for real keyboards, as Settings > Keyboard chose it (docs/15).
        let layout = crate::tables::keyboard_layout();
        let xkb = smithay::input::keyboard::XkbConfig {
            layout: layout.as_deref().unwrap_or(""),
            options: layout
                .as_deref()
                .filter(|l| l.contains(','))
                .map(|_| "grp:alt_shift_toggle".to_owned()),
            ..Default::default()
        };
        seat.add_keyboard(xkb, 600, 25)
            .or_else(|_| seat.add_keyboard(Default::default(), 600, 25))
            .map_err(|e| StateError::Keyboard(e.to_string()))?;
        seat.add_pointer();
        seat.add_touch();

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
        let policy = Policy::new(Config::from_profile(&screen.panel().refresh));
        let gestures = Table::default();
        let matcher = Matcher::new(
            gestures.for_app(None),
            Geometry {
                size: (w as f64, h as f64),
                px_per_mm: PX_PER_MM,
            },
            gestures.edge_size,
        );
        Ok(Koreink {
            dh: dh.clone(),
            compositor,
            xdg_shell,
            _xdg_decoration: xdg_decoration,
            shm,
            _output_manager: output_manager,
            seat_state,
            _tablet_manager: tablet_manager,
            _text_input: text_input,
            _input_method: input_method,
            _virtual_keyboard: virtual_keyboard,
            _fractional_scale: fractional_scale,
            _viewporter: viewporter,
            _cursor_shape: CursorShapeManagerState::new::<Koreink>(dh),
            layer_shell,
            gpu_windows: DmabufState::new(),
            gpu_loop: None,
            typing: Default::default(),
            window_zone: Rectangle::from_size((size.0, size.1).into()),
            pen_grab: None,
            data_device,
            seat,
            space,
            popups: PopupManager::default(),
            output,
            screen,
            draw,
            presenter,
            simulate,
            clock,
            policy,
            fast_rects: Vec::new(),
            fast_again: Vec::new(),
            focused_app: None,
            rotation: Rotation::R0,
            size: crate::size::Scale::default(),
            sleep_after: None,
            sleep_asked: false,
            cover: None,
            dead_layers: Vec::new(),
            touches: HashMap::new(),
            gestures,
            matcher,
            frame_wanted: false,
            shell_asks: Vec::new(),
            panel_presses: Vec::new(),
            learning: None,
            learned: Vec::new(),
            learned_held: std::collections::HashSet::new(),
            power_held: None,
            page_down_held: std::collections::HashSet::new(),
            chord_keys: std::collections::HashSet::new(),
            key_devices: std::collections::BTreeSet::new(),
            reading_reports: Vec::new(),
            last_input: Duration::ZERO,
            idle: false,
            buttons: Buttons::default(),
            presses: Presses::default(),
            rtl_book: false,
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
            clean_screens: Vec::new(),
            cleaning: false,
            blank_until: None,
            long_press: None,
            whole_on_commit: false,
            pens: crate::pen::Pens::default(),
            erasing: false,
            pen_at: None,
            pen_down: false,
            pen_out: None,
            lock: crate::lock::Lock::new(),
            mouse: crate::mouse::Mouse::with_settings(
                crate::mouse::settings_path()
                    .map(|p| crate::mouse::Settings::load(&p))
                    .unwrap_or_default(),
            ),
            cursor_rect: None,
            pen_trail: std::collections::VecDeque::new(),
            pen_speed: Vec::new(),
            pen_speed_until: None,
            #[cfg(feature = "kms")]
            libinput_pointers: Vec::new(),
        })
    }

    /// How long the event loop may sleep before [`Koreink::tick`] has work, or `None` for "until
    /// something happens".
    pub fn next_wake(&self, now: Duration) -> Option<Duration> {
        let due = self.pending.then(|| self.policy.due(now));
        let draw = [
            due,
            self.policy.settle_due(now),
            self.rest_due(),
            self.pen_speed_until,
            self.matcher.deadline(),
            self.presses.deadline(),
            self.blank_until,
            self.long_press.map(|(_, _, since)| since + LONG_PRESS),
            self.pens.deadline(),
            (!self.idle).then(|| self.last_input + IDLE_AFTER),
            self.sleep_after
                .filter(|_| !self.sleep_asked)
                .map(|d| self.last_input + d),
        ]
        .into_iter()
        .flatten()
        .min()
        .map(|t| t.saturating_sub(now));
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
        // A calibration not kept with the pen in time undoes itself (docs/06).
        if self.pens.tick(now) {
            self.state_changed = true;
        }
        if !self.idle && now >= self.last_input + IDLE_AFTER {
            self.idle = true;
            self.state_changed = true;
        }
        if let Some(after) = self.sleep_after
            && !self.sleep_asked
            && now >= self.last_input + after
        {
            self.sleep_asked = true;
            self.gesture_action(Action::IdleSleep);
        }
        if let Some((_, at, since)) = self.long_press
            && now >= since + LONG_PRESS
        {
            self.long_press = None;
            self.right_click(at);
        }
        let outs = self.matcher.tick(now);
        if !outs.is_empty() {
            self.gesture_outs(outs);
            self.touch_frame();
        }
        let sends = self.presses.tick(now);
        self.send_keys(sends);
        if self.pen_speed_until.is_some_and(|t| now >= t) {
            self.pen_speed_until = None;
            for pid in self.pen_speed.drain(..) {
                crate::sys::min_speed(pid, None);
            }
        }
        if self.rest_due().is_some_and(|t| now >= t) {
            self.pending = true;
        }
        if self.blank_until.is_some_and(|t| now < t) {
            // The blank screen stays a moment, so the driver draws it before the picture.
        } else if self.pending && now >= self.policy.due(now) {
            self.blank_until = None;
            self.redraw(now);
        } else if self.policy.settle_due(now).is_some_and(|t| now >= t) {
            self.settle(now);
        }
    }

    /// The time now.
    pub fn now(&self) -> Duration {
        match self.clock {
            Clock::Real(start) => start.elapsed(),
            Clock::Manual(t) => t,
        }
    }

    /// The app id of the window with keyboard focus.
    pub fn focused_app_id(&self) -> Option<String> {
        self.focused_app.clone()
    }

    /// The person touched, pressed or drew: no longer idle.
    pub fn activity(&mut self) {
        self.last_input = self.now();
        self.sleep_asked = false;
        if std::mem::take(&mut self.idle) {
            self.state_changed = true;
        }
    }

    /// Tell the policy about input.
    pub fn note_input(&mut self, input: Input) {
        let now = self.now();
        self.policy.input(now, input);
    }

    /// A natural break: clean the screen if the policy wants it now.
    pub fn natural_break(&mut self, b: Break) {
        let now = self.now();
        if self.policy.natural_break(now, b) {
            self.full_refresh();
        }
        self.pending = true;
    }

    /// Redraw the areas drawn `fast` in full quality.
    fn settle(&mut self, now: Duration) {
        let refresh = self.policy.settled(now);
        let rects = std::mem::take(&mut self.fast_rects);
        let mut update = self.screen.update_measured(&rects, Quality::Full);
        for r in std::mem::take(&mut self.fast_again) {
            crate::screen::add_rect(&mut update.rects, r);
        }
        self.commit(now, &update.rects, refresh);
    }

    /// Hint the adapter, present, and log the commit.
    fn commit(&mut self, now: Duration, rects: &[Rect], refresh: Refresh) {
        if rects.is_empty() {
            return;
        }
        if let Some(a) = self.adapter.as_mut()
            && a.hint(refresh, rects).is_err()
        {
            // Adapter gone: keep drawing without hints (docs/01 "Failure behavior").
            self.adapter = None;
        }
        self.presenter
            .present(&self.screen, rects, refresh, self.simulate);
        self.commits.push(now, rects.to_vec());
        // A held page button turns one more page after each finished refresh.
        let sends = self.presses.refreshed(now);
        self.send_keys(sends);
    }

    /// Ask for speed for Kore Ink and the app at `location`, until the pen has been away for
    /// [`PEN_SPEED_HOLD`]. Pen work comes in short bursts, which the kernel would otherwise run at
    /// the lowest speed.
    fn pen_speed_up(&mut self, location: Point<f64, Logical>) {
        if self.settings.pen_saves_battery {
            return;
        }
        self.pen_speed_until = None;
        let app = self
            .surface_under(location)
            .and_then(|(surface, _)| surface.client())
            .and_then(|client| client.get_credentials(&self.dh).ok())
            .map(|c| c.pid);
        for pid in [Some(std::process::id() as i32), app].into_iter().flatten() {
            if !self.pen_speed.contains(&pid) {
                self.pen_speed.push(pid);
                crate::sys::min_speed(pid, Some(PEN_SPEED));
            }
        }
    }

    /// Whether speed was asked for and not taken back yet.
    pub fn pen_speed_held(&self) -> bool {
        !self.pen_speed.is_empty()
    }

    /// Turn the extra speed for the pen on or off (D108). Off takes back what was asked for at
    /// the next tick.
    pub fn set_pen_boost(&mut self, on: bool) {
        self.settings.pen_saves_battery = !on;
        if !on && self.pen_speed_held() {
            self.pen_speed_until = Some(self.now());
        }
        self.mode_changed();
    }

    /// When to draw what was left out while the pen wrote.
    fn rest_due(&self) -> Option<Duration> {
        let last = self.pen_trail.back().map_or(Duration::ZERO, |(t, _)| *t);
        self.draw.has_rest().then(|| last + PEN_REST)
    }

    /// The area the pen wrote in during the last moments, in panel pixels. `None` when it is not
    /// writing.
    fn pen_area(&self, now: Duration) -> Option<Rect> {
        let (last, _) = self.pen_trail.back()?;
        if now >= *last + PEN_REST {
            return None;
        }
        let recent = self.pen_trail.iter().filter(|(t, _)| *t + PEN_REST > now);
        let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, 0.0_f64, 0.0_f64);
        for (_, (x, y)) in recent {
            (x0, y0) = (x0.min(*x), y0.min(*y));
            (x1, y1) = (x1.max(*x), y1.max(*y));
        }
        let full = self.screen.full();
        let x0 = (x0 - PEN_MARGIN).max(0.0) as usize;
        let y0 = (y0 - PEN_MARGIN).max(0.0) as usize;
        let x1 = ((x1 + PEN_MARGIN) as usize).min(full.w);
        let y1 = ((y1 + PEN_MARGIN) as usize).min(full.h);
        (x0 < x1 && y0 < y1).then(|| Rect::new(x0, y0, x1 - x0, y1 - y0))
    }

    /// Combine, map, compare, present, then send frame callbacks.
    fn redraw(&mut self, now: Duration) {
        self.pending = false;
        if !self.clean_screens.is_empty() {
            let color = self.clean_screens.remove(0);
            self.blank(now, color);
            return;
        }
        if std::mem::take(&mut self.cleaning) {
            // This redraw commits the clean's picture.
            self.state_changed = true;
        }
        // A full redraw takes the whole picture.
        let pen = (!self.remap && !self.full)
            .then(|| self.pen_area(now))
            .flatten();
        let cursor = self.cursor_to_draw();
        let draw_cursor = cursor.as_ref().map(|c| match c {
            CursorDraw::Picture(shape, at) => crate::draw::Cursor::Picture(&shape.buffer, *at),
            CursorDraw::Surface(surface, at) => crate::draw::Cursor::Surface(surface, *at),
        });
        let (mut damage, cursor_rect) = self
            .draw
            .render(
                &self.output,
                &self.space,
                draw_cursor,
                pen,
                self.screen.shadow_mut(),
            )
            .unwrap_or_default();
        // Only the cursor moved: refreshed as pen strokes are, and settled later (D96).
        let pointer_only = !damage.is_empty()
            && match (self.cursor_rect, cursor_rect) {
                (None, None) => false,
                (a, b) => {
                    let area = [a, b].into_iter().flatten().reduce(rect_union);
                    area.is_some_and(|area| damage.iter().all(|d| rect_contains(&area, d)))
                }
            };
        self.cursor_rect = cursor_rect;
        let remap = std::mem::take(&mut self.remap);
        if remap {
            damage = vec![self.screen.full()];
        }
        let full = std::mem::take(&mut self.full);
        let pointer_only = pointer_only && !remap && !full;
        let quality = if full {
            Quality::Full
        } else {
            self.policy.quality(now)
        };
        let update = self.screen.update_measured(&damage, quality);
        let mut refresh = self.policy.classify(
            now,
            Change {
                area: update.area,
                two_level: update.two_level,
                color: update.color,
                pointer: pointer_only,
            },
        );
        if full {
            refresh.class = RefreshClass::Full;
            self.policy.full_done();
            self.fast_rects.clear();
            self.fast_again.clear();
        } else if refresh.class == RefreshClass::Fast && self.policy.fast_pending() {
            // Mapped at two levels: everything mapped, not only what changed, needs its settle
            // pass, since a pixel whose two-level value matched the screen was not committed.
            let mapped = if quality == Quality::Fast1Bit {
                &damage
            } else {
                &update.rects
            };
            for &r in mapped {
                crate::screen::add_rect(&mut self.fast_rects, r);
            }
            if self.fast_rects.len() > 64 {
                self.fast_rects = vec![self.screen.full()];
            }
            if quality != Quality::Fast1Bit {
                for &r in &update.rects {
                    crate::screen::add_rect(&mut self.fast_again, r);
                }
                if self.fast_again.len() > 64 {
                    self.fast_again = vec![self.screen.full()];
                }
            }
        }
        self.commit(now, &update.rects, refresh);
        let output = self.output.clone();
        for window in self.space.elements() {
            window.send_frame(&output, now, Some(Duration::ZERO), |_, _| {
                Some(output.clone())
            });
        }
        // Layer surfaces (the shell's bar, panels and sheets) wait for frames too, or they
        // never draw again after their first picture.
        for layer in layer_map_for_output(&output).layers() {
            layer.send_frame(&output, now, Some(Duration::ZERO), |_, _| {
                Some(output.clone())
            });
        }
        self.space.refresh();
        self.popups.cleanup();
    }

    /// Commit a plain screen of `color`, for a full refresh on a `clean = blank` or
    /// `clean = flash` panel (D79, D83). It is held for `clean_hold_ms` (or `settle_ms`, at least
    /// 200 ms), so the driver draws it whole before the next; the picture follows the last.
    fn blank(&mut self, now: Duration, color: u32) {
        let full = self.screen.full();
        self.screen.shadow_mut().fill(color);
        self.screen.forget_shown();
        let update = self.screen.update_measured(&[full], Quality::Full);
        let mut refresh = self.policy.classify(
            now,
            Change {
                area: update.area,
                two_level: update.two_level,
                color: update.color,
                pointer: false,
            },
        );
        refresh.class = RefreshClass::Full;
        self.commit(now, &update.rects, refresh);
        // Everything is rendered and committed again once the blank screen has been shown.
        self.draw.reset();
        self.screen.forget_shown();
        self.remap = true;
        self.full = true;
        self.pending = true;
        let hold = match self.screen.panel().refresh.clean_hold_ms {
            0 => self.policy.config().settle.max(Duration::from_millis(200)),
            ms => Duration::from_millis(ms.into()),
        };
        self.blank_until = Some(now + hold);
    }

    /// Size of the turned and scaled picture, in which windows are laid out.
    pub fn logical_size(&self) -> (f64, f64) {
        let (w, h) = self.screen.size();
        let (w, h) = self.rotation.logical_size((w as f64, h as f64));
        let s = self.size.scale();
        (w / s, h / s)
    }

    /// The point of the turned and scaled picture shown at a panel point.
    pub fn panel_to_logical(&self, p: (f64, f64)) -> Point<f64, Logical> {
        let (w, h) = self.screen.size();
        let (x, y) = self.rotation.to_logical(p, (w as f64, h as f64));
        let s = self.size.scale();
        (x / s, y / s).into()
    }

    /// The cover closed (`true`) or opened. The shell decides whether that sleeps or wakes
    /// (docs/04, "Sleep, cover and battery").
    pub fn set_cover(&mut self, closed: bool) {
        if self.cover != Some(closed) {
            self.cover = Some(closed);
            self.state_changed = true;
        }
    }

    /// Make everything larger or smaller together. Windows get the new size; everything is drawn
    /// again with a clean refresh.
    pub fn set_size(&mut self, size: crate::size::Scale) {
        if size == self.size {
            return;
        }
        self.size = size;
        let scale = size.scale();
        self.output.change_current_state(
            None,
            None,
            Some(smithay::output::Scale::Fractional(scale)),
            None,
        );
        let transform = self.output.current_transform();
        let mut surfaces: Vec<WlSurface> = self
            .space
            .elements()
            .filter_map(|w| w.toplevel().map(|t| t.wl_surface().clone()))
            .collect();
        surfaces.extend(
            layer_map_for_output(&self.output)
                .layers()
                .map(|l| l.wl_surface().clone()),
        );
        for surface in surfaces {
            let own = scale * crate::app_window::target_factor_of(&surface);
            tell_scale(&surface, own, transform);
            for (popup, _) in PopupManager::popups_for_surface(&surface) {
                tell_scale(popup.wl_surface(), own, transform);
            }
        }
        self.window_zone = Rectangle::default();
        self.layout_changed();
        if let Some(touch) = self.seat.get_touch() {
            touch.cancel(self);
        }
        self.touches.clear();
        self.matcher.set_geometry(self.gesture_geometry());
        self.full_refresh();
        self.state_changed = true;
    }

    /// Turn the picture. Windows get the new size; everything is drawn again with a clean
    /// refresh.
    pub fn set_rotation(&mut self, r: Rotation) {
        if r == self.rotation {
            return;
        }
        self.rotation = r;
        self.output
            .change_current_state(None, Some(r.transform()), None, None);
        // Force the windows to be told their turned size.
        self.window_zone = Rectangle::default();
        self.layout_changed();
        if let Some(touch) = self.seat.get_touch() {
            touch.cancel(self);
        }
        self.touches.clear();
        self.matcher.set_geometry(self.gesture_geometry());
        self.full_refresh();
        self.state_changed = true;
    }

    fn gesture_geometry(&self) -> Geometry {
        Geometry {
            size: self.logical_size(),
            // Gestures are matched in layout pixels, which are larger at larger sizes.
            px_per_mm: PX_PER_MM / self.size.scale(),
        }
    }

    /// Use this gestures table from now on.
    pub fn set_gestures(&mut self, table: Table) {
        self.gestures = table;
        self.gestures_changed();
    }

    /// The app in front or the gestures table changed.
    fn gestures_changed(&mut self) {
        let actions = self.gestures.for_app(self.focused_app.as_deref());
        self.matcher.set_actions(actions, self.gestures.edge_size);
    }

    /// Carry out what the gesture matcher said.
    fn gesture_outs(&mut self, outs: Vec<Out>) {
        for out in outs {
            match out {
                Out::Deliver(Touch::Down { slot, at, time }) => self.deliver_down(slot, at, time),
                Out::Deliver(Touch::Motion { slot, at, time }) => {
                    self.deliver_motion(slot, at, time);
                }
                Out::Deliver(Touch::Up { slot, time }) => self.deliver_up(slot, time),
                Out::Act(_, action) => self.gesture_action(action),
            }
        }
    }

    /// Do what a gesture is set to (docs/04 "Actions"). Actions that belong to the shell wait
    /// in [`Koreink::shell_asks`].
    pub fn gesture_action(&mut self, action: Action) {
        match action {
            Action::None => {}
            Action::Back => self.tap_key(KEY_BACK),
            Action::Clean => self.full_refresh(),
            Action::Rotate => self.set_rotation(self.rotation.next()),
            Action::NextRefreshMode => {
                self.settings.mode = match self.settings.mode {
                    Mode::Quality => Mode::Auto,
                    Mode::Auto => Mode::Fast,
                    Mode::Fast => Mode::Fastest,
                    Mode::Fastest => Mode::Quality,
                };
                self.mode_changed();
            }
            other => {
                if self.shell_asks.len() >= MAX_SHELL_ASKS {
                    self.shell_asks.remove(0);
                }
                self.shell_asks.push(other);
                self.state_changed = true;
            }
        }
    }

    /// A key from input device `device` (a Linux key code). Returns `true` when it was a page
    /// button and has been dealt with, so it must not reach the app as it is.
    pub fn page_key(&mut self, device: &str, code: u32, pressed: bool) -> bool {
        let key = (device.to_owned(), code);
        if !pressed && self.learned_held.remove(&key) {
            return true;
        }
        // Power and Page Down together: a screenshot, and no page turn (docs/25).
        if !pressed {
            self.page_down_held.remove(&key);
            if self.chord_keys.remove(&key) {
                return true;
            }
        } else if self.learning.is_none() && self.buttons.is_page_down(device, code) {
            if self.buttons.power_screenshot() && self.power_held.is_some() {
                self.power_held = Some(true);
                self.chord_keys.insert(key);
                self.gesture_action(Action::Screenshot);
                return true;
            }
            self.page_down_held.insert(key.clone());
        }
        if pressed && let Some((since, taken)) = self.learning {
            let now = self.now();
            if now.saturating_sub(since) > LEARN_FOR || taken >= 2 {
                self.learning = None;
                self.state_changed = true;
            } else {
                self.learning = Some((since, taken + 1));
                if taken + 1 >= 2 {
                    self.learning = None;
                    self.state_changed = true;
                }
                if self.learned.len() < 16 {
                    self.learned.push(key.clone());
                }
                self.learned_held.insert(key);
                return true;
            }
        }
        if !pressed {
            return self.presses.release(device, code);
        }
        let now = Situation {
            rotation: self.rotation,
            rtl: self.rtl_book,
        };
        match self.buttons.meaning(device, code, now) {
            Meaning::Page(page) => {
                let t = self.now();
                let sends = self.presses.press(t, device, code, page);
                self.page_turned();
                self.send_keys(sends);
                true
            }
            Meaning::Already(_) => {
                self.page_turned();
                false
            }
            Meaning::Other => false,
        }
    }

    /// The power key. With Power and Page Down on (docs/25), the device sleeps or wakes when
    /// the key is let go, unless Page Down was pressed with it, which takes a screenshot; with
    /// it off, as soon as it is pressed.
    pub fn power_key(&mut self, pressed: bool) {
        if !self.buttons.power_screenshot() {
            self.power_held = None;
            if pressed {
                self.gesture_action(Action::Sleep);
            }
            return;
        }
        if pressed {
            let chord = !self.page_down_held.is_empty();
            if chord {
                // Page Down, pressed first, turned its page already; held, it turns no more, and
                // its release goes nowhere. A button whose device sends Page Down itself keeps
                // its release, so the app does not see it stuck.
                let held: Vec<(String, u32)> = self.page_down_held.drain().collect();
                for (device, code) in held {
                    if self.presses.release(&device, code) {
                        self.chord_keys.insert((device, code));
                    }
                }
                self.gesture_action(Action::Screenshot);
            }
            self.power_held = Some(chord);
        } else {
            // A release with no press seen, as when waking lost the press, still sleeps or wakes.
            if !self.power_held.take().unwrap_or(false) {
                self.gesture_action(Action::Sleep);
            }
        }
    }

    /// A key from input device `device` while the device is a drawing tablet (docs/25): a page
    /// button or a volume key set to send the computer a key does so, and nothing more. True
    /// when it was sent. The power key never goes to the computer.
    pub fn tablet_key(&mut self, device: &str, code: u32, pressed: bool) -> bool {
        const KEY_VOLUMEDOWN: u32 = 114;
        const KEY_VOLUMEUP: u32 = 115;
        if self.pen_out.is_none() {
            return false;
        }
        let now = Situation {
            rotation: self.rotation,
            rtl: self.rtl_book,
        };
        let button = match (code, self.buttons.meaning(device, code, now)) {
            (_, Meaning::Page(Page::Next) | Meaning::Already(Page::Next)) => {
                koreink_usb::TabletButton::Next
            }
            (_, Meaning::Page(Page::Previous) | Meaning::Already(Page::Previous)) => {
                koreink_usb::TabletButton::Previous
            }
            (KEY_VOLUMEUP, Meaning::Other) => koreink_usb::TabletButton::VolumeUp,
            (KEY_VOLUMEDOWN, Meaning::Other) => koreink_usb::TabletButton::VolumeDown,
            _ => return false,
        };
        self.pen_out
            .as_mut()
            .is_some_and(|out| out.button(button, pressed))
    }

    /// An app turned a page by itself (`page-turned`, docs/03): a natural break like a page
    /// button, and the app's next picture goes to the whole screen, not only the lines that
    /// changed, so the margins and status line are redrawn with the text.
    pub fn app_page_turned(&mut self) {
        self.page_turned();
        self.whole_on_commit = true;
    }

    /// A page turn is a natural break. A clean refresh it calls for waits for the app's new page.
    fn page_turned(&mut self) {
        let now = self.now();
        if self.policy.natural_break(now, Break::Page) {
            let pending = self.pending;
            self.full_refresh();
            self.pending = pending;
        }
    }

    fn send_keys(&mut self, sends: Vec<Send>) {
        for Send::Tap(code) in sends {
            self.tap_key(code);
        }
    }

    /// Press and release one key (a Linux key code) for the focused app.
    pub fn tap_key(&mut self, code: u32) {
        let Some(keyboard) = self.seat.get_keyboard() else {
            return;
        };
        let time = u32::try_from(self.now().as_millis()).unwrap_or(u32::MAX);
        for key_state in [KeyState::Pressed, KeyState::Released] {
            keyboard.input::<(), _>(
                self,
                (code + 8).into(),
                key_state,
                SERIAL_COUNTER.next_serial(),
                time,
                |_, _, _| FilterResult::Forward,
            );
        }
    }

    /// A finger touched the panel at panel point `p`.
    pub fn touch_down(&mut self, slot: i32, p: (f64, f64), time: u32) {
        self.hide_cursor();
        let now = self.now();
        if self.pens.settings.ignore_hand && self.policy.rejects_touch(now) {
            // Palm rejection: ignored while the pen is near (docs/06).
            self.touches.insert(slot, false);
            return;
        }
        if self.touches.is_empty() {
            self.policy.input(now, Input::TouchDown);
        }
        self.touches.insert(slot, true);
        let at = self.panel_to_logical(p);
        let outs = self.matcher.touch(
            now,
            Touch::Down {
                slot,
                at: (at.x, at.y),
                time,
            },
        );
        self.gesture_outs(outs);
    }

    fn deliver_down(&mut self, slot: i32, at: (f64, f64), time: u32) {
        self.frame_wanted = true;
        let location: Point<f64, Logical> = at.into();
        self.note_panel_press(location);
        self.long_press = (self.touches.len() == 1 && self.holds_to_right_click(location))
            .then(|| (slot, location, self.now()));
        let focus = self.surface_under(location);
        if let Some(window) = self.space.element_under(location).map(|(w, _)| w.clone()) {
            self.focus(Some(window));
        }
        if let Some(touch) = self.seat.get_touch() {
            touch.down(
                self,
                focus,
                &smithay::input::touch::DownEvent {
                    slot: Some(slot as u32).into(),
                    location,
                    serial: SERIAL_COUNTER.next_serial(),
                    time,
                },
            );
        }
    }

    /// True when a finger held still at `location` should become a right click: it is on an
    /// app's window, not on the shell's bar or panels, and the app is not one of Kore Ink's own
    /// or KOReader, which use press and hold themselves.
    fn holds_to_right_click(&self, location: Point<f64, Logical>) -> bool {
        if !self.gestures.hold_right_click {
            return false;
        }
        let on_layer = {
            let map = layer_map_for_output(&self.output);
            [Layer::Overlay, Layer::Top]
                .into_iter()
                .any(|l| map.layer_under(l, location).is_some())
        };
        if on_layer {
            return false;
        }
        let Some((window, _)) = self.space.element_under(location) else {
            return false;
        };
        let app = window
            .toplevel()
            .and_then(|t| app_id_of(t.wl_surface()))
            .unwrap_or_default();
        !(app.starts_with("org.koreink.") || app.to_ascii_lowercase().contains("koreader"))
    }

    /// The finger held still: the app gets a right click there instead, and nothing more of
    /// this touch, so a menu with Copy and Paste opens.
    fn right_click(&mut self, at: Point<f64, Logical>) {
        // Told to the surface itself: Smithay's own cancel skips touches already ended with a
        // frame, which this one is.
        if let Some((surface, _)) = self.surface_under(at) {
            let seat = self.seat.clone();
            smithay::input::touch::TouchTarget::cancel(
                &surface,
                &seat,
                self,
                SERIAL_COUNTER.next_serial(),
            );
        }
        self.matcher.reset();
        for to_app in self.touches.values_mut() {
            *to_app = false;
        }
        self.frame_wanted = false;
        let Some(pointer) = self.seat.get_pointer() else {
            return;
        };
        let time = u32::try_from(self.now().as_millis()).unwrap_or(u32::MAX);
        let focus = self.surface_under(at);
        pointer.motion(
            self,
            focus,
            &smithay::input::pointer::MotionEvent {
                location: at,
                serial: SERIAL_COUNTER.next_serial(),
                time,
            },
        );
        for state in [
            smithay::backend::input::ButtonState::Pressed,
            smithay::backend::input::ButtonState::Released,
        ] {
            pointer.button(
                self,
                &smithay::input::pointer::ButtonEvent {
                    button: BTN_RIGHT,
                    state,
                    serial: SERIAL_COUNTER.next_serial(),
                    time,
                },
            );
        }
        pointer.frame(self);
    }

    /// The cursor as it should be drawn now, if it is shown (D96).
    fn cursor_to_draw(&mut self) -> Option<CursorDraw> {
        if !self.mouse.shown {
            return None;
        }
        let at = self.seat.get_pointer()?.current_location();
        let scale = self.output.current_scale().fractional_scale();
        let icon = match self.mouse.image.clone() {
            Some(CursorImageStatus::Hidden) => return None,
            Some(CursorImageStatus::Surface(surface)) if surface.is_alive() => {
                let hot = with_states(&surface, |states| {
                    states
                        .data_map
                        .get::<smithay::input::pointer::CursorImageSurfaceData>()
                        .and_then(|d| d.lock().ok().map(|d| d.hotspot))
                        .unwrap_or_default()
                });
                let top_left = (at - hot.to_f64()).to_physical(scale).to_i32_round();
                return Some(CursorDraw::Surface(surface, top_left));
            }
            Some(CursorImageStatus::Named(icon)) => icon,
            _ => smithay::input::pointer::CursorIcon::Default,
        };
        // Pictures are chosen for the normal size and drawn at the output's scale, so the cursor
        // grows with Settings > Size of everything.
        let shape = self.mouse.shape(icon, crate::mouse::cursor_size())?;
        let hot: Point<f64, Logical> = (f64::from(shape.hot.0), f64::from(shape.hot.1)).into();
        let top_left = (at - hot).to_physical(scale);
        Some(CursorDraw::Picture(shape, top_left))
    }

    /// Hide the cursor: a finger or the pen took over.
    pub fn hide_cursor(&mut self) {
        if self.mouse.hide() {
            self.pending = true;
        }
    }

    /// A mouse or touchpad was used: show the cursor. Only while one is connected: pointer
    /// events from anything else, such as a screen that reports a pen or finger as a pointer,
    /// never bring a cursor up (D96).
    pub fn pointer_used(&mut self) {
        if !self.mouse.devices.is_empty() && self.mouse.show() {
            self.pending = true;
        }
    }

    /// A mouse or touchpad moved the pointer by `delta` in layout pixels. The pointer stays on
    /// the screen; pushed on past the top or bottom edge, it does what that edge's swipe does.
    pub fn pointer_moved_by(&mut self, delta: Point<f64, Logical>, time: u32) {
        self.pointer_used();
        let Some(pointer) = self.seat.get_pointer() else {
            return;
        };
        let (w, h) = self.logical_size();
        let mut to = pointer.current_location() + delta;
        to.x = to.x.clamp(0.0, w - 1.0);
        to.y = to.y.clamp(0.0, h - 1.0);
        let edge = if to.y <= 0.0 {
            Some(crate::mouse::Edge::Top)
        } else if to.y >= h - 1.0 {
            Some(crate::mouse::Edge::Bottom)
        } else {
            None
        };
        let needed = crate::mouse::PUSH_MM * PX_PER_MM / self.size.scale();
        let now = self.now();
        let pushed = self.mouse.push(now, edge, delta.y, needed);
        self.pointer_moved_to(to, time);
        if let Some(edge) = pushed {
            let gesture = match edge {
                crate::mouse::Edge::Top => crate::gesture::Gesture::EdgeTop,
                crate::mouse::Edge::Bottom => crate::gesture::Gesture::EdgeBottom,
            };
            let action = self.matcher.actions().get(gesture).clone();
            self.gesture_action(action);
        }
    }

    /// The pointer is now at `location`, in layout pixels.
    pub fn pointer_moved_to(&mut self, location: Point<f64, Logical>, time: u32) {
        let Some(pointer) = self.seat.get_pointer() else {
            return;
        };
        let under = self.surface_under(location);
        pointer.motion(
            self,
            under,
            &smithay::input::pointer::MotionEvent {
                location,
                serial: SERIAL_COUNTER.next_serial(),
                time,
            },
        );
        pointer.frame(self);
        if self.mouse.shown {
            self.pending = true;
            let now = self.now();
            self.policy.input(now, Input::Pointer);
        }
    }

    /// A mouse button (a Linux button code) was pressed or released.
    pub fn pointer_button(&mut self, button: u32, pressed: bool, time: u32) {
        self.pointer_used();
        let Some(pointer) = self.seat.get_pointer() else {
            return;
        };
        let serial = SERIAL_COUNTER.next_serial();
        if pressed {
            let location = pointer.current_location();
            self.note_panel_press(location);
            let window = self.space.element_under(location).map(|(w, _)| w.clone());
            if window.is_some() {
                self.focus(window);
            }
        }
        pointer.button(
            self,
            &smithay::input::pointer::ButtonEvent {
                button,
                state: if pressed {
                    smithay::backend::input::ButtonState::Pressed
                } else {
                    smithay::backend::input::ButtonState::Released
                },
                serial,
                time,
            },
        );
        pointer.frame(self);
    }

    /// A wheel or two fingers on a touchpad scrolled.
    pub fn pointer_axis(&mut self, frame: smithay::input::pointer::AxisFrame) {
        self.pointer_used();
        let Some(pointer) = self.seat.get_pointer() else {
            return;
        };
        pointer.axis(self, frame);
        pointer.frame(self);
    }

    /// Read `mouse.toml` again and apply it to the mice and touchpads connected now.
    pub fn reload_mouse(&mut self) {
        self.mouse.settings = crate::mouse::settings_path()
            .map(|p| crate::mouse::Settings::load(&p))
            .unwrap_or_default();
        #[cfg(feature = "kms")]
        for device in &mut self.libinput_pointers {
            crate::kms::configure_pointer(device, self.mouse.settings);
        }
        self.state_changed = true;
    }

    /// A pointer device was connected. `touchpad` when it is one.
    pub fn pointer_device_added(&mut self, name: String, touchpad: bool) {
        self.mouse.device_added(name, touchpad);
        self.state_changed = true;
    }

    /// An input device went away; the cursor goes too when it was the last pointer device.
    pub fn pointer_device_removed(&mut self, name: &str) {
        if self.mouse.device_removed(name) {
            self.state_changed = true;
            if self.mouse.devices.is_empty() {
                self.hide_cursor();
            }
        }
    }

    /// While a panel is open (a layer surface that takes the keyboard on demand, such as quick
    /// settings or the Screen panel), say which layer a press landed on, so the shell can close a
    /// panel pressed outside.
    pub fn note_panel_press(&mut self, location: Point<f64, Logical>) {
        let map = layer_map_for_output(&self.output);
        let open = map.layers().any(|l| {
            matches!(l.layer(), Layer::Top | Layer::Overlay)
                && l.cached_state().keyboard_interactivity == KeyboardInteractivity::OnDemand
        });
        if !open {
            return;
        }
        let hit = [Layer::Overlay, Layer::Top]
            .into_iter()
            .find_map(|layer| map.layer_under(layer, location))
            .map(|l| l.namespace().to_owned());
        drop(map);
        if self.panel_presses.len() < 16 {
            self.panel_presses.push(hit);
        }
    }

    /// A finger moved to panel point `p`.
    pub fn touch_motion(&mut self, slot: i32, p: (f64, f64), time: u32) {
        if self.touches.get(&slot) != Some(&true) {
            return;
        }
        let at = self.panel_to_logical(p);
        let now = self.now();
        let outs = self.matcher.touch(
            now,
            Touch::Motion {
                slot,
                at: (at.x, at.y),
                time,
            },
        );
        self.gesture_outs(outs);
    }

    fn deliver_motion(&mut self, slot: i32, at: (f64, f64), time: u32) {
        self.frame_wanted = true;
        let location: Point<f64, Logical> = at.into();
        if let Some((held, from, _)) = self.long_press
            && held == slot
        {
            let slop = HOLD_STILL_MM * PX_PER_MM / self.size.scale();
            if (location.x - from.x).hypot(location.y - from.y) > slop {
                self.long_press = None;
            }
        }
        let focus = self.surface_under(location);
        if let Some(touch) = self.seat.get_touch() {
            touch.motion(
                self,
                focus,
                &smithay::input::touch::MotionEvent {
                    slot: Some(slot as u32).into(),
                    location,
                    time,
                },
            );
        }
    }

    /// A finger lifted.
    pub fn touch_up(&mut self, slot: i32, time: u32) {
        let to_app = self.touches.remove(&slot);
        if self.touches.is_empty() {
            let now = self.now();
            self.policy.input(now, Input::TouchUp);
        }
        if to_app != Some(true) {
            return;
        }
        let now = self.now();
        let outs = self.matcher.touch(now, Touch::Up { slot, time });
        self.gesture_outs(outs);
    }

    fn deliver_up(&mut self, slot: i32, time: u32) {
        self.frame_wanted = true;
        if self.long_press.is_some_and(|(held, _, _)| held == slot) {
            self.long_press = None;
        }
        if let Some(touch) = self.seat.get_touch() {
            touch.up(
                self,
                &smithay::input::touch::UpEvent {
                    slot: Some(slot as u32).into(),
                    serial: SERIAL_COUNTER.next_serial(),
                    time,
                },
            );
        }
    }

    /// The end of a group of touch events.
    pub fn touch_frame(&mut self) {
        if !std::mem::take(&mut self.frame_wanted) {
            return;
        }
        if let Some(touch) = self.seat.get_touch() {
            touch.frame(self);
        }
    }

    /// The touches so far were not meant for the app.
    pub fn touch_cancel(&mut self) {
        self.long_press = None;
        self.matcher.reset();
        self.frame_wanted = false;
        if let Some(touch) = self.seat.get_touch() {
            touch.cancel(self);
        }
        self.touches.clear();
        let now = self.now();
        self.policy.input(now, Input::TouchUp);
    }

    /// The tablet and tool handles for an event, created when first seen. Vendor and product IDs
    /// and the device path pass to apps unchanged (docs/06). While the side button erases, a pen
    /// is its eraser.
    fn pen_handles(
        &mut self,
        tablet: &TabletDescriptor,
        tool: &TabletToolDescriptor,
    ) -> (TabletHandle, TabletToolHandle) {
        let seat = self.seat.tablet_seat();
        let dh = self.dh.clone();
        let t = seat
            .get_tablet(tablet)
            .unwrap_or_else(|| seat.add_tablet::<Koreink>(&dh, tablet));
        let tool = if self.erasing {
            eraser_of(tool)
        } else {
            tool.clone()
        };
        let tool = seat.add_tool::<Koreink>(self, &dh, &tool);
        (t, tool)
    }

    /// The saved name of a pen device (docs/06 "Save per device").
    pub fn pen_key(tablet: &TabletDescriptor) -> String {
        crate::pen::device_key(tablet.usb_id, &tablet.name)
    }

    /// A pen device appeared; `built_in` when it is part of the screen.
    pub fn pen_device_added(&mut self, tablet: &TabletDescriptor, built_in: bool) {
        let key = Self::pen_key(tablet);
        let device = crate::pen::Device {
            name: tablet.name.clone(),
            built_in,
        };
        if self.pens.devices.get(&key) != Some(&device) && self.pens.add(key, device) {
            self.state_changed = true;
        }
    }

    /// A pen device went away.
    pub fn pen_device_removed(&mut self, tablet: &TabletDescriptor) {
        if self.pens.devices.remove(&Self::pen_key(tablet)).is_some() {
            self.state_changed = true;
        }
    }

    /// Where the pen really is: its calibration applied to panel point `p`, kept on the panel.
    fn pen_place(&self, tablet: &TabletDescriptor, p: (f64, f64)) -> (f64, f64) {
        let (x, y) = self.pens.map_for(&Self::pen_key(tablet)).apply(p);
        let (w, h) = self.screen.size();
        (
            x.clamp(0.0, (w as f64 - 1.0).max(0.0)),
            y.clamp(0.0, (h as f64 - 1.0).max(0.0)),
        )
    }

    /// Where panel point `p` is on the page as the person sees it, 0 to 1 each way, and the
    /// page's width for each unit of height: for the drawing tablet.
    fn page_point(&self, p: (f64, f64)) -> ((f64, f64), f64) {
        let at = self.panel_to_logical(p);
        let (w, h) = self.logical_size();
        if w <= 0.0 || h <= 0.0 {
            return ((0.0, 0.0), 1.0);
        }
        ((at.x / w, at.y / h), w / h)
    }

    /// Start or stop sending the pen to the computer.
    pub fn set_pen_out(&mut self, out: Option<crate::pen_out::PenOut>) {
        if let Some(old) = &mut self.pen_out {
            old.leave();
        }
        self.pen_out = out;
    }

    /// The pen came near the panel at panel point `p`, or left. While it is near, and for a
    /// moment after, touches are a resting hand (docs/06 "Palm rejection"), unless Ignore Hand
    /// While Writing is off.
    pub fn pen_proximity(
        &mut self,
        tablet: &TabletDescriptor,
        tool: &TabletToolDescriptor,
        p: (f64, f64),
        near: bool,
        time: u32,
    ) {
        let now = self.now();
        let p = self.pen_place(tablet, p);
        if self.pen_out.is_some() {
            let (at, ratio) = self.page_point(p);
            if let Some(out) = &mut self.pen_out {
                out.near(near, at, ratio);
            }
            self.policy
                .input(now, if near { Input::PenIn } else { Input::PenOut });
            return;
        }
        let (t, handle) = self.pen_handles(tablet, tool);
        if near {
            self.hide_cursor();
            self.policy.input(now, Input::PenIn);
            if self.pens.settings.ignore_hand {
                if self.touches.values().any(|to_app| *to_app)
                    && let Some(touch) = self.seat.get_touch()
                {
                    touch.cancel(self);
                }
                for to_app in self.touches.values_mut() {
                    *to_app = false;
                }
                self.matcher.reset();
            }
            let location = self.panel_to_logical(p);
            self.pen_at = Some(location);
            self.pen_speed_up(location);
            if let Some(focus) = self.surface_under(location) {
                handle.proximity_in(location, focus, &t, SERIAL_COUNTER.next_serial(), time);
            }
        } else {
            self.policy.input(now, Input::PenOut);
            self.pen_speed_until = Some(now + PEN_SPEED_HOLD);
            self.pen_grab = None;
            self.pen_at = None;
            self.pen_down = false;
            handle.proximity_out(time);
            // An eraser held by the side button ends with the stroke's tool.
            self.erasing = false;
        }
    }

    /// The pen moved, or its pressure, tilt or distance changed.
    pub fn pen_motion(
        &mut self,
        tablet: &TabletDescriptor,
        tool: &TabletToolDescriptor,
        p: (f64, f64),
        axes: PenAxes,
        time: u32,
    ) {
        let p = self.pen_place(tablet, p);
        if self.pen_out.is_some() {
            let (at, ratio) = self.page_point(p);
            let pressure = axes.pressure.map(|v| self.pens.settings.pressure.apply(v));
            if let Some(out) = &mut self.pen_out {
                out.moved(at, pressure, ratio);
            }
            return;
        }
        let (t, handle) = self.pen_handles(tablet, tool);
        if let Some(v) = axes.pressure {
            handle.pressure(self.pens.settings.pressure.apply(v));
        }
        if let Some(v) = axes.tilt {
            handle.tilt(v);
        }
        if let Some(v) = axes.distance {
            handle.distance(v);
        }
        // Only while it touches: a pen in the air draws nothing.
        if self.pen_grab.is_some() {
            let now = self.now();
            self.pen_trail.push_back((now, p));
            while self
                .pen_trail
                .front()
                .is_some_and(|(t, _)| *t + PEN_REST < now)
            {
                self.pen_trail.pop_front();
            }
        }
        let location = self.panel_to_logical(p);
        self.pen_at = Some(location);
        let focus = match &self.pen_grab {
            Some(grab) => Some(grab.clone()),
            None => self.surface_under(location),
        };
        handle.motion(location, focus, &t, SERIAL_COUNTER.next_serial(), time);
    }

    /// The pen tip touched the panel or lifted.
    pub fn pen_tip(
        &mut self,
        tablet: &TabletDescriptor,
        tool: &TabletToolDescriptor,
        p: (f64, f64),
        down: bool,
        time: u32,
    ) {
        let p = self.pen_place(tablet, p);
        if self.pen_out.is_some() {
            let (at, ratio) = self.page_point(p);
            if let Some(out) = &mut self.pen_out {
                out.moved(at, None, ratio);
                out.tip(down, ratio);
            }
            let now = self.now();
            self.policy.input(now, Input::PenIn);
            return;
        }
        let (_, handle) = self.pen_handles(tablet, tool);
        if down {
            if self.pens.capture {
                self.pens.last_tip = Some(Self::pen_key(tablet));
            }
            let location = self.panel_to_logical(p);
            self.pen_grab = self.surface_under(location);
            self.pen_trail.push_back((self.now(), p));
            self.pen_speed_up(location);
            if let Some(window) = self.space.element_under(location).map(|(w, _)| w.clone()) {
                self.focus(Some(window));
            }
            handle.tip_down(SERIAL_COUNTER.next_serial(), time);
        } else {
            handle.tip_up(time);
            self.pen_grab = None;
        }
        self.pen_down = down;
        let now = self.now();
        self.policy.input(now, Input::PenIn);
    }

    /// A button on the pen, as Side Button says (docs/06): erase while held, a right click, or
    /// nothing. An eraser's own buttons pass unchanged.
    pub fn pen_button(
        &mut self,
        tablet: &TabletDescriptor,
        tool: &TabletToolDescriptor,
        button: u32,
        pressed: bool,
        time: u32,
    ) {
        use crate::pen::SideButton;
        if self.pen_out.is_some() {
            let ratio = self.page_point((0.0, 0.0)).1;
            if let Some(out) = &mut self.pen_out {
                out.barrel(pressed, ratio);
            }
            return;
        }
        let is_pen = tool.tool_type == TabletToolType::Pen;
        let button = match self.pens.settings.side_button {
            _ if !is_pen => button,
            SideButton::Nothing => return,
            SideButton::RightClick => BTN_STYLUS,
            SideButton::Erase => {
                if pressed != self.erasing {
                    self.swap_eraser(tablet, tool, pressed, time);
                }
                return;
            }
        };
        let (_, handle) = self.pen_handles(tablet, tool);
        let state = if pressed {
            smithay::backend::input::ButtonState::Pressed
        } else {
            smithay::backend::input::ButtonState::Released
        };
        handle.button(button, state, SERIAL_COUNTER.next_serial(), time);
    }

    /// Turn the pen into its eraser (`on`) or back, where the pen is: apps see one tool leave and
    /// the other arrive, with the tip still down if it was.
    fn swap_eraser(
        &mut self,
        tablet: &TabletDescriptor,
        tool: &TabletToolDescriptor,
        on: bool,
        time: u32,
    ) {
        let (_, old) = self.pen_handles(tablet, tool);
        let at = self.pen_at;
        let down = self.pen_down;
        if at.is_some() {
            if down {
                old.tip_up(time);
            }
            old.proximity_out(time);
        }
        self.erasing = on;
        let Some(location) = at else {
            return;
        };
        let (t, new) = self.pen_handles(tablet, tool);
        let focus = match &self.pen_grab {
            Some(grab) => Some(grab.clone()),
            None => self.surface_under(location),
        };
        if let Some(focus) = focus {
            new.proximity_in(location, focus, &t, SERIAL_COUNTER.next_serial(), time);
            if down {
                new.tip_down(SERIAL_COUNTER.next_serial(), time);
            }
        }
    }

    /// Start or stop collecting calibration taps (docs/06): while collecting, the pen's
    /// positions pass unmapped, so the shell sees where the pen really reports.
    pub fn pen_calibrate_start(&mut self) {
        self.pens.start();
        self.state_changed = true;
    }

    /// Stop collecting and drop a calibration being tried.
    pub fn pen_calibrate_cancel(&mut self) {
        self.pens.cancel();
        self.state_changed = true;
    }

    /// Fit five taps to their crosses, both given as points of the turned picture (the shell's
    /// full-screen page), and try the map for 15 seconds unless a tap must be made again.
    pub fn pen_calibrate_fit(
        &mut self,
        points: &[[f64; 4]],
    ) -> Result<(String, crate::pen::Fit), crate::ipc::ErrorCode> {
        use crate::ipc::ErrorCode;
        let key = self.pens.last_tip.clone().ok_or(ErrorCode::NotYet)?;
        if !self.pens.capture || !self.pens.devices.get(&key).is_some_and(|d| d.built_in) {
            return Err(ErrorCode::NotYet);
        }
        let (w, h) = self.screen.size();
        let size = (w as f64, h as f64);
        let s = self.size.scale();
        let to_panel = |x: f64, y: f64| self.rotation.to_panel((x * s, y * s), size);
        let aim: Vec<_> = points.iter().map(|p| to_panel(p[0], p[1])).collect();
        let raw: Vec<_> = points.iter().map(|p| to_panel(p[2], p[3])).collect();
        let fit = crate::pen::fit(&raw, &aim, PX_PER_MM).ok_or(ErrorCode::BadValue)?;
        if fit.redo.is_none() {
            let now = self.now();
            self.pens.try_map(key.clone(), fit.map, now);
        }
        self.state_changed = true;
        Ok((key, fit))
    }

    /// Read `pen.toml` again (after the shell changes it). Ends collecting and any trial.
    pub fn reload_pen(&mut self, settings: crate::pen::Settings) {
        self.pens.reload(settings);
        self.state_changed = true;
    }

    /// The pen part of the state: devices, and calibration under way.
    fn pen_json(&self) -> Value {
        let devices: Vec<Value> = self
            .pens
            .devices
            .iter()
            .map(|(key, d)| {
                json!({
                    "key": key,
                    "name": d.name,
                    "built_in": d.built_in,
                    "calibrated": self.pens.settings.maps.contains_key(key),
                })
            })
            .collect();
        json!({
            "devices": devices,
            "collecting": self.pens.capture,
            "trying": self.pens.trial.as_ref().map(|(k, _)| k.clone()),
        })
    }

    /// The surface under a point of the turned picture, with its origin.
    pub fn surface_under(
        &self,
        location: Point<f64, Logical>,
    ) -> Option<(WlSurface, Point<f64, Logical>)> {
        let layers = layer_map_for_output(&self.output);
        // The permission dialog takes every touch while it is up (docs/18), except those on the
        // on-screen keyboard the compositor started, which types into the dialog.
        if let Some(d) = layers.layers().find(|l| crate::lock::is_dialog(l)) {
            let keyboard = layers
                .layers()
                .filter(|l| crate::lock::types_into_dialog(l))
                .find_map(|l| {
                    let loc = layers.layer_geometry(l)?.loc;
                    l.surface_under(location - loc.to_f64(), WindowSurfaceType::ALL)
                        .map(|(s, p)| (s, (p + loc).to_f64()))
                });
            if keyboard.is_some() {
                return keyboard;
            }
            let loc = layers.layer_geometry(d)?.loc;
            return d
                .surface_under(location - loc.to_f64(), WindowSurfaceType::ALL)
                .map(|(s, p)| (s, (p + loc).to_f64()));
        }
        let layer_at = |layer: Layer| {
            layers.layer_under(layer, location).and_then(|l| {
                let loc = layers.layer_geometry(l)?.loc;
                l.surface_under(location - loc.to_f64(), WindowSurfaceType::ALL)
                    .map(|(s, p)| (s, (p + loc).to_f64()))
            })
        };
        if let Some(hit) = layer_at(Layer::Overlay).or_else(|| layer_at(Layer::Top)) {
            return Some(hit);
        }
        let window = self
            .space
            .element_under(location)
            .and_then(|(window, loc)| {
                window
                    .surface_under(
                        location - loc.to_f64(),
                        smithay::desktop::WindowSurfaceType::ALL,
                    )
                    .map(|(s, p)| (s, (p + loc).to_f64()))
            });
        window
            .or_else(|| layer_at(Layer::Bottom))
            .or_else(|| layer_at(Layer::Background))
    }

    /// Smithay lays layers out in the order they were mapped, so a layer that keeps out of the
    /// others' room, such as the permission dialog, mapped before the on-screen keyboard came up
    /// was still laid out under the keys (2.0.2). Such layers go after every layer that takes
    /// room, so the room they get leaves the keyboard and the top bar out.
    fn room_takers_first(&mut self) {
        use smithay::wayland::shell::wlr_layer::ExclusiveZone;
        let mut map = layer_map_for_output(&self.output);
        let layers: Vec<LayerSurface> = map.layers().cloned().collect();
        let Some(last) = layers
            .iter()
            .rposition(|l| matches!(l.cached_state().exclusive_zone, ExclusiveZone::Exclusive(_)))
        else {
            return;
        };
        let early: Vec<LayerSurface> = layers
            .iter()
            .take(last)
            .filter(|l| l.cached_state().exclusive_zone == ExclusiveZone::Neutral)
            .cloned()
            .collect();
        for l in &early {
            map.unmap_layer(l);
        }
        for l in &early {
            let _ = map.map_layer(l);
        }
    }

    /// Lay out layer surfaces again and give windows the room left. Windows are told their new
    /// size when it changed, for example when the on-screen keyboard appears.
    fn layout_changed(&mut self) {
        self.room_takers_first();
        let zone = {
            let mut map = layer_map_for_output(&self.output);
            map.arrange();
            map.non_exclusive_zone()
        };
        if zone == self.window_zone {
            return;
        }
        self.window_zone = zone;
        let windows: Vec<AppWindow> = self.space.elements().cloned().collect();
        for w in windows {
            let loc = w.toplevel().map_or(zone.loc, |t| self.area_for(t).loc);
            self.space.map_element(w.clone(), loc, false);
            if let Some(t) = w.toplevel() {
                self.configure_full(t);
                t.send_pending_configure();
            }
        }
        self.pending = true;
    }

    /// Lay out again after the lock hid or showed surfaces.
    pub(crate) fn relayout(&mut self) {
        self.layout_changed();
        self.pending = true;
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
            // A new adapter learns the mode and app in front at once.
            self.mode_changed();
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
            self.natural_break(Break::Wake);
        }
    }

    /// Switch to virtual terminal `vt`, on backends that have them.
    pub fn change_vt(&mut self, vt: i32) {
        self.presenter.change_vt(vt);
    }

    /// A full clean refresh: everything is mapped and committed again.
    pub fn full_refresh(&mut self) {
        self.full = true;
        self.clean_screens = self.screen.panel().refresh.clean.screens().to_vec();
        if !self.cleaning {
            self.cleaning = true;
            self.state_changed = true;
        }
        self.screen.forget_shown();
        self.draw.reset();
        self.remap = true;
        self.pending = true;
    }

    /// An app's own size changed (D102): its windows get it now.
    pub fn app_size_changed(&mut self, app_id: &str) {
        let toplevels: Vec<ToplevelSurface> = self
            .space
            .elements()
            .filter_map(|w| w.toplevel().cloned())
            .filter(|t| app_id_of(t.wl_surface()).as_deref() == Some(app_id))
            .collect();
        for t in toplevels {
            self.apply_app_size(&t);
        }
        self.state_changed = true;
    }

    /// Give the app owning `toplevel` its own size (D102): Smithay's client scale for its
    /// client, its window size in its own units, and a preferred scale that keeps its drawing at
    /// the panel's own pixels, so nothing is stretched.
    fn apply_app_size(&mut self, toplevel: &ToplevelSurface) {
        let surface = toplevel.wl_surface();
        let k = self.settings.app_size(app_id_of(surface).as_deref());
        let Some(client) = surface.client() else {
            return;
        };
        let Some(data) = client.get_data::<ClientState>() else {
            return;
        };
        let c = 1.0 / k;
        if (data.target_scale() - c).abs() < 1e-9 {
            return;
        }
        let transform = self.output.current_transform();
        let scale = self.size.scale() * k;
        tell_scale(surface, scale, transform);
        for (popup, _) in PopupManager::popups_for_surface(surface) {
            tell_scale(popup.wl_surface(), scale, transform);
        }
        let now = (data.client_scale() - c).abs() < 1e-9;
        if now || !toplevel.is_initial_configure_sent() {
            // Nothing drawn at another size yet: input and the picture follow at once.
            data.set_waiting(None);
            data.compositor.set_client_scale(c);
            // wl_output's scale and xdg-output's size for that client follow its client scale.
            self.output.change_current_state(None, None, None, None);
            self.configure_full(toplevel);
            if toplevel.is_initial_configure_sent() {
                toplevel.send_configure();
            }
        } else {
            // The app draws at its new size only once it answers this configure, so input
            // switches then too, and stays as it is for an app that never answers (D104).
            data.set_waiting(Some(WaitingScale {
                scale: c,
                serial: None,
            }));
            self.configure_full(toplevel);
            let serial = toplevel.send_configure();
            data.set_waiting(Some(WaitingScale {
                scale: c,
                serial: Some(serial),
            }));
        }
        self.pending = true;
    }

    /// The app answered a configure: if it was the one asking for its new size, input and its
    /// picture switch to that size now (D104).
    fn app_took_configure(&mut self, surface: &WlSurface, serial: Serial) {
        let Some(client) = surface.client() else {
            return;
        };
        let Some(data) = client.get_data::<ClientState>() else {
            return;
        };
        let Some(WaitingScale {
            scale,
            serial: Some(asked),
        }) = data.waiting()
        else {
            return;
        };
        if !serial.is_no_older_than(&asked) {
            return;
        }
        data.set_waiting(None);
        data.compositor.set_client_scale(scale);
        self.output.change_current_state(None, None, None, None);
        self.pending = true;
        self.state_changed = true;
    }

    /// The mode for the app in front: its own, or the one for all apps. Tells the policy and the
    /// adapter.
    pub fn mode_changed(&mut self) {
        let mode = self.settings.effective_mode(self.focused_app.as_deref());
        let pen = self.settings.effective_pen(self.focused_app.as_deref());
        self.policy.set_mode(mode);
        self.policy.set_pen_app(pen);
        if let Some(a) = self.adapter.as_mut()
            && a.mode(
                mode,
                self.focused_app.as_deref(),
                pen,
                !self.settings.pen_saves_battery,
            )
            .is_err()
        {
            self.adapter = None;
        }
        // The app in front may have its own colors too.
        self.settings_changed();
    }

    /// Ask for a table for the current settings. The event loop builds it.
    pub fn settings_changed(&mut self) {
        let tone = self.settings.effective_tone(self.focused_app.as_deref());
        if self.screen.lut().tone() != tone {
            self.table_wanted = Some(tone);
        }
        self.state_changed = true;
    }

    /// A table built off the main thread is ready.
    pub fn table_ready(&mut self, lut: Lut) {
        if lut.tone() != self.settings.effective_tone(self.focused_app.as_deref()) {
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
        let tone_word = |m: ColorMode| match m {
            ColorMode::Natural => "natural",
            ColorMode::Vivid => "vivid",
            ColorMode::Gray => "gray",
        };
        let tone_mode = tone_word(tone.mode);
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
                    "fullscreen": is_fullscreen(toplevel),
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
        m.insert("pen_drawing".into(), json!(self.settings.pen));
        m.insert("pen_boost".into(), json!(!self.settings.pen_saves_battery));
        m.insert(
            "tone".into(),
            json!({"value": tone_mode, "strength": tone.strength, "contrast": tone.contrast}),
        );
        // The app in front's own settings, which the Screen panel shows under This App.
        if let Some(app) = self.focused_app.as_deref() {
            let mut own = Map::new();
            own.insert("app_id".into(), json!(app));
            if let Some(mode) = self.settings.app_modes.get(app) {
                own.insert("mode".into(), json!(mode.as_str()));
            }
            if let Some(pen) = self.settings.app_pen.get(app) {
                own.insert("pen_drawing".into(), json!(pen));
            }
            own.insert("size".into(), json!(self.settings.app_size(Some(app))));
            if let Some(t) = self.settings.app_tones.get(app) {
                own.insert(
                    "tone".into(),
                    json!({"value": tone_word(t.mode), "strength": t.strength, "contrast": t.contrast}),
                );
            }
            m.insert("app".into(), Value::Object(own));
        }
        m.insert(
            "clean_every".into(),
            json!(self.policy.config().full_every_pages),
        );
        let chosen = self.buttons.chosen();
        let chosen_json: serde_json::Map<String, Value> = chosen
            .devices
            .iter()
            .map(|(name, c)| {
                (
                    name.clone(),
                    json!({"next": c.next, "previous": c.previous, "reverse": c.reverse}),
                )
            })
            .collect();
        m.insert(
            "page_buttons".into(),
            json!({
                "built_in": self.buttons.built_in_devices(),
                "preview": self
                    .buttons
                    .preview()
                    .iter()
                    .map(|p| json!({
                        "seen": p.seen.iter().map(|(x, y)| json!([x, y])).collect::<Vec<_>>(),
                        "next": p.next,
                    }))
                    .collect::<Vec<_>>(),
                "devices": self.key_devices,
                "follow": chosen.follow,
                "chosen": chosen_json,
                "learning": self.learning.is_some(),
            }),
        );
        m.insert("pen".into(), self.pen_json());
        m.insert(
            "mouse".into(),
            json!({
                "devices": self.mouse.devices,
                "touchpad": !self.mouse.touchpads.is_empty(),
                "speed": self.mouse.settings.speed.word(),
                "left_handed": self.mouse.settings.left_handed,
                "natural": self.mouse.settings.natural,
                "tap": self.mouse.settings.tap,
                "shown": self.mouse.shown,
            }),
        );
        m.insert("rotation".into(), json!(self.rotation.degrees()));
        m.insert("scale".into(), json!(self.size.scale()));
        if let Some(closed) = self.cover {
            m.insert(
                "cover".into(),
                json!(if closed { "closed" } else { "open" }),
            );
        }
        m.insert("size".into(), json!([w, h]));
        m.insert("simulate".into(), json!(self.simulate));
        m.insert("commits".into(), json!(self.commits.total));
        m.insert("windows".into(), Value::Array(windows));
        m.insert("idle".into(), json!(self.idle));
        m.insert("cleaning".into(), json!(self.cleaning));
        // Reading mode (docs/18): how many apps wait hidden, never which.
        m.insert(
            "lock".into(),
            json!({
                "locked": self.lock.locked,
                "reading": self.lock.locked && self.lock.reading,
                "checking": self.lock.checking,
                "hidden": self.hidden_count(),
                "tried": match self.lock.tried {
                    None => Value::Null,
                    Some(crate::lock::Tried::Wrong) => json!("wrong"),
                    Some(crate::lock::Tried::Failed) => json!("failed"),
                },
            }),
        );
        m
    }

    /// The window of `app_id`, or the top one.
    pub fn find_window(&self, app_id: Option<&str>) -> Option<AppWindow> {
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
    pub fn focus(&mut self, window: Option<AppWindow>) {
        // While locked, an ordinary app's window never takes the keyboard (docs/18).
        let window = window.filter(|w| w.toplevel().is_some_and(|t| self.may_show(t.wl_surface())));
        // The permission dialog keeps the keyboard while it is up.
        if self.dialog_layer().is_some() {
            return;
        }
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

    /// Where a window goes: the room the bar and keyboard leave, or the whole screen for an app
    /// that asked to be full screen (a reader, a video).
    fn area_for(&self, toplevel: &ToplevelSurface) -> Rectangle<i32, Logical> {
        if is_fullscreen(toplevel) {
            self.space
                .output_geometry(&self.output)
                .unwrap_or(self.window_zone)
        } else {
            self.window_zone
        }
    }

    /// An app went into or out of full screen: it moves and is told its new size, and the shell
    /// hears of it, since it hides the bar over a full-screen app.
    fn full_screen_changed(&mut self, surface: &ToplevelSurface) {
        self.configure_full(surface);
        if surface.is_initial_configure_sent() {
            surface.send_configure();
        }
        let window = self
            .space
            .elements()
            .find(|w| w.toplevel().is_some_and(|t| t == surface))
            .cloned();
        if let Some(w) = window {
            let loc = self.area_for(surface).loc;
            self.space.map_element(w, loc, false);
        }
        self.pending = true;
        self.state_changed = true;
    }

    /// Size and states every app window gets: the whole panel, maximized and active.
    fn configure_full(&self, toplevel: &ToplevelSurface) {
        let area = self.area_for(toplevel);
        // In the app's own units, which its own size makes fewer or more (D102).
        let size = area
            .size
            .to_f64()
            .downscale(crate::app_window::target_factor_of(toplevel.wl_surface()))
            .to_i32_round::<i32>();
        let size = (size.w.max(1), size.h.max(1));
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
    /// Who the client is: only programs the compositor started itself are trusted (docs/18).
    pub trust: crate::lock::Trust,
    /// A new app size the app has not taken yet (D104): the client scale it gets, and the
    /// configure that asks for it. Input and the app's picture switch together when the app
    /// answers that configure.
    waiting: std::sync::Mutex<Option<WaitingScale>>,
}

/// A client scale waiting for the app to answer a configure (D104).
#[derive(Debug, Clone, Copy)]
struct WaitingScale {
    scale: f64,
    serial: Option<Serial>,
}

impl ClientState {
    /// Smithay's client scale for this client: 1 over the app's own size (D102).
    pub fn client_scale(&self) -> f64 {
        self.compositor.client_scale()
    }

    /// The client scale the app is moving to: the one waiting for it, or else its own (D104).
    pub fn target_scale(&self) -> f64 {
        self.waiting()
            .map_or_else(|| self.client_scale(), |w| w.scale)
    }

    fn waiting(&self) -> Option<WaitingScale> {
        self.waiting.lock().ok().and_then(|w| *w)
    }

    fn set_waiting(&self, waiting: Option<WaitingScale>) {
        if let Ok(mut w) = self.waiting.lock() {
            *w = waiting;
        }
    }

    /// Data for a client the compositor connected itself.
    pub fn trusted(trust: crate::lock::Trust) -> ClientState {
        ClientState {
            trust,
            ..ClientState::default()
        }
    }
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

    /// Smithay 0.7.1 resets a destroyed layer surface's state to no anchors and no size, but
    /// keeps checking that state on each commit, so the commit a client makes to unmap the
    /// surface (as GTK does when hiding a layer window) ends the client with an error. This hook
    /// runs before Smithay's and anchors such a surface on all sides, which the check accepts.
    ///
    /// The second hook holds a commit back until the GPU has finished drawing it, so the
    /// compositor never stands still waiting for an app.
    fn new_surface(&mut self, surface: &WlSurface) {
        smithay::wayland::compositor::add_pre_commit_hook::<Self, _>(
            surface,
            |state, _, surface| state.wait_for_gpu(surface),
        );
        smithay::wayland::compositor::add_pre_commit_hook::<Self, _>(
            surface,
            |state, _, surface| {
                if state.dead_layers.contains(surface) {
                    with_states(surface, |states| {
                        states
                            .cached_state
                            .get::<smithay::wayland::shell::wlr_layer::LayerSurfaceCachedState>()
                            .pending()
                            .anchor = smithay::wayland::shell::wlr_layer::Anchor::all();
                    });
                }
            },
        );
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
            self.commit_hidden(&root);
            let in_front = self
                .seat
                .get_keyboard()
                .and_then(|k| k.current_focus())
                .is_some_and(|f| f == root);
            if in_front && std::mem::take(&mut self.whole_on_commit) {
                self.screen.forget_shown();
                self.remap = true;
            }
        }
        self.send_initial_configure(surface);
        self.popups.commit(surface);
        let layer = layer_map_for_output(&self.output)
            .layer_for_surface(surface, WindowSurfaceType::TOPLEVEL)
            .cloned();
        if let Some(layer) = layer {
            let sent = with_states(surface, |states| {
                states
                    .data_map
                    .get::<smithay::wayland::shell::wlr_layer::LayerSurfaceData>()
                    .and_then(|d| d.lock().ok().map(|d| d.initial_configure_sent))
                    .unwrap_or(true)
            });
            self.layout_changed();
            layer_map_for_output(&self.output).arrange();
            if !sent {
                layer.layer_surface().send_configure();
            }
        }
        self.pending = true;
    }
}

impl BufferHandler for Koreink {
    fn buffer_destroyed(&mut self, _: &WlBuffer) {}
}

impl DmabufHandler for Koreink {
    fn dmabuf_state(&mut self) -> &mut DmabufState {
        &mut self.gpu_windows
    }

    fn dmabuf_imported(&mut self, _: &DmabufGlobal, buffer: Dmabuf, notifier: ImportNotifier) {
        if self.draw.accept_gpu_buffer(&buffer) {
            // An error means the app has gone.
            let _ = notifier.successful::<Koreink>();
        } else {
            notifier.failed();
        }
    }
}

impl Koreink {
    /// Let apps hand over windows drawn by the GPU `device` (linux-dmabuf). Pixman still combines
    /// them, so the GPU's buffers have to be readable by the CPU, in plain rows.
    pub(crate) fn accept_gpu_windows(
        &mut self,
        device: u64,
        handle: LoopHandle<'static, Koreink>,
    ) -> std::io::Result<()> {
        let feedback = DmabufFeedbackBuilder::new(device, self.draw.gpu_formats()).build()?;
        let _global = self
            .gpu_windows
            .create_global_with_default_feedback::<Koreink>(&self.dh, &feedback);
        self.gpu_loop = Some(handle);
        Ok(())
    }

    fn wait_for_gpu(&mut self, surface: &WlSurface) {
        let Some(handle) = &self.gpu_loop else { return };
        let buffer = with_states(surface, |states| {
            let mut attributes = states.cached_state.get::<SurfaceAttributes>();
            match attributes.pending().buffer.as_ref() {
                Some(BufferAssignment::NewBuffer(b)) => get_dmabuf(b).ok().cloned(),
                _ => None,
            }
        });
        // `generate_blocker` answers with an error when the GPU has already finished.
        let (Some(buffer), Some(client)) = (buffer, surface.client()) else {
            return;
        };
        let Ok((blocker, source)) = buffer.generate_blocker(Interest::READ) else {
            return;
        };
        let waiting = handle.insert_source(source, move |_, _, state| {
            let dh = state.dh.clone();
            if let Some(data) = client.get_data::<ClientState>() {
                data.compositor.blocker_cleared(state, &dh);
            }
            Ok(())
        });
        // Without a source nothing would clear the blocker. Drawing then waits by itself.
        if waiting.is_ok() {
            add_blocker(surface, blocker);
        }
    }
}

impl ShmHandler for Koreink {
    fn shm_state(&self) -> &ShmState {
        &self.shm
    }
}

impl XdgShellHandler for Koreink {
    fn ack_configure(
        &mut self,
        surface: WlSurface,
        configure: smithay::wayland::shell::xdg::Configure,
    ) {
        if let smithay::wayland::shell::xdg::Configure::Toplevel(c) = configure {
            self.app_took_configure(&surface, c.serial);
        }
    }

    fn app_id_changed(&mut self, surface: ToplevelSurface) {
        self.apply_app_size(&surface);
        // Apps usually name themselves just after their window got focus.
        let focused = self
            .seat
            .get_keyboard()
            .and_then(|k| k.current_focus())
            .is_some_and(|f| &f == surface.wl_surface());
        if focused {
            let app = app_id_of(surface.wl_surface());
            if app != self.focused_app {
                self.focused_app = app;
                self.mode_changed();
                self.gestures_changed();
            }
        }
    }

    fn xdg_shell_state(&mut self) -> &mut XdgShellState {
        &mut self.xdg_shell
    }

    fn new_toplevel(&mut self, surface: ToplevelSurface) {
        self.configure_full(&surface);
        let loc = self.area_for(&surface).loc;
        let window = AppWindow::new(Window::new_wayland_window(surface));
        if self.hide_new_window(&window, loc) {
            return;
        }
        self.space.map_element(window.clone(), loc, true);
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
        surface.with_pending_state(|s| s.states.set(xdg_toplevel::State::Fullscreen));
        self.full_screen_changed(&surface);
    }

    fn unfullscreen_request(&mut self, surface: ToplevelSurface) {
        surface.with_pending_state(|s| s.states.unset(xdg_toplevel::State::Fullscreen));
        self.full_screen_changed(&surface);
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
        self.forget_dead();
        let top = self
            .space
            .elements()
            .rev()
            .find(|w| w.toplevel().is_some_and(|t| self.may_show(t.wl_surface())))
            .cloned();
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
        let app = focused.and_then(app_id_of);
        if app != self.focused_app {
            self.focused_app = app;
            self.mode_changed();
            self.gestures_changed();
            self.natural_break(Break::Switch);
        }
    }

    fn cursor_image(&mut self, _: &Seat<Self>, image: CursorImageStatus) {
        self.mouse.image = Some(image);
        if self.mouse.shown {
            self.pending = true;
        }
    }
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
smithay::delegate_dmabuf!(Koreink);
delegate_xdg_shell!(Koreink);
delegate_xdg_decoration!(Koreink);
delegate_seat!(Koreink);
delegate_data_device!(Koreink);
delegate_output!(Koreink);
delegate_tablet_manager!(Koreink);
delegate_text_input_manager!(Koreink);
// Smithay's `delegate_input_method_manager!` and `delegate_virtual_keyboard_manager!`, minus
// `zwp_input_method_v2` and `zwp_virtual_keyboard_v1`: `typing` handles those two first.
smithay::reexports::wayland_server::delegate_global_dispatch!(Koreink: [
    smithay::reexports::wayland_protocols_misc::zwp_input_method_v2::server::zwp_input_method_manager_v2::ZwpInputMethodManagerV2:
    smithay::wayland::input_method::InputMethodManagerGlobalData
] => InputMethodManagerState);
smithay::reexports::wayland_server::delegate_dispatch!(Koreink: [
    smithay::reexports::wayland_protocols_misc::zwp_input_method_v2::server::zwp_input_method_manager_v2::ZwpInputMethodManagerV2: ()
] => InputMethodManagerState);
smithay::reexports::wayland_server::delegate_dispatch!(Koreink: [
    smithay::reexports::wayland_protocols_misc::zwp_input_method_v2::server::zwp_input_method_keyboard_grab_v2::ZwpInputMethodKeyboardGrabV2:
    smithay::wayland::input_method::InputMethodKeyboardUserData<Self>
] => InputMethodManagerState);
smithay::reexports::wayland_server::delegate_dispatch!(Koreink: [
    smithay::reexports::wayland_protocols_misc::zwp_input_method_v2::server::zwp_input_popup_surface_v2::ZwpInputPopupSurfaceV2:
    smithay::wayland::input_method::InputMethodPopupSurfaceUserData
] => InputMethodManagerState);
smithay::reexports::wayland_server::delegate_global_dispatch!(Koreink: [
    smithay::reexports::wayland_protocols_misc::zwp_virtual_keyboard_v1::server::zwp_virtual_keyboard_manager_v1::ZwpVirtualKeyboardManagerV1:
    smithay::wayland::virtual_keyboard::VirtualKeyboardManagerGlobalData
] => VirtualKeyboardManagerState);
smithay::reexports::wayland_server::delegate_dispatch!(Koreink: [
    smithay::reexports::wayland_protocols_misc::zwp_virtual_keyboard_v1::server::zwp_virtual_keyboard_manager_v1::ZwpVirtualKeyboardManagerV1: ()
] => VirtualKeyboardManagerState);
delegate_layer_shell!(Koreink);
smithay::delegate_cursor_shape!(Koreink);
smithay::delegate_fractional_scale!(Koreink);
smithay::delegate_viewporter!(Koreink);

impl FractionalScaleHandler for Koreink {
    fn new_fractional_scale(&mut self, surface: WlSurface) {
        let scale = self.size.scale() * crate::app_window::target_factor_of(&surface);
        tell_scale(&surface, scale, self.output.current_transform());
    }
}

/// Tell `surface` and its subsurfaces the scale to draw at: the fractional scale where the app
/// asked for it, and the whole-number buffer scale otherwise.
fn tell_scale(surface: &WlSurface, scale: f64, transform: Transform) {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a scale between 0.25 and 6: the size of everything times an app's own size"
    )]
    let whole = scale.ceil() as i32;
    smithay::wayland::compositor::with_surface_tree_downward(
        surface,
        (),
        |_, _, ()| smithay::wayland::compositor::TraversalAction::DoChildren(()),
        |s, states, ()| {
            with_fractional_scale(states, |f| f.set_preferred_scale(scale));
            smithay::wayland::compositor::send_surface_state(s, states, whole, transform);
        },
        |_, _, ()| true,
    );
}

impl InputMethodHandler for Koreink {
    /// Candidate windows (fcitx5) sit next to the text being typed; Smithay places them.
    fn new_popup(&mut self, surface: ImPopupSurface) {
        let _ = self.popups.track_popup(PopupKind::from(surface));
        self.pending = true;
    }

    fn popup_repositioned(&mut self, _: ImPopupSurface) {
        self.pending = true;
    }

    fn dismiss_popup(&mut self, surface: ImPopupSurface) {
        if let Some(parent) = surface.get_parent().map(|p| p.surface.clone()) {
            let _ = PopupManager::dismiss_popup(&parent, &PopupKind::from(surface));
        }
        self.pending = true;
    }

    fn parent_geometry(&self, parent: &WlSurface) -> Rectangle<i32, Logical> {
        self.space
            .elements()
            .find_map(|w| {
                (w.toplevel().is_some_and(|t| t.wl_surface() == parent)).then(|| w.geometry())
            })
            .unwrap_or_default()
    }
}

impl WlrLayerShellHandler for Koreink {
    fn shell_state(&mut self) -> &mut WlrLayerShellState {
        &mut self.layer_shell
    }

    /// The on-screen keyboard, and in M4 the bar, are layer surfaces. All go on the one output.
    fn new_layer_surface(
        &mut self,
        surface: WlrLayerSurface,
        _output: Option<WlOutput>,
        _layer: Layer,
        namespace: String,
    ) {
        let wl = surface.wl_surface().clone();
        self.dead_layers.retain(|s| s != &wl && s.is_alive());
        let layer = LayerSurface::new(surface, namespace);
        if self.hide_new_layer(&layer) {
            return;
        }
        let mapped = layer_map_for_output(&self.output).map_layer(&layer);
        if mapped.is_ok() {
            self.layout_changed();
            if crate::lock::is_dialog(&layer) {
                self.dialog_shown(&layer);
            }
        }
    }

    fn layer_destroyed(&mut self, surface: WlrLayerSurface) {
        self.dead_layers.retain(WlSurface::is_alive);
        if self.dead_layers.len() < 256 {
            self.dead_layers.push(surface.wl_surface().clone());
        }
        let found = {
            let map = layer_map_for_output(&self.output);
            map.layers()
                .find(|l| l.layer_surface() == &surface)
                .cloned()
        };
        let was_dialog = found.as_ref().is_some_and(crate::lock::is_dialog);
        if let Some(layer) = found {
            layer_map_for_output(&self.output).unmap_layer(&layer);
        }
        self.forget_dead();
        if was_dialog && self.dialog_layer().is_none() {
            self.dialog_gone();
        }
        self.layout_changed();
        self.pending = true;
    }
}

impl TabletSeatHandler for Koreink {}

/// The cursor to draw, owned so drawing can borrow the renderer.
#[derive(Debug)]
enum CursorDraw {
    Picture(crate::mouse::Shape, Point<f64, smithay::utils::Physical>),
    Surface(WlSurface, Point<i32, smithay::utils::Physical>),
}

/// The smallest rectangle holding both.
fn rect_union(a: Rect, b: Rect) -> Rect {
    let x = a.x.min(b.x);
    let y = a.y.min(b.y);
    let x1 = (a.x + a.w).max(b.x + b.w);
    let y1 = (a.y + a.h).max(b.y + b.h);
    Rect::new(x, y, x1 - x, y1 - y)
}

/// True when `inner` lies inside `outer`.
fn rect_contains(outer: &Rect, inner: &Rect) -> bool {
    inner.x >= outer.x
        && inner.y >= outer.y
        && inner.x + inner.w <= outer.x + outer.w
        && inner.y + inner.h <= outer.y + outer.h
}

/// True when the app asked for its window to fill the whole screen.
fn is_fullscreen(toplevel: &ToplevelSurface) -> bool {
    toplevel.with_pending_state(|s| s.states.contains(xdg_toplevel::State::Fullscreen))
}

/// The app id of a toplevel surface.
fn app_id_of(surface: &WlSurface) -> Option<String> {
    with_states(surface, |states| {
        states
            .data_map
            .get::<XdgToplevelSurfaceData>()
            .and_then(|d| d.lock().ok())
            .and_then(|d| d.app_id.clone())
    })
}
