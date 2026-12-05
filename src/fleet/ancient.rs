//! The Ancients' ships, adrift since before there were people to name
//! them. They built like temple-makers: hulls of dressed black stone,
//! faceted; pointed arches standing over their backs like the ribs of a
//! nave; stepped terraces; a gate of two pylons and a lintel at every
//! stern, the drive firing through it; and one great lens, which still
//! slowly brightens and dims. Glyphs are cut along every hull, and a faint
//! teal still runs in them. Built for bodies three times our size. No air.
//! Everything is too big. Most of it is empty. Some of it isn't.

use bevy::prelude::*;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

use super::{
    deco::{along, Ext},
    hull::{k, Hull, Volume},
    kit::Race,
    plan::{build, r, Built, Ctx, Kind::*, Level, Spec},
};

const POI: Color = Color::srgb(0.4, 0.75, 0.7);
const DECK: f32 = 11.0;

/// A great lens's glow, which slowly brightens and dims on its own.
#[derive(Component)]
pub struct Watch {
    pub mat: Handle<StandardMaterial>,
    pub phase: f32,
}

/// A material for a lens, pulsing on its own rhythm.
pub(super) fn iris(cx: &mut Ctx, phase: f32) -> Handle<StandardMaterial> {
    let mat = cx.materials.add(StandardMaterial { base_color: Color::BLACK, emissive: LinearRgba::rgb(0.5, 2.6, 2.2), ..default() });
    cx.c.spawn(Watch { mat: mat.clone(), phase });
    mat
}

/// Lenses brighten for long stretches, dim slowly, and now and then flare.
pub fn watch(time: Res<Time>, watchers: Query<&Watch>, mut materials: ResMut<Assets<StandardMaterial>>) {
    let t = time.elapsed_secs();
    for w in &watchers {
        let s = ((t * 0.23 + w.phase).sin() * 0.5 + 0.5).powf(0.6);
        let flare = ((t * 0.07 + w.phase * 3.0).sin() - 0.96).max(0.0) * 60.0;
        if let Some(m) = materials.get_mut(&w.mat) {
            m.emissive = LinearRgba::rgb(0.5, 2.6, 2.2) * (0.08 + s * 0.92 + flare);
        }
    }
}

/// A block of stone `size` across, its texture at the hull's scale.
pub(super) fn slab(size: Vec3) -> Mesh {
    let mut m: Mesh = Cuboid::from_size(size).into();
    let tile = 6.0;
    if let Some(bevy::mesh::VertexAttributeValues::Float32x2(uv)) = m.attribute_mut(Mesh::ATTRIBUTE_UV_0) {
        // Cuboid faces come in fours: +z, -z, +x, -x, +y, -y.
        let dims = [(size.x, size.y), (size.x, size.y), (size.z, size.y), (size.z, size.y), (size.x, size.z), (size.x, size.z)];
        for (i, t) in uv.iter_mut().enumerate() {
            let (a, b) = dims[(i / 4).min(5)];
            t[0] *= a / tile;
            t[1] *= b / tile;
        }
    }
    m
}

/// A stone beam from `a` to `b` in the plane across the ship, `t` square.
fn beam(x: &mut Ext, a: Vec3, b: Vec3, t: f32, depth: f32, mat: &Handle<StandardMaterial>) {
    let d = b - a;
    x.add(slab(Vec3::new(t, d.length() + t * 0.5, depth)), mat, Transform::from_translation((a + b) * 0.5).with_rotation(Quat::from_rotation_arc(Vec3::Y, d.normalize_or(Vec3::Y))));
}

