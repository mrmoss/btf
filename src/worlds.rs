//! The other landable worlds' surfaces.
//!
//! - **Rime** (1): ice sheets, pressure ridges, blue ice spires, glowing
//!   crystal clusters, frost-pale grazers.
//! - **Cinder** (2): black basalt, cinder cones, glowing lava pools and
//!   cracks, ember-coloured skitterers.
//! - **Ochre** (3): dune seas, wind-cut mesas, columnar cacti, palm oases,
//!   gliders over the sand.
//!
//! Each world's terrain is a function of direction (like the jungle moon's).
//! Landing or walking lays down a patch of real ground there, then it's
//! dressed with scenery; the fauna module adds the animals.

use bevy::{asset::RenderAssetUsages, mesh::{Indices, PrimitiveTopology}, prelude::*};

use crate::{
    meshes::{rock, shard},
    ship::Deck,
    textures::{fbm3, hash3},
};

pub struct WorldsPlugin;

impl Plugin for WorldsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, make_grounds)
            .add_systems(Update, (dress_patches, debug_land, debug_cave, debug_hover, world_keys, join_beside))
            .add_systems(PostUpdate, follow_worlds.after(bevy::transform::TransformSystems::Propagate));
    }
}

/// Each world's ground material (see `planet::world_terrain`).
#[derive(Resource)]
pub struct Grounds(pub Vec<(u8, Handle<crate::planet::TerrainMaterial>)>);

fn make_grounds(mut commands: Commands, assets: Res<AssetServer>, mut terrains: ResMut<Assets<crate::planet::TerrainMaterial>>) {
    commands.insert_resource(Grounds((1..=3).map(|w| (w, crate::planet::world_terrain(&assets, &mut terrains, w))).collect()));
}

/// Keeps each world's ground shader told where its world is (the frame is
/// re-centred now and then; worlds turn), and Cinder's glow breathing.
fn follow_worlds(grounds: Option<Res<Grounds>>, worlds: Query<(&GlobalTransform, &crate::moon::Surface)>, mut terrains: ResMut<Assets<crate::planet::TerrainMaterial>>, time: Res<Time>, mut last: Local<[Mat4; 4]>, mut tick: Local<f32>) {
    let Some(grounds) = grounds else { return };
    *tick += time.delta_secs();
    let breathe = *tick > 0.1;
    for (gt, s) in &worlds {
        let Some((w, h)) = grounds.0.iter().find(|(w, _)| *w == s.world) else { continue };
        let m = Mat4::from(gt.affine().inverse());
        let i = *w as usize;
        let moved = !m.abs_diff_eq(last[i], 1.0e-4);
        if !moved && !(breathe && *w == 2) {
            continue;
        }
        last[i] = m;
        if let Some(t) = terrains.get_mut(h) {
            t.extension.to_planet = m;
            t.extension.world.y = time.elapsed_secs();
        }
    }
    if breathe {
        *tick = 0.0;
    }
}

