//! Collision for things flying in space. Static and moving bodies carry a
//! [`Collider`] (shape in the entity's local frame); free-flying ships carry
//! a [`HullRadius`]. Ships get pushed out of anything they touch and lose the
//! velocity component driving them in, with a small bounce. No damage (yet).

use bevy::prelude::*;

use crate::ship::{Ship, ShipSim};

pub struct PhysicsPlugin;

impl Plugin for PhysicsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, (hull_colliders, debug_ram, debug_shiprow, collide_ships.after(ShipSim)));
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Shape {
    Sphere(f32),
    /// Axis-aligned ellipsoid radii (approximate distance).
    Ellipsoid(Vec3),
    /// Ring around the local Y axis.
    Torus { major: f32, minor: f32 },
    /// Half extents.
    Box(Vec3),
    /// A planet's terrain (see [`crate::planet::surface_radius`]).
    Planet(u8),
    /// Thick-walled tube along local Z, open at both ends.
    Tube { inner: f32, outer: f32, half_len: f32 },
}

#[derive(Component, Clone, Copy)]
pub struct Collider {
    pub shape: Shape,
    /// Which body this belongs to, so a ship never collides with itself.
    pub owner: Entity,
}

/// A ship's hull as a set of spheres (local centre, radius), filling its
/// recorded parts: tested against everything else's colliders.
#[derive(Component, Clone)]
pub struct HullSamples(pub Vec<(Vec3, f32)>);

/// Roughly how far a collider reaches from its centre (for quick rejection).
pub fn bound(c: &Collider, gt: &GlobalTransform) -> f32 {
    let k = gt.scale().max_element();
    k * match c.shape {
        Shape::Sphere(r) => r,
        Shape::Ellipsoid(e) => e.max_element(),
        Shape::Torus { major, minor } => major + minor,
        Shape::Box(h) => h.length(),
        Shape::Tube { outer, half_len, .. } => (outer * outer + half_len * half_len).sqrt(),
        // Comfortably past the highest ground (terrain stays well within
        // half a radius of each world's base).
        Shape::Planet(w) => 1.5 * match w {
            0 => crate::moon::R,
            1 => 7_000.0,
            2 => 4_800.0,
            _ => 11_000.0,
        },
    }
}

/// Ships built from parts get exact colliders: one box per hull part (for
/// others to hit) and a sphere set filling them (for hitting others).
fn hull_colliders(mut commands: Commands, ships: Query<(Entity, &crate::ship::Deck, Option<&Collider>), Added<crate::ship::Deck>>) {
    for (e, deck, root) in &ships {
        if deck.hull_boxes.is_empty() {
            continue;
        }
        if root.is_some_and(|c| matches!(c.shape, Shape::Sphere(_))) {
            commands.entity(e).remove::<Collider>();
        }
        let mut samples = Vec::new();
        for &(lo, hi) in &deck.hull_boxes {
            let (c, h) = ((lo + hi) * 0.5, (hi - lo) * 0.5);
            commands.spawn((Collider { shape: Shape::Box(h.max(Vec3::splat(0.05))), owner: e }, Transform::from_translation(c), ChildOf(e)));
            // Spheres covering the box: radius from its thinnest side (not
            // too small), on a grid over the other two.
            let mut r = h.min_element().max(0.6);
            let count = |r: f32| ((h / r).ceil().max(Vec3::ONE)).as_ivec3();
            while { let n = count(r); n.x * n.y * n.z > 48 } {
                r *= 1.25;
            }
            let n = count(r);
            for i in 0..n.x {
                for j in 0..n.y {
                    for k in 0..n.z {
                        let f = |a: i32, m: i32, hh: f32| if m == 1 { 0.0 } else { -hh + r.min(hh) + (2.0 * hh - 2.0 * r.min(hh)) * a as f32 / (m - 1) as f32 };
                        samples.push((c + Vec3::new(f(i, n.x, h.x), f(j, n.y, h.y), f(k, n.z, h.z)), r.min(h.max_element())));
                    }
                }
            }
        }
        commands.entity(e).insert(HullSamples(samples));
    }
}

/// Radius of a ship for collision purposes.
#[derive(Component, Clone, Copy)]
pub struct HullRadius(pub f32);

