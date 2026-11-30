//! Tyrannosaurs for the jungle moon, after the pulp covers: huge, green,
//! scaly and hungry. Procedurally built on a bone hierarchy, animated with a
//! stomping walk, swaying tail and snapping jaw. They hunt whoever is on foot
//! nearby, and otherwise go for the crashed colony ship.

use bevy::prelude::*;

use crate::{
    combat::{DamageQueue, Health, HitSphere},
    gear::Scannable,
    humanoid::Side,
    meshes::{profile, spline, textured_tube, tube},
    player::{Player, PlayerSet},
    textures::hash3,
};

pub struct TrexPlugin;

impl Plugin for TrexPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, (dino_ai, dino_anim).chain().after(PlayerSet));
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum DinoState {
    Wander,
    Hunt,
    Attack,
    Dead,
}

#[derive(Component)]
pub struct Dino {
    pub state: DinoState,
    pub heading: f32,
    pub speed: f32,
    pub phase: f32,
    /// Attack animation progress (0..1), or negative when not attacking.
    pub attack: f32,
    pub bit: bool,
    pub dead_t: f32,
    pub roar: f32,
    pub wander: Vec2,
    pub think: f32,
    /// Seconds left feeding on a kill.
    pub feed: f32,
    /// The deck it walks on.
    pub deck: Entity,
}

/// Something dinosaurs will attack when nobody is on foot nearby.
#[derive(Component)]
pub struct DinoBait {
    pub reach: f32,
}

#[derive(Component, Clone, Copy, PartialEq, Debug)]
enum Bone {
    Hips,
    Tail(u8),
    Neck,
    Head,
    Jaw,
    Thigh(Side),
    Shin(Side),
    Foot(Side),
}

#[derive(Resource)]
pub struct DinoAssets {
    glow: Handle<StandardMaterial>,
    spine: Handle<StandardMaterial>,
    skin: Handle<StandardMaterial>,
    belly: Handle<StandardMaterial>,
    teeth: Handle<StandardMaterial>,
    spot: Handle<Mesh>,
    mouth: Handle<StandardMaterial>,
}

impl DinoAssets {
    pub fn new(images: &mut Assets<Image>, meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>) -> Self {
        let tex = crate::textures::scale_textures(31);
        let albedo = images.add(tex.albedo);
        let normal = images.add(tex.normal);
        Self {
            glow: materials.add(StandardMaterial { base_color: Color::BLACK, emissive: LinearRgba::rgb(0.2, 2.4, 2.8), ..default() }),
            spine: materials.add(StandardMaterial { base_color: Color::srgb(0.16, 0.12, 0.1), perceptual_roughness: 0.35, ..default() }),
            skin: materials.add(StandardMaterial {
                base_color: Color::srgb(0.62, 0.85, 0.75),
                base_color_texture: Some(albedo.clone()),
                normal_map_texture: Some(normal.clone()),
                perceptual_roughness: 0.55,
                ..default()
            }),
            belly: materials.add(StandardMaterial {
                base_color: Color::srgb(0.85, 0.85, 0.45),
                base_color_texture: Some(albedo),
                normal_map_texture: Some(normal),
                perceptual_roughness: 0.6,
                ..default()
            }),
            teeth: materials.add(StandardMaterial { base_color: Color::srgb(0.95, 0.92, 0.8), perceptual_roughness: 0.3, ..default() }),
            spot: meshes.add(Sphere::new(0.11).mesh().ico(1).unwrap()),
            mouth: materials.add(StandardMaterial { base_color: Color::srgb(0.55, 0.06, 0.06), perceptual_roughness: 0.4, ..default() }),
        }
    }
}

fn swept(ctrl: &[Vec3], radii: &[Vec2], per: usize) -> Mesh {
    let path = spline(ctrl, per);
    let r = profile(radii, path.len());
    textured_tube(&path, &r, 18, 0.9)
}

