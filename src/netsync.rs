//! Multiplayer, beyond the players themselves: what they do (hand guns,
//! the scanner, their ships' guns, turrets and target drones), and the
//! world's own movers (crew, droids, the crowd, traffic), which the host's
//! game runs for everyone.
//!
//! Who decides what: each player's game decides for them, the ship they fly
//! and any turrets they've set loose (and those turrets' drones); the
//! host's decides for everything else that moves. Damage goes to whoever
//! decides for the thing hit: a client's shot at a crewman is the host's to
//! deal; a hit on a ship is dealt in every game.

use std::collections::{HashMap, HashSet};

use bevy::prelude::*;

use crate::combat::{DamageQueue, DamageSet, Health, HitSphere, HullSphere};
use crate::fleet::arms::{self, Arms, Beam, Tracer};
use crate::net::{deck_index, deck_of, name_hash, now, Inbox, Net, RemoteShot, Role, K_BEAM, K_HIT, K_SHOT, R, W};
use crate::player::Player;
use crate::ship::{Deck, Ship, Vessel};

const K_PFIRE: u8 = 9;
const K_SCAN: u8 = 10;
const K_BEAMAIM: u8 = 11;
const K_TURRETS: u8 = 12;
const K_DRONES: u8 = 13;
const K_MOVERS: u8 = 14;
const K_DMG: u8 = 15;

/// How often turrets, beams and drones are told (per second).
const AIM_RATE: f32 = 20.0;
/// How often the world's movers are told.
const MOVER_RATE: f32 = 15.0;
/// Every mover again (moving or not) this often (s).
const MOVER_REFRESH: f32 = 4.0;

pub struct NetSyncPlugin;

impl Plugin for NetSyncPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Movers>()
            .init_resource::<Incoming>()
            .add_systems(Update, (key_movers, hear_fx, hear_hits, hear_ships, hear_movers, hear_damage).chain().after(crate::net::NetReceive).before(crate::ship::ShipSim))
            .add_systems(Update, fly_puppet_drones.after(hear_ships))
            .add_systems(PostUpdate, (tell_ship_fx, tell_gear, tell_movers, tell_bombs, tell_gore).after(arms::ArmsFx))
            .add_systems(PostUpdate, tell_sounds.after(arms::ArmsFx).before(crate::audio::SfxPlay))
            .add_systems(PostUpdate, pass_damage.in_set(NetDamage).after(arms::ArmsFx).before(DamageSet))
            .add_systems(PostUpdate, place_puppets.before(bevy::transform::TransformSystems::Propagate));
    }
}

const K_BOMB: u8 = 16;
const K_SFX: u8 = 17;
const K_GORE: u8 = 18;

/// The deck (not a ship's: the station, a world's ground, a wreck) a world
/// point is on, and its frame.
fn open_deck(at: Vec3, floors: &Query<(Entity, &Deck, &GlobalTransform)>, is_ship: &Query<(), With<Ship>>, parents: &Query<&ChildOf>) -> Option<(Entity, GlobalTransform)> {
    floors
        .iter()
        .find(|(d, dk, g)| {
            if crate::player::vessel_of(*d, is_ship, parents).is_some() {
                return false;
            }
            let l = g.affine().inverse().transform_point3(at);
            dk.ceiling_at(l.xz()).is_some_and(|c| l.y > dk.ground_y(l.xz()) - 0.5 && l.y < c + 0.5)
        })
        .map(|(d, _, g)| (d, *g))
}

/// Blood this game decided on (bites, blasts) goes to the others.
#[allow(clippy::type_complexity)]
fn tell_gore(
    net: Res<Net>,
    origin: Res<crate::origin::Origin>,
    mut gore: ResMut<crate::projectile::Gore>,
    (is_ship, parents, kids, decks): (Query<(), With<Ship>>, Query<&ChildOf>, Query<&Children>, Query<(), With<Deck>>),
    vessels: Query<&Vessel>,
    gts: Query<&GlobalTransform>,
) {
    let out: Vec<_> = gore.1.drain(..).collect();
    if !net.live() {
        return;
    }
    for (at, dir, n, deck) in out {
        let ship = deck.and_then(|d| crate::player::vessel_of(d, &is_ship, &parents).map(|s| (d, s)));
        let w = match ship.and_then(|(d, s)| vessels.get(s).ok().map(|v| (d, s, v))) {
            Some((d, s, v)) => {
                let Ok(g) = gts.get(d) else { continue };
                W::new(K_GORE).u8(net.me).u32(name_hash(v.name)).u8(deck_index(d, s, &kids, &decks)).v3(g.affine().inverse().transform_point3(at))
            }
            None => W::new(K_GORE).u8(net.me).u32(0).u8(0).v3(at + origin.0),
        };
        net.send_all(&w.v3(dir).u8(n.min(255) as u8).0, None);
    }
}

/// Where damage is passed between games (before anything shields it).
#[derive(SystemSet, Debug, Hash, PartialEq, Eq, Clone)]
pub struct NetDamage;

// ---------------------------------------------------------------------------
// Ships' guns: beams, turrets, drones.

/// One of our beams the others see, by number.
#[derive(Component)]
pub struct NetBeam(u16);

/// Another player's beam: (their number, the beam's).
#[derive(Component)]
struct RemoteBeam(u8, u16);

/// One of our target drones, by number.
#[derive(Component)]
struct NetDrone(u16);

/// Another player's target drone, flying the orbit theirs flies:
/// (their number, ship, drone number; radius, height, angle, rate).
#[derive(Component)]
pub struct PuppetDrone {
    pid: u8,
    ship: u32,
    id: u16,
    orbit: [f32; 4],
    seen: f32,
}

/// The ships this game decides for: the one you fly, and any whose turrets
/// you've set loose.
fn ours<'a>(flying: Option<Entity>, ships: impl Iterator<Item = (Entity, &'a Arms)>) -> HashSet<Entity> {
    let mut s: HashSet<Entity> = ships.filter(|(_, a)| a.auto).map(|(e, _)| e).collect();
    s.extend(flying);
    s
}

