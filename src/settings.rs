//! Graphics settings and the ESC menu that changes them.
//!
//! ESC opens the menu (and frees the mouse); ESC again, or RESUME, closes it
//! and takes the mouse back. ESC first puts away anything else that's up (the
//! outfitter, a shop, the explorer's blueprint). Changes apply at once and are saved to
//! `settings.txt` in the user's config folder (`~/.config/btf` on Linux).
//!
//! The defaults are the game as it always looked. Test and screenshot runs
//! (BTF_SHOTS, BTF_LIVE, BTF_HEADLESS) ignore the saved file and never write
//! it, and the old switches still win: BTF_NOVSYNC, BTF_PACE, BTF_NOSHADOW,
//! BTF_CASCADES. BTF_SETTINGS=<file> loads that file instead (even in a
//! test run), and BTF_LIVE_MENU opens the menu 3 s into a BTF_LIVE run.

use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

use bevy::{
    anti_alias::{contrast_adaptive_sharpening::ContrastAdaptiveSharpening, fxaa::Fxaa, smaa::Smaa},
    app::AppExit,
    camera::{visibility::RenderLayers, Exposure, RenderTarget},
    core_pipeline::tonemapping::{DebandDither, Tonemapping},
    light::{DirectionalLightShadowMap, PointLightShadowMap, ShadowFilteringMethod},
    post_process::bloom::Bloom,
    prelude::*,
    render::render_resource::TextureFormat,
    window::{Monitor, MonitorSelection, PresentMode, PrimaryMonitor, VideoModeSelection, WindowMode, WindowRef},
};

use crate::player::{Controls, PlayerCamera};

pub struct SettingsPlugin;

impl Plugin for SettingsPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Settings::load())
            .init_resource::<Menu>()
            .add_systems(Startup, (gpu_defaults, spawn_menu))
            .add_systems(Update, clear_start)
            .add_systems(
                Update,
                (
                    (click, sync_external).chain().before(crate::player::cursor_grab),
                    (apply_window, apply_camera, apply_shadows, apply_misc, apply_scale, save, refresh_menu).after(sync_external),
                ),
            )
            // (ESC first thing, before anything else reads the keys: while
            // the menu is up the game doesn't see them.)
            .add_systems(PreUpdate, toggle_menu.after(bevy::input::InputSystems))
            .add_systems(Last, fps_cap.after(crate::pace::frame_end));
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Display {
    Windowed,
    Borderless,
    Fullscreen,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Aa {
    Off,
    Fxaa,
    Smaa,
    Msaa2,
    Msaa4,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Shadows {
    Off,
    Low,
    Medium,
    High,
    Ultra,
}

#[derive(Resource, Clone, PartialEq, Debug)]
pub struct Settings {
    pub display: Display,
    /// Window size, or the fullscreen video mode; `None` leaves it as it is
    /// (1600x900 in a window, the desktop's own mode in fullscreen).
    pub resolution: Option<UVec2>,
    pub vsync: bool,
    /// Frames per second at most; 0 for no limit.
    pub fps_cap: u32,
    /// Hold an even 30 fps when 60 can't be made (F10; see `pace`).
    pub pacing: bool,
    pub aa: Aa,
    pub shadows: Shadows,
    pub bloom: bool,
    /// Vertical field of view, degrees.
    pub fov: u32,
    /// Exposure offset, in stops.
    pub brightness: f32,
    /// HUD and menu size, percent.
    pub ui_scale: u32,
    /// The 3D picture is drawn at this percent of the screen's size (after
    /// `resolution`, in borderless) and scaled up to fill it.
    pub render_scale: u32,
    /// Sharpening of the scaled-up picture (AMD's CAS), 0 to 3.
    pub sharpen: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            display: Display::Borderless,
            resolution: None,
            vsync: true,
            fps_cap: 0,
            pacing: false,
            aa: Aa::Msaa4,
            shadows: Shadows::High,
            bloom: true,
            fov: 75,
            brightness: 0.0,
            ui_scale: 100,
            render_scale: 100,
            sharpen: 2,
        }
    }
}

/// Which GPU we're on, in the log; and on Intel graphics (Arc, or built
/// in) or any integrated GPU, a lighter start the first time the game runs
/// (no settings saved yet): FXAA for MSAA, medium shadows, 75% render
/// scale. BTF_LOWSPEC=1 asks for the same on any GPU, every run.
fn gpu_defaults(adapter: Option<Res<bevy::render::renderer::RenderAdapterInfo>>, mut settings: ResMut<Settings>) {
    let Some(a) = adapter else { return };
    let a = &a.0;
    info!("GPU: {} ({:?}, {:?}) driver {} {}", a.name, a.device_type, a.backend, a.driver, a.driver_info);
    let intel = a.vendor == 0x8086 || a.name.to_lowercase().contains("intel");
    let integrated = format!("{:?}", a.device_type) == "IntegratedGpu";
    GPU_NAME.get_or_init(|| format!("{} ({:?}, {:?}) driver {} {}", a.name, a.device_type, a.backend, a.driver, a.driver_info));
    if safe_mode() {
        warn!("GPU: SAFE MODE (BTF_SAFE, or the last start crashed): basic features, no MSAA, no shadows. See {}", crash_log().map(|p| p.display().to_string()).unwrap_or_default());
    }
    // On an Optimus laptop the NVIDIA card is there but we got the built-in
    // one: its driver didn't start (most often after a driver update, until
    // a reboot), or it's switched off.
    if integrated && std::path::Path::new("/proc/driver/nvidia/version").exists() {
        warn!("GPU: running on built-in graphics, but an NVIDIA driver is loaded. Its Vulkan driver didn't start: if the NVIDIA driver was updated, reboot (nvidia-smi saying \"Driver/library version mismatch\" means exactly that). Then BTF_GPU=nvidia picks it.");
    }
    let first = !test_run() && std::env::var_os("BTF_SETTINGS").is_none() && config_path().is_some_and(|p| !p.exists());
    let forced = std::env::var("BTF_LOWSPEC").is_ok_and(|v| v != "0");
    // Textures no bigger than 1024 across on a built-in GPU (it shares the
    // machine's memory) and on Intel's: an Arc A380 has 6 GB, and at 2048 the
    // game needs more than that, and then the driver stalls the whole desktop.
    // 512 in safe mode; 2048 elsewhere.
    if safe_mode() {
        TEX_CAP.store(512, std::sync::atomic::Ordering::Relaxed);
    } else if forced || integrated || intel {
        TEX_CAP.store(1024, std::sync::atomic::Ordering::Relaxed);
    }
    if forced || (first && (intel || integrated)) {
        info!("GPU: lighter defaults (FXAA, medium shadows, 75% render scale): change them in ESC > settings");
        settings.aa = Aa::Fxaa;
        settings.shadows = settings.shadows.min(Shadows::Medium);
        settings.render_scale = settings.render_scale.min(75);
    }
}

