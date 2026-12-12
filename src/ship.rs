//! The player's ship: a small, utilitarian light freighter with a walkable
//! interior (cockpit, corridor, crew hold, engine room) and Newtonian flight.
//!
//! Ship-local frame: -Z is forward, +Y is up, the deck is at y = 0.
//!
//! Rendering trick: the outer hull "shell" boxes live on render layer 1 and
//! are only drawn by the external chase camera. From inside you see the
//! interior walls and, through the windows, the parts of the exterior that
//! stick out (wings, nacelles, nose), which live on the default layer.

use bevy::{
    light::{NotShadowCaster, NotShadowReceiver},
    prelude::*,
};

use crate::{meshes::tiled_box, textures};

pub const DECK_H: f32 = 2.8;
const WALL_T: f32 = 0.2;

pub struct ShipPlugin;

impl Plugin for ShipPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, (init_mats, spawn_ship).chain()).add_systems(
            Update,
            (
                fold_for_docking,
                pool_docked.in_set(PoolSet).after(crate::player::PlayerSet).before(ShipSim),
                fit_jets.before(ShipSim),
                integrate_ship.in_set(ShipSim),
                far_interiors,
                shell_visibility.after(ShipSim),
                (engine_glow, doors).after(ShipSim),
                blinkers,
                pulses,
                spinners,
            ),
        );
    }
}

/// Docked ships' helms pushing what they're docked to (after every helm).
#[derive(SystemSet, Debug, Hash, PartialEq, Eq, Clone)]
pub struct PoolSet;

/// Ships docked together move as one: a docked ship's helm pushes and turns
/// whatever it's docked to (the ship at the end of the chain), as much as
/// its own thrusters and gyros can against the other's, along with anyone
/// flying that one (each pushing whichever way they push).
fn pool_docked(mut ships: Query<(Entity, &mut Ship, &Thrusters, &GlobalTransform)>, parents: Query<&ChildOf>, ports: Query<&crate::docking::DockingPort>) {
    let mut push: Vec<(Entity, Vec3, Vec3, bool)> = Vec::new();
    for (e, ship, spec, gt) in &ships {
        if !ship.docked || (ship.thrust == Vec3::ZERO && ship.rot_cmd == Vec3::ZERO) {
            continue;
        }
        // (Collar to collar only: not set down in a hangar or on a pad.)
        if !parents.get(e).ok().and_then(|p| ports.get(p.parent()).ok()).is_some_and(|p| p.entry.is_some() && !p.landing) {
            continue;
        }
        // Up the chain to a ship that isn't docked itself.
        let mut at = e;
        let mut root = None;
        for _ in 0..8 {
            let Ok(p) = parents.get(at) else { break };
            at = p.parent();
            if let Ok((r, s, ..)) = ships.get(at) {
                if !s.docked {
                    root = Some(r);
                    break;
                }
            }
        }
        let Some(root) = root else { continue };
        let Ok((_, _, rspec, rgt)) = ships.get(root) else { continue };
        let rel = rgt.rotation().inverse() * gt.rotation();
        let k = (spec.main / rspec.main.max(1e-3)).clamp(0.05, 1.0);
        let kr = (spec.ang_accel / rspec.ang_accel.max(1e-3)).clamp(0.05, 1.0);
        push.push((root, rel * ship.thrust * k, rel * ship.rot_cmd * kr, ship.dampers));
    }
    for (root, thrust, turn, dampers) in push {
        if let Ok((_, mut s, ..)) = ships.get_mut(root) {
            s.thrust = (s.thrust + thrust).clamp(Vec3::NEG_ONE, Vec3::ONE);
            s.rot_cmd = (s.rot_cmd + turn).clamp(Vec3::NEG_ONE, Vec3::ONE);
            s.dampers |= dampers;
        }
    }
}

/// The ship's physics step; input systems run before it.
#[derive(SystemSet, Debug, Hash, PartialEq, Eq, Clone)]
pub struct ShipSim;

// ---------------------------------------------------------------------------
// Components & resources
// ---------------------------------------------------------------------------

#[derive(Component)]
pub struct Ship {
    /// World-space linear velocity, m/s.
    pub vel: Vec3,
    /// Ship-local angular velocity, rad/s (x = pitch, y = yaw, z = roll).
    pub ang_vel: Vec3,
    /// Commanded local thrust, each axis in [-1, 1]. Set by the helm.
    pub thrust: Vec3,
    /// Commanded local rotation rate as a fraction of max, each axis [-1, 1].
    pub rot_cmd: Vec3,
    /// When true, thrusters bleed off velocity on any axis not being
    /// commanded, using only the thrusters that exist for that direction.
    pub dampers: bool,
    /// Auto-brake: fight all motion with whatever thrusters can help.
    pub braking: bool,
    /// Held in a docking cradle: no physics of its own.
    pub docked: bool,
}

impl Ship {
    pub fn at_rest() -> Self {
        Self {
            vel: Vec3::ZERO,
            ang_vel: Vec3::ZERO,
            thrust: Vec3::ZERO,
            rot_cmd: Vec3::ZERO,
            dampers: false,
            braking: false,
            docked: false,
        }
    }
}

/// What a hull can actually push itself with, in m/s² per direction. A zero
/// means the ship simply has no thruster facing that way: a ship with
/// `retro: 0.0` must flip around and burn its main drive to slow down.
#[derive(Component, Clone, Copy, Debug)]
pub struct Thrusters {
    /// Main drive, pushes forward (-Z).
    pub main: f32,
    /// Nose-mounted retros, push backward (+Z).
    pub retro: f32,
    /// Side RCS (±X).
    pub lateral: f32,
    /// Dorsal/ventral RCS (±Y).
    pub vertical: f32,
    /// Max turn rates (pitch, yaw, roll) in rad/s, and how quickly the gyros
    /// reach them (rad/s²). Gyros also stop the spin when the helm is idle.
    pub max_rate: Vec3,
    pub ang_accel: f32,
}

impl Thrusters {
    /// Available acceleration along a local axis (0 = x, 1 = y, 2 = z) in the
    /// given direction (sign of `dir`).
    pub fn accel(&self, axis: usize, dir: f32) -> f32 {
        match axis {
            0 => self.lateral,
            1 => self.vertical,
            _ if dir < 0.0 => self.main,
            _ => self.retro,
        }
    }
}

/// The player's light freighter: a strong main drive, weak nose retros and
/// feeble manoeuvring jets.
pub const FREIGHTER: Thrusters = Thrusters {
    main: 16.0,
    retro: 4.0,
    lateral: 2.5,
    vertical: 2.5,
    max_rate: Vec3::new(0.55, 0.45, 0.9),
    ang_accel: 0.9,
};

/// A walkable deck: the frame the player walks in, with static collision
/// (in deck-local XZ, floor at y = 0). A ship's deck is the ship entity
/// itself; a station's deck is a child entity offset inside it.
#[derive(Component, Default, Clone)]
pub struct Deck {
    pub boxes: Vec<Rect>,
    /// Height of each box in `boxes` (the camera may pass over low ones).
    pub tops: Vec<f32>,
    pub circles: Vec<(Vec2, f32)>,
    /// Areas you can stand on. Stepping off them either moves you onto
    /// another deck's floor (e.g. through a docked airlock) or is refused.
    pub floors: Vec<Rect>,
    /// Helm seats; sitting in one flies the vessel this deck belongs to.
    pub chairs: Vec<Vec3>,
    /// The other seats on a bridge or flight deck: from one you see what
    /// the helm sees (your own camera) and work the turrets, but don't fly.
    /// (Where, and which way it faces: yaw, -Z forward.)
    pub stations: Vec<(Vec3, f32)>,
    /// Ceiling height over each floor rect (parallel to `floors`).
    pub ceilings: Vec<f32>,
    /// Airlock doorways. Each blocks walking until another deck's floor is
    /// waiting on the far side (i.e. something is docked there).
    pub airlocks: Vec<AirlockSpec>,
    /// Ladders and hatches that move you to another deck (F to use).
    pub hatches: Vec<Hatch>,
    /// For decks laid on a planet: follow the terrain instead of y = 0.
    pub ground: Option<Ground>,
    /// The hull's solid parts (local AABBs), for exact ship collisions.
    pub hull_boxes: Vec<(Vec3, Vec3)>,
    /// While set, the Builder records the parts it makes into `hull_boxes`.
    pub record_hull: bool,
    /// Stairways: patches of floor that climb (see [`Ramp`]).
    pub ramps: Vec<Ramp>,
    /// Things overhead you can't jump into (a catwalk over a tall hall):
    /// where, and how high their underside is.
    pub overheads: Vec<(Rect, f32)>,
    /// Boulders and other rounded things you can climb onto: each a dome
    /// (an ellipsoid's top) over the ground, see [`Mound`].
    pub mounds: Vec<Mound>,
}

/// A rounded solid (a boulder) on the ground: an ellipsoid centred `mid`
/// over the ground at `at`, `radius` across and `half` high. Low ones you
/// can jump onto and stand on; you can't walk up its steep sides.
#[derive(Clone, Copy, Debug)]
pub struct Mound {
    pub at: Vec2,
    pub radius: f32,
    pub mid: f32,
    pub half: f32,
}

impl Mound {
    /// A rock mesh (radius about 1) placed `lift` over the ground, scaled
    /// `scale` (x and z averaged for its footprint).
    pub fn rock(at: Vec2, lift: f32, scale: Vec3) -> Self {
        Self { at, radius: (scale.x + scale.z) * 0.5, mid: lift, half: scale.y }
    }

    /// Height of its top over the ground `d` metres from its middle (0 off it).
    pub fn height_at(&self, d: f32) -> f32 {
        let k = d / self.radius;
        if k >= 1.0 {
            return 0.0;
        }
        (self.mid + self.half * (1.0 - k * k).sqrt()).max(0.0)
    }

    /// How close to its middle you can come with your feet at `feet` (0 =
    /// nowhere is too high).
    pub fn reach(&self, feet: f32) -> f32 {
        let over = feet - self.mid;
        if over >= self.half {
            return 0.0;
        }
        if over <= 0.0 {
            return self.radius;
        }
        self.radius * (1.0 - (over / self.half).powi(2)).sqrt()
    }
}

/// A flight of stairs, walked as a smooth slope: inside `rect` the floor
/// rises from `y0` at `from` to `y1` at `to`, measured along X (`along_x`)
/// or Z, and holds level past either end. The rect may run on past the
/// top, beyond the deck's own floor, so stepping off the top lands you on
/// the deck above (whose floor is there at the same height).
#[derive(Clone, Debug)]
pub struct Ramp {
    pub rect: Rect,
    pub along_x: bool,
    pub from: f32,
    pub to: f32,
    pub y0: f32,
    pub y1: f32,
}

impl Ramp {
    pub fn height(&self, p: Vec2) -> f32 {
        let u = if self.along_x { p.x } else { p.y };
        let t = ((u - self.from) / (self.to - self.from)).clamp(0.0, 1.0);
        self.y0 + (self.y1 - self.y0) * t
    }
}

/// Maps a planet-surface deck onto its world's terrain.
#[derive(Clone, Debug)]
pub struct Ground {
    /// Deck-local to planet-local, and back.
    pub to_planet: Mat4,
    pub from_planet: Mat4,
    /// Which world's terrain.
    pub world: u8,
}

impl Ground {
    pub fn new(deck_in_planet: Transform, world: u8) -> Self {
        let m = deck_in_planet.to_matrix();
        Self { to_planet: m, from_planet: m.inverse(), world }
    }

    /// The water's surface (deck-local y) over a deck-local point, on a
    /// world with water (the jungle moon: its sea, or its lake).
    pub fn sea_y(&self, xz: Vec2) -> Option<f32> {
        if self.world != 0 {
            return None;
        }
        let n = self.to_planet.transform_point3(Vec3::new(xz.x, 0.0, xz.y)).normalize_or(Vec3::Y);
        Some(self.from_planet.transform_point3(n * crate::planet::water_radius(n)).y)
    }

    /// How deep the sea is over a deck-local point (0 on land).
    pub fn water_depth(&self, xz: Vec2) -> f32 {
        self.sea_y(xz).map_or(0.0, |s| (s - self.height(xz)).max(0.0))
    }

    /// Terrain height (deck-local y) under a deck-local point.
    pub fn height(&self, xz: Vec2) -> f32 {
        let q = self.to_planet.transform_point3(Vec3::new(xz.x, 0.0, xz.y));
        let n = q.normalize_or(Vec3::Y);
        let surface = n * crate::planet::surface_radius_on(self.world, n);
        self.from_planet.transform_point3(surface).y
    }
}

