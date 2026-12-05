//! Small craft for one or two: every race's runabout shuttle, fighter and
//! bomber, and two of the Ancients' own, long dead. Each is still a real
//! interior: a cockpit you can sit in, a boarding lock behind it, and (on
//! the two-seaters) a cabin or an ordnance bay aft. Every living race's
//! craft can be flown from the pilot's seat.

use bevy::prelude::*;
use std::f32::consts::{FRAC_PI_2, PI};

use super::{
    ancient::{gate, glyphs, iris, terraces},
    deco::{along, make_flyable, Ext},
    hull::{fin, k, Hull, Volume},
    ixil::{carapace, compound_eye, elytra, mandibles, vents},
    kit::Race,
    plan::{build, r, Built, Ctx, Kind::*, Level, Spec},
    tessari::halo,
    vorr::{furnace, plates, turret},
};
use crate::ship::Thrusters;

const HUMAN: Color = Color::srgb(0.55, 0.7, 0.95);
const TESSARI: Color = Color::srgb(0.95, 0.85, 0.55);
const VORR: Color = Color::srgb(0.95, 0.5, 0.3);
const IXIL: Color = Color::srgb(0.5, 0.95, 0.6);
const ANCIENT: Color = Color::srgb(0.4, 0.75, 0.7);

/// Handling: fighters are quick and twitchy, bombers and runabouts heavy.
fn fighter_thr() -> Thrusters {
    Thrusters { main: 30.0, retro: 12.0, lateral: 9.0, vertical: 9.0, max_rate: Vec3::new(1.7, 1.5, 2.4), ang_accel: 3.4 }
}
fn bomber_thr() -> Thrusters {
    Thrusters { main: 22.0, retro: 8.0, lateral: 5.0, vertical: 5.0, max_rate: Vec3::new(1.0, 0.9, 1.4), ang_accel: 1.8 }
}
/// Ancient craft: heavy, and stronger than they look; they turn like stone.
pub(crate) fn ancient_thr(k: f32) -> Thrusters {
    Thrusters { main: 26.0 * k, retro: 14.0 * k, lateral: 7.0 * k, vertical: 7.0 * k, max_rate: Vec3::new(0.8, 0.7, 1.0) * k, ang_accel: 1.4 * k }
}
fn runabout_thr() -> Thrusters {
    Thrusters { main: 16.0, retro: 8.0, lateral: 6.0, vertical: 6.0, max_rate: Vec3::new(1.1, 1.0, 1.5), ang_accel: 2.0 }
}

/// A gun barrel along +Z from `at` (muzzle forward).
fn barrel(x: &mut Ext, at: Vec3, r: f32, len: f32) {
    let m = x.kit.metal.clone();
    x.add(Cylinder::new(r, len), &m, Transform::from_translation(at - Vec3::Z * len * 0.5).with_rotation(along()));
}

fn nav_lights(x: &mut Ext, port: Vec3, stbd: Vec3, r: f32) {
    let (red, green) = (x.kit.red.clone(), x.kit.green.clone());
    x.light(port, r, &red);
    x.light(stbd, r, &green);
}

// ---------------------------------------------------------------- Concord

/// KESTREL interceptor: one seat, twin cannon, swept wings. You board by the
/// lock behind the pilot's back.
pub fn human_fighter(cx: &mut Ctx, at: Transform) -> Built {
    let kit = cx.fa.kit(Race::Human).clone();
    let body = Volume::new(&[k(-8.0, 0.3, 0.3, 1.2), k(-6.5, 1.8, 1.5, 1.2), k(-4.2, 2.6, 2.2, 1.15), k(2.2, 2.6, 2.2, 1.15), k(4.6, 2.0, 1.8, 1.2), k(6.0, 1.1, 1.0, 1.2)], 3.5);
    let hull = Hull::new(vec![body.clone()]);
    let lv = Level::new(&kit, 0.0, -4.2).h(2.4).cw(0.8).hmax(1.75).bow_win().hall(r(Cockpit, 3.2)).hall(r(Airlock, 3.0).lock(1));
    let spec = Spec { name: "KESTREL", title: "CONCORD INTERCEPTOR KESTREL", blurb: "A Concord interceptor. One seat, two cannon, and a lock behind the pilot so they can be pulled out quickly if it comes to that.", hull: hull.clone(), levels: vec![lv], abandoned: false, crew: 0, seed: 111, flyable: true };
    let built = build(cx, &kit, &spec, at, HUMAN);
    let mut x = Ext::new(&kit, &built);
    x.band(&body, -6.0, 5.5, -0.06, 0.06, 1.012, &kit.accent, false);
    x.rib(&body, -1.0, 0.25, 1.015, &kit.hull_dark);
    for s in [-1.0f32, 1.0] {
        // Swept wings, low (under the lock's collar), cannon at the tips;
        // canted tail fins.
        x.add(fin(Vec3::new(s * (hull.skin_x(1.0, -0.85) - 0.2), -0.85, 1.0), 6.0, Vec3::new(s * 8.5, -1.1, 4.0), 1.8, 0.3), &kit.hull, Transform::default());
        x.add(Cuboid::new(0.5, 0.5, 3.0), &kit.hull_dark, Transform::from_xyz(s * 8.4, -1.1, 3.0));
        barrel(&mut x, Vec3::new(s * 8.4, -1.1, 1.6), 0.09, 3.2);
        x.add(fin(Vec3::new(s * 1.2, 3.0, 3.8), 3.0, Vec3::new(s * 2.8, 5.0, 5.6), 1.2, 0.22), &kit.hull, Transform::default());
        x.pod(Vec3::new(s * 1.3, 1.2, 4.6), 0.7, 2.6, &kit.hull_dark);
        x.drive(Vec3::new(s * 1.3, 1.2, 6.0), 0.6, 0.5);
    }
    nav_lights(&mut x, Vec3::new(-8.6, -0.75, 4.2), Vec3::new(8.6, -0.75, 4.2), 0.1);
    x.finish(cx, true);
    make_flyable(cx, &built, &hull, "KESTREL", fighter_thr());
    built
}

