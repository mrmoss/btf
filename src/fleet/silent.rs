//! The Silent: whoever builds the green sphere. Nobody has heard them say
//! anything, on any band; the Concord named them for it. Their crews are
//! seen, sometimes, and watch you, and say nothing.
//!
//! Everything they build is a globe, or globes strung on a neck: near-black
//! green, glossy, banded with dark armour, the bands seamed with green
//! light. Every one of them has an eye: a flat face at the bow ringed like
//! an iris round a lens, where their beams leave and where they see from.
//! There is no glass anywhere on them; their cockpits watch the eye's view
//! on a screen. No running lights either: they don't want to be seen.
//! Nothing on them sticks out.

use bevy::prelude::*;
use std::f32::consts::{FRAC_PI_2, PI};

use super::{
    deco::{make_flyable, Ext},
    hull::{k, Hull, Key, Volume},
    kit::{Kit, Race},
    plan::{build, r, Built, Ctx, Kind::*, Level, Spec},
};
use crate::ship::Thrusters;

const POI: Color = Color::srgb(0.3, 1.0, 0.4);

/// A globe along Z, centred at `zc`: `r` across, `rz` along, its bow cut
/// flat where it's `bow` of `r` across (the eye's face), its stern flat at
/// `stern` (the drive). Keys from bow to stern.
fn globe(zc: f32, r: f32, rz: f32, cy: f32, bow: f32, stern: f32) -> Vec<Key> {
    let (a0, a1) = (bow.asin(), PI - stern.asin());
    (0..=28)
        .map(|i| {
            let a = a0 + (a1 - a0) * i as f32 / 28.0;
            k(zc - rz * a.cos(), r * a.sin(), r * a.sin(), cy)
        })
        .collect()
}

/// Globes strung bow to stern on a neck `neck` across: (centre z, radius).
fn beads(list: &[(f32, f32)], neck: f32, cy: f32, bow: f32, stern: f32) -> Vec<Key> {
    let mut keys = Vec::new();
    for (i, &(zc, r)) in list.iter().enumerate() {
        let lo = if i == 0 { bow } else { (neck / r).min(0.95) };
        let hi = if i + 1 == list.len() { stern } else { (neck / r).min(0.95) };
        let (a0, a1) = (lo.asin(), PI - hi.asin());
        for j in 0..=20 {
            let a = a0 + (a1 - a0) * j as f32 / 20.0;
            let key = k(zc - r * a.cos(), r * a.sin(), r * a.sin(), cy);
            if keys.last().is_none_or(|l: &Key| key.z > l.z + 0.05) {
                keys.push(key);
            }
        }
    }
    keys
}

/// The skin's radius at z (for things laid on a globe's flat faces).
fn face(v: &Volume, end: bool) -> (f32, f32) {
    let key = if end { *v.keys.last().unwrap() } else { v.keys[0] };
    (key.z, key.rx)
}

/// The eye on a globe's flat bow face: a dark rim, rings of armour and
/// green light closing in on a lens, all laid on the face.
fn eye(x: &mut Ext, kit: &Kit, v: &Volume, cy: f32) {
    let (z, rf) = face(v, false);
    let flat = Quat::from_rotation_x(FRAC_PI_2);
    let t = (rf * 0.06).clamp(0.05, 1.2);
    x.add(Torus::new(rf - t * 1.6, rf + t * 0.3), &kit.hull_dark, Transform::from_xyz(0.0, cy, z).with_rotation(flat));
    for (i, f) in [0.74f32, 0.52].into_iter().enumerate() {
        let r = rf * f;
        x.add(Torus::new(r - t, r + t), &kit.hull_dark, Transform::from_xyz(0.0, cy, z).with_rotation(flat));
        let w = t * if i == 0 { 0.35 } else { 0.5 };
        x.glow(Torus::new(r + t, r + t + w), &kit.glow, Transform::from_xyz(0.0, cy, z - 0.01).with_rotation(flat));
    }
    // The lens: a shallow dome of light on the face.
    x.glow(Sphere::new(rf * 0.3).mesh().uv(24, 12), &kit.glow, Transform::from_xyz(0.0, cy, z).with_scale(Vec3::new(1.0, 1.0, 0.35)));
}

