//! The player character. You always stand on some vessel's [`Deck`] (your
//! ship, or a station) and walk in its local frame, so whatever the vessel
//! is doing, its artificial gravity keeps you on the floor. Walking off one
//! deck's floor onto another's (say, through a docked airlock) moves you
//! across. Sitting in a helm seat flies the vessel that deck belongs to.

use bevy::{
    core_pipeline::{tonemapping::Tonemapping, Skybox},
    input::mouse::AccumulatedMouseMotion,
    post_process::bloom::Bloom,
    prelude::*,
    window::{CursorGrabMode, CursorOptions},
};

use crate::{
    ship::{Deck, PlayerShip, Ship, Vessel},
    world::SkyboxImage,
};

pub struct PlayerPlugin;

impl Plugin for PlayerPlugin {
    fn build(&self, app: &mut App) {
        // Start in third person.
        app.insert_resource(Controls { external: true, ..default() })
            .init_resource::<BodyType>()
            .init_resource::<ForceBody>()
            .init_resource::<Shake>()
            .add_systems(PostStartup, spawn_player)
            .add_systems(
                Update,
                (cursor_grab, change_body, interact, debug_spin, walk, helm, feel_hits, camera_rig, shake_camera, animate_body)
                    .chain()
                    .in_set(PlayerSet)
                    .before(crate::ship::ShipSim),
            )
            .add_systems(PostUpdate, swim_pose.before(bevy::transform::TransformSystems::Propagate));
    }
}

/// Player input and camera systems.
#[derive(SystemSet, Debug, Hash, PartialEq, Eq, Clone)]
pub struct PlayerSet;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Walking,
    Piloting,
}

impl Player {
    /// At the helm and flying (not at one of the other stations).
    pub fn flying(&self) -> bool {
        self.mode == Mode::Piloting && !self.station
    }
}

#[derive(Component)]
pub struct Player {
    /// Look direction, in the current deck's frame.
    pub yaw: f32,
    pub pitch: f32,
    pub mode: Mode,
    pub bob: f32,
    pub moving: f32,
    /// Which way the body faces (deck frame); lags the look in third person.
    pub body_yaw: f32,
    /// The helm seat currently occupied.
    pub seat: Vec3,
    /// Height above the floor (jumping) and vertical speed.
    pub hop: f32,
    pub vy: f32,
    /// 0 = standing, 1 = crouched.
    pub crouch: f32,
    /// Combat roll progress (0..1), negative when not rolling.
    pub roll: f32,
    pub roll_dir: Vec2,
    /// Height of what you're standing on above the deck's ground (a crate, a table).
    pub stand: f32,
    /// In deep water: 0 on your feet, 1 swimming (eased between).
    pub swim: f32,
    /// Swimming: your way through the water (deck frame, m/s), which the
    /// water slows and you push along.
    pub swim_vel: Vec3,
    /// Swimming: how far the body's nosed down (negative) or up, radians.
    pub swim_tilt: f32,
    /// Swimming with your head under the surface.
    pub under: bool,
    /// Sitting at a station (not the helm): the helm's view, your own
    /// camera, the turrets; the ship isn't yours to fly.
    pub station: bool,
}

#[derive(Component)]
pub struct PlayerCamera;

/// Root of the player's visible body.
#[derive(Component)]
pub struct Body;

/// Shared control state the HUD also reads.
#[derive(Resource, Default)]
pub struct Controls {
    pub grabbed: bool,
    /// Third person on foot; chase camera at the helm.
    pub external: bool,
    /// Mouse-aim cursor offset from screen centre, length <= 1.
    pub aim: Vec2,
    /// Chase-camera orbit (yaw, pitch), dragged with the right mouse button.
    pub orbit: Vec2,
    pub near_chair: Option<Vec3>,
    /// The seat within reach is a station, not the helm.
    pub near_station: bool,
    /// Label of a usable ladder/hatch within reach.
    pub near_hatch: Option<&'static str>,
    /// Set by the debug screenshot script to stop real input interfering.
    pub scripted: bool,
    /// The outfitter is open: the camera circles in front of you.
    pub customize: bool,
    pub spin: f32,
    pub tilt: f32,
    /// Outfitter camera distance (0 = default).
    pub zoom: f32,
    /// How far out the chase camera sits at the helm (the wheel; 0 = as built).
    pub chase_zoom: f32,
    /// The ship explorer's overview / blueprint is up (both want the mouse
    /// free); and ESC asking it to put the blueprint away.
    pub overview: bool,
    pub blueprint: bool,
    pub close_blueprint: bool,
    /// The outfitter's studio: where its camera's orbit starts (yaw about
    /// you, fixed when it opened, so turning your body doesn't swing it),
    /// and how fast you'd be going (you walk on the spot there).
    pub studio_yaw: f32,
    pub studio_speed: f32,
}

pub const EYE_STANDING: f32 = 1.65;
pub const EYE_SEATED: f32 = 1.22;
const RADIUS: f32 = 0.3;
const WALK_SPEED: f32 = 2.1;
const RUN_SPEED: f32 = 5.0;
pub(crate) const LOOK_SENS: f32 = 0.0022;
/// Mouse pixels to move the aim cursor from centre to the edge of its ring.
const AIM_PIXELS: f32 = 380.0;
pub const AIM_DEADZONE: f32 = 0.06;

pub fn spawn_player(
    mut commands: Commands,
    ship: Single<Entity, With<PlayerShip>>,
    skybox: Res<SkyboxImage>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    seed: Res<crate::alien::UniverseSeed>,
    mut body_type: ResMut<BodyType>,
) {
    let species = std::env::var("BTF_LOOK").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
    let outfit = std::env::var("BTF_OUTFIT").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
    let mut look = PlayerLook { seed: seed.0, species, outfit, ..default() };
    // BTF_CFG=helmet,armour,boots,primary,secondary,plate,lights (testing the outfitter).
    if let Ok(v) = std::env::var("BTF_CFG") {
        let n: Vec<u8> = v.split(',').filter_map(|x| x.parse().ok()).collect();
        if n.len() >= 7 {
            (look.helmet, look.armour, look.boots, look.primary, look.secondary, look.plate, look.lights) = (n[0], n[1], n[2], n[3], n[4], n[5], n[6]);
        }
        // (Two more: skin, hair.)
        if n.len() == 9 {
            (look.skin, look.hair) = (n[7], n[8]);
        }
    }
    commands.insert_resource(look);
    // A different you every game.
    // You start male (B cycles body types, K rolls a new look).
    *body_type = BodyType::Male;
    let player = commands
        .spawn((
            Name::new("Player"),
            Player {
                yaw: std::f32::consts::FRAC_PI_4,
                pitch: 0.0,
                mode: Mode::Walking,
                bob: 0.0,
                moving: 0.0,
                body_yaw: std::f32::consts::FRAC_PI_4,
                seat: Vec3::ZERO,
                hop: 0.0,
                vy: 0.0,
                crouch: 0.0,
                roll: -1.0,
                roll_dir: Vec2::Y,
                stand: 0.0,
                swim: 0.0,
                swim_vel: Vec3::ZERO,
                swim_tilt: 0.0,
                under: false,
                station: false,
            },
            Transform::from_xyz(0.5, 0.0, 6.5),
            Visibility::default(),
            // Base 100, plus the vest (+50) and trauma implant (+25) you start with.
            crate::combat::Health::new(175.0),
            ChildOf(*ship),
            children![(
                PlayerCamera,
                Camera3d::default(),
                Projection::Perspective(PerspectiveProjection {
                    fov: 75f32.to_radians(),
                    near: 0.05,
                    far: 3.0e6,
                    ..default()
                }),
                Tonemapping::TonyMcMapface,
                Bloom::NATURAL,
                Skybox { image: skybox.0.clone(), brightness: 900.0, rotation: Quat::IDENTITY },
                Transform::from_xyz(0.0, EYE_STANDING, 0.0),
            )],
        ))
        .id();
    spawn_body(&mut commands, player, &mut meshes, &mut materials, *body_type, seed.0, look.morph(seed.0));
}

/// Body types, cycled with B.
#[derive(Resource, Default, Clone, Copy, PartialEq, Eq, Debug)]
pub enum BodyType {
    #[default]
    Male,
    Female,
    Androgynous,
}

impl BodyType {
    pub fn label(self) -> &'static str {
        match self {
            BodyType::Male => "MALE",
            BodyType::Female => "FEMALE",
            BodyType::Androgynous => "ANDROGYNOUS",
        }
    }
}

/// A spacer in utilitarian work gear: slate coverall, hi-vis bands, harness,
/// life-support pack, work gloves and boots, and a hard-shell helmet.
fn spawn_body(commands: &mut Commands, player: Entity, meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>, body: BodyType, seed: u32, morph: crate::alien::Morph) {
    let root = spawn_player_body(commands, player, meshes, materials, body, seed, morph);
    commands.entity(root).insert((Body, Visibility::Hidden));
}

