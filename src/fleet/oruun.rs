//! The Oruun, whom the Concord calls the Wheelborn: a slow, patient people
//! who have lived under spin for longer than humans have had writing. Their
//! ships are built the way the big orbital is built: long cylindrical
//! spines banded with drums, and on every one of them, however small, a
//! spoked gyre wheel turning about the spine. The wheels are their drive
//! and their field: flywheels storing the ship's power, the gyre field off
//! them turning hits aside. Amber light leaks from the gaps round their
//! rims. Solar wings, radiator fins, dishes, red and white beacons, an
//! amber guide ring round anything you'd fly into.
//!
//! People live in the spines (that's where the windows are); the wheels are
//! machinery, and turn. They're always aft of the docking collars, and far
//! enough aft that nothing docked alongside ever reaches them.

use bevy::prelude::*;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

use super::{
    batch::Batches,
    deco::{along, make_flyable, Ext},
    hull::{k, Hull, Volume},
    kit::Race,
    plan::{build, r, Built, Ctx, Kind::*, Level, Spec},
};
use crate::ship::Thrusters;

const POI: Color = Color::srgb(1.0, 0.78, 0.45);

/// The dark blue of their solar wings.
fn solar_mat(cx: &mut Ctx) -> Handle<StandardMaterial> {
    cx.materials.add(StandardMaterial { base_color: Color::srgb(0.05, 0.07, 0.14), metallic: 0.8, perceptual_roughness: 0.25, ..default() })
}

/// A gyre wheel round the ship's long axis, centred at `at` (on the axis):
/// a rim `r` out, `t` thick, on `n` spokes from a hub collar `hub` out,
/// turning at `rate` rad/s. Amber light in rows round the rim, where the
/// field leaks between its plates.
pub(super) fn gyre(x: &mut Ext, at: Vec3, hub: f32, r: f32, t: f32, n: usize, rate: f32, seed: i32) {
    let kit = x.kit;
    let (mut solid, mut lit) = (Batches::default(), Batches::default());
    // In the wheel's own space its axis is Y.
    let res = ((r * 1.2) as u32).clamp(32, 160);
    solid.add(Torus { minor_radius: t, major_radius: r }.mesh().major_resolution(res as usize).minor_resolution(14).build(), &kit.hull, Transform::default());
    for y in [-t * 0.72, t * 0.72] {
        solid.add(Torus { minor_radius: t * 0.32, major_radius: r }.mesh().major_resolution(res as usize).minor_resolution(8).build(), &kit.hull_dark, Transform::from_xyz(0.0, y, 0.0));
    }
    // The hub collar it turns on.
    solid.add(Torus { minor_radius: t * 0.5, major_radius: hub + t * 0.5 }.mesh().major_resolution(48).minor_resolution(10).build(), &kit.hull_dark, Transform::default());
    // Spokes.
    let (r0, r1) = (hub + t * 0.9, r - t * 0.8);
    for i in 0..n {
        let a = i as f32 / n as f32 * TAU;
        let d = Vec3::new(a.cos(), 0.0, a.sin());
        solid.add(Cylinder::new(t * 0.22, r1 - r0).mesh().resolution(10).build(), &kit.hull_dark, Transform::from_translation(d * (r0 + r1) * 0.5).with_rotation(Quat::from_rotation_arc(Vec3::Y, d)));
        // A strut doubling each spoke, offset along the axis.
        for y in [-t * 0.55, t * 0.55] {
            solid.add(Cylinder::new(t * 0.08, r1 - r0).mesh().resolution(6).build(), &kit.metal, Transform::from_translation(d * (r0 + r1) * 0.5 + Vec3::Y * y).with_rotation(Quat::from_rotation_arc(Vec3::Y, d)));
        }
    }
    // The rim lights.
    let count = ((TAU * r / (t * 1.6)) as i32).clamp(24, 420);
    for i in 0..count {
        for (row, phi) in [-0.55f32, 0.0, 0.55].iter().enumerate() {
            if crate::textures::hash3(seed, i, row as i32, 17) < 0.4 {
                continue;
            }
            let a = i as f32 / count as f32 * TAU;
            let rr = r + phi.cos() * t * 1.01;
            let p = Vec3::new(a.cos() * rr, phi.sin() * t * 1.01, a.sin() * rr);
            let nrm = Vec3::new(a.cos() * phi.cos(), phi.sin(), a.sin() * phi.cos());
            lit.add(Cuboid::new(t * 0.5, t * 0.22, t * 0.1), &kit.window, Transform::from_translation(p).looking_to(nrm, Vec3::Y));
        }
    }
    x.spinners.push((at, along(), rate, solid, lit));
}

/// A solar wing on a truss, out from `root` toward `side` (±1), `panels`
/// panels each `w` wide and `chord` long.
fn solar(x: &mut Ext, mat: &Handle<StandardMaterial>, root: Vec3, side: f32, panels: usize, w: f32, chord: f32) {
    let kit = x.kit;
    let span = panels as f32 * (w + w * 0.04) + w * 0.3;
    x.add(Cuboid::new(span, chord * 0.05, chord * 0.05), &kit.hull_dark, Transform::from_translation(root + Vec3::X * side * span * 0.5));
    for k in 0..panels {
        let c = root + Vec3::X * side * (w * 0.4 + k as f32 * w * 1.04 + w * 0.5);
        x.add(Cuboid::new(w, chord * 0.015, chord), mat, Transform::from_translation(c));
    }
    x.beacons.push((root + Vec3::X * side * (span + w * 0.05), (chord * 0.05).max(0.15), true, 0.0));
}

