//! Engine exhaust: every lit nozzle (`EngineGlow`) gets a plume, and a ship
//! under way leaves a wake of glowing exhaust behind it.
//!
//! - The plume: three nested, additive shells (a white-hot core, a body in
//!   the engine's colour, and a faint outer sheath that flares as it leaves
//!   the bell, the way exhaust spreads into vacuum), and a row of shock
//!   diamonds down the core. It grows with the thrust on its axis, shivers
//!   with a little turbulence, and dies back to a stub at idle.
//! - The wake: puffs of exhaust thrown out of the plume's end at the ship's
//!   own speed plus the exhaust's, so they hang back along the path you flew
//!   and show every turn; each swells as it cools and fades out. Only near
//!   you (they're cheap, but there are a great many engines), and capped.

use bevy::{camera::primitives::MeshAabb, light::NotShadowCaster, prelude::*};
use std::collections::HashMap;

use crate::ship::{EngineGlow, Ship, Thrusters};

pub struct ExhaustPlugin;

impl Plugin for ExhaustPlugin {
    fn build(&self, app: &mut App) {
        if std::env::var_os("BTF_NO_EXHAUST").is_some() {
            return;
        }
        app.init_resource::<ExhaustAssets>().add_systems(Update, (fit_plumes, drive_plumes, emit_wake, age_wake).chain());
    }
}

/// A nozzle's plume (a child of the ship, at the nozzle, pointing aft).
#[derive(Component)]
struct Plume {
    glow: Entity,
    /// Nozzle radius (ship units).
    r: f32,
    /// Exhaust direction, ship space.
    dir: Vec3,
    seed: f32,
    /// How lit it was last frame (0..1), for the wake.
    lit: f32,
    /// Wake owed (puffs, fractional).
    owed: f32,
}

/// Marks a glow that already has its plume.
#[derive(Component)]
struct Plumed;

/// One puff of the wake (world space, at the top level).
#[derive(Component)]
struct Puff {
    vel: Vec3,
    /// Which way it leaves the ship (it's drawn out along that).
    rel: Vec3,
    age: f32,
    life: f32,
    size: f32,
    tint: usize,
}

/// Shared meshes, and materials per exhaust colour (brightness steps).
#[derive(Resource, Default)]
struct ExhaustAssets {
    shells: Option<[Handle<Mesh>; 3]>,
    diamond: Option<Handle<Mesh>>,
    puff: Option<Handle<Mesh>>,
    /// colour key -> (index into `tints`).
    by_colour: HashMap<[i32; 3], usize>,
    /// Per colour: core, body, sheath, diamond, and the wake's fade steps.
    tints: Vec<([Handle<StandardMaterial>; 4], Vec<Handle<StandardMaterial>>)>,
    puffs: usize,
}

const WAKE_STEPS: usize = 6;
const MAX_PUFFS: usize = 1600;

fn add_mat(materials: &mut Assets<StandardMaterial>, c: LinearRgba) -> Handle<StandardMaterial> {
    materials.add(StandardMaterial {
        base_color: Color::LinearRgba(c),
        unlit: true,
        alpha_mode: AlphaMode::Add,
        cull_mode: None,
        double_sided: true,
        fog_enabled: false,
        ..default()
    })
}

/// An open, tapering tube along +Z from z = 0 (radius `r0`) to z = `len`
/// (radius `r1`), its colour fading from the base (`k0`) to nothing at the
/// end, with a soft fade-in over the first stretch (`lead`).
fn shell(r0: f32, r1: f32, len: f32, k0: f32, lead: f32, power: f32) -> Mesh {
    use bevy::asset::RenderAssetUsages;
    use bevy::mesh::{Indices, PrimitiveTopology};
    const RINGS: usize = 14;
    const SEGS: usize = 20;
    let (mut pos, mut nor, mut col, mut idx) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for i in 0..=RINGS {
        let f = i as f32 / RINGS as f32;
        // (Widest a little way out, then easing: a bell of gas, not a cone.)
        let r = r0 + (r1 - r0) * (1.0 - (1.0 - f).powf(1.6));
        let k = k0 * (1.0 - f).powf(power) * (f / lead).min(1.0).max(0.25);
        for j in 0..SEGS {
            let a = j as f32 / SEGS as f32 * std::f32::consts::TAU;
            pos.push([a.cos() * r, a.sin() * r, f * len]);
            nor.push([a.cos(), a.sin(), 0.0]);
            col.push([k, k, k, 1.0]);
        }
    }
    for i in 0..RINGS {
        for j in 0..SEGS {
            let a = (i * SEGS + j) as u32;
            let b = (i * SEGS + (j + 1) % SEGS) as u32;
            let c = a + SEGS as u32;
            let d = b + SEGS as u32;
            idx.extend_from_slice(&[a, c, b, b, c, d]);
        }
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nor)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, col)
        .with_inserted_indices(Indices::U32(idx))
}

