//! The rest of the jungle moon's wildlife:
//! - **Grazers**: six-legged herd animals that crop the scrub in loose groups
//!   and stampede away from anything dangerous. Prey for everything.
//! - **Skitterers**: knee-high, quick, nervous lizard-things.
//! - **Gliders**: manta-like fliers wheeling over the site on slow wingbeats.

use bevy::{light::NotShadowCaster, prelude::*};

use crate::{
    combat::{Health, HitSphere},
    gear::Scannable,
    meshes::{profile, spline, textured_tube, tube},
    moon::MoonDeck,
    player::{Player, PlayerSet},
    projectile::Bleeds,
    snake::Snake,
    textures::hash3,
    trex::Dino,
};

pub struct FaunaPlugin;

impl Plugin for FaunaPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_fauna.after(crate::moon::spawn_moon))
            .add_systems(Update, (populate_patches, grazers, skitterers, gliders, animate_legs).after(PlayerSet));
    }
}

/// A herd animal. `herd` is the herd's home point; they drift around it.
#[derive(Component)]
pub struct Grazer {
    pub deck: Entity,
    herd: Vec2,
    heading: f32,
    speed: f32,
    phase: f32,
    goal: Vec2,
    think: f32,
    pub dead_t: f32,
}

#[derive(Component)]
pub(crate) struct Skitterer {
    heading: f32,
    speed: f32,
    phase: f32,
    burst: f32,
}

#[derive(Component)]
pub(crate) struct Glider {
    center: Vec2,
    radius: f32,
    height: f32,
    angle: f32,
    speed: f32,
    wings: [Entity; 2],
    falling: f32,
}

/// Leg pivots that swing with gait phase.
#[derive(Component)]
struct Leg {
    owner: Entity,
    offset: f32,
    swing: f32,
}

#[derive(Resource, Clone)]
pub struct FaunaAssets {
    hide: Handle<StandardMaterial>,
    stripe: Handle<StandardMaterial>,
    lizard: Handle<StandardMaterial>,
    wing: Handle<StandardMaterial>,
    glow: Handle<StandardMaterial>,
    eye: Handle<StandardMaterial>,
}

/// Wildlife already placed on this patch of ground.
#[derive(Component)]
struct Populated;

fn spawn_fauna(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    deck: Single<Entity, With<MoonDeck>>,
) {
    let deck = *deck;
    let hide = materials.add(StandardMaterial { base_color: Color::srgb(0.55, 0.45, 0.3), perceptual_roughness: 0.75, ..default() });
    let stripe = materials.add(StandardMaterial { base_color: Color::srgb(0.22, 0.16, 0.12), perceptual_roughness: 0.8, ..default() });
    let lizard = materials.add(StandardMaterial { base_color: Color::srgb(0.25, 0.5, 0.45), perceptual_roughness: 0.4, metallic: 0.2, ..default() });
    let wing = materials.add(StandardMaterial {
        base_color: Color::srgba(0.35, 0.25, 0.4, 0.92),
        alpha_mode: AlphaMode::Blend,
        double_sided: true,
        cull_mode: None,
        perceptual_roughness: 0.6,
        ..default()
    });
    let glow = materials.add(StandardMaterial { base_color: Color::BLACK, emissive: LinearRgba::rgb(0.3, 2.0, 2.4), ..default() });
    let eye = materials.add(StandardMaterial { base_color: Color::srgb(0.02, 0.02, 0.02), perceptual_roughness: 0.1, ..default() });

    let fa = FaunaAssets { hide, stripe, lizard, wing, glow, eye };
    commands.entity(deck).insert(Populated);
    for (h, home) in [Vec2::new(-120.0, 60.0), Vec2::new(90.0, 120.0), Vec2::new(-60.0, -140.0)].into_iter().enumerate() {
        spawn_herd(&mut commands, &mut meshes, &fa, deck, home, h as i32, 6);
    }
    for k in 0..14 {
        let at = Vec2::new(hash3(k, 0, 4, 19) - 0.5, hash3(k, 1, 4, 19) - 0.5) * 300.0;
        spawn_skitterer(&mut commands, &mut meshes, &fa, deck, at, k);
    }
    for k in 0..7 {
        let c = Vec2::new(hash3(k, 0, 8, 13) - 0.5, hash3(k, 1, 8, 13) - 0.5) * 200.0;
        spawn_glider(&mut commands, &mut meshes, &fa, deck, c, k);
    }
    commands.insert_resource(fa);
}

