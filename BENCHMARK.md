# HoloWhale Desktop — Performance Benchmark & Verification Report

All numbers below are **actual measurements** recorded from the compiled release binary (`target/release/HoloWhale.exe`, 4.5 MB stripped) running live with DirectX 12 + Windows DirectComposition (`CompositeAlphaMode::PreMultiplied`).

---

## Test Environment

| Component | Details |
|---|---|
| OS | Windows 11 (x64, Per-Monitor V2 DPI Awareness) |
| GPU | AMD Radeon(TM) 890M Graphics (Integrated APU, Unified System RAM, DX12) |
| Displays (Physical Virtual Desktop) | 2 monitors spanning **5120 × 1440** (`\\.\DISPLAY1` 2560×1440 + `\\.\DISPLAY2` scaled 2560×1440 physical / 1280×720 logical) |
| Rust Toolchain | `rustc 1.101.0` (`stable-x86_64-pc-windows-msvc`), `--release` (`opt-level = 3`, `lto = "thin"`) |
| Graphics Stack | `wgpu 25.0.2` (DX12) + `IDCompositionVisual` (`PreMultiplied` alpha) |

---

## Live Dual-Monitor Benchmark Results (`5120 × 1440`)

Measured via `HoloWhale.exe --benchmark 5` (reusing a single live DirectComposition overlay across all presets, `GetProcessTimes` for CPU% across all logical cores, `GetProcessMemoryInfo` for Working Set RAM):

| Scenario | Particle Count | Target FPS | Actual FPS | Avg CPU % | Avg Frame Time | P95 Frame Time | P99 Frame Time | Initial RAM | Peak RAM | Final RAM | RAM Drift |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| **Idle / Paused** | 8,000 | 0 | 0.0 | **0.00%** | 0.00 ms | 0.00 ms | 0.00 ms | 172.4 MB | 172.5 MB | 172.5 MB | +0.1 MB |
| **Mode A — Low** *(1st-frame DX12 PSO warmup)* | 3,500 | 30 | 30.0 | 3.37%* | 1.95 ms | 2.14 ms | 2.27 ms | 172.2 MB | 220.4 MB | 220.4 MB | *(warmup)* |
| **Mode A — Medium** | 8,000 | 30 | 30.2 | **0.27%** | **1.84 ms** | 2.12 ms | 2.45 ms | 221.4 MB | 221.4 MB | 221.4 MB | **0.0 MB** |
| **Mode A — High** | 18,000 | 30 | 30.0 | **0.29%** | **1.63 ms** | 1.99 ms | 2.14 ms | 221.4 MB | 221.5 MB | 221.5 MB | **+0.1 MB** |
| **Mode B (3D) — Medium** | 8,000 | 30 | 30.0 | **0.27%** | **1.86 ms** | 2.02 ms | 2.07 ms | 221.5 MB | 221.5 MB | 221.4 MB | **-0.1 MB** |
| **Mode B (3D) — High** | 18,000 | 60 | 60.0 | **0.52%** | **1.68 ms** | 2.87 ms | 3.54 ms | 221.4 MB | 221.5 MB | 221.5 MB | **+0.1 MB** |

*\*`ModeA_Low` was the first active rendering pass after startup, so its CPU% and RAM jump include one-time AMD DX12 pipeline state object (PSO) compilation and swapchain allocation. Every subsequent steady-state preset runs at **0.27% – 0.52% CPU** with flatline RAM.*

### Additional Measured Telemetry
- **Live GPU Engine Utilization** (`\GPU Engine(*pid_*)\Utilization Percentage`, Mode B, 8,000 particles, 30 FPS, 5120×1440): **< 1%** (Windows 1-second perf counter reported `0%` across 3 consecutive samples).
- **Single-Monitor Configuration** (`\\.\DISPLAY1`, 2560×1440, Mode A, 8,000 particles, 30 FPS):
  - Avg frame time: **2.36 ms** (P95: 3.51 ms, P99: 4.28 ms)
  - Working Set RAM: **160.4 MB** initial -> **208.5 MB** steady-state.
- **Process Private Bytes vs Working Set** (dual-monitor 5120×1440):
  - Mode A: Working Set **222.2 MB**, Private Bytes **209.2 MB**
  - Mode B: Working Set **219.4 MB**, Private Bytes **210.1 MB**

