//! The fleet anchorage off the station: ships and stations of every race,
//! each built inside-out (see `plan.rs`) so what you walk through is what
//! you see from outside. Every one can be boarded: dock at any collar.
//!
//! - Humans: shuttle, bulk freighter, battlecruiser, colony ark, outpost.
//! - Tessari: courier, trade barque, cruiser, pilgrim ship, spire station.
//! - Vorr: assault boat, ore barge, warship, troop carrier, fortress.
//! - Ixil: skiff, brood barge, reaver, hive ship, hive node.
//! - The Ancients: a skiff, an ark and a warship, long abandoned; an outpost.
//! - The Silent (the green sphere's makers): globes, from a one-seat fighter
//!   to a waystation.
//! - Small craft (`small.rs`): every race's runabout, fighter and bomber.

pub mod ancient;
pub mod arms;
pub mod batch;
pub mod canopy;
pub mod cockpit;
pub mod deco;
pub mod furnish;
pub mod hull;
pub mod human;
pub mod jet;
pub mod ixil;
pub mod greeble;
pub mod habitats;
pub mod oruun;
pub mod kit;
pub mod plan;
pub mod signs;
pub mod silent;
pub mod small;
pub mod stations;
pub mod tessari;
pub mod vorr;

use bevy::{light::NotShadowCaster, prelude::*};

use crate::{
    docking::DockingPort,
    ship::{Mats, Ship, StowedMesh},
    station::STATION_POS,
};
use kit::Race;
use plan::{Built, Ctx, FleetLevel, FleetShip};

pub struct FleetPlugin;

impl Plugin for FleetPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((arms::ArmsPlugin, cockpit::CockpitPlugin, canopy::CanopyPlugin)).add_systems(Startup, spawn_fleet.after(crate::ship::spawn_ship).after(crate::station::spawn_station))
            .add_systems(PostStartup, ((interiors_unshadowed, merge_interiors).chain(), occlusion))
            .add_systems(PostUpdate, late_unshadowed)
            .add_systems(Update, (cull, debug_board, debug_dock, dump_plans, trace, ancient::watch, lamps, bow_feed, ops_feed, jet::pad_blocks))
            .add_systems(PostUpdate, debug_view.before(bevy::transform::TransformSystems::Propagate));
    }
}

/// Where a design is parked: its builder, and its pose relative to the station.
type Design = fn(&mut Ctx, Transform) -> Built;

/// What a fleet ship is for, by size.
#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord)]
pub enum Class {
    Fighter,
    Bomber,
    Runabout,
    Small,
    Cargo,
    Warship,
    Big,
    Station,
}

// (Labels and classes are read by the ship explorer.)
#[cfg_attr(not(feature = "explorer"), allow(dead_code))]
impl Class {
    pub fn label(self) -> &'static str {
        match self {
            Class::Fighter => "fighter",
            Class::Bomber => "bomber / two-seater",
            Class::Runabout => "runabout",
            Class::Small => "small craft",
            Class::Cargo => "cargo",
            Class::Warship => "warship",
            Class::Big => "capital",
            Class::Station => "station",
        }
    }
}

/// Every fleet ship's race and class (for the ship explorer and debugging).
#[derive(Component, Clone, Copy)]
#[cfg_attr(not(feature = "explorer"), allow(dead_code))]
pub struct FleetEntry {
    pub race: Race,
    pub class: Class,
}