/// A soft round sprite in the XY plane: bright in the middle, nothing at
/// the rim (its colour fades; additive, so that's its alpha).
fn sprite() -> Mesh {
    use bevy::asset::RenderAssetUsages;
    use bevy::mesh::{Indices, PrimitiveTopology};
    const RINGS: usize = 4;
    const SEGS: usize = 16;
    let (mut pos, mut nor, mut col, mut idx) = (vec![[0.0, 0.0, 0.0]], vec![[0.0, 0.0, 1.0]], vec![[1.0f32, 1.0, 1.0, 1.0]], Vec::new());
    for i in 1..=RINGS {
        let f = i as f32 / RINGS as f32;
        // (A gaussian-ish falloff.)
        let k = (-f * f * 3.2).exp() * (1.0 - f).min(0.3) / 0.3;
        for j in 0..SEGS {
            let a = j as f32 / SEGS as f32 * std::f32::consts::TAU;
            pos.push([a.cos() * f, a.sin() * f, 0.0]);
            nor.push([0.0, 0.0, 1.0]);
            col.push([k, k, k, 1.0]);
        }
    }
    for j in 0..SEGS {
        idx.extend_from_slice(&[0, 1 + j as u32, 1 + ((j + 1) % SEGS) as u32]);
    }
    for i in 0..RINGS - 1 {
        for j in 0..SEGS {
            let a = (1 + i * SEGS + j) as u32;
            let b = (1 + i * SEGS + (j + 1) % SEGS) as u32;
            idx.extend_from_slice(&[a, a + SEGS as u32, b, b, a + SEGS as u32, b + SEGS as u32]);
        }
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nor)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, col)
        .with_inserted_indices(Indices::U32(idx))
}

impl ExhaustAssets {
    fn tint(&mut self, materials: &mut Assets<StandardMaterial>, c: LinearRgba) -> usize {
        let key = [(c.red * 4.0) as i32, (c.green * 4.0) as i32, (c.blue * 4.0) as i32];
        if let Some(i) = self.by_colour.get(&key) {
            return *i;
        }
        // The engine's colour, normalised; the core runs toward white.
        let m = c.red.max(c.green).max(c.blue).max(0.01);
        let hue = LinearRgba::rgb(c.red / m, c.green / m, c.blue / m);
        let hot = LinearRgba::rgb(0.55 + hue.red * 0.45, 0.55 + hue.green * 0.45, 0.55 + hue.blue * 0.45);
        let mats = [add_mat(materials, hot * 2.6), add_mat(materials, hue * 0.8), add_mat(materials, hue * 0.16), add_mat(materials, hot * 3.0)];
        let wake = (0..WAKE_STEPS).map(|s| add_mat(materials, hue * (0.35 * (1.0 - s as f32 / WAKE_STEPS as f32).powf(1.5)))).collect();
        self.tints.push((mats, wake));
        let i = self.tints.len() - 1;
        self.by_colour.insert(key, i);
        i
    }
}

