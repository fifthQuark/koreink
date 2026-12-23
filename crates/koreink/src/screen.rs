// SPDX-License-Identifier: MIT OR Apache-2.0
//! The frame path after combining (docs/01, "Frame path", steps 4 and 5): the shadow buffer is
//! mapped by `inkmap` into the persistent mapped frame, which is compared with what the panel
//! shows, so that only pixels that really changed are committed.
//!
//! Pure code with no Wayland in it, so the M2 checks can test it directly.

use inkmap::{Frame, FrameMut, Lut, Panel, Quality, Rect, expand, map};

/// Shadow, mapped and shown frames for one panel, all XRGB8888 in panel pixels.
#[derive(Debug)]
pub struct Screen {
    panel: Panel,
    lut: Lut,
    w: usize,
    h: usize,
    shadow: Vec<u32>,
    mapped: Vec<u32>,
    shown: Vec<u32>,
}

impl Screen {
    /// A screen whose shadow is white. Nothing counts as shown yet: the first [`Screen::update`]
    /// of the whole frame commits everything.
    pub fn new(panel: Panel, lut: Lut, w: usize, h: usize) -> Screen {
        let n = w.saturating_mul(h);
        Screen {
            panel,
            lut,
            w,
            h,
            shadow: vec![0x00ff_ffff; n],
            mapped: vec![0; n],
            // A value no mapped pixel has (mapped pixels have a zero top byte), so the first
            // update finds every pixel changed.
            shown: vec![u32::MAX; n],
        }
    }

    /// Width and height in panel pixels.
    pub fn size(&self) -> (usize, usize) {
        (self.w, self.h)
    }

    /// The whole frame as a rectangle.
    pub fn full(&self) -> Rect {
        Rect::new(0, 0, self.w, self.h)
    }

    /// The panel profile.
    pub fn panel(&self) -> &Panel {
        &self.panel
    }

    /// The color table in use.
    pub fn lut(&self) -> &Lut {
        &self.lut
    }

    /// Replace the color table, after a tone or color change. Call [`Screen::update`] with
    /// [`Screen::full`] afterwards.
    pub fn set_lut(&mut self, lut: Lut) {
        self.lut = lut;
    }

    /// The combined windows, before mapping.
    pub fn shadow(&self) -> &[u32] {
        &self.shadow
    }

    /// The combined windows, for the renderer to write into.
    pub fn shadow_mut(&mut self) -> &mut [u32] {
        &mut self.shadow
    }

    /// What the panel shows now.
    pub fn shown(&self) -> &[u32] {
        &self.shown
    }

    /// Forget what the panel shows, so the next update of an area commits all of it. Used for a
    /// full clean refresh and when a panel returns.
    pub fn forget_shown(&mut self) {
        self.shown.fill(u32::MAX);
    }

    /// Map the `damage` rectangles from the shadow, compare with what is shown, and return the
    /// rectangles that really changed. Those are now counted as shown: the caller commits them.
    pub fn update(&mut self, damage: &[Rect], q: Quality) -> Vec<Rect> {
        self.update_measured(damage, q).rects
    }

    /// [`Screen::update`], also saying what kind of change it was, for the refresh policy.
    pub fn update_measured(&mut self, damage: &[Rect], q: Quality) -> Update {
        let (w, h) = (self.w, self.h);
        let mut changed: Vec<Rect> = Vec::new();
        let mut kind = Kind {
            two_level: true,
            color: false,
        };
        for &area in damage {
            let area = expand(&self.panel, area.clip(w, h)).clip(w, h);
            if area.w == 0 || area.h == 0 {
                continue;
            }
            let src = Frame {
                px: &self.shadow,
                stride: w,
                w,
                h,
            };
            let dst = FrameMut {
                px: &mut self.mapped,
                stride: w,
                w,
                h,
            };
            if map(&self.lut, q, src, dst, area).is_err() {
                // Sizes are fixed at creation, so this does not happen; show nothing rather than
                // wrong pixels.
                continue;
            }
            if let Some(r) = self.commit_changes(area, &mut kind) {
                add_rect(&mut changed, r);
            }
        }
        let pixels: usize = changed.iter().map(|r| r.w * r.h).sum();
        Update {
            area: pixels as f64 / (w * h).max(1) as f64,
            two_level: kind.two_level && !changed.is_empty(),
            color: kind.color,
            rects: changed,
        }
    }

