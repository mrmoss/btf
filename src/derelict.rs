//! The derelict. Something enormous and unimaginably old, crusted over with
//! rock until it passes for an asteroid. A ribbed flank shows through on one
//! side; on the other, a survey team cut a breach tunnel and left a docking
//! collar behind. They did not stay long.
//!
//! Inside is mostly emptiness: a rock tunnel, a processional corridor of
//! ribs, and then a nave so vast your light dies before it reaches the
//! walls. The crew were never human. They lie where they fell: radial,
//! barrel-bodied things with drooping crowns of limbs. At the far end, their
//! pilot is still in its seat, grown into the machine it flew, beneath a
//! star map that has not stopped running.
//!
//! Derelict-local frame: the breach faces +X; the deck floor is at y = 0.

use bevy::{light::NotShadowCaster, prelude::*};

use crate::{
    docking::DockingPort,
    gear::Scannable,
    map::Poi,
    meshes::{self, profile, spline, tube},
    ship::{arch, Builder, Deck, HullClass, Mats, Spin, Style},
    textures::{self, hash3},
};

pub struct DerelictPlugin;

impl Plugin for DerelictPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_derelict.after(crate::ship::spawn_ship));
    }
}

pub const DERELICT_POS: Vec3 = Vec3::new(2600.0, 350.0, -5600.0);
const ENTRY: Vec3 = Vec3::new(84.5, 0.0, 0.0);
/// Where the pilot sits, at the far end of the nave.
const THRONE: Vec3 = Vec3::new(-125.0, 0.0, 0.0);

#[derive(Component)]
pub struct Derelict;

pub(crate) struct Flesh {
    pub hide: Handle<StandardMaterial>,
    pub pale: Handle<StandardMaterial>,
    pub bone: Handle<StandardMaterial>,
}

