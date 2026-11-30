//! Ships made from parts: hull segments, wings, nacelles and drive bells,
//! cargo racks, armour slabs, radiator fins, towers, antennas and surface
//! panels. Seeded, so every ship (and every game's starter ship) differs.
//!
//! Hulls are built *around* a walkable interior, so nothing of the outside
//! pokes through into the rooms.

use bevy::{light::NotShadowCaster, prelude::*};

use crate::{
    ship::{Builder, Mats},
    textures::hash3,
};

/// Overall look of a generated ship.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum HullStyle {
    /// Boxy spine with container racks.
    Hauler,
    /// Long, swept wings and twin nacelles.
    Racer,
    /// Thick armour slabs, chunky drive block, belly pods.
    Brick,
    /// A tall dorsal tower, masts and ring radiators.
    Spire,
    /// A long tapering dagger of stacked plates, command tower aft.
    Wedge,
    /// A broad forward module on a long spine, engines clustered aft.
    Hammerhead,
}

impl HullStyle {
    pub fn from_seed(seed: u32) -> Self {
        [HullStyle::Hauler, HullStyle::Racer, HullStyle::Brick, HullStyle::Spire, HullStyle::Wedge, HullStyle::Hammerhead][(hash3(seed as i32, 7, 7, 7) * 6.0) as usize % 6]
    }
}

/// Paint for a generated ship.
pub struct Paint {
    pub hull: Handle<StandardMaterial>,
    pub dark: Handle<StandardMaterial>,
    pub accent: Handle<StandardMaterial>,
    pub engine: Handle<StandardMaterial>,
    pub lights: Handle<StandardMaterial>,
    pub lights_window: Handle<StandardMaterial>,
}

impl Paint {
    pub fn new(materials: &mut Assets<StandardMaterial>, mats: &Mats, seed: u32) -> Self {
        let r = |k: i32| hash3(seed as i32, k, 3, 33);
        let hue = r(0) * 360.0;
        let tint = |materials: &mut Assets<StandardMaterial>, h: &Handle<StandardMaterial>, c: Color| {
            let mut m = materials.get(h).cloned().unwrap_or_default();
            m.base_color = c;
            materials.add(m)
        };
        let base = Color::hsl(hue, 0.08 + r(1) * 0.2, 0.3 + r(2) * 0.25);
        Self {
            hull: tint(materials, &mats.hull, base),
            dark: tint(materials, &mats.hull_dark, base.darker(0.15)),
            accent: materials.add(StandardMaterial { base_color: Color::hsl((hue + 140.0 + r(3) * 80.0) % 360.0, 0.6, 0.42), metallic: 0.4, perceptual_roughness: 0.45, ..default() }),
            engine: materials.add(StandardMaterial { base_color: Color::BLACK, emissive: [LinearRgba::rgb(2.0, 4.5, 10.0), LinearRgba::rgb(10.0, 4.0, 1.0), LinearRgba::rgb(3.0, 9.0, 4.0)][(r(4) * 3.0) as usize % 3], ..default() }),
            lights: materials.add(StandardMaterial { base_color: Color::BLACK, emissive: LinearRgba::rgb(8.0, 1.0, 0.5), ..default() }),
            lights_window: materials.add(StandardMaterial { base_color: Color::BLACK, emissive: LinearRgba::rgb(3.0, 2.4, 1.5), ..default() }),
        }
    }
}