#[derive(Clone, Debug)]
pub struct AirlockSpec {
    pub rect: Rect,
    /// Threshold centre (deck-local, y = 0) and the direction out of the deck.
    pub center: Vec3,
    pub outward: Vec3,
    pub open: bool,
}

#[derive(Clone, Debug)]
pub struct Hatch {
    pub pos: Vec3,
    pub label: &'static str,
    /// Deck on the other end, and where you arrive there.
    pub target: Option<Entity>,
    pub arrive: Vec3,
}

impl Deck {
    pub fn on_floor(&self, p: Vec2) -> bool {
        self.floors.iter().any(|r| r.contains(p))
    }

    /// Ceiling height at a point, if it is over the floor.
    pub fn ceiling_at(&self, p: Vec2) -> Option<f32> {
        self.floors
            .iter()
            .zip(&self.ceilings)
            .filter(|(r, _)| r.contains(p))
            .map(|(_, h)| *h)
            .reduce(f32::max)
            .map(|h| self.overheads.iter().filter(|(r, _)| r.contains(p)).fold(h, |h, (_, u)| h.min(*u)))
    }

    /// Is a deck-local point inside solid geometry (or outside the rooms)?
    pub fn solid_at(&self, p: Vec3) -> bool {
        let xz = p.xz();
        let Some(ceiling) = self.ceiling_at(xz) else { return true };
        self.blocked(p, ceiling)
    }

    /// Like [`Deck::solid_at`], but open space outside the rooms counts as
    /// empty: used for hitting the hull of a ship from outside it.
    pub fn solid_strict(&self, p: Vec3) -> bool {
        let xz = p.xz();
        let Some(ceiling) = self.ceiling_at(xz) else { return false };
        self.blocked(p, ceiling)
    }

    fn blocked(&self, p: Vec3, ceiling: f32) -> bool {
        let xz = p.xz();
        if p.y < self.ground_y(xz) || p.y > ceiling {
            return true;
        }
        // Only slender things (pillars, trunks, columns) stop shots; big
        // walk-blockers like lakes don't.
        self.boxes.iter().zip(&self.tops).any(|(r, top)| p.y < *top && r.contains(xz))
            || self.circles.iter().any(|(c, r)| *r < 3.0 && p.y < 2.6 && c.distance(xz) < *r)
            || self.mound_height(xz) > 0.0 && p.y < self.ground_y(xz) + self.mound_height(xz)
    }

    /// Height over the ground of the boulders' tops at a point (0 if none).
    pub fn mound_height(&self, xz: Vec2) -> f32 {
        self.mounds.iter().map(|m| m.height_at(m.at.distance(xz))).fold(0.0, f32::max)
    }

    /// Floor height at a deck-local point: 0, or the terrain for decks laid
    /// on a planet surface.
    pub fn ground_y(&self, xz: Vec2) -> f32 {
        match &self.ground {
            None => self.ramps.iter().find(|r| r.rect.contains(xz)).map_or(0.0, |r| r.height(xz)),
            Some(g) => g.height(xz),
        }
    }
}

/// Size class, which decides which docking ports fit.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub enum HullClass {
    Freighter,
    Fighter,
}

/// A ship's own airlock, for lining up with docking ports (ship-local).
#[derive(Component, Clone, Copy)]
pub struct Airlock {
    pub center: Vec3,
    pub outward: Vec3,
}

/// Everything a craft is made of, wings and guns included (local box): how
/// far a docking collar must reach out to clear it.
#[derive(Component, Clone, Copy)]
pub struct Span(pub Vec3, pub Vec3);

/// Name and chase-camera placement for anything flyable.
#[derive(Component)]
pub struct Vessel {
    pub name: &'static str,
    /// Chase camera offset relative to the helm seat.
    pub chase: Vec3,
    /// Local bounding box (dust is kept out of it).
    pub bounds: (Vec3, Vec3),
}

/// Outer hull plating of a vessel. Hidden while your camera is inside (or
/// right up against) that vessel, so you see its interior instead.
#[derive(Component)]
pub struct Shell(pub Entity);

/// Marks the player's own ship.
#[derive(Component)]
pub struct PlayerShip;

/// Which ways a ship's nozzles can push it (+X, -X, +Y, -Y, +Z, -Z, ship
/// space): thrust works only where there's a nozzle to give it. Built up
/// from its `EngineGlow`s as they appear; a ship without one is unlimited.
#[derive(Component, Default, Clone, Copy)]
pub struct Jets(pub [bool; 6]);

impl Jets {
    pub fn slot(axis: usize, dir: f32) -> usize {
        axis * 2 + (dir < 0.0) as usize
    }
}

/// A direction's main axis (0 x, 1 y, 2 z) and its sign.
pub fn axis_of(v: Vec3) -> (usize, f32) {
    let a = v.abs();
    let i = if a.x >= a.y && a.x >= a.z { 0 } else if a.y >= a.z { 1 } else { 2 };
    (i, v[i].signum())
}

/// What a ship can push along `axis` in direction `dir`: its thrusters'
/// strength that way, if it has nozzles that way.
pub fn push_of(spec: &Thrusters, jets: Option<&Jets>, axis: usize, dir: f32) -> f32 {
    let open = jets.is_none_or(|j| j.0[Jets::slot(axis, dir)]);
    if open { spec.accel(axis, dir) } else { 0.0 }
}

/// Each new nozzle opens its direction on its ship.
fn fit_jets(mut commands: Commands, glows: Query<(&EngineGlow, &ChildOf), Added<EngineGlow>>, mut ships: Query<Option<&mut Jets>, With<Ship>>) {
    let mut found: std::collections::HashMap<Entity, [bool; 6]> = std::collections::HashMap::new();
    for (g, parent) in &glows {
        let ship = parent.parent();
        if !ships.contains(ship) {
            continue;
        }
        let (i, d) = axis_of(g.axis);
        found.entry(ship).or_default()[Jets::slot(i, d)] = true;
    }
    for (ship, dirs) in found {
        match ships.get_mut(ship) {
            Ok(Some(mut j)) => {
                for k in 0..6 {
                    j.0[k] |= dirs[k];
                }
            }
            Ok(None) => {
                commands.entity(ship).insert(Jets(dirs));
            }
            Err(_) => {}
        }
    }
}

/// A small manoeuvring nozzle at `at`, blowing out along `out` (so it
/// pushes the ship the other way), lit only while it fires.
pub(crate) fn rcs_nozzle(b: &mut Builder, materials: &mut Assets<StandardMaterial>, at: Vec3, out: Vec3, r: f32) {
    let mat = materials.add(StandardMaterial { base_color: Color::BLACK, ..default() });
    let e = b.mesh(Circle::new(r), &mat, Transform::from_translation(at).with_rotation(Quat::from_rotation_arc(Vec3::Z, out)));
    b.c.entity(e).insert((NotShadowCaster, EngineGlow { material: mat, color: LinearRgba::rgb(3.0, 4.5, 9.0), axis: -out, idle: 0.0 }));
}

#[derive(Component)]
pub struct EngineGlow {
    pub material: Handle<StandardMaterial>,
    pub color: LinearRgba,
    /// Which thrust axis lights this engine, and in which direction.
    pub axis: Vec3,
    pub idle: f32,
}

#[derive(Component)]
pub struct Door {
    pub closed: Vec3,
    pub open_offset: Vec3,
    pub t: f32,
    /// Index into the deck's airlocks: such doors only cycle when open.
    pub airlock: Option<usize>,
    /// A docking collar's outer door: open whenever its airlock is mated
    /// to another ship (nobody needs to be standing at it).
    pub outer: bool,
}

/// A telescoping docking collar's sleeve (see `Builder::collar_scope`):
/// `t` 1 is run out to the face, 0 drawn in by `out`.
#[derive(Component)]
pub struct Telescope {
    pub airlock: usize,
    pub out: Vec3,
    pub face: Vec3,
    pub rect: Rect,
    /// The sleeve's parts and where each sits run out (filled in on the
    /// first frame).
    pub parts: Vec<(Entity, Vec3)>,
    pub doors: Vec<(Entity, Vec3)>,
    pub t: f32,
    pub seeded: bool,
    /// Its gangway floor (in the deck's floors), from where it starts.
    pub floor: usize,
    pub start: Vec3,
    /// Run out further than its sleeve (to reach a big ship clear of its
    /// own hull): how much further, and the stretch of tube that fills in
    /// behind the sleeve (each part's centre line at the tube's end, and
    /// whether it lengthens along x).
    pub extra: f32,
    pub stretch: Vec<(Entity, Vec3, bool)>,
    /// Where the fixed tube ends (along the way out).
    pub fixed_end: f32,
    /// Still running out or in (airlocks near it stay shut till it's done).
    pub moving: bool,
}

#[derive(Component)]
pub struct Blinker {
    pub period: f32,
    pub phase: f32,
    pub duty: f32,
}

#[derive(Component)]
pub struct Pulse {
    pub material: Handle<StandardMaterial>,
    pub color: LinearRgba,
    pub speed: f32,
    pub min: f32,
    pub max: f32,
}

#[derive(Component)]
pub struct Spin(pub Vec3);

// ---------------------------------------------------------------------------
// Materials
// ---------------------------------------------------------------------------

#[derive(Resource, Clone)]
pub struct Mats {
    pub panel_albedo: Handle<Image>,
    pub panel_normal: Handle<Image>,
    pub wall: Handle<StandardMaterial>,
    pub wall_dark: Handle<StandardMaterial>,
    pub floor: Handle<StandardMaterial>,
    pub ceiling: Handle<StandardMaterial>,
    pub hull: Handle<StandardMaterial>,
    pub hull_dark: Handle<StandardMaterial>,
    pub trim: Handle<StandardMaterial>,
    pub glass: Handle<StandardMaterial>,
    pub crate_mat: Handle<StandardMaterial>,
    pub fabric: Handle<StandardMaterial>,
    pub light_strip: Handle<StandardMaterial>,
    pub amber_screen: Handle<StandardMaterial>,
    pub green_screen: Handle<StandardMaterial>,
    pub indicator: Handle<StandardMaterial>,
    pub red_light: Handle<StandardMaterial>,
    pub green_light: Handle<StandardMaterial>,
    pub window_glow: Handle<StandardMaterial>,
    pub hazard: Handle<StandardMaterial>,
    /// Door leaves: brushed metal panels.
    pub door_metal: Handle<StandardMaterial>,
    pub airlock_metal: Handle<StandardMaterial>,
    /// Sci-fi cargo crates (Crates of the Future, GPL 2+), several designs.
    pub crates: Vec<Handle<StandardMaterial>>,
    /// Hull plating from the SciFi Corridor kit: (base colour, normal) per
    /// set: panel, steel.
    pub kit: Vec<(Handle<Image>, Handle<Image>)>,
}

fn init_mats(mut commands: Commands, assets: Res<AssetServer>, mut materials: ResMut<Assets<StandardMaterial>>, mut images: ResMut<Assets<Image>>) {
    let mut mats = make_mats(&mut materials, &mut images);
    {
        let rep = |s: &mut bevy::image::ImageLoaderSettings| {
            s.sampler = bevy::image::ImageSampler::Descriptor(bevy::image::ImageSamplerDescriptor { address_mode_u: bevy::image::ImageAddressMode::Repeat, address_mode_v: bevy::image::ImageAddressMode::Repeat, ..bevy::image::ImageSamplerDescriptor::linear() });
        };
        let lin = |s: &mut bevy::image::ImageLoaderSettings| {
            s.is_srgb = false;
            s.sampler = bevy::image::ImageSampler::Descriptor(bevy::image::ImageSamplerDescriptor { address_mode_u: bevy::image::ImageAddressMode::Repeat, address_mode_v: bevy::image::ImageAddressMode::Repeat, ..bevy::image::ImageSamplerDescriptor::linear() });
        };
        for set in ["tile_panel_grey", "tile_steel", "tile_panel_white"] {
            mats.kit.push((assets.load_with_settings(format!("models/corridor/textures/{set}_BaseColor.jpg"), rep), assets.load_with_settings(format!("models/corridor/textures/{set}_Normal.jpg"), lin)));
        }
        // Every hull built from the shared materials (station, gate, your
        // ships) is plated with the kit's panels too.
        for (h, set) in [(mats.hull.clone(), 2usize), (mats.hull_dark.clone(), 1)] {
            if let Some(m) = materials.get_mut(&h) {
                m.base_color_texture = Some(mats.kit[set].0.clone());
                m.normal_map_texture = Some(mats.kit[set].1.clone());
            }
        }
    }
    mats.crates = "abcdefghij"
        .chars()
        .map(|c| {
            let normal = assets.load_with_settings(format!("models/crates/ab_crate_{c}_nm.png"), |s: &mut bevy::image::ImageLoaderSettings| s.is_srgb = false);
            materials.add(StandardMaterial {
                base_color_texture: Some(assets.load(format!("models/crates/ab_crate_{c}.png"))),
                normal_map_texture: Some(normal),
                perceptual_roughness: 0.55,
                metallic: 0.3,
                ..default()
            })
        })
        .collect();
    commands.insert_resource(mats);
}

