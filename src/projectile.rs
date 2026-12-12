//! Ballistics: bullets are real, fast-moving projectiles with tracers that
//! hit creatures (blood), walls and rock (sparks, scorch) and anything with
//! a collider. Also the gore system: blood spray that falls and splats.

use bevy::{light::NotShadowCaster, math::Affine3A, prelude::*};

use crate::{
    audio::{Sfx, SfxQueue},
    combat::{ray_spheres, Attacks, DamageQueue, HitSphere, HullSphere},
    physics::{penetrate_world, Collider},
    ship::Deck,
};

pub struct ProjectilePlugin;

impl Plugin for ProjectilePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Gore>()
            .init_resource::<NetHits>()
            .init_resource::<Impacts>()
            .add_systems(Startup, setup)
            .add_systems(Last, ready_bullets)
            .add_systems(Update, (gore_test, fly_bullets, show_impacts, spray_gore, fall_droplets, age_splats, fade_flashes, fade_bursts).chain().after(crate::player::PlayerSet).after(crate::ship::ShipSim));
    }
}

/// Another player's shot, as we see it: it flies, but hits nothing here
/// (their game says where it hit, and that's shown: see `Impacts`).
#[derive(Component)]
pub struct Ghost;

/// One of our shots the others see (multiplayer): its number, so we can
/// tell them where it hit.
#[derive(Component)]
pub struct NetShot(pub u16);

/// Where our numbered shots hit this frame: (number, world point, world
/// normal), for the network to pass on.
#[derive(Resource, Default)]
pub struct NetHits(pub Vec<(u16, Vec3, Vec3, bool)>);

/// Things that bleed when hit.
#[derive(Component)]
pub struct Bleeds;

/// A ghost that has run into something here: hidden and still, kept a
/// moment so the shooter's word of where it really hit still finds it.
#[derive(Component)]
pub struct Spent;

/// What a shot did where it hit: the sparks, scorch, flare, blood and
/// sound. Every game shows a hit the same way, from here: the shooter's
/// own hits and the hits other players' games tell of.
pub struct Impact {
    /// World point and surface normal, and the way the shot was going.
    pub at: Vec3,
    pub n: Vec3,
    pub dir: Vec3,
    pub heavy: bool,
    pub damage: f32,
    /// The shot's own colour (for the flare out in space).
    pub mat: Option<Handle<StandardMaterial>>,
    /// The deck it was flying on (None: out in the open).
    pub deck: Option<Entity>,
    pub blast: bool,
    /// Struck flesh: the blood lands on this deck.
    pub flesh: Option<Option<Entity>>,
    /// Out in space: what it struck (only heard aboard that).
    pub hull: Option<Entity>,
}

#[derive(Resource, Default)]
pub struct Impacts(pub Vec<Impact>);

#[derive(Component)]
pub struct Bullet {
    /// Velocity in the parent frame (a deck) or world frame.
    pub vel: Vec3,
    pub life: f32,
    pub damage: f32,
    pub shooter: Option<Entity>,
    pub heavy: bool,
    /// Has seen the end of a frame since it was fired (it flies from the
    /// next): by then the network has told the others of it. A shot that
    /// struck something close in its first frame used to be gone before
    /// it was ever told of, and the others saw no flash, no hit.
    pub out: bool,
}

/// Where a shot left the muzzle (its parent's frame): what the other
/// players' games are told, so their copy comes out of the gun too (by the
/// time it's told of, it has already flown a frame).
#[derive(Component, Clone, Copy)]
pub struct ShotFrom(pub Vec3);

#[derive(Component)]
struct Droplet {
    vel: Vec3,
    life: f32,
}

/// A blood droplet's own size (it's drawn stretched along its flight).
#[derive(Component)]
struct DropSize(f32);

/// A muzzle flash: time left, the carrier's velocity, frames drawn (it's
/// drawn at least twice, however slow the game is running).
#[derive(Component)]
struct Flash(f32, Vec3, u8);

/// A hit's flare out in space: swells fast, fades, and is drawn no smaller
/// than a few pixels however far off.
#[derive(Component)]
struct Burst {
    t: f32,
    life: f32,
    size: f32,
    /// Frames drawn (a short one is still drawn twice, however slow).
    frames: u8,
}

