//! What's in the rooms, by what the room is for and whose ship it is.
//!
//! Furniture stands against the walls and keeps clear of doorways, so a
//! room is always walkable from its door; the middle of a hall is kept for
//! tables, reactors and holo-tables with aisles round them.

use bevy::{light::NotShadowCaster, prelude::*};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

use super::{
    kit::Race,
    plan::{Built, Env, Geo, Kind, Post, Seg},
};
use crate::{
    boarding::Role,
    gear::Scannable,
    ship::{Blinker, Builder, Pulse},
    textures::hash3,
};

fn rnd(seed: u32, k: i32) -> f32 {
    hash3(seed as i32, k, 7, 1301)
}

/// Turns local +Z (a piece of furniture's front) toward `dir` (xz).
fn yaw_to(dir: Vec2) -> f32 {
    dir.x.atan2(dir.y)
}

/// Turns a person or a chair (who face local -Z) toward `dir` (xz).
fn face(dir: Vec2) -> f32 {
    (-dir.x).atan2(-dir.y)
}

/// A box in a piece of furniture's own frame (base at `at`, turned `yaw`):
/// `off` its centre, `size` its size. `solid` blocks walking.
fn bx(b: &mut Builder, at: Vec3, yaw: f32, off: Vec3, size: Vec3, mat: &Handle<StandardMaterial>, solid: bool) -> Entity {
    let rot = Quat::from_rotation_y(yaw);
    let c = at + rot * off;
    let e = b.mesh(Cuboid::from_size(size), mat, Transform::from_translation(c).with_rotation(rot));
    if solid {
        let h = (rot * (size * 0.5)).abs();
        b.collide(c - h, c + h);
    }
    e
}

fn glow(b: &mut Builder, e: Entity) {
    b.c.entity(e).insert(NotShadowCaster);
}

fn scene(b: &mut Builder, h: &Handle<Scene>, at: Vec3, yaw: f32, scale: f32) -> Entity {
    b.spawn((SceneRoot(h.clone()), Transform::from_translation(at).with_rotation(Quat::from_rotation_y(yaw)).with_scale(Vec3::splat(scale))))
}

/// The walls of a room, for lining things up against.
#[derive(Clone, Copy, PartialEq)]
enum Wall {
    X0,
    X1,
    Z0,
    Z1,
}

fn outer(g: &Geo) -> Wall {
    if g.side < 0.0 { Wall::X0 } else { Wall::X1 }
}

fn inner(g: &Geo) -> Wall {
    if g.side < 0.0 { Wall::X1 } else { Wall::X0 }
}

/// Spots along a wall, `depth` deep and every `pitch`, clear of doors by
/// `r`: (centre on the floor, direction into the room).
fn along(g: &Geo, wall: Wall, depth: f32, pitch: f32, r: f32) -> Vec<(Vec3, Vec2)> {
    let (a, bnd, fixed, inward) = match wall {
        Wall::X0 => (g.z0, g.z1, g.x0 + 0.12 + depth * 0.5, Vec2::X),
        Wall::X1 => (g.z0, g.z1, g.x1 - 0.12 - depth * 0.5, Vec2::NEG_X),
        Wall::Z0 => (g.x0, g.x1, g.z0 + 0.12 + depth * 0.5, Vec2::Y),
        Wall::Z1 => (g.x0, g.x1, g.z1 - 0.12 - depth * 0.5, Vec2::NEG_Y),
    };
    let lo = a + r + 0.15;
    let hi = bnd - r - 0.15;
    let mut v = Vec::new();
    if hi <= lo {
        return v;
    }
    let n = ((hi - lo) / pitch).floor() as i32 + 1;
    let span = (n - 1) as f32 * pitch;
    let start = (lo + hi) * 0.5 - span * 0.5;
    for i in 0..n {
        let u = start + i as f32 * pitch;
        let p = match wall {
            Wall::X0 | Wall::X1 => Vec2::new(fixed, u),
            _ => Vec2::new(u, fixed),
        };
        if g.clear(p, r) {
            v.push((Vec3::new(p.x, 0.0, p.y), inward));
        }
    }
    v
}

/// Grid spots over the room's middle, `margin` in from the walls.
fn grid(g: &Geo, margin: f32, px: f32, pz: f32, r: f32) -> Vec<Vec3> {
    let mut v = Vec::new();
    let (x0, x1, z0, z1) = (g.x0 + margin, g.x1 - margin, g.z0 + margin, g.z1 - margin);
    if x1 < x0 || z1 < z0 {
        return v;
    }
    let nx = ((x1 - x0) / px).floor() as i32 + 1;
    let nz = ((z1 - z0) / pz).floor() as i32 + 1;
    let ox = (x0 + x1) * 0.5 - (nx - 1) as f32 * px * 0.5;
    let oz = (z0 + z1) * 0.5 - (nz - 1) as f32 * pz * 0.5;
    for i in 0..nx {
        for j in 0..nz {
            let p = Vec2::new(ox + i as f32 * px, oz + j as f32 * pz);
            // Halls keep a centre aisle between their doors.
            if g.side == 0.0 && p.x.abs() < 1.4f32.min(g.w() * 0.15) + r {
                continue;
            }
            if g.clear(p, r) {
                v.push(Vec3::new(p.x, 0.0, p.y));
            }
        }
    }
    v
}

fn post(out: &mut Built, g: &Geo, at: Vec3, yaw: f32, role: Role) {
    out.posts.push(Post { level: g.level, at, yaw, role, seated: false });
}

/// Someone sitting in the seat at `at`, facing `yaw`. Seated, a person's hips
/// are a third of a metre behind their feet, so they're placed that far
/// forward of the seat's middle: hips on the cushion, back to the backrest.
fn sit(out: &mut Built, g: &Geo, at: Vec3, yaw: f32, role: Role) {
    let fwd = Quat::from_rotation_y(yaw) * Vec3::NEG_Z;
    out.posts.push(Post { level: g.level, at: at + fwd * crate::boarding::SEAT_REACH, yaw, role, seated: true });
    // (The Ixil stand at their posts: see plan.rs.)
}

// ---------------------------------------------------------------------------
// Corridors
// ---------------------------------------------------------------------------

/// Lights and the race's structural look down a corridor. `doors`: (side, z)
/// of every doorway off it (ribs stay clear of them).
pub(crate) fn corridor(b: &mut Builder, env: &Env, cw: f32, za: f32, zb: f32, h: f32, doors: &[(f32, f32)]) {
    let k = env.kit;
    let len = zb - za;
    let near_door = |z: f32| doors.iter().any(|(_, dz)| (z - dz).abs() < 1.0);
    if env.lit {
        let e = b.boxed(Vec3::new(-0.12, h - 0.04, za + 0.4), Vec3::new(0.12, h, zb - 0.4), &k.strip, 1.0);
        glow(b, e);
        let n = (len / 9.0).ceil().max(1.0) as i32;
        for i in 0..n {
            let z = za + len * (i as f32 + 0.5) / n as f32;
            b.point_light(Vec3::new(0.0, h - 0.3, z), k.light, k.lumens * 0.35, 9.0, false);
        }
    } else if hash3(za as i32, 3, 5, 77) < 0.5 {
        // Emergency lighting, mostly dead.
        let z = za + len * 0.5;
        let e = b.boxed(Vec3::new(-0.2, h - 0.06, z - 0.2), Vec3::new(0.2, h, z + 0.2), &k.red, 1.0);
        b.c.entity(e).insert((NotShadowCaster, Blinker { period: 2.7, phase: za, duty: 0.6 }));
        if k.race != Race::Ancient {
            let l = b.point_light(Vec3::new(0.0, h - 0.4, z), Color::srgb(1.0, 0.2, 0.1), 6_000.0, 7.0, false);
            b.c.entity(l).insert(Blinker { period: 2.7, phase: za, duty: 0.6 });
        }
    }
    match k.race {
        Race::Human | Race::Oruun => {
            for x in [-cw + 0.15, cw - 0.15] {
                b.mesh(Cylinder::new(0.06, len), &k.metal, Transform::from_xyz(x, h - 0.14, (za + zb) * 0.5).with_rotation(Quat::from_rotation_x(FRAC_PI_2)));
            }
            let mut z = za + 2.0;
            while z < zb - 1.0 {
                if !near_door(z) {
                    for x in [-cw + 0.05, cw - 0.05] {
                        b.boxed(Vec3::new(x - 0.06, 0.0, z - 0.1), Vec3::new(x + 0.06, h, z + 0.1), &k.metal, 1.0);
                    }
                    b.boxed(Vec3::new(-cw, h - 0.2, z - 0.1), Vec3::new(cw, h, z + 0.1), &k.metal, 1.0);
                }
                let e = b.boxed(Vec3::new(-cw + 0.12, 0.0, z - 0.1), Vec3::new(-cw + 0.2, 0.03, z + 0.1), &k.floor_glow, 1.0);
                glow(b, e);
                let e = b.boxed(Vec3::new(cw - 0.2, 0.0, z - 0.1), Vec3::new(cw - 0.12, 0.03, z + 0.1), &k.floor_glow, 1.0);
                glow(b, e);
                z += 3.0;
            }
        }
        Race::Tessari => {
            for x in [-cw + 0.15, cw - 0.15] {
                let e = b.boxed(Vec3::new(x - 0.03, 0.0, za + 0.3), Vec3::new(x + 0.03, 0.02, zb - 0.3), &k.floor_glow, 1.0);
                glow(b, e);
            }
            let mut z = za + 1.5;
            while z < zb - 1.0 {
                if !near_door(z) {
                    // Slender gilded ribs curving into the ceiling.
                    for s in [-1.0f32, 1.0] {
                        b.boxed(Vec3::new(s * cw - 0.04 * s - 0.03, 0.0, z - 0.04), Vec3::new(s * cw - 0.04 * s + 0.03, h - 0.5, z + 0.04), &k.metal, 1.0);
                        b.mesh(Cuboid::new(0.06, 0.08, 0.7), &k.metal, Transform::from_xyz(s * (cw - 0.25), h - 0.3, z).with_rotation(Quat::from_rotation_y(FRAC_PI_2) * Quat::from_rotation_x(s * 0.7)));
                    }
                }
                z += 2.4;
            }
        }
        Race::Vorr => {
            let mut z = za + 1.2;
            while z < zb - 0.8 {
                if !near_door(z) {
                    for s in [-1.0f32, 1.0] {
                        let x = s * (cw - 0.12);
                        b.boxed(Vec3::new(x - 0.12, 0.0, z - 0.2), Vec3::new(x + 0.12, h, z + 0.2), &k.metal, 1.0);
                        // Angled knee brace.
                        b.mesh(Cuboid::new(0.14, 0.7, 0.3), &k.metal, Transform::from_xyz(s * (cw - 0.45), h - 0.35, z).with_rotation(Quat::from_rotation_z(s * 0.7)));
                    }
                }
                z += 2.5;
            }
            for s in [-1.0f32, 1.0] {
                let e = b.boxed(Vec3::new(s * (cw - 0.06) - 0.02, 0.35, za + 0.3), Vec3::new(s * (cw - 0.06) + 0.02, 0.4, zb - 0.3), &k.floor_glow, 1.0);
                glow(b, e);
            }
        }
        Race::Ixil | Race::Silent => {
            let mut z = za + 1.2;
            let arc = b.meshes.add(Torus::new(cw - 0.15, cw + 0.05).mesh().minor_resolution(8).major_resolution(24).build());
            while z < zb - 0.8 {
                if !near_door(z) {
                    // A chitin rib arching over the passage.
                    b.mesh_handle(arc.clone(), &k.style.trim, Transform::from_xyz(0.0, h * 0.55, z).with_rotation(Quat::from_rotation_x(FRAC_PI_2)).with_scale(Vec3::new(1.0, 1.0, (h * 0.5) / cw)));
                }
                if hash3(z as i32, za as i32, 1, 4) < 0.5 {
                    let s = if hash3(z as i32, 2, 1, 4) < 0.5 { -1.0 } else { 1.0 };
                    let e = b.mesh(Sphere::new(0.12).mesh().ico(3).unwrap(), &k.floor_glow, Transform::from_xyz(s * (cw - 0.12), 0.25, z + 0.5).with_scale(Vec3::new(1.0, 0.6, 1.4)));
                    glow(b, e);
                }
                z += 2.2;
            }
        }
        Race::Ancient => {
            let mut z = za + 3.0;
            while z < zb - 2.0 {
                if !near_door(z) {
                    for s in [-1.0f32, 1.0] {
                        b.boxed(Vec3::new(s * (cw - 0.3) - 0.3, 0.0, z - 0.5), Vec3::new(s * (cw - 0.3) + 0.3, h, z + 0.5), &k.style.trim, 4.0);
                    }
                    b.boxed(Vec3::new(-cw, h - 0.8, z - 0.5), Vec3::new(cw, h, z + 0.5), &k.style.trim, 4.0);
                }
                z += 6.0;
            }
            let e = b.boxed(Vec3::new(-0.05, 0.0, za + 1.0), Vec3::new(0.05, 0.02, zb - 1.0), &k.floor_glow, 1.0);
            glow(b, e);
        }
    }
}

// ---------------------------------------------------------------------------
// Rooms
// ---------------------------------------------------------------------------