fn make_mats(materials: &mut Assets<StandardMaterial>, images: &mut Assets<Image>) -> Mats {
    let panel = textures::panel_textures(7);
    let panel_a = images.add(panel.albedo);
    let panel_n = images.add(panel.normal);
    let deck = textures::deck_textures(3);
    let deck_a = images.add(deck.albedo);
    let deck_n = images.add(deck.normal);
    let display_a = images.add(textures::display_texture(5));
    let display_b = images.add(textures::display_texture(11));

    let textured = |color: Color, metal: f32, rough: f32, a: &Handle<Image>, n: &Handle<Image>| {
        StandardMaterial {
            base_color: color,
            base_color_texture: Some(a.clone()),
            normal_map_texture: Some(n.clone()),
            metallic: metal,
            perceptual_roughness: rough,
            ..default()
        }
    };
    let emissive = |c: LinearRgba| StandardMaterial {
        base_color: Color::BLACK,
        emissive: c,
        ..default()
    };

    Mats {
        panel_albedo: panel_a.clone(),
        panel_normal: panel_n.clone(),
        wall: materials.add(textured(Color::srgb(0.62, 0.62, 0.6), 0.35, 0.55, &panel_a, &panel_n)),
        wall_dark: materials.add(textured(Color::srgb(0.3, 0.31, 0.32), 0.4, 0.5, &panel_a, &panel_n)),
        floor: materials.add(textured(Color::srgb(0.7, 0.68, 0.65), 0.6, 0.45, &deck_a, &deck_n)),
        ceiling: materials.add(textured(Color::srgb(0.32, 0.32, 0.33), 0.3, 0.7, &panel_a, &panel_n)),
        hull: materials.add(textured(Color::srgb(0.6, 0.58, 0.54), 0.3, 0.6, &panel_a, &panel_n)),
        hull_dark: materials.add(textured(Color::srgb(0.22, 0.22, 0.24), 0.5, 0.45, &panel_a, &panel_n)),
        trim: materials.add(StandardMaterial {
            base_color: Color::srgb(0.12, 0.12, 0.13),
            metallic: 0.7,
            perceptual_roughness: 0.4,
            ..default()
        }),
        glass: materials.add(StandardMaterial {
            base_color: Color::srgba(0.02, 0.03, 0.04, 0.12),
            alpha_mode: AlphaMode::Blend,
            perceptual_roughness: 0.1,
            reflectance: 0.15,
            double_sided: true,
            cull_mode: None,
            ..default()
        }),
        crate_mat: materials.add(textured(Color::srgb(0.38, 0.4, 0.3), 0.2, 0.7, &panel_a, &panel_n)),
        fabric: materials.add(StandardMaterial {
            base_color: Color::srgb(0.32, 0.24, 0.18),
            perceptual_roughness: 0.85,
            ..default()
        }),
        light_strip: materials.add(emissive(LinearRgba::rgb(4.0, 2.9, 1.7))),
        amber_screen: materials.add(StandardMaterial {
            emissive_texture: Some(display_a.clone()),
            ..emissive(LinearRgba::rgb(3.0, 1.3, 0.2))
        }),
        green_screen: materials.add(StandardMaterial {
            emissive_texture: Some(display_b.clone()),
            ..emissive(LinearRgba::rgb(0.4, 2.6, 0.9))
        }),
        indicator: materials.add(emissive(LinearRgba::rgb(4.0, 1.9, 0.3))),
        red_light: materials.add(emissive(LinearRgba::rgb(14.0, 0.6, 0.3))),
        green_light: materials.add(emissive(LinearRgba::rgb(0.3, 12.0, 1.0))),
        window_glow: materials.add(emissive(LinearRgba::rgb(2.2, 1.4, 0.6))),
        hazard: materials.add(StandardMaterial {
            base_color: Color::srgb(0.7, 0.5, 0.1),
            perceptual_roughness: 0.6,
            ..default()
        }),
        door_metal: materials.add(textured(Color::srgb(0.46, 0.48, 0.5), 0.85, 0.32, &panel_a, &panel_n)),
        airlock_metal: materials.add(textured(Color::srgb(0.36, 0.38, 0.41), 0.9, 0.38, &panel_a, &panel_n)),
        crates: Vec::new(),
        kit: Vec::new(),
    }
}

// ---------------------------------------------------------------------------
// Builder
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
pub(crate) struct Opening {
    a: f32,
    b: f32,
    y0: f32,
    y1: f32,
    kind: OpeningKind,
    /// For airlocks: which side of the wall is outside (+1 or -1 along the
    /// wall's through-axis).
    out: f32,
}

#[derive(Clone, Copy, PartialEq)]
enum OpeningKind {
    Window,
    Door,
    Airlock,
    /// A bare opening, no door.
    Arch,
}

pub fn window(a: f32, b: f32, y0: f32, y1: f32) -> Opening {
    Opening { a, b, y0, y1, kind: OpeningKind::Window, out: 0.0 }
}

pub fn door(a: f32, b: f32) -> Opening {
    Opening { a, b, y0: 0.0, y1: 2.2, kind: OpeningKind::Door, out: 0.0 }
}

pub fn airlock(a: f32, b: f32, out: f32) -> Opening {
    Opening { a, b, y0: 0.0, y1: 2.2, kind: OpeningKind::Airlock, out }
}

pub(crate) fn arch(a: f32, b: f32, height: f32) -> Opening {
    Opening { a, b, y0: 0.0, y1: height, kind: OpeningKind::Arch, out: 0.0 }
}

/// A bare opening from `y0` up to `y1` (a doorway onto an upper gallery).
pub(crate) fn arch_at(a: f32, b: f32, y0: f32, y1: f32) -> Opening {
    Opening { a, b, y0, y1, kind: OpeningKind::Arch, out: 0.0 }
}

/// A sliding door `height` tall.
#[allow(dead_code)] // (kept for deck layouts; nothing uses it yet)
pub(crate) fn door_h(a: f32, b: f32, height: f32) -> Opening {
    Opening { a, b, y0: 0.0, y1: height, kind: OpeningKind::Door, out: 0.0 }
}

/// Surface materials a [`Builder`] uses for rooms and walls.
#[derive(Clone)]
pub(crate) struct Style {
    pub wall: Handle<StandardMaterial>,
    pub floor: Handle<StandardMaterial>,
    pub ceiling: Handle<StandardMaterial>,
    pub trim: Handle<StandardMaterial>,
    /// Texture repeat for walls, metres.
    pub tile: f32,
}

impl Style {
    pub fn from(m: &Mats) -> Self {
        Self { wall: m.wall.clone(), floor: m.floor.clone(), ceiling: m.ceiling.clone(), trim: m.trim.clone(), tile: 3.0 }
    }
}

/// A piece of a ship's outer hull (seen from outside, never culled with the
/// interior).
#[derive(Component)]
pub struct HullPart;

/// Spawns deck geometry as children of `parent`, collecting walk collision
/// into `deck`. Coordinates are deck-local.
pub(crate) struct Builder<'a, 'w, 's> {
    pub c: &'a mut Commands<'w, 's>,
    pub meshes: &'a mut Assets<Mesh>,
    pub parent: Entity,
    pub deck: Deck,
    /// Ceiling height for rooms and walls built next.
    pub height: f32,
    pub style: Style,
}

