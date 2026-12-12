//! The architect: turns a ship's deck plan into walkable decks inside its
//! hull, and the hull's outside into a shell that matches them.
//!
//! A ship is a hull (lofted bodies) and a stack of levels. Each level runs
//! bow to stern as a chain of segments:
//! - **Spine**: a central corridor with rooms off both sides, each room as
//!   deep as the hull allows at that height;
//! - **Hall**: one room across the full width (bridge, hold, engineering), or
//!   several levels tall (`tall`) for an atrium, a hold or a nave;
//! - **Void**: the upper levels over a tall hall: a catwalk across it;
//! - **Solid**: tanks and machinery, no way in.
//!
//! Watertight bulkheads (with a door through the middle) separate segments.
//! Stairs and lifts join levels. Windows in an outer wall are lit on the hull
//! right outside them, and an airlock in an outer wall runs a docking collar
//! out through the skin, with a docking port on it.

use bevy::{light::NotShadowCaster, prelude::*};

use super::{
    batch::{Batches, Solid},
    furnish,
    hull::Hull,
    kit::{Doors, FleetAssets, Kit, Race},
};
use crate::{
    docking::DockingPort,
    ship::{airlock, arch, door, window, Builder, Deck, Hatch, HullClass, HullPart, Mats, Ramp},
};

/// What a room is for: decides how it's furnished, and what the outside
/// shows over it.
#[allow(dead_code)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Cockpit,
    Bridge,
    Ops,
    Quarters,
    Cabin,
    Barracks,
    Mess,
    Galley,
    Medbay,
    Engineering,
    Cargo,
    Hold,
    Armory,
    Lab,
    Lounge,
    Garden,
    Brig,
    Gunnery,
    Shrine,
    Cocoons,
    Hatchery,
    Throne,
    Vault,
    Machine,
    Storage,
    Airlock,
    Lift,
    Stairs,
    StairsTop,
    Seats,
    Hangar,
    /// A flight deck whose craft are real ones, parked by the ship's builder.
    FlightDeck,
    /// A station's high street (a hall): shopfronts down both walls, trees
    /// and benches down the middle, people.
    Promenade,
    /// A shop (a side room): a counter, shelves of goods, a shopkeeper.
    Shop,
    /// A park (a hall): trees, lawns, a pond, benches, paths.
    Park,
    Empty,
}

#[derive(Clone, Debug)]
pub struct Room {
    pub kind: Kind,
    pub len: f32,
    pub win: bool,
    /// An airlock in the outer wall (side rooms), or in a hall's side wall:
    /// +1 starboard, -1 port, 2 both.
    pub lock: i8,
    /// Halls only: how many levels above this one it rises through.
    pub tall: u8,
    pub door: bool,
    /// Side rooms: a passage out through the outer wall to |x| = this
    /// (level-local), into a neighbouring body (a pod, a tower).
    pub link: f32,
    /// Halls: plain doorways in a side wall (side, z), where a passage
    /// from a neighbouring body arrives.
    pub gates: Vec<(i8, f32)>,
    /// Hangars: this side wall (+1 starboard, -1 port) is the launch mouth,
    /// open to space down a short lined tunnel through the hull.
    pub mouth: i8,
}

pub fn r(kind: Kind, len: f32) -> Room {
    Room { kind, len, win: false, lock: 0, tall: 0, door: !matches!(kind, Kind::Empty), link: 0.0, gates: Vec::new(), mouth: 0 }
}

impl Room {
    pub fn win(mut self) -> Self {
        self.win = true;
        self
    }
    pub fn lock(mut self, side: i8) -> Self {
        self.lock = side;
        self
    }
    pub fn link(mut self, reach: f32) -> Self {
        self.link = reach;
        self
    }
    pub fn gate(mut self, side: i8, z: f32) -> Self {
        self.gates.push((side, z));
        self
    }
    pub fn mouth(mut self, side: i8) -> Self {
        self.mouth = side;
        self
    }
    pub fn tall(mut self, n: u8) -> Self {
        self.tall = n;
        self
    }
    #[allow(dead_code)] // (kept for ship designs; nothing uses it yet)
    pub fn shut(mut self) -> Self {
        self.door = false;
        self
    }
}

#[derive(Clone)]
pub enum Seg {
    Spine(Vec<Room>, Vec<Room>),
    Hall(Room),
    Void,
    #[allow(dead_code)] // (kept for ship designs; nothing builds one yet)
    Solid,
}

#[derive(Clone)]
pub struct Level {
    /// Floor height in ship space, ceiling height, where it starts (bow).
    pub y: f32,
    /// Off-centre bodies (pods): the level's centreline, and the hull
    /// volume it lives in is the one centred there.
    pub x: f32,
    pub h: f32,
    pub z0: f32,
    /// Corridor half-width.
    pub cw: f32,
    /// Side rooms stop this far out even where the hull is wider.
    pub wmax: f32,
    /// Halls stop this far out.
    pub hmax: f32,
    /// Windows in the forward bulkhead.
    pub bow_win: bool,
    /// ...as one wide pane, no mullions (behind a lens: see `glass_eyes`).
    pub bow_one: bool,
    pub segs: Vec<(f32, Seg)>,
}

impl Level {
    pub fn new(kit: &Kit, y: f32, z0: f32) -> Self {
        Self { y, x: 0.0, h: kit.ceiling, z0, cw: kit.corridor, wmax: 9.0, hmax: 40.0, bow_win: false, bow_one: false, segs: Vec::new() }
    }
    pub fn at_x(mut self, x: f32) -> Self {
        self.x = x;
        self
    }
    pub fn h(mut self, h: f32) -> Self {
        self.h = h;
        self
    }
    pub fn cw(mut self, cw: f32) -> Self {
        self.cw = cw;
        self
    }
    pub fn wmax(mut self, w: f32) -> Self {
        self.wmax = w;
        self
    }
    pub fn hmax(mut self, w: f32) -> Self {
        self.hmax = w;
        self
    }
    pub fn bow_win(mut self) -> Self {
        self.bow_win = true;
        self
    }
    /// The bow window in one pane, nothing across it.
    pub fn bow_one(mut self) -> Self {
        self.bow_win = true;
        self.bow_one = true;
        self
    }
    pub fn spine(mut self, len: f32, port: Vec<Room>, stbd: Vec<Room>) -> Self {
        self.segs.push((len, Seg::Spine(port, stbd)));
        self
    }
    pub fn hall(mut self, room: Room) -> Self {
        self.segs.push((room.len, Seg::Hall(room)));
        self
    }
    pub fn void(mut self, len: f32) -> Self {
        self.segs.push((len, Seg::Void));
        self
    }
    #[allow(dead_code)] // (kept for ship designs; nothing uses it yet)
    pub fn solid(mut self, len: f32) -> Self {
        self.segs.push((len, Seg::Solid));
        self
    }
}

#[derive(Clone)]
pub struct Spec {
    pub name: &'static str,
    pub title: &'static str,
    pub blurb: &'static str,
    pub hull: Hull,
    pub levels: Vec<Level>,
    pub abandoned: bool,
    pub crew: usize,
    pub seed: u32,
    /// Its cockpit seat flies it (small craft).
    pub flyable: bool,
}

/// A room as built (ship space, y absolute).
#[derive(Clone, Debug)]
pub struct Placed {
    pub level: usize,
    pub kind: Kind,
    pub min: Vec3,
    pub max: Vec3,
    /// -1 port, +1 starboard, 0 a hall across the ship.
    pub side: f32,
}

impl Placed {
    pub fn center(&self) -> Vec3 {
        (self.min + self.max) * 0.5
    }
}

/// Somewhere a crew member stands (deck-local), and doing what.
#[derive(Clone, Copy)]
pub struct Post {
    pub level: usize,
    pub at: Vec3,
    pub yaw: f32,
    pub role: crate::boarding::Role,
    /// In a seat (placed so the hips land on it).
    pub seated: bool,
}

pub struct Built {
    pub root: Entity,
    pub levels: Vec<Entity>,
    pub rooms: Vec<Placed>,
    /// Docking collars: level, face (ship space), outward.
    pub locks: Vec<(usize, Vec3, Vec3)>,
    pub posts: Vec<Post>,
    /// Every walkable space (ship space, min/max): nothing from outside may
    /// show inside them, so the outside is carved away wherever it would.
    pub cuts: Vec<(Vec3, Vec3)>,
    /// Each window's well out through the hull, flared: the skin is cut
    /// away along it.
    pub wells: Vec<Solid>,
    /// The same, only close to the skin: what's stuck on the skin over a
    /// window is cut away, what stands out from it isn't.
    pub shells: Vec<Solid>,
    /// The docking port on each collar (as `locks`).
    pub ports: Vec<Entity>,
    /// The hull it was built in (for mounting weapons on it).
    pub hull: Hull,
    pub name: &'static str,
    /// Its builder made it flyable itself (small craft).
    pub flyable: bool,
    /// It runs dark (see `Ctx::dark`).
    pub dark: bool,
    /// Its windows on the hull (centre, outward, half-size): greebles and
    /// lights keep off them.
    pub windows: Vec<(Vec3, Vec3, Vec2)>,
    /// Its bow shows on a screen (a camera feed), not through glass.
    pub feed: bool,
    /// Launch mouths of its hangars and flight decks: level, the room's
    /// box (level space) and the way out.
    pub mouths: Vec<(usize, Vec3, Vec3, Vec3)>,
    /// Open spaces through the hull (ship space): its colliders leave them
    /// clear, so craft can fly through.
    pub bays: Vec<(Vec3, Vec3)>,
    /// Catwalks over tall halls (level x, footprint, underside in ship
    /// space): the decks below can't be jumped up into them.
    pub overheads: Vec<(f32, Rect, f32)>,
    /// Spots its builder kept for turrets (ship space, outward), with the
    /// best field of fire on it.
    pub perches: Vec<(Vec3, Vec3)>,
}

impl Built {
    pub fn rooms_of(&self, kind: Kind) -> impl Iterator<Item = &Placed> {
        self.rooms.iter().filter(move |r| r.kind == kind)
    }
}

/// A ship of the fleet (its root).
#[derive(Component)]
pub struct FleetShip {
    pub name: &'static str,
    pub bounds: (Vec3, Vec3),
}

/// The rooms on a level (level space): what each is, and where.
#[derive(Component, Clone)]
#[cfg_attr(not(feature = "explorer"), allow(dead_code))]
pub struct FleetRooms(pub Vec<(Kind, Rect)>);

/// One level of a fleet ship (its interior is culled when you're far).
#[derive(Component)]
pub struct FleetLevel {
    pub bounds: (Vec3, Vec3),
}

pub(crate) struct Ctx<'a, 'w, 's> {
    pub c: &'a mut Commands<'w, 's>,
    pub meshes: &'a mut Assets<Mesh>,
    pub materials: &'a mut Assets<StandardMaterial>,
    pub mats: &'a Mats,
    pub fa: &'a FleetAssets,
    /// Give whatever is built next a helm you can take (every ship but a
    /// station can be flown).
    pub helm: bool,
    /// Whatever is built next is a station: its helm is station-keeping,
    /// at the ops table.
    pub station: bool,
    /// Whatever is built next runs dark: a warship or a fighter, lights
    /// out, windows shuttered.
    pub dark: bool,
    /// Every ship's exterior so far (ship space triangles), by its root.
    pub skins: Vec<(Entity, Vec<[Vec3; 3]>)>,
}

/// Lit windows to paint on the hull (ship space).
#[derive(Default)]
pub struct Glows {
    /// side, z0, z1, y0, y1, |x| of the wall the window is in
    pub side: Vec<(f32, f32, f32, f32, f32, f32)>,
    /// x0, x1, y0, y1, z of the inside wall
    pub bow: Vec<(f32, f32, f32, f32, f32)>,
}

/// What the room builders need to know.
pub(crate) struct Env<'a> {
    pub kit: &'a Kit,
    pub fa: &'a FleetAssets,
    pub mats: &'a Mats,
    pub spec: &'a Spec,
    pub lit: bool,
    /// There's a seat here you can fly it from.
    pub helm: bool,
    /// A station (its helm is at the ops table, or its machine).
    pub station: bool,
    /// The hull as this level sees it (centred on its own centreline).
    pub hull: &'a Hull,
}

/// Room geometry handed to the furnishers (deck-local).
#[derive(Clone, Debug)]
pub struct Geo {
    pub x0: f32,
    pub x1: f32,
    pub z0: f32,
    pub z1: f32,
    pub h: f32,
    /// -1 / +1 for side rooms (the corridor is toward x = 0), 0 for halls.
    pub side: f32,
    /// Doorways (deck-local xz) to keep clear.
    pub doors: Vec<Vec2>,
    pub windows: bool,
    pub level: usize,
    pub seed: u32,
}

