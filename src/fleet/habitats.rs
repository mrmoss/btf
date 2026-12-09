//! The great habitats: where people live. Each race's waystation is a post
//! (customs, a bar, a few bunks); these are the cities, and no two are
//! built alike, inside or out:
//!
//! - the Concord's New Harbour, a great saucer round a four-storey park;
//! - the Tessari's Quiet Orchard, an hourglass: an orchard under glass in
//!   one bulb, terraces and tea houses in the other, a narrow waist between;
//! - the Vorr's Grakkul Hold, a stepped fortress round a market hall;
//! - the Ixil's Great Brood, a grown egg of a hive round a brood hall five
//!   storeys tall;
//! - the Oruun's Long Turning, three long decks under three wheels (only
//!   the Oruun build wheels).

use bevy::prelude::*;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

use super::{
    deco::Ext,
    hull::{k, Hull, Volume},
    kit::{Kit, Race},
    oruun::{dish, drums, gyre, guide_ring, lamp_ring, radiators, solar, solar_mat},
    plan::{build, r, Built, Ctx, Kind, Kind::*, Level, Room, Spec},
};

/// One stretch of a habitat, through every deck at once (so lifts and tall
/// halls line up deck on deck).
enum Sec {
    /// Rooms down both sides of a corridor, per deck: (port, starboard).
    Side(f32, Box<dyn Fn(usize) -> (Vec<Room>, Vec<Room>)>),
    /// A hall per deck; `None` over a tall hall from below (its catwalk).
    Halls(f32, Box<dyn Fn(usize) -> Option<Room>>),
}

/// The decks, `step` apart, from `z0` aft, section by section.
fn stack(kit: &Kit, decks: usize, step: f32, z0: f32, hmax: f32, secs: &[Sec]) -> Vec<Level> {
    (0..decks)
        .map(|d| {
            let mut l = Level::new(kit, d as f32 * step, z0).wmax(13.0).hmax(hmax);
            for s in secs {
                l = match s {
                    Sec::Side(len, f) => {
                        let (p, q) = f(d);
                        l.spine(*len, p, q)
                    }
                    Sec::Halls(len, f) => match f(d) {
                        Some(rm) => l.hall(rm),
                        None => l.void(*len),
                    },
                };
            }
            l
        })
        .collect()
}

fn rm(kind: Kind) -> Room {
    r(kind, 12.0)
}

/// Homes, in the race's way: the Ixil sleep in cocoons, the Vorr in clan
/// barracks, everyone else in quarters.
fn home(race: Race) -> Room {
    match race {
        Race::Ixil => rm(Cocoons).win(),
        Race::Vorr => rm(Barracks).win(),
        _ => rm(Quarters).win(),
    }
}

/// A place to eat and drink: a mess hall for the Vorr, a bar or tea house
/// for everyone else.
fn bar(race: Race) -> Room {
    match race {
        Race::Vorr => rm(Mess).win(),
        _ => rm(Lounge).win(),
    }
}

/// The surface of an oblate spheroid (the saucer) at plan radius `rho`.
fn saucer_y(rho: f32, rad: f32, h: f32) -> f32 {
    h * (1.0 - (rho / rad).powi(2)).max(0.0).sqrt()
}

// --- New Harbour: the saucer ---------------------------------------------

const SAUCER_R: f32 = 120.0;
const SAUCER_H: f32 = 20.0;

fn saucer_hull(cy: f32) -> Volume {
    // An oblate spheroid, lofted: each section an ellipse in proportion, so
    // it's round seen from above.
    let n = 28;
    let keys: Vec<_> = (0..=n)
        .map(|i| {
            let a = PI * i as f32 / n as f32;
            let z = -SAUCER_R * a.cos();
            let s = a.sin().max(0.02);
            k(z, SAUCER_R * s, SAUCER_H * s, cy)
        })
        .collect();
    Volume::new(&keys, 2.0)
}

