//! Arms and armour. Every ship carries weapons, mounted by its size, and each
//! race arms itself its own way:
//!
//! - Concord: autocannon (a stream of tracer slugs), and as the secondary
//!   twin red lasers (held beams) on most ships, Hammer missiles on bombers,
//!   warships and stations; ablative plating that takes a third off every hit.
//! - Tessari: light. Lances that strike almost instantly and sunburst
//!   charges; a veil shield that drinks hits and comes back if left alone.
//! - Vorr: weight. Slug throwers and scrap flak; slab armour that halves
//!   damage, and nothing subtle.
//! - Ixil: life. Bile plasma bolts and spore clusters; a living hull that
//!   knits itself shut between hits.
//! - Oruun: patience. Arc casters that throw bolts of lightning, tether
//!   mines that drift out and wait; a gyre field off their spinning wheels
//!   that turns aside the first part of every hit, whatever its size.
//! - Ancients: something that once sang. Their lenses wake for whoever
//!   sits in the seat: the keening (one long, hard note of light) and the
//!   hush (a slow sphere that ends things). Their stone shrugs off 40%.
//!
//! - The Silent: the sphere's beam, smaller. The stare (needles of green)
//!   and the cut (a burst of long, heavy beams); a shell that small hits
//!   (under 10) don't get through at all.
//!
//! Fly any race's craft and its guns are yours: left mouse for the
//! primary, B for the secondary, T to set the turrets loose on whatever is
//! out to kill you. Turrets turn to where you look and hold their fire
//! when they can't bear or their own hull is in the way; every weapon,
//! the secondary too, fires from its own gun or launcher on the hull.

use bevy::{light::NotShadowCaster, prelude::*};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

use super::{
    batch::Batches,
    deco::{along, Ext},
    hull::Hull,
    kit::{Kit, Race},
    plan::{finish, Built, Ctx},
    Class,
};
use crate::{
    audio::{Sfx, SfxQueue},
    combat::{DamageQueue, DamageSet, Health, HitSphere, HullSphere, Threats},
    player::{vessel_of, Controls, Mode, Player, PlayerCamera, PlayerSet},
    projectile::{fire_carried, Blast, Bullet, BulletAssets},
    ship::{Ship, Thrusters},
};

pub struct ArmsPlugin;

impl Plugin for ArmsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Threats>()
            .init_resource::<DroneMarks>()
            .add_systems(Update, drones.before(fire_control))
            .add_systems(Startup, setup)
            .add_systems(Update, (fire_control.after(PlayerSet).after(crate::ship::ShipSim), recover, shimmer, debug_turrets, flashes))
            .add_systems(PostUpdate, (tracers, dress_beams, beams).chain().in_set(ArmsFx).before(bevy::transform::TransformSystems::Propagate))
            .add_systems(PostUpdate, defend.before(DamageSet))
            .add_systems(PostUpdate, target_mark.after(bevy::transform::TransformSystems::Propagate));
    }
}

/// A race's weapons and defences, by name, for the cockpit.
pub struct Doctrine {
    pub maker: &'static str,
    pub primary: &'static str,
    pub secondary: &'static str,
    pub defence: &'static str,
    pub motto: &'static str,
}

pub fn doctrine(race: Race) -> Doctrine {
    match race {
        Race::Human => Doctrine { maker: "CONCORD FLEET SYSTEMS", primary: "AUTOCANNON", secondary: "HAMMER MISSILE", defence: "ABLATIVE PLATING", motto: "HOLD THE LINE" },
        // (Each in their own tongue, and what it means.)
        Race::Tessari => Doctrine { maker: "House of the Still Spire", primary: "Ilun-sareth (light lance)", secondary: "Vae'thessa (sunburst)", defence: "Ommirai (the veil)", motto: "the way is open" },
        Race::Vorr => Doctrine { maker: "GRAK IRONWORKS", primary: "DUUN-GRAKKA (SLUG THROWER)", secondary: "SKRAAL (SCRAP FLAK)", defence: "BRUK-HAAL (SLAB ARMOUR)", motto: "BREAK THEM" },
        Race::Ixil => Doctrine { maker: "::the brood remembers::", primary: "::k'tsss:: (bile bolt)", secondary: "::vrr-ik-ik:: (spore cluster)", defence: "::shhm:: (living hull)", motto: "hunger. patience. hunger." },
        Race::Oruun => Doctrine { maker: "Wheelwrights of the Long Turn", primary: "tal-oruvesh (arc caster)", secondary: "mor-tavan (tether mine)", defence: "oru-sen (gyre field)", motto: "turn, and turn, and arrive." },
        Race::Ancient => Doctrine { maker: "(unread)", primary: "AETH UNNARU (THE KEENING)", secondary: "SOL VETH (THE HUSH)", defence: "KHAR (STONE)", motto: "..." },
        Race::Silent => Doctrine { maker: "", primary: "|.|| (stare)", secondary: "||.| (cut)", defence: "(o) (shell)", motto: "" },
    }
}

/// What a ship's secondary is called (Concord ships carry lasers or missiles).
pub fn secondary_name(race: Race, laser: bool) -> &'static str {
    if race == Race::Human && laser {
        "TWIN LASER"
    } else {
        doctrine(race).secondary
    }
}

/// A weapon on the hull (ship space): where it is and which way is up.
#[derive(Clone, Copy)]
pub struct Mount {
    pub at: Vec3,
    pub up: Vec3,
    /// A fixed gun firing forward (small craft), or a turret.
    pub fixed: bool,
    /// The mount's frame: its Y the hull's normal, its -Z forward at rest.
    pub rot: Quat,
    /// Where the gun pitches, up the turning head's axis (mount frame).
    pub pivot: Vec3,
    /// The muzzle, in the gun's own frame.
    pub muzzle: Vec3,
    /// A turret's turning head and the gun that lifts in it.
    pub head: Option<Entity>,
    pub gun: Option<Entity>,
    /// How it's laid now: turned and lifted (radians).
    pub yaw: f32,
    pub pitch: f32,
    /// Seconds till it fires on its own again.
    pub cool: f32,
    /// Where on the main body it was put (z, angle round), to slide it.
    seed: Vec2,
}

/// Lowest and highest a turret's gun can be laid, off its mount's plane.
const DEPRESS: f32 = -0.1;
const ELEVATE: f32 = FRAC_PI_2;

impl Mount {
    fn new(at: Vec3, up: Vec3, fixed: bool) -> Self {
        let n = up.normalize_or(Vec3::Y);
        let f = (Vec3::NEG_Z - n * n.dot(Vec3::NEG_Z)).try_normalize().unwrap_or(Vec3::Y);
        let rot = Quat::from_mat3(&Mat3::from_cols(n.cross(-f), n, -f));
        Self { at, up: n, fixed, rot, pivot: Vec3::ZERO, muzzle: Vec3::ZERO, head: None, gun: None, yaw: 0.0, pitch: 0.0, cool: 0.0, seed: Vec2::NAN }
    }

    /// The muzzle (ship space), as the gun is laid now.
    pub fn muzzle_at(&self) -> Vec3 {
        self.at + self.rot * (Quat::from_rotation_y(self.yaw) * (self.pivot + Quat::from_rotation_x(self.pitch) * self.muzzle))
    }

    /// How it would have to be laid (turn, lift) to point at `l` (ship space).
    fn lay(&self, l: Vec3) -> (f32, f32) {
        let d = self.rot.inverse() * (l - self.at) - self.pivot;
        (f32::atan2(-d.x, -d.z), f32::atan2(d.y, Vec2::new(d.x, d.z).length()))
    }

    /// Swings toward `l` (ship space) at `slew` rad/s, never laying its
    /// gun into the hull or anything on it (`floor`: the lowest it can be
    /// laid at each heading). True if it's on it, can bear on it at all,
    /// and nothing of its own ship is in the way (`near`: what's on the
    /// hull round it).
    fn train(&mut self, l: Vec3, slew: f32, dt: f32, hull: &Hull, reach: f32, floor: &[f32], near: &[[Vec3; 3]], occ: &std::collections::HashSet<IVec3>) -> bool {
        let (y, p) = self.lay(l);
        let wrap = |a: f32| (a + PI).rem_euclid(TAU) - PI;
        let step = slew * dt;
        let low = |yaw: f32| floor_at(floor, yaw);
        // Which way round: the short way, unless something it can't lift
        // over is in the way, then the long way (or not at all).
        let short = wrap(y - self.yaw);
        let walled = |dir: f32, span: f32| {
            let n = (span / 0.1).ceil() as i32;
            (1..=n).any(|k| low(self.yaw + dir * span * k as f32 / n as f32) >= ELEVATE - 0.01)
        };
        let turn = if !walled(short.signum(), short.abs()) {
            short
        } else if !walled(-short.signum(), TAU - short.abs()) {
            -short.signum() * (TAU - short.abs())
        } else {
            0.0
        };
        let yaw = wrap(self.yaw + turn.clamp(-step, step));
        if low(yaw) <= self.pitch + 0.01 {
            // (Turning, it lifts first over anything in its way.)
            self.yaw = yaw;
        }
        let want = p.clamp(DEPRESS, ELEVATE).max(low(self.yaw)).max(low(yaw));
        self.pitch += (want - self.pitch).clamp(-step, step);
        on_line(y, p, self.yaw, self.pitch) && p >= DEPRESS && p >= low(y) - 0.01 && clear_shot(hull, self.muzzle_at(), l, reach) && clear_of(near, self.muzzle_at(), l) && clear_far(occ, self.muzzle_at(), l, reach, 26.0)
    }
}

/// Whether a gun laid (yaw, pitch) points within a couple of degrees of
/// (want_yaw, want_pitch).
fn on_line(want_yaw: f32, want_pitch: f32, yaw: f32, pitch: f32) -> bool {
    let d = |y: f32, p: f32| Quat::from_rotation_y(y) * Quat::from_rotation_x(p) * Vec3::NEG_Z;
    d(want_yaw, want_pitch).dot(d(yaw, pitch)) > 0.9995
}

/// Headings in a turret's floor table.
const FLOOR_N: usize = 48;

/// The lowest a gun can be laid at heading `yaw`, from its floor table.
fn floor_at(floor: &[f32], yaw: f32) -> f32 {
    if floor.is_empty() {
        return DEPRESS;
    }
    let f = (yaw.rem_euclid(TAU) / TAU) * floor.len() as f32;
    let (i, t) = (f.floor() as usize % floor.len(), f.fract());
    // (The higher of the two headings either side: never into anything.)
    let _ = t;
    floor[i].max(floor[(i + 1) % floor.len()])
}

/// Where a segment crosses a triangle, if it does (0..1 along it).
fn seg_tri(a: Vec3, b: Vec3, t: &[Vec3; 3]) -> bool {
    let d = b - a;
    let (e1, e2) = (t[1] - t[0], t[2] - t[0]);
    let p = d.cross(e2);
    let det = e1.dot(p);
    if det.abs() < 1e-8 {
        return false;
    }
    let inv = 1.0 / det;
    let s = a - t[0];
    let u = s.dot(p) * inv;
    if !(0.0..=1.0).contains(&u) {
        return false;
    }
    let q = s.cross(e1);
    let v = d.dot(q) * inv;
    if v < 0.0 || u + v > 1.0 {
        return false;
    }
    let k = e2.dot(q) * inv;
    (0.0..=1.0).contains(&k)
}

/// Whether anything on the hull round a turret is between its muzzle and
/// the mark (only so far as `near` reaches).
fn clear_of(near: &[[Vec3; 3]], from: Vec3, to: Vec3) -> bool {
    let to = from + (to - from).clamp_length_max(60.0);
    !near.iter().any(|t| seg_tri(from, to, t))
}

/// A turret's floor table: at each of FLOOR_N headings, the lowest its gun
/// can be laid with its barrel clear of the hull and of `tris` (what's on
/// the hull, ship space).
fn floors(m: &Mount, hull: &Hull, tris: &[[Vec3; 3]], s: f32) -> Vec<f32> {
    let len = m.muzzle.length();
    let r = len + 1.5 * s + 1.0;
    let o = m.at + m.rot * m.pivot;
    let close: Vec<[Vec3; 3]> = tris
        .iter()
        .filter(|t| {
            let (lo, hi) = (t[0].min(t[1]).min(t[2]), t[0].max(t[1]).max(t[2]));
            o.clamp(lo, hi).distance(o) < r
        })
        .copied()
        .collect();
    let thick = 0.2 * s;
    (0..FLOOR_N)
        .map(|i| {
            let yaw = i as f32 / FLOOR_N as f32 * TAU;
            let mut p = DEPRESS;
            while p < ELEVATE {
                let q = m.rot * Quat::from_rotation_y(yaw) * Quat::from_rotation_x(p);
                let (a, b) = (o + q * (m.muzzle * 0.25), o + q * (m.muzzle * 1.1));
                let down = q * Vec3::NEG_Y * thick;
                let side = q * Vec3::X * thick;
                let _ = side;
                let hit = [Vec3::ZERO, down].iter().any(|off| close.iter().any(|t| seg_tri(a + *off, b + *off, t)))
                    || (0..=6).any(|k| hull.inside(a.lerp(b, k as f32 / 6.0) + down, 0.05));
                if !hit {
                    break;
                }
                p += 0.05;
            }
            p.min(ELEVATE)
        })
        .collect()
}

/// Nothing of the ship's own hull between the muzzle and the mark.
fn clear_shot(hull: &Hull, from: Vec3, to: Vec3, reach: f32) -> bool {
    let d = to - from;
    let len = d.length();
    if len < 0.01 {
        return true;
    }
    let dir = d / len;
    let mut t = 0.5;
    while t < len.min(reach) {
        if hull.inside(from + dir * t, 0.15) {
            return false;
        }
        t += 0.8;
    }
    true
}