/// The anchorage round the station: Humans and Tessari off its port side,
/// Vorr and Ixil off its starboard side (clear of the jump gate and of the
/// lane in from where you start), the Ancients adrift high above it, each
/// race's own station further out beyond its ships.
fn roster() -> Vec<(Design, Vec3, f32, Race, Class)> {
    let s = STATION_POS;
    let face = 0.0; // noses toward -Z, like the station's own axis
    vec![
        // Humans, port side, low.
        (human::shuttle as Design, s + Vec3::new(-1000.0, 30.0, 520.0), face + 0.3, Race::Human, Class::Small),
        (human::freighter, s + Vec3::new(-1120.0, 0.0, 420.0), face, Race::Human, Class::Cargo),
        (human::battlecruiser, s + Vec3::new(-1300.0, -20.0, 300.0), face, Race::Human, Class::Warship),
        (human::ark, s + Vec3::new(-1560.0, -40.0, 160.0), face, Race::Human, Class::Big),
        (small::human_fighter, s + Vec3::new(-900.0, 40.0, 450.0), face + 0.15, Race::Human, Class::Fighter),
        (small::human_bomber, s + Vec3::new(-910.0, 25.0, 510.0), face, Race::Human, Class::Bomber),
        (small::human_runabout, s + Vec3::new(-900.0, 35.0, 575.0), face - 0.25, Race::Human, Class::Runabout),
        (stations::human_outpost, s + Vec3::new(-2300.0, 0.0, 250.0), 0.4, Race::Human, Class::Station),
        (habitats::human, s + Vec3::new(-3400.0, -150.0, 900.0), 0.3, Race::Human, Class::Station),
        // Tessari, port side, high and further back.
        (tessari::courier, s + Vec3::new(-1000.0, 260.0, -560.0), face - 0.2, Race::Tessari, Class::Small),
        (tessari::barque, s + Vec3::new(-1140.0, 250.0, -660.0), face, Race::Tessari, Class::Cargo),
        (tessari::cruiser, s + Vec3::new(-1330.0, 270.0, -780.0), face, Race::Tessari, Class::Warship),
        (tessari::pilgrim, s + Vec3::new(-1600.0, 280.0, -920.0), face, Race::Tessari, Class::Big),
        (small::tessari_fighter, s + Vec3::new(-900.0, 270.0, -500.0), face + 0.2, Race::Tessari, Class::Fighter),
        (small::tessari_bomber, s + Vec3::new(-910.0, 255.0, -565.0), face, Race::Tessari, Class::Bomber),
        (small::tessari_runabout, s + Vec3::new(-900.0, 265.0, -630.0), face - 0.3, Race::Tessari, Class::Runabout),
        (stations::tessari_spire, s + Vec3::new(-2300.0, 320.0, -900.0), 0.0, Race::Tessari, Class::Station),
        (habitats::tessari, s + Vec3::new(-3500.0, 500.0, -1700.0), -0.2, Race::Tessari, Class::Station),
        // Vorr, starboard side, low.
        (vorr::tusk, s + Vec3::new(1000.0, 30.0, 520.0), face - 0.3, Race::Vorr, Class::Small),
        (vorr::barge, s + Vec3::new(1130.0, 0.0, 420.0), face, Race::Vorr, Class::Cargo),
        (vorr::warship, s + Vec3::new(1320.0, -20.0, 300.0), face, Race::Vorr, Class::Warship),
        (vorr::warren, s + Vec3::new(1580.0, -40.0, 160.0), face, Race::Vorr, Class::Big),
        (small::vorr_fighter, s + Vec3::new(900.0, 40.0, 450.0), face - 0.15, Race::Vorr, Class::Fighter),
        (small::vorr_bomber, s + Vec3::new(910.0, 25.0, 510.0), face, Race::Vorr, Class::Bomber),
        (small::vorr_runabout, s + Vec3::new(900.0, 35.0, 575.0), face + 0.25, Race::Vorr, Class::Runabout),
        (stations::vorr_fortress, s + Vec3::new(2300.0, 0.0, 250.0), -0.5, Race::Vorr, Class::Station),
        (habitats::vorr, s + Vec3::new(3400.0, -150.0, 900.0), -0.3, Race::Vorr, Class::Station),
        // Ixil, starboard side, high and further back.
        (ixil::needle, s + Vec3::new(1000.0, 260.0, -560.0), face + 0.4, Race::Ixil, Class::Small),
        (ixil::brood, s + Vec3::new(1140.0, 250.0, -660.0), face, Race::Ixil, Class::Cargo),
        (ixil::reaver, s + Vec3::new(1340.0, 270.0, -780.0), face, Race::Ixil, Class::Warship),
        (ixil::hive, s + Vec3::new(1660.0, 300.0, -920.0), face, Race::Ixil, Class::Big),
        (small::ixil_fighter, s + Vec3::new(900.0, 270.0, -500.0), face - 0.2, Race::Ixil, Class::Fighter),
        (small::ixil_bomber, s + Vec3::new(910.0, 255.0, -565.0), face, Race::Ixil, Class::Bomber),
        (small::ixil_runabout, s + Vec3::new(900.0, 265.0, -630.0), face + 0.3, Race::Ixil, Class::Runabout),
        (stations::ixil_node, s + Vec3::new(2350.0, 340.0, -900.0), 0.0, Race::Ixil, Class::Station),
        (habitats::ixil, s + Vec3::new(3500.0, 520.0, -1700.0), 0.2, Race::Ixil, Class::Station),
        // The Oruun, beneath the station, small craft forward, their own
        // waystation deepest.
        (oruun::fighter as Design, s + Vec3::new(-360.0, -560.0, 300.0), face + 0.2, Race::Oruun, Class::Fighter),
        (oruun::bomber, s + Vec3::new(-300.0, -575.0, 300.0), face, Race::Oruun, Class::Bomber),
        (oruun::runabout, s + Vec3::new(-240.0, -565.0, 300.0), face - 0.2, Race::Oruun, Class::Runabout),
        (oruun::ferry, s + Vec3::new(-160.0, -570.0, 300.0), face, Race::Oruun, Class::Small),
        (oruun::hauler, s + Vec3::new(-40.0, -620.0, 200.0), face, Race::Oruun, Class::Cargo),
        (oruun::line_ship, s + Vec3::new(180.0, -650.0, 150.0), face, Race::Oruun, Class::Warship),
        (oruun::homeship, s + Vec3::new(480.0, -700.0, 0.0), face, Race::Oruun, Class::Big),
        (oruun::station, s + Vec3::new(-300.0, -950.0, -250.0), 0.0, Race::Oruun, Class::Station),
        (habitats::oruun, s + Vec3::new(200.0, -1500.0, -1300.0), 0.0, Race::Oruun, Class::Station),
        // The Ancients, high over it all, adrift.
        (ancient::skiff as Design, s + Vec3::new(-300.0, 820.0, 200.0), 0.9, Race::Ancient, Class::Small),
        (small::ancient_fighter, s + Vec3::new(-180.0, 800.0, 260.0), 1.4, Race::Ancient, Class::Fighter),
        (small::ancient_boat, s + Vec3::new(-420.0, 850.0, 300.0), 0.3, Race::Ancient, Class::Bomber),
        (ancient::cantor, s + Vec3::new(-500.0, 900.0, -500.0), 0.6, Race::Ancient, Class::Warship),
        (ancient::ossuary, s + Vec3::new(400.0, 1000.0, -900.0), -0.4, Race::Ancient, Class::Big),
        (stations::ancient_outpost, s + Vec3::new(-150.0, 1300.0, -1800.0), 0.2, Race::Ancient, Class::Station),
        // The Silent, below and far astern of it all, keeping to themselves.
        (silent::fighter as Design, s + Vec3::new(-60.0, -260.0, -1250.0), face + 0.2, Race::Silent, Class::Fighter),
        (silent::bomber, s + Vec3::new(-20.0, -270.0, -1250.0), face, Race::Silent, Class::Bomber),
        (silent::runabout, s + Vec3::new(25.0, -265.0, -1250.0), face - 0.2, Race::Silent, Class::Runabout),
        (silent::ferry, s + Vec3::new(75.0, -270.0, -1250.0), face, Race::Silent, Class::Small),
        (silent::hauler, s + Vec3::new(-120.0, -300.0, -1380.0), face, Race::Silent, Class::Cargo),
        (silent::warship, s + Vec3::new(60.0, -320.0, -1420.0), face, Race::Silent, Class::Warship),
        (silent::homeship, s + Vec3::new(-60.0, -360.0, -1580.0), face, Race::Silent, Class::Big),
        (silent::station, s + Vec3::new(60.0, -420.0, -1850.0), 0.0, Race::Silent, Class::Station),
    ]
}

pub(crate) fn spawn_fleet(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    assets: Res<AssetServer>,
    mats: Res<Mats>,
) {
    if std::env::var_os("BTF_NOFLEET").is_some() {
        return;
    }
    let fa = kit::load(&assets, &mut materials, &mut images, &mats);
    let only = std::env::var("BTF_FLEET_ONLY").ok();
    let t0 = std::time::Instant::now();
    {
        let mut cx = Ctx { c: &mut commands, meshes: &mut meshes, materials: &mut materials, mats: &mats, fa: &fa, helm: false, station: false, dark: false, skins: Vec::new() };
        for (design, at, yaw, race, class) in roster() {
            let mut tf = Transform::from_translation(at).with_rotation(Quat::from_rotation_y(yaw));
            // (BTF_FLEET_ONLY=name: just that one, parked right ahead of you.)
            if let Some(o) = &only {
                let _ = o;
                tf = Transform::from_translation(at);
            }
            // (Stations too: station-keeping, from a seat at the ops table.)
            cx.helm = true;
            cx.station = class == Class::Station;
            cx.dark = matches!(class, Class::Warship | Class::Fighter | Class::Bomber);
            let built = design(&mut cx, tf);
            // (BTF_WINDOWS=<name>: where that ship's windows are, ship space.)
            if std::env::var("BTF_WINDOWS").is_ok_and(|n| built.name.contains(n.to_uppercase().as_str())) {
                for (c, o, h) in &built.windows {
                    println!("WINDOW {} at {c:.1?} out {o:.2?} half {h:.1?}", built.name);
                }
            }
            cx.c.entity(built.root).insert(FleetEntry { race, class });
            if !built.flyable {
                big_vessel(&mut cx, &built, class);
            }
            arms::arm(&mut cx, &built, race, class);
            jet::hangar_craft(&mut cx, &built, race);
            if let Some(o) = &only {
                // Built and thrown away if it isn't the one asked for.
                let _ = (o, built.root);
            }
        }
    }
    commands.insert_resource(fa);
    info!("fleet built in {:.2} s", t0.elapsed().as_secs_f32());
}