fn saucer_decks(kit: &Kit) -> Vec<Level> {
    let race = kit.race;
    let h = move || home(race);
    let secs = vec![
        // The fore quarter: docks and shops below, homes and a clinic above.
        Sec::Side(
            36.0,
            Box::new(move |d| match d {
                0 => (vec![rm(Airlock).lock(-1), rm(Shop), rm(Lift)], vec![rm(Airlock).lock(1), rm(Shop), rm(Lift)]),
                1 => (vec![rm(Cabin).win(), h(), rm(Lift)], vec![rm(Medbay), h(), rm(Lift)]),
                2 => (vec![h(), rm(Lab).win(), rm(Lift)], vec![bar(race), h(), rm(Lift)]),
                _ => (vec![rm(Garden).win(), h(), rm(Lift)], vec![h(), rm(Cabin).win(), rm(Lift)]),
            }),
        ),
        // An arcade of shops, two storeys; over it a mess hall and gardens.
        Sec::Halls(
            30.0,
            Box::new(|d| match d {
                0 => Some(r(Promenade, 30.0).win().tall(1)),
                2 => Some(r(Mess, 30.0).win()),
                3 => Some(r(Garden, 30.0).win()),
                _ => None,
            }),
        ),
        // The Commons: a park four storeys tall at the heart of the saucer,
        // the decks above crossing it on catwalks.
        Sec::Halls(36.0, Box::new(|d| (d == 0).then(|| r(Park, 36.0).win().tall(3)))),
        // A second arcade; over it a bar and the school.
        Sec::Halls(
            30.0,
            Box::new(move |d| match d {
                0 => Some(r(Promenade, 30.0).win().tall(1)),
                2 => Some(r(Lounge, 30.0).win()),
                3 => Some(r(Lab, 30.0).win()),
                _ => None,
            }),
        ),
        // The aft quarter: cargo docks, the shrine, the station's own offices.
        Sec::Side(
            36.0,
            Box::new(move |d| match d {
                0 => (vec![rm(Lift), rm(Cargo).lock(-1), rm(Storage)], vec![rm(Lift), rm(Cargo).lock(1), rm(Shop)]),
                1 => (vec![rm(Lift), rm(Shrine), h()], vec![rm(Lift), rm(Ops).win(), h()]),
                2 => (vec![rm(Lift), h(), h()], vec![rm(Lift), rm(Galley), h()]),
                _ => (vec![rm(Lift), h(), rm(Cabin).win()], vec![rm(Lift), bar(race), h()]),
            }),
        ),
    ];
    stack(kit, 4, 3.4, -84.0, 26.0, &secs)
}

fn saucer_outside(x: &mut Ext, kit: &Kit, cy: f32) {
    let rad = SAUCER_R;
    // A lit band of windows round the rim, a darker lip above and below.
    x.glow(Torus::new(rad - 2.6, rad - 1.2).mesh().major_resolution(128).minor_resolution(8).build(), &kit.window, Transform::from_xyz(0.0, cy, 0.0));
    for s in [-1.0f32, 1.0] {
        x.add(Torus::new(rad - 6.0, rad - 4.4).mesh().major_resolution(128).minor_resolution(6).build(), &kit.hull_dark, Transform::from_xyz(0.0, cy + s * 2.6, 0.0));
    }
    // Rings of windows on the upper and lower faces, the decks inside.
    for (rho, lit) in [(36.0f32, true), (58.0, false), (78.0, true), (98.0, true)] {
        for s in [-1.0f32, 1.0] {
            let y = cy + s * (saucer_y(rho, rad, SAUCER_H) - 0.15);
            let m = if lit { &kit.window } else { &kit.hull_dark };
            let t = Torus::new(rho - 0.6, rho + 0.6).mesh().major_resolution(96).minor_resolution(4).build();
            if lit {
                x.glow(t, m, Transform::from_xyz(0.0, y, 0.0).with_scale(Vec3::new(1.0, 0.3, 1.0)));
            } else {
                x.add(t, m, Transform::from_xyz(0.0, y, 0.0).with_scale(Vec3::new(1.0, 0.3, 1.0)));
            }
        }
    }
    // Radial spokes between the rings, on top.
    for i in 0..16 {
        let a = i as f32 / 16.0 * TAU;
        let d = Vec3::new(a.cos(), 0.0, a.sin());
        for (r0, r1) in [(38.0f32, 56.0), (60.0, 76.0), (80.0, 96.0)] {
            let mid = (r0 + r1) * 0.5;
            let y = cy + saucer_y(mid, rad, SAUCER_H) - 0.1;
            let slope = (saucer_y(r1, rad, SAUCER_H) - saucer_y(r0, rad, SAUCER_H)) / (r1 - r0);
            x.add(Cuboid::new(0.8, 0.5, r1 - r0), &kit.hull_dark, Transform::from_translation(Vec3::new(0.0, y, 0.0) + d * mid).looking_to(d + Vec3::Y * slope, Vec3::Y));
        }
    }
    // The bridge dome on top, with its ring of windows and a mast; a
    // smaller dome under, a docking spire hanging from it.
    let top = cy + SAUCER_H - 0.8;
    x.add(Sphere::new(16.0).mesh().uv(48, 24), &kit.hull, Transform::from_xyz(0.0, top, 0.0).with_scale(Vec3::new(1.0, 0.55, 1.0)));
    x.glow(Torus::new(14.6, 15.4).mesh().major_resolution(64).minor_resolution(4).build(), &kit.window, Transform::from_xyz(0.0, top + 3.2, 0.0));
    x.add(Cylinder::new(0.6, 18.0), &kit.hull_dark, Transform::from_xyz(0.0, top + 8.8 + 9.0, 0.0));
    x.beacons.push((Vec3::new(0.0, top + 27.0, 0.0), 1.2, true, 0.0));
    let bot = cy - SAUCER_H + 0.8;
    x.add(Sphere::new(11.0).mesh().uv(48, 24), &kit.hull, Transform::from_xyz(0.0, bot, 0.0).with_scale(Vec3::new(1.0, 0.6, 1.0)));
    x.add(Cylinder::new(2.2, 16.0), &kit.hull_dark, Transform::from_xyz(0.0, bot - 6.6 - 8.0, 0.0));
    x.glow(Torus::new(2.2, 2.9).mesh().major_resolution(32).minor_resolution(4).build(), &kit.window, Transform::from_xyz(0.0, bot - 20.0, 0.0));
    x.beacons.push((Vec3::new(0.0, bot - 23.0, 0.0), 1.0, false, 0.5));
    // Radiators either side, edge-on to the sun.
    for s in [-1.0f32, 1.0] {
        radiators(x, Vec3::new(s * (rad - 30.0), cy + saucer_y(rad - 30.0, rad, SAUCER_H), 0.0), Vec3::Y, 3, 14.0, 7.0, 9.0);
    }
}

