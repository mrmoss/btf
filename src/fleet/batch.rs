//! Merges many small meshes that share a material into one (hull greebles,
//! lit windows), so a ship's outside is a handful of draw calls.

use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology, VertexAttributeValues},
    prelude::*,
};

/// A convex solid to carve away: inside where `n.dot(p) >= d` for every
/// plane, and inside its bounds `lo..hi` (for finding what it touches).
#[derive(Clone, Debug)]
pub struct Solid {
    pub lo: Vec3,
    pub hi: Vec3,
    pub planes: Vec<(Vec3, f32)>,
}

impl Solid {
    pub fn of_box(lo: Vec3, hi: Vec3) -> Self {
        Self { lo, hi, planes: vec![(Vec3::X, lo.x), (Vec3::NEG_X, -hi.x), (Vec3::Y, lo.y), (Vec3::NEG_Y, -hi.y), (Vec3::Z, lo.z), (Vec3::NEG_Z, -hi.z)] }
    }
}

#[derive(Default)]
pub struct Batch {
    pos: Vec<[f32; 3]>,
    nrm: Vec<[f32; 3]>,
    uv: Vec<[f32; 2]>,
    idx: Vec<u32>,
}

impl Batch {
    /// A one-sided quad centred at `c`, facing `n`.
    #[allow(dead_code)] // (kept for ship designs; nothing uses it yet)
    pub fn quad(&mut self, c: Vec3, n: Vec3, w: f32, h: f32) {
        let n = n.normalize_or(Vec3::X);
        let mut u = Vec3::Y - n * n.dot(Vec3::Y);
        if u.length_squared() < 1e-4 {
            u = Vec3::NEG_Z - n * n.dot(Vec3::NEG_Z);
        }
        let u = u.normalize();
        let r = u.cross(n);
        let base = self.pos.len() as u32;
        for (a, b) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            let p = c + r * a * w * 0.5 + u * b * h * 0.5;
            self.pos.push(p.to_array());
            self.nrm.push(n.to_array());
            self.uv.push([(a + 1.0) * 0.5, (1.0 - b) * 0.5]);
        }
        self.idx.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
    }

    /// A two-sided quad through four points in order (uv from world position).
    pub fn quad4(&mut self, q: [Vec3; 4]) {
        let n = (q[1] - q[0]).cross(q[3] - q[0]).normalize_or_zero();
        if n == Vec3::ZERO {
            return;
        }
        for (flip, nn) in [(false, n), (true, -n)] {
            let base = self.pos.len() as u32;
            for p in q {
                self.pos.push(p.to_array());
                self.nrm.push(nn.to_array());
                // (Planar-ish: whichever two axes the face is widest in.)
                let a = nn.abs();
                let uv = if a.x >= a.y && a.x >= a.z { Vec2::new(p.z, p.y) } else if a.y >= a.z { Vec2::new(p.x, p.z) } else { Vec2::new(p.x, p.y) };
                self.uv.push((uv * 0.25).to_array());
            }
            if flip {
                self.idx.extend([base, base + 2, base + 1, base, base + 3, base + 2]);
            } else {
                self.idx.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
            }
        }
    }

    /// A smooth two-sided sheet through a grid of points (`g[i][j]`),
    /// its normals averaged over the grid, so it shades as one surface.
    /// With `face`, only the side facing that way.
    pub fn sheet(&mut self, g: &[Vec<Vec3>], face: Option<Vec3>) {
        let (nu, nv) = (g.len(), g.first().map_or(0, |r| r.len()));
        if nu < 2 || nv < 2 {
            return;
        }
        let nrm = |i: usize, j: usize| -> Vec3 {
            let du = g[(i + 1).min(nu - 1)][j] - g[i.saturating_sub(1)][j];
            let dv = g[i][(j + 1).min(nv - 1)] - g[i][j.saturating_sub(1)];
            du.cross(dv).normalize_or_zero()
        };
        // (Which way the grid's own winding faces.)
        let mid = nrm(nu / 2, nv / 2);
        for flip in [false, true] {
            if face.is_some_and(|f| (mid.dot(f) >= 0.0) == flip) {
                continue;
            }
            let base = self.pos.len() as u32;
            for (i, row) in g.iter().enumerate() {
                for (j, p) in row.iter().enumerate() {
                    let n = nrm(i, j) * if flip { -1.0 } else { 1.0 };
                    self.pos.push(p.to_array());
                    self.nrm.push(n.to_array());
                    self.uv.push([i as f32 / (nu - 1) as f32, j as f32 / (nv - 1) as f32]);
                }
            }
            let at = |i: usize, j: usize| base + (i * nv + j) as u32;
            for i in 0..nu - 1 {
                for j in 0..nv - 1 {
                    let (a, b, c, d) = (at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1));
                    if flip {
                        self.idx.extend([a, c, b, a, d, c]);
                    } else {
                        self.idx.extend([a, b, c, a, c, d]);
                    }
                }
            }
        }
    }

    /// Nearest hit of a ray on this mesh (either face), as a distance along
    /// `d` (unit), up to `max`. Only triangles touching `lo..hi` are tried.
    pub fn ray(&self, o: Vec3, d: Vec3, max: f32, tris: &[usize]) -> Option<f32> {
        let mut best: Option<f32> = None;
        for &t in tris {
            let i = &self.idx[t * 3..t * 3 + 3];
            let (a, b, c) = (Vec3::from(self.pos[i[0] as usize]), Vec3::from(self.pos[i[1] as usize]), Vec3::from(self.pos[i[2] as usize]));
            let (e1, e2) = (b - a, c - a);
            let p = d.cross(e2);
            let det = e1.dot(p);
            if det.abs() < 1e-9 {
                continue;
            }
            let inv = 1.0 / det;
            let s = o - a;
            let u = s.dot(p) * inv;
            if !(0.0..=1.0).contains(&u) {
                continue;
            }
            let q = s.cross(e1);
            let v = d.dot(q) * inv;
            if v < 0.0 || u + v > 1.0 {
                continue;
            }
            let dist = e2.dot(q) * inv;
            if dist >= 0.0 && dist <= max && best.is_none_or(|b| dist < b) {
                best = Some(dist);
            }
        }
        best
    }

    /// Every triangle's corners.
    pub fn tris(&self) -> impl Iterator<Item = [Vec3; 3]> + '_ {
        self.idx.chunks_exact(3).map(|i| [0, 1, 2].map(|k| Vec3::from(self.pos[i[k] as usize])))
    }

    /// Bounding box of everything in it.
    pub fn bounds(&self) -> Option<(Vec3, Vec3)> {
        let mut it = self.pos.iter().map(|p| Vec3::from(*p));
        let first = it.next()?;
        Some(it.fold((first, first), |(lo, hi), p| (lo.min(p), hi.max(p))))
    }

    /// The triangles that touch the box lo..hi.
    pub fn tris_in(&self, lo: Vec3, hi: Vec3) -> Vec<usize> {
        (0..self.idx.len() / 3)
            .filter(|&t| {
                let i = &self.idx[t * 3..t * 3 + 3];
                let (a, b, c) = (Vec3::from(self.pos[i[0] as usize]), Vec3::from(self.pos[i[1] as usize]), Vec3::from(self.pos[i[2] as usize]));
                let (mn, mx) = (a.min(b).min(c), a.max(b).max(c));
                !(mx.cmplt(lo).any() || mn.cmpgt(hi).any())
            })
            .collect()
    }

    /// Appends `mesh`, placed by `t`.
    pub fn add(&mut self, mesh: &Mesh, t: &Transform) {
        let Some(VertexAttributeValues::Float32x3(p)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else { return };
        let n = match mesh.attribute(Mesh::ATTRIBUTE_NORMAL) {
            Some(VertexAttributeValues::Float32x3(n)) => n.clone(),
            _ => vec![[0.0, 1.0, 0.0]; p.len()],
        };
        let uv = match mesh.attribute(Mesh::ATTRIBUTE_UV_0) {
            Some(VertexAttributeValues::Float32x2(u)) => u.clone(),
            _ => vec![[0.0, 0.0]; p.len()],
        };
        let base = self.pos.len() as u32;
        let m = t.to_matrix();
        let rot = t.rotation;
        let flip = (t.scale.x * t.scale.y * t.scale.z) < 0.0;
        for i in 0..p.len() {
            self.pos.push(m.transform_point3(Vec3::from(p[i])).to_array());
            let nn = (rot * (Vec3::from(n[i]) / t.scale)).normalize_or(Vec3::Y);
            self.nrm.push(nn.to_array());
            self.uv.push(uv[i]);
        }
        let push = |idx: &mut Vec<u32>, a: u32, b: u32, c: u32| {
            if flip {
                idx.extend([base + a, base + c, base + b]);
            } else {
                idx.extend([base + a, base + b, base + c]);
            }
        };
        match mesh.indices() {
            Some(Indices::U32(ix)) => {
                for t in ix.chunks(3) {
                    push(&mut self.idx, t[0], t[1], t[2]);
                }
            }
            Some(Indices::U16(ix)) => {
                for t in ix.chunks(3) {
                    push(&mut self.idx, t[0] as u32, t[1] as u32, t[2] as u32);
                }
            }
            None => {
                for i in (0..p.len() as u32).step_by(3) {
                    push(&mut self.idx, i, i + 1, i + 2);
                }
            }
        }
    }

    /// Starts a batch from an existing mesh (in its own space).
    pub fn of(mesh: &Mesh) -> Self {
        let mut b = Self::default();
        b.add(mesh, &Transform::IDENTITY);
        b
    }

    /// Cuts away every part of the surface inside any of `boxes` (min, max),
    /// exactly at the box faces: what's outside a ship never shows inside it.
    pub fn carve(&mut self, boxes: &[(Vec3, Vec3)]) -> bool {
        let solids: Vec<Solid> = boxes.iter().map(|(a, b)| Solid::of_box(*a, *b)).collect();
        self.carve_solids(&solids)
    }

    /// Cuts away every part of the surface inside any of the convex
    /// `solids`, exactly at their faces. Says whether anything was cut.
    pub fn carve_solids(&mut self, solids: &[Solid]) -> bool {
        // (BTF_NOCARVE: skip it, to compare.)
        if solids.is_empty() || self.idx.is_empty() || std::env::var_os("BTF_NOCARVE").is_some() {
            return false;
        }
        let boxes: Vec<(Vec3, Vec3)> = solids.iter().map(|s| (s.lo, s.hi)).collect();
        let mut cut = false;
        #[derive(Clone, Copy)]
        struct V {
            p: Vec3,
            n: Vec3,
            uv: Vec2,
        }
        let lerp = |a: &V, b: &V, t: f32| V { p: a.p.lerp(b.p, t), n: a.n.lerp(b.n, t).normalize_or(a.n), uv: a.uv.lerp(b.uv, t) };
        // Splits a convex polygon by f(p) >= 0 (kept in `inside`) / < 0.
        let split = |poly: &[V], f: &dyn Fn(Vec3) -> f32| -> (Vec<V>, Vec<V>) {
            let (mut inn, mut out) = (Vec::new(), Vec::new());
            for i in 0..poly.len() {
                let (a, b) = (&poly[i], &poly[(i + 1) % poly.len()]);
                let (fa, fb) = (f(a.p), f(b.p));
                if fa >= 0.0 { inn.push(*a) } else { out.push(*a) }
                if (fa >= 0.0) != (fb >= 0.0) {
                    let m = lerp(a, b, fa / (fa - fb));
                    inn.push(m);
                    out.push(m);
                }
            }
            (inn, out)
        };
        let mut tris: Vec<[V; 3]> = Vec::with_capacity(self.idx.len() / 3);
        let vert = |i: u32| V { p: Vec3::from(self.pos[i as usize]), n: Vec3::from(self.nrm[i as usize]), uv: Vec2::from(self.uv[i as usize]) };
        for t in self.idx.chunks(3) {
            tris.push([vert(t[0]), vert(t[1]), vert(t[2])]);
        }
        // Each triangle is cut only by the boxes it touches (found through a
        // coarse grid), one after another as before.
        const CELL: f32 = 8.0;
        let cell = |v: f32| (v / CELL).floor() as i32;
        let mut grid: std::collections::HashMap<(i32, i32), Vec<usize>> = std::collections::HashMap::new();
        for (bi, (lo, hi)) in boxes.iter().enumerate() {
            for gx in cell(lo.x)..=cell(hi.x) {
                for gz in cell(lo.z)..=cell(hi.z) {
                    grid.entry((gx, gz)).or_default().push(bi);
                }
            }
        }
        let mut out: Vec<[V; 3]> = Vec::with_capacity(tris.len());
        let mut near: Vec<usize> = Vec::new();
        for tri in tris {
            let tmin = tri[0].p.min(tri[1].p).min(tri[2].p);
            let tmax = tri[0].p.max(tri[1].p).max(tri[2].p);
            near.clear();
            for gx in cell(tmin.x)..=cell(tmax.x) {
                for gz in cell(tmin.z)..=cell(tmax.z) {
                    if let Some(v) = grid.get(&(gx, gz)) {
                        near.extend(v.iter().copied().filter(|&bi| !(tmax.cmple(boxes[bi].0).any() || tmin.cmpge(boxes[bi].1).any())));
                    }
                }
            }
            if near.is_empty() {
                out.push(tri);
                continue;
            }
            near.sort_unstable();
            near.dedup();
            let mut frags = vec![tri];
            for &bi in &near {
                let (lo, hi) = boxes[bi];
                let mut next = Vec::with_capacity(frags.len());
                for f in frags {
                    let fmin = f[0].p.min(f[1].p).min(f[2].p);
                    let fmax = f[0].p.max(f[1].p).max(f[2].p);
                    if fmax.cmple(lo).any() || fmin.cmpge(hi).any() {
                        next.push(f);
                        continue;
                    }
                    let mut rem: Vec<V> = f.to_vec();
                    for &(n, d) in &solids[bi].planes {
                        let (inn, outp) = split(&rem, &move |p: Vec3| n.dot(p) - d);
                        for k in 1..outp.len().saturating_sub(1) {
                            next.push([outp[0], outp[k], outp[k + 1]]);
                        }
                        rem = inn;
                        if rem.len() < 3 {
                            break;
                        }
                    }
                    // (Whatever's left is inside: gone.)
                    if rem.len() >= 3 {
                        cut = true;
                    }
                }
                frags = next;
            }
            out.extend(frags);
        }
        let tris = out;
        let mut b = Batch::default();
        for t in &tris {
            // (Slivers from the cut are dropped.)
            if (t[1].p - t[0].p).cross(t[2].p - t[0].p).length_squared() < 1e-10 {
                continue;
            }
            let base = b.pos.len() as u32;
            for v in t {
                b.pos.push(v.p.to_array());
                b.nrm.push(v.n.to_array());
                b.uv.push(v.uv.to_array());
            }
            b.idx.extend([base, base + 1, base + 2]);
        }
        *self = b;
        cut
    }

    pub fn build(self) -> Option<Mesh> {
        if self.idx.is_empty() {
            return None;
        }
        let mut m = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
        m.insert_attribute(Mesh::ATTRIBUTE_POSITION, self.pos);
        m.insert_attribute(Mesh::ATTRIBUTE_NORMAL, self.nrm);
        m.insert_attribute(Mesh::ATTRIBUTE_UV_0, self.uv);
        m.insert_indices(Indices::U32(self.idx));
        let _ = m.generate_tangents();
        Some(m)
    }
}