/// SHRIKE torpedo bomber: pilot and bombardier side by side, an ordnance
/// bay aft (you can walk in and look at the torpedoes), a dorsal gun.
pub fn human_bomber(cx: &mut Ctx, at: Transform) -> Built {
    let kit = cx.fa.kit(Race::Human).clone();
    let body = Volume::new(&[k(-10.0, 0.5, 0.5, 1.2), k(-8.5, 2.2, 1.8, 1.2), k(-6.2, 3.0, 2.3, 1.15), k(4.5, 3.1, 2.3, 1.15), k(7.0, 2.6, 2.0, 1.2), k(8.4, 1.4, 1.2, 1.2)], 3.8);
    let hull = Hull::new(vec![body.clone()]);
    let lv = Level::new(&kit, 0.0, -6.2).h(2.4).cw(0.8).bow_win().hall(r(Cockpit, 3.2)).hall(r(Airlock, 2.8).lock(-1)).hall(r(Armory, 4.6));
    let spec = Spec { name: "SHRIKE", title: "CONCORD TORPEDO BOMBER SHRIKE", blurb: "A Concord torpedo bomber. Two seats up front, six torpedoes aft, a dorsal gun nobody likes to man.", hull: hull.clone(), levels: vec![lv], abandoned: false, crew: 0, seed: 112, flyable: true };
    let built = build(cx, &kit, &spec, at, HUMAN);
    let mut x = Ext::new(&kit, &built);
    for z in [-4.0f32, 0.0, 4.0] {
        x.rib(&body, z, 0.3, 1.015, &kit.hull_dark);
    }
    x.band(&body, -8.0, 7.5, PI - 0.07, PI + 0.07, 1.012, &kit.accent, false);
    for s in [-1.0f32, 1.0] {
        // Low wings, under the lock's collar.
        x.add(fin(Vec3::new(s * (hull.skin_x(1.5, -0.95) - 0.2), -0.95, 1.5), 7.0, Vec3::new(s * 9.0, -1.2, 3.5), 3.0, 0.35), &kit.hull, Transform::default());
        // Torpedoes slung under the wings, matching the bay inside.
        for o in [4.5f32, 7.0] {
            x.pod(Vec3::new(s * o, -1.6, 1.8), 0.32, 3.4, &kit.accent);
        }
        x.pod(Vec3::new(s * 2.2, 0.8, 5.6), 0.8, 3.0, &kit.hull_dark);
        x.drive(Vec3::new(s * 2.2, 0.8, 7.4), 0.7, 0.6);
    }
    x.drive(Vec3::new(0.0, 1.4, 8.4), 0.8, 0.5);
    // Dorsal turret over the airlock.
    let top = hull.top_y(0.0, -2.0);
    x.add(Cylinder::new(0.8, 0.5), &kit.hull_dark, Transform::from_xyz(0.0, top + 0.2, -2.0));
    for o in [-0.25f32, 0.25] {
        barrel(&mut x, Vec3::new(o, top + 0.45, -2.4), 0.07, 2.4);
    }
    nav_lights(&mut x, Vec3::new(-9.1, -1.0, 4.0), Vec3::new(9.1, -1.0, 4.0), 0.1);
    x.finish(cx, true);
    make_flyable(cx, &built, &hull, "SHRIKE", bomber_thr());
    built
}