#[allow(dead_code)]
impl Builder<'_, '_, '_> {
    pub(crate) fn spawn(&mut self, bundle: impl Bundle) -> Entity {
        self.c.spawn((bundle, ChildOf(self.parent))).id()
    }

    /// Axis-aligned box from min/max corners in ship space.
    pub(crate) fn boxed(&mut self, min: Vec3, max: Vec3, mat: &Handle<StandardMaterial>, tile: f32) -> Entity {
        self.record(min.min(max), min.max(max));
        let size = (max - min).abs();
        let center = (min + max) * 0.5;
        let mesh = self.meshes.add(tiled_box(size, center, tile));
        let e = self.spawn((Mesh3d(mesh), MeshMaterial3d(mat.clone()), Transform::from_translation(center)));
        if self.deck.record_hull {
            self.c.entity(e).insert(HullPart);
        }
        e
    }

    /// Fills a box with stacked cargo crates (about a metre each), each with
    /// one of the crate designs. `solid` makes the stack block walking.
    pub(crate) fn crates(&mut self, min: Vec3, max: Vec3, m: &Mats, solid: bool) {
        if solid {
            self.collide(min, max);
        }
        let size = (max - min).abs();
        let lo = min.min(max);
        let n = (size / Vec3::new(1.1, 1.0, 1.1)).round().max(Vec3::ONE);
        let cell = size / n;
        for ix in 0..n.x as i32 {
            for iy in 0..n.y as i32 {
                for iz in 0..n.z as i32 {
                    let c = lo + cell * (Vec3::new(ix as f32, iy as f32, iz as f32) + 0.5);
                    let h = crate::textures::hash3((c.x * 7.0) as i32, (c.y * 7.0) as i32, (c.z * 7.0) as i32, 61);
                    let mat = if m.crates.is_empty() { m.crate_mat.clone() } else { m.crates[(h * m.crates.len() as f32) as usize % m.crates.len()].clone() };
                    let mesh = self.meshes.add(Cuboid::from_size(cell * 0.96));
                    self.spawn((Mesh3d(mesh), MeshMaterial3d(mat), Transform::from_translation(c).with_rotation(Quat::from_rotation_y((h - 0.5) * 0.12))));
                }
            }
        }
    }

    /// A box that also blocks walking.
    pub(crate) fn solid(&mut self, min: Vec3, max: Vec3, mat: &Handle<StandardMaterial>, tile: f32) -> Entity {
        self.collide(min, max);
        self.boxed(min, max, mat, tile)
    }

    pub(crate) fn collide(&mut self, min: Vec3, max: Vec3) {
        self.deck
            .boxes
            .push(Rect::from_corners(Vec2::new(min.x, min.z), Vec2::new(max.x, max.z)));
        self.deck.tops.push(min.y.max(max.y));
    }

    /// Exterior hull plate, hidden while you're inside this vessel.
    pub(crate) fn shell(&mut self, min: Vec3, max: Vec3, mat: &Handle<StandardMaterial>) {
        let e = self.boxed(min, max, mat, 4.0);
        self.c
            .entity(e)
            .insert((Shell(self.parent), NotShadowCaster));
    }

    pub(crate) fn mesh_handle(&mut self, mesh: Handle<Mesh>, mat: &Handle<StandardMaterial>, t: Transform) -> Entity {
        self.spawn((Mesh3d(mesh), MeshMaterial3d(mat.clone()), t))
    }

    /// Notes a solid hull part (while recording), ignoring small clutter.
    pub(crate) fn record(&mut self, min: Vec3, max: Vec3) {
        if self.deck.record_hull && (max - min).max_element() >= 1.2 {
            self.deck.hull_boxes.push((min, max));
        }
    }

    pub(crate) fn mesh(&mut self, mesh: impl Into<Mesh>, mat: &Handle<StandardMaterial>, t: Transform) -> Entity {
        let mesh: Mesh = mesh.into();
        if self.deck.record_hull {
            use bevy::camera::primitives::MeshAabb;
            if let Some(a) = mesh.compute_aabb() {
                let (c, h) = (Vec3::from(a.center), Vec3::from(a.half_extents));
                let mut lo = Vec3::splat(f32::MAX);
                let mut hi = Vec3::splat(f32::MIN);
                for k in 0..8 {
                    let corner = c + h * Vec3::new(if k & 1 == 0 { -1.0 } else { 1.0 }, if k & 2 == 0 { -1.0 } else { 1.0 }, if k & 4 == 0 { -1.0 } else { 1.0 });
                    let w = t.transform_point(corner);
                    lo = lo.min(w);
                    hi = hi.max(w);
                }
                self.record(lo, hi);
            }
        }
        let mesh = self.meshes.add(mesh);
        let e = self.spawn((Mesh3d(mesh), MeshMaterial3d(mat.clone()), t));
        if self.deck.record_hull {
            self.c.entity(e).insert(HullPart);
        }
        e
    }

    /// Builds a wall along a line, cutting doors and windows out of it.
    /// `map(u, y, w)` maps along-wall, height and through-wall coordinates to
    /// ship space.
    pub(crate) fn wall(
        &mut self,
        u0: f32,
        u1: f32,
        openings: &[Opening],
        mats: &Mats,
        map: impl Fn(f32, f32, f32) -> Vec3,
    ) {
        let h = WALL_T * 0.5;
        let top = self.height;
        let wall_mat = self.style.wall.clone();
        let trim = self.style.trim.clone();
        let tile = self.style.tile;
        let bx = |u_a: f32, u_b: f32, y_a: f32, y_b: f32, w: f32| {
            let p = map(u_a, y_a, -w);
            let q = map(u_b, y_b, w);
            (p.min(q), p.max(q))
        };
        let mut cursor = u0 - h;
        let mut ops = openings.to_vec();
        ops.sort_by(|a, b| a.a.total_cmp(&b.a));
        for o in ops {
            let y1 = o.y1.min(top - 0.05);
            if o.a > cursor {
                let (mn, mx) = bx(cursor, o.a, 0.0, top, h);
                self.solid(mn, mx, &wall_mat, tile);
            }
            if o.y0 > 0.0 {
                let (mn, mx) = bx(o.a, o.b, 0.0, o.y0, h);
                self.solid(mn, mx, &wall_mat, tile);
            }
            if y1 < top {
                let (mn, mx) = bx(o.a, o.b, y1, top, h);
                self.boxed(mn, mx, &wall_mat, tile);
            }
            if o.kind == OpeningKind::Arch {
                cursor = o.b;
                continue;
            }
            let o = Opening { y1, ..o };
            // Heavy frame around the opening, proud of the wall on both sides.
            let f = 0.07;
            let d = h + 0.05;
            for (ua, ub, ya, yb) in [
                (o.a - f, o.a, o.y0, o.y1),
                (o.b, o.b + f, o.y0, o.y1),
                (o.a - f, o.b + f, o.y1, o.y1 + f),
            ] {
                let (mn, mx) = bx(ua, ub, ya, yb, d);
                self.boxed(mn, mx, &trim, 1.0);
            }
            match o.kind {
                OpeningKind::Window => {
                    let (mn, mx) = bx(o.a - f, o.b + f, o.y0 - f, o.y0, d);
                    self.boxed(mn, mx, &mats.trim, 1.0);
                    let (mn, mx) = bx(o.a, o.b, o.y0, o.y1, 0.01);
                    let g = self.boxed(mn, mx, &mats.glass, 1.0);
                    self.c.entity(g).insert((NotShadowCaster, NotShadowReceiver));
                }
                OpeningKind::Arch => {}
                OpeningKind::Door | OpeningKind::Airlock => {
                    let is_airlock = o.kind == OpeningKind::Airlock;
                    let mut airlock_idx = None;
                    if is_airlock {
                        let (mn, mx) = bx(o.a, o.b, 0.0, 1.0, h);
                        let center = map((o.a + o.b) * 0.5, 0.0, 0.0);
                        let outward = (map(0.0, 0.0, o.out) - map(0.0, 0.0, 0.0)).normalize();
                        airlock_idx = Some(self.deck.airlocks.len());
                        self.deck.airlocks.push(AirlockSpec {
                            rect: Rect::from_corners(Vec2::new(mn.x, mn.z), Vec2::new(mx.x, mx.z)),
                            center,
                            outward,
                            open: false,
                        });
                    }
                    // Two sliding leaves that retract into the wall.
                    let half = (o.b - o.a) * 0.5;
                    for (start, dir) in [(o.a, -1.0), (o.a + half, 1.0)] {
                        let (mn, mx) = bx(start, start + half, 0.0, o.y1, 0.05);
                        let mat = if is_airlock { &mats.airlock_metal } else { &mats.door_metal };
                        let e = self.boxed(mn, mx, mat, 1.5);
                        let closed = (mn + mx) * 0.5;
                        let open_offset = map(dir * half, 0.0, 0.0) - map(0.0, 0.0, 0.0);
                        self.c
                            .entity(e)
                            .insert(Door { closed, open_offset, t: 0.0, airlock: airlock_idx, outer: false });
                    }
                    // Hazard stripe on the threshold.
                    let (mn, mx) = bx(o.a, o.b, 0.0, 0.01, h + 0.1);
                    self.boxed(mn, mx, &mats.hazard, 1.0);
                }
            }
            cursor = o.b;
        }
        if u1 + h > cursor {
            let (mn, mx) = bx(cursor, u1 + h, 0.0, top, h);
            self.solid(mn, mx, &wall_mat, tile);
        }
    }

    /// Wall running along X at a fixed Z.
    pub(crate) fn wall_x(&mut self, z: f32, x0: f32, x1: f32, openings: &[Opening], mats: &Mats) {
        self.wall(x0, x1, openings, mats, |u, y, w| Vec3::new(u, y, z + w));
    }

    /// Wall running along Z at a fixed X.
    pub(crate) fn wall_z(&mut self, x: f32, z0: f32, z1: f32, openings: &[Opening], mats: &Mats) {
        self.wall(z0, z1, openings, mats, |u, y, w| Vec3::new(x + w, y, u));
    }

    /// A docking collar on the airlock `idx` (the last one built, usually):
    /// a short pressure tube from the inner door out through the hull,
    /// `length` long, with a walkable gangway inside, ending in a docking
    /// ring and an outer door. Ships dock collar face to collar face (the
    /// airlock's centre moves out to the face), and both its doors open
    /// only while it's mated to another ship.
    pub(crate) fn collar(&mut self, idx: usize, length: f32, mats: &Mats) -> Vec3 {
        let Some(a) = self.deck.airlocks.get(idx).cloned() else { return Vec3::ZERO };
        let o = Vec3::new(a.outward.x, 0.0, a.outward.z).normalize_or(Vec3::X);
        let side = Vec3::Y.cross(o);
        let c = Vec3::new(a.center.x, 0.0, a.center.z);
        let face = c + o * length;
        let half_w = 0.7;
        let top = 2.4;
        // Axis-aligned box from points along / across the tube.
        let span = |b: &mut Self, u0: f32, u1: f32, s0: f32, s1: f32, y0: f32, y1: f32, mat: &Handle<StandardMaterial>| {
            let p = [c + o * u0 + side * s0, c + o * u1 + side * s1];
            let lo = Vec3::new(p[0].x.min(p[1].x), y0, p[0].z.min(p[1].z));
            let hi = Vec3::new(p[0].x.max(p[1].x), y1, p[0].z.max(p[1].z));
            b.boxed(lo, hi, mat, 1.0)
        };
        // Its gangway floor (walkable), and the tube round it.
        let p0 = c + side * -half_w;
        let p1 = face + side * half_w;
        self.deck.floors.push(Rect::from_corners(Vec2::new(p0.x, p0.z), Vec2::new(p1.x, p1.z)));
        self.deck.ceilings.push(top);
        span(self, 0.0, length, -half_w, half_w, -0.12, 0.0, &mats.floor);
        span(self, 0.0, length, -half_w - 0.15, half_w + 0.15, top, top + 0.15, &mats.wall_dark);
        for sgn in [-1.0f32, 1.0] {
            span(self, 0.0, length, sgn * half_w, sgn * (half_w + 0.15), -0.12, top, &mats.wall_dark);
        }
        // The docking ring round the face: a heavy frame, amber marker lights.
        span(self, length - 0.25, length, -half_w - 0.45, half_w + 0.45, top, top + 0.4, &mats.trim);
        span(self, length - 0.25, length, -half_w - 0.45, half_w + 0.45, -0.5, -0.12, &mats.trim);
        for sgn in [-1.0f32, 1.0] {
            span(self, length - 0.25, length, sgn * half_w, sgn * (half_w + 0.45), -0.5, top + 0.4, &mats.trim);
            let e = span(self, length - 0.05, length, sgn * (half_w + 0.1), sgn * (half_w + 0.18), 0.2, 2.0, &mats.indicator);
            self.c.entity(e).insert(NotShadowCaster);
        }
        // The outer door: two leaves sliding apart into the ring.
        for sgn in [-1.0f32, 1.0] {
            let e = span(self, length - 0.18, length - 0.08, 0.0, sgn * half_w, 0.0, top - 0.02, &mats.airlock_metal);
            let closed = face - o * 0.13 + side * sgn * half_w * 0.5 + Vec3::Y * (top - 0.02) * 0.5;
            self.c.entity(e).insert(Door { closed, open_offset: side * sgn * (half_w - 0.05), t: 0.0, airlock: Some(idx), outer: true });
        }
        // The lock now meets other ships at the face.
        let rect_a = face - o * 0.3 + side * -half_w;
        let rect_b = face + side * half_w;
        if let Some(spec) = self.deck.airlocks.get_mut(idx) {
            spec.center = face;
            spec.rect = Rect::from_corners(Vec2::new(rect_a.x, rect_a.z), Vec2::new(rect_b.x, rect_b.z));
        }
        face
    }

    /// A docking collar that telescopes: a fixed tube out of the wall, and
    /// over it a sleeve carrying the docking ring and the outer door, which
    /// slides out to meet a ship coming in and draws back in when nothing
    /// is docking (see `Telescope`). Short collars are built fixed.
    pub(crate) fn collar_scope(&mut self, idx: usize, length: f32, mats: &Mats) -> Vec3 {
        let travel = (length * 0.6).min(2.6);
        if travel < 0.9 {
            return self.collar(idx, length, mats);
        }
        let Some(a) = self.deck.airlocks.get(idx).cloned() else { return Vec3::ZERO };
        let o = Vec3::new(a.outward.x, 0.0, a.outward.z).normalize_or(Vec3::X);
        let side = Vec3::Y.cross(o);
        let c = Vec3::new(a.center.x, 0.0, a.center.z);
        let face = c + o * length;
        let half_w = 0.7;
        let top = 2.4;
        let span = |b: &mut Self, u0: f32, u1: f32, s0: f32, s1: f32, y0: f32, y1: f32, mat: &Handle<StandardMaterial>| {
            let p = [c + o * u0 + side * s0, c + o * u1 + side * s1];
            let lo = Vec3::new(p[0].x.min(p[1].x), y0, p[0].z.min(p[1].z));
            let hi = Vec3::new(p[0].x.max(p[1].x), y1, p[0].z.max(p[1].z));
            b.boxed(lo, hi, mat, 1.0)
        };
        // The whole gangway is walkable; the outer door seals wherever the
        // sleeve has got to.
        let p0 = c + side * -half_w;
        let p1 = face + side * half_w;
        let floor = self.deck.floors.len();
        self.deck.floors.push(Rect::from_corners(Vec2::new(p0.x, p0.z), Vec2::new(p1.x, p1.z)));
        self.deck.ceilings.push(top);
        // The fixed tube.
        let fixed = length - travel + 0.3;
        span(self, 0.0, fixed, -half_w, half_w, -0.12, 0.0, &mats.floor);
        span(self, 0.0, fixed, -half_w - 0.15, half_w + 0.15, top, top + 0.15, &mats.wall_dark);
        for sgn in [-1.0f32, 1.0] {
            span(self, 0.0, fixed, sgn * half_w, sgn * (half_w + 0.15), -0.12, top, &mats.wall_dark);
        }
        // The sleeve: a size bigger, so it slides over the tube.
        let s0 = length - travel;
        let mut parts = Vec::new();
        let mut doors = Vec::new();
        let keep = |e: Entity, _: &mut Self, parts: &mut Vec<(Entity, Vec3)>| parts.push((e, Vec3::NAN));
        let e = span(self, s0, length, -half_w, half_w, -0.12, 0.012, &mats.floor);
        keep(e, self, &mut parts);
        let e = span(self, s0, length, -half_w - 0.3, half_w + 0.3, top + 0.15, top + 0.3, &mats.trim);
        keep(e, self, &mut parts);
        for sgn in [-1.0f32, 1.0] {
            let e = span(self, s0, length, sgn * (half_w + 0.15), sgn * (half_w + 0.3), -0.12, top + 0.3, &mats.trim);
            keep(e, self, &mut parts);
        }
        // The ring round its face, and its marker lights.
        for (u0, s0_, s1_, y0, y1) in [(length - 0.25, -half_w - 0.45, half_w + 0.45, top, top + 0.4), (length - 0.25, -half_w - 0.45, half_w + 0.45, -0.5, -0.12)] {
            let e = span(self, u0, length, s0_, s1_, y0, y1, &mats.trim);
            keep(e, self, &mut parts);
        }
        for sgn in [-1.0f32, 1.0] {
            let e = span(self, length - 0.25, length, sgn * half_w, sgn * (half_w + 0.45), -0.5, top + 0.4, &mats.trim);
            keep(e, self, &mut parts);
            let e = span(self, length - 0.05, length, sgn * (half_w + 0.1), sgn * (half_w + 0.18), 0.2, 2.0, &mats.indicator);
            self.c.entity(e).insert(NotShadowCaster);
            keep(e, self, &mut parts);
        }
        for sgn in [-1.0f32, 1.0] {
            let e = span(self, length - 0.18, length - 0.08, 0.0, sgn * half_w, 0.0, top - 0.02, &mats.airlock_metal);
            let closed = face - o * 0.13 + side * sgn * half_w * 0.5 + Vec3::Y * (top - 0.02) * 0.5;
            self.c.entity(e).insert(Door { closed, open_offset: side * sgn * (half_w - 0.05), t: 0.0, airlock: Some(idx), outer: true });
            doors.push((e, closed));
        }
        let rect_a = face - o * 0.3 + side * -half_w;
        let rect_b = face + side * half_w;
        let rect = Rect::from_corners(Vec2::new(rect_a.x, rect_a.z), Vec2::new(rect_b.x, rect_b.z));
        if let Some(spec) = self.deck.airlocks.get_mut(idx) {
            spec.center = face;
            spec.rect = rect;
        }
        // The stretch behind the sleeve, when it runs out further: a unit
        // length of tube, drawn out to fill whatever gap there is.
        let along_x = o.x.abs() > o.z.abs();
        let fixed_end = length - travel + 0.3;
        let mut stretch = Vec::new();
        for (s0_, s1_, y0, y1, mat) in [(-half_w, half_w, -0.12, 0.0, &mats.floor), (-half_w - 0.15, half_w + 0.15, top, top + 0.15, &mats.wall_dark), (-half_w - 0.15, -half_w, -0.12, top, &mats.wall_dark), (half_w, half_w + 0.15, -0.12, top, &mats.wall_dark)] {
            let a = c + o * fixed_end + side * s0_;
            let b = c + o * (fixed_end + 1.0) + side * s1_;
            let e = self.boxed(Vec3::new(a.x.min(b.x), y0, a.z.min(b.z)), Vec3::new(a.x.max(b.x), y1, a.z.max(b.z)), mat, 1.0);
            let mid = c + o * fixed_end + side * (s0_ + s1_) * 0.5 + Vec3::Y * (y0 + y1) * 0.5;
            self.c.entity(e).insert(Visibility::Hidden);
            stretch.push((e, mid, along_x));
        }
        self.spawn((Telescope { airlock: idx, out: o * travel, face, rect, parts, doors, t: 0.0, seeded: false, floor, start: p0, extra: 0.0, stretch, fixed_end, moving: false }, Transform::default(), Visibility::default()));
        face
    }

    /// Floor and ceiling slab for a room.
    pub(crate) fn room(&mut self, x0: f32, x1: f32, z0: f32, z1: f32, mats: &Mats) {
        let h = WALL_T * 0.5;
        let _ = mats;
        self.deck
            .floors
            .push(Rect::new(x0 - h, z0 - h, x1 + h, z1 + h));
        self.deck.ceilings.push(self.height);
        let (floor, ceiling, top) = (self.style.floor.clone(), self.style.ceiling.clone(), self.height);
        self.boxed(Vec3::new(x0 - h, -0.15, z0 - h), Vec3::new(x1 + h, 0.0, z1 + h), &floor, 2.0);
        self.boxed(Vec3::new(x0 - h, top, z0 - h), Vec3::new(x1 + h, top + 0.15, z1 + h), &ceiling, 2.5);
    }

    pub(crate) fn light_strip(&mut self, x: f32, z0: f32, z1: f32, mats: &Mats) {
        let top = self.height;
        let e = self.boxed(
            Vec3::new(x - 0.12, top - 0.04, z0),
            Vec3::new(x + 0.12, top, z1),
            &mats.light_strip,
            1.0,
        );
        self.c.entity(e).insert(NotShadowCaster);
        self.boxed(
            Vec3::new(x - 0.2, top - 0.06, z0 - 0.06),
            Vec3::new(x + 0.2, top - 0.02, z0),
            &mats.trim,
            1.0,
        );
        self.boxed(
            Vec3::new(x - 0.2, top - 0.06, z1),
            Vec3::new(x + 0.2, top - 0.02, z1 + 0.06),
            &mats.trim,
            1.0,
        );
    }

    pub(crate) fn point_light(&mut self, pos: Vec3, color: Color, lumens: f32, range: f32, shadows: bool) -> Entity {
        self.spawn((
            PointLight {
                color,
                intensity: lumens,
                range,
                radius: 0.1,
                shadows_enabled: shadows,
                ..default()
            },
            Transform::from_translation(pos),
        ))
    }

    /// Small emissive screen panel facing +Z / -Z (`facing` sign) on a console.
    pub(crate) fn screen(&mut self, center: Vec3, size: Vec2, mat: &Handle<StandardMaterial>, rot: Quat) {
        let e = self.mesh(
            Cuboid::new(size.x, size.y, 0.015),
            mat,
            Transform::from_translation(center).with_rotation(rot),
        );
        self.c.entity(e).insert(NotShadowCaster);
    }
}