pub(crate) fn room(b: &mut Builder, env: &Env, kind: Kind, g: &Geo, out: &mut Built) {
    lights(b, env, g, kind);
    match kind {
        Kind::Cockpit => cockpit(b, env, g, out),
        Kind::Bridge => bridge(b, env, g, out),
        Kind::Ops => ops(b, env, g, out),
        Kind::Quarters => quarters(b, env, g, out, false),
        Kind::Barracks => quarters(b, env, g, out, true),
        Kind::Cabin => cabin(b, env, g, out),
        Kind::Mess => mess(b, env, g, out),
        Kind::Galley => galley(b, env, g, out),
        Kind::Medbay => medbay(b, env, g, out),
        Kind::Engineering => engineering(b, env, g, out),
        Kind::Cargo | Kind::Storage => cargo(b, env, g, kind == Kind::Storage),
        Kind::Hold => hold(b, env, g),
        Kind::Armory => armory(b, env, g, out),
        Kind::Lab => lab(b, env, g, out),
        Kind::Lounge => lounge(b, env, g, out),
        Kind::Garden => garden(b, env, g),
        Kind::Brig => brig(b, env, g),
        Kind::Gunnery => gunnery(b, env, g, out),
        Kind::Shrine => shrine(b, env, g, out),
        Kind::Cocoons => cocoons(b, env, g),
        Kind::Hatchery => hatchery(b, env, g),
        Kind::Throne => throne(b, env, g, out),
        Kind::Vault => vault(b, env, g),
        Kind::Machine => machine(b, env, g),
        Kind::Airlock => airlock_room(b, env, g),
        Kind::Lift => lift(b, env, g),
        Kind::Seats => seats(b, env, g, out),
        Kind::Hangar => hangar(b, env, g, out, false),
        Kind::FlightDeck => hangar(b, env, g, out, true),
        Kind::Promenade => promenade(b, env, g, out),
        Kind::Shop => shop(b, env, g, out),
        Kind::Park => park(b, env, g, out),
        Kind::Empty | Kind::Stairs | Kind::StairsTop => {}
    }
    if env.station && env.helm && b.deck.chairs.is_empty() && matches!(kind, Kind::Ops | Kind::Machine) {
        station_helm(b, env, g, kind);
    }
    if !env.lit {
        dereliction(b, env, g, kind);
    }
}

fn lights(b: &mut Builder, env: &Env, g: &Geo, kind: Kind) {
    if matches!(kind, Kind::Stairs | Kind::StairsTop) {
        return;
    }
    let k = env.kit;
    let c = g.c();
    let h = g.h;
    if !env.lit {
        if k.race == Race::Ancient && rnd(g.seed, 90) < 0.5 {
            // Faint glow in the floor, still running after all this time.
            let e = b.mesh(Cylinder::new(0.4, 0.02), &k.floor_glow, Transform::from_xyz(c.x, 0.01, c.y));
            glow(b, e);
            b.point_light(Vec3::new(c.x, 1.5, c.y), Color::srgb(0.2, 0.8, 0.75), 8_000.0, g.w().max(g.l()) * 0.7, false);
        }
        return;
    }
    let area = g.w() * g.l();
    let lumens = k.lumens * (area / 30.0).clamp(0.4, 3.0) * if h > 6.0 { 2.0 } else { 1.0 };
    // Long rooms get a light every dozen metres down their length; tall
    // ones get them hung part-way down as well as under the ceiling.
    let n = (g.l() / 12.0).ceil().max(1.0) as i32;
    let range = g.w().max(g.l() / n as f32) * 0.9 + 4.0;
    let each = lumens / n as f32 * if n > 1 { 1.6 } else { 1.0 };
    for i in 0..n {
        let z = g.z0 + g.l() * (i as f32 + 0.5) / n as f32;
        b.point_light(Vec3::new(c.x, h - 0.45, z), k.light, each, range + h * 0.5, false);
        if h > 6.0 {
            b.point_light(Vec3::new(c.x, 3.2, z), k.light, each * 0.6, range, false);
        }
    }
    // Light panels on the ceiling, along the room's length.
    if h < 6.0 {
        let along_z = g.l() >= g.w();
        let n = if along_z { ((g.w() - 1.0) / 2.5).floor().max(1.0) as i32 } else { ((g.l() - 1.0) / 2.5).floor().max(1.0) as i32 };
        for i in 0..n {
            let t = (i as f32 + 0.5) / n as f32;
            let (lo, hi) = if along_z {
                let x = g.x0 + g.w() * t;
                (Vec3::new(x - 0.15, h - 0.05, g.z0 + 0.8), Vec3::new(x + 0.15, h, g.z1 - 0.8))
            } else {
                let z = g.z0 + g.l() * t;
                (Vec3::new(g.x0 + 0.8, h - 0.05, z - 0.15), Vec3::new(g.x1 - 0.8, h, z + 0.15))
            };
            if hi.x > lo.x && hi.z > lo.z {
                let e = b.boxed(lo, hi, &k.strip, 1.0);
                glow(b, e);
            }
        }
    }
}

/// Something wrong in every abandoned room: wreckage, a dead crewman.
fn dereliction(b: &mut Builder, env: &Env, g: &Geo, kind: Kind) {
    let k = env.kit;
    if matches!(kind, Kind::Stairs | Kind::StairsTop | Kind::Lift | Kind::Airlock) {
        return;
    }
    for j in 0..3 {
        if rnd(g.seed, 40 + j) < 0.5 {
            continue;
        }
        let p = Vec3::new(g.x0 + 0.6 + rnd(g.seed, 50 + j) * (g.w() - 1.2), 0.04, g.z0 + 0.6 + rnd(g.seed, 60 + j) * (g.l() - 1.2));
        if !g.clear(p.xz(), 0.6) {
            continue;
        }
        let s = if k.race == Race::Ancient { 3.0 } else { 1.0 };
        b.mesh(Cuboid::new(0.9 * s, 0.05 * s, 0.6 * s), &k.panel, Transform::from_translation(p).with_rotation(Quat::from_euler(EulerRot::XYZ, (rnd(g.seed, 70 + j) - 0.5) * 0.4, rnd(g.seed, 80 + j) * TAU, 0.0)));
    }
}

fn cockpit(b: &mut Builder, env: &Env, g: &Geo, out: &mut Built) {
    let k = env.kit;
    let c = g.c();
    let fz = g.z0 + 0.12;
    // A low console under the forward windows, screens laid back in it:
    // from the seat you look out over it, not at it.
    b.solid(Vec3::new(g.x0 + 0.2, 0.0, fz), Vec3::new(g.x1 - 0.2, 0.55, fz + 0.8), &k.panel, 1.5);
    let n = ((g.w() - 0.6) / 0.9).floor().max(1.0) as i32;
    for i in 0..n {
        let x = g.x0 + 0.3 + (i as f32 + 0.5) * (g.w() - 0.6) / n as f32;
        let mat = if i % 2 == 0 { &k.screen } else { &k.screen2 };
        b.screen(Vec3::new(x, 0.6, fz + 0.45), Vec2::new(0.7, 0.42), mat, Quat::from_rotation_x(-1.2));
    }
    // The helm in the middle; anyone else to either side.
    let seats = if g.w() > 4.6 {
        vec![c.x, c.x - 1.4, c.x + 1.4]
    } else if g.w() > 3.6 {
        vec![c.x, c.x + 1.3]
    } else {
        vec![c.x]
    };
    for (i, x) in seats.iter().enumerate() {
        let at = Vec3::new(*x, 0.0, fz + 1.6);
        seat(b, env, at, 0.0);
        if i == 0 && env.helm {
            // Yours to fly.
            b.deck.chairs.push(at);
            continue;
        }
        if env.helm {
            // Beside the helm: a station (the turrets, the helm's view).
            b.deck.stations.push((at, 0.0));
            continue;
        }
        sit(out, g, at, 0.0, if i == 0 { Role::Pilot } else { Role::Navigator });
    }
    let _ = k;
}

/// A seat facing `yaw` (people convention).
fn seat(b: &mut Builder, env: &Env, at: Vec3, yaw: f32) {
    let k = env.kit;
    match k.race {
        Race::Human | Race::Tessari | Race::Oruun => {
            scene(b, &env.fa.chair, at, yaw + crate::boarding::CHAIR_FACING, crate::boarding::CHAIR_SCALE);
        }
        Race::Vorr => {
            bx(b, at, yaw, Vec3::new(0.0, 0.25, 0.0), Vec3::new(0.7, 0.5, 0.7), &k.metal, false);
            bx(b, at, yaw, Vec3::new(0.0, 0.9, 0.3), Vec3::new(0.75, 1.3, 0.14), &k.metal, false);
            for s in [-1.0f32, 1.0] {
                bx(b, at, yaw, Vec3::new(s * 0.38, 1.6, 0.3), Vec3::new(0.08, 0.4, 0.1), &k.accent, false);
            }
        }
        Race::Ixil => {
            // The Ixil don't sit: they stand, tall and very straight, and
            // lean back at rest against a tilted, padded board as high as
            // their shoulders, a rail at hand height either side.
            let rot = Quat::from_rotation_y(yaw);
            b.mesh(
                Cuboid::new(0.5, 1.5, 0.12),
                &k.style.trim,
                Transform::from_translation(at + rot * Vec3::new(0.0, 1.05, 0.42)).with_rotation(rot * Quat::from_rotation_x(-0.16)),
            );
            bx(b, at, yaw, Vec3::new(0.0, 0.15, 0.5), Vec3::new(0.3, 0.3, 0.3), &k.style.trim, false);
            for s in [-1.0f32, 1.0] {
                bx(b, at, yaw, Vec3::new(s * 0.36, 1.1, 0.25), Vec3::new(0.05, 0.05, 0.45), &k.accent, false);
                bx(b, at, yaw, Vec3::new(s * 0.36, 0.55, 0.45), Vec3::new(0.05, 1.1, 0.05), &k.accent, false);
            }
        }
        Race::Silent => {
            b.mesh(Sphere::new(0.45).mesh().ico(2).unwrap(), &k.style.trim, Transform::from_translation(at + Vec3::Y * 0.3).with_scale(Vec3::new(1.0, 0.6, 1.0)));
            bx(b, at, yaw, Vec3::new(0.0, 0.9, 0.35), Vec3::new(0.7, 1.4, 0.2), &k.style.trim, false);
        }
        Race::Ancient => {
            // A seat cut from the stone: a block at sitting height, arms, and
            // a tall back slab under a capstone. Solid where it stands.
            bx(b, at, yaw, Vec3::new(0.0, 0.265, -0.2), Vec3::new(0.78, 0.53, 0.56), &k.style.trim, false);
            for s in [-1.0f32, 1.0] {
                bx(b, at, yaw, Vec3::new(s * 0.5, 0.36, -0.14), Vec3::new(0.2, 0.72, 0.66), &k.style.trim, true);
            }
            bx(b, at, yaw, Vec3::new(0.0, 0.95, 0.18), Vec3::new(0.9, 1.9, 0.2), &k.style.trim, true);
            bx(b, at, yaw, Vec3::new(0.0, 1.95, 0.18), Vec3::new(1.1, 0.14, 0.32), &k.accent, false);
            // A faint line of light down the slab's face.
            let e = bx(b, at, yaw, Vec3::new(0.0, 1.3, 0.075), Vec3::new(0.05, 1.0, 0.01), &k.screen, false);
            glow(b, e);
        }
    }
    b.deck.circles.push((at.xz(), if k.race == Race::Ancient { 0.45 } else { 0.35 }));
}

fn console(b: &mut Builder, env: &Env, at: Vec3, yaw: f32, w: f32) {
    let k = env.kit;
    match k.race {
        Race::Ixil | Race::Silent => {
            // A grown pedestal with a glowing node.
            bx(b, at, yaw, Vec3::new(0.0, 0.45, 0.0), Vec3::new(w * 0.6, 0.9, 0.5), &k.style.trim, true);
            let e = b.mesh(Sphere::new(0.16).mesh().ico(3).unwrap(), &k.screen, Transform::from_translation(at + Quat::from_rotation_y(yaw) * Vec3::new(0.0, 1.0, 0.1)));
            glow(b, e);
        }
        _ => {
            bx(b, at, yaw, Vec3::new(0.0, 0.42, 0.0), Vec3::new(w, 0.84, 0.6), &k.panel, true);
            let rot = Quat::from_rotation_y(yaw);
            b.screen(at + rot * Vec3::new(0.0, 0.92, 0.05), Vec2::new(w * 0.8, 0.4), &k.screen, rot * Quat::from_rotation_x(-1.0));
            if k.race != Race::Tessari {
                b.screen(at + rot * Vec3::new(0.0, 1.35, -0.22), Vec2::new(w * 0.7, 0.45), &k.screen2, rot);
                bx(b, at, yaw, Vec3::new(0.0, 1.35, -0.26), Vec3::new(w * 0.75, 0.55, 0.05), &k.metal, false);
            }
        }
    }
}

/// A helm station's desk, facing -Z: low, its screens laid back, so the
/// one sitting at it sees out of the window over it.
fn desk(b: &mut Builder, env: &Env, at: Vec3, w: f32) {
    let k = env.kit;
    match k.race {
        Race::Ixil | Race::Silent => {
            bx(b, at, 0.0, Vec3::new(0.0, 0.3, 0.0), Vec3::new(w * 0.6, 0.6, 0.5), &k.style.trim, true);
            let e = b.mesh(Sphere::new(0.14).mesh().ico(3).unwrap(), &k.screen, Transform::from_translation(at + Vec3::new(0.0, 0.68, 0.1)));
            glow(b, e);
        }
        _ => {
            bx(b, at, 0.0, Vec3::new(0.0, 0.3, 0.0), Vec3::new(w, 0.6, 0.6), &k.panel, true);
            b.screen(at + Vec3::new(0.0, 0.64, 0.02), Vec2::new(w * 0.8, 0.45), &k.screen, Quat::from_rotation_x(-1.2));
        }
    }
}

