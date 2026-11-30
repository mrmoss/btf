//! A small, fast fighter/shuttle that rides on the freighter's dorsal spine.
//! Climb the corridor ladder into its cabin, take the seat, G to release.
//! It can dock back on the freighter, or on its own at the station or the
//! derelict through its starboard hatch.

use bevy::{light::NotShadowCaster, prelude::*};

use crate::{
    map::Poi,
    ship::{
        airlock, window, Airlock, Builder, Deck, EngineGlow, Hatch, HullClass, Mats, PlayerShip, Ship, Style,
        Shell, Thrusters, Vessel,
    },
};

pub struct FighterPlugin;

impl Plugin for FighterPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Guns>()
            .add_systems(Startup, spawn_fighter.after(crate::ship::spawn_ship))
            .add_systems(Update, laser_arms.after(crate::player::PlayerSet).after(crate::ship::ShipSim));
    }
}

/// One articulated laser arm: shoulder (this entity), elbow, muzzle.
#[derive(Component)]
pub struct LaserArm {
    rest: Quat,
    elbow: Entity,
    muzzle: Entity,
}

#[derive(Resource, Default)]
struct Guns {
    deploy: f32,
    cooldown: f32,
    next: usize,
}

/// Arms unfold while you fly the fighter, track whatever is in front of you
/// (or a point dead ahead), and fire shells in turn on the left mouse button.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn laser_arms(
    mut commands: Commands,
    time: Res<Time>,
    mouse: Res<ButtonInput<MouseButton>>,
    controls: Res<crate::player::Controls>,
    mut guns: ResMut<Guns>,
    bullets: Option<Res<crate::projectile::BulletAssets>>,
    mut sfx: ResMut<crate::audio::SfxQueue>,
    player: Single<(&crate::player::Player, &ChildOf)>,
    camera: Single<&GlobalTransform, (With<crate::player::PlayerCamera>, Without<Fighter>)>,
    fighter: Single<(Entity, &GlobalTransform, &Ship), With<Fighter>>,
    spheres: Query<(&crate::combat::HitSphere, &GlobalTransform)>,
    mut arms: Query<(&LaserArm, &mut Transform)>,
    mut joints: Query<&mut Transform, Without<LaserArm>>,
    globals: Query<&GlobalTransform>,
) {
    let dt = time.delta_secs();
    let (fighter_e, fgt, ship) = *fighter;
    let (player, parent) = *player;
    let flying = player.mode == crate::player::Mode::Piloting && parent.parent() == fighter_e && !ship.docked;
    let want = if flying { 1.0 } else { 0.0 };
    guns.deploy += (want - guns.deploy).clamp(-dt * 1.2, dt * 1.2);
    guns.cooldown = (guns.cooldown - dt).max(0.0);
    let k = guns.deploy * guns.deploy * (3.0 - 2.0 * guns.deploy);

    // Aim where the screen crosshair points (the camera's view ray), not the
    // ship's nose: in chase view, and when orbiting, those differ. Lock onto
    // whatever lies under or close to the crosshair; otherwise converge 800 m out.
    let fwd = fgt.forward().as_vec3();
    let eye = camera.translation();
    let look = camera.forward().as_vec3();
    let mut aim = eye + look * 800.0;
    let mut best = f32::MAX;
    for (s, gt) in &spheres {
        if s.owner == fighter_e {
            continue;
        }
        let to = gt.translation() - eye;
        let d = to.length();
        let cos = to.dot(look) / d.max(1e-3);
        // Within the crosshair cone (a little wider than the sphere itself).
        let off = (1.0 - cos * cos).max(0.0).sqrt() * d;
        if d > 10.0 && d < 1500.0 && cos > 0.0 && off < s.radius * 1.5 + d * 0.02 && d < best {
            best = d;
            aim = gt.translation();
        }
    }
    let to_local = fgt.affine().inverse();
    let aim_local = to_local.transform_point3(aim);
    for (arm, mut tf) in &mut arms {
        let look = Transform::from_translation(tf.translation).looking_at(aim_local, Vec3::Y).rotation;
        let target = arm.rest.slerp(look, k);
        tf.rotation = tf.rotation.slerp(target, (dt * 6.0).min(1.0));
        if let Ok(mut e) = joints.get_mut(arm.elbow) {
            e.rotation = Quat::from_rotation_y((1.0 - k) * 2.6 * if tf.translation.x < 0.0 { -1.0 } else { 1.0 });
        }
    }

    if !(flying && controls.grabbed && mouse.pressed(MouseButton::Left) && guns.deploy > 0.9 && guns.cooldown <= 0.0) {
        return;
    }
    let Some(bullets) = bullets else { return };
    guns.cooldown = 0.12;
    let n = arms.iter().count().max(1);
    let pick = guns.next % n;
    guns.next += 1;
    let Some((arm, _)) = arms.iter().nth(pick) else { return };
    let Ok(muzzle) = globals.get(arm.muzzle) else { return };
    // Transforms were last propagated before the ship moved this frame:
    // bring the muzzle up to where it is now.
    let lag = if ship.docked { Vec3::ZERO } else { ship.vel * time.delta_secs() };
    let from = muzzle.translation() + lag;
    let dir = (aim + lag - from).normalize_or(fwd);
    let shell = crate::projectile::fire_carried(&mut commands, &bullets, None, from, dir * 700.0, ship.vel, 3.0, Some(fighter_e), true);
    commands.entity(shell).insert(crate::projectile::Blast(4.0));
    sfx.play(crate::audio::Sfx::Cannon, from, 1.2);
}