fn flown(player: &Query<(Entity, &Player, &ChildOf)>, is_ship: &Query<(), With<Ship>>, parents: &Query<&ChildOf>) -> Option<Entity> {
    let (_, p, c) = player.single().ok()?;
    if p.mode != crate::player::Mode::Piloting {
        return None;
    }
    crate::player::vessel_of(c.parent(), is_ship, parents)
}

/// Our ships' shots, beams (and where they point), turrets and drones go out.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn tell_ship_fx(
    mut commands: Commands,
    time: Res<Time>,
    mut net: ResMut<Net>,
    origin: Res<crate::origin::Origin>,
    mats: Res<Assets<StandardMaterial>>,
    (player, is_ship, parents): (Query<(Entity, &Player, &ChildOf)>, Query<(), With<Ship>>, Query<&ChildOf>),
    ships: Query<(Entity, &Vessel, &Ship, Option<&Arms>)>,
    shots: Query<(Entity, &crate::projectile::Bullet, &Transform, Option<&Tracer>, &MeshMaterial3d<StandardMaterial>, Option<&crate::projectile::Blast>, Option<&crate::projectile::ShotFrom>), (Added<crate::projectile::Bullet>, Without<crate::projectile::Ghost>, Without<ChildOf>)>,
    beams: Query<(Entity, &Beam, Option<&NetBeam>, Option<&arms::BeamLook>, &MeshMaterial3d<StandardMaterial>)>,
    drones: Query<(Entity, &arms::Drone, Option<&NetDrone>)>,
    (mut next, mut ids): (Local<f32>, Local<u16>),
) {
    if !net.live() {
        return;
    }
    let mine = ours(flown(&player, &is_ship, &parents), ships.iter().filter_map(|(e, _, _, a)| a.map(|a| (e, a))));
    let hash = |e: Entity| ships.get(e).map(|s| name_hash(s.1.name)).unwrap_or(0);
    for (e, b, tf, tr, m, blast, from) in &shots {
        let Some(s) = b.shooter.filter(|s| mine.contains(s)) else { continue };
        // (Shots drawn as fleet tracers say how; the rest, their size as is.)
        let (scale, streak) = tr.map(|t| (t.0, t.1)).unwrap_or((tf.scale, -1.0));
        let carrier = ships.get(s).map(|x| x.2.vel).unwrap_or_default();
        net.next_shot = net.next_shot.wrapping_add(1);
        let id = net.next_shot;
        commands.entity(e).insert(crate::projectile::NetShot(id));
        // (Out of the gun, not where it's flown to by now.)
        let at = from.map_or(tf.translation, |f| f.0);
        let w = W::new(K_SHOT).u8(net.me).u32(hash(s)).u16(id).v3(at + origin.0).v3(b.vel - carrier).v3(carrier).v3(scale).f32(streak).v3(arms::glow_of(&mats, &m.0)).u8(b.heavy as u8).f32(blast.map(|b| b.0).unwrap_or(0.0));
        net.send_all(&w.0, None);
    }
    // New beams: from where, which way, how long, what colour.
    for (e, b, nb, look, m) in &beams {
        let (ship, from, dir, t, life, ghost) = arms::beam_state(b);
        if ghost || nb.is_some() || !mine.contains(&ship) {
            continue;
        }
        *ids = ids.wrapping_add(1);
        commands.entity(e).insert(NetBeam(*ids));
        let glow = look.map(|l| l.glow).unwrap_or_else(|| arms::glow_of(&mats, &m.0));
        let w = W::new(K_BEAM).u8(net.me).u32(hash(ship)).u16(*ids).v3(from).v3(dir).f32(life - t).v3(glow);
        net.send_all(&w.0, None);
    }
    let t = now(&time);
    if t < *next {
        return;
    }
    *next = t + 1.0 / AIM_RATE;
    // Where every beam of ours points now, as its gun turns.
    for (_, b, nb, ..) in &beams {
        let (ship, from, dir, ..) = arms::beam_state(b);
        if let Some(nb) = nb {
            net.send_all(&W::new(K_BEAMAIM).u8(net.me).u32(hash(ship)).u16(nb.0).v3(from).v3(dir).0, None);
        }
    }
    // How our turrets are laid, and our drones' orbits.
    for &s in &mine {
        let Ok((_, v, _, Some(a))) = ships.get(s) else { continue };
        let lays = arms::turret_lays(a);
        if !lays.is_empty() {
            let mut w = W::new(K_TURRETS).u8(net.me).u32(name_hash(v.name)).u8(lays.len().min(60) as u8);
            for (y, p) in lays.iter().take(60) {
                w = w.f32(*y).f32(*p);
            }
            net.send_all(&w.0, None);
        }
        let mut list = Vec::new();
        for (e, d, nd) in &drones {
            let (home, orbit) = arms::drone_orbit(d);
            if home != s {
                continue;
            }
            let id = match nd {
                Some(n) => n.0,
                None => {
                    *ids = ids.wrapping_add(1);
                    commands.entity(e).insert(NetDrone(*ids));
                    *ids
                }
            };
            list.push((id, orbit));
        }
        if a.auto {
            let mut w = W::new(K_DRONES).u8(net.me).u32(name_hash(v.name)).u8(list.len().min(40) as u8);
            for (id, o) in list.iter().take(40) {
                w = w.u16(*id).f32(o[0]).f32(o[1]).f32(o[2]).f32(o[3]);
            }
            net.send_all(&w.0, None);
        }
    }
}

