# HoloWhale Desktop

A lightweight, native Rust Windows desktop overlay (**2.88 MB standalone exe · ~22 MB RAM · 0.34% CPU**) that renders **8 animated holographic characters** grouped into **Animals** (`Whale`, `Dragonfly` / `Chuồn Chuồn`, `Firefly` / `Đom Đóm`, `Cricket` / `Dế Mèn`) and **LoL Characters** (`Nautilus`, `Amumu`, `Miss Fortune`, `Samira`) transparently across single, dual, or triple external monitors.

Built directly on **Win32**, **DirectComposition**, and **`wgpu` (DirectX 12 + WGSL)** — no Electron, no browser engine, no opaque window box, and no wallpaper replacement. Includes a custom **modern dark native Settings UI** with **English / Vietnamese (`EN` / `VI`)** support, Featured quick-picks + scalable Group/Character dropdowns, and click-to-capture global hotkeys.

---

## Live Video Demos (Click Any Video for Full 1080p HD + Sound)

| Holographic Whale (Default) | Nautilus (Titan of the Depths) | Amumu (The Sad Mummy) |
| :---: | :---: | :---: |
| [![HoloWhale Demo](marketing/preview_whale.gif)](marketing/HoloWhale_Viral_Short.mp4) | [![Nautilus Demo](marketing/preview_nautilus.gif)](marketing/HoloNautilus_Viral_Short.mp4) | [![Amumu Demo](marketing/preview_amumu.gif)](marketing/HoloAmumu_Viral_Short.mp4) |
| [▶ **Watch Full HD Video (MP4)**](marketing/HoloWhale_Viral_Short.mp4) | [▶ **Watch Full HD Video (MP4)**](marketing/HoloNautilus_Viral_Short.mp4) | [▶ **Watch Full HD Video (MP4)**](marketing/HoloAmumu_Viral_Short.mp4) |
| 2D & 3D Swimming • 12,000 GPU Particles | Q Wall Hook → W/E Mid-Flight • R Creep Ult | Passive Curse • W/Q1/E/R/Q2 Lockdown + Cute Idles |

> **Ready-to-share vertical 9:16 marketing videos (`1080×1920`, 30 FPS, with sound)** are stored in [`marketing/`](marketing/):
> [`HoloWhale_Viral_Short.mp4`](marketing/HoloWhale_Viral_Short.mp4) · [`HoloNautilus_Viral_Short.mp4`](marketing/HoloNautilus_Viral_Short.mp4) · [`HoloAmumu_Viral_Short.mp4`](marketing/HoloAmumu_Viral_Short.mp4)

---

## Character Groups & Visual Modes

### Group 1: Animals
- **Holographic Whale (Default — Mode A 2D & Mode B 3D)**:
  - **Mode A (2D Side-View)**: Right-facing anatomical whale swimming continuously across monitors with glowing spine, 16 ribs, animated flipper/flukes, and thousands of GPU-instanced cyan/turquoise particles.
  - **Mode B (3D Holographic)**: Procedural 3D lofted whale geometry with full 3D internal ribcage/skeleton and perspective camera turning smoothly toward and away from the viewer.
- **Chuồn Chuồn (Dragonfly)**: Iridescent cyan/sapphire/violet 4-wing crystal wireframe dragonfly with segmented abdomen, agile figure-8 hovers, high-speed darts with stardust trails, wing-flutter rests, and **water-skim tail dips** creating glowing concentric ripples.
- **Đom Đóm (Firefly)**: Warm golden-chartreuse lantern firefly with curved antennae, fluttering gossamer wings, rhythmic **bioluminescent flash pulse rings**, lazy figure-8 waltzes, and **3 companion winged firefly wisps** dancing around it.
- **Dế Mèn (Cricket)**: Spirited emerald-jade & neon gold armored cricket with sweeping antennae, Z-folded hind legs performing **crouch-and-launch high parabolic leaps**, brisk starlight scuttles, and joyful **wing-rub musical chirp serenades** emitting soundwave rings & floating `♪` notes.