/// TENDER LARK runabout: two seats, a little cabin with a bunk, a cargo
/// locker. What the yard crews use to get between ships.
pub fn human_runabout(cx: &mut Ctx, at: Transform) -> Built {
    let kit = cx.fa.kit(Race::Human).clone();
    let body = Volume::new(&[k(-7.5, 0.8, 0.7, 1.25), k(-6.6, 2.4, 2.0, 1.25), k(-5.2, 3.0, 2.3, 1.2), k(4.0, 3.0, 2.3, 1.2), k(5.6, 2.4, 2.0, 1.25), k(6.3, 1.0, 0.9, 1.25)], 4.2);
    let hull = Hull::new(vec![body.clone()]);
    let lv = Level::new(&kit, 0.0, -5.2).h(2.4).cw(0.8).bow_win().hall(r(Cockpit, 3.0).win()).hall(r(Cabin, 3.6).lock(1).win()).hall(r(Cargo, 2.6));
    let spec = Spec { name: "TENDER LARK", title: "CONCORD RUNABOUT TENDER LARK", blurb: "A yard runabout. Two seats, one bunk, a coffee maker bolted to the bulkhead. Smells of solder.", hull: hull.clone(), levels: vec![lv], abandoned: false, crew: 0, seed: 113, flyable: true };
    let built = build(cx, &kit, &spec, at, HUMAN);
    let mut x = Ext::new(&kit, &built);
    x.band(&body, -5.0, 4.0, -0.08, 0.08, 1.012, &kit.accent, false);
    for s in [-1.0f32, 1.0] {
        // Thruster quads, a pod each side, skids.
        // (Aft of the lock, so its collar runs out clear between them.)
        x.pod(Vec3::new(s * 3.3, 1.0, 3.0), 0.5, 3.0, &kit.hull_dark);
        x.drive(Vec3::new(s * 3.3, 1.0, 5.0), 0.45, 0.4);
        for z in [-4.0f32, 2.8] {
            x.add(Cuboid::new(0.6, 0.35, 0.6), &kit.hull_dark, Transform::from_xyz(s * 3.05, 2.2, z));
            x.add(Cylinder::new(0.08, 0.8), &kit.metal, Transform::from_xyz(s * 1.6, -0.9, z));
        }
        x.add(Cuboid::new(0.2, 0.12, 8.5), &kit.metal, Transform::from_xyz(s * 1.6, -1.3, -0.6));
    }
    x.drive(Vec3::new(0.0, 1.25, 6.3), 0.6, 0.4);
    x.add(Cylinder::new(0.04, 1.4), &kit.metal, Transform::from_xyz(-0.8, 4.0, 1.0));
    nav_lights(&mut x, Vec3::new(-3.9, 1.0, 3.0), Vec3::new(3.9, 1.0, 3.0), 0.1);
    x.finish(cx, true);
    make_flyable(cx, &built, &hull, "TENDER LARK", runabout_thr());
    built
}

// ---------------------------------------------------------------- Tessari

/// GLINT duellist: a single pearl teardrop inside a gold ring, wings like
/// a swift's.
pub fn tessari_fighter(cx: &mut Ctx, at: Transform) -> Built {
    let kit = cx.fa.kit(Race::Tessari).clone();
    let body = Volume::new(&[k(-9.0, 0.3, 0.3, 1.4), k(-7.2, 2.0, 1.8, 1.3), k(-4.6, 2.9, 2.5, 1.2), k(2.0, 2.9, 2.5, 1.2), k(5.5, 2.0, 1.8, 1.3), k(8.0, 0.6, 0.6, 1.5)], 2.4);
    let hull = Hull::new(vec![body.clone()]);
    let lv = Level::new(&kit, 0.0, -4.4).h(2.5).cw(0.8).hmax(1.75).bow_win().hall(r(Cockpit, 3.2).win()).hall(r(Airlock, 3.0).lock(-1));
    let spec = Spec { name: "GLINT", title: "TESSARI DUELLIST GLINT", blurb: "A Tessari duellist. One couch, one lance, no armour to speak of: they consider it impolite to be hit.", hull: hull.clone(), levels: vec![lv], abandoned: false, crew: 0, seed: 211, flyable: true };
    let built = build(cx, &kit, &spec, at, TESSARI);
    let mut x = Ext::new(&kit, &built);
    for s in [-1.0f32, 1.0] {
        // (Low, under the lock's collar.)
        x.add(fin(Vec3::new(s * (hull.skin_x(0.0, -0.85) - 0.2), -0.85, 0.0), 6.0, Vec3::new(s * 10.0, -0.75, 6.5), 1.2, 0.2), &kit.hull, Transform::default());
        x.add(fin(Vec3::new(s * 8.0, -0.78, 4.8), 2.2, Vec3::new(s * 10.2, -0.75, 6.8), 0.8, 0.25), &kit.accent, Transform::default());
        x.nozzle(Vec3::new(s * 0.8, 1.6, 7.6), 0.45);
    }
    halo(&mut x, Vec3::new(0.0, 1.2, 3.0), 4.2, 0.35);
    // The lance: one long gold emitter under the nose.
    x.add(Cylinder::new(0.12, 6.0), &kit.accent, Transform::from_xyz(0.0, -0.9, -9.0).with_rotation(along()));
    x.band(&body, -7.0, 6.5, -0.04, 0.04, 1.01, &kit.glow, true);
    x.band(&body, -7.0, 6.5, PI - 0.04, PI + 0.04, 1.01, &kit.glow, true);
    nav_lights(&mut x, Vec3::new(-10.3, -0.6, 7.0), Vec3::new(10.3, -0.6, 7.0), 0.12);
    x.finish(cx, true);
    make_flyable(cx, &built, &hull, "GLINT", fighter_thr());
    built
}