/// Hull floodlights burn only near you (there are hundreds); a craft's
/// searchlight burns while you fly it with your light on (L).
#[allow(clippy::type_complexity)]
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn lamps(
    keys: Res<ButtonInput<KeyCode>>,
    controls: Res<crate::player::Controls>,
    cam: Query<&GlobalTransform, With<crate::player::PlayerCamera>>,
    player: Single<(&crate::player::Player, &ChildOf)>,
    is_ship: Query<(), With<Ship>>,
    parents: Query<&ChildOf>,
    mut ships: Query<&mut deco::ShipLights>,
    mut floods: Query<(&GlobalTransform, &ChildOf, &mut Visibility), (With<deco::Floodlight>, Without<deco::WorkLight>, Without<deco::MarkerSet>, Without<deco::WorkLenses>)>,
    mut work: Query<(&ChildOf, &mut Visibility), (With<deco::WorkLight>, Without<deco::MarkerSet>, Without<deco::WorkLenses>)>,
    mut sets: Query<(&ChildOf, &mut Visibility, Has<deco::MarkerSet>), (Or<(With<deco::MarkerSet>, With<deco::WorkLenses>)>, Without<deco::Floodlight>, Without<deco::WorkLight>)>,
) {
    let (p, parent) = *player;
    let flown = (p.mode == crate::player::Mode::Piloting).then(|| crate::player::vessel_of(parent.parent(), &is_ship, &parents)).flatten();
    // At the helm: L for the work lights, N for the marker lights.
    if let (Some(v), false) = (flown, controls.scripted) {
        if let Ok(mut l) = ships.get_mut(v) {
            if keys.just_pressed(KeyCode::KeyL) {
                l.work = !l.work;
            }
            if keys.just_pressed(KeyCode::KeyN) {
                l.markers = !l.markers;
            }
        }
    }
    // (Debug: BTF_SHIPLIGHTS=1 puts every ship's work lights on.)
    let all = std::env::var_os("BTF_SHIPLIGHTS").is_some();
    let show = |on: bool| if on { Visibility::Inherited } else { Visibility::Hidden };
    for (of, mut v) in &mut work {
        let on = all || ships.get(of.parent()).is_ok_and(|l| l.work);
        v.set_if_neq(show(on));
    }
    for (of, mut v, marker) in &mut sets {
        let on = ships.get(of.parent()).is_ok_and(|l| if marker { l.markers } else { l.work || all });
        v.set_if_neq(show(on));
    }
    // Floods light the collars and flanks with the markers, when you're
    // near enough to see.
    let Some(c) = cam.iter().next().map(|g| g.translation()) else { return };
    for (g, of, mut v) in &mut floods {
        let near = g.translation().distance_squared(c) < 450.0 * 450.0;
        let on = near && ships.get(of.parent()).is_ok_and(|l| l.markers);
        v.set_if_neq(show(on));
    }
}

/// The camera behind the cockpit screens of ships without bow glass.
#[derive(Component)]
pub(crate) struct BowCam;

/// While you're aboard a ship whose bridge shows its bow on a screen, a
/// camera rides its nose and renders to that screen; otherwise it's off.
/// (One wide picture: each screen shows the slice that fits its shape.)
#[allow(clippy::too_many_arguments)]
fn bow_feed(
    mut commands: Commands,
    fa: Option<Res<kit::FleetAssets>>,
    sky: Res<crate::world::SkyboxImage>,
    player: Single<(&crate::player::Player, &ChildOf)>,
    is_ship: Query<(), With<Ship>>,
    parents: Query<&ChildOf>,
    feeds: Query<&plan::FeedPoint>,
    mut cam: Query<(Entity, &mut Camera, Option<&ChildOf>), With<BowCam>>,
    time: Res<Time>,
    mut shot: Local<bool>,
) {
    let Some(fa) = fa else { return };
    let (p, parent) = *player;
    // (Walking or flying: the screens are on while you're aboard.)
    let _ = p;
    let flown = crate::player::vessel_of(parent.parent(), &is_ship, &parents);
    let point = flown.and_then(|v| feeds.get(v).ok().map(|f| (v, f.0)));
    let Ok((e, mut c, on)) = cam.single_mut() else {
        commands.spawn((
            BowCam,
            Camera3d::default(),
            Camera { order: -1, is_active: false, ..default() },
            bevy::camera::RenderTarget::Image(fa.feed_image.clone().into()),
            Projection::Perspective(PerspectiveProjection { fov: 42f32.to_radians(), near: 0.3, far: 3.0e6, ..default() }),
            bevy::core_pipeline::tonemapping::Tonemapping::TonyMcMapface,
            bevy::core_pipeline::Skybox { image: sky.0.clone(), brightness: 900.0, rotation: Quat::IDENTITY },
            Transform::default(),
        ));
        return;
    };
    c.is_active = point.is_some();
    // (Debug: BTF_FEEDSHOT=<png> saves what the feed sees, once, while flying.)
    if let (Ok(path), true) = (std::env::var("BTF_FEEDSHOT"), point.is_some()) {
        if !*shot && time.elapsed_secs() > 13.0 {
            *shot = true;
            commands.spawn(bevy::render::view::screenshot::Screenshot::image(fa.feed_image.clone())).observe(bevy::render::view::screenshot::save_to_disk(path));
        }
    }
    if let Some((v, at)) = point {
        if on.map(|o| o.parent()) != Some(v) {
            commands.entity(e).insert((ChildOf(v), Transform::from_translation(at)));
        }
    }
}

/// One of a station's six ops cameras (its index in `plan::OpsEyes`).
#[derive(Component)]
pub(crate) struct OpsCam(usize);

