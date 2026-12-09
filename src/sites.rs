//! Something on every world. The jungle moon has the wreck of the *Meridian*;
//! the others each get a set piece in the spirit of the old pulp covers:
//!
//! - **Rime: the Glass City.** A dead city of crystal domes and spires,
//!   half swallowed by the ice. Something enormous sleeps under the great
//!   dome. An expedition camp at the edge, abandoned.
//! - **Cinder: the Iron Colossus.** A three-legged war machine as tall as a
//!   tower, frozen mid-stride over a lava lake, and the ore hauler that came
//!   down beside it and never left.
//! - **Ochre: the Sky Harbour.** A ruined port of tiered towers with landing
//!   discs, a needle mast and a half-buried ring gate, and a flying saucer
//!   nose-down in the dunes.
//!
//! Each site sits in its world's daylight, on the real terrain, with its
//! own ground laid permanently under it (so it never floats over the
//! low-detail globe), walls you can't walk through, notes to scan, and
//! creatures that wander it (animated: see skins.rs).

use bevy::{light::NotShadowCaster, prelude::*};

use crate::{gear::Scannable, map::Poi, moon::Surface, ship::Ground, textures::hash3};

pub struct SitesPlugin;

impl Plugin for SitesPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SiteObstacles>().init_resource::<SitePlaces>().add_systems(Update, (build_sites, wander)).add_systems(PostUpdate, site_view.after(bevy::transform::TransformSystems::Propagate)).add_systems(Last, (dump_site, dump_near, dump_cells));
    }
}

/// Solid parts of the sites (world, world-local centre, radius): the
/// ground patches laid over them make them walls (worlds.rs).
#[derive(Resource, Default)]
pub struct SiteObstacles(pub Vec<(u8, Vec3, f32)>);

/// Where each world's site stands (world id, its frame on the world).
#[derive(Resource, Default)]
pub struct SitePlaces(pub Vec<(u8, Transform)>);

/// A site's root entity (and which world it's on).
#[derive(Component)]
pub struct SiteRoot(pub u8);

/// A ground patch under a site: kept, and not given random scenery.
#[derive(Component)]
pub struct SiteCell;

/// A site creature: it ambles round its home on the site's ground.
#[derive(Component)]
struct Wanderer {
    ground: Ground,
    home: Vec2,
    radius: f32,
    speed: f32,
    heading: f32,
    timer: f32,
    lift: f32,
}

/// What's being built on: the site's frame on its world, and its pieces.
struct Site<'a, 'w, 's> {
    c: &'a mut Commands<'w, 's>,
    meshes: &'a mut Assets<Mesh>,
    root: Entity,
    ground: Ground,
    solid: Vec<(Vec2, f32)>,
}

impl Site<'_, '_, '_> {
    /// Ground height under a site-local point.
    fn y(&self, xz: Vec2) -> f32 {
        self.ground.height(xz)
    }

    fn put(&mut self, mesh: impl Into<Mesh>, mat: &Handle<StandardMaterial>, t: Transform) -> Entity {
        let m = self.meshes.add(mesh.into());
        self.c.spawn((Mesh3d(m), MeshMaterial3d(mat.clone()), t, ChildOf(self.root))).id()
    }

    /// A piece standing on the ground at `xz`, `dy` above it.
    fn on(&mut self, mesh: impl Into<Mesh>, mat: &Handle<StandardMaterial>, xz: Vec2, dy: f32, rot: Quat, scale: Vec3) -> Entity {
        let y = self.y(xz);
        self.put(mesh, mat, Transform::from_xyz(xz.x, y + dy, xz.y).with_rotation(rot).with_scale(scale))
    }

    fn solid(&mut self, xz: Vec2, r: f32) {
        self.solid.push((xz, r));
    }

    fn note(&mut self, xz: Vec2, dy: f32, title: &str, text: &str, r: f32) {
        let y = self.y(xz);
        self.c.spawn((Transform::from_xyz(xz.x, y + dy, xz.y), Visibility::default(), Scannable::new(title, text, r), ChildOf(self.root)));
    }

    fn light(&mut self, xz: Vec2, dy: f32, color: Color, intensity: f32, range: f32) {
        let y = self.y(xz);
        self.c.spawn((PointLight { color, intensity, range, ..default() }, Transform::from_xyz(xz.x, y + dy, xz.y), ChildOf(self.root)));
    }

    /// A creature (its look comes from its title: see skins.rs).
    #[allow(clippy::too_many_arguments)]
    fn creature(&mut self, title: &str, xz: Vec2, radius: f32, speed: f32, lift: f32, seed: i32) {
        let y = self.y(xz) + lift;
        let w = Wanderer { ground: self.ground.clone(), home: xz, radius, speed, heading: hash3(seed, 1, 2, 3) * 6.28, timer: 0.0, lift };
        self.c.spawn((
            Transform::from_xyz(xz.x, y, xz.y),
            Visibility::default(),
            Scannable::new(title, "", 2.0),
            crate::combat::Health::new(200.0),
            w,
            ChildOf(self.root),
        ));
    }
}

