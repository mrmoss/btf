//! Every ship out there is crewed and can be boarded.
//!
//! Each traffic ship gets a walkable interior (a bridge forward with a pilot
//! at the controls, a corridor, crew quarters and a hold aft), an airlock on
//! its starboard side and a docking port. Ships that aren't hostile heave to
//! when you come alongside, so you can match speed and dock (G). Kill the
//! pilot and the ship drifts.

use bevy::prelude::*;

use crate::{
    bazaar::{spawn_person, Species},
    combat::Health,
    docking::DockingPort,
    ship::{airlock, door, Builder, HullClass, Mats, Style},
    textures::hash3,
    universe::Traffic,
};

pub struct BoardingPlugin;

impl Plugin for BoardingPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, (fit_out.after(crate::universe::spawn_traffic).after(crate::ship::spawn_ship), fit_globe.after(crate::universe::spawn_wreck).after(crate::ship::spawn_ship)))
            .add_systems(Update, (debug_board, take_helm))
            .add_systems(Update, (heave_to, crew_at_stations).after(crate::ship::ShipSim).before(crate::universe::fly_traffic_set));
    }
}

/// The pilot sits at the controls (animation: hands on the controls).
#[derive(Component)]
pub struct AtConsole;

/// Who's flying this ship.
#[derive(Component)]
pub struct Crewed {
    pub pilot: Entity,
}

/// What a crew member does aboard: shown when scanned, and decides how they
/// stand and move.
#[derive(Component, Clone, Copy, PartialEq, Debug)]
pub enum Role {
    Captain,
    Pilot,
    Navigator,
    Engineer,
    Security,
    Doctor,
    Cook,
    Worker,
    Passenger,
}

impl Role {
    pub fn title(self) -> &'static str {
        match self {
            Role::Captain => "CAPTAIN",
            Role::Doctor => "DOCTOR",
            Role::Worker => "DECKHAND",
            Role::Pilot => "PILOT",
            Role::Navigator => "NAVIGATOR",
            Role::Engineer => "ENGINEER",
            Role::Security => "SECURITY",
            Role::Cook => "COOK",
            Role::Passenger => "PASSENGER",
        }
    }
    /// The animation they idle in.
    pub fn clip(self, seed: u32) -> &'static str {
        match self {
            Role::Captain => ["Idle_FoldArms_Loop", "Idle_Talking_Loop"][seed as usize % 2],
            Role::Doctor => ["Interact", "Idle_Loop"][seed as usize % 2],
            Role::Worker => ["Fixing_Kneeling", "Interact", "Idle_Lantern_Loop"][seed as usize % 3],
            Role::Pilot => "Driving_Loop",
            Role::Navigator => "Idle_TalkingPhone_Loop",
            Role::Engineer => ["Fixing_Kneeling", "Interact"][seed as usize % 2],
            Role::Security => "Pistol_Idle_Loop",
            Role::Cook => "Interact",
            Role::Passenger => ["Sitting_Idle_Loop", "Idle_FoldArms_Loop", "Idle_Talking_Loop", "Consume", "Idle_Rail_Loop"][seed as usize % 5],
        }
    }
}

/// Where a boarded ship's gangway meets its hull, and its captain's chair.
#[derive(Component)]
pub struct Fitted {
    pub skin: f32,
    pub half_len: f32,
}

