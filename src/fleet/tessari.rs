//! Tessari ships: long-lived traders and physicians who build to last and
//! to be looked at. Pearl hulls, smooth ellipses, gilded fins swept back
//! like a heron's wings, halo rings, tall windows; high ceilings inside,
//! gardens and still water everywhere.

use bevy::prelude::*;
use std::f32::consts::{FRAC_PI_2, PI};

use super::{
    deco::{along, make_flyable, Ext},
    hull::{fin, k, Hull, Volume},
    kit::Race,
    plan::{build, r, Built, Ctx, Kind::*, Level, Spec},
};

const POI: Color = Color::srgb(0.6, 0.95, 0.95);
const DECK: f32 = 4.2;

/// A gilded halo round the hull at `z`.
pub(super) fn halo(x: &mut Ext, at: Vec3, r: f32, w: f32) {
    let kit = x.kit;
    x.add(Torus::new(r - w, r).mesh().major_resolution(64).minor_resolution(10).build(), &kit.accent, Transform::from_translation(at).with_rotation(along()));
    for i in 0..12 {
        let a = i as f32 / 12.0 * std::f32::consts::TAU;
        x.light(at + Vec3::new(a.cos(), a.sin(), 0.0) * (r - w * 0.5), w * 0.25, &kit.glow);
    }
}

/// SWIFT HERON courier: a slim teardrop, swept wings, a lounge for six. Flyable.
pub fn courier(cx: &mut Ctx, at: Transform) -> Built {
    let kit = cx.fa.kit(Race::Tessari).clone();
    let body = Volume::new(&[k(-11.0, 0.3, 0.3, 1.6), k(-9.5, 1.8, 1.5, 1.5), k(-7.0, 3.0, 2.5, 1.4), k(-3.0, 3.4, 2.75, 1.4), k(4.0, 3.3, 2.7, 1.4), k(8.0, 2.5, 2.1, 1.5), k(10.5, 1.0, 1.0, 1.7)], 2.4);
    let hull = Hull::new(vec![body.clone()]);
    let lv = Level::new(&kit, 0.0, -6.4).h(2.7).cw(0.9).bow_win().hall(r(Cockpit, 3.0).win()).hall(r(Lounge, 6.4).lock(-1).win()).hall(r(Cabin, 3.0).win());
    let spec = Spec { name: "SWIFT HERON", title: "TESSARI COURIER SWIFT HERON", blurb: "A Tessari courier: fast, quiet, absurdly comfortable. The pilot's couch is the only seat that faces forward.", hull: hull.clone(), levels: vec![lv], abandoned: false, crew: 0, seed: 201, flyable: true };
    let built = build(cx, &kit, &spec, at, POI);
    let mut x = Ext::new(&kit, &built);
    for s in [-1.0f32, 1.0] {
        // (Low, under the lock's collar.)
        x.add(fin(Vec3::new(s * (hull.skin_x(1.0, -0.95) - 0.2), -0.95, 1.0), 7.0, Vec3::new(s * 8.5, -1.2, 7.5), 2.2, 0.22), &kit.hull, Transform::default());
        x.add(fin(Vec3::new(s * 6.0, -1.1, 5.2), 2.8, Vec3::new(s * 8.6, -1.2, 7.6), 1.4, 0.3), &kit.accent, Transform::default());
        x.light(Vec3::new(s * 8.7, -1.2, 7.9), 0.12, if s < 0.0 { &kit.red } else { &kit.green });
        x.nozzle(Vec3::new(s * 1.0, 1.9, 10.6), 0.55);
    }
    x.add(fin(Vec3::new(0.0, 3.6, 5.0), 5.0, Vec3::new(0.0, 6.0, 8.5), 1.6, 0.2), &kit.accent, Transform::default());
    x.band(&body, -9.0, 9.0, FRAC_PI_2 - 0.05, FRAC_PI_2 + 0.05, 1.01, &kit.accent, false);
    x.band(&body, -6.5, 7.5, -0.04, 0.04, 1.01, &kit.glow, true);
    x.band(&body, -6.5, 7.5, PI - 0.04, PI + 0.04, 1.01, &kit.glow, true);
    x.finish(cx, true);
    make_flyable(cx, &built, &hull, "SWIFT HERON", crate::ship::Thrusters { main: 18.0, retro: 9.0, lateral: 6.0, vertical: 6.0, max_rate: Vec3::new(1.1, 1.0, 1.6), ang_accel: 2.2 });
    built
}