// --- The Quiet Orchard: the hourglass ------------------------------------

fn hourglass_hull(cy: f32) -> Volume {
    let half = [(0.0f32, 12.5f32), (10.0, 12.5), (24.0, 14.5), (40.0, 24.0), (56.0, 38.0), (74.0, 45.0), (92.0, 40.0), (106.0, 26.0), (112.0, 3.0)];
    let mut keys: Vec<_> = half.iter().rev().map(|&(z, r)| k(-z, r, r, cy)).collect();
    keys.extend(half.iter().skip(1).map(|&(z, r)| k(z, r, r, cy)));
    Volume::new(&keys, 2.0)
}

fn hourglass_decks(kit: &Kit) -> Vec<Level> {
    let race = kit.race;
    let h = move || home(race);
    let secs = vec![
        // The fore bulb: the orchard itself, four storeys under the glass.
        Sec::Halls(44.0, Box::new(|d| (d == 0).then(|| r(Park, 44.0).win().tall(3)))),
        // Where the bulb narrows: tea houses and gardens round the lifts.
        Sec::Side(
            24.0,
            Box::new(move |d| match d {
                0 => (vec![rm(Lift), rm(Airlock).lock(-1)], vec![rm(Lift), rm(Airlock).lock(1)]),
                1 => (vec![rm(Lift), bar(race)], vec![rm(Lift), rm(Garden).win()]),
                2 => (vec![rm(Lift), rm(Garden).win()], vec![rm(Lift), bar(race)]),
                _ => (vec![rm(Lift), h()], vec![rm(Lift), rm(Lab).win()]),
            }),
        ),
        // The waist: the scholars' houses, a shrine, the library.
        Sec::Side(
            48.0,
            Box::new(move |d| match d {
                0 => (vec![rm(Shop), rm(Shop), rm(Storage), rm(Shop)], vec![rm(Shop), rm(Medbay), rm(Shop), rm(Galley)]),
                1 => (vec![h(), rm(Lab).win(), h(), rm(Shrine)], vec![h(), rm(Cabin).win(), h(), rm(Lab).win()]),
                2 => (vec![h(), h(), rm(Cabin).win(), h()], vec![rm(Garden).win(), h(), h(), rm(Ops).win()]),
                _ => (vec![rm(Garden).win(), h(), h(), rm(Garden).win()], vec![h(), rm(Garden).win(), h(), h()]),
            }),
        ),
        Sec::Side(
            24.0,
            Box::new(move |d| match d {
                0 => (vec![rm(Cargo).lock(-1), rm(Lift)], vec![rm(Cargo).lock(1), rm(Lift)]),
                1 => (vec![rm(Garden).win(), rm(Lift)], vec![bar(race), rm(Lift)]),
                _ => (vec![h(), rm(Lift)], vec![h(), rm(Lift)]),
            }),
        ),
        // The aft bulb: a promenade of shops and tea houses, and over it
        // terraced gardens two storeys tall.
        Sec::Halls(
            44.0,
            Box::new(|d| match d {
                0 => Some(r(Promenade, 44.0).win().tall(1)),
                2 => Some(r(Garden, 44.0).win().tall(1)),
                _ => None,
            }),
        ),
    ];
    stack(kit, 4, 3.4, -92.0, 30.0, &secs)
}

