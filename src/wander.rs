//! Life aboard: some of a ship's crew walk about between their post and
//! the rest of the ship, and little maintenance droids trundle along the
//! corridors and in and out of rooms.
//!
//! Both find their way on a grid laid over their deck's floor (walls,
//! furniture and stairs kept clear), so they go through doorways and round
//! things rather than through them. The crew's legs follow on their own:
//! the rig plays the walk at the pace they move.

use std::collections::{HashMap, VecDeque};

use bevy::prelude::*;

use crate::ship::Deck;

pub struct WanderPlugin;

/// Where walkers are moved (before anything follows them).
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct WalkSet;

impl Plugin for WanderPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Grids>().add_systems(Update, (walk, droid_motion).chain().in_set(WalkSet)).add_systems(PostUpdate, watch::<Droid>("BTF_DROIDCAM", 1.6).after(crate::origin::recentre));
    }
}

/// Grid cell size (m).
const CELL: f32 = 0.3;
/// How far a walker keeps from walls and things.
const CLEAR: f32 = 0.32;

/// Someone (or something) walking about its deck.
#[derive(Component)]
pub struct Walker {
    /// Where it belongs (deck-local) and which way it faces there.
    home: Option<(Vec2, f32)>,
    path: Vec<Vec2>,
    wait: f32,
    speed: f32,
    seed: u32,
    trips: u32,
    /// Turned to face where it's going (radians, about Y).
    yaw: f32,
    placed: bool,
}

impl Walker {
    /// A crew member with a post to come back to.
    pub fn crew(post: Vec3, yaw: f32, seed: u32) -> Self {
        Self { home: Some((post.xz(), yaw)), path: Vec::new(), wait: 3.0 + h(seed, 1) * 10.0, speed: 1.1 + h(seed, 2) * 0.35, seed, trips: 0, yaw, placed: true }
    }
    /// A droid: no post, always about its rounds.
    pub fn droid(seed: u32) -> Self {
        Self { home: None, path: Vec::new(), wait: h(seed, 1) * 3.0, speed: 0.8 + h(seed, 2) * 0.5, seed, trips: 0, yaw: 0.0, placed: false }
    }
}

fn h(seed: u32, k: u32) -> f32 {
    let mut x = seed.wrapping_mul(0x9E37_79B9) ^ k.wrapping_mul(0x85EB_CA6B);
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    (x & 0xFFFF) as f32 / 65535.0
}

/// A deck's walkable cells.
struct Grid {
    origin: Vec2,
    w: usize,
    d: usize,
    open: Vec<bool>,
}

