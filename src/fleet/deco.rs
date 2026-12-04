//! Dressing a hull from outside: drives, fins, ribs, lights, turrets. All
//! batched per material so a ship is a few draw calls, whatever its detail.

use bevy::{light::NotShadowCaster, prelude::*};
use std::f32::consts::FRAC_PI_2;

use super::{
    batch::Batches,
    hull::{Hull, Volume},
    kit::{Kit, Race},
    plan::{finish, Built, Ctx},
};

pub(crate) struct Ext<'k> {
    pub kit: &'k Kit,
    pub solid: Batches,
    pub lit: Batches,
    pub root: Entity,
    /// Flyable craft: their drive glows answer the throttle.
    pub engines: Vec<(Vec3, f32, f32, Vec3)>,
    /// The ship's walkable spaces, carved out of everything added here.
    pub cuts: Vec<(Vec3, Vec3)>,
    /// Parts that turn on their own (Oruun gyre wheels): a pivot in ship
    /// space, its rotation, the spin (rad/s about the pivot's local Y), and
    /// what's on it, in pivot space.
    pub spinners: Vec<(Vec3, Quat, f32, Batches, Batches)>,
    /// Blinking beacons: where, how big, red or white, phase.
    pub beacons: Vec<(Vec3, f32, bool, f32)>,
    /// The ship's hull, docking collars and windows (greebles and lights
    /// keep clear of them), and a seed for its greebles.
    pub hull: Hull,
    pub locks: Vec<(usize, Vec3, Vec3)>,
    pub windows: Vec<(Vec3, Vec3, Vec2)>,
    pub seed: u32,
    /// Running dark: no running lights, beacons or floods; glows dimmed.
    pub dark: bool,
    /// Dress the hull (greebles, running lights, floods) when finished.
    /// Off for anything that isn't a ship's own decoration pass.
    pub auto: bool,
    /// Running lights the builder placed itself.
    pub navs: usize,
    /// Lenses of the marker lights and of the work lights: each lit only
    /// while its lights are on.
    pub marks: Batches,
    pub work_lens: Batches,
    /// Work-light beams (lamp, rotation, length, radius, material): lit
    /// with the work lights.
    pub beams: Vec<(Vec3, Quat, f32, f32, [Handle<StandardMaterial>; 4])>,
}

/// A stretch of a beam of light: an open cone from the lamp (at the
/// origin) along -Z, `len` long and `r` across at the end, from `f0` to
/// `f1` of the way along. (The beam is four of these, each fainter.)
fn beam_mesh(len: f32, r: f32, f0: f32, f1: f32) -> Mesh {
    use bevy::asset::RenderAssetUsages;
    use bevy::mesh::{Indices, PrimitiveTopology};
    let n = 24;
    let (mut pos, mut nor, mut idx) = (Vec::new(), Vec::new(), Vec::new());
    for (k, f) in [f0, f1].into_iter().enumerate() {
        for i in 0..=n {
            let a = i as f32 / n as f32 * std::f32::consts::TAU;
            let rr = 0.08 + (r - 0.08) * f;
            pos.push([rr * a.cos(), rr * a.sin(), -len * f]);
            nor.push([a.cos(), a.sin(), 0.0]);
            if k > 0 && i < n {
                let (p0, p1) = (i as u32, (n + 1 + i) as u32);
                idx.extend_from_slice(&[p0, p1, p0 + 1, p0 + 1, p1, p1 + 1]);
            }
        }
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nor)
        .with_inserted_indices(Indices::U32(idx))
}

/// A floodlight on a hull lighting its collars and flanks: one of its
/// marker lights, and switched off when you're far away.
#[derive(Component)]
pub struct Floodlight;

/// A work light (searchlight, landing lights, side and belly floods, a
/// stern light): for seeing by. Off until whoever's at the helm puts them on.
#[derive(Component)]
pub struct WorkLight;

/// Holds a ship's marker lights (running lights, beacons): hidden as one.
#[derive(Component)]
pub struct MarkerSet;

/// Holds a ship's work-light lenses: hidden as one.
#[derive(Component)]
pub struct WorkLenses;

/// A ship's lights: work lights (L at the helm) and marker lights (N).
/// A ship running dark starts with its markers off.
#[derive(Component, Clone, Copy)]
pub struct ShipLights {
    pub work: bool,
    pub markers: bool,
}