fn hourglass_outside(x: &mut Ext, kit: &Kit, body: &Volume, cy: f32) {
    let c = |z: f32| Vec3::new(0.0, cy, z);
    // A lattice over each bulb: rings round it and ribs along it, and
    // glass between (the pearl hull shows through, lit where the windows
    // are).
    for s in [-1.0f32, 1.0] {
        for i in 0..9 {
            let z = s * (46.0 + i as f32 * 7.0);
            x.rib(body, z, 0.5, 1.02, &kit.accent);
        }
        for i in 0..12 {
            let a = i as f32 / 12.0 * TAU;
            let (z0, z1) = if s < 0.0 { (-106.0, -44.0) } else { (44.0, 106.0) };
            x.band(body, z0, z1, a - 0.012, a + 0.012, 1.025, &kit.accent, false);
        }
        let (z0, z1) = if s < 0.0 { (-104.0, -48.0) } else { (48.0, 104.0) };
        x.band(body, z0, z1, 0.25, PI - 0.25, 1.012, &kit.hull_glass, false);
        // A long needle out of each end.
        let tip = c(s * 112.0);
        x.add(Cone { radius: 2.6, height: 44.0 }, &kit.hull, Transform::from_translation(tip + Vec3::Z * s * 21.0).with_rotation(Quat::from_rotation_arc(Vec3::Y, Vec3::Z * s)));
        x.beacons.push((tip + Vec3::Z * s * 44.0, 0.8, s > 0.0, 0.3));
        // A crown of slender vanes round each bulb's widest girth.
        for j in 0..6 {
            let a = j as f32 / 6.0 * TAU + 0.26;
            let d = Vec3::new(a.cos(), a.sin(), 0.0);
            x.add(super::hull::fin(c(s * 74.0) + d * 44.0, 18.0, c(s * 82.0) + d * 56.0, 6.0, 0.35), &kit.accent, Transform::default());
        }
    }
    // The waist: a collar of windows, three lit bands down its length.
    for z in [-12.0f32, 0.0, 12.0] {
        x.glow(Torus::new(12.6, 13.5).mesh().major_resolution(64).minor_resolution(4).build(), &kit.window, Transform::from_translation(c(z)).with_rotation(super::deco::along()));
    }
    x.add(Torus::new(13.0, 16.0).mesh().major_resolution(64).minor_resolution(8).build(), &kit.hull_dark, Transform::from_translation(c(-26.0)).with_rotation(super::deco::along()));
    x.add(Torus::new(13.0, 16.0).mesh().major_resolution(64).minor_resolution(8).build(), &kit.hull_dark, Transform::from_translation(c(26.0)).with_rotation(super::deco::along()));
    dish(x, c(0.0) + Vec3::Y * 12.3, Vec3::new(0.0, 1.0, 0.2), 5.0);
}

// --- Grakkul Hold: the stepped fortress ----------------------------------

fn fortress_hull(cy: f32) -> Volume {
    let tiers = [(41.0f32, 32.0f32, 22.0f32), (71.0, 24.0, 18.0), (98.0, 16.0, 14.0)];
    let mut half = vec![(0.0f32, tiers[0].1, tiers[0].2)];
    let mut prev = tiers[0];
    for t in &tiers[1..] {
        half.push((prev.0, prev.1, prev.2));
        half.push((prev.0 + 0.6, t.1, t.2));
        prev = *t;
    }
    half.push((prev.0, prev.1, prev.2));
    half.push((prev.0 + 6.0, 10.0, 10.0));
    let mut keys: Vec<_> = half.iter().rev().map(|&(z, rx, ry)| k(-z, rx, ry, cy)).collect();
    keys.extend(half.iter().skip(1).map(|&(z, rx, ry)| k(z, rx, ry, cy)));
    Volume::new(&keys, 7.0)
}