impl Grid {
    fn of(deck: &Deck) -> Option<Self> {
        let mut lo = Vec2::splat(f32::MAX);
        let mut hi = Vec2::splat(f32::MIN);
        for f in &deck.floors {
            lo = lo.min(f.min);
            hi = hi.max(f.max);
        }
        if deck.floors.is_empty() || (hi - lo).max_element() > 400.0 {
            return None;
        }
        let w = ((hi.x - lo.x) / CELL).ceil() as usize + 1;
        let d = ((hi.y - lo.y) / CELL).ceil() as usize + 1;
        let mut open = vec![false; w * d];
        for j in 0..d {
            for i in 0..w {
                let p = lo + Vec2::new(i as f32 + 0.5, j as f32 + 0.5) * CELL;
                // Well inside the floor (not on a stair, not by a wall).
                let inside = |q: Vec2| deck.floors.iter().any(|f| f.contains(q));
                let ok = [Vec2::ZERO, Vec2::X * CLEAR, -Vec2::X * CLEAR, Vec2::Y * CLEAR, -Vec2::Y * CLEAR].iter().all(|o| inside(p + *o))
                    && !deck.ramps.iter().any(|r| r.rect.contains(p))
                    && !deck.boxes.iter().zip(deck.tops.iter().chain(std::iter::repeat(&9.0))).any(|(b, top)| *top > 0.15 && Rect::from_corners(b.min - CLEAR, b.max + CLEAR).contains(p))
                    && !deck.circles.iter().any(|(c, r)| c.distance(p) < r + CLEAR)
                    && !deck.airlocks.iter().any(|a| Rect::from_corners(a.rect.min - 0.4, a.rect.max + 0.4).contains(p));
                open[j * w + i] = ok;
            }
        }
        Some(Self { origin: lo, w, d, open })
    }
    fn cell(&self, p: Vec2) -> Option<(usize, usize)> {
        let q = (p - self.origin) / CELL;
        (q.x >= 0.0 && q.y >= 0.0 && (q.x as usize) < self.w && (q.y as usize) < self.d).then(|| (q.x as usize, q.y as usize))
    }
    fn at(&self, (i, j): (usize, usize)) -> Vec2 {
        self.origin + Vec2::new(i as f32 + 0.5, j as f32 + 0.5) * CELL
    }
    fn is_open(&self, (i, j): (usize, usize)) -> bool {
        self.open[j * self.w + i]
    }
    /// The open cell nearest `p`.
    fn nearest(&self, p: Vec2) -> Option<(usize, usize)> {
        let c = self.cell(p).unwrap_or((0, 0));
        for r in 0..20i32 {
            let mut best: Option<((usize, usize), f32)> = None;
            for dj in -r..=r {
                for di in -r..=r {
                    if di.abs() != r && dj.abs() != r {
                        continue;
                    }
                    let (i, j) = (c.0 as i32 + di, c.1 as i32 + dj);
                    if i < 0 || j < 0 || i as usize >= self.w || j as usize >= self.d {
                        continue;
                    }
                    let q = (i as usize, j as usize);
                    if self.is_open(q) {
                        let dd = self.at(q).distance(p);
                        if best.is_none_or(|b| dd < b.1) {
                            best = Some((q, dd));
                        }
                    }
                }
            }
            if let Some(b) = best {
                return Some(b.0);
            }
        }
        None
    }
    /// Every cell reachable from `from`, with the cell it was reached from.
    fn flood(&self, from: (usize, usize)) -> HashMap<(usize, usize), (usize, usize)> {
        let mut came = HashMap::new();
        came.insert(from, from);
        let mut q = VecDeque::from([from]);
        while let Some(c) = q.pop_front() {
            for (di, dj) in [(1i32, 0i32), (-1, 0), (0, 1), (0, -1)] {
                let (i, j) = (c.0 as i32 + di, c.1 as i32 + dj);
                if i < 0 || j < 0 || i as usize >= self.w || j as usize >= self.d {
                    continue;
                }
                let n = (i as usize, j as usize);
                if self.is_open(n) && !came.contains_key(&n) {
                    came.insert(n, c);
                    q.push_back(n);
                }
            }
        }
        came
    }
    /// A clear straight line between two points (sampled every half cell).
    fn clear(&self, a: Vec2, b: Vec2) -> bool {
        let n = (a.distance(b) / (CELL * 0.5)).ceil() as usize;
        (0..=n).all(|k| self.cell(a.lerp(b, k as f32 / n.max(1) as f32)).is_some_and(|c| self.is_open(c)))
    }
    /// A path from `a` to the cell `to` (as found by `flood` from `a`'s
    /// cell), cut down to the corners it has to turn.
    fn route(&self, a: Vec2, to: (usize, usize), came: &HashMap<(usize, usize), (usize, usize)>) -> Vec<Vec2> {
        let mut cells = vec![to];
        let mut c = to;
        while let Some(&p) = came.get(&c) {
            if p == c {
                break;
            }
            cells.push(p);
            c = p;
        }
        cells.reverse();
        let pts: Vec<Vec2> = cells.iter().map(|c| self.at(*c)).collect();
        let mut out = Vec::new();
        let mut from = a;
        let mut k = 0;
        while k < pts.len() {
            // The furthest point still in plain sight.
            let mut far = k;
            for m in (k..pts.len()).rev() {
                if self.clear(from, pts[m]) {
                    far = m;
                    break;
                }
            }
            out.push(pts[far]);
            from = pts[far];
            k = far + 1;
        }
        out
    }
}