/// VESPER lancer: a two-seat bomber with a long throat of an emitter and
/// a reliquary of charges aft.
pub fn tessari_bomber(cx: &mut Ctx, at: Transform) -> Built {
    let kit = cx.fa.kit(Race::Tessari).clone();
    let body = Volume::new(&[k(-11.5, 0.4, 0.4, 1.5), k(-9.5, 2.4, 2.0, 1.35), k(-6.5, 3.3, 2.7, 1.25), k(4.5, 3.3, 2.7, 1.25), k(8.0, 2.4, 2.1, 1.4), k(10.5, 0.8, 0.8, 1.6)], 2.4);
    let hull = Hull::new(vec![body.clone()]);
    let lv = Level::new(&kit, 0.0, -6.4).h(2.5).cw(0.8).bow_win().hall(r(Cockpit, 3.2).win()).hall(r(Airlock, 2.8).lock(1)).hall(r(Shrine, 4.4));
    let spec = Spec { name: "VESPER", title: "TESSARI LANCER VESPER", blurb: "A Tessari lancer. Two couches, and behind them a small shrine where the charges are kept and blessed before they're thrown.", hull: hull.clone(), levels: vec![lv], abandoned: false, crew: 0, seed: 212, flyable: true };
    let built = build(cx, &kit, &spec, at, TESSARI);
    let mut x = Ext::new(&kit, &built);
    for s in [-1.0f32, 1.0] {
        // (Low, under the lock's collar.)
        x.add(fin(Vec3::new(s * (hull.skin_x(2.0, -1.0) - 0.2), -1.0, 2.0), 9.0, Vec3::new(s * 9.5, -1.3, 8.0), 2.0, 0.24), &kit.hull, Transform::default());
        x.add(fin(Vec3::new(s * 7.0, -1.2, 6.0), 3.0, Vec3::new(s * 9.6, -1.3, 8.2), 1.2, 0.3), &kit.accent, Transform::default());
        // Charges hung in gold cradles under the wings.
        x.pod(Vec3::new(s * 6.0, -1.8, 4.0), 0.4, 2.2, &kit.accent);
        x.nozzle(Vec3::new(s * 1.1, 1.8, 10.3), 0.55);
    }
    x.add(fin(Vec3::new(0.0, 3.8, 4.0), 5.0, Vec3::new(0.0, 6.4, 8.5), 1.6, 0.2), &kit.accent, Transform::default());
    halo(&mut x, Vec3::new(0.0, 1.3, 6.5), 3.8, 0.3);
    x.add(Cylinder::new(0.2, 4.0), &kit.accent, Transform::from_xyz(0.0, -0.6, -12.0).with_rotation(along()));
    x.band(&body, -9.0, 9.0, FRAC_PI_2 - 0.05, FRAC_PI_2 + 0.05, 1.01, &kit.accent, false);
    x.band(&body, -8.0, 8.0, -0.04, 0.04, 1.01, &kit.glow, true);
    nav_lights(&mut x, Vec3::new(-9.8, -1.3, 8.4), Vec3::new(9.8, -1.3, 8.4), 0.12);
    x.finish(cx, true);
    make_flyable(cx, &built, &hull, "VESPER", bomber_thr());
    built
}

/// LANTERN pinnace: a two-person yacht, almost all window, with a lounge
/// to watch the stars go by from.
pub fn tessari_runabout(cx: &mut Ctx, at: Transform) -> Built {
    let kit = cx.fa.kit(Race::Tessari).clone();
    let body = Volume::new(&[k(-8.5, 0.4, 0.4, 1.5), k(-7.0, 2.4, 2.1, 1.4), k(-5.0, 3.3, 2.8, 1.3), k(4.0, 3.3, 2.8, 1.3), k(6.5, 2.2, 2.0, 1.4), k(8.0, 0.8, 0.8, 1.6)], 2.4);
    let hull = Hull::new(vec![body.clone()]);
    let lv = Level::new(&kit, 0.0, -5.0).h(2.6).cw(0.8).bow_win().hall(r(Cockpit, 3.0).win()).hall(r(Lounge, 4.2).lock(-1).win()).hall(r(Cabin, 2.6).win());
    let spec = Spec { name: "LANTERN", title: "TESSARI PINNACE LANTERN", blurb: "A Tessari pinnace for two. The windows are most of the hull. There's a bowl of something fragrant by the lock.", hull: hull.clone(), levels: vec![lv], abandoned: false, crew: 0, seed: 213, flyable: true };
    let built = build(cx, &kit, &spec, at, TESSARI);
    let mut x = Ext::new(&kit, &built);
    for s in [-1.0f32, 1.0] {
        // (High, over the lock's collar.)
        x.add(fin(Vec3::new(s * (hull.skin_x(1.5, 3.2) - 0.2), 3.2, 1.5), 5.0, Vec3::new(s * 6.0, 4.2, 5.5), 1.4, 0.2), &kit.hull, Transform::default());
        x.nozzle(Vec3::new(s * 0.9, 1.7, 7.9), 0.45);
    }
    halo(&mut x, Vec3::new(0.0, 1.3, -2.7), 4.0, 0.25);
    x.band(&body, -7.0, 7.0, FRAC_PI_2 - 0.05, FRAC_PI_2 + 0.05, 1.01, &kit.accent, false);
    nav_lights(&mut x, Vec3::new(-6.1, 4.2, 5.7), Vec3::new(6.1, 4.2, 5.7), 0.1);
    x.finish(cx, true);
    make_flyable(cx, &built, &hull, "LANTERN", runabout_thr());
    built
}

