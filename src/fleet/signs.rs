//! Signs by the doors of a ship's rooms: a lit plate with a picture of
//! what's through there (the helm, stairs, a lift, the airlock, bunks, the
//! mess, the medbay...), so you can find your way about without a plan.
//!
//! The pictures are drawn here, once, into one sheet (`atlas`); every sign
//! is a small quad showing its tile of it.

use bevy::prelude::*;

use super::plan::{Env, Kind};
use crate::ship::Builder;

/// Tiles across (and down) the sheet, and each tile's size in pixels.
const TILES: u32 = 5;
/// The tile with the way-ahead arrow (on the signs that hang in corridors).
const AHEAD: u32 = 16;
const TILE: u32 = 128;

/// Which picture a room gets (None: no sign).
pub(crate) fn icon_of(kind: Kind) -> Option<u32> {
    use Kind::*;
    Some(match kind {
        Cockpit | Bridge | Throne => 0,
        Stairs | StairsTop => 1,
        Lift => 2,
        Airlock => 3,
        Quarters | Cabin | Barracks | Cocoons => 4,
        Mess | Galley | Lounge => 5,
        Medbay => 6,
        Engineering | Machine => 7,
        Cargo | Hold | Storage | Vault => 8,
        Armory | Gunnery => 9,
        Lab | Hatchery => 10,
        Garden | Park => 11,
        Brig => 12,
        Hangar | FlightDeck => 13,
        Shrine => 14,
        Ops => 15,
        _ => return None,
    })
}

/// The sheet of pictures: pale on a dark plate, an amber rim (the medbay's
/// cross red, the helm's mark gold).
pub(crate) fn atlas() -> Image {
    let size = TILES * TILE;
    let mut px = vec![[0u8; 4]; (size * size) as usize];
    for icon in 0..TILES * TILES {
        let (tx, ty) = (icon % TILES, icon / TILES);
        for y in 0..TILE {
            for x in 0..TILE {
                // 3x3 samples a pixel, for smooth edges.
                let mut acc = Vec3::ZERO;
                for sy in 0..3 {
                    for sx in 0..3 {
                        let u = (x as f32 + (sx as f32 + 0.5) / 3.0) / TILE as f32;
                        let v = (y as f32 + (sy as f32 + 0.5) / 3.0) / TILE as f32;
                        acc += shade(icon, u, v);
                    }
                }
                let c = acc / 9.0;
                let i = ((ty * TILE + y) * size + tx * TILE + x) as usize;
                px[i] = [(c.x * 255.0) as u8, (c.y * 255.0) as u8, (c.z * 255.0) as u8, 255];
            }
        }
    }
    // (Debug: BTF_SIGNSHEET=<file.ppm> writes the sheet out.)
    if let Ok(f) = std::env::var("BTF_SIGNSHEET") {
        let mut out = format!("P6 {size} {size} 255\n").into_bytes();
        for p in &px {
            out.extend_from_slice(&p[..3]);
        }
        let _ = std::fs::write(f, out);
    }
    Image::new(
        bevy::render::render_resource::Extent3d { width: size, height: size, depth_or_array_layers: 1 },
        bevy::render::render_resource::TextureDimension::D2,
        px.concat(),
        bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb,
        bevy::asset::RenderAssetUsages::RENDER_WORLD,
    )
}

// (Shapes, in a tile's own 0..1 space, v down.)
fn rect(u: f32, v: f32, x0: f32, y0: f32, x1: f32, y1: f32) -> bool {
    u >= x0 && u <= x1 && v >= y0 && v <= y1
}
fn disc(u: f32, v: f32, cx: f32, cy: f32, r: f32) -> bool {
    Vec2::new(u - cx, v - cy).length() <= r
}
fn ring(u: f32, v: f32, cx: f32, cy: f32, r: f32, w: f32) -> bool {
    (Vec2::new(u - cx, v - cy).length() - r).abs() <= w * 0.5
}
fn seg(u: f32, v: f32, a: Vec2, b: Vec2, w: f32) -> bool {
    let p = Vec2::new(u, v);
    let t = ((p - a).dot(b - a) / (b - a).length_squared()).clamp(0.0, 1.0);
    p.distance(a + (b - a) * t) <= w * 0.5
}
fn tri(u: f32, v: f32, a: Vec2, b: Vec2, c: Vec2) -> bool {
    let p = Vec2::new(u, v);
    let s = |p1: Vec2, p2: Vec2| (p.x - p2.x) * (p1.y - p2.y) - (p1.x - p2.x) * (p.y - p2.y);
    let (d1, d2, d3) = (s(a, b), s(b, c), s(c, a));
    !((d1 < 0.0 || d2 < 0.0 || d3 < 0.0) && (d1 > 0.0 || d2 > 0.0 || d3 > 0.0))
}

