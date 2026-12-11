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
    physics::{Collider, Shape},
    player::{Player, PlayerCamera, PlayerSet},
    ship::{Deck, HullClass},
    textures,
    trex::{self, Dino, DinoAssets},
};

pub struct MoonPlugin;

impl Plugin for MoonPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MoonStatus>()
            .init_resource::<PatchIndex>()
            .add_systems(Startup, spawn_moon.after(crate::ship::spawn_ship))
            .add_systems(Update, (atmosphere, population, colony_and_player, tidy_patches, extend_ground, approach_patches).after(PlayerSet))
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
        extra: 0.0, theirs: 0.0,
    }
}

pub fn spawn_moon(
    mut commands: Commands,
    assets: Res<AssetServer>,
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

    // --- Flora: the new jungle (jungle.rs), in groves, clear of the
    // wreck, the lake and the path between them.
    let clear = |p: Vec2| p.distance(SHIP_AT.xz()) > 40.0 && p.distance(lake.xz()) > 70.0 && p.distance(Vec2::new(-30.0, 40.0)) > 25.0;
    let flora = crate::jungle::FloraAssets::new(&mut meshes, &mut materials, &assets);
    crate::jungle::plant(&mut commands, &flora, deck_e, &ground, &mut deck, Rect::new(-195.0, -195.0, 195.0, 195.0), &|p, _| clear(p), 404);
    commands.insert_resource(flora);
    let _ = (&images, NotShadowCaster);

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
/// Every world's surface is cut into a fixed grid of cells (a cube mapped
/// onto the sphere), each about 170 m across. The ground you walk on is laid
/// a cell at a time: one patch per cell, each drawing its own ground over
/// exactly its cell, so neighbours meet edge to edge and never overlap (two
/// grounds in the same place flicker against each other).
const CELL: f32 = 170.0;

/// Which patch (if any) holds each cell: (world entity, cell key).
#[derive(Resource, Default)]
pub struct PatchIndex(pub std::collections::HashMap<(Entity, i64), Entity>);

/// A patch's cell, and the cell's corners (directions from the world's
/// centre, in order round the cell) for its ground.
#[derive(Component, Clone)]
pub struct PatchCell {
    pub key: i64,
    pub corners: [Vec3; 4],
    /// The cell in face coordinates: face axis/sign and the (u, v) range.
    pub face: (usize, f32),
    pub uv: (Vec2, Vec2),
}

fn world_radius(world: u8) -> f32 {
    if world == 0 { R } else { crate::worlds::base(world) }
}

fn face_axes(axis: usize) -> (Vec3, Vec3, Vec3) {
    match axis {
        0 => (Vec3::X, Vec3::Y, Vec3::Z),
        1 => (Vec3::Y, Vec3::Z, Vec3::X),
        _ => (Vec3::Z, Vec3::X, Vec3::Y),
    }
}

/// A direction on a cube face (u, v in [-1, 1]).
pub fn face_dir(face: (usize, f32), uv: Vec2) -> Vec3 {
    let (ax, a, b) = face_axes(face.0);
    (ax * face.1 + a * uv.x + b * uv.y).normalize()
}

/// The cell holding a direction from the world's centre.
pub fn cell_of(world: u8, dir: Vec3) -> PatchCell {
    let n = dir.normalize_or(Vec3::Y);
    let abs = n.abs();
    let axis = if abs.x >= abs.y && abs.x >= abs.z { 0 } else if abs.y >= abs.z { 1 } else { 2 };
    let (ax, a, b) = face_axes(axis);
    let sign = n.dot(ax).signum();
    let d = n.dot(ax).abs().max(1e-6);
    let (u, v) = (n.dot(a) / d, n.dot(b) / d);
    let step = CELL / world_radius(world);
    let (i, j) = ((u / step).floor(), (v / step).floor());
    let lo = Vec2::new((i * step).max(-1.0), (j * step).max(-1.0));
    let hi = Vec2::new(((i + 1.0) * step).min(1.0), ((j + 1.0) * step).min(1.0));
    let face = (axis, sign);
    let corners = [Vec2::new(lo.x, lo.y), Vec2::new(hi.x, lo.y), Vec2::new(hi.x, hi.y), Vec2::new(lo.x, hi.y)].map(|c| face_dir(face, c));
    let face_id = axis as i64 * 2 + (sign > 0.0) as i64;
    let key = face_id * 100_000_000 + (i as i64 + 5000) * 10_000 + (j as i64 + 5000);
    PatchCell { key, corners, face, uv: (lo, hi) }
}

/// The patch for the cell under `point` (world-local), laid if it isn't yet.
/// Returns it and its transform (world-local); `true` if it's new.
pub fn patch_at(commands: &mut Commands, index: &mut PatchIndex, moon: Entity, world: u8, point: Vec3) -> (Entity, Transform, bool) {
    let cell = cell_of(world, point);
    let tf = cell_transform(world, &cell);
    if let Some(&e) = index.0.get(&(moon, cell.key)) {
        if commands.get_entity(e).is_ok() {
            return (e, tf, false);
        }
    }
    let mut deck = Deck::default();
    // Walkable over the whole cell (and a little past it: you're handed on
    // to the next cell as you cross into it).
    let inv = tf.compute_affine().inverse();
    let (mut lo, mut hi) = (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN));
    for c in cell.corners {
        let q = inv.transform_point3(c * crate::planet::surface_radius_on(world, c));
        lo = lo.min(q.xz());
        hi = hi.max(q.xz());
    }
    deck.floors.push(Rect::from_corners(lo - 25.0, hi + 25.0));
    deck.ceilings.push(400.0);
    deck.ground = Some(crate::ship::Ground::new(tf, world));
    let half = ((hi - lo).max_element() * 0.5).max(60.0);
    let e = commands
        .spawn((Name::new("Surface"), SurfacePatch, NoAir, tf, Visibility::default(), ChildOf(moon), landing_port(half, 400.0), deck, cell.clone()))
        .id();
    // Every stretch of ground gets its biome's scenery (worlds.rs).
    commands.entity(e).insert(crate::worlds::Undressed(world));
    index.0.insert((moon, cell.key), e);
    (e, tf, true)
}