impl Geo {
    pub fn w(&self) -> f32 {
        self.x1 - self.x0
    }
    pub fn l(&self) -> f32 {
        self.z1 - self.z0
    }
    pub fn c(&self) -> Vec2 {
        Vec2::new((self.x0 + self.x1) * 0.5, (self.z0 + self.z1) * 0.5)
    }
    /// Outer wall x (side rooms).
    pub fn outer(&self) -> f32 {
        if self.side < 0.0 { self.x0 } else { self.x1 }
    }
    pub fn inner(&self) -> f32 {
        if self.side < 0.0 { self.x1 } else { self.x0 }
    }
    pub fn clear(&self, p: Vec2, r: f32) -> bool {
        self.doors.iter().all(|d| d.distance(p) > r + 1.2)
    }
}

const MARGIN: f32 = 0.55;

/// Half-width of a doorway (the Ancients' are sized for the Ancients).
fn dhalf(kit: &Kit) -> f32 {
    if kit.race == Race::Ancient { 1.8 } else { 0.6 }
}

fn door_for(kit: &Kit, a: f32, b: f32) -> crate::ship::Opening {
    match kit.doors {
        Doors::Arch if kit.race == Race::Ancient => arch(a, b, 7.0),
        Doors::Arch => arch(a, b, (kit.ceiling - 0.4).min(3.0)),
        _ => door(a, b),
    }
}

/// The bow feed's picture (see `FleetAssets::feed_image`): this wide for
/// its height.
pub(crate) const FEED_ASPECT: f32 = 4.0;

/// A level's bow wall at `zb` is deep in the hull: the skin dead ahead of
/// its middle is more than 20 m out (a window there would look down a long
/// tunnel, if at all).
fn deep_bow(env: &Env, lv: &Level, zb: f32) -> bool {
    let deep = env.hull.bow_z(lv.x, lv.y + lv.h * 0.5, zb) < zb - 20.0;
    if deep && std::env::var_os("BTF_HELMCHECK").is_some() {
        eprintln!("DEEPBOW {} at z {zb:.1}: skin {:.1} out", env.spec.name, zb - env.hull.bow_z(lv.x, lv.y + lv.h * 0.5, zb));
    }
    deep
}

/// One view of a station's ops band, in pixels (4:3, a 90 degree field
/// across).
pub(crate) const OPS_TILE: UVec2 = UVec2::new(512, 384);

/// A station's six ops cameras (ship space: where, looking, up): forward,
/// port, starboard, aft, up, down; tiled into `FleetAssets::ops_image`
/// three across, two down, in that order.
#[derive(Component, Clone, Copy)]
pub struct OpsEyes(pub [(Vec3, Vec3, Vec3); 6]);

/// The ops band across a room's forward wall, facing +Z (aft): left to
/// right, the view up; then all the way round level (half of aft, port,
/// forward in the middle, starboard, the other half of aft) as one
/// unbroken strip; then the view down. Framed, a mullion either side of
/// the ring.
fn ops_band(cx: &mut Ctx, kit: &Kit, root: Entity, rm: &Placed, name: &str, glass: bool) {
    // (Over a bridge's forward desks.)
    let (y0, y1) = (rm.min.y + if rm.kind == Kind::Bridge { 1.05 } else { 0.35 }, rm.max.y - 0.25);
    let (gap, fr) = (0.14, 0.14);
    let wall = rm.max.x - rm.min.x - 1.0;
    // One row, six tiles wide; or in a small room the ring alone across
    // the forward wall, the views up and down on the side walls by it.
    let one = ((y1 - y0).min(3.2)).min((wall - 2.0 * gap) / 6.0 * 0.75);
    let two = (y1 - y0).min(2.0).min((wall - 2.0 * fr) / 4.0 * 0.75);
    let rows = one < 1.0 && two > one && !glass;
    let h = if rows { two } else if glass { one.min(1.5) } else { one };
    if h < 0.5 {
        return;
    }
    let w = h * 4.0 / 3.0;
    let xc = (rm.min.x + rm.max.x) * 0.5;
    let z = rm.min.z + 0.14;
    // (Tile (col,row) of the picture; u0..u1 of it.)
    let quad = |w: f32, col: u32, row: u32, u0: f32, u1: f32| -> Mesh {
        let mut m: Mesh = Rectangle::new(w, h).into();
        if let Some(bevy::mesh::VertexAttributeValues::Float32x2(uv)) = m.attribute_mut(Mesh::ATTRIBUTE_UV_0) {
            for t in uv.iter_mut() {
                let u = u0 + t[0] * (u1 - u0);
                t[0] = (col as f32 + u) / 3.0;
                t[1] = (row as f32 + t[1]) / 2.0;
            }
        }
        m
    };
    // (Width, tile, u range, then a mullion after it or not.)
    type Strip = (f32, u32, u32, f32, f32, bool);
    let up: Strip = (w, 1, 1, 0.0, 1.0, false);
    let down: Strip = (w, 2, 1, 0.0, 1.0, false);
    let ring: [Strip; 5] = [(w * 0.5, 0, 1, 0.5, 1.0, false), (w, 1, 0, 0.0, 1.0, false), (w, 0, 0, 0.0, 1.0, false), (w, 2, 0, 0.0, 1.0, false), (w * 0.5, 0, 1, 0.0, 0.5, false)];
    let lines: Vec<(f32, Vec<Strip>)> = if rows {
        let yc = y0 + (y1 - y0) * 0.5;
        // (Up to port, down to starboard, just aft of the forward wall.)
        for (side, col) in [(-1.0f32, 1u32), (1.0, 2)] {
            let x = if side < 0.0 { rm.min.x + 0.14 } else { rm.max.x - 0.14 };
            let c = Vec3::new(x, yc, rm.min.z + 0.5 + w * 0.5);
            let rot = Quat::from_rotation_y(-side * std::f32::consts::FRAC_PI_2);
            cx.c.spawn((Mesh3d(cx.meshes.add(quad(w, col, 1, 0.0, 1.0))), MeshMaterial3d(cx.fa.ops.clone()), Transform::from_translation(c).with_rotation(rot), bevy::light::NotShadowCaster, HullPart, ChildOf(root)));
            cx.c.spawn((Mesh3d(cx.meshes.add(Cuboid::new(w + 2.0 * fr, h + 2.0 * fr, 0.1))), MeshMaterial3d(kit.metal.clone()), Transform::from_translation(c + Vec3::X * side * 0.06).with_rotation(rot), HullPart, ChildOf(root)));
        }
        vec![(yc, ring.to_vec())]
    } else {
        let yc = if glass { y1 - h * 0.5 - 0.1 } else { y0 + h * 0.5 + ((y1 - y0) - h) * 0.6 };
        let mut l = vec![(w, 1, 1, 0.0, 1.0, true)];
        l.extend(ring.iter().copied());
        l.last_mut().unwrap().5 = true;
        l.push(down);
        vec![(yc, l)]
    };
    let _ = up;
    let mut size = Vec2::ZERO;
    for (yc, strips) in lines {
        let total: f32 = strips.iter().map(|s| s.0 + if s.5 { gap } else { 0.0 }).sum();
        size = Vec2::new(size.x.max(total), size.y + h);
        let mut x = xc - total * 0.5;
        let mut edges = vec![(x - fr * 0.5, fr)];
        for (sw, col, row, u0, u1, after) in strips {
            let c = Vec3::new(x + sw * 0.5, yc, z);
            cx.c.spawn((Mesh3d(cx.meshes.add(quad(sw, col, row, u0, u1))), MeshMaterial3d(cx.fa.ops.clone()), Transform::from_translation(c), bevy::light::NotShadowCaster, HullPart, ChildOf(root)));
            x += sw;
            if after {
                edges.push((x + gap * 0.5, gap));
                x += gap;
            }
        }
        edges.push((x + fr * 0.5, fr));
        // Its frame: rails over and under, the ends, the mullions.
        for dy in [-1.0f32, 1.0] {
            cx.c.spawn((Mesh3d(cx.meshes.add(Cuboid::new(total + 2.0 * fr, fr, 0.12))), MeshMaterial3d(kit.metal.clone()), Transform::from_xyz(xc, yc + dy * (h + fr) * 0.5, z - 0.02), HullPart, ChildOf(root)));
        }
        for (ex, wd) in edges {
            cx.c.spawn((Mesh3d(cx.meshes.add(Cuboid::new(wd, h, 0.12))), MeshMaterial3d(kit.metal.clone()), Transform::from_xyz(ex, yc, z - 0.02), HullPart, ChildOf(root)));
        }
    }
    if std::env::var_os("BTF_HELMCHECK").is_some() {
        eprintln!("OPSBAND {name} {:?} {} at x {xc:.1} z {z:.1}: {:.1} x {:.1}", rm.kind, if rows { "two rows" } else { "one row" }, size.x, size.y);
    }
}

/// A screen showing the bow feed (`feed_screen`), facing +Z: its size.
#[derive(Component, Clone, Copy)]
pub struct FeedScreen(pub Vec2);

/// Where, out there, the line from `eye` along `look` points, for anyone
/// looking at a feed screen: the bow camera's line through the same spot
/// of the picture (`None`: not looking at a screen).
pub(crate) fn through_screen(eye: Vec3, look: Vec3, screens: impl Iterator<Item = (FeedScreen, GlobalTransform)>, cam: &GlobalTransform, fov: f32) -> Option<Vec3> {
    let mut best: Option<(f32, Vec2, Vec2)> = None;
    for (FeedScreen(size), gt) in screens {
        let inv = gt.affine().inverse();
        let (e, l) = (inv.transform_point3(eye), inv.transform_vector3(look));
        // (Its face is toward +Z: looked at from in front only.)
        if e.z <= 0.0 || l.z >= -1e-4 {
            continue;
        }
        let t = -e.z / l.z;
        let p = e + l * t;
        if p.x.abs() > size.x * 0.5 || p.y.abs() > size.y * 0.5 || t > 12.0 || best.is_some_and(|b| b.0 < t) {
            continue;
        }
        best = Some((t, p.truncate(), size));
    }
    let (_, p, size) = best?;
    // That spot of the screen, in the whole picture (-1..1 each way)...
    let a = size.x / size.y;
    let (fu, fv) = if a < FEED_ASPECT { (a / FEED_ASPECT, 1.0) } else { (1.0, FEED_ASPECT / a) };
    let (x, y) = (p.x / (size.x * 0.5) * fu, p.y / (size.y * 0.5) * fv);
    // ...and the camera's line through it.
    let h = (fov * 0.5).tan();
    let dir = cam.rotation() * Vec3::new(x * h * FEED_ASPECT, y * h, -1.0).normalize();
    Some(cam.translation() + dir * 1500.0)
}

/// A screen `w` by `h` showing the bow feed: its own slice of the wide
/// picture, cut to its shape, so nothing is stretched (a narrower screen
/// sees less to either side, a wider one less above and below).
pub(crate) fn feed_screen(w: f32, h: f32) -> Mesh {
    let mut m: Mesh = Rectangle::new(w, h).into();
    let a = w / h;
    let (fu, fv) = if a < FEED_ASPECT { (a / FEED_ASPECT, 1.0) } else { (1.0, FEED_ASPECT / a) };
    if let Some(bevy::mesh::VertexAttributeValues::Float32x2(uv)) = m.attribute_mut(Mesh::ATTRIBUTE_UV_0) {
        for t in uv.iter_mut() {
            t[0] = 0.5 + (t[0] - 0.5) * fu;
            t[1] = 0.5 + (t[1] - 0.5) * fv;
        }
    }
    m
}

/// A doorway onto a link passage (2.4 m high inside): never taller than
/// the passage, or the hull shows through over it.
fn passage_door(kit: &Kit, a: f32, b: f32) -> crate::ship::Opening {
    match kit.doors {
        Doors::Arch => arch(a, b, 2.3),
        _ => door(a, b),
    }
}

