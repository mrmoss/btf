//! The Ixil: nothing like a person. A hunched black carapace slung between
//! six long legs whose knees rise above it, a long blind-looking head thrust
//! forward with a cluster of dim red pits for eyes, raptorial forelimbs
//! folded under the jaw, and a heavy segmented abdomen behind. No clothes,
//! no sexes that anyone has found.
//!
//! It's rigged: a body bone (breathing, bobbing with its steps, pitching
//! into a walk), a head bone (looking about), forelimb bones, and six
//! two-bone legs solved every frame so each foot stays planted on the deck
//! until its turn to step. The legs step in alternating threes (a tripod
//! gait), reach ahead of where it's going, and catch up when it turns on
//! the spot. When it dies it settles onto its belly and its legs curl in.

use bevy::prelude::*;

use crate::meshes::{profile, spline, tube};

pub struct IxilPlugin;

impl Plugin for IxilPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, animate.after(crate::wander::WalkSet));
    }
}

/// Hip height (root space).
const HIP_Y: f32 = 1.05;
const FEMUR: f32 = 0.82;
const TIBIA: f32 = 1.02;
/// Where each foot rests (root space): (side, along).
const LEGS: [(f32, f32); 6] = [(-1.0, -0.72), (1.0, -0.72), (-1.0, 0.0), (1.0, 0.0), (-1.0, 0.7), (1.0, 0.7)];

struct Leg {
    hip: Vec3,
    rest: Vec3,
    /// Planted foot (its deck's space).
    foot: Vec3,
    step: Option<(Vec3, Vec3, f32)>,
    femur: Entity,
    tibia: Entity,
    group: usize,
}

/// An Ixil's rig and how it's moving.
#[derive(Component)]
pub struct IxilRig {
    body: Entity,
    head: Entity,
    claws: [Entity; 2],
    legs: Vec<Leg>,
    last: Option<Vec3>,
    speed: f32,
    t: f32,
    phase: f32,
    dead: f32,
    seed: f32,
}