/// While you're aboard a station, its six ops cameras ride its hull and
/// render into the ops band's picture, each into its own tile; otherwise
/// they're off.
#[allow(clippy::too_many_arguments)]
fn ops_feed(
    mut commands: Commands,
    fa: Option<Res<kit::FleetAssets>>,
    sky: Res<crate::world::SkyboxImage>,
    player: Single<&ChildOf, With<crate::player::Player>>,
    is_ship: Query<(), With<Ship>>,
    parents: Query<&ChildOf>,
    eyes: Query<&plan::OpsEyes>,
    mut cams: Query<(Entity, &OpsCam, &mut Camera, Option<&ChildOf>)>,
    time: Res<Time>,
    mut shot: Local<bool>,
    (frames, colliders): (Query<&GlobalTransform>, Query<(&crate::physics::Collider, &GlobalTransform)>),
) {
    let Some(fa) = fa else { return };
    if cams.is_empty() {
        let t = plan::OPS_TILE;
        for i in 0..6usize {
            let (col, row) = ((i % 3) as u32, (i / 3) as u32);
            commands.spawn((
                OpsCam(i),
                Camera3d::default(),
                Camera {
                    order: -10 + i as isize,
                    is_active: false,
                    viewport: Some(bevy::camera::Viewport { physical_position: UVec2::new(col * t.x, row * t.y), physical_size: t, ..default() }),
                    ..default()
                },
                bevy::camera::RenderTarget::Image(fa.ops_image.clone().into()),
                // (90 degrees across a 4:3 tile, so the ring joins up.)
                Projection::Perspective(PerspectiveProjection { fov: 2.0 * 0.75f32.atan(), near: 0.5, far: 3.0e6, ..default() }),
                bevy::core_pipeline::tonemapping::Tonemapping::TonyMcMapface,
                bevy::core_pipeline::Skybox { image: sky.0.clone(), brightness: 900.0, rotation: Quat::IDENTITY },
                Transform::default(),
            ));
        }
        return;
    }
    let aboard = crate::player::vessel_of(player.parent(), &is_ship, &parents);
    let point = aboard.and_then(|v| eyes.get(v).ok().map(|e| (v, *e)));
    // (Debug: BTF_OPSSHOT=<png> saves the ops picture once, 13 s in.)
    if let (Ok(path), true) = (std::env::var("BTF_OPSSHOT"), point.is_some()) {
        if !*shot && time.elapsed_secs() > 13.0 {
            *shot = true;
            commands.spawn(bevy::render::view::screenshot::Screenshot::image(fa.ops_image.clone())).observe(bevy::render::view::screenshot::save_to_disk(path));
        }
    }
    for (e, OpsCam(i), mut c, on) in &mut cams {
        c.is_active = point.is_some();
        if let Some((v, eyes)) = point {
            if on.map(|o| o.parent()) != Some(v) {
                let (mut at, look, up) = eyes.0[*i];
                // (Out along its line until it's clear of everything solid:
                // a ship parked off the station, a tower of its own. Inside
                // one, the camera saw only that ship's inner walls.)
                if let Ok(g) = frames.get(v) {
                    for _ in 0..80 {
                        let p = g.transform_point(at);
                        if !colliders.iter().any(|(c, cg)| crate::physics::penetrate_world(c, cg, p, 4.0).is_some()) {
                            break;
                        }
                        at += look * 10.0;
                    }
                }
                commands.entity(e).insert((ChildOf(v), Transform::from_translation(at).looking_to(look, up)));
            }
        }
    }
}

/// Makes a big ship flyable from the helm on its bridge: slow, heavy, and
/// too big to dock (it takes ships at its collars; it doesn't go to them).
fn big_vessel(cx: &mut Ctx, built: &plan::Built, class: Class) {
    use crate::ship::Thrusters;
    let (lo, hi) = built.hull.bounds();
    let len = hi.z - lo.z;
    let thr = match class {
        Class::Warship => Thrusters { main: 9.0, retro: 5.0, lateral: 2.5, vertical: 2.5, max_rate: Vec3::new(0.35, 0.3, 0.4), ang_accel: 0.45 },
        Class::Big => Thrusters { main: 4.0, retro: 2.0, lateral: 1.0, vertical: 1.0, max_rate: Vec3::new(0.15, 0.12, 0.18), ang_accel: 0.18 },
        Class::Small => Thrusters { main: 14.0, retro: 7.0, lateral: 5.0, vertical: 5.0, max_rate: Vec3::new(0.9, 0.8, 1.2), ang_accel: 1.6 },
        // Station-keeping thrusters: enough to hold station, or to creep.
        Class::Station => Thrusters { main: 1.2, retro: 1.2, lateral: 0.6, vertical: 0.6, max_rate: Vec3::new(0.05, 0.04, 0.06), ang_accel: 0.05 },
        _ => Thrusters { main: 6.0, retro: 3.0, lateral: 1.5, vertical: 1.5, max_rate: Vec3::new(0.25, 0.2, 0.3), ang_accel: 0.3 },
    };
    cx.c.entity(built.root).insert((
        Ship::at_rest(),
        thr,
        crate::ship::Vessel { name: built.name, chase: Vec3::new(0.0, len * 0.3 + 3.0, len * 1.2 + 6.0), bounds: (lo - Vec3::splat(1.0), hi + Vec3::splat(1.0)) },
        crate::ship::HullClass::Freighter,
    ));
    // It collides as a chain of spheres down each hull body, each as big as
    // the body is thin there (one sphere round a 300 m ship would hit
    // everything for a hundred metres round).
    let (samples, widest) = hull_samples(&built.hull);
    cx.c.entity(built.root).insert((crate::physics::HullRadius(widest), crate::physics::HullSamples(samples)));
}

/// A hull as a chain of spheres down each body (centre, radius), and the
/// biggest of them.
pub(crate) fn hull_samples(hull: &hull::Hull) -> (Vec<(Vec3, f32)>, f32) {
    let mut samples = Vec::new();
    let mut widest = 1.0f32;
    for v in &hull.vols {
        let (z0, z1) = v.z_range();
        let mut z = z0;
        while z <= z1 {
            if let Some(k) = v.at(z) {
                let r = k.rx.min(k.ry) * 0.95;
                if r > 0.5 {
                    samples.push((Vec3::new(v.cx, k.cy, z), r));
                    widest = widest.max(r);
                }
                z += r.max(1.0);
            } else {
                z += 1.0;
            }
        }
    }
    (samples, widest)
}

/// Interiors sit inside closed hulls: no sunlight reaches them, so they
/// needn't cast sun shadows (thousands of meshes kept out of the shadow maps).
fn interiors_unshadowed(mut commands: Commands, levels: Query<Entity, With<FleetLevel>>, tree: Query<&Children>, meshes: Query<(), With<Mesh3d>>) {
    for l in &levels {
        for e in tree.iter_descendants(l) {
            if meshes.contains(e) {
                commands.entity(e).insert(NotShadowCaster);
            }
        }
    }
}