// ---------------------------------------------------------------------------
// Spawning
// ---------------------------------------------------------------------------

pub fn spawn_ship(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mats: Res<Mats>,
    seed: Res<crate::alien::UniverseSeed>,
) {
    let mats = mats.clone();
    let ship = commands
        .spawn((
            Name::new("Player ship"),
            PlayerShip,
            Vessel {
                name: "LIGHT FREIGHTER",
                chase: Vec3::new(0.0, 7.5, 36.0),
                bounds: (Vec3::new(-8.5, -2.4, -17.0), Vec3::new(8.5, 6.0, 17.0)),
            },
            Ship { vel: Vec3::new(0.0, 0.0, -6.0), ..Ship::at_rest() },
            FREIGHTER,
            HullClass::Freighter,
            Airlock { center: Vec3::new(5.3, 0.0, 4.2), outward: Vec3::X },
            crate::physics::HullRadius(10.0),
            crate::docking::DockingPort {
                // The fighter rides on the dorsal spine.
                fixed: Some(Transform::from_xyz(0.0, 4.4, -5.0)),
                entry: None,
                landing: false,
                zone: (Vec3::new(-12.0, 2.0, -25.0), Vec3::new(12.0, 30.0, 12.0)),
                max_speed: 10.0,
                accepts: vec![HullClass::Fighter],
                occupant: None,
                extra: 0.0, theirs: 0.0,
            },
            Transform::from_xyz(0.0, 0.0, 0.0),
            Visibility::default(),
        ))
        .id();

    let mut b = Builder {
        c: &mut commands,
        meshes: &mut meshes,
        parent: ship,
        deck: Deck::default(),
        height: DECK_H,
        style: Style::from(&mats),
    };

    build_interior(&mut b, &mats, &mut materials);
    // Plated and painted like the traffic, this game's colours.
    let paint = crate::shipgen::Paint::new(&mut materials, &mats, seed.0);
    build_exterior(&mut b, &mats, &paint, &mut materials);
    // This game's refit: tanks, pods and antennas of its own.
    crate::shipgen::freighter_refit(&mut b, &paint, seed.0);
    b.deck.record_hull = false;

    let deck = std::mem::take(&mut b.deck);
    commands.entity(ship).insert((deck, crate::physics::Collider { shape: crate::physics::Shape::Sphere(9.0), owner: ship }));
}