/// One sample of a picture: its colour (linear-ish 0..1).
fn shade(icon: u32, u: f32, v: f32) -> Vec3 {
    let plate = Vec3::new(0.07, 0.08, 0.1);
    let rim = Vec3::new(1.0, 0.62, 0.2);
    let ink = Vec3::new(0.93, 0.93, 0.88);
    // The plate's rim.
    if !rect(u, v, 0.06, 0.06, 0.94, 0.94) {
        return if rect(u, v, 0.02, 0.02, 0.98, 0.98) { rim } else { plate };
    }
    let p = |x: f32, y: f32| Vec2::new(x, y);
    let on = match icon {
        // Ahead: a broad arrow pointing up (gold).
        AHEAD => {
            return if seg(u, v, p(0.5, 0.78), p(0.5, 0.4), 0.075) || tri(u, v, p(0.5, 0.16), p(0.24, 0.46), p(0.76, 0.46)) { Vec3::new(1.0, 0.8, 0.3) } else { plate };
        }
        // The helm: a ship's arrowhead in a ring.
        0 => {
            if tri(u, v, p(0.5, 0.24), p(0.32, 0.72), p(0.68, 0.72)) && !tri(u, v, p(0.5, 0.58), p(0.4, 0.73), p(0.6, 0.73)) {
                return Vec3::new(1.0, 0.85, 0.3);
            }
            ring(u, v, 0.5, 0.5, 0.34, 0.05)
        }
        // Stairs: steps, and an arrow up them.
        1 => {
            let steps = (0..4).any(|k| {
                let x0 = 0.18 + k as f32 * 0.16;
                let y0 = 0.74 - k as f32 * 0.14;
                rect(u, v, x0, y0, x0 + 0.17, y0 + 0.05) || rect(u, v, x0 + 0.13, y0 - 0.14, x0 + 0.17, y0 + 0.05)
            });
            steps || seg(u, v, p(0.24, 0.5), p(0.52, 0.24), 0.05) || tri(u, v, p(0.58, 0.18), p(0.44, 0.22), p(0.55, 0.33))
        }
        // A lift: a car with arrows up and down.
        2 => {
            let car = rect(u, v, 0.26, 0.2, 0.74, 0.8) && !rect(u, v, 0.31, 0.25, 0.69, 0.75);
            car || tri(u, v, p(0.5, 0.3), p(0.39, 0.45), p(0.61, 0.45)) || tri(u, v, p(0.5, 0.7), p(0.39, 0.55), p(0.61, 0.55))
        }
        // The airlock: a hatch, and an arrow out through it.
        3 => {
            let door = rect(u, v, 0.2, 0.2, 0.56, 0.8) && !rect(u, v, 0.25, 0.25, 0.51, 0.75);
            if seg(u, v, p(0.38, 0.5), p(0.72, 0.5), 0.06) || tri(u, v, p(0.84, 0.5), p(0.7, 0.4), p(0.7, 0.6)) {
                return Vec3::new(1.0, 0.35, 0.25);
            }
            door
        }
        // Quarters: a bunk, a pillow, someone asleep.
        4 => rect(u, v, 0.16, 0.56, 0.84, 0.64) || rect(u, v, 0.16, 0.4, 0.21, 0.76) || rect(u, v, 0.79, 0.5, 0.84, 0.76) || disc(u, v, 0.32, 0.47, 0.07) || rect(u, v, 0.42, 0.45, 0.78, 0.56),
        // The mess: a plate between a fork and a knife.
        5 => {
            let plate = ring(u, v, 0.5, 0.5, 0.2, 0.035) || ring(u, v, 0.5, 0.5, 0.11, 0.02);
            let fork = rect(u, v, 0.175, 0.44, 0.215, 0.8)
                || rect(u, v, 0.145, 0.38, 0.245, 0.45)
                || (0..3).any(|k| rect(u, v, 0.145 + k as f32 * 0.04, 0.2, 0.165 + k as f32 * 0.04, 0.4));
            let knife = rect(u, v, 0.785, 0.5, 0.825, 0.8) || (rect(u, v, 0.775, 0.26, 0.835, 0.52) && (u < 0.805 || disc(u, v, 0.775, 0.3, 0.06) || v > 0.3));
            plate || fork || knife
        }
        // The medbay: a red cross on white.
        6 => {
            if rect(u, v, 0.42, 0.2, 0.58, 0.8) || rect(u, v, 0.2, 0.42, 0.8, 0.58) {
                return Vec3::new(0.9, 0.12, 0.1);
            }
            return if rect(u, v, 0.1, 0.1, 0.9, 0.9) { ink } else { plate };
        }
        // Engineering: a cog.
        7 => {
            let d = Vec2::new(u - 0.5, v - 0.5);
            let a = d.y.atan2(d.x);
            let r = d.length();
            let tooth = (a * 8.0 / std::f32::consts::TAU * 2.0).rem_euclid(2.0) < 1.0;
            (r < 0.24 || (r < 0.32 && tooth)) && r > 0.1
        }
        // Cargo: a crate.
        8 => (rect(u, v, 0.22, 0.22, 0.78, 0.78) && !rect(u, v, 0.27, 0.27, 0.73, 0.73)) || (rect(u, v, 0.22, 0.22, 0.78, 0.78) && (seg(u, v, p(0.25, 0.25), p(0.75, 0.75), 0.05) || seg(u, v, p(0.75, 0.25), p(0.25, 0.75), 0.05))),
        // The armory: a gunsight.
        9 => ring(u, v, 0.5, 0.5, 0.24, 0.05) || rect(u, v, 0.48, 0.16, 0.52, 0.38) || rect(u, v, 0.48, 0.62, 0.52, 0.84) || rect(u, v, 0.16, 0.48, 0.38, 0.52) || rect(u, v, 0.62, 0.48, 0.84, 0.52) || disc(u, v, 0.5, 0.5, 0.035),
        // A lab: a flask.
        10 => {
            let neck = rect(u, v, 0.44, 0.2, 0.56, 0.42);
            let body = tri(u, v, p(0.44, 0.4), p(0.24, 0.8), p(0.76, 0.8)) || tri(u, v, p(0.56, 0.4), p(0.44, 0.4), p(0.76, 0.8));
            if body && v > 0.6 {
                return Vec3::new(0.4, 0.95, 0.6);
            }
            neck || body && !(tri(u, v, p(0.47, 0.45), p(0.3, 0.76), p(0.7, 0.76)) || tri(u, v, p(0.53, 0.45), p(0.47, 0.45), p(0.7, 0.76))) || rect(u, v, 0.4, 0.18, 0.6, 0.22)
        }
        // A garden: a tree.
        11 => {
            if disc(u, v, 0.5, 0.4, 0.2) || disc(u, v, 0.37, 0.5, 0.13) || disc(u, v, 0.63, 0.5, 0.13) {
                return Vec3::new(0.45, 0.9, 0.45);
            }
            rect(u, v, 0.46, 0.5, 0.54, 0.8) || rect(u, v, 0.3, 0.78, 0.7, 0.82)
        }
        // The brig: bars.
        12 => rect(u, v, 0.2, 0.2, 0.8, 0.25) || rect(u, v, 0.2, 0.75, 0.8, 0.8) || (0..4).any(|k| rect(u, v, 0.26 + k as f32 * 0.15, 0.2, 0.3 + k as f32 * 0.15, 0.8)),
        // The hangar: a small craft over the deck.
        13 => tri(u, v, p(0.5, 0.2), p(0.22, 0.62), p(0.78, 0.62)) && !tri(u, v, p(0.5, 0.5), p(0.36, 0.63), p(0.64, 0.63)) || rect(u, v, 0.16, 0.74, 0.84, 0.79),
        // A shrine: a star.
        14 => {
            let d = Vec2::new(u - 0.5, v - 0.52);
            let a = d.y.atan2(d.x) + std::f32::consts::FRAC_PI_2;
            let k = (a * 5.0 / std::f32::consts::TAU).rem_euclid(1.0);
            let edge = 0.14 + 0.18 * (1.0 - (k - 0.5).abs() * 2.0).powf(1.6);
            d.length() < edge
        }
        // Ops: a screen on a stand.
        15 => (rect(u, v, 0.18, 0.24, 0.82, 0.66) && !rect(u, v, 0.23, 0.29, 0.77, 0.61)) || rect(u, v, 0.46, 0.66, 0.54, 0.76) || rect(u, v, 0.34, 0.76, 0.66, 0.8) || seg(u, v, p(0.3, 0.52), p(0.42, 0.4), 0.035) || seg(u, v, p(0.42, 0.4), p(0.52, 0.48), 0.035) || seg(u, v, p(0.52, 0.48), p(0.7, 0.34), 0.035),
        _ => return plate,
    };
    if on {
        ink
    } else {
        plate
    }
}

