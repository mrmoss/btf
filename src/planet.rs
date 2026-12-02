//! The jungle moon as a whole world: terrain over the entire sphere (seas,
//! lowland jungle, plains, magenta highlands), a coarse global mesh for
//! seeing it from orbit, and a detailed, textured ground chunk that follows
//! you around near the surface, scattered with plants and rocks (CC0 models
//! from Poly Haven, scaled up into alien jungle).

use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor},
    light::NotShadowCaster,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};

use crate::{
    moon::{Surface, R},
    textures::fbm3,
};

pub struct PlanetPlugin;

impl Plugin for PlanetPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, build_globe.after(crate::moon::spawn_moon));
    }
}

/// Height above sea level (m) of the terrain in direction `n` (planet-local).
pub fn height(n: Vec3) -> f32 {
    // Gentle, walkable country: broad lowlands and shallow lakes, long
    // rolling rises, a few higher downs. No cliffs, no short bumps.
    let n = n.normalize_or(Vec3::Y);
    let ease = |x: f32, a: f32, b: f32| {
        let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let broad = (fbm3(n * 1.6 + 3.0, 4, 11) - 0.5) * 70.0;
    let rolls = (fbm3(n * 5.0, 3, 23) - 0.5) * 22.0;
    let downs = ease(fbm3(n * 3.0 + 9.0, 3, 29), 0.58, 0.75) * 30.0;
    let h = 9.0 + broad + rolls + downs;
    // The crash site sits on a broad, flat meadow.
    let d = n.angle_between(Vec3::Y) * R;
    let k = ease(d, 320.0, 740.0);
    6.0 + (h - 6.0) * k
}

/// Ground radius on any landable world: 0 is the jungle moon, others are in
/// [`crate::worlds`].
pub fn surface_radius_on(world: u8, n: Vec3) -> f32 {
    if world == 0 { surface_radius(n) } else { crate::worlds::surface_radius(world, n) }
}

/// Distance from the planet's centre to the ground in direction `n`.
pub fn surface_radius(n: Vec3) -> f32 {
    R + height(n).max(-60.0)
}

pub fn biome_color(n: Vec3, h: f32) -> Vec3 {
    let wet = fbm3(n * 9.0, 4, 31);
    let soil = Vec3::new(0.62, 0.42, 0.24);
    let jungle = Vec3::new(0.2, 0.42, 0.14);
    let plains = Vec3::new(0.5, 0.52, 0.22);
    let rock = Vec3::new(0.55, 0.22, 0.42);
    let sand = Vec3::new(0.78, 0.68, 0.48);
    let mut c = if h < 3.0 {
        sand
    } else if wet > 0.52 {
        jungle
    } else {
        plains.lerp(soil, ((0.52 - wet) * 4.0).clamp(0.0, 1.0))
    };
    c = c.lerp(rock, ((h - 38.0) / 25.0).clamp(0.0, 1.0));
    c * (0.85 + fbm3(n * 120.0, 2, 3) * 0.3)
}


#[derive(Resource)]
pub struct GlobeAssets {
    pub ground: Handle<StandardMaterial>,
}

/// Loads a Poly Haven texture set as a repeating material.
pub fn polyhaven_material(assets: &AssetServer, materials: &mut Assets<StandardMaterial>, id: &str, tint: Color) -> Handle<StandardMaterial> {
    let repeat = |s: &mut ImageLoaderSettings| {
        let mut d = ImageSamplerDescriptor::linear();
        d.set_address_mode(ImageAddressMode::Repeat);
        d.anisotropy_clamp = 8;
        s.sampler = ImageSampler::Descriptor(d);
    };
    let albedo: Handle<Image> = assets.load_with_settings(format!("polyhaven/{id}/albedo.png"), repeat);
    let normal: Handle<Image> = assets.load_with_settings(format!("polyhaven/{id}/normal.png"), move |s: &mut ImageLoaderSettings| {
        repeat(s);
        s.is_srgb = false;
    });
    materials.add(StandardMaterial {
        base_color: tint,
        base_color_texture: Some(albedo),
        normal_map_texture: Some(normal),
        perceptual_roughness: 0.9,
        ..default()
    })
}

pub fn scene(assets: &AssetServer, id: &str) -> Handle<Scene> {
    assets.load(GltfAssetLabel::Scene(0).from_asset(format!("polyhaven/{id}/{id}_1k.gltf")))
}

fn build_globe(
    mut commands: Commands,
    assets: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    moon: Single<Entity, With<Surface>>,
) {
    // Coarse cube-sphere for distance views, tucked a few metres under the
    // detailed chunk.
    // The same textured ground (and colours) as the cells laid near you, so
    // the two blend.
    let ground = polyhaven_material(&assets, &mut materials, "forest_ground_04", Color::WHITE);
    commands.spawn((Mesh3d(meshes.add(globe_mesh(96))), MeshMaterial3d(ground.clone()), Transform::default(), NotShadowCaster, ChildOf(*moon)));
    // Seas.
    let sea = materials.add(StandardMaterial {
        base_color: Color::srgb(0.08, 0.3, 0.36),
        perceptual_roughness: 0.08,
        reflectance: 0.6,
        ..default()
    });
    commands.spawn((Mesh3d(meshes.add(Sphere::new(R).mesh().uv(256, 128))), MeshMaterial3d(sea), Transform::default(), NotShadowCaster, ChildOf(*moon)));

    commands.insert_resource(GlobeAssets { ground });
}

fn globe_mesh(n: usize) -> Mesh {
    let faces = [Vec3::X, Vec3::NEG_X, Vec3::Y, Vec3::NEG_Y, Vec3::Z, Vec3::NEG_Z];
    let mut pos = Vec::new();
    let mut col = Vec::new();
    let mut idx = Vec::new();
    let mut uvs = Vec::new();
    for f in faces {
        let (u, v) = (f.any_orthonormal_vector(), f.cross(f.any_orthonormal_vector()));
        let base = pos.len() as u32;
        for j in 0..=n {
            for i in 0..=n {
                let a = i as f32 / n as f32 * 2.0 - 1.0;
                let b = j as f32 / n as f32 * 2.0 - 1.0;
                let d = (f + u * a + v * b).normalize();
                let h = height(d);
                // Just under the real ground: up close each cell of ground is
                // drawn in detail on top (see `moon::patch_at`); the terrain is
                // gentle enough that this coarse shell stays under it.
                pos.push((d * (R + h.max(-60.0) - 4.0)).to_array());
                let c = (biome_color(d, h) * 1.6).min(Vec3::ONE);
                col.push([c.x, c.y, c.z, 1.0]);
                let p = d * (R + h.max(-60.0));
                uvs.push([(p.x + p.z * 0.7) / 8.0, (p.y + p.z * 0.3) / 8.0]);
            }
        }
        let w = n as u32 + 1;
        for j in 0..n as u32 {
            for i in 0..n as u32 {
                let a = base + j * w + i;
                let (b, c, d) = (a + 1, a + w, a + w + 1);
                // Wind outward.
                let pa = Vec3::from(pos[a as usize]);
                let nrm = (Vec3::from(pos[b as usize]) - pa).cross(Vec3::from(pos[c as usize]) - pa);
                if nrm.dot(pa) > 0.0 {
                    idx.extend([a, b, c, b, d, c]);
                } else {
                    idx.extend([a, c, b, b, c, d]);
                }
            }
        }
    }
    let mut m = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
    m.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos);
    m.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    m.insert_attribute(Mesh::ATTRIBUTE_COLOR, col);
    m.insert_indices(Indices::U32(idx));
    m.compute_smooth_normals();
    m
}



