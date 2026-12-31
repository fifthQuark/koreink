// SPDX-License-Identifier: MIT OR Apache-2.0
//! Combining windows with pixman into the shadow buffer (docs/01, "Frame path", step 3).
//!
//! Pixman draws into an image it owns; the damaged areas are then copied into the shadow buffer,
//! which `Screen` owns. Copying only damage is cheap and needs no `unsafe`.

use smithay::backend::allocator::dmabuf::Dmabuf;
use smithay::backend::allocator::format::FormatSet;
use smithay::backend::renderer::Bind;
use smithay::backend::renderer::Color32F;
use smithay::backend::renderer::ImportDma;
use smithay::backend::renderer::damage::OutputDamageTracker;
use smithay::backend::renderer::element::Kind;
use smithay::backend::renderer::element::memory::{
    MemoryRenderBuffer, MemoryRenderBufferRenderElement,
};
use smithay::backend::renderer::element::surface::{
    WaylandSurfaceRenderElement, render_elements_from_surface_tree,
};
use smithay::backend::renderer::pixman::{PixmanError, PixmanRenderer};
use smithay::desktop::Space;

use crate::app_window::AppWindow;
use smithay::output::Output;
use smithay::reexports::pixman::{FormatCode, Image, Operation};
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{Physical, Point};

use inkmap::Rect;

use crate::screen::add_rect;

smithay::backend::renderer::element::render_elements! {
    /// The cursor, drawn above everything else (D96).
    CursorElement<=PixmanRenderer>;
    Surface=WaylandSurfaceRenderElement<PixmanRenderer>,
    Picture=MemoryRenderBufferRenderElement<PixmanRenderer>,
}