/// Their beams (begun and steered), turrets and drones, on our copies.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn hear_ships(
    mut commands: Commands,
    time: Res<Time>,
    inbox: Res<Inbox>,
    net: Res<Net>,
    aa: Option<Res<arms::ArmsAssets>>,
    (mut meshes, mut materials): (ResMut<Assets<Mesh>>, ResMut<Assets<StandardMaterial>>),
    vessels: Query<(Entity, &Vessel)>,
    mut armed: Query<&mut Arms>,
    mut pose: Query<&mut Transform, (Without<Ship>, Without<PuppetDrone>)>,
    mut beams: Query<(&RemoteBeam, &mut Beam)>,
    mut puppets: Query<(Entity, &mut PuppetDrone, &Transform), Without<Ship>>,
    (gts, mut booms): (Query<&GlobalTransform>, ResMut<crate::ordnance::Explosions>),
    mut look: Local<Option<(Handle<Mesh>, Handle<Mesh>, Handle<StandardMaterial>, Handle<StandardMaterial>)>>,
) {
    let Some(aa) = aa else { return };
    let t = now(&time);
    let by_hash: HashMap<u32, Entity> = vessels.iter().map(|(e, v)| (name_hash(v.name), e)).collect();
    for (kind, bytes) in &inbox.0 {
        let Some((_, mut r)) = R::open(bytes) else { continue };
        match *kind {
            K_BEAM => {
                let (Some(pid), Some(h), Some(id), Some(from), Some(dir), Some(life), Some(glow)) = (r.u8(), r.u32(), r.u16(), r.v3(), r.v3(), r.f32(), r.v3()) else { continue };
                if pid == net.me {
                    continue;
                }
                let Some(&ship) = by_hash.get(&h) else { continue };
                let mat = arms::glow_mat(&aa, &mut materials, glow);
                let e = arms::remote_beam(&mut commands, &aa, mat, ship, from, dir, life.clamp(0.05, 3.0));
                commands.entity(e).insert(RemoteBeam(pid, id));
            }
            K_BEAMAIM => {
                let (Some(pid), Some(_h), Some(id), Some(from), Some(dir)) = (r.u8(), r.u32(), r.u16(), r.v3(), r.v3()) else { continue };
                for (rb, mut b) in &mut beams {
                    if rb.0 == pid && rb.1 == id {
                        arms::steer_beam(&mut b, from, dir);
                    }
                }
            }
            K_TURRETS => {
                let (Some(pid), Some(h), Some(n)) = (r.u8(), r.u32(), r.u8()) else { continue };
                if pid == net.me {
                    continue;
                }
                let lays: Vec<(f32, f32)> = (0..n).map_while(|_| Some((r.f32()?, r.f32()?))).collect();
                let Some(&ship) = by_hash.get(&h) else { continue };
                // (Not the turrets we're working ourselves.)
                if let Ok(mut a) = armed.get_mut(ship) {
                    if !a.auto {
                        arms::lay_turrets(&mut a, &lays, &mut pose);
                    }
                }
            }
            K_DRONES => {
                let (Some(pid), Some(h), Some(n)) = (r.u8(), r.u32(), r.u8()) else { continue };
                if pid == net.me {
                    continue;
                }
                let list: Vec<(u16, [f32; 4])> = (0..n).map_while(|_| Some((r.u16()?, [r.f32()?, r.f32()?, r.f32()?, r.f32()?]))).collect();
                let Some(&home) = by_hash.get(&h) else { continue };
                // Gone from their list: shot down (or called in).
                for (e, pd, tf) in &puppets {
                    if pd.pid == pid && pd.ship == h && !list.iter().any(|(id, _)| *id == pd.id) {
                        if let Ok(g) = gts.get(home) {
                            booms.0.push((g.transform_point(tf.translation), 6.0, 0.0, Some(home)));
                        }
                        commands.entity(e).try_despawn();
                    }
                }
                let (ball, ring, body, lamp) = look
                    .get_or_insert_with(|| {
                        (
                            meshes.add(Sphere::new(1.0).mesh().ico(2).unwrap()),
                            meshes.add(Torus::new(1.15, 1.45)),
                            materials.add(StandardMaterial { base_color: Color::srgb(0.85, 0.35, 0.1), metallic: 0.6, perceptual_roughness: 0.4, ..default() }),
                            materials.add(StandardMaterial { base_color: Color::BLACK, emissive: LinearRgba::rgb(8.0, 2.0, 0.5), ..default() }),
                        )
                    })
                    .clone();
                for (id, orbit) in list {
                    if let Some((_, mut pd, _)) = puppets.iter_mut().find(|(_, pd, _)| pd.pid == pid && pd.ship == h && pd.id == id) {
                        pd.orbit = orbit;
                        pd.seen = t;
                        continue;
                    }
                    let [rr, y, a, _] = orbit;
                    let e = commands
                        .spawn((
                            PuppetDrone { pid, ship: h, id, orbit, seen: t },
                            Health::new(25.0),
                            Name::new("TARGET DRONE"),
                            Mesh3d(ball.clone()),
                            MeshMaterial3d(body.clone()),
                            Transform::from_xyz(a.cos() * rr, y, a.sin() * rr).with_scale(Vec3::splat(2.0)),
                            Visibility::default(),
                            ChildOf(home),
                        ))
                        .id();
                    commands.spawn((Mesh3d(ring.clone()), MeshMaterial3d(lamp.clone()), Transform::default(), bevy::light::NotShadowCaster, ChildOf(e)));
                    commands.spawn((HitSphere { radius: 2.4, owner: e }, HullSphere, Transform::default(), Visibility::default(), ChildOf(e)));
                }
            }
            _ => {}
        }
    }
    // (Their drones, unheard of for a while: they've gone.)
    for (e, pd, _) in &puppets {
        if t - pd.seen > 3.0 {
            commands.entity(e).try_despawn();
        }
    }
}

/// Their drones fly the orbits theirs fly (the same sum, so the same place).
fn fly_puppet_drones(time: Res<Time>, mut q: Query<(&mut PuppetDrone, &mut Transform)>) {
    let dt = time.delta_secs();
    let t = time.elapsed_secs();
    for (mut d, mut tf) in &mut q {
        let [r, y, a, w] = d.orbit;
        let a = a + w * dt;
        d.orbit[2] = a;
        tf.translation = Vec3::new(a.cos() * r, y + (t * 0.3 + a).sin() * r * 0.08, a.sin() * r);
        tf.rotate_y(dt * 0.8);
    }
}

// ---------------------------------------------------------------------------
// Hand guns and the scanner.

