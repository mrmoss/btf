//! Dressing a hull from outside: drives, fins, ribs, lights, turrets. All
//! batched per material so a ship is a few draw calls, whatever its detail.

use bevy::{light::NotShadowCaster, prelude::*};
use std::f32::consts::FRAC_PI_2;

use super::{
    batch::{Batches, Solid},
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
    /// Over each window, close to the skin: carved out too.
    pub shells: Vec<Solid>,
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
    pub ports: Vec<Entity>,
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
    pub name: &'static str,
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
            shells: built.shells.clone(),
            spinners: Vec::new(),
            beacons: Vec::new(),
            hull: built.hull.clone(),
            locks: built.locks.clone(),
            ports: built.ports.clone(),
            windows: built.windows.clone(),
            seed,
            dark: built.dark,
            auto: true,
            navs: 0,
            marks: Batches::default(),
            work_lens: Batches::default(),
            beams: Vec::new(),
            name: built.name,
        }
    }

    pub fn add(&mut self, mesh: impl Into<Mesh>, mat: &Handle<StandardMaterial>, t: Transform) {
        let mesh = mesh.into();
        if !self.clutter(&mesh, &t) {
            self.solid.add(mesh, mat, t);
        }
    }

    pub fn glow(&mut self, mesh: impl Into<Mesh>, mat: &Handle<StandardMaterial>, t: Transform) {
        let mesh = mesh.into();
        if !self.clutter(&mesh, &t) {
            self.lit.add(mesh, mat, t);
        }
    }

    /// How far the hull and everything on it reaches out on one side
    /// (`sgn`) round a collar's face: a metre grid over z and y.
    fn reach_round(&self, face: Vec3, sgn: f32) -> crate::docking::CollarReach {
        let (nz, ny) = (160usize, 56usize);
        let (z0, y0) = (face.z - 80.0, face.y - 26.0);
        let mut reach = vec![0.0f32; nz * ny];
        for iz in 0..nz {
            for iy in 0..ny {
                let mut m = 0.0f32;
                for dz in [0.0, 0.5, 1.0] {
                    for dy in [0.0, 0.5, 1.0] {
                        let (z, y) = (z0 + iz as f32 + dz, y0 + iy as f32 + dy);
                        for v in &self.hull.vols {
                            let hw = v.half_width(z, y);
                            if hw > 0.0 {
                                m = m.max(sgn * v.cx + hw);
                            }
                        }
                    }
                }
                reach[iz * ny + iy] = m;
            }
        }
        for b in [&self.solid, &self.lit] {
            for (_, bt) in &b.list {
                for t in bt.tris() {
                    let out = t.iter().map(|p| sgn * p.x).fold(f32::MIN, f32::max);
                    if out <= 0.0 {
                        continue;
                    }
                    let (lo, hi) = (t[0].min(t[1]).min(t[2]), t[0].max(t[1]).max(t[2]));
                    let (a, b) = (((lo.z - z0).floor().max(0.0) as usize), ((hi.z - z0).floor() as isize).min(nz as isize - 1));
                    let (c, d) = (((lo.y - y0).floor().max(0.0) as usize), ((hi.y - y0).floor() as isize).min(ny as isize - 1));
                    if b < 0 || d < 0 {
                        continue;
                    }
                    for iz in a..=b as usize {
                        for iy in c..=d as usize {
                            let r = &mut reach[iz * ny + iy];
                            *r = r.max(out);
                        }
                    }
                }
            }
        }
        crate::docking::CollarReach { face, at: face.x.abs(), z0, y0, nz, ny, reach }
    }

    /// A small part standing proud of the skin in a docking collar's way
    /// (out along it from the hull, any distance): left off. (Big ones, a
    /// wing or a pod, are placed clear by the design itself.)
    fn clutter(&self, mesh: &Mesh, t: &Transform) -> bool {
        use bevy::mesh::VertexAttributeValues;
        if self.locks.is_empty() {
            return false;
        }
        let Some(VertexAttributeValues::Float32x3(p)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else { return false };
        let (mut lo, mut hi) = (Vec3::MAX, Vec3::MIN);
        for q in p {
            let w = t.transform_point(Vec3::from(*q));
            lo = lo.min(w);
            hi = hi.max(w);
        }
        if (hi - lo).max_element() > 3.0 {
            return false;
        }
        self.locks.iter().any(|(_, face, out)| {
            let s = out.x.signum();
            let (near, far) = if s > 0.0 { (lo.x, hi.x) } else { (-hi.x, -lo.x) };
            let c = (lo + hi) * 0.5;
            let skin = self.hull.skin_x(c.z, c.y);
            far > skin + 0.25 && far > self.hull.skin_x(face.z, face.y + 1.2) - 0.4 && near < face.x.abs() + 30.0 && hi.y > face.y - 0.6 && lo.y < face.y + 2.9 && hi.z > face.z - 1.2 && lo.z < face.z + 1.2
        })
    }

    /// Ages an Ancient hull: ages adrift have caked it. Drifts of grey-brown
    /// dust and accreted grit lie thick on its upper and forward faces,
    /// streaks of it trail aft, and here and there a plate is scoured dark
    /// or gone. (Clear of its collars and its glass.)
    fn crust(&mut self, cx: &mut Ctx) {
        use crate::textures::hash3;
        let dust = cx.materials.add(StandardMaterial { base_color: Color::srgb(0.27, 0.24, 0.2), perceptual_roughness: 1.0, reflectance: 0.08, ..default() });
        let grit = cx.materials.add(StandardMaterial { base_color: Color::srgb(0.17, 0.15, 0.13), perceptual_roughness: 1.0, reflectance: 0.05, ..default() });
        let scour = cx.materials.add(StandardMaterial { base_color: Color::srgb(0.035, 0.03, 0.028), perceptual_roughness: 0.95, reflectance: 0.04, ..default() });
        let seed = self.seed as i32;
        let clear = |p: Vec3, this: &Self| {
            this.locks.iter().all(|(_, face, _)| face.distance(p) > 5.0) && this.windows.iter().all(|(c, _, h)| c.distance(p) > h.length() + 2.5)
        };
        let vols = self.hull.vols.clone();
        for (vi, v) in vols.iter().enumerate() {
            let (z0, z1) = v.z_range();
            let len = z1 - z0;
            let n = (len * 1.6) as i32 + 12;
            for i in 0..n {
                let h = |k: i32| hash3(seed + vi as i32 * 7919, i, k, 41);
                let z = z0 + len * (0.03 + 0.94 * h(0));
                // (Settled mostly on top and on the forward-facing slopes.)
                let theta = if h(1) < 0.7 { std::f32::consts::FRAC_PI_2 + (h(2) - 0.5) * 2.2 } else { h(2) * std::f32::consts::TAU };
                let (p, nrm) = v.surface(z, theta);
                if !clear(p, self) {
                    continue;
                }
                let r = 0.8 + h(3) * h(3) * 4.5;
                let rot = Quat::from_rotation_arc(Vec3::Y, nrm) * Quat::from_rotation_y(h(4) * std::f32::consts::TAU);
                let mesh = lump(seed ^ (vi as i32 * 31 + i), 0.35);
                let (mat, flat) = match (h(5) * 10.0) as i32 {
                    0..=5 => (&dust, 0.22),
                    6..=8 => (&grit, 0.35),
                    _ => (&scour, 0.06),
                };
                self.solid.add(mesh, if flat < 0.1 { &scour } else { mat }, Transform::from_translation(p - nrm * r * flat * 0.3).with_rotation(rot).with_scale(Vec3::new(r, r * flat, r * (1.0 + h(6) * 1.6))));
                // A streak of it trailing aft.
                if h(7) < 0.35 {
                    let sl = 4.0 + h(8) * 14.0;
                    let (q, qn) = v.surface((z + sl * 0.5).min(z1), theta);
                    if clear(q, self) {
                        let r2 = Quat::from_rotation_arc(Vec3::Y, qn);
                        self.solid.add(Cuboid::new(r * 0.5, 0.06, sl), &grit, Transform::from_translation(q + qn * 0.02).with_rotation(r2));
                    }
                }
            }
        }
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
            // (On a blunt prow, on its face; on a pointed one, a little
            // back from the tip. Never over a window: below it.)
            let k = if body.keys[0].rx > 1.5 { body.keys[0] } else { body.at(z0 + (z1 - z0) * 0.04).unwrap_or(body.keys[0]) };
            let mut at = Vec3::new(body.cx, k.cy - k.ry * 0.45, k.z - 0.25);
            let over = |p: Vec3| self.windows.iter().any(|(c, o, half)| o.z < -0.7 && (p.x - c.x).abs() < half.x + 0.6 && (p.y - c.y).abs() < half.y + 0.6);
            if over(at) {
                at.y = k.cy - k.ry * 0.85;
                if over(at) {
                    // (The glass fills the prow: under the chin, then.)
                    let (p, n) = body.surface(k.z + 1.5, -std::f32::consts::FRAC_PI_2);
                    at = p + n * 0.3;
                }
            }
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
        if self.kit.race == super::kit::Race::Ancient {
            self.crust(cx);
        }
        if self.auto {
            super::greeble::dress(&mut self);
            self.lamps(cx, flyable || cx.helm);
        }
        let kit = self.kit;
        let root = self.root;
        // Running dark, the race's glows (seams, rims, lit ports) are down to
        // a trace: only the drives can't be hidden.
        if self.dark {
            let dim = |cx: &mut Ctx, b: &mut Batches| {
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
        // (BTF_COLLARCHECK: anything of the outside in a collar's way.)
        if std::env::var_os("BTF_COLLARCHECK").is_some() {
            for (k, (_, face, out)) in self.locks.iter().enumerate() {
                let s = out.x.signum();
                let inner = self.hull.skin_x(face.z, face.y + 1.2) - 0.4;
                let lo = Vec3::new(if s > 0.0 { inner } else { face.x - 30.0 }, face.y - 0.6, face.z - 1.2);
                let hi = Vec3::new(if s > 0.0 { face.x + 30.0 } else { -inner }, face.y + 2.9, face.z + 1.2);
                // (Not what lies on the skin: bands, plates, lights.)
                let hull = &self.hull;
                let proud = |p: [Vec3; 3]| p.iter().any(|q| q.x.abs() - hull.skin_x(q.z, q.y) > std::env::var("BTF_COLLARCHECK").ok().and_then(|v| v.parse().ok()).unwrap_or(0.25));
                let (n, a, b) = self.solid.hits_in(lo, hi, proud);
                let (n2, a2, b2) = self.lit.hits_in(lo, hi, proud);
                let (n, a, b) = (n + n2, a.min(a2), b.max(b2));
                if n > 0 {
                    eprintln!("COLLARCHECK {} lock {} at {:.1},{:.1},{:.1}: {n} tris in its way, x {:.1}..{:.1} y {:.1}..{:.1} z {:.1}..{:.1}{}", self.name, k + 1, face.x, face.y, face.z, a.x, b.x, a.y, b.y, a.z, b.z, if self.auto { "" } else { " (arms/extra)" });
                }
            }
        }
        // How far it all reaches out round each collar, for what docks there.
        if self.auto {
            for ((_, face, out), port) in self.locks.iter().zip(&self.ports) {
                let r = self.reach_round(*face, out.x.signum());
                if std::env::var_os("BTF_COLLARCHECK").is_some() {
                    let probe = crate::ship::Airlock { center: Vec3::new(4.0, 0.0, 0.0), outward: Vec3::X };
                    let x = r.fit(&probe, (Vec3::new(-10.0, -3.0, -10.0), Vec3::new(10.0, 4.0, 10.0)));
                    eprintln!("COLLARREACH {} lock at {:.1},{:.1},{:.1}: runs out {x:.1} m more for a 20 m craft", self.name, face.x, face.y, face.z);
                }
                cx.c.entity(*port).insert(r);
            }
        }
        // How big it all is, for collars reaching out to it.
        if self.auto {
            let hull = self.hull.bounds();
            let (lo, hi) = self.solid.bounds().map_or(hull, |(a, b)| (a.min(hull.0), b.max(hull.1)));
            cx.c.entity(root).insert(crate::ship::Span(lo, hi));
        }
        // What's carved: the walkable spaces, and the skin over the windows.
        let mut carve: Vec<Solid> = self.cuts.iter().map(|(a, b)| Solid::of_box(*a, *b)).collect();
        carve.extend(self.shells.iter().cloned());
        // And a way out along each collar, through anything it passes
        // (a rib, a band round the hull).
        for (_, face, out) in &self.locks {
            let sgn = out.x.signum();
            let inner = self.hull.skin_x(face.z, face.y + 1.2) - 0.6;
            let (x0, x1) = if sgn > 0.0 { (inner, face.x + 40.0) } else { (face.x - 40.0, -inner) };
            carve.push(Solid::of_box(Vec3::new(x0, face.y - 0.55, face.z - 1.2), Vec3::new(x1, face.y + 2.85, face.z + 1.2)));
        }
        let mut marks = std::mem::take(&mut self.marks);
        marks.carve_solids(&carve);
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
        // Anything cut open is open: draw it from both sides, so it never
        // shows as a hole from behind.
        let mut opened = solid.carve_solids(&carve);
        opened.extend(lit.carve_solids(&carve));
        for b in [&mut solid, &mut lit] {
            for (mat, _) in &mut b.list {
                if opened.iter().any(|m| m.id() == mat.id()) {
                    if let Some(m) = cx.materials.get(&*mat).cloned() {
                        *mat = cx.materials.add(StandardMaterial { double_sided: true, cull_mode: None, ..m });
                    }
                }
            }
        }
        // (What's on the hull, for its turrets to keep their guns off.)
        if self.auto {
            let tris: Vec<[Vec3; 3]> = solid.list.iter().flat_map(|(_, b)| b.tris()).collect();
            cx.skins.push((root, tris));
        }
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

/// An irregular lump (unit size, the sphere roughened by `rough`).
fn lump(seed: i32, rough: f32) -> Mesh {
    use bevy::mesh::VertexAttributeValues;
    let mut m = Sphere::new(1.0).mesh().ico(1).unwrap();
    if let Some(VertexAttributeValues::Float32x3(ps)) = m.attribute_mut(Mesh::ATTRIBUTE_POSITION) {
        for p in ps.iter_mut() {
            let v = Vec3::from(*p);
            let k = (v * 7.0).round().as_ivec3();
            let j = 1.0 + (crate::textures::hash3(seed ^ k.x, k.y, k.z, 5) - 0.5) * 2.0 * rough;
            *p = (v * j).to_array();
        }
    }
    m.duplicate_vertices();
    m.compute_flat_normals();
    m
}