fn mat(materials: &mut Assets<StandardMaterial>, c: Color, metal: f32, rough: f32) -> Handle<StandardMaterial> {
    materials.add(StandardMaterial { base_color: c, metallic: metal, perceptual_roughness: rough, ..default() })
}

fn glow(materials: &mut Assets<StandardMaterial>, c: LinearRgba) -> Handle<StandardMaterial> {
    materials.add(StandardMaterial { base_color: Color::BLACK, emissive: c, ..default() })
}

fn glass(materials: &mut Assets<StandardMaterial>, c: Color, e: LinearRgba) -> Handle<StandardMaterial> {
    materials.add(StandardMaterial { base_color: c, emissive: e, alpha_mode: AlphaMode::Blend, perceptual_roughness: 0.05, metallic: 0.2, reflectance: 0.9, double_sided: true, cull_mode: None, ..default() })
}

/// Builds each world's site once its world exists.
#[allow(clippy::too_many_arguments)]
fn build_sites(
    mut commands: Commands,
    mut done: Local<bool>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut obstacles: ResMut<SiteObstacles>,
    mut places: ResMut<SitePlaces>,
    mut index: ResMut<crate::moon::PatchIndex>,
    worlds: Query<(Entity, &Surface, &Transform)>,
) {
    if *done {
        return;
    }
    let found: Vec<(Entity, u8, Quat)> = worlds.iter().filter(|(_, s, _)| s.world != 0).map(|(e, s, t)| (e, s.world, t.rotation)).collect();
    if found.len() < 3 {
        return;
    }
    *done = true;
    for (e, w, world_rot) in found {
        // In daylight: where the sun stands about 35 degrees up, so the
        // shadows are long.
        let sun = world_rot.inverse() * crate::world::sun_dir();
        let side = sun.any_orthonormal_vector();
        let n = (sun * 0.57 + side * 0.82).normalize();
        let tf = Transform::from_translation(n * crate::planet::surface_radius_on(w, n)).with_rotation(Quat::from_rotation_arc(Vec3::Y, n));
        let (name, color) = match w {
            1 => ("THE GLASS CITY", Color::srgb(0.5, 0.95, 1.0)),
            2 => ("THE IRON COLOSSUS", Color::srgb(1.0, 0.45, 0.15)),
            _ => ("THE SKY HARBOUR", Color::srgb(1.0, 0.85, 0.4)),
        };
        places.0.push((w, tf));
        let root = commands.spawn((Name::new(name), SiteRoot(w), tf, Visibility::default(), Poi::new(name, color), ChildOf(e))).id();
        let mut site = Site { c: &mut commands, meshes: &mut meshes, root, ground: Ground::new(tf, w), solid: Vec::new() };
        match w {
            1 => glass_city(&mut site, &mut materials),
            2 => iron_colossus(&mut site, &mut materials),
            _ => sky_harbour(&mut site, &mut materials),
        }
        for (xz, r) in std::mem::take(&mut site.solid) {
            obstacles.0.push((w, tf.transform_point(Vec3::new(xz.x, 0.0, xz.y)), r));
        }
        // Real ground under all of it, always there.
        let mut cells = std::collections::HashSet::new();
        for gz in -4..=4 {
            for gx in -4..=4 {
                let p = tf.transform_point(Vec3::new(gx as f32 * 70.0, 0.0, gz as f32 * 70.0));
                let cell = crate::moon::cell_of(w, p);
                if cells.insert(cell.key) {
                    let (patch, _, _) = crate::moon::patch_at(&mut commands, &mut index, e, w, p);
                    commands.entity(patch).insert(SiteCell);
                }
            }
        }
    }
}