pub(crate) fn build(cx: &mut Ctx, kit: &Kit, spec: &Spec, at: Transform, poi: Color) -> Built {
    // A level's rooms stop short of the next deck up (where they lie under
    // it): their ceilings, 0.15 thick, mustn't come up through its floor.
    let mut capped = spec.clone();
    for li in 0..capped.levels.len() {
        let (y, x) = (spec.levels[li].y, spec.levels[li].x);
        let gap = spec.levels.iter().filter(|o| o.y > y + 0.5 && (o.x - x).abs() < 1.0).map(|o| o.y - y).fold(f32::INFINITY, f32::min);
        if capped.levels[li].h > gap - 0.16 {
            capped.levels[li].h = gap - 0.16;
        }
    }
    let spec = &capped;
    let (lo, hi) = spec.hull.bounds();
    let len = hi.z - lo.z;
    let root = cx
        .c
        .spawn((
            Name::new(spec.name),
            at,
            Visibility::default(),
            crate::gear::Scannable::new(spec.title, spec.blurb, (hi - lo).max_element() * 0.5),
            crate::map::Poi::new(spec.name, poi),
            FleetShip { name: spec.name, bounds: (lo, hi) },
        ))
        .id();
    let levels: Vec<Entity> = spec
        .levels
        .iter()
        .enumerate()
        .map(|(i, l)| {
            let e = cx
                .c
                .spawn((
                    Name::new(format!("{} deck {}", spec.name, i + 1)),
                    Transform::from_xyz(l.x, l.y, 0.0),
                    Visibility::default(),
                    FleetLevel { bounds: (Vec3::new(lo.x, -1.0, lo.z), Vec3::new(hi.x, l.h + 8.0, hi.z)) },
                    ChildOf(root),
                ))
                .id();
            if spec.abandoned {
                cx.c.entity(e).insert(crate::moon::NoAir);
            }
            e
        })
        .collect();
    let mut out = Built { root, levels: levels.clone(), rooms: Vec::new(), locks: Vec::new(), posts: Vec::new(), cuts: Vec::new(), wells: Vec::new(), shells: Vec::new(), ports: Vec::new(), hull: spec.hull.clone(), name: spec.name, flyable: spec.flyable, dark: cx.dark, windows: Vec::new(), feed: false, mouths: Vec::new(), bays: Vec::new(), overheads: Vec::new(), perches: Vec::new() };
    let mut frames = Batches::default();
    let mut wells = Vec::new();
    let mut decks = Vec::new();
    for li in 0..spec.levels.len() {
        let lx = spec.levels[li].x;
        let hull = if lx == 0.0 { spec.hull.clone() } else { Hull::new(spec.hull.vols.iter().filter(|v| (v.cx - lx).abs() < 0.01).map(|v| v.clone().offset(0.0)).collect()) };
        let env = Env { kit, fa: cx.fa, mats: cx.mats, spec, lit: !spec.abandoned, helm: spec.flyable || cx.helm, station: cx.station, hull: &hull };
        let mut glows = Glows::default();
        let mut b = Builder { c: &mut *cx.c, meshes: &mut *cx.meshes, parent: levels[li], deck: Deck::default(), height: spec.levels[li].h, style: kit.style.clone() };
        let first_room = out.rooms.len();
        let first_lock = out.locks.len();
        lay_level(&mut b, &env, li, &mut out, &mut glows);
        decks.push(std::mem::take(&mut b.deck));
        note_windows(&hull, &glows, lx, &mut out.windows, &mut wells);
        for r in &mut out.rooms[first_room..] {
            r.min.x += lx;
            r.max.x += lx;
        }
        for l in &mut out.locks[first_lock..] {
            l.1.x += lx;
        }
    }
    // (A hull too thin for its rooms leaves you standing in space.)
    if decks.iter().all(|d| d.floors.is_empty()) {
        warn!("fleet ship {} has no rooms: its hull is too thin for its levels", spec.name);
    }
    link_lifts(spec, &levels, &out.rooms, &mut decks);
    // A station flown from its bridge: the helm is there, under the ops
    // band (the seat at an ops table elsewhere is just a seat).
    if cx.station && cx.helm {
        if let Some(bl) = out.rooms.iter().find(|r| r.kind == Kind::Bridge).map(|r| r.level) {
            if decks.get(bl).is_some_and(|d| !d.chairs.is_empty()) {
                for (li, d) in decks.iter_mut().enumerate() {
                    if li != bl {
                        d.chairs.clear();
                    }
                }
            }
        }
    }
    for &(x, r, under) in &out.overheads {
        for (li, deck) in decks.iter_mut().enumerate() {
            let lv = &spec.levels[li];
            if (lv.x - x).abs() < 0.01 && lv.y + 1.0 < under {
                deck.overheads.push((r, under - lv.y));
            }
        }
    }
    for (li, e) in levels.iter().enumerate() {
        let lx = spec.levels[li].x;
        let rooms = out.rooms.iter().filter(|r| r.level == li).map(|r| (r.kind, Rect::new(r.min.x - lx, r.min.z, r.max.x - lx, r.max.z))).collect();
        cx.c.entity(*e).insert(FleetRooms(rooms));
    }
    for (li, deck) in decks.iter().enumerate() {
        let off = Vec3::new(spec.levels[li].x, spec.levels[li].y, 0.0);
        for (f, top) in deck.floors.iter().zip(&deck.ceilings) {
            out.cuts.push((off + Vec3::new(f.min.x, 0.0, f.min.y), off + Vec3::new(f.max.x, *top, f.max.y)));
        }
    }
    for (li, deck) in decks.into_iter().enumerate() {
        cx.c.entity(levels[li]).insert(deck);
    }
    // Docking ports on each collar.
    for (k, (li, face, out_dir)) in out.locks.iter().enumerate() {
        let y = spec.levels[*li].y;
        let f = *face - Vec3::new(spec.levels[*li].x, y, 0.0);
        // (Starting just past the collar's face, so a flyable ship never
        // finds itself in its own zone.)
        let zone = if out_dir.x > 0.0 {
            (Vec3::new(f.x + 1.0, -20.0, f.z - 25.0), Vec3::new(f.x + 150.0, 20.0, f.z + 25.0))
        } else {
            (Vec3::new(f.x - 150.0, -20.0, f.z - 25.0), Vec3::new(f.x - 1.0, 20.0, f.z + 25.0))
        };
        let name = format!("{} LOCK {}", spec.name, k + 1);
        let port = cx.c.spawn((
            Name::new(name),
            Transform::default(),
            Visibility::default(),
            DockingPort { fixed: None, entry: Some((f, *out_dir)), landing: false, zone, max_speed: 15.0, accepts: vec![HullClass::Freighter], occupant: None, extra: 0.0, theirs: 0.0 },
            ChildOf(levels[*li]),
        )).id();
        out.ports.push(port);
    }
    // The hull, its lit windows, and something to bump into.
    let mut skins: Vec<_> = spec.hull.vols.iter().map(|v| super::batch::Batch::of(&v.mesh(1.0, 4.0))).collect();
    cut_wells(&wells, &skins, &mut frames, kit, &mut out.wells, &mut out.shells);
    for (v, skin) in spec.hull.vols.iter().zip(skins.iter_mut()) {
        let mut skin = std::mem::take(skin);
        skin.carve(&out.cuts);
        skin.carve_solids(&out.wells);
        let Some(mesh) = skin.build() else { continue };
        let mesh = cx.meshes.add(mesh);
        cx.c.spawn((Mesh3d(mesh), MeshMaterial3d(kit.hull.clone()), Transform::default(), HullPart, ChildOf(root)));
        for w in v.keys.windows(2) {
            let rx = w[0].rx.max(w[1].rx);
            let ylo = (w[0].cy - w[0].ry).min(w[1].cy - w[1].ry);
            let yhi = (w[0].cy + w[0].ry).max(w[1].cy + w[1].ry);
            if rx < 0.5 || w[1].z - w[0].z < 0.5 {
                continue;
            }
            let c = Vec3::new(v.cx, (ylo + yhi) * 0.5, (w[0].z + w[1].z) * 0.5);
            let h = Vec3::new(rx * 0.92, (yhi - ylo) * 0.46, (w[1].z - w[0].z) * 0.5);
            let mut boxes = vec![(c - h, c + h)];
            // An open bay collides as its walls, floor and roof: craft can
            // fly in and out of it.
            if let Some([z0, z1, floor, ceil, hw]) = v.bay {
                if (z0..=z1).contains(&c.z) {
                    let (lo, hi) = (c - h, c + h);
                    let (fl, ce, l, r) = (floor, ceil, v.cx - hw, v.cx + hw);
                    boxes = [
                        (lo, Vec3::new(l, hi.y, hi.z)),
                        (Vec3::new(r, lo.y, lo.z), hi),
                        (Vec3::new(l, lo.y, lo.z), Vec3::new(r, fl, hi.z)),
                        (Vec3::new(l, ce, lo.z), Vec3::new(r, hi.y, hi.z)),
                    ]
                    .into_iter()
                    .filter(|(a, b)| (*b - *a).min_element() > 0.05)
                    .collect();
                }
            }
            for bay in &out.bays {
                boxes = boxes.into_iter().flat_map(|bx| subtract(bx, *bay)).collect();
            }
            for (a, b) in boxes {
                let (c, h) = ((a + b) * 0.5, (b - a) * 0.5);
                cx.c.spawn((Transform::from_translation(c), crate::physics::Collider { shape: crate::physics::Shape::Box(h), owner: root }, ChildOf(root)));
            }
        }
    }
    finish(cx, root, frames, true);
    // A bridge with no glass and no screen of its own (one set back in the
    // hull, off a spine), or any Vorr or Silent bridge without one, gets a
    // screen across its forward wall: the bow camera's picture, framed.
    if !out.feed && !(cx.station && cx.helm) {
        let screens = matches!(kit.race, Race::Vorr | Race::Silent);
        let bridges: Vec<Placed> = out.rooms.iter().filter(|r| r.kind == Kind::Bridge).cloned().collect();
        for rm in bridges {
            // (Its windows: out through the side at its height and along
            // it, or out of the bow ahead of it.)
            let glass = out.windows.iter().any(|(c, o, _)| {
                let tall = (rm.min.y - 0.5..=rm.max.y + 0.5).contains(&c.y);
                let side = o.x.abs() > 0.7 && (rm.min.z - 0.5..=rm.max.z + 0.5).contains(&c.z);
                let bow = o.z < -0.7 && (rm.min.x - 1.0..=rm.max.x + 1.0).contains(&c.x) && (rm.min.z - 30.0..=rm.min.z + 0.5).contains(&c.z);
                tall && (side || bow)
            });
            if glass && !screens {
                continue;
            }
            let (y0, y1) = (rm.min.y + 0.65, (rm.max.y - 0.3).min(rm.min.y + 3.4));
            let w = (rm.max.x - rm.min.x - 0.9).min(10.0);
            if w < 1.5 || y1 - y0 < 1.0 {
                continue;
            }
            let c = Vec3::new((rm.min.x + rm.max.x) * 0.5, (y0 + y1) * 0.5, rm.min.z + 0.13);
            cx.c.spawn((
                Mesh3d(cx.meshes.add(feed_screen(w, y1 - y0))),
                MeshMaterial3d(cx.fa.feed.clone()),
                Transform::from_translation(c),
                bevy::light::NotShadowCaster,
                FeedScreen(Vec2::new(w, y1 - y0)),
                HullPart,
                ChildOf(root),
            ));
            for (o, size) in [(Vec3::Y * (y1 - y0 + 0.16) * 0.5, Vec3::new(w + 0.32, 0.16, 0.12)), (-Vec3::Y * (y1 - y0 + 0.16) * 0.5, Vec3::new(w + 0.32, 0.16, 0.12)), (Vec3::X * (w + 0.16) * 0.5, Vec3::new(0.16, y1 - y0, 0.12)), (-Vec3::X * (w + 0.16) * 0.5, Vec3::new(0.16, y1 - y0, 0.12))] {
                cx.c.spawn((Mesh3d(cx.meshes.add(Cuboid::from_size(size))), MeshMaterial3d(kit.metal.clone()), Transform::from_translation(c + o - Vec3::Z * 0.02), HullPart, ChildOf(root)));
            }
            if std::env::var_os("BTF_HELMCHECK").is_some() {
                eprintln!("BRIDGESCREEN {} at {c:.1?} {w:.1} x {:.1}", spec.name, y1 - y0);
            }
            out.feed = true;
        }
    }
    // A station's helm room gets its ops band across the forward wall: the
    // whole sky round it at a glance, from six cameras on its hull.
    if cx.station && cx.helm {
        let helm = out.rooms.iter().find(|r| r.kind == Kind::Bridge).or_else(|| out.rooms.iter().find(|r| r.kind == Kind::Ops)).or_else(|| out.rooms.iter().find(|r| r.kind == Kind::Machine)).cloned();
        if let Some(rm) = helm {
            // (Glass ahead: the band goes up over it, slim.)
            let glass = out.windows.iter().any(|(c, o, _)| o.z < -0.7 && (rm.min.x - 1.0..=rm.max.x + 1.0).contains(&c.x) && (rm.min.z - 30.0..=rm.min.z + 0.5).contains(&c.z) && (rm.min.y - 0.5..=rm.max.y + 0.5).contains(&c.y));
            ops_band(cx, kit, root, &rm, spec.name, glass);
            let (lo, hi) = spec.hull.bounds();
            // (Well off the hull, clear of anything on it: they see some
            // of the station too.)
            let (c, d) = ((lo + hi) * 0.5, 3.0 + 0.12 * (hi - lo).length());
            cx.c.entity(root).insert(OpsEyes([
                (Vec3::new(c.x, c.y, lo.z - d), Vec3::NEG_Z, Vec3::Y),
                (Vec3::new(lo.x - d, c.y, c.z), Vec3::NEG_X, Vec3::Y),
                (Vec3::new(hi.x + d, c.y, c.z), Vec3::X, Vec3::Y),
                (Vec3::new(c.x, c.y, hi.z + d), Vec3::Z, Vec3::Y),
                (Vec3::new(c.x, hi.y + d, c.z), Vec3::Y, Vec3::NEG_Z),
                (Vec3::new(c.x, lo.y - d, c.z), Vec3::NEG_Y, Vec3::NEG_Z),
            ]));
        }
    }
    if out.feed {
        // The camera: just ahead of the nose, on the centreline.
        let (lo, hi) = spec.hull.bounds();
        cx.c.entity(root).insert(FeedPoint(Vec3::new(0.0, (lo.y + hi.y) * 0.5, lo.z - 0.6)));
    }
    let _ = len;
    spawn_crew(cx, kit, spec, &out);
    out
}

