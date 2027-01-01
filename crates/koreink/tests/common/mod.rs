// SPDX-License-Identifier: MIT OR Apache-2.0
//! A headless compositor on a manual clock, and a Wayland test client in a thread that draws
//! rectangles into a full-screen window on command. The client keeps its own copy of what it drew,
//! so tests can compare the panel with a fresh map of that copy.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    dead_code
)]

use std::os::fd::AsFd;
use std::os::unix::fs::FileExt;
use std::os::unix::net::UnixStream;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::JoinHandle;
use std::time::Duration;

use inkmap::{Frame, FrameMut, Lut, Panel, Quality, Rect, Tone, map};
use koreink::present::Headless;
use koreink::run::{Clock, Compositor};

use wayland_client::event_created_child;
use wayland_client::protocol::{
    wl_buffer::WlBuffer, wl_compositor::WlCompositor, wl_pointer, wl_pointer::WlPointer,
    wl_registry, wl_seat, wl_seat::WlSeat, wl_shm::WlShm, wl_shm_pool::WlShmPool,
    wl_surface::WlSurface, wl_touch, wl_touch::WlTouch,
};
use wayland_client::{Connection, Dispatch, QueueHandle, delegate_noop};
use wayland_protocols::wp::tablet::zv2::client::{
    zwp_tablet_manager_v2::ZwpTabletManagerV2,
    zwp_tablet_pad_v2::ZwpTabletPadV2,
    zwp_tablet_seat_v2::{self, ZwpTabletSeatV2},
    zwp_tablet_tool_v2::{self, ZwpTabletToolV2},
    zwp_tablet_v2::{self, ZwpTabletV2},
};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

/// What a tablet-v2 client saw.
#[derive(Clone, Debug, PartialEq)]
pub enum PenSeen {
    /// A tablet with this vendor and product ID.
    Tablet {
        vid: u32,
        pid: u32,
    },
    In,
    Out,
    Down,
    Up,
    Motion(f64, f64),
    /// 0 to 65535.
    Pressure(u32),
    Tilt(f64, f64),
    Frame,
}