/// Left in the config folder while the game starts up, removed once it has
/// been running a while: if it's still there at the next start, that start
/// crashed (a driver that won't take what we asked of it) and this one
/// goes in safe mode.
fn start_marker() -> Option<PathBuf> {
    config_path().map(|p| p.with_file_name("starting"))
}

/// Where a crash's message is written.
pub fn crash_log() -> Option<PathBuf> {
    config_path().map(|p| p.with_file_name("crash.log"))
}

/// Safe mode: plain WebGPU features and limits (not all the adapter offers),
/// no MSAA, no shadows. BTF_SAFE=1 asks for it; it's also chosen by itself
/// after a start that crashed.
pub fn safe_mode() -> bool {
    static SAFE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *SAFE.get_or_init(|| {
        if let Ok(v) = std::env::var("BTF_SAFE") {
            return v != "0";
        }
        !test_run() && start_marker().is_some_and(|p| p.exists())
    })
}

/// Marks the start (see `start_marker`).
pub fn mark_start() {
    if test_run() {
        return;
    }
    if let Some(p) = start_marker() {
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(p, "");
    }
}

/// Clears the start marker once the game has been up for a while.
fn clear_start(time: Res<Time>, mut done: Local<bool>) {
    if !*done && time.elapsed_secs() > 20.0 {
        *done = true;
        if let Some(p) = start_marker() {
            let _ = std::fs::remove_file(p);
        }
    }
}

/// The largest texture kept, across (see `detail::build_mips`).
pub static TEX_CAP: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(2048);

/// The GPU in use, for the crash log.
pub static GPU_NAME: std::sync::OnceLock<String> = std::sync::OnceLock::new();

/// A test or screenshot run: fixed defaults, nothing saved.
fn test_run() -> bool {
    ["BTF_SHOTS", "BTF_LIVE", "BTF_HEADLESS"].iter().any(|v| std::env::var_os(v).is_some())
}

fn config_path() -> Option<PathBuf> {
    let dir = if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else if cfg!(target_os = "macos") {
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Application Support"))
    } else {
        std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
    };
    dir.map(|d| d.join("btf").join("settings.txt"))
}

const FPS_CAPS: [u32; 8] = [0, 30, 60, 90, 120, 144, 165, 240];
const UI_SCALES: [u32; 7] = [75, 90, 100, 110, 125, 150, 200];
/// Render scales on offer (FSR's names for most of them).
const RENDER_SCALES: [u32; 7] = [50, 59, 67, 75, 85, 90, 100];
const SHARPEN: [f32; 4] = [0.0, 0.3, 0.55, 0.85];
const DISPLAYS: [Display; 3] = [Display::Windowed, Display::Borderless, Display::Fullscreen];
const AAS: [Aa; 5] = [Aa::Off, Aa::Fxaa, Aa::Smaa, Aa::Msaa2, Aa::Msaa4];
const SHADOWS: [Shadows; 5] = [Shadows::Off, Shadows::Low, Shadows::Medium, Shadows::High, Shadows::Ultra];
/// Window sizes offered when the monitor doesn't list its own modes.
const SIZES: [(u32, u32); 7] = [(1280, 720), (1366, 768), (1600, 900), (1920, 1080), (2560, 1440), (3440, 1440), (3840, 2160)];

impl Settings {
    /// The saved settings (or the defaults), with the environment switches on top.
    pub fn load() -> Self {
        let mut s = Settings::default();
        // (BTF_SETTINGS=<file>: use that file instead, even in a test run.)
        if let Some(text) = std::env::var_os("BTF_SETTINGS").and_then(|p| std::fs::read_to_string(p).ok()) {
            s.parse(&text);
        } else if !test_run() {
            if let Some(text) = config_path().and_then(|p| std::fs::read_to_string(p).ok()) {
                s.parse(&text);
            }
        }
        // BTF_WINDOWED=1 or --windowed: start in a window (saved only if you then change a setting in the menu).
        if test_run() || std::env::var_os("BTF_WINDOWED").is_some() || std::env::args().any(|a| a == "--windowed") {
            s.display = Display::Windowed;
        }
        if std::env::var_os("BTF_NOVSYNC").is_some() {
            s.vsync = false;
        }
        if let Ok(p) = std::env::var("BTF_PACE") {
            s.pacing = matches!(p.as_str(), "1" | "30");
        }
        if safe_mode() {
            s.aa = Aa::Fxaa;
            s.shadows = Shadows::Off;
            s.render_scale = s.render_scale.min(75);
        }
        // (BTF_SCALE=<percent>: a render scale for test runs.)
        if let Some(v) = std::env::var("BTF_SCALE").ok().and_then(|v| v.parse::<u32>().ok()) {
            s.render_scale = v.clamp(25, 100);
        }
        s
    }

