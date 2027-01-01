// SPDX-License-Identifier: MIT OR Apache-2.0
//! Pen checks from docs/06: a recorded pen log replayed into the compositor reaches a tablet-v2
//! client with the same pressure, tilt and IDs; a palm during a stroke gives no input; the pen
//! lands right in all four rotations; calibration, the side button and the hand rule (D95).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;

use std::sync::mpsc::channel;
use std::time::Duration;

use common::{Client, Cmd, PenSeen, compositor, connect, run_for};
use inkmap::Rect;
use koreink::rotation::Rotation;
use koreink::run::Compositor;
use koreink::state::PenAxes;
use smithay::backend::input::{TabletToolCapabilities, TabletToolDescriptor, TabletToolType};
use smithay::wayland::tablet_manager::TabletDescriptor;

const W: usize = 300;
const H: usize = 400;
/// Vendor and product of the pen in the log.
const VID: u32 = 0x2d1f;
const PID: u32 = 0x0095;

/// The tablet as `input::tablet_of` builds it from a libinput device with these IDs.
fn tablet() -> TabletDescriptor {
    TabletDescriptor {
        name: "Test Pen".into(),
        usb_id: Some((VID, PID)),
        syspath: None,
    }
}

fn pen() -> TabletToolDescriptor {
    TabletToolDescriptor {
        tool_type: TabletToolType::Pen,
        hardware_serial: 7,
        hardware_id_wacom: 0,
        capabilities: TabletToolCapabilities::PRESSURE | TabletToolCapabilities::TILT,
    }
}

/// A recorded pen event.
#[derive(Clone, Copy)]
enum Rec {
    Near((f64, f64)),
    Away((f64, f64)),
    Move((f64, f64), f64, (f64, f64)),
    Tip((f64, f64), bool),
}

/// A short stroke: near, down, five moves with rising pressure and changing tilt, up, away.
fn stroke() -> Vec<Rec> {
    let mut log = vec![Rec::Near((100.0, 100.0)), Rec::Tip((100.0, 100.0), true)];
    for i in 1..=5 {
        let f = f64::from(i);
        log.push(Rec::Move(
            (100.0 + 10.0 * f, 100.0 + 5.0 * f),
            0.15 * f,
            (-20.0 + 4.0 * f, 10.0 - f),
        ));
    }
    log.push(Rec::Tip((150.0, 125.0), false));
    log.push(Rec::Away((150.0, 125.0)));
    log
}

fn replay(c: &mut Compositor, log: &[Rec]) {
    let (t, p) = (tablet(), pen());
    for (i, r) in log.iter().enumerate() {
        let time = i as u32 * 8;
        match *r {
            Rec::Near(at) => {
                c.state.pen_proximity(&t, &p, at, true, time);
                c.state.pen_motion(&t, &p, at, PenAxes::default(), time);
            }
            Rec::Away(at) => c.state.pen_proximity(&t, &p, at, false, time),
            Rec::Move(at, pressure, tilt) => c.state.pen_motion(
                &t,
                &p,
                at,
                PenAxes {
                    pressure: Some(pressure),
                    tilt: Some(tilt),
                    distance: None,
                },
                time,
            ),
            Rec::Tip(at, down) => c.state.pen_tip(&t, &p, at, down, time),
        }
        run_for(c, Duration::from_millis(8));
    }
}

fn ask<T>(
    c: &mut Compositor,
    client: &Client,
    cmd: impl FnOnce(std::sync::mpsc::Sender<T>) -> Cmd,
) -> T {
    let (tx, rx) = channel();
    client.tx.send(cmd(tx)).unwrap();
    for _ in 0..1000 {
        run_for(c, Duration::from_millis(10));
        if let Ok(v) = rx.try_recv() {
            return v;
        }
    }
    panic!("client did not answer");
}

