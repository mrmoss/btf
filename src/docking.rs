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
            (dock_control.after(PlayerSet), dock_motion, airlock_links)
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
}

impl DockingPort {
    /// Where a ship with this airlock sits when docked here.
    pub fn clamp_for(&self, airlock: &Airlock) -> Transform {
        if let Some(t) = self.fixed {
            return t;
        }
        let (point, out) = self.entry.unwrap_or((Vec3::ZERO, Vec3::X));
        // Yaw the ship so its airlock faces back into the port.
        let want = -out;
        let have = airlock.outward;
        let yaw = (-want.x).atan2(-want.z) - (-have.x).atan2(-have.z);
        let rot = Quat::from_rotation_y(yaw);
        Transform::from_translation(point - rot * airlock.center).with_rotation(rot)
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
        let Ok((mut ship, _)) = ships.get_mut(vessel) else { return };
        ship.docked = false;
        ship.vel = owner_vel + push;
        ship.ang_vel = Vec3::ZERO;
        return;
    }

    let pos = gt.translation();
    for (owner, mut port, owner_gt, name, owner_deck) in &mut ports {
        if owner == vessel || !port.accepts.contains(&class) {
            continue;
        }
        if !port.landing && port.occupant.is_some_and(|o| o != vessel) {
            continue;
        }
        let local = owner_gt.affine().inverse().transform_point3(pos);
        if !(local.cmpge(port.zone.0).all() && local.cmple(port.zone.1).all()) {
            continue;
        }
        info.in_zone = true;
        info.port_name = name.map(|n| n.as_str().to_uppercase());
        info.rel_speed = (my_vel - world_velocity(owner, &ships) - traffic.get(owner).map(|t| t.vel).unwrap_or_default()).length();
        info.max_speed = port.max_speed;
        if pressed && info.rel_speed <= port.max_speed {
            let from = gt.reparented_to(owner_gt);
            let to = if port.landing {
                // Settle upright onto the ground right below, keeping heading.
                let f = from.rotation * Vec3::NEG_Z;
                let yaw = (-f.x).atan2(-f.z);
                let ground = owner_deck.map(|d| d.ground_y(from.translation.xz())).unwrap_or(0.0);
                // On open ground, stand on the landing gear (the freighter's
                // legs reach 2.4 m below its deck).
                let legs = if class == HullClass::Freighter { 2.4 } else { 0.6 };
                let lift = if owner_deck.is_some_and(|d| d.ground.is_some()) { legs } else { 0.0 };
                Transform::from_xyz(from.translation.x, ground + lift, from.translation.z).with_rotation(Quat::from_rotation_y(yaw))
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
            // Onto the ground of the cell below, right where you are, upright,
            // keeping your heading.
            let (patch, ptf, _) = crate::moon::patch_at(&mut commands, &mut index, moon, surface.world, local);
            let patch_gt = GlobalTransform::from(mgt.affine() * ptf.compute_affine());
            let from = gt.reparented_to(&patch_gt);
            let f = from.rotation * Vec3::NEG_Z;
            let yaw = (-f.x).atan2(-f.z);
            let ground = crate::ship::Ground::new(ptf, surface.world).height(from.translation.xz());
            let legs = if class == HullClass::Freighter { 2.4 } else { 0.6 };
            let to = Transform::from_xyz(from.translation.x, ground + legs, from.translation.z).with_rotation(Quat::from_rotation_y(yaw));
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

/// An airlock opens when there is another deck's floor just outside it.
fn airlock_links(mut decks: Query<(Entity, &mut Deck, &GlobalTransform)>, moving: Query<(), With<DockingMotion>>, parents: Query<&ChildOf>) {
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
            let open = !settling
                && snapshot.iter().any(|(other, inv, floors, ground)| {
                    if *other == e {
                        return false;
                    }
                    let local = inv.transform_point3(world);
                    // On open ground, the ground under the door is the floor
                    // (a landed ship's door can be a couple of metres up: you
                    // step down).
                    let (floor, reach) = match ground {
                        Some(g) => (g.height(local.xz()), 3.0),
                        None => (0.0, 1.2),
                    };
                    (local.y - floor).abs() < reach && floors.iter().any(|r| r.contains(local.xz()))
                });
            if deck.airlocks[i].open != open {
                deck.airlocks[i].open = open;
            }
        }
    }
}

/// Instantly docks a ship (used by the screenshot script).
pub fn dock_now(commands: &mut Commands, ship: Entity, owner: Entity, port: &mut DockingPort, airlock: &Airlock) {
    port.occupant = Some(ship);
    commands.entity(ship).insert((ChildOf(owner), port.clamp_for(airlock)));
}