pub fn along() -> Quat {
    Quat::from_rotation_x(FRAC_PI_2)
}

impl<'k> Ext<'k> {
    pub fn new(kit: &'k Kit, built: &Built) -> Self {
        let seed = built.name.bytes().fold(2166136261u32, |h, b| (h ^ b as u32).wrapping_mul(16777619));
        Self {
            kit,
            solid: Batches::default(),
            lit: Batches::default(),
            root: built.root,
            engines: Vec::new(),
            cuts: built.cuts.clone(),
            spinners: Vec::new(),
            beacons: Vec::new(),
            hull: built.hull.clone(),
            locks: built.locks.clone(),
            windows: built.windows.clone(),
            seed,
            dark: built.dark,
            auto: true,
            navs: 0,
            marks: Batches::default(),
            work_lens: Batches::default(),
            beams: Vec::new(),
        }
    }

    pub fn add(&mut self, mesh: impl Into<Mesh>, mat: &Handle<StandardMaterial>, t: Transform) {
        self.solid.add(mesh, mat, t);
    }

    pub fn glow(&mut self, mesh: impl Into<Mesh>, mat: &Handle<StandardMaterial>, t: Transform) {
        self.lit.add(mesh, mat, t);
    }

    pub fn boxed(&mut self, lo: Vec3, hi: Vec3, mat: &Handle<StandardMaterial>) {
        self.add(Cuboid::from_size(hi - lo), mat, Transform::from_translation((lo + hi) * 0.5));
    }

    /// A raised band round a hull body (a structural rib).
    pub fn rib(&mut self, v: &Volume, z: f32, w: f32, grow: f32, mat: &Handle<StandardMaterial>) {
        let m = v.ring(z, w, grow);
        self.add(m, mat, Transform::default());
    }

    /// A strip of skin along a body between two angles (seams, armour).
    pub fn band(&mut self, v: &Volume, z0: f32, z1: f32, a0: f32, a1: f32, grow: f32, mat: &Handle<StandardMaterial>, lit: bool) {
        let m = v.band(z0, z1, (a0, a1), grow, 6);
        if lit {
            self.glow(m, mat, Transform::default());
        } else {
            self.add(m, mat, Transform::default());
        }
    }

    /// A drive: a bell opening aft at `at`, radius `r`, and its glow.
    pub fn drive(&mut self, at: Vec3, r: f32, len: f32) {
        let k = self.kit;
        self.add(ConicalFrustum { radius_top: r * 0.55, radius_bottom: r, height: len }, &k.hull_dark, Transform::from_translation(at + Vec3::Z * len * 0.5).with_rotation(along()));
        self.add(Torus::new(r * 0.95, r * 1.08), &k.metal, Transform::from_translation(at + Vec3::Z * len).with_rotation(along()));
        self.engines.push((at + Vec3::Z * (len - 0.1), r * 0.92, 1.0, Vec3::Z));
    }

    /// A nozzle glow on its own (for organic or flush drives).
    pub fn nozzle(&mut self, at: Vec3, r: f32) {
        self.engines.push((at, r, 1.0, Vec3::Z));
    }

    /// A running light: a lens on a small housing. The lens is one of the
    /// ship's marker lights (lit only while they're on).
    pub fn light(&mut self, at: Vec3, r: f32, mat: &Handle<StandardMaterial>) {
        if mat.id() == self.kit.red.id() || mat.id() == self.kit.green.id() {
            self.navs += 1;
        }
        let r = r.min(0.35);
        self.add(Cylinder::new(r * 1.5, r * 0.8).mesh().resolution(8).build(), &self.kit.hull_dark.clone(), Transform::from_translation(at - Vec3::Y * r * 0.6));
        self.marks.add(Sphere::new(r).mesh().ico(1).unwrap(), mat, Transform::from_translation(at));
    }

