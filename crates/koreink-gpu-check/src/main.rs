// SPDX-License-Identifier: MIT OR Apache-2.0
//! Measures whether apps gain from drawing with the GPU (D109). Kore Ink runs it once at each
//! start, as a program of its own: a GPU driver that crashes or hangs takes only this with it, and
//! the compositor stays free of OpenGL (D42).
//!
//! ```sh
//! koreink-gpu-check [WxH]
//! ```
//!
//! It draws one page of an app, letters and a scaled picture, with the GPU and with the CPU. The
//! GPU draws into a buffer in plain rows, which the CPU then reads, as Kore Ink reads an app's
//! window: on some devices that reading is the slow part. It prints one line of JSON: the GPU's
//! `name`, `gpu_us` and `cpu_us` (microseconds for a page), and `same`, whether both pages look
//! the same. Without a usable GPU it prints nothing and fails.

use std::error::Error;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use smithay::backend::allocator::dmabuf::{AsDmabuf, Dmabuf};
use smithay::backend::allocator::gbm::{GbmAllocator, GbmBufferFlags, GbmDevice};
use smithay::backend::allocator::{Allocator, Fourcc, Modifier};
use smithay::backend::renderer::gles::GlesRenderer;
use smithay::backend::renderer::pixman::PixmanRenderer;
use smithay::backend::renderer::{
    Bind, Color32F, Frame, ImportDma, ImportMem, Offscreen, Renderer, RendererSuper,
};
use smithay::reexports::pixman::{FormatCode, Image, Operation};
use smithay::utils::{Physical, Rectangle, Size, Transform};

type Res<T> = Result<T, Box<dyn Error>>;
type Area = Rectangle<i32, Physical>;

/// Pages drawn before measuring: the first ones compile shaders and wake the GPU.
const WARM_UP: usize = 4;
/// Pages measured. The shortest time counts: the device is busy while it starts, and that can only
/// make a page take longer.
const PAGES: usize = 15;
/// Measuring stops after this long, on a device where one page takes very long.
const LONGEST: Duration = Duration::from_millis(800);
/// A letter's size in pixels.
const LETTER: i32 = 32;
/// From one letter to the next, and from one line to the next.
const STEP: (i32, i32) = (24, 48);
/// The picture's own size; it is drawn at another one.
const PICTURE: i32 = 512;