/// Our shots on foot and the scanner's beam go out (where on which deck).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn tell_gear(
    mut commands: Commands,
    mut net: ResMut<Net>,
    origin: Res<crate::origin::Origin>,
    gear: Res<crate::gear::Gear>,
    player: Query<(Entity, &ChildOf), With<Player>>,
    (is_ship, parents, kids, decks): (Query<(), With<Ship>>, Query<&ChildOf>, Query<&Children>, Query<(), With<Deck>>),
    vessels: Query<&Vessel>,
    gts: Query<&GlobalTransform>,
    shots: Query<(Entity, &crate::projectile::Bullet, Option<&crate::projectile::ShotFrom>, &Transform, Option<&ChildOf>), (Added<crate::projectile::Bullet>, Without<crate::projectile::Ghost>)>,
    keyed: Query<&NetKey>,
    (time, mut shots_taken): (Res<Time>, Local<HashMap<String, (u32, f32)>>),
) {
    if !net.live() {
        return;
    }
    let Ok((pe, c)) = player.single() else { return };
    let deck = c.parent();
    let ship = crate::player::vessel_of(deck, &is_ship, &parents);
    let (hash, di) = match ship.and_then(|s| vessels.get(s).ok().map(|v| (s, v))) {
        Some((s, v)) => (name_hash(v.name), deck_index(deck, s, &kids, &decks)),
        None => (0, 0),
    };
    // (In the deck's frame; out in the open, the universe's.)
    let to_local = |w: Vec3| if hash == 0 { w + origin.0 } else { gts.get(deck).map(|g| g.affine().inverse().transform_point3(w)).unwrap_or(w) };
    use crate::gear::Item;
    let item = match gear.item {
        Item::Carbine => 3,
        Item::Relic => 4,
        _ => 1,
    };
    for (e, b, from, tf, parent) in &shots {
        // (Out of the muzzle, not where it's flown to by now.)
        let tf = &Transform::from_translation(from.map_or(tf.translation, |f| f.0));
        // (The host's movers shoot too: traffic out in the open.)
        if let (Role::Host, None, Some(key)) = (net.role, parent, b.shooter.and_then(|s| keyed.get(s).ok())) {
            net.next_shot = net.next_shot.wrapping_add(1);
            let id = net.next_shot;
            commands.entity(e).insert(crate::projectile::NetShot(id));
            // (The shooter's mover number where a ship's name would go.)
            net.send_all(&W::new(K_PFIRE).u8(net.me).u16(id).u32(key.0).u8(0).v3(tf.translation + origin.0).v3(b.vel).u8(5).0, None);
            continue;
        }
        // (And its people shooting aboard somewhere: guards, crew. Sent
        // like a player's shot, with the shooter's mover number after.)
        if let (Role::Host, Some(p), Some(key)) = (net.role, parent, b.shooter.and_then(|s| keyed.get(s).ok())) {
            let d = p.parent();
            let ship = crate::player::vessel_of(d, &is_ship, &parents);
            let (h, di, pos, vel) = match ship.and_then(|s| vessels.get(s).ok().map(|v| (s, v))) {
                Some((s, v)) => (name_hash(v.name), deck_index(d, s, &kids, &decks), tf.translation, b.vel),
                None => {
                    let Ok(g) = gts.get(d) else { continue };
                    (0, 0, g.transform_point(tf.translation) + origin.0, g.affine().transform_vector3(b.vel))
                }
            };
            net.next_shot = net.next_shot.wrapping_add(1);
            let id = net.next_shot;
            commands.entity(e).insert(crate::projectile::NetShot(id));
            net.send_all(&W::new(K_PFIRE).u8(net.me).u16(id).u32(h).u8(di).v3(pos).v3(vel).u8(6).u32(key.0).0, None);
            continue;
        }
        if b.shooter != Some(pe) {
            if std::env::var_os("BTF_GHOSTLOG").is_some() {
                eprintln!("SHOT not sent: shooter {:?} keyed {} parent {:?} role host {}", b.shooter, b.shooter.is_some_and(|s| keyed.contains(s)), parent.map(|p| p.parent()), net.role == Role::Host);
            }
            continue;
        }
        net.next_shot = net.next_shot.wrapping_add(1);
        let id = net.next_shot;
        commands.entity(e).insert(crate::projectile::NetShot(id));
        // (Off any ship the shot is on some other deck: a world's ground,
        // the station. Their game finds that deck from the world point.)
        let (pos, vel) = if hash == 0 {
            match parent.and_then(|p| gts.get(p.parent()).ok()) {
                Some(g) => (g.transform_point(tf.translation) + origin.0, g.affine().transform_vector3(b.vel)),
                None => (tf.translation + origin.0, b.vel),
            }
        } else {
            (tf.translation, b.vel)
        };
        net.send_all(&W::new(K_PFIRE).u8(net.me).u16(id).u32(hash).u8(di).v3(pos).v3(vel).u8(item).0, None);
        fireshot(&mut commands, "own_fire", time.elapsed_secs(), &mut shots_taken);
    }
    if let Some((a, b)) = gear.scan_beam {
        net.send_all(&W::new(K_SCAN).u8(net.me).u32(hash).u8(di).v3(to_local(a)).v3(to_local(b)).0, None);
    }
}

/// Testing: BTF_FIRESHOT=<dir> takes a picture the very frame a shot goes
/// off or a hit is shown (`tag`_<n>.png, a few of each, spaced out), to
/// compare what each game shows.
fn fireshot(commands: &mut Commands, tag: &str, t: f32, last: &mut HashMap<String, (u32, f32)>) {
    let Some(dir) = std::env::var_os("BTF_FIRESHOT") else { return };
    let e = last.entry(tag.to_string()).or_insert((0, -10.0));
    if e.0 >= 8 || t - e.1 < 0.6 {
        return;
    }
    let path = std::path::Path::new(&dir).join(format!("{tag}_{}.png", e.0));
    *e = (e.0 + 1, t);
    commands.spawn(bevy::render::view::screenshot::Screenshot::primary_window()).observe(bevy::render::view::screenshot::save_to_disk(path));
}

