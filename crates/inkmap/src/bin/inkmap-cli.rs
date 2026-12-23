// SPDX-License-Identifier: MIT OR Apache-2.0
//! `inkmap-cli in.png out.png --panel P [--simulate] [--fast] [--tone natural|vivid|gray]
//! [--strength N] [--contrast N]`: map a picture for a panel, as Kore Ink would (docs/05 M1).
#![forbid(unsafe_code)]

use std::fs::File;
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use inkmap::{
    ColorMode, Frame, FrameMut, Lut, Panel, ProfileErrorKind, Quality, Rect, Tone, map, simulate,
};
use koreink_text::{Text, tr};

struct Options {
    input: PathBuf,
    output: PathBuf,
    panel: String,
    simulate: bool,
    fast: bool,
    tone: Tone,
}

enum Exit {
    Done,
    Fail(String),
}

fn main() -> ExitCode {
    let text = Text::from_env();
    match run(&text) {
        Exit::Done => ExitCode::SUCCESS,
        Exit::Fail(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

fn run(text: &Text) -> Exit {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("{}", tr!(text, "cli-help"));
        return Exit::Done;
    }
    let options = match parse_args(text, &args) {
        Ok(o) => o,
        Err(message) => return Exit::Fail(message),
    };
    let panel = match load_panel(text, &options.panel) {
        Ok(p) => p,
        Err(message) => return Exit::Fail(message),
    };
    let (w, h, src) = match read_png(&options.input) {
        Some(picture) => picture,
        None => {
            return Exit::Fail(tr!(
                text,
                "cli-bad-png",
                path = options.input.display().to_string()
            ));
        }
    };
    let lut = Lut::build(&panel, &options.tone);
    let quality = if options.fast {
        Quality::Fast1Bit
    } else {
        Quality::Full
    };
    let mut mapped = vec![0u32; w * h];
    let frame = |px| Frame {
        px,
        stride: w,
        w,
        h,
    };
    if map(
        &lut,
        quality,
        frame(&src),
        FrameMut {
            px: &mut mapped,
            stride: w,
            w,
            h,
        },
        Rect::new(0, 0, w, h),
    )
    .is_err()
    {
        return Exit::Fail(tr!(
            text,
            "cli-bad-png",
            path = options.input.display().to_string()
        ));
    }
    let result = if options.simulate {
        let mut shown = vec![0u32; w * h];
        if simulate(
            &panel,
            frame(&mapped),
            FrameMut {
                px: &mut shown,
                stride: w,
                w,
                h,
            },
        )
        .is_err()
        {
            return Exit::Fail(tr!(
                text,
                "cli-bad-png",
                path = options.input.display().to_string()
            ));
        }
        shown
    } else {
        mapped
    };
    if write_png(&options.output, w, h, &result).is_none() {
        return Exit::Fail(tr!(
            text,
            "cli-cannot-write",
            path = options.output.display().to_string()
        ));
    }
    Exit::Done
}

fn parse_args(text: &Text, args: &[String]) -> Result<Options, String> {
    let mut files = Vec::new();
    let mut panel = None;
    let (mut simulate, mut fast) = (false, false);
    let mut tone = Tone::default();
    let mut it = args.iter();
    let number = |value: Option<&String>, option: &str| -> Result<u8, String> {
        value
            .and_then(|v| v.parse::<u8>().ok())
            .filter(|v| *v <= 100)
            .ok_or_else(|| tr!(text, "cli-bad-number", option = option))
    };
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--panel" => panel = it.next().cloned(),
            "--simulate" => simulate = true,
            "--fast" => fast = true,
            "--strength" => tone.strength = number(it.next(), "--strength")?,
            "--contrast" => tone.contrast = number(it.next(), "--contrast")?,
            "--tone" => {
                tone.mode = match it.next().map(String::as_str) {
                    Some("natural") => ColorMode::Natural,
                    Some("vivid") => ColorMode::Vivid,
                    Some("gray") => ColorMode::Gray,
                    _ => return Err(tr!(text, "cli-bad-tone")),
                }
            }
            option if option.starts_with("--") => {
                return Err(tr!(text, "cli-unknown-option", option = option));
            }
            file => files.push(PathBuf::from(file)),
        }
    }
    match (files.as_slice(), panel) {
        ([input, output], Some(panel)) => Ok(Options {
            input: input.clone(),
            output: output.clone(),
            panel,
            simulate,
            fast,
            tone,
        }),
        _ => Err(tr!(text, "cli-usage")),
    }
}

