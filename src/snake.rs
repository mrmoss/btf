//! Giant serpents of the jungle moon: some 35 m of dark, iridescent body
//! with glowing amber markings, a hooded head with four eyes and long fangs.
//!
//! They slither in S-curves (the body follows the trail the head lays down),
//! rear up to strike, and hunt anyone on foot. Shoot them and they bleed.

use std::collections::VecDeque;

use bevy::{light::NotShadowCaster, prelude::*};

use crate::{
    audio::{Sfx, SfxQueue},
    combat::{DamageQueue, Health, HitSphere, HurtFlash},
    gear::Scannable,
    meshes::{profile, spline, textured_tube, tube},
    player::{Player, PlayerSet},
    projectile::{Bleeds, Gore},
    textures::hash3,
};

pub struct SnakePlugin;

impl Plugin for SnakePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, (snake_ai, snake_body).chain().after(PlayerSet));
    }
}

/// Body stations along the serpent, spaced [`SPACING`] apart.
const N: usize = 40;
const SPACING: f32 = 0.9;
/// Trail samples are laid down every half spacing.
const STEP: f32 = SPACING * 0.5;
/// Hit spheres every few stations.
const HIT_EVERY: usize = 2;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum SnakeState {
    Wander,
    Hunt,
    Strike,
    Dead,
}

#[derive(Component)]
pub struct Snake {
    pub state: SnakeState,
    pub deck: Entity,
    /// Head position on the deck (y ignored) and heading (-Z forward).
    pub head: Vec2,
    pub heading: f32,
    pub speed: f32,
    /// Distance travelled, drives the slither wave.
    pub travelled: f32,
    /// Head positions, newest first, one every STEP metres.
    trail: VecDeque<Vec2>,
    /// Strike progress (0..1) or negative when not striking.
    pub strike: f32,
    bit: bool,
    pub dead_t: f32,
    hiss: f32,
    /// Seconds left feeding on a kill.
    pub feed: f32,
    wander: Vec2,
    think: f32,
    body_mesh: Handle<Mesh>,
    head_e: Entity,
    jaw_e: Entity,
    hits: Vec<Entity>,
    spots: Vec<Entity>,
}

#[derive(Resource)]
pub struct SnakeAssets {
    skin: Handle<StandardMaterial>,
    belly: Handle<StandardMaterial>,
    glow: Handle<StandardMaterial>,
    fang: Handle<StandardMaterial>,
    mouth: Handle<StandardMaterial>,
    spot: Handle<Mesh>,
}

impl SnakeAssets {
    pub fn new(images: &mut Assets<Image>, meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>) -> Self {
        let tex = crate::textures::scale_textures(57);
        let albedo = images.add(tex.albedo);
        let normal = images.add(tex.normal);
        Self {
            skin: materials.add(StandardMaterial {
                base_color: Color::srgb(0.32, 0.22, 0.45),
                base_color_texture: Some(albedo.clone()),
                normal_map_texture: Some(normal.clone()),
                metallic: 0.35,
                perceptual_roughness: 0.3,
                ..default()
            }),
            belly: materials.add(StandardMaterial {
                base_color: Color::srgb(0.7, 0.6, 0.35),
                base_color_texture: Some(albedo),
                normal_map_texture: Some(normal),
                perceptual_roughness: 0.5,
                ..default()
            }),
            glow: materials.add(StandardMaterial { base_color: Color::BLACK, emissive: LinearRgba::rgb(5.0, 2.2, 0.3), ..default() }),
            fang: materials.add(StandardMaterial { base_color: Color::srgb(0.95, 0.93, 0.85), perceptual_roughness: 0.25, ..default() }),
            mouth: materials.add(StandardMaterial { base_color: Color::srgb(0.5, 0.05, 0.08), perceptual_roughness: 0.4, ..default() }),
            spot: meshes.add(Sphere::new(0.18).mesh().ico(1).unwrap()),
        }
    }
}

/// Body radius at station `i` (0 = head end): thick through the middle,
/// tapering to a whip of a tail.
fn radius(i: usize) -> f32 {
    let t = i as f32 / (N - 1) as f32;
    if t < 0.08 {
        0.75 + t / 0.08 * 0.45
    } else if t < 0.55 {
        1.2 + ((t - 0.08) / 0.47 * std::f32::consts::PI).sin() * 0.15
    } else {
        1.2 * (1.0 - (t - 0.55) / 0.45).powf(1.3) + 0.05
    }
}

