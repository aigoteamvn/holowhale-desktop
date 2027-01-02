//! Unit and integration tests covering multi-monitor geometry (including
//! negative coordinates, mismatched resolutions, mixed DPI, disconnect/reconnect),
//! settings persistence & clamping, swimming trajectories, and 2D/3D procedural
//! whale geometry invariants.

use holowhale::animation::amumu::{AmumuAction, AmumuController};
use holowhale::animation::creatures::{CreatureAction, CreatureController, CreatureKind};
use holowhale::animation::lol_adc::{AdcAction, AdcController, AdcKind};
use holowhale::animation::nautilus::{NautilusAction, NautilusController};
use holowhale::animation::swimming::SwimmingController;
use holowhale::display::{
    is_monitor_selected, toggle_monitor_in_selection, DisplayLayout, MonitorInfo, VirtualBounds,
};
use holowhale::renderer::nautilus::NautilusMeshBuilder;
use holowhale::renderer::particles::{build_particles_2d, build_particles_3d};
use holowhale::renderer::whale_2d::build_whale_2d;
use holowhale::renderer::whale_3d::build_whale_3d;
use holowhale::settings::{
    normalize_hotkey, parse_hotkey, AnimationMode, CharacterGroup, CharacterKind, Language,
    ParticleDensity, Settings,
};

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
fn three_monitor_subset_selection_and_non_adjacent_masking() {
    let three = vec![
        mock_monitor("\\\\.\\DISPLAY1", 0, 0, 1920, 1080, 96, true),
        mock_monitor("\\\\.\\DISPLAY2", 1920, 0, 1920, 1080, 96, false),
        mock_monitor("\\\\.\\DISPLAY3", 3840, 0, 1920, 1080, 96, false),
    ];

    // Solo Monitor 1, 2, or 3 by 1-based number
    let m1 = DisplayLayout::from_monitors(three.clone(), "1");
    assert_eq!(m1.bounds, VirtualBounds { x: 0, y: 0, width: 1920, height: 1080 });
    let m2 = DisplayLayout::from_monitors(three.clone(), "2");
    assert_eq!(m2.bounds, VirtualBounds { x: 1920, y: 0, width: 1920, height: 1080 });
    let m3 = DisplayLayout::from_monitors(three.clone(), "3");
    assert_eq!(m3.bounds, VirtualBounds { x: 3840, y: 0, width: 1920, height: 1080 });

    // Adjacent pair: Monitor 1 + 2 (leaves Monitor 3 untouched)
    let m12 = DisplayLayout::from_monitors(three.clone(), "1,2");
    assert_eq!(m12.bounds, VirtualBounds { x: 0, y: 0, width: 3840, height: 1080 });
    assert_eq!(m12.active_monitors.len(), 2);

    // Adjacent pair: Monitor 2 + 3 (leaves Monitor 1 untouched)
    let m23 = DisplayLayout::from_monitors(three.clone(), "2,3");
    assert_eq!(m23.bounds, VirtualBounds { x: 1920, y: 0, width: 3840, height: 1080 });
    assert_eq!(m23.active_monitors.len(), 2);

    // Non-adjacent subset: Monitor 1 + 3 (mask rects exclude middle Monitor 2)
    let m13 = DisplayLayout::from_monitors(three.clone(), "1,3");
    assert_eq!(m13.bounds, VirtualBounds { x: 0, y: 0, width: 5760, height: 1080 });
    let (rects, count) = m13.active_rects_normalized();
    assert_eq!(count, 2);
    assert!((rects[0][0] - 0.0).abs() < 1e-4 && (rects[0][2] - (1.0 / 3.0)).abs() < 1e-4);
    assert!((rects[1][0] - (2.0 / 3.0)).abs() < 1e-4 && (rects[1][2] - 1.0).abs() < 1e-4);

    // All three monitors
    let all = DisplayLayout::from_monitors(three.clone(), "1,2,3");
    assert_eq!(all.bounds, VirtualBounds { x: 0, y: 0, width: 5760, height: 1080 });
    assert_eq!(all.active_monitors.len(), 3);

    // Interactive toggle flow: All -> uncheck Monitor 2 -> Monitor 1+3 -> uncheck Monitor 3 -> Monitor 1 -> cannot uncheck last
    let after_uncheck_2 = toggle_monitor_in_selection(&three, 1, "All");
    assert!(is_monitor_selected(&three, 0, &after_uncheck_2));
    assert!(!is_monitor_selected(&three, 1, &after_uncheck_2));
    assert!(is_monitor_selected(&three, 2, &after_uncheck_2));

    let after_uncheck_3 = toggle_monitor_in_selection(&three, 2, &after_uncheck_2);
    assert!(is_monitor_selected(&three, 0, &after_uncheck_3));
    assert!(!is_monitor_selected(&three, 2, &after_uncheck_3));

    // Trying to toggle off the last active monitor keeps it active
    let still_1 = toggle_monitor_in_selection(&three, 0, &after_uncheck_3);
    assert!(is_monitor_selected(&three, 0, &still_1));

    // Re-enabling 2 and 3 normalizes back to "All"
    let plus_2 = toggle_monitor_in_selection(&three, 1, &still_1);
    let back_all = toggle_monitor_in_selection(&three, 2, &plus_2);
    assert_eq!(back_all, "All");
}