fn spawn_derelict(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mats: Res<Mats>,
) {
    let alien = textures::alien_textures(13);
    let a_alb = images.add(alien.albedo);
    let a_nrm = images.add(alien.normal);
    let alien_mat = |materials: &mut Assets<StandardMaterial>, c: Color, rough: f32| {
        materials.add(StandardMaterial {
            base_color: c,
            base_color_texture: Some(a_alb.clone()),
            normal_map_texture: Some(a_nrm.clone()),
            metallic: 0.35,
            perceptual_roughness: rough,
            ..default()
        })
    };
    let wall = alien_mat(&mut materials, Color::srgb(0.55, 0.53, 0.5), 0.32);
    let floor = alien_mat(&mut materials, Color::srgb(0.32, 0.31, 0.29), 0.5);
    let dark = alien_mat(&mut materials, Color::srgb(0.2, 0.19, 0.18), 0.25);
    let rock = materials.add(StandardMaterial { base_color: Color::srgb(0.19, 0.175, 0.16), perceptual_roughness: 0.95, ..default() });
    let rock_dark = materials.add(StandardMaterial { base_color: Color::srgb(0.11, 0.105, 0.1), perceptual_roughness: 0.9, ..default() });
    let glow = materials.add(StandardMaterial { base_color: Color::BLACK, emissive: LinearRgba::rgb(0.15, 0.9, 0.8), ..default() });
    let star = materials.add(StandardMaterial { base_color: Color::BLACK, emissive: LinearRgba::rgb(1.2, 3.0, 2.8), ..default() });
    let hot_star = materials.add(StandardMaterial { base_color: Color::BLACK, emissive: LinearRgba::rgb(12.0, 3.0, 1.0), ..default() });
    let flesh = Flesh {
        hide: alien_mat(&mut materials, Color::srgb(0.42, 0.44, 0.38), 0.55),
        pale: materials.add(StandardMaterial { base_color: Color::srgb(0.6, 0.58, 0.52), perceptual_roughness: 0.45, ..default() }),
        bone: alien_mat(&mut materials, Color::srgb(0.7, 0.66, 0.56), 0.3),
    };

    let root = commands
        .spawn((
            Name::new("Derelict"),
            Derelict,
            crate::moon::NoAir,
            Poi::new("DERELICT", Color::srgb(0.75, 0.85, 0.8)),
            Transform::from_translation(DERELICT_POS).with_rotation(Quat::from_rotation_y(0.4)),
            Visibility::default(),
            DockingPort {
                fixed: None,
                landing: false,
                entry: Some((ENTRY, Vec3::X)),
                // Anywhere near: the clamps pull you round to the breach collar.
                zone: (Vec3::new(-450.0, -250.0, -450.0), Vec3::new(550.0, 300.0, 450.0)),
                max_speed: 15.0,
                accepts: vec![HullClass::Freighter],
                occupant: None,
                extra: 0.0, theirs: 0.0,
            },
        ))
        .id();
    let part = |commands: &mut Commands, mesh: Handle<Mesh>, mat: &Handle<StandardMaterial>, t: Transform| {
        commands.spawn((Mesh3d(mesh), MeshMaterial3d(mat.clone()), t, ChildOf(root))).id()
    };

    // --- The rock crust: hundreds of metres of it --------------------------------
    let crust = meshes.add(meshes::rock(77, 0.8, 5));
    part(&mut commands, crust, &rock, Transform::from_xyz(-70.0, 25.0, 0.0).with_scale(Vec3::new(115.0, 60.0, 105.0)));
    for (i, (p, s)) in [
        (Vec3::new(-150.0, 70.0, 60.0), Vec3::new(70.0, 40.0, 60.0)),
        (Vec3::new(-30.0, -30.0, -70.0), Vec3::new(80.0, 35.0, 60.0)),
        (Vec3::new(-40.0, 75.0, -60.0), Vec3::new(60.0, 30.0, 55.0)),
        (Vec3::new(-110.0, -25.0, 80.0), Vec3::new(70.0, 30.0, 50.0)),
        (Vec3::new(10.0, 60.0, 50.0), Vec3::new(50.0, 28.0, 60.0)),
        (Vec3::new(45.0, 10.0, 40.0), Vec3::new(30.0, 22.0, 30.0)),
        (Vec3::new(50.0, 12.0, -40.0), Vec3::new(28.0, 20.0, 30.0)),
        (Vec3::new(-200.0, 10.0, -40.0), Vec3::new(60.0, 45.0, 70.0)),
    ]
    .into_iter()
    .enumerate()
    {
        let mesh = meshes.add(meshes::rock(200 + i as u32, 0.9, 3));
        part(&mut commands, mesh, if i % 2 == 0 { &rock_dark } else { &rock }, Transform::from_translation(p).with_scale(s));
    }
    // Exposed ribbed flank on the far side, and the spine running through it.
    let rib = meshes.add(Torus { minor_radius: 3.0, major_radius: 24.0 }.mesh().major_resolution(48).minor_resolution(10).build());
    for k in 0..17 {
        let z = -112.0 + k as f32 * 14.0;
        let squash = 0.8 + 0.2 * (k as f32 * 0.7).sin();
        part(&mut commands, rib.clone(), &dark, Transform::from_xyz(-205.0, 30.0, z).with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)).with_scale(Vec3::new(1.0, 1.0, squash)));
    }
    part(&mut commands, meshes.add(Cylinder::new(10.0, 250.0).mesh().resolution(16).build()), &dark, Transform::from_xyz(-212.0, 30.0, 0.0).with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)));
    let spire = meshes.add(meshes::shard());
    for (p, s, tilt) in [
        (Vec3::new(-60.0, 100.0, -50.0), Vec3::new(18.0, 70.0, 18.0), 0.3),
        (Vec3::new(-20.0, 90.0, -80.0), Vec3::new(12.0, 45.0, 12.0), -0.5),
        (Vec3::new(-150.0, 95.0, 70.0), Vec3::new(10.0, 40.0, 10.0), 0.8),
    ] {
        part(&mut commands, spire.clone(), &dark, Transform::from_translation(p).with_rotation(Quat::from_rotation_z(tilt)).with_scale(s));
    }
    // The survey team's docking collar around the breach.
    let collar = Extrusion::new(Annulus::new(3.2, 3.8), 34.0).mesh().resolution(24).build();
    part(&mut commands, meshes.add(collar), &mats.hull_dark, Transform::from_xyz(67.5, 2.0, 0.0).with_rotation(Quat::from_rotation_y(std::f32::consts::FRAC_PI_2)));
    for k in 0..7 {
        part(
            &mut commands,
            meshes.add(Torus { minor_radius: 0.25, major_radius: 3.9 }.mesh().build()),
            &mats.hazard,
            Transform::from_xyz(52.0 + k as f32 * 5.3, 2.0, 0.0).with_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)),
        );
    }
    let beacon = part(&mut commands, meshes.add(Sphere::new(1.2).mesh().ico(3).unwrap()), &mats.red_light, Transform::from_xyz(84.0, 7.0, 0.0));
    commands.entity(beacon).insert((NotShadowCaster, crate::ship::Blinker { period: 2.0, phase: 0.0, duty: 0.25 }));
    // A survey beacon bright enough to find the breach from a long way off.
    commands.spawn((
        PointLight { color: Color::srgb(1.0, 0.25, 0.15), intensity: 3.0e7, range: 600.0, radius: 2.0, ..default() },
        Transform::from_xyz(92.0, 8.0, 0.0),
        crate::ship::Blinker { period: 2.0, phase: 0.0, duty: 0.25 },
        Visibility::default(),
        ChildOf(root),
    ));
    commands.spawn((Transform::from_xyz(84.0, 2.0, 0.0), Visibility::default(), Poi::new("BREACH", Color::srgb(1.0, 0.4, 0.3)), ChildOf(root)));
    // Collision: the crust and its lumps.
    {
        use crate::physics::{Collider, Shape};
        commands.spawn((Transform::from_xyz(-70.0, 25.0, 0.0), Collider { shape: Shape::Ellipsoid(Vec3::new(115.0, 60.0, 105.0) * 0.92), owner: root }, ChildOf(root)));
        for (p, s) in [
            (Vec3::new(-150.0, 70.0, 60.0), Vec3::new(70.0, 40.0, 60.0)),
            (Vec3::new(-30.0, -30.0, -70.0), Vec3::new(80.0, 35.0, 60.0)),
            (Vec3::new(-40.0, 75.0, -60.0), Vec3::new(60.0, 30.0, 55.0)),
            (Vec3::new(-110.0, -25.0, 80.0), Vec3::new(70.0, 30.0, 50.0)),
            (Vec3::new(10.0, 60.0, 50.0), Vec3::new(50.0, 28.0, 60.0)),
            (Vec3::new(-200.0, 10.0, -40.0), Vec3::new(60.0, 45.0, 70.0)),
        ] {
            commands.spawn((Transform::from_translation(p), Collider { shape: Shape::Ellipsoid(s * 0.85), owner: root }, ChildOf(root)));
        }
    }

    // --- Interior ------------------------------------------------------------
    let alien_style = Style { wall: wall.clone(), floor: floor.clone(), ceiling: wall.clone(), trim: dark.clone(), tile: 8.0 };
    let rock_style = Style { wall: rock.clone(), floor: rock_dark.clone(), ceiling: rock.clone(), trim: rock_dark.clone(), tile: 4.0 };
    let mut b = Builder { c: &mut commands, meshes: &mut meshes, parent: root, deck: Deck::default(), height: 4.0, style: rock_style };
    let m = &*mats;

    // Breach tunnel.
    b.room(30.0, 84.0, -2.0, 2.0, m);
    b.deck.floors.push(Rect::new(84.0, -1.4, 85.2, 1.4));
    b.deck.ceilings.push(4.0);
    b.wall_x(-2.0, 30.0, 84.0, &[], m);
    b.wall_x(2.0, 30.0, 84.0, &[], m);
    let pebble = b.meshes.add(meshes::rock(9, 1.0, 1));
    for k in 0..44 {
        let h = |j: i32| hash3(k, j, 0, 61);
        let side = if k % 2 == 0 { -1.0 } else { 1.0 };
        b.mesh_handle(pebble.clone(), &rock_dark, Transform::from_xyz(31.0 + h(0) * 52.0, h(1) * 2.5, side * 1.85).with_scale(Vec3::splat(0.3 + h(2) * 0.5)));
    }
    b.crates(Vec3::new(70.0, 0.0, 0.9), Vec3::new(71.2, 0.8, 1.8), &m, true);
    b.crates(Vec3::new(62.0, 0.0, -1.8), Vec3::new(63.0, 0.6, -1.0), &m, true);
    b.mesh(Cylinder::new(0.05, 2.2), &m.trim, Transform::from_xyz(40.0, 1.1, 1.5));
    let lamp = b.mesh(Cuboid::new(0.6, 0.35, 0.3), &m.trim, Transform::from_xyz(40.0, 2.3, 1.45).with_rotation(Quat::from_rotation_z(0.4)));
    b.c.entity(lamp).insert(Scannable::new(
        "SURVEY FLOODLIGHT",
        "Battery drained. Log entry 0441: 'The hall goes on and on. Lights don't reach the walls. Nobody wants to go to the far end.'",
        0.8,
    ));
    let e = b.mesh(Cuboid::new(0.3, 0.3, 0.3), &m.red_light, Transform::from_xyz(70.6, 0.95, 1.35));
    b.c.entity(e).insert((
        crate::ship::Blinker { period: 1.5, phase: 0.0, duty: 0.2 },
        Scannable::new("SURVEY BEACON", "Station Survey Team 3. Last contact 212 days ago. Beacon still transmitting.", 0.6),
    ));
    b.point_light(Vec3::new(80.0, 3.0, 0.0), Color::srgb(1.0, 0.4, 0.2), 1_500.0, 6.0, false);

    // Processional corridor of ribs.
    b.style = alien_style;
    b.height = 16.0;
    b.room(18.0, 30.0, -60.0, 60.0, m);
    b.wall_z(30.0, -60.0, 60.0, &[arch(-2.0, 2.0, 4.0)], m);
    b.wall_x(-60.0, 18.0, 30.0, &[], m);
    b.wall_x(60.0, 18.0, 30.0, &[], m);
    let rib_small = b.meshes.add(Torus { minor_radius: 0.6, major_radius: 7.0 }.mesh().major_resolution(48).minor_resolution(8).build());
    let node = b.meshes.add(Sphere::new(0.2).mesh().ico(1).unwrap());
    for k in 0..30 {
        let z = -58.0 + k as f32 * 4.0;
        b.mesh_handle(rib_small.clone(), &dark, Transform::from_xyz(24.0, 0.0, z).with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)).with_scale(Vec3::new(1.0, 1.0, 2.0)));
        if k % 5 == 0 {
            for s in [-1.0, 1.0] {
                let e = b.mesh_handle(node.clone(), &glow, Transform::from_xyz(24.0 + s * 5.4, 7.0, z));
                b.c.entity(e).insert(NotShadowCaster);
            }
        }
    }
    b.point_light(Vec3::new(24.0, 12.0, 0.0), Color::srgb(0.3, 0.9, 0.8), 3_000.0, 25.0, false);

    // The nave. Too big for your light.
    b.height = 60.0;
    b.room(-150.0, 18.0, -70.0, 70.0, m);
    b.wall_z(18.0, -70.0, 70.0, &[arch(-6.0, 6.0, 14.0)], m);
    b.wall_z(-150.0, -70.0, 70.0, &[], m);
    b.wall_x(-70.0, -150.0, 18.0, &[], m);
    b.wall_x(70.0, -150.0, 18.0, &[], m);
    // Colossal ribbed pillars in two rows.
    let pillar_rib = b.meshes.add(Torus { minor_radius: 1.4, major_radius: 4.2 }.mesh().build());
    for x in [-20.0, -60.0, -100.0] {
        for z in [-42.0f32, 42.0] {
            b.mesh(Cylinder::new(3.4, 60.0), &dark, Transform::from_xyz(x, 30.0, z));
            for j in 0..18 {
                b.mesh_handle(pillar_rib.clone(), &dark, Transform::from_xyz(x, 1.5 + j as f32 * 3.4, z).with_scale(Vec3::new(1.0, 0.8 + (j % 3) as f32 * 0.15, 1.0)));
            }
            b.deck.circles.push((Vec2::new(x, z), 5.6));
        }
    }
    // Vaulted ribs, far overhead.
    let vault = b.meshes.add(Torus { minor_radius: 1.8, major_radius: 70.0 }.mesh().major_resolution(80).minor_resolution(8).build());
    for k in 0..8 {
        let x = 5.0 - k as f32 * 21.0;
        b.mesh_handle(vault.clone(), &dark, Transform::from_xyz(x, 0.0, 0.0).with_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)).with_scale(Vec3::new(0.82, 1.0, 1.0)));
    }
    // Faint glyph-lines on the long walls.
    for k in 0..14 {
        let x = 10.0 - k as f32 * 11.5;
        for s in [-1.0f32, 1.0] {
            let e = b.mesh(Cuboid::new(0.4, 0.1 + hash3(k, s as i32, 0, 3) * 9.0, 0.05), &glow, Transform::from_xyz(x, 8.0 + hash3(k, 2, 0, 3) * 20.0, s * 69.85));
            b.c.entity(e).insert(NotShadowCaster);
        }
    }
    // Stasis vaults, each the size of a lifeboat, along the walls.
    let pod = b.meshes.add(Capsule3d::new(3.0, 9.0));
    for (i, x) in [-30.0, -80.0, -120.0].into_iter().enumerate() {
        for s in [-1.0f32, 1.0] {
            let z = s * 62.0;
            b.mesh_handle(pod.clone(), &dark, Transform::from_xyz(x, 4.0, z).with_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)));
            b.collide(Vec3::new(x - 8.0, 0.0, z - 3.5), Vec3::new(x + 8.0, 7.5, z + 3.5));
            let body = if i == 1 && s > 0.0 {
                "Sealed. Something inside still registers. Very faint, very slow, and very large."
            } else {
                "Sealed. Cold. The occupant filled it completely."
            };
            let e = b.c.spawn((Transform::from_xyz(x, 4.0, z), Visibility::default(), ChildOf(root))).id();
            b.c.entity(e).insert(Scannable::new("STASIS VAULT", body, 6.0));
        }
    }

    // --- The pilot and its seat ------------------------------------------------
    build_throne(&mut b, &flesh, &dark, &wall);
    b.deck.circles.push((THRONE.xz(), 14.0));
    let e = b.c.spawn((Transform::from_translation(THRONE + Vec3::new(4.0, 16.0, 0.0)), Visibility::default(), ChildOf(root))).id();
    b.c.entity(e).insert(Scannable::new(
        "THE PILOT",
        "Not a body in a chair. The body is part of the chair: bone has grown into the mechanism, nerve into conduit. It was steering when it died. Estimated age: older than the human species.",
        12.0,
    ));
    // Star map turning above it, still running. One point burns red.
    let map = b.c.spawn((Transform::from_translation(THRONE + Vec3::new(24.0, 34.0, 0.0)), Visibility::default(), Spin(Vec3::Y * 0.015), ChildOf(root))).id();
    let dot = b.meshes.add(Sphere::new(0.12).mesh().ico(0).unwrap());
    for k in 0..400 {
        let h = |j: i32| hash3(k, j, 9, 91) * 2.0 - 1.0;
        let d = Vec3::new(h(0), h(1) * 0.45, h(2));
        if d.length() > 1.0 {
            continue;
        }
        let mat = if k == 7 { &hot_star } else { &star };
        b.c.spawn((Mesh3d(dot.clone()), MeshMaterial3d(mat.clone()), Transform::from_translation(d * 14.0).with_scale(Vec3::splat(if k == 7 { 3.0 } else { 1.0 })), NotShadowCaster, ChildOf(map)));
    }
    b.c.entity(map).insert(Scannable::new(
        "STAR MAP",
        "Still running after all this time. Several hundred systems. One is marked. Cross-referencing... the marked system is this one.",
        14.0,
    ));
    b.point_light(THRONE + Vec3::new(24.0, 34.0, 0.0), Color::srgb(0.3, 0.9, 0.85), 60_000.0, 60.0, false);

    // --- The crew ------------------------------------------------------------------
    for (i, (pos, yaw, roll)) in [
        (Vec3::new(-15.0, 0.0, 20.0), 0.6, 1.4),
        (Vec3::new(-48.0, 0.0, -30.0), 2.2, 1.6),
        (Vec3::new(-70.0, 0.0, 12.0), -1.0, 1.3),
        (Vec3::new(-96.0, 0.0, -50.0), 0.2, 1.5),
        (Vec3::new(-104.0, 0.0, 30.0), 2.9, 1.2),
    ]
    .into_iter()
    .enumerate()
    {
        let body = drifter(&mut b, &flesh, i as u32);
        b.c.entity(body).insert(Transform::from_translation(pos + Vec3::Y * 2.6).with_rotation(Quat::from_rotation_y(yaw) * Quat::from_rotation_z(roll)));
        b.deck.circles.push((pos.xz(), 4.5));
        let e = b.c.spawn((Transform::from_translation(pos + Vec3::Y * 2.0), Visibility::default(), ChildOf(root))).id();
        let text = [
            "Crew, deceased. Radial body plan: no front, no back, no face. Five limbs around a crown, five roots below.",
            "Collapsed mid-stride, if it had strides. The hide has turned to something like horn.",
            "Its limbs are reaching toward the far end of the hall. All of them are.",
            "Desiccated. Scanner reads residual electrical activity in the crown. That should not be possible.",
            "Two of its limbs are wrapped around a third, as if holding something closed.",
        ][i];
        b.c.entity(e).insert(Scannable::new("UNKNOWN ORGANISM", text, 4.0));
    }

    // The relic, laid on a bone altar before the pilot; glyph-stones in the dark.
    b.solid(THRONE + Vec3::new(15.0, 0.0, -1.0), THRONE + Vec3::new(17.0, 0.8, 1.0), &flesh.bone, 2.0);
    let deck = std::mem::take(&mut b.deck);
    commands.entity(root).insert(deck);
    crate::loot::spawn_loot(&mut commands, &mut meshes, &mut materials, root, THRONE + Vec3::new(16.0, 0.95, 0.0), 0.0, crate::loot::LootKind::Relic);
    for p in [
        Vec3::new(26.0, 0.0, -48.0),
        Vec3::new(-12.0, 0.0, -60.0),
        Vec3::new(-55.0, 0.0, 55.0),
        Vec3::new(-88.0, 0.0, -20.0),
        Vec3::new(-140.0, 0.0, 50.0),
        Vec3::new(-118.0, 0.0, -45.0),
    ] {
        crate::loot::spawn_loot(&mut commands, &mut meshes, &mut materials, root, p, 0.0, crate::loot::LootKind::Glyph);
    }
}