/// Grids by deck (built the first time someone walks it).
#[derive(Resource, Default)]
struct Grids(HashMap<Entity, Option<Grid>>);

fn walk(time: Res<Time>, mut grids: ResMut<Grids>, decks: Query<&Deck>, mut q: Query<(&mut Walker, &mut Transform, &ChildOf, Option<&crate::combat::Health>), Without<crate::netsync::Puppet>>) {
    let dt = time.delta_secs().min(0.1);
    let log = std::env::var_os("BTF_WALKLOG").is_some() && (time.elapsed_secs() % 2.0) < dt;
    if log {
        for (w, tf, p, _) in &q {
            eprintln!("WALK {:?} deck {:?} at {:.1?} path {} wait {:.1} home {}", time.elapsed_secs() as i32, p.parent(), tf.translation, w.path.len(), w.wait, w.home.is_some());
        }
    }
    for (mut w, mut tf, parent, health) in &mut q {
        if health.is_some_and(|h| h.hp <= 0.0) {
            continue;
        }
        let deck_e = parent.parent();
        let grid = grids.0.entry(deck_e).or_insert_with(|| decks.get(deck_e).ok().and_then(Grid::of));
        let Some(grid) = grid.as_ref() else { continue };
        let here = tf.translation.xz();
        if !w.placed {
            w.placed = true;
            if let Some(c) = grid.nearest(here) {
                let p = grid.at(c);
                tf.translation.x = p.x;
                tf.translation.z = p.y;
            }
            continue;
        }
        if w.path.is_empty() {
            if w.wait > 0.0 {
                w.wait -= dt;
                // (At its post, facing its work.)
                if let Some((post, yaw)) = w.home {
                    if post.distance(here) < 0.6 {
                        w.yaw = turn(w.yaw, yaw, dt * 4.0);
                    }
                }
                tf.rotation = Quat::from_rotation_y(w.yaw);
                continue;
            }
            // Off somewhere: crew go out and come back to their post; a
            // droid goes from one place to the next.
            w.trips += 1;
            let seed = w.seed.wrapping_add(w.trips * 7919);
            let Some(start) = grid.nearest(here) else { continue };
            let came = grid.flood(start);
            let back = w.home.filter(|(p, _)| p.distance(here) > 1.0);
            let target = if let Some((p, _)) = back {
                grid.nearest(p)
            } else {
                // Somewhere a fair way off, reached from here.
                let cells: Vec<&(usize, usize)> = came.keys().filter(|c| grid.at(**c).distance(here) > 3.0).collect();
                (!cells.is_empty()).then(|| *cells[((h(seed, 3) * cells.len() as f32) as usize).min(cells.len() - 1)])
            };
            let Some(target) = target.filter(|t| came.contains_key(t)) else {
                w.wait = 5.0;
                continue;
            };
            w.path = grid.route(here, target, &came);
            if let Some((p, _)) = back {
                // The post itself (it may sit at a console, off the grid).
                if grid.clear(*w.path.last().unwrap_or(&here), p) || p.distance(*w.path.last().unwrap_or(&here)) < 0.8 {
                    w.path.push(p);
                }
            }
            w.wait = if back.is_some() || w.home.is_none() { 4.0 + h(seed, 4) * 8.0 } else { 3.0 + h(seed, 4) * 5.0 };
            if w.home.is_some() && back.is_some() {
                // (Stays at its post a good while.)
                w.wait += 10.0 + h(seed, 5) * 25.0;
            }
            continue;
        }
        let next = w.path[0];
        let to = next - here;
        let d = to.length();
        if d < 0.12 {
            w.path.remove(0);
            continue;
        }
        // (People and droids face -Z: face the way they're going, not away.)
        let want = f32::atan2(-to.x, -to.y);
        w.yaw = turn(w.yaw, want, dt * 6.0);
        // Slow to turn a corner, then on.
        let facing = (angle_diff(w.yaw, want).abs() < 0.9) as u8 as f32;
        let step = (w.speed * dt * (0.25 + 0.75 * facing)).min(d);
        let v = to / d * step;
        tf.translation.x += v.x;
        tf.translation.z += v.y;
        tf.rotation = Quat::from_rotation_y(w.yaw);
    }
}