/// Radiator fins, `n` of them, standing off `at` toward `up`, each `h` tall
/// and `len` long, `gap` apart along Z.
fn radiators(x: &mut Ext, at: Vec3, up: Vec3, n: usize, h: f32, len: f32, gap: f32) {
    let kit = x.kit;
    let rot = Quat::from_rotation_arc(Vec3::Y, up.normalize());
    for i in 0..n {
        let c = at + Vec3::Z * (i as f32 - (n as f32 - 1.0) * 0.5) * gap + up.normalize() * h * 0.5;
        x.add(Cuboid::new(h * 0.012 + 0.08, h, len), &kit.accent, Transform::from_translation(c).with_rotation(rot));
    }
    x.add(Cuboid::new(h * 0.05 + 0.2, h * 0.05 + 0.2, gap * n as f32), &kit.hull_dark, Transform::from_translation(at + up.normalize() * 0.1));
}

/// A dish on a short mast at `at`, looking along `dir`.
fn dish(x: &mut Ext, at: Vec3, dir: Vec3, r: f32) {
    let kit = x.kit;
    let d = dir.normalize();
    x.add(Cylinder::new(r * 0.12, r * 1.2), &kit.hull_dark, Transform::from_translation(at + d * r * 0.6).with_rotation(Quat::from_rotation_arc(Vec3::Y, d)));
    x.add(Sphere::new(r).mesh().uv(20, 10), &kit.hull, Transform::from_translation(at + d * r * 1.3).with_rotation(Quat::from_rotation_arc(Vec3::Y, d)).with_scale(Vec3::new(1.0, 0.22, 1.0)));
}

/// An amber guide ring round a mouth at `at` facing along Z, with red and
/// white beacons round it (`n` of them).
fn guide_ring(x: &mut Ext, at: Vec3, r: f32, n: usize) {
    let kit = x.kit;
    x.glow(Torus { minor_radius: r * 0.02 + 0.05, major_radius: r }.mesh().major_resolution(64).minor_resolution(6).build(), &kit.glow, Transform::from_translation(at).with_rotation(along()));
    for i in 0..n {
        let a = i as f32 / n as f32 * TAU;
        x.beacons.push((at + Vec3::new(a.cos(), a.sin(), 0.0) * r * 1.12, r * 0.035 + 0.06, i % 2 == 0, i as f32 * 0.15));
    }
}

/// Drum bands down a spine: a raised band at each z.
fn drums(x: &mut Ext, body: &Volume, zs: &[f32], w: f32) {
    let (a, b) = (x.kit.hull_dark.clone(), x.kit.accent.clone());
    for (i, z) in zs.iter().enumerate() {
        x.rib(body, *z, w, 1.035, if i % 2 == 0 { &a } else { &b });
    }
}

/// Running lights in a ring round a spine at `z` (fixed: the spine
/// doesn't turn).
fn lamp_ring(x: &mut Ext, body: &Volume, z: f32, n: usize, r: f32) {
    let kit = x.kit;
    for i in 0..n {
        let (p, nrm) = body.surface(z, i as f32 / n as f32 * TAU);
        x.glow(Cuboid::new(r * 2.0, r, r * 4.0), &kit.window, Transform::from_translation(p + nrm * 0.05).looking_to(nrm, Vec3::Z));
    }
}

fn fighter_thr() -> Thrusters {
    Thrusters { main: 26.0, retro: 12.0, lateral: 10.0, vertical: 10.0, max_rate: Vec3::new(1.5, 1.4, 2.6), ang_accel: 3.2 }
}

// ---------------------------------------------------------------- small craft

/// SPOKE picket: one seat in a short spine, a gyre at its tail half again
/// as wide as it is, twin arc horns forward.
pub fn fighter(cx: &mut Ctx, at: Transform) -> Built {
    let kit = cx.fa.kit(Race::Oruun).clone();
    let body = Volume::new(&[k(-7.0, 0.3, 0.3, 1.2), k(-5.6, 1.9, 1.8, 1.2), k(-3.6, 2.75, 2.5, 1.15), k(3.0, 2.75, 2.5, 1.15), k(5.0, 2.0, 1.9, 1.2), k(6.2, 1.0, 1.0, 1.2)], 2.2);
    let hull = Hull::new(vec![body.clone()]);
    let lv = Level::new(&kit, 0.0, -3.6).h(2.3).cw(0.8).hmax(1.75).bow_win().hall(r(Cockpit, 3.0)).hall(r(Airlock, 2.8).lock(1));
    let spec = Spec { name: "SPOKE", title: "ORUUN PICKET SPOKE", blurb: "An Oruun picket. One seat, two arc horns, and a gyre wheel at its tail that never stops turning, even docked.", hull: hull.clone(), levels: vec![lv], abandoned: false, crew: 0, seed: 811, flyable: true };
    let built = build(cx, &kit, &spec, at, POI);
    let mut x = Ext::new(&kit, &built);
    drums(&mut x, &body, &[-3.4, 2.6], 0.3);
    gyre(&mut x, Vec3::new(0.0, 1.2, 4.6), 1.9, 4.4, 0.32, 3, 2.4, 811);
    for s in [-1.0f32, 1.0] {
        // Arc horns: two electrodes out on stubs, glowing at the tips.
        x.add(Cuboid::new(2.2, 0.18, 1.2), &kit.hull_dark, Transform::from_xyz(s * 2.6, 0.6, -1.5));
        x.add(Cylinder::new(0.08, 3.4), &kit.metal, Transform::from_xyz(s * 3.5, 0.6, -3.2).with_rotation(along()));
        x.light(Vec3::new(s * 3.5, 0.6, -4.95), 0.14, &kit.glow);
        x.add(Cuboid::new(0.1, 2.4, 1.6), &kit.accent, Transform::from_xyz(s * 1.0, 3.6, 3.4).with_rotation(Quat::from_rotation_z(-s * 0.25)));
    }
    x.drive(Vec3::new(0.0, 1.2, 6.1), 0.8, 0.5);
    x.beacons.push((Vec3::new(0.0, 3.4, 1.0), 0.12, true, 0.0));
    x.finish(cx, true);
    make_flyable(cx, &built, &hull, "SPOKE", fighter_thr());
    built
}