fn bridge(b: &mut Builder, env: &Env, g: &Geo, out: &mut Built) {
    let k = env.kit;
    let fwd = Vec2::NEG_Y;
    let cx = g.c().x;
    let fz = g.z0 + 0.12;
    // The forward bank.
    match k.race {
        Race::Ixil | Race::Silent => {}
        _ => {
            // (Low: the helm looks out over it.)
            let h = 0.55;
            b.solid(Vec3::new(g.x0 + 0.4, 0.0, fz), Vec3::new(g.x1 - 0.4, h, fz + 0.7), &k.panel, 1.5);
            let n = ((g.w() - 1.0) / 1.0).floor().max(1.0) as i32;
            for i in 0..n {
                let x = g.x0 + 0.5 + (i as f32 + 0.5) * (g.w() - 1.0) / n as f32;
                b.screen(Vec3::new(x, h + 0.08, fz + 0.4), Vec2::new(0.8, 0.4), if i % 3 == 1 { &k.screen2 } else { &k.screen }, Quat::from_rotation_x(-0.9));
            }
        }
    }
    // Helm stations in a row, each a low desk and a seat: an odd number,
    // the helm the one in the middle.
    let mut stations = ((g.w() - 1.6) / 1.9).floor().clamp(1.0, 5.0) as i32;
    if stations % 2 == 0 {
        stations -= 1;
    }
    let mid = stations / 2;
    for i in 0..stations {
        let x = cx + (i - mid) as f32 * 1.9;
        let cz = fz + 2.2;
        desk(b, env, Vec3::new(x, 0.0, cz), 1.4);
        let at = Vec3::new(x, 0.0, cz + 1.0);
        seat(b, env, at, face(fwd));
        let i = if i == mid { 0 } else { i + 1 };
        if i == 0 && env.helm && b.deck.chairs.is_empty() {
            // The helm: yours to fly.
            b.deck.chairs.push(at);
            continue;
        }
        if i != 0 && env.helm {
            // The other stations: anyone can sit there and see what the
            // helm sees, and work the turrets (nobody else sits in them).
            b.deck.stations.push((at, face(fwd)));
            continue;
        }
        sit(out, g, at, face(fwd), if i == 0 { Role::Pilot } else { Role::Navigator });
    }
    // The command position: a raised dais (Vorr: round a war table).
    let dz = (fz + 5.4).min(g.z1 - 2.0);
    match k.race {
        Race::Vorr => {
            let t = Vec3::new(cx, 0.0, dz);
            b.mesh(Cylinder::new(1.3, 0.9), &k.metal, Transform::from_translation(t + Vec3::Y * 0.45));
            let e = b.mesh(Cylinder::new(1.2, 0.03), &k.screen, Transform::from_translation(t + Vec3::Y * 0.92));
            glow(b, e);
            // A hologram of the ship hanging over it.
            let e = b.mesh(Cuboid::new(0.3, 0.2, 1.2), &k.screen2, Transform::from_translation(t + Vec3::Y * 1.6).with_rotation(Quat::from_rotation_y(0.6)));
            b.c.entity(e).insert((NotShadowCaster, crate::ship::Spin(Vec3::Y * 0.4)));
            b.deck.circles.push((t.xz(), 1.4));
            post(out, g, t + Vec3::new(0.0, 0.0, 1.9), face(fwd), Role::Captain);
        }
        Race::Ixil | Race::Silent => {
            // The commander's seat is grown into a pillar, tendrils into the deck.
            let t = Vec3::new(cx, 0.0, dz);
            b.mesh(Cylinder::new(0.9, 0.5), &k.style.trim, Transform::from_translation(t + Vec3::Y * 0.25));
            bx(b, t, 0.0, Vec3::new(0.0, 1.6, 0.6), Vec3::new(1.2, 3.0, 0.4), &k.style.trim, true);
            for j in 0..6 {
                let a = j as f32 / 6.0 * TAU;
                let p = t + Vec3::new(a.cos() * 1.5, 0.0, a.sin() * 1.5);
                let path = crate::meshes::spline(&[t + Vec3::new(0.0, 2.6, 0.6), t + Vec3::new(a.cos() * 0.9, 2.2, a.sin() * 0.9), p + Vec3::Y * 0.1], 5);
                let radii = crate::meshes::profile(&[Vec2::splat(0.14), Vec2::splat(0.1), Vec2::splat(0.05)], path.len());
                b.mesh(crate::meshes::tube(&path, &radii, 6), &k.style.trim, Transform::default());
            }
            // Command nodes in a horseshoe before it.
            for j in 0..5 {
                let a = (j as f32 / 4.0 - 0.5) * 2.2;
                let p = t + Vec3::new(a.sin() * 2.6, 0.0, -a.cos() * 2.6);
                console(b, env, p, yaw_to((t - p).xz().normalize_or(Vec2::Y)), 1.0);
            }
            post(out, g, t, 0.0, Role::Captain);
            b.deck.circles.push((t.xz(), 1.0));
        }
        _ => {
            let t = Vec3::new(cx, 0.0, dz);
            b.solid(t + Vec3::new(-1.4, 0.0, -0.9), t + Vec3::new(1.4, 0.2, 0.9), &k.metal, 1.0);
            seat(b, env, t + Vec3::Y * 0.2, face(fwd));
            post(out, g, t + Vec3::new(1.0, 0.2, 0.6), face(fwd), Role::Captain);
            if env.helm {
                // The command chair: a station too.
                b.deck.stations.push((t + Vec3::Y * 0.2, face(fwd)));
            }
        }
    }
    // Side consoles down both walls.
    for wall in [Wall::X0, Wall::X1] {
        for (p, inward) in along(g, wall, 0.7, 2.0, 0.6) {
            if p.z < fz + 1.0 || p.z > g.z1 - 1.0 {
                continue;
            }
            console(b, env, p, yaw_to(inward), 1.3);
            // A seat at each (a station, on a ship you can fly), facing it.
            let at = p + Vec3::new(inward.x, 0.0, inward.y) * 0.95;
            if env.helm && g.clear(at.xz(), 0.4) {
                seat(b, env, at, face(-inward));
                b.deck.stations.push((at, face(-inward)));
            }
        }
    }
}

fn ops(b: &mut Builder, env: &Env, g: &Geo, out: &mut Built) {
    let k = env.kit;
    let c = g.c();
    let t = Vec3::new(c.x, 0.0, c.y);
    let r = (g.w().min(g.l()) * 0.22).clamp(0.6, 1.6);
    b.mesh(Cylinder::new(r, 0.95), &k.panel, Transform::from_translation(t + Vec3::Y * 0.475));
    let e = b.mesh(Cylinder::new(r * 0.92, 0.02), &k.screen, Transform::from_translation(t + Vec3::Y * 0.96));
    glow(b, e);
    // (A station's helm room: the ops band takes the forward wall, and
    // nothing stands between the helm and it.)
    let helm = env.station && env.helm && b.deck.chairs.is_empty();
    if !helm {
        let e = b.mesh(Sphere::new(r * 0.4).mesh().ico(1).unwrap(), &k.screen2, Transform::from_translation(t + Vec3::Y * 1.7));
        b.c.entity(e).insert((NotShadowCaster, crate::ship::Spin(Vec3::Y * 0.3)));
    }
    b.deck.circles.push((c, r + 0.1));
    for wall in [Wall::X0, Wall::X1, Wall::Z0, Wall::Z1] {
        if helm && wall == Wall::Z0 {
            continue;
        }
        for (p, inward) in along(g, wall, 0.7, 1.8, 0.6) {
            console(b, env, p, yaw_to(inward), 1.2);
        }
    }
    post(out, g, t + Vec3::new(r + 0.7, 0.0, 0.0), face(Vec2::NEG_X), Role::Navigator);
    post(out, g, t + Vec3::new(-r - 0.7, 0.0, 0.3), face(Vec2::X), Role::Security);
}

/// A station's helm: a seat facing the ops table (the table is its
/// console), or before a console facing an Ancient machine.
fn station_helm(b: &mut Builder, env: &Env, g: &Geo, kind: Kind) {
    let c = g.c();
    let at = if kind == Kind::Ops {
        let r = (g.w().min(g.l()) * 0.22).clamp(0.6, 1.6);
        Vec3::new(c.x, 0.0, c.y + r + 0.8)
    } else {
        let at = Vec3::new(c.x, 0.0, g.z1 - 1.8);
        console(b, env, at - Vec3::Z * 1.0, 0.0, 1.4);
        at
    };
    seat(b, env, at, 0.0);
    b.deck.chairs.push(at);
}

fn bed(b: &mut Builder, env: &Env, at: Vec3, yaw: f32, bunk: bool) {
    let k = env.kit;
    match k.race {
        Race::Ixil | Race::Silent => {
            // A resting niche: a half-shell on the floor.
            let rot = Quat::from_rotation_y(yaw);
            b.mesh(Sphere::new(1.0).mesh().uv(16, 8), &k.style.trim, Transform::from_translation(at + Vec3::Y * 0.1).with_rotation(rot).with_scale(Vec3::new(1.1, 0.35, 0.5)));
            let h = (rot * Vec3::new(1.1, 0.0, 0.5)).abs();
            b.collide(at - Vec3::new(h.x, 0.0, h.z), at + Vec3::new(h.x, 0.5, h.z));
        }
        _ => {
            let levels: &[f32] = if bunk { &[0.45, 1.55] } else { &[0.45] };
            let (frame, pad) = (&k.metal, &k.fabric);
            for y in levels {
                bx(b, at, yaw, Vec3::new(0.0, y - 0.05, 0.0), Vec3::new(2.0, 0.1, 0.9), frame, false);
                bx(b, at, yaw, Vec3::new(0.0, y + 0.07, 0.0), Vec3::new(1.95, 0.14, 0.85), pad, false);
                bx(b, at, yaw, Vec3::new(-0.75, y + 0.19, 0.0), Vec3::new(0.4, 0.1, 0.6), &k.style.wall, false);
            }
            for s in [-1.0f32, 1.0] {
                bx(b, at, yaw, Vec3::new(s * 1.0, if bunk { 1.0 } else { 0.4 }, -0.4), Vec3::new(0.06, if bunk { 2.0 } else { 0.8 }, 0.06), frame, false);
            }
            let top = if bunk { 2.0 } else { 0.6 };
            let rot = Quat::from_rotation_y(yaw);
            let h = (rot * Vec3::new(1.0, 0.0, 0.45)).abs();
            b.collide(at - Vec3::new(h.x, 0.0, h.z), at + Vec3::new(h.x, top, h.z));
        }
    }
}

fn locker(b: &mut Builder, env: &Env, at: Vec3, yaw: f32) {
    let k = env.kit;
    if k.race == Race::Human {
        scene(b, &env.fa.locker, at, yaw, 1.0);
        let rot = Quat::from_rotation_y(yaw);
        let h = (rot * Vec3::new(0.3, 0.0, 0.3)).abs();
        b.collide(at - Vec3::new(h.x, 0.0, h.z), at + Vec3::new(h.x, 2.0, h.z));
    } else {
        bx(b, at, yaw, Vec3::new(0.0, 1.0, 0.0), Vec3::new(0.6, 2.0, 0.5), if k.race == Race::Vorr { &k.accent } else { &k.wall_alt }, true);
        bx(b, at, yaw, Vec3::new(0.0, 1.0, 0.26), Vec3::new(0.02, 1.8, 0.02), &k.metal, false);
    }
}

fn quarters(b: &mut Builder, env: &Env, g: &Geo, out: &mut Built, barracks: bool) {
    let k = env.kit;
    let bunk = k.race != Race::Ixil;
    if g.side != 0.0 {
        // Bunks end-on to the outer wall, lockers by the door.
        for (p, inward) in along(g, outer(g), 2.1, 1.3, 0.5) {
            bed(b, env, p, yaw_to(inward) + FRAC_PI_2, bunk);
        }
        for wall in [Wall::Z0, Wall::Z1] {
            for (p, inward) in along(g, wall, 0.5, 0.65, 0.5).into_iter().take(3) {
                if (p.x - g.inner()).abs() < 1.4 {
                    continue;
                }
                locker(b, env, p, yaw_to(inward));
            }
        }
    } else {
        // Rows across the hall, an aisle down the middle.
        for p in grid(g, 1.6, 2.4, 1.4, 1.0) {
            let yaw = if p.x < 0.0 { 0.0 } else { PI };
            bed(b, env, p, yaw + FRAC_PI_2, bunk);
        }
        for wall in [Wall::X0, Wall::X1] {
            for (p, inward) in along(g, wall, 0.5, 0.7, 0.8).into_iter().step_by(3) {
                locker(b, env, p, yaw_to(inward));
            }
        }
    }
    if barracks {
        // A weapons rack.
        if let Some((p, inward)) = along(g, Wall::Z1, 0.4, 1.6, 0.8).into_iter().next() {
            rack(b, env, p, yaw_to(inward));
        }
        let c = g.c();
        post(out, g, Vec3::new(c.x, 0.0, c.y), face(Vec2::Y), Role::Security);
    } else if rnd(g.seed, 3) < 0.4 {
        let c = g.c();
        post(out, g, Vec3::new(c.x, 0.0, c.y + 0.5), face(Vec2::X), Role::Worker);
    }
}

fn cabin(b: &mut Builder, env: &Env, g: &Geo, out: &mut Built) {
    let k = env.kit;
    let o = outer(g);
    let spots = along(g, o, 2.1, 2.4, 0.5);
    if let Some((p, inward)) = spots.first() {
        bed(b, env, *p, yaw_to(*inward) + FRAC_PI_2, false);
    }
    for (p, inward) in along(g, Wall::Z1, 0.6, 1.6, 0.6).into_iter().take(1) {
        bx(b, p, yaw_to(inward), Vec3::new(0.0, 0.74, 0.0), Vec3::new(1.2, 0.06, 0.6), &k.panel, true);
        let rot = Quat::from_rotation_y(yaw_to(inward));
        b.screen(p + rot * Vec3::new(0.0, 1.2, -0.27), Vec2::new(0.7, 0.45), &k.screen, rot);
    }
    for (p, inward) in along(g, Wall::Z0, 0.5, 0.7, 0.5).into_iter().take(1) {
        locker(b, env, p, yaw_to(inward));
    }
    if k.race == Race::Tessari {
        plant(b, env, Vec3::new(g.x0 + 0.5, 0.0, g.z1 - 0.5), 0.9);
    }
    let _ = out;
}

fn table(b: &mut Builder, env: &Env, at: Vec3, len: f32, benches: bool) {
    let k = env.kit;
    match k.race {
        Race::Tessari => {
            b.mesh(Cylinder::new(0.8, 0.06), &k.metal, Transform::from_translation(at + Vec3::Y * 0.74));
            b.mesh(Cylinder::new(0.12, 0.72), &k.metal, Transform::from_translation(at + Vec3::Y * 0.36));
            b.deck.circles.push((at.xz(), 0.85));
            for j in 0..4 {
                let a = j as f32 * FRAC_PI_2 + 0.4;
                let p = at + Vec3::new(a.cos(), 0.0, a.sin()) * 1.25;
                b.mesh(Cylinder::new(0.3, 0.45), &k.fabric, Transform::from_translation(p + Vec3::Y * 0.22));
            }
        }
        Race::Ixil | Race::Silent => {
            b.mesh(Sphere::new(0.7).mesh().ico(2).unwrap(), &k.style.trim, Transform::from_translation(at + Vec3::Y * 0.4).with_scale(Vec3::new(1.4, 0.6, 1.0)));
            b.deck.circles.push((at.xz(), 0.9));
        }
        _ => {
            b.solid(at + Vec3::new(-0.45, 0.72, -len * 0.5), at + Vec3::new(0.45, 0.78, len * 0.5), &k.panel, 1.0);
            b.boxed(at + Vec3::new(-0.08, 0.0, -0.08), at + Vec3::new(0.08, 0.72, 0.08), &k.metal, 1.0);
            b.collide(at + Vec3::new(-0.45, 0.0, -len * 0.5), at + Vec3::new(0.45, 0.78, len * 0.5));
            if benches {
                for s in [-1.0f32, 1.0] {
                    b.boxed(at + Vec3::new(s * 0.75 - 0.18, 0.42, -len * 0.5 + 0.1), at + Vec3::new(s * 0.75 + 0.18, 0.47, len * 0.5 - 0.1), &k.metal, 1.0);
                }
            }
        }
    }
}