fn angle_diff(a: f32, b: f32) -> f32 {
    (b - a + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI
}

fn turn(a: f32, b: f32, max: f32) -> f32 {
    a + angle_diff(a, b).clamp(-max, max)
}

/// A droid's moving parts.
#[derive(Component)]
pub struct Droid {
    wheels: Vec<Entity>,
    head: Option<Entity>,
    eye: Option<Entity>,
    last: Vec3,
    roll: f32,
    t: f32,
    seed: u32,
}

/// The kinds of droid.
#[derive(Clone, Copy)]
pub enum DroidKind {
    /// A low rounded cart on two wheels, a domed head with one eye.
    Trundle,
    /// A slim column on a wheeled base: a sensor ring and a work arm.
    Column,
    /// A flat crawler on four little wheels, sweeping the deck.
    Sweeper,
}

/// Spawns a droid on `deck` near `at` (deck-local), in the ship's colours.
#[allow(clippy::too_many_arguments)]
pub fn spawn_droid(c: &mut Commands, meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>, deck: Entity, at: Vec3, kind: DroidKind, body: Handle<StandardMaterial>, trim: Handle<StandardMaterial>, glow: Color, seed: u32) -> Entity {
    let eye_mat = materials.add(StandardMaterial { base_color: glow, emissive: LinearRgba::from(glow) * 6.0, unlit: true, ..default() });
    let dark = materials.add(StandardMaterial { base_color: Color::srgb(0.05, 0.05, 0.06), perceptual_roughness: 0.6, ..default() });
    let root = c.spawn((Transform::from_translation(at), Visibility::default(), ChildOf(deck), Walker::droid(seed))).id();
    let mut part = |c: &mut Commands, parent: Entity, mesh: Mesh, mat: &Handle<StandardMaterial>, tf: Transform| c.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(mat.clone()), tf, ChildOf(parent))).id();
    let mut wheels = Vec::new();
    let (head, eye, name, blurb);
    let wheel = |r: f32, w: f32| Mesh::from(Cylinder::new(r, w));
    let side = Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);
    match kind {
        DroidKind::Trundle => {
            let chassis = c.spawn((Transform::from_xyz(0.0, 0.0, 0.0), Visibility::default(), ChildOf(root))).id();
            part(c, chassis, Capsule3d::new(0.2, 0.18).into(), &body, Transform::from_xyz(0.0, 0.34, 0.0).with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)).with_scale(Vec3::new(1.0, 1.0, 0.85)));
            part(c, chassis, Cuboid::new(0.44, 0.06, 0.5).into(), &trim, Transform::from_xyz(0.0, 0.2, 0.0));
            for s in [-1.0f32, 1.0] {
                let wh = c.spawn((Transform::from_xyz(s * 0.25, 0.13, 0.0), Visibility::default(), ChildOf(chassis))).id();
                part(c, wh, wheel(0.13, 0.07), &dark, Transform::from_rotation(side));
                part(c, wh, Cuboid::new(0.075, 0.2, 0.03).into(), &trim, Transform::default());
                wheels.push(wh);
            }
            // (A caster at the back.)
            part(c, chassis, Sphere::new(0.05).into(), &dark, Transform::from_xyz(0.0, 0.05, 0.2));
            let hd = c.spawn((Transform::from_xyz(0.0, 0.52, -0.02), Visibility::default(), ChildOf(chassis))).id();
            part(c, hd, Sphere::new(0.15).into(), &trim, Transform::from_scale(Vec3::new(1.0, 0.75, 1.0)));
            let e = part(c, hd, Sphere::new(0.045).into(), &eye_mat, Transform::from_xyz(0.0, 0.03, -0.125));
            part(c, hd, Cylinder::new(0.008, 0.22).into(), &dark, Transform::from_xyz(0.07, 0.17, 0.03));
            part(c, hd, Sphere::new(0.018).into(), &eye_mat, Transform::from_xyz(0.07, 0.28, 0.03));
            (head, eye) = (Some(hd), Some(e));
            (name, blurb) = ("MAINTENANCE DROID", "A little two-wheeled service droid on its rounds. It beeps at you, politely, to get out of the way.");
        }
        DroidKind::Column => {
            let base = c.spawn((Transform::default(), Visibility::default(), ChildOf(root))).id();
            part(c, base, Cylinder::new(0.24, 0.14).into(), &trim, Transform::from_xyz(0.0, 0.12, 0.0));
            for (x, z) in [(0.14f32, -0.12f32), (-0.14, -0.12), (0.0, 0.16)] {
                let wh = c.spawn((Transform::from_xyz(x, 0.06, z), Visibility::default(), ChildOf(base))).id();
                part(c, wh, wheel(0.06, 0.05), &dark, Transform::from_rotation(side));
                wheels.push(wh);
            }
            part(c, base, Cylinder::new(0.13, 0.7).into(), &body, Transform::from_xyz(0.0, 0.54, 0.0));
            part(c, base, Torus::new(0.12, 0.155).into(), &eye_mat, Transform::from_xyz(0.0, 0.8, 0.0));
            // A work arm folded at its side.
            part(c, base, Cuboid::new(0.04, 0.3, 0.04).into(), &trim, Transform::from_xyz(0.17, 0.58, -0.05).with_rotation(Quat::from_rotation_x(0.4)));
            part(c, base, Cuboid::new(0.06, 0.05, 0.08).into(), &dark, Transform::from_xyz(0.17, 0.44, -0.12));
            let hd = c.spawn((Transform::from_xyz(0.0, 0.92, 0.0), Visibility::default(), ChildOf(base))).id();
            part(c, hd, Cylinder::new(0.14, 0.12).into(), &trim, Transform::default());
            part(c, hd, Sphere::new(0.14).into(), &body, Transform::from_xyz(0.0, 0.06, 0.0).with_scale(Vec3::new(1.0, 0.55, 1.0)));
            let e = part(c, hd, Cuboid::new(0.16, 0.035, 0.02).into(), &eye_mat, Transform::from_xyz(0.0, 0.0, -0.135));
            (head, eye) = (Some(hd), Some(e));
            (name, blurb) = ("SERVICE DROID", "A tall wheeled service unit with a work arm folded at its side. It scans the bulkheads as it goes.");
        }
        DroidKind::Sweeper => {
            let chassis = c.spawn((Transform::default(), Visibility::default(), ChildOf(root))).id();
            part(c, chassis, Cuboid::new(0.42, 0.12, 0.6).into(), &body, Transform::from_xyz(0.0, 0.14, 0.0));
            part(c, chassis, Cuboid::new(0.36, 0.05, 0.5).into(), &trim, Transform::from_xyz(0.0, 0.225, 0.02));
            for (x, z) in [(0.22f32, -0.2f32), (-0.22, -0.2), (0.22, 0.2), (-0.22, 0.2)] {
                let wh = c.spawn((Transform::from_xyz(x, 0.07, z), Visibility::default(), ChildOf(chassis))).id();
                part(c, wh, wheel(0.07, 0.05), &dark, Transform::from_rotation(side));
                wheels.push(wh);
            }
            // Brushes up front, a sensor bar over them.
            part(c, chassis, Cylinder::new(0.04, 0.44).into(), &dark, Transform::from_xyz(0.0, 0.05, -0.33).with_rotation(side));
            let hd = c.spawn((Transform::from_xyz(0.0, 0.27, -0.2), Visibility::default(), ChildOf(chassis))).id();
            part(c, hd, Cuboid::new(0.26, 0.06, 0.08).into(), &trim, Transform::default());
            let e = part(c, hd, Cuboid::new(0.2, 0.02, 0.01).into(), &eye_mat, Transform::from_xyz(0.0, 0.0, -0.045));
            (head, eye) = (Some(hd), Some(e));
            (name, blurb) = ("DECK SWEEPER", "A flat little crawler that keeps the deck clean. It goes round your boots without looking up.");
        }
    }
    c.entity(root).insert((Droid { wheels, head, eye, last: at, roll: 0.0, t: h(seed, 9) * 10.0, seed }, crate::gear::Scannable::new(name, blurb, 0.6)));
    root
}

