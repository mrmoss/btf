//! Human ships (the Concord): working hardware. Rounded-box pressure hulls,
//! plated in grey, ribbed, blue-striped; big drive bells; radiators and
//! masts; windows where people live, none where they don't.

use bevy::prelude::*;
use std::f32::consts::PI;

use super::{
    deco::{along, make_flyable, Ext},
    hull::{k, Hull, Volume},
    kit::Race,
    plan::{build, r, Built, Ctx, Kind::*, Level, Spec},
};

const POI: Color = Color::srgb(0.55, 0.7, 0.95);

/// WREN-class utility shuttle: cockpit, a cabin of seats, a cargo bay aft.
/// Sixteen metres; you can fly it.
pub fn shuttle(cx: &mut Ctx, at: Transform) -> Built {
    let kit = cx.fa.kit(Race::Human).clone();
    let body = Volume::new(&[k(-9.0, 0.5, 0.5, 1.3), k(-8.0, 1.8, 1.6, 1.3), k(-6.8, 2.6, 2.3, 1.3), k(-4.0, 2.8, 2.4, 1.3), k(4.5, 2.8, 2.4, 1.3), k(6.6, 2.5, 2.2, 1.3), k(7.8, 1.4, 1.3, 1.3), k(8.1, 0.3, 0.3, 1.3)], 3.6);
    let hull = Hull::new(vec![body.clone()]);
    let lv = Level::new(&kit, 0.0, -6.4).h(2.5).bow_win().hall(r(Cockpit, 3.0).win()).hall(r(Seats, 5.8).lock(1).win()).hall(r(Cargo, 3.4));
    let spec = Spec { name: "SHUTTLE WREN", title: "WREN-CLASS SHUTTLE", blurb: "Concord utility shuttle. Twelve seats, a cargo bay, one pilot. Nobody's using it right now.", hull: hull.clone(), levels: vec![lv], abandoned: false, crew: 0, seed: 101, flyable: true };
    let built = build(cx, &kit, &spec, at, POI);
    let mut x = Ext::new(&kit, &built);
    // Stripes, ribs, stub wings, two drive pods, skids.
    for z in [-5.0f32, -1.0, 3.0] {
        x.rib(&body, z, 0.25, 1.015, &kit.hull_dark);
    }
    x.band(&body, -6.2, 6.0, -0.06, 0.06, 1.012, &kit.accent, false);
    x.band(&body, -6.2, 6.0, PI - 0.06, PI + 0.06, 1.012, &kit.accent, false);
    for s in [-1.0f32, 1.0] {
        // (Stub wings and pods aft of the lock, clear of its collar.)
        x.add(super::hull::fin(Vec3::new(s * 2.2, 0.7, 4.0), 3.0, Vec3::new(s * 4.4, 0.4, 5.0), 1.4, 0.25), &kit.hull, Transform::default());
        x.pod(Vec3::new(s * 3.0, 0.9, 4.9), 0.55, 2.4, &kit.hull_dark);
        x.drive(Vec3::new(s * 3.0, 0.9, 6.7), 0.5, 0.6);
        x.light(Vec3::new(s * 4.45, 0.45, 5.4), 0.12, if s < 0.0 { &kit.red } else { &kit.green });
        // Skids.
        for z in [-4.0f32, 3.5] {
            x.add(Cylinder::new(0.08, 0.9), &kit.metal, Transform::from_xyz(s * 1.4, -0.95, z));
        }
        x.add(Cuboid::new(0.2, 0.12, 9.5), &kit.metal, Transform::from_xyz(s * 1.4, -1.4, -0.2));
    }
    x.drive(Vec3::new(0.0, 1.3, 7.8), 0.7, 0.5);
    x.add(Cylinder::new(0.04, 1.2), &kit.metal, Transform::from_xyz(0.6, 3.9, -2.0));
    x.light(Vec3::new(0.0, 3.5, 4.5), 0.1, &kit.red);
    x.finish(cx, true);
    make_flyable(cx, &built, &hull, "SHUTTLE WREN", crate::ship::Thrusters { main: 14.0, retro: 6.0, lateral: 4.0, vertical: 4.0, max_rate: Vec3::new(0.9, 0.8, 1.3), ang_accel: 1.6 });
    built
}

