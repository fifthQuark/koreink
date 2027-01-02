// SPDX-License-Identifier: MIT OR Apache-2.0
//! `koreink`, the compositor (docs/01).
//!
//! ```text
//! koreink [--backend headless|nested|kms|bridge] [--panel NAME] [--size WxH] [--simulate] [--socket NAME]
//!         [--shell PROGRAM] [--adapter PROGRAM]... [--locked] [--safe] [--auth PROGRAM]
//!         [--] [COMMAND ARGS...]
//! ```
//! The shell, usually `koreink-shell`, and each refresh adapter are started and started again
//! whenever they end (docs/01 "Failure behavior"). COMMAND is
//! started once with `WAYLAND_DISPLAY` set, for trying apps.

use std::process::ExitCode;
use std::time::{Duration, Instant};

use inkmap::{ProfileErrorKind, Tone};
use koreink::gpu::Gpu;
use koreink::present::{Headless, Presenter};
use koreink::run::{Clock, Compositor};
use koreink::tables::{self, PanelError};
use koreink_text::{Text, tr};

/// Tells the shell to start safe, and why (docs/23): `starts` when starts did not finish,
/// `crashed` when it kept stopping soon after starting.
const SAFE_VAR: &str = "KOREINK_SAFE"; // text-check: not for people (a setting)

/// Default output size: a 7.8-inch 300 ppi panel, upright.
const DEFAULT_SIZE: (usize, usize) = (1404, 1872);

#[derive(Debug)]
struct Options {
    backend: String,
    panel: Option<String>,
    size: (usize, usize),
    simulate: bool,
    socket: Option<String>,
    shell: Option<String>,
    adapters: Vec<String>,
    command: Vec<String>,
    locked: bool,
    safe: bool,
    auth: Option<String>,
}

fn main() -> ExitCode {
    // A mistake of Kore Ink's own is kept as a problem report (D146).
    koreink_text::problems::catch("koreink", env!("CARGO_PKG_VERSION"));
    let text = Text::from_env();
    match run(&text) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

fn parse_args(text: &Text) -> Result<Option<Options>, String> {
    let mut o = Options {
        backend: "headless".into(),
        panel: None,
        size: DEFAULT_SIZE,
        simulate: false,
        socket: None,
        shell: None,
        adapters: Vec::new(),
        command: Vec::new(),
        locked: false,
        safe: false,
        auth: None,
    };
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        let mut value = |name: &str| {
            args.next()
                .ok_or_else(|| tr!(text, "compositor-needs-value", option = name))
        };
        match a.as_str() {
            "--help" | "-h" => {
                println!("{}", tr!(text, "compositor-help"));
                return Ok(None);
            }
            "--version" => {
                println!(
                    "{}",
                    tr!(text, "compositor-version", version = koreink::VERSION)
                );
                return Ok(None);
            }
            "--backend" => o.backend = value("--backend")?,
            "--panel" => o.panel = Some(value("--panel")?),
            "--simulate" => o.simulate = true,
            "--socket" => o.socket = Some(value("--socket")?),
            "--shell" => o.shell = Some(value("--shell")?),
            "--adapter" => o.adapters.push(value("--adapter")?),
            "--locked" => o.locked = true,
            "--safe" => o.safe = true,
            "--auth" => o.auth = Some(value("--auth")?),
            "--size" => {
                let v = value("--size")?;
                o.size =
                    parse_size(&v).ok_or_else(|| tr!(text, "compositor-bad-size", value = v))?;
            }
            "--" => {
                o.command = args.collect();
                break;
            }
            other if other.starts_with('-') => {
                return Err(tr!(text, "compositor-unknown-option", option = other));
            }
            _ => {
                o.command = std::iter::once(a).chain(args).collect();
                break;
            }
        }
    }
    Ok(Some(o))
}

fn parse_size(v: &str) -> Option<(usize, usize)> {
    let (w, h) = v.split_once(['x', 'X'])?;
    let (w, h) = (w.parse().ok()?, h.parse().ok()?);
    ((16..=16384).contains(&w) && (16..=16384).contains(&h)).then_some((w, h))
}