/// If a sphere of radius `r` at local point `p` overlaps `shape`, returns
/// (outward normal, penetration depth), both in local space.
pub fn penetrate(shape: Shape, p: Vec3, r: f32) -> Option<(Vec3, f32)> {
    match shape {
        Shape::Sphere(rad) => {
            let d = p.length();
            (d < rad + r).then(|| (p.normalize_or(Vec3::Y), rad + r - d))
        }
        Shape::Ellipsoid(radii) => {
            let q = p / radii;
            let k = q.length();
            let mean = (radii.x + radii.y + radii.z) / 3.0;
            let surf = k - 1.0;
            let n = (p / (radii * radii)).normalize_or(Vec3::Y);
            (surf * mean < r).then(|| (n, r - surf * mean))
        }
        Shape::Planet(w) => {
            let d = p.length();
            let n = p / d.max(1e-3);
            let s = if w == 0 { crate::planet::surface_radius(n).max(crate::moon::R) } else { crate::worlds::surface_radius(w, n) };
            (d < s + r).then(|| (n, s + r - d))
        }
        Shape::Torus { major, minor } => {
            let flat = Vec3::new(p.x, 0.0, p.z);
            let ring = flat.normalize_or(Vec3::X) * major;
            let v = p - ring;
            let d = v.length();
            (d < minor + r).then(|| (v.normalize_or(Vec3::Y), minor + r - d))
        }
        Shape::Box(h) => {
            let c = p.clamp(-h, h);
            let v = p - c;
            let d = v.length();
            if d > 1e-4 {
                (d < r).then(|| (v / d, r - d))
            } else {
                // Inside: leave by the nearest face.
                let gap = h - p.abs();
                let (axis, depth) = if gap.x < gap.y && gap.x < gap.z {
                    (Vec3::X * p.x.signum(), gap.x)
                } else if gap.y < gap.z {
                    (Vec3::Y * p.y.signum(), gap.y)
                } else {
                    (Vec3::Z * p.z.signum(), gap.z)
                };
                Some((axis, depth + r))
            }
        }
        Shape::Tube { inner, outer, half_len } => {
            if p.z.abs() > half_len + r {
                return None;
            }
            let rad = Vec2::new(p.x, p.y);
            let d = rad.length();
            let out = Vec3::new(rad.x, rad.y, 0.0).normalize_or(Vec3::X);
            if d > inner && d < outer + r && p.z.abs() < half_len {
                // In or touching the outer wall.
                if d > (inner + outer) * 0.5 {
                    return Some((out, outer + r - d));
                }
            }
            if d < inner && d > inner - r && p.z.abs() < half_len {
                return Some((-out, d - (inner - r)));
            }
            if d >= inner && d <= outer + r && p.z.abs() < half_len + r {
                // Hitting the annular end face.
                let dir = Vec3::Z * p.z.signum();
                return Some((dir, half_len + r - p.z.abs()));
            }
            None
        }
    }
}

/// World-space test against one collider.
pub fn penetrate_world(c: &Collider, gt: &GlobalTransform, p: Vec3, r: f32) -> Option<(Vec3, f32)> {
    let inv = gt.affine().inverse();
    let local = inv.transform_point3(p);
    let s = gt.scale().min_element().max(1e-3);
    let (n, depth) = penetrate(c.shape, local, r / s)?;
    Some((gt.affine().transform_vector3(n).normalize_or(Vec3::Y), depth * s))
}