    fn parse(&mut self, text: &str) {
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            let (k, v) = (k.trim(), v.trim());
            let on = v == "on";
            match k {
                "display" => {
                    self.display = match v {
                        "windowed" => Display::Windowed,
                        "fullscreen" => Display::Fullscreen,
                        _ => Display::Borderless,
                    }
                }
                "resolution" => self.resolution = v.split_once('x').and_then(|(w, h)| Some(UVec2::new(w.parse().ok()?, h.parse().ok()?))).filter(|r| r.min_element() >= 320),
                "vsync" => self.vsync = on,
                "fps_cap" => self.fps_cap = v.parse().unwrap_or(0),
                "frame_pacing" => self.pacing = on,
                "antialiasing" => {
                    self.aa = match v {
                        "off" => Aa::Off,
                        "fxaa" => Aa::Fxaa,
                        "smaa" => Aa::Smaa,
                        "msaa2" => Aa::Msaa2,
                        _ => Aa::Msaa4,
                    }
                }
                "shadows" => {
                    self.shadows = match v {
                        "off" => Shadows::Off,
                        "low" => Shadows::Low,
                        "medium" => Shadows::Medium,
                        "ultra" => Shadows::Ultra,
                        _ => Shadows::High,
                    }
                }
                "bloom" => self.bloom = on,
                "fov" => self.fov = v.parse().unwrap_or(75u32).clamp(50, 120),
                "brightness" => self.brightness = v.parse().unwrap_or(0.0f32).clamp(-2.0, 2.0),
                "ui_scale" => self.ui_scale = v.parse().unwrap_or(100u32).clamp(50, 300),
                "render_scale" => self.render_scale = v.parse().unwrap_or(100u32).clamp(25, 100),
                "sharpening" => self.sharpen = v.parse().unwrap_or(2u32).min(3),
                _ => {}
            }
        }
    }

    fn to_text(&self) -> String {
        let onoff = |b: bool| if b { "on" } else { "off" };
        let display = match self.display {
            Display::Windowed => "windowed",
            Display::Borderless => "borderless",
            Display::Fullscreen => "fullscreen",
        };
        let res = self.resolution.map(|r| format!("{}x{}", r.x, r.y)).unwrap_or_else(|| "default".into());
        let aa = match self.aa {
            Aa::Off => "off",
            Aa::Fxaa => "fxaa",
            Aa::Smaa => "smaa",
            Aa::Msaa2 => "msaa2",
            Aa::Msaa4 => "msaa4",
        };
        let shadows = format!("{:?}", self.shadows).to_lowercase();
        format!(
            "# BTF graphics settings (also changed in game: ESC)\n\
             display = {display}\nresolution = {res}\nvsync = {}\nfps_cap = {}\nframe_pacing = {}\n\
             antialiasing = {aa}\nshadows = {shadows}\nbloom = {}\nfov = {}\nbrightness = {}\nui_scale = {}\n\
             render_scale = {}\nsharpening = {}\n",
            onoff(self.vsync),
            self.fps_cap,
            onoff(self.pacing),
            onoff(self.bloom),
            self.fov,
            self.brightness,
            self.ui_scale,
            self.render_scale,
            self.sharpen,
        )
    }
}

/// Step through `list` from `cur` by `dir`, wrapping.
fn cycle<T: PartialEq + Copy>(list: &[T], cur: T, dir: i32) -> T {
    let i = list.iter().position(|x| *x == cur).unwrap_or(0) as i32;
    list[(i + dir).rem_euclid(list.len() as i32) as usize]
}

// ---------------------------------------------------------------------------
// Applying the settings.

/// Mirror changes made outside the menu (F11 fullscreen, F10 pacing), so the
/// menu shows them and they're saved.
fn sync_external(mut settings: ResMut<Settings>, window: Single<&Window>, pace: Res<crate::pace::Pace>, mut seen: Local<Option<(WindowMode, bool)>>) {
    let now = (window.mode, pace.off);
    if let Some((mode, off)) = *seen {
        if mode != now.0 {
            let display = match now.0 {
                WindowMode::Windowed => Display::Windowed,
                WindowMode::BorderlessFullscreen(_) => Display::Borderless,
                WindowMode::Fullscreen(..) => Display::Fullscreen,
            };
            if settings.display != display {
                settings.display = display;
            }
        }
        if off != now.1 && settings.pacing == now.1 {
            settings.pacing = !now.1;
        }
    }
    *seen = Some(now);
}

/// The present mode for vsync on or off (BTF_PRESENT=fifo, relaxed,
/// mailbox or immediate to force one).
pub fn present_mode(vsync: bool) -> PresentMode {
    match std::env::var("BTF_PRESENT").as_deref() {
        Ok("fifo") => PresentMode::Fifo,
        Ok("relaxed") => PresentMode::FifoRelaxed,
        Ok("mailbox") => PresentMode::Mailbox,
        Ok("immediate") => PresentMode::Immediate,
        // (Vsync by Mailbox, not FIFO: with FIFO, Mesa's Intel driver under
        // X11 fell to one frame a second whenever a frame ran long, where
        // Mailbox held twelve. Without Mailbox, Bevy falls back to
        // Immediate, then FIFO.)
        _ if vsync => PresentMode::Mailbox,
        _ => PresentMode::AutoNoVsync,
    }
}

