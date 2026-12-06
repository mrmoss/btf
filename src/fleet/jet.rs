//! Hangar fighters: the little single-seat craft parked in every hangar and
//! flight deck, real and flyable. There's no inside to walk round: walk up
//! to one, F, and you're in the seat; G launches it out of the mouth; land it
//! back on a free pad (G) and F climbs you out onto the deck beside it.

use bevy::prelude::*;

use std::f32::consts::PI;

use super::{
    arms,
    deco::Ext,
    hull::{fin, k, Hull, Volume},
    kit::{Kit, Race},
    plan::{Built, Ctx},
    Class, FleetEntry,
};
use crate::{
    docking::{DockingPort, LaunchLane},
    ship::{Airlock, Deck, HullClass, Ship, Vessel},
};

/// A craft flown from its seat alone: you climb in from its pad and out
/// onto it again, and can't leave it anywhere else.
#[derive(Component)]
pub struct SeatOnly {
    pub seat: Vec3,
}

/// The model's size (model units, nose to +Z, so it's turned round): 9.6
/// wide, 6.8 tall, 24 long.
const SPAN: f32 = 9.6;
const LEN: f32 = 24.0;
const HALF_H: f32 = 3.42;

/// Parks a fighter on a pad at each place a carrier's hangars and flight
/// decks have room for one, noses to the mouth.
pub(crate) fn hangar_craft(cx: &mut Ctx, carrier: &Built, race: Race) {
    let mut n = 0;
    for &(li, lo, hi, dir) in &carrier.mouths.clone() {
        let (w, l) = (hi.x - lo.x, hi.z - lo.z);
        let mut pads = Vec::new();
        if dir.z != 0.0 {
            // A flight deck, open at the bow: two just inside it, one each
            // side of the centreline; staggered, one a length behind the
            // other, where the deck's long enough, so there's a way round
            // each of them on foot.
            let s = ((w * 0.5 - 0.3) / SPAN).min(0.4);
            let z = lo.z + 2.5 + LEN * s * 0.5;
            let behind = LEN * s + 2.0;
            let stagger = l > 2.5 + LEN * s * 2.0 + 2.0 + 6.0;
            for (i, x) in [-0.25f32, 0.25].into_iter().enumerate() {
                let dz = if stagger { i as f32 * behind } else { 0.0 };
                pads.push((Vec3::new((lo.x + hi.x) * 0.5 + x * w, 0.0, z + dz), s, w * 0.25 - 0.1));
            }
        } else {
            // A hangar with its mouth in a side wall: a row along it.
            let s = 0.4f32;
            let wall = if dir.x > 0.0 { hi.x } else { lo.x };
            let x = wall - dir.x * (2.5 + LEN * s * 0.5);
            let usable = l - 6.0;
            let count = (usable / (SPAN * s + 2.6)).floor().max(1.0) as usize;
            let step = usable / count as f32;
            for i in 0..count {
                pads.push((Vec3::new(x, 0.0, lo.z + 3.0 + step * (i as f32 + 0.5)), s, step * 0.5));
            }
        }
        for (p, s, across) in pads {
            n += 1;
            park(cx, carrier, li, race, p, dir, s, across, n);
        }
    }
}

/// What a race's hangar fighter is, at a scale: its size and its seat.
struct Shape {
    span: f32,
    len: f32,
    /// Below and above its origin.
    bottom: f32,
    top: f32,
    seat: Vec3,
    body: Volume,
    /// Its footprint, for walking round it parked: (z from, z to, half
    /// width) strips along it, nose to -Z, as wide as what's below head
    /// height there (the fuselage at the nose and tail, the wings amidships).
    foot: Vec<(f32, f32, f32)>,
}