/// PATIENT MULE-class bulk freighter: a two-deck crew section forward, a
/// hold two decks deep with a catwalk across it, engineering aft.
pub fn freighter(cx: &mut Ctx, at: Transform) -> Built {
    let kit = cx.fa.kit(Race::Human).clone();
    let body = Volume::new(
        &[k(-56.0, 1.0, 1.0, 3.0), k(-54.5, 4.0, 3.4, 3.0), k(-51.0, 6.0, 4.4, 3.0), k(-47.0, 6.6, 4.6, 3.0), k(-23.0, 6.6, 4.6, 3.0), k(-20.5, 9.0, 5.8, 3.4), k(28.5, 9.0, 5.8, 3.4), k(30.5, 7.0, 4.8, 3.0), k(42.0, 7.0, 4.8, 3.0), k(44.5, 5.0, 3.6, 3.0), k(45.5, 1.5, 1.2, 3.0)],
        4.0,
    );
    let hull = Hull::new(vec![body.clone()]);
    let l0 = Level::new(&kit, 0.0, -48.0)
        .bow_win()
        .hall(r(Mess, 7.0).win())
        .spine(21.0, vec![r(Galley, 4.0), r(Medbay, 5.0), r(Stairs, 9.0), r(Storage, 3.0)], vec![r(Quarters, 5.0).win(), r(Quarters, 5.0).win(), r(Airlock, 4.0).lock(1), r(Cargo, 7.0)])
        .hall(r(Hold, 48.0).tall(1))
        .hall(r(Engineering, 12.0).tall(1).lock(-1));
    let l1 = Level::new(&kit, 3.4, -48.0)
        .bow_win()
        .hall(r(Bridge, 7.0).win())
        .spine(21.0, vec![r(Cabin, 4.0).win(), r(Ops, 5.0), r(StairsTop, 9.0), r(Storage, 3.0)], vec![r(Quarters, 5.0).win(), r(Lounge, 5.0).win(), r(Armory, 4.0), r(Lab, 7.0)])
        .void(48.0)
        .void(12.0);
    let spec = Spec { name: "PATIENT MULE", title: "BULK FREIGHTER PATIENT MULE", blurb: "Concord long-hauler, two hundred containers' worth of hold. Crew of nine. Her captain has filed nine complaints about this anchorage.", hull: hull.clone(), levels: vec![l0, l1], abandoned: false, crew: 7, seed: 102, flyable: false };
    let built = build(cx, &kit, &spec, at, POI);
    let mut x = Ext::new(&kit, &built);
    // Hold section: heavy ribs, cargo hatches on its back, container racks
    // down its flanks.
    let mut z = -18.0;
    while z < 28.0 {
        x.rib(&body, z, 0.6, 1.02, &kit.hull_dark);
        z += 6.0;
    }
    for i in 0..4 {
        let zc = -14.0 + i as f32 * 11.0;
        x.boxed(Vec3::new(-6.0, 9.05, zc - 4.0), Vec3::new(6.0, 9.35, zc + 4.0), &kit.hull_dark);
        x.boxed(Vec3::new(-0.08, 9.3, zc - 4.0), Vec3::new(0.08, 9.42, zc + 4.0), &kit.accent);
    }
    for s in [-1.0f32, 1.0] {
        for i in 0..6 {
            let zc = -15.0 + i as f32 * 7.4;
            x.boxed(Vec3::new(s * 9.0 - 0.01, 0.6, zc - 3.0).min(Vec3::new(s * 11.4, 0.6, zc - 3.0)), Vec3::new(s * 9.0, 3.0, zc + 3.0).max(Vec3::new(s * 11.4, 3.0, zc + 3.0)), if i % 2 == 0 { &kit.accent } else { &kit.hull_dark });
        }
        // Radiators off engineering.
        x.add(Cuboid::new(5.0, 0.12, 9.0), &kit.hull_dark, Transform::from_xyz(s * 9.8, 3.5, 36.0).with_rotation(Quat::from_rotation_z(s * 0.15)));
        x.add(Cuboid::new(2.2, 0.3, 0.3), &kit.metal, Transform::from_xyz(s * 7.5, 3.3, 36.0));
        x.light(Vec3::new(s * 9.3, 3.4, -10.0), 0.25, if s < 0.0 { &kit.red } else { &kit.green });
    }
    // Crew section: blue stripe, a sensor mast over the bridge.
    x.band(&body, -50.0, -24.0, 0.05, 0.25, 1.012, &kit.accent, false);
    x.band(&body, -50.0, -24.0, PI - 0.25, PI - 0.05, 1.012, &kit.accent, false);
    x.add(Cylinder::new(0.12, 4.0), &kit.metal, Transform::from_xyz(0.0, 9.5, -40.0));
    x.add(Sphere::new(0.9).mesh().uv(16, 8).scaled_by(Vec3::new(1.0, 0.35, 1.0)), &kit.hull_dark, Transform::from_xyz(0.0, 11.4, -40.0).with_rotation(Quat::from_rotation_x(0.5)));
    x.light(Vec3::new(0.0, 11.6, -40.0), 0.2, &kit.red);
    // Three drives.
    x.drive(Vec3::new(0.0, 3.0, 45.0), 3.0, 3.2);
    for s in [-1.0f32, 1.0] {
        x.drive(Vec3::new(s * 4.6, 1.0, 43.5), 1.6, 2.2);
    }
    x.finish(cx, false);
    built
}

