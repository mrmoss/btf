//! Arms and armour. Every ship carries weapons, mounted by its size, and each
//! race arms itself its own way:
//!
//! - Concord: kinetics. Mass-driver cannon and Hammer missiles; ablative
//!   plating that takes a third off every hit.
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
            .add_systems(Startup, setup)
            .add_systems(Update, (fire_control.after(PlayerSet).after(crate::ship::ShipSim), recover, shimmer, debug_turrets))
            .add_systems(PostUpdate, tracers.before(bevy::transform::TransformSystems::Propagate))
            .add_systems(PostUpdate, defend.before(DamageSet));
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
        Race::Human => Doctrine { maker: "CONCORD FLEET SYSTEMS", primary: "MASS DRIVER", secondary: "HAMMER MISSILE", defence: "ABLATIVE PLATING", motto: "HOLD THE LINE" },
        Race::Tessari => Doctrine { maker: "House of the Still Spire", primary: "Light Lance", secondary: "Sunburst", defence: "Veil", motto: "the way is open" },
        Race::Vorr => Doctrine { maker: "GRAK IRONWORKS", primary: "SLUG THROWER", secondary: "SCRAP FLAK", defence: "SLAB ARMOUR", motto: "BREAK THEM" },
        Race::Ixil => Doctrine { maker: "::the brood remembers::", primary: "bile bolt", secondary: "spore cluster", defence: "living hull", motto: "hunger. patience. hunger." },
        Race::Oruun => Doctrine { maker: "Wheelwrights of the Long Turn", primary: "arc caster", secondary: "tether mine", defence: "gyre field", motto: "turn, and turn, and arrive." },
        Race::Ancient => Doctrine { maker: "(unread)", primary: "THE KEENING", secondary: "THE HUSH", defence: "STONE", motto: "..." },
        Race::Silent => Doctrine { maker: "", primary: "stare", secondary: "cut", defence: "shell", motto: "" },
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
}

/// Lowest and highest a turret's gun can be laid, off its mount's plane.
const DEPRESS: f32 = -0.1;
const ELEVATE: f32 = FRAC_PI_2;

