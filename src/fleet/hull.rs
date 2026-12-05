//! Hull volumes: smooth lofted shells through superellipse cross-sections.
//!
//! The same numbers that draw a hull also say how much room is inside it, so
//! decks are laid out *within* the shape you see from outside: a deck is as
//! wide as the hull is at that height, rooms taper with the bow, and a window
//! or airlock in an outer wall lands right where the hull skin is.
//!
//! Ship-local frame: -Z forward, +Y up, +X starboard.

use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};

/// One cross-section along the hull: at `z`, half-width `rx`, half-height
/// `ry`, centred at height `cy`.
#[derive(Clone, Copy, Debug)]
pub struct Key {
    pub z: f32,
    pub rx: f32,
    pub ry: f32,
    pub cy: f32,
}

pub const fn k(z: f32, rx: f32, ry: f32, cy: f32) -> Key {
    Key { z, rx, ry, cy }
}

/// A lofted hull body. `n` is the superellipse exponent (2 = ellipse,
/// 4+ = rounded box, below 2 = diamond-ish); `sides` its facet count
/// (8 gives a hard-edged octagon).
#[derive(Clone, Debug)]
pub struct Volume {
    pub keys: Vec<Key>,
    pub n: f32,
    pub cx: f32,
    pub sides: usize,
    /// An open bay inside it (z0, z1, floor, ceiling, half-width, all
    /// body-local): it collides as walls round that space, not as a solid.
    pub bay: Option<[f32; 5]>,
}

impl Volume {
    pub fn new(keys: &[Key], n: f32) -> Self {
        Self { keys: keys.to_vec(), n, cx: 0.0, sides: 48, bay: None }
    }

    pub fn faceted(mut self, sides: usize) -> Self {
        self.sides = sides;
        self
    }

    pub fn bay(mut self, z0: f32, z1: f32, floor: f32, ceil: f32, half_w: f32) -> Self {
        self.bay = Some([z0, z1, floor, ceil, half_w]);
        self
    }

    pub fn offset(mut self, cx: f32) -> Self {
        self.cx = cx;
        self
    }

    pub fn z_range(&self) -> (f32, f32) {
        (self.keys[0].z, self.keys[self.keys.len() - 1].z)
    }

    /// The section at `z`, interpolated (None outside the hull).
    pub fn at(&self, z: f32) -> Option<Key> {
        let (z0, z1) = self.z_range();
        if z < z0 || z > z1 {
            return None;
        }
        for w in self.keys.windows(2) {
            if z >= w[0].z && z <= w[1].z {
                let t = if w[1].z > w[0].z { (z - w[0].z) / (w[1].z - w[0].z) } else { 0.0 };
                return Some(Key { z, rx: w[0].rx + (w[1].rx - w[0].rx) * t, ry: w[0].ry + (w[1].ry - w[0].ry) * t, cy: w[0].cy + (w[1].cy - w[0].cy) * t });
            }
        }
        None
    }

    /// Half-width of the hull at a given z and height (0 where there's no hull).
    pub fn half_width(&self, z: f32, y: f32) -> f32 {
        let Some(s) = self.at(z) else { return 0.0 };
        if s.ry <= 0.0 {
            return 0.0;
        }
        let t = ((y - s.cy) / s.ry).abs();
        if t >= 1.0 {
            return 0.0;
        }
        if self.sides <= 12 {
            return self.facet_width(&s, y);
        }
        s.rx * (1.0 - t.powf(self.n)).powf(1.0 / self.n)
    }

    /// Half-width of a faceted section at height y: where a level line
    /// crosses the polygon the skin is actually drawn as (its flats lie
    /// inside the smooth curve between corners).
    fn facet_width(&self, s: &Key, y: f32) -> f32 {
        let e = 2.0 / self.n;
        let phase = std::f32::consts::PI / self.sides as f32;
        let pt = |i: usize| {
            let t = i as f32 / self.sides as f32 * std::f32::consts::TAU + phase;
            let (sn, c) = t.sin_cos();
            Vec2::new(s.rx * c.signum() * c.abs().powf(e), s.cy + s.ry * sn.signum() * sn.abs().powf(e))
        };
        let mut best = 0.0f32;
        for i in 0..self.sides {
            let (a, b) = (pt(i), pt(i + 1));
            if (a.y - y) * (b.y - y) <= 0.0 && (a.y - b.y).abs() > 1e-5 {
                let x = a.x + (b.x - a.x) * (y - a.y) / (b.y - a.y);
                best = best.max(x.abs());
            }
        }
        best
    }

