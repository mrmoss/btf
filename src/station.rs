//! A big working orbital: a long spine, two counter-rotating habitat rings,
//! radiator wings, and a hangar in its nose you can dock in. Docked, you walk
//! out of your airlock through a glazed gangway into the station: concourse,
//! operations (whose helm moves the whole station, very slowly), crew
//! quarters, mess hall, medlab, hydroponics, research labs, engineering and
//! a cargo hold, all off one long main corridor.
//!
//! Station-local frame: the hangar mouth faces +Z. The walkable deck is a
//! child entity whose floor sits at station y = -6.

use bevy::{light::NotShadowCaster, prelude::*};

use crate::{
    docking::DockingPort,
    gear::Scannable,
    map::Poi,
    meshes,
    ship::{
        airlock, door, window, Blinker, Builder, Deck, HullClass, Mats, Pulse, Ship, Spin, Style, Thrusters, Vessel,
    },
    textures::{self, hash3},
};

pub struct StationPlugin;

impl Plugin for StationPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_station.after(crate::ship::spawn_ship)).add_systems(Update, far_deck);
    }
}

/// From more than a kilometre out, nothing inside the station shows (its
/// hull hides the concourse, the bazaar, the rooms and their thousands of
/// meshes), so its walkable deck isn't drawn. Never while you're aboard.
fn far_deck(
    time: Res<Time>,
    mut next: Local<f32>,
    cam: Query<&GlobalTransform, With<crate::player::PlayerCamera>>,
    mut deck: Query<(Entity, &GlobalTransform, &mut Visibility), With<StationDeck>>,
    player: Query<&ChildOf, With<crate::player::Player>>,
) {
    if time.elapsed_secs() < *next {
        return;
    }
    *next = time.elapsed_secs() + 0.3;
    let Some(c) = cam.iter().next().map(|g| g.translation()) else { return };
    let on = player.iter().next().map(|p| p.parent());
    for (e, gt, mut vis) in &mut deck {
        let far = on != Some(e) && gt.translation().distance(c) > 1000.0;
        vis.set_if_neq(if far { Visibility::Hidden } else { Visibility::Inherited });
    }
}

const DECK_ORIGIN: Vec3 = Vec3::new(0.0, -6.0, 0.0);
pub const STATION_POS: Vec3 = Vec3::new(-450.0, -120.0, -2600.0);

/// Huge mass, tiny thrusters: it moves, but you will be waiting a while.
const STATION_THRUST: Thrusters = Thrusters {
    main: 0.05,
    retro: 0.05,
    lateral: 0.02,
    vertical: 0.02,
    max_rate: Vec3::new(0.003, 0.003, 0.005),
    ang_accel: 0.0006,
};

#[derive(Component)]
pub struct Station;

#[derive(Component)]
pub struct StationDeck;