/// Their shots on foot (seen, heard, harmless here) and their scanning.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn hear_fx(
    mut commands: Commands,
    inbox: Res<Inbox>,
    net: Res<Net>,
    origin: Res<crate::origin::Origin>,
    bullets: Option<Res<crate::projectile::BulletAssets>>,
    fx: Option<Res<crate::gear::FxAssets>>,
    mut sfx: ResMut<crate::audio::SfxQueue>,
    vessels: Query<(Entity, &Vessel)>,
    (kids, decks, gts): (Query<&Children>, Query<(), With<Deck>>, Query<&GlobalTransform>),
    movers: Res<Movers>,
    (floors, is_ship, parents): (Query<(Entity, &Deck, &GlobalTransform)>, Query<(), With<Ship>>, Query<&ChildOf>),
    (time, mut shots_taken): (Res<Time>, Local<HashMap<String, (u32, f32)>>),
    mut gore: ResMut<crate::projectile::Gore>,
) {
    let (Some(bullets), Some(fx)) = (bullets, fx) else { return };
    let place = |h: u32, di: u8| -> Option<Option<Entity>> {
        if h == 0 {
            return Some(None);
        }
        let ship = vessels.iter().find(|(_, v)| name_hash(v.name) == h)?.0;
        Some(Some(deck_of(ship, di, &kids, &decks)?))
    };
    for (kind, bytes) in &inbox.0 {
        let Some((_, mut r)) = R::open(bytes) else { continue };
        match *kind {
            K_PFIRE => {
                let (Some(pid), Some(sid), Some(h), Some(di), Some(pos), Some(vel), Some(item)) = (r.u8(), r.u16(), r.u32(), r.u8(), r.v3(), r.v3(), r.u8()) else { continue };
                if pid == net.me {
                    continue;
                }
                // (A traffic ship's shot: out in the open, and it passes
                // out of its own gun.)
                let (deck, shooter) = if item == 5 {
                    (None, movers.0.get(&h).copied())
                } else {
                    let Some(deck) = place(h, di) else { continue };
                    // (One of the host's people: which one, after.)
                    let who = if item == 6 { r.u32().and_then(|k| movers.0.get(&k).copied()) } else { None };
                    (deck, who)
                };
                let mut at = if deck.is_none() { pos - origin.0 } else { pos };
                let mut vel = vel;
                // (Fired on foot somewhere that isn't a ship: the station,
                // a world's ground, a wreck. It flies on that deck here, so
                // it meets the same walls, ground and people.)
                let deck = match deck {
                    None if item != 5 => open_deck(at, &floors, &is_ship, &parents).map(|(d, g)| {
                        let inv = g.affine().inverse();
                        at = inv.transform_point3(at);
                        vel = inv.transform_vector3(vel);
                        d
                    }),
                    d => d,
                };
                let relic = item == 4;
                let e = crate::projectile::fire(&mut commands, &bullets, deck, at, vel, 0.0, shooter, relic);
                if std::env::var_os("BTF_GHOSTLOG").is_some() {
                    eprintln!("GHOST fired by {pid} item {item} ship {h:08x} deck {deck:?} at {at:.1?}");
                }
                commands.entity(e).insert((crate::projectile::Ghost, RemoteShot(pid, sid)));
                fireshot(&mut commands, if item == 6 { "their_npc_fire" } else { "their_fire" }, time.elapsed_secs(), &mut shots_taken);
                let world = match deck {
                    Some(d) => gts.get(d).map(|g| g.transform_point(at)).unwrap_or(at),
                    None => at,
                };
                use crate::audio::Sfx;
                let s = match item {
                    // (A ship's gun out in space: not heard.)
                    5 => continue,
                    3 | 6 => Sfx::Carbine,
                    4 => Sfx::Cannon,
                    _ => Sfx::Pistol,
                };
                sfx.play(s, world, if relic { 0.5 } else { 1.0 });
            }
            K_GORE => {
                let (Some(pid), Some(h), Some(di), Some(pos), Some(dir), Some(n)) = (r.u8(), r.u32(), r.u8(), r.v3(), r.v3(), r.u8()) else { continue };
                if pid == net.me {
                    continue;
                }
                // (On a ship's deck, in its frame; anywhere else, the
                // universe's, and it lands on whatever deck is there.)
                let (at, deck) = if h == 0 {
                    let at = pos - origin.0;
                    (at, open_deck(at, &floors, &is_ship, &parents).map(|(d, _)| d))
                } else {
                    let Some(Some(d)) = place(h, di) else { continue };
                    let Ok(g) = gts.get(d) else { continue };
                    (g.transform_point(pos), Some(d))
                };
                if std::env::var_os("BTF_GHOSTLOG").is_some() {
                    eprintln!("GORE heard from {pid} at {at:.1?} deck {deck:?} amount {n}");
                }
                gore.0.push((at, dir, n as usize, deck));
            }
            K_SCAN => {
                let (Some(pid), Some(h), Some(di), Some(a), Some(b)) = (r.u8(), r.u32(), r.u8(), r.v3(), r.v3()) else { continue };
                if pid == net.me {
                    continue;
                }
                let Some(deck) = place(h, di) else { continue };
                let (a, b) = match deck {
                    Some(d) => match gts.get(d) {
                        Ok(g) => (g.transform_point(a), g.transform_point(b)),
                        Err(_) => continue,
                    },
                    None => (a - origin.0, b - origin.0),
                };
                crate::gear::spawn_beam(&mut commands, &fx, &fx.scan_mat, a, b, 0.008, 0.06);
            }
            _ => {}
        }
    }
}

// ---------------------------------------------------------------------------
// The world's movers.

/// Something that moves on its own, known by the same number in every game
/// (from what it is, where it's put and where it starts).
#[derive(Component, Clone, Copy)]
pub struct NetKey(pub u32);

/// (Client) a mover the host runs: it goes where the host says.
#[derive(Component)]
pub struct Puppet {
    at: Vec3,
    rot: Quat,
    /// In the universe's frame (traffic), not its parent's.
    world: bool,
    heard: bool,
    /// Where it's shown, easing toward `at` (whatever its own ways would
    /// have it do here, this is where it is).
    shown: Option<(Vec3, Quat)>,
}

/// Every mover by its number.
#[derive(Resource, Default)]
struct Movers(HashMap<u32, Entity>);

fn fnv(h: u32, bytes: &[u8]) -> u32 {
    bytes.iter().fold(h, |h, b| (h ^ *b as u32).wrapping_mul(16777619))
}

