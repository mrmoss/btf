//! The colony lander *Meridian*: a stocky, utilitarian hauler that came
//! down hard at the jungle site. Board her through the starboard lock, take
//! what the colonists left in the armoury, and fly her out if you like.
//! Around her lie the remains of those who didn't make it back inside.

use bevy::{light::NotShadowCaster, prelude::*};

use crate::{
    combat::{Health, HitSphere},
    gear::Scannable,
    loot::{spawn_loot, LootKind},
    meshes::{profile, spline, tube},
    moon::{MoonDeck, SHIP_AT},
    physics::HullRadius,
    ship::{airlock, door, window, Airlock, Blinker, Builder, Deck, HullClass, Mats, Ship, Style, Thrusters, Vessel},
    textures::hash3,
    trex::DinoBait,
};

pub struct ColonyPlugin;

impl Plugin for ColonyPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_colony.after(crate::moon::spawn_moon));
    }
}

#[derive(Component)]
pub struct ColonyShip;

/// Heavy, sluggish, but with big lift jets for planetary work.
const LANDER: Thrusters = Thrusters {
    main: 10.0,
    retro: 5.0,
    lateral: 4.0,
    vertical: 9.0,
    max_rate: Vec3::new(0.35, 0.3, 0.5),
    ang_accel: 0.6,
};

