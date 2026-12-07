//! Alien heads sculpted from the Fantasy Races meshes themselves.
//!
//! The race kit's bodies (elf, orc) are good heads, but they read as elves
//! and orcs. Each species here reshapes the actual mesh: a smooth warp of
//! the head's vertices in the model's T-pose, faded out by how much each
//! vertex follows the head bone (so the neck blends and the body is
//! untouched). Ears fold back into the skull, crania stretch, brows shelve,
//! ridges rise. The head is subdivided first, so ridges have enough
//! geometry to read, and the normals are carried through the warp (its
//! Jacobian), so UV seams don't open.
//!
//! The same warp runs over the eye mesh, so eyes stay in their sockets
//! (and grow with them).

use std::collections::HashMap;

use bevy::{
    asset::RenderAssetUsages,
    mesh::{
        skinning::{SkinnedMesh, SkinnedMeshInverseBindposes},
        Indices, PrimitiveTopology, VertexAttributeValues,
    },
    prelude::*,
};

use crate::textures::hash3;

pub struct SculptPlugin;

impl Plugin for SculptPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SculptCache>().add_systems(Update, sculpt_bodies.before(crate::clothes::DressBodies));
    }
}

/// Which head a species has.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum Face {
    /// As modelled (humans, beasts).
    #[default]
    None,
    /// Tall cranium swept far back, a keel from brow to crown, high cheekbones.
    Tessari,
    /// Broad and low: a bony brow shelf, banded crown, flanged temples, flat nose.
    Vorr,
    /// A high dome swept back over ridged brows, a ridged nose, high cheeks.
    Oruun,
    /// Wide at the eyes, huge dark eyes round the sides, a narrow mantis face,
    /// a low banded carapace.
    Silent,
    /// Tall and gaunt: a high ribbed dome, a smooth mask of a face with no
    /// nose or mouth to speak of, thin slit eyes.
    Ixil,
    /// A species nobody has catalogued, rolled from this seed.
    Unknown(u32),
}

/// One step of a head warp, in head units: origin between the eyes, +Y up,
/// +Z out of the face, about metres on an adult elf head.
#[derive(Clone, Copy, Debug)]
enum Op {
    /// Pull anything outside an ellipsoid back toward its surface (ears, horns).
    Clamp { c: Vec3, r: Vec3, keep: f32 },
    /// Scale about `c` by `k`, fading out over the ellipsoid `r`.
    Scale { c: Vec3, k: Vec3, r: Vec3 },
    /// Move a soft region by `off`.
    Push { c: Vec3, r: Vec3, off: Vec3 },
    /// Push a soft region out from the skull's centre.
    Swell { c: Vec3, r: Vec3, amt: f32 },
    /// Parallel ridges across a soft region, `freq` per unit along `axis`.
    Ridges { c: Vec3, r: Vec3, axis: Vec3, freq: f32, amt: f32 },
    /// A ridge down the midline, from `z0` (back) to `z1` (front), above `y0`.
    Keel { width: f32, amt: f32, z0: f32, z1: f32, y0: f32 },
    /// Everything past the plane through `c` (facing `dir`) stretched along `dir`.
    Stretch { c: Vec3, dir: Vec3, amt: f32 },
}

/// The skull's centre, for outward pushes.
const SKULL: Vec3 = Vec3::new(0.0, 0.0, -0.07);

fn sstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn soft(c: Vec3, r: Vec3, q: Vec3) -> f32 {
    let d = ((q - c) / r).length_squared();
    (-d * 2.5).exp()
}

fn outward(q: Vec3) -> Vec3 {
    (q - SKULL).normalize_or_zero()
}

impl Op {
    fn apply(&self, q: Vec3) -> Vec3 {
        match *self {
            Op::Clamp { c, r, keep } => {
                let d = (q - c) / r;
                let l = d.length();
                if l <= 1.0 {
                    return q;
                }
                // Smooth at the surface: the excess is compressed, not cut.
                let x = l - 1.0;
                let nl = 1.0 + x * keep + (1.0 - keep) * 0.04 * (1.0 - (-x / 0.04).exp());
                c + d * (nl / l) * r
            }
            Op::Scale { c, k, r } => {
                let f = 1.0 - sstep(0.6, 1.0, ((q - c) / r).length());
                q + (q - c) * (k - Vec3::ONE) * f
            }
            Op::Push { c, r, off } => q + off * soft(c, r, q),
            Op::Swell { c, r, amt } => q + outward(q) * soft(c, r, q) * amt,
            Op::Ridges { c, r, axis, freq, amt } => {
                let ph = q.dot(axis.normalize()) * freq;
                let wave = (ph * std::f32::consts::TAU).cos().max(0.0).powi(2);
                q + outward(q) * soft(c, r, q) * wave * amt
            }
            Op::Keel { width, amt, z0, z1, y0 } => {
                let f = (-(q.x / width).powi(2)).exp() * sstep(z0, z0 + 0.03, q.z) * (1.0 - sstep(z1 - 0.03, z1, q.z)) * sstep(y0, y0 + 0.03, q.y);
                q + outward(q) * f * amt
            }
            Op::Stretch { c, dir, amt } => {
                let dir = dir.normalize();
                let t = (q - c).dot(dir);
                // Softplus: a smooth one-sided distance past the plane.
                let s = 0.02;
                let sp = if t / s > 20.0 { t } else { s * (t / s).exp().ln_1p() };
                q + dir * sp * amt
            }
        }
    }