/// CAPSTAN layer: pilot and minewright, a mine magazine aft you can walk
/// into, two mine drums slung on its flanks, a gyre astern.
pub fn bomber(cx: &mut Ctx, at: Transform) -> Built {
    let kit = cx.fa.kit(Race::Oruun).clone();
    let body = Volume::new(&[k(-9.0, 0.5, 0.5, 1.2), k(-7.5, 2.2, 2.0, 1.2), k(-5.8, 2.9, 2.5, 1.15), k(4.5, 2.9, 2.5, 1.15), k(6.8, 2.2, 2.0, 1.2), k(8.0, 1.0, 1.0, 1.2)], 2.3);
    let hull = Hull::new(vec![body.clone()]);
    let lv = Level::new(&kit, 0.0, -5.8).h(2.4).cw(0.8).bow_win().hall(r(Cockpit, 3.2)).hall(r(Airlock, 2.8).lock(-1)).hall(r(Armory, 4.6));
    let spec = Spec { name: "CAPSTAN", title: "ORUUN MINELAYER CAPSTAN", blurb: "An Oruun minelayer. Two seats, eighteen tether mines, and the patience to wait for something to drift into them.", hull: hull.clone(), levels: vec![lv], abandoned: false, crew: 0, seed: 812, flyable: true };
    let built = build(cx, &kit, &spec, at, POI);
    let mut x = Ext::new(&kit, &built);
    drums(&mut x, &body, &[-5.4, -1.0, 4.0], 0.35);
    for s in [-1.0f32, 1.0] {
        // Mine drums on pylons, their ends banded in rust.
        // (Aft of the lock, so its collar runs out between them.)
        x.add(Cuboid::new(1.6, 0.25, 2.0), &kit.hull_dark, Transform::from_xyz(s * 3.2, 0.5, 3.0));
        x.add(Cylinder::new(1.0, 4.2).mesh().resolution(16).build(), &kit.hull, Transform::from_xyz(s * 4.4, 0.5, 3.0).with_rotation(along()));
        for z in [1.0f32, 5.0] {
            x.add(Cylinder::new(1.06, 0.3).mesh().resolution(16).build(), &kit.accent, Transform::from_xyz(s * 4.4, 0.5, z).with_rotation(along()));
        }
    }
    gyre(&mut x, Vec3::new(0.0, 1.2, 6.6), 2.4, 5.2, 0.36, 4, -1.8, 812);
    x.drive(Vec3::new(0.0, 1.2, 7.9), 0.9, 0.5);
    x.beacons.push((Vec3::new(0.0, 3.8, 0.0), 0.12, true, 0.0));
    x.beacons.push((Vec3::new(0.0, -1.2, 0.0), 0.12, false, 0.5));
    x.finish(cx, true);
    make_flyable(cx, &built, &hull, "CAPSTAN", Thrusters { main: 20.0, retro: 8.0, lateral: 5.0, vertical: 5.0, max_rate: Vec3::new(1.0, 0.9, 1.4), ang_accel: 1.8 });
    built
}

