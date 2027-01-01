// SPDX-License-Identifier: MIT OR Apache-2.0
//! Windows drawn by the GPU (D105): apps are offered linux-dmabuf only when it is turned on, and
//! only pixel formats in plain rows, which pixman can read.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::os::unix::net::UnixStream;
use std::sync::mpsc::channel;
use std::time::Duration;

use common::{compositor, run_for};
use wayland_client::protocol::wl_registry;
use wayland_client::{Connection, Dispatch, QueueHandle};

struct Names(Vec<String>);

impl Dispatch<wl_registry::WlRegistry, ()> for Names {
    fn event(
        names: &mut Self,
        _: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global { interface, .. } = event {
            names.0.push(interface);
        }
    }
}

/// The protocols a new app is offered.
fn offered(gpu: bool) -> Vec<String> {
    let mut comp = compositor("generic-mono16", 600, 800);
    if gpu {
        comp.accept_gpu_windows(0).unwrap();
    }
    let (ours, theirs) = UnixStream::pair().unwrap();
    comp.insert_client(ours).unwrap();
    let (send, receive) = channel();
    std::thread::spawn(move || {
        let connection = Connection::from_socket(theirs).unwrap();
        let mut queue = connection.new_event_queue();
        connection.display().get_registry(&queue.handle(), ());
        let mut names = Names(Vec::new());
        queue.roundtrip(&mut names).unwrap();
        send.send(names.0).unwrap();
    });
    for _ in 0..200 {
        run_for(&mut comp, Duration::from_millis(50));
        if let Ok(names) = receive.try_recv() {
            return names;
        }
    }
    panic!("the app got no answer");
}

#[test]
fn offered_only_when_turned_on() {
    let dmabuf = "zwp_linux_dmabuf_v1";
    assert!(!offered(false).iter().any(|n| n == dmabuf));
    assert!(offered(true).iter().any(|n| n == dmabuf));
}

#[test]
fn only_formats_in_plain_rows() {
    use smithay::backend::allocator::Modifier;
    let output = smithay::output::Output::new(
        "test".into(),
        smithay::output::PhysicalProperties {
            size: (0, 0).into(),
            subpixel: smithay::output::Subpixel::Unknown,
            make: String::new(),
            model: String::new(),
        },
    );
    let draw = koreink::draw::Draw::new(&output, 16, 16).unwrap();
    let formats = draw.gpu_formats();
    assert!(formats.iter().next().is_some());
    assert!(formats.iter().all(|f| f.modifier == Modifier::Linear));
}