pub fn spawn_dino(commands: &mut Commands, meshes: &mut Assets<Mesh>, a: &DinoAssets, deck: Entity, pos: Vec2, heading: f32) -> Entity {
    let v3 = Vec3::new;
    let root = commands
        .spawn((
            Name::new("Tyrannosaur"),
            crate::moon::Grounded::default(),
            Dino {
                state: DinoState::Wander,
                heading,
                speed: 0.0,
                phase: hash3(pos.x as i32, pos.y as i32, 0, 5) * 6.0,
                attack: -1.0,
                bit: false,
                dead_t: 0.0,
                roar: 0.0,
                wander: pos,
                think: 0.0,
                feed: 0.0,
                deck,
            },
            Health::new(14.0),
            crate::projectile::Bleeds,
            Transform::from_xyz(pos.x, 0.0, pos.y).with_rotation(Quat::from_rotation_y(heading)),
            Visibility::default(),
            ChildOf(deck),
        ))
        .id();
    let bone = |commands: &mut Commands, parent: Entity, b: Bone, at: Vec3| {
        commands.spawn((b, Transform::from_translation(at), Visibility::default(), ChildOf(parent))).id()
    };
    let mut part = |commands: &mut Commands, parent: Entity, m: Mesh, mat: &Handle<StandardMaterial>, t: Transform| {
        commands.spawn((Mesh3d(meshes.add(m)), MeshMaterial3d(mat.clone()), t, ChildOf(parent))).id()
    };
    let hit = |commands: &mut Commands, parent: Entity, at: Vec3, radius: f32| {
        commands.spawn((HitSphere { radius, owner: root }, Transform::from_translation(at), Visibility::default(), ChildOf(parent)));
    };

    let hips = bone(commands, root, Bone::Hips, v3(0.0, 5.0, 0.0));
    part(
        commands,
        hips,
        swept(
            &[v3(0.0, 0.6, 2.0), v3(0.0, 0.4, 0.5), v3(0.0, 0.5, -1.2), v3(0.0, 0.9, -2.8), v3(0.0, 1.5, -4.0)],
            &[Vec2::new(1.0, 1.1), Vec2::new(1.45, 1.6), Vec2::new(1.55, 1.85), Vec2::new(1.25, 1.6), Vec2::new(0.85, 0.95)],
            5,
        ),
        &a.skin,
        Transform::default(),
    );
    // Pale belly plate.
    part(
        commands,
        hips,
        swept(&[v3(0.0, -0.4, 0.8), v3(0.0, -0.6, -1.2), v3(0.0, 0.0, -3.0)], &[Vec2::new(0.9, 0.6), Vec2::new(1.2, 0.9), Vec2::new(0.9, 0.7)], 5),
        &a.belly,
        Transform::default(),
    );
    hit(commands, hips, v3(0.0, 0.6, -0.4), 1.6);
    hit(commands, hips, v3(0.0, 0.5, 1.2), 1.2);
    // Alien: a ridge of dorsal blades and bioluminescent spots down the flanks.
    for k in 0..9 {
        let t = k as f32 / 8.0;
        let at = v3(0.0, 0.6, 2.0).lerp(v3(0.0, 1.6, -3.8), t) + v3(0.0, 1.45 + (t * 3.0).sin() * 0.25, 0.0);
        let len = 0.6 + (t * std::f32::consts::PI).sin() * 1.2;
        part(commands, hips, Cone { radius: 0.18, height: len }.into(), &a.spine, Transform::from_translation(at + Vec3::Y * len * 0.4).with_rotation(Quat::from_rotation_x(0.45)));
    }
    for s in [-1.0f32, 1.0] {
        for k in 0..7 {
            let z = 1.2 - k as f32 * 0.8;
            let e = commands.spawn((Mesh3d(a.spot.clone()), MeshMaterial3d(a.glow.clone()), Transform::from_xyz(s * (1.45 - (k as f32 - 3.0).abs() * 0.05), 0.3 + (k % 2) as f32 * 0.35, z), ChildOf(hips))).id();
            let _ = e;
        }
    }
    hit(commands, hips, v3(0.0, 1.0, -2.6), 1.4);
    // Tail in three swinging sections.
    let t0 = bone(commands, hips, Bone::Tail(0), v3(0.0, 0.5, 1.8));
    part(commands, t0, swept(&[v3(0.0, 0.0, 0.0), v3(0.0, -0.3, 2.5), v3(0.0, -0.7, 5.0)], &[Vec2::new(1.0, 1.05), Vec2::new(0.72, 0.78), Vec2::new(0.47, 0.5)], 4), &a.skin, Transform::default());
    hit(commands, t0, v3(0.0, -0.2, 1.4), 0.9);
    hit(commands, t0, v3(0.0, -0.5, 3.6), 0.65);
    let t1 = bone(commands, t0, Bone::Tail(1), v3(0.0, -0.7, 5.0));
    part(commands, t1, swept(&[v3(0.0, 0.0, -0.2), v3(0.0, -0.5, 2.3), v3(0.0, -1.2, 4.5)], &[Vec2::new(0.48, 0.52), Vec2::new(0.3, 0.33), Vec2::new(0.16, 0.17)], 4), &a.skin, Transform::default());
    hit(commands, t1, v3(0.0, -0.4, 1.6), 0.45);
    hit(commands, t1, v3(0.0, -0.9, 3.4), 0.3);
    let t2 = bone(commands, t1, Bone::Tail(2), v3(0.0, -1.2, 4.5));
    part(commands, t2, swept(&[v3(0.0, 0.0, -0.2), v3(0.0, -0.2, 2.0), v3(0.0, -0.5, 4.0)], &[Vec2::new(0.17, 0.18), Vec2::new(0.09, 0.1), Vec2::new(0.02, 0.02)], 4), &a.skin, Transform::default());
    // Neck, head, jaw.
    let neck = bone(commands, hips, Bone::Neck, v3(0.0, 1.4, -3.9));
    part(commands, neck, swept(&[v3(0.0, -0.2, 0.3), v3(0.0, 0.7, -0.9), v3(0.0, 1.1, -1.7)], &[Vec2::new(0.9, 1.0), Vec2::new(0.78, 0.88), Vec2::new(0.72, 0.8)], 4), &a.skin, Transform::default());
    hit(commands, neck, v3(0.0, 0.5, -0.8), 0.85);
    let head = bone(commands, neck, Bone::Head, v3(0.0, 1.1, -1.6));
    part(
        commands,
        head,
        swept(
            &[v3(0.0, 0.3, 0.6), v3(0.0, 0.38, -0.4), v3(0.0, 0.2, -1.6), v3(0.0, 0.0, -2.6), v3(0.0, -0.12, -3.05)],
            &[Vec2::new(0.72, 0.8), Vec2::new(0.78, 0.82), Vec2::new(0.6, 0.55), Vec2::new(0.42, 0.38), Vec2::new(0.18, 0.18)],
            4,
        ),
        &a.skin,
        Transform::default(),
    );
    hit(commands, head, v3(0.0, 0.3, -0.5), 0.8);
    hit(commands, head, v3(0.0, 0.05, -1.8), 0.55);
    // Frill of bony spars fanning back from the skull.
    for k in 0..7 {
        let ang = (k as f32 / 6.0 - 0.5) * 2.4;
        let dir = v3(ang.sin(), ang.cos() * 0.8 + 0.4, 0.9).normalize();
        let path = spline(&[v3(0.0, 0.6, 0.3), v3(0.0, 0.6, 0.3) + dir * 1.0, v3(0.0, 0.6, 0.3) + dir * 1.9 + v3(0.0, 0.0, 0.3)], 3);
        part(commands, head, tube(&path, &profile(&[Vec2::splat(0.1), Vec2::splat(0.05), Vec2::splat(0.01)], path.len()), 6), &a.spine, Transform::default());
    }
    for s in [-1.0f32, 1.0] {
        // Three glowing eyes a side, stacked along the brow.
        for k in 0..3 {
            part(commands, head, Sphere::new(0.1 - k as f32 * 0.02).mesh().uv(10, 8), &a.glow, Transform::from_xyz(s * (0.6 - k as f32 * 0.07), 0.55 + k as f32 * 0.12, -0.45 - k as f32 * 0.32));
        }
        part(commands, head, Cuboid::new(0.25, 0.12, 0.6).into(), &a.skin, Transform::from_xyz(s * 0.55, 0.72, -0.5).with_rotation(Quat::from_rotation_z(s * 0.3)));
        // Upper teeth, pointing down.
        for k in 0..7 {
            let z = -0.7 - k as f32 * 0.33;
            let x = s * (0.42 - k as f32 * 0.03);
            let len = 0.32 - k as f32 * 0.02;
            part(commands, head, Cone { radius: 0.06, height: len }.into(), &a.teeth, Transform::from_xyz(x, -0.18 - len * 0.5, z).with_rotation(Quat::from_rotation_x(std::f32::consts::PI)));
        }
    }
    let jaw = bone(commands, head, Bone::Jaw, v3(0.0, -0.15, -0.2));
    part(commands, jaw, swept(&[v3(0.0, 0.0, 0.3), v3(0.0, -0.18, -1.2), v3(0.0, -0.28, -2.7)], &[Vec2::new(0.56, 0.42), Vec2::new(0.44, 0.32), Vec2::new(0.22, 0.15)], 4), &a.skin, Transform::default());
    part(commands, jaw, swept(&[v3(0.0, 0.12, 0.0), v3(0.0, 0.05, -1.6)], &[Vec2::new(0.32, 0.08), Vec2::new(0.18, 0.05)], 3), &a.mouth, Transform::default());
    // Mandible tusks curving out of the jaw corners.
    for s in [-1.0f32, 1.0] {
        let path = spline(&[v3(s * 0.45, -0.1, -0.6), v3(s * 0.85, -0.35, -1.3), v3(s * 0.7, -0.1, -2.0)], 4);
        part(commands, jaw, tube(&path, &profile(&[Vec2::splat(0.12), Vec2::splat(0.07), Vec2::splat(0.01)], path.len()), 8), &a.teeth, Transform::default());
    }
    for s in [-1.0f32, 1.0] {
        for k in 0..6 {
            let z = -0.6 - k as f32 * 0.35;
            let len = 0.26 - k as f32 * 0.02;
            part(commands, jaw, Cone { radius: 0.05, height: len }.into(), &a.teeth, Transform::from_xyz(s * (0.36 - k as f32 * 0.03), 0.12 + len * 0.5, z));
        }
    }
    // Mantis-like forelimbs ending in scythe claws, folded under the chest.
    for s in [-1.0f32, 1.0] {
        let path = [v3(s * 1.0, 0.5, -3.2), v3(s * 1.4, -0.6, -3.9), v3(s * 1.2, -0.2, -4.9)];
        part(commands, hips, tube(&spline(&path, 4), &profile(&[Vec2::splat(0.32), Vec2::splat(0.2), Vec2::splat(0.16)], 9), 10), &a.skin, Transform::default());
        let blade = [v3(s * 1.2, -0.2, -4.9), v3(s * 1.15, -1.0, -4.6), v3(s * 1.05, -1.4, -3.9)];
        part(commands, hips, tube(&spline(&blade, 4), &profile(&[Vec2::new(0.1, 0.16), Vec2::new(0.05, 0.12), Vec2::splat(0.01)], 9), 8), &a.spine, Transform::default());
    }
    // Legs.
    for side in [Side::Left, Side::Right] {
        let sg = side.sign();
        let thigh = bone(commands, hips, Bone::Thigh(side), v3(sg * 1.2, -0.3, 0.2));
        part(commands, thigh, swept(&[v3(0.0, 0.4, 0.0), v3(0.0, -1.2, -0.4), v3(0.0, -2.3, -0.5)], &[Vec2::new(1.0, 1.15), Vec2::new(0.8, 0.9), Vec2::new(0.5, 0.55)], 4), &a.skin, Transform::default());
        hit(commands, thigh, v3(0.0, -0.9, -0.3), 0.9);
        let shin = bone(commands, thigh, Bone::Shin(side), v3(0.0, -2.3, -0.5));
        part(commands, shin, swept(&[v3(0.0, 0.0, 0.0), v3(0.0, -1.0, 0.5), v3(0.0, -1.9, 0.9)], &[Vec2::new(0.5, 0.55), Vec2::new(0.36, 0.38), Vec2::new(0.3, 0.3)], 4), &a.skin, Transform::default());
        hit(commands, shin, v3(0.0, -0.9, 0.45), 0.45);
        let foot = bone(commands, shin, Bone::Foot(side), v3(0.0, -1.9, 0.9));
        hit(commands, foot, v3(0.0, -0.45, -0.6), 0.4);
        part(commands, foot, swept(&[v3(0.0, 0.0, 0.0), v3(0.0, -0.55, -0.35)], &[Vec2::splat(0.3), Vec2::splat(0.26)], 3), &a.skin, Transform::default());
        for dx in [-0.35f32, 0.0, 0.35] {
            let path = [v3(0.0, -0.55, -0.35), v3(dx, -0.6, -0.9), v3(dx * 1.2, -0.62, -1.4)];
            part(commands, foot, tube(&spline(&path, 3), &profile(&[Vec2::splat(0.15), Vec2::splat(0.06)], 7), 10), &a.skin, Transform::default());
            part(commands, foot, Cone { radius: 0.06, height: 0.25 }.into(), &a.teeth, Transform::from_xyz(dx * 1.2, -0.62, -1.5).with_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)));
        }
    }
    commands.entity(root).insert(Scannable::new(
        "RAZORBACK",
        "Apex predator, about 20 m nose to tail. Six eyes, mantis forelimbs, bioluminescent hide. Bites through hull plate. Aim for the head.",
        3.0,
    ));
    root
}

