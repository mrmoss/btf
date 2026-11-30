//! A jungle moon out of a pulp cover: orange sky, a swollen sun, magenta
//! rock, white flower spires and cycads. The crashed colony lander sits at
//! the main landing site, besieged by the local apex predators.
//!
//! The whole moon is landable: fly low and slow over any part of it and
//! press G. Away from the site, a patch of walkable ground is laid down
//! under you (see [`spawn_patch`]).

use bevy::{
    light::NotShadowCaster,
    pbr::{DistanceFog, FogFalloff},
    prelude::*,
};

use crate::{
    combat::Health,
    docking::DockingPort,
    map::Poi,
    meshes::{self, profile, spline, tube},
    physics::{Collider, Shape},
    player::{Player, PlayerCamera, PlayerSet},
    ship::{Deck, HullClass},
    textures::{self, hash3},
    trex::{self, Dino, DinoAssets},
};

pub struct MoonPlugin;

impl Plugin for MoonPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MoonStatus>()
            .add_systems(Startup, spawn_moon.after(crate::ship::spawn_ship))
            .add_systems(Update, (atmosphere, population, colony_and_player, tidy_patches, extend_ground).after(PlayerSet))
            .add_systems(PostUpdate, stick_to_ground.before(bevy::transform::TransformSystems::Propagate));
    }
}

pub const MOON_POS: Vec3 = Vec3::new(-9000.0, -4000.0, 14000.0);
pub const R: f32 = 3000.0;
pub const SHIP_AT: Vec3 = Vec3::new(55.0, 0.0, -35.0);

/// The main landing site deck (on top of the moon).
#[derive(Component)]
pub struct MoonDeck;

/// A world you can land anywhere on.
#[derive(Component)]
pub struct Surface {
    /// Sea level (no lower than this).
    pub radius: f32,
    /// Which world's terrain (0 = this moon; see `worlds.rs`).
    pub world: u8,
}

/// The jungle moon itself (it has sky, sea and the colony).
#[derive(Component)]
pub struct JungleMoon;

/// A temporary walkable patch laid down where you landed.
#[derive(Component)]
pub struct SurfacePatch;

/// No breathable air here: helmets on.
#[derive(Component)]
pub struct NoAir;

#[derive(Component)]
struct SkyDome;

#[derive(Resource, Default)]
pub struct MoonStatus {
    pub near: bool,
    pub ship_hp: f32,
    pub threats: usize,
    pub lost_t: f32,
    pub player_dead_t: f32,
}


/// A landing port that sets you down wherever you are over its deck.
pub fn landing_port(half: f32, ceiling: f32) -> DockingPort {
    DockingPort {
        fixed: None,
        entry: None,
        landing: true,
        zone: (Vec3::new(-half, -5.0, -half), Vec3::new(half, ceiling, half)),
        max_speed: 15.0,
        accepts: vec![HullClass::Fighter, HullClass::Freighter],
        occupant: None,
    }
}

