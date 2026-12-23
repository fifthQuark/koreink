// SPDX-License-Identifier: MIT OR Apache-2.0
//! M0 check (docs/05): Smithay 0.7.1 renders with pixman into a memory buffer and creates the
//! tablet-v2 global, before anything is built on them. No display, GPU or input device is needed.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::os::unix::net::UnixStream;
use std::sync::Arc;
use std::thread;

use smithay::backend::input::TabletToolDescriptor;
use smithay::backend::renderer::pixman::PixmanRenderer;
use smithay::backend::renderer::{Bind, Color32F, Frame, Renderer};
use smithay::input::pointer::CursorImageStatus;
use smithay::input::{Seat, SeatHandler, SeatState};
use smithay::reexports::pixman::{FormatCode, Image, Operation};
use smithay::reexports::wayland_server::backend::{ClientData, ClientId, DisconnectReason};
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::reexports::wayland_server::{Client, Display};
use smithay::utils::{Physical, Point, Rectangle, Size, Transform};
use smithay::wayland::compositor::{CompositorClientState, CompositorHandler, CompositorState};
use smithay::wayland::tablet_manager::{TabletManagerState, TabletSeatHandler};
use smithay::{delegate_compositor, delegate_seat, delegate_tablet_manager};

const W: i32 = 64;
const H: i32 = 48;

fn rect(x: i32, y: i32, w: i32, h: i32) -> Rectangle<i32, Physical> {
    Rectangle::new(Point::new(x, y), Size::new(w, h))
}

#[test]
fn pixman_renders_into_a_memory_buffer() {
    let mut renderer = PixmanRenderer::new().expect("pixman renderer");
    let mut target = Image::new(FormatCode::X8R8G8B8, W as usize, H as usize, true).unwrap();
    {
        let mut framebuffer = renderer.bind(&mut target).expect("bind memory image");
        let mut frame = renderer
            .render(&mut framebuffer, Size::new(W, H), Transform::Normal)
            .expect("start frame");
        let whole = rect(0, 0, W, H);
        frame
            .clear(Color32F::new(1.0, 1.0, 1.0, 1.0), &[whole])
            .unwrap();
        // A black square, then a pure red bar: the colors inkmap will see.
        // Learned here: `draw_solid` damage is relative to `dst`, not to the frame. Passing the
        // whole frame as damage paints from `dst`'s corner to the frame's end.
        let black = rect(8, 8, 16, 16);
        let red = rect(32, 4, 24, 4);
        frame
            .draw_solid(
                black,
                &[Rectangle::from_size(black.size)],
                Color32F::new(0.0, 0.0, 0.0, 1.0),
            )
            .unwrap();
        frame
            .draw_solid(
                red,
                &[Rectangle::from_size(red.size)],
                Color32F::new(1.0, 0.0, 0.0, 1.0),
            )
            .unwrap();
        frame.finish().unwrap().wait().unwrap();
    }

    // Copy the result into a buffer this test owns, so reading it needs no `unsafe`.
    let mut pixels = vec![0u32; (W * H) as usize];
    {
        let mut copy = Image::from_slice_mut(
            FormatCode::X8R8G8B8,
            W as usize,
            H as usize,
            &mut pixels,
            W as usize * 4,
            false,
        )
        .unwrap();
        copy.composite32(
            Operation::Src,
            &target,
            None,
            (0, 0),
            (0, 0),
            (0, 0),
            (W, H),
        );
    }
    let at = |x: i32, y: i32| pixels[(y * W + x) as usize] & 0x00ff_ffff;
    assert_eq!(at(0, 0), 0xffffff, "background");
    assert_eq!(at(8, 8), 0x000000, "square, first pixel");
    assert_eq!(at(23, 23), 0x000000, "square, last pixel");
    assert_eq!(at(24, 24), 0xffffff, "just outside the square");
    assert_eq!(at(40, 5), 0xff0000, "red bar");
    assert_eq!(at(40, 8), 0xffffff, "below the red bar");
}

struct State {
    compositor: CompositorState,
    seat_state: SeatState<State>,
}

impl SeatHandler for State {
    type KeyboardFocus = WlSurface;
    type PointerFocus = WlSurface;
    type TouchFocus = WlSurface;
    fn seat_state(&mut self) -> &mut SeatState<Self> {
        &mut self.seat_state
    }
    fn focus_changed(&mut self, _: &Seat<Self>, _: Option<&WlSurface>) {}
    fn cursor_image(&mut self, _: &Seat<Self>, _: CursorImageStatus) {}
}

impl TabletSeatHandler for State {
    fn tablet_tool_image(&mut self, _: &TabletToolDescriptor, _: CursorImageStatus) {}
}

impl CompositorHandler for State {
    fn compositor_state(&mut self) -> &mut CompositorState {
        &mut self.compositor
    }
    fn client_compositor_state<'a>(&self, client: &'a Client) -> &'a CompositorClientState {
        &client.get_data::<ClientState>().unwrap().compositor
    }
    fn commit(&mut self, _: &WlSurface) {}
}

delegate_compositor!(State);
delegate_seat!(State);
delegate_tablet_manager!(State);

#[derive(Default)]
struct ClientState {
    compositor: CompositorClientState,
}

impl ClientData for ClientState {
    fn initialized(&self, _: ClientId) {}
    fn disconnected(&self, _: ClientId, _: DisconnectReason) {}
}

/// A Wayland client that lists the globals it is offered.
mod client {
    use wayland_client::protocol::wl_registry::{self, WlRegistry};
    use wayland_client::{Connection, Dispatch, QueueHandle};

    #[derive(Default)]
    pub struct Globals(pub Vec<String>);

    impl Dispatch<WlRegistry, ()> for Globals {
        fn event(
            state: &mut Self,
            _: &WlRegistry,
            event: wl_registry::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            if let wl_registry::Event::Global { interface, .. } = event {
                state.0.push(interface);
            }
        }
    }

    pub fn list(stream: std::os::unix::net::UnixStream) -> Vec<String> {
        let connection = Connection::from_socket(stream).unwrap();
        let mut queue = connection.new_event_queue();
        let _registry = connection.display().get_registry(&queue.handle(), ());
        let mut globals = Globals::default();
        queue.roundtrip(&mut globals).unwrap();
        globals.0
    }
}

#[test]
fn tablet_v2_global_is_offered_to_clients() {
    let mut display = Display::<State>::new().unwrap();
    let handle = display.handle();
    let mut seat_state = SeatState::new();
    let _seat = seat_state.new_wl_seat(&handle, "seat0");
    let _tablets = TabletManagerState::new::<State>(&handle);
    let mut state = State {
        compositor: CompositorState::new::<State>(&handle),
        seat_state,
    };

    let (server_end, client_end) = UnixStream::pair().unwrap();
    handle
        .clone()
        .insert_client(server_end, Arc::new(ClientState::default()))
        .unwrap();
    let client = thread::spawn(move || client::list(client_end));

    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while !client.is_finished() {
        assert!(
            std::time::Instant::now() < deadline,
            "client did not finish"
        );
        display.dispatch_clients(&mut state).unwrap();
        display.flush_clients().unwrap();
        thread::sleep(std::time::Duration::from_millis(2));
    }
    let globals = client.join().unwrap();
    assert!(
        globals.iter().any(|g| g == "zwp_tablet_manager_v2"),
        "globals: {globals:?}"
    );
    assert!(
        globals.iter().any(|g| g == "wl_seat"),
        "globals: {globals:?}"
    );
}
