// The jungle moon's water: moving waves, coloured by how deep it is (clear
// over the shallows, dark over the deeps), foam along the shore, and the
// sky in it at a low angle. Waves are worked out in the planet's own frame
// (`to_planet`), so they don't jump when the world is re-centred.
// params: x = depth to assume everywhere (0: the mesh's uv.x is the depth
// in metres, below 0 on land); y = wave strength; z = not drawn closer to
// the camera than this (the far sea, under the near cells' own water).
#import bevy_pbr::pbr_fragment::pbr_input_from_standard_material
#import bevy_pbr::mesh_view_bindings::{globals, view}

#ifdef PREPASS_PIPELINE
#import bevy_pbr::{
    prepass_io::{VertexOutput, FragmentOutput},
    pbr_deferred_functions::deferred_output,
}
#else
#import bevy_pbr::{
    forward_io::{VertexOutput, FragmentOutput},
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
}
#endif

@group(#{MATERIAL_BIND_GROUP}) @binding(100) var<uniform> to_planet: mat4x4<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(101) var<uniform> params: vec4<f32>;

// One travelling wave's slope: its direction (in the planet's frame),
// length, height and speed.
fn wave(p: vec3<f32>, t: f32, dir: vec3<f32>, len: f32, amp: f32, speed: f32) -> vec3<f32> {
    let k = 6.2831853 / len;
    let d = normalize(dir);
    return d * (amp * k * cos(dot(d, p) * k - t * speed * k));
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr_input = pbr_input_from_standard_material(in, is_front);

    let p = (to_planet * vec4<f32>(in.world_position.xyz, 1.0)).xyz;
    let cam = view.world_position;
    let dist = length(in.world_position.xyz - cam);
    if params.z > 0.0 && dist < params.z {
        discard;
    }
    var depth = params.x;
#ifdef VERTEX_UVS_A
    if params.x <= 0.0 {
        depth = in.uv.x;
    }
#endif
    if depth < -0.05 {
        discard;
    }
    let t = globals.time;

    // Up, here, in the planet's frame and the world's.
    let up_p = normalize(p);
    let rot = mat3x3<f32>(to_planet[0].xyz, to_planet[1].xyz, to_planet[2].xyz);
    let from_p = transpose(rot);

    // Waves: a long swell and a chop over it, fading with distance (far
    // off, ripples would only shimmer).
    var g = vec3<f32>(0.0);
    g += wave(p, t, vec3<f32>(1.0, 0.2, 0.4), 13.0, 0.10, 1.6);
    g += wave(p, t, vec3<f32>(-0.3, 0.5, 1.0), 7.0, 0.06, 1.3);
    g += wave(p, t, vec3<f32>(0.7, -1.0, 0.2), 3.1, 0.025, 1.0);
    g += wave(p, t, vec3<f32>(-1.0, -0.2, 0.6), 1.7, 0.012, 0.8);
    g += wave(p, t, vec3<f32>(0.2, 1.0, -0.8), 0.9, 0.006, 0.6);
    // Calmer in the shallows.
    let calm = clamp(depth / 2.0, 0.25, 1.0);
    let fade = 1.0 - smoothstep(40.0, 600.0, dist);
    g = (g - up_p * dot(g, up_p)) * params.y * calm * fade;
    var n = from_p * normalize(up_p - g);
    if !is_front {
        n = -n;
    }
    pbr_input.N = n;
    pbr_input.world_normal = n;

    // Colour and clarity by depth.
    let deep = 1.0 - exp(-max(depth, 0.0) / 4.5);
    var colour = mix(vec3<f32>(0.2, 0.6, 0.55), vec3<f32>(0.03, 0.19, 0.25), deep);
    var alpha = mix(0.3, 0.93, deep);
    // Foam along the shore, broken and moving.
    let lap = sin(dot(p, vec3<f32>(0.9, 0.3, 0.5)) * 1.7 + t * 1.3) * sin(dot(p, vec3<f32>(-0.4, 0.8, 0.6)) * 2.3 - t * 0.9);
    let foam = (1.0 - smoothstep(0.0, 0.7, depth)) * smoothstep(-0.3, 0.6, lap + (0.7 - depth));
    colour = mix(colour, vec3<f32>(0.85, 0.9, 0.88), foam * 0.8);
    alpha = max(alpha, foam * 0.85);

    // The sky in it, more at a low angle.
    let v = normalize(cam - in.world_position.xyz);
    let fres = pow(1.0 - clamp(abs(dot(n, v)), 0.0, 1.0), 5.0);
    let r = reflect(-v, n);
    let up_w = from_p * up_p;
    let elev = clamp(dot(r, up_w), 0.0, 1.0);
    let sky = mix(vec3<f32>(0.95, 0.62, 0.45), vec3<f32>(0.62, 0.42, 0.48), sqrt(elev));
    let shine = mix(0.04, 1.0, fres) * (1.0 - foam);
    alpha = mix(alpha, 1.0, fres * 0.8);

    // From underneath: you see out only looking up through it (the rest
    // is the surface's underside, lit from above).
    if !is_front {
        let look_up = clamp(dot(v, -n), 0.0, 1.0);
        colour = vec3<f32>(0.1, 0.36, 0.38);
        alpha = mix(0.97, 0.55, smoothstep(0.6, 0.95, look_up));
        pbr_input.material.base_color = vec4<f32>(colour, alpha);
        pbr_input.material.emissive = vec4<f32>(colour * 0.35, 0.0);
#ifdef PREPASS_PIPELINE
        return deferred_output(in, pbr_input);
#else
        var under: FragmentOutput;
        under.color = apply_pbr_lighting(pbr_input);
        under.color = main_pass_post_lighting_processing(pbr_input, under.color);
        return under;
#endif
    }
    pbr_input.material.base_color = vec4<f32>(colour, alpha);
    pbr_input.material.perceptual_roughness = mix(0.06, 0.6, foam);
    pbr_input.material.emissive = vec4<f32>(sky * shine * 0.5, 0.0);

#ifdef PREPASS_PIPELINE
    let out = deferred_output(in, pbr_input);
#else
    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr_input);
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
#endif
    return out;
}