fn fortress_decks(kit: &Kit) -> Vec<Level> {
    let race = kit.race;
    let h = move || home(race);
    let end = move |fore: bool| -> Box<dyn Fn(usize) -> (Vec<Room>, Vec<Room>)> {
        Box::new(move |d| {
            let mut v = match d {
                0 => (vec![rm(Airlock).lock(-1), rm(Armory), rm(Lift)], vec![rm(Airlock).lock(1), rm(Storage), rm(Lift)]),
                1 => (vec![h(), h(), rm(Lift)], vec![rm(Medbay), h(), rm(Lift)]),
                2 => (vec![h(), rm(Gunnery), rm(Lift)], vec![h(), rm(Galley), rm(Lift)]),
                _ => (vec![h(), rm(Brig), rm(Lift)], vec![rm(Shrine), h(), rm(Lift)]),
            };
            if !fore {
                v.0.reverse();
                v.1.reverse();
            }
            v
        })
    };
    let secs = vec![
        Sec::Side(36.0, end(true)),
        // The drill yard (two storeys, shade trees), the war room over it.
        Sec::Halls(
            24.0,
            Box::new(|d| match d {
                0 => Some(r(Park, 24.0).tall(1)),
                2 => Some(r(Ops, 24.0).win().tall(1)),
                _ => None,
            }),
        ),
        // The market hall at the heart of the keep, four storeys tall.
        Sec::Halls(48.0, Box::new(|d| (d == 0).then(|| r(Promenade, 48.0).tall(3)))),
        // The great mess, and over it the clan hall.
        Sec::Halls(
            24.0,
            Box::new(move |d| match d {
                0 => Some(r(Mess, 24.0).win().tall(1)),
                2 => Some(r(Barracks, 24.0).win()),
                3 => Some(r(Engineering, 24.0)),
                _ => None,
            }),
        ),
        Sec::Side(36.0, end(false)),
    ];
    stack(kit, 4, 3.4, -84.0, 28.0, &secs)
}

fn fortress_outside(x: &mut Ext, kit: &Kit, cy: f32) {
    let tiers = [(41.0f32, 32.0f32, 22.0f32), (71.0, 24.0, 18.0), (98.0, 16.0, 14.0)];
    let mut z_in = 0.0f32;
    for (ti, &(zt, rx, ry)) in tiers.iter().enumerate() {
        // Battlements along each tier's top edges, both ends.
        for s in [-1.0f32, 1.0] {
            let (za, zb) = (z_in, zt);
            let mut z = za + 2.5;
            while z < zb - 1.0 {
                for sx in [-1.0f32, 1.0] {
                    x.add(Cuboid::new(2.0, 2.4, 2.6), &kit.hull, Transform::from_xyz(sx * (rx - 2.0), cy + ry + 0.6, s * z));
                }
                z += 5.0;
            }
            // Across the step face, merlons and a band of window slits.
            let mut xx = -rx + 3.0;
            while xx < rx - 2.0 {
                x.add(Cuboid::new(2.4, 2.4, 2.0), &kit.hull, Transform::from_xyz(xx, cy + ry + 0.6, s * (zt - 1.6)));
                xx += 5.0;
            }
            for j in 0..3 {
                let y = cy - ry * 0.4 + j as f32 * ry * 0.35;
                x.glow(Cuboid::new(rx * 1.4, 0.45, 0.3), &kit.window, Transform::from_xyz(0.0, y, s * (zt + 0.25)));
            }
        }
        // Armour slabs down the flanks.
        if ti > 0 {
            for s in [-1.0f32, 1.0] {
                for sx in [-1.0f32, 1.0] {
                    x.add(Cuboid::new(1.2, ry * 1.2, (zt - z_in) * 0.8), &kit.hull_dark, Transform::from_xyz(sx * (rx + 0.3), cy, s * (z_in + zt) * 0.5));
                }
            }
        }
        z_in = zt;
    }
    // Four towers at the corners of the keep, lit slits up them, a beacon
    // on each; between them a squat command blockhouse.
    let (rx, ry) = (32.0f32, 22.0f32);
    for (i, (sx, sz)) in [(-1.0f32, -1.0f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)].into_iter().enumerate() {
        let base = Vec3::new(sx * (rx - 5.0), cy + ry, sz * 36.0);
        x.add(Cuboid::new(9.0, 26.0, 9.0), &kit.hull, Transform::from_translation(base + Vec3::Y * 12.0));
        x.add(Cuboid::new(11.5, 2.5, 11.5), &kit.hull_dark, Transform::from_translation(base + Vec3::Y * 26.0));
        for j in 0..5 {
            x.glow(Cuboid::new(9.2, 0.45, 9.2), &kit.window, Transform::from_translation(base + Vec3::Y * (5.0 + j as f32 * 4.0)).with_scale(Vec3::new(1.0, 1.0, 0.98)));
        }
        x.beacons.push((base + Vec3::Y * 28.5, 1.0, i % 2 == 0, i as f32 * 0.3));
    }
    x.add(Cuboid::new(22.0, 8.0, 30.0), &kit.hull_dark, Transform::from_xyz(0.0, cy + ry + 3.0, 0.0));
    for j in 0..3 {
        x.glow(Cuboid::new(22.3, 0.5, 30.3), &kit.window, Transform::from_xyz(0.0, cy + ry + 1.0 + j as f32 * 2.2, 0.0));
    }
    // And underneath, radiator fins in their armoured troughs.
    radiators(x, Vec3::new(0.0, cy - ry, -20.0), Vec3::NEG_Y, 5, 16.0, 7.0, 7.0);
}

