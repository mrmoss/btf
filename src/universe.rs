//! More of the system: other worlds, traffic on the lanes, and two set pieces
//! from the inspiration folder:
//! - **The Halved Ship**: a liner cut clean in two, its decks open to space,
//!   crew drifting where the air took them, pod bays half-launched, the cut
//!   edges still glowing where the hull melted.
//! - **The Green Sphere**: an alien globe hanging off the wreck, now and then
//!   sweeping it with a green ray that leaves the plating glowing.

use bevy::{light::NotShadowCaster, prelude::*};

use crate::{
    physics::penetrate_world,
    combat::{Health, HitSphere},
    gear::Scannable,
    ship::Ship,
    map::Poi,
    physics::{Collider, Shape},
    ship::{Mats, ShipSim},
    station::STATION_POS,
    textures::{hash3, world_texture, WorldKind},
};

pub struct UniversePlugin;

impl Plugin for UniversePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SliceQueue>()
            .add_systems(Startup, (spawn_worlds, spawn_traffic, spawn_wreck).after(crate::station::spawn_station))
            .add_systems(Update, (fly_traffic.in_set(FlyTrafficSet), traffic_guns, drift_bodies, debug_commandeer, globe_brain, commandeer_globe, sphere_ray, wreck_ships, slice_ships, restore_sliced, globe_death, fade_scars, globe_bar, list_threats).chain().after(ShipSim).after(crate::law::LawSet));
    }
}

/// Well away from the derelict, so you can reach that without the sphere noticing.
pub const WRECK_POS: Vec3 = Vec3::new(8200.0, 1300.0, -10400.0);
fn wreck_rot() -> Quat {
    Quat::from_euler(EulerRot::XYZ, 0.15, 0.6, 0.25)
}

fn spawn_worlds(mut commands: Commands, mut images: ResMut<Assets<Image>>, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>) {
    for (world_id, (name, kind, center, radius, seed, color)) in [
        ("RIME (ICE WORLD)", WorldKind::Ice, Vec3::new(42_000.0, 9_000.0, 28_000.0), 7_000.0, 71, Color::srgb(0.7, 0.85, 1.0)),
        ("CINDER (VOLCANIC)", WorldKind::Volcanic, Vec3::new(-34_000.0, -7_000.0, 52_000.0), 4_800.0, 72, Color::srgb(1.0, 0.45, 0.15)),
        ("OCHRE (DESERT)", WorldKind::Desert, Vec3::new(70_000.0, -12_000.0, -70_000.0), 11_000.0, 73, Color::srgb(0.9, 0.7, 0.45)),
    ]
    .into_iter()
    .enumerate()
    {
        let world_id = world_id as u8 + 1;
        let (albedo, glow) = world_texture(seed, kind);
        let _ = (albedo, glow, &mut images);
        // Coloured per vertex like the ground cells laid near you (see
        // worlds::globe), so they match; the lava's glow stays.
        let mat = materials.add(StandardMaterial {
            perceptual_roughness: 0.95,
            emissive: LinearRgba::BLACK,
            emissive_texture: None,
            reflectance: 0.05,
            ..default()
        });
        let e = commands
            .spawn((
                Name::new(name),
                // Just under the lowest terrain: landing patches lay real ground on top.
                // The world's own terrain, coarse, a few metres under the real
                // ground (each cell near you is drawn in detail on top).
                Mesh3d(meshes.add(crate::worlds::globe(world_id, radius))),
                MeshMaterial3d(mat),
                Transform::from_translation(center).with_rotation(Quat::from_rotation_z(0.2 + seed as f32 * 0.1)),
                NotShadowCaster,
                Poi::new(name, color),
            ))
            .id();
        // Landable: terrain collision, and a surface you can set down on (G).
        commands.entity(e).insert((
            Collider { shape: Shape::Planet(world_id), owner: e },
            crate::moon::Surface { radius: radius - crate::worlds::DEPTH, world: world_id },
        ));
        if matches!(kind, WorldKind::Desert) {
            // A thin, bright ring system.
            commands.spawn((
                Mesh3d(meshes.add(Annulus::new(radius * 1.4, radius * 2.1).mesh().resolution(96).build())),
                MeshMaterial3d(materials.add(StandardMaterial {
                    base_color_texture: Some(images.add(crate::textures::ring_texture(seed as u32))),
                    alpha_mode: AlphaMode::Blend,
                    double_sided: true,
                    cull_mode: None,
                    perceptual_roughness: 1.0,
                    ..default()
                })),
                Transform::from_translation(center).with_rotation(Quat::from_rotation_z(-0.3) * Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)),
                NotShadowCaster,
            ));
        }
        if matches!(kind, WorldKind::Ice) {
            // A small captured moon.
            let m = commands
                .spawn((
                    Mesh3d(meshes.add(crate::meshes::rock(seed as u32, 0.12, 4))),
                    MeshMaterial3d(materials.add(StandardMaterial { base_color: Color::srgb(0.4, 0.38, 0.36), perceptual_roughness: 1.0, ..default() })),
                    Transform::from_translation(center + Vec3::new(-14_000.0, 2_000.0, -6_000.0)).with_scale(Vec3::splat(900.0)),
                    NotShadowCaster,
                ))
                .id();
            let _ = m;
            let c = commands.spawn(Transform::from_translation(center + Vec3::new(-14_000.0, 2_000.0, -6_000.0))).id();
            commands.entity(c).insert(Collider { shape: Shape::Sphere(850.0), owner: c });
        }
    }
}

// ---------------------------------------------------------------------------
// Traffic
// ---------------------------------------------------------------------------

/// Traffic movement runs in this set (boarding holds ships before it).
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct FlyTrafficSet;
#[allow(non_upper_case_globals)]
pub const fly_traffic_set: FlyTrafficSet = FlyTrafficSet;

#[derive(Component)]
pub struct Traffic {
    route: Vec<Vec3>,
    leg: usize,
    speed: f32,
    wait: f32,
    /// World velocity this frame.
    pub vel: Vec3,
    /// Hull width (m), for where the boarding gangway meets the skin.
    pub width: f32,
    /// Patrol cutters carry guns and go after the sphere.
    armed: bool,
    cool: f32,
    /// Seconds until a destroyed ship is replaced.
    dead_t: f32,
    len: f32,
}

/// The fighterjet model's nose points along +Z; ours fly toward -Z.
pub const JET_FACING: Quat = Quat::from_xyzw(0.0, 1.0, 0.0, 0.0);

