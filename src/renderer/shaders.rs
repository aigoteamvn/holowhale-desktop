//! WGSL shader compilation and `wgpu` render pipeline construction.

use std::mem::size_of;

use wgpu::{
    BindGroupLayout, BindGroupLayoutDescriptor, BindGroupLayoutEntry, BindingType, BlendComponent,
    BlendFactor, BlendOperation, BlendState, BufferBindingType, ColorTargetState, ColorWrites,
    Device, FragmentState, FrontFace, MultisampleState, PipelineCompilationOptions,
    PipelineLayoutDescriptor, PolygonMode, PrimitiveState, PrimitiveTopology, RenderPipeline,
    RenderPipelineDescriptor, SamplerBindingType, ShaderModuleDescriptor, ShaderSource,
    ShaderStages, TextureFormat, TextureSampleType, TextureViewDimension, VertexAttribute,
    VertexBufferLayout, VertexFormat, VertexState, VertexStepMode,
};

use crate::renderer::nautilus::NautilusVertex;
use crate::renderer::particles::{ParticleInstance, QuadVertex};
use crate::renderer::whale_3d::{LineVertex, MeshVertex};

pub const HDR_FORMAT: TextureFormat = TextureFormat::Rgba8Unorm;

const WHALE_MESH_WGSL: &str = include_str!("../../assets/shaders/whale_mesh.wgsl");
const SKELETON_WGSL: &str = include_str!("../../assets/shaders/skeleton.wgsl");
const PARTICLES_WGSL: &str = include_str!("../../assets/shaders/particles.wgsl");
const BLOOM_WGSL: &str = include_str!("../../assets/shaders/bloom.wgsl");
const NAUTILUS_WGSL: &str = include_str!("../../assets/shaders/nautilus.wgsl");

pub struct Pipelines {
    pub frame_bgl: BindGroupLayout,
    pub nautilus_bgl: BindGroupLayout,
    pub bloom_src_bgl: BindGroupLayout,
    pub bloom_aux_bgl: BindGroupLayout,
    pub whale_mesh: RenderPipeline,
    pub skeleton: RenderPipeline,
    pub particles: RenderPipeline,
    pub nautilus_solid: RenderPipeline,
    pub nautilus_lines: RenderPipeline,
    pub nautilus_vfx: RenderPipeline,
    pub bloom_downsample: RenderPipeline,
    pub bloom_blur: RenderPipeline,
    pub bloom_composite: RenderPipeline,
}