### Group 2: LoL Characters
- **Nautilus (Titan of the Depths)**: Digital holographic diving helmet + anchor/chain; **Q → W + E mid-flight wall-hook combo**, open-screen W/E, **R (Depth Charge)** knocking up a spawned crimson minion creep, and starlight walk footsteps.
- **Amumu (The Sad Mummy)**: Emerald-mint bandage wireframe + golden sad eyes + floating Egyptian runes; full **W → Q1 → Auto (Passive: Cursed Touch) → E → R (Curse of the Sad Mummy) → Auto → Q2** lockdown combo on 3 spawned creeps + cute `SitSad`, `ExcitedHop`, and `Sulk` behaviors.
- **Miss Fortune (Bounty Hunter)**: Holographic tricorn captain's hat + plume, flowing crimson-rose hair ribbons, twin pistols *Shock & Awe*, **W (Strut)** golden speed aura, **Q (Double Up)** shot + critical ricochet burst, **E (Make It Rain)** sky bullet shower, and **R (Bullet Time)** sweeping laser-bullet cone across 3 creeps.
- **Samira (Desert Rose)**: Eyepatch + sweeping scarf + claymore sword & pistol, floating holographic **Style Rank (`E → D → C → B → A → S`)** medallion, **Q (Flair)**, **E (Wild Rush)** sword dash, **W (Blade Whirl)** 360° twin slash vortex, and **R (Inferno Trigger)** Style-S omnidirectional bullet cyclone.

---

## Screenshots

### Animals Group
| Character | Rendered Preview | Transparent / Companion View |
|---|---|---|
| **Whale — Mode A (2D)** | ![Mode A 2D Side-View](screenshots/holowhale_mode_a_2d_preview.png) | [holowhale_mode_a_2d_transparent.png](screenshots/holowhale_mode_a_2d_transparent.png) |
| **Whale — Mode B (3D)** | ![Mode B 3D Swimming](screenshots/holowhale_mode_b_3d_preview.png) | [holowhale_mode_b_3d_transparent.png](screenshots/holowhale_mode_b_3d_transparent.png) |
| **Chuồn Chuồn (Dragonfly) & Đom Đóm (Firefly)** | ![Chuon Chuon Dragonfly](screenshots/animal_dragonfly.png) | ![Dom Dom Firefly](screenshots/animal_firefly.png) |
| **Dế Mèn (Cricket — Musical Chirp)** | ![De Men Cricket](screenshots/animal_cricket.png) | High parabolic leaps + `♪` chirp serenade |

### LoL Characters Group
| Character | Rendered Preview | Secondary Action / Skill View |
|---|---|---|
| **Nautilus — Q → W + E & Walk Stars** | ![Nautilus Q W E Combo](screenshots/nautilus_q_hook.png) | ![Nautilus Walk Stars](screenshots/nautilus_walk_stars.png) |
| **Nautilus — R Depth Charge & E Riptide** | ![Nautilus R Depth Charge](screenshots/nautilus_r_depth_charge.png) | ![Nautilus E Riptide](screenshots/nautilus_e_riptide.png) |
| **Amumu — SitSad & Q Bandage Toss** | ![Amumu SitSad](screenshots/amumu_sit_sad.png) | ![Amumu Q Bandage Toss](screenshots/amumu_q_bandage.png) |
| **Amumu — W/E Tantrum & R Curse** | ![Amumu W E Tantrum](screenshots/amumu_w_e_tantrum.png) | ![Amumu R Curse](screenshots/amumu_r_curse.png) |
| **Miss Fortune (R Bullet Time) & Samira (S-Rank R)** | ![Miss Fortune Bullet Time](screenshots/lol_missfortune_r.png) | ![Samira Inferno Trigger](screenshots/lol_samira_r.png) |

### Modern Dark Settings UI (Zero External UI Frameworks)
![Modern Dark Settings UI](screenshots/settings_modern_ui.png)

---

## Architecture