fn shape(race: Race, s: f32) -> Shape {
    let f = s / 0.4;
    match race {
        // The Concord's: the Future Fighterjet model (see CREDITS).
        Race::Human => Shape {
            span: SPAN * s,
            len: LEN * s,
            bottom: HALF_H * s,
            top: HALF_H * s,
            seat: Vec3::new(0.0, -0.4, -2.0) * f,
            foot: [(-12.0, -6.0, 1.6), (-6.0, 6.0, 4.8), (6.0, 12.2, 1.35)].map(|(a, b, w)| (a * s, b * s, w * s)).to_vec(),
            body: Volume::new(&[k(-11.5 * s, 0.4 * s, 0.4 * s, 0.0), k(-6.0 * s, 1.5 * s, 1.3 * s, 0.0), k(0.0, 2.0 * s, 1.8 * s, 0.3 * s), k(8.0 * s, 1.6 * s, 1.4 * s, 0.0), k(11.5 * s, 1.0 * s, 1.0 * s, 0.0)], 2.5),
        },
        // The Vorr's: an armoured wedge.
        Race::Vorr => Shape {
            span: 4.2 * f,
            len: 9.8 * f,
            bottom: 0.8 * f,
            top: 1.3 * f,
            seat: Vec3::new(0.0, -0.3, -1.2) * f,
            foot: [(-5.0, -3.3, 0.95), (-3.3, -2.4, 1.25), (-2.4, 2.6, 2.25), (2.6, 4.8, 1.25)].map(|(a, b, w)| (a * f, b * f, w * f)).to_vec(),
            body: vorr_body(f),
        },
        _ => Shape {
            span: 4.4 * f,
            len: 9.6 * f,
            bottom: 0.7 * f,
            top: 1.0 * f,
            seat: Vec3::new(0.0, -0.35, -1.6) * f,
            foot: [(-4.9, -3.0, 0.65), (-3.0, -1.2, 0.95), (-1.2, 3.7, 2.3), (3.7, 4.8, 0.9)].map(|(a, b, w)| (a * f, b * f, w * f)).to_vec(),
            body: sleek_body(f),
        },
    }
}

fn vorr_body(f: f32) -> Volume {
    Volume::new(&[k(-4.9 * f, 0.25 * f, 0.2 * f, -0.1 * f), k(-3.3 * f, 0.95 * f, 0.6 * f, 0.0), k(-1.0 * f, 1.2 * f, 0.85 * f, 0.1 * f), k(2.6 * f, 1.2 * f, 0.85 * f, 0.1 * f), k(4.6 * f, 0.85 * f, 0.65 * f, 0.1 * f)], 3.0).faceted(6)
}

fn sleek_body(f: f32) -> Volume {
    Volume::new(&[k(-4.8 * f, 0.1 * f, 0.1 * f, -0.1 * f), k(-3.0 * f, 0.6 * f, 0.45 * f, 0.0), k(-0.5 * f, 0.9 * f, 0.7 * f, 0.1 * f), k(2.5 * f, 0.85 * f, 0.6 * f, 0.1 * f), k(4.6 * f, 0.5 * f, 0.45 * f, 0.1 * f)], 2.0)
}