    /// A floodlight's fixture at `at` aimed at `target`, and its light.
    #[allow(clippy::too_many_arguments)]
    fn flood(&mut self, cx: &mut Ctx, at: Vec3, target: Vec3, lumens: f32, range: f32, angle: f32, work: bool, shadows: bool) {
        // (A work lamp never sits on a door or a window: there are enough
        // of them round the hull that one can go without.)
        if work {
            let on_lock = self.locks.iter().any(|(_, face, out)| out.x * at.x > 0.0 && (at.z - face.z).abs() < 2.8 && (at.y - face.y - 1.1).abs() < 2.6);
            let on_window = self.windows.iter().any(|(c, n, half)| {
                let d = at - *c;
                let n = n.normalize_or(Vec3::Y);
                let u = if n.y.abs() > 0.9 { Vec3::X } else { n.cross(Vec3::Y).normalize_or(Vec3::X) };
                let v = n.cross(u);
                d.dot(n) > -1.0 && d.dot(u).abs() < half.x + 0.3 && d.dot(v).abs() < half.y + 0.3
            });
            if on_lock || on_window {
                return;
            }
        }
        let rot = Transform::from_translation(at).looking_at(target, if (target - at).normalize_or(Vec3::Z).y.abs() > 0.9 { Vec3::Z } else { Vec3::Y }).rotation;
        let s = (range / 60.0).clamp(0.35, 1.2);
        self.add(Cuboid::new(0.7, 0.5, 0.6).mesh().build(), &self.kit.hull_dark.clone(), Transform::from_translation(at - rot * Vec3::NEG_Z * 0.2 * s).with_rotation(rot).with_scale(Vec3::splat(s)));
        // The Ancients' lamps burn their own cold colour.
        let ancient = matches!(self.kit.race, Race::Ancient | Race::Silent);
        let lens = if ancient { self.kit.glow.clone() } else { self.kit.white.clone() };
        let lens_at = Transform::from_translation(at + rot * Vec3::NEG_Z * 0.11 * s).with_rotation(rot * Quat::from_rotation_y(std::f32::consts::PI));
        if work {
            self.work_lens.add(Circle::new(0.22 * s), &lens, lens_at);
            // A faint beam from the narrow lamps (searchlight, landing
            // lights), so you can see they're lit with nothing to light.
            if angle < 0.5 {
                let beam = cx.fa.beams[match self.kit.race {
                    Race::Ancient => 1,
                    Race::Silent => 2,
                    _ => 0,
                }]
                .clone();
                let len = (range * 0.35).clamp(10.0, 60.0);
                self.beams.push((at + rot * Vec3::NEG_Z * 0.15 * s, rot, len, len * angle.tan() * 0.8, beam));
            }
        } else {
            self.marks.add(Circle::new(0.22 * s), &lens, lens_at);
        }
        let color = match self.kit.race {
            Race::Ancient => Color::srgb(0.6, 1.0, 0.95),
            Race::Silent => Color::srgb(0.75, 1.0, 0.8),
            _ => Color::srgb(1.0, 0.94, 0.84),
        };
        let mut e = cx.c.spawn((
            SpotLight { color, intensity: lumens, range, radius: 0.1, shadows_enabled: shadows, outer_angle: angle, inner_angle: angle * 0.6, ..default() },
            Transform::from_translation(at).with_rotation(rot),
            Visibility::Hidden,
            crate::ship::HullPart,
            ChildOf(self.root),
        ));
        if work {
            e.insert(WorkLight);
        } else {
            e.insert(Floodlight);
        }
    }