/// Rime: a dead city of glass, half under the ice.
fn glass_city(s: &mut Site, materials: &mut Assets<StandardMaterial>) {
    let v2 = Vec2::new;
    let ice_glass = glass(materials, Color::srgba(0.5, 0.85, 1.0, 0.5), LinearRgba::rgb(0.15, 0.6, 0.8));
    let crystal = glass(materials, Color::srgba(0.6, 1.0, 0.95, 0.75), LinearRgba::rgb(0.2, 1.6, 1.8));
    let chrome = mat(materials, Color::srgb(0.75, 0.82, 0.9), 1.0, 0.15);
    let dark = mat(materials, Color::srgb(0.12, 0.16, 0.22), 0.8, 0.4);
    let ice = mat(materials, Color::srgb(0.82, 0.92, 1.0), 0.0, 0.25);
    let light = glow(materials, LinearRgba::rgb(0.6, 6.0, 7.0));
    let hut = mat(materials, Color::srgb(0.85, 0.35, 0.12), 0.2, 0.6);
    let lamp = glow(materials, LinearRgba::rgb(12.0, 6.0, 1.0));

    // The great dome: a chrome ring wall, a glass bubble, a spire inside.
    let c = v2(0.0, -60.0);
    s.on(Sphere::new(1.0).mesh().uv(64, 32), &ice_glass, c, -4.0, Quat::IDENTITY, Vec3::new(42.0, 52.0, 42.0));
    // Chrome ribs over it, pole to pole.
    for k in 0..8 {
        let rib = Torus::new(41.6, 42.6).mesh().major_resolution(64).build().rotated_by(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)).scaled_by(Vec3::new(1.0, 52.0 / 42.0, 1.0));
        s.on(rib, &chrome, c, -4.0, Quat::from_rotation_y(k as f32 / 8.0 * std::f32::consts::PI), Vec3::ONE);
    }
    s.on(Torus::new(40.0, 44.0), &chrome, c, 0.0, Quat::IDENTITY, Vec3::new(1.0, 2.0, 1.0));
    s.on(ConicalFrustum { radius_top: 0.6, radius_bottom: 5.0, height: 95.0 }, &chrome, c, 47.0, Quat::IDENTITY, Vec3::ONE);
    for k in 0..6 {
        s.on(Torus::new(5.5 - k as f32 * 0.7, 6.0 - k as f32 * 0.7), &light, c, 18.0 + k as f32 * 13.0, Quat::IDENTITY, Vec3::ONE);
    }
    // Its walls are solid, all the way round (you look in through the glass).
    for k in 0..28 {
        let a = k as f32 / 28.0 * std::f32::consts::TAU;
        s.solid(c + v2(a.cos(), a.sin()) * 42.0, 5.0);
    }
    // The thing it was built round.
    s.creature("THE SLEEPER", c, 0.0, 0.0, 2.0, 1);
    s.light(c, 25.0, Color::srgb(0.5, 1.0, 1.0), 4.0e7, 140.0);

    // A ring of smaller domes, linked to the great one by glass tubes.
    for k in 0..6 {
        let a = k as f32 / 6.0 * std::f32::consts::TAU + 0.3;
        let p = c + v2(a.cos(), a.sin()) * 95.0;
        s.on(Sphere::new(1.0).mesh().uv(40, 20), &ice_glass, p, -3.0, Quat::IDENTITY, Vec3::new(15.0, 13.0, 15.0));
        s.on(Torus::new(14.0, 15.5), &chrome, p, 0.0, Quat::IDENTITY, Vec3::new(1.0, 1.5, 1.0));
        s.on(ConicalFrustum { radius_top: 0.2, radius_bottom: 1.5, height: 30.0 }, &chrome, p, 15.0, Quat::IDENTITY, Vec3::ONE);
        for j in 0..10 {
            let a2 = j as f32 / 10.0 * std::f32::consts::TAU;
            s.solid(p + v2(a2.cos(), a2.sin()) * 14.5, 2.5);
        }
        // The tube in: from the small dome's wall to the great one's.
        let from = p - (p - c).normalize() * 14.0;
        let to = c + (p - c).normalize() * 43.0;
        let mid = (from + to) * 0.5;
        let len = from.distance(to);
        let dir = (to - from).normalize();
        let y = (s.y(from) + s.y(to)) * 0.5 + 6.0;
        let rot = Quat::from_rotation_arc(Vec3::Y, Vec3::new(dir.x, 0.0, dir.y));
        s.put(Cylinder::new(3.2, len).mesh().resolution(24).build(), &ice_glass, Transform::from_xyz(mid.x, y, mid.y).with_rotation(rot));
        for j in 0..4 {
            let q = from + (to - from) * (0.15 + j as f32 * 0.23);
            s.put(Torus::new(3.1, 3.6), &chrome, Transform::from_xyz(q.x, y, q.y).with_rotation(rot));
            // A post from the ground up to the tube's underside.
            let g = s.y(q);
            let h = (y - 3.2 - g).max(0.5);
            s.put(Cylinder::new(0.4, 1.0), &chrome, Transform::from_xyz(q.x, g + h * 0.5, q.y).with_scale(Vec3::new(1.0, h, 1.0)));
        }
    }
    // Crystal spires breaking up through the ice, leaning.
    for k in 0..14 {
        let h = |j: i32| hash3(k, j, 41, 7);
        let a = h(0) * std::f32::consts::TAU;
        let p = c + v2(a.cos(), a.sin()) * (130.0 + h(1) * 110.0);
        let tall = 25.0 + h(2) * 70.0;
        let lean = Quat::from_rotation_y(h(3) * 6.28) * Quat::from_rotation_z((h(4) - 0.5) * 0.5);
        s.on(ConicalFrustum { radius_top: 0.3, radius_bottom: 2.0 + tall * 0.04, height: tall }.mesh().resolution(6).build(), &crystal, p, tall * 0.45, lean, Vec3::ONE);
        s.solid(p, 2.5 + tall * 0.04);
    }
    // Pressure ridges of old ice heaped against the city.
    for k in 0..18 {
        let h = |j: i32| hash3(k, j, 43, 9);
        let a = h(0) * std::f32::consts::TAU;
        let p = c + v2(a.cos(), a.sin()) * (60.0 + h(1) * 150.0);
        let sz = 6.0 + h(2) * 12.0;
        s.on(crate::meshes::rock(k as u32 + 300, 0.25, 3), &ice, p, -sz * 0.3, Quat::from_rotation_y(h(3) * 6.28), Vec3::new(sz, sz * 0.5, sz * 1.4));
        s.solid(p, sz * 0.8);
    }
    // Ice striders, still tending it.
    for k in 0..5 {
        let a = k as f32 * 1.3;
        s.creature("ICE STRIDER", c + v2(a.cos(), a.sin()) * 70.0, 50.0, 1.2, 0.0, 10 + k);
    }

    // The expedition camp, at the edge, facing the city.
    let camp = v2(30.0, 150.0);
    for (k, o) in [v2(0.0, 0.0), v2(12.0, 4.0), v2(-11.0, 6.0)].into_iter().enumerate() {
        let p = camp + o;
        let yaw = Quat::from_rotation_y(0.3 * k as f32);
        s.on(Cuboid::new(5.0, 2.6, 8.0), &hut, p, 1.3, yaw, Vec3::ONE);
        s.on(Cylinder::new(2.5, 8.0).mesh().resolution(16).build(), &hut, p, 2.6, yaw * Quat::from_rotation_x(std::f32::consts::FRAC_PI_2), Vec3::new(1.0, 1.0, 0.5));
        s.on(Cuboid::new(0.6, 0.6, 0.06), &lamp, p + Vec2::from((yaw * Vec3::new(1.2, 0.0, 4.02)).xz()), 1.8, yaw, Vec3::ONE);
        s.solid(p, 4.5);
    }
    let mast = camp + v2(5.0, -8.0);
    s.on(Cylinder::new(0.12, 9.0), &dark, mast, 4.5, Quat::IDENTITY, Vec3::ONE);
    let beacon = s.on(Sphere::new(0.35).mesh().ico(3).unwrap(), &lamp, mast, 9.2, Quat::IDENTITY, Vec3::ONE);
    s.c.entity(beacon).insert((NotShadowCaster, crate::ship::Blinker { period: 2.0, phase: 0.0, duty: 0.2 }));
    s.light(camp, 4.0, Color::srgb(1.0, 0.7, 0.4), 6.0e5, 30.0);
    s.note(camp, 1.5, "EXPEDITION CAMP", "Survey team KESTREL, six souls. The last log: 'The city's lights came on at 03:10. All of them. We're going in to look.' The camp's heaters are still running.", 6.0);
    s.note(c + v2(0.0, 45.0), 4.0, "THE GREAT DOME", "Glass, eighty metres across, poured in one piece. No seams, no tool marks. The city is far older than the ice that buried it.", 10.0);
}