/// A pointed arch standing over the hull at `z`: footed on the skin at
/// `foot` (radians up from the beam line, each side), its point `rise`
/// over the top, `t` thick. A keystone glows at its point.
pub(super) fn arch(x: &mut Ext, v: &Volume, z: f32, foot: f32, rise: f32, t: f32) {
    let (stone, dark, glow) = (x.kit.accent.clone(), x.kit.hull_dark.clone(), x.kit.floor_glow.clone());
    let (top, _) = v.surface(z, FRAC_PI_2);
    let apex = Vec3::new(top.x, top.y + rise, z);
    for th in [foot, PI - foot] {
        let (f, n) = v.surface(z, th);
        let f = f - n * t * 0.3;
        let ctrl = Vec3::new(f.x * 0.9, top.y + rise * 0.8, z);
        let segs = 9;
        let mut last = f;
        for i in 1..=segs {
            let u = i as f32 / segs as f32;
            let p = f * (1.0 - u) * (1.0 - u) + ctrl * 2.0 * u * (1.0 - u) + apex * u * u;
            beam(x, last, p, t, t * 3.2, &stone);
            last = p;
        }
        // Its plinth on the hull.
        x.add(slab(Vec3::new(t * 2.2, t * 1.2, t * 2.6)), &dark, Transform::from_translation(f + n * t * 0.3).with_rotation(Quat::from_rotation_arc(Vec3::Y, n)));
    }
    x.glow(Cuboid::new(t * 0.9, t * 0.9, t * 2.0), &glow, Transform::from_translation(apex + Vec3::Y * t * 0.2).with_rotation(Quat::from_rotation_z(PI / 4.0)));
}

/// A nave of `n` arches from z0 to z1.
pub(super) fn nave(x: &mut Ext, v: &Volume, z0: f32, z1: f32, n: usize, foot: f32, rise: f32, t: f32) {
    for i in 0..n {
        let z = if n == 1 { (z0 + z1) * 0.5 } else { z0 + (z1 - z0) * i as f32 / (n - 1) as f32 };
        arch(x, v, z, foot, rise, t);
    }
}

/// Stepped terraces on the back from z0 to z1: `steps` tiers, each `h`
/// tall, narrowing as they climb; a glyph line under every edge.
pub(super) fn terraces(x: &mut Ext, v: &Volume, z0: f32, z1: f32, steps: usize, h: f32, w: f32) {
    let (stone, glow) = (x.kit.hull.clone(), x.kit.floor_glow.clone());
    let base = [z0, (z0 + z1) * 0.5, z1].iter().map(|z| v.surface(*z, FRAC_PI_2).0.y).fold(f32::MAX, f32::min) - h * 0.6;
    let cx = v.surface((z0 + z1) * 0.5, FRAC_PI_2).0.x;
    for i in 0..steps {
        let f = 1.0 - i as f32 * 0.8 / steps as f32;
        let (ww, ll) = (w * f, (z1 - z0) * (1.0 - i as f32 * 0.6 / steps as f32));
        let zc = (z0 + z1) * 0.5 + i as f32 * (z1 - z0) * 0.05;
        let y = base + h * (i as f32 + 0.5) + if i == 0 { -h * 0.4 } else { 0.0 };
        let hh = if i == 0 { h * 1.8 } else { h };
        x.add(slab(Vec3::new(ww, hh, ll)), &stone, Transform::from_xyz(cx, y, zc));
        let ey = y + hh * 0.5 - h * 0.12;
        x.glow(Cuboid::new(ww + 0.04, h * 0.05, 0.05 + h * 0.02), &glow, Transform::from_xyz(cx, ey, zc - ll * 0.5 - 0.02));
        for s in [-1.0f32, 1.0] {
            x.glow(Cuboid::new(0.05 + h * 0.02, h * 0.05, ll * 0.9), &glow, Transform::from_xyz(cx + s * (ww * 0.5 + 0.02), ey, zc));
        }
    }
}

/// A great lens of glass, the bridge's window behind it: the light only a
/// ring round its rim, nothing solid in the middle.
pub(super) fn glass_lens(x: &mut Ext, at: Vec3, n: Vec3, r: f32, iris: &Handle<StandardMaterial>) {
    lens_of(x, at, n, r, iris, true, true);
}