    /// A point on the skin at angle `theta` (0 = starboard, PI/2 = top), and
    /// its outward normal.
    pub fn surface(&self, z: f32, theta: f32) -> (Vec3, Vec3) {
        let s = self.at(z.clamp(self.z_range().0, self.z_range().1)).unwrap_or(self.keys[0]);
        let e = 2.0 / self.n;
        let (sn, cs) = theta.sin_cos();
        let px = s.rx * cs.signum() * cs.abs().powf(e);
        let py = s.ry * sn.signum() * sn.abs().powf(e);
        // Gradient of |x/rx|^n + |y/ry|^n.
        let gx = if s.rx > 0.0 { (px / s.rx).abs().powf(self.n - 1.0) * px.signum() / s.rx } else { 0.0 };
        let gy = if s.ry > 0.0 { (py / s.ry).abs().powf(self.n - 1.0) * py.signum() / s.ry } else { 0.0 };
        let nrm = Vec3::new(gx, gy, 0.0).normalize_or(Vec3::new(cs, sn, 0.0));
        (Vec3::new(self.cx + px, s.cy + py, z), nrm)
    }

    /// The angle on the skin at a given height on one side (`side` +1 starboard).
    pub fn theta_at(&self, z: f32, y: f32, side: f32) -> f32 {
        let Some(s) = self.at(z) else { return 0.0 };
        let t = ((y - s.cy) / s.ry.max(0.01)).clamp(-0.999, 0.999);
        // Inverse of the superellipse parameterisation on the y axis.
        let sn = t.signum() * t.abs().powf(self.n / 2.0);
        let a = sn.clamp(-1.0, 1.0).asin();
        if side > 0.0 { a } else { std::f32::consts::PI - a }
    }

    /// The whole skin.
    pub fn mesh(&self, grow: f32, tile: f32) -> Mesh {
        loft(&self.keys, self.cx, self.n, self.sides, None, grow, tile)
    }

    /// A strip of skin between two angles (bands, canopies, seams).
    pub fn band(&self, z0: f32, z1: f32, arc: (f32, f32), grow: f32, sides: usize) -> Mesh {
        let mut keys = Vec::new();
        if let Some(a) = self.at(z0) {
            keys.push(a);
        }
        for kk in &self.keys {
            if kk.z > z0 && kk.z < z1 {
                keys.push(*kk);
            }
        }
        if let Some(b) = self.at(z1) {
            keys.push(b);
        }
        if keys.len() < 2 {
            keys = vec![self.keys[0], self.keys[0]];
        }
        loft(&keys, self.cx, self.n, sides, Some(arc), grow, 2.0)
    }

    /// A ring round the hull at `z`, `w` long, standing `grow` proud.
    pub fn ring(&self, z: f32, w: f32, grow: f32) -> Mesh {
        let a = self.at(z).unwrap_or(self.keys[0]);
        let b = self.at(z + w).unwrap_or(a);
        loft(&[a, Key { z: z + w, ..b }], self.cx, self.n, self.sides, None, grow, 2.0)
    }
}

/// All of a ship's hull bodies.
#[derive(Clone, Debug, Default)]
pub struct Hull {
    pub vols: Vec<Volume>,
}

impl Hull {
    pub fn new(vols: Vec<Volume>) -> Self {
        Self { vols }
    }

    /// Whether a point (ship space) is inside any body, `margin` in from its skin.
    pub fn inside(&self, p: Vec3, margin: f32) -> bool {
        self.vols.iter().any(|v| (p.x - v.cx).abs() < v.half_width(p.z, p.y) - margin)
    }

    /// Widest the hull is at (z, y), over the centred bodies.
    pub fn skin_x(&self, z: f32, y: f32) -> f32 {
        self.vols.iter().filter(|v| v.cx == 0.0).map(|v| v.half_width(z, y)).fold(0.0, f32::max)
    }