/// A mark left on a floor or wall: blood, or a scorch. It darkens and fades
/// away over its life (blood in about 25 s, a scorch in about a minute).
#[derive(Component)]
struct Splat {
    serial: u32,
    age: f32,
    life: f32,
    scorch: bool,
    stage: usize,
}

/// How many steps a mark fades through (one shared material each).
const FADE_STEPS: usize = 6;

/// Blood requests: (world position, world spray direction, amount, deck to
/// land on). The second list: blood this game decided on (a bite, a blast)
/// that the other players' games are told of (multiplayer; a shot's blood
/// goes with word of where it hit instead).
#[derive(Resource, Default)]
pub struct Gore(pub Vec<(Vec3, Vec3, usize, Option<Entity>)>, pub Vec<(Vec3, Vec3, usize, Option<Entity>)>);

impl Gore {
    /// Blood shown here and in the other players' games.
    pub fn shared(&mut self, at: Vec3, dir: Vec3, n: usize, deck: Option<Entity>) {
        self.0.push((at, dir, n, deck));
        self.1.push((at, dir, n, deck));
    }
}

#[derive(Resource)]
pub struct BulletAssets {
    tracer: Handle<Mesh>,
    tracer_mat: Handle<StandardMaterial>,
    heavy_mat: Handle<StandardMaterial>,
    flash_mat: Handle<StandardMaterial>,
    drop: Handle<Mesh>,
    blood: Handle<StandardMaterial>,
    /// Ragged splat shapes (with a few flung drops round them).
    splats: Vec<Handle<Mesh>>,
    /// Fading steps: fresh first.
    splat_mats: Vec<Handle<StandardMaterial>>,
    scorch_mats: Vec<Handle<StandardMaterial>>,
    spark: Handle<StandardMaterial>,
}

/// A ragged splat in the XY plane (facing +Z): a lumpy blob, and a few small
/// drops flung out round it.
fn splat_mesh(seed: u32) -> Mesh {
    use bevy::asset::RenderAssetUsages;
    use bevy::mesh::{Indices, PrimitiveTopology};
    let h = |k: u32| ((seed as f32 * 12.9898 + k as f32 * 78.233).sin() * 43758.547).fract().abs();
    let (mut pos, mut uv, mut idx) = (Vec::new(), Vec::new(), Vec::new());
    let blob = |c: Vec2, r: f32, lump: f32, k0: u32, pos: &mut Vec<[f32; 3]>, uv: &mut Vec<[f32; 2]>, idx: &mut Vec<u32>| {
        let base = pos.len() as u32;
        pos.push([c.x, c.y, 0.0]);
        uv.push([0.5 + c.x * 0.5, 0.5 + c.y * 0.5]);
        const N: u32 = 28;
        let (p1, p2, p3) = (h(k0) * 6.28, h(k0 + 1) * 6.28, h(k0 + 2) * 6.28);
        for i in 0..N {
            let a = i as f32 / N as f32 * std::f32::consts::TAU;
            let rr = r * (1.0 + lump * (0.35 * (a * 3.0 + p1).sin() + 0.2 * (a * 5.0 + p2).sin() + 0.12 * (a * 9.0 + p3).sin()));
            let p = c + Vec2::new(a.cos(), a.sin()) * rr;
            pos.push([p.x, p.y, 0.0]);
            uv.push([0.5 + p.x * 0.5, 0.5 + p.y * 0.5]);
            idx.extend_from_slice(&[base, base + 1 + i, base + 1 + (i + 1) % N]);
        }
    };
    blob(Vec2::ZERO, 0.75, 1.0, 1, &mut pos, &mut uv, &mut idx);
    for d in 0..(3 + (h(50) * 4.0) as u32) {
        let a = h(60 + d) * std::f32::consts::TAU;
        let at = Vec2::new(a.cos(), a.sin()) * (0.95 + h(70 + d) * 0.7);
        blob(at, 0.05 + h(80 + d) * 0.12, 0.4, 100 + d * 3, &mut pos, &mut uv, &mut idx);
    }
    let n = pos.len();
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 0.0, 1.0]; n])
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_indices(Indices::U32(idx))
}