fn apply_window(settings: Res<Settings>, mut window: Single<&mut Window>, monitors: Query<&Monitor, With<PrimaryMonitor>>, mut last: Local<Option<Settings>>) {
    if !settings.is_changed() {
        return;
    }
    let prev = last.replace(settings.clone());
    let first = prev.is_none();
    let present = present_mode(settings.vsync);
    if window.present_mode != present {
        window.present_mode = present;
    }
    // (Only touch the window when its own settings change: a mode set again
    // can make the window flicker.)
    if !first && prev.as_ref().is_some_and(|p| p.display == settings.display && p.resolution == settings.resolution) {
        return;
    }
    let mode = match settings.display {
        Display::Windowed => WindowMode::Windowed,
        Display::Borderless => WindowMode::BorderlessFullscreen(MonitorSelection::Current),
        Display::Fullscreen => {
            let pick = settings.resolution.and_then(|r| {
                monitors.iter().next()?.video_modes.iter().filter(|m| m.physical_size == r).max_by_key(|m| (m.refresh_rate_millihertz, m.bit_depth)).cloned()
            });
            WindowMode::Fullscreen(MonitorSelection::Current, pick.map(VideoModeSelection::Specific).unwrap_or(VideoModeSelection::Current))
        }
    };
    // (At launch the window already has the right mode, from main.)
    if !(first && matches!(window.mode, WindowMode::BorderlessFullscreen(_)) && settings.display == Display::Borderless) && window.mode != mode {
        window.mode = mode;
    }
    if settings.display == Display::Windowed {
        if let Some(r) = settings.resolution {
            if window.resolution.physical_size() != r {
                window.resolution.set_physical_resolution(r.x, r.y);
            }
        }
    }
}

#[allow(clippy::type_complexity)]
fn apply_camera(
    mut commands: Commands,
    settings: Res<Settings>,
    mut cam: Query<(Entity, &mut Projection, Option<&Msaa>), With<PlayerCamera>>,
    added: Query<(), Added<PlayerCamera>>,
    mut others: Query<(Entity, Option<&Msaa>), (With<Camera3d>, Without<PlayerCamera>)>,
) {
    let msaa = match settings.aa {
        Aa::Msaa2 => Msaa::Sample2,
        Aa::Msaa4 => Msaa::Sample4,
        _ => Msaa::Off,
    };
    // The ship's camera feeds follow the MSAA level (their cost adds up).
    for (e, m) in &mut others {
        if m != Some(&msaa) {
            commands.entity(e).insert(msaa);
        }
    }
    if !settings.is_changed() && added.is_empty() {
        return;
    }
    for (e, mut proj, m) in &mut cam {
        let mut ec = commands.entity(e);
        if m != Some(&msaa) {
            ec.insert(msaa);
        }
        match settings.aa {
            Aa::Fxaa => {
                ec.insert(Fxaa::default()).remove::<Smaa>();
            }
            Aa::Smaa => {
                ec.insert(Smaa::default()).remove::<Fxaa>();
            }
            _ => {
                ec.remove::<(Fxaa, Smaa)>();
            }
        }
        if settings.bloom {
            ec.insert(Bloom::NATURAL);
        } else {
            ec.remove::<Bloom>();
        }
        ec.insert(Exposure { ev100: Exposure::EV100_BLENDER - settings.brightness });
        ec.insert(if settings.shadows <= Shadows::Low { ShadowFilteringMethod::Hardware2x2 } else { ShadowFilteringMethod::Gaussian });
        if let Projection::Perspective(p) = proj.as_mut() {
            let fov = (settings.fov as f32).to_radians();
            if p.fov != fov {
                p.fov = fov;
            }
        }
    }
}

/// Drawing the 3D picture smaller than the screen: the player's camera
/// renders into an image that size, and a 2D camera shows it stretched over
/// the window (filtered, then sharpened by CAS), with the HUD drawn over it
/// at full resolution. At native size the camera draws to the window itself.
#[derive(Default)]
struct Upscale {
    image: Option<Handle<Image>>,
    size: UVec2,
    blit: Option<(Entity, Entity)>,
}

/// The layer the scaled-up picture lives on (only its own camera sees it).
const BLIT_LAYER: usize = 31;

/// The size the 3D picture is drawn at, for a window this size (physical
/// pixels); `None` at native.
pub fn render_size(settings: &Settings, window: UVec2) -> Option<UVec2> {
    if window.min_element() == 0 {
        return None;
    }
    let mut f = settings.render_scale as f32 / 100.0;
    if settings.display == Display::Borderless {
        if let Some(r) = settings.resolution {
            f *= (r.x as f32 / window.x as f32).min(r.y as f32 / window.y as f32).min(1.0);
        }
    }
    let want = (window.as_vec2() * f).round().as_uvec2().max(UVec2::splat(160));
    (f < 0.999 && want != window).then_some(want)
}

