// SPDX-License-Identifier: MIT OR Apache-2.0
//! Combining windows with pixman into the shadow buffer (docs/01, "Frame path", step 3).
//!
//! Pixman draws into an image it owns; the damaged areas are then copied into the shadow buffer,
//! which `Screen` owns. Copying only damage is cheap and needs no `unsafe`.

use smithay::backend::renderer::Bind;
use smithay::backend::renderer::Color32F;
use smithay::backend::renderer::damage::OutputDamageTracker;
use smithay::backend::renderer::element::surface::WaylandSurfaceRenderElement;
use smithay::backend::renderer::pixman::{PixmanError, PixmanRenderer};
use smithay::desktop::{Space, Window};
use smithay::output::Output;
use smithay::reexports::pixman::{FormatCode, Image, Operation};

use inkmap::Rect;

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
    w: usize,
    h: usize,
    age: usize,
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
            age: 0,
        })
    }

    /// Draw everything again next time, as after a full refresh.
    pub fn reset(&mut self) {
        self.age = 0;
    }

    /// Combine `space` for `output` and copy the damaged areas into `shadow`, which is `w` by `h`
    /// with a stride of `w`. Returns the damaged areas.
    pub fn render(
        &mut self,
        output: &Output,
        space: &Space<Window>,
        shadow: &mut [u32],
    ) -> Result<Vec<Rect>, PixmanError> {
        let damage = {
            let mut fb = self.renderer.bind(&mut self.target)?;
            let result = smithay::desktop::space::render_output::<
                _,
                WaylandSurfaceRenderElement<PixmanRenderer>,
                _,
                _,
            >(
                output,
                &mut self.renderer,
                &mut fb,
                1.0,
                self.age,
                [space],
                &[],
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
                    return Ok(Vec::new());
                }
            }
        };
        self.age = 1;
        let (w, h) = (self.w, self.h);
        // Damage comes in the turned output's space; the image is in panel pixels.
        let transform = output.current_transform();
        let turned =
            transform.transform_size(smithay::utils::Size::<i32, _>::from((w as i32, h as i32)));
        let rects: Vec<Rect> = damage
            .iter()
            .map(|r| transform.invert().transform_rect_in(*r, &turned))
            .filter_map(|r| {
                let x0 = usize::try_from(r.loc.x.max(0)).ok()?;
                let y0 = usize::try_from(r.loc.y.max(0)).ok()?;
                let x1 = usize::try_from((r.loc.x + r.size.w).max(0)).ok()?.min(w);
                let y1 = usize::try_from((r.loc.y + r.size.h).max(0)).ok()?.min(h);
                (x0 < x1 && y0 < y1).then(|| Rect::new(x0, y0, x1 - x0, y1 - y0))
            })
            .collect();
        if rects.is_empty() || shadow.len() < w * h {
            return Ok(rects);
        }
        let Ok(mut dst) = Image::from_slice_mut(FormatCode::X8R8G8B8, w, h, shadow, w * 4, false)
        else {
            return Ok(Vec::new());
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
        Ok(rects)
    }
}
