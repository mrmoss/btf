//! Heavy ordnance: the freighter's bomb bay (B at its helm), the station's
//! gun batteries (left mouse at the station helm) and its spinal mass driver
//! (B at the station helm), plus explosions with area damage.

use bevy::{light::NotShadowCaster, prelude::*};

use crate::{
    audio::{Sfx, SfxQueue},
    combat::{DamageQueue, HitSphere, HurtFlash},
    physics::{penetrate_world, Collider},
    player::{vessel_of, Controls, Mode, Player, PlayerCamera, PlayerSet},
    projectile::{fire_carried, Blast, Bleeds, BulletAssets, Gore},
    ship::{PlayerShip, Ship},
    station::Station,
};

pub struct OrdnancePlugin;

impl Plugin for OrdnancePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Explosions>()
            .init_resource::<Armory>()
            .add_systems(Startup, setup.after(crate::station::spawn_station).after(crate::ship::spawn_ship))
            .add_systems(Update, (level_turret_guns, helm_weapons, aim_turrets, fly_bombs, explode, fade).chain().after(PlayerSet).after(crate::ship::ShipSim));
    }
}

/// Pending explosions: (world position, radius, damage at the centre, source).
#[derive(Resource, Default)]
pub struct Explosions(pub Vec<(Vec3, f32, f32, Option<Entity>)>);

#[derive(Resource, Default)]
struct Armory {
    cooldown: f32,
    next: usize,
    spinal_cooldown: f32,
    gun_cool: f32,
}

#[derive(Component)]
pub(crate) struct Bomb {
    pub(crate) vel: Vec3,
    life: f32,
    pub(crate) owner: Entity,
}

/// Another player's bomb: it falls and bursts here, but does no harm (their
/// game deals that).
#[derive(Component)]
pub(crate) struct GhostBomb;

/// Drops a copy of another player's bomb.
pub(crate) fn ghost_bomb(commands: &mut Commands, oa: &OrdnanceAssets, at: Vec3, vel: Vec3, rot: Quat, owner: Entity) {
    commands.spawn((Bomb { vel, life: 25.0, owner }, GhostBomb, Mesh3d(oa.bomb.clone()), MeshMaterial3d(oa.bomb_mat.clone()), Transform::from_translation(at).with_rotation(rot)));
}

#[derive(Component)]
struct Fireball {
    life: f32,
    max: f32,
    radius: f32,
}

/// A big gun battery on the station hull.
#[derive(Component)]
struct Turret {
    muzzles: [Entity; 2],
}

#[derive(Component)]
struct SpinalMuzzle;

/// The freighter's chin cannons.
#[derive(Component)]
struct FreighterGun;

#[derive(Resource)]
pub(crate) struct OrdnanceAssets {
    bomb: Handle<Mesh>,
    bomb_mat: Handle<StandardMaterial>,
    ball: Handle<Mesh>,
    fire: Handle<StandardMaterial>,
}

fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mats: Res<crate::ship::Mats>,
    assets: Res<AssetServer>,
    station: Single<Entity, With<Station>>,
    freighter: Single<Entity, With<PlayerShip>>,
) {
    commands.insert_resource(OrdnanceAssets {
        bomb: meshes.add(Capsule3d::new(0.35, 1.6)),
        bomb_mat: materials.add(StandardMaterial { base_color: Color::srgb(0.25, 0.26, 0.2), metallic: 0.6, perceptual_roughness: 0.4, ..default() }),
        ball: meshes.add(Sphere::new(1.0).mesh().ico(3).unwrap()),
        fire: materials.add(StandardMaterial {
            base_color: Color::srgba(1.0, 0.5, 0.15, 0.8),
            emissive: LinearRgba::rgb(40.0, 14.0, 3.0),
            alpha_mode: AlphaMode::Add,
            unlit: true,
            ..default()
        }),
    });
    // Six twin-barrelled batteries around the spine, and a mass driver along its back.
    let dark = mats.hull_dark.clone();
    let trim = mats.trim.clone();
    let st = *station;
    for (base, up) in [
        (Vec3::new(0.0, 62.0, -60.0), Vec3::Y),
        (Vec3::new(0.0, -62.0, -60.0), Vec3::NEG_Y),
        (Vec3::new(62.0, 0.0, -260.0), Vec3::X),
        (Vec3::new(-62.0, 0.0, -260.0), Vec3::NEG_X),
        (Vec3::new(0.0, 62.0, -520.0), Vec3::Y),
        (Vec3::new(0.0, -62.0, -520.0), Vec3::NEG_Y),
    ] {
        let mount = commands
            .spawn((Transform::from_translation(base).with_rotation(Quat::from_rotation_arc(Vec3::Y, up)), Visibility::default(), ChildOf(st)))
            .id();
        commands.spawn((Mesh3d(meshes.add(Cylinder::new(9.0, 3.0))), MeshMaterial3d(dark.clone()), Transform::from_xyz(0.0, 1.5, 0.0), ChildOf(mount)));
        let head = commands.spawn((Transform::from_xyz(0.0, 6.0, 0.0), Visibility::default(), ChildOf(mount))).id();
        // The turret model: a 10 m armoured dome, its barrel turned to face forward (-Z).
        commands.spawn((
            SceneRoot(assets.load(GltfAssetLabel::Scene(0).from_asset("models/props/turret.glb"))),
            Transform::from_xyz(0.0, -3.0, 0.0).with_rotation(Quat::from_rotation_y(std::f32::consts::PI)),
            ChildOf(head),
        ));
        let mut muzzles = [Entity::PLACEHOLDER; 2];
        for (k, x) in [-0.3f32, 0.3].into_iter().enumerate() {
            muzzles[k] = commands.spawn((Transform::from_xyz(x, -2.6, -9.2), Visibility::default(), ChildOf(head))).id();
        }
        commands.entity(head).insert(Turret { muzzles });
    }
    // Freighter chin cannons: two stubby turrets under the nose.
    for x in [-2.4f32, 2.4] {
        let f = *freighter;
        commands.spawn((Mesh3d(meshes.add(Sphere::new(0.7).mesh().ico(3).unwrap())), MeshMaterial3d(dark.clone()), Transform::from_xyz(x, -1.6, -12.5), ChildOf(f)));
        commands.spawn((
            Mesh3d(meshes.add(Cylinder::new(0.14, 2.6))),
            MeshMaterial3d(trim.clone()),
            Transform::from_xyz(x, -1.6, -13.9).with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
            ChildOf(f),
        ));
        commands.spawn((FreighterGun, Transform::from_xyz(x, -1.6, -15.4), Visibility::default(), ChildOf(f)));
    }
    // Spinal mass driver: a long rail along the spine's back, firing forward (-Z).
    commands.spawn((Mesh3d(meshes.add(Cuboid::new(14.0, 10.0, 240.0))), MeshMaterial3d(dark.clone()), Transform::from_xyz(0.0, 66.0, -560.0), ChildOf(st)));
    for k in 0..12 {
        commands.spawn((Mesh3d(meshes.add(Cuboid::new(18.0, 3.0, 4.0))), MeshMaterial3d(trim.clone()), Transform::from_xyz(0.0, 70.0, -450.0 - k as f32 * 19.0), ChildOf(st)));
    }
    commands.spawn((SpinalMuzzle, Transform::from_xyz(0.0, 66.0, -690.0), Visibility::default(), ChildOf(st)));
}