impl Pipelines {
    pub fn create(device: &Device, swapchain_format: TextureFormat) -> Self {
        let frame_bgl = device.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label: Some("FrameUniforms BGL"),
            entries: &[BindGroupLayoutEntry {
                binding: 0,
                visibility: ShaderStages::VERTEX_FRAGMENT,
                ty: BindingType::Buffer {
                    ty: BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });

        let bloom_src_bgl = device.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label: Some("BloomSrc BGL"),
            entries: &[
                BindGroupLayoutEntry {
                    binding: 0,
                    visibility: ShaderStages::FRAGMENT,
                    ty: BindingType::Texture {
                        sample_type: TextureSampleType::Float { filterable: true },
                        view_dimension: TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                BindGroupLayoutEntry {
                    binding: 1,
                    visibility: ShaderStages::FRAGMENT,
                    ty: BindingType::Sampler(SamplerBindingType::Filtering),
                    count: None,
                },
                BindGroupLayoutEntry {
                    binding: 2,
                    visibility: ShaderStages::FRAGMENT,
                    ty: BindingType::Buffer {
                        ty: BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });

        let bloom_aux_bgl = device.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label: Some("BloomAux BGL"),
            entries: &[BindGroupLayoutEntry {
                binding: 0,
                visibility: ShaderStages::FRAGMENT,
                ty: BindingType::Texture {
                    sample_type: TextureSampleType::Float { filterable: true },
                    view_dimension: TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            }],
        });

        let scene_layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
            label: Some("Scene Pipeline Layout"),
            bind_group_layouts: &[&frame_bgl],
            push_constant_ranges: &[],
        });

        // Additive-color / max-alpha holographic blending inside the HDR buffer
        let holo_additive_blend = BlendState {
            color: BlendComponent {
                src_factor: BlendFactor::One,
                dst_factor: BlendFactor::One,
                operation: BlendOperation::Add,
            },
            alpha: BlendComponent {
                src_factor: BlendFactor::One,
                dst_factor: BlendFactor::OneMinusSrcAlpha,
                operation: BlendOperation::Add,
            },
        };

        // 1. Translucent Whale Body Mesh Pipeline
        let mesh_mod = device.create_shader_module(ShaderModuleDescriptor {
            label: Some("whale_mesh.wgsl"),
            source: ShaderSource::Wgsl(WHALE_MESH_WGSL.into()),
        });
        let whale_mesh = device.create_render_pipeline(&RenderPipelineDescriptor {
            label: Some("WhaleMesh Pipeline"),
            layout: Some(&scene_layout),
            vertex: VertexState {
                module: &mesh_mod,
                entry_point: Some("vs_main"),
                buffers: &[VertexBufferLayout {
                    array_stride: size_of::<MeshVertex>() as u64,
                    step_mode: VertexStepMode::Vertex,
                    attributes: &[
                        VertexAttribute {
                            format: VertexFormat::Float32x3,
                            offset: 0,
                            shader_location: 0,
                        },
                        VertexAttribute {
                            format: VertexFormat::Float32x3,
                            offset: 12,
                            shader_location: 1,
                        },
                        VertexAttribute {
                            format: VertexFormat::Float32x3,
                            offset: 24,
                            shader_location: 2,
                        },
                    ],
                }],
                compilation_options: PipelineCompilationOptions::default(),
            },
            fragment: Some(FragmentState {
                module: &mesh_mod,
                entry_point: Some("fs_main"),
                targets: &[Some(ColorTargetState {
                    format: HDR_FORMAT,
                    blend: Some(holo_additive_blend),
                    write_mask: ColorWrites::ALL,
                })],
                compilation_options: PipelineCompilationOptions::default(),
            }),
            primitive: PrimitiveState {
                topology: PrimitiveTopology::TriangleList,
                strip_index_format: None,
                front_face: FrontFace::Ccw,
                cull_mode: None, // Hologram is translucent from both sides
                polygon_mode: PolygonMode::Fill,
                unclipped_depth: false,
                conservative: false,
            },
            depth_stencil: None,
            multisample: MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        // 2. Holographic Skeleton & Wireframe Pipeline
        let skel_mod = device.create_shader_module(ShaderModuleDescriptor {
            label: Some("skeleton.wgsl"),
            source: ShaderSource::Wgsl(SKELETON_WGSL.into()),
        });
        let skeleton = device.create_render_pipeline(&RenderPipelineDescriptor {
            label: Some("Skeleton Pipeline"),
            layout: Some(&scene_layout),
            vertex: VertexState {
                module: &skel_mod,
                entry_point: Some("vs_main"),
                buffers: &[VertexBufferLayout {
                    array_stride: size_of::<LineVertex>() as u64,
                    step_mode: VertexStepMode::Vertex,
                    attributes: &[
                        VertexAttribute {
                            format: VertexFormat::Float32x3,
                            offset: 0,
                            shader_location: 0,
                        },
                        VertexAttribute {
                            format: VertexFormat::Float32x3,
                            offset: 12,
                            shader_location: 1,
                        },
                        VertexAttribute {
                            format: VertexFormat::Float32x3,
                            offset: 24,
                            shader_location: 2,
                        },
                    ],
                }],
                compilation_options: PipelineCompilationOptions::default(),
            },
            fragment: Some(FragmentState {
                module: &skel_mod,
                entry_point: Some("fs_main"),
                targets: &[Some(ColorTargetState {
                    format: HDR_FORMAT,
                    blend: Some(holo_additive_blend),
                    write_mask: ColorWrites::ALL,
                })],
                compilation_options: PipelineCompilationOptions::default(),
            }),
            primitive: PrimitiveState {
                topology: PrimitiveTopology::LineList,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        // 3. GPU-Instanced Bioluminescent Particles Pipeline
        let part_mod = device.create_shader_module(ShaderModuleDescriptor {
            label: Some("particles.wgsl"),
            source: ShaderSource::Wgsl(PARTICLES_WGSL.into()),
        });
        let particles = device.create_render_pipeline(&RenderPipelineDescriptor {
            label: Some("Particles Pipeline"),
            layout: Some(&scene_layout),
            vertex: VertexState {
                module: &part_mod,
                entry_point: Some("vs_main"),
                buffers: &[
                    VertexBufferLayout {
                        array_stride: size_of::<QuadVertex>() as u64,
                        step_mode: VertexStepMode::Vertex,
                        attributes: &[VertexAttribute {
                            format: VertexFormat::Float32x2,
                            offset: 0,
                            shader_location: 0,
                        }],
                    },
                    VertexBufferLayout {
                        array_stride: size_of::<ParticleInstance>() as u64,
                        step_mode: VertexStepMode::Instance,
                        attributes: &[
                            VertexAttribute {
                                format: VertexFormat::Float32x3,
                                offset: 0,
                                shader_location: 1,
                            },
                            VertexAttribute {
                                format: VertexFormat::Float32x3,
                                offset: 12,
                                shader_location: 2,
                            },
                            VertexAttribute {
                                format: VertexFormat::Float32x3,
                                offset: 24,
                                shader_location: 3,
                            },
                            VertexAttribute {
                                format: VertexFormat::Float32x4,
                                offset: 36,
                                shader_location: 4,
                            },
                            VertexAttribute {
                                format: VertexFormat::Float32x4,
                                offset: 52,
                                shader_location: 5,
                            },
                        ],
                    },
                ],
                compilation_options: PipelineCompilationOptions::default(),
            },
            fragment: Some(FragmentState {
                module: &part_mod,
                entry_point: Some("fs_main"),
                targets: &[Some(ColorTargetState {
                    format: HDR_FORMAT,
                    blend: Some(holo_additive_blend),
                    write_mask: ColorWrites::ALL,
                })],
                compilation_options: PipelineCompilationOptions::default(),
            }),
            primitive: PrimitiveState {
                topology: PrimitiveTopology::TriangleList,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        // 4. Bloom Downsample, Blur, and Premultiplied Composite Pipelines
        let bloom_mod = device.create_shader_module(ShaderModuleDescriptor {
            label: Some("bloom.wgsl"),
            source: ShaderSource::Wgsl(BLOOM_WGSL.into()),
        });

        let bloom_single_layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
            label: Some("Bloom Single Layout"),
            bind_group_layouts: &[&bloom_src_bgl],
            push_constant_ranges: &[],
        });

        let bloom_comp_layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
            label: Some("Bloom Composite Layout"),
            bind_group_layouts: &[&bloom_src_bgl, &bloom_aux_bgl],
            push_constant_ranges: &[],
        });

        let make_bloom_pass = |label, layout, entry, target_format| {
            device.create_render_pipeline(&RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(layout),
                vertex: VertexState {
                    module: &bloom_mod,
                    entry_point: Some("vs_fullscreen"),
                    buffers: &[],
                    compilation_options: PipelineCompilationOptions::default(),
                },
                fragment: Some(FragmentState {
                    module: &bloom_mod,
                    entry_point: Some(entry),
                    targets: &[Some(ColorTargetState {
                        format: target_format,
                        blend: None,
                        write_mask: ColorWrites::ALL,
                    })],
                    compilation_options: PipelineCompilationOptions::default(),
                }),
                primitive: PrimitiveState {
                    topology: PrimitiveTopology::TriangleList,
                    ..Default::default()
                },
                depth_stencil: None,
                multisample: MultisampleState::default(),
                multiview: None,
                cache: None,
            })
        };

        let bloom_downsample = make_bloom_pass(
            "Bloom Downsample",
            &bloom_single_layout,
            "fs_downsample",
            HDR_FORMAT,
        );
        let bloom_blur = make_bloom_pass(
            "Bloom Blur",
            &bloom_single_layout,
            "fs_blur",
            HDR_FORMAT,
        );
        let bloom_composite = make_bloom_pass(
            "Bloom Composite",
            &bloom_comp_layout,
            "fs_composite",
            swapchain_format,
        );

        // 5. Nautilus Solid 3D Armor + Translucent Q/W/E/R VFX Pipelines
        let nautilus_bgl = device.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label: Some("NautilusUniforms BGL"),
            entries: &[BindGroupLayoutEntry {
                binding: 0,
                visibility: ShaderStages::VERTEX_FRAGMENT,
                ty: BindingType::Buffer {
                    ty: BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let naut_layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
            label: Some("Nautilus Pipeline Layout"),
            bind_group_layouts: &[&nautilus_bgl],
            push_constant_ranges: &[],
        });
        let naut_mod = device.create_shader_module(ShaderModuleDescriptor {
            label: Some("nautilus.wgsl"),
            source: ShaderSource::Wgsl(NAUTILUS_WGSL.into()),
        });
        let naut_vb_layout = VertexBufferLayout {
            array_stride: size_of::<NautilusVertex>() as u64,
            step_mode: VertexStepMode::Vertex,
            attributes: &[
                VertexAttribute {
                    format: VertexFormat::Float32x3,
                    offset: 0,
                    shader_location: 0,
                },
                VertexAttribute {
                    format: VertexFormat::Float32x3,
                    offset: 12,
                    shader_location: 1,
                },
                VertexAttribute {
                    format: VertexFormat::Float32x3,
                    offset: 24,
                    shader_location: 2,
                },
                VertexAttribute {
                    format: VertexFormat::Float32x4,
                    offset: 36,
                    shader_location: 3,
                },
            ],
        };

        let nautilus_solid = device.create_render_pipeline(&RenderPipelineDescriptor {
            label: Some("Nautilus Holo Shell Pipeline"),
            layout: Some(&naut_layout),
            vertex: VertexState {
                module: &naut_mod,
                entry_point: Some("vs_main"),
                buffers: &[naut_vb_layout.clone()],
                compilation_options: PipelineCompilationOptions::default(),
            },
            fragment: Some(FragmentState {
                module: &naut_mod,
                entry_point: Some("fs_main"),
                targets: &[Some(ColorTargetState {
                    format: HDR_FORMAT,
                    blend: Some(holo_additive_blend),
                    write_mask: ColorWrites::ALL,
                })],
                compilation_options: PipelineCompilationOptions::default(),
            }),
            primitive: PrimitiveState {
                topology: PrimitiveTopology::TriangleList,
                front_face: FrontFace::Ccw,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        let nautilus_lines = device.create_render_pipeline(&RenderPipelineDescriptor {
            label: Some("Nautilus Neon Border Pipeline"),
            layout: Some(&naut_layout),
            vertex: VertexState {
                module: &naut_mod,
                entry_point: Some("vs_main"),
                buffers: &[naut_vb_layout.clone()],
                compilation_options: PipelineCompilationOptions::default(),
            },
            fragment: Some(FragmentState {
                module: &naut_mod,
                entry_point: Some("fs_main"),
                targets: &[Some(ColorTargetState {
                    format: HDR_FORMAT,
                    blend: Some(holo_additive_blend),
                    write_mask: ColorWrites::ALL,
                })],
                compilation_options: PipelineCompilationOptions::default(),
            }),
            primitive: PrimitiveState {
                topology: PrimitiveTopology::LineList,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        let nautilus_vfx = device.create_render_pipeline(&RenderPipelineDescriptor {
            label: Some("Nautilus VFX & Spark Pipeline"),
            layout: Some(&naut_layout),
            vertex: VertexState {
                module: &naut_mod,
                entry_point: Some("vs_main"),
                buffers: &[naut_vb_layout],
                compilation_options: PipelineCompilationOptions::default(),
            },
            fragment: Some(FragmentState {
                module: &naut_mod,
                entry_point: Some("fs_main"),
                targets: &[Some(ColorTargetState {
                    format: HDR_FORMAT,
                    blend: Some(holo_additive_blend),
                    write_mask: ColorWrites::ALL,
                })],
                compilation_options: PipelineCompilationOptions::default(),
            }),
            primitive: PrimitiveState {
                topology: PrimitiveTopology::TriangleList,
                front_face: FrontFace::Ccw,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        Self {
            frame_bgl,
            nautilus_bgl,
            bloom_src_bgl,
            bloom_aux_bgl,
            whale_mesh,
            skeleton,
            particles,
            nautilus_solid,
            nautilus_lines,
            nautilus_vfx,
            bloom_downsample,
            bloom_blur,
            bloom_composite,
        }
    }
}
