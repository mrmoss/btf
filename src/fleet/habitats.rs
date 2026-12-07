//! The great habitats: where people live. Each race's waystation is a post
//! (customs, a bar, a few bunks); these are the cities: a long spine of
//! decks of homes, shops, a promenade, parks and gardens, and outside it a
//! shape all the race's own. The Concord's hab cylinders, the Tessari's
//! domes and orchard bulb, the Vorr's armoured keeps, the Ixil's grown
//! bulbs and pods; only the Oruun build wheels.

use bevy::prelude::*;
use std::f32::consts::{FRAC_PI_2, TAU};

use super::{
    deco::Ext,
    hull::{k, Hull, Volume},
    kit::Race,
    oruun::{dish, drums, gyre, guide_ring, lamp_ring, radiators, solar, solar_mat},
    plan::{build, r, Built, Ctx, Kind::*, Level, Spec},
};

/// The spine's radius, and its half length.
const R: f32 = 16.0;
const HALF: f32 = 150.0;

/// The spine: round for most, an octagonal armoured block for the Vorr,
/// swelling into grown bulbs for the Ixil, its prow drawn to a point for
/// the Tessari.
fn spine(race: Race, cy: f32) -> Volume {
    let mut keys = vec![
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
    ];
    match race {
        Race::Tessari => {
            keys[0] = k(-HALF - 20.0, 0.6, 0.6, cy);
            keys[1] = k(-HALF - 4.0, 9.0, 9.0, cy);
            Volume::new(&keys, 2.0)
        }
        Race::Vorr => Volume::new(&keys, 6.0).faceted(8),
        Race::Ixil => {
            keys = vec![
                k(-HALF, 4.0, 4.0, cy),
                k(-HALF + 8.0, R + 2.0, R + 1.0, cy),
                k(-110.0, R + 1.0, R + 1.0, cy),
                k(-90.0, R + 5.0, R + 4.0, cy),
                k(-70.0, R + 1.0, R + 1.0, cy),
                k(-40.0, R + 1.0, R + 1.0, cy),
                k(-20.0, R + 5.0, R + 4.0, cy),
                k(0.0, R + 1.0, R + 1.0, cy),
                k(40.0, R + 1.0, R + 1.0, cy),
                k(70.0, R + 4.0, R + 3.0, cy),
                k(HALF - 10.0, R, R, cy),
                k(HALF - 2.0, 5.0, 5.0, cy),
            ];
            Volume::new(&keys, 2.2)
        }
        _ => Volume::new(&keys, 2.0),
    }
}