pub fn spawn_station(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mats: Res<Mats>,
) {
    let panel = textures::panel_textures(21);
    let albedo = images.add(panel.albedo);
    let normal = images.add(panel.normal);
    let tex = |materials: &mut Assets<StandardMaterial>, c: Color, metal: f32| {
        materials.add(StandardMaterial {
            base_color: c,
            base_color_texture: Some(albedo.clone()),
            normal_map_texture: Some(normal.clone()),
            metallic: metal,
            perceptual_roughness: 0.55,
            ..default()
        })
    };
    let hull = tex(&mut materials, Color::srgb(0.55, 0.54, 0.52), 0.3);
    let dark = tex(&mut materials, Color::srgb(0.2, 0.2, 0.22), 0.5);
    let rust = tex(&mut materials, Color::srgb(0.42, 0.33, 0.26), 0.3);
    let solar = materials.add(StandardMaterial {
        base_color: Color::srgb(0.05, 0.07, 0.14),
        metallic: 0.8,
        perceptual_roughness: 0.25,
        ..default()
    });
    let emissive = |materials: &mut Assets<StandardMaterial>, c: LinearRgba| {
        materials.add(StandardMaterial { base_color: Color::BLACK, emissive: c, ..default() })
    };
    let window_mat = emissive(&mut materials, LinearRgba::rgb(6.0, 4.0, 1.8));
    let red = emissive(&mut materials, LinearRgba::rgb(60.0, 2.0, 1.0));
    let white = emissive(&mut materials, LinearRgba::rgb(40.0, 40.0, 45.0));
    let amber = emissive(&mut materials, LinearRgba::rgb(12.0, 6.0, 1.2));

    let rot_z = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
    let station = commands
        .spawn((
            Name::new("Station"),
            Station,
            Vessel {
                name: "ORBITAL STATION",
                chase: Vec3::new(0.0, 900.0, 2600.0),
                bounds: (Vec3::splat(-900.0), Vec3::splat(900.0)),
            },
            Ship::at_rest(),
            STATION_THRUST,
            Poi::new("STATION", Color::srgb(1.0, 0.7, 0.25)),
            Transform::from_translation(STATION_POS),
            Visibility::default(),
            DockingPort {
                fixed: None,
                landing: false,
                entry: Some((Vec3::new(2.0, DECK_ORIGIN.y, 245.8), Vec3::X)),
                zone: (Vec3::new(-14.0, -14.0, 160.0), Vec3::new(22.0, 14.0, 380.0)),
                max_speed: 12.0,
                accepts: vec![HullClass::Freighter, HullClass::Fighter],
                occupant: None,
                extra: 0.0,
            },
        ))
        .id();
    let spawn = |commands: &mut Commands, mesh: Handle<Mesh>, mat: &Handle<StandardMaterial>, t: Transform| {
        commands.spawn((Mesh3d(mesh), MeshMaterial3d(mat.clone()), t, ChildOf(station))).id()
    };

    // --- Spine -------------------------------------------------------------
    let mut aft = Cylinder::new(60.0, 850.0).mesh().resolution(32).build();
    meshes::reproject_uvs(&mut aft, Vec3::ZERO, 40.0);
    spawn(&mut commands, meshes.add(aft), &hull, Transform::from_xyz(0.0, 0.0, -275.0).with_rotation(rot_z));
    let mut tube = Extrusion::new(Annulus::new(52.0, 60.0), 170.0).mesh().resolution(40).build();
    meshes::reproject_uvs(&mut tube, Vec3::ZERO, 40.0);
    spawn(&mut commands, meshes.add(tube), &hull, Transform::from_xyz(0.0, 0.0, 235.0));
    for (z, r, l, mat) in [
        (-690.0, 90.0, 60.0, &dark),
        (-520.0, 72.0, 30.0, &rust),
        (-300.0, 68.0, 24.0, &dark),
        (40.0, 75.0, 40.0, &rust),
        (130.0, 66.0, 16.0, &dark),
    ] {
        let mesh = Cylinder::new(r, l).mesh().resolution(32).build();
        spawn(&mut commands, meshes.add(mesh), mat, Transform::from_xyz(0.0, 0.0, z).with_rotation(rot_z));
    }
    let collar = Extrusion::new(Annulus::new(59.0, 68.0), 30.0).mesh().resolution(40).build();
    spawn(&mut commands, meshes.add(collar), &dark, Transform::from_xyz(0.0, 0.0, 300.0));
    // Lit windows in strips down the spine.
    let strip = meshes.add(Cuboid::new(1.2, 0.8, 6.0));
    for i in 0..360 {
        if hash3(i, 4, 0, 8) < 0.3 {
            continue;
        }
        let a = (i % 24) as f32 / 24.0 * std::f32::consts::TAU;
        let z = -650.0 + (i / 24) as f32 * 52.0;
        commands.spawn((
            Mesh3d(strip.clone()),
            MeshMaterial3d(window_mat.clone()),
            Transform::from_xyz(a.cos() * 60.3, a.sin() * 60.3, z).with_rotation(Quat::from_rotation_z(a)),
            NotShadowCaster,
            ChildOf(station),
        ));
    }
    // Hangar mouth: amber guide ring and beacons.
    let mouth = Torus { minor_radius: 1.0, major_radius: 56.0 }.mesh().major_resolution(80).build();
    let e = spawn(&mut commands, meshes.add(mouth), &amber, Transform::from_xyz(0.0, 0.0, 321.0).with_rotation(rot_z));
    commands.entity(e).insert(NotShadowCaster);
    let beacon = meshes.add(Sphere::new(2.0).mesh().uv(8, 6));
    for i in 0..16 {
        let a = i as f32 / 16.0 * std::f32::consts::TAU;
        let mat = if i % 2 == 0 { &red } else { &white };
        let e = spawn(&mut commands, beacon.clone(), mat, Transform::from_xyz(a.cos() * 66.0, a.sin() * 66.0, 316.0));
        commands.entity(e).insert((NotShadowCaster, Blinker { period: 2.4, phase: i as f32 * 0.15, duty: 0.25 }));
    }

    // --- Radiators, solar arrays, antennae -----------------------------------
    for s in [-1.0f32, 1.0] {
        spawn(&mut commands, meshes.add(Cuboid::new(12.0, 12.0, 120.0)), &dark, Transform::from_xyz(s * 100.0, 0.0, -600.0));
        for k in 0..4 {
            spawn(
                &mut commands,
                meshes.add(Cuboid::new(200.0, 3.0, 90.0)),
                &solar,
                Transform::from_xyz(s * (210.0 + k as f32 * 205.0), 0.0, -600.0),
            );
        }
        spawn(&mut commands, meshes.add(Cuboid::new(820.0, 5.0, 5.0)), &dark, Transform::from_xyz(s * 500.0, 0.0, -600.0));
        let e = spawn(&mut commands, beacon.clone(), &red, Transform::from_xyz(s * 915.0, 0.0, -600.0));
        commands.entity(e).insert((NotShadowCaster, Blinker { period: 3.0, phase: 0.0, duty: 0.12 }));
        // Heat radiator fins, vertical.
        for k in 0..3 {
            spawn(
                &mut commands,
                meshes.add(Cuboid::new(2.0, 160.0, 50.0)),
                &rust,
                Transform::from_xyz(s * 30.0, s * 140.0, -420.0 + k as f32 * 70.0),
            );
        }
    }
    for (x, y, z, r) in [(0.0, 75.0, -100.0, 22.0), (-70.0, -50.0, 80.0, 14.0)] {
        let pivot = Transform::from_xyz(x, y, z).looking_to(Vec3::new(x, y, 0.0).normalize_or(Vec3::Y), Vec3::Z);
        spawn(&mut commands, meshes.add(Cylinder::new(3.0, 30.0)), &dark, pivot.with_translation(Vec3::new(x, y, z) * 0.85));
        let dish = Sphere::new(r).mesh().uv(24, 12);
        spawn(&mut commands, meshes.add(dish), &hull, pivot.with_scale(Vec3::new(1.0, 1.0, 0.25)));
    }

    // --- Habitat drums: two counter-rotating rings ---------------------------
    let ring_r = 470.0;
    for (z, spin) in [(-150.0, 0.035), (-430.0, -0.035)] {
        let drum = commands
            .spawn((Transform::from_xyz(0.0, 0.0, z).with_rotation(rot_z), Visibility::default(), Spin(Vec3::Y * spin), ChildOf(station)))
            .id();
        let mut ring = Torus { minor_radius: 40.0, major_radius: ring_r }.mesh().major_resolution(128).minor_resolution(18).build();
        meshes::reproject_uvs(&mut ring, Vec3::ZERO, 50.0);
        commands.spawn((Mesh3d(meshes.add(ring)), MeshMaterial3d(hull.clone()), Transform::default(), ChildOf(drum)));
        for y in [-28.0, 28.0] {
            let mesh = Torus { minor_radius: 11.0, major_radius: ring_r }.mesh().major_resolution(128).minor_resolution(8).build();
            commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(dark.clone()), Transform::from_xyz(0.0, y, 0.0), ChildOf(drum)));
        }
        for i in 0..8 {
            let a = i as f32 / 8.0 * std::f32::consts::TAU;
            let mid = (ring_r + 60.0) * 0.5;
            commands.spawn((
                Mesh3d(meshes.add(Cylinder::new(10.0, ring_r - 60.0).mesh().resolution(12).build())),
                MeshMaterial3d(dark.clone()),
                Transform::from_xyz(a.cos() * mid, 0.0, a.sin() * mid)
                    .with_rotation(Quat::from_rotation_y(-a) * Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)),
                ChildOf(drum),
            ));
        }
        let win_mesh = meshes.add(Cuboid::new(4.0, 2.2, 0.8));
        for i in 0..1400 {
            if hash3(i, 3, z as i32, 77) < 0.35 {
                continue;
            }
            let a = i as f32 / 1400.0 * std::f32::consts::TAU;
            let phi = ((i % 7) as f32 - 3.0) * 0.28 + (hash3(i, 1, 0, 5) - 0.5) * 0.06;
            let rr = ring_r + phi.cos() * 40.5;
            let pos = Vec3::new(a.cos() * rr, phi.sin() * 40.5, a.sin() * rr);
            let n = Vec3::new(a.cos() * phi.cos(), phi.sin(), a.sin() * phi.cos());
            commands.spawn((
                Mesh3d(win_mesh.clone()),
                MeshMaterial3d(window_mat.clone()),
                Transform::from_translation(pos).looking_to(n, Vec3::Y),
                NotShadowCaster,
                ChildOf(drum),
            ));
        }
    }

    // --- Collision -----------------------------------------------------------
    {
        use crate::physics::{Collider, Shape};
        let col = |commands: &mut Commands, at: Vec3, rot: Quat, shape: Shape| {
            commands.spawn((Transform::from_translation(at).with_rotation(rot), Collider { shape, owner: station }, ChildOf(station)));
        };
        col(&mut commands, Vec3::new(0.0, 0.0, -275.0), Quat::IDENTITY, Shape::Tube { inner: 0.0, outer: 61.0, half_len: 425.0 });
        col(&mut commands, Vec3::new(0.0, 0.0, 235.0), Quat::IDENTITY, Shape::Tube { inner: 52.0, outer: 61.0, half_len: 85.0 });
        for (z, r, l) in [(-690.0, 90.0, 60.0), (-520.0, 72.0, 30.0), (-300.0, 68.0, 24.0), (40.0, 75.0, 40.0), (130.0, 66.0, 16.0)] {
            col(&mut commands, Vec3::new(0.0, 0.0, z), Quat::IDENTITY, Shape::Tube { inner: 0.0, outer: r, half_len: l * 0.5 });
        }
        for z in [-150.0, -430.0] {
            col(&mut commands, Vec3::new(0.0, 0.0, z), rot_z, Shape::Torus { major: 470.0, minor: 42.0 });
        }
        for s in [-1.0f32, 1.0] {
            col(&mut commands, Vec3::new(s * 515.0, 0.0, -600.0), Quat::IDENTITY, Shape::Box(Vec3::new(410.0, 3.0, 45.0)));
            for k in 0..3 {
                col(&mut commands, Vec3::new(s * 30.0, s * 140.0, -420.0 + k as f32 * 70.0), Quat::IDENTITY, Shape::Box(Vec3::new(1.0, 80.0, 25.0)));
            }
        }
        // Hangar walls, floor and ceiling.
        for (c, h) in [
            (Vec3::new(4.0, -14.25, 239.0), Vec3::new(18.0, 0.5, 79.0)),
            (Vec3::new(4.0, 14.25, 239.0), Vec3::new(18.0, 0.5, 79.0)),
            (Vec3::new(22.25, 0.0, 239.0), Vec3::new(0.5, 14.0, 79.0)),
            (Vec3::new(-14.25, 0.0, 239.0), Vec3::new(0.5, 14.0, 79.0)),
            (Vec3::new(4.0, 0.0, 159.75), Vec3::new(18.0, 14.0, 0.5)),
        ] {
            col(&mut commands, c, Quat::IDENTITY, Shape::Box(h));
        }
    }

    // --- Hangar (inside the forward tube) -----------------------------------
    let hangar_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.38, 0.38, 0.4),
        base_color_texture: Some(mats.panel_albedo.clone()),
        normal_map_texture: Some(mats.panel_normal.clone()),
        metallic: 0.4,
        perceptual_roughness: 0.6,
        ..default()
    });
    let hbox = |commands: &mut Commands, meshes: &mut Assets<Mesh>, min: Vec3, max: Vec3, mat: &Handle<StandardMaterial>| {
        let mesh = meshes.add(meshes::tiled_box(max - min, (min + max) * 0.5, 6.0));
        commands
            .spawn((Mesh3d(mesh), MeshMaterial3d(mat.clone()), Transform::from_translation((min + max) * 0.5), ChildOf(station)))
            .id()
    };
    let (x0, x1, y0, y1, z0, z1) = (-14.0, 22.0, -14.0, 14.0, 160.0, 318.0);
    hbox(&mut commands, &mut meshes, Vec3::new(x0, y0 - 0.5, z0), Vec3::new(x1, y0, z1), &hangar_mat);
    hbox(&mut commands, &mut meshes, Vec3::new(x0, y1, z0), Vec3::new(x1, y1 + 0.5, z1), &hangar_mat);
    hbox(&mut commands, &mut meshes, Vec3::new(x1, y0, z0), Vec3::new(x1 + 0.5, y1, z1), &hangar_mat);
    hbox(&mut commands, &mut meshes, Vec3::new(x0, y0, z0 - 0.5), Vec3::new(x1, y1, z0), &hangar_mat);
    let (gz0, gz1, gy0, gy1) = (244.6, 247.0, -6.2, -3.0);
    let wx = (x0 - 0.5, x0);
    hbox(&mut commands, &mut meshes, Vec3::new(wx.0, y0, z0), Vec3::new(wx.1, y1, gz0), &hangar_mat);
    hbox(&mut commands, &mut meshes, Vec3::new(wx.0, y0, gz1), Vec3::new(wx.1, y1, z1), &hangar_mat);
    hbox(&mut commands, &mut meshes, Vec3::new(wx.0, y0, gz0), Vec3::new(wx.1, gy0, gz1), &hangar_mat);
    hbox(&mut commands, &mut meshes, Vec3::new(wx.0, gy1, gz0), Vec3::new(wx.1, y1, gz1), &hangar_mat);
    for i in 0..10 {
        let z = 175.0 + i as f32 * 15.0;
        for x in [-8.0, 20.0] {
            let e = hbox(&mut commands, &mut meshes, Vec3::new(x - 0.4, y0, z - 1.5), Vec3::new(x + 0.4, y0 + 0.05, z + 1.5), &amber);
            commands.entity(e).insert(NotShadowCaster);
        }
    }
    for (i, z) in [185.0, 225.0, 265.0, 300.0].into_iter().enumerate() {
        for x in [-6.0, 16.0] {
            commands.spawn((
                PointLight {
                    color: Color::srgb(1.0, 0.85, 0.65),
                    intensity: 6.0e6,
                    range: 60.0,
                    radius: 1.0,
                    shadows_enabled: i == 2 && x > 0.0,
                    ..default()
                },
                Transform::from_xyz(x, y1 - 1.5, z),
                ChildOf(station),
            ));
            hbox(&mut commands, &mut meshes, Vec3::new(x - 1.5, y1 - 0.4, z - 0.6), Vec3::new(x + 1.5, y1, z + 0.6), &white);
        }
    }
    for z in [243.0, 257.0] {
        hbox(&mut commands, &mut meshes, Vec3::new(5.0, -2.25, z - 0.8), Vec3::new(7.0, y1, z + 0.8), &dark);
        hbox(&mut commands, &mut meshes, Vec3::new(3.5, -2.6, z - 1.2), Vec3::new(8.5, -2.2, z + 1.2), &dark);
    }

    // --- Walkable deck --------------------------------------------------------
    let deck_e = commands
        .spawn((Name::new("Station deck"), StationDeck, Transform::from_translation(DECK_ORIGIN), Visibility::default(), ChildOf(station)))
        .id();
    let tank_mat = materials.add(StandardMaterial {
        base_color: Color::srgba(0.2, 0.6, 0.4, 0.35),
        emissive: LinearRgba::rgb(0.3, 1.6, 0.8),
        alpha_mode: AlphaMode::Blend,
        ..default()
    });
    let core_color = LinearRgba::rgb(0.6, 2.0, 4.0);
    let core_mat = materials.add(StandardMaterial { base_color: Color::BLACK, emissive: core_color, ..default() });
    let plant_mat = materials.add(StandardMaterial { base_color: Color::srgb(0.18, 0.4, 0.12), perceptual_roughness: 0.8, ..default() });
    let soil_mat = materials.add(StandardMaterial { base_color: Color::srgb(0.12, 0.08, 0.05), perceptual_roughness: 1.0, ..default() });
    let grow_mat = materials.add(StandardMaterial { base_color: Color::BLACK, emissive: LinearRgba::rgb(5.0, 4.6, 3.2), ..default() });
    let extra = Extra { tank_mat, core_mat, core_color, plant_mat, soil_mat, grow_mat };

    let mut b = Builder {
        c: &mut commands,
        meshes: &mut meshes,
        parent: deck_e,
        deck: Deck::default(),
        height: 2.8,
        style: Style::from(&mats),
    };
    build_deck(&mut b, &mats, &extra);
    let deck = std::mem::take(&mut b.deck);
    commands.entity(deck_e).insert(deck);
}

