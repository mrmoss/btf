//! Trees that look like trees: coconut palms on the shore and in the
//! lowlands, broadleaf rainforest trees (buttressed trunks, forking limbs,
//! clumps of real leaves) in the groves, and feathery flat-topped trees at
//! their edges.
//!
//! The leaves are photographs (Poly Haven's island_tree_02 and jacaranda
//! leaves, CC0), cut out and arranged into sprays on transparent cards by
//! the scratchpad script make_flora_tex.py; the palm fronds are painted from
//! the same leaves' colours. Bark is Poly Haven's too, tiled round the
//! limbs with its normal map.
//!
//! Every tree is built once per variant, so a forest is a few meshes used
//! many times. Each mesh is in the tree's own space: base at the origin,
//! growing up +Y, 1 unit = 1 m (scaled per tree when planted).

use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor},
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use std::f32::consts::{PI, TAU};

/// A tiny deterministic random source (each variant is the same every run).
struct Rng(u32);
impl Rng {
    fn f(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 >> 8) as f32 / (1u32 << 24) as f32
    }
    fn r(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.f()
    }
    /// A random unit vector.
    fn dir(&mut self) -> Vec3 {
        let z = self.r(-1.0, 1.0);
        let a = self.r(0.0, TAU);
        let s = (1.0 - z * z).sqrt();
        Vec3::new(s * a.cos(), z, s * a.sin())
    }
}

/// Mesh data being built.
#[derive(Default)]
struct Geo {
    pos: Vec<[f32; 3]>,
    nrm: Vec<[f32; 3]>,
    uv: Vec<[f32; 2]>,
    idx: Vec<u32>,
}

impl Geo {
    fn vert(&mut self, p: Vec3, n: Vec3, uv: Vec2) -> u32 {
        self.pos.push(p.to_array());
        self.nrm.push(n.normalize_or(Vec3::Y).to_array());
        self.uv.push(uv.to_array());
        self.pos.len() as u32 - 1
    }

    /// A triangle seen from both sides, with the same (given) normals on
    /// each: foliage lit from either side alike.
    fn tri2(&mut self, a: u32, b: u32, c: u32) {
        self.idx.extend([a, b, c, a, c, b]);
    }

    fn build(self, tangents: bool) -> Mesh {
        let mut m = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
        m.insert_attribute(Mesh::ATTRIBUTE_POSITION, self.pos);
        m.insert_attribute(Mesh::ATTRIBUTE_NORMAL, self.nrm);
        m.insert_attribute(Mesh::ATTRIBUTE_UV_0, self.uv);
        m.insert_indices(Indices::U32(self.idx));
        if tangents {
            let _ = m.generate_tangents();
        }
        m
    }

    /// A limb of bark swept along `path`, its radius `rad(t, angle)` (t 0 at
    /// the start .. 1 at the end). The bark tiles `u_tile` times round and
    /// once per `v_len` metres along.
    fn limb(&mut self, path: &[Vec3], rad: &dyn Fn(f32, f32) -> f32, segs: u32, u_tile: f32, v_len: f32) {
        let n = path.len();
        if n < 2 {
            return;
        }
        let tangent = |i: usize| (path[(i + 1).min(n - 1)] - path[i.saturating_sub(1)]).normalize_or(Vec3::Y);
        let t0 = tangent(0);
        let mut normal = if t0.y.abs() > 0.9 { Vec3::X } else { Vec3::Y };
        normal = (normal - t0 * normal.dot(t0)).normalize();
        let base = self.pos.len() as u32;
        let mut along = 0.0;
        for i in 0..n {
            if i > 0 {
                along += path[i].distance(path[i - 1]);
            }
            let t = tangent(i);
            normal = (normal - t * normal.dot(t)).normalize_or(normal);
            let side = t.cross(normal).normalize_or(Vec3::X);
            let ti = i as f32 / (n - 1) as f32;
            for s in 0..=segs {
                let a = s as f32 / segs as f32 * TAU;
                let dir = side * a.cos() + normal * a.sin();
                let r = rad(ti, a);
                self.vert(path[i] + dir * r, dir, Vec2::new(s as f32 / segs as f32 * u_tile, along / v_len));
            }
        }
        let w = segs + 1;
        for i in 0..n as u32 - 1 {
            for s in 0..segs {
                let a = base + i * w + s;
                let b = a + 1;
                let c = a + w;
                let d = c + 1;
                self.idx.extend([a, c, b, b, c, d]);
            }
        }
    }