    /// The same op on the other side of the face.
    fn mirror(self) -> Op {
        let m = |v: Vec3| Vec3::new(-v.x, v.y, v.z);
        match self {
            Op::Clamp { c, r, keep } => Op::Clamp { c: m(c), r, keep },
            Op::Scale { c, k, r } => Op::Scale { c: m(c), k, r },
            Op::Push { c, r, off } => Op::Push { c: m(c), r, off: m(off) },
            Op::Swell { c, r, amt } => Op::Swell { c: m(c), r, amt },
            Op::Ridges { c, r, axis, freq, amt } => Op::Ridges { c: m(c), r, axis: m(axis), freq, amt },
            k @ Op::Keel { .. } => k,
            Op::Stretch { c, dir, amt } => Op::Stretch { c: m(c), dir: m(dir), amt },
        }
    }
}

fn warp(ops: &[Op], q: Vec3) -> Vec3 {
    ops.iter().fold(q, |q, op| op.apply(q))
}

/// Both sides of the face.
fn pair(ops: &mut Vec<Op>, op: Op) {
    ops.push(op);
    ops.push(op.mirror());
}

const fn v(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

/// Fold the race kit's long ears back into the skull.
const EARS_IN: Op = Op::Clamp { c: v(0.0, 0.01, -0.06), r: v(0.08, 0.12, 0.13), keep: 0.02 };

impl Face {
    fn ops(self) -> Vec<Op> {
        let mut o = Vec::new();
        match self {
            Face::None => {}
            Face::Tessari => {
                o.push(EARS_IN);
                // The cranium swept up and far back.
                o.push(Op::Stretch { c: v(0.0, 0.03, -0.03), dir: v(0.0, 0.6, -0.8), amt: 0.55 });
                o.push(Op::Scale { c: v(0.0, 0.06, -0.1), k: v(1.08, 1.0, 1.0), r: Vec3::splat(0.25) });
                // A keel from the brow over the crown.
                o.push(Op::Keel { width: 0.01, amt: 0.011, z0: -0.3, z1: 0.07, y0: 0.0 });
                // High, sharp cheekbones.
                pair(&mut o, Op::Swell { c: v(0.052, -0.022, 0.02), r: v(0.035, 0.012, 0.03), amt: 0.012 });
                // A long, narrow chin.
                o.push(Op::Push { c: v(0.0, -0.1, 0.03), r: v(0.04, 0.03, 0.04), off: v(0.0, -0.012, 0.004) });
                o.push(Op::Scale { c: v(0.0, -0.08, 0.0), k: v(0.97, 1.0, 1.0), r: v(0.07, 0.05, 0.12) });
            }
            Face::Vorr => {
                o.push(Op::Clamp { c: v(0.0, 0.0, -0.05), r: v(0.08, 0.13, 0.13), keep: 0.01 });
                // A long, low skull, drawn out behind.
                o.push(Op::Scale { c: v(0.0, 0.08, -0.05), k: v(0.98, 0.8, 1.05), r: v(0.2, 0.12, 0.2) });
                o.push(Op::Stretch { c: v(0.0, 0.04, -0.04), dir: v(0.0, 0.25, -1.0), amt: 0.6 });
                // A crest of bony ridges down the middle, front to back.
                o.push(Op::Keel { width: 0.014, amt: 0.016, z0: -0.35, z1: 0.06, y0: 0.0 });
                o.push(Op::Ridges { c: v(0.0, 0.08, -0.1), r: v(0.03, 0.06, 0.16), axis: v(0.0, 0.2, 1.0), freq: 22.0, amt: 0.008 });
                // A heavy brow over deep eyes.
                o.push(Op::Push { c: v(0.0, 0.03, 0.055), r: v(0.09, 0.02, 0.04), off: v(0.0, -0.003, 0.016) });
                // A short, blunt muzzle; the nose flattened to slits.
                o.push(Op::Push { c: v(0.0, -0.06, 0.07), r: v(0.05, 0.05, 0.055), off: v(0.0, -0.006, 0.032) });
                o.push(Op::Scale { c: v(0.0, -0.025, 0.085), k: v(1.15, 0.7, 0.6), r: v(0.03, 0.03, 0.04) });
                // Frills of ribbed skin at the temples and back of the jaw.
                pair(&mut o, Op::Swell { c: v(0.075, -0.02, -0.04), r: v(0.02, 0.06, 0.04), amt: 0.014 });
                pair(&mut o, Op::Ridges { c: v(0.08, -0.02, -0.04), r: v(0.03, 0.07, 0.05), axis: Vec3::Y, freq: 40.0, amt: 0.006 });
            }
            Face::Oruun => {
                o.push(Op::Clamp { c: v(0.0, 0.01, -0.06), r: v(0.08, 0.12, 0.13), keep: 0.015 });
                // A high dome, swept back.
                o.push(Op::Stretch { c: v(0.0, 0.05, -0.04), dir: v(0.0, 1.0, -0.6), amt: 0.55 });
                o.push(Op::Scale { c: v(0.0, 0.06, -0.06), k: v(1.04, 1.0, 1.0), r: v(0.2, 0.14, 0.2) });
                // Ridged brows, ridges across the forehead.
                o.push(Op::Ridges { c: v(0.0, 0.07, 0.03), r: v(0.06, 0.05, 0.06), axis: v(0.0, 1.0, 0.2), freq: 24.0, amt: 0.011 });
                o.push(Op::Push { c: v(0.0, 0.03, 0.055), r: v(0.09, 0.02, 0.04), off: v(0.0, -0.002, 0.01) });
                // A ridged nose.
                o.push(Op::Ridges { c: v(0.0, -0.005, 0.07), r: v(0.02, 0.035, 0.04), axis: Vec3::Y, freq: 55.0, amt: 0.006 });
                // High cheekbones, a narrow jaw.
                pair(&mut o, Op::Swell { c: v(0.05, -0.025, 0.025), r: v(0.03, 0.014, 0.03), amt: 0.01 });
                o.push(Op::Scale { c: v(0.0, -0.09, 0.03), k: v(0.9, 1.05, 1.0), r: v(0.1, 0.05, 0.1) });
            }
            Face::Silent => {
                o.push(Op::Clamp { c: v(0.0, 0.01, -0.06), r: v(0.08, 0.12, 0.13), keep: 0.01 });
                // Wide across the eyes.
                o.push(Op::Scale { c: v(0.0, 0.005, -0.03), k: v(1.4, 1.0, 1.0), r: v(0.2, 0.08, 0.2) });
                // Huge eyes, round toward the sides.
                pair(&mut o, Op::Scale { c: v(0.032, 0.0, 0.0), k: v(1.9, 1.7, 1.5), r: v(0.03, 0.03, 0.035) });
                pair(&mut o, Op::Push { c: v(0.032, 0.0, 0.01), r: v(0.035, 0.03, 0.04), off: v(0.014, 0.004, -0.004) });
                // A long, narrow mantis face.
                o.push(Op::Stretch { c: v(0.0, -0.03, 0.02), dir: v(0.0, -0.85, 0.5), amt: 0.4 });
                o.push(Op::Scale { c: v(0.0, -0.085, 0.04), k: v(0.5, 1.0, 0.95), r: v(0.1, 0.075, 0.14) });
                // A low, flat, banded carapace with a seam down the middle.
                o.push(Op::Scale { c: v(0.0, 0.08, -0.05), k: v(1.05, 0.8, 1.05), r: v(0.2, 0.12, 0.2) });
                o.push(Op::Ridges { c: v(0.0, 0.06, -0.07), r: v(0.1, 0.06, 0.13), axis: v(0.0, 0.25, 1.0), freq: 15.0, amt: 0.011 });
                o.push(Op::Keel { width: 0.01, amt: 0.008, z0: -0.3, z1: 0.03, y0: 0.0 });
                // Hard ridges either side of the mouth, where mandibles would be.
                pair(&mut o, Op::Push { c: v(0.024, -0.08, 0.045), r: v(0.01, 0.03, 0.02), off: v(0.006, 0.0, 0.005) });
            }
            Face::Ixil => {
                // No nose, no mouth: the lower face smoothed into a mask.
                o.push(Op::Clamp { c: v(0.0, 0.01, -0.06), r: v(0.08, 0.12, 0.13), keep: 0.01 });
                o.push(Op::Clamp { c: v(0.0, -0.05, -0.06), r: v(0.1, 0.15, 0.1), keep: 0.01 });
                o.push(Op::Scale { c: v(0.0, -0.09, 0.05), k: v(0.75, 1.0, 0.85), r: v(0.07, 0.05, 0.08) });
                // Thin slit eyes, the outer corners raised.
                pair(&mut o, Op::Scale { c: v(0.032, 0.0, 0.0), k: v(1.35, 0.4, 1.0), r: v(0.03, 0.025, 0.035) });
                pair(&mut o, Op::Push { c: v(0.05, 0.0, 0.0), r: v(0.02, 0.02, 0.03), off: v(0.004, 0.008, 0.0) });
                // A high, narrow dome, ribbed front to back.
                o.push(Op::Scale { c: v(0.0, 0.06, -0.04), k: v(0.86, 1.0, 0.95), r: v(0.2, 0.14, 0.2) });
                o.push(Op::Stretch { c: v(0.0, 0.04, -0.02), dir: v(0.0, 1.0, 0.1), amt: 0.75 });
                o.push(Op::Ridges { c: v(0.0, 0.13, -0.05), r: v(0.09, 0.12, 0.14), axis: Vec3::X, freq: 26.0, amt: 0.009 });
                // A long, tapering chin.
                o.push(Op::Stretch { c: v(0.0, -0.08, 0.03), dir: v(0.0, -1.0, 0.25), amt: 0.3 });
            }
            Face::Unknown(seed) => {
                features(seed, &mut o, false);
            }
        }
        o
    }
}

/// An uncatalogued species' head: a cranium, a brow, a nose, cheeks, a jaw
/// and eyes, each picked and sized by the seed. Returns what it picked.
fn features(seed: u32, o: &mut Vec<Op>, wheel: bool) -> Vec<&'static str> {
    let r = |k: i32| hash3(seed as i32, k, 61, 907);
    let mut names = Vec::new();
    o.push(Op::Clamp { c: v(0.0, 0.01, -0.06), r: v(0.08, 0.12, 0.13), keep: 0.01 + r(1) * 0.02 });
    // Overall: wider or narrower, taller or squatter.
    o.push(Op::Scale { c: v(0.0, 0.0, -0.05), k: v(0.88 + r(2) * 0.28, 0.9 + r(3) * 0.2, 0.95 + r(4) * 0.1), r: v(0.22, 0.22, 0.22) });
    let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
    // The cranium.
    if wheel {
        // A raised dome, ringed round the crown by a rim (Oruun).
        names.push("wheel crown");
        o.push(Op::Stretch { c: v(0.0, 0.05, -0.04), dir: v(0.0, 1.0, -0.4), amt: 0.35 });
        for k in 0..20 {
            let a = k as f32 / 20.0 * std::f32::consts::TAU;
            let (tilt, rad) = (0.5f32, 0.09);
            let c = v(a.cos() * rad, 0.07 + a.sin() * rad * tilt.sin(), -0.07 + a.sin() * rad * tilt.cos());
            o.push(Op::Swell { c, r: Vec3::splat(0.026), amt: 0.034 });
        }
    }
    match if wheel { 4 } else { (r(10) * 5.0) as u32 } {
        0 => {
            names.push("swept cranium");
            let a = lerp(0.3, 0.7, r(11));
            o.push(Op::Stretch { c: v(0.0, 0.03, -0.03), dir: v(0.0, lerp(0.2, 0.9, r(12)), -1.0), amt: a });
        }
        1 => {
            names.push("tall dome");
            o.push(Op::Stretch { c: v(0.0, 0.05, -0.04), dir: v(0.0, 1.0, -0.15), amt: lerp(0.4, 0.9, r(11)) });
        }
        2 => {
            // (Not twin lobes with a groove between: they looked like a backside.)
            names.push("rear bulb");
            o.push(Op::Swell { c: v(0.0, 0.05, -0.15), r: v(0.08, 0.07, 0.07), amt: lerp(0.02, 0.035, r(11)) });
        }
        3 => {
            names.push("flat skull");
            o.push(Op::Scale { c: v(0.0, 0.08, -0.05), k: v(1.08, lerp(0.7, 0.85, r(11)), 1.05), r: v(0.2, 0.12, 0.2) });
        }
        _ => {}
    }
    // The brow and forehead.
    match (r(20) * 5.0) as u32 {
        0 => {
            names.push("brow shelf");
            o.push(Op::Push { c: v(0.0, 0.03, 0.055), r: v(0.1, 0.025, 0.045), off: v(0.0, -0.004, lerp(0.015, 0.03, r(21))) });
        }
        1 => {
            names.push("forehead ridges");
            o.push(Op::Ridges { c: v(0.0, 0.07, 0.03), r: v(0.06, 0.05, 0.06), axis: v(0.0, 1.0, 0.2), freq: lerp(18.0, 30.0, r(21)), amt: lerp(0.008, 0.015, r(22)) });
        }
        2 => {
            names.push("forked crest");
            for s in [-1.0f32, 1.0] {
                // Two ridges from the brow, parting over the crown.
                for k in 0..5 {
                    let t = k as f32 / 4.0;
                    let c = v(s * (0.012 + t * 0.045), 0.05 + t * 0.06, 0.06 - t * 0.14);
                    o.push(Op::Swell { c, r: v(0.012, 0.03, 0.03), amt: lerp(0.006, 0.012, r(21)) });
                }
            }
        }
        3 => {
            names.push("keeled brow");
            o.push(Op::Keel { width: 0.012, amt: lerp(0.008, 0.016, r(21)), z0: -0.3, z1: 0.08, y0: 0.0 });
        }
        _ => {}
    }
    // The nose.
    match (r(30) * 4.0) as u32 {
        0 => {
            names.push("ridged nose");
            o.push(Op::Ridges { c: v(0.0, -0.005, 0.07), r: v(0.02, 0.035, 0.04), axis: Vec3::Y, freq: lerp(45.0, 70.0, r(31)), amt: lerp(0.004, 0.007, r(32)) });
        }
        1 => {
            names.push("flat nose");
            o.push(Op::Scale { c: v(0.0, -0.03, 0.08), k: v(1.5, 0.9, 0.7), r: v(0.03, 0.035, 0.05) });
        }
        2 => {
            names.push("long nose");
            o.push(Op::Push { c: v(0.0, -0.035, 0.08), r: v(0.02, 0.03, 0.03), off: v(0.0, -0.01, 0.014) });
        }
        _ => {}
    }
    // Cheeks and temples.
    match (r(40) * 4.0) as u32 {
        0 => {
            names.push("cheek ridges");
            pair(o, Op::Ridges { c: v(0.055, -0.03, 0.02), r: v(0.03, 0.03, 0.04), axis: v(0.2, 1.0, 0.0), freq: lerp(30.0, 45.0, r(41)), amt: 0.007 });
        }
        1 => {
            names.push("temple lobes");
            pair(o, Op::Swell { c: v(0.075, 0.03, -0.02), r: v(0.03, 0.04, 0.04), amt: lerp(0.012, 0.022, r(41)) });
        }
        2 => {
            names.push("hollow cheeks");
            pair(o, Op::Swell { c: v(0.05, -0.05, 0.03), r: v(0.03, 0.03, 0.03), amt: -0.01 });
        }
        _ => {}
    }
    // The jaw.
    match (r(50) * 4.0) as u32 {
        0 => {
            names.push("cleft chin");
            o.push(Op::Keel { width: 0.008, amt: -0.006, z0: 0.0, z1: 0.12, y0: -0.2 });
            o.push(Op::Push { c: v(0.0, -0.1, 0.03), r: v(0.04, 0.03, 0.04), off: v(0.0, -0.008, 0.006) });
        }
        1 => {
            names.push("heavy jaw");
            o.push(Op::Scale { c: v(0.0, -0.09, 0.03), k: v(1.2, 1.0, 1.08), r: v(0.12, 0.06, 0.12) });
        }
        2 => {
            names.push("narrow jaw");
            o.push(Op::Scale { c: v(0.0, -0.085, 0.04), k: v(0.7, 1.0, 1.0), r: v(0.1, 0.075, 0.14) });
        }
        _ => {}
    }
    // The eyes.
    let e = lerp(0.85, 1.6, r(60));
    if e > 1.3 {
        names.push("large eyes");
    }
    pair(o, Op::Scale { c: v(0.032, 0.0, 0.0), k: Vec3::splat(e), r: v(0.03, 0.03, 0.035) });
    if names.is_empty() {
        names.push("smooth");
    }
    names
}