pub fn spawn_snake(commands: &mut Commands, meshes: &mut Assets<Mesh>, a: &SnakeAssets, deck: Entity, at: Vec2, heading: f32) -> Entity {
    let v3 = Vec3::new;
    let root = commands
        .spawn((
            Name::new("Serpent"),
            Health::new(20.0),
            Bleeds,
            Transform::default(),
            Visibility::default(),
            ChildOf(deck),
        ))
        .id();
    // Initial trail: stretched out behind the head.
    let back = Vec2::new(heading.sin(), heading.cos());
    let trail: VecDeque<Vec2> = (0..N * 2 + 4).map(|k| at + back * k as f32 * STEP).collect();
    let body_mesh = meshes.add(Mesh::from(Cuboid::new(1.0, 1.0, 1.0)));
    // The body mesh is rebuilt every frame, so its bounds can't be trusted for culling.
    commands.spawn((Mesh3d(body_mesh.clone()), MeshMaterial3d(a.skin.clone()), Transform::default(), bevy::camera::visibility::NoFrustumCulling, ChildOf(root)));

    // Head: a flat, wedge skull with a hood, four eyes, a hinged jaw and fangs.
    let head = commands.spawn((Transform::default(), Visibility::default(), ChildOf(root))).id();
    let mut part = |commands: &mut Commands, parent: Entity, m: Mesh, mat: &Handle<StandardMaterial>, t: Transform| {
        commands.spawn((Mesh3d(meshes.add(m)), MeshMaterial3d(mat.clone()), t, ChildOf(parent))).id()
    };
    let skull = spline(&[v3(0.0, 0.1, 0.5), v3(0.0, 0.15, -0.4), v3(0.0, 0.05, -1.4), v3(0.0, -0.05, -2.0)], 4);
    let skull_r = profile(&[Vec2::new(0.8, 0.55), Vec2::new(0.95, 0.5), Vec2::new(0.6, 0.3), Vec2::new(0.2, 0.12)], skull.len());
    part(commands, head, textured_tube(&skull, &skull_r, 16, 0.6), &a.skin, Transform::default());
    for s in [-1.0f32, 1.0] {
        // Hood: fanned spars with webbing behind the head.
        for k in 0..4 {
            let ang = 0.5 + k as f32 * 0.32;
            let dir = v3(s * ang.sin(), ang.cos() * 0.6, 0.35).normalize();
            let p = spline(&[v3(s * 0.4, 0.2, 0.6), v3(s * 0.4, 0.2, 0.6) + dir * 1.2, v3(s * 0.4, 0.2, 0.6) + dir * 2.2 + v3(0.0, 0.0, 0.4)], 3);
            part(commands, head, tube(&p, &profile(&[Vec2::splat(0.08), Vec2::splat(0.05), Vec2::splat(0.01)], p.len()), 6), &a.belly, Transform::default());
        }
        part(commands, head, Sphere::new(1.0).mesh().ico(2).unwrap(), &a.skin, Transform::from_xyz(s * 1.1, 0.5, 0.9).with_scale(Vec3::new(0.9, 0.9, 0.08)).with_rotation(Quat::from_rotation_y(s * 0.5)));
        // Four eyes, two per side.
        for k in 0..2 {
            part(commands, head, Sphere::new(0.09 - k as f32 * 0.02).mesh().uv(8, 6), &a.glow, Transform::from_xyz(s * (0.55 - k as f32 * 0.12), 0.38 + k as f32 * 0.08, -0.5 - k as f32 * 0.35));
        }
    }
    let jaw = commands.spawn((Transform::from_xyz(0.0, -0.15, 0.3), Visibility::default(), ChildOf(head))).id();
    let lower = spline(&[v3(0.0, 0.0, 0.0), v3(0.0, -0.1, -1.2), v3(0.0, -0.15, -2.1)], 4);
    part(commands, jaw, textured_tube(&lower, &profile(&[Vec2::new(0.7, 0.25), Vec2::new(0.5, 0.2), Vec2::new(0.15, 0.08)], lower.len()), 14, 0.6), &a.belly, Transform::default());
    part(commands, jaw, tube(&lower, &profile(&[Vec2::new(0.5, 0.06), Vec2::new(0.3, 0.05), Vec2::new(0.1, 0.03)], lower.len()), 8), &a.mouth, Transform::from_xyz(0.0, 0.12, 0.0));
    for s in [-1.0f32, 1.0] {
        // Long curved fangs hinged from the front of the upper jaw.
        let f = spline(&[v3(s * 0.25, -0.05, -1.5), v3(s * 0.28, -0.45, -1.55), v3(s * 0.22, -0.75, -1.4)], 3);
        part(commands, head, tube(&f, &profile(&[Vec2::splat(0.07), Vec2::splat(0.045), Vec2::splat(0.005)], f.len()), 8), &a.fang, Transform::default());
    }
    // Hit spheres and glowing markings, repositioned along the body each frame.
    let hits = (0..N / HIT_EVERY)
        .map(|k| {
            commands
                .spawn((HitSphere { radius: radius(k * HIT_EVERY) * 1.0, owner: root }, Transform::default(), Visibility::default(), ChildOf(root)))
                .id()
        })
        .collect();
    let spots = (0..12)
        .map(|_| commands.spawn((Mesh3d(a.spot.clone()), MeshMaterial3d(a.glow.clone()), Transform::default(), NotShadowCaster, ChildOf(root))).id())
        .collect();
    commands.spawn((HitSphere { radius: 1.0, owner: root }, Transform::from_xyz(0.0, 0.0, -0.9), Visibility::default(), ChildOf(head)));
    commands.entity(root).insert((
        Snake {
            state: SnakeState::Wander,
            deck,
            head: at,
            heading,
            speed: 0.0,
            travelled: 0.0,
            trail,
            strike: -1.0,
            bit: false,
            dead_t: 0.0,
            hiss: 0.0,
            feed: 0.0,
            wander: at,
            think: 0.0,
            body_mesh,
            head_e: head,
            jaw_e: jaw,
            hits,
            spots,
        },
        Scannable::new(
            "GREAT SERPENT",
            "Around 35 m long. Hunts by heat; four eyes, two of them pit organs. Venom unknown. Strikes faster than you can run.",
            3.0,
        ),
    ));
    root
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn snake_ai(
    time: Res<Time>,
    mut damage: ResMut<DamageQueue>,
    mut sfx: ResMut<SfxQueue>,
    mut gore: ResMut<Gore>,
    mut hurt: ResMut<HurtFlash>,
    globals: Query<&GlobalTransform>,
    player: Single<(Entity, &ChildOf, &Transform, &Health), (With<Player>, Without<Snake>)>,
    dinos: Query<(Entity, &crate::trex::Dino, &Transform, &Health), Without<Snake>>,
    grazers: Query<(Entity, &Transform, &Health, &crate::fauna::Grazer), Without<Snake>>,
    mut snakes: Query<(Entity, &mut Snake, &Health)>,
) {
    let dt = time.delta_secs().min(0.05);
    let (player_e, player_deck, ptf, php) = *player;
    for (e, mut s, hp) in &mut snakes {
        let head_world = globals.get(e).map(|g| g.transform_point(Vec3::new(s.head.x, 2.0, s.head.y))).unwrap_or_default();
        if !hp.alive() {
            if s.state != SnakeState::Dead {
                sfx.play(Sfx::Hiss, head_world, 3.0);
            }
            s.state = SnakeState::Dead;
        }
        if s.state == SnakeState::Dead {
            s.dead_t += dt;
            s.speed = 0.0;
            continue;
        }
        s.hiss -= dt;
        if hp.since_hit < 0.1 && s.hiss <= 0.0 {
            s.hiss = 2.0;
            sfx.play(Sfx::Hiss, head_world, 3.0);
        }
        let me = s.head;
        if s.feed > 0.0 {
            s.feed -= dt;
            s.speed = 0.0;
            continue;
        }
        // Prey: you, a razorback that comes too close, or a grazer.
        let mut prey: Option<Vec2> = None;
        let mut prey_e: Option<Entity> = None;
        let consider = |e: Entity, p: Vec2, range: f32, prey: &mut Option<Vec2>, prey_e: &mut Option<Entity>| {
            if p.distance(me) < range && prey.is_none_or(|q| p.distance(me) < q.distance(me)) {
                *prey = Some(p);
                *prey_e = Some(e);
            }
        };
        if player_deck.parent() == s.deck && php.alive() {
            let p = Vec2::new(ptf.translation.x, ptf.translation.z);
            consider(player_e, p, if hp.since_hit < 15.0 { 400.0 } else { 70.0 }, &mut prey, &mut prey_e);
        }
        for (de, d, dtf, dhp) in &dinos {
            if d.deck == s.deck && dhp.alive() {
                consider(de, dtf.translation.xz(), 35.0, &mut prey, &mut prey_e);
            }
        }
        for (ge, gtf, ghp, g) in &grazers {
            if g.deck == s.deck && ghp.alive() {
                consider(ge, gtf.translation.xz(), 60.0, &mut prey, &mut prey_e);
            }
        }
        let goal = match prey {
            Some(p) => p,
            None => {
                s.think -= dt;
                if s.think <= 0.0 || s.wander.distance(me) < 6.0 {
                    let h = hash3((time.elapsed_secs() * 10.0) as i32, e.to_bits() as i32, 2, 9);
                    let a = h * std::f32::consts::TAU;
                    s.wander = Vec2::new(a.cos(), a.sin()) * (40.0 + h * 200.0);
                    s.think = 15.0;
                }
                s.wander
            }
        };
        let to = goal - me;
        let dist = to.length();
        if s.strike < 0.0 {
            s.state = match prey {
                None => SnakeState::Wander,
                Some(_) if dist < 6.0 => SnakeState::Strike,
                Some(_) => SnakeState::Hunt,
            };
            if s.state == SnakeState::Strike {
                s.strike = 0.0;
                s.bit = false;
                sfx.play(Sfx::Hiss, head_world, 2.5);
            }
        }
        // Steer, with a slithering weave on top of the true heading.
        let want = (-to.x).atan2(-to.y);
        let diff = (want - s.heading + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
        s.heading += diff.clamp(-1.4 * dt, 1.4 * dt);
        let target_speed = match s.state {
            SnakeState::Wander => 3.5,
            SnakeState::Hunt => 8.5,
            _ => 0.0,
        };
        s.speed += (target_speed - s.speed).clamp(-10.0 * dt, 4.0 * dt);
        let weave = (s.travelled * 0.35).sin() * 0.7 * (s.speed / 8.5).min(1.0).max(0.3);
        let h = s.heading + weave;
        let fwd = Vec2::new(-h.sin(), -h.cos());
        let step = s.speed * dt;
        let mut next = me + fwd * step;
        if next.length() > 330.0 {
            next = next.normalize() * 330.0;
        }
        s.head = next;
        s.travelled += step;
        // Lay down trail points every STEP metres.
        while s.trail.front().is_some_and(|f| f.distance(s.head) >= STEP) {
            let f = *s.trail.front().unwrap();
            let p = f + (s.head - f).normalize() * STEP;
            s.trail.push_front(p);
            s.trail.truncate(N * 2 + 4);
        }
        // Strike: rear back, lunge, snap.
        if s.strike >= 0.0 {
            s.strike += dt / 1.2;
            if s.strike > 0.6 && !s.bit {
                s.bit = true;
                sfx.play(Sfx::Bite, head_world, 2.0);
                if let (Some(p), Some(target)) = (prey, prey_e) {
                    if p.distance(s.head) < 8.0 && target != player_e {
                        let dmg = if dinos.contains(target) { 5.0 } else { 10.0 };
                        damage.0.push((target, dmg));
                        let left = dinos.get(target).map(|(_, _, _, h)| h.hp).or(grazers.get(target).map(|(_, _, h, _)| h.hp)).unwrap_or(f32::MAX);
                        if left <= dmg {
                            s.feed = 12.0;
                        }
                        if let Ok(vg) = globals.get(target) {
                            gore.0.push((vg.translation() + Vec3::Y, Vec3::Y, 12, Some(s.deck)));
                        }
                    }
                    if p.distance(s.head) < 8.0 && target == player_e {
                        damage.0.push((player_e, 25.0));
                        hurt.0 = 1.0;
                        if let Ok(pg) = globals.get(player_e) {
                            let chest = pg.transform_point(Vec3::Y * 1.2);
                            gore.0.push((chest, (chest - head_world).normalize_or(Vec3::Y) + Vec3::Y * 0.3, 16, Some(s.deck)));
                            sfx.play(Sfx::Hurt, chest, 1.5);
                        }
                    }
                }
            }
            if s.strike >= 1.0 {
                s.strike = -1.0;
            }
        }
    }
}

/// Rebuilds each serpent's body along its trail and poses head, jaw, hit
/// spheres and markings.
#[allow(clippy::type_complexity)]
fn snake_body(
    time: Res<Time>,
    mut meshes: ResMut<Assets<Mesh>>,
    snakes: Query<&Snake, Without<crate::skins::Reskinned>>,
    decks: Query<&crate::ship::Deck>,
    mut parts: Query<&mut Transform, Without<Snake>>,
) {
    // Reskinned serpents (all of them, normally) wear a model: their old
    // procedural body is hidden, so don't rebuild it every frame.
    let t = time.elapsed_secs();
    for s in &snakes {
        let deck = decks.get(s.deck).ok();
        let dead = s.state == SnakeState::Dead;
        let rear = if dead {
            0.0
        } else if s.strike >= 0.0 {
            // Rise up, then drive forward and down.
            let k = s.strike;
            if k < 0.45 { k / 0.45 } else { (1.0 - (k - 0.45) / 0.55).max(0.0) }
        } else if s.state == SnakeState::Hunt {
            0.35 + (t * 2.0).sin() * 0.05
        } else {
            0.15
        };
        let lunge = if s.strike > 0.45 { ((s.strike - 0.45) / 0.2).min(1.0) * (1.0 - ((s.strike - 0.65) / 0.35).clamp(0.0, 1.0)) } else { 0.0 };
        // Stations along the trail; the front of the body lifts off the ground.
        let mut path = Vec::with_capacity(N);
        let mut radii = Vec::with_capacity(N);
        for i in 0..N {
            let p = s.trail.get(i * 2).copied().unwrap_or(s.head);
            let r = radius(i) * if dead { 0.92 } else { 1.0 };
            let lift_k = (1.0 - i as f32 / 10.0).max(0.0);
            let lift = lift_k * lift_k * rear * 5.0;
            let breathe = if dead { 0.0 } else { (t * 1.5 + i as f32 * 0.2).sin() * 0.03 };
            let ground = deck.map(|d| d.ground_y(p)).unwrap_or(0.0);
            path.push(Vec3::new(p.x, ground + r * if dead { 0.7 } else { 1.0 } + lift, p.y));
            radii.push(Vec2::new(r * (1.0 + breathe), r * 0.85));
        }
        // Push the head forward during the lunge.
        let lead = (path[0] - path[1]).normalize_or(Vec3::NEG_Z);
        path[0] += lead * lunge * 3.0;
        path[1] += lead * lunge * 1.5;
        if let Some(m) = meshes.get_mut(&s.body_mesh) {
            *m = textured_tube(&path, &radii, 16, 1.2);
        }
        // Head sits on the front of the body, looking along it.
        let fwd = (path[0] - path[2]).normalize_or(Vec3::NEG_Z);
        if let Ok(mut h) = parts.get_mut(s.head_e) {
            h.translation = path[0] + fwd * 0.4;
            h.look_to(fwd, Vec3::Y);
            if dead {
                h.rotate_local_z(1.2);
            }
        }
        let open = if dead {
            0.6
        } else if s.strike >= 0.0 {
            if s.strike < 0.6 { (s.strike / 0.6) * 1.1 } else { ((1.0 - s.strike) / 0.4).max(0.0) * 1.1 }
        } else {
            0.05 + (t * 0.8).sin().max(0.0) * 0.1
        };
        if let Ok(mut j) = parts.get_mut(s.jaw_e) {
            j.rotation = Quat::from_rotation_x(-open);
        }
        for (k, e) in s.hits.iter().enumerate() {
            if let Ok(mut tf) = parts.get_mut(*e) {
                tf.translation = path[(k * HIT_EVERY).min(N - 1)];
            }
        }
        // Amber markings along the spine.
        for (k, e) in s.spots.iter().enumerate() {
            let i = 4 + k * 2;
            if let Ok(mut tf) = parts.get_mut(*e) {
                let side = if k % 2 == 0 { 1.0 } else { -1.0 };
                let dir = (path[i - 1] - path[i + 1]).normalize_or(Vec3::Z);
                let lateral = dir.cross(Vec3::Y).normalize_or(Vec3::X);
                tf.translation = path[i] + Vec3::Y * radii[i].y * 0.75 + lateral * side * radii[i].x * 0.45;
                tf.scale = Vec3::splat(radius(i) / 1.2);
            }
        }
    }
}

/// Keeps `want` serpents alive on the deck; clears old carcasses.
pub fn maintain(commands: &mut Commands, meshes: &mut Assets<Mesh>, a: &SnakeAssets, deck: Entity, snakes: &Query<(Entity, &Snake)>, want: usize, seed: u32) {
    let mut alive = 0;
    for (e, s) in snakes {
        if s.deck != deck {
            continue;
        }
        if s.state == SnakeState::Dead {
            if s.dead_t > 60.0 {
                commands.entity(e).despawn();
            }
        } else {
            alive += 1;
        }
    }
    if alive < want {
        let a2 = hash3(seed as i32, alive as i32, 7, 41) * std::f32::consts::TAU;
        let at = Vec2::new(a2.cos(), a2.sin()) * 240.0;
        spawn_snake(commands, meshes, a, deck, at, at.x.atan2(at.y));
    }
}