    /// A leaf card: its bottom edge's middle at `foot`, reaching `h` along
    /// `up`, `w` wide along `right`; lit as if its normal were `n`.
    fn card(&mut self, foot: Vec3, up: Vec3, right: Vec3, w: f32, h: f32, n: Vec3) {
        let (r, u) = (right * w * 0.5, up * h);
        let a = self.vert(foot - r, n, Vec2::new(0.0, 1.0));
        let b = self.vert(foot + r, n, Vec2::new(1.0, 1.0));
        let c = self.vert(foot + r + u, n, Vec2::new(1.0, 0.0));
        let d = self.vert(foot - r + u, n, Vec2::new(0.0, 0.0));
        self.tri2(a, b, c);
        self.tri2(a, c, d);
    }

    /// A small rough ball (a coconut), its uv all at one opaque point of
    /// whatever texture it's drawn with.
    fn ball(&mut self, c: Vec3, r: f32, uv: Vec2) {
        let (rings, segs) = (5u32, 7u32);
        let base = self.pos.len() as u32;
        for i in 0..=rings {
            let th = i as f32 / rings as f32 * PI;
            for s in 0..=segs {
                let ph = s as f32 / segs as f32 * TAU;
                let d = Vec3::new(th.sin() * ph.cos(), th.cos(), th.sin() * ph.sin());
                self.vert(c + d * r * Vec3::new(1.0, 1.15, 1.0), d, uv);
            }
        }
        let w = segs + 1;
        for i in 0..rings {
            for s in 0..segs {
                let a = base + i * w + s;
                self.idx.extend([a, a + 1, a + w, a + 1, a + w + 1, a + w]);
            }
        }
    }
}

/// One kind of tree, ready to plant: its meshes (each drawn with the
/// matching material) and how wide its trunk is at the ground.
#[derive(Clone)]
pub struct TreeKind {
    pub parts: Vec<(Handle<Mesh>, usize)>,
    pub trunk: f32,
    #[allow(dead_code)] // (for spacing and checks)
    pub height: f32,
}

/// The materials the trees use, by index in `TreeKind::parts`.
pub const BARK: usize = 0;
pub const PALM_BARK: usize = 1;
pub const BROAD: usize = 2;
pub const FEATHER: usize = 3;
pub const FROND: usize = 4;
pub const DEAD: usize = 5;

#[derive(Clone)]
pub struct Trees {
    pub palms: Vec<TreeKind>,
    pub broad: Vec<TreeKind>,
    pub feather: Vec<TreeKind>,
    /// Leafless trees (bark only, drawn with whatever the world wants:
    /// frosted, charred, bleached).
    pub bare: Vec<(Handle<Mesh>, f32)>,
    /// Ribbed columnar cacti, some with arms.
    pub cacti: Vec<Handle<Mesh>>,
    /// Clusters of ice crystals.
    pub crystals: Vec<Handle<Mesh>>,
    pub mats: Vec<Handle<StandardMaterial>>,
}

