//! Unit and integration tests covering multi-monitor geometry (including
//! negative coordinates, mismatched resolutions, mixed DPI, disconnect/reconnect),
//! settings persistence & clamping, swimming trajectories, and 2D/3D procedural
//! whale geometry invariants.

use holowhale::animation::swimming::SwimmingController;
use holowhale::display::{DisplayLayout, MonitorInfo, VirtualBounds};
use holowhale::renderer::particles::{build_particles_2d, build_particles_3d};
use holowhale::renderer::whale_2d::build_whale_2d;
use holowhale::renderer::whale_3d::build_whale_3d;
use holowhale::settings::{AnimationMode, ParticleDensity, Settings};

fn mock_monitor(
    name: &str,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    dpi: u32,
    primary: bool,
) -> MonitorInfo {
    MonitorInfo {
        device_name: name.to_string(),
        x,
        y,
        width: w,
        height: h,
        dpi_x: dpi,
        dpi_y: dpi,
        is_primary: primary,
    }
}

#[test]
fn single_monitor_layout() {
    let layout = DisplayLayout::from_monitors(
        vec![mock_monitor("\\\\.\\DISPLAY1", 0, 0, 1920, 1080, 96, true)],
        "All",
    );
    assert_eq!(
        layout.bounds,
        VirtualBounds {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080
        }
    );
    let band = layout.visible_band_at(0.5);
    assert!((band.y_center - 0.5).abs() < 0.01);
}

#[test]
fn dual_monitor_mismatched_resolution_and_dpi() {
    let monitors = vec![
        mock_monitor("\\\\.\\DISPLAY1", 0, 0, 2560, 1440, 120, true),
        mock_monitor("\\\\.\\DISPLAY2", 2560, 0, 1280, 720, 96, false),
    ];
    let layout = DisplayLayout::from_monitors(monitors, "All");
    assert_eq!(
        layout.bounds,
        VirtualBounds {
            x: 0,
            y: 0,
            width: 3840,
            height: 1440
        }
    );

    // Center of Monitor 1 (x_norm ~ 0.33) has visible y center at 0.5
    let band_left = layout.visible_band_at(0.30);
    assert!((band_left.y_center - 0.5).abs() < 0.05);

    // Center of Monitor 2 (x_norm ~ 0.85, y = 0..720 inside 1440 virtual height) -> y center ~ 0.25!
    let band_right = layout.visible_band_at(0.88);
    assert!(
        (band_right.y_center - 0.25).abs() < 0.05,
        "Expected y_center near 0.25 on 720p monitor inside 1440p virtual space, got {}",
        band_right.y_center
    );
}

#[test]
fn negative_virtual_screen_coordinates() {
    // Secondary monitor placed to the LEFT and ABOVE primary
    let monitors = vec![
        mock_monitor("\\\\.\\DISPLAY2", -1920, -200, 1920, 1080, 144, false),
        mock_monitor("\\\\.\\DISPLAY1", 0, 0, 2560, 1440, 96, true),
    ];
    let layout = DisplayLayout::from_monitors(monitors, "All");
    assert_eq!(
        layout.bounds,
        VirtualBounds {
            x: -1920,
            y: -200,
            width: 4480,
            height: 1640
        }
    );
    // Monitors sorted left-to-right
    assert_eq!(layout.monitors[0].device_name, "\\\\.\\DISPLAY2");
    assert_eq!(layout.monitors[1].device_name, "\\\\.\\DISPLAY1");
}

#[test]
fn monitor_disconnect_and_reconnect_fallback() {
    // User selected DISPLAY2, then DISPLAY2 is disconnected -> falls back gracefully to DISPLAY1
    let only_one = vec![mock_monitor("\\\\.\\DISPLAY1", 0, 0, 2560, 1440, 96, true)];
    let after_disconnect = DisplayLayout::from_monitors(only_one, "\\\\.\\DISPLAY2");
    assert_eq!(after_disconnect.bounds.width, 2560);
    assert_eq!(after_disconnect.active_monitors.len(), 1);

    // DISPLAY2 reconnects -> selection automatically targets DISPLAY2 again
    let reconnected = vec![
        mock_monitor("\\\\.\\DISPLAY1", 0, 0, 2560, 1440, 96, true),
        mock_monitor("\\\\.\\DISPLAY2", 2560, 0, 1280, 720, 96, false),
    ];
    let after_reconnect = DisplayLayout::from_monitors(reconnected, "\\\\.\\DISPLAY2");
    assert_eq!(after_reconnect.bounds.x, 2560);
    assert_eq!(after_reconnect.bounds.width, 1280);
    assert_eq!(after_reconnect.bounds.height, 720);
}

