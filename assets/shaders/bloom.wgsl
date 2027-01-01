// Fullscreen quad passes for HDR Gaussian glow/bloom and premultiplied-alpha
// DirectComposition swapchain compositing.

struct BloomParams {
    /// xy = texel_size * direction, z = glow_intensity (0..1), w = active_rect_count (0 = unmasked)
    info: vec4<f32>,
    /// Normalized `[tile_u0, tile_v0, tile_uw, tile_vh]` inside the virtual desktop bounds
    tile_rect: vec4<f32>,
    /// Up to 4 normalized `[u0, v0, u1, v1]` selected monitor rects for non-adjacent masking
    rects: array<vec4<f32>, 4>,
};

@group(0) @binding(0)
var src_tex: texture_2d<f32>;

@group(0) @binding(1)
var src_sampler: sampler;

@group(0) @binding(2)
var<uniform> bloom: BloomParams;

// Second texture used only in composite pass (group 1)
@group(1) @binding(0)
var bloom_tex: texture_2d<f32>;

struct FsIn {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_fullscreen(@builtin(vertex_index) idx: u32) -> FsIn {
    // Fullscreen triangle covering [-1, 1] without vertex buffers
    var positions = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -3.0),
        vec2<f32>( 3.0,  1.0),
        vec2<f32>(-1.0,  1.0)
    );
    let p = positions[idx];
    var out: FsIn;
    out.pos = vec4<f32>(p, 0.0, 1.0);
    out.uv = vec2<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    return out;
}

// Pass 1: Smooth 9-tap tent bright-extract downsample into quarter-resolution bloom buffer
// Eliminates grid aliasing around isolated stardust particles while creating a silky cyan aura.
@fragment
fn fs_downsample(in: FsIn) -> @location(0) vec4<f32> {
    let off = bloom.info.xy * 1.5;
    var acc = textureSample(src_tex, src_sampler, in.uv) * 0.25;
    acc += textureSample(src_tex, src_sampler, in.uv + vec2<f32>(-off.x, 0.0)) * 0.125;
    acc += textureSample(src_tex, src_sampler, in.uv + vec2<f32>( off.x, 0.0)) * 0.125;
    acc += textureSample(src_tex, src_sampler, in.uv + vec2<f32>(0.0, -off.y)) * 0.125;
    acc += textureSample(src_tex, src_sampler, in.uv + vec2<f32>(0.0,  off.y)) * 0.125;
    acc += textureSample(src_tex, src_sampler, in.uv + vec2<f32>(-off.x, -off.y)) * 0.0625;
    acc += textureSample(src_tex, src_sampler, in.uv + vec2<f32>( off.x, -off.y)) * 0.0625;
    acc += textureSample(src_tex, src_sampler, in.uv + vec2<f32>(-off.x,  off.y)) * 0.0625;
    acc += textureSample(src_tex, src_sampler, in.uv + vec2<f32>( off.x,  off.y)) * 0.0625;

    let lum = max(acc.r, max(acc.g, acc.b));
    let knee = smoothstep(0.32, 0.90, lum);
    return vec4<f32>(acc.rgb * knee, acc.a * knee);
}

// Pass 2 & 3: Separable 9-tap Gaussian blur (horizontal then vertical)
@fragment
fn fs_blur(in: FsIn) -> @location(0) vec4<f32> {
    let step_uv = bloom.info.xy;
    var acc = textureSample(src_tex, src_sampler, in.uv) * 0.22702703;
    acc += textureSample(src_tex, src_sampler, in.uv + step_uv * 1.3846154) * 0.31621622;
    acc += textureSample(src_tex, src_sampler, in.uv - step_uv * 1.3846154) * 0.31621622;
    acc += textureSample(src_tex, src_sampler, in.uv + step_uv * 3.2307692) * 0.07027027;
    acc += textureSample(src_tex, src_sampler, in.uv - step_uv * 3.2307692) * 0.07027027;
    return acc;
}

// Pass 4: Chromatic-preserving HDR tone-map + soft cyan bloom into strict premultiplied RGBA
// compatible with Windows DirectComposition (DXGI_ALPHA_MODE_PREMULTIPLIED).
@fragment
fn fs_composite(in: FsIn) -> @location(0) vec4<f32> {
    let rect_count = u32(bloom.info.w + 0.5);
    if (rect_count > 0u) {
        let virt_uv = bloom.tile_rect.xy + in.uv * bloom.tile_rect.zw;
        var inside = false;
        for (var i = 0u; i < 4u; i = i + 1u) {
            if (i < rect_count) {
                let r = bloom.rects[i];
                if (virt_uv.x >= r.x && virt_uv.x <= r.z && virt_uv.y >= r.y && virt_uv.y <= r.w) {
                    inside = true;
                }
            }
        }
        if (!inside) {
            return vec4<f32>(0.0, 0.0, 0.0, 0.0);
        }
    }

    let scene = textureSample(src_tex, src_sampler, in.uv);
    let glow = select(vec4<f32>(0.0), textureSample(bloom_tex, src_sampler, in.uv), bloom.info.z > 0.001);

    let glow_strength = bloom.info.z * 0.65;
    let hdr = max(scene.rgb, vec3<f32>(0.0)) + max(glow.rgb, vec3<f32>(0.0)) * glow_strength;

    // Luminance-preserving Reinhard shoulder keeps vivid cyan & turquoise hues instead of
    // desaturating bright holographic regions to flat white.
    let peak = max(hdr.r, max(hdr.g, hdr.b));
    let mapped_peak = peak / (1.0 + peak * 0.85);
    var mapped = hdr * (mapped_peak / max(peak, 0.0001));
    // Gentle white-cyan highlight ONLY on the hottest skeletal/particle cores (peak > 2.2)
    let hot = smoothstep(2.0, 6.0, peak) * 0.45;
    mapped = mix(mapped, vec3<f32>(0.88, 0.99, 1.0) * mapped_peak, hot);

    // Derive clean alpha from scene opacity + soft glow energy while strictly preserving
    // premultiplied invariant (rgb <= a) for artifact-free DWM composition.
    let glow_alpha = clamp(max(glow.r, max(glow.g, glow.b)) * glow_strength * 0.65, 0.0, 0.78);
    let peak_rgb = max(mapped.r, max(mapped.g, mapped.b));
    let raw_alpha = clamp(max(scene.a, max(glow_alpha, peak_rgb)), 0.0, 1.0);

    // Suppress sub-pixel background noise so empty screen regions stay 100% transparent (0,0,0,0)
    if (raw_alpha < 0.004) {
        return vec4<f32>(0.0, 0.0, 0.0, 0.0);
    }

    // sRGB encoding for Bgra8Unorm swapchain + premultiplied clamp
    let srgb = pow(clamp(mapped, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(1.0 / 2.2));
    let final_alpha = clamp(max(raw_alpha, max(srgb.r, max(srgb.g, srgb.b))), 0.0, 1.0);
    let premul = min(srgb, vec3<f32>(final_alpha));
    return vec4<f32>(premul, final_alpha);
}
