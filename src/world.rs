//! The space around the ship: a distant sun, a ringed gas giant, a rotating
//! industrial station, asteroids, drifting dust so motion is readable, and
//! something very old that should not be there.

use bevy::{
    light::{CascadeShadowConfig, CascadeShadowConfigBuilder, NotShadowCaster},
    prelude::*,
};

use crate::{
    meshes,
    ship::{Ship, Spin},
    textures::{self, hash3},
};

pub struct WorldPlugin;

impl Plugin for WorldPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(ClearColor(Color::BLACK))
            .insert_resource(GlobalAmbientLight {
                color: Color::srgb(0.55, 0.6, 0.75),
                brightness: 60.0,
                affects_lightmapped_meshes: true,
            })
            .add_systems(
                Startup,
                (setup_sky, spawn_planet, spawn_asteroids, spawn_dust),
            )
            .add_systems(Update, dust.after(crate::ship::ShipSim))
            .add_systems(PostUpdate, sun_reach);
    }
}

/// The sun's light (its shadow quality follows the settings).
#[derive(Component)]
pub struct Sun;

/// The sun's shadow cascades: `n` of them over the nearest 400 m.
pub fn sun_cascades(n: usize) -> CascadeShadowConfig {
    sun_cascades_to(n, 400.0)
}

fn sun_cascades_to(n: usize, reach: f32) -> CascadeShadowConfig {
    CascadeShadowConfigBuilder { num_cascades: n, minimum_distance: 0.05, first_cascade_far_bound: 10.0_f32.min(reach * 0.25), maximum_distance: reach, ..default() }.build()
}

/// On foot aboard a ship the sun only reaches you through the windows near
/// you: its shadows reach 60 m, not 400 (every hull within reach is drawn
/// again into the shadow maps each frame, and inside a big station that's
/// the whole station: two thirds of the frame on a built-in GPU).
fn sun_reach(
    player: Query<(&crate::player::Player, &ChildOf)>,
    decks: Query<(), With<crate::ship::Deck>>,
    mut sun: Query<(Entity, &CascadeShadowConfig), With<Sun>>,
    mut commands: Commands,
) {
    let inside = player.iter().next().is_some_and(|(p, c)| p.mode == crate::player::Mode::Walking && decks.contains(c.parent()));
    let reach = if inside { 60.0 } else { 400.0 };
    for (e, cfg) in &mut sun {
        if cfg.bounds.last().is_some_and(|b| (b - reach).abs() > 1.0) {
            commands.entity(e).insert(sun_cascades_to(cfg.bounds.len(), reach));
        }
    }
}

#[derive(Resource)]
pub struct SkyboxImage(pub Handle<Image>);

/// Direction *toward* the sun.
pub fn sun_dir() -> Vec3 {
    Vec3::new(0.9, 0.28, -0.38).normalize()
}

fn setup_sky(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.insert_resource(SkyboxImage(images.add(textures::skybox(1337))));

    let dir = sun_dir();
    commands.spawn((
        Name::new("Sun"),
        Sun,
        DirectionalLight {
            color: Color::srgb(1.0, 0.95, 0.88),
            illuminance: 12_000.0,
            shadows_enabled: std::env::var_os("BTF_NOSHADOW").is_none(),
            ..default()
        },
        sun_cascades(std::env::var("BTF_CASCADES").ok().and_then(|v| v.parse().ok()).unwrap_or(3)),
        Transform::from_translation(dir).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    // The visible disc, far enough away that parallax is irrelevant.
    commands.spawn((
        Name::new("Sun disc"),
        Mesh3d(meshes.add(Sphere::new(5_000.0).mesh().uv(32, 16))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::BLACK,
            emissive: LinearRgba::rgb(400.0, 360.0, 300.0),
            ..default()
        })),
        Transform::from_translation(dir * 500_000.0),
        NotShadowCaster,
    ));
}