/// BOBBIN tug: two seats, a bunk and a winch locker; a solar wing each side
/// and a gyre aft. What the Wheelborn use to move things that don't want
/// moving.
pub fn runabout(cx: &mut Ctx, at: Transform) -> Built {
    let kit = cx.fa.kit(Race::Oruun).clone();
    let body = Volume::new(&[k(-7.0, 0.8, 0.7, 1.25), k(-6.0, 2.4, 2.2, 1.25), k(-4.8, 2.9, 2.5, 1.2), k(4.0, 2.9, 2.5, 1.2), k(5.4, 2.3, 2.0, 1.25), k(6.2, 1.0, 1.0, 1.25)], 2.6);
    let hull = Hull::new(vec![body.clone()]);
    let lv = Level::new(&kit, 0.0, -4.8).h(2.4).cw(0.8).bow_win().hall(r(Cockpit, 3.0).win()).hall(r(Cabin, 3.6).lock(1).win()).hall(r(Cargo, 2.6));
    let spec = Spec { name: "BOBBIN", title: "ORUUN TUG BOBBIN", blurb: "An Oruun yard tug. Two seats, one bunk, and a winch drum that has towed things a hundred times its mass, slowly.", hull: hull.clone(), levels: vec![lv], abandoned: false, crew: 0, seed: 813, flyable: true };
    let built = build(cx, &kit, &spec, at, POI);
    let mat = solar_mat(cx);
    let mut x = Ext::new(&kit, &built);
    drums(&mut x, &body, &[-4.4, 3.6], 0.3);
    for s in [-1.0f32, 1.0] {
        solar(&mut x, &mat, Vec3::new(s * 2.6, 2.2, 3.2), s, 2, 1.6, 2.2);
    }
    // The winch drum and its grapple, forward of the cockpit, under the chin.
    x.add(Cylinder::new(0.55, 2.4).mesh().resolution(14).build(), &kit.accent, Transform::from_xyz(0.0, -0.9, -5.4).with_rotation(Quat::from_rotation_z(FRAC_PI_2)));
    x.add(Cuboid::new(0.3, 0.3, 1.8), &kit.metal, Transform::from_xyz(0.0, -1.1, -6.8));
    gyre(&mut x, Vec3::new(0.0, 1.25, 5.4), 2.6, 4.6, 0.34, 4, 1.6, 813);
    x.drive(Vec3::new(0.0, 1.25, 6.2), 0.7, 0.4);
    x.beacons.push((Vec3::new(0.0, 3.9, -2.0), 0.12, false, 0.0));
    x.finish(cx, true);
    make_flyable(cx, &built, &hull, "BOBBIN", Thrusters { main: 16.0, retro: 8.0, lateral: 6.0, vertical: 6.0, max_rate: Vec3::new(1.1, 1.0, 1.5), ang_accel: 2.0 });
    built
}

/// TOLLBOAT ferry: a cockpit, a cabin of benches, a galley nook, a cargo
/// locker; a gyre and two solar wings aft, a dish on its back. Flyable.
pub fn ferry(cx: &mut Ctx, at: Transform) -> Built {
    let kit = cx.fa.kit(Race::Oruun).clone();
    let body = Volume::new(&[k(-11.0, 0.6, 0.6, 1.4), k(-9.5, 2.4, 2.2, 1.4), k(-8.0, 3.1, 2.8, 1.4), k(7.0, 3.1, 2.8, 1.4), k(9.0, 2.4, 2.2, 1.4), k(10.5, 1.2, 1.2, 1.4)], 2.2);
    let hull = Hull::new(vec![body.clone()]);
    let lv = Level::new(&kit, 0.0, -8.0).h(2.5).bow_win().hall(r(Cockpit, 3.0).win()).hall(r(Seats, 6.0).lock(1).win()).hall(r(Galley, 3.6).win()).hall(r(Cargo, 3.4));
    let spec = Spec { name: "TOLLBOAT", title: "ORUUN FERRY TOLLBOAT", blurb: "An Oruun ferry. Benches for twelve, a kettle that's always on, and a logbook going back further than the Concord.", hull: hull.clone(), levels: vec![lv], abandoned: false, crew: 0, seed: 801, flyable: true };
    let built = build(cx, &kit, &spec, at, POI);
    let mat = solar_mat(cx);
    let mut x = Ext::new(&kit, &built);
    drums(&mut x, &body, &[-7.6, -1.6, 4.6], 0.35);
    for s in [-1.0f32, 1.0] {
        solar(&mut x, &mat, Vec3::new(s * 2.8, 1.4, 6.8), s, 3, 2.0, 2.6);
    }
    dish(&mut x, Vec3::new(0.0, hull.top_y(0.0, 2.0) - 0.1, 2.0), Vec3::new(0.0, 1.0, -0.4), 1.0);
    gyre(&mut x, Vec3::new(0.0, 1.4, 9.0), 3.0, 6.2, 0.42, 4, -1.4, 801);
    x.drive(Vec3::new(0.0, 1.4, 10.4), 1.0, 0.5);
    guide_ring(&mut x, Vec3::new(0.0, 1.4, -11.1), 1.0, 4);
    x.finish(cx, true);
    make_flyable(cx, &built, &hull, "TOLLBOAT", Thrusters { main: 14.0, retro: 7.0, lateral: 4.5, vertical: 4.5, max_rate: Vec3::new(0.9, 0.8, 1.3), ang_accel: 1.6 });
    built
}

// ---------------------------------------------------------------- big ships