/// Each new engine glow gets its plume: three shells and the diamonds, as
/// children of a plume root at the nozzle.
#[allow(clippy::type_complexity)]
fn fit_plumes(
    mut commands: Commands,
    mut ex: ResMut<ExhaustAssets>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    glows: Query<(Entity, &EngineGlow, &ChildOf, &Transform, Option<&Mesh3d>), Without<Plumed>>,
    ships: Query<(), With<Ship>>,
) {
    if glows.is_empty() {
        return;
    }
    if ex.shells.is_none() {
        ex.shells = Some([
            meshes.add(shell(0.45, 0.04, 0.55, 1.0, 0.05, 1.6)),
            meshes.add(shell(0.8, 0.35, 1.0, 0.7, 0.08, 2.0)),
            meshes.add(shell(1.0, 2.1, 1.0, 0.8, 0.3, 1.3)),
        ]);
        ex.diamond = Some(meshes.add(Sphere::new(1.0).mesh().ico(2).unwrap()));
        ex.puff = Some(meshes.add(sprite()));
    }
    let [core, body, sheath] = ex.shells.clone().unwrap();
    let diamond = ex.diamond.clone().unwrap();
    for (e, g, parent, tf, mesh) in &glows {
        commands.entity(e).insert(Plumed);
        if !ships.contains(parent.parent()) {
            continue;
        }
        // The nozzle's size, from its glow disc.
        let r = mesh
            .and_then(|m| meshes.get(&m.0))
            .and_then(|m| m.compute_aabb())
            .map(|a| a.half_extents.x.max(a.half_extents.y))
            .unwrap_or(0.5)
            * tf.scale.x.max(tf.scale.y);
        if r < 0.05 {
            continue;
        }
        let dir = -g.axis.normalize_or(Vec3::NEG_Z);
        let t = ex.tint(&mut materials, g.color);
        let mats = ex.tints[t].0.clone();
        let rot = Quat::from_rotation_arc(Vec3::Z, dir);
        let root = commands
            .spawn((
                Plume { glow: e, r, dir, seed: (e.index_u32() % 997) as f32 * 0.37, lit: 0.0, owed: 0.0 },
                PlumeTint(t),
                Transform::from_translation(tf.translation + dir * 0.02).with_rotation(rot).with_scale(Vec3::new(r, r, 0.001)),
                Visibility::Hidden,
                ChildOf(parent.parent()),
            ))
            .id();
        for (m, mat) in [(core.clone(), &mats[0]), (body.clone(), &mats[1]), (sheath.clone(), &mats[2])] {
            commands.spawn((Mesh3d(m), MeshMaterial3d(mat.clone()), Transform::default(), NotShadowCaster, ChildOf(root)));
        }
        // Shock diamonds down the core (their spacing in plume lengths).
        for k in 0..4 {
            let z = 0.1 + k as f32 * 0.13;
            let s = 0.34 - k as f32 * 0.06;
            commands.spawn((
                Mesh3d(diamond.clone()),
                MeshMaterial3d(mats[3].clone()),
                Transform::from_xyz(0.0, 0.0, z).with_scale(Vec3::new(s, s, 0.035)),
                NotShadowCaster,
                Diamond(k),
                ChildOf(root),
            ));
        }
    }
}

#[derive(Component)]
struct PlumeTint(usize);

#[derive(Component)]
struct Diamond(usize);

/// Plumes follow the thrust on their axis: length, width, a shiver.
#[allow(clippy::type_complexity)]
fn drive_plumes(
    time: Res<Time>,
    ships: Query<(&Ship, &Thrusters)>,
    glows: Query<&EngineGlow>,
    mut plumes: Query<(&mut Plume, &ChildOf, &mut Transform, &mut Visibility, &Children)>,
    mut diamonds: Query<(&Diamond, &mut Transform), Without<Plume>>,
) {
    let t = time.elapsed_secs();
    let dt = time.delta_secs();
    for (mut p, parent, mut tf, mut vis, kids) in &mut plumes {
        let (Ok((ship, spec)), Ok(g)) = (ships.get(parent.parent()), glows.get(p.glow)) else { continue };
        let push = ship.thrust.dot(g.axis).max(0.0);
        let fitted = spec.accel(2, g.axis.z) > 0.0;
        let idle = if ship.docked { 0.0 } else { g.idle * 2.0 };
        let want = if fitted { push.max(idle).min(1.0) } else { 0.0 };
        // (Lights quickly, dies a little slower.)
        let rate = if want > p.lit { 9.0 } else { 4.0 };
        p.lit += (want - p.lit) * (dt * rate).min(1.0);
        let lit = p.lit;
        if lit < 0.01 {
            if *vis != Visibility::Hidden {
                *vis = Visibility::Hidden;
            }
            continue;
        }
        if *vis != Visibility::Inherited {
            *vis = Visibility::Inherited;
        }
        let s = p.seed;
        let shiver = 1.0 + 0.06 * (t * 31.0 + s).sin() + 0.04 * (t * 53.0 + s * 2.0).sin() + 0.03 * (t * 97.0 + s * 3.0).sin();
        let len = p.r * (1.2 + 8.5 * lit.powf(0.8)) * shiver;
        let width = p.r * (0.75 + 0.3 * lit) * (1.0 + 0.025 * (t * 43.0 + s).sin());
        tf.scale = Vec3::new(width, width, len);
        // Diamonds: brighter and further apart at full thrust, pulsing.
        for k in kids.iter() {
            if let Ok((d, mut dtf)) = diamonds.get_mut(k) {
                let i = d.0 as f32;
                let pulse = 0.8 + 0.2 * (t * 24.0 + i * 1.7 + s).sin();
                let sz = (0.34 - i * 0.06) * lit.sqrt() * pulse;
                dtf.translation.z = 0.08 + i * (0.08 + 0.06 * lit);
                // (In plume space: z is stretched by the length; keep them thin discs of light.)
                dtf.scale = Vec3::new(sz, sz, (0.35 * sz * width / len.max(0.01)).max(0.004));
            }
        }
    }
}

