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
        if std::env::var_os("BTF_SWIMTEST").is_some() {
            app.add_systems(Update, swim_test.before(crate::player::PlayerSet));
        }
        if std::env::var_os("BTF_HERE").is_some() {
            app.add_systems(Update, stand_here.before(crate::player::PlayerSet));
        }
        if std::env::var_os("BTF_SWIMTOUR").is_some() {
            app.add_systems(Update, swim_tour.before(crate::player::PlayerSet));
        }
        if std::env::var_os("BTF_STUDIOFIRE").is_some() {
            app.add_systems(Update, studio_fire.before(crate::player::PlayerSet));
        }
        if std::env::var_os("BTF_STATION").is_some() {
            app.add_systems(Update, station_test.before(crate::player::PlayerSet));
        }
        if std::env::var_os("BTF_RACKCAM").is_some() {
            app.add_systems(Update, rack_cam.before(crate::player::PlayerSet));
        }
        if std::env::var_os("BTF_PLANETCOUNT").is_some() {
            app.add_systems(Update, planet_count);
        }
        if std::env::var_os("BTF_GOD").is_some() {
            app.add_systems(PostUpdate, god);
        }
        if std::env::var_os("BTF_DUEL").is_some() {
            app.add_systems(Update, duel.before(crate::player::PlayerSet));
        }
        if std::env::var_os("BTF_ROCKTEST").is_some() {
            app.add_systems(Update, rock_test.before(crate::player::PlayerSet));
        }
        if std::env::var_os("BTF_GLOBEVIEW").is_some() {
            app.add_systems(PostUpdate, globe_view.before(bevy::transform::TransformSystems::Propagate));
        }
        if std::env::var_os("BTF_SHIPVIEW").is_some() {
            app.add_systems(PostUpdate, ship_view.before(bevy::transform::TransformSystems::Propagate));
        }
        if std::env::var_os("BTF_CLEAN").is_some() {
            app.add_systems(PostUpdate, clean_ui);
        }
        app.add_systems(PostUpdate, (dump_skins, dump_models, dump_cam, dump_traffic, dump_counts, dump_fps, dump_jitter, dump_frames, dump_mesh_owners, dump_dirty, dump_stand, dump_shiprest, dump_cross, walk_log, dump_airlock, dump_deck, dock_test, dock_vis).after(bevy::camera::visibility::VisibilitySystems::CheckVisibility));
        app.add_systems(PostUpdate, dump_mem);
        app.add_systems(PostUpdate, dock_cam.after(bevy::transform::TransformSystems::Propagate).before(bevy::camera::visibility::VisibilitySystems::CheckVisibility));
        app.add_systems(PostUpdate, watch_remote.after(bevy::transform::TransformSystems::Propagate).before(bevy::camera::visibility::VisibilitySystems::CheckVisibility));
        app.add_systems(PostUpdate, fauna_cam.after(bevy::transform::TransformSystems::Propagate).before(bevy::camera::visibility::VisibilitySystems::CheckVisibility));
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
    mut menu: ResMut<crate::settings::Menu>,
) {
    let dir = std::env::var("BTF_LIVE").unwrap_or_default();
    // BTF_LIVE_MENU: the settings menu open from 3 s.
    if std::env::var_os("BTF_LIVE_MENU").is_some() && time.elapsed_secs() > 3.0 {
        menu.open = true;
    }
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
        controls.grabbed = true;
        // (BTF_WALK_STRAIGHT: run in a straight line instead.)
        if std::env::var_os("BTF_WALK_STRAIGHT").is_some() {
            keys.press(KeyCode::ShiftLeft);
        } else {
            player.yaw += time.delta_secs() * 0.5;
        }
    }
    const AT: [f32; 4] = [2.0, 4.0, 8.0, 14.0];
    let t = time.elapsed_secs();
    // BTF_LIVE_BURST: six consecutive frames from 5 s (frame-to-frame jitter).
    let burst_at = std::env::var("BTF_BURST_AT").ok().and_then(|v| v.parse::<f32>().ok()).unwrap_or(5.0);
    if std::env::var_os("BTF_LIVE_BURST").is_some() && t >= burst_at {
        // (BTF_BURST_STILL: don't turn while shooting the burst.)
        if std::env::var_os("BTF_BURST_STILL").is_none() {
            player.yaw += 0.004;
        }
        if *burst < 6 {
            let path = std::path::Path::new(&dir).join(format!("burst_{}.png", *burst));
            commands.spawn(Screenshot::primary_window()).observe(save_to_disk(path));
            *burst += 1;
        }
    }
    // (BTF_LIVE_AT="20,30,40": other times.)
    let at: Vec<f32> = std::env::var("BTF_LIVE_AT").ok().map(|v| v.split(',').filter_map(|x| x.trim().parse().ok()).collect()).filter(|v: &Vec<f32>| !v.is_empty()).unwrap_or_else(|| AT.to_vec());
    if *done < at.len() && t >= at[*done] {
        let path = std::path::Path::new(&dir).join(format!("live_{:02}s.png", at[*done] as u32));
        commands.spawn(Screenshot::primary_window()).observe(save_to_disk(path));
        *done += 1;
    }
    if t > at[at.len() - 1] + 2.0 {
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
        println!("CAM t={:.1} at={:.1?} chain={:?}", time.elapsed_secs(), g.translation(), chain);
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

/// BTF_SHIPVIEW=<n>: hold traffic ship n still and put the camera on it from
/// three-quarters ahead (for looking at hull designs).
pub fn ship_view(
    mut traffic: Query<(&mut crate::universe::Traffic, &Transform, &crate::gear::Scannable), Without<crate::player::PlayerCamera>>,
    mut cam: Single<(&mut Transform, &ChildOf), (With<crate::player::PlayerCamera>, Without<crate::universe::Traffic>)>,
    globals: Query<&GlobalTransform, Without<crate::universe::Traffic>>,
) {
    let Some(n) = std::env::var("BTF_SHIPVIEW").ok().and_then(|v| v.parse::<usize>().ok()) else { return };
    let mut list: Vec<_> = traffic.iter_mut().collect();
    if std::env::var_os("BTF_SHIPVIEW_MOVE").is_none() {
        for (t, ..) in list.iter_mut() {
            t.hold();
        }
    }
    let Some((_, t, s)) = list.get(n % list.len().max(1)) else { return };
    // This frame's position (its GlobalTransform is still last frame's).
    let gt = GlobalTransform::from(**t);
    let (ref mut tf, parent) = *cam;
    let Ok(pgt) = globals.get(parent.parent()) else { return };
    let d = s.radius * 1.0 + 6.0;
    let eye = gt.transform_point(Vec3::new(d * 0.7, d * 0.35, -d * 0.7));
    let look = gt.translation();
    let local = pgt.affine().inverse();
    tf.translation = local.transform_point3(eye);
    tf.rotation = pgt.rotation().inverse() * Transform::from_translation(eye).looking_at(look, gt.up()).rotation;
}

/// BTF_DUMP_TRAFFIC: per-frame position of the first traffic ship relative to the camera.
pub fn dump_traffic(time: Res<Time>, t: Query<&GlobalTransform, With<crate::universe::Traffic>>, cam: Query<&GlobalTransform, With<crate::player::PlayerCamera>>) {
    if std::env::var_os("BTF_DUMP_TRAFFIC").is_none() || time.elapsed_secs() < 6.0 || time.elapsed_secs() > 6.3 {
        return;
    }
    if let (Some(a), Some(c)) = (t.iter().next(), cam.iter().next()) {
        let d = a.translation() - c.translation();
        println!("TR dt={:.4} rel={:.4} {:.4} {:.4} rot={:?}", time.delta_secs(), d.x, d.y, d.z, a.rotation());
    }
}

/// BTF_GLOBEVIEW=1: camera on the green sphere, three-quarters from the front.
pub fn globe_view(
    globe: Query<&GlobalTransform, With<crate::universe::Globe>>,
    mut cam: Single<(&mut Transform, &ChildOf), With<crate::player::PlayerCamera>>,
    globals: Query<&GlobalTransform, Without<crate::universe::Globe>>,
) {
    let Ok(gt) = globe.single() else { return };
    let (ref mut tf, parent) = *cam;
    let Ok(pgt) = globals.get(parent.parent()) else { return };
    let eye = gt.transform_point(Vec3::new(70.0, 35.0, -110.0));
    tf.translation = pgt.affine().inverse().transform_point3(eye);
    tf.rotation = pgt.rotation().inverse() * Transform::from_translation(eye).looking_at(gt.translation(), Vec3::Y).rotation;
}

/// BTF_DUMP_COUNTS: how much is in the world (for finding frame-rate costs).
pub fn dump_counts(
    time: Res<Time>,
    all: Query<Entity>,
    meshes: Query<&InheritedVisibility, With<Mesh3d>>,
    skinned: Query<&InheritedVisibility, With<bevy::mesh::skinning::SkinnedMesh>>,
    players: Query<(), With<AnimationPlayer>>,
    points: Query<&PointLight>,
    colliders: Query<(&crate::physics::Collider, Has<ChildOf>)>,
    spots: Query<&SpotLight>,
    rigs: Query<(), With<crate::rig::RigModel>>,
    mut done: Local<bool>,
) {
    if std::env::var_os("BTF_DUMP_COUNTS").is_none() || *done || time.elapsed_secs() < 14.0 {
        return;
    }
    *done = true;
    let vis = meshes.iter().filter(|v| v.get()).count();
    let svis = skinned.iter().filter(|v| v.get()).count();
    let shadow_pts = points.iter().filter(|p| p.shadows_enabled).count();
    {
        let owners: std::collections::HashSet<Entity> = colliders.iter().map(|c| c.0.owner).collect();
        println!("COLLIDERS {} owners {} parented {}", colliders.iter().count(), owners.len(), colliders.iter().filter(|c| c.1).count());
    }
    println!(
        "COUNTS entities {} meshes {} (visible {}) skinned {} (visible {}) anim players {} rigs {} point lights {} (shadowed {}) spots {}",
        all.iter().count(), meshes.iter().count(), vis, skinned.iter().count(), svis, players.iter().count(), rigs.iter().count(), points.iter().count(), shadow_pts, spots.iter().count()
    );
}

/// BTF_DUMP_MEM: what the mesh and image assets weigh.
pub fn dump_mem(time: Res<Time>, mut done: Local<bool>, meshes: Res<Assets<Mesh>>, images: Res<Assets<Image>>, users: Query<(Entity, &Mesh3d)>, parents: Query<&ChildOf>, names: Query<&Name>, casters: Query<(), With<bevy::light::NotShadowCaster>>) {
    if std::env::var_os("BTF_DUMP_MEM").is_none() || *done || time.elapsed_secs() < 14.0 {
        return;
    }
    *done = true;
    let (mut n, mut verts, mut idx, mut big) = (0usize, 0usize, 0usize, Vec::new());
    for (id, m) in meshes.iter() {
        n += 1;
        let v = m.count_vertices();
        let i = m.indices().map(|i| i.len()).unwrap_or(0);
        verts += v;
        idx += i;
        big.push((v, id));
    }
    big.sort_by(|a, b| b.0.cmp(&a.0));
    for (v, id) in big.iter().take(12) {
        for (e, m) in &users {
            if m.0.id() == *id {
                let path: Vec<String> = std::iter::once(e).chain(parents.iter_ancestors(e)).filter_map(|x| names.get(x).ok().map(|n| n.as_str().to_string())).collect();
                println!("BIGMESH {v} verts {e:?} shadow={} {:?}", !casters.contains(e), path);
            }
        }
    }
    let (mut ni, mut bytes) = (0usize, 0usize);
    let mut ims = Vec::new();
    for (id, im) in images.iter() {
        ni += 1;
        // Sized from the descriptor (an image whose data lives only on the GPU has none here).
        let d = &im.texture_descriptor;
        let px = d.size.width as usize * d.size.height as usize * d.size.depth_or_array_layers as usize;
        let bpp = d.format.block_copy_size(None).unwrap_or(4) as usize;
        let b = px * bpp * if d.mip_level_count > 1 { 4 } else { 3 } / 3;
        bytes += b;
        ims.push((b >> 20, im.width(), im.height(), im.texture_descriptor.size.depth_or_array_layers, im.texture_descriptor.mip_level_count, format!("{:?}", im.texture_descriptor.format), id));
    }
    ims.sort_by(|a, b| b.0.cmp(&a.0));
    for i in ims.iter().take(25) {
        println!("IMG {} MB {}x{} layers {} mips {} {} {:?}", i.0, i.1, i.2, i.3, i.4, i.5, i.6);
    }
    let mut hist = std::collections::BTreeMap::new();
    for (v, _) in &big {
        *hist.entry(*v).or_insert(0usize) += 1;
    }
    let mut common: Vec<_> = hist.into_iter().collect();
    common.sort_by(|a, b| (b.0 * b.1).cmp(&(a.0 * a.1)));
    println!("MEM meshes {n} verts {verts} indices {idx}; images {ni} bytes {} MB; biggest {:?}; heaviest vertex counts (verts x meshes) {:?}", bytes >> 20, &big.iter().take(5).map(|x| x.0).collect::<Vec<_>>(), &common[..common.len().min(8)]);
}

/// BTF_DUMP_FPS: average frames per second between 20 s and 30 s.
pub fn dump_fps(time: Res<Time<Real>>, mut n: Local<u32>, mut from: Local<f32>) {
    if std::env::var_os("BTF_DUMP_FPS").is_none() {
        return;
    }
    // (Wall-clock: game time is capped per frame, and stalls when it's slow.)
    let t = time.elapsed_secs();
    if t < 25.0 {
        return;
    }
    if *from == 0.0 {
        *from = t;
    }
    *n += 1;
    if t - *from > 10.0 {
        println!("FPS {:.1}", *n as f32 / (t - *from));
        *n = 0;
        *from = t;
    }
}

/// BTF_DUMP_JITTER: how much the nearest traffic ships wobble on screen.
/// Between 15 s and 25 s, each ship's direction from the camera (in camera
/// space) is tracked; a ship that shakes shows second differences that keep
/// flipping sign. Prints the mean and max wobble (degrees) and the share of
/// frames where it reversed.
pub fn dump_jitter(
    time: Res<Time>,
    cam: Query<&GlobalTransform, With<crate::player::PlayerCamera>>,
    ships: Query<(Entity, &GlobalTransform), With<crate::universe::Traffic>>,
    mut hist: Local<std::collections::HashMap<Entity, Vec<Vec3>>>,
    mut times: Local<std::collections::HashMap<Entity, Vec<(f32, f32, Vec3)>>>,
    names: Query<&crate::gear::Scannable>,
    mut done: Local<bool>,
) {
    if std::env::var_os("BTF_DUMP_JITTER").is_none() || *done {
        return;
    }
    let t = time.elapsed_secs();
    let Some(c) = cam.iter().next() else { return };
    if t > 15.0 && t < 25.0 {
        let inv = c.affine().inverse();
        let mut near: Vec<(f32, Entity, Vec3)> = ships.iter().map(|(e, g)| (g.translation().distance(c.translation()), e, inv.transform_point3(g.translation()))).collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (dist, e, v) in near.into_iter().take(4) {
            hist.entry(e).or_default().push(v.normalize_or_zero());
            // Also: where it is relative to the camera, against time.
            times.entry(e).or_default().push((t, dist, v));
        }
    }
    if t >= 25.0 {
        *done = true;
        for (e, h) in hist.iter() {
            if h.len() < 10 {
                continue;
            }
            let d: Vec<Vec3> = h.windows(3).map(|w| w[2] - 2.0 * w[1] + w[0]).collect();
            let mags: Vec<f32> = d.iter().map(|v| v.length().to_degrees()).collect();
            let flips = d.windows(2).filter(|w| w[0].dot(w[1]) < 0.0 && w[0].length() > 1e-5).count();
            let mean = mags.iter().sum::<f32>() / mags.len() as f32;
            let max = mags.iter().cloned().fold(0.0, f32::max);
            let step = h.windows(2).map(|w| (w[1] - w[0]).length().to_degrees()).sum::<f32>() / (h.len() - 1) as f32;
            // Against time: residual from a straight line through each
            // 5-sample window (smooth motion fits; shaking doesn't).
            let tv = &times[e];
            let mut res = 0.0;
            let mut nres = 0;
            for w in tv.windows(5) {
                let t0 = w[2].0;
                let (mut st, mut stt, mut sp, mut stp) = (0.0, 0.0, Vec3::ZERO, Vec3::ZERO);
                for (tt, _, p) in w {
                    let x = tt - t0;
                    st += x;
                    stt += x * x;
                    sp += *p;
                    stp += *p * x;
                }
                let n = 5.0;
                let slope = (stp * n - sp * st) / (stt * n - st * st).max(1e-9);
                let icpt = (sp - slope * st) / n;
                let fit = icpt; // at t0
                res += (w[2].2 - fit).length() / w[2].1.max(1.0);
                nres += 1;
            }
            let title = names.get(*e).map(|s| s.title.clone()).unwrap_or_default();
            println!("  {title} dist {:.0} m, time-residual {:.5} deg", tv[0].1, (res / nres.max(1) as f32).to_degrees());
            println!("JITTER {e:?} frames {} move/frame {step:.4} wobble mean {mean:.5} max {max:.5} reversals {:.0}%", h.len(), flips as f32 * 100.0 / d.len().max(1) as f32);
        }
    }
}

/// BTF_DUMP_FRAMES: frame-time spread between 15 s and 25 s, and when the
/// slow frames happened (to find what makes them).
pub fn dump_frames(time: Res<Time<Real>>, mut v: Local<Vec<(f32, f32)>>, mut done: Local<bool>) {
    if std::env::var_os("BTF_DUMP_FRAMES").is_none() || *done {
        return;
    }
    let t = time.elapsed_secs();
    if t > 15.0 && t < 25.0 {
        v.push((t, time.delta_secs() * 1000.0));
    }
    if t >= 25.0 {
        *done = true;
        let mut d: Vec<f32> = v.iter().map(|x| x.1).collect();
        d.sort_by(f32::total_cmp);
        let q = |p: f32| d[((d.len() - 1) as f32 * p) as usize];
        println!("FRAMES n {} median {:.1} ms  p90 {:.1}  p99 {:.1}  max {:.1}", d.len(), q(0.5), q(0.9), q(0.99), q(1.0));
        let med = q(0.5);
        let slow: Vec<String> = v.iter().filter(|x| x.1 > med * 1.6).map(|x| format!("{:.2}:{:.0}", x.0, x.1)).collect();
        println!("SLOW ({}) {}", slow.len(), slow.join(" "));
    }
}

/// BTF_DUMP_MESHOWNERS: visible meshes, grouped by their top ancestor.
pub fn dump_mesh_owners(
    time: Res<Time>,
    mut done: Local<bool>,
    meshes: Query<(Entity, &ViewVisibility), With<Mesh3d>>,
    parents: Query<&ChildOf>,
    names: Query<(Option<&Name>, Option<&crate::gear::Scannable>, Has<crate::universe::Traffic>, Has<crate::ship::Ship>)>,
) {
    if std::env::var_os("BTF_DUMP_MESHOWNERS").is_none() || *done || time.elapsed_secs() < 20.0 {
        return;
    }
    *done = true;
    let mut by: std::collections::HashMap<Entity, usize> = std::collections::HashMap::new();
    for (e, v) in &meshes {
        if !v.get() {
            continue;
        }
        let root = parents.iter_ancestors(e).last().unwrap_or(e);
        *by.entry(root).or_default() += 1;
    }
    let mut v: Vec<_> = by.into_iter().collect();
    v.sort_by(|a, b| b.1.cmp(&a.1));
    println!("MESHOWNERS roots {}", v.len());
    for (root, n) in v.iter().take(15) {
        let (name, scan, traffic, ship) = names.get(*root).unwrap_or((None, None, false, false));
        println!("  {n:6} {root:?} {:?} {:?} traffic={traffic} ship={ship}", name.map(|n| n.as_str()), scan.map(|s| s.title.as_str()));
    }
}

/// BTF_DUMP_DIRTY: which top-level objects had their transform written this
/// frame (each one re-propagates everything under it), with subtree sizes.
pub fn dump_dirty(
    time: Res<Time>,
    mut done: Local<bool>,
    roots: Query<(Entity, Ref<Transform>, Option<&Name>), Without<ChildOf>>,
    tree: Query<&Children>,
) {
    if std::env::var_os("BTF_DUMP_DIRTY").is_none() || *done || time.elapsed_secs() < 20.0 {
        return;
    }
    *done = true;
    let mut v: Vec<(usize, String)> = roots
        .iter()
        .filter(|r| r.1.is_changed())
        .map(|(e, _, n)| (tree.iter_descendants(e).count(), format!("{e:?} {:?}", n.map(|n| n.as_str()))))
        .collect();
    v.sort_by(|a, b| b.0.cmp(&a.0));
    println!("DIRTY roots {} total descendants {}", v.len(), v.iter().map(|x| x.0).sum::<usize>());
    for (n, s) in v.iter().take(12) {
        println!("  {n:6} {s}");
    }
}

/// BTF_DUMP_STAND: while you stand still (10-16 s), how much the camera
/// moves relative to the ground under you and in the world (per frame,
/// second differences: shaking shows up as large ones).
pub fn dump_stand(
    time: Res<Time>,
    mut done: Local<bool>,
    mut hist: Local<Vec<(Vec3, Vec3, Vec3)>>,
    cam: Query<&GlobalTransform, With<crate::player::PlayerCamera>>,
    player: Query<(&ChildOf, &Transform), With<crate::player::Player>>,
    globals: Query<&GlobalTransform>,
) {
    if std::env::var_os("BTF_DUMP_STAND").is_none() || *done {
        return;
    }
    let t = time.elapsed_secs();
    let (Some(c), Some((parent, ptf))) = (cam.iter().next(), player.iter().next()) else { return };
    let Ok(ground) = globals.get(parent.parent()) else { return };
    if t > 10.0 && t < 16.0 {
        // The camera's position on the ground, and a point 10 m ahead on the
        // ground as the camera sees it (its rotation shows in that).
        let local = ground.affine().inverse().transform_point3(c.translation());
        let ahead = c.affine().inverse().transform_point3(ground.transform_point(Vec3::new(0.0, 0.0, -10.0)));
        hist.push((local, ahead, ptf.translation));
    }
    if t >= 16.0 {
        *done = true;
        let sd = |f: &dyn Fn(&(Vec3, Vec3, Vec3)) -> Vec3| {
            let v: Vec<Vec3> = hist.iter().map(f).collect();
            let d: Vec<f32> = v.windows(3).map(|w| (w[2] - 2.0 * w[1] + w[0]).length()).collect();
            (d.iter().sum::<f32>() / d.len().max(1) as f32, d.iter().cloned().fold(0.0, f32::max))
        };
        let (lm, lx) = sd(&|h| h.0);
        let (wm, wx) = sd(&|h| h.1);
        let (pm, px) = sd(&|h| h.2);
        // Height (y) alone, frame to frame, while walking: should be smooth.
        let ys: Vec<f32> = hist.iter().map(|h| h.2.y).collect();
        let dy: Vec<f32> = ys.windows(3).map(|w| (w[2] - 2.0 * w[1] + w[0]).abs()).collect();
        let flips = dy.len();
        println!("STAND-Y height 2nd-diff mean {:.5} max {:.5} (n {flips}) y range {:.3}..{:.3}", dy.iter().sum::<f32>() / dy.len().max(1) as f32, dy.iter().cloned().fold(0.0, f32::max), ys.iter().cloned().fold(f32::MAX, f32::min), ys.iter().cloned().fold(f32::MIN, f32::max));
        println!("STAND frames {} cam-vs-ground mean {lm:.5} max {lx:.5} | ground-in-view mean {wm:.5} max {wx:.5} | player-local mean {pm:.5} max {px:.5} | at {:?}", hist.len(), hist.last().map(|h| h.1));
    }
}

/// BTF_DUMP_SHIPREST: after a BTF_HOVER_DROP, how much your ship moves
/// relative to the world under it (20-30 s): a resting ship should be still.
pub fn dump_shiprest(
    time: Res<Time>,
    mut done: Local<bool>,
    mut hist: Local<Vec<Vec3>>,
    ship: Query<(&GlobalTransform, &crate::ship::Ship), With<crate::ship::PlayerShip>>,
    surfaces: Query<(&GlobalTransform, &crate::moon::Surface)>,
) {
    let Some(w) = std::env::var("BTF_DUMP_SHIPREST").ok().and_then(|v| v.parse::<u8>().ok()) else { return };
    if *done {
        return;
    }
    let t = time.elapsed_secs();
    let (Some((sg, sh)), Some((g, _))) = (ship.iter().next(), surfaces.iter().find(|s| s.1.world == w)) else { return };
    if t > 20.0 && t < 30.0 {
        hist.push(g.affine().inverse().transform_point3(sg.translation()));
        if hist.len() % 20 == 0 {
            println!("REST t {t:.1} local {:?} vel {:?} docked {}", hist.last().unwrap(), sh.vel, sh.docked);
        }
    }
    if t >= 30.0 {
        *done = true;
        let d: Vec<f32> = hist.windows(3).map(|w| (w[2] - 2.0 * w[1] + w[0]).length()).collect();
        println!("SHIPREST frames {} jitter mean {:.5} max {:.5}", hist.len(), d.iter().sum::<f32>() / d.len().max(1) as f32, d.iter().cloned().fold(0.0, f32::max));
    }
}

/// BTF_DUMP_CROSS: each time you're handed to another ground patch, and how
/// far your world position jumped in that frame.
pub fn dump_cross(
    mut last: Local<Option<(Entity, Vec3)>>,
    player: Query<(&ChildOf, &GlobalTransform), With<crate::player::Player>>,
) {
    if std::env::var_os("BTF_DUMP_CROSS").is_none() {
        return;
    }
    let Some((parent, gt)) = player.iter().next() else { return };
    let now = (parent.parent(), gt.translation());
    if let Some((e, p)) = *last {
        if e != now.0 {
            println!("CROSS {:?} -> {:?} jump {:.3} m", e, now.0, p.distance(now.1));
        }
    }
    *last = Some(now);
}

/// BTF_WALKLOG: every frame you're on foot, anything odd about how you
/// moved (in the universe's frame): a step much longer than walking could
/// make, a heading change the mouse didn't make, a change of patch; and
/// every half second a summary line.
#[allow(clippy::type_complexity)]
pub fn walk_log(
    time: Res<Time>,
    origin: Res<crate::origin::Origin>,
    mouse: Res<bevy::input::mouse::AccumulatedMouseMotion>,
    keys: Res<ButtonInput<KeyCode>>,
    mut last: Local<Option<(Entity, Vec3, Vec3, f32)>>,
    mut next: Local<f32>,
    player: Query<(&ChildOf, &GlobalTransform, &crate::player::Player)>,
    names: Query<&Name>,
) {
    if std::env::var_os("BTF_WALKLOG").is_none() {
        return;
    }
    let Some((parent, gt, p)) = player.iter().next() else { return };
    let pos = gt.translation() + origin.0;
    let fwd = gt.forward().as_vec3();
    let deck = parent.parent();
    let t = time.elapsed_secs();
    let dt = time.delta_secs();
    if let Some((e, lp, lf, _)) = *last {
        let step = pos.distance(lp);
        let turn = lf.angle_between(fwd).to_degrees();
        let mouse_turn = (mouse.delta.x.abs() * crate::player::LOOK_SENS).to_degrees();
        let name = names.get(deck).map(|n| n.as_str().to_string()).unwrap_or_default();
        if e != deck || step > 12.0 * dt + 0.05 || turn > mouse_turn + 2.0 {
            println!(
                "WALKODD t {t:.2} deck {e:?}->{deck:?} {name} step {step:.3} (dt {dt:.3}) turn {turn:.2} deg mouse {mouse_turn:.2} yaw {:.3} W {}",
                p.yaw,
                keys.pressed(KeyCode::KeyW)
            );
        }
        if t >= *next {
            *next = t + 0.5;
            let mv = pos - lp;
            let up = gt.up().as_vec3();
            let mvh = (mv - up * mv.dot(up)).normalize_or_zero();
            let fh = (fwd - up * fwd.dot(up)).normalize_or_zero();
            println!("WALK t {t:.2} {name} yaw {:.3} move-vs-facing {:.1} deg speed {:.2} m/s", p.yaw, mvh.angle_between(fh).to_degrees(), step / dt.max(1e-4));
        }
    }
    *last = Some((deck, pos, fwd, t));
}

/// BTF_DUMP_AIRLOCK: your ship's airlocks (open or shut) and how high its
/// doors are over the ground, after 22 s.
pub fn dump_airlock(
    time: Res<Time>,
    mut done: Local<bool>,
    ship: Query<(&crate::ship::Deck, &GlobalTransform, Option<&ChildOf>), With<crate::ship::PlayerShip>>,
    decks: Query<(&crate::ship::Deck, &GlobalTransform)>,
) {
    if std::env::var_os("BTF_DUMP_AIRLOCK").is_none() || *done || time.elapsed_secs() < 22.0 {
        return;
    }
    *done = true;
    let Some((deck, gt, parent)) = ship.iter().next() else { return };
    let ground = parent.and_then(|p| decks.get(p.parent()).ok());
    for a in &deck.airlocks {
        let w = gt.transform_point(a.center + a.outward * 0.6);
        let h = ground.map(|(d, g)| {
            let l = g.affine().inverse().transform_point3(w);
            l.y - d.ground_y(l.xz())
        });
        println!("AIRLOCK open {} height over ground {:?}", a.open, h);
    }
}

/// BTF_DUMP_DECK: your ship's floor rectangles and ceilings.
pub fn dump_deck(mut done: Local<bool>, ship: Query<&crate::ship::Deck, With<crate::ship::PlayerShip>>) {
    if std::env::var_os("BTF_DUMP_DECK").is_none() || *done {
        return;
    }
    let Some(d) = ship.iter().next() else { return };
    *done = true;
    for (r, c) in d.floors.iter().zip(&d.ceilings) {
        println!("FLOOR x {:.2}..{:.2} z {:.2}..{:.2} ceil {c:.2}", r.min.x, r.max.x, r.min.y, r.max.y);
    }
    for (lo, hi) in &d.hull_boxes {
        println!("HULLBOX {lo:?} {hi:?}");
    }
}

/// BTF_DOCKTEST=<n>: at 4 s, clamp your freighter to traffic ship n's
/// docking collar (as docking does), then at 9 s report both airlocks and
/// every docking door.
#[allow(clippy::type_complexity)]
pub fn dock_test(
    mut commands: Commands,
    time: Res<Time>,
    mut stage: Local<u8>,
    mut freighter: Query<(Entity, &mut crate::ship::Ship, &crate::ship::Airlock), With<crate::ship::PlayerShip>>,
    mut traffic: Query<(Entity, &mut crate::docking::DockingPort), With<crate::universe::Traffic>>,
    decks: Query<(Entity, &crate::ship::Deck)>,
    doors: Query<(&crate::ship::Door, &ChildOf)>,
) {
    let Some(n) = std::env::var("BTF_DOCKTEST").ok().and_then(|v| v.parse::<usize>().ok()) else { return };
    let t = time.elapsed_secs();
    if *stage == 0 && t > 4.0 {
        *stage = 1;
        let Ok((fe, mut ship, airlock)) = freighter.single_mut() else { return };
        let mut list: Vec<_> = traffic.iter_mut().collect();
        list.sort_by_key(|(e, _)| *e);
        let len = list.len().max(1);
        let Some((te, port)) = list.get_mut(n % len) else { return };
        let to = port.clamp_for(airlock);
        port.occupant = Some(fe);
        ship.docked = true;
        ship.vel = Vec3::ZERO;
        commands.entity(fe).insert((ChildOf(*te), to));
        println!("DOCK freighter -> {te:?} at {:?}", to.translation);
    }
    if *stage == 1 && t > 9.0 {
        *stage = 2;
        let Ok((fe, ..)) = freighter.single() else { return };
        for (e, d) in &decks {
            for a in &d.airlocks {
                if a.open {
                    println!("DOCK airlock OPEN on {e:?} (freighter {}) at {:?}", e == fe, a.center);
                }
            }
        }
        if let Ok((fe, ..)) = freighter.single() {
            let _ = fe;
        }
        let open: Vec<String> = doors.iter().filter(|(d, _)| d.t > 0.5).map(|(d, p)| format!("{:?}{}", p.parent(), if d.outer { " outer" } else { " inner" })).collect();
        println!("DOCK doors open: {}", open.join(", "));
    }
}

/// BTF_DOCKTEST (also): the camera looks at your freighter's docking
/// collar from outside (BTF_DOCKCAM=x,y,z: from there, freighter-local).
#[allow(clippy::type_complexity)]
pub fn dock_cam(
    freighter: Query<&GlobalTransform, With<crate::ship::PlayerShip>>,
    mut cam: Query<(&mut Transform, &mut GlobalTransform, &ChildOf), (With<crate::player::PlayerCamera>, Without<crate::ship::PlayerShip>)>,
    globals: Query<&GlobalTransform, (Without<crate::ship::PlayerShip>, Without<crate::player::PlayerCamera>)>,
    time: Res<Time>,
) {
    if std::env::var_os("BTF_DOCKTEST").is_none() || time.elapsed_secs() < 5.0 {
        return;
    }
    let Some(eye) = std::env::var("BTF_DOCKCAM").ok().map(|v| v.split(',').filter_map(|x| x.parse::<f32>().ok()).collect::<Vec<_>>()).filter(|n| n.len() == 3).map(|n| Vec3::new(n[0], n[1], n[2])) else { return };
    let Ok(fg) = freighter.single() else { return };
    let Ok((mut tf, mut cgt, parent)) = cam.single_mut() else { return };
    let pgt = globals.get(parent.parent()).copied().unwrap_or(*fg);
    let want = Transform::from_translation(fg.transform_point(eye)).looking_at(fg.transform_point(Vec3::new(5.4, 1.1, 4.2)), fg.up().as_vec3());
    *tf = Transform::from_matrix(pgt.affine().inverse() * want.to_matrix());
    *cgt = GlobalTransform::from(want);
}

/// BTF_DOCKTEST (also): at 10 s, the docked-to ship's visibility and parts.
pub fn dock_vis(
    time: Res<Time>,
    mut done: Local<bool>,
    freighter: Query<&ChildOf, With<crate::ship::PlayerShip>>,
    q: Query<(Option<&Visibility>, Option<&InheritedVisibility>, &GlobalTransform, Option<&Children>)>,
    hull: Query<(&Visibility, &InheritedVisibility, &ViewVisibility), With<crate::ship::HullPart>>,
    stowed: Query<(), With<crate::ship::StowedMesh>>,
    cam: Query<&GlobalTransform, With<crate::player::PlayerCamera>>,
) {
    if std::env::var_os("BTF_DOCKTEST").is_none() || *done || time.elapsed_secs() < 10.0 {
        return;
    }
    *done = true;
    let Ok(p) = freighter.single() else { return };
    let Ok((v, iv, gt, kids)) = q.get(p.parent()) else { return };
    let c = cam.iter().next().map(|g| g.translation()).unwrap_or_default();
    let kids: Vec<Entity> = kids.map(|k| k.iter().collect()).unwrap_or_default();
    let hulls = kids.iter().filter(|k| hull.contains(**k)).count();
    let hull_vis = kids.iter().filter_map(|k| hull.get(*k).ok()).filter(|h| h.2.get()).count();
    let st = kids.iter().filter(|k| stowed.contains(**k)).count();
    for k in kids.iter().filter(|k| hull.contains(**k)).take(4) {
        if let (Ok((hv, hiv, hvv)), Ok((_, _, hgt, _))) = (hull.get(*k), q.get(*k)) {
            println!("DOCKVIS hull {k:?} vis {hv:?} inh {} view {} dist {:.0}", hiv.get(), hvv.get(), hgt.translation().distance(c));
        }
    }
    println!("DOCKVIS ship vis {v:?} inherited {:?} dist {:.0} children {} hull parts {hulls} in view {hull_vis} stowed {st}", iv.map(|x| x.get()), gt.translation().distance(c), kids.len());
}

/// BTF_FAUNACAM=<name>[,distance,height,angle]: the camera looks at the
/// nearest creature of that name from the side, low (does it stand on the
/// ground?). Prints its height over the ground every second.
#[allow(clippy::type_complexity)]
pub fn fauna_cam(
    named: Query<(Entity, &Name, &GlobalTransform, &Transform, &ChildOf), Without<crate::player::PlayerCamera>>,
    vis: Query<(&InheritedVisibility, &ViewVisibility, Option<&Mesh3d>, &GlobalTransform), Without<crate::player::PlayerCamera>>,
    kids: Query<&Children>,
    parent_q: Query<&ChildOf>,
    raw_vis: Query<&Visibility>,
    decks: Query<&crate::ship::Deck>,
    mut cam: Query<(&mut Transform, &mut GlobalTransform, &ChildOf), With<crate::player::PlayerCamera>>,
    globals: Query<&GlobalTransform, Without<crate::player::PlayerCamera>>,
    time: Res<Time>,
    mut last: Local<f32>,
) {
    let Ok(v) = std::env::var("BTF_FAUNACAM") else { return };
    let mut it = v.split(',');
    let want_name = it.next().unwrap_or("").to_lowercase();
    let nums: Vec<f32> = it.filter_map(|x| x.parse().ok()).collect();
    let (dist, high, ang) = (nums.first().copied().unwrap_or(9.0), nums.get(1).copied().unwrap_or(1.0), nums.get(2).copied().unwrap_or(1.57));
    let Ok((mut tf, mut cgt, parent)) = cam.single_mut() else { return };
    let here = cgt.translation();
    let Some((root, _, g, t, c)) = named
        .iter()
        .filter(|(_, n, _, _, c)| n.as_str().to_lowercase().contains(&want_name) && decks.get(c.parent()).is_ok_and(|d| d.ground.is_some()))
        .min_by(|a, b| a.2.translation().distance(here).total_cmp(&b.2.translation().distance(here)))
    else {
        return;
    };
    let Ok(deck) = decks.get(c.parent()) else { return };
    let Ok(dgt) = globals.get(c.parent()) else { return };
    let up = dgt.up().as_vec3();
    let side = Quat::from_axis_angle(up, ang + g.rotation().to_euler(EulerRot::YXZ).0) * dgt.forward().as_vec3();
    let target = g.translation() + up * nums.get(3).copied().unwrap_or(0.8);
    let eye_local = dgt.affine().inverse().transform_point3(target + side * dist);
    let eye_ground = deck.ground_y(eye_local.xz());
    let eye = dgt.transform_point(Vec3::new(eye_local.x, eye_ground + high, eye_local.z));
    let want = Transform::from_translation(eye).looking_at(target, up);
    let Ok(pgt) = globals.get(parent.parent()) else { return };
    *tf = Transform::from_matrix(pgt.affine().inverse() * want.to_matrix());
    *cgt = GlobalTransform::from(want);
    if time.elapsed_secs() - *last > 1.0 {
        *last = time.elapsed_secs();
        let mut a = root;
        for _ in 0..5 {
            let v = vis.get(a).map(|x| x.0.get()).ok();
            eprintln!("  up {a:?} inherited {v:?} own {:?} name {:?}", raw_vis.get(a).ok(), named.get(a).map(|n| n.1.as_str().to_string()).ok());
            let Ok(p) = parent_q.get(a) else { break };
            a = p.parent();
        }
        for k in kids.iter_descendants(root).take(4) {
            if let Ok((iv, vv, m, kg)) = vis.get(k) {
                eprintln!("  part {k:?} mesh {} inherited {} view {} at {:.1?} (root {:.1?})", m.is_some(), iv.get(), vv.get(), kg.translation(), g.translation());
            }
        }
        let gnd = dgt.transform_point(Vec3::new(t.translation.x, deck.ground_y(t.translation.xz()), t.translation.z));
        eprintln!("FAUNACAM {} y {:.2} ground {:.2} (over by {:.2}) world-over {:.2} tilt {:.1} deg scale {:?}", want_name, t.translation.y, deck.ground_y(t.translation.xz()), t.translation.y - deck.ground_y(t.translation.xz()), (g.translation() - gnd).dot(up), g.up().angle_between(up).to_degrees(), g.scale());
    }
}

/// BTF_ROCKTEST=small|big: at 10 s, stands you 2.5 m off the nearest
/// boulder that's within a plain jump (small) or not (big), facing it; from
/// 11 s walks into it, jumps at 12 s (and at 14 s), stops at 16 s. Logs how
/// high you are and what's under you.
pub fn rock_test(
    time: Res<Time>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut controls: ResMut<Controls>,
    mut player: Single<(Entity, &mut Player, &mut Transform, &ChildOf, &GlobalTransform)>,
    decks: Query<(Entity, &crate::ship::Deck, &GlobalTransform)>,
    mut commands: Commands,
    mut target: Local<Option<crate::ship::Mound>>,
    mut last: Local<f32>,
) {
    let t = time.elapsed_secs();
    let t0 = t - time.delta_secs();
    let (pe, ref mut p, ref mut tf, parent, pgt) = *player;
    if !decks.contains(parent.parent()) {
        return;
    }
    if t0 < 10.0 && t >= 10.0 {
        // The nearest one on any ground nearby (moving you onto that ground).
        let me = pgt.translation();
        let pick = decks
            .iter()
            .filter(|(_, d, _)| d.ground.is_some())
            .flat_map(|(e, d, g)| d.mounds.iter().map(move |m| (e, d, g, *m)))
            .filter(|(_, _, _, m)| {
                let top = m.mid + m.half;
                match std::env::var("BTF_ROCKTEST").as_deref() {
                    Ok("big") => (1.6..2.6).contains(&top),
                    Ok("tall") => (3.0..6.0).contains(&top),
                    _ => (0.5..1.4).contains(&top),
                }
            })
            .min_by(|a, b| a.2.transform_point(a.3.at.extend(0.0).xzy()).distance(me).total_cmp(&b.2.transform_point(b.3.at.extend(0.0).xzy()).distance(me)));
        let Some((de, deck, _, m)) = pick else {
            eprintln!("ROCK none of that size nearby");
            return;
        };
        commands.entity(pe).insert(ChildOf(de));
        let dir = Vec2::new(1.0, 0.3).normalize();
        let at = m.at + dir * (m.radius + 2.5);
        tf.translation = Vec3::new(at.x, deck.ground_y(at), at.y);
        let to = m.at - at;
        p.yaw = (-to.x).atan2(-to.y);
        p.body_yaw = p.yaw;
        p.hop = 0.0;
        p.vy = 0.0;
        eprintln!("ROCK target at {:?} radius {:.2} top {:.2}", m.at, m.radius, m.mid + m.half);
        *target = Some(m);
    }
    let Some(m) = *target else { return };
    controls.grabbed = true;
    if (11.0..16.0).contains(&t) {
        keys.press(KeyCode::KeyW);
    } else if t0 < 16.0 && t >= 16.0 {
        keys.release(KeyCode::KeyW);
    }
    for j in [12.0f32, 14.0] {
        if t0 < j && t >= j {
            keys.press(KeyCode::Space);
        } else if t0 < j + 0.1 && t >= j + 0.1 {
            keys.release(KeyCode::Space);
        }
    }
    if t > 10.0 && t - *last > 0.2 {
        *last = t;
        let d = m.at.distance(tf.translation.xz());
        eprintln!("ROCK t {:.1} from middle {:.2} hop {:.2} stand {:.2} rock-top-here {:.2}", t, d, p.hop, p.stand, m.height_at(d));
    }
}

/// BTF_SWIMTEST: at 10 s, faces you down the shore into the sea and walks
/// you in (W from 10 s to 22 s), dives (Ctrl) 16-18 s, swims up (Space)
/// 19-20 s. Logs the water's depth, how high you float and how fast you go.
pub fn swim_test(
    time: Res<Time>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut controls: ResMut<Controls>,
    mut player: Single<(&mut Player, &mut Transform, &ChildOf)>,
    decks: Query<&crate::ship::Deck>,
    status: Res<crate::moon::MoonStatus>,
    mut last: Local<(f32, Vec2)>,
) {
    let t = time.elapsed_secs();
    let t0 = t - time.delta_secs();
    let (ref mut p, ref mut tf, parent) = *player;
    let Ok(deck) = decks.get(parent.parent()) else { return };
    let Some(g) = deck.ground.as_ref() else { return };
    // (BTF_SWIMFROM=x,z: start there.)
    if t0 < 9.5 && t >= 9.5 {
        if let Some(f) = std::env::var("BTF_SWIMFROM").ok().and_then(|v| v.split_once(',').and_then(|(a, b)| Some(Vec2::new(a.parse().ok()?, b.parse().ok()?)))) {
            tf.translation = Vec3::new(f.x, deck.ground_y(f), f.y);
        }
    }
    let here = tf.translation.xz();
    controls.grabbed = true;
    if t0 < 10.0 && t >= 10.0 {
        // Downhill: toward the sea.
        let e = 2.0;
        let grad = Vec2::new(g.height(here + Vec2::X * e) - g.height(here - Vec2::X * e), g.height(here + Vec2::Y * e) - g.height(here - Vec2::Y * e));
        let to = std::env::var("BTF_SWIMTEST").ok().and_then(|v| v.split_once(',').and_then(|(a, b)| Some(Vec2::new(a.parse().ok()?, b.parse().ok()?)))).map(|t| (t - here).normalize_or(Vec2::X)).unwrap_or(-grad.normalize_or(Vec2::X));
        p.yaw = (-to.x).atan2(-to.y);
        p.body_yaw = p.yaw;
    }
    let held = |a: f32, b: f32| t >= a && t < b;
    for (k, a, b) in [(KeyCode::KeyW, 10.0, 36.0), (KeyCode::ShiftLeft, 10.0, 14.0), (KeyCode::ControlLeft, 26.0, 30.0), (KeyCode::Space, 32.0, 33.0)] {
        if held(a, b) {
            keys.press(k);
        } else if t0 < b && t >= b {
            keys.release(k);
        }
    }
    if t > 9.0 && t - last.0 > 0.5 {
        let speed = if last.0 > 0.0 { (here - last.1).length() / (t - last.0) } else { 0.0 };
        *last = (t, here);
        eprintln!("SWIM t {:.1} depth {:.2} hop {:.2} vy {:.2} speed {:.2} underwater-cam {}", t, g.water_depth(here), p.hop, p.vy, speed, status.underwater);
    }
}

/// Testing multiplayer effects: BTF_DUEL=<aim>,<from>,<to>,<item> faces the
/// nearest other player (aim `p`) or the nearest creature that bleeds (aim
/// `c`) from a few seconds before `from`, and holds fire from `from` to `to`
/// seconds with that item (1 pistol, 3 carbine, 4 relic). BTF_DUEL_OFF=x,y,z
/// aims that far off the target (metres, to hit the ground beside it).
#[allow(clippy::type_complexity)]
fn duel(
    time: Res<Time>,
    mut mouse: ResMut<ButtonInput<MouseButton>>,
    mut gear: ResMut<Gear>,
    mut controls: ResMut<Controls>,
    mut player: Single<(&mut Player, &GlobalTransform, &ChildOf)>,
    frames: Query<&GlobalTransform>,
    remotes: Query<&GlobalTransform, (With<crate::net::Remote>, Without<Player>)>,
    bleeders: Query<(&GlobalTransform, &crate::combat::Health), (With<crate::projectile::Bleeds>, Without<Player>, Without<crate::net::Remote>)>,
    mut flip: Local<bool>,
) {
    let Ok(v) = std::env::var("BTF_DUEL") else { return };
    // (Phases separated by `/`: the one going now, or the last begun.)
    let t = time.elapsed_secs();
    let phases: Vec<Vec<&str>> = v.split(['/', ';']).map(|p| p.split(',').collect::<Vec<_>>()).filter(|f| f.len() >= 4).collect();
    let Some(f) = phases.iter().rev().find(|f| f[1].parse::<f32>().is_ok_and(|a| t >= a - 4.0)).or(phases.first()) else { return };
    let (from, to): (f32, f32) = (f[1].parse().unwrap_or(20.0), f[2].parse().unwrap_or(30.0));
    let item = match f[3] {
        "3" => Item::Carbine,
        "4" => Item::Relic,
        _ => Item::Pistol,
    };
    if t < from - 4.0 {
        return;
    }
    let (ref mut p, gt, parent) = *player;
    let me = gt.translation() + gt.up().as_vec3() * 1.5;
    let target = if f[0] == "c" {
        bleeders.iter().filter(|(_, h)| h.alive()).map(|(g, _)| g.translation() + g.up().as_vec3() * 0.9).filter(|c| c.distance(me) > 2.5).min_by(|a, b| a.distance(me).total_cmp(&b.distance(me)))
    } else {
        remotes.iter().map(|g| g.translation() + g.up().as_vec3() * 1.2).min_by(|a, b| a.distance(me).total_cmp(&b.distance(me)))
    };
    let off = std::env::var("BTF_DUEL_OFF").ok().map(|v| v.split(',').filter_map(|x| x.parse::<f32>().ok()).collect::<Vec<_>>()).filter(|n| n.len() == 3).map(|n| Vec3::new(n[0], n[1], n[2])).unwrap_or(Vec3::ZERO);
    let Some(target) = target else { return };
    let frame = frames.get(parent.parent()).map(|g| g.rotation()).unwrap_or(Quat::IDENTITY);
    let d = frame.inverse() * (target + off - me);
    p.yaw = (-d.x).atan2(-d.z);
    p.body_yaw = p.yaw;
    p.pitch = (d.y / d.xz().length().max(0.1)).atan();
    gear.has_carbine = true;
    gear.item = if f[3] == "0" { Item::Hands } else { item };
    controls.grabbed = true;
    if (t * 2.0).fract() < time.delta_secs() * 2.0 {
        eprintln!("DUEL t {t:.1} target {target:.1?} me {me:.1?} item {:?} grabbed {} mode {:?} scripted {}", gear.item, controls.grabbed, p.mode, controls.scripted);
    }
    // (Item 0: only watch.)
    if t >= from && t <= to && f[3] != "0" {
        *flip = !*flip;
        if *flip || item == Item::Carbine {
            mouse.press(MouseButton::Left);
        } else {
            mouse.release(MouseButton::Left);
        }
    } else {
        mouse.release(MouseButton::Left);
    }
}

/// Testing: BTF_PLANETCOUNT=1 logs, every 5 s, what lives on the jungle
/// moon's ground: the small local wildlife, anything else with health (old
/// predators, robots), the old herds, and your own health.
#[allow(clippy::type_complexity)]
fn planet_count(
    time: Res<Time>,
    mut next: Local<f32>,
    decks: Query<&crate::ship::Deck>,
    beasts: Query<&ChildOf, With<crate::wildlife::Beast>>,
    others: Query<(&ChildOf, Option<&Name>), (With<crate::combat::Health>, Without<crate::wildlife::Beast>, Without<Player>, Without<crate::colony::ColonyShip>)>,
    grazers: Query<&ChildOf, With<crate::fauna::Grazer>>,
    player: Query<&crate::combat::Health, With<Player>>,
) {
    if time.elapsed_secs() < *next {
        return;
    }
    *next = time.elapsed_secs() + 5.0;
    let on0 = |c: &ChildOf| decks.get(c.parent()).ok().and_then(|d| d.ground.as_ref()).is_some_and(|g| g.world == 0);
    let wild = beasts.iter().filter(|c| on0(c)).count();
    let other: Vec<String> = others.iter().filter(|(c, _)| on0(c)).map(|(_, n)| n.map_or("?".to_string(), |n| n.to_string())).collect();
    let herds = grazers.iter().filter(|c| on0(c)).count();
    let hp = player.iter().next().map_or(-1.0, |h| h.hp);
    println!("PLANET t={:.0} wildlife={wild} other_health={} {:?} grazers={herds} player_hp={hp:.0}", time.elapsed_secs(), other.len(), other);
}

/// Testing the outfitter: BTF_STUDIOFIRE=<from>,<to>,<item> (1 pistol, 3
/// carbine) holds fire from `from` to `to` seconds with that item in hand,
/// without turning you (BTF_OUTFITTER opens the outfitter).
fn studio_fire(time: Res<Time>, mut mouse: ResMut<ButtonInput<MouseButton>>, mut gear: ResMut<Gear>, mut controls: ResMut<Controls>, mut flip: Local<bool>) {
    let Ok(v) = std::env::var("BTF_STUDIOFIRE") else { return };
    let f: Vec<f32> = v.split(',').filter_map(|x| x.parse().ok()).collect();
    let (from, to, item) = (f.first().copied().unwrap_or(6.0), f.get(1).copied().unwrap_or(12.0), f.get(2).copied().unwrap_or(3.0));
    let item = if item == 3.0 { Item::Carbine } else { Item::Pistol };
    let t = time.elapsed_secs();
    gear.has_carbine = true;
    gear.item = item;
    controls.grabbed = true;
    if t >= from && t <= to {
        *flip = !*flip;
        if *flip || item == Item::Carbine {
            mouse.press(MouseButton::Left);
        } else {
            mouse.release(MouseButton::Left);
        }
    } else {
        mouse.release(MouseButton::Left);
    }
}

/// Testing the bridge stations: BTF_STATION=<t>[,yaw,pitch] sits you at
/// the first station on the deck you're on at `t` seconds, then holds your
/// look there (radians, from facing forward).
fn station_test(time: Res<Time>, mut controls: ResMut<Controls>, decks: Query<&crate::ship::Deck>, mut player: Single<(&mut Player, &mut Transform, &ChildOf)>, mut done: Local<bool>) {
    let Ok(v) = std::env::var("BTF_STATION") else { return };
    let n: Vec<f32> = v.split(',').filter_map(|x| x.parse().ok()).collect();
    let at = n.first().copied().unwrap_or(30.0);
    let (ref mut p, ref mut tf, parent) = *player;
    if time.elapsed_secs() < at {
        return;
    }
    if !*done {
        let Ok(deck) = decks.get(parent.parent()) else { return };
        let which = std::env::var("BTF_STATION_N").ok().and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
        let Some((seat, facing)) = deck.stations.get(which).or(deck.stations.first()).copied() else {
            eprintln!("STATION none here ({} helm seats)", deck.chairs.len());
            *done = true;
            return;
        };
        *done = true;
        p.mode = crate::player::Mode::Piloting;
        p.station = true;
        p.seat = seat;
        tf.translation = seat;
        p.body_yaw = facing;
        controls.grabbed = true;
        eprintln!("STATION seated at {seat:.1?} ({} stations)", deck.stations.len());
    }
    if p.station && !controls.external {
        p.yaw = n.get(1).copied().unwrap_or(0.0);
        p.pitch = n.get(2).copied().unwrap_or(0.0);
    }
}

/// Testing the rifle racks: BTF_RACKCAM=<deck name part>[,t] stands you in
/// front of the first rack rifle on a deck whose name has that in it, at
/// `t` seconds (default 30), facing it.
#[allow(clippy::type_complexity)]
fn rack_cam(
    mut commands: Commands,
    time: Res<Time>,
    loot: Query<(&crate::loot::Loot, &Transform, &ChildOf), Without<Player>>,
    names: Query<&Name>,
    mut player: Single<(Entity, &mut Player, &mut Transform)>,
    mut done: Local<bool>,
) {
    let Ok(v) = std::env::var("BTF_RACKCAM") else { return };
    let mut parts = v.split(',');
    let want = parts.next().unwrap_or("").to_uppercase();
    let at: f32 = parts.next().and_then(|x| x.parse().ok()).unwrap_or(30.0);
    if *done || time.elapsed_secs() < at {
        return;
    }
    *done = true;
    let mut racks: Vec<_> = loot.iter().filter(|(l, ..)| l.label.contains("RACK")).filter(|(_, _, c)| names.get(c.parent()).is_ok_and(|n| n.as_str().to_uppercase().contains(&want))).collect();
    racks.sort_by(|a, b| a.1.translation.x.total_cmp(&b.1.translation.x));
    eprintln!("RACKCAM {} rack rifles on decks named *{want}*", racks.len());
    let Some((_, tf, c)) = racks.first() else { return };
    // (The rifle stands with its magazine toward the room: that's its -Y.)
    let inward = tf.rotation * Vec3::NEG_Y;
    let (pe, ref mut p, ref mut ptf) = *player;
    commands.entity(pe).insert(ChildOf(c.parent()));
    ptf.translation = Vec3::new(tf.translation.x, 0.0, tf.translation.z) + Vec3::new(inward.x, 0.0, inward.z).normalize_or(Vec3::Z) * 1.7;
    p.yaw = inward.x.atan2(inward.z);
    p.body_yaw = p.yaw;
    p.pitch = -0.15;
    eprintln!("RACKCAM at {:.1?} facing {:.2}", ptf.translation, p.yaw);
}

/// Testing: BTF_GOD=1 keeps you alive (nothing here kills you mid-test).
fn god(mut q: Query<&mut crate::combat::Health, With<Player>>) {
    for mut h in &mut q {
        h.hp = h.max;
    }
}

/// Testing swimming: BTF_SWIMTOUR=<start s> (with BTF_LAND=0, which puts
/// you in the sea): from then kick up to the surface, then (4 s each) swim
/// along the surface, look down and dive, swim level under the water,
/// drift (bobbing up), look up and swim up out of it, then hold still at
/// the surface. BTF_SWIMSHOTS=<dir>: a picture at the start of each.
fn swim_tour(
    mut commands: Commands,
    time: Res<Time>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut controls: ResMut<Controls>,
    mut player: Single<&mut Player>,
    mut st: Local<(f32, i32, f32)>,
) {
    let t0: f32 = std::env::var("BTF_SWIMTOUR").ok().and_then(|v| v.parse().ok()).unwrap_or(10.0);
    let t = time.elapsed_secs() - t0;
    if t < 0.0 {
        return;
    }
    controls.grabbed = true;
    let p = &mut **player;
    let (since, phase, last) = &mut *st;
    // Kick up until afloat at the surface.
    if *phase == 0 {
        keys.press(KeyCode::Space);
        if !p.under && p.swim > 0.5 && t > 1.0 {
            keys.release(KeyCode::Space);
            *phase = 1;
            *since = t;
        }
    } else if t - *since >= 4.0 && *phase < 7 {
        *phase += 1;
        *since = t;
        if let Ok(dir) = std::env::var("BTF_SWIMSHOTS") {
            let path = std::path::Path::new(&dir).join(format!("swim_{}.png", *phase));
            commands.spawn(Screenshot::primary_window()).observe(save_to_disk(path));
        }
    }
    let (w, pitch) = match *phase {
        0 | 1 => (false, -0.1),
        2 => (true, -0.1),
        3 => (true, -0.75),
        4 => (true, -0.05),
        5 => (false, -0.05),
        6 => (true, 0.7),
        _ => (false, 0.0),
    };
    p.pitch = pitch;
    if w {
        keys.press(KeyCode::KeyW);
    } else {
        keys.release(KeyCode::KeyW);
    }
    if t - *last > 0.5 {
        *last = t;
        eprintln!("SWIMTOUR t {t:.1} phase {} swim {:.2} hop {:.2} vel {:.2?} tilt {:.2} under {}", *phase, p.swim, p.hop, p.swim_vel, p.swim_tilt, p.under);
    }
}

/// Testing: BTF_HERE=x,z,yaw[,pitch[,y]] stands you there on the deck you
/// start on (once, a second in), looking that way.
fn stand_here(
    mut commands: Commands,
    time: Res<Time>,
    mut controls: ResMut<Controls>,
    mut player: Single<(Entity, &mut Player, &mut Transform, &ChildOf)>,
    names: Query<&Name>,
    decks: Query<(Entity, &Name), With<crate::ship::Deck>>,
    mut done: Local<bool>,
) {
    let n: Vec<f32> = std::env::var("BTF_HERE").unwrap_or_default().split(',').filter_map(|v| v.parse().ok()).collect();
    if n.len() < 3 || time.elapsed_secs() < 1.0 {
        return;
    }
    controls.grabbed = true;
    let (pe, ref mut p, ref mut tf, parent) = *player;
    if !*done {
        *done = true;
        // (BTF_HERE_SHIP=<name>: aboard that ship instead.)
        if let Ok(want) = std::env::var("BTF_HERE_SHIP") {
            let want = want.to_lowercase();
            let pick = decks.iter().find(|(_, n)| n.as_str().to_lowercase() == want).or_else(|| decks.iter().find(|(_, n)| n.as_str().to_lowercase().contains(&want)));
            if let Some((d, n)) = pick {
                eprintln!("HERE boarding {n}");
                p.mode = crate::player::Mode::Walking;
                tf.rotation = Quat::IDENTITY;
                tf.translation.y = 0.0;
                commands.entity(pe).insert(ChildOf(d));
            }
        }
        eprintln!("HERE aboard {:?} (was at {:.1?})", names.get(parent.parent()).map(|n| n.as_str().to_string()), tf.translation);
        tf.translation.x = n[0];
        tf.translation.z = n[1];
        if let Some(y) = n.get(4) {
            tf.translation.y = *y;
        }
        p.yaw = n[2];
    }
    if let Some(pitch) = n.get(3) {
        p.pitch = *pitch;
    }
}

/// Testing multiplayer: BTF_WATCHREMOTE=dist,high[,angle] keeps the camera
/// on the other player's figure (from the side), however they're moving.
fn watch_remote(
    remote: Query<&GlobalTransform, (With<crate::net::Remote>, Without<crate::player::PlayerCamera>)>,
    mut cam: Query<(&mut Transform, &mut GlobalTransform, &ChildOf), With<crate::player::PlayerCamera>>,
    globals: Query<&GlobalTransform, Without<crate::player::PlayerCamera>>,
) {
    let Ok(v) = std::env::var("BTF_WATCHREMOTE") else { return };
    let n: Vec<f32> = v.split(',').filter_map(|x| x.parse().ok()).collect();
    let (dist, high, ang) = (n.first().copied().unwrap_or(4.0), n.get(1).copied().unwrap_or(1.0), n.get(2).copied().unwrap_or(1.57));
    let Some(g) = remote.iter().next() else { return };
    let Ok((mut tf, mut cgt, parent)) = cam.single_mut() else { return };
    let up = g.up().as_vec3();
    let side = Quat::from_axis_angle(up, ang) * g.forward().as_vec3();
    let target = g.translation() + up * 0.9;
    let want = Transform::from_translation(target + side * dist + up * high).looking_at(target, up);
    let Ok(pgt) = globals.get(parent.parent()) else { return };
    *tf = Transform::from_matrix(pgt.affine().inverse() * want.to_matrix());
    *cgt = GlobalTransform::from(want);
}