/// A player's body (yours, or another player's in multiplayer) under
/// `player`: returns its root.
pub fn spawn_player_body(commands: &mut Commands, player: Entity, meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>, body: BodyType, seed: u32, morph: crate::alien::Morph) -> Entity {
    let mut mat = |c: Color, rough: f32, metal: f32| materials.add(StandardMaterial { base_color: c, perceptual_roughness: rough, metallic: metal, ..default() });
    let kit = crate::humanoid::SpaceKit {
        shell: mat(Color::srgb(0.85, 0.4, 0.1), 0.45, 0.0),
        visor: mat(Color::srgb(0.03, 0.04, 0.05), 0.06, 0.6),
        gear: mat(Color::srgb(0.95, 0.5, 0.1), 0.5, 0.0),
        metal: mat(Color::srgb(0.45, 0.45, 0.44), 0.35, 0.8),
        gloves: mat(Color::srgb(0.36, 0.28, 0.19), 0.8, 0.0),
        lamp: materials.add(StandardMaterial { base_color: Color::BLACK, emissive: LinearRgba::rgb(8.0, 7.5, 6.0), ..default() }),
    };
    let mut mat = |c: Color, rough: f32| materials.add(StandardMaterial { base_color: c, perceptual_roughness: rough, ..default() });
    let (skin, hair) = match body {
        BodyType::Male => (Color::srgb(0.66, 0.48, 0.37), Color::srgb(0.09, 0.07, 0.05)),
        BodyType::Female => (Color::srgb(0.74, 0.55, 0.45), Color::srgb(0.25, 0.13, 0.07)),
        BodyType::Androgynous => (Color::srgb(0.55, 0.4, 0.31), Color::srgb(0.12, 0.12, 0.13)),
    };
    let look = crate::humanoid::Look {
        skin: mat(skin, 0.55),
        suit: mat(Color::srgb(0.2, 0.25, 0.27), 0.85),
        trim: mat(Color::srgb(0.1, 0.11, 0.11), 0.75),
        boots: mat(Color::srgb(0.18, 0.13, 0.09), 0.6),
        hair: Some(mat(hair, 0.85)),
        eyes: mat(Color::srgb(0.03, 0.03, 0.03), 0.2),
        build: 1.0,
        giant: false,
        ribbed: false,
        spacesuit: Some(kit),
        physique: match body {
            BodyType::Male => crate::humanoid::Physique::male(),
            BodyType::Female => crate::humanoid::Physique::female(),
            BodyType::Androgynous => crate::humanoid::Physique::androgynous(),
        },
    };
    let root = crate::humanoid::spawn(commands, meshes, player, &look, Transform::default(), &Vec::new());
    use crate::rig::{HairStyle, Kit, Outfit, Sex};
    // Hair, its colour, skin tone, build and the colour of your coveralls all
    // come from this game's seed.
    let r = |k: i32| crate::textures::hash3(seed as i32, k, 41, 9);
    let pick = (r(0) * 4.0) as usize % 4;
    let (sex, hair) = match body {
        BodyType::Male => (Sex::Male, [vec![HairStyle::Buzzed], vec![HairStyle::Buzzed, HairStyle::Beard], vec![HairStyle::Parted], vec![HairStyle::Parted, HairStyle::Beard]][pick].clone()),
        BodyType::Female => (Sex::Female, [vec![HairStyle::Buns], vec![HairStyle::Long], vec![HairStyle::BuzzedFemale], vec![HairStyle::Long]][pick].clone()),
        BodyType::Androgynous => (Sex::Female, [vec![HairStyle::BuzzedFemale], vec![HairStyle::Buzzed], vec![HairStyle::Parted], vec![HairStyle::BuzzedFemale]][pick].clone()),
    };
    let mut outfit = Outfit::for_look(sex, Kit::Player, hair, &look);
    outfit.helmeted = true;
    const HAIR: [(f32, f32, f32); 8] = [(0.04, 0.03, 0.03), (0.1, 0.06, 0.04), (0.22, 0.13, 0.07), (0.35, 0.14, 0.06), (0.62, 0.48, 0.28), (0.45, 0.45, 0.45), (0.1, 0.2, 0.45), (0.5, 0.08, 0.1)];
    let (hr, hg, hb) = HAIR[(r(1) * HAIR.len() as f32) as usize % HAIR.len()];
    outfit.hair_color = morph.hair.unwrap_or(Color::srgb(hr, hg, hb));
    // Your build and skin tone vary; the coverall stays a coverall (no hue shift).
    if morph.key < 900 || morph.key >= 1000 {
        // Not human: no hair.
        outfit.hair.clear();
    }
    outfit.morph = Some(morph);
    commands.entity(root).insert(outfit);
    root
}

/// Another player's look, on their body (yours is the `PlayerLook` resource).
#[derive(Component, Clone, Copy)]
pub struct WornLook(pub PlayerLook);

/// How you look: K rolls a new one (body, hair, skin, build, and species).
#[derive(Resource, Clone, Copy, PartialEq, Debug, Default)]
pub struct PlayerLook {
    pub seed: u32,
    /// 0 human, 1 Tessari, 2 Vorr, 3 Ixil, 5 Oruun, 6 Silent (4, once an
    /// uncatalogued species, is no longer used).
    pub species: u8,
    /// Which uncatalogued species (0 = this universe's own): each has its
    /// own head shape and colouring.
    pub variant: u8,
    /// Arms, for aliens: 0 the species' own, 1 two, 2 four.
    pub arms: u8,
    /// Which of your outfits you're wearing (O cycles).
    pub outfit: u8,
    /// Customizer overrides (0 = the outfit's own): helmet style, armour
    /// style, boots, and palette colours for the main fabric, the trim,
    /// the plates and the lights.
    pub helmet: u8,
    pub armour: u8,
    pub boots: u8,
    pub primary: u8,
    pub secondary: u8,
    pub plate: u8,
    pub lights: u8,
    /// Skin colour (0 = your own, or your species'): from `HUMAN_SKIN` for
    /// people, `ALIEN_SKIN` for everyone else.
    pub skin: u8,
    /// Hair colour (0 = your own): from `HAIR_COLOURS`.
    pub hair: u8,
}

/// The outfitter's skin tones for people (entry 0 = the one you were born with).
pub const HUMAN_SKIN: [(&str, [f32; 3]); 9] = [
    ("YOUR OWN", [0.0; 3]),
    ("PORCELAIN", [0.93, 0.78, 0.7]),
    ("FAIR", [0.86, 0.68, 0.57]),
    ("LIGHT", [0.8, 0.62, 0.5]),
    ("OLIVE", [0.7, 0.56, 0.4]),
    ("TAN", [0.62, 0.44, 0.32]),
    ("BROWN", [0.47, 0.32, 0.22]),
    ("DARK", [0.33, 0.22, 0.15]),
    ("DEEP", [0.22, 0.14, 0.1]),
];

/// Skin colours for other species (entry 0 = the species' own).
pub const ALIEN_SKIN: [(&str, [f32; 3]); 12] = [
    ("SPECIES", [0.0; 3]),
    ("SKY BLUE", [0.42, 0.66, 1.0]),
    ("TEAL", [0.3, 0.72, 0.66]),
    ("JADE", [0.35, 0.62, 0.32]),
    ("MOSS", [0.17, 0.27, 0.17]),
    ("VIOLET", [0.4, 0.3, 1.0]),
    ("CRIMSON", [0.66, 0.18, 0.18]),
    ("BRICK", [0.66, 0.44, 0.36]),
    ("GOLD", [0.85, 0.65, 0.25]),
    ("BONE", [0.85, 0.82, 0.72]),
    ("ASH", [0.45, 0.45, 0.48]),
    ("SLATE", [0.07, 0.08, 0.085]),
];

/// Hair colours (entry 0 = the one you were born with).
pub const HAIR_COLOURS: [(&str, [f32; 3]); 15] = [
    ("YOUR OWN", [0.0; 3]),
    ("BLACK", [0.04, 0.03, 0.03]),
    ("DARK BROWN", [0.1, 0.06, 0.04]),
    ("BROWN", [0.22, 0.13, 0.07]),
    ("AUBURN", [0.35, 0.14, 0.06]),
    ("COPPER", [0.6, 0.25, 0.08]),
    ("BLONDE", [0.62, 0.48, 0.28]),
    ("PLATINUM", [0.85, 0.8, 0.68]),
    ("GREY", [0.45, 0.45, 0.45]),
    ("WHITE", [0.9, 0.9, 0.9]),
    ("BLUE", [0.1, 0.2, 0.45]),
    ("RED", [0.5, 0.08, 0.1]),
    ("GREEN", [0.12, 0.38, 0.16]),
    ("VIOLET", [0.32, 0.14, 0.5]),
    ("PINK", [0.85, 0.4, 0.6]),
];

fn rgb(c: [f32; 3]) -> Color {
    Color::srgb(c[0], c[1], c[2])
}

impl PlayerLook {
    pub fn morph(&self, _universe: u32) -> crate::alien::Morph {
        let mut m = match self.species {
            1 => crate::alien::Morph::tessari(self.seed),
            2 => crate::alien::Morph::vorr(self.seed),
            3 => crate::alien::Morph::ixil(self.seed),
            5 => crate::alien::Morph::oruun(self.seed),
            6 => crate::alien::Morph::silent(self.seed),
            _ => {
                let mut m = crate::alien::Morph::human(self.seed, true);
                m.key = 900 + m.key % 100;
                // (Its own key: the skin texture is painted with the tone.)
                if self.skin > 0 {
                    let c = rgb(HUMAN_SKIN[self.skin as usize % HUMAN_SKIN.len()].1);
                    m.skin = c;
                    m.pattern_color = c;
                    m.key = 950 + self.skin as u32 % HUMAN_SKIN.len() as u32;
                }
                if self.hair > 0 {
                    m.hair = Some(rgb(HAIR_COLOURS[self.hair as usize % HAIR_COLOURS.len()].1));
                }
                return m;
            }
        };
        if self.skin > 0 {
            m.tint = Some(rgb(ALIEN_SKIN[self.skin as usize % ALIEN_SKIN.len()].1));
        }
        match self.arms {
            1 => m.arms4 = false,
            2 => m.arms4 = true,
            _ => {}
        }
        m
    }
    pub fn species_name(&self) -> &'static str {
        ["HUMAN", "TESSARI", "VORR", "IXIL", "UNKNOWN SPECIES", "ORUUN", "SILENT"][self.species as usize % 7]
    }
}