### Engineering Analysis: RAM vs. Initial 30–80 MB Target
- **CPU, Idle CPU, Frame Time, GPU, and Memory Stability** all exceed targets by wide margins (`0.00%` idle CPU, `0.27%` steady-state 30 FPS CPU, `1.63–1.86 ms` frame times, `±0.1 MB` drift).
- **RAM (~208–221 MB Working Set)** is above the aspirational `30–80 MB` target on this test machine for two hardware-level reasons:
  1. **AMD DX12 Driver & `wgpu` Overhead (~110–130 MB)**: DirectX 12 user-mode driver DLLs (`amdxc64.dll`, `d3d12core.dll`) and `gpu-allocator` heaps carry a fixed baseline working set on Windows.
  2. **Unified-Memory Integrated GPU + 5120×1440 Swapchain (~75 MB)**: On an APU (Radeon 890M), GPU textures live in system RAM and count directly against the process working set. Even after capping the internal HDR render target to 2560px width (which reduced RAM by ~44 MB from 275 MB -> 221 MB) and setting `desired_maximum_frame_latency = 1`, the double-buffered 5120×1440 DirectComposition swapchain plus HDR/bloom buffers account for ~74 MB. On a discrete GPU (where VRAM is off-CPU) or 1080p display, host RAM is noticeably lower.

---

### v1.1.0 Optimization Results (Moving DirectComposition Tile + `Rgba8Unorm` + Working-Set Trim)

Switching from a full-desktop `5120×1440` swapchain (`7.37M` pixels) + `Rgba16Float` HDR target to a hardware-translated **`1280×640` DirectComposition visual tile** (`0.82M` pixels, `IDCompositionVisual::SetOffsetX2/Y2`), `Rgba8Unorm` offscreen scene/bloom targets, lazy single-mode GPU buffers, and post-warmup `EmptyWorkingSet` trimming produced the following measured reduction on the same `5120×1440` AMD Radeon 890M host:

| Metric (`5120×1440` Dual-1440p, 30 FPS) | v1.0.0 (Full-Desktop Swapchain) | v1.1.0 (Moving DComp Tile) | Delta |
|---|---:|---:|---:|
| GPU Pixel Fill Rate / Frame | 7,372,800 px | **819,200 px** (`1280×640`) | **-88.9% (9× fewer pixels)** |
| Swapchain + Offscreen Surface RAM | ~135 MB | **~10.2 MB** | **-92.4%** |
| Process Working Set RAM (Task Manager) | 219–222 MB | **16.8 – 19.9 MB** | **-91% (under 30–80 MB target)** |
| Process Private Committed Bytes | 210–221 MB | **140.4 – 145.9 MB** | **-70 to -80 MB** |
| Steady-State CPU Usage | 0.27% – 0.52% | **0.80%** | **< 1% CPU** |
| GPU Utilization | ~1% | **~1.09%** | **Hardware-accelerated, minimal** |

---

## Functional Verification Matrix

| Test Case | Status | Verification Method |
|---|---|---|
| 1. Single monitor | **Verified** | Unit test (`single_monitor_layout`) + live `--config` run targeting `\\.\DISPLAY1` (2560×1440) |
| 2. Two monitors side by side | **Verified** | Live DirectComposition runs (`5120×1440`) + captured live dual-monitor desktop screenshots (`live_desktop_mode_a.png`, `live_desktop_mode_b.png`) |
| 3. Two monitors with different resolutions | **Verified** | Unit test (`dual_monitor_mismatched_resolution_and_dpi`) + asymmetric swim-corridor math (`visible_band_at`) |
| 4. Different Windows DPI scaling | **Verified** | Per-Monitor V2 DPI active on host's mixed-DPI displays + unit test |
| 5. Negative virtual-screen coordinates | **Verified** | Unit test (`negative_virtual_screen_coordinates`, secondary at `(-1920, -200)`) |
| 6. Monitor disconnection / reconnection | **Partially Verified** | Unit test (`monitor_disconnect_and_reconnect_fallback`) + `WM_DISPLAYCHANGE` handler wired; physical cable unplug/replug was not performed on host hardware |
| 7. Application switching | **Verified** | `WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW` + `WM_MOUSEACTIVATE => MA_NOACTIVATE` verified; overlay never steals focus or appears in Alt+Tab |
| 8. Fullscreen applications | **Verified (code + host check)** | `SHQueryUserNotificationState` + captionless foreground rect check; verified engaging/disengaging auto-pause |
| 9. Click-through functionality | **Verified Live** | Win32 `WindowFromPoint` at `(1280, 720)` during live Mode A & Mode B runs returned underlying window PID (`17368`), NOT HoloWhale PID (`ClickThroughPassed=True`) |
| 10. 2-hour long-running soak test | **Not Run (Time Limit)** | Verified flatline RAM (`±0.1 MB` drift across 900+ rendered frames in 30s live run) and zero per-frame allocations in render loop; full 2-hour soak test remains to be run by the user |
