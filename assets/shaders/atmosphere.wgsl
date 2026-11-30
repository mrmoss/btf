// Planet atmosphere shell: brightest at the limb, fading to nothing face-on.
#import bevy_pbr::{forward_io::VertexOutput, mesh_view_bindings::view}

@group(#{MATERIAL_BIND_GROUP}) @binding(0) var<uniform> color: vec4<f32>;

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let v = normalize(view.world_position.xyz - in.world_position.xyz);
    let n = normalize(in.world_normal);
    let rim = 1.0 - abs(dot(n, v));
    let a = pow(rim, 2.5) * color.a;
    return vec4<f32>(color.rgb * a, a);
}