/// A flat stern face with its drive: a dark ring round a disc of green.
fn stern(x: &mut Ext, kit: &Kit, v: &Volume, cy: f32, flyable: bool) {
    let (z, rf) = face(v, true);
    let t = (rf * 0.07).clamp(0.05, 1.0);
    x.add(Torus::new(rf - t * 1.6, rf + t * 0.3), &kit.hull_dark, Transform::from_xyz(0.0, cy, z).with_rotation(Quat::from_rotation_x(FRAC_PI_2)));
    if flyable {
        x.nozzle(Vec3::new(0.0, cy, z + 0.02), rf * 0.72);
    } else {
        x.glow(Circle::new(rf * 0.72), &kit.glow, Transform::from_xyz(0.0, cy, z + 0.02));
    }
}

/// Bands of dark armour round the hull at each z, each with a seam of
/// green light along its middle; and meridian bands from eye to stern,
/// over the top, under the belly and on the four diagonals (never across
/// the flanks, where the collars are).
fn bands(x: &mut Ext, kit: &Kit, v: &Volume, rings: &[f32], meridians: bool) {
    let size = v.keys.iter().map(|k| k.rx).fold(0.0f32, f32::max);
    let w = (size * 0.06).clamp(0.15, 3.0);
    let grow = 1.0 + (0.12 / size).max(0.006);
    for &z in rings {
        x.rib(v, z - w * 0.5, w, grow, &kit.hull_dark);
        x.glow(v.ring(z - w * 0.1, w * 0.2, grow + 0.004), &kit.glow, Transform::default());
    }
    if meridians {
        let (z0, z1) = v.z_range();
        let (a, b) = (z0 + (z1 - z0) * 0.04, z1 - (z1 - z0) * 0.04);
        let d = (w / size * 0.5).clamp(0.01, 0.08);
        for th in [FRAC_PI_2, -FRAC_PI_2, FRAC_PI_2 - 0.85, FRAC_PI_2 + 0.85, -FRAC_PI_2 - 0.85, -FRAC_PI_2 + 0.85] {
            x.band(v, a, b, th - d, th + d, grow, &kit.hull_dark, false);
            x.band(v, a, b, th - d * 0.25, th + d * 0.25, grow + 0.004, &kit.glow, true);
        }
    }
}

fn thr(main: f32, lat: f32, turn: f32) -> Thrusters {
    Thrusters { main, retro: main * 0.5, lateral: lat, vertical: lat, max_rate: Vec3::new(turn, turn * 0.9, turn * 1.4), ang_accel: turn * 2.0 }
}

// ---------------------------------------------------------------- small craft

/// MOTE: one seat in a globe nine metres across, an eye, a drive. The
/// Concord's name: small, and hard to see.
pub fn fighter(cx: &mut Ctx, at: Transform) -> Built {
    let kit = cx.fa.kit(Race::Silent).clone();
    let cy = 1.2;
    let body = Volume::new(&globe(0.0, 4.4, 4.4, cy, 0.42, 0.32), 2.0);
    let hull = Hull::new(vec![body.clone()]);
    let lv = Level::new(&kit, 0.0, -2.4).h(2.3).cw(0.8).hmax(1.9).bow_win().hall(r(Cockpit, 2.6)).hall(r(Airlock, 2.4).lock(1));
    let spec = Spec { name: "MOTE", title: "SILENT FIGHTER (MOTE)", blurb: "One of theirs, the size of a room. One seat, facing a screen that shows what the eye sees. The seat is still warm.", hull: hull.clone(), levels: vec![lv], abandoned: false, crew: 0, seed: 911, flyable: true };
    let built = build(cx, &kit, &spec, at, POI);
    let mut x = Ext::new(&kit, &built);
    bands(&mut x, &kit, &body, &[-1.2], true);
    eye(&mut x, &kit, &body, cy);
    stern(&mut x, &kit, &body, cy, true);
    x.finish(cx, true);
    make_flyable(cx, &built, &hull, "MOTE", thr(28.0, 11.0, 1.6));
    built
}

/// GLANCE: two seats, a bigger eye, and a hold for whatever it fires.
pub fn bomber(cx: &mut Ctx, at: Transform) -> Built {
    let kit = cx.fa.kit(Race::Silent).clone();
    let cy = 1.2;
    let body = Volume::new(&globe(0.0, 5.4, 5.8, cy, 0.48, 0.3), 2.0);
    let hull = Hull::new(vec![body.clone()]);
    let lv = Level::new(&kit, 0.0, -3.2).h(2.4).cw(0.8).bow_win().hall(r(Cockpit, 3.2)).hall(r(Airlock, 2.8).lock(-1));
    let spec = Spec { name: "GLANCE", title: "SILENT TWO-SEAT (GLANCE)", blurb: "Two seats side by side, both facing the screen. Behind them, racks of something that hums when you come near.", hull: hull.clone(), levels: vec![lv], abandoned: false, crew: 0, seed: 912, flyable: true };
    let built = build(cx, &kit, &spec, at, POI);
    let mut x = Ext::new(&kit, &built);
    bands(&mut x, &kit, &body, &[-1.6, 2.6], true);
    eye(&mut x, &kit, &body, cy);
    stern(&mut x, &kit, &body, cy, true);
    x.finish(cx, true);
    make_flyable(cx, &built, &hull, "GLANCE", thr(22.0, 8.0, 1.2));
    built
}