fn apply_scale(
    mut commands: Commands,
    settings: Res<Settings>,
    window: Single<&Window>,
    mut images: ResMut<Assets<Image>>,
    cams: Query<Entity, With<PlayerCamera>>,
    mut sprites: Query<&mut Sprite>,
    mut up: Local<Upscale>,
) {
    let Some(cam) = cams.iter().next() else { return };
    let phys = window.physical_size();
    let Some(size) = render_size(&settings, phys) else {
        if let Some((blit, sprite)) = up.blit.take() {
            commands.entity(blit).despawn();
            commands.entity(sprite).despawn();
            commands.entity(cam).insert(RenderTarget::Window(WindowRef::Primary));
            *up = Upscale::default();
        }
        return;
    };
    let strength = SHARPEN[settings.sharpen.min(3) as usize];
    let cas = ContrastAdaptiveSharpening { enabled: strength > 0.0, sharpening_strength: strength, denoise: false };
    if up.image.is_none() || up.size != size {
        let image = images.add(Image::new_target_texture(size.x, size.y, TextureFormat::Rgba8UnormSrgb, None));
        if let Some(old) = up.image.replace(image.clone()) {
            images.remove(&old);
        }
        up.size = size;
        commands.entity(cam).insert(RenderTarget::Image(image.clone().into()));
        match up.blit {
            Some((_, sprite)) => {
                if let Ok(mut s) = sprites.get_mut(sprite) {
                    s.image = image;
                }
            }
            None => {
                let blit = commands
                    .spawn((
                        Camera2d,
                        Camera { order: 1, clear_color: ClearColorConfig::Custom(Color::BLACK), ..default() },
                        Tonemapping::None,
                        DebandDither::Disabled,
                        Msaa::Off,
                        cas.clone(),
                        RenderLayers::layer(BLIT_LAYER),
                    ))
                    .id();
                let sprite = commands.spawn((Sprite { image, custom_size: Some(window.size()), ..default() }, RenderLayers::layer(BLIT_LAYER))).id();
                up.blit = Some((blit, sprite));
            }
        }
    }
    if let Some((blit, sprite)) = up.blit {
        if let Ok(mut s) = sprites.get_mut(sprite) {
            if s.custom_size != Some(window.size()) {
                s.custom_size = Some(window.size());
            }
        }
        if settings.is_changed() {
            commands.entity(blit).insert(cas);
        }
    }
}

/// Whether a light casts shadows as the game built it (before the shadow
/// setting turned any off).
#[derive(Component)]
struct DesignShadows(bool);

#[allow(clippy::type_complexity)]
fn apply_shadows(
    mut commands: Commands,
    settings: Res<Settings>,
    mut dir_map: ResMut<DirectionalLightShadowMap>,
    mut point_map: ResMut<PointLightShadowMap>,
    mut lights: ParamSet<(
        Query<(Entity, &mut DirectionalLight, Option<&DesignShadows>, Has<crate::world::Sun>)>,
        Query<(Entity, &mut PointLight, Option<&DesignShadows>)>,
        Query<(Entity, &mut SpotLight, Option<&DesignShadows>)>,
    )>,
    new: Query<(), (Without<DesignShadows>, Or<(With<DirectionalLight>, With<PointLight>, With<SpotLight>)>)>,
) {
    if !settings.is_changed() && new.is_empty() {
        return;
    }
    let all = settings.is_changed();
    let tier = settings.shadows;
    if all {
        let (dir, point) = match tier {
            Shadows::Off | Shadows::Low => (1024, 512),
            Shadows::Medium => (2048, 512),
            Shadows::High => (2048, 1024),
            Shadows::Ultra => (4096, 2048),
        };
        if dir_map.size != dir {
            dir_map.size = dir;
        }
        if point_map.size != point {
            point_map.size = point;
        }
    }
    // Sun: on from Low up. Lamps and flashlight: on from Medium up.
    let sun_on = tier >= Shadows::Low;
    let lamps_on = tier >= Shadows::Medium;
    let cascades = std::env::var("BTF_CASCADES").ok().and_then(|v| v.parse().ok()).unwrap_or(match tier {
        Shadows::Off | Shadows::Low | Shadows::Medium => 2,
        Shadows::High => 3,
        Shadows::Ultra => 4,
    });
    for (e, mut l, design, sun) in &mut lights.p0() {
        if design.is_some() && !all {
            continue;
        }
        let want = design.map_or(l.shadows_enabled, |d| d.0);
        if design.is_none() {
            commands.entity(e).insert(DesignShadows(want));
        }
        let on = want && sun_on;
        if l.shadows_enabled != on {
            l.shadows_enabled = on;
        }
        if sun {
            commands.entity(e).insert(crate::world::sun_cascades(cascades));
        }
    }
    for (e, mut l, design) in &mut lights.p1() {
        if design.is_some() && !all {
            continue;
        }
        let want = design.map_or(l.shadows_enabled, |d| d.0);
        if design.is_none() {
            commands.entity(e).insert(DesignShadows(want));
        }
        if l.shadows_enabled != (want && lamps_on) {
            l.shadows_enabled = want && lamps_on;
        }
    }
    for (e, mut l, design) in &mut lights.p2() {
        if design.is_some() && !all {
            continue;
        }
        let want = design.map_or(l.shadows_enabled, |d| d.0);
        if design.is_none() {
            commands.entity(e).insert(DesignShadows(want));
        }
        if l.shadows_enabled != (want && lamps_on) {
            l.shadows_enabled = want && lamps_on;
        }
    }
}

fn apply_misc(settings: Res<Settings>, mut ui: ResMut<UiScale>, mut pace: ResMut<crate::pace::Pace>) {
    if !settings.is_changed() {
        return;
    }
    let scale = settings.ui_scale as f32 / 100.0;
    if ui.0 != scale {
        ui.0 = scale;
    }
    if pace.off == settings.pacing {
        pace.off = !settings.pacing;
        pace.capped = false;
    }
}