fn mess(b: &mut Builder, env: &Env, g: &Geo, out: &mut Built) {
    let k = env.kit;
    let tl = if k.race == Race::Vorr { 4.0 } else { 2.4 };
    for (i, p) in grid(g, 1.5, 2.6, tl + 1.2, 1.2).into_iter().enumerate() {
        table(b, env, p, tl, true);
        if i == 0 || rnd(g.seed, i as i32) < 0.2 {
            // On the bench (where there are benches), facing the table.
            let at = p + Vec3::new(0.75, 0.0, 0.0);
            if matches!(k.race, Race::Tessari | Race::Ixil) {
                post(out, g, at + Vec3::X * 0.5, face(Vec2::NEG_X), Role::Passenger);
            } else {
                out.posts.push(Post { level: g.level, at: at - Vec3::X * crate::boarding::SEAT_REACH, yaw: face(Vec2::NEG_X), role: Role::Passenger, seated: true });
            }
        }
    }
    // A serving counter along one end.
    let wall = if g.side != 0.0 { outer(g) } else { Wall::Z1 };
    let spots = along(g, wall, 0.7, 0.9, 0.6);
    for (p, inward) in &spots {
        bx(b, *p, yaw_to(*inward), Vec3::new(0.0, 0.47, 0.0), Vec3::new(0.95, 0.94, 0.7), &k.panel, true);
    }
    if let Some((p, inward)) = spots.get(spots.len() / 2) {
        post(out, g, *p + Vec3::new(inward.x, 0.0, inward.y) * 0.9, face(-*inward), Role::Cook);
    }
}

fn galley(b: &mut Builder, env: &Env, g: &Geo, out: &mut Built) {
    let k = env.kit;
    for wall in [outer(g), Wall::Z0, Wall::Z1] {
        for (p, inward) in along(g, wall, 0.7, 0.9, 0.6) {
            let y = yaw_to(inward);
            bx(b, p, y, Vec3::new(0.0, 0.46, 0.0), Vec3::new(0.92, 0.92, 0.7), &k.panel, true);
            bx(b, p, y, Vec3::new(0.0, 1.7, -0.15), Vec3::new(0.92, 0.6, 0.4), &k.wall_alt, false);
            if rnd(g.seed, (p.z * 5.0) as i32) < 0.3 {
                let e = bx(b, p, y, Vec3::new(0.0, 0.93, 0.0), Vec3::new(0.5, 0.02, 0.4), &k.red, false);
                glow(b, e);
            }
        }
    }
    let c = g.c();
    post(out, g, Vec3::new(c.x, 0.0, c.y), face(Vec2::Y), Role::Cook);
}

fn medbay(b: &mut Builder, env: &Env, g: &Geo, out: &mut Built) {
    let k = env.kit;
    let o = if g.side != 0.0 { outer(g) } else { Wall::X0 };
    for (i, (p, inward)) in along(g, o, 2.0, 1.9, 0.6).into_iter().enumerate() {
        let y = yaw_to(inward);
        bx(b, p, y, Vec3::new(0.0, 0.38, 0.0), Vec3::new(0.85, 0.76, 1.95), &k.panel, true);
        bx(b, p, y, Vec3::new(0.0, 0.8, 0.0), Vec3::new(0.8, 0.1, 1.9), &k.fabric, false);
        // Scanner arch over the bed.
        for s in [-0.5f32, 0.5] {
            bx(b, p, y, Vec3::new(0.0, 1.05, s), Vec3::new(1.0, 0.08, 0.1), &k.metal, false);
        }
        let rot = Quat::from_rotation_y(y);
        b.screen(p + rot * Vec3::new(0.0, 1.0, 0.0), Vec2::new(0.6, 0.9), &k.screen2, rot * Quat::from_rotation_x(FRAC_PI_2));
        if i == 0 {
            post(out, g, p + rot * Vec3::new(0.9, 0.0, 0.3), face(-inward), Role::Doctor);
        }
    }
    for wall in [Wall::Z0, Wall::Z1] {
        for (p, inward) in along(g, wall, 0.5, 1.0, 0.6).into_iter().take(2) {
            bx(b, p, yaw_to(inward), Vec3::new(0.0, 0.95, 0.0), Vec3::new(0.9, 1.9, 0.45), &k.wall_alt, true);
            if k.race == Race::Human {
                scene(b, &env.fa.medkit, p + Vec3::Y * 1.0, yaw_to(inward), 1.0);
            }
        }
    }
}

/// The reactor at the middle, consoles round the walls.
/// The catwalk crossing a tall hall (from a level above): its height over
/// this floor and its half-width.
fn catwalk(env: &Env, g: &Geo) -> Option<(f32, f32)> {
    let here = env.spec.levels.get(g.level)?;
    for lv in env.spec.levels.iter().skip(g.level + 1) {
        let mut z = lv.z0;
        for (len, seg) in &lv.segs {
            if matches!(seg, Seg::Void) && (z - g.z0).abs() < 0.5 {
                return Some((lv.y - here.y, lv.cw));
            }
            z += len;
        }
    }
    None
}

fn engineering(b: &mut Builder, env: &Env, g: &Geo, out: &mut Built) {
    let k = env.kit;
    let mut c = g.c();
    let mut h = g.h;
    let r = (g.w().min(g.l()) * 0.16).clamp(0.45, 2.2);
    // A catwalk crosses overhead: the reactor stands beside it (or, with no
    // room, stops short under it).
    if let Some((y, cw)) = catwalk(env, g) {
        let x = cw + 0.6 + r * 1.4;
        if x + r * 1.4 + 0.3 < g.x1 {
            c.x = x;
        } else {
            h = h.min(y - 0.8);
        }
    }
    let at = Vec3::new(c.x, 0.0, c.y);
    match k.race {
        Race::Ixil | Race::Silent => {
            // A pulsing organ, veined, hung from the ceiling and rooted in the floor.
            let mat = k.reactor.clone();
            let e = b.mesh(Sphere::new(r * 1.2).mesh().ico(3).unwrap(), &mat, Transform::from_translation(at + Vec3::Y * h * 0.5).with_scale(Vec3::new(1.0, 1.4, 1.0)));
            b.c.entity(e).insert((NotShadowCaster, Pulse { material: mat.clone(), color: LinearRgba::rgb(1.0, 14.0, 3.0), speed: 1.3, min: 0.4, max: 1.2 }));
            for j in 0..8 {
                let a = j as f32 / 8.0 * TAU;
                let path = crate::meshes::spline(&[at + Vec3::new(a.cos() * r, h * 0.5, a.sin() * r), at + Vec3::new(a.cos() * r * 2.2, h * 0.3, a.sin() * r * 2.2), at + Vec3::new(a.cos() * r * 2.8, 0.0, a.sin() * r * 2.8)], 5);
                let radii = crate::meshes::profile(&[Vec2::splat(0.22), Vec2::splat(0.15), Vec2::splat(0.25)], path.len());
                b.mesh(crate::meshes::tube(&path, &radii, 8), &k.style.trim, Transform::default());
            }
            b.deck.circles.push((c, r * 1.4));
        }
        _ => {
            let col = match k.race {
                Race::Vorr => LinearRgba::rgb(9.0, 3.0, 0.6),
                Race::Tessari => LinearRgba::rgb(2.0, 9.0, 8.0),
                Race::Ancient => LinearRgba::rgb(0.2, 1.0, 0.9),
                _ => LinearRgba::rgb(1.5, 4.0, 9.0),
            };
            let mat = k.reactor.clone();
            let core_h = h.min(12.0);
            let e = b.mesh(Cylinder::new(r * 0.6, core_h), &mat, Transform::from_translation(at + Vec3::Y * core_h * 0.5));
            b.c.entity(e).insert((NotShadowCaster, Pulse { material: mat.clone(), color: col, speed: 2.0, min: 0.5, max: 1.15 }));
            let mut y = 0.3;
            while y < core_h {
                b.mesh(Torus::new(r * 0.75, r), &k.metal, Transform::from_translation(at + Vec3::Y * y));
                y += 0.8;
            }
            for j in 0..6 {
                let a = j as f32 / 6.0 * TAU;
                b.mesh(Cylinder::new(0.05, core_h), &k.metal, Transform::from_translation(at + Vec3::new(a.cos() * r * 0.88, core_h * 0.5, a.sin() * r * 0.88)));
            }
            b.deck.circles.push((c, r + 0.15));
            if env.lit {
                b.point_light(at + Vec3::Y * 1.5, Color::from(col * 0.1), 60_000.0, r * 6.0 + 4.0, false);
            }
        }
    }
    // Plumbing overhead, consoles and drums round the walls.
    if k.race != Race::Ixil && h < 6.0 {
        for (i, x) in [g.x0 + 0.4, g.x1 - 0.4].into_iter().enumerate() {
            b.mesh(Cylinder::new(0.1 + i as f32 * 0.04, g.l() - 0.4), &k.metal, Transform::from_xyz(x, h - 0.3, c.y).with_rotation(Quat::from_rotation_x(FRAC_PI_2)));
        }
    }
    let mut first = true;
    for wall in [Wall::X0, Wall::X1, Wall::Z0, Wall::Z1] {
        for (j, (p, inward)) in along(g, wall, 0.7, 1.8, 0.7).into_iter().enumerate() {
            if (Vec2::new(p.x, p.z) - c).length() < r * 1.6 + 0.8 {
                continue;
            }
            if j % 2 == 0 {
                console(b, env, p, yaw_to(inward), 1.3);
                if first {
                    let rot = Quat::from_rotation_y(yaw_to(inward));
                    post(out, g, p + rot * Vec3::new(0.0, 0.0, 0.9), face(-inward), Role::Engineer);
                    first = false;
                }
            } else if k.race == Race::Human || k.race == Race::Vorr {
                scene(b, &env.fa.barrel, p, 0.0, 1.0);
                b.deck.circles.push((p.xz(), 0.4));
            }
        }
    }
}

fn cargo(b: &mut Builder, env: &Env, g: &Geo, storage: bool) {
    let k = env.kit;
    match k.race {
        Race::Ixil | Race::Silent => {
            // Sacs of whatever they take, stuck to the walls.
            for wall in [Wall::X0, Wall::X1, Wall::Z0, Wall::Z1] {
                for (p, _) in along(g, wall, 1.0, 1.3, 0.7) {
                    let s = 0.6 + rnd(g.seed, (p.x * 3.0 + p.z * 7.0) as i32) * 0.5;
                    b.mesh(Sphere::new(s).mesh().ico(2).unwrap(), &k.fabric, Transform::from_translation(p + Vec3::Y * s * 0.9).with_scale(Vec3::new(1.0, 1.3, 1.0)));
                    b.deck.circles.push((p.xz(), s));
                }
            }
        }
        _ => {
            // Stacks against the walls; the middle stays an aisle (halls get rows).
            for wall in [Wall::X0, Wall::X1, Wall::Z0, Wall::Z1] {
                if g.side != 0.0 && wall == inner(g) {
                    continue;
                }
                for (p, inward) in along(g, wall, 1.1, 1.25, 0.6) {
                    let hgt = 1.0 + (rnd(g.seed, (p.x * 5.0 + p.z * 3.0) as i32) * 2.0).floor();
                    if storage && k.race == Race::Human {
                        scene(b, &env.fa.shelves, p, yaw_to(inward), 1.0);
                        b.collide(p - Vec3::new(0.55, 0.0, 0.55), p + Vec3::new(0.55, 2.4, 0.55));
                    } else {
                        b.crates(p - Vec3::new(0.55, 0.0, 0.55), p + Vec3::new(0.55, hgt.min(g.h - 0.4), 0.55), env.mats, true);
                    }
                }
            }
            if g.side == 0.0 {
                for p in grid(g, 2.8, 3.2, 3.2, 1.6) {
                    b.crates(p - Vec3::new(1.1, 0.0, 1.1), p + Vec3::new(1.1, 2.0, 1.1), env.mats, true);
                }
            }
        }
    }
}