/// PEARL: a stretched globe, two seats, a cabin and a locker.
pub fn runabout(cx: &mut Ctx, at: Transform) -> Built {
    let kit = cx.fa.kit(Race::Silent).clone();
    let cy = 1.2;
    let body = Volume::new(&globe(0.0, 4.8, 7.2, cy, 0.45, 0.3), 2.0);
    let hull = Hull::new(vec![body.clone()]);
    let lv = Level::new(&kit, 0.0, -4.4).h(2.4).cw(0.8).bow_win().hall(r(Cockpit, 3.0)).hall(r(Cabin, 3.4).lock(1)).hall(r(Cargo, 2.4));
    let spec = Spec { name: "PEARL", title: "SILENT RUNABOUT (PEARL)", blurb: "Two seats, a bunk shaped for something that sleeps curled, a locker of sealed green jars.", hull: hull.clone(), levels: vec![lv], abandoned: false, crew: 0, seed: 913, flyable: true };
    let built = build(cx, &kit, &spec, at, POI);
    let mut x = Ext::new(&kit, &built);
    bands(&mut x, &kit, &body, &[-2.8, 4.4], true);
    eye(&mut x, &kit, &body, cy);
    stern(&mut x, &kit, &body, cy, true);
    x.finish(cx, true);
    make_flyable(cx, &built, &hull, "PEARL", thr(16.0, 6.0, 1.1));
    built
}

/// BEAD: their ferry, a long globe of benches.
pub fn ferry(cx: &mut Ctx, at: Transform) -> Built {
    let kit = cx.fa.kit(Race::Silent).clone();
    let cy = 1.25;
    let body = Volume::new(&globe(0.0, 5.4, 9.8, cy, 0.4, 0.3), 2.0);
    let hull = Hull::new(vec![body.clone()]);
    let lv = Level::new(&kit, 0.0, -6.4).h(2.5).bow_win().hall(r(Cockpit, 3.0)).hall(r(Seats, 6.0).lock(1)).hall(r(Galley, 3.4));
    let spec = Spec { name: "BEAD", title: "SILENT FERRY (BEAD)", blurb: "Benches in rows, all facing the same way: toward the screen at the front, which shows the eye's view to everyone aboard.", hull: hull.clone(), levels: vec![lv], abandoned: false, crew: 0, seed: 914, flyable: true };
    let built = build(cx, &kit, &spec, at, POI);
    let mut x = Ext::new(&kit, &built);
    bands(&mut x, &kit, &body, &[-4.6, 4.2], true);
    eye(&mut x, &kit, &body, cy);
    stern(&mut x, &kit, &body, cy, true);
    x.finish(cx, true);
    make_flyable(cx, &built, &hull, "BEAD", thr(14.0, 5.0, 0.9));
    built
}

// ---------------------------------------------------------------- big ships

/// ROSARY: four globes strung on a neck: crew forward, two holds, the
/// drive aft. Collars at the equators of the holds.
pub fn hauler(cx: &mut Ctx, at: Transform) -> Built {
    let kit = cx.fa.kit(Race::Silent).clone();
    let cy = 0.0;
    let body = Volume::new(&beads(&[(-40.0, 11.0), (-12.0, 13.0), (16.0, 13.0), (42.0, 9.0)], 4.5, cy, 0.4, 0.4), 2.0);
    let hull = Hull::new(vec![body.clone()]);
    let lv = Level::new(&kit, -1.4, -48.0)
        .h(2.8)
        .hmax(10.0)
        .bow_win()
        .hall(r(Bridge, 8.0))
        .hall(r(Mess, 10.0))
        .hall(r(Storage, 6.0))
        .hall(r(Quarters, 9.0))
        .hall(r(Airlock, 6.0).lock(1))
        .hall(r(Hold, 21.0))
        .hall(r(Airlock, 8.0).lock(-1))
        .hall(r(Hold, 10.0))
        .hall(r(Storage, 8.0))
        .hall(r(Engineering, 10.0));
    let spec = Spec { name: "ROSARY", title: "SILENT HAULER (ROSARY)", blurb: "Four globes on a string. The holds are full of sealed spheres the size of a person, cold to the touch, and the crew stand by them as if they're listening.", hull: hull.clone(), levels: vec![lv], abandoned: false, crew: 5, seed: 915, flyable: false };
    let built = build(cx, &kit, &spec, at, POI);
    let mut x = Ext::new(&kit, &built);
    bands(&mut x, &kit, &body, &[-44.0, -36.0, -18.0, -5.0, 9.0, 23.0, 38.0, 46.0], true);
    eye(&mut x, &kit, &body, cy);
    stern(&mut x, &kit, &body, cy, false);
    x.finish(cx, false);
    built
}