#[allow(clippy::too_many_arguments)]
fn park(cx: &mut Ctx, carrier: &Built, li: usize, race: Race, p: Vec3, dir: Vec3, s: f32, across: f32, n: usize) {
    let sh = shape(race, s);
    let f = s / 0.4;
    let len = sh.len;
    let lift = sh.bottom + 0.02;
    let name: &'static str = match race {
        Race::Human => "CONCORD FIGHTER",
        Race::Vorr => "VORR RAIDER",
        _ => "HANGAR FIGHTER",
    };
    // The pad's frame turns its up to the mouth, so a launch (which pushes
    // the craft along the port's up) sends it out of it.
    let yaw = Quat::from_rotation_arc(Vec3::NEG_Z, dir);
    let turn = Quat::from_rotation_arc(Vec3::Y, dir);
    let inv = turn.inverse();
    let fixed = Transform::from_translation(inv * Vec3::Y * lift).with_rotation(inv * yaw);

    // The seat, low in the fuselage: the eye just over the spine, looking
    // out over the nose.
    let seat = sh.seat;
    let mut deck = Deck::default();
    deck.chairs.push(seat);
    deck.floors.push(Rect::new(seat.x - 0.5, seat.z - 0.5, seat.x + 0.5, seat.z + 0.5));
    deck.ceilings.push(1.6);
    let hull = Hull::new(vec![sh.body.clone()]);
    let (samples, widest) = super::hull_samples(&hull);
    let half = Vec3::new(sh.span * 0.5, 0.0, len * 0.5);
    let root = cx
        .c
        .spawn((
            Name::new(format!("{} {n}", carrier.name)),
            fixed,
            Visibility::default(),
            Ship { docked: true, ..Ship::at_rest() },
            crate::fighter::FIGHTER,
            Vessel { name, chase: Vec3::new(0.0, 1.7, len + 3.5), bounds: (Vec3::new(-half.x, -sh.bottom, -half.z) - 0.5, Vec3::new(half.x, sh.top, half.z) + 0.5) },
            HullClass::Fighter,
            Airlock { center: Vec3::new(half.x, 0.0, 0.0), outward: Vec3::X },
            (crate::physics::HullRadius(widest.max(len * 0.3)), crate::physics::HullSamples(samples)),
            SeatOnly { seat },
            FleetEntry { race, class: Class::Fighter },
            deck,
        ))
        .id();
    let built = Built {
        root,
        levels: Vec::new(),
        rooms: Vec::new(),
        locks: Vec::new(),
        posts: Vec::new(),
        cuts: Vec::new(),
        wells: Vec::new(),
        shells: Vec::new(),
        ports: Vec::new(),
        hull,
        name,
        flyable: true,
        dark: false,
        windows: Vec::new(),
        feed: false,
        mouths: Vec::new(),
        bays: Vec::new(),
        overheads: Vec::new(),
        perches: Vec::new(),
    };
    let kit = cx.fa.kit(race).clone();
    let mut x = Ext::new(&kit, &built);
    x.auto = false;
    let v = |a: f32, b: f32, c: f32| Vec3::new(a, b, c) * f;
    match race {
        Race::Human => {
            cx.c.spawn((SceneRoot(cx.fa.fighter.clone()), Transform::from_scale(Vec3::splat(s)).with_rotation(Quat::from_rotation_y(PI)), ChildOf(root)));
            // Running lights on the wingtips (red to port), a strobe on each
            // tail fin.
            let (red, green) = (kit.red.clone(), kit.green.clone());
            x.light(Vec3::new(-4.79, -3.2, -2.42) * s, 0.09, &red);
            x.light(Vec3::new(4.79, -3.2, -2.42) * s, 0.09, &green);
            for sx in [-1.0f32, 1.0] {
                x.beacons.push((Vec3::new(sx * 2.52, 3.5, 10.3) * s, 0.07, false, if sx < 0.0 { 0.0 } else { 0.5 }));
            }
        }
        Race::Vorr => vorr_dress(&mut x, &kit, &sh.body, v),
        _ => sleek_dress(&mut x, &kit, &sh.body, v),
    }
    x.finish(cx, true);
    arms::arm(cx, &built, race, Class::Fighter);

    // The pad: a docking port that holds it on the deck, lit from above.
    let corners = [Vec3::new(-across, -1.0, -len * 0.5 - 2.0), Vec3::new(across, lift * 2.0 + 3.0, len * 0.5 + 2.0)].map(|c| inv * (yaw * c));
    let zone = (corners[0].min(corners[1]), corners[0].max(corners[1]));
    let port = cx
        .c
        .spawn((
            Name::new(format!("{} PAD {n}", carrier.name)),
            Transform::from_translation(p).with_rotation(turn),
            Visibility::default(),
            DockingPort { fixed: Some(fixed), entry: None, landing: false, zone, max_speed: 6.0, accepts: vec![HullClass::Fighter], occupant: Some(root), extra: 0.0, theirs: 0.0 },
            LaunchLane { pad: p, exit: p - dir * (len * 0.5 + 1.3), reach: len * 0.5 + 1.8, run: 45.0 },
            ChildOf(carrier.levels[li]),
        ))
        .id();
    cx.c.entity(root).insert(ChildOf(port));
    // You can't walk through it while it's parked: colliders on the deck
    // round it (a strip at a time, so you can walk up beside its nose and
    // tail), as tall as it is, flattened while the pad is empty.
    let foot: Vec<Rect> = sh
        .foot
        .iter()
        .map(|&(z0, z1, w)| {
            let c = [Vec3::new(-w, 0.0, z0), Vec3::new(w, 0.0, z0), Vec3::new(-w, 0.0, z1), Vec3::new(w, 0.0, z1)].map(|c| p + yaw * c);
            let (lo, hi) = c.iter().fold((Vec2::MAX, Vec2::MIN), |(lo, hi), c| (lo.min(c.xz()), hi.max(c.xz())));
            Rect::from_corners(lo, hi)
        })
        .collect();
    let top = lift + sh.top;
    let level = carrier.levels[li];
    cx.c.entity(level).queue(move |mut e: EntityWorldMut| {
        let Some(mut deck) = e.get_mut::<Deck>() else { return };
        let idx = deck.boxes.len();
        let n = foot.len();
        for r in foot {
            deck.boxes.push(r);
            deck.tops.push(top);
        }
        e.world_scope(|w| {
            w.entity_mut(port).insert(PadBlock { level, idx, n, top });
        });
    });
    cx.c.spawn((
        PointLight { color: Color::srgb(1.0, 0.95, 0.85), intensity: 90_000.0, range: 9.0, radius: 0.3, shadows_enabled: false, ..default() },
        Transform::from_translation(p + Vec3::Y * (lift + sh.top + 2.0)),
        ChildOf(carrier.levels[li]),
    ));
    if std::env::var_os("BTF_PADS").is_some() {
        eprintln!("PAD {} {n} level {li} at {p:.1?} exit {:.1?}", carrier.name, p - dir * (len * 0.5 + 1.3));
    }
}