fn main() -> ExitCode {
    let size = std::env::args()
        .nth(1)
        .and_then(|a| parse_size(&a))
        .unwrap_or((1264, 1680));
    match check(size.into()) {
        Ok(line) => {
            println!("{line}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("koreink-gpu-check: {e}"); // text-check: not for people
            ExitCode::FAILURE
        }
    }
}

fn parse_size(v: &str) -> Option<(i32, i32)> {
    let (w, h) = v.split_once('x')?;
    let (w, h) = (w.parse().ok()?, h.parse().ok()?);
    ((64..=8192).contains(&w) && (64..=8192).contains(&h)).then_some((w, h))
}

fn check(size: Size<i32, Physical>) -> Res<String> {
    let (mut gpu, name, mut buffer) = open_gpu(size)?;
    let mut cpu = PixmanRenderer::new()?;

    // Each side ends with the page in the CPU's own memory.
    let scene = Scene::new(&mut gpu, size.w)?;
    let (gpu_time, gpu_page) = {
        let mut reader = PixmanRenderer::new()?;
        let page = reader.import_dmabuf(&buffer, None)?;
        let mut out = new_image(&mut reader, size)?;
        let time = best_time(|| {
            {
                let mut target = gpu.bind(&mut buffer)?;
                scene.draw(&mut gpu, &mut target, size)?;
            }
            copy(&mut reader, &page, &mut out, size)
        })?;
        (time, bytes(&out, size)?)
    };
    let scene = Scene::new(&mut cpu, size.w)?;
    let (cpu_time, cpu_page) = {
        let mut drawn = new_image(&mut cpu, size)?;
        let mut out = Vec::new();
        let time = best_time(|| {
            {
                let mut target = cpu.bind(&mut drawn)?;
                scene.draw(&mut cpu, &mut target, size)?;
            }
            out = bytes(&drawn, size)?;
            Ok(())
        })?;
        (time, out)
    };
    Ok(serde_json::json!({
        "name": name,
        "gpu_us": micros(gpu_time),
        "cpu_us": micros(cpu_time),
        "same": look_the_same(&gpu_page, &cpu_page),
    })
    .to_string())
}

fn micros(d: Duration) -> u64 {
    u64::try_from(d.as_micros()).unwrap_or(u64::MAX)
}

/// The first GPU that apps can draw with, its name, and a page it can draw into and the CPU can
/// read.
#[allow(unsafe_code)]
fn open_gpu(size: Size<i32, Physical>) -> Res<(GlesRenderer, String, Dmabuf)> {
    use smithay::backend::egl::{EGLContext, EGLDisplay};
    use smithay::backend::renderer::gles::ffi;

    let node = (128..192)
        .map(|n| format!("/dev/dri/renderD{n}")) // text-check: not for people
        .find(|p| std::path::Path::new(p).exists())
        .ok_or("no GPU")?; // text-check: not for people
    let file = std::fs::File::options().read(true).write(true).open(node)?;
    let device = GbmDevice::new(std::sync::Arc::new(file))?;
    // SAFETY: the display is made once, from a device that it keeps alive itself, and nothing
    // else in this program uses EGL.
    let display = unsafe { EGLDisplay::new(device.clone())? };
    let context = EGLContext::new(&display)?;
    // SAFETY: the context was just made, is current nowhere, and this program has one thread.
    let mut gpu = unsafe { GlesRenderer::new(context)? };
    let name = gpu.with_context(|gl| {
        // SAFETY: the renderer has made its context current. OpenGL returns null or a text that
        // ends with a zero and lives as long as the context; it is copied here.
        unsafe {
            let text = gl.GetString(ffi::RENDERER);
            if text.is_null() {
                String::new()
            } else {
                std::ffi::CStr::from_ptr(text.cast())
                    .to_string_lossy()
                    .into_owned()
            }
        }
    })?;
    let mut allocator = GbmAllocator::new(device, GbmBufferFlags::RENDERING);
    let (w, h) = (u32::try_from(size.w)?, u32::try_from(size.h)?);
    let buffer = allocator
        .create_buffer(w, h, Fourcc::Xrgb8888, &[Modifier::Linear])?
        .export()?;
    Ok((gpu, name, buffer))
}

/// One page of an app: paper, a scaled picture, lines of letters.
///
/// A line is one picture. Apps hand the GPU many letters at once, but this renderer takes them one
/// by one, and its work for a thousand letters took 40 ms on a device whose GPU needs 3 (D109).
struct Scene<T> {
    line: T,
    picture: T,
}

impl<T> Scene<T> {
    fn new<R>(renderer: &mut R, width: i32) -> Res<Scene<T>>
    where
        R: ImportMem + RendererSuper<TextureId = T>,
        R::Error: 'static,
    {
        let mut import = |(w, h): (i32, i32), pixel: &dyn Fn(i32, i32) -> [u8; 4]| {
            let data: Vec<u8> = (0..h)
                .flat_map(|y| (0..w).map(move |x| (x, y)))
                .flat_map(|(x, y)| pixel(x, y))
                .collect();
            renderer.import_memory(&data, Fourcc::Argb8888, (w, h).into(), false)
        };
        Ok(Scene {
            // Rings with soft edges, black with premultiplied alpha.
            line: import((width, LETTER), &|x, y| {
                let (dx, dy) = (x % STEP.0 * 2 - STEP.0, y * 2 - LETTER);
                let off = ((dx * dx + dy * dy) - 400).abs();
                [0, 0, 0, u8::try_from((255 - off).max(0)).unwrap_or(0)]
            })?,
            // A soft slope, so that both ways of scaling agree.
            picture: import((PICTURE, PICTURE), &|x, y| {
                let v = |n: i32| u8::try_from(n * 255 / PICTURE).unwrap_or(255);
                [v(x), v(y), v((x + y) / 2), 255]
            })?,
        })
    }

    fn draw<'a, R>(
        &self,
        renderer: &mut R,
        target: &mut R::Framebuffer<'a>,
        size: Size<i32, Physical>,
    ) -> Res<()>
    where
        R: Renderer + RendererSuper<TextureId = T>,
        R::Error: 'static,
    {
        let mut frame = renderer.render(target, size, Transform::Normal)?;
        let page = Area::from_size(size);
        frame.clear(Color32F::from([1.0, 1.0, 1.0, 1.0]), &[page])?;
        let mut put = |texture: &T, (w, h): (i32, i32), to: Area| {
            let whole = Rectangle::from_size((f64::from(w), f64::from(h)).into());
            let damage = [Area::from_size(to.size)];
            frame.render_texture_from_to(texture, whole, to, &damage, &[], Transform::Normal, 1.0)
        };
        let picture = Area::new((0, 0).into(), (size.w, size.h / 3).into());
        put(&self.picture, (PICTURE, PICTURE), picture)?;
        for y in (size.h / 3..size.h - LETTER).step_by(STEP.1 as usize) {
            let line = (size.w, LETTER);
            put(&self.line, line, Area::new((0, y).into(), line.into()))?;
        }
        frame.finish()?.wait()?;
        Ok(())
    }
}