/// Cinder: a war machine taller than a tower, stopped mid-stride.
fn iron_colossus(s: &mut Site, materials: &mut Assets<StandardMaterial>) {
    let v2 = Vec2::new;
    let iron = mat(materials, Color::srgb(0.32, 0.3, 0.3), 0.9, 0.45);
    let copper = mat(materials, Color::srgb(0.75, 0.42, 0.2), 1.0, 0.3);
    let dark = mat(materials, Color::srgb(0.08, 0.07, 0.07), 0.6, 0.7);
    let lava = glow(materials, LinearRgba::rgb(14.0, 3.0, 0.4));
    let eye = glow(materials, LinearRgba::rgb(9.0, 1.2, 0.2));
    let port = glow(materials, LinearRgba::rgb(6.0, 2.5, 0.6));
    let hull = mat(materials, Color::srgb(0.55, 0.52, 0.45), 0.5, 0.5);
    let fire = glow(materials, LinearRgba::rgb(10.0, 3.5, 0.5));

    // The lava lake: a glowing pool, crusted at its edge.
    let c = v2(0.0, -40.0);
    s.on(Circle::new(1.0).mesh().resolution(48).build(), &lava, c, 0.4, Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2), Vec3::new(80.0, 60.0, 1.0));
    for k in 0..16 {
        let a = k as f32 / 16.0 * std::f32::consts::TAU;
        let p = c + v2(a.cos() * 80.0, a.sin() * 60.0);
        s.on(crate::meshes::rock(k as u32 + 500, 0.3, 3), &dark, p, 0.0, Quat::from_rotation_y(a), Vec3::new(9.0, 2.5, 6.0));
    }
    s.light(c, 6.0, Color::srgb(1.0, 0.4, 0.1), 3.0e7, 160.0);
    // Wading in it.
    for k in 0..3 {
        s.creature("MAGMA GRAZER", c + v2(-20.0 + k as f32 * 18.0, 5.0), 25.0, 0.8, 0.0, 30 + k);
    }

    // The colossus: three jointed legs over the lake, a domed body, a ring
    // of glowing ports, the projector arm still raised.
    let k = 1.7;
    let body_y = s.y(c) + 62.0 * k;
    let body = Vec3::new(c.x, body_y, c.y);
    s.put(Sphere::new(1.0).mesh().uv(48, 24), &iron, Transform::from_translation(body).with_scale(Vec3::new(18.0, 9.0, 18.0) * k));
    s.put(Sphere::new(1.0).mesh().uv(32, 16), &copper, Transform::from_translation(body + Vec3::Y * 7.0 * k).with_scale(Vec3::new(9.0, 6.0, 9.0) * k));
    s.put(Torus::new(17.5, 19.5), &dark, Transform::from_translation(body - Vec3::Y * 1.0 * k).with_scale(Vec3::splat(k)));
    for i in 0..16 {
        let a = i as f32 / 16.0 * std::f32::consts::TAU;
        let e = s.put(Sphere::new(0.9 * k).mesh().ico(3).unwrap(), &port, Transform::from_translation(body + Vec3::new(a.cos() * 18.2, 1.5, a.sin() * 18.2) * k));
        s.c.entity(e).insert(NotShadowCaster);
    }
    // The projector: an arm with a lens, aimed at the horizon.
    let arm = body + Vec3::new(0.0, -2.0, 18.0) * k;
    s.put(Cylinder::new(1.6 * k, 16.0 * k), &iron, Transform::from_translation(arm + Vec3::new(0.0, -4.0, 6.0) * k).with_rotation(Quat::from_rotation_x(1.1)));
    s.put(Cylinder::new(3.0 * k, 3.0 * k), &copper, Transform::from_translation(arm + Vec3::new(0.0, -7.5, 13.0) * k).with_rotation(Quat::from_rotation_x(1.1)));
    let lens = s.put(Circle::new(2.6 * k), &eye, Transform::from_translation(arm + Vec3::new(0.0, -8.4, 14.6) * k).with_rotation(Quat::from_rotation_x(-0.47)));
    s.c.entity(lens).insert(NotShadowCaster);
    for j in 0..3 {
        // Hip, knee high and out, foot planted (one mid-step, raised).
        let a = j as f32 / 3.0 * std::f32::consts::TAU + 0.5;
        let out = Vec3::new(a.cos(), 0.0, a.sin());
        let hip = body + (out * 14.0 - Vec3::Y * 3.0) * k;
        let foot_xz = c + Vec2::new(out.x, out.z) * 62.0 * k;
        let lifted = if j == 1 { 14.0 * k } else { 0.0 };
        let foot = Vec3::new(foot_xz.x, s.y(foot_xz) + 2.0 + lifted, foot_xz.y);
        let knee = (hip + foot) * 0.5 + (out * 14.0 + Vec3::Y * 22.0) * k;
        for (from, to, r) in [(hip, knee, 2.6f32 * k), (knee, foot, 2.0 * k)] {
            let len = from.distance(to);
            s.put(Cylinder::new(r, len), &iron, Transform::from_translation((from + to) * 0.5).with_rotation(Quat::from_rotation_arc(Vec3::Y, (to - from).normalize())));
            // Hydraulic rams alongside.
            s.put(Cylinder::new(r * 0.35, len * 0.8), &copper, Transform::from_translation((from + to) * 0.5 + out.cross(Vec3::Y) * r * 1.2).with_rotation(Quat::from_rotation_arc(Vec3::Y, (to - from).normalize())));
        }
        s.put(Sphere::new(3.6 * k).mesh().ico(3).unwrap(), &dark, Transform::from_translation(knee));
        s.put(Sphere::new(3.2 * k).mesh().ico(3).unwrap(), &dark, Transform::from_translation(hip));
        s.put(Cylinder::new(5.0 * k, 2.0 * k), &iron, Transform::from_translation(foot - Vec3::Y * 1.0 * k));
        if lifted == 0.0 {
            s.solid(foot_xz, 5.5 * k);
        }
    }
    s.note(c + v2(0.0, 45.0), 3.0, "THE IRON COLOSSUS", "Sixty-two metres at the hip. Its feet are fused into rock that was molten when it stopped. Thermal scan: something in the body is still warm, and the lens tracks you.", 12.0);

    // The ore hauler that came down beside it: broken-backed, burning.
    let h = v2(-110.0, 60.0);
    let yaw = Quat::from_rotation_y(0.7);
    for (o, sz, tilt) in [(Vec3::new(0.0, 3.0, -10.0), Vec3::new(9.0, 7.0, 18.0), 0.12f32), (Vec3::new(1.5, 2.2, 12.0), Vec3::new(8.0, 6.0, 20.0), -0.2)] {
        let p = h + Vec2::from((yaw * o).xz());
        s.on(Cuboid::new(sz.x, sz.y, sz.z), &hull, p, o.y, yaw * Quat::from_rotation_x(tilt) * Quat::from_rotation_z(tilt * 0.7), Vec3::ONE);
        s.solid(p, sz.z * 0.45);
    }
    for (k, o) in [Vec3::new(-3.0, 6.5, -4.0), Vec3::new(2.0, 5.0, 4.0), Vec3::new(0.0, 4.0, 22.0)].into_iter().enumerate() {
        let p = h + Vec2::from((yaw * o).xz());
        s.on(Sphere::new(1.2 + k as f32 * 0.4).mesh().ico(1).unwrap(), &fire, p, o.y, Quat::IDENTITY, Vec3::new(1.0, 1.6, 1.0));
        s.light(p, o.y + 1.0, Color::srgb(1.0, 0.5, 0.15), 1.5e6, 40.0);
    }
    // Its drive bells, torn off.
    for (k, o) in [v2(14.0, 26.0), v2(-8.0, 31.0)].into_iter().enumerate() {
        let p = h + Vec2::from((yaw * Vec3::new(o.x, 0.0, o.y)).xz());
        s.on(ConicalFrustum { radius_top: 1.5, radius_bottom: 3.0, height: 4.0 }, &dark, p, 1.5, Quat::from_rotation_z(1.2 + k as f32 * 0.6), Vec3::ONE);
    }
    s.note(h, 4.0, "ORE HAULER 'SWEET MARGARET'", "Came down to mine the slag field round the colossus. Flight recorder, last entry: 'Something hit us from the big one. A light. We're going down.' The hull's still burning, three months on.", 10.0);
}