/// IRIS: a warship, a globe fifty metres across with a great eye. Three
/// decks round a bridge that watches the eye's view on a wall-wide screen.
pub fn warship(cx: &mut Ctx, at: Transform) -> Built {
    let kit = cx.fa.kit(Race::Silent).clone();
    let cy = 0.0;
    let body = Volume::new(&globe(0.0, 26.0, 26.0, cy, 0.38, 0.25), 2.0);
    let hull = Hull::new(vec![body.clone()]);
    let l0 = Level::new(&kit, -4.8, -18.0)
        .wmax(9.0)
        .hmax(13.0)
        .hall(r(Armory, 6.0))
        .spine(24.0, vec![r(Quarters, 8.0), r(Stairs, 8.0), r(Storage, 8.0)], vec![r(Barracks, 8.0), r(Airlock, 8.0).lock(1), r(Mess, 8.0)])
        .hall(r(Engineering, 10.0));
    let l1 = Level::new(&kit, -1.6, -21.0)
        .wmax(9.0)
        .hmax(13.0)
        .bow_win()
        .hall(r(Bridge, 9.0))
        .spine(24.0, vec![r(Ops, 8.0), r(StairsTop, 8.0), r(Airlock, 8.0).lock(-1)], vec![r(Cabin, 8.0), r(Lab, 8.0), r(Stairs, 8.0)])
        .hall(r(Medbay, 10.0));
    let l2 = Level::new(&kit, 1.6, -18.0)
        .wmax(9.0)
        .hmax(13.0)
        .hall(r(Gunnery, 6.0))
        .spine(24.0, vec![r(Quarters, 8.0), r(Quarters, 8.0), r(Shrine, 8.0)], vec![r(Cabin, 8.0), r(Galley, 8.0), r(StairsTop, 8.0)])
        .hall(r(Machine, 10.0));
    let spec = Spec { name: "IRIS", title: "SILENT WARSHIP (IRIS)", blurb: "A sister of the sphere, half its size. Its eye is open. The crew turn to look at you, all together, and then back to their work.", hull: hull.clone(), levels: vec![l0, l1, l2], abandoned: false, crew: 10, seed: 916, flyable: false };
    let built = build(cx, &kit, &spec, at, POI);
    let mut x = Ext::new(&kit, &built);
    bands(&mut x, &kit, &body, &[-20.0, -12.0, 12.0, 20.0], true);
    eye(&mut x, &kit, &body, cy);
    stern(&mut x, &kit, &body, cy, false);
    x.finish(cx, false);
    built
}

