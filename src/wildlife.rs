//! The jungle moon's small wildlife, the life of a warm coast: what you'd
//! see walking up from the beach into the grass.
//! - **Shore crabs** along the tideline, feeding, scuttling sideways, and
//!   running for the water when you come near.
//! - **Sand monitors**: lizards basking in the open, ambling about with the
//!   sprawled, side-to-side walk of a lizard, and sprinting off when startled.
//! - **Strandpipers**: little flocking birds feeding on the ground, hopping
//!   and pecking, that go up all together at any alarm, fly off in a loose
//!   bunch and come down again somewhere else.
//! - **Sea kites**: long-winged seabirds wheeling over the shore and the
//!   water, hardly ever beating their wings.
//! - Butterflies over the grass and dragonflies over the water (scenery:
//!   each game has its own).
//!
//! Everything but the insects is a `Beast`: the host's game runs them and
//! tells the others where they are (see netsync).

use bevy::{light::NotShadowCaster, prelude::*};

use crate::{
    audio::{Sfx, SfxQueue},
    combat::{Health, HitSphere},
    gear::Scannable,
    meshes::{profile, spline, tube},
    moon::{Grounded, PatchCell, SurfacePatch},
    player::{Mimic, Player, PlayerSet},
    projectile::Bleeds,
    ship::Deck,
    textures::hash3,
};

pub struct WildlifePlugin;

impl Plugin for WildlifePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup)
            .add_systems(Update, (populate, crabs, lizards, flocks, birds, kites, insects, limbs).chain().after(PlayerSet));
    }
}

/// One of the wild creatures here (any kind): kept in step across games.
#[derive(Component)]
pub struct Beast;

/// How a creature's limbs are moving: the gait's phase and how hard
/// (walking), the wingbeat's phase and how hard, and how far the wings are
/// folded (1: shut along the body).
#[derive(Component, Default)]
struct Gait {
    /// How long it's been about (still for its first moments, while the
    /// games agree on which creature it is: see netsync's key_movers).
    age: f32,
    phase: f32,
    amount: f32,
    flap: f32,
    flap_amt: f32,
    fold: f32,
}

/// A jointed part: `base` turned about `axis` by sin(phase + offset) x swing
/// (from the owner's gait, or its wingbeat), and swept back by `fold` x the
/// owner's fold.
#[derive(Component)]
struct Limb {
    owner: Entity,
    base: Quat,
    axis: Vec3,
    offset: f32,
    swing: f32,
    wing: bool,
    fold: f32,
}

impl Limb {
    fn leg(owner: Entity, axis: Vec3, offset: f32, swing: f32) -> Self {
        Self { owner, base: Quat::IDENTITY, axis, offset, swing, wing: false, fold: 0.0 }
    }
    fn wing(owner: Entity, base: Quat, axis: Vec3, offset: f32, swing: f32, fold: f32) -> Self {
        Self { owner, base, axis, offset, swing, wing: true, fold }
    }
}

#[derive(Resource)]
struct WildAssets {
    ball: Handle<Mesh>,
    stick: Handle<Mesh>,
    cone: Handle<Mesh>,
    crab_leg: [Handle<Mesh>; 2],
    lizard: LizardMeshes,
    flat: Handle<Mesh>,
    gull_inner: [Handle<Mesh>; 2],
    gull_outer: [Handle<Mesh>; 2],
    fly_wing: Handle<Mesh>,
    shells: Vec<Handle<StandardMaterial>>,
    scales: Vec<Handle<StandardMaterial>>,
    belly: Handle<StandardMaterial>,
    plumage: Vec<(Handle<StandardMaterial>, Handle<StandardMaterial>)>,
    white: Handle<StandardMaterial>,
    grey: Handle<StandardMaterial>,
    dark: Handle<StandardMaterial>,
    beak: Handle<StandardMaterial>,
    eye: Handle<StandardMaterial>,
    flutter: Vec<Handle<StandardMaterial>>,
    gauze: Handle<StandardMaterial>,
    dragon: Handle<StandardMaterial>,
}

struct LizardMeshes {
    torso: Handle<Mesh>,
    head: Handle<Mesh>,
    tail: [Handle<Mesh>; 3],
    upper: [Handle<Mesh>; 2],
    lower: [Handle<Mesh>; 2],
}

fn setup(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>) {
    let v3 = Vec3::new;
    let mut mat = |c: Color, rough: f32| materials.add(StandardMaterial { base_color: c, perceptual_roughness: rough, ..default() });
    let shells = vec![
        mat(Color::srgb(0.78, 0.36, 0.18), 0.45),
        mat(Color::srgb(0.82, 0.68, 0.48), 0.6),
        mat(Color::srgb(0.55, 0.22, 0.2), 0.45),
    ];
    let scales = vec![
        mat(Color::srgb(0.36, 0.33, 0.22), 0.65),
        mat(Color::srgb(0.25, 0.36, 0.2), 0.6),
        mat(Color::srgb(0.62, 0.52, 0.38), 0.7),
    ];
    let belly = mat(Color::srgb(0.78, 0.74, 0.6), 0.7);
    let plumage = vec![
        (mat(Color::srgb(0.45, 0.38, 0.3), 0.9), mat(Color::srgb(0.9, 0.88, 0.84), 0.9)),
        (mat(Color::srgb(0.32, 0.3, 0.28), 0.9), mat(Color::srgb(0.85, 0.82, 0.78), 0.9)),
        (mat(Color::srgb(0.55, 0.45, 0.25), 0.9), mat(Color::srgb(0.92, 0.85, 0.6), 0.9)),
    ];
    let white = mat(Color::srgb(0.94, 0.94, 0.92), 0.8);
    let grey = mat(Color::srgb(0.55, 0.58, 0.62), 0.8);
    let dark = mat(Color::srgb(0.08, 0.08, 0.09), 0.8);
    let beak = mat(Color::srgb(0.9, 0.6, 0.15), 0.5);
    let eye = mat(Color::srgb(0.02, 0.02, 0.02), 0.1);
    let mut wingmat = |c: Color| materials.add(StandardMaterial { base_color: c, double_sided: true, cull_mode: None, perceptual_roughness: 0.7, ..default() });
    let flutter = vec![wingmat(Color::srgb(0.95, 0.6, 0.1)), wingmat(Color::srgb(0.2, 0.45, 0.95)), wingmat(Color::srgb(0.95, 0.92, 0.75))];
    let gauze = materials.add(StandardMaterial {
        base_color: Color::srgba(0.8, 0.9, 1.0, 0.25),
        alpha_mode: AlphaMode::Blend,
        double_sided: true,
        cull_mode: None,
        perceptual_roughness: 0.1,
        ..default()
    });
    let dragon = materials.add(StandardMaterial { base_color: Color::srgb(0.1, 0.45, 0.55), metallic: 0.6, perceptual_roughness: 0.25, ..default() });

    // A crab's leg (right side: out along +x): up to the knee, down to the tip.
    let crab_leg = [-1.0f32, 1.0].map(|s| meshes.add(tube(&spline(&[v3(0.0, 0.0, 0.0), v3(s * 0.06, 0.035, 0.0), v3(s * 0.11, -0.065, 0.0)], 3), &profile(&[Vec2::splat(0.009), Vec2::splat(0.008), Vec2::splat(0.004)], 7), 5)));
    // A lizard a metre long: low and flat, head toward -z.
    let torso = spline(&[v3(0.0, 0.0, -0.26), v3(0.0, 0.01, -0.1), v3(0.0, 0.0, 0.1)], 4);
    let head = spline(&[v3(0.0, 0.0, 0.0), v3(0.0, 0.005, -0.06), v3(0.0, -0.005, -0.13)], 3);
    let mk_tail = |m: &mut Assets<Mesh>, r0: f32, r1: f32| {
        let p = spline(&[v3(0.0, 0.0, 0.0), v3(0.0, 0.0, 0.11), v3(0.0, 0.0, 0.22)], 3);
        let r = profile(&[Vec2::new(r0 * 1.15, r0), Vec2::new((r0 + r1) * 0.55, (r0 + r1) * 0.48), Vec2::new(r1 * 1.1, r1)], p.len());
        m.add(tube(&p, &r, 8))
    };
    let lizard = LizardMeshes {
        torso: meshes.add(tube(&torso, &profile(&[Vec2::new(0.035, 0.028), Vec2::new(0.058, 0.038), Vec2::new(0.05, 0.034), Vec2::new(0.036, 0.03)], torso.len()), 10)),
        head: meshes.add(tube(&head, &profile(&[Vec2::new(0.032, 0.026), Vec2::new(0.03, 0.022), Vec2::new(0.012, 0.01)], head.len()), 8)),
        tail: [mk_tail(&mut meshes, 0.032, 0.02), mk_tail(&mut meshes, 0.02, 0.011), mk_tail(&mut meshes, 0.011, 0.002)],
        upper: [-1.0f32, 1.0].map(|s| meshes.add(tube(&[v3(0.0, 0.0, 0.0), v3(s * 0.07, 0.012, 0.0)], &[Vec2::splat(0.016), Vec2::splat(0.012)], 6))),
        lower: [-1.0f32, 1.0].map(|s| meshes.add(tube(&[v3(0.0, 0.0, 0.0), v3(s * 0.012, -0.055, 0.0), v3(s * 0.03, -0.062, -0.02)], &[Vec2::splat(0.011), Vec2::splat(0.008), Vec2::splat(0.005)], 6))),
    };
    // A sea kite's wing, in two parts (the outer from the wrist).
    let gull_inner = [-1.0f32, 1.0].map(|s| meshes.add(tube(&[v3(0.0, 0.0, 0.0), v3(s * 0.3, 0.0, 0.02)], &[Vec2::new(0.09, 0.012), Vec2::new(0.08, 0.01)], 6)));
    let gull_outer = [-1.0f32, 1.0].map(|s| meshes.add(tube(&spline(&[v3(0.0, 0.0, 0.0), v3(s * 0.2, 0.0, 0.06), v3(s * 0.4, 0.0, 0.16)], 3), &profile(&[Vec2::new(0.08, 0.01), Vec2::new(0.05, 0.008), Vec2::new(0.01, 0.004)], 7), 6)));
    let a = WildAssets {
        ball: meshes.add(Sphere::new(1.0).mesh().ico(2).unwrap()),
        stick: meshes.add(Cylinder::new(1.0, 1.0)),
        cone: meshes.add(Cone { radius: 1.0, height: 1.0 }),
        crab_leg,
        lizard,
        flat: meshes.add(Cuboid::new(1.0, 1.0, 1.0)),
        gull_inner,
        gull_outer,
        fly_wing: meshes.add(Circle::new(1.0).mesh().resolution(10)),
        shells,
        scales,
        belly,
        plumage,
        white,
        grey,
        dark,
        beak,
        eye,
        flutter,
        gauze,
        dragon,
    };
    commands.insert_resource(a);
}

