//! Generic docking. Anything can carry a [`DockingPort`] (station hangar,
//! the freighter's dorsal cradle, the derelict's breach) and any ship with a
//! [`HullClass`] the port accepts can dock there while flown.
//!
//! Ports either hold a ship at a fixed pose, or line the ship's own
//! [`Airlock`] up with an entry point so you can walk straight through.
//! Airlocks open only when another deck's floor is waiting on the far side.

use bevy::prelude::*;

use crate::{
    player::{vessel_of, Mode, Player, PlayerSet},
    ship::{Airlock, Deck, HullClass, Ship, ShipSim},
};

pub struct DockingPlugin;

impl Plugin for DockingPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<DockInfo>().add_systems(
            Update,
            (fit_collars, dock_control.after(PlayerSet), launch_run, dock_motion, telescopes, airlock_links, lock_report)
                .chain()
                .before(ShipSim),
        );
    }
}

#[derive(Component, Clone)]
pub struct DockingPort {
    /// Hold the ship at this pose (owner-local)...
    pub fixed: Option<Transform>,
    /// ...or line its airlock up with this threshold point and the direction
    /// pointing from the port out toward the ship (owner-local).
    pub entry: Option<(Vec3, Vec3)>,
    /// Set the ship down upright wherever it is over this deck (planet
    /// surfaces); any number can land.
    pub landing: bool,
    /// Owner-local box the ship must be inside to request docking.
    pub zone: (Vec3, Vec3),
    pub max_speed: f32,
    pub accepts: Vec<HullClass>,
    pub occupant: Option<Entity>,
    /// How much further than `entry` its collar runs out, to clear the
    /// ship it takes (see [`CollarReach`]): its share of the gap...
    pub extra: f32,
    /// ...and the docked craft's collar's share: the two sleeves meet
    /// between them, the bigger ship's running out the further.
    pub theirs: f32,
}

/// Splits the run-out a docking needs between the two collars by the
/// ships' sizes (their lengths): the bigger runs out the more, by far.
pub fn split_reach(total: f32, host: f32, craft: f32) -> (f32, f32) {
    let (h, c) = (host.max(1.0).powf(1.5), craft.max(1.0).powf(1.5));
    let mine = total * h / (h + c);
    (mine, total - mine)
}

/// A craft's length, for `split_reach`.
pub fn span_len(span: (Vec3, Vec3)) -> f32 {
    let d = span.1 - span.0;
    d.x.max(d.z)
}

/// How far a ship reaches out sideways round one of its collars, hull and
/// everything on it: so the collar can run out far enough that whatever
/// docks there clears it, however big that is. A grid over z and y (ship
/// space, a metre a cell) of the furthest anything reaches on that side.
#[derive(Component, Clone)]
pub struct CollarReach {
    /// The collar's face (ship space) and how far out it is.
    pub face: Vec3,
    pub at: f32,
    pub z0: f32,
    pub y0: f32,
    pub nz: usize,
    pub ny: usize,
    pub reach: Vec<f32>,
}

impl CollarReach {
    /// Furthest out anything reaches over z0..z1, y0..y1.
    pub fn over(&self, z0: f32, z1: f32, y0: f32, y1: f32) -> f32 {
        let iz = |z: f32| ((z - self.z0).floor().max(0.0) as usize).min(self.nz - 1);
        let iy = |y: f32| ((y - self.y0).floor().max(0.0) as usize).min(self.ny - 1);
        let mut m = 0.0f32;
        for z in iz(z0)..=iz(z1) {
            for y in iy(y0)..=iy(y1) {
                m = m.max(self.reach[z * self.ny + y]);
            }
        }
        m
    }

    /// How much further the collar must run out for a craft with this
    /// airlock and this size (its own space) to clear everything here.
    pub fn fit(&self, airlock: &Airlock, span: (Vec3, Vec3)) -> f32 {
        let o = Vec3::new(airlock.outward.x, 0.0, airlock.outward.z).normalize_or(Vec3::X);
        let side = Vec3::Y.cross(o);
        let (mut e, mut lat, mut ylo, mut yhi) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
        for i in 0..8 {
            let c = Vec3::new(if i & 1 == 0 { span.0.x } else { span.1.x }, if i & 2 == 0 { span.0.y } else { span.1.y }, if i & 4 == 0 { span.0.z } else { span.1.z });
            let d = c - airlock.center;
            e = e.max(d.dot(o));
            lat = lat.max(d.dot(side).abs());
            ylo = ylo.min(d.y);
            yhi = yhi.max(d.y);
        }
        let f = self.face;
        let need = self.over(f.z - lat - 0.5, f.z + lat + 0.5, f.y + ylo - 0.5, f.y + yhi + 0.5) + e + 1.0;
        (need - self.at).clamp(0.0, 80.0)
    }
}