fn save(settings: Res<Settings>, mut first: Local<bool>) {
    if !settings.is_changed() || test_run() {
        return;
    }
    // (Not the load itself.)
    if !*first {
        *first = true;
        return;
    }
    let Some(path) = config_path() else { return };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Err(e) = std::fs::write(&path, settings.to_text()) {
        warn!("couldn't save settings to {}: {e}", path.display());
    }
}

/// The frame rate limit: each frame ends no sooner than 1/cap after the last.
fn fps_cap(settings: Res<Settings>, pace: Res<crate::pace::Pace>, mut last: Local<Option<Instant>>) {
    if settings.fps_cap == 0 || pace.capped {
        *last = None;
        return;
    }
    let frame = Duration::from_secs_f64(1.0 / settings.fps_cap as f64);
    let now = Instant::now();
    *last = Some(match *last {
        Some(l) if l + frame > now => {
            std::thread::sleep(l + frame - now);
            l + frame
        }
        _ => now,
    });
}

// ---------------------------------------------------------------------------
// The menu.

#[derive(Resource, Default)]
pub struct Menu {
    pub open: bool,
    /// Closed this frame: take the mouse back.
    pub just_closed: bool,
    /// An ESC from a test script (its keys come too late in the frame).
    pub esc: bool,
    /// The network panel is up (see net.rs).
    pub net: bool,
    /// MULTIPLAYER was clicked: the network panel should open.
    pub open_net: bool,
    /// ESC with the network panel up: close it.
    pub esc_net: bool,
}

#[derive(Component)]
struct MenuRoot;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Row {
    Display,
    Resolution,
    Vsync,
    FpsCap,
    Pacing,
    Aa,
    Shadows,
    Bloom,
    Fov,
    Brightness,
    UiScale,
    RenderScale,
    Sharpen,
}

const ROWS: [Row; 13] = [Row::Display, Row::Resolution, Row::RenderScale, Row::Sharpen, Row::Vsync, Row::FpsCap, Row::Pacing, Row::Aa, Row::Shadows, Row::Bloom, Row::Fov, Row::Brightness, Row::UiScale];

impl Row {
    fn label(self) -> &'static str {
        match self {
            Row::Display => "DISPLAY MODE",
            Row::Resolution => "RESOLUTION",
            Row::Vsync => "VSYNC",
            Row::FpsCap => "FRAME RATE LIMIT",
            Row::Pacing => "FRAME PACING (F10)",
            Row::Aa => "ANTI-ALIASING",
            Row::Shadows => "SHADOWS",
            Row::Bloom => "BLOOM",
            Row::Fov => "FIELD OF VIEW",
            Row::Brightness => "BRIGHTNESS",
            Row::UiScale => "HUD SCALE",
            Row::RenderScale => "RENDER SCALE",
            Row::Sharpen => "UPSCALE SHARPENING",
        }
    }

    fn hint(self) -> &'static str {
        match self {
            Row::Display => "Borderless switches fastest; exclusive fullscreen can run faster on some systems.",
            Row::Resolution => "Window size; the screen mode in exclusive fullscreen; in borderless, the size the game draws at, scaled up to fill the screen. Lower is faster.",
            Row::Vsync => "Off lowers input lag but can tear.",
            Row::FpsCap => "Saves power and heat; keeps a weak machine steady.",
            Row::Pacing => "When 60 can't be held, holds an even 30 instead of a jittery 40s.",
            Row::Aa => "FXAA is cheapest; MSAA 4x is the sharpest (and the default).",
            Row::Shadows => "Low: sun only. Medium and up: lamps and flashlight too. The biggest cost.",
            Row::Bloom => "The glow around bright lights.",
            Row::Fov => "Wider shows more, at some cost.",
            Row::Brightness => "Camera exposure, in stops.",
            Row::UiScale => "Size of the HUD and this menu.",
            Row::RenderScale => "Draw the 3D picture smaller and scale it up to the screen (the HUD stays sharp). The biggest speed-up there is.",
            Row::Sharpen => "Sharpens the scaled-up picture (AMD FidelityFX CAS). Only used below 100% render scale.",
        }
    }

    fn value(self, s: &Settings, sizes: &[Option<UVec2>]) -> String {
        let onoff = |b: bool| if b { "ON" } else { "OFF" }.to_string();
        match self {
            Row::Display => match s.display {
                Display::Windowed => "WINDOWED",
                Display::Borderless => "BORDERLESS",
                Display::Fullscreen => "FULLSCREEN",
            }
            .into(),
            Row::Resolution => match (s.display, s.resolution) {
                (Display::Borderless, Some(r)) => format!("{} x {} (SCALED)", r.x, r.y),
                (Display::Borderless, None) | (Display::Fullscreen, None) => "DESKTOP".into(),
                (Display::Windowed, None) => "DEFAULT".into(),
                (_, Some(r)) => {
                    let known = sizes.contains(&Some(r));
                    format!("{} x {}{}", r.x, r.y, if known { "" } else { " *" })
                }
            },
            Row::Vsync => onoff(s.vsync),
            Row::FpsCap => if s.fps_cap == 0 { "UNLIMITED".into() } else { format!("{} FPS", s.fps_cap) },
            Row::Pacing => onoff(s.pacing),
            Row::Aa => match s.aa {
                Aa::Off => "OFF",
                Aa::Fxaa => "FXAA",
                Aa::Smaa => "SMAA",
                Aa::Msaa2 => "MSAA 2X",
                Aa::Msaa4 => "MSAA 4X",
            }
            .into(),
            Row::Shadows => format!("{:?}", s.shadows).to_uppercase(),
            Row::Bloom => onoff(s.bloom),
            Row::Fov => format!("{} DEG", s.fov),
            Row::Brightness => format!("{:+.2} EV", s.brightness),
            Row::UiScale => format!("{}%", s.ui_scale),
            Row::RenderScale => {
                let name = match s.render_scale {
                    100 => " (NATIVE)",
                    85 => " (ULTRA QUALITY)",
                    75 => " (QUALITY)",
                    67 => " (BALANCED)",
                    59 => " (PERFORMANCE)",
                    50 => " (FASTEST)",
                    _ => "",
                };
                format!("{}%{name}", s.render_scale)
            }
            Row::Sharpen => ["OFF", "LOW", "MEDIUM", "HIGH"][s.sharpen.min(3) as usize].into(),
        }
    }

    fn step(self, s: &mut Settings, dir: i32, sizes: &[Option<UVec2>]) {
        match self {
            Row::Display => s.display = cycle(&DISPLAYS, s.display, dir),
            Row::Resolution => {
                // (A saved size this monitor doesn't list steps from the nearest.)
                let cur = s.resolution.filter(|r| sizes.contains(&Some(*r))).or_else(|| {
                    let r = s.resolution?;
                    sizes.iter().flatten().min_by_key(|x| (x.as_ivec2() - r.as_ivec2()).abs().element_sum()).copied()
                });
                s.resolution = cycle(sizes, cur, dir);
            }
            Row::Vsync => s.vsync = !s.vsync,
            Row::FpsCap => s.fps_cap = cycle(&FPS_CAPS, s.fps_cap, dir),
            Row::Pacing => s.pacing = !s.pacing,
            Row::Aa => s.aa = cycle(&AAS, s.aa, dir),
            Row::Shadows => s.shadows = cycle(&SHADOWS, s.shadows, dir),
            Row::Bloom => s.bloom = !s.bloom,
            Row::Fov => s.fov = (s.fov as i32 + dir * 5).clamp(50, 120) as u32,
            Row::Brightness => s.brightness = (s.brightness + dir as f32 * 0.25).clamp(-2.0, 2.0),
            Row::UiScale => s.ui_scale = cycle(&UI_SCALES, s.ui_scale, dir),
            Row::RenderScale => {
                let cur = *RENDER_SCALES.iter().min_by_key(|x| x.abs_diff(s.render_scale)).unwrap_or(&100);
                s.render_scale = cycle(&RENDER_SCALES, cur, dir);
            }
            Row::Sharpen => s.sharpen = (s.sharpen as i32 + dir).rem_euclid(4) as u32,
        }
    }
}