fn build_interior(b: &mut Builder, m: &Mats, materials: &mut Assets<StandardMaterial>) {
    // --- Cockpit: x[-2.5, 2.5] z[-13, -8] ---------------------------------
    b.room(-2.5, 2.5, -13.0, -8.0, m);
    b.wall_x(-13.0, -2.5, 2.5, &[window(-2.1, 2.1, 0.85, 2.45)], m);
    b.wall_z(-2.5, -13.0, -8.0, &[window(-12.6, -10.2, 1.0, 2.2)], m);
    b.wall_z(2.5, -13.0, -8.0, &[window(-12.6, -10.2, 1.0, 2.2)], m);
    b.wall_x(-8.0, -2.5, 2.5, &[door(-0.7, 0.7)], m);
    // Window mullions.
    for x in [-0.7, 0.7] {
        b.boxed(Vec3::new(x - 0.05, 0.85, -13.15), Vec3::new(x + 0.05, 2.45, -12.85), &m.trim, 1.0);
    }
    b.light_strip(-1.2, -12.0, -9.0, m);
    b.light_strip(1.2, -12.0, -9.0, m);
    b.point_light(Vec3::new(0.0, 2.4, -10.0), Color::srgb(1.0, 0.78, 0.55), 40_000.0, 10.0, false);

    // Helm console: a low bank with an angled screen deck.
    b.solid(Vec3::new(-1.7, 0.0, -12.9), Vec3::new(1.7, 0.8, -12.0), &m.wall_dark, 1.5);
    let tilt = Quat::from_rotation_x(0.6);
    let deck_center = Vec3::new(0.0, 0.92, -12.15);
    b.mesh(Cuboid::new(3.4, 0.06, 0.75), &m.trim, Transform::from_translation(deck_center).with_rotation(tilt));
    let deck_rot = tilt * Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2);
    let deck_up = tilt * Vec3::Y;
    for (x, w, mat) in [
        (-1.05, 0.8, &m.green_screen),
        (0.0, 0.9, &m.amber_screen),
        (1.05, 0.8, &m.green_screen),
    ] {
        b.screen(deck_center + Vec3::X * x + deck_up * 0.035, Vec2::new(w, 0.5), mat, deck_rot);
    }
    // Rows of indicator buttons that blink at random.
    for i in 0..14 {
        let x = -1.4 + i as f32 * 0.215;
        let mat = if i % 4 == 0 { &m.red_light } else if i % 3 == 0 { &m.green_light } else { &m.indicator };
        let e = b.mesh(
            Cuboid::new(0.05, 0.02, 0.04),
            mat,
            Transform::from_xyz(x, 0.81, -11.97),
        );
        let h = crate::textures::hash3(i, 7, 1, 99);
        b.c.entity(e).insert((
            NotShadowCaster,
            Blinker { period: 0.6 + h * 2.5, phase: h * 10.0, duty: 0.3 + h * 0.6 },
        ));
    }
    // Side consoles.
    for s in [-1.0f32, 1.0] {
        let x0 = s * 2.4;
        let x1 = s * 1.95;
        b.solid(
            Vec3::new(x0.min(x1), 0.0, -9.6),
            Vec3::new(x0.max(x1), 1.05, -8.4),
            &m.wall_dark,
            1.5,
        );
        b.screen(
            Vec3::new(s * 2.17, 1.25, -9.0),
            Vec2::new(0.9, 0.35),
            &m.amber_screen,
            Quat::from_rotation_y(-s * std::f32::consts::FRAC_PI_2) * Quat::from_rotation_x(-0.3),
        );
    }

    // Pilot's chair.
    let chair = Vec3::new(0.0, 0.0, -10.4);
    b.deck.chairs.push(chair);
    b.deck.circles.push((Vec2::new(chair.x, chair.z), 0.45));
    b.mesh(Cylinder::new(0.12, 0.45), &m.trim, Transform::from_translation(chair + Vec3::new(0.0, 0.225, 0.0)));
    b.mesh(Cylinder::new(0.35, 0.05), &m.trim, Transform::from_translation(chair + Vec3::new(0.0, 0.025, 0.0)));
    b.mesh(Cuboid::new(0.62, 0.14, 0.6), &m.fabric, Transform::from_translation(chair + Vec3::new(0.0, 0.52, 0.0)));
    b.mesh(
        Cuboid::new(0.62, 0.95, 0.14),
        &m.fabric,
        Transform::from_translation(chair + Vec3::new(0.0, 1.0, 0.3)).with_rotation(Quat::from_rotation_x(0.12)),
    );
    b.mesh(Cuboid::new(0.4, 0.22, 0.12), &m.fabric, Transform::from_translation(chair + Vec3::new(0.0, 1.58, 0.37)));
    for s in [-1.0, 1.0] {
        b.mesh(Cuboid::new(0.08, 0.06, 0.5), &m.trim, Transform::from_translation(chair + Vec3::new(s * 0.36, 0.78, -0.02)));
        b.mesh(Cuboid::new(0.05, 0.22, 0.05), &m.trim, Transform::from_translation(chair + Vec3::new(s * 0.36, 0.65, 0.18)));
        // Flight sticks on the armrests.
        b.mesh(Cylinder::new(0.02, 0.14), &m.trim, Transform::from_translation(chair + Vec3::new(s * 0.36, 0.88, -0.2)));
    }

    // --- Corridor: x[-1.5, 1.5] z[-8, 1] ----------------------------------
    b.room(-1.5, 1.5, -8.0, 1.0, m);
    let corridor_side = [door(-6.2, -5.0), window(-3.0, -1.5, 1.1, 1.9)];
    b.wall_z(-1.5, -8.0, 1.0, &corridor_side, m);
    b.wall_z(1.5, -8.0, 1.0, &corridor_side, m);
    build_side_rooms(b, m);
    // Ladder up to the fighter's belly hatch.
    for z in [-4.75, -4.25] {
        b.boxed(Vec3::new(-1.42, 0.0, z - 0.03), Vec3::new(-1.36, DECK_H, z + 0.03), &m.trim, 1.0);
    }
    for k in 0..8 {
        let y = 0.3 + k as f32 * 0.32;
        b.boxed(Vec3::new(-1.4, y - 0.02, -4.75), Vec3::new(-1.34, y + 0.02, -4.25), &m.trim, 1.0);
    }
    b.boxed(Vec3::new(-1.45, DECK_H - 0.02, -5.0), Vec3::new(-0.6, DECK_H, -4.0), &m.hazard, 1.0);
    b.deck.hatches.push(Hatch {
        pos: Vec3::new(-1.0, 0.0, -4.5),
        label: "CLIMB TO FIGHTER",
        target: None,
        arrive: Vec3::new(-0.3, 0.0, 0.7),
    });
    b.light_strip(0.0, -7.4, 0.4, m);
    b.point_light(Vec3::new(0.0, 2.5, -5.5), Color::srgb(1.0, 0.75, 0.5), 20_000.0, 8.0, false);
    b.point_light(Vec3::new(0.0, 2.5, -1.0), Color::srgb(1.0, 0.75, 0.5), 20_000.0, 8.0, false);
    // Conduits along the ceiling edges.
    for x in [-1.25, 1.25] {
        b.mesh(
            Cylinder::new(0.07, 9.0),
            &m.trim,
            Transform::from_xyz(x, DECK_H - 0.15, -3.5).with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
        );
    }
    // Floor guide lights.
    for i in 0..8 {
        let z = -7.2 + i as f32 * 1.1;
        for x in [-1.3, 1.3] {
            let e = b.boxed(Vec3::new(x - 0.04, 0.0, z - 0.08), Vec3::new(x + 0.04, 0.03, z + 0.08), &m.amber_screen, 1.0);
            b.c.entity(e).insert(NotShadowCaster);
        }
    }

    // --- Crew hold: x[-4, 4] z[1, 9] --------------------------------------
    b.room(-4.0, 4.0, 1.0, 9.0, m);
    b.wall_x(1.0, -4.0, 4.0, &[door(-0.7, 0.7)], m);
    b.wall_z(-4.0, 1.0, 9.0, &[window(3.0, 7.0, 1.0, 2.1)], m);
    b.wall_z(4.0, 1.0, 9.0, &[airlock(3.6, 4.8, 1.0)], m);
    // Out through the hull (its skin is at x 4.9) to a docking ring.
    let lock = b.deck.airlocks.len() - 1;
    b.collar(lock, 1.3, m);
    b.wall_x(9.0, -4.0, 4.0, &[door(-0.7, 0.7)], m);
    b.light_strip(-1.8, 2.0, 8.0, m);
    b.light_strip(1.8, 2.0, 8.0, m);
    b.point_light(Vec3::new(0.0, 2.5, 5.0), Color::srgb(1.0, 0.8, 0.6), 90_000.0, 14.0, true);

    // Cargo crates.
    for (min, max) in [
        (Vec3::new(2.8, 0.0, 1.2), Vec3::new(3.85, 1.05, 2.25)),
        (Vec3::new(2.8, 0.0, 2.3), Vec3::new(3.85, 1.05, 3.35)),
        (Vec3::new(1.9, 0.0, 1.2), Vec3::new(2.7, 0.8, 2.0)),
    ] {
        b.crates(min, max, &m, true);
    }
    b.crates(Vec3::new(2.85, 1.05, 1.3), Vec3::new(3.8, 2.0, 2.25), &m, false);
    // Strap across the stack.
    for x in [3.05f32, 3.55] {
        b.boxed(Vec3::new(x - 0.03, 0.0, 2.25), Vec3::new(x + 0.03, 2.05, 2.29), &m.fabric, 1.0);
    }

    // Bunks against the starboard wall.
    b.collide(Vec3::new(3.0, 0.0, 5.0), Vec3::new(3.9, 2.0, 8.6));
    for y in [0.45, 1.55] {
        b.boxed(Vec3::new(3.0, y - 0.08, 5.0), Vec3::new(3.9, y, 8.6), &m.trim, 1.0);
        b.boxed(Vec3::new(3.05, y, 5.05), Vec3::new(3.85, y + 0.15, 8.55), &m.fabric, 1.0);
    }
    for z in [5.0, 8.55] {
        b.boxed(Vec3::new(2.98, 0.0, z), Vec3::new(3.05, 2.2, z + 0.05), &m.trim, 1.0);
    }

    // Mess table with benches.
    b.solid(Vec3::new(-2.6, 0.7, 3.8), Vec3::new(-1.0, 0.76, 6.2), &m.wall_dark, 1.5);
    b.boxed(Vec3::new(-1.9, 0.0, 4.9), Vec3::new(-1.7, 0.7, 5.1), &m.trim, 1.0);
    for (x0, x1) in [(-3.4, -2.9), (-0.7, -0.2)] {
        b.solid(Vec3::new(x0, 0.4, 3.9), Vec3::new(x1, 0.46, 6.1), &m.trim, 1.0);
        b.boxed(Vec3::new(x0 + 0.15, 0.0, 4.9), Vec3::new(x1 - 0.15, 0.4, 5.1), &m.trim, 1.0);
    }
    // Lockers along the forward bulkhead.
    b.solid(Vec3::new(-3.9, 0.0, 1.1), Vec3::new(-1.4, 2.1, 1.6), &m.wall_dark, 1.0);
    for i in 0..5 {
        let x = -3.9 + i as f32 * 0.5;
        b.boxed(Vec3::new(x - 0.01, 0.05, 1.6), Vec3::new(x + 0.01, 2.05, 1.62), &m.trim, 1.0);
        b.boxed(Vec3::new(x + 0.38, 1.0, 1.6), Vec3::new(x + 0.42, 1.25, 1.65), &m.trim, 1.0);
    }
    // A wall terminal near the door.
    b.boxed(Vec3::new(-3.9, 0.9, 7.6), Vec3::new(-3.82, 1.8, 8.6), &m.trim, 1.0);
    b.screen(
        Vec3::new(-3.81, 1.4, 8.1),
        Vec2::new(0.8, 0.6),
        &m.green_screen,
        Quat::from_rotation_y(std::f32::consts::FRAC_PI_2),
    );

    // --- Engine room: x[-3, 3] z[9, 13] -----------------------------------
    b.room(-3.0, 3.0, 9.0, 13.0, m);
    b.wall_z(-3.0, 9.0, 13.0, &[], m);
    b.wall_z(3.0, 9.0, 13.0, &[], m);
    b.wall_x(13.0, -3.0, 3.0, &[], m);
    b.light_strip(-2.2, 9.6, 12.4, m);

    // Fusion core: a glowing column in a caged housing.
    let core = Vec3::new(0.0, 0.0, 11.2);
    b.deck.circles.push((Vec2::new(core.x, core.z), 1.0));
    let core_color = LinearRgba::rgb(0.25, 0.8, 1.5);
    let core_mat = materials.add(StandardMaterial {
        base_color: Color::BLACK,
        emissive: core_color,
        ..default()
    });
    let e = b.mesh(Cylinder::new(0.42, DECK_H), &core_mat, Transform::from_translation(core + Vec3::Y * DECK_H * 0.5));
    b.c.entity(e).insert((
        NotShadowCaster,
        Pulse { material: core_mat.clone(), color: core_color, speed: 2.2, min: 0.55, max: 1.15 },
    ));
    for y in [0.25, 1.0, 1.75, 2.5] {
        b.mesh(Torus::new(0.55, 0.85), &m.trim, Transform::from_translation(core + Vec3::Y * y));
    }
    for i in 0..6 {
        let a = i as f32 / 6.0 * std::f32::consts::TAU;
        let p = core + Vec3::new(a.cos() * 0.72, DECK_H * 0.5, a.sin() * 0.72);
        b.mesh(Cylinder::new(0.04, DECK_H), &m.trim, Transform::from_translation(p));
    }
    b.point_light(core + Vec3::Y * 1.4, Color::srgb(0.5, 0.8, 1.0), 50_000.0, 9.0, false);
    // Plumbing.
    for (x, y) in [(-2.7, 0.5), (-2.7, 0.8), (2.7, 0.6), (2.7, 2.2)] {
        b.mesh(
            Cylinder::new(0.09, 3.8),
            &m.trim,
            Transform::from_xyz(x, y, 11.0).with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
        );
    }
    b.solid(Vec3::new(-2.9, 0.0, 12.2), Vec3::new(-1.6, 1.6, 12.9), &m.wall_dark, 1.0);
    b.solid(Vec3::new(1.6, 0.0, 12.2), Vec3::new(2.9, 1.6, 12.9), &m.wall_dark, 1.0);
    b.screen(Vec3::new(2.25, 1.2, 12.19), Vec2::new(0.9, 0.5), &m.amber_screen, Quat::IDENTITY);
    // Rotating warning beacon above the aft door.
    let e = b.mesh(Sphere::new(0.07).mesh().ico(3).unwrap(), &m.red_light, Transform::from_xyz(0.0, 2.45, 9.15));
    b.c.entity(e).insert((NotShadowCaster, Blinker { period: 1.4, phase: 0.0, duty: 0.4 }));
    let e = b.point_light(Vec3::new(0.0, 2.35, 9.3), Color::srgb(1.0, 0.1, 0.05), 2_500.0, 5.0, false);
    b.c.entity(e).insert(Blinker { period: 1.4, phase: 0.0, duty: 0.4 });
}

/// Medbay to port, captain's cabin to starboard, off the corridor.
fn build_side_rooms(b: &mut Builder, m: &Mats) {
    for s in [-1.0f32, 1.0] {
        let (xa, xb) = (s * 1.5, s * 4.5);
        let (x0, x1) = (xa.min(xb), xa.max(xb));
        b.room(x0, x1, -7.6, -3.6, m);
        b.wall_x(-7.6, x0, x1, &[], m);
        b.wall_x(-3.6, x0, x1, &[], m);
        b.wall_z(s * 4.5, -7.6, -3.6, &[window(-7.0, -4.4, 1.0, 2.0)], m);
        b.light_strip(s * 3.0, -7.0, -4.2, m);
        b.point_light(Vec3::new(s * 3.0, 2.4, -5.6), Color::srgb(1.0, 0.8, 0.62), 14_000.0, 6.0, false);
    }
    // Medbay (port): treatment bed under a scanner arch, cabinets.
    b.solid(Vec3::new(-4.0, 0.0, -7.2), Vec3::new(-3.1, 0.75, -5.0), &m.wall_dark, 1.0);
    b.boxed(Vec3::new(-3.95, 0.75, -7.15), Vec3::new(-3.15, 0.85, -5.05), &m.fabric, 1.0);
    for z in [-6.7, -5.5] {
        b.boxed(Vec3::new(-4.35, 0.0, z - 0.05), Vec3::new(-4.25, 1.9, z + 0.05), &m.trim, 1.0);
        b.boxed(Vec3::new(-4.35, 1.85, z - 0.05), Vec3::new(-2.75, 1.95, z + 0.05), &m.trim, 1.0);
    }
    b.screen(Vec3::new(-3.55, 1.88, -6.1), Vec2::new(0.6, 1.1), &m.green_screen, Quat::from_rotation_x(std::f32::consts::FRAC_PI_2));
    b.solid(Vec3::new(-2.3, 0.0, -7.5), Vec3::new(-1.7, 1.9, -6.6), &m.wall, 1.0);
    b.screen(Vec3::new(-2.0, 1.4, -6.58), Vec2::new(0.5, 0.35), &m.amber_screen, Quat::IDENTITY);
    // Captain's cabin (starboard): bunk, desk, locker.
    b.solid(Vec3::new(3.3, 0.0, -7.5), Vec3::new(4.4, 0.5, -5.4), &m.trim, 1.0);
    b.boxed(Vec3::new(3.35, 0.5, -7.45), Vec3::new(4.35, 0.65, -5.45), &m.fabric, 1.0);
    b.solid(Vec3::new(1.65, 0.72, -4.4), Vec3::new(3.0, 0.78, -3.75), &m.wall_dark, 1.0);
    b.screen(Vec3::new(2.3, 1.15, -3.72), Vec2::new(0.7, 0.45), &m.amber_screen, Quat::IDENTITY);
    b.solid(Vec3::new(3.6, 0.0, -4.4), Vec3::new(4.4, 2.0, -3.75), &m.wall_dark, 1.0);
}