/// LONG ACCOUNT hauler: a two-deck crew drum forward, a hold down a narrow
/// neck with container racks along its outside, engineering in a drum aft,
/// and one great gyre turning round the neck behind the racks.
pub fn hauler(cx: &mut Ctx, at: Transform) -> Built {
    let kit = cx.fa.kit(Race::Oruun).clone();
    let cy = 2.6;
    let body = Volume::new(
        &[k(-58.0, 1.0, 1.0, cy), k(-56.0, 5.0, 5.0, cy), k(-53.0, 8.0, 8.0, cy), k(-26.0, 8.0, 8.0, cy), k(-24.0, 5.6, 5.6, cy), k(30.0, 5.6, 5.6, cy), k(32.0, 8.0, 8.0, cy), k(48.0, 8.0, 8.0, cy), k(51.0, 5.0, 5.0, cy), k(53.0, 2.0, 2.0, cy)],
        2.1,
    );
    let hull = Hull::new(vec![body.clone()]);
    let l0 = Level::new(&kit, 0.0, -52.0)
        .bow_win()
        .hall(r(Mess, 7.0).win())
        .spine(20.0, vec![r(Galley, 5.0), r(Stairs, 9.0), r(Storage, 6.0)], vec![r(Quarters, 5.0).win(), r(Airlock, 6.0).lock(1), r(Medbay, 9.0)])
        .hall(r(Hold, 54.0).tall(1))
        .hall(r(Engineering, 16.0).tall(1));
    let l1 = Level::new(&kit, 3.4, -52.0)
        .bow_win()
        .hall(r(Bridge, 7.0).win())
        .spine(20.0, vec![r(Cabin, 5.0).win(), r(StairsTop, 9.0), r(Ops, 6.0)], vec![r(Quarters, 5.0).win(), r(Airlock, 6.0).lock(1), r(Lab, 9.0).win()])
        .void(54.0)
        .void(16.0);
    let spec = Spec { name: "LONG ACCOUNT", title: "ORUUN HAULER LONG ACCOUNT", blurb: "An Oruun hauler, three hundred years in service and still on her first logbook (it is very large). Crew of eight. They will offer you tea.", hull: hull.clone(), levels: vec![l0, l1], abandoned: false, crew: 6, seed: 802, flyable: false };
    let built = build(cx, &kit, &spec, at, POI);
    let mat = solar_mat(cx);
    let mut x = Ext::new(&kit, &built);
    drums(&mut x, &body, &[-50.0, -40.0, -28.0, 33.0, 46.0], 0.8);
    // Container racks along the neck: open frames, containers in them, no
    // wider than the drums (a ship docked at a collar clears them).
    for s in [-1.0f32, 1.0] {
        for i in 0..4 {
            let zc = -19.0 + i as f32 * 8.0;
            x.boxed(Vec3::new(s * 5.4, -2.6, zc - 3.6).min(Vec3::new(s * 8.0, -2.6, zc - 3.6)), Vec3::new(s * 5.4, -2.3, zc + 3.6).max(Vec3::new(s * 8.0, -2.3, zc + 3.6)), &kit.hull_dark);
            for (j, y) in [-2.3f32, 0.4, 3.1].iter().enumerate() {
                if (i + j) % 4 == 3 {
                    continue;
                }
                let mat = if (i * 3 + j) % 3 == 0 { &kit.accent } else { &kit.hull };
                x.boxed(Vec3::new(s * 5.8, *y, zc - 3.2).min(Vec3::new(s * 7.8, *y, zc - 3.2)), Vec3::new(s * 5.8, y + 2.5, zc + 3.2).max(Vec3::new(s * 7.8, y + 2.5, zc + 3.2)), mat);
            }
        }
        solar(&mut x, &mat, Vec3::new(s * 8.0, cy, 40.0), s, 4, 7.0, 8.0);
    }
    gyre(&mut x, Vec3::new(0.0, cy, 18.0), 6.0, 20.0, 1.2, 6, 0.35, 802);
    radiators(&mut x, Vec3::new(0.0, cy + 7.8, 40.0), Vec3::Y, 3, 7.0, 4.0, 4.0);
    radiators(&mut x, Vec3::new(0.0, cy - 7.8, 40.0), -Vec3::Y, 3, 7.0, 4.0, 4.0);
    dish(&mut x, Vec3::new(0.0, cy + 7.8, -38.0), Vec3::new(0.0, 1.0, -0.5), 2.2);
    lamp_ring(&mut x, &body, -54.0, 12, 0.25);
    guide_ring(&mut x, Vec3::new(0.0, cy, -58.3), 2.2, 8);
    x.drive(Vec3::new(0.0, cy, 53.0), 2.4, 2.4);
    for a in [0.0f32, PI] {
        x.drive(Vec3::new(a.cos() * 4.6, cy, 51.0), 1.2, 1.6);
    }
    x.finish(cx, false);
    built
}