/// A ship's weapons.
#[derive(Component)]
pub struct Arms {
    pub race: Race,
    /// (Concord) Its secondary is a pair of red lasers, not missiles.
    pub laser: bool,
    pub mounts: Vec<Mount>,
    /// The secondary's own launcher.
    pub launcher: Option<Mount>,
    pub cool: f32,
    pub cool2: f32,
    pub next: usize,
    /// Turrets pick their own targets and fire on them (T).
    pub auto: bool,
    /// How fast its turrets swing (rad/s).
    slew: f32,
    /// Its hull, for what a gun can't see past, and how far across it is.
    hull: Hull,
    reach: f32,
    /// Each turret's floor table, and what's on the hull round it (the
    /// launcher's last).
    floor: Vec<Vec<f32>>,
    near: Vec<Vec<[Vec3; 3]>>,
    /// Everything on the hull, roughly: the OCC-metre cells it fills.
    occ: std::collections::HashSet<IVec3>,
    /// (Concord warships, capitals and stations) a third weapon on its own
    /// turret: twin lasers, on R. Its floor table and what's round it.
    pub third: Option<Mount>,
    pub cool3: f32,
    floor3: Vec<f32>,
    near3: Vec<[Vec3; 3]>,
    /// A big ship (cargo and up): its guns fire on a locked target (Z),
    /// every one that can bear at once, wherever you're looking.
    pub big: bool,
    /// Where its locked target was last seen (world).
    pub target: Option<Vec3>,
    /// (Flown by you) where its guns will hit, as they're laid now, and
    /// whether any of them can bear there.
    pub pip: Option<(Vec3, bool)>,
    /// Its guns' size.
    scale: f32,
}

/// Which of a ship's guns something came from.
#[derive(Clone, Copy)]
pub enum GunRef {
    Turret(usize),
    Launcher,
    Third,
}

impl Arms {
    fn gun(&self, g: GunRef) -> Option<&Mount> {
        match g {
            GunRef::Turret(j) => self.mounts.get(j),
            GunRef::Launcher => self.launcher.as_ref(),
            GunRef::Third => self.third.as_ref(),
        }
    }
    /// The third weapon's readiness 0..1, if it has one.
    pub fn ready3(&self) -> Option<f32> {
        self.third.map(|_| 1.0 - (self.cool3 / timing(self.race).1).clamp(0.0, 1.0))
    }
}

/// Cell size of a ship's rough occupancy (m).
const OCC: f32 = 2.0;

/// Nothing on the hull far out along the shot (past `skip` metres, where
/// the close check has already looked).
fn clear_far(occ: &std::collections::HashSet<IVec3>, from: Vec3, to: Vec3, reach: f32, skip: f32) -> bool {
    let d = to - from;
    let len = d.length().min(reach);
    if len <= skip {
        return true;
    }
    let dir = d.normalize_or_zero();
    let mut t = skip;
    while t < len {
        if occ.contains(&(from + dir * t / OCC).floor().as_ivec3()) {
            return false;
        }
        t += OCC * 0.5;
    }
    true
}

impl Arms {
    /// Primary readiness 0..1 and secondary readiness 0..1, for the HUD.
    pub fn ready(&self) -> (f32, f32) {
        let (p, s) = timing(self.race);
        (1.0 - (self.cool / p).clamp(0.0, 1.0), 1.0 - (self.cool2 / s).clamp(0.0, 1.0))
    }
}

/// How fast a race's primary shots fly (m/s; a beam is there at once).
fn shot_speed(race: Race) -> f32 {
    match race {
        Race::Human => 1100.0,
        Race::Tessari => 3000.0,
        Race::Vorr => 520.0,
        Race::Ixil => 380.0,
        Race::Oruun => 1600.0,
        Race::Silent => 50000.0,
        Race::Ancient => 850.0,
    }
}

/// Seconds between primary shots, and between secondary salvos.
fn timing(race: Race) -> (f32, f32) {
    match race {
        Race::Human => (0.06, 1.2),
        Race::Tessari => (0.2, 2.5),
        Race::Vorr => (0.35, 1.6),
        Race::Ixil => (0.22, 2.0),
        Race::Oruun => (0.16, 3.0),
        Race::Ancient => (0.7, 6.0),
        // (A Silent beam is held about half a second.)
        Race::Silent => (0.45, 3.5),
    }
}

/// How a hull takes a hit.
#[derive(Component)]
pub struct Defence {
    pub race: Race,
    /// The Tessari veil (0 if none), and its full strength.
    pub shield: f32,
    pub shield_max: f32,
    pub since_hit: f32,
    pub radius: f32,
    /// Drives and guns are out.
    pub disabled: bool,
}

impl Defence {
    /// Status line for the cockpit, and a 0..1 bar.
    pub fn status(&self, hp: &Health) -> (String, f32) {
        match self.race {
            Race::Tessari => (format!("{:.0}%", 100.0 * self.shield / self.shield_max.max(1.0)), self.shield / self.shield_max.max(1.0)),
            Race::Human => ("-35% DAMAGE".into(), 1.0),
            Race::Vorr => ("-50% DAMAGE".into(), 1.0),
            Race::Ixil => (if self.since_hit > 2.0 && hp.hp < hp.max { "knitting".into() } else { "resting".into() }, hp.hp / hp.max),
            Race::Oruun => (format!("-{GYRE:.0}/hit"), 1.0),
            Race::Ancient => ("-40% DAMAGE".into(), 1.0),
            Race::Silent => (format!("< {SHELL:.0} : 0"), 1.0),
        }
    }
}

#[derive(Resource)]
pub(crate) struct ArmsAssets {
    round: [Handle<StandardMaterial>; 7],
    heavy: [Handle<StandardMaterial>; 7],
    veil: Handle<StandardMaterial>,
    ball: Handle<Mesh>,
    beam: Handle<Mesh>,
    /// Concord lasers: red.
    laser: Handle<StandardMaterial>,
}

fn idx(r: Race) -> usize {
    match r {
        Race::Human => 0,
        Race::Tessari => 1,
        Race::Vorr => 2,
        Race::Ixil => 3,
        Race::Oruun => 4,
        Race::Ancient => 5,
        Race::Silent => 6,
    }
}

fn setup(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>) {
    let mut glow = |c: LinearRgba| materials.add(StandardMaterial { base_color: Color::BLACK, emissive: c, ..default() });
    let round = [LinearRgba::rgb(14.0, 9.0, 3.0), LinearRgba::rgb(16.0, 13.0, 5.0), LinearRgba::rgb(20.0, 5.0, 1.0), LinearRgba::rgb(3.0, 18.0, 5.0), LinearRgba::rgb(14.0, 14.0, 22.0), LinearRgba::rgb(2.0, 8.0, 7.0), LinearRgba::rgb(3.0, 30.0, 6.0)].map(&mut glow);
    let heavy = [LinearRgba::rgb(10.0, 12.0, 18.0), LinearRgba::rgb(30.0, 26.0, 10.0), LinearRgba::rgb(26.0, 8.0, 2.0), LinearRgba::rgb(6.0, 30.0, 8.0), LinearRgba::rgb(24.0, 12.0, 3.0), LinearRgba::rgb(2.0, 8.0, 7.0), LinearRgba::rgb(5.0, 40.0, 9.0)].map(&mut glow);
    let laser = glow(LinearRgba::rgb(40.0, 2.0, 1.5));
    let veil = materials.add(StandardMaterial {
        base_color: Color::srgba(1.0, 0.85, 0.45, 0.0),
        emissive: LinearRgba::rgb(1.2, 0.9, 0.3),
        alpha_mode: AlphaMode::Add,
        unlit: true,
        double_sided: true,
        cull_mode: None,
        ..default()
    });
    commands.insert_resource(ArmsAssets { round, heavy, veil, ball: meshes.add(Sphere::new(1.0).mesh().ico(3).unwrap()), beam: meshes.add(Cuboid::new(1.0, 1.0, 1.0)), laser });
}

/// Hits smaller than this don't get through a Silent shell at all.
const SHELL: f32 = 10.0;

/// How much of every hit an Oruun gyre field turns aside.
const GYRE: f32 = 6.0;

/// Hit points by size.
fn toughness(class: Class) -> f32 {
    match class {
        Class::Fighter => 300.0,
        Class::Runabout => 350.0,
        Class::Bomber => 450.0,
        Class::Small => 500.0,
        Class::Cargo => 2000.0,
        Class::Warship => 5000.0,
        Class::Big => 8000.0,
        Class::Station => 20000.0,
    }
}