/// Box `a` less box `b`: up to six boxes (none thinner than 5 cm).
fn subtract(a: (Vec3, Vec3), b: (Vec3, Vec3)) -> Vec<(Vec3, Vec3)> {
    let (lo, hi) = a;
    if b.0.cmpge(hi).any() || b.1.cmple(lo).any() {
        return vec![a];
    }
    let (blo, bhi) = (b.0.max(lo), b.1.min(hi));
    let mut v = vec![
        (lo, Vec3::new(blo.x, hi.y, hi.z)),
        (Vec3::new(bhi.x, lo.y, lo.z), hi),
        (Vec3::new(blo.x, lo.y, lo.z), Vec3::new(bhi.x, blo.y, hi.z)),
        (Vec3::new(blo.x, bhi.y, lo.z), Vec3::new(bhi.x, hi.y, hi.z)),
        (Vec3::new(blo.x, blo.y, lo.z), Vec3::new(bhi.x, bhi.y, blo.z)),
        (Vec3::new(blo.x, blo.y, bhi.z), Vec3::new(bhi.x, bhi.y, hi.z)),
    ];
    v.retain(|(p, q)| (*q - *p).min_element() > 0.05);
    v
}

/// The people aboard, at their posts: the bridge first, then round the ship.
fn spawn_crew(cx: &mut Ctx, kit: &Kit, spec: &Spec, out: &Built) {
    use crate::bazaar::Species;
    use crate::boarding::Role;
    if spec.abandoned || spec.crew == 0 {
        return;
    }
    let species = |k: usize| match kit.race {
        Race::Human => if k % 7 == 5 { Species::Tessari } else { Species::Human },
        Race::Tessari => if k % 6 == 4 { Species::Human } else { Species::Tessari },
        Race::Vorr => Species::Vorr,
        Race::Ixil => Species::Ixil,
        // The Wheelborn.
        Race::Oruun => Species::Oruun,
        Race::Ancient => Species::Silent,
        // (The sphere's own crew: whatever they are, nothing like a person.)
        Race::Silent => Species::Silent,
    };
    let rank = |r: Role| match r {
        Role::Captain | Role::Pilot => 0,
        Role::Navigator | Role::Engineer => 1,
        Role::Security | Role::Doctor | Role::Cook => 2,
        _ => 3,
    };
    let mut posts: Vec<&Post> = out.posts.iter().collect();
    posts.sort_by_key(|p| rank(p.role));
    // Keep the bridge, then take every other post so the crew spreads out.
    let mut chosen: Vec<&Post> = posts.iter().filter(|p| rank(p.role) == 0).copied().collect();
    let rest: Vec<&Post> = posts.iter().filter(|p| rank(p.role) > 0).copied().collect();
    let step = (rest.len() as f32 / (spec.crew.saturating_sub(chosen.len()).max(1)) as f32).max(1.0);
    let mut i = 0.0;
    while (i as usize) < rest.len() && chosen.len() < spec.crew {
        chosen.push(rest[i as usize]);
        i += step;
    }
    for (k, p) in chosen.into_iter().enumerate() {
        if std::env::var("BTF_POSTS").is_ok_and(|v| v == spec.name) {
            println!("POST {} level {} {:?} at {:?} yaw {:.2}", spec.name, p.level, p.role.title(), p.at, p.yaw);
        }
        // Shopkeepers and residents: anyone at all (a station is a crossroads),
        // mostly its own people. (Never the Silent.)
        let townsfolk = matches!(p.role, Role::Vendor | Role::Resident);
        let sp = if townsfolk {
            let h = crate::textures::hash3(spec.seed as i32, k as i32, 77, 5);
            if h < 0.55 { species(k) } else { [Species::Human, Species::Tessari, Species::Vorr, Species::Ixil, Species::Oruun][((h - 0.55) / 0.45 * 5.0) as usize % 5] }
        } else {
            species(k)
        };
        let who = crate::bazaar::spawn_person(cx.c, cx.meshes, cx.materials, out.levels[p.level], sp, p.at, p.yaw, spec.seed as i32 * 37 + k as i32);
        let blurb = match p.role {
            Role::Vendor => "Behind the counter. Happy to sell you something.",
            Role::Resident => "Lives here. Out and about.",
            _ => "Ship's crew, going about their work.",
        };
        cx.c.entity(who).insert((p.role, crate::gear::Scannable::new(p.role.title(), blurb, 1.2)));
        // (The Ixil don't sit: they stand at their posts.)
        let seated = p.seated && sp != Species::Ixil;
        if seated {
            cx.c.entity(who).insert(crate::boarding::Seated);
        }
        if p.role == Role::Pilot {
            cx.c.entity(who).insert(crate::boarding::AtConsole);
        }
        // Some of the crew don't stay put: off round the ship now and then,
        // and back to their post.
        // (Residents are out walking more often than not.)
        let roam = (spec.seed as usize + k * 5) % 3 == 0 || (p.role == Role::Resident && k % 3 != 1);
        if roam && !seated && rank(p.role) > 0 && kit.race != Race::Silent {
            cx.c.entity(who).insert(crate::wander::Walker::crew(p.at, p.yaw, spec.seed.wrapping_mul(31).wrapping_add(k as u32)));
        }
    }
    // And the droids that keep it running: more on a bigger ship.
    if kit.race == Race::Silent || out.posts.is_empty() {
        return;
    }
    let n = (1 + out.rooms.len() / 7).min(4);
    let glow = match kit.race {
        Race::Human => Color::srgb(0.3, 0.8, 1.0),
        Race::Tessari => Color::srgb(1.0, 0.8, 0.35),
        Race::Vorr => Color::srgb(1.0, 0.35, 0.15),
        Race::Ixil => Color::srgb(0.4, 1.0, 0.5),
        Race::Oruun => Color::srgb(0.75, 0.5, 1.0),
        _ => Color::srgb(0.6, 0.9, 1.0),
    };
    for d in 0..n {
        let p = &out.posts[(d * 7 + spec.seed as usize) % out.posts.len()];
        let kind = match (spec.seed as usize + d) % 3 {
            0 => crate::wander::DroidKind::Trundle,
            1 => crate::wander::DroidKind::Column,
            _ => crate::wander::DroidKind::Sweeper,
        };
        let at = p.at + Vec3::new(0.6, 0.0, 0.6) * if d % 2 == 0 { 1.0 } else { -1.0 };
        crate::wander::spawn_droid(cx.c, cx.meshes, cx.materials, out.levels[p.level], Vec3::new(at.x, 0.0, at.z), kind, kit.hull.clone(), kit.metal.clone(), glow, spec.seed.wrapping_mul(97).wrapping_add(d as u32));
    }
}

/// Spawns batched exterior parts under `root`.
pub(crate) fn finish(cx: &mut Ctx, root: Entity, batches: Batches, shadows: bool) {
    for (mat, b) in batches.list {
        if let Some(mesh) = b.build() {
            let h = cx.meshes.add(mesh);
            let e = cx.c.spawn((Mesh3d(h), MeshMaterial3d(mat), Transform::default(), HullPart, ChildOf(root))).id();
            if !shadows {
                cx.c.entity(e).insert(NotShadowCaster);
            }
        }
    }
}

/// Where a ship's bow camera sits (ship space), feeding its cockpit screens.
#[derive(Component, Clone, Copy)]
pub struct FeedPoint(pub Vec3);

/// A window's well, from the room's wall out through the hull.
pub enum Well {
    /// side, z0, z1, y0, y1, |x| of the wall, deck's x offset
    Side(f32, f32, f32, f32, f32, f32, f32),
    /// x0, x1, y0, y1, z of the wall, deck's x offset
    Bow(f32, f32, f32, f32, f32, f32),
}

/// Records each window's well (and where it meets the hull, roughly, for the
/// greebles to keep clear of).
fn note_windows(hull: &Hull, glows: &Glows, lx: f32, out: &mut Vec<(Vec3, Vec3, Vec2)>, wells: &mut Vec<Well>) {
    let off = Vec3::X * lx;
    for &(s, z0, z1, y0, y1, wx) in &glows.side {
        let (zc, yc) = ((z0 + z1) * 0.5, (y0 + y1) * 0.5);
        out.push((off + Vec3::new(s * hull.skin_x(zc, yc).max(wx), yc, zc), Vec3::X * s, Vec2::new(z1 - z0, y1 - y0) * 0.5));
        wells.push(Well::Side(s, z0, z1, y0, y1, wx, lx));
    }
    for &(x0, x1, y0, y1, zw) in &glows.bow {
        let (xc, yc) = ((x0 + x1) * 0.5, (y0 + y1) * 0.5);
        out.push((off + Vec3::new(xc, yc, hull.bow_z(xc, yc, zw).min(zw)), Vec3::NEG_Z, Vec2::new(x1 - x0, y1 - y0) * 0.5));
        wells.push(Well::Bow(x0, x1, y0, y1, zw, lx));
    }
}