impl Mount {
    fn new(at: Vec3, up: Vec3, fixed: bool) -> Self {
        let n = up.normalize_or(Vec3::Y);
        let f = (Vec3::NEG_Z - n * n.dot(Vec3::NEG_Z)).try_normalize().unwrap_or(Vec3::Y);
        let rot = Quat::from_mat3(&Mat3::from_cols(n.cross(-f), n, -f));
        Self { at, up: n, fixed, rot, pivot: Vec3::ZERO, muzzle: Vec3::ZERO, head: None, gun: None, yaw: 0.0, pitch: 0.0, cool: 0.0 }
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

    /// Swings toward `l` (ship space) at `slew` rad/s. True if it's on it,
    /// can bear on it at all, and its own hull isn't in the way.
    fn train(&mut self, l: Vec3, slew: f32, dt: f32, hull: &Hull, reach: f32) -> bool {
        let (y, p) = self.lay(l);
        let wrap = |a: f32| (a + PI).rem_euclid(TAU) - PI;
        let step = slew * dt;
        self.yaw = wrap(self.yaw + wrap(y - self.yaw).clamp(-step, step));
        self.pitch += (p.clamp(DEPRESS, ELEVATE) - self.pitch).clamp(-step, step);
        on_line(y, p, self.yaw, self.pitch) && p >= DEPRESS && clear_shot(hull, self.muzzle_at(), l, reach)
    }
}

/// Whether a gun laid (yaw, pitch) points within a couple of degrees of
/// (want_yaw, want_pitch).
fn on_line(want_yaw: f32, want_pitch: f32, yaw: f32, pitch: f32) -> bool {
    let d = |y: f32, p: f32| Quat::from_rotation_y(y) * Quat::from_rotation_x(p) * Vec3::NEG_Z;
    d(want_yaw, want_pitch).dot(d(yaw, pitch)) > 0.9995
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
}

impl Arms {
    /// Primary readiness 0..1 and secondary readiness 0..1, for the HUD.
    pub fn ready(&self) -> (f32, f32) {
        let (p, s) = timing(self.race);
        (1.0 - (self.cool / p).clamp(0.0, 1.0), 1.0 - (self.cool2 / s).clamp(0.0, 1.0))
    }
}

/// Seconds between primary shots, and between secondary salvos.
fn timing(race: Race) -> (f32, f32) {
    match race {
        Race::Human => (0.09, 1.2),
        Race::Tessari => (0.2, 2.5),
        Race::Vorr => (0.35, 1.6),
        Race::Ixil => (0.22, 2.0),
        Race::Oruun => (0.16, 3.0),
        Race::Ancient => (0.7, 6.0),
        Race::Silent => (0.14, 3.5),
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
struct ArmsAssets {
    round: [Handle<StandardMaterial>; 7],
    heavy: [Handle<StandardMaterial>; 7],
    veil: Handle<StandardMaterial>,
    ball: Handle<Mesh>,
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
    let veil = materials.add(StandardMaterial {
        base_color: Color::srgba(1.0, 0.85, 0.45, 0.0),
        emissive: LinearRgba::rgb(1.2, 0.9, 0.3),
        alpha_mode: AlphaMode::Add,
        unlit: true,
        double_sided: true,
        cull_mode: None,
        ..default()
    });
    commands.insert_resource(ArmsAssets { round, heavy, veil, ball: meshes.add(Sphere::new(1.0).mesh().ico(3).unwrap()) });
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
    let (mut mounts, launcher) = place(built, class);
    let mut x = Ext::new(&kit, built);
    x.auto = false;
    let s = match class {
        Class::Fighter | Class::Bomber | Class::Runabout | Class::Small => 0.7,
        Class::Cargo => 1.8,
        Class::Warship => 3.4,
        Class::Big => 3.0,
        Class::Station => 4.2,
    } * if race == Race::Ancient { 2.0 } else { 1.0 };
    let mut launcher = launcher;
    for (m, second) in mounts.iter_mut().map(|m| (m, false)).chain(launcher.iter_mut().map(|m| (m, true))) {
        let mut p = Parts { s, ..default() };
        model(&mut p, &kit, race, m.fixed, second);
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
            let h = cx.c.spawn((Transform::from_translation(m.at).with_rotation(m.rot), Visibility::default(), crate::ship::HullPart, ChildOf(built.root))).id();
            let g = cx.c.spawn((Transform::from_translation(m.pivot), Visibility::default(), crate::ship::HullPart, ChildOf(h))).id();
            finish(cx, h, head, true);
            finish(cx, h, head_lit, false);
            finish(cx, g, gun, true);
            finish(cx, g, gun_lit, false);
            (m.head, m.gun) = (Some(h), Some(g));
        }
    }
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
        Arms { race, mounts, launcher, cool: 0.0, cool2: 0.0, next: 0, auto: false, slew, hull: built.hull.clone(), reach: (hi - lo).length() },
    ));
}