/// Fires whatever the vessel you're flying carries.
#[allow(clippy::too_many_arguments)]
fn helm_weapons(
    mut commands: Commands,
    time: Res<Time>,
    (keys, mouse): (Res<ButtonInput<KeyCode>>, Res<ButtonInput<MouseButton>>),
    controls: Res<Controls>,
    mut armory: ResMut<Armory>,
    mut sfx: ResMut<SfxQueue>,
    (oa, bullets): (Option<Res<OrdnanceAssets>>, Option<Res<BulletAssets>>),
    player: Single<(&Player, &ChildOf)>,
    is_ship: Query<(), With<Ship>>,
    parents: Query<&ChildOf>,
    ships: Query<(&Ship, &GlobalTransform, Has<PlayerShip>, Has<Station>)>,
    camera: Single<&GlobalTransform, With<PlayerCamera>>,
    turrets: Query<&Turret>,
    spinal: Single<&GlobalTransform, With<SpinalMuzzle>>,
    globals: Query<&GlobalTransform>,
    chin: Query<&GlobalTransform, With<FreighterGun>>,
) {
    let dt = time.delta_secs();
    armory.cooldown = (armory.cooldown - dt).max(0.0);
    armory.spinal_cooldown = (armory.spinal_cooldown - dt).max(0.0);
    armory.gun_cool = (armory.gun_cool - dt).max(0.0);
    let (p, parent) = *player;
    if p.mode != Mode::Piloting || controls.scripted {
        return;
    }
    let (Some(oa), Some(bullets)) = (oa, bullets) else { return };
    let Some(vessel) = vessel_of(parent.parent(), &is_ship, &parents) else { return };
    let Ok((ship, gt, freighter, station)) = ships.get(vessel) else { return };
    if freighter && keys.just_pressed(KeyCode::KeyB) && armory.cooldown <= 0.0 && !ship.docked {
        // Bomb bay in the keel.
        armory.cooldown = 0.6;
        let at = gt.transform_point(Vec3::new(0.0, -2.0, 3.0)) + ship.vel * dt;
        commands.spawn((
            Bomb { vel: ship.vel + gt.rotation() * Vec3::new(0.0, -5.0, 0.0), life: 25.0, owner: vessel },
            Mesh3d(oa.bomb.clone()),
            MeshMaterial3d(oa.bomb_mat.clone()),
            Transform::from_translation(at).with_rotation(gt.rotation() * Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
        ));
        sfx.play_on(Sfx::Mine, at, 1.0, vessel);
    }
    if freighter && controls.grabbed && mouse.pressed(MouseButton::Left) && armory.gun_cool <= 0.0 {
        armory.gun_cool = 0.15;
        let aim = camera.translation() + camera.forward().as_vec3() * 1500.0 + ship.vel * dt;
        for m in &chin {
            let from = m.translation() + ship.vel * dt;
            let dir = (aim - from).normalize_or(gt.forward().as_vec3());
            let e = fire_carried(&mut commands, &bullets, None, from, dir * 800.0, ship.vel, 4.0, Some(vessel), true);
            commands.entity(e).insert(Blast(3.0));
        }
        sfx.play_on(Sfx::Driver, gt.translation(), 1.2, vessel);
    }
    if !station {
        return;
    }
    // Aim where the camera is looking, a few kilometres out.
    let aim = camera.translation() + camera.forward().as_vec3() * 4000.0;
    if controls.grabbed && mouse.pressed(MouseButton::Left) && armory.cooldown <= 0.0 {
        armory.cooldown = 0.2;
        let all: Vec<&Turret> = turrets.iter().collect();
        if !all.is_empty() {
            let t = all[armory.next % all.len()];
            for m in t.muzzles {
                if let Ok(mg) = globals.get(m) {
                    let from = mg.translation() + ship.vel * dt;
                    let dir = (aim - from).normalize_or(Vec3::NEG_Z);
                    let e = fire_carried(&mut commands, &bullets, None, from, dir * 1200.0, ship.vel, 12.0, Some(vessel), true);
                    commands.entity(e).insert(Blast(14.0));
                    sfx.play_on(Sfx::Cannon, from, 3.0, vessel);
                }
            }
            armory.next += 1;
        }
    }
    if keys.just_pressed(KeyCode::KeyB) && armory.spinal_cooldown <= 0.0 {
        armory.spinal_cooldown = 4.0;
        let from = spinal.translation() + ship.vel * dt;
        let dir = gt.rotation() * Vec3::NEG_Z;
        let e = fire_carried(&mut commands, &bullets, None, from, dir * 2500.0, ship.vel, 200.0, Some(vessel), true);
        commands.entity(e).insert((Blast(60.0), Transform::from_translation(from).looking_to(dir, Vec3::Y).with_scale(Vec3::new(2.0, 2.0, 30.0))));
        sfx.play_on(Sfx::Rail, from, 4.0, vessel);
    }
}

/// Station batteries swing to follow where you're looking.
fn aim_turrets(
    time: Res<Time>,
    player: Single<(&Player, &ChildOf)>,
    stations: Query<Entity, With<Station>>,
    parents: Query<&ChildOf, Without<Turret>>,
    camera: Single<&GlobalTransform, With<PlayerCamera>>,
    mut turrets: Query<(&mut Transform, &GlobalTransform, &ChildOf), With<Turret>>,
    globals: Query<&GlobalTransform, Without<Turret>>,
) {
    let (p, parent) = *player;
    let on_station = p.mode == Mode::Piloting && parents.get(parent.parent()).is_ok_and(|c| stations.contains(c.parent()));
    let aim = camera.translation() + camera.forward().as_vec3() * 4000.0;
    for (mut tf, _gt, mount) in &mut turrets {
        let Ok(mgt) = globals.get(mount.parent()) else { continue };
        let local = mgt.affine().inverse().transform_point3(aim);
        let target = if on_station && local.y > 0.0 {
            Transform::from_translation(tf.translation).looking_at(local, Vec3::Y).rotation
        } else {
            Quat::IDENTITY
        };
        tf.rotation = tf.rotation.slerp(target, (time.delta_secs() * 1.5).min(1.0));
    }
}

#[allow(clippy::type_complexity)]
fn fly_bombs(
    mut commands: Commands,
    time: Res<Time>,
    mut booms: ResMut<Explosions>,
    mut bombs: Query<(Entity, &mut Bomb, &mut Transform, Has<GhostBomb>)>,
    colliders: Query<(&Collider, &GlobalTransform)>,
    spheres: Query<(&HitSphere, &GlobalTransform)>,
    surfaces: Query<&GlobalTransform, With<crate::moon::Surface>>,
) {
    let dt = time.delta_secs();
    for (e, mut b, mut tf, ghost) in &mut bombs {
        b.life -= dt;
        // Gravity, near a world.
        for sgt in &surfaces {
            let to = sgt.translation() - tf.translation;
            if to.length() < crate::moon::R + 3000.0 {
                b.vel += to.normalize() * 9.8 * dt;
            }
        }
        tf.translation += b.vel * dt;
        let p = tf.translation;
        let hit = b.life <= 0.0
            || colliders.iter().any(|(c, gt)| c.owner != b.owner && penetrate_world(c, gt, p, 0.6).is_some())
            || spheres.iter().any(|(s, gt)| gt.translation().distance(p) < s.radius + 0.6);
        if hit {
            commands.entity(e).despawn();
            booms.0.push((p, 28.0, if ghost { 0.0 } else { 60.0 }, Some(b.owner)));
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn explode(
    mut commands: Commands,
    mut booms: ResMut<Explosions>,
    oa: Option<Res<OrdnanceAssets>>,
    mut damage: ResMut<DamageQueue>,
    mut gore: ResMut<Gore>,
    mut hurt: ResMut<HurtFlash>,
    mut sfx: ResMut<SfxQueue>,
    mut attacks: ResMut<crate::combat::Attacks>,
    spheres: Query<(&HitSphere, &GlobalTransform)>,
    bleeders: Query<(), With<Bleeds>>,
    (parents, ships): (Query<&ChildOf>, Query<(), With<crate::ship::Ship>>),
    player: Single<(Entity, &GlobalTransform), With<Player>>,
) {
    let Some(oa) = oa else { return };
    let (pe, pgt) = *player;
    for (at, radius, power, source) in booms.0.drain(..) {
        commands.spawn((
            Fireball { life: 0.9, max: 0.9, radius },
            Mesh3d(oa.ball.clone()),
            MeshMaterial3d(oa.fire.clone()),
            PointLight { color: Color::srgb(1.0, 0.6, 0.3), intensity: radius * radius * 4.0e4, range: radius * 6.0, ..default() },
            Transform::from_translation(at).with_scale(Vec3::splat(radius * 0.2)),
            NotShadowCaster,
        ));
        // (A ship's shell bursting out in space makes no sound but on the
        // hulls it hits; anything else is heard as usual.)
        let in_space = source.is_some_and(|s| ships.contains(s));
        if !in_space {
            sfx.play(Sfx::Cannon, at, 2.0 + radius * 0.15);
        }
        // (Another player's burst: their game deals its damage.)
        if power <= 0.0 {
            continue;
        }
        // Area damage, once per creature.
        let mut struck: Vec<Entity> = Vec::new();
        for (s, gt) in &spheres {
            if Some(s.owner) == source || struck.contains(&s.owner) || s.owner == pe {
                continue;
            }
            let d = gt.translation().distance(at) - s.radius;
            if d < radius {
                struck.push(s.owner);
                let amount = power * (1.0 - d.max(0.0) / radius);
                if in_space {
                    sfx.play_on(Sfx::Hull, at, 1.0 + amount * 0.02, s.owner);
                }
                damage.0.push((s.owner, amount));
                if let Some(src) = source {
                    attacks.0.push((s.owner, src, amount));
                }
                if bleeders.contains(s.owner) {
                    let deck = parents.get(s.owner).ok().map(|p| p.parent());
                    gore.0.push((gt.translation(), (gt.translation() - at).normalize_or(Vec3::Y) + Vec3::Y, 20, deck));
                }
            }
        }
        let d = pgt.translation().distance(at);
        if d < radius {
            damage.0.push((pe, power * 0.8 * (1.0 - d / radius)));
            hurt.0 = 1.0;
        }
    }
}

fn fade(mut commands: Commands, time: Res<Time>, mut q: Query<(Entity, &mut Fireball, &mut Transform, &mut PointLight)>) {
    for (e, mut f, mut tf, mut light) in &mut q {
        f.life -= time.delta_secs();
        if f.life <= 0.0 {
            commands.entity(e).despawn();
            continue;
        }
        let k = 1.0 - f.life / f.max;
        tf.scale = Vec3::splat(f.radius * (0.2 + k.sqrt() * 0.8));
        light.intensity *= 0.92;
    }
}

/// The turret model's barrel comes tilted up; level it (the battery head does the aiming).
fn level_turret_guns(mut guns: Query<(&Name, &ChildOf, &mut Transform), Added<Name>>, names: Query<&Name>) {
    for (n, parent, mut tf) in &mut guns {
        if n.as_str() == "gun" && names.get(parent.parent()).is_ok_and(|p| p.as_str() == "turret") {
            tf.rotation = Quat::IDENTITY;
        }
    }
}
