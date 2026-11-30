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
    player::PlayerCamera,
    textures::{fbm3, hash3},
};

pub struct PlanetPlugin;

impl Plugin for PlanetPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Chunk>()
            .add_systems(Startup, build_globe.after(crate::moon::spawn_moon))
            .add_systems(Update, follow_chunk);
    }
}

/// Height above sea level (m) of the terrain in direction `n` (planet-local).
pub fn height(n: Vec3) -> f32 {
    let n = n.normalize_or(Vec3::Y);
    let cont = fbm3(n * 2.2 + 3.0, 5, 11) - 0.47;
    let ridge = 1.0 - (fbm3(n * 7.0, 4, 23) * 2.0 - 1.0).abs();
    let mountains = ridge.powi(3) * 170.0 * ((cont + 0.05) * 6.0).clamp(0.0, 1.0);
    let detail = (fbm3(n * 60.0, 3, 5) - 0.5) * 8.0;
    let h = cont * 320.0 + mountains + detail;
    // The colony site sits on a broad, flat plateau.
    let d = n.angle_between(Vec3::Y) * R;
    let k = ((d - 320.0) / 420.0).clamp(0.0, 1.0);
    let k = k * k * (3.0 - 2.0 * k);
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

fn biome_color(n: Vec3, h: f32) -> Vec3 {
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
    c = c.lerp(rock, ((h - 70.0) / 60.0).clamp(0.0, 1.0));
    c * (0.85 + fbm3(n * 120.0, 2, 3) * 0.3)
}

/// Biome name for scatter decisions.
#[derive(Clone, Copy, PartialEq)]
enum Biome {
    Shore,
    Jungle,
    Plains,
    Highland,
}

fn biome(n: Vec3, h: f32) -> Biome {
    if h < 4.0 {
        Biome::Shore
    } else if h > 80.0 {
        Biome::Highland
    } else if fbm3(n * 9.0, 4, 31) > 0.52 {
        Biome::Jungle
    } else {
        Biome::Plains
    }
}

#[derive(Resource, Default)]
struct Chunk {
    center: Option<Vec3>,
    entity: Option<Entity>,
}

#[derive(Resource)]
struct GlobeAssets {
    ground: Handle<StandardMaterial>,
    scenes: Vec<(&'static str, Handle<Scene>)>,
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
    let globe = materials.add(StandardMaterial { base_color: Color::WHITE, perceptual_roughness: 0.95, ..default() });
    commands.spawn((Mesh3d(meshes.add(globe_mesh(96))), MeshMaterial3d(globe), Transform::default(), NotShadowCaster, ChildOf(*moon)));
    // Seas.
    let sea = materials.add(StandardMaterial {
        base_color: Color::srgb(0.08, 0.3, 0.36),
        perceptual_roughness: 0.08,
        reflectance: 0.6,
        ..default()
    });
    commands.spawn((Mesh3d(meshes.add(Sphere::new(R).mesh().uv(256, 128))), MeshMaterial3d(sea), Transform::default(), NotShadowCaster, ChildOf(*moon)));

    let ground = polyhaven_material(&assets, &mut materials, "forest_ground_04", Color::WHITE);
    let scenes = ["fern_02", "shrub_03", "shrub_sorrel_01", "calathea_orbifolia_01", "anthurium_botany_01", "moon_rock_01", "moon_rock_03", "moon_rock_05", "rock_09"]
        .into_iter()
        .map(|id| (id, scene(&assets, id)))
        .collect();
    commands.insert_resource(GlobeAssets { ground, scenes });
}

fn globe_mesh(n: usize) -> Mesh {
    let faces = [Vec3::X, Vec3::NEG_X, Vec3::Y, Vec3::NEG_Y, Vec3::Z, Vec3::NEG_Z];
    let mut pos = Vec::new();
    let mut col = Vec::new();
    let mut idx = Vec::new();
    for f in faces {
        let (u, v) = (f.any_orthonormal_vector(), f.cross(f.any_orthonormal_vector()));
        let base = pos.len() as u32;
        for j in 0..=n {
            for i in 0..=n {
                let a = i as f32 / n as f32 * 2.0 - 1.0;
                let b = j as f32 / n as f32 * 2.0 - 1.0;
                let d = (f + u * a + v * b).normalize();
                let h = height(d);
                pos.push((d * (R + h.max(-60.0) - 5.0)).to_array());
                let c = biome_color(d, h);
                col.push([c.x, c.y, c.z, 1.0]);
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
    let uvs = vec![[0.0f32, 0.0]; pos.len()];
    let mut m = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
    m.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos);
    m.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    m.insert_attribute(Mesh::ATTRIBUTE_COLOR, col);
    m.insert_indices(Indices::U32(idx));
    m.compute_smooth_normals();
    m
}

const CHUNK_CELLS: usize = 150;
const CHUNK_SPACING: f32 = 3.2;

/// Detailed ground around `center` (a planet-local surface direction).
fn chunk_mesh(center: Vec3) -> Mesh {
    let n0 = center.normalize();
    let t1 = n0.any_orthonormal_vector();
    let t2 = n0.cross(t1);
    let half = CHUNK_CELLS as f32 * CHUNK_SPACING * 0.5;
    let mut pos = Vec::new();
    let mut uv = Vec::new();
    let mut col = Vec::new();
    for j in 0..=CHUNK_CELLS {
        for i in 0..=CHUNK_CELLS {
            let a = i as f32 * CHUNK_SPACING - half;
            let b = j as f32 * CHUNK_SPACING - half;
            let d = (n0 * R + t1 * a + t2 * b).normalize();
            let h = height(d);
            let p = d * (R + h.max(-60.0));
            pos.push(p.to_array());
            // UVs from absolute surface position so tiles don't swim between chunks.
            uv.push([p.dot(t1) / 6.0, p.dot(t2) / 6.0]);
            let c = biome_color(d, h) * 1.6;
            col.push([c.x.min(1.0), c.y.min(1.0), c.z.min(1.0), 1.0]);
        }
    }
    let w = CHUNK_CELLS as u32 + 1;
    let mut idx = Vec::new();
    for j in 0..CHUNK_CELLS as u32 {
        for i in 0..CHUNK_CELLS as u32 {
            let a = j * w + i;
            let (b, c, d) = (a + 1, a + w, a + w + 1);
            let pa = Vec3::from(pos[a as usize]);
            let nrm = (Vec3::from(pos[b as usize]) - pa).cross(Vec3::from(pos[c as usize]) - pa);
            if nrm.dot(pa) > 0.0 {
                idx.extend([a, b, c, b, d, c]);
            } else {
                idx.extend([a, c, b, b, c, d]);
            }
        }
    }
    let mut m = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
    m.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos);
    m.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv);
    m.insert_attribute(Mesh::ATTRIBUTE_COLOR, col);
    m.insert_indices(Indices::U32(idx));
    m.compute_smooth_normals();
    let _ = m.generate_tangents();
    m
}

/// Rebuilds the detailed ground (and its plants) around the camera.
fn follow_chunk(
    mut commands: Commands,
    mut chunk: ResMut<Chunk>,
    ga: Option<Res<GlobeAssets>>,
    mut meshes: ResMut<Assets<Mesh>>,
    camera: Single<&GlobalTransform, With<PlayerCamera>>,
    moon: Single<(Entity, &GlobalTransform), With<Surface>>,
) {
    let Some(ga) = ga else { return };
    let (moon_e, moon_gt) = *moon;
    let local = moon_gt.affine().inverse().transform_point3(camera.translation());
    let altitude = local.length() - R;
    if altitude > 2500.0 {
        if let Some(e) = chunk.entity.take() {
            commands.entity(e).despawn();
            chunk.center = None;
        }
        return;
    }
    let here = local.normalize() * R;
    if chunk.center.is_some_and(|c| c.distance(here) < 140.0) {
        return;
    }
    if let Some(e) = chunk.entity.take() {
        commands.entity(e).despawn();
    }
    let root = commands
        .spawn((Mesh3d(meshes.add(chunk_mesh(here))), MeshMaterial3d(ga.ground.clone()), Transform::default(), Visibility::default(), ChildOf(moon_e)))
        .id();
    // Scatter plants and rocks on a jittered grid, by biome. The site has its own.
    let n0 = here.normalize();
    let t1 = n0.any_orthonormal_vector();
    let t2 = n0.cross(t1);
    let cell = 18.0;
    let span = CHUNK_CELLS as f32 * CHUNK_SPACING * 0.5 - 10.0;
    // Snap the grid to absolute coordinates so scatter is stable between chunks.
    let gx0 = (here.dot(t1) / cell).floor() as i32;
    let gy0 = (here.dot(t2) / cell).floor() as i32;
    let reach = (span / cell) as i32;
    for gy in -reach..=reach {
        for gx in -reach..=reach {
            let (cx, cy) = (gx0 + gx, gy0 + gy);
            let h = |k: i32| hash3(cx, cy, k, 77);
            let a = (cx as f32 + h(0)) * cell - here.dot(t1);
            let b = (cy as f32 + h(1)) * cell - here.dot(t2);
            let d = (n0 * R + t1 * a + t2 * b).normalize();
            if d.angle_between(Vec3::Y) * R < 420.0 {
                continue;
            }
            let ht = height(d);
            let bio = biome(d, ht);
            let roll = h(2);
            let (id, scale, chance) = match bio {
                Biome::Shore => (if roll < 0.5 { "moon_rock_03" } else { "rock_09" }, 1.5 + h(3) * 3.0, 0.25),
                Biome::Highland => (["moon_rock_01", "moon_rock_05", "rock_09"][(h(4) * 3.0) as usize % 3], 3.0 + h(3) * 8.0, 0.45),
                Biome::Jungle => (["calathea_orbifolia_01", "anthurium_botany_01", "fern_02", "shrub_03"][(h(4) * 4.0) as usize % 4], 3.0 + h(3) * 4.0, 0.9),
                Biome::Plains => (["shrub_sorrel_01", "fern_02", "shrub_03", "moon_rock_03"][(h(4) * 4.0) as usize % 4], 2.0 + h(3) * 3.0, 0.5),
            };
            if roll > chance || ht < 0.5 {
                continue;
            }
            let Some((_, handle)) = ga.scenes.iter().find(|(k, _)| *k == id) else { continue };
            let p = d * (R + ht);
            let up = Quat::from_rotation_arc(Vec3::Y, d);
            commands.spawn((
                SceneRoot(handle.clone()),
                Transform::from_translation(p - d * 0.1).with_rotation(up * Quat::from_rotation_y(h(5) * 6.28)).with_scale(Vec3::splat(scale)),
                ChildOf(root),
            ));
        }
    }
    chunk.center = Some(here);
    chunk.entity = Some(root);
}
