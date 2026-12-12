//! The jungle moon as a whole world: terrain over the entire sphere (seas,
//! lowland jungle, plains, magenta highlands), a coarse global mesh for
//! seeing it from orbit, and a detailed, textured ground chunk that follows
//! you around near the surface, scattered with plants and rocks (CC0 models
//! from Poly Haven, scaled up into alien jungle).

use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor},
    light::NotShadowCaster,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};

use crate::{
    moon::{Surface, R},
    textures::fbm3,
};

pub struct PlanetPlugin;

impl Plugin for PlanetPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(MaterialPlugin::<TerrainMaterial>::default())
            .add_plugins(MaterialPlugin::<WaterMaterial>::default())
            .add_systems(Startup, build_globe.after(crate::moon::spawn_moon))
            .add_systems(PostUpdate, follow_planet.after(bevy::transform::TransformSystems::Propagate))

            // Before the frame's images go to the GPU.
            .add_systems(PostUpdate, narrow_deep_images.after(bevy::asset::AssetEventSystems));
    }
}

/// 16-bit-per-channel textures (some Poly Haven PNGs) need a GPU feature
/// that not every driver has (Mesa on the Arc A380 lacks it, and the game
/// crashed loading the ground), so any that load are cut to 8 bits.
fn narrow_deep_images(mut events: MessageReader<AssetEvent<Image>>, mut images: ResMut<Assets<Image>>) {
    use bevy::render::render_resource::TextureFormat as F;
    for ev in events.read() {
        let (AssetEvent::Added { id } | AssetEvent::LoadedWithDependencies { id }) = ev else { continue };
        let Some(img) = images.get(*id) else { continue };
        let to = match img.texture_descriptor.format {
            F::R16Unorm => F::R8Unorm,
            F::Rg16Unorm => F::Rg8Unorm,
            F::Rgba16Unorm => F::Rgba8Unorm,
            _ => continue,
        };
        let Some(img) = images.get_mut(*id) else { continue };
        if let Some(data) = img.data.as_mut() {
            // Little-endian u16s: keep each high byte.
            *data = data.chunks_exact(2).map(|c| c[1]).collect();
        }
        img.texture_descriptor.format = to;
        if std::env::var_os("BTF_IMGLOG").is_some() { eprintln!("IMG narrowed {id:?} to {to:?}"); }
    }
}

/// Height above sea level (m) of the terrain in direction `n` (planet-local).
///
/// A world with places in it: seas with sandy shores, grassland rolling
/// inland, jungle in the wet lowlands, river valleys cut down to the water,
/// flat-topped mesas, and ranges of ridged mountains with cliffs. Round the
/// crash site a broad meadow, with a bay to its east and a range to its
/// north in sight of it.
pub fn height(n: Vec3) -> f32 {
    let n = n.normalize_or(Vec3::Y);
    let h = land_height(n);
    // The lake by the landing zone: a bowl, its rim a little over the water.
    let c = n.dot(lake_dir());
    if c > (LAKE_RADIUS / R).cos() {
        let k = (c.min(1.0).acos() * R / LAKE_RADIUS).powi(2);
        let level = lake_level();
        return h.min(level - LAKE_DEEP + (LAKE_DEEP + 2.0) * k);
    }
    h
}

/// The lake by the landing zone: where (site-local; the site sits at the
/// moon's pole), how far its bowl reaches, how deep at the middle.
const LAKE_AT: Vec2 = Vec2::new(130.0, 110.0);
const LAKE_RADIUS: f32 = 80.0;
const LAKE_DEEP: f32 = 3.5;

fn lake_dir() -> Vec3 {
    Vec3::new(LAKE_AT.x, R + 6.0, LAKE_AT.y).normalize()
}

/// The lake's surface over sea level: under the lowest of the ground round
/// its rim, so it never spills over.
pub fn lake_level() -> f32 {
    static LEVEL: std::sync::OnceLock<f32> = std::sync::OnceLock::new();
    *LEVEL.get_or_init(|| {
        let c = lake_dir();
        let (a, b) = c.any_orthonormal_pair();
        let mut low = land_height(c);
        for i in 0..32 {
            let t = i as f32 / 32.0 * std::f32::consts::TAU;
            low = low.min(land_height((c * R + (a * t.cos() + b * t.sin()) * LAKE_RADIUS * 0.95).normalize()));
        }
        low - 0.4
    })
}