// --- The Great Brood: the hive -------------------------------------------

fn hive_hull(cy: f32) -> Volume {
    let keys = [k(-98.0, 5.0, 5.0, cy), k(-92.0, 24.0, 22.0, cy), k(-76.0, 38.0, 34.0, cy), k(-48.0, 46.0, 41.0, cy), k(-10.0, 49.0, 44.0, cy), k(30.0, 46.0, 41.0, cy), k(62.0, 36.0, 33.0, cy), k(86.0, 21.0, 20.0, cy), k(98.0, 5.0, 5.0, cy)];
    Volume::new(&keys, 2.2)
}

fn hive_decks(kit: &Kit) -> Vec<Level> {
    let race = kit.race;
    let h = move || home(race);
    let secs = vec![
        Sec::Side(
            36.0,
            Box::new(move |d| match d {
                0 => (vec![rm(Airlock).lock(-1), rm(Shop), rm(Lift)], vec![rm(Airlock).lock(1), rm(Shop), rm(Lift)]),
                1 => (vec![h(), rm(Hatchery), rm(Lift)], vec![h(), rm(Medbay), rm(Lift)]),
                4 => (vec![rm(Garden).win(), h(), rm(Lift)], vec![h(), rm(Garden).win(), rm(Lift)]),
                _ => (vec![h(), h(), rm(Lift)], vec![h(), bar(race), rm(Lift)]),
            }),
        ),
        // The brood hall: a forest of glowing fungus five storeys tall, the
        // whole hive crossing it on catwalks.
        Sec::Halls(56.0, Box::new(|d| (d == 0).then(|| r(Park, 56.0).win().tall(4)))),
        Sec::Side(
            36.0,
            Box::new(move |d| match d {
                0 => (vec![rm(Lift), rm(Cargo).lock(-1), rm(Storage)], vec![rm(Lift), rm(Cargo).lock(1), rm(Shop)]),
                1 => (vec![rm(Lift), rm(Lab).win(), h()], vec![rm(Lift), rm(Hatchery), h()]),
                2 => (vec![rm(Lift), h(), h()], vec![rm(Lift), rm(Ops).win(), h()]),
                _ => (vec![rm(Lift), h(), rm(Garden).win()], vec![rm(Lift), bar(race), h()]),
            }),
        ),
        // A market two storeys tall, over it the grazing gardens, and at the
        // crown of the hive a hall of the old ones.
        Sec::Halls(
            32.0,
            Box::new(|d| match d {
                0 => Some(r(Promenade, 32.0).win().tall(1)),
                2 => Some(r(Garden, 32.0).win().tall(1)),
                4 => Some(r(Shrine, 32.0).win()),
                _ => None,
            }),
        ),
    ];
    stack(kit, 5, 3.8, -80.0, 30.0, &secs)
}

fn hive_outside(x: &mut Ext, kit: &Kit, body: &Volume, cy: f32, seed: u32) {
    let c = |z: f32| Vec3::new(0.0, cy, z);
    for i in 0..20 {
        x.rib(body, -88.0 + i as f32 * 9.2, 1.6, 1.03, &kit.hull_dark);
    }
    // Brood pods all over it, lit at the tips.
    for i in 0..46 {
        let h = |n: i32| crate::textures::hash3(seed as i32, i, n, 7);
        let z = -80.0 + h(0) * 155.0;
        let a = h(1) * TAU;
        let (p, n) = body.surface(z, a);
        let rr = 3.0 + h(2) * 4.5;
        x.pod(p + n * rr * 0.4, rr, rr * 1.5, &kit.hull);
        x.glow(Sphere::new(rr * 0.22).mesh().ico(2).unwrap(), &kit.glow, Transform::from_translation(p + n * rr * 1.3));
    }
    // Chimneys up its back, breathing light.
    for (i, z) in [-50.0f32, -20.0, 10.0, 40.0].iter().enumerate() {
        let (p, n) = body.surface(*z, FRAC_PI_2 + (i as f32 - 1.5) * 0.25);
        let hgt = 10.0 + (i % 2) as f32 * 6.0;
        x.add(Cylinder::new(2.4, hgt), &kit.hull, Transform::from_translation(p + n * hgt * 0.45).with_rotation(Quat::from_rotation_arc(Vec3::Y, n)));
        x.glow(Torus::new(1.6, 2.6).mesh().major_resolution(24).minor_resolution(4).build(), &kit.glow, Transform::from_translation(p + n * hgt * 0.95).with_rotation(Quat::from_rotation_arc(Vec3::Y, n)));
    }
    for a in 0..5 {
        let a = a as f32 / 5.0 * TAU + 0.3;
        x.band(body, -88.0, 88.0, a - 0.01, a + 0.01, 1.035, &kit.window, true);
    }
    let _ = c;
}

