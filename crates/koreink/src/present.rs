// SPDX-License-Identifier: MIT OR Apache-2.0
//! Showing committed frames (docs/01, "Frame path", step 7). Each backend implements
//! [`Presenter`]: headless keeps nothing, nested shows a window, KMS commits with damage clips,
//! and a presenter bridge receives buffers over a socket.

use inkmap::{Frame, FrameMut, Rect};

use crate::policy::Refresh;
use crate::refresh::Link;
use crate::screen::Screen;

/// Something that shows what the panel shows.
pub trait Presenter: std::fmt::Debug {
    /// Show `screen.shown()`; only `rects` changed since the last call, to be refreshed as
    /// `refresh` says. With `simulate`, show how the panel should look instead
    /// (`inkmap::simulate`).
    fn present(&mut self, screen: &Screen, rects: &[Rect], refresh: Refresh, simulate: bool);

    /// A presenter bridge (re)connected. True if this presenter took it.
    fn attach_bridge(&mut self, _link: Link) -> bool {
        false
    }

    /// True while this presenter waits for its bridge.
    fn wants_bridge(&self) -> bool {
        false
    }

    /// Draw the last frame again, after the window was uncovered or resized.
    fn redraw(&mut self) {}

    /// Size of the space absolute pointer positions are given in, such as a nested window.
    /// `None` means panel pixels.
    fn input_area(&self) -> Option<(i32, i32)> {
        None
    }

    /// Panel position for a position in [`Presenter::input_area`], or `None` outside the panel.
    fn to_panel(&self, x: f64, y: f64) -> Option<(f64, f64)> {
        Some((x, y))
    }

    /// The seat was taken away, for example by a switch to another virtual terminal.
    fn pause(&mut self) {}

    /// The seat is back. True if the screen works again; the compositor then redraws it all.
    fn resume(&mut self) -> bool {
        true
    }

    /// Switch to another virtual terminal, where there are any.
    fn change_vt(&mut self, _vt: i32) {}
}

/// Fill `out` with how the whole shown frame should look on the panel (`inkmap::simulate`).
/// False if that failed, which only happens when the sizes disagree.
pub fn simulated(screen: &Screen, out: &mut Vec<u32>) -> bool {
    let (w, h) = screen.size();
    out.resize(w * h, 0);
    inkmap::simulate(
        screen.panel(),
        Frame {
            px: screen.shown(),
            stride: w,
            w,
            h,
        },
        FrameMut {
            px: out,
            stride: w,
            w,
            h,
        },
    )
    .is_ok()
}

/// The headless backend: a fixed-size output that shows nothing. Commits are still counted by
/// the compositor, and `koreinkctl shot` reads the frames.
#[derive(Debug, Default)]
pub struct Headless;

impl Presenter for Headless {
    fn present(&mut self, _: &Screen, _: &[Rect], _: Refresh, _: bool) {}
}