/// New movers get their numbers (and, in a client, are handed to the host).
#[allow(clippy::type_complexity)]
fn key_movers(
    mut commands: Commands,
    net: Res<Net>,
    mut movers: ResMut<Movers>,
    new: Query<
        (Entity, &Transform, Option<&ChildOf>, Has<crate::wander::Walker>, Has<crate::universe::Traffic>),
        Or<(
            Added<crate::wander::Walker>,
            Added<crate::universe::Traffic>,
            Added<crate::bazaar::Npc>,
            // (Station security: posted the same in every game.)
            Added<crate::law::Guard>,
            // (Creatures too: the host's game says where they go and when
            // they die.)
            Added<crate::fauna::Grazer>,
            Added<crate::fauna::Skitterer>,
            Added<crate::fauna::Glider>,
            Added<crate::critters::Critter>,
            Added<crate::trex::Dino>,
            Added<crate::snake::Snake>,
            Added<crate::wildlife::Beast>,
        )>,
    >,
    names: Query<&Name>,
    cells: Query<&crate::moon::PatchCell>,
) {
    if net.role == Role::Single {
        return;
    }
    movers.0.retain(|_, e| commands.get_entity(*e).is_ok());
    for (e, tf, parent, walker, traffic) in &new {
        let kind: u8 = if traffic { 2 } else if walker { 1 } else { 3 };
        let mut h = fnv(2166136261, &[kind]);
        if let Some(n) = parent.and_then(|p| names.get(p.parent()).ok()) {
            h = fnv(h, n.as_str().as_bytes());
        }
        // (On a world's ground: which stretch of it.)
        if let Some(c) = parent.and_then(|p| cells.get(p.parent()).ok()) {
            h = fnv(h, &c.key.to_le_bytes());
        }
        if let Ok(n) = names.get(e) {
            h = fnv(h, n.as_str().as_bytes());
        }
        let q = (tf.translation * 100.0).round().as_ivec3();
        for v in [q.x, q.y, q.z] {
            h = fnv(h, &v.to_le_bytes());
        }
        // (Two alike: the next number.)
        while movers.0.get(&h).is_some_and(|o| *o != e) {
            h = h.wrapping_add(1);
        }
        movers.0.insert(h, e);
        commands.entity(e).insert(NetKey(h));
        if net.role == Role::Client {
            commands.entity(e).insert(Puppet { at: tf.translation, rot: tf.rotation, world: traffic, heard: false, shown: None });
        }
    }
}

/// (Host) movers that moved go out, and every one now and then.
#[allow(clippy::type_complexity)]
fn tell_movers(
    time: Res<Time>,
    net: Res<Net>,
    origin: Res<crate::origin::Origin>,
    moved: Query<&NetKey, Changed<Transform>>,
    all: Query<(&NetKey, &Transform, Option<&Health>, Option<&Visibility>, Has<crate::universe::Traffic>, Option<&crate::law::Guard>)>,
    movers: Res<Movers>,
    (mut dirty, mut next, mut refresh): (Local<HashSet<u32>>, Local<f32>, Local<f32>),
) {
    if net.role != Role::Host || !net.live() {
        return;
    }
    dirty.extend(moved.iter().map(|k| k.0));
    let t = now(&time);
    if t < *next {
        return;
    }
    *next = t + 1.0 / MOVER_RATE;
    if t > *refresh {
        *refresh = t + MOVER_REFRESH;
        dirty.extend(movers.0.keys().copied());
    }
    let mut batch: Vec<u8> = Vec::new();
    let mut n = 0u16;
    let flush = |batch: &mut Vec<u8>, n: &mut u16| {
        if *n > 0 {
            let mut w = W::new(K_MOVERS).u16(*n);
            w.0.extend_from_slice(batch);
            net.send_all(&w.0, None);
        }
        batch.clear();
        *n = 0;
    };
    for k in dirty.drain() {
        let Some(&e) = movers.0.get(&k) else { continue };
        let Ok((_, tf, hp, vis, traffic, guard)) = all.get(e) else { continue };
        let dead = hp.is_some_and(|h| !h.alive());
        let hidden = vis.is_some_and(|v| *v == Visibility::Hidden);
        let aiming = guard.is_some_and(|g| g.aiming);
        let pos = if traffic { tf.translation + origin.0 } else { tf.translation };
        let w = W(Vec::new()).u32(k).u8(dead as u8 | (hidden as u8) << 1 | (aiming as u8) << 2).v3(pos).q(tf.rotation);
        batch.extend_from_slice(&w.0);
        n += 1;
        if n >= 34 {
            flush(&mut batch, &mut n);
        }
    }
    flush(&mut batch, &mut n);
}

/// (Client) where the host says its movers are.
#[allow(clippy::type_complexity)]
fn hear_movers(
    inbox: Res<Inbox>,
    net: Res<Net>,
    movers: Res<Movers>,
    mut q: Query<(&mut Puppet, Option<&Health>, &mut Visibility, Option<&mut crate::law::Guard>)>,
    mut incoming: ResMut<Incoming>,
    (time, mut tally): (Res<Time>, Local<(u32, u32, f32)>),
) {
    if net.role != Role::Client {
        return;
    }
    // (Debug: BTF_NETLOG counts the host's movers known and unknown here.)
    if std::env::var_os("BTF_NETLOG").is_some() && time.elapsed_secs() > tally.2 {
        tally.2 = time.elapsed_secs() + 5.0;
        info!("net: movers heard {} known, {} unknown; {} here", tally.0, tally.1, movers.0.len());
        *tally = (0, 0, tally.2);
    }
    for (kind, bytes) in &inbox.0 {
        if *kind != K_MOVERS {
            continue;
        }
        let Some((_, mut r)) = R::open(bytes) else { continue };
        let Some(n) = r.u16() else { continue };
        for _ in 0..n {
            let (Some(k), Some(flags), Some(pos), Some(rot)) = (r.u32(), r.u8(), r.v3(), r.q()) else { break };
            let Some(&e) = movers.0.get(&k) else {
                tally.1 += 1;
                continue;
            };
            tally.0 += 1;
            let Ok((mut p, hp, mut vis, guard)) = q.get_mut(e) else { continue };
            if let Some(mut g) = guard {
                g.aiming = flags & 4 != 0;
            }
            p.at = pos;
            p.rot = rot;
            p.heard = true;
            // (Dead in the host's game: dead here. Dealt straight here; a
            // puppet's own hurts go to the host, this mustn't.)
            if flags & 1 != 0 && hp.is_some_and(|h| h.alive()) {
                if std::env::var_os("BTF_GHOSTLOG").is_some() {
                    eprintln!("MOVER {k} died in the host's game: dies here");
                }
                incoming.0.push((e, 1.0e6));
            }
            if p.world {
                vis.set_if_neq(if flags & 2 != 0 { Visibility::Hidden } else { Visibility::Inherited });
            }
        }
    }
}