pub(crate) fn spawn_traffic(mut commands: Commands, assets: Res<AssetServer>, mut materials: ResMut<Assets<StandardMaterial>>) {
    let jet: Handle<Scene> = assets.load(GltfAssetLabel::Scene(0).from_asset("models/fighterjet/fighterjet.glb"));
    if std::env::var_os("BTF_SHOWCASE").is_some() {
        // Debug: park the imported models in front of the freighter.
        commands.spawn((SceneRoot(jet.clone()), Transform::from_xyz(-34.0, 16.0, -70.0).with_rotation(JET_FACING * Quat::from_rotation_y(0.6))));
        for (name, at) in [
            ("ships/corvette01", Vec3::new(30.0, 14.0, -70.0)),
            ("ships/frigate03", Vec3::new(-70.0, 30.0, -150.0)),
            ("ships/destroyer01", Vec3::new(70.0, 35.0, -170.0)),
            ("ships/cruiser03", Vec3::new(-150.0, 60.0, -330.0)),
            ("ships/carrier01", Vec3::new(220.0, 90.0, -480.0)),
            ("props/turret", Vec3::new(-8.0, 18.0, -40.0)),
        ] {
            // Unrotated, so the screenshot shows which way each model's nose points.
            let scale = if name.starts_with("props") { 4.0 } else { 1.0 };
            commands.spawn((SceneRoot(assets.load(GltfAssetLabel::Scene(0).from_asset(format!("models/{name}.glb")))), Transform::from_translation(at).with_rotation(Quat::from_rotation_y(0.7)).with_scale(Vec3::splat(scale))));
        }
    }
    let gate = crate::gate::gate_transforms()[0].translation;
    let approach = STATION_POS + Vec3::new(0.0, 0.0, 600.0);
    let running = materials.add(StandardMaterial { base_color: Color::BLACK, emissive: LinearRgba::rgb(8.0, 1.0, 0.5), ..default() });
    let ring = |c: Vec3, r: f32, y: f32, n: usize| -> Vec<Vec3> { (0..n).map(|k| c + Quat::from_rotation_y(k as f32 / n as f32 * 6.283) * Vec3::new(r, y, 0.0)).collect() };
    // Model, length, name, blurb, hull points, armed.
    struct Kind(&'static str, f32, &'static str, &'static str, f32, bool);
    let hauler = |m: &'static str| Kind(m, 90.0, "BULK HAULER", "Long-haul freighter. Slow, patient, carrying ore to the gate.", 500.0, false);
    let cutter = || Kind("fighterjet/fighterjet", 24.0, "PATROL CUTTER", "Station security. Armed, bored, watching you.", 260.0, true);
    let frigate = |m: &'static str, l: f32| Kind(m, l, "PATROL FRIGATE", "Heavier security. Twin turrets, a crew of thirty, no sense of humour.", 600.0, true);
    let destroyer = |m: &'static str, l: f32| Kind(m, l, "GATE DESTROYER", "Holds the gate. Everyone coming through gets looked at, hard.", 1200.0, true);
    let courier = |m: &'static str, l: f32| Kind(m, l, "PASSENGER LINER", "Fast passenger packet between the worlds. Mind the passengers.", 200.0, false);
    let carrier = |m: &'static str, l: f32| Kind(m, l, "FLEET CARRIER", "A carrier on a long patrol. Her fighter bays are open.", 4000.0, false);
    let routes: Vec<(Vec<Vec3>, f32, Kind)> = vec![
        // Bulk haulers: station <-> gate, and out to the wreck.
        (vec![approach, gate + Vec3::new(0.0, 0.0, 200.0), gate - Vec3::new(0.0, 0.0, 400.0)], 45.0, hauler("ships/cruiser01")),
        (vec![gate - Vec3::new(200.0, 0.0, 400.0), gate + Vec3::new(100.0, 40.0, 200.0), approach + Vec3::new(80.0, 30.0, 0.0)], 40.0, hauler("ships/cruiser03")),
        (vec![approach + Vec3::new(-120.0, -40.0, 100.0), WRECK_POS + Vec3::new(-600.0, 0.0, 600.0)], 35.0, hauler("ships/cruiser01")),
        // Patrol cutters circling the station and the field.
        (ring(STATION_POS, 1400.0, 120.0, 8), 90.0, cutter()),
        (ring(crate::world::FIELD_CENTER, 1900.0, -200.0, 6), 110.0, cutter()),
        // Frigates on a wider beat; destroyers guarding the gate.
        (ring(STATION_POS, 2600.0, -150.0, 10), 70.0, frigate("ships/frigate01", 45.0)),
        (ring(STATION_POS, 3200.0, 260.0, 10), 65.0, frigate("ships/frigate03", 42.0)),
        (ring(gate, 900.0, 80.0, 8), 55.0, destroyer("ships/destroyer01", 70.0)),
        (ring(gate, 1300.0, -120.0, 8), 50.0, destroyer("ships/destroyer03", 75.0)),
        // Couriers skimming between the worlds.
        (vec![approach, Vec3::new(4000.0, 2000.0, 6000.0), Vec3::new(9000.0, 3000.0, 2000.0)], 160.0, courier("ships/corvette01", 22.0)),
        (vec![gate + Vec3::new(300.0, 100.0, 0.0), approach + Vec3::new(-200.0, 60.0, 300.0), WRECK_POS + Vec3::new(800.0, 300.0, 900.0)], 150.0, courier("ships/corvette03", 20.0)),
        // Carriers: one holding station off the hub, one crawling in from the gate.
        (vec![STATION_POS + Vec3::new(1100.0, 300.0, -500.0), STATION_POS + Vec3::new(1300.0, 320.0, -900.0)], 4.0, carrier("ships/carrier01", 240.0)),
        (vec![gate + Vec3::new(-1500.0, 400.0, 2000.0), STATION_POS + Vec3::new(-2500.0, 500.0, 1500.0)], 12.0, carrier("ships/carrier03", 260.0)),
    ];
    for (i, (route, speed, kind)) in routes.into_iter().enumerate() {
        let Kind(model, len, name, blurb, hp, armed) = kind;
        let root = commands
            .spawn((
                Name::new("Traffic"),
                Traffic {
                    route: route.clone(),
                    leg: 1,
                    speed,
                    wait: hash3(i as i32, 0, 0, 3) * 10.0,
                    vel: Vec3::ZERO,
                    width: hull_width(model, len),
                    armed,
                    cool: 0.0,
                    dead_t: 0.0,
                    len: 0.0,
                },
                Transform::from_translation(route[0]),
                Visibility::default(),
            ))
            .id();
        let r = Collider { shape: Shape::Sphere(len * 0.3), owner: root };
        // A hull sphere: shots fired from inside the ship ignore it (no hits in thin air).
        commands.spawn((HitSphere { radius: len * 0.35, owner: root }, crate::combat::HullSphere, Transform::default(), Visibility::default(), ChildOf(root)));
        commands.entity(root).insert((Health::new(hp), r, Scannable::new(name, blurb, len * 0.5), crate::map::Poi::new(name, Color::srgb(0.5, 0.65, 0.7))));
        // The hull: an imported model (nose along +Z, so turned to fly -Z).
        let fighterjet = model.starts_with("fighterjet");
        let scene = if fighterjet { jet.clone() } else { assets.load(GltfAssetLabel::Scene(0).from_asset(format!("models/{model}.glb"))) };
        // (The hull itself is built from parts around its interior: see boarding.rs.)
        let _ = scene;
        // Running lights and the drive's glow.
        let _ = &running;
        commands.spawn((PointLight { color: Color::srgb(0.6, 0.8, 1.0), intensity: 2.0e6 * (len / 24.0), range: 30.0 + len, ..default() }, Transform::from_xyz(0.0, 0.0, len * 0.5 + 12.0), ChildOf(root)));
    }
}

#[allow(clippy::type_complexity)]
fn fly_traffic(
    time: Res<Time>,
    mut booms: ResMut<crate::ordnance::Explosions>,
    globe: Single<(&Transform, &Health, &Globe), Without<Traffic>>,
    law: Res<crate::law::Law>,
    you: Res<crate::law::PlayerVessel>,
    mut slices: ResMut<SliceQueue>,
    mut q: Query<(Entity, &mut Traffic, &mut Transform, &mut Health, &mut Visibility, &Scannable), Without<crate::netsync::Puppet>>,
) {
    let dt = time.delta_secs();
    let (gtf, ghp, gg) = *globe;
    let globe_hostile = ghp.alive() && !gg.yours;
    for (e, mut t, mut tf, mut hp, mut vis, scan) in &mut q {
        t.len = scan.radius * 2.0;
        if !hp.alive() {
            if t.dead_t <= 0.0 {
                // Blown apart: a string of blasts, then gone until a replacement arrives.
                for k in 0..4 {
                    let o = Vec3::new(hash3(k, 1, t.leg as i32, 4) - 0.5, hash3(k, 2, 0, 4) - 0.5, hash3(k, 3, 0, 4) - 0.5) * t.len;
                    booms.0.push((tf.translation + o, t.len * 0.6, 0.0, None));
                }
                if *vis != Visibility::Hidden {
                    // It breaks apart (the slicer hides it and starts the replacement timer).
                    let side = tf.right().as_vec3();
                    slices.0.push((e, tf.translation + tf.forward().as_vec3() * t.len * 0.1, side, false));
                }
                t.dead_t = 60.0;
            }
            t.dead_t -= dt;
            if t.dead_t <= 0.0 {
                hp.hp = hp.max;
                tf.translation = t.route[0];
                t.leg = 1;
                *vis = Visibility::Inherited;
            }
            t.vel = Vec3::ZERO;
            continue;
        }
        if t.wait > 0.0 {
            t.wait -= dt;
            t.vel = Vec3::ZERO;
            continue;
        }
        // Cutters break off and engage: you, if you've made enemies of them,
        // otherwise the sphere when it's in reach.
        if let Some((enemy, _, ring)) = enemy_of(&t, tf.translation, &law, &you, gtf.translation, globe_hostile) {
            let away = (tf.translation - enemy).normalize_or(Vec3::X);
            // Circle it, firing as they come round.
            let orbit = enemy + Quat::from_rotation_y(0.35) * away * ring;
            let dir = (orbit - tf.translation).normalize_or(Vec3::Z);
            let face = (enemy - tf.translation).normalize_or(Vec3::Z);
            // Smoothly from "head for the orbit" to "face it" as they close (a
            // hard switch here made them twitch back and forth at the edge).
            let d = tf.translation.distance(enemy);
            let k = ((ring * 2.0 - d) / (ring * 0.8)).clamp(0.0, 1.0);
            let blend = 0.1 + 0.6 * k * k * (3.0 - 2.0 * k);
            let want = Transform::default().looking_to(dir.lerp(face, blend).normalize(), Vec3::Y).rotation;
            tf.rotation = tf.rotation.slerp(want, (dt * 0.9).min(1.0));
            let fwd = tf.forward().as_vec3();
            t.vel = fwd * t.speed;
            tf.translation += t.vel * dt;
            continue;
        }
        let target = t.route[t.leg];
        let to = target - tf.translation;
        let d = to.length();
        if d < 20.0 {
            t.leg = (t.leg + 1) % t.route.len();
            // Haulers pause at the ends of their run.
            if t.route.len() <= 3 && (t.leg == 0 || t.leg == t.route.len() - 1) {
                t.wait = 20.0;
            }
            continue;
        }
        let dir = to / d;
        let want = Transform::default().looking_to(dir, Vec3::Y).rotation;
        tf.rotation = tf.rotation.slerp(want, (dt * 0.4).min(1.0));
        let fwd = tf.forward().as_vec3();
        let speed = t.speed * (d / 300.0).clamp(0.2, 1.0) * fwd.dot(dir).max(0.2);
        t.vel = fwd * speed;
        tf.translation += t.vel * dt;
    }
}

// ---------------------------------------------------------------------------
// The halved ship and the green sphere
// ---------------------------------------------------------------------------

/// Crew who went out with the air.
#[derive(Component)]
struct Drifter {
    vel: Vec3,
    spin: Vec3,
}

#[derive(Component)]
pub struct Globe {
    target: Option<Entity>,
    retarget: f32,
    /// Firing cycle: fires while `cycle` < FIRE_TIME, then recharges.
    cycle: f32,
    dead_t: f32,
    glow: Handle<StandardMaterial>,
    /// What the beam was on last frame, and where.
    last_hit: Option<(Entity, Vec3)>,
    /// Killed, then taken over: you fly it now (and fire the beam).
    pub(crate) yours: bool,
}

/// Ships the beam has just finished cutting: (ship, where, beam direction).
#[derive(Resource, Default)]
pub struct SliceQueue(pub Vec<(Entity, Vec3, Vec3, bool)>);

/// One of your ships, cut apart. Restored (and moved clear of the sphere)
/// once you're back on your feet.
#[derive(Component)]
pub struct Sliced {
    // (fields private; removing the component restores the ship)
    t: f32,
    crew: bool,
    /// Cut by the sphere (so it comes back somewhere out of its reach).
    by_sphere: bool,
}

#[derive(Component)]
struct Scar(f32);

/// The green ray, and the glow it leaves.
#[derive(Component)]
struct Ray {
    timer: f32,
    scorch: Handle<StandardMaterial>,
    blob: Handle<Mesh>,
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn spawn_wreck(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>, mats: Res<Mats>) {
    let root = commands
        .spawn((
            Name::new("Halved ship"),
            Transform::from_translation(WRECK_POS).with_rotation(wreck_rot()),
            Visibility::default(),
            Poi::new("THE HALVED SHIP", Color::srgb(0.9, 0.5, 0.3)),
            Scannable::new(
                "LINER ASTRAEA (WRECK)",
                "Passenger liner, 240 m. Cut through amidships by an energy weapon of unknown type. No life signs. Two of six escape pods launched.",
                120.0,
            ),
        ))
        .id();
    let melt = materials.add(StandardMaterial { base_color: Color::srgb(0.3, 0.1, 0.05), emissive: LinearRgba::rgb(9.0, 3.0, 0.6), ..default() });
    let interior = materials.add(StandardMaterial { base_color: Color::srgb(0.25, 0.24, 0.22), perceptual_roughness: 0.8, ..default() });
    let lamp = materials.add(StandardMaterial { base_color: Color::BLACK, emissive: LinearRgba::rgb(1.6, 1.4, 1.0), ..default() });
    let pod_mat = materials.add(StandardMaterial { base_color: Color::srgb(0.85, 0.45, 0.12), perceptual_roughness: 0.5, ..default() });
    let suit = materials.add(StandardMaterial { base_color: Color::srgb(0.3, 0.32, 0.35), perceptual_roughness: 0.85, ..default() });
    let skin = materials.add(StandardMaterial { base_color: Color::srgb(0.55, 0.5, 0.48), perceptual_roughness: 0.7, ..default() });
    let (w, h, len, gap) = (30.0, 24.0, 110.0, 70.0);
    // Two halves, drifting apart: bow at -Z, stern at +Z.
    for (half, sign) in [(0, -1.0f32), (1, 1.0)] {
        let hroot = commands
            .spawn((
                Transform::from_xyz(0.0, half as f32 * 6.0, sign * (len * 0.5 + gap * 0.5)).with_rotation(Quat::from_rotation_z(sign * 0.08) * Quat::from_rotation_x(half as f32 * 0.1)),
                Visibility::default(),
                ChildOf(root),
            ))
            .id();
        let mut put = |m: Mesh, mat: &Handle<StandardMaterial>, t: Transform| {
            commands.spawn((Mesh3d(meshes.add(m)), MeshMaterial3d(mat.clone()), t, ChildOf(hroot)));
        };
        let cut = -sign * len * 0.5; // local z of the cut face
        // Hull shell: top, bottom, sides; the cut end is open.
        put(Cuboid::new(w, 1.0, len).into(), &mats.hull, Transform::from_xyz(0.0, h * 0.5, 0.0));
        put(Cuboid::new(w, 1.0, len).into(), &mats.hull, Transform::from_xyz(0.0, -h * 0.5, 0.0));
        for x in [-w * 0.5, w * 0.5] {
            put(Cuboid::new(1.0, h, len).into(), &mats.hull, Transform::from_xyz(x, 0.0, 0.0));
        }
        // Closed far end: a tapered bow, or the drive section.
        if sign < 0.0 {
            put(Cuboid::new(w, h, 1.0).into(), &mats.hull_dark, Transform::from_xyz(0.0, 0.0, len * 0.5 * sign));
            put(ConicalFrustum { radius_top: 4.0, radius_bottom: w * 0.6, height: 30.0 }.into(), &mats.hull, Transform::from_xyz(0.0, 0.0, sign * (len * 0.5 + 15.0)).with_rotation(Quat::from_rotation_x(-1.5708)));
        } else {
            put(Cuboid::new(w, h, 1.0).into(), &mats.hull_dark, Transform::from_xyz(0.0, 0.0, len * 0.5));
            for (x, y) in [(-8.0, -6.0), (8.0, -6.0), (-8.0, 6.0), (8.0, 6.0)] {
                put(Cylinder::new(4.5, 14.0).into(), &mats.hull_dark, Transform::from_xyz(x, y, len * 0.5 + 7.0).with_rotation(Quat::from_rotation_x(1.5708)));
            }
        }
        // Decks exposed at the cut: floors, bulkheads, a few cabins, lights still
        // on (the two walkable decks are built properly below).
        for k in [0, 3] {
            let y = -h * 0.5 + 1.0 + k as f32 * 5.5;
            put(Cuboid::new(w - 1.0, 0.4, len - 2.0).into(), &interior, Transform::from_xyz(0.0, y, 0.0));
            for b in 0..6 {
                let x = -w * 0.5 + 2.5 + b as f32 * 5.0;
                put(Cuboid::new(0.3, 5.0, 18.0).into(), &interior, Transform::from_xyz(x, y + 2.7, cut + sign * 9.5));
                if hash3(half, k, b, 2) < 0.6 {
                    put(Cuboid::new(1.4, 0.15, 0.3).into(), &lamp, Transform::from_xyz(x + 2.5, y + 5.0, cut + sign * 4.0));
                }
                if hash3(half, k, b, 3) < 0.5 {
                    put(Cuboid::new(1.8, 0.6, 2.2).into(), &mats.fabric, Transform::from_xyz(x + 2.2, y + 0.5, cut + sign * 12.0));
                }
            }
        }
        // Melted, glowing rim around the cut, with drooping blobs.
        for (x, y, sx, sy) in [(0.0, h * 0.5, w + 1.0, 1.4), (0.0, -h * 0.5, w + 1.0, 1.4), (-w * 0.5, 0.0, 1.4, h), (w * 0.5, 0.0, 1.4, h)] {
            put(Cuboid::new(sx, sy, 0.8).into(), &melt, Transform::from_xyz(x, y, cut));
        }
        for k in 0..14 {
            let r = |j: i32| hash3(half, k, j, 77);
            let edge = if r(0) < 0.5 { Vec3::new((r(1) - 0.5) * w, if r(2) < 0.5 { h * 0.5 } else { -h * 0.5 }, cut) } else { Vec3::new(if r(2) < 0.5 { w * 0.5 } else { -w * 0.5 }, (r(1) - 0.5) * h, cut) };
            put(Sphere::new(0.5 + r(3) * 1.0).mesh().ico(1).unwrap(), &melt, Transform::from_translation(edge + Vec3::new(0.0, 0.0, -sign * r(4) * 1.5)).with_scale(Vec3::new(1.0, 1.0 + r(5) * 1.5, 1.0)));
        }
        // Escape pod bays along the flank: some empty, some still racked.
        for k in 0..3 {
            let z = cut + sign * (25.0 + k as f32 * 18.0);
            put(Cuboid::new(0.2, 4.5, 4.5).into(), &mats.hazard, Transform::from_xyz(w * 0.5 + 0.55, 0.0, z));
            if half == 0 || k == 1 {
                put(Capsule3d::new(1.6, 2.5).into(), &pod_mat, Transform::from_xyz(w * 0.5 + 0.2, 0.0, z).with_rotation(Quat::from_rotation_z(1.5708)));
            }
        }
        commands.spawn((PointLight { color: Color::srgb(1.0, 0.5, 0.2), intensity: 4.0e7, range: 90.0, ..default() }, Transform::from_xyz(0.0, 0.0, cut - sign * 6.0), ChildOf(hroot)));
        // Collision: every plate on its own, so beams and ships meet the real
        // hull, and the open cut stays open.
        let far = sign * len * 0.5;
        let mut plates = vec![
            (Vec3::new(0.0, h * 0.5, 0.0), Vec3::new(w * 0.5, 0.5, len * 0.5)),
            (Vec3::new(0.0, -h * 0.5, 0.0), Vec3::new(w * 0.5, 0.5, len * 0.5)),
            (Vec3::new(-w * 0.5, 0.0, 0.0), Vec3::new(0.5, h * 0.5, len * 0.5)),
            (Vec3::new(w * 0.5, 0.0, 0.0), Vec3::new(0.5, h * 0.5, len * 0.5)),
            (Vec3::new(0.0, 0.0, far), Vec3::new(w * 0.5, h * 0.5, 0.5)),
            (Vec3::new(0.0, 0.0, far + sign * 11.0), Vec3::new(w * 0.35, h * 0.35, 10.0)),
        ];
        for k in 0..4 {
            plates.push((Vec3::new(0.0, -h * 0.5 + 1.0 + k as f32 * 5.5, 0.0), Vec3::new(w * 0.5 - 0.5, 0.2, len * 0.5 - 1.0)));
        }
        for (c, half_ext) in plates {
            commands.spawn((Transform::from_translation(c), Collider { shape: Shape::Box(half_ext), owner: hroot }, ChildOf(hroot)));
        }
        // Walkable: the second and third decks, open to space at the cut, a
        // ladder between them. Dock across the gap.
        let levels = [-h * 0.5 + 1.0 + 5.5 + 0.2, -h * 0.5 + 1.0 + 11.0 + 0.2];
        let decks = wreck_interior(&mut commands, &mut meshes, &mut materials, &mats, hroot, half, sign, w, len, &levels, &melt);
        let out = Vec3::Z * -sign;
        let cut = -sign * len * 0.5;
        let zone_far = cut + out.z * 160.0;
        commands.entity(decks[0]).insert((
            Name::new("Liner Astraea"),
            crate::docking::DockingPort {
                fixed: None,
                landing: false,
                entry: Some((Vec3::new(0.0, 0.0, cut + out.z * 1.0), out)),
                zone: (Vec3::new(-60.0, -50.0, cut.min(zone_far)), Vec3::new(60.0, 50.0, cut.max(zone_far))),
                max_speed: 15.0,
                accepts: vec![crate::ship::HullClass::Freighter],
                occupant: None,
                extra: 0.0,
                theirs: 0.0,
            },
        ));
        commands.entity(decks[1]).insert(Name::new("Liner Astraea, upper deck"));
    }
    // A launched pod, tumbling away.
    commands.spawn((Mesh3d(meshes.add(Capsule3d::new(1.6, 2.5))), MeshMaterial3d(pod_mat), Transform::from_xyz(80.0, 30.0, 40.0), Drifter { vel: Vec3::new(2.0, 0.5, 1.0), spin: Vec3::new(0.2, 0.4, 0.1) }, ChildOf(root)));
    // The crew, spilling out of the cut: real people, drifting, long dead.
    for k in 0..14 {
        let r = |j: i32| hash3(k, j, 1, 55);
        let at = Vec3::new((r(0) - 0.5) * 40.0, (r(1) - 0.5) * 30.0, (r(2) - 0.5) * gap * 1.6);
        let sp = if r(12) < 0.8 { crate::bazaar::Species::Human } else { crate::bazaar::Species::Tessari };
        let d = crate::bazaar::spawn_person(&mut commands, &mut meshes, &mut materials, root, sp, at, r(10) * 6.0, 9000 + k);
        commands.entity(d).insert((
            Drifter { vel: Vec3::new(r(3) - 0.5, r(4) - 0.5, r(5) - 0.5) * 0.4, spin: Vec3::new(r(6) - 0.5, r(7) - 0.5, r(8) - 0.5) * 0.18 },
            Health { hp: 0.0, max: 40.0, since_hit: 99.0 },
            crate::rig::Frozen { floating: true },
            Transform::from_translation(at).with_rotation(Quat::from_euler(EulerRot::XYZ, r(9) * 6.0, r(10) * 6.0, 0.0)),
        ));
    }
    let _ = (&suit, &skin);

    // The green sphere.
    // Near-black green hull, plated (the kit's steel normal map), glossy.
    let green = materials.add(StandardMaterial {
        base_color: Color::srgb(0.05, 0.11, 0.07),
        normal_map_texture: mats.kit.get(1).map(|k| k.1.clone()),
        metallic: 0.8,
        perceptual_roughness: 0.22,
        clearcoat: 0.6,
        uv_transform: bevy::math::Affine2::from_scale(Vec2::splat(18.0)),
        ..default()
    });
    let band = materials.add(StandardMaterial { base_color: Color::srgb(0.03, 0.06, 0.04), normal_map_texture: mats.kit.get(1).map(|k| k.1.clone()), metallic: 0.9, perceptual_roughness: 0.35, ..default() });
    let green_glow = materials.add(StandardMaterial { base_color: Color::BLACK, emissive: LinearRgba::rgb(1.0, 12.0, 2.0), ..default() });
    let at = WRECK_POS + Vec3::new(-260.0, 140.0, 180.0);
    let globe = commands
        .spawn((
            Name::new("Green sphere"),
            Globe { target: None, retarget: 0.0, cycle: 4.0, dead_t: 0.0, glow: green_glow.clone(), last_hit: None, yours: false },
            Health::new(1500.0),
            Mesh3d(meshes.add(Sphere::new(40.0).mesh().uv(128, 64))),
            MeshMaterial3d(green.clone()),
            Transform::from_translation(at).looking_at(WRECK_POS, Vec3::Y),
            Poi::new("GREEN SPHERE", Color::srgb(0.3, 1.0, 0.4)),
            Scannable::new("UNKNOWN VESSEL", "Spherical. No transponder, no visible drive, no response on any band. It has been here a while.", 45.0),
        ))
        .id();
    commands.entity(globe).insert(Collider { shape: Shape::Sphere(40.0), owner: globe });
    // A hull sphere: shots fired inside the sphere don't hit its outer skin.
    commands.spawn((HitSphere { radius: 40.0, owner: globe }, crate::combat::HullSphere, Transform::default(), Visibility::default(), ChildOf(globe)));
    // Raised armour bands, each with a thin glowing seam along it (the
    // seams go dark when it dies).
    let band_mesh = meshes.add(Torus::new(39.6, 42.2).mesh().major_resolution(128).minor_resolution(12).build());
    let seam_mesh = meshes.add(Torus::new(42.0, 42.45).mesh().major_resolution(128).minor_resolution(6).build());
    for k in 0..6 {
        let a = k as f32 / 6.0 * std::f32::consts::PI;
        let rot = Quat::from_rotation_z(a) * Quat::from_rotation_x(1.5708);
        commands.spawn((Mesh3d(band_mesh.clone()), MeshMaterial3d(band.clone()), Transform::from_rotation(rot).with_scale(Vec3::new(1.0, 0.6, 1.0)), ChildOf(globe)));
        commands.spawn((Mesh3d(seam_mesh.clone()), MeshMaterial3d(green_glow.clone()), Transform::from_rotation(rot).with_scale(Vec3::new(1.0, 0.5, 1.0)), NotShadowCaster, ChildOf(globe)));
    }
    // An equatorial ridge.
    commands.spawn((Mesh3d(meshes.add(Torus::new(39.5, 42.5).mesh().major_resolution(128).build())), MeshMaterial3d(band.clone()), Transform::from_scale(Vec3::new(1.0, 0.5, 1.0)), ChildOf(globe)));
    // The eye: a recess of concentric iris rings round a glowing lens, where the beam leaves.
    for (k, r) in [14.0f32, 11.0, 8.0, 5.5].iter().enumerate() {
        let z = -40.0 + (14.0 - r) * 0.18 + 1.2;
        commands.spawn((Mesh3d(meshes.add(Torus::new(r - 1.2, *r).mesh().major_resolution(64).build())), MeshMaterial3d(if k % 2 == 0 { band.clone() } else { green.clone() }), Transform::from_xyz(0.0, 0.0, z * 0.98).with_rotation(Quat::from_rotation_x(1.5708)), ChildOf(globe)));
    }
    commands.spawn((Mesh3d(meshes.add(Sphere::new(4.6).mesh().uv(48, 24))), MeshMaterial3d(green_glow.clone()), Transform::from_xyz(0.0, 0.0, -37.4).with_scale(Vec3::new(1.0, 1.0, 0.5)), NotShadowCaster, ChildOf(globe)));
    // A crown of long spines round the eye, swept back.
    let spine = meshes.add(Cone { radius: 1.8, height: 26.0 }.mesh().resolution(12).build());
    for k in 0..9 {
        let a = k as f32 / 9.0 * std::f32::consts::TAU;
        let out = Vec3::new(a.cos(), a.sin(), -0.6).normalize();
        let base = out * 39.0;
        let dir = (out + Vec3::Z * 0.9).normalize();
        commands.spawn((Mesh3d(spine.clone()), MeshMaterial3d(band.clone()), Transform::from_translation(base + dir * 10.0).with_rotation(Quat::from_rotation_arc(Vec3::Y, dir)), ChildOf(globe)));
    }
    let scorch = materials.add(StandardMaterial { base_color: Color::srgb(0.2, 0.3, 0.1), emissive: LinearRgba::rgb(0.5, 6.0, 1.0), ..default() });
    let ray_mat = materials.add(StandardMaterial { base_color: Color::srgba(0.3, 1.0, 0.4, 0.7), emissive: LinearRgba::rgb(4.0, 40.0, 8.0), alpha_mode: AlphaMode::Add, unlit: true, ..default() });
    commands.spawn((
        Ray { timer: 4.0, scorch, blob: meshes.add(Sphere::new(1.6).mesh().ico(1).unwrap()) },
        Mesh3d(meshes.add(Cylinder::new(1.5, 1.0))),
        MeshMaterial3d(ray_mat),
        Transform::default(),
        Visibility::Hidden,
        NotShadowCaster,
        PointLight { color: Color::srgb(0.3, 1.0, 0.4), intensity: 0.0, range: 200.0, ..default() },
    ));
}

fn drift_bodies(time: Res<Time>, mut q: Query<(&Drifter, &mut Transform)>) {
    let dt = time.delta_secs();
    for (d, mut tf) in &mut q {
        tf.translation += d.vel * dt;
        tf.rotate(Quat::from_scaled_axis(d.spin * dt));
    }
}

/// How fast the green sphere can swing its beam (rad/s): ~5°/s, so about
/// 90 m/s of sideways speed at 1 km keeps you out of it.
const GLOBE_TURN: f32 = 0.09;
const FIRE_TIME: f32 = 2.5;
const CYCLE: f32 = 7.0;
const RANGE: f32 = 2500.0;

/// Picks a victim: the nearest ship in range, preferring whoever shot it last.
#[allow(clippy::type_complexity)]
fn globe_brain(
    time: Res<Time>,
    mut globe: Single<(&mut Globe, &mut Transform, &Health)>,
    traffic: Query<(Entity, &GlobalTransform, &Health), With<Traffic>>,
    ships: Query<(Entity, &GlobalTransform, &Ship), (Without<crate::station::Station>, Without<Sliced>)>,
    origin: Res<crate::origin::Origin>,
) {
    let (ref mut g, ref mut tf, hp) = *globe;
    if !hp.alive() || g.yours {
        g.target = None;
        return;
    }
    g.retarget -= time.delta_secs();
    if g.retarget <= 0.0 {
        g.retarget = 1.0;
        let me = tf.translation;
        let mut best: Option<(Entity, f32)> = None;
        let mut consider = |e: Entity, p: Vec3| {
            let d = p.distance(me);
            if d < RANGE && best.is_none_or(|(_, b)| d < b) {
                best = Some((e, d));
            }
        };
        for (e, gt, h) in &traffic {
            if h.alive() {
                consider(e, gt.translation());
            }
        }
        for (e, gt, s) in &ships {
            if !s.docked {
                consider(e, gt.translation());
            }
        }
        // Keep the current target while it's still in range: no flip-flopping.
        let keep = g.target.and_then(|t| traffic.get(t).map(|(_, gt, h)| (gt.translation(), h.alive())).ok().or(ships.get(t).ok().map(|(_, gt, s)| (gt.translation(), !s.docked))));
        g.target = match keep {
            Some((p, true)) if p.distance(me) < RANGE => g.target,
            _ => best.map(|b| b.0),
        };
    }
    let look_at = g
        .target
        .and_then(|t| traffic.get(t).map(|x| x.1.translation()).ok().or(ships.get(t).ok().map(|x| x.1.translation())))
        .unwrap_or(origin.here(WRECK_POS));
    // It turns slowly: a target crossing its view fast enough slips out of the beam.
    let want = Transform::from_translation(tf.translation).looking_at(look_at, Vec3::Y).rotation;
    tf.rotation = tf.rotation.rotate_towards(want, GLOBE_TURN * time.delta_secs());
}

/// The ray: at a target when it has one (burning it, and you if you're
/// aboard), otherwise idly carving up the wreck.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn sphere_ray(
    mut commands: Commands,
    time: Res<Time>,
    mut sfx: ResMut<crate::audio::SfxQueue>,
    mut damage: ResMut<crate::combat::DamageQueue>,
    mut attacks: ResMut<crate::combat::Attacks>,
    mut slices: ResMut<SliceQueue>,
    mut globe: Single<(Entity, &mut Globe, &GlobalTransform, &Health)>,
    mut ray: Single<(&mut Ray, &mut Transform, &mut Visibility, &mut PointLight)>,
    targets: Query<(&GlobalTransform, Option<&crate::physics::HullRadius>, Option<&Traffic>)>,
    mut ships: Query<&mut Ship>,
    colliders: Query<(&Collider, &GlobalTransform)>,
    (hulls, origin): (Query<(), Or<(With<crate::law::ShipHull>, With<Traffic>)>>, Res<crate::origin::Origin>),
    (mouse, pilot): (Res<ButtonInput<MouseButton>>, Single<(&crate::player::Player, &ChildOf)>),
) {
    let dt = time.delta_secs();
    let (globe_e, ref mut g, ggt, ghp) = *globe;
    let (ref mut r, ref mut tf, ref mut vis, ref mut light) = *ray;
    if !ghp.alive() && !g.yours {
        g.last_hit = None;
        **vis = Visibility::Hidden;
        light.intensity = 0.0;
        return;
    }
    let from = ggt.transform_point(Vec3::new(0.0, 0.0, -40.0));
    let mut hit_point: Option<(Vec3, Option<Entity>)> = None;
    if g.yours {
        // Yours: the beam fires where the sphere faces, while you hold fire.
        let (p, seat) = *pilot;
        if p.mode == crate::player::Mode::Piloting && seat.parent() == globe_e && mouse.pressed(MouseButton::Left) {
            let dir = ggt.forward().as_vec3();
            let far = from + dir * RANGE * 1.2;
            match beam_block(from, far, &colliders, globe_e) {
                Some((end, victim)) => {
                    hit_point = Some((end, Some(victim)));
                    damage.0.push((victim, 70.0 * dt));
                    attacks.0.push((victim, globe_e, 70.0 * dt));
                    // Held on one ship long enough, it cuts it in two.
                    if hulls.contains(victim) {
                        g.cycle = match g.last_hit {
                            Some((v, _)) if v == victim => g.cycle + dt,
                            _ => 0.0,
                        };
                        g.last_hit = Some((victim, end));
                        if g.cycle > FIRE_TIME {
                            slices.0.push((victim, end, dir, true));
                            g.cycle = 0.0;
                            g.last_hit = None;
                        }
                    } else {
                        g.last_hit = None;
                    }
                }
                None => {
                    hit_point = Some((far, None));
                    g.last_hit = None;
                }
            }
        }
    } else if let Some(t) = g.target {
        let before = g.cycle;
        g.cycle = (g.cycle + dt) % CYCLE;
        // A full burst on the same ship cuts it in two where the beam was.
        if before < FIRE_TIME && g.cycle >= FIRE_TIME {
            if let Some((victim, at)) = g.last_hit.take() {
                {
                    // Whatever took the whole burst (the target, or a ship in the way).
                    slices.0.push((victim, at, (at - from).normalize_or(Vec3::Z), true));
                }
            }
        }
        if g.cycle < FIRE_TIME {
            if targets.contains(t) {
                // The beam goes where the sphere is facing (it can't snap onto
                // you), and stops at the first real surface in its way: hide
                // behind the derelict, a big ship or a rock and it can't reach you.
                let dir = ggt.forward().as_vec3();
                let far = from + dir * RANGE * 1.2;
                match beam_block(from, far, &colliders, globe_e) {
                    Some((end, victim)) => {
                        hit_point = Some((end, Some(victim)));
                        // Burn whatever it hit.
                        damage.0.push((victim, 70.0 * dt));
                        attacks.0.push((victim, globe_e, 70.0 * dt));
                        // Only ships get cut in two (not the derelict, not rocks).
                        g.last_hit = hulls.contains(victim).then_some((victim, end));
                        // The beam shoves ships.
                        if let Ok(mut s) = ships.get_mut(victim) {
                            s.vel += dir * 4.0 * dt;
                            s.ang_vel += Vec3::new(0.3, 0.2, 0.1) * dt;
                        }
                    }
                    None => {
                        // Missed: the beam runs on into space.
                        hit_point = Some((far, None));
                        g.last_hit = None;
                    }
                }
            }
        }
    } else {
        // Idle: sweep the wreck now and then.
        r.timer -= dt;
        if r.timer <= 0.0 {
            r.timer = 18.0 + hash3(time.elapsed_secs() as i32, 0, 0, 2) * 20.0;
        }
        if r.timer < 3.0 {
            let k = 1.0 - r.timer / 3.0;
            // Across the bow half's flank (wreck space), so it lands on hull.
            let wreck = Transform::from_translation(origin.here(WRECK_POS)).with_rotation(wreck_rot());
            let aim = wreck.transform_point(Vec3::new((k - 0.5) * 26.0, 4.0 + (k * 9.0).sin() * 3.0, -95.0 + (k * 5.0).cos() * 12.0));
            let far = from + (aim - from) * 1.4;
            hit_point = beam_block(from, far, &colliders, globe_e).map(|(p, v)| (p, Some(v)));
        }
    }
    let Some((target, victim)) = hit_point else {
        **vis = Visibility::Hidden;
        light.intensity = 0.0;
        return;
    };
    let len = from.distance(target);
    **vis = Visibility::Inherited;
    tf.translation = (from + target) * 0.5;
    tf.rotation = Quat::from_rotation_arc(Vec3::Y, (target - from) / len);
    tf.scale = Vec3::new(1.0 + (time.elapsed_secs() * 40.0).sin() * 0.2, len, 1.0);
    light.intensity = 6.0e8;
    // Melt marks only where it actually hit something.
    if victim.is_some() && (time.elapsed_secs() * 8.0).fract() < dt * 8.0 {
        // Melt scars: stuck to whatever got hit, cooling over time.
        let on_ship = victim.is_some_and(|v| hulls.contains(v));
        let mut scar = commands.spawn((Scar(if on_ship { 6.0 } else { 8.0 }), Mesh3d(r.blob.clone()), MeshMaterial3d(r.scorch.clone()), NotShadowCaster));
        match victim.filter(|v| targets.contains(*v)).and_then(|v| targets.get(v).ok().map(|x| (v, x.0))) {
            Some((v, vgt)) => {
                scar.insert((Transform::from_translation(vgt.affine().inverse().transform_point3(target)).with_scale(Vec3::splat(0.4)), ChildOf(v)));
            }
            None => {
                scar.insert(Transform::from_translation(target));
            }
        }
        // (Heard only by whoever's aboard what it's cutting.)
        if let Some(v) = victim {
            sfx.play_on(crate::audio::Sfx::Hull, target, 3.0, v);
        }
    }
}

/// A drifting half of a sliced ship (walkable, and dockable if it kept the airlock).
#[derive(Component)]
pub struct Wreck;

fn fade_scars(
    mut commands: Commands,
    time: Res<Time>,
    mut q: Query<(Entity, &mut Scar, Option<&mut Transform>)>,
    player: Single<&ChildOf, With<crate::player::Player>>,
    children: Query<&Children>,
) {
    for (e, mut s, tf) in &mut q {
        s.0 -= time.delta_secs();
        // Melt marks cool and shrink away (wreck halves, on long timers, don't).
        if s.0 < 10.0 {
            if let Some(mut tf) = tf {
                tf.scale *= 1.0 - (time.delta_secs() * 0.35).min(0.5);
            }
        }
        // Never pull a wreck out from under you (or a ship docked to it).
        let occupied = player.parent() == e || children.iter_descendants(e).any(|c| c == player.parent());
        if s.0 <= 0.0 && !occupied {
            commands.entity(e).despawn();
        }
    }
}

/// Who an armed ship should be fighting: (position, velocity, orbit radius).
fn enemy_of(t: &Traffic, me: Vec3, law: &crate::law::Law, you: &crate::law::PlayerVessel, globe: Vec3, globe_alive: bool) -> Option<(Vec3, Vec3, f32)> {
    if !t.armed {
        return None;
    }
    if law.space > 0.0 {
        if let Some((_, p, v)) = you.0 {
            if p.distance(me) < 9000.0 {
                return Some((p, v, 300.0));
            }
        }
    }
    (globe_alive && me.distance(globe) < 6000.0).then_some((globe, Vec3::ZERO, 700.0))
}

/// Who's out to kill you: the sphere, unless it's yours, and the patrol
/// cutters, while they're after you.
fn list_threats(
    threats: Option<ResMut<crate::combat::Threats>>,
    globe: Query<(&GlobalTransform, &Health, &Globe), Without<Traffic>>,
    law: Res<crate::law::Law>,
    q: Query<(&Traffic, &GlobalTransform, &Health)>,
) {
    let Some(mut threats) = threats else { return };
    threats.0.clear();
    for (gt, hp, g) in &globe {
        if hp.alive() && !g.yours {
            threats.0.push((gt.translation(), Vec3::ZERO, 40.0));
        }
    }
    if law.space > 0.0 {
        for (t, gt, hp) in &q {
            if t.armed && hp.alive() {
                threats.0.push((gt.translation(), t.vel, t.len * 0.3));
            }
        }
    }
}

/// Patrol cutters fire on the sphere when they're lined up on it.
fn traffic_guns(
    mut commands: Commands,
    time: Res<Time>,
    bullets: Option<Res<crate::projectile::BulletAssets>>,
    mut sfx: ResMut<crate::audio::SfxQueue>,
    globe: Single<(&Transform, &Health, &Globe), Without<Traffic>>,
    law: Res<crate::law::Law>,
    you: Res<crate::law::PlayerVessel>,
    mut q: Query<(Entity, &mut Traffic, &Transform, &Health), Without<crate::netsync::Puppet>>,
) {
    let Some(bullets) = bullets else { return };
    let (gtf, ghp, gg) = *globe;
    let globe_hostile = ghp.alive() && !gg.yours;
    for (e, mut t, tf, hp) in &mut q {
        t.cool -= time.delta_secs();
        if !t.armed || !hp.alive() || t.cool > 0.0 {
            continue;
        }
        let Some((enemy, enemy_vel, _)) = enemy_of(&t, tf.translation, &law, &you, gtf.translation, globe_hostile) else { continue };
        // Lead a moving target.
        let dist = enemy.distance(tf.translation);
        let aim = enemy + (enemy_vel - t.vel) * (dist / 900.0);
        let to = aim - tf.translation;
        if dist > 1800.0 || to.normalize().dot(tf.forward().as_vec3()) < 0.93 {
            continue;
        }
        t.cool = 0.35;
        for x in [-7.0f32, 7.0] {
            let from = tf.transform_point(Vec3::new(x, 0.0, -10.0));
            let dir = (aim - from).normalize();
            let shell = crate::projectile::fire_carried(&mut commands, &bullets, None, from, dir * 900.0, t.vel, 6.0, Some(e), true);
            commands.entity(shell).insert(crate::projectile::Blast(6.0));
        }
        sfx.play_on(crate::audio::Sfx::Driver, tf.translation, 1.5, e);
    }
}

/// When the sphere finally breaks: a chain of blasts, its light goes out, and
/// after a long while something like it is back.
fn globe_death(
    time: Res<Time>,
    mut booms: ResMut<crate::ordnance::Explosions>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut globe: Single<(&mut Globe, &Transform, &mut Health)>,
) {
    let (ref mut g, tf, ref mut hp) = *globe;
    if hp.alive() || g.yours {
        return;
    }
    let dt = time.delta_secs();
    let before = g.dead_t;
    g.dead_t += dt;
    if g.dead_t < 4.0 && (g.dead_t * 4.0).floor() != (before * 4.0).floor() {
        let k = (g.dead_t * 4.0) as i32;
        let o = Vec3::new(hash3(k, 1, 2, 9) - 0.5, hash3(k, 2, 2, 9) - 0.5, hash3(k, 3, 2, 9) - 0.5).normalize_or(Vec3::Y) * 40.0;
        booms.0.push((tf.translation + o, 45.0, 0.0, None));
    }
    if let Some(m) = materials.get_mut(&g.glow) {
        let k = if g.dead_t < 300.0 { 0.02 } else { 1.0 };
        m.emissive = LinearRgba::rgb(1.0 * k, 12.0 * k, 2.0 * k);
    }
    if g.dead_t > 300.0 {
        hp.hp = hp.max;
        g.dead_t = 0.0;
    }
}

// ---------------------------------------------------------------------------
// Cutting ships in two
// ---------------------------------------------------------------------------

/// Splits one mesh piece (world transform `w`, mesh-space box `aabb`) by the
/// plane through `p` with normal `n`. Pieces that straddle the cut along one of
/// their own axes are clipped at it (by shrinking them along that axis), and a
/// thin glowing slab marks each cut face. Returns (world transform, side, is cap).
fn cut_piece(w: &GlobalTransform, aabb: Option<&bevy::camera::primitives::Aabb>, p: Vec3, n: Vec3) -> Vec<(Transform, f32, bool)> {
    let (scale, rot, trans) = w.to_scale_rotation_translation();
    let whole = Transform { translation: trans, rotation: rot, scale };
    let Some(aabb) = aabb else {
        return vec![(whole, (trans - p).dot(n).signum(), false)];
    };
    let c = Vec3::from(aabb.center);
    let h = Vec3::from(aabb.half_extents);
    let center = w.transform_point(c);
    let d = (center - p).dot(n);
    let axes = [rot * Vec3::X, rot * Vec3::Y, rot * Vec3::Z];
    let lens = [h.x * scale.x, h.y * scale.y, h.z * scale.z];
    let reach: f32 = (0..3).map(|i| axes[i].dot(n).abs() * lens[i]).sum();
    if d.abs() >= reach {
        return vec![(whole, d.signum(), false)];
    }
    // Clip along the piece's axis that runs most nearly across the cut.
    let i = (0..3).max_by(|a, b| axes[*a].dot(n).abs().total_cmp(&axes[*b].dot(n).abs())).unwrap();
    let a = axes[i];
    let an = a.dot(n);
    if an.abs() < 0.8 || lens[i] < 1e-3 {
        return vec![(whole, d.signum(), false)];
    }
    let l = lens[i];
    let t0 = (-d / an).clamp(-l, l);
    let mut out = Vec::new();
    let span = |lo: f32, hi: f32, cap: bool, out: &mut Vec<(Transform, f32, bool)>| {
        if hi - lo < 1e-3 {
            return;
        }
        let mid = (lo + hi) * 0.5;
        let mut s = scale;
        s[i] = scale[i] * (hi - lo) / (2.0 * l);
        if cap {
            for k in 0..3 {
                if k != i {
                    s[k] *= 1.04;
                }
            }
        }
        let world_center = center + a * mid;
        let t = world_center - rot * (s * c);
        let side = (d + mid * an).signum();
        out.push((Transform { translation: t, rotation: rot, scale: s }, side, cap));
    };
    span(-l, t0, false, &mut out);
    span(t0, l, false, &mut out);
    let cap = 0.18_f32.min(l);
    span((t0 - cap).max(-l), t0, true, &mut out);
    span(t0, (t0 + cap).min(l), true, &mut out);
    out
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn slice_ships(
    mut commands: Commands,
    time: Res<Time>,
    mut slices: ResMut<SliceQueue>,
    mut booms: ResMut<crate::ordnance::Explosions>,
    mut damage: ResMut<crate::combat::DamageQueue>,
    mut attacks: ResMut<crate::combat::Attacks>,
    mut harm: ResMut<crate::law::LastHarm>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut melt: Local<Option<Handle<StandardMaterial>>>,
    children: Query<&Children>,
    // Rigid meshes only: animated bodies (crew) can't be copied without their skeleton.
    // (Including far interiors' meshes that were put aside: see `ship::far_interiors`.)
    pieces: Query<(Option<&Mesh3d>, Option<&crate::ship::StowedMesh>, &MeshMaterial3d<StandardMaterial>, &GlobalTransform, Option<&bevy::camera::primitives::Aabb>), Without<bevy::mesh::skinning::SkinnedMesh>>,
    mut victims: Query<(&GlobalTransform, Option<&mut Ship>, Option<&mut Traffic>, Option<&mut Health>, &mut Visibility)>,
    walkable: Query<(&crate::ship::Deck, Option<&crate::docking::DockingPort>)>,
    player: Single<(Entity, &ChildOf), With<crate::player::Player>>,
    (globe, is_ship, parents, player_tf): (Single<Entity, With<Globe>>, Query<(), With<Ship>>, Query<&ChildOf>, Option<Single<&Transform, With<crate::player::Player>>>),
) {
    let melt = melt
        .get_or_insert_with(|| materials.add(StandardMaterial { base_color: Color::srgb(0.4, 0.15, 0.05), emissive: LinearRgba::rgb(14.0, 4.0, 0.8), ..default() }))
        .clone();
    let (pe, pdeck) = *player;
    let aboard = crate::player::vessel_of(pdeck.parent(), &is_ship, &parents);
    // Debug: BTF_SLICE=<seconds> cuts your ship apart at that time.
    if let Some(at_t) = std::env::var("BTF_SLICE").ok().and_then(|v| v.parse::<f32>().ok()) {
        let now = time.elapsed_secs();
        if now >= at_t && now - time.delta_secs() < at_t {
            // Your ship, or the traffic ship you're standing in.
            if let Some(v) = aboard.or(Some(pdeck.parent()).filter(|d| victims.get(*d).is_ok())) {
                if let Ok((gt, ..)) = victims.get(v) {
                    slices.0.push((v, gt.translation() + gt.right().as_vec3() * 2.0, gt.left().as_vec3(), true));
                }
            }
        }
    }
    for (victim, at, beam, by_sphere) in slices.0.drain(..) {
        let Ok((vgt, ship, traffic, hp, mut vis)) = victims.get_mut(victim) else { continue };
        if *vis == Visibility::Hidden {
            continue;
        }
        // Cut across the hull's length, through where the beam was.
        let n = vgt.forward().as_vec3();
        let vel = ship.as_ref().map(|s| s.vel).or(traffic.as_ref().map(|t| t.vel)).unwrap_or(Vec3::ZERO);
        let skip: Vec<Entity> = std::iter::once(pe).chain(children.iter_descendants(pe)).collect();
        let mut halves = [Entity::PLACEHOLDER; 2];
        // Each half keeps the ship's own frame, so its deck still lines up:
        // the floor (and anything else walkable) on its side of the cut.
        let frame = vgt.compute_transform();
        let cut_z = vgt.affine().inverse().transform_point3(at).z;
        let deck = walkable.get(victim).ok();
        let player_local = player_tf.as_ref().map(|t| t.translation.z);
        for (k, side) in [-1.0f32, 1.0].into_iter().enumerate() {
            // side -1 = the bow half (toward local -Z), +1 = the stern.
            let spin = beam.cross(n).normalize_or(Vec3::X) * 0.02 * side + Vec3::new(0.0, 0.006 * side, 0.0);
            let mut e = commands.spawn((
                Name::new("Ship half"),
                Drifter { vel: vel + n * side * 1.2 + beam * 0.6, spin },
                Wreck,
                Scar(900.0),
                frame,
                Visibility::default(),
                crate::moon::NoAir,
            ));
            if let Some((d, port)) = deck {
                let keep = |r: &Rect| -> Option<Rect> {
                    let (lo, hi) = if side < 0.0 { (r.min.y, r.max.y.min(cut_z)) } else { (r.min.y.max(cut_z), r.max.y) };
                    (hi - lo > 0.3).then(|| Rect::new(r.min.x, lo, r.max.x, hi))
                };
                let mut half = d.clone();
                half.chairs.clear();
                half.floors.clear();
                half.ceilings.clear();
                for (r, c) in d.floors.iter().zip(&d.ceilings) {
                    if let Some(r) = keep(r) {
                        half.floors.push(r);
                        half.ceilings.push(*c);
                    }
                }
                e.insert(half);
                // The half with the airlock can still be docked with.
                if let Some(p) = port.filter(|p| p.entry.is_some_and(|(pt, _)| (pt.z < cut_z) == (side < 0.0))) {
                    let mut p = p.clone();
                    p.occupant = None;
                    p.max_speed = 20.0;
                    e.insert(p);
                }
            }
            halves[k] = e.id();
        }
        // Anyone walking around inside ends up on their half (same frame, same spot).
        if pdeck.parent() == victim && player_local.is_some() {
            let z = player_local.unwrap();
            commands.entity(pe).insert(ChildOf(halves[if z < cut_z { 0 } else { 1 }]));
        }
        for e in children.iter_descendants(victim) {
            if skip.contains(&e) {
                continue;
            }
            let Ok((live, stowed, mat, gt, aabb)) = pieces.get(e) else { continue };
            let Some(mesh) = live.map(|m| m.0.clone()).or_else(|| stowed.map(|s| s.0.clone())) else { continue };
            for (world, side, cap) in cut_piece(gt, aabb, at, n) {
                let half = halves[if side < 0.0 { 0 } else { 1 }];
                commands.spawn((
                    Mesh3d(mesh.clone()),
                    MeshMaterial3d(if cap { melt.clone() } else { mat.0.clone() }),
                    GlobalTransform::from(world).reparented_to(vgt),
                    ChildOf(half),
                ));
            }
        }
        booms.0.push((at, 12.0, 0.0, None));
        *vis = Visibility::Hidden;
        if let Some(mut t) = traffic {
            // Gone; a replacement arrives in a minute.
            t.dead_t = 60.0;
            if let Some(mut h) = hp {
                h.hp = 0.0;
            }
        } else if let Some(mut s) = ship {
            s.vel = Vec3::ZERO;
            let crew = aboard == Some(victim);
            if crew {
                damage.0.push((pe, 10_000.0));
                if by_sphere {
                    attacks.0.push((pe, *globe, 10_000.0));
                } else {
                    harm.0 = "WENT DOWN WITH YOUR SHIP".into();
                }
            }
            commands.entity(victim).insert(Sliced { t: 0.0, crew, by_sphere });
        }
    }
}

/// Your ship comes back once you do (or after a minute, if you weren't in
/// it), well clear of the sphere.
fn restore_sliced(
    mut commands: Commands,
    time: Res<Time>,
    status: Res<crate::moon::MoonStatus>,
    globe: Single<&Transform, (With<Globe>, Without<Sliced>)>,
    mut ships: Query<(Entity, &mut Sliced, &mut Transform, &mut Visibility, Option<&mut Health>)>,
) {
    for (e, mut s, mut tf, mut vis, hp) in &mut ships {
        s.t += time.delta_secs();
        let ready = if s.crew { s.t > 1.0 && status.player_dead_t == 0.0 } else { s.t > 60.0 };
        if !ready {
            continue;
        }
        if s.by_sphere {
            let away = (tf.translation - globe.translation).normalize_or(Vec3::Z);
            tf.translation = globe.translation + away * (RANGE + 1500.0);
        }
        if let Some(mut hp) = hp {
            hp.hp = hp.max;
        }
        *vis = Visibility::Inherited;
        commands.entity(e).remove::<Sliced>();
    }
}

/// First collider the beam from `from` to `to` runs into: (point, owner).
fn beam_block(from: Vec3, to: Vec3, colliders: &Query<(&Collider, &GlobalTransform)>, skip: Entity) -> Option<(Vec3, Entity)> {
    let d = to - from;
    let len = d.length();
    if len < 1.0 {
        return None;
    }
    let dir = d / len;
    let mut best: Option<(f32, Entity)> = None;
    for (c, gt) in colliders {
        if c.owner == skip {
            continue;
        }
        let k = gt.scale().max_element();
        let bound = k * match c.shape {
            Shape::Sphere(r) => r,
            Shape::Ellipsoid(e) => e.max_element(),
            Shape::Torus { major, minor } => major + minor,
            Shape::Box(h) => h.length(),
            Shape::Tube { outer, half_len, .. } => outer.max(half_len) * 1.5,
            Shape::Planet(_) => continue,
        };
        let centre = gt.translation();
        let along = (centre - from).dot(dir).clamp(0.0, len);
        if (from + dir * along).distance(centre) > bound {
            continue;
        }
        // March through the part of the beam inside this collider's bounds.
        let (t0, t1) = ((along - bound).max(0.0), (along + bound).min(len));
        let step = (bound * 0.08).clamp(0.4, 6.0);
        let mut t = t0;
        while t <= t1 && best.is_none_or(|(b, _)| t < b) {
            if penetrate_world(c, gt, from + dir * t, 0.3).is_some() {
                best = Some((t, c.owner));
                break;
            }
            t += step;
        }
    }
    best.map(|(t, o)| (from + dir * t, o))
}

#[derive(Component)]
struct GlobeBar;

/// The sphere's hull, on screen while you're anywhere near it.
fn globe_bar(
    mut commands: Commands,
    mut bar: Query<(&mut Text, &mut Visibility), With<GlobeBar>>,
    globe: Single<(&GlobalTransform, &Health, &Globe)>,
    camera: Single<&GlobalTransform, With<crate::player::PlayerCamera>>,
) {
    let Ok((mut text, mut vis)) = bar.single_mut() else {
        commands.spawn((
            GlobeBar,
            Text::new(""),
            TextFont { font_size: 16.0, ..default() },
            TextColor(Color::srgb(0.4, 1.0, 0.5)),
            Node { position_type: PositionType::Absolute, top: px(120), left: percent(38), ..default() },
            Visibility::Hidden,
        ));
        return;
    };
    let (gt, hp, g) = *globe;
    let near = gt.translation().distance(camera.translation()) < 6000.0 && hp.alive() && !g.yours;
    vis.set_if_neq(if near { Visibility::Inherited } else { Visibility::Hidden });
    if near {
        let f = hp.hp / hp.max;
        let n = (f * 20.0).round() as usize;
        let s = format!("UNKNOWN VESSEL  [{}{}] {:.0}%", "|".repeat(n), ".".repeat(20 - n), f * 100.0);
        if text.0 != s {
            text.0 = s;
        }
    }
}

/// Your ships have hulls now: when one gives out, it breaks apart.
fn wreck_ships(
    mut slices: ResMut<SliceQueue>,
    ships: Query<(Entity, &Health, &GlobalTransform, &Visibility), (With<crate::law::ShipHull>, Without<Sliced>)>,
) {
    for (e, hp, gt, vis) in &ships {
        if !hp.alive() && *vis != Visibility::Hidden && !slices.0.iter().any(|s| s.0 == e) {
            slices.0.push((e, gt.translation(), gt.right().as_vec3(), false));
        }
    }
}

impl Traffic {
    /// Floating origin moved: the route moves with the world.
    pub fn shift(&mut self, by: Vec3) {
        for p in &mut self.route {
            *p += by;
        }
    }
    /// Back in one piece (after you respawn aboard it).
    pub fn revive(&mut self) {
        self.dead_t = 0.0;
        self.wait = 2.0;
    }

    pub fn is_armed(&self) -> bool {
        self.armed
    }

    /// Hold position this frame (stopped, no velocity).
    pub fn hold(&mut self) {
        self.wait = self.wait.max(0.05);
        self.vel = Vec3::ZERO;
    }
}

/// Each hull model's width (from its converted size), scaled to `len`.
fn hull_width(model: &str, len: f32) -> f32 {
    let ratio = match model {
        "fighterjet/fighterjet" => 9.6 / 24.0,
        "ships/cruiser01" => 61.5 / 90.0,
        "ships/cruiser03" => 52.9 / 95.0,
        "ships/carrier01" => 181.0 / 240.0,
        "ships/carrier03" => 175.0 / 260.0,
        "ships/destroyer01" => 59.5 / 70.0,
        "ships/destroyer03" => 16.8 / 75.0,
        "ships/frigate01" => 24.1 / 45.0,
        "ships/frigate03" => 32.4 / 42.0,
        "ships/corvette01" => 16.7 / 22.0,
        "ships/corvette03" => 12.1 / 20.0,
        _ => 0.4,
    };
    ratio * len
}

/// The halved liner's two walkable decks (deck-local, floor at y = 0): a spine
/// corridor running back from the cut, rooms both sides of it (cabins, a
/// lounge, galley, medbay, stores, washrooms; the bridge in the bow, the
/// reactor in the stern), a ladder between the decks, the frozen dead.
#[allow(clippy::too_many_arguments)]
fn wreck_interior(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    m: &Mats,
    hroot: Entity,
    half: i32,
    sign: f32,
    w: f32,
    len: f32,
    levels: &[f32; 2],
    melt: &Handle<StandardMaterial>,
) -> [Entity; 2] {
    use crate::ship::{door, Builder, Deck, Hatch, Style};
    let decks = levels.map(|y| commands.spawn((Transform::from_xyz(0.0, y, 0.0), Visibility::default(), crate::moon::NoAir, ChildOf(hroot))).id());
    let reactor = materials.add(StandardMaterial { base_color: Color::BLACK, emissive: LinearRgba::rgb(1.0, 3.0, 8.0), ..default() });
    let cut = -sign * len * 0.5;
    let hx = w * 0.5 - 0.6;
    let z = |d: f32| cut + sign * d;
    let zr = |d0: f32, d1: f32| (z(d0).min(z(d1)), z(d0).max(z(d1)));
    const SEG: f32 = 8.0;
    let nseg = ((len - 10.0) / SEG) as i32;
    let reach = 6.0 + nseg as f32 * SEG;
    let ladder_seg = nseg / 2;
    let mut bodies: Vec<(Entity, Vec3, f32, i32)> = Vec::new();
    for (li, &deck_e) in decks.iter().enumerate() {
        let r = |k: i32| hash3(half * 10 + li as i32, k, 3, 909);
        let mut b = Builder { c: &mut *commands, meshes: &mut *meshes, parent: deck_e, deck: Deck::default(), height: 4.8, style: Style::from(m) };
        // The spine corridor, open to space at the cut, a few emergency lights.
        let (c0, c1) = zr(0.0, reach);
        b.room(-1.5, 1.5, c0, c1, m);
        b.wall_x(z(reach), -hx, hx, &[], m);
        let mut d = 8.0;
        while d < reach - 4.0 {
            if r(d as i32) < 0.6 {
                let e = b.mesh(Cuboid::new(0.5, 0.08, 0.5), &m.red_light, Transform::from_xyz(0.0, 4.75, z(d)));
                b.c.entity(e).insert(NotShadowCaster);
                b.point_light(Vec3::new(0.0, 4.2, z(d)), Color::srgb(1.0, 0.25, 0.15), 30_000.0, 9.0, false);
            }
            d += 12.0;
        }
        // The first six metres are torn open: twisted panels, molten edges.
        let (oa, ob) = zr(0.0, 6.0);
        b.room(-hx, -1.5, oa, ob, m);
        b.room(1.5, hx, oa, ob, m);
        for k in 0..7 {
            let p = Vec3::new((r(40 + k) - 0.5) * 2.0 * hx, 0.05, z(0.5 + r(50 + k) * 5.0));
            b.mesh(Cuboid::new(1.0 + r(60 + k) * 2.0, 0.06, 0.6 + r(70 + k)), &m.wall_dark, Transform::from_translation(p).with_rotation(Quat::from_euler(EulerRot::XYZ, (r(80 + k) - 0.5) * 0.6, r(90 + k) * 6.0, (r(95 + k) - 0.5) * 0.5)));
            b.mesh(Sphere::new(0.2 + r(99 + k) * 0.25).mesh().ico(1).unwrap(), melt, Transform::from_xyz((r(30 + k) - 0.5) * 2.0 * hx, 0.0, z(0.15)).with_scale(Vec3::new(1.0, 0.4, 1.0)));
        }
        for s in [-1.0f32, 1.0] {
            let (xa, xb) = if s < 0.0 { (-hx, -1.5) } else { (1.5, hx) };
            // u: from the corridor wall out to the hull; v: along the room.
            let px = |u: f32| s * (1.5 + u);
            let mut doors = Vec::new();
            for k in 0..nseg {
                let d0 = 6.0 + k as f32 * SEG;
                let (za, zb) = zr(d0, d0 + SEG);
                b.room(xa, xb, za, zb, m);
                if k > 0 || r(k) < 0.4 {
                    b.wall_x(z(d0), xa, xb, &[], m);
                }
                let mid = z(d0 + SEG * 0.5);
                doors.push(door(mid - 0.6, mid + 0.6));
                // Box helper in room space: u0..u1 across, y, v0..v1 along.
                let rb = |u0: f32, u1: f32, y0: f32, y1: f32, v0: f32, v1: f32| {
                    let (x0, x1) = (px(u0).min(px(u1)), px(u0).max(px(u1)));
                    let (q0, q1) = (z(d0 + v0).min(z(d0 + v1)), z(d0 + v0).max(z(d0 + v1)));
                    (Vec3::new(x0, y0, q0), Vec3::new(x1, y1, q1))
                };
                let at = |u: f32, y: f32, v: f32| Vec3::new(px(u), y, z(d0 + v));
                let wall_rot = Quat::from_rotation_y(-s * std::f32::consts::FRAC_PI_2);
                let last = k == nseg - 1;
                let kind = if k == ladder_seg && s > 0.0 {
                    "ladder"
                } else if half == 0 && li == 1 && last {
                    "bridge"
                } else if half == 1 && k >= nseg - 2 {
                    "engineering"
                } else {
                    ["cabin", "cabin", "cabin", "lounge", "galley", "medbay", "stores", "washroom"][(r(k * 2 + s as i32 + 7) * 8.0) as usize % 8]
                };
                match kind {
                    "ladder" => {
                        // A ladder up the hull-side wall, and a hatch through the deckhead.
                        for side in [-0.3f32, 0.3] {
                            b.mesh(Cuboid::new(0.06, 4.8, 0.06), &m.trim, Transform::from_translation(at(12.6, 2.4, SEG * 0.5 + side)));
                        }
                        let mut y = 0.3;
                        while y < 4.7 {
                            b.mesh(Cuboid::new(0.05, 0.04, 0.6), &m.trim, Transform::from_translation(at(12.6, y, SEG * 0.5)));
                            y += 0.32;
                        }
                        b.mesh(Cuboid::new(1.2, 0.05, 1.2), &m.hazard, Transform::from_translation(at(12.2, if li == 0 { 4.78 } else { 0.01 }, SEG * 0.5)));
                        let (label, target) = if li == 0 { ("CLIMB THE LADDER UP", decks[1]) } else { ("CLIMB THE LADDER DOWN", decks[0]) };
                        b.deck.hatches.push(Hatch { pos: at(12.0, 0.0, SEG * 0.5), label, target: Some(target), arrive: at(11.0, 0.0, SEG * 0.5) });
                        b.point_light(at(10.0, 4.0, SEG * 0.5), Color::srgb(1.0, 0.85, 0.5), 60_000.0, 8.0, false);
                    }
                    "bridge" => {
                        let (lo, hi) = rb(0.5, 12.6, 0.0, 0.9, SEG - 1.2, SEG - 0.2);
                        b.solid(lo, hi, &m.hull_dark, 1.0);
                        for j in 0..4 {
                            let sm = if j % 2 == 0 { &m.green_screen } else { &m.amber_screen };
                            b.screen(at(1.5 + j as f32 * 3.0, 1.1, SEG - 0.7), Vec2::new(0.8, 0.45), sm, Quat::from_rotation_x(-0.5 * sign));
                            let c = at(1.5 + j as f32 * 3.0, 0.0, SEG - 2.2);
                            b.mesh(Cuboid::new(0.55, 0.1, 0.55), &m.fabric, Transform::from_translation(c + Vec3::Y * 0.5));
                            b.mesh(Cuboid::new(0.55, 0.7, 0.08), &m.fabric, Transform::from_translation(c + Vec3::new(0.0, 0.9, sign * 0.27)));
                            b.deck.circles.push((c.xz(), 0.35));
                        }
                    }
                    "engineering" => {
                        let c = at(7.0, 2.4, SEG * 0.5);
                        b.mesh(Cylinder::new(1.1, 4.8), &reactor, Transform::from_translation(c));
                        b.deck.circles.push((c.xz(), 1.4));
                        for j in 0..3 {
                            b.mesh(Cylinder::new(0.15, SEG), &m.trim, Transform::from_translation(at(12.5, 1.0 + j as f32 * 1.2, SEG * 0.5)).with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)));
                        }
                        b.point_light(c + Vec3::new(0.0, 1.5, 0.0), Color::srgb(0.4, 0.6, 1.0), 120_000.0, 12.0, false);
                    }
                    "cabin" => {
                        for v in [0.3f32, 5.7] {
                            let (lo, hi) = rb(10.3, 12.7, 0.0, 0.55, v, v + 2.0);
                            b.solid(lo, hi, &m.fabric, 1.0);
                            let (lo, hi) = rb(10.3, 12.7, 1.55, 1.75, v, v + 2.0);
                            b.boxed(lo, hi, &m.fabric, 1.0);
                        }
                        let (lo, hi) = rb(11.9, 12.7, 0.0, 2.2, 3.4, 4.6);
                        b.solid(lo, hi, &m.hull_dark, 1.0);
                        let (lo, hi) = rb(5.0, 6.4, 0.0, 0.75, 0.2, 1.2);
                        b.solid(lo, hi, &m.wall_dark, 1.0);
                        // A suitcase spilled across the floor.
                        b.mesh(Cuboid::new(0.6, 0.2, 0.4), &m.crate_mat, Transform::from_translation(at(7.5, 0.1, 4.0)).with_rotation(Quat::from_rotation_y(r(k) * 6.0)));
                    }
                    "lounge" => {
                        for (u, v) in [(4.0f32, 2.2f32), (8.5, 2.2), (4.0, 5.8), (8.5, 5.8)] {
                            let c = at(u, 0.0, v);
                            b.mesh(Cylinder::new(0.6, 0.06), &m.trim, Transform::from_translation(c + Vec3::Y * 0.74));
                            b.mesh(Cylinder::new(0.08, 0.72), &m.trim, Transform::from_translation(c + Vec3::Y * 0.36));
                            b.deck.circles.push((c.xz(), 0.65));
                            for a in 0..3 {
                                let ang = a as f32 * 2.1 + r(k + a) * 0.5;
                                let cp = c + Vec3::new(ang.cos(), 0.0, ang.sin()) * 1.0;
                                let tip = if r(k * 3 + a) < 0.3 { Quat::from_rotation_z(1.4) } else { Quat::IDENTITY };
                                b.mesh(Cuboid::new(0.45, 0.45, 0.45), &m.fabric, Transform::from_translation(cp + Vec3::Y * 0.23).with_rotation(tip));
                            }
                        }
                        b.screen(at(12.75, 2.0, SEG * 0.5), Vec2::new(2.4, 1.2), &m.amber_screen, wall_rot);
                    }
                    "galley" => {
                        let (lo, hi) = rb(11.4, 12.8, 0.0, 0.95, 0.3, SEG - 0.3);
                        b.solid(lo, hi, &m.trim, 1.0);
                        let (lo, hi) = rb(11.4, 12.8, 1.6, 2.3, 0.3, SEG - 0.3);
                        b.boxed(lo, hi, &m.wall_dark, 1.0);
                        let (lo, hi) = rb(5.0, 7.0, 0.0, 0.78, 2.0, 6.0);
                        b.solid(lo, hi, &m.trim, 1.0);
                    }
                    "medbay" => {
                        for v in [1.0f32, 5.0] {
                            let (lo, hi) = rb(9.5, 11.5, 0.0, 0.75, v, v + 2.0);
                            b.solid(lo, hi, &m.fabric, 1.0);
                            b.screen(at(12.75, 1.7, v + 1.0), Vec2::new(0.9, 0.5), &m.green_screen, wall_rot);
                        }
                        let (lo, hi) = rb(0.3, 1.0, 0.0, 1.9, 0.5, 2.5);
                        b.solid(lo, hi, &m.hazard, 1.0);
                    }
                    "stores" => {
                        let (lo, hi) = rb(8.0, 12.7, 0.0, 2.0, 0.3, SEG - 0.3);
                        b.crates(lo, hi, m, true);
                        // A couple shaken loose.
                        for j in 0..2 {
                            b.mesh(Cuboid::new(0.9, 0.9, 0.9), &m.crate_mat, Transform::from_translation(at(4.0 + j as f32 * 2.0, 0.45, 2.0 + j as f32 * 3.0)).with_rotation(Quat::from_euler(EulerRot::XYZ, 0.0, r(k + j) * 3.0, 0.35)));
                        }
                    }
                    _ => {
                        // Washroom: stalls along the hull side.
                        for v in [0.2f32, 2.8, 5.4, 7.8] {
                            let (lo, hi) = rb(9.6, 12.8, 0.0, 2.1, v, v + 0.08);
                            b.solid(lo, hi, &m.wall_dark, 1.0);
                        }
                        let (lo, hi) = rb(0.3, 1.0, 0.0, 0.9, 0.5, SEG - 0.5);
                        b.solid(lo, hi, &m.trim, 1.0);
                    }
                }
                // Some rooms still have power.
                if kind != "ladder" && kind != "engineering" && r(k * 5 + s as i32 + 300) < 0.45 {
                    let warm = r(k + 400) < 0.5;
                    b.point_light(at(6.0, 4.2, SEG * 0.5), if warm { Color::srgb(1.0, 0.8, 0.55) } else { Color::srgb(0.6, 0.75, 1.0) }, 40_000.0, 9.0, false);
                }
                // The crew and passengers who didn't make the pods.
                if r(k * 13 + s as i32 + li as i32 * 7 + 500) < 0.18 {
                    bodies.push((deck_e, at(5.0 + r(k + 600) * 3.0, 0.0, 2.0 + r(k + 700) * 4.0), r(k + 800) * 6.0, half * 1000 + li as i32 * 100 + k * 2 + (s > 0.0) as i32));
                }
            }
            let (wa, wb) = zr(6.0, reach);
            b.wall_z(s * 1.5, wa, wb, &doors, m);
            b.wall_z(s * hx, wa, wb, &[], m);
        }
        // Where a docked ship's lock meets the cut.
        let stub_z = if sign < 0.0 { (cut - 1.0, cut + 1.4) } else { (cut - 1.4, cut + 1.0) };
        b.deck.floors.push(Rect::new(-1.5, stub_z.0, 1.5, stub_z.1));
        b.deck.ceilings.push(4.8);
        let deck = std::mem::take(&mut b.deck);
        commands.entity(deck_e).insert(deck);
    }
    for (deck_e, at, yaw, seed) in bodies {
        let sp = if seed % 5 == 0 { crate::bazaar::Species::Tessari } else { crate::bazaar::Species::Human };
        let d = crate::bazaar::spawn_person(commands, meshes, materials, deck_e, sp, at, yaw, 9500 + seed);
        commands.entity(d).insert((Health { hp: 0.0, max: 40.0, since_hit: 99.0 }, crate::rig::Frozen { floating: false }));
    }
    decks
}

