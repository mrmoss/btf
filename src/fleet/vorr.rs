//! Vorr ships: built on heavy worlds by people who expect to be shot at.
//! Hard-faceted hulls, slab armour bolted over everything, ram prows, red
//! slit windows you can barely see out of, engines like furnace mouths.
//! Inside: low ceilings, narrow halls, blast doors every few metres.

use bevy::prelude::*;
use std::f32::consts::FRAC_PI_2;

use super::{
    deco::{make_flyable, Ext},
    hull::{fin, k, Hull, Volume},
    kit::Race,
    plan::{build, r, Built, Ctx, Kind::*, Level, Spec},
};

const POI: Color = Color::srgb(0.95, 0.45, 0.3);
const DECK: f32 = 3.2;

/// Armour slabs over a run of hull: on both flanks and the back, staggered.
pub(super) fn plates(x: &mut Ext, hull: &Hull, z0: f32, z1: f32, y: f32, pitch: f32) {
    let kit = x.kit;
    let mut z = z0;
    let mut i = 0;
    while z < z1 - pitch * 0.5 {
        let w = hull.skin_x(z + pitch * 0.5, y);
        if w > 1.0 {
            for s in [-1.0f32, 1.0] {
                let y0 = y - 1.4 + (i % 2) as f32 * 0.4;
                x.boxed(Vec3::new(s * w - 0.25, y0, z + 0.1).min(Vec3::new(s * (w + 0.35), y0 + 2.6, z + pitch - 0.1)), Vec3::new(s * w - 0.25, y0, z + 0.1).max(Vec3::new(s * (w + 0.35), y0 + 2.6, z + pitch - 0.1)), if i % 3 == 0 { &kit.accent } else { &kit.hull_dark });
            }
            let top = hull.top_y(0.0, z + pitch * 0.5);
            if top > f32::MIN {
                x.boxed(Vec3::new(-w * 0.55, top - 0.2, z + 0.15), Vec3::new(w * 0.55, top + 0.35, z + pitch - 0.15), &kit.hull_dark);
            }
        }
        z += pitch;
        i += 1;
    }
}

/// A square furnace-mouth drive block.
pub(super) fn furnace(x: &mut Ext, at: Vec3, w: f32, h: f32, len: f32) {
    let kit = x.kit;
    x.boxed(at + Vec3::new(-w * 0.5, -h * 0.5, -len), at + Vec3::new(w * 0.5, h * 0.5, 0.0), &kit.hull_dark);
    x.boxed(at + Vec3::new(-w * 0.55, -h * 0.55, -0.4), at + Vec3::new(w * 0.55, h * 0.55, 0.2), &kit.metal);
    x.engines.push((at + Vec3::Z * 0.25, w.min(h) * 0.42, 1.0, Vec3::Z));
}

/// A twin-gun turret on a barbette at `at` (on the hull top or flank).
pub(super) fn turret(x: &mut Ext, at: Vec3, s: f32, up: bool) {
    let kit = x.kit;
    let rot = if up { Quat::IDENTITY } else { Quat::from_rotation_z(-s * FRAC_PI_2) };
    let t = |o: Vec3| at + rot * o;
    x.add(Cylinder::new(1.9, 0.8).mesh().resolution(8).build(), &kit.hull_dark, Transform::from_translation(t(Vec3::Y * 0.4)).with_rotation(rot));
    x.add(Cuboid::new(3.0, 1.4, 3.4), &kit.accent, Transform::from_translation(t(Vec3::new(0.0, 1.4, 0.3))).with_rotation(rot));
    for o in [-0.7f32, 0.7] {
        x.add(Cuboid::new(0.4, 0.4, 6.5), &kit.metal, Transform::from_translation(t(Vec3::new(o, 1.5, -4.0))).with_rotation(rot));
    }
}