/// GENEROUS TIDE trade barque: a slender main hull with two cargo pods hung
/// below its wings on struts; walk down through the struts into the holds.
pub fn barque(cx: &mut Ctx, at: Transform) -> Built {
    let kit = cx.fa.kit(Race::Tessari).clone();
    let main = Volume::new(&[k(-50.0, 0.8, 0.8, 4.4), k(-46.0, 4.2, 3.6, 4.2), k(-40.0, 6.6, 5.0, 4.2), k(-30.0, 7.4, 5.4, 4.2), k(24.0, 7.4, 5.4, 4.2), k(34.0, 6.0, 4.6, 4.3), k(42.0, 3.4, 3.0, 4.5), k(45.0, 1.0, 1.0, 4.6)], 2.0);
    let pods: Vec<Volume> = [-1.0f32, 1.0].iter().map(|s| Volume::new(&[k(-30.0, 0.8, 0.8, 2.6), k(-26.0, 4.6, 4.2, 2.6), k(-20.0, 5.6, 4.6, 2.6), k(16.0, 5.6, 4.6, 2.6), k(22.0, 4.4, 3.8, 2.6), k(26.0, 0.8, 0.8, 2.6)], 2.0).offset(s * 17.0)).collect();
    let hull = Hull::new(vec![main.clone(), pods[0].clone(), pods[1].clone()]);
    let l0 = Level::new(&kit, 0.0, -40.0)
        .wmax(6.0)
        .bow_win()
        // (The locks forward of the pods, so a ship docked at one is clear
        // of them: one room the hull's full width, a collar each side.)
        .hall(r(Airlock, 8.0).lock(2))
        .spine(26.0, vec![r(Lounge, 6.0).win(), r(Stairs, 10.0), r(Storage, 4.0).link(13.4), r(Galley, 6.0)], vec![r(Cabin, 6.0).win(), r(Lounge, 10.0).win(), r(Storage, 4.0).link(13.4), r(Medbay, 6.0)])
        .hall(r(Garden, 12.0).win())
        .spine(14.0, vec![r(Cargo, 7.0).link(13.4), r(Storage, 7.0)], vec![r(Cargo, 7.0).link(13.4), r(Storage, 7.0)])
        .hall(r(Engineering, 12.0));
    let l1 = Level::new(&kit, DECK, -40.0)
        .wmax(6.0)
        .bow_win()
        .hall(r(Bridge, 8.0).win())
        .spine(26.0, vec![r(Cabin, 6.0).win(), r(StairsTop, 10.0), r(Cabin, 10.0).win()], vec![r(Ops, 6.0), r(Mess, 12.0).win(), r(Cabin, 8.0).win()])
        .hall(r(Shrine, 12.0).win())
        .spine(14.0, vec![r(Quarters, 7.0).win(), r(Quarters, 7.0).win()], vec![r(Lab, 14.0).win()]);
    // The pods' holds: one long hall each, reached from the main hull
    // through the two struts (z -14 and 9.5), and a cargo collar out of
    // each one's outer flank, so freight goes straight in and out.
    let pod = |s: f32| Level::new(&kit, 0.0, -20.0).at_x(s * 17.0).h(4.4).hmax(3.6).hall(r(Hold, 36.0).gate(if s < 0.0 { 1 } else { -1 }, -14.0).gate(if s < 0.0 { 1 } else { -1 }, 9.5).lock(if s < 0.0 { -1 } else { 1 }));
    let spec = Spec { name: "GENEROUS TIDE", title: "TESSARI TRADE BARQUE GENEROUS TIDE", blurb: "A Tessari merchant barque: a household afloat, three generations of one family and whatever they're selling this decade. Two cargo pods, a garden, a shrine.", hull: hull.clone(), levels: vec![l0, l1, pod(-1.0), pod(1.0)], abandoned: false, crew: 9, seed: 202, flyable: false };
    let built = build(cx, &kit, &spec, at, POI);
    let mut x = Ext::new(&kit, &built);
    // Spars out to the pods (no wings: she never meets air), and the two
    // struts that carry passages.
    for s in [-1.0f32, 1.0] {
        for zz in [-20.0f32, -2.0, 15.0] {
            x.boxed(Vec3::new(s * 6.0, 4.6, zz - 0.6).min(Vec3::new(s * 15.0, 4.6, zz - 0.6)), Vec3::new(s * 6.0, 5.6, zz + 0.6).max(Vec3::new(s * 15.0, 5.6, zz + 0.6)), &kit.hull);
            x.boxed(Vec3::new(s * 6.0, 5.6, zz - 0.15).min(Vec3::new(s * 15.0, 5.6, zz - 0.15)), Vec3::new(s * 6.0, 5.75, zz + 0.15).max(Vec3::new(s * 15.0, 5.75, zz + 0.15)), &kit.accent);
        }
        for zz in [-14.0f32, 9.5] {
                x.boxed(Vec3::new(s * 6.4, -0.6, zz - 1.4).min(Vec3::new(s * 13.6, -0.6, zz - 1.4)), Vec3::new(s * 6.4, 3.0, zz + 1.4).max(Vec3::new(s * 13.6, 3.0, zz + 1.4)), &kit.hull_dark);
        }
        x.band(&pods[if s < 0.0 { 0 } else { 1 }], -24.0, 20.0, FRAC_PI_2 - 0.08, FRAC_PI_2 + 0.08, 1.01, &kit.accent, false);
        x.nozzle(Vec3::new(s * 17.0, 2.6, 26.1), 0.7);
        x.light(Vec3::new(s * 20.4, 4.0, 0.0), 0.25, if s < 0.0 { &kit.red } else { &kit.green });
    }
    halo(&mut x, Vec3::new(0.0, 4.4, 30.0), 9.2, 0.7);
    x.band(&main, -46.0, 42.0, FRAC_PI_2 - 0.05, FRAC_PI_2 + 0.05, 1.01, &kit.accent, false);
    x.nozzle(Vec3::new(0.0, 4.6, 45.1), 0.9);
    for s in [-1.0f32, 1.0] {
        x.nozzle(Vec3::new(s * 2.2, 4.4, 44.0), 1.2);
    }
    x.finish(cx, false);
    built
}

