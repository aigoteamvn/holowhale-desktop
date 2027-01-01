// Glowing holographic whale skeleton, ribs, spine, skull, and neon wireframe shader.

struct FrameUniforms {
    view_proj: mat4x4<f32>,
    model: mat4x4<f32>,
    camera_pos: vec4<f32>,
    forward_dir: vec4<f32>,
    anim: vec4<f32>,
    params: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> u: FrameUniforms;

struct LineVertexIn {
    @location(0) position: vec3<f32>,
    @location(1) color: vec3<f32>,
    /// x = longitudinal t (0..1), y = part_id (0=body, +-1=fin), z = glow/alpha weight
    @location(2) attrib: vec3<f32>,
};

struct LineVertexOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) color: vec3<f32>,
    @location(1) attrib: vec3<f32>,
};

fn deform_whale_point(pos: vec3<f32>, part_id: f32) -> vec3<f32> {
    var p = pos;
    let t = clamp((1.0 - p.x) * 0.5, 0.0, 1.0);
    let amp = 0.015 + 0.19 * pow(t, 1.85);
    let wave = sin(u.anim.y - t * 4.3);
    p.y += wave * amp;

    if (u.params.x > 0.5) {
        p.z += sin(u.anim.y * 0.5 - t * 2.1) * 0.028 * t;
    }

    if (abs(part_id) > 0.5) {
        let fin_span = clamp((0.36 - p.x) * 2.2, 0.0, 1.0);
        let flap = sin(u.anim.z - fin_span * 1.4) * 0.11 * fin_span;
        p.y += flap;
        p.z += cos(u.anim.z - fin_span * 1.1) * 0.035 * fin_span * sign(part_id);
    }
    return p;
}

@vertex
fn vs_main(in: LineVertexIn) -> LineVertexOut {
    let deformed = deform_whale_point(in.position, in.attrib.y);
    let world4 = u.model * vec4<f32>(deformed, 1.0);

    var out: LineVertexOut;
    out.clip_pos = u.view_proj * world4;
    out.color = in.color;
    out.attrib = in.attrib;
    return out;
}

@fragment
fn fs_main(in: LineVertexOut) -> @location(0) vec4<f32> {
    // Subtle bioluminescent wave travelling nose-to-tail along spine and ribs
    let pulse = 0.86 + 0.22 * sin(u.anim.x * 3.1 - in.attrib.x * 9.0);
    let glow_scale = 0.75 + u.anim.w * 1.15;
    let intensity = in.attrib.z * pulse * glow_scale;
    let alpha = clamp(in.attrib.z * 0.95, 0.0, 1.0);
    return vec4<f32>(in.color * intensity, alpha);
}