/// The sizes the resolution row steps through: "default/desktop", then the
/// primary monitor's own modes (or common sizes that fit it).
fn sizes(monitors: &Query<&Monitor, With<PrimaryMonitor>>) -> Vec<Option<UVec2>> {
    let mon = monitors.iter().next();
    let mut v: Vec<UVec2> = mon.map(|m| m.video_modes.iter().map(|vm| vm.physical_size).filter(|s| s.x >= 1024 && s.y >= 600).collect()).unwrap_or_default();
    if v.is_empty() {
        let max = mon.map(|m| UVec2::new(m.physical_width, m.physical_height)).unwrap_or(UVec2::MAX);
        v = SIZES.iter().map(|&(w, h)| UVec2::new(w, h)).filter(|s| s.x <= max.x && s.y <= max.y).collect();
    }
    v.sort_by_key(|s| (s.x * s.y, s.x));
    v.dedup();
    std::iter::once(None).chain(v.into_iter().map(Some)).collect()
}

#[derive(Component, Clone, Copy)]
enum MenuButton {
    Step(Row, i32),
    Resume,
    Defaults,
    Multiplayer,
    Quit,
}

#[derive(Component)]
struct ValueText(Row);

#[derive(Component)]
struct HintText;

#[derive(Component)]
struct RowHover(Row);

const AMBER: Color = Color::srgb(1.0, 0.68, 0.22);
const AMBER_DIM: Color = Color::srgba(1.0, 0.68, 0.22, 0.55);
const BUTTON: Color = Color::srgba(1.0, 0.68, 0.22, 0.08);
const BUTTON_HOVER: Color = Color::srgba(1.0, 0.68, 0.22, 0.25);

fn font(size: f32) -> TextFont {
    TextFont { font_size: size, ..default() }
}