fn setup(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>) {
    let glow = |materials: &mut Assets<StandardMaterial>, c: LinearRgba| {
        materials.add(StandardMaterial { base_color: Color::BLACK, emissive: c, ..default() })
    };
    commands.insert_resource(BulletAssets {
        tracer: meshes.add(Cuboid::new(1.0, 1.0, 1.0)),
        tracer_mat: glow(&mut materials, LinearRgba::rgb(14.0, 8.0, 2.5)),
        heavy_mat: glow(&mut materials, LinearRgba::rgb(20.0, 9.0, 2.0)),
        flash_mat: glow(&mut materials, LinearRgba::rgb(30.0, 18.0, 6.0)),
        drop: meshes.add(Sphere::new(1.0).mesh().ico(1).unwrap()),
        // Dark, not cartoon red: venous blood, wet.
        blood: materials.add(StandardMaterial { base_color: Color::srgb(0.2, 0.012, 0.01), perceptual_roughness: 0.3, reflectance: 0.4, ..default() }),
        splats: (0..6).map(|i| meshes.add(splat_mesh(i * 7 + 3))).collect(),
        // Wet and dark red when fresh; drying darker, browner and fainter.
        splat_mats: (0..FADE_STEPS)
            .map(|i| {
                let k = i as f32 / (FADE_STEPS - 1) as f32;
                materials.add(StandardMaterial {
                    base_color: Color::srgba(0.16 - 0.08 * k, 0.012 + 0.006 * k, 0.008 + 0.004 * k, 0.88 * (1.0 - k * 0.85)),
                    alpha_mode: AlphaMode::Blend,
                    perceptual_roughness: 0.2 + 0.6 * k,
                    reflectance: 0.5 - 0.3 * k,
                    ..default()
                })
            })
            .collect(),
        spark: glow(&mut materials, LinearRgba::rgb(20.0, 12.0, 4.0)),
        scorch_mats: (0..FADE_STEPS)
            .map(|i| {
                let k = i as f32 / (FADE_STEPS - 1) as f32;
                materials.add(StandardMaterial { base_color: Color::srgba(0.02, 0.018, 0.015, 0.85 * (1.0 - k * 0.85)), alpha_mode: AlphaMode::Blend, perceptual_roughness: 1.0, ..default() })
            })
            .collect(),
    });
}

/// Spawns a bullet. `parent` is the deck it's fired inside (positions and
/// velocity are then deck-local), or None for world space.
#[allow(clippy::too_many_arguments)]
pub fn fire(
    commands: &mut Commands,
    a: &BulletAssets,
    parent: Option<Entity>,
    from: Vec3,
    vel: Vec3,
    damage: f32,
    shooter: Option<Entity>,
    heavy: bool,
) -> Entity {
    fire_carried(commands, a, parent, from, vel, Vec3::ZERO, damage, shooter, heavy)
}

