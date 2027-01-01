//! HoloWhale Desktop — Native Rust holographic bioluminescent whale overlay.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;
use std::process::ExitCode;

use tracing::{error, info};
use tracing_subscriber::EnvFilter;

use holowhale::animation::nautilus::{NautilusAction, NautilusController, NAUTILUS_TILE_H, NAUTILUS_TILE_W};
use holowhale::animation::swimming::SwimmingController;
use holowhale::app::{App, RunOptions};
use holowhale::display::DisplayLayout;
use holowhale::platform::windows::enable_per_monitor_dpi_awareness;
use holowhale::renderer::Renderer;
use holowhale::settings::{AnimationMode, CharacterKind, ParticleDensity, Settings};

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
    let mut character_override: Option<CharacterKind> = None;
    let mut mode_override: Option<AnimationMode> = None;
    let mut monitor_override: Option<String> = None;
    let mut duration_secs: Option<f64> = None;
    let mut screenshot_dir: Option<PathBuf> = None;
    let mut benchmark_secs: Option<f64> = None;
    let mut config_path = Settings::default_config_path();

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--character" if i + 1 < args.len() => {
                i += 1;
                match args[i].to_ascii_lowercase().as_str() {
                    "whale" | "default" => character_override = Some(CharacterKind::Whale),
                    "nautilus" | "naut" => character_override = Some(CharacterKind::Nautilus),
                    other => {
                        error!("Unknown --character value '{other}' (expected 'whale' or 'nautilus')");
                        return ExitCode::FAILURE;
                    }
                }
            }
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
        character_override,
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
    let w = 1280u32;
    let h = 640u32;
    info!(
        "Capturing headless DX12 renders at {}x{} (virtual layout {}x{}, {} monitor(s))",
        w,
        h,
        layout.bounds.width,
        layout.bounds.height,
        layout.monitors.len()
    );

    let mut renderer = Renderer::new_headless(w, h, AnimationMode::ModeA, ParticleDensity::High)?;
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

    // Also render Nautilus Q / W / E / R showcase screenshots!
    renderer.resize(NAUTILUS_TILE_W, NAUTILUS_TILE_H);
    let mut naut = NautilusController::new();
    let mut naut_settings = Settings::default();
    naut_settings.character = CharacterKind::Nautilus;
    naut_settings.glow_intensity = 85;
    naut_settings.whale_scale = 110;
    for (act, prog, tag) in [
        (NautilusAction::Walk, 0.55, "nautilus_walk_stars"),
        (NautilusAction::SkillQ, 0.78, "nautilus_q_hook"),
        (NautilusAction::SkillW, 0.50, "nautilus_w_shield"),
        (NautilusAction::SkillE, 0.55, "nautilus_e_riptide"),
        (NautilusAction::SkillR, 0.68, "nautilus_r_depth_charge"),
    ] {
        naut.set_snapshot_action(act, prog, &layout);
        let pose = naut.update(0.016, &naut_settings, &layout);
        let preview_path = out_dir.join(format!("{tag}.png"));
        renderer.render_nautilus_to_png(&pose, &naut_settings, &preview_path, true)?;
        info!("Saved {}", preview_path.display());
    }

    Ok(())
}

fn run_benchmark_suite(secs_per_case: f64, config_path: PathBuf) -> Result<(), String> {
    let secs = secs_per_case.clamp(2.0, 120.0);
    println!("=== HoloWhale Live DX12 + DirectComposition Benchmark ({secs:.1}s/case) ===");

    let opts = RunOptions {
        config_path,
        character_override: Some(CharacterKind::Whale),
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
        "HoloWhale Desktop v1.2.0\n\
         Usage: HoloWhale.exe [OPTIONS]\n\n\
         Options:\n\
         \t--character <whale|nautilus>  Select character (default: whale)\n\
         \t--mode <a|b>                  Start in Mode A (2D side-view) or Mode B (3D swimming)\n\
         \t--monitors <spec>       Monitor selection: all, 1, 2, 3, 1,2, 2,3, 1,2,3, or device names\n\
         \t--config <path>         Path to config.toml\n\
         \t--duration <seconds>    Run live overlay for N seconds then exit cleanly\n\
         \t--screenshot <dir>      Render Mode A and Mode B verification PNGs into <dir>\n\
         \t--benchmark <seconds>   Run live DirectComposition DX12 benchmark suite\n\
         \t-h, --help              Show this help"
    );
}
