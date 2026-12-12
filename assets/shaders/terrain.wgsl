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
@group(#{MATERIAL_BIND_GROUP}) @binding(109) var<uniform> world: vec4<f32>;

fn grey(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.3, 0.55, 0.15));
}

// Contrast round a middle grey.
fn punch(c: vec3<f32>, k: f32) -> vec3<f32> {
    return clamp((c - vec3<f32>(0.45)) * k + vec3<f32>(0.45), vec3<f32>(0.0), vec3<f32>(1.3));
}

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

    let w = weights / max(weights.x + weights.y + weights.z + weights.w, 0.001);
    let up = dot(normalize((to_planet * vec4<f32>(in.world_normal, 0.0)).xyz), normalize(p));
    let r = length(p);
    let kind = i32(world.x + 0.5);
    if kind == 1 {
        // Rime. Fresh snow, faintly blue in its hollows; wind-packed snow,
        // greyer; glacier ice, the cracked stone's pattern turned to deep
        // blue fractures in clear ice; dark rock, dusted with snow on every
        // face that looks up.
        let s0 = tri(sand_t, sand_s, p, a);
        let sg = grey(punch(s0, 2.2));
        let snow = mix(vec3<f32>(0.62, 0.7, 0.86), vec3<f32>(0.95, 0.96, 0.98), smoothstep(0.2, 0.8, sg));
        let s1 = tri(grass_t, grass_s, p, a);
        let packed = vec3<f32>(grey(punch(s1, 1.8))) * vec3<f32>(0.78, 0.83, 0.92);
        let ig = grey(tri(forest_t, forest_s, p, a));
        let ice = mix(vec3<f32>(0.08, 0.26, 0.42), vec3<f32>(0.55, 0.78, 0.92), smoothstep(0.25, 0.75, ig));
        let rg = grey(punch(tri(rock_t, rock_s, p, a), 1.6));
        let rock = mix(vec3<f32>(rg) * vec3<f32>(0.62, 0.66, 0.74), snow, smoothstep(0.86, 0.97, up) * 0.85);
        pbr_input.material.base_color = vec4<f32>(snow * w.x + packed * w.y + ice * w.z + rock * w.w, 1.0);
        // Ice shines; snow has a little sparkle of sheen; rock is dull.
        pbr_input.material.perceptual_roughness = 0.75 * w.x + 0.8 * w.y + 0.12 * w.z + 0.9 * w.w;
        pbr_input.material.reflectance = vec3<f32>(0.25 * w.x + 0.2 * w.y + 0.6 * w.z + 0.05 * w.w);
    } else if kind == 2 {
        // Cinder. Ash, grey-black; scoria, rust and black clinker; fresh
        // flows of black rock whose cracks still glow; the old crags.
        let ash = vec3<f32>(grey(punch(tri(sand_t, sand_s, p, a), 1.5))) * vec3<f32>(0.2, 0.2, 0.21);
        let sc = tri(grass_t, grass_s, p, a);
        let scoria = mix(vec3<f32>(0.07, 0.05, 0.05), vec3<f32>(0.42, 0.17, 0.09), grey(sc)) * 1.1;
        let fl = tri(forest_t, forest_s, p, a);
        let fg = grey(fl);
        let flow = vec3<f32>(fg) * vec3<f32>(0.32, 0.3, 0.3);
        let cg = grey(punch(tri(rock_t, rock_s, p * 0.6, a), 1.8));
        let layer = sin(r * 0.8 + sin(r * 0.09) * 3.0) * 0.5 + 0.5;
        let crag = vec3<f32>(cg) * mix(vec3<f32>(0.2, 0.18, 0.18), vec3<f32>(0.34, 0.24, 0.2), layer);
        pbr_input.material.base_color = vec4<f32>(ash * w.x + scoria * w.y + flow * w.z + crag * w.w, 1.0);
        // The flows' cracks: the darkest lines of the stone glow, more so
        // the deeper in the flow, breathing slowly.
        let crack = smoothstep(0.16, 0.05, fg) * smoothstep(0.35, 0.9, w.z);
        let breathe = 0.75 + 0.25 * sin(r * 0.05 + p.x * 0.02 + world.y * 1.3);
        pbr_input.material.emissive = vec4<f32>(vec3<f32>(9.0, 2.2, 0.3) * crack * breathe, 1.0);
        pbr_input.material.perceptual_roughness = 0.95 - 0.35 * w.z;
        pbr_input.material.reflectance = vec3<f32>(0.04 + 0.1 * w.z);
    } else if kind == 3 {
        // Ochre. Wind-rippled sand, warm ochre; dry pans cracked into
        // plates; gravel plains; sandstone in bands of rust and cream.
        let sd = tri(sand_t, sand_s, p, a);
        let sand = mix(vec3<f32>(0.62, 0.4, 0.22), vec3<f32>(0.95, 0.72, 0.46), smoothstep(0.3, 0.75, grey(sd)));
        let pan = tri(grass_t, grass_s, p, a) * vec3<f32>(1.05, 0.92, 0.8);
        let gravel = tri(forest_t, forest_s, p, a) * vec3<f32>(1.08, 0.92, 0.78);
        let rg = punch(tri(rock_t, rock_s, p * 0.7, a), 1.4);
        let layer = sin(r * 0.6 + sin(r * 0.05) * 5.0) * 0.5 + 0.5;
        let fine = sin(r * 3.1 + p.x * 0.013) * 0.5 + 0.5;
        let bands = mix(vec3<f32>(0.62, 0.3, 0.18), vec3<f32>(0.95, 0.78, 0.55), layer) * (0.85 + fine * 0.2);
        let rock = vec3<f32>(grey(rg)) * bands * 1.4;
        pbr_input.material.base_color = vec4<f32>(sand * w.x + pan * w.y + gravel * w.z + rock * w.w, 1.0);
    } else {

    // (Red laterite, bleached pale: a pebbly beach.)
    let lat = tri(sand_t, sand_s, p, a);
    let sand = vec3<f32>(dot(lat, vec3<f32>(0.4, 0.4, 0.2))) * vec3<f32>(1.05, 0.9, 0.68) + vec3<f32>(0.2, 0.16, 0.1);
    let grass = tri(grass_t, grass_s, p, a) * vec3<f32>(0.92, 1.04, 0.9);
    let forest = tri(forest_t, forest_s, p, a) * vec3<f32>(0.85, 1.0, 0.8);
    // Rock: the stone's grain, sharpened, in layers by height (strata down
    // every cliff and canyon wall, mauve and rust).
    let grain = clamp((tri(rock_t, rock_s, p, a) - vec3<f32>(0.42)) * 2.4 + vec3<f32>(0.5), vec3<f32>(0.0), vec3<f32>(1.2));
    let layer = sin(r * 0.55 + sin(r * 0.071) * 4.0) * 0.5 + 0.5;
    let fine = sin(r * 2.3 + p.x * 0.01) * 0.5 + 0.5;
    let strata = mix(vec3<f32>(0.5, 0.36, 0.4), vec3<f32>(0.6, 0.38, 0.26), layer) * (0.85 + fine * 0.2);
    let rock = grain * strata;
    let c = sand * w.x + grass * w.y + forest * w.z + rock * w.w;
    pbr_input.material.base_color = vec4<f32>(c, 1.0);
    }

#ifdef PREPASS_PIPELINE
    let out = deferred_output(in, pbr_input);
#else
    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr_input);
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
#endif
    return out;
}