/// A sign for `kind` on the wall whose middle is at `at` (deck-local), on
/// the face toward `out`.
pub(crate) fn sign(b: &mut Builder, env: &Env, kind: Kind, at: Vec3, out: Vec3) {
    // (Walls are 0.2 m through: out to the face of this one.)
    let at = at + out.normalize() * 0.1;
    let Some(icon) = icon_of(kind) else { return };
    // (BTF_SIGNLOG=<ship>: where that ship's signs went.)
    if std::env::var("BTF_SIGNLOG").is_ok_and(|n| env.spec.name.contains(n.as_str())) {
        eprintln!("SIGN {} {kind:?} at {at:.1?} facing {out:.0?}", env.spec.name);
    }
    // (The Ancients build to their own size.)
    let s = if env.kit.race == super::kit::Race::Ancient { 1.1 } else { 0.42 };
    // (Turned about the upright only, so a sign facing aft isn't upside down.)
    let rot = Quat::from_rotation_y(out.x.atan2(out.z));
    b.mesh(tile(icon, s), &env.fa.signs, Transform::from_translation(at + out * 0.035).with_rotation(rot));
    // Its backing plate.
    b.mesh(Cuboid::new(s + 0.04, s + 0.04, 0.03), &env.kit.style.trim, Transform::from_translation(at + out * 0.015).with_rotation(rot));
}

