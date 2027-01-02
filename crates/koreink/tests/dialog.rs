// SPDX-License-Identifier: MIT OR Apache-2.0
//! The permission dialog takes every touch (docs/18), but the on-screen keyboard the compositor
//! started still types into it. On 2.0.1 the dialog took the keyboard's touches too, so no
//! password could be typed and the keyboard's number key did nothing.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;

use std::os::fd::AsFd;
use std::os::unix::net::UnixStream;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use common::{compositor, run_for};
use koreink::lock::Trust;
use wayland_client::protocol::{
    wl_buffer::WlBuffer, wl_compositor::WlCompositor, wl_registry, wl_seat, wl_seat::WlSeat,
    wl_shm::WlShm, wl_shm_pool::WlShmPool, wl_surface::WlSurface, wl_touch, wl_touch::WlTouch,
};
use wayland_client::{Connection, Dispatch, QueueHandle, delegate_noop};
use wayland_protocols_wlr::layer_shell::v1::client::{
    zwlr_layer_shell_v1::{self, ZwlrLayerShellV1},
    zwlr_layer_surface_v1::{self, Anchor, ZwlrLayerSurfaceV1},
};

/// Where one client's layer surface goes.
#[derive(Clone, Copy)]
struct Place {
    layer: zwlr_layer_shell_v1::Layer,
    anchor: Anchor,
    height: u32,
    /// Its exclusive zone: 0 keeps out of the room others take, more takes room itself.
    exclusive: i32,
}

enum Cmd {
    /// Send back how many touches went down so far, and forget them.
    Touches(Sender<usize>),
    /// Send back the size the compositor last gave the surface.
    Size(Sender<(u32, u32)>),
    Quit,
}

struct Client {
    tx: Sender<Cmd>,
    thread: std::thread::JoinHandle<()>,
}

#[derive(Default)]
struct App {
    compositor: Option<WlCompositor>,
    shm: Option<WlShm>,
    seat: Option<WlSeat>,
    layers: Option<ZwlrLayerShellV1>,
    touch: Option<WlTouch>,
    size: Option<(u32, u32)>,
    downs: usize,
}

impl Dispatch<wl_registry::WlRegistry, ()> for App {
    fn event(
        app: &mut App,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        (): &(),
        _: &Connection,
        qh: &QueueHandle<App>,
    ) {
        if let wl_registry::Event::Global {
            name, interface, ..
        } = event
        {
            match interface.as_str() {
                "wl_compositor" => app.compositor = Some(registry.bind(name, 4, qh, ())),
                "wl_shm" => app.shm = Some(registry.bind(name, 1, qh, ())),
                "wl_seat" => app.seat = Some(registry.bind(name, 5, qh, ())),
                "zwlr_layer_shell_v1" => app.layers = Some(registry.bind(name, 4, qh, ())),
                _ => {}
            }
        }
    }
}

impl Dispatch<WlSeat, ()> for App {
    fn event(
        app: &mut App,
        seat: &WlSeat,
        event: wl_seat::Event,
        (): &(),
        _: &Connection,
        qh: &QueueHandle<App>,
    ) {
        if let wl_seat::Event::Capabilities {
            capabilities: wayland_client::WEnum::Value(c),
        } = event
            && c.contains(wl_seat::Capability::Touch)
            && app.touch.is_none()
        {
            app.touch = Some(seat.get_touch(qh, ()));
        }
    }
}

impl Dispatch<WlTouch, ()> for App {
    fn event(
        app: &mut App,
        _: &WlTouch,
        event: wl_touch::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<App>,
    ) {
        if let wl_touch::Event::Down { .. } = event {
            app.downs += 1;
        }
    }
}

impl Dispatch<ZwlrLayerSurfaceV1, ()> for App {
    fn event(
        app: &mut App,
        surface: &ZwlrLayerSurfaceV1,
        event: zwlr_layer_surface_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<App>,
    ) {
        if let zwlr_layer_surface_v1::Event::Configure {
            serial,
            width,
            height,
        } = event
        {
            surface.ack_configure(serial);
            app.size = Some((width, height));
        }
    }
}