impl Trees {
    pub fn new(meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>, assets: &AssetServer) -> Self {
        let repeat = |srgb: bool| {
            move |s: &mut ImageLoaderSettings| {
                s.is_srgb = srgb;
                s.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor { address_mode_u: ImageAddressMode::Repeat, address_mode_v: ImageAddressMode::Repeat, ..ImageSamplerDescriptor::linear() });
            }
        };
        let bark_n: Handle<Image> = assets.load_with_settings("flora/bark_n.jpg", repeat(false));
        let bark = materials.add(StandardMaterial {
            base_color: Color::srgb(0.9, 0.85, 0.8),
            base_color_texture: Some(assets.load_with_settings("flora/bark.jpg", repeat(true))),
            normal_map_texture: Some(bark_n.clone()),
            perceptual_roughness: 0.92,
            reflectance: 0.2,
            ..default()
        });
        let palm_bark = materials.add(StandardMaterial {
            base_color_texture: Some(assets.load_with_settings("flora/palm_bark.jpg", repeat(true))),
            normal_map_texture: Some(bark_n),
            perceptual_roughness: 0.9,
            reflectance: 0.2,
            ..default()
        });
        let leaf = |materials: &mut Assets<StandardMaterial>, path: &str, tint: Color| {
            materials.add(StandardMaterial {
                base_color: tint,
                base_color_texture: Some(assets.load(path.to_string())),
                alpha_mode: AlphaMode::Mask(0.32),
                perceptual_roughness: 0.75,
                reflectance: 0.15,
                ..default()
            })
        };
        let mats = vec![
            bark,
            palm_bark,
            leaf(materials, "flora/broad_leaves.png", Color::srgb(0.72, 0.88, 0.62)),
            leaf(materials, "flora/feather_leaves.png", Color::srgb(0.85, 0.95, 0.8)),
            leaf(materials, "flora/palm_frond.png", Color::WHITE),
            leaf(materials, "flora/palm_frond_dead.png", Color::WHITE),
        ];
        let mut add = |g: Geo, tangents: bool| meshes.add(g.build(tangents));
        let palms = (0..5)
            .map(|k| {
                let (trunk, crown, dead, h) = palm(9100 + k * 31);
                TreeKind { parts: vec![(add(trunk, true), PALM_BARK), (add(crown, false), FROND), (add(dead, false), DEAD)], trunk: 0.3, height: h }
            })
            .collect();
        let broad = (0..5)
            .map(|k| {
                let (bk, lv, r, h) = canopy_tree(7300 + k * 57, false);
                TreeKind { parts: vec![(add(bk, true), BARK), (add(lv, false), BROAD)], trunk: r, height: h }
            })
            .collect();
        let feather = (0..3)
            .map(|k| {
                let (bk, lv, r, h) = canopy_tree(5100 + k * 43, true);
                TreeKind { parts: vec![(add(bk, true), BARK), (add(lv, false), FEATHER)], trunk: r, height: h }
            })
            .collect();
        let bare = (0..5)
            .map(|k| {
                let (bk, _, r, _) = canopy_tree(3300 + k * 71, k % 2 == 1);
                (add(bk, true), r)
            })
            .collect();
        let cacti = (0..5).map(|k| add(cactus(6100 + k * 13), false)).collect();
        let crystals = (0..4).map(|k| add(crystals(8800 + k * 29), false)).collect();
        Self { palms, broad, feather, bare, cacti, crystals, mats }
    }
}

