// SPDX-License-Identifier: MIT OR Apache-2.0
//! Basic input for M2: keys to the focused window, and an absolute pointer that focuses what it
//! clicks. Enough to use an app nested or on KMS. Touch, gestures, rotation and the on-screen
//! keyboard come in M3 (docs/05).

use smithay::backend::input::{
    AbsolutePositionEvent, Axis, Event, InputBackend, InputEvent, KeyboardKeyEvent,
    PointerAxisEvent, PointerButtonEvent, PointerMotionEvent,
};
use smithay::desktop::WindowSurfaceType;
use smithay::input::keyboard::FilterResult;
use smithay::input::pointer::{AxisFrame, ButtonEvent, MotionEvent};
use smithay::utils::{Logical, Point, SERIAL_COUNTER};

use crate::state::Koreink;

/// `XF86Switch_VT_1`: xkbcommon turns Ctrl+Alt+F1 into it, and F2 to F12 follow in order.
const VT_1: u32 = 0x1008_fe01;

/// Handle one input event.
pub fn handle<B: InputBackend>(state: &mut Koreink, event: InputEvent<B>) {
    match event {
        InputEvent::Keyboard { event } => {
            let serial = SERIAL_COUNTER.next_serial();
            let time = Event::time_msec(&event);
            let pressed = event.state() == smithay::backend::input::KeyState::Pressed;
            if let Some(keyboard) = state.seat.get_keyboard() {
                let vt = keyboard.input::<i32, _>(
                    state,
                    event.key_code(),
                    event.state(),
                    serial,
                    time,
                    |_, _, key| {
                        let sym = key.modified_sym().raw();
                        match sym.checked_sub(VT_1) {
                            Some(n @ 0..12) if pressed => FilterResult::Intercept(n as i32 + 1),
                            _ => FilterResult::Forward,
                        }
                    },
                );
                if let Some(vt) = vt {
                    state.change_vt(vt);
                }
            }
        }
        InputEvent::PointerMotionAbsolute { event } => {
            let (aw, ah) = state.input_area();
            let Some(location) = state.to_panel(event.x_transformed(aw), event.y_transformed(ah))
            else {
                return;
            };
            pointer_to(state, location, Event::time_msec(&event));
        }
        InputEvent::PointerMotion { event } => {
            let Some(pointer) = state.seat.get_pointer() else {
                return;
            };
            let (w, h) = state.screen.size();
            let mut to = pointer.current_location() + event.delta();
            to.x = to.x.clamp(0.0, w as f64 - 1.0);
            to.y = to.y.clamp(0.0, h as f64 - 1.0);
            pointer_to(state, to, Event::time_msec(&event));
        }
        InputEvent::PointerButton { event } => {
            let serial = SERIAL_COUNTER.next_serial();
            let Some(pointer) = state.seat.get_pointer() else {
                return;
            };
            if event.state() == smithay::backend::input::ButtonState::Pressed {
                let location = pointer.current_location();
                let window = state.space.element_under(location).map(|(w, _)| w.clone());
                if window.is_some() {
                    state.focus(window);
                }
            }
            pointer.button(
                state,
                &ButtonEvent {
                    button: event.button_code(),
                    state: event.state(),
                    serial,
                    time: Event::time_msec(&event),
                },
            );
            pointer.frame(state);
        }
        InputEvent::PointerAxis { event } => {
            let Some(pointer) = state.seat.get_pointer() else {
                return;
            };
            let mut frame = AxisFrame::new(Event::time_msec(&event)).source(event.source());
            for axis in [Axis::Vertical, Axis::Horizontal] {
                let amount = event
                    .amount(axis)
                    .or_else(|| event.amount_v120(axis).map(|v| v * 15.0 / 120.0));
                if let Some(a) = amount.filter(|a| *a != 0.0) {
                    frame = frame.value(axis, a);
                }
            }
            pointer.axis(state, frame);
            pointer.frame(state);
        }
        _ => {}
    }
}

fn pointer_to(state: &mut Koreink, location: Point<f64, Logical>, time: u32) {
    let Some(pointer) = state.seat.get_pointer() else {
        return;
    };
    let under = state
        .space
        .element_under(location)
        .and_then(|(window, loc)| {
            window
                .surface_under(location - loc.to_f64(), WindowSurfaceType::ALL)
                .map(|(s, p)| (s, (p + loc).to_f64()))
        });
    pointer.motion(
        state,
        under,
        &MotionEvent {
            location,
            serial: SERIAL_COUNTER.next_serial(),
            time,
        },
    );
    pointer.frame(state);
}
