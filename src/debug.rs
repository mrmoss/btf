//! Scripted screenshot tour for checking visuals without a human at the keys.
//!
//! `BTF_SHOTS=/some/dir cargo run` walks through a fixed list of viewpoints,
//! saves a PNG of each into that directory, then exits. `BTF_ONLY=text`
//! limits the tour to poses whose name contains `text`.

use bevy::{
    prelude::*,
    render::view::screenshot::{save_to_disk, Screenshot},
};

use crate::{
    derelict::{Derelict, DERELICT_POS},
    docking::{dock_now, DockingPort},
    fighter::Fighter,
    gate::gate_transforms,
    gear::{Gear, Item},
    moon::{MoonDeck, MOON_POS},
    player::{Controls, Mode, Player},
    ship::{Airlock, PlayerShip, Ship},
    station::{Station, StationDeck, STATION_POS},
    trex::Dino,
};

pub struct DebugPlugin;

impl Plugin for DebugPlugin {
    fn build(&self, app: &mut App) {
        if let Ok(dir) = std::env::var("BTF_SHOTS") {
            let only = std::env::var("BTF_ONLY").ok().filter(|s| !s.is_empty());
            app.insert_resource(Script { dir: dir.into(), frame: 0, docked: Dock::Free, fighter: FighterAt::Freighter, only })
                .add_systems(Update, run_script.before(crate::player::PlayerSet));
        }
        if std::env::var("BTF_LIVE").is_ok() {
            app.add_systems(Update, live_snaps);
        }
        if std::env::var_os("BTF_CLEAN").is_some() {
            app.add_systems(PostUpdate, clean_ui);
        }
        app.add_systems(PostUpdate, (dump_skins, dump_models, dump_cam).after(bevy::camera::visibility::VisibilitySystems::CheckVisibility));
    }
}