/// A big hold: freight containers in rows, a gantry overhead.
fn hold(b: &mut Builder, env: &Env, g: &Geo) {
    let k = env.kit;
    if k.race == Race::Ixil {
        return cocoons(b, env, g);
    }
    let mut rows = grid(g, 2.0, 4.2, 7.0, 2.6);
    if rows.is_empty() || g.w() < 10.0 {
        // A narrow hold: one row of containers down one side, the aisle
        // down the other.
        rows = along(g, Wall::X0, 2.5, 7.0, 2.6).into_iter().map(|(p, _)| p).collect();
    }
    for (i, p) in rows.iter().enumerate() {
        let tiers = 1 + (rnd(g.seed, i as i32) * (g.h / 2.8).min(3.0)) as i32;
        for t in 0..tiers {
            let mat = if (i as i32 + t) % 3 == 0 { &k.accent } else if (i as i32 + t) % 3 == 1 { &k.wall_alt } else { &k.hull_dark };
            b.boxed(*p + Vec3::new(-1.25, t as f32 * 2.65, -2.9), *p + Vec3::new(1.25, t as f32 * 2.65 + 2.55, 2.9), mat, 2.0);
            // Container doors and ribs.
            for z in [-2.9f32, 2.9] {
                b.boxed(*p + Vec3::new(-1.2, t as f32 * 2.65 + 0.1, z - 0.04), *p + Vec3::new(1.2, t as f32 * 2.65 + 2.45, z + 0.04), &k.metal, 1.0);
            }
        }
        b.collide(*p + Vec3::new(-1.25, 0.0, -2.9), *p + Vec3::new(1.25, tiers as f32 * 2.65, 2.9));
    }
    // The overhead gantry crane.
    if g.h > 5.0 {
        let y = g.h - 1.2;
        for x in [g.x0 + 0.6, g.x1 - 0.6] {
            b.boxed(Vec3::new(x - 0.25, y - 0.4, g.z0 + 0.3), Vec3::new(x + 0.25, y, g.z1 - 0.3), &k.hazard, 2.0);
        }
        // (Its bridge and trolley only where no catwalk crosses: they'd
        // hang across it.)
        if catwalk(env, g).is_none() {
            let z = g.z0 + g.l() * (0.3 + rnd(g.seed, 9) * 0.4);
            b.boxed(Vec3::new(g.x0 + 0.6, y - 0.9, z - 0.4), Vec3::new(g.x1 - 0.6, y - 0.4, z + 0.4), &k.hazard, 2.0);
            b.boxed(Vec3::new(-0.6, y - 1.6, z - 0.6), Vec3::new(0.6, y - 0.9, z + 0.6), &k.metal, 1.0);
            b.mesh(Cylinder::new(0.03, 3.0), &k.metal, Transform::from_xyz(0.0, y - 3.1, z));
        }
    }
    // Floor markings down the aisle.
    let mut z = g.z0 + 1.0;
    while z < g.z1 - 1.0 {
        for s in [-1.0f32, 1.0] {
            b.boxed(Vec3::new(s * 1.3 - 0.06, 0.0, z), Vec3::new(s * 1.3 + 0.06, 0.012, z + 1.0), &k.hazard, 1.0);
        }
        z += 2.0;
    }
}

/// A wall rack of rifles: each stands upright in its own slot, butt on the
/// shelf, barrel in a clip at the top, magazine toward the room; and each
/// can be taken (F, like any pickup: it's a carbine in your hands).
fn rack(b: &mut Builder, env: &Env, at: Vec3, yaw: f32) {
    let k = env.kit;
    bx(b, at, yaw, Vec3::new(0.0, 1.0, -0.05), Vec3::new(1.4, 2.0, 0.1), &k.metal, true);
    // The butt shelf, the clip bar, and a lip at the shelf's front.
    bx(b, at, yaw, Vec3::new(0.0, 0.33, 0.12), Vec3::new(1.3, 0.04, 0.26), &k.metal, false);
    bx(b, at, yaw, Vec3::new(0.0, 0.38, 0.245), Vec3::new(1.3, 0.08, 0.02), &k.metal, false);
    bx(b, at, yaw, Vec3::new(0.0, 1.3, 0.07), Vec3::new(1.3, 0.05, 0.05), &k.metal, false);
    let rot = Quat::from_rotation_y(yaw);
    // The rifle model's barrel runs along its -X, its magazine down -Y:
    // barrel up, magazine out into the room, its flat side along the rack.
    let stand = rot * Quat::from_mat3(&Mat3::from_cols(Vec3::NEG_Y, Vec3::NEG_Z, Vec3::X));
    for j in 0..4 {
        // (Butt 0.3 below the model's origin, on the shelf.)
        let p = at + rot * Vec3::new(-0.48 + j as f32 * 0.32, 0.35 + 0.3 * 0.95, 0.2);
        let e = b.spawn((SceneRoot(env.fa.rifle.clone()), Transform::from_translation(p).with_rotation(stand).with_scale(Vec3::splat(0.95))));
        b.c.entity(e).insert(crate::loot::Loot { kind: crate::loot::LootKind::Carbine, label: "TAKE RIFLE FROM THE RACK" });
    }
}

fn armory(b: &mut Builder, env: &Env, g: &Geo, out: &mut Built) {
    let k = env.kit;
    for wall in [Wall::X0, Wall::X1, Wall::Z0, Wall::Z1] {
        if g.side != 0.0 && wall == inner(g) {
            continue;
        }
        for (p, inward) in along(g, wall, 0.4, 1.6, 0.7) {
            rack(b, env, p, yaw_to(inward));
        }
    }
    let c = g.c();
    let t = Vec3::new(c.x, 0.0, c.y);
    if g.w() > 3.2 {
        b.solid(t + Vec3::new(-0.5, 0.0, -1.0), t + Vec3::new(0.5, 0.9, 1.0), &k.panel, 1.0);
        scene(b, &env.fa.ammo, t + Vec3::Y * 0.9, 0.3, 1.0);
    }
    post(out, g, t + Vec3::new(0.9, 0.0, 0.0), face(Vec2::NEG_X), Role::Security);
}

fn tank(b: &mut Builder, env: &Env, at: Vec3, h: f32, specimen: Option<usize>) {
    let k = env.kit;
    b.mesh(Cylinder::new(0.6, 0.3), &k.metal, Transform::from_translation(at + Vec3::Y * 0.15));
    b.mesh(Cylinder::new(0.6, 0.3), &k.metal, Transform::from_translation(at + Vec3::Y * (h - 0.15)));
    let e = b.mesh(Cylinder::new(0.5, h - 0.6).mesh().resolution(24).build(), &k.water, Transform::from_translation(at + Vec3::Y * h * 0.5));
    b.c.entity(e).insert((NotShadowCaster, bevy::light::NotShadowReceiver));
    if let Some(i) = specimen {
        scene(b, &env.fa.specimens[i % 3], at + Vec3::Y * 0.5, i as f32, 0.45);
    }
    b.deck.circles.push((at.xz(), 0.65));
}

fn lab(b: &mut Builder, env: &Env, g: &Geo, out: &mut Built) {
    let k = env.kit;
    for (i, p) in grid(g, 1.7, 2.6, 2.4, 1.0).into_iter().enumerate() {
        if i % 3 == 2 {
            tank(b, env, p, (g.h - 0.3).min(2.6), Some(i + g.seed as usize));
            let e = b.c.spawn((Transform::from_translation(p + Vec3::Y * 1.3), Visibility::default(), Scannable::new("SPECIMEN", "Something preserved for study. It has been studied a great deal.", 0.8), ChildOf(b.parent))).id();
            let _ = e;
        } else {
            b.solid(p + Vec3::new(-0.5, 0.0, -0.9), p + Vec3::new(0.5, 0.9, 0.9), &k.panel, 1.0);
            b.screen(p + Vec3::new(0.0, 1.25, 0.0), Vec2::new(0.8, 0.45), &k.screen, Quat::from_rotation_y(FRAC_PI_2));
        }
    }
    let o = if g.side != 0.0 { outer(g) } else { Wall::X1 };
    for (p, inward) in along(g, o, 0.7, 1.8, 0.7) {
        console(b, env, p, yaw_to(inward), 1.3);
    }
    let c = g.c();
    post(out, g, Vec3::new(c.x, 0.0, c.y + 1.2), face(Vec2::NEG_Y), Role::Doctor);
}

fn plant(b: &mut Builder, env: &Env, at: Vec3, s: f32) {
    let k = env.kit;
    b.mesh(Cylinder::new(0.3 * s, 0.5 * s), &k.metal, Transform::from_translation(at + Vec3::Y * 0.25 * s));
    for j in 0..5 {
        let a = j as f32 * 1.3;
        b.mesh(Cone { radius: 0.12 * s, height: 0.9 * s }, &k.plant, Transform::from_translation(at + Vec3::new(a.cos() * 0.12 * s, 0.9 * s, a.sin() * 0.12 * s)).with_rotation(Quat::from_rotation_z(a.cos() * 0.4) * Quat::from_rotation_x(a.sin() * 0.4)));
    }
    b.deck.circles.push((at.xz(), 0.32 * s));
}

fn lounge(b: &mut Builder, env: &Env, g: &Geo, out: &mut Built) {
    let k = env.kit;
    // Sofas facing out of the windows (or round the hall's walls).
    let walls: Vec<Wall> = if g.side != 0.0 { vec![outer(g)] } else { vec![Wall::X0, Wall::X1] };
    for wall in walls {
        for (i, (p, inward)) in along(g, wall, 1.0, 2.6, 0.8).into_iter().enumerate() {
            let at = p + Vec3::new(inward.x, 0.0, inward.y) * 1.0;
            let y = yaw_to(inward);
            bx(b, at, y, Vec3::new(0.0, 0.22, 0.0), Vec3::new(1.8, 0.44, 0.8), &k.fabric, true);
            bx(b, at, y, Vec3::new(0.0, 0.6, 0.35), Vec3::new(1.8, 0.6, 0.18), &k.fabric, false);
            if i % 2 == 0 {
                sit(out, g, at, face(-inward), Role::Passenger);
            }
        }
    }
    for wall in [Wall::Z0, Wall::Z1] {
        for (p, _) in along(g, wall, 0.7, 2.0, 0.8).into_iter().take(2) {
            plant(b, env, p, 1.2);
        }
    }
    if g.side == 0.0 {
        for p in grid(g, 3.0, 3.6, 3.6, 1.5) {
            table(b, env, p, 1.2, false);
        }
    }
}

fn garden(b: &mut Builder, env: &Env, g: &Geo) {
    let k = env.kit;
    for (i, p) in grid(g, 1.4, 2.4, 3.2, 1.0).into_iter().enumerate() {
        b.solid(p + Vec3::new(-0.7, 0.0, -1.3), p + Vec3::new(0.7, 0.55, 1.3), &k.metal, 1.0);
        b.boxed(p + Vec3::new(-0.62, 0.55, -1.22), p + Vec3::new(0.62, 0.62, 1.22), &k.soil, 1.0);
        for j in 0..6 {
            let q = p + Vec3::new((j % 2) as f32 * 0.6 - 0.3, 0.62, (j / 2) as f32 * 0.8 - 0.8);
            let s = 0.6 + rnd(g.seed, i as i32 * 9 + j) * 0.8;
            if k.race == Race::Tessari && j % 3 == 0 {
                // Tall slender fronds with pale glowing tips.
                b.mesh(Cylinder::new(0.03, s * 2.0), &k.plant, Transform::from_translation(q + Vec3::Y * s));
                let e = b.mesh(Sphere::new(0.08).mesh().ico(3).unwrap(), &k.floor_glow, Transform::from_translation(q + Vec3::Y * s * 2.0));
                glow(b, e);
            } else {
                b.mesh(Sphere::new(0.25 * s).mesh().ico(1).unwrap(), &k.plant, Transform::from_translation(q + Vec3::Y * 0.2 * s).with_scale(Vec3::new(1.0, 1.3, 1.0)));
            }
        }
        if env.lit && g.h < 6.0 {
            let e = b.boxed(p + Vec3::new(-0.6, g.h - 0.08, -1.2), p + Vec3::new(0.6, g.h - 0.02, 1.2), &k.strip, 1.0);
            glow(b, e);
        }
    }
    if k.race == Race::Tessari {
        // A still pool at the end.
        let c = g.c();
        let at = Vec3::new(c.x, 0.0, g.z1 - 1.6);
        b.mesh(Cylinder::new(1.0, 0.25), &k.metal, Transform::from_translation(at + Vec3::Y * 0.12));
        b.mesh(Cylinder::new(0.9, 0.02), &k.water, Transform::from_translation(at + Vec3::Y * 0.24));
        b.deck.circles.push((at.xz(), 1.0));
    }
}

fn brig(b: &mut Builder, env: &Env, g: &Geo) {
    let k = env.kit;
    // Cells along the outer wall: bars in front, a bench inside.
    let o = if g.side != 0.0 { g.outer() } else { g.x1 };
    let s = if g.side < 0.0 { -1.0 } else { 1.0 };
    let bar_x = o - s * 2.0;
    let n = ((g.l() - 0.4) / 2.2).floor().max(1.0) as i32;
    for i in 0..=n {
        let z = g.z0 + 0.2 + i as f32 * (g.l() - 0.4) / n as f32;
        let (xa, xb) = ((o).min(bar_x), (o).max(bar_x));
        b.solid(Vec3::new(xa, 0.0, z - 0.05), Vec3::new(xb, g.h, z + 0.05), &k.style.wall, 2.0);
    }
    let mut z = g.z0 + 0.25;
    while z < g.z1 - 0.2 {
        b.mesh(Cylinder::new(0.025, g.h), &k.metal, Transform::from_xyz(bar_x, g.h * 0.5, z));
        z += 0.18;
    }
    b.collide(Vec3::new(bar_x - 0.04, 0.0, g.z0), Vec3::new(bar_x + 0.04, g.h, g.z1));
    for i in 0..n {
        let zc = g.z0 + 0.2 + (i as f32 + 0.5) * (g.l() - 0.4) / n as f32;
        b.boxed(Vec3::new(o - s * 0.6 - 0.3, 0.45, zc - 0.8), Vec3::new(o - s * 0.6 + 0.3, 0.5, zc + 0.8), &k.metal, 1.0);
    }
}

/// A gun's breech: the barrel goes out through the outer wall (the turret
/// is on the hull outside), a loader and shell racks beside it.
fn gunnery(b: &mut Builder, env: &Env, g: &Geo, out: &mut Built) {
    let k = env.kit;
    let c = g.c();
    let s = if g.side != 0.0 { g.side } else { 1.0 };
    let o = if g.side != 0.0 { g.outer() } else { g.x1 };
    let len = (o - c.x).abs() - 0.2;
    let at = Vec3::new(c.x + s * len * 0.25, 1.3, c.y);
    b.mesh(Cylinder::new(0.75, len * 0.7).mesh().resolution(16).build(), &k.metal, Transform::from_translation(at).with_rotation(Quat::from_rotation_z(FRAC_PI_2)));
    b.mesh(Cylinder::new(0.95, 0.6), &k.accent, Transform::from_translation(Vec3::new(c.x - s * len * 0.05, 1.3, c.y)).with_rotation(Quat::from_rotation_z(FRAC_PI_2)));
    b.collide(Vec3::new(c.x.min(o), 0.0, c.y - 1.0), Vec3::new(c.x.max(o), 2.2, c.y + 1.0));
    for wall in [Wall::Z0, Wall::Z1] {
        for (p, inward) in along(g, wall, 0.6, 1.0, 0.6) {
            let y = yaw_to(inward);
            bx(b, p, y, Vec3::new(0.0, 0.9, 0.0), Vec3::new(0.9, 1.8, 0.55), &k.metal, true);
            for j in 0..3 {
                bx(b, p, y, Vec3::new(0.0, 0.4 + j as f32 * 0.55, 0.2), Vec3::new(0.75, 0.18, 0.18), &k.hazard, false);
            }
        }
    }
    let e = b.mesh(Sphere::new(0.08).mesh().ico(3).unwrap(), &k.red, Transform::from_xyz(c.x, g.h - 0.2, c.y));
    b.c.entity(e).insert((NotShadowCaster, Blinker { period: 1.6, phase: c.y, duty: 0.5 }));
    post(out, g, Vec3::new(c.x - s * 0.8, 0.0, c.y + 1.4), face(Vec2::new(s, 0.0)), Role::Security);
}