/// Anyone and anything that comes aboard later (crews, their clothes, what
/// they carry) is kept out of the sun's shadow maps too, like the rest of
/// the interior. (Hundreds of skinned people, drawn again for every
/// shadow cascade, were most of the frame.)
fn late_unshadowed(mut commands: Commands, new: Query<(Entity, &ChildOf), (Added<Mesh3d>, Without<NotShadowCaster>)>, parents: Query<&ChildOf>, levels: Query<(), With<FleetLevel>>) {
    for (e, c) in &new {
        if std::iter::once(c.parent()).chain(parents.iter_ancestors(c.parent())).any(|a| levels.contains(a)) {
            commands.entity(e).insert(NotShadowCaster);
        }
    }
}

/// GPU occlusion culling on your eye: what's behind a wall (the rest of a
/// station, the ships outside its hull) isn't drawn. Not in safe mode, nor
/// with BTF_NO_OCCLUSION=1.
fn occlusion(mut commands: Commands, cams: Query<Entity, With<crate::player::PlayerCamera>>) {
    if crate::settings::safe_mode() || std::env::var_os("BTF_NO_OCCLUSION").is_some() {
        return;
    }
    for c in &cams {
        commands.entity(c).insert((bevy::core_pipeline::prepass::DepthPrepass, bevy::render::experimental::occlusion_culling::OcclusionCulling));
    }
}

/// The plain fittings inside (just a mesh, a material and a place: nothing
/// that moves, lights, opens or answers) are merged, per level, per
/// material, per 20 m block, into one mesh each: a station's thousands of
/// draws become a few hundred. (BTF_NO_MERGE=1 leaves them be.)
fn merge_interiors(world: &mut World) {
    use bevy::ecs::component::ComponentId;
    use bevy::mesh::PrimitiveTopology;
    if std::env::var_os("BTF_NO_MERGE").is_some() {
        return;
    }
    let levels: Vec<Entity> = world.query_filtered::<Entity, With<FleetLevel>>().iter(world).collect();
    let Some(&l0) = levels.first() else { return };
    // What a plain mesh carries (Bevy's own parts, found from a probe):
    // anything more marks something with a job of its own.
    let probe = world.spawn((Mesh3d::default(), MeshMaterial3d::<StandardMaterial>::default(), Transform::default(), NotShadowCaster, ChildOf(l0))).id();
    let plain: std::collections::HashSet<ComponentId> = world.entity(probe).archetype().components().iter().copied().collect();
    world.entity_mut(probe).despawn();
    type Group = (Handle<StandardMaterial>, Vec<(Entity, Handle<Mesh>, Transform)>);
    let mut groups: std::collections::HashMap<(Entity, AssetId<StandardMaterial>, IVec3), Group> = Default::default();
    for &l in &levels {
        let Some(kids) = world.get::<Children>(l) else { continue };
        let kids: Vec<Entity> = kids.iter().collect();
        for k in kids {
            let e = world.entity(k);
            if !e.archetype().components().iter().all(|c| plain.contains(c)) || e.get::<Visibility>() == Some(&Visibility::Hidden) {
                continue;
            }
            let (Some(m), Some(mat), Some(t)) = (e.get::<Mesh3d>(), e.get::<MeshMaterial3d<StandardMaterial>>(), e.get::<Transform>()) else { continue };
            let cell = (t.translation / 20.0).floor().as_ivec3();
            groups.entry((l, mat.0.id(), cell)).or_insert_with(|| (mat.0.clone(), Vec::new())).1.push((k, m.0.clone(), *t));
        }
    }
    let ok = [Mesh::ATTRIBUTE_POSITION.id, Mesh::ATTRIBUTE_NORMAL.id, Mesh::ATTRIBUTE_UV_0.id, Mesh::ATTRIBUTE_TANGENT.id];
    let (mut before, mut after) = (0, 0);
    world.resource_scope(|world, mut meshes: Mut<Assets<Mesh>>| {
        for ((l, _, _), (mat, items)) in groups {
            if items.len() < 2 {
                continue;
            }
            let mut b = batch::Batch::default();
            let mut used = Vec::new();
            for (e, h, t) in &items {
                let Some(m) = meshes.get(h) else { continue };
                if m.primitive_topology() != PrimitiveTopology::TriangleList || m.attributes().any(|(a, _)| !ok.contains(&a.id)) {
                    continue;
                }
                b.add(m, t);
                used.push(*e);
            }
            if used.len() < 2 {
                continue;
            }
            let Some(merged) = b.build() else { continue };
            world.spawn((Mesh3d(meshes.add(merged)), MeshMaterial3d(mat), Transform::default(), NotShadowCaster, ChildOf(l)));
            before += used.len();
            after += 1;
            for e in used {
                world.entity_mut(e).despawn();
            }
        }
    });
    info!("interiors: {before} fittings merged into {after} meshes");
}

/// Far from a ship, its interior is switched off (and its meshes put aside),
/// a level at a time. Never the level you're on, never a ship docked there.
#[allow(clippy::too_many_arguments)]
fn cull(
    time: Res<Time>,
    mut next: Local<f32>,
    mut state: Local<std::collections::HashMap<Entity, bool>>,
    mut commands: Commands,
    cam: Query<&GlobalTransform, With<crate::player::PlayerCamera>>,
    player: Query<&ChildOf, With<crate::player::Player>>,
    levels: Query<(Entity, &FleetLevel, &GlobalTransform, &Children)>,
    mut vis: Query<&mut Visibility>,
    skip: Query<(), Or<(With<DockingPort>, With<Ship>, With<crate::combat::Health>)>>,
    tree: Query<&Children>,
    meshes: Query<&Mesh3d, Without<bevy::mesh::skinning::SkinnedMesh>>,
    stowed: Query<&StowedMesh>,
) {
    let t = time.elapsed_secs();
    if t < *next {
        return;
    }
    *next = t + 0.3;
    let Some(c) = cam.iter().next().map(|g| g.translation()) else { return };
    let on = player.iter().next().map(|p| p.parent());
    for (e, lv, gt, kids) in &levels {
        let local = gt.affine().inverse().transform_point3(c);
        let d = local.clamp(lv.bounds.0, lv.bounds.1).distance(local);
        let far = on != Some(e) && d > 140.0;
        if state.get(&e) == Some(&far) {
            continue;
        }
        state.insert(e, far);
        let mut stack = Vec::new();
        for k in kids.iter() {
            if skip.contains(k) {
                continue;
            }
            if let Ok(mut v) = vis.get_mut(k) {
                v.set_if_neq(if far { Visibility::Hidden } else { Visibility::Inherited });
            }
            stack.push(k);
        }
        while let Some(x) = stack.pop() {
            if skip.contains(x) {
                continue;
            }
            if far {
                if let Ok(m) = meshes.get(x) {
                    commands.entity(x).insert(StowedMesh(m.0.clone())).remove::<Mesh3d>();
                }
            } else if let Ok(m) = stowed.get(x) {
                commands.entity(x).insert(Mesh3d(m.0.clone())).remove::<StowedMesh>();
            }
            if let Ok(ch) = tree.get(x) {
                stack.extend(ch.iter());
            }
        }
    }
}