/// RESOLUTE-class battlecruiser: a long flat warship, three decks in the main
/// hull, a bridge tower aft, hangar pods on both flanks, gun turrets over
/// their gun rooms, engineering three decks tall.
pub fn battlecruiser(cx: &mut Ctx, at: Transform) -> Built {
    let kit = cx.fa.kit(Race::Human).clone();
    let main = Volume::new(&[k(-92.0, 1.0, 0.8, 4.4), k(-86.0, 5.0, 2.4, 4.4), k(-74.0, 9.0, 4.8, 4.8), k(-62.0, 11.0, 6.0, 5.0), k(40.0, 11.0, 6.0, 5.0), k(56.0, 10.0, 5.6, 5.0), k(70.0, 8.0, 5.0, 5.0), k(73.0, 2.5, 2.2, 5.0)], 4.2);
    let tower = Volume::new(&[k(8.0, 1.0, 1.0, 12.5), k(12.0, 4.1, 3.4, 13.0), k(16.0, 4.9, 3.6, 13.2), k(34.0, 4.9, 3.6, 13.2), k(39.0, 3.0, 2.6, 12.6), k(41.0, 0.6, 0.6, 12.0)], 3.5);
    let pods: Vec<Volume> = [-1.0f32, 1.0].iter().map(|s| Volume::new(&[k(-26.8, 4.0, 3.6, 3.5), k(-26.0, 5.0, 4.6, 3.5), k(26.0, 5.0, 4.6, 3.5), k(32.0, 3.5, 3.4, 3.5), k(34.0, 1.0, 1.0, 3.5)], 5.0).offset(s * 17.0).bay(-30.0, 26.0, -0.1, 5.8, 3.8)).collect();
    let hull = Hull::new(vec![main.clone(), tower.clone(), pods[0].clone(), pods[1].clone()]);
    let deck = |y: f32, rooms: [(Vec<super::plan::Room>, Vec<super::plan::Room>); 3], tail: bool| {
        let [a, b, c] = rooms;
        let mut l = Level::new(&kit, y, -64.0).wmax(6.6).spine(26.0, a.0, a.1).spine(38.0, b.0, b.1).spine(30.0, c.0, c.1);
        l = if tail { l.hall(r(Engineering, 24.0).tall(2)) } else { l.void(24.0) };
        // The collars, astern of the hangar pods: a ship docked forward of
        // them would lie right across the fighters' way out.
        if tail {
            l.spine(8.0, vec![r(Airlock, 8.0).lock(-1)], vec![r(Airlock, 8.0).lock(1)])
        } else {
            l.spine(8.0, vec![r(Storage, 8.0)], vec![r(Storage, 8.0)])
        }
    };
    let l0 = deck(
        0.0,
        [
            (vec![r(Cargo, 6.0), r(Armory, 9.0), r(Cargo, 11.0)], vec![r(Cargo, 8.0), r(Cargo, 7.0), r(Storage, 11.0)]),
            (vec![r(Barracks, 9.0), r(Stairs, 9.0), r(Armory, 9.0).link(13.4), r(Medbay, 11.0)], vec![r(Barracks, 9.0), r(Brig, 9.0), r(Armory, 9.0).link(13.4), r(Storage, 11.0)]),
            // (No collars here: the flight-deck pods lie alongside.)
            (vec![r(Storage, 8.0), r(Lab, 8.0), r(Cargo, 14.0)], vec![r(Cargo, 8.0), r(Storage, 8.0), r(Cargo, 6.0), r(Lift, 8.0)]),
        ],
        true,
    );
    let l1 = deck(
        3.4,
        [
            (vec![r(Quarters, 9.0), r(Quarters, 9.0), r(Quarters, 8.0)], vec![r(Quarters, 9.0), r(Quarters, 9.0), r(Quarters, 8.0)]),
            (vec![r(Mess, 9.0), r(StairsTop, 9.0), r(Galley, 9.0), r(Lounge, 11.0)], vec![r(Quarters, 9.0), r(Quarters, 9.0), r(Cabin, 9.0), r(Medbay, 11.0)]),
            (vec![r(Stairs, 9.0), r(Lab, 9.0), r(Armory, 12.0)], vec![r(Quarters, 8.0), r(Quarters, 8.0), r(Cabin, 6.0), r(Lift, 8.0)]),
        ],
        false,
    );
    let l2 = deck(
        6.8,
        [
            (vec![r(Gunnery, 8.0), r(Gunnery, 8.0), r(Storage, 10.0)], vec![r(Gunnery, 8.0), r(Gunnery, 8.0), r(Storage, 10.0)]),
            (vec![r(Cabin, 6.0), r(Cabin, 6.0), r(Cabin, 6.0), r(Cabin, 6.0), r(Lounge, 14.0)], vec![r(Cabin, 6.0), r(Cabin, 6.0), r(Cabin, 6.0), r(Cabin, 6.0), r(Lab, 14.0)]),
            (vec![r(StairsTop, 9.0), r(Ops, 9.0), r(Armory, 12.0)], vec![r(Cabin, 8.0), r(Cabin, 8.0), r(Cabin, 6.0), r(Lift, 8.0)]),
        ],
        false,
    );
    // The flight decks in the pods: one long hangar each, open at the bow
    // behind a pressure field, reached by a passage through the middle strut.
    let pod_deck = |s: f32| Level::new(&kit, 0.0, -26.0).at_x(s * 17.0).h(5.6).hmax(3.6).bow_win().hall(r(FlightDeck, 52.0).gate(if s < 0.0 { 1 } else { -1 }, -15.5));
    let l3 = Level::new(&kit, 11.0, 13.0).bow_win().hall(r(Bridge, 9.0).win()).spine(12.0, vec![r(Ops, 6.0), r(Cabin, 6.0)], vec![r(Lift, 8.0), r(Cabin, 4.0)]);
    let spec = Spec { name: "CNS RESOLUTE", title: "BATTLECRUISER CNS RESOLUTE", blurb: "Concord Navy battlecruiser. Four decks, two fighter wings, eight railgun turrets and a crew of three hundred. Most of them are on shore leave.", hull: hull.clone(), levels: vec![l0, l1, l2, l3, pod_deck(-1.0), pod_deck(1.0)], abandoned: false, crew: 14, seed: 103, flyable: false };
    let built = build(cx, &kit, &spec, at, POI);
    let mut x = Ext::new(&kit, &built);
    // Turrets over each gun room: a barbette on the hull, a twin railgun.
    for g in built.rooms_of(Gunnery) {
        let c = g.center();
        let xx = g.side * 6.0;
        let top = hull.top_y(xx, c.z);
        let base = Vec3::new(xx, top - 0.2, c.z);
        x.add(Cylinder::new(2.0, 0.9), &kit.hull_dark, Transform::from_translation(base + Vec3::Y * 0.45));
        x.add(Cuboid::new(3.0, 1.2, 3.6), &kit.hull, Transform::from_translation(base + Vec3::new(0.0, 1.4, 0.2)));
        for s in [-0.6f32, 0.6] {
            x.add(Cylinder::new(0.22, 7.0), &kit.metal, Transform::from_translation(base + Vec3::new(s, 1.5, -4.5)).with_rotation(along()));
        }
    }
    // Ribs and armour belts.
    let mut z = -60.0;
    while z < 66.0 {
        x.rib(&main, z, 0.5, 1.012, &kit.hull_dark);
        z += 9.0;
    }
    x.band(&main, -80.0, 68.0, -0.05, 0.05, 1.015, &kit.accent, false);
    x.band(&main, -80.0, 68.0, PI - 0.05, PI + 0.05, 1.015, &kit.accent, false);
    // The prow's spinal gun muzzle.
    x.add(Cylinder::new(1.4, 6.0), &kit.hull_dark, Transform::from_xyz(0.0, 4.4, -92.0).with_rotation(along()));
    x.add(Torus::new(1.1, 1.6), &kit.metal, Transform::from_xyz(0.0, 4.4, -95.0).with_rotation(along()));
    // Hangar pods: struts to the hull, open lit bays forward, fighters inside.
    for (i, s) in [-1.0f32, 1.0].iter().enumerate() {
        let s = *s;
        // Struts to the main hull; the middle one carries the passage.
        for (zz, lo_y, hi_y) in [(-15.5f32, -0.6f32, 3.0f32), (8.0, 1.5, 5.0), (24.0, 1.5, 5.0)] {
            x.boxed(Vec3::new(s * 9.8, lo_y, zz - 1.5).min(Vec3::new(s * 13.4, lo_y, zz - 1.5)), Vec3::new(s * 9.8, hi_y, zz + 1.5).max(Vec3::new(s * 13.4, hi_y, zz + 1.5)), &kit.hull_dark);
        }
        let mouth = Vec3::new(s * 17.0, 3.5, -27.2);
        x.glow(Cuboid::new(8.2, 0.15, 0.15), &kit.white, Transform::from_translation(mouth + Vec3::new(0.0, 3.2, 0.4)));
        x.glow(Cuboid::new(8.2, 0.15, 0.15), &kit.white, Transform::from_translation(mouth + Vec3::new(0.0, -3.2, 0.4)));
        x.light(mouth + Vec3::new(-3.9, 3.3, 0.3), 0.3, &kit.red);
        x.light(mouth + Vec3::new(3.9, 3.3, 0.3), 0.3, &kit.green);
        x.band(&pods[i], -24.0, 30.0, 0.95 * PI * 0.5, 1.05 * PI * 0.5, 1.01, &kit.accent, false);
        for zz in [-22.0f32, 22.0] {
            x.rib(&pods[i], zz, 0.6, 1.02, &kit.hull_dark);
        }
        x.drive(Vec3::new(s * 17.0, 3.5, 33.0), 2.0, 2.5);
    }
    // The tower: masts and dishes.
    x.add(Cylinder::new(0.15, 6.0), &kit.metal, Transform::from_xyz(0.0, 19.5, 28.0));
    x.add(Sphere::new(1.4).mesh().uv(16, 8).scaled_by(Vec3::new(1.0, 0.3, 1.0)), &kit.hull_dark, Transform::from_xyz(2.0, 17.5, 32.0).with_rotation(Quat::from_rotation_x(0.6)));
    x.light(Vec3::new(0.0, 22.6, 28.0), 0.25, &kit.red);
    // Five drives at the stern.
    x.drive(Vec3::new(0.0, 5.0, 72.0), 3.6, 4.0);
    for s in [-1.0f32, 1.0] {
        x.drive(Vec3::new(s * 6.0, 6.5, 70.0), 2.4, 3.0);
        x.drive(Vec3::new(s * 6.0, 2.0, 70.0), 2.4, 3.0);
    }
    x.finish(cx, false);
    let _ = tower;
    built
}