/// Arms a fleet ship: weapons on its hull in its race's style, hit spheres
/// down its length, health and its race's defence.
pub(crate) fn arm(cx: &mut Ctx, built: &Built, race: Race, class: Class) {
    let kit = cx.fa.kit(race).clone();
    // Concord: missiles on the heavy hitters, lasers on everything else.
    let laser = race == Race::Human && !matches!(class, Class::Bomber | Class::Warship | Class::Big | Class::Station);
    let (mut mounts, launcher, third) = place(built, class);
    // (Concord warships and bigger carry lasers and missiles both.)
    let has_third = race == Race::Human && matches!(class, Class::Warship | Class::Big | Class::Station);
    // (What the ship has on its hull, ship space.)
    let skin: Vec<[Vec3; 3]> = cx.skins.iter().filter(|(r, _)| *r == built.root).flat_map(|(_, t)| t.iter().copied()).collect();
    cx.skins.retain(|(r, _)| *r != built.root);
    let boxes: Vec<(Vec3, Vec3)> = skin.iter().map(|t| (t[0].min(t[1]).min(t[2]), t[0].max(t[1]).max(t[2]))).collect();
    let mut occ = std::collections::HashSet::new();
    for (lo, hi) in &boxes {
        let (a, b) = ((*lo / OCC).floor().as_ivec3(), (*hi / OCC).floor().as_ivec3());
        if (b - a).max_element() > 12 {
            continue; // (a huge sheet: the hull's own skin, which the hull covers)
        }
        for x in a.x..=b.x {
            for y in a.y..=b.y {
                for z in a.z..=b.z {
                    occ.insert(IVec3::new(x, y, z));
                }
            }
        }
    }
    let (mut floor, mut near) = (Vec::new(), Vec::new());
    let mut x = Ext::new(&kit, built);
    x.auto = false;
    let s = match class {
        Class::Fighter | Class::Bomber | Class::Runabout | Class::Small => 0.7,
        Class::Cargo => 1.8,
        Class::Warship => 3.4,
        Class::Big => 3.0,
        Class::Station => 4.2,
    } * match race {
        Race::Ancient => 2.0,
        // (Vorr hulls are short and squat: full-size guns looked comical on them.)
        Race::Vorr => 0.62,
        _ => 1.0,
    };
    // Every turret stands in the clear: nothing of the ship (a room, the
    // hull, anything built on it, a docking collar, another turret)
    // anywhere its head and gun can swing. One that isn't slides along the
    // hull till it is, or isn't fitted. (A builder's perches come first.)
    let swing = |second: bool, laser: bool| -> (Vec3, f32) {
        let mut p = Parts { s, ..default() };
        model(&mut p, &kit, race, false, second, laser);
        let piv = p.pivot * s;
        let mut r = 0.0f32;
        for (_, _, mesh, _, t) in &p.list {
            let Some(b) = bevy::camera::primitives::MeshAabb::compute_aabb(mesh) else { continue };
            let (c, h) = (Vec3::from(b.center), Vec3::from(b.half_extents));
            for k in 0..8 {
                let sg = Vec3::new(if k & 1 == 0 { -1.0 } else { 1.0 }, if k & 2 == 0 { -1.0 } else { 1.0 }, if k & 4 == 0 { -1.0 } else { 1.0 });
                r = r.max(t.transform_point(c + h * sg).distance(piv));
            }
        }
        (piv, r + 0.3)
    };
    let (gun_sw, launch_sw, laser_sw) = (swing(false, laser), swing(true, laser), swing(true, true));
    // (What's on the hull, by 2 m cell, to look along a line quickly.)
    let cell = |p: Vec3| (p / 2.0).floor().as_ivec3();
    let mut grid: std::collections::HashMap<IVec3, Vec<usize>> = std::collections::HashMap::new();
    let mut big = Vec::new();
    for (i, (lo, hi)) in boxes.iter().enumerate() {
        let (a, b) = (cell(*lo), cell(*hi));
        if (b - a).max_element() > 16 {
            big.push(i);
            continue;
        }
        for x in a.x..=b.x {
            for y in a.y..=b.y {
                for z in a.z..=b.z {
                    grid.entry(IVec3::new(x, y, z)).or_default().push(i);
                }
            }
        }
    }
    let crosses = |a: Vec3, b: Vec3| -> bool {
        let n = ((b - a).length() / 1.0).ceil().max(1.0) as i32;
        let mut seen = std::collections::HashSet::new();
        for k in 0..=n {
            let c = cell(a.lerp(b, k as f32 / n as f32));
            if !seen.insert(c) {
                continue;
            }
            if grid.get(&c).is_some_and(|l| l.iter().any(|&i| seg_tri(a, b, &skin[i]))) {
                return true;
            }
        }
        big.iter().any(|&i| seg_tri(a, b, &skin[i]))
    };
    let in_room = |p: Vec3, pad: f32| built.cuts.iter().any(|(lo, hi)| p.cmpgt(*lo - pad).all() && p.cmplt(*hi + pad).all());
    let fits = |m: &Mount, (piv, r): (Vec3, f32), taken: &[(Vec3, f32)]| -> bool {
        let o = m.at + m.rot * piv;
        if built.hull.inside(o, 0.0) || taken.iter().any(|(q, rq)| q.distance(o) < r + rq + 0.5) {
            return false;
        }
        // (Clear of the docking collars and what lies alongside them.)
        if built.locks.iter().any(|(_, face, out)| out.x * m.up.x > 0.1 && (o.z - face.z).abs() < r + 10.0 && (o - *face).dot(*out) > -r - 3.0) {
            return false;
        }
        // Its base and the foot of its head, round it.
        let rb = (0.9 * s).min(r);
        for k in 0..12 {
            let a = k as f32 * TAU / 12.0;
            for (h, f) in [(-0.2, 1.0), (0.05, 1.0), (piv.y * 0.5, 1.0), (piv.y * 0.5, 0.5)] {
                if in_room(m.at + m.rot * Vec3::new(a.cos() * rb * f, h, a.sin() * rb * f), 0.3) {
                    return false;
                }
            }
        }
        // Everywhere its gun can reach.
        for k in 0..16 {
            let yaw = k as f32 * TAU / 16.0;
            for e in [DEPRESS, 0.2, 0.5, 0.9, 1.3, FRAC_PI_2] {
                let d = Vec3::new(e.cos() * yaw.sin(), e.sin(), -e.cos() * yaw.cos());
                for f in [0.4, 0.75, 1.0] {
                    let p = o + m.rot * (d * r * f);
                    if in_room(p, 0.4) || (e >= 0.3 && built.hull.inside(p, 0.0)) {
                        return false;
                    }
                }
                if crosses(o, o + m.rot * (d * r)) {
                    return false;
                }
            }
        }
        true
    };
    let body = body_of(built);
    let settle = |m: Mount, sw: (Vec3, f32), taken: &[(Vec3, f32)], slide: bool| -> Option<Mount> {
        if m.fixed || fits(&m, sw, taken) {
            return Some(m);
        }
        let body = body.filter(|_| slide && m.seed.is_finite())?;
        let (z0, z1) = body.z_range();
        let len = z1 - z0;
        let (z, th) = (m.seed.x, m.seed.y);
        // (Near where it was meant to be first, on the same line along the
        // hull (a turret meant for the spine stays on the centreline); then
        // further round.)
        for (span, turns) in [(0.25f32, &[0.0f32, 0.15, -0.15, 0.3, -0.3][..]), (0.4, &[0.5, -0.5, 0.75, -0.75, 1.0, -1.0][..])] {
        for &dth in turns {
            for k in 0..((len * span / 1.5) as i32).max(4) {
                for sgn in [1.0f32, -1.0] {
                    let zz = z + sgn * k as f32 * 1.5;
                    if zz < z0 + len * 0.06 || zz > z1 - len * 0.06 {
                        continue;
                    }
                    let (p, n) = body.surface(zz, th + dth);
                    let c = Mount { seed: Vec2::new(zz, th + dth), ..Mount::new(p, n, false) };
                    if fits(&c, sw, taken) {
                        return Some(c);
                    }
                }
            }
        }
        }
        None
    };
    let mut taken: Vec<(Vec3, f32)> = Vec::new();
    let mut kept = Vec::new();
    let perched = !built.perches.is_empty();
    let (asked, dropped) = (mounts.len() + built.perches.len(), std::cell::Cell::new(0));
    for &(p, n) in &built.perches {
        let m = Mount::new(p, n, false);
        if fits(&m, gun_sw, &taken) {
            taken.push((m.at + m.rot * gun_sw.0, gun_sw.1));
            kept.push(m);
        } else {
            dropped.set(dropped.get() + 1);
        }
    }
    for m in mounts.drain(..) {
        // (Where the builder kept perches, a turret in the way on its back
        // isn't moved elsewhere: the perches are its place.)
        let slide = !(perched && m.up.y > 0.7);
        let span = built.perches.iter().fold((f32::MAX, f32::MIN), |(a, b), (p, _)| (a.min(p.z - 20.0), b.max(p.z + 20.0)));
        if !slide && !m.fixed && m.at.z > span.0 && m.at.z < span.1 {
            dropped.set(dropped.get() + 1);
            continue;
        }
        match settle(m, gun_sw, &taken, slide) {
            Some(m) => {
                if !m.fixed {
                    taken.push((m.at + m.rot * gun_sw.0, gun_sw.1));
                }
                kept.push(m);
            }
            None => dropped.set(dropped.get() + 1),
        }
    }
    mounts = kept;
    let launcher = launcher.and_then(|m| settle(m, launch_sw, &taken, true));
    if let Some(m) = launcher.filter(|m| !m.fixed) {
        taken.push((m.at + m.rot * launch_sw.0, launch_sw.1));
    }
    let mut third = third.filter(|_| has_third).and_then(|m| settle(m, laser_sw, &taken, true));
    if std::env::var_os("BTF_HELMCHECK").is_some() || std::env::var_os("BTF_TURRETS").is_some() {
        eprintln!("TURRETFIT {}: {} of {} turrets fit, launcher {}", built.name, mounts.len(), asked, if launcher.is_some() { "fits" } else { "NONE" });
    }
    let _ = dropped;
    let mut launcher = launcher;
    for (m, second, laser) in mounts.iter_mut().map(|m| (m, false, laser)).chain(launcher.iter_mut().map(|m| (m, true, laser))).chain(third.iter_mut().map(|m| (m, true, true))) {
        let mut p = Parts { s, ..default() };
        model(&mut p, &kit, race, m.fixed, second, laser);
        m.pivot = p.pivot * s;
        m.muzzle = p.muzzle * s - m.pivot;
        // What stays put goes on the hull; a turret's head and gun are
        // their own pieces, to swing.
        let (mut head, mut head_lit, mut gun, mut gun_lit) = (Batches::default(), Batches::default(), Batches::default(), Batches::default());
        for (k, lit, mesh, mat, t) in p.list {
            match (k, m.fixed) {
                (Part::Base, _) | (_, true) => {
                    let t = Transform { translation: m.at + m.rot * t.translation, rotation: m.rot * t.rotation, scale: t.scale };
                    if lit {
                        x.glow(mesh, &mat, t);
                    } else {
                        x.add(mesh, &mat, t);
                    }
                }
                (Part::Head, false) => if lit { &mut head_lit } else { &mut head }.add(mesh, &mat, t),
                (Part::Gun, false) => if lit { &mut gun_lit } else { &mut gun }.add(mesh, &mat, Transform { translation: t.translation - m.pivot, ..t }),
            }
        }
        if !m.fixed {
            // Where its gun can go without touching the ship, and what's
            // round it that it mustn't shoot through.
            let o = m.at + m.rot * m.pivot;
            let round: Vec<[Vec3; 3]> = skin.iter().zip(&boxes).filter(|(_, (lo, hi))| o.clamp(*lo, *hi).distance(o) < 30.0).map(|(t, _)| *t).collect();
            let f = floors(m, &built.hull, &round, s);
            m.pitch = floor_at(&f, 0.0);
            near.push(round);
            floor.push(f);
            let h = cx.c.spawn((Transform::from_translation(m.at).with_rotation(m.rot), Visibility::default(), crate::ship::HullPart, ChildOf(built.root))).id();
            let g = cx.c.spawn((Transform::from_translation(m.pivot).with_rotation(Quat::from_rotation_x(m.pitch)), Visibility::default(), crate::ship::HullPart, ChildOf(h))).id();
            finish(cx, h, head, true);
            finish(cx, h, head_lit, false);
            finish(cx, g, gun, true);
            finish(cx, g, gun_lit, false);
            (m.head, m.gun) = (Some(h), Some(g));
        } else {
            floor.push(Vec::new());
            near.push(Vec::new());
        }
    }
    // (The third's tables came last.)
    let (floor3, near3) = if third.is_some() { (floor.pop().unwrap_or_default(), near.pop().unwrap_or_default()) } else { (Vec::new(), Vec::new()) };
    x.finish(cx, false);
    // Hit spheres down the main body, so shots hit the hull and not the
    // space round a long ship.
    let mut longest = 0.0f32;
    for v in built.hull.vols.iter() {
        let (z0, z1) = v.z_range();
        longest = longest.max(z1 - z0);
        let mut z = z0;
        while z < z1 {
            let Some(k) = v.at(z) else { break };
            let r = k.rx.max(k.ry).max(1.0);
            cx.c.spawn((HitSphere { radius: r * 1.05, owner: built.root }, HullSphere, Transform::from_xyz(v.cx, k.cy, z), Visibility::default(), ChildOf(built.root)));
            z += r.max(1.5);
        }
    }
    let hp = toughness(class);
    let shield = if race == Race::Tessari { hp * 0.4 } else { 0.0 };
    let slew = match class {
        Class::Fighter | Class::Bomber | Class::Runabout | Class::Small => 3.0,
        Class::Cargo => 1.8,
        Class::Warship => 1.3,
        Class::Big => 1.0,
        Class::Station => 0.8,
    };
    let (lo, hi) = built.hull.bounds();
    cx.c.entity(built.root).insert((
        Health::new(hp),
        Defence { race, shield, shield_max: shield, since_hit: 99.0, radius: longest * 0.55, disabled: false },
        Arms {
            race,
            laser,
            mounts,
            launcher,
            cool: 0.0,
            cool2: 0.0,
            next: 0,
            auto: false,
            slew,
            hull: built.hull.clone(),
            reach: (hi - lo).length(),
            floor,
            near,
            occ,
            third,
            cool3: 0.0,
            floor3,
            near3,
            big: matches!(class, Class::Cargo | Class::Warship | Class::Big | Class::Station),
            target: None,
            pip: None,
            scale: s,
        },
    ));
}

/// Where the guns go: forward guns low on the bow for small craft, turrets
/// along the spine, belly and flanks of anything bigger, clear of the
/// docking collars; and the secondary's launcher, a fixed tube on a small
/// craft's belly or a turret on a bigger one's back.
fn body_of(built: &Built) -> Option<&super::hull::Volume> {
    built.hull.vols.iter().filter(|v| v.cx == 0.0).max_by(|a, b| {
        let (a0, a1) = a.z_range();
        let (b0, b1) = b.z_range();
        (a1 - a0).total_cmp(&(b1 - b0))
    })
}

fn place(built: &Built, class: Class) -> (Vec<Mount>, Option<Mount>, Option<Mount>) {
    let Some(body) = body_of(built) else {
        return (Vec::new(), None, None);
    };
    let (z0, z1) = body.z_range();
    let len = z1 - z0;
    let at = |z: f32, th: f32, fixed: bool| {
        let (p, n) = body.surface(z, th);
        Mount { seed: Vec2::new(z, th), ..Mount::new(p, n, fixed) }
    };
    let on = |f: f32, th: f32, fixed: bool| at(z0 + len * f, th, fixed);
    // Flank mounts slide along the hull, clear of every collar on that side.
    let clear = |f: f32, th: f32| -> Mount {
        let z = z0 + len * f;
        let free = |m: &Mount| !built.locks.iter().any(|(_, face, out)| out.x * m.up.x > 0.3 && (m.at.z - face.z).abs() < 9.0);
        for k in 0..60 {
            let dz = (k / 2) as f32 * 2.0 * if k % 2 == 0 { 1.0 } else { -1.0 };
            let z = (z + dz).clamp(z0 + len * 0.08, z1 - len * 0.08);
            let m = at(z, th, false);
            if free(&m) {
                return m;
            }
        }
        at(z, th, false)
    };
    let (top, bottom, port, stbd) = (FRAC_PI_2, -FRAC_PI_2, PI, 0.0);
    let mut v = Vec::new();
    let launcher;
    match class {
        Class::Fighter | Class::Small => {
            v.push(on(0.28, bottom + 0.55, true));
            v.push(on(0.28, bottom - 0.55, true));
            launcher = on(0.42, bottom, true);
        }
        Class::Bomber => {
            v.push(on(0.26, bottom + 0.5, true));
            v.push(on(0.26, bottom - 0.5, true));
            v.push(on(0.62, top, false));
            launcher = on(0.42, bottom, true);
        }
        Class::Runabout => {
            v.push(on(0.25, bottom, true));
            v.push(on(0.7, top, false));
            launcher = on(0.45, top, false);
        }
        Class::Cargo => {
            for f in [0.18, 0.82] {
                v.push(on(f, top, false));
            }
            v.push(on(0.5, bottom, false));
            // (Every way covered: a gun on each flank.)
            v.push(clear(0.5, port));
            v.push(clear(0.5, stbd));
            launcher = on(0.5, top, false);
        }
        Class::Warship => {
            for f in [0.18, 0.3, 0.72, 0.84] {
                v.push(on(f, top, false));
            }
            for f in [0.25, 0.55, 0.8] {
                v.push(clear(f, port));
                v.push(clear(f, stbd));
            }
            for f in [0.35, 0.65] {
                v.push(on(f, bottom, false));
            }
            launcher = on(0.45, top, false);
        }
        Class::Big => {
            for f in [0.15, 0.5, 0.85] {
                v.push(on(f, top, false));
                v.push(on(f, bottom, false));
            }
            for f in [0.3, 0.7] {
                v.push(clear(f, port + 0.6));
                v.push(clear(f, stbd - 0.6));
            }
            launcher = on(0.32, top, false);
        }
        Class::Station => {
            for f in [0.12, 0.38, 0.62, 0.88] {
                v.push(on(f, top, false));
                v.push(on(f, bottom, false));
            }
            launcher = on(0.25, top, false);
        }
    }
    // A third weapon's turret on the biggest (if their race carries one).
    let third = match class {
        Class::Warship => Some(on(0.6, top, false)),
        Class::Big => Some(on(0.68, top, false)),
        Class::Station => Some(on(0.5, top, false)),
        _ => None,
    };
    (v, Some(launcher), third)
}

/// Which piece of a gun a part belongs to.
#[derive(Clone, Copy, PartialEq)]
enum Part {
    /// Fixed to the hull.
    Base,
    /// The head that turns on it.
    Head,
    /// The gun that lifts in the head.
    Gun,
}

/// A gun's parts in its mount's frame (Y up off the hull, -Z its line of
/// fire at rest), positions in units of its scale `s`; where its gun
/// pivots and where its muzzle is, in the same units.
#[derive(Default)]
struct Parts {
    s: f32,
    list: Vec<(Part, bool, Mesh, Handle<StandardMaterial>, Transform)>,
    pivot: Vec3,
    muzzle: Vec3,
}

impl Parts {
    fn put(&mut self, k: Part, lit: bool, mesh: impl Into<Mesh>, mat: &Handle<StandardMaterial>, p: Vec3, r: Quat, scale: Vec3) {
        self.list.push((k, lit, mesh.into(), mat.clone(), Transform::from_translation(p * self.s).with_rotation(r).with_scale(scale)));
    }
    fn add(&mut self, k: Part, mesh: impl Into<Mesh>, mat: &Handle<StandardMaterial>, p: Vec3, r: Quat) {
        self.put(k, false, mesh, mat, p, r, Vec3::ONE);
    }
    fn glow(&mut self, k: Part, mesh: impl Into<Mesh>, mat: &Handle<StandardMaterial>, p: Vec3, r: Quat) {
        self.put(k, true, mesh, mat, p, r, Vec3::ONE);
    }
    /// The open end of a barrel of radius `r` whose mouth is at `p` (both
    /// in units), facing -Z: a black bore sunk into it, a thin lip round it.
    fn bore(&mut self, k: Part, kit: &Kit, p: Vec3, r: f32) {
        let s = self.s;
        let deep = (r * 3.0).min(0.4);
        self.add(k, Cylinder::new(r * 0.72 * s, deep * s), &kit.bore, p + Vec3::new(0.0, 0.0, deep * 0.5 - 0.004), along());
        self.add(k, Circle::new(r * 0.72 * s), &kit.bore, p + Vec3::new(0.0, 0.0, -0.006), Quat::from_rotation_y(PI));
    }
}

