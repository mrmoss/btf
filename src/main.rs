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
mod exhaust;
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
mod trees;
mod limbs;
mod wander;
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
mod settings;
mod shipyard;
mod skins;
mod rig;
mod snake;
mod swimfx;
mod wildlife;
mod sculpt;
mod station;
mod textures;
mod trex;
mod net;
mod netsync;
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

const HELP: &str = "\
BTF: walk your freighter's decks, fly it, explore.

Usage: btf [options]

Options:
  -h, --help          show this and exit
  --windowed          start in a window this run
  --safe              safe mode: basic GPU features and limits, no MSAA, no shadows.
                      Chosen by itself after a start that crashed or hung.
  --lowspec           the lighter settings used on built-in and Intel GPUs
  --gpu <name>        use the GPU whose name contains this (nvidia, arc, radeon...)
  --backend <api>     graphics API: vulkan, gl, dx12 or metal
  --nofleet           leave out the fleet of other ships and stations (much lighter)
  --host [port]       host a multiplayer game (UDP)
  --join <addr[:port]> join a multiplayer game, taking on the host's universe
  --explore           ship explorer (builds with --features explorer only)

Each option has an environment variable too: BTF_WINDOWED=1, BTF_SAFE=1,
BTF_LOWSPEC=1, BTF_GPU=<name>, BTF_BACKEND=<api>, BTF_NOFLEET=1.
More switches:
  BTF_TEX_MAX=<px>    largest texture size (2048; 1024 on built-in and Intel GPUs;
                      512 in safe mode). Lower it if the game runs out of video memory.
  BTF_PRESENT=<mode>  present mode: fifo, relaxed, mailbox or immediate
  BTF_SCALE=<percent> render scale

Settings: ~/.config/btf/settings.txt (ESC in game). Crash details: ~/.config/btf/crash.log.
In game: ESC menu and settings, F11 fullscreen, F6-F9 go to a world, H hides the help.
";

/// Command-line options become their BTF_* environment variables, which the
/// rest of the game reads.
fn parse_args() {
    let mut args = std::env::args().skip(1).peekable();
    let set = |k: &str, v: &str| {
        // SAFETY: called first thing in main, before any other thread exists.
        unsafe { std::env::set_var(k, v) }
    };
    while let Some(a) = args.next() {
        let (flag, inline) = match a.split_once('=') {
            Some((f, v)) => (f.to_string(), Some(v.to_string())),
            None => (a.clone(), None),
        };
        let mut value = |name: &str| {
            inline.clone().or_else(|| args.next()).unwrap_or_else(|| {
                eprintln!("{name} needs a value (btf --help)");
                std::process::exit(2);
            })
        };
        match flag.as_str() {
            "-h" | "--help" => {
                print!("{HELP}");
                std::process::exit(0);
            }
            "--windowed" => set("BTF_WINDOWED", "1"),
            "--safe" => set("BTF_SAFE", "1"),
            "--lowspec" => set("BTF_LOWSPEC", "1"),
            "--nofleet" => set("BTF_NOFLEET", "1"),
            "--gpu" => set("BTF_GPU", &value("--gpu")),
            "--backend" => set("BTF_BACKEND", &value("--backend")),
            "--explore" => {}
            // (Read by net::prepare.)
            "--host" => {
                if inline.is_none() && args.peek().is_some_and(|v| !v.starts_with("--")) {
                    args.next();
                }
            }
            "--join" => {
                value("--join");
            }
            _ => {
                eprintln!("ignoring unknown option {a} (btf --help lists them)");
            }
        }
    }
}

