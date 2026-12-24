// SPDX-License-Identifier: MIT OR Apache-2.0
//! On-screen keyboard keys go through the input method's keyboard grab (docs/15, M3 carry-over in
//! `docs/plans/m4.md`). One client plays the input method (fcitx5), another the on-screen keyboard
//! (squeekboard), with a keymap of its own whose key codes have nothing to do with the seat's.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;

use std::io::Write;
use std::os::fd::AsFd;
use std::os::unix::net::UnixStream;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use common::{compositor, run_for};
use koreink::run::Compositor;

use wayland_client::protocol::{wl_registry, wl_seat::WlSeat};
use wayland_client::{Connection, Dispatch, QueueHandle, delegate_noop};
use wayland_protocols_misc::zwp_input_method_v2::client::{
    zwp_input_method_keyboard_grab_v2::{self, ZwpInputMethodKeyboardGrabV2},
    zwp_input_method_manager_v2::ZwpInputMethodManagerV2,
    zwp_input_method_v2::ZwpInputMethodV2,
};
use wayland_protocols_misc::zwp_virtual_keyboard_v1::client::{
    zwp_virtual_keyboard_manager_v1::ZwpVirtualKeyboardManagerV1,
    zwp_virtual_keyboard_v1::ZwpVirtualKeyboardV1,
};

/// A keymap like squeekboard's: each symbol on its own key, all on the first level, numbered from
/// the bottom. Key 1 is `n`, key 2 is `H`, key 3 is `!`, key 4 is Hebrew alef.
const BOARD_KEYMAP: &str = r#"xkb_keymap {
    xkb_keycodes "board" { minimum = 8; maximum = 255; <I9> = 9; <I10> = 10; <I11> = 11; <I12> = 12; };
    xkb_types "board" { include "complete" };
    xkb_compatibility "board" { include "complete" };
    xkb_symbols "board" {
        key <I9> { [ n ] };
        key <I10> { [ H ] };
        key <I11> { [ exclam ] };
        key <I12> { [ hebrew_aleph ] };
    };
};
"#;

/// Linux key codes on the seat's default (US) keymap.
const KEY_1: u32 = 2;
const KEY_H: u32 = 35;
const KEY_LEFTSHIFT: u32 = 42;
const KEY_N: u32 = 49;

/// Keys the grab got: Linux key code and whether pressed.
type Keys = Vec<(u32, bool)>;

enum Ask {
    /// Take the keyboard grab, then answer.
    Grab,
    /// Tap these keys on a virtual keyboard with [`BOARD_KEYMAP`], then answer.
    Tap(Vec<u32>),
    /// Send back the keys the grab got so far, and forget them.
    Keys(Sender<Keys>),
}

#[derive(Default)]
struct App {
    seat: Option<WlSeat>,
    methods: Option<ZwpInputMethodManagerV2>,
    boards: Option<ZwpVirtualKeyboardManagerV1>,
    keys: Keys,
}

/// A client in its own thread that does what it is asked, each ask answered on `done`.
struct Peer {
    tx: Sender<Ask>,
    done: Receiver<()>,
}

fn peer(c: &mut Compositor) -> Peer {
    let (server, client) = UnixStream::pair().unwrap();
    c.insert_client(server).unwrap();
    let (tx, rx) = channel();
    let (done_tx, done) = channel();
    std::thread::spawn(move || run_peer(client, rx, done_tx));
    Peer { tx, done }
}

fn run_peer(stream: UnixStream, rx: Receiver<Ask>, done: Sender<()>) {
    let conn = Connection::from_socket(stream).unwrap();
    let mut queue = conn.new_event_queue();
    let qh = queue.handle();
    let _registry = conn.display().get_registry(&qh, ());
    let mut app = App::default();
    queue.roundtrip(&mut app).unwrap();
    let seat = app.seat.clone().unwrap();
    let mut method = None;
    let mut grab = None;
    for ask in rx {
        match ask {
            Ask::Grab => {
                let m = app
                    .methods
                    .as_ref()
                    .unwrap()
                    .get_input_method(&seat, &qh, ());
                grab = Some(m.grab_keyboard(&qh, ()));
                method = Some(m);
            }
            Ask::Tap(keys) => {
                let board = app
                    .boards
                    .as_ref()
                    .unwrap()
                    .create_virtual_keyboard(&seat, &qh, ());
                let mut file = keymap_file();
                file.write_all(BOARD_KEYMAP.as_bytes()).unwrap();
                file.write_all(&[0]).unwrap();
                board.keymap(1, file.as_fd(), BOARD_KEYMAP.len() as u32 + 1);
                for (i, key) in keys.iter().enumerate() {
                    let t = i as u32 * 10;
                    board.key(t, *key, 1);
                    board.key(t + 5, *key, 0);
                }
                board.destroy();
            }
            Ask::Keys(s) => {
                queue.roundtrip(&mut app).unwrap();
                s.send(std::mem::take(&mut app.keys)).unwrap();
            }
        }
        queue.roundtrip(&mut app).unwrap();
        let _ = done.send(());
    }
    drop((grab, method));
}