/// The race's gun (or, `second`, its launcher for the secondary).
fn model(p: &mut Parts, kit: &Kit, race: Race, fixed: bool, second: bool, laser: bool) {
    use Part::*;
    let s = p.s;
    let (id, fwd) = (Quat::IDENTITY, along()); // upright; a cylinder laid along Z
    let v = Vec3::new;
    if second {
        // A launcher: a squat turning drum, and on it the race's rack,
        // tubes open forward.
        p.add(Base, Cylinder::new(0.6 * s, 0.25 * s), &kit.hull_dark, v(0.0, 0.1, 0.0), id);
        p.pivot = v(0.0, 0.7, 0.0);
        if !fixed {
            p.add(Head, Cylinder::new(0.5 * s, 0.4 * s), &kit.hull, v(0.0, 0.35, 0.0), id);
        }
        match race {
            Race::Human if laser => {
                // Twin laser emitters: a housing, two short shrouded barrels,
                // red lenses at their mouths.
                p.add(Gun, Cuboid::new(1.2 * s, 0.6 * s, 1.3 * s), &kit.hull_dark, v(0.0, 0.75, 0.0), id);
                for o in [-0.32f32, 0.32] {
                    p.add(Gun, Cylinder::new(0.2 * s, 1.1 * s), &kit.metal, v(o, 0.75, -1.1), fwd);
                    p.add(Gun, Cylinder::new(0.26 * s, 0.2 * s), &kit.accent, v(o, 0.75, -1.55), fwd);
                    p.glow(Gun, Circle::new(0.15 * s), &kit.red, v(o, 0.75, -1.66), Quat::from_rotation_y(PI));
                }
                p.muzzle = v(0.0, 0.75, -1.7);
            }
            Race::Human => {
                p.add(Gun, Cuboid::new(1.3 * s, 0.7 * s, 1.5 * s), &kit.accent, v(0.0, 0.75, 0.0), id);
                for (i, j) in [(-1.0f32, 0.0f32), (1.0, 0.0), (-1.0, 1.0), (1.0, 1.0), (0.0, 0.0), (0.0, 1.0)] {
                    p.add(Gun, Cylinder::new(0.14 * s, 0.1 * s), &kit.metal, v(i * 0.38, 0.6 + j * 0.3, -0.76), fwd);
                    p.bore(Gun, kit, v(i * 0.38, 0.6 + j * 0.3, -0.81), 0.14);
                }
                p.muzzle = v(0.0, 0.75, -0.9);
            }
            Race::Tessari => {
                // A gold cradle, the sunburst's ring held up in it.
                p.add(Gun, Sphere::new(0.45 * s).mesh().uv(16, 8), &kit.hull, v(0.0, 0.7, 0.1), id);
                p.add(Gun, Torus::new(0.4 * s, 0.5 * s), &kit.accent, v(0.0, 0.8, -0.6), fwd);
                p.glow(Gun, Circle::new(0.4 * s), &kit.glow, v(0.0, 0.8, -0.62), Quat::from_rotation_y(PI));
                p.muzzle = v(0.0, 0.8, -0.8);
            }
            Race::Vorr => {
                // A flak mortar: one fat stub of a barrel.
                p.add(Gun, Cuboid::new(1.2 * s, 0.8 * s, 1.2 * s), &kit.hull_dark, v(0.0, 0.7, 0.2), id);
                p.add(Gun, Cylinder::new(0.42 * s, 1.4 * s), &kit.metal, v(0.0, 0.8, -0.9), fwd);
                p.add(Gun, Cylinder::new(0.55 * s, 0.3 * s), &kit.accent, v(0.0, 0.8, -1.5), fwd);
                p.bore(Gun, kit, v(0.0, 0.8, -1.65), 0.42);
                p.muzzle = v(0.0, 0.8, -1.7);
            }
            Race::Ixil => {
                // A swollen sac, its pores lit.
                p.put(Gun, false, Sphere::new(0.6 * s).mesh().uv(12, 8), &kit.hull_dark, v(0.0, 0.75, 0.0), id, Vec3::new(1.0, 0.8, 1.3));
                for k in 0..5 {
                    let a = k as f32 * 1.25;
                    p.glow(Gun, Sphere::new(0.1 * s).mesh().ico(1).unwrap(), &kit.glow, v(a.cos() * 0.25, 0.75 + a.sin() * 0.2, -0.72), id);
                }
                p.muzzle = v(0.0, 0.75, -0.9);
            }
            Race::Oruun => {
                // The mine drum, on its side, a hatch forward.
                p.add(Gun, Cylinder::new(0.5 * s, 1.2 * s), &kit.accent, v(0.0, 0.8, 0.0), Quat::from_rotation_z(FRAC_PI_2));
                p.add(Gun, Cuboid::new(0.7 * s, 0.6 * s, 0.3 * s), &kit.hull_dark, v(0.0, 0.8, -0.55), id);
                p.muzzle = v(0.0, 0.8, -0.8);
            }
            Race::Silent | Race::Ancient => {
                // A bigger eye, lidded in stone.
                p.add(Gun, Torus::new(0.4 * s, 0.6 * s), &kit.hull_dark, v(0.0, 0.75, -0.2), fwd);
                p.glow(Gun, Sphere::new(0.38 * s).mesh().uv(12, 8), &kit.floor_glow, v(0.0, 0.75, -0.1), id);
                p.muzzle = v(0.0, 0.75, -0.7);
            }
        }
        if fixed {
            // (Under a small craft's belly: no drum, the rack straight on.)
            p.list.retain(|(k, ..)| *k != Base);
            for e in &mut p.list {
                e.4.translation.y -= 0.45 * s;
            }
            p.muzzle.y -= 0.45;
        }
        return;
    }
    match race {
        Race::Human => {
            // A squared-off turret with twin barrels; fixed guns are a shrouded barrel.
            if fixed {
                p.add(Base, Cuboid::new(0.5 * s, 0.4 * s, 1.6 * s), &kit.hull_dark, v(0.0, 0.1, 0.0), id);
                p.add(Base, Cylinder::new(0.09 * s, 2.2 * s), &kit.metal, v(0.0, 0.1, -1.6), fwd);
                p.bore(Base, kit, v(0.0, 0.1, -2.7), 0.09);
                p.muzzle = v(0.0, 0.1, -2.7);
            } else {
                p.add(Base, Cylinder::new(0.75 * s, 0.3 * s), &kit.hull_dark, v(0.0, 0.1, 0.0), id);
                p.add(Head, Cuboid::new(1.1 * s, 0.55 * s, 1.3 * s), &kit.hull, v(0.0, 0.5, 0.1), id);
                // A missile box behind it: six tubes.
                p.add(Head, Cuboid::new(0.9 * s, 0.6 * s, 0.7 * s), &kit.accent, v(0.0, 0.45, 1.25), id);
                p.pivot = v(0.0, 0.55, 0.0);
                p.add(Gun, Cuboid::new(0.8 * s, 0.32 * s, 0.4 * s), &kit.hull_dark, v(0.0, 0.55, -0.6), id);
                for o in [-0.25f32, 0.25] {
                    p.add(Gun, Cylinder::new(0.08 * s, 1.8 * s), &kit.metal, v(o, 0.55, -1.5), fwd);
                    p.bore(Gun, kit, v(o, 0.55, -2.4), 0.08);
                }
                p.muzzle = v(0.0, 0.55, -2.4);
            }
        }
        Race::Tessari => {
            // A pearl dome on a gold collar, and in it a pearl cradle
            // holding up a gold ring, its light filling it: the lance
            // leaves through the ring.
            p.add(Base, Torus::new(0.45 * s, 0.6 * s), &kit.accent, v(0.0, 0.05, 0.0), id);
            p.add(if fixed { Base } else { Head }, Sphere::new(0.55 * s).mesh().uv(16, 8), &kit.hull, Vec3::ZERO, id);
            p.pivot = v(0.0, 0.55, 0.0);
            p.add(Gun, Sphere::new(0.38 * s).mesh().uv(16, 8), &kit.hull, v(0.0, 0.55, 0.05), id);
            p.add(Gun, Torus::new(0.3 * s, 0.4 * s), &kit.accent, v(0.0, 0.62, -0.45), fwd);
            p.glow(Gun, Circle::new(0.3 * s), &kit.glow, v(0.0, 0.62, -0.47), Quat::from_rotation_y(PI));
            p.muzzle = v(0.0, 0.62, -0.6);
        }
        Race::Vorr => {
            // A low, sloped armoured box on a ring, two stubby barrels in a
            // mantlet, blast-shrouded at the mouths: plain, heavy, sensible.
            p.add(Base, Cylinder::new(0.8 * s, 0.25 * s), &kit.hull_dark, v(0.0, 0.1, 0.0), id);
            p.add(Head, Cuboid::new(1.3 * s, 0.55 * s, 1.5 * s), &kit.hull_dark, v(0.0, 0.42, 0.1), id);
            p.add(Head, Cuboid::new(1.1 * s, 0.2 * s, 0.6 * s), &kit.accent, v(0.0, 0.75, 0.45), id);
            p.pivot = v(0.0, 0.45, -0.4);
            p.add(Gun, Cuboid::new(0.9 * s, 0.45 * s, 0.35 * s), &kit.metal, v(0.0, 0.45, -0.75), id);
            for o in [-0.22f32, 0.22] {
                p.add(Gun, Cylinder::new(0.12 * s, 1.3 * s), &kit.metal, v(o, 0.45, -1.5), fwd);
                p.add(Gun, Cylinder::new(0.17 * s, 0.3 * s), &kit.hull_dark, v(o, 0.45, -2.1), fwd);
                p.bore(Gun, kit, v(o, 0.45, -2.26), 0.11);
            }
            p.muzzle = v(0.0, 0.45, -2.3);
        }
        Race::Ixil => {
            // A swollen bulb with a glowing mouth and two feelers.
            p.add(Base, Cylinder::new(0.35 * s, 0.3 * s), &kit.hull, v(0.0, 0.1, 0.0), id);
            p.pivot = v(0.0, 0.3, 0.0);
            p.put(Gun, false, Sphere::new(0.7 * s).mesh().uv(12, 8), &kit.hull_dark, v(0.0, 0.3, 0.0), id, Vec3::new(1.0, 0.8, 1.4));
            p.glow(Gun, Sphere::new(0.25 * s).mesh().uv(10, 6), &kit.glow, v(0.0, 0.4, -0.9), id);
            for o in [-1.0f32, 1.0] {
                let a = v(o * 0.4, 0.45, -0.5);
                let b = v(o * 0.7, 0.65, -1.8);
                p.add(Gun, Cone { radius: 0.08 * s, height: (b - a).length() * s }.mesh().resolution(5).build(), &kit.hull, (a + b) * 0.5, Quat::from_rotation_arc(Vec3::Y, (b - a).normalize()));
            }
            p.muzzle = v(0.0, 0.4, -1.15);
        }
        Race::Oruun => {
            // A drum turret: a squat cylinder in a ring, the caster's two
            // electrode horns forward, a mine drum on its back.
            p.add(Base, Cylinder::new(0.7 * s, 0.5 * s), &kit.hull_dark, v(0.0, 0.2, 0.0), id);
            p.add(Base, Torus::new(0.7 * s, 0.82 * s), &kit.accent, v(0.0, 0.45, 0.0), id);
            p.add(Head, Cylinder::new(0.45 * s, 0.7 * s), &kit.hull, v(0.0, 0.75, 0.0), id);
            if !fixed {
                p.add(Head, Cylinder::new(0.3 * s, 0.6 * s), &kit.accent, v(0.0, 0.85, 0.75), Quat::from_rotation_z(FRAC_PI_2));
            }
            p.pivot = v(0.0, 0.8, 0.0);
            for o in [-1.0f32, 1.0] {
                p.add(Gun, Cylinder::new(0.07 * s, 1.6 * s), &kit.metal, v(o * 0.22, 0.8, -1.1), fwd);
                p.glow(Gun, Sphere::new(0.1 * s).mesh().ico(1).unwrap(), &kit.glow, v(o * 0.22, 0.8, -1.9), id);
            }
            p.muzzle = v(0.0, 0.8, -2.0);
        }
        Race::Silent | Race::Ancient => {
            // A dark rim round an eye that turns to look, a short stone
            // snout the way it looks.
            let (rim, eye) = if race == Race::Silent { (&kit.hull_dark, &kit.glow) } else { (&kit.hull_dark, &kit.floor_glow) };
            p.add(Base, Torus::new(0.55 * s, 0.8 * s), rim, v(0.0, 0.1, 0.0), id);
            p.pivot = v(0.0, 0.25, 0.0);
            p.put(Gun, true, Sphere::new(0.45 * s).mesh().uv(12, 8), eye, v(0.0, 0.25, 0.0), id, Vec3::new(1.0, 0.75, 1.0));
            p.add(Gun, Cylinder::new(0.16 * s, 0.7 * s), rim, v(0.0, 0.25, -0.6), fwd);
            p.glow(Gun, Circle::new(0.12 * s), eye, v(0.0, 0.25, -0.96), Quat::from_rotation_y(PI));
            p.muzzle = v(0.0, 0.25, -1.0);
        }
    }
}

