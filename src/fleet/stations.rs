//! Stations and outposts, one for each race and one the Ancients left.
//! Built the same way as the ships (decks inside the hull you see), with
//! docking collars on several sides so more than one ship can call.

use bevy::prelude::*;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

use super::{
    ancient::{gate, glass_lens, glyphs, halo, iris, terraces},
    deco::{along, Ext},
    hull::{k, Hull, Volume},
    ixil::{carapace, compound_eye, elytra, legs, mandibles},
    kit::Race,
    plan::{build, r, Built, Ctx, Kind::*, Level, Spec},
    vorr::{furnace, plates, turret},
};

/// WAYPOINT: a Concord outpost. A pressurised drum, a ring of solar
/// arrays on spokes, dishes; customs, a bunkroom, a bar, four collars.
pub fn human_outpost(cx: &mut Ctx, at: Transform) -> Built {
    let kit = cx.fa.kit(Race::Human).clone();
    let drum = Volume::new(&[k(-46.0, 4.0, 4.0, 3.4), k(-42.0, 11.0, 11.0, 3.4), k(38.0, 11.0, 11.0, 3.4), k(42.0, 4.0, 4.0, 3.4)], 2.0);
    let hull = Hull::new(vec![drum.clone()]);
    let l0 = Level::new(&kit, 0.0, -40.0)
        .wmax(8.0)
        .hall(r(Cargo, 10.0).lock(2))
        .spine(30.0, vec![r(Storage, 6.0), r(Stairs, 9.0), r(Medbay, 6.0), r(Brig, 9.0)], vec![r(Armory, 6.0), r(Ops, 9.0), r(Airlock, 6.0).lock(1), r(Storage, 9.0)])
        .hall(r(Hold, 20.0).tall(1))
        .spine(18.0, vec![r(Quarters, 6.0), r(Quarters, 6.0), r(Lift, 6.0)], vec![r(Quarters, 6.0), r(Airlock, 6.0).lock(1), r(Galley, 6.0)])
        .hall(r(Engineering, 10.0));
    let l1 = Level::new(&kit, 3.4, -40.0)
        .wmax(8.0)
        .hall(r(Lounge, 10.0).win())
        .spine(30.0, vec![r(Cabin, 6.0).win(), r(StairsTop, 9.0), r(Cabin, 6.0).win(), r(Lab, 9.0).win()], vec![r(Cabin, 6.0).win(), r(Mess, 9.0).win(), r(Cabin, 6.0).win(), r(Lounge, 9.0).win()])
        .void(20.0)
        .spine(18.0, vec![r(Garden, 6.0).win(), r(Cabin, 6.0).win(), r(Lift, 6.0)], vec![r(Bridge, 12.0).win(), r(Cabin, 6.0).win()])
        .hall(r(Storage, 10.0));
    let spec = Spec { name: "WAYPOINT", title: "CONCORD OUTPOST WAYPOINT", blurb: "A Concord customs and relay outpost: one bar, forty bunks, four collars and a customs officer who has seen everything twice.", hull: hull.clone(), levels: vec![l0, l1], abandoned: false, crew: 12, seed: 601, flyable: false };
    let built = build(cx, &kit, &spec, at, Color::srgb(0.55, 0.7, 0.95));
    let mut x = Ext::new(&kit, &built);
    // The array ring on six spokes (between the collars, clear of what
    // docks at them).
    let c = Vec3::new(0.0, 3.4, 4.0);
    x.add(Torus::new(36.0, 38.0).mesh().major_resolution(72).minor_resolution(8).build(), &kit.hull_dark, Transform::from_translation(c).with_rotation(along()));
    for i in 0..6 {
        let a = i as f32 / 6.0 * TAU + 0.26;
        let d = Vec3::new(a.cos(), a.sin(), 0.0);
        x.add(Cylinder::new(0.5, 26.0), &kit.metal, Transform::from_translation(c + d * 24.0).with_rotation(Quat::from_rotation_arc(Vec3::Y, d)));
        // Solar panels between the spokes.
        let a2 = a + TAU / 12.0;
        let d2 = Vec3::new(a2.cos(), a2.sin(), 0.0);
        x.add(Cuboid::new(16.0, 0.15, 9.0), &kit.accent, Transform::from_translation(c + d2 * 37.0).with_rotation(Quat::from_rotation_z(a2 - FRAC_PI_2)));
    }
    for z in [-30.0f32, -10.0, 10.0, 30.0] {
        x.rib(&drum, z, 0.6, 1.02, &kit.hull_dark);
    }
    // Dishes and a beacon mast.
    for (p, tilt) in [(Vec3::new(4.0, 14.6, 20.0), 0.6f32), (Vec3::new(-5.0, 14.6, -20.0), -0.4)] {
        x.add(Cylinder::new(0.2, 3.0), &kit.metal, Transform::from_translation(p));
        x.add(Sphere::new(3.0).mesh().uv(20, 10).scaled_by(Vec3::new(1.0, 0.3, 1.0)), &kit.hull, Transform::from_translation(p + Vec3::Y * 2.0).with_rotation(Quat::from_rotation_x(tilt)));
    }
    x.add(Cylinder::new(0.25, 14.0), &kit.metal, Transform::from_xyz(0.0, 3.4, -52.0).with_rotation(along()));
    x.light(Vec3::new(0.0, 3.4, -59.0), 0.6, &kit.red);
    x.finish(cx, false);
    built
}

