// Digital holographic border-glow shader for Nautilus (Titan of the Depths),
// matching the translucent neon-rim + starfield aesthetic of the Holographic Whale.

struct NautilusUniforms {
    view_proj: mat4x4<f32>,
    /// x = time, y = glow_intensity (0..1), z = unused, w = unused
    params: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> u: NautilusUniforms;

struct VertexIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec3<f32>,
    /// x = emissive_mode (0 = Fresnel rim shell, 1 = crisp neon line/particle/eye),
    /// y = alpha_weight (0..1),
    /// z = scanline_boost (0..1),
    /// w = rim_power (e.g. 2.6..4.0)
    @location(3) props: vec4<f32>,
};

struct VertexOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec3<f32>,
    @location(3) props: vec4<f32>,
};

@vertex
fn vs_main(in: VertexIn) -> VertexOut {
    var out: VertexOut;
    out.clip_pos = u.view_proj * vec4<f32>(in.position, 1.0);
    out.world_pos = in.position;
    out.normal = normalize(in.normal);
    out.color = in.color;
    out.props = in.props;
    return out;
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    let glow_scale = 0.52 + u.params.y * 0.85;
    let mode = in.props.x;
    let alpha_w = clamp(in.props.y, 0.0, 1.0);

    // Crisp neon border lines, blazing orange eyes, digital sparks & VFX
    if (mode > 0.5) {
        let pulse = 0.88 + 0.14 * sin(u.params.x * 3.4 - in.world_pos.y * 10.0);
        let boost = (0.75 + (mode - 0.5) * 0.70) * glow_scale * pulse;
        let alpha = clamp(alpha_w, 0.0, 0.98);
        return vec4<f32>(in.color * boost * alpha, alpha);
    }

    // Ultra-sheer holographic Fresnel border shell (transparent center, crisp glowing edge)
    let n = normalize(in.normal);
    let view_dir = normalize(vec3<f32>(0.0, 0.0, 3.0) - in.world_pos);
    let ndotv = abs(dot(n, view_dir));
    let rim_pow = max(in.props.w, 2.2);
    let fresnel = pow(1.0 - clamp(ndotv, 0.0, 1.0), rim_pow);

    // Subtle animated digital scanlines across the sheer holographic glass
    let scan = smoothstep(0.86, 1.0, 0.5 + 0.5 * sin(in.world_pos.y * 85.0 - u.params.x * 3.2))
        * 0.18 * in.props.z;

    let deep_tint = in.color * 0.14;
    let rim_col = mix(deep_tint, in.color * 1.15, fresnel);
    let hdr_rgb = (rim_col * (0.08 + fresnel * 1.15 + scan)) * glow_scale;

    // Whisper-sheer transparent interior (0.02), razor-sharp luminous edge border (up to 0.65)
    let alpha = clamp((0.02 + fresnel * 0.58 + scan * 0.25) * alpha_w, 0.0, 0.68);
    return vec4<f32>(hdr_rgb * alpha, alpha);
}