/// Parts outside a ship's airlock that fold away while it's docked to another ship.
#[derive(Component)]
pub struct DockFold;

fn fold_for_docking(
    ships: Query<(&Ship, Option<&ChildOf>, &Children)>,
    ports: Query<&crate::docking::DockingPort>,
    mut folds: Query<&mut Visibility, With<DockFold>>,
) {
    for (ship, parent, kids) in &ships {
        // Docked alongside something with an airlock (not landed, not in a cradle).
        let alongside = ship.docked && parent.and_then(|p| ports.get(p.parent()).ok()).is_some_and(|p| p.entry.is_some());
        for k in kids.iter() {
            if let Ok(mut v) = folds.get_mut(k) {
                v.set_if_neq(if alongside { Visibility::Hidden } else { Visibility::Inherited });
            }
        }
    }
}

/// Your freighter, from outside: a working human ship in the same family as
/// the traffic on the lanes (see `shipgen`): one smooth plated pressure hull
/// wrapped close round the rooms, a wide cargo section, armoured sponsons
/// over the side cabins, a cradle on its back for the fighter, tanks along
/// the spine, radiators aft, and a big drive bell with two smaller ones.
fn build_exterior(b: &mut Builder, m: &Mats, p: &crate::shipgen::Paint, materials: &mut Assets<StandardMaterial>) {
    use crate::shipgen::loft;
    b.deck.record_hull = true;
    let along = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
    let pi = std::f32::consts::PI;
    // Hull pieces that wrap the rooms are hidden while you're inside.
    let shellm = |b: &mut Builder, mesh: Mesh, mat: &Handle<StandardMaterial>, t: Transform| {
        let e = b.mesh(mesh, mat, t);
        let parent = b.parent;
        b.c.entity(e).insert(Shell(parent));
        e
    };
    const CY: f32 = 1.4;
    // The pressure hull, nose to tail (z, half-width, half-height): snug
    // round the bridge, narrow along the spine corridor, wide over the hold,
    // then engineering. Lofted a stretch at a time (each records its own
    // collision box).
    let hull: [&[(f32, f32, f32)]; 4] = [
        &[(-16.7, 0.7, 0.6), (-16.2, 1.6, 1.25), (-15.5, 2.4, 1.8), (-14.6, 3.05, 2.2), (-13.6, 3.3, 2.35), (-8.6, 3.3, 2.35), (-7.8, 2.7, 2.3)],
        &[(-7.8, 2.7, 2.3), (0.0, 2.7, 2.3), (0.8, 4.9, 2.45)],
        &[(0.8, 4.9, 2.45), (9.2, 4.9, 2.45), (9.8, 3.8, 2.4)],
        &[(9.8, 3.8, 2.4), (13.5, 3.8, 2.4), (14.2, 3.2, 2.1), (14.5, 2.6, 1.8)],
    ];
    for keys in hull {
        shellm(b, loft(keys, 0.0, CY, 3.0, 40, None, 1.0, 2.5), &p.hull, Transform::default());
    }
    // Tail plate.
    shellm(b, Circle::new(2.6).mesh().resolution(32).build().scaled_by(Vec3::new(1.0, 1.8 / 2.6, 1.0)), &p.dark, Transform::from_xyz(0.0, CY, 14.5));
    // Sponsons over the side cabins: armoured, chamfered fore and aft.
    for sx in [-1.0f32, 1.0] {
        let keys = [(-8.9, 1.0, 1.2), (-8.1, 2.15, 2.3), (-3.1, 2.15, 2.3), (-2.4, 1.3, 1.5)];
        shellm(b, loft(&keys, sx * 3.0, CY, 3.5, 32, None, 1.0, 2.5), &p.dark, Transform::default());
        // Their nav lights, out at the tips: red to port, green to starboard.
        let nav = if sx < 0.0 { &m.red_light } else { &m.green_light };
        let e = b.mesh(Sphere::new(0.14).mesh().ico(3).unwrap(), nav, Transform::from_xyz(sx * 5.2, CY, -5.6));
        b.c.entity(e).insert((NotShadowCaster, Blinker { period: 1.8, phase: 0.0, duty: 0.15 }));
        // Armour strakes along them.
        for y in [0.4f32, 2.4] {
            b.mesh(Cuboid::new(0.12, 0.22, 4.6), &p.accent, Transform::from_xyz(sx * 5.12, y, -5.6));
        }
    }
    // Rows of small lit windows: cabins in the sponsons, the hold's
    // observation slots (port side, and starboard aft of the airlock).
    for sx in [-1.0f32, 1.0] {
        for k in 0..5 {
            let e = b.mesh(Cuboid::new(0.05, 0.32, 0.5), &m.window_glow, Transform::from_xyz(sx * 5.16, CY + 0.35, -7.4 + k as f32 * 0.95));
            b.c.entity(e).insert(NotShadowCaster);
        }
        for k in 0..8 {
            let z = 1.5 + k as f32 * 1.0;
            if sx > 0.0 && z < 6.4 {
                continue;
            }
            let e = b.mesh(Cuboid::new(0.05, 0.22, 0.4), &m.window_glow, Transform::from_xyz(sx * 4.93, CY + 1.45, z));
            b.c.entity(e).insert(NotShadowCaster);
        }
    }
    // Panel seams: flush dark bands round the hull.
    let band = |b: &mut Builder, z: f32, rx: f32, ry: f32| {
        b.mesh(loft(&[(z, rx, ry), (z + 0.16, rx, ry)], 0.0, CY, 3.0, 40, None, 1.015, 2.5), &p.dark, Transform::default());
    };
    for z in [-15.0f32, -12.2, -10.0] {
        band(b, z, if z < -14.0 { 2.75 } else { 3.3 }, if z < -14.0 { 2.05 } else { 2.35 });
    }
    for z in [-1.6f32, -0.6] {
        band(b, z, 2.7, 2.3);
    }
    for z in [1.6f32, 6.6, 8.4] {
        band(b, z, 4.9, 2.45);
    }
    for z in [10.8f32, 12.6] {
        band(b, z, 3.8, 2.4);
    }
    // Bridge canopy: a lit band of windows round the upper nose.
    let w = b.mesh(loft(&[(-15.0, 2.55, 1.92), (-14.0, 3.15, 2.27)], 0.0, CY, 3.0, 24, Some((0.25, pi - 0.25)), 1.012, 2.5), &m.window_glow, Transform::default());
    b.c.entity(w).insert(NotShadowCaster);
    // Chin sensor blister and the gun mounts under the nose.
    b.mesh(Sphere::new(0.55).mesh().uv(16, 10), &p.dark, Transform::from_xyz(0.0, CY - 2.1, -14.6));
    for sx in [-2.4f32, 2.4] {
        b.mesh(Cuboid::new(0.6, 0.8, 1.2), &p.dark, Transform::from_xyz(sx, -1.1, -12.5));
    }
    // Long armour strakes down the hold's flanks (clear of the airlock).
    for sx in [-1.0f32, 1.0] {
        for (z0, z1) in [(1.2f32, 2.2f32), (6.4, 9.0)] {
            b.mesh(Cuboid::new(0.14, 0.3, z1 - z0), &p.accent, Transform::from_xyz(sx * 4.96, CY + 0.9, (z0 + z1) * 0.5));
        }
        if sx < 0.0 {
            b.mesh(Cuboid::new(0.14, 0.3, 4.2), &p.accent, Transform::from_xyz(sx * 4.96, CY + 0.9, 4.3));
        }
    }
    // Dorsal cradle for the fighter: a deck plate, rails and clamp posts.
    let top = CY + 2.3;
    b.mesh(Cuboid::new(4.0, 0.14, 8.6), &p.dark, Transform::from_xyz(0.0, top + 0.02, -5.2));
    for sx in [-1.0f32, 1.0] {
        b.mesh(Cuboid::new(0.2, 0.3, 8.0), &p.accent, Transform::from_xyz(sx * 1.0, top + 0.22, -5.2));
        for z in [-8.0f32, -2.6] {
            b.mesh(Cuboid::new(0.3, 0.6, 0.3), &p.dark, Transform::from_xyz(sx * 1.6, top + 0.35, z));
        }
    }
    let e = b.mesh(Cuboid::new(3.2, 0.04, 0.12), &m.indicator, Transform::from_xyz(0.0, top + 0.1, -9.6));
    b.c.entity(e).insert(NotShadowCaster);
    // The spine aft: a box truss over the hold.
    let htop = CY + 2.45;
    for sx in [-1.0f32, 1.0] {
        b.mesh(Cuboid::new(0.18, 0.18, 8.0), &p.dark, Transform::from_xyz(sx * 0.6, htop + 0.5, 5.0));
    }
    let mut z = 1.2;
    while z < 9.0 {
        b.mesh(Cuboid::new(1.4, 0.5, 0.14), &p.dark, Transform::from_xyz(0.0, htop + 0.25, z));
        z += 1.3;
    }
    // Comms mast and dish over engineering; a beacon.
    b.mesh(Cylinder::new(0.08, 1.8), &p.dark, Transform::from_xyz(0.6, CY + 2.4 + 0.9, 11.6));
    b.mesh(Sphere::new(0.55).mesh().uv(16, 8).scaled_by(Vec3::new(1.0, 0.3, 1.0)), &m.trim, Transform::from_xyz(0.6, CY + 2.4 + 1.9, 11.6).with_rotation(Quat::from_rotation_x(0.5)));
    let e = b.mesh(Sphere::new(0.15).mesh().ico(3).unwrap(), &m.red_light, Transform::from_xyz(-0.6, CY + 2.5, 12.2));
    b.c.entity(e).insert((NotShadowCaster, Blinker { period: 2.5, phase: 0.5, duty: 0.1 }));
    // Radiators aft, on struts, angled up a little.
    for sx in [-1.0f32, 1.0] {
        b.mesh(Cuboid::new(1.2, 0.2, 0.2), &p.dark, Transform::from_xyz(sx * 4.1, CY + 0.8, 11.6));
        let panel = Transform::from_xyz(sx * 6.4, CY + 1.0, 11.6).with_rotation(Quat::from_rotation_z(sx * 0.18));
        b.mesh(Cuboid::new(3.6, 0.05, 3.2), &p.dark, panel);
        for k in 0..5 {
            let o = panel.rotation * Vec3::new(0.0, 0.05, -1.3 + k as f32 * 0.65);
            b.mesh(Cuboid::new(3.5, 0.05, 0.08), &p.accent, Transform::from_translation(panel.translation + o).with_rotation(panel.rotation));
        }
    }
    // Manoeuvring thruster quads at the four corners of the hull.
    // (Real nozzles: each fires the way you ask it to go, the other way.)
    for (x, z) in [(-2.6f32, -13.0f32), (2.6, -13.0), (-3.3, 12.8), (3.3, 12.8)] {
        b.mesh(Cuboid::new(0.5, 0.5, 0.5), &p.dark, Transform::from_xyz(x, CY + 1.9, z));
        let fore = if z < 0.0 { Vec3::NEG_Z } else { Vec3::Z };
        for d in [Vec3::new(x.signum(), 0.0, 0.0), fore, Vec3::Y, Vec3::NEG_Y] {
            let c = Vec3::new(x, CY + 1.9, z) + d * 0.3;
            b.mesh(Cylinder::new(0.08, 0.2), &m.trim, Transform::from_translation(c).with_rotation(Quat::from_rotation_arc(Vec3::Y, d)));
            rcs_nozzle(b, materials, c + d * 0.11, d, 0.07);
        }
    }
    // Landing legs: the pads are the lowest point, it stands on them.
    for (x, z) in [(-2.8f32, -10.5f32), (2.8, -10.5), (-3.2, 7.5), (3.2, 7.5)] {
        b.mesh(Cylinder::new(0.18, 1.7), &p.dark, Transform::from_xyz(x, -1.5, z));
        b.mesh(Cylinder::new(0.55, 0.15), &p.dark, Transform::from_xyz(x, -2.33, z));
    }
    // The drive: a deep main bell and two smaller ones beside it.
    b.mesh(ConicalFrustum { radius_top: 1.2, radius_bottom: 2.0, height: 2.2 }, &p.dark, Transform::from_xyz(0.0, CY, 15.6).with_rotation(along));
    b.mesh(Torus::new(1.95, 2.15), &m.trim, Transform::from_xyz(0.0, CY, 16.6).with_rotation(along));
    engine_nozzle(b, materials, Vec3::new(0.0, CY, 16.65), 1.85, 1.6);
    for sx in [-1.0f32, 1.0] {
        let at = Vec3::new(sx * 2.7, CY - 1.0, 15.0);
        b.mesh(ConicalFrustum { radius_top: 0.45, radius_bottom: 0.75, height: 1.2 }, &p.dark, Transform::from_translation(at).with_rotation(along));
        engine_nozzle(b, materials, at + Vec3::Z * 0.62, 0.7, 1.0);
    }
    // Retro thrusters in the nose react to reverse thrust.
    for sx in [-1.0f32, 1.0] {
        let at = Vec3::new(sx * 1.1, CY - 0.5, -16.0);
        let mat = materials.add(StandardMaterial { base_color: Color::BLACK, ..default() });
        let e = b.mesh(Circle::new(0.22), &mat, Transform::from_translation(at).with_rotation(Quat::from_rotation_y(pi)));
        b.c.entity(e).insert((NotShadowCaster, EngineGlow { material: mat, color: LinearRgba::rgb(4.0, 6.0, 12.0), axis: Vec3::Z, idle: 0.0 }));
    }
}