/// A small craft's lenses: round ports set into its prow. The stone of the
/// prow is laid over the bow window, open only through each lens (`eyes`:
/// centre x, y and radius, on the prow's face), and each lens's rim and
/// ring of light sit right in the stone round its glass: from the seat you
/// look out through the round glass, nothing floating in front of it.
pub(super) fn glass_eyes(cx: &mut Ctx, x: &Ext, eyes: &[(f32, f32, f32)], irises: &[&Handle<StandardMaterial>]) {
    let bows: Vec<(Vec3, Vec2)> = x.windows.iter().filter(|(_, o, _)| o.z < -0.7).map(|(c, _, h)| (*c, *h)).collect();
    // The prow's face (the skin the bow windows come out through).
    let face = bows.iter().map(|(c, _)| c.z).fold(f32::INFINITY, f32::min);
    let face = if face.is_finite() { face } else { -1.0 };
    let (stone, dark, pane) = (x.kit.hull.clone(), x.kit.hull_dark.clone(), x.kit.outer_pane.clone());
    // The stone over the windows, strip by strip, open through the lenses.
    if !bows.is_empty() {
        let lo = bows.iter().fold(Vec2::splat(f32::MAX), |a, (c, h)| a.min(c.xy() - *h)) - Vec2::splat(0.3);
        let hi = bows.iter().fold(Vec2::splat(f32::MIN), |a, (c, h)| a.max(c.xy() + *h)) + Vec2::splat(0.3);
        let (mut pos, mut nrm, mut uv, mut idx) = (Vec::<[f32; 3]>::new(), Vec::<[f32; 3]>::new(), Vec::<[f32; 2]>::new(), Vec::<u32>::new());
        let mut quad = |a: Vec2, b: Vec2| {
            for (z, n) in [(face - 0.04, -1.0f32), (face - 0.01, 1.0)] {
                let base = pos.len() as u32;
                for p in [Vec2::new(a.x, a.y), Vec2::new(b.x, a.y), Vec2::new(b.x, b.y), Vec2::new(a.x, b.y)] {
                    pos.push([p.x, p.y, z]);
                    nrm.push([0.0, 0.0, n]);
                    uv.push([p.x * 0.25, p.y * 0.25]);
                }
                if n < 0.0 {
                    idx.extend([base, base + 2, base + 1, base, base + 3, base + 2]);
                } else {
                    idx.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
                }
            }
        };
        let step = 0.05;
        let mut y = lo.y;
        while y < hi.y {
            let (y0, y1) = (y, (y + step).min(hi.y));
            let ym = (y0 + y1) * 0.5;
            // Where this strip is open: each lens's chord at its height.
            let mut holes: Vec<(f32, f32)> = eyes.iter().filter(|&&(_, ey, r)| (ym - ey).abs() < r).map(|&(ex, ey, r)| {
                let w = (r * r - (ym - ey).powi(2)).sqrt();
                (ex - w, ex + w)
            }).collect();
            holes.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut x0 = lo.x;
            for (a, b) in holes {
                if a > x0 {
                    quad(Vec2::new(x0, y0), Vec2::new(a.min(hi.x), y1));
                }
                x0 = x0.max(b);
            }
            if x0 < hi.x {
                quad(Vec2::new(x0, y0), Vec2::new(hi.x, y1));
            }
            y = y1;
        }
        let mut mesh = Mesh::new(bevy::mesh::PrimitiveTopology::TriangleList, default());
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos);
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, nrm);
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv);
        mesh.insert_indices(bevy::mesh::Indices::U32(idx));
        cx.c.spawn((Mesh3d(cx.meshes.add(mesh)), MeshMaterial3d(stone), Transform::default(), crate::ship::HullPart, ChildOf(x.root)));
    }
    // Each lens: glass on the face, a dark rim half sunk in the stone round
    // it, the ring of light on the rim.
    for (i, &(ex, ey, r)) in eyes.iter().enumerate() {
        let iris = irises[i % irises.len()];
        let c = Vec3::new(ex, ey, face);
        let mut part = |mesh: Mesh, mat: &Handle<StandardMaterial>, t: Transform| {
            cx.c.spawn((Mesh3d(cx.meshes.add(mesh)), MeshMaterial3d(mat.clone()), t, crate::ship::HullPart, ChildOf(x.root)));
        };
        part(Circle::new(r).mesh().resolution(64).build(), &pane, Transform::from_translation(c - Vec3::Z * 0.02).with_rotation(Quat::from_rotation_arc(Vec3::Z, Vec3::NEG_Z)));
        // (Where two lenses run together, neither rim crosses the other's
        // glass.)
        let others: Vec<(f32, f32, f32)> = eyes.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, e)| *e).collect();
        part(rim(r + 0.08, 0.32, (0.15, -0.15), &others, (ex, ey)), &dark, Transform::from_translation(c));
        part(rim(r + 0.08, 0.1, (-0.15, -0.19), &others, (ex, ey)), iris, Transform::from_translation(c));
    }
}