/// A cell's patch sits at its centre, level with the ground there, facing
/// along the face's grid.
fn cell_transform(world: u8, cell: &PatchCell) -> Transform {
    let mid = face_dir(cell.face, (cell.uv.0 + cell.uv.1) * 0.5);
    let (_, a, _) = face_axes(cell.face.0);
    let x = (a - mid * a.dot(mid)).normalize();
    let z = x.cross(mid);
    Transform::from_translation(mid * crate::planet::surface_radius_on(world, mid)).with_rotation(Quat::from_mat3(&Mat3::from_cols(x, mid, z)))
}

/// Walking across into the next cell hands you on to its patch (laid if
/// need be), so you can walk anywhere on a world. Where you are and which
/// way you face carry over.
#[allow(clippy::type_complexity)]
fn extend_ground(
    mut commands: Commands,
    mut index: ResMut<PatchIndex>,
    mut player: Single<(Entity, &mut Transform, &mut Player, &ChildOf)>,
    decks: Query<(&Deck, &Transform, &PatchCell, Option<&ChildOf>), (With<NoAir>, Without<Player>)>,
) {
    let (pe, ref mut tf, ref mut p, parent) = *player;
    let Ok((deck, dtf, cell, deck_parent)) = decks.get(parent.parent()) else { return };
    let Some(ground) = &deck.ground else { return };
    let world_id = ground.world;
    let Some(moon_e) = deck_parent.map(|c| c.parent()) else { return };
    // Where you are on the world, from the patch's own placement on it (its
    // GlobalTransform isn't ready on its first frame).
    let old_in_moon = dtf.compute_affine();
    let local = old_in_moon.transform_point3(tf.translation);
    if cell_of(world_id, local).key == cell.key {
        return;
    }
    let (patch, ptf, _) = patch_at(&mut commands, &mut index, moon_e, world_id, local);
    // Same place, same heading, in the new patch's frame.
    let to_new = ptf.compute_affine().inverse() * old_in_moon;
    let fwd = to_new.transform_vector3(Quat::from_rotation_y(p.yaw) * Vec3::NEG_Z);
    let yaw = (-fwd.x).atan2(-fwd.z);
    let body = to_new.transform_vector3(Quat::from_rotation_y(p.body_yaw) * Vec3::NEG_Z);
    p.body_yaw = (-body.x).atan2(-body.z);
    p.yaw = yaw;
    tf.translation = to_new.transform_point3(tf.translation);
    tf.rotation = Quat::from_rotation_y(yaw);
    commands.entity(pe).insert(ChildOf(patch));
}