#[test]
fn a_replayed_pen_log_reaches_the_app_unchanged() {
    let mut c = compositor("generic-mono16", W, H);
    let client = connect(&mut c);
    replay(&mut c, &stroke());
    let seen = ask(&mut c, &client, Cmd::Pen);
    assert!(
        seen.contains(&PenSeen::Tablet { vid: VID, pid: PID }),
        "vendor and product unchanged: {seen:?}"
    );
    let order: Vec<&PenSeen> = seen
        .iter()
        .filter(|s| matches!(s, PenSeen::In | PenSeen::Down | PenSeen::Up | PenSeen::Out))
        .collect();
    assert_eq!(
        order,
        [&PenSeen::In, &PenSeen::Down, &PenSeen::Up, &PenSeen::Out]
    );
    let pressures: Vec<u32> = seen
        .iter()
        .filter_map(|s| match s {
            PenSeen::Pressure(p) => Some(*p),
            _ => None,
        })
        .collect();
    let want: Vec<u32> = (1..=5)
        .map(|i| (0.15 * f64::from(i) * 65535.0).round() as u32)
        .collect();
    assert_eq!(pressures, want);
    let tilts: Vec<(f64, f64)> = seen
        .iter()
        .filter_map(|s| match s {
            PenSeen::Tilt(x, y) => Some((*x, *y)),
            _ => None,
        })
        .collect();
    assert_eq!(tilts.len(), 5);
    for (i, (x, y)) in tilts.iter().enumerate() {
        let f = (i + 1) as f64;
        // tablet-v2 carries tilt as 24.8 fixed point.
        assert!((x - (-20.0 + 4.0 * f)).abs() < 0.01 && (y - (10.0 - f)).abs() < 0.01);
    }
    let last = seen.iter().rev().find_map(|s| match s {
        PenSeen::Motion(x, y) => Some((*x, *y)),
        _ => None,
    });
    assert_eq!(last, Some((150.0, 125.0)));
}

#[test]
fn a_palm_during_a_stroke_gives_no_input() {
    let mut c = compositor("generic-mono16", W, H);
    let client = connect(&mut c);
    let log = stroke();
    let (head, tail) = log.split_at(4);
    replay(&mut c, head);
    // The hand rests on the panel mid-stroke, and moves.
    c.state.touch_down(0, (200.0, 300.0), 100);
    c.state.touch_frame();
    c.state.touch_motion(0, (210.0, 310.0), 110);
    c.state.touch_frame();
    replay(&mut c, tail);
    c.state.touch_up(0, 200);
    c.state.touch_frame();
    run_for(&mut c, Duration::from_millis(400));
    assert!(
        ask(&mut c, &client, Cmd::Touches).is_empty(),
        "no touch reached the app"
    );
    // Well after the pen left, touch works again.
    c.state.touch_down(1, (50.0, 50.0), 900);
    c.state.touch_frame();
    c.state.touch_up(1, 950);
    c.state.touch_frame();
    run_for(&mut c, Duration::from_millis(400));
    assert_eq!(ask(&mut c, &client, Cmd::Touches), vec![(50.0, 50.0)]);
}

#[test]
fn a_touch_already_down_is_cancelled_when_the_pen_comes_near() {
    let mut c = compositor("generic-mono16", W, H);
    let client = connect(&mut c);
    // Two-finger gestures are on, so a lone finger is held briefly; let it reach the app first.
    c.state.touch_down(0, (200.0, 300.0), 0);
    c.state.touch_frame();
    run_for(&mut c, Duration::from_millis(300));
    replay(&mut c, &stroke());
    c.state.touch_motion(0, (220.0, 320.0), 400);
    c.state.touch_up(0, 410);
    c.state.touch_frame();
    run_for(&mut c, Duration::from_millis(100));
    // The app saw the finger go down once; nothing after the pen came near.
    assert_eq!(ask(&mut c, &client, Cmd::Touches), vec![(200.0, 300.0)]);
}