/// A flat ring round a lens (in its own space, facing -Z), `w` wide,
/// from `z.0` back to `z.1` forward: its face, back and both edges, left
/// out wherever it would lie over another lens (`others`, centres and
/// radii, in the prow's x/y; the ring's own centre is `at`).
fn rim(r: f32, w: f32, z: (f32, f32), others: &[(f32, f32, f32)], at: (f32, f32)) -> Mesh {
    let n = 128;
    let (mut pos, mut nrm, mut idx) = (Vec::<[f32; 3]>::new(), Vec::<[f32; 3]>::new(), Vec::<u32>::new());
    let mut quad = |q: [Vec3; 4], nn: Vec3| {
        let base = pos.len() as u32;
        for p in q {
            pos.push(p.to_array());
            nrm.push(nn.to_array());
        }
        // (Wound to face `nn`.)
        let fw = (q[1] - q[0]).cross(q[2] - q[0]).dot(nn) > 0.0;
        if fw {
            idx.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
        } else {
            idx.extend([base, base + 2, base + 1, base, base + 3, base + 2]);
        }
    };
    for k in 0..n {
        let (a0, a1) = (k as f32 / n as f32 * TAU, (k + 1) as f32 / n as f32 * TAU);
        let am = (a0 + a1) * 0.5;
        let m = Vec2::new(at.0 + am.cos() * r, at.1 + am.sin() * r);
        if others.iter().any(|&(ox, oy, or)| m.distance(Vec2::new(ox, oy)) < or + w * 0.5) {
            continue;
        }
        let d = |a: f32| Vec3::new(a.cos(), a.sin(), 0.0);
        let (i0, i1, o0, o1) = (d(a0) * (r - w * 0.5), d(a1) * (r - w * 0.5), d(a0) * (r + w * 0.5), d(a1) * (r + w * 0.5));
        let (zf, zb) = (Vec3::Z * z.1, Vec3::Z * z.0);
        quad([i0 + zf, o0 + zf, o1 + zf, i1 + zf], Vec3::NEG_Z);
        quad([i0 + zb, o0 + zb, o1 + zb, i1 + zb], Vec3::Z);
        quad([o0 + zb, o1 + zb, o1 + zf, o0 + zf], d(am));
        quad([i0 + zb, i1 + zb, i1 + zf, i0 + zf], -d(am));
    }
    let mut mesh = Mesh::new(bevy::mesh::PrimitiveTopology::TriangleList, default());
    let uv = vec![[0.0f32, 0.0]; pos.len()];
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, nrm);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv);
    mesh.insert_indices(bevy::mesh::Indices::U32(idx));
    mesh
}