    /// Copy changed pixels of `area` from mapped to shown, returning their bounding box.
    fn commit_changes(&mut self, area: Rect, kind: &mut Kind) -> Option<Rect> {
        let (mut x0, mut y0, mut x1, mut y1) = (usize::MAX, usize::MAX, 0, 0);
        for y in area.y..area.y + area.h {
            let start = y * self.w + area.x;
            let end = start + area.w;
            let (Some(m), Some(s)) = (self.mapped.get(start..end), self.shown.get_mut(start..end))
            else {
                continue;
            };
            let Some(first) = m.iter().zip(s.iter()).position(|(a, b)| a != b) else {
                continue;
            };
            let last = m
                .iter()
                .zip(s.iter())
                .rposition(|(a, b)| a != b)
                .unwrap_or(first);
            if let (Some(from), Some(to)) = (m.get(first..=last), s.get_mut(first..=last)) {
                for (&new, &old) in from.iter().zip(to.iter()) {
                    if new == old {
                        continue;
                    }
                    kind.two_level &= extreme(new) && extreme(old);
                    kind.color |= colored(new);
                }
                to.copy_from_slice(from);
            }
            x0 = x0.min(area.x + first);
            x1 = x1.max(area.x + last + 1);
            y0 = y0.min(y);
            y1 = y1.max(y + 1);
        }
        (x0 < x1).then(|| Rect::new(x0, y0, x1 - x0, y1 - y0))
    }
}

/// What a [`Screen::update_measured`] changed.
#[derive(Debug, Clone, Default)]
pub struct Update {
    /// The changed rectangles, to commit.
    pub rects: Vec<Rect>,
    /// Their area as a share of the screen.
    pub area: f64,
    /// Every changed pixel was black or white before and after.
    pub two_level: bool,
    /// Some changed pixel is colored.
    pub color: bool,
}

struct Kind {
    two_level: bool,
    color: bool,
}

/// Black or white in a mapped frame: every channel fully off or fully on.
fn extreme(px: u32) -> bool {
    matches!(px & 0x00ff_ffff, 0 | 0x00ff_ffff)
}

/// A mapped pixel whose channels differ.
fn colored(px: u32) -> bool {
    let (r, g, b) = ((px >> 16) & 0xff, (px >> 8) & 0xff, px & 0xff);
    r != g || g != b
}

/// Add `r` to a list of rectangles, merging it with any it overlaps or touches.
pub fn add_rect(list: &mut Vec<Rect>, mut r: Rect) {
    loop {
        let Some(i) = list.iter().position(|o| touches(*o, r)) else {
            list.push(r);
            return;
        };
        let o = list.swap_remove(i);
        let (x0, y0) = (o.x.min(r.x), o.y.min(r.y));
        let (x1, y1) = ((o.x + o.w).max(r.x + r.w), (o.y + o.h).max(r.y + r.h));
        r = Rect::new(x0, y0, x1 - x0, y1 - y0);
    }
}

fn touches(a: Rect, b: Rect) -> bool {
    a.x <= b.x + b.w && b.x <= a.x + a.w && a.y <= b.y + b.h && b.y <= a.y + a.h
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(w: usize, h: usize) -> Screen {
        let panel = Panel::parse(include_str!("../../../panels/generic-mono16.ini")).unwrap();
        let lut = Lut::build(&panel, &inkmap::Tone::default());
        Screen::new(panel, lut, w, h)
    }

    #[test]
    fn first_update_commits_everything_then_nothing() {
        let mut s = screen(40, 30);
        assert_eq!(s.update(&[s.full()], Quality::Full), vec![s.full()]);
        assert!(s.update(&[s.full()], Quality::Full).is_empty());
    }

    #[test]
    fn a_small_change_commits_a_small_area() {
        let mut s = screen(40, 30);
        s.update(&[s.full()], Quality::Full);
        let w = s.w;
        for y in 10..14 {
            for x in 20..23 {
                s.shadow_mut()[y * w + x] = 0;
            }
        }
        // Damage reported larger than the change: only the change is committed.
        let changed = s.update(&[Rect::new(15, 5, 20, 20)], Quality::Full);
        assert_eq!(changed, vec![Rect::new(20, 10, 3, 4)]);
    }

    #[test]
    fn a_gray_that_maps_to_the_same_level_costs_nothing() {
        let mut s = screen(8, 8);
        s.update(&[s.full()], Quality::Full);
        s.shadow_mut().fill(0x00fe_fefe);
        assert!(s.update(&[s.full()], Quality::Full).is_empty());
    }

    #[test]
    fn merging_rectangles() {
        let mut list = Vec::new();
        add_rect(&mut list, Rect::new(0, 0, 2, 2));
        add_rect(&mut list, Rect::new(10, 10, 2, 2));
        add_rect(&mut list, Rect::new(2, 0, 9, 11));
        assert_eq!(list, vec![Rect::new(0, 0, 12, 12)]);
    }
}