/// GORE TUSK assault boat: an armoured wedge with a troop bay and a ram. Flyable.
pub fn tusk(cx: &mut Ctx, at: Transform) -> Built {
    let kit = cx.fa.kit(Race::Vorr).clone();
    let body = Volume::new(&[k(-11.0, 1.0, 0.8, 1.2), k(-8.0, 2.8, 2.3, 1.2), k(-5.0, 3.4, 2.6, 1.2), k(6.0, 3.6, 2.6, 1.2), k(8.5, 3.2, 2.4, 1.2)], 3.0).faceted(8);
    let hull = Hull::new(vec![body.clone()]);
    let lv = Level::new(&kit, 0.0, -6.0).h(2.4).cw(0.8).bow_win().hall(r(Cockpit, 2.8)).hall(r(Barracks, 7.0).lock(1)).hall(r(Armory, 3.6));
    let spec = Spec { name: "GORE TUSK", title: "VORR ASSAULT BOAT GORE TUSK", blurb: "A Vorr boarding boat: ram first, then twelve angry passengers. The armour's thicker than the deck.", hull: hull.clone(), levels: vec![lv], abandoned: false, crew: 0, seed: 301, flyable: true };
    let built = build(cx, &kit, &spec, at, POI);
    let mut x = Ext::new(&kit, &built);
    // The ram: a spike forward of the cockpit.
    x.add(Cone { radius: 0.6, height: 4.0 }.mesh().resolution(6).build(), &kit.metal, Transform::from_xyz(0.0, 1.0, -12.6).with_rotation(Quat::from_rotation_x(-FRAC_PI_2)));
    plates(&mut x, &hull, -5.0, 6.0, 1.3, 2.2);
    for s in [-1.0f32, 1.0] {
        furnace(&mut x, Vec3::new(s * 1.8, 1.2, 9.6), 1.6, 1.6, 2.0);
        // (Low, under the lock's collar.)
        x.add(fin(Vec3::new(s * (hull.skin_x(3.0, -0.95) - 0.2), -0.95, 3.0), 5.0, Vec3::new(s * 5.0, -1.3, 4.5), 2.5, 0.35), &kit.hull_dark, Transform::default());
        x.light(Vec3::new(s * 5.0, -1.3, 5.6), 0.12, if s < 0.0 { &kit.red } else { &kit.green });
    }
    x.finish(cx, true);
    make_flyable(cx, &built, &hull, "GORE TUSK", crate::ship::Thrusters { main: 20.0, retro: 5.0, lateral: 3.5, vertical: 3.5, max_rate: Vec3::new(0.8, 0.7, 1.0), ang_accel: 1.4 });
    built
}

