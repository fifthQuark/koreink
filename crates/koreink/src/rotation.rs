// SPDX-License-Identifier: MIT OR Apache-2.0
//! Turning the picture (docs/04, M3). The shadow and mapped frames stay in panel coordinates, so
//! dither stays tied to panel position (docs/02); windows are laid out in the turned, "logical"
//! space, and input is turned back from panel pixels into it.

use smithay::utils::Transform;

/// How far the picture is turned clockwise from the panel's own upright.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Rotation {
    /// Upright.
    #[default]
    R0,
    /// A quarter turn clockwise.
    R90,
    /// Upside down.
    R180,
    /// A quarter turn counterclockwise.
    R270,
}

impl Rotation {
    /// From degrees clockwise: 0, 90, 180 or 270.
    pub fn from_degrees(d: u32) -> Option<Rotation> {
        Some(match d {
            0 => Rotation::R0,
            90 => Rotation::R90,
            180 => Rotation::R180,
            270 => Rotation::R270,
            _ => return None,
        })
    }

    /// Degrees clockwise.
    pub fn degrees(self) -> u32 {
        match self {
            Rotation::R0 => 0,
            Rotation::R90 => 90,
            Rotation::R180 => 180,
            Rotation::R270 => 270,
        }
    }

    /// A further quarter turn clockwise.
    pub fn next(self) -> Rotation {
        Rotation::from_degrees((self.degrees() + 90) % 360).unwrap_or_default()
    }

    /// The output transform that draws this turn. Wayland counts output transforms
    /// counterclockwise, so a clockwise quarter turn of the picture is `_270`.
    pub fn transform(self) -> Transform {
        match self {
            Rotation::R0 => Transform::Normal,
            Rotation::R90 => Transform::_270,
            Rotation::R180 => Transform::_180,
            Rotation::R270 => Transform::_90,
        }
    }

    /// True if width and height trade places.
    pub fn sideways(self) -> bool {
        matches!(self, Rotation::R90 | Rotation::R270)
    }

    /// Size of the turned picture for a panel `w` by `h`.
    pub fn logical_size(self, (w, h): (f64, f64)) -> (f64, f64) {
        if self.sideways() { (h, w) } else { (w, h) }
    }

    /// Where a point of the turned picture lands on a panel `w` by `h`.
    pub fn to_panel(self, (x, y): (f64, f64), (w, h): (f64, f64)) -> (f64, f64) {
        match self {
            Rotation::R0 => (x, y),
            Rotation::R90 => (w - y, x),
            Rotation::R180 => (w - x, h - y),
            Rotation::R270 => (y, h - x),
        }
    }

    /// The point of the turned picture shown at panel point `(px, py)`.
    pub fn to_logical(self, (px, py): (f64, f64), (w, h): (f64, f64)) -> (f64, f64) {
        match self {
            Rotation::R0 => (px, py),
            Rotation::R90 => (py, w - px),
            Rotation::R180 => (w - px, h - py),
            Rotation::R270 => (h - py, px),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corners_go_where_a_turned_picture_puts_them() {
        let panel = (300.0, 400.0);
        // Turned a quarter clockwise, the picture's top-left corner is at the panel's top right.
        assert_eq!(Rotation::R90.to_panel((0.0, 0.0), panel), (300.0, 0.0));
        assert_eq!(Rotation::R180.to_panel((0.0, 0.0), panel), (300.0, 400.0));
        assert_eq!(Rotation::R270.to_panel((0.0, 0.0), panel), (0.0, 400.0));
        assert_eq!(Rotation::R90.logical_size(panel), (400.0, 300.0));
    }

    #[test]
    fn to_logical_undoes_to_panel() {
        let panel = (300.0, 400.0);
        for d in [0, 90, 180, 270] {
            let r = Rotation::from_degrees(d).unwrap_or_default();
            for p in [(0.0, 0.0), (10.0, 20.0), (299.0, 1.0), (7.0, 399.0)] {
                let l = r.to_logical(p, panel);
                assert_eq!(r.to_panel(l, panel), p, "{d}");
            }
        }
        assert_eq!(Rotation::R270.next(), Rotation::R0);
    }
}