#[test]
fn pen_position_is_right_in_all_four_rotations() {
    for deg in [0, 90, 180, 270] {
        let r = Rotation::from_degrees(deg).unwrap();
        let mut c = compositor("generic-mono16", W, H);
        c.state.set_rotation(r);
        let client = connect(&mut c);
        let at = (60.0, 90.0);
        replay(&mut c, &[Rec::Near(at), Rec::Away(at)]);
        let seen = ask(&mut c, &client, Cmd::Pen);
        let got = seen.iter().find_map(|s| match s {
            PenSeen::Motion(x, y) => Some((*x, *y)),
            _ => None,
        });
        let want = r.to_logical(at, (W as f64, H as f64));
        assert_eq!(got, Some(want), "{deg}°");
    }
}

/// Pixels per millimetre the compositor assumes (300 dpi).
const PX_PER_MM: f64 = 300.0 / 25.4;

/// A pen that reports shifted, scaled and slightly turned positions.
fn skewed((x, y): (f64, f64)) -> (f64, f64) {
    let (s, c) = 0.012f64.sin_cos();
    let (x, y) = (x * 1.02, y * 0.985);
    (c * x - s * y + 6.0, s * x + c * y - 4.0)
}

/// Calibrate with five taps the way the shell does: crosses and taps as points of the turned
/// picture, taps where the skewed pen reports them.
fn calibrate(
    c: &mut Compositor,
    r: Rotation,
    raw: impl Fn((f64, f64)) -> (f64, f64),
) -> Option<usize> {
    let (t, p) = (tablet(), pen());
    c.state.pen_device_added(&t, true);
    c.state.pen_calibrate_start();
    let panel = (W as f64, H as f64);
    let crosses = [
        (30.0, 40.0),
        (270.0, 40.0),
        (270.0, 360.0),
        (30.0, 360.0),
        (150.0, 200.0),
    ];
    let mut points = Vec::new();
    for (i, aim) in crosses.iter().enumerate() {
        let at = raw(*aim);
        let time = 1000 + i as u32 * 100;
        c.state.pen_proximity(&t, &p, at, true, time);
        c.state.pen_tip(&t, &p, at, true, time + 10);
        c.state.pen_tip(&t, &p, at, false, time + 20);
        c.state.pen_proximity(&t, &p, at, false, time + 30);
        let a = r.to_logical(*aim, panel);
        let b = r.to_logical(at, panel);
        points.push([a.0, a.1, b.0, b.1]);
    }
    let (key, fit) = c.state.pen_calibrate_fit(&points).unwrap();
    assert_eq!(key, "2d1f:0095:Test Pen");
    fit.redo
}

#[test]
fn a_calibrated_pen_lands_within_half_a_millimetre_in_all_rotations() {
    for deg in [0, 90, 180, 270] {
        let r = Rotation::from_degrees(deg).unwrap();
        let mut c = compositor("generic-mono16", W, H);
        c.state.set_rotation(r);
        let client = connect(&mut c);
        assert_eq!(calibrate(&mut c, r, skewed), None, "{deg}°");
        let _ = ask(&mut c, &client, Cmd::Pen);
        for at in [(60.0, 90.0), (250.0, 330.0), (150.0, 20.0)] {
            replay(&mut c, &[Rec::Near(skewed(at)), Rec::Away(skewed(at))]);
            let seen = ask(&mut c, &client, Cmd::Pen);
            let got = seen
                .iter()
                .find_map(|s| match s {
                    PenSeen::Motion(x, y) => Some((*x, *y)),
                    _ => None,
                })
                .unwrap();
            let want = r.to_logical(at, (W as f64, H as f64));
            let off = (got.0 - want.0).hypot(got.1 - want.1);
            assert!(off <= 0.5 * PX_PER_MM, "{deg}°: {got:?} vs {want:?}");
        }
    }
}