/// Every window is a real hole: the one in the room's wall, and a lined
/// well from it out through the hull (found by casting rays at the skin),
/// flaring as it goes, so the glass on the hull is bigger than the window
/// and you see more through it. The skin is cut away exactly along the
/// well's four flared sides (`wells`: the glass sits right where the skin
/// was, so it meets it with no gap), and anything stuck on the skin over the
/// glass is cut away too, close to the skin (`shells`), while anything
/// standing further out is left whole: if it's in the way, you see it.
fn cut_wells(wells: &[Well], skins: &[super::batch::Batch], lining: &mut Batches, kit: &Kit, solids: &mut Vec<Solid>, shells: &mut Vec<Solid>) {
    const LIP: f32 = 0.05;
    const STEP: f32 = 0.15;
    // The window's rectangle on the wall: its corner, the two edges, and
    // the way out.
    let rect = |w: &Well| match *w {
        Well::Side(s, z0, z1, y0, y1, wx, lx) => (Vec3::new(lx + s * wx, y0, z0), Vec3::Z * (z1 - z0), Vec3::Y * (y1 - y0), Vec3::X * s),
        Well::Bow(x0, x1, y0, y1, zw, lx) => (Vec3::new(lx + x0, y0, zw), Vec3::X * (x1 - x0), Vec3::Y * (y1 - y0), Vec3::NEG_Z),
    };
    let rects: Vec<_> = wells.iter().map(rect).collect();
    // How near the next window out of the same wall comes (a flared well
    // may grow at most half way to it, less a frame of hull between).
    let room = |k: usize| -> f32 {
        let (o, eu, ev, out) = rects[k];
        let (hu, hv) = (eu.normalize_or(Vec3::Z), ev.normalize_or(Vec3::Y));
        let (u0, u1, v0, v1) = (o.dot(hu), o.dot(hu) + eu.length(), o.dot(hv), o.dot(hv) + ev.length());
        let mut gap = f32::INFINITY;
        for (j, &(oj, euj, evj, outj)) in rects.iter().enumerate() {
            if j == k || outj.dot(out) < 0.99 || (oj - o).dot(out).abs() > 3.0 {
                continue;
            }
            let (a0, a1) = (oj.dot(hu).min((oj + euj).dot(hu)), oj.dot(hu).max((oj + euj).dot(hu)));
            let (b0, b1) = (oj.dot(hv).min((oj + evj).dot(hv)), oj.dot(hv).max((oj + evj).dot(hv)));
            let gu = (a0 - u1).max(u0 - a1);
            let gv = (b0 - v1).max(v0 - b1);
            gap = gap.min(gu.max(gv));
        }
        gap
    };
    for wk in 0..wells.len() {
        let (o, eu, ev, out) = rects[wk];
        let room = room(wk);
        let reach = 24.0;
        let (lo, hi) = {
            // (Wide enough for the flared lines below too.)
            let a = o.min(o + eu + ev).min(o + out * reach);
            let b = o.max(o + eu + ev).max(o + eu + ev + out * reach);
            (a - Vec3::splat(2.7), b + Vec3::splat(2.7))
        };
        let near: Vec<(usize, Vec<usize>)> = skins.iter().enumerate().map(|(i, s)| (i, s.tris_in(lo, hi))).filter(|(_, t)| !t.is_empty()).collect();
        // Depth to the skin from a point on the wall (none: no hull there).
        let depth = |p: Vec3| -> f32 {
            near.iter().filter_map(|(i, t)| skins[*i].ray(p - out * 0.01, out, reach, t)).fold(f32::INFINITY, f32::min)
        };
        let (nu, nv) = ((eu.length() / STEP).ceil().max(1.0) as usize, (ev.length() / STEP).ceil().max(1.0) as usize);
        let at = |i: usize, j: usize| o + eu * (i as f32 / nu as f32) + ev * (j as f32 / nv as f32);
        let mut far = 0.0f32;
        let mut any = false;
        for i in 0..=nu {
            for j in 0..=nv {
                let d = depth(at(i, j));
                if d.is_finite() {
                    far = far.max(d);
                    any = true;
                }
            }
        }
        if !any || far < 0.03 {
            continue;
        }
        let (eh, vh) = (eu.length() * 0.5, ev.length() * 0.5);
        let c = o + (eu + ev) * 0.5;
        let (hu, hv) = (eu / (2.0 * eh), ev / (2.0 * vh));
        // -1..1 across the window each way.
        let uv_of = |p: Vec3| -> (f32, f32) {
            let q = p - c;
            ((q.dot(hu) / eh).clamp(-1.0, 1.0), (q.dot(hv) / vh).clamp(-1.0, 1.0))
        };
        let way_f = |p: Vec3, flare: f32| -> Vec3 {
            let (lu, lv) = uv_of(p);
            out + hu * lu * flare + hv * lv * flare
        };
        // Every sample's depth out to the skin (along `out`) down the line
        // flared by `flare` (a line that misses the hull: none).
        let grid_of = |flare: f32| -> Vec<Vec<f32>> {
            (0..=nu)
                .map(|i| {
                    (0..=nv)
                        .map(|j| {
                            let p = at(i, j);
                            let d = way_f(p, flare);
                            let len = d.length();
                            near.iter().filter_map(|(k, t)| skins[*k].ray(p - out * 0.01, d / len, reach * len, t)).fold(f32::INFINITY, f32::min) / len
                        })
                        .collect()
                })
                .collect()
        };
        // How squarely the glass round the window's edge faces out (the
        // least, over the border): flared too far, it wraps round onto the
        // hull's flanks, and there's no hull left round it.
        let facing = |g: &Vec<Vec<f32>>, flare: f32| -> f32 {
            let pt = |i: usize, j: usize| {
                let p = at(i, j);
                let d = g[i][j];
                if d.is_finite() { Some(p + way_f(p, flare) * d) } else { None }
            };
            let mut least = 1.0f32;
            for i in 0..nu {
                for j in 0..nv {
                    if i != 0 && j != 0 && i != nu - 1 && j != nv - 1 {
                        continue;
                    }
                    let (Some(a), Some(b), Some(cc)) = (pt(i, j), pt(i + 1, j), pt(i, j + 1)) else { continue };
                    let n = (b - a).cross(cc - a).normalize_or_zero();
                    least = least.min(n.dot(out).abs());
                }
            }
            least
        };
        // The flare: up to 0.6 m a side for every metre out, never more
        // than 2 m a side in all, and less if that would wrap the glass
        // round the hull (a frame of hull is always left round it).
        let straight = grid_of(0.0);
        let base = facing(&straight, 0.0).min(0.6);
        // (Nor into the next window's glass: half way to it, less a frame.)
        let full = (2.0 / far).min(0.6).min(((room * 0.5 - 0.25) / far).max(0.0));
        let (flare, grid) = [1.0f32, 0.6, 0.35, 0.15]
            .iter()
            .map(|k| full * k)
            .find_map(|f| {
                let g = grid_of(f);
                (facing(&g, f) >= base - 1e-3).then_some((f, g))
            })
            .unwrap_or((0.0, straight));
        let way = |p: Vec3| way_f(p, flare);
        let far = grid.iter().flatten().filter(|d| d.is_finite()).fold(far, |a, &d| a.max(d));
        // The part of the well between `d0` and `d1` out from the wall, over
        // the window's `u0..u1`, `v0..v1` (each -1..1): four flared sides
        // (each flat: a side's lines all lean the same way) and two caps.
        let part = |u0: f32, u1: f32, v0: f32, v1: f32, d0: f32, d1: f32| -> Solid {
            let mut planes = Vec::new();
            for (u, sgn) in [(u0, 1.0f32), (u1, -1.0)] {
                let n = hv.cross(out + hu * u * flare).normalize();
                let n = if n.dot(hu) * sgn < 0.0 { -n } else { n };
                planes.push((n, n.dot(c + hu * u * eh)));
            }
            for (v, sgn) in [(v0, 1.0f32), (v1, -1.0)] {
                let n = hu.cross(out + hv * v * flare).normalize();
                let n = if n.dot(hv) * sgn < 0.0 { -n } else { n };
                planes.push((n, n.dot(c + hv * v * vh)));
            }
            planes.push((out, out.dot(o) + d0));
            planes.push((-out, -(out.dot(o) + d1)));
            let (mut a, mut b) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
            for u in [u0, u1] {
                for v in [v0, v1] {
                    for d in [d0, d1] {
                        let p = c + hu * u * (eh + d * flare) + hv * v * (vh + d * flare) + out * d;
                        a = a.min(p);
                        b = b.max(p);
                    }
                }
            }
            Solid { lo: a - Vec3::splat(0.01), hi: b + Vec3::splat(0.01), planes }
        };
        solids.push(part(-1.0, 1.0, -1.0, 1.0, 0.0, far + 0.3));
        // Close to the skin, a cell at a time.
        let (cu, cv) = (((eh * 2.0) / 1.2).ceil().max(1.0) as usize, ((vh * 2.0) / 1.2).ceil().max(1.0) as usize);
        for a in 0..cu {
            for b in 0..cv {
                let (i0, i1) = (a * nu / cu, (a + 1) * nu / cu);
                let (j0, j1) = (b * nv / cv, (b + 1) * nv / cv);
                let (mut dmin, mut dmax) = (f32::INFINITY, 0.0f32);
                for row in &grid[i0..=i1] {
                    for &d in &row[j0..=j1] {
                        if d.is_finite() {
                            dmin = dmin.min(d);
                            dmax = dmax.max(d);
                        }
                    }
                }
                if dmin.is_finite() {
                    let f = |k: usize, n: usize| k as f32 / n as f32 * 2.0 - 1.0;
                    shells.push(part(f(i0, nu), f(i1, nu), f(j0, nv), f(j1, nv), (dmin - 0.45).max(0.0), dmax + 0.45));
                }
            }
        }
        // Where the line from a wall sample meets the skin (plus `lip`); a
        // flared line that misses the hull falls back to the straight one.
        let skin_at = |i: usize, j: usize, lip: f32| -> Vec3 {
            let p = at(i, j);
            let d = grid[i][j];
            if d.is_finite() {
                return p + way(p) * (d + lip);
            }
            let d = depth(p);
            p + out * if d.is_finite() { d + lip } else { 0.0 }
        };
        // The lining: four strips, each from the wall to the skin.
        let lin = lining.get(&kit.hull_dark);
        let edges: [Vec<(usize, usize)>; 4] = [(0..=nu).map(|i| (i, 0)).collect(), (0..=nu).map(|i| (i, nv)).collect(), (0..=nv).map(|j| (0, j)).collect(), (0..=nv).map(|j| (nu, j)).collect()];
        for e in &edges {
            for k in 0..e.len() - 1 {
                let ((i0, j0), (i1, j1)) = (e[k], e[k + 1]);
                lin.quad4([at(i0, j0), at(i1, j1), skin_at(i1, j1, LIP), skin_at(i0, j0, LIP)]);
            }
        }
        // The outer pane: glass laid over the well's mouth right where the
        // skin was, following its curve, so the hull reads as glazed (not
        // holed) and nothing floats.
        // One smooth sheet (shaded smooth across it, not pane by pane).
        let sheet: Vec<Vec<Vec3>> = (0..=nu).map(|i| (0..=nv).map(|j| skin_at(i, j, 0.0)).collect()).collect();
        lining.get(&kit.outer_pane).sheet(&sheet, Some(out));
    }
}

struct SegGeo {
    za: f32,
    zb: f32,
    ext_f: f32,
    ext_b: f32,
    walk: bool,
}

fn lay_level(b: &mut Builder, env: &Env, li: usize, out: &mut Built, glows: &mut Glows) {
    let lv = &env.spec.levels[li];
    let mut z = lv.z0;
    let mut geos = Vec::new();
    for (len, seg) in &lv.segs {
        let (za, zb) = (z, z + len);
        z = zb;
        b.height = lv.h;
        let g = match seg {
            Seg::Spine(port, stbd) => {
                // Signs hung along it, saying which way things are (one
                // in the middle; a long run gets one near each end).
                if zb - za > 18.0 {
                    super::signs::guide_post(b, env, li, za + (zb - za) * 0.25);
                    super::signs::guide_post(b, env, li, za + (zb - za) * 0.75);
                } else if zb - za > 4.0 {
                    super::signs::guide_post(b, env, li, (za + zb) * 0.5);
                }
                spine(b, env, li, za, zb, port, stbd, out, glows)
            }
            Seg::Hall(room) => hall(b, env, li, za, zb, room, out, glows),
            Seg::Void => void(b, env, li, za, zb, out),
            Seg::Solid => SegGeo { za, zb, ext_f: 0.0, ext_b: 0.0, walk: false },
        };
        geos.push(g);
    }
    // Bulkheads between segments (and closing each end).
    b.height = lv.h;
    let m = env.mats;
    for i in 0..=geos.len() {
        let zb = if i < geos.len() { geos[i].za } else { geos[i - 1].zb };
        let left = i.checked_sub(1).map(|j| &geos[j]);
        let right = geos.get(i);
        let ext = left.map_or(0.0, |g| g.ext_b).max(right.map_or(0.0, |g| g.ext_f));
        if ext <= 0.0 {
            continue;
        }
        let through = left.is_some_and(|g| g.walk) && right.is_some_and(|g| g.walk);
        let mut ops = Vec::new();
        if through {
            let dw = if env.kit.race == Race::Ancient { 2.2 } else { (lv.cw * 0.6).clamp(0.6, 1.0) };
            ops.push(door_for(env.kit, -dw, dw));
            if env.kit.doors == Doors::Blast {
                blast_frame(b, env.kit, Vec3::new(0.0, 0.0, zb), true, dw);
            }
            // Over a door into a hall, on the side you come from, its sign
            // (only over a plain door: an arch rises too high to have wall
            // over it).
            let y = if env.kit.doors == Doors::Blast { 2.62 } else { 2.48 };
            if env.kit.doors != Doors::Arch && y + 0.26 < lv.h {
                for (seg, out) in [(lv.segs.get(i), Vec3::NEG_Z), (i.checked_sub(1).and_then(|j| lv.segs.get(j)), Vec3::Z)] {
                    if let Some((_, Seg::Hall(r))) = seg {
                        super::signs::sign(b, env, r.kind, Vec3::new(0.0, y, zb), out);
                    }
                }
            }
        }
        let deck_mouth = i == 0 && matches!(lv.segs.first(), Some((_, Seg::Hall(r))) if r.kind == Kind::FlightDeck);
        if deck_mouth {
            // A flight deck's bow is its mouth: open to space behind a
            // pressure field, the hull cut away in front of it, nothing in
            // the way of a craft going out.
            let top = lv.h - 0.3;
            ops.push(crate::ship::arch_at(-ext + 0.25, ext - 0.25, 0.0, top));
            out.cuts.push((Vec3::new(lv.x - ext + 0.25, lv.y, zb - 6.0), Vec3::new(lv.x + ext - 0.25, lv.y + top, zb + 0.1)));
            let len = lv.segs.first().map_or(0.0, |(l, _)| *l);
            out.mouths.push((li, Vec3::new(-ext, 0.0, zb), Vec3::new(ext, lv.h, zb + len), Vec3::NEG_Z));
        } else if i == 0 && lv.bow_win && (matches!(env.kit.race, Race::Vorr | Race::Silent) || deep_bow(env, lv, zb)) {
            // The Vorr don't put glass in their bows: a wall-wide screen
            // shows what the cameras out there see, in a heavy frame. Nor
            // does anyone whose bridge is deep in the hull, the nose far out
            // in front of it (the Ancients' great ships): there'd be nothing
            // to see through a window but the inside of the hull.
            let (y0, y1) = (0.65, lv.h - 0.3);
            let w = 2.0 * ext - 0.9;
            // (Clear of the wall's face: walls are 0.2 thick, on the line.)
            let c = Vec3::new(0.0, (y0 + y1) * 0.5, zb + 0.13);
            let e = b.mesh(feed_screen(w, y1 - y0), &env.fa.feed, Transform::from_translation(c));
            b.c.entity(e).insert((bevy::light::NotShadowCaster, FeedScreen(Vec2::new(w, y1 - y0))));
            for (o, size) in [(Vec3::Y * (y1 - y0 + 0.16) * 0.5, Vec3::new(w + 0.32, 0.16, 0.12)), (-Vec3::Y * (y1 - y0 + 0.16) * 0.5, Vec3::new(w + 0.32, 0.16, 0.12)), (Vec3::X * (w + 0.16) * 0.5, Vec3::new(0.16, y1 - y0, 0.12)), (-Vec3::X * (w + 0.16) * 0.5, Vec3::new(0.16, y1 - y0, 0.12))] {
                b.mesh(Cuboid::from_size(size), &env.kit.metal, Transform::from_translation(c + o - Vec3::Z * 0.02));
            }
            out.feed = true;
        } else if i == 0 && lv.bow_win {
            // (From just over the low forward console, so the helm sees
            // out of the window more than it sees the console.)
            let wy0 = if env.kit.race == Race::Vorr { 1.5 } else { 0.6 };
            let wy1 = if env.kit.race == Race::Vorr { 1.8 } else { lv.h - 0.35 };
            // (An odd number of panes: no mullion dead ahead of the helm.)
            let mut n = ((2.0 * ext - 1.0) / 1.6).floor().max(1.0) as i32;
            if n % 2 == 0 {
                n += 1;
            }
            if lv.bow_one {
                n = 1;
            }
            let span = (2.0 * ext - 1.0) / n as f32;
            for k in 0..n {
                let a = -ext + 0.5 + k as f32 * span + 0.08;
                ops.push(window(a, a + span - 0.16, wy0, wy1));
            }
            glows.bow.push((-ext + 0.5, ext - 0.5, lv.y + wy0, lv.y + wy1, zb));
        }
        b.wall_x(zb, -ext, ext, &ops, m);
    }
}