fn spawn_menu(mut commands: Commands) {
    let button = |label: &str, action: MenuButton, width: f32| {
        (
            Button,
            // (Let the row under it see the hover too, for its hint.)
            bevy::ui::FocusPolicy::Pass,
            action,
            Node { width: px(width), height: px(30), justify_content: JustifyContent::Center, align_items: AlignItems::Center, border: UiRect::all(px(1)), ..default() },
            BorderColor::all(AMBER_DIM),
            BackgroundColor(BUTTON),
            children![(Text::new(label), font(16.0), TextColor(AMBER))],
        )
    };
    commands
        .spawn((
            MenuRoot,
            Node { position_type: PositionType::Absolute, width: percent(100), height: percent(100), justify_content: JustifyContent::Center, align_items: AlignItems::Center, ..default() },
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.6)),
            GlobalZIndex(100),
            Visibility::Hidden,
        ))
        .with_children(|root| {
            root.spawn((
                Node { flex_direction: FlexDirection::Column, padding: UiRect::all(px(24)), row_gap: px(6), border: UiRect::all(px(1)), width: px(640), ..default() },
                BorderColor::all(AMBER_DIM),
                BackgroundColor(Color::srgba(0.02, 0.02, 0.03, 0.92)),
            ))
            .with_children(|panel| {
                panel.spawn((Text::new("BTF // SETTINGS"), font(26.0), TextColor(AMBER), Node { margin: UiRect::bottom(px(12)), ..default() }));
                for row in ROWS {
                    panel
                        .spawn((Node { flex_direction: FlexDirection::Row, align_items: AlignItems::Center, column_gap: px(8), ..default() }, Interaction::default(), RowHover(row)))
                        .with_children(|r| {
                            r.spawn((Text::new(row.label()), font(16.0), TextColor(AMBER_DIM), Node { width: px(250), ..default() }));
                            r.spawn(button("<", MenuButton::Step(row, -1), 34.0));
                            r.spawn((
                                Text::new(""),
                                font(16.0),
                                TextColor(AMBER),
                                TextLayout::new_with_justify(Justify::Center),
                                Node { width: px(240), ..default() },
                                ValueText(row),
                            ));
                            r.spawn(button(">", MenuButton::Step(row, 1), 34.0));
                        });
                }
                panel.spawn((
                    Text::new(""),
                    font(14.0),
                    TextColor(AMBER_DIM),
                    Node { margin: UiRect::vertical(px(10)), min_height: px(40), ..default() },
                    HintText,
                ));
                panel
                    .spawn(Node { flex_direction: FlexDirection::Row, justify_content: JustifyContent::SpaceBetween, ..default() })
                    .with_children(|b| {
                        b.spawn(button("RESUME  [ESC]", MenuButton::Resume, 160.0));
                        b.spawn(button("DEFAULTS", MenuButton::Defaults, 130.0));
                        b.spawn(button("MULTIPLAYER", MenuButton::Multiplayer, 130.0));
                        b.spawn(button("QUIT GAME", MenuButton::Quit, 130.0));
                    });
            });
        });
}

/// ESC puts away whatever's on top: the settings menu, then the outfitter
/// (I), a shop's panel, the explorer's blueprint (F2); with nothing up, it
/// opens the menu (in the explorer's overview too). While the menu is up the
/// game sees no keys at all.
fn toggle_menu(
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut controls: ResMut<Controls>,
    mut menu: ResMut<Menu>,
    shop: Option<ResMut<crate::bazaar::ShopUi>>,
    mut root: Single<&mut Visibility, With<MenuRoot>>,
) {
    menu.just_closed = false;
    let esc = keys.just_pressed(KeyCode::Escape) || std::mem::take(&mut menu.esc);
    if esc && (!controls.scripted || controls.overview) {
        let mut shop = shop;
        if menu.open {
            menu.open = false;
            menu.just_closed = true;
        } else if menu.net {
            // (The network panel closes itself: see net.rs.)
            menu.esc_net = true;
        } else if controls.customize {
            controls.customize = false;
        } else if let Some(s) = shop.as_mut().filter(|s| s.open.is_some()) {
            s.open = None;
        } else if controls.blueprint {
            controls.close_blueprint = true;
        } else {
            menu.open = true;
        }
    }
    if menu.open {
        keys.reset_all();
    }
    root.set_if_neq(if menu.open { Visibility::Inherited } else { Visibility::Hidden });
}

#[allow(clippy::type_complexity)]
fn click(
    mut menu: ResMut<Menu>,
    mut settings: ResMut<Settings>,
    monitors: Query<&Monitor, With<PrimaryMonitor>>,
    mut buttons: Query<(&Interaction, &MenuButton, &mut BackgroundColor), Changed<Interaction>>,
    mut exit: MessageWriter<AppExit>,
) {
    if !menu.open {
        return;
    }
    for (i, b, mut bg) in &mut buttons {
        bg.0 = if *i == Interaction::None { BUTTON } else { BUTTON_HOVER };
        if *i != Interaction::Pressed {
            continue;
        }
        match *b {
            MenuButton::Step(row, dir) => row.step(&mut settings, dir, &sizes(&monitors)),
            MenuButton::Resume => {
                menu.open = false;
                menu.just_closed = true;
            }
            MenuButton::Defaults => {
                let keep = Settings { display: settings.display, resolution: settings.resolution, ..default() };
                if *settings != keep {
                    *settings = keep;
                }
            }
            MenuButton::Multiplayer => {
                menu.open_net = true;
            }
            MenuButton::Quit => {
                exit.write(AppExit::Success);
            }
        }
    }
}

fn refresh_menu(
    menu: Res<Menu>,
    settings: Res<Settings>,
    monitors: Query<&Monitor, With<PrimaryMonitor>>,
    mut values: Query<(&mut Text, &ValueText), Without<HintText>>,
    mut hint: Single<&mut Text, With<HintText>>,
    rows: Query<(&Interaction, &RowHover)>,
) {
    if !menu.open {
        return;
    }
    if settings.is_changed() || menu.is_changed() {
        let sizes = sizes(&monitors);
        for (mut t, v) in &mut values {
            let s = v.0.value(&settings, &sizes);
            if t.0 != s {
                t.0 = s;
            }
        }
    }
    let h = rows.iter().find(|(i, _)| **i != Interaction::None).map(|(_, r)| r.0.hint()).unwrap_or("Changes apply at once and are saved.");
    if hint.0 != h {
        hint.0 = h.into();
    }
}