/// STEADY HAND line ship: a three-deck spine banded with drums, a spinal
/// arc emitter in the bow behind an amber ring, collars forward, and two
/// counter-turning gyres astern behind engineering.
pub fn line_ship(cx: &mut Ctx, at: Transform) -> Built {
    let kit = cx.fa.kit(Race::Oruun).clone();
    let cy = 4.6;
    let body = Volume::new(
        &[
            k(-110.0, 1.5, 1.5, cy),
            k(-106.0, 6.0, 6.0, cy),
            k(-100.0, 9.0, 9.0, cy),
            k(-92.0, 10.0, 10.0, cy),
            k(-62.0, 10.0, 10.0, cy),
            k(-60.0, 11.6, 11.6, cy),
            k(-50.0, 11.6, 11.6, cy),
            k(-48.0, 10.0, 10.0, cy),
            k(40.0, 10.0, 10.0, cy),
            k(42.0, 12.0, 12.0, cy),
            k(76.0, 12.0, 12.0, cy),
            k(80.0, 8.0, 8.0, cy),
            k(84.0, 3.0, 3.0, cy),
        ],
        2.0,
    );
    let hull = Hull::new(vec![body.clone()]);
    let deck = |d: usize| {
        let y = d as f32 * 3.4;
        let mut l = Level::new(&kit, y, -98.0).wmax(8.4);
        l = match d {
            0 => l.hall(r(Armory, 10.0)),
            1 => l.bow_win().hall(r(Bridge, 10.0).win()),
            _ => l.hall(r(Ops, 10.0)),
        };
        let (a, b) = match d {
            0 => (vec![r(Storage, 10.0), r(Stairs, 10.0), r(Airlock, 10.0).lock(-1), r(Lift, 10.0)], vec![r(Gunnery, 10.0), r(Cargo, 10.0), r(Airlock, 10.0).lock(1), r(Gunnery, 10.0)]),
            1 => (vec![r(Quarters, 10.0).win(), r(StairsTop, 10.0), r(Quarters, 10.0).win(), r(Lift, 10.0)], vec![r(Quarters, 10.0).win(), r(Quarters, 10.0).win(), r(Lab, 10.0), r(Gunnery, 10.0)]),
            _ => (vec![r(Cabin, 10.0).win(), r(Cabin, 10.0).win(), r(Lounge, 10.0).win(), r(Lift, 10.0)], vec![r(Cabin, 10.0).win(), r(Mess, 10.0).win(), r(Galley, 10.0), r(Storage, 10.0)]),
        };
        l = l.spine(40.0, a, b);
        let (a, b) = match d {
            0 => (vec![r(Barracks, 10.0), r(Medbay, 10.0), r(Cargo, 10.0).lock(-1), r(Lift, 10.0)], vec![r(Barracks, 10.0), r(Brig, 10.0), r(Cargo, 10.0).lock(1), r(Gunnery, 10.0)]),
            1 => (vec![r(Quarters, 10.0).win(), r(Quarters, 10.0).win(), r(Storage, 10.0), r(Lift, 10.0)], vec![r(Quarters, 10.0).win(), r(Medbay, 10.0), r(Armory, 10.0), r(Gunnery, 10.0)]),
            _ => (vec![r(Quarters, 10.0).win(), r(Quarters, 10.0).win(), r(Garden, 10.0).win(), r(Lift, 10.0)], vec![r(Quarters, 10.0).win(), r(Quarters, 10.0).win(), r(Lab, 10.0).win(), r(Storage, 10.0)]),
        };
        l = l.spine(40.0, a, b);
        let (a, b) = match d {
            0 => (vec![r(Storage, 10.0), r(Armory, 10.0), r(Storage, 10.0), r(Lift, 10.0)], vec![r(Gunnery, 10.0), r(Storage, 10.0), r(Cargo, 10.0), r(Gunnery, 10.0)]),
            _ => (vec![r(Storage, 10.0), r(Quarters, 10.0), r(Quarters, 10.0), r(Lift, 10.0)], vec![r(Storage, 10.0), r(Quarters, 10.0), r(Quarters, 10.0), r(Storage, 10.0)]),
        };
        l = l.spine(40.0, a, b);
        if d == 0 { l.hall(r(Engineering, 24.0).tall(2)) } else { l.void(24.0) }
    };
    let spec = Spec { name: "STEADY HAND", title: "ORUUN LINE SHIP STEADY HAND", blurb: "An Oruun ship of the line. Its spinal arc can light up a hull a kilometre off; its crew of sixty have never once been in a hurry.", hull: hull.clone(), levels: vec![deck(0), deck(1), deck(2)], abandoned: false, crew: 14, seed: 803, flyable: false };
    let built = build(cx, &kit, &spec, at, POI);
    let mut x = Ext::new(&kit, &built);
    drums(&mut x, &body, &[-96.0, -84.0, -61.0, -49.0, -20.0, 10.0, 43.0, 75.0], 1.2);
    // The spinal arc: an emitter mouth in the bow, its guide ring and
    // electrodes round it.
    guide_ring(&mut x, Vec3::new(0.0, cy, -110.4), 4.5, 12);
    for i in 0..4 {
        let a = i as f32 / 4.0 * TAU + PI / 4.0;
        let d = Vec3::new(a.cos(), a.sin(), 0.0);
        x.add(Cylinder::new(0.4, 14.0), &kit.metal, Transform::from_translation(Vec3::new(0.0, cy, -112.0) + d * 6.5).with_rotation(along()));
        x.light(Vec3::new(0.0, cy, -119.0) + d * 6.5, 0.6, &kit.glow);
    }
    // (Nothing stands off the flanks forward: ships dock alongside there.)
    radiators(&mut x, Vec3::new(0.0, cy + 10.0, 0.0), Vec3::Y, 6, 10.0, 5.0, 6.0);
    dish(&mut x, Vec3::new(0.0, cy - 9.8, -30.0), Vec3::new(0.0, -1.0, -0.3), 3.0);
    // Two gyres astern, turning against each other.
    gyre(&mut x, Vec3::new(0.0, cy, 50.0), 12.0, 34.0, 1.8, 8, 0.28, 803);
    gyre(&mut x, Vec3::new(0.0, cy, 68.0), 12.0, 30.0, 1.6, 8, -0.32, 804);
    lamp_ring(&mut x, &body, -100.0, 16, 0.35);
    x.drive(Vec3::new(0.0, cy, 83.5), 2.8, 2.8);
    for i in 0..4 {
        let a = i as f32 / 4.0 * TAU;
        x.drive(Vec3::new(a.cos() * 7.0, cy + a.sin() * 7.0, 79.0), 1.8, 2.2);
    }
    x.finish(cx, false);
    built
}