fn lens_of(x: &mut Ext, at: Vec3, n: Vec3, r: f32, iris: &Handle<StandardMaterial>, glass: bool, framed: bool) {
    let (stone, dark) = (x.kit.accent.clone(), x.kit.hull_dark.clone());
    let n = n.normalize_or(Vec3::NEG_Z);
    let rot = Quat::from_rotation_arc(Vec3::Y, n);
    // A square frame, set at forty-five degrees.
    let frame = rot * Quat::from_rotation_y(PI / 4.0);
    for k in 0..if framed { 4 } else { 0 } {
        let a = k as f32 * FRAC_PI_2;
        let side = frame * Vec3::new(a.cos(), 0.0, a.sin());
        x.add(slab(Vec3::new(r * 0.36, r * 0.5, r * 2.72)), &stone, Transform::from_translation(at + side * r * 1.18).with_rotation(frame * Quat::from_rotation_y(-a)));
    }
    if glass {
        // (One pane, seen from outside only: from the bridge you look
        // straight through it.)
        let pane = x.kit.outer_pane.clone();
        x.add(Circle::new(r * 0.9).mesh().resolution(48).build(), &pane, Transform::from_translation(at + n * r * 0.06).with_rotation(Quat::from_rotation_arc(Vec3::Z, n)));
        x.glow(Torus { minor_radius: r * 0.03, major_radius: r * 0.84 }.mesh().major_resolution(48).minor_resolution(4).build(), iris, Transform::from_translation(at + n * r * 0.1).with_rotation(rot));
    } else {
        x.add(Cylinder::new(r * 1.02, r * 0.3).mesh().resolution(40).build(), &dark, Transform::from_translation(at - n * r * 0.1).with_rotation(rot));
        x.glow(Cylinder::new(r * 0.82, r * 0.05).mesh().resolution(40).build(), iris, Transform::from_translation(at + n * r * 0.06).with_rotation(rot));
    }
    x.add(Torus { minor_radius: r * 0.08, major_radius: r * 0.9 }.mesh().major_resolution(40).minor_resolution(4).build(), &dark, Transform::from_translation(at + n * r * 0.08).with_rotation(rot));
}

/// The gate at the stern: two pylons standing on the hull's flanks at
/// `z`, a lintel across their heads, a band of light under it.
pub(super) fn gate(x: &mut Ext, v: &Volume, z: f32, h: f32, t: f32) {
    let (stone, dark, glow) = (x.kit.hull.clone(), x.kit.hull_dark.clone(), x.kit.floor_glow.clone());
    let Some(key) = v.at(z) else { return };
    let half = key.rx + t * 0.45;
    let (y0, y1) = (key.cy - h * 0.5, key.cy + h * 0.5);
    for s in [-1.0f32, 1.0] {
        let xx = v.cx + s * half;
        // A pylon: a broad base, a narrower shaft, a cap.
        x.add(slab(Vec3::new(t * 1.3, h * 0.35, t * 1.6)), &dark, Transform::from_xyz(xx, y0 + h * 0.175, z));
        x.add(slab(Vec3::new(t, h * 0.7, t * 1.2)), &stone, Transform::from_xyz(xx, y0 + h * 0.6, z));
        x.glow(Cuboid::new(t * 0.12, h * 0.5, t * 1.25), &glow, Transform::from_xyz(xx - s * t * 0.5, y0 + h * 0.6, z));
    }
    x.add(slab(Vec3::new(half * 2.0 + t * 2.2, t * 0.9, t * 1.6)), &dark, Transform::from_xyz(v.cx, y1 + t * 0.45, z));
    x.glow(Cuboid::new(half * 2.0 - t * 0.6, t * 0.1, t * 1.0), &glow, Transform::from_xyz(v.cx, y1 - t * 0.08, z));
}

/// Glyphs cut down the hull at each angle: dashes of light, of uneven
/// length, like writing, with now and then a stroke across.
pub(super) fn glyphs(x: &mut Ext, v: &Volume, z0: f32, z1: f32, angles: &[f32], pitch: f32, seed: i32) {
    let glow = x.kit.floor_glow.clone();
    for (j, a) in angles.iter().enumerate() {
        let w = (pitch * 0.006).clamp(0.006, 0.02);
        let mut z = z0;
        let mut i = 0;
        while z < z1 {
            let h = |kk: i32| crate::textures::hash3(seed, j as i32 * 31 + kk, i, 7);
            let len = pitch * (0.25 + h(1) * 0.9);
            let e = (z + len).min(z1);
            x.band(v, z, e, *a - w, *a + w, 1.006, &glow, true);
            if h(2) > 0.6 {
                let tz = z + (e - z) * h(3);
                x.band(v, tz, tz + pitch * 0.06, *a - w * 6.0, *a + w * 6.0, 1.006, &glow, true);
            }
            z = e + pitch * (0.15 + h(4) * 0.3);
            i += 1;
        }
    }
}