fn panel_message(text: &Text, e: &PanelError) -> String {
    match e {
        PanelError::NotFound(name) => tr!(text, "profile-not-found", name = name.as_str()),
        PanelError::Read(path, _) => {
            tr!(
                text,
                "compositor-cannot-read",
                path = path.display().to_string()
            )
        }
        PanelError::Parse(path, e) => {
            let problem = match &e.kind {
                ProfileErrorKind::TooLarge => tr!(text, "profile-too-large"),
                ProfileErrorKind::BadLine => tr!(text, "profile-bad-line"),
                ProfileErrorKind::BadSection => tr!(text, "profile-bad-section"),
                ProfileErrorKind::BadValue(key) => {
                    tr!(text, "profile-bad-value", key = key.as_str())
                }
                ProfileErrorKind::Repeated(key) => {
                    tr!(text, "profile-repeated", key = key.as_str())
                }
                ProfileErrorKind::Missing(key) => tr!(text, "profile-missing", key = key.as_str()),
                ProfileErrorKind::OutOfRange(key) => {
                    tr!(text, "profile-out-of-range", key = key.as_str())
                }
                ProfileErrorKind::NoOutValue(ink) => {
                    tr!(text, "profile-no-out", ink = ink.as_str())
                }
                ProfileErrorKind::SingularPrimaries => tr!(text, "profile-singular"),
            };
            let path = path.display().to_string();
            if e.line == 0 {
                tr!(text, "profile-problem", path = path, problem = problem)
            } else {
                tr!(
                    text,
                    "profile-problem-line",
                    path = path,
                    line = e.line,
                    problem = problem
                )
            }
        }
    }
}