/// Puffs thrown out of the plumes' ends, near you.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn emit_wake(
    mut commands: Commands,
    time: Res<Time>,
    mut ex: ResMut<ExhaustAssets>,
    ships: Query<(&Ship, &GlobalTransform)>,
    mut plumes: Query<(&mut Plume, &PlumeTint, &ChildOf, &Transform)>,
    cam: Query<&GlobalTransform, With<crate::player::PlayerCamera>>,
) {
    let Some(eye) = cam.iter().next().map(|g| g.translation()) else { return };
    let Some(puff) = ex.puff.clone() else { return };
    let dt = time.delta_secs().min(0.05);
    let t = time.elapsed_secs();
    let mut spawned = 0usize;
    for (mut p, tint, parent, tf) in &mut plumes {
        if p.lit < 0.12 {
            p.owed = 0.0;
            continue;
        }
        let Ok((ship, sgt)) = ships.get(parent.parent()) else { continue };
        let scale = sgt.scale().x;
        let end = sgt.transform_point(tf.translation + p.dir * tf.scale.z * 0.85);
        if end.distance(eye) > 2500.0 {
            continue;
        }
        // More, and bigger, for bigger engines; a steady stream at full burn.
        p.owed += dt * (26.0 + 8.0 * p.r.min(4.0)) * p.lit;
        let dir = (sgt.rotation() * p.dir).normalize();
        let speed = (45.0 + p.r * 18.0) * (0.4 + 0.6 * p.lit);
        while p.owed >= 1.0 {
            p.owed -= 1.0;
            if ex.puffs + spawned >= MAX_PUFFS {
                p.owed = 0.0;
                break;
            }
            spawned += 1;
            let k = (spawned as f32 + t * 61.0 + p.seed) * 12.9898;
            let rnd = |o: f32| ((k + o).sin() * 43758.547).fract();
            let side = Vec3::new(rnd(1.0) - 0.5, rnd(2.0) - 0.5, rnd(3.0) - 0.5) * 2.0;
            let jitter = side - dir * side.dot(dir);
            let r = p.r * scale;
            let at = end + jitter * r * 0.35 + dir * rnd(4.0) * speed * dt;
            let size = r * (0.45 + 0.25 * rnd(5.0));
            let life = 1.0 + 1.2 * rnd(6.0) * (0.6 + 0.4 * p.lit);
            commands.spawn((
                Puff { vel: ship.vel + dir * speed * (0.7 + 0.4 * rnd(7.0)) + jitter * r * 1.2, rel: dir, age: 0.0, life, size, tint: tint.0 },
                Mesh3d(puff.clone()),
                MeshMaterial3d(ex.tints[tint.0].1[0].clone()),
                Transform::from_translation(at).with_scale(Vec3::splat(size)),
                NotShadowCaster,
                bevy::light::NotShadowReceiver,
            ));
        }
    }
    ex.puffs += spawned;
}

/// Puffs drift, slow, swell and fade (stepping down the tint's brightness).
fn age_wake(
    mut commands: Commands,
    time: Res<Time>,
    mut ex: ResMut<ExhaustAssets>,
    mut puffs: Query<(Entity, &mut Puff, &mut Transform, &mut MeshMaterial3d<StandardMaterial>)>,
    cam: Query<&GlobalTransform, With<crate::player::PlayerCamera>>,
) {
    let eye = cam.iter().next().map(|g| g.translation()).unwrap_or_default();
    let dt = time.delta_secs().min(0.05);
    let mut alive = 0usize;
    for (e, mut p, mut tf, mut mat) in &mut puffs {
        p.age += dt;
        if p.age >= p.life {
            commands.entity(e).despawn();
            continue;
        }
        alive += 1;
        // (The exhaust's own speed bleeds off as it spreads; the ship's stays.)
        let v = p.vel;
        tf.translation += v * dt;
        let f = p.age / p.life;
        // Faces you, drawn out along its way out of the engine (less as it
        // spreads).
        let to_eye = (eye - tf.translation).normalize_or(Vec3::Z);
        let along = p.rel - to_eye * p.rel.dot(to_eye);
        let up = if along.length_squared() > 1e-4 { along.normalize() } else { to_eye.any_orthonormal_vector() };
        tf.rotation = Transform::IDENTITY.looking_to(-to_eye, up).rotation;
        let grow = p.size * (1.0 + 2.4 * f.sqrt());
        let stretch = 1.0 + 2.5 * (1.0 - f) * along.length();
        tf.scale = Vec3::new(grow, grow * stretch, grow);
        let step = ((f * WAKE_STEPS as f32) as usize).min(WAKE_STEPS - 1);
        let want = &ex.tints[p.tint].1[step];
        if mat.0 != *want {
            mat.0 = want.clone();
        }
    }
    ex.puffs = alive;
}