/// SLOW HOMECOMING generation ship: four decks of homes down a spine, a
/// garden hall two decks tall, collars forward, solar wings amidships, and
/// three great gyres turning astern.
pub fn homeship(cx: &mut Ctx, at: Transform) -> Built {
    let kit = cx.fa.kit(Race::Oruun).clone();
    let cy = 6.6;
    let body = Volume::new(
        &[
            k(-200.0, 2.0, 2.0, cy),
            k(-195.0, 8.0, 8.0, cy),
            k(-188.0, 13.0, 13.0, cy),
            k(-180.0, 14.0, 14.0, cy),
            k(-100.0, 14.0, 14.0, cy),
            k(-98.0, 16.4, 16.4, cy),
            k(-86.0, 16.4, 16.4, cy),
            k(-84.0, 14.0, 14.0, cy),
            k(80.0, 14.0, 14.0, cy),
            k(83.0, 16.0, 16.0, cy),
            k(150.0, 16.0, 16.0, cy),
            k(156.0, 10.0, 10.0, cy),
            k(160.0, 4.0, 4.0, cy),
        ],
        2.0,
    );
    let hull = Hull::new(vec![body.clone()]);
    let mut levels = Vec::new();
    for d in 0..4 {
        let y = d as f32 * 3.4;
        let mut l = Level::new(&kit, y, -186.0).wmax(11.0).hmax(12.0);
        l = l.hall(match d {
            0 => r(Ops, 12.0).win(),
            1 => r(Bridge, 12.0).win(),
            2 => r(Lounge, 12.0).win(),
            _ => r(Lab, 12.0).win(),
        });
        if d == 1 {
            l = l.bow_win();
        }
        let homes = |n: usize| (0..n).map(|i| if i % 3 == 1 { r(Cabin, 10.0).win() } else { r(Quarters, 10.0).win() }).collect::<Vec<_>>();
        let (mut p, mut s) = (homes(6), homes(6));
        p[5] = r(Lift, 10.0);
        s[5] = r(Lift, 10.0);
        match d {
            0 => {
                p[1] = r(Stairs, 10.0);
                p[2] = r(Airlock, 10.0).lock(-1);
                s[2] = r(Airlock, 10.0).lock(1);
                s[3] = r(Medbay, 10.0);
            }
            1 => {
                p[1] = r(StairsTop, 10.0);
                p[3] = r(Mess, 10.0).win();
                s[3] = r(Galley, 10.0);
            }
            2 => s[0] = r(Lab, 10.0).win(),
            _ => {}
        }
        l = l.spine(60.0, p, s);
        l = if d == 0 { l.hall(r(Garden, 40.0).tall(1).win()) } else if d == 1 { l.void(40.0) } else { l.hall(r(Lounge, 40.0).win()) };
        let (mut p, mut s) = (homes(6), homes(6));
        p[0] = r(Lift, 10.0);
        s[0] = r(Lift, 10.0);
        if d == 0 {
            p[1] = r(Cargo, 10.0).lock(-1);
            s[1] = r(Cargo, 10.0).lock(1);
            p[4] = r(Storage, 10.0);
            s[4] = r(Storage, 10.0);
        }
        if d == 3 {
            s[2] = r(Garden, 10.0).win();
        }
        l = l.spine(60.0, p, s);
        l = if d == 0 { l.hall(r(Engineering, 30.0).tall(3)) } else { l.void(30.0) };
        levels.push(l);
    }
    let spec = Spec { name: "SLOW HOMECOMING", title: "ORUUN HOMESHIP SLOW HOMECOMING", blurb: "Four thousand Oruun live aboard, in the spine, in homes with their names on the doors. The ship set out for somewhere eleven generations ago. They are in no hurry to arrive.", hull: hull.clone(), levels, abandoned: false, crew: 24, seed: 804, flyable: false };
    let built = build(cx, &kit, &spec, at, POI);
    let mat = solar_mat(cx);
    let mut x = Ext::new(&kit, &built);
    drums(&mut x, &body, &[-184.0, -160.0, -130.0, -99.0, -85.0, -40.0, 0.0, 40.0, 82.0, 149.0], 1.6);
    guide_ring(&mut x, Vec3::new(0.0, cy, -200.5), 3.2, 12);
    lamp_ring(&mut x, &body, -190.0, 20, 0.4);
    // Solar wings amidships, far out on trusses.
    for s in [-1.0f32, 1.0] {
        solar(&mut x, &mat, Vec3::new(s * 13.8, cy, 20.0), s, 6, 18.0, 22.0);
        solar(&mut x, &mat, Vec3::new(s * 13.8, cy, 50.0), s, 5, 18.0, 22.0);
    }
    radiators(&mut x, Vec3::new(0.0, cy + 16.0, 116.0), Vec3::Y, 5, 22.0, 9.0, 12.0);
    radiators(&mut x, Vec3::new(0.0, cy - 16.0, 116.0), -Vec3::Y, 5, 22.0, 9.0, 12.0);
    dish(&mut x, Vec3::new(0.0, cy + 13.8, -60.0), Vec3::new(0.0, 1.0, -0.3), 5.0);
    dish(&mut x, Vec3::new(-11.0, cy - 9.0, -20.0), Vec3::new(-1.0, -1.0, 0.0), 3.5);
    // Three gyres astern.
    for (i, z) in [96.0f32, 118.0, 140.0].iter().enumerate() {
        let r = [70.0, 62.0, 54.0][i];
        gyre(&mut x, Vec3::new(0.0, cy, *z), 16.0, r, 3.2, 10, if i % 2 == 0 { 0.12 } else { -0.14 }, 805 + i as i32);
    }
    x.drive(Vec3::new(0.0, cy, 159.0), 4.0, 4.0);
    for i in 0..6 {
        let a = i as f32 / 6.0 * TAU;
        x.drive(Vec3::new(a.cos() * 9.0, cy + a.sin() * 9.0, 154.0), 2.4, 3.0);
    }
    x.finish(cx, false);
    built
}