fn run(text: &Text) -> Result<(), String> {
    let Some(o) = parse_args(text)? else {
        return Ok(());
    };
    // A real screen is opened first: its connector name can choose the profile.
    #[cfg(feature = "kms")]
    let mut kms = None;
    #[cfg(feature = "kms")]
    if o.backend == "kms" {
        kms = Some(
            koreink::kms::Kms::open(tables::wanted_driver(o.panel.as_deref()).as_deref())
                .map_err(|e| tr!(text, "compositor-no-screen", reason = e.0))?,
        );
    }
    #[cfg(feature = "kms")]
    let output = kms.as_ref().map(|(k, _)| k.output_name().to_owned());
    #[cfg(not(feature = "kms"))]
    let output: Option<String> = None;
    let panel = tables::choose_panel(o.panel.as_deref(), output.as_deref())
        .map_err(|e| panel_message(text, &e))?;
    // Refresh adapters and presenter bridges connect here (docs/03).
    let refresh = match koreink::refresh::socket_path() {
        Some(path) => Some(koreink::refresh::bind(&path).map_err(|e| {
            tr!(
                text,
                "compositor-control-in-use",
                path = path.display().to_string(),
                reason = e.to_string()
            )
        })?),
        None => None,
    };
    let mut size = o.size;
    #[cfg(feature = "nested")]
    let mut nested_events = None;
    #[cfg(feature = "kms")]
    let mut kms_sources = None;
    let presenter: Box<dyn Presenter> = match o.backend.as_str() {
        "headless" => Box::new(Headless),
        "bridge" => {
            let listener = refresh
                .as_ref()
                .ok_or_else(|| tr!(text, "compositor-no-runtime-dir"))?;
            eprintln!("{}", tr!(text, "compositor-waiting-bridge"));
            let bridge = listener
                .accept()
                .and_then(|(stream, _)| {
                    koreink::refresh::Link::handshake(stream, Duration::from_secs(5))
                })
                .and_then(koreink::refresh::Bridge::new)
                .map_err(|e| tr!(text, "compositor-bad-bridge", reason = e.to_string()))?;
            size = bridge.size();
            Box::new(bridge)
        }
        #[cfg(feature = "nested")]
        "nested" => {
            let title = tr!(text, "compositor-window-title", panel = panel.name.as_str());
            let (window, events) = koreink::nested::Nested::new(size.0, size.1, &title)
                .map_err(|e| tr!(text, "compositor-no-window", reason = e.0))?;
            nested_events = Some(events);
            Box::new(window)
        }
        #[cfg(feature = "kms")]
        "kms" => match kms.take() {
            Some((screen, sources)) => {
                size = screen.size();
                kms_sources = Some(sources);
                Box::new(screen)
            }
            None => return Err(tr!(text, "compositor-no-screen", reason = "")),
        },
        other => return Err(tr!(text, "compositor-unknown-backend", backend = other)),
    };
    // Measured beside the rest of the start (D109). KOREINK_GPU_WINDOWS=0 turns the GPU off, and 1
    // uses it whatever a check would say.
    let gpu_device = koreink::draw::gpu_device();
    let gpu_choice = std::env::var("KOREINK_GPU_WINDOWS").unwrap_or_default();
    let gpu_check = (gpu_device.is_some() && !matches!(gpu_choice.as_str(), "0" | "1"))
        .then(|| koreink::gpu::check(size));
    let lut = tables::table(&panel, &Tone::default());
    let mut compositor = Compositor::new(
        panel,
        lut,
        size,
        presenter,
        o.simulate,
        Clock::Real(Instant::now()),
    )
    .map_err(|e| tr!(text, "compositor-cannot-start", reason = format!("{e:?}")))?; // text-check: not for people
    #[cfg(feature = "nested")]
    if let Some(events) = nested_events {
        compositor
            .handle()
            .insert_source(events, |event, _, state| {
                koreink::nested::handle_event(state, event);
            })
            .map_err(|e| tr!(text, "compositor-no-window", reason = e.to_string()))?;
    }
    #[cfg(feature = "kms")]
    if let Some(sources) = kms_sources {
        use smithay::backend::session::Event as SessionEvent;
        let handle = compositor.handle();
        let fail = |e: String| tr!(text, "compositor-no-screen", reason = e);
        handle
            .insert_source(sources.session, |event, _, state| match event {
                SessionEvent::PauseSession => state.session_paused(),
                SessionEvent::ActivateSession => state.session_resumed(),
            })
            .map_err(|e| fail(e.to_string()))?;
        handle
            .insert_source(sources.drm, |_, _, _| {})
            .map_err(|e| fail(e.to_string()))?;
        handle
            .insert_source(sources.input, |event, _, state| {
                use smithay::backend::input::{Device, DeviceCapability, InputEvent};
                // Mice and touchpads get the person's settings as they arrive (D96).
                match &event {
                    InputEvent::DeviceAdded { device }
                        if Device::has_capability(device, DeviceCapability::Pointer)
                            && state.libinput_pointers.len() < 64 =>
                    {
                        let mut device = device.clone();
                        koreink::kms::configure_pointer(&mut device, state.mouse.settings);
                        state.libinput_pointers.push(device);
                    }
                    InputEvent::DeviceRemoved { device } => {
                        state.libinput_pointers.retain(|d| d != device);
                    }
                    _ => {}
                }
                koreink::input::handle(state, event);
            })
            .map_err(|e| fail(e.to_string()))?;
    }
    if let Some(listener) = refresh {
        compositor
            .listen_refresh(listener)
            .map_err(|e| tr!(text, "compositor-cannot-start", reason = e.to_string()))?;
    }
    let (buttons, bad) = tables::page_buttons();
    for path in bad {
        eprintln!(
            "{}",
            tr!(
                text,
                "compositor-buttons-skipped",
                path = path.display().to_string()
            )
        );
    }
    compositor.state.buttons = buttons;
    compositor.state.pens.settings = tables::pen_settings();
    if let Some(path) = koreink::gesture::settings_path() {
        let (table, problems) = koreink::gesture::load(&path);
        for p in problems {
            eprintln!(
                "{}",
                tr!(
                    text,
                    "compositor-gestures-skipped",
                    path = path.display().to_string(),
                    key = p.key
                )
            );
        }
        compositor.state.set_gestures(table);
    }
    // Apps may draw with the GPU where there is one that works (D105, D109). If it does not, apps
    // draw with the CPU, as on a device that has no GPU.
    let mut gpu = match (gpu_check, gpu_choice.as_str()) {
        (Some(check), _) => {
            let (gpu, answer) = check.result();
            let message = match gpu {
                Gpu::Fast => tr!(text, "compositor-gpu-fast", details = answer),
                Gpu::Slow => tr!(text, "compositor-gpu-slow", details = answer),
                Gpu::Unusable => tr!(text, "compositor-gpu-unusable", details = answer),
            };
            eprintln!("{message}");
            gpu
        }
        (None, "1") => Gpu::Fast,
        (None, _) => Gpu::Unusable,
    };
    if gpu != Gpu::Unusable
        && gpu_device.is_none_or(|device| compositor.accept_gpu_windows(device).is_err())
    {
        gpu = Gpu::Unusable;
    }
    let socket = compositor
        .listen_wayland(o.socket.as_deref())
        .map_err(|e| tr!(text, "compositor-cannot-start", reason = format!("{e:?}")))?; // text-check: not for people
    let control = koreink::control::socket_path();
    if let Some(path) = &control {
        compositor.listen_control(path).map_err(|e| {
            tr!(
                text,
                "compositor-control-in-use",
                path = path.display().to_string(),
                reason = e.to_string()
            )
        })?;
    }
    eprintln!(
        "{}",
        tr!(text, "compositor-running", socket = socket.as_str())
    );
    let mut env = vec![("WAYLAND_DISPLAY".to_owned(), socket.clone())];
    if let Some(path) = &control {
        env.push(("KOREINK_SOCKET".to_owned(), path.display().to_string()));
    }
    // Without a GPU worth using, GTK 4 draws with the CPU through Cairo (docs/10, D103). Left to
    // choose without GPU windows, it picks Vulkan or OpenGL, which then run in software through Mesa
    // and start apps several times slower. With them it may choose, and draws with the GPU (D105).
    // The shell passes this on to every app it starts, except apps with a choice of their own
    // (D109). A value set before Kore Ink starts is kept, for every app.
    if std::env::var_os("GSK_RENDERER").is_none() {
        if gpu != Gpu::Fast {
            env.push(("GSK_RENDERER".to_owned(), "cairo".to_owned()));
        }
        if let Some(word) = gpu.word() {
            env.push((koreink::gpu::FOUND.to_owned(), word.to_owned()));
        }
    }
    // Apps that draw their own cursor use the size Kore Ink draws its own at (D96).
    env.push((
        "XCURSOR_SIZE".to_owned(),
        koreink::mouse::cursor_size().to_string(),
    ));
    compositor.set_program_env(env.clone());
    if let Some(auth) = &o.auth {
        compositor.set_checker(auth.into());
    }
    if o.locked {
        compositor.lock();
    }
    // The lock for a session that opened without a PIN is for a real screen. Headless runs
    // are checks and pictures, and a nested one sits inside a desktop with its own lock (D145).
    if matches!(o.backend.as_str(), "headless" | "nested") {
        compositor.skip_start_lock();
    }
    let shells = o.shell.iter().map(|s| (s, true));
    for (kept, is_shell) in shells.chain(o.adapters.iter().map(|a| (a, false))) {
        let mut program_env = env.clone();
        if is_shell && o.safe {
            program_env.push((SAFE_VAR.to_owned(), "starts".to_owned())); // text-check: not for people (a setting)
        }
        let program = koreink::keep::Program {
            program: kept.into(),
            args: Vec::new(),
            env: program_env,
            // The shell connects through a socket the compositor gives it, so Reading mode
            // shows it (docs/18).
            trusted: is_shell.then(|| (compositor.display_handle(), koreink::lock::Trust::Shell)),
            // A shell that keeps stopping soon after it starts starts safe: without the person's
            // plugins and theme (docs/23).
            safe_env: if is_shell {
                vec![(SAFE_VAR.to_owned(), "crashed".to_owned())] // text-check: not for people (a setting)
            } else {
                Vec::new()
            },
        };
        // The log has its own copy of the messages; the closure outlives this function.
        let log_text = Text::from_env();
        compositor
            .keep(program, koreink::keep::Backoff::default(), move |p, e| {
                kept_log(&log_text, p, e);
            })
            .map_err(|e| tr!(text, "compositor-cannot-start", reason = e.to_string()))?;
    }
    let mut child = None;
    if let Some((program, args)) = o.command.split_first() {
        let mut cmd = std::process::Command::new(program);
        cmd.args(args).envs(env);
        child = Some(cmd.spawn().map_err(|e| {
            tr!(
                text,
                "compositor-cannot-run",
                command = program.as_str(),
                reason = e.to_string()
            )
        })?);
    }
    let result = compositor.run();
    if let Some(mut c) = child {
        let _ = c.kill();
        let _ = c.wait();
    }
    result.map_err(|e| tr!(text, "compositor-stopped", reason = e.to_string()))
}

/// Tell the log when a kept program ends or cannot start.
fn kept_log(text: &Text, p: &koreink::keep::Program, e: &koreink::keep::Event) {
    let program = p.program.display().to_string();
    match e {
        koreink::keep::Event::Started => {}
        koreink::keep::Event::Ended { ran, wait } => eprintln!(
            "{}",
            tr!(
                text,
                "compositor-kept-ended",
                program = program,
                seconds = ran.as_secs(),
                wait = wait.as_secs()
            )
        ),
        koreink::keep::Event::CannotStart { reason, wait } => eprintln!(
            "{}",
            tr!(
                text,
                "compositor-kept-cannot-start",
                program = program,
                reason = reason.as_str(),
                wait = wait.as_secs()
            )
        ),
    }
}