/// Collars that reach out to fit what's coming in: each works out how far,
/// for the craft docked at it or the nearest one in its approach zone.
#[allow(clippy::type_complexity)]
fn fit_collars(
    mut ports: Query<(&mut DockingPort, &CollarReach, &GlobalTransform)>,
    craft: Query<(Entity, &GlobalTransform, &Airlock, Option<&crate::ship::Span>, Option<&crate::ship::Vessel>), With<Ship>>,
    moving: Query<(), With<DockingMotion>>,
) {
    for (mut port, reach, gt) in &mut ports {
        let inv = gt.affine().inverse();
        let size = |e: Entity| craft.get(e).ok().map(|(_, _, a, span, v)| (*a, span.map(|s| (s.0, s.1)).or(v.map(|v| v.bounds)).unwrap_or((Vec3::splat(-5.0), Vec3::splat(5.0)))));
        let who = match port.occupant {
            Some(o) => Some(o),
            None => craft
                .iter()
                .filter(|(e, ..)| !moving.contains(*e))
                .map(|(e, g, ..)| (e, inv.transform_point3(g.translation())))
                .filter(|(_, l)| l.cmpge(port.zone.0).all() && l.cmple(port.zone.1).all())
                .min_by(|a, b| a.1.length_squared().total_cmp(&b.1.length_squared()))
                .map(|(e, _)| e),
        };
        // (Settling in, it keeps the fit it was clamped with.)
        if port.occupant.is_some_and(|o| moving.contains(o)) {
            continue;
        }
        if let Some((a, span)) = who.and_then(size) {
            let (x, y) = split_reach(reach.fit(&a, span), reach.nz as f32, span_len(span));
            if (x - port.extra).abs() > 0.05 || (y - port.theirs).abs() > 0.05 {
                port.extra = x;
                port.theirs = y;
            }
        }
    }
}

impl DockingPort {
    /// Where a ship with this airlock sits when docked here.
    pub fn clamp_for(&self, airlock: &Airlock) -> Transform {
        if let Some(t) = self.fixed {
            return t;
        }
        let (point, out) = self.entry.unwrap_or((Vec3::ZERO, Vec3::X));
        // (Its airlock's face where its own sleeve, run out, meets ours.)
        let point = point + out * (self.extra + self.theirs);
        // Yaw the ship so its airlock faces back into the port.
        let want = -out;
        let have = airlock.outward;
        let yaw = (-want.x).atan2(-want.z) - (-have.x).atan2(-have.z);
        let rot = Quat::from_rotation_y(yaw);
        Transform::from_translation(point - rot * airlock.center).with_rotation(rot)
    }
}

/// A pad in a hangar (on its docking port): where it is and where you
/// step off beside it (owner level space), how close you must be to climb
/// in, and how far a launch runs before you have the stick.
#[derive(Component, Clone, Copy)]
pub struct LaunchLane {
    pub pad: Vec3,
    pub exit: Vec3,
    pub reach: f32,
    pub run: f32,
}

/// A craft being launched off its pad: it lifts off the deck, then runs
/// out down its lane and through the mouth, and is yours once clear.
#[derive(Component)]
pub struct Launching {
    pub dir: Vec3,
    pub base: Vec3,
    pub t: f32,
    pub gone: f32,
    pub run: f32,
}

fn launch_run(mut commands: Commands, time: Res<Time>, mut ships: Query<(Entity, &mut Ship, &mut Launching)>) {
    let dt = time.delta_secs();
    for (e, mut ship, mut l) in &mut ships {
        l.t += dt;
        // Up off the skids, then down the lane: hard.
        let (lift, speed) = if l.t < 0.7 { (1.2 * (1.0 - l.t / 0.7), 0.0) } else { (0.0, (40.0 * (l.t - 0.7)).min(70.0)) };
        l.gone += speed * dt;
        ship.vel = l.base + l.dir * speed + Vec3::Y * lift;
        ship.ang_vel = Vec3::ZERO;
        ship.rot_cmd = Vec3::ZERO;
        ship.thrust = if speed > 0.0 { Vec3::NEG_Z } else { Vec3::ZERO };
        ship.braking = false;
        if l.gone > l.run || l.t > 6.0 {
            ship.thrust = Vec3::ZERO;
            commands.entity(e).remove::<Launching>();
        }
    }
}

/// Smoothly carries a ship from where it was caught into the cradle.
#[derive(Component)]
pub struct DockingMotion {
    pub from: Transform,
    pub to: Transform,
    pub t: f32,
}

/// Docking status for the HUD.
#[derive(Resource, Default)]
pub struct DockInfo {
    pub port_name: Option<String>,
    pub in_zone: bool,
    pub rel_speed: f32,
    pub max_speed: f32,
    pub docked: bool,
    pub cycling: bool,
    /// Why docking here is refused (a collar already in use).
    pub busy: Option<&'static str>,
    /// A ship docked at one of yours (G lets it go).
    pub guest: Option<String>,
}