/// Ochre: a ruined sky harbour, and the saucer that didn't make it home.
fn sky_harbour(s: &mut Site, materials: &mut Assets<StandardMaterial>) {
    let v2 = Vec2::new;
    let stone = mat(materials, Color::srgb(0.78, 0.6, 0.4), 0.0, 0.85);
    let pale = mat(materials, Color::srgb(0.9, 0.82, 0.65), 0.1, 0.7);
    let brass = mat(materials, Color::srgb(0.85, 0.65, 0.25), 1.0, 0.25);
    let teal = mat(materials, Color::srgb(0.15, 0.55, 0.55), 0.6, 0.35);
    let chrome = mat(materials, Color::srgb(0.8, 0.82, 0.85), 1.0, 0.12);
    let dome = glass(materials, Color::srgba(0.7, 1.0, 0.8, 0.35), LinearRgba::rgb(0.1, 0.4, 0.2));
    let lights = glow(materials, LinearRgba::rgb(2.0, 8.0, 3.0));
    let sand = mat(materials, Color::srgb(0.85, 0.66, 0.42), 0.0, 1.0);

    // Towers: tiers narrowing upward, landing discs cantilevered off them.
    let c = v2(0.0, -40.0);
    let towers = [(v2(0.0, 0.0), 110.0f32), (v2(-70.0, 30.0), 70.0), (v2(65.0, 40.0), 80.0), (v2(-40.0, -75.0), 55.0), (v2(55.0, -60.0), 62.0)];
    for (k, (o, tall)) in towers.into_iter().enumerate() {
        let p = c + o;
        let tiers = 4;
        let mut y = 0.0;
        for t in 0..tiers {
            let h = tall / tiers as f32;
            let r = (14.0 - t as f32 * 3.0) * (tall / 110.0).max(0.6);
            s.on(Cylinder::new(r, h).mesh().resolution(12).build(), if t % 2 == 0 { &stone } else { &pale }, p, y + h * 0.5 - 2.0, Quat::IDENTITY, Vec3::ONE);
            s.on(Torus::new(r, r + 0.8), &brass, p, y + h - 2.0, Quat::IDENTITY, Vec3::ONE);
            y += h;
        }
        // A landing disc on an arm, high up, and a needle spire on top.
        let a = k as f32 * 1.9;
        let out = v2(a.cos(), a.sin());
        let arm_y = tall * 0.7 - 2.0;
        let rr = 12.0 * (tall / 110.0).max(0.6);
        s.on(Cuboid::new(rr * 1.6, 1.6, 2.4), &brass, p + out * rr * 0.9, arm_y, Quat::from_rotation_y(-a), Vec3::ONE);
        s.on(Cylinder::new(rr * 0.9, 1.2).mesh().resolution(32).build(), &teal, p + out * rr * 1.9, arm_y + 0.6, Quat::IDENTITY, Vec3::ONE);
        s.on(ConicalFrustum { radius_top: 0.2, radius_bottom: 1.6, height: tall * 0.35 }, &chrome, p, tall - 2.0 + tall * 0.17, Quat::IDENTITY, Vec3::ONE);
        // Rows of lit windows still glowing in the top tier.
        for j in 0..8 {
            let b = j as f32 / 8.0 * std::f32::consts::TAU;
            let r = (14.0 - 3.0 * 3.0) * (tall / 110.0).max(0.6) + 0.05;
            let e = s.on(Cuboid::new(0.6, 1.4, 0.1), &lights, p + v2(b.cos(), b.sin()) * r, tall * 0.88 - 2.0, Quat::from_rotation_y(-b + std::f32::consts::FRAC_PI_2), Vec3::ONE);
            s.c.entity(e).insert(NotShadowCaster);
        }
        s.solid(p, 14.0 * (tall / 110.0).max(0.6) + 1.0);
    }
    // Walkways between them (some fallen).
    for (a, b) in [(0usize, 1usize), (0, 2), (0, 3)] {
        let (pa, pb) = (c + towers[a].0, c + towers[b].0);
        let mid = (pa + pb) * 0.5;
        let dir = (pb - pa).normalize();
        let y = (s.y(pa) + s.y(pb)) * 0.5 + 30.0;
        s.put(Cuboid::new(3.0, 1.0, pa.distance(pb)), &pale, Transform::from_xyz(mid.x, y, mid.y).with_rotation(Quat::from_rotation_y((-dir.x).atan2(-dir.y))));
    }
    s.light(c, 60.0, Color::srgb(0.6, 1.0, 0.6), 2.0e7, 200.0);

    // The ring gate, half sunk in the sand.
    let g = v2(-20.0, 110.0);
    s.on(Torus::new(32.0, 38.0).mesh().major_resolution(64).build(), &stone, g, 14.0, Quat::from_rotation_y(0.4) * Quat::from_rotation_x(std::f32::consts::FRAC_PI_2), Vec3::ONE);
    // Brass teeth round the ring.
    let ring = Quat::from_rotation_y(0.4) * Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
    let centre = Vec3::new(g.x, s.y(g) + 14.0, g.y);
    for k in 0..12 {
        let a = k as f32 / 12.0 * std::f32::consts::TAU;
        let at = centre + ring * Vec3::new(a.cos() * 35.0, 0.0, a.sin() * 35.0);
        s.put(Cuboid::new(3.5, 6.5, 2.0), &brass, Transform::from_translation(at).with_rotation(ring * Quat::from_rotation_y(-a)));
    }
    for sgn in [-1.0f32, 1.0] {
        let p = g + Vec2::from((Quat::from_rotation_y(0.4) * Vec3::new(sgn * 35.0, 0.0, 0.0)).xz());
        s.solid(p, 4.0);
    }
    s.note(g, 3.0, "THE RING GATE", "Seventy metres across, carved from one stone and inlaid with brass. The far side of it is the same desert. The scanner insists it isn't.", 12.0);

    // The saucer: nose-down in a dune, its dome cracked, lights still on.
    let u = v2(95.0, 95.0);
    let tilt = Quat::from_rotation_y(-0.6) * Quat::from_rotation_x(0.45);
    s.on(Sphere::new(1.0).mesh().uv(48, 24), &chrome, u, 4.0, tilt, Vec3::new(24.0, 5.0, 24.0));
    s.on(Torus::new(23.0, 25.0), &brass, u, 4.0, tilt, Vec3::new(1.0, 1.2, 1.0));
    s.on(Sphere::new(1.0).mesh().uv(32, 16), &dome, u + Vec2::from((tilt * Vec3::Y * 4.0).xz()), 8.0, tilt, Vec3::new(7.0, 5.0, 7.0));
    for k in 0..20 {
        let a = k as f32 / 20.0 * std::f32::consts::TAU;
        let q = tilt * Vec3::new(a.cos() * 24.0, 0.0, a.sin() * 24.0);
        let e = s.on(Sphere::new(0.6).mesh().ico(3).unwrap(), &lights, u + q.xz(), 4.0 + q.y, Quat::IDENTITY, Vec3::ONE);
        s.c.entity(e).insert(NotShadowCaster);
    }
    s.on(crate::meshes::rock(777, 0.15, 3), &sand, u + v2(-14.0, -12.0), -2.0, Quat::IDENTITY, Vec3::new(26.0, 7.0, 18.0));
    s.solid(u, 22.0);
    s.light(u, 10.0, Color::srgb(0.5, 1.0, 0.6), 3.0e6, 60.0);
    s.note(u, 6.0, "CRASHED SAUCER", "A disc twenty-four metres across, plowed into the dune. The hatch is open from the inside. Footprints lead toward the towers, and they aren't human.", 14.0);
    s.note(c, 3.0, "THE SKY HARBOUR", "A port, by the landing discs. Ships came here once from a lot of places. The newest wreck in the dunes is three hundred years old, except the saucer, which is three days old.", 16.0);

    // Dune gliders picking through the ruins.
    for k in 0..6 {
        let a = k as f32 * 1.05;
        s.creature("DUNE GLIDER", c + v2(a.cos(), a.sin()) * 45.0, 70.0, 2.2, 0.0, 50 + k);
    }
}

