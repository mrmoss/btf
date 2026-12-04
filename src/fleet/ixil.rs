//! Ixil ships: grown, not built, but grown hard. Each is an insect's body
//! in lacquered carapace: overlapping plates down its back with green light
//! in the seams, wing-cases closed over its shoulders, a jointed pair of
//! mandibles at the bow, a cluster of compound-eye lenses over the bridge,
//! and on the big ones, legs folded tight under the belly. Inside: arched
//! passages like a throat, nodes instead of consoles, and the cocoon walls,
//! where they keep the people they take.

use bevy::prelude::*;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

use super::{
    deco::{make_flyable, Ext},
    hull::{k, Hull, Volume},
    kit::Race,
    plan::{build, r, Built, Ctx, Kind::*, Level, Spec},
};

const POI: Color = Color::srgb(0.5, 0.95, 0.45);
const DECK: f32 = 4.0;

/// The same mesh, seen from both sides (a shell, a wing-case).
fn two_sided(mut m: Mesh) -> Mesh {
    use bevy::mesh::Indices;
    let flipped: Option<Vec<u32>> = m.indices().map(|ix| {
        let v: Vec<u32> = ix.iter().map(|i| i as u32).collect();
        let mut out = v.clone();
        for t in v.chunks(3) {
            out.extend([t[0], t[2], t[1]]);
        }
        out
    });
    if let Some(ix) = flipped {
        m.insert_indices(Indices::U32(ix));
    }
    m
}

/// A hard, angular limb segment from `a` to `b`: a six-sided taper from
/// `r0` to `r1`, squashed flat to `flat` (a blade, a leg joint).
pub(super) fn limb(x: &mut Ext, a: Vec3, b: Vec3, r0: f32, r1: f32, flat: f32, mat: &Handle<StandardMaterial>) {
    let d = (b - a).normalize_or(Vec3::NEG_Z);
    let side = d.cross(Vec3::Y).normalize_or(Vec3::X);
    let up = side.cross(d).normalize_or(Vec3::Z);
    let rot = Quat::from_mat3(&Mat3::from_cols(side, d, -up));
    let m = ConicalFrustum { radius_bottom: r0, radius_top: r1, height: (b - a).length() }.mesh().resolution(6).build();
    x.add(m, mat, Transform::from_translation((a + b) * 0.5).with_rotation(rot).with_scale(Vec3::new(1.0, 1.0, flat)));
}

/// Carapace plates down the back, `pitch` long, from z0 to z1: each plate
/// a raised shell with a heavy lip at its trailing edge, a hairline of
/// green light in the seam behind it.
pub(super) fn carapace(x: &mut Ext, v: &Volume, z0: f32, z1: f32, pitch: f32) {
    let (shell, lip, glow) = (x.kit.hull.clone(), x.kit.accent.clone(), x.kit.glow.clone());
    let arc = (-0.45, PI + 0.45);
    let mut z = z0;
    while z + pitch * 0.5 < z1 {
        let e = (z + pitch).min(z1);
        x.band(v, z, e - pitch * 0.06, arc.0, arc.1, 1.025, &shell, false);
        x.band(v, e - pitch * 0.2, e - pitch * 0.06, arc.0, arc.1, 1.055, &lip, false);
        x.band(v, e - pitch * 0.06, e - pitch * 0.02, arc.0 + 0.1, arc.1 - 0.1, 1.012, &glow, true);
        z = e;
    }
}

/// Wing-cases closed over the shoulders from z0 to z1: two hard shells
/// standing off the hull, parted down the spine by a seam of light.
pub(super) fn elytra(x: &mut Ext, v: &Volume, z0: f32, z1: f32, grow: f32) {
    let (case, glow, dark) = (x.kit.accent.clone(), x.kit.glow.clone(), x.kit.hull_dark.clone());
    for (a0, a1) in [(0.5f32, FRAC_PI_2 - 0.05), (FRAC_PI_2 + 0.05, PI - 0.5)] {
        x.add(two_sided(v.band(z0, z1, (a0, a1), grow, 10)), &case, Transform::default());
        // The heavy rim along its lower edge.
        let lo = if a0 < 1.0 { (a0, a0 + 0.06) } else { (a1 - 0.06, a1) };
        x.add(two_sided(v.band(z0, z1, lo, grow + 0.015, 2)), &dark, Transform::default());
    }
    x.band(v, z0, z1, FRAC_PI_2 - 0.04, FRAC_PI_2 + 0.04, 1.03, &glow, true);
}