fn find<'a>(ships: impl Iterator<Item = (Entity, &'a FleetShip)>, name: &str) -> Option<Entity> {
    let name = name.to_uppercase();
    ships.into_iter().find(|(_, s)| s.name.to_uppercase().contains(&name)).map(|(e, _)| e)
}

/// Debug: BTF_FLEET=<name>[,level,x,z,yaw] starts you aboard that ship
/// (on its first level, by default just inside its first airlock).
#[allow(clippy::type_complexity)]
fn debug_board(
    mut commands: Commands,
    mut frame: Local<u32>,
    ships: Query<(Entity, &FleetShip, &Children)>,
    levels: Query<(Entity, &crate::ship::Deck), With<FleetLevel>>,
    mut player: Single<(Entity, &mut Transform, &mut crate::player::Player)>,
) {
    let Ok(v) = std::env::var("BTF_FLEET") else { return };
    *frame += 1;
    if *frame != 5 {
        return;
    }
    let mut parts = v.split(',');
    let name = parts.next().unwrap_or_default();
    let nums: Vec<f32> = parts.filter_map(|x| x.parse().ok()).collect();
    let Some(ship) = find(ships.iter().map(|(e, s, _)| (e, s)), name) else { return };
    let Ok((_, _, kids)) = ships.get(ship) else { return };
    let lvls: Vec<(Entity, &crate::ship::Deck)> = kids.iter().filter_map(|k| levels.get(k).ok()).collect();
    let li = nums.first().map(|n| *n as usize).unwrap_or(0).min(lvls.len().saturating_sub(1));
    let Some((le, deck)) = lvls.get(li) else { return };
    let (pe, ref mut tf, ref mut p) = *player;
    p.mode = crate::player::Mode::Walking;
    if nums.len() >= 3 {
        tf.translation = Vec3::new(nums[1], 0.0, nums[2]);
        p.yaw = nums.get(3).copied().unwrap_or(0.0);
    } else if let Some(a) = deck.airlocks.first() {
        // (BTF_FLEET_BACK=<m>: start that far in from the collar face.)
        let back = std::env::var("BTF_FLEET_BACK").ok().and_then(|v| v.parse().ok()).unwrap_or(3.5);
        tf.translation = a.center - a.outward * back;
        tf.translation.y = 0.0;
        p.yaw = (a.outward.x).atan2(a.outward.z);
    } else if let Some(f) = deck.floors.first() {
        tf.translation = Vec3::new(f.center().x, 0.0, f.center().y);
    }
    tf.rotation = Quat::IDENTITY;
    commands.entity(pe).insert(ChildOf(*le));
    println!("FLEET board {name} level {li} at {:?}", tf.translation);
    println!("FLEET chairs {:?}", deck.chairs);
    for r in &deck.ramps {
        println!("FLEET ramp x {:.1}..{:.1} z {:.1}..{:.1} (rise {} at z {:.1}..{:.1})", r.rect.min.x, r.rect.max.x, r.rect.min.y, r.rect.max.y, r.y1, r.from, r.to);
    }
    for h in &deck.hatches {
        println!("FLEET hatch {:?} {}", h.pos, h.label);
    }
}

/// Debug: BTF_FLEETDOCK=<name>[,collar][,craft] clamps your freighter (or
/// that fleet craft) to that ship's docking collar (the first, or the one
/// numbered) at 4 s, and reports what opened at 9 s.
#[allow(clippy::type_complexity)]
fn debug_dock(
    mut commands: Commands,
    time: Res<Time>,
    mut stage: Local<u8>,
    ships: Query<(Entity, &FleetShip)>,
    mut craft: Query<(Entity, &mut Ship, &crate::ship::Airlock, Option<&crate::ship::Span>, Option<&crate::ship::Vessel>, Has<crate::ship::PlayerShip>)>,
    mut ports: Query<(Entity, &mut DockingPort, &ChildOf, Option<&crate::docking::CollarReach>)>,
    parents: Query<&ChildOf>,
    decks: Query<(Entity, &crate::ship::Deck)>,
    doors: Query<&crate::ship::Door>,
) {
    let Ok(arg) = std::env::var("BTF_FLEETDOCK") else { return };
    let mut parts = arg.split(',');
    let name = parts.next().unwrap_or_default().to_string();
    let rest: Vec<&str> = parts.collect();
    let which = rest.iter().find_map(|p| p.parse::<usize>().ok()).unwrap_or(1).max(1);
    let guest = rest.iter().find(|p| p.parse::<usize>().is_err()).map(|s| s.to_string());
    let t = time.elapsed_secs();
    if *stage == 0 && t > 4.0 {
        *stage = 1;
        let Some(ship) = find(ships.iter(), &name) else { return };
        let fe = match &guest {
            Some(g) => find(ships.iter(), g),
            None => craft.iter().find(|c| c.5).map(|c| c.0),
        };
        let Some(fe) = fe else { println!("FLEETDOCK no craft"); return };
        let Ok((_, mut s, airlock, span, vessel, _)) = craft.get_mut(fe) else { println!("FLEETDOCK craft can't dock"); return };
        let airlock = *airlock;
        let size = span.map(|s| (s.0, s.1)).or(vessel.map(|v| v.bounds)).unwrap_or((Vec3::splat(-5.0), Vec3::splat(5.0)));
        let mut list: Vec<_> = ports.iter_mut().filter(|(_, _, p, _)| parents.get(p.parent()).is_ok_and(|g| g.parent() == ship)).collect();
        list.sort_by_key(|(e, ..)| *e);
        let Some((pe, port, _, reach)) = list.get_mut(which - 1) else { println!("FLEETDOCK no collar {which} on {name}"); return };
        if let Some(r) = reach {
            (port.extra, port.theirs) = crate::docking::split_reach(r.fit(&airlock, size), r.nz as f32, crate::docking::span_len(size));
        }
        let to = port.clamp_for(&airlock);
        port.occupant = Some(fe);
        s.docked = true;
        s.vel = Vec3::ZERO;
        commands.entity(fe).insert((ChildOf(*pe), to));
        println!("FLEETDOCK {} -> {name} collar {which} at {:?} (collar runs out {:.1} m more, the craft's {:.1} m)", guest.as_deref().unwrap_or("freighter"), to.translation, port.extra, port.theirs);
    }
    if *stage == 1 && t > 9.0 {
        *stage = 2;
        for (e, d) in &decks {
            for a in &d.airlocks {
                if a.open {
                    println!("FLEETDOCK airlock OPEN on {e:?} at {:?}", a.center);
                }
            }
        }
        let open = doors.iter().filter(|d| d.t > 0.5).count();
        println!("FLEETDOCK doors open: {open}");
    }
}