#[test]
fn settings_sanitize_and_round_trip() {
    let mut s = Settings {
        animation_mode: AnimationMode::ModeB,
        animation_speed: 99,
        whale_scale: 10,
        particle_density: ParticleDensity::High,
        glow_intensity: 200,
        frame_rate: 55,
        monitor_selection: "".to_string(),
        always_on_top: false,
        click_through: true,
        start_with_windows: false,
        pause_on_fullscreen: true,
    };
    s.sanitize();
    assert_eq!(s.animation_speed, 10);
    assert_eq!(s.whale_scale, 30);
    assert_eq!(s.glow_intensity, 100);
    assert_eq!(s.frame_rate, 60);
    assert_eq!(s.monitor_selection, "All");

    let tmp = std::env::temp_dir().join("holowhale_test_config.toml");
    s.save(&tmp).expect("save config");
    let loaded = Settings::load(&tmp);
    let _ = std::fs::remove_file(&tmp);
    assert_eq!(loaded, s);
}

#[test]
fn mode_a_swims_continuously_across_dual_monitors_and_wraps() {
    let layout = DisplayLayout::from_monitors(
        vec![
            mock_monitor("\\\\.\\DISPLAY1", 0, 0, 2560, 1440, 96, true),
            mock_monitor("\\\\.\\DISPLAY2", 2560, 0, 1280, 720, 96, false),
        ],
        "All",
    );
    let settings = Settings {
        animation_mode: AnimationMode::ModeA,
        animation_speed: 8,
        ..Default::default()
    };

    let mut ctrl = SwimmingController::new();
    let mut saw_monitor_1 = false;
    let mut saw_monitor_2 = false;
    let mut wrapped = false;
    let mut prev_x = 0.0_f32;

    for step in 0..1200 {
        let pose = ctrl.update(1.0 / 30.0, &settings, &layout);
        if pose.screen_x_norm > 0.1 && pose.screen_x_norm < 0.6 {
            saw_monitor_1 = true;
        }
        if pose.screen_x_norm > 0.72 && pose.screen_x_norm < 0.98 {
            saw_monitor_2 = true;
        }
        if step > 10 && pose.screen_x_norm < prev_x - 0.5 {
            wrapped = true;
        }
        prev_x = pose.screen_x_norm;
    }

    assert!(saw_monitor_1, "Whale should swim across Monitor 1");
    assert!(saw_monitor_2, "Whale should swim across Monitor 2");
    assert!(wrapped, "Whale should wrap cleanly after clearing Monitor 2");
}

#[test]
fn mode_b_produces_valid_3d_orientations_facing_toward_and_away() {
    let layout = DisplayLayout::from_monitors(
        vec![
            mock_monitor("\\\\.\\DISPLAY1", 0, 0, 2560, 1440, 96, true),
            mock_monitor("\\\\.\\DISPLAY2", 2560, 0, 1280, 720, 96, false),
        ],
        "All",
    );
    let settings = Settings {
        animation_mode: AnimationMode::ModeB,
        animation_speed: 7,
        ..Default::default()
    };

    let mut ctrl = SwimmingController::new();
    let mut max_z_forward = -1.0_f32;
    let mut min_z_forward = 1.0_f32;

    for _ in 0..900 {
        let pose = ctrl.update(1.0 / 30.0, &settings, &layout);
        assert!(pose.forward_dir.is_finite());
        assert!((pose.forward_dir.length() - 1.0).abs() < 1e-3);
        max_z_forward = max_z_forward.max(pose.forward_dir.z);
        min_z_forward = min_z_forward.min(pose.forward_dir.z);
    }

    assert!(
        max_z_forward > 0.15 && min_z_forward < -0.15,
        "Mode B should turn both toward (+Z) and away from (-Z) viewer: min={min_z_forward}, max={max_z_forward}"
    );
}

#[test]
fn procedural_geometry_and_particle_presets_valid() {
    let g2 = build_whale_2d();
    assert!(!g2.mesh_vertices.is_empty());
    assert!(!g2.mesh_indices.is_empty());
    assert!(g2.skeleton_vertices.len() > 200);
    assert_eq!(g2.skeleton_vertices.len() % 2, 0);

    let g3 = build_whale_3d();
    assert!(g3.mesh_vertices.len() > 1500);
    assert!(g3.mesh_indices.len() > 6000);
    assert!(g3.skeleton_vertices.len() > 1000);
    assert_eq!(g3.skeleton_vertices.len() % 2, 0);

    for density in [
        ParticleDensity::Low,
        ParticleDensity::Medium,
        ParticleDensity::High,
    ] {
        let p2 = build_particles_2d(density);
        let p3 = build_particles_3d(density);
        assert_eq!(p2.len(), density.particle_count());
        assert_eq!(p3.len(), density.particle_count());
    }
}