fn main() {
    parse_args();
    planet::terrain_maps();
    if cfg!(not(feature = "explorer")) && net::explore_requested() {
        eprintln!("--explore needs the ship explorer: cargo run --release --features explorer -- --explore");
    }
    // Hosting, or joining a host (which takes on the host's universe).
    net::prepare();
    // The saved graphics settings (ESC in game), so the window opens as they say.
    let settings = settings::Settings::load();
    // A crash writes its message (and the GPU we were on) to crash.log; a
    // start that never got going is followed by one in safe mode.
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if let Some(p) = settings::crash_log() {
            let gpu = settings::GPU_NAME.get().cloned().unwrap_or_else(|| "(not chosen yet: the crash was starting the renderer)".into());
            // The first panic is the cause; a failing GPU sets off more in
            // other systems, which are only noted after it.
            static FIRST: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
            if FIRST.swap(false, std::sync::atomic::Ordering::SeqCst) {
                let text = format!("BTF crashed.\nGPU: {gpu}\nsafe mode: {}\n{info}\n\n{}\n", settings::safe_mode(), std::backtrace::Backtrace::force_capture());
                if let Some(d) = p.parent() {
                    let _ = std::fs::create_dir_all(d);
                }
                let _ = std::fs::write(&p, text);
            } else {
                use std::io::Write;
                if let Ok(mut f) = std::fs::OpenOptions::new().append(true).open(&p) {
                    let _ = writeln!(f, "\n(then, after it:) {info}");
                }
            }
            eprintln!("(crash details written to {})", p.display());
        }
        default_hook(info);
    }));
    settings::mark_start();
    let mut app = App::new();
    app
        // A command on something already gone (eaten, blown up) is a warning, not a crash.
        .set_error_handler(bevy::ecs::error::warn)
        .add_plugins(
            DefaultPlugins
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: "BTF".into(),
                        // (BTF_NOVSYNC turns vsync off: see settings.rs.)
                        present_mode: settings::present_mode(settings.vsync),
                        resolution: match (settings.display, settings.resolution) {
                            (settings::Display::Windowed, Some(r)) => (r.x, r.y).into(),
                            _ => (1600u32, 900u32).into(),
                        },
                        // Fullscreen by default (F11 toggles); the debug screenshot modes stay windowed.
                        mode: match settings.display {
                            settings::Display::Windowed => bevy::window::WindowMode::Windowed,
                            settings::Display::Borderless => bevy::window::WindowMode::BorderlessFullscreen(bevy::window::MonitorSelection::Primary),
                            settings::Display::Fullscreen => bevy::window::WindowMode::Fullscreen(bevy::window::MonitorSelection::Primary, bevy::window::VideoModeSelection::Current),
                        },
                        ..default()
                    }),
                    ..default()
                })
                // (sctk_adwaita: winit's Wayland title bar warns about GNOME's
                // button layout setting, which it can't parse; harmless.)
                .set(bevy::log::LogPlugin { filter: format!("{},sctk_adwaita=error", bevy::log::DEFAULT_FILTER), ..default() })
                .set(AssetPlugin { file_path: assets_dir().to_string_lossy().into_owned(), ..default() })
                // (BTF_HEADLESS: no GPU at all, for build-time checks.)
                .set(bevy::render::RenderPlugin {
                    render_creation: {
                        let mut w = bevy::render::settings::WgpuSettings::default();
                        if std::env::var_os("BTF_HEADLESS").is_some() {
                            w.backends = None;
                        }
                        // BTF_BACKEND=vulkan|gl|dx12|metal picks the graphics
                        // API (wgpu's WGPU_BACKEND works too): if a driver
                        // misbehaves with one, try another.
                        if let Some(b) = std::env::var("BTF_BACKEND").ok().and_then(|v| match v.to_lowercase().as_str() {
                            "vulkan" | "vk" => Some(bevy::render::settings::Backends::VULKAN),
                            "gl" | "opengl" | "gles" => Some(bevy::render::settings::Backends::GL),
                            "dx12" | "d3d12" => Some(bevy::render::settings::Backends::DX12),
                            "metal" => Some(bevy::render::settings::Backends::METAL),
                            _ => None,
                        }) {
                            w.backends = Some(b);
                        }
                        // BTF_GPU=<part of its name> (nvidia, arc, radeon...):
                        // that GPU, if its driver offers it.
                        if let Ok(n) = std::env::var("BTF_GPU") {
                            w.adapter_name = Some(n.to_lowercase());
                        }
                        if settings::safe_mode() {
                            w.priority = bevy::render::settings::WgpuSettingsPriority::Compatibility;
                        }
                        w.into()
                    },
                    ..default()
                }),
        )
        .add_plugins(SlabLimit)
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
        .add_plugins(sculpt::SculptPlugin)
        .add_plugins((limbs::LimbsPlugin, wander::WanderPlugin))
        .add_plugins(fleet::FleetPlugin)
        .add_plugins(net::NetPlugin)
        .add_plugins(netsync::NetSyncPlugin)
        .add_plugins(critters::CrittersPlugin)
        .add_plugins(swimfx::SwimFxPlugin)
        .add_plugins(wildlife::WildlifePlugin)
        .add_plugins(skins::SkinsPlugin)
        .add_plugins(customize::CustomizePlugin)
        .add_plugins(exhaust::ExhaustPlugin)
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
            settings::SettingsPlugin,
        ));
    #[cfg(feature = "explorer")]
    app.add_plugins(explorer::ExplorerPlugin);
    app.run();
}

/// Bevy packs every mesh into a few big GPU buffers ("slabs") of up to
/// 512 MiB each, but many GPUs (Intel's among them) refuse any one buffer
/// over 256 MiB, and the game crashes the moment a slab grows past it. Kept
/// to 128 MiB: more, smaller buffers, which every GPU takes.
struct SlabLimit;

impl Plugin for SlabLimit {
    fn build(&self, app: &mut App) {
        if let Some(r) = app.get_sub_app_mut(bevy::render::RenderApp) {
            r.insert_resource(bevy::render::mesh::allocator::MeshAllocatorSettings { max_slab_size: 128 << 20, large_threshold: 32 << 20, ..default() });
        }
    }
}