/// Ground that's had its small wildlife.
#[derive(Component)]
struct Stocked;

/// Any of the wildlife here (cleared with its stretch of ground).
#[derive(Component)]
struct Wild;

/// Which way is the water: (ground height, water height) here.
fn lie(deck: &Deck, p: Vec2) -> (f32, Option<f32>) {
    (deck.ground_y(p), deck.ground.as_ref().and_then(|g| g.sea_y(p)))
}

/// Stretches of the jungle moon's ground, as they're laid: what lives on
/// each depends on what's there (beach, grass, water). The same in every
/// game (from the stretch, not from where anyone is).
///
/// Only near you (or another player): stretches further off are cleared
/// again (there's no seeing anything so small that far).
#[allow(clippy::type_complexity)]
fn populate(
    mut commands: Commands,
    a: Option<Res<WildAssets>>,
    patches: Query<(Entity, &PatchCell, &Deck, &GlobalTransform), (With<SurfacePatch>, Without<Stocked>)>,
    stocked: Query<(Entity, &GlobalTransform), (With<SurfacePatch>, With<Stocked>)>,
    wild: Query<(Entity, &ChildOf), With<Wild>>,
    who: Query<&GlobalTransform, Or<(With<Player>, With<Mimic>)>>,
) {
    let Some(a) = a else { return };
    let folk = people(&who);
    let near = |at: Vec3, r: f32| folk.iter().any(|p| p.distance(at) < r);
    for (deck_e, gt) in &stocked {
        if !near(gt.translation(), 260.0) {
            commands.entity(deck_e).remove::<Stocked>();
            for (e, parent) in &wild {
                if parent.parent() == deck_e {
                    commands.entity(e).despawn();
                }
            }
        }
    }
    let patches = patches.iter().filter(|(.., gt)| near(gt.translation(), 130.0)).map(|(e, c, d, _)| (e, c, d));
    // (BTF_NOWILD: none, for comparing frame rates.)
    if std::env::var_os("BTF_NOWILD").is_some() {
        return;
    }
    for (deck_e, cell, deck) in patches {
        commands.entity(deck_e).insert(Stocked);
        if deck.ground.as_ref().is_none_or(|g| g.world != 0) {
            continue;
        }
        let k = cell.key;
        let seed = (k ^ (k >> 32)) as i32;
        let r = |j: i32| hash3(seed, j, 11, 307);
        // Sample the stretch: where's beach, where's dry land, where's water.
        let mut beach = Vec::new();
        let mut land = Vec::new();
        let mut shallows = Vec::new();
        let mut wet = 0;
        for j in 0..160 {
            let p = Vec2::new(r(1000 + j * 2) - 0.5, r(1001 + j * 2) - 0.5) * 150.0;
            let (g, sea) = lie(deck, p);
            match sea {
                Some(s) if g < s - 2.5 => wet += 1,
                Some(s) if g < s => shallows.push(p),
                Some(s) if g < s + 1.2 => beach.push(p),
                _ => land.push(p),
            }
        }
        if std::env::var_os("BTF_WILDLOG").is_some() {
            eprintln!("WILD stretch {k}: beach {} land {} shallows {} deep {}", beach.len(), land.len(), shallows.len(), wet);
        }
        let pick = |list: &Vec<Vec2>, j: i32| list[((r(j) * list.len() as f32) as usize).min(list.len() - 1)];
        // Crabs on the beach, in loose scatters.
        if !beach.is_empty() {
            for j in 0..(6 + (r(2) * 8.0) as i32) {
                let at = pick(&beach, 20 + j) + Vec2::new(r(40 + j) - 0.5, r(60 + j) - 0.5) * 4.0;
                spawn_crab(&mut commands, &a, deck_e, at, seed.wrapping_add(j * 7));
            }
        }
        // Lizards on dry ground.
        if !land.is_empty() {
            for j in 0..(3 + (r(3) * 4.0) as i32) {
                spawn_lizard(&mut commands, &a, deck_e, pick(&land, 80 + j), seed.wrapping_add(j * 13));
            }
        }
        // A flock or two of strandpipers, on the beach or in the grass.
        let ground: Vec<Vec2> = beach.iter().chain(land.iter()).copied().collect();
        if !ground.is_empty() {
            for j in 0..(1 + (r(4) * 2.0) as i32) {
                spawn_flock(&mut commands, &a, deck_e, pick(&ground, 100 + j), 5 + (r(110 + j) * 6.0) as i32, seed.wrapping_add(j * 31));
            }
        }
        // Sea kites, wherever there's sea or lake.
        if wet > 10 || !shallows.is_empty() {
            let over = if shallows.is_empty() { Vec2::ZERO } else { pick(&shallows, 120) };
            for j in 0..(2 + (r(5) * 3.0) as i32) {
                spawn_kite(&mut commands, &a, deck_e, over + Vec2::new(r(130 + j) - 0.5, r(140 + j) - 0.5) * 40.0, seed.wrapping_add(j * 17));
            }
        }
        // Insects: butterflies over the grass, dragonflies over the shallows.
        if !land.is_empty() {
            for j in 0..(4 + (r(6) * 6.0) as i32) {
                spawn_insect(&mut commands, &a, deck_e, pick(&land, 150 + j), false, seed.wrapping_add(j * 5));
            }
        }
        if !shallows.is_empty() {
            for j in 0..(2 + (r(7) * 4.0) as i32) {
                spawn_insect(&mut commands, &a, deck_e, pick(&shallows, 170 + j), true, seed.wrapping_add(j * 3));
            }
        }
    }
}

