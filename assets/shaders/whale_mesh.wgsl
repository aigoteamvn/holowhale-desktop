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

    // Sharp holographic Fresnel edge glow so interior remains translucent for ribs/spine
    let fresnel = pow(1.0 - clamp(ndotv, 0.0, 1.0), 2.15);

    // Flowing holographic scanlines and bioluminescent energy veins
    let t = in.attrib.x;
    let flow = 0.5 + 0.5 * sin(t * 24.0 - u.anim.x * 4.2);
    let scan = 0.5 + 0.5 * sin(in.local_pos.y * 55.0 + u.anim.x * 2.0);
    let pulse = 0.78 + 0.22 * sin(u.anim.x * 2.3 - t * 5.5);

    let deep_blue = vec3<f32>(0.01, 0.20, 0.85);
    let cyan = vec3<f32>(0.0, 0.85, 1.0);
    let white_cyan = vec3<f32>(0.65, 0.98, 1.0);

    var color = mix(deep_blue, cyan, fresnel * 0.88 + flow * 0.18);
    color = mix(color, white_cyan, pow(fresnel, 3.2) * 0.72);

    // Subtle energy contour bands; keep interior low-intensity so glowing ribs & spine pop clearly
    let band_boost = smoothstep(0.86, 1.0, flow) * 0.18 + smoothstep(0.92, 1.0, scan) * 0.08;
    let glow_scale = 0.40 + u.anim.w * 0.65;
    let hdr_rgb = (color * (0.14 + fresnel * 0.78 + band_boost)) * pulse * glow_scale * in.attrib.z;

    // Translucent holographic glass interior (0.05..0.12), luminous neon rim (up to 0.58)
    let alpha = clamp((0.05 + fresnel * 0.46 + band_boost * 0.10) * in.attrib.z, 0.0, 0.62);
    return vec4<f32>(hdr_rgb * alpha, alpha);
}