fn shrine(b: &mut Builder, env: &Env, g: &Geo, out: &mut Built) {
    let k = env.kit;
    let c = g.c();
    let at = Vec3::new(c.x, 0.0, c.y);
    let r = (g.w().min(g.l()) * 0.22).clamp(1.0, 4.0);
    b.mesh(Cylinder::new(r + 0.3, 0.3), &k.metal, Transform::from_translation(at + Vec3::Y * 0.15));
    b.mesh(Cylinder::new(r, 0.02), &k.water, Transform::from_translation(at + Vec3::Y * 0.3));
    // You walk round the pool, not through it (wading, your feet were
    // under its surface, which reads as the floor).
    b.deck.circles.push((at.xz(), r + 0.3));
    let orb = k.floor_glow.clone();
    let e = b.mesh(Sphere::new(0.35).mesh().ico(3).unwrap(), &orb, Transform::from_translation(at + Vec3::Y * (g.h * 0.45).min(5.0)));
    b.c.entity(e).insert(NotShadowCaster);
    if env.lit {
        b.point_light(at + Vec3::Y * (g.h * 0.45).min(5.0), k.light, k.lumens, r * 4.0 + 6.0, false);
    }
    // Slender columns in a ring round it.
    let n = 8;
    for j in 0..n {
        let a = j as f32 / n as f32 * TAU;
        let p = at + Vec3::new(a.cos(), 0.0, a.sin()) * (r + 1.8);
        if !g.clear(p.xz(), 0.4) || p.x < g.x0 + 0.5 || p.x > g.x1 - 0.5 || p.z < g.z0 + 0.5 || p.z > g.z1 - 0.5 {
            continue;
        }
        b.mesh(Cylinder::new(0.14, g.h), &k.metal, Transform::from_translation(p + Vec3::Y * g.h * 0.5));
        b.deck.circles.push((p.xz(), 0.2));
    }
    // Low benches facing the pool.
    for wall in [Wall::X0, Wall::X1] {
        for (p, inward) in along(g, wall, 0.6, 2.4, 0.8) {
            bx(b, p, yaw_to(inward) + FRAC_PI_2, Vec3::new(0.0, 0.22, 0.0), Vec3::new(1.6, 0.44, 0.5), &k.fabric, true);
        }
    }
    post(out, g, at + Vec3::new(0.0, 0.0, r + 0.8), face(Vec2::NEG_Y), Role::Passenger);
}

/// Ixil cocoon walls: what they keep. Some of it still breathes.
fn cocoons(b: &mut Builder, env: &Env, g: &Geo) {
    let k = env.kit;
    let mut n = 0;
    let walls: Vec<Wall> = if g.side != 0.0 { vec![outer(g), Wall::Z0, Wall::Z1] } else { vec![Wall::X0, Wall::X1] };
    for wall in walls {
        for (p, inward) in along(g, wall, 0.7, 1.15, 0.6) {
            let y = yaw_to(inward);
            let rot = Quat::from_rotation_y(y);
            let c = p + rot * Vec3::new(0.0, 1.15, -0.1);
            b.mesh(Sphere::new(1.0).mesh().uv(14, 10), &k.fabric, Transform::from_translation(c).with_rotation(rot * Quat::from_rotation_x(-0.15)).with_scale(Vec3::new(0.48, 1.15, 0.42)));
            // The shape inside, pressed against the membrane.
            b.mesh(Capsule3d::new(0.17, 0.95).mesh().build(), &k.flesh, Transform::from_translation(c + rot * Vec3::new(0.0, 0.0, 0.16)).with_rotation(rot));
            // Webbing up to the ceiling.
            b.mesh(Cylinder::new(0.06, (g.h - 2.2).max(0.3)), &k.style.trim, Transform::from_translation(p + Vec3::Y * (2.2 + (g.h - 2.2) * 0.5)));
            let rr = (rot * Vec3::new(0.45, 0.0, 0.4)).abs();
            b.collide(p - Vec3::new(rr.x, 0.0, rr.z), p + Vec3::new(rr.x, 2.3, rr.z));
            if n % 7 == 3 {
                let e = b.c.spawn((Transform::from_translation(c), Visibility::default(), Scannable::new("COCOON", "A human, sealed in. Heartbeat: 9 per minute. Still alive.", 0.6), ChildOf(b.parent))).id();
                let _ = e;
            }
            n += 1;
        }
    }
    if g.side == 0.0 {
        // Free-standing clusters down the hall too.
        for p in grid(g, 3.0, 4.0, 4.0, 1.6) {
            for j in 0..3 {
                let a = j as f32 / 3.0 * TAU;
                let c = p + Vec3::new(a.cos() * 0.55, 1.15, a.sin() * 0.55);
                b.mesh(Sphere::new(1.0).mesh().uv(14, 10), &k.fabric, Transform::from_translation(c).with_scale(Vec3::new(0.45, 1.1, 0.42)));
                b.mesh(Capsule3d::new(0.16, 0.9).mesh().build(), &k.flesh, Transform::from_translation(c + Vec3::new(a.cos() * 0.15, 0.0, a.sin() * 0.15)));
            }
            b.mesh(Cylinder::new(0.18, g.h), &k.style.trim, Transform::from_translation(p + Vec3::Y * g.h * 0.5));
            b.deck.circles.push((p.xz(), 1.1));
        }
    }
}

fn hatchery(b: &mut Builder, env: &Env, g: &Geo) {
    let k = env.kit;
    for (i, p) in grid(g, 1.6, 2.2, 2.2, 0.9).into_iter().enumerate() {
        b.mesh(Sphere::new(0.8).mesh().ico(2).unwrap(), &k.style.floor, Transform::from_translation(p).with_scale(Vec3::new(1.0, 0.35, 1.0)));
        for j in 0..4 {
            let a = j as f32 * 1.7 + i as f32;
            let s = 0.25 + rnd(g.seed, i as i32 * 5 + j) * 0.15;
            let e = b.mesh(Sphere::new(s).mesh().uv(12, 8), &k.water, Transform::from_translation(p + Vec3::new(a.cos() * 0.35, 0.3 + s, a.sin() * 0.35)).with_scale(Vec3::new(1.0, 1.35, 1.0)));
            b.c.entity(e).insert(NotShadowCaster);
        }
        b.deck.circles.push((p.xz(), 0.75));
        if env.lit && i % 3 == 0 {
            b.point_light(p + Vec3::Y * 0.8, Color::srgb(0.4, 1.0, 0.5), 4_000.0, 3.0, false);
        }
    }
}

fn throne(b: &mut Builder, env: &Env, g: &Geo, out: &mut Built) {
    let k = env.kit;
    let c = g.c();
    // The throne at the far end, a processional way to it.
    let at = Vec3::new(c.x, 0.0, g.z1 - 3.0);
    b.mesh(Cylinder::new(2.6, 0.6), &k.style.trim, Transform::from_translation(at + Vec3::Y * 0.3));
    b.mesh(Cylinder::new(1.8, 0.6), &k.style.trim, Transform::from_translation(at + Vec3::Y * 0.9));
    b.deck.circles.push((at.xz(), 2.6));
    // The seat: a high-backed spine, ribs arching over it.
    b.mesh(Cuboid::new(1.2, 0.5, 1.0), &k.hull_dark, Transform::from_translation(at + Vec3::new(0.0, 1.45, 0.2)));
    for j in 0..7 {
        let y = 1.8 + j as f32 * 0.6;
        b.mesh(Torus::new(0.55 - j as f32 * 0.04, 0.68 - j as f32 * 0.04), &k.bone, Transform::from_translation(at + Vec3::new(0.0, y, 0.75)).with_rotation(Quat::from_rotation_x(FRAC_PI_2)).with_scale(Vec3::new(1.2, 1.0, 0.6)));
    }
    for s in [-1.0f32, 1.0] {
        let path = crate::meshes::spline(&[at + Vec3::new(s * 0.8, 1.2, 0.8), at + Vec3::new(s * 1.8, 4.5, 0.3), at + Vec3::new(s * 1.0, 7.0, -1.5)], 6);
        let radii = crate::meshes::profile(&[Vec2::splat(0.3), Vec2::splat(0.2), Vec2::splat(0.03)], path.len());
        b.mesh(crate::meshes::tube(&path, &radii, 8), &k.bone, Transform::default());
    }
    // Pillars down the hall.
    let mut z = g.z0 + 3.0;
    while z < g.z1 - 6.0 {
        for s in [-1.0f32, 1.0] {
            let p = Vec3::new(c.x + s * (g.w() * 0.32).max(2.0), 0.0, z);
            b.mesh(Cylinder::new(0.4, g.h).mesh().resolution(10).build(), &k.hull_dark, Transform::from_translation(p + Vec3::Y * g.h * 0.5).with_scale(Vec3::new(1.0, 1.0, 0.6)));
            let e = b.mesh(Sphere::new(0.2).mesh().ico(3).unwrap(), &k.floor_glow, Transform::from_translation(p + Vec3::Y * 2.0));
            glow(b, e);
            b.deck.circles.push((p.xz(), 0.45));
        }
        z += 4.0;
    }
    let e = b.c.spawn((Transform::from_translation(at + Vec3::Y * 2.0), Visibility::default(), Scannable::new("THE QUEEN'S SEAT", "Warm. Whatever sits here left it recently, and will be back.", 2.0), ChildOf(b.parent))).id();
    let _ = e;
    post(out, g, at + Vec3::new(1.8, 0.0, -3.0), face(Vec2::NEG_Y), Role::Security);
    post(out, g, at + Vec3::new(-1.8, 0.0, -3.0), face(Vec2::NEG_Y), Role::Security);
}

/// The Ancients' stasis vaults: great sealed coffers in rows, a few cracked
/// open, and their dead.
fn vault(b: &mut Builder, env: &Env, g: &Geo) {
    let k = env.kit;
    let flesh = crate::derelict::Flesh { hide: k.flesh.clone(), pale: k.fabric.clone(), bone: k.bone.clone() };
    let mut dead = 0;
    for (i, p) in grid(g, 4.0, 6.5, 11.0, 3.2).into_iter().enumerate() {
        b.solid(p + Vec3::new(-2.2, 0.0, -4.5), p + Vec3::new(2.2, 2.6, 4.5), &k.hull_dark, 4.0);
        let lid = if rnd(g.seed, i as i32) < 0.3 { Quat::from_rotation_z(0.5) } else { Quat::IDENTITY };
        b.mesh(Cuboid::new(4.6, 0.5, 9.2), &k.style.trim, Transform::from_translation(p + Vec3::new(0.0, 2.85, 0.0)).with_rotation(lid));
        let e = b.boxed(p + Vec3::new(-2.25, 1.2, -4.0), p + Vec3::new(2.25, 1.3, 4.0), &k.floor_glow, 1.0);
        glow(b, e);
        if rnd(g.seed, i as i32 + 50) < 0.35 && dead < 2 {
            let q = p + Vec3::new(3.4, 0.0, 0.0);
            if g.clear(q.xz(), 2.0) && q.x < g.x1 - 2.0 {
                let d = crate::derelict::drifter(b, &flesh, g.seed.wrapping_add(i as u32));
                b.c.entity(d).insert(Transform::from_translation(q + Vec3::Y * 2.0).with_rotation(Quat::from_rotation_y(rnd(g.seed, i as i32 + 9) * TAU) * Quat::from_rotation_z(FRAC_PI_2)));
                dead += 1;
            }
        }
    }
    let c = g.c();
    let e = b.c.spawn((Transform::from_translation(Vec3::new(c.x, 2.0, c.y)), Visibility::default(), Scannable::new("STASIS VAULT", "Sealed coffers, each big enough for one of them. Most are still cold. Some are open from the inside.", 6.0), ChildOf(b.parent))).id();
    let _ = e;
}

/// Ancient machinery, dead for longer than people have had fire.
fn machine(b: &mut Builder, env: &Env, g: &Geo) {
    let k = env.kit;
    let c = g.c();
    let at = Vec3::new(c.x, 0.0, c.y);
    let r = (g.w().min(g.l()) * 0.3).clamp(2.0, 12.0);
    for j in 0..3 {
        let y = g.h * (0.25 + j as f32 * 0.25);
        b.mesh(Torus::new(r - 0.6 - j as f32 * 0.5, r - j as f32 * 0.5).mesh().major_resolution(48).build(), &k.style.trim, Transform::from_translation(at + Vec3::Y * y).with_rotation(Quat::from_rotation_x(0.2 * j as f32)));
    }
    b.mesh(Cylinder::new(r * 0.25, g.h), &k.hull_dark, Transform::from_translation(at + Vec3::Y * g.h * 0.5));
    b.deck.circles.push((c, r * 0.3));
    let e = b.mesh(Sphere::new(r * 0.18).mesh().ico(3).unwrap(), &k.floor_glow, Transform::from_translation(at + Vec3::Y * g.h * 0.5));
    glow(b, e);
    // Conduits like ribs down the walls.
    for wall in [Wall::X0, Wall::X1] {
        for (p, _) in along(g, wall, 1.2, 4.0, 1.5) {
            b.mesh(Cylinder::new(0.5, g.h), &k.style.trim, Transform::from_translation(p + Vec3::Y * g.h * 0.5));
            b.deck.circles.push((p.xz(), 0.55));
        }
    }
    let parent = b.parent;
    b.c.spawn((Transform::from_translation(at + Vec3::Y * 2.0), Visibility::default(), Scannable::new("UNKNOWN MECHANISM", "No power, no moving parts that you can find. Your scanner reads it as one continuous object, grown rather than built.", r), ChildOf(parent)));
}