#[allow(clippy::too_many_arguments)]
fn fit_out(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mats: Res<Mats>,
    seed: Res<crate::alien::UniverseSeed>,
    traffic: Query<(Entity, &Traffic, &crate::gear::Scannable)>,
) {
    let m = mats.clone();
    let reactor = materials.add(StandardMaterial { base_color: Color::BLACK, emissive: LinearRgba::rgb(1.5, 4.0, 9.0), ..default() });
    for (k, (ship, t, scan)) in traffic.iter().enumerate() {
        let len = scan.radius * 2.0;
        // Interior size, from the hull's length (small ships are cramped).
        let hw = (len * 0.045).clamp(1.8, 4.5);
        let hl = (len * 0.2).clamp(6.0, 22.0);
        // The hull: built from parts around the rooms, in a style that suits the ship.
        let ship_seed = seed.0.wrapping_add(k as u32 * 7919);
        let hull_style = match scan.title.as_str() {
            "BULK HAULER" => crate::shipgen::HullStyle::Hauler,
            "PATROL CUTTER" | "PASSENGER LINER" => crate::shipgen::HullStyle::Racer,
            "PATROL FRIGATE" => if ship_seed % 2 == 0 { crate::shipgen::HullStyle::Brick } else { crate::shipgen::HullStyle::Spire },
            "GATE DESTROYER" => crate::shipgen::HullStyle::Wedge,
            "FLEET CARRIER" => crate::shipgen::HullStyle::Hammerhead,
            _ => crate::shipgen::HullStyle::from_seed(ship_seed),
        };
        let paint = crate::shipgen::Paint::new(&mut materials, &m, ship_seed);
        let _ = t.width;
        let style = Style::from(&m);
        let mut b = Builder { c: &mut commands, meshes: &mut meshes, parent: ship, deck: Default::default(), height: 2.7, style };
        // Where the gangway ends: the hull's skin amidships.
        let skin = crate::shipgen::traffic_hull(&mut b, &paint, ship_seed, hull_style, hw, hl, len);
        let bridge = -hl + 5.0;
        let eng = hl - 4.0;
        let hold = eng - 5.0;
        b.room(-hw, hw, -hl, hl, &m);
        // Bridge: a wide window forward, smaller ones down each side.
        b.wall_x(-hl, -hw, hw, &[crate::ship::window(-hw + 0.4, hw - 0.4, 0.95, 2.3)], &m);
        b.wall_z(-hw, -hl, hl, &[crate::ship::window(-hl + 0.6, bridge - 0.6, 1.1, 2.1)], &m);
        b.wall_z(hw, -hl, hl, &[crate::ship::window(-hl + 0.6, bridge - 0.6, 1.1, 2.1), door(-0.6, 0.6)], &m);
        b.wall_x(hl, -hw, hw, &[], &m);
        b.wall_x(bridge, -hw, hw, &[door(-0.6, 0.6)], &m);
        b.wall_x(hold, -hw, hw, &[door(-0.6, 0.6)], &m);
        b.wall_x(eng, -hw, hw, &[door(-0.6, 0.6)], &m);
        // Consoles under the windows, screens, the captain's chair you can fly from.
        b.solid(Vec3::new(-hw + 0.3, 0.0, -hl + 0.15), Vec3::new(hw - 0.3, 0.85, -hl + 0.8), &m.hull_dark, 1.0);
        for (x, sm) in [(-hw * 0.55, &m.green_screen), (hw * 0.55, &m.amber_screen)] {
            b.screen(Vec3::new(x, 0.95, -hl + 0.55), Vec2::new(0.6, 0.35), sm, Quat::from_rotation_x(-0.6));
        }
        for sx in [-1.0f32, 1.0] {
            b.solid(Vec3::new(sx * hw - 0.5 * sx.max(0.0) - 0.0, 0.0, -hl + 1.6).min(Vec3::new(sx * (hw - 0.6), 0.0, -hl + 1.6)), Vec3::new(sx * hw, 0.95, bridge - 1.2).max(Vec3::new(sx * (hw - 0.6), 0.95, bridge - 1.2)), &m.hull_dark, 1.0);
        }
        let helm = Vec3::new(0.0, 0.0, -hl + 2.0);
        b.deck.chairs.push(helm);
        b.deck.circles.push((helm.xz(), 0.45));
        b.mesh(Cylinder::new(0.12, 0.45), &m.trim, Transform::from_translation(helm + Vec3::Y * 0.225));
        b.mesh(Cuboid::new(0.6, 0.12, 0.6), &m.fabric, Transform::from_translation(helm + Vec3::Y * 0.5));
        b.mesh(Cuboid::new(0.6, 0.8, 0.1), &m.fabric, Transform::from_translation(helm + Vec3::new(0.0, 0.95, 0.3)));
        b.light_strip(0.0, -hl + 0.5, bridge - 0.5, &m);
        // Corridor and quarters: bunks, a galley table.
        b.light_strip(0.0, bridge + 0.5, hold - 0.5, &m);
        let mut z = bridge + 1.0;
        while z + 2.2 < hold - 3.0 {
            b.solid(Vec3::new(-hw + 0.1, 0.4, z), Vec3::new(-hw + 1.0, 0.65, z + 2.0), &m.fabric, 1.0);
            z += 2.6;
        }
        b.solid(Vec3::new(hw - 1.6, 0.0, hold - 2.6), Vec3::new(hw - 0.4, 0.8, hold - 1.2), &m.hull_dark, 1.0);
        // Medbay: a treatment bed and a vitals screen, starboard behind the bridge.
        b.solid(Vec3::new(hw - 0.95, 0.0, bridge + 0.4), Vec3::new(hw - 0.1, 0.7, bridge + 2.4), &m.fabric, 1.0);
        b.screen(Vec3::new(hw - 0.05, 1.6, bridge + 1.4), Vec2::new(0.9, 0.5), &m.green_screen, Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2));
        // Hold and engineering: crates, and a reactor column.
        b.crates(Vec3::new(-hw + 0.2, 0.0, hold + 0.6), Vec3::new(-0.8, 1.9, eng - 0.4), &m, true);
        b.mesh(Cylinder::new(0.55, 2.6), &reactor, Transform::from_xyz(0.0, 1.3, (eng + hl) * 0.5));
        b.deck.circles.push((Vec2::new(0.0, (eng + hl) * 0.5), 0.75));
        b.point_light(Vec3::new(0.0, 2.3, -hl + 2.0), Color::srgb(0.6, 0.9, 1.0), 40_000.0, 8.0, false);
        b.point_light(Vec3::new(0.0, 2.3, 0.0), Color::srgb(1.0, 0.8, 0.55), 50_000.0, 10.0, false);
        b.point_light(Vec3::new(0.0, 2.2, (eng + hl) * 0.5), Color::srgb(0.5, 0.7, 1.0), 60_000.0, 8.0, false);
        // The gangway: from the starboard door out to the hull's skin, ending in the airlock.
        b.room(hw, skin, -1.2, 1.2, &m);
        b.wall_x(-1.2, hw, skin, &[], &m);
        b.wall_x(1.2, hw, skin, &[], &m);
        b.wall_z(skin, -1.2, 1.2, &[airlock(-0.7, 0.7, 1.0)], &m);
        b.light_strip(0.0, -1.0, 1.0, &m);
        // A stub of floor through the airlock, where a docked ship's lock meets it.
        b.deck.floors.push(Rect::new(skin, -1.4, skin + 1.2, 1.4));
        b.deck.ceilings.push(2.4);
        let deck = std::mem::take(&mut b.deck);
        commands.entity(ship).insert((
            deck,
            Fitted { skin, half_len: hl },
            DockingPort {
                fixed: None,
                landing: false,
                entry: Some((Vec3::new(skin + 0.6, 0.0, 0.0), Vec3::X)),
                // Come alongside the starboard side, by the gangway.
                zone: (Vec3::new(skin - 5.0, -40.0, -hl - 40.0), Vec3::new(skin + 140.0, 40.0, hl + 40.0)),
                max_speed: 15.0,
                accepts: vec![HullClass::Freighter, HullClass::Fighter],
                occupant: None,
            },
        ));

        // Crew, each with a job (and the odd passenger).
        let r = |j: i32| hash3(k as i32, j, 3, 913);
        let pick = |x: f32| -> Species {
            match (x * 8.0) as i32 {
                0 => Species::Tessari,
                1 => Species::Vorr,
                2 => Species::Human,
                3 => Species::Random(seed.0.wrapping_mul(2654435761)),
                4 => Species::Vorr,
                _ => Species::Human,
            }
        };
        // Everyone has a job and a post; small crews double up.
        let liner = scan.title == "PASSENGER LINER";
        let hauler = scan.title == "BULK HAULER";
        let pi = std::f32::consts::PI;
        let half = std::f32::consts::FRAC_PI_2;
        let mut crew = vec![
            (Role::Captain, Vec3::new(-0.9, 0.0, -hl + 2.9), 0.0),
            (Role::Pilot, Vec3::new(hw - 0.9, 0.0, -hl + 1.9), -half),
            (Role::Engineer, Vec3::new(0.9, 0.0, (eng + hl) * 0.5), half),
            (Role::Security, Vec3::new(hw - 0.8, 0.0, 1.6), half),
        ];
        if len > 30.0 {
            crew.push((Role::Navigator, Vec3::new(-hw + 0.9, 0.0, -hl + 1.9), half));
            crew.push((Role::Cook, Vec3::new(hw - 1.0, 0.0, hold - 3.2), pi));
        }
        if len > 40.0 || liner {
            crew.push((Role::Doctor, Vec3::new(hw - 1.4, 0.0, bridge + 1.5), half));
        }
        if hauler {
            crew.push((Role::Worker, Vec3::new(0.6, 0.0, hold + 1.5), -half));
            crew.push((Role::Worker, Vec3::new(-0.4, 0.0, eng - 1.2), half));
        }
        if t_armed(&t) && len > 40.0 {
            crew.push((Role::Security, Vec3::new(-hw * 0.4, 0.0, bridge + 1.2), 0.0));
        }
        if liner {
            for c in 0..4 {
                crew.push((Role::Passenger, Vec3::new(-hw + 1.3, 0.0, bridge + 1.6 + c as f32 * 2.0), -half));
            }
        }
        let mut pilot = None;
        for (c, (role, at, yaw)) in crew.into_iter().enumerate() {
            let species = pick(r(30 + c as i32));
            let who = spawn_person(&mut commands, &mut meshes, &mut materials, ship, species, at, yaw, 3000 + k as i32 * 11 + c as i32);
            commands.entity(who).insert((role, crate::gear::Scannable::new(role.title(), "Ship's crew, going about their work.", 1.2)));
            if role == Role::Pilot {
                commands.entity(who).insert(AtConsole);
                pilot = Some(who);
            }
        }
        if let Some(pilot) = pilot {
            commands.entity(ship).insert(Crewed { pilot });
        }
    }
}

