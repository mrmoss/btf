//! The jungle moon's plant life, one system for the whole world (the crash
//! site and every cell of ground): an alien jungle in the old pulp manner.
//!
//! - **Trees** (trees.rs): coconut palms along the shore and scattered in
//!   the lowlands, broadleaf rainforest trees deep in the groves, feathery
//!   flat-topped trees at their edges.
//! - **Lantern stalks**: thin stems, each topped with a softly glowing bulb,
//!   in clumps.
//! - **Tube corals**: clusters of upright hollow tubes, knee to head high.
//! - Ferns, scrub and rocks underfoot (Poly Haven, CC0).
//!
//! It grows in groves: dense where the grove noise is high, open ground
//! between, so there's always a way through. Only trunks and big rocks are
//! solid. Every mesh is shared (a handful of variants, scaled and turned),
//! so a whole jungle costs little.

use bevy::{light::NotShadowCaster, prelude::*};

use crate::{
    ship::{Deck, Ground},
    textures::{fbm3, hash3},
};

#[derive(Resource, Clone)]
pub struct FloraAssets {
    stem: Handle<Mesh>,
    bulb: Handle<Mesh>,
    coral: Handle<Mesh>,
    rocks: Vec<Handle<Mesh>>,
    stem_mat: Handle<StandardMaterial>,
    bulb_mats: Vec<Handle<StandardMaterial>>,
    coral_mats: Vec<Handle<StandardMaterial>>,
    rock_mat: Handle<StandardMaterial>,
    scenes: Vec<Handle<Scene>>,
    pub trees: crate::trees::Trees,
}

impl FloraAssets {
    pub fn new(meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>, assets: &AssetServer) -> Self {
        let m = |materials: &mut Assets<StandardMaterial>, c: Color, rough: f32| materials.add(StandardMaterial { base_color: c, perceptual_roughness: rough, ..default() });
        let stem = meshes.add(Cylinder::new(0.06, 1.0).mesh().resolution(6).build());
        let bulb = meshes.add(Sphere::new(0.35).mesh().uv(12, 8).scaled_by(Vec3::new(1.0, 1.4, 1.0)));
        let coral = meshes.add(Cylinder::new(0.28, 1.0).mesh().resolution(10).build());
        let rocks = (0..4).map(|i| meshes.add(crate::meshes::rock(700 + i, 0.3, 2))).collect();
        let glowing = |materials: &mut Assets<StandardMaterial>, c: Color, e: LinearRgba| materials.add(StandardMaterial { base_color: c, emissive: e, perceptual_roughness: 0.4, ..default() });
        let scenes = ["fern_02", "shrub_03", "shrub_sorrel_01", "moon_rock_03"].iter().map(|id| assets.load(GltfAssetLabel::Scene(0).from_asset(format!("polyhaven/{id}/{id}_1k.gltf")))).collect();
        Self {
            stem,
            bulb,
            coral,
            rocks,
            stem_mat: m(materials, Color::srgb(0.55, 0.62, 0.3), 0.7),
            bulb_mats: vec![
                glowing(materials, Color::srgb(0.6, 1.0, 0.95), LinearRgba::rgb(0.6, 2.4, 2.2)),
                glowing(materials, Color::srgb(1.0, 0.85, 0.5), LinearRgba::rgb(2.6, 1.6, 0.4)),
            ],
            coral_mats: vec![m(materials, Color::srgb(0.85, 0.35, 0.5), 0.6), m(materials, Color::srgb(0.95, 0.55, 0.25), 0.6)],
            rock_mat: m(materials, Color::srgb(0.55, 0.38, 0.42), 0.9),
            scenes,
            trees: crate::trees::Trees::new(meshes, materials, assets),
        }
    }
}

/// How thick the jungle is at a point on the moon (0 open .. 1 deep).
pub fn grove(n: Vec3) -> f32 {
    ((fbm3(n * 11.0 + 5.0, 3, 77) - 0.42) * 3.0).clamp(0.0, 1.0)
}