/// World-space velocity of an entity, following docking chains upward.
pub fn world_velocity(mut e: Entity, ships: &Query<(&mut Ship, Option<&ChildOf>)>) -> Vec3 {
    for _ in 0..4 {
        match ships.get(e) {
            Ok((s, parent)) if s.docked => match parent {
                Some(p) => e = p.parent(),
                None => return Vec3::ZERO,
            },
            Ok((s, _)) => return s.vel,
            Err(_) => return Vec3::ZERO,
        }
    }
    Vec3::ZERO
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn dock_control(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    mut info: ResMut<DockInfo>,
    player: Single<(&Player, &ChildOf)>,
    is_ship: Query<(), With<Ship>>,
    parents: Query<&ChildOf>,
    mut ships: Query<(&mut Ship, Option<&ChildOf>)>,
    flown: Query<(&HullClass, &Airlock, &GlobalTransform, Has<DockingMotion>)>,
    mut ports: Query<(Entity, &mut DockingPort, &GlobalTransform, Option<&Name>, Option<&crate::ship::Deck>)>,
    surfaces: Query<(Entity, &crate::moon::Surface, &GlobalTransform)>,
    mut sfx: ResMut<crate::audio::SfxQueue>,
    traffic: Query<&crate::universe::Traffic>,
    mut index: ResMut<crate::moon::PatchIndex>,
    (lanes, names, decks, kids): (Query<&LaunchLane>, Query<&Name>, Query<(&crate::ship::Deck, &GlobalTransform)>, Query<&Children>),
) {
    *info = DockInfo::default();
    let (player, pparent) = *player;
    if player.mode != Mode::Piloting {
        return;
    }
    let Some(vessel) = vessel_of(pparent.parent(), &is_ship, &parents) else { return };
    let Ok((class, airlock, gt, cycling)) = flown.get(vessel) else { return };
    let (class, airlock, gt) = (*class, *airlock, *gt);
    let Ok((ship, parent)) = ships.get(vessel) else { return };
    let (docked, my_vel) = (ship.docked, ship.vel);
    let owner = parent.map(|p| p.parent());
    let pressed = keys.just_pressed(KeyCode::KeyG);
    info.docked = docked;
    info.cycling = cycling;

    if docked {
        let Some(owner) = owner else { return };
        if !pressed || cycling {
            return;
        }
        // Release: back into the world frame, pushed gently clear.
        let owner_vel = world_velocity(owner, &ships) + traffic.get(owner).map(|t| t.vel).unwrap_or_default();
        let world = gt.compute_transform();
        let Ok((_, mut port, owner_gt, _, _)) = ports.get_mut(owner) else { return };
        let push = match port.entry {
            Some((_, out)) => owner_gt.rotation() * out * 3.0,
            None => owner_gt.rotation() * Vec3::Y * 2.5,
        };
        if port.occupant == Some(vessel) {
            port.occupant = None;
        }
        sfx.play(crate::audio::Sfx::Clamp, gt.translation(), 1.0);
        commands.entity(vessel).remove::<ChildOf>().insert(world);
        if let Ok(lane) = lanes.get(owner) {
            commands.entity(vessel).insert(Launching { dir: owner_gt.rotation() * Vec3::Y, base: owner_vel, t: 0.0, gone: 0.0, run: lane.run });
        }
        let Ok((mut ship, _)) = ships.get_mut(vessel) else { return };
        ship.docked = false;
        ship.vel = owner_vel + push;
        ship.ang_vel = Vec3::ZERO;
        return;
    }

    // One airlock makes one connection. A collar is in use when something
    // is docked at it, or when its own ship is docked elsewhere through the
    // airlock behind it; a ship with several collars can still use the rest.
    let my_lock = gt.transform_point(airlock.center);
    let occupants: Vec<Entity> = ports.iter().filter(|(_, p, ..)| !p.landing && p.entry.is_some()).filter_map(|(_, p, ..)| p.occupant).collect();
    let mut held: Vec<Entity> = Vec::new();
    let mut mine_busy = false;
    for (pe, port, pgt, _, _) in &ports {
        let Some((f, _)) = port.entry else { continue };
        let face = pgt.transform_point(f);
        let Some(v) = parents.get(pe).ok().and_then(|c| vessel_of(c.parent(), &is_ship, &parents)) else { continue };
        let lock_here = |v: Entity| flown.get(v).is_ok_and(|(_, a, g, _)| g.transform_point(a.center).distance(face) < 2.0);
        if occupants.contains(&v) && lock_here(v) {
            held.push(pe);
        }
        if v == vessel && port.occupant.is_some() && face.distance(my_lock) < 2.0 {
            mine_busy = true;
        }
    }

    // Whose is a port: the ship it's built into (on the hull itself, or on
    // one of its decks).
    let vessel_at = |pe: Entity| vessel_of(pe, &is_ship, &parents).or_else(|| parents.get(pe).ok().and_then(|c| vessel_of(c.parent(), &is_ship, &parents)));
    // Is this ship hanging off mine (docked at me, or at something that is)?
    let on_me = |mut e: Entity| {
        for _ in 0..8 {
            if e == vessel {
                return true;
            }
            match parents.get(e) {
                Ok(c) => e = c.parent(),
                Err(_) => return false,
            }
        }
        false
    };

    // Something docked at one of my collars: G lets it go.
    let visitor = ports
        .iter()
        .filter(|(pe, p, ..)| p.entry.is_some() && !lanes.contains(*pe) && vessel_at(*pe) == Some(vessel))
        .find_map(|(pe, p, ..)| p.occupant.filter(|o| ships.get(*o).is_ok_and(|(s, _)| s.docked)).map(|o| (pe, o)));
    if let Some((pe, guest)) = visitor {
        info.in_zone = true;
        info.guest = Some(names.get(guest).map(|n| n.as_str().to_uppercase()).unwrap_or_else(|_| "VISITOR".into()));
        if !pressed || flown.get(guest).is_ok_and(|f| f.3) {
            return;
        }
        let Ok((_, mut port, pgt, _, _)) = ports.get_mut(pe) else { return };
        port.occupant = None;
        let push = pgt.rotation() * port.entry.map_or(Vec3::Y, |(_, o)| o) * 3.0;
        let world = flown.get(guest).map(|f| f.2.compute_transform());
        if let Ok(world) = world {
            sfx.play(crate::audio::Sfx::Clamp, world.translation, 1.0);
            commands.entity(guest).remove::<ChildOf>().insert(world);
        }
        if std::env::var_os("BTF_FLEETDOCK").is_some() {
            println!("DOCK released guest {guest:?} from {vessel:?}");
        }
        if let Ok((mut g, _)) = ships.get_mut(guest) {
            g.docked = false;
            g.vel = my_vel + push;
            g.ang_vel = Vec3::ZERO;
        }
        return;
    }

    // Every port whose approach you're in, nearest first: you dock at the
    // one you're beside, not one off across the way.
    let pos = gt.translation();
    let mut near: Vec<(Entity, f32, Option<&'static str>, Option<Entity>)> = Vec::new();
    for (owner, port, owner_gt, _, _) in &ports {
        if owner == vessel || !port.accepts.contains(&class) {
            continue;
        }
        let host = vessel_at(owner);
        if host.is_some_and(|h| h == vessel || on_me(h)) {
            continue;
        }
        let local = owner_gt.affine().inverse().transform_point3(pos);
        if !(local.cmpge(port.zone.0).all() && local.cmple(port.zone.1).all()) {
            continue;
        }
        let d = if let Some((f, _)) = port.entry {
            owner_gt.transform_point(f).distance(my_lock)
        } else if let Some(t) = port.fixed {
            owner_gt.transform_point(t.translation).distance(pos)
        } else {
            1.0e5
        };
        let why = if mine_busy {
            Some("YOUR AIRLOCK IS IN USE")
        } else if !port.landing && (port.occupant.is_some_and(|o| o != vessel) || held.contains(&owner)) {
            Some("COLLAR IN USE")
        } else {
            None
        };
        near.push((owner, d, why, host));
    }
    near.sort_by(|a, b| a.1.total_cmp(&b.1));
    let mut refused: Option<(Option<String>, &'static str)> = None;
    let pick = match near.first() {
        None => None,
        Some(&(e, _, None, _)) => Some(e),
        // (The nearest is taken: another free collar on the same ship will do.)
        Some(&(e, _, Some(why), host)) => match near.iter().find(|n| n.2.is_none() && n.3 == host && host.is_some()) {
            Some(n) => Some(n.0),
            None => {
                refused = Some((ports.get(e).ok().and_then(|p| p.3).map(|n| n.as_str().to_uppercase()), why));
                None
            }
        },
    };
    if let Some(owner) = pick {
        let Ok((owner, mut port, owner_gt, name, owner_deck)) = ports.get_mut(owner) else { return };
        info.in_zone = true;
        info.port_name = name.map(|n| n.as_str().to_uppercase());
        info.rel_speed = (my_vel - world_velocity(owner, &ships) - traffic.get(owner).map(|t| t.vel).unwrap_or_default()).length();
        info.max_speed = port.max_speed;
        if pressed && info.rel_speed <= port.max_speed {
            let from = gt.reparented_to(owner_gt);
            let to = if port.landing {
                // Settle onto the ground right below, keeping heading: on
                // open ground, on the landing gear (the freighter's legs
                // reach 2.4 m below its deck), over all of the hull, leaning
                // with the slope.
                let f = from.rotation * Vec3::NEG_Z;
                let yaw = (-f.x).atan2(-f.z);
                let legs = if class == HullClass::Freighter { 2.4 } else { 0.6 };
                match owner_deck.and_then(|d| d.ground.as_ref()) {
                    Some(g) => match settle(&from, footprint(vessel, gt, &decks, &kids), legs, &|p| g.height(p), &|p| g.water_depth(p)) {
                        Ok(t) => t,
                        Err(why) => {
                            info.busy = Some(why);
                            return;
                        }
                    },
                    None => {
                        let ground = owner_deck.map(|d| d.ground_y(from.translation.xz())).unwrap_or(0.0);
                        Transform::from_xyz(from.translation.x, ground, from.translation.z).with_rotation(Quat::from_rotation_y(yaw))
                    }
                }
            } else {
                port.occupant = Some(vessel);
                port.clamp_for(&airlock)
            };
            sfx.play(crate::audio::Sfx::Clamp, pos, 1.0);
            commands
                .entity(vessel)
                .insert((ChildOf(owner), from, DockingMotion { from, to, t: 0.0 }));
            if let Ok((mut ship, _)) = ships.get_mut(vessel) {
                ship.docked = true;
                ship.vel = Vec3::ZERO;
                ship.ang_vel = Vec3::ZERO;
            }
        }
        return;
    }
    if let Some((name, why)) = refused {
        info.in_zone = true;
        info.port_name = name;
        info.busy = Some(why);
        return;
    }

    // Not over any port: anywhere on a landable world will do.
    for (moon, surface, mgt) in &surfaces {
        let local = mgt.affine().inverse().transform_point3(pos);
        let altitude = local.length() - crate::planet::surface_radius_on(surface.world, local).max(surface.radius);
        if altitude > 120.0 {
            continue;
        }
        info.in_zone = true;
        info.port_name = Some("SURFACE".into());
        info.rel_speed = my_vel.length();
        info.max_speed = 15.0;
        if pressed && info.rel_speed <= 15.0 {
            // Onto the ground of the cell below, right where you are,
            // keeping your heading, over all of the hull, leaning with the
            // slope (not into water, or a hillside too steep).
            let (patch, ptf, _) = crate::moon::patch_at(&mut commands, &mut index, moon, surface.world, local);
            let patch_gt = GlobalTransform::from(mgt.affine() * ptf.compute_affine());
            let from = gt.reparented_to(&patch_gt);
            let ground = crate::ship::Ground::new(ptf, surface.world);
            let legs = if class == HullClass::Freighter { 2.4 } else { 0.6 };
            let to = match settle(&from, footprint(vessel, gt, &decks, &kids), legs, &|p| ground.height(p), &|p| ground.water_depth(p)) {
                Ok(t) => t,
                Err(why) => {
                    info.busy = Some(why);
                    return;
                }
            };
            commands.entity(vessel).insert((ChildOf(patch), from, DockingMotion { from, to, t: 0.0 }));
            if let Ok((mut ship, _)) = ships.get_mut(vessel) {
                ship.docked = true;
                ship.vel = Vec3::ZERO;
                ship.ang_vel = Vec3::ZERO;
            }
            sfx.play(crate::audio::Sfx::Clamp, pos, 1.0);
        }
        return;
    }
}

/// A ship's footprint (its own frame, x and z): round all its decks' floors.
fn footprint(vessel: Entity, gt: GlobalTransform, decks: &Query<(&crate::ship::Deck, &GlobalTransform)>, kids: &Query<&Children>) -> (Vec2, Vec2) {
    let to_ship = gt.affine().inverse();
    let (mut lo, mut hi) = (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN));
    for e in std::iter::once(vessel).chain(kids.iter_descendants(vessel)) {
        let Ok((deck, dgt)) = decks.get(e) else { continue };
        for r in &deck.floors {
            for c in [r.min, r.max, Vec2::new(r.min.x, r.max.y), Vec2::new(r.max.x, r.min.y)] {
                let p = to_ship.transform_point3(dgt.transform_point(Vec3::new(c.x, 0.0, c.y))).xz();
                lo = lo.min(p);
                hi = hi.max(p);
            }
        }
    }
    if lo.x > hi.x {
        return (Vec2::splat(-4.0), Vec2::splat(4.0));
    }
    (lo - 0.5, hi + 0.5)
}

/// Steepest ground a ship will set down on, and how far it leans to it.
const MAX_SLOPE: f32 = 0.35;
const MAX_LEAN: f32 = 0.17;

/// Where a ship coming in at `from` comes to rest on the ground under it
/// (`ground` and `water` give the height and the water's depth at a point
/// in the same frame): keeping its heading, leaning with the slope (up to
/// [`MAX_LEAN`]), on legs `legs` long, with no part of its footprint under
/// the ground. Refused over water, or ground steeper than [`MAX_SLOPE`].
fn settle(from: &Transform, (lo, hi): (Vec2, Vec2), legs: f32, ground: &dyn Fn(Vec2) -> f32, water: &dyn Fn(Vec2) -> f32) -> Result<Transform, &'static str> {
    let f = from.rotation * Vec3::NEG_Z;
    let yaw = Quat::from_rotation_y((-f.x).atan2(-f.z));
    let mid = (lo + hi) * 0.5;
    let half = (hi - lo) * 0.5;
    // The ground under the hull, on a grid in the ship's own axes.
    const N: i32 = 4;
    let mut samples = Vec::new();
    for j in -N..=N {
        for i in -N..=N {
            let s = mid + half * Vec2::new(i as f32, j as f32) / N as f32;
            let at = from.translation.xz() + (yaw * Vec3::new(s.x, 0.0, s.y)).xz();
            if water(at) > 0.4 {
                if std::env::var_os("BTF_LANDLOG").is_some() {
                    eprintln!("LAND refused: water {:.1} m deep under the hull", water(at));
                }
                return Err("WATER BELOW");
            }
            samples.push((s - mid, ground(at), s));
        }
    }
    // Its slope, fitted along and across the ship.
    let n = samples.len() as f32;
    let mean = samples.iter().map(|s| s.1).sum::<f32>() / n;
    let (sxx, szz) = samples.iter().fold((0.0, 0.0), |a, s| (a.0 + s.0.x * s.0.x, a.1 + s.0.y * s.0.y));
    let (sxh, szh) = samples.iter().fold((0.0, 0.0), |a, s| (a.0 + s.0.x * (s.1 - mean), a.1 + s.0.y * (s.1 - mean)));
    let slope = Vec2::new(sxh / sxx.max(1e-3), szh / szz.max(1e-3));
    let log = std::env::var_os("BTF_LANDLOG").is_some();
    if slope.x.abs().max(slope.y.abs()) > MAX_SLOPE {
        if log {
            eprintln!("LAND refused: slope {slope:?}");
        }
        return Err("TOO STEEP TO LAND");
    }
    let lean = slope.clamp(Vec2::splat(-MAX_LEAN), Vec2::splat(MAX_LEAN));
    let up = Vec3::new(-lean.x, 1.0, -lean.y).normalize();
    let rotation = yaw * Quat::from_rotation_arc(Vec3::Y, up);
    // High enough that the legs clear the ground everywhere under it.
    let mut y = f32::MIN;
    for (_, g, s) in &samples {
        let foot = rotation * Vec3::new(s.x, -legs, s.y);
        y = y.max(g - foot.y);
    }
    if log {
        let (gmin, gmax) = samples.iter().fold((f32::MAX, f32::MIN), |a, s| (a.0.min(s.1), a.1.max(s.1)));
        eprintln!("LAND footprint {:.1}x{:.1} m, ground {:.2}..{:.2} (centre {:.2}), slope {slope:.3?}, lean {:.1} deg, deck at {:.2}", hi.x - lo.x, hi.y - lo.y, gmin, gmax, ground(from.translation.xz()), up.angle_between(Vec3::Y).to_degrees(), y);
    }
    Ok(Transform::from_xyz(from.translation.x, y, from.translation.z).with_rotation(rotation))
}

fn dock_motion(mut commands: Commands, time: Res<Time>, mut q: Query<(Entity, &mut DockingMotion, &mut Transform)>) {
    for (e, mut m, mut tf) in &mut q {
        m.t = (m.t + time.delta_secs() / 6.0).min(1.0);
        let k = m.t * m.t * (3.0 - 2.0 * m.t);
        tf.translation = m.from.translation.lerp(m.to.translation, k);
        tf.rotation = m.from.rotation.slerp(m.to.rotation, k);
        if m.t >= 1.0 {
            commands.entity(e).remove::<DockingMotion>();
        }
    }
}

/// How far up a landed ship's door can be and still open onto the ground
/// (you step, or drop, down).
pub const GROUND_STEP: f32 = 4.5;

/// An airlock opens when there is another deck's floor just outside it.
fn airlock_links(mut decks: Query<(Entity, &mut Deck, &GlobalTransform)>, moving: Query<(), With<DockingMotion>>, parents: Query<&ChildOf>, scopes: Query<(&crate::ship::Telescope, &ChildOf)>, frames: Query<&GlobalTransform, Without<Deck>>) {
    // Collar sleeves still running out (or in), anywhere: (where, world).
    let sliding: Vec<Vec3> = scopes
        .iter()
        .filter(|(s, _)| s.moving)
        .filter_map(|(s, c)| decks.get(c.parent()).map(|d| d.2.transform_point(s.face)).ok().or_else(|| frames.get(c.parent()).ok().map(|g| g.transform_point(s.face))))
        .collect();
    let snapshot: Vec<(Entity, Mat4, Vec<Rect>, Option<crate::ship::Ground>)> = decks
        .iter()
        .map(|(e, d, gt)| (e, gt.affine().inverse().into(), d.floors.clone(), d.ground.clone()))
        .collect();
    for (e, mut deck, gt) in &mut decks {
        // Nothing opens while the clamps are still moving the ship in.
        let settling = moving.contains(e) || parents.get(e).is_ok_and(|p| moving.contains(p.parent()));
        for i in 0..deck.airlocks.len() {
            let a = &deck.airlocks[i];
            let world = gt.transform_point(a.center + a.outward * 0.6);
            // (Nor till both sleeves have met: the one here, and the other
            // ship's across from it. No glimpse of space in between.)
            let sleeves = sliding.iter().any(|p| p.distance(world) < 12.0);
            let open = !settling
                && !sleeves
                && snapshot.iter().any(|(other, inv, floors, ground)| {
                    if *other == e {
                        return false;
                    }
                    let local = inv.transform_point3(world);
                    // On open ground, the ground under the door is the floor
                    // (a landed ship's door can be a few metres up: you step
                    // down).
                    let (floor, reach) = match ground {
                        Some(g) => (g.height(local.xz()), GROUND_STEP),
                        None => (0.0, 1.2),
                    };
                    (local.y - floor).abs() < reach && floors.iter().any(|r| r.contains(local.xz()))
                });
            if deck.airlocks[i].open != open {
                deck.airlocks[i].open = open;
                // (Debug: BTF_LOCKLOG reports airlocks opening and closing.)
                if std::env::var_os("BTF_LOCKLOG").is_some() {
                    eprintln!("LOCK {e:?} #{i} {} at {world:.1?} local {:.1?} (settling {settling}, sleeves {sleeves})", if open { "OPEN" } else { "shut" }, deck.airlocks[i].center);
                }
            }
        }
    }
}

/// Instantly docks a ship (used by the screenshot script).
pub fn dock_now(commands: &mut Commands, ship: Entity, owner: Entity, port: &mut DockingPort, airlock: &Airlock) {
    port.occupant = Some(ship);
    commands.entity(ship).insert((ChildOf(owner), port.clamp_for(airlock)));
}

/// Telescoping collars stay drawn in until a ship is clamped on (or theirs
/// is docked through them), then run out to meet it. Their seal goes with them:
/// the airlock only opens once the sleeve is all the way out.
#[allow(clippy::type_complexity)]
pub(crate) fn telescopes(
    time: Res<Time>,
    mut scopes: Query<(&mut crate::ship::Telescope, &ChildOf)>,
    mut decks: Query<&mut Deck>,
    ports: Query<(&DockingPort, &ChildOf)>,
    frames: Query<&GlobalTransform, Without<Ship>>,
    mut tfs: Query<&mut Transform>,
    mut doors: Query<&mut crate::ship::Door>,
    player: Query<&GlobalTransform, With<crate::player::Player>>,
    mut vis: Query<&mut Visibility>,
    up: Query<&ChildOf, Without<crate::ship::Telescope>>,
    flown: Query<&Ship>,
) {
    let dt = time.delta_secs();
    let me = player.iter().next().map(|g| g.translation());
    for (mut s, parent) in &mut scopes {
        let level = parent.parent();
        let first = !s.seeded;
        if first {
            s.seeded = true;
            let s = &mut *s;
            for (e, base) in &mut s.parts {
                *base = tfs.get(*e).map(|t| t.translation).unwrap_or(Vec3::NAN);
            }
            s.parts.retain(|(_, b)| b.is_finite());
        }
        let mine = ports.iter().filter(|(_, p)| p.parent() == level).find(|(port, _)| port.entry.is_some_and(|(e, _)| e.distance(s.face) < 0.6));
        let mut extra = mine.map_or(0.0, |(p, _)| p.extra);
        // Its own ship docked at another's collar: this one runs out only
        // if it's the one mated there, and only its share, to meet that
        // collar's sleeve.
        let ship = up.get(level).ok().map(|p| p.parent());
        let docked_here = ship.filter(|sh| flown.get(*sh).is_ok_and(|f| f.docked)).and_then(|sh| ports.iter().find(|(p, _)| p.occupant == Some(sh)));
        let mut mated = true;
        if let (Some((host, hl)), Some(m), true) = (docked_here, mine, mine.is_some_and(|(p, _)| p.occupant.is_none())) {
            let _ = m;
            extra = host.theirs;
            let here = frames.get(level).map(|g| g.transform_point(s.face));
            let there = frames.get(hl.parent()).ok().zip(host.entry).map(|(g, (e, o))| g.transform_point(e + o * host.extra));
            mated = matches!((here, there), (Ok(a), Some(b)) if a.distance(b) < host.theirs + 4.0);
        }
        // Set down on a world's ground (or a pad): nothing to meet, so it
        // stays drawn in, and the door opens onto the ground.
        let craft = if flown.contains(level) { Some(level) } else { ship };
        let landed = craft.filter(|c| flown.get(*c).is_ok_and(|f| f.docked)).and_then(|c| up.get(c).ok()).and_then(|p| ports.get(p.parent()).ok()).is_some_and(|(p, _)| p.landing);
        let want = !landed && mine.is_some_and(|(port, _)| {
            if port.occupant.is_some() {
                return true;
            }
            // (Its own ship docked somewhere: out to meet the other collar,
            // if it's the one mated there.)
            if up.get(level).ok().and_then(|p| flown.get(p.parent()).ok()).is_some_and(|sh| sh.docked) {
                return mated;
            }
            // (Otherwise stowed: nothing runs out for a ship just passing,
            // only once the clamps have one.)
            false
        });
        // (Nor does it draw in round someone standing in it.)
        let inside = me.zip(frames.get(level).ok()).is_some_and(|(m, gt)| {
            let l = gt.affine().inverse().transform_point3(m);
            let along = (l - s.face).dot(s.out.normalize_or_zero());
            let across = (l - s.face).reject_from(s.out.normalize_or_zero()).xz().length();
            along > -s.out.length() + 0.2 && along < 0.5 && across < 1.2 && l.y.abs() < 3.0
        });
        let want = want || inside;
        let target = if want { 1.0 } else { 0.0 };
        // (Running out further takes longer: a couple of metres a second.)
        let goal = if want { extra } else { s.extra };
        if s.t == target && !first && (s.extra - goal).abs() < 0.01 {
            s.moving = false;
            continue;
        }
        s.moving = true;
        s.t += (target - s.t).clamp(-dt * 0.5, dt * 0.5);
        s.extra += (goal - s.extra).clamp(-dt * 2.5, dt * 2.5);
        let e = s.t * s.t * (3.0 - 2.0 * s.t);
        let dir = s.out.normalize_or(Vec3::X);
        let off = -s.out * (1.0 - e) + dir * s.extra * e;
        // The stretch of tube behind the sleeve: from the fixed tube's end
        // to where the sleeve starts now.
        let (u0, u1) = (s.fixed_end - 0.15, s.fixed_end - 0.3 + off.dot(dir) + 0.15);
        for (part, mid, along_x) in &s.stretch {
            if let Ok(mut tf) = tfs.get_mut(*part) {
                let len = (u1 - u0).max(0.0);
                tf.translation = *mid + dir * ((u0 + u1) * 0.5 - s.fixed_end);
                tf.scale = if *along_x { Vec3::new(len.max(0.001), 1.0, 1.0) } else { Vec3::new(1.0, 1.0, len.max(0.001)) };
            }
            if let Ok(mut v) = vis.get_mut(*part) {
                v.set_if_neq(if u1 - u0 > 0.05 { Visibility::Inherited } else { Visibility::Hidden });
            }
        }
        for (part, base) in &s.parts {
            if let Ok(mut tf) = tfs.get_mut(*part) {
                tf.translation = *base + off;
            }
        }
        for (d, base) in &s.doors {
            if let Ok(mut door) = doors.get_mut(*d) {
                door.closed = *base + off;
            }
        }
        if let Ok(mut deck) = decks.get_mut(level) {
            if let Some(a) = deck.airlocks.get_mut(s.airlock) {
                a.center = s.face + off;
                a.rect = Rect::from_corners(s.rect.min + off.xz(), s.rect.max + off.xz());
            }
            // (Its floor runs out with it.)
            let end = s.face + dir * off.dot(dir).max(0.0) + Vec3::Y.cross(dir) * 0.7;
            if let Some(f) = deck.floors.get_mut(s.floor) {
                *f = Rect::from_corners(Vec2::new(s.start.x, s.start.z), Vec2::new(end.x, end.z));
            }
        }
    }
}

/// (Debug: BTF_LOCKLOG also reports, every 3 s, the airlocks of the deck
/// you're on and the ground under each.)
#[allow(clippy::type_complexity)]
fn lock_report(
    time: Res<Time>,
    mut next: Local<f32>,
    mut player: Query<(&ChildOf, &mut Transform, &mut crate::player::Player)>,
    decks: Query<(Entity, &Deck, &GlobalTransform)>,
    parents: Query<&ChildOf>,
    (mut keys, mut walked, mut controls): (ResMut<ButtonInput<KeyCode>>, Local<bool>, ResMut<crate::player::Controls>),
) {
    if std::env::var_os("BTF_LOCKLOG").is_none() {
        return;
    }
    let Ok((c, mut ptf, mut p)) = player.single_mut() else { return };
    // (BTF_LOCKWALK=1: once on foot by an open airlock, walk out of it.)
    let after = std::env::var("BTF_LOCKWALK").ok().and_then(|v| v.parse::<f32>().ok());
    if after.is_some_and(|a| time.elapsed_secs() > a) && p.mode == crate::player::Mode::Walking {
        if !*walked {
            if let Some(a) = decks.get(c.parent()).ok().and_then(|(_, d, _)| d.airlocks.iter().find(|a| a.open).cloned()) {
                *walked = true;
                ptf.translation = a.center - a.outward * 2.5;
                p.yaw = (-a.outward.x).atan2(-a.outward.z);
                p.body_yaw = p.yaw;
            }
        } else {
            controls.grabbed = true;
            keys.press(KeyCode::KeyW);
        }
    }
    if time.elapsed_secs() < *next {
        return;
    }
    *next = time.elapsed_secs() + 3.0;
    eprintln!("LOCKREPORT player on {:?} at {:.1?} mode {:?}", c.parent(), ptf.translation, p.mode);
    // (Every deck of the ship you're on.)
    let ship = parents.get(c.parent()).map(|p| p.parent()).unwrap_or(c.parent());
    for (e, deck, gt) in decks.iter().filter(|(d, ..)| *d == c.parent() || parents.get(*d).is_ok_and(|p| p.parent() == ship)) {
    for (i, a) in deck.airlocks.iter().enumerate() {
        let world = gt.transform_point(a.center + a.outward * 0.6);
        let mut what = Vec::new();
        for (o, d, ogt) in &decks {
            if o == e || d.ground.is_none() {
                continue;
            }
            let l = ogt.affine().inverse().transform_point3(world);
            if d.floors.iter().any(|r| r.contains(l.xz())) {
                what.push(format!("{o:?} up {:.2}", l.y - d.ground_y(l.xz())));
            }
        }
        eprintln!("LOCKREPORT deck {e:?} (parent {:?}) #{i} open {} centre {:.1?} out {:.1?}: ground {:?}", parents.get(e).map(|p| p.parent()).ok(), a.open, a.center, a.outward, what);
    }
    }
}