/// DAWN LANCE cruiser: a long needle under a crown of four gilded fins, a
/// halo round its waist, three decks; lifts through the middle.
pub fn cruiser(cx: &mut Ctx, at: Transform) -> Built {
    let kit = cx.fa.kit(Race::Tessari).clone();
    let body = Volume::new(&[k(-86.0, 0.4, 0.4, 5.6), k(-78.0, 3.0, 2.8, 5.6), k(-62.0, 7.0, 6.2, 5.8), k(-40.0, 9.0, 8.4, 6.0), k(30.0, 9.0, 8.4, 6.0), k(52.0, 7.4, 7.0, 6.0), k(68.0, 4.0, 4.0, 6.0), k(74.0, 1.0, 1.0, 6.0)], 2.0);
    let hull = Hull::new(vec![body.clone()]);
    let deck = |i: usize, y: f32| {
        let mut l = Level::new(&kit, y, -58.0).wmax(7.0).hmax(8.0).bow_win();
        l = match i {
            0 => l.hall(r(Armory, 10.0)).spine(30.0, vec![r(Barracks, 10.0), r(Stairs, 10.0), r(Lift, 10.0)], vec![r(Armory, 10.0), r(Airlock, 10.0).lock(1), r(Storage, 10.0)]),
            1 => l.hall(r(Bridge, 10.0).win()).spine(30.0, vec![r(Ops, 10.0), r(StairsTop, 10.0), r(Lift, 10.0)], vec![r(Cabin, 10.0).win(), r(Cabin, 10.0).win(), r(Medbay, 10.0)]),
            _ => l.hall(r(Lounge, 10.0).win()).spine(30.0, vec![r(Cabin, 10.0).win(), r(Cabin, 10.0).win(), r(Lift, 10.0)], vec![r(Lab, 10.0).win(), r(Garden, 10.0).win(), r(Cabin, 10.0).win()]),
        };
        l = match i {
            0 => l.hall(r(Shrine, 18.0).tall(2).win()),
            _ => l.void(18.0),
        };
        l = match i {
            0 => l.spine(30.0, vec![r(Gunnery, 10.0), r(Mess, 10.0), r(Gunnery, 10.0)], vec![r(Gunnery, 10.0), r(Galley, 10.0), r(Gunnery, 10.0)]),
            1 => l.spine(30.0, vec![r(Quarters, 10.0).win(), r(Quarters, 10.0).win(), r(Storage, 10.0)], vec![r(Quarters, 10.0).win(), r(Quarters, 10.0).win(), r(Lift, 10.0)]),
            _ => l.spine(30.0, vec![r(Cabin, 10.0).win(), r(Cabin, 10.0).win(), r(Storage, 10.0)], vec![r(Cabin, 10.0).win(), r(Lounge, 10.0).win(), r(Lift, 10.0)]),
        };
        if i == 0 {
            l = l.spine(28.0, vec![r(Stairs, 10.0), r(Storage, 8.0), r(Cargo, 10.0).lock(-1)], vec![r(Lift, 10.0), r(Storage, 18.0).lock(1)]).hall(r(Engineering, 18.0).tall(1));
        } else if i == 1 {
            l = l.spine(28.0, vec![r(StairsTop, 10.0), r(Armory, 18.0)], vec![r(Lift, 10.0), r(Cabin, 18.0)]).void(18.0);
        }
        l
    };
    let spec = Spec { name: "DAWN LANCE", title: "TESSARI CRUISER DAWN LANCE", blurb: "A Tessari cruiser. They don't build many warships; the ones they build are meant to end arguments. A shrine runs through three of its decks.", hull: hull.clone(), levels: vec![deck(0, 0.0), deck(1, DECK), deck(2, DECK * 2.0)], abandoned: false, crew: 12, seed: 203, flyable: false };
    let built = build(cx, &kit, &spec, at, POI);
    let mut x = Ext::new(&kit, &built);
    // Gun blisters over the gun rooms.
    for g in built.rooms_of(Gunnery) {
        let c = g.center();
        let p = Vec3::new(g.side * 8.6, 3.2, c.z);
        x.add(Sphere::new(1.6).mesh().uv(16, 10), &kit.hull_dark, Transform::from_translation(p).with_scale(Vec3::new(1.0, 0.8, 1.4)));
        x.add(Cylinder::new(0.18, 6.0), &kit.accent, Transform::from_translation(p + Vec3::new(g.side * 0.6, 0.2, -3.5)).with_rotation(along()));
    }
    // (No tail vanes: a warship of the void has no air to steer by.) A
    // second halo rings the drive instead.
    halo(&mut x, Vec3::new(0.0, 6.0, 44.0), 8.5, 0.7);
    halo(&mut x, Vec3::new(0.0, 6.0, -8.0), 11.5, 0.9);
    for z in [-50.0f32, -30.0, 10.0, 30.0] {
        x.rib(&body, z, 0.4, 1.01, &kit.accent);
    }
    x.band(&body, -76.0, 60.0, -0.04, 0.04, 1.012, &kit.glow, true);
    x.band(&body, -76.0, 60.0, PI - 0.04, PI + 0.04, 1.012, &kit.glow, true);
    x.nozzle(Vec3::new(0.0, 6.0, 74.1), 0.9);
    for s in [-1.0f32, 1.0] {
        x.drive(Vec3::new(s * 4.0, 6.0, 64.0), 1.8, 3.0);
    }
    x.finish(cx, false);
    built
}

