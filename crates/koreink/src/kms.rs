// SPDX-License-Identifier: MIT OR Apache-2.0
//! The KMS backend: a real screen through DRM, with the seat from libseat and input from
//! libinput (docs/01, docs/03). Built with the `kms` feature. No GL anywhere.
//!
//! One dumb buffer stays on screen. A commit writes only the changed rectangles into it and
//! hands them to the driver as `DIRTYFB` clip rectangles, which e-ink DRM drivers turn into a
//! partial refresh. There is no second buffer to flip to: an e-ink panel reads the buffer when
//! told to, not sixty times a second.

use std::fmt;
use std::path::PathBuf;

use smithay::backend::drm::{
    DrmDevice, DrmDeviceFd, DrmDeviceNotifier, DrmSurface, PlaneConfig, PlaneState,
};
use smithay::backend::libinput::{LibinputInputBackend, LibinputSessionInterface};
use smithay::backend::session::Session;
use smithay::backend::session::libseat::{LibSeatSession, LibSeatSessionNotifier};
use smithay::backend::udev;
use smithay::reexports::drm::buffer::{Buffer as _, DrmFourcc};
use smithay::reexports::drm::control::dumbbuffer::DumbBuffer;
use smithay::reexports::drm::control::{
    ClipRect, Device as _, ModeTypeFlags, connector, crtc, framebuffer,
};
use smithay::reexports::input::Libinput;
use smithay::reexports::rustix::fs::OFlags;
use smithay::utils::{DeviceFd, Rectangle, Transform};

use inkmap::Rect;

use crate::policy::Refresh;
use crate::present::{Presenter, simulated};
use crate::screen::Screen;

/// Why the screen could not be opened. Developer detail, shown inside a translated message.
#[derive(Debug)]
pub struct KmsError(pub String);

impl KmsError {
    fn new(what: &str, e: impl fmt::Display) -> KmsError {
        KmsError(format!("{what}: {e}")) // text-check: not for people
    }
}

/// Event sources the event loop must watch for this backend.
pub struct KmsSources {
    /// The seat was paused (another VT) or given back.
    pub session: LibSeatSessionNotifier,
    /// DRM events. Nothing is asked for, but errors arrive here.
    pub drm: DrmDeviceNotifier,
    /// Keyboard, pointer and touch.
    pub input: LibinputInputBackend,
}

impl fmt::Debug for KmsSources {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("KmsSources").finish_non_exhaustive()
    }
}

/// The screen, owned through the seat.
pub struct Kms {
    session: LibSeatSession,
    libinput: Libinput,
    device: DrmDevice,
    surface: DrmSurface,
    fd: DrmDeviceFd,
    buffer: DumbBuffer,
    fb: framebuffer::Handle,
    output: String,
    w: usize,
    h: usize,
    active: bool,
    sim: Vec<u32>,
}

impl fmt::Debug for Kms {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Kms")
            .field("output", &self.output)
            .field("w", &self.w)
            .field("h", &self.h)
            .field("active", &self.active)
            .finish_non_exhaustive()
    }
}

/// The first connected connector, its preferred mode and a CRTC that can drive it.
fn pick_output(
    fd: &DrmDeviceFd,
) -> Result<
    (
        connector::Handle,
        String,
        crtc::Handle,
        smithay::reexports::drm::control::Mode,
    ),
    KmsError,
> {
    let res = fd
        .resource_handles()
        .map_err(|e| KmsError::new("resources", e))?;
    for &conn in res.connectors() {
        let Ok(info) = fd.get_connector(conn, true) else {
            continue;
        };
        if info.state() != connector::State::Connected {
            continue;
        }
        let Some(mode) = info
            .modes()
            .iter()
            .find(|m| m.mode_type().contains(ModeTypeFlags::PREFERRED))
            .or_else(|| info.modes().first())
            .copied()
        else {
            continue;
        };
        let crtc = info
            .encoders()
            .iter()
            .filter_map(|&e| fd.get_encoder(e).ok())
            .flat_map(|e| res.filter_crtcs(e.possible_crtcs()))
            .next();
        if let Some(crtc) = crtc {
            let name = format!("{}-{}", info.interface().as_str(), info.interface_id());
            return Ok((conn, name, crtc, mode));
        }
    }
    Err(KmsError("no connected output".into())) // text-check: not for people
}

