// SPDX-License-Identifier: MIT OR Apache-2.0
//! Settings > USB > Drawing Tablet (docs/25, D113): while it is on, the pen goes to the computer
//! as a USB pen tablet instead of to apps. Touch and the page buttons stay with the device.

use std::fs::File;
use std::io::Write as _;
use std::path::Path;

/// Where the pen goes while the drawing tablet is on.
#[derive(Debug)]
pub struct PenOut {
    file: File,
    /// The computer's screen: its width for each unit of height.
    ratio: f64,
    near: bool,
    tip: bool,
    barrel: bool,
    pressure: f64,
    /// Where the pen is on the page, 0 to 1 each way, as the person sees it.
    at: (f64, f64),
    /// What each of the device's buttons sends, as a pen tablet's express keys.
    keys: Vec<(koreink_usb::TabletButton, koreink_usb::TabletKey)>,
    /// The buttons held now, for the keys they hold.
    held: Vec<koreink_usb::TabletButton>,
}

impl PenOut {
    /// Open the tablet's HID device: only `/dev/hidgN`, the character device the USB helper
    /// gave the person, and never waiting, so a computer that stops reading cannot hold the
    /// compositor up.
    pub fn open(path: &Path, ratio: f64) -> Option<PenOut> {
        use rustix::fs::{FileType, Mode, OFlags};
        let name = path.file_name()?.to_str()?;
        let digits = name.strip_prefix("hidg")?;
        if path.parent() != Some(Path::new("/dev"))
            || digits.is_empty()
            || !digits.bytes().all(|b| b.is_ascii_digit())
            || !(ratio.is_finite() && (0.1..=10.0).contains(&ratio))
        {
            return None;
        }
        let fd = rustix::fs::open(
            path,
            OFlags::WRONLY | OFlags::NONBLOCK | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::empty(),
        )
        .ok()?;
        let stat = rustix::fs::fstat(&fd).ok()?;
        if FileType::from_raw_mode(stat.st_mode) != FileType::CharacterDevice {
            return None;
        }
        Some(PenOut {
            file: File::from(fd),
            ratio,
            near: false,
            tip: false,
            barrel: false,
            pressure: 0.0,
            at: (0.0, 0.0),
            keys: Vec::new(),
            held: Vec::new(),
        })
    }

    /// What the device's buttons send; a button left out sends nothing.
    pub fn set_keys(&mut self, keys: Vec<(koreink_usb::TabletButton, koreink_usb::TabletKey)>) {
        self.release_keys();
        self.keys = keys;
    }

    /// The key `button` sends, if any.
    pub fn key_for(&self, button: koreink_usb::TabletButton) -> Option<koreink_usb::TabletKey> {
        self.keys
            .iter()
            .find(|(b, _)| *b == button)
            .map(|(_, k)| *k)
            .filter(|k| *k != koreink_usb::TabletKey::Nothing)
    }

    /// A button pressed or released. True when it went to the computer as a key, so the device
    /// does nothing more with it.
    pub fn button(&mut self, button: koreink_usb::TabletButton, pressed: bool) -> bool {
        let Some(key) = self.key_for(button) else {
            return false;
        };
        if pressed {
            if !self.held.contains(&button) {
                self.held.push(button);
            }
        } else {
            self.held.retain(|b| *b != button);
        }
        let report = koreink_usb::key_report(0, 0);
        let report = match (pressed, key.usage()) {
            (true, Some((m, k))) => koreink_usb::key_report(m, k),
            _ => report,
        };
        let _ = self.file.write(&report);
        true
    }

    fn release_keys(&mut self) {
        if !self.held.is_empty() {
            self.held.clear();
            let _ = self.file.write(&koreink_usb::key_report(0, 0));
        }
    }

    /// The pen came near or left.
    pub fn near(&mut self, near: bool, at: (f64, f64), page_ratio: f64) {
        self.near = near;
        if !near {
            self.tip = false;
        }
        self.at = at;
        self.send(page_ratio);
    }

    /// The pen moved, with its pressure if that changed (0 to 1, after the pressure curve).
    pub fn moved(&mut self, at: (f64, f64), pressure: Option<f64>, page_ratio: f64) {
        self.at = at;
        if let Some(p) = pressure {
            self.pressure = p;
        }
        self.send(page_ratio);
    }

    /// The tip touched or lifted.
    pub fn tip(&mut self, down: bool, page_ratio: f64) {
        self.tip = down;
        self.send(page_ratio);
    }

    /// The side button.
    pub fn barrel(&mut self, pressed: bool, page_ratio: f64) {
        self.barrel = pressed;
        self.send(page_ratio);
    }

    /// Tell the computer the pen left, before the tablet goes away.
    pub fn leave(&mut self) {
        self.release_keys();
        let report = koreink_usb::pen_report(0.0, 0.0, 0.0, false, false, false);
        let _ = self.file.write(&report);
    }

    fn send(&mut self, page_ratio: f64) {
        let report = match koreink_usb::tablet_point(self.at.0, self.at.1, page_ratio, self.ratio) {
            Some((x, y)) => {
                koreink_usb::pen_report(x, y, self.pressure, self.tip, self.barrel, self.near)
            }
            // Outside the computer's screen shape: out of range there, so nothing draws.
            None => koreink_usb::pen_report(0.0, 0.0, 0.0, false, false, false),
        };
        // A full queue or a computer that went away drops the report; the next one follows.
        let _ = self.file.write(&report);
    }
}

#[cfg(test)]
mod tests {
    use super::PenOut;
    use std::path::Path;

    #[test]
    fn only_hid_gadget_devices() {
        assert!(PenOut::open(Path::new("/tmp/hidg0"), 1.5).is_none());
        assert!(PenOut::open(Path::new("/dev/null"), 1.5).is_none());
        assert!(PenOut::open(Path::new("/dev/hidgx"), 1.5).is_none());
        assert!(PenOut::open(Path::new("/dev/hidg0"), f64::NAN).is_none());
    }
}