/// Site creatures amble about their homes, on the ground.
fn wander(time: Res<Time>, mut q: Query<(Entity, &mut Wanderer, &mut Transform)>) {
    let dt = time.delta_secs().min(0.05);
    for (e, mut w, mut tf) in &mut q {
        if w.speed == 0.0 {
            continue;
        }
        w.timer -= dt;
        let pos = tf.translation.xz();
        if w.timer <= 0.0 {
            let h = hash3(e.index().index() as i32, (time.elapsed_secs() * 3.0) as i32, 5, 9);
            w.timer = 3.0 + h * 6.0;
            w.heading += (h - 0.5) * 2.4;
        }
        // Turn back toward home when too far out.
        if pos.distance(w.home) > w.radius {
            let back = w.home - pos;
            w.heading = (-back.x).atan2(-back.y);
        }
        let dir = Vec2::new(-w.heading.sin(), -w.heading.cos());
        let next = pos + dir * w.speed * dt;
        let y = w.ground.height(next) + w.lift;
        tf.translation = Vec3::new(next.x, y, next.y);
        tf.rotation = Quat::from_rotation_y(w.heading);
    }
}

/// BTF_SITEVIEW=world,distance,height,angle: the camera looks at that
/// world's set piece from there (for screenshots).
#[allow(clippy::type_complexity)]
fn site_view(
    roots: Query<(&SiteRoot, &GlobalTransform)>,
    mut cam: Query<(&mut Transform, &mut GlobalTransform, &ChildOf), (With<crate::player::PlayerCamera>, Without<SiteRoot>)>,
    globals: Query<&GlobalTransform, (Without<SiteRoot>, Without<crate::player::PlayerCamera>)>,
) {
    let Some(v) = std::env::var("BTF_SITEVIEW").ok() else { return };
    let n: Vec<f32> = v.split(',').filter_map(|x| x.parse().ok()).collect();
    if n.len() < 4 {
        return;
    }
    let Some((_, gt)) = roots.iter().find(|(r, _)| r.0 as f32 == n[0]) else { return };
    let Ok((mut tf, mut cgt, parent)) = cam.single_mut() else { return };
    let Ok(pgt) = globals.get(parent.parent()) else { return };
    let eye = gt.transform_point(Quat::from_rotation_y(n[3]) * Vec3::new(0.0, n[2], n[1]));
    let look = gt.transform_point(Vec3::new(0.0, n[2] * 0.25, -40.0));
    let up = gt.up().as_vec3();
    let want = Transform::from_translation(eye).looking_at(look, up);
    *tf = Transform::from_matrix(pgt.affine().inverse() * want.to_matrix());
    *cgt = GlobalTransform::from(want);
}