/// Mandibles at the bow: a pair of heavy jaw housings from `root` (± x),
/// closed and blunt, lying along the hull with a seam of light between
/// the lips. (No blades: nothing sharp stands off an Ixil hull.)
pub(super) fn mandibles(x: &mut Ext, root: Vec3, len: f32, w: f32) {
    let dark = x.kit.hull_dark.clone();
    let shell = x.kit.accent.clone();
    let glow = x.kit.glow.clone();
    for s in [-1.0f32, 1.0] {
        let a = Vec3::new(s * root.x.abs(), root.y, root.z);
        // The socket, then the closed jaw: a long rounded shell tucked in
        // along the cheek, its front end round, not pointed.
        let jaw = a + Vec3::new(s * w * 0.2, -w * 0.3, len * 0.12);
        x.add(Sphere::new(w * 1.4).mesh().ico(2).unwrap(), &dark, Transform::from_translation(a).with_scale(Vec3::new(1.0, 0.75, 1.2)));
        x.add(Capsule3d::new(w * 1.1, len * 0.3).mesh().build(), &shell, Transform::from_translation(jaw).with_rotation(super::deco::along()).with_scale(Vec3::new(1.0, 0.7, 1.0)));
        x.glow(Cuboid::new(w * 0.12, w * 0.12, len * 0.34), &glow, Transform::from_translation(jaw + Vec3::new(-s * w * 0.9, -w * 0.1, 0.0)));
    }
}

/// A compound eye: a dark dome at `at` facing `n`, `r` across, studded
/// with glowing lenses.
pub(super) fn compound_eye(x: &mut Ext, at: Vec3, n: Vec3, r: f32) {
    let (dark, lens) = (x.kit.hull_dark.clone(), x.kit.window.clone());
    let n = n.normalize_or(Vec3::NEG_Z);
    let rot = Quat::from_rotation_arc(Vec3::Y, n);
    x.add(Sphere::new(r).mesh().uv(16, 10), &dark, Transform::from_translation(at).with_rotation(rot).with_scale(Vec3::new(1.0, 0.55, 1.0)));
    let count = 19;
    for i in 0..count {
        // A Fibonacci cap of lenses.
        let f = (i as f32 + 0.5) / count as f32;
        let th = (f * 0.62).acos().min(1.15);
        let ph = i as f32 * 2.39996;
        let local = Vec3::new(th.sin() * ph.cos(), th.cos() * 0.55, th.sin() * ph.sin());
        let p = at + rot * (local * r * 1.01);
        let nn = rot * Vec3::new(local.x, local.y / 0.55, local.z).normalize();
        x.glow(Sphere::new(r * 0.2).mesh().ico(1).unwrap(), &lens, Transform::from_translation(p).with_rotation(Quat::from_rotation_arc(Vec3::Y, nn)).with_scale(Vec3::new(1.0, 0.35, 1.0)));
    }
}

/// A low armoured crest down the spine: overlapping plates raked aft, `h`
/// tall at most, tallest amidships.
pub(super) fn crest(x: &mut Ext, v: &Volume, z0: f32, z1: f32, n: usize, h: f32) {
    let plate = x.kit.accent.clone();
    let pitch = (z1 - z0) / n as f32;
    let r = v.at((z0 + z1) * 0.5).map_or(1.0, |k| k.rx.max(1.0));
    let grow = 1.0 + (h / r).min(0.12) * 0.5;
    for i in 0..n {
        let z = z0 + i as f32 * pitch;
        x.band(v, z + pitch * 0.05, z + pitch * 0.9, FRAC_PI_2 - 0.18, FRAC_PI_2 + 0.18, grow, &plate, false);
    }
}