fn t_armed(t: &Traffic) -> bool {
    t.is_armed()
}

/// Sitting in a ship's captain's chair takes it over: it becomes yours to fly.
#[allow(clippy::type_complexity)]
fn take_helm(
    mut commands: Commands,
    player: Single<(&crate::player::Player, &ChildOf)>,
    ships: Query<(&Traffic, &Fitted, &crate::gear::Scannable), Without<crate::ship::Ship>>,
) {
    let (p, parent) = *player;
    if p.mode != crate::player::Mode::Piloting {
        return;
    }
    let ship = parent.parent();
    let Ok((t, fit, scan)) = ships.get(ship) else { return };
    let len = scan.radius * 2.0;
    let name: &'static str = Box::leak(scan.title.clone().into_boxed_str());
    let mut s = crate::ship::Ship::at_rest();
    s.vel = t.vel;
    // Big ships are sluggish, small ones nimble.
    let k = (30.0 / len).clamp(0.15, 1.6);
    let thr = crate::ship::Thrusters {
        main: 18.0 * k,
        retro: 6.0 * k,
        lateral: 4.0 * k,
        vertical: 4.0 * k,
        max_rate: Vec3::new(0.9, 0.7, 1.2) * k.sqrt(),
        ang_accel: 1.4 * k.sqrt(),
    };
    commands.entity(ship).remove::<Traffic>().insert((
        s,
        thr,
        HullClass::Freighter,
        crate::ship::Airlock { center: Vec3::new(fit.skin + 0.6, 0.0, 0.0), outward: Vec3::X },
        crate::physics::HullRadius(len * 0.3),
        crate::ship::Vessel { name, chase: Vec3::new(0.0, len * 0.35 + 4.0, fit.half_len + len * 0.9), bounds: (Vec3::splat(-len * 0.6), Vec3::splat(len * 0.6)) },
        crate::law::ShipHull,
    ));
}

