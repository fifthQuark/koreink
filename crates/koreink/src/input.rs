// SPDX-License-Identifier: MIT OR Apache-2.0
//! Input from libinput or the nested window: keys (with page buttons, docs/04), pointer, touch
//! (through the gesture matcher) and pen (tablet-v2, docs/06), all in panel coordinates and then
//! turned with the picture.

use smithay::backend::input::{
    AbsolutePositionEvent, Axis, Device, DeviceCapability, Event, InputBackend, InputEvent,
    KeyboardKeyEvent, PointerAxisEvent, PointerButtonEvent, PointerMotionEvent, ProximityState,
    TabletToolButtonEvent, TabletToolEvent, TabletToolProximityEvent, TabletToolTipEvent,
    TabletToolTipState, TouchEvent,
};
use smithay::wayland::tablet_manager::TabletDescriptor;

use crate::state::PenAxes;
use smithay::input::keyboard::FilterResult;
use smithay::input::pointer::{AxisFrame, ButtonEvent, MotionEvent};
use smithay::utils::{Logical, Point, SERIAL_COUNTER};

use crate::state::Koreink;

/// `XF86Switch_VT_1`: xkbcommon turns Ctrl+Alt+F1 into it, and F2 to F12 follow in order.
const VT_1: u32 = 0x1008_fe01;

/// Linux key codes for the power and sleep keys.
const KEY_POWER: u32 = 116;
const KEY_SLEEP: u32 = 142;