#[derive(Component)]
pub struct Fighter;

/// Light, overpowered for its mass, and twitchy.
pub const FIGHTER: Thrusters = Thrusters {
    main: 42.0,
    retro: 16.0,
    lateral: 14.0,
    vertical: 14.0,
    max_rate: Vec3::new(1.9, 1.5, 2.8),
    ang_accel: 5.0,
};

const CABIN_H: f32 = 2.1;

fn spawn_fighter(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mats: Res<Mats>,
    mut freighter: Single<(Entity, &mut Deck, &mut crate::docking::DockingPort), With<PlayerShip>>,
) {
    let m = mats.clone();
    let (freighter_e, ref mut freighter_deck, ref mut port) = *freighter;
    let fighter = commands
        .spawn((
            Name::new("Fighter"),
            Fighter,
            Vessel {
                name: "FIGHTER",
                chase: Vec3::new(0.0, 3.2, 13.0),
                bounds: (Vec3::new(-5.5, -1.0, -5.0), Vec3::new(5.5, 3.0, 5.0)),
            },
            Ship { docked: true, ..Ship::at_rest() },
            FIGHTER,
            HullClass::Fighter,
            crate::physics::HullRadius(5.0),
            Airlock { center: Vec3::new(1.1, 0.0, 0.55), outward: Vec3::X },
            Poi::new("FIGHTER", Color::srgb(0.5, 0.9, 1.0)),
            Transform::from_xyz(0.0, 4.4, -5.0),
            Visibility::default(),
            ChildOf(freighter_e),
        ))
        .id();
    port.occupant = Some(fighter);
    // The freighter's ladder leads here.
    if let Some(h) = freighter_deck.hatches.first_mut() {
        h.target = Some(fighter);
    }

    let mut b = Builder {
        c: &mut commands,
        meshes: &mut meshes,
        parent: fighter,
        deck: Deck::default(),
        height: CABIN_H,
        style: Style::from(&m),
    };

    // --- Cabin: x[-1.1, 1.1] z[-3.2, 1.6] -----------------------------------
    b.room(-1.1, 1.1, -3.2, 1.6, &m);
    b.wall_x(-3.2, -1.1, 1.1, &[window(-0.95, 0.95, 0.55, 1.95)], &m);
    b.wall_z(-1.1, -3.2, 1.6, &[window(-3.0, -1.3, 0.85, 1.75)], &m);
    b.wall_z(1.1, -3.2, 1.6, &[window(-3.0, -1.5, 0.85, 1.75), airlock(0.0, 1.1, 1.0)], &m);
    b.wall_x(1.6, -1.1, 1.1, &[], &m);
    b.light_strip(0.0, -1.0, 1.2, &m);
    b.point_light(Vec3::new(0.0, 1.9, -0.5), Color::srgb(1.0, 0.8, 0.6), 6_000.0, 5.0, false);

    // Pilot seat and a wraparound console.
    let seat = Vec3::new(0.0, 0.0, -1.95);
    b.deck.chairs.push(seat);
    b.deck.circles.push((Vec2::new(seat.x, seat.z), 0.38));
    b.mesh(Cylinder::new(0.1, 0.42), &m.trim, Transform::from_translation(seat + Vec3::Y * 0.21));
    b.mesh(Cuboid::new(0.56, 0.12, 0.55), &m.fabric, Transform::from_translation(seat + Vec3::Y * 0.48));
    b.mesh(
        Cuboid::new(0.56, 0.9, 0.12),
        &m.fabric,
        Transform::from_translation(seat + Vec3::new(0.0, 0.95, 0.28)).with_rotation(Quat::from_rotation_x(0.18)),
    );
    b.solid(Vec3::new(-0.95, 0.0, -3.1), Vec3::new(0.95, 0.6, -2.75), &m.wall_dark, 1.0);
    let tilt = Quat::from_rotation_x(0.75);
    b.mesh(Cuboid::new(1.9, 0.05, 0.45), &m.trim, Transform::from_xyz(0.0, 0.7, -2.82).with_rotation(tilt));
    let up = tilt * Vec3::Y;
    let face = tilt * Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2);
    for (x, mat) in [(-0.55, &m.green_screen), (0.0, &m.amber_screen), (0.55, &m.green_screen)] {
        b.screen(Vec3::new(x, 0.7, -2.82) + up * 0.03, Vec2::new(0.45, 0.32), mat, face);
    }
    // Floor hatch down to the freighter, with a hazard ring.
    let hatch = Vec3::new(-0.55, 0.0, 0.9);
    b.boxed(hatch + Vec3::new(-0.38, 0.0, -0.38), hatch + Vec3::new(0.38, 0.02, 0.38), &m.hazard, 1.0);
    b.boxed(hatch + Vec3::new(-0.3, 0.0, -0.3), hatch + Vec3::new(0.3, 0.025, 0.3), &m.wall_dark, 1.0);
    b.deck.hatches.push(Hatch {
        pos: hatch,
        label: "CLIMB DOWN TO FREIGHTER",
        target: Some(freighter_e),
        arrive: Vec3::new(-0.75, 0.0, -4.5),
    });
    // Equipment racks aft.
    b.solid(Vec3::new(0.35, 0.0, 1.0), Vec3::new(1.0, 1.6, 1.5), &m.wall_dark, 1.0);

    // --- Exterior: an angular, armoured interceptor -------------------------------
    let red = materials.add(StandardMaterial { base_color: Color::srgb(0.6, 0.08, 0.05), metallic: 0.3, perceptual_roughness: 0.45, ..default() });
    let gun = materials.add(StandardMaterial { base_color: Color::srgb(0.2, 0.21, 0.22), metallic: 0.8, perceptual_roughness: 0.35, ..default() });
    let glass = materials.add(StandardMaterial { base_color: Color::srgb(0.04, 0.06, 0.08), metallic: 0.5, perceptual_roughness: 0.05, ..default() });
    let hull = m.hull.clone();
    let dark = m.hull_dark.clone();
    let shell = |b: &mut Builder, mesh: Mesh, mat: &Handle<StandardMaterial>, t: Transform| {
        let e = b.mesh(mesh, mat, t);
        let owner = b.parent;
        b.c.entity(e).insert((Shell(owner), NotShadowCaster));
    };
    // Core fuselage around the cabin (hidden while you're inside).
    b.shell(Vec3::new(-1.35, -0.55, -3.15), Vec3::new(1.35, 2.3, 1.9), &hull);
    // Wedge nose and armoured canopy frame.
    shell(&mut b, Cuboid::new(2.6, 1.2, 2.2).into(), &hull, Transform::from_xyz(0.0, 0.3, -4.1).with_rotation(Quat::from_rotation_x(0.18)));
    b.mesh(Cuboid::new(1.6, 0.6, 2.0), &dark, Transform::from_xyz(0.0, -0.05, -5.6).with_rotation(Quat::from_rotation_x(0.1)));
    shell(&mut b, Cuboid::new(2.5, 0.12, 1.9).into(), &glass, Transform::from_xyz(0.0, 2.05, -2.6).with_rotation(Quat::from_rotation_x(-0.3)));
    for x in [-1.25f32, 0.0, 1.25] {
        shell(&mut b, Cuboid::new(0.1, 0.16, 2.0).into(), &dark, Transform::from_xyz(x, 2.1, -2.6).with_rotation(Quat::from_rotation_x(-0.3)));
    }
    // Aft engine block, intakes, spine and belly armour.
    b.mesh(Cuboid::new(3.0, 2.0, 2.8), &dark, Transform::from_xyz(0.0, 0.85, 3.3));
    for s in [-1.0f32, 1.0] {
        b.mesh(Cuboid::new(0.8, 1.0, 2.2), &hull, Transform::from_xyz(s * 1.9, 0.7, 0.6));
        b.mesh(Cuboid::new(0.7, 0.8, 0.1), &m.trim, Transform::from_xyz(s * 1.9, 0.7, -0.52));
        // Short stub wings with red tips and RCS blocks.
        b.mesh(Cuboid::new(3.2, 0.16, 2.0), &hull, Transform::from_xyz(s * 3.3, 0.35, 1.6).with_rotation(Quat::from_rotation_y(s * 0.2)));
        b.mesh(Cuboid::new(0.5, 0.18, 2.0), &red, Transform::from_xyz(s * 4.8, 0.36, 1.9).with_rotation(Quat::from_rotation_y(s * 0.2)));
        b.mesh(Cuboid::new(0.3, 0.3, 0.3), &dark, Transform::from_xyz(s * 4.9, 0.6, 2.6));
        // Landing skids.
        b.mesh(Cuboid::new(0.15, 0.15, 3.6), &m.trim, Transform::from_xyz(s * 1.1, -0.75, -0.2));
        // Red accent stripe along the flanks.
        shell(&mut b, Cuboid::new(0.04, 0.25, 4.6).into(), &red, Transform::from_xyz(s * 1.37, 1.4, -0.6));
    }
    b.mesh(Cuboid::new(0.5, 0.4, 5.0), &dark, Transform::from_xyz(0.0, 2.55, 0.2));
    b.mesh(Cuboid::new(0.12, 1.2, 1.8), &red, Transform::from_xyz(0.0, 3.0, 3.6).with_rotation(Quat::from_rotation_x(-0.4)));
    // Engine bells.
    for s in [-1.0f32, 1.0] {
        let at = Vec3::new(s * 0.75, 0.75, 4.7);
        let along = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
        b.mesh(ConicalFrustum { radius_top: 0.32, radius_bottom: 0.55, height: 0.9 }, &m.trim, Transform::from_translation(at).with_rotation(along));
        let glow_mat = materials.add(StandardMaterial { base_color: Color::BLACK, ..default() });
        let e = b.mesh(Circle::new(0.5), &glow_mat, Transform::from_translation(at + Vec3::Z * 0.46));
        b.c.entity(e).insert((
            NotShadowCaster,
            EngineGlow { material: glow_mat, color: LinearRgba::rgb(5.0, 7.0, 12.0), axis: -Vec3::Z, idle: 0.015 },
        ));
    }
    let e = b.mesh(Sphere::new(0.1), &m.red_light, Transform::from_xyz(0.0, 3.6, 4.2));
    b.c.entity(e).insert((NotShadowCaster, crate::ship::Blinker { period: 1.2, phase: 0.3, duty: 0.2 }));
    let chrome = gun.clone();

    // Four articulated laser arms, folded back along the hull until needed.
    for (i, (base, side)) in [
        (Vec3::new(-1.15, 2.55, 0.6), -1.0f32),
        (Vec3::new(1.15, 2.55, 0.6), 1.0),
        (Vec3::new(-1.75, -0.4, -0.6), -1.0),
        (Vec3::new(1.75, -0.4, -0.6), 1.0),
    ]
    .into_iter()
    .enumerate()
    {
        let rest = Transform::IDENTITY.looking_to(Vec3::new(side * 0.35, if i < 2 { 0.1 } else { -0.1 }, 1.0), Vec3::Y).rotation;
        let shoulder = b.spawn((Transform::from_translation(base).with_rotation(rest), Visibility::default()));
        let arm_part = |b: &mut Builder, parent: Entity, mesh: Mesh, mat: &Handle<StandardMaterial>, t: Transform| {
            let h = b.meshes.add(mesh);
            b.c.spawn((Mesh3d(h), MeshMaterial3d(mat.clone()), t, ChildOf(parent))).id()
        };
        let along = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
        arm_part(&mut b, shoulder, Sphere::new(0.22).into(), &chrome, Transform::default());
        arm_part(&mut b, shoulder, Cylinder::new(0.08, 1.4).into(), &chrome, Transform::from_xyz(0.0, 0.0, -0.7).with_rotation(along));
        let elbow = b.c.spawn((Transform::from_xyz(0.0, 0.0, -1.4), Visibility::default(), ChildOf(shoulder))).id();
        arm_part(&mut b, elbow, Sphere::new(0.15).into(), &chrome, Transform::default());
        arm_part(&mut b, elbow, Cylinder::new(0.065, 1.1).into(), &chrome, Transform::from_xyz(0.0, 0.0, -0.55).with_rotation(along));
        // Autocannon: receiver, barrel, muzzle brake, red-banded housing.
        arm_part(&mut b, elbow, Cuboid::new(0.32, 0.32, 0.6).into(), &chrome, Transform::from_xyz(0.0, 0.0, -1.2));
        arm_part(&mut b, elbow, Cuboid::new(0.34, 0.06, 0.2).into(), &red, Transform::from_xyz(0.0, 0.17, -1.2));
        arm_part(&mut b, elbow, Cylinder::new(0.07, 1.0).into(), &chrome, Transform::from_xyz(0.0, 0.0, -1.95).with_rotation(along));
        arm_part(&mut b, elbow, Cylinder::new(0.11, 0.18).into(), &chrome, Transform::from_xyz(0.0, 0.0, -2.45).with_rotation(along));
        let muzzle = b.c.spawn((Transform::from_xyz(0.0, 0.0, -2.6), Visibility::default(), ChildOf(elbow))).id();
        b.c.entity(shoulder).insert(LaserArm { rest, elbow, muzzle });
    }

    let deck = std::mem::take(&mut b.deck);
    commands.entity(fighter).insert((deck, crate::physics::Collider { shape: crate::physics::Shape::Sphere(3.5), owner: fighter }));
}