// ---------------------------------------------------------------- Vorr

/// SPITE raider: an armoured wedge round one Vorr and two heavy guns.
pub fn vorr_fighter(cx: &mut Ctx, at: Transform) -> Built {
    let kit = cx.fa.kit(Race::Vorr).clone();
    let body = Volume::new(&[k(-8.5, 0.8, 0.6, 1.2), k(-6.0, 2.4, 2.0, 1.2), k(-4.2, 3.0, 2.5, 1.2), k(2.6, 3.0, 2.5, 1.2), k(5.0, 2.6, 2.2, 1.2)], 3.0).faceted(8);
    let hull = Hull::new(vec![body.clone()]);
    let lv = Level::new(&kit, 0.0, -4.2).h(2.4).cw(0.8).hmax(1.75).bow_win().hall(r(Cockpit, 3.2)).hall(r(Airlock, 3.0).lock(1));
    let spec = Spec { name: "SPITE", title: "VORR RAIDER SPITE", blurb: "A Vorr raider: one pilot, two autocannon, more armour than engine. They don't bother with ejection seats.", hull: hull.clone(), levels: vec![lv], abandoned: false, crew: 0, seed: 311, flyable: true };
    let built = build(cx, &kit, &spec, at, VORR);
    let mut x = Ext::new(&kit, &built);
    plates(&mut x, &hull, -4.0, 3.0, 1.2, 1.8);
    for s in [-1.0f32, 1.0] {
        // Stubby armoured wings, a gun pod hung under each.
        // (Low, under the lock's collar.)
        x.add(fin(Vec3::new(s * (hull.skin_x(1.0, -1.0) - 0.2), -1.0, 1.0), 5.0, Vec3::new(s * 6.0, -1.4, 2.5), 3.0, 0.5), &kit.hull_dark, Transform::default());
        x.add(Cuboid::new(0.9, 0.9, 3.5), &kit.hull_dark, Transform::from_xyz(s * 4.5, -1.85, -0.5));
        barrel(&mut x, Vec3::new(s * 4.5, -1.85, -2.2), 0.16, 3.4);
        furnace(&mut x, Vec3::new(s * 1.4, 1.2, 5.6), 1.4, 1.5, 1.4);
    }
    x.add(Cone { radius: 0.4, height: 2.5 }.mesh().resolution(6).build(), &kit.metal, Transform::from_xyz(0.0, 0.9, -9.6).with_rotation(Quat::from_rotation_x(-FRAC_PI_2)));
    nav_lights(&mut x, Vec3::new(-6.0, -1.4, 3.6), Vec3::new(6.0, -1.4, 3.6), 0.12);
    x.finish(cx, true);
    make_flyable(cx, &built, &hull, "SPITE", fighter_thr());
    built
}

/// SKULLBREAKER siege bomber: pilot and gunner in a slab with a rack of
/// warheads aft and a turret on its back.
pub fn vorr_bomber(cx: &mut Ctx, at: Transform) -> Built {
    let kit = cx.fa.kit(Race::Vorr).clone();
    let body = Volume::new(&[k(-11.0, 1.2, 0.8, 1.2), k(-8.5, 2.8, 2.3, 1.2), k(-6.4, 3.4, 2.7, 1.2), k(5.0, 3.6, 2.7, 1.2), k(7.6, 3.2, 2.4, 1.2)], 3.0).faceted(8);
    let hull = Hull::new(vec![body.clone()]);
    let lv = Level::new(&kit, 0.0, -6.4).h(2.4).cw(0.8).bow_win().hall(r(Cockpit, 3.2)).hall(r(Airlock, 2.8).lock(-1)).hall(r(Armory, 5.0));
    let spec = Spec { name: "SKULLBREAKER", title: "VORR SIEGE BOMBER SKULLBREAKER", blurb: "A Vorr siege bomber. Two seats, eight warheads, and a gun on the roof for whoever loses the argument about who flies.", hull: hull.clone(), levels: vec![lv], abandoned: false, crew: 0, seed: 312, flyable: true };
    let built = build(cx, &kit, &spec, at, VORR);
    let mut x = Ext::new(&kit, &built);
    plates(&mut x, &hull, -6.0, 5.0, 1.2, 2.0);
    let top = hull.top_y(0.0, -1.5);
    turret(&mut x, Vec3::new(0.0, top, -1.5), 0.6, true);
    for s in [-1.0f32, 1.0] {
        // (Low, under the lock's collar.)
        x.add(fin(Vec3::new(s * (hull.skin_x(2.0, -1.1) - 0.2), -1.1, 2.0), 7.0, Vec3::new(s * 8.0, -1.5, 4.0), 3.5, 0.55), &kit.hull_dark, Transform::default());
        // Warhead racks under the wings, blunt and ugly.
        for o in [5.0f32, 7.0] {
            x.add(Cuboid::new(0.8, 0.8, 2.6), &kit.accent, Transform::from_xyz(s * o, -2.2, 2.4));
        }
        furnace(&mut x, Vec3::new(s * 1.8, 1.2, 8.2), 1.6, 1.7, 1.8);
    }
    x.add(Cone { radius: 0.7, height: 3.0 }.mesh().resolution(6).build(), &kit.metal, Transform::from_xyz(0.0, 0.9, -12.5).with_rotation(Quat::from_rotation_x(-FRAC_PI_2)));
    nav_lights(&mut x, Vec3::new(-8.0, -1.5, 5.2), Vec3::new(8.0, -1.5, 5.2), 0.12);
    x.finish(cx, true);
    make_flyable(cx, &built, &hull, "SKULLBREAKER", bomber_thr());
    built
}

