// SPDX-License-Identifier: MIT OR Apache-2.0
//! M3 check (docs/05): "touch and mapped pixels line up in all four rotations".
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;

use std::sync::mpsc::channel;
use std::time::Duration;

use common::{Cmd, compositor, connect, run_for, send};
use inkmap::Rect;
use koreink::rotation::Rotation;

const W: usize = 240;
const H: usize = 320;

/// Bounding box of the panel pixels that are not white.
fn dark_box(shown: &[u32], deg: u32) -> Rect {
    let (mut x0, mut y0, mut x1, mut y1) = (W, H, 0, 0);
    for y in 0..H {
        for x in 0..W {
            if shown[y * W + x] & 0x00ff_ffff != 0x00ff_ffff {
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x + 1);
                y1 = y1.max(y + 1);
            }
        }
    }
    assert!(x0 < x1, "{deg}°: nothing drawn");
    Rect::new(x0, y0, x1 - x0, y1 - y0)
}

#[test]
fn touch_and_mapped_pixels_line_up_in_all_four_rotations() {
    // A black block in the app's own top-left area, away from the edges.
    let block = Rect::new(30, 50, 40, 20);
    for deg in [0, 90, 180, 270] {
        let r = Rotation::from_degrees(deg).unwrap();
        let mut c = compositor("generic-mono16", W, H);
        c.state.set_rotation(r);
        let client = connect(&mut c);
        send(&mut c, &client, Cmd::Fill(block, 0));
        run_for(&mut c, Duration::from_secs(2));

        // The block's mapped pixels are where the turned picture puts it.
        let got = dark_box(c.state.screen.shown(), deg);
        let panel = (W as f64, H as f64);
        let a = r.to_panel((block.x as f64, block.y as f64), panel);
        let b = r.to_panel(
            ((block.x + block.w) as f64, (block.y + block.h) as f64),
            panel,
        );
        let want = Rect::new(
            a.0.min(b.0) as usize,
            a.1.min(b.1) as usize,
            (a.0 - b.0).abs() as usize,
            (a.1 - b.1).abs() as usize,
        );
        assert_eq!(got, want, "{deg}°: block drawn at the wrong place");

        // A finger on those pixels lands inside the block, in the app's coordinates.
        let centre = (
            (got.x + got.w / 2) as f64 + 0.5,
            (got.y + got.h / 2) as f64 + 0.5,
        );
        c.state.touch_down(0, centre, 1);
        c.state.touch_frame();
        c.state.touch_up(0, 2);
        c.state.touch_frame();
        run_for(&mut c, Duration::from_millis(100));
        let (tx, rx) = channel();
        client.tx.send(Cmd::Touches(tx)).unwrap();
        let mut touches = None;
        for _ in 0..1000 {
            run_for(&mut c, Duration::from_millis(10));
            if let Ok(t) = rx.try_recv() {
                touches = Some(t);
                break;
            }
        }
        let touches = touches.expect("client answered");
        assert_eq!(touches.len(), 1, "{deg}°: one touch");
        let (x, y) = touches[0];
        let inside = x >= block.x as f64
            && x < (block.x + block.w) as f64
            && y >= block.y as f64
            && y < (block.y + block.h) as f64;
        assert!(inside, "{deg}°: touch at ({x}, {y}) is outside {block:?}");
        client.tx.send(Cmd::Quit).unwrap();
    }
}
