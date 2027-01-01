//! HoloWhale Desktop — Native Rust holographic bioluminescent whale overlay.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;
use std::process::ExitCode;

use tracing::{error, info};
use tracing_subscriber::EnvFilter;

use holowhale::animation::swimming::SwimmingController;
use holowhale::app::{App, RunOptions};
use holowhale::display::DisplayLayout;
use holowhale::platform::windows::enable_per_monitor_dpi_awareness;
use holowhale::renderer::Renderer;
use holowhale::settings::{AnimationMode, ParticleDensity, Settings};

fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("info,wgpu_hal=warn,wgpu_core=warn,naga=warn")),
        )
        .with_target(false)
        .init();

    enable_per_monitor_dpi_awareness();

    let args: Vec<String> = std::env::args().collect();
    let mut mode_override: Option<AnimationMode> = None;
    let mut monitor_override: Option<String> = None;
    let mut duration_secs: Option<f64> = None;
    let mut screenshot_dir: Option<PathBuf> = None;
    let mut benchmark_secs: Option<f64> = None;
    let mut config_path = Settings::default_config_path();

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--mode" if i + 1 < args.len() => {
                i += 1;
                match args[i].to_ascii_lowercase().as_str() {
                    "a" | "modea" | "2d" => mode_override = Some(AnimationMode::ModeA),
                    "b" | "modeb" | "3d" => mode_override = Some(AnimationMode::ModeB),
                    other => {
                        error!("Unknown --mode value '{other}' (expected 'a' or 'b')");
                        return ExitCode::FAILURE;
                    }
                }
            }
            "--monitors" if i + 1 < args.len() => {
                i += 1;
                monitor_override = Some(args[i].clone());
            }
            "--config" if i + 1 < args.len() => {
                i += 1;
                config_path = PathBuf::from(&args[i]);
            }
            "--duration" if i + 1 < args.len() => {
                i += 1;
                duration_secs = args[i].parse::<f64>().ok();
            }
            "--screenshot" if i + 1 < args.len() => {
                i += 1;
                screenshot_dir = Some(PathBuf::from(&args[i]));
            }
            "--benchmark" if i + 1 < args.len() => {
                i += 1;
                benchmark_secs = args[i].parse::<f64>().ok();
            }
            "--help" | "-h" => {
                print_help();
                return ExitCode::SUCCESS;
            }
            _ => {}
        }
        i += 1;
    }

    if let Some(dir) = screenshot_dir {
        match capture_mode_screenshots(&dir) {
            Ok(()) => return ExitCode::SUCCESS,
            Err(err) => {
                error!("Screenshot capture failed: {err}");
                return ExitCode::FAILURE;
            }
        }
    }

    if let Some(secs) = benchmark_secs {
        match run_benchmark_suite(secs, config_path) {
            Ok(()) => return ExitCode::SUCCESS,
            Err(err) => {
                error!("Benchmark failed: {err}");
                return ExitCode::FAILURE;
            }
        }
    }

    let opts = RunOptions {
        config_path,
        mode_override,
        monitor_override,
        run_duration_secs: duration_secs,
        report_stats: duration_secs.is_some(),
    };

    match App::initialize(&opts) {
        Ok(mut app) => {
            let stats = app.run(opts.run_duration_secs);
            if opts.report_stats {
                info!(
                    "Session summary: {} frames in {:.2}s | avg={:.2}ms p95={:.2}ms p99={:.2}ms | RAM init={:.1}MB peak={:.1}MB final={:.1}MB",
                    stats.frames_rendered,
                    stats.elapsed_secs,
                    stats.avg_frame_ms,
                    stats.p95_frame_ms,
                    stats.p99_frame_ms,
                    stats.initial_ram_mb,
                    stats.peak_ram_mb,
                    stats.final_ram_mb
                );
            }
            ExitCode::SUCCESS
        }
        Err(err) => {
            error!("Failed to initialize HoloWhale Desktop: {err}");
            ExitCode::FAILURE
        }
    }
}