pub(crate) fn spawn_colony(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mats: Res<Mats>,
    deck: Single<Entity, With<MoonDeck>>,
) {
    let m = mats.clone();
    let deck_e = *deck;
    let ship = commands
        .spawn((
            Name::new("Meridian"),
            ColonyShip,
            Vessel { name: "COLONY LANDER MERIDIAN", chase: Vec3::new(0.0, 12.0, 52.0), bounds: (Vec3::new(-8.0, -2.0, -19.0), Vec3::new(8.0, 7.0, 18.0)) },
            Ship { docked: true, ..Ship::at_rest() },
            LANDER,
            HullClass::Freighter,
            Airlock { center: Vec3::new(3.0, 0.0, -2.0), outward: Vec3::X },
            HullRadius(14.0),
            DinoBait { reach: 11.0 },
            Health::new(1500.0),
            Transform::from_translation(SHIP_AT).with_rotation(Quat::from_rotation_y(0.5)),
            Visibility::default(),
            ChildOf(deck_e),
            Scannable::new(
                "COLONY LANDER MERIDIAN",
                "Forty berths. Hull breached in two places, drive intact. The lock is open. Nobody is answering hails.",
                12.0,
            ),
        ))
        .id();
    // Bite targets for the predators.
    for z in [-12.0f32, -2.0, 8.0] {
        commands.spawn((HitSphere { radius: 6.0, owner: ship }, Transform::from_xyz(0.0, 2.5, z), Visibility::default(), ChildOf(ship)));
    }

    let livery = materials.add(StandardMaterial { base_color: Color::srgb(0.85, 0.42, 0.1), perceptual_roughness: 0.55, ..default() });
    let gouge = materials.add(StandardMaterial { base_color: Color::srgb(0.05, 0.04, 0.03), perceptual_roughness: 0.9, ..default() });
    let emergency = materials.add(StandardMaterial { base_color: Color::BLACK, emissive: LinearRgba::rgb(6.0, 0.3, 0.2), ..default() });

    let mut b = Builder { c: &mut commands, meshes: &mut meshes, parent: ship, deck: Deck::default(), height: 2.8, style: Style::from(&m) };

    // --- Interior --------------------------------------------------------------
    // Flight deck x[-2.5, 2.5] z[-16, -11].
    b.room(-2.5, 2.5, -16.0, -11.0, &m);
    b.wall_x(-16.0, -2.5, 2.5, &[window(-2.0, 2.0, 0.9, 2.3)], &m);
    b.wall_z(-2.5, -16.0, -11.0, &[window(-15.4, -13.0, 1.0, 2.1)], &m);
    b.wall_z(2.5, -16.0, -11.0, &[window(-15.4, -13.0, 1.0, 2.1)], &m);
    b.wall_x(-11.0, -2.5, 2.5, &[door(-0.6, 0.6)], &m);
    b.solid(Vec3::new(-2.0, 0.0, -15.9), Vec3::new(2.0, 0.8, -15.1), &m.wall_dark, 1.5);
    let tilt = Quat::from_rotation_x(0.6);
    b.mesh(Cuboid::new(4.0, 0.06, 0.6), &m.trim, Transform::from_xyz(0.0, 0.9, -15.2).with_rotation(tilt));
    let face = tilt * Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2);
    for (x, mat) in [(-1.2, &m.amber_screen), (0.0, &m.green_screen), (1.2, &m.amber_screen)] {
        b.screen(Vec3::new(x, 0.93, -15.2) + tilt * Vec3::Y * 0.035, Vec2::new(0.9, 0.42), mat, face);
    }
    let seat = Vec3::new(0.0, 0.0, -13.6);
    b.deck.chairs.push(seat);
    b.deck.circles.push((seat.xz(), 0.42));
    b.mesh(Cylinder::new(0.12, 0.45), &m.trim, Transform::from_translation(seat + Vec3::Y * 0.225));
    b.mesh(Cuboid::new(0.62, 0.14, 0.6), &m.fabric, Transform::from_translation(seat + Vec3::Y * 0.52));
    b.mesh(Cuboid::new(0.62, 1.0, 0.14), &m.fabric, Transform::from_translation(seat + Vec3::new(0.0, 1.0, 0.3)));
    b.point_light(Vec3::new(0.0, 2.4, -13.5), Color::srgb(1.0, 0.3, 0.2), 40_000.0, 12.0, false);
    let e = b.mesh(Sphere::new(0.08).mesh().ico(3).unwrap(), &emergency, Transform::from_xyz(0.0, 2.6, -11.3));
    b.c.entity(e).insert((NotShadowCaster, Blinker { period: 1.2, phase: 0.0, duty: 0.5 }));

    // Main cabin x[-3, 3] z[-11, 4], lock on the starboard side.
    b.room(-3.0, 3.0, -11.0, 4.0, &m);
    b.wall_z(-3.0, -11.0, 4.0, &[window(-8.0, -6.0, 1.1, 1.9)], &m);
    b.wall_z(3.0, -11.0, 4.0, &[airlock(-2.6, -1.4, 1.0), window(-8.0, -6.0, 1.1, 1.9)], &m);
    b.wall_x(4.0, -3.0, 3.0, &[door(-0.6, 0.6)], &m);
    // Flickering, failing light.
    let e = b.point_light(Vec3::new(0.0, 2.5, -4.0), Color::srgb(1.0, 0.75, 0.5), 60_000.0, 14.0, false);
    b.c.entity(e).insert(Blinker { period: 0.37, phase: 0.1, duty: 0.8 });
    b.light_strip(0.0, -9.0, 2.0, &m);
    // Bunks along the port wall, a table, lockers.
    for k in 0..3 {
        let z = -10.6 + k as f32 * 2.3;
        for y in [0.45, 1.55] {
            b.boxed(Vec3::new(-2.95, y - 0.08, z), Vec3::new(-2.05, y, z + 2.0), &m.trim, 1.0);
            b.boxed(Vec3::new(-2.9, y, z + 0.05), Vec3::new(-2.1, y + 0.14, z + 1.95), &m.fabric, 1.0);
        }
    }
    b.collide(Vec3::new(-3.0, 0.0, -10.6), Vec3::new(-2.0, 2.0, -3.7));
    b.solid(Vec3::new(-0.8, 0.72, 0.0), Vec3::new(0.8, 0.78, 2.6), &m.wall_dark, 1.0);
    // An overturned crate and scattered personal effects: they left in a hurry.
    b.mesh(Cuboid::new(0.9, 0.6, 0.6), &m.crates[0], Transform::from_xyz(1.6, 0.3, -6.0).with_rotation(Quat::from_rotation_z(1.2)));
    b.collide(Vec3::new(1.2, 0.0, -6.4), Vec3::new(2.1, 0.9, -5.6));

    // Armoury / cargo x[-3, 3] z[4, 10].
    b.room(-3.0, 3.0, 4.0, 10.0, &m);
    b.wall_z(-3.0, 4.0, 10.0, &[], &m);
    b.wall_z(3.0, 4.0, 10.0, &[], &m);
    b.wall_x(10.0, -3.0, 3.0, &[door(-0.6, 0.6)], &m);
    b.point_light(Vec3::new(0.0, 2.4, 7.0), Color::srgb(0.9, 0.85, 0.8), 45_000.0, 12.0, false);
    // Weapon rack on the starboard wall.
    b.solid(Vec3::new(2.4, 0.0, 5.0), Vec3::new(2.95, 2.2, 8.5), &m.wall_dark, 1.0);
    b.boxed(Vec3::new(2.3, 1.0, 5.1), Vec3::new(2.4, 1.05, 8.4), &m.hazard, 1.0);
    for k in 0..3 {
        b.crates(Vec3::new(-2.9, 0.0, 4.4 + k as f32 * 1.6), Vec3::new(-1.9, 0.9, 5.6 + k as f32 * 1.6), &m, true);
    }

    // Engine bay x[-3, 3] z[10, 14].
    b.room(-3.0, 3.0, 10.0, 14.0, &m);
    b.wall_z(-3.0, 10.0, 14.0, &[], &m);
    b.wall_z(3.0, 10.0, 14.0, &[], &m);
    b.wall_x(14.0, -3.0, 3.0, &[], &m);
    b.deck.circles.push((Vec2::new(0.0, 12.2), 0.9));
    b.mesh(Cylinder::new(0.6, 2.8), &m.wall_dark, Transform::from_xyz(0.0, 1.4, 12.2));
    b.point_light(Vec3::new(0.0, 2.3, 12.0), Color::srgb(1.0, 0.25, 0.15), 30_000.0, 10.0, false);

    // --- Exterior: a squat, armoured hauler -----------------------------------------
    let hull = m.hull.clone();
    let dark = m.hull_dark.clone();
    b.shell(Vec3::new(-3.3, -0.8, -16.4), Vec3::new(3.3, 3.2, -10.9), &hull);
    b.shell(Vec3::new(-3.8, -0.9, -11.0), Vec3::new(3.8, 3.6, 14.4), &hull);
    // Sloped cockpit brow, dorsal spine, cargo pods, radiators.
    b.mesh(Cuboid::new(6.0, 0.4, 2.2), &dark, Transform::from_xyz(0.0, 2.9, -16.6).with_rotation(Quat::from_rotation_x(-0.5)));
    b.mesh(Cuboid::new(1.6, 0.6, 22.0), &dark, Transform::from_xyz(0.0, 3.9, 1.0));
    for s in [-1.0f32, 1.0] {
        b.mesh(Cuboid::new(1.4, 2.4, 9.0), &hull, Transform::from_xyz(s * 4.6, 1.0, 6.0));
        b.mesh(Cuboid::new(1.5, 0.35, 9.1), &livery, Transform::from_xyz(s * 4.6, 2.0, 6.0));
        b.mesh(Cuboid::new(0.1, 3.0, 5.0), &dark, Transform::from_xyz(s * 2.0, 5.3, 4.0).with_rotation(Quat::from_rotation_z(s * 0.25)));
        // Livery stripe down the flanks.
        b.mesh(Cuboid::new(0.05, 0.5, 24.0), &livery, Transform::from_xyz(s * 3.83, 2.4, 1.6));
        // Landing legs and pads; the starboard aft one buckled.
        for z in [-12.0f32, 10.0] {
            let bent = s > 0.0 && z > 0.0;
            let lean = if bent { 0.9 } else { 0.35 };
            b.mesh(Cylinder::new(0.22, 3.4), &m.trim, Transform::from_xyz(s * 4.4, -0.2, z).with_rotation(Quat::from_rotation_z(s * lean)));
            b.mesh(Cylinder::new(0.8, 0.2), &dark, Transform::from_xyz(s * (5.2 + if bent { 0.8 } else { 0.0 }), -0.9, z));
        }
        // Lift jets under the hull.
        b.mesh(Cylinder::new(0.7, 0.4), &m.trim, Transform::from_xyz(s * 2.2, -1.0, -6.0));
    }
    // Main drive bells.
    for (x, y) in [(-1.8, 1.0), (1.8, 1.0), (0.0, 2.6)] {
        b.mesh(ConicalFrustum { radius_top: 0.6, radius_bottom: 1.1, height: 1.8 }, &m.trim, Transform::from_xyz(x, y, 15.3).with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)));
    }
    // Claw gouges torn through the paint.
    for k in 0..5 {
        let y = 0.6 + k as f32 * 0.35;
        b.mesh(Cuboid::new(0.06, 0.12, 2.6), &gouge, Transform::from_xyz(3.84, y, -7.0 + k as f32 * 0.25).with_rotation(Quat::from_rotation_x(0.5)));
    }
    let e = b.mesh(Sphere::new(0.18).mesh().ico(3).unwrap(), &m.red_light, Transform::from_xyz(0.0, 4.3, 12.0));
    b.c.entity(e).insert((NotShadowCaster, Blinker { period: 2.2, phase: 0.0, duty: 0.15 }));

    let deck = std::mem::take(&mut b.deck);
    commands.entity(ship).insert((deck, crate::physics::Collider { shape: crate::physics::Shape::Sphere(11.0), owner: ship }));

    // --- Loot ----------------------------------------------------------------------
    spawn_loot(&mut commands, &mut meshes, &mut materials, ship, Vec3::new(2.15, 1.3, 6.8), std::f32::consts::FRAC_PI_2, LootKind::Carbine);
    spawn_loot(&mut commands, &mut meshes, &mut materials, ship, Vec3::new(-2.4, 0.9, 5.0), 0.3, LootKind::Medkit);
    spawn_loot(&mut commands, &mut meshes, &mut materials, ship, Vec3::new(-2.4, 0.9, 6.6), -0.2, LootKind::Medkit);
    spawn_loot(&mut commands, &mut meshes, &mut materials, ship, Vec3::new(0.3, 0.78, 1.2), 1.0, LootKind::Medkit);

    // --- The ones who didn't make it -------------------------------------------------
    let bone = materials.add(StandardMaterial { base_color: Color::srgb(0.82, 0.78, 0.68), perceptual_roughness: 0.55, ..default() });
    let suit = materials.add(StandardMaterial { base_color: Color::srgb(0.22, 0.26, 0.26), perceptual_roughness: 0.8, ..default() });
    let helmet = materials.add(StandardMaterial { base_color: Color::srgb(0.85, 0.42, 0.1), perceptual_roughness: 0.4, ..default() });
    let stain = materials.add(StandardMaterial { base_color: Color::srgba(0.22, 0.02, 0.01, 0.85), alpha_mode: AlphaMode::Blend, perceptual_roughness: 0.3, ..default() });
    let disc = meshes.add(Circle::new(1.0));
    for (i, (x, z, yaw, whole)) in [
        (24.0, -10.0, 0.4, true),
        (30.0, -22.0, 2.0, false),
        (18.0, 2.0, -1.2, false),
        (36.0, -40.0, 0.9, true),
        (8.0, -60.0, 2.6, false),
        (62.0, -8.0, -2.2, false),
    ]
    .into_iter()
    .enumerate()
    {
        let at = Vec3::new(x, 0.0, z);
        skeleton(&mut commands, &mut meshes, deck_e, at, yaw, whole, i as i32, &bone, &suit);
        commands.spawn((
            Mesh3d(disc.clone()),
            MeshMaterial3d(stain.clone()),
            Transform::from_translation(at + Vec3::Y * 0.02).with_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)).with_scale(Vec3::new(1.6, 1.0 + i as f32 * 0.2, 1.0)),
            NotShadowCaster,
            ChildOf(deck_e),
        ));
        if i % 2 == 0 {
            // A cracked helmet a little way off.
            commands.spawn((
                Mesh3d(meshes.add(Sphere::new(0.17).mesh().uv(16, 10))),
                MeshMaterial3d(helmet.clone()),
                Transform::from_translation(at + Vec3::new(1.4, 0.15, 0.8)).with_rotation(Quat::from_rotation_z(1.9)),
                ChildOf(deck_e),
            ));
        }
        commands.spawn((
            Transform::from_translation(at + Vec3::Y * 0.3),
            Visibility::default(),
            ChildOf(deck_e),
            Scannable::new(
                "REMAINS",
                if whole { "Colonist. Tooth marks on the femur match the local predators. Suit tag reads MERIDIAN." } else { "Partial remains. The rest was carried off." },
                1.2,
            ),
        ));
    }
}