/// BTF_LIVE=<dir>: normal play (no script), third-person view, screenshots at
/// fixed times from launch. For checking what a player actually sees early on.
fn live_snaps(
    time: Res<Time>,
    mut controls: ResMut<Controls>,
    mut player: Single<&mut Player>,
    mut gear: ResMut<Gear>,
    mut commands: Commands,
    mut exit: MessageWriter<AppExit>,
    mut done: Local<usize>,
    mut burst: Local<usize>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
) {
    let dir = std::env::var("BTF_LIVE").unwrap_or_default();
    // BTF_LIVE_FP: stay in first person, looking down at yourself.
    if std::env::var("BTF_LIVE_FP").is_ok() {
        controls.external = false;
        player.pitch = -0.1;
        gear.has_carbine = true;
        gear.item = if time.elapsed_secs() < 6.0 { Item::Carbine } else { Item::Pistol };
    } else {
        controls.external = true;
    }
    // BTF_LIVE_GEAR: lamp on, carbine then pistol in hand.
    if std::env::var("BTF_LIVE_GEAR").is_ok() {
        gear.flashlight = true;
        gear.has_carbine = true;
        gear.item = if time.elapsed_secs() < 6.0 { Item::Carbine } else { Item::Pistol };
    }
    // BTF_LIVE_WALK: walk in a slow circle from 3 s.
    if std::env::var_os("BTF_LIVE_WALK").is_some() && time.elapsed_secs() > 3.0 {
        keys.press(KeyCode::KeyW);
        player.yaw += time.delta_secs() * 0.5;
    }
    const AT: [f32; 4] = [2.0, 4.0, 8.0, 14.0];
    let t = time.elapsed_secs();
    // BTF_LIVE_BURST: six consecutive frames from 5 s (frame-to-frame jitter).
    if std::env::var_os("BTF_LIVE_BURST").is_some() && t >= 5.0 {
        player.yaw += 0.004;
        if *burst < 6 {
            let path = std::path::Path::new(&dir).join(format!("burst_{}.png", *burst));
            commands.spawn(Screenshot::primary_window()).observe(save_to_disk(path));
            *burst += 1;
        }
    }
    if *done < AT.len() && t >= AT[*done] {
        let path = std::path::Path::new(&dir).join(format!("live_{:02}s.png", AT[*done] as u32));
        commands.spawn(Screenshot::primary_window()).observe(save_to_disk(path));
        *done += 1;
    }
    if t > AT[AT.len() - 1] + 2.0 {
        exit.write(AppExit::Success);
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Dock {
    Free,
    Station,
    Derelict,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum FighterAt {
    Freighter,
    Free,
    Moon,
}

#[derive(Resource)]
struct Script {
    dir: std::path::PathBuf,
    frame: u32,
    docked: Dock,
    fighter: FighterAt,
    only: Option<String>,
}

#[derive(Clone, Copy, PartialEq)]
enum On {
    Colony,
    Freighter,
    Fighter,
    Station,
    Derelict,
    Moon,
}

#[derive(Clone)]
struct Pose {
    name: &'static str,
    on: On,
    mode: Mode,
    pos: Vec3,
    yaw: f32,
    pitch: f32,
    external: bool,
    aim: Vec2,
    dock: Dock,
    fighter: FighterAt,
    fighter_at: Option<Transform>,
    item: Item,
    light: bool,
    scan: Option<(&'static str, &'static str)>,
    ship_at: Option<Transform>,
    /// Put the player 30 m from the nearest tyrannosaur, facing it.
    face_dino: bool,
    /// Same, for the nearest serpent.
    face_snake: bool,
    body: crate::player::BodyType,
    orbit: Vec2,
}

const WARMUP: u32 = 360;
const PER_SHOT: u32 = 90;

fn poses() -> Vec<Pose> {
    use std::f32::consts::FRAC_PI_2;
    let b = Pose {
        name: "",
        on: On::Freighter,
        mode: Mode::Walking,
        pos: Vec3::ZERO,
        yaw: 0.0,
        pitch: 0.0,
        external: false,
        aim: Vec2::ZERO,
        dock: Dock::Free,
        fighter: FighterAt::Freighter,
        fighter_at: None,
        item: Item::Hands,
        light: false,
        scan: None,
        ship_at: Some(Transform::IDENTITY),
        face_dino: false,
        face_snake: false,
        body: crate::player::BodyType::Male,
        orbit: Vec2::ZERO,
    };
    let helm = Vec3::new(0.0, 0.0, -10.4);
    let seat = Vec3::new(0.0, 0.0, -1.95);
    let [gate_a, _] = gate_transforms();
    let st = Pose { on: On::Station, dock: Dock::Station, ship_at: None, ..b.clone() };
    let dr = Pose { on: On::Derelict, dock: Dock::Derelict, ship_at: None, light: true, ..b.clone() };
    let moon = Pose { on: On::Moon, fighter: FighterAt::Moon, ..b.clone() };
    let near_derelict = DERELICT_POS + Quat::from_rotation_y(0.4) * Vec3::new(520.0, 90.0, 260.0);
    let site = MOON_POS + Vec3::new(0.0, 1400.0, 0.0);
    use crate::player::BodyType;
    let col = Pose { on: On::Colony, ..moon.clone() };
    vec![
        Pose { name: "01_male", pos: Vec3::new(-1.0, 0.0, 6.0), yaw: FRAC_PI_2 + 0.3, pitch: -0.1, external: true, item: Item::Pistol, ..b.clone() },
        Pose { name: "02_female", pos: Vec3::new(-1.0, 0.0, 6.0), yaw: FRAC_PI_2 + 0.3, pitch: -0.1, external: true, body: BodyType::Female, ..b.clone() },
        Pose { name: "03_androgynous", pos: Vec3::new(-1.0, 0.0, 6.0), yaw: FRAC_PI_2 + 0.3, pitch: -0.1, external: true, body: BodyType::Androgynous, ..b.clone() },
        Pose { name: "04_fighter_on_freighter", on: On::Fighter, mode: Mode::Piloting, pos: seat, external: true, orbit: Vec2::new(0.9, -0.25), ..b.clone() },
        Pose {
            name: "05_fighter_arms_orbit",
            on: On::Fighter,
            mode: Mode::Piloting,
            pos: seat,
            external: true,
            orbit: Vec2::new(2.3, -0.3),
            fighter: FighterAt::Free,
            fighter_at: Some(Transform::from_xyz(300.0, 60.0, 400.0).looking_to(Vec3::new(-0.3, -0.05, -1.0), Vec3::Y)),
            ..b.clone()
        },
        Pose {
            name: "06_freighter",
            mode: Mode::Piloting,
            pos: helm,
            external: true,
            orbit: Vec2::new(-2.4, -0.3),
            ship_at: Some(Transform::from_xyz(0.0, 0.0, 0.0)),
            ..b.clone()
        },
        Pose {
            name: "07_station_approach",
            mode: Mode::Piloting,
            pos: helm,
            external: true,
            ship_at: Some(Transform::from_translation(STATION_POS + Vec3::new(60.0, 40.0, 900.0)).looking_at(STATION_POS + Vec3::new(0.0, 0.0, 300.0), Vec3::Y)),
            ..b.clone()
        },
        Pose { name: "08_concourse", pos: Vec3::new(-16.0, 0.0, 255.0), yaw: FRAC_PI_2 - 0.6, pitch: -0.05, external: true, body: BodyType::Female, ..st.clone() },
        Pose {
            name: "09_gate_alpha",
            mode: Mode::Piloting,
            pos: helm,
            external: true,
            ship_at: Some(Transform::from_translation(gate_a.translation + gate_a.rotation * Vec3::new(30.0, 10.0, -420.0)).looking_at(gate_a.translation, Vec3::Y)),
            ..b.clone()
        },
        Pose {
            name: "10_derelict_approach",
            mode: Mode::Piloting,
            pos: helm,
            external: true,
            ship_at: Some(Transform::from_translation(near_derelict).looking_at(DERELICT_POS, Vec3::Y)),
            ..b.clone()
        },
        Pose { name: "11_nave", pos: Vec3::new(14.0, 0.0, 0.0), yaw: FRAC_PI_2, pitch: 0.1, ..dr.clone() },
        Pose { name: "12_relic", pos: Vec3::new(-100.0, 0.0, 3.0), yaw: FRAC_PI_2 + 0.15, pitch: -0.15, external: true, ..dr.clone() },
        Pose {
            name: "20_moon_descent",
            on: On::Fighter,
            mode: Mode::Piloting,
            pos: seat,
            external: true,
            fighter: FighterAt::Free,
            fighter_at: Some(Transform::from_translation(site + Vec3::new(180.0, 60.0, 160.0)).looking_at(site + Vec3::new(40.0, 0.0, -20.0), Vec3::Y)),
            ..b.clone()
        },
        Pose { name: "21_colony_ship", pos: Vec3::new(20.0, 0.0, 5.0), yaw: -0.5, pitch: 0.1, external: true, item: Item::Pistol, ..moon.clone() },
        Pose { name: "22_skeletons", pos: Vec3::new(26.0, 0.0, -4.0), yaw: 0.2, pitch: -0.45, ..moon.clone() },
        Pose { name: "23_colony_cabin", pos: Vec3::new(0.5, 0.0, -2.0), yaw: 0.0, pitch: -0.05, ..col.clone() },
        Pose { name: "24_colony_armory", pos: Vec3::new(0.0, 0.0, 6.5), yaw: -FRAC_PI_2, pitch: -0.15, ..col.clone() },
        Pose { name: "25_razorback", pos: Vec3::ZERO, face_dino: true, external: true, item: Item::Pistol, ..moon.clone() },
        Pose { name: "26_razorback_fp", pos: Vec3::ZERO, face_dino: true, item: Item::Pistol, ..moon.clone() },
        Pose { name: "28_serpent", pos: Vec3::ZERO, face_snake: true, external: true, item: Item::Carbine, ..moon.clone() },
        Pose { name: "29_serpent_fp", pos: Vec3::ZERO, face_snake: true, item: Item::Carbine, ..moon.clone() },
        Pose { name: "30_bazaar", pos: Vec3::new(-40.0, 0.0, 262.0), yaw: 0.15, pitch: -0.05, external: true, ..st.clone() },
        Pose { name: "31_bazaar_fp", pos: Vec3::new(-42.5, 0.0, 228.0), yaw: 0.0, pitch: -0.05, ..st.clone() },
        Pose { name: "32_shop", pos: Vec3::new(-44.2, 0.0, 201.0), yaw: FRAC_PI_2, pitch: -0.1, ..st.clone() },
        Pose { name: "33_bazaar_door", pos: Vec3::new(-25.0, 0.0, 257.0), yaw: FRAC_PI_2, pitch: -0.05, ..st.clone() },
        Pose {
            name: "34_station_guns",
            mode: Mode::Piloting,
            pos: helm,
            external: true,
            ship_at: Some(Transform::from_translation(STATION_POS + Vec3::new(250.0, 180.0, -150.0)).looking_at(STATION_POS + Vec3::new(0.0, 60.0, -400.0), Vec3::Y)),
            ..b.clone()
        },
        Pose {
            name: "35_halved_ship",
            mode: Mode::Piloting,
            pos: helm,
            external: true,
            ship_at: Some(Transform::from_translation(crate::universe::WRECK_POS + Vec3::new(260.0, 60.0, 120.0)).looking_at(crate::universe::WRECK_POS, Vec3::Y)),
            ..b.clone()
        },
        Pose {
            name: "36_green_sphere",
            mode: Mode::Piloting,
            pos: helm,
            external: true,
            ship_at: Some(Transform::from_translation(crate::universe::WRECK_POS + Vec3::new(-100.0, 300.0, 600.0)).looking_at(crate::universe::WRECK_POS + Vec3::new(-130.0, 60.0, 100.0), Vec3::Y)),
            ..b.clone()
        },
        // The sphere opening fire: the freighter parked across its line of
        // sight to the wreck (it's already facing that way), camera off to
        // the side. Several frames, to catch a burst.
        Pose { name: "49_sphere_fire_a", mode: Mode::Piloting, pos: helm, external: true, ship_at: Some(sphere_line()), orbit: Vec2::new(1.25, 0.2), ..b.clone() },
        Pose { name: "49_sphere_fire_b", mode: Mode::Piloting, pos: helm, external: true, ship_at: Some(sphere_line()), orbit: Vec2::new(1.25, 0.2), ..b.clone() },
        Pose { name: "49_sphere_fire_c", mode: Mode::Piloting, pos: helm, external: true, ship_at: Some(sphere_line()), orbit: Vec2::new(1.25, 0.2), ..b.clone() },
        Pose { name: "49_sphere_fire_d", mode: Mode::Piloting, pos: helm, external: true, ship_at: Some(sphere_line()), orbit: Vec2::new(1.25, 0.2), ..b.clone() },
        Pose { name: "49_sphere_fire_e", mode: Mode::Piloting, pos: helm, external: true, ship_at: Some(sphere_line()), orbit: Vec2::new(1.25, 0.2), ..b.clone() },
        Pose { name: "49_sphere_fire_f", mode: Mode::Piloting, pos: helm, external: true, ship_at: Some(sphere_line()), orbit: Vec2::new(1.25, 0.2), ..b.clone() },
        Pose {
            name: "37_ice_world",
            mode: Mode::Piloting,
            pos: helm,
            external: true,
            ship_at: Some(Transform::from_translation(Vec3::new(42_000.0, 9_000.0, 28_000.0) + Vec3::new(-6000.0, 2000.0, -14000.0)).looking_at(Vec3::new(42_000.0, 9_000.0, 28_000.0), Vec3::Y)),
            ..b.clone()
        },
        Pose {
            name: "38_volcanic",
            mode: Mode::Piloting,
            pos: helm,
            external: true,
            ship_at: Some(Transform::from_translation(Vec3::new(-34_000.0, -7_000.0, 52_000.0) + Vec3::new(5000.0, 2000.0, -10000.0)).looking_at(Vec3::new(-34_000.0, -7_000.0, 52_000.0), Vec3::Y)),
            ..b.clone()
        },
        Pose { name: "39_grazers", pos: Vec3::new(-105.0, 0.0, 75.0), yaw: 0.8, pitch: -0.05, external: true, ..moon.clone() },
        Pose { name: "40_carbine_fp", pos: Vec3::new(-1.0, 0.0, 6.0), yaw: FRAC_PI_2, item: Item::Carbine, ..b.clone() },
        Pose { name: "41_carbine_3p", pos: Vec3::new(-1.0, 0.0, 6.0), yaw: FRAC_PI_2 + 0.3, external: true, item: Item::Carbine, ..b.clone() },
        Pose { name: "42_colony_flightdeck", pos: Vec3::new(0.0, 0.0, -9.0), yaw: 0.0, pitch: -0.1, ..col.clone() },
        Pose { name: "43_planet_horizon", pos: Vec3::new(0.0, 0.0, -60.0), yaw: 3.0, pitch: 0.05, external: true, ..moon.clone() },
        Pose { name: "44_guards", pos: Vec3::new(-26.0, 0.0, 250.0), yaw: FRAC_PI_2 + 2.2, pitch: -0.05, external: true, ..st.clone() },
        Pose { name: "45_freighter_guns", mode: Mode::Piloting, pos: helm, external: true, orbit: Vec2::new(2.6, -0.5), ship_at: Some(Transform::from_xyz(0.0, 0.0, 0.0)), ..b.clone() },
        Pose { name: "46_death_1", mode: Mode::Piloting, pos: helm, external: true, ship_at: Some(Transform::from_xyz(0.0, 0.0, 0.0)), ..b.clone() },
        Pose { name: "46_death_2", mode: Mode::Piloting, pos: helm, external: true, ship_at: Some(Transform::from_xyz(0.0, 0.0, 0.0)), ..b.clone() },
        Pose { name: "46_death_3", mode: Mode::Piloting, pos: helm, external: true, ship_at: Some(Transform::from_xyz(0.0, 0.0, 0.0)), ..b.clone() },
        Pose { name: "46_death_4", mode: Mode::Piloting, pos: helm, external: true, ship_at: Some(Transform::from_xyz(0.0, 0.0, 0.0)), ..b.clone() },
        Pose { name: "47_showroom", mode: Mode::Piloting, pos: helm, external: true, ship_at: Some(Transform::from_xyz(0.0, 0.0, 0.0)), ..b.clone() },
        Pose { name: "48_cargo_hold", pos: Vec3::new(1.5, 0.0, 4.0), yaw: -0.4, pitch: -0.15, ..b.clone() },
        Pose { name: "27_landed_fighter", pos: Vec3::new(-44.0, 0.0, 30.0), yaw: -2.0, pitch: 0.05, external: true, ..moon.clone() },
    ]
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn run_script(
    mut script: ResMut<Script>,
    mut controls: ResMut<Controls>,
    mut gear: ResMut<Gear>,
    (mut force_body, origin): (ResMut<crate::player::ForceBody>, Res<crate::origin::Origin>),
    colony: Single<Entity, With<crate::colony::ColonyShip>>,
    mut player: Single<(Entity, &mut Player, &mut Transform), (Without<Ship>, Without<StationDeck>, Without<Derelict>, Without<MoonDeck>, Without<Dino>)>,
    mut ships: Query<(Entity, &mut Ship, &mut Transform, &Airlock, Has<PlayerShip>), (Without<Station>, Without<Derelict>, Without<MoonDeck>, Without<Dino>)>,
    fighter: Single<Entity, With<Fighter>>,
    mut ports: Query<(Entity, &mut DockingPort, Has<Station>, Has<Derelict>, Has<MoonDeck>, Has<PlayerShip>)>,
    station_deck: Single<Entity, With<StationDeck>>,
    moon_deck: Single<Entity, With<MoonDeck>>,
    dinos: Query<(&Dino, &Transform), (Without<Player>, Without<Ship>)>,
    snakes: Query<&crate::snake::Snake>,
    mut commands: Commands,
    mut exit: MessageWriter<AppExit>,
) {
    controls.scripted = true;
    script.frame += 1;
    let f = script.frame;
    let fighter_e = *fighter;
    let freighter_e = ships.iter().find(|s| s.4).map(|s| s.0).unwrap();
    for (_, mut ship, _, _, _) in &mut ships {
        ship.thrust = Vec3::ZERO;
        if !ship.docked {
            ship.vel = Vec3::ZERO;
        }
    }
    if f < WARMUP {
        return;
    }
    let poses: Vec<Pose> = poses().into_iter().filter(|p| script.only.as_ref().is_none_or(|o| p.name.contains(o.as_str()))).collect();
    let idx = ((f - WARMUP) / PER_SHOT) as usize;
    let sub = (f - WARMUP) % PER_SHOT;
    let Some(pose) = poses.get(idx) else {
        exit.write(AppExit::Success);
        return;
    };
    let port_of = |ports: &Query<(Entity, &mut DockingPort, Has<Station>, Has<Derelict>, Has<MoonDeck>, Has<PlayerShip>)>, which: u8| {
        ports.iter().find(|p| match which {
            0 => p.2,
            1 => p.3,
            2 => p.4,
            _ => p.5,
        }).map(|p| p.0).unwrap()
    };

    // Freighter: free flight or one of the two ports.
    if pose.dock != script.docked {
        for (_, mut port, ..) in &mut ports {
            if port.occupant == Some(freighter_e) {
                port.occupant = None;
            }
        }
        let (_, mut ship, _, airlock, _) = ships.get_mut(freighter_e).unwrap();
        let airlock = *airlock;
        match pose.dock {
            Dock::Free => {
                commands.entity(freighter_e).remove::<ChildOf>();
                ship.docked = false;
            }
            d => {
                let owner = port_of(&ports, if d == Dock::Station { 0 } else { 1 });
                let (_, mut port, ..) = ports.get_mut(owner).unwrap();
                dock_now(&mut commands, freighter_e, owner, &mut port, &airlock);
                ship.docked = true;
            }
        }
        script.docked = pose.dock;
    }
    // Fighter: on the freighter, free, or landed on the moon.
    if pose.fighter != script.fighter || pose.fighter == FighterAt::Free {
        for (_, mut port, ..) in &mut ports {
            if port.occupant == Some(fighter_e) {
                port.occupant = None;
            }
        }
        let (_, mut ship, mut tf, airlock, _) = ships.get_mut(fighter_e).unwrap();
        let airlock = *airlock;
        match pose.fighter {
            FighterAt::Free => {
                commands.entity(fighter_e).remove::<ChildOf>();
                ship.docked = false;
                if let Some(at) = pose.fighter_at {
                    *tf = at;
                }
            }
            FighterAt::Freighter => {
                let (_, mut port, ..) = ports.get_mut(freighter_e).unwrap();
                dock_now(&mut commands, fighter_e, freighter_e, &mut port, &airlock);
                ship.docked = true;
            }
            FighterAt::Moon => {
                // Landed on the site, left of the colony ship.
                commands.entity(fighter_e).insert((ChildOf(port_of(&ports, 2)), Transform::from_xyz(-30.0, 0.0, 40.0)));
                ship.docked = true;
            }
        }
        script.fighter = pose.fighter;
    }
    if pose.dock == Dock::Free {
        if let (Some(at), Ok((_, mut ship, mut tf, _, _))) = (pose.ship_at, ships.get_mut(freighter_e)) {
            *tf = at;
            tf.translation -= origin.0;
            if pose.external && pose.on == On::Freighter {
                ship.thrust = Vec3::new(0.0, 0.0, -1.0);
            }
        }
    }

    let (player_e, ref mut p, ref mut tf) = *player;
    let parent = match pose.on {
        On::Freighter => freighter_e,
        On::Fighter => fighter_e,
        On::Station => *station_deck,
        On::Derelict => port_of(&ports, 1),
        On::Moon => *moon_deck,
        On::Colony => *colony,
    };
    commands.entity(player_e).insert(ChildOf(parent));
    let (mut pos, mut yaw) = (pose.pos, pose.yaw);
    if pose.face_snake {
        if let Some(s) = snakes.iter().find(|s| s.state != crate::snake::SnakeState::Dead) {
            let head = Vec3::new(s.head.x, 0.0, s.head.y);
            let side = Quat::from_rotation_y(s.heading) * Vec3::new(-1.0, 0.0, -0.6).normalize();
            pos = head + side * 16.0;
            let to = head - pos;
            yaw = (-to.x).atan2(-to.z);
        }
    }
    if pose.face_dino {
        if let Some((_, dtf)) = dinos.iter().find(|(d, _)| d.state != crate::trex::DinoState::Dead) {
            let head = dtf.translation + dtf.rotation * Vec3::new(0.0, 0.0, -6.0);
            let side = dtf.rotation * Vec3::new(-1.0, 0.0, -0.4).normalize();
            pos = Vec3::new(head.x, 0.0, head.z) + side * 24.0;
            let to = head - pos;
            yaw = (-to.x).atan2(-to.z);
        }
    }
    p.mode = pose.mode;
    p.seat = pos;
    p.yaw = yaw;
    p.body_yaw = yaw + if pose.item == Item::Hands { 0.8 } else { 0.0 };
    p.pitch = pose.pitch;
    p.moving = if pose.external && pose.mode == Mode::Walking { 1.0 } else { 0.0 };
    p.bob = 0.9;
    tf.translation = pos;
    controls.external = pose.external;
    controls.aim = pose.aim;
    controls.orbit = pose.orbit;
    force_body.0 = Some(pose.body);
    gear.item = pose.item;
    gear.flashlight = pose.light;
    gear.result = pose.scan.map(|(t, bd)| (t.to_string(), bd.to_string(), 5.0));
    if sub == PER_SHOT - 25 {
        let path = script.dir.join(format!("{}.png", pose.name));
        commands.spawn(Screenshot::primary_window()).observe(save_to_disk(path));
    }
}

/// BTF_DUMP_SKIN: print the bounds the renderer uses for skinned meshes.
pub fn dump_skins(
    time: Res<Time>,
    mut done: Local<bool>,
    q: Query<(Entity, &bevy::camera::primitives::Aabb, &GlobalTransform, &ViewVisibility, &InheritedVisibility, Option<&Name>), With<bevy::mesh::skinning::SkinnedMesh>>,
    parents: Query<&ChildOf>,
    names: Query<&Name>,
) {
    if *done || time.elapsed_secs() < 6.0 || std::env::var_os("BTF_DUMP_SKIN").is_none() {
        return;
    }
    *done = true;
    for (e, aabb, gt, vv, iv, name) in q.iter().take(8) {
        let up: Vec<String> = parents.iter_ancestors(e).take(4).filter_map(|a| names.get(a).ok().map(|n| n.to_string())).collect();
        println!("SKIN {:?} {:?} center={:?} half={:?} pos={:?} scale={:?} view={} inherited={} up={:?}", e, name, aabb.center, aabb.half_extents, gt.translation(), gt.scale(), vv.get(), iv.get(), up);
    }
}

/// BTF_DUMP_MODEL: where did imported model meshes end up?
pub fn dump_models(
    time: Res<Time>,
    mut done: Local<bool>,
    q: Query<(&Name, &GlobalTransform, &ViewVisibility, Option<&bevy::camera::primitives::Aabb>)>,
    kids: Query<(&ChildOf, &Mesh3d, &GlobalTransform, &ViewVisibility, Option<&bevy::camera::primitives::Aabb>, &MeshMaterial3d<StandardMaterial>)>,
    names: Query<&Name>,
    meshes: Res<Assets<Mesh>>,
) {
    if !*done && time.elapsed_secs() >= 6.0 && std::env::var_os("BTF_DUMP_MODEL").is_some() {
        for (p, m, gt, vv, aabb, mat) in &kids {
            if names.get(p.parent()).is_ok_and(|n| n.as_str() == "model") {
                let info = meshes.get(&m.0).map(|m| (m.count_vertices(), m.indices().map(|i| i.len())));
                println!("MODELMESH pos={:?} view={} aabb={:?} mesh={:?} mat={:?}", gt.translation(), vv.get(), aabb.map(|a| (a.center, a.half_extents)), info, mat.0.id());
            }
        }
    }
    if *done || time.elapsed_secs() < 6.0 || std::env::var_os("BTF_DUMP_MODEL").is_none() {
        return;
    }
    *done = true;
    for (n, gt, vv, aabb) in &q {
        if n.as_str().starts_with("model") {
            println!("MODEL {} pos={:?} scale={:?} view={} aabb={:?}", n, gt.translation(), gt.scale(), vv.get(), aabb.map(|a| (a.center, a.half_extents)));
        }
    }
}

/// BTF_DUMP_CAM: where the camera and its ancestors are, now and then.
pub fn dump_cam(time: Res<Time>, mut n: Local<u32>, cam: Query<(Entity, &GlobalTransform), With<crate::player::PlayerCamera>>, parents: Query<&ChildOf>, globals: Query<(&GlobalTransform, Option<&Name>)>) {
    if std::env::var_os("BTF_DUMP_CAM").is_none() || time.elapsed_secs() < 1.0 + *n as f32 {
        return;
    }
    *n += 1;
    for (e, g) in &cam {
        let chain: Vec<String> = parents.iter_ancestors(e).map(|a| globals.get(a).map(|(g, n)| format!("{}:{:.0}", n.map(|n| n.as_str()).unwrap_or("?"), g.translation().y)).unwrap_or_default()).collect();
        println!("CAM t={:.1} y={:.1} chain={:?}", time.elapsed_secs(), g.translation().y, chain);
    }
}

/// BTF_CLEAN: no HUD at all (for clean screenshots).
fn clean_ui(mut q: Query<&mut Visibility, (With<Node>, Without<ChildOf>)>) {
    for mut v in &mut q {
        v.set_if_neq(Visibility::Hidden);
    }
}

/// Between the green sphere and the wreck, facing the sphere.
fn sphere_line() -> Transform {
    let globe = crate::universe::WRECK_POS + Vec3::new(-260.0, 140.0, 180.0);
    let to_wreck = (crate::universe::WRECK_POS - globe).normalize();
    Transform::from_translation(globe + to_wreck * 170.0).looking_at(globe, Vec3::Y)
}
