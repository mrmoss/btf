//! BTF — proof of concept.
//!
//! You are one person aboard a small freighter. Walk its decks, take the helm,
//! fly with Newtonian physics, then get up and wander while it coasts.

mod alien;
mod atmo;
mod audio;
mod bazaar;
mod boarding;
mod colony;
mod clothes;
mod combat;
mod critters;
mod customize;
mod debug;
mod detail;
mod derelict;
mod docking;
mod fighter;
mod fleet;
#[cfg(feature = "explorer")]
mod explorer;
mod gear;
mod guns;
mod humanoid;
mod law;
mod loot;
mod map;
mod moon;
mod ordnance;
mod origin;
mod jungle;
mod pace;
mod sites;
mod physics;
mod planet;
mod projectile;
mod props;
mod fauna;
mod gate;
mod hud;
mod meshes;
mod player;
mod ship;
mod shipgen;
mod shipyard;
mod skins;
mod rig;
mod snake;
mod station;
mod textures;
mod trex;
mod universe;
mod world;
mod worlds;

use bevy::prelude::*;

/// Where the game's assets are, however it was launched: an `assets` folder
/// next to the executable or in the current folder (a copied build), else the
/// project's own `assets` folder (set at compile time).
pub fn assets_dir() -> std::path::PathBuf {
    let candidates = [
        std::env::var_os("BTF_ASSETS").map(std::path::PathBuf::from),
        std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join("assets"))),
        std::env::current_dir().ok().map(|d| d.join("assets")),
    ];
    candidates
        .into_iter()
        .flatten()
        .find(|p| p.join("quaternius").is_dir())
        .unwrap_or_else(|| std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets"))
}

fn main() {
    if cfg!(not(feature = "explorer")) && std::env::args().any(|a| a == "--explore") {
        eprintln!("--explore needs the ship explorer: cargo run --release --features explorer -- --explore");
    }
    let mut app = App::new();
    app
        // A command on something already gone (eaten, blown up) is a warning, not a crash.
        .set_error_handler(bevy::ecs::error::warn)
        .add_plugins(
            DefaultPlugins
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: "BTF".into(),
                        present_mode: if std::env::var_os("BTF_NOVSYNC").is_some() { bevy::window::PresentMode::AutoNoVsync } else { bevy::window::PresentMode::AutoVsync },
                        resolution: (1600u32, 900u32).into(),
                        // Fullscreen by default (F11 toggles); the debug screenshot modes stay windowed.
                        mode: if std::env::var_os("BTF_SHOTS").is_some() || std::env::var_os("BTF_LIVE").is_some() {
                            bevy::window::WindowMode::Windowed
                        } else {
                            bevy::window::WindowMode::BorderlessFullscreen(bevy::window::MonitorSelection::Primary)
                        },
                        ..default()
                    }),
                    ..default()
                })
                .set(AssetPlugin { file_path: assets_dir().to_string_lossy().into_owned(), ..default() })
                // (BTF_HEADLESS: no GPU at all, for build-time checks.)
                .set(bevy::render::RenderPlugin {
                    render_creation: {
                        let mut w = bevy::render::settings::WgpuSettings::default();
                        if std::env::var_os("BTF_HEADLESS").is_some() {
                            w.backends = None;
                        }
                        w.into()
                    },
                    ..default()
                }),
        )
        .add_plugins(law::LawPlugin)
        .add_plugins(rig::RigPlugin)
        .add_plugins(props::PropsPlugin)
        .add_plugins(boarding::BoardingPlugin)
        .add_plugins(worlds::WorldsPlugin)
        .add_plugins(shipyard::ShipyardPlugin)
        .add_plugins(atmo::AtmoPlugin)
        .add_plugins(origin::OriginPlugin)
        .add_plugins(pace::PacePlugin)
        .add_plugins(sites::SitesPlugin)
        .add_plugins(clothes::ClothesPlugin)
        .add_plugins(fleet::FleetPlugin)
        .add_plugins(critters::CrittersPlugin)
        .add_plugins(skins::SkinsPlugin)
        .add_plugins(customize::CustomizePlugin)
        .add_plugins(detail::DetailPlugin)
        .add_plugins((
            world::WorldPlugin,
            ship::ShipPlugin,
            station::StationPlugin,
            fighter::FighterPlugin,
            derelict::DerelictPlugin,
            docking::DockingPlugin,
            gate::GatePlugin,
            moon::MoonPlugin,
            planet::PlanetPlugin,
            trex::TrexPlugin,
            snake::SnakePlugin,
            fauna::FaunaPlugin,
            bazaar::BazaarPlugin,
            universe::UniversePlugin,
            ordnance::OrdnancePlugin,
        ))
        .add_plugins((
            combat::CombatPlugin,
            colony::ColonyPlugin,
            physics::PhysicsPlugin,
            projectile::ProjectilePlugin,
            audio::SfxPlugin,
            player::PlayerPlugin,
            hud::HudPlugin,
            gear::GearPlugin,
            map::MapPlugin,
            debug::DebugPlugin,
        ));
    #[cfg(feature = "explorer")]
    app.add_plugins(explorer::ExplorerPlugin);
    app.run();
}