fn new_image(cpu: &mut PixmanRenderer, size: Size<i32, Physical>) -> Res<Image<'static, 'static>> {
    let size = (size.w, size.h).into();
    Ok(cpu.create_buffer(Fourcc::Xrgb8888, size)?)
}

/// Read the page the GPU drew, as Kore Ink reads an app's window.
fn copy(
    cpu: &mut PixmanRenderer,
    page: &<PixmanRenderer as RendererSuper>::TextureId,
    out: &mut Image<'static, 'static>,
    size: Size<i32, Physical>,
) -> Res<()> {
    let mut target = cpu.bind(out)?;
    let mut frame = cpu.render(&mut target, size, Transform::Normal)?;
    let whole = Area::from_size(size);
    let from = Rectangle::from_size((f64::from(size.w), f64::from(size.h)).into());
    frame.render_texture_from_to(
        page,
        from,
        whole,
        &[whole],
        &[whole],
        Transform::Normal,
        1.0,
    )?;
    frame.finish()?.wait()?;
    Ok(())
}

/// Copy a page out of the CPU's image.
fn bytes(image: &Image<'static, 'static>, size: Size<i32, Physical>) -> Res<Vec<u32>> {
    let (w, h) = (usize::try_from(size.w)?, usize::try_from(size.h)?);
    let mut data = vec![0u32; w * h];
    let mut out = Image::from_slice_mut(FormatCode::X8R8G8B8, w, h, &mut data, w * 4, false)
        .map_err(|_| "no image")?; // text-check: not for people
    out.composite32(
        Operation::Src,
        image,
        None,
        (0, 0),
        (0, 0),
        (0, 0),
        (size.w, size.h),
    );
    drop(out);
    Ok(data)
}

/// The shortest of the times `page` takes, after a few pages that do not count.
fn best_time(mut page: impl FnMut() -> Res<()>) -> Res<Duration> {
    let start = Instant::now();
    for _ in 0..WARM_UP {
        page()?;
        if start.elapsed() > LONGEST {
            break;
        }
    }
    let start = Instant::now();
    let mut best = Duration::MAX;
    for _ in 0..PAGES {
        let t = Instant::now();
        page()?;
        best = best.min(t.elapsed());
        if start.elapsed() > LONGEST {
            break;
        }
    }
    Ok(best)
}

/// Whether two pages look the same. The GPU and the CPU round differently and scale the picture a
/// little differently, so small differences are fine anywhere and large ones in few places.
fn look_the_same(a: &[u32], b: &[u32]) -> bool {
    if a.len() != b.len() || a.is_empty() {
        return false;
    }
    let far = |p: u32, q: u32| {
        // Blue, green and red; the fourth byte is not used.
        let (p, q) = (p.to_le_bytes(), q.to_le_bytes());
        p.iter().zip(q).take(3).any(|(x, y)| x.abs_diff(y) > 24)
    };
    let wrong = a.iter().zip(b).filter(|(p, q)| far(**p, **q)).count();
    wrong * 200 < a.len()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn sizes() {
        assert_eq!(parse_size("1264x1680"), Some((1264, 1680)));
        assert_eq!(parse_size("0x5"), None);
        assert_eq!(parse_size("99999x99999"), None);
        assert_eq!(parse_size("x"), None);
    }

    #[test]
    fn a_wrong_page_is_seen() {
        let page = vec![0xffc8_c8c8; 10_000];
        let mut other = vec![0x00d2_d2d2; 10_000];
        assert!(look_the_same(&page, &other));
        other.iter_mut().take(100).for_each(|v| *v = 0);
        assert!(!look_the_same(&page, &other));
        assert!(!look_the_same(&page, &vec![0; page.len()]));
        assert!(!look_the_same(&page, &[]));
        assert!(!look_the_same(&[], &[]));
    }

    #[test]
    fn the_cpu_draws_the_page() {
        let size = Size::from((200, 300));
        let mut cpu = PixmanRenderer::new().unwrap();
        let scene = Scene::new(&mut cpu, size.w).unwrap();
        let mut page = new_image(&mut cpu, size).unwrap();
        let mut target = cpu.bind(&mut page).unwrap();
        scene.draw(&mut cpu, &mut target, size).unwrap();
        drop(target);
        let bytes = bytes(&page, size).unwrap();
        let dark = bytes.iter().skip(200 * 100).filter(|p| **p & 0xff < 64);
        assert!(dark.count() > 1000);
    }
}