/// Legs folded tight under the belly: `n` pairs of jointed struts from z0
/// to z1, each `len` long.
pub(super) fn legs(x: &mut Ext, v: &Volume, z0: f32, z1: f32, n: usize, len: f32, w: f32) {
    // Folded flat into the belly: a pair of armoured leg-plates each,
    // flush with the hull.
    let dark = x.kit.hull_dark.clone();
    let half = (len * 0.18).min((z1 - z0) / (n.max(2) as f32 * 2.0));
    let _ = w;
    for i in 0..n {
        let z = z0 + (z1 - z0) * i as f32 / (n.max(2) - 1) as f32;
        for (a0, a1) in [(-1.1f32, -0.55f32), (PI + 0.55, PI + 1.1)] {
            x.band(v, z - half, z + half, a0, a1, 1.03, &dark, false);
        }
    }
}

/// Drive vents: a ring of glowing slits round the tail.
pub(super) fn vents(x: &mut Ext, at: Vec3, r: f32, n: usize) {
    for i in 0..n {
        let a = i as f32 / n as f32 * TAU;
        x.nozzle(at + Vec3::new(a.cos(), a.sin(), 0.0) * r, r * 0.35);
    }
}

/// DART needle skiff: a black dart under one pair of wing-cases, mandibles
/// forward. Flyable.
pub fn needle(cx: &mut Ctx, at: Transform) -> Built {
    let kit = cx.fa.kit(Race::Ixil).clone();
    let body = Volume::new(&[k(-10.0, 0.4, 0.4, 1.5), k(-7.0, 2.4, 2.2, 1.4), k(-3.0, 3.2, 2.8, 1.4), k(3.0, 3.4, 2.8, 1.4), k(7.0, 2.6, 2.4, 1.4), k(10.0, 0.6, 0.6, 1.6)], 2.4);
    let hull = Hull::new(vec![body.clone()]);
    let lv = Level::new(&kit, 0.0, -5.5).h(2.6).cw(0.9).bow_win().hall(r(Cockpit, 2.8)).hall(r(Cocoons, 6.0).lock(1)).hall(r(Storage, 2.7));
    let spec = Spec { name: "DART", title: "IXIL SKIFF", blurb: "An Ixil culling skiff. Room for one pilot, and twelve cocoons behind them.", hull: hull.clone(), levels: vec![lv], abandoned: false, crew: 0, seed: 401, flyable: true };
    let built = build(cx, &kit, &spec, at, POI);
    let mut x = Ext::new(&kit, &built);
    carapace(&mut x, &body, 3.0, 9.5, 1.6);
    elytra(&mut x, &body, -4.0, 8.0, 1.14);
    mandibles(&mut x, Vec3::new(1.6, 0.6, -7.5), 6.0, 0.35);
    compound_eye(&mut x, Vec3::new(0.0, 2.6, -6.4), Vec3::new(0.0, 1.0, -1.0), 0.9);
    vents(&mut x, Vec3::new(0.0, 1.5, 10.0), 0.5, 3);
    x.finish(cx, true);
    make_flyable(cx, &built, &hull, "IXIL SKIFF", crate::ship::Thrusters { main: 19.0, retro: 8.0, lateral: 6.0, vertical: 6.0, max_rate: Vec3::new(1.2, 1.1, 1.6), ang_accel: 2.4 });
    built
}