fn spawn_planet(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let center = Vec3::new(-55_000.0, -14_000.0, -110_000.0);
    let tilt = Quat::from_rotation_z(0.38) * Quat::from_rotation_x(0.12);
    commands.spawn((
        Name::new("Gas giant"),
        Mesh3d(meshes.add(Sphere::new(30_000.0).mesh().uv(128, 64))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color_texture: Some(images.add(textures::gas_giant(42))),
            perceptual_roughness: 1.0,
            reflectance: 0.0,
            ..default()
        })),
        Transform::from_translation(center).with_rotation(tilt),
        NotShadowCaster,
        crate::map::Poi::new("GAS GIANT", Color::srgb(0.85, 0.6, 0.4)),
    ));
    let e = commands.spawn(Transform::from_translation(center)).id();
    commands.entity(e).insert(crate::physics::Collider { shape: crate::physics::Shape::Sphere(30_000.0), owner: e });
    let ring = Annulus::new(38_000.0, 62_000.0).mesh().resolution(128).build();
    commands.spawn((
        Name::new("Planetary ring"),
        Mesh3d(meshes.add(ring)),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color_texture: Some(images.add(textures::ring_texture(9))),
            alpha_mode: AlphaMode::Blend,
            perceptual_roughness: 1.0,
            reflectance: 0.0,
            double_sided: true,
            cull_mode: None,
            ..default()
        })),
        // Annulus is built in XY; lay it in the planet's equatorial plane.
        Transform::from_translation(center)
            .with_rotation(tilt * Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)),
        NotShadowCaster,
    ));
}

fn spawn_asteroids(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>) {
    let rock = materials.add(StandardMaterial {
        base_color: Color::srgb(0.3, 0.27, 0.24),
        perceptual_roughness: 0.95,
        ..default()
    });
    let rock_dark = materials.add(StandardMaterial {
        base_color: Color::srgb(0.18, 0.17, 0.16),
        perceptual_roughness: 0.9,
        metallic: 0.2,
        ..default()
    });
    let shapes: Vec<Handle<Mesh>> = (0..8).map(|i| meshes.add(meshes::asteroid(100 + i))).collect();
    commands.spawn((
        Name::new("Asteroid field"),
        Transform::from_translation(FIELD_CENTER),
        crate::map::Poi { name: "ASTEROID FIELD", color: Color::srgb(0.6, 0.55, 0.5), area: Some(FIELD_RADIUS) },
    ));
    // The station is a mining outpost on the edge of this field.
    for i in 0..160 {
        let r = |k: i32| hash3(i, k, 0, 4242);
        let ang = r(1) * std::f32::consts::TAU;
        let dist = 150.0 + r(2).sqrt() * (FIELD_RADIUS - 250.0);
        let pos = FIELD_CENTER + Vec3::new(ang.cos() * dist, (r(3) - 0.5) * 350.0, ang.sin() * dist * 0.75);
        let size = 3.0 + r(4).powf(3.0) * 70.0;
        if !clear_of_traffic(pos, size) {
            continue;
        }
        spawn_rock(&mut commands, &shapes, if r(6) < 0.5 { &rock } else { &rock_dark }, pos, size, i);
    }
    // A few close neighbours so the opening view has a sense of scale.
    for (i, (pos, size)) in [
        (Vec3::new(60.0, 15.0, -180.0), 9.0),
        (Vec3::new(-90.0, -30.0, -320.0), 16.0),
        (Vec3::new(35.0, -12.0, -60.0), 2.0),
        (Vec3::new(-40.0, 25.0, -480.0), 6.0),
        (Vec3::new(140.0, 60.0, -650.0), 25.0),
    ]
    .into_iter()
    .enumerate()
    {
        spawn_rock(&mut commands, &shapes, &rock, pos, size, 1000 + i as i32);
    }
}

/// Keeps rocks out of the station, its approach lane and the gate.
fn clear_of_traffic(pos: Vec3, size: f32) -> bool {
    let station = Vec3::new(-450.0, -120.0, -2600.0);
    let d = pos - station;
    let in_lane = d.truncate().length() < 220.0 + size && d.z > -100.0;
    let near_station = d.length() < 650.0 + size;
    let gate = crate::gate::gate_transforms()[0].translation;
    !(in_lane || near_station || pos.distance(gate) < 400.0 + size)
}