/// DEEP CHEWER ore barge: a long slab of hold behind a crew block, a
/// crusher at the bow mouth, ore in the hold two decks deep.
pub fn barge(cx: &mut Ctx, at: Transform) -> Built {
    let kit = cx.fa.kit(Race::Vorr).clone();
    let body = Volume::new(&[k(-62.0, 5.0, 3.0, 4.0), k(-58.0, 9.0, 5.6, 4.0), k(30.0, 9.0, 5.6, 4.0), k(34.0, 7.0, 4.6, 3.8)], 5.0).faceted(8);
    let crew = Volume::new(&[k(26.0, 6.0, 5.4, 4.4), k(56.0, 6.0, 5.4, 4.4), k(60.0, 4.0, 3.6, 4.4)], 4.0).faceted(8);
    let hull = Hull::new(vec![body.clone(), crew.clone()]);
    let l0 = Level::new(&kit, 0.0, -56.0)
        .hall(r(Machine, 10.0).tall(1))
        .hall(r(Hold, 74.0).tall(1).lock(2))
        .hall(r(Engineering, 10.0))
        .spine(18.0, vec![r(Barracks, 6.0), r(Stairs, 8.0), r(Galley, 4.0)], vec![r(Mess, 6.0), r(Storage, 8.0), r(Medbay, 4.0)]);
    let l1 = Level::new(&kit, DECK, -56.0)
        .void(10.0)
        .void(74.0)
        .hall(r(Ops, 10.0))
        .spine(18.0, vec![r(Quarters, 6.0).win(), r(StairsTop, 8.0), r(Armory, 4.0)], vec![r(Quarters, 6.0).win(), r(Lift, 8.0), r(Brig, 4.0)]);
    // (The bridge deck: up the lift from the quarters.)
    let l2 = Level::new(&kit, DECK * 2.0, 36.0).hall(r(Bridge, 8.0).win()).spine(8.0, vec![r(Cabin, 8.0)], vec![r(Lift, 8.0)]);
    let spec = Spec { name: "DEEP CHEWER", title: "VORR ORE BARGE DEEP CHEWER", blurb: "A Vorr ore barge: it eats asteroids at the front and keeps what it likes. Smells of rock dust and hot metal.", hull: hull.clone(), levels: vec![l0, l1, l2], abandoned: false, crew: 8, seed: 302, flyable: false };
    let built = build(cx, &kit, &spec, at, POI);
    let mut x = Ext::new(&kit, &built);
    // The crusher mouth: jaws round the bow, teeth inside.
    for s in [-1.0f32, 1.0] {
        x.boxed(Vec3::new(s * 4.0, -1.0, -66.0).min(Vec3::new(s * 9.6, 9.0, -60.0)), Vec3::new(s * 4.0, -1.0, -66.0).max(Vec3::new(s * 9.6, 9.0, -60.0)), &kit.hull_dark);
        for j in 0..5 {
            x.add(Cone { radius: 0.5, height: 2.0 }.mesh().resolution(4).build(), &kit.metal, Transform::from_xyz(s * 4.0, 0.0 + j as f32 * 2.0, -65.0).with_rotation(Quat::from_rotation_z(s * FRAC_PI_2)));
        }
    }
    plates(&mut x, &hull, -56.0, 30.0, 4.0, 6.0);
    for j in 0..6 {
        let z = -50.0 + j as f32 * 13.0;
        x.boxed(Vec3::new(-9.8, 9.4, z), Vec3::new(9.8, 10.2, z + 1.2), &kit.metal);
    }
    furnace(&mut x, Vec3::new(0.0, 4.4, 61.0), 5.0, 4.0, 3.0);
    for s in [-1.0f32, 1.0] {
        furnace(&mut x, Vec3::new(s * 7.0, 3.0, 37.0), 3.4, 3.4, 3.0);
        x.light(Vec3::new(s * 10.0, 4.0, -40.0), 0.3, if s < 0.0 { &kit.red } else { &kit.green });
    }
    x.finish(cx, false);
    built
}