/// What the ground is made of in direction `n` on world 1-3, as weights for
/// its four grounds (see `planet::world_terrain`).
pub fn ground_weights(world: u8, n: Vec3) -> Vec4 {
    let n = n.normalize_or(Vec3::Y);
    let h = height(world, n);
    let ease = |x: f32, a: f32, b: f32| {
        let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    // Steepness, from the height a few metres either way.
    let (a, b) = n.any_orthonormal_pair();
    let e = 3.0 / base(world);
    let hh = |d: Vec3| height(world, (n + d).normalize());
    let sl = (((hh(a * e) - hh(-a * e)) / 6.0).powi(2) + ((hh(b * e) - hh(-b * e)) / 6.0).powi(2)).sqrt();
    let f = |k: f32, seed: u32| fbm3(n * k, 3, seed);
    let w = match world {
        1 => {
            // Rock where it's steep and out along the ridges; blue ice in
            // the basins (frozen lakes) and in sheets the wind has swept
            // bare; packed snow in drifts across the rest.
            let rock = ease(sl, 0.14, 0.3).max(ease(f(40.0, 111), 0.66, 0.74) * ease(h, 6.0, 18.0));
            let ice = ease(-h, 4.0, 12.0).max(ease(f(16.0, 113), 0.64, 0.72)) * (1.0 - rock);
            let packed = ease(f(70.0, 115), 0.4, 0.6) * (1.0 - rock) * (1.0 - ice);
            Vec4::new((1.0 - rock) * (1.0 - ice) * (1.0 - packed), packed, ice, rock)
        }
        2 => {
            // Crags on the cones' rims and steep sides; scoria on their
            // flanks; black lava flows winding through the low ground in
            // channels; ash over the rest.
            let cell = fbm3(n * 10.0, 2, 203);
            let rock = ease(sl, 0.2, 0.4).max(ease(cell, 0.7, 0.76) * (1.0 - ease(cell, 0.77, 0.8)));
            let scoria = ease(cell, 0.5, 0.64) * (1.0 - rock);
            let channel = ease(1.0 - (f(14.0, 207) * 2.0 - 1.0).abs(), 0.76, 0.9) * (1.0 - ease(cell, 0.55, 0.65));
            let flow = channel.max(ease(-h, 6.0, 14.0)) * (1.0 - rock);
            Vec4::new((1.0 - rock) * (1.0 - scoria) * (1.0 - flow), scoria * (1.0 - flow), flow, rock)
        }
        _ => {
            // Banded rock on the mesas and steep sides; cracked pans in the
            // flat hollows; gravel plains where the wind has taken the
            // sand; dunes everywhere else.
            let mesa = ease(fbm3(n * 9.0, 2, 305), 0.62, 0.7);
            let rock = ease(sl, 0.16, 0.32).max(mesa);
            let pan = ease(-h, -2.0, 6.0) * (1.0 - ease(sl, 0.03, 0.08)) * (1.0 - rock);
            let gravel = ease(f(22.0, 309), 0.55, 0.68) * (1.0 - rock) * (1.0 - pan);
            Vec4::new((1.0 - rock) * (1.0 - pan) * (1.0 - gravel), pan, gravel, rock)
        }
    };
    w / (w.x + w.y + w.z + w.w).max(1e-3)
}

/// Worlds' sphere meshes sit this far under base radius; terrain never dips lower.
pub const DEPTH: f32 = 60.0;

/// Base radius per world id (matches `universe::spawn_worlds`).
pub fn base(world: u8) -> f32 {
    match world {
        1 => 7_000.0,
        2 => 4_800.0,
        _ => 11_000.0,
    }
}

/// Terrain height above base radius, in direction `n` (world-local).
pub fn height(world: u8, n: Vec3) -> f32 {
    // Everything here is walkable: long, smooth slopes (well under 20
    // degrees), no cliffs, no short sharp bumps. Shapes come from broad
    // noise eased with smoothstep, never clamped.
    let n = n.normalize_or(Vec3::Y);
    let ease = |x: f32, a: f32, b: f32| {
        let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    match world {
        1 => {
            // Ice: broad sheets, low rounded pressure ridges.
            let sheet = (fbm3(n * 4.0, 3, 101) - 0.5) * 45.0;
            let ridge = ease(1.0 - (fbm3(n * 9.0, 2, 103) * 2.0 - 1.0).abs(), 0.75, 1.0) * 10.0;
            sheet + ridge
        }
        2 => {
            // Volcanic: rolling basalt, a few wide cinder cones with shallow
            // craters.
            let roll = (fbm3(n * 5.0, 3, 201) - 0.5) * 35.0;
            let cell = fbm3(n * 10.0, 2, 203);
            let cone = ease(cell, 0.6, 0.78) * 28.0;
            let crater = ease(cell, 0.74, 0.8) * 10.0;
            roll + cone - crater
        }
        _ => {
            // Desert: long low dunes, broad swells, gentle rounded mesas.
            let dunes = ((n.x * 260.0 + fbm3(n * 6.0, 2, 301) * 18.0).sin() * 0.5 + 0.5) * 4.0;
            let lump = (fbm3(n * 4.0, 3, 303) - 0.5) * 28.0;
            let mesa = ease(fbm3(n * 9.0, 2, 305), 0.6, 0.74) * 18.0;
            dunes + lump + mesa
        }
    }
    .max(-DEPTH + 5.0)
}

pub fn surface_radius(world: u8, n: Vec3) -> f32 {
    base(world) + height(world, n)
}

/// Ground colour seen from afar (the globe), matching the near ground's
/// textures on the whole.
fn ground_color(world: u8, n: Vec3, _h: f32) -> Vec3 {
    let w = ground_weights(world, n);
    let f = 0.9 + fbm3(n * 400.0, 2, 7) * 0.2;
    let pal: [Vec3; 4] = match world {
        1 => [Vec3::new(0.86, 0.9, 0.98), Vec3::new(0.66, 0.7, 0.76), Vec3::new(0.25, 0.48, 0.65), Vec3::new(0.24, 0.26, 0.3)],
        2 => [Vec3::new(0.16, 0.15, 0.15), Vec3::new(0.2, 0.09, 0.06), Vec3::new(0.08, 0.07, 0.07), Vec3::new(0.11, 0.09, 0.08)],
        _ => [Vec3::new(0.8, 0.56, 0.32), Vec3::new(0.66, 0.5, 0.36), Vec3::new(0.55, 0.4, 0.28), Vec3::new(0.6, 0.38, 0.25)],
    };
    (pal[0] * w.x + pal[1] * w.y + pal[2] * w.z + pal[3] * w.w) * f
}

/// A new patch on one of these worlds, waiting for its ground and scenery.
#[derive(Component)]
pub struct Undressed(pub u8);

#[allow(clippy::too_many_arguments)]
fn dress_patches(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut mats: Local<Option<WorldMats>>,
    ship_mats: Res<crate::ship::Mats>,
    mut patches: Query<(Entity, &Undressed, &mut Deck, Option<&crate::moon::PatchCell>, Has<crate::sites::SiteCell>)>,
    globe: Option<Res<crate::planet::GlobeAssets>>,
    grounds: Option<Res<Grounds>>,
    flora: Option<Res<crate::jungle::FloraAssets>>,
    assets: Res<AssetServer>,
    sites: Res<crate::sites::SiteObstacles>,
) {
    for (e, w, mut deck, cell, site) in &mut patches {
        commands.entity(e).remove::<Undressed>();
        let wm = mats.get_or_insert_with(|| WorldMats::new(&mut materials, &mut meshes, &assets));
        let Some(ground) = deck.ground.clone() else { continue };
        let world = w.0;
        // Ground: a grid over exactly this patch's cell, on the cell's own
        // (u, v) grid, so neighbouring cells share their edge vertices and
        // never overlap. Each point sits on the true terrain.
        if let Some(cell) = cell {
            const N: usize = 48;
            let (lo, hi) = cell.uv;
            let mut pos = Vec::new();
            let mut col = Vec::new();
            let mut uv = Vec::new();
            let mut uvb = Vec::new();
            for j in 0..=N {
                for i in 0..=N {
                    let f = Vec2::new(i as f32, j as f32) / N as f32;
                    let d = crate::moon::face_dir(cell.face, lo + (hi - lo) * f);
                    let q = ground.from_planet.transform_point3(d * crate::planet::surface_radius_on(world, d));
                    pos.push(q.to_array());
                    if world == 0 {
                        // (The jungle moon's ground shader: its make-up, and
                        // where it is on the moon.)
                        let (a, b, w) = crate::planet::ground_vertex(d, crate::planet::surface_radius_on(world, d));
                        uv.push(a);
                        uvb.push(b);
                        col.push(w);
                        continue;
                    }
                    col.push(ground_weights(world, d).to_array());
                    // Texture coordinates from the planet position (seamless).
                    let p = d * crate::planet::surface_radius_on(world, d);
                    uv.push([(p.x + p.z * 0.7) / 8.0, (p.y + p.z * 0.3) / 8.0]);
                }
            }
            let mut idx = Vec::new();
            let w1 = N as u32 + 1;
            for j in 0..N as u32 {
                for i in 0..N as u32 {
                    let a = j * w1 + i;
                    let (b, c, d) = (a + 1, a + w1, a + w1 + 1);
                    // Wind upward (patch-local +y).
                    let pa = Vec3::from(pos[a as usize]);
                    let nrm = (Vec3::from(pos[b as usize]) - pa).cross(Vec3::from(pos[c as usize]) - pa);
                    if nrm.y > 0.0 {
                        idx.extend([a, b, c, b, d, c]);
                    } else {
                        idx.extend([a, c, b, b, c, d]);
                    }
                }
            }
            let mut m = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
            m.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos);
            m.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv);
            if !uvb.is_empty() {
                m.insert_attribute(Mesh::ATTRIBUTE_UV_1, uvb);
            }
            m.insert_attribute(Mesh::ATTRIBUTE_COLOR, col);
            m.insert_indices(Indices::U32(idx));
            m.compute_smooth_normals();
            let other = grounds.as_ref().and_then(|g| g.0.iter().find(|(w, _)| *w == world)).map(|(_, h)| h.clone());
            match (world, globe.as_ref(), other) {
                (0, Some(g), _) => commands.spawn((Mesh3d(meshes.add(m)), MeshMaterial3d(g.terrain.clone()), Transform::default(), ChildOf(e))),
                (_, _, Some(t)) => commands.spawn((Mesh3d(meshes.add(m)), MeshMaterial3d(t), Transform::default(), ChildOf(e))),
                _ => commands.spawn((Mesh3d(meshes.add(m)), MeshMaterial3d(wm.ground.clone()), Transform::default(), ChildOf(e))),
            };
            // The jungle moon's sea, where this cell dips under it: a surface
            // at sea level on the same grid, knowing its depth everywhere
            // (clear shallows, foam at the shore).
            if let (0, Some(g)) = (world, globe.as_ref()) {
                const W: usize = 32;
                let mut pos = Vec::new();
                let mut uv = Vec::new();
                let mut wet = false;
                for j in 0..=W {
                    for i in 0..=W {
                        let f = Vec2::new(i as f32, j as f32) / W as f32;
                        let d = crate::moon::face_dir(cell.face, lo + (hi - lo) * f);
                        let depth = crate::moon::R - crate::planet::surface_radius_on(0, d);
                        wet |= depth > -0.5;
                        pos.push(ground.from_planet.transform_point3(d * crate::moon::R).to_array());
                        uv.push([depth, 0.0]);
                    }
                }
                if wet {
                    let w1 = W as u32 + 1;
                    let mut idx = Vec::new();
                    for j in 0..W as u32 {
                        for i in 0..W as u32 {
                            let a = j * w1 + i;
                            let (b, c, d) = (a + 1, a + w1, a + w1 + 1);
                            let pa = Vec3::from(pos[a as usize]);
                            let up = (Vec3::from(pos[b as usize]) - pa).cross(Vec3::from(pos[c as usize]) - pa);
                            if up.y > 0.0 {
                                idx.extend([a, b, c, b, d, c]);
                            } else {
                                idx.extend([a, c, b, b, c, d]);
                            }
                        }
                    }
                    let mut wm_ = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
                    wm_.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos);
                    wm_.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv);
                    wm_.insert_indices(Indices::U32(idx));
                    wm_.compute_smooth_normals();
                    commands.spawn((Name::new("Sea"), Mesh3d(meshes.add(wm_)), MeshMaterial3d(g.water.clone()), Transform::default(), bevy::light::NotShadowCaster, ChildOf(e)));
                }
            }
        }
        // The worlds' set pieces are solid where they stand.
        if let Some(rect) = deck.floors.first().copied() {
            for &(sw, at, r) in &sites.0 {
                if sw != world {
                    continue;
                }
                let q = ground.from_planet.transform_point3(at);
                if q.y.abs() < 200.0 && q.x > rect.min.x - r && q.x < rect.max.x + r && q.z > rect.min.y - r && q.z < rect.max.y + r {
                    deck.circles.push((q.xz(), r));
                }
            }
        }
        // Under a set piece: no random scenery (the site is the scenery).
        if site {
            continue;
        }
        // The jungle moon: its own plants and rocks (the colony site, its
        // creatures and the rest come from moon.rs).
        if world == 0 {
            // The jungle (outside the landing zone, which plants its own),
            // each cell planting only its own ground.
            if let (Some(fa), Some(cell), Some(rect)) = (flora.as_ref(), cell, deck.floors.first().copied()) {
                let key = cell.key;
                let keep = |_: Vec2, n: Vec3| {
                    let s = crate::moon::site_local(n);
                    (s.x.abs() > 195.0 || s.y.abs() > 195.0 || n.y < 0.0) && crate::moon::cell_of(0, n).key == key
                };
                crate::jungle::plant(&mut commands, fa, e, &ground, &mut deck, rect, &keep, (key % 1_000_003) as i32);
            }
            let _ = &globe;
            continue;
        }

        // Scenery, seeded by where the patch is; the biome comes from broad
        // noise over the world, so neighbouring patches tend to match.
        let c = ground.to_planet.transform_point3(Vec3::ZERO);
        let seed = (c.x * 0.05) as i32 ^ ((c.y * 0.05) as i32).wrapping_mul(31) ^ ((c.z * 0.05) as i32).wrapping_mul(977);
        let biome = ((fbm3(c.normalize() * 5.0, 3, 900 + world as u32) * 4.0) as i32).clamp(0, 3);
        let biome = std::env::var("BTF_BIOME").ok().and_then(|v| v.parse().ok()).unwrap_or(biome);
        let caves = scenery(&mut commands, wm, flora.as_ref().map(|f| &f.trees), e, &ground, &mut deck, world, biome, seed);
        // The first cave mouth leads down into a cavern.
        if let Some(&(c, rad)) = caves.first() {
            let cavern = cavern(&mut commands, &mut meshes, wm, &ship_mats, e, &ground, world, c, seed);
            deck.hatches.push(crate::ship::Hatch { pos: Vec3::new(c.x, 0.0, c.y), label: "DESCEND INTO THE CAVERN", target: Some(cavern), arrive: Vec3::new(0.0, 0.0, -8.5) });
            let _ = rad;
        }
    }
}

