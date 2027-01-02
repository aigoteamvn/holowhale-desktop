//! Configuration persistence (`config.toml`) and global hotkey parsing.
//! The modern dark native Settings window lives in `crate::settings_ui`.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tracing::{info, warn};

pub use crate::settings_ui::SettingsWindow;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Language {
    #[default]
    En,
    Vi,
}

impl Language {
    #[inline]
    pub const fn tr<'a>(self, en: &'a str, vi: &'a str) -> &'a str {
        match self {
            Language::En => en,
            Language::Vi => vi,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CharacterGroup {
    Animal,
    Lol,
}

impl CharacterGroup {
    pub const ALL: [CharacterGroup; 2] = [CharacterGroup::Animal, CharacterGroup::Lol];

    pub const fn label(self, lang: Language) -> &'static str {
        match self {
            CharacterGroup::Animal => lang.tr("Animals", "Động vật"),
            CharacterGroup::Lol => lang.tr("LoL Characters", "Tướng LoL"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CharacterKind {
    // --- Animal Group ---
    Whale,
    Dragonfly,
    Firefly,
    Cricket,
    // --- LoL Characters Group ---
    Nautilus,
    Amumu,
    MissFortune,
    Samira,
}

impl CharacterKind {
    pub const ANIMALS: [CharacterKind; 4] = [
        CharacterKind::Whale,
        CharacterKind::Dragonfly,
        CharacterKind::Firefly,
        CharacterKind::Cricket,
    ];
    pub const LOL: [CharacterKind; 4] = [
        CharacterKind::Nautilus,
        CharacterKind::Amumu,
        CharacterKind::MissFortune,
        CharacterKind::Samira,
    ];

    pub const fn group(self) -> CharacterGroup {
        match self {
            Self::Whale | Self::Dragonfly | Self::Firefly | Self::Cricket => CharacterGroup::Animal,
            Self::Nautilus | Self::Amumu | Self::MissFortune | Self::Samira => CharacterGroup::Lol,
        }
    }

    pub const fn in_group(group: CharacterGroup) -> &'static [CharacterKind] {
        match group {
            CharacterGroup::Animal => &Self::ANIMALS,
            CharacterGroup::Lol => &Self::LOL,
        }
    }

    pub const fn label(self, lang: Language) -> &'static str {
        match self {
            Self::Whale => lang.tr("Whale (Default)", "Cá Voi (Mặc định)"),
            Self::Dragonfly => lang.tr("Dragonfly", "Chuồn Chuồn"),
            Self::Firefly => lang.tr("Firefly", "Đom Đóm"),
            Self::Cricket => lang.tr("Cricket", "Dế Mèn"),
            Self::Nautilus => "Nautilus",
            Self::Amumu => "Amumu",
            Self::MissFortune => "Miss Fortune",
            Self::Samira => "Samira",
        }
    }

    pub const fn short_label(self, lang: Language) -> &'static str {
        match self {
            Self::Whale => lang.tr("Whale", "Cá Voi"),
            Self::Dragonfly => lang.tr("Dragonfly", "Chuồn Chuồn"),
            Self::Firefly => lang.tr("Firefly", "Đom Đóm"),
            Self::Cricket => lang.tr("Cricket", "Dế Mèn"),
            Self::Nautilus => "Nautilus",
            Self::Amumu => "Amumu",
            Self::MissFortune => "Miss Fortune",
            Self::Samira => "Samira",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AnimationMode {
    ModeA,
    ModeB,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ParticleDensity {
    Low,
    Medium,
    High,
}

impl ParticleDensity {
    pub fn particle_count(self) -> usize {
        match self {
            ParticleDensity::Low => 2_000,
            ParticleDensity::Medium => 5_000,
            ParticleDensity::High => 12_000,
        }
    }
}

pub const DEFAULT_HOTKEY_TOGGLE_HIDE: &str = "Ctrl+Shift+E";
pub const DEFAULT_HOTKEY_CHAR_WHALE: &str = "Ctrl+Shift+1";
pub const DEFAULT_HOTKEY_CHAR_NAUTILUS: &str = "Ctrl+Shift+2";
pub const DEFAULT_HOTKEY_CHAR_AMUMU: &str = "Ctrl+Shift+3";

/// Parse a human-readable hotkey string (e.g. `"Ctrl+Shift+E"`, `"ctrl, shift, 1"`, `"Alt+F9"`)
/// into Win32 `(modifiers_with_norepeat, vk_code)`. Returns `None` if blank, `"None"`, or invalid.
pub fn parse_hotkey(spec: &str) -> Option<(u32, u32)> {
    const MOD_ALT: u32 = 0x0001;
    const MOD_CONTROL: u32 = 0x0002;
    const MOD_SHIFT: u32 = 0x0004;
    const MOD_WIN: u32 = 0x0008;
    const MOD_NOREPEAT: u32 = 0x4000;

    let trimmed = spec.trim();
    if trimmed.is_empty()
        || trimmed.eq_ignore_ascii_case("none")
        || trimmed.eq_ignore_ascii_case("off")
    {
        return None;
    }

    let mut mods: u32 = 0;
    let mut vk: Option<u32> = None;

    for raw in trimmed.split(|c: char| c == '+' || c == ',' || c.is_whitespace()) {
        let tok = raw.trim();
        if tok.is_empty() {
            continue;
        }
        let low = tok.to_ascii_lowercase();
        match low.as_str() {
            "ctrl" | "control" => mods |= MOD_CONTROL,
            "shift" => mods |= MOD_SHIFT,
            "alt" => mods |= MOD_ALT,
            "win" | "super" | "meta" => mods |= MOD_WIN,
            _ => {
                if vk.is_some() {
                    return None;
                }
                vk = parse_vk(&low);
                vk?;
            }
        }
    }

    let key = vk?;
    Some((mods | MOD_NOREPEAT, key))
}

fn parse_vk(low: &str) -> Option<u32> {
    if low.len() == 1 {
        let b = low.as_bytes()[0];
        return match b {
            b'a'..=b'z' => Some((b - b'a' + 0x41) as u32),
            b'0'..=b'9' => Some(b as u32),
            b'-' => Some(0xBD),
            b'=' => Some(0xBB),
            b'[' => Some(0xDB),
            b']' => Some(0xDD),
            b';' => Some(0xBA),
            b'\'' => Some(0xDE),
            b',' => Some(0xBC),
            b'.' => Some(0xBE),
            b'/' => Some(0xBF),
            b'`' => Some(0xC0),
            _ => None,
        };
    }
    if let Some(rest) = low.strip_prefix('f') {
        if let Ok(n) = rest.parse::<u32>() {
            if (1..=12).contains(&n) {
                return Some(0x6F + n);
            }
        }
    }
    if let Some(rest) = low.strip_prefix("numpad") {
        if let Ok(n) = rest.parse::<u32>() {
            if n <= 9 {
                return Some(0x60 + n);
            }
        }
    }
    match low {
        "space" => Some(0x20),
        "tab" => Some(0x09),
        "esc" | "escape" => Some(0x1B),
        "insert" | "ins" => Some(0x2D),
        "delete" | "del" => Some(0x2E),
        "home" => Some(0x24),
        "end" => Some(0x23),
        "pageup" | "pgup" => Some(0x21),
        "pagedown" | "pgdn" => Some(0x22),
        "left" => Some(0x25),
        "up" => Some(0x26),
        "right" => Some(0x27),
        "down" => Some(0x28),
        _ => None,
    }
}

/// Canonicalize a valid hotkey string (e.g. `"ctrl, shift, e"` -> `"Ctrl+Shift+E"`).
/// Blank / `"None"` becomes `""`. Invalid specs fall back to `fallback`.
pub fn normalize_hotkey(spec: &str, fallback: &str) -> String {
    let trimmed = spec.trim();
    if trimmed.is_empty()
        || trimmed.eq_ignore_ascii_case("none")
        || trimmed.eq_ignore_ascii_case("off")
    {
        return String::new();
    }
    let Some((mods, vk)) = parse_hotkey(trimmed) else {
        return fallback.to_string();
    };
    let mut parts: Vec<String> = Vec::with_capacity(4);
    if mods & 0x0002 != 0 {
        parts.push("Ctrl".to_string());
    }
    if mods & 0x0004 != 0 {
        parts.push("Shift".to_string());
    }
    if mods & 0x0001 != 0 {
        parts.push("Alt".to_string());
    }
    if mods & 0x0008 != 0 {
        parts.push("Win".to_string());
    }
    let key_name = match vk {
        0x41..=0x5A => ((vk as u8) as char).to_string(),
        0x30..=0x39 => ((vk as u8) as char).to_string(),
        0x70..=0x7B => format!("F{}", vk - 0x6F),
        0x60..=0x69 => format!("Numpad{}", vk - 0x60),
        0x20 => "Space".to_string(),
        0x09 => "Tab".to_string(),
        0x1B => "Esc".to_string(),
        0x2D => "Insert".to_string(),
        0x2E => "Delete".to_string(),
        0x24 => "Home".to_string(),
        0x23 => "End".to_string(),
        0x21 => "PageUp".to_string(),
        0x22 => "PageDown".to_string(),
        0x25 => "Left".to_string(),
        0x26 => "Up".to_string(),
        0x27 => "Right".to_string(),
        0x28 => "Down".to_string(),
        0xBD => "-".to_string(),
        0xBB => "=".to_string(),
        0xDB => "[".to_string(),
        0xDD => "]".to_string(),
        0xBA => ";".to_string(),
        0xDE => "'".to_string(),
        0xBC => ",".to_string(),
        0xBE => ".".to_string(),
        0xBF => "/".to_string(),
        0xC0 => "`".to_string(),
        _ => return fallback.to_string(),
    };
    parts.push(key_name);
    parts.join("+")
}

/// Complete persisted application configuration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub language: Language,
    pub character: CharacterKind,
    pub animation_mode: AnimationMode,
    pub animation_speed: u32,
    pub whale_scale: u32,
    pub particle_density: ParticleDensity,
    pub glow_intensity: u32,
    pub frame_rate: u32,
    pub monitor_selection: String,
    pub always_on_top: bool,
    pub click_through: bool,
    pub start_with_windows: bool,
    pub pause_on_fullscreen: bool,
    pub hotkey_toggle_hide: String,
    pub hotkey_char_whale: String,
    pub hotkey_char_nautilus: String,
    pub hotkey_char_amumu: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: Language::En,
            character: CharacterKind::Whale,
            animation_mode: AnimationMode::ModeA,
            animation_speed: 5,
            whale_scale: 100,
            particle_density: ParticleDensity::Medium,
            glow_intensity: 75,
            frame_rate: 30,
            monitor_selection: "All".to_string(),
            always_on_top: true,
            click_through: true,
            start_with_windows: false,
            pause_on_fullscreen: true,
            hotkey_toggle_hide: DEFAULT_HOTKEY_TOGGLE_HIDE.to_string(),
            hotkey_char_whale: DEFAULT_HOTKEY_CHAR_WHALE.to_string(),
            hotkey_char_nautilus: DEFAULT_HOTKEY_CHAR_NAUTILUS.to_string(),
            hotkey_char_amumu: DEFAULT_HOTKEY_CHAR_AMUMU.to_string(),
        }
    }
}

impl Settings {
    /// Enforce all documented setting bounds so hand-edited configs cannot
    /// produce invalid speeds, scales, frame rates, or hotkey strings.
    pub fn sanitize(&mut self) {
        self.animation_speed = self.animation_speed.clamp(1, 10);
        self.whale_scale = self.whale_scale.clamp(30, 150);
        self.glow_intensity = self.glow_intensity.clamp(0, 100);
        self.frame_rate = if self.frame_rate >= 45 { 60 } else { 30 };
        if self.monitor_selection.trim().is_empty() {
            self.monitor_selection = "All".to_string();
        }
        self.hotkey_toggle_hide =
            normalize_hotkey(&self.hotkey_toggle_hide, DEFAULT_HOTKEY_TOGGLE_HIDE);
        self.hotkey_char_whale =
            normalize_hotkey(&self.hotkey_char_whale, DEFAULT_HOTKEY_CHAR_WHALE);
        self.hotkey_char_nautilus =
            normalize_hotkey(&self.hotkey_char_nautilus, DEFAULT_HOTKEY_CHAR_NAUTILUS);
        self.hotkey_char_amumu =
            normalize_hotkey(&self.hotkey_char_amumu, DEFAULT_HOTKEY_CHAR_AMUMU);
    }

    pub fn load(path: &Path) -> Self {
        match fs::read_to_string(path) {
            Ok(text) => match toml::from_str::<Settings>(&text) {
                Ok(mut s) => {
                    s.sanitize();
                    info!("Loaded settings from {}", path.display());
                    s
                }
                Err(err) => {
                    warn!("Invalid config at {} ({err}); using defaults", path.display());
                    Self::default()
                }
            },
            Err(_) => {
                let s = Self::default();
                let _ = s.save(path);
                s
            }
        }
    }

    /// Atomically persist settings to `path` via write-temp + rename.
    pub fn save(&self, path: &Path) -> Result<(), String> {
        let mut clean = self.clone();
        clean.sanitize();
        let body = toml::to_string_pretty(&clean)
            .map_err(|e| format!("Failed to serialize settings: {e}"))?;
        let header = "# HoloWhale Desktop Configuration\n\n";
        let full = format!("{header}{body}");

        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                let _ = fs::create_dir_all(parent);
            }
        }

        let tmp = path.with_extension("toml.tmp");
        fs::write(&tmp, full).map_err(|e| format!("Failed to write {}: {e}", tmp.display()))?;
        fs::rename(&tmp, path).or_else(|_| {
            fs::copy(&tmp, path)
                .map(|_| {
                    let _ = fs::remove_file(&tmp);
                })
                .map_err(|e| format!("Failed to replace {}: {e}", path.display()))
        })
    }

    pub fn default_config_path() -> PathBuf {
        // Always store `config.toml` next to the executable so "Start with Windows"
        // works even when Windows launches the app with System32 as working directory.
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                return dir.join("config.toml");
            }
        }
        PathBuf::from("config.toml")
    }
}
