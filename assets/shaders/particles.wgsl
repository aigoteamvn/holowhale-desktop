// GPU-instanced bioluminescent particle shader.
// Animates body-surface particles, wake/fin trails, and ambient stardust purely on the GPU.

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

struct QuadVertex {
    @location(0) corner: vec2<f32>,
};

struct ParticleInstance {
    @location(1) position: vec3<f32>,
    @location(2) velocity: vec3<f32>,
    @location(3) color: vec3<f32>,
    /// x = lifetime, y = size, z = opacity, w = glow_intensity
    @location(4) props: vec4<f32>,
    /// x = phase, y = kind (0=surface, 1=trail, 2=ambient), z = part_id, w = longitudinal t
    @location(5) attrib: vec4<f32>,
};

struct ParticleOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec3<f32>,
    @location(2) alpha: f32,
    @location(3) glow: f32,
};

fn deform_whale_point(pos: vec3<f32>, part_id: f32, swim_phase: f32, fin_phase: f32) -> vec3<f32> {
    var p = pos;
    let t = clamp((1.0 - p.x) * 0.5, 0.0, 1.0);
    let amp = 0.015 + 0.19 * pow(t, 1.85);
    p.y += sin(swim_phase - t * 4.3) * amp;

    if (u.params.x > 0.5) {
        p.z += sin(swim_phase * 0.5 - t * 2.1) * 0.028 * t;
    }

    if (abs(part_id) > 0.5) {
        let fin_span = clamp((0.36 - p.x) * 2.2, 0.0, 1.0);
        p.y += sin(fin_phase - fin_span * 1.4) * 0.11 * fin_span;
        p.z += cos(fin_phase - fin_span * 1.1) * 0.035 * fin_span * sign(part_id);
    }
    return p;
}

@vertex
fn vs_main(quad: QuadVertex, inst: ParticleInstance) -> ParticleOut {
    let time = u.anim.x;
    let swim_phase = u.anim.y;
    let fin_phase = u.anim.z;
    let glow_setting = u.anim.w;
    let is_3d = u.params.x > 0.5;
    let whale_scale = u.params.y;
    let aspect = u.params.z;

    let lifetime = max(inst.props.x, 0.2);
    let base_size = inst.props.y;
    let base_opacity = inst.props.z;
    let base_glow = inst.props.w;

    let phase = inst.attrib.x;
    let kind = inst.attrib.y;
    let part_id = inst.attrib.z;
    let long_t = inst.attrib.w;

    var world_pos: vec3<f32>;
    var alpha = base_opacity;
    var size = base_size;

    if (kind < 0.5) {
        // Kind 0: Body & skeletal bioluminescent surface particles
        let p_local = deform_whale_point(inst.position, part_id, swim_phase, fin_phase);
        // Subtle breathing micro-shimmer along normal/velocity
        let shimmer = sin(time * 3.4 + phase * 6.28318) * 0.008;
        let world4 = u.model * vec4<f32>(p_local + inst.velocity * shimmer, 1.0);
        world_pos = world4.xyz;

        let wave_pulse = 0.62 + 0.38 * sin(time * 2.8 - long_t * 7.5 + phase * 6.28318);
        alpha *= wave_pulse;
        size *= 0.85 + 0.35 * wave_pulse;
    } else if (kind < 1.5) {
        // Kind 1: Streaming wake & fin-tip particle trails
        let age = fract(time / lifetime + phase);
        // Evaluate emitter position slightly lagged in swim phase so trail undulates like a real wake
        let emit_swim_phase = swim_phase - age * 2.4;
        let emit_fin_phase = fin_phase - age * 1.6;
        let emit_local = deform_whale_point(inst.position, part_id, emit_swim_phase, emit_fin_phase);

        // Drift backward in whale-local space (-X) with organic curl turbulence
        let trail_len = 0.95 + 0.65 * inst.props.x;
        let swirl = vec3<f32>(
            -age * trail_len,
            sin(age * 7.0 + phase * 18.0 + time * 1.4) * 0.08 * age + inst.velocity.y * age * 0.45,
            cos(age * 6.2 + phase * 13.0 + time * 1.1) * 0.08 * age + inst.velocity.z * age * 0.45
        );
        let world4 = u.model * vec4<f32>(emit_local + swirl, 1.0);
        world_pos = world4.xyz;

        let fade_in = smoothstep(0.0, 0.08, age);
        let fade_out = pow(1.0 - age, 1.65);
        alpha *= fade_in * fade_out;
        size *= (0.45 + 0.95 * (1.0 - age));
    } else {
        // Kind 2: Subtle floating bioluminescent stardust in the whale's aura
        let drift = vec3<f32>(
            sin(time * 0.35 + phase * 6.28318) * 0.45,
            cos(time * 0.42 + phase * 11.3) * 0.25,
            sin(time * 0.29 + phase * 8.7) * 0.35
        );
        let local_aura = inst.position + drift;
        let world4 = u.model * vec4<f32>(local_aura, 1.0);
        world_pos = world4.xyz;

        let twinkle = 0.25 + 0.75 * pow(0.5 + 0.5 * sin(time * 2.1 + phase * 19.0), 2.0);
        alpha *= twinkle;
    }

    // Project center to clip space and expand billboard quad directly in NDC for crisp pixels
    let clip_center = u.view_proj * vec4<f32>(world_pos, 1.0);
    let persp_w = max(clip_center.w, 0.1);
    let ndc_radius_y = (size * whale_scale * (select(1.0, 1.65, is_3d))) / persp_w;
    let ndc_offset = vec2<f32>(quad.corner.x * (ndc_radius_y / max(aspect, 0.1)), quad.corner.y * ndc_radius_y);

    var out: ParticleOut;
    out.clip_pos = vec4<f32>(
        clip_center.xy + ndc_offset * clip_center.w,
        clip_center.z,
        clip_center.w
    );
    out.uv = quad.corner;
    out.color = inst.color;
    out.alpha = alpha;
    out.glow = base_glow * (0.38 + glow_setting * 0.68);
    return out;
}

@fragment
fn fs_main(in: ParticleOut) -> @location(0) vec4<f32> {
    let r2 = dot(in.uv, in.uv);
    if (r2 > 1.0) {
        discard;
    }
    let r = sqrt(r2);
    // Crisp luminous pinpoint core + delicate cyan aura (avoids over-blooming the ribcage)
    let core = exp(-r2 * 14.0);
    let halo = pow(1.0 - r, 2.8) * 0.36;
    let shape = core + halo;

    let col = mix(in.color, vec3<f32>(0.78, 0.99, 1.0), core * 0.45);
    let alpha = clamp(shape * in.alpha * 0.72, 0.0, 0.95);
    let hdr_rgb = col * shape * in.alpha * in.glow * 0.45;
    return vec4<f32>(hdr_rgb, alpha);
}