/// BROOD BARGE: a heavy-bodied carrier, its back one long sequence of
/// plates over the cocoon halls, a hatchery in its belly, legs folded.
pub fn brood(cx: &mut Ctx, at: Transform) -> Built {
    let kit = cx.fa.kit(Race::Ixil).clone();
    let body = Volume::new(&[k(-48.0, 1.0, 1.0, 4.2), k(-44.0, 5.0, 4.4, 4.2), k(-34.0, 9.0, 7.0, 4.4), k(-12.0, 12.0, 8.5, 4.6), k(14.0, 11.0, 8.0, 4.6), k(32.0, 7.0, 5.6, 4.4), k(44.0, 2.0, 2.0, 4.2)], 2.0);
    let hull = Hull::new(vec![body.clone()]);
    let l0 = Level::new(&kit, 0.0, -38.0)
        .wmax(8.0)
        .hall(r(Ops, 8.0))
        .spine(16.0, vec![r(Stairs, 9.0), r(Storage, 7.0).lock(-1)], vec![r(Airlock, 8.0).lock(1), r(Cargo, 8.0)])
        .hall(r(Hatchery, 26.0).tall(1))
        .spine(14.0, vec![r(Cocoons, 7.0), r(Cocoons, 7.0)], vec![r(Cocoons, 7.0), r(Lift, 7.0)])
        .hall(r(Engineering, 10.0));
    let l1 = Level::new(&kit, DECK, -38.0)
        .wmax(8.0)
        .bow_win()
        .hall(r(Bridge, 8.0))
        .spine(16.0, vec![r(StairsTop, 9.0), r(Quarters, 7.0)], vec![r(Cocoons, 16.0)])
        .void(26.0)
        .spine(14.0, vec![r(Cocoons, 7.0), r(Cocoons, 7.0)], vec![r(Cocoons, 7.0), r(Lift, 7.0)]);
    let spec = Spec { name: "BROOD BARGE", title: "IXIL BROOD BARGE", blurb: "It carries their young, and food for their young. Your scanner counts heartbeats in the walls: hundreds.", hull: hull.clone(), levels: vec![l0, l1], abandoned: false, crew: 7, seed: 402, flyable: false };
    let built = build(cx, &kit, &spec, at, POI);
    let mut x = Ext::new(&kit, &built);
    carapace(&mut x, &body, -36.0, 42.0, 6.0);
    crest(&mut x, &body, -30.0, 30.0, 8, 1.6);
    mandibles(&mut x, Vec3::new(3.2, 2.0, -45.0), 16.0, 0.8);
    compound_eye(&mut x, Vec3::new(0.0, 8.6, -40.0), Vec3::new(0.0, 1.0, -0.8), 2.2);
    legs(&mut x, &body, -24.0, 24.0, 3, 8.0, 0.6);
    vents(&mut x, Vec3::new(0.0, 4.2, 44.1), 1.1, 3);
    x.finish(cx, false);
    built
}