/// Debug: BTF_FLEETVIEW=<name>[,distance,yaw,pitch] frames that ship from outside.
fn debug_view(
    ships: Query<(&FleetShip, &GlobalTransform), Without<crate::player::PlayerCamera>>,
    mut cam: Single<(&mut Transform, &ChildOf), With<crate::player::PlayerCamera>>,
    globals: Query<&GlobalTransform, Without<crate::player::PlayerCamera>>,
) {
    // (BTF_FLEETEYE=<name>,ex,ey,ez,tx,ty,tz: from a point to a point, both
    // in the ship's own space.)
    if let Ok(v) = std::env::var("BTF_FLEETEYE") {
        let mut parts = v.split(',');
        let name = parts.next().unwrap_or_default().to_uppercase();
        let n: Vec<f32> = parts.filter_map(|x| x.parse().ok()).collect();
        let Some((_, tf)) = ships.iter().find(|(s, _)| s.name.to_uppercase().contains(&name)) else { return };
        if n.len() < 6 {
            return;
        }
        let (eye, at) = (tf.transform_point(Vec3::new(n[0], n[1], n[2])), tf.transform_point(Vec3::new(n[3], n[4], n[5])));
        let (ref mut ctf, parent) = *cam;
        let Ok(pgt) = globals.get(parent.parent()) else { return };
        let want = Transform::from_translation(eye).looking_at(at, tf.up().as_vec3());
        **ctf = Transform::from_matrix(pgt.affine().inverse() * want.to_matrix());
        return;
    }
    let Ok(v) = std::env::var("BTF_FLEETVIEW") else { return };
    let mut parts = v.split(',');
    let name = parts.next().unwrap_or_default().to_uppercase();
    let nums: Vec<f32> = parts.filter_map(|x| x.parse().ok()).collect();
    let Some((s, tf)) = ships.iter().find(|(s, _)| s.name.to_uppercase().contains(&name)) else { return };
    let size = (s.bounds.1 - s.bounds.0).max_element();
    let dist = nums.first().copied().unwrap_or(1.1) * size;
    let yaw = nums.get(1).copied().unwrap_or(0.7);
    let pitch = nums.get(2).copied().unwrap_or(0.35);
    let centre = tf.transform_point((s.bounds.0 + s.bounds.1) * 0.5);
    let dir = tf.rotation() * (Quat::from_rotation_y(yaw) * Quat::from_rotation_x(-pitch) * Vec3::NEG_Z);
    let eye = centre - dir * dist;
    let (ref mut ctf, parent) = *cam;
    let Ok(pgt) = globals.get(parent.parent()) else { return };
    let want = Transform::from_translation(eye).looking_at(centre, Vec3::Y);
    **ctf = Transform::from_matrix(pgt.affine().inverse() * want.to_matrix());
}