/// UNBLINKING: a globe eighty metres across, as big as the sphere itself,
/// four decks deep. Whether it's another of what the sphere is, nobody
/// knows.
pub fn homeship(cx: &mut Ctx, at: Transform) -> Built {
    let kit = cx.fa.kit(Race::Silent).clone();
    let cy = 0.0;
    let body = Volume::new(&globe(0.0, 40.0, 40.0, cy, 0.34, 0.25), 2.0);
    let hull = Hull::new(vec![body.clone()]);
    let mut levels = Vec::new();
    for d in 0..4 {
        let y = -6.4 + d as f32 * 3.2;
        let mut l = Level::new(&kit, y, if d == 2 { -32.0 } else { -26.0 }).wmax(10.0).hmax(16.0);
        l = match d {
            2 => l.bow_win().hall(r(Bridge, 10.0)).hall(r(Ops, 6.0)),
            0 => l.hall(r(Hold, 10.0)),
            1 => l.hall(r(Mess, 10.0)),
            _ => l.hall(r(Garden, 10.0)),
        };
        let (mut p, mut s) = (vec![r(Quarters, 9.0), r(Lift, 6.0), r(Cabin, 9.0), r(Storage, 9.0)], vec![r(Quarters, 9.0), r(Lift, 6.0), r(Lab, 9.0), r(Medbay, 9.0)]);
        match d {
            1 => p[2] = r(Airlock, 9.0).lock(-1),
            2 => s[2] = r(Airlock, 9.0).lock(1),
            _ => {}
        }
        l = l.spine(33.0, p, s);
        l = match d {
            0 => l.hall(r(Engineering, 14.0).tall(1)),
            1 => l.void(14.0),
            2 => l.hall(r(Shrine, 10.0)),
            _ => l.hall(r(Hatchery, 10.0)),
        };
        levels.push(l);
    }
    let spec = Spec { name: "UNBLINKING", title: "SILENT GREAT SHIP (UNBLINKING)", blurb: "As big as the sphere. The same bands, the same seams of light, the same eye. Its crew go about their work as though you were expected.", hull: hull.clone(), levels, abandoned: false, crew: 16, seed: 917, flyable: false };
    let built = build(cx, &kit, &spec, at, POI);
    let mut x = Ext::new(&kit, &built);
    bands(&mut x, &kit, &body, &[-30.0, -20.0, 16.0, 28.0], true);
    eye(&mut x, &kit, &body, cy);
    stern(&mut x, &kit, &body, cy, false);
    x.finish(cx, false);
    built
}

/// THE CLOSED EYE: their waystation, three globes in a row, the middle one
/// biggest, its eye shut (a dark face, no lens).
pub fn station(cx: &mut Ctx, at: Transform) -> Built {
    let kit = cx.fa.kit(Race::Silent).clone();
    let cy = 0.0;
    let body = Volume::new(&beads(&[(-80.0, 30.0), (0.0, 48.0), (80.0, 30.0)], 20.0, cy, 0.35, 0.35), 2.0);
    let hull = Hull::new(vec![body.clone()]);
    let mut levels = Vec::new();
    for d in 0..3 {
        let y = -4.8 + d as f32 * 3.2;
        // (Every deck's forward hall has its wall-wide screen on the bow.)
        let mut l = Level::new(&kit, y, -96.0).wmax(12.0).hmax(14.0).bow_win();
        l = l.hall(match d {
            0 => r(Hold, 14.0),
            1 => r(Ops, 14.0),
            _ => r(Lounge, 14.0),
        });
        let (mut p, mut s) = (vec![r(Storage, 12.0), r(Lift, 6.0), r(Quarters, 12.0), r(Airlock, 10.0).lock(-1)], vec![r(Mess, 12.0), r(Lift, 6.0), r(Galley, 12.0), r(Airlock, 10.0).lock(1)]);
        if d > 0 {
            p[3] = r(Cabin, 10.0);
            s[3] = r(Lab, 10.0);
        }
        l = l.spine(40.0, p, s);
        l = l.hall(match d {
            0 => r(Hold, 30.0),
            1 => r(Shrine, 30.0),
            _ => r(Garden, 30.0),
        });
        let (p, s) = (vec![r(Lift, 6.0), r(Quarters, 12.0), r(Medbay, 12.0), r(Storage, 10.0)], vec![r(Lift, 6.0), r(Cabin, 12.0), r(Vault, 12.0), r(Brig, 10.0)]);
        l = l.spine(40.0, p, s);
        l = l.hall(match d {
            0 => r(Engineering, 30.0),
            1 => r(Machine, 30.0),
            _ => r(Hatchery, 30.0),
        });
        levels.push(l);
    }
    let spec = Spec { name: "THE CLOSED EYE", title: "SILENT WAYSTATION (THE CLOSED EYE)", blurb: "Three globes, the middle one vast. Its eye is shut. They let you dock, and open the doors, and watch you walk their halls, and never say why.", hull: hull.clone(), levels, abandoned: false, crew: 16, seed: 918, flyable: false };
    let built = build(cx, &kit, &spec, at, POI);
    let mut x = Ext::new(&kit, &built);
    bands(&mut x, &kit, &body, &[-100.0, -68.0, -25.0, 25.0, 68.0, 100.0], true);
    // The eye, shut: rings round a dark face.
    let (z, rf) = face(&body, false);
    let flat = Quat::from_rotation_x(FRAC_PI_2);
    for f in [0.96f32, 0.7, 0.45] {
        let r = rf * f;
        x.add(Torus::new(r - 0.6, r + 0.6), &kit.hull_dark, Transform::from_xyz(0.0, cy, z).with_rotation(flat));
    }
    stern(&mut x, &kit, &body, cy, false);
    x.finish(cx, false);
    built
}