/// REAVER cruiser: a long predator's body behind great mandibles, wing-cases
/// over its shoulders, an armoured crest, legs folded beneath; three decks
/// of crew and cocoon halls.
pub fn reaver(cx: &mut Ctx, at: Transform) -> Built {
    let kit = cx.fa.kit(Race::Ixil).clone();
    let body = Volume::new(&[k(-80.0, 1.5, 1.5, 6.0), k(-72.0, 6.0, 5.0, 6.0), k(-56.0, 10.0, 8.6, 6.0), k(-20.0, 12.0, 9.4, 6.2), k(30.0, 11.0, 9.0, 6.2), k(56.0, 8.0, 7.0, 6.0), k(76.0, 2.5, 2.5, 6.0)], 2.0);
    let hull = Hull::new(vec![body.clone()]);
    let deck = |i: usize| {
        let mut l = Level::new(&kit, i as f32 * DECK, -60.0).wmax(8.0).hmax(9.0).bow_win();
        l = match i {
            0 => l.hall(r(Armory, 10.0)),
            1 => l.hall(r(Bridge, 10.0)),
            _ => l.hall(r(Ops, 10.0)),
        };
        l = match i {
            0 => l.spine(30.0, vec![r(Quarters, 10.0), r(Stairs, 10.0), r(Lift, 10.0)], vec![r(Gunnery, 10.0), r(Airlock, 10.0).lock(1), r(Gunnery, 10.0)]),
            1 => l.spine(30.0, vec![r(Quarters, 10.0), r(StairsTop, 10.0), r(Lift, 10.0)], vec![r(Quarters, 10.0), r(Lab, 10.0), r(Medbay, 10.0)]),
            _ => l.spine(30.0, vec![r(Quarters, 10.0), r(Quarters, 10.0), r(Lift, 10.0)], vec![r(Cocoons, 10.0), r(Cocoons, 10.0), r(Cocoons, 10.0)]),
        };
        l = match i {
            0 => l.hall(r(Throne, 22.0).tall(2)),
            _ => l.void(22.0),
        };
        l = match i {
            0 => l.spine(30.0, vec![r(Cocoons, 10.0), r(Airlock, 10.0).lock(-1), r(Lift, 10.0)], vec![r(Gunnery, 10.0), r(Cargo, 10.0).lock(1), r(Gunnery, 10.0)]),
            1 => l.spine(30.0, vec![r(Cocoons, 10.0), r(Cocoons, 10.0), r(Lift, 10.0)], vec![r(Cocoons, 10.0), r(Hatchery, 20.0)]),
            _ => l.spine(30.0, vec![r(Storage, 10.0), r(Storage, 10.0), r(Lift, 10.0)], vec![r(Cocoons, 30.0)]),
        };
        if i < 2 {
            l = if i == 0 { l.hall(r(Engineering, 16.0).tall(1)) } else { l.void(16.0) };
        }
        l
    };
    let spec = Spec { name: "REAVER", title: "IXIL REAVER", blurb: "An Ixil cruiser, hunting. Its claws are not decorative. Its cocoon halls are full.", hull: hull.clone(), levels: vec![deck(0), deck(1), deck(2)], abandoned: false, crew: 12, seed: 403, flyable: false };
    let built = build(cx, &kit, &spec, at, POI);
    let mut x = Ext::new(&kit, &built);
    // Each gun room's weapon: a glowing barbed node on the flank outside it.
    for g in built.rooms_of(Gunnery) {
        let c = g.center();
        let w = hull.skin_x(c.z, 1.5);
        let p = Vec3::new(g.side * (w + 0.4), 1.5, c.z);
        // A maw: two hard lips parted on a green glow.
        for o in [-1.0f32, 1.0] {
            limb(&mut x, p + Vec3::new(0.0, o * 0.5, 1.0), p + Vec3::new(g.side * 0.6, o * 0.25, -1.6), 0.9, 0.75, 0.4, &kit.hull_dark);
        }
        x.light(p + Vec3::new(g.side * 0.2, 0.0, -0.6), 0.45, &kit.glow);
    }
    carapace(&mut x, &body, -10.0, 72.0, 8.0);
    elytra(&mut x, &body, -52.0, 30.0, 1.16);
    crest(&mut x, &body, 30.0, 66.0, 6, 3.0);
    mandibles(&mut x, Vec3::new(5.0, 3.6, -70.0), 34.0, 1.6);
    compound_eye(&mut x, Vec3::new(0.0, 13.4, -60.0), Vec3::new(0.0, 1.0, -0.7), 3.2);
    legs(&mut x, &body, -36.0, 36.0, 3, 14.0, 0.9);
    vents(&mut x, Vec3::new(0.0, 6.0, 76.2), 1.8, 3);
    x.finish(cx, false);
    built
}