/// Sit at the dead sphere's helm and it's yours: it comes back to life as a
/// ship you fly (its own mind gone for good).
pub(crate) fn commandeer_globe(
    mut commands: Commands,
    mut materials: ResMut<Assets<StandardMaterial>>,
    player: Single<(&crate::player::Player, &ChildOf)>,
    mut globes: Query<(&mut Globe, &mut Health, Has<Ship>)>,
) {
    let (p, seat) = *player;
    if p.mode != crate::player::Mode::Piloting {
        return;
    }
    let e = seat.parent();
    let Ok((mut g, mut hp, already)) = globes.get_mut(e) else { return };
    if already || hp.alive() {
        return;
    }
    g.yours = true;
    g.target = None;
    hp.hp = hp.max;
    if let Some(m) = materials.get_mut(&g.glow) {
        m.emissive = LinearRgba::rgb(1.0, 12.0, 2.0);
    }
    commands.entity(e).insert((
        Ship::at_rest(),
        crate::ship::Thrusters { main: 14.0, retro: 8.0, lateral: 6.0, vertical: 6.0, max_rate: Vec3::new(0.6, 0.5, 0.8), ang_accel: 0.8 },
        crate::ship::HullClass::Freighter,
        crate::ship::Airlock { center: Vec3::new(40.6, 0.0, 0.0), outward: Vec3::X },
        crate::physics::HullRadius(40.0),
        crate::ship::Vessel { name: "THE GREEN SPHERE", chase: Vec3::new(0.0, 32.0, 125.0), bounds: (Vec3::splat(-45.0), Vec3::splat(45.0)) },
        crate::law::ShipHull,
    ));
}