/// Builds a hull around an interior of half-width `hw` and half-length `hl`
/// (deck at y = 0, bridge at -Z). The ship runs `len` metres from the nose.
/// Returns the hull's half-width amidships (where an airlock gangway ends).
pub fn traffic_hull(b: &mut Builder, p: &Paint, seed: u32, style: HullStyle, hw: f32, hl: f32, len: f32) -> f32 {
    b.deck.record_hull = true;
    let r = |k: i32| hash3(seed as i32, k, 11, 71);
    let v = Vec3::new;
    let nose = -hl - 0.6;
    let tail = (nose + len).max(hl + 1.0);
    let skin = (hw + 2.5).max(len * (0.08 + r(0) * 0.05));
    let top = 3.2 + len * 0.02;
    // Core hull: snug around the rooms at the nose, swelling amidships.
    b.boxed(v(-hw - 0.4, -0.7, nose), v(hw + 0.4, top, -hl + 5.0), &p.hull, 4.0);
    b.boxed(v(-skin, -1.0 - len * 0.01, -hl + 5.0), v(skin, top + len * 0.01, hl + 0.6), &p.hull, 4.0);
    // Further aft, a chain of segments out to the tail, each its own size.
    let mut z = hl + 0.6;
    let mut k = 0;
    while z < tail - 1.0 {
        let seg = ((tail - z) * (0.3 + r(10 + k) * 0.4)).max(4.0).min(tail - z);
        let w = skin * (0.6 + r(20 + k) * 0.7);
        let h = top * (0.7 + r(30 + k) * 0.6);
        b.boxed(v(-w, -1.0 - h * 0.15, z), v(w, h, z + seg), if k % 2 == 0 { &p.dark } else { &p.hull }, 4.0);
        z += seg;
        k += 1;
    }
    let beam = skin;
    // Drive bells at the tail.
    let engines = 1 + (r(40) * 4.0) as i32;
    for e in 0..engines {
        let x = if engines == 1 { 0.0 } else { (e as f32 / (engines - 1) as f32 - 0.5) * beam * 1.4 };
        let rad = (beam * 0.25).clamp(0.8, 6.0) * (0.7 + r(41) * 0.5);
        b.mesh(Cylinder::new(rad, rad * 1.6), &p.dark, Transform::from_xyz(x, top * 0.4, tail + rad * 0.6).with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)));
        let glow = b.mesh(Circle::new(rad * 0.8), &p.engine, Transform::from_xyz(x, top * 0.4, tail + rad * 1.42));
        b.c.entity(glow).insert(NotShadowCaster);
    }
    add_style(b, p, seed, style, beam, top, nose, tail, (-2.0, 2.0));
    b.deck.record_hull = false;
    beam
}