/// One stretch of ground's scenery: what's there depends on the world and
/// its biome here (0-3).
#[allow(clippy::too_many_arguments)]
fn scenery(commands: &mut Commands, wm: &WorldMats, trees: Option<&crate::trees::Trees>, e: Entity, ground: &crate::ship::Ground, deck: &mut Deck, world: u8, biome: i32, seed: i32) -> Vec<(Vec2, f32)> {
    let caves = std::cell::RefCell::new(Vec::new());
    let r = |k: i32| hash3(seed, k, world as i32 * 7 + biome, 4411);
    let at = |xz: Vec2, dy: f32| Vec3::new(xz.x, ground.height(xz) + dy, xz.y);
    let mut put = |commands: &mut Commands, mesh: Handle<Mesh>, mat: &Handle<StandardMaterial>, t: Transform| {
        commands.spawn((Mesh3d(mesh), MeshMaterial3d(mat.clone()), t, ChildOf(e)));
    };
    let spot = |k: i32, min: f32| {
        let a = r(k * 5) * std::f32::consts::TAU;
        Vec2::new(a.cos(), a.sin()) * (min + r(k * 5 + 1).sqrt() * (85.0 - min))
    };
    let rock = |k: i32| wm.rocks[(r(k * 13) * wm.rocks.len() as f32) as usize % wm.rocks.len()].clone();
    // Shared structures.
    let arch = |commands: &mut Commands, put: &mut dyn FnMut(&mut Commands, Handle<Mesh>, &Handle<StandardMaterial>, Transform), deck: &mut Deck, xz: Vec2, size: f32, yaw: f32, mat: &Handle<StandardMaterial>| {
        // A natural arch: a ring of stone standing on end, half buried.
        put(commands, wm.torus.clone(), mat, Transform::from_translation(at(xz, -size * 0.25)).with_rotation(Quat::from_rotation_y(yaw) * Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)).with_scale(Vec3::new(size, size * 0.9, size)));
        let side = Quat::from_rotation_y(yaw) * Vec3::X;
        for s in [-1.0f32, 1.0] {
            deck.circles.push((xz + Vec2::new(side.x, side.z) * s * size * 0.85, size * 0.25));
        }
    };
    let hoodoo = |commands: &mut Commands, put: &mut dyn FnMut(&mut Commands, Handle<Mesh>, &Handle<StandardMaterial>, Transform), deck: &mut Deck, xz: Vec2, h: f32, k: i32, mat: &Handle<StandardMaterial>| {
        // Stacked, weathered stone with a wider cap.
        let n = 3;
        for j in 0..n {
            let s = 1.4 - j as f32 * 0.25;
            put(commands, rock(k + j), mat, Transform::from_translation(at(xz, h * (j as f32 + 0.5) / n as f32)).with_scale(Vec3::new(s, h / n as f32 * 0.7, s)));
        }
        put(commands, rock(k + 9), mat, Transform::from_translation(at(xz, h + 0.4)).with_scale(Vec3::new(2.4, 0.7, 2.2)));
        deck.circles.push((xz, 1.3));
    };
    let cave = |commands: &mut Commands, put: &mut dyn FnMut(&mut Commands, Handle<Mesh>, &Handle<StandardMaterial>, Transform), deck: &mut Deck, xz: Vec2, rad: f32, k: i32, wall: &Handle<StandardMaterial>, glow: &Handle<StandardMaterial>| {
        // A cave mouth: a ring of boulders with one way in, under a stone
        // roof, lit by whatever glows down there; it leads below.
        caves.borrow_mut().push((xz, rad));
        let door = r(k) * std::f32::consts::TAU;
        let n = 14;
        for j in 0..n {
            let a = j as f32 / n as f32 * std::f32::consts::TAU;
            let da = (a - door + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
            if da.abs() < 0.35 {
                continue;
            }
            let p = xz + Vec2::new(a.cos(), a.sin()) * rad;
            put(commands, rock(k + j), wall, Transform::from_translation(at(p, 1.6)).with_rotation(Quat::from_rotation_y(a)).with_scale(Vec3::new(2.6, 3.4, 2.2)));
            deck.circles.push((p, 1.5));
        }
        put(commands, rock(k + 20), wall, Transform::from_translation(at(xz, 5.6)).with_scale(Vec3::new(rad * 1.2, 1.6, rad * 1.2)));
        for j in 0..6 {
            let p = xz + Vec2::new(r(k * 3 + j) - 0.5, r(k * 7 + j) - 0.5) * rad * 1.2;
            put(commands, wm.shard.clone(), glow, Transform::from_translation(at(p, 0.4)).with_rotation(Quat::from_rotation_z((r(k + j) - 0.5) * 0.9)).with_scale(Vec3::new(0.2, 0.9 + r(k * 2 + j), 0.2)));
        }
        commands.spawn((PointLight { color: Color::srgb(0.4, 0.9, 1.0), intensity: 3.0e5, range: rad * 2.5, ..default() }, Transform::from_translation(at(xz, 3.0)), ChildOf(e)));
    };
    let tree = |commands: &mut Commands, put: &mut dyn FnMut(&mut Commands, Handle<Mesh>, &Handle<StandardMaterial>, Transform), deck: &mut Deck, xz: Vec2, h: f32, k: i32, bark: &Handle<StandardMaterial>, leaf: Option<&Handle<StandardMaterial>>| {
        let lean = Vec3::new(r(k) - 0.5, 0.0, r(k + 1) - 0.5) * h * 0.08;
        let base = at(xz, -0.2);
        put(commands, wm.trunk.clone(), bark, Transform::from_translation(base + Vec3::Y * h * 0.5 + lean * 0.5).with_scale(Vec3::new(0.3 + h * 0.015, h, 0.3 + h * 0.015)));
        if let Some(leaf) = leaf {
            for j in 0..4 {
                let o = Vec3::new(r(k * 4 + j) - 0.5, r(k * 5 + j) * 0.6, r(k * 6 + j) - 0.5) * h * 0.3;
                put(commands, wm.ball.clone(), leaf, Transform::from_translation(base + Vec3::Y * h * 0.92 + lean + o).with_scale(Vec3::splat(h * (0.18 + r(k * 7 + j) * 0.1))));
            }
        } else {
            // Dead and bare: a few crooked branches.
            for j in 0..4 {
                let a = r(k * 4 + j) * std::f32::consts::TAU;
                put(commands, wm.trunk.clone(), bark, Transform::from_translation(base + Vec3::Y * h * (0.6 + j as f32 * 0.1) + lean).with_rotation(Quat::from_rotation_y(a) * Quat::from_rotation_z(0.9)).with_scale(Vec3::new(0.08, h * 0.3, 0.08)));
            }
        }
        deck.circles.push((xz, 0.5 + h * 0.015));
    };
    let river = |commands: &mut Commands, put: &mut dyn FnMut(&mut Commands, Handle<Mesh>, &Handle<StandardMaterial>, Transform), deck: &mut Deck, water: &Handle<StandardMaterial>, bank: &Handle<StandardMaterial>, k: i32| {
        // A shallow river across the patch, banks of stones and reeds.
        let ang = r(k) * std::f32::consts::PI;
        let dir = Vec2::new(ang.cos(), ang.sin());
        let side = Vec2::new(-dir.y, dir.x);
        let off = (r(k + 1) - 0.5) * 40.0;
        let wid = 5.0 + r(k + 2) * 6.0;
        for j in -12..12 {
            let c = dir * (j as f32 * 8.0) + side * (off + (j as f32 * 0.4).sin() * 6.0);
            let y = ground.height(c) - 0.25;
            put(commands, wm.slab.clone(), water, Transform::from_xyz(c.x, y, c.y).with_rotation(Quat::from_rotation_y(-ang)).with_scale(Vec3::new(8.6, 1.0, wid)));
            for s in [-1.0f32, 1.0] {
                let b = c + side * s * (wid * 0.5 + 0.6);
                let sc = 0.4 + r(k * 3 + j) * 0.6;
                put(commands, rock(k + j), bank, Transform::from_translation(at(b, 0.1)).with_scale(Vec3::splat(sc)));
                deck.mounds.push(crate::ship::Mound::rock(b, 0.1, Vec3::splat(sc)));
            }
        }
        let _ = deck;
    };
    // The ground's up here (the patch is curved with the world).
    let upright = |xz: Vec2| {
        let n = ground.to_planet.transform_point3(Vec3::new(xz.x, 0.0, xz.y)).normalize();
        Quat::from_rotation_arc(Vec3::Y, ground.from_planet.transform_vector3(n).normalize())
    };
    type Put<'a> = &'a mut dyn FnMut(&mut Commands, Handle<Mesh>, &Handle<StandardMaterial>, Transform);
    let boulder = |commands: &mut Commands, put: Put, deck: &mut Deck, xz: Vec2, s: f32, k: i32, mat: &Handle<StandardMaterial>| {
        // Half sunk, turned any way, a little squashed.
        let sc = Vec3::new(s * (0.8 + r(k * 3) * 0.5), s * (0.5 + r(k * 5) * 0.4), s * (0.8 + r(k * 7) * 0.5));
        let rot = upright(xz) * Quat::from_rotation_y(r(k * 11) * 6.28) * Quat::from_rotation_x((r(k * 13) - 0.5) * 0.5);
        put(commands, wm.tex_rocks[(r(k * 17) * 5.0) as usize % 5].clone(), mat, Transform::from_translation(at(xz, sc.y * 0.25)).with_rotation(rot).with_scale(sc));
        if s > 0.6 {
            deck.mounds.push(crate::ship::Mound::rock(xz, sc.y * 0.25, sc));
        }
    };
    let bare = |commands: &mut Commands, put: Put, deck: &mut Deck, xz: Vec2, s: f32, k: i32, mat: &Handle<StandardMaterial>| {
        let Some(t) = trees else { return };
        let (mesh, r0) = &t.bare[(r(k * 19) * 5.0) as usize % t.bare.len()];
        put(commands, mesh.clone(), mat, Transform::from_translation(at(xz, 0.0)).with_rotation(Quat::from_rotation_y(r(k * 23) * 6.28)).with_scale(Vec3::splat(s)));
        deck.circles.push((xz, r0 * s));
    };
    let cactus = |commands: &mut Commands, put: Put, deck: &mut Deck, xz: Vec2, s: f32, k: i32| {
        let Some(t) = trees else { return };
        put(commands, t.cacti[(r(k * 29) * 5.0) as usize % t.cacti.len()].clone(), &wm.cactus, Transform::from_translation(at(xz, 0.0)).with_rotation(Quat::from_rotation_y(r(k * 31) * 6.28)).with_scale(Vec3::splat(s)));
        deck.circles.push((xz, 0.4 * s));
    };
    let crystal = |commands: &mut Commands, put: Put, deck: &mut Deck, xz: Vec2, s: f32, k: i32| {
        let Some(t) = trees else { return };
        put(commands, t.crystals[(r(k * 37) * 4.0) as usize % t.crystals.len()].clone(), &wm.ice, Transform::from_translation(at(xz, 0.0)).with_rotation(upright(xz) * Quat::from_rotation_y(r(k * 41) * 6.28)).with_scale(Vec3::splat(s)));
        deck.circles.push((xz, 0.8 * s));
    };
    let palm = |commands: &mut Commands, xz: Vec2, s: f32, k: i32| {
        let Some(t) = trees else { return };
        let kind = &t.palms[(r(k * 43) * 5.0) as usize % t.palms.len()];
        let tf = Transform::from_translation(at(xz, 0.0)).with_rotation(Quat::from_rotation_y(r(k * 47) * 6.28)).with_scale(Vec3::splat(s));
        for (mesh, mat) in &kind.parts {
            commands.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(t.mats[*mat].clone()), tf, ChildOf(e)));
        }
    };
    // Stones everywhere, big and small, so no ground is ever bare.
    let strew = |commands: &mut Commands, put: Put, deck: &mut Deck, n: i32, big: f32, mat: &Handle<StandardMaterial>| {
        for k in 0..n {
            let p = spot(300 + k, 3.0);
            let s = 0.15 + r(400 + k).powf(3.0) * big;
            boulder(commands, put, deck, p, s, 500 + k, mat);
        }
    };
    let emit = |commands: &mut Commands, put: &mut dyn FnMut(&mut Commands, Handle<Mesh>, &Handle<StandardMaterial>, Transform), deck: &mut Deck| match (world, biome) {
        // --- Jungle moon ----------------------------------------------------
        (0, 0) => {
            for k in 0..40 {
                tree(commands, put, deck, spot(k, 8.0), 9.0 + r(k) * 14.0, k, &wm.bark, Some(&wm.leaf));
            }
            for k in 40..70 {
                put(commands, wm.ball.clone(), &wm.leaf, Transform::from_translation(at(spot(k, 4.0), 0.4)).with_scale(Vec3::new(1.3, 0.8, 1.1)));
            }
        }
        (0, 1) => {
            river(commands, put, deck, &wm.water, &wm.ice_rock, 3);
            for k in 0..30 {
                let p = spot(k, 6.0);
                put(commands, wm.reed.clone(), &wm.leaf, Transform::from_translation(at(p, 0.6)).with_scale(Vec3::new(1.0, 1.0 + r(k), 1.0)));
            }
            for k in 30..44 {
                tree(commands, put, deck, spot(k, 20.0), 7.0 + r(k) * 8.0, k, &wm.bark, Some(&wm.leaf));
            }
        }
        (0, 2) => {
            for k in 0..3 {
                arch(commands, put, deck, spot(k, 25.0), 6.0 + r(k) * 6.0, r(k + 3) * 6.0, &wm.sandstone);
            }
            for k in 3..9 {
                hoodoo(commands, put, deck, spot(k, 15.0), 6.0 + r(k) * 8.0, k * 3, &wm.sandstone);
            }
            cave(commands, put, deck, spot(20, 30.0), 7.0, 50, &wm.sandstone, &wm.fungus);
        }
        (0, _) => {
            for k in 0..60 {
                let p = spot(k, 4.0);
                let m = if k % 3 == 0 { &wm.bloom } else { &wm.leaf };
                put(commands, wm.ball.clone(), m, Transform::from_translation(at(p, 0.3)).with_scale(Vec3::new(0.5, 0.3 + r(k) * 0.6, 0.5)));
            }
            for k in 60..66 {
                tree(commands, put, deck, spot(k, 25.0), 10.0 + r(k) * 8.0, k, &wm.bark, Some(&wm.leaf));
            }
        }
        // --- Rime: ice ---------------------------------------------------------
        (1, 0) => {
            // A field of ice crystals: clusters, and a few great lone spires.
            for k in 0..22 {
                crystal(commands, put, deck, spot(k, 8.0), 0.6 + r(k).powf(2.0) * 1.8, k);
            }
            for k in 22..28 {
                let p = spot(k, 20.0);
                let h = 10.0 + r(k) * 14.0;
                put(commands, wm.shard.clone(), &wm.ice, Transform::from_translation(at(p, h * 0.4)).with_rotation(upright(p) * Quat::from_rotation_y(r(k + 1) * 6.0) * Quat::from_rotation_z((r(k + 2) - 0.5) * 0.3)).with_scale(Vec3::new(h * 0.16, h, h * 0.16)));
                deck.circles.push((p, (h * 0.13).min(2.5)));
            }
            strew(commands, put, deck, 40, 2.0, &wm.ice_rock);
        }
        (1, 1) => {
            // A dead, frozen forest: bare trees white with rime.
            for k in 0..38 {
                bare(commands, put, deck, spot(k, 6.0), 0.7 + r(k) * 0.6, k, &wm.frost);
            }
            for k in 40..46 {
                crystal(commands, put, deck, spot(k, 10.0), 0.5 + r(k) * 0.6, k);
            }
            strew(commands, put, deck, 30, 1.5, &wm.ice_rock);
        }
        (1, 2) => {
            cave(commands, put, deck, spot(1, 25.0), 8.0, 10, &wm.ice_rock, &wm.crystal);
            cave(commands, put, deck, spot(2, 45.0), 6.0, 30, &wm.ice_rock, &wm.crystal);
            for k in 0..3 {
                arch(commands, put, deck, spot(k + 5, 15.0), 5.0 + r(k) * 4.0, r(k) * 6.0, &wm.ice);
            }
            for k in 10..18 {
                crystal(commands, put, deck, spot(k, 12.0), 0.5 + r(k) * 1.2, k);
            }
            strew(commands, put, deck, 30, 2.0, &wm.ice_rock);
        }
        (1, _) => {
            // Barren: wind-scoured boulders and a ring of standing stones.
            for k in 0..22 {
                boulder(commands, put, deck, spot(k, 8.0), 0.8 + r(k) * 3.0, k, &wm.ice_rock);
            }
            let c = spot(40, 20.0);
            for k in 0..9 {
                let a = k as f32 / 9.0 * std::f32::consts::TAU;
                let p = c + Vec2::new(a.cos(), a.sin()) * 9.0;
                put(commands, wm.slab.clone(), &wm.ice_rock, Transform::from_translation(at(p, 2.0)).with_rotation(Quat::from_rotation_y(-a) * Quat::from_rotation_z((r(k + 50) - 0.5) * 0.15)).with_scale(Vec3::new(1.6, 4.0, 0.8)));
                deck.circles.push((p, 0.9));
            }
            for k in 50..55 {
                crystal(commands, put, deck, spot(k, 10.0), 0.4 + r(k) * 0.8, k);
            }
            strew(commands, put, deck, 40, 1.2, &wm.ice_rock);
        }
        // --- Cinder: volcanic ------------------------------------------------
        (2, 0) => {
            // Lava pools among burnt-out trees.
            for k in 0..12 {
                let p = spot(k, 10.0);
                let rad = 2.0 + r(k) * 6.0;
                put(commands, wm.disc.clone(), &wm.lava, Transform::from_translation(at(p, 0.08)).with_rotation(upright(p)).with_scale(Vec3::new(rad, 1.0, rad * (0.6 + r(k + 1)))));
                deck.circles.push((p, rad * 0.8));
                // A crust of black rock round each.
                for j in 0..6 {
                    let a = j as f32 / 6.0 * std::f32::consts::TAU + r(k * 7 + j);
                    let q = p + Vec2::new(a.cos(), a.sin()) * rad * 1.05;
                    boulder(commands, put, deck, q, 0.5 + r(k * 9 + j) * 0.8, k * 20 + j, &wm.basalt);
                }
                if rad > 5.0 {
                    commands.spawn((PointLight { color: Color::srgb(1.0, 0.4, 0.1), intensity: 2.0e6, range: 40.0, ..default() }, Transform::from_translation(at(p, 4.0)), ChildOf(e)));
                }
            }
            for k in 20..34 {
                bare(commands, put, deck, spot(k, 8.0), 0.6 + r(k) * 0.5, k, &wm.charred);
            }
            strew(commands, put, deck, 30, 1.6, &wm.basalt);
        }
        (2, 1) => {
            // Groves of hexagonal basalt columns, stepped like organ pipes.
            for g in 0..5 {
                let c = spot(g, 12.0);
                for k in 0..16 {
                    let o = Vec2::new(r(g * 20 + k) - 0.5, r(g * 30 + k) - 0.5) * 8.0;
                    let p = c + o;
                    let h = (2.0 + r(g * 40 + k) * 4.0) + (8.0 - o.length()).max(0.0) * 0.9;
                    put(commands, wm.hex.clone(), &wm.basalt, Transform::from_translation(at(p, h * 0.5 - 0.3)).with_rotation(Quat::from_rotation_y(r(g * 50 + k) * 6.0)).with_scale(Vec3::new(0.9, h, 0.9)));
                    deck.circles.push((p, 0.8));
                }
            }
            strew(commands, put, deck, 40, 1.4, &wm.basalt);
        }
        (2, 2) => {
            cave(commands, put, deck, spot(1, 25.0), 8.0, 10, &wm.basalt, &wm.lava);
            for k in 0..8 {
                hoodoo(commands, put, deck, spot(k + 4, 15.0), 4.0 + r(k) * 6.0, k * 3, &wm.basalt);
            }
            strew(commands, put, deck, 30, 2.0, &wm.basalt);
        }
        (2, _) => {
            // Ash plain: steaming vents ringed with clinker, dead trees.
            for k in 0..16 {
                let p = spot(k, 6.0);
                put(commands, wm.disc.clone(), &wm.lava, Transform::from_translation(at(p, 0.05)).with_rotation(upright(p)).with_scale(Vec3::new(0.5, 1.0, 0.5)));
                for j in 0..5 {
                    let a = j as f32 / 5.0 * std::f32::consts::TAU;
                    boulder(commands, put, deck, p + Vec2::new(a.cos(), a.sin()) * 0.9, 0.4 + r(k * 5 + j) * 0.4, k * 10 + j, &wm.basalt);
                }
            }
            for k in 20..30 {
                bare(commands, put, deck, spot(k, 8.0), 0.6 + r(k) * 0.5, k, &wm.charred);
            }
            strew(commands, put, deck, 40, 1.8, &wm.basalt);
        }
        // --- Ochre: desert ---------------------------------------------------
        (_, 0) => {
            // A rocky desert garden: boulders and stands of cactus.
            for k in 0..24 {
                boulder(commands, put, deck, spot(k, 10.0), 0.6 + r(k) * 2.4, k, &wm.sandstone);
            }
            for k in 30..58 {
                cactus(commands, put, deck, spot(k, 6.0), 0.7 + r(k) * 0.6, k);
            }
            strew(commands, put, deck, 30, 1.0, &wm.sandstone);
        }
        (_, 1) => {
            for k in 0..4 {
                arch(commands, put, deck, spot(k, 20.0), 7.0 + r(k) * 8.0, r(k) * 6.0, &wm.sandstone);
            }
            for k in 4..12 {
                let p = spot(k, 15.0);
                let h = 8.0 + r(k) * 16.0;
                put(commands, wm.tex_rocks[k as usize % 5].clone(), &wm.sandstone, Transform::from_translation(at(p, h * 0.45)).with_rotation(Quat::from_rotation_y(r(k + 3) * 6.0)).with_scale(Vec3::new(4.0, h * 0.5, 3.5)));
                deck.circles.push((p, 3.2));
            }
            for k in 20..30 {
                cactus(commands, put, deck, spot(k, 8.0), 0.6 + r(k) * 0.6, k);
            }
            strew(commands, put, deck, 35, 1.5, &wm.sandstone);
        }
        (_, 2) => {
            // An oasis: a pool ringed with palms, cactus on the dry ground
            // beyond.
            let c = spot(0, 10.0);
            put(commands, wm.disc.clone(), &wm.water, Transform::from_translation(at(c, 0.05)).with_rotation(upright(c)).with_scale(Vec3::new(12.0, 1.0, 9.0)));
            for k in 0..16 {
                let a = k as f32 / 16.0 * std::f32::consts::TAU;
                let p = c + Vec2::new(a.cos() * 15.0, a.sin() * 12.0) + Vec2::new(r(k) - 0.5, r(k + 1) - 0.5) * 5.0;
                palm(commands, p, 0.7 + r(k + 2) * 0.4, k);
                deck.circles.push((p, 0.3));
            }
            for k in 20..34 {
                cactus(commands, put, deck, spot(k, 25.0), 0.6 + r(k) * 0.6, k);
            }
            strew(commands, put, deck, 25, 1.2, &wm.sandstone);
        }
        (_, _) => {
            for k in 0..12 {
                hoodoo(commands, put, deck, spot(k, 10.0), 5.0 + r(k) * 10.0, k * 3, &wm.sandstone);
            }
            for k in 20..30 {
                bare(commands, put, deck, spot(k, 8.0), 0.6 + r(k) * 0.4, k, &wm.bleached);
            }
            for k in 30..40 {
                cactus(commands, put, deck, spot(k, 8.0), 0.6 + r(k) * 0.6, k);
            }
            strew(commands, put, deck, 30, 1.2, &wm.sandstone);
        }
    };
    emit(commands, &mut put, deck);
    caves.into_inner()
}