fn capture_mode_screenshots(out_dir: &PathBuf) -> Result<(), String> {
    let layout = DisplayLayout::detect("All");
    let w = (layout.bounds.width as u32).min(2560);
    let h = ((w as f32 / layout.bounds.aspect()).round() as u32).max(540);
    info!(
        "Capturing headless DX12 renders at {}x{} (virtual layout {}x{}, {} monitor(s))",
        w,
        h,
        layout.bounds.width,
        layout.bounds.height,
        layout.monitors.len()
    );

    let renderer = Renderer::new_headless(w, h, ParticleDensity::High)?;
    let mut swimming = SwimmingController::new();

    for (mode, tag) in [
        (AnimationMode::ModeA, "mode_a_2d"),
        (AnimationMode::ModeB, "mode_b_3d"),
    ] {
        let mut settings = Settings::default();
        settings.animation_mode = mode;
        settings.particle_density = ParticleDensity::High;
        settings.glow_intensity = 85;
        settings.whale_scale = 115;

        swimming.set_snapshot_state(mode, &layout);
        let pose = swimming.update(0.016, &settings, &layout);

        let transparent_path = out_dir.join(format!("holowhale_{tag}_transparent.png"));
        let preview_path = out_dir.join(format!("holowhale_{tag}_preview.png"));
        renderer.render_to_png(&pose, &settings, &transparent_path, false)?;
        renderer.render_to_png(&pose, &settings, &preview_path, true)?;
        info!("Saved {} and {}", transparent_path.display(), preview_path.display());
    }

    Ok(())
}

fn run_benchmark_suite(secs_per_case: f64, config_path: PathBuf) -> Result<(), String> {
    let secs = secs_per_case.clamp(2.0, 120.0);
    println!("=== HoloWhale Live DX12 + DirectComposition Benchmark ({secs:.1}s/case) ===");

    let opts = RunOptions {
        config_path,
        mode_override: Some(AnimationMode::ModeA),
        monitor_override: None,
        run_duration_secs: Some(secs),
        report_stats: true,
    };
    let mut app = App::initialize(&opts)?;

    // Case 0: Idle / Paused (verifying zero busy-loop event-driven sleep)
    let mut base = Settings::default();
    base.pause_on_fullscreen = false;
    app.apply_runtime_settings(base.clone());
    app.set_user_paused(true);
    let idle = app.run(Some(secs.min(5.0)));
    println!(
        "{:<22} | frames={:<4} | fps={:<5.1} | cpu={:<5.2}% | avg={:.2}ms | p95={:.2}ms | p99={:.2}ms | RAM init={:.1}MB peak={:.1}MB final={:.1}MB",
        "Idle_Paused",
        idle.frames_rendered,
        idle.frames_rendered as f64 / idle.elapsed_secs,
        idle.cpu_percent,
        idle.avg_frame_ms,
        idle.p95_frame_ms,
        idle.p99_frame_ms,
        idle.initial_ram_mb,
        idle.peak_ram_mb,
        idle.final_ram_mb,
    );
    app.set_user_paused(false);

    let cases = [
        ("ModeA_Low_30fps", AnimationMode::ModeA, ParticleDensity::Low, 30),
        ("ModeA_Medium_30fps", AnimationMode::ModeA, ParticleDensity::Medium, 30),
        ("ModeA_High_30fps", AnimationMode::ModeA, ParticleDensity::High, 30),
        ("ModeB_Medium_30fps", AnimationMode::ModeB, ParticleDensity::Medium, 30),
        ("ModeB_High_60fps", AnimationMode::ModeB, ParticleDensity::High, 60),
    ];

    for (name, mode, density, fps) in cases {
        let mut s = base.clone();
        s.animation_mode = mode;
        s.particle_density = density;
        s.frame_rate = fps;
        app.apply_runtime_settings(s);
        let stats = app.run(Some(secs));
        println!(
            "{name:<22} | frames={:<4} | fps={:<5.1} | cpu={:<5.2}% | avg={:.2}ms | p95={:.2}ms | p99={:.2}ms | RAM init={:.1}MB peak={:.1}MB final={:.1}MB",
            stats.frames_rendered,
            stats.frames_rendered as f64 / stats.elapsed_secs,
            stats.cpu_percent,
            stats.avg_frame_ms,
            stats.p95_frame_ms,
            stats.p99_frame_ms,
            stats.initial_ram_mb,
            stats.peak_ram_mb,
            stats.final_ram_mb,
        );
    }
    Ok(())
}

fn print_help() {
    println!(
        "HoloWhale Desktop v1.0.0\n\
         Usage: HoloWhale.exe [OPTIONS]\n\n\
         Options:\n\
         \t--mode <a|b>            Start in Mode A (2D side-view) or Mode B (3D swimming)\n\
         \t--monitors <spec>       Monitor selection: all, 1, 2, 3, 1,2, 2,3, 1,2,3, or device names\n\
         \t--config <path>         Path to config.toml\n\
         \t--duration <seconds>    Run live overlay for N seconds then exit cleanly\n\
         \t--screenshot <dir>      Render Mode A and Mode B verification PNGs into <dir>\n\
         \t--benchmark <seconds>   Run live DirectComposition DX12 benchmark suite\n\
         \t-h, --help              Show this help"
    );
}
