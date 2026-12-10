// A world's ground: sand, grass, jungle floor and rock, blended by the
// weights in the vertex colour (r sand, g grass, b jungle, a rock), each
// texture projected from three sides in the planet's own frame (`to_planet`
// takes the world's frame there; it's kept up to date as the world is
// re-centred), so nothing stretches on slopes and the ground doesn't swim.
#import bevy_pbr::pbr_fragment::pbr_input_from_standard_material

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

@group(#{MATERIAL_BIND_GROUP}) @binding(100) var sand_t: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(101) var sand_s: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(102) var grass_t: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(103) var grass_s: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(104) var forest_t: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(105) var forest_s: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(106) var rock_t: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(107) var rock_s: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(108) var<uniform> to_planet: mat4x4<f32>;

fn tri(t: texture_2d<f32>, s: sampler, p: vec3<f32>, w: vec3<f32>) -> vec3<f32> {
    // Close detail, and a much larger copy over it to break the repeats.
    let near = textureSample(t, s, p.yz * 0.17).rgb * w.x + textureSample(t, s, p.xz * 0.17).rgb * w.y + textureSample(t, s, p.xy * 0.17).rgb * w.z;
    let far = textureSample(t, s, p.yz * 0.023).rgb * w.x + textureSample(t, s, p.xz * 0.023).rgb * w.y + textureSample(t, s, p.xy * 0.023).rgb * w.z;
    return mix(near, far, 0.35) * 1.05;
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr_input = pbr_input_from_standard_material(in, is_front);

    let p = (to_planet * vec4<f32>(in.world_position.xyz, 1.0)).xyz;
    var weights = vec4<f32>(0.0, 1.0, 0.0, 0.0);
#ifdef VERTEX_COLORS
    weights = in.color;
#endif
    // Which sides to project from: by the surface's facing (in the
    // planet's frame), sharpened.
    var a = abs(normalize((to_planet * vec4<f32>(in.world_normal, 0.0)).xyz));
    a = a * a * a * a;
    a = a / (a.x + a.y + a.z);

    // (Red laterite, bleached pale: a pebbly beach.)
    let lat = tri(sand_t, sand_s, p, a);
    let sand = vec3<f32>(dot(lat, vec3<f32>(0.4, 0.4, 0.2))) * vec3<f32>(1.05, 0.9, 0.68) + vec3<f32>(0.2, 0.16, 0.1);
    let grass = tri(grass_t, grass_s, p, a) * vec3<f32>(0.92, 1.04, 0.9);
    let forest = tri(forest_t, forest_s, p, a) * vec3<f32>(0.85, 1.0, 0.8);
    // Rock: the stone's grain, sharpened, in layers by height (strata down
    // every cliff and canyon wall, mauve and rust).
    let grain = clamp((tri(rock_t, rock_s, p, a) - vec3<f32>(0.42)) * 2.4 + vec3<f32>(0.5), vec3<f32>(0.0), vec3<f32>(1.2));
    let r = length(p);
    let layer = sin(r * 0.55 + sin(r * 0.071) * 4.0) * 0.5 + 0.5;
    let fine = sin(r * 2.3 + p.x * 0.01) * 0.5 + 0.5;
    let strata = mix(vec3<f32>(0.5, 0.36, 0.4), vec3<f32>(0.6, 0.38, 0.26), layer) * (0.85 + fine * 0.2);
    let rock = grain * strata;
    let w = weights / max(weights.x + weights.y + weights.z + weights.w, 0.001);
    let c = sand * w.x + grass * w.y + forest * w.z + rock * w.w;
    pbr_input.material.base_color = vec4<f32>(c, 1.0);

#ifdef PREPASS_PIPELINE
    let out = deferred_output(in, pbr_input);
#else
    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr_input);
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
#endif
    return out;
}
