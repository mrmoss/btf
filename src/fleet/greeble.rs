//! Greebles: the small built detail a model-maker glues all over a hull
//! (equipment boxes, pipe runs and their brackets, vents and grilles,
//! tanks, hatches, heat-sink fins, antennae), so a hull reads as machinery
//! at every distance. Each race has its own kit of parts:
//!
//! - Concord and Oruun: working hardware, boxes and pipework everywhere.
//! - Vorr: armour slabs bolted on, exhaust stacks, little else.
//! - Tessari: sparse and smooth: flush sensor blisters, fine gold trim.
//! - Ixil: no machinery at all: overlapping scutes and spiracle slits.
//! - Ancients: carved relief: blocks standing proud of the stone.
//!
//! Everything sits on the skin (on a faceted hull, on the facet itself, so
//! nothing floats), keeps off windows and away from the docking collars
//! (ships dock alongside there), and is batched with the rest of the hull.

use bevy::prelude::*;
use std::f32::consts::TAU;

use super::{deco::Ext, hull::Volume, kit::Race};
use crate::textures::hash3;

/// A point on the drawn skin of `v` at `z`, `u` (0..1) of the way round
/// from starboard, and the skin's outward normal there.
pub fn skin_point(v: &Volume, z: f32, u: f32) -> Option<(Vec3, Vec3)> {
    let s = v.at(z)?;
    if v.sides > 12 {
        return Some(v.surface(z, u * TAU));
    }
    // A faceted hull: on the flat between two corners.
    let e = 2.0 / v.n;
    let phase = std::f32::consts::PI / v.sides as f32;
    let corner = |i: usize| {
        let t = i as f32 / v.sides as f32 * TAU + phase;
        let (sn, c) = t.sin_cos();
        Vec2::new(v.cx + s.rx * c.signum() * c.abs().powf(e), s.cy + s.ry * sn.signum() * sn.abs().powf(e))
    };
    let f = u * v.sides as f32;
    let i = f.floor() as usize % v.sides;
    let along = 0.15 + 0.7 * f.fract();
    let (a, b) = (corner(i), corner(i + 1));
    let p = a.lerp(b, along);
    let d = (b - a).normalize_or(Vec2::Y);
    let mut n = Vec2::new(d.y, -d.x);
    if n.dot(p - Vec2::new(v.cx, s.cy)) < 0.0 {
        n = -n;
    }
    Some((Vec3::new(p.x, p.y, z), Vec3::new(n.x, n.y, 0.0)))
}

/// A frame on the skin: X across, Y out, Z along the hull.
fn frame(n: Vec3) -> Quat {
    let t = (Vec3::Z - n * n.z).normalize_or(Vec3::Z);
    Quat::from_mat3(&Mat3::from_cols(n.cross(t), n, t))
}

/// Dresses every hull body of the ship being decorated.
pub fn dress(x: &mut Ext) {
    let race = x.kit.race;
    // Square metres of hull per part.
    let per = match race {
        Race::Human => 9.0,
        Race::Oruun => 8.0,
        Race::Vorr => 20.0,
        Race::Tessari => 40.0,
        Race::Ixil => 40.0,
        Race::Ancient => 34.0,
        Race::Silent => 60.0,
    };
    let vols = x.hull.vols.clone();
    let biggest = vols.iter().flat_map(|v| v.keys.iter().map(|k| k.rx.max(k.ry))).fold(0.0f32, f32::max);
    // Parts scale with the ship (a fighter's are small), within reason.
    let scale = (biggest / 9.0).clamp(0.3, 1.4);
    let mut budget = 1400usize;
    for (vi, v) in vols.iter().enumerate() {
        let (z0, z1) = v.z_range();
        let len = z1 - z0;
        let girth = v.keys.iter().map(|k| (k.rx + k.ry) * std::f32::consts::PI).fold(0.0f32, f32::max);
        if len < 3.0 || girth < 4.0 {
            continue;
        }
        let count = ((len * girth * 0.75) / per / scale.max(0.6)).min(budget as f32) as usize;
        budget = budget.saturating_sub(count);
        for i in 0..count {
            let h = |k: i32| hash3(i as i32, vi as i32, k, x.seed);
            // Clear of the very ends (where the hull pinches in).
            let z = z0 + len * (0.06 + 0.88 * h(1));
            let u = h(2);
            let Some((p, n)) = skin_point(v, z, u) else { continue };
            // Not inside another body (at a join), not on a window, not
            // where a docked ship would lie.
            if vols.iter().enumerate().any(|(j, w)| j != vi && (p.x - w.cx).abs() < w.half_width(p.z, p.y) - 0.1) {
                continue;
            }
            if x.windows.iter().any(|(c, _, hs)| c.distance(p) < hs.max_element() + 1.2 * scale) {
                continue;
            }
            let near_lock = x.locks.iter().any(|(_, face, out)| {
                let side = p.x * out.x > 0.0 && n.x * out.x > 0.2;
                side && (p.z - face.z).abs() < 30.0 && (p.y - face.y).abs() < 14.0
            });
            let s = scale * (0.6 + 0.8 * h(3));
            // Beside a collar, only flat things (docked hulls lie there).
            let low = near_lock;
            part(x, race, p - n * 0.06, n, s, low, h(4), h(5), h(6));
        }
    }
}