/// Every new stretch of ground you land on or walk onto gets its own wildlife:
/// a grazing herd, critters, gliders overhead, and sometimes a predator.
#[allow(clippy::too_many_arguments)]
fn populate_patches(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    fa: Option<Res<FaunaAssets>>,
    dinos: Option<Res<crate::trex::DinoAssets>>,
    snakes: Option<Res<crate::snake::SnakeAssets>>,
    // (Not under the worlds' set pieces: they have their own creatures.)
    patches: Query<(Entity, &crate::moon::PatchCell, &crate::ship::Deck), (With<crate::moon::SurfacePatch>, Without<Populated>, Without<crate::sites::SiteCell>)>,
) {
    let Some(fa) = fa else { return };
    for (deck, cell, dk) in &patches {
        commands.entity(deck).insert(Populated);
        // (From the cell and world, not where it sits on screen: the same
        // creatures in every player's game.)
        let world = dk.ground.as_ref().map_or(0, |g| g.world) as i64;
        let k = cell.key ^ (world << 40);
        let seed = (k ^ (k >> 32)) as i32;
        let r = |k: i32| hash3(seed, k, 3, 71);
        // Keep clear of the middle, where you (or your ship) arrived.
        let away = |k: i32, d: f32| {
            let a = r(k) * std::f32::consts::TAU;
            Vec2::new(a.cos(), a.sin()) * (d + r(k + 1) * 30.0)
        };
        if r(0) < 0.75 {
            spawn_herd(&mut commands, &mut meshes, &fa, deck, away(1, 45.0), seed, 3 + (r(3) * 4.0) as i32);
        }
        for k in 0..(2 + (r(4) * 4.0) as i32) {
            spawn_skitterer(&mut commands, &mut meshes, &fa, deck, away(10 + k * 2, 15.0), seed + k);
        }
        for k in 0..(r(5) * 3.0) as i32 {
            spawn_glider(&mut commands, &mut meshes, &fa, deck, away(30 + k * 2, 10.0), seed + k);
        }
        if r(6) < 0.25 {
            if let Some(a) = &dinos {
                crate::trex::spawn_dino(&mut commands, &mut meshes, a, deck, away(40, 70.0), r(7) * 6.28);
            }
        } else if r(6) < 0.45 {
            if let Some(a) = &snakes {
                crate::snake::spawn_snake(&mut commands, &mut meshes, a, deck, away(42, 60.0), r(8) * 6.28);
            }
        }
    }
}