/// THE HUB AT RESTING: an Oruun waystation, built like the orbital and by
/// the same patient hands. A spine of three decks (the wardroom, the
/// trading floor, the tea house, the log hall), collars along its forward
/// half, a hangar ring at its nose, and two great wheels turning astern
/// under its solar wings.
pub fn station(cx: &mut Ctx, at: Transform) -> Built {
    let kit = cx.fa.kit(Race::Oruun).clone();
    let cy = 5.0;
    let body = Volume::new(
        &[
            k(-150.0, 3.0, 3.0, cy),
            k(-146.0, 12.0, 12.0, cy),
            k(-140.0, 15.0, 15.0, cy),
            k(-40.0, 15.0, 15.0, cy),
            k(-37.0, 18.0, 18.0, cy),
            k(-25.0, 18.0, 18.0, cy),
            k(-22.0, 15.0, 15.0, cy),
            k(140.0, 15.0, 15.0, cy),
            k(145.0, 8.0, 8.0, cy),
            k(148.0, 3.0, 3.0, cy),
        ],
        2.0,
    );
    let hull = Hull::new(vec![body.clone()]);
    let mut levels = Vec::new();
    for d in 0..3 {
        let y = d as f32 * 3.4;
        let mut l = Level::new(&kit, y, -138.0).wmax(12.0).hmax(13.0);
        l = l.hall(match d {
            0 => r(Cargo, 12.0),
            1 => r(Ops, 12.0).win(),
            _ => r(Lounge, 12.0).win(),
        });
        let (mut p, mut s) = (vec![r(Storage, 12.0), r(Airlock, 12.0).lock(-1), r(Quarters, 12.0).win(), r(Lift, 12.0)], vec![r(Mess, 12.0).win(), r(Airlock, 12.0).lock(1), r(Galley, 12.0), r(Lift, 12.0)]);
        if d == 0 {
            p[0] = r(Stairs, 12.0);
        } else {
            p[1] = r(Quarters, 12.0).win();
            s[1] = r(Cabin, 12.0).win();
            if d == 1 {
                p[0] = r(StairsTop, 12.0);
            }
        }
        l = l.spine(48.0, p, s);
        l = match d {
            0 => l.hall(r(Hold, 30.0).tall(1)),
            1 => l.void(30.0),
            _ => l.hall(r(Garden, 30.0).win()),
        };
        let (mut p, mut s) = (vec![r(Lift, 12.0), r(Cargo, 12.0).lock(-1), r(Medbay, 12.0), r(Storage, 12.0)], vec![r(Lift, 12.0), r(Cargo, 12.0).lock(1), r(Armory, 12.0), r(Brig, 12.0)]);
        if d > 0 {
            p[1] = r(Cabin, 12.0).win();
            s[1] = r(Lab, 12.0).win();
        }
        l = l.spine(48.0, p, s);
        l = if d == 0 { l.hall(r(Engineering, 30.0).tall(2)) } else { l.void(30.0) };
        levels.push(l);
    }
    let spec = Spec { name: "THE HUB AT RESTING", title: "ORUUN WAYSTATION THE HUB AT RESTING", blurb: "An Oruun waystation. Trade, tea, and a log hall where every ship that has ever called here is written down, by hand, with what it carried.", hull: hull.clone(), levels, abandoned: false, crew: 18, seed: 806, flyable: false };
    let built = build(cx, &kit, &spec, at, POI);
    let mat = solar_mat(cx);
    let mut x = Ext::new(&kit, &built);
    drums(&mut x, &body, &[-144.0, -120.0, -90.0, -38.0, -24.0, 20.0, 60.0, 139.0], 2.0);
    // The hangar ring at its nose, like the orbital's.
    guide_ring(&mut x, Vec3::new(0.0, cy, -150.5), 9.0, 16);
    lamp_ring(&mut x, &body, -142.0, 24, 0.45);
    for s in [-1.0f32, 1.0] {
        solar(&mut x, &mat, Vec3::new(s * 14.8, cy, 120.0), s, 5, 30.0, 26.0);
    }
    radiators(&mut x, Vec3::new(0.0, cy + 15.0, 30.0), Vec3::Y, 5, 26.0, 8.0, 10.0);
    dish(&mut x, Vec3::new(0.0, cy + 14.8, -80.0), Vec3::new(0.0, 1.0, -0.2), 7.0);
    dish(&mut x, Vec3::new(10.0, cy - 11.0, 0.0), Vec3::new(1.0, -1.0, 0.0), 5.0);
    gyre(&mut x, Vec3::new(0.0, cy, 72.0), 15.6, 120.0, 6.0, 8, 0.05, 806);
    gyre(&mut x, Vec3::new(0.0, cy, 100.0), 15.6, 90.0, 5.0, 8, -0.06, 807);
    // A lattice mast with its beacon.
    x.add(Cylinder::new(0.6, 28.0), &kit.hull_dark, Transform::from_xyz(0.0, cy + 27.0, 130.0));
    for k in 0..5 {
        x.add(Cuboid::new(3.0, 0.3, 0.3), &kit.metal, Transform::from_xyz(0.0, cy + 16.0 + k as f32 * 5.5, 130.0));
    }
    x.beacons.push((Vec3::new(0.0, cy + 41.0, 136.0), 1.0, true, 0.0));
    x.finish(cx, false);
    built
}