/// Where people live: four decks down one spine. The docks and a two-storey
/// promenade of shops on the lowest; clinics, a school, a shrine and
/// quarters over it; a bar or mess hall and a two-storey park on the third;
/// gardens and homes at the top. Each race arranges it to suit itself.
fn decks(kit: &super::kit::Kit) -> Vec<Level> {
    let race = kit.race;
    // Homes: the Ixil sleep in cocoons, the Vorr in clan barracks.
    let home = || match race {
        Race::Ixil => r(Cocoons, 12.0).win(),
        Race::Vorr => r(Barracks, 12.0).win(),
        _ => r(Quarters, 12.0).win(),
    };
    let cab = || r(Cabin, 12.0).win();
    let shop = || r(Shop, 12.0);
    // A place to eat and drink: a bar, a tea house, a mess hall.
    let bar = || match race {
        Race::Vorr => r(Mess, 12.0).win(),
        _ => r(Lounge, 12.0).win(),
    };
    let mut levels = Vec::new();
    for d in 0..4 {
        let y = d as f32 * 3.4;
        let mut l = Level::new(kit, y, -HALF + 12.0).wmax(13.0).hmax(14.0);
        l = l.hall(match d {
            0 => r(Cargo, 12.0),
            1 => r(Ops, 12.0).win(),
            2 => bar(),
            _ => r(Garden, 12.0).win(),
        });
        let (p, s) = match d {
            0 => (vec![r(Stairs, 12.0), r(Airlock, 12.0).lock(-1), shop(), r(Lift, 12.0)], vec![shop(), r(Airlock, 12.0).lock(1), shop(), r(Lift, 12.0)]),
            1 => (vec![r(StairsTop, 12.0), cab(), home(), r(Lift, 12.0)], vec![r(Medbay, 12.0), cab(), home(), r(Lift, 12.0)]),
            2 => (vec![home(), cab(), home(), r(Lift, 12.0)], vec![r(Mess, 12.0).win(), home(), r(Galley, 12.0), r(Lift, 12.0)]),
            _ => (vec![home(), cab(), home(), r(Lift, 12.0)], vec![home(), if race == Race::Tessari { r(Garden, 12.0).win() } else { cab() }, home(), r(Lift, 12.0)]),
        };
        l = l.spine(48.0, p, s);
        l = match d {
            0 => l.hall(r(Promenade, 30.0).win().tall(1)),
            1 => l.void(30.0),
            2 => l.hall(r(Park, 30.0).win().tall(1)),
            _ => l.void(30.0),
        };
        let (p, s) = match d {
            0 => (vec![r(Lift, 12.0), r(Cargo, 12.0).lock(-1), shop(), r(Storage, 12.0)], vec![r(Lift, 12.0), r(Cargo, 12.0).lock(1), bar(), shop()]),
            1 => (
                vec![r(Lift, 12.0), r(Medbay, 12.0), r(Lab, 12.0).win(), home()],
                vec![r(Lift, 12.0), if race == Race::Ixil { r(Hatchery, 12.0) } else { r(Shrine, 12.0) }, bar(), home()],
            ),
            2 => (vec![r(Lift, 12.0), home(), cab(), home()], vec![r(Lift, 12.0), shop(), r(Garden, 12.0).win(), home()]),
            _ => (vec![r(Lift, 12.0), home(), cab(), home()], vec![r(Lift, 12.0), home(), bar(), cab()]),
        };
        l = l.spine(48.0, p, s);
        l = match d {
            0 => l.hall(r(Engineering, 30.0).tall(3)),
            _ => l.void(30.0),
        };
        levels.push(l);
    }
    levels
}