struct WorldMats {
    bark: Handle<StandardMaterial>,
    leaf: Handle<StandardMaterial>,
    frost: Handle<StandardMaterial>,
    fungus: Handle<StandardMaterial>,
    water: Handle<StandardMaterial>,
    torus: Handle<Mesh>,
    trunk: Handle<Mesh>,
    slab: Handle<Mesh>,
    hex: Handle<Mesh>,
    reed: Handle<Mesh>,
    ground: Handle<StandardMaterial>,
    ice: Handle<StandardMaterial>,
    ice_rock: Handle<StandardMaterial>,
    crystal: Handle<StandardMaterial>,
    basalt: Handle<StandardMaterial>,
    lava: Handle<StandardMaterial>,
    sandstone: Handle<StandardMaterial>,
    bloom: Handle<StandardMaterial>,
    shard: Handle<Mesh>,
    disc: Handle<Mesh>,
    ball: Handle<Mesh>,
    rocks: Vec<Handle<Mesh>>,
    /// Rocks with texture coordinates for a tiled stone photo.
    tex_rocks: Vec<Handle<Mesh>>,
    charred: Handle<StandardMaterial>,
    bleached: Handle<StandardMaterial>,
    cactus: Handle<StandardMaterial>,
}

impl WorldMats {
    fn new(materials: &mut Assets<StandardMaterial>, meshes: &mut Assets<Mesh>, assets: &AssetServer) -> Self {
        use bevy::image::{ImageAddressMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor};
        let repeat = |s: &mut ImageLoaderSettings| {
            s.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor { address_mode_u: ImageAddressMode::Repeat, address_mode_v: ImageAddressMode::Repeat, ..ImageSamplerDescriptor::linear() });
        };
        let tex = |p: &str| -> Handle<Image> { assets.load_with_settings(p.to_string(), repeat) };
        let stone = |materials: &mut Assets<StandardMaterial>, p: &str, c: Color, rough: f32| materials.add(StandardMaterial { base_color: c, base_color_texture: Some(tex(p)), perceptual_roughness: rough, reflectance: 0.2, ..default() });
        let dark = "polyhaven/dark_rock_02/albedo.jpg";
        let ice_rock_t = stone(materials, dark, Color::srgb(0.85, 0.92, 1.05), 0.6);
        let basalt_t = stone(materials, dark, Color::srgb(0.5, 0.47, 0.46), 0.85);
        let sandstone_t = stone(materials, "polyhaven/rock_boulder_cracked/albedo.jpg", Color::srgb(1.05, 0.9, 0.78), 0.95);
        let bark_t = || tex("flora/bark.jpg");
        let charred = materials.add(StandardMaterial { base_color: Color::srgb(0.2, 0.18, 0.17), base_color_texture: Some(bark_t()), perceptual_roughness: 0.95, ..default() });
        let bleached = materials.add(StandardMaterial { base_color: Color::srgb(1.2, 1.1, 0.95), base_color_texture: Some(bark_t()), perceptual_roughness: 0.9, ..default() });
        let frost_t = materials.add(StandardMaterial { base_color: Color::srgb(1.35, 1.42, 1.55), base_color_texture: Some(bark_t()), perceptual_roughness: 0.7, ..default() });
        let cactus = materials.add(StandardMaterial { base_color: Color::srgb(0.3, 0.42, 0.27), perceptual_roughness: 0.55, reflectance: 0.35, ..default() });
        let tex_rocks = (0..5)
            .map(|i| {
                let mut m = rock(520 + i, 0.9, 2);
                crate::meshes::reproject_uvs(&mut m, Vec3::ZERO, 0.5);
                meshes.add(m)
            })
            .collect();
        // (Matte ground: no grey sheen of sky off it at a low angle.)
        let ground = materials.add(StandardMaterial { base_color: Color::WHITE, perceptual_roughness: 1.0, reflectance: 0.0, ..default() });
        let (ice_rock, basalt, sandstone) = (ice_rock_t, basalt_t, sandstone_t);
        Self {
            bark: materials.add(StandardMaterial { base_color: Color::srgb(0.3, 0.22, 0.15), perceptual_roughness: 0.9, ..default() }),
            leaf: materials.add(StandardMaterial { base_color: Color::srgb(0.16, 0.42, 0.18), perceptual_roughness: 0.75, ..default() }),
            frost: frost_t,
            fungus: materials.add(StandardMaterial { base_color: Color::srgb(0.3, 0.9, 0.7), emissive: LinearRgba::rgb(0.5, 3.0, 2.0), ..default() }),
            water: materials.add(StandardMaterial { base_color: Color::srgba(0.12, 0.3, 0.38, 0.8), alpha_mode: AlphaMode::Blend, perceptual_roughness: 0.05, reflectance: 0.8, ..default() }),
            torus: meshes.add(Torus::new(0.75, 1.0)),
            trunk: meshes.add(Cylinder::new(1.0, 1.0)),
            slab: meshes.add(Cuboid::new(1.0, 0.1, 1.0)),
            hex: meshes.add(Cylinder::new(0.5, 1.0).mesh().resolution(6).build()),
            reed: meshes.add(Cone { radius: 0.12, height: 1.2 }),
            ground,
            ice: materials.add(StandardMaterial { base_color: Color::srgba(0.55, 0.78, 0.98, 0.8), emissive: LinearRgba::rgb(0.02, 0.07, 0.12), perceptual_roughness: 0.06, reflectance: 0.8, alpha_mode: AlphaMode::Blend, ..default() }),
            ice_rock,
            crystal: materials.add(StandardMaterial { base_color: Color::srgb(0.3, 0.7, 1.0), emissive: LinearRgba::rgb(0.6, 2.5, 5.0), ..default() }),
            basalt,
            lava: materials.add(StandardMaterial { base_color: Color::srgb(1.0, 0.4, 0.1), emissive: LinearRgba::rgb(14.0, 4.0, 0.6), ..default() }),
            sandstone,
            bloom: materials.add(StandardMaterial { base_color: Color::srgb(0.9, 0.3, 0.6), emissive: LinearRgba::rgb(1.5, 0.3, 0.8), ..default() }),
            shard: meshes.add(shard()),
            disc: meshes.add(Cylinder::new(1.0, 0.1)),
            ball: meshes.add(Sphere::new(1.0).mesh().ico(3).unwrap()),
            rocks: (0..5).map(|i| meshes.add(rock(500 + i, 0.9, 2))).collect(),
            tex_rocks,
            charred,
            bleached,
            cactus,
        }
    }
}