/// Where the head sits on each race-kit body: the point between the eyes,
/// and the head's size against the elf male's.
fn frame(node: &str) -> Option<(Vec3, f32)> {
    Some(if node.starts_with("Elf_Male") {
        (v(0.0, 1.685, 0.063), 1.0)
    } else if node.starts_with("Elf_Female") {
        (v(0.0, 1.616, 0.01), 0.95)
    } else if node.starts_with("Orc_Male") {
        (v(0.0, 1.711, 0.064), 1.0)
    } else if node.starts_with("Orc_Female") {
        (v(0.0, 1.63, 0.014), 0.95)
    } else {
        return None;
    })
}

#[derive(Resource, Default)]
struct SculptCache(HashMap<(AssetId<Mesh>, Face, bool), Handle<Mesh>>);

/// Already sculpted (or not to be).
#[derive(Component)]
struct Sculpted;

#[allow(clippy::type_complexity)]
fn sculpt_bodies(
    mut commands: Commands,
    mut cache: ResMut<SculptCache>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut q: Query<(Entity, &mut Mesh3d, &SkinnedMesh, &ChildOf), Without<Sculpted>>,
    names: Query<&Name>,
    parents: Query<&ChildOf>,
    models: Query<&crate::rig::RigModel>,
    binds: Res<Assets<SkinnedMeshInverseBindposes>>,
) {
    for (e, mut mesh, skin, parent) in &mut q {
        let Ok(node) = names.get(parent.parent()) else { continue };
        let node = node.as_str();
        let eyes = node.ends_with("_Eyes");
        if !(crate::rig::is_race_body(node) || eyes) {
            continue;
        }
        let Some(rig) = parents.iter_ancestors(e).find_map(|a| models.get(a).ok()) else { continue };
        commands.entity(e).try_insert(Sculpted);
        // Beasts wear the race bodies as they come.
        let face = rig.morph.as_ref().map(|m| m.face).unwrap_or_default();
        if face == Face::None || rig.kit == crate::rig::Kit::Beast {
            continue;
        }
        let Some((origin, size)) = frame(node) else { continue };
        // (The sculpted mesh has no morph targets: neither may the entity.)
        commands.entity(e).try_remove::<bevy::mesh::morph::MeshMorphWeights>();
        let three = !eyes && rig.morph.as_ref().is_some_and(|m| m.fingers3);
        let key = (mesh.0.id(), face, three);
        if let Some(h) = cache.0.get(&key) {
            mesh.0 = h.clone();
            continue;
        }
        let Some(src) = meshes.get(&mesh.0) else { continue };
        let joints: Vec<&str> = skin.joints.iter().map(|j| names.get(*j).map(|n| n.as_str()).unwrap_or("")).collect();
        let head = joints.iter().position(|n| *n == "Head");
        let neck = joints.iter().position(|n| *n == "neck_01");
        let Some(head) = head else { continue };
        let Some(mut out) = sculpt_mesh(src, head, neck, origin, size, &face.ops(), if eyes { 0 } else { 2 }) else { continue };
        if three {
            let Some(ibp) = binds.get(&skin.inverse_bindposes) else { continue };
            let rest: Vec<Vec3> = ibp.iter().map(|m| m.inverse().w_axis.truncate()).collect();
            merge_fingers(&mut out, &joints, &rest);
        }
        let h = meshes.add(out);
        cache.0.insert(key, h.clone());
        mesh.0 = h;
    }
}