#[test]
fn a_calibration_not_kept_undoes_itself() {
    let mut c = compositor("generic-mono16", W, H);
    assert_eq!(calibrate(&mut c, Rotation::R0, skewed), None);
    let key = "2d1f:0095:Test Pen";
    assert_ne!(c.state.pens.map_for(key), koreink::pen::Map::IDENTITY);
    let t = c.now() + koreink::pen::TRIAL + Duration::from_millis(10);
    c.set_time(t);
    c.dispatch(Some(Duration::from_millis(1))).unwrap();
    assert_eq!(c.state.pens.map_for(key), koreink::pen::Map::IDENTITY);
}

#[test]
fn a_bad_tap_is_asked_for_again_and_nothing_changes() {
    let mut c = compositor("generic-mono16", W, H);
    let redo = calibrate(&mut c, Rotation::R0, |p| {
        if p == (270.0, 360.0) {
            (200.0, 300.0)
        } else {
            skewed(p)
        }
    });
    assert_eq!(redo, Some(2));
    assert_eq!(
        c.state.pens.map_for("2d1f:0095:Test Pen"),
        koreink::pen::Map::IDENTITY
    );
    assert!(c.state.pens.capture, "still collecting taps");
}

#[test]
fn the_side_button_makes_the_pen_an_eraser_while_held() {
    let mut c = compositor("generic-mono16", W, H);
    let client = connect(&mut c);
    let (t, p) = (tablet(), pen());
    replay(
        &mut c,
        &[Rec::Near((100.0, 100.0)), Rec::Tip((100.0, 100.0), true)],
    );
    c.state.pen_button(&t, &p, 0x14b, true, 100);
    run_for(&mut c, Duration::from_millis(20));
    c.state.pen_button(&t, &p, 0x14b, false, 120);
    run_for(&mut c, Duration::from_millis(20));
    let seen = ask(&mut c, &client, Cmd::Pen);
    let order: Vec<&PenSeen> = seen
        .iter()
        .filter(|s| matches!(s, PenSeen::In | PenSeen::Down | PenSeen::Up | PenSeen::Out))
        .collect();
    // Pen in and down; pen up and out, eraser in and down; eraser up and out, pen in and down.
    use PenSeen::{Down, In, Out, Up};
    assert_eq!(
        order,
        [&In, &Down, &Up, &Out, &In, &Down, &Up, &Out, &In, &Down]
    );
}

#[test]
fn with_ignore_hand_off_a_touch_during_a_stroke_reaches_the_app() {
    let mut c = compositor("generic-mono16", W, H);
    c.state.pens.settings.ignore_hand = false;
    let client = connect(&mut c);
    let log = stroke();
    let (head, tail) = log.split_at(4);
    replay(&mut c, head);
    c.state.touch_down(0, (200.0, 300.0), 100);
    c.state.touch_frame();
    c.state.touch_up(0, 120);
    c.state.touch_frame();
    replay(&mut c, tail);
    run_for(&mut c, Duration::from_millis(400));
    assert_eq!(ask(&mut c, &client, Cmd::Touches), vec![(200.0, 300.0)]);
}