/// Fires from something moving at `carrier` (world m/s): the round leaves with
/// the carrier's velocity plus `rel`, so to the shooter it flies straight out
/// of the muzzle no matter how fast they're going. The tracer is drawn along
/// `rel` (how it looks from the moving gun) and the flash rides along.
#[allow(clippy::too_many_arguments)]
pub fn fire_carried(
    commands: &mut Commands,
    a: &BulletAssets,
    parent: Option<Entity>,
    from: Vec3,
    rel: Vec3,
    carrier: Vec3,
    damage: f32,
    shooter: Option<Entity>,
    heavy: bool,
) -> Entity {
    let vel = rel + carrier;
    let dir = rel.normalize_or(Vec3::Z);
    let len = if heavy { 4.0 } else { 0.7 };
    let w = if heavy { 0.12 } else { 0.025 };
    let mut e = commands.spawn((
        Bullet { vel, life: if heavy { 6.0 } else { 1.5 }, damage, shooter, heavy, out: false },
        ShotFrom(from),
        Mesh3d(a.tracer.clone()),
        MeshMaterial3d(if heavy { a.heavy_mat.clone() } else { a.tracer_mat.clone() }),
        Transform::from_translation(from).looking_to(dir, if dir.y.abs() > 0.9 { Vec3::X } else { Vec3::Y }).with_scale(Vec3::new(w, w, len)),
        NotShadowCaster,
    ));
    if let Some(p) = parent {
        e.insert(ChildOf(p));
    }
    let bullet = e.id();
    // Muzzle flash: a brief hot sphere and light, big and bright enough to
    // see on someone else's gun across a room (and lasting a few frames).
    let mut f = commands.spawn((
        Flash(0.07, carrier, 0),
        Mesh3d(a.drop.clone()),
        MeshMaterial3d(a.flash_mat.clone()),
        PointLight { color: Color::srgb(1.0, 0.7, 0.35), intensity: if heavy { 400_000.0 } else { 90_000.0 }, range: if heavy { 40.0 } else { 9.0 }, ..default() },
        Transform::from_translation(from).with_scale(Vec3::splat(if heavy { 0.6 } else { 0.13 })),
        NotShadowCaster,
    ));
    if let Some(p) = parent {
        f.insert(ChildOf(p));
    }
    bullet
}