#[allow(clippy::too_many_arguments)]
fn spine(b: &mut Builder, env: &Env, li: usize, za: f32, zb: f32, port: &[crate::fleet::plan::Room], stbd: &[Room], out: &mut Built, glows: &mut Glows) -> SegGeo {
    let lv = &env.spec.levels[li];
    let (y, h, cw) = (lv.y, lv.h, lv.cw);
    let kit = env.kit;
    let m = env.mats;
    b.room(-cw, cw, za, zb, m);
    let mut cdoors: Vec<(f32, f32)> = Vec::new();
    let mut ext_f = cw;
    let mut ext_b = cw;
    for s in [-1.0f32, 1.0] {
        let rooms = if s < 0.0 { port } else { stbd };
        let mut openings = Vec::new();
        let mut v = za;
        let mut prev: Option<f32> = None;
        for (i, rm) in rooms.iter().enumerate() {
            let last = i == rooms.len() - 1;
            let z0 = v;
            let z1 = if last { zb } else { (v + rm.len).min(zb) };
            v = z1;
            if z1 - z0 < 1.8 {
                continue;
            }
            let usable = env.hull.usable(z0, z1, y, y + h, MARGIN);
            let outer = usable.min(lv.wmax);
            let reaches = usable <= lv.wmax + 0.01;
            if outer < cw + 1.6 {
                // Too tight here: a blank wall (and structure) instead.
                if i > 0 {
                    if let Some(p) = prev {
                        if p > cw {
                            let (a, bb) = (s * cw, s * p);
                            b.wall_x(z0, a.min(bb), a.max(bb), &[], m);
                        }
                    }
                }
                prev = Some(cw);
                continue;
            }
            if i > 0 {
                let px = prev.unwrap_or(cw).max(outer);
                let (a, bb) = (s * cw, s * px);
                b.wall_x(z0, a.min(bb), a.max(bb), &[], m);
            }
            prev = Some(outer);
            if i == 0 {
                ext_f = ext_f.max(outer);
            }
            if last {
                ext_b = ext_b.max(outer);
            }
            let (x0, x1) = ((s * cw).min(s * outer), (s * cw).max(s * outer));
            let zc = (z0 + z1) * 0.5;
            let mut geo = Geo { x0, x1, z0, z1, h, side: s, doors: Vec::new(), windows: rm.win && reaches, level: li, seed: env.spec.seed.wrapping_add((li as u32) * 977 + (z0 * 13.0) as u32 + if s > 0.0 { 5 } else { 0 }) };
            // Its door onto the corridor (stairs: at the foot, or the landing).
            let door_z = match rm.kind {
                Kind::Stairs => Some(z0 + 0.8),
                Kind::StairsTop => Some(stair_top(z0, stair_rise(env.spec, li, false)) + 0.8),
                _ if rm.door => Some(zc),
                _ => None,
            };
            if let Some(dz) = door_z {
                cdoors.push((s, dz));
                openings.push(door_for(kit, dz - dhalf(kit), dz + dhalf(kit)));
                geo.doors.push(Vec2::new(s * cw, dz));
                // A sign beside it, on the corridor side, at eye height.
                let (size, eye) = if kit.race == crate::fleet::kit::Race::Ancient { (1.1, 2.8) } else { (0.42, 1.6) };
                let off = dhalf(kit) + 0.3 + size * 0.5;
                let along = if dz + off + size * 0.5 < z1 - 0.1 { Some(dz + off) } else if dz - off - size * 0.5 > z0 + 0.1 { Some(dz - off) } else { None };
                if let Some(sz) = along {
                    super::signs::sign(b, env, rm.kind, Vec3::new(s * cw, eye, sz), Vec3::X * -s);
                }
                if kit.doors == Doors::Blast {
                    blast_frame(b, kit, Vec3::new(s * cw, 0.0, dz), false, 0.6);
                }
            }
            match rm.kind {
                Kind::Stairs => stairs_lower(b, env, li, &geo, cw),
                Kind::StairsTop => stairs_upper(b, env, li, &geo, cw),
                _ => b.room(x0, x1, z0, z1, m),
            }
            // The outer wall: windows, or an airlock out to a docking collar.
            let mut ops = Vec::new();
            let lock_z = zc;
            if rm.lock != 0 {
                ops.push(airlock(lock_z - 0.7, lock_z + 0.7, s));
                geo.doors.push(Vec2::new(s * outer, lock_z));
                // The airlock's sign, inside, beside it.
                if lock_z + 1.45 < z1 - 0.1 {
                    super::signs::sign(b, env, Kind::Airlock, Vec3::new(s * outer, 1.6, lock_z + 1.2), Vec3::X * -s);
                }
            }
            if rm.link > 0.0 {
                ops.push(passage_door(kit, lock_z - 0.6, lock_z + 0.6));
                geo.doors.push(Vec2::new(s * outer, lock_z));
            }
            let avoid = if rm.lock != 0 || rm.link > 0.0 { Some(lock_z) } else { None };
            if geo.windows && !matches!(rm.kind, Kind::Stairs | Kind::StairsTop | Kind::Lift) {
                for (a, bb, wy0, wy1) in window_runs(kit, z0, z1, avoid, h) {
                    ops.push(window(a, bb, wy0, wy1));
                    glows.side.push((s, a, bb, y + wy0, y + wy1, outer));
                }
            }
            b.wall_z(s * outer, z0, z1, &ops, m);
            if rm.lock != 0 {
                collar(b, env, li, s, outer, lock_z, out);
            }
            if rm.link > 0.0 {
                passage(b, env, s * outer, s * rm.link, lock_z);
            }
            furnish::room(b, env, rm.kind, &geo, out);
            out.rooms.push(Placed { level: li, kind: rm.kind, min: Vec3::new(x0, y, z0), max: Vec3::new(x1, y + h, z1), side: s });
        }
        b.wall_z(s * cw, za, zb, &openings, m);
    }
    furnish::corridor(b, env, cw, za, zb, h, &cdoors);
    SegGeo { za, zb, ext_f, ext_b, walk: true }
}

/// Where along a run of outer wall the windows go: (from, to, bottom, top).
fn window_runs(kit: &Kit, z0: f32, z1: f32, avoid: Option<f32>, h: f32) -> Vec<(f32, f32, f32, f32)> {
    let (w, pitch, y0, y1) = match kit.race {
        Race::Human => (1.2, 2.2, 1.0, 2.0),
        Race::Tessari => (1.6, 2.4, 0.5, (h - 0.5).min(2.9)),
        Race::Vorr => (0.9, 3.0, 1.55, 1.8),
        Race::Ixil => (1.0, 3.2, 1.1, 2.1),
        Race::Oruun => (0.8, 1.6, 1.1, 1.8),
        Race::Ancient => (2.5, 6.0, 2.0, (h - 2.0).max(3.0)),
        Race::Silent => (0.8, 3.0, 1.2, 1.9),
    };
    let mut v = Vec::new();
    let n = ((z1 - z0 - 0.8) / pitch).floor().max(0.0) as i32;
    if n == 0 {
        return v;
    }
    let start = (z0 + z1) * 0.5 - (n as f32 - 1.0) * pitch * 0.5;
    for k in 0..n {
        let c = start + k as f32 * pitch;
        let (a, b) = (c - w * 0.5, c + w * 0.5);
        if a < z0 + 0.35 || b > z1 - 0.35 {
            continue;
        }
        if avoid.is_some_and(|z| (a - 1.0..b + 1.0).contains(&z)) {
            continue;
        }
        v.push((a, b, y0, y1));
    }
    v
}

/// The collar: from the airlock in the outer wall out past the hull, far
/// enough that a ship docked there clears the hull.
fn collar(b: &mut Builder, env: &Env, li: usize, s: f32, outer: f32, z: f32, out: &mut Built) {
    let y = env.spec.levels[li].y;
    let reach = env.hull.extent(z - 15.0, z + 15.0, y - 3.0, y + 7.0);
    // (A craft you fly needs only a short one: the big ship's collar
    // reaches out to it; and one parked on a flight deck must fit there.)
    let face_x = reach + if env.spec.flyable { 1.2 } else { 3.4 };
    let len = (face_x - outer).max(0.8);
    if std::env::var_os("BTF_COLLARCHECK").is_some() {
        let lx = env.spec.levels[li].x;
        for v in env.hull.vols.iter().filter(|v| v.cx != 0.0) {
            let mut t = outer;
            while t <= face_x + 6.0 {
                let px = lx + s * t;
                if (px - v.cx).abs() < v.half_width(z, y + 1.2) {
                    eprintln!("COLLARCHECK {} level {li} z {z:.1} side {s} hits body at x {:.1}", env.spec.name, v.cx);
                    break;
                }
                t += 0.5;
            }
        }
    }
    let idx = b.deck.airlocks.len() - 1;
    let face = b.collar_scope(idx, len, env.mats);
    out.locks.push((li, face + Vec3::Y * y, Vec3::X * s));
}

/// A pressurised passage from a doorway at x = `a` out to x = `b` (an
/// arch through a strut into a neighbouring body).
fn passage(b: &mut Builder, env: &Env, a: f32, bx: f32, z: f32) {
    let (x0, x1) = (a.min(bx), a.max(bx));
    let k = env.kit;
    let (hw, top) = (0.75, 2.4);
    b.deck.floors.push(Rect::new(x0 - 0.1, z - hw, x1 + 0.1, z + hw));
    b.deck.ceilings.push(top);
    b.boxed(Vec3::new(x0, -0.12, z - hw), Vec3::new(x1, 0.0, z + hw), &k.style.floor, 2.0);
    b.boxed(Vec3::new(x0, top, z - hw - 0.15), Vec3::new(x1, top + 0.15, z + hw + 0.15), &k.style.ceiling, 2.0);
    for sg in [-1.0f32, 1.0] {
        b.solid(Vec3::new(x0 + 0.1, -0.12, z + sg * hw).min(Vec3::new(x1 - 0.1, top, z + sg * (hw + 0.15))), Vec3::new(x0 + 0.1, -0.12, z + sg * hw).max(Vec3::new(x1 - 0.1, top, z + sg * (hw + 0.15))), &k.style.wall, 2.0);
    }
    if env.lit {
        let e = b.boxed(Vec3::new(x0 + 0.3, top - 0.04, z - 0.1), Vec3::new(x1 - 0.3, top, z + 0.1), &k.strip, 1.0);
        b.c.entity(e).insert(NotShadowCaster);
        b.point_light(Vec3::new((x0 + x1) * 0.5, top - 0.3, z), k.light, k.lumens * 0.3, (x1 - x0) * 0.6 + 2.0, false);
    }
}