pub fn spawn_moon(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let root = commands
        .spawn((
            Name::new("Jungle moon"),
            Poi::new("JUNGLE MOON", Color::srgb(0.5, 0.85, 0.4)),
            Surface { radius: R, world: 0 },
            JungleMoon,
            Transform::from_translation(MOON_POS),
            Visibility::default(),
        ))
        .id();
    commands.entity(root).insert(Collider { shape: Shape::Planet(0), owner: root });
    let site_tf = Transform::from_xyz(0.0, R + 6.0, 0.0);
    let mut deck = Deck::default();
    deck.floors.push(Rect::new(-195.0, -195.0, 195.0, 195.0));
    deck.ceilings.push(400.0);
    deck.ground = Some(crate::ship::Ground::new(site_tf, 0));
    let deck_e = commands
        .spawn((
            Name::new("Landing zone"),
            MoonDeck,
            NoAir,
            site_tf,
            Visibility::default(),
            ChildOf(root),
            landing_port(190.0, 600.0),
        ))
        .id();
    let part = |commands: &mut Commands, mesh: Handle<Mesh>, mat: &Handle<StandardMaterial>, t: Transform| {
        commands.spawn((Mesh3d(mesh), MeshMaterial3d(mat.clone()), t, ChildOf(deck_e))).id()
    };

    let water = materials.add(StandardMaterial {
        base_color: Color::srgba(0.12, 0.35, 0.4, 0.85),
        alpha_mode: AlphaMode::Blend,
        perceptual_roughness: 0.05,
        reflectance: 0.8,
        ..default()
    });
    // The ground curves away with the planet: sit the lake (and everything
    // else here) on the real terrain, tilted to the local surface.
    let ground = crate::ship::Ground::new(site_tf, 0);
    let surface_up = |p: Vec3| ground.from_planet.transform_vector3(ground.to_planet.transform_point3(p).normalize()).normalize();
    let lake_xz = Vec2::new(130.0, 110.0);
    let lake = Vec3::new(lake_xz.x, ground.height(lake_xz) - 0.35, lake_xz.y);
    part(
        &mut commands,
        meshes.add(Circle::new(55.0).mesh().resolution(48).build()),
        &water,
        Transform::from_translation(lake).with_rotation(Quat::from_rotation_arc(Vec3::Y, surface_up(lake)) * Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)).with_scale(Vec3::new(1.4, 1.0, 1.0)),
    );
    for dx in [-25.0, 0.0, 25.0] {
        deck.circles.push((lake.xz() + Vec2::new(dx, 0.0), if dx == 0.0 { 52.0 } else { 45.0 }));
    }

    // --- Flora -----------------------------------------------------------------
    let stalk_mat = materials.add(StandardMaterial { base_color: Color::srgb(0.5, 0.55, 0.3), perceptual_roughness: 0.8, ..default() });
    let bloom = materials.add(StandardMaterial { base_color: Color::srgb(0.98, 0.95, 0.9), perceptual_roughness: 0.6, ..default() });
    let trunk = materials.add(StandardMaterial { base_color: Color::srgb(0.38, 0.27, 0.16), perceptual_roughness: 0.9, ..default() });
    let frond = materials.add(StandardMaterial { base_color: Color::srgb(0.18, 0.5, 0.16), perceptual_roughness: 0.7, double_sided: true, cull_mode: None, ..default() });
    let shrub_mat = materials.add(StandardMaterial { base_color: Color::srgb(0.12, 0.42, 0.18), perceptual_roughness: 0.8, ..default() });
    let magenta = materials.add(StandardMaterial { base_color: Color::srgb(0.6, 0.18, 0.42), perceptual_roughness: 0.85, ..default() });
    let flower_head = meshes.add(Sphere::new(0.6).mesh().ico(1).unwrap());
    let shrub_mesh = meshes.add(Sphere::new(1.0).mesh().ico(2).unwrap());
    let rock_meshes: Vec<Handle<Mesh>> = (0..5).map(|i| meshes.add(meshes::rock(300 + i, 1.0, 2))).collect();
    let clear = |p: Vec2| p.distance(SHIP_AT.xz()) > 40.0 && p.distance(lake.xz()) > 70.0 && p.distance(Vec2::new(-30.0, 40.0)) > 25.0;

    for i in 0..340 {
        let h = |k: i32| hash3(i, k, 0, 404);
        let a = h(0) * std::f32::consts::TAU;
        let d = 25.0 + h(1).sqrt() * 300.0;
        let p = Vec2::new(a.cos() * d, a.sin() * d);
        if !clear(p) {
            continue;
        }
        let y = ground.height(p) - 0.2;
        let base = Vec3::new(p.x, y, p.y);
        let kind = (h(2) * 10.0) as i32;
        let walkable = p.x.abs() < 195.0 && p.y.abs() < 195.0;
        match kind {
            0..=2 => {
                let height = 9.0 + h(3) * 14.0;
                let lean = Vec3::new(h(4) - 0.5, 0.0, h(5) - 0.5) * 2.0;
                let path = spline(&[base, base + Vec3::Y * height * 0.5 + lean * 0.3, base + Vec3::Y * height + lean], 6);
                let radii = profile(&[Vec2::splat(0.35), Vec2::splat(0.16)], path.len());
                part(&mut commands, meshes.add(tube(&path, &radii, 8)), &stalk_mat, Transform::default());
                let tiers = 5 + (h(6) * 5.0) as i32;
                for k in 0..tiers {
                    let f = 0.45 + k as f32 / tiers as f32 * 0.55;
                    let c = base + Vec3::Y * height * f + lean * f;
                    let s = 1.3 - f * 0.9;
                    for j in 0..4 {
                        let ang = j as f32 * 1.57 + k as f32;
                        let e = part(&mut commands, flower_head.clone(), &bloom, Transform::from_translation(c + Vec3::new(ang.cos(), 0.0, ang.sin()) * s * 0.7).with_scale(Vec3::splat(s)));
                        commands.entity(e).insert(NotShadowCaster);
                    }
                }
                if walkable {
                    deck.circles.push((p, 0.6));
                }
            }
            3..=5 => {
                let height = 4.0 + h(3) * 6.0;
                let top = base + Vec3::Y * height + Vec3::new(h(4) - 0.5, 0.0, h(5) - 0.5);
                let path = spline(&[base, base.lerp(top, 0.5) + Vec3::X * 0.3, top], 5);
                let radii = profile(&[Vec2::splat(0.75), Vec2::splat(0.5), Vec2::splat(0.4)], path.len());
                part(&mut commands, meshes.add(tube(&path, &radii, 10)), &trunk, Transform::default());
                for j in 0..9 {
                    let ang = j as f32 / 9.0 * std::f32::consts::TAU + h(6);
                    let dir = Vec3::new(ang.cos(), 0.0, ang.sin());
                    let len = 4.0 + h(7) * 3.0;
                    let fp = spline(&[top, top + dir * len * 0.5 + Vec3::Y * 1.2, top + dir * len - Vec3::Y * 1.5], 5);
                    let fr = profile(&[Vec2::new(0.1, 0.05), Vec2::new(0.9, 0.05), Vec2::new(0.05, 0.03)], fp.len());
                    let e = part(&mut commands, meshes.add(tube(&fp, &fr, 6)), &frond, Transform::default());
                    commands.entity(e).insert(NotShadowCaster);
                }
                if walkable {
                    deck.circles.push((p, 1.0));
                }
            }
            6 | 7 => {
                let s = 1.5 + h(3) * 6.0;
                part(&mut commands, rock_meshes[(h(4) * 5.0) as usize % 5].clone(), &magenta, Transform::from_translation(base + Vec3::Y * s * 0.3).with_scale(Vec3::new(s, s * 0.7, s * 1.1)));
                if walkable {
                    deck.circles.push((p, s * 0.9));
                }
            }
            _ => {
                let s = 1.0 + h(3) * 2.2;
                let e = part(&mut commands, shrub_mesh.clone(), &shrub_mat, Transform::from_translation(base + Vec3::Y * s * 0.4).with_scale(Vec3::new(s * 1.3, s * 0.8, s)));
                commands.entity(e).insert(NotShadowCaster);
            }
        }
    }

    // --- Sky dome: follows you down to wherever you are on the surface -------------
    let sky = materials.add(StandardMaterial {
        base_color_texture: Some(images.add(textures::sunset_sky(crate::world::sun_dir()))),
        unlit: true,
        cull_mode: None,
        fog_enabled: false,
        ..default()
    });
    commands.spawn((
        SkyDome,
        Mesh3d(meshes.add(Sphere::new(2400.0).mesh().uv(64, 32))),
        MeshMaterial3d(sky),
        Transform::default(),
        Visibility::Hidden,
        NotShadowCaster,
        ChildOf(root),
    ));

    commands.entity(deck_e).insert(deck);

    // --- The locals ------------------------------------------------------------------
    let dino_assets = DinoAssets::new(&mut images, &mut meshes, &mut materials);
    trex::spawn_dino(&mut commands, &mut meshes, &dino_assets, deck_e, Vec2::new(150.0, -120.0), 0.8);
    trex::spawn_dino(&mut commands, &mut meshes, &dino_assets, deck_e, Vec2::new(-160.0, -150.0), -0.6);
    commands.insert_resource(dino_assets);
    let snake_assets = crate::snake::SnakeAssets::new(&mut images, &mut meshes, &mut materials);
    crate::snake::spawn_snake(&mut commands, &mut meshes, &snake_assets, deck_e, Vec2::new(-90.0, 110.0), 2.4);
    crate::snake::spawn_snake(&mut commands, &mut meshes, &snake_assets, deck_e, Vec2::new(170.0, 20.0), -1.2);
    commands.insert_resource(snake_assets);
}

