//! GPU-accelerated `wgpu` DX12 renderer composited via Windows DirectComposition
//! with true per-pixel premultiplied alpha transparency and HDR Gaussian bloom.

pub mod amumu;
pub mod camera;
pub mod creatures;
pub mod lol_adc;
pub mod nautilus;
pub mod particles;
pub mod shaders;
pub mod whale_2d;
pub mod whale_3d;

use std::ffi::c_void;
use std::path::Path;

use bytemuck::{Pod, Zeroable};
use tracing::{info, warn};
use wgpu::util::{BufferInitDescriptor, DeviceExt};
use wgpu::{
    AddressMode, Backends, BindGroup, BindGroupDescriptor, BindGroupEntry, BindingResource,
    Buffer, BufferDescriptor, BufferUsages, Color, CommandEncoderDescriptor, CompositeAlphaMode,
    Device, DeviceDescriptor, Extent3d, Features, FilterMode, IndexFormat, Instance, Limits,
    LoadOp, MapMode, Operations, Origin3d, PollType, PowerPreference, PresentMode, Queue,
    RenderPassColorAttachment, RenderPassDescriptor, RequestAdapterOptions, Sampler,
    SamplerDescriptor, StoreOp, Surface, SurfaceConfiguration, SurfaceError, SurfaceTargetUnsafe,
    TexelCopyBufferInfo, TexelCopyBufferLayout, TexelCopyTextureInfo, Texture, TextureAspect,
    TextureDescriptor, TextureDimension, TextureFormat, TextureUsages, TextureView,
    TextureViewDescriptor,
};