/// Bolt-on parts that give each style its silhouette, plus surface clutter.
#[allow(clippy::too_many_arguments)]
pub fn add_style(b: &mut Builder, p: &Paint, seed: u32, style: HullStyle, beam: f32, top: f32, nose: f32, tail: f32, clear_z: (f32, f32)) {
    // Nothing bolts on outside the starboard airlock (x > 0, z in `clear_z`).
    let blocked = |x: f32, z0: f32, z1: f32| x > 0.0 && z1 > clear_z.0 && z0 < clear_z.1;
    let r = |k: i32| hash3(seed as i32, k, 13, 97);
    let v = Vec3::new;
    let len = tail - nose;
    let mid = (nose + tail) * 0.5;
    match style {
        HullStyle::Hauler => {
            // Container racks down both flanks and along the back.
            let n = (len / 6.0).clamp(2.0, 14.0) as i32;
            for k in 0..n {
                let z = nose + len * 0.25 + k as f32 * (len * 0.7 / n as f32);
                for s in [-1.0f32, 1.0] {
                    if r(k * 3 + s as i32 + 5) < 0.8 && !blocked(s, z, z + len * 0.6 / n as f32) {
                        let c = if (k + s as i32) % 3 == 0 { &p.accent } else { &p.dark };
                        b.boxed(v(s * beam, -0.6, z), v(s * (beam + 2.5), 1.9, z + len * 0.6 / n as f32), c, 2.0);
                    }
                }
            }
        }
        HullStyle::Racer => {
            // Long swept wings with nacelles at the tips, tail fins.
            let span = beam * (2.2 + r(1));
            for s in [-1.0f32, 1.0] {
                let wy = if blocked(s, mid - len * 0.1, mid + len * 0.3) { -1.6 } else { 0.2 };
                let wing = b.mesh(Cuboid::new(span, 0.35, len * 0.35), &p.hull, Transform::from_xyz(s * (beam + span * 0.45), wy, mid + len * 0.1).with_rotation(Quat::from_rotation_y(s * 0.35)));
                let _ = wing;
                let tip = v(s * (beam + span * 0.9), wy, mid + len * 0.2);
                b.mesh(Cylinder::new(beam * 0.18 + 0.4, len * 0.4), &p.dark, Transform::from_translation(tip).with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)));
                let g = b.mesh(Circle::new(beam * 0.15 + 0.3), &p.engine, Transform::from_translation(tip + v(0.0, 0.0, len * 0.2 + 0.05)));
                b.c.entity(g).insert(NotShadowCaster);
                b.mesh(Cuboid::new(0.3, top * 0.9, len * 0.15), &p.accent, Transform::from_xyz(s * beam * 0.6, top * 1.4, tail - len * 0.1).with_rotation(Quat::from_rotation_z(s * 0.3)));
            }
        }
        HullStyle::Brick => {
            // Armour slabs bolted along the flanks, belly pods, a drive block.
            let n = (len / 8.0).clamp(2.0, 10.0) as i32;
            for k in 0..n {
                let z = nose + 2.0 + k as f32 * (len - 4.0) / n as f32;
                for s in [-1.0f32, 1.0] {
                    if blocked(s, z, z + (len - 4.0) / n as f32) {
                        continue;
                    }
                    b.boxed(v(s * beam, -1.2, z), v(s * (beam + 0.8), top + 0.4, z + (len - 4.0) / n as f32 - 0.4), &p.dark, 2.0);
                }
            }
            for s in [-1.0f32, 1.0] {
                b.mesh(Sphere::new(beam * 0.3 + 0.5), &p.accent, Transform::from_xyz(s * beam * 0.5, -1.4, mid).with_scale(v(1.0, 0.6, 1.0)));
            }
            b.boxed(v(-beam * 1.1, -1.4, tail - len * 0.15), v(beam * 1.1, top + 1.0, tail), &p.dark, 3.0);
        }
        HullStyle::Wedge => {
            // Stacked, ever-narrower plates from the stern forward to a point,
            // then a stepped command tower near the back.
            // (Below the deck as a stepped keel, and one plate over the roof:
            // nothing passes through the rooms.)
            for k in 0..4 {
                let w = beam * (2.6 - k as f32 * 0.5);
                let y = if k == 3 { top + 0.4 } else { -1.3 - k as f32 * 0.75 };
                let z0 = nose - len * 0.12 + k as f32 * len * 0.1;
                let plate = b.mesh(Cuboid::new(w * 2.0, 0.7, tail - z0), if k % 2 == 0 { &p.hull } else { &p.dark }, Transform::from_xyz(0.0, y, (z0 + tail) * 0.5));
                let _ = plate;
                // A sloped prow on each plate.
                b.mesh(Cone { radius: w, height: len * 0.22 }, &p.hull, Transform::from_xyz(0.0, y, z0 - len * 0.1).with_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)).with_scale(Vec3::new(1.0, 1.0, 0.12)));
            }
            let tz = tail - len * 0.2;
            for k in 0..3 {
                let w = beam * (0.9 - k as f32 * 0.22);
                b.boxed(v(-w, top + k as f32 * 1.6, tz - 2.5 + k as f32 * 0.6), v(w, top + 1.6 + k as f32 * 1.6, tz + 2.5), &p.dark, 3.0);
            }
            let bridge = b.mesh(Cuboid::new(beam * 0.9, 0.3, 0.1), &p.lights_window, Transform::from_xyz(0.0, top + 4.0, tz - 1.25));
            b.c.entity(bridge).insert(NotShadowCaster);
        }
        HullStyle::Hammerhead => {
            // A wide head module up front, a thin spine, a drive cluster aft.
            let head_w = beam * 2.4;
            b.boxed(v(-head_w, -1.5, nose - 2.0), v(head_w, top + 1.5, nose + len * 0.18), &p.hull, 3.0);
            b.boxed(v(-head_w - 0.2, top * 0.4, nose - 2.1), v(head_w + 0.2, top * 0.4 + 0.5, nose + len * 0.18), &p.accent, 2.0);
            for s in [-1.0f32, 1.0] {
                b.mesh(Cylinder::new(beam * 0.35, len * 0.25), &p.dark, Transform::from_xyz(s * beam * 0.8, -1.4, tail - len * 0.12).with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)));
                let g = b.mesh(Circle::new(beam * 0.3), &p.engine, Transform::from_xyz(s * beam * 0.8, -1.4, tail + 0.06));
                b.c.entity(g).insert(NotShadowCaster);
            }
        }
        HullStyle::Spire => {
            // A tall tower over the middle, masts, ring radiators.
            let th = top + len * 0.15 + 3.0;
            // (Aft of amidships, clear of anything riding on the spine.)
            let tz = mid + len * 0.22;
            b.boxed(v(-beam * 0.3, top, tz - len * 0.08), v(beam * 0.3, th, tz + len * 0.05), &p.hull, 3.0);
            b.mesh(Cylinder::new(0.15, len * 0.12 + 2.0), &p.dark, Transform::from_xyz(0.0, th + len * 0.06 + 1.0, tz));
            let lit = b.mesh(Sphere::new(0.4), &p.lights, Transform::from_xyz(0.0, th + len * 0.12 + 2.0, tz));
            b.c.entity(lit).insert(NotShadowCaster);
            for k in 0..3 {
                let rz = mid + len * 0.15 + k as f32 * len * 0.08;
                if blocked(1.0, rz - 1.0, rz + 1.0) {
                    continue;
                }
                b.mesh(Torus::new(beam * 0.9, beam * 0.9 + 0.5), &p.accent, Transform::from_xyz(0.0, top * 0.4, rz).with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)));
            }
        }
    }
    // Rows of lit windows down both flanks.
    let rows = (len / 14.0).clamp(1.0, 6.0) as i32;
    for s in [-1.0f32, 1.0] {
        for k in 0..rows {
            let z0 = nose + len * 0.15 + k as f32 * len * 0.6 / rows as f32;
            if blocked(s, z0, z0 + len * 0.4 / rows as f32) {
                continue;
            }
            let lit = b.mesh(Cuboid::new(0.08, 0.22, len * 0.4 / rows as f32), &p.lights_window, Transform::from_xyz(s * (beam + 0.05), top * 0.6, z0 + len * 0.2 / rows as f32));
            b.c.entity(lit).insert(NotShadowCaster);
        }
    }
    // Surface clutter: vents, panels, conduits, antennas.
    let n = (len * 0.6).clamp(10.0, 60.0) as i32;
    for k in 0..n {
        let z = nose + 1.0 + r(200 + k) * (len - 2.0);
        let x = (r(300 + k) - 0.5) * beam * 1.6;
        let s = 0.4 + r(400 + k) * (len * 0.03).clamp(0.5, 3.0);
        let mat = if r(500 + k) < 0.2 { &p.accent } else { &p.dark };
        b.boxed(v(x - s, top - 0.05, z - s * 0.6), v(x + s, top + s * 0.35, z + s * 0.6), mat, 2.0);
    }
    for k in 0..(1 + (r(600) * 3.0) as i32) {
        let z = nose + len * (0.2 + r(610 + k) * 0.5);
        let x = (r(620 + k) - 0.5) * beam;
        let h = 1.5 + r(630 + k) * len * 0.05;
        b.mesh(Cylinder::new(0.06, h), &p.dark, Transform::from_xyz(x, top + h * 0.5, z));
    }
    // Running lights at the widest points.
    for s in [-1.0f32, 1.0] {
        let lit = b.mesh(Sphere::new(0.3), &p.lights, Transform::from_xyz(s * (beam + 0.2), top * 0.5, mid));
        b.c.entity(lit).insert(NotShadowCaster);
    }
}