/// How much a vertex follows the head (half the neck, so the warp fades
/// down it).
fn head_weight(ji: [u16; 4], jw: [f32; 4], head: usize, neck: Option<usize>) -> f32 {
    let mut w = 0.0;
    for k in 0..4 {
        if ji[k] as usize == head {
            w += jw[k];
        } else if Some(ji[k] as usize) == neck {
            w += jw[k] * 0.5;
        }
    }
    w.clamp(0.0, 1.0)
}

fn sculpt_mesh(src: &Mesh, head: usize, neck: Option<usize>, origin: Vec3, size: f32, ops: &[Op], levels: u32) -> Option<Mesh> {
    let mut m = plain_copy(src)?;
    for _ in 0..levels {
        m = subdivide(&m, head, neck)?;
    }
    let Some(VertexAttributeValues::Uint16x4(ji)) = m.attribute(Mesh::ATTRIBUTE_JOINT_INDEX).cloned() else { return None };
    let Some(VertexAttributeValues::Float32x4(jw)) = m.attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT).cloned() else { return None };
    let Some(VertexAttributeValues::Float32x3(pos)) = m.attribute(Mesh::ATTRIBUTE_POSITION).cloned() else { return None };
    let nrm = match m.attribute(Mesh::ATTRIBUTE_NORMAL) {
        Some(VertexAttributeValues::Float32x3(n)) => Some(n.clone()),
        _ => None,
    };
    let mut new_pos = pos.clone();
    let mut new_nrm = nrm.clone();
    for i in 0..pos.len() {
        let w = head_weight(ji[i], jw[i], head, neck);
        if w <= 0.0 {
            continue;
        }
        let p = Vec3::from(pos[i]);
        let q = (p - origin) / size;
        let moved = |q: Vec3| q + (warp(ops, q) - q) * w;
        new_pos[i] = (origin + moved(q) * size).to_array();
        // Normals through the warp's Jacobian (inverse transpose).
        if let (Some(n), Some(out)) = (nrm.as_ref(), new_nrm.as_mut()) {
            let h = 0.002;
            let jx = (moved(q + Vec3::X * h) - moved(q - Vec3::X * h)) / (2.0 * h);
            let jy = (moved(q + Vec3::Y * h) - moved(q - Vec3::Y * h)) / (2.0 * h);
            let jz = (moved(q + Vec3::Z * h) - moved(q - Vec3::Z * h)) / (2.0 * h);
            let jac = Mat3::from_cols(jx, jy, jz);
            if jac.determinant().abs() > 1e-4 {
                let nn = (jac.inverse().transpose() * Vec3::from(n[i])).normalize_or_zero();
                if nn != Vec3::ZERO {
                    out[i] = nn.to_array();
                }
            }
        }
    }
    m.insert_attribute(Mesh::ATTRIBUTE_POSITION, new_pos);
    if let Some(n) = new_nrm {
        m.insert_attribute(Mesh::ATTRIBUTE_NORMAL, n);
    }
    if m.attribute(Mesh::ATTRIBUTE_TANGENT).is_some() {
        m.remove_attribute(Mesh::ATTRIBUTE_TANGENT);
        let _ = m.generate_tangents();
    }
    Some(m)
}