/// Debug: BTF_LAND=<1-3> sets you down on foot on that world at launch.
fn debug_land(
    mut commands: Commands,
    mut done: Local<u32>,
    surfaces: Query<(Entity, &crate::moon::Surface)>,
    mut player: Single<(Entity, &mut Transform, &mut crate::player::Player), Without<crate::moon::Surface>>,
    mut index: ResMut<crate::moon::PatchIndex>,
    sites: Res<crate::sites::SitePlaces>,
    zone: Query<Entity, With<crate::moon::MoonDeck>>,
) {
    let Some(w) = std::env::var("BTF_LAND").ok().and_then(|v| v.parse::<u8>().ok()) else { return };
    *done += 1;
    if *done != 5 {
        return;
    }
    // (BTF_LAND=0 BTF_LAND_ZONE=1: on foot in the jungle moon's landing zone.)
    let zone = zone.single().ok().filter(|_| w == 0 && std::env::var_os("BTF_LAND_ZONE").is_some());
    // (BTF_HOVER_DIR given: there, not by the world's set piece.)
    let free = std::env::var_os("BTF_HOVER_DIR").is_some();
    let site = near_site(&sites, w).filter(|_| !free);
    let n = site.unwrap_or_else(hover_dir);
    set_down(&mut commands, &surfaces, &mut player, &mut index, &sites, zone, w, n, site.is_some());
}