/// The cursor to draw, where its top left corner goes in the turned output's physical pixels.
#[derive(Debug)]
pub enum Cursor<'a> {
    /// A picture from the cursor theme.
    Picture(&'a MemoryRenderBuffer, Point<f64, Physical>),
    /// A surface an app gave for its cursor, drawn at the output's scale.
    Surface(&'a WlSurface, Point<i32, Physical>),
}

/// The device number of the first GPU that apps can draw with, if there is one.
pub fn gpu_device() -> Option<u64> {
    use std::os::unix::fs::MetadataExt;
    (128..192).find_map(|n| {
        let node = format!("/dev/dri/renderD{n}"); // text-check: not for people
        std::fs::metadata(node).ok().map(|m| m.rdev())
    })
}

/// Why drawing could not start.
#[derive(Debug)]
pub enum DrawError {
    /// Pixman could not create its renderer or image.
    Pixman(String),
}

/// Pixman renderer, its target image and the damage tracker for one output.
#[derive(Debug)]
pub struct Draw {
    renderer: PixmanRenderer,
    target: Image<'static, 'static>,
    tracker: OutputDamageTracker,
    /// The newly drawn areas, before they are compared with the shadow buffer.
    fresh: Vec<u32>,
    w: usize,
    h: usize,
    age: usize,
}

/// The side of the squares compared by [`take_changes`], in pixels.
const TILE: usize = 32;

/// Copy `area` of `fresh` into `shadow` where they differ, both `w` wide, and add the squares that
/// changed to `changed`.
fn take_changes(fresh: &[u32], shadow: &mut [u32], w: usize, area: Rect, changed: &mut Vec<Rect>) {
    let bottom = area.y + area.h;
    let mut tiles = vec![false; area.w.div_ceil(TILE)];
    for y in (area.y..bottom).step_by(TILE) {
        let rows = y..bottom.min(y + TILE);
        tiles.fill(false);
        for row in rows.clone() {
            let at = row * w + area.x..row * w + area.x + area.w;
            let (Some(new), Some(old)) = (fresh.get(at.clone()), shadow.get_mut(at)) else {
                continue;
            };
            // Most rows are the same, and comparing whole rows is fastest.
            if new == old {
                continue;
            }
            let parts = new.chunks(TILE).zip(old.chunks_mut(TILE));
            for ((new, old), tile) in parts.zip(&mut tiles) {
                if new != old {
                    old.copy_from_slice(new);
                    *tile = true;
                }
            }
        }
        // Neighbors that changed go in as one rectangle.
        let mut run: Option<Rect> = None;
        for (i, &differs) in tiles.iter().enumerate() {
            let x = i * TILE;
            if differs {
                let r = run.get_or_insert(Rect::new(area.x + x, y, 0, rows.len()));
                r.w += TILE.min(area.w - x);
            } else if let Some(r) = run.take() {
                add_rect(changed, r);
            }
        }
        if let Some(r) = run {
            add_rect(changed, r);
        }
    }
}

impl Draw {
    /// A renderer for `output`, which is `w` by `h` panel pixels.
    pub fn new(output: &Output, w: usize, h: usize) -> Result<Draw, DrawError> {
        let renderer = PixmanRenderer::new().map_err(|e| DrawError::Pixman(e.to_string()))?;
        let target = Image::new(FormatCode::X8R8G8B8, w, h, true)
            .map_err(|e| DrawError::Pixman(format!("{e:?}")))?; // text-check: not for people
        Ok(Draw {
            renderer,
            target,
            tracker: OutputDamageTracker::from_output(output),
            w,
            h,
            fresh: vec![0; w.saturating_mul(h)],
            age: 0,
        })
    }

    /// The pixel formats a window drawn by the GPU may have: plain rows, which pixman can read.
    pub fn gpu_formats(&self) -> FormatSet {
        self.renderer.dmabuf_formats()
    }

    /// Whether this GPU buffer can be drawn. Keeps it mapped until the app frees it.
    pub fn accept_gpu_buffer(&mut self, buffer: &Dmabuf) -> bool {
        ImportDma::import_dmabuf(&mut self.renderer, buffer, None).is_ok()
    }

    /// Draw everything again next time, as after a full refresh.
    pub fn reset(&mut self) {
        self.age = 0;
    }

    /// Combine `space` for `output`, with `cursor` on top, and copy the damaged areas into
    /// `shadow`, which is `w` by `h` with a stride of `w`. Returns the areas whose pixels really
    /// changed, and where the cursor is in panel pixels. Apps often report more damage than they
    /// changed, some the whole page at each pen stroke, and mapping costs far more than comparing
    /// (D106).
    pub fn render(
        &mut self,
        output: &Output,
        space: &Space<AppWindow>,
        cursor: Option<Cursor<'_>>,
        shadow: &mut [u32],
    ) -> Result<(Vec<Rect>, Option<Rect>), PixmanError> {
        let scale = output.current_scale().fractional_scale();
        let elements: Vec<CursorElement> = match cursor {
            None => Vec::new(),
            Some(Cursor::Picture(buffer, at)) => MemoryRenderBufferRenderElement::from_buffer(
                &mut self.renderer,
                at,
                buffer,
                None,
                None,
                None,
                Kind::Cursor,
            )
            .map(|e| vec![CursorElement::Picture(e)])
            .unwrap_or_default(),
            Some(Cursor::Surface(surface, at)) => render_elements_from_surface_tree(
                &mut self.renderer,
                surface,
                at,
                scale,
                1.0,
                Kind::Cursor,
            ),
        };
        let transform = output.current_transform();
        let (w, h) = (self.w, self.h);
        let turned =
            transform.transform_size(smithay::utils::Size::<i32, _>::from((w as i32, h as i32)));
        let to_panel = |r: smithay::utils::Rectangle<i32, Physical>| -> Option<Rect> {
            let r = transform.invert().transform_rect_in(r, &turned);
            let x0 = usize::try_from(r.loc.x.max(0)).ok()?;
            let y0 = usize::try_from(r.loc.y.max(0)).ok()?;
            let x1 = usize::try_from((r.loc.x + r.size.w).max(0)).ok()?.min(w);
            let y1 = usize::try_from((r.loc.y + r.size.h).max(0)).ok()?.min(h);
            (x0 < x1 && y0 < y1).then(|| Rect::new(x0, y0, x1 - x0, y1 - y0))
        };
        let cursor_rect = {
            use smithay::backend::renderer::element::Element;
            elements
                .iter()
                .map(|e| e.geometry(scale.into()))
                .reduce(|a, b| a.merge(b))
                .and_then(to_panel)
        };
        let damage = {
            let mut fb = self.renderer.bind(&mut self.target)?;
            let result = smithay::desktop::space::render_output::<_, CursorElement, _, _>(
                output,
                &mut self.renderer,
                &mut fb,
                1.0,
                self.age,
                [space],
                &elements,
                &mut self.tracker,
                Color32F::new(1.0, 1.0, 1.0, 1.0),
            );
            match result {
                Ok(r) => {
                    let _ = r.sync.wait();
                    r.damage.cloned().unwrap_or_default()
                }
                Err(_) => {
                    self.age = 0;
                    return Ok((Vec::new(), cursor_rect));
                }
            }
        };
        self.age = 1;
        // Damage comes in the turned output's space; the image is in panel pixels.
        let rects: Vec<Rect> = damage.iter().filter_map(|r| to_panel(*r)).collect();
        if rects.is_empty() || shadow.len() < w * h {
            return Ok((rects, cursor_rect));
        }
        let Ok(mut dst) =
            Image::from_slice_mut(FormatCode::X8R8G8B8, w, h, &mut self.fresh, w * 4, false)
        else {
            return Ok((Vec::new(), cursor_rect));
        };
        for r in &rects {
            let (x, y) = (r.x as i32, r.y as i32);
            dst.composite32(
                Operation::Src,
                &self.target,
                None,
                (x, y),
                (0, 0),
                (x, y),
                (r.w as i32, r.h as i32),
            );
        }
        drop(dst);
        let mut changed = Vec::new();
        for r in &rects {
            take_changes(&self.fresh, shadow, w, *r, &mut changed);
        }
        Ok((changed, cursor_rect))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_changed_is_taken() {
        let (w, h) = (200, 100);
        let mut shadow = vec![1u32; w * h];
        let mut fresh = shadow.clone();
        let mut changed = Vec::new();
        let full = Rect::new(0, 0, w, h);
        take_changes(&fresh, &mut shadow, w, full, &mut changed);
        assert!(changed.is_empty());
        // One pixel near each corner, the last in a square cut off by the edge.
        fresh[w + 1] = 2;
        fresh[99 * w + 199] = 3;
        take_changes(&fresh, &mut shadow, w, full, &mut changed);
        assert_eq!(
            changed,
            vec![Rect::new(0, 0, 32, 32), Rect::new(192, 96, 8, 4)]
        );
        assert_eq!(shadow, fresh);
    }

    #[test]
    fn changes_outside_the_area_are_left() {
        let (w, h) = (64, 64);
        let mut shadow = vec![0u32; w * h];
        let fresh = vec![5u32; w * h];
        let mut changed = Vec::new();
        let area = Rect::new(10, 20, 40, 3);
        take_changes(&fresh, &mut shadow, w, area, &mut changed);
        assert_eq!(changed, vec![area]);
        assert_eq!(shadow.iter().filter(|&&p| p == 5).count(), 120);
    }
}
