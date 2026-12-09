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
#[allow(dead_code)]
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
    /// Human: industrial spine with pressure drums, radiators, a big drive.
    Spine,
    /// Tessari: long, smooth, tapering hull with swept fins.
    Blade,
    /// Vorr: armoured slab, angled plates, engine pods on pylons.
    Bastion,
}

impl HullStyle {
    #[allow(dead_code)]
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
        // Working greys, the faintest cast of colour.
        let base = Color::hsl(hue, 0.03 + r(1) * 0.08, 0.38 + r(2) * 0.2);
        // Plated with the corridor kit's panels where they've loaded.
        let plated = |materials: &mut Assets<StandardMaterial>, h: &Handle<StandardMaterial>, c: Color, set: usize| match mats.kit.get(set) {
            Some((a, n)) => materials.add(StandardMaterial { base_color: c.lighter(0.15), base_color_texture: Some(a.clone()), normal_map_texture: Some(n.clone()), metallic: 0.55, perceptual_roughness: 0.5, ..default() }),
            None => tint(materials, h, c),
        };
        Self {
            hull: plated(materials, &mats.hull, base, 2),
            dark: plated(materials, &mats.hull_dark, base.darker(0.15), 1),
            accent: materials.add(StandardMaterial { base_color: Color::hsl((hue + 140.0 + r(3) * 80.0) % 360.0, 0.22, 0.36), metallic: 0.4, perceptual_roughness: 0.45, ..default() }),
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
    if matches!(style, HullStyle::Spine | HullStyle::Blade | HullStyle::Bastion) {
        b.deck.record_hull = true;
        let beam = species_hull(b, p, seed, style, hw, hl, len);
        b.deck.record_hull = false;
        return beam;
    }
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
                b.mesh(Sphere::new(beam * 0.3 + 0.5).mesh().ico(3).unwrap(), &p.accent, Transform::from_xyz(s * beam * 0.5, -1.4, mid).with_scale(v(1.0, 0.6, 1.0)));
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
        // (Species lines are built whole in species_hull.)
        HullStyle::Spine | HullStyle::Blade | HullStyle::Bastion => {}
        HullStyle::Spire => {
            // A tall tower over the middle, masts, ring radiators.
            let th = top + len * 0.15 + 3.0;
            // (Aft of amidships, clear of anything riding on the spine.)
            let tz = mid + len * 0.22;
            b.boxed(v(-beam * 0.3, top, tz - len * 0.08), v(beam * 0.3, th, tz + len * 0.05), &p.hull, 3.0);
            b.mesh(Cylinder::new(0.15, len * 0.12 + 2.0), &p.dark, Transform::from_xyz(0.0, th + len * 0.06 + 1.0, tz));
            let lit = b.mesh(Sphere::new(0.4).mesh().ico(3).unwrap(), &p.lights, Transform::from_xyz(0.0, th + len * 0.12 + 2.0, tz));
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
        let lit = b.mesh(Sphere::new(0.3).mesh().ico(3).unwrap(), &p.lights, Transform::from_xyz(s * (beam + 0.2), top * 0.5, mid));
        b.c.entity(lit).insert(NotShadowCaster);
    }
}

/// The three species' ship lines. Each encloses the rooms (|x| < hw,
/// 0 < y < 2.8, |z| < hl) and leaves the starboard gangway (z in -1.2..1.2)
/// clear out to the returned half-width, where the airlock sits.
fn species_hull(b: &mut Builder, p: &Paint, seed: u32, style: HullStyle, hw: f32, hl: f32, len: f32) -> f32 {
    let r = |k: i32| hash3(seed as i32, k, 19, 83);
    let v = Vec3::new;
    let pi2 = std::f32::consts::FRAC_PI_2;
    let nose = -hl - 1.0;
    let tail = (nose + len).max(hl + 6.0);
    let zcyl = |rad: f32, h: f32| Cylinder::new(rad, h).mesh().resolution(28).build();
    let along = Quat::from_rotation_x(pi2);
    match style {
        // Human: an Expanse-like working ship. A boxy crew section with a
        // window band, a long girder spine aft carrying pressure drums and
        // tanks, flat radiator panels, and one big drive at the stern.
        HullStyle::Spine => {
            // The crew section: a pressure hull, round, wrapped round the rooms.
            let rad = (hw * hw + 1.6 * 1.6).sqrt() + 0.5;
            let beam = rad;
            let crew_len = hl - nose + 0.8;
            b.mesh(zcyl(rad, crew_len), &p.hull, Transform::from_xyz(0.0, 1.4, nose + crew_len * 0.5).with_rotation(along));
            // Ribs every few metres.
            let mut z = nose + 2.0;
            while z < hl {
                b.mesh(Torus::new(rad - 0.02, rad + 0.16), &p.dark, Transform::from_xyz(0.0, 1.4, z).with_rotation(along));
                z += 3.0;
            }
            // A blunt, stepped nose cap and a window band round the bridge.
            b.mesh(ConicalFrustum { radius_top: rad * 0.55, radius_bottom: rad, height: 2.2 }, &p.dark, Transform::from_xyz(0.0, 1.4, nose - 1.1).with_rotation(Quat::from_rotation_x(-pi2)));
            b.mesh(zcyl(rad * 0.56, 0.6), &p.hull, Transform::from_xyz(0.0, 1.4, nose - 2.5).with_rotation(along));
            let w = b.mesh(Torus::new(rad - 0.05, rad + 0.03).mesh().build().scaled_by(v(1.0, 0.25, 1.0)), &p.lights_window, Transform::from_xyz(0.0, 1.4, nose + 1.2).with_rotation(along));
            b.c.entity(w).insert(NotShadowCaster);
            // A dorsal comms mast and a sensor dish.
            b.mesh(Cuboid::new(0.2, 2.5, 0.2), &p.dark, Transform::from_xyz(0.0, 1.4 + rad + 1.2, nose + 4.0));
            b.mesh(Sphere::new(0.6).mesh().uv(16, 8).scaled_by(v(1.0, 0.3, 1.0)), &p.accent, Transform::from_xyz(0.0, 1.4 + rad + 2.5, nose + 4.0));
            // The spine: a box girder running aft.
            let spine_len = tail - hl;
            let zc = hl + spine_len * 0.5;
            for (x, y) in [(-0.9f32, -0.2f32), (0.9, -0.2), (-0.9, 1.8), (0.9, 1.8)] {
                b.mesh(Cuboid::new(0.3, 0.3, spine_len), &p.dark, Transform::from_xyz(x, y, zc));
            }
            let mut z = hl + 1.5;
            while z < tail - 1.0 {
                b.mesh(Cuboid::new(2.1, 2.3, 0.2), &p.dark, Transform::from_xyz(0.0, 0.8, z));
                z += 2.0;
            }
            // Pressure drums and tanks along it.
            let beam = beam.max(2.4);
            let drums = ((spine_len - 8.0) / 9.0).max(1.0) as i32;
            for k in 0..drums {
                let z = hl + 4.0 + k as f32 * 9.0;
                let rad = (beam * (0.75 + r(k) * 0.3)).max(2.2);
                if r(10 + k) < 0.6 {
                    b.mesh(zcyl(rad, 6.0), &p.hull, Transform::from_xyz(0.0, 0.8, z + 3.0).with_rotation(along));
                    for e in [-2.6f32, 0.0, 2.6] {
                        b.mesh(Torus::new(rad - 0.05, rad + 0.18), &p.dark, Transform::from_xyz(0.0, 0.8, z + 3.0 + e).with_rotation(along));
                    }
                } else {
                    for s in [-1.0f32, 1.0] {
                        b.mesh(Sphere::new(rad * 0.55).mesh().uv(24, 16), &p.accent, Transform::from_xyz(s * rad * 0.6, 0.8, z + 3.0));
                    }
                }
            }
            // Radiator panels, flat and thin, out on struts.
            for s in [-1.0f32, 1.0] {
                let rz = hl + spine_len * 0.55;
                b.mesh(Cuboid::new(0.3, 0.3, 2.0), &p.dark, Transform::from_xyz(s * (beam + 0.8), 0.8, rz));
                b.mesh(Cuboid::new(0.08, beam * 1.2, spine_len * 0.35), &p.accent, Transform::from_xyz(s * (beam + 2.0), 0.8, rz));
            }
            // The drive: a deep bell, a ring of manoeuvring thrusters.
            let bell = (beam * 0.9).max(2.4);
            b.mesh(ConicalFrustum { radius_top: bell * 0.45, radius_bottom: bell, height: bell * 1.4 }, &p.dark, Transform::from_xyz(0.0, 0.8, tail + bell * 0.7).with_rotation(along));
            let g = b.mesh(Circle::new(bell * 0.9), &p.engine, Transform::from_xyz(0.0, 0.8, tail + bell * 1.38));
            b.c.entity(g).insert(NotShadowCaster);
            beam
        }
        // Tessari: one long smooth tapering body, a raised dorsal ridge, fins
        // swept back, a glowing seam down each flank, a crescent of drives.
        HullStyle::Blade => {
            // Big enough that the rooms' corners sit inside it.
            let (ax, ay, az) = (hw * 1.75 + 0.3, 3.0, (hl * 1.75).max(len * 0.5));
            let beam = ax * 0.95;
            let body = az;
            let zc = 0.0;
            let nose = -az;
            let len = az * 2.0;
            b.mesh(Sphere::new(1.0).mesh().uv(48, 28), &p.hull, Transform::from_xyz(0.0, 1.4, zc).with_scale(v(ax, ay, az)));
            b.mesh(Sphere::new(1.0).mesh().uv(32, 16), &p.dark, Transform::from_xyz(0.0, 3.4, zc + body * 0.15).with_scale(v(0.8, 1.2, body * 0.7)));
            for s in [-1.0f32, 1.0] {
                // Swept fin.
                b.mesh(Cuboid::new(beam * 1.6, 0.18, len * 0.28), &p.dark, Transform::from_xyz(s * beam * 1.25, 0.6, zc + body * 0.45).with_rotation(Quat::from_rotation_y(s * -0.45) * Quat::from_rotation_z(s * 0.12)));
                let seam = b.mesh(Cuboid::new(0.05, 0.08, body * 1.2), &p.lights, Transform::from_xyz(s * (ax + 0.02), 1.4, zc));
                b.c.entity(seam).insert(NotShadowCaster);
            }
            let w = b.mesh(Sphere::new(1.0).mesh().uv(24, 12), &p.lights_window, Transform::from_xyz(0.0, 2.0, nose + 2.2).with_scale(v(beam * 0.7, 0.5, 1.6)));
            b.c.entity(w).insert(NotShadowCaster);
            for k in 0..5 {
                let a = (k as f32 / 4.0 - 0.5) * 2.2;
                let g = b.mesh(Circle::new(0.55), &p.engine, Transform::from_xyz(a.sin() * beam * 0.9, 1.3 + a.cos() * 0.8 - 0.8, nose + len + 0.2));
                b.c.entity(g).insert(NotShadowCaster);
            }
            beam
        }
        // Vorr: a brutal armoured slab. Thick angled plates layered over a
        // boxy core, a heavy prow, engine pods on pylons, bolted armour.
        _ => {
            // An eight-sided armoured hull, wider than tall, round the rooms.
            let (fx, fy) = (1.25f32, 0.85f32);
            let rr = ((hw / fx).powi(2) + (1.6 / fy).powi(2)).sqrt() / (std::f32::consts::PI / 8.0).cos() + 0.4;
            let beam = rr * fx * 0.92;
            b.mesh(Cylinder::new(rr, tail - nose).mesh().resolution(8).build().rotated_by(Quat::from_rotation_y(std::f32::consts::PI / 8.0)).scaled_by(v(fx, 1.0, fy)), &p.dark, Transform::from_xyz(0.0, 1.4, (nose + tail) * 0.5).with_rotation(along));
            // Layered armour plates down the flanks, angled outward.
            let mut z = nose + 1.0;
            let mut k = 0;
            while z < tail - 2.0 {
                let l = 3.5 + r(k) * 2.5;
                for s in [-1.0f32, 1.0] {
                    if s > 0.0 && z < 3.0 && z + l > -3.0 {
                        continue; // keep the airlock clear
                    }
                    b.mesh(Cuboid::new(0.4, rr * fy * 0.9, l), &p.hull, Transform::from_xyz(s * (beam + 0.2), 1.4, z + l * 0.5).with_rotation(Quat::from_rotation_z(s * -0.12)));
                }
                b.mesh(Cuboid::new(beam * 1.2, 0.4, l), &p.hull, Transform::from_xyz(0.0, 1.4 + rr * fy * 0.93, z + l * 0.5).with_rotation(Quat::from_rotation_x((k % 2) as f32 * 0.04)));
                z += l + 0.3;
                k += 1;
            }
            // Heavy wedge prow.
            b.mesh(Cylinder::new(rr, 4.0).mesh().resolution(8).build().rotated_by(Quat::from_rotation_y(std::f32::consts::PI / 8.0)).scaled_by(v(fx * 0.8, 1.0, fy * 0.7)), &p.hull, Transform::from_xyz(0.0, 1.2, nose - 2.0).with_rotation(along));
            let w = b.mesh(Cuboid::new(beam * 1.2, 0.25, 0.06), &p.lights_window, Transform::from_xyz(0.0, 3.2, nose - 0.05));
            b.c.entity(w).insert(NotShadowCaster);
            // Engine pods on pylons.
            for s in [-1.0f32, 1.0] {
                let x = s * (beam + 3.0);
                let zp = tail - len * 0.2;
                b.mesh(Cuboid::new(3.0, 0.6, 2.0), &p.dark, Transform::from_xyz(s * (beam + 1.5), 1.3, zp));
                b.mesh(zcyl(1.4, len * 0.35), &p.hull, Transform::from_xyz(x, 1.3, zp).with_rotation(along));
                let g = b.mesh(Circle::new(1.2), &p.engine, Transform::from_xyz(x, 1.3, zp + len * 0.175 + 0.05));
                b.c.entity(g).insert(NotShadowCaster);
            }
            beam
        }
    }
}

/// Your freighter's refit, different every game: reaction-mass tanks on
/// the spine truss over the hold, cargo pods clamped to the flanks, an
/// antenna farm, extra armour. Nothing goes outside the starboard airlock
/// (x > 0, z 2.4..6), on the fighter's cradle, or in front of the drives.
pub fn freighter_refit(b: &mut Builder, p: &Paint, seed: u32) {
    let r = |k: i32| hash3(seed as i32, k, 31, 59);
    let along = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
    // The truss top is at y 4.6 over z 1..9.
    let y = 4.6;
    if r(10) < 0.5 {
        // Two long tanks side by side.
        let rad = 0.6 + r(1) * 0.25;
        for sx in [-1.0f32, 1.0] {
            b.mesh(Capsule3d::new(rad, 5.5).mesh().build(), &p.accent, Transform::from_xyz(sx * (rad + 0.1), y + rad, 5.0).with_rotation(along));
        }
        for z in [3.0f32, 7.0] {
            b.mesh(Cuboid::new(rad * 4.4, 0.18, 0.3), &p.dark, Transform::from_xyz(0.0, y + rad * 2.0 + 0.05, z));
        }
    } else {
        // A row of spheres.
        let n = 2 + (r(2) * 2.0) as i32;
        let rad = 1.0 + r(3) * 0.3;
        for k in 0..n {
            let z = 1.8 + (k as f32 + 0.5) * (6.6 / n as f32);
            b.mesh(Sphere::new(rad).mesh().uv(24, 14), &p.accent, Transform::from_xyz(0.0, y + rad * 0.85, z));
            b.mesh(Torus::new(rad - 0.05, rad + 0.08), &p.dark, Transform::from_xyz(0.0, y + rad * 0.85, z));
        }
    }
    // Cargo pods clamped to the flanks: port anywhere along the hold,
    // starboard only aft of the airlock.
    let pods = 1 + (r(20) * 3.0) as i32;
    for k in 0..pods {
        let z = 1.9 + k as f32 * 2.4;
        for sx in [-1.0f32, 1.0] {
            if sx > 0.0 && z - 1.1 < 6.2 {
                continue;
            }
            if z + 1.1 > 9.0 {
                continue;
            }
            b.mesh(Cuboid::new(1.0, 1.6, 2.1), if k % 2 == 0 { &p.hull } else { &p.dark }, Transform::from_xyz(sx * 5.4, 0.6, z));
            b.mesh(Cuboid::new(0.4, 0.2, 1.6), &p.dark, Transform::from_xyz(sx * 4.95, 1.5, z));
        }
    }
    // An antenna farm on the bridge roof: a few masts, some with dishes.
    let masts = 1 + (r(30) * 3.0) as i32;
    for k in 0..masts {
        let x = -1.6 + k as f32 * 1.1;
        let h = 0.8 + r(31 + k) * 1.2;
        b.mesh(Cylinder::new(0.05, h), &p.dark, Transform::from_xyz(x, 3.7 + h * 0.5, -11.8 + r(40 + k)));
        if r(50 + k) < 0.5 {
            b.mesh(Sphere::new(0.3).mesh().uv(12, 6).scaled_by(Vec3::new(1.0, 0.3, 1.0)), &p.accent, Transform::from_xyz(x, 3.7 + h, -11.8 + r(40 + k)).with_rotation(Quat::from_rotation_x(0.6)));
        }
    }
    // Sometimes extra armour plates on the bridge cheeks.
    if r(60) < 0.6 {
        for sx in [-1.0f32, 1.0] {
            b.mesh(Cuboid::new(0.15, 1.4, 3.6), &p.dark, Transform::from_xyz(sx * 3.35, 1.0, -11.0).with_rotation(Quat::from_rotation_z(sx * -0.15)));
        }
    }
}

/// A smooth hull section lofted through rounded-square cross-sections
/// (superellipses, `n` = 2 round .. 4 boxy): each key is (z, half-width,
/// half-height), centred on (`cx`, `cy`). `arc` limits it to a range of
/// angles (radians from +x, counter-clockwise; full circle if None) for
/// bands and canopies. `grow` scales every key (flush trim rings over the
/// hull use 1.01-1.02). UVs run in metres (/`tile`) for panel textures.
#[allow(clippy::too_many_arguments)]
pub fn loft(keys: &[(f32, f32, f32)], cx: f32, cy: f32, n: f32, sides: usize, arc: Option<(f32, f32)>, grow: f32, tile: f32) -> Mesh {
    use bevy::asset::RenderAssetUsages;
    use bevy::mesh::{Indices, PrimitiveTopology};
    let (a0, a1) = arc.unwrap_or((0.0, std::f32::consts::TAU));
    let closed = arc.is_none();
    let ring = if closed { sides } else { sides + 1 };
    let e = 2.0 / n;
    let at = |t: f32, rx: f32, ry: f32| {
        let (s, c) = t.sin_cos();
        Vec2::new(cx + rx * grow * c.signum() * c.abs().powf(e), cy + ry * grow * s.signum() * s.abs().powf(e))
    };
    let mut pos = Vec::new();
    let mut uv = Vec::new();
    for &(z, rx, ry) in keys {
        let mut run = 0.0;
        let mut last: Option<Vec2> = None;
        for i in 0..=sides {
            let t = a0 + (a1 - a0) * i as f32 / sides as f32;
            let p = at(t, rx, ry);
            if let Some(l) = last {
                run += l.distance(p);
            }
            last = Some(p);
            if i < ring {
                pos.push([p.x, p.y, z]);
                uv.push([run / tile, z / tile]);
            }
        }
    }
    let mut idx = Vec::new();
    for k in 0..keys.len().saturating_sub(1) as u32 {
        for i in 0..sides as u32 {
            let r = ring as u32;
            let a = k * r + i;
            let b = k * r + (i + 1) % r;
            let c = a + r;
            let d = b + r;
            // Outward-facing (z increasing along the keys).
            idx.extend([a, b, c, b, d, c]);
        }
    }
    let mut m = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
    m.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos);
    m.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv);
    m.insert_indices(Indices::U32(idx));
    m.compute_smooth_normals();
    let _ = m.generate_tangents();
    m
}