/// Shells that burst on impact, with this blast radius.
#[derive(Component)]
pub struct Blast(pub f32);

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn fly_bullets(
    mut commands: Commands,
    time: Res<Time>,
    a: Option<Res<BulletAssets>>,
    mut damage: ResMut<DamageQueue>,
    (mut impacts, mut net_hits): (ResMut<Impacts>, ResMut<NetHits>),
    mut bullets: Query<(Entity, &mut Bullet, &mut Transform, Option<&ChildOf>, Option<&Blast>, Option<&MeshMaterial3d<StandardMaterial>>, (Has<Ghost>, Option<&NetShot>, Has<Spent>))>,
    mut booms: ResMut<crate::ordnance::Explosions>,
    frames: Query<&GlobalTransform>,
    decks: Query<(Entity, &Deck, &GlobalTransform, Option<&ChildOf>)>,
    spheres: Query<(&HitSphere, &GlobalTransform, Has<HullSphere>)>,
    mut attacks: ResMut<Attacks>,
    bleeders: Query<(), With<Bleeds>>,
    parents: Query<&ChildOf, Without<Bullet>>,
    colliders: Query<(&Collider, &GlobalTransform)>,
) {
    if a.is_none() {
        return;
    }
    let dt = time.delta_secs();
    for (e, mut b, mut tf, parent, blast, mat, (ghost, net, spent)) in &mut bullets {
        b.life -= dt;
        if b.life <= 0.0 {
            commands.entity(e).despawn();
            continue;
        }
        if spent || !b.out {
            continue;
        }
        let frame = parent.and_then(|p| frames.get(p.parent()).ok().copied()).unwrap_or(GlobalTransform::IDENTITY);
        let deck_e = parent.map(|p| p.parent());
        let p0 = tf.translation;
        let p1 = p0 + b.vel * dt;
        let w0 = frame.transform_point(p0);
        let w1 = frame.transform_point(p1);
        let seg = w1 - w0;
        let seg_len = seg.length().max(1e-4);
        let dir = seg / seg_len;
        // (Another player's shot stops at what it meets here, but shows
        // nothing: their game says what it really hit, and that's what's
        // shown, in every game alike.)

        // Creatures and other hit spheres.
        let mut hit: Option<(f32, Option<Entity>, Vec3)> = ray_spheres(w0, dir, seg_len, spheres.iter().filter(|s| parent.is_none() || !s.2).map(|s| (s.0, s.1)), b.shooter).map(|(o, t)| (t, Some(o), -dir));
        // Deck walls, floors and ceilings.
        if let Some((_, deck, _, _)) = deck_e.and_then(|d| decks.get(d).ok()) {
            // Ships parked on this deck: their hulls stop bullets too.
            let attached: Vec<(&Deck, Affine3A)> = decks
                .iter()
                .filter(|(e, _, _, p)| Some(*e) != deck_e && p.is_some_and(|p| Some(p.parent()) == deck_e))
                .map(|(_, d, gt, _)| (d, gt.affine().inverse() * frame.affine()))
                .collect();
            let steps = ((p1 - p0).length() / 0.1).ceil().max(1.0) as i32;
            for k in 1..=steps {
                let q = p0.lerp(p1, k as f32 / steps as f32);
                let hull = attached.iter().any(|(d, m)| d.solid_strict(m.transform_point3(q)));
                if deck.solid_at(q) || hull {
                    let t = seg_len * k as f32 / steps as f32;
                    if hit.is_none_or(|h| t < h.0) {
                        let prev = p0.lerp(p1, (k - 1) as f32 / steps as f32);
                        let n = frame.affine().transform_vector3((prev - q).normalize_or(Vec3::Y));
                        hit = Some((t, None, n));
                    }
                    break;
                }
            }
        }
        // Anything solid in space (only for shots fired out in space).
        let mut struck: Option<Entity> = None;
        if hit.is_none() && deck_e.is_none() {
            for (c, gt) in &colliders {
                if Some(c.owner) == b.shooter {
                    continue;
                }
                if let Some((n, _)) = penetrate_world(c, gt, w1, 0.0) {
                    // (Debug: BTF_SHOTLOG names what stops a shot right away.)
                    if std::env::var_os("BTF_SHOTLOG").is_some() && b.life > if b.heavy { 5.8 } else { 1.3 } {
                        println!("SHOTLOG early hit: collider owner {:?} (shooter {:?}) shape {:?}", c.owner, b.shooter, c.shape);
                    }
                    hit = Some((seg_len, None, n));
                    struck = Some(c.owner);
                    break;
                }
            }
        }

        let Some((t, owner, n)) = hit else {
            tf.translation = p1;
            continue;
        };
        let at = w0 + dir * t;
        if ghost {
            // (Debug: BTF_GHOSTLOG tells where others' shots stop here.)
            if std::env::var_os("BTF_GHOSTLOG").is_some() {
                eprintln!("GHOST stopped at {at:.1?} owner {owner:?} struck {struck:?} deck {deck_e:?} flown {:.2}s", if b.heavy { 6.0 } else { 1.5 } - b.life);
            }
            tf.translation = frame.affine().inverse().transform_point3(at);
            b.life = b.life.min(1.0);
            commands.entity(e).insert((Spent, Visibility::Hidden));
            continue;
        }
        let bleeds = owner.is_some_and(|o| bleeders.contains(o));
        if let Some(NetShot(id)) = net {
            if std::env::var_os("BTF_GHOSTLOG").is_some() {
                eprintln!("OWN hit {id} at {at:.1?} owner {owner:?} bleeds {bleeds} struck {struck:?}");
            }
            net_hits.0.push((*id, at, n, bleeds));
        }
        commands.entity(e).despawn();
        if let Some(Blast(r)) = blast {
            booms.0.push((at, *r, b.damage, b.shooter));
        }
        if let Some(o) = owner {
            damage.0.push((o, b.damage));
            if let Some(s) = b.shooter {
                attacks.0.push((o, s, b.damage));
            }
        }
        // (Blood lands on the deck the creature stands on.)
        let floor = owner.and_then(|o| parents.get(o).ok()).map(|p| p.parent());
        impacts.0.push(Impact {
            at,
            n,
            dir,
            heavy: b.heavy,
            damage: b.damage,
            mat: mat.map(|m| m.0.clone()),
            deck: deck_e,
            blast: blast.is_some(),
            flesh: bleeds.then_some(floor),
            hull: owner.or(struck),
        });
    }
}