pub fn panel(name: &str) -> Panel {
    let path = format!("{}/../../panels/{name}.ini", env!("CARGO_MANIFEST_DIR"));
    Panel::parse(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// A headless compositor `w` by `h` for profile `name`, on a manual clock at 0.
pub fn compositor(name: &str, w: usize, h: usize) -> Compositor {
    let p = panel(name);
    let lut = Lut::build(&p, &Tone::default());
    Compositor::new(
        p,
        lut,
        (w, h),
        Box::new(Headless),
        false,
        Clock::Manual(Duration::ZERO),
    )
    .unwrap()
}

/// Map `src` from scratch, as a full frame.
pub fn fresh_map(c: &Compositor, src: &[u32]) -> Vec<u32> {
    let (w, h) = c.state.screen.size();
    let mut out = vec![0u32; w * h];
    map(
        c.state.screen.lut(),
        Quality::Full,
        Frame {
            px: src,
            stride: w,
            w,
            h,
        },
        FrameMut {
            px: &mut out,
            stride: w,
            w,
            h,
        },
        Rect::new(0, 0, w, h),
    )
    .unwrap();
    out
}

/// Commands for the test client.
pub enum Cmd {
    /// Fill a rectangle with a color, damage only it, and commit.
    Fill(Rect, u32),
    /// Fill rectangles, but report the whole window as changed, as Rnote does.
    FillDamageAll(Vec<(Rect, u32)>),
    /// Commit again with no change.
    Recommit,
    /// Send back a copy of everything drawn so far.
    Snapshot(Sender<Vec<u32>>),
    /// Send back where touches went down so far, in window coordinates, and forget them.
    Touches(Sender<Vec<(f64, f64)>>),
    /// Send back the tablet-v2 events seen so far, and forget them.
    Pen(Sender<Vec<PenSeen>>),
    /// Send back the pointer buttons pressed so far, whether a touch was cancelled, and forget
    /// them.
    Buttons(Sender<(Vec<u32>, bool)>),
    /// Ask for the window to fill the whole screen, or not.
    FullScreen(bool),
    /// Send back the latest size the compositor gave the window.
    Size(Sender<(i32, i32)>),
    /// Change the window's app id, as an app pretending to be another might.
    AppId(String),
    /// Answer configures from now on, or stop answering them, like an app that hangs.
    Answer(bool),
    /// Disconnect.
    Quit,
}

/// The test client's thread and its command channel.
pub struct Client {
    pub tx: Sender<Cmd>,
    pub thread: JoinHandle<()>,
    pub done: Receiver<()>,
}

/// Connect a client that maps one window and fills it white. Dispatches `c` until the client has
/// drawn its first frame and the compositor has drawn it.
pub fn connect(c: &mut Compositor) -> Client {
    let (server, client) = UnixStream::pair().unwrap();
    c.insert_client(server).unwrap();
    start_client(c, client)
}

/// Like [`connect`], for a client the compositor connected itself, as it does the shell
/// (docs/18).
pub fn connect_trusted(c: &mut Compositor, trust: koreink::lock::Trust) -> Client {
    let client = koreink::lock::connect_trusted(&c.display_handle(), trust).unwrap();
    start_client(c, client)
}

fn start_client(c: &mut Compositor, client: UnixStream) -> Client {
    let (tx, rx) = channel();
    let (ready_tx, ready) = channel();
    let (done_tx, done) = channel();
    let thread = std::thread::spawn(move || run_client(client, rx, ready_tx, done_tx));
    let mut t = c.now();
    loop {
        t += Duration::from_millis(10);
        c.set_time(t);
        c.dispatch(Some(Duration::from_millis(5))).unwrap();
        if ready.try_recv().is_ok() {
            break;
        }
        assert!(t < Duration::from_secs(600), "client did not start");
    }
    Client { tx, thread, done }
}

/// Dispatch with the clock running in 10 ms steps for `span`.
pub fn run_for(c: &mut Compositor, span: Duration) {
    let end = c.now() + span;
    while c.now() < end {
        let t = c.now() + Duration::from_millis(10);
        c.set_time(t);
        c.dispatch(Some(Duration::from_millis(1))).unwrap();
    }
}

/// Send `cmd` and dispatch until the client has handled it (it answers each command once its
/// commit reached the server) and the compositor had time to draw.
pub fn send(c: &mut Compositor, client: &Client, cmd: Cmd) {
    client.tx.send(cmd).unwrap();
    let mut spins = 0;
    loop {
        let t = c.now() + Duration::from_millis(10);
        c.set_time(t);
        c.dispatch(Some(Duration::from_millis(2))).unwrap();
        if client.done.try_recv().is_ok() {
            break;
        }
        spins += 1;
        assert!(spins < 100_000, "client did not answer");
    }
    // Two scheduler intervals, so collected changes are drawn.
    run_for(c, Duration::from_millis(500));
}

struct App {
    compositor: Option<WlCompositor>,
    shm: Option<WlShm>,
    wm: Option<xdg_wm_base::XdgWmBase>,
    size: Option<(i32, i32)>,
    configured: bool,
    seat: Option<WlSeat>,
    touch: Option<WlTouch>,
    touches: Vec<(f64, f64)>,
    pointer: Option<WlPointer>,
    buttons: Vec<u32>,
    cancelled: bool,
    tablets: Option<ZwpTabletManagerV2>,
    tablet_seat: Option<ZwpTabletSeatV2>,
    pen: Vec<PenSeen>,
    answers: bool,
}

fn run_client(stream: UnixStream, rx: Receiver<Cmd>, ready: Sender<()>, done: Sender<()>) {
    let conn = Connection::from_socket(stream).unwrap();
    let mut queue = conn.new_event_queue();
    let qh = queue.handle();
    let _registry = conn.display().get_registry(&qh, ());
    let mut app = App {
        compositor: None,
        shm: None,
        wm: None,
        size: None,
        configured: false,
        seat: None,
        touch: None,
        touches: Vec::new(),
        pointer: None,
        buttons: Vec::new(),
        cancelled: false,
        tablets: None,
        tablet_seat: None,
        pen: Vec::new(),
        answers: true,
    };
    queue.roundtrip(&mut app).unwrap();
    if let (Some(m), Some(seat)) = (&app.tablets, &app.seat) {
        app.tablet_seat = Some(m.get_tablet_seat(seat, &qh, ()));
    }
    queue.roundtrip(&mut app).unwrap();
    let surface = app.compositor.as_ref().unwrap().create_surface(&qh, ());
    let xdg = app.wm.as_ref().unwrap().get_xdg_surface(&surface, &qh, ());
    let toplevel = xdg.get_toplevel(&qh, ());
    toplevel.set_app_id("test.client".into());
    surface.commit();
    while !app.configured {
        queue.blocking_dispatch(&mut app).unwrap();
    }
    let (w, h) = app.size.unwrap();
    let (wu, hu) = (w as usize, h as usize);
    let size = wu * hu * 4;
    let path = std::env::temp_dir().join(format!(
        "koreink-test-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(true)
        .open(&path)
        .unwrap();
    std::fs::remove_file(&path).unwrap();
    file.set_len(size as u64).unwrap();
    let pool: WlShmPool = app
        .shm
        .as_ref()
        .unwrap()
        .create_pool(file.as_fd(), size as i32, &qh, ());
    let buffer: WlBuffer = pool.create_buffer(
        0,
        w,
        h,
        w * 4,
        wayland_client::protocol::wl_shm::Format::Xrgb8888,
        &qh,
        (),
    );
    let mut image = vec![0x00ff_ffffu32; wu * hu];
    let write = |image: &[u32], r: Rect| {
        for y in r.y..r.y + r.h {
            let row: Vec<u8> = image[y * wu + r.x..y * wu + r.x + r.w]
                .iter()
                .flat_map(|p| p.to_le_bytes())
                .collect();
            file.write_all_at(&row, ((y * wu + r.x) * 4) as u64)
                .unwrap();
        }
    };
    write(&image, Rect::new(0, 0, wu, hu));
    surface.attach(Some(&buffer), 0, 0);
    surface.damage_buffer(0, 0, w, h);
    surface.commit();
    queue.roundtrip(&mut app).unwrap();
    ready.send(()).unwrap();
    for cmd in rx {
        match cmd {
            Cmd::Fill(r, color) => {
                for y in r.y..r.y + r.h {
                    image[y * wu + r.x..y * wu + r.x + r.w].fill(color);
                }
                write(&image, r);
                surface.attach(Some(&buffer), 0, 0);
                surface.damage_buffer(r.x as i32, r.y as i32, r.w as i32, r.h as i32);
                surface.commit();
            }
            Cmd::FillDamageAll(fills) => {
                for (r, color) in fills {
                    for y in r.y..r.y + r.h {
                        image[y * wu + r.x..y * wu + r.x + r.w].fill(color);
                    }
                    write(&image, r);
                }
                surface.attach(Some(&buffer), 0, 0);
                surface.damage_buffer(0, 0, w, h);
                surface.commit();
            }
            Cmd::Recommit => {
                surface.attach(Some(&buffer), 0, 0);
                surface.commit();
            }
            Cmd::Snapshot(s) => {
                s.send(image.clone()).unwrap();
            }
            Cmd::Touches(s) => {
                queue.roundtrip(&mut app).unwrap();
                s.send(std::mem::take(&mut app.touches)).unwrap();
            }
            Cmd::Pen(s) => {
                queue.roundtrip(&mut app).unwrap();
                s.send(std::mem::take(&mut app.pen)).unwrap();
            }
            Cmd::Buttons(s) => {
                queue.roundtrip(&mut app).unwrap();
                let b = std::mem::take(&mut app.buttons);
                s.send((b, std::mem::take(&mut app.cancelled))).unwrap();
            }
            Cmd::AppId(id) => {
                toplevel.set_app_id(id);
                surface.commit();
            }
            Cmd::Answer(on) => app.answers = on,
            Cmd::FullScreen(on) => {
                if on {
                    toplevel.set_fullscreen(None);
                } else {
                    toplevel.unset_fullscreen();
                }
                surface.commit();
            }
            Cmd::Size(s) => {
                queue.roundtrip(&mut app).unwrap();
                s.send(app.size.unwrap_or((0, 0))).unwrap();
            }
            Cmd::Quit => break,
        }
        queue.roundtrip(&mut app).unwrap();
        let _ = done.send(());
    }
}

impl Dispatch<wl_registry::WlRegistry, ()> for App {
    fn event(
        app: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global {
            name, interface, ..
        } = event
        {
            match interface.as_str() {
                "wl_compositor" => app.compositor = Some(registry.bind(name, 4, qh, ())),
                "wl_shm" => app.shm = Some(registry.bind(name, 1, qh, ())),
                "xdg_wm_base" => app.wm = Some(registry.bind(name, 2, qh, ())),
                "wl_seat" => app.seat = Some(registry.bind(name, 7, qh, ())),
                "zwp_tablet_manager_v2" => app.tablets = Some(registry.bind(name, 1, qh, ())),
                _ => {}
            }
        }
    }
}

impl Dispatch<xdg_wm_base::XdgWmBase, ()> for App {
    fn event(
        _: &mut Self,
        wm: &xdg_wm_base::XdgWmBase,
        event: xdg_wm_base::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_wm_base::Event::Ping { serial } = event {
            wm.pong(serial);
        }
    }
}

impl Dispatch<xdg_surface::XdgSurface, ()> for App {
    fn event(
        app: &mut Self,
        xdg: &xdg_surface::XdgSurface,
        event: xdg_surface::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial } = event
            && app.answers
        {
            xdg.ack_configure(serial);
            app.configured = true;
        }
    }
}

impl Dispatch<xdg_toplevel::XdgToplevel, ()> for App {
    fn event(
        app: &mut Self,
        _: &xdg_toplevel::XdgToplevel,
        event: xdg_toplevel::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_toplevel::Event::Configure { width, height, .. } = event
            && width > 0
            && height > 0
        {
            app.size = Some((width, height));
        }
    }
}

impl Dispatch<WlSeat, ()> for App {
    fn event(
        app: &mut Self,
        seat: &WlSeat,
        event: wl_seat::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_seat::Event::Capabilities {
            capabilities: wayland_client::WEnum::Value(caps),
        } = event
        {
            if caps.contains(wl_seat::Capability::Touch) && app.touch.is_none() {
                app.touch = Some(seat.get_touch(qh, ()));
            }
            if caps.contains(wl_seat::Capability::Pointer) && app.pointer.is_none() {
                app.pointer = Some(seat.get_pointer(qh, ()));
            }
        }
    }
}

impl Dispatch<WlTouch, ()> for App {
    fn event(
        app: &mut Self,
        _: &WlTouch,
        event: wl_touch::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_touch::Event::Down { x, y, .. } => app.touches.push((x, y)),
            wl_touch::Event::Cancel => app.cancelled = true,
            _ => {}
        }
    }
}

impl Dispatch<WlPointer, ()> for App {
    fn event(
        app: &mut Self,
        _: &WlPointer,
        event: wl_pointer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_pointer::Event::Button {
            button,
            state: wayland_client::WEnum::Value(wl_pointer::ButtonState::Pressed),
            ..
        } = event
        {
            app.buttons.push(button);
        }
    }
}

impl Dispatch<ZwpTabletSeatV2, ()> for App {
    fn event(
        _: &mut Self,
        _: &ZwpTabletSeatV2,
        _: zwp_tablet_seat_v2::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }

    event_created_child!(App, ZwpTabletSeatV2, [
        zwp_tablet_seat_v2::EVT_TABLET_ADDED_OPCODE => (ZwpTabletV2, ()),
        zwp_tablet_seat_v2::EVT_TOOL_ADDED_OPCODE => (ZwpTabletToolV2, ()),
        zwp_tablet_seat_v2::EVT_PAD_ADDED_OPCODE => (ZwpTabletPadV2, ()),
    ]);
}

impl Dispatch<ZwpTabletV2, ()> for App {
    fn event(
        app: &mut Self,
        _: &ZwpTabletV2,
        event: zwp_tablet_v2::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let zwp_tablet_v2::Event::Id { vid, pid } = event {
            app.pen.push(PenSeen::Tablet { vid, pid });
        }
    }
}

impl Dispatch<ZwpTabletToolV2, ()> for App {
    fn event(
        app: &mut Self,
        _: &ZwpTabletToolV2,
        event: zwp_tablet_tool_v2::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use zwp_tablet_tool_v2::Event as E;
        let seen = match event {
            E::ProximityIn { .. } => PenSeen::In,
            E::ProximityOut => PenSeen::Out,
            E::Down { .. } => PenSeen::Down,
            E::Up => PenSeen::Up,
            E::Motion { x, y } => PenSeen::Motion(x, y),
            E::Pressure { pressure } => PenSeen::Pressure(pressure),
            E::Tilt { tilt_x, tilt_y } => PenSeen::Tilt(tilt_x, tilt_y),
            E::Frame { .. } => PenSeen::Frame,
            _ => return,
        };
        app.pen.push(seen);
    }
}

delegate_noop!(App: ignore ZwpTabletManagerV2);
delegate_noop!(App: ignore ZwpTabletPadV2);
delegate_noop!(App: ignore WlCompositor);
delegate_noop!(App: ignore WlSurface);
delegate_noop!(App: ignore WlShm);
delegate_noop!(App: ignore WlShmPool);
delegate_noop!(App: ignore WlBuffer);