/// A ship's decks grouped by floor height (levels side by side at the same
/// height, a hull and its pods, are one floor), each with its x offset.
pub(crate) fn plan_floors<'a>(_ship: &FleetShip, levels: impl Iterator<Item = (&'a crate::ship::Deck, &'a Transform)>) -> Vec<(f32, Vec<(&'a crate::ship::Deck, f32)>)> {
    let mut out: Vec<(f32, Vec<(&crate::ship::Deck, f32)>)> = Vec::new();
    for (deck, tf) in levels {
        let y = tf.translation.y;
        match out.iter_mut().find(|(fy, _)| (fy - y).abs() < 0.01) {
            Some((_, v)) => v.push((deck, tf.translation.x)),
            None => out.push((y, vec![(deck, tf.translation.x)])),
        }
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out
}

/// Draws one floor of a ship as an image: floors, walls, furniture,
/// airlocks red, lifts and ladders cyan, stairs green, helm seats yellow.
/// `blue` draws it as a blueprint. Returns (width, height, pixels, the
/// ship-space corner at pixel (4, 4), pixels per metre).
pub(crate) fn rasterize(ship: &FleetShip, decks: &[(&crate::ship::Deck, f32)], blue: bool) -> (usize, usize, Vec<[u8; 3]>, Vec2, f32) {
    let (mut lo, mut hi) = (ship.bounds.0, ship.bounds.1);
    let ppm = if hi.z - lo.z > 300.0 { 4.0 } else { 10.0 };
    if blue {
        // A blueprint is cropped to the decks themselves.
        let rects = decks.iter().flat_map(|(d, ox)| d.floors.iter().map(move |r| (r.min + Vec2::X * ox, r.max + Vec2::X * ox)));
        let (a, b) = rects.fold((Vec2::splat(f32::MAX), Vec2::splat(f32::MIN)), |(a, b), (mn, mx)| (a.min(mn), b.max(mx)));
        if a.x < b.x {
            lo = Vec3::new(a.x - 1.0, lo.y, a.y - 1.0);
            hi = Vec3::new(b.x + 1.0, hi.y, b.y + 1.0);
        }
    }
    let pad = if blue { 1.0 } else { 8.0 };
    let (lo, hi) = (lo - Vec3::splat(pad), hi + Vec3::splat(pad));
    let (w, h) = (((hi.x - lo.x) * ppm) as usize + 8, ((hi.z - lo.z) * ppm) as usize + 8);
    let pal = |plan: [u8; 3], bp: [u8; 3]| if blue { bp } else { plan };
    let mut img = vec![pal([12, 12, 16], [10, 28, 60]); w * h];
    if blue {
        // Blueprint grid: a line every 5 m.
        let step = (5.0 * ppm) as usize;
        for y in 0..h {
            for x in 0..w {
                if (x + 4) % step == 0 || (y + 4) % step == 0 {
                    img[y * w + x] = [18, 42, 82];
                }
            }
        }
    }
    for (deck, ox) in decks {
        let px = |p: Vec2| -> (i64, i64) { (((p.x + ox - lo.x) * ppm) as i64 + 4, ((p.y - lo.z) * ppm) as i64 + 4) };
        let fill = |img: &mut Vec<[u8; 3]>, a: Vec2, b: Vec2, c: [u8; 3]| {
            let (x0, y0) = px(a.min(b));
            let (x1, y1) = px(a.max(b));
            for y in y0.max(0)..=y1.min(h as i64 - 1) {
                for x in x0.max(0)..=x1.min(w as i64 - 1) {
                    img[y as usize * w + x as usize] = c;
                }
            }
        };
        for f in &deck.floors {
            fill(&mut img, f.min, f.max, pal([70, 70, 78], [32, 66, 120]));
        }
        for r in &deck.ramps {
            fill(&mut img, r.rect.min, r.rect.max, pal([40, 140, 60], [60, 170, 110]));
        }
        for (b, top) in deck.boxes.iter().zip(&deck.tops) {
            let c = if *top > 1.9 { pal([235, 235, 235], [215, 235, 255]) } else { pal([60, 80, 150], [70, 110, 170]) };
            fill(&mut img, b.min, b.max, c);
        }
        for (c, r) in &deck.circles {
            fill(&mut img, *c - Vec2::splat(*r * 0.7), *c + Vec2::splat(*r * 0.7), pal([220, 130, 40], [120, 160, 210]));
        }
        for a in &deck.airlocks {
            let c = a.center.xz();
            fill(&mut img, c - Vec2::splat(0.6), c + Vec2::splat(0.6), [240, 30, 30]);
        }
        for hch in &deck.hatches {
            let c = hch.pos.xz();
            let col = if hch.target.is_some() { [40, 230, 240] } else { [120, 40, 40] };
            fill(&mut img, c - Vec2::splat(0.35), c + Vec2::splat(0.35), col);
        }
        for c in &deck.chairs {
            fill(&mut img, c.xz() - Vec2::splat(0.3), c.xz() + Vec2::splat(0.3), [250, 230, 40]);
        }
    }
    (w, h, img, Vec2::new(lo.x, lo.z), ppm)
}

/// Debug: BTF_FLEETPLAN=<dir> writes every fleet level's floor plan as a
/// PPM (10 px/m; floors grey, walls white, low furniture dark blue, round
/// things orange, airlocks red, lifts/ladders cyan, stairs green, helm
/// seats yellow, crew posts magenta), then exits.
fn dump_plans(
    mut frame: Local<u32>,
    ships: Query<(&FleetShip, &Children)>,
    levels: Query<(&crate::ship::Deck, &Transform), With<FleetLevel>>,
    mut exit: MessageWriter<AppExit>,
) {
    // (BTF_HELMCHECK: list every fleet ship with no seat to fly it from.)
    if std::env::var_os("BTF_HELMCHECK").is_some() {
        *frame += 1;
        if *frame == 4 {
            for (ship, kids) in &ships {
                let n: usize = kids.iter().filter_map(|k| levels.get(k).ok()).map(|(d, _)| d.chairs.len()).sum();
                let at: Vec<String> = kids.iter().filter_map(|k| levels.get(k).ok().map(|(d, _)| d)).enumerate().flat_map(|(i, d)| d.chairs.iter().map(move |c| format!("level {i} at {:.1},{:.1}", c.x, c.z))).collect();
                println!("HELMCHECK {} {n} {}", ship.name, at.join(" "));
            }
            exit.write(AppExit::Success);
        }
        return;
    }
    let Ok(dir) = std::env::var("BTF_FLEETPLAN") else { return };
    *frame += 1;
    if *frame != 4 {
        return;
    }
    let _ = std::fs::create_dir_all(&dir);
    for (ship, kids) in &ships {
        let floors = plan_floors(ship, kids.iter().filter_map(|k| levels.get(k).ok()));
        for (li, (_, decks)) in floors.iter().enumerate() {
            let (w, h, img, ..) = rasterize(ship, decks, false);
            let name = format!("{dir}/{}_{li}.ppm", ship.name.replace(' ', "_"));
            let mut out = format!("P6 {w} {h} 255\n").into_bytes();
            for p in &img {
                out.extend_from_slice(p);
            }
            let _ = std::fs::write(&name, out);
        }
    }
    println!("FLEETPLAN written to {dir}");
    exit.write(AppExit::Success);
}

/// Debug: with BTF_FLEET set, where you are each 2 s (deck and position).
fn trace(time: Res<Time>, mut last: Local<i32>, player: Query<(&Transform, &ChildOf), With<crate::player::Player>>, names: Query<&Name>, mut keys: ResMut<ButtonInput<KeyCode>>) {
    if std::env::var_os("BTF_FLEET").is_none() {
        return;
    }
    // (BTF_FLEET_USE: press F once at 5 s, to try a lift or hatch.
    // BTF_FLEET_DELAY=<s>: everything below that much later.)
    let t = time.elapsed_secs() - std::env::var("BTF_FLEET_DELAY").ok().and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
    if std::env::var_os("BTF_FLEET_USE").is_some() && (5.0..5.1).contains(&t) {
        keys.press(KeyCode::KeyF);
    } else if std::env::var_os("BTF_FLEET_USE").is_some() && (5.1..5.3).contains(&t) {
        keys.release(KeyCode::KeyF);
    }
    // (BTF_FLEET_USE=2: and again at 9 s.)
    if std::env::var("BTF_FLEET_USE").is_ok_and(|v| v == "2") {
        if (9.0..9.1).contains(&t) {
            keys.press(KeyCode::KeyF);
        } else if (9.1..9.3).contains(&t) {
            keys.release(KeyCode::KeyF);
        }
    }
    // (BTF_FLEET_LIGHTS: L at 7 s, work lights on.)
    if std::env::var_os("BTF_FLEET_LIGHTS").is_some() {
        if (7.0..7.1).contains(&t) {
            keys.press(KeyCode::KeyL);
        } else if (7.1..7.3).contains(&t) {
            keys.release(KeyCode::KeyL);
        }
    }
    // (BTF_FLEET_LAUNCH: then G at 8 s to launch, W held from 9 s.)
    if std::env::var_os("BTF_FLEET_LAUNCH").is_some() {
        if (8.0..8.1).contains(&t) {
            keys.press(KeyCode::KeyG);
        } else if (8.1..8.3).contains(&t) {
            keys.release(KeyCode::KeyG);
        } else if (9.0..10.5).contains(&t) {
            keys.press(KeyCode::KeyW);
        } else if (10.5..10.7).contains(&t) {
            keys.release(KeyCode::KeyW);
        } else if std::env::var_os("BTF_FLEET_REDOCK").is_some() && (14.0..14.1).contains(&t) {
            // (BTF_FLEET_REDOCK: and G again at 14 s, to dock back.)
            keys.press(KeyCode::KeyG);
        } else if (14.1..14.3).contains(&t) {
            keys.release(KeyCode::KeyG);
        }
    }
    let k = (time.elapsed_secs() / 2.0) as i32;
    if k == *last {
        return;
    }
    *last = k;
    if let Ok((tf, p)) = player.single() {
        let n = names.get(p.parent()).map(|n| n.as_str().to_string()).unwrap_or_default();
        println!("FLEET trace t={} on '{n}' at {:.2?}", k * 2, tf.translation);
    }

}