/// A file path, or a profile name looked up in the panel folders (docs/01 "Configuration").
fn find_panel(name: &str) -> Option<PathBuf> {
    let direct = Path::new(name);
    if direct.is_file() {
        return Some(direct.to_path_buf());
    }
    let mut dirs: Vec<PathBuf> = std::env::var_os("KOREINK_PANEL_DIR")
        .map(PathBuf::from)
        .into_iter()
        .collect();
    dirs.push(PathBuf::from("/etc/koreink/panels"));
    dirs.push(PathBuf::from("/usr/share/koreink/panels"));
    dirs.push(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../panels"));
    for dir in dirs {
        // File names, not text for people.
        for prefix in ["", "generic-", "example-"] {
            let file = format!("{prefix}{name}.ini"); // text-check: not for people
            let path = dir.join(file);
            if path.is_file() {
                return Some(path);
            }
        }
    }
    None
}

fn load_panel(text: &Text, name: &str) -> Result<Panel, String> {
    let path = find_panel(name).ok_or_else(|| tr!(text, "cli-no-panel", name = name))?;
    let shown = path.display().to_string();
    let source = std::fs::read_to_string(&path)
        .map_err(|_| tr!(text, "cli-cannot-read", path = shown.clone()))?;
    Panel::parse(&source).map_err(|e| {
        let problem = match &e.kind {
            ProfileErrorKind::TooLarge => tr!(text, "profile-too-large"),
            ProfileErrorKind::BadLine => tr!(text, "profile-bad-line"),
            ProfileErrorKind::BadSection => tr!(text, "profile-bad-section"),
            ProfileErrorKind::BadValue(key) => tr!(text, "profile-bad-value", key = key.as_str()),
            ProfileErrorKind::Repeated(key) => tr!(text, "profile-repeated", key = key.as_str()),
            ProfileErrorKind::Missing(key) => tr!(text, "profile-missing", key = key.as_str()),
            ProfileErrorKind::OutOfRange(key) => {
                tr!(text, "profile-out-of-range", key = key.as_str())
            }
            ProfileErrorKind::NoOutValue(ink) => tr!(text, "profile-no-out", ink = ink.as_str()),
            ProfileErrorKind::SingularPrimaries => tr!(text, "profile-singular"),
        };
        if e.line == 0 {
            tr!(
                text,
                "cli-profile-problem",
                path = shown.clone(),
                problem = problem
            )
        } else {
            tr!(
                text,
                "cli-profile-problem-line",
                path = shown.clone(),
                line = e.line,
                problem = problem
            )
        }
    })
}

/// Read a PNG into XRGB8888, laying any transparency over white.
fn read_png(path: &Path) -> Option<(usize, usize, Vec<u32>)> {
    let mut decoder = png::Decoder::new(std::io::BufReader::new(File::open(path).ok()?));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    let (w, h) = (info.width as usize, info.height as usize);
    let channels = info.color_type.samples();
    let data = buf.get(..info.buffer_size())?;
    let over_white = |c: u8, a: u8| -> u32 {
        (u32::from(c) * u32::from(a) + 255 * (255 - u32::from(a)) + 127) / 255
    };
    let px = data
        .chunks_exact(channels)
        .map(|p| {
            let (rgb, a) = match p {
                [g] => ([*g; 3], 255),
                [g, a] => ([*g; 3], *a),
                [r, g, b] => ([*r, *g, *b], 255),
                [r, g, b, a] => ([*r, *g, *b], *a),
                _ => ([0; 3], 255),
            };
            (over_white(rgb[0], a) << 16) | (over_white(rgb[1], a) << 8) | over_white(rgb[2], a)
        })
        .collect::<Vec<u32>>();
    (px.len() == w * h).then_some((w, h, px))
}

fn write_png(path: &Path, w: usize, h: usize, px: &[u32]) -> Option<()> {
    let file = BufWriter::new(File::create(path).ok()?);
    let mut encoder = png::Encoder::new(file, u32::try_from(w).ok()?, u32::try_from(h).ok()?);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().ok()?;
    let data: Vec<u8> = px.iter().flat_map(|p| inkmap::color::bytes(*p)).collect();
    writer.write_image_data(&data).ok()
}