/// Builds an Ixil on `root` (feet at its origin, facing -Z).
pub fn spawn(commands: &mut Commands, meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>, root: Entity, seed: i32) {
    let h = |k: i32| crate::textures::hash3(seed, k, 13, 57);
    // Black chitin with a cold violet sheen that shifts as it moves; dim red pits.
    let shell = materials.add(StandardMaterial { base_color: Color::srgb(0.018, 0.016, 0.022), metallic: 0.55, perceptual_roughness: 0.16, reflectance: 0.7, emissive: LinearRgba::rgb(0.004, 0.0, 0.012), ..default() });
    let joint = materials.add(StandardMaterial { base_color: Color::srgb(0.06, 0.035, 0.07), metallic: 0.2, perceptual_roughness: 0.45, ..default() });
    let pit = materials.add(StandardMaterial { base_color: Color::BLACK, emissive: LinearRgba::rgb(2.2 + h(1), 0.25, 0.1), ..default() });
    let v = Vec3::new;
    let mut put = |commands: &mut Commands, mesh: Mesh, mat: &Handle<StandardMaterial>, t: Transform, parent: Entity| commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(mat.clone()), t, ChildOf(parent))).id();
    let bone = |commands: &mut Commands, t: Transform, parent: Entity| commands.spawn((t, Visibility::default(), ChildOf(parent))).id();

    let body = bone(commands, Transform::from_xyz(0.0, HIP_Y, 0.0), root);
    // The thorax: a hunched, ridged hump rising toward the front.
    let thorax = spline(&[v(0.0, -0.05, 0.42), v(0.0, 0.12, 0.05), v(0.0, 0.2, -0.3), v(0.0, 0.18, -0.52)], 5);
    let n = thorax.len();
    put(commands, tube(&thorax, &profile(&[v(0.2, 0.17, 0.0).truncate(), Vec2::new(0.27, 0.24), Vec2::new(0.24, 0.22), Vec2::new(0.14, 0.13)], n), 14), &shell, Transform::default(), body);
    // Spines down its back, tallest over the shoulders.
    for k in 0..7 {
        let z = 0.38 - k as f32 * 0.13;
        let tall = 0.12 + (1.0 - ((k as f32 - 4.0) / 4.0).abs()) * 0.2;
        put(commands, Cone { radius: 0.035, height: tall }.into(), &joint, Transform::from_xyz(0.0, 0.32 + tall * 0.3 - (k as f32 - 4.0).abs() * 0.015, z).with_rotation(Quat::from_rotation_x(0.45)), body);
    }
    // The abdomen: heavy, segmented, hanging behind and below.
    for k in 0..6 {
        let f = k as f32 / 5.0;
        let r = 0.26 * (1.0 - f * 0.55);
        put(commands, Sphere::new(r).mesh().uv(14, 10), &shell, Transform::from_xyz(0.0, -0.08 - f * 0.32, 0.5 + f * 0.62).with_scale(v(1.0, 0.85, 0.75)), body);
    }
    // The head, on a short neck: long and narrow, thrust forward and down.
    let head = bone(commands, Transform::from_xyz(0.0, 0.16, -0.56), body);
    let skull = spline(&[v(0.0, 0.0, 0.05), v(0.0, 0.02, -0.18), v(0.0, -0.04, -0.45), v(0.0, -0.13, -0.68)], 5);
    let n = skull.len();
    put(commands, tube(&skull, &profile(&[Vec2::new(0.13, 0.12), Vec2::new(0.12, 0.13), Vec2::new(0.07, 0.08), Vec2::new(0.012, 0.015)], n), 12), &shell, Transform::default(), head);
    // A crest of backswept blades.
    for (k, (y, z, len)) in [(0.12f32, -0.05f32, 0.34f32), (0.1, -0.2, 0.26), (0.06, -0.33, 0.16)].into_iter().enumerate() {
        let _ = k;
        put(commands, Cone { radius: 0.03, height: len }.into(), &joint, Transform::from_xyz(0.0, y, z).with_rotation(Quat::from_rotation_x(1.05)), head);
    }
    // Eye pits: three a side, small and dim.
    for s in [-1.0f32, 1.0] {
        for (y, z) in [(0.03f32, -0.22f32), (0.0, -0.3), (0.045, -0.33)] {
            put(commands, Sphere::new(0.017).into(), &pit, Transform::from_xyz(s * 0.075, y, z), head);
        }
        // Mouthparts.
        put(commands, Cuboid::new(0.025, 0.02, 0.22).into(), &joint, Transform::from_xyz(s * 0.04, -0.12, -0.5).with_rotation(Quat::from_rotation_y(-s * 0.15)), head);
    }
    // Raptorial forelimbs folded under the jaw.
    let mut claws = [Entity::PLACEHOLDER; 2];
    for (i, s) in [-1.0f32, 1.0].into_iter().enumerate() {
        let c = bone(commands, Transform::from_xyz(s * 0.12, 0.0, -0.45), body);
        let arm = spline(&[Vec3::ZERO, v(s * 0.06, -0.22, -0.12), v(s * 0.05, -0.05, -0.32), v(s * 0.03, -0.25, -0.42)], 4);
        let n = arm.len();
        put(commands, tube(&arm, &profile(&[Vec2::splat(0.04), Vec2::splat(0.035), Vec2::splat(0.03), Vec2::splat(0.008)], n), 8), &shell, Transform::default(), c);
        claws[i] = c;
    }
    // Six legs: femur and tibia bones with their segments, a knuckle at each joint.
    let mut legs = Vec::new();
    for (k, &(s, z)) in LEGS.iter().enumerate() {
        let hip = v(s * 0.2, HIP_Y + 0.02, z * 0.4);
        let rest = v(s * (0.95 - z.abs() * 0.12), 0.0, z * 1.15);
        let femur = bone(commands, Transform::from_translation(hip), root);
        let seg = |len: f32, r0: f32, r1: f32| tube(&[Vec3::ZERO, v(0.0, len * 0.5, 0.0), v(0.0, len, 0.0)], &[Vec2::splat(r0), Vec2::splat((r0 + r1) * 0.55), Vec2::splat(r1)], 8);
        put(commands, seg(FEMUR, 0.05, 0.035), &shell, Transform::default(), femur);
        put(commands, Sphere::new(0.05).into(), &joint, Transform::default(), femur);
        let tibia = bone(commands, Transform::default(), root);
        put(commands, Sphere::new(0.042).into(), &joint, Transform::default(), tibia);
        put(commands, seg(TIBIA, 0.035, 0.008), &shell, Transform::default(), tibia);
        // A hooked spur halfway down.
        put(commands, Cone { radius: 0.018, height: 0.12 }.into(), &joint, Transform::from_xyz(0.0, TIBIA * 0.45, 0.03).with_rotation(Quat::from_rotation_x(-0.9)), tibia);
        let group = (k / 2 + (s > 0.0) as usize) % 2;
        legs.push(Leg { hip, rest, foot: Vec3::NAN, step: None, femur, tibia, group });
    }
    commands.entity(root).insert((
        IxilRig { body, head, claws, legs, last: None, speed: 0.0, t: h(2) * 10.0, phase: 0.0, dead: 0.0, seed: h(3) },
        crate::combat::Health::new(90.0),
        crate::projectile::Bleeds,
        crate::bazaar::Civilian,
    ));
    for (y, z, r) in [(1.1f32, 0.0f32, 0.36f32), (1.15, -0.85, 0.2), (0.85, 0.75, 0.32)] {
        commands.spawn((crate::combat::HitSphere { radius: r, owner: root }, Transform::from_xyz(0.0, y, z), Visibility::default(), ChildOf(root)));
    }
}