/// Ships that aren't hostile hold position when you come alongside, so you
/// can dock; a ship whose pilot is dead just drifts.
fn heave_to(
    law: Res<crate::law::Law>,
    you: Res<crate::law::PlayerVessel>,
    mut traffic: Query<(&mut Traffic, &GlobalTransform, &crate::gear::Scannable, Option<&Crewed>, Option<&DockingPort>)>,
    health: Query<&Health>,
) {
    for (mut t, gt, scan, crew, port) in &mut traffic {
        let pilot_dead = crew.is_some_and(|c| health.get(c.pilot).is_ok_and(|h| !h.alive()));
        let docked_here = port.is_some_and(|p| p.occupant.is_some());
        let alongside = law.space <= 0.0 && you.0.is_some_and(|(_, p, _)| p.distance(gt.translation()) < scan.radius * 3.0 + 250.0);
        if pilot_dead || docked_here || alongside {
            t.hold();
        }
    }
}

/// Crew keep to their posts.
fn crew_at_stations() {}

/// Debug: BTF_BOARD=<n> puts you aboard the nth traffic ship at launch.
fn debug_board(
    mut commands: Commands,
    mut frame: Local<u32>,
    ships: Query<(Entity, &crate::gear::Scannable), (With<Traffic>, With<crate::ship::Deck>)>,
    mut player: Single<(Entity, &mut Transform, &mut crate::player::Player)>,
    globe: Query<Entity, With<crate::universe::Globe>>,
    names: Query<(Entity, &Name), With<crate::ship::Deck>>,
) {
    if std::env::var("BTF_BOARD").is_ok_and(|v| v == "liner") {
        *frame += 1;
        if *frame == 5 {
            if let Some(d) = names.iter().find(|(_, n)| n.as_str() == "Liner Astraea").map(|(e, _)| e) {
                let (pe, ref mut tf, ref mut p) = *player;
                p.mode = crate::player::Mode::Walking;
                tf.translation = Vec3::new(0.0, 0.0, 45.0);
                p.yaw = 0.0;
                commands.entity(pe).insert(ChildOf(d));
            }
        }
        return;
    }
    if std::env::var("BTF_BOARD").is_ok_and(|v| v == "sphere") {
        *frame += 1;
        if *frame == 5 {
            if let Ok(g) = globe.single() {
                let (pe, ref mut tf, ref mut p) = *player;
                p.mode = crate::player::Mode::Walking;
                tf.translation = Vec3::new(11.0, 0.0, 3.0);
                p.yaw = 1.2;
                commands.entity(pe).insert(ChildOf(g));
            }
        }
        return;
    }
    let Some(k) = std::env::var("BTF_BOARD").ok().and_then(|v| v.parse::<usize>().ok()) else { return };
    *frame += 1;
    if *frame != 5 {
        return;
    }
    let mut list: Vec<_> = ships.iter().collect();
    list.sort_by_key(|(e, _)| *e);
    let Some((e, scan)) = list.get(k) else { return };
    let hl = (scan.radius * 2.0 * 0.2).clamp(4.5, 22.0);
    let (pe, ref mut tf, ref mut p) = *player;
    p.mode = crate::player::Mode::Walking;
    p.yaw = 0.0;
    tf.translation = Vec3::new(-0.8, 0.0, -hl + 3.6);
    tf.rotation = Quat::IDENTITY;
    commands.entity(pe).insert(ChildOf(*e));
}