/// (Client) movers glide to where the host has them.
fn place_puppets(time: Res<Time>, origin: Res<crate::origin::Origin>, mut q: Query<(&mut Puppet, &mut Transform)>) {
    let k = (time.delta_secs() * 10.0).min(1.0);
    for (mut p, mut tf) in &mut q {
        if !p.heard {
            continue;
        }
        // (Out in the open it's kept in the universe's frame: the world
        // is re-centred now and then.)
        let at = p.at;
        let (pos, rot) = match p.shown {
            Some((s, r)) if s.distance(at) <= 20.0 => (s.lerp(at, k), r.slerp(p.rot, k)),
            _ => (at, p.rot),
        };
        p.shown = Some((pos, rot));
        tf.translation = if p.world { pos - origin.0 } else { pos };
        tf.rotation = rot;
    }
}

// ---------------------------------------------------------------------------
// Damage.

/// Damage heard from the others, to be dealt here this frame.
#[derive(Resource, Default)]
struct Incoming(Vec<(Entity, f32)>);

/// Who something hit is, to the others.
enum Victim {
    /// A mover the host runs.
    Mover(u32),
    /// Another player's drone: (whose, ship, number).
    Drone(u8, u32, u16),
    /// A ship (every game deals it).
    Ship(u32),
}

fn write_victim(w: W, v: &Victim) -> W {
    match v {
        Victim::Mover(k) => w.u8(0).u32(*k),
        Victim::Drone(p, h, id) => w.u8(1).u8(*p).u32(*h).u16(*id),
        Victim::Ship(h) => w.u8(2).u32(*h),
    }
}

/// Damage for things this game doesn't decide for goes to the game that
/// does (and isn't dealt here: it'll hear how it went); hits on ships go to
/// every game; and what the others dealt here is dealt.
#[allow(clippy::type_complexity)]
fn pass_damage(
    net: Res<Net>,
    mut queue: ResMut<DamageQueue>,
    mut incoming: ResMut<Incoming>,
    keys: Query<&NetKey>,
    puppets: Query<&Puppet>,
    drones: Query<&PuppetDrone>,
    vessels: Query<&Vessel, With<Ship>>,
) {
    if !net.live() {
        incoming.0.clear();
        return;
    }
    let mut keep = Vec::new();
    // (One message a frame for each thing hit, however many hits.)
    let mut sums: Vec<(Entity, f32)> = Vec::new();
    for (e, amount) in queue.0.drain(..) {
        match sums.iter_mut().find(|(x, _)| *x == e) {
            Some(s) => s.1 += amount,
            None => sums.push((e, amount)),
        }
    }
    for (e, amount) in sums {
        let victim = if let Ok(d) = drones.get(e) {
            Some((Victim::Drone(d.pid, d.ship, d.id), false))
        } else if puppets.get(e).is_ok_and(|p| p.heard) {
            keys.get(e).ok().map(|k| (Victim::Mover(k.0), false))
        } else if let Ok(v) = vessels.get(e) {
            Some((Victim::Ship(name_hash(v.name)), true))
        } else {
            None
        };
        match victim {
            Some((v, deal_here)) => {
                net.send_all(&write_victim(W::new(K_DMG).u8(net.me), &v).f32(amount).0, None);
                if deal_here {
                    keep.push((e, amount));
                }
            }
            None => keep.push((e, amount)),
        }
    }
    keep.append(&mut incoming.0);
    queue.0 = keep;
}

/// Damage the others dealt to things here.
#[allow(clippy::type_complexity)]
fn hear_damage(
    inbox: Res<Inbox>,
    net: Res<Net>,
    movers: Res<Movers>,
    mut incoming: ResMut<Incoming>,
    vessels: Query<(Entity, &Vessel), With<Ship>>,
    drones: Query<(Entity, &NetDrone, &arms::Drone)>,
    mut sfx: ResMut<crate::audio::SfxQueue>,
    gts: Query<&GlobalTransform>,
) {
    for (kind, bytes) in &inbox.0 {
        if *kind != K_DMG {
            continue;
        }
        let Some((_, mut r)) = R::open(bytes) else { continue };
        let (Some(pid), Some(v)) = (r.u8(), r.u8()) else { continue };
        if pid == net.me {
            continue;
        }
        let target = match v {
            0 => {
                let Some(k) = r.u32() else { continue };
                if net.role != Role::Host {
                    continue;
                }
                movers.0.get(&k).copied()
            }
            1 => {
                let (Some(owner), Some(h), Some(id)) = (r.u8(), r.u32(), r.u16()) else { continue };
                if owner != net.me {
                    continue;
                }
                let home = vessels.iter().find(|(_, v)| name_hash(v.name) == h).map(|(e, _)| e);
                drones.iter().find(|(_, nd, d)| nd.0 == id && Some(arms::drone_orbit(d).0) == home).map(|(e, ..)| e)
            }
            _ => {
                let Some(h) = r.u32() else { continue };
                let ship = vessels.iter().find(|(_, v)| name_hash(v.name) == h).map(|(e, _)| e);
                // (Heard on the hull: theirs hit it in their game.)
                if let Some(s) = ship {
                    if let Ok(g) = gts.get(s) {
                        sfx.play_on(crate::audio::Sfx::Hull, g.translation(), 0.5, s);
                    }
                }
                ship
            }
        };
        let Some(amount) = r.f32() else { continue };
        if let Some(e) = target {
            incoming.0.push((e, amount));
        }
    }
}

// ---------------------------------------------------------------------------
// Where their shots ended, their bombs, and the sounds of their ships.