/// One of the crew: a ribbed barrel body with a crown of drooping limbs, a
/// skirt of root-stubs below, and folded membrane fans. About 9 m long.
pub(crate) fn drifter(b: &mut Builder, f: &Flesh, seed: u32) -> Entity {
    let root = b.spawn((Transform::default(), Visibility::default()));
    let h = |j: i32| hash3(seed as i32, j, 3, 71);
    let add = |b: &mut Builder, m: Mesh, mat: &Handle<StandardMaterial>| {
        let mesh = b.meshes.add(m);
        b.c.spawn((Mesh3d(mesh), MeshMaterial3d(mat.clone()), Transform::default(), ChildOf(root)));
    };
    // Barrel, ribbed along its length.
    let mut path = Vec::new();
    let mut radii = Vec::new();
    for k in 0..=24 {
        let t = k as f32 / 24.0;
        path.push(Vec3::new(0.0, (t - 0.5) * 5.5, 0.0));
        let bulge = (t * std::f32::consts::PI).sin();
        let rib = 1.0 + 0.08 * (t * 40.0).sin();
        radii.push(Vec2::splat((0.7 + bulge * 1.5) * rib));
    }
    add(b, meshes::textured_tube(&path, &radii, 20, 1.5), &f.hide);
    // Crown: five limbs drooping off the top.
    for k in 0..5 {
        let a = k as f32 / 5.0 * std::f32::consts::TAU + h(k);
        let dir = Vec3::new(a.cos(), 0.0, a.sin());
        let len = 5.0 + h(k + 10) * 3.0;
        let ctrl = [
            Vec3::new(0.0, 2.8, 0.0),
            Vec3::new(0.0, 3.6, 0.0) + dir * 1.5,
            Vec3::new(0.0, 2.0, 0.0) + dir * len * 0.6,
            Vec3::new(0.0, -0.5 - h(k + 20) * 2.0, 0.0) + dir * len + Vec3::new(h(k + 30) - 0.5, 0.0, h(k + 40) - 0.5) * 2.0,
        ];
        let p = spline(&ctrl, 6);
        let r = profile(&[Vec2::splat(0.55), Vec2::splat(0.35), Vec2::splat(0.12), Vec2::splat(0.03)], p.len());
        add(b, tube(&p, &r, 10), &f.hide);
        // Membrane fan folded beside each limb.
        let fan_dir = Vec3::new((a + 0.6).cos(), 0.0, (a + 0.6).sin());
        let fan = [Vec3::new(0.0, 1.0, 0.0) + fan_dir * 1.6, fan_dir * 2.3, Vec3::new(0.0, -1.5, 0.0) + fan_dir * 2.0];
        let fp = spline(&fan, 4);
        let fr = profile(&[Vec2::new(0.05, 0.05), Vec2::new(1.2, 0.04), Vec2::new(0.05, 0.03)], fp.len());
        add(b, tube(&fp, &fr, 6), &f.pale);
    }
    // Eyeless, star-shaped crown cap.
    let cap = Sphere::new(0.9).mesh().ico(2).unwrap().scaled_by(Vec3::new(1.2, 0.6, 1.2)).translated_by(Vec3::new(0.0, 3.0, 0.0));
    add(b, cap, &f.bone);
    // Root-stubs below.
    for k in 0..5 {
        let a = k as f32 / 5.0 * std::f32::consts::TAU + 0.3;
        let dir = Vec3::new(a.cos(), 0.0, a.sin());
        let p = spline(&[Vec3::new(0.0, -2.6, 0.0), Vec3::new(0.0, -3.4, 0.0) + dir * 0.8, Vec3::new(0.0, -3.6, 0.0) + dir * 1.8], 4);
        let r = profile(&[Vec2::splat(0.5), Vec2::splat(0.25), Vec2::splat(0.05)], p.len());
        add(b, tube(&p, &r, 8), &f.bone);
    }
    root
}