/// How far from the planet's middle the water's surface is in direction
/// `n` on the jungle moon: the lake's near it, the sea's elsewhere (under
/// the ground, on land).
pub fn water_radius(n: Vec3) -> f32 {
    if n.normalize_or(Vec3::Y).dot(lake_dir()) > (LAKE_RADIUS / R).cos() {
        R + lake_level()
    } else {
        R
    }
}

/// The jungle moon's terrain before the lake is let into it.
fn land_height(n: Vec3) -> f32 {
    let ease = |x: f32, a: f32, b: f32| {
        let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    // Where the crash site is, in metres (only meaningful on its side).
    let near = n.y > 0.55;
    let s = if near { crate::moon::site_local(n) } else { Vec2::splat(1.0e5) };
    let d = n.angle_between(Vec3::Y) * R;
    // Land and sea: broad continents, and round the site a bay to the east
    // and land everywhere else.
    let mut cont = fbm3(n * 1.15 + 7.0, 4, 101) - 0.47 + (fbm3(n * 4.0 + 2.0, 3, 103) - 0.5) * 0.12;
    // (Each of the site's own features fades out well before `near` ends.)
    let local = 1.0 - ease(d, 1900.0, 2500.0);
    // (The range north of the site, its line.)
    let north = if near {
        let ridge_line = (s.y + 1500.0 + (s.x * 0.0021).sin() * 220.0).abs();
        (1.0 - ease(ridge_line, 150.0, 650.0)) * (1.0 - ease(s.x.abs(), 1300.0, 1900.0)) * local
    } else {
        0.0
    };
    if near {
        let bay = (s - Vec2::new(1250.0, 250.0)).length();
        let lift = (1.0 - ease(d, 1300.0, 2300.0)).max(north);
        cont += (0.07 - cont).max(0.0) * lift;
        cont -= 0.14 * (1.0 - ease(bay, 450.0, 900.0)) * local;
    }
    // Under the sea: shelving down to a floor; on land, rising gently from
    // the shore (a beach is the first few metres).
    let mut h = if cont < 0.0 { (cont * 700.0).max(-60.0) } else { cont * 260.0 };
    let inland = ease(cont, 0.0, 0.07);
    // Rolling grassland.
    h += (fbm3(n * 7.0, 4, 23) - 0.5) * 34.0 * inland;
    h += (fbm3(n * 19.0 + 4.0, 3, 25) - 0.5) * 7.0 * inland;
    // Mountain ranges: sharp ridges, steep sides, rock up top.
    let mut range = ease(fbm3(n * 1.9 + 3.0, 3, 29), 0.53, 0.66);
    range = range.max(north);
    let range = range * ease(cont, 0.01, 0.09);
    let ridged = |p: Vec3, o: u32, seed: u32| {
        let r = 1.0 - (fbm3(p, o, seed) * 2.0 - 1.0).abs();
        r * r
    };
    let peaks = ridged(n * 4.2 + 1.0, 5, 41) * 0.75 + ridged(n * 11.0 + 6.0, 4, 43) * 0.25;
    h += range * (peaks * 330.0 + 25.0);
    // Mesas: flat tops and steep sides, out on the plains.
    let mesa = ease(fbm3(n * 3.1 + 11.0, 3, 57), 0.6, 0.64) * (1.0 - range) * ease(cont, 0.03, 0.1);
    h += mesa * 55.0;
    // River valleys: winding lines cut down below the water, the banks
    // easing out into the country round them (canyons through the hills).
    let wind = (fbm3(n * 2.6 + 21.0, 4, 71) - 0.5).abs();
    let valley = 1.0 - ease(wind, 0.0, 0.045);
    let bed = 1.0 - ease(wind, 0.0, 0.008);
    let carved = h.min(h * (1.0 - valley * 0.85) - bed * 7.0);
    h = if h > 0.0 { carved.max(h - 160.0 * valley) } else { h };
    // The crash site sits on a broad, flat meadow.
    let k = ease(d, 320.0, 740.0);
    6.0 + (h - 6.0) * k
}

/// How steep the ground is in direction `n` (rise over run).
pub fn slope(n: Vec3) -> f32 {
    let n = n.normalize_or(Vec3::Y);
    let (a, b) = n.any_orthonormal_pair();
    let e = 2.5 / R;
    let h = |d: Vec3| height((n + d).normalize());
    let dx = (h(a * e) - h(-a * e)) / 5.0;
    let dz = (h(b * e) - h(-b * e)) / 5.0;
    (dx * dx + dz * dz).sqrt()
}

/// What the ground is made of in direction `n`, as weights summing to 1:
/// (sand, grass, jungle floor, rock).
pub fn ground_weights(n: Vec3) -> Vec4 {
    let n = n.normalize_or(Vec3::Y);
    let h = height(n);
    let sl = slope(n);
    let ease = |x: f32, a: f32, b: f32| {
        let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    // Rock: cliffs and steep slopes, and the heights.
    let rock = ease(sl, 0.55, 0.95).max(ease(h, 150.0, 230.0)) * ease(h, -2.0, 4.0).max(ease(sl, 0.8, 1.2));
    // Sand: the shore, and under the shallows.
    let sand = (1.0 - ease(h, 2.0, 5.5)) * (1.0 - rock);
    // Jungle floor under the groves; grass everywhere else.
    let left = 1.0 - rock - sand;
    let forest = crate::jungle::grove(n).min(1.0) * left * (1.0 - ease(h, 90.0, 140.0));
    let grass = (left - forest).max(0.0);
    Vec4::new(sand, grass, forest, rock)
}

/// (Debug: BTF_TERRAINMAP=<png> draws the whole world flat, and
/// BTF_TERRAINSITE=<png> 6 km round the crash site, then exits.)
pub fn terrain_maps() {
    let shade = |n: Vec3| -> [u8; 3] {
        let h = height(n);
        if h < 0.0 {
            let k = (1.0 + h / 60.0).clamp(0.0, 1.0);
            return [(20.0 + 40.0 * k) as u8, (60.0 + 90.0 * k) as u8, (110.0 + 80.0 * k) as u8];
        }
        let w = ground_weights(n);
        let c = Vec3::new(0.86, 0.78, 0.55) * w.x + Vec3::new(0.35, 0.55, 0.2) * w.y + Vec3::new(0.15, 0.32, 0.12) * w.z + Vec3::new(0.5, 0.42, 0.48) * w.w;
        // Lit from the north-west, so the shapes show.
        let (a, b) = n.any_orthonormal_pair();
        let e = 4.0 / R;
        let lit = (1.0 + (height((n - (a + b) * e).normalize()) - height((n + (a + b) * e).normalize())) * 0.08).clamp(0.4, 1.6);
        let c = (c * lit * (0.75 + (h / 300.0).clamp(0.0, 1.0) * 0.4)).min(Vec3::ONE) * 255.0;
        [c.x as u8, c.y as u8, c.z as u8]
    };
    let ppm = |path: &str, w: u32, h: u32, f: &dyn Fn(u32, u32) -> [u8; 3]| {
        let mut out = format!("P6 {w} {h} 255\n").into_bytes();
        for y in 0..h {
            for x in 0..w {
                out.extend(f(x, y));
            }
        }
        let _ = std::fs::write(path, out);
    };
    if let Ok(path) = std::env::var("BTF_TERRAINMAP") {
        let (w, hgt) = (1024u32, 512u32);
        ppm(&path, w, hgt, &|x, y| {
            let lon = (x as f32 + 0.5) / w as f32 * std::f32::consts::TAU;
            let lat = (0.5 - (y as f32 + 0.5) / hgt as f32) * std::f32::consts::PI;
            shade(Vec3::new(lat.cos() * lon.cos(), lat.sin(), lat.cos() * lon.sin()))
        });
    }
    if let Ok(path) = std::env::var("BTF_TERRAINSITE") {
        let size = 800u32;
        let span = 6000.0;
        let site = Transform::from_xyz(0.0, R + 6.0, 0.0).compute_affine();
        ppm(&path, size, size, &|x, y| {
            let p = Vec3::new((x as f32 / size as f32 - 0.5) * span, 0.0, (y as f32 / size as f32 - 0.5) * span);
            let n = site.transform_point3(p).normalize();
            // (The landing zone ringed in white.)
            if (p.xz().length() - 200.0).abs() < 6.0 {
                return [255, 255, 255];
            }
            shade(n)
        });
    }
    // (BTF_SHORE=1: where the ground first meets the sea, walking from the
    // site toward the bay, as a BTF_HOVER_DIR, and exits.)
    if std::env::var_os("BTF_SHORE").is_some() {
        let site = Transform::from_xyz(0.0, R + 6.0, 0.0).compute_affine();
        let step = std::env::var("BTF_SHORE").ok().map(|v| v.split(',').filter_map(|x| x.parse::<f32>().ok()).collect::<Vec<_>>()).filter(|v| v.len() == 2).map(|v| Vec3::new(v[0], 0.0, v[1]).normalize() * 5.1).unwrap_or(Vec3::new(5.0, 0.0, 1.0));
        for k in 0..1200 {
            let p = step * k as f32;
            let n = site.transform_point3(p).normalize();
            if height(n) < 0.0 {
                let back = site.transform_point3(p - step.normalize() * 12.0).normalize();
                println!("SHORE at {:.0} m: BTF_HOVER_DIR={:.5},{:.5},{:.5} (on land 12 m back: {:.5},{:.5},{:.5})", p.length(), n.x, n.y, n.z, back.x, back.y, back.z);
                break;
            }
        }
        std::process::exit(0);
    }
    if std::env::var_os("BTF_TERRAINMAP").is_some() || std::env::var_os("BTF_TERRAINSITE").is_some() {
        std::process::exit(0);
    }
}

/// Ground radius on any landable world: 0 is the jungle moon, others are in
/// [`crate::worlds`].
pub fn surface_radius_on(world: u8, n: Vec3) -> f32 {
    if world == 0 { surface_radius(n) } else { crate::worlds::surface_radius(world, n) }
}

/// Distance from the planet's centre to the ground in direction `n`.
pub fn surface_radius(n: Vec3) -> f32 {
    R + height(n).max(-60.0)
}



#[derive(Resource)]
pub struct GlobeAssets {
    pub terrain: Handle<TerrainMaterial>,
    /// Water whose mesh carries its depth (uv.x), and the far sea's.
    pub water: Handle<WaterMaterial>,
    pub far_sea: Handle<WaterMaterial>,
}

/// The water's shader settings (see `assets/shaders/water.wgsl`).
#[derive(Asset, bevy::render::render_resource::AsBindGroup, TypePath, Debug, Clone)]
pub struct WaterExt {
    #[uniform(100)]
    pub to_planet: Mat4,
    /// x: depth everywhere (0: from the mesh), y: wave strength, z: left
    /// out this close to the camera.
    #[uniform(101)]
    pub params: Vec4,
}

impl bevy::pbr::MaterialExtension for WaterExt {
    fn fragment_shader() -> bevy::shader::ShaderRef {
        "shaders/water.wgsl".into()
    }
}

pub type WaterMaterial = bevy::pbr::ExtendedMaterial<StandardMaterial, WaterExt>;

fn water_material(params: Vec4) -> WaterMaterial {
    WaterMaterial {
        base: StandardMaterial {
            base_color: Color::srgba(0.1, 0.3, 0.35, 0.8),
            alpha_mode: AlphaMode::Blend,
            perceptual_roughness: 0.06,
            reflectance: 0.5,
            // (Seen from under the surface too.)
            cull_mode: None,
            double_sided: true,
            ..default()
        },
        extension: WaterExt { to_planet: Mat4::IDENTITY, params },
    }
}

/// The ground's four textures (see `assets/shaders/terrain.wgsl`).
#[derive(Asset, bevy::render::render_resource::AsBindGroup, TypePath, Debug, Clone)]
pub struct TerrainExt {
    #[texture(100)]
    #[sampler(101)]
    pub sand: Handle<Image>,
    #[texture(102)]
    #[sampler(103)]
    pub grass: Handle<Image>,
    #[texture(104)]
    #[sampler(105)]
    pub forest: Handle<Image>,
    #[texture(106)]
    #[sampler(107)]
    pub rock: Handle<Image>,
    /// World frame to the planet's (see `follow_planet`).
    #[uniform(108)]
    pub to_planet: Mat4,
    /// x: which world (0 the jungle moon, 1 Rime, 2 Cinder, 3 Ochre): how
    /// the shader colours its four grounds.
    #[uniform(109)]
    pub world: Vec4,
}

impl bevy::pbr::MaterialExtension for TerrainExt {
    fn fragment_shader() -> bevy::shader::ShaderRef {
        "shaders/terrain.wgsl".into()
    }
}

pub type TerrainMaterial = bevy::pbr::ExtendedMaterial<StandardMaterial, TerrainExt>;

/// A stretch of ground's vertex: where it is (in the ground's own frame),
/// and what the shader needs: the planet-frame position as texture
/// coordinates, and the ground's make-up as its colour.
pub fn ground_vertex(d: Vec3, radius: f32) -> ([f32; 2], [f32; 2], [f32; 4]) {
    let p = d * radius;
    let w = ground_weights(d);
    ([p.x, p.y], [p.z, 0.0], w.to_array())
}

/// Keeps the ground shader's idea of where the moon is up to date (the
/// world is re-centred on you now and then; the moon may turn).
fn follow_planet(globe: Option<Res<GlobeAssets>>, moon: Query<(&GlobalTransform, &Surface)>, mut terrains: ResMut<Assets<TerrainMaterial>>, mut waters: ResMut<Assets<WaterMaterial>>, mut last: Local<Mat4>) {
    let Some(globe) = globe else { return };
    let Some((gt, _)) = moon.iter().find(|(_, s)| s.world == 0) else { return };
    let m = Mat4::from(gt.affine().inverse());
    if m.abs_diff_eq(*last, 1.0e-4) {
        return;
    }
    *last = m;
    if let Some(t) = terrains.get_mut(&globe.terrain) {
        t.extension.to_planet = m;
    }
    for h in [&globe.water, &globe.far_sea] {
        if let Some(w) = waters.get_mut(h) {
            w.extension.to_planet = m;
        }
    }
}

fn terrain_material(assets: &AssetServer, materials: &mut Assets<TerrainMaterial>) -> Handle<TerrainMaterial> {
    let repeat = |s: &mut ImageLoaderSettings| {
        let mut d = ImageSamplerDescriptor::linear();
        d.set_address_mode(ImageAddressMode::Repeat);
        d.anisotropy_clamp = 8;
        s.sampler = ImageSampler::Descriptor(d);
    };
    let load = |p: &str| -> Handle<Image> { assets.load_with_settings(p.to_string(), repeat) };
    materials.add(TerrainMaterial {
        // (Matte: no sheen of sky off the ground at a low angle, which
        // washed it all out to a pale grey.)
        base: StandardMaterial { base_color: Color::WHITE, perceptual_roughness: 1.0, reflectance: 0.0, ..default() },
        extension: TerrainExt {
            sand: load("polyhaven/red_laterite_soil_stones/albedo.png"),
            grass: load("polyhaven/rocky_terrain_02/albedo.png"),
            forest: load("polyhaven/forest_ground_04/albedo.png"),
            rock: load("polyhaven/moon_rock_03/textures/moon_rock_03_diff_1k.jpg"),
            to_planet: Mat4::IDENTITY,
            world: Vec4::ZERO,
        },
    })
}

/// The other worlds' ground (see `worlds.rs` for where each of the four
/// lies): Rime's fresh snow, packed snow, blue ice and dark rock; Cinder's
/// ash, scoria, fresh lava rock (cracks still glowing) and crag; Ochre's
/// dune sand, cracked pans, gravel plains and banded sandstone.
pub fn world_terrain(assets: &AssetServer, materials: &mut Assets<TerrainMaterial>, world: u8) -> Handle<TerrainMaterial> {
    let repeat = |s: &mut ImageLoaderSettings| {
        let mut d = ImageSamplerDescriptor::linear();
        d.set_address_mode(ImageAddressMode::Repeat);
        d.anisotropy_clamp = 8;
        s.sampler = ImageSampler::Descriptor(d);
    };
    let load = |id: &str| -> Handle<Image> { assets.load_with_settings(format!("polyhaven/{id}/albedo.jpg"), repeat) };
    let ids = match world {
        1 => ["snow_02", "snow_01", "marble_cliff_01", "dark_rock_02"],
        2 => ["burned_ground_01", "rocks_ground_06", "dark_rock_02", "dark_rock_02"],
        _ => ["aerial_sand", "mud_cracked_dry_03", "gravelly_sand", "rock_boulder_cracked"],
    };
    materials.add(TerrainMaterial {
        base: StandardMaterial { base_color: Color::WHITE, perceptual_roughness: 1.0, reflectance: 0.0, ..default() },
        extension: TerrainExt { sand: load(ids[0]), grass: load(ids[1]), forest: load(ids[2]), rock: load(ids[3]), to_planet: Mat4::IDENTITY, world: Vec4::new(world as f32, 0.0, 0.0, 0.0) },
    })
}


pub fn scene(assets: &AssetServer, id: &str) -> Handle<Scene> {
    assets.load(GltfAssetLabel::Scene(0).from_asset(format!("polyhaven/{id}/{id}_1k.gltf")))
}

fn build_globe(
    mut commands: Commands,
    assets: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut waters: ResMut<Assets<WaterMaterial>>,
    mut terrains: ResMut<Assets<TerrainMaterial>>,
    moon: Single<Entity, With<Surface>>,
) {
    // Coarse cube-sphere for distance views, tucked under the detailed
    // chunk. The same ground (and make-up) as the cells laid near you, so
    // the two blend.
    let terrain = terrain_material(&assets, &mut terrains);
    commands.spawn((Mesh3d(meshes.add(globe_mesh(160))), MeshMaterial3d(terrain.clone()), Transform::default(), NotShadowCaster, ChildOf(*moon)));
    // Seas: from afar, one sphere (just under sea level, and left out round
    // you, where the cells laid near you have their own water with its
    // depth); near, each cell's own (see `worlds::dress_patches`).
    let far_sea = waters.add(water_material(Vec4::new(0.0, 1.0, 140.0, 0.0)));
    // (BTF_NOSEA=1: no far sea, for comparing pictures.)
    if std::env::var_os("BTF_NOSEA").is_none() {
        commands.spawn((Mesh3d(meshes.add(sea_mesh(160))), MeshMaterial3d(far_sea.clone()), Transform::default(), NotShadowCaster, ChildOf(*moon)));
    }
    let water = waters.add(water_material(Vec4::new(0.0, 1.0, 0.0, 0.0)));
    // The lake: a surface at its level, curved with the moon, knowing its
    // depth everywhere (the shore is wherever the ground rises out of it).
    {
        const G: i32 = 40;
        let c = lake_dir();
        let (a, b) = c.any_orthonormal_pair();
        let level = R + lake_level();
        let mut pos = Vec::new();
        let mut uv = Vec::new();
        for j in -G..=G {
            for i in -G..=G {
                let d = (c * R + (a * i as f32 + b * j as f32) * (LAKE_RADIUS / G as f32)).normalize();
                pos.push((d * level).to_array());
                uv.push([level - surface_radius(d), 0.0]);
            }
        }
        let w = (2 * G + 1) as u32;
        let mut idx = Vec::new();
        for j in 0..w - 1 {
            for i in 0..w - 1 {
                let p = j * w + i;
                let (q, r, t) = (p + 1, p + w, p + w + 1);
                let pa = Vec3::from(pos[p as usize]);
                let nrm = (Vec3::from(pos[q as usize]) - pa).cross(Vec3::from(pos[r as usize]) - pa);
                if nrm.dot(pa) > 0.0 {
                    idx.extend([p, q, r, q, t, r]);
                } else {
                    idx.extend([p, r, q, q, r, t]);
                }
            }
        }
        let mut m = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
        m.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos);
        m.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv);
        m.insert_indices(Indices::U32(idx));
        m.compute_smooth_normals();
        commands.spawn((Name::new("Lake"), Mesh3d(meshes.add(m)), MeshMaterial3d(water.clone()), Transform::default(), NotShadowCaster, ChildOf(*moon)));
    }

    commands.insert_resource(GlobeAssets { terrain, water, far_sea });
}