/// Your guns, while you fly a fleet craft: left mouse the primary, B the
/// secondary, T to let the turrets choose their own targets.
///
/// Every turret swings to where you're looking (the middle of your view,
/// 1.5 km out; flying on a screen, what the bow camera sees there), as fast
/// as it can turn, and only fires once it's on it, it can bear that way,
/// and nothing of its own hull is in the way. Fixed guns fire down the
/// nose, turning in their mounts a little. Set loose (T), each turret takes
/// the nearest thing out to kill you that it can see and fires on it alone.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn fire_control(
    mut commands: Commands,
    time: Res<Time>,
    (keys, mouse): (Res<ButtonInput<KeyCode>>, Res<ButtonInput<MouseButton>>),
    controls: Res<Controls>,
    (bullets, aa, threats, drone_marks): (Option<Res<BulletAssets>>, Option<Res<ArmsAssets>>, Res<Threats>, Res<DroneMarks>),
    mut sfx: ResMut<SfxQueue>,
    player: Single<(&Player, &ChildOf)>,
    camera: Single<&GlobalTransform, With<PlayerCamera>>,
    is_ship: Query<(), With<Ship>>,
    parents: Query<&ChildOf>,
    mut armed: Query<(Entity, &mut Arms, &Ship, &GlobalTransform, Option<&Defence>)>,
    screens: Query<(&super::plan::FeedScreen, &GlobalTransform)>,
    feed: Query<(&GlobalTransform, &Camera, &Projection), With<super::BowCam>>,
    mut pose: Query<&mut Transform, Without<Ship>>,
    ports: Query<&crate::docking::DockingPort>,
) {
    let dt = time.delta_secs();
    for (_, mut a, ..) in &mut armed {
        a.cool = (a.cool - dt).max(0.0);
        a.cool2 = (a.cool2 - dt).max(0.0);
        a.cool3 = (a.cool3 - dt).max(0.0);
        for m in &mut a.mounts {
            m.cool = (m.cool - dt).max(0.0);
        }
    }
    let (p, parent) = *player;
    let (Some(bullets), Some(aa)) = (bullets, aa) else { return };
    // The ship you're flying, and any ship whose turrets you've set loose
    // (they keep at it when you leave the seat).
    let at_helm = p.mode == Mode::Piloting && !controls.scripted && controls.grabbed;
    let piloted = if at_helm { vessel_of(parent.parent(), &is_ship, &parents) } else { None };
    let busy: Vec<Entity> = armed.iter().filter(|(e, a, ..)| a.auto || Some(*e) == piloted).map(|(e, ..)| e).collect();
    for vessel in busy {
        let Ok((e, mut arms, ship, gt, def)) = armed.get_mut(vessel) else { continue };
        // (Docked at a collar, ship to ship, it can still fight; set down
        // in a hangar or on a pad, it can't.)
        let berthed = ship.docked && !parents.get(e).ok().and_then(|p| ports.get(p.parent()).ok()).is_some_and(|p| p.entry.is_some() && !p.landing);
        if berthed || arms.mounts.is_empty() || def.is_some_and(|d| d.disabled) {
            continue;
        }
        let yours = Some(e) == piloted;
        // (At a station, not the helm: the turrets (and the laser turret)
        // are yours; the fixed guns, the launcher and T stay the pilot's.)
        let gunner = yours && p.station;
        if yours && !gunner && keys.just_pressed(KeyCode::KeyT) {
            arms.auto = !arms.auto;
        }
        let lag = ship.vel * dt;
        let (eye, ahead) = (camera.translation(), camera.forward().as_vec3());
        let shown = if controls.external || !yours {
            None
        } else {
            feed.iter().find(|(_, c, _)| c.is_active).and_then(|(cg, _, proj)| {
                let fov = if let Projection::Perspective(p) = proj { p.fov } else { 0.73 };
                super::plan::through_screen(eye, ahead, screens.iter().map(|(s, g)| (*s, *g)), cg, fov)
            })
        };
        let bore = gt.translation() + gt.forward().as_vec3() * 1500.0 + lag;
        // (Nobody at the sight: turrets with nothing to shoot face front.)
        let sight = yours.then(|| shown.unwrap_or(eye + ahead * 1500.0) + lag);
        let look = sight.unwrap_or(bore);
        let marks: Vec<(Vec3, Vec3, f32)> = threats.0.iter().chain(drone_marks.0.iter()).copied().collect();
        // Big ships: lock a target (Z; again for the next one nearest your
        // sight; shift-Z lets go). Every gun that can bear fires on it, led,
        // wherever you're looking: you needn't see it past your own hull.
        let near_mark = |tp: Vec3| marks.iter().filter(|m| m.0.distance(tp) < 150.0 + m.2).min_by(|a, b| a.0.distance(tp).total_cmp(&b.0.distance(tp))).copied();
        arms.target = arms.target.and_then(near_mark).map(|m| m.0);
        // Z: lock whatever's nearest the reticle. Comma and full stop step
        // to the next target round from it (by how far off the reticle),
        // shift-Z lets go.
        if yours {
            let shift = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
            let mut by: Vec<(Vec3, Vec3, f32)> = marks.iter().filter(|m| m.0.distance(eye) < 6000.0).copied().collect();
            let toward = |m: &(Vec3, Vec3, f32)| (m.0 - eye).normalize_or_zero().dot(ahead);
            by.sort_by(|a, b| toward(b).total_cmp(&toward(a)));
            let cur = arms.target.and_then(|t| by.iter().position(|m| m.0 == t));
            if keys.just_pressed(KeyCode::KeyZ) {
                arms.target = if shift { None } else { by.first().map(|m| m.0) };
            } else if !by.is_empty() && (keys.just_pressed(KeyCode::Period) || keys.just_pressed(KeyCode::Comma)) {
                let k = by.len();
                let i = match (cur, keys.just_pressed(KeyCode::Period)) {
                    (None, _) => 0,
                    (Some(i), true) => (i + 1) % k,
                    (Some(i), false) => (i + k - 1) % k,
                };
                arms.target = Some(by[i].0);
            }
        }
        let locked = if yours { arms.target.and_then(near_mark) } else { None };
        let look = match locked {
            Some((at, vel, _)) => at + (vel - ship.vel) * (at.distance(gt.translation()) / shot_speed(arms.race)) + lag,
            None => look,
        };
        let nose = gt.forward().as_vec3();
        let inv = gt.affine().inverse();
        let to_ship = |w: Vec3| inv.transform_point3(w);
        let look_l = to_ship(look);
        let rest = |m: &Mount| m.at + m.rot * (m.pivot + Vec3::new(0.0, 0.0, -200.0));
        // A fixed gun turns in its mount a little; past that, it fires down the nose.
        let fixed_aim = |m: &Mount| -> Vec3 {
            let from = gt.transform_point(m.muzzle_at());
            if (look - from).normalize_or_zero().dot(nose) > 0.978 {
                look
            } else {
                bore
            }
        };
        let race = arms.race;
        let (pt, st) = timing(race);
        let speed = shot_speed(race);
        // How much its shots draw out into lines (lasers) or stay short
        // dashes and blobs (slugs, shells, plasma).
        let streak = match race {
            Race::Human => 0.22,
            Race::Tessari => 0.5,
            Race::Vorr => 0.12,
            Race::Ixil => 0.0,
            Race::Oruun => 1.0,
            Race::Silent => 1.3,
            Race::Ancient => 0.3,
        };
        // (How far a turret looks for something to shoot on its own.)
        let range = (speed * 2.0f32).clamp(900.0, 2400.0);
        let reach = arms.reach;
        // The secondary's shots, and how far its launcher reaches on its own
        // (slow mines and spheres only at what's close).
        let speed2 = match race {
            Race::Human => 280.0,
            Race::Tessari => 320.0,
            Race::Vorr => 520.0,
            Race::Ixil => 160.0,
            Race::Oruun => 110.0,
            Race::Silent => 3000.0,
            Race::Ancient => 90.0,
        };
        let range2 = (speed2 * 5.0f32).clamp(500.0, range);
        // The nearest mark a mount can bear on and see, led for shots this fast.
        let pick = |hull: &Hull, m: &Mount, speed: f32, range: f32| -> Option<Vec3> {
            let from = gt.transform_point(m.muzzle_at());
            marks
                .iter()
                .filter_map(|&(at, vel, size)| {
                    let d = at.distance(from);
                    if d > range + size {
                        return None;
                    }
                    let lead = at + (vel - ship.vel) * (d / speed);
                    let l = to_ship(lead);
                    let (_, pitch) = m.lay(l);
                    (pitch >= DEPRESS && clear_shot(hull, m.muzzle_at(), l, reach)).then_some((d, lead))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .map(|(_, w)| w)
        };
        let arms = &mut *arms;
        let (slew, auto, n) = (arms.slew, arms.auto, arms.mounts.len());
        let pose_of = |pose: &mut Query<&mut Transform, Without<Ship>>, m: &Mount| {
            if let Some(mut t) = m.head.and_then(|h| pose.get_mut(h).ok()) {
                t.rotation = m.rot * Quat::from_rotation_y(m.yaw);
            }
            if let Some(mut t) = m.gun.and_then(|g| pose.get_mut(g).ok()) {
                t.rotation = Quat::from_rotation_x(m.pitch);
            }
        };
        // Lay every turret: on its own mark if it's choosing them, on your
        // sight if not. Which of them could fire at your sight now, and which
        // fire on their own (at what).
        let mut ready = vec![false; n];
        let mut loose: Vec<(usize, Vec3)> = Vec::new();
        for (j, m) in arms.mounts.iter_mut().enumerate() {
            if m.fixed {
                ready[j] = yours && !gunner;
                continue;
            }
            let mark = if auto { pick(&arms.hull, m, speed, range) } else { None };
            let to = mark.map(to_ship).unwrap_or(if yours { look_l } else { rest(m) });
            let on = m.train(to, slew, dt, &arms.hull, reach, &arms.floor[j], &arms.near[j], &arms.occ);
            pose_of(&mut pose, m);
            match mark {
                Some(w) => {
                    if on && m.cool <= 0.0 {
                        m.cool = pt * n as f32;
                        loose.push((j, w));
                    }
                }
                None => ready[j] = on && yours,
            }
        }
        // Where the guns will hit, as they're laid: what can bear, or else
        // where they're all stuck pointing.
        arms.pip = yours.then(|| {
            let dist = (look - gt.translation()).length().clamp(60.0, 3000.0);
            let hit = |m: &Mount| {
                let from = gt.transform_point(m.muzzle_at());
                let dir = if m.fixed { (fixed_aim(m) - from).normalize_or(nose) } else { gt.rotation() * (m.rot * Quat::from_rotation_y(m.yaw) * Quat::from_rotation_x(m.pitch) * Vec3::NEG_Z) };
                from + dir * dist
            };
            let bear: Vec<Vec3> = arms.mounts.iter().enumerate().filter(|(j, _)| ready[*j]).map(|(_, m)| hit(m)).collect();
            if !bear.is_empty() {
                (bear.iter().sum::<Vec3>() / bear.len() as f32, true)
            } else {
                let all: Vec<Vec3> = arms.mounts.iter().map(hit).collect();
                (all.iter().sum::<Vec3>() / all.len().max(1) as f32, false)
            }
        });
        // The launcher lays itself on your sight too; set loose, a launcher
        // that turns picks its own mark like the turrets.
        let mut launcher_mark: Option<Vec3> = None;
        let launcher_on = match arms.launcher {
            Some(lm) if !lm.fixed => {
                let mark = if auto { pick(&arms.hull, &lm, speed2, range2) } else { None };
                let m = arms.launcher.as_mut().unwrap();
                let to = mark.map(to_ship).unwrap_or(if yours { look_l } else { rest(m) });
                let on = m.train(to, slew, dt, &arms.hull, reach, &arms.floor[n], &arms.near[n], &arms.occ);
                pose_of(&mut pose, m);
                launcher_mark = mark.filter(|_| on);
                on && mark.is_none()
            }
            Some(_) => true,
            None => false,
        };
        let shoot = |commands: &mut Commands, from: Vec3, dir: Vec3, speed: f32, dmg: f32, heavy: bool, blast: f32, scale: Vec3, mat: &Handle<StandardMaterial>| {
            // A flash at the gun that fired, riding with the ship, so you
            // can see where every shot comes from.
            let size = (scale.x * 2.5).clamp(0.25, 1.6);
            commands.spawn((Mesh3d(aa.ball.clone()), MeshMaterial3d(mat.clone()), Transform::from_translation(inv.transform_point3(from - lag)).with_scale(Vec3::splat(size)), NotShadowCaster, Flash(0.07), ChildOf(e)));
            let b = fire_carried(commands, &bullets, None, from, dir * speed, ship.vel, dmg, Some(e), heavy);
            let mut ec = commands.entity(b);
            ec.insert((MeshMaterial3d(mat.clone()), Transform::from_translation(from).looking_to(dir, if dir.y.abs() > 0.9 { Vec3::X } else { Vec3::Y }).with_scale(scale), Tracer(scale, streak, speed)));
            if blast > 0.0 {
                ec.insert(Blast(blast));
            }
        };
        let i = idx(race);
        let primary = |commands: &mut Commands, sfx: &mut SfxQueue, from: Vec3, dir: Vec3, src: GunRef| match race {
            Race::Human => {
                // Autocannon: a stream of small tracer slugs, a little spread.
                let t = time.elapsed_secs() * 97.0;
                let jitter = gt.rotation() * Vec3::new((t * 1.7).sin(), (t * 2.3).cos(), 0.0) * 0.004;
                shoot(commands, from, (dir + jitter).normalize(), speed, 2.2, false, 0.0, Vec3::new(0.07, 0.07, 1.2), &aa.round[i]);
                sfx.play_on(Sfx::Driver, from, 0.7, e);
            }
            Race::Tessari => {
                // A laser: a long thin line of gold, there almost at once.
                shoot(commands, from, dir, speed, 7.0, false, 0.0, Vec3::new(0.06, 0.06, 14.0), &aa.round[i]);
                sfx.play_on(Sfx::Laser, from, 1.0, e);
            }
            Race::Vorr => {
                // Shells: fat, slow, glowing red-hot.
                shoot(commands, from, dir, speed, 10.0, true, 6.0, Vec3::new(0.4, 0.4, 1.3), &aa.round[i]);
                sfx.play_on(Sfx::Cannon, from, 1.4, e);
            }
            Race::Ixil => {
                // Plasma: a slow round blob of green fire.
                shoot(commands, from, dir, speed, 7.0, true, 4.0, Vec3::splat(0.9), &aa.round[i]);
                sfx.play_on(Sfx::Plasma, from, 0.75, e);
            }
            Race::Oruun => {
                // An arc: a jagged bolt, two forks off it.
                for k in 0..3 {
                    let j = Vec3::new((k as f32 * 2.1).sin(), (k as f32 * 3.7).cos(), 0.0) * 0.006 * k as f32;
                    shoot(commands, from, (dir + gt.rotation() * j).normalize(), speed, if k == 0 { 4.0 } else { 1.5 }, false, 0.0, Vec3::new(0.07, 0.07, 7.0), &aa.round[i]);
                }
                sfx.play_on(Sfx::Arc, from, 1.0, e);
            }
            Race::Silent => {
                // The stare: a solid line of green from the eye to whatever
                // it rests on, held a moment.
                let inv = gt.affine().inverse();
                commands.spawn((
                    Mesh3d(aa.beam.clone()),
                    MeshMaterial3d(aa.round[i].clone()),
                    Transform::from_scale(Vec3::ZERO),
                    NotShadowCaster,
                    Beam { ship: e, gun: Some((src, Vec3::ZERO)), muzzle: inv.transform_point3(from - lag), dir: gt.rotation().inverse() * dir, t: 0.0, life: 0.55, tick: 0.0, spot: None, ghost: false, aim: (Vec3::ZERO, Vec3::NEG_Z) },
                    ChildOf(e),
                ));
                sfx.play_on(Sfx::Needle, from, 0.8, e);
            }
            Race::Ancient => {
                // The keening: a slow, heavy dart of their light.
                shoot(commands, from, dir, speed, 22.0, true, 3.0, Vec3::new(0.55, 0.55, 7.0), &aa.round[i]);
                sfx.play_on(Sfx::Keen, from, 0.9, e);
            }
        };
        if std::env::var_os("BTF_AUTO").is_some() && !loose.is_empty() {
            eprintln!("AUTOFIRE t={:.1} {:?} {} shots, {} marks", time.elapsed_secs(), e, loose.len(), marks.len());
        }
        // Turrets on their own marks.
        for (j, w) in loose {
            let from = gt.transform_point(arms.mounts[j].muzzle_at()) + lag;
            primary(&mut commands, &mut sfx, from, (w - from).normalize_or(nose), GunRef::Turret(j));
        }
        // Yours: the guns that can fire take turns. (A turret that can't bear
        // on where you look, or can't see it past the hull, holds its fire.)
        if yours && mouse.pressed(MouseButton::Left) && arms.big {
            // A big ship's broadside: every gun that bears, each at its own pace.
            for k in 0..n {
                if ready[k] && arms.mounts[k].cool <= 0.0 {
                    arms.mounts[k].cool = pt * 2.5;
                    let m = arms.mounts[k];
                    let from = gt.transform_point(m.muzzle_at()) + lag;
                    let to = if m.fixed { fixed_aim(&m) } else { look };
                    primary(&mut commands, &mut sfx, from, (to - from).normalize_or(nose), GunRef::Turret(k));
                }
            }
        } else if yours && mouse.pressed(MouseButton::Left) && arms.cool <= 0.0 {
            if let Some(k) = (0..n).map(|j| (arms.next + j) % n).find(|&j| ready[j]) {
                arms.cool = pt;
                arms.next = k + 1;
                let m = arms.mounts[k];
                let from = gt.transform_point(m.muzzle_at()) + lag;
                let to = if m.fixed { fixed_aim(&m) } else { look };
                primary(&mut commands, &mut sfx, from, (to - from).normalize_or(nose), GunRef::Turret(k));
            }
        }
        // Twin red lasers: two held beams from a gun's two emitters, that
        // stay on them as it turns.
        let scale = arms.scale;
        let twin_lasers = |commands: &mut Commands, sfx: &mut SfxQueue, from: Vec3, dir: Vec3, src: GunRef| {
            let inv = gt.affine().inverse();
            for o in [-1.0f32, 1.0] {
                commands.spawn((
                    Mesh3d(aa.beam.clone()),
                    MeshMaterial3d(aa.laser.clone()),
                    Transform::from_scale(Vec3::ZERO),
                    NotShadowCaster,
                    Beam { ship: e, gun: Some((src, Vec3::new(o * 0.32 * scale, 0.0, 0.0))), muzzle: inv.transform_point3(from - lag), dir: gt.rotation().inverse() * dir, t: 0.0, life: 0.7, tick: 0.0, spot: None, ghost: false, aim: (Vec3::ZERO, Vec3::NEG_Z) },
                    ChildOf(e),
                ));
            }
            sfx.play_on(Sfx::Laser, from, 1.2, e);
        };
        // The third weapon (lasers, R), on its own turret.
        if let Some(tm) = arms.third {
            let mark = if auto { pick(&arms.hull, &tm, 50000.0, range) } else { None };
            let m = arms.third.as_mut().unwrap();
            let to = mark.map(to_ship).unwrap_or(if yours { look_l } else { rest(m) });
            let on = m.train(to, slew, dt, &arms.hull, reach, &arms.floor3, &arms.near3, &arms.occ);
            pose_of(&mut pose, m);
            let m = *m;
            let want = match mark {
                Some(w) if on => Some(w),
                None if on && yours && keys.just_pressed(KeyCode::KeyR) => Some(look),
                _ => None,
            };
            if let Some(w) = want.filter(|_| arms.cool3 <= 0.0) {
                arms.cool3 = st;
                let from = gt.transform_point(m.muzzle_at()) + lag;
                twin_lasers(&mut commands, &mut sfx, from, (w - from).normalize_or(nose), GunRef::Third);
            }
        }
        let Some(lm) = arms.launcher else { continue };
        let fwd = gt.forward().as_vec3();
        let up = gt.up().as_vec3();
        let right = gt.right().as_vec3();
        let from = gt.transform_point(lm.muzzle_at()) + lag;
        let salvo = if let Some(w) = launcher_mark {
            // Set loose: at its own mark.
            (arms.cool2 <= 0.0).then_some(w)
        } else if yours && !gunner && keys.just_pressed(KeyCode::KeyB) && arms.cool2 <= 0.0 && launcher_on {
            Some(if lm.fixed { fixed_aim(&lm) } else { look })
        } else {
            None
        };
        if let Some(to) = salvo {
            arms.cool2 = st;
            if std::env::var_os("BTF_AUTO").is_some() && launcher_mark.is_some() {
                eprintln!("AUTOSECONDARY t={:.1} {:?}", time.elapsed_secs(), e);
            }
            let dir = (to - from).normalize_or(fwd);
            match race {
                Race::Human if arms.laser => twin_lasers(&mut commands, &mut sfx, from, dir, GunRef::Launcher),
                Race::Human => {
                    // A pair of Hammers out of the tubes.
                    for o in [-1.0f32, 1.0] {
                        shoot(&mut commands, from + right * o * 0.3, (dir + right * o * 0.01).normalize(), 280.0, 45.0, true, 10.0, Vec3::new(0.3, 0.3, 2.2), &aa.heavy[i]);
                    }
                    sfx.play_on(Sfx::Missile, from, 2.0, e);
                }
                Race::Tessari => {
                    shoot(&mut commands, from, dir, 320.0, 70.0, true, 16.0, Vec3::splat(1.4), &aa.heavy[i]);
                    sfx.play_on(Sfx::Burst, from, 1.6, e);
                }
                Race::Vorr => {
                    // Nine chunks of scrap in a cone.
                    for k in 0..9 {
                        let a = k as f32 * 2.4;
                        let spread = (right * a.cos() + up * a.sin()) * 0.07 * (k as f32 / 8.0).sqrt();
                        shoot(&mut commands, from, (dir + spread).normalize(), 520.0, 6.0, true, 5.0, Vec3::new(0.3, 0.3, 1.2), &aa.heavy[i]);
                    }
                    sfx.play_on(Sfx::Cannon, from, 3.0, e);
                }
                Race::Ixil => {
                    for k in 0..6 {
                        let a = k as f32 * 1.05;
                        let spread = (right * a.cos() + up * a.sin()) * 0.18;
                        shoot(&mut commands, from, (dir + spread).normalize(), 160.0, 16.0, true, 8.0, Vec3::splat(0.8), &aa.heavy[i]);
                    }
                    sfx.play_on(Sfx::Plasma, from, 1.5, e);
                }
                Race::Oruun => {
                    // Three tether mines: slow, heavy, a wide blast.
                    for o in [-1.0f32, 0.0, 1.0] {
                        shoot(&mut commands, from, (dir + right * o * 0.04).normalize(), 110.0, 90.0, true, 22.0, Vec3::splat(1.1), &aa.heavy[i]);
                    }
                    sfx.play_on(Sfx::Mine, from, 1.8, e);
                }
                Race::Silent => {
                    // The cut: what the sphere does to ships, on a smaller scale.
                    for k in 0..4 {
                        shoot(&mut commands, from + dir * k as f32 * 10.0, dir, 3000.0, 30.0, true, 6.0, Vec3::new(0.4, 0.4, 40.0), &aa.heavy[i]);
                    }
                    sfx.play_on(Sfx::Cut, from, 1.4, e);
                }
                Race::Ancient => {
                    // The hush: a slow sphere of their light, and then nothing.
                    shoot(&mut commands, from, dir, 90.0, 140.0, true, 30.0, Vec3::splat(2.2), &aa.heavy[i]);
                    sfx.play_on(Sfx::Hush, from, 1.8, e);
                }
            }
        }
    }
}

/// Debug: BTF_TURRETS=NAME,yaw,pitch lays that ship's turrets on a point
/// 1.5 km off that way (ship space, yaw 0 dead ahead, + to port), and says
/// at 12 s which of them could fire.
fn debug_turrets(time: Res<Time>, mut done: Local<bool>, mut ships: Query<(&super::plan::FleetShip, &mut Arms, &GlobalTransform)>, mut pose: Query<&mut Transform, Without<Ship>>) {
    // (BTF_AUTO=NAME: that ship's turrets set loose from the start.)
    if let Ok(n) = std::env::var("BTF_AUTO") {
        for (fs, mut a, _) in &mut ships {
            if fs.name.contains(n.to_uppercase().as_str()) && !a.auto {
                a.auto = true;
            }
        }
    }
    let Ok(v) = std::env::var("BTF_TURRETS") else { return };
    let mut it = v.split(',');
    let name = it.next().unwrap_or_default().to_uppercase();
    let nums: Vec<f32> = it.filter_map(|x| x.parse().ok()).collect();
    let (yaw, pitch) = (nums.first().copied().unwrap_or(0.0), nums.get(1).copied().unwrap_or(0.0));
    let Some((fs, mut arms, gt)) = ships.iter_mut().find(|(s, ..)| s.name.to_uppercase().contains(&name)) else { return };
    let dir = Quat::from_rotation_y(yaw) * Quat::from_rotation_x(pitch) * Vec3::NEG_Z;
    let l = gt.affine().inverse().transform_point3(gt.translation() + gt.rotation() * dir * 1500.0);
    let arms = &mut *arms;
    let (slew, reach, dt) = (arms.slew, arms.reach, time.delta_secs());
    let mut report = Vec::new();
    for (j, m) in arms.mounts.iter_mut().chain(arms.launcher.iter_mut()).enumerate().filter(|(_, m)| !m.fixed) {
        let on = m.train(l, slew, dt, &arms.hull, reach, &arms.floor[j], &arms.near[j], &arms.occ);
        if let Some(mut t) = m.head.and_then(|h| pose.get_mut(h).ok()) {
            t.rotation = m.rot * Quat::from_rotation_y(m.yaw);
        }
        if let Some(mut t) = m.gun.and_then(|g| pose.get_mut(g).ok()) {
            t.rotation = Quat::from_rotation_x(m.pitch);
        }
        let (_, p) = m.lay(l);
        report.push(format!("{:.0},{:.0},{:.0} {}", m.at.x, m.at.y, m.at.z, if on { "FIRE" } else if p < DEPRESS || p < floor_at(&arms.floor[j], m.lay(l).0) - 0.01 { "no-arc" } else if !on_line(m.lay(l).0, p, m.yaw, m.pitch) { "turning" } else { "blocked" }));
    }
    if time.elapsed_secs() > 12.0 && !*done {
        *done = true;
        println!("TURRETS {} yaw {yaw} pitch {pitch}: {}", fs.name, report.join(" | "));
    }
}

/// The ship test range: turrets set loose get target drones to shoot at
/// (only with BTF_DRONES now; nothing inserts it).
#[derive(Resource)]
#[allow(dead_code)]
pub struct TestRange;

/// A target drone, circling the ship that set its turrets loose (ship
/// space): radius, height, angle, speed (rad/s).
#[derive(Component)]
pub struct Drone {
    home: Entity,
    r: f32,
    y: f32,
    a: f32,
    w: f32,
}

/// A ship's drones still to come back, and when (s).
#[derive(Component)]
struct DroneWait(Vec<f32>);

/// The drones, as marks for turrets: (position, velocity, size), world.
#[derive(Resource, Default)]
pub struct DroneMarks(pub Vec<(Vec3, Vec3, f32)>);

/// How many drones a ship on the range gets.
const DRONES: usize = 6;

/// On the test range (or with BTF_DRONES), a ship whose turrets are set
/// loose gets a ring of target drones round it at all heights, circling
/// slowly; each one shot down comes back a few seconds later somewhere
/// else. They go when the turrets are called back.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn drones(
    mut commands: Commands,
    time: Res<Time>,
    range: Option<Res<TestRange>>,
    mut marks: ResMut<DroneMarks>,
    (mut meshes, mut materials): (ResMut<Assets<Mesh>>, ResMut<Assets<StandardMaterial>>),
    mut look: Local<Option<(Handle<Mesh>, Handle<Mesh>, Handle<StandardMaterial>, Handle<StandardMaterial>)>>,
    mut ships: Query<(Entity, &Arms, &Ship, &GlobalTransform, Option<&mut DroneWait>)>,
    mut drones: Query<(Entity, &mut Drone, &mut Transform, &Health)>,
    mut booms: ResMut<crate::ordnance::Explosions>,
) {
    marks.0.clear();
    if range.is_none() && std::env::var_os("BTF_DRONES").is_none() {
        return;
    }
    let dt = time.delta_secs();
    let t = time.elapsed_secs();
    let (ball, ring, body, lamp) = look
        .get_or_insert_with(|| {
            (
                meshes.add(Sphere::new(1.0).mesh().ico(2).unwrap()),
                meshes.add(Torus::new(1.15, 1.45)),
                materials.add(StandardMaterial { base_color: Color::srgb(0.85, 0.35, 0.1), metallic: 0.6, perceptual_roughness: 0.4, ..default() }),
                materials.add(StandardMaterial { base_color: Color::BLACK, emissive: LinearRgba::rgb(8.0, 2.0, 0.5), ..default() }),
            )
        })
        .clone();
    // Fly them and list them; take down the dead (and send them back later).
    let mut down: Vec<(Entity, f32)> = Vec::new();
    for (e, mut d, mut tf, hp) in &mut drones {
        let Ok((_, arms, ship, gt, _)) = ships.get(d.home) else {
            commands.entity(e).despawn();
            continue;
        };
        if !arms.auto {
            commands.entity(e).despawn();
            continue;
        }
        if !hp.alive() {
            if std::env::var_os("BTF_AUTO").is_some() {
                eprintln!("DRONE DOWN t={t:.1}");
            }
            booms.0.push((gt.transform_point(tf.translation), 6.0, 0.0, Some(d.home)));
            commands.entity(e).despawn();
            down.push((d.home, t + 4.0));
            continue;
        }
        d.a += d.w * dt;
        let p = Vec3::new(d.a.cos() * d.r, d.y + (t * 0.3 + d.a).sin() * d.r * 0.08, d.a.sin() * d.r);
        let v = Vec3::new(-d.a.sin(), 0.0, d.a.cos()) * d.r * d.w;
        tf.translation = p;
        tf.rotate_y(dt * 0.8);
        marks.0.push((gt.transform_point(p), ship.vel + gt.rotation() * v, 2.5));
    }
    // Ships newly set loose get their drones; ones shot down come back.
    let mut k = 0u32;
    for (home, arms, _, _, wait) in &mut ships {
        if !arms.auto {
            if wait.is_some() {
                commands.entity(home).remove::<DroneWait>();
            }
            continue;
        }
        let due = match wait {
            None => {
                commands.entity(home).insert(DroneWait(Vec::new()));
                DRONES
            }
            Some(mut w) => {
                w.0.extend(down.iter().filter(|(h, _)| *h == home).map(|(_, at)| *at));
                let n = w.0.iter().filter(|&&at| at <= t).count();
                w.0.retain(|&at| at > t);
                n
            }
        };
        let size = arms.reach * 0.5;
        for _ in 0..due {
            k += 1;
            let h = |x: u32| ((x.wrapping_mul(2654435761) ^ (t * 1000.0) as u32).wrapping_mul(2246822519) % 10000) as f32 / 10000.0;
            let r = size + 60.0 + h(k * 3) * (size + 200.0);
            let y = (h(k * 3 + 1) - 0.5) * r * 0.9;
            let a = h(k * 3 + 2) * TAU;
            let w = (if h(k * 7) > 0.5 { 1.0 } else { -1.0 }) * 18.0 / r;
            let e = commands
                .spawn((
                    Drone { home, r, y, a, w },
                    Health::new(25.0),
                    Name::new("TARGET DRONE"),
                    Mesh3d(ball.clone()),
                    MeshMaterial3d(body.clone()),
                    Transform::from_xyz(a.cos() * r, y, a.sin() * r).with_scale(Vec3::splat(2.0)),
                    Visibility::default(),
                    ChildOf(home),
                ))
                .id();
            commands.spawn((Mesh3d(ring.clone()), MeshMaterial3d(lamp.clone()), Transform::default(), NotShadowCaster, ChildOf(e)));
            commands.spawn((HitSphere { radius: 2.4, owner: e }, HullSphere, Transform::default(), Visibility::default(), ChildOf(e)));
        }
    }
}

/// A muzzle flash: gone in a moment.
#[derive(Component)]
struct Flash(f32);

fn flashes(mut commands: Commands, time: Res<Time>, mut q: Query<(Entity, &mut Flash, &mut Transform)>) {
    for (e, mut f, mut tf) in &mut q {
        f.0 -= time.delta_secs();
        tf.scale *= 0.8;
        if f.0 <= 0.0 {
            commands.entity(e).try_despawn();
        }
    }
}

/// A held beam (the Silent's stare, Concord lasers): solid from the gun to
/// the first thing in its way, for `life` seconds. It's drawn in its ship's
/// own frame (a child of it), so it can't lag behind a ship going fast, and
/// it comes from its gun's muzzle as the gun is laid now.
#[derive(Component)]
pub struct Beam {
    ship: Entity,
    /// The gun it comes from, and where on it (the gun's own frame): it
    /// stays on the gun as it turns. (Without one: `muzzle` and `dir`.)
    gun: Option<(GunRef, Vec3)>,
    muzzle: Vec3,
    dir: Vec3,
    t: f32,
    life: f32,
    /// Time to the next bite of damage (dealt in bites, so shields that
    /// shrug off scratches still feel it).
    tick: f32,
    /// The glow where it lands.
    spot: Option<Entity>,
    /// Another player's (seen, harmless: their game deals the damage).
    ghost: bool,
    /// Where it was drawn from, and down which way, last (ship space).
    aim: (Vec3, Vec3),
}

/// How far a beam reaches, and what a bite of it does.
const BEAM_RANGE: f32 = 2400.0;
const BEAM_BITE: (f32, f32) = (0.275, 11.0);

/// The colour a beam casts where it lands: its own (a red laser lights red).
fn beam_light(mats: &Assets<StandardMaterial>, m: &Handle<StandardMaterial>) -> Color {
    let Some(e) = mats.get(m).map(|m| m.emissive) else { return Color::WHITE };
    let top = e.red.max(e.green).max(e.blue).max(1e-3);
    Color::linear_rgb(e.red / top, e.green / top, e.blue / top)
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
/// A target drone, for the network: (its ship, its orbit: radius, height,
/// angle, rate).
pub(crate) fn drone_orbit(d: &Drone) -> (Entity, [f32; 4]) {
    (d.home, [d.r, d.y, d.a, d.w])
}

/// Shots and beams drawn (and beams landing) each frame.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct ArmsFx;

/// A beam's own look: a tube (its own mesh, so each end can be drawn as
/// wide as it needs) with a soft glow round it in the beam's colour.
#[derive(Component)]
pub(crate) struct BeamLook {
    mesh: Handle<Mesh>,
    /// The glow it was fired in (before it was dressed).
    pub(crate) glow: Vec3,
}

const BEAM_SIDES: usize = 8;

/// A tube from z = +0.5 (radius `r0`: the gun) to z = -0.5 (`r1`: the far end).
fn beam_positions(r0: f32, r1: f32) -> Vec<[f32; 3]> {
    let mut p = Vec::with_capacity(BEAM_SIDES * 2);
    for (z, r) in [(0.5, r0), (-0.5, r1)] {
        for i in 0..BEAM_SIDES {
            let a = i as f32 / BEAM_SIDES as f32 * std::f32::consts::TAU;
            p.push([a.cos() * r, a.sin() * r, z]);
        }
    }
    p
}

fn beam_mesh() -> Mesh {
    use bevy::asset::RenderAssetUsages;
    use bevy::mesh::{Indices, PrimitiveTopology};
    let n = BEAM_SIDES as u32;
    let mut idx = Vec::new();
    for i in 0..n {
        let j = (i + 1) % n;
        idx.extend_from_slice(&[i, j, n + i, j, n + j, n + i]);
    }
    let normals: Vec<[f32; 3]> = (0..BEAM_SIDES * 2).map(|i| {
        let a = (i % BEAM_SIDES) as f32 / BEAM_SIDES as f32 * std::f32::consts::TAU;
        [a.cos(), a.sin(), 0.0]
    }).collect();
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, beam_positions(1.0, 1.0))
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0, 0.0]; BEAM_SIDES * 2])
        .with_inserted_indices(Indices::U32(idx))
}