/// Two-bone IK: the knee, from hip `a` to foot `b`, bending toward `pole`.
fn knee(a: Vec3, b: Vec3, pole: Vec3) -> Vec3 {
    let d = b - a;
    let l = d.length().clamp((TIBIA - FEMUR).abs() + 0.01, FEMUR + TIBIA - 0.005);
    let dir = d.normalize_or(Vec3::NEG_Y);
    let cos = ((FEMUR * FEMUR + l * l - TIBIA * TIBIA) / (2.0 * FEMUR * l)).clamp(-1.0, 1.0);
    let perp = (pole - dir * pole.dot(dir)).normalize_or(Vec3::Y);
    a + dir * FEMUR * cos + perp * FEMUR * (1.0 - cos * cos).sqrt()
}

fn animate(time: Res<Time>, mut rigs: Query<(&mut IxilRig, &Transform, &crate::combat::Health)>, mut bones: Query<&mut Transform, Without<IxilRig>>) {
    let dt = time.delta_secs().clamp(1e-4, 0.1);
    for (mut rig, root, hp) in &mut rigs {
        rig.t += dt;
        let pos = root.translation;
        let raw = rig.last.map(|l| (pos - l).xz().length() / dt).unwrap_or(0.0).min(6.0);
        let vel = rig.last.map(|l| (pos - l) / dt).unwrap_or(Vec3::ZERO).clamp_length_max(6.0);
        rig.last = Some(pos);
        rig.speed += (raw - rig.speed) * (dt * 6.0).min(1.0);
        let speed = rig.speed;
        if !hp.alive() {
            rig.dead = (rig.dead + dt * 1.4).min(1.0);
        }
        let dead = rig.dead;
        let (t, seed) = (rig.t, rig.seed);
        let inv = root.compute_affine().inverse();
        // Feet: step when they've fallen too far behind where they'd rest.
        let stepping = |legs: &[Leg], g: usize| legs.iter().any(|l| l.step.is_some() && l.group == g);
        let reach = if speed > 0.15 { 0.34 } else { 0.1 };
        let step_time = (0.32 / (1.0 + speed * 0.5)).max(0.16);
        for k in 0..rig.legs.len() {
            let home = root.transform_point(rig.legs[k].rest * if dead > 0.0 { 1.0 - 0.55 * dead } else { 1.0 }) + vel * 0.22 * (dead == 0.0) as u8 as f32;
            let home = Vec3::new(home.x, pos.y, home.z);
            if rig.legs[k].foot.is_nan() {
                rig.legs[k].foot = home;
            }
            let g = rig.legs[k].group;
            let free = !stepping(&rig.legs, 1 - g);
            let leg = &mut rig.legs[k];
            match leg.step {
                Some((from, to, s)) => {
                    let s = s + dt / step_time;
                    if s >= 1.0 {
                        leg.foot = to;
                        leg.step = None;
                    } else {
                        let e = s * s * (3.0 - 2.0 * s);
                        leg.foot = from.lerp(to, e) + Vec3::Y * (s * std::f32::consts::PI).sin() * (0.16 + speed * 0.04);
                        leg.step = Some((from, to, s));
                    }
                }
                None if (dead > 0.0 && dead < 1.0) || (free && leg.foot.distance(home) > reach) => {
                    let from = Vec3::new(leg.foot.x, pos.y, leg.foot.z);
                    leg.step = Some((from, home, 0.0));
                }
                None => leg.foot.y = pos.y,
            }
        }
        // Body: lower and pitched into a walk, breathing at rest, bobbing
        // with each step; on its belly when dead.
        let walk = (speed / 1.5).min(1.0);
        rig.phase += dt * speed * 4.2;
        let bob = (rig.phase * 2.0).sin() * 0.025 * walk;
        let breathe = (t * 1.3).sin() * 0.012 * (1.0 - walk);
        let body_y = HIP_Y - 0.08 * walk + bob + breathe - dead * (HIP_Y - 0.32);
        if let Ok(mut b) = bones.get_mut(rig.body) {
            b.translation = Vec3::new(0.0, body_y, 0.0);
            b.rotation = Quat::from_rotation_x(-0.1 * walk + dead * 0.15) * Quat::from_rotation_z((rig.phase).sin() * 0.03 * walk);
        }
        // Head: slow, searching turns at rest; low and steady on the move;
        // dropped when dead.
        if let Ok(mut hd) = bones.get_mut(rig.head) {
            let look = (t * 0.45 + seed * 6.0).sin() * 0.45 + (t * 1.7 + seed).sin() * 0.08;
            let tilt = (t * 0.7 + seed * 3.0).sin() * 0.12;
            hd.rotation = Quat::from_rotation_y(look * (1.0 - walk * 0.8) * (1.0 - dead)) * Quat::from_rotation_x(tilt * (1.0 - walk) - 0.15 * walk - 0.5 * dead);
        }
        // Forelimbs: folded, flexing now and then.
        for (i, c) in rig.claws.iter().enumerate() {
            if let Ok(mut ct) = bones.get_mut(*c) {
                let twitch = ((t * 0.9 + i as f32 * 1.7 + seed * 5.0).sin()).max(0.0).powf(8.0);
                ct.rotation = Quat::from_rotation_x(-0.5 * twitch + 0.4 * dead);
            }
        }
        // Legs: solve each knee (high and out), place the bones.
        let body_off = Vec3::Y * (body_y - HIP_Y);
        for leg in &rig.legs {
            let hip = leg.hip + body_off;
            let foot = inv.transform_point3(leg.foot);
            let out = Vec3::new(leg.hip.x.signum(), 0.0, 0.0);
            let pole = (Vec3::Y * 1.6 + out * (0.6 - dead * 0.5)).normalize();
            let kn = knee(hip, foot, pole);
            if let Ok(mut f) = bones.get_mut(leg.femur) {
                f.translation = hip;
                f.rotation = Quat::from_rotation_arc(Vec3::Y, (kn - hip).normalize_or(Vec3::Y));
            }
            if let Ok(mut tb) = bones.get_mut(leg.tibia) {
                tb.translation = kn;
                tb.rotation = Quat::from_rotation_arc(Vec3::Y, (foot - kn).normalize_or(Vec3::NEG_Y));
            }
        }
    }
}