/// THE STILL SPIRE: a Tessari waystation. A broad pearl lens of three decks
/// round a sanctuary, a spire through its heart, halos.
pub fn tessari_spire(cx: &mut Ctx, at: Transform) -> Built {
    let kit = cx.fa.kit(Race::Tessari).clone();
    let lens = Volume::new(&[k(-44.0, 2.0, 1.0, 5.0), k(-38.0, 22.0, 6.0, 5.0), k(-24.0, 36.0, 9.0, 5.0), k(24.0, 36.0, 9.0, 5.0), k(38.0, 22.0, 6.0, 5.0), k(44.0, 2.0, 1.0, 5.0)], 2.0);
    let hull = Hull::new(vec![lens.clone()]);
    let mut levels = Vec::new();
    for d in 0..3 {
        let mut l = Level::new(&kit, d as f32 * 4.2 - 0.4, -36.0).wmax(16.0).hmax(18.0);
        let cab = |n: usize| (0..n).map(|i| if i % 3 == 1 { r(Lounge, 6.0).win() } else { r(Cabin, 6.0).win() }).collect::<Vec<_>>();
        let (mut p, mut s) = (cab(3), cab(3));
        p[2] = r(Lift, 6.0);
        s[2] = r(Lift, 6.0);
        if d == 0 {
            p[0] = r(Airlock, 6.0).lock(-1);
            s[0] = r(Airlock, 6.0).lock(1);
            p[1] = r(Stairs, 6.0);
        } else if d == 1 {
            p[1] = r(StairsTop, 6.0);
            s[1] = r(Medbay, 6.0).win();
        }
        l = l.spine(18.0, p, s);
        l = if d == 0 { l.hall(r(Shrine, 34.0).tall(2).win()) } else { l.void(34.0) };
        let (mut p, mut s) = (cab(3), cab(3));
        p[0] = r(Lift, 6.0);
        s[0] = r(Lift, 6.0);
        if d == 0 {
            p[2] = r(Airlock, 6.0).lock(-1);
            s[2] = r(Airlock, 6.0).lock(1);
            s[1] = r(Mess, 6.0).win();
        } else if d == 2 {
            p[1] = r(Garden, 6.0).win();
            s[1] = r(Ops, 6.0);
        }
        l = l.spine(18.0, p, s);
        levels.push(l);
    }
    let spec = Spec { name: "THE STILL SPIRE", title: "TESSARI WAYSTATION THE STILL SPIRE", blurb: "A Tessari waystation: a sanctuary for pilgrims, a clinic for anyone, and the best tea in the system.", hull: hull.clone(), levels, abandoned: false, crew: 12, seed: 602, flyable: false };
    let built = build(cx, &kit, &spec, at, Color::srgb(0.6, 0.95, 0.95));
    let mut x = Ext::new(&kit, &built);
    let c = Vec3::new(0.0, 5.0, 0.0);
    // The spire, through the lens, above and below.
    x.add(ConicalFrustum { radius_top: 0.4, radius_bottom: 3.0, height: 90.0 }, &kit.hull, Transform::from_translation(c + Vec3::Y * 52.0));
    x.add(ConicalFrustum { radius_top: 3.0, radius_bottom: 0.4, height: 50.0 }, &kit.hull, Transform::from_translation(c - Vec3::Y * 32.0));
    x.light(c + Vec3::Y * 97.0, 0.9, &kit.glow);
    for (y, rr) in [(26.0f32, 10.0f32), (50.0, 7.0), (72.0, 4.5)] {
        x.add(Torus::new(rr - 0.5, rr).mesh().major_resolution(48).build(), &kit.accent, Transform::from_translation(c + Vec3::Y * y));
    }
    // A gilded halo round the lens's rim, lamps on it.
    x.add(Torus::new(41.0, 42.4).mesh().major_resolution(96).minor_resolution(10).build(), &kit.accent, Transform::from_translation(c));
    for i in 0..16 {
        let a = i as f32 / 16.0 * TAU;
        x.light(c + Vec3::new(a.cos(), 0.0, a.sin()) * 41.7 + Vec3::Y * 0.8, 0.4, &kit.glow);
    }
    x.finish(cx, false);
    built
}