/// Removes landing patches nobody is using any more.
fn tidy_patches(
    mut commands: Commands,
    mut index: ResMut<PatchIndex>,
    patches: Query<(Entity, Option<&Children>, &GlobalTransform, Option<&PatchCell>, Option<&ChildOf>), (With<SurfacePatch>, Without<crate::sites::SiteCell>)>,
    player: Single<(&ChildOf, &GlobalTransform), With<Player>>,
    ships: Query<(), With<crate::ship::Ship>>,
    parents: Query<&ChildOf, Without<Player>>,
) {
    let (player, pgt) = *player;
    // The patch you're on, or the one above the cavern you're in.
    let under = parents.get(player.parent()).map(|p| p.parent()).ok();
    for (e, children, gt, cell, world) in &patches {
        let ship_here = children.is_some_and(|c| c.iter().any(|k| ships.contains(k)));
        // Ground seen on the way down stays while you're near it.
        let near = gt.translation().distance(pgt.translation()) < 2800.0;
        if !ship_here && !near && player.parent() != e && under != Some(e) {
            if let (Some(c), Some(w)) = (cell, world) {
                index.0.remove(&(w.parent(), c.key));
            }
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
        // Around trunks, pillars, pools and boulders, not through them.
        if !g.floor_only {
            let mut p = tf.translation.xz();
            for (c, r) in &deck.circles {
                let d = p - *c;
                let min = r + 0.6;
                if d.length_squared() < min * min {
                    p = *c + d.normalize_or(Vec2::X) * min;
                }
            }
            for m in &deck.mounds {
                let d = p - m.at;
                let min = m.radius * 0.9 + 0.5;
                if m.mid + m.half > 0.4 && d.length_squared() < min * min {
                    p = m.at + d.normalize_or(Vec2::X) * min;
                }
            }
            tf.translation.x = p.x;
            tf.translation.z = p.y;
        }
        let ground = deck.ground_y(tf.translation.xz());
        if g.floor_only {
            tf.translation.y = tf.translation.y.max(ground + 0.3);
        } else {
            tf.translation.y += ground;
        }
    }
}

/// Coming down toward a world (or walking on it): lay its ground (scenery,
/// biome, creatures) round where you are before you get there, so there's
/// always ground under everything you can see up close. The cell below the
/// camera first, then the cells around it as you get lower. One per frame.
fn approach_patches(
    mut commands: Commands,
    mut index: ResMut<PatchIndex>,
    cam: Single<&GlobalTransform, With<PlayerCamera>>,
    worlds: Query<(Entity, &GlobalTransform, &Surface)>,
) {
    let pos = cam.translation();
    for (world_e, gt, s) in &worlds {
        let local = gt.affine().inverse().transform_point3(pos);
        let n = local.normalize_or(Vec3::Y);
        let ground = crate::planet::surface_radius_on(s.world, n).max(s.radius);
        let altitude = local.length() - ground;
        if altitude > 2500.0 {
            continue;
        }
        // Every cell within reach (wider the lower you are), swept on a grid
        // at half a cell's spacing so none is missed, nearest first.
        let t1 = n.any_orthonormal_vector();
        let t2 = n.cross(t1);
        let reach = if altitude < 300.0 { 3 } else if altitude < 1000.0 { 2 } else { 1 };
        let steps = reach * 2;
        let mut spots = Vec::new();
        for b in -steps..=steps {
            for a in -steps..=steps {
                let o = Vec2::new(a as f32, b as f32) * CELL * 0.5;
                spots.push((o.length(), (n * ground + t1 * o.x + t2 * o.y).normalize()));
            }
        }
        spots.sort_by(|a, b| a.0.total_cmp(&b.0));
        let spots: Vec<Vec3> = spots.into_iter().map(|s| s.1).collect();
        for dir in spots {
            let cell = cell_of(s.world, dir);
            if index.0.get(&(world_e, cell.key)).is_some_and(|e| commands.get_entity(*e).is_ok()) {
                continue;
            }
            patch_at(&mut commands, &mut index, world_e, s.world, dir * ground);
            return;
        }
    }
}

/// Where a world-local direction on the jungle moon falls in the crash
/// site's landing zone (deck-local xz).
pub fn site_local(n: Vec3) -> Vec2 {
    let site = Transform::from_xyz(0.0, R + 6.0, 0.0);
    site.compute_affine().inverse().transform_point3(n.normalize() * R).xz()
}