/// A great ring of stone round the long axis at `at`, `r` out and `t`
/// square, held off the hull on `n` stone spokes from `hub` out.
pub(super) fn halo(x: &mut Ext, at: Vec3, hub: f32, r: f32, t: f32, n: usize) {
    let (stone, dark, glow) = (x.kit.accent.clone(), x.kit.hull_dark.clone(), x.kit.floor_glow.clone());
    x.add(Torus { minor_radius: t, major_radius: r }.mesh().major_resolution(96).minor_resolution(4).build(), &stone, Transform::from_translation(at).with_rotation(along() * Quat::from_rotation_y(0.0)));
    x.glow(Torus { minor_radius: t * 0.06, major_radius: r - t * 0.9 }.mesh().major_resolution(96).minor_resolution(4).build(), &glow, Transform::from_translation(at).with_rotation(along()));
    for i in 0..n {
        let a = i as f32 / n as f32 * TAU + PI / n as f32;
        let d = Vec3::new(a.cos(), a.sin(), 0.0);
        beam(x, at + d * hub, at + d * (r - t * 0.6), t * 0.7, t * 1.2, &dark);
    }
}

/// THE SHARD: a skiff forty metres long, sized for things three times our
/// height: a cockpit, a vault of six coffers, an engine that is a crystal.
pub fn skiff(cx: &mut Ctx, at: Transform) -> Built {
    let kit = cx.fa.kit(Race::Ancient).clone();
    // (Like its big sisters: a short blunt prow, the cockpit in its brow
    // looking out through the lens.)
    let body = Volume::new(&[k(-26.5, 7.0, 6.5, 5.0), k(-24.5, 10.0, 9.5, 5.0), k(-14.0, 12.0, 11.0, 5.0), k(16.0, 11.0, 10.5, 5.0), k(30.0, 4.0, 4.0, 5.0)], 2.2).faceted(8);
    let hull = Hull::new(vec![body.clone()]);
    let lv = Level::new(&kit, 0.0, -24.0).h(9.0).cw(3.0).bow_win().hall(r(Cockpit, 10.0)).hall(r(Vault, 22.0).lock(-1)).hall(r(Machine, 10.0));
    let spec = Spec { name: "THE SHARD", title: "ANCIENT SKIFF", blurb: "A small craft, to them. Airless. The cockpit seat is cut out of the hull's own stone, and fits you better than it should.", hull: hull.clone(), levels: vec![lv], abandoned: true, crew: 0, seed: 501, flyable: true };
    let built = build(cx, &kit, &spec, at, POI);
    let mut x = Ext::new(&kit, &built);
    let glow = iris(cx, 0.0);
    terraces(&mut x, &body, 10.0, 24.0, 2, 1.4, 9.0);
    glyphs(&mut x, &body, -22.0, 26.0, &[0.25, PI - 0.25, -0.9, PI + 0.9], 6.0, 501);
    gate(&mut x, &body, 26.0, 14.0, 2.0);
    x.nozzle(Vec3::new(0.0, 5.0, 30.2), 2.4);
    glass_eyes(cx, &x, &[(0.0, 3.8, 5.0)], &[&glow]);
    x.finish(cx, true);
    super::deco::make_flyable(cx, &built, &hull, "THE SHARD", super::small::ancient_thr(0.7));
    built
}