/// Debug: BTF_COMMANDEER=1 (with BTF_BOARD=sphere) kills the sphere, seats you
/// at its helm, then holds fire and turns.
pub(crate) fn debug_commandeer(
    time: Res<Time>,
    mut done: Local<u8>,
    mut globe: Single<(Entity, &mut Health), With<Globe>>,
    mut player: Single<(&mut crate::player::Player, &mut Transform, &ChildOf)>,
    mut mouse: ResMut<ButtonInput<MouseButton>>,
    mut ships: Query<&mut Ship>,
) {
    if std::env::var_os("BTF_COMMANDEER").is_none() {
        return;
    }
    let t = time.elapsed_secs();
    let (ge, ref mut hp) = *globe;
    if *done == 0 && t > 3.0 {
        hp.hp = 0.0;
        *done = 1;
    }
    let (ref mut p, ref mut tf, seat) = *player;
    if *done == 1 && t > 5.0 && seat.parent() == ge {
        p.mode = crate::player::Mode::Piloting;
        p.seat = Vec3::new(0.0, 0.0, -8.0);
        tf.translation = p.seat;
        *done = 2;
        println!("SEATED");
    }
    if *done == 2 && t > 7.0 {
        mouse.press(MouseButton::Left);
        if let Ok(mut s) = ships.get_mut(ge) {
            s.ang_vel = Vec3::new(0.0, 0.25, 0.0);
            if t < 7.2 {
                println!("FLYING THE SPHERE");
            }
        }
    }
}