fn airlock_room(b: &mut Builder, env: &Env, g: &Geo) {
    let k = env.kit;
    for wall in [Wall::Z0, Wall::Z1] {
        for (p, inward) in along(g, wall, 0.5, 0.8, 0.6) {
            if k.race == Race::Human || k.race == Race::Vorr {
                bx(b, p, yaw_to(inward), Vec3::new(0.0, 1.0, 0.0), Vec3::new(0.7, 2.0, 0.5), &k.wall_alt, true);
                let e = bx(b, p, yaw_to(inward), Vec3::new(0.0, 1.5, 0.26), Vec3::new(0.3, 0.3, 0.02), &k.hazard, false);
                let _ = e;
            }
        }
    }
    // Hazard chevrons toward the lock, a warning beacon.
    let o = g.outer();
    let c = g.c();
    for i in 0..4 {
        let x = o - g.side * (0.5 + i as f32 * 0.4);
        b.boxed(Vec3::new(x - 0.1, 0.0, c.y - 0.6), Vec3::new(x + 0.1, 0.012, c.y + 0.6), &k.hazard, 1.0);
    }
    let e = b.mesh(Sphere::new(0.1).mesh().ico(3).unwrap(), &k.red, Transform::from_xyz(o - g.side * 0.3, 2.5, c.y + 0.9));
    b.c.entity(e).insert((NotShadowCaster, Blinker { period: 1.2, phase: 0.0, duty: 0.5 }));
}

fn lift(b: &mut Builder, env: &Env, g: &Geo) {
    let k = env.kit;
    let c = g.c();
    for dz in [-0.9f32, 0.9] {
        let p = Vec3::new(c.x, 0.0, c.y + dz);
        let e = b.mesh(Cylinder::new(0.55, 0.03), &k.floor_glow, Transform::from_translation(p + Vec3::Y * 0.015));
        glow(b, e);
        b.mesh(Torus::new(0.55, 0.65), &k.metal, Transform::from_translation(p + Vec3::Y * 0.02));
        // Chevrons up (fore pad) or down (aft pad).
        let up = dz < 0.0;
        let e = b.mesh(Cone { radius: 0.18, height: 0.3 }, &k.screen, Transform::from_translation(p + Vec3::Y * 1.6).with_rotation(if up { Quat::IDENTITY } else { Quat::from_rotation_x(PI) }));
        glow(b, e);
    }
    // The shaft's cage.
    for (x, z) in [(c.x - 0.8, c.y - 1.7), (c.x + 0.8, c.y - 1.7), (c.x - 0.8, c.y + 1.7), (c.x + 0.8, c.y + 1.7)] {
        if g.clear(Vec2::new(x, z), 0.1) {
            b.mesh(Cylinder::new(0.05, g.h), &k.metal, Transform::from_xyz(x, g.h * 0.5, z));
        }
    }
}

fn seats(b: &mut Builder, env: &Env, g: &Geo, out: &mut Built) {
    let s = if env.kit.race == Race::Ancient { 1.5 } else { 1.0 };
    for (i, p) in grid(g, 0.9 * s, 1.0 * s, 1.2 * s, 0.5 * s).into_iter().enumerate() {
        if g.side == 0.0 && p.x.abs() < 0.9 * s {
            continue;
        }
        seat(b, env, p, 0.0);
        if rnd(g.seed, i as i32) < 0.3 {
            sit(out, g, p, 0.0, Role::Passenger);
        }
    }
}


/// A flight deck: craft parked nose to the mouth down the middle, a lit
/// launch lane, fuel and ordnance carts along the walls. (`models`: park
/// model craft; a flight deck of real ones keeps its outboard wall clear,
/// for walking up to their locks.)
/// A hangar or flight deck. Its craft are real (parked on pads, see
/// `jet.rs`), so it holds only their lanes, carts and racks: on the far
/// wall from a hangar's side mouth, on the inboard wall of a flight deck.
fn hangar(b: &mut Builder, env: &Env, g: &Geo, out: &mut Built, deck: bool) {
    let k = env.kit;
    let c = g.c();
    // Lane markings and the mouth's lights.
    for x in [g.x0 + 0.5, g.x1 - 0.5] {
        let e = b.boxed(Vec3::new(x - 0.08, 0.0, g.z0 + 0.5), Vec3::new(x + 0.08, 0.015, g.z1 - 0.5), &k.hazard, 1.0);
        glow(b, e);
    }
    let mut zz = g.z0 + 2.0;
    while zz < g.z1 - 1.0 {
        let e = b.boxed(Vec3::new(c.x - 0.15, 0.0, zz), Vec3::new(c.x + 0.15, 0.02, zz + 0.8), &k.floor_glow, 1.0);
        glow(b, e);
        zz += 3.0;
    }
    if g.h > 3.5 {
        b.boxed(Vec3::new(g.x0 + 0.3, g.h - 0.7, g.z0 + 1.0), Vec3::new(g.x0 + 0.7, g.h - 0.3, g.z1 - 1.0), &k.hazard, 1.0);
        b.boxed(Vec3::new(g.x1 - 0.7, g.h - 0.7, g.z0 + 1.0), Vec3::new(g.x1 - 0.3, g.h - 0.3, g.z1 - 1.0), &k.hazard, 1.0);
    }
    // (Real craft board from the outboard side: carts go on the inboard
    // wall, where the passage comes in.)
    let inboard = if g.doors.iter().any(|d| (d.x - g.x1).abs() < 0.6) { Wall::X1 } else { Wall::X0 };
    let walls: Vec<Wall> = if deck { vec![inboard] } else { vec![Wall::X0] };
    for wall in walls {
        for (i, (p, inward)) in along(g, wall, 0.8, 4.0, 0.9).into_iter().enumerate() {
            if i % 2 == 0 {
                bx(b, p, yaw_to(inward), Vec3::new(0.0, 0.5, 0.0), Vec3::new(1.6, 1.0, 0.7), &k.accent, true);
                bx(b, p, yaw_to(inward), Vec3::new(0.0, 1.05, 0.0), Vec3::new(0.25, 0.1, 0.25), &k.metal, false);
            } else if k.race == Race::Human {
                scene(b, &env.fa.ammo, p, yaw_to(inward), 1.0);
                b.deck.circles.push((p.xz(), 0.5));
            }
        }
    }
    post(out, g, Vec3::new(c.x, 0.0, g.z1 - 4.0), face(Vec2::NEG_Y), Role::Pilot);
    post(out, g, Vec3::new(c.x - (g.w() * 0.3), 0.0, (g.z0 + g.z1) * 0.5), face(Vec2::X), Role::Engineer);
}

// ---------------------------------------------------------------------------
// Where people live: promenades, shops, parks
// ---------------------------------------------------------------------------

/// A tree (or what grows for this race in its place), standing at `at`
/// (the soil's surface), about `h` tall.
/// How tall something standing at `p` (deck-local) and reaching `reach`
/// either side may grow in a hall of height `g.h`: in a hall two decks or
/// more tall, the catwalks across it at each deck above (and the girders
/// under them) come lower, wherever it reaches under one.
fn headroom(env: &Env, g: &Geo, p: Vec3, reach: f32) -> f32 {
    let lv = &env.spec.levels[g.level];
    let mut top = g.h;
    for up in &env.spec.levels[g.level + 1..] {
        let y = up.y - lv.y;
        if y < g.h && (p.x - (up.x - lv.x)).abs() - reach < up.cw + 0.4 {
            top = top.min(y - 0.9);
        }
    }
    top
}

/// A limb from `a` to `b`, tapering.
fn limb(b: &mut Builder, mat: &Handle<StandardMaterial>, from: Vec3, to: Vec3, r0: f32, r1: f32) {
    let d = to - from;
    let len = d.length().max(0.01);
    b.mesh(ConicalFrustum { radius_bottom: r0, radius_top: r1, height: len }, mat, Transform::from_translation(from + d * 0.5).with_rotation(Quat::from_rotation_arc(Vec3::Y, d / len)));
}

/// A clump of leaves round `c`, radius `r`: a few overlapping lumps in the
/// kit's three shades, darker below and inside, lighter on top.
fn clump(b: &mut Builder, env: &Env, c: Vec3, r: f32, flat: f32, seed: u32, k: i32) {
    let l = &env.kit.leaves;
    let j = |n: i32| rnd(seed, k * 31 + n);
    b.mesh(Sphere::new(r).mesh().ico(1).unwrap(), &l[0], Transform::from_translation(c - Vec3::Y * r * 0.15).with_scale(Vec3::new(1.0, flat, 1.0)));
    for n in 0..4 {
        let a = n as f32 * 1.57 + j(n) * 1.2;
        let o = Vec3::new(a.cos(), 0.0, a.sin()) * r * 0.55 + Vec3::Y * r * flat * (0.15 + 0.2 * j(n + 9));
        let rr = r * (0.5 + 0.2 * j(n + 4));
        b.mesh(Sphere::new(rr).mesh().ico(1).unwrap(), &l[1], Transform::from_translation(c + o).with_scale(Vec3::new(1.0, flat, 1.0)));
    }
    b.mesh(Sphere::new(r * 0.55).mesh().ico(1).unwrap(), &l[2], Transform::from_translation(c + Vec3::new(j(20) - 0.5, 0.0, j(21) - 0.5) * r * 0.4 + Vec3::Y * r * flat * 0.55).with_scale(Vec3::new(1.0, flat, 1.0)));
}

/// A tree standing at `at`, no taller than `h` (all of it: the crown stays
/// under that), in the race's own kind.
fn tree(b: &mut Builder, env: &Env, at: Vec3, h: f32, seed: u32, i: i32) {
    let k = env.kit;
    let j = |n: i32| rnd(seed, i * 17 + n);
    let h = h * (0.85 + 0.15 * j(0));
    let turn = j(1) * TAU;
    match k.race {
        Race::Tessari => {
            // Cloud-pruned: a pale trunk rising in a slow S, and flat pads of
            // silver-gold leaf held out level on short limbs, tier on tier,
            // with seed-lanterns glowing under them.
            let lean = Vec3::new(turn.cos(), 0.0, turn.sin()) * h * 0.06;
            let mid = at + Vec3::Y * h * 0.45 + lean;
            let top = at + Vec3::Y * h * 0.85 - lean * 0.5;
            limb(b, &k.bark, at, mid, 0.13, 0.09);
            limb(b, &k.bark, mid, top, 0.09, 0.05);
            let tiers = 4;
            for t in 0..tiers {
                let f = t as f32 / (tiers - 1) as f32;
                let y = h * (0.4 + 0.45 * f);
                let a = turn + t as f32 * 2.3;
                let reach = h * 0.22 * (1.0 - 0.55 * f);
                let base = at + Vec3::Y * y + lean * (1.0 - f);
                let pad = base + Vec3::new(a.cos(), 0.0, a.sin()) * reach;
                limb(b, &k.bark, base, pad + Vec3::Y * 0.05, 0.05, 0.03);
                let r = (h * 0.16 * (1.0 - 0.4 * f)).clamp(0.45, 1.3);
                // (A cloud of leaf, not a disc: lumps, domed on top.)
                clump(b, env, pad + Vec3::Y * r * 0.1, r, 0.5, seed, i * 10 + t);
                let e = b.mesh(Sphere::new(0.07).mesh().ico(3).unwrap(), &k.floor_glow, Transform::from_translation(pad - Vec3::Y * r * 0.3));
                glow(b, e);
            }
            let r = (h * 0.1).clamp(0.35, 0.8);
            clump(b, env, top + Vec3::Y * r * 0.3, r, 0.55, seed, i * 10 + 8);
        }
        Race::Vorr => {
            // An umbrella of rust-red leaf on a forked trunk: a dry world's
            // shade tree.
            let fork = at + Vec3::Y * h * 0.45;
            limb(b, &k.bark, at, fork, 0.3, 0.2);
            let crown = (h * 0.42).clamp(1.3, 2.6);
            let cy = h - crown * 0.22;
            for n in 0..3 {
                let a = turn + n as f32 * TAU / 3.0;
                let end = at + Vec3::new(a.cos() * crown * 0.5, cy - 0.15, a.sin() * crown * 0.5);
                limb(b, &k.bark, fork, end, 0.16, 0.08);
            }
            b.mesh(Sphere::new(1.0).mesh().ico(2).unwrap(), &k.leaves[0], Transform::from_translation(at + Vec3::Y * cy).with_scale(Vec3::new(crown, crown * 0.18, crown)));
            for n in 0..5 {
                let a = turn + n as f32 * 1.3;
                let o = Vec3::new(a.cos(), 0.0, a.sin()) * crown * 0.45;
                b.mesh(Sphere::new(1.0).mesh().ico(1).unwrap(), &k.leaves[1 + n as usize % 2], Transform::from_translation(at + Vec3::Y * (cy + crown * 0.08) + o).with_scale(Vec3::new(crown * 0.5, crown * 0.12, crown * 0.5)));
            }
        }
        Race::Ixil | Race::Silent => {
            // Fungal stalks under softly glowing caps.
            for n in 0..3 {
                let a = n as f32 * 2.1 + turn;
                let p = at + Vec3::new(a.cos(), 0.0, a.sin()) * if n == 0 { 0.0 } else { 0.45 };
                let cap = if n == 0 { 1.2 } else { 0.7 };
                let hh = (h - 0.2 * cap) * if n == 0 { 1.0 } else { 0.55 };
                b.mesh(Cylinder::new(0.07, hh), &k.style.trim, Transform::from_translation(p + Vec3::Y * hh * 0.5));
                let e = b.mesh(Sphere::new(0.5).mesh().ico(2).unwrap(), &k.floor_glow, Transform::from_translation(p + Vec3::Y * hh).with_scale(Vec3::new(1.0, 0.35, 1.0) * cap));
                glow(b, e);
            }
        }
        Race::Oruun => {
            // A spire of stacked violet whorls, narrowing as it climbs.
            limb(b, &k.bark, at, at + Vec3::Y * h * 0.95, 0.14, 0.04);
            let n = 5;
            for t in 0..n {
                let f = t as f32 / n as f32;
                let r = (h * 0.2 * (1.0 - 0.75 * f)).max(0.25);
                let y = h * (0.28 + 0.6 * f);
                b.mesh(Cone { radius: r, height: r * 1.1 }, &k.leaves[t as usize % 3], Transform::from_translation(at + Vec3::Y * y).with_rotation(Quat::from_rotation_y(turn + t as f32)));
            }
        }
        _ => {
            // A broadleaf: a tapering trunk forking into four or five limbs,
            // each ending in a clump of leaves, one more crowning the top.
            let crown = (h * 0.3).clamp(0.9, 2.0);
            let fork = at + Vec3::Y * (h - crown * 1.9).max(h * 0.35);
            limb(b, &k.bark, at, fork, 0.17, 0.11);
            let n = 4 + (j(2) > 0.5) as i32;
            for m in 0..n {
                let a = turn + m as f32 * TAU / n as f32 + j(3 + m) * 0.5;
                let out = Vec3::new(a.cos(), 0.0, a.sin()) * crown * (0.65 + 0.2 * j(10 + m));
                let end = fork + out + Vec3::Y * crown * (0.6 + 0.35 * j(20 + m));
                limb(b, &k.bark, fork, end, 0.08, 0.035);
                clump(b, env, end + Vec3::Y * crown * 0.15, crown * (0.5 + 0.12 * j(30 + m)), 0.8, seed, i * 10 + m);
            }
            let top = at + Vec3::Y * (h - crown * 0.55);
            limb(b, &k.bark, fork, top - Vec3::Y * crown * 0.3, 0.09, 0.04);
            clump(b, env, top, crown * 0.6, 0.85, seed, i * 10 + 9);
        }
    }
}