    /// The half-width a room may have between z0..z1 and heights y0..y1 and
    /// still sit inside the hull with `margin` of structure round it.
    pub fn usable(&self, z0: f32, z1: f32, y0: f32, y1: f32, margin: f32) -> f32 {
        let mut best = 0.0f32;
        for v in self.vols.iter().filter(|v| v.cx == 0.0) {
            let mut w = f32::MAX;
            let n = ((z1 - z0) / 0.5).ceil().max(1.0) as i32;
            for i in 0..=n {
                let z = z0 + (z1 - z0) * i as f32 / n as f32;
                for y in [y0 - 0.25, y1 + 0.35, (y0 + y1) * 0.5] {
                    w = w.min(v.half_width(z, y));
                }
            }
            best = best.max(w - margin);
        }
        best.max(0.0)
    }

    /// Widest the hull reaches over a box of z and y (for clearing docked ships).
    pub fn extent(&self, z0: f32, z1: f32, y0: f32, y1: f32) -> f32 {
        let mut w = 0.0f32;
        for i in 0..=20 {
            let z = z0 + (z1 - z0) * i as f32 / 20.0;
            for j in 0..=8 {
                let y = y0 + (y1 - y0) * j as f32 / 8.0;
                w = w.max(self.skin_x(z, y));
            }
        }
        w
    }

    /// The body that's widest at (z, y): for putting things on the skin.
    pub fn body_at(&self, z: f32, y: f32) -> Option<&Volume> {
        self.vols.iter().filter(|v| v.cx == 0.0).max_by(|a, b| a.half_width(z, y).total_cmp(&b.half_width(z, y))).filter(|v| v.half_width(z, y) > 0.0)
    }

    /// Where the skin is at height y going forward from z (the bow face over
    /// a forward window), searching toward -Z.
    pub fn bow_z(&self, x: f32, y: f32, z: f32) -> f32 {
        let mut zz = z;
        while zz > z - 60.0 {
            if self.skin_x(zz, y) < x.abs() + 0.05 {
                return zz;
            }
            zz -= 0.1;
        }
        zz
    }

    /// Topmost skin height over (x, z).
    pub fn top_y(&self, x: f32, z: f32) -> f32 {
        let mut top = f32::MIN;
        for v in self.vols.iter() {
            let Some(s) = v.at(z) else { continue };
            let dx = ((x - v.cx) / s.rx.max(0.01)).abs();
            if dx >= 1.0 {
                continue;
            }
            top = top.max(s.cy + s.ry * (1.0 - dx.powf(v.n)).powf(1.0 / v.n));
        }
        top
    }

    /// Bounding box of every body.
    pub fn bounds(&self) -> (Vec3, Vec3) {
        let mut lo = Vec3::splat(f32::MAX);
        let mut hi = Vec3::splat(f32::MIN);
        for v in &self.vols {
            for kk in &v.keys {
                lo = lo.min(Vec3::new(v.cx - kk.rx, kk.cy - kk.ry, kk.z));
                hi = hi.max(Vec3::new(v.cx + kk.rx, kk.cy + kk.ry, kk.z));
            }
        }
        (lo, hi)
    }
}