delegate_noop!(App: ignore WlCompositor);
delegate_noop!(App: ignore WlShm);
delegate_noop!(App: ignore WlShmPool);
delegate_noop!(App: ignore WlBuffer);
delegate_noop!(App: ignore WlSurface);
delegate_noop!(App: ignore ZwlrLayerShellV1);

fn run_client(
    stream: UnixStream,
    namespace: &'static str,
    place: Place,
    rx: Receiver<Cmd>,
    ready: Sender<()>,
    done: Sender<()>,
) {
    let conn = Connection::from_socket(stream).unwrap();
    let mut queue = conn.new_event_queue();
    let qh = queue.handle();
    let _registry = conn.display().get_registry(&qh, ());
    let mut app = App::default();
    queue.roundtrip(&mut app).unwrap();
    queue.roundtrip(&mut app).unwrap();
    let surface = app.compositor.as_ref().unwrap().create_surface(&qh, ());
    let layer = app.layers.as_ref().unwrap().get_layer_surface(
        &surface,
        None,
        place.layer,
        namespace.into(),
        &qh,
        (),
    );
    layer.set_anchor(place.anchor);
    layer.set_size(0, place.height);
    layer.set_exclusive_zone(place.exclusive);
    surface.commit();
    while app.size.is_none() {
        queue.blocking_dispatch(&mut app).unwrap();
    }
    let (w, h) = app.size.unwrap();
    let bytes = (w * h * 4) as usize;
    let file = tempfile(bytes);
    let pool = app
        .shm
        .as_ref()
        .unwrap()
        .create_pool(file.as_fd(), bytes as i32, &qh, ());
    let buffer = pool.create_buffer(
        0,
        w as i32,
        h as i32,
        (w * 4) as i32,
        wayland_client::protocol::wl_shm::Format::Xrgb8888,
        &qh,
        (),
    );
    surface.attach(Some(&buffer), 0, 0);
    surface.damage_buffer(0, 0, w as i32, h as i32);
    surface.commit();
    queue.roundtrip(&mut app).unwrap();
    ready.send(()).unwrap();
    for cmd in rx {
        match cmd {
            Cmd::Touches(s) => {
                queue.roundtrip(&mut app).unwrap();
                s.send(std::mem::take(&mut app.downs)).unwrap();
            }
            Cmd::Size(s) => {
                queue.roundtrip(&mut app).unwrap();
                s.send(app.size.unwrap()).unwrap();
            }
            // No roundtrip: the test is waiting for this thread, not dispatching.
            Cmd::Quit => break,
        }
        done.send(()).unwrap();
    }
}