/// HIVE SHIP: the queen's ship. Two hundred and sixty metres of carapace,
/// a crown of plates over her throne room (four decks tall at the heart),
/// cocoon halls all round it; great wing-cases, mandibles, eyes, legs.
pub fn hive(cx: &mut Ctx, at: Transform) -> Built {
    let kit = cx.fa.kit(Race::Ixil).clone();
    let body = Volume::new(&[k(-130.0, 2.0, 2.0, 9.0), k(-120.0, 12.0, 9.0, 8.6), k(-96.0, 24.0, 16.0, 8.4), k(-40.0, 32.0, 18.0, 8.6), k(30.0, 32.0, 18.0, 8.6), k(80.0, 22.0, 14.0, 8.4), k(116.0, 8.0, 6.0, 8.6), k(128.0, 2.0, 2.0, 8.8)], 2.0);
    let hull = Hull::new(vec![body.clone()]);
    let mut levels = Vec::new();
    for d in 0..4 {
        let y = d as f32 * DECK;
        let mut l = Level::new(&kit, y, -100.0).wmax(14.0).hmax(18.0).bow_win();
        l = l.hall(match d {
            0 => r(Hatchery, 14.0),
            1 => r(Ops, 14.0),
            2 => r(Bridge, 14.0),
            _ => r(Lab, 14.0),
        });
        let coc = |n: usize| (0..n).map(|i| if i % 3 == 2 { r(Quarters, 8.0) } else { r(Cocoons, 8.0) }).collect::<Vec<_>>();
        let (mut p, mut s) = (coc(6), coc(6));
        p[5] = r(Lift, 8.0);
        s[5] = r(Lift, 8.0);
        if d == 0 {
            p[1] = r(Stairs, 8.0);
        } else if d == 1 {
            p[1] = r(StairsTop, 8.0);
            s[2] = r(Airlock, 8.0).lock(1);
            p[3] = r(Airlock, 8.0).lock(-1);
        }
        l = l.spine(48.0, p, s);
        l = if d == 0 { l.hall(r(Throne, 40.0).tall(3)) } else { l.void(40.0) };
        let (mut p, mut s) = (coc(6), coc(6));
        p[0] = r(Lift, 8.0);
        s[0] = r(Lift, 8.0);
        if d == 2 {
            s[3] = r(Medbay, 8.0);
        }
        if d == 1 {
            p[3] = r(Airlock, 8.0).lock(-1);
            s[3] = r(Airlock, 8.0).lock(1);
        }
        l = l.spine(48.0, p, s);
        l = match d {
            0 => l.hall(r(Engineering, 24.0).tall(1)),
            1 => l.void(24.0),
            _ => l.hall(r(Hatchery, 24.0)),
        };
        levels.push(l);
    }
    let spec = Spec { name: "HIVE SHIP", title: "IXIL HIVE SHIP", blurb: "The queen's own ship. Every wall is alive and every one of them is listening. She is aboard.", hull: hull.clone(), levels, abandoned: false, crew: 20, seed: 404, flyable: false };
    let built = build(cx, &kit, &spec, at, POI);
    let mut x = Ext::new(&kit, &built);
    carapace(&mut x, &body, -100.0, 126.0, 12.0);
    elytra(&mut x, &body, -70.0, 90.0, 1.14);
    // The crown over the throne room: a ring of broad plates raised round
    // a lens the size of a room.
    for i in 0..10 {
        let a = i as f32 / 10.0 * TAU;
        let c = Vec3::new(0.0, hull.top_y(0.0, -10.0) + 2.0, -10.0);
        let d = Vec3::new(a.cos(), 0.0, a.sin());
        x.add(Sphere::new(5.0).mesh().uv(12, 8), &kit.accent, Transform::from_translation(c + d * 10.0 + Vec3::Y * 0.5).with_rotation(Quat::from_rotation_y(-a)).with_scale(Vec3::new(1.4, 0.35, 0.8)));
    }
    compound_eye(&mut x, Vec3::new(0.0, hull.top_y(0.0, -10.0) + 1.0, -10.0), Vec3::Y, 7.0);
    mandibles(&mut x, Vec3::new(9.0, 4.0, -124.0), 50.0, 2.6);
    compound_eye(&mut x, Vec3::new(-7.0, 20.0, -106.0), Vec3::new(-0.6, 1.0, -1.0), 3.6);
    compound_eye(&mut x, Vec3::new(7.0, 20.0, -106.0), Vec3::new(0.6, 1.0, -1.0), 3.6);
    legs(&mut x, &body, -60.0, 60.0, 4, 26.0, 1.6);
    vents(&mut x, Vec3::new(0.0, 8.8, 128.0), 4.0, 6);
    x.finish(cx, false);
    built
}