fn engine_nozzle(b: &mut Builder, materials: &mut Assets<StandardMaterial>, pos: Vec3, radius: f32, power: f32) {
    let mat = materials.add(StandardMaterial {
        base_color: Color::BLACK,
        emissive: LinearRgba::BLACK,
        ..default()
    });
    let e = b.mesh(Circle::new(radius), &mat, Transform::from_translation(pos));
    b.c.entity(e).insert((
        NotShadowCaster,
        EngineGlow {
            material: mat,
            color: LinearRgba::rgb(3.0, 5.5, 14.0) * power,
            axis: -Vec3::Z,
            idle: 0.06,
        },
    ));
}

// ---------------------------------------------------------------------------
// Simulation
// ---------------------------------------------------------------------------

/// Newtonian integration. Velocity only ever changes when a thruster fires:
/// no drag, no speed limit. Rotation is gyro-stabilised: the ship accelerates
/// its spin toward the commanded rate, and back to zero when the helm is idle.
fn integrate_ship(time: Res<Time>, mut ships: Query<(&mut Ship, &Thrusters, Option<&Jets>, Mut<Transform>)>) {
    let dt = time.delta_secs().min(0.05);
    for (mut ship, spec, jets, mut tf) in &mut ships {
        if ship.docked {
            ship.vel = Vec3::ZERO;
            ship.ang_vel = Vec3::ZERO;
            continue;
        }
        // Rotation.
        let target = ship.rot_cmd.clamp(Vec3::NEG_ONE, Vec3::ONE) * spec.max_rate;
        let diff = target - ship.ang_vel;
        ship.ang_vel += diff.clamp_length_max(spec.ang_accel * dt);
        // (Only write the transform when it actually moves: a write marks the
        // whole ship, with every entity aboard, for transform propagation.)
        if ship.ang_vel != Vec3::ZERO {
            let rot = Quat::from_scaled_axis(ship.ang_vel * dt);
            tf.rotation = (tf.rotation * rot).normalize();
        }

        // Translation: each commanded axis gets whatever that direction's
        // thrusters can deliver (possibly nothing).
        let t = ship.thrust;
        let mut local_accel = Vec3::ZERO;
        for i in 0..3 {
            local_accel[i] = t[i] * push_of(spec, jets, i, t[i]);
        }
        let mut vel = ship.vel + tf.rotation * local_accel * dt;

        if ship.braking || ship.dampers {
            // Work in the local frame. To cancel motion along an axis we need
            // a thruster pushing the opposite way; if there isn't one, that
            // component of velocity just stays.
            let mut local = tf.rotation.inverse() * vel;
            for i in 0..3 {
                if ship.braking || t[i].abs() < 0.01 {
                    let a = push_of(spec, jets, i, -local[i].signum());
                    let s = (a * dt).min(local[i].abs());
                    local[i] -= local[i].signum() * s;
                }
            }
            vel = tf.rotation * local;
        }
        ship.vel = vel;
        if vel != Vec3::ZERO {
            tf.translation += vel * dt;
        }
    }
}

fn engine_glow(
    ships: Query<(&Ship, &Thrusters, Option<&Jets>)>,
    glows: Query<(&EngineGlow, &ChildOf)>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    time: Res<Time>,
) {
    let flicker = 0.92 + 0.08 * (time.elapsed_secs() * 37.0).sin();
    for (g, parent) in &glows {
        let Ok((ship, spec, jets)) = ships.get(parent.parent()) else { continue };
        let push = ship.thrust.dot(g.axis).max(0.0);
        let (i, d) = axis_of(g.axis);
        let fitted = push_of(spec, jets, i, d) > 0.0;
        let idle = if ship.docked { 0.0 } else { g.idle };
        let amount = if fitted { push.max(idle) } else { 0.0 } * flicker;
        if let Some(mat) = materials.get_mut(&g.material) {
            mat.emissive = g.color * amount;
        }
    }
}

fn doors(
    time: Res<Time>,
    mut sfx: ResMut<crate::audio::SfxQueue>,
    player: Query<&GlobalTransform, (With<crate::player::Player>, Without<Door>)>,
    people: Query<&GlobalTransform, (Or<((With<crate::combat::Health>, With<crate::projectile::Bleeds>), With<crate::wander::Walker>)>, Without<Door>, Without<crate::player::Player>)>,
    mut doors: Query<(&mut Door, &mut Transform, &ChildOf)>,
    decks: Query<(&GlobalTransform, Option<&Deck>), Without<crate::player::Player>>,
) {
    let Ok(p) = player.single() else { return };
    let dt = time.delta_secs();
    // You, and anyone else walking about (crew, crowds, guards, animals).
    let walkers: Vec<Vec3> = std::iter::once(p.translation()).chain(people.iter().map(|g| g.translation())).collect();
    for (mut door, mut tf, parent) in &mut doors {
        let Ok((pg, deck)) = decks.get(parent.parent()) else { continue };
        let world = pg.transform_point(door.closed);
        // (Close: running down a corridor shouldn't open every door you pass.)
        let near = door.outer || walkers.iter().any(|w| (*w - world).length() < 1.6);
        let mut target = if near { 1.0 } else { 0.0 };
        if let Some(i) = door.airlock {
            let a = deck.and_then(|d| d.airlocks.get(i));
            // An airlock with a docking collar seals at the collar's outer
            // door (its rect moved out there): the inner door, back in the
            // wall, is then an ordinary door into the collar.
            let seal = door.outer || a.is_none_or(|a| Rect::from_corners(a.rect.min - 0.25, a.rect.max + 0.25).contains(door.closed.xz()));
            if seal && !a.is_some_and(|a| a.open) {
                target = 0.0;
            }
        }
        // Quick enough to be open by the time you reach it.
        let speed = 4.0;
        // A soft background sigh, not a hiss in your ear. Not at the start
        // (every door settling as the ships appear) and not for the outer
        // doors, which open by themselves.
        if ((door.t == 0.0 && target > 0.0) || (door.t == 1.0 && target < 1.0)) && !door.outer && time.elapsed_secs() > 5.0 {
            sfx.play(crate::audio::Sfx::Door, world, 0.15);
        }
        door.t += (target - door.t).clamp(-speed * dt, speed * dt);
        let e = door.t * door.t * (3.0 - 2.0 * door.t);
        tf.translation = door.closed + door.open_offset * e;
    }
}

fn shell_visibility(
    controls: Res<crate::player::Controls>,
    player: Single<&crate::player::Player>,
    camera: Single<&GlobalTransform, With<crate::player::PlayerCamera>>,
    vessels: Query<(Entity, &Vessel, &GlobalTransform)>,
    mut shells: Query<(&Shell, &mut Visibility)>,
) {
    let chase = (controls.external && player.mode == crate::player::Mode::Piloting) || std::env::var_os("BTF_DOCKCAM").is_some();
    let cam = camera.translation();
    let hidden: Vec<Entity> = if chase {
        Vec::new()
    } else {
        vessels
            .iter()
            .filter(|(_, v, gt)| {
                let local = gt.affine().inverse().transform_point3(cam);
                let margin = Vec3::splat(3.0);
                local.cmpge(v.bounds.0 - margin).all() && local.cmple(v.bounds.1 + margin).all()
            })
            .map(|(e, ..)| e)
            .collect()
    };
    for (shell, mut vis) in &mut shells {
        let want = if hidden.contains(&shell.0) { Visibility::Hidden } else { Visibility::Inherited };
        vis.set_if_neq(want);
    }
}

fn blinkers(time: Res<Time>, mut q: Query<(&Blinker, &mut Visibility)>) {
    let t = time.elapsed_secs();
    for (b, mut vis) in &mut q {
        let phase = ((t + b.phase) / b.period).fract();
        let want = if phase < b.duty { Visibility::Inherited } else { Visibility::Hidden };
        if *vis != want {
            *vis = want;
        }
    }
}

fn pulses(time: Res<Time>, q: Query<&Pulse>, mut materials: ResMut<Assets<StandardMaterial>>) {
    let t = time.elapsed_secs();
    for p in &q {
        let k = 0.5 + 0.5 * (t * p.speed).sin() * (t * p.speed * 0.37).cos();
        if let Some(mat) = materials.get_mut(&p.material) {
            mat.emissive = p.color * (p.min + (p.max - p.min) * k);
        }
    }
}

fn spinners(time: Res<Time>, mut q: Query<(&Spin, &mut Transform)>) {
    let dt = time.delta_secs();
    for (s, mut tf) in &mut q {
        tf.rotate_local(Quat::from_scaled_axis(s.0 * dt));
    }
}

/// Inside a traffic ship far from you there's nothing to see (the hull hides
/// it): rooms, furniture, crew and lights are switched off past 250 m. The
/// furniture's and rooms' meshes are also put aside (a hidden mesh still
/// costs the engine a little every frame, and there are tens of thousands);
/// they come back as you approach. People are left to `far_rigs`.
#[derive(Component)]
pub struct StowedMesh(pub Handle<Mesh>);

/// When a far ship's interior was last swept for meshes to put aside.
#[derive(Component)]
pub struct InteriorStowed(f32);

#[allow(clippy::too_many_arguments)]
pub fn far_interiors(
    time: Res<Time>,
    mut next: Local<f32>,
    mut commands: Commands,
    cam: Query<&GlobalTransform, With<crate::player::PlayerCamera>>,
    ships: Query<(Entity, &GlobalTransform, &Children, Option<&InteriorStowed>), With<crate::boarding::Fitted>>,
    mut kids: Query<&mut Visibility, Without<HullPart>>,
    hull: Query<(), With<HullPart>>,
    players: Query<(), With<crate::player::Player>>,
    rigs: Query<&crate::rig::RigModel>,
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
    let people: std::collections::HashSet<Entity> = rigs.iter().map(|r| r.person).collect();
    for (ship, gt, children, st) in &ships {
        let dist = gt.translation().distance(c);
        let far = dist > 250.0;
        let mut inner = Vec::new();
        for k in children.iter() {
            if hull.contains(k) || players.contains(k) {
                continue;
            }
            if let Ok(mut v) = kids.get_mut(k) {
                v.set_if_neq(if far { Visibility::Hidden } else { Visibility::Inherited });
            }
            inner.push(k);
        }
        // Meshes: put aside when far (swept again every few seconds, for
        // props whose scenes spawned late), back once within 220 m.
        let sweep = if far { st.is_none_or(|s| t - s.0 > 3.0) } else { st.is_some() && dist < 220.0 };
        if !sweep {
            continue;
        }
        let mut stack = inner;
        while let Some(e) = stack.pop() {
            if people.contains(&e) || players.contains(e) {
                continue;
            }
            if far {
                if let Ok(m) = meshes.get(e) {
                    commands.entity(e).insert(StowedMesh(m.0.clone())).remove::<Mesh3d>();
                }
            } else if let Ok(m) = stowed.get(e) {
                commands.entity(e).insert(Mesh3d(m.0.clone())).remove::<StowedMesh>();
            }
            if let Ok(ch) = tree.get(e) {
                stack.extend(ch.iter());
            }
        }
        if far {
            commands.entity(ship).insert(InteriorStowed(t));
        } else {
            commands.entity(ship).remove::<InteriorStowed>();
        }
    }
}