fn keymap_file() -> std::fs::File {
    let path = std::env::temp_dir().join(format!(
        "koreink-typing-{}-{:?}",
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
    file
}

/// Ask `p` and dispatch until it has answered.
fn ask(c: &mut Compositor, p: &Peer, a: Ask) {
    p.tx.send(a).unwrap();
    let mut spins = 0;
    loop {
        let t = c.now() + Duration::from_millis(10);
        c.set_time(t);
        c.dispatch(Some(Duration::from_millis(2))).unwrap();
        if p.done.try_recv().is_ok() {
            break;
        }
        spins += 1;
        assert!(spins < 100_000, "client did not answer");
    }
    run_for(c, Duration::from_millis(50));
}

fn grabbed_keys(c: &mut Compositor, p: &Peer) -> Keys {
    let (tx, rx) = channel();
    ask(c, p, Ask::Keys(tx));
    rx.recv().unwrap()
}

#[test]
fn on_screen_keys_reach_the_input_method_as_seat_keys() {
    let mut c = compositor("generic-mono16", 300, 400);
    let fcitx = peer(&mut c);
    let squeekboard = peer(&mut c);
    ask(&mut c, &fcitx, Ask::Grab);
    assert!(grabbed_keys(&mut c, &fcitx).is_empty());

    ask(&mut c, &squeekboard, Ask::Tap(vec![1, 2, 3]));
    assert_eq!(
        grabbed_keys(&mut c, &fcitx),
        vec![
            (KEY_N, true),
            (KEY_N, false),
            (KEY_LEFTSHIFT, true),
            (KEY_H, true),
            (KEY_H, false),
            (KEY_LEFTSHIFT, false),
            (KEY_LEFTSHIFT, true),
            (KEY_1, true),
            (KEY_1, false),
            (KEY_LEFTSHIFT, false),
        ],
        "n, H and ! as the seat keys that type them"
    );
}

#[test]
fn the_input_methods_own_keys_and_unknown_symbols_skip_the_grab() {
    let mut c = compositor("generic-mono16", 300, 400);
    let fcitx = peer(&mut c);
    let squeekboard = peer(&mut c);
    ask(&mut c, &fcitx, Ask::Grab);

    // fcitx5 hands back a key it does not use: it goes to the app, not round to fcitx5 again.
    ask(&mut c, &fcitx, Ask::Tap(vec![1]));
    assert!(grabbed_keys(&mut c, &fcitx).is_empty());

    // A symbol the seat keymap does not have goes to the app as before.
    ask(&mut c, &squeekboard, Ask::Tap(vec![4]));
    assert!(grabbed_keys(&mut c, &fcitx).is_empty());
}

#[test]
fn without_an_input_method_on_screen_keys_skip_the_seat() {
    let mut c = compositor("generic-mono16", 300, 400);
    let squeekboard = peer(&mut c);
    ask(&mut c, &squeekboard, Ask::Tap(vec![1, 2]));
    let keyboard = c.state.seat.get_keyboard().unwrap();
    assert!(keyboard.pressed_keys().is_empty());
    assert!(!keyboard.modifier_state().shift);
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
                "wl_seat" => app.seat = Some(registry.bind(name, 7, qh, ())),
                "zwp_input_method_manager_v2" => app.methods = Some(registry.bind(name, 1, qh, ())),
                "zwp_virtual_keyboard_manager_v1" => {
                    app.boards = Some(registry.bind(name, 1, qh, ()))
                }
                _ => {}
            }
        }
    }
}

impl Dispatch<ZwpInputMethodKeyboardGrabV2, ()> for App {
    fn event(
        app: &mut Self,
        _: &ZwpInputMethodKeyboardGrabV2,
        event: zwp_input_method_keyboard_grab_v2::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let zwp_input_method_keyboard_grab_v2::Event::Key { key, state, .. } = event {
            let pressed = matches!(
                state,
                wayland_client::WEnum::Value(
                    wayland_client::protocol::wl_keyboard::KeyState::Pressed
                )
            );
            app.keys.push((key, pressed));
        }
    }
}

delegate_noop!(App: ignore WlSeat);
delegate_noop!(App: ignore ZwpInputMethodManagerV2);
delegate_noop!(App: ignore ZwpInputMethodV2);
delegate_noop!(App: ignore ZwpVirtualKeyboardManagerV1);
delegate_noop!(App: ignore ZwpVirtualKeyboardV1);