    /// Running lights, beacons, floods at the collars and a searchlight at
    /// the bow: lights for being seen, for docking, and for seeing by.
    fn lamps(&mut self, cx: &mut Ctx, helm: bool) {
        let Some(body) = self.hull.vols.iter().max_by(|a, b| {
            let (a0, a1) = a.z_range();
            let (b0, b1) = b.z_range();
            (a1 - a0).total_cmp(&(b1 - b0))
        }) else {
            return;
        };
        let body = body.clone();
        let (z0, z1) = body.z_range();
        let wide = body.keys.iter().copied().fold(body.keys[0], |a, k| if k.rx > a.rx { k } else { a });
        let size = wide.rx.max(wide.ry);
        // (Neither the Ancients nor the Silent show running lights.)
        let ancient = matches!(self.kit.race, Race::Ancient | Race::Silent);
        if !ancient {
            // Port red, starboard green, white astern, if the builder didn't
            // place them; a red beacon on top and a white strobe under her.
            if self.navs == 0 {
                for (u, red) in [(0.5f32, true), (0.0, false)] {
                    if let Some((p, n)) = super::greeble::skin_point(&body, wide.z, u) {
                        let m = if red { self.kit.red.clone() } else { self.kit.green.clone() };
                        self.light(p + n * 0.25, (size * 0.02).clamp(0.12, 0.3), &m);
                    }
                }
            }
            let (p, n) = body.surface(z1 - (z1 - z0) * 0.04, std::f32::consts::FRAC_PI_2);
            let white = self.kit.white.clone();
            self.light(p + n * 0.3, (size * 0.02).clamp(0.12, 0.3), &white);
            let (p, n) = body.surface(wide.z, std::f32::consts::FRAC_PI_2);
            let ph = (self.seed % 100) as f32 * 0.03;
            self.beacons.push((p + n * 0.5, (size * 0.025).clamp(0.15, 0.45), true, ph));
            let (p, n) = body.surface(wide.z, -std::f32::consts::FRAC_PI_2);
            self.beacons.push((p + n * 0.5, (size * 0.02).clamp(0.12, 0.35), false, ph + 0.5));
            // Floods either side of each docking collar, lighting its ring
            // for whoever's coming in.
            for (_, face, out) in self.locks.clone() {
                for dz in [-4.5f32, 4.5] {
                    let z = face.z + dz;
                    let y = face.y + 3.4;
                    let Some(v) = self.hull.body_at(z, y).cloned() else { continue };
                    let th = v.theta_at(z, y, out.x.signum());
                    let (p, n) = v.surface(z, th);
                    self.flood(cx, p + n * 0.35, face + Vec3::Y * 1.2 + out * 0.5, 1_200_000.0, 22.0, 0.75, false, false);
                }
            }
            // Big ships light their own flanks.
            if size > 9.0 {
                for (k, zf) in [0.3f32, 0.7].into_iter().enumerate() {
                    let z = z0 + (z1 - z0) * zf;
                    let (p, n) = body.surface(z, std::f32::consts::FRAC_PI_2);
                    let side = if k == 0 { 1.0 } else { -1.0 };
                    let target = body.surface(z + 20.0, if side > 0.0 { 0.35 } else { std::f32::consts::PI - 0.35 }).0;
                    self.flood(cx, p + n * 0.6, target, 6_000_000.0, size * 4.0 + 20.0, 0.7, false, false);
                }
            }
        }
        // Work lights on anything with a helm: a searchlight in the bow,
        // landing lights under the chin, floods down each flank and under
        // the belly, and one astern, for backing up to things.
        if helm {
            let reach = (size * 25.0).clamp(150.0, 600.0);
            let k = body.at(z0 + (z1 - z0) * 0.04).unwrap_or(body.keys[0]);
            let at = Vec3::new(body.cx, k.cy - k.ry * 0.45, k.z - 0.2);
            self.flood(cx, at, at + Vec3::NEG_Z * 100.0 + Vec3::NEG_Y * 4.0, reach * reach * 600.0, reach, 0.25, true, true);
            // Landing lights: wide, forward and down, either side of the chin.
            let zl = z0 + (z1 - z0) * 0.12;
            if let Some(kl) = body.at(zl) {
                for s in [-1.0f32, 1.0] {
                    let p = Vec3::new(body.cx + s * kl.rx * 0.45, kl.cy - kl.ry * 0.8, zl);
                    let (p, n) = body.surface(zl, (p.y - kl.cy).atan2(s * kl.rx * 0.45));
                    let p = p + n * 0.2;
                    self.flood(cx, p, p + Vec3::new(s * 12.0, -30.0, -60.0), reach * reach * 120.0, reach * 0.5, 0.65, true, false);
                }
            }
            // Flank floods: out and down, midships, to see what's alongside.
            let zm = z0 + (z1 - z0) * 0.5;
            for s in [-1.0f32, 1.0] {
                let th = if s > 0.0 { 0.25 } else { std::f32::consts::PI - 0.25 };
                let (p, n) = body.surface(zm, th);
                let p = p + n * 0.3;
                self.flood(cx, p, p + Vec3::new(s * 40.0, -15.0, 0.0), reach * reach * 60.0, reach * 0.35, 0.8, true, false);
            }
            // The belly: straight down, wide.
            let (p, n) = body.surface(zm, -std::f32::consts::FRAC_PI_2);
            let p = p + n * 0.3;
            self.flood(cx, p, p + Vec3::NEG_Y * 50.0 + Vec3::NEG_Z * 5.0, reach * reach * 60.0, reach * 0.3, 0.9, true, false);
            // Astern.
            let ks = body.at(z1 - (z1 - z0) * 0.06).unwrap_or(*body.keys.last().unwrap());
            let p = Vec3::new(body.cx, ks.cy + ks.ry * 0.55, ks.z + 0.2);
            let top = body.surface(ks.z, std::f32::consts::FRAC_PI_2).0;
            let p = Vec3::new(p.x, p.y.min(top.y - 0.2), p.z);
            self.flood(cx, p, p + Vec3::Z * 60.0 + Vec3::NEG_Y * 6.0, reach * reach * 50.0, reach * 0.3, 0.6, true, false);
            // And the rest of the sphere round her, since you never know
            // where you'll need to look: straight up off the spine, up and
            // ahead off the brow, down and astern off the tail, and two
            // rings of quarter floods (fore ring angled ahead, aft ring
            // astern) at the four diagonals.
            let (p, n) = body.surface(zm, std::f32::consts::FRAC_PI_2);
            let p = p + n * 0.3;
            self.flood(cx, p, p + Vec3::Y * 50.0 + Vec3::NEG_Z * 4.0, reach * reach * 60.0, reach * 0.3, 0.9, true, false);
            let zb = z0 + (z1 - z0) * 0.1;
            let (p, n) = body.surface(zb, std::f32::consts::FRAC_PI_2);
            let p = p + n * 0.3;
            self.flood(cx, p, p + Vec3::new(0.0, 30.0, -50.0), reach * reach * 80.0, reach * 0.4, 0.6, true, false);
            let zt = z0 + (z1 - z0) * 0.9;
            let (p, n) = body.surface(zt, -std::f32::consts::FRAC_PI_2);
            let p = p + n * 0.3;
            self.flood(cx, p, p + Vec3::new(0.0, -30.0, 50.0), reach * reach * 50.0, reach * 0.3, 0.7, true, false);
            for (zf, ahead) in [(0.25f32, -1.0f32), (0.75, 1.0)] {
                let z = z0 + (z1 - z0) * zf;
                for th in [0.785f32, 2.356, -0.785, -2.356] {
                    let (p, n) = body.surface(z, th);
                    let p = p + n * 0.3;
                    let dir = (n.normalize_or(Vec3::Y) * 40.0 + Vec3::Z * ahead * 25.0).normalize();
                    self.flood(cx, p, p + dir * 50.0, reach * reach * 45.0, reach * 0.3, 0.75, true, false);
                }
            }
        }
    }