struct Extra {
    tank_mat: Handle<StandardMaterial>,
    core_mat: Handle<StandardMaterial>,
    core_color: LinearRgba,
    plant_mat: Handle<StandardMaterial>,
    soil_mat: Handle<StandardMaterial>,
    grow_mat: Handle<StandardMaterial>,
}

fn scannable(b: &mut Builder, e: Entity, title: &str, body: &str, radius: f32) {
    b.c.entity(e).insert(Scannable::new(title, body, radius));
}

/// Deck-local layout (floor at y = 0). Main corridor runs x[-19, -15],
/// z[92, 232]; rooms hang off both sides.
fn build_deck(b: &mut Builder, m: &Mats, x: &Extra) {
    let warm = Color::srgb(1.0, 0.8, 0.6);

    // --- Gangway across the hangar ------------------------------------------
    b.height = 2.8;
    b.room(-14.0, 1.6, 244.8, 246.8, m);
    let windows = [window(-12.5, -7.5, 0.8, 2.4), window(-6.5, -1.0, 0.8, 2.4)];
    b.wall_x(244.8, -14.0, 1.6, &windows, m);
    b.wall_x(246.8, -14.0, 1.6, &windows, m);
    b.wall_z(1.6, 244.8, 246.8, &[airlock(245.2, 246.4, 1.0)], m);
    // The docking collar a ship in the hangar mates with.
    let lock = b.deck.airlocks.len() - 1;
    b.collar(lock, 0.4, m);
    b.light_strip(-6.0, 245.4, 246.2, m);
    b.point_light(Vec3::new(-6.0, 2.4, 245.8), warm, 37500.0, 8.0, false);

    // --- Concourse -----------------------------------------------------------
    b.height = 4.0;
    b.room(-32.0, -14.0, 232.0, 260.0, m);
    b.wall_z(-14.0, 232.0, 260.0, &[door(245.2, 246.4)], m);
    b.wall_x(260.0, -32.0, -14.0, &[], m);
    b.wall_z(-32.0, 232.0, 260.0, &[door(256.4, 257.6)], m);
    b.wall_x(232.0, -32.0, -14.0, &[door(-26.6, -25.4), door(-17.6, -16.4)], m);
    for xx in [-27.0, -19.0] {
        b.light_strip(xx, 234.0, 258.0, m);
    }
    for z in [238.0, 252.0] {
        b.point_light(Vec3::new(-23.0, 3.6, z), warm, 137500.0, 16.0, false);
    }
    for (px, pz) in [(-27.0, 240.0), (-19.0, 240.0), (-27.0, 252.0), (-19.0, 252.0)] {
        b.solid(Vec3::new(px - 0.35, 0.0, pz - 0.35), Vec3::new(px + 0.35, 4.0, pz + 0.35), &m.wall_dark, 1.5);
    }
    for z in [243.0, 249.0] {
        b.solid(Vec3::new(-24.5, 0.42, z - 0.3), Vec3::new(-21.5, 0.48, z + 0.3), &m.trim, 1.0);
        for bx in [-24.0, -22.0] {
            b.boxed(Vec3::new(bx - 0.1, 0.0, z - 0.1), Vec3::new(bx + 0.1, 0.42, z + 0.1), &m.trim, 1.0);
        }
    }
    let kiosks = ["ARMS DEALER", "OUTFITTER", "COMMODITIES", "SHIPWRIGHT"];
    for (i, z) in [236.0, 242.0, 248.0, 254.0].into_iter().enumerate() {
        b.solid(Vec3::new(-31.9, 0.0, z - 1.2), Vec3::new(-30.8, 1.05, z + 1.2), &m.wall_dark, 1.0);
        let mat = if i % 2 == 0 { &m.amber_screen } else { &m.green_screen };
        let e = b.mesh(Cuboid::new(0.015, 1.0, 2.0), mat, Transform::from_xyz(-31.85, 1.75, z));
        scannable(b, e, kiosks[i], "Vendor terminal. Closed for now. Trade comes later.", 1.4);
        b.boxed(Vec3::new(-31.9, 2.35, z - 1.2), Vec3::new(-31.3, 2.45, z + 1.2), &m.hazard, 1.0);
    }

    // --- Operations ------------------------------------------------------------
    b.height = 3.2;
    b.room(-32.0, -20.0, 220.0, 232.0, m);
    b.wall_x(220.0, -32.0, -20.0, &[], m);
    b.wall_z(-32.0, 220.0, 232.0, &[], m);
    b.wall_z(-20.0, 220.0, 232.0, &[], m);
    b.light_strip(-26.0, 221.0, 231.0, m);
    b.point_light(Vec3::new(-26.0, 2.9, 226.0), Color::srgb(0.9, 0.75, 0.6), 62500.0, 10.0, false);
    let e = b.mesh(Cuboid::new(6.0, 1.9, 0.015), &m.green_screen, Transform::from_xyz(-26.0, 1.7, 220.12));
    scannable(b, e, "STATION STATUS", "Spin nominal. Reactor 2 at 61%. Two berths of forty in use.", 3.0);
    b.solid(Vec3::new(-28.0, 0.0, 221.2), Vec3::new(-24.0, 0.85, 222.0), &m.wall_dark, 1.5);
    let tilt = Quat::from_rotation_x(0.6);
    b.mesh(Cuboid::new(4.0, 0.06, 0.7), &m.trim, Transform::from_xyz(-26.0, 0.95, 222.0).with_rotation(tilt));
    let face = tilt * Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2);
    let up = tilt * Vec3::Y;
    for (sx, mat) in [(-27.2, &m.amber_screen), (-24.8, &m.amber_screen), (-26.0, &m.green_screen)] {
        b.screen(Vec3::new(sx, 0.95, 222.0) + up * 0.035, Vec2::new(1.0, 0.5), mat, face);
    }
    let chair = Vec3::new(-26.0, 0.0, 223.6);
    b.deck.chairs.push(chair);
    b.deck.circles.push((Vec2::new(chair.x, chair.z), 0.45));
    b.mesh(Cylinder::new(0.12, 0.45), &m.trim, Transform::from_translation(chair + Vec3::Y * 0.225));
    b.mesh(Cuboid::new(0.62, 0.14, 0.6), &m.fabric, Transform::from_translation(chair + Vec3::Y * 0.52));
    b.mesh(Cuboid::new(0.62, 1.1, 0.14), &m.fabric, Transform::from_translation(chair + Vec3::new(0.0, 1.05, 0.3)));
    for sx in [-31.2, -20.8] {
        b.solid(Vec3::new(sx - 0.5, 0.0, 224.0), Vec3::new(sx + 0.5, 1.0, 230.0), &m.wall_dark, 1.0);
    }

    // --- Main corridor -------------------------------------------------------
    b.height = 3.2;
    b.room(-19.0, -15.0, 92.0, 232.0, m);
    // West wall: quarters, mess, medlab, hydroponics. Built tall enough for
    // the tallest room beside it; the corridor ceiling hides the rest.
    b.height = 5.0;
    let mut west = vec![door(156.0, 157.2), door(126.0, 127.2), door(102.0, 103.2)];
    for i in 0..6 {
        let z = 178.0 + i as f32 * 7.0 + 3.0;
        west.push(door(z, z + 1.2));
    }
    b.wall_z(-19.0, 92.0, 232.0, &west, m);
    b.height = 8.0;
    b.wall_z(-15.0, 92.0, 232.0, &[door(136.0, 137.2), door(102.0, 103.2)], m);
    b.height = 3.2;
    b.wall_x(92.0, -19.0, -15.0, &[], m);
    for z in (96..230).step_by(12) {
        b.light_strip(-17.0, z as f32, z as f32 + 6.0, m);
        b.point_light(Vec3::new(-17.0, 2.9, z as f32 + 3.0), warm, 22500.0, 8.0, false);
    }
    // Floor guide strips and a few signs of life.
    for z in (94..230).step_by(4) {
        let e = b.boxed(Vec3::new(-18.85, 0.0, z as f32), Vec3::new(-18.75, 0.02, z as f32 + 1.5), &m.amber_screen, 1.0);
        b.c.entity(e).insert(NotShadowCaster);
    }

    // --- Crew quarters ---------------------------------------------------------
    b.height = 2.8;
    for i in 0..6 {
        let z0 = 178.0 + i as f32 * 7.0;
        let z1 = z0 + 7.0;
        b.room(-27.0, -19.0, z0, z1, m);
        b.wall_x(z0, -27.0, -19.0, &[], m);
        b.wall_x(z1, -27.0, -19.0, &[], m);
        b.wall_z(-27.0, z0, z1, &[], m);
        b.light_strip(-23.0, z0 + 1.5, z1 - 1.5, m);
        b.point_light(Vec3::new(-23.0, 2.5, z0 + 3.5), Color::srgb(1.0, 0.78, 0.55), 20000.0, 6.0, false);
        // Bunk, desk with terminal, locker, footlocker.
        b.solid(Vec3::new(-26.9, 0.0, z0 + 0.15), Vec3::new(-24.9, 0.5, z0 + 1.15), &m.trim, 1.0);
        b.boxed(Vec3::new(-26.85, 0.5, z0 + 0.2), Vec3::new(-24.95, 0.65, z0 + 1.1), &m.fabric, 1.0);
        b.solid(Vec3::new(-26.9, 0.72, z1 - 1.0), Vec3::new(-25.3, 0.78, z1 - 0.2), &m.wall_dark, 1.0);
        b.screen(Vec3::new(-26.88, 1.25, z1 - 0.6), Vec2::new(0.6, 0.4), &m.amber_screen, Quat::from_rotation_y(std::f32::consts::FRAC_PI_2));
        b.solid(Vec3::new(-20.0, 0.0, z1 - 0.8), Vec3::new(-19.2, 2.0, z1 - 0.15), &m.wall_dark, 1.0);
        b.crates(Vec3::new(-24.6, 0.0, z0 + 0.2), Vec3::new(-23.8, 0.45, z0 + 0.8), &m, true);
    }

    // --- Mess hall ---------------------------------------------------------------
    b.height = 4.5;
    b.room(-45.0, -19.0, 140.0, 176.0, m);
    b.wall_x(140.0, -45.0, -19.0, &[], m);
    b.wall_x(176.0, -45.0, -19.0, &[], m);
    b.wall_z(-45.0, 140.0, 176.0, &[], m);
    for xx in [-38.0, -26.0] {
        b.light_strip(xx, 143.0, 173.0, m);
    }
    for z in [147.0, 163.0] {
        b.point_light(Vec3::new(-32.0, 4.0, z), Color::srgb(1.0, 0.75, 0.5), 150000.0, 18.0, false);
    }
    // Bar counter with stools and a back shelf.
    b.solid(Vec3::new(-44.0, 0.0, 145.0), Vec3::new(-42.6, 1.1, 170.0), &m.wall_dark, 1.0);
    b.boxed(Vec3::new(-44.1, 1.1, 144.9), Vec3::new(-42.4, 1.16, 170.1), &m.trim, 1.0);
    b.boxed(Vec3::new(-44.95, 1.4, 146.0), Vec3::new(-44.6, 1.45, 169.0), &m.trim, 1.0);
    for z in (147..169).step_by(3) {
        b.mesh(Cylinder::new(0.2, 0.75), &m.fabric, Transform::from_xyz(-41.8, 0.375, z as f32));
        b.mesh(Cylinder::new(0.15, 0.25), &x.tank_mat, Transform::from_xyz(-44.8, 1.58, z as f32 + 0.5));
    }
    // Tables.
    for (tx, tz) in [(-34.0, 146.0), (-34.0, 154.0), (-34.0, 162.0), (-34.0, 170.0), (-26.0, 146.0), (-26.0, 154.0), (-26.0, 162.0), (-26.0, 170.0)] {
        b.solid(Vec3::new(tx - 1.2, 0.72, tz - 0.8), Vec3::new(tx + 1.2, 0.78, tz + 0.8), &m.wall_dark, 1.0);
        b.boxed(Vec3::new(tx - 0.1, 0.0, tz - 0.1), Vec3::new(tx + 0.1, 0.72, tz + 0.1), &m.trim, 1.0);
        for dz in [-1.3, 1.3] {
            b.solid(Vec3::new(tx - 1.1, 0.42, tz + dz - 0.22), Vec3::new(tx + 1.1, 0.48, tz + dz + 0.22), &m.trim, 1.0);
        }
    }
    let e = b.mesh(Cuboid::new(0.015, 1.5, 4.0), &m.amber_screen, Transform::from_xyz(-19.2, 2.4, 160.0));
    scannable(b, e, "MESS BOARD", "Shift rota. Someone has written 'NO MORE PROTEIN PASTE' across week 12.", 2.0);

    // --- Medlab ------------------------------------------------------------------
    b.height = 3.4;
    b.room(-40.0, -19.0, 116.0, 138.0, m);
    b.wall_x(116.0, -40.0, -19.0, &[], m);
    b.wall_x(138.0, -40.0, -19.0, &[], m);
    b.wall_z(-40.0, 116.0, 138.0, &[], m);
    b.light_strip(-29.5, 118.0, 136.0, m);
    b.point_light(Vec3::new(-29.5, 3.0, 127.0), Color::srgb(0.85, 0.95, 1.0), 112500.0, 16.0, false);
    for (i, z) in [119.0, 123.5, 128.0, 132.5].into_iter().enumerate() {
        b.solid(Vec3::new(-39.0, 0.0, z), Vec3::new(-36.8, 0.8, z + 1.0), &m.wall_dark, 1.0);
        b.boxed(Vec3::new(-38.95, 0.8, z + 0.05), Vec3::new(-36.85, 0.9, z + 0.95), &m.fabric, 1.0);
        let e = b.mesh(Cuboid::new(0.015, 0.5, 0.8), &m.green_screen, Transform::from_xyz(-39.9, 1.6, z + 0.5));
        scannable(b, e, "BIOMONITOR", if i == 1 { "Patient record: dock worker, crush injury. Discharged." } else { "Bed empty. Sheets sterile." }, 1.0);
    }
    // Specimen tanks.
    for (i, z) in [120.0, 124.0, 128.0, 132.0].into_iter().enumerate() {
        let e = b.mesh(Cylinder::new(0.45, 2.2), &x.tank_mat, Transform::from_xyz(-21.0, 1.1, z));
        b.deck.circles.push((Vec2::new(-21.0, z), 0.5));
        b.mesh(Cylinder::new(0.55, 0.2), &m.trim, Transform::from_xyz(-21.0, 0.1, z));
        b.mesh(Cylinder::new(0.55, 0.2), &m.trim, Transform::from_xyz(-21.0, 2.3, z));
        let body = [
            "Tissue culture. Regenerating liver lobe, human.",
            "Microbial bloom recovered from asteroid core sample. Not terrestrial.",
            "Empty. Label scratched off.",
            "Preserved cephalopod-like organism. Origin: Gate Beta survey.",
        ][i];
        scannable(b, e, "SPECIMEN TANK", body, 1.0);
    }
    b.solid(Vec3::new(-31.0, 0.0, 125.0), Vec3::new(-28.0, 0.9, 129.0), &m.wall_dark, 1.0);
    b.screen(Vec3::new(-29.5, 0.92, 127.0), Vec2::new(2.6, 3.4), &m.green_screen, Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2));

    // --- Hydroponics -----------------------------------------------------------
    b.height = 5.0;
    b.room(-40.0, -19.0, 92.0, 114.0, m);
    b.wall_x(92.0, -40.0, -19.0, &[], m);
    b.wall_x(114.0, -40.0, -19.0, &[], m);
    b.wall_z(-40.0, 92.0, 114.0, &[], m);
    for row in 0..4 {
        let xx = -37.0 + row as f32 * 4.5;
        b.solid(Vec3::new(xx - 0.8, 0.0, 95.0), Vec3::new(xx + 0.8, 0.7, 111.0), &x.soil_mat, 1.0);
        let e = b.boxed(Vec3::new(xx - 0.3, 4.2, 95.0), Vec3::new(xx + 0.3, 4.3, 111.0), &x.grow_mat, 1.0);
        b.c.entity(e).insert(NotShadowCaster);
        for k in 0..16 {
            let h = hash3(row, k, 0, 3);
            let size = 0.25 + h * 0.25;
            b.mesh(
                Sphere::new(size).mesh().ico(1).unwrap(),
                &x.plant_mat,
                Transform::from_xyz(xx + (h - 0.5) * 0.8, 0.7 + size * 0.6, 95.5 + k as f32 * 1.0).with_scale(Vec3::new(1.0, 1.4, 1.0)),
            );
        }
        b.point_light(Vec3::new(xx, 4.0, 103.0), Color::srgb(1.0, 0.95, 0.8), 75000.0, 10.0, false);
    }

    // --- Engineering -------------------------------------------------------------
    b.height = 8.0;
    b.room(-15.0, 30.0, 114.0, 158.0, m);
    // Shared with the labs and cargo hold below.
    b.wall_x(114.0, -15.0, 30.0, &[door(-1.0, 0.2), door(18.0, 19.2)], m);
    b.wall_x(158.0, -15.0, 30.0, &[], m);
    b.wall_z(30.0, 114.0, 158.0, &[], m);
    for (cx, cz) in [(2.0, 130.0), (16.0, 130.0), (2.0, 146.0), (16.0, 146.0)] {
        let base = Vec3::new(cx, 0.0, cz);
        b.deck.circles.push((Vec2::new(cx, cz), 2.6));
        let e = b.mesh(Cylinder::new(1.4, 8.0), &x.core_mat, Transform::from_translation(base + Vec3::Y * 4.0));
        b.c.entity(e).insert((NotShadowCaster, Pulse { material: x.core_mat.clone(), color: x.core_color, speed: 1.4, min: 0.6, max: 1.1 }));
        scannable(b, e, "FUSION TORUS", "Deuterium-helium-3 reactor column. Output 1.2 GW. Containment stable.", 2.6);
        for k in 0..6 {
            b.mesh(Torus::new(1.6, 2.4), &m.trim, Transform::from_translation(base + Vec3::Y * (0.4 + k as f32 * 1.45)));
        }
        for k in 0..8 {
            let a = k as f32 / 8.0 * std::f32::consts::TAU;
            b.mesh(Cylinder::new(0.08, 8.0), &m.trim, Transform::from_translation(base + Vec3::new(a.cos() * 2.1, 4.0, a.sin() * 2.1)));
        }
        b.point_light(base + Vec3::Y * 4.0, Color::srgb(0.5, 0.75, 1.0), 300000.0, 18.0, false);
    }
    // Big pipes along the ceiling and walls.
    for (py, pz) in [(7.0, 120.0), (6.4, 154.0), (7.2, 138.0)] {
        b.mesh(Cylinder::new(0.4, 45.0), &m.trim, Transform::from_xyz(7.5, py, pz).with_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)));
    }
    for k in 0..6 {
        b.mesh(Cylinder::new(0.25, 8.0), &m.wall_dark, Transform::from_xyz(29.4, 4.0, 120.0 + k as f32 * 7.0));
    }
    // Control gallery along the west wall.
    b.solid(Vec3::new(-14.0, 0.0, 118.0), Vec3::new(-12.6, 1.0, 134.0), &m.wall_dark, 1.0);
    for z in [120.0, 124.0, 128.0, 132.0] {
        b.screen(Vec3::new(-12.58, 1.4, z), Vec2::new(1.4, 0.7), if z as i32 % 8 == 0 { &m.green_screen } else { &m.amber_screen }, Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2));
    }
    b.boxed(Vec3::new(-6.0, 0.0, 117.0), Vec3::new(24.0, 0.02, 117.4), &m.hazard, 1.0);
    for z in [124.0, 138.0, 152.0] {
        b.point_light(Vec3::new(-8.0, 7.5, z), Color::srgb(1.0, 0.75, 0.5), 125000.0, 16.0, false);
    }

    // --- Research labs ------------------------------------------------------------
    b.height = 3.4;
    b.room(-15.0, 12.0, 92.0, 114.0, m);
    b.wall_x(92.0, -15.0, 12.0, &[], m);
    b.wall_z(12.0, 92.0, 114.0, &[door(102.0, 103.2)], m);
    b.light_strip(-6.0, 94.0, 112.0, m);
    b.light_strip(4.0, 94.0, 112.0, m);
    b.point_light(Vec3::new(-1.0, 3.0, 103.0), Color::srgb(0.85, 0.92, 1.0), 112500.0, 16.0, false);
    for (bx, bz) in [(-9.0, 96.0), (-9.0, 102.0), (-9.0, 108.0), (-1.0, 96.0), (-1.0, 108.0)] {
        b.solid(Vec3::new(bx - 1.8, 0.0, bz - 0.6), Vec3::new(bx + 1.8, 0.95, bz + 0.6), &m.wall, 1.0);
        b.boxed(Vec3::new(bx - 1.85, 0.95, bz - 0.65), Vec3::new(bx + 1.85, 1.0, bz + 0.65), &m.trim, 1.0);
        b.screen(Vec3::new(bx, 1.3, bz - 0.4), Vec2::new(0.8, 0.5), &m.green_screen, Quat::from_rotation_x(-0.3));
        b.mesh(Cylinder::new(0.08, 0.3), &x.tank_mat, Transform::from_xyz(bx + 1.0, 1.15, bz + 0.2));
    }
    // Containment cell with a sample from the derelict.
    b.solid(Vec3::new(4.0, 0.0, 99.0), Vec3::new(9.0, 0.3, 105.0), &m.wall_dark, 1.0);
    b.collide(Vec3::new(4.0, 0.0, 99.0), Vec3::new(9.0, 3.4, 105.0));
    for (gx0, gz0, gx1, gz1) in [(4.0, 99.0, 9.0, 99.05), (4.0, 104.95, 9.0, 105.0), (4.0, 99.0, 4.05, 105.0), (8.95, 99.0, 9.0, 105.0)] {
        b.boxed(Vec3::new(gx0, 0.3, gz0), Vec3::new(gx1, 3.3, gz1), &m.glass, 1.0);
    }
    let shard = b.mesh(meshes::shard(), &m.trim, Transform::from_xyz(6.5, 1.6, 102.0).with_scale(Vec3::splat(0.6)));
    b.c.entity(shard).insert(Spin(Vec3::Y * 0.2));
    scannable(b, shard, "SAMPLE 7-B", "Fragment recovered near the derelict. Composition: unknown. Mass reads differently every time.", 1.0);

    // --- Cargo hold --------------------------------------------------------------
    b.height = 6.0;
    b.room(12.0, 40.0, 92.0, 114.0, m);
    b.wall_x(92.0, 12.0, 40.0, &[], m);
    b.wall_x(114.0, 30.0, 40.0, &[], m);
    b.wall_z(40.0, 92.0, 114.0, &[], m);
    for row in 0..3 {
        for col in 0..4 {
            let cx = 17.0 + col as f32 * 6.0;
            let cz = 96.0 + row as f32 * 6.5;
            let h = 1.2 + hash3(row, col, 0, 9) * 2.6;
            b.crates(Vec3::new(cx - 1.4, 0.0, cz - 1.4), Vec3::new(cx + 1.4, h, cz + 1.4), &m, true);
        }
    }
    b.point_light(Vec3::new(26.0, 5.5, 103.0), Color::srgb(1.0, 0.82, 0.6), 150000.0, 20.0, false);
    b.light_strip(26.0, 94.0, 112.0, m);
}