/// A race's habitat at `at`.
fn habitat(cx: &mut Ctx, at: Transform, race: Race, name: &'static str, title: &'static str, blurb: &'static str, seed: u32, poi: Color) -> Built {
    let kit = cx.fa.kit(race).clone();
    let cy = 6.5;
    let body = spine(race, cy);
    let hull = Hull::new(vec![body.clone()]);
    let spec = Spec { name, title, blurb, hull: hull.clone(), levels: decks(&kit), abandoned: false, crew: 36, seed, flyable: false };
    let built = build(cx, &kit, &spec, at, poi);
    let solar_m = solar_mat(cx);
    let mut x = Ext::new(&kit, &built);
    let c = |z: f32| Vec3::new(0.0, cy, z);
    if race != Race::Ixil {
        drums(&mut x, &body, &[-HALF + 8.0, -110.0, -70.0, -38.0, -24.0, 20.0, 70.0, 110.0, HALF - 9.0], 2.4);
    }
    guide_ring(&mut x, c(-HALF - if race == Race::Tessari { 20.5 } else { 0.5 }), 10.0, 16);
    lamp_ring(&mut x, &body, -HALF + 12.0, 24, 0.5);
    lamp_ring(&mut x, &body, HALF - 12.0, 24, 0.5);
    let hub = R + 0.6;
    match race {
        Race::Human => {
            // A bundle of four long hab cylinders laid along the spine aft,
            // each touching it, lit window on window, domed at both ends:
            // most of the city lives in them.
            for i in 0..4 {
                let a = i as f32 / 4.0 * TAU + TAU / 8.0;
                let d = Vec3::new(a.cos(), a.sin(), 0.0);
                let rr = 9.0;
                let axis = c(90.0) + d * (R + rr - 0.5);
                x.add(Cylinder::new(rr, 96.0).mesh().resolution(40).build(), &kit.hull, Transform::from_translation(axis).with_rotation(super::deco::along()));
                for e in [-1.0f32, 1.0] {
                    x.add(Sphere::new(rr).mesh().uv(32, 16), &kit.hull, Transform::from_translation(axis + Vec3::Z * e * 48.0).with_scale(Vec3::new(1.0, 1.0, 0.45)));
                }
                // Bands of windows round it, and lit strips along it.
                for j in 0..7 {
                    let z = 90.0 - 39.0 + j as f32 * 13.0;
                    x.glow(Torus::new(rr - 0.05, rr + 0.25).mesh().major_resolution(48).minor_resolution(4).build(), &kit.window, Transform::from_translation(Vec3::new(axis.x, axis.y, z)).with_rotation(super::deco::along()));
                }
                for j in 0..3 {
                    let b = a + (j as f32 - 1.0) * 0.6;
                    let o = Vec3::new(b.cos(), b.sin(), 0.0);
                    x.glow(Cuboid::new(0.5, 0.5, 90.0), &kit.window, Transform::from_translation(axis + o * (rr + 0.05)));
                }
                x.beacons.push((axis + Vec3::Z * 52.5, 0.8, i % 2 == 0, i as f32 * 0.25));
            }
            for s in [-1.0f32, 1.0] {
                solar(&mut x, &solar_m, Vec3::new(s * (R - 0.2), cy, -80.0), s, 6, 26.0, 22.0);
            }
            radiators(&mut x, c(-60.0) + Vec3::Y * R, Vec3::Y, 6, 30.0, 9.0, 11.0);
            radiators(&mut x, c(-60.0) - Vec3::Y * R, Vec3::NEG_Y, 6, 30.0, 9.0, 11.0);
            dish(&mut x, c(-120.0) + Vec3::Y * (R - 0.2), Vec3::new(0.0, 1.0, -0.3), 8.0);
        }
        Race::Tessari => {
            // Gardens under glass: pearl domes up the spine on stems, and at
            // its tail one vast glass bulb of orchard, lit from within; a
            // long needle prow.
            for (i, z) in [-110.0f32, -70.0, 10.0, 40.0, 75.0, 110.0].iter().enumerate() {
                let a = i as f32 * 2.1 + 0.4;
                let d = Vec3::new(a.cos(), a.sin(), 0.0);
                let rr = if i % 2 == 0 { 11.0 } else { 8.0 };
                x.add(Cylinder::new(0.9, 14.0), &kit.metal, Transform::from_translation(c(*z) + d * (R + 6.0)).with_rotation(Quat::from_rotation_arc(Vec3::Y, d)));
                x.add(Sphere::new(rr).mesh().uv(32, 16), &kit.hull, Transform::from_translation(c(*z) + d * (R + 9.0 + rr)));
                x.glow(Torus::new(rr - 0.4, rr + 0.4).mesh().major_resolution(48).build(), &kit.window, Transform::from_translation(c(*z) + d * (R + 9.0 + rr)).with_rotation(Quat::from_rotation_arc(Vec3::Y, d)));
            }
            let bulb = c(HALF + 20.0);
            x.add(Cylinder::new(6.0, 14.0), &kit.metal, Transform::from_translation(c(HALF + 2.0)).with_rotation(super::deco::along()));
            x.add(Sphere::new(26.0).mesh().uv(48, 24), &kit.hull_glass, Transform::from_translation(bulb));
            x.add(Sphere::new(22.0).mesh().uv(32, 16), &kit.plant, Transform::from_translation(bulb - Vec3::Y * 9.0).with_scale(Vec3::new(1.0, 0.45, 1.0)));
            x.glow(Sphere::new(1.6).mesh().uv(16, 8), &kit.glow, Transform::from_translation(bulb + Vec3::Y * 14.0));
            for i in 0..8 {
                let a = i as f32 / 8.0 * TAU;
                x.add(Torus::new(25.6, 26.4).mesh().major_resolution(64).minor_resolution(6).build(), &kit.accent, Transform::from_translation(bulb).with_rotation(Quat::from_rotation_z(a) * Quat::from_rotation_x(FRAC_PI_2)));
            }
            dish(&mut x, c(-130.0) + Vec3::Y * (R - 0.2), Vec3::Y, 7.0);
        }
        Race::Vorr => {
            // An octagonal armoured block: heavy keeps clamped round it, a
            // pair of tall watchtowers, armour slabs, radiators.
            for z in [40.0f32, 80.0, 120.0] {
                for a in 0..4 {
                    let a = a as f32 / 4.0 * TAU;
                    let d = Vec3::new(a.cos(), a.sin(), 0.0);
                    x.add(Cuboid::new(16.0, 9.0, 26.0), &kit.hull, Transform::from_translation(c(z) + d * (R + 3.5)).with_rotation(Quat::from_rotation_z(a - FRAC_PI_2)));
                    x.add(Cuboid::new(17.0, 1.0, 27.0), &kit.hull_dark, Transform::from_translation(c(z) + d * (R + 8.4)).with_rotation(Quat::from_rotation_z(a - FRAC_PI_2)));
                    for j in 0..4 {
                        let zz = z - 9.0 + j as f32 * 6.0;
                        x.glow(Cuboid::new(9.0, 0.4, 1.2), &kit.window, Transform::from_translation(c(zz) + d * (R + 8.0) + Quat::from_rotation_z(a - FRAC_PI_2) * Vec3::new(0.0, 0.0, 0.0)).with_rotation(Quat::from_rotation_z(a - FRAC_PI_2)));
                    }
                }
            }
            for z in [60.0f32, 100.0] {
                x.add(Cuboid::new(9.0, 36.0, 9.0), &kit.hull, Transform::from_translation(c(z) + Vec3::Y * (R + 16.0)));
                x.add(Cuboid::new(12.0, 3.0, 12.0), &kit.hull_dark, Transform::from_translation(c(z) + Vec3::Y * (R + 35.0)));
                for j in 0..6 {
                    x.glow(Cuboid::new(9.2, 0.5, 9.2), &kit.window, Transform::from_translation(c(z) + Vec3::Y * (R + 6.0 + j as f32 * 4.5)).with_scale(Vec3::new(1.0, 1.0, 0.98)));
                }
                x.beacons.push((c(z) + Vec3::Y * (R + 37.5), 1.0, false, z * 0.01));
            }
            for z in [-120.0f32, -95.0, -70.0, -10.0] {
                for a in 0..8 {
                    let a = a as f32 / 8.0 * TAU + TAU / 16.0;
                    let d = Vec3::new(a.cos(), a.sin(), 0.0);
                    x.add(Cuboid::new(11.0, 1.6, 18.0), &kit.hull_dark, Transform::from_translation(c(z) + d * (R + 0.4)).with_rotation(Quat::from_rotation_z(a - FRAC_PI_2)));
                }
            }
            for s in [-1.0f32, 1.0] {
                radiators(&mut x, c(-45.0) + Vec3::X * s * R, Vec3::X * s, 4, 26.0, 8.0, 9.0);
            }
        }
        Race::Ixil => {
            // Grown, not built: a ribbed spine swelling in bulbs, clusters of
            // brood pods wound round it in a slow spiral, two great bulbs
            // fore and aft, faintly glowing seams.
            for i in 0..26 {
                let z = -HALF + 12.0 + i as f32 * 11.0;
                x.rib(&body, z, 1.4, 1.03, &kit.hull_dark);
            }
            for i in 0..22 {
                let a = i as f32 * 0.9;
                let z = -120.0 + i as f32 * 11.0;
                let d = Vec3::new(a.cos(), a.sin(), 0.0);
                let rr = 5.0 + crate::textures::hash3(seed as i32, i, 0, 3) * 5.0;
                x.pod(c(z) + d * (R + rr * 0.5), rr, rr * 1.6, &kit.hull);
                x.glow(Sphere::new(rr * 0.25).mesh().ico(2).unwrap(), &kit.glow, Transform::from_translation(c(z) + d * (R + rr * 1.45)));
            }
            for (z, rr) in [(-HALF - 6.0, 15.0f32), (HALF + 12.0, 20.0)] {
                x.add(Sphere::new(rr).mesh().uv(32, 16), &kit.hull, Transform::from_translation(c(z)).with_scale(Vec3::new(1.0, 1.0, 1.3)));
            }
            for a in 0..3 {
                let a = a as f32 / 3.0 * TAU + 0.5;
                x.band(&body, -HALF + 14.0, HALF - 12.0, a - 0.012, a + 0.012, 1.035, &kit.window, true);
            }
        }
        _ => {
            // (Oruun.) Three gyre wheels of homes, banded, solar wings aft.
            gyre(&mut x, c(30.0), hub, 100.0, 7.0, 8, 0.04, seed as i32);
            gyre(&mut x, c(75.0), hub, 120.0, 7.5, 8, -0.035, seed as i32 + 1);
            gyre(&mut x, c(120.0), hub, 100.0, 7.0, 8, 0.04, seed as i32 + 2);
            for s in [-1.0f32, 1.0] {
                solar(&mut x, &solar_m, Vec3::new(s * (R - 0.2), cy, -90.0), s, 6, 30.0, 26.0);
            }
            radiators(&mut x, c(-60.0) + Vec3::Y * R, Vec3::Y, 5, 26.0, 8.0, 10.0);
        }
    }
    // A mast at its tail with a beacon (the Tessari's tail is their orchard).
    if race != Race::Tessari && race != Race::Ixil {
        x.add(Cylinder::new(0.7, 30.0), &kit.hull_dark, Transform::from_translation(c(HALF + 14.0)).with_rotation(super::deco::along()));
        x.beacons.push((c(HALF + 30.0), 1.2, true, 0.0));
    }
    x.finish(cx, false);
    built
}

