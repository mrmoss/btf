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
//! primary, B for the secondary.

use bevy::{light::NotShadowCaster, prelude::*};
use std::f32::consts::{FRAC_PI_2, PI};

use super::{
    deco::{along, Ext},
    kit::{Kit, Race},
    plan::{Built, Ctx},
    Class,
};
use crate::{
    audio::{Sfx, SfxQueue},
    combat::{DamageQueue, DamageSet, Health, HitSphere, HullSphere},
    player::{vessel_of, Controls, Mode, Player, PlayerCamera, PlayerSet},
    projectile::{fire_carried, Blast, Bullet, BulletAssets},
    ship::{Ship, Thrusters},
};

pub struct ArmsPlugin;

impl Plugin for ArmsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup)
            .add_systems(Update, (fire_control.after(PlayerSet).after(crate::ship::ShipSim), recover, shimmer))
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
}

/// A ship's weapons.
#[derive(Component)]
pub struct Arms {
    pub race: Race,
    pub mounts: Vec<Mount>,
    pub cool: f32,
    pub cool2: f32,
    pub next: usize,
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
    let mounts = place(built, class);
    let mut x = Ext::new(&kit, built);
    x.auto = false;
    for m in &mounts {
        let s = match class {
            Class::Fighter | Class::Bomber | Class::Runabout | Class::Small => 0.7,
            Class::Cargo => 1.8,
            Class::Warship => 3.4,
            Class::Big => 3.0,
            Class::Station => 4.2,
        } * if race == Race::Ancient { 2.0 } else { 1.0 };
        model(&mut x, &kit, race, m, s);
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
    cx.c.entity(built.root).insert((
        Health::new(hp),
        Defence { race, shield, shield_max: shield, since_hit: 99.0, radius: longest * 0.55, disabled: false },
        Arms { race, mounts, cool: 0.0, cool2: 0.0, next: 0 },
    ));
}

/// Where the guns go: forward guns low on the bow for small craft, turrets
/// along the spine, belly and flanks of anything bigger, clear of the
/// docking collars.
fn place(built: &Built, class: Class) -> Vec<Mount> {
    let Some(body) = built.hull.vols.iter().filter(|v| v.cx == 0.0).max_by(|a, b| {
        let (a0, a1) = a.z_range();
        let (b0, b1) = b.z_range();
        (a1 - a0).total_cmp(&(b1 - b0))
    }) else {
        return Vec::new();
    };
    let (z0, z1) = body.z_range();
    let len = z1 - z0;
    let on = |f: f32, th: f32, fixed: bool| {
        let z = z0 + len * f;
        let (p, n) = body.surface(z, th);
        Mount { at: p, up: n, fixed }
    };
    // Flank mounts slide clear of any collar on that side.
    let clear = |m: Mount| -> Mount {
        let mut m = m;
        for (_, face, out) in &built.locks {
            if out.x * m.up.x > 0.3 && (m.at.z - face.z).abs() < 9.0 {
                let z = face.z + if m.at.z < face.z { -9.0 } else { 9.0 };
                let th = if m.up.x > 0.0 { 0.0 } else { PI };
                let (p, n) = body.surface(z.clamp(z0 + len * 0.1, z1 - len * 0.1), th);
                m = Mount { at: p, up: n, fixed: m.fixed };
            }
        }
        m
    };
    let (top, bottom, port, stbd) = (FRAC_PI_2, -FRAC_PI_2, PI, 0.0);
    let mut v = Vec::new();
    match class {
        Class::Fighter | Class::Small => {
            v.push(on(0.28, bottom + 0.55, true));
            v.push(on(0.28, bottom - 0.55, true));
        }
        Class::Bomber => {
            v.push(on(0.26, bottom + 0.5, true));
            v.push(on(0.26, bottom - 0.5, true));
            v.push(on(0.62, top, false));
        }
        Class::Runabout => {
            v.push(on(0.25, bottom, true));
            v.push(on(0.7, top, false));
        }
        Class::Cargo => {
            for f in [0.18, 0.82] {
                v.push(on(f, top, false));
            }
            v.push(on(0.5, bottom, false));
        }
        Class::Warship => {
            for f in [0.18, 0.3, 0.72, 0.84] {
                v.push(on(f, top, false));
            }
            for f in [0.25, 0.55, 0.8] {
                v.push(clear(on(f, port, false)));
                v.push(clear(on(f, stbd, false)));
            }
            for f in [0.35, 0.65] {
                v.push(on(f, bottom, false));
            }
        }
        Class::Big => {
            for f in [0.15, 0.5, 0.85] {
                v.push(on(f, top, false));
                v.push(on(f, bottom, false));
            }
            for f in [0.3, 0.7] {
                v.push(clear(on(f, port + 0.6, false)));
                v.push(clear(on(f, stbd - 0.6, false)));
            }
        }
        Class::Station => {
            for f in [0.12, 0.38, 0.62, 0.88] {
                v.push(on(f, top, false));
                v.push(on(f, bottom, false));
            }
        }
    }
    v
}

/// The race's gun, at a mount, `s` its scale.
fn model(x: &mut Ext, kit: &Kit, race: Race, m: &Mount, s: f32) {
    let rot = Quat::from_rotation_arc(Vec3::Y, m.up.normalize_or(Vec3::Y));
    let at = m.at;
    let t = |p: Vec3| at + rot * (p * s);
    let fwd = rot * along(); // a cylinder's axis laid along Z, in mount space
    match race {
        Race::Human => {
            // A squared-off turret with twin barrels; fixed guns are a shrouded barrel.
            if m.fixed {
                x.add(Cuboid::new(0.5 * s, 0.4 * s, 1.6 * s), &kit.hull_dark, Transform::from_translation(t(Vec3::new(0.0, 0.1, 0.0))).with_rotation(rot));
                x.add(Cylinder::new(0.09 * s, 2.2 * s), &kit.metal, Transform::from_translation(t(Vec3::new(0.0, 0.1, -1.6))).with_rotation(fwd));
            } else {
                x.add(Cylinder::new(0.75 * s, 0.3 * s), &kit.hull_dark, Transform::from_translation(t(Vec3::new(0.0, 0.1, 0.0))).with_rotation(rot));
                x.add(Cuboid::new(1.1 * s, 0.55 * s, 1.3 * s), &kit.hull, Transform::from_translation(t(Vec3::new(0.0, 0.5, 0.1))).with_rotation(rot));
                for o in [-0.25f32, 0.25] {
                    x.add(Cylinder::new(0.08 * s, 1.8 * s), &kit.metal, Transform::from_translation(t(Vec3::new(o, 0.55, -1.3))).with_rotation(fwd));
                }
                // A missile box behind it: six tubes.
                x.add(Cuboid::new(0.9 * s, 0.6 * s, 0.7 * s), &kit.accent, Transform::from_translation(t(Vec3::new(0.0, 0.45, 1.25))).with_rotation(rot));
            }
        }
        Race::Tessari => {
            // A slender gold lance on a pearl dome, a glowing ring at its tip.
            x.add(Sphere::new(0.55 * s).mesh().uv(16, 8), &kit.hull, Transform::from_translation(t(Vec3::ZERO)).with_rotation(rot));
            let n = if m.fixed { 1 } else { 1 };
            for _ in 0..n {
                x.add(Cylinder::new(0.06 * s, 3.0 * s), &kit.accent, Transform::from_translation(t(Vec3::new(0.0, 0.4, -1.5))).with_rotation(fwd));
                x.glow(Torus::new(0.1 * s, 0.17 * s), &kit.glow, Transform::from_translation(t(Vec3::new(0.0, 0.4, -3.0))).with_rotation(fwd));
            }
        }
        Race::Vorr => {
            // A heavy slab of a turret, one fat barrel and a blast collar.
            x.add(Cuboid::new(1.4 * s, 0.7 * s, 1.6 * s), &kit.hull_dark, Transform::from_translation(t(Vec3::new(0.0, 0.3, 0.0))).with_rotation(rot));
            x.add(Cuboid::new(0.9 * s, 0.4 * s, 0.9 * s), &kit.accent, Transform::from_translation(t(Vec3::new(0.0, 0.75, 0.3))).with_rotation(rot));
            x.add(Cylinder::new(0.22 * s, 2.2 * s), &kit.metal, Transform::from_translation(t(Vec3::new(0.0, 0.4, -1.7))).with_rotation(fwd));
            x.add(Cylinder::new(0.32 * s, 0.4 * s), &kit.hull_dark, Transform::from_translation(t(Vec3::new(0.0, 0.4, -2.7))).with_rotation(fwd));
        }
        Race::Ixil => {
            // A swollen bulb with a glowing mouth and two feelers.
            x.add(Sphere::new(0.7 * s).mesh().uv(12, 8), &kit.hull_dark, Transform::from_translation(t(Vec3::new(0.0, 0.2, 0.0))).with_rotation(rot).with_scale(Vec3::new(1.0, 0.8, 1.4)));
            x.glow(Sphere::new(0.25 * s).mesh().uv(10, 6), &kit.glow, Transform::from_translation(t(Vec3::new(0.0, 0.35, -0.9))).with_rotation(rot));
            for o in [-1.0f32, 1.0] {
                let a = t(Vec3::new(o * 0.4, 0.4, -0.5));
                let b = t(Vec3::new(o * 0.7, 0.6, -1.8));
                x.add(Cone { radius: 0.08 * s, height: (b - a).length() }.mesh().resolution(5).build(), &kit.hull, Transform::from_translation((a + b) * 0.5).with_rotation(Quat::from_rotation_arc(Vec3::Y, (b - a).normalize())));
            }
        }
        Race::Oruun => {
            // A drum turret: a squat cylinder in a ring, the caster's two
            // electrode horns forward, a mine drum on its back.
            x.add(Cylinder::new(0.7 * s, 0.5 * s), &kit.hull_dark, Transform::from_translation(t(Vec3::new(0.0, 0.2, 0.0))).with_rotation(rot));
            x.add(Torus::new(0.7 * s, 0.82 * s), &kit.accent, Transform::from_translation(t(Vec3::new(0.0, 0.45, 0.0))).with_rotation(rot));
            x.add(Cylinder::new(0.45 * s, 0.7 * s), &kit.hull, Transform::from_translation(t(Vec3::new(0.0, 0.75, 0.0))).with_rotation(rot));
            for o in [-1.0f32, 1.0] {
                x.add(Cylinder::new(0.07 * s, 1.6 * s), &kit.metal, Transform::from_translation(t(Vec3::new(o * 0.22, 0.8, -1.1))).with_rotation(fwd));
                x.glow(Sphere::new(0.1 * s).mesh().ico(1).unwrap(), &kit.glow, Transform::from_translation(t(Vec3::new(o * 0.22, 0.8, -1.9))));
            }
            if !m.fixed {
                x.add(Cylinder::new(0.3 * s, 0.6 * s), &kit.accent, Transform::from_translation(t(Vec3::new(0.0, 0.85, 0.75))).with_rotation(rot * Quat::from_rotation_z(FRAC_PI_2)));
            }
        }
        Race::Silent => {
            // A small eye of their own: a dark rim round a dome of green.
            x.add(Torus::new(0.45 * s, 0.7 * s), &kit.hull_dark, Transform::from_translation(t(Vec3::new(0.0, 0.05, 0.0))).with_rotation(rot));
            x.glow(Sphere::new(0.4 * s).mesh().uv(12, 8), &kit.glow, Transform::from_translation(t(Vec3::ZERO)).with_rotation(rot).with_scale(Vec3::new(1.0, 0.4, 1.0)));
        }
        Race::Ancient => {
            // A black ring round a dead eye.
            x.add(Torus::new(0.55 * s, 0.8 * s), &kit.hull_dark, Transform::from_translation(t(Vec3::new(0.0, 0.15, 0.0))).with_rotation(rot));
            x.glow(Sphere::new(0.4 * s).mesh().uv(10, 8), &kit.floor_glow, Transform::from_translation(t(Vec3::new(0.0, 0.1, 0.0))).with_rotation(rot).with_scale(Vec3::new(1.0, 0.5, 1.0)));
        }
    }
}

/// Your guns, while you fly a fleet craft: left mouse the primary (the
/// mounts fire in turn at where you're looking), B the secondary.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn fire_control(
    mut commands: Commands,
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    controls: Res<Controls>,
    bullets: Option<Res<BulletAssets>>,
    aa: Option<Res<ArmsAssets>>,
    mut sfx: ResMut<SfxQueue>,
    player: Single<(&Player, &ChildOf)>,
    camera: Single<&GlobalTransform, With<PlayerCamera>>,
    is_ship: Query<(), With<Ship>>,
    parents: Query<&ChildOf>,
    mut armed: Query<(Entity, &mut Arms, &Ship, &GlobalTransform, Option<&Defence>)>,
) {
    let dt = time.delta_secs();
    for (_, mut a, ..) in &mut armed {
        a.cool = (a.cool - dt).max(0.0);
        a.cool2 = (a.cool2 - dt).max(0.0);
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
    let lag = ship.vel * dt;
    // Fixed guns fire down the nose (converging 1.5 km out), whatever the
    // chase camera is looking at; turrets swing to where you look (drag the
    // view round with the right button), as far as their arc allows.
    let look = camera.translation() + camera.forward().as_vec3() * 1500.0 + lag;
    let bore = gt.translation() + gt.forward().as_vec3() * 1500.0 + lag;
    let aim_for = |m: &Mount| -> Vec3 {
        if m.fixed {
            return bore;
        }
        let from = gt.transform_point(m.at);
        let up = (gt.rotation() * m.up).normalize_or(Vec3::Y);
        if (look - from).normalize_or_zero().dot(up) > -0.05 { look } else { bore }
    };
    let race = arms.race;
    let (pt, st) = timing(race);
    let shoot = |commands: &mut Commands, from: Vec3, dir: Vec3, speed: f32, dmg: f32, heavy: bool, blast: f32, scale: Vec3, mat: &Handle<StandardMaterial>| {
        let b = fire_carried(commands, &bullets, None, from, dir * speed, ship.vel, dmg, Some(e), heavy);

        let mut ec = commands.entity(b);
        ec.insert((MeshMaterial3d(mat.clone()), Transform::from_translation(from).looking_to(dir, if dir.y.abs() > 0.9 { Vec3::X } else { Vec3::Y }).with_scale(scale), Tracer(scale)));
        if blast > 0.0 {
            ec.insert(Blast(blast));
        }
    };
    let i = idx(race);
    if mouse.pressed(MouseButton::Left) && arms.cool <= 0.0 {
        arms.cool = pt;
        // (Turrets that can't bear on where you look wait their turn.)
        let n = arms.mounts.len();
        let bears = |m: &Mount| m.fixed || aim_for(m) == look;
        let k = (0..n).map(|j| (arms.next + j) % n).find(|&j| bears(&arms.mounts[j])).unwrap_or(arms.next % n);
        let m = arms.mounts[k];
        arms.next = k + 1;
        let from = gt.transform_point(m.at + m.up * 0.6) + lag;
        let dir = (aim_for(&m) - from).normalize_or(gt.forward().as_vec3());
        match race {
            Race::Human => {
                shoot(&mut commands, from, dir, 900.0, 3.0, false, 0.0, Vec3::new(0.05, 0.05, 1.4), &aa.round[i]);
                sfx.play(Sfx::Carbine, from, 1.0);
            }
            Race::Tessari => {
                shoot(&mut commands, from, dir, 2600.0, 7.0, false, 0.0, Vec3::new(0.06, 0.06, 18.0), &aa.round[i]);
                sfx.play(Sfx::Beep, from, 1.2);
            }
            Race::Vorr => {
                shoot(&mut commands, from, dir, 600.0, 10.0, true, 6.0, Vec3::new(0.25, 0.25, 2.5), &aa.round[i]);
                sfx.play(Sfx::Cannon, from, 1.4);
            }
            Race::Ixil => {
                shoot(&mut commands, from, dir, 420.0, 7.0, true, 4.0, Vec3::new(0.45, 0.45, 1.2), &aa.round[i]);
                sfx.play(Sfx::Hiss, from, 1.2);
            }
            Race::Oruun => {
                // An arc: a jagged bolt, two forks off it.
                for k in 0..3 {
                    let j = Vec3::new((k as f32 * 2.1).sin(), (k as f32 * 3.7).cos(), 0.0) * 0.006 * k as f32;
                    shoot(&mut commands, from, (dir + gt.rotation() * j).normalize(), 1400.0, if k == 0 { 4.0 } else { 1.5 }, false, 0.0, Vec3::new(0.07, 0.07, 7.0), &aa.round[i]);
                }
                sfx.play(Sfx::Beep, from, 0.8);
            }
            Race::Silent => {
                // The stare: a needle of green, there and gone.
                shoot(&mut commands, from, dir, 2400.0, 6.0, false, 0.0, Vec3::new(0.09, 0.09, 14.0), &aa.round[i]);
                sfx.play(Sfx::Beep, from, 0.5);
            }
            Race::Ancient => {
                // The keening: one long, slow, terrible note of light.
                shoot(&mut commands, from, dir, 3200.0, 22.0, true, 3.0, Vec3::new(0.12, 0.12, 30.0), &aa.round[i]);
                sfx.play(Sfx::Gate, from, 0.6);
            }
        }
    }
    if keys.just_pressed(KeyCode::KeyB) && arms.cool2 <= 0.0 {
        arms.cool2 = st;
        let fwd = gt.forward().as_vec3();
        let up = gt.up().as_vec3();
        let right = gt.right().as_vec3();
        let from = gt.transform_point(arms.mounts[0].at + arms.mounts[0].up * 1.2) + lag;
        let dir = (aim_for(&arms.mounts[0]) - from).normalize_or(fwd);
        match race {
            Race::Human => {
                // A pair of Hammers off the rails.
                for o in [-1.0f32, 1.0] {
                    shoot(&mut commands, from + right * o * 1.2, (dir + right * o * 0.01).normalize(), 280.0, 45.0, true, 10.0, Vec3::new(0.3, 0.3, 2.2), &aa.heavy[i]);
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
                    shoot(&mut commands, from + right * o * 2.0, (dir + right * o * 0.04).normalize(), 110.0, 90.0, true, 22.0, Vec3::splat(1.1), &aa.heavy[i]);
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