/// The mesh with the attributes we carry (no morph targets: the race kit's
/// one, "Size", is never used), as u32 triangle lists.
fn plain_copy(src: &Mesh) -> Option<Mesh> {
    let mut m = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
    for (attr, values) in src.attributes() {
        m.insert_attribute(attr.clone(), values.clone());
    }
    let idx: Vec<u32> = match src.indices()? {
        Indices::U16(i) => i.iter().map(|x| *x as u32).collect(),
        Indices::U32(i) => i.clone(),
    };
    m.insert_indices(Indices::U32(idx));
    Some(m)
}

/// Splits every triangle touching the head into four (edge midpoints shared,
/// so no cracks; the rest of the body is left alone). Edges between a split
/// and an unsplit triangle lie where the head weight is zero, so they never
/// move apart.
fn subdivide(m: &Mesh, head: usize, neck: Option<usize>) -> Option<Mesh> {
    let Some(VertexAttributeValues::Uint16x4(ji)) = m.attribute(Mesh::ATTRIBUTE_JOINT_INDEX) else { return None };
    let Some(VertexAttributeValues::Float32x4(jw)) = m.attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT) else { return None };
    let Some(Indices::U32(idx)) = m.indices() else { return None };
    let n = ji.len();
    let near: Vec<bool> = (0..n).map(|i| head_weight(ji[i], jw[i], head, neck) > 0.0).collect();
    let mut mids: HashMap<(u32, u32), u32> = HashMap::new();
    let mut new_pairs: Vec<(u32, u32)> = Vec::new();
    let mut out_idx = Vec::with_capacity(idx.len() * 2);
    for t in idx.chunks_exact(3) {
        let (a, b, c) = (t[0], t[1], t[2]);
        if !(near[a as usize] || near[b as usize] || near[c as usize]) {
            out_idx.extend_from_slice(t);
            continue;
        }
        let mut mid = |x: u32, y: u32| -> u32 {
            let k = (x.min(y), x.max(y));
            *mids.entry(k).or_insert_with(|| {
                new_pairs.push(k);
                (n + new_pairs.len() - 1) as u32
            })
        };
        let (ab, bc, ca) = (mid(a, b), mid(b, c), mid(c, a));
        out_idx.extend_from_slice(&[a, ab, ca, ab, b, bc, ca, bc, c, ab, bc, ca]);
    }
    let mut out = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
    for (attr, values) in m.attributes() {
        if attr.id == Mesh::ATTRIBUTE_JOINT_INDEX.id || attr.id == Mesh::ATTRIBUTE_JOINT_WEIGHT.id || attr.id == Mesh::ATTRIBUTE_TANGENT.id {
            continue;
        }
        let grown = match values {
            VertexAttributeValues::Float32x2(v) => VertexAttributeValues::Float32x2(extend(v, &new_pairs, |a, b| [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5])),
            VertexAttributeValues::Float32x3(v) => {
                let normal = attr.id == Mesh::ATTRIBUTE_NORMAL.id;
                VertexAttributeValues::Float32x3(extend(v, &new_pairs, |a, b| {
                    let s = (Vec3::from(a) + Vec3::from(b)) * 0.5;
                    if normal { s.normalize_or(Vec3::from(a)).to_array() } else { s.to_array() }
                }))
            }
            VertexAttributeValues::Float32x4(v) => VertexAttributeValues::Float32x4(extend(v, &new_pairs, |a, b| (Vec4::from(a) * 0.5 + Vec4::from(b) * 0.5).to_array())),
            // Anything else we can't blend: drop the mesh's sculpt.
            _ => return None,
        };
        out.insert_attribute(attr.clone(), grown);
    }
    // Skin weights: the two ends' joints pooled, the four heaviest kept.
    let mut oj = ji.clone();
    let mut ow = jw.clone();
    for &(a, b) in &new_pairs {
        let mut pool: Vec<(u16, f32)> = Vec::with_capacity(8);
        for i in [a as usize, b as usize] {
            for k in 0..4 {
                let (j, w) = (ji[i][k], jw[i][k] * 0.5);
                if w <= 0.0 {
                    continue;
                }
                match pool.iter_mut().find(|p| p.0 == j) {
                    Some(p) => p.1 += w,
                    None => pool.push((j, w)),
                }
            }
        }
        pool.sort_by(|x, y| y.1.total_cmp(&x.1));
        pool.truncate(4);
        let sum: f32 = pool.iter().map(|p| p.1).sum::<f32>().max(1e-6);
        let mut j4 = [0u16; 4];
        let mut w4 = [0f32; 4];
        for (k, p) in pool.iter().enumerate() {
            j4[k] = p.0;
            w4[k] = p.1 / sum;
        }
        oj.push(j4);
        ow.push(w4);
    }
    out.insert_attribute(Mesh::ATTRIBUTE_JOINT_INDEX, VertexAttributeValues::Uint16x4(oj));
    out.insert_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT, ow);
    out.insert_indices(Indices::U32(out_idx));
    if m.attribute(Mesh::ATTRIBUTE_TANGENT).is_some() {
        // (Regenerated after the warp.)
        out.insert_attribute(Mesh::ATTRIBUTE_TANGENT, vec![[1.0f32, 0.0, 0.0, 1.0]; out.count_vertices()]);
    }
    Some(out)
}