/// Their shot hit something in their game: our copy, if it's still flying
/// (it hasn't struck anything here), stops there with the flash it made.
/// Their bombs fall here too, and what their ships sound like aboard.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn hear_hits(
    mut commands: Commands,
    inbox: Res<Inbox>,
    net: Res<Net>,
    origin: Res<crate::origin::Origin>,
    oa: Option<Res<crate::ordnance::OrdnanceAssets>>,
    mut sfx: ResMut<crate::audio::SfxQueue>,
    (mut booms, mut impacts): (ResMut<crate::ordnance::Explosions>, ResMut<crate::projectile::Impacts>),
    shots: Query<(Entity, &RemoteShot, &crate::projectile::Bullet, &MeshMaterial3d<StandardMaterial>, Option<&ChildOf>, Option<&crate::projectile::Blast>)>,
    vessels: Query<(Entity, &Vessel, &GlobalTransform)>,
    vessels_gt: Query<&GlobalTransform>,
    (time, mut pending, mut shots_taken): (Res<Time>, Local<Vec<(f32, u8, u16, Vec3, Vec3, bool)>>, Local<HashMap<String, (u32, f32)>>),
) {
    let ship = |h: u32| vessels.iter().find(|(_, v, _)| name_hash(v.name) == h).map(|(e, _, g)| (e, *g));
    let t = time.elapsed_secs();
    // Where their shots hit: shown here just as their game shows it. (A
    // hit can come in the same moment as the shot itself, before its copy
    // here is out: it waits a moment for it.)
    let mut hits = std::mem::take(&mut *pending);
    for (kind, bytes) in &inbox.0 {
        if *kind != K_HIT {
            continue;
        }
        let Some((_, mut r)) = R::open(bytes) else { continue };
        let (Some(pid), Some(sid), Some(at), Some(n)) = (r.u8(), r.u16(), r.v3(), r.v3()) else { continue };
        if pid == net.me {
            continue;
        }
        // (Whether it struck flesh: the blood is shown here too.)
        let flesh = r.u8() == Some(1);
        hits.push((t, pid, sid, at, n, flesh));
    }
    for (heard, pid, sid, at_u, n, flesh) in hits {
        let at = at_u - origin.0;
        let Some((e, _, b, m, deck, blast)) = shots.iter().find(|(_, rs, ..)| rs.0 == pid && rs.1 == sid) else {
            if t - heard < 0.5 {
                pending.push((heard, pid, sid, at_u, n, flesh));
            }
            continue;
        };
        commands.entity(e).try_despawn();
        if std::env::var_os("BTF_GHOSTLOG").is_some() {
            eprintln!("GHOST hit shown at {at:.1?} flesh {flesh} waited {:.2}s", t - heard);
        }
        if let Some(blast) = blast {
            booms.0.push((at, blast.0, 0.0, b.shooter));
        }
        let deck = deck.map(|d| d.parent());
        let dir = b.vel.normalize_or(Vec3::Z);
        let dir = deck.and_then(|d| vessels_gt.get(d).ok()).map_or(dir, |g| g.affine().transform_vector3(dir).normalize_or(dir));
        impacts.0.push(crate::projectile::Impact {
            at,
            n,
            dir,
            heavy: b.heavy,
            damage: b.damage,
            mat: Some(m.0.clone()),
            deck,
            blast: blast.is_some(),
            flesh: flesh.then_some(deck),
            hull: None,
        });
        fireshot(&mut commands, if flesh { "their_hit_flesh" } else { "their_hit" }, t, &mut shots_taken);
    }
    for (kind, bytes) in &inbox.0 {
        let Some((_, mut r)) = R::open(bytes) else { continue };
        match *kind {
            K_BOMB => {
                let (Some(pid), Some(h), Some(at), Some(vel), Some(rot)) = (r.u8(), r.u32(), r.v3(), r.v3(), r.q()) else { continue };
                if pid == net.me {
                    continue;
                }
                let (Some(oa), Some((owner, _))) = (&oa, ship(h)) else { continue };
                crate::ordnance::ghost_bomb(&mut commands, oa, at - origin.0, vel, rot, owner);
            }
            K_SFX => {
                let (Some(pid), Some(h), Some(code), Some(at), Some(vol)) = (r.u8(), r.u32(), r.u8(), r.v3(), r.f32()) else { continue };
                if pid == net.me {
                    continue;
                }
                let (Some(s), Some((e, g))) = (crate::audio::Sfx::ALL.get(code as usize), ship(h)) else { continue };
                sfx.play_on(*s, g.transform_point(at), vol, e);
            }
            _ => {}
        }
    }
}

/// Bombs dropped from the ship we fly.
#[allow(clippy::type_complexity)]
fn tell_bombs(
    net: Res<Net>,
    origin: Res<crate::origin::Origin>,
    bombs: Query<(&crate::ordnance::Bomb, &Transform), (Added<crate::ordnance::Bomb>, Without<crate::ordnance::GhostBomb>)>,
    vessels: Query<&Vessel>,
) {
    if !net.live() {
        return;
    }
    for (b, tf) in &bombs {
        let Ok(v) = vessels.get(b.owner) else { continue };
        net.send_all(&W::new(K_BOMB).u8(net.me).u32(name_hash(v.name)).v3(tf.translation + origin.0).v3(b.vel).q(tf.rotation).0, None);
    }
}

/// What our ships sound like aboard (guns, launchers, bays), for anyone
/// riding along in theirs. (Hits aren't sent: each game rings its own hull.)
#[allow(clippy::type_complexity)]
fn tell_sounds(
    net: Res<Net>,
    sfx: Res<crate::audio::SfxQueue>,
    (player, is_ship, parents): (Query<(Entity, &Player, &ChildOf)>, Query<(), With<Ship>>, Query<&ChildOf>),
    ships: Query<(Entity, &Vessel, &GlobalTransform, Option<&Arms>), With<Ship>>,
) {
    use crate::audio::Sfx;
    if !net.live() || sfx.1.is_empty() {
        return;
    }
    let mine = ours(flown(&player, &is_ship, &parents), ships.iter().filter_map(|(e, _, _, a)| a.map(|a| (e, a))));
    for (s, at, vol, on) in &sfx.1 {
        if matches!(s, Sfx::Hull | Sfx::Crash) {
            continue;
        }
        let Some(ship) = crate::player::vessel_of(*on, &is_ship, &parents).filter(|v| mine.contains(v)) else { continue };
        let Ok((_, v, g, _)) = ships.get(ship) else { continue };
        let local = g.affine().inverse().transform_point3(*at);
        net.send_all(&W::new(K_SFX).u8(net.me).u32(name_hash(v.name)).u8(s.code()).v3(local).f32(*vol).0, None);
    }
}