fn spawn_herd(commands: &mut Commands, meshes: &mut Assets<Mesh>, fa: &FaunaAssets, deck: Entity, home: Vec2, h: i32, count: i32) {
    let FaunaAssets { hide, stripe, eye, .. } = fa;
    {
        for k in 0..count {
            let r = |j: i32| hash3(h, k, j, 81);
            let at = home + Vec2::new(r(0) - 0.5, r(1) - 0.5) * 24.0;
            let root = commands
                .spawn((
                    Name::new("Grazer"),
                    crate::moon::Grounded::default(),
                    Grazer { deck, herd: home, heading: r(2) * 6.28, speed: 0.0, phase: r(3) * 6.0, goal: at, think: 0.0, dead_t: 0.0 },
                    Health::new(5.0),
                    Bleeds,
                    Scannable::new("GRAZER", "Six-legged herd browser, about 3 m long. Skittish. Everything here eats them.", 1.8),
                    Transform::from_xyz(at.x, 0.0, at.y),
                    Visibility::default(),
                    ChildOf(deck),
                ))
                .id();
            let v3 = Vec3::new;
            let body = spline(&[v3(0.0, 1.5, 1.4), v3(0.0, 1.6, 0.0), v3(0.0, 1.55, -1.3)], 4);
            let br = profile(&[Vec2::new(0.5, 0.55), Vec2::new(0.65, 0.7), Vec2::new(0.5, 0.55)], body.len());
            commands.spawn((Mesh3d(meshes.add(textured_tube(&body, &br, 14, 0.8))), MeshMaterial3d(hide.clone()), Transform::default(), ChildOf(root)));
            for z in [-0.6f32, 0.0, 0.6] {
                commands.spawn((Mesh3d(meshes.add(Cuboid::new(1.0, 0.12, 0.15))), MeshMaterial3d(stripe.clone()), Transform::from_xyz(0.0, 2.15, z), NotShadowCaster, ChildOf(root)));
            }
            let neck = spline(&[v3(0.0, 1.6, -1.2), v3(0.0, 1.9, -1.9), v3(0.0, 1.5, -2.6), v3(0.0, 1.2, -3.0)], 3);
            commands.spawn((Mesh3d(meshes.add(tube(&neck, &profile(&[Vec2::splat(0.3), Vec2::splat(0.22), Vec2::splat(0.25), Vec2::splat(0.12)], neck.len()), 10))), MeshMaterial3d(hide.clone()), Transform::default(), ChildOf(root)));
            for s in [-1.0f32, 1.0] {
                commands.spawn((Mesh3d(meshes.add(Sphere::new(0.06).mesh().ico(3).unwrap())), MeshMaterial3d(eye.clone()), Transform::from_xyz(s * 0.16, 1.55, -2.6), ChildOf(root)));
                for (i, z) in [-0.9f32, 0.0, 0.9].into_iter().enumerate() {
                    let leg = commands
                        .spawn((
                            Leg { owner: root, offset: i as f32 * 2.1 + if s > 0.0 { 3.14 } else { 0.0 }, swing: 0.55 },
                            Transform::from_xyz(s * 0.45, 1.3, z),
                            Visibility::default(),
                            ChildOf(root),
                        ))
                        .id();
                    let lp = [v3(0.0, 0.0, 0.0), v3(s * 0.15, -0.65, -0.1), v3(s * 0.1, -1.3, 0.05)];
                    commands.spawn((Mesh3d(meshes.add(tube(&spline(&lp, 3), &profile(&[Vec2::splat(0.11), Vec2::splat(0.07), Vec2::splat(0.06)], 7), 8))), MeshMaterial3d(stripe.clone()), Transform::default(), ChildOf(leg)));
                }
            }
            for z in [-1.0f32, 0.6] {
                commands.spawn((HitSphere { radius: 0.8, owner: root }, Transform::from_xyz(0.0, 1.55, z), Visibility::default(), ChildOf(root)));
            }
            commands.spawn((HitSphere { radius: 0.35, owner: root }, Transform::from_xyz(0.0, 1.3, -2.8), Visibility::default(), ChildOf(root)));
        }
    }

}