    /// A pod on the hull at `at` running along Z.
    pub fn pod(&mut self, at: Vec3, r: f32, len: f32, mat: &Handle<StandardMaterial>) {
        self.add(Capsule3d::new(r, len).mesh().build(), mat, Transform::from_translation(at).with_rotation(along()));
    }

    pub fn finish(mut self, cx: &mut Ctx, flyable: bool) {
        if self.auto {
            super::greeble::dress(&mut self);
            self.lamps(cx, flyable || cx.helm);
        }
        let kit = self.kit;
        let root = self.root;
        // Running dark, the race's glows (seams, rims, lit ports) are down to
        // a trace: only the drives can't be hidden.
        if self.dark {
            let mut dim = |cx: &mut Ctx, b: &mut Batches| {
                for (mat, _) in &mut b.list {
                    if mat.id() == kit.glow.id() || mat.id() == kit.window.id() {
                        if let Some(m) = cx.materials.get(&*mat).cloned() {
                            *mat = cx.materials.add(StandardMaterial { emissive: m.emissive * 0.08, ..m });
                        }
                    }
                }
            };
            dim(cx, &mut self.lit);
            for (.., lit) in &mut self.spinners {
                dim(cx, lit);
            }
        }
        // The marker lights (lenses and beacons) under one switch, and the
        // work lights' lenses under another.
        cx.c.entity(root).insert(ShipLights { work: false, markers: !self.dark });
        let markers = cx.c.spawn((Transform::default(), if self.dark { Visibility::Hidden } else { Visibility::Inherited }, MarkerSet, crate::ship::HullPart, ChildOf(root))).id();
        let lenses = cx.c.spawn((Transform::default(), Visibility::Hidden, WorkLenses, crate::ship::HullPart, ChildOf(root))).id();
        let mut marks = std::mem::take(&mut self.marks);
        marks.carve(&self.cuts);
        finish(cx, markers, marks, false);
        let work_lens = std::mem::take(&mut self.work_lens);
        finish(cx, lenses, work_lens, false);
        for (at, rot, len, r, mats) in std::mem::take(&mut self.beams) {
            for (k, (f0, f1)) in [(0.0, 0.1), (0.1, 0.28), (0.28, 0.6), (0.6, 1.0)].into_iter().enumerate() {
                let mesh = cx.meshes.add(beam_mesh(len, r, f0, f1));
                cx.c.spawn((Mesh3d(mesh), MeshMaterial3d(mats[k].clone()), Transform::from_translation(at).with_rotation(rot), NotShadowCaster, crate::ship::HullPart, ChildOf(lenses)));
            }
        }
        for (at, rot, rate, solid, lit) in self.spinners {
            let pivot = cx.c.spawn((Transform::from_translation(at).with_rotation(rot), Visibility::default(), crate::ship::Spin(Vec3::Y * rate), crate::ship::HullPart, ChildOf(root))).id();
            finish(cx, pivot, solid, true);
            finish(cx, pivot, lit, false);
        }
        if !self.beacons.is_empty() {
            let ball = cx.meshes.add(Sphere::new(1.0).mesh().ico(1).unwrap());
            for (at, r, red, phase) in &self.beacons {
                let mat = if *red { kit.red.clone() } else { kit.white.clone() };
                cx.c.spawn((
                    Mesh3d(ball.clone()),
                    MeshMaterial3d(mat),
                    Transform::from_translation(*at).with_scale(Vec3::splat(*r)),
                    NotShadowCaster,
                    crate::ship::Blinker { period: if *red { 2.4 } else { 3.0 }, phase: *phase, duty: 0.22 },
                    crate::ship::HullPart,
                    ChildOf(markers),
                ));
            }
        }
        for (at, r, power, _axis) in &self.engines {
            if flyable {
                let mat = cx.materials.add(StandardMaterial { base_color: Color::BLACK, emissive: LinearRgba::BLACK, ..default() });
                let col = cx.materials.get(&kit.glow).map(|m| m.emissive).unwrap_or(LinearRgba::rgb(3.0, 5.0, 12.0));
                let mesh = cx.meshes.add(Circle::new(*r));
                cx.c.spawn((
                    Mesh3d(mesh),
                    MeshMaterial3d(mat.clone()),
                    Transform::from_translation(*at),
                    NotShadowCaster,
                    crate::ship::EngineGlow { material: mat, color: col * *power, axis: -Vec3::Z, idle: 0.08 },
                    crate::ship::HullPart,
                    ChildOf(root),
                ));
            }
        }
        let mut lit = self.lit;
        if !flyable {
            for (at, r, ..) in &self.engines {
                lit.add(Circle::new(*r), &kit.glow, Transform::from_translation(*at));
            }
        }
        let mut solid = self.solid;
        solid.carve(&self.cuts);
        lit.carve(&self.cuts);
        finish(cx, root, solid, true);
        finish(cx, root, lit, false);
    }
}

/// Makes a small fleet craft flyable from its cockpit seat.
pub(crate) fn make_flyable(cx: &mut Ctx, built: &Built, hull: &Hull, name: &'static str, thr: crate::ship::Thrusters) {
    let (lo, hi) = hull.bounds();
    let len = hi.z - lo.z;
    let Some((_, face, out)) = built.locks.first().copied() else { return };
    cx.c.entity(built.root).insert((
        crate::ship::Ship::at_rest(),
        thr,
        crate::ship::Vessel { name, chase: Vec3::new(0.0, len * 0.3 + 3.0, len * 1.4 + 6.0), bounds: (lo - Vec3::splat(1.0), hi + Vec3::splat(1.0)) },
        crate::ship::HullClass::Freighter,
        crate::ship::Airlock { center: face, outward: out },
        crate::physics::HullRadius(len * 0.45),
    ));
}