/// A new beam gets its tube and glow. Its colour stays its colour: the core
/// is bright but not blown out to white, and the glow round it carries the hue.
fn dress_beams(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    new: Query<(Entity, &MeshMaterial3d<StandardMaterial>), Added<Beam>>,
) {
    for (e, mat) in &new {
        let c = materials.get(&mat.0).map(|m| m.emissive).unwrap_or(LinearRgba::rgb(10.0, 1.0, 1.0));
        let peak = c.red.max(c.green).max(c.blue).max(1e-3);
        let hue = LinearRgba::rgb(c.red / peak, c.green / peak, c.blue / peak);
        let core = materials.add(StandardMaterial {
            base_color: Color::BLACK,
            emissive: LinearRgba::rgb(hue.red * 7.0 + 0.8, hue.green * 7.0 + 0.8, hue.blue * 7.0 + 0.8),
            double_sided: true,
            cull_mode: None,
            ..default()
        });
        let glow = materials.add(StandardMaterial {
            base_color: Color::LinearRgba(LinearRgba::new(hue.red, hue.green, hue.blue, 0.0)),
            emissive: LinearRgba::rgb(hue.red * 0.9, hue.green * 0.9, hue.blue * 0.9),
            alpha_mode: AlphaMode::Add,
            unlit: true,
            double_sided: true,
            cull_mode: None,
            ..default()
        });
        let mesh = meshes.add(beam_mesh());
        commands.entity(e).insert((Mesh3d(mesh.clone()), MeshMaterial3d(core), BeamLook { mesh: mesh.clone(), glow: Vec3::new(c.red, c.green, c.blue) }));
        commands.spawn((Mesh3d(mesh), MeshMaterial3d(glow), Transform::from_scale(Vec3::new(3.5, 3.5, 1.0)), NotShadowCaster, ChildOf(e)));
    }
}