/// The pilot's seat: a stepped pedestal, a vast backrest arc, and a long
/// ribbed instrument reaching up toward the star map. The pilot is grown
/// into it: a barrel torso fused to the backrest, an eyeless ridged head,
/// a hanging crown of limbs, and bone struts gripping the pedestal rim.
fn build_throne(b: &mut Builder, f: &Flesh, dark: &Handle<StandardMaterial>, wall: &Handle<StandardMaterial>) {
    let at = THRONE;
    let put = |b: &mut Builder, m: Mesh, mat: &Handle<StandardMaterial>| {
        b.mesh(m, mat, Transform::default());
    };
    for (k, r) in [14.0f32, 11.5, 9.0].into_iter().enumerate() {
        b.mesh(Cylinder::new(r, 1.6), dark, Transform::from_translation(at + Vec3::Y * (0.8 + k as f32 * 1.6)));
    }
    let deck_y = 4.8;
    // Ribbed backrest arc behind the pilot (the far side, -X).
    let arc = b.meshes.add(Torus { minor_radius: 1.6, major_radius: 12.0 }.mesh().major_resolution(48).build());
    for k in 0..7 {
        let x = -6.0 - k as f32 * 0.9;
        b.mesh_handle(arc.clone(), wall, Transform::from_translation(at + Vec3::new(x, deck_y, 0.0)).with_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)).with_scale(Vec3::new(1.0 + k as f32 * 0.05, 1.0, 1.3)));
    }
    // The instrument: a long ribbed barrel angled up and forward.
    let dir = Vec3::new(1.0, 0.75, 0.0).normalize();
    let base = at + Vec3::new(2.0, deck_y + 6.0, 0.0);
    let (mut path, mut radii) = (Vec::new(), Vec::new());
    for k in 0..=30 {
        let t = k as f32 / 30.0;
        path.push(base + dir * t * 26.0);
        radii.push(Vec2::splat((3.2 - t * 1.6) * (1.0 + 0.07 * (t * 60.0).sin())));
    }
    put(b, meshes::textured_tube(&path, &radii, 24, 3.0), dark);
    // The body, fused into the backrest.
    let torso_path = spline(&[at + Vec3::new(-6.0, deck_y + 2.0, 0.0), at + Vec3::new(-3.0, deck_y + 7.0, 0.0), at + Vec3::new(-2.5, deck_y + 13.0, 0.0), at + Vec3::new(-4.0, deck_y + 18.0, 0.0)], 8);
    let torso_r: Vec<Vec2> = profile(&[Vec2::splat(3.0), Vec2::splat(4.8), Vec2::splat(4.2), Vec2::splat(2.0)], torso_path.len())
        .iter()
        .enumerate()
        .map(|(i, r)| *r * (1.0 + 0.06 * (i as f32 * 2.1).sin()))
        .collect();
    put(b, meshes::textured_tube(&torso_path, &torso_r, 24, 2.0), &f.hide);
    // Exposed rib-cage struts curling over the torso.
    for k in 0..6 {
        let y = deck_y + 5.0 + k as f32 * 2.0;
        let ring = Torus { minor_radius: 0.35, major_radius: 5.0 - (k as f32 - 2.5).abs() * 0.4 }.mesh().build();
        b.mesh(ring, &f.bone, Transform::from_translation(at + Vec3::new(-3.0, y, 0.0)).with_scale(Vec3::new(1.0, 1.0, 1.1)));
    }
    // Head: an eyeless, ridged cone, tilted toward the instrument.
    let head_path = spline(&[at + Vec3::new(-4.0, deck_y + 17.0, 0.0), at + Vec3::new(-1.0, deck_y + 21.0, 0.0), at + Vec3::new(3.5, deck_y + 23.5, 0.0)], 6);
    let head_r = profile(&[Vec2::splat(2.2), Vec2::splat(1.6), Vec2::splat(0.2)], head_path.len());
    put(b, meshes::textured_tube(&head_path, &head_r, 20, 1.5), &f.bone);
    // A crown of limbs hanging over the pedestal and pooling on the floor.
    for k in 0..9 {
        let a = k as f32 / 9.0 * std::f32::consts::TAU;
        let d = Vec3::new(a.cos(), 0.0, a.sin());
        let len = 13.0 + hash3(k, 0, 0, 17) * 5.0;
        let ctrl = [
            at + Vec3::new(-2.5, deck_y + 15.0, 0.0) + d * 2.0,
            at + Vec3::new(-2.0, deck_y + 14.0, 0.0) + d * 6.0,
            at + Vec3::new(0.0, deck_y + 4.0, 0.0) + d * 10.5,
            at + Vec3::new(0.0, 0.6, 0.0) + d * len,
            at + Vec3::new(0.0, 0.4, 0.0) + d * (len + 4.0) + Vec3::new(0.0, 0.0, hash3(k, 1, 0, 17) * 4.0 - 2.0),
        ];
        let p = spline(&ctrl, 6);
        let r = profile(&[Vec2::splat(1.1), Vec2::splat(0.9), Vec2::splat(0.55), Vec2::splat(0.3), Vec2::splat(0.05)], p.len());
        put(b, tube(&p, &r, 12), &f.hide);
    }
    // Bone struts gripping the pedestal rim.
    for k in 0..3 {
        let a = (k as f32 - 1.0) * 0.9;
        let d = Vec3::new(a.cos(), 0.0, a.sin());
        let p = spline(&[at + Vec3::new(-3.0, deck_y + 8.0, 0.0), at + Vec3::new(0.0, deck_y + 9.0, 0.0) + d * 6.0, at + Vec3::new(0.0, deck_y + 0.5, 0.0) + d * 9.5], 6);
        let r = profile(&[Vec2::splat(0.8), Vec2::splat(0.5), Vec2::splat(0.35)], p.len());
        put(b, tube(&p, &r, 10), &f.bone);
    }
}