/// A coconut palm: a slender ringed trunk curving up from a lean, a crown
/// of long drooping fronds, a few dead ones hanging under it, and coconuts.
/// (trunk, live fronds, dead fronds and nuts, height)
fn palm(seed: u32) -> (Geo, Geo, Geo, f32) {
    let mut rng = Rng(seed | 1);
    for _ in 0..4 {
        rng.f();
    }
    let h = rng.r(9.0, 15.0);
    let lean = rng.r(0.12, 0.35) * h;
    // The curve: leaning out from the root, then turning upward.
    let path: Vec<Vec3> = (0..=24)
        .map(|i| {
            let t = i as f32 / 24.0;
            let wob = Vec3::new((t * 9.0 + seed as f32).sin(), 0.0, (t * 7.0 + seed as f32 * 0.7).cos()) * 0.06;
            Vec3::new(lean * (1.0 - (1.0 - t).powi(2)), h * t - 0.6, 0.0) + wob
        })
        .collect();
    let top = *path.last().unwrap();
    let mut trunk = Geo::default();
    trunk.limb(
        &path,
        &|t, a| {
            // A flared root bole, a slight swell below the crown, and the
            // rings of old leaf scars.
            let flare = 0.22 * (-t * 14.0).exp();
            let ring = 1.0 + 0.035 * (t * h * 5.5 * TAU).sin().max(0.0);
            (0.2 - 0.04 * t + flare + 0.03 * (-(1.0 - t) * 10.0).exp()) * ring * (1.0 + 0.04 * (a * 3.0).sin() * flare * 4.0)
        },
        10,
        2.0,
        1.6,
    );
    // The crown shaft: a green-grey swelling at the top the fronds spring
    // from, then a cap so it doesn't end open.
    let shaft: Vec<Vec3> = (0..=4).map(|i| top + Vec3::Y * (i as f32 * 0.18)).collect();
    trunk.limb(&shaft, &|t, _| 0.2 + 0.06 * (t * PI).sin() - 0.18 * t * t, 10, 2.0, 1.6);

    let mut crown = Geo::default();
    let mut dead = Geo::default();
    let n = rng.r(14.0, 19.0) as usize;
    let golden = PI * (3.0 - 5f32.sqrt());
    let spin = rng.r(0.0, TAU);
    for i in 0..n {
        let age = i as f32 / (n - 1) as f32; // 0 the youngest (upright) .. 1 the oldest
        let yaw = spin + i as f32 * golden + rng.r(-0.15, 0.15);
        let elev = (65.0 - 85.0 * age + rng.r(-8.0, 8.0)).to_radians();
        let len = rng.r(4.2, 5.4) * (0.75 + 0.25 * (1.0 - (age - 0.4).abs()));
        frond(&mut crown, top + Vec3::Y * 0.6, yaw, elev, len, len * 0.36, rng.r(0.7, 1.2) + 0.5 * age, rng.r(-0.25, 0.25));
    }
    // Dead fronds hanging against the trunk.
    for _ in 0..(rng.r(2.0, 5.0) as usize) {
        let yaw = rng.r(0.0, TAU);
        let len = rng.r(3.2, 4.4);
        frond(&mut dead, top + Vec3::Y * 0.2, yaw, rng.r(-75.0, -60.0f32).to_radians(), len, len * 0.28, 0.25, rng.r(-0.3, 0.3));
    }
    // A bunch of coconuts under the crown.
    for _ in 0..(rng.r(3.0, 8.0) as usize) {
        let a = rng.r(0.0, TAU);
        let c = top + Vec3::new(a.cos() * 0.32, rng.r(0.05, 0.4), a.sin() * 0.32);
        dead.ball(c, rng.r(0.13, 0.17), Vec2::new(0.5, 0.5));
    }
    (trunk, crown, dead, h)
}

/// One palm frond: a strip arching out and drooping, folded down either
/// side of the midrib as the leaflets hang. The texture's tip is at v = 0.
#[allow(clippy::too_many_arguments)]
fn frond(g: &mut Geo, base: Vec3, yaw: f32, elev: f32, len: f32, width: f32, droop: f32, twist: f32) {
    let segs = 12;
    let head = Vec3::new(yaw.cos(), 0.0, yaw.sin());
    let side0 = Vec3::new(-head.z, 0.0, head.x);
    let mut p = base;
    let mut rows = Vec::new();
    for s in 0..=segs {
        let t = s as f32 / segs as f32;
        let pitch = elev - droop * t.powf(1.5);
        let dir = head * pitch.cos() + Vec3::Y * pitch.sin();
        if s > 0 {
            p += dir * (len / segs as f32);
        }
        // The blade's side turns a little along its length (twist), and
        // the halves hang more toward the tip.
        let side = Quat::from_axis_angle(dir, twist * t) * side0;
        let up = side.cross(dir).normalize();
        let up = if up.y < 0.0 { -up } else { up };
        let hang = 0.3 + 0.35 * t;
        let w = width * 0.5;
        let l = p - side * w + -up * w * hang;
        let r = p + side * w + -up * w * hang;
        let n_l = (up * 0.8 - side * 0.35 + Vec3::Y * 0.3).normalize();
        let n_r = (up * 0.8 + side * 0.35 + Vec3::Y * 0.3).normalize();
        let n_m = (up + Vec3::Y * 0.3).normalize();
        let v = 1.0 - t;
        rows.push([g.vert(l, n_l, Vec2::new(0.0, v)), g.vert(p, n_m, Vec2::new(0.5, v)), g.vert(r, n_r, Vec2::new(1.0, v))]);
    }
    for s in 0..segs {
        let (a, b) = (rows[s], rows[s + 1]);
        for k in 0..2 {
            g.tri2(a[k], b[k], b[k + 1]);
            g.tri2(a[k], b[k + 1], a[k + 1]);
        }
    }
}