/// IRON VERDICT warship: a wedge that widens aft, three decks inside armour
/// a metre thick, eight turrets over the gun rooms that work them.
pub fn warship(cx: &mut Ctx, at: Transform) -> Built {
    let kit = cx.fa.kit(Race::Vorr).clone();
    let body = Volume::new(&[k(-96.0, 1.5, 1.5, 4.5), k(-84.0, 5.0, 4.0, 4.6), k(-60.0, 9.0, 6.4, 4.8), k(-20.0, 11.5, 7.2, 4.8), k(50.0, 13.0, 7.2, 4.8), k(64.0, 12.0, 6.6, 4.8), k(70.0, 8.0, 5.0, 4.8)], 3.6).faceted(8);
    let tower = Volume::new(&[k(3.0, 2.0, 1.4, 12.0), k(7.0, 4.5, 3.2, 12.4), k(29.0, 4.5, 3.2, 12.4), k(33.0, 2.5, 2.0, 12.0)], 4.0).faceted(8);
    let hull = Hull::new(vec![body.clone(), tower.clone()]);
    let gun = |n: usize| (0..n).map(|_| r(Gunnery, 8.0)).collect::<Vec<_>>();
    let l0 = Level::new(&kit, 0.0, -60.0)
        .wmax(8.0)
        .spine(32.0, vec![r(Armory, 8.0), r(Barracks, 8.0), r(Barracks, 8.0), r(Stairs, 8.0)], vec![r(Armory, 8.0), r(Barracks, 8.0), r(Barracks, 8.0), r(Airlock, 8.0).lock(1)])
        .spine(32.0, gun(4), gun(4))
        .spine(24.0, vec![r(Airlock, 8.0).lock(-1), r(Galley, 8.0), r(Lift, 8.0)], vec![r(Brig, 8.0), r(Medbay, 8.0), r(Storage, 8.0).lock(1)])
        .hall(r(Engineering, 16.0).tall(2))
        .spine(8.0, vec![r(Storage, 8.0)], vec![r(Storage, 8.0)]);
    let l1 = Level::new(&kit, DECK, -60.0)
        .wmax(8.0)
        .spine(32.0, vec![r(Quarters, 8.0), r(Quarters, 8.0), r(Quarters, 8.0), r(StairsTop, 8.0)], vec![r(Quarters, 8.0), r(Quarters, 8.0), r(Quarters, 8.0), r(Storage, 8.0)])
        .spine(32.0, vec![r(Storage, 8.0), r(Stairs, 8.0), r(Quarters, 8.0), r(Armory, 8.0)], vec![r(Storage, 16.0), r(Quarters, 8.0), r(Armory, 8.0)])
        .spine(24.0, vec![r(Cabin, 8.0), r(Cabin, 8.0), r(Lift, 8.0)], vec![r(Ops, 16.0), r(Cabin, 8.0)])
        .void(16.0);
    let l2 = Level::new(&kit, DECK * 2.0, -60.0)
        .wmax(8.0)
        .spine(32.0, gun(4), gun(4))
        .spine(32.0, vec![r(Storage, 8.0), r(StairsTop, 8.0), r(Barracks, 16.0)], vec![r(Barracks, 16.0), r(Storage, 16.0)])
        .spine(24.0, vec![r(Cabin, 8.0), r(Cabin, 8.0), r(Lift, 8.0)], vec![r(Cabin, 8.0), r(Cabin, 8.0), r(Storage, 8.0)])
        .void(16.0);
    let l3 = Level::new(&kit, 10.6, 8.0).bow_win().hall(r(Bridge, 10.0)).spine(10.0, vec![r(Lift, 10.0)], vec![r(Cabin, 10.0)]);
    let spec = Spec { name: "IRON VERDICT", title: "VORR WARSHIP IRON VERDICT", blurb: "A Vorr line warship. Sixteen guns, a crew of four hundred and no sense of humour about either.", hull: hull.clone(), levels: vec![l0, l1, l2, l3], abandoned: false, crew: 14, seed: 303, flyable: false };
    let built = build(cx, &kit, &spec, at, POI);
    let mut x = Ext::new(&kit, &built);
    // Each gun room works the turret right outside it: lower guns on the
    // flanks, upper guns on the shoulders.
    for g in built.rooms_of(Gunnery) {
        let c = g.center();
        if g.min.y < 1.0 {
            let w = hull.skin_x(c.z, 1.3);
            turret(&mut x, Vec3::new(g.side * (w + 0.1), 1.3, c.z), g.side, false);
        } else {
            let top = hull.top_y(g.side * 6.0, c.z);
            turret(&mut x, Vec3::new(g.side * 6.0, top - 0.1, c.z), g.side, true);
        }
    }
    plates(&mut x, &hull, -84.0, 64.0, 4.8, 5.0);
    // The ram prow and its spine.
    x.add(Cone { radius: 1.6, height: 10.0 }.mesh().resolution(6).build(), &kit.metal, Transform::from_xyz(0.0, 4.5, -100.0).with_rotation(Quat::from_rotation_x(-FRAC_PI_2)));
    x.boxed(Vec3::new(-0.6, 11.5, -80.0), Vec3::new(0.6, 13.0, 28.0), &kit.accent);
    // Furnaces: a wall of them.
    for (xx, yy) in [(-7.5f32, 2.4f32), (0.0, 2.4), (7.5, 2.4), (-4.0, 7.2), (4.0, 7.2)] {
        furnace(&mut x, Vec3::new(xx, yy, 72.5), 5.0, 4.2, 4.0);
    }
    x.light(Vec3::new(0.0, 16.0, 24.0), 0.3, &kit.red);
    x.finish(cx, false);
    built
}