/// Where the hover and landing tests go: BTF_HOVER_DIR=x,y,z, else a
/// default spot.
fn hover_dir() -> Vec3 {
    std::env::var("BTF_HOVER_DIR").ok().map(|v| v.split(',').filter_map(|x| x.parse::<f32>().ok()).collect::<Vec<_>>()).filter(|n| n.len() == 3).map(|n| Vec3::new(n[0], n[1], n[2])).unwrap_or(Vec3::new(0.3, 1.0, 0.2)).normalize()
}

/// Puts you on foot on world `w`, where direction `n` (planet-local) meets
/// the ground, or in `zone` (the jungle moon's landing zone) if given;
/// `face_site`: turned toward the world's set piece.
#[allow(clippy::too_many_arguments)]
fn set_down(
    commands: &mut Commands,
    surfaces: &Query<(Entity, &crate::moon::Surface)>,
    player: &mut Single<(Entity, &mut Transform, &mut crate::player::Player), Without<crate::moon::Surface>>,
    index: &mut crate::moon::PatchIndex,
    sites: &crate::sites::SitePlaces,
    zone: Option<Entity>,
    w: u8,
    n: Vec3,
    face_site: bool,
) {
    if let Some(z) = zone {
        let (pe, ref mut tf, ref mut p) = **player;
        p.mode = crate::player::Mode::Walking;
        tf.translation = Vec3::new(20.0, 0.0, 20.0);
        tf.rotation = Quat::IDENTITY;
        commands.entity(pe).insert(ChildOf(z));
        return;
    }
    let Some((e, _)) = surfaces.iter().find(|(_, s)| s.world == w) else { return };
    let (patch, ptf, _) = crate::moon::patch_at(commands, index, e, w, n * base(w));
    let (pe, ref mut tf, ref mut p) = **player;
    p.mode = crate::player::Mode::Walking;
    tf.rotation = Quat::IDENTITY;
    // Where n meets the ground, in the patch.
    let at = ptf.compute_affine().inverse().transform_point3(n * crate::planet::surface_radius_on(w, n));
    tf.translation = Vec3::new(at.x, 0.0, at.z);
    // Next to a site: face it.
    if let (true, Some((_, st))) = (face_site, sites.0.iter().find(|(sw, _)| *sw == w)) {
        let to = ptf.compute_affine().inverse().transform_point3(st.translation) - tf.translation;
        p.yaw = (-to.x).atan2(-to.z);
        p.body_yaw = p.yaw;
    }
    commands.entity(pe).insert(ChildOf(patch));
}