/// One part, by race; `a`, `b`, `c` are its random numbers.
#[allow(clippy::too_many_arguments)]
fn part(x: &mut Ext, race: Race, p: Vec3, n: Vec3, s: f32, low: bool, a: f32, b: f32, c: f32) {
    let rot = frame(n);
    let at = |off: Vec3| p + rot * off;
    let k = x.kit;
    let (hull, dark, metal, accent) = (k.hull.clone(), k.hull_dark.clone(), k.metal.clone(), k.accent.clone());
    let _ = &accent;
    let boxy = |x: &mut Ext, off: Vec3, size: Vec3, m: &Handle<StandardMaterial>| {
        x.add(Cuboid::from_size(size), m, Transform::from_translation(at(off)).with_rotation(rot));
    };
    // A pipe along the hull: `r` thick, `l` long, `lift` off the skin.
    let pipe = |x: &mut Ext, off: Vec3, r: f32, l: f32, m: &Handle<StandardMaterial>| {
        x.add(Cylinder::new(r, l).mesh().resolution(8).build(), m, Transform::from_translation(at(off)).with_rotation(rot * Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)));
    };
    match race {
        Race::Human | Race::Oruun => {
            let pick = if low { (a * 3.0) as u32 } else { (a * 9.0) as u32 };
            match pick {
                // Flat: a plate, a hatch, a grille.
                0 => boxy(x, Vec3::Y * 0.08 * s, Vec3::new(1.4 + 2.0 * b, 0.16, 1.6 + 3.0 * c) * s, if b > 0.5 { &dark } else { &hull }),
                1 => {
                    x.add(Cylinder::new(0.55 * s, 0.12 * s).mesh().resolution(12).build(), &dark, Transform::from_translation(at(Vec3::Y * 0.06 * s)).with_rotation(rot));
                    boxy(x, Vec3::new(0.0, 0.14, 0.25) * s, Vec3::new(0.35, 0.08, 0.08) * s, &metal);
                }
                2 => {
                    boxy(x, Vec3::Y * 0.1 * s, Vec3::new(1.3, 0.2, 1.8) * s, &dark);
                    for j in 0..5 {
                        boxy(x, Vec3::new(0.0, 0.22, -0.7 + j as f32 * 0.35) * s, Vec3::new(1.1, 0.06, 0.12) * s, &metal);
                    }
                }
                // An equipment box, stacked.
                3 | 4 => {
                    let (w, l) = (0.9 + 1.4 * b, 1.2 + 2.2 * c);
                    boxy(x, Vec3::Y * 0.3 * s, Vec3::new(w, 0.6, l) * s, &hull);
                    boxy(x, Vec3::new(0.1, 0.72, -0.1) * s, Vec3::new(w * 0.55, 0.3, l * 0.5) * s, &dark);
                    if c > 0.6 {
                        boxy(x, Vec3::new(-w * 0.3, 0.95, l * 0.2) * s, Vec3::new(0.3, 0.18, 0.4) * s, &accent);
                    }
                }
                // A pipe run, on brackets.
                5 => {
                    let l = 5.0 + 10.0 * b;
                    let r = 0.14 + 0.16 * c;
                    for o in if c > 0.5 { vec![-0.35f32, 0.0, 0.35] } else { vec![0.0] } {
                        pipe(x, Vec3::new(o * s, (r + 0.18) * s, 0.0), r * s * if o == 0.0 { 1.0 } else { 0.6 }, l * s, &metal);
                    }
                    let mut zz = -l * 0.5 + 0.6;
                    while zz < l * 0.5 - 0.3 {
                        boxy(x, Vec3::new(0.0, 0.15, zz) * s, Vec3::new(1.0, 0.3, 0.18) * s, &dark);
                        zz += 2.2;
                    }
                }
                // A tank on cradles.
                6 => {
                    let r = 0.5 + 0.4 * b;
                    let l = 1.8 + 2.5 * c;
                    x.add(Capsule3d::new(r * s, l * s).mesh().build(), &hull, Transform::from_translation(at(Vec3::Y * (r + 0.2) * s)).with_rotation(rot * Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)));
                    for o in [-0.35f32, 0.35] {
                        boxy(x, Vec3::new(0.0, 0.25, o * l) * s, Vec3::new(r * 1.6, 0.5, 0.25) * s, &dark);
                    }
                }
                // Heat-sink fins.
                7 => {
                    boxy(x, Vec3::Y * 0.08 * s, Vec3::new(1.6, 0.16, 2.0) * s, &dark);
                    for j in 0..7 {
                        boxy(x, Vec3::new(-0.6 + j as f32 * 0.2, 0.45, 0.0) * s, Vec3::new(0.05, 0.7, 1.8) * s, &metal);
                    }
                }
                // An antenna (on top only).
                _ => {
                    if n.y > 0.3 {
                        let h = 1.6 + 2.4 * b;
                        boxy(x, Vec3::Y * 0.15 * s, Vec3::new(0.6, 0.3, 0.6) * s, &dark);
                        x.add(Cylinder::new(0.05 * s, h * s).mesh().resolution(6).build(), &metal, Transform::from_translation(at(Vec3::Y * (0.3 + h * 0.5) * s)).with_rotation(rot));
                        boxy(x, Vec3::Y * (0.3 + h * 0.8) * s, Vec3::new(0.9, 0.05, 0.05) * s, &metal);
                    } else {
                        boxy(x, Vec3::Y * 0.2 * s, Vec3::new(1.0, 0.4, 1.4) * s, &hull);
                    }
                }
            }
        }
        Race::Vorr => {
            // Bolted-on armour slabs, their bolts, and exhaust stacks.
            if a < 0.7 || low {
                let (w, l, t) = (2.0 + 3.0 * b, 2.5 + 4.0 * c, 0.3 + 0.3 * b);
                boxy(x, Vec3::Y * t * 0.5 * s, Vec3::new(w, t, l) * s, if c > 0.85 { &dark } else { &hull });
                for (sx, sz) in [(-1.0f32, -1.0f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                    x.add(Cylinder::new(0.12 * s, 0.14 * s).mesh().resolution(6).build(), &metal, Transform::from_translation(at(Vec3::new(sx * (w * 0.5 - 0.3), t + 0.05, sz * (l * 0.5 - 0.3)) * s)).with_rotation(rot));
                }
            } else {
                let h = 1.0 + 1.5 * b;
                x.add(Cylinder::new(0.4 * s, h * s).mesh().resolution(8).build(), &dark, Transform::from_translation(at(Vec3::Y * h * 0.5 * s)).with_rotation(rot));
                x.add(Torus::new(0.36 * s, 0.48 * s), &accent, Transform::from_translation(at(Vec3::Y * h * s)).with_rotation(rot));
            }
        }
        Race::Tessari => {
            if a < 0.5 {
                // A sensor blister, half sunk in the skin.
                x.add(Sphere::new(0.6 * s).mesh().uv(16, 10), &hull, Transform::from_translation(at(Vec3::ZERO)).with_rotation(rot).with_scale(Vec3::new(1.0, 0.45, 1.8 + b)));
            } else if a < 0.85 {
                // Fine gold trim along the hull.
                boxy(x, Vec3::Y * 0.04 * s, Vec3::new(0.08, 0.08, 4.0 + 6.0 * b) * s, &accent);
            } else {
                // A flush emitter disc in a gold ring.
                x.add(Torus::new(0.4 * s, 0.52 * s), &accent, Transform::from_translation(at(Vec3::Y * 0.03 * s)).with_rotation(rot));
                x.add(Cylinder::new(0.4 * s, 0.06 * s).mesh().resolution(16).build(), &dark, Transform::from_translation(at(Vec3::Y * 0.02 * s)).with_rotation(rot));
            }
        }
        Race::Ixil => {
            if a < 0.45 {
                // A scute: a long, low, overlapping plate, barely proud.
                x.add(Sphere::new(1.0).mesh().uv(12, 8), &dark, Transform::from_translation(at(Vec3::ZERO)).with_rotation(rot).with_scale(Vec3::new(0.7 + 0.5 * b, 0.08, 2.5 + 2.5 * c) * s));
            } else {
                // A spiracle: a dark slit with a lip.
                boxy(x, Vec3::Y * 0.04 * s, Vec3::new(0.18, 0.1, 1.2 + c) * s, &dark);
                x.add(Sphere::new(1.0).mesh().uv(12, 8), &hull, Transform::from_translation(at(Vec3::new(0.25, 0.0, 0.0) * s)).with_rotation(rot).with_scale(Vec3::new(0.25, 0.16, 0.9 + 0.5 * c) * s));
            }
        }
        Race::Silent => {
            // A flush plate of the dark armour, barely proud of the skin:
            // the only thing on them that isn't a band or the eye.
            boxy(x, Vec3::Y * 0.03 * s, Vec3::new(1.4 + 2.0 * b, 0.06, 1.4 + 2.0 * c) * s, &dark);
        }
        Race::Ancient => {
            // Relief: a block standing proud of the stone.
            let (w, l, t) = (1.6 + 2.5 * b, 2.0 + 4.0 * c, 0.2 + 0.15 * a);
            boxy(x, Vec3::Y * t * 0.5 * s, Vec3::new(w, t, l) * s, &hull);

        }
    }
}