/// Lays a walkable patch of ground at `point` (moon-local, on the surface)
/// and returns it. Its frame has +Y along the local surface normal.
pub fn spawn_patch(commands: &mut Commands, moon: Entity, world: u8, point: Vec3, yaw: f32) -> (Entity, Transform) {
    let n = point.normalize();
    let rot = Quat::from_rotation_arc(Vec3::Y, n) * Quat::from_rotation_y(yaw);
    let tf = Transform::from_translation(n * crate::planet::surface_radius_on(world, n)).with_rotation(rot);
    let mut deck = Deck::default();
    deck.floors.push(Rect::new(-90.0, -90.0, 90.0, 90.0));
    deck.ceilings.push(400.0);
    deck.ground = Some(crate::ship::Ground::new(tf, world));
    let e = commands
        .spawn((Name::new("Surface"), SurfacePatch, NoAir, tf, Visibility::default(), ChildOf(moon), landing_port(90.0, 400.0), deck))
        .id();
    // Every stretch of ground gets its biome's scenery (worlds.rs).
    commands.entity(e).insert(crate::worlds::Undressed(world));
    (e, tf)
}

/// Walking off the edge of a surface deck lays fresh ground under you, so
/// you can walk anywhere on the planet.
#[allow(clippy::type_complexity)]
fn extend_ground(
    mut commands: Commands,
    mut player: Single<(Entity, &mut Transform, &mut Player, &ChildOf)>,
    decks: Query<(&Deck, &GlobalTransform, Option<&ChildOf>), With<NoAir>>,
    surfaces: Query<(&GlobalTransform, &Surface)>,
) {
    let (pe, ref mut tf, ref mut p, parent) = *player;
    let Ok((deck, dgt, deck_parent)) = decks.get(parent.parent()) else { return };
    let Some(ground) = &deck.ground else { return };
    let world_id = ground.world;
    let Some(moon_e) = deck_parent.map(|c| c.parent()) else { return };
    let Ok((mgt, _)) = surfaces.get(moon_e) else { return };
    let Some(rect) = deck.floors.first() else { return };
    let xz = tf.translation.xz();
    let inner = Rect::from_corners(rect.min + 15.0, rect.max - 15.0);
    if inner.contains(xz) {
        return;
    }
    let world = dgt.transform_point(tf.translation);
    let local = mgt.affine().inverse().transform_point3(world);
    let fwd = mgt.affine().inverse().transform_vector3(dgt.rotation() * (Quat::from_rotation_y(p.yaw) * Vec3::NEG_Z));
    let n = local.normalize();
    let flat = (fwd - n * fwd.dot(n)).normalize_or(Vec3::Z);
    let f0 = Quat::from_rotation_arc(Vec3::Y, n).inverse() * flat;
    let (patch, ptf) = spawn_patch(&mut commands, moon_e, world_id, local, (-f0.x).atan2(-f0.z));
    let _ = ptf;
    // Arrive at the centre of the new patch, still facing the same way.
    p.yaw = 0.0;
    p.body_yaw = 0.0;
    tf.translation = Vec3::ZERO;
    tf.rotation = Quat::IDENTITY;
    commands.entity(pe).insert(ChildOf(patch));
}