/// Hunts players on foot nearby, else chews on bait (the colony ship).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn dino_ai(
    time: Res<Time>,
    mut damage: ResMut<DamageQueue>,
    mut sfx: ResMut<crate::audio::SfxQueue>,
    mut gore: ResMut<crate::projectile::Gore>,
    mut hurt: ResMut<crate::combat::HurtFlash>,
    globals: Query<&GlobalTransform>,
    player: Single<(Entity, &ChildOf, &Transform, &Health), (With<Player>, Without<Dino>)>,
    bait: Query<(Entity, &Transform, &Health, &DinoBait, &ChildOf), Without<Dino>>,
    snakes: Query<(Entity, &crate::snake::Snake, &Health), Without<Dino>>,
    grazers: Query<(Entity, &Transform, &Health, &crate::fauna::Grazer), Without<Dino>>,
    mut dinos: Query<(Entity, &mut Dino, &mut Transform, &Health)>,
) {
    let dt = time.delta_secs().min(0.05);
    let (player_e, player_deck, ptf, php) = *player;
    for (dino_e, mut d, mut tf, hp) in &mut dinos {
        let world = globals.get(dino_e).map(|g| g.transform_point(Vec3::new(0.0, 7.0, -7.0))).unwrap_or_default();
        if !hp.alive() {
            d.state = DinoState::Dead;
        }
        if d.state == DinoState::Dead {
            d.dead_t += dt;
            d.speed = 0.0;
            continue;
        }
        if d.state != DinoState::Dead && d.roar <= -6.0 - hash3(dino_e.to_bits() as i32, (time.elapsed_secs() / 4.0) as i32, 0, 3) * 10.0 {
            // Roars now and then, more often when it has prey.
            d.roar = 1.6;
            sfx.play(crate::audio::Sfx::Roar, world, 3.0);
        }
        if hp.since_hit < 0.1 && d.roar <= 0.0 {
            d.roar = 1.6;
            sfx.play(crate::audio::Sfx::Roar, world, 3.0);
        }
        d.roar -= dt;
        tf.translation.y = 0.0;
        let me = Vec2::new(tf.translation.x, tf.translation.z);
        if d.feed > 0.0 {
            // Feeding on a kill: stay put and chew.
            d.feed -= dt;
            d.speed = 0.0;
            d.attack = if d.attack < 0.0 { 0.3 } else { d.attack };
            d.attack = (d.attack + dt / 1.6) % 1.0;
            d.bit = true;
            continue;
        }
        // Choose prey: you, a serpent that strays too close, or a grazer.
        let mut prey: Option<(Entity, Vec2, f32)> = None;
        let consider = |e: Entity, p: Vec2, reach: f32, range: f32, prey: &mut Option<(Entity, Vec2, f32)>| {
            if p.distance(me) < range && prey.is_none_or(|(_, q, _)| p.distance(me) < q.distance(me)) {
                *prey = Some((e, p, reach));
            }
        };
        if player_deck.parent() == d.deck && php.alive() {
            let p = Vec2::new(ptf.translation.x, ptf.translation.z);
            consider(player_e, p, 6.5, if hp.since_hit < 15.0 { 400.0 } else { 90.0 }, &mut prey);
        }
        for (se, s, shp) in &snakes {
            if s.deck == d.deck && shp.alive() {
                consider(se, s.head, 7.0, 40.0, &mut prey);
            }
        }
        for (ge, gtf, ghp, g) in &grazers {
            if g.deck == d.deck && ghp.alive() {
                consider(ge, gtf.translation.xz(), 6.5, 70.0, &mut prey);
            }
        }
        if prey.is_none() {
            for (e, btf, bhp, bait, parent) in &bait {
                if parent.parent() == d.deck && bhp.alive() {
                    let b = Vec2::new(btf.translation.x, btf.translation.z);
                    if b.distance(me) < 220.0 {
                        prey = Some((e, b, bait.reach));
                    }
                }
            }
        }
        let goal = match prey {
            Some((_, p, _)) => p,
            None => {
                d.think -= dt;
                if d.think <= 0.0 || d.wander.distance(me) < 5.0 {
                    let h = hash3((time.elapsed_secs() * 10.0) as i32, me.x as i32, 1, 7);
                    let a = h * std::f32::consts::TAU;
                    d.wander = Vec2::new(a.cos(), a.sin()) * (60.0 + h * 140.0);
                    d.think = 12.0;
                }
                d.wander
            }
        };
        let to = goal - me;
        let dist = to.length();
        let reach = prey.map(|p| p.2).unwrap_or(0.0);
        d.state = if prey.is_none() {
            DinoState::Wander
        } else if dist < reach + 1.0 || d.attack >= 0.0 {
            DinoState::Attack
        } else {
            DinoState::Hunt
        };
        // Turn toward the goal, -Z forward.
        let want = (-to.x).atan2(-to.y);
        let diff = (want - d.heading + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
        d.heading += diff.clamp(-0.9 * dt, 0.9 * dt);
        let target_speed = match d.state {
            DinoState::Wander => 3.0,
            DinoState::Hunt => 7.5,
            _ => 0.0,
        } * (1.0 - (diff.abs() / 1.5).min(0.8));
        d.speed += (target_speed - d.speed).clamp(-6.0 * dt, 3.0 * dt);
        let fwd = Vec2::new(-d.heading.sin(), -d.heading.cos());
        let mut next = me + fwd * d.speed * dt;
        if next.length() > 330.0 {
            next = next.normalize() * 330.0;
        }
        tf.translation.x = next.x;
        tf.translation.z = next.y;
        tf.rotation = Quat::from_rotation_y(d.heading);
        // Bite.
        if d.state == DinoState::Attack {
            if d.attack < 0.0 && diff.abs() < 0.5 {
                d.attack = 0.0;
                d.bit = false;
            }
            if d.attack >= 0.0 {
                d.attack += dt / 1.1;
                if d.attack > 0.55 && !d.bit {
                    d.bit = true;
                    if let Some((e, p, r)) = prey {
                        sfx.play(crate::audio::Sfx::Bite, world, 2.0);
                        if p.distance(Vec2::new(tf.translation.x, tf.translation.z)) < r + 2.5 {
                            let dmg = if e == player_e {
                                34.0
                            } else if snakes.contains(e) {
                                8.0
                            } else if grazers.contains(e) {
                                10.0
                            } else {
                                60.0
                            };
                            damage.0.push((e, dmg));
                            // A kill: settle in to feed.
                            let left = snakes.get(e).map(|(_, _, h)| h.hp).or(grazers.get(e).map(|(_, _, h, _)| h.hp)).unwrap_or(f32::MAX);
                            if left <= dmg {
                                d.feed = 14.0;
                            }
                            if snakes.contains(e) || grazers.contains(e) {
                                if let Ok(vg) = globals.get(e) {
                                    gore.0.push((vg.translation() + Vec3::Y, Vec3::Y, 14, Some(d.deck)));
                                }
                            }
                            if e == player_e {
                                // You bleed.
                                if let Ok(pg) = globals.get(player_e) {
                                    let chest = pg.transform_point(Vec3::Y * 1.2);
                                    gore.0.push((chest, (chest - world).normalize_or(Vec3::Y) + Vec3::Y * 0.3, 18, Some(d.deck)));
                                    sfx.play(crate::audio::Sfx::Hurt, chest, 1.5);
                                }
                                hurt.0 = 1.0;
                            }
                        }
                    }
                }
                if d.attack >= 1.0 {
                    d.attack = -1.0;
                }
            }
        }
    }
}

fn dino_anim(
    time: Res<Time>,
    mut dinos: Query<(Entity, &mut Dino)>,
    mut roots: Query<&mut Transform, (With<Dino>, Without<Bone>)>,
    children: Query<&Children>,
    mut bones: Query<(&Bone, &mut Transform), Without<Dino>>,
) {
    let dt = time.delta_secs();
    let t = time.elapsed_secs();
    for (e, mut d) in &mut dinos {
        d.phase += d.speed * dt * 0.5;
        let m = (d.speed / 5.0).min(1.3);
        let ph = d.phase;
        let dead = d.state == DinoState::Dead;
        if dead {
            // Topple onto its side.
            if let Ok(mut tf) = roots.get_mut(e) {
                let k = (d.dead_t / 1.4).min(1.0);
                let k = k * k;
                tf.rotation = Quat::from_rotation_y(d.heading) * Quat::from_rotation_z(k * 1.45);
                tf.translation.y = -k * 0.8;
            }
        }
        let jaw_open = if dead {
            0.5
        } else if d.attack >= 0.0 {
            // Open wide, then snap shut.
            if d.attack < 0.5 { d.attack * 1.6 } else { (1.0 - d.attack) * 1.6 }
        } else if d.roar > 0.0 {
            0.75
        } else {
            0.08 + (t * 0.7).sin().max(0.0) * 0.1
        };
        let lunge = if d.attack >= 0.0 { (d.attack * std::f32::consts::PI).sin() } else { 0.0 };
        for b in children.iter_descendants(e) {
            let Ok((bone, mut tf)) = bones.get_mut(b) else { continue };
            let leg = |side: Side| if side == Side::Left { ph } else { ph + std::f32::consts::PI };
            tf.rotation = match *bone {
                Bone::Hips => {
                    tf.translation.y = 5.0 + if dead { 0.0 } else { (ph * 2.0).cos().abs() * 0.12 * m - lunge * 0.4 };
                    Quat::from_rotation_z(ph.sin() * 0.04 * m) * Quat::from_rotation_x(lunge * 0.15)
                }
                Bone::Tail(i) => {
                    let sway = (t * 1.3 + i as f32 * 0.8 + ph * 0.5).sin() * (0.1 + 0.05 * i as f32);
                    Quat::from_rotation_y(if dead { 0.15 * i as f32 } else { sway }) * Quat::from_rotation_x(0.04)
                }
                Bone::Neck => Quat::from_rotation_x(if d.roar > 0.0 && !dead { 0.35 } else { (ph * 2.0).sin() * 0.05 * m - lunge * 0.35 }),
                Bone::Head => Quat::from_rotation_x(if d.roar > 0.0 && !dead { 0.25 } else { -lunge * 0.2 }),
                Bone::Jaw => Quat::from_rotation_x(-jaw_open * 0.9),
                Bone::Thigh(s) => Quat::from_rotation_x(if dead { 0.4 } else { leg(s).sin() * 0.42 * m }),
                Bone::Shin(s) => Quat::from_rotation_x(if dead { -0.5 } else { -(0.05 + (leg(s) + 1.3).sin().max(0.0) * 0.45) * m }),
                Bone::Foot(s) => Quat::from_rotation_x(if dead { 0.3 } else { leg(s).cos() * 0.22 * m }),
            };
        }
    }
}

/// Keeps a population of `want` living dinosaurs on a deck, respawning at the
/// jungle's edge; clears away old carcasses.
pub fn maintain_population(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    assets: &DinoAssets,
    deck: Entity,
    dinos: &Query<(Entity, &Dino)>,
    want: usize,
    seed: u32,
) {
    let mut alive = 0;
    for (e, d) in dinos {
        if d.deck != deck {
            continue;
        }
        if d.state == DinoState::Dead {
            if d.dead_t > 45.0 {
                commands.entity(e).despawn();
            }
        } else {
            alive += 1;
        }
    }
    if alive < want {
        let a = hash3(seed as i32, alive as i32, 0, 13) * std::f32::consts::TAU;
        let pos = Vec2::new(a.cos(), a.sin()) * 260.0;
        let heading = (pos.x).atan2(pos.y);
        spawn_dino(commands, meshes, assets, deck, pos, heading);
    }
}