/// THE CANTOR: a warship three hundred metres long, a black blade with a
/// nave of arches down its back, a stepped bridge-temple forward, a great
/// lens in its brow, and over each gun room a sealed stone emitter. Three
/// decks you could fly a shuttle down.
pub fn cantor(cx: &mut Ctx, at: Transform) -> Built {
    let kit = cx.fa.kit(Race::Ancient).clone();
    // (Its bridge is its brow: the hull runs full width right up to the
    // bridge and ends in a short blunt prow, the great lens set in it.)
    let body = Volume::new(&[k(-128.0, 10.0, 9.0, 16.0), k(-123.0, 19.0, 18.0, 16.5), k(-110.0, 22.0, 22.0, 16.5), k(40.0, 24.0, 23.0, 17.0), k(100.0, 17.0, 17.0, 16.5), k(140.0, 4.0, 5.0, 16.0)], 1.7).faceted(6);
    let hull = Hull::new(vec![body.clone()]);
    let deck = |i: usize| {
        let mut l = Level::new(&kit, i as f32 * DECK, -120.0).wmax(16.0).hmax(18.0);
        l = match i {
            0 => l.hall(r(Machine, 24.0)),
            1 => l.bow_win().hall(r(Bridge, 24.0)),
            _ => l.hall(r(Shrine, 24.0)),
        };
        l = match i {
            0 => l.spine(60.0, vec![r(Stairs, 20.0), r(Vault, 20.0).lock(-1), r(Lift, 20.0)], vec![r(Gunnery, 20.0), r(Airlock, 20.0).lock(1), r(Gunnery, 20.0)]),
            1 => l.spine(60.0, vec![r(StairsTop, 20.0), r(Vault, 20.0), r(Lift, 20.0)], vec![r(Lab, 20.0), r(Seats, 20.0), r(Vault, 20.0)]),
            _ => l.spine(60.0, vec![r(Vault, 20.0), r(Storage, 20.0), r(Lift, 20.0)], vec![r(Vault, 20.0), r(Machine, 20.0), r(Vault, 20.0)]),
        };
        l = match i {
            0 => l.hall(r(Machine, 50.0).tall(2)),
            _ => l.void(50.0),
        };
        l = l.spine(60.0, vec![r(Vault, 20.0), r(Vault, 20.0), r(Lift, 20.0)], vec![r(Gunnery, 20.0), r(Vault, 20.0), r(Gunnery, 20.0)]);
        l
    };
    let spec = Spec { name: "THE CANTOR", title: "ANCIENT WARSHIP", blurb: "Three hundred and thirty metres, and every one of them built to kill something. Nothing aboard is alive. Your scanner keeps saying otherwise, for a moment at a time.", hull: hull.clone(), levels: vec![deck(0), deck(1), deck(2)], abandoned: true, crew: 0, seed: 502, flyable: false };
    let built = build(cx, &kit, &spec, at, POI);
    let mut x = Ext::new(&kit, &built);
    let glow = iris(cx, 0.0);
    // Over every gun room, its emitter: a sealed stone lintel on the flank,
    // light leaking from under it.
    for g in built.rooms_of(Gunnery) {
        let c = g.center();
        let w = hull.skin_x(c.z, c.y);
        x.add(slab(Vec3::new(3.0, 5.0, 16.0)), &kit.hull_dark, Transform::from_xyz(g.side * (w + 0.6), c.y + 2.0, c.z));
        x.glow(Cuboid::new(0.4, 0.4, 13.0), &kit.floor_glow, Transform::from_xyz(g.side * (w + 1.4), c.y - 0.2, c.z));
    }
    nave(&mut x, &body, -10.0, 104.0, 4, 0.3, 11.0, 4.5);
    terraces(&mut x, &body, -118.0, -90.0, 3, 4.0, 26.0);
    // (Glass: the bridge looks out through it.)
    glass_lens(&mut x, Vec3::new(0.0, 15.5, -128.2), Vec3::NEG_Z, 5.5, &glow);
    glyphs(&mut x, &body, -122.0, 130.0, &[0.2, PI - 0.2, -0.5, PI + 0.5, -FRAC_PI_2], 22.0, 502);
    gate(&mut x, &body, 128.0, 44.0, 7.0);
    x.finish(cx, false);
    built
}