/// BASTION OF GRAK: a Vorr fortress. An armoured octagonal block bristling
/// with turrets, a hangar three decks tall, barracks for a regiment.
pub fn vorr_fortress(cx: &mut Ctx, at: Transform) -> Built {
    let kit = cx.fa.kit(Race::Vorr).clone();
    let body = Volume::new(&[k(-70.0, 20.0, 10.0, 5.0), k(-66.0, 28.0, 12.0, 5.0), k(66.0, 28.0, 12.0, 5.0), k(70.0, 20.0, 10.0, 5.0)], 3.0).faceted(8);
    let hull = Hull::new(vec![body.clone()]);
    let barr = |n: usize| (0..n).map(|i| if i % 3 == 2 { r(Armory, 8.0) } else { r(Barracks, 8.0) }).collect::<Vec<_>>();
    let gun = |n: usize| (0..n).map(|_| r(Gunnery, 8.0)).collect::<Vec<_>>();
    let mut levels = Vec::new();
    for d in 0..3 {
        let mut l = Level::new(&kit, d as f32 * 3.2, -64.0).wmax(14.0).hmax(18.0);
        l = l.spine(32.0, if d == 1 { gun(4) } else { barr(4) }, if d == 1 { gun(4) } else { barr(4) });
        let (mut p, mut s) = (barr(3), barr(3));
        p[2] = r(Lift, 8.0);
        if d == 0 {
            p[0] = r(Stairs, 8.0);
            s[1] = r(Airlock, 8.0).lock(1);
        } else if d == 1 {
            p[0] = r(StairsTop, 8.0);
            s[0] = r(Mess, 8.0);
            s[1] = r(Galley, 8.0);
        } else {
            s[0] = r(Bridge, 16.0);
            s.pop();
        }
        l = l.spine(24.0, p, s);
        l = if d == 0 { l.hall(r(Hangar, 32.0).tall(2).lock(-1).mouth(1)) } else { l.void(32.0) };
        let (mut p, mut s) = (barr(3), barr(3));
        p[0] = r(Lift, 8.0);
        if d == 0 {
            s[1] = r(Medbay, 8.0);
            s[2] = r(Airlock, 8.0).lock(1);
        } else if d == 2 {
            s[1] = r(Ops, 8.0);
        }
        l = l.spine(24.0, p, s);
        l = l.spine(16.0, if d == 1 { gun(2) } else { vec![r(Storage, 8.0), r(Brig, 8.0)] }, if d == 1 { gun(2) } else { vec![r(Storage, 8.0), r(Storage, 8.0)] });
        levels.push(l);
    }
    let spec = Spec { name: "BASTION OF GRAK", title: "VORR FORTRESS BASTION OF GRAK", blurb: "A Vorr frontier fortress: a regiment, its hangar, and twenty guns that have never needed a second shot.", hull: hull.clone(), levels, abandoned: false, crew: 16, seed: 603, flyable: false };
    let built = build(cx, &kit, &spec, at, Color::srgb(0.95, 0.45, 0.3));
    let mut x = Ext::new(&kit, &built);
    for g in built.rooms_of(Gunnery) {
        let c = g.center();
        let w = hull.skin_x(c.z, c.y);
        turret(&mut x, Vec3::new(g.side * (w + 0.1), c.y, c.z), g.side, false);
    }
    plates(&mut x, &hull, -64.0, 64.0, 5.0, 8.0);
    // Corner towers, each with a turret on top.
    for (sx, sz) in [(-1.0f32, -1.0f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        let p = Vec3::new(sx * 22.0, 14.0, sz * 58.0);
        x.add(Cylinder::new(5.0, 16.0).mesh().resolution(8).build(), &kit.hull_dark, Transform::from_translation(p));
        turret(&mut x, p + Vec3::Y * 8.0, 1.0, true);
        x.light(p + Vec3::Y * 12.0, 0.4, &kit.red);
    }
    for (xx, yy) in [(-14.0f32, 1.0f32), (0.0, 1.0), (14.0, 1.0)] {
        furnace(&mut x, Vec3::new(xx, yy + 4.0, 72.0), 7.0, 6.0, 3.0);
    }
    x.finish(cx, false);
    built
}

/// THE MOTHER NODE: an Ixil hive node. A great armoured body at rest in
/// open space, wing-cases closed, legs folded under it, a dome of eyes
/// over the queen's hall at its heart, cocoon halls round it.
pub fn ixil_node(cx: &mut Ctx, at: Transform) -> Built {
    let kit = cx.fa.kit(Race::Ixil).clone();
    let body = Volume::new(&[k(-70.0, 2.0, 2.0, 8.0), k(-60.0, 22.0, 16.0, 8.0), k(-30.0, 36.0, 24.0, 8.0), k(30.0, 36.0, 24.0, 8.0), k(60.0, 22.0, 16.0, 8.0), k(70.0, 2.0, 2.0, 8.0)], 2.0);
    let hull = Hull::new(vec![body.clone()]);
    let coc = |n: usize| (0..n).map(|i| if i % 3 == 1 { r(Quarters, 8.0) } else { r(Cocoons, 8.0) }).collect::<Vec<_>>();
    let mut levels = Vec::new();
    for d in 0..4 {
        let mut l = Level::new(&kit, d as f32 * 4.0, -56.0).wmax(16.0).hmax(22.0);
        let (mut p, mut s) = (coc(4), coc(4));
        p[3] = r(Lift, 8.0);
        s[3] = r(Lift, 8.0);
        match d {
            0 => {
                p[0] = r(Stairs, 8.0);
                s[1] = r(Airlock, 8.0).lock(1);
            }
            1 => {
                p[0] = r(StairsTop, 8.0);
                p[2] = r(Airlock, 8.0).lock(-1);
            }
            _ => {}
        }
        l = l.hall(if d == 2 { r(Ops, 12.0) } else { r(Hatchery, 12.0) }).spine(32.0, p, s);
        l = if d == 0 { l.hall(r(Throne, 36.0).tall(3)) } else { l.void(36.0) };
        let (mut p, mut s) = (coc(4), coc(4));
        p[0] = r(Lift, 8.0);
        s[0] = r(Lift, 8.0);
        if d == 3 {
            s[2] = r(Lab, 8.0);
        }
        l = l.spine(32.0, p, s);
        levels.push(l);
    }
    let spec = Spec { name: "THE MOTHER NODE", title: "IXIL HIVE NODE", blurb: "An Ixil hive node: a nest grown in open space. Every cocoon in it is occupied. The queen's hall is four decks tall.", hull: hull.clone(), levels, abandoned: false, crew: 16, seed: 604, flyable: false };
    let built = build(cx, &kit, &spec, at, Color::srgb(0.5, 0.95, 0.45));
    let mut x = Ext::new(&kit, &built);
    carapace(&mut x, &body, -60.0, 68.0, 10.0);
    elytra(&mut x, &body, -40.0, 56.0, 1.12);
    compound_eye(&mut x, Vec3::new(0.0, 31.0, -6.0), Vec3::Y, 9.0);
    mandibles(&mut x, Vec3::new(10.0, 6.0, -68.0), 36.0, 2.4);
    legs(&mut x, &body, -40.0, 40.0, 4, 30.0, 2.0);
    let _ = TAU;
    x.finish(cx, false);
    built
}

/// THE LISTENING POST: something the Ancients left in orbit. A faceted
/// stone core under a stepped temple, a great ring of stone astern on
/// spokes, a lens the size of a house in its face; a single deck of halls
/// built for giants, a vault.
pub fn ancient_outpost(cx: &mut Ctx, at: Transform) -> Built {
    let kit = cx.fa.kit(Race::Ancient).clone();
    // (Its bridge in its face, behind a short blunt prow.)
    let core = Volume::new(&[k(-64.0, 11.0, 10.0, 9.0), k(-58.0, 21.0, 19.0, 10.0), k(-50.0, 22.0, 20.0, 10.0), k(50.0, 24.0, 22.0, 10.0), k(70.0, 3.0, 3.0, 10.0)], 1.8).faceted(6);
    let hull = Hull::new(vec![core.clone()]);
    let l0 = Level::new(&kit, 0.0, -56.0)
        .wmax(16.0)
        .hmax(18.0)
        // Its bridge in its face, looking out through the great lens.
        .bow_win()
        .hall(r(Bridge, 24.0))
        .spine(60.0, vec![r(Shrine, 20.0), r(Seats, 20.0), r(Vault, 20.0).lock(-1)], vec![r(Airlock, 20.0).lock(1), r(Machine, 20.0), r(Vault, 20.0)])
        .hall(r(Machine, 30.0));
    let spec = Spec { name: "THE LISTENING POST", title: "ANCIENT OUTPOST", blurb: "It's been listening for a very long time. Your instruments say it's dead. Your instruments said that about the Ossuary too.", hull: hull.clone(), levels: vec![l0], abandoned: true, crew: 0, seed: 605, flyable: false };
    let built = build(cx, &kit, &spec, at, Color::srgb(0.4, 0.75, 0.7));
    let mut x = Ext::new(&kit, &built);
    let glow = iris(cx, 0.4);
    glass_lens(&mut x, Vec3::new(0.0, 4.5, -64.2), Vec3::NEG_Z, 5.0, &glow);
    terraces(&mut x, &core, -50.0, 20.0, 4, 4.0, 30.0);
    glyphs(&mut x, &core, -62.0, 60.0, &[0.0, PI, -0.6, PI + 0.6, -FRAC_PI_2], 16.0, 605);
    // The ring astern, clear of both collars: what it listens with.
    halo(&mut x, Vec3::new(0.0, 10.0, 62.0), 8.0, 70.0, 4.0, 6);
    gate(&mut x, &core, 66.0, 22.0, 3.0);
    let _ = (PI, FRAC_PI_2, TAU);
    x.finish(cx, false);
    built
}
