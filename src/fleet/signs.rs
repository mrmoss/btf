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
const TILES: u32 = 4;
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
        // The mess: a mug, steaming.
        5 => {
            let mug = rect(u, v, 0.28, 0.42, 0.6, 0.78) && !rect(u, v, 0.33, 0.42, 0.55, 0.73);
            let handle = ring(u, v, 0.62, 0.58, 0.09, 0.045) && u > 0.6;
            let steam = (0..3).any(|k| {
                let x = 0.36 + k as f32 * 0.08;
                seg(u, v, p(x, 0.36), p(x + 0.03, 0.28), 0.03) || seg(u, v, p(x + 0.03, 0.28), p(x, 0.2), 0.03)
            });
            mug || handle || steam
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
        _ => (rect(u, v, 0.18, 0.24, 0.82, 0.66) && !rect(u, v, 0.23, 0.29, 0.77, 0.61)) || rect(u, v, 0.46, 0.66, 0.54, 0.76) || rect(u, v, 0.34, 0.76, 0.66, 0.8) || seg(u, v, p(0.3, 0.52), p(0.42, 0.4), 0.035) || seg(u, v, p(0.42, 0.4), p(0.52, 0.48), 0.035) || seg(u, v, p(0.52, 0.48), p(0.7, 0.34), 0.035),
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
    let (tx, ty) = ((icon % TILES) as f32, (icon / TILES) as f32);
    let mut quad: Mesh = Rectangle::new(s, s).into();
    if let Some(bevy::mesh::VertexAttributeValues::Float32x2(uv)) = quad.attribute_mut(Mesh::ATTRIBUTE_UV_0) {
        for t in uv.iter_mut() {
            t[0] = (tx + t[0]) / TILES as f32;
            t[1] = (ty + t[1]) / TILES as f32;
        }
    }
    // (Turned about the upright only, so a sign facing aft isn't upside down.)
    let rot = Quat::from_rotation_y(out.x.atan2(out.z));
    b.mesh(quad, &env.fa.signs, Transform::from_translation(at + out * 0.035).with_rotation(rot));
    // Its backing plate.
    b.mesh(Cuboid::new(s + 0.04, s + 0.04, 0.03), &env.kit.style.trim, Transform::from_translation(at + out * 0.015).with_rotation(rot));
}