/// LONG VOYAGE-class colony transport: four thousand sleepers... and four
/// decks of the awake. Cabins all down a round hull, a garden atrium four
/// decks tall in the middle with catwalks across it, lifts at each end.
pub fn ark(cx: &mut Ctx, at: Transform) -> Built {
    let kit = cx.fa.kit(Race::Human).clone();
    let body = Volume::new(&[k(-112.0, 2.0, 2.0, 3.1), k(-108.0, 8.5, 8.5, 3.1), k(-101.0, 12.0, 12.0, 3.1), k(90.0, 12.0, 12.0, 3.1), k(96.0, 9.0, 9.0, 3.1), k(99.0, 5.0, 5.0, 3.1)], 2.2);
    let drive = Volume::new(&[k(98.0, 5.0, 5.0, 3.1), k(126.0, 5.0, 5.0, 3.1), k(129.0, 7.5, 7.5, 3.1), k(132.0, 7.5, 7.5, 3.1)], 2.0);
    let hull = Hull::new(vec![body.clone(), drive.clone()]);
    let ys = [-3.4f32, 0.0, 3.4, 6.8];
    let mut levels = Vec::new();
    for (d, y) in ys.iter().enumerate() {
        let cabins = |n: usize| (0..n).map(|i| if i % 5 == 4 { r(Lounge, 5.0).win() } else { r(Cabin, 5.0).win() }).collect::<Vec<_>>();
        let mut l = Level::new(&kit, *y, -98.0).wmax(11.0).hmax(9.5).bow_win();
        l = l.hall(if d == 2 { r(Bridge, 10.0).win() } else { r(Lounge, 10.0).win() });
        let mut port = cabins(8);
        let mut stbd = cabins(8);
        if d == 1 {
            stbd[3] = r(Airlock, 5.0).lock(1);
            port[3] = r(Airlock, 5.0).lock(-1);
            port[5] = r(Medbay, 5.0);
        }
        if d == 0 {
            port[2] = r(Mess, 5.0).win();
            stbd[2] = r(Galley, 5.0);
        }
        if d == 3 {
            port[1] = r(Lab, 5.0).win();
            stbd[6] = r(Garden, 5.0).win();
        }
        l = l.spine(40.0, port, stbd);
        l = l.spine(10.0, vec![r(Storage, 4.0), r(Lift, 6.0)], vec![r(Storage, 4.0), r(Mess, 6.0)]);
        // The Commons: a garden atrium through all four decks.
        l = if d == 0 { l.hall(r(Garden, 34.0).tall(3).win()) } else { l.void(34.0) };
        l = l.spine(10.0, vec![r(Mess, 10.0)], vec![r(Lift, 6.0), r(Storage, 4.0)]);
        let mut port = cabins(11);
        let mut stbd = cabins(11);
        if d == 1 {
            port[6] = r(Airlock, 5.0).lock(-1);
            stbd[6] = r(Airlock, 5.0).lock(1);
        }
        if d == 2 {
            port[3] = r(Medbay, 5.0).win();
            stbd[3] = r(Lab, 5.0).win();
        }
        l = l.spine(55.0, port, stbd);
        l = match d {
            0 => l.hall(r(Engineering, 15.0).tall(1)),
            1 => l.void(15.0),
            _ => l.hall(r(Hold, 15.0)),
        };
        levels.push(l);
    }
    let spec = Spec { name: "LONG VOYAGE", title: "COLONY TRANSPORT LONG VOYAGE", blurb: "Concord colony ship: four decks of cabins round a garden four decks tall. Six hundred colonists aboard, and the cold sleepers in the stern.", hull: hull.clone(), levels, abandoned: false, crew: 16, seed: 104, flyable: false };
    let built = build(cx, &kit, &spec, at, POI);
    let mut x = Ext::new(&kit, &built);
    let mut z = -96.0;
    while z < 90.0 {
        x.rib(&body, z, 0.8, 1.015, &kit.hull_dark);
        z += 12.0;
    }
    // A dorsal spine of tanks and a ventral keel.
    for i in 0..10 {
        let zc = -80.0 + i as f32 * 17.0;
        x.pod(Vec3::new(0.0, 15.8, zc), 1.6, 9.0, if i % 2 == 0 { &kit.accent } else { &kit.hull_dark });
    }
    x.boxed(Vec3::new(-1.2, -10.5, -90.0), Vec3::new(1.2, -8.4, 88.0), &kit.hull_dark);
    // The drive section: radiators like wings, a big bell.
    for s in [-1.0f32, 1.0] {
        x.add(Cuboid::new(14.0, 0.2, 18.0), &kit.hull_dark, Transform::from_xyz(s * 12.0, 3.1, 112.0));
        x.add(Cuboid::new(14.0, 0.25, 0.3), &kit.accent, Transform::from_xyz(s * 12.0, 3.25, 105.0));
        x.light(Vec3::new(s * 19.2, 3.2, 112.0), 0.35, if s < 0.0 { &kit.red } else { &kit.green });
    }
    x.drive(Vec3::new(0.0, 3.1, 132.0), 6.5, 6.0);
    for s in [-1.0f32, 1.0] {
        x.drive(Vec3::new(s * 9.0, 3.1, 130.0), 2.2, 3.0);
    }
    x.finish(cx, false);
    built
}