/// A part of a creature: mesh, material, placed (and scaled) on `parent`.
fn part(c: &mut Commands, parent: Entity, mesh: &Handle<Mesh>, mat: &Handle<StandardMaterial>, tf: Transform) -> Entity {
    c.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(mat.clone()), tf, NotShadowCaster, ChildOf(parent))).id()
}

/// A joint (no mesh) on `parent`.
fn joint(c: &mut Commands, parent: Entity, at: Vec3) -> Entity {
    c.spawn((Transform::from_translation(at), Visibility::default(), ChildOf(parent))).id()
}

// ---------------------------------------------------------------------------
// Shore crabs.

#[derive(Component)]
struct Crab {
    /// Which way it faces (it walks sideways: along its own x).
    heading: f32,
    /// Sideways speed (+: to its right).
    speed: f32,
    /// Time left in what it's doing.
    left: f32,
    claws: [Entity; 2],
    dead: f32,
}

fn spawn_crab(c: &mut Commands, a: &WildAssets, deck: Entity, at: Vec2, seed: i32) {
    let r = |j: i32| hash3(seed, j, 3, 911);
    let size = 0.5 + r(0) * 0.5;
    let shell = &a.shells[(r(1) * a.shells.len() as f32) as usize % a.shells.len()];
    let root = c
        .spawn((
            Name::new("Crab"),
            Beast,
            Wild,
            Grounded::default(),
            Gait::default(),
            Health::new(0.5),
            Bleeds,
            Scannable::new("SHORE CRAB", "Ten-limbed scavenger of the tideline. Feeds on whatever the sea leaves; goes for the water at the first shadow.", 0.15),
            Transform::from_xyz(at.x, 0.0, at.y).with_scale(Vec3::splat(size)),
            Visibility::default(),
            ChildOf(deck),
        ))
        .id();
    // The carapace: wide, flat, a little domed.
    part(c, root, &a.ball, shell, Transform::from_xyz(0.0, 0.075, 0.0).with_scale(Vec3::new(0.105, 0.04, 0.08)));
    part(c, root, &a.ball, &a.belly, Transform::from_xyz(0.0, 0.062, 0.0).with_scale(Vec3::new(0.09, 0.025, 0.07)));
    for s in [-1.0f32, 1.0] {
        // Eyes on stalks.
        part(c, root, &a.stick, shell, Transform::from_xyz(s * 0.025, 0.11, -0.06).with_scale(Vec3::new(0.005, 0.03, 0.005)));
        part(c, root, &a.ball, &a.eye, Transform::from_xyz(s * 0.025, 0.127, -0.06).with_scale(Vec3::splat(0.008)));
        // Four walking legs a side.
        for i in 0..4 {
            let z = -0.04 + i as f32 * 0.028;
            let j = joint(c, root, Vec3::new(s * 0.08, 0.068, z));
            let mut leg = Limb::leg(root, Vec3::Z, i as f32 * 1.6 + if s > 0.0 { 0.0 } else { 0.8 }, 0.35);
            leg.base = Quat::from_rotation_y(s * (i as f32 - 1.5) * 0.25);
            c.entity(j).insert(leg);
            part(c, j, &a.crab_leg[(s > 0.0) as usize], shell, Transform::default());
        }
    }
    // Claws, one bigger than the other.
    let mut claws = [Entity::PLACEHOLDER; 2];
    for (i, s) in [-1.0f32, 1.0].into_iter().enumerate() {
        let big = if (r(2) < 0.5) == (s > 0.0) { 1.5 } else { 1.0 };
        let arm = joint(c, root, Vec3::new(s * 0.06, 0.07, -0.07));
        part(c, arm, &a.stick, shell, Transform::from_xyz(s * 0.015, 0.0, -0.02).with_rotation(Quat::from_rotation_x(1.2) * Quat::from_rotation_z(s * 0.5)).with_scale(Vec3::new(0.008, 0.05, 0.008)));
        part(c, arm, &a.ball, shell, Transform::from_xyz(s * 0.03, -0.005, -0.05).with_scale(Vec3::new(0.018, 0.014, 0.032) * big));
        part(c, arm, &a.ball, &a.dark, Transform::from_xyz(s * 0.03, -0.008, -0.08 - 0.01 * big).with_scale(Vec3::new(0.008, 0.006, 0.014) * big));
        claws[i] = arm;
    }
    c.entity(root).insert(Crab { heading: r(3) * std::f32::consts::TAU, speed: 0.0, left: r(4) * 3.0, claws, dead: 0.0 });
    c.spawn((HitSphere { radius: 0.12 * size, owner: root }, Transform::from_xyz(0.0, 0.07, 0.0), Visibility::default(), ChildOf(root)));
}

/// Where anyone is that a creature might take fright at (world frame).
fn people(player: &Query<&GlobalTransform, Or<(With<Player>, With<Mimic>)>>) -> Vec<Vec3> {
    player.iter().map(|g| g.translation()).collect()
}

fn nearest(people: &[Vec3], me: Vec3) -> Option<(Vec3, f32)> {
    people.iter().map(|p| (*p, p.distance(me))).min_by(|a, b| a.1.total_cmp(&b.1))
}

/// A direction in a creature's deck frame from one in the world.
fn local_dir(deck: &GlobalTransform, d: Vec3) -> Vec2 {
    let l = deck.affine().inverse().transform_vector3(d);
    l.xz().normalize_or(Vec2::X)
}

/// A heading (yaw, facing -z) toward a deck-frame direction.
fn yaw_of(d: Vec2) -> f32 {
    (-d.x).atan2(-d.y)
}