/// An underground level under a cave mouth: three chambers joined by
/// tunnels, stalagmites and stalactites, glowing growths, an underground lake.
#[allow(clippy::too_many_arguments)]
fn cavern(commands: &mut Commands, meshes: &mut Assets<Mesh>, wm: &WorldMats, m: &crate::ship::Mats, patch: Entity, ground: &crate::ship::Ground, world: u8, at: Vec2, seed: i32) -> Entity {
    use crate::ship::{arch, Builder, Style};
    let r = |k: i32| hash3(seed, k, 77, 5150);
    let (rock, glow) = match world {
        1 => (wm.ice_rock.clone(), wm.crystal.clone()),
        2 => (wm.basalt.clone(), wm.lava.clone()),
        3 => (wm.sandstone.clone(), wm.crystal.clone()),
        _ => (wm.sandstone.clone(), wm.fungus.clone()),
    };
    let depth = 40.0;
    let e = commands
        .spawn((
            Name::new("Cavern"),
            crate::moon::NoAir,
            Transform::from_xyz(at.x, ground.height(at) - depth, at.y),
            Visibility::default(),
            ChildOf(patch),
        ))
        .id();
    let style = Style { wall: rock.clone(), floor: rock.clone(), ceiling: rock.clone(), trim: rock.clone(), tile: 3.0 };
    let mut b = Builder { c: commands, meshes, parent: e, deck: Deck::default(), height: 9.0, style };
    // Chamber A (you arrive here), tunnels east and south.
    b.room(-12.0, 12.0, -12.0, 12.0, m);
    b.wall_x(-12.0, -12.0, 12.0, &[], m);
    b.wall_x(12.0, -12.0, 12.0, &[arch(-2.0, 2.0, 4.0)], m);
    b.wall_z(-12.0, -12.0, 12.0, &[], m);
    b.wall_z(12.0, -12.0, 12.0, &[arch(-2.0, 2.0, 4.0)], m);
    b.height = 4.0;
    b.room(12.0, 30.0, -2.0, 2.0, m);
    b.wall_x(-2.0, 12.0, 30.0, &[], m);
    b.wall_x(2.0, 12.0, 30.0, &[], m);
    b.room(-2.0, 2.0, 12.0, 28.0, m);
    b.wall_z(-2.0, 12.0, 28.0, &[], m);
    b.wall_z(2.0, 12.0, 28.0, &[], m);
    // Chamber B: the crystal (or fungus) grotto.
    b.height = 11.0;
    b.room(30.0, 50.0, -10.0, 10.0, m);
    b.wall_x(-10.0, 30.0, 50.0, &[], m);
    b.wall_x(10.0, 30.0, 50.0, &[], m);
    b.wall_z(30.0, -10.0, 10.0, &[arch(-2.0, 2.0, 4.0)], m);
    b.wall_z(50.0, -10.0, 10.0, &[], m);
    // Chamber C: the underground lake.
    b.height = 8.0;
    b.room(-14.0, 14.0, 28.0, 48.0, m);
    b.wall_x(28.0, -14.0, 14.0, &[arch(-2.0, 2.0, 4.0)], m);
    b.wall_x(48.0, -14.0, 14.0, &[], m);
    b.wall_z(-14.0, 28.0, 48.0, &[], m);
    b.wall_z(14.0, 28.0, 48.0, &[], m);
    let rock_mesh = |k: i32| wm.rocks[(r(k) * wm.rocks.len() as f32) as usize % wm.rocks.len()].clone();
    // Stalagmites and stalactites, boulders along the walls.
    for (cx, cz, hx, hz, top, n) in [(0.0f32, 0.0f32, 10.0f32, 10.0f32, 9.0f32, 14), (40.0, 0.0, 8.5, 8.5, 11.0, 12), (0.0, 38.0, 12.0, 8.5, 8.0, 10)] {
        for k in 0..n {
            let p = Vec2::new(cx + (r(k * 3 + cx as i32) - 0.5) * 2.0 * hx, cz + (r(k * 5 + cz as i32) - 0.5) * 2.0 * hz);
            // Keep the middle of each chamber (and the arrival point) clear.
            if p.distance(Vec2::new(cx, cz)) < 4.0 {
                continue;
            }
            let h = 1.0 + r(k * 7 + 1) * 3.5;
            b.mesh_handle(wm.shard.clone(), &rock, Transform::from_xyz(p.x, h * 0.45, p.y).with_scale(Vec3::new(0.35 + h * 0.08, h, 0.35 + h * 0.08)));
            b.deck.circles.push((p, 0.3 + h * 0.07));
            let hang = Vec2::new(cx + (r(k * 11 + 2) - 0.5) * 2.0 * hx, cz + (r(k * 13 + 2) - 0.5) * 2.0 * hz);
            let hl = 0.8 + r(k * 17) * 2.5;
            b.mesh_handle(wm.shard.clone(), &rock, Transform::from_xyz(hang.x, top - hl * 0.45, hang.y).with_rotation(Quat::from_rotation_x(std::f32::consts::PI)).with_scale(Vec3::new(0.3 + hl * 0.07, hl, 0.3 + hl * 0.07)));
        }
        for k in 0..6 {
            let a = r(k * 19 + cx as i32) * std::f32::consts::TAU;
            let p = Vec2::new(cx + a.cos() * (hx - 1.0), cz + a.sin() * (hz - 1.0));
            b.mesh_handle(rock_mesh(k), &rock, Transform::from_xyz(p.x, 0.6, p.y).with_scale(Vec3::splat(1.2 + r(k) * 1.5)));
            b.deck.circles.push((p, 1.2));
        }
    }
    // Glowing growths, each with a little light of its own.
    for k in 0..10 {
        let p = Vec2::new(40.0 + (r(k * 23) - 0.5) * 16.0, (r(k * 29) - 0.5) * 16.0);
        for j in 0..3 {
            let o = Vec2::new(r(k * 31 + j) - 0.5, r(k * 37 + j) - 0.5) * 0.8;
            b.mesh_handle(wm.shard.clone(), &glow, Transform::from_xyz(p.x + o.x, 0.4, p.y + o.y).with_rotation(Quat::from_rotation_z((r(k + j) - 0.5) * 0.8)).with_scale(Vec3::new(0.15, 0.6 + r(k * 41 + j) * 0.9, 0.15)));
        }
        b.point_light(Vec3::new(p.x, 1.2, p.y), Color::srgb(0.4, 0.95, 0.8), 160_000.0, 12.0, false);
    }
    for (x, z) in [(0.0f32, 0.0f32), (0.0, 38.0)] {
        b.point_light(Vec3::new(x + 3.0, 2.0, z + 3.0), Color::srgb(0.35, 0.7, 0.9), 220_000.0, 20.0, false);
    }
    for p in [Vec3::new(21.0, 2.5, 0.0), Vec3::new(0.0, 2.5, 20.0), Vec3::new(-8.0, 3.0, 44.0), Vec3::new(8.0, 3.0, 32.0)] {
        b.point_light(p, Color::srgb(0.3, 0.6, 0.85), 120_000.0, 14.0, false);
    }
    // The lake.
    b.mesh_handle(wm.disc.clone(), &wm.water, Transform::from_xyz(0.0, 0.05, 40.0).with_scale(Vec3::new(9.0, 1.0, 5.0)));
    b.deck.circles.push((Vec2::new(-3.0, 40.0), 4.8));
    b.deck.circles.push((Vec2::new(3.0, 40.0), 4.8));
    // The way back up.
    b.mesh_handle(wm.shard.clone(), &glow, Transform::from_xyz(0.0, 3.5, -10.5).with_scale(Vec3::new(0.2, 1.0, 0.2)));
    b.deck.hatches.push(crate::ship::Hatch { pos: Vec3::new(0.0, 0.0, -10.0), label: "CLIMB BACK TO THE SURFACE", target: Some(patch), arrive: Vec3::new(at.x, 0.0, at.y + 1.5) });
    let deck = std::mem::take(&mut b.deck);
    commands.entity(e).insert(deck);
    e
}

/// Debug: BTF_CAVE=1 drops you into the first cavern that appears.
fn debug_cave(mut commands: Commands, mut done: Local<bool>, caverns: Query<(Entity, &Name), With<Deck>>, mut player: Single<(Entity, &mut Transform, &mut crate::player::Player)>) {
    if *done || std::env::var_os("BTF_CAVE").is_none() {
        return;
    }
    let Some((e, _)) = caverns.iter().find(|(_, n)| n.as_str() == "Cavern") else { return };
    *done = true;
    let (pe, ref mut tf, ref mut p) = *player;
    p.mode = crate::player::Mode::Walking;
    p.yaw = -1.2;
    tf.translation = Vec3::new(2.0, 0.0, -6.0);
    commands.entity(pe).insert(ChildOf(e));
}

/// Debug: BTF_HOVER=<world> parks your freighter 600 m above that world, at
/// the helm with the chase camera (to watch the ground appear on approach).
fn debug_hover(
    mut done: Local<u32>,
    surfaces: Query<(&GlobalTransform, &crate::moon::Surface)>,
    mut ship: Query<(Entity, &mut crate::ship::Ship, &mut Transform, Has<crate::ship::PlayerShip>), Without<crate::player::Player>>,
    mut player: Single<(&mut crate::player::Player, &mut Transform, &ChildOf), Without<crate::ship::Ship>>,
    mut controls: ResMut<crate::player::Controls>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    sites: Res<crate::sites::SitePlaces>,
    parents: Query<&ChildOf>,
) {
    let Some(w) = std::env::var("BTF_HOVER").ok().and_then(|v| v.parse::<u8>().ok()) else { return };
    // (BTF_HOVER_SHIP=1: whatever ship you're flying, once you fly one.)
    let any = std::env::var_os("BTF_HOVER_SHIP").is_some();
    let flying = {
        let d = player.2.parent();
        let up = parents.get(d).map(|p| p.parent()).ok();
        ship.iter().find(|s| s.0 == d || Some(s.0) == up).map(|s| s.0).filter(|_| player.0.flying())
    };
    if any && flying.is_none() && *done < 5 {
        return;
    }
    *done += 1;
    if *done < 5 {
        return;
    }
    let Some((gt, s)) = surfaces.iter().find(|(_, s)| s.world == w) else { return };
    let pick = if any { flying } else { ship.iter().find(|s| s.3).map(|s| s.0) };
    let Some(Ok((_, mut sh, mut tf, _))) = pick.map(|e| ship.get_mut(e)) else { return };
    // (BTF_HOVER_DIR=x,y,z: over that point of the world instead.)
    let n = near_site(&sites, w).unwrap_or_else(hover_dir);
    let ground = crate::planet::surface_radius_on(w, n).max(s.radius);
    let world_n = gt.rotation() * n;
    // BTF_HOVER_ALT: hover height (default 600 m). BTF_HOVER_LAND: press G
    // (land) after a few seconds there.
    let alt = std::env::var("BTF_HOVER_ALT").ok().and_then(|v| v.parse::<f32>().ok()).unwrap_or(600.0);
    let at = gt.transform_point(n * (ground + alt));
    if std::env::var_os("BTF_HOVER_LAND").is_some() && *done >= 200 {
        if *done == 200 {
            keys.press(KeyCode::KeyG);
        }
        return;
    }
    if *done == 5 && !any {
        let (ref mut p, ref mut ptf, _) = *player;
        p.mode = crate::player::Mode::Piloting;
        ptf.translation = p.seat;
        controls.external = true;
        // (BTF_ORBIT=yaw,pitch: where the chase camera looks from.)
        controls.orbit = std::env::var("BTF_ORBIT").ok().map(|v| v.split(',').filter_map(|x| x.parse::<f32>().ok()).collect::<Vec<_>>()).filter(|n| n.len() == 2).map(|n| Vec2::new(n[0], n[1])).unwrap_or(Vec2::new(0.4, -0.5));
    }
    // BTF_HOVER_DROP: after a moment, let go and fall at the ground (tests
    // terrain collision).
    if std::env::var_os("BTF_HOVER_DROP").is_some() && *done > 60 {
        if *done == 61 {
            sh.vel = -world_n * 40.0;
        }
        return;
    }
    // Hold station there, nose level with the horizon, looking down a little.
    tf.translation = at;
    tf.rotation = Quat::from_rotation_arc(Vec3::Y, world_n) * Quat::from_rotation_x(-0.25);
    sh.vel = Vec3::ZERO;
}