/// The far sea: a cube-sphere just under sea level, each point knowing how
/// deep the sea is there (below 0 on land, where it isn't drawn: the coarse
/// ground under it sits lower than the real ground).
fn sea_mesh(n: usize) -> Mesh {
    let faces = [Vec3::X, Vec3::NEG_X, Vec3::Y, Vec3::NEG_Y, Vec3::Z, Vec3::NEG_Z];
    let mut pos = Vec::new();
    let mut uvs = Vec::new();
    let mut idx = Vec::new();
    for f in faces {
        let (u, v) = (f.any_orthonormal_vector(), f.cross(f.any_orthonormal_vector()));
        let base = pos.len() as u32;
        for j in 0..=n {
            for i in 0..=n {
                let a = i as f32 / n as f32 * 2.0 - 1.0;
                let b = j as f32 / n as f32 * 2.0 - 1.0;
                let d = (f + u * a + v * b).normalize();
                pos.push((d * (R - 0.4)).to_array());
                uvs.push([-height(d), 0.0]);
            }
        }
        let w = n as u32 + 1;
        for j in 0..n as u32 {
            for i in 0..n as u32 {
                let a = base + j * w + i;
                let (b, c, d) = (a + 1, a + w, a + w + 1);
                let pa = Vec3::from(pos[a as usize]);
                let nrm = (Vec3::from(pos[b as usize]) - pa).cross(Vec3::from(pos[c as usize]) - pa);
                if nrm.dot(pa) > 0.0 {
                    idx.extend([a, b, c, b, d, c]);
                } else {
                    idx.extend([a, c, b, b, c, d]);
                }
            }
        }
    }
    let mut m = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
    m.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos);
    m.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    m.insert_indices(Indices::U32(idx));
    m.compute_smooth_normals();
    m
}

