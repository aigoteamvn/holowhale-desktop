// Translucent holographic whale body mesh shader (Mode A silhouette & Mode B 3D mesh).
// Applies organic dorso-ventral swimming undulation and pectoral flipper flapping on the GPU.

struct FrameUniforms {
    view_proj: mat4x4<f32>,
    model: mat4x4<f32>,
    camera_pos: vec4<f32>,
    forward_dir: vec4<f32>,
    /// x = time, y = swim_phase, z = fin_phase, w = glow_intensity (0..1)
    anim: vec4<f32>,
    /// x = mode (0.0 = 2D, 1.0 = 3D), y = whale_scale, z = aspect, w = speed_world
    params: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> u: FrameUniforms;

struct VertexIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    /// x = longitudinal t (0=snout..1=tail), y = part_id (0=body, 1=right fin, -1=left fin), z = intensity
    @location(2) attrib: vec3<f32>,
};

struct VertexOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) local_pos: vec3<f32>,
    @location(3) attrib: vec3<f32>,
};

fn deform_whale_point(pos: vec3<f32>, part_id: f32) -> vec3<f32> {
    var p = pos;
    let t = clamp((1.0 - p.x) * 0.5, 0.0, 1.0);
    // Natural vertical whale tail wave (dorso-ventral stroke)
    let amp = 0.015 + 0.19 * pow(t, 1.85);
    let wave = sin(u.anim.y - t * 4.3);
    p.y += wave * amp;

    // Subtle lateral glide in 3D mode
    if (u.params.x > 0.5) {
        p.z += sin(u.anim.y * 0.5 - t * 2.1) * 0.028 * t;
    }

    // Pectoral flipper graceful sweeping flap
    if (abs(part_id) > 0.5) {
        let fin_span = clamp((0.36 - p.x) * 2.2, 0.0, 1.0);
        let flap = sin(u.anim.z - fin_span * 1.4) * 0.11 * fin_span;
        p.y += flap;
        p.z += cos(u.anim.z - fin_span * 1.1) * 0.035 * fin_span * sign(part_id);
    }
    return p;
}

@vertex
fn vs_main(in: VertexIn) -> VertexOut {
    let deformed = deform_whale_point(in.position, in.attrib.y);
    let world4 = u.model * vec4<f32>(deformed, 1.0);

    // Approximate deformed normal via small longitudinal tangent tilt
    let t = clamp((1.0 - in.position.x) * 0.5, 0.0, 1.0);
    let amp = 0.015 + 0.19 * pow(t, 1.85);
    let dy_dx = 2.15 * amp * cos(u.anim.y - t * 4.3);
    var n_local = normalize(in.normal + vec3<f32>(-dy_dx * in.normal.y, 0.0, 0.0));
    let world_n = normalize((u.model * vec4<f32>(n_local, 0.0)).xyz);

    var out: VertexOut;
    out.clip_pos = u.view_proj * world4;
    out.world_pos = world4.xyz;
    out.world_normal = world_n;
    out.local_pos = deformed;
    out.attrib = in.attrib;
    return out;
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    let view_dir = normalize(u.camera_pos.xyz - in.world_pos);
    let n = normalize(in.world_normal);
    let ndotv = abs(dot(n, view_dir));

    // Ultra-crisp Fresnel silhouette rim so interior stays crystal-clear & airy
    // like starry dark glass (matching the ethereal reference look)
    let fresnel = pow(1.0 - clamp(ndotv, 0.0, 1.0), 3.1);

    let t = in.attrib.x;
    let pulse = 0.88 + 0.12 * sin(u.anim.x * 2.2 - t * 5.0);

    // Hero turquoise-cyan under-glow specifically along the ventral jaw & throat (t < 0.48, y < 0)
    let jaw_zone = (1.0 - smoothstep(0.18, 0.52, t)) * smoothstep(0.01, -0.10, in.local_pos.y);

    let deep_indigo = vec3<f32>(0.02, 0.10, 0.34);
    let cobalt_rim = vec3<f32>(0.16, 0.52, 1.0);
    let jaw_cyan = vec3<f32>(0.02, 0.96, 1.0);

    var color = mix(deep_indigo, cobalt_rim, fresnel * 0.92);
    color = mix(color, jaw_cyan, clamp(jaw_zone * (0.45 + fresnel * 1.15), 0.0, 1.0));

    let glow_scale = 0.48 + u.anim.w * 0.62;
    let rim_strength = 0.05 + fresnel * (0.72 + jaw_zone * 0.95);
    let hdr_rgb = color * rim_strength * pulse * glow_scale * in.attrib.z;

    // Whisper-sheer body interior (0.03), crisp glowing neon silhouette rim (up to 0.68 on jaw)
    let alpha = clamp((0.03 + fresnel * (0.42 + jaw_zone * 0.38)) * in.attrib.z, 0.0, 0.72);
    return vec4<f32>(hdr_rgb * alpha, alpha);
}