/// GRUBWAGON hauler: a two-Vorr box with a bunk and a cage for whatever
/// they're carrying.
pub fn vorr_runabout(cx: &mut Ctx, at: Transform) -> Built {
    let kit = cx.fa.kit(Race::Vorr).clone();
    let body = Volume::new(&[k(-8.0, 1.6, 1.2, 1.2), k(-6.6, 3.0, 2.5, 1.2), k(-5.2, 3.4, 2.7, 1.2), k(4.5, 3.4, 2.7, 1.2), k(6.4, 3.0, 2.4, 1.2)], 3.5).faceted(8);
    let hull = Hull::new(vec![body.clone()]);
    let lv = Level::new(&kit, 0.0, -5.2).h(2.4).cw(0.8).bow_win().hall(r(Cockpit, 3.0)).hall(r(Barracks, 3.6).lock(1)).hall(r(Brig, 3.0));
    let spec = Spec { name: "GRUBWAGON", title: "VORR HAULER GRUBWAGON", blurb: "A Vorr hauler for two, and a cage at the back. The cage has scratches on the inside.", hull: hull.clone(), levels: vec![lv], abandoned: false, crew: 0, seed: 313, flyable: true };
    let built = build(cx, &kit, &spec, at, VORR);
    let mut x = Ext::new(&kit, &built);
    plates(&mut x, &hull, -5.0, 4.5, 1.2, 2.0);
    for s in [-1.0f32, 1.0] {
        furnace(&mut x, Vec3::new(s * 1.9, 1.2, 7.0), 1.4, 1.6, 1.4);
        // (Aft of the lock.)
        x.add(Cuboid::new(0.5, 2.2, 4.0), &kit.hull_dark, Transform::from_xyz(s * 3.4, 1.2, 3.0));
    }
    nav_lights(&mut x, Vec3::new(-3.7, 2.4, -3.0), Vec3::new(3.7, 2.4, -3.0), 0.12);
    x.finish(cx, true);
    make_flyable(cx, &built, &hull, "GRUBWAGON", runabout_thr());
    built
}

// ---------------------------------------------------------------- Ixil

/// STINGER: a black barb with a single hunter in it, mandibles forward,
/// its wing-cases split open in flight into two blades.
pub fn ixil_fighter(cx: &mut Ctx, at: Transform) -> Built {
    let kit = cx.fa.kit(Race::Ixil).clone();
    let body = Volume::new(&[k(-9.0, 0.3, 0.3, 1.4), k(-6.8, 2.0, 1.9, 1.3), k(-4.4, 2.9, 2.5, 1.2), k(2.0, 2.9, 2.5, 1.2), k(5.5, 1.8, 1.7, 1.3), k(8.5, 0.4, 0.4, 1.6)], 2.4);
    let hull = Hull::new(vec![body.clone()]);
    let lv = Level::new(&kit, 0.0, -4.4).h(2.5).cw(0.8).hmax(1.75).bow_win().hall(r(Cockpit, 3.2)).hall(r(Airlock, 3.0).lock(1));
    let spec = Spec { name: "STINGER", title: "IXIL STINGER", blurb: "An Ixil hunter-craft for one. The pilot's couch is warm, and grown to fit someone who isn't you.", hull: hull.clone(), levels: vec![lv], abandoned: false, crew: 0, seed: 411, flyable: true };
    let built = build(cx, &kit, &spec, at, IXIL);
    let mut x = Ext::new(&kit, &built);
    carapace(&mut x, &body, 2.0, 8.5, 1.6);
    mandibles(&mut x, Vec3::new(1.4, 0.6, -6.5), 5.0, 0.3);
    compound_eye(&mut x, Vec3::new(0.0, 3.1, -5.0), Vec3::new(0.0, 1.0, -1.1), 0.9);
    for s in [-1.0f32, 1.0] {
        // The wing-cases, opened out: a hard shell, broad to its blunt tip,
        // a glowing membrane edge under it.
        // (High, over the lock's collar.)
        x.add(fin(Vec3::new(s * (hull.skin_x(1.5, 3.35) - 0.2), 3.35, 1.5), 7.0, Vec3::new(s * 8.0, 3.1, 5.0), 4.0, 0.3), &kit.accent, Transform::default());
        x.add(fin(Vec3::new(s * (hull.skin_x(1.8, 3.12) - 0.2), 3.12, 1.8), 6.0, Vec3::new(s * 7.6, 2.95, 5.3), 3.0, 0.08), &kit.glow, Transform::default());
    }
    vents(&mut x, Vec3::new(0.0, 1.6, 8.0), 0.45, 2);
    x.finish(cx, true);
    make_flyable(cx, &built, &hull, "STINGER", fighter_thr());
    built
}