/// A full-width room (or a tall atrium spanning levels).
#[allow(clippy::too_many_arguments)]
fn hall(b: &mut Builder, env: &Env, li: usize, za: f32, zb: f32, rm: &Room, out: &mut Built, glows: &mut Glows) -> SegGeo {
    let lv = &env.spec.levels[li];
    let levels = &env.spec.levels;
    let y = lv.y;
    let top_level = (li + rm.tall as usize).min(levels.len() - 1);
    let top = levels[top_level].y + levels[top_level].h - y;
    let w = env.hull.usable(za, zb, y, y + top, MARGIN).min(lv.hmax);
    let m = env.mats;
    if w < 1.6 {
        return SegGeo { za, zb, ext_f: 0.0, ext_b: 0.0, walk: false };
    }
    let reaches = env.hull.usable(za, zb, y, y + top, MARGIN) <= lv.hmax + 0.01;
    b.height = top;
    b.room(-w, w, za, zb, m);
    let mut geo = Geo { x0: -w, x1: w, z0: za, z1: zb, h: top, side: 0.0, doors: vec![Vec2::new(0.0, za), Vec2::new(0.0, zb)], windows: rm.win && reaches, level: li, seed: env.spec.seed.wrapping_add(li as u32 * 31 + (za * 7.0) as u32) };
    let zc = (za + zb) * 0.5;
    // Side walls, one band per level spanned (each band its own windows).
    for s in [-1.0f32, 1.0] {
        let locked = rm.lock == 2 || rm.lock as f32 == s;
        for k in li..=top_level {
            let off = levels[k].y - y;
            let band_top = if k == top_level { top } else { levels[k + 1].y - y };
            let mut ops = Vec::new();
            if k == li && locked {
                ops.push(airlock(zc - 0.7, zc + 0.7, s));
                geo.doors.push(Vec2::new(s * w, zc));
            }
            if rm.mouth as f32 == s {
                let (a, bb) = (za + 2.0, zb - 2.0);
                let y1 = if k == top_level { top - 0.6 - off } else { band_top - off };
                ops.push(crate::ship::arch_at(a, bb, 0.0, y1));
            }
            if k == li {
                for (gs, gz) in &rm.gates {
                    if *gs as f32 == s {
                        ops.push(passage_door(env.kit, gz - 0.6, gz + 0.6));
                        geo.doors.push(Vec2::new(s * w, *gz));
                    }
                }
            }
            if geo.windows {
                for (a, bb, wy0, wy1) in window_runs(env.kit, za, zb, if k == li && locked { Some(zc) } else { None }, levels[k].h) {
                    ops.push(window(a, bb, wy0, wy1));
                    glows.side.push((s, a, bb, y + off + wy0, y + off + wy1, w));
                }
            }
            b.height = band_top - off;
            let x = s * w;
            b.wall(za, zb, &ops, m, move |u, yy, ww| Vec3::new(x + ww, yy + off, u));
            if k == li && locked {
                collar(b, env, li, s, w, zc, out);
            }
        }
    }
    if rm.mouth != 0 {
        mouth(b, env, li, s_of(rm.mouth), w, za + 2.0, zb - 2.0, top - 0.6, out);
        out.mouths.push((li, Vec3::new(-w, 0.0, za), Vec3::new(w, top, zb), Vec3::X * s_of(rm.mouth)));
    }
    // Fill between the levels' own bulkheads, fore and aft.
    if top_level > li {
        for k in li..top_level {
            let a = levels[k].y + levels[k].h - y;
            let bb = levels[k + 1].y - y;
            for zz in [za, zb] {
                b.boxed(Vec3::new(-w - 0.1, a, zz - 0.1), Vec3::new(w + 0.1, bb, zz + 0.1), &env.kit.style.wall, 3.0);
            }
        }
    }
    b.height = top;
    furnish::room(b, env, rm.kind, &geo, out);
    b.height = lv.h;
    out.rooms.push(Placed { level: li, kind: rm.kind, min: Vec3::new(-w, y, za), max: Vec3::new(w, y + top, zb), side: 0.0 });
    SegGeo { za, zb, ext_f: w, ext_b: w, walk: true }
}

fn s_of(side: i8) -> f32 {
    if side < 0 { -1.0 } else { 1.0 }
}

/// A hangar's launch mouth in its side wall: a tunnel lined out through the
/// hull to open space, edged in hazard light; the hull is cut away over it
/// and its colliders kept out of it.
#[allow(clippy::too_many_arguments)]
fn mouth(b: &mut Builder, env: &Env, li: usize, s: f32, w: f32, za: f32, zb: f32, top: f32, out: &mut Built) {
    let lv = &env.spec.levels[li];
    let zc = (za + zb) * 0.5;
    // Out to the skin's widest over the opening, and a little past it.
    let mut skin = w + 0.5;
    for z in [za, zc, zb] {
        for yy in [0.0, top * 0.5, top] {
            skin = skin.max(env.hull.skin_x(z, lv.y + yy) + 0.4);
        }
    }
    let k = env.kit;
    let (x0, x1) = (s * w, s * skin);
    let (lo, hi) = (x0.min(x1), x0.max(x1));
    b.boxed(Vec3::new(lo, -0.25, za), Vec3::new(hi, 0.0, zb), &k.style.floor, 2.0);
    b.boxed(Vec3::new(lo, top, za), Vec3::new(hi, top + 0.25, zb), &k.style.ceiling, 2.0);
    for (a, c) in [(za - 0.25, za), (zb, zb + 0.25)] {
        b.boxed(Vec3::new(lo, -0.25, a), Vec3::new(hi, top + 0.25, c), &k.style.wall, 2.0);
    }
    // Hazard edging round the outer lip and lane lights down the floor.
    let lip = x1 - s * 0.3;
    for (p, q) in [
        (Vec3::new(lip - 0.12, 0.0, za), Vec3::new(lip + 0.12, 0.03, zb)),
        (Vec3::new(lip - 0.12, top - 0.05, za), Vec3::new(lip + 0.12, top, zb)),
        (Vec3::new(lip - 0.12, 0.0, za), Vec3::new(lip + 0.12, top, za + 0.08)),
        (Vec3::new(lip - 0.12, 0.0, zb - 0.08), Vec3::new(lip + 0.12, top, zb)),
    ] {
        let e = b.boxed(p, q, &k.hazard, 1.0);
        b.c.entity(e).insert(bevy::light::NotShadowCaster);
    }
    let off = Vec3::new(lv.x, lv.y, 0.0);
    out.cuts.push((off + Vec3::new(lo + if s > 0.0 { 0.1 } else { -60.0 }, 0.0, za), off + Vec3::new(hi + if s > 0.0 { 60.0 } else { -0.1 }, top, zb)));
    out.bays.push((off + Vec3::new(if s > 0.0 { x0 - 2.0 * w } else { -200.0 }, 0.0, za), off + Vec3::new(if s > 0.0 { 200.0 } else { x0 + 2.0 * w }, top, zb)));
}

/// Over a tall hall: a catwalk across, railed, between the bulkhead doors.
fn void(b: &mut Builder, env: &Env, li: usize, za: f32, zb: f32, out: &mut Built) -> SegGeo {
    let lv = &env.spec.levels[li];
    // The hall below that rises through here.
    let mut w = lv.cw + 1.0;
    let mut ceil = lv.h;
    for j in (0..li).rev() {
        let below = &env.spec.levels[j];
        let mut z = below.z0;
        for (len, seg) in &below.segs {
            if let Seg::Hall(rm) = seg {
                if (z - za).abs() < 0.5 && j + rm.tall as usize >= li {
                    let top_level = (j + rm.tall as usize).min(env.spec.levels.len() - 1);
                    let top = env.spec.levels[top_level].y + env.spec.levels[top_level].h;
                    w = env.hull.usable(za, zb, below.y, top, MARGIN).min(below.hmax);
                    ceil = top - lv.y;
                }
            }
            z += len;
        }
    }
    let cw = lv.cw;
    b.deck.floors.push(Rect::new(-cw - 0.1, za - 0.1, cw + 0.1, zb + 0.1));
    b.deck.ceilings.push(ceil);
    let k = env.kit;
    b.boxed(Vec3::new(-cw, -0.18, za), Vec3::new(cw, 0.0, zb), &k.style.floor, 2.0);
    // (Its girders are a ceiling to anyone jumping underneath.)
    out.overheads.push((lv.x, Rect::new(-cw - 0.3, za, cw + 0.3, zb), lv.y - 0.6));
    // Girders under it.
    for x in [-cw + 0.15, cw - 0.15] {
        b.boxed(Vec3::new(x - 0.1, -0.6, za), Vec3::new(x + 0.1, -0.18, zb), &k.metal, 1.0);
    }
    for s in [-1.0f32, 1.0] {
        let x = s * cw;
        b.collide(Vec3::new(x - 0.05, 0.0, za + 0.3), Vec3::new(x + 0.05, 1.1, zb - 0.3));
        b.boxed(Vec3::new(x - 0.04, 1.0, za), Vec3::new(x + 0.04, 1.08, zb), &k.metal, 1.0);
        let mut z = za + 0.3;
        while z < zb {
            b.boxed(Vec3::new(x - 0.03, 0.0, z - 0.03), Vec3::new(x + 0.03, 1.0, z + 0.03), &k.metal, 1.0);
            z += 1.5;
        }
        // Edge lights.
        let e = b.boxed(Vec3::new(x - 0.03, 0.02, za), Vec3::new(x + 0.03, 0.06, zb), &k.floor_glow, 1.0);
        b.c.entity(e).insert(NotShadowCaster);
    }
    SegGeo { za, zb, ext_f: w, ext_b: w, walk: true }
}

/// A heavy frame round a Vorr blast door.
fn blast_frame(b: &mut Builder, kit: &Kit, at: Vec3, along_x: bool, half: f32) {
    let t = 0.32;
    for sgn in [-1.0f32, 1.0] {
        let u = sgn * (half + 0.18);
        let (lo, hi) = if along_x {
            (Vec3::new(at.x + u - 0.14, 0.0, at.z - t), Vec3::new(at.x + u + 0.14, 2.45, at.z + t))
        } else {
            (Vec3::new(at.x - t, 0.0, at.z + u - 0.14), Vec3::new(at.x + t, 2.45, at.z + u + 0.14))
        };
        b.boxed(lo, hi, &kit.metal, 1.0);
    }
    let (lo, hi) = if along_x {
        (Vec3::new(at.x - half - 0.32, 2.25, at.z - t), Vec3::new(at.x + half + 0.32, 2.5, at.z + t))
    } else {
        (Vec3::new(at.x - t, 2.25, at.z - half - 0.32), Vec3::new(at.x + t, 2.5, at.z + half + 0.32))
    };
    b.boxed(lo, hi, &kit.hazard, 1.0);
}

// ---------------------------------------------------------------------------
// Stairs
// ---------------------------------------------------------------------------

/// Floor-to-floor rise a stairway climbs (from `li` up, or into `li` from below).
fn stair_rise(spec: &Spec, li: usize, up: bool) -> f32 {
    let (a, b) = if up { (li, li + 1) } else { (li.saturating_sub(1), li) };
    if b >= spec.levels.len() || a == b {
        return 3.4;
    }
    spec.levels[b].y - spec.levels[a].y
}

fn stair_run(rise: f32) -> f32 {
    rise * 1.45
}

/// Where a flight of stairs starting in a room at z0 arrives at the top.
fn stair_top(z0: f32, rise: f32) -> f32 {
    z0 + 1.6 + stair_run(rise)
}