/// Removes landing patches nobody is using any more.
fn tidy_patches(
    mut commands: Commands,
    patches: Query<(Entity, Option<&Children>), With<SurfacePatch>>,
    player: Single<&ChildOf, With<Player>>,
    ships: Query<(), With<crate::ship::Ship>>,
    parents: Query<&ChildOf, Without<Player>>,
) {
    // The patch you're on, or the one above the cavern you're in.
    let under = parents.get(player.parent()).map(|p| p.parent()).ok();
    for (e, children) in &patches {
        let ship_here = children.is_some_and(|c| c.iter().any(|k| ships.contains(k)));
        if !ship_here && player.parent() != e && under != Some(e) {
            commands.entity(e).despawn();
        }
    }
}

/// Sky dome and haze whenever the camera is low over the moon, anywhere.
#[allow(clippy::type_complexity)]
fn atmosphere(
    mut commands: Commands,
    mut status: ResMut<MoonStatus>,
    camera: Single<(Entity, &GlobalTransform, Has<DistanceFog>), With<PlayerCamera>>,
    moon: Single<&GlobalTransform, With<JungleMoon>>,
    mut dome: Single<(&mut Transform, &mut Visibility), With<SkyDome>>,
    site: Single<&GlobalTransform, With<MoonDeck>>,
) {
    let (cam_e, cam_gt, has_fog) = *camera;
    let local = moon.affine().inverse().transform_point3(cam_gt.translation());
    let altitude = local.length() - crate::planet::surface_radius(local);
    let inside = altitude < 2000.0;
    let site_local = site.affine().inverse().transform_point3(cam_gt.translation());
    status.near = site_local.xz().length() < 1600.0 && site_local.y < 1200.0 && site_local.y > -300.0;
    let (ref mut tf, ref mut vis) = *dome;
    vis.set_if_neq(if inside { Visibility::Inherited } else { Visibility::Hidden });
    if inside {
        // Centre the dome on the ground under you, its "up" the local vertical.
        let n = local.normalize_or(Vec3::Y);
        let up = Quat::from_rotation_arc(Vec3::Y, n);
        tf.translation = n * crate::planet::surface_radius(n);
        tf.rotation = up * Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2);
    }
    if inside && !has_fog {
        commands.entity(cam_e).insert(DistanceFog {
            color: Color::srgba(0.95, 0.55, 0.3, 1.0),
            directional_light_color: Color::srgba(1.0, 0.75, 0.4, 0.5),
            directional_light_exponent: 20.0,
            falloff: FogFalloff::from_visibility_colors(4000.0, Color::srgb(0.35, 0.22, 0.15), Color::srgb(0.75, 0.5, 0.35)),
        });
    } else if !inside && has_fog {
        commands.entity(cam_e).remove::<DistanceFog>();
    }
}