fn extend<T: Copy>(v: &[T], pairs: &[(u32, u32)], f: impl Fn(T, T) -> T) -> Vec<T> {
    let mut out = v.to_vec();
    out.extend(pairs.iter().map(|&(a, b)| f(v[a as usize], v[b as usize])));
    out
}

/// Three digits to a hand (two big fingers and a thumb): the ring and
/// little fingers folded into the middle one, their vertices moved onto it
/// and given to its bones.
fn merge_fingers(m: &mut Mesh, joints: &[&str], rest: &[Vec3]) {
    let mut map: HashMap<usize, usize> = HashMap::new();
    for (i, n) in joints.iter().enumerate() {
        if let Some(tail) = n.strip_prefix("ring_").or_else(|| n.strip_prefix("pinky_")) {
            if let Some(j) = joints.iter().position(|x| *x == format!("middle_{tail}")) {
                map.insert(i, j);
            }
        }
    }
    if map.is_empty() {
        return;
    }
    let (Some(VertexAttributeValues::Uint16x4(ji)), Some(VertexAttributeValues::Float32x4(jw)), Some(VertexAttributeValues::Float32x3(pos))) =
        (m.attribute(Mesh::ATTRIBUTE_JOINT_INDEX).cloned(), m.attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT).cloned(), m.attribute(Mesh::ATTRIBUTE_POSITION).cloned())
    else {
        return;
    };
    let (mut oj, mut ow, mut op) = (ji.clone(), jw.clone(), pos.clone());
    for v in 0..ji.len() {
        let mut shift = Vec3::ZERO;
        let mut touched = false;
        for k in 0..4 {
            if let Some(&to) = map.get(&(ji[v][k] as usize)) {
                let from = ji[v][k] as usize;
                if let (Some(a), Some(b)) = (rest.get(from), rest.get(to)) {
                    shift += (*b - *a) * jw[v][k];
                }
                oj[v][k] = to as u16;
                touched = true;
            }
        }
        if !touched {
            continue;
        }
        // (Pool weights now naming the same bone twice.)
        for a in 0..4 {
            for b in (a + 1)..4 {
                if oj[v][a] == oj[v][b] && ow[v][b] > 0.0 {
                    ow[v][a] += ow[v][b];
                    ow[v][b] = 0.0;
                }
            }
        }
        op[v] = (Vec3::from(pos[v]) + shift).to_array();
    }
    m.insert_attribute(Mesh::ATTRIBUTE_JOINT_INDEX, VertexAttributeValues::Uint16x4(oj));
    m.insert_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT, ow);
    m.insert_attribute(Mesh::ATTRIBUTE_POSITION, op);
}