/// BTF_DUMP_SITE: the biggest pieces of each site and whether they show.
pub fn dump_site(
    time: Res<Time>,
    mut done: Local<bool>,
    roots: Query<(Entity, &SiteRoot)>,
    children: Query<&Children>,
    q: Query<(&Transform, Option<&Visibility>, Option<&InheritedVisibility>, Option<&ViewVisibility>, Has<Mesh3d>, Option<&Scannable>)>,
) {
    if std::env::var_os("BTF_DUMP_SITE").is_none() || *done || time.elapsed_secs() < 12.0 {
        return;
    }
    *done = true;
    for (e, r) in &roots {
        if r.0 != 1 {
            continue;
        }
        for d in children.iter_descendants(e).take(12) {
            if let Ok((t, v, iv, vv, mesh, sc)) = q.get(d) {
                println!("SITE {:?} at {:?} scale {:?} vis {:?} inh {:?} view {:?} mesh {} {:?}", d, t.translation, t.scale, v, iv.map(|x| x.get()), vv.map(|x| x.get()), mesh, sc.map(|s| s.title.clone()));
            }
        }
    }
}

/// BTF_DUMP_NEAR: everything with a mesh within 40 m of the camera (at
/// 13 s): its height above the site's ground and what it belongs to.
pub fn dump_near(
    time: Res<Time>,
    mut done: Local<bool>,
    cam: Query<&GlobalTransform, With<crate::player::PlayerCamera>>,
    meshes: Query<(Entity, &GlobalTransform), With<Mesh3d>>,
    parents: Query<&ChildOf>,
    names: Query<(Option<&Name>, Option<&Scannable>, Has<SiteRoot>, Has<crate::moon::SurfacePatch>, Has<SiteCell>)>,
) {
    if std::env::var_os("BTF_DUMP_NEAR").is_none() || *done || time.elapsed_secs() < 13.0 {
        return;
    }
    *done = true;
    let Some(c) = cam.iter().next().map(|g| g.translation()) else { return };
    let mut seen = std::collections::HashMap::new();
    for (e, gt) in &meshes {
        if gt.translation().distance(c) > 40.0 {
            continue;
        }
        let chain: Vec<String> = std::iter::once(e).chain(parents.iter_ancestors(e)).filter_map(|a| names.get(a).ok()).filter_map(|(n, s, site, patch, cell)| {
            if let Some(s) = s { Some(format!("scan:{}", s.title)) } else if site { Some("SITE".into()) } else if patch { Some(format!("patch(site={cell})")) } else { n.map(|n| n.as_str().to_string()) }
        }).collect();
        *seen.entry(chain.join(" < ")).or_insert(0) += 1;
    }
    for (k, n) in seen {
        println!("NEAR {n:4} {k}");
    }
}