fn beams(
    mut commands: Commands,
    time: Res<Time>,
    aa: Option<Res<ArmsAssets>>,
    camera: Query<&GlobalTransform, With<PlayerCamera>>,
    ships: Query<(&GlobalTransform, Option<&Arms>), With<Ship>>,
    colliders: Query<(&crate::physics::Collider, &GlobalTransform)>,
    spheres: Query<(&HitSphere, &GlobalTransform, Has<HullSphere>)>,
    mut q: Query<(Entity, &mut Beam, &mut Transform, &MeshMaterial3d<StandardMaterial>, Option<&BeamLook>)>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut tfs: Query<&mut Transform, Without<Beam>>,
    mut damage: ResMut<DamageQueue>,
    mut attacks: ResMut<crate::combat::Attacks>,
    mats: Res<Assets<StandardMaterial>>,
) {
    let Some(aa) = aa else { return };
    let dt = time.delta_secs();
    let eye = camera.iter().next().map(|g| g.translation()).unwrap_or_default();
    for (e, mut b, mut tf, mat, look) in &mut q {
        b.t += dt;
        let Ok((sgt, arms)) = ships.get(b.ship) else {
            commands.entity(e).try_despawn();
            continue;
        };
        let sgt = *sgt;
        if b.t >= b.life {
            if let Some(s) = b.spot {
                commands.entity(s).try_despawn();
            }
            commands.entity(e).try_despawn();
            continue;
        }
        // Ship-local: from the gun as it's laid now, down its barrel.
        let (lfrom, ldir) = match b.gun.and_then(|(g, off)| arms.and_then(|a| a.gun(g)).map(|m| (*m, off))) {
            Some((m, off)) if !m.fixed => {
                let q = m.rot * Quat::from_rotation_y(m.yaw) * Quat::from_rotation_x(m.pitch);
                (m.muzzle_at() + q * off, q * Vec3::NEG_Z)
            }
            _ => (b.muzzle, b.dir.normalize_or(Vec3::NEG_Z)),
        };
        b.aim = (lfrom, ldir);
        let from = sgt.transform_point(lfrom);
        let dir = (sgt.rotation() * ldir).normalize_or(Vec3::NEG_Z);
        // What it lands on: the nearest hull (its hit spheres, or anything
        // solid out here).
        let mut end = BEAM_RANGE;
        let mut victim: Option<Entity> = None;
        if let Some((o, t)) = crate::combat::ray_spheres(from, dir, end, spheres.iter().map(|s| (s.0, s.1)), Some(b.ship)) {
            end = t;
            victim = Some(o);
        }
        for (c, cg) in &colliders {
            if c.owner == b.ship {
                continue;
            }
            let r = crate::physics::bound(c, cg);
            let along = (cg.translation() - from).dot(dir);
            if along < -r || along - r > end || (cg.translation() - from - dir * along).length() > r {
                continue;
            }
            let (t0, t1) = ((along - r).max(0.0), (along + r).min(end));
            let step = (r / 80.0).clamp(0.4, 4.0);
            let mut t = t0;
            while t <= t1 {
                if crate::physics::penetrate_world(c, cg, from + dir * t, 0.0).is_some() {
                    if t < end {
                        end = t;
                        victim = None;
                    }
                    break;
                }
                t += step;
            }
        }
        b.tick -= dt;
        if b.tick <= 0.0 {
            b.tick = BEAM_BITE.0;
            if let Some(v) = victim.filter(|_| !b.ghost) {
                damage.0.push((v, BEAM_BITE.1));
                attacks.0.push((v, b.ship, BEAM_BITE.1));
            }
        }
        // Drawn no thinner than a couple of pixels where you are; it swells
        // on, and thins away at the end.
        let k = (b.t / 0.05).min(1.0) * ((b.life - b.t) / 0.12).min(1.0);
        tf.translation = lfrom + ldir * end * 0.5;
        tf.rotation = Transform::IDENTITY.looking_to(ldir, if ldir.y.abs() > 0.9 { Vec3::X } else { Vec3::Y }).rotation;
        match look.and_then(|l| meshes.get_mut(&l.mesh)) {
            Some(m) => {
                // Each end at least a couple of pixels across where you are (so
                // a beam running away from you doesn't thin to nothing).
                let r = |p: Vec3| (0.045f32).max(p.distance(eye) * 0.0011) * k.max(0.05);
                m.insert_attribute(Mesh::ATTRIBUTE_POSITION, beam_positions(r(from), r(from + dir * end)));
                tf.scale = Vec3::new(1.0, 1.0, end.max(0.01));
            }
            None => {
                let near = from + dir * (eye - from).dot(dir).clamp(0.0, end);
                let w = (0.09f32).max(near.distance(eye) * 0.0018) * k.max(0.05);
                tf.scale = Vec3::new(w, w, end.max(0.01));
            }
        }
        // A hot glow where it lands, pulsing.
        let hit = end < BEAM_RANGE - 1.0;
        let at = from + dir * end;
        let lat = lfrom + ldir * end;
        let size = (1.2 + 0.4 * (b.t * 40.0).sin()) * k.max(0.05) * (1.0f32).max(at.distance(eye) * 0.004);
        match (b.spot, hit) {
            (None, true) => {
                let s = commands
                    .spawn((Mesh3d(aa.ball.clone()), MeshMaterial3d(mat.0.clone()), Transform::from_translation(lat).with_scale(Vec3::splat(size)), NotShadowCaster, PointLight { color: beam_light(&mats, &mat.0), intensity: 1.5e6, range: 50.0, ..default() }, ChildOf(b.ship)))
                    .id();
                b.spot = Some(s);
            }
            (Some(s), true) => {
                if let Ok(mut st) = tfs.get_mut(s) {
                    st.translation = lat;
                    st.scale = Vec3::splat(size);
                }
            }
            (Some(s), false) => {
                commands.entity(s).try_despawn();
                b.spot = None;
            }
            (None, false) => {}
        }
    }
}

/// A fleet gun's shot: its true size (width, width, length), how much it
/// draws out into a line, and its speed off the gun (not counting the
/// ship's own: its streak never reaches back past where the gun is now).
#[derive(Component)]
pub struct Tracer(pub Vec3, pub f32, pub f32);