fn turn(from: f32, to: f32, max: f32) -> f32 {
    let diff = (to - from + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
    from + diff.clamp(-max, max)
}

#[allow(clippy::type_complexity)]
fn crabs(
    time: Res<Time>,
    who: Query<&GlobalTransform, Or<(With<Player>, With<Mimic>)>>,
    decks: Query<(&Deck, &GlobalTransform)>,
    mut q: Query<(Entity, &mut Crab, &mut Gait, &mut Transform, &GlobalTransform, &Health, &ChildOf)>,
    mut parts: Query<&mut Transform, Without<Crab>>,
) {
    let dt = time.delta_secs().min(0.05);
    let t = time.elapsed_secs();
    let folk = people(&who);
    for (e, mut c, mut gait, mut tf, gt, hp, parent) in &mut q {
        gait.age += dt;
        if gait.age < 0.3 {
            continue;
        }
        let Ok((deck, dgt)) = decks.get(parent.parent()) else { continue };
        if !hp.alive() {
            // On its back, legs curled.
            c.dead = (c.dead + dt * 3.0).min(1.0);
            tf.rotation = Quat::from_rotation_y(c.heading) * Quat::from_rotation_z(c.dead * 3.0);
            tf.translation.y = c.dead * 0.1 * tf.scale.y;
            gait.amount = 0.0;
            continue;
        }
        let me = tf.translation.xz();
        let (ground, sea) = lie(deck, me);
        let under = sea.is_some_and(|s| ground < s - 0.15);
        c.left -= dt;
        let fright = nearest(&folk, gt.translation()).filter(|(_, d)| *d < 7.0);
        let h = |j: i32| hash3(e.to_bits() as i32, (t * 0.7) as i32, j, 17);
        let mut want_speed;
        if let Some((p, _)) = fright {
            // Away (and toward the water if it's near), sideways, fast.
            let mut away = local_dir(dgt, gt.translation() - p);
            if let Some(s) = sea {
                // (Downhill is seaward on a beach.)
                let down = Vec2::new(deck.ground_y(me + Vec2::X) - deck.ground_y(me - Vec2::X), deck.ground_y(me + Vec2::Y) - deck.ground_y(me - Vec2::Y));
                if ground < s + 1.5 && down.length() > 1e-3 {
                    away = (away - down.normalize() * 0.8).normalize_or(away);
                }
            }
            // Face across the way it's going (crabs run sideways).
            let side = yaw_of(away) + std::f32::consts::FRAC_PI_2;
            c.heading = turn(c.heading, side, 6.0 * dt);
            want_speed = 1.6;
            c.left = 0.5;
        } else if c.left <= 0.0 {
            c.left = 1.0 + h(0) * 3.5;
            want_speed = 0.0;
            if h(1) < 0.55 {
                c.heading += (h(2) - 0.5) * 1.2;
                c.speed = (if h(3) < 0.5 { -1.0 } else { 1.0 }) * (0.25 + h(4) * 0.35);
            } else {
                c.speed = 0.0;
            }
        } else {
            want_speed = c.speed;
        }
        if fright.is_none() {
            want_speed = c.speed;
        }
        // (Under water, slower, and it stays there till it's left alone.)
        if under {
            want_speed *= 0.6;
        }
        let sideways = Vec2::new(c.heading.cos(), -c.heading.sin());
        let step = if fright.is_some() { want_speed.abs() } else { want_speed };
        let next = me + sideways * step * dt;
        tf.translation = Vec3::new(next.x, 0.0, next.y);
        tf.rotation = Quat::from_rotation_y(c.heading);
        gait.amount = (step.abs() / 0.4).min(1.0);
        gait.phase += step.abs() * dt * 40.0 / tf.scale.x.max(0.3);
        // Feeding while still: claws to the mouth by turns.
        let feeding = step.abs() < 0.05;
        for (i, claw) in c.claws.iter().enumerate() {
            if let Ok(mut ct) = parts.get_mut(*claw) {
                let lift = if feeding { ((t * 2.3 + i as f32 * 1.6).sin() * 0.5 + 0.5).powi(3) } else if fright.is_some() { 0.8 } else { 0.0 };
                ct.rotation = Quat::from_rotation_x(lift * 0.7) * Quat::from_rotation_y((i as f32 * 2.0 - 1.0) * lift * 0.4);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Sand monitors.

#[derive(Component)]
struct Lizard {
    heading: f32,
    speed: f32,
    state: Mood,
    left: f32,
    head: Entity,
    dead: f32,
}

#[derive(PartialEq, Clone, Copy)]
enum Mood {
    Bask,
    Amble,
    Bolt,
    Freeze,
}

fn spawn_lizard(c: &mut Commands, a: &WildAssets, deck: Entity, at: Vec2, seed: i32) {
    let r = |j: i32| hash3(seed, j, 5, 613);
    let size = 0.45 + r(0) * 0.55;
    let skin = &a.scales[(r(1) * a.scales.len() as f32) as usize % a.scales.len()];
    let m = &a.lizard;
    let root = c
        .spawn((
            Name::new("Lizard"),
            Beast,
            Wild,
            Grounded::default(),
            Gait::default(),
            Health::new(1.0),
            Bleeds,
            Scannable::new("SAND MONITOR", "Basks in the open through the heat of the day. Cold-blooded and slow, until it isn't.", 0.5),
            Transform::from_xyz(at.x, 0.0, at.y).with_scale(Vec3::splat(size)),
            Visibility::default(),
            ChildOf(deck),
        ))
        .id();
    let y = 0.055;
    // The torso sways a little against the tail (a lizard's walk is a wave).
    let torso = joint(c, root, Vec3::new(0.0, y, 0.0));
    c.entity(torso).insert(Limb::leg(root, Vec3::Y, 0.0, 0.12));
    part(c, torso, &m.torso, skin, Transform::default());
    part(c, torso, &a.ball, &a.belly, Transform::from_xyz(0.0, -0.016, -0.08).with_scale(Vec3::new(0.045, 0.018, 0.14)));
    // Head and neck.
    let neck = joint(c, torso, Vec3::new(0.0, 0.005, -0.25));
    c.entity(neck).insert(Limb::leg(root, Vec3::Y, 1.2, 0.18));
    let head = joint(c, neck, Vec3::ZERO);
    part(c, head, &m.head, skin, Transform::default());
    for s in [-1.0f32, 1.0] {
        part(c, head, &a.ball, &a.eye, Transform::from_xyz(s * 0.022, 0.012, -0.045).with_scale(Vec3::splat(0.007)));
    }
    // The tail, in three swinging lengths.
    let mut at = joint(c, torso, Vec3::new(0.0, 0.0, 0.09));
    for (i, mesh) in m.tail.iter().enumerate() {
        c.entity(at).insert(Limb::leg(root, Vec3::Y, -0.9 * (i + 1) as f32, 0.22 + i as f32 * 0.08));
        part(c, at, mesh, skin, Transform::default());
        if i < 2 {
            at = joint(c, at, Vec3::new(0.0, 0.0, 0.22));
        }
    }
    // Four sprawled legs, the diagonals together.
    for (z, s, off) in [(-0.19f32, -1.0f32, 0.0f32), (-0.19, 1.0, 3.14), (0.05, -1.0, 3.14), (0.05, 1.0, 0.0)] {
        let hip = joint(c, torso, Vec3::new(s * 0.04, 0.0, z));
        c.entity(hip).insert(Limb::leg(root, Vec3::Y, off, 0.7));
        part(c, hip, &m.upper[(s > 0.0) as usize], skin, Transform::default());
        let knee = joint(c, hip, Vec3::new(s * 0.07, 0.012, 0.0));
        c.entity(knee).insert(Limb::leg(root, Vec3::Z, off + 1.57, 0.35 * s));
        part(c, knee, &m.lower[(s > 0.0) as usize], skin, Transform::default());
    }
    c.entity(root).insert(Lizard { heading: r(2) * std::f32::consts::TAU, speed: 0.0, state: Mood::Bask, left: r(3) * 8.0, head, dead: 0.0 });
    for z in [-0.12f32, 0.12] {
        c.spawn((HitSphere { radius: 0.12 * size, owner: root }, Transform::from_xyz(0.0, y, z), Visibility::default(), ChildOf(root)));
    }
}

#[allow(clippy::type_complexity)]
fn lizards(
    time: Res<Time>,
    who: Query<&GlobalTransform, Or<(With<Player>, With<Mimic>)>>,
    decks: Query<(&Deck, &GlobalTransform)>,
    mut q: Query<(Entity, &mut Lizard, &mut Gait, &mut Transform, &GlobalTransform, &Health, &ChildOf)>,
    mut parts: Query<&mut Transform, Without<Lizard>>,
) {
    let dt = time.delta_secs().min(0.05);
    let t = time.elapsed_secs();
    let folk = people(&who);
    for (e, mut l, mut gait, mut tf, gt, hp, parent) in &mut q {
        gait.age += dt;
        if gait.age < 0.3 {
            continue;
        }
        let Ok((deck, dgt)) = decks.get(parent.parent()) else { continue };
        if !hp.alive() {
            l.dead = (l.dead + dt * 2.5).min(1.0);
            tf.rotation = Quat::from_rotation_y(l.heading) * Quat::from_rotation_z(l.dead * 2.9);
            tf.translation.y = l.dead * 0.08 * tf.scale.y;
            gait.amount = 0.0;
            continue;
        }
        let me = tf.translation.xz();
        let h = |j: i32| hash3(e.to_bits() as i32, (t * 0.5) as i32, j, 29);
        l.left -= dt;
        let fright = nearest(&folk, gt.translation()).filter(|(_, d)| *d < 6.5 || (*d < 12.0 && hp.since_hit < 3.0));
        if let Some((p, _)) = fright {
            if l.state != Mood::Bolt {
                l.state = Mood::Bolt;
                l.left = 1.6 + h(0) * 1.2;
                let away = local_dir(dgt, gt.translation() - p);
                l.heading = yaw_of(away) + (h(1) - 0.5) * 0.8;
            }
        }
        if hp.since_hit < 0.2 && l.state != Mood::Bolt {
            l.state = Mood::Bolt;
            l.left = 2.0;
        }
        if l.left <= 0.0 {
            l.state = match l.state {
                Mood::Bolt => Mood::Freeze,
                Mood::Freeze | Mood::Amble => Mood::Bask,
                Mood::Bask => Mood::Amble,
            };
            l.left = match l.state {
                Mood::Freeze => 2.0 + h(2) * 3.0,
                Mood::Bask => 5.0 + h(3) * 12.0,
                _ => 2.5 + h(4) * 4.0,
            };
            if l.state == Mood::Amble {
                l.heading += (h(5) - 0.5) * 2.0;
            }
        }
        // (Never out into deep water: turn back up the beach.)
        let (ground, sea) = lie(deck, me + Vec2::new(-l.heading.sin(), -l.heading.cos()) * 0.6);
        if sea.is_some_and(|s| ground < s - 0.05) {
            l.heading += std::f32::consts::PI * 0.6;
        }
        let want = match l.state {
            Mood::Bolt => 3.2,
            Mood::Amble => 0.35,
            _ => 0.0,
        };
        l.speed += (want - l.speed).clamp(-6.0 * dt, 12.0 * dt);
        // Ambling, it wanders a little as it goes.
        if l.state == Mood::Amble {
            l.heading += (t * 0.9 + e.to_bits() as f32).sin() * 0.4 * dt;
        }
        let fwd = Vec2::new(-l.heading.sin(), -l.heading.cos());
        let next = me + fwd * l.speed * dt;
        let size = tf.scale.x.max(0.2);
        gait.amount = (l.speed / (0.25 * size)).min(1.0);
        gait.phase += l.speed * dt * 9.0 / size;
        // Basking: now and then a few push-ups, the head bobbing.
        let bob = if l.state == Mood::Bask { ((t * 0.37 + e.to_bits() as f32 * 0.1).sin() > 0.93) as i32 as f32 * (t * 9.0).sin().abs() * 0.02 } else { 0.0 };
        tf.translation = Vec3::new(next.x, bob * size, next.y);
        tf.rotation = Quat::from_rotation_y(l.heading);
        if let Ok(mut ht) = parts.get_mut(l.head) {
            // Looking about (still), or toward a threat.
            let look = if l.state == Mood::Bask || l.state == Mood::Freeze { ((t * 0.6 + e.to_bits() as f32).sin() * 0.5).clamp(-0.4, 0.4) } else { 0.0 };
            ht.rotation = Quat::from_rotation_y(look) * Quat::from_rotation_x(bob * 8.0);
        }
    }
}

// ---------------------------------------------------------------------------
// Strandpipers: flocks of little birds.

/// A flock: where it's feeding, and (in the air) where it's going.
#[derive(Component)]
struct Flock {
    home: Vec2,
    from: Vec2,
    to: Vec2,
    /// 0: on the ground; in the air, how far along (0..1).
    flight: Option<f32>,
    len: f32,
    high: f32,
    calm: f32,
    seed: i32,
    trips: i32,
}

#[derive(Component)]
struct Bird {
    flock: Entity,
    /// Its place in the flock (on the ground, and in the air).
    spot: Vec2,
    air: Vec3,
    heading: f32,
    hop: f32,
    peck: f32,
    head: Entity,
    lag: f32,
    dead: f32,
    fall: f32,
}

fn spawn_flock(c: &mut Commands, a: &WildAssets, deck: Entity, at: Vec2, count: i32, seed: i32) {
    let r = |j: i32| hash3(seed, j, 7, 421);
    let flock = c
        .spawn((
            Flock { home: at, from: at, to: at, flight: None, len: 1.0, high: 8.0, calm: 0.0, seed, trips: 0 },
            Wild,
            Transform::from_xyz(at.x, 0.0, at.y),
            Visibility::default(),
            ChildOf(deck),
        ))
        .id();
    let (back, belly) = &a.plumage[(r(0) * a.plumage.len() as f32) as usize % a.plumage.len()];
    for k in 0..count {
        let q = |j: i32| hash3(seed, k, j, 977);
        let spot = Vec2::new(q(0) - 0.5, q(1) - 0.5) * 5.0;
        let size = 0.9 + q(2) * 0.25;
        let root = c
            .spawn((
                Name::new("Bird"),
                Beast,
                Wild,
                Grounded::default(),
                Gait { fold: 1.0, ..default() },
                Health::new(0.3),
                Bleeds,
                Scannable::new("STRANDPIPER", "Small flocking bird of the shore and the grass. Feeds in company; the whole flock goes up at once at the least alarm.", 0.15),
                Transform::from_xyz(at.x + spot.x, 0.0, at.y + spot.y).with_scale(Vec3::splat(size)),
                Visibility::default(),
                ChildOf(deck),
            ))
            .id();
        // Body, belly, tail.
        part(c, root, &a.ball, back, Transform::from_xyz(0.0, 0.085, 0.0).with_rotation(Quat::from_rotation_x(0.15)).with_scale(Vec3::new(0.04, 0.038, 0.075)));
        part(c, root, &a.ball, belly, Transform::from_xyz(0.0, 0.077, -0.01).with_scale(Vec3::new(0.036, 0.032, 0.062)));
        part(c, root, &a.flat, back, Transform::from_xyz(0.0, 0.095, 0.09).with_rotation(Quat::from_rotation_x(0.25)).with_scale(Vec3::new(0.04, 0.006, 0.06)));
        // Head (turns and pecks), beak, eyes.
        let head = joint(c, root, Vec3::new(0.0, 0.115, -0.06));
        part(c, head, &a.ball, back, Transform::from_scale(Vec3::splat(0.026)));
        part(c, head, &a.cone, &a.dark, Transform::from_xyz(0.0, -0.004, -0.035).with_rotation(Quat::from_rotation_x(-1.5)).with_scale(Vec3::new(0.006, 0.03, 0.006)));
        for s in [-1.0f32, 1.0] {
            part(c, head, &a.ball, &a.eye, Transform::from_xyz(s * 0.018, 0.006, -0.012).with_scale(Vec3::splat(0.005)));
            // Legs.
            part(c, root, &a.stick, &a.dark, Transform::from_xyz(s * 0.012, 0.03, 0.0).with_scale(Vec3::new(0.003, 0.06, 0.003)));
            // Wings: out along x from the shoulder; folded, swept back along the body.
            let w = joint(c, root, Vec3::new(s * 0.03, 0.1, -0.02));
            c.entity(w).insert(Limb::wing(root, Quat::IDENTITY, Vec3::Z * s, 0.0, 0.9, -s * 1.45));
            part(c, w, &a.ball, back, Transform::from_xyz(s * 0.065, 0.0, 0.012).with_scale(Vec3::new(0.07, 0.006, 0.028)));
        }
        c.entity(root).insert(Bird {
            flock,
            spot,
            air: Vec3::new(q(3) - 0.5, q(4) - 0.5, q(5) - 0.5) * Vec3::new(4.0, 1.5, 4.0),
            heading: q(6) * std::f32::consts::TAU,
            hop: q(7) * 2.0,
            peck: 0.0,
            head,
            lag: q(8) * 0.5,
            dead: 0.0,
            fall: 0.0,
        });
        c.spawn((HitSphere { radius: 0.09 * size, owner: root }, Transform::from_xyz(0.0, 0.085, 0.0), Visibility::default(), ChildOf(root)));
    }
}

/// Flocks: feeding on the ground till something comes near (or one of them
/// is hit), then up together and away to land somewhere else.
#[allow(clippy::type_complexity)]
fn flocks(
    time: Res<Time>,
    mut sfx: ResMut<SfxQueue>,
    who: Query<&GlobalTransform, Or<(With<Player>, With<Mimic>)>>,
    decks: Query<(&Deck, &GlobalTransform)>,
    mut q: Query<(&mut Flock, &mut Transform, &GlobalTransform, &ChildOf)>,
    birds: Query<(&Bird, &Health)>,
) {
    let dt = time.delta_secs().min(0.05);
    let folk = people(&who);
    // (Hurt birds alarm their flock.)
    let mut alarmed: Vec<Entity> = Vec::new();
    for (b, hp) in &birds {
        if hp.since_hit < 0.3 {
            alarmed.push(b.flock);
        }
    }
    for (mut f, mut tf, gt, parent) in &mut q {
        let Ok((deck, dgt)) = decks.get(parent.parent()) else { continue };
        match f.flight {
            None => {
                f.calm += dt;
                // (BTF_WILDFEAR=<m>: testing, flocks take fright from further off.)
                let fear = std::env::var("BTF_WILDFEAR").ok().and_then(|v| v.parse().ok()).unwrap_or(9.0);
                let near = nearest(&folk, gt.translation()).filter(|(_, d)| *d < fear);
                let flush = near.is_some();
                if flush && f.calm > 1.0 {
                    // Away from the trouble (or anywhere), 35-80 m, onto dry land.
                    f.trips += 1;
                    let (fs, ft) = (f.seed, f.trips);
                    let h = |j: i32| hash3(fs, ft, j, 733);
                    let mut dir = match near {
                        Some((p, _)) => local_dir(dgt, gt.translation() - p),
                        None => Vec2::from_angle(h(0) * std::f32::consts::TAU),
                    };
                    dir = Vec2::from_angle((h(1) - 0.5) * 1.2).rotate(dir);
                    let mut to = f.home + dir * (35.0 + h(2) * 45.0);
                    for k in 0..8 {
                        let (g, sea) = lie(deck, to);
                        if sea.is_none_or(|s| g > s + 0.2) && to.length() < 75.0 {
                            break;
                        }
                        // (Over water, or off the stretch: try back toward where they were.)
                        to = f.home.lerp(to, 0.7) + Vec2::from_angle(k as f32 * 2.3) * 6.0;
                    }
                    f.from = f.home;
                    f.to = to;
                    f.len = f.from.distance(f.to) / 9.0 + 1.0;
                    f.high = 7.0 + h(3) * 8.0;
                    f.flight = Some(0.0);
                    sfx.play(Sfx::Chirp, gt.translation(), 0.7);
                    if std::env::var_os("BTF_WILDLOG").is_some() {
                        eprintln!("WILD flock up at {:.0?} -> {:.0?} ({:.0} m, {:.1} s)", f.from, f.to, f.from.distance(f.to), f.len);
                    }
                }
            }
            Some(s) => {
                let s = s + dt / f.len;
                if s >= 1.0 {
                    f.flight = None;
                    f.home = f.to;
                    f.calm = 0.0;
                } else {
                    f.flight = Some(s);
                }
            }
        }
        tf.translation = Vec3::new(f.home.x, 0.0, f.home.y);
    }
    // (Hurt birds: their flock goes up next frame, wherever it was going.)
    for a in alarmed {
        if let Ok((mut f, ..)) = q.get_mut(a) {
            if f.flight.is_none() {
                f.calm = 2.0;
                // Nudge: as if someone were right there.
                f.trips += 1;
                let (fs, ft) = (f.seed, f.trips);
                let h = |j: i32| hash3(fs, ft, j, 733);
                let to = f.home + Vec2::from_angle(h(0) * std::f32::consts::TAU) * (35.0 + h(2) * 40.0);
                f.from = f.home;
                f.to = to.clamp_length_max(75.0);
                f.len = f.from.distance(f.to) / 9.0 + 1.0;
                f.high = 7.0 + h(3) * 8.0;
                f.flight = Some(0.0);
            }
        }
    }
}

#[allow(clippy::type_complexity)]
fn birds(
    time: Res<Time>,
    flocks: Query<&Flock>,
    decks: Query<&Deck>,
    mut q: Query<(Entity, &mut Bird, &mut Gait, &mut Transform, &mut Grounded, &Health, &ChildOf)>,
    mut parts: Query<&mut Transform, Without<Bird>>,
) {
    let dt = time.delta_secs().min(0.05);
    let t = time.elapsed_secs();
    for (e, mut b, mut gait, mut tf, mut grounded, hp, parent) in &mut q {
        gait.age += dt;
        if gait.age < 0.3 {
            continue;
        }
        let Ok(deck) = decks.get(parent.parent()) else { continue };
        let me = tf.translation.xz();
        let ground = deck.ground_y(me);
        if !hp.alive() {
            // Down it comes, and lies on its side.
            grounded.floor_only = true;
            b.fall += dt * 9.8;
            tf.translation.y = (tf.translation.y - b.fall * dt).max(ground + 0.02);
            b.dead = (b.dead + dt * 2.0).min(1.0);
            tf.rotation = Quat::from_rotation_y(b.heading) * Quat::from_rotation_z(b.dead * 1.5);
            gait.flap_amt = 0.0;
            gait.fold = 0.5;
            continue;
        }
        let Ok(f) = flocks.get(b.flock) else { continue };
        match f.flight {
            Some(s) => {
                // In the air: along the flock's path, each in its own place
                // in the bunch (and a beat behind or ahead of the rest).
                let s = ((s * f.len - b.lag * 0.4) / f.len).clamp(0.0, 1.0);
                let ease = s * s * (3.0 - 2.0 * s);
                let base = f.from.lerp(f.to, ease);
                let spread = (std::f32::consts::PI * s).sin();
                let off = b.spot.lerp(Vec2::new(b.air.x, b.air.z), spread);
                let at = base + off;
                let g = deck.ground_y(at);
                let sea = deck.ground.as_ref().and_then(|gr| gr.sea_y(at)).unwrap_or(g);
                let y = g.max(sea) + spread * (f.high + b.air.y) + (t * 3.0 + b.lag * 9.0).sin() * 0.25 * spread;
                let was = tf.translation;
                grounded.floor_only = true;
                tf.translation = Vec3::new(at.x, y.max(g + 0.02), at.y);
                let v = tf.translation - was;
                if v.xz().length() > 1e-4 {
                    b.heading = turn(b.heading, yaw_of(v.xz()), 8.0 * dt);
                }
                let climb = (v.y / dt.max(1e-3)).clamp(-4.0, 4.0);
                tf.rotation = Quat::from_rotation_y(b.heading) * Quat::from_rotation_x((climb * 0.12).clamp(-0.5, 0.6));
                // Wings out; beating hard going up, then in bounds (a few
                // beats, a glide with them shut), gliding in to land.
                gait.fold = (gait.fold - dt * 8.0).max(0.0);
                let bound = ((t * 1.6 + b.lag * 5.0).sin() > -0.2) as i32 as f32;
                let hard = if s < 0.18 { 1.0 } else if s > 0.85 { 0.4 } else { bound };
                gait.flap_amt = hard;
                if hard < 0.5 && s > 0.18 && s < 0.85 {
                    gait.fold = (gait.fold + dt * 6.0).min(0.7);
                }
                gait.flap += dt * 75.0;
            }
            None => {
                // On the ground: settle back to its place, then hop about,
                // peck, look round.
                grounded.floor_only = false;
                gait.fold = (gait.fold + dt * 5.0).min(1.0);
                gait.flap_amt = (gait.flap_amt - dt * 4.0).max(0.0);
                gait.flap += dt * 75.0;
                let home = f.home + b.spot;
                let h = |j: i32| hash3(e.to_bits() as i32, (t * 1.3) as i32, j, 41);
                b.hop -= dt;
                let mut p = me;
                let mut y = 0.0;
                let rel_y = (tf.translation.y - ground).max(0.0);
                if rel_y > 0.05 && gait.fold < 0.99 {
                    // (Just landed: drop the last bit.)
                    y = (rel_y - dt * 3.0).max(0.0);
                }
                if b.hop <= 0.0 {
                    b.hop = 0.4 + h(0) * 1.6;
                    let wander = home + Vec2::new(h(1) - 0.5, h(2) - 0.5) * 2.0;
                    let d = (wander - me).clamp_length_max(0.35);
                    b.spot = (b.spot + d * 0.3).clamp_length_max(4.0);
                    if d.length() > 0.02 {
                        b.heading = yaw_of(d);
                    }
                    b.peck = if h(3) < 0.5 { 0.6 } else { 0.0 };
                }
                // A hop: the first part of its wait.
                let into = (b.hop * 6.0).min(1.0);
                let toward = (home - me).clamp_length_max(1.2 * dt);
                if (home - me).length() > 0.05 {
                    p += toward;
                    y = y.max((into * std::f32::consts::PI).sin() * 0.03);
                }
                tf.translation = Vec3::new(p.x, y, p.y);
                tf.rotation = Quat::from_rotation_y(b.heading);
                b.peck = (b.peck - dt).max(0.0);
                if let Ok(mut ht) = parts.get_mut(b.head) {
                    let peck = if b.peck > 0.0 { ((b.peck * 14.0).sin().abs()) * 0.9 } else { 0.0 };
                    ht.rotation = Quat::from_rotation_y((t * 1.1 + b.lag * 7.0).sin() * 0.6 * (peck < 0.1) as i32 as f32) * Quat::from_rotation_x(-peck);
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Sea kites.

#[derive(Component)]
struct Kite {
    center: Vec2,
    radius: f32,
    height: f32,
    angle: f32,
    rate: f32,
    flaps: f32,
    dead: f32,
    fall: f32,
    heading: f32,
}

fn spawn_kite(c: &mut Commands, a: &WildAssets, deck: Entity, center: Vec2, seed: i32) {
    let r = |j: i32| hash3(seed, j, 9, 503);
    let radius = 18.0 + r(0) * 35.0;
    let root = c
        .spawn((
            Name::new("Kite"),
            Beast,
            Wild,
            Grounded { floor_only: true },
            Gait::default(),
            Health::new(1.0),
            Bleeds,
            Scannable::new("SEA KITE", "Long-winged seabird. Rides the onshore wind for hours at a time, hardly a wingbeat between dawn and dusk.", 0.7),
            Transform::from_xyz(center.x + radius, 20.0, center.y),
            Visibility::default(),
            ChildOf(deck),
        ))
        .id();
    part(c, root, &a.ball, &a.white, Transform::from_scale(Vec3::new(0.065, 0.065, 0.22)));
    part(c, root, &a.ball, &a.white, Transform::from_xyz(0.0, 0.03, -0.2).with_scale(Vec3::splat(0.05)));
    part(c, root, &a.cone, &a.beak, Transform::from_xyz(0.0, 0.02, -0.27).with_rotation(Quat::from_rotation_x(-1.5)).with_scale(Vec3::new(0.012, 0.07, 0.012)));
    part(c, root, &a.flat, &a.white, Transform::from_xyz(0.0, 0.0, 0.25).with_scale(Vec3::new(0.12, 0.01, 0.12)));
    for s in [-1.0f32, 1.0] {
        part(c, root, &a.ball, &a.eye, Transform::from_xyz(s * 0.032, 0.045, -0.22).with_scale(Vec3::splat(0.008)));
        // Shoulder (a little up), wrist (a little down): the gull's crook.
        let sh = joint(c, root, Vec3::new(s * 0.05, 0.02, -0.04));
        c.entity(sh).insert(Limb::wing(root, Quat::from_rotation_z(s * 0.14), Vec3::Z * s, 0.0, 0.45, 0.0));
        part(c, sh, &a.gull_inner[(s > 0.0) as usize], &a.grey, Transform::default());
        let wr = joint(c, sh, Vec3::new(s * 0.3, 0.0, 0.02));
        c.entity(wr).insert(Limb::wing(root, Quat::from_rotation_z(-s * 0.2), Vec3::Z * s, -0.7, 0.35, 0.0));
        part(c, wr, &a.gull_outer[(s > 0.0) as usize], &a.grey, Transform::default());
        part(c, wr, &a.ball, &a.dark, Transform::from_xyz(s * 0.36, 0.0, 0.14).with_scale(Vec3::new(0.07, 0.009, 0.035)));
    }
    c.entity(root).insert(Kite {
        center,
        radius,
        height: 12.0 + r(1) * 20.0,
        angle: r(2) * std::f32::consts::TAU,
        rate: (6.0 + r(3) * 3.0) / radius * if r(4) < 0.5 { 1.0 } else { -1.0 },
        flaps: 0.0,
        dead: 0.0,
        fall: 0.0,
        heading: 0.0,
    });
    c.spawn((HitSphere { radius: 0.35, owner: root }, Transform::default(), Visibility::default(), ChildOf(root)));
}

fn kites(time: Res<Time>, mut sfx: ResMut<SfxQueue>, decks: Query<&Deck>, mut q: Query<(Entity, &mut Kite, &mut Gait, &mut Transform, &GlobalTransform, &Health, &ChildOf)>) {
    let dt = time.delta_secs().min(0.05);
    let t = time.elapsed_secs();
    for (e, mut k, mut gait, mut tf, gt, hp, parent) in &mut q {
        gait.age += dt;
        if gait.age < 0.3 {
            continue;
        }
        let Ok(deck) = decks.get(parent.parent()) else { continue };
        if !hp.alive() {
            let ground = deck.ground_y(tf.translation.xz());
            let sea = deck.ground.as_ref().and_then(|g| g.sea_y(tf.translation.xz())).unwrap_or(ground);
            k.fall += dt * 9.8;
            tf.translation.y = (tf.translation.y - k.fall * dt).max(ground.max(sea - 0.05) + 0.05);
            k.dead = (k.dead + dt).min(1.0);
            tf.rotation = Quat::from_rotation_y(k.heading) * Quat::from_rotation_z(k.dead * 2.5);
            gait.flap_amt = 0.0;
            continue;
        }
        // Round and round, the circle drifting, rising and sinking a little.
        k.angle += k.rate * dt;
        k.center += Vec2::new((t * 0.05 + e.to_bits() as f32).sin(), (t * 0.04).cos()) * 0.4 * dt;
        let r = k.radius * (1.0 + (t * 0.1 + k.angle).sin() * 0.15);
        let at = k.center + Vec2::from_angle(k.angle) * r;
        let ground = deck.ground_y(at);
        let sea = deck.ground.as_ref().and_then(|g| g.sea_y(at)).unwrap_or(ground);
        let y = ground.max(sea) + k.height + (t * 0.3 + k.angle).sin() * 3.0;
        let was = tf.translation;
        tf.translation = Vec3::new(at.x, y, at.y);
        let v = tf.translation - was;
        if v.xz().length() > 1e-4 {
            k.heading = yaw_of(v.xz());
        }
        // Banked into the turn.
        let bank = -k.rate.signum() * 0.35;
        tf.rotation = Quat::from_rotation_y(k.heading) * Quat::from_rotation_z(bank) * Quat::from_rotation_x((v.y / dt.max(1e-3) * 0.08).clamp(-0.3, 0.3));
        // A few slow beats now and then; the rest is gliding.
        k.flaps -= dt;
        let h = hash3(e.to_bits() as i32, (t / 6.0) as i32, 0, 77);
        if k.flaps < -4.0 - h * 8.0 {
            k.flaps = 1.6;
            if h < 0.3 {
                sfx.play(Sfx::Gull, gt.translation(), 0.6);
            }
        }
        gait.flap_amt = if k.flaps > 0.0 { 1.0 } else { (gait.flap_amt - dt * 2.0).max(0.0) };
        gait.flap += dt * 13.0 * gait.flap_amt.max(0.2);
    }
}

// ---------------------------------------------------------------------------
// Insects (scenery: each game its own).

#[derive(Component)]
struct Insect {
    home: Vec2,
    dragon: bool,
    seed: f32,
    wings: [Entity; 2],
    dart: Vec2,
    left: f32,
}

fn spawn_insect(c: &mut Commands, a: &WildAssets, deck: Entity, at: Vec2, dragon: bool, seed: i32) {
    let r = |j: i32| hash3(seed, j, 13, 211);
    let root = c.spawn((Wild, Grounded { floor_only: true }, Transform::from_xyz(at.x, 1.0, at.y), Visibility::default(), ChildOf(deck))).id();
    let mut wings = [Entity::PLACEHOLDER; 2];
    if dragon {
        part(c, root, &a.stick, &a.dragon, Transform::from_rotation(Quat::from_rotation_x(1.5708)).with_scale(Vec3::new(0.005, 0.08, 0.005)).with_translation(Vec3::new(0.0, 0.0, 0.02)));
        part(c, root, &a.ball, &a.dragon, Transform::from_xyz(0.0, 0.0, -0.025).with_scale(Vec3::splat(0.008)));
        for (i, s) in [-1.0f32, 1.0].into_iter().enumerate() {
            let w = joint(c, root, Vec3::new(0.0, 0.004, -0.012));
            for z in [0.0f32, 0.014] {
                part(c, w, &a.fly_wing, &a.gauze, Transform::from_xyz(s * 0.035, 0.0, z).with_rotation(Quat::from_rotation_x(-1.5708)).with_scale(Vec3::new(0.035, 0.007, 1.0)));
            }
            wings[i] = w;
        }
    } else {
        let m = &a.flutter[(r(0) * a.flutter.len() as f32) as usize % a.flutter.len()];
        part(c, root, &a.ball, &a.dark, Transform::from_scale(Vec3::new(0.003, 0.003, 0.014)));
        for (i, s) in [-1.0f32, 1.0].into_iter().enumerate() {
            let w = joint(c, root, Vec3::ZERO);
            part(c, w, &a.fly_wing, m, Transform::from_xyz(s * 0.02, 0.0, -0.004).with_rotation(Quat::from_rotation_x(-1.5708)).with_scale(Vec3::new(0.02, 0.016, 1.0)));
            part(c, w, &a.fly_wing, m, Transform::from_xyz(s * 0.015, 0.0, 0.012).with_rotation(Quat::from_rotation_x(-1.5708)).with_scale(Vec3::new(0.013, 0.011, 1.0)));
            wings[i] = w;
        }
    }
    c.entity(root).insert(Insect { home: at, dragon, seed: r(1) * 100.0, wings, dart: at, left: 0.0 });
}

fn insects(time: Res<Time>, decks: Query<&Deck>, mut q: Query<(&mut Insect, &mut Transform, &ChildOf)>, mut wings: Query<&mut Transform, Without<Insect>>) {
    let dt = time.delta_secs().min(0.05);
    let t = time.elapsed_secs();
    for (mut i, mut tf, parent) in &mut q {
        let Ok(deck) = decks.get(parent.parent()) else { continue };
        let s = i.seed;
        let me = tf.translation.xz();
        let ground = deck.ground_y(me);
        let sea = deck.ground.as_ref().and_then(|g| g.sea_y(me)).unwrap_or(ground);
        let (p, y, beat) = if i.dragon {
            // Hover, dart, hover, low over the water.
            i.left -= dt;
            if i.left <= 0.0 {
                i.left = 0.6 + hash3(s as i32, (t * 2.0) as i32, 0, 5) * 2.0;
                let h = |j: i32| hash3(s as i32, (t * 2.0) as i32, j, 9);
                i.dart = i.home + Vec2::new(h(1) - 0.5, h(2) - 0.5) * 10.0;
            }
            let p = me + (i.dart - me).clamp_length_max(6.0 * dt);
            (p, ground.max(sea) + 0.6 + (t * 0.7 + s).sin() * 0.25, t * 140.0)
        } else {
            // Flutter about, bobbing, loosely round home.
            let wob = Vec2::new((t * 0.53 + s).sin() + (t * 1.7 + s * 2.0).sin() * 0.4, (t * 0.47 + s * 1.3).cos() + (t * 1.9 + s).cos() * 0.4) * 2.5;
            let goal = i.home + wob;
            let p = me + (goal - me).clamp_length_max(1.5 * dt);
            (p, ground.max(sea) + 0.7 + (t * 2.2 + s).sin().abs() * 0.5 + (t * 0.3 + s).sin() * 0.3, t * 22.0 + s)
        };
        let d = p - me;
        tf.translation = Vec3::new(p.x, y, p.y);
        if d.length() > 1e-4 {
            tf.rotation = Quat::from_rotation_y(yaw_of(d));
        }
        for (k, w) in i.wings.iter().enumerate() {
            if let Ok(mut wt) = wings.get_mut(*w) {
                let side = if k == 0 { -1.0 } else { 1.0 };
                let a = if i.dragon { beat.sin() * 0.35 } else { (beat.sin() * 0.5 + 0.5) * 1.3 - 0.2 };
                wt.rotation = Quat::from_rotation_z(side * a);
            }
        }
    }
}

// ---------------------------------------------------------------------------

fn limbs(gaits: Query<&Gait>, mut q: Query<(&Limb, &mut Transform)>) {
    for (l, mut tf) in &mut q {
        let Ok(g) = gaits.get(l.owner) else { continue };
        let swing = if l.wing { (g.flap + l.offset).sin() * l.swing * g.flap_amt * (1.0 - g.fold) } else { (g.phase + l.offset).sin() * l.swing * g.amount };
        tf.rotation = l.base * Quat::from_rotation_y(l.fold * g.fold) * Quat::from_axis_angle(l.axis.normalize(), swing);
    }
}