/// The stairwell's lower half: a flight climbing aft along the corridor
/// wall, open overhead, a cupboard under the landing above.
fn stairs_lower(b: &mut Builder, env: &Env, li: usize, g: &Geo, cw: f32) {
    let s = g.side;
    let rise = stair_rise(env.spec, li, true);
    let run = stair_run(rise);
    let (z0, z1, h) = (g.z0, g.z1, g.h);
    let zr0 = z0 + 1.6;
    let zr1 = zr0 + run;
    let up_h = env.spec.levels.get(li + 1).map_or(h, |l| l.h);
    let (ca, cb) = ((s * (cw + 0.1)).min(s * (cw + 1.5)), (s * (cw + 0.1)).max(s * (cw + 1.5)));
    let (oa, ob) = ((s * (cw + 1.5)).min(s * g.outer().abs()), (s * (cw + 1.5)).max(s * g.outer().abs()));
    let k = env.kit;
    let _ = env.mats;
    // Floors: the flight's column up to the top, and the room beside it.
    let half = 0.1;
    b.deck.floors.push(Rect::new(ca - half, z0 - half, cb, zr0));
    b.deck.ceilings.push(h);
    b.deck.floors.push(Rect::new(ca - half, zr0, cb, zr1));
    b.deck.ceilings.push(rise + up_h);
    if ob - oa > 0.6 {
        b.deck.floors.push(Rect::new(oa, z0 - half, ob + half, z1 + half));
        b.deck.ceilings.push(h);
    }
    b.deck.ramps.push(Ramp { rect: Rect::new(ca, zr0, cb, zr1 + 0.8), along_x: false, from: zr0, to: zr1, y0: 0.0, y1: rise });
    // Floor slab, ceiling (open over the flight).
    b.boxed(Vec3::new(g.x0 - half, -0.15, z0 - half), Vec3::new(g.x1 + half, 0.0, z1 + half), &k.style.floor, 2.0);
    b.boxed(Vec3::new(oa, h, z0 - half), Vec3::new(ob + half, h + 0.15, z1 + half), &k.style.ceiling, 2.5);
    b.boxed(Vec3::new(ca - half, h, z0 - half), Vec3::new(cb, h + 0.15, zr0), &k.style.ceiling, 2.5);
    // The steps.
    let n = (rise / 0.22).round() as i32;
    for i in 0..n {
        let za = zr0 + run * i as f32 / n as f32;
        let top = rise * (i + 1) as f32 / n as f32;
        b.boxed(Vec3::new(ca, 0.0, za), Vec3::new(cb, top, za + run / n as f32 + 0.02), &k.style.floor, 1.0);
        let e = b.boxed(Vec3::new(ca + 0.1, top, za), Vec3::new(cb - 0.1, top + 0.01, za + 0.06), &k.floor_glow, 1.0);
        b.c.entity(e).insert(NotShadowCaster);
    }
    // The cupboard under the landing (you can't walk in: it isn't floor).
    b.boxed(Vec3::new(ca, 0.0, zr1), Vec3::new(cb, rise - 0.15, z1 + half), &k.wall_alt, 2.0);
    // A rail between the flight and the room (the whole way, so nobody
    // steps sideways onto a stair halfway up).
    let rx = s * (cw + 1.5);
    b.collide(Vec3::new(rx - 0.06, 0.0, zr0 + 0.4), Vec3::new(rx + 0.06, rise + 1.2, z1));
    let steps = 8;
    for i in 0..=steps {
        let z = zr0 + 0.4 + (zr1 - zr0 - 0.4) * i as f32 / steps as f32;
        let gy = rise * ((z - zr0) / run).clamp(0.0, 1.0);
        b.boxed(Vec3::new(rx - 0.03, 0.0, z - 0.03), Vec3::new(rx + 0.03, gy + 1.0, z + 0.03), &k.metal, 1.0);
    }
    let rail = Vec3::new(rx, 1.0 + rise * 0.5 + 0.2, (zr0 + zr1) * 0.5);
    let ang = (rise / run).atan();
    b.mesh(Cuboid::new(0.06, 0.06, (run * run + rise * rise).sqrt()), &k.metal, Transform::from_translation(rail).with_rotation(Quat::from_rotation_x(ang)));
    b.boxed(Vec3::new(rx - 0.06, 0.0, zr1), Vec3::new(rx + 0.06, rise, z1 + half), &k.wall_alt, 2.0);
    // Bands between the decks round the open stairwell.
    let wx = s * cw;
    b.boxed(Vec3::new(wx - 0.1, h, zr0), Vec3::new(wx + 0.1, rise, zr1), &k.style.wall, 2.0);
    b.boxed(Vec3::new(ca, h, zr0 - 0.1), Vec3::new(cb, rise, zr0), &k.style.wall, 2.0);
    b.boxed(Vec3::new(rx - 0.1, h, zr0), Vec3::new(rx + 0.1, rise - 0.02, zr1), &k.style.wall, 2.0);
    if env.lit {
        b.point_light(Vec3::new((ca + cb) * 0.5, h + 0.4, (zr0 + zr1) * 0.5), k.light, k.lumens * 0.4, 8.0, false);
    }
}

/// The stairwell's upper half: the landing and a railed opening.
fn stairs_upper(b: &mut Builder, env: &Env, li: usize, g: &Geo, cw: f32) {
    let s = g.side;
    let rise = stair_rise(env.spec, li, false);
    let (z0, z1, h) = (g.z0, g.z1, g.h);
    let zr0 = z0 + 1.6;
    let zr1 = stair_top(z0, rise);
    let (ca, cb) = ((s * (cw + 0.1)).min(s * (cw + 1.5)), (s * (cw + 0.1)).max(s * (cw + 1.5)));
    let (oa, ob) = ((s * (cw + 1.5)).min(s * g.outer().abs()), (s * (cw + 1.5)).max(s * g.outer().abs()));
    let k = env.kit;
    let half = 0.1;
    for (x0, x1, za, zb) in [(ca - half, cb, z0 - half, zr0), (ca - half, cb, zr1, z1 + half), (oa, ob + half, z0 - half, z1 + half)] {
        if x1 - x0 < 0.3 {
            continue;
        }
        b.deck.floors.push(Rect::new(x0, za, x1, zb));
        b.deck.ceilings.push(h);
        b.boxed(Vec3::new(x0, -0.15, za), Vec3::new(x1, 0.0, zb), &k.style.floor, 2.0);
    }
    b.boxed(Vec3::new(g.x0 - half, h, z0 - half), Vec3::new(g.x1 + half, h + 0.15, z1 + half), &k.style.ceiling, 2.5);
    // Rails round the opening.
    let rx = s * (cw + 1.5);
    b.collide(Vec3::new(rx - 0.05, 0.0, zr0), Vec3::new(rx + 0.05, 1.05, zr1));
    b.collide(Vec3::new(ca, 0.0, zr0 - 0.05), Vec3::new(cb, 1.05, zr0 + 0.05));
    b.boxed(Vec3::new(rx - 0.04, 1.0, zr0), Vec3::new(rx + 0.04, 1.07, zr1), &k.metal, 1.0);
    b.boxed(Vec3::new(ca, 1.0, zr0 - 0.04), Vec3::new(cb, 1.07, zr0 + 0.04), &k.metal, 1.0);
    let mut z = zr0;
    while z <= zr1 {
        b.boxed(Vec3::new(rx - 0.03, 0.0, z - 0.03), Vec3::new(rx + 0.03, 1.0, z + 0.03), &k.metal, 1.0);
        z += 1.2;
    }
    if env.lit {
        b.point_light(Vec3::new((g.x0 + g.x1) * 0.5, h - 0.3, (z0 + z1) * 0.5), k.light, k.lumens * 0.5, 9.0, false);
    }
}

// ---------------------------------------------------------------------------
// Lifts
// ---------------------------------------------------------------------------

/// Lift rooms stacked over each other carry you up and down (F on a pad).
fn link_lifts(spec: &Spec, levels: &[Entity], rooms: &[Placed], decks: &mut [Deck]) {
    let lifts: Vec<&Placed> = rooms.iter().filter(|r| r.kind == Kind::Lift).collect();
    for a in &lifts {
        let ca = a.center();
        let stacked = |b: &&&Placed| b.level != a.level && b.side == a.side && b.min.z < a.max.z - 1.0 && b.max.z > a.min.z + 1.0;
        let above = lifts.iter().filter(stacked).filter(|b| b.level > a.level).min_by_key(|b| b.level);
        let below = lifts.iter().filter(stacked).filter(|b| b.level < a.level).max_by_key(|b| b.level);
        let ya = spec.levels[a.level].y;
        for (other, dz, word) in [(above, -0.9f32, "UP"), (below, 0.9, "DOWN")] {
            let Some(o) = other else { continue };
            let pad = Vec3::new(ca.x - spec.levels[a.level].x, 0.0, ca.z + dz);
            let oc = o.center();
            // Arrive on the far lift's other pad, so you don't bounce straight back.
            let arrive = Vec3::new(oc.x - spec.levels[o.level].x, 0.0, oc.z - dz);
            let label: &'static str = Box::leak(format!("TAKE THE LIFT {word} TO DECK {}", o.level + 1).into_boxed_str());
            let _ = ya;
            decks[a.level].hatches.push(Hatch { pos: pad, label, target: Some(levels[o.level]), arrive });
        }
    }
    // Every deck must be reachable on foot from the first: by stairs (a
    // flight up from one deck to the top of it on the next) or by lift.
    let n = spec.levels.len();
    let overlap = |a: &Placed, b: &Placed| a.min.z < b.max.z - 0.5 && b.min.z < a.max.z - 0.5;
    let mut links: Vec<(usize, usize)> = Vec::new();
    for a in rooms {
        for b in rooms {
            let stair = a.kind == Kind::Stairs && b.kind == Kind::StairsTop && b.level == a.level + 1 && overlap(a, b);
            let lift = a.kind == Kind::Lift && b.kind == Kind::Lift && a.level < b.level && a.side == b.side && overlap(a, b);
            if stair || lift {
                links.push((a.level, b.level));
            }
        }
    }
    // (A deck beside another, through a passage in a strut: a pod's.)
    for l in 0..n {
        let gated = spec.levels[l].segs.iter().any(|(_, sg)| match sg {
            Seg::Hall(r) => !r.gates.is_empty(),
            Seg::Spine(a, b) => a.iter().chain(b).any(|r| !r.gates.is_empty()),
            _ => false,
        });
        if let Some(o) = (0..n).find(|&o| o != l && gated && (spec.levels[o].y - spec.levels[l].y).abs() < 0.5 && spec.levels[o].x.abs() < 0.5) {
            links.push((o, l));
        }
    }
    let reach = |links: &[(usize, usize)]| {
        let mut seen = vec![false; n];
        let mut todo = vec![0usize];
        while let Some(l) = todo.pop() {
            if l >= n || seen[l] {
                continue;
            }
            seen[l] = true;
            for &(a, b) in links {
                if a == l {
                    todo.push(b);
                }
                if b == l {
                    todo.push(a);
                }
            }
        }
        seen
    };
    let mut seen = reach(&links);
    for l in 1..n {
        if seen[l] {
            continue;
        }
        warn!("{}: deck {} has no stairs or lift to it; giving it a ladder", spec.name, l + 1);
        // A service ladder from the nearest deck below that's reachable,
        // where their rooms overlap most.
        let Some(lo) = (0..l).rev().find(|&k| seen[k]) else { continue };
        let pick = |lv: usize| rooms.iter().filter(move |r| r.level == lv && !matches!(r.kind, Kind::Airlock | Kind::Stairs | Kind::StairsTop));
        let best = pick(l).flat_map(|a| pick(lo).map(move |b| (a, b))).filter(|(a, b)| overlap(a, b)).max_by(|x, y| {
            let o = |(a, b): &(&Placed, &Placed)| a.max.z.min(b.max.z) - a.min.z.max(b.min.z);
            o(x).total_cmp(&o(y))
        });
        let Some((a, b)) = best else { continue };
        let z = (a.min.z.max(b.min.z) + a.max.z.min(b.max.z)) * 0.5;
        let (xa, xb) = (a.center().x - spec.levels[l].x, b.center().x - spec.levels[lo].x);
        let up: &'static str = Box::leak(format!("CLIMB THE LADDER UP TO DECK {}", l + 1).into_boxed_str());
        let down: &'static str = Box::leak(format!("CLIMB THE LADDER DOWN TO DECK {}", lo + 1).into_boxed_str());
        decks[lo].hatches.push(Hatch { pos: Vec3::new(xb, 0.0, z), label: up, target: Some(levels[l]), arrive: Vec3::new(xa, 0.0, z + 0.9) });
        decks[l].hatches.push(Hatch { pos: Vec3::new(xa, 0.0, z), label: down, target: Some(levels[lo]), arrive: Vec3::new(xb, 0.0, z + 0.9) });
        links.push((lo, l));
        seen = reach(&links);
    }
}