fn tempfile(len: usize) -> std::fs::File {
    let path = std::env::temp_dir().join(format!(
        "koreink-dialog-{}-{:?}",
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
    file.set_len(len as u64).unwrap();
    file
}

/// A client with one layer surface, connected as `trust`.
fn layer_client(
    c: &mut koreink::run::Compositor,
    trust: Trust,
    namespace: &'static str,
    place: Place,
) -> (Client, Receiver<()>) {
    let stream = if trust == Trust::App {
        let (server, client) = UnixStream::pair().unwrap();
        c.insert_client(server).unwrap();
        client
    } else {
        koreink::lock::connect_trusted(&c.display_handle(), trust).unwrap()
    };
    let (tx, rx) = channel();
    let (ready_tx, ready) = channel();
    let (done_tx, done) = channel();
    let thread =
        std::thread::spawn(move || run_client(stream, namespace, place, rx, ready_tx, done_tx));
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
    run_for(c, Duration::from_millis(200));
    (Client { tx, thread }, done)
}

fn size(c: &mut koreink::run::Compositor, client: &Client, done: &Receiver<()>) -> (u32, u32) {
    let (tx, rx) = channel();
    client.tx.send(Cmd::Size(tx)).unwrap();
    let mut spins = 0;
    loop {
        run_for(c, Duration::from_millis(10));
        if done.try_recv().is_ok() {
            break;
        }
        spins += 1;
        assert!(spins < 10_000, "client did not answer");
    }
    rx.recv().unwrap()
}

fn touches(c: &mut koreink::run::Compositor, client: &Client, done: &Receiver<()>) -> usize {
    let (tx, rx) = channel();
    client.tx.send(Cmd::Touches(tx)).unwrap();
    let mut spins = 0;
    loop {
        run_for(c, Duration::from_millis(10));
        if done.try_recv().is_ok() {
            break;
        }
        spins += 1;
        assert!(spins < 10_000, "client did not answer");
    }
    rx.recv().unwrap()
}

fn tap(c: &mut koreink::run::Compositor, x: u32, y: u32) {
    for phase in ["down", "up"] {
        koreink::control::handle_line(
            &mut c.state,
            1,
            Ok(format!(r#"{{"cmd":"touch","phase":"{phase}","x":{x},"y":{y}}}"#).into_bytes()),
        );
        run_for(c, Duration::from_millis(50));
    }
}

const WHOLE: Place = Place {
    layer: zwlr_layer_shell_v1::Layer::Overlay,
    anchor: Anchor::all(),
    height: 0,
    exclusive: 0,
};

fn bottom(layer: zwlr_layer_shell_v1::Layer) -> Place {
    Place {
        layer,
        anchor: Anchor::Bottom.union(Anchor::Left).union(Anchor::Right),
        height: 20,
        exclusive: 0,
    }
}

#[test]
fn the_keyboard_types_into_the_permission_dialog() {
    let mut c = compositor("generic-mono16", 64, 48);
    let (dialog, dialog_done) = layer_client(&mut c, Trust::Shell, koreink::lock::DIALOG, WHOLE);
    let (keyboard, keyboard_done) = layer_client(
        &mut c,
        Trust::Keyboard,
        "osk",
        bottom(zwlr_layer_shell_v1::Layer::Top),
    );
    assert!(c.state.dialog_layer().is_some(), "the dialog is up");

    // A key on the keyboard, at the bottom: the keyboard gets it.
    tap(&mut c, 30, 40);
    assert_eq!(touches(&mut c, &keyboard, &keyboard_done), 1);
    assert_eq!(touches(&mut c, &dialog, &dialog_done), 0);

    // Above the keyboard: the dialog.
    tap(&mut c, 30, 10);
    assert_eq!(touches(&mut c, &dialog, &dialog_done), 1);
    assert_eq!(touches(&mut c, &keyboard, &keyboard_done), 0);

    for client in [dialog, keyboard] {
        client.tx.send(Cmd::Quit).unwrap();
        client.thread.join().unwrap();
    }
}

#[test]
fn an_apps_layer_gets_nothing_while_the_dialog_is_up() {
    let mut c = compositor("generic-mono16", 64, 48);
    let (dialog, dialog_done) = layer_client(&mut c, Trust::Shell, koreink::lock::DIALOG, WHOLE);
    // An app's own bar at the bottom, below the dialog's layer so it is not hidden.
    let (app, app_done) = layer_client(
        &mut c,
        Trust::App,
        "osk",
        bottom(zwlr_layer_shell_v1::Layer::Bottom),
    );
    tap(&mut c, 30, 40);
    assert_eq!(
        touches(&mut c, &app, &app_done),
        0,
        "the app is not touched"
    );
    assert_eq!(touches(&mut c, &dialog, &dialog_done), 1);
    for client in [dialog, app] {
        client.tx.send(Cmd::Quit).unwrap();
        client.thread.join().unwrap();
    }
}

#[test]
fn the_dialog_moves_above_a_keyboard_that_comes_up_after_it() {
    let mut c = compositor("generic-mono16", 64, 48);
    let (dialog, dialog_done) = layer_client(&mut c, Trust::Shell, koreink::lock::DIALOG, WHOLE);
    assert_eq!(size(&mut c, &dialog, &dialog_done), (64, 48));
    // The keyboard comes up after the dialog and takes the bottom 20 rows. On 2.0.2 the dialog
    // kept the whole screen, so its field and buttons were under the keys.
    let mut place = bottom(zwlr_layer_shell_v1::Layer::Top);
    place.exclusive = 20;
    let (keyboard, _keyboard_done) = layer_client(&mut c, Trust::Keyboard, "osk", place);
    assert_eq!(size(&mut c, &dialog, &dialog_done), (64, 28));
    for client in [dialog, keyboard] {
        client.tx.send(Cmd::Quit).unwrap();
        client.thread.join().unwrap();
    }
}