/// A square of side `s` showing tile `icon` of the sheet.
fn tile(icon: u32, s: f32) -> Mesh {
    let (tx, ty) = ((icon % TILES) as f32, (icon / TILES) as f32);
    let mut quad: Mesh = Rectangle::new(s, s).into();
    if let Some(bevy::mesh::VertexAttributeValues::Float32x2(uv)) = quad.attribute_mut(Mesh::ATTRIBUTE_UV_0) {
        for t in uv.iter_mut() {
            t[0] = (tx + t[0]) / TILES as f32;
            t[1] = (ty + t[1]) / TILES as f32;
        }
    }
    quad
}

/// Where the places worth finding are, ship-wide: (level, picture, z of
/// the room's middle). The helm, the medbay and the airlocks; and (picture
/// `WAY`) the stairs and lifts, the way between levels.
const WAY: u32 = u32::MAX;
fn places(env: &Env) -> Vec<(usize, u32, f32)> {
    use Kind::*;
    let mut out = Vec::new();
    let mut add = |li: usize, rm: &super::plan::Room, z: f32| {
        match rm.kind {
            Cockpit | Bridge | Throne => out.push((li, 0, z)),
            Medbay => out.push((li, 6, z)),
            Stairs | StairsTop | Lift => out.push((li, WAY, z)),
            _ => {}
        }
        if rm.kind == Airlock || rm.lock != 0 {
            out.push((li, 3, z));
        }
    };
    for (li, lv) in env.spec.levels.iter().enumerate() {
        let mut z = lv.z0;
        for (len, seg) in &lv.segs {
            let (za, zb) = (z, z + len);
            z = zb;
            match seg {
                super::plan::Seg::Spine(port, stbd) => {
                    // (Laid out as `plan::spine` lays them.)
                    for rooms in [port, stbd] {
                        let mut v = za;
                        for (i, rm) in rooms.iter().enumerate() {
                            let z0 = v;
                            let z1 = if i == rooms.len() - 1 { zb } else { (v + rm.len).min(zb) };
                            v = z1;
                            if z1 - z0 >= 1.8 {
                                add(li, rm, (z0 + z1) * 0.5);
                            }
                        }
                    }
                }
                super::plan::Seg::Hall(rm) => add(li, rm, (za + zb) * 0.5),
                _ => {}
            }
        }
    }
    out
}