/// CHOIR OF RETURNING pilgrim ship: a great pearl seed, four decks of
/// cabins and gardens round a sanctuary of still water three decks high.
pub fn pilgrim(cx: &mut Ctx, at: Transform) -> Built {
    let kit = cx.fa.kit(Race::Tessari).clone();
    let body = Volume::new(&[k(-92.0, 1.0, 1.0, 7.0), k(-86.0, 9.0, 8.0, 7.0), k(-72.0, 16.0, 13.0, 7.0), k(-50.0, 19.5, 15.0, 7.0), k(30.0, 19.5, 15.0, 7.0), k(56.0, 15.0, 12.0, 7.0), k(74.0, 8.0, 7.0, 7.0), k(84.0, 1.5, 1.5, 7.0)], 2.0);
    let hull = Hull::new(vec![body.clone()]);
    let ys = [-1.2f32, -1.2 + DECK, -1.2 + DECK * 2.0, -1.2 + DECK * 3.0];
    let mut levels = Vec::new();
    for (d, y) in ys.iter().enumerate() {
        let mut l = Level::new(&kit, *y, -66.0).wmax(13.0).hmax(15.0).bow_win();
        l = l.hall(match d {
            0 => r(Garden, 12.0).win(),
            1 => r(Lounge, 12.0).win(),
            2 => r(Bridge, 12.0).win(),
            _ => r(Lounge, 12.0).win(),
        });
        let cab = |n: usize| (0..n).map(|i| if i % 4 == 3 { r(Lounge, 6.0).win() } else { r(Cabin, 6.0).win() }).collect::<Vec<_>>();
        let (mut p, mut s) = (cab(6), cab(6));
        p[5] = r(Lift, 6.0);
        s[5] = r(Lift, 6.0);
        if d == 1 {
            p[2] = r(Airlock, 6.0).lock(-1);
            s[2] = r(Airlock, 6.0).lock(1);
        }
        if d == 0 {
            p[0] = r(Galley, 6.0);
            s[0] = r(Mess, 6.0).win();
            s[3] = r(Medbay, 6.0).win();
        }
        if d == 2 {
            p[1] = r(Ops, 6.0);
        }
        l = l.spine(36.0, p, s);
        // The sanctuary, from the lowest deck through three.
        l = if d == 0 { l.hall(r(Shrine, 36.0).tall(2).win()) } else if d < 3 { l.void(36.0) } else { l.hall(r(Garden, 36.0).win()) };
        let (mut p, mut s) = (cab(6), cab(6));
        p[0] = r(Lift, 6.0);
        s[0] = r(Lift, 6.0);
        if d == 3 {
            p[3] = r(Lab, 6.0).win();
        }
        if d == 1 {
            p[3] = r(Airlock, 6.0).lock(-1);
            s[3] = r(Airlock, 6.0).lock(1);
        }
        l = l.spine(36.0, p, s);
        l = match d {
            0 => l.hall(r(Engineering, 12.0).tall(1)),
            1 => l.void(12.0),
            _ => l.hall(r(Hold, 12.0)),
        };
        levels.push(l);
    }
    let spec = Spec { name: "CHOIR OF RETURNING", title: "TESSARI PILGRIM SHIP CHOIR OF RETURNING", blurb: "Eight hundred Tessari on the long pilgrimage home. At its heart, a sanctuary three decks tall round a pool that hasn't rippled in sixty years.", hull: hull.clone(), levels, abandoned: false, crew: 18, seed: 204, flyable: false };
    let built = build(cx, &kit, &spec, at, POI);
    let mut x = Ext::new(&kit, &built);
    for (i, z) in [-74.0f32, -40.0, 0.0, 40.0, 66.0].iter().enumerate() {
        x.rib(&body, *z, if i == 2 { 1.6 } else { 0.6 }, 1.012, &kit.accent);
    }
    halo(&mut x, Vec3::new(0.0, 7.0, -10.0), 24.0, 1.4);
    halo(&mut x, Vec3::new(0.0, 7.0, 20.0), 22.5, 1.0);
    halo(&mut x, Vec3::new(0.0, 7.0, 62.0), 16.0, 1.0);
    x.band(&body, -84.0, 76.0, FRAC_PI_2 - 0.03, FRAC_PI_2 + 0.03, 1.01, &kit.glow, true);
    x.nozzle(Vec3::new(0.0, 7.0, 84.2), 1.4);
    x.finish(cx, false);
    built
}