/// BTF_DUMP_CELLS: the ground patches near the camera (at 13 s): their
/// cell, how much is on them, whether they've been dressed.
pub fn dump_cells(
    time: Res<Time>,
    mut done: Local<bool>,
    cam: Query<&GlobalTransform, With<crate::player::PlayerCamera>>,
    patches: Query<(Entity, &GlobalTransform, Option<&crate::moon::PatchCell>, Option<&Children>, Has<crate::worlds::Undressed>, Option<&ChildOf>), With<crate::moon::SurfacePatch>>,
    meshes: Query<(), With<Mesh3d>>,
) {
    if std::env::var_os("BTF_DUMP_CELLS").is_none() || *done || time.elapsed_secs() < 13.0 {
        return;
    }
    *done = true;
    let Some(c) = cam.iter().next().map(|g| g.translation()) else { return };
    let mut keys = std::collections::HashMap::new();
    for (e, gt, cell, kids, undressed, parent) in &patches {
        let d = gt.translation().distance(c);
        if d > 600.0 {
            continue;
        }
        let n = kids.map(|k| k.iter().filter(|x| meshes.contains(*x)).count()).unwrap_or(0);
        let key = cell.map(|c| c.key);
        *keys.entry((parent.map(|p| p.parent()), key)).or_insert(0) += 1;
        println!("CELL {e:?} dist {d:.0} key {key:?} meshes {n} undressed {undressed}");
    }
    for (k, n) in keys {
        if n > 1 {
            println!("CELL DUPLICATE {k:?} x{n}");
        }
    }
}