/// THE WARREN troop carrier: a fat armoured block, barracks by the
/// hundred, a drop bay through the bottom two decks.
pub fn warren(cx: &mut Ctx, at: Transform) -> Built {
    let kit = cx.fa.kit(Race::Vorr).clone();
    let body = Volume::new(&[k(-90.0, 4.0, 3.0, 4.6), k(-84.0, 13.0, 8.0, 4.6), k(66.0, 13.0, 8.0, 4.6), k(76.0, 9.0, 6.0, 4.6)], 6.0).faceted(8);
    let hull = Hull::new(vec![body.clone()]);
    let barr = |n: usize| (0..n).map(|i| if i % 4 == 3 { r(Armory, 8.0) } else { r(Barracks, 8.0) }).collect::<Vec<_>>();
    let mut levels = Vec::new();
    for d in 0..3 {
        let y = d as f32 * DECK;
        let mut l = Level::new(&kit, y, -82.0).wmax(11.0).bow_win();
        l = l.hall(match d {
            0 => r(Armory, 8.0),
            1 => r(Mess, 8.0),
            _ => r(Bridge, 8.0),
        });
        let (mut p, mut s) = (barr(6), barr(6));
        p[5] = r(Lift, 8.0);
        s[2] = if d == 1 { r(Airlock, 8.0).lock(1) } else { r(Storage, 8.0) };
        if d == 0 {
            p[1] = r(Stairs, 8.0);
        } else if d == 1 {
            p[1] = r(StairsTop, 8.0);
            p[2] = r(Galley, 8.0);
            p[3] = r(Airlock, 8.0).lock(-1);
        }
        l = l.spine(48.0, p, s);
        l = match d {
            0 => l.hall(r(Hangar, 40.0).tall(1).lock(-1).mouth(1)),
            1 => l.void(40.0),
            _ => l.spine(40.0, barr(5), barr(5)),
        };
        let (mut p, mut s) = (barr(5), barr(5));
        p[0] = r(Lift, 8.0);
        if d == 0 {
            s[2] = r(Medbay, 8.0);
        }
        if d == 2 {
            s[1] = r(Ops, 8.0);
        }
        if d == 1 {
            p[3] = r(Airlock, 8.0).lock(-1);
            s[3] = r(Airlock, 8.0).lock(1);
        }
        l = l.spine(40.0, p, s);
        l = match d {
            0 => l.hall(r(Engineering, 16.0).tall(1)),
            1 => l.void(16.0),
            _ => l.hall(r(Storage, 16.0)),
        };
        levels.push(l);
    }
    let spec = Spec { name: "THE WARREN", title: "VORR TROOP CARRIER THE WARREN", blurb: "A Vorr troop carrier. Three decks of bunks, two thousand soldiers, one drop bay. It is very loud in there.", hull: hull.clone(), levels, abandoned: false, crew: 16, seed: 304, flyable: false };
    let built = build(cx, &kit, &spec, at, POI);
    let mut x = Ext::new(&kit, &built);
    plates(&mut x, &hull, -84.0, 66.0, 4.6, 6.0);
    // Drop-bay doors underneath the hangar, outlined in hazard light.
    x.boxed(Vec3::new(-8.0, -3.8, -26.0), Vec3::new(8.0, -3.3, 14.0), &kit.hull_dark);
    x.glow(Cuboid::new(16.2, 0.1, 0.2), &kit.red, Transform::from_xyz(0.0, -3.9, -26.0));
    x.glow(Cuboid::new(16.2, 0.1, 0.2), &kit.red, Transform::from_xyz(0.0, -3.9, 14.0));
    for (xx, yy) in [(-8.0f32, 2.0f32), (0.0, 2.0), (8.0, 2.0), (-8.0, 7.5), (0.0, 7.5), (8.0, 7.5)] {
        furnace(&mut x, Vec3::new(xx, yy, 77.0), 5.5, 4.4, 4.0);
    }
    for z in [-70.0f32, -30.0, 10.0, 50.0] {
        turret(&mut x, Vec3::new(0.0, 12.6, z), 1.0, true);
    }
    x.finish(cx, false);
    built
}