// --- The Long Turning: the Oruun spine under its wheels ------------------

const R: f32 = 16.0;
const HALF: f32 = 150.0;

fn spine_hull(cy: f32) -> Volume {
    Volume::new(
        &[
            k(-HALF, 3.0, 3.0, cy),
            k(-HALF + 4.0, 13.0, 13.0, cy),
            k(-HALF + 10.0, R, R, cy),
            k(-40.0, R, R, cy),
            k(-37.0, R + 3.0, R + 3.0, cy),
            k(-25.0, R + 3.0, R + 3.0, cy),
            k(-22.0, R, R, cy),
            k(HALF - 10.0, R, R, cy),
            k(HALF - 5.0, 9.0, 9.0, cy),
            k(HALF - 2.0, 3.0, 3.0, cy),
        ],
        2.0,
    )
}

fn long_decks(kit: &Kit) -> Vec<Level> {
    let race = kit.race;
    let h = move || home(race);
    let homes = move |d: usize, i: usize| -> (Vec<Room>, Vec<Room>) {
        let mut p = vec![h(), h(), h()];
        let mut s = vec![h(), h(), h()];
        p[(i + d) % 3] = if (i + d) % 2 == 0 { bar(race) } else { rm(Garden).win() };
        s[(i + 2 * d) % 3] = if d == 0 { rm(Shop) } else { rm(Cabin).win() };
        p.push(rm(Lift));
        s.push(rm(Lift));
        (p, s)
    };
    let secs = vec![
        Sec::Side(
            48.0,
            Box::new(move |d| match d {
                0 => (vec![rm(Airlock).lock(-1), rm(Shop), rm(Shop), rm(Lift)], vec![rm(Airlock).lock(1), rm(Medbay), rm(Shop), rm(Lift)]),
                _ => homes(d, 0),
            }),
        ),
        Sec::Halls(
            30.0,
            Box::new(|d| match d {
                0 => Some(r(Park, 30.0).win().tall(1)),
                2 => Some(r(Lounge, 30.0).win()),
                _ => None,
            }),
        ),
        Sec::Side(48.0, Box::new(move |d| homes(d, 1))),
        // The Turning: the promenade three storeys tall at the city's heart,
        // where the families meet under their names.
        Sec::Halls(30.0, Box::new(|d| (d == 0).then(|| r(Promenade, 30.0).win().tall(2)))),
        Sec::Side(48.0, Box::new(move |d| homes(d, 2))),
        Sec::Halls(
            30.0,
            Box::new(|d| match d {
                0 => Some(r(Garden, 30.0).win().tall(1)),
                2 => Some(r(Shrine, 30.0).win()),
                _ => None,
            }),
        ),
        Sec::Side(
            36.0,
            Box::new(move |d| match d {
                0 => (vec![rm(Lift), rm(Cargo).lock(-1), rm(Storage)], vec![rm(Lift), rm(Cargo).lock(1), rm(Engineering)]),
                1 => (vec![rm(Lift), rm(Ops).win(), h()], vec![rm(Lift), rm(Lab).win(), h()]),
                _ => (vec![rm(Lift), h(), h()], vec![rm(Lift), h(), bar(race)]),
            }),
        ),
    ];
    stack(kit, 3, 3.4, -135.0, 14.0, &secs)
}

