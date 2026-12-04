//! Hangar fighters: the little single-seat craft parked in every hangar and
//! flight deck, real and flyable. There's no inside to walk round: walk up
//! to one, F, and you're in the seat; G launches it out of the mouth; land it
//! back on a free pad (G) and F climbs you out onto the deck beside it.

use bevy::{light::NotShadowCaster, prelude::*};

use super::{
    arms,
    hull::{k, Hull, Volume},
    kit::Race,
    plan::{Built, Ctx},
    Class, FleetEntry,
};
use crate::{
    docking::{DockingPort, LaunchLane},
    ship::{Airlock, Deck, EngineGlow, HullClass, Ship, Vessel},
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
            // A flight deck, open at the bow: two abreast just inside it.
            let s = ((w * 0.5 - 0.3) / SPAN).min(0.4);
            let z = lo.z + 2.5 + LEN * s * 0.5;
            for x in [-0.25f32, 0.25] {
                pads.push((Vec3::new((lo.x + hi.x) * 0.5 + x * w, 0.0, z), s, w * 0.25 - 0.1));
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

#[allow(clippy::too_many_arguments)]
fn park(cx: &mut Ctx, carrier: &Built, li: usize, race: Race, p: Vec3, dir: Vec3, s: f32, across: f32, n: usize) {
    let len = LEN * s;
    let lift = HALF_H * s + 0.02;
    let name: &'static str = match race {
        Race::Human => "CONCORD FIGHTER",
        Race::Vorr => "GRAK RAIDER",
        _ => "HANGAR FIGHTER",
    };
    // The pad's frame turns its up to the mouth, so a launch (which pushes
    // the craft along the port's up) sends it out of it.
    let yaw = Quat::from_rotation_arc(Vec3::NEG_Z, dir);
    let turn = Quat::from_rotation_arc(Vec3::Y, dir);
    let inv = turn.inverse();
    let fixed = Transform::from_translation(inv * Vec3::Y * lift).with_rotation(inv * yaw);

    // The seat, low in the fuselage ahead of the wings: the eye just over
    // the spine, looking out over the nose.
    let seat = Vec3::new(0.0, -0.4, -2.0) * (s / 0.4);
    let mut deck = Deck::default();
    deck.chairs.push(seat);
    deck.floors.push(Rect::new(seat.x - 0.5, seat.z - 0.5, seat.x + 0.5, seat.z + 0.5));
    deck.ceilings.push(1.6);
    let body = Volume::new(
        &[k(-11.5 * s, 0.4 * s, 0.4 * s, 0.0), k(-6.0 * s, 1.5 * s, 1.3 * s, 0.0), k(0.0, 2.0 * s, 1.8 * s, 0.3 * s), k(8.0 * s, 1.6 * s, 1.4 * s, 0.0), k(11.5 * s, 1.0 * s, 1.0 * s, 0.0)],
        2.5,
    );
    let hull = Hull::new(vec![body]);
    let (samples, widest) = super::hull_samples(&hull);
    let root = cx
        .c
        .spawn((
            Name::new(format!("{} {n}", carrier.name)),
            fixed,
            Visibility::default(),
            Ship { docked: true, ..Ship::at_rest() },
            crate::fighter::FIGHTER,
            Vessel { name, chase: Vec3::new(0.0, 1.7, len + 3.5), bounds: (Vec3::new(-SPAN, -HALF_H, -LEN) * s * 0.5 - 0.5, Vec3::new(SPAN, HALF_H, LEN) * s * 0.5 + 0.5) },
            HullClass::Fighter,
            Airlock { center: Vec3::new(SPAN * s * 0.5, 0.0, 0.0), outward: Vec3::X },
            (crate::physics::HullRadius(widest.max(len * 0.3)), crate::physics::HullSamples(samples)),
            SeatOnly { seat },
            FleetEntry { race, class: Class::Fighter },
            deck,
        ))
        .id();
    cx.c.spawn((SceneRoot(cx.fa.fighter.clone()), Transform::from_scale(Vec3::splat(s)).with_rotation(Quat::from_rotation_y(std::f32::consts::PI)), ChildOf(root)));
    // The drive's glow in the nozzle at the tail.
    let glow = cx.materials.add(StandardMaterial { base_color: Color::BLACK, unlit: true, ..default() });
    let disc = cx.meshes.add(Circle::new(0.8 * s / 0.4 * 0.4));
    cx.c.spawn((
        Mesh3d(disc),
        MeshMaterial3d(glow.clone()),
        Transform::from_xyz(0.0, 0.0, 11.9 * s),
        NotShadowCaster,
        EngineGlow { material: glow, color: LinearRgba::rgb(5.0, 7.0, 12.0), axis: -Vec3::Z, idle: 0.02 },
        ChildOf(root),
    ));
    let built = Built {
        root,
        levels: Vec::new(),
        rooms: Vec::new(),
        locks: Vec::new(),
        posts: Vec::new(),
        cuts: Vec::new(),
        hull,
        name,
        flyable: true,
        dark: false,
        windows: Vec::new(),
        feed: false,
        mouths: Vec::new(),
        bays: Vec::new(),
        overheads: Vec::new(),
    };
    arms::arm(cx, &built, race, Class::Fighter);

    // The pad: a docking port that holds it on the deck.
    let corners = [Vec3::new(-across, -1.0, -len * 0.5 - 2.0), Vec3::new(across, lift * 2.0 + 3.0, len * 0.5 + 2.0)].map(|c| inv * (yaw * c));
    let zone = (corners[0].min(corners[1]), corners[0].max(corners[1]));
    let port = cx
        .c
        .spawn((
            Name::new(format!("{} PAD {n}", carrier.name)),
            Transform::from_translation(p).with_rotation(turn),
            Visibility::default(),
            DockingPort { fixed: Some(fixed), entry: None, landing: false, zone, max_speed: 6.0, accepts: vec![HullClass::Fighter], occupant: Some(root) },
            LaunchLane { pad: p, exit: p - dir * (len * 0.5 + 1.3), reach: len * 0.5 + 1.8, run: 45.0 },
            ChildOf(carrier.levels[li]),
        ))
        .id();
    cx.c.entity(root).insert(ChildOf(port));
    if std::env::var_os("BTF_PADS").is_some() {
        eprintln!("PAD {} {n} level {li} at {p:.1?} exit {:.1?}", carrier.name, p - dir * (len * 0.5 + 1.3));
    }
}