use crate::animation::amumu::AmumuPose;
use crate::animation::creatures::CreaturePose;
use crate::animation::lol_adc::AdcPose;
use crate::animation::nautilus::NautilusPose;
use crate::animation::swimming::WhalePose;
use crate::renderer::camera::build_camera;
use crate::renderer::nautilus::{NautilusMeshBuilder, NautilusVertex};
use crate::renderer::particles::{
    build_particles_2d, build_particles_3d, PARTICLE_QUAD_INDICES, PARTICLE_QUAD_VERTICES,
};
use crate::renderer::shaders::{Pipelines, HDR_FORMAT};
use crate::renderer::whale_2d::build_whale_2d;
use crate::renderer::whale_3d::build_whale_3d;
use crate::settings::{AnimationMode, ParticleDensity, Settings};

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct FrameUniforms {
    view_proj: [[f32; 4]; 4],
    model: [[f32; 4]; 4],
    camera_pos: [f32; 4],
    forward_dir: [f32; 4],
    anim: [f32; 4],
    params: [f32; 4],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct BloomParams {
    info: [f32; 4],
    tile_rect: [f32; 4],
    rects: [[f32; 4]; 4],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct NautilusUniforms {
    view_proj: [[f32; 4]; 4],
    params: [f32; 4],
}

const NAUT_MAX_VERTS: usize = 8_192;
const NAUT_MAX_INDICES: usize = 24_576;

struct GpuWhaleBuffers {
    mesh_vb: Buffer,
    mesh_ib: Buffer,
    mesh_index_count: u32,
    skel_vb: Buffer,
    skel_vertex_count: u32,
    quad_vb: Buffer,
    quad_ib: Buffer,
    particles_buf: Buffer,
    particles_count: u32,
}

impl GpuWhaleBuffers {
    fn create(device: &Device, mode: AnimationMode, density: ParticleDensity) -> Self {
        let (label, geom) = match mode {
            AnimationMode::ModeA => ("Whale2D", build_whale_2d()),
            AnimationMode::ModeB => ("Whale3D", build_whale_3d()),
        };
        let mesh_vb = device.create_buffer_init(&BufferInitDescriptor {
            label: Some(&format!("{label} Mesh VB")),
            contents: bytemuck::cast_slice(&geom.mesh_vertices),
            usage: BufferUsages::VERTEX,
        });
        let mesh_ib = device.create_buffer_init(&BufferInitDescriptor {
            label: Some(&format!("{label} Mesh IB")),
            contents: bytemuck::cast_slice(&geom.mesh_indices),
            usage: BufferUsages::INDEX,
        });
        let skel_vb = device.create_buffer_init(&BufferInitDescriptor {
            label: Some(&format!("{label} Skeleton VB")),
            contents: bytemuck::cast_slice(&geom.skeleton_vertices),
            usage: BufferUsages::VERTEX,
        });
        let quad_vb = device.create_buffer_init(&BufferInitDescriptor {
            label: Some("Particle Quad VB"),
            contents: bytemuck::cast_slice(&PARTICLE_QUAD_VERTICES),
            usage: BufferUsages::VERTEX,
        });
        let quad_ib = device.create_buffer_init(&BufferInitDescriptor {
            label: Some("Particle Quad IB"),
            contents: bytemuck::cast_slice(&PARTICLE_QUAD_INDICES),
            usage: BufferUsages::INDEX,
        });
        let (particles_buf, particles_count) = upload_mode_particles(device, mode, density);
        Self {
            mesh_vb,
            mesh_ib,
            mesh_index_count: geom.mesh_indices.len() as u32,
            skel_vb,
            skel_vertex_count: geom.skeleton_vertices.len() as u32,
            quad_vb,
            quad_ib,
            particles_buf,
            particles_count,
        }
    }
}

/// Lazily allocated GPU/CPU geometry buffers shared by Nautilus and Amumu.
/// Dropped automatically when switching back to Whale to keep VRAM & RAM minimal.
struct HologramGpuBuffers {
    solid_vb: Buffer,
    solid_ib: Buffer,
    lines_vb: Buffer,
    vfx_vb: Buffer,
    vfx_ib: Buffer,
    builder: NautilusMeshBuilder,
}

impl HologramGpuBuffers {
    fn create(device: &Device) -> Self {
        let vb_bytes = (NAUT_MAX_VERTS * std::mem::size_of::<NautilusVertex>()) as u64;
        let ib_bytes = (NAUT_MAX_INDICES * std::mem::size_of::<u32>()) as u64;
        Self {
            solid_vb: device.create_buffer(&BufferDescriptor {
                label: Some("Hologram Solid VB"),
                size: vb_bytes,
                usage: BufferUsages::VERTEX | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            solid_ib: device.create_buffer(&BufferDescriptor {
                label: Some("Hologram Solid IB"),
                size: ib_bytes,
                usage: BufferUsages::INDEX | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            lines_vb: device.create_buffer(&BufferDescriptor {
                label: Some("Hologram Lines VB"),
                size: vb_bytes,
                usage: BufferUsages::VERTEX | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            vfx_vb: device.create_buffer(&BufferDescriptor {
                label: Some("Hologram VFX VB"),
                size: vb_bytes,
                usage: BufferUsages::VERTEX | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            vfx_ib: device.create_buffer(&BufferDescriptor {
                label: Some("Hologram VFX IB"),
                size: ib_bytes,
                usage: BufferUsages::INDEX | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            builder: NautilusMeshBuilder::new(),
        }
    }
}

struct OffscreenTargets {
    _hdr_tex: Texture,
    hdr_view: TextureView,
    _bloom_a_tex: Texture,
    bloom_a_view: TextureView,
    _bloom_b_tex: Texture,
    bloom_b_view: TextureView,
    downsample_bg: BindGroup,
    blur_h_bg: BindGroup,
    blur_v_bg: BindGroup,
    composite_scene_bg: BindGroup,
    composite_bloom_bg: BindGroup,
    _downsample_ubuf: Buffer,
    _blur_h_ubuf: Buffer,
    _blur_v_ubuf: Buffer,
    composite_ubuf: Buffer,
}

/// Hardware-accelerated `wgpu` renderer with pre-allocated GPU buffers and
/// zero per-frame heap allocations.
pub struct Renderer {
    device: Device,
    queue: Queue,
    surface: Option<Surface<'static>>,
    surface_config: SurfaceConfiguration,
    pipelines: Pipelines,
    sampler: Sampler,
    frame_ubuf: Buffer,
    frame_bg: BindGroup,
    naut_ubuf: Buffer,
    naut_bg: BindGroup,
    hologram: Option<HologramGpuBuffers>,
    active_mode: AnimationMode,
    whale: Option<GpuWhaleBuffers>,
    current_density: ParticleDensity,
    active_rects: [[f32; 4]; 4],
    active_rect_count: u32,
    targets: OffscreenTargets,
}

impl Renderer {
    /// Initialize `wgpu` DX12 renderer bound to a DirectComposition visual.
    ///
    /// # Safety
    /// `dcomp_visual_ptr` must be a valid `IDCompositionVisual*` whose owning
    /// `OverlayWindow` outlives this `Renderer`.
    pub unsafe fn new_for_visual(
        dcomp_visual_ptr: *mut c_void,
        width: u32,
        height: u32,
        mode: AnimationMode,
        density: ParticleDensity,
    ) -> Result<Self, String> {
        let instance = Instance::new(&wgpu::InstanceDescriptor {
            backends: Backends::DX12,
            flags: if cfg!(debug_assertions) {
                wgpu::InstanceFlags::default()
            } else {
                wgpu::InstanceFlags::empty()
            },
            ..Default::default()
        });

        let surface = instance
            .create_surface_unsafe(SurfaceTargetUnsafe::CompositionVisual(dcomp_visual_ptr))
            .map_err(|e| format!("create_surface_unsafe(CompositionVisual) failed: {e}"))?;

        Self::init_internal(instance, Some(surface), width, height, mode, density)
    }

    /// Initialize an offscreen-only `wgpu` DX12 renderer (used for headless
    /// automated verification and deterministic screenshot capture).
    pub fn new_headless(
        width: u32,
        height: u32,
        mode: AnimationMode,
        density: ParticleDensity,
    ) -> Result<Self, String> {
        let instance = Instance::new(&wgpu::InstanceDescriptor {
            backends: Backends::DX12,
            flags: if cfg!(debug_assertions) {
                wgpu::InstanceFlags::default()
            } else {
                wgpu::InstanceFlags::empty()
            },
            ..Default::default()
        });
        Self::init_internal(instance, None, width, height, mode, density)
    }

    fn init_internal(
        instance: Instance,
        surface: Option<Surface<'static>>,
        width: u32,
        height: u32,
        mode: AnimationMode,
        density: ParticleDensity,
    ) -> Result<Self, String> {
        let width = width.max(1);
        let height = height.max(1);

        let adapter = pollster::block_on(instance.request_adapter(&RequestAdapterOptions {
            power_preference: PowerPreference::LowPower,
            compatible_surface: surface.as_ref(),
            force_fallback_adapter: false,
        }))
        .map_err(|e| format!("No DX12-capable GPU adapter found: {e}"))?;

        let adapter_info = adapter.get_info();
        info!(
            "Using GPU adapter: {} ({:?}, {:?})",
            adapter_info.name, adapter_info.device_type, adapter_info.backend
        );

        let (device, queue) = pollster::block_on(adapter.request_device(&DeviceDescriptor {
            label: Some("HoloWhale DX12 Device"),
            required_features: Features::empty(),
            required_limits: Limits::default(),
            memory_hints: wgpu::MemoryHints::MemoryUsage,
            trace: wgpu::Trace::Off,
        }))
        .map_err(|e| format!("request_device failed: {e}"))?;

        let (format, alpha_mode) = if let Some(ref surf) = surface {
            let caps = surf.get_capabilities(&adapter);
            let fmt = if caps.formats.contains(&TextureFormat::Bgra8Unorm) {
                TextureFormat::Bgra8Unorm
            } else {
                caps.formats[0]
            };
            let alpha = if caps.alpha_modes.contains(&CompositeAlphaMode::PreMultiplied) {
                CompositeAlphaMode::PreMultiplied
            } else {
                warn!(
                    "Surface did not report PreMultiplied alpha (modes: {:?}); falling back",
                    caps.alpha_modes
                );
                caps.alpha_modes[0]
            };
            (fmt, alpha)
        } else {
            (TextureFormat::Rgba8Unorm, CompositeAlphaMode::PreMultiplied)
        };

        let surface_config = SurfaceConfiguration {
            usage: TextureUsages::RENDER_ATTACHMENT,
            format,
            width,
            height,
            present_mode: PresentMode::Fifo,
            desired_maximum_frame_latency: 1,
            alpha_mode,
            view_formats: vec![],
        };

        if let Some(ref surf) = surface {
            surf.configure(&device, &surface_config);
        }

        let pipelines = Pipelines::create(&device, format);
        let sampler = device.create_sampler(&SamplerDescriptor {
            label: Some("Linear Clamp Sampler"),
            address_mode_u: AddressMode::ClampToEdge,
            address_mode_v: AddressMode::ClampToEdge,
            address_mode_w: AddressMode::ClampToEdge,
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            mipmap_filter: FilterMode::Linear,
            ..Default::default()
        });

        let frame_ubuf = device.create_buffer(&BufferDescriptor {
            label: Some("FrameUniforms"),
            size: std::mem::size_of::<FrameUniforms>() as u64,
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let frame_bg = device.create_bind_group(&BindGroupDescriptor {
            label: Some("FrameUniforms BG"),
            layout: &pipelines.frame_bgl,
            entries: &[BindGroupEntry {
                binding: 0,
                resource: frame_ubuf.as_entire_binding(),
            }],
        });

        let naut_ubuf = device.create_buffer(&BufferDescriptor {
            label: Some("NautilusUniforms"),
            size: std::mem::size_of::<NautilusUniforms>() as u64,
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let naut_bg = device.create_bind_group(&BindGroupDescriptor {
            label: Some("NautilusUniforms BG"),
            layout: &pipelines.nautilus_bgl,
            entries: &[BindGroupEntry {
                binding: 0,
                resource: naut_ubuf.as_entire_binding(),
            }],
        });

        // Mutually exclusive lazy GPU buffers: allocate only the active character's buffers!
        let targets = create_offscreen_targets(&device, &pipelines, &sampler, width, height);

        info!(
            "Renderer ready: tile={}x{} format={:?} alpha={:?} mode={:?} particles={}",
            width,
            height,
            format,
            alpha_mode,
            mode,
            density.particle_count()
        );

        Ok(Self {
            device,
            queue,
            surface,
            surface_config,
            pipelines,
            sampler,
            frame_ubuf,
            frame_bg,
            naut_ubuf,
            naut_bg,
            hologram: None,
            active_mode: mode,
            whale: None,
            current_density: density,
            active_rects: [[0.0; 4]; 4],
            active_rect_count: 0,
            targets,
        })
    }

    /// Supply normalized `[u0, v0, u1, v1]` selected monitor rects so unselected
    /// middle displays remain 100% transparent in non-adjacent multi-monitor subsets.
    pub fn set_active_monitor_rects(&mut self, rects: [[f32; 4]; 4], count: u32) {
        self.active_rects = rects;
        self.active_rect_count = count.min(4);
    }

    pub fn size(&self) -> (u32, u32) {
        (self.surface_config.width, self.surface_config.height)
    }

    /// Resize swapchain and offscreen HDR/bloom targets on monitor hot-plug or
    /// selection change.
    pub fn resize(&mut self, width: u32, height: u32) {
        let width = width.max(1);
        let height = height.max(1);
        if self.surface_config.width == width && self.surface_config.height == height {
            return;
        }
        self.surface_config.width = width;
        self.surface_config.height = height;
        if let Some(ref surf) = self.surface {
            surf.configure(&self.device, &self.surface_config);
        }
        self.targets = create_offscreen_targets(
            &self.device,
            &self.pipelines,
            &self.sampler,
            width,
            height,
        );
        info!("Renderer resized to {}x{}", width, height);
    }

    /// Update GPU geometry/particle buffers lazily when mode or particle preset changes.
    pub fn set_mode_and_density(&mut self, mode: AnimationMode, density: ParticleDensity) {
        let mode_changed = self.active_mode != mode;
        let density_changed = self.current_density != density;
        if mode_changed || density_changed {
            self.active_mode = mode;
            self.current_density = density;
            if self.whale.is_some() {
                self.whale = Some(GpuWhaleBuffers::create(&self.device, mode, density));
                info!(
                    "Updated Whale GPU buffers: mode={:?} particles={}",
                    mode,
                    density.particle_count()
                );
            }
        }
    }

    /// Render one live frame to the DirectComposition swapchain.
    pub fn render_frame(&mut self, pose: &WhalePose, settings: &Settings) -> Result<(), String> {
        let Some(ref surface) = self.surface else {
            return Ok(());
        };

        let frame = match surface.get_current_texture() {
            Ok(f) => f,
            Err(SurfaceError::Lost | SurfaceError::Outdated) => {
                surface.configure(&self.device, &self.surface_config);
                return Ok(());
            }
            Err(SurfaceError::Timeout) => return Ok(()),
            Err(e) => return Err(format!("get_current_texture failed: {e}")),
        };

        let view = frame
            .texture
            .create_view(&TextureViewDescriptor::default());
        self.encode_and_submit(pose, settings, &view);
        frame.present();
        Ok(())
    }

    /// Render one live Nautilus frame (3D armor + anchor/chain + creep + Q/W/E/R VFX)
    /// to the DirectComposition swapchain.
    pub fn render_nautilus_frame(
        &mut self,
        pose: &NautilusPose,
        settings: &Settings,
    ) -> Result<(), String> {
        let Some(ref surface) = self.surface else {
            return Ok(());
        };
        let frame = match surface.get_current_texture() {
            Ok(f) => f,
            Err(SurfaceError::Lost | SurfaceError::Outdated) => {
                surface.configure(&self.device, &self.surface_config);
                return Ok(());
            }
            Err(SurfaceError::Timeout) => return Ok(()),
            Err(e) => return Err(format!("get_current_texture failed: {e}")),
        };
        let view = frame
            .texture
            .create_view(&TextureViewDescriptor::default());
        self.encode_nautilus_and_submit(pose, settings, &view);
        frame.present();
        Ok(())
    }

    /// Render a single Nautilus frame to a PNG file (for visual verification & screenshots).
    pub fn render_nautilus_to_png(
        &mut self,
        pose: &NautilusPose,
        settings: &Settings,
        path: &Path,
        dark_backdrop: bool,
    ) -> Result<(), String> {
        let w = self.surface_config.width;
        let h = self.surface_config.height;
        let out_tex = self.device.create_texture(&TextureDescriptor {
            label: Some("Nautilus Screenshot Output"),
            size: Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: self.surface_config.format,
            usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let out_view = out_tex.create_view(&TextureViewDescriptor::default());
        self.encode_nautilus_and_submit(pose, settings, &out_view);
        self.readback_texture_to_png(&out_tex, w, h, path, dark_backdrop)
    }

    /// Render one live Amumu frame (digital holographic mummy + creeps + Passive/Q/W/E/R VFX)
    /// reusing the shared holographic character GPU buffers and pipelines.
    pub fn render_amumu_frame(
        &mut self,
        pose: &AmumuPose,
        settings: &Settings,
    ) -> Result<(), String> {
        let Some(ref surface) = self.surface else {
            return Ok(());
        };
        let frame = match surface.get_current_texture() {
            Ok(f) => f,
            Err(SurfaceError::Lost | SurfaceError::Outdated) => {
                surface.configure(&self.device, &self.surface_config);
                return Ok(());
            }
            Err(SurfaceError::Timeout) => return Ok(()),
            Err(e) => return Err(format!("get_current_texture failed: {e}")),
        };
        let view = frame
            .texture
            .create_view(&TextureViewDescriptor::default());
        self.encode_amumu_and_submit(pose, settings, &view);
        frame.present();
        Ok(())
    }

    /// Render a single Amumu frame to a PNG file (for visual verification & screenshots).
    pub fn render_amumu_to_png(
        &mut self,
        pose: &AmumuPose,
        settings: &Settings,
        path: &Path,
        dark_backdrop: bool,
    ) -> Result<(), String> {
        let w = self.surface_config.width;
        let h = self.surface_config.height;
        let out_tex = self.device.create_texture(&TextureDescriptor {
            label: Some("Amumu Screenshot Output"),
            size: Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: self.surface_config.format,
            usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let out_view = out_tex.create_view(&TextureViewDescriptor::default());
        self.encode_amumu_and_submit(pose, settings, &out_view);
        self.readback_texture_to_png(&out_tex, w, h, path, dark_backdrop)
    }

    /// Render one live Animal creature frame (Dragonfly / Firefly / Cricket).
    pub fn render_creature_frame(
        &mut self,
        pose: &CreaturePose,
        settings: &Settings,
    ) -> Result<(), String> {
        let Some(ref surface) = self.surface else {
            return Ok(());
        };
        let frame = match surface.get_current_texture() {
            Ok(f) => f,
            Err(SurfaceError::Lost | SurfaceError::Outdated) => {
                surface.configure(&self.device, &self.surface_config);
                return Ok(());
            }
            Err(SurfaceError::Timeout) => return Ok(()),
            Err(e) => return Err(format!("get_current_texture failed: {e}")),
        };
        let view = frame
            .texture
            .create_view(&TextureViewDescriptor::default());
        self.encode_creature_and_submit(pose, settings, &view);
        frame.present();
        Ok(())
    }

    pub fn render_creature_to_png(
        &mut self,
        pose: &CreaturePose,
        settings: &Settings,
        path: &Path,
        dark_backdrop: bool,
    ) -> Result<(), String> {
        let w = self.surface_config.width;
        let h = self.surface_config.height;
        let out_tex = self.make_copy_target(w, h);
        let out_view = out_tex.create_view(&TextureViewDescriptor::default());
        self.encode_creature_and_submit(pose, settings, &out_view);
        self.readback_texture_to_png(&out_tex, w, h, path, dark_backdrop)
    }

    /// Render one live LoL ADC frame (Miss Fortune / Samira).
    pub fn render_adc_frame(
        &mut self,
        pose: &AdcPose,
        settings: &Settings,
    ) -> Result<(), String> {
        let Some(ref surface) = self.surface else {
            return Ok(());
        };
        let frame = match surface.get_current_texture() {
            Ok(f) => f,
            Err(SurfaceError::Lost | SurfaceError::Outdated) => {
                surface.configure(&self.device, &self.surface_config);
                return Ok(());
            }
            Err(SurfaceError::Timeout) => return Ok(()),
            Err(e) => return Err(format!("get_current_texture failed: {e}")),
        };
        let view = frame
            .texture
            .create_view(&TextureViewDescriptor::default());
        self.encode_adc_and_submit(pose, settings, &view);
        frame.present();
        Ok(())
    }

    pub fn render_adc_to_png(
        &mut self,
        pose: &AdcPose,
        settings: &Settings,
        path: &Path,
        dark_backdrop: bool,
    ) -> Result<(), String> {
        let w = self.surface_config.width;
        let h = self.surface_config.height;
        let out_tex = self.make_copy_target(w, h);
        let out_view = out_tex.create_view(&TextureViewDescriptor::default());
        self.encode_adc_and_submit(pose, settings, &out_view);
        self.readback_texture_to_png(&out_tex, w, h, path, dark_backdrop)
    }

    /// Render a single frame to an offscreen RGBA8 texture and save it as a
    /// premultiplied-alpha transparent PNG (for automated testing and screenshots).
    pub fn render_to_png(
        &mut self,
        pose: &WhalePose,
        settings: &Settings,
        path: &Path,
        dark_backdrop: bool,
    ) -> Result<(), String> {
        self.set_mode_and_density(settings.animation_mode, settings.particle_density);
        let w = self.surface_config.width;
        let h = self.surface_config.height;

        let out_tex = self.device.create_texture(&TextureDescriptor {
            label: Some("Screenshot Output"),
            size: Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: self.surface_config.format,
            usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let out_view = out_tex.create_view(&TextureViewDescriptor::default());

        self.encode_and_submit(pose, settings, &out_view);
        self.readback_texture_to_png(&out_tex, w, h, path, dark_backdrop)
    }

    /// Render one Whale frame into a premultiplied RGBA8 byte buffer (`w * h * 4`)
    /// for headless promo video compositing.
    pub fn render_whale_premul_rgba(
        &mut self,
        pose: &WhalePose,
        settings: &Settings,
    ) -> Result<Vec<u8>, String> {
        self.set_mode_and_density(settings.animation_mode, settings.particle_density);
        let w = self.surface_config.width;
        let h = self.surface_config.height;
        let out_tex = self.make_copy_target(w, h);
        let out_view = out_tex.create_view(&TextureViewDescriptor::default());
        self.encode_and_submit(pose, settings, &out_view);
        self.readback_premul_rgba(&out_tex, w, h)
    }

    /// Render one Nautilus frame into a premultiplied RGBA8 byte buffer (`w * h * 4`)
    /// for headless promo video compositing.
    pub fn render_nautilus_premul_rgba(
        &mut self,
        pose: &NautilusPose,
        settings: &Settings,
    ) -> Result<Vec<u8>, String> {
        let w = self.surface_config.width;
        let h = self.surface_config.height;
        let out_tex = self.make_copy_target(w, h);
        let out_view = out_tex.create_view(&TextureViewDescriptor::default());
        self.encode_nautilus_and_submit(pose, settings, &out_view);
        self.readback_premul_rgba(&out_tex, w, h)
    }

    /// Render one Amumu frame into a premultiplied RGBA8 byte buffer (`w * h * 4`)
    /// for headless promo video compositing.
    pub fn render_amumu_premul_rgba(
        &mut self,
        pose: &AmumuPose,
        settings: &Settings,
    ) -> Result<Vec<u8>, String> {
        let w = self.surface_config.width;
        let h = self.surface_config.height;
        let out_tex = self.make_copy_target(w, h);
        let out_view = out_tex.create_view(&TextureViewDescriptor::default());
        self.encode_amumu_and_submit(pose, settings, &out_view);
        self.readback_premul_rgba(&out_tex, w, h)
    }

    fn make_copy_target(&self, w: u32, h: u32) -> Texture {
        self.device.create_texture(&TextureDescriptor {
            label: Some("Offscreen Copy Output"),
            size: Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: self.surface_config.format,
            usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC,
            view_formats: &[],
        })
    }

    fn readback_premul_rgba(&self, out_tex: &Texture, w: u32, h: u32) -> Result<Vec<u8>, String> {
        let bytes_per_pixel = 4u32;
        let unpadded_row = w * bytes_per_pixel;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let padded_row = ((unpadded_row + align - 1) / align) * align;

        let readback = self.device.create_buffer(&BufferDescriptor {
            label: Some("RGBA Readback"),
            size: (padded_row * h) as u64,
            usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        let mut encoder = self
            .device
            .create_command_encoder(&CommandEncoderDescriptor {
                label: Some("RGBA Copy"),
            });
        encoder.copy_texture_to_buffer(
            TexelCopyTextureInfo {
                texture: out_tex,
                mip_level: 0,
                origin: Origin3d::ZERO,
                aspect: TextureAspect::All,
            },
            TexelCopyBufferInfo {
                buffer: &readback,
                layout: TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded_row),
                    rows_per_image: Some(h),
                },
            },
            Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit(std::iter::once(encoder.finish()));

        let slice = readback.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(MapMode::Read, move |res| {
            let _ = tx.send(res);
        });
        let _ = self.device.poll(PollType::Wait);
        rx.recv()
            .map_err(|e| format!("Readback recv failed: {e}"))?
            .map_err(|e| format!("Readback map failed: {e}"))?;

        let mapped = slice.get_mapped_range();
        let is_bgra = self.surface_config.format == TextureFormat::Bgra8Unorm;
        let mut rgba = vec![0u8; (w * h * 4) as usize];
        for y in 0..h as usize {
            let src_row = &mapped[y * padded_row as usize..y * padded_row as usize + unpadded_row as usize];
            let dst_row = &mut rgba[y * unpadded_row as usize..(y + 1) * unpadded_row as usize];
            if is_bgra {
                for x in 0..w as usize {
                    let i = x * 4;
                    dst_row[i] = src_row[i + 2];
                    dst_row[i + 1] = src_row[i + 1];
                    dst_row[i + 2] = src_row[i];
                    dst_row[i + 3] = src_row[i + 3];
                }
            } else {
                dst_row.copy_from_slice(src_row);
            }
        }
        drop(mapped);
        readback.unmap();
        Ok(rgba)
    }

    fn readback_texture_to_png(
        &self,
        out_tex: &Texture,
        w: u32,
        h: u32,
        path: &Path,
        dark_backdrop: bool,
    ) -> Result<(), String> {

        let bytes_per_pixel = 4u32;
        let unpadded_row = w * bytes_per_pixel;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let padded_row = ((unpadded_row + align - 1) / align) * align;

        let readback = self.device.create_buffer(&BufferDescriptor {
            label: Some("Screenshot Readback"),
            size: (padded_row * h) as u64,
            usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        let mut encoder = self
            .device
            .create_command_encoder(&CommandEncoderDescriptor {
                label: Some("Screenshot Copy"),
            });
        encoder.copy_texture_to_buffer(
            TexelCopyTextureInfo {
                texture: out_tex,
                mip_level: 0,
                origin: Origin3d::ZERO,
                aspect: TextureAspect::All,
            },
            TexelCopyBufferInfo {
                buffer: &readback,
                layout: TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded_row),
                    rows_per_image: Some(h),
                },
            },
            Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit(std::iter::once(encoder.finish()));

        let slice = readback.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(MapMode::Read, move |res| {
            let _ = tx.send(res);
        });
        let _ = self.device.poll(PollType::Wait);
        rx.recv()
            .map_err(|e| format!("Readback recv failed: {e}"))?
            .map_err(|e| format!("Readback map failed: {e}"))?;

        let mapped = slice.get_mapped_range();
        let is_bgra = self.surface_config.format == TextureFormat::Bgra8Unorm;
        let mut rgba = vec![0u8; (w * h * 4) as usize];

        for y in 0..h as usize {
            let src_row = &mapped[y * padded_row as usize..y * padded_row as usize + unpadded_row as usize];
            let dst_row = &mut rgba[y * unpadded_row as usize..(y + 1) * unpadded_row as usize];
            for x in 0..w as usize {
                let i = x * 4;
                let (r, g, b, a) = if is_bgra {
                    (src_row[i + 2], src_row[i + 1], src_row[i], src_row[i + 3])
                } else {
                    (src_row[i], src_row[i + 1], src_row[i + 2], src_row[i + 3])
                };

                if dark_backdrop {
                    // Composite premultiplied pixel over a deep night-ocean backdrop for visual preview
                    let inv_a = 1.0 - (a as f32 / 255.0);
                    let bg_r = 4.0_f32;
                    let bg_g = 11.0_f32;
                    let bg_b = 24.0_f32;
                    dst_row[i] = (r as f32 + bg_r * inv_a).min(255.0) as u8;
                    dst_row[i + 1] = (g as f32 + bg_g * inv_a).min(255.0) as u8;
                    dst_row[i + 2] = (b as f32 + bg_b * inv_a).min(255.0) as u8;
                    dst_row[i + 3] = 255;
                } else {
                    // Un-premultiply for standard straight-alpha PNG output
                    if a == 0 {
                        dst_row[i..i + 4].copy_from_slice(&[0, 0, 0, 0]);
                    } else {
                        let af = a as f32 / 255.0;
                        dst_row[i] = ((r as f32 / af).min(255.0)) as u8;
                        dst_row[i + 1] = ((g as f32 / af).min(255.0)) as u8;
                        dst_row[i + 2] = ((b as f32 / af).min(255.0)) as u8;
                        dst_row[i + 3] = a;
                    }
                }
            }
        }
        drop(mapped);
        readback.unmap();

        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                let _ = std::fs::create_dir_all(parent);
            }
        }
        let file = std::fs::File::create(path)
            .map_err(|e| format!("Failed to create {}: {e}", path.display()))?;
        let mut png_enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
        png_enc.set_color(png::ColorType::Rgba);
        png_enc.set_depth(png::BitDepth::Eight);
        let mut writer = png_enc
            .write_header()
            .map_err(|e| format!("PNG write_header failed: {e}"))?;
        writer
            .write_image_data(&rgba)
            .map_err(|e| format!("PNG write_image_data failed: {e}"))?;
        Ok(())
    }

    fn encode_nautilus_and_submit(
        &mut self,
        pose: &NautilusPose,
        settings: &Settings,
        final_view: &TextureView,
    ) {
        self.whale = None;
        let holo = self
            .hologram
            .get_or_insert_with(|| HologramGpuBuffers::create(&self.device));
        holo.builder.build(pose);
        self.encode_hologram_and_submit(pose.time, pose.tile_rect_norm, settings, final_view);
    }

    fn encode_amumu_and_submit(
        &mut self,
        pose: &AmumuPose,
        settings: &Settings,
        final_view: &TextureView,
    ) {
        self.whale = None;
        let holo = self
            .hologram
            .get_or_insert_with(|| HologramGpuBuffers::create(&self.device));
        holo.builder.build_amumu(pose);
        self.encode_hologram_and_submit(pose.time, pose.tile_rect_norm, settings, final_view);
    }

    fn encode_creature_and_submit(
        &mut self,
        pose: &CreaturePose,
        settings: &Settings,
        final_view: &TextureView,
    ) {
        self.whale = None;
        let holo = self
            .hologram
            .get_or_insert_with(|| HologramGpuBuffers::create(&self.device));
        holo.builder.build_creature(pose);
        self.encode_hologram_and_submit(pose.time, pose.tile_rect_norm, settings, final_view);
    }

    fn encode_adc_and_submit(
        &mut self,
        pose: &AdcPose,
        settings: &Settings,
        final_view: &TextureView,
    ) {
        self.whale = None;
        let holo = self
            .hologram
            .get_or_insert_with(|| HologramGpuBuffers::create(&self.device));
        holo.builder.build_adc(pose);
        self.encode_hologram_and_submit(pose.time, pose.tile_rect_norm, settings, final_view);
    }

    fn encode_hologram_and_submit(
        &mut self,
        time: f32,
        tile_rect_norm: [f32; 4],
        settings: &Settings,
        final_view: &TextureView,
    ) {
        let Some(ref holo) = self.hologram else {
            return;
        };
        let aspect = self.surface_config.width.max(1) as f32
            / self.surface_config.height.max(1) as f32;
        let proj = glam::Mat4::orthographic_rh(-aspect, aspect, -1.0, 1.0, -4.0, 4.0);
        let view = glam::Mat4::look_at_rh(glam::Vec3::new(0.0, 0.0, 2.5), glam::Vec3::ZERO, glam::Vec3::Y);
        let glow_norm = settings.glow_intensity as f32 / 100.0;

        let uniforms = NautilusUniforms {
            view_proj: (proj * view).to_cols_array_2d(),
            params: [time, glow_norm, 0.0, 0.0],
        };
        self.queue
            .write_buffer(&self.naut_ubuf, 0, bytemuck::bytes_of(&uniforms));

        let solid_v = holo.builder.solid_verts.len().min(NAUT_MAX_VERTS);
        let solid_i = holo.builder.solid_indices.len().min(NAUT_MAX_INDICES);
        if solid_v > 0 && solid_i > 0 {
            self.queue.write_buffer(
                &holo.solid_vb,
                0,
                bytemuck::cast_slice(&holo.builder.solid_verts[..solid_v]),
            );
            self.queue.write_buffer(
                &holo.solid_ib,
                0,
                bytemuck::cast_slice(&holo.builder.solid_indices[..solid_i]),
            );
        }

        let line_v = holo.builder.line_verts.len().min(NAUT_MAX_VERTS);
        if line_v > 0 {
            self.queue.write_buffer(
                &holo.lines_vb,
                0,
                bytemuck::cast_slice(&holo.builder.line_verts[..line_v]),
            );
        }

        let vfx_v = holo.builder.vfx_verts.len().min(NAUT_MAX_VERTS);
        let vfx_i = holo.builder.vfx_indices.len().min(NAUT_MAX_INDICES);
        if vfx_v > 0 && vfx_i > 0 {
            self.queue.write_buffer(
                &holo.vfx_vb,
                0,
                bytemuck::cast_slice(&holo.builder.vfx_verts[..vfx_v]),
            );
            self.queue.write_buffer(
                &holo.vfx_ib,
                0,
                bytemuck::cast_slice(&holo.builder.vfx_indices[..vfx_i]),
            );
        }

        let comp_params = BloomParams {
            info: [0.0, 0.0, glow_norm, self.active_rect_count as f32],
            tile_rect: tile_rect_norm,
            rects: self.active_rects,
        };
        self.queue
            .write_buffer(&self.targets.composite_ubuf, 0, bytemuck::bytes_of(&comp_params));

        let mut encoder = self
            .device
            .create_command_encoder(&CommandEncoderDescriptor {
                label: Some("Nautilus Frame Encoder"),
            });

        // Pass 1: Digital holographic Fresnel shell + crisp neon wireframe border + sparks/VFX
        {
            let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                label: Some("Nautilus Digital Hologram Pass"),
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: &self.targets.hdr_view,
                    resolve_target: None,
                    ops: Operations {
                        load: LoadOp::Clear(Color::TRANSPARENT),
                        store: StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });

            if solid_i > 0 {
                pass.set_pipeline(&self.pipelines.nautilus_solid);
                pass.set_bind_group(0, &self.naut_bg, &[]);
                pass.set_vertex_buffer(0, holo.solid_vb.slice(..));
                pass.set_index_buffer(holo.solid_ib.slice(..), IndexFormat::Uint32);
                pass.draw_indexed(0..solid_i as u32, 0, 0..1);
            }
            if line_v > 0 {
                pass.set_pipeline(&self.pipelines.nautilus_lines);
                pass.set_bind_group(0, &self.naut_bg, &[]);
                pass.set_vertex_buffer(0, holo.lines_vb.slice(..));
                pass.draw(0..line_v as u32, 0..1);
            }
            if vfx_i > 0 {
                pass.set_pipeline(&self.pipelines.nautilus_vfx);
                pass.set_bind_group(0, &self.naut_bg, &[]);
                pass.set_vertex_buffer(0, holo.vfx_vb.slice(..));
                pass.set_index_buffer(holo.vfx_ib.slice(..), IndexFormat::Uint32);
                pass.draw_indexed(0..vfx_i as u32, 0, 0..1);
            }
        }

        // Passes 2-5: Shared selective bloom + premultiplied DirectComposition composite
        if settings.glow_intensity > 0 {
            for (label, view, pipeline, bg) in [
                ("Bloom Downsample", &self.targets.bloom_a_view, &self.pipelines.bloom_downsample, &self.targets.downsample_bg),
                ("Bloom Blur H", &self.targets.bloom_b_view, &self.pipelines.bloom_blur, &self.targets.blur_h_bg),
                ("Bloom Blur V", &self.targets.bloom_a_view, &self.pipelines.bloom_blur, &self.targets.blur_v_bg),
            ] {
                let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                    label: Some(label),
                    color_attachments: &[Some(RenderPassColorAttachment {
                        view,
                        resolve_target: None,
                        ops: Operations {
                            load: LoadOp::Clear(Color::TRANSPARENT),
                            store: StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                });
                pass.set_pipeline(pipeline);
                pass.set_bind_group(0, bg, &[]);
                pass.draw(0..3, 0..1);
            }
        }

        {
            let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                label: Some("Nautilus Premultiplied Composite"),
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: final_view,
                    resolve_target: None,
                    ops: Operations {
                        load: LoadOp::Clear(Color::TRANSPARENT),
                        store: StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.pipelines.bloom_composite);
            pass.set_bind_group(0, &self.targets.composite_scene_bg, &[]);
            pass.set_bind_group(1, &self.targets.composite_bloom_bg, &[]);
            pass.draw(0..3, 0..1);
        }

        self.queue.submit(std::iter::once(encoder.finish()));
    }

    fn encode_and_submit(&mut self, pose: &WhalePose, settings: &Settings, final_view: &TextureView) {
        self.hologram = None;
        let mode = self.active_mode;
        let density = self.current_density;
        let whale = self
            .whale
            .get_or_insert_with(|| GpuWhaleBuffers::create(&self.device, mode, density));

        let aspect = self.surface_config.width.max(1) as f32
            / self.surface_config.height.max(1) as f32;
        let cam = build_camera(settings.animation_mode, aspect);
        let glow_norm = settings.glow_intensity as f32 / 100.0;
        let is_3d = matches!(settings.animation_mode, AnimationMode::ModeB);

        let uniforms = FrameUniforms {
            view_proj: cam.view_proj.to_cols_array_2d(),
            model: pose.model_matrix.to_cols_array_2d(),
            camera_pos: [cam.camera_pos.x, cam.camera_pos.y, cam.camera_pos.z, 1.0],
            forward_dir: [pose.forward_dir.x, pose.forward_dir.y, pose.forward_dir.z, 0.0],
            anim: [pose.time, pose.swim_phase, pose.fin_phase, glow_norm],
            params: [if is_3d { 1.0 } else { 0.0 }, pose.scale, aspect, pose.speed_world],
        };
        self.queue
            .write_buffer(&self.frame_ubuf, 0, bytemuck::bytes_of(&uniforms));

        // Update composite glow intensity + moving tile rect + active monitor mask rects
        let comp_params = BloomParams {
            info: [0.0, 0.0, glow_norm, self.active_rect_count as f32],
            tile_rect: pose.tile_rect_norm,
            rects: self.active_rects,
        };
        self.queue
            .write_buffer(&self.targets.composite_ubuf, 0, bytemuck::bytes_of(&comp_params));

        let mut encoder = self
            .device
            .create_command_encoder(&CommandEncoderDescriptor {
                label: Some("HoloWhale Frame Encoder"),
            });

        // Pass 1: Render holographic whale mesh + skeleton + GPU particles into compact tile buffer
        {
            let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                label: Some("Hologram Scene Pass"),
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: &self.targets.hdr_view,
                    resolve_target: None,
                    ops: Operations {
                        load: LoadOp::Clear(Color {
                            r: 0.0,
                            g: 0.0,
                            b: 0.0,
                            a: 0.0,
                        }),
                        store: StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });

            // 1a. Translucent volumetric body shell
            pass.set_pipeline(&self.pipelines.whale_mesh);
            pass.set_bind_group(0, &self.frame_bg, &[]);
            pass.set_vertex_buffer(0, whale.mesh_vb.slice(..));
            pass.set_index_buffer(whale.mesh_ib.slice(..), IndexFormat::Uint32);
            pass.draw_indexed(0..whale.mesh_index_count, 0, 0..1);

            // 1b. Glowing neon skeleton, ribs & wireframe
            pass.set_pipeline(&self.pipelines.skeleton);
            pass.set_bind_group(0, &self.frame_bg, &[]);
            pass.set_vertex_buffer(0, whale.skel_vb.slice(..));
            pass.draw(0..whale.skel_vertex_count, 0..1);

            // 1c. Thousands of GPU-instanced luminous particles & trails
            pass.set_pipeline(&self.pipelines.particles);
            pass.set_bind_group(0, &self.frame_bg, &[]);
            pass.set_vertex_buffer(0, whale.quad_vb.slice(..));
            pass.set_vertex_buffer(1, whale.particles_buf.slice(..));
            pass.set_index_buffer(whale.quad_ib.slice(..), IndexFormat::Uint16);
            pass.draw_indexed(0..6, 0, 0..whale.particles_count);
        }

        // Passes 2-4: Quarter-resolution separable Gaussian bloom (skipped entirely when glow=0%)
        if settings.glow_intensity > 0 {
            {
                let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                    label: Some("Bloom Downsample Pass"),
                    color_attachments: &[Some(RenderPassColorAttachment {
                        view: &self.targets.bloom_a_view,
                        resolve_target: None,
                        ops: Operations {
                            load: LoadOp::Clear(Color::TRANSPARENT),
                            store: StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                });
                pass.set_pipeline(&self.pipelines.bloom_downsample);
                pass.set_bind_group(0, &self.targets.downsample_bg, &[]);
                pass.draw(0..3, 0..1);
            }
            {
                let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                    label: Some("Bloom Blur H"),
                    color_attachments: &[Some(RenderPassColorAttachment {
                        view: &self.targets.bloom_b_view,
                        resolve_target: None,
                        ops: Operations {
                            load: LoadOp::Clear(Color::TRANSPARENT),
                            store: StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                });
                pass.set_pipeline(&self.pipelines.bloom_blur);
                pass.set_bind_group(0, &self.targets.blur_h_bg, &[]);
                pass.draw(0..3, 0..1);
            }
            {
                let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                    label: Some("Bloom Blur V"),
                    color_attachments: &[Some(RenderPassColorAttachment {
                        view: &self.targets.bloom_a_view,
                        resolve_target: None,
                        ops: Operations {
                            load: LoadOp::Clear(Color::TRANSPARENT),
                            store: StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                });
                pass.set_pipeline(&self.pipelines.bloom_blur);
                pass.set_bind_group(0, &self.targets.blur_v_bg, &[]);
                pass.draw(0..3, 0..1);
            }
        }

        // Pass 5: Composite HDR scene + soft bloom -> premultiplied alpha swapchain
        {
            let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                label: Some("Premultiplied Composite Pass"),
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: final_view,
                    resolve_target: None,
                    ops: Operations {
                        load: LoadOp::Clear(Color::TRANSPARENT),
                        store: StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.pipelines.bloom_composite);
            pass.set_bind_group(0, &self.targets.composite_scene_bg, &[]);
            pass.set_bind_group(1, &self.targets.composite_bloom_bg, &[]);
            pass.draw(0..3, 0..1);
        }

        self.queue.submit(std::iter::once(encoder.finish()));
    }
}

fn upload_mode_particles(
    device: &Device,
    mode: AnimationMode,
    density: ParticleDensity,
) -> (Buffer, u32) {
    let data = match mode {
        AnimationMode::ModeA => build_particles_2d(density),
        AnimationMode::ModeB => build_particles_3d(density),
    };
    let buf = device.create_buffer_init(&BufferInitDescriptor {
        label: Some("Particles Instance Buffer"),
        contents: bytemuck::cast_slice(&data),
        usage: BufferUsages::VERTEX,
    });
    (buf, data.len() as u32)
}

fn create_offscreen_targets(
    device: &Device,
    pipelines: &Pipelines,
    sampler: &Sampler,
    width: u32,
    height: u32,
) -> OffscreenTargets {
    let make_tex = |label: &str, w: u32, h: u32| {
        let tex = device.create_texture(&TextureDescriptor {
            label: Some(label),
            size: Extent3d {
                width: w.max(1),
                height: h.max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: HDR_FORMAT,
            usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = tex.create_view(&TextureViewDescriptor::default());
        (tex, view)
    };

    // Cap internal HDR offscreen render target width to 2560px (preserving exact aspect ratio).
    // On single monitors (<=2560px) this renders 1:1 native; on ultra-wide 5K+ multi-monitor
    // virtual desktops this cuts HDR texture memory by up to 75% and fill-rate by 4x with
    // hardware bilinear compositing onto the full-resolution DirectComposition swapchain.
    let (hdr_w, hdr_h) = if width > 2560 {
        let scale = 2560.0 / width as f32;
        (2560, ((height as f32 * scale).round() as u32).max(1))
    } else {
        (width.max(1), height.max(1))
    };

    let bw = (hdr_w / 4).max(1);
    let bh = (hdr_h / 4).max(1);
    let (hdr_tex, hdr_view) = make_tex("HDR Scene", hdr_w, hdr_h);
    let (bloom_a_tex, bloom_a_view) = make_tex("Bloom A", bw, bh);
    let (bloom_b_tex, bloom_b_view) = make_tex("Bloom B", bw, bh);

    let make_ubuf = |label, info: [f32; 4]| {
        device.create_buffer_init(&BufferInitDescriptor {
            label: Some(label),
            contents: bytemuck::bytes_of(&BloomParams {
                info,
                tile_rect: [0.0, 0.0, 1.0, 1.0],
                rects: [[0.0; 4]; 4],
            }),
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
        })
    };

    let downsample_ubuf = make_ubuf(
        "Bloom Downsample Uniform",
        [1.0 / hdr_w as f32, 1.0 / hdr_h as f32, 0.0, 0.0],
    );
    let blur_h_ubuf = make_ubuf("Bloom Blur H Uniform", [1.0 / bw as f32, 0.0, 0.0, 0.0]);
    let blur_v_ubuf = make_ubuf("Bloom Blur V Uniform", [0.0, 1.0 / bh as f32, 0.0, 0.0]);
    let composite_ubuf = make_ubuf("Bloom Composite Uniform", [0.0, 0.0, 0.75, 1.0]);

    let make_src_bg = |label, view: &TextureView, ubuf: &Buffer| {
        device.create_bind_group(&BindGroupDescriptor {
            label: Some(label),
            layout: &pipelines.bloom_src_bgl,
            entries: &[
                BindGroupEntry {
                    binding: 0,
                    resource: BindingResource::TextureView(view),
                },
                BindGroupEntry {
                    binding: 1,
                    resource: BindingResource::Sampler(sampler),
                },
                BindGroupEntry {
                    binding: 2,
                    resource: ubuf.as_entire_binding(),
                },
            ],
        })
    };

    let downsample_bg = make_src_bg("Downsample BG", &hdr_view, &downsample_ubuf);
    let blur_h_bg = make_src_bg("Blur H BG", &bloom_a_view, &blur_h_ubuf);
    let blur_v_bg = make_src_bg("Blur V BG", &bloom_b_view, &blur_v_ubuf);
    let composite_scene_bg = make_src_bg("Composite Scene BG", &hdr_view, &composite_ubuf);
    let composite_bloom_bg = device.create_bind_group(&BindGroupDescriptor {
        label: Some("Composite Bloom BG"),
        layout: &pipelines.bloom_aux_bgl,
        entries: &[BindGroupEntry {
            binding: 0,
            resource: BindingResource::TextureView(&bloom_a_view),
        }],
    });

    OffscreenTargets {
        _hdr_tex: hdr_tex,
        hdr_view,
        _bloom_a_tex: bloom_a_tex,
        bloom_a_view,
        _bloom_b_tex: bloom_b_tex,
        bloom_b_view,
        downsample_bg,
        blur_h_bg,
        blur_v_bg,
        composite_scene_bg,
        composite_bloom_bg,
        _downsample_ubuf: downsample_ubuf,
        _blur_h_ubuf: blur_h_ubuf,
        _blur_v_ubuf: blur_v_ubuf,
        composite_ubuf,
    }
}