pub fn human(cx: &mut Ctx, at: Transform) -> Built {
    habitat(cx, at, Race::Human, "NEW HARBOUR", "CONCORD HABITAT NEW HARBOUR", "Thirty thousand people in four long cylinders: homes, schools and parks, and down the spine a promenade of shops and bars that never closes.", 611, Color::srgb(0.55, 0.7, 0.95))
}

pub fn tessari(cx: &mut Ctx, at: Transform) -> Built {
    habitat(cx, at, Race::Tessari, "THE QUIET ORCHARD", "TESSARI HABITAT THE QUIET ORCHARD", "A Tessari city: gardens under pearl domes, an orchard in a bulb of glass, and tea houses on every deck. Everyone in it is a scholar, a gardener or both.", 612, Color::srgb(0.7, 0.9, 1.0))
}

pub fn vorr(cx: &mut Ctx, at: Transform) -> Built {
    habitat(cx, at, Race::Vorr, "GRAKKUL HOLD", "VORR HABITAT GRAKKUL HOLD", "A Vorr hold: an armoured block of clan keeps and watchtowers, mess halls and a market hall at its heart. Visitors are welcome. Visitors are watched.", 613, Color::srgb(1.0, 0.5, 0.3))
}

pub fn ixil(cx: &mut Ctx, at: Transform) -> Built {
    habitat(cx, at, Race::Ixil, "THE GREAT BROOD", "IXIL HABITAT THE GREAT BROOD", "An Ixil city, grown, not built: bulbs and brood pods wound round a ribbed spine. Its halls are tall, its people taller, and nobody sits down.", 614, Color::srgb(0.75, 0.5, 1.0))
}

pub fn oruun(cx: &mut Ctx, at: Transform) -> Built {
    habitat(cx, at, Race::Oruun, "THE LONG TURNING", "ORUUN HABITAT THE LONG TURNING", "An Oruun home under three wheels, older than the Concord. Every family on it has its name carved on the rim of the wheel it lives in.", 615, Color::srgb(1.0, 0.78, 0.45))
}