/// A bench at `at`, facing `dir`: someone may be sitting on it. (The Ixil
/// don't sit: a lean-rail instead.)
fn bench(b: &mut Builder, env: &Env, g: &Geo, out: &mut Built, at: Vec3, dir: Vec2, k_: i32) {
    let k = env.kit;
    let yaw = yaw_to(dir);
    if k.race == Race::Ixil {
        bx(b, at, yaw, Vec3::new(0.0, 1.05, -0.15), Vec3::new(1.6, 0.08, 0.12), &k.accent, false);
        for s in [-0.7f32, 0.7] {
            bx(b, at, yaw, Vec3::new(s, 0.52, -0.15), Vec3::new(0.06, 1.05, 0.06), &k.accent, true);
        }
        if rnd(g.seed, 300 + k_) < 0.35 {
            post(out, g, at + Vec3::new(dir.x, 0.0, dir.y) * 0.25, face(dir), Role::Resident);
        }
        return;
    }
    // A plain slab on a solid base, a low back.
    bx(b, at, yaw, Vec3::new(0.0, 0.22, 0.0), Vec3::new(1.6, 0.44, 0.42), &k.style.trim, true);
    bx(b, at, yaw, Vec3::new(0.0, 0.46, 0.0), Vec3::new(1.7, 0.05, 0.48), &k.fabric, false);
    bx(b, at, yaw, Vec3::new(0.0, 0.72, -0.22), Vec3::new(1.7, 0.5, 0.06), &k.style.trim, false);
    if rnd(g.seed, 300 + k_) < 0.3 {
        sit(out, g, at, face(dir), Role::Resident);
    }
}

/// A lamp post, lit (every other one with a real light).
fn lamp_post(b: &mut Builder, env: &Env, at: Vec3, h: f32, light: bool) {
    let k = env.kit;
    let h = h.clamp(2.6, 4.2);
    b.mesh(Cylinder::new(0.06, h), &k.metal, Transform::from_translation(at + Vec3::Y * h * 0.5));
    let e = b.mesh(Sphere::new(0.18).mesh().ico(2).unwrap(), &k.strip, Transform::from_translation(at + Vec3::Y * (h + 0.12)));
    glow(b, e);
    b.deck.circles.push((at.xz(), 0.2));
    if light && env.lit {
        b.point_light(at + Vec3::Y * (h - 0.3), k.light, k.lumens * 0.8, 12.0, false);
    }
}

/// A shopfront against a wall, its counter at `at + dir * 0.9`, facing
/// into the room along `dir`: side walls, an awning and a lit sign, shelves
/// of goods behind, the shopkeeper between, maybe a customer in front.
fn shopfront(b: &mut Builder, env: &Env, g: &Geo, out: &mut Built, at: Vec3, dir: Vec2, n: i32) {
    let k = env.kit;
    let yaw = yaw_to(dir);
    let rot = Quat::from_rotation_y(yaw);
    let awning = [&k.fabric, &k.accent, &k.wall_alt, &k.hazard][(rnd(g.seed, 400 + n) * 4.0) as usize % 4];
    let sign = [&k.screen, &k.screen2, &k.strip][(rnd(g.seed, 401 + n) * 3.0) as usize % 3];
    // The counter, the stall's side walls.
    bx(b, at, yaw, Vec3::new(0.0, 0.5, 0.9), Vec3::new(2.6, 1.0, 0.5), &k.panel, true);
    bx(b, at, yaw, Vec3::new(0.0, 1.02, 0.9), Vec3::new(2.7, 0.05, 0.6), &k.style.trim, false);
    for s in [-1.0f32, 1.0] {
        bx(b, at, yaw, Vec3::new(s * 1.45, 1.4, -0.15), Vec3::new(0.1, 2.8, 2.3), &k.style.wall, true);
    }
    bx(b, at, yaw, Vec3::new(0.0, 2.85, 0.45), Vec3::new(3.0, 0.06, 1.4), awning, false);
    let e = bx(b, at, yaw, Vec3::new(0.0, 3.1, 1.12), Vec3::new(2.4, 0.36, 0.05), sign, false);
    glow(b, e);
    // Shelves of goods against the wall behind.
    scene(b, &env.fa.shelves, at + rot * Vec3::new(0.0, 0.0, -0.95), yaw, 1.0);
    // Goods on the counter.
    for j in 0..4 {
        let x = -0.9 + j as f32 * 0.6;
        let m = [&k.accent, &k.fabric, &k.wall_alt, &k.metal][((rnd(g.seed, 410 + n * 5 + j) * 4.0) as usize) % 4];
        if j % 2 == 0 {
            bx(b, at, yaw, Vec3::new(x, 1.15, 0.9), Vec3::new(0.3, 0.22, 0.25), m, false);
        } else {
            b.mesh(Cylinder::new(0.08, 0.3), m, Transform::from_translation(at + rot * Vec3::new(x, 1.2, 0.85)));
        }
    }
    // Lit warm inside.
    if env.lit {
        b.point_light(at + rot * Vec3::new(0.0, 2.5, 0.2), Color::srgb(1.0, 0.85, 0.65), 12_000.0, 6.0, false);
    }
    // The shopkeeper, and now and then someone at the counter.
    post(out, g, at + rot * Vec3::new(0.0, 0.0, -0.1), face(dir), Role::Vendor);
    if rnd(g.seed, 420 + n) < 0.5 {
        post(out, g, at + rot * Vec3::new(0.4, 0.0, 1.75), face(-dir), Role::Resident);
    }
}

/// A station's high street: shopfronts down both walls, a strip of trees,
/// benches and lamps down the middle, and people about.
fn promenade(b: &mut Builder, env: &Env, g: &Geo, out: &mut Built) {
    let k = env.kit;
    let c = g.c();
    for (wi, wall) in [Wall::X0, Wall::X1].into_iter().enumerate() {
        for (j, (p, inward)) in along(g, wall, 2.4, 6.5, 1.6).into_iter().enumerate() {
            shopfront(b, env, g, out, p, inward, wi as i32 * 50 + j as i32);
        }
    }
    let n = ((g.l() - 6.0) / 9.0).floor().max(1.0) as i32;
    let pitch = (g.l() - 6.0) / n as f32;
    let middle = g.w() >= 11.0;
    for i in 0..n {
        let z = g.z0 + 3.0 + (i as f32 + 0.5) * pitch;
        let mut p = Vec3::new(c.x, 0.0, z);
        // (Under a low catwalk, the planters stand out from under it, one
        // side then the other, where the trees can grow.)
        if headroom(env, g, p, 2.2) < 4.5 && g.w() >= 15.0 {
            let lv = &env.spec.levels[g.level];
            let cw = env.spec.levels[g.level + 1..].iter().map(|u| u.cw).fold(0.0, f32::max);
            let off = (cw + 2.9).min(g.w() * 0.5 - 4.0);
            if off > cw + 2.2 {
                p.x = c.x + if i % 2 == 0 { off } else { -off };
            }
            let _ = lv;
        }
        if !g.clear(p.xz(), 2.2) {
            continue;
        }
        if middle {
            // A planter with a tree, benches either side facing the shops.
            b.solid(p + Vec3::new(-0.9, 0.0, -1.8), p + Vec3::new(0.9, 0.5, 1.8), &k.style.trim, 1.0);
            b.boxed(p + Vec3::new(-0.8, 0.5, -1.7), p + Vec3::new(0.8, 0.56, 1.7), &k.soil, 1.0);
            let room = headroom(env, g, p, 2.2) - 0.56 - 0.2;
            tree(b, env, p + Vec3::Y * 0.56, (g.h - 1.8).clamp(2.6, 6.5).min(room), g.seed, i);
            for s in [-1.0f32, 1.0] {
                bench(b, env, g, out, p + Vec3::new(s * 1.25, 0.0, 0.0), Vec2::new(s, 0.0), i * 2 + (s > 0.0) as i32);
            }
        }
        if i + 1 < n {
            let at = Vec3::new(c.x, 0.0, z + pitch * 0.5);
            lamp_post(b, env, at, (g.h - 1.0).min(headroom(env, g, at, 0.5) - 0.3), true);
        }
        // People out walking: in the aisles.
        for s in [-1.0f32, 1.0] {
            if rnd(g.seed, 500 + i * 2 + (s > 0.0) as i32) < 0.55 {
                let q = Vec3::new(c.x + s * (g.w() * 0.25).min(3.4), 0.0, z + pitch * 0.25);
                post(out, g, q, rnd(g.seed, 520 + i) * TAU, Role::Resident);
            }
        }
    }
}

/// A shop (a side room): shelves round its outer wall, a counter across the
/// room, the shopkeeper behind it, a lit sign.
fn shop(b: &mut Builder, env: &Env, g: &Geo, out: &mut Built) {
    let k = env.kit;
    let s = if g.side < 0.0 { -1.0 } else { 1.0 };
    let inward = Vec2::new(-s, 0.0);
    let n = ((g.l() - 1.0) / 3.2).floor().max(1.0) as i32;
    for i in 0..n {
        let z = g.z0 + 0.5 + (i as f32 + 0.5) * (g.l() - 1.0) / n as f32;
        let at = Vec3::new(g.outer() - s * 1.3, 0.0, z);
        if !g.clear(at.xz(), 1.4) {
            continue;
        }
        shopfront(b, env, g, out, at, inward, 200 + i);
    }
    // Goods in the middle: a display table or two.
    for (i, p) in grid(g, 2.6, 3.0, 3.0, 0.8).into_iter().enumerate().take(3) {
        if (p.x - g.outer()).abs() < 3.0 {
            continue;
        }
        bx(b, p, 0.0, Vec3::new(0.0, 0.4, 0.0), Vec3::new(1.2, 0.8, 0.8), &k.style.trim, true);
        for j in 0..3 {
            let m = [&k.accent, &k.fabric, &k.wall_alt][(i + j) % 3];
            bx(b, p, 0.0, Vec3::new(-0.35 + j as f32 * 0.35, 0.92, 0.0), Vec3::new(0.25, 0.25, 0.3), m, false);
        }
    }
}

/// A park: lawns, trees, a pond, benches along a path down the middle, lamps.
fn park(b: &mut Builder, env: &Env, g: &Geo, out: &mut Built) {
    let k = env.kit;
    let c = g.c();
    // The lawns either side of the path (a thin layer: you walk on it).
    let path = 1.6f32.min(g.w() * 0.15);
    for s in [-1.0f32, 1.0] {
        let (xa, xb) = if s < 0.0 { (g.x0 + 0.3, c.x - path) } else { (c.x + path, g.x1 - 0.3) };
        if xb - xa > 1.0 {
            b.boxed(Vec3::new(xa, 0.0, g.z0 + 0.3), Vec3::new(xb, 0.012, g.z1 - 0.3), &k.plant, 3.0);
        }
    }
    // Trees on the lawns.
    let mut t = 0;
    for p in grid(g, 1.6, 4.5, 5.5, 1.2) {
        if (p.x - c.x).abs() < path + 1.0 {
            continue;
        }
        tree(b, env, p, (g.h - 1.2).clamp(3.0, 8.0).min(headroom(env, g, p, 2.2) - 0.2), g.seed, 600 + t);
        b.deck.circles.push((p.xz(), 0.45));
        t += 1;
    }
    // A pond at one end of the path, with a rim you walk round.
    if g.l() > 16.0 && g.w() > 8.0 {
        let at = Vec3::new(c.x, 0.0, g.z1 - 4.0);
        if g.clear(at.xz(), 3.0) {
            let r = (g.w() * 0.18).clamp(1.5, 3.0);
            b.mesh(Cylinder::new(r + 0.3, 0.3), &k.style.trim, Transform::from_translation(at + Vec3::Y * 0.15));
            b.mesh(Cylinder::new(r, 0.02), &k.water, Transform::from_translation(at + Vec3::Y * 0.3));
            b.deck.circles.push((at.xz(), r + 0.3));
        }
    }
    // Benches along the path, lamps between, people strolling.
    let n = ((g.l() - 10.0) / 7.0).floor().max(1.0) as i32;
    for i in 0..n {
        let z = g.z0 + 3.0 + (i as f32 + 0.5) * (g.l() - 10.0) / n as f32;
        for s in [-1.0f32, 1.0] {
            let p = Vec3::new(c.x + s * (path + 0.35), 0.0, z);
            if g.clear(p.xz(), 1.2) {
                bench(b, env, g, out, p, Vec2::new(-s, 0.0), 700 + i * 2 + (s > 0.0) as i32);
            }
        }
        let at = Vec3::new(c.x + path + 0.35, 0.0, z + 3.0);
        lamp_post(b, env, at, (g.h - 1.0).min(headroom(env, g, at, 0.5) - 0.3), i % 2 == 0);
        if rnd(g.seed, 720 + i) < 0.6 {
            post(out, g, Vec3::new(c.x + (rnd(g.seed, 730 + i) - 0.5) * path, 0.0, z + 1.5), rnd(g.seed, 740 + i) * TAU, Role::Resident);
        }
    }
}