/// SPORECASTER: a two-seat bomber under heavy wing-cases, its seed-charges
/// carried in hard pods under them.
pub fn ixil_bomber(cx: &mut Ctx, at: Transform) -> Built {
    let kit = cx.fa.kit(Race::Ixil).clone();
    let body = Volume::new(&[k(-11.0, 0.4, 0.4, 1.5), k(-8.6, 2.4, 2.2, 1.35), k(-6.4, 3.3, 2.8, 1.25), k(4.6, 3.5, 2.9, 1.25), k(8.0, 2.6, 2.4, 1.4), k(10.5, 0.6, 0.6, 1.6)], 2.4);
    let hull = Hull::new(vec![body.clone()]);
    let lv = Level::new(&kit, 0.0, -6.4).h(2.5).cw(0.8).bow_win().hall(r(Cockpit, 3.2)).hall(r(Airlock, 2.8).lock(-1)).hall(r(Hatchery, 5.0));
    let spec = Spec { name: "SPORECASTER", title: "IXIL SPORECASTER", blurb: "An Ixil bomber for two. What it drops isn't explosive. It hatches.", hull: hull.clone(), levels: vec![lv], abandoned: false, crew: 0, seed: 412, flyable: true };
    let built = build(cx, &kit, &spec, at, IXIL);
    let mut x = Ext::new(&kit, &built);
    carapace(&mut x, &body, 3.0, 10.0, 1.8);
    elytra(&mut x, &body, -5.0, 9.0, 1.18);
    mandibles(&mut x, Vec3::new(1.8, 0.4, -8.6), 5.0, 0.35);
    compound_eye(&mut x, Vec3::new(0.0, 3.6, -7.2), Vec3::new(0.0, 1.0, -1.0), 1.0);
    for s in [-1.0f32, 1.0] {
        // Seed-charge pods: hard ovoids slung on struts, a seam of glow each.
        x.add(Cuboid::new(1.4, 0.25, 1.0), &kit.hull_dark, Transform::from_xyz(s * 3.4, 0.2, 2.5));
        x.add(Sphere::new(0.8).mesh().uv(12, 8), &kit.hull, Transform::from_xyz(s * 4.5, 0.0, 2.5).with_scale(Vec3::new(1.0, 0.85, 2.2)));
        x.glow(Cuboid::new(0.08, 0.05, 3.2), &kit.glow, Transform::from_xyz(s * 4.5, 0.7, 2.5));
    }
    vents(&mut x, Vec3::new(0.0, 1.6, 10.3), 0.6, 3);
    x.finish(cx, true);
    make_flyable(cx, &built, &hull, "SPORECASTER", bomber_thr());
    built
}

/// LURE: an Ixil runabout for two, with a pair of cocoons for anyone they
/// bring home.
pub fn ixil_runabout(cx: &mut Ctx, at: Transform) -> Built {
    let kit = cx.fa.kit(Race::Ixil).clone();
    let body = Volume::new(&[k(-8.5, 0.5, 0.5, 1.5), k(-6.8, 2.4, 2.2, 1.4), k(-5.0, 3.3, 2.8, 1.3), k(4.0, 3.3, 2.8, 1.3), k(6.5, 2.2, 2.0, 1.4), k(8.5, 0.5, 0.5, 1.6)], 2.4);
    let hull = Hull::new(vec![body.clone()]);
    let lv = Level::new(&kit, 0.0, -5.0).h(2.5).cw(0.8).bow_win().hall(r(Cockpit, 3.0)).hall(r(Cocoons, 4.4).lock(-1)).hall(r(Storage, 2.4));
    let spec = Spec { name: "LURE", title: "IXIL LURE", blurb: "An Ixil runabout. Two couches forward, two cocoons aft. One of the cocoons is occupied.", hull: hull.clone(), levels: vec![lv], abandoned: false, crew: 0, seed: 413, flyable: true };
    let built = build(cx, &kit, &spec, at, IXIL);
    let mut x = Ext::new(&kit, &built);
    carapace(&mut x, &body, -4.0, 8.0, 2.0);
    compound_eye(&mut x, Vec3::new(0.0, 3.5, -5.4), Vec3::new(0.0, 1.0, -1.0), 1.1);
    vents(&mut x, Vec3::new(0.0, 1.7, 8.3), 0.5, 2);
    x.finish(cx, true);
    make_flyable(cx, &built, &hull, "LURE", runabout_thr());
    built
}

// ---------------------------------------------------------------- Ancients