/// Plants a stretch of ground (`rect`, deck-local, under `parent`), its
/// trunks and rocks made solid on `deck`. `keep(xz)` says where it may grow
/// (clear of a site, inside one cell); `seed` varies it.
#[allow(clippy::too_many_arguments)]
pub fn plant(commands: &mut Commands, fa: &FloraAssets, parent: Entity, ground: &Ground, deck: &mut Deck, rect: Rect, keep: &dyn Fn(Vec2, Vec3) -> bool, seed: i32) {
    let put = |commands: &mut Commands, mesh: &Handle<Mesh>, mat: &Handle<StandardMaterial>, t: Transform| commands.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(mat.clone()), t, ChildOf(parent))).id();
    let cell = 9.0;
    let (nx, nz) = ((rect.width() / cell) as i32, (rect.height() / cell) as i32);
    for gz in 0..nz {
        for gx in 0..nx {
            let h = |k: i32| hash3(gx, gz, k, seed as u32);
            let xz = rect.min + Vec2::new((gx as f32 + h(0)) * cell, (gz as f32 + h(1)) * cell);
            let n = ground.to_planet.transform_point3(Vec3::new(xz.x, 0.0, xz.y)).normalize();
            if !keep(xz, n) {
                continue;
            }
            // Nothing grows on the beach or the bare rock (the odd
            // boulder lies there).
            let w = crate::planet::ground_weights(n);
            let dry = crate::planet::surface_radius(n) - crate::planet::water_radius(n);
            if w.x > 0.45 || w.w > 0.55 || crate::planet::height(n) < 1.0 || dry < 0.3 {
                // Palms along the top of the beach, clear of the waves.
                if w.w < 0.4 && dry > 0.9 && h(3) < 0.09 {
                    let y = ground.height(xz);
                    let up = ground.from_planet.transform_vector3(n).normalize();
                    let t = &fa.trees.palms[(h(5) * 5.0) as usize % fa.trees.palms.len()];
                    tree(commands, fa, parent, t, Vec3::new(xz.x, y, xz.y), up, h(2) * std::f32::consts::TAU, 0.85 + h(4) * 0.35);
                    deck.circles.push((xz, 0.3));
                    continue;
                }
                if h(3) > 0.97 && w.w > 0.55 {
                    let s = 1.0 + h(16) * 2.5;
                    let y = ground.height(xz);
                    let up = ground.from_planet.transform_vector3(n).normalize();
                    put(commands, &fa.rocks[(h(17) * 4.0) as usize % 4], &fa.rock_mat, Transform::from_xyz(xz.x, y + s * 0.2, xz.y).with_rotation(Quat::from_rotation_arc(Vec3::Y, up) * Quat::from_rotation_y(h(2) * 6.28)).with_scale(Vec3::new(s, s * 0.7, s * 1.2)));
                    deck.mounds.push(crate::ship::Mound::rock(xz, s * 0.2, Vec3::new(s, s * 0.7, s * 1.2)));
                }
                continue;
            }
            let g = grove(n) * (1.0 - w.w);
            let y = ground.height(xz);
            let up = ground.from_planet.transform_vector3(n).normalize();
            let upright = Quat::from_rotation_arc(Vec3::Y, up);
            let spin = Quat::from_rotation_y(h(2) * std::f32::consts::TAU);
            let roll = h(3);
            // Deep in a grove: parasol trees; at its edge, lanterns and
            // corals; out in the open, scrub and the odd rock.
            let low = crate::planet::height(n) < 18.0;
            if roll < g * 0.14 {
                // Deep in a grove: a broadleaf tree (now and then a palm
                // pushing up among them in the lowlands).
                let base = Vec3::new(xz.x, y, xz.y);
                let s = 0.8 + h(4) * 0.5;
                let (t, r) = if low && h(6) < 0.2 {
                    (&fa.trees.palms[(h(5) * 5.0) as usize % fa.trees.palms.len()], 0.3)
                } else {
                    let t = &fa.trees.broad[(h(5) * 5.0) as usize % fa.trees.broad.len()];
                    (t, t.trunk * s * 1.1)
                };
                tree(commands, fa, parent, t, base, up, h(2) * std::f32::consts::TAU, s);
                deck.circles.push((xz, r));
            } else if roll < g * 0.14 + g * 0.05 + if low { 0.012 } else { 0.0 } {
                // The grove's edge, and out in the lowlands: feathery
                // flat-topped trees and lone palms.
                let base = Vec3::new(xz.x, y, xz.y);
                let s = 0.85 + h(4) * 0.4;
                let (t, r) = if low && h(6) < 0.5 {
                    (&fa.trees.palms[(h(5) * 5.0) as usize % fa.trees.palms.len()], 0.3)
                } else {
                    let t = &fa.trees.feather[(h(5) * 3.0) as usize % fa.trees.feather.len()];
                    (t, t.trunk * s)
                };
                tree(commands, fa, parent, t, base, up, h(2) * std::f32::consts::TAU, s);
                deck.circles.push((xz, r));
            } else if roll < g * 0.19 + g * 0.08 + 0.025 {
                if h(10) < 0.55 {
                    // A clump of lantern stalks.
                    let mat = &fa.bulb_mats[(h(11) * 2.0) as usize % 2];
                    for j in 0..(2 + (h(12) * 3.0) as i32) {
                        let o = Vec2::new(hash3(gx, gz, j, 9) - 0.5, hash3(gx, gz, j, 10) - 0.5) * 2.4;
                        let p = xz + o;
                        let tall = 2.0 + hash3(gx, gz, j, 11) * 3.5;
                        let py = ground.height(p);
                        put(commands, &fa.stem, &fa.stem_mat, Transform::from_xyz(p.x, py + tall * 0.5, p.y).with_rotation(upright).with_scale(Vec3::new(1.0, tall, 1.0)));
                        let e = put(commands, &fa.bulb, mat, Transform::from_xyz(p.x, py + tall + 0.3, p.y).with_rotation(upright));
                        commands.entity(e).insert(NotShadowCaster);
                    }
                } else {
                    // Tube corals.
                    let mat = &fa.coral_mats[(h(11) * 2.0) as usize % 2];
                    for j in 0..(3 + (h(12) * 3.0) as i32) {
                        let o = Vec2::new(hash3(gx, gz, j, 12) - 0.5, hash3(gx, gz, j, 13) - 0.5) * 1.6;
                        let p = xz + o;
                        let tall = 0.6 + hash3(gx, gz, j, 14) * 1.8;
                        let py = ground.height(p);
                        put(commands, &fa.coral, mat, Transform::from_xyz(p.x, py + tall * 0.5 - 0.05, p.y).with_rotation(upright).with_scale(Vec3::new(1.0 + tall * 0.2, tall, 1.0 + tall * 0.2)));
                    }
                }
            } else if roll < 0.5 {
                // Undergrowth: ferns and scrub (thicker in the groves).
                if h(13) < 0.12 + g * 0.3 {
                    let id = (h(14) * 3.0) as usize % 3;
                    commands.spawn((SceneRoot(fa.scenes[id].clone()), Transform::from_xyz(xz.x, y - 0.05, xz.y).with_rotation(upright * spin).with_scale(Vec3::splat(1.2 + h(15) * 1.3)), ChildOf(parent)));
                }
            } else if roll > 0.985 {
                // A boulder now and then.
                let s = 1.0 + h(16) * 2.5;
                put(commands, &fa.rocks[(h(17) * 4.0) as usize % 4], &fa.rock_mat, Transform::from_xyz(xz.x, y + s * 0.25, xz.y).with_rotation(upright * spin).with_scale(Vec3::new(s, s * 0.7, s * 1.2)));
                deck.mounds.push(crate::ship::Mound::rock(xz, s * 0.25, Vec3::new(s, s * 0.7, s * 1.2)));
            }
        }
    }
}

/// Plants one tree: all its parts, upright on the ground (palms lean on
/// their own; the others stand straight up, as trees do on slopes).
#[allow(clippy::too_many_arguments)]
fn tree(commands: &mut Commands, fa: &FloraAssets, parent: Entity, t: &crate::trees::TreeKind, base: Vec3, _up: Vec3, yaw: f32, s: f32) {
    let tf = Transform::from_translation(base).with_rotation(Quat::from_rotation_y(yaw)).with_scale(Vec3::splat(s));
    for (mesh, mat) in &t.parts {
        commands.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(fa.trees.mats[*mat].clone()), tf, ChildOf(parent)));
    }
}