/// A sign hung from the ceiling across the corridor of level `li` at `z`
/// (level-local): on each face, a gold arrow (straight on) and the pictures
/// of what's ahead that way: the helm, the medbay, an airlock. Something
/// on another level is reached by this level's stairs (or lift), so it's
/// shown the way they are.
pub(crate) fn guide_post(b: &mut Builder, env: &Env, li: usize, z: f32) {
    let lv = &env.spec.levels[li];
    let all = places(env);
    // Each face: what's that way (toward the bow first, then astern).
    let mut faces: [Vec<u32>; 2] = [Vec::new(), Vec::new()];
    for icon in [0u32, 6, 3] {
        let near = |l: usize, k: u32| all.iter().filter(|p| p.0 == l && p.1 == k).map(|p| p.2).min_by(|a, b| (a - z).abs().total_cmp(&(b - z).abs()));
        let target = match near(li, icon) {
            Some(t) => t,
            None if all.iter().any(|p| p.1 == icon) => match near(li, WAY) {
                Some(t) => t,
                None => continue,
            },
            None => continue,
        };
        // (Right here: its own door sign says so.)
        if (target - z).abs() < 1.5 {
            continue;
        }
        faces[if target < z { 0 } else { 1 }].push(icon);
    }
    if faces.iter().all(|f| f.is_empty()) {
        return;
    }
    let s = if env.kit.race == super::kit::Race::Ancient { 0.9 } else { 0.32 };
    let n = faces.iter().map(|f| f.len() + 1).max().unwrap_or(1) as f32;
    let w = (n * s * 1.06).min(lv.cw * 2.0 - 0.2);
    let s = s.min(w / (n * 1.06));
    let y = lv.h - 0.1 - s * 0.5 - 0.06;
    let c = Vec3::new(0.0, y, z);
    if std::env::var("BTF_SIGNLOG").is_ok_and(|n| env.spec.name.contains(n.as_str())) {
        eprintln!("GUIDE {} level {li} at z {z:.1}: bowward {:?} sternward {:?}", env.spec.name, faces[0], faces[1]);
    }
    // The plate, and the two rods it hangs by.
    b.mesh(Cuboid::new(w + 0.04, s + 0.06, 0.03), &env.kit.style.trim, Transform::from_translation(c));
    let rod = lv.h - (y + s * 0.5 + 0.03);
    for side in [-1.0f32, 1.0] {
        b.mesh(Cuboid::new(0.02, rod, 0.02), &env.kit.style.trim, Transform::from_translation(Vec3::new(side * (w * 0.5 - 0.06), lv.h - rod * 0.5, z)));
    }
    for (k, face) in faces.iter().enumerate() {
        if face.is_empty() {
            continue;
        }
        // (Facing those walking that way: the bowward face looks astern.)
        let out = if k == 0 { Vec3::Z } else { Vec3::NEG_Z };
        let rot = Quat::from_rotation_y(out.x.atan2(out.z));
        let right = rot * Vec3::X;
        let items: Vec<u32> = std::iter::once(AHEAD).chain(face.iter().copied()).collect();
        let m = items.len() as f32;
        for (j, icon) in items.iter().enumerate() {
            let off = (j as f32 - (m - 1.0) * 0.5) * s * 1.06;
            b.mesh(tile(*icon, s), &env.fa.signs, Transform::from_translation(c + right * off + out * 0.017).with_rotation(rot));
        }
    }
}