/// Shows every hit (ours, and the ones other players' games tell of) the
/// same way: blood on flesh; otherwise sparks, a spark of light and the
/// ring of metal, a scorch on the wall, and out in space a flare in the
/// shot's colour.
fn show_impacts(
    mut commands: Commands,
    a: Option<Res<BulletAssets>>,
    mut impacts: ResMut<Impacts>,
    mut gore: ResMut<Gore>,
    mut sfx: ResMut<SfxQueue>,
    frames: Query<&GlobalTransform>,
    mut splats: Query<(Entity, &mut Splat)>,
) {
    let Some(a) = a else {
        impacts.0.clear();
        return;
    };
    for i in impacts.0.drain(..) {
        if let Some(floor) = i.flesh {
            gore.0.push((i.at, -i.dir * 0.6 + Vec3::Y * 0.5, if i.heavy { 26 } else { 10 }, floor));
            sfx.play(Sfx::Flesh, i.at, 1.0);
            continue;
        }
        let open = i.deck.is_none();
        if !open {
            sfx.play(Sfx::Metal, i.at, if i.heavy { 1.6 } else { 0.7 });
        } else if let Some(o) = i.hull {
            // Out in space, a hit is only heard aboard what it hit.
            sfx.play_on(Sfx::Hull, i.at, if i.heavy { 1.8 } else { 0.6 }, o);
        }
        if i.blast {
            // (Shells burst on their own.)
            continue;
        }
        // Out in space a hit flares where it lands, in the shot's own
        // colour, big enough to see from far off; aboard, a quick spark of
        // light off the wall.
        let size = if open { (if i.heavy { 3.2 } else { 1.8 }) * (i.damage / 6.0).clamp(0.7, 1.6) } else if i.heavy { 0.5 } else { 0.12 };
        let m = if open { i.mat.clone().unwrap_or_else(|| a.spark.clone()) } else { a.spark.clone() };
        commands.spawn((
            Burst { t: 0.0, life: if open { 0.35 } else { 0.09 }, size, frames: 0 },
            Mesh3d(a.drop.clone()),
            MeshMaterial3d(m),
            PointLight { color: Color::srgb(1.0, 0.85, 0.6), intensity: 6.0e5 * size, range: if open { 25.0 * size } else { 5.0 }, ..default() },
            Transform::from_translation(i.at + i.n * if open { 0.3 } else { 0.05 }).with_scale(Vec3::splat(size * 0.3)),
            NotShadowCaster,
        ));
        // Sparks.
        for k in 0..if open { 10 } else { 8 } {
            let j = Vec3::new((k as f32 * 2.3).sin(), (k as f32 * 1.7).cos(), (k as f32 * 3.1).sin()) * 0.5;
            commands.spawn((
                Droplet { vel: (i.n + j) * if open { 18.0 } else { 6.0 }, life: if open { 0.4 } else { 0.3 } },
                Mesh3d(a.drop.clone()),
                MeshMaterial3d(a.spark.clone()),
                Transform::from_translation(i.at).with_scale(Vec3::splat(if open { if i.heavy { 0.4 } else { 0.22 } } else if i.heavy { 0.15 } else { 0.035 })),
                NotShadowCaster,
            ));
        }
        if let (Some(d), false) = (i.deck, i.heavy) {
            // Scorch mark on the wall.
            let Ok(frame) = frames.get(d) else { continue };
            let local = frame.affine().inverse();
            let lp = local.transform_point3(i.at);
            let ln = local.transform_vector3(i.n).normalize_or(Vec3::Y);
            spawn_splat(&mut commands, &a, &mut splats, d, lp + ln * 0.01, ln, 0.05, true);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn spawn_splat(commands: &mut Commands, a: &BulletAssets, splats: &mut Query<(Entity, &mut Splat)>, deck: Entity, at: Vec3, n: Vec3, size: f32, scorch: bool) {
    let count = splats.iter().count();
    if count > 80 {
        if let Some((old, _)) = splats.iter().min_by_key(|(_, s)| s.serial) {
            commands.entity(old).despawn();
        }
    }
    let serial = splats.iter_mut().map(|(_, s)| s.serial).max().unwrap_or(0) + 1;
    let r = |k: u32| ((serial as f32 * 3.17 + k as f32 * 1.93).sin() * 43758.547).fract().abs();
    // Never the same twice: shape, turn, stretch and size.
    let shape = a.splats[serial as usize % a.splats.len()].clone();
    let size = size * (0.7 + r(1) * 0.6);
    let up = if n.y.abs() > 0.9 { Vec3::X } else { Vec3::Y };
    commands.spawn((
        Splat { serial, age: 0.0, life: if scorch { 60.0 } else { 25.0 }, scorch, stage: 0 },
        Mesh3d(shape),
        MeshMaterial3d(if scorch { a.scorch_mats[0].clone() } else { a.splat_mats[0].clone() }),
        Transform::from_translation(at + n * (serial % 7) as f32 * 0.0004)
            .looking_to(-n, up)
            .mul_transform(Transform::from_rotation(Quat::from_rotation_z(r(2) * std::f32::consts::TAU)))
            .with_scale(Vec3::new(size, size * (0.7 + r(3) * 0.5), size)),
        NotShadowCaster,
        ChildOf(deck),
    ));
}

/// Testing: BTF_GORE=1 sprays blood a couple of metres in front of you,
/// four times from 3 s (BTF_GORE=<s>: from then), shown to the other
/// players too.
fn gore_test(time: Res<Time>, mut gore: ResMut<Gore>, player: Query<&ChildOf, With<crate::player::Player>>, camera: Query<&GlobalTransform, With<crate::player::PlayerCamera>>, mut n: Local<u32>) {
    let from = std::env::var("BTF_GORE").ok().and_then(|v| v.parse::<f32>().ok()).filter(|t| *t > 1.5).unwrap_or(3.0);
    if std::env::var_os("BTF_GORE").is_none() || *n >= 4 || time.elapsed_secs() < from + *n as f32 * 0.6 {
        return;
    }
    let (Ok(c), Some(g)) = (player.single(), camera.iter().next()) else { return };
    let f = g.forward().as_vec3().with_y(0.0).normalize_or(Vec3::Z);
    let side = g.right().as_vec3() * (*n as f32 - 1.5) * 0.7;
    let at = (g.translation() + f * 5.0 + side).with_y(g.translation().y.min(1.3));
    gore.shared(at, g.right().as_vec3() * 0.6 + Vec3::Y * 0.4, if *n == 3 { 26 } else { 10 }, Some(c.parent()));
    *n += 1;
}

/// Marks dry, darken and fade, then go.
fn age_splats(mut commands: Commands, time: Res<Time>, a: Option<Res<BulletAssets>>, mut q: Query<(Entity, &mut Splat, &mut MeshMaterial3d<StandardMaterial>)>) {
    let Some(a) = a else { return };
    let dt = time.delta_secs();
    for (e, mut s, mut m) in &mut q {
        s.age += dt;
        if s.age >= s.life {
            commands.entity(e).despawn();
            continue;
        }
        // Fresh for the first third, then fading step by step.
        let k = ((s.age / s.life - 0.33) / 0.67).max(0.0);
        let stage = ((k * FADE_STEPS as f32) as usize).min(FADE_STEPS - 1);
        if stage != s.stage {
            s.stage = stage;
            m.0 = if s.scorch { a.scorch_mats[stage].clone() } else { a.splat_mats[stage].clone() };
        }
    }
}

/// Turns gore requests into flying droplets in the right deck's frame.
fn spray_gore(mut commands: Commands, a: Option<Res<BulletAssets>>, mut gore: ResMut<Gore>, frames: Query<&GlobalTransform>, time: Res<Time>) {
    let Some(a) = a else { return };
    let t = time.elapsed_secs();
    for (at, dir, n, deck) in gore.0.drain(..) {
        let frame = deck.and_then(|d| frames.get(d).ok().copied());
        let inv = frame.map(|f| f.affine().inverse());
        // A fine spray: many small drops, a few bigger ones, mostly out the
        // way the shot went, fanning.
        for k in 0..n * 2 {
            // (rem_euclid: fract() of a negative is negative, and drops came out huge.)
            let h = |j: f32| ((t * 97.0 + k as f32 * 12.9898 + j * 78.233).sin() * 43758.547).rem_euclid(1.0) - 0.5;
            let v = (dir.normalize_or(Vec3::Y) + Vec3::new(h(1.0), h(2.0) + 0.15, h(3.0)) * 0.9) * (1.5 + h(4.0).abs() * 7.0);
            let (pos, vel) = match inv {
                Some(i) => (i.transform_point3(at), i.transform_vector3(v)),
                None => (at, v),
            };
            let size = 0.006 + (h(5.0).abs() * 2.0).powi(3) * 0.022;
            let mut e = commands.spawn((
                Droplet { vel, life: 1.4 },
                DropSize(size),
                Mesh3d(a.drop.clone()),
                MeshMaterial3d(a.blood.clone()),
                Transform::from_translation(pos).with_scale(Vec3::splat(size)),
                NotShadowCaster,
            ));
            if let Some(d) = deck {
                e.insert(ChildOf(d));
            }
        }
    }
}

fn fall_droplets(
    mut commands: Commands,
    time: Res<Time>,
    a: Option<Res<BulletAssets>>,
    mut drops: Query<(Entity, &mut Droplet, &mut Transform, Option<&ChildOf>, &MeshMaterial3d<StandardMaterial>, Option<&DropSize>)>,
    mut splats: Query<(Entity, &mut Splat)>,
) {
    let Some(a) = a else { return };
    let dt = time.delta_secs();
    for (e, mut d, mut tf, parent, mat, drop) in &mut drops {
        d.life -= dt;
        d.vel.y -= 9.0 * dt;
        tf.translation += d.vel * dt;
        let is_blood = mat.0 == a.blood;
        // In flight, a drop is drawn stretched along its path (a streak, not a bead).
        if let Some(DropSize(r)) = drop {
            let speed = d.vel.length();
            if speed > 0.01 {
                tf.rotation = Quat::from_rotation_arc(Vec3::Z, d.vel / speed);
            }
            tf.scale = Vec3::new(*r, *r, *r * (1.0 + speed * 0.6).min(6.0));
        }
        if let (Some(p), true, true) = (parent, tf.translation.y <= 0.02, is_blood) {
            // Only the bigger drops leave a mark (the mist just goes).
            let r = drop.map(|d| d.0).unwrap_or(0.02);
            if r < 0.012 {
                commands.entity(e).despawn();
                continue;
            }
            let size = 0.05 + r * 6.0;
            spawn_splat(&mut commands, &a, &mut splats, p.parent(), Vec3::new(tf.translation.x, 0.012, tf.translation.z), Vec3::Y, size, false);
            commands.entity(e).despawn();
            continue;
        }
        if d.life <= 0.0 {
            commands.entity(e).despawn();
        }
    }
}

fn fade_flashes(mut commands: Commands, time: Res<Time>, mut q: Query<(Entity, &mut Flash, &mut Transform)>) {
    for (e, mut f, mut tf) in &mut q {
        tf.translation += f.1 * time.delta_secs();
        f.0 -= time.delta_secs();
        f.2 = f.2.saturating_add(1);
        if f.0 <= 0.0 && f.2 > 2 {
            commands.entity(e).despawn();
        }
    }
}

fn fade_bursts(mut commands: Commands, time: Res<Time>, camera: Query<&GlobalTransform, With<crate::player::PlayerCamera>>, mut q: Query<(Entity, &mut Burst, &mut Transform, &mut PointLight)>) {
    let eye = camera.iter().next().map(|g| g.translation());
    for (e, mut b, mut tf, mut light) in &mut q {
        b.t += time.delta_secs();
        b.frames = b.frames.saturating_add(1);
        let k = (b.t / b.life).min(if b.frames > 2 { f32::MAX } else { 0.9 });
        if k >= 1.0 {
            commands.entity(e).despawn();
            continue;
        }
        let far = eye.map_or(1.0, |c| (c.distance(tf.translation) * 0.006).max(1.0));
        let swell = (k * 5.0).min(1.0) * (1.0 - k).sqrt();
        tf.scale = Vec3::splat(b.size * far * (0.3 + 0.7 * swell));
        light.intensity = 6.0e5 * b.size * (1.0 - k) * (1.0 - k);
    }
}

/// Every shot fired this frame flies from the next (see `Bullet::out`).
fn ready_bullets(mut q: Query<&mut Bullet>) {
    for mut b in &mut q {
        if !b.out {
            b.out = true;
        }
    }
}