#[test]
fn settings_sanitize_and_round_trip() {
    assert_eq!(Settings::default().language, Language::En);
    assert_eq!(CharacterKind::Dragonfly.short_label(Language::En), "Dragonfly");
    assert_eq!(CharacterKind::Dragonfly.short_label(Language::Vi), "Chuồn Chuồn");
    assert_eq!(CharacterKind::Firefly.label(Language::En), "Firefly");
    assert_eq!(CharacterKind::Cricket.label(Language::En), "Cricket");
    assert!(CharacterKind::in_group(CharacterGroup::Animal).contains(&CharacterKind::Whale));
    assert!(CharacterKind::in_group(CharacterGroup::Animal).contains(&CharacterKind::Dragonfly));
    assert!(CharacterKind::in_group(CharacterGroup::Lol).contains(&CharacterKind::Nautilus));

    let mut s = Settings {
        language: Language::Vi,
        character: CharacterKind::Nautilus,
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
        hotkey_toggle_hide: "ctrl, shift, h".to_string(),
        hotkey_char_whale: "alt+1".to_string(),
        hotkey_char_nautilus: "none".to_string(),
        hotkey_char_amumu: "not_a_real_key_combo".to_string(),
    };
    s.sanitize();
    assert_eq!(s.animation_speed, 10);
    assert_eq!(s.whale_scale, 30);
    assert_eq!(s.glow_intensity, 100);
    assert_eq!(s.frame_rate, 60);
    assert_eq!(s.monitor_selection, "All");
    assert_eq!(s.hotkey_toggle_hide, "Ctrl+Shift+H");
    assert_eq!(s.hotkey_char_whale, "Alt+1");
    assert_eq!(s.hotkey_char_nautilus, "");
    assert_eq!(s.hotkey_char_amumu, "Ctrl+Shift+3");

    // Verify default & custom Win32 hotkey parsing (MOD_CONTROL=2, MOD_SHIFT=4, MOD_NOREPEAT=0x4000)
    assert_eq!(parse_hotkey("Ctrl+Shift+E"), Some((0x4006, b'E' as u32)));
    assert_eq!(parse_hotkey("ctrl, shift, 1"), Some((0x4006, b'1' as u32)));
    assert_eq!(parse_hotkey("Ctrl+Shift+2"), Some((0x4006, b'2' as u32)));
    assert_eq!(parse_hotkey("Ctrl+Shift+3"), Some((0x4006, b'3' as u32)));
    assert_eq!(parse_hotkey("Alt+F9"), Some((0x4001, 0x78)));
    assert_eq!(parse_hotkey(""), None);
    assert_eq!(parse_hotkey("None"), None);
    assert_eq!(normalize_hotkey("ctrl, shift, e", "Ctrl+Shift+E"), "Ctrl+Shift+E");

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

#[test]
fn nautilus_q_wall_hook_and_open_screen_w_e_r_creep_abilities() {
    let layout = DisplayLayout::from_monitors(
        vec![
            mock_monitor("\\\\.\\DISPLAY1", 0, 0, 2560, 1440, 96, true),
            mock_monitor("\\\\.\\DISPLAY2", 2560, 0, 2560, 1440, 96, false),
        ],
        "All",
    );
    let mut settings = Settings::default();
    settings.character = CharacterKind::Nautilus;
    settings.animation_speed = 7;

    let mut ctrl = NautilusController::new();
    let mut saw_q_hook = false;
    let mut saw_q_reel_w_e_combo = false;
    let mut saw_walk_footsteps = false;
    let mut saw_w = false;
    let mut saw_e = false;
    let mut saw_r_creep_knockup = false;
    let mut builder = NautilusMeshBuilder::new();

    for _ in 0..1800 {
        let pose = ctrl.update(1.0 / 30.0, &settings, &layout);
        if pose.action == NautilusAction::SkillQ && pose.anchor_world_px.is_some() {
            saw_q_hook = true;
            // Verify zero tile clipping: both Nautilus and Anchor must stay well inside the tile!
            let tx0 = pose.tile_offset.0;
            let ty0 = pose.tile_offset.1;
            let tx1 = tx0 + pose.tile_size.0 as f32;
            let ty1 = ty0 + pose.tile_size.1 as f32;
            let anchor = pose.anchor_world_px.unwrap();
            assert!(
                pose.pos_px.x >= tx0 + 180.0 && pose.pos_px.x <= tx1 - 180.0
                    && pose.pos_px.y >= ty0 + 140.0 && pose.pos_px.y <= ty1 - 140.0,
                "Nautilus clipped tile bounds during Q: pos={:?}, tile=({tx0},{ty0})..({tx1},{ty1})",
                pose.pos_px
            );
            assert!(
                anchor.x >= tx0 + 140.0 && anchor.x <= tx1 - 140.0
                    && anchor.y >= ty0 + 120.0 && anchor.y <= ty1 - 120.0,
                "Q anchor clipped tile bounds: anchor={:?}, tile=({tx0},{ty0})..({tx1},{ty1})",
                anchor
            );
        }
        if pose.q_reeling && pose.w_shield_alpha > 0.15 && pose.e_wave_progress.is_some() {
            saw_q_reel_w_e_combo = true;
        }
        if pose.action == NautilusAction::Walk && pose.footstep_count > 0 {
            saw_walk_footsteps = true;
        }
        if pose.action == NautilusAction::SkillW && pose.w_shield_alpha > 0.2 {
            saw_w = true;
        }
        if pose.action == NautilusAction::SkillE && pose.e_wave_progress.is_some() {
            saw_e = true;
        }
        if pose.action == NautilusAction::SkillR && pose.creep.active && pose.creep.air_height_px > 20.0 {
            saw_r_creep_knockup = true;
        }
    }

    assert!(saw_q_hook, "Nautilus should cast Q Dredge Line to a screen wall");
    assert!(saw_q_reel_w_e_combo, "Nautilus should pop W and E on the fly while reeling along Q");
    assert!(saw_walk_footsteps, "Nautilus should leave starlight footsteps while walking");
    assert!(saw_w, "Nautilus should cast W Titan's Wrath when away from wall/corner");
    assert!(saw_e, "Nautilus should cast E Riptide when away from wall/corner");
    assert!(saw_r_creep_knockup, "Nautilus should cast R Depth Charge and knock up a spawned creep");

    // Verify 3D procedural geometry & VFX build cleanly for every action
    for act in [
        NautilusAction::Walk,
        NautilusAction::SkillQ,
        NautilusAction::SkillW,
        NautilusAction::SkillE,
        NautilusAction::SkillR,
    ] {
        ctrl.set_snapshot_action(act, 0.62, &layout);
        let pose = ctrl.update(0.016, &settings, &layout);
        builder.build(&pose);
        assert!(builder.solid_verts.len() > 500);
        assert!(builder.solid_indices.len() > 1500);
    }
}

#[test]
fn amumu_all_in_combo_passive_q_w_e_r_and_zero_clipping() {
    let layout = DisplayLayout::from_monitors(
        vec![
            mock_monitor("\\\\.\\DISPLAY1", 0, 0, 2560, 1440, 96, true),
            mock_monitor("\\\\.\\DISPLAY2", 2560, 0, 2560, 1440, 96, false),
        ],
        "All",
    );
    let mut settings = Settings::default();
    settings.character = CharacterKind::Amumu;
    settings.animation_speed = 7;

    let mut ctrl = AmumuController::new();
    let mut saw_sit_sad = false;
    let mut saw_walk_steps = false;
    let mut saw_excited_hop = false;
    let mut saw_w_despair = false;
    let mut saw_q1_charge1 = false;
    let mut saw_q2_charge0 = false;
    let mut saw_passive_curse = false;
    let mut saw_e_tantrum = false;
    let mut saw_r_curse_entangle = false;
    let mut builder = NautilusMeshBuilder::new();

    for _ in 0..2400 {
        let pose = ctrl.update(1.0 / 30.0, &settings, &layout);

        // Zero tile clipping invariant: Amumu, every active creep, and active Q bandage
        // tip must stay strictly inside the 1408x960 tile with safe margins!
        let tx0 = pose.tile_offset.0;
        let ty0 = pose.tile_offset.1;
        let tx1 = tx0 + pose.tile_size.0 as f32;
        let ty1 = ty0 + pose.tile_size.1 as f32;
        assert!(
            pose.pos_px.x >= tx0 + 120.0 && pose.pos_px.x <= tx1 - 120.0
                && pose.pos_px.y >= ty0 + 100.0 && pose.pos_px.y <= ty1 - 100.0,
            "Amumu clipped tile bounds during {:?}: pos={:?}, tile=({tx0},{ty0})..({tx1},{ty1})",
            pose.action,
            pose.pos_px
        );
        for c in &pose.creeps {
            if c.active && c.opacity > 0.1 {
                assert!(
                    c.pos_px.x >= tx0 + 90.0 && c.pos_px.x <= tx1 - 90.0
                        && c.pos_px.y >= ty0 + 80.0 && c.pos_px.y <= ty1 - 80.0,
                    "Amumu creep clipped tile bounds during {:?}: creep={:?}, tile=({tx0},{ty0})..({tx1},{ty1})",
                    pose.action,
                    c.pos_px
                );
                if c.curse_timer > 0.5 {
                    saw_passive_curse = true;
                }
            }
        }
        if let Some(tip) = pose.q_bandage_tip_px {
            assert!(
                tip.x >= tx0 + 90.0 && tip.x <= tx1 - 90.0
                    && tip.y >= ty0 + 80.0 && tip.y <= ty1 - 80.0,
                "Amumu Q bandage tip clipped tile bounds: tip={:?}, tile=({tx0},{ty0})..({tx1},{ty1})",
                tip
            );
        }

        if pose.action == AmumuAction::SitSad && pose.sit_blend > 0.5 {
            saw_sit_sad = true;
        }
        if pose.action == AmumuAction::Walk && pose.footstep_count > 0 {
            saw_walk_steps = true;
        }
        if pose.action == AmumuAction::ExcitedHop && pose.hop_offset > 0.05 {
            saw_excited_hop = true;
        }
        if pose.w_despair_alpha > 0.4 {
            saw_w_despair = true;
        }
        if pose.action == AmumuAction::ComboQ1 && pose.q_charges == 1 && pose.q_latched {
            saw_q1_charge1 = true;
        }
        if pose.action == AmumuAction::ComboQ2 && pose.q_charges == 0 && pose.q_latched {
            saw_q2_charge0 = true;
        }
        if pose.action == AmumuAction::ComboE && pose.e_tantrum_progress.is_some() {
            saw_e_tantrum = true;
        }
        if pose.action == AmumuAction::ComboR
            && pose.r_curse_progress.is_some()
            && pose.creeps.iter().filter(|c| c.active && c.stun_timer > 0.5 && c.entangled_timer > 0.5).count() >= 2
        {
            saw_r_curse_entangle = true;
        }
    }

    assert!(saw_sit_sad, "Amumu should perform cute SitSad splash-art idle");
    assert!(saw_walk_steps, "Amumu should leave starlight footsteps while walking");
    assert!(saw_excited_hop, "Amumu should perform ExcitedHop when creeps spawn");
    assert!(saw_w_despair, "Amumu should toggle W Despair tear pool");
    assert!(saw_q1_charge1, "Amumu should land Q1 Bandage Toss (consuming charge 1/2)");
    assert!(saw_q2_charge0, "Amumu should land Q2 Bandage Toss (consuming charge 2/2)");
    assert!(saw_passive_curse, "Amumu should apply Passive Cursed Touch to creeps");
    assert!(saw_e_tantrum, "Amumu should cast E Tantrum shockwave");
    assert!(saw_r_curse_entangle, "Amumu should entangle & stun multiple creeps with R Curse of the Sad Mummy");

    // Verify digital holographic Amumu mesh & VFX build cleanly for every showcase action
    for act in [
        AmumuAction::SitSad,
        AmumuAction::Walk,
        AmumuAction::ComboQ1,
        AmumuAction::ComboE,
        AmumuAction::ComboR,
    ] {
        ctrl.set_snapshot_action(act, 0.52, &layout);
        let pose = ctrl.update(0.016, &settings, &layout);
        builder.build_amumu(&pose);
        assert!(builder.solid_verts.len() > 300);
        assert!(builder.line_verts.len() > 500);
        assert!(builder.vfx_indices.len() > 300);
    }
}

#[test]
fn animal_creatures_and_lol_adcs_animate_without_clipping() {
    let layout = DisplayLayout::from_monitors(
        vec![
            mock_monitor("\\\\.\\DISPLAY1", 0, 0, 2560, 1440, 96, true),
            mock_monitor("\\\\.\\DISPLAY2", 2560, 0, 2560, 1440, 96, false),
        ],
        "All",
    );
    let mut settings = Settings::default();
    settings.animation_speed = 7;
    let mut builder = NautilusMeshBuilder::new();

    // 1. Animals: Dragonfly (Chuồn Chuồn), Firefly (Đom Đóm), Cricket (Dế Mèn)
    for ck in [CreatureKind::Dragonfly, CreatureKind::Firefly, CreatureKind::Cricket] {
        let mut ctrl = CreatureController::new(ck);
        let mut saw_special = false;
        let mut saw_sig = false;
        for _ in 0..900 {
            let pose = ctrl.update(1.0 / 30.0, &settings, &layout);
            if pose.action == CreatureAction::SpecialMove {
                saw_special = true;
            }
            if pose.action == CreatureAction::SignatureShow && pose.signature_progress.is_some() {
                saw_sig = true;
            }
            let tx0 = pose.tile_offset.0;
            let ty0 = pose.tile_offset.1;
            let tx1 = tx0 + pose.tile_size.0 as f32;
            let ty1 = ty0 + pose.tile_size.1 as f32;
            assert!(
                pose.pos_px.x >= tx0 + 100.0 && pose.pos_px.x <= tx1 - 100.0
                    && (pose.pos_px.y - pose.jump_height_px) >= ty0 + 40.0
                    && pose.pos_px.y <= ty1 - 60.0,
                "{ck:?} clipped tile bounds: pos={:?} jump={}",
                pose.pos_px,
                pose.jump_height_px
            );
        }
        assert!(saw_special, "{ck:?} should perform SpecialMove");
        assert!(saw_sig, "{ck:?} should perform SignatureShow");

        ctrl.set_snapshot_action(ck, CreatureAction::SignatureShow, 0.55, &layout);
        let pose = ctrl.update(0.016, &settings, &layout);
        builder.build_creature(&pose);
        assert!(builder.line_verts.len() > 300);
        assert!(builder.vfx_indices.len() > 200);
    }

    // 2. LoL ADCs: Miss Fortune (Q/W/E/R) & Samira (Style Rank E..S + Q/W/E/R)
    for ak in [AdcKind::MissFortune, AdcKind::Samira] {
        let mut ctrl = AdcController::new(ak);
        let mut saw_q = false;
        let mut saw_w = false;
        let mut saw_e = false;
        let mut saw_r = false;
        let mut saw_rank_s = false;
        for _ in 0..1200 {
            let pose = ctrl.update(1.0 / 30.0, &settings, &layout);
            match pose.action {
                AdcAction::SkillQ => saw_q = true,
                AdcAction::SkillW => saw_w = true,
                AdcAction::SkillE => saw_e = true,
                AdcAction::SkillR => saw_r = true,
                _ => {}
            }
            if pose.style_rank == 6 {
                saw_rank_s = true;
            }
            let tx0 = pose.tile_offset.0;
            let ty0 = pose.tile_offset.1;
            let tx1 = tx0 + pose.tile_size.0 as f32;
            let ty1 = ty0 + pose.tile_size.1 as f32;
            assert!(
                pose.pos_px.x >= tx0 + 90.0 && pose.pos_px.x <= tx1 - 90.0
                    && pose.pos_px.y >= ty0 + 80.0 && pose.pos_px.y <= ty1 - 80.0,
                "{ak:?} clipped tile bounds: pos={:?}",
                pose.pos_px
            );
        }
        assert!(saw_q && saw_w && saw_e && saw_r, "{ak:?} should execute full Q/W/E/R kit");
        if ak == AdcKind::Samira {
            assert!(saw_rank_s, "Samira should reach Style Rank S (6)");
        }

        ctrl.set_snapshot_action(ak, AdcAction::SkillR, 0.50, &layout);
        let pose = ctrl.update(0.016, &settings, &layout);
        builder.build_adc(&pose);
        assert!(builder.line_verts.len() > 400);
        assert!(builder.vfx_indices.len() > 200);
    }
}