/// The green sphere, inside: an airlock collar on its skin, a long tube in,
/// a domed central hall around a glowing core, a ring of side chambers, and
/// whatever it is that crews it.
#[allow(clippy::too_many_arguments)]
fn fit_globe(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mats: Res<Mats>,
    globe: Single<Entity, With<crate::universe::Globe>>,
) {
    let g = *globe;
    let m = mats.clone();
    let mut mat = |c: Color, e: LinearRgba, rough: f32| materials.add(StandardMaterial { base_color: c, emissive: e, perceptual_roughness: rough, metallic: 0.5, ..default() });
    let wall = mat(Color::srgb(0.08, 0.16, 0.1), LinearRgba::rgb(0.0, 0.04, 0.01), 0.25);
    let floor = mat(Color::srgb(0.05, 0.09, 0.06), LinearRgba::BLACK, 0.4);
    let rib = mat(Color::srgb(0.1, 0.25, 0.14), LinearRgba::rgb(0.05, 0.6, 0.15), 0.2);
    let core = mat(Color::BLACK, LinearRgba::rgb(1.0, 14.0, 3.0), 1.0);
    let style = Style { wall: wall.clone(), floor: floor.clone(), ceiling: wall.clone(), trim: rib.clone(), tile: 6.0 };
    let mut b = Builder { c: &mut commands, meshes: &mut meshes, parent: g, deck: Default::default(), height: 7.0, style };
    // Central hall.
    b.room(-14.0, 14.0, -14.0, 14.0, &m);
    // The helm: a high seat facing forward, a curved console of green light.
    // Dead, the sphere answers to whoever sits here.
    {
        let helm = Vec3::new(0.0, 0.0, -8.0);
        b.deck.chairs.push(helm);
        b.deck.circles.push((helm.xz(), 0.5));
        b.mesh(Cylinder::new(0.18, 0.5), &m.trim, Transform::from_translation(helm + Vec3::Y * 0.25));
        b.mesh(Cuboid::new(0.7, 0.14, 0.7), &m.hull_dark, Transform::from_translation(helm + Vec3::Y * 0.55));
        b.mesh(Cuboid::new(0.7, 1.3, 0.12), &m.hull_dark, Transform::from_translation(helm + Vec3::new(0.0, 1.2, 0.33)));
        for k in -2..=2 {
            let a = k as f32 * 0.32;
            let p = helm + Vec3::new(a.sin() * 1.6, 0.0, -a.cos() * 1.6);
            b.solid(p + Vec3::new(-0.3, 0.0, -0.15), p + Vec3::new(0.3, 0.9, 0.15), &m.hull_dark, 1.0);
            b.screen(p + Vec3::new(0.0, 1.0, 0.05), Vec2::new(0.5, 0.3), &m.green_screen, Quat::from_rotation_y(-a) * Quat::from_rotation_x(-0.5));
        }
    }
    b.wall_x(-14.0, -14.0, 14.0, &[door(-1.0, 1.0)], &m);
    b.wall_x(14.0, -14.0, 14.0, &[door(-1.0, 1.0)], &m);
    b.wall_z(-14.0, -14.0, 14.0, &[door(-1.0, 1.0)], &m);
    b.wall_z(14.0, -14.0, 14.0, &[door(-1.0, 1.0)], &m);
    // The core: a column of green light, ringed by consoles.
    b.mesh(Cylinder::new(1.6, 7.0), &core, Transform::from_xyz(0.0, 3.5, 0.0));
    b.deck.circles.push((Vec2::ZERO, 2.2));
    for k in 0..8 {
        let a = k as f32 / 8.0 * std::f32::consts::TAU;
        let at = Vec3::new(a.cos() * 6.0, 0.0, a.sin() * 6.0);
        b.mesh(Cuboid::new(1.2, 1.0, 0.5), &rib, Transform::from_translation(at + Vec3::Y * 0.5).with_rotation(Quat::from_rotation_y(-a + std::f32::consts::FRAC_PI_2)));
        b.deck.circles.push((at.xz(), 0.6));
        // Ribs up the walls, like the inside of a shell.
        let w = Vec3::new(a.cos() * 13.6, 3.5, a.sin() * 13.6);
        b.mesh(Cuboid::new(0.4, 7.0, 0.4), &rib, Transform::from_translation(w));
    }
    b.point_light(Vec3::new(0.0, 5.5, 0.0), Color::srgb(0.3, 1.0, 0.45), 600_000.0, 24.0, false);
    // Side chambers through each doorway (the east one leads to the airlock tube).
    b.height = 4.0;
    for (x0, x1, z0, z1) in [(-24.0, -14.0, -6.0, 6.0), (-6.0, 6.0, -24.0, -14.0), (-6.0, 6.0, 14.0, 24.0)] {
        b.room(x0, x1, z0, z1, &m);
        // Skip the wall shared with the hall: the hall's own wall has the doorway.
        if z0 != 14.0 {
            b.wall_x(z0, x0, x1, &[], &m);
        }
        if z1 != -14.0 {
            b.wall_x(z1, x0, x1, &[], &m);
        }
        b.wall_z(x0, z0, z1, &[], &m);
        if x1 != -14.0 {
            b.wall_z(x1, z0, z1, &[], &m);
        }
        let c = Vec3::new((x0 + x1) * 0.5, 0.0, (z0 + z1) * 0.5);
        b.point_light(c + Vec3::Y * 3.3, Color::srgb(0.3, 1.0, 0.5), 80_000.0, 12.0, false);
        b.mesh(Sphere::new(0.6), &core, Transform::from_translation(c + Vec3::Y * 1.2));
        b.deck.circles.push((c.xz(), 0.8));
    }
    // The tube out to the skin, and the collar's airlock.
    let skin = 40.0;
    b.room(14.0, skin, -1.6, 1.6, &m);
    b.wall_x(-1.6, 14.0, skin, &[], &m);
    b.wall_x(1.6, 14.0, skin, &[], &m);
    b.wall_z(skin, -1.6, 1.6, &[airlock(-0.8, 0.8, 1.0)], &m);
    for k in 0..8 {
        b.mesh(Torus::new(1.55, 1.75), &rib, Transform::from_xyz(16.0 + k as f32 * 3.0, 2.0, 0.0).with_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)));
    }
    b.point_light(Vec3::new(27.0, 3.0, 0.0), Color::srgb(0.3, 1.0, 0.45), 60_000.0, 14.0, false);
    b.deck.floors.push(Rect::new(skin, -1.4, skin + 1.2, 1.4));
    b.deck.ceilings.push(2.4);
    let deck = std::mem::take(&mut b.deck);
    commands.entity(g).insert((
        deck,
        crate::moon::NoAir,
        DockingPort {
            fixed: None,
            landing: false,
            entry: Some((Vec3::new(skin + 0.6, 0.0, 0.0), Vec3::X)),
            zone: (Vec3::new(skin - 5.0, -60.0, -60.0), Vec3::new(skin + 160.0, 60.0, 60.0)),
            max_speed: 15.0,
            accepts: vec![HullClass::Freighter, HullClass::Fighter],
            occupant: None,
        },
    ));
    // Its crew: whatever this universe's strangest species are.
    let seed = 0x5EED;
    // The insectoid Ixil: this is their ship, and the only place they're found.
    let _ = seed;
    let crew: [(Species, Role, Vec3, f32); 8] = [
        (Species::Ixil, Role::Pilot, Vec3::new(4.5, 0.0, 4.5), 2.4),
        (Species::Ixil, Role::Engineer, Vec3::new(-4.5, 0.0, -4.5), -0.8),
        (Species::Ixil, Role::Navigator, Vec3::new(-4.0, 0.0, 5.0), 0.0),
        (Species::Ixil, Role::Security, Vec3::new(6.0, 0.0, -3.0), 1.0),
        (Species::Ixil, Role::Security, Vec3::new(9.0, 0.0, -8.0), 0.5),
        (Species::Ixil, Role::Passenger, Vec3::new(-19.0, 0.0, 0.0), 1.57),
        (Species::Ixil, Role::Engineer, Vec3::new(0.0, 0.0, -19.0), 0.0),
        (Species::Ixil, Role::Cook, Vec3::new(0.0, 0.0, 19.0), 3.1),
    ];
    for (k, (sp, role, at, yaw)) in crew.into_iter().enumerate() {
        let who = spawn_person(&mut commands, &mut meshes, &mut materials, g, sp, at, yaw, 7000 + k as i32);
        commands.entity(who).insert((role, crate::gear::Scannable::new(role.title(), "Crew of the green sphere. They watch you, and say nothing.", 1.2)));
    }
}