fn long_outside(cx: &mut Ctx, x: &mut Ext, kit: &Kit, body: &Volume, cy: f32, seed: u32) {
    let c = |z: f32| Vec3::new(0.0, cy, z);
    let solar_m = solar_mat(cx);
    drums(x, body, &[-HALF + 8.0, -110.0, -70.0, -38.0, -24.0, 20.0, 70.0, 110.0, HALF - 9.0], 2.4);
    guide_ring(x, c(-HALF - 0.5), 10.0, 16);
    lamp_ring(x, body, -HALF + 12.0, 24, 0.5);
    lamp_ring(x, body, HALF - 12.0, 24, 0.5);
    let hub = R + 0.6;
    gyre(x, c(30.0), hub, 100.0, 7.0, 8, 0.04, seed as i32);
    gyre(x, c(75.0), hub, 120.0, 7.5, 8, -0.035, seed as i32 + 1);
    gyre(x, c(120.0), hub, 100.0, 7.0, 8, 0.04, seed as i32 + 2);
    for s in [-1.0f32, 1.0] {
        solar(x, &solar_m, Vec3::new(s * (R - 0.2), cy, -90.0), s, 6, 30.0, 26.0);
    }
    radiators(x, c(-60.0) + Vec3::Y * R, Vec3::Y, 5, 26.0, 8.0, 10.0);
    x.add(Cylinder::new(0.7, 30.0), &kit.hull_dark, Transform::from_translation(c(HALF + 14.0)).with_rotation(super::deco::along()));
    x.beacons.push((c(HALF + 30.0), 1.2, true, 0.0));
}

/// A race's habitat at `at`.
fn habitat(cx: &mut Ctx, at: Transform, race: Race, name: &'static str, title: &'static str, blurb: &'static str, seed: u32, poi: Color) -> Built {
    let kit = cx.fa.kit(race).clone();
    let (cy, body, levels) = match race {
        Race::Human => (6.8, saucer_hull(6.8), saucer_decks(&kit)),
        Race::Tessari => (6.8, hourglass_hull(6.8), hourglass_decks(&kit)),
        Race::Vorr => (6.8, fortress_hull(6.8), fortress_decks(&kit)),
        Race::Ixil => (9.5, hive_hull(9.5), hive_decks(&kit)),
        _ => (5.1, spine_hull(5.1), long_decks(&kit)),
    };
    let hull = Hull::new(vec![body.clone()]);
    let spec = Spec { name, title, blurb, hull: hull.clone(), levels, abandoned: false, crew: 36, seed, flyable: false };
    let built = build(cx, &kit, &spec, at, poi);
    let mut x = Ext::new(&kit, &built);
    match race {
        Race::Human => saucer_outside(&mut x, &kit, cy),
        Race::Tessari => hourglass_outside(&mut x, &kit, &body, cy),
        Race::Vorr => fortress_outside(&mut x, &kit, cy),
        Race::Ixil => hive_outside(&mut x, &kit, &body, cy, seed),
        _ => long_outside(cx, &mut x, &kit, &body, cy, seed),
    }
    x.finish(cx, false);
    built
}

pub fn human(cx: &mut Ctx, at: Transform) -> Built {
    habitat(cx, at, Race::Human, "NEW HARBOUR", "CONCORD HABITAT NEW HARBOUR", "A great saucer, two hundred and forty metres across: thirty thousand people in homes round its rim, shop arcades either side, and at its heart the Commons, a park four storeys tall.", 611, Color::srgb(0.55, 0.7, 0.95))
}

pub fn tessari(cx: &mut Ctx, at: Transform) -> Built {
    habitat(cx, at, Race::Tessari, "THE QUIET ORCHARD", "TESSARI HABITAT THE QUIET ORCHARD", "An hourglass of pearl and glass: an orchard four storeys tall in one bulb, terraced gardens and tea houses in the other, and the scholars' houses in the narrow waist between.", 612, Color::srgb(0.7, 0.9, 1.0))
}

pub fn vorr(cx: &mut Ctx, at: Transform) -> Built {
    habitat(cx, at, Race::Vorr, "GRAKKUL HOLD", "VORR HABITAT GRAKKUL HOLD", "A Vorr hold, stepped like a fortress: clan halls in its tiers, towers at the corners of the keep, and inside the keep a market hall four storeys tall. Visitors are welcome. Visitors are watched.", 613, Color::srgb(1.0, 0.5, 0.3))
}

pub fn ixil(cx: &mut Ctx, at: Transform) -> Built {
    habitat(cx, at, Race::Ixil, "THE GREAT BROOD", "IXIL HABITAT THE GREAT BROOD", "An Ixil hive, grown, not built: an egg of ribbed hull crusted with brood pods, and inside it a forest of glowing fungus five storeys tall. Its halls are high, its people tall, and nobody sits down.", 614, Color::srgb(0.75, 0.5, 1.0))
}

pub fn oruun(cx: &mut Ctx, at: Transform) -> Built {
    habitat(cx, at, Race::Oruun, "THE LONG TURNING", "ORUUN HABITAT THE LONG TURNING", "An Oruun home under three wheels, older than the Concord: three long decks of homes, gardens and parks round the Turning, where every family's name is carved.", 615, Color::srgb(1.0, 0.78, 0.45))
}