/// Put the pen down at (60, 60) in panel pixels, change `fills` while the whole window is reported
/// as changed, and return which of them the screen then shows: at once, and once the pen rests.
fn written(rotation: Rotation, fills: &[Rect]) -> (Vec<bool>, Vec<bool>) {
    let mut c = compositor("generic-mono16", W, H);
    c.state.set_rotation(rotation);
    let client = connect(&mut c);
    run_for(&mut c, Duration::from_millis(1000));
    let (t, p) = (tablet(), pen());
    let at = (60.0, 60.0);
    c.state.pen_proximity(&t, &p, at, true, 0);
    c.state.pen_tip(&t, &p, at, true, 0);
    // The window's own coordinates of each area, from its two corners.
    let place = |r: &Rect| {
        let size = (W as f64, H as f64);
        let (ax, ay) = rotation.to_logical((r.x as f64, r.y as f64), size);
        let (bx, by) = rotation.to_logical(((r.x + r.w) as f64, (r.y + r.h) as f64), size);
        let (x, y) = (ax.min(bx) as usize, ay.min(by) as usize);
        Rect::new(x, y, (ax - bx).abs() as usize, (ay - by).abs() as usize)
    };
    let list = fills.iter().map(|r| (place(r), 0)).collect();
    client.tx.send(Cmd::FillDamageAll(list)).unwrap();
    let shown = |c: &Compositor| -> Vec<bool> {
        let px = c.state.screen.shadow();
        fills
            .iter()
            .map(|r| px[(r.y + r.h / 2) * W + r.x + r.w / 2] & 0xff == 0)
            .collect()
    };
    // The pen stays down and moving, so it is not resting.
    let mut handled = false;
    let mut after = 0;
    while after < 10 {
        c.state.pen_motion(&t, &p, at, PenAxes::default(), 0);
        run_for(&mut c, Duration::from_millis(10));
        handled |= client.done.try_recv().is_ok();
        after += u32::from(handled);
    }
    let now = shown(&c);
    c.state.pen_tip(&t, &p, at, false, 0);
    run_for(&mut c, Duration::from_millis(1000));
    (now, shown(&c))
}

#[test]
fn ink_comes_first_and_the_rest_when_the_pen_rests() {
    let ink = Rect::new(50, 50, 20, 6);
    for deg in [0, 90, 180, 270] {
        let rotation = Rotation::from_degrees(deg).unwrap();
        // One pixel high in the window, so the check of some rows can miss it.
        let thin = match deg {
            0 | 180 => Rect::new(200, 300, 20, 1),
            _ => Rect::new(200, 300, 1, 20),
        };
        let (now, later) = written(rotation, &[ink, thin]);
        assert!(now[0], "{deg}°: ink is drawn at once");
        assert!(!now[1], "{deg}°: a line the check missed waits for the pen");
        assert_eq!(later, [true, true], "{deg}°");
    }
}

#[test]
fn a_real_change_away_from_the_pen_is_drawn_at_once() {
    let ink = Rect::new(50, 50, 20, 6);
    let panel = Rect::new(150, 200, 100, 100);
    let (now, later) = written(Rotation::R0, &[ink, panel]);
    assert_eq!(now, [true, true]);
    assert_eq!(later, [true, true]);
}

#[test]
fn extra_speed_for_the_pen_ends_when_it_is_turned_off() {
    let mut c = compositor("generic-mono16", W, H);
    let _client = connect(&mut c);
    run_for(&mut c, Duration::from_millis(100));
    let (t, p) = (tablet(), pen());
    assert_eq!(c.state.state_json()["pen_boost"], true);
    c.state.pen_proximity(&t, &p, (60.0, 60.0), true, 0);
    assert!(c.state.pen_speed_held());
    // Off in the middle of it: taken back at the next tick, and not asked for again.
    c.state.set_pen_boost(false);
    run_for(&mut c, Duration::from_millis(20));
    assert!(!c.state.pen_speed_held());
    c.state.pen_tip(&t, &p, (60.0, 60.0), true, 0);
    c.state
        .pen_motion(&t, &p, (70.0, 60.0), PenAxes::default(), 0);
    run_for(&mut c, Duration::from_millis(20));
    assert!(!c.state.pen_speed_held());
    assert_eq!(c.state.state_json()["pen_boost"], false);
    // On again, and gone by itself some time after the pen left.
    c.state.set_pen_boost(true);
    c.state
        .pen_motion(&t, &p, (80.0, 60.0), PenAxes::default(), 0);
    c.state.pen_tip(&t, &p, (80.0, 60.0), false, 0);
    c.state.pen_proximity(&t, &p, (80.0, 60.0), true, 0);
    assert!(c.state.pen_speed_held());
    c.state.pen_proximity(&t, &p, (80.0, 60.0), false, 0);
    run_for(&mut c, Duration::from_millis(2500));
    assert!(!c.state.pen_speed_held());
}