fn globe_mesh(n: usize) -> Mesh {
    let faces = [Vec3::X, Vec3::NEG_X, Vec3::Y, Vec3::NEG_Y, Vec3::Z, Vec3::NEG_Z];
    let mut pos = Vec::new();
    let mut col = Vec::new();
    let mut idx = Vec::new();
    let mut uvs = Vec::new();
    let mut uvb = Vec::new();
    let step = 2.0 / n as f32;
    for f in faces {
        let (u, v) = (f.any_orthonormal_vector(), f.cross(f.any_orthonormal_vector()));
        let base = pos.len() as u32;
        for j in 0..=n {
            for i in 0..=n {
                let a = i as f32 / n as f32 * 2.0 - 1.0;
                let b = j as f32 / n as f32 * 2.0 - 1.0;
                let d = (f + u * a + v * b).normalize();
                let h = height(d);
                // Under the real ground, and under all of it nearby (up
                // close each cell of ground is drawn in detail on top, see
                // `moon::patch_at`; this coarse shell mustn't show through in
                // a valley between its points).
                let mut low = h;
                for (da, db) in [(-0.6f32, 0.0f32), (0.6, 0.0), (0.0, -0.6), (0.0, 0.6), (-0.4, -0.4), (0.4, 0.4), (-0.4, 0.4), (0.4, -0.4)] {
                    low = low.min(height((f + u * (a + da * step) + v * (b + db * step)).normalize()));
                }
                pos.push((d * (R + low.max(-60.0) - 4.0)).to_array());
                let (ua, ub, w) = ground_vertex(d, R + h.max(-60.0));
                col.push(w);
                uvs.push(ua);
                uvb.push(ub);
            }
        }
        let w = n as u32 + 1;
        for j in 0..n as u32 {
            for i in 0..n as u32 {
                let a = base + j * w + i;
                let (b, c, d) = (a + 1, a + w, a + w + 1);
                // Wind outward.
                let pa = Vec3::from(pos[a as usize]);
                let nrm = (Vec3::from(pos[b as usize]) - pa).cross(Vec3::from(pos[c as usize]) - pa);
                if nrm.dot(pa) > 0.0 {
                    idx.extend([a, b, c, b, d, c]);
                } else {
                    idx.extend([a, c, b, b, c, d]);
                }
            }
        }
    }
    let mut m = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
    m.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos);
    m.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    m.insert_attribute(Mesh::ATTRIBUTE_UV_1, uvb);
    m.insert_attribute(Mesh::ATTRIBUTE_COLOR, col);
    m.insert_indices(Indices::U32(idx));
    m.compute_smooth_normals();
    m
}



