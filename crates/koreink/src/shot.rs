// SPDX-License-Identifier: MIT OR Apache-2.0
//! `koreinkctl shot` (docs/01): the mapped frame, the frame before mapping, or the simulation of
//! the mapped frame, saved as PNG.

use std::io::BufWriter;
use std::path::Path;

use inkmap::{Frame, FrameMut};

use crate::ipc::ShotKind;
use crate::screen::Screen;

/// Why a shot was not saved.
#[derive(Debug)]
pub enum ShotError {
    /// Writing the file failed.
    Io(std::io::Error),
    /// PNG encoding failed.
    Png(String),
}

/// Write `what` of `screen` to `path` as an 8-bit RGB PNG.
pub fn save(screen: &Screen, what: ShotKind, path: &Path) -> Result<(), ShotError> {
    let (w, h) = screen.size();
    let simulated;
    let px: &[u32] = match what {
        ShotKind::Mapped => screen.shown(),
        ShotKind::Source => screen.shadow(),
        ShotKind::Simulated => {
            let mut out = vec![0u32; w * h];
            inkmap::simulate(
                screen.panel(),
                Frame {
                    px: screen.shown(),
                    stride: w,
                    w,
                    h,
                },
                FrameMut {
                    px: &mut out,
                    stride: w,
                    w,
                    h,
                },
            )
            .map_err(|e| ShotError::Png(format!("{e:?}")))?; // text-check: not for people
            simulated = out;
            &simulated
        }
    };
    let rgb: Vec<u8> = px
        .iter()
        .flat_map(|p| {
            // Pixels never committed (only before the first draw) are shown as white.
            let p = if *p == u32::MAX { 0x00ff_ffff } else { *p };
            [(p >> 16) as u8, (p >> 8) as u8, p as u8]
        })
        .collect();
    let file = std::fs::File::create(path).map_err(ShotError::Io)?;
    let mut enc = png::Encoder::new(
        BufWriter::new(file),
        u32::try_from(w).unwrap_or(0),
        u32::try_from(h).unwrap_or(0),
    );
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc
        .write_header()
        .map_err(|e| ShotError::Png(e.to_string()))?;
    writer
        .write_image_data(&rgb)
        .map_err(|e| ShotError::Png(e.to_string()))?;
    writer.finish().map_err(|e| ShotError::Png(e.to_string()))
}