fn collide_ships(
    mut ships: Query<(Entity, &mut Ship, &mut Transform, &HullRadius, Option<&HullSamples>)>,
    colliders: Query<(&Collider, &GlobalTransform)>,
    parents: Query<&ChildOf>,
    (time, mut sfx, mut quiet): (Res<Time>, ResMut<crate::audio::SfxQueue>, Local<std::collections::HashMap<Entity, f32>>),
) {
    // (Each ship's last crash, so a scrape isn't a hundred crashes.)
    let now = time.elapsed_secs();
    // Docked ships ride along with whatever holds them: don't collide with them.
    let docked: Vec<Entity> = ships.iter().filter(|s| s.1.docked).map(|s| s.0).collect();
    let dump = std::env::var_os("BTF_DUMP_COL").is_some();
    // Every placed collider once: its owner, the owner's parent, where it is
    // and how far it reaches.
    // Grouped by owner, each group with a box around all of it, so a ship
    // only looks closely at owners that are actually near.
    struct Group<'a> {
        parent: Option<Entity>,
        lo: Vec3,
        hi: Vec3,
        items: Vec<(&'a Collider, &'a GlobalTransform, Vec3, f32)>,
    }
    let mut groups: std::collections::HashMap<Entity, Group> = std::collections::HashMap::new();
    for (c, gt) in &colliders {
        if *gt == GlobalTransform::IDENTITY || docked.contains(&c.owner) {
            continue;
        }
        let at = gt.translation();
        let b = bound(c, gt);
        let g = groups.entry(c.owner).or_insert_with(|| Group { parent: parents.get(c.owner).ok().map(|p| p.parent()), lo: Vec3::splat(f32::INFINITY), hi: Vec3::splat(f32::NEG_INFINITY), items: Vec::new() });
        g.lo = g.lo.min(at - b);
        g.hi = g.hi.max(at + b);
        g.items.push((c, gt, at, b));
    }
    for (e, mut ship, mut tf, hull, samples) in &mut ships {
        if ship.docked {
            continue;
        }
        // The ship's reach, and its sphere set (or one sphere, for simple hulls).
        let one = [(Vec3::ZERO, hull.0)];
        let set: &[(Vec3, f32)] = samples.map(|s| s.0.as_slice()).unwrap_or(&one);
        let reach = set.iter().map(|(p, r)| p.length() + r).fold(hull.0, f32::max);
        for _ in 0..2 {
            for (&owner, g) in &groups {
                // (Unplaced colliders, which read as sitting at the origin on
                // their first frame, were left out above.)
                if owner == e || g.parent == Some(e) {
                    continue;
                }
                let p = tf.translation;
                if p.clamp(g.lo, g.hi).distance(p) > reach {
                    continue;
                }
            for &(c, gt, at, b) in &g.items {
                if at.distance(tf.translation) > reach + b {
                    continue;
                }
                // Deepest overlap of any hull sphere (only those that reach it).
                let mut best: Option<(Vec3, f32)> = None;
                for (p, r) in set {
                    let w = tf.translation + tf.rotation * *p;
                    if w.distance_squared(at) > (r + b) * (r + b) {
                        continue;
                    }
                    if let Some((n, d)) = penetrate_world(c, gt, w, *r) {
                        if best.is_none_or(|b| d > b.1) {
                            best = Some((n, d));
                        }
                    }
                }
                let Some((n, depth)) = best else { continue };
                if dump {
                    println!("COL ship={e:?} owner={:?} shape={:?} at={:?} depth={depth:.2}", c.owner, c.shape, gt.translation());
                }
                tf.translation += n * depth;
                let vn = ship.vel.dot(n);
                if vn < -1.5 && now - quiet.get(&e).copied().unwrap_or(-9.0) > 0.6 {
                    quiet.insert(e, now);
                    // Heard aboard both of them.
                    let at = tf.translation - n * hull.0 * 0.5;
                    sfx.play_on(crate::audio::Sfx::Crash, at, (-vn * 0.1).min(1.8), e);
                    sfx.play_on(crate::audio::Sfx::Crash, at, (-vn * 0.1).min(1.8), owner);
                }
                if vn < 0.0 {
                    ship.vel -= n * vn * 1.15;
                    // A bit of scraping friction.
                    let tangential = ship.vel - n * ship.vel.dot(n);
                    ship.vel -= tangential * 0.02;
                }
            }
            }
        }
    }
}

/// Debug: BTF_RAM=1 flings your freighter at the nearest traffic ship.
pub fn debug_ram(
    time: Res<Time>,
    mut done: Local<bool>,
    mut ship: Query<(&mut Ship, &mut Transform), With<crate::ship::PlayerShip>>,
    traffic: Query<(Entity, &GlobalTransform), With<crate::universe::Traffic>>,
    mut held: Query<&mut crate::universe::Traffic>,
) {
    if std::env::var_os("BTF_RAM").is_none() {
        return;
    }
    for mut t in &mut held {
        t.hold();
    }
    if *done || time.elapsed_secs() < 2.0 {
        return;
    }
    *done = true;
    let Ok((mut s, mut tf)) = ship.single_mut() else { return };
    let Some((e, gt)) = traffic.iter().min_by(|a, b| a.1.translation().distance(tf.translation).total_cmp(&b.1.translation().distance(tf.translation))) else { return };
    let target = gt.translation();
    tf.translation = target + gt.right().as_vec3() * 160.0;
    s.vel = -gt.right().as_vec3() * 30.0;
    println!("RAM target={e:?} at {target:?}");
}

/// Debug: BTF_SHIPROW=1 parks traffic ships side by side in front of your freighter.
pub fn debug_shiprow(
    ship: Query<&GlobalTransform, With<crate::ship::PlayerShip>>,
    mut traffic: Query<(&mut crate::universe::Traffic, &mut Transform, &crate::gear::Scannable)>,
) {
    if std::env::var_os("BTF_SHIPROW").is_none() {
        return;
    }
    let Ok(f) = ship.single() else { return };
    let mut k = 0;
    for (mut t, mut tf, s) in &mut traffic {
        t.hold();
        if s.radius > 60.0 || k >= 5 {
            continue;
        }
        let side = (k as f32 - 2.0) * 70.0;
        tf.translation = f.translation() + f.rotation() * Vec3::new(side, 10.0, -170.0);
        tf.rotation = f.rotation() * Quat::from_rotation_y(0.9);
        k += 1;
    }
}