/// Set by the screenshot script to switch body type directly.
#[derive(Resource, Default)]
pub struct ForceBody(pub Option<BodyType>);

/// B cycles male / female / androgynous and rebuilds the body.
#[allow(clippy::too_many_arguments)]
fn change_body(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    controls: Res<Controls>,
    mut force: ResMut<ForceBody>,
    walker: Single<&Player>,
    mut body_type: ResMut<BodyType>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    player: Single<Entity, With<Player>>,
    body: Query<Entity, With<Body>>,
    seed: Res<crate::alien::UniverseSeed>,
    mut look: ResMut<PlayerLook>,
    mut rolls: Local<u32>,
) {
    // Changed from the outfitter: rebuild with the new look.
    if look.is_changed() && !look.is_added() && controls.customize {
        for e in &body {
            commands.entity(e).despawn();
        }
        spawn_body(&mut commands, *player, &mut meshes, &mut materials, *body_type, look.seed, look.morph(seed.0));
        return;
    }
    if !controls.scripted && walker.mode == Mode::Walking && keys.just_pressed(KeyCode::KeyO) {
        // Next outfit: rebuild the body (its clothes are cut to fit it).
        look.outfit = (look.outfit + 1) % crate::clothes::PLAYER_OUTFITS as u8;
        for e in &body {
            commands.entity(e).despawn();
        }
        spawn_body(&mut commands, *player, &mut meshes, &mut materials, *body_type, look.seed, look.morph(seed.0));
        return;
    }
    if !controls.scripted && walker.mode == Mode::Walking && keys.just_pressed(KeyCode::KeyK) {
        // A whole new you.
        *rolls += 1;
        let s = seed.0 ^ rolls.wrapping_mul(0x9E3779B9);
        let r = |k: i32| crate::textures::hash3(s as i32, k, 5, 5);
        look.seed = s;
        look.species = if r(1) < 0.5 { 0 } else { [1u8, 2, 3, 5, 6][(r(2) * 5.0) as usize % 5] };
        *body_type = [BodyType::Male, BodyType::Female, BodyType::Androgynous][(r(3) * 3.0) as usize % 3];
        for e in &body {
            commands.entity(e).despawn();
        }
        spawn_body(&mut commands, *player, &mut meshes, &mut materials, *body_type, look.seed, look.morph(seed.0));
        return;
    }
    if let Some(forced) = force.0.take() {
        if forced == *body_type {
            return;
        }
        *body_type = forced;
    } else {
        if controls.scripted || walker.mode != Mode::Walking || !keys.just_pressed(KeyCode::KeyB) {
            return;
        }
        *body_type = match *body_type {
            BodyType::Male => BodyType::Female,
            BodyType::Female => BodyType::Androgynous,
            BodyType::Androgynous => BodyType::Male,
        };
    }
    for e in &body {
        commands.entity(e).despawn();
    }
    spawn_body(&mut commands, *player, &mut meshes, &mut materials, *body_type, look.seed, look.morph(seed.0));
}

pub(crate) fn cursor_grab(
    mut cursor: Single<&mut CursorOptions>,
    window: Single<&Window>,
    mouse: Res<ButtonInput<MouseButton>>,
    menu: Res<crate::settings::Menu>,
    mut controls: ResMut<Controls>,
    mut was_panel: Local<bool>,
) {
    // Anything on screen you work with the mouse: the settings menu (ESC),
    // the explorer's overview (F1) and blueprint (F2). While one is up the
    // mouse is free; when the last one goes, it's taken back.
    let panel = menu.open || menu.net || controls.overview || controls.blueprint;
    let closed = *was_panel && !panel;
    *was_panel = panel;
    // (Test scripts otherwise keep whatever grab they set.)
    if controls.scripted && !panel && !closed {
        return;
    }
    // (Test runs, BTF_LIVE, often have no focus: they keep a grab they're given.)
    let unfocused = !window.focused && std::env::var_os("BTF_LIVE").is_none();
    let want = if panel || unfocused {
        false
    } else if menu.just_closed || closed || mouse.just_pressed(MouseButton::Left) {
        true
    } else {
        controls.grabbed
    };
    if want != controls.grabbed {
        controls.grabbed = want;
        cursor.visible = !want;
        cursor.grab_mode = if want { CursorGrabMode::Locked } else { CursorGrabMode::None };
    }
}

fn interact(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    decks: Query<&Deck>,
    parents: Query<&ChildOf>,
    mut controls: ResMut<Controls>,
    mut player: Single<(Entity, &mut Player, &mut Transform, &ChildOf)>,
    lanes: Query<(&crate::docking::LaunchLane, &crate::docking::DockingPort, &ChildOf)>,
    seat_only: Query<(&crate::fleet::jet::SeatOnly, &crate::ship::Ship, Option<&ChildOf>)>,
) {
    let (player_e, ref mut p, ref mut tf, parent) = *player;
    let deck_e = parent.parent();
    let Ok(deck) = decks.get(deck_e) else { return };
    controls.near_chair = None;
    controls.near_station = false;
    controls.near_hatch = None;
    // A hatch works when the deck on the other end is docked to this one.
    // (Or another deck of the same vessel: a ladder between its levels.)
    let linked = |target: Entity| {
        parents.get(target).is_ok_and(|c| c.parent() == deck_e)
            || parents.get(deck_e).is_ok_and(|c| c.parent() == target)
            || parents.get(target).ok().zip(parents.get(deck_e).ok()).is_some_and(|(a, b)| a.parent() == b.parent())
    };
    let mut hatch_use = None;
    // (Which way the station within reach faces.)
    let mut station_yaw = 0.0f32;
    if p.mode == Mode::Walking {
        for h in &deck.hatches {
            let Some(target) = h.target else { continue };
            if linked(target) && Vec2::new(tf.translation.x - h.pos.x, tf.translation.z - h.pos.z).length() < 1.0 {
                controls.near_hatch = Some(h.label);
                hatch_use = Some((target, h.arrive));
            }
        }
    }
    // A hangar fighter parked here: climb straight into its seat.
    let mut board = None;
    if p.mode == Mode::Walking {
        for (lane, port, pc) in &lanes {
            let Some(f) = port.occupant.filter(|_| pc.parent() == deck_e) else { continue };
            if Vec2::new(tf.translation.x - lane.pad.x, tf.translation.z - lane.pad.z).length() < lane.reach && seat_only.contains(f) {
                controls.near_hatch = Some("CLIMB INTO THE FIGHTER");
                board = Some(f);
            }
        }
    }
    if p.mode == Mode::Walking {
        let taken = TAKEN_SEATS.lock().unwrap().clone();
        for c in &deck.chairs {
            let d = Vec2::new(tf.translation.x - c.x, tf.translation.z - c.z).length();
            // (Someone else is flying from it: leave them to it.)
            if taken.iter().any(|(de, at)| *de == deck_e && Vec2::new(at.x - c.x, at.z - c.z).length() < 0.8) {
                if d < 1.5 {
                    controls.near_hatch = Some("HELM TAKEN");
                }
                continue;
            }
            if d < 1.5 {
                controls.near_chair = Some(*c);
            }
        }
        // The other stations (the helm wins if both are in reach).
        if controls.near_chair.is_none() {
            let mut best = 1.2f32;
            for (c, cy) in &deck.stations {
                let d = Vec2::new(tf.translation.x - c.x, tf.translation.z - c.z).length();
                if taken.iter().any(|(de, at)| *de == deck_e && Vec2::new(at.x - c.x, at.z - c.z).length() < 0.8) {
                    if d < 1.2 {
                        controls.near_hatch = Some("STATION TAKEN");
                    }
                    continue;
                }
                if d < best {
                    best = d;
                    controls.near_chair = Some(*c);
                    controls.near_station = true;
                    station_yaw = *cy;
                }
            }
        }
    }
    tf.rotation = Quat::from_rotation_y(p.yaw);
    if controls.scripted {
        return;
    }
    if keys.just_pressed(KeyCode::KeyV) {
        controls.external = !controls.external;
    }
    if !keys.just_pressed(KeyCode::KeyF) {
        return;
    }
    if let (Some(f), None) = (board, controls.near_chair) {
        if let Ok((so, ..)) = seat_only.get(f) {
            commands.entity(player_e).insert(ChildOf(f));
            p.mode = Mode::Piloting;
            p.station = false;
            p.seat = so.seat;
            p.yaw = 0.0;
            p.body_yaw = 0.0;
            p.pitch = 0.0;
            tf.translation = so.seat;
            controls.aim = Vec2::ZERO;
            controls.orbit = Vec2::ZERO;
            controls.chase_zoom = 0.0;
            controls.near_hatch = None;
            return;
        }
    }
    if let (Some((target, arrive)), None) = (hatch_use, controls.near_chair) {
        commands.entity(player_e).insert(ChildOf(target));
        tf.translation = arrive;
        controls.near_hatch = None;
        return;
    }
    match (p.mode, controls.near_chair) {
        (Mode::Walking, Some(chair)) => {
            p.mode = Mode::Piloting;
            p.station = controls.near_station;
            p.seat = chair;
            // (A station may face a side console, and you sit facing it; but
            // you look out from the helm, forward.)
            let facing = if p.station { station_yaw } else { 0.0 };
            p.yaw = 0.0;
            p.body_yaw = facing;
            p.pitch = 0.0;
            tf.translation = chair;
            // (A fresh seat: view centred, chase camera back where it's built.)
            controls.aim = Vec2::ZERO;
            controls.orbit = Vec2::ZERO;
            controls.chase_zoom = 0.0;
        }
        (Mode::Piloting, _) if seat_only.contains(deck_e) => {
            // Out of a hangar fighter only onto the pad it's parked on.
            let Ok((_, ship, holder)) = seat_only.get(deck_e) else { return };
            let Some((lane, _, level)) = holder.filter(|_| ship.docked).and_then(|c| lanes.get(c.parent()).ok()) else { return };
            commands.entity(player_e).insert(ChildOf(level.parent()));
            p.mode = Mode::Walking;
            tf.translation = lane.exit;
            let d = lane.pad - lane.exit;
            p.yaw = (-d.x).atan2(-d.z);
            p.body_yaw = p.yaw;
        }
        (Mode::Piloting, _) => {
            p.mode = Mode::Walking;
            p.station = false;
            p.pitch = 0.0;
            // Step out behind the seat, still facing the way it does.
            tf.translation = p.seat + Quat::from_rotation_y(p.body_yaw) * Vec3::new(0.0, 0.0, 0.9);
            tf.translation.y = 0.0;
            p.yaw = p.body_yaw;
        }
        _ => {}
    }
}