```text
HoloWhale/
├── Cargo.toml
├── config.toml
├── README.md
├── BENCHMARK.md
├── assets/
│   ├── shaders/
│   │   ├── whale_mesh.wgsl      # Fresnel holographic shell & GPU body/fin undulation
│   │   ├── skeleton.wgsl        # Glowing cyan/blue-white spine, ribs & wireframe
│   │   ├── particles.wgsl       # GPU-instanced surface, wake trail & ambient particles
│   │   └── bloom.wgsl           # 9-tap tent downsample, Gaussian blur & premultiplied composite
│   └── whale/README.md
├── screenshots/
├── src/
│   ├── main.rs                  # CLI entry point, tracing setup, screenshot & benchmark runners
│   ├── lib.rs
│   ├── app.rs                   # Zero-busy-loop Win32 event loop (MsgWaitForMultipleObjectsEx)
│   ├── settings.rs              # config.toml serde persistence & native Win32 Settings window
│   ├── display.rs               # Multi-monitor detection, negative coords, mixed DPI, swim corridors
│   ├── window.rs                # DirectComposition + WS_EX_NOREDIRECTIONBITMAP transparent overlay
│   ├── tray.rs                  # Native Win32 system tray icon & context menu
│   ├── platform/windows.rs      # Per-Monitor V2 DPI, startup registry, fullscreen detection, telemetry
│   ├── animation/
│   │   ├── swimming.rs          # Mode A horizontal wrap & Mode B smooth 3D quaternion paths
│   │   └── physics.rs           # Deterministic PRNG & bioluminescent palette sampling
│   └── renderer/
│       ├── mod.rs               # wgpu DX12 + CompositionVisual PreMultiplied pipeline & HDR bloom
│       ├── shaders.rs           # WGSL pipeline creation
│       ├── camera.rs            # Orthographic (Mode A) & perspective (Mode B) cameras
│       ├── whale_2d.rs          # Mode A procedural whale mesh & skeleton
│       ├── whale_3d.rs          # Mode B procedural 3D whale mesh, 3D ribcage & wireframe
│       └── particles.rs         # Reusable GPU-instanced particle engine (Low / Medium / High)
└── tests/
    └── integration_tests.rs
```

### Windows Transparency Implementation Notes
Standard HWND-backed DXGI swapchains force `DXGI_ALPHA_MODE_IGNORE` (opaque). HoloWhale achieves true hardware-accelerated per-pixel alpha on Windows 10/11 by:
1. Enabling `DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2` before window creation.
2. Creating a borderless `WS_POPUP` window with `WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE` (plus `WS_EX_TOPMOST` and `WS_EX_LAYERED | WS_EX_TRANSPARENT` when enabled).
3. Disabling Windows 11 rounded corners via `DWMWA_WINDOW_CORNER_PREFERENCE` (`DWMWCP_DONOTROUND`) to prevent 1px edge artifacts.
4. Attaching a DirectComposition `IDCompositionVisual` to the window and passing it to `wgpu` DX12 via `SurfaceTargetUnsafe::CompositionVisual` with `CompositeAlphaMode::PreMultiplied`.
5. Outputting strict premultiplied sRGB (`rgb <= alpha`, empty pixels `(0, 0, 0, 0)`) from the composite shader.

---

## Requirements & Build Instructions

### Prerequisites
- Windows 10 (1903+) or Windows 11 with a DirectX 12 compatible GPU.
- Rust stable toolchain (`x86_64-pc-windows-msvc`) and Visual Studio C++ Build Tools.

### Build & Test
```powershell
cd d:\working\Scripts\HoloWhale

# Run unit and integration tests
cargo test

# Build optimized release executable
cargo build --release
```

The standalone executable is produced at:
```text
target\release\HoloWhale.exe
```

---

## Installation & Usage