/// Human bones lying where they fell: skull, spine, ribs, pelvis, limbs,
/// scraps of coverall. `whole` = false leaves limbs missing.
#[allow(clippy::too_many_arguments)]
fn skeleton(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    parent: Entity,
    at: Vec3,
    yaw: f32,
    whole: bool,
    seed: i32,
    bone: &Handle<StandardMaterial>,
    cloth: &Handle<StandardMaterial>,
) {
    let root = commands.spawn((Transform::from_translation(at).with_rotation(Quat::from_rotation_y(yaw)), Visibility::default(), ChildOf(parent))).id();
    let h = |k: i32| hash3(seed, k, 0, 23) - 0.5;
    let mut put = |commands: &mut Commands, mesh: Mesh, mat: &Handle<StandardMaterial>, t: Transform| {
        commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(mat.clone()), t, NotShadowCaster, ChildOf(root)));
    };
    let limb = |a: Vec3, b: Vec3, r: f32| {
        let p = spline(&[a, a.lerp(b, 0.5) + Vec3::Y * 0.02, b], 3);
        tube(&p, &profile(&[Vec2::splat(r * 1.4), Vec2::splat(r), Vec2::splat(r * 1.4)], p.len()), 8)
    };
    // Lying on its back along -Z (head toward -Z), y just above ground.
    let y = 0.06;
    // Skull with dark sockets and a dropped jaw.
    put(commands, Sphere::new(0.1).mesh().uv(14, 10), bone, Transform::from_xyz(h(1) * 0.1, y + 0.06, -0.85).with_scale(Vec3::new(0.85, 0.9, 1.05)));
    for s in [-1.0f32, 1.0] {
        put(commands, Sphere::new(0.025).into(), cloth, Transform::from_xyz(s * 0.035, y + 0.1, -0.93));
    }
    put(commands, Cuboid::new(0.08, 0.03, 0.08).into(), bone, Transform::from_xyz(0.0, y + 0.01, -0.95).with_rotation(Quat::from_rotation_x(0.4)));
    // Spine.
    for k in 0..12 {
        put(commands, Sphere::new(0.025).into(), bone, Transform::from_xyz(h(k + 10) * 0.04, y, -0.72 + k as f32 * 0.05));
    }
    // Ribcage, some ribs broken away.
    for k in 0..7 {
        if h(k + 30) > 0.35 {
            continue;
        }
        let z = -0.66 + k as f32 * 0.045;
        put(commands, Torus { minor_radius: 0.008, major_radius: 0.12 - k as f32 * 0.004 }.into(), bone, Transform::from_xyz(0.0, y + 0.06, z).with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)).with_scale(Vec3::new(1.0, 1.0, 0.7)));
    }
    // Pelvis.
    put(commands, Torus { minor_radius: 0.02, major_radius: 0.09 }.into(), bone, Transform::from_xyz(0.0, y + 0.02, -0.1).with_scale(Vec3::new(1.3, 0.6, 0.8)));
    // Limbs (missing ones when not whole).
    let arms = [(Vec3::new(-0.16, y, -0.65), Vec3::new(-0.38, y, -0.35), Vec3::new(-0.5, y, -0.05)), (Vec3::new(0.16, y, -0.65), Vec3::new(0.3, y, -0.95), Vec3::new(0.45, y, -1.2))];
    let legs = [(Vec3::new(-0.09, y, -0.05), Vec3::new(-0.15, y, 0.4), Vec3::new(-0.2, y, 0.85)), (Vec3::new(0.09, y, -0.05), Vec3::new(0.25, y, 0.38), Vec3::new(0.22, y, 0.82))];
    for (k, (a, b, c)) in arms.iter().chain(legs.iter()).enumerate() {
        if !whole && h(k as i32 + 50) > 0.05 {
            continue;
        }
        let r = if k >= 2 { 0.022 } else { 0.016 };
        put(commands, limb(*a, *b, r), bone, Transform::default());
        put(commands, limb(*b, *c, r * 0.85), bone, Transform::default());
    }
    // Scraps of coverall.
    for k in 0..3 {
        put(commands, Cuboid::new(0.25 + h(k + 70).abs() * 0.3, 0.01, 0.2).into(), cloth, Transform::from_xyz(h(k + 80) * 0.6, 0.015, -0.4 + h(k + 90) * 0.8).with_rotation(Quat::from_rotation_y(h(k + 60) * 3.0)));
    }
}