/// THE SPLINTER: an Ancient fighter, sized for one of them, so it's as big
/// as a Concord freighter's crew section: a faceted stone block, a glass
/// lens in its brow, a gate astern. Dead in the water.
pub fn ancient_fighter(cx: &mut Ctx, at: Transform) -> Built {
    let kit = cx.fa.kit(Race::Ancient).clone();
    // (A short blunt prow, the cockpit in its brow behind the lens.)
    let body = Volume::new(&[k(-12.5, 4.8, 4.6, 4.2), k(-10.5, 7.0, 6.5, 4.2), k(8.0, 6.8, 6.4, 4.2), k(18.0, 2.0, 2.0, 4.2)], 2.2).faceted(8);
    let hull = Hull::new(vec![body.clone()]);
    let lv = Level::new(&kit, 0.0, -10.0).h(7.8).cw(3.0).bow_win().hall(r(Cockpit, 8.0)).hall(r(Airlock, 10.0).lock(1));
    let spec = Spec { name: "THE SPLINTER", title: "ANCIENT FIGHTER", blurb: "A fighter, for one of them. Its seat is built for something that sat folded, like a mantis. The guns still have a charge in them.", hull: hull.clone(), levels: vec![lv], abandoned: true, crew: 0, seed: 511, flyable: true };
    let built = build(cx, &kit, &spec, at, ANCIENT);
    let mut x = Ext::new(&kit, &built);
    let glow = iris(cx, 0.6);
    // Its brow: the lens, glass, the cockpit looking out through it. On
    // its back, a stepped canopy; swept stone vanes low on either side;
    // the gate astern.
    terraces(&mut x, &body, -8.0, 4.0, 2, 1.2, 7.0);
    glyphs(&mut x, &body, -9.0, 16.0, &[0.3, PI - 0.3, -0.7, PI + 0.7], 5.0, 511);
    for s in [-1.0f32, 1.0] {
        // (Low, under the lock's collar.)
        x.add(fin(Vec3::new(s * (hull.skin_x(4.0, -1.7) - 0.4), -1.7, 4.0), 16.0, Vec3::new(s * 15.0, -2.6, 12.0), 5.0, 0.9), &kit.hull, Transform::default());
    }
    gate(&mut x, &body, 15.0, 9.0, 1.4);
    // It still answers a hand on the controls: its drive is a pale light in
    // the stern, under the gate.
    x.nozzle(Vec3::new(0.0, 4.2, 18.2), 1.6);
    super::ancient::glass_eyes(cx, &x, &[(0.0, 3.2, 3.6)], &[&glow]);
    x.finish(cx, true);
    make_flyable(cx, &built, &hull, "THE SPLINTER", ancient_thr(1.0));
    built
}

/// THE PAIRED: a two-seat Ancient boat, two cockpits facing each other
/// across a vault. Nobody knows what the second seat was for.
pub fn ancient_boat(cx: &mut Ctx, at: Transform) -> Built {
    let kit = cx.fa.kit(Race::Ancient).clone();
    // (A short blunt prow; the cockpit in its brow looks out through a
    // pair of lenses, side by side.)
    let body = Volume::new(&[k(-14.5, 6.6, 5.6, 4.5), k(-12.5, 8.4, 7.0, 4.5), k(12.0, 8.0, 7.0, 4.5), k(22.0, 5.0, 4.5, 4.5), k(28.0, 0.6, 0.6, 4.5)], 2.2).faceted(6);
    let hull = Hull::new(vec![body.clone()]);
    let lv = Level::new(&kit, 0.0, -12.0).h(8.2).cw(3.0).bow_win().hall(r(Cockpit, 9.0)).hall(r(Vault, 10.0).lock(-1)).hall(r(Machine, 6.0));
    let spec = Spec { name: "THE PAIRED", title: "ANCIENT TWO-SEAT BOAT", blurb: "A boat for two of them, side by side. One seat has been worn smooth. The other was never used.", hull: hull.clone(), levels: vec![lv], abandoned: true, crew: 0, seed: 512, flyable: true };
    let built = build(cx, &kit, &spec, at, ANCIENT);
    let mut x = Ext::new(&kit, &built);
    // Two glass lenses side by side in the brow, their rims never lit at
    // the same time.
    let (ga, gb) = (iris(cx, 0.0), iris(cx, PI));
    terraces(&mut x, &body, -4.0, 14.0, 2, 1.6, 10.0);
    glyphs(&mut x, &body, -11.0, 24.0, &[0.1, PI - 0.1, -0.8, PI + 0.8], 6.0, 512);
    gate(&mut x, &body, 22.0, 11.0, 1.6);
    for s in [-1.0f32, 1.0] {
        // (Aft of the lock.)
        x.add(fin(Vec3::new(s * 7.0, 4.0, 11.0), 12.0, Vec3::new(s * 18.0, -4.0, 26.0), 4.0, 0.8), &kit.hull_dark, Transform::default());
    }
    x.nozzle(Vec3::new(0.0, 4.5, 28.4), 1.8);
    // (Two lenses run together, so the helm, between them, sees straight out.)
    super::ancient::glass_eyes(cx, &x, &[(-2.2, 2.7, 2.8), (2.2, 2.7, 2.8)], &[&ga, &gb]);
    x.finish(cx, true);
    make_flyable(cx, &built, &hull, "THE PAIRED", ancient_thr(0.8));
    built
}