1. Copy `target\release\HoloWhale.exe` and `config.toml` into any folder (for example, `C:\Tools\HoloWhale\`).
2. Run `HoloWhale.exe`.
3. Right-click the cyan whale icon in the Windows system tray to:
   - **Hide / Show Overlay** (suspends rendering completely when hidden)
   - **Pause / Resume Animation** (0.00% CPU while paused)
   - Switch character via categorized submenus: **Animals** (`Whale`, `Chuồn Chuồn`, `Đom Đóm`, `Dế Mèn`) and **LoL Characters** (`Nautilus`, `Amumu`, `Miss Fortune`, `Samira`)
   - Switch between **Mode A: 2D Side-View** and **Mode B: 3D Swimming**
   - Pick active **Monitors** (`All Monitors`, toggle Monitor 1 / 2 / 3 / ..., or quick `Only Monitor N`)
   - Toggle **Click-Through** and **Always on Top**
   - Open the **Modern Dark Settings...** window (category tabs, draggable sliders, toggle switches, and click-to-capture **Global Hotkeys**)
   - Open **Help / Quick Guide (v1.4.0)...** or **Open GitHub (Demos & Updates)** directly in your browser
   - **Exit HoloWhale**

### Global Hotkeys (Customizable in Settings or `config.toml`)
| Default Shortcut | Action | `config.toml` Key |
|---|---|---|
| **`Ctrl+Shift+E`** | Toggle Hide / Show Overlay | `hotkey_toggle_hide` |
| **`Ctrl+Shift+1`** | Switch to Holographic Whale | `hotkey_char_whale` |
| **`Ctrl+Shift+2`** | Switch to Nautilus | `hotkey_char_nautilus` |
| **`Ctrl+Shift+3`** | Switch to Amumu | `hotkey_char_amumu` |

> Assign any `Ctrl` / `Shift` / `Alt` / `Win` + key combo (letters, digits, `F1`–`F12`, etc.) in **Settings → Global Hotkeys**, or leave blank / set `"None"` to disable a binding.

### Command-Line Options
```text
HoloWhale.exe [OPTIONS]
  --character <whale|dragonfly|firefly|cricket|nautilus|amumu|missfortune|samira>
  --mode <a|b>                  Start in Mode A (2D side-view) or Mode B (3D swimming)
  --monitors <spec>       Monitor selection: all, 1, 2, 3, 1,2, 2,3, 1,3, 1,2,3, or device names
  --config <path>         Path to config.toml
  --duration <seconds>    Run live overlay for N seconds then exit cleanly
  --screenshot <dir>      Render Mode A and Mode B PNGs into <dir>
  --benchmark <seconds>   Run live DirectComposition DX12 benchmark suite
  -h, --help              Show help
```

---

## Configuration Examples (`config.toml`)

### Default Dual-Monitor Balanced Setup
```toml
animation_mode = "ModeA"
animation_speed = 5
whale_scale = 100
particle_density = "Medium"
glow_intensity = 75
frame_rate = 30
monitor_selection = "All"
always_on_top = true
click_through = true
start_with_windows = false
pause_on_fullscreen = true
hotkey_toggle_hide = "Ctrl+Shift+E"
hotkey_char_whale = "Ctrl+Shift+1"
hotkey_char_nautilus = "Ctrl+Shift+2"
hotkey_char_amumu = "Ctrl+Shift+3"
```

### High-Visual 3D Showcase (60 FPS, High Density)
```toml
animation_mode = "ModeB"
animation_speed = 6
whale_scale = 115
particle_density = "High"
glow_intensity = 85
frame_rate = 60
monitor_selection = "All"
always_on_top = true
click_through = true
start_with_windows = true
pause_on_fullscreen = true
```

### Specific Monitors (1, 2, 3, or Any Combination)
```toml
# Single monitor
monitor_selection = "1"

# Adjacent pair on a 3-monitor desk (Monitor 1 + Monitor 2 only)
monitor_selection = "1,2"

# Non-adjacent pair (Monitor 1 + Monitor 3, leaving Monitor 2 untouched)
monitor_selection = "1,3"

# All 3 monitors explicitly (or use "All")
monitor_selection = "1,2,3"
```

---

## Troubleshooting

- **Overlay does not appear or appears frozen after plugging in a monitor**:
  HoloWhale listens for `WM_DISPLAYCHANGE` and `WM_DPICHANGED` to automatically re-enumerate displays and resize the DirectComposition swapchain. If your graphics driver resets monitors silently, open **Tray → Settings → Apply & Save** to force a layout refresh.
- **Whale pauses while a regular app is open**:
  Borderless fullscreen apps (such as fullscreen browser videos or borderless-windowed games) trigger `pause_on_fullscreen = true`. Disable this option in Settings or `config.toml` if you want the whale to remain active over borderless fullscreen windows.
- **Cannot click through the overlay**:
  Verify **Tray → Click-Through** is checked (`click_through = true`). Note that elevated (Administrator) windows ignore non-elevated overlays automatically, while standard apps receive clicks transparently.
- **High GPU/RAM on ultra-wide dual-4K/5K monitors**:
  Keep `frame_rate = 30` and `particle_density = "Low"` or `"Medium"`, or restrict `monitor_selection` to a single display. See [BENCHMARK.md](BENCHMARK.md) for measured resource profiles.
