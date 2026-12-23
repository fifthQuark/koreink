// SPDX-License-Identifier: MIT OR Apache-2.0
//! The nested backend: a window on the developer's desktop, through Smithay's winit backend
//! (D42). Windows are still combined with pixman and mapped by `inkmap`; GL only shows the
//! finished frame, scaled to fit the window. Built with the `nested` feature.

use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::gles::{GlesRenderer, GlesTexture};
use smithay::backend::renderer::{Color32F, Frame, ImportMem, Renderer};
use smithay::backend::winit::{self, WinitEvent, WinitEventLoop, WinitGraphicsBackend};
use smithay::reexports::winit::dpi::LogicalSize;
use smithay::reexports::winit::window::Window as WinitWindow;
use smithay::utils::{Physical, Rectangle, Size, Transform};

use inkmap::Rect;

use crate::policy::RefreshClass;
use crate::present::{Presenter, simulated};
use crate::screen::Screen;
use crate::state::Koreink;

/// Shows the panel in a desktop window.
#[derive(Debug)]
pub struct Nested {
    backend: WinitGraphicsBackend<GlesRenderer>,
    texture: Option<GlesTexture>,
    /// The frame as BGRX bytes, as the texture wants them.
    bytes: Vec<u8>,
    sim: Vec<u32>,
    w: usize,
    h: usize,
}

/// Why the window could not open.
#[derive(Debug)]
pub struct NestedError(pub String);

impl Nested {
    /// Open a window titled `title` for a panel `w` by `h`, scaled to fit about 900 pixels high.
    pub fn new(w: usize, h: usize, title: &str) -> Result<(Nested, WinitEventLoop), NestedError> {
        let scale = (900.0 / h as f64).min(1.0);
        let attributes = WinitWindow::default_attributes()
            .with_title(title)
            .with_inner_size(LogicalSize::new(w as f64 * scale, h as f64 * scale))
            .with_visible(true);
        let (backend, events) = winit::init_from_attributes::<GlesRenderer>(attributes)
            .map_err(|e| NestedError(e.to_string()))?;
        Ok((
            Nested {
                backend,
                texture: None,
                bytes: vec![0xff; w * h * 4],
                sim: Vec::new(),
                w,
                h,
            },
            events,
        ))
    }

    /// Where the panel goes in the window: as large as fits, centered.
    fn layout(&self) -> Rectangle<i32, Physical> {
        let win = self.backend.window_size();
        let scale = (f64::from(win.w) / self.w as f64).min(f64::from(win.h) / self.h as f64);
        let (dw, dh) = (
            (self.w as f64 * scale).round() as i32,
            (self.h as f64 * scale).round() as i32,
        );
        Rectangle::new(((win.w - dw) / 2, (win.h - dh) / 2).into(), (dw, dh).into())
    }

    fn copy(&mut self, px: &[u32], r: Rect) {
        for y in r.y..r.y + r.h {
            let (a, b) = (y * self.w + r.x, y * self.w + r.x + r.w);
            let (Some(src), Some(dst)) = (px.get(a..b), self.bytes.get_mut(a * 4..b * 4)) else {
                continue;
            };
            for (d, p) in dst.as_chunks_mut::<4>().0.iter_mut().zip(src) {
                d.copy_from_slice(&(p | 0xff00_0000).to_le_bytes());
            }
        }
    }

    fn upload(&mut self, r: Rect) {
        let size: Size<i32, smithay::utils::Buffer> = (self.w as i32, self.h as i32).into();
        let renderer = self.backend.renderer();
        match &self.texture {
            Some(t) => {
                let region = Rectangle::new(
                    (r.x as i32, r.y as i32).into(),
                    (r.w as i32, r.h as i32).into(),
                );
                let _ = renderer.update_memory(t, &self.bytes, region);
            }
            None => {
                self.texture = renderer
                    .import_memory(&self.bytes, Fourcc::Xrgb8888, size, false)
                    .ok();
            }
        }
    }

    fn draw(&mut self) {
        let dst = self.layout();
        let win = self.backend.window_size();
        let Some(texture) = self.texture.clone() else {
            return;
        };
        let Ok((renderer, mut fb)) = self.backend.bind() else {
            return;
        };
        let whole = Rectangle::from_size(win);
        if let Ok(mut frame) = renderer.render(&mut fb, win, Transform::Flipped180) {
            let _ = frame.clear(Color32F::new(0.25, 0.25, 0.25, 1.0), &[whole]);
            let src = Rectangle::from_size((self.w as f64, self.h as f64).into());
            let _ = Frame::render_texture_from_to(
                &mut frame,
                &texture,
                src,
                dst,
                &[dst],
                &[dst],
                Transform::Normal,
                1.0,
            );
            let _ = frame.finish();
        }
        drop(fb);
        let _ = self.backend.submit(Some(&[whole]));
    }
}

impl Presenter for Nested {
    fn present(&mut self, screen: &Screen, rects: &[Rect], _: RefreshClass, simulate: bool) {
        let full = screen.full();
        if simulate {
            let mut sim = std::mem::take(&mut self.sim);
            if simulated(screen, &mut sim) {
                self.copy(&sim, full);
            }
            self.sim = sim;
            self.upload(full);
        } else {
            for &r in rects {
                self.copy(screen.shown(), r);
                self.upload(r);
            }
            if self.texture.is_none() {
                self.upload(full);
            }
        }
        self.draw();
    }

    fn redraw(&mut self) {
        self.draw();
    }

    fn input_area(&self) -> Option<(i32, i32)> {
        let s = self.backend.window_size();
        Some((s.w, s.h))
    }

    fn to_panel(&self, x: f64, y: f64) -> Option<(f64, f64)> {
        let d = self.layout();
        let (px, py) = (
            (x - f64::from(d.loc.x)) * self.w as f64 / f64::from(d.size.w.max(1)),
            (y - f64::from(d.loc.y)) * self.h as f64 / f64::from(d.size.h.max(1)),
        );
        (px >= 0.0 && py >= 0.0 && px < self.w as f64 && py < self.h as f64).then_some((px, py))
    }
}

/// Handle an event from the nested window.
pub fn handle_event(state: &mut Koreink, event: WinitEvent) {
    match event {
        WinitEvent::Resized { .. } | WinitEvent::Redraw => state.presenter_redraw(),
        WinitEvent::CloseRequested => state.stop = true,
        WinitEvent::Input(event) => crate::input::handle(state, event),
        WinitEvent::Focus(_) => {}
    }
}