/// Handle one input event.
pub fn handle<B: InputBackend>(state: &mut Koreink, event: InputEvent<B>) {
    if !matches!(
        event,
        InputEvent::DeviceAdded { .. } | InputEvent::DeviceRemoved { .. }
    ) {
        state.activity();
    }
    match event {
        InputEvent::Keyboard { event } => {
            let serial = SERIAL_COUNTER.next_serial();
            let time = Event::time_msec(&event);
            let pressed = event.state() == smithay::backend::input::KeyState::Pressed;
            // Page buttons are translated before the keyboard map, and only for their device.
            let code = event.key_code().raw().saturating_sub(8);
            let device = Event::device(&event);
            if state.page_key(&device.name(), code, pressed) {
                return;
            }
            // The power and sleep keys ask the shell to sleep or wake; apps never see them
            // (docs/04, "Sleep, cover and battery").
            if matches!(code, KEY_POWER | KEY_SLEEP) {
                if pressed {
                    state.gesture_action(crate::gesture::Action::Sleep);
                }
                return;
            }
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
            let Some(p) = state.to_panel(event.x_transformed(aw), event.y_transformed(ah)) else {
                return;
            };
            let location = state.panel_to_logical((p.x, p.y));
            pointer_to(state, location, Event::time_msec(&event));
        }
        InputEvent::PointerMotion { event } => {
            let Some(pointer) = state.seat.get_pointer() else {
                return;
            };
            let (w, h) = state.logical_size();
            let mut to = pointer.current_location() + event.delta();
            to.x = to.x.clamp(0.0, w - 1.0);
            to.y = to.y.clamp(0.0, h - 1.0);
            pointer_to(state, to, Event::time_msec(&event));
        }
        InputEvent::TouchDown { event } => {
            if let Some(p) = touch_point(state, &event) {
                state.touch_down(slot(&event), p, Event::time_msec(&event));
            }
        }
        InputEvent::TouchMotion { event } => {
            if let Some(p) = touch_point(state, &event) {
                state.touch_motion(slot(&event), p, Event::time_msec(&event));
            }
        }
        InputEvent::TouchUp { event } => {
            state.touch_up(slot(&event), Event::time_msec(&event));
        }
        InputEvent::TabletToolProximity { event } => {
            if let Some(p) = touch_point(state, &event) {
                let tablet = tablet_of(&Event::device(&event));
                let near = event.state() == ProximityState::In;
                state.pen_proximity(&tablet, &event.tool(), p, near, Event::time_msec(&event));
                if near {
                    state.pen_motion(
                        &tablet,
                        &event.tool(),
                        p,
                        axes(&event),
                        Event::time_msec(&event),
                    );
                }
            }
        }
        InputEvent::TabletToolAxis { event } => {
            if let Some(p) = touch_point(state, &event) {
                let tablet = tablet_of(&Event::device(&event));
                state.pen_motion(
                    &tablet,
                    &event.tool(),
                    p,
                    axes(&event),
                    Event::time_msec(&event),
                );
            }
        }
        InputEvent::TabletToolTip { event } => {
            if let Some(p) = touch_point(state, &event) {
                let tablet = tablet_of(&Event::device(&event));
                let down = event.tip_state() == TabletToolTipState::Down;
                state.pen_tip(&tablet, &event.tool(), p, down, Event::time_msec(&event));
            }
        }
        InputEvent::TabletToolButton { event } => {
            let tablet = tablet_of(&Event::device(&event));
            let pressed = event.button_state() == smithay::backend::input::ButtonState::Pressed;
            state.pen_button(
                &tablet,
                &event.tool(),
                event.button(),
                pressed,
                Event::time_msec(&event),
            );
        }
        InputEvent::SwitchToggle { event } => {
            use smithay::backend::input::{Switch, SwitchState, SwitchToggleEvent};
            if SwitchToggleEvent::switch(&event) == Some(Switch::Lid) {
                state.set_cover(SwitchToggleEvent::state(&event) == SwitchState::On);
            }
        }
        InputEvent::TouchCancel { .. } => state.touch_cancel(),
        InputEvent::TouchFrame { .. } => state.touch_frame(),
        InputEvent::PointerButton { event } => {
            let serial = SERIAL_COUNTER.next_serial();
            let Some(pointer) = state.seat.get_pointer() else {
                return;
            };
            if event.state() == smithay::backend::input::ButtonState::Pressed {
                let location = pointer.current_location();
                state.note_panel_press(location);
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
        // Devices with keys, so Settings can offer Page Turn Buttons for a remote (docs/04), and
        // pens, so it can offer Pen (docs/06).
        InputEvent::DeviceAdded { device } => {
            if device.has_capability(DeviceCapability::Keyboard) && state.key_devices.len() < 64 {
                state.key_devices.insert(device.name());
                state.state_changed = true;
            }
            if device.has_capability(DeviceCapability::TabletTool) {
                state.pen_device_added(&tablet_of(&device), built_in(&device));
            }
        }
        InputEvent::DeviceRemoved { device } => {
            if state.key_devices.remove(&device.name()) {
                state.state_changed = true;
            }
            if device.has_capability(DeviceCapability::TabletTool) {
                state.pen_device_removed(&tablet_of(&device));
            }
        }
        _ => {}
    }
}

/// The tablet as apps should see it. Smithay 0.7.1 stores libinput's IDs as (product, vendor) and
/// sends them in that order where tablet-v2 expects (vendor, product), so they are stored the
/// other way round here; apps then get them unchanged (docs/06).
pub fn tablet_of<D: Device>(device: &D) -> TabletDescriptor {
    let mut t = TabletDescriptor::from(device);
    t.usb_id = t.usb_id.map(|(product, vendor)| (vendor, product));
    t
}

/// True when the kernel marks the device as built into the screen (`INPUT_PROP_DIRECT`), read
/// from its sysfs `properties`. A pen tablet on a desk is not (docs/06).
fn built_in<D: Device>(device: &D) -> bool {
    let Some(path) = device.syspath() else {
        return false;
    };
    ["device/properties", "properties"]
        .iter()
        .filter_map(|f| std::fs::read(path.join(f)).ok())
        .find(|b| b.len() <= 256)
        .is_some_and(|b| crate::pen::direct_from_properties(&String::from_utf8_lossy(&b)))
}

/// Pressure, tilt and distance of a pen event, where they changed.
fn axes<E: TabletToolEvent<B>, B: InputBackend>(event: &E) -> PenAxes {
    PenAxes {
        pressure: event.pressure_has_changed().then(|| event.pressure()),
        tilt: (event.tilt_has_changed()).then(|| event.tilt()),
        distance: event.distance_has_changed().then(|| event.distance()),
    }
}

/// Touch slot as a number; devices without slots (reported as -1) use 0.
fn slot<E: TouchEvent<B>, B: InputBackend>(event: &E) -> i32 {
    i32::from(event.slot()).max(0)
}

/// Panel position of a touch, or `None` outside the panel.
fn touch_point<E: AbsolutePositionEvent<B>, B: InputBackend>(
    state: &Koreink,
    event: &E,
) -> Option<(f64, f64)> {
    let (aw, ah) = state.input_area();
    state
        .to_panel(event.x_transformed(aw), event.y_transformed(ah))
        .map(|p| (p.x, p.y))
}

fn pointer_to(state: &mut Koreink, location: Point<f64, Logical>, time: u32) {
    let Some(pointer) = state.seat.get_pointer() else {
        return;
    };
    let under = state.surface_under(location);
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