/// Shots are drawn no smaller than a couple of pixels across and a short
/// streak long, however far off they are: a 5 cm slug half a kilometre
/// away would otherwise be invisible (and they get there in half a second).
#[allow(clippy::type_complexity)]
fn tracers(
    time: Res<Time>,
    camera: Query<&GlobalTransform, With<PlayerCamera>>,
    feed: Query<(&GlobalTransform, &Camera), With<super::BowCam>>,
    mut shots: Query<(&Tracer, &Bullet, &mut Transform, Option<&ChildOf>)>,
    frames: Query<&GlobalTransform, (Without<PlayerCamera>, Without<super::BowCam>)>,
) {
    // (Flying on a screen, you see the shots from the bow camera.)
    let feed = feed.iter().find(|(_, c)| c.is_active).map(|(g, _)| g.translation());
    let Some(eye) = feed.or_else(|| camera.iter().next().map(|g| g.translation())) else { return };
    let dt = time.delta_secs().clamp(1.0 / 240.0, 1.0 / 20.0);
    for (t, b, mut tf, parent) in &mut shots {
        let at = parent.and_then(|p| frames.get(p.parent()).ok()).map_or(tf.translation, |f| f.transform_point(tf.translation));
        let d = at.distance(eye);
        // (A round shot stays round: it just grows.)
        let round = (t.0.z - t.0.x).abs() < 0.01;
        // (No more than a couple of pixels across from far off: from a
        // distant camera they used to swell to the size of a ship.)
        let w = t.0.x.max(d * 0.0022);
        // A streak at least as long as one frame's travel, so a fast shot
        // reads as a line, not a dot hopping thirty metres at a time.
        // (`t.1`: how much it stretches with distance and speed: a laser
        // draws out into a line, a slug stays a short dash.)
        let len = if round { w } else { t.0.z.max(d * 0.03 * t.1).max(b.vel.length() * dt * 3.0 * t.1) };
        // (Never trailing back past the muzzle: the streak is centred.)
        let flown = (if b.heavy { 6.0 } else { 1.5 } - b.life).max(0.0) * t.2;
        // (Nor reaching back to the eye: a streak through the camera is a
        // wedge. Only when the eye is near its line, though: cut short
        // everywhere, a fast shot seen from behind the ship looked to start
        // out in space, not at its gun.)
        let dir = b.vel.normalize_or(Vec3::Z);
        let off = eye - at;
        let beside = (off - dir * off.dot(dir)).length();
        let cap = if beside < 3.0 + d * 0.02 { d * 0.8 } else { f32::MAX };
        // (Short of the muzzle even fresh out of it: nothing behind the gun.)
        let len = if round { len } else { len.min(2.0 * flown).min(cap).max(0.05) };
        tf.scale = Vec3::new(w, w, len);
    }
}

/// Defences take their share of every hit before it lands.
fn defend(mut commands: Commands, aa: Option<Res<ArmsAssets>>, mut queue: ResMut<DamageQueue>, mut ships: Query<(&mut Defence, &GlobalTransform)>) {
    for (e, amount) in queue.0.iter_mut() {
        let Ok((mut d, gt)) = ships.get_mut(*e) else { continue };
        d.since_hit = 0.0;
        match d.race {
            Race::Human => *amount *= 0.65,
            Race::Vorr => *amount *= 0.5,
            Race::Ixil => *amount *= 0.9,
            Race::Oruun => *amount = (*amount - GYRE).max(*amount * 0.1),
            Race::Tessari => {
                let soak = amount.min(d.shield);
                d.shield -= soak;
                *amount -= soak;
                if soak > 0.0 {
                    if let Some(aa) = &aa {
                        commands.spawn((Veil(0.35), Mesh3d(aa.ball.clone()), MeshMaterial3d(aa.veil.clone()), Transform::from_translation(gt.translation()).with_rotation(gt.rotation()).with_scale(Vec3::new(0.45, 0.45, 1.0) * d.radius), NotShadowCaster));
                    }
                }
            }
            Race::Ancient => *amount *= 0.6,
            Race::Silent => {
                if *amount < SHELL {
                    *amount = 0.0;
                }
            }
        }
    }
}

/// The Tessari veil flaring where it's hit.
#[derive(Component)]
struct Veil(f32);

fn shimmer(mut commands: Commands, time: Res<Time>, mut q: Query<(Entity, &mut Veil, &mut Transform)>) {
    for (e, mut v, mut tf) in &mut q {
        v.0 -= time.delta_secs();
        tf.scale *= 1.0 + time.delta_secs() * 0.2;
        if v.0 <= 0.0 {
            commands.entity(e).despawn();
        }
    }
}

/// Veils come back, living hulls knit, and a hull beaten to nothing loses
/// its drives.
fn recover(time: Res<Time>, mut ships: Query<(&mut Defence, &mut Health, Option<&mut Thrusters>, Option<&mut Ship>)>) {
    let dt = time.delta_secs();
    for (mut d, mut hp, thr, ship) in &mut ships {
        d.since_hit += dt;
        if !hp.alive() {
            if !d.disabled {
                d.disabled = true;
                if let Some(mut t) = thr {
                    *t = Thrusters { main: 0.0, retro: 0.0, lateral: 0.0, vertical: 0.0, max_rate: Vec3::ZERO, ang_accel: 0.0 };
                }
                if let Some(mut s) = ship {
                    s.thrust = Vec3::ZERO;
                }
            }
            continue;
        }
        match d.race {
            Race::Tessari if d.since_hit > 3.0 => d.shield = (d.shield + d.shield_max * 0.12 * dt).min(d.shield_max),
            Race::Ixil if d.since_hit > 2.0 => {
                let max = hp.max;
                hp.hp = (hp.hp + max * 0.025 * dt).min(max);
            }
            _ => {}
        }
    }
}

/// The locked target's bracket on screen.
#[derive(Component)]
struct TargetMark;

/// Where your guns will hit: a small cross.
#[derive(Component)]
struct PipMark;

/// Brackets your ship's locked target, and says how far off it is, where
/// you'd never see it past your own hull.
fn target_mark(
    mut commands: Commands,
    arms: Query<&Arms>,
    cam: Query<(&Camera, &GlobalTransform), With<PlayerCamera>>,
    mut mark: Query<(Entity, &mut Node, &mut Visibility, &Children), With<TargetMark>>,
    mut texts: Query<&mut Text>,
    mut pip: Query<(&mut Node, &mut Visibility, &Children), (With<PipMark>, Without<TargetMark>)>,
    mut bars: Query<&mut BackgroundColor>,
) {
    let Some((camera, cg)) = cam.iter().find(|(c, _)| c.is_active) else { return };
    let target = arms.iter().find_map(|a| a.target);
    // The pip.
    match pip.single_mut() {
        Ok((mut node, mut vis, kids)) => {
            let at = arms.iter().find_map(|a| a.pip).and_then(|(w, bear)| camera.world_to_viewport(cg, w).ok().map(|p| (p, bear)));
            match at {
                Some((p, bear)) => {
                    *vis = Visibility::Inherited;
                    node.left = px(p.x - 9.0);
                    node.top = px(p.y - 9.0);
                    let c = if bear { Color::srgb(0.4, 1.0, 0.85) } else { Color::srgb(1.0, 0.25, 0.2) };
                    for k in kids.iter() {
                        if let Ok(mut b) = bars.get_mut(k) {
                            b.0 = c;
                        }
                    }
                }
                None => *vis = Visibility::Hidden,
            }
        }
        Err(_) => {
            commands
                .spawn((PipMark, Node { position_type: PositionType::Absolute, width: px(18), height: px(18), ..default() }, Visibility::Hidden, Pickable::IGNORE))
                .with_children(|c| {
                    for (l, t, w, h) in [(0.0, 8.0, 6.0, 2.0), (12.0, 8.0, 6.0, 2.0), (8.0, 0.0, 2.0, 6.0), (8.0, 12.0, 2.0, 6.0)] {
                        c.spawn((Node { position_type: PositionType::Absolute, left: px(l), top: px(t), width: px(w), height: px(h), ..default() }, BackgroundColor(Color::WHITE), Pickable::IGNORE));
                    }
                });
        }
    }
    let Ok((_, mut node, mut vis, kids)) = mark.single_mut() else {
        commands
            .spawn((
                TargetMark,
                Node { position_type: PositionType::Absolute, width: px(44), height: px(44), border: UiRect::all(px(2)), ..default() },
                BorderColor::all(Color::srgb(1.0, 0.35, 0.2)),
                Visibility::Hidden,
                Pickable::IGNORE,
            ))
            .with_children(|c| {
                c.spawn((Text::new(""), TextFont { font_size: 12.0, ..default() }, TextColor(Color::srgb(1.0, 0.45, 0.3)), Node { position_type: PositionType::Absolute, top: px(46), left: px(-10), ..default() }));
            });
        return;
    };
    let shown = target.and_then(|t| camera.world_to_viewport(cg, t).ok().map(|p| (t, p)));
    match shown {
        Some((t, p)) => {
            *vis = Visibility::Inherited;
            node.left = px(p.x - 22.0);
            node.top = px(p.y - 22.0);
            if let Some(&k) = kids.first() {
                if let Ok(mut tx) = texts.get_mut(k) {
                    tx.0 = format!("LOCK {:.0} m", t.distance(cg.translation()));
                }
            }
        }
        None => *vis = Visibility::Hidden,
    }
}

// ---------------------------------------------------------------------------
// For the network: what a beam is, and shots and beams fired elsewhere.

/// A beam's ship, its gun (0 turret, 1 launcher, 2 third; and which), where
/// on the gun, and how long it lasts.
/// A beam, for the network: (ship, from, down which way (ship space), age, life).
pub(crate) fn beam_state(b: &Beam) -> (Entity, Vec3, Vec3, f32, f32, bool) {
    (b.ship, b.aim.0, b.aim.1, b.t, b.life, b.ghost)
}

/// Another player's beam, laid as theirs is now (ship space).
pub(crate) fn steer_beam(b: &mut Beam, from: Vec3, dir: Vec3) {
    b.muzzle = from;
    b.dir = dir;
}

/// A beam another player fired: from where theirs is on our copy of the
/// ship, in its colour; it follows their gun as they send it.
pub(crate) fn remote_beam(commands: &mut Commands, aa: &ArmsAssets, mat: Handle<StandardMaterial>, ship: Entity, from: Vec3, dir: Vec3, life: f32) -> Entity {
    commands
        .spawn((
            Mesh3d(aa.beam.clone()),
            MeshMaterial3d(mat),
            Transform::from_scale(Vec3::ZERO),
            NotShadowCaster,
            Beam { ship, gun: None, muzzle: from, dir, t: 0.0, life, tick: 0.0, spot: None, ghost: true, aim: (from, dir) },
            ChildOf(ship),
        ))
        .id()
}

/// A shot another player fired: seen, harmless (their side deals the
/// damage).
#[allow(clippy::too_many_arguments)]
#[allow(clippy::too_many_arguments)]
pub(crate) fn remote_shot(commands: &mut Commands, mat: Handle<StandardMaterial>, bullets: &BulletAssets, from: Vec3, rel: Vec3, carrier: Vec3, scale: Vec3, streak: f32, heavy: bool, shooter: Option<Entity>, blast: f32) -> Entity {
    let speed = rel.length();
    let dir = rel.normalize_or(Vec3::NEG_Z);
    let b = fire_carried(commands, bullets, None, from, rel, carrier, 0.0, shooter, heavy);
    let mut ec = commands.entity(b);
    ec.insert((MeshMaterial3d(mat), Transform::from_translation(from).looking_to(dir, if dir.y.abs() > 0.9 { Vec3::X } else { Vec3::Y }).with_scale(scale), crate::projectile::Ghost));
    // (A negative streak: not drawn as a fleet tracer in their game either.)
    if streak >= 0.0 {
        ec.insert(Tracer(scale, streak, speed));
    }
    if blast > 0.0 {
        ec.insert(crate::projectile::Blast(blast));
    }
    b
}

/// The glow a shot or beam is drawn in (to send it, exactly).
pub(crate) fn glow_of(mats: &Assets<StandardMaterial>, m: &Handle<StandardMaterial>) -> Vec3 {
    mats.get(m).map(|m| Vec3::new(m.emissive.red, m.emissive.green, m.emissive.blue)).unwrap_or(Vec3::new(14.0, 9.0, 3.0))
}

/// A material glowing just so: one of ours if it matches (they all do, the
/// palette being the same everywhere), else made once.
pub(crate) fn glow_mat(aa: &ArmsAssets, materials: &mut Assets<StandardMaterial>, glow: Vec3) -> Handle<StandardMaterial> {
    static MADE: std::sync::Mutex<Vec<(Vec3, Handle<StandardMaterial>)>> = std::sync::Mutex::new(Vec::new());
    for h in aa.round.iter().chain(aa.heavy.iter()).chain(std::iter::once(&aa.laser)) {
        if glow_of(materials, h).distance(glow) < 0.01 {
            return h.clone();
        }
    }
    let mut made = MADE.lock().unwrap();
    if let Some((_, h)) = made.iter().find(|(g, _)| g.distance(glow) < 0.01) {
        return h.clone();
    }
    let h = materials.add(StandardMaterial { base_color: Color::BLACK, emissive: LinearRgba::rgb(glow.x, glow.y, glow.z), ..default() });
    made.push((glow, h.clone()));
    h
}

/// Every turret's lay (turned, lifted): the mounts, then the launcher and
/// the third weapon.
pub(crate) fn turret_lays(arms: &Arms) -> Vec<(f32, f32)> {
    arms.mounts.iter().chain(arms.launcher.iter()).chain(arms.third.iter()).map(|m| (m.yaw, m.pitch)).collect()
}

/// Lay our copy's turrets as another player's are (and turn their heads).
pub(crate) fn lay_turrets<F: bevy::ecs::query::QueryFilter>(arms: &mut Arms, lays: &[(f32, f32)], pose: &mut Query<&mut Transform, F>) {
    let arms = &mut *arms;
    for (m, (y, p)) in arms.mounts.iter_mut().chain(arms.launcher.iter_mut()).chain(arms.third.iter_mut()).zip(lays) {
        m.yaw = *y;
        m.pitch = *p;
        if let Some(mut t) = m.head.and_then(|h| pose.get_mut(h).ok()) {
            t.rotation = m.rot * Quat::from_rotation_y(m.yaw);
        }
        if let Some(mut t) = m.gun.and_then(|g| pose.get_mut(g).ok()) {
            t.rotation = Quat::from_rotation_x(m.pitch);
        }
    }
}

