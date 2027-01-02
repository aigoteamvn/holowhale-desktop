//! HoloWhale Desktop — Native Rust holographic bioluminescent whale overlay.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;
use std::process::ExitCode;

use tracing::{error, info};
use tracing_subscriber::EnvFilter;

use holowhale::animation::amumu::{AmumuAction, AmumuController, AMUMU_TILE_H, AMUMU_TILE_W};
use holowhale::animation::creatures::{
    CreatureAction, CreatureController, CreatureKind, CREATURE_TILE_H, CREATURE_TILE_W,
};
use holowhale::animation::lol_adc::{AdcAction, AdcController, AdcKind, ADC_TILE_H, ADC_TILE_W};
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
    let mut promo_dir: Option<PathBuf> = None;
    let mut promo_amumu_dir: Option<PathBuf> = None;
    let mut benchmark_secs: Option<f64> = None;
    let mut open_settings_on_start = false;
    let mut config_path = Settings::default_config_path();

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--character" if i + 1 < args.len() => {
                i += 1;
                match args[i].to_ascii_lowercase().as_str() {
                    "whale" | "default" => character_override = Some(CharacterKind::Whale),
                    "dragonfly" | "chuonchuon" | "chuon-chuon" => {
                        character_override = Some(CharacterKind::Dragonfly)
                    }
                    "firefly" | "domdom" | "dom-dom" => {
                        character_override = Some(CharacterKind::Firefly)
                    }
                    "cricket" | "demen" | "de-men" => {
                        character_override = Some(CharacterKind::Cricket)
                    }
                    "nautilus" | "naut" => character_override = Some(CharacterKind::Nautilus),
                    "amumu" | "mummy" => character_override = Some(CharacterKind::Amumu),
                    "missfortune" | "miss-fortune" | "mf" => {
                        character_override = Some(CharacterKind::MissFortune)
                    }
                    "samira" => character_override = Some(CharacterKind::Samira),
                    other => {
                        error!(
                            "Unknown --character value '{other}' (expected whale, dragonfly, firefly, cricket, nautilus, amumu, missfortune, or samira)"
                        );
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
            "--export-promo" if i + 1 < args.len() => {
                i += 1;
                promo_dir = Some(PathBuf::from(&args[i]));
            }
            "--export-promo-amumu" if i + 1 < args.len() => {
                i += 1;
                promo_amumu_dir = Some(PathBuf::from(&args[i]));
            }
            "--benchmark" if i + 1 < args.len() => {
                i += 1;
                benchmark_secs = args[i].parse::<f64>().ok();
            }
            "--open-settings" => {
                open_settings_on_start = true;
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

    if let Some(dir) = promo_dir {
        match export_promo_sequences(&dir) {
            Ok(()) => return ExitCode::SUCCESS,
            Err(err) => {
                error!("Promo export failed: {err}");
                return ExitCode::FAILURE;
            }
        }
    }

    if let Some(dir) = promo_amumu_dir {
        match export_promo_amumu(&dir) {
            Ok(()) => return ExitCode::SUCCESS,
            Err(err) => {
                error!("Amumu promo export failed: {err}");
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
        open_settings_on_start,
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

    // Also render Amumu SitSad / Q Bandage / W+E Tantrum / R Curse showcase screenshots!
    renderer.resize(AMUMU_TILE_W, AMUMU_TILE_H);
    let mut amumu = AmumuController::new();
    let mut amumu_settings = Settings::default();
    amumu_settings.character = CharacterKind::Amumu;
    amumu_settings.glow_intensity = 85;
    amumu_settings.whale_scale = 115;
    for (act, prog, tag) in [
        (AmumuAction::SitSad, 0.45, "amumu_sit_sad"),
        (AmumuAction::ComboQ1, 0.56, "amumu_q_bandage"),
        (AmumuAction::ComboE, 0.48, "amumu_w_e_tantrum"),
        (AmumuAction::ComboR, 0.52, "amumu_r_curse"),
    ] {
        amumu.set_snapshot_action(act, prog, &layout);
        let pose = amumu.update(0.016, &amumu_settings, &layout);
        let preview_path = out_dir.join(format!("{tag}.png"));
        renderer.render_amumu_to_png(&pose, &amumu_settings, &preview_path, true)?;
        info!("Saved {}", preview_path.display());
    }

    // Render Animal group showcase PNGs (Chuồn Chuồn, Đom Đóm, Dế Mèn)
    renderer.resize(CREATURE_TILE_W, CREATURE_TILE_H);
    let mut creature_settings = Settings::default();
    creature_settings.glow_intensity = 88;
    creature_settings.whale_scale = 115;
    for (ck, tag) in [
        (CreatureKind::Dragonfly, "animal_dragonfly"),
        (CreatureKind::Firefly, "animal_firefly"),
        (CreatureKind::Cricket, "animal_cricket"),
    ] {
        let mut ctrl = CreatureController::new(ck);
        ctrl.set_snapshot_action(ck, CreatureAction::SignatureShow, 0.55, &layout);
        let pose = ctrl.update(0.016, &creature_settings, &layout);
        let p = out_dir.join(format!("{tag}.png"));
        renderer.render_creature_to_png(&pose, &creature_settings, &p, true)?;
        info!("Saved {}", p.display());
    }

    // Render LoL ADC showcase PNGs (Miss Fortune Bullet Time & Samira Style-S Inferno Trigger)
    renderer.resize(ADC_TILE_W, ADC_TILE_H);
    let mut adc_settings = Settings::default();
    adc_settings.glow_intensity = 88;
    adc_settings.whale_scale = 115;
    for (ak, act, tag) in [
        (AdcKind::MissFortune, AdcAction::SkillR, "lol_missfortune_r"),
        (AdcKind::Samira, AdcAction::SkillR, "lol_samira_r"),
    ] {
        let mut ctrl = AdcController::new(ak);
        ctrl.set_snapshot_action(ak, act, 0.48, &layout);
        let pose = ctrl.update(0.016, &adc_settings, &layout);
        let p = out_dir.join(format!("{tag}.png"));
        renderer.render_adc_to_png(&pose, &adc_settings, &p, true)?;
        info!("Saved {}", p.display());
    }

    Ok(())
}

fn export_promo_sequences(out_dir: &PathBuf) -> Result<(), String> {
    use std::io::{BufWriter, Write};

    std::fs::create_dir_all(out_dir)
        .map_err(|e| format!("Failed to create {}: {e}", out_dir.display()))?;
    let layout = DisplayLayout::detect("All");

    // 1. Export Whale 15.0s @ 30fps (450 frames @ 960x540 premultiplied RGBA):
    //    0..225 = Mode A (2D side-view), 225..450 = Mode B (3D turning toward/away from viewer)
    let (ww, wh) = (960u32, 540u32);
    let mut renderer = Renderer::new_headless(ww, wh, AnimationMode::ModeA, ParticleDensity::High)?;
    let mut swimming = SwimmingController::new();
    let mut whale_settings = Settings::default();
    whale_settings.particle_density = ParticleDensity::High;
    whale_settings.glow_intensity = 90;
    whale_settings.whale_scale = 120;
    whale_settings.animation_speed = 6;

    let whale_path = out_dir.join("whale_960x540_rgba.bin");
    let mut whale_file = BufWriter::new(
        std::fs::File::create(&whale_path).map_err(|e| format!("Create {}: {e}", whale_path.display()))?,
    );
    swimming.set_snapshot_state(AnimationMode::ModeA, &layout);
    for f in 0..450u32 {
        if f == 225 {
            whale_settings.animation_mode = AnimationMode::ModeB;
            whale_settings.animation_speed = 7;
            swimming.set_snapshot_state(AnimationMode::ModeB, &layout);
        }
        let pose = swimming.update(1.0 / 30.0, &whale_settings, &layout);
        let rgba = renderer.render_whale_premul_rgba(&pose, &whale_settings)?;
        whale_file.write_all(&rgba).map_err(|e| format!("Write whale frame: {e}"))?;
    }
    whale_file.flush().map_err(|e| format!("Flush whale: {e}"))?;
    info!("Exported 450 Whale DX12 frames -> {}", whale_path.display());

    // 2. Export Nautilus 15.0s @ 30fps (450 frames @ 960x656 premultiplied RGBA):
    //    Exact choreographed viral sequence:
    //    0..150 (5.0s): Q wall-hook -> impact -> mid-flight W shield + E Riptide combo!
    //    150..225 (2.5s): Walk patrol leaving glowing starlight footsteps!
    //    225..365 (4.7s): R Depth Charge lock-on -> 7 geysers -> creep knockup explosion!
    //    365..450 (2.8s): Heroic W Shield + E Riptide finale!
    let (nw, nh) = (960u32, 656u32);
    renderer.resize(nw, nh);
    let mut naut = NautilusController::new();
    let mut naut_settings = Settings::default();
    naut_settings.character = CharacterKind::Nautilus;
    naut_settings.glow_intensity = 90;
    naut_settings.whale_scale = 115;
    naut_settings.animation_speed = 4;

    let naut_path = out_dir.join("nautilus_960x656_rgba.bin");
    let mut naut_file = BufWriter::new(
        std::fs::File::create(&naut_path).map_err(|e| format!("Create {}: {e}", naut_path.display()))?,
    );
    for f in 0..450u32 {
        match f {
            0 => naut.set_snapshot_action(NautilusAction::SkillQ, 0.02, &layout),
            85 => naut.set_snapshot_action(NautilusAction::Walk, 0.02, &layout),
            155 => naut.set_snapshot_action(NautilusAction::SkillR, 0.02, &layout),
            265 => naut.set_snapshot_action(NautilusAction::SkillQ, 0.02, &layout),
            355 => naut.set_snapshot_action(NautilusAction::SkillW, 0.02, &layout),
            385 => naut.set_snapshot_action(NautilusAction::SkillE, 0.02, &layout),
            _ => {}
        }
        let pose = naut.update(1.0 / 30.0, &naut_settings, &layout);
        let rgba = renderer.render_nautilus_premul_rgba(&pose, &naut_settings)?;
        naut_file.write_all(&rgba).map_err(|e| format!("Write nautilus frame: {e}"))?;
    }
    naut_file.flush().map_err(|e| format!("Flush nautilus: {e}"))?;
    info!("Exported 450 Nautilus DX12 frames -> {}", naut_path.display());

    Ok(())
}

fn export_promo_amumu(out_dir: &PathBuf) -> Result<(), String> {
    use std::io::{BufWriter, Write};

    std::fs::create_dir_all(out_dir)
        .map_err(|e| format!("Failed to create {}: {e}", out_dir.display()))?;
    let layout = DisplayLayout::detect("All");

    // Export Amumu 15.0s @ 30fps (450 frames @ 960x656 premultiplied RGBA):
    // Runs Amumu's real autonomous sequence starting from splash-art SitSad ->
    // Walk/ExcitedHop -> W Despair -> Q1 -> Auto1 (Curse) -> E Tantrum ->
    // R Curse of the Sad Mummy -> Auto2 -> Q2 -> Sulk/SitSad!
    let (aw, ah) = (960u32, 656u32);
    let mut renderer = Renderer::new_headless(aw, ah, AnimationMode::ModeA, ParticleDensity::Medium)?;
    let mut amumu = AmumuController::new();
    let mut settings = Settings::default();
    settings.character = CharacterKind::Amumu;
    settings.glow_intensity = 90;
    settings.whale_scale = 120;
    settings.animation_speed = 4;

    let out_path = out_dir.join("amumu_960x656_rgba.bin");
    let mut out_file = BufWriter::new(
        std::fs::File::create(&out_path).map_err(|e| format!("Create {}: {e}", out_path.display()))?,
    );
    let mut meta_file = BufWriter::new(
        std::fs::File::create(out_dir.join("amumu_timeline.csv"))
            .map_err(|e| format!("Create timeline csv: {e}"))?,
    );
    let _ = writeln!(meta_file, "frame,action,q_charges,w_on,e_on,r_on,cursed");

    // Choreograph exact viral timing so every single skill & cute idle lands on beat!
    //   0..72   (2.4s): SitSad splash-art pose (chin in hand + floating runes & tears)
    //  72..126  (1.8s): Walk leaving glowing starlight + teardrop footsteps
    // 126..450 (10.8s): Full authentic combo via state machine:
    //                   ExcitedHop -> W -> Q1 -> Auto1 (Curse) -> E -> R -> Auto2 -> Q2 -> Sulk!
    for f in 0..450u32 {
        match f {
            0 => amumu.set_snapshot_action(AmumuAction::SitSad, 0.02, &layout),
            72 => amumu.set_snapshot_action(AmumuAction::Walk, 0.05, &layout),
            126 => amumu.set_snapshot_action(AmumuAction::SitSad, 0.99, &layout),
            _ => {}
        }
        let pose = amumu.update(1.0 / 30.0, &settings, &layout);
        let cursed = pose.creeps.iter().any(|c| c.active && c.curse_timer > 0.1);
        let _ = writeln!(
            meta_file,
            "{f},{:?},{},{},{},{},{}",
            pose.action,
            pose.q_charges,
            u8::from(pose.w_despair_alpha > 0.2),
            u8::from(pose.e_tantrum_progress.is_some()),
            u8::from(pose.r_curse_progress.is_some()),
            u8::from(cursed),
        );
        let rgba = renderer.render_amumu_premul_rgba(&pose, &settings)?;
        out_file.write_all(&rgba).map_err(|e| format!("Write amumu frame: {e}"))?;
    }
    let _ = meta_file.flush();
    out_file.flush().map_err(|e| format!("Flush amumu: {e}"))?;
    info!("Exported 450 Amumu DX12 frames -> {}", out_path.display());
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
        open_settings_on_start: false,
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
        "HoloWhale Desktop v{}\n\
         GitHub: https://github.com/aigoteamvn/holowhale-desktop\n\
         Usage: HoloWhale.exe [OPTIONS]\n\n\
         Options:\n\
         \t--character <whale|dragonfly|firefly|cricket|nautilus|amumu|missfortune|samira>\n\
         \t--mode <a|b>                        Start in Mode A (2D side-view) or Mode B (3D swimming)\n\
         \t--monitors <spec>                   Monitor selection: all, 1, 2, 3, 1,2, 2,3, 1,2,3, or device names\n\
         \t--config <path>                     Path to config.toml\n\
         \t--duration <seconds>                Run live overlay for N seconds then exit cleanly\n\
         \t--screenshot <dir>                  Render character verification PNGs into <dir>\n\
         \t--benchmark <seconds>               Run live DirectComposition DX12 benchmark suite\n\
         \t-h, --help                          Show this help",
        env!("CARGO_PKG_VERSION")
    );
}