/// Wheels roll with the ground covered; heads look about; eyes blink.
fn droid_motion(time: Res<Time>, mut droids: Query<(&mut Droid, &Transform, &Walker)>, mut parts: Query<&mut Transform, Without<Droid>>) {
    let dt = time.delta_secs();
    for (mut d, tf, w) in &mut droids {
        let moved = (tf.translation - d.last).xz().length();
        d.last = tf.translation;
        d.roll += moved / 0.1;
        d.t += dt;
        let (roll, t, seed) = (d.roll, d.t, d.seed);
        for &wh in &d.wheels {
            if let Ok(mut p) = parts.get_mut(wh) {
                p.rotation = Quat::from_rotation_x(-roll);
            }
        }
        if let Some(hd) = d.head {
            if let Ok(mut p) = parts.get_mut(hd) {
                // Looking round when stopped, eyes front when going.
                let idle = w.path.is_empty();
                let look = if idle { (t * 0.7 + h(seed, 11) * 6.0).sin() * 0.9 + (t * 1.9).sin() * 0.2 } else { (t * 1.3).sin() * 0.15 };
                p.rotation = Quat::from_rotation_y(look);
            }
        }
        if let Some(e) = d.eye {
            if let Ok(mut p) = parts.get_mut(e) {
                let blink = ((t + h(seed, 12) * 5.0) % 4.3) < 0.12;
                p.scale = if blink { Vec3::new(1.0, 0.15, 1.0) } else { Vec3::ONE };
            }
        }
    }
}