/// BTF_AT_SITE=<metres>: put the hover/land tests that far out from the
/// world's set piece (on its +z side, facing it).
fn near_site(sites: &crate::sites::SitePlaces, w: u8) -> Option<Vec3> {
    let d = std::env::var("BTF_AT_SITE").ok()?.parse::<f32>().ok()?;
    site_dir(sites, w, d)
}

/// The direction (planet-local) `d` metres out from world `w`'s set piece.
fn site_dir(sites: &crate::sites::SitePlaces, w: u8, d: f32) -> Option<Vec3> {
    let (_, tf) = sites.0.iter().find(|(sw, _)| *sw == w)?;
    Some(tf.transform_point(Vec3::new(0.0, 0.0, d)).normalize())
}

/// F6-F9 go straight to a world: the jungle moon, Rime, Cinder, Ochre. At
/// the helm of a ship in flight, the ship goes, hovering 600 m up over the
/// landing ground (G lands); otherwise you're set down on foot there.
#[allow(clippy::too_many_arguments)]
fn world_keys(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    surfaces: Query<(Entity, &crate::moon::Surface)>,
    globes: Query<&GlobalTransform, With<crate::moon::Surface>>,
    mut player: Single<(Entity, &mut Transform, &mut crate::player::Player), Without<crate::moon::Surface>>,
    mut ships: Query<(&mut crate::ship::Ship, &mut Transform, Has<ChildOf>), (Without<crate::player::Player>, Without<crate::moon::Surface>)>,
    parents: Query<&ChildOf>,
    mut index: ResMut<crate::moon::PatchIndex>,
    sites: Res<crate::sites::SitePlaces>,
    zone: Query<(Entity, &GlobalTransform), With<crate::moon::MoonDeck>>,
    time: Res<Time>,
) {
    // (Testing: BTF_GOTO=<seconds>:<world>,... does the same at those times.)
    let scripted = std::env::var("BTF_GOTO").ok().and_then(|v| {
        let (t0, t1) = (time.elapsed_secs() - time.delta_secs(), time.elapsed_secs());
        v.split(',').filter_map(|s| s.split_once(':')).filter_map(|(a, b)| Some((a.parse::<f32>().ok()?, b.parse::<u8>().ok()?))).find(|(t, _)| *t > t0 && *t <= t1).map(|(_, w)| w)
    });
    let Some(w) = scripted.or_else(|| [KeyCode::F6, KeyCode::F7, KeyCode::F8, KeyCode::F9].iter().position(|k| keys.just_pressed(*k)).map(|i| i as u8)) else { return };
    let Some((world, s)) = surfaces.iter().find(|(_, s)| s.world == w) else { return };
    // Rime, Cinder, Ochre: beside the set piece; the jungle moon: its landing zone.
    let Ok(gt) = globes.get(world) else { return };
    let zone = zone.single().ok().filter(|_| w == 0);
    let n = match zone {
        Some((_, z)) => gt.affine().inverse().transform_point3(z.translation()).normalize(),
        None => site_dir(&sites, w, 80.0).unwrap_or_else(hover_dir),
    };
    // The ship you're flying, if it's flying free (not docked, landed or held).
    let flying = player.2.flying()
        .then(|| parents.iter_ancestors(player.0).find(|a| ships.contains(*a)))
        .flatten()
        .filter(|e| ships.get(*e).is_ok_and(|(sh, _, held)| !sh.docked && !held));
    if let Some(e) = flying {
        let ground = crate::planet::surface_radius_on(w, n).max(s.radius);
        let up = gt.rotation() * n;
        if let Ok((mut sh, mut tf, _)) = ships.get_mut(e) {
            tf.translation = gt.transform_point(n * (ground + 600.0));
            tf.rotation = Quat::from_rotation_arc(Vec3::Y, up) * Quat::from_rotation_x(-0.25);
            sh.vel = Vec3::ZERO;
            sh.ang_vel = Vec3::ZERO;
        }
        info!("F{}: flying to world {w}", 6 + w);
        return;
    }
    set_down(&mut commands, &surfaces, &mut player, &mut index, &sites, zone.map(|z| z.0), w, n, w != 0);
    info!("F{}: on foot on world {w}", 6 + w);
}

/// A world's terrain as one coarse mesh (for seeing it from orbit and past
/// the cells laid near you): a UV sphere (texture coordinates kept for the
/// world's map) pushed out to the terrain, 6 m under the true ground.
pub fn globe(world: u8, radius: f32) -> Mesh {
    let _ = radius;
    let mut m = Sphere::new(1.0).mesh().uv(256, 128);
    let mut col = Vec::new();
    if let Some(bevy::mesh::VertexAttributeValues::Float32x3(pos)) = m.attribute_mut(Mesh::ATTRIBUTE_POSITION) {
        for p in pos.iter_mut() {
            let n = Vec3::from(*p).normalize_or(Vec3::Y);
            *p = (n * (surface_radius(world, n) - 6.0)).to_array();
            let c = ground_color(world, n, height(world, n));
            col.push([c.x, c.y, c.z, 1.0]);
        }
    }
    m.insert_attribute(Mesh::ATTRIBUTE_COLOR, col);
    m.compute_smooth_normals();
    m
}

/// Multiplayer: a world point to be set down at on foot (beside the host,
/// who's out on a world). Used once, then taken away.
#[derive(Resource)]
pub struct JoinAt(pub Vec3);

#[allow(clippy::too_many_arguments)]
fn join_beside(
    mut commands: Commands,
    at: Option<Res<JoinAt>>,
    surfaces: Query<(Entity, &crate::moon::Surface)>,
    globes: Query<&GlobalTransform, With<crate::moon::Surface>>,
    remotes: Query<(&crate::net::Remote, &GlobalTransform)>,
    mut player: Single<(Entity, &mut Transform, &mut crate::player::Player), Without<crate::moon::Surface>>,
    mut index: ResMut<crate::moon::PatchIndex>,
    sites: Res<crate::sites::SitePlaces>,
    mut tries: Local<u32>,
) {
    let Some(at) = at else {
        *tries = 0;
        return;
    };
    // Where the host is now (their figure here), else where we heard.
    let at = remotes.iter().find(|(r, _)| r.id == 0).map_or(at.0, |(_, g)| g.translation() + g.right().as_vec3() * 1.5);
    // The world they're on: the nearest whose ground is near them.
    let near = surfaces.iter().filter_map(|(e, s)| globes.get(e).ok().map(|g| (s, g))).map(|(s, g)| (s.world, g.affine().inverse().transform_point3(at), s.radius)).filter(|(_, l, r)| l.length() < r * 1.1 + 2000.0).min_by(|a, b| (a.1.length() - a.2).abs().total_cmp(&(b.1.length() - b.2).abs()));
    let Some((w, local, _)) = near else {
        // (Not yet, perhaps: the worlds may not be where they'll be till
        // everything's settled. Try again for a while.)
        *tries += 1;
        if *tries < 600 {
            return;
        }
        commands.remove_resource::<JoinAt>();
        for (e, s) in &surfaces {
            if let Ok(g) = globes.get(e) {
                info!("net:   world {} at {:.0?}: {:.0} m from its middle (radius {:.0})", s.world, g.translation(), g.affine().inverse().transform_point3(at).length(), s.radius);
            }
        }
        info!("net: no world near {:.1?} to set down on", at);
        return;
    };
    commands.remove_resource::<JoinAt>();
    info!("net: set down beside the host on world {w} (after {} tries)", *tries + 1);
    set_down(&mut commands, &surfaces, &mut player, &mut index, &sites, None, w, local.normalize(), false);
}