fn spawn_skitterer(commands: &mut Commands, meshes: &mut Assets<Mesh>, fa: &FaunaAssets, deck: Entity, at: Vec2, k: i32) {
    let lizard = &fa.lizard;
    {
        let r = |j: i32| hash3(k, j, 4, 19);
        let root = commands
            .spawn((
                crate::moon::Grounded::default(),
                Skitterer { heading: r(2) * 6.28, speed: 0.0, phase: 0.0, burst: r(3) * 3.0 },
                Health::new(1.0),
                Bleeds,
                Scannable::new("SKITTERER", "Quick little scavenger. Mostly tail and nerves.", 0.6),
                Transform::from_xyz(at.x, 0.0, at.y),
                Visibility::default(),
                ChildOf(deck),
            ))
            .id();
        let body = spline(&[Vec3::new(0.0, 0.2, -0.35), Vec3::new(0.0, 0.22, 0.0), Vec3::new(0.0, 0.15, 0.4), Vec3::new(0.0, 0.1, 0.9)], 3);
        commands.spawn((
            Mesh3d(meshes.add(tube(&body, &profile(&[Vec2::splat(0.07), Vec2::splat(0.11), Vec2::splat(0.06), Vec2::splat(0.01)], body.len()), 8))),
            MeshMaterial3d(lizard.clone()),
            Transform::default(),
            NotShadowCaster,
            ChildOf(root),
        ));
        for (z, s) in [(-0.2f32, -1.0f32), (-0.2, 1.0), (0.2, -1.0), (0.2, 1.0)] {
            let leg = commands
                .spawn((Leg { owner: root, offset: if (z < 0.0) == (s < 0.0) { 0.0 } else { 3.14 }, swing: 0.9 }, Transform::from_xyz(s * 0.08, 0.2, z), Visibility::default(), ChildOf(root)))
                .id();
            commands.spawn((Mesh3d(meshes.add(Cylinder::new(0.02, 0.2))), MeshMaterial3d(lizard.clone()), Transform::from_xyz(s * 0.06, -0.1, 0.0).with_rotation(Quat::from_rotation_z(s * 0.7)), NotShadowCaster, ChildOf(leg)));
        }
        commands.spawn((HitSphere { radius: 0.2, owner: root }, Transform::from_xyz(0.0, 0.2, 0.0), Visibility::default(), ChildOf(root)));
    }

}

fn spawn_glider(commands: &mut Commands, meshes: &mut Assets<Mesh>, fa: &FaunaAssets, deck: Entity, center: Vec2, k: i32) {
    let FaunaAssets { lizard, wing, glow, .. } = fa;
    {
        let r = |j: i32| hash3(k, j, 8, 13);
        let root = commands
            .spawn((
                Health::new(4.0),
                Bleeds,
                Scannable::new("GLIDER", "Rides the thermals over the plateau. Wingspan around 9 m. Harmless, probably.", 3.0),
                Transform::default(),
                Visibility::default(),
                ChildOf(deck),
            ))
            .id();
        commands.spawn((Mesh3d(meshes.add(Sphere::new(1.0).mesh().ico(2).unwrap())), MeshMaterial3d(lizard.clone()), Transform::default().with_scale(Vec3::new(0.9, 0.35, 2.2)), ChildOf(root)));
        let tail = spline(&[Vec3::new(0.0, 0.0, 1.8), Vec3::new(0.0, 0.1, 3.5), Vec3::new(0.0, -0.1, 5.5)], 4);
        commands.spawn((Mesh3d(meshes.add(tube(&tail, &profile(&[Vec2::splat(0.18), Vec2::splat(0.06), Vec2::splat(0.01)], tail.len()), 6))), MeshMaterial3d(lizard.clone()), Transform::default(), ChildOf(root)));
        let mut wings = [Entity::PLACEHOLDER; 2];
        for (i, s) in [-1.0f32, 1.0].into_iter().enumerate() {
            let w = commands.spawn((Transform::from_xyz(s * 0.7, 0.0, 0.0), Visibility::default(), ChildOf(root))).id();
            let spar = spline(&[Vec3::ZERO, Vec3::new(s * 2.5, 0.2, -0.3), Vec3::new(s * 4.6, 0.0, 0.6)], 4);
            commands.spawn((Mesh3d(meshes.add(tube(&spar, &profile(&[Vec2::new(1.6, 0.06), Vec2::new(1.1, 0.05), Vec2::new(0.1, 0.02)], spar.len()), 8))), MeshMaterial3d(wing.clone()), Transform::default(), NotShadowCaster, ChildOf(w)));
            for j in 0..3 {
                commands.spawn((Mesh3d(meshes.add(Sphere::new(0.12).mesh().ico(3).unwrap())), MeshMaterial3d(glow.clone()), Transform::from_xyz(s * (1.4 + j as f32 * 1.0), -0.06, 0.1), NotShadowCaster, ChildOf(w)));
            }
            wings[i] = w;
        }
        commands.entity(root).insert(crate::moon::Grounded::default());
        // Walking pace round a long loop (angular speed from 1.2-2 m/s).
        let radius = 40.0 + r(2) * 80.0;
        commands.entity(root).insert(Glider {
            center,
            radius,
            height: 30.0 + r(3) * 40.0,
            angle: r(4) * 6.28,
            speed: (1.2 + r(5) * 0.8) / radius * if r(6) < 0.5 { 1.0 } else { -1.0 },
            wings,
            falling: 0.0,
        });
        commands.spawn((HitSphere { radius: 1.6, owner: root }, Transform::default(), Visibility::default(), ChildOf(root)));
    }
}