#[allow(clippy::too_many_arguments)]
/// Testing: BTF_SPIN=<pixels> moves the mouse that far sideways every frame
/// (turning as you walk, with BTF_LIVE_WALK).
fn debug_spin(mut mouse: ResMut<AccumulatedMouseMotion>, mut controls: ResMut<Controls>) {
    let Some(px) = std::env::var("BTF_SPIN").ok().and_then(|v| v.parse::<f32>().ok()) else { return };
    controls.grabbed = true;
    mouse.delta.x += px;
}

fn walk(
    mut commands: Commands,
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<AccumulatedMouseMotion>,
    mut controls: ResMut<Controls>,
    gear: Res<crate::gear::Gear>,
    decks: Query<(Entity, &Deck, &GlobalTransform)>,
    parents: Query<&ChildOf, Without<Player>>,
    mut player: Single<(Entity, &mut Player, &mut Transform, &ChildOf, &crate::combat::Health)>,
    cells: Query<(), With<crate::moon::PatchCell>>,
) {
    let (player_e, ref mut p, ref mut tf, parent, hp) = *player;
    if std::env::var_os("BTF_WALKLOG").is_some() && keys.pressed(KeyCode::KeyW) && (p.mode != Mode::Walking || !hp.alive() || controls.scripted || controls.customize) {
        eprintln!("WALKSTATE mode {:?} alive {} scripted {} customize {}", p.mode, hp.alive(), controls.scripted, controls.customize);
    }
    if p.mode != Mode::Walking || !hp.alive() {
        return;
    }
    let Ok((deck_e, deck, deck_gt)) = decks.get(parent.parent()) else { return };
    let dt = time.delta_secs().min(0.05);
    if controls.customize {
        // The outfitter turns the camera with the mouse instead (customize.rs).
    } else if controls.grabbed {
        p.yaw -= mouse.delta.x * LOOK_SENS;
        p.pitch = (p.pitch - mouse.delta.y * LOOK_SENS).clamp(-1.45, 1.45);
    }
    tf.rotation = Quat::from_rotation_y(p.yaw);

    let mut input = Vec2::ZERO;
    let live = !controls.scripted;
    if live {
        input.y += keys.pressed(KeyCode::KeyW) as i32 as f32 - keys.pressed(KeyCode::KeyS) as i32 as f32;
        input.x += keys.pressed(KeyCode::KeyD) as i32 as f32 - keys.pressed(KeyCode::KeyA) as i32 as f32;
    }
    let input = input.normalize_or_zero();
    // In the sea: wading slows you; deeper than your chest, you swim (float
    // with your head out, Space up, Ctrl down).
    let water = deck.ground.as_ref().map_or(0.0, |g| g.water_depth(tf.translation.xz()));
    let swimming = water > SWIM_DEPTH;
    let grounded = p.hop <= p.stand + 0.01 && p.vy <= 0.0 && !swimming;

    // Crouch (Ctrl, hold), jump (Space), combat roll (R).
    let crouch_want = if live && keys.pressed(KeyCode::ControlLeft) && p.roll < 0.0 && !swimming { 1.0 } else { 0.0 };
    p.crouch += (crouch_want - p.crouch) * (dt * 10.0).min(1.0);
    if live && keys.just_pressed(KeyCode::Space) && grounded && p.roll < 0.0 && p.crouch < 0.5 {
        p.vy = if gear.jump_jets { 7.5 } else { 4.6 };
    }
    if live && keys.just_pressed(KeyCode::KeyR) && grounded && p.roll < 0.0 {
        let dir = if input == Vec2::ZERO { Vec2::new(0.0, 1.0) } else { input };
        p.roll = 0.0;
        p.roll_dir = dir;
    }
    p.swim += ((swimming as u8 as f32) - p.swim) * (dt * 5.0).min(1.0);
    // (Not swimming: whatever way you were going in the water is spent.)
    if !swimming {
        p.swim_vel = Vec3::ZERO;
        p.under = false;
        p.swim_tilt *= 1.0 - (dt * 5.0).min(1.0);
    }
    if swimming {
        // Swimming: you go the way you look (look down and push on to dive,
        // up to come up), Space kicks up, Ctrl down; Shift swims hard. The
        // water holds you back: you glide to a stop, and you can't turn on
        // the spot. Left alone you bob up to float at the surface, head out.
        let float = water - FLOAT_DEPTH;
        let up = live && keys.pressed(KeyCode::Space);
        let down = live && keys.pressed(KeyCode::ControlLeft);
        let hard = live && keys.pressed(KeyCode::ShiftLeft);
        let near_top = p.hop >= float - 0.6;
        let look = Quat::from_rotation_y(p.yaw) * Quat::from_rotation_x(p.pitch);
        let mut dir = look * Vec3::NEG_Z * input.y + Quat::from_rotation_y(p.yaw) * Vec3::X * input.x;
        // (At the surface, looking level or up just swims along it: only
        // looking well down takes you under.)
        let along_top = near_top && p.pitch > -0.35 && !down;
        if along_top {
            dir.y = 0.0;
        }
        let dir = dir.normalize_or_zero();
        let pace = if hard { SWIM_FAST } else { SWIM_SPEED };
        let mut want = dir * pace;
        if along_top && !up {
            // (Held at the surface as you go.)
            want.y = ((float - p.hop) * 2.5).clamp(-1.0, 1.0);
        }
        if up {
            want.y = want.y.max(0.0) + 1.6;
        } else if down {
            want.y = want.y.min(0.0) - 1.6;
        } else if input == Vec2::ZERO {
            // Afloat: drawn to the surface near it, a slow rise deeper down.
            want.y = if p.hop > float - 1.2 { ((float - p.hop) * 2.0).clamp(-1.0, 1.0) } else { 0.35 };
        }
        // Strokes push you on quickly; the water stops you slowly.
        let rate = if want.length_squared() > p.swim_vel.length_squared() { 3.0 } else { 1.6 };
        let v = p.swim_vel;
        p.swim_vel = v + (want - v) * (dt * rate).min(1.0);
        p.hop += p.swim_vel.y * dt;
        if p.hop >= float {
            p.hop = float.max(p.stand);
            p.swim_vel.y = p.swim_vel.y.min(0.0);
        }
        if p.hop <= p.stand {
            p.hop = p.stand;
            p.swim_vel.y = p.swim_vel.y.max(0.0);
        }
        p.vy = p.swim_vel.y;
        p.roll = -1.0;
        // Head under (your head's about a metre and a half over your feet
        // afloat, held up out of it).
        p.under = p.hop < float - 0.35;
        // The body lies along the way it's going (level when still).
        let flat = p.swim_vel.xz().length();
        // (Only your own strokes: drifting up, or kicking straight up or
        // down, you stay upright, treading water.)
        let tilt = if input != Vec2::ZERO && flat + p.swim_vel.y.abs() > 0.3 { p.swim_vel.y.atan2(flat.max(0.2)).clamp(-1.35, 1.0) } else { 0.0 };
        p.swim_tilt += (tilt - p.swim_tilt) * (dt * 3.0).min(1.0);
    } else {
        p.vy -= 9.8 * dt;
        p.hop = (p.hop + p.vy * dt).max(p.stand);
    }
    if p.hop <= p.stand {
        p.vy = p.vy.max(0.0);
    }
    // Head against the ceiling: stop rising.
    let here_xz = tf.translation.xz();
    if let Some(ceil) = deck.ceiling_at(here_xz) {
        let headroom = ceil - deck.ground_y(here_xz) - (1.85 - 0.7 * p.crouch);
        if p.hop > headroom.max(p.stand) {
            p.hop = headroom.max(p.stand);
            p.vy = p.vy.min(0.0);
        }
    }

    let mut speed = if keys.pressed(KeyCode::ShiftLeft) && p.crouch < 0.5 && !swimming { RUN_SPEED } else { WALK_SPEED };
    speed *= 1.0 - 0.55 * p.crouch;
    // Water drags at you wading: more the deeper it is.
    speed *= 1.0 - 0.4 * (water / SWIM_DEPTH).clamp(0.0, 1.0);
    let mut wish = (tf.rotation * Vec3::NEG_Z * input.y + tf.rotation * Vec3::X * input.x) * speed;
    if swimming {
        wish = Vec3::new(p.swim_vel.x, 0.0, p.swim_vel.z);
    }
    if p.roll >= 0.0 {
        // Committed to the roll: fast and in a straight line.
        p.roll += dt / 0.65;
        let d = p.roll_dir;
        wish = (tf.rotation * Vec3::NEG_Z * d.y + tf.rotation * Vec3::X * d.x) * 6.5 * (1.0 - p.roll * 0.5);
        if p.roll >= 1.0 {
            p.roll = -1.0;
        }
    }

    let target = if input == Vec2::ZERO || swimming { 0.0 } else { 1.0 };
    p.moving += (target - p.moving) * (dt * 8.0).min(1.0);
    p.bob += dt * speed * 2.4 * p.moving;
    if controls.customize {
        // The studio: walk, run, crouch and jump on the spot. You turn to
        // face the way you're pushing (as the camera sees it); the floor
        // doesn't move.
        controls.studio_speed = if input == Vec2::ZERO { 0.0 } else { speed };
        if input != Vec2::ZERO {
            let cy = p.yaw + controls.studio_yaw + controls.spin;
            let dir = Quat::from_rotation_y(cy) * Vec3::new(input.x, 0.0, -input.y);
            let want = (-dir.x).atan2(-dir.z);
            let diff = (want - p.body_yaw + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
            p.body_yaw += diff * (dt * 10.0).min(1.0);
        }
        p.stand = 0.0;
        let y = deck.ground_y(tf.translation.xz());
        tf.translation.y = y + p.hop;
        return;
    }
    controls.studio_speed = 0.0;
    // Gun up (just fired, or aiming with RMB): face the aim. Otherwise walk
    // like you would empty-handed.
    if !controls.external || (gear.item != crate::gear::Item::Hands && gear.ready > 0.0) {
        p.body_yaw = p.yaw;
    } else if input != Vec2::ZERO || p.roll >= 0.0 {
        // In third person the body turns to face where it's moving.
        let want = (-wish.x).atan2(-wish.z);
        let diff = (want - p.body_yaw + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
        p.body_yaw += diff * (dt * 10.0).min(1.0);
    }

    let old = Vec2::new(tf.translation.x, tf.translation.z);
    let feet = p.hop;
    let mut pos = resolve_collisions(old + Vec2::new(wish.x, wish.z) * dt, deck, feet);
    if std::env::var_os("BTF_WALKLOG").is_some() && wish.length() > 0.1 && (pos - old).length() < wish.length() * dt * 0.2 {
        eprintln!("WALKBLOCK collision at {old}");
    }
    // Out on a world: no walking straight up a cliff (anything steeper than
    // one in one). Down is always fine.
    if deck.ground.is_some() && p.roll < 0.0 && !swimming {
        let run = (pos - old).length();
        if run > 1.0e-4 && deck.ground_y(pos) - deck.ground_y(old) > run {
            if std::env::var_os("BTF_WALKLOG").is_some() {
                eprintln!("WALKBLOCK slope rise {:.3} run {:.3} at {old}", deck.ground_y(pos) - deck.ground_y(old), run);
            }
            pos = old;
        }
    }
    // Nor up a boulder's steep side, a step at a time: jump onto it.
    if !deck.mounds.is_empty() && p.roll < 0.0 {
        let run = (pos - old).length();
        let (from, to) = (mound_under(old, deck, feet), mound_under(pos, deck, feet));
        if run > 1.0e-4 && to - from > run && to > p.hop + 0.01 {
            pos = old;
        }
    }
    // Ships parked on (or beside) this deck are solid too: collide with their
    // walls in their own frame, and step aboard once you're on their floor.
    let here_parent = parents.get(deck_e).ok().map(|c| c.parent());
    let to_here = deck_gt.affine().inverse();
    let mut aboard: Option<Entity> = None;
    for (other_e, other, other_gt) in &decks {
        if other_e == deck_e {
            continue;
        }
        let op = parents.get(other_e).ok().map(|c| c.parent());
        // (Or a craft parked on a pad of this deck: its decks sit a few
        // parents down from this one.)
        let parked = std::iter::successors(op, |e| parents.get(*e).ok().map(|c| c.parent())).take(4).any(|e| e == deck_e);
        let attached = parked || (op.is_some() && op == here_parent);
        if !attached {
            continue;
        }
        let to_other = other_gt.affine().inverse();
        let q = to_other.transform_point3(deck_gt.transform_point(Vec3::new(pos.x, deck.ground_y(pos), pos.y)));
        // (Up to 3 m from open ground: a landed ship's door is a step up.)
        let reach = if deck.ground.is_some() || other.ground.is_some() { crate::docking::GROUND_STEP } else { 1.5 };
        if (q.y - other.ground_y(q.xz())).abs() > reach {
            continue;
        }
        let q2 = resolve_collisions(q.xz(), other, feet);
        let back = to_here.transform_point3(other_gt.transform_point(Vec3::new(q2.x, q.y, q2.y)));
        pos = back.xz();
        // Ground to ground: the cells of a world overlap at their edges, and
        // crossing from one to the next is `moon::extend_ground`'s job alone
        // (handing you over here as well bounced you between the two every
        // frame, twisting your heading). Only a set piece's own ground (the
        // jungle moon's landing site) takes you from a cell.
        let ground_pair = deck.ground.is_some() && other.ground.is_some();
        let may_board = !ground_pair || (cells.contains(deck_e) && !cells.contains(other_e));
        if may_board && other.on_floor(q2) && !deck.airlocks.iter().any(|a| a.rect.contains(pos)) {
            aboard = Some(other_e);
        }
    }
    // Swimming, you keep your depth as the bottom rises and falls under
    // you (your height's kept from the ground: shift it by the change).
    if swimming && deck.ground.is_some() {
        p.hop += deck.ground_y(old) - deck.ground_y(pos);
        if p.hop < 0.0 {
            // (The bottom comes up to meet you: you're carried up its slope.)
            p.hop = 0.0;
        }
    }
    // What's underfoot here: the top of a crate or table you're above, or the floor.
    p.stand = support(pos, deck, feet);
    if p.hop < p.stand {
        p.hop = p.stand;
        p.vy = p.vy.max(0.0);
    }
    let place = |tf: &mut Transform, d: &Deck, xz: Vec2, hop: f32| {
        tf.translation = Vec3::new(xz.x, d.ground_y(xz) + hop, xz.y);
    };
    if aboard.is_none() && deck.on_floor(pos) {
        place(tf, deck, pos, p.hop);
        return;
    }
    // Off this deck, or stepping aboard: whose floor is here?
    let world = deck_gt.transform_point(Vec3::new(pos.x, deck.ground_y(pos), pos.y));
    let mut order: Vec<_> = decks.iter().filter(|(e, ..)| *e != deck_e).collect();
    order.sort_by_key(|(e, ..)| Some(*e) != aboard);
    for (other_e, other, other_gt) in order {
        let local = other_gt.affine().inverse().transform_point3(world);
        // (Down onto open ground from a landed ship's door: up to 3 m.)
        let reach = if other.ground.is_some() || deck.ground.is_some() { crate::docking::GROUND_STEP } else { 1.0 };
        if (local.y - other.ground_y(local.xz())).abs() < reach && other.on_floor(local.xz()) {
            // Keep facing the same way in the world.
            let rel = other_gt.rotation().inverse() * deck_gt.rotation();
            let f = rel * Vec3::NEG_Z;
            let delta = (-f.x).atan2(-f.z);
            p.yaw += delta;
            p.body_yaw += delta;
            place(tf, other, local.xz(), p.hop);
            tf.rotation = Quat::from_rotation_y(p.yaw);
            commands.entity(player_e).insert(ChildOf(other_e));
            return;
        }
    }
    if deck.on_floor(pos) {
        place(tf, deck, pos, p.hop);
        return;
    }
    // Nowhere to stand: stay put (but still follow the ground and any jump).
    if std::env::var_os("BTF_WALKLOG").is_some() {
        eprintln!("WALKBLOCK nowhere to stand at {pos} (deck floors {:?})", deck.floors.first());
    }
    let here = tf.translation.xz();
    place(tf, deck, here, p.hop);
}

/// How far up you can step without jumping.
const STEP: f32 = 0.35;

/// Water deeper than this (about chest high) and you swim.
const SWIM_DEPTH: f32 = 1.3;

/// Swimming, your feet hang this far under the surface (your head's out).
pub const FLOAT_DEPTH: f32 = 1.45;

/// Swimming speeds (m/s): a steady stroke, and swimming hard (Shift).
const SWIM_SPEED: f32 = 1.7;
const SWIM_FAST: f32 = 2.9;

/// Height (above the deck's ground) of the highest thing under you that you
/// are at or above: box tops you've climbed or jumped onto, else 0.
fn support(p: Vec2, deck: &Deck, feet: f32) -> f32 {
    let boxes = deck
        .boxes
        .iter()
        .zip(&deck.tops)
        .filter(|(r, top)| **top <= feet + STEP && **top < 2.4 && Rect::from_corners(r.min - RADIUS * 0.5, r.max + RADIUS * 0.5).contains(p))
        .map(|(_, top)| *top)
        .fold(0.0, f32::max);
    boxes.max(mound_under(p, deck, feet))
}

/// How much of your foot a boulder's edge holds (you stand on it before
/// your middle is over it).
const FOOT: f32 = RADIUS * 0.6;

/// Height of the boulder tops under your feet that you're on or above.
fn mound_under(p: Vec2, deck: &Deck, feet: f32) -> f32 {
    deck.mounds.iter().map(|m| m.height_at((m.at.distance(p) - FOOT).max(0.0))).filter(|h| *h <= feet + STEP).fold(0.0, f32::max)
}

/// Pushes a circle of radius [`RADIUS`] out of every collider that's taller
/// than where your feet are (low things you're above, you walk over).
pub(crate) fn resolve_collisions(mut p: Vec2, deck: &Deck, feet: f32) -> Vec2 {
    let closed: Vec<Rect> = deck.airlocks.iter().filter(|a| !a.open).map(|a| a.rect).collect();
    let tops: Vec<f32> = deck.tops.iter().copied().chain(closed.iter().map(|_| f32::MAX)).collect();
    for _ in 0..4 {
        for (r, top) in deck.boxes.iter().chain(closed.iter()).zip(&tops) {
            if *top <= feet + STEP {
                continue;
            }
            let closest = p.clamp(r.min, r.max);
            let d = p - closest;
            let dist = d.length();
            if dist < RADIUS {
                if dist > 1e-5 {
                    p = closest + d / dist * RADIUS;
                } else {
                    let pushes = [
                        Vec2::new(r.min.x - RADIUS - p.x, 0.0),
                        Vec2::new(r.max.x + RADIUS - p.x, 0.0),
                        Vec2::new(0.0, r.min.y - RADIUS - p.y),
                        Vec2::new(0.0, r.max.y + RADIUS - p.y),
                    ];
                    let best = pushes.iter().min_by(|a, b| a.length().total_cmp(&b.length())).unwrap();
                    p += *best;
                }
            }
        }
        for (c, r) in &deck.circles {
            let d = p - *c;
            let min = r + RADIUS;
            if d.length_squared() < min * min {
                p = *c + d.normalize_or(Vec2::X) * min;
            }
        }
        // Boulders: kept off the parts higher than you can step up to.
        for m in &deck.mounds {
            let reach = m.reach(feet + STEP);
            if reach <= 0.0 {
                continue;
            }
            let d = p - m.at;
            let min = reach + FOOT;
            if d.length_squared() < min * min {
                p = m.at + d.normalize_or(Vec2::X) * min;
            }
        }
    }
    p
}

/// The vessel a deck belongs to: the deck itself, or its parent.
pub fn vessel_of(deck: Entity, is_ship: &Query<(), With<Ship>>, parents: &Query<&ChildOf>) -> Option<Entity> {
    if is_ship.contains(deck) {
        return Some(deck);
    }
    parents.get(deck).ok().map(|c| c.parent()).filter(|p| is_ship.contains(*p))
}

fn helm(
    keys: Res<ButtonInput<KeyCode>>,
    buttons: Res<ButtonInput<MouseButton>>,
    (mouse, scroll): (Res<AccumulatedMouseMotion>, Res<bevy::input::mouse::AccumulatedMouseScroll>),
    mut controls: ResMut<Controls>,
    mut player: Single<(&mut Player, &ChildOf)>,
    is_ship: Query<(), With<Ship>>,
    parents: Query<&ChildOf>,
    mut ships: Query<&mut Ship>,
    mut was_external: Local<bool>,
) {
    if controls.scripted {
        return;
    }
    let (ref mut player, parent) = *player;
    // Every vessel without a pilot coasts with engines idle; gyros hold attitude.
    for mut ship in &mut ships {
        ship.thrust = Vec3::ZERO;
        ship.rot_cmd = Vec3::ZERO;
        ship.braking = false;
    }
    if player.mode != Mode::Piloting {
        return;
    }
    if player.station {
        // At a station: the mouse is your own camera. In the seat's view
        // you look round from it; outside (V), it swings the chase camera
        // round the ship (the wheel pulls it in or out). C centres it.
        // (The chase camera is worked out from the seat facing forward;
        // back in the seat's own view you face the way the seat does.)
        if controls.external {
            player.yaw = 0.0;
            player.pitch = 0.0;
        }
        *was_external = controls.external;
        if controls.grabbed {
            if controls.external {
                controls.orbit += Vec2::new(-mouse.delta.x, -mouse.delta.y) * 0.004;
                controls.orbit.y = controls.orbit.y.clamp(-1.3, 1.3);
                if scroll.delta.y != 0.0 {
                    let k = if scroll.unit == bevy::input::mouse::MouseScrollUnit::Pixel { 0.004 } else { 0.12 };
                    let z = if controls.chase_zoom > 0.0 { controls.chase_zoom } else { 1.0 };
                    controls.chase_zoom = (z * (1.0 - scroll.delta.y.clamp(-3.0, 3.0) * k)).clamp(0.35, 8.0);
                }
            } else {
                player.yaw = (player.yaw - mouse.delta.x * LOOK_SENS).clamp(-2.4, 2.4);
                player.pitch = (player.pitch - mouse.delta.y * LOOK_SENS).clamp(-1.2, 1.2);
            }
        }
        if keys.just_pressed(KeyCode::KeyC) {
            controls.orbit = Vec2::ZERO;
            player.yaw = 0.0;
            player.pitch = 0.0;
        }
        return;
    }
    let Some(vessel) = vessel_of(parent.parent(), &is_ship, &parents) else { return };
    let Ok(mut ship) = ships.get_mut(vessel) else { return };

    // Mouse-aim: the cursor stays where you leave it; the ship turns toward
    // it, faster the further it is from centre.
    if controls.grabbed {
        if controls.external && buttons.pressed(MouseButton::Right) {
            // Orbit the chase camera instead of steering.
            controls.orbit += Vec2::new(-mouse.delta.x, -mouse.delta.y) * 0.005;
            controls.orbit.y = controls.orbit.y.clamp(-1.3, 1.3);
        } else {
            controls.aim += Vec2::new(mouse.delta.x, mouse.delta.y) / AIM_PIXELS;
        }
        // The wheel pulls the chase camera in or out (not in the seat's own view).
        if controls.external && scroll.delta.y != 0.0 {
            let k = if scroll.unit == bevy::input::mouse::MouseScrollUnit::Pixel { 0.004 } else { 0.12 };
            let z = if controls.chase_zoom > 0.0 { controls.chase_zoom } else { 1.0 };
            controls.chase_zoom = (z * (1.0 - scroll.delta.y.clamp(-3.0, 3.0) * k)).clamp(0.35, 8.0);
        }
    }
    controls.aim = controls.aim.clamp_length_max(1.0);
    if keys.just_pressed(KeyCode::KeyC) {
        controls.aim = Vec2::ZERO;
        controls.orbit = Vec2::ZERO;
    }
    let mag = controls.aim.length();
    let k = ((mag - AIM_DEADZONE) / (1.0 - AIM_DEADZONE)).clamp(0.0, 1.0).powf(1.5);
    let dir = if mag > 0.0 { controls.aim / mag } else { Vec2::ZERO };

    let axis = |pos: KeyCode, neg: KeyCode| (keys.pressed(pos) as i32 - keys.pressed(neg) as i32) as f32;
    ship.thrust = Vec3::new(
        axis(KeyCode::KeyD, KeyCode::KeyA),
        axis(KeyCode::Space, KeyCode::ControlLeft),
        axis(KeyCode::KeyS, KeyCode::KeyW),
    );
    ship.rot_cmd = Vec3::new(-dir.y * k, -dir.x * k, axis(KeyCode::KeyQ, KeyCode::KeyE));
    ship.braking = keys.pressed(KeyCode::KeyX);
    if keys.just_pressed(KeyCode::Tab) {
        ship.dampers = !ship.dampers;
    }
}

#[allow(clippy::type_complexity)]
fn camera_rig(
    controls: Res<Controls>,
    player: Single<(&Player, &Transform, &ChildOf), Without<PlayerCamera>>,
    decks: Query<(&Deck, &Transform, Has<Ship>), Without<PlayerCamera>>,
    vessels: Query<&Vessel>,
    parents: Query<&ChildOf>,
    mut cam: Single<&mut Transform, With<PlayerCamera>>,
    status: Res<crate::moon::MoonStatus>,
    sliced: Query<(), With<crate::universe::Sliced>>,
    (time, mut eased): (Res<Time>, Local<Option<(f32, f32)>>),
) {
    let (player, ptf, parent) = *player;
    let deck_e = parent.parent();
    let Ok((deck, deck_tf, deck_is_vessel)) = decks.get(deck_e) else { return };
    let tf = &mut *cam;
    if status.player_dead_t > 0.0 {
        // Death camera: high over the body, slowly pulling up and away and
        // turning. If your ship was cut apart, far enough to watch the halves drift.
        let k = status.player_dead_t;
        let ease = 1.0 - (-k * 0.55).exp();
        let vessel = if deck_is_vessel { Some(deck_e) } else { parents.get(deck_e).ok().map(|c| c.parent()) };
        let cut = vessel.is_some_and(|v| sliced.contains(v));
        let far = if cut { 80.0 } else { 9.0 };
        let target = Vec3::new(0.0, 0.3, 0.0);
        let want = Quat::from_rotation_y(0.5 + k * 0.22) * Vec3::new(0.0, 2.2 + ease * far * 0.7, 1.6 + ease * far);
        let mut reach = want.length();
        if !cut {
            // Stay inside the room.
            let dir = want / reach;
            for i in 1..=32 {
                let d = reach * i as f32 / 32.0;
                if !camera_clear(deck, ptf.translation + ptf.rotation * (target + dir * d)) {
                    reach = (d - 0.3).max(0.6);
                    break;
                }
            }
        }
        let pos = target + want.normalize() * reach;
        tf.translation = pos;
        tf.rotation = Transform::from_translation(pos).looking_at(target, Vec3::Y).rotation;
        return;
    }
    match (player.mode, controls.external) {
        (Mode::Walking, false) => {
            let bob = player.bob.sin() * 0.035 * player.moving;
            let sway = (player.bob * 0.5).sin() * 0.02 * player.moving;
            let roll = if player.roll >= 0.0 { (player.roll * std::f32::consts::PI).sin() } else { 0.0 };
            let eye = EYE_STANDING * (1.0 - 0.38 * player.crouch) - roll * 0.9;
            // (Swimming: head just out of the water, or where it is under it.)
            let eye = eye + (SWIM_LIFT + 0.12 - eye) * player.swim;
            tf.translation = Vec3::new(sway, eye + bob, 0.0);
            tf.rotation = Quat::from_rotation_x(player.pitch - roll * 0.5);
        }
        (Mode::Walking, true) => {
            // Over the shoulder, pulled in so it never leaves the room.
            let pivot = Vec3::new(0.0, 1.55, 0.0);
            let rot = Quat::from_rotation_x(player.pitch);
            // Debug: BTF_FRONT_CAM looks at you from the front-left.
            let front = std::env::var_os("BTF_FRONT_CAM").is_some();
            let side_cam = std::env::var("BTF_FRONT_CAM").is_ok_and(|v| v == "side");
            let back_cam = std::env::var("BTF_FRONT_CAM").is_ok_and(|v| v == "back");
            // The outfitter: circle slowly in front of you.
            let by = player.body_yaw - player.yaw;
            let front = front || controls.customize;
            // Debug: BTF_CAM=yaw,height,distance (close-ups).
            let custom_cam: Option<Vec3> = std::env::var("BTF_CAM").ok().and_then(|v| {
                let n: Vec<f32> = v.split(',').filter_map(|x| x.parse().ok()).collect();
                (n.len() == 3).then(|| Quat::from_rotation_y(n[0]) * Vec3::new(0.0, n[1], n[2]))
            });
            let front = front || custom_cam.is_some();
            let _ = by;
            let want = if let Some(c) = custom_cam { c } else if controls.customize { Quat::from_rotation_y(controls.studio_yaw + controls.spin) * Quat::from_rotation_x(-controls.tilt) * Vec3::new(0.0, 0.05, if controls.zoom > 0.0 { controls.zoom } else { 2.5 }) } else if back_cam { Quat::from_rotation_y(0.7) * Vec3::new(0.0, 0.1, 2.0) } else if side_cam { Quat::from_rotation_y(-1.57) * Vec3::new(0.0, 0.0, 1.5) } else if front { Quat::from_rotation_y(-2.4) * Vec3::new(0.0, 0.1, 2.2) } else { rot * Vec3::new(0.45, 0.2, 2.8) };
            let len = want.length();
            let dir = want / len;
            let mut reach = len;
            // On open ground the terrain doesn't pull the camera in: it rises
            // over the slope instead (walls and ceilings still pull it in).
            let mut lift = 0.0f32;
            let steps = 28;
            for i in 1..=steps {
                let d = len * i as f32 / steps as f32;
                let in_deck = ptf.translation + ptf.rotation * (pivot + dir * d);
                if deck.ground.is_some() && deck.on_floor(in_deck.xz()) {
                    let need = deck.ground_y(in_deck.xz()) + 0.6 - (in_deck.y + lift);
                    if need > 0.0 {
                        lift += need;
                    }
                    if camera_clear(deck, in_deck + Vec3::Y * lift) {
                        continue;
                    }
                }
                // (The studio has no walls.)
                if !controls.customize && !camera_clear(deck, in_deck + Vec3::Y * lift) {
                    reach = (d - 0.25).max(0.2);
                    break;
                }
            }
            // Eased, so it never jumps: it moves in at once only when a wall
            // is closing on it, otherwise glides.
            let k = (time.delta_secs() * 6.0).min(1.0);
            let (r0, l0) = eased.unwrap_or((reach, lift));
            let r = if reach < r0 - 0.5 { reach } else { r0 + (reach - r0) * k };
            let l = l0 + (lift - l0) * k;
            *eased = Some((r, l));
            tf.translation = pivot + dir * r + Vec3::Y * l;
            tf.rotation = if front { Transform::from_translation(tf.translation).looking_at(pivot - Vec3::Y * 0.4, Vec3::Y).rotation } else { rot };
        }
        (Mode::Piloting, false) => {
            tf.translation = Vec3::new(0.0, EYE_SEATED, -0.05);
            tf.rotation = if player.station { Quat::from_rotation_x(player.pitch) } else { Quat::IDENTITY };
            // At a station you see what the helm sees: from the helm's eye
            // (a little ahead of the pilot's face), looking round from there.
            if let (true, Some(helm)) = (player.station, deck.chairs.first()) {
                let eye = *helm + Vec3::new(0.0, EYE_SEATED, -0.35);
                tf.translation = Quat::from_rotation_y(player.yaw).inverse() * (eye - ptf.translation);
            }
        }
        (Mode::Piloting, true) => {
            let vessel = if deck_is_vessel { Some(deck_e) } else { parents.get(deck_e).ok().map(|c| c.parent()) };
            let chase = vessel
                .and_then(|v| vessels.get(v).ok())
                .map(|v| v.chase)
                .unwrap_or(Vec3::new(0.0, 7.5, 36.0))
                // (Debug: BTF_CHASE=<scale> pulls the chase camera in or out.)
                * std::env::var("BTF_CHASE").ok().and_then(|v| v.parse::<f32>().ok()).unwrap_or(1.0)
                // (The wheel.)
                * if controls.chase_zoom > 0.0 { controls.chase_zoom } else { 1.0 };
            // Look at the vessel's origin, expressed relative to the seat.
            let origin_in_deck = if deck_is_vessel { Vec3::ZERO } else { -deck_tf.translation };
            let target = origin_in_deck - ptf.translation + Vec3::Y * chase.y * 0.3;
            let orbit = Quat::from_rotation_y(controls.orbit.x) * Quat::from_rotation_x(controls.orbit.y);
            if controls.orbit.length() < 0.01 {
                // Default chase view: up and behind, looking well past the
                // nose, so the ship sits low and you can see what's ahead.
                let ship = origin_in_deck - ptf.translation;
                let eye = ship + Vec3::new(chase.x, chase.y * 1.35, chase.z);
                let ahead = ship + Vec3::new(0.0, chase.y * 0.55, -chase.z * 6.0);
                tf.translation = eye;
                tf.look_at(ahead, Vec3::Y);
            } else {
                tf.translation = target + orbit * (chase - target);
                tf.look_at(target, orbit * Vec3::Y);
            }
        }
    }
}

/// The camera may sit anywhere over this deck's floor, clear of walls.
fn camera_clear(deck: &Deck, p: Vec3) -> bool {
    let xz = p.xz();
    let Some(ceiling) = deck.ceiling_at(xz) else { return false };
    if p.y < deck.ground_y(xz) + 0.2 || p.y > ceiling - 0.15 {
        return false;
    }
    !deck
        .boxes
        .iter()
        .zip(&deck.tops)
        .any(|(r, top)| p.y < top + 0.15 && Rect::from_corners(r.min - 0.15, r.max + 0.15).contains(xz))
}

/// Whether your helmet is on (for multiplayer: the others see it).
pub static SUITED: std::sync::Mutex<bool> = std::sync::Mutex::new(true);

/// What a body is doing, as the animations need it: yours from your
/// controls, another player's from the network.
#[derive(Component, Clone, Copy, Default, PartialEq)]
pub struct Mimic {
    pub piloting: bool,
    pub rolling: bool,
    /// Off the ground: (rising, about to land).
    pub airborne: bool,
    pub rising: bool,
    pub landing: bool,
    pub crouch: f32,
    pub pitch: f32,
    pub item: crate::gear::Item,
    /// Gun up (just fired, or aiming).
    pub ready: bool,
    pub dead: bool,
    pub flashlight: bool,
    /// Swimming (then `pitch` is how the body's tilted, not the look).
    pub swim: bool,
}

impl Mimic {
    pub fn of(p: &Player, gear: &crate::gear::Gear, dead: bool) -> Self {
        let swim = p.swim > 0.5 && p.mode == Mode::Walking;
        let airborne = p.hop > p.stand + 0.05 && !swim;
        Self {
            piloting: p.mode == Mode::Piloting,
            rolling: p.roll >= 0.0,
            airborne,
            rising: p.vy > 0.8,
            landing: p.vy < -1.0 && p.hop - p.stand < 0.7,
            crouch: p.crouch,
            pitch: if swim { p.swim_tilt } else { p.pitch },
            // (Swimming, the gun's put away.)
            item: if swim { crate::gear::Item::Hands } else { gear.item },
            ready: gear.ready > 0.0 && !swim,
            dead,
            flashlight: gear.flashlight,
            swim,
        }
    }
}

/// Swimming, the body is lifted this far off your feet's place (the swim
/// animations have the waterline at the body's root) and tilted along
/// the way it's going: for you and for other players alike.
const SWIM_LIFT: f32 = 1.45;

#[allow(clippy::type_complexity)]
fn swim_pose(
    time: Res<Time>,
    models: Query<&crate::rig::RigModel>,
    parents: Query<&ChildOf>,
    players: Query<&Player>,
    mimics: Query<&Mimic>,
    mut tfs: Query<&mut Transform>,
    mut blend: Local<std::collections::HashMap<Entity, f32>>,
) {
    let dt = time.delta_secs();
    for rig in &models {
        let Ok(owner) = parents.get(rig.person).map(|c| c.parent()) else { continue };
        let (swim, tilt, ours) = if let Ok(p) = players.get(owner) {
            (p.swim * (p.mode == Mode::Walking) as u8 as f32, p.swim_tilt, true)
        } else if let Ok(m) = mimics.get(owner) {
            let b = blend.entry(owner).or_insert(0.0);
            *b += ((m.swim as u8 as f32) - *b) * (dt * 5.0).min(1.0);
            (*b, if m.swim { m.pitch } else { 0.0 }, false)
        } else {
            continue;
        };
        let Ok(mut tf) = tfs.get_mut(rig.person) else { continue };
        if ours {
            // (Your body's turn is set afresh every frame: tilt it on top.)
            if swim > 0.001 {
                tf.translation.y = SWIM_LIFT * swim;
                tf.rotation *= Quat::from_rotation_x(tilt * swim);
            }
        } else if swim > 0.001 || tf.translation.y != 0.0 {
            tf.translation.y = SWIM_LIFT * swim;
            tf.rotation = Quat::from_rotation_x(tilt * swim);
        }
    }
}

/// How hard the view is shaking (hits on the ship you're aboard); dies away.
#[derive(Resource, Default)]
pub struct Shake(pub f32);

/// The ship you're aboard taking a hit (from anyone, in any game): a jolt
/// through the frame you feel, and hear.
#[allow(clippy::type_complexity)]
fn feel_hits(
    time: Res<Time>,
    mut shake: ResMut<Shake>,
    mut sfx: ResMut<crate::audio::SfxQueue>,
    player: Single<&ChildOf, With<Player>>,
    is_ship: Query<(), With<Ship>>,
    parents: Query<&ChildOf>,
    ships: Query<(&GlobalTransform, Option<&crate::combat::Health>, Option<&crate::fleet::arms::Defence>), With<Ship>>,
    (mut last, mut quiet): (Local<Option<(Entity, f32)>>, Local<f32>),
) {
    let dt = time.delta_secs();
    shake.0 *= (-dt * 5.0).exp();
    *quiet -= dt;
    let Some(ship) = vessel_of(player.parent(), &is_ship, &parents) else {
        *last = None;
        return;
    };
    let Ok((gt, hp, def)) = ships.get(ship) else { return };
    let max = hp.map(|h| h.max).unwrap_or(100.0).max(1.0);
    let total = hp.map(|h| h.hp).unwrap_or(0.0) + def.map(|d| d.shield).unwrap_or(0.0);
    if let Some((s, before)) = *last {
        let drop = before - total;
        if s == ship && drop > 0.01 {
            // Bigger hits (for the ship's size) shake harder.
            shake.0 = (shake.0 + 0.3 + drop / (max * 0.04)).min(1.6);
            if *quiet <= 0.0 {
                sfx.play_on(crate::audio::Sfx::Hull, gt.translation(), (0.4 + drop / (max * 0.05)).min(1.5), ship);
                *quiet = 0.18;
            }
        }
    }
    *last = Some((ship, total));
}

/// The view shakes with the hits (after it's placed each frame).
fn shake_camera(time: Res<Time>, shake: Res<Shake>, controls: Res<Controls>, player: Single<&Player>, mut cam: Single<&mut Transform, With<PlayerCamera>>) {
    if shake.0 < 0.01 {
        return;
    }
    let t = time.elapsed_secs();
    let n = Vec3::new((t * 53.0).sin() + (t * 31.0).cos() * 0.5, (t * 47.0).cos() + (t * 29.0).sin() * 0.5, (t * 41.0).sin()) / 1.5;
    // (The chase camera is further out: it moves more.)
    let far = controls.external && player.mode == Mode::Piloting;
    cam.translation += n * shake.0 * if far { 0.35 } else { 0.035 };
    cam.rotation *= Quat::from_euler(EulerRot::XYZ, n.x * 0.012 * shake.0, n.y * 0.008 * shake.0, n.z * 0.02 * shake.0);
}

/// Seats other players are sitting in (deck, spot in its frame): taken.
pub static TAKEN_SEATS: std::sync::Mutex<Vec<(Entity, Vec3)>> = std::sync::Mutex::new(Vec::new());

fn animate_body(
    controls: Res<Controls>,
    gear: Res<crate::gear::Gear>,
    time: Res<Time>,
    player: Single<&Player>,
    mut body: Single<(Entity, &mut Transform, &mut Visibility), With<Body>>,
    children: Query<&Children>,
    mut joints: Query<(&crate::humanoid::Joint, &mut Transform), Without<Body>>,
    player_deck: Single<&ChildOf, With<Player>>,
    no_air: Query<(), With<crate::moon::NoAir>>,
    mut helmet: Query<&mut Visibility, (With<crate::humanoid::HelmetPart>, Without<Body>, Without<crate::humanoid::HairPart>)>,
    mut hair: Query<&mut Visibility, (With<crate::humanoid::HairPart>, Without<Body>, Without<crate::humanoid::HelmetPart>)>,
    status: Res<crate::moon::MoonStatus>,
    (keys, mut helmet_off): (Res<ButtonInput<KeyCode>>, Local<bool>),
    dressed: Query<(), (With<crate::rig::RigModel>, Without<crate::rig::Reveal>)>,
) {
    // J takes your helmet off or puts it back on (where there's air to
    // breathe); you start with it on.
    if keys.just_pressed(KeyCode::KeyJ) && !controls.scripted {
        *helmet_off = !*helmet_off;
    }
    let helmet_on = !*helmet_off && std::env::var_os("BTF_HELMET_OFF").is_none();
    let dead = status.player_dead_t > 0.0;
    // In first person the body is hidden (the held-item view has its own hands).
    let first_person = !controls.external && player.mode == Mode::Walking && !dead;
    // Helmet on where there's no air; otherwise off, showing face and hair.
    let suited = no_air.contains(player_deck.parent()) || helmet_on;
    *SUITED.lock().unwrap() = suited;
    // (Your own helmet and hair only: other players wear theirs as they say.)
    let (body_e, ..) = *body;
    for d in children.iter_descendants(body_e) {
        if let Ok(mut v) = helmet.get_mut(d) {
            v.set_if_neq(if suited && !first_person { Visibility::Inherited } else { Visibility::Hidden });
        }
        if let Ok(mut v) = hair.get_mut(d) {
            v.set_if_neq(if suited || first_person { Visibility::Hidden } else { Visibility::Inherited });
        }
    }
    use crate::humanoid::{walk_pose, Joint, Side};
    let visible = (controls.external && player.mode == Mode::Walking) || dead;
    let (body_e, ref mut btf, ref mut vis) = *body;
    // A new body (K, B, the outfitter) stays hidden until its real model is
    // dressed and posed: never flash the stand-in.
    let ready = children.iter_descendants(body_e).any(|d| dressed.contains(d));
    vis.set_if_neq(if visible && ready { Visibility::Inherited } else { Visibility::Hidden });
    if !visible {
        return;
    }
    if dead {
        // Crumple, then lie still on your back, limbs thrown out.
        let k = (status.player_dead_t / 0.7).min(1.0);
        let k = k * k;
        // The death animation does the falling; just keep facing the same way.
        btf.rotation = Quat::from_rotation_y(player.body_yaw - player.yaw);
        btf.translation.y = 0.0;
        for e in children.iter_descendants(body_e) {
            let Ok((joint, mut tf)) = joints.get_mut(e) else { continue };
            let want = match *joint {
                Joint::Shoulder(side) => Quat::from_rotation_z(side.sign() * 1.1) * Quat::from_rotation_x(-0.3),
                Joint::Elbow(_) => Quat::from_rotation_x(0.5),
                Joint::Hip(Side::Left) => Quat::from_rotation_z(-0.18) * Quat::from_rotation_x(0.1),
                Joint::Hip(Side::Right) => Quat::from_rotation_z(0.22) * Quat::from_rotation_x(0.35),
                Joint::Knee(Side::Right) => Quat::from_rotation_x(-0.7),
                Joint::Neck => Quat::from_rotation_y(0.5) * Quat::from_rotation_x(-0.2),
                _ => Quat::IDENTITY,
            };
            tf.rotation = tf.rotation.slerp(want, k);
        }
        return;
    }
    let rolling = player.roll >= 0.0;
    let spin = if rolling { player.roll * std::f32::consts::TAU } else { 0.0 };
    // The roll and crouch animations move the body; the root only turns.
    let _ = spin;
    btf.rotation = Quat::from_rotation_y(player.body_yaw - player.yaw);
    // Roll pivots around the body's middle; crouch lowers the hips.
    let tuck = if rolling { 1.0 } else { player.crouch.max((player.hop * 2.0).min(0.6)) };
    btf.translation.y = 0.0;
    let breathe = (time.elapsed_secs() * 1.6).sin();
    let armed = gear.item != crate::gear::Item::Hands;
    let two_handed = matches!(gear.item, crate::gear::Item::Carbine | crate::gear::Item::Relic);
    for e in children.iter_descendants(body_e) {
        let Ok((joint, mut tf)) = joints.get_mut(e) else { continue };
        tf.rotation = match *joint {
            // Holding something: right arm raised to aim along the look direction.
            Joint::Shoulder(Side::Right) if armed => {
                Quat::from_rotation_x(std::f32::consts::FRAC_PI_2 + player.pitch * 0.8) * Quat::from_rotation_z(-0.05)
            }
            Joint::Elbow(Side::Right) if armed => Quat::from_rotation_x(0.05),
            // Long guns: the off hand comes across to the foregrip.
            Joint::Shoulder(Side::Left) if two_handed => {
                Quat::from_rotation_x(std::f32::consts::FRAC_PI_2 * 0.85 + player.pitch * 0.8) * Quat::from_rotation_z(0.55)
            }
            Joint::Elbow(Side::Left) if two_handed => Quat::from_rotation_x(0.75),
            j => {
                let base = walk_pose(j, player.bob, player.moving * (1.0 - tuck), breathe);
                // Bend for crouching, tucking mid-jump and rolling.
                let bend = match j {
                    Joint::Hip(_) => Quat::from_rotation_x(1.3 * tuck),
                    Joint::Knee(_) => Quat::from_rotation_x(-2.0 * tuck),
                    Joint::Ankle(_) => Quat::from_rotation_x(0.6 * tuck),
                    Joint::Spine => Quat::from_rotation_x(-0.45 * tuck),
                    Joint::Shoulder(Side::Left) => Quat::from_rotation_x(0.8 * tuck),
                    _ => Quat::IDENTITY,
                };
                bend * base
            }
        };
    }
}