/// BTF_DROIDCAM=<n> (or BTF_IXILCAM=<n>): the camera watches the n-th
/// nearest droid (or Ixil) from a couple of metres off (for screenshots).
#[allow(clippy::type_complexity)]
pub(crate) fn watch<T: Component>(
    var: &'static str,
    dist: f32,
) -> impl FnMut(
    Query<(Entity, &GlobalTransform), With<T>>,
    Query<(&mut Transform, &mut GlobalTransform, &ChildOf), (With<crate::player::PlayerCamera>, Without<T>)>,
    Query<&GlobalTransform, (Without<T>, Without<crate::player::PlayerCamera>)>,
    Query<&GlobalTransform, (With<crate::player::Player>, Without<T>, Without<crate::player::PlayerCamera>)>,
) {
    let k = std::env::var(var).ok().and_then(|v| v.parse::<usize>().ok());
    move |things, mut cam, globals, player| {
        let Some(k) = k else { return };
        let Ok((mut tf, mut cgt, parent)) = cam.single_mut() else { return };
        let Ok(pgt) = globals.get(parent.parent()) else { return };
        let me = player.iter().next().map(|g| g.translation()).unwrap_or_default();
        let mut all: Vec<_> = things.iter().collect();
        all.sort_by(|a, b| a.1.translation().distance(me).total_cmp(&b.1.translation().distance(me)));
        let Some((_, gt)) = all.get(k % all.len().max(1)) else { return };
        let at = gt.translation();
        let up = gt.up().as_vec3();
        let eye = at + gt.rotation() * (Vec3::new(0.75, 0.0, -1.0) * dist) + up * dist * 0.55;
        let want = Transform::from_translation(eye).looking_at(at + up * dist * 0.22, up);
        *tf = Transform::from_matrix(pgt.affine().inverse() * want.to_matrix());
        *cgt = GlobalTransform::from(want);
    }
}