/// Batches by material.
#[derive(Default)]
pub struct Batches {
    pub list: Vec<(Handle<StandardMaterial>, Batch)>,
}

impl Batches {
    /// Carves every batch; gives the materials of those that lost anything
    /// (left open: they want drawing from both sides).
    pub fn carve_solids(&mut self, solids: &[Solid]) -> Vec<Handle<StandardMaterial>> {
        let mut cut = Vec::new();
        for (m, b) in &mut self.list {
            if b.carve_solids(solids) {
                cut.push(m.clone());
            }
        }
        cut
    }

    /// Bounding box of every batch.
    pub fn bounds(&self) -> Option<(Vec3, Vec3)> {
        self.list.iter().filter_map(|(_, b)| b.bounds()).reduce(|(a, b), (c, d)| (a.min(c), b.max(d)))
    }

    /// The triangles touching the box lo..hi that `keep` keeps (it's given
    /// each one's corners): how many, and the box round them.
    pub fn hits_in(&self, lo: Vec3, hi: Vec3, keep: impl Fn([Vec3; 3]) -> bool) -> (usize, Vec3, Vec3) {
        let (mut n, mut a, mut b) = (0, Vec3::MAX, Vec3::MIN);
        for (_, bt) in &self.list {
            for t in bt.tris_in(lo, hi) {
                let i = &bt.idx[t * 3..t * 3 + 3];
                let p = [0, 1, 2].map(|k| Vec3::from(bt.pos[i[k] as usize]));
                if keep(p) {
                    n += 1;
                    for q in p {
                        a = a.min(q);
                        b = b.max(q);
                    }
                }
            }
        }
        (n, a, b)
    }

    pub fn get(&mut self, mat: &Handle<StandardMaterial>) -> &mut Batch {
        if let Some(i) = self.list.iter().position(|(m, _)| m.id() == mat.id()) {
            return &mut self.list[i].1;
        }
        self.list.push((mat.clone(), Batch::default()));
        &mut self.list.last_mut().unwrap().1
    }

    pub fn add(&mut self, mesh: impl Into<Mesh>, mat: &Handle<StandardMaterial>, t: Transform) {
        let m: Mesh = mesh.into();
        self.get(mat).add(&m, &t);
    }
}