/// Lofts a skin through superellipse sections (each with its own centre
/// height). `arc` limits it to a range of angles. UVs run in metres/`tile`.
pub fn loft(keys: &[Key], cx: f32, n: f32, sides: usize, arc: Option<(f32, f32)>, grow: f32, tile: f32) -> Mesh {
    let (a0, a1) = arc.unwrap_or((0.0, std::f32::consts::TAU));
    let closed = arc.is_none();
    let ring = if closed { sides } else { sides + 1 };
    let e = 2.0 / n;
    // Faceted hulls (few sides) start half a facet round, so flats face out.
    let phase = if closed && sides <= 12 { std::f32::consts::PI / sides as f32 } else { 0.0 };
    let at = |t: f32, kk: &Key| {
        let (s, c) = (t + phase).sin_cos();
        Vec2::new(cx + kk.rx * grow * c.signum() * c.abs().powf(e), kk.cy + kk.ry * grow * s.signum() * s.abs().powf(e))
    };
    let mut pos = Vec::new();
    let mut uv = Vec::new();
    for kk in keys {
        let mut run = 0.0;
        let mut last: Option<Vec2> = None;
        for i in 0..=sides {
            let t = a0 + (a1 - a0) * i as f32 / sides as f32;
            let p = at(t, kk);
            if let Some(l) = last {
                run += l.distance(p);
            }
            last = Some(p);
            if i < ring {
                pos.push([p.x, p.y, kk.z]);
                uv.push([run / tile, kk.z / tile]);
            }
        }
    }
    let mut idx = Vec::new();
    for kk in 0..keys.len().saturating_sub(1) as u32 {
        for i in 0..sides as u32 {
            let r = ring as u32;
            let a = kk * r + i;
            let b = kk * r + (i + 1) % r;
            let c = a + r;
            let d = b + r;
            idx.extend([a, b, c, b, d, c]);
        }
    }
    // A closed hull whose end is still wide (a blunt stern, a fortress's
    // flat faces) gets a cap there, or you'd see into it from outside.
    if closed && keys.len() >= 2 {
        for (kk, front) in [(&keys[0], true), (&keys[keys.len() - 1], false)] {
            if kk.rx * grow < 0.05 || kk.ry * grow < 0.05 {
                continue;
            }
            let base = pos.len() as u32;
            pos.push([cx, kk.cy, kk.z]);
            uv.push([0.0, 0.0]);
            for i in 0..sides {
                let p = at(a0 + (a1 - a0) * i as f32 / sides as f32, kk);
                pos.push([p.x, p.y, kk.z]);
                uv.push([(p.x - cx) / tile, (p.y - kk.cy) / tile]);
            }
            for i in 0..sides as u32 {
                let (a, b) = (base + 1 + i, base + 1 + (i + 1) % sides as u32);
                // (Outward: -Z at the front cap, +Z at the back.)
                if front {
                    idx.extend([base, b, a]);
                } else {
                    idx.extend([base, a, b]);
                }
            }
        }
    }
    let mut m = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
    m.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos);
    m.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv);
    m.insert_indices(Indices::U32(idx));
    if sides <= 12 {
        // Hard facets: split every triangle so each face is flat-shaded.
        m.duplicate_vertices();
        m.compute_flat_normals();
    } else {
        m.compute_smooth_normals();
    }
    let _ = m.generate_tangents();
    m
}

/// A flat fin: a tapering slab from `root` (a chord along Z, `root_len`
/// long) out to `tip` (`tip_len` long), `thick` thick. Both chords run
/// along Z; the tip may be swept back (tip.z > root.z) and dropped/raised.
pub fn fin(root: Vec3, root_len: f32, tip: Vec3, tip_len: f32, thick: f32) -> Mesh {
    let h = thick * 0.5;
    let r0 = root - Vec3::Z * root_len * 0.5;
    let r1 = root + Vec3::Z * root_len * 0.5;
    let t0 = tip - Vec3::Z * tip_len * 0.5;
    let t1 = tip + Vec3::Z * tip_len * 0.5;
    // Thickness along the normal of the fin's plane.
    let span = (tip - root).normalize_or(Vec3::X);
    let nrm = span.cross(Vec3::Z).normalize_or(Vec3::Y) * h;
    let p = [r0 + nrm, r1 + nrm, t1 + nrm * 0.4, t0 + nrm * 0.4, r0 - nrm, r1 - nrm, t1 - nrm * 0.4, t0 - nrm * 0.4];
    let faces: [[usize; 4]; 6] = [[0, 1, 2, 3], [5, 4, 7, 6], [4, 0, 3, 7], [1, 5, 6, 2], [3, 2, 6, 7], [4, 5, 1, 0]];
    let mut pos = Vec::new();
    let mut idx = Vec::new();
    for f in faces {
        let base = pos.len() as u32;
        for i in f {
            pos.push(p[i].to_array());
        }
        idx.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
        idx.extend([base, base + 2, base + 1, base, base + 3, base + 2]);
    }
    let uv: Vec<[f32; 2]> = pos.iter().map(|p| [p[0] * 0.25, p[2] * 0.25]).collect();
    let mut m = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
    m.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos);
    m.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv);
    m.insert_indices(Indices::U32(idx));
    m.duplicate_vertices();
    m.compute_flat_normals();
    let _ = m.generate_tangents();
    m
}