/// The colliders a parked craft stands in on its pad's deck (`n` of the
/// deck's boxes from `idx`): as tall as the craft while it's there, flat
/// when it's gone.
#[derive(Component)]
pub struct PadBlock {
    pub level: Entity,
    pub idx: usize,
    pub n: usize,
    pub top: f32,
}

pub(crate) fn pad_blocks(pads: Query<(Entity, &DockingPort, &PadBlock)>, craft: Query<&ChildOf>, mut decks: Query<&mut Deck>) {
    for (pe, port, pb) in &pads {
        // (Parked: on the pad, held in its frame.)
        let here = port.occupant.is_some_and(|o| craft.get(o).is_ok_and(|c| c.parent() == pe));
        let want = if here { pb.top } else { 0.0 };
        if let Ok(mut d) = decks.get_mut(pb.level) {
            for i in pb.idx..pb.idx + pb.n {
                if d.tops.get(i).is_some_and(|t| *t != want) {
                    d.tops[i] = want;
                }
            }
        }
    }
}

/// The Vorr raider: an armoured wedge, an armoured hump over its pilot
/// with a slit of light for an eye, stub wings, a heavy gun under each,
/// two furnace drives.
fn vorr_dress(x: &mut Ext, kit: &Kit, body: &Volume, v: impl Fn(f32, f32, f32) -> Vec3) {
    let f = v(1.0, 0.0, 0.0).x;
    x.add(body.mesh(1.0, 2.0), &kit.hull, Transform::default());
    // Armour: a ridge down the spine, plates on the cheeks.
    x.add(Cuboid::new(0.9 * f, 0.45 * f, 2.6 * f), &kit.hull_dark, Transform::from_translation(v(0.0, 1.0, -0.5)));
    x.add(Cuboid::new(0.6 * f, 0.3 * f, 3.0 * f), &kit.hull_dark, Transform::from_translation(v(0.0, 0.95, 2.4)));
    x.glow(Cuboid::new(0.7 * f, 0.06 * f, 0.04 * f), &kit.glow, Transform::from_translation(v(0.0, 1.0, -1.82)));
    for s in [-1.0f32, 1.0] {
        x.add(fin(v(s * 1.0, -0.1, 0.4), 3.2 * f, v(s * 2.1, -0.4, 1.5), 1.5 * f, 0.22 * f), &kit.hull_dark, Transform::default());
        x.add(Cuboid::new(0.35 * f, 0.35 * f, 1.9 * f), &kit.metal, Transform::from_translation(v(s * 1.55, -0.55, 0.1)));
        x.add(Cylinder::new(0.08 * f, 1.4 * f), &kit.metal, Transform::from_translation(v(s * 1.55, -0.55, -1.5)).with_rotation(super::deco::along()));
        x.add(Cuboid::new(0.12 * f, 0.5 * f, 1.4 * f), &kit.accent, Transform::from_translation(v(s * 1.18, 0.25, -2.0)).with_rotation(Quat::from_rotation_z(s * 0.5)));
        x.drive(v(s * 0.5, 0.15, 4.45), 0.36 * f, 0.5 * f);
        x.light(v(s * 2.1, -0.3, 1.9), 0.08 * f, if s < 0.0 { &kit.red } else { &kit.green });
    }
    x.beacons.push((v(0.0, 1.3, 3.6), 0.08 * f, true, 0.0));
}

/// Anyone else's: a sleek dart, a glass canopy, swept wings, one drive.
fn sleek_dress(x: &mut Ext, kit: &Kit, body: &Volume, v: impl Fn(f32, f32, f32) -> Vec3) {
    let f = v(1.0, 0.0, 0.0).x;
    x.add(body.mesh(1.0, 2.0), &kit.hull, Transform::default());
    x.add(Sphere::new(1.0).mesh().uv(16, 8), &kit.hull_glass, Transform::from_translation(v(0.0, 0.55, -1.3)).with_scale(v(0.5, 0.35, 1.2)));
    for s in [-1.0f32, 1.0] {
        x.add(fin(v(s * 0.7, 0.0, -0.4), 3.6 * f, v(s * 2.2, -0.15, 2.3), 1.2 * f, 0.15 * f), &kit.hull_dark, Transform::default());
        x.add(fin(v(s * 0.35, 0.5, 2.6), 1.6 * f, v(s * 0.9, 1.0, 3.9), 0.7 * f, 0.1 * f), &kit.accent, Transform::default());
        x.light(v(s * 2.2, -0.1, 2.5), 0.08 * f, if s < 0.0 { &kit.red } else { &kit.green });
    }
    x.drive(v(0.0, 0.1, 4.5), 0.42 * f, 0.5 * f);
    x.beacons.push((v(0.0, 1.0, 3.6), 0.07 * f, false, 0.0));
}