fn spawn_rock(commands: &mut Commands, shapes: &[Handle<Mesh>], mat: &Handle<StandardMaterial>, pos: Vec3, size: f32, i: i32) {
    let r = |k: i32| hash3(i, k, 9, 31);
    commands.spawn((
        Mesh3d(shapes[(r(0) * shapes.len() as f32) as usize % shapes.len()].clone()),
        MeshMaterial3d(mat.clone()),
        Transform::from_translation(pos)
            .with_rotation(Quat::from_euler(EulerRot::XYZ, r(1) * 6.0, r(2) * 6.0, r(3) * 6.0))
            .with_scale(Vec3::new(1.0, 0.7 + r(4) * 0.6, 0.8 + r(5) * 0.5) * size),
        Spin(Vec3::new(r(6) - 0.5, r(7) - 0.5, r(8) - 0.5) * 0.15),
    ));
    let e = commands.spawn(Transform::from_translation(pos)).id();
    commands.entity(e).insert(crate::physics::Collider { shape: crate::physics::Shape::Sphere(size * 0.8), owner: e });
}

// ---------------------------------------------------------------------------
// Space dust: the only reliable cue for your own velocity in empty space.
// ---------------------------------------------------------------------------

#[derive(Component)]
struct Dust;

const DUST_BOX: f32 = 120.0;
/// The asteroid field. Dust only exists in here; open space is empty.
pub const FIELD_CENTER: Vec3 = Vec3::new(350.0, -80.0, -2500.0);
pub const FIELD_RADIUS: f32 = 1500.0;
const FIELD_FADE: f32 = 400.0;

fn spawn_dust(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>) {
    let mesh = meshes.add(Cuboid::new(0.03, 0.03, 0.03));
    let mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.5, 0.48, 0.45),
        unlit: true,
        ..default()
    });
    for i in 0..700 {
        let r = |k: i32| hash3(i, k, 0, 808) - 0.5;
        commands.spawn((
            Dust,
            Mesh3d(mesh.clone()),
            MeshMaterial3d(mat.clone()),
            Transform::from_xyz(r(0) * DUST_BOX, r(1) * DUST_BOX, r(2) * DUST_BOX),
            NotShadowCaster,
        ));
    }
}

fn dust(
    player: Single<&ChildOf, With<crate::player::Player>>,
    is_ship: Query<(), With<Ship>>,
    parents: Query<&ChildOf>,
    vessels: Query<(&Ship, &GlobalTransform, &crate::ship::Vessel), Without<Dust>>,
    mut q: Query<(&mut Transform, &mut Visibility), With<Dust>>,
    origin: Res<crate::origin::Origin>,
) {
    let vessel = crate::player::vessel_of(player.parent(), &is_ship, &parents).and_then(|v| vessels.get(v).ok());
    // Docked, aboard the station or the derelict: no dust drifting through rooms.
    let Some((ship, sgt, vessel)) = vessel.filter(|(s, _, v)| !s.docked && v.bounds.1.x < 100.0) else {
        for (_, mut vis) in &mut q {
            vis.set_if_neq(Visibility::Hidden);
        }
        return;
    };
    let stf = sgt.compute_transform();
    let depth = (FIELD_RADIUS - stf.translation.distance(origin.here(FIELD_CENTER))) / FIELD_FADE;
    let density = depth.clamp(0.0, 1.0);
    let count = q.iter().len();
    let visible = (density * count as f32) as usize;
    let (bmin, bmax) = vessel.bounds;
    let speed = ship.vel.length();
    let dir = ship.vel.normalize_or(Vec3::Z);
    let up = if dir.y.abs() > 0.9 { Vec3::X } else { Vec3::Y };
    let rot = Transform::IDENTITY.looking_to(dir, up).rotation;
    let stretch = (0.04 + speed * 0.012) / 0.03;
    let inv = stf.rotation.inverse();
    let h = DUST_BOX * 0.5;
    for (i, (mut tf, mut vis)) in q.iter_mut().enumerate() {
        if i >= visible {
            if *vis != Visibility::Hidden {
                *vis = Visibility::Hidden;
            }
            continue;
        }
        let mut off = tf.translation - stf.translation;
        for i in 0..3 {
            if off[i] > h {
                off[i] -= DUST_BOX;
            } else if off[i] < -h {
                off[i] += DUST_BOX;
            }
        }
        tf.translation = stf.translation + off;
        tf.rotation = rot;
        tf.scale = Vec3::new(1.0, 1.0, stretch);
        // Keep dust out of the ship's interior.
        let local = inv * off;
        let inside = local.cmpge(bmin).all() && local.cmple(bmax).all();
        let want = if inside { Visibility::Hidden } else { Visibility::Inherited };
        if *vis != want {
            *vis = want;
        }
    }
}