/// THE OSSUARY: an ark half a kilometre long, built to carry a whole people
/// asleep. Four decks of vaults round a hall you could lose a city in.
pub fn ossuary(cx: &mut Ctx, at: Transform) -> Built {
    let kit = cx.fa.kit(Race::Ancient).clone();
    // (The bridge in its brow, behind a short blunt prow.)
    let body = Volume::new(&[k(-208.0, 16.0, 14.0, 22.0), k(-202.0, 36.0, 30.0, 22.0), k(-170.0, 42.0, 34.0, 22.0), k(120.0, 42.0, 34.0, 22.0), k(200.0, 30.0, 26.0, 22.0), k(240.0, 6.0, 6.0, 22.0)], 2.4).faceted(10);
    let hull = Hull::new(vec![body.clone()]);
    let mut levels = Vec::new();
    for d in 0..4 {
        let mut l = Level::new(&kit, d as f32 * DECK, -200.0).wmax(24.0).hmax(32.0);
        l = l.hall(match d {
            0 => r(Machine, 30.0),
            1 => r(Shrine, 30.0),
            2 => r(Bridge, 30.0),
            _ => r(Lab, 30.0),
        });
        if d == 2 {
            l = l.bow_win();
        }
        let vaults = |n: usize| (0..n).map(|_| r(Vault, 24.0)).collect::<Vec<_>>();
        let (mut p, mut s) = (vaults(4), vaults(4));
        p[3] = r(Lift, 24.0);
        s[3] = r(Lift, 24.0);
        if d == 0 {
            s[1] = r(Airlock, 24.0).lock(1);
            p[1] = r(Airlock, 24.0).lock(-1);
            p[0] = r(Stairs, 24.0);
        } else if d == 1 {
            p[0] = r(StairsTop, 24.0);
            p[1] = r(Seats, 24.0);
        }
        l = l.spine(96.0, p, s);
        l = if d == 0 { l.hall(r(Vault, 120.0).tall(3)) } else { l.void(120.0) };
        let (mut p, mut s) = (vaults(4), vaults(4));
        p[0] = r(Lift, 24.0);
        s[0] = r(Lift, 24.0);
        if d == 3 {
            s[2] = r(Machine, 24.0);
        }
        if d == 0 {
            p[2] = r(Airlock, 24.0).lock(-1);
            s[2] = r(Airlock, 24.0).lock(1);
        }
        l = l.spine(96.0, p, s);
        levels.push(l);
    }
    let spec = Spec { name: "THE OSSUARY", title: "ANCIENT ARK", blurb: "Half a kilometre of sealed coffers. Something carried a whole people here, asleep, and never woke them. Some of the coffers are open. From the inside.", hull: hull.clone(), levels, abandoned: true, crew: 0, seed: 503, flyable: false };
    let mut built = build(cx, &kit, &spec, at, POI);
    let mut x = Ext::new(&kit, &built);
    for z in [-190.0f32, -120.0, -40.0, 40.0, 120.0] {
        x.rib(&body, z, 6.0, 1.02, &kit.style.trim);
    }
    let glow = iris(cx, 1.0);
    // The nave over the great vault: a long procession of arches.
    nave(&mut x, &body, -70.0, 50.0, 5, 0.3, 16.0, 6.0);
    // Its guns stand on the crowns of the arches, on stone plinths: the
    // whole sky open round them.
    for i in 0..5 {
        let z = -70.0 + 30.0 * i as f32;
        let (top, _) = body.surface(z, FRAC_PI_2);
        let crown = top.y + 16.0;
        x.add(slab(Vec3::new(13.0, 5.4, 18.0)), &kit.hull_dark, Transform::from_xyz(0.0, crown + 5.7, z));
        built.perches.push((Vec3::new(0.0, crown + 8.4, z), Vec3::Y));
    }
    // The temple atop its bow: the mortuary chapel, stepped.
    terraces(&mut x, &body, -198.0, -150.0, 4, 5.0, 44.0);
    // (Glass: the bridge looks out through it.)
    glass_lens(&mut x, Vec3::new(0.0, 26.5, -208.2), Vec3::NEG_Z, 7.0, &glow);
    glyphs(&mut x, &body, -204.0, 200.0, &[0.0, 0.9, PI - 0.9, PI, -0.6, PI + 0.6], 30.0, 503);
    gate(&mut x, &body, 214.0, 70.0, 10.0);
    x.finish(cx, false);
    built
}