/// A broadleaf rainforest tree (or, `feather`, a flatter-crowned tree of
/// fine compound leaves): a buttressed trunk forking into limbs, each
/// limb ending in clumps of leaf cards. (bark, leaves, trunk radius, height)
fn canopy_tree(seed: u32, feather: bool) -> (Geo, Geo, f32, f32) {
    let mut rng = Rng(seed | 1);
    for _ in 0..4 {
        rng.f();
    }
    let mut bark = Geo::default();
    let mut leaves = Geo::default();
    let (h, r0) = if feather { (rng.r(4.0, 6.0), rng.r(0.28, 0.38)) } else { (rng.r(7.0, 11.0), rng.r(0.45, 0.62)) };
    let lean = Vec3::new(rng.r(-1.0, 1.0), 0.0, rng.r(-1.0, 1.0)) * h * 0.06;
    let ctrl = [Vec3::new(0.0, -0.8, 0.0), Vec3::Y * h * 0.33 + lean * 0.3 + rng.dir() * 0.15, Vec3::Y * h * 0.7 + lean * 0.8 + rng.dir() * 0.2, Vec3::Y * h + lean];
    let path = crate::meshes::spline(&ctrl, 6);
    let lobes = if feather { 3.0 } else { rng.r(4.0, 6.0).floor() };
    let phase = rng.r(0.0, TAU);
    let butt = if feather { 0.4 } else { 1.3 };
    bark.limb(
        &path,
        &move |t, a| {
            // Buttress roots: fins at the foot, fading up the trunk.
            let fin = (a * lobes + phase).cos().max(0.0).powi(4);
            let foot = (-t * h / 1.1).exp();
            r0 * (1.0 - 0.35 * t) * (1.0 + butt * foot * fin + 0.5 * foot) * (1.0 + 0.03 * (a * 7.0 + t * 20.0).sin())
        },
        16,
        3.0,
        2.2,
    );
    let top = *path.last().unwrap();
    // The crown's middle, for lighting the leaves as one rounded mass.
    let crown_mid = top + Vec3::Y * if feather { 1.5 } else { 3.5 };
    let crown_r = if feather { 6.0 } else { 6.5 };
    let limbs = if feather { rng.r(4.0, 6.0) as usize } else { rng.r(4.0, 6.0) as usize };
    let spin = rng.r(0.0, TAU);
    for i in 0..limbs {
        let a = spin + i as f32 / limbs as f32 * TAU + rng.r(-0.3, 0.3);
        let out = Vec3::new(a.cos(), 0.0, a.sin());
        let rise = if feather { rng.r(0.35, 0.6) } else { rng.r(0.7, 1.3) };
        let dir = (out + Vec3::Y * rise).normalize();
        let len = if feather { rng.r(3.5, 5.0) } else { rng.r(3.5, 5.5) };
        branch(&mut bark, &mut leaves, &mut rng, top - Vec3::Y * 0.3, dir, len, r0 * 0.55, 2, feather, crown_mid, crown_r);
    }
    (bark, leaves, r0, h)
}