impl Kms {
    /// Take the seat, open the screen's card and light the first connected output. With
    /// `driver` (the profile's `[match] driver`), only a card known by that name is opened.
    pub fn open(driver: Option<&str>) -> Result<(Kms, KmsSources), KmsError> {
        let (mut session, notifier) =
            LibSeatSession::new().map_err(|e| KmsError::new("seat", e))?;
        let seat = session.seat();
        let cards: Vec<(PathBuf, Vec<String>)> = udev::all_gpus(&seat)
            .unwrap_or_default()
            .into_iter()
            .map(|p| {
                let names = crate::tables::card_names(&p);
                (p, names)
            })
            .collect();
        let primary = udev::primary_gpu(&seat).ok().flatten();
        let path: PathBuf = crate::tables::pick_card(&cards, primary.as_deref(), driver)
            .map_err(|d| KmsError(format!("no card with driver {d}")))? // text-check: not for people
            .ok_or_else(|| KmsError("no GPU on this seat".into()))?; // text-check: not for people
        let owned = session
            .open(
                &path,
                OFlags::RDWR | OFlags::CLOEXEC | OFlags::NOCTTY | OFlags::NONBLOCK,
            )
            .map_err(|e| KmsError::new(&path.display().to_string(), e))?;
        let fd = DrmDeviceFd::new(DeviceFd::from(owned));
        let (mut device, drm_notifier) =
            DrmDevice::new(fd.clone(), true).map_err(|e| KmsError::new("drm", e))?;
        let (conn, output, crtc, mode) = pick_output(&fd)?;
        let (mw, mh) = mode.size();
        let (w, h) = (usize::from(mw), usize::from(mh));
        let surface = device
            .create_surface(crtc, mode, &[conn])
            .map_err(|e| KmsError::new("surface", e))?;
        let mut buffer = fd
            .create_dumb_buffer((u32::from(mw), u32::from(mh)), DrmFourcc::Xrgb8888, 32)
            .map_err(|e| KmsError::new("buffer", e))?;
        {
            let mut map = fd
                .map_dumb_buffer(&mut buffer)
                .map_err(|e| KmsError::new("map", e))?;
            map.fill(0xff);
        }
        let fb = fd
            .add_framebuffer(&buffer, 24, 32)
            .map_err(|e| KmsError::new("framebuffer", e))?;
        let mut libinput = Libinput::new_with_udev(LibinputSessionInterface::from(session.clone()));
        libinput
            .udev_assign_seat(&seat)
            .map_err(|()| KmsError("libinput seat".into()))?; // text-check: not for people
        let input = LibinputInputBackend::new(libinput.clone());
        let mut kms = Kms {
            session,
            libinput,
            device,
            surface,
            fd,
            buffer,
            fb,
            output,
            w,
            h,
            active: true,
            sim: Vec::new(),
        };
        kms.light()?;
        Ok((
            kms,
            KmsSources {
                session: notifier,
                drm: drm_notifier,
                input,
            },
        ))
    }

    /// Set the mode and put the buffer on screen.
    fn light(&mut self) -> Result<(), KmsError> {
        let size = (self.w as i32, self.h as i32);
        let plane = PlaneState {
            handle: self.surface.plane(),
            config: Some(PlaneConfig {
                src: Rectangle::from_size(size.into()).to_f64(),
                dst: Rectangle::from_size(size.into()),
                transform: Transform::Normal,
                alpha: 1.0,
                damage_clips: None,
                fb: self.fb,
                fence: None,
            }),
        };
        self.surface
            .commit([plane], false)
            .map_err(|e| KmsError::new("modeset", e))
    }

    /// Output size in pixels.
    pub fn size(&self) -> (usize, usize) {
        (self.w, self.h)
    }

    /// Connector name, such as `DSI-1` or `Virtual-1`, for `[match] output`.
    pub fn output_name(&self) -> &str {
        &self.output
    }

    /// Write `rects` of `px` into the buffer and tell the driver about them.
    fn write(&mut self, px: &[u32], rects: &[Rect]) {
        let stride = self.buffer.pitch() as usize;
        let w = self.w;
        let Ok(mut map) = self.fd.map_dumb_buffer(&mut self.buffer) else {
            return;
        };
        let mut clips = Vec::with_capacity(rects.len());
        for r in rects {
            for y in r.y..r.y + r.h {
                let (Some(src), Some(dst)) = (
                    px.get(y * w + r.x..y * w + r.x + r.w),
                    map.get_mut(y * stride + r.x * 4..y * stride + (r.x + r.w) * 4),
                ) else {
                    continue;
                };
                for (d, p) in dst.as_chunks_mut::<4>().0.iter_mut().zip(src) {
                    *d = (p | 0xff00_0000).to_le_bytes();
                }
            }
            let c = |v: usize| u16::try_from(v).unwrap_or(u16::MAX);
            clips.push(ClipRect::new(c(r.x), c(r.y), c(r.x + r.w), c(r.y + r.h)));
        }
        drop(map);
        // Drivers that scan out continuously answer ENOSYS; they need no telling.
        let _ = self.fd.dirty_framebuffer(self.fb, &clips);
    }

    /// Switch to virtual terminal `vt` (Ctrl+Alt+F1 to F12).
    pub fn change_vt(&mut self, vt: i32) {
        let _ = self.session.change_vt(vt);
    }
}

impl Presenter for Kms {
    fn present(&mut self, screen: &Screen, rects: &[Rect], _: Refresh, simulate: bool) {
        if !self.active || screen.size() != (self.w, self.h) {
            return;
        }
        if simulate {
            let mut sim = std::mem::take(&mut self.sim);
            if simulated(screen, &mut sim) {
                self.write(&sim, &[screen.full()]);
            }
            self.sim = sim;
        } else {
            self.write(screen.shown(), rects);
        }
    }

    fn pause(&mut self) {
        self.active = false;
        self.libinput.suspend();
        self.device.pause();
    }

    fn resume(&mut self) -> bool {
        if self.device.activate(false).is_err() {
            return false;
        }
        let _ = self.libinput.resume();
        let _ = self.surface.reset_state();
        self.active = self.light().is_ok();
        self.active
    }

    fn change_vt(&mut self, vt: i32) {
        Kms::change_vt(self, vt);
    }
}

/// Apply the person's mouse and touchpad settings to a libinput device (D96). Settings a device
/// does not have are skipped.
pub fn configure_pointer(
    device: &mut smithay::reexports::input::Device,
    s: crate::mouse::Settings,
) {
    if device.config_accel_is_available() {
        let _ = device.config_accel_set_speed(s.speed.libinput());
    }
    if device.config_left_handed_is_available() {
        let _ = device.config_left_handed_set(s.left_handed);
    }
    if device.config_scroll_has_natural_scroll() {
        let _ = device.config_scroll_set_natural_scroll_enabled(s.natural);
    }
    if device.config_tap_finger_count() > 0 {
        let _ = device.config_tap_set_enabled(s.tap);
    }
}