#[allow(clippy::type_complexity)]
fn grazers(
    time: Res<Time>,
    player: Single<(&Transform, &ChildOf), (With<Player>, Without<Grazer>)>,
    dinos: Query<(&Transform, &Dino), Without<Grazer>>,
    snakes: Query<&Snake>,
    mut herd: Query<(Entity, &mut Grazer, &mut Transform, &Health)>,
) {
    let dt = time.delta_secs().min(0.05);
    let (ptf, pdeck) = *player;
    for (e, mut g, mut tf, hp) in &mut herd {
        if !hp.alive() {
            g.dead_t += dt;
            let k = (g.dead_t / 0.8).min(1.0);
            tf.rotation = Quat::from_rotation_y(g.heading) * Quat::from_rotation_z(k * 1.5);
            tf.translation.y = -k * 0.6;
            continue;
        }
        let me = tf.translation.xz();
        // What's scary nearby?
        let mut threat: Option<Vec2> = None;
        let mut near = |p: Vec2, r: f32| {
            if p.distance(me) < r && threat.is_none_or(|t| p.distance(me) < t.distance(me)) {
                threat = Some(p);
            }
        };
        if pdeck.parent() == g.deck {
            near(ptf.translation.xz(), 22.0);
        }
        for (dt_, d) in &dinos {
            if d.deck == g.deck && d.state != crate::trex::DinoState::Dead {
                near(dt_.translation.xz(), 60.0);
            }
        }
        for s in &snakes {
            if s.deck == g.deck && s.state != crate::snake::SnakeState::Dead {
                near(s.head, 40.0);
            }
        }
        if hp.since_hit < 4.0 {
            near(me + Vec2::new(0.1, 0.0), 100.0);
        }
        let (goal, target_speed) = match threat {
            Some(t) => (me + (me - t).normalize_or(Vec2::X) * 30.0, 9.0),
            None => {
                g.think -= dt;
                if g.think <= 0.0 {
                    let h = |j: i32| hash3(e.to_bits() as i32, (time.elapsed_secs() / 7.0) as i32, j, 3);
                    g.goal = g.herd + Vec2::new(h(0) - 0.5, h(1) - 0.5) * 40.0;
                    g.think = 5.0 + h(2) * 8.0;
                }
                (g.goal, if g.goal.distance(me) > 3.0 { 1.4 } else { 0.0 })
            }
        };
        let to = goal - me;
        let want = (-to.x).atan2(-to.y);
        let diff = (want - g.heading + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
        g.heading += diff.clamp(-2.5 * dt, 2.5 * dt);
        g.speed += (target_speed - g.speed).clamp(-8.0 * dt, 6.0 * dt);
        let fwd = Vec2::new(-g.heading.sin(), -g.heading.cos());
        let mut next = me + fwd * g.speed * dt;
        if next.length() > 330.0 {
            next = next.normalize() * 330.0;
        }
        // Drift the herd home with it when it bolts.
        if threat.is_some() {
            g.herd = g.herd.lerp(next, dt * 0.05);
        }
        g.phase += g.speed * dt * 2.2;
        tf.translation = Vec3::new(next.x, (g.phase * 2.0).sin().abs() * 0.05 * (g.speed / 9.0).min(1.0), next.y);
        tf.rotation = Quat::from_rotation_y(g.heading);
    }
}

fn skitterers(time: Res<Time>, player: Single<&Transform, (With<Player>, Without<Skitterer>)>, mut q: Query<(Entity, &mut Skitterer, &mut Transform, &Health)>) {
    let dt = time.delta_secs().min(0.05);
    for (e, mut s, mut tf, hp) in &mut q {
        if !hp.alive() {
            tf.rotation = Quat::from_rotation_z(3.1);
            tf.translation.y = 0.0;
            continue;
        }
        s.burst -= dt;
        let me = tf.translation.xz();
        let flee = player.translation.xz().distance(me) < 10.0;
        if s.burst <= 0.0 || flee {
            let h = hash3(e.to_bits() as i32, (time.elapsed_secs() * 3.0) as i32, 0, 5);
            s.burst = 0.6 + h * 2.5;
            s.heading = if flee {
                let away = me - player.translation.xz();
                (-away.x).atan2(-away.y) + (h - 0.5)
            } else {
                h * 6.28
            };
            s.speed = if h < 0.4 && !flee { 0.0 } else { 6.0 + h * 4.0 };
        }
        s.speed *= 1.0 - dt * 0.8;
        let fwd = Vec2::new(-s.heading.sin(), -s.heading.cos());
        let mut next = me + fwd * s.speed * dt;
        if next.length() > 330.0 {
            next = next.normalize() * 320.0;
        }
        s.phase += s.speed * dt * 6.0;
        tf.translation = Vec3::new(next.x, 0.0, next.y);
        tf.rotation = Quat::from_rotation_y(s.heading) * Quat::from_rotation_y((s.phase).sin() * 0.15);
    }
}

fn gliders(time: Res<Time>, mut q: Query<(&mut Glider, &mut Transform, &Health, &mut crate::moon::Grounded)>, mut wings: Query<&mut Transform, Without<Glider>>) {
    let dt = time.delta_secs();
    let t = time.elapsed_secs();
    for (mut g, mut tf, hp, mut grounded) in &mut q {
        grounded.floor_only = !hp.alive();
        if !hp.alive() {
            // Shot down: tumble to the ground.
            g.falling += dt;
            tf.translation.y = (tf.translation.y - g.falling * 9.0 * dt).max(0.3);
            tf.rotate_local_z(dt * 2.0);
            continue;
        }
        g.angle += g.speed * dt;
        let c = g.center + Vec2::new(g.angle.cos(), g.angle.sin()) * g.radius;
        let tangent = Vec2::new(-g.angle.sin(), g.angle.cos()) * g.speed.signum();
        // On the ground (they're stilt-walkers now: nothing here flies),
        // pacing their long loops.
        let _ = g.height;
        tf.translation = Vec3::new(c.x, 0.0, c.y);
        tf.rotation = Quat::from_rotation_y((-tangent.x).atan2(-tangent.y));
        let flap = (t * 1.6 + g.radius).sin() * 0.45;
        for (i, w) in g.wings.iter().enumerate() {
            if let Ok(mut wt) = wings.get_mut(*w) {
                wt.rotation = Quat::from_rotation_z(if i == 0 { -flap } else { flap });
            }
        }
    }
}

fn animate_legs(
    grazers: Query<(&Grazer, &Health)>,
    skitterers: Query<(&Skitterer, &Health)>,
    mut legs: Query<(&Leg, &mut Transform)>,
) {
    for (leg, mut tf) in &mut legs {
        let (phase, amount) = if let Ok((g, hp)) = grazers.get(leg.owner) {
            (g.phase, if hp.alive() { (g.speed / 4.0).min(1.0) } else { 0.0 })
        } else if let Ok((s, hp)) = skitterers.get(leg.owner) {
            (s.phase, if hp.alive() { (s.speed / 6.0).min(1.0) } else { 0.0 })
        } else {
            continue;
        };
        tf.rotation = Quat::from_rotation_x((phase + leg.offset).sin() * leg.swing * amount);
    }
}