/// Where the guns go: forward guns low on the bow for small craft, turrets
/// along the spine, belly and flanks of anything bigger, clear of the
/// docking collars; and the secondary's launcher, a fixed tube on a small
/// craft's belly or a turret on a bigger one's back.
fn place(built: &Built, class: Class) -> (Vec<Mount>, Option<Mount>) {
    let Some(body) = built.hull.vols.iter().filter(|v| v.cx == 0.0).max_by(|a, b| {
        let (a0, a1) = a.z_range();
        let (b0, b1) = b.z_range();
        (a1 - a0).total_cmp(&(b1 - b0))
    }) else {
        return (Vec::new(), None);
    };
    let (z0, z1) = body.z_range();
    let len = z1 - z0;
    let at = |z: f32, th: f32, fixed: bool| {
        let (p, n) = body.surface(z, th);
        Mount::new(p, n, fixed)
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
    (v, Some(launcher))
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
}

/// The race's gun (or, `second`, its launcher for the secondary).
fn model(p: &mut Parts, kit: &Kit, race: Race, fixed: bool, second: bool) {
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
            Race::Human => {
                p.add(Gun, Cuboid::new(1.3 * s, 0.7 * s, 1.5 * s), &kit.accent, v(0.0, 0.75, 0.0), id);
                for (i, j) in [(-1.0f32, 0.0f32), (1.0, 0.0), (-1.0, 1.0), (1.0, 1.0), (0.0, 0.0), (0.0, 1.0)] {
                    p.add(Gun, Cylinder::new(0.14 * s, 0.1 * s), &kit.metal, v(i * 0.38, 0.6 + j * 0.3, -0.76), fwd);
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
                }
                p.muzzle = v(0.0, 0.55, -2.4);
            }
        }
        Race::Tessari => {
            // A slender gold lance on a pearl dome, a glowing ring at its tip.
            p.add(Base, Torus::new(0.45 * s, 0.6 * s), &kit.accent, v(0.0, 0.05, 0.0), id);
            p.add(if fixed { Base } else { Head }, Sphere::new(0.55 * s).mesh().uv(16, 8), &kit.hull, Vec3::ZERO, id);
            p.pivot = v(0.0, 0.4, 0.0);
            p.add(Gun, Cylinder::new(0.06 * s, 3.0 * s), &kit.accent, v(0.0, 0.4, -1.5), fwd);
            p.glow(Gun, Torus::new(0.1 * s, 0.17 * s), &kit.glow, v(0.0, 0.4, -3.0), fwd);
            p.muzzle = v(0.0, 0.4, -3.1);
        }
        Race::Vorr => {
            // A heavy slab of a turret, one fat barrel and a blast collar.
            p.add(Base, Cylinder::new(0.8 * s, 0.25 * s), &kit.hull_dark, v(0.0, 0.1, 0.0), id);
            p.add(Head, Cuboid::new(1.4 * s, 0.7 * s, 1.6 * s), &kit.hull_dark, v(0.0, 0.45, 0.0), id);
            p.add(Head, Cuboid::new(0.9 * s, 0.4 * s, 0.9 * s), &kit.accent, v(0.0, 0.9, 0.3), id);
            p.pivot = v(0.0, 0.5, 0.0);
            p.add(Gun, Cylinder::new(0.22 * s, 2.2 * s), &kit.metal, v(0.0, 0.5, -1.7), fwd);
            p.add(Gun, Cylinder::new(0.32 * s, 0.4 * s), &kit.hull_dark, v(0.0, 0.5, -2.7), fwd);
            p.muzzle = v(0.0, 0.5, -2.95);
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
    (bullets, aa, threats): (Option<Res<BulletAssets>>, Option<Res<ArmsAssets>>, Res<Threats>),
    mut sfx: ResMut<SfxQueue>,
    player: Single<(&Player, &ChildOf)>,
    camera: Single<&GlobalTransform, With<PlayerCamera>>,
    is_ship: Query<(), With<Ship>>,
    parents: Query<&ChildOf>,
    mut armed: Query<(Entity, &mut Arms, &Ship, &GlobalTransform, Option<&Defence>)>,
    screens: Query<(&super::plan::FeedScreen, &GlobalTransform)>,
    feed: Query<(&GlobalTransform, &Camera, &Projection), With<super::BowCam>>,
    mut pose: Query<&mut Transform, Without<Ship>>,
) {
    let dt = time.delta_secs();
    for (_, mut a, ..) in &mut armed {
        a.cool = (a.cool - dt).max(0.0);
        a.cool2 = (a.cool2 - dt).max(0.0);
        for m in &mut a.mounts {
            m.cool = (m.cool - dt).max(0.0);
        }
    }
    let (p, parent) = *player;
    if p.mode != Mode::Piloting || controls.scripted || !controls.grabbed {
        return;
    }
    let (Some(bullets), Some(aa)) = (bullets, aa) else { return };
    let Some(vessel) = vessel_of(parent.parent(), &is_ship, &parents) else { return };
    let Ok((e, mut arms, ship, gt, def)) = armed.get_mut(vessel) else { return };
    if ship.docked || arms.mounts.is_empty() || def.is_some_and(|d| d.disabled) {
        return;
    }
    if keys.just_pressed(KeyCode::KeyT) {
        arms.auto = !arms.auto;
    }
    let lag = ship.vel * dt;
    let (eye, ahead) = (camera.translation(), camera.forward().as_vec3());
    let shown = if controls.external {
        None
    } else {
        feed.iter().find(|(_, c, _)| c.is_active).and_then(|(cg, _, proj)| {
            let fov = if let Projection::Perspective(p) = proj { p.fov } else { 0.73 };
            super::plan::through_screen(eye, ahead, screens.iter().map(|(s, g)| (*s, *g)), cg, fov)
        })
    };
    let look = shown.unwrap_or(eye + ahead * 1500.0) + lag;
    let bore = gt.translation() + gt.forward().as_vec3() * 1500.0 + lag;
    let nose = gt.forward().as_vec3();
    let inv = gt.affine().inverse();
    let to_ship = |w: Vec3| inv.transform_point3(w);
    let look_l = to_ship(look);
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
    let speed = match race {
        Race::Human => 900.0,
        Race::Tessari => 2600.0,
        Race::Vorr => 600.0,
        Race::Ixil => 420.0,
        Race::Oruun => 1400.0,
        Race::Silent => 2400.0,
        Race::Ancient => 3200.0,
    };
    // (How far a turret looks for something to shoot on its own.)
    let range = (speed * 2.0f32).clamp(900.0, 2400.0);
    let arms = &mut *arms;
    let (slew, reach, auto, n) = (arms.slew, arms.reach, arms.auto, arms.mounts.len());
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
            ready[j] = true;
            continue;
        }
        let mark = if auto {
            let from = gt.transform_point(m.muzzle_at());
            threats
                .0
                .iter()
                .filter_map(|&(at, vel, size)| {
                    let d = at.distance(from);
                    if d > range + size {
                        return None;
                    }
                    let lead = at + (vel - ship.vel) * (d / speed);
                    let l = to_ship(lead);
                    let (_, pitch) = m.lay(l);
                    (pitch >= DEPRESS && clear_shot(&arms.hull, m.muzzle_at(), l, reach)).then_some((d, lead))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .map(|(_, w)| w)
        } else {
            None
        };
        let on = m.train(mark.map_or(look_l, to_ship), slew, dt, &arms.hull, reach);
        pose_of(&mut pose, m);
        match mark {
            Some(w) => {
                if on && m.cool <= 0.0 {
                    m.cool = pt * n as f32;
                    loose.push((j, w));
                }
            }
            None => ready[j] = on,
        }
    }
    // The launcher lays itself on your sight too.
    let launcher_on = match arms.launcher.as_mut() {
        Some(m) if !m.fixed => {
            let on = m.train(look_l, slew, dt, &arms.hull, reach);
            pose_of(&mut pose, m);
            on
        }
        Some(_) => true,
        None => false,
    };
    let shoot = |commands: &mut Commands, from: Vec3, dir: Vec3, speed: f32, dmg: f32, heavy: bool, blast: f32, scale: Vec3, mat: &Handle<StandardMaterial>| {
        let b = fire_carried(commands, &bullets, None, from, dir * speed, ship.vel, dmg, Some(e), heavy);
        let mut ec = commands.entity(b);
        ec.insert((MeshMaterial3d(mat.clone()), Transform::from_translation(from).looking_to(dir, if dir.y.abs() > 0.9 { Vec3::X } else { Vec3::Y }).with_scale(scale), Tracer(scale)));
        if blast > 0.0 {
            ec.insert(Blast(blast));
        }
    };
    let i = idx(race);
    let primary = |commands: &mut Commands, sfx: &mut SfxQueue, from: Vec3, dir: Vec3| match race {
        Race::Human => {
            shoot(commands, from, dir, speed, 3.0, false, 0.0, Vec3::new(0.05, 0.05, 1.4), &aa.round[i]);
            sfx.play(Sfx::Carbine, from, 1.0);
        }
        Race::Tessari => {
            shoot(commands, from, dir, speed, 7.0, false, 0.0, Vec3::new(0.06, 0.06, 18.0), &aa.round[i]);
            sfx.play(Sfx::Beep, from, 1.2);
        }
        Race::Vorr => {
            shoot(commands, from, dir, speed, 10.0, true, 6.0, Vec3::new(0.25, 0.25, 2.5), &aa.round[i]);
            sfx.play(Sfx::Cannon, from, 1.4);
        }
        Race::Ixil => {
            shoot(commands, from, dir, speed, 7.0, true, 4.0, Vec3::new(0.45, 0.45, 1.2), &aa.round[i]);
            sfx.play(Sfx::Hiss, from, 1.2);
        }
        Race::Oruun => {
            // An arc: a jagged bolt, two forks off it.
            for k in 0..3 {
                let j = Vec3::new((k as f32 * 2.1).sin(), (k as f32 * 3.7).cos(), 0.0) * 0.006 * k as f32;
                shoot(commands, from, (dir + gt.rotation() * j).normalize(), speed, if k == 0 { 4.0 } else { 1.5 }, false, 0.0, Vec3::new(0.07, 0.07, 7.0), &aa.round[i]);
            }
            sfx.play(Sfx::Beep, from, 0.8);
        }
        Race::Silent => {
            // The stare: a needle of green, there and gone.
            shoot(commands, from, dir, speed, 6.0, false, 0.0, Vec3::new(0.09, 0.09, 14.0), &aa.round[i]);
            sfx.play(Sfx::Beep, from, 0.5);
        }
        Race::Ancient => {
            // The keening: one long, slow, terrible note of light.
            shoot(commands, from, dir, speed, 22.0, true, 3.0, Vec3::new(0.12, 0.12, 30.0), &aa.round[i]);
            sfx.play(Sfx::Gate, from, 0.6);
        }
    };
    // Turrets on their own marks.
    for (j, w) in loose {
        let from = gt.transform_point(arms.mounts[j].muzzle_at()) + lag;
        primary(&mut commands, &mut sfx, from, (w - from).normalize_or(nose));
    }
    // Yours: the guns that can fire take turns. (A turret that can't bear
    // on where you look, or can't see it past the hull, holds its fire.)
    if mouse.pressed(MouseButton::Left) && arms.cool <= 0.0 {
        if let Some(k) = (0..n).map(|j| (arms.next + j) % n).find(|&j| ready[j]) {
            arms.cool = pt;
            arms.next = k + 1;
            let m = arms.mounts[k];
            let from = gt.transform_point(m.muzzle_at()) + lag;
            let to = if m.fixed { fixed_aim(&m) } else { look };
            primary(&mut commands, &mut sfx, from, (to - from).normalize_or(nose));
        }
    }
    let Some(lm) = arms.launcher else { return };
    if keys.just_pressed(KeyCode::KeyB) && arms.cool2 <= 0.0 && launcher_on {
        arms.cool2 = st;
        let fwd = gt.forward().as_vec3();
        let up = gt.up().as_vec3();
        let right = gt.right().as_vec3();
        let from = gt.transform_point(lm.muzzle_at()) + lag;
        let to = if lm.fixed { fixed_aim(&lm) } else { look };
        let dir = (to - from).normalize_or(fwd);
        match race {
            Race::Human => {
                // A pair of Hammers out of the tubes.
                for o in [-1.0f32, 1.0] {
                    shoot(&mut commands, from + right * o * 0.3, (dir + right * o * 0.01).normalize(), 280.0, 45.0, true, 10.0, Vec3::new(0.3, 0.3, 2.2), &aa.heavy[i]);
                }
                sfx.play(Sfx::Hiss, from, 2.0);
            }
            Race::Tessari => {
                shoot(&mut commands, from, dir, 320.0, 70.0, true, 16.0, Vec3::splat(1.4), &aa.heavy[i]);
                sfx.play(Sfx::Gate, from, 1.0);
            }
            Race::Vorr => {
                // Nine chunks of scrap in a cone.
                for k in 0..9 {
                    let a = k as f32 * 2.4;
                    let spread = (right * a.cos() + up * a.sin()) * 0.07 * (k as f32 / 8.0).sqrt();
                    shoot(&mut commands, from, (dir + spread).normalize(), 520.0, 6.0, true, 5.0, Vec3::new(0.3, 0.3, 1.2), &aa.heavy[i]);
                }
                sfx.play(Sfx::Cannon, from, 3.0);
            }
            Race::Ixil => {
                for k in 0..6 {
                    let a = k as f32 * 1.05;
                    let spread = (right * a.cos() + up * a.sin()) * 0.18;
                    shoot(&mut commands, from, (dir + spread).normalize(), 160.0, 16.0, true, 8.0, Vec3::splat(0.8), &aa.heavy[i]);
                }
                sfx.play(Sfx::Flesh, from, 2.0);
            }
            Race::Oruun => {
                // Three tether mines: slow, heavy, a wide blast.
                for o in [-1.0f32, 0.0, 1.0] {
                    shoot(&mut commands, from, (dir + right * o * 0.04).normalize(), 110.0, 90.0, true, 22.0, Vec3::splat(1.1), &aa.heavy[i]);
                }
                sfx.play(Sfx::Cannon, from, 1.5);
            }
            Race::Silent => {
                // The cut: what the sphere does to ships, on a smaller scale.
                for k in 0..4 {
                    shoot(&mut commands, from + dir * k as f32 * 10.0, dir, 3000.0, 30.0, true, 6.0, Vec3::new(0.4, 0.4, 40.0), &aa.heavy[i]);
                }
                sfx.play(Sfx::Gate, from, 1.2);
            }
            Race::Ancient => {
                // The hush: a slow sphere of their light, and then nothing.
                shoot(&mut commands, from, dir, 90.0, 140.0, true, 30.0, Vec3::splat(2.2), &aa.heavy[i]);
                sfx.play(Sfx::Gate, from, 1.6);
            }
        }
    }
}

/// Debug: BTF_TURRETS=NAME,yaw,pitch lays that ship's turrets on a point
/// 1.5 km off that way (ship space, yaw 0 dead ahead, + to port), and says
/// at 12 s which of them could fire.
fn debug_turrets(time: Res<Time>, mut done: Local<bool>, mut ships: Query<(&super::plan::FleetShip, &mut Arms, &GlobalTransform)>, mut pose: Query<&mut Transform, Without<Ship>>) {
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
    for m in arms.mounts.iter_mut().chain(arms.launcher.iter_mut()).filter(|m| !m.fixed) {
        let on = m.train(l, slew, dt, &arms.hull, reach);
        if let Some(mut t) = m.head.and_then(|h| pose.get_mut(h).ok()) {
            t.rotation = m.rot * Quat::from_rotation_y(m.yaw);
        }
        if let Some(mut t) = m.gun.and_then(|g| pose.get_mut(g).ok()) {
            t.rotation = Quat::from_rotation_x(m.pitch);
        }
        let (_, p) = m.lay(l);
        report.push(format!("{:.0},{:.0},{:.0} {}", m.at.x, m.at.y, m.at.z, if on { "FIRE" } else if p < DEPRESS { "no-arc" } else if !on_line(m.lay(l).0, p, m.yaw, m.pitch) { "turning" } else { "blocked" }));
    }
    if time.elapsed_secs() > 12.0 && !*done {
        *done = true;
        println!("TURRETS {} yaw {yaw} pitch {pitch}: {}", fs.name, report.join(" | "));
    }
}

/// A fleet gun's shot, and its true size (width, width, length).
#[derive(Component)]
pub struct Tracer(pub Vec3);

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
        let w = t.0.x.max(d * 0.008);
        // A streak at least as long as one frame's travel, so a fast shot
        // reads as a line, not a dot hopping thirty metres at a time.
        let len = if round { w } else { t.0.z.max(d * 0.1).max(b.vel.length() * dt * 3.0) };
        // (Never trailing back past the muzzle: the streak is centred.)
        let flown = (if b.heavy { 6.0 } else { 1.5 } - b.life).max(0.0) * b.vel.length();
        // (Nor reaching back to the eye: a streak through the camera is a wedge.)
        let len = if round { len } else { len.min(2.0 * flown).min(d * 0.8).max(t.0.z) };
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