fn population(
    mut commands: Commands,
    time: Res<Time>,
    mut timer: Local<f32>,
    mut meshes: ResMut<Assets<Mesh>>,
    assets: Option<Res<DinoAssets>>,
    snake_assets: Option<Res<crate::snake::SnakeAssets>>,
    deck: Single<Entity, With<MoonDeck>>,
    dinos: Query<(Entity, &Dino)>,
    snakes: Query<(Entity, &crate::snake::Snake)>,
) {
    let (Some(assets), Some(snake_assets)) = (assets, snake_assets) else { return };
    *timer += time.delta_secs();
    if *timer < 30.0 {
        return;
    }
    *timer = 0.0;
    trex::maintain_population(&mut commands, &mut meshes, &assets, *deck, &dinos, 2, time.elapsed_secs() as u32);
    crate::snake::maintain(&mut commands, &mut meshes, &snake_assets, *deck, &snakes, 2, time.elapsed_secs() as u32 + 7);
}

/// Colony ship status for the HUD; player death and respawn.
#[allow(clippy::type_complexity)]
fn colony_and_player(
    time: Res<Time>,
    mut status: ResMut<MoonStatus>,
    ship: Query<&Health, (With<crate::colony::ColonyShip>, Without<Player>)>,
    mut player: Single<(&mut Health, &mut Transform, &mut Player, &ChildOf), Without<crate::colony::ColonyShip>>,
    deck: Single<Entity, With<MoonDeck>>,
    dinos: Query<&Dino>,
    snakes: Query<&crate::snake::Snake>,
) {
    let dt = time.delta_secs();
    if let Ok(ship) = ship.single() {
        status.ship_hp = ship.hp / ship.max;
        status.lost_t = if ship.alive() { 0.0 } else { status.lost_t + dt };
    }
    status.threats = dinos.iter().filter(|d| d.state != crate::trex::DinoState::Dead).count()
        + snakes.iter().filter(|s| s.state != crate::snake::SnakeState::Dead).count();
    let (ref mut hp, ref mut tf, ref mut p, parent) = *player;
    if hp.alive() {
        status.player_dead_t = 0.0;
        if hp.since_hit > 6.0 {
            hp.hp = (hp.hp + dt * 5.0).min(hp.max);
        }
        return;
    }
    status.player_dead_t += dt;
    if status.player_dead_t > 6.0 {
        hp.hp = hp.max;
        p.mode = crate::player::Mode::Walking;
        if parent.parent() == *deck {
            tf.translation = Vec3::new(-36.0, 0.0, 26.0);
        }
    }
}

/// Creatures that walk (or fly low) over terrain. Their own systems set their
/// height as if the ground were flat at 0; this lifts them onto the real
/// terrain afterwards. `floor_only` just keeps them from sinking into it.
#[derive(Component, Default)]
pub struct Grounded {
    pub floor_only: bool,
}

pub fn stick_to_ground(mut q: Query<(&Grounded, &ChildOf, &mut Transform)>, decks: Query<&Deck>) {
    for (g, parent, mut tf) in &mut q {
        let Ok(deck) = decks.get(parent.parent()) else { continue };
        if deck.ground.is_none() {
            continue;
        }
        let ground = deck.ground_y(tf.translation.xz());
        if g.floor_only {
            tf.translation.y = tf.translation.y.max(ground + 0.3);
        } else {
            tf.translation.y += ground;
        }
    }
}