/// A limb from `start` along `dir`, forking `depth` more times; the last
/// twigs end in leaf clumps.
#[allow(clippy::too_many_arguments)]
fn branch(bark: &mut Geo, leaves: &mut Geo, rng: &mut Rng, start: Vec3, dir: Vec3, len: f32, r: f32, depth: u32, feather: bool, crown_mid: Vec3, crown_r: f32) {
    // A gentle curve: bending a little at random, and up toward the light
    // (or out flat, for the feathery tree's umbrella).
    let bend = (rng.dir() * 0.35 + Vec3::Y * if feather { -0.05 } else { 0.25 }) * len;
    let ctrl = [start, start + dir * len * 0.4 + bend * 0.2, start + dir * len * 0.75 + bend * 0.6, start + dir * len + bend];
    let path = crate::meshes::spline(&ctrl, 3);
    let end = *path.last().unwrap();
    bark.limb(&path, &|t, _| r * (1.0 - 0.45 * t), if depth >= 2 { 8 } else { 6 }, 1.0, 2.0);
    if depth == 0 {
        clump(leaves, rng, end, (end - start).normalize_or(Vec3::Y), feather, crown_mid, crown_r);
        return;
    }
    let kids = if depth == 2 { rng.r(2.0, 3.99) as usize } else { 2 };
    for k in 0..kids {
        let t = if k == 0 { 1.0 } else { rng.r(0.55, 0.9) };
        let at = path[((path.len() - 1) as f32 * t) as usize];
        let axis = dir.cross(rng.dir()).normalize_or(Vec3::X);
        let nd = (Quat::from_axis_angle(axis, rng.r(0.4, 0.8)) * (end - start).normalize_or(dir) + Vec3::Y * if feather { 0.0 } else { 0.2 }).normalize();
        let kl = len * rng.r(0.55, 0.75);
        branch(bark, leaves, rng, at, nd, kl, r * 0.55, depth - 1, feather, crown_mid, crown_r);
    }
    // Clumps part-way along the bigger limbs, too, filling the crown.
    if depth == 1 || (depth == 2 && !feather) {
        let at = path[path.len() * 2 / 3];
        clump(leaves, rng, at, dir, feather, crown_mid, crown_r);
    }
}

/// A clump of leaf cards round a twig's end.
fn clump(leaves: &mut Geo, rng: &mut Rng, at: Vec3, dir: Vec3, feather: bool, crown_mid: Vec3, crown_r: f32) {
    let n = if feather { 8 } else { 13 };
    for _ in 0..n {
        // Each card reaches out from the twig: mostly along it and up,
        // some way to the side.
        let out = if feather {
            (dir * 0.6 + rng.dir() * 0.7 + Vec3::Y * 0.1).normalize()
        } else {
            (dir * 0.8 + rng.dir() * 0.8 + Vec3::Y * 0.25).normalize()
        };
        let mut right = out.cross(rng.dir()).normalize_or(Vec3::X);
        if feather {
            // Feathery leaves spread flat: the card's face toward the sky.
            right = out.cross(Vec3::Y).normalize_or(Vec3::X);
            if rng.f() < 0.5 {
                right = -right;
            }
        }
        let size = if feather { rng.r(2.6, 3.4) } else { rng.r(2.8, 3.8) };
        let foot = at - out * size * 0.12;
        let mid = foot + out * size * 0.5;
        // Lit as part of the whole crown: facing out from its middle, a
        // little skyward, so the canopy shades like a mass of leaves.
        let n = ((mid - crown_mid) / crown_r + Vec3::Y * 0.5).normalize_or(Vec3::Y);
        leaves.card(foot, out, right, size, size, n);
    }
}

