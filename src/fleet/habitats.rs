//! The great habitats: where people live. Each race's waystation is a post
//! (customs, a bar, a few bunks); these are the cities. Like the big
//! orbital: a long spine of decks, and round it huge counter-rotating rings
//! under spin, their rims lit window on window, with radiators, solar wings
//! and masts to suit the race that built it.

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

fn spine(cy: f32) -> Volume {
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

/// Four decks of homes: halls, gardens, a market, a school, a clinic, and
/// quarters by the hundred, all down one spine.
fn decks(kit: &super::kit::Kit) -> Vec<Level> {
    let mut levels = Vec::new();
    for d in 0..4 {
        let y = d as f32 * 3.4;
        let mut l = Level::new(kit, y, -HALF + 12.0).wmax(13.0).hmax(14.0);
        l = l.hall(match d {
            0 => r(Cargo, 12.0),
            1 => r(Ops, 12.0).win(),
            2 => r(Lounge, 12.0).win(),
            _ => r(Garden, 12.0).win(),
        });
        let (mut p, mut s) = (
            vec![r(Quarters, 12.0).win(), r(Airlock, 12.0).lock(-1), r(Quarters, 12.0).win(), r(Lift, 12.0)],
            vec![r(Mess, 12.0).win(), r(Airlock, 12.0).lock(1), r(Galley, 12.0), r(Lift, 12.0)],
        );
        match d {
            0 => p[0] = r(Stairs, 12.0),
            1 => {
                p[0] = r(StairsTop, 12.0);
                p[1] = r(Cabin, 12.0).win();
                s[1] = r(Cabin, 12.0).win();
            }
            _ => {
                p[1] = r(Cabin, 12.0).win();
                s[1] = r(Quarters, 12.0).win();
            }
        }
        l = l.spine(48.0, p, s);
        l = match d {
            0 => l.hall(r(Hold, 30.0).tall(1)),
            1 => l.void(30.0),
            2 => l.hall(r(Garden, 30.0).win().tall(1)),
            _ => l.void(30.0),
        };
        let (p, s) = match d {
            0 => (vec![r(Lift, 12.0), r(Cargo, 12.0).lock(-1), r(Storage, 12.0), r(Storage, 12.0)], vec![r(Lift, 12.0), r(Cargo, 12.0).lock(1), r(Armory, 12.0), r(Brig, 12.0)]),
            1 => (vec![r(Lift, 12.0), r(Medbay, 12.0), r(Lab, 12.0).win(), r(Quarters, 12.0).win()], vec![r(Lift, 12.0), r(Medbay, 12.0), r(Shrine, 12.0), r(Quarters, 12.0).win()]),
            _ => (vec![r(Lift, 12.0), r(Cabin, 12.0).win(), r(Quarters, 12.0).win(), r(Cabin, 12.0).win()], vec![r(Lift, 12.0), r(Mess, 12.0).win(), r(Lounge, 12.0).win(), r(Cabin, 12.0).win()]),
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
    let body = spine(cy);
    let hull = Hull::new(vec![body.clone()]);
    let spec = Spec { name, title, blurb, hull: hull.clone(), levels: decks(&kit), abandoned: false, crew: 24, seed, flyable: false };
    let built = build(cx, &kit, &spec, at, poi);
    let solar_m = solar_mat(cx);
    let mut x = Ext::new(&kit, &built);
    let c = |z: f32| Vec3::new(0.0, cy, z);
    drums(&mut x, &body, &[-HALF + 8.0, -110.0, -70.0, -38.0, -24.0, 20.0, 70.0, 110.0, HALF - 9.0], 2.4);
    guide_ring(&mut x, c(-HALF - 0.5), 10.0, 16);
    lamp_ring(&mut x, &body, -HALF + 12.0, 24, 0.5);
    lamp_ring(&mut x, &body, HALF - 12.0, 24, 0.5);
    let hub = R + 0.6;
    match race {
        Race::Human => {
            // Two great wheels, turning opposite ways, like the orbital's.
            gyre(&mut x, c(55.0), hub, 120.0, 7.0, 8, 0.035, seed as i32);
            gyre(&mut x, c(105.0), hub, 120.0, 7.0, 8, -0.035, seed as i32 + 1);
            for s in [-1.0f32, 1.0] {
                solar(&mut x, &solar_m, Vec3::new(s * (R - 0.2), cy, -80.0), s, 6, 26.0, 22.0);
            }
            radiators(&mut x, c(-60.0) + Vec3::Y * R, Vec3::Y, 6, 30.0, 9.0, 11.0);
            radiators(&mut x, c(-60.0) - Vec3::Y * R, Vec3::NEG_Y, 6, 30.0, 9.0, 11.0);
            dish(&mut x, c(-120.0) + Vec3::Y * (R - 0.2), Vec3::new(0.0, 1.0, -0.3), 8.0);
        }
        Race::Tessari => {
            // One vast slow ring of pearl, and pearl domes up the spine:
            // gardens under glass.
            gyre(&mut x, c(80.0), hub, 150.0, 9.0, 12, 0.025, seed as i32);
            for (i, z) in [-110.0f32, -70.0, 10.0, 40.0].iter().enumerate() {
                let a = i as f32 * 1.7;
                let d = Vec3::new(a.cos(), a.sin(), 0.0);
                x.add(Cylinder::new(0.8, 14.0), &kit.metal, Transform::from_translation(c(*z) + d * (R + 6.0)).with_rotation(Quat::from_rotation_arc(Vec3::Y, d)));
                x.add(Sphere::new(11.0).mesh().uv(32, 16), &kit.hull, Transform::from_translation(c(*z) + d * (R + 20.0)));
                x.glow(Torus::new(10.6, 11.4).mesh().major_resolution(48).build(), &kit.window, Transform::from_translation(c(*z) + d * (R + 20.0)).with_rotation(Quat::from_rotation_arc(Vec3::Y, d)));
            }
            dish(&mut x, c(-130.0) + Vec3::Y * (R - 0.2), Vec3::Y, 7.0);
        }
        Race::Vorr => {
            // Three squat armoured drums of barracks, turning slowly, and
            // armour slabs down the spine between radiator banks.
            for (i, z) in [30.0f32, 70.0, 110.0].iter().enumerate() {
                gyre(&mut x, c(*z), hub, 70.0, 11.0, 4, if i % 2 == 0 { 0.05 } else { -0.05 }, seed as i32 + i as i32);
            }
            for z in [-120.0f32, -95.0, -70.0, -10.0] {
                for a in 0..6 {
                    let a = a as f32 / 6.0 * TAU + 0.26;
                    let d = Vec3::new(a.cos(), a.sin(), 0.0);
                    x.add(Cuboid::new(11.0, 2.0, 18.0), &kit.hull_dark, Transform::from_translation(c(z) + d * (R + 0.6)).with_rotation(Quat::from_rotation_z(a - FRAC_PI_2)));
                }
            }
            for s in [-1.0f32, 1.0] {
                radiators(&mut x, c(-45.0) + Vec3::X * s * R, Vec3::X * s, 4, 26.0, 8.0, 9.0);
            }
        }
        Race::Ixil => {
            // A cluster of brood bulbs grown along the spine, and two rings
            // of cocoons turning about it.
            gyre(&mut x, c(60.0), hub, 95.0, 9.0, 7, 0.04, seed as i32);
            gyre(&mut x, c(110.0), hub, 75.0, 8.0, 5, -0.05, seed as i32 + 1);
            for i in 0..14 {
                let a = i as f32 * 2.4;
                let z = -120.0 + i as f32 * 11.0;
                let d = Vec3::new(a.cos(), a.sin(), 0.0);
                let rr = 5.0 + crate::textures::hash3(seed as i32, i, 0, 3) * 6.0;
                x.pod(c(z) + d * (R + rr * 0.6), rr, rr * 1.5, &kit.hull);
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
    // A mast at its tail with a beacon.
    x.add(Cylinder::new(0.7, 30.0), &kit.hull_dark, Transform::from_translation(c(HALF + 14.0)).with_rotation(super::deco::along()));
    x.beacons.push((c(HALF + 30.0), 1.2, true, 0.0));
    x.finish(cx, false);
    built
}

pub fn human(cx: &mut Ctx, at: Transform) -> Built {
    habitat(cx, at, Race::Human, "NEW HARBOUR", "CONCORD HABITAT NEW HARBOUR", "Thirty thousand people under spin: two wheels of homes, schools and parks, and a spine of shops, clinics and a market that never closes.", 611, Color::srgb(0.55, 0.7, 0.95))
}

pub fn tessari(cx: &mut Ctx, at: Transform) -> Built {
    habitat(cx, at, Race::Tessari, "THE QUIET ORCHARD", "TESSARI HABITAT THE QUIET ORCHARD", "A Tessari city: one great pearl ring, its gardens under glass domes, everyone in it either a scholar, a gardener or both.", 612, Color::srgb(0.7, 0.9, 1.0))
}

pub fn vorr(cx: &mut Ctx, at: Transform) -> Built {
    habitat(cx, at, Race::Vorr, "GRAKKUL HOLD", "VORR HABITAT GRAKKUL HOLD", "A Vorr hold: three armoured barrack drums, a clan in each, and a spine of forges and mess halls. Visitors are welcome. Visitors are watched.", 613, Color::srgb(1.0, 0.5, 0.3))
}

pub fn ixil(cx: &mut Ctx, at: Transform) -> Built {
    habitat(cx, at, Race::Ixil, "THE GREAT BROOD", "IXIL HABITAT THE GREAT BROOD", "An Ixil brood-city, grown, not built. Its bulbs pulse slowly. Nobody who has been inside can say how many live there.", 614, Color::srgb(0.75, 0.5, 1.0))
}

pub fn oruun(cx: &mut Ctx, at: Transform) -> Built {
    habitat(cx, at, Race::Oruun, "THE LONG TURNING", "ORUUN HABITAT THE LONG TURNING", "An Oruun home under three wheels, older than the Concord. Every family on it has its name carved on the rim of the wheel it lives in.", 615, Color::srgb(1.0, 0.78, 0.45))
}