/// A columnar cactus: a ribbed trunk, rounded at the top, and up to four
/// arms that go out and turn upward. (Unit: metres; 3-7 m tall.)
fn cactus(seed: u32) -> Geo {
    let mut rng = Rng(seed | 1);
    for _ in 0..4 {
        rng.f();
    }
    let mut g = Geo::default();
    let h = rng.r(3.0, 7.0);
    let r0 = rng.r(0.28, 0.4);
    let ribs = rng.r(10.0, 15.0).floor();
    let rib = move |r: f32, a: f32| r * (1.0 + 0.09 * (a * ribs).cos().abs().sqrt());
    let col: Vec<Vec3> = (0..=16).map(|i| Vec3::new(0.0, -0.3 + (h + 0.3) * i as f32 / 16.0, 0.0)).collect();
    g.limb(&col, &move |t, a| rib(r0 * (1.0 - (t - 0.92).max(0.0) * 9.0).max(0.12).sqrt(), a), 28, 1.0, 1.0);
    let arms = (rng.r(0.0, 4.99)) as usize;
    let spin = rng.r(0.0, TAU);
    for k in 0..arms {
        let a = spin + k as f32 * TAU / arms.max(1) as f32 + rng.r(-0.4, 0.4);
        let out = Vec3::new(a.cos(), 0.0, a.sin());
        let y = h * rng.r(0.3, 0.6);
        let reach = rng.r(0.6, 1.0);
        let up = rng.r(1.0, h * 0.45);
        let ar = r0 * rng.r(0.6, 0.8);
        // Out from the trunk, an elbow, then straight up.
        let ctrl = [Vec3::Y * y, Vec3::Y * y + out * reach * 0.7, Vec3::Y * (y + 0.25) + out * reach, Vec3::Y * (y + 0.25 + up * 0.5) + out * reach, Vec3::Y * (y + 0.25 + up) + out * reach];
        let path = crate::meshes::spline(&ctrl, 4);
        g.limb(&path, &move |t, a| rib(ar * (1.0 - (t - 0.9).max(0.0) * 8.0).max(0.15).sqrt(), a), 20, 1.0, 1.0);
    }
    g
}

/// A cluster of ice crystals: six-sided prisms with pointed tips, leaning
/// out from a common root, the tallest in the middle. (Up to ~6 m.)
fn crystals(seed: u32) -> Geo {
    let mut rng = Rng(seed | 1);
    for _ in 0..4 {
        rng.f();
    }
    let mut g = Geo::default();
    let n = rng.r(5.0, 11.0) as usize;
    for k in 0..n {
        let main = k == 0;
        let len = if main { rng.r(4.0, 6.0) } else { rng.r(1.0, 4.0) };
        let r = len * rng.r(0.1, 0.16);
        let tilt = if main { rng.r(0.0, 0.2) } else { rng.r(0.25, 0.8) };
        let yaw = rng.r(0.0, TAU);
        let axis = (Vec3::Y * tilt.cos() + Vec3::new(yaw.cos(), 0.0, yaw.sin()) * tilt.sin()).normalize();
        let root = Vec3::new(rng.r(-0.6, 0.6), -0.5, rng.r(-0.6, 0.6));
        let (u, v) = axis.any_orthonormal_pair();
        let tip = root + axis * len;
        let shoulder = root + axis * len * 0.82;
        // Flat-shaded: each face its own vertices.
        for f in 0..6 {
            let a0 = f as f32 / 6.0 * TAU;
            let a1 = (f + 1) as f32 / 6.0 * TAU;
            let d0 = u * a0.cos() + v * a0.sin();
            let d1 = u * a1.cos() + v * a1.sin();
            let nf = (d0 + d1).normalize();
            let (p0, p1, p2, p3) = (root + d0 * r, root + d1 * r, shoulder + d1 * r, shoulder + d0 * r);
            let i0 = g.vert(p0, nf, Vec2::new(0.0, 1.0));
            let i1 = g.vert(p1, nf, Vec2::new(1.0, 1.0));
            let i2 = g.vert(p2, nf, Vec2::new(1.0, 0.0));
            let i3 = g.vert(p3, nf, Vec2::new(0.0, 0.0));
            g.idx.extend([i0, i1, i2, i0, i2, i3]);
            // The point.
            let nt = (nf + axis * 0.6).normalize();
            let j0 = g.vert(p3, nt, Vec2::ZERO);
            let j1 = g.vert(p2, nt, Vec2::X);
            let j2 = g.vert(tip, nt, Vec2::new(0.5, 0.0));
            g.idx.extend([j0, j1, j2]);
        }
    }
    // (Winding: make every face's front the side its normal points to.)
    let mut idx = std::mem::take(&mut g.idx);
    for t in idx.chunks_mut(3) {
        let (a, b, c) = (Vec3::from(g.pos[t[0] as usize]), Vec3::from(g.pos[t[1] as usize]), Vec3::from(g.pos[t[2] as usize]));
        if (b - a).cross(c - a).dot(Vec3::from(g.nrm[t[0] as usize])) < 0.0 {
            t.swap(1, 2);
        }
    }
    g.idx = idx;
    g
}
