//! Each race's design language: what their hulls are plated with, what
//! their rooms are lined with, how they light them, what their doors are
//! like, and the props they fill rooms with.
//!
//! - **Humans (the Concord)**: grey plated, boxy, utilitarian. Warm white
//!   light, sliding doors, hazard stripes, numbered bulkheads.
//! - **Tessari**: pearl and pale gold, smooth and swept. Tall airy rooms,
//!   open archways, cyan light lines in the floor, gardens aboard.
//! - **Vorr**: blackened iron and rust. Low ceilings, narrow passages, heavy
//!   blast doors, red light, weapons on every wall, no windows to speak of.
//! - **Ixil**: grown, not built, but grown hard. Lacquered beetle-black
//!   carapace in overlapping plates, wing-cases, mandibles, compound eyes.
//!   Inside: chitin ribs, membranes for doors, green bioluminescence, and
//!   the cocoons where they keep what they collect.
//! - **Oruun** (the Wheelborn): weathered grey and rust, built like the big
//!   orbital. Long drum-banded spines, spinning gyre wheels, solar wings,
//!   radiator fins, amber light, red and white beacons. Warm, worn rooms.
//! - **The Ancients** (the derelict's makers): carved black stone, built
//!   like temples: stepped terraces, halo rings on buttresses, one great
//!   lens, glyph trenches still faintly lit. Built to a scale nothing human
//!   needs. Abandoned; long dead and airless.

use bevy::prelude::*;

use crate::ship::{Mats, Style};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Race {
    Human,
    Tessari,
    Vorr,
    Ixil,
    Oruun,
    Ancient,
    /// Whoever builds the green sphere: the Silent, the Concord calls them.
    Silent,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Doors {
    /// Sliding doors.
    Slide,
    /// Open archways.
    Arch,
    /// Sliding doors in a heavy armoured frame.
    Blast,
}

#[derive(Clone)]
#[allow(dead_code)]
pub(crate) struct Kit {
    pub race: Race,
    // Outside.
    pub hull: Handle<StandardMaterial>,
    pub hull_dark: Handle<StandardMaterial>,
    pub accent: Handle<StandardMaterial>,
    pub metal: Handle<StandardMaterial>,
    /// The race's signature glow: drives, seams, running lights.
    pub glow: Handle<StandardMaterial>,
    pub window: Handle<StandardMaterial>,
    /// Hull windows from outside: glass with a lit room behind it, dark
    /// glass (nobody home), and the armoured shutter a dark ship closes.
    pub pane: Handle<StandardMaterial>,
    pub pane_dark: Handle<StandardMaterial>,
    pub shutter: Handle<StandardMaterial>,
    pub red: Handle<StandardMaterial>,
    pub green: Handle<StandardMaterial>,
    pub white: Handle<StandardMaterial>,
    // Inside.
    pub style: Style,
    pub wall_alt: Handle<StandardMaterial>,
    pub panel: Handle<StandardMaterial>,
    pub screen: Handle<StandardMaterial>,
    pub screen2: Handle<StandardMaterial>,
    pub fabric: Handle<StandardMaterial>,
    pub strip: Handle<StandardMaterial>,
    pub floor_glow: Handle<StandardMaterial>,
    pub reactor: Handle<StandardMaterial>,
    pub plant: Handle<StandardMaterial>,
    pub soil: Handle<StandardMaterial>,
    /// Trees: three shades of foliage (dark, mid, light) and bark.
    pub leaves: [Handle<StandardMaterial>; 3],
    pub bark: Handle<StandardMaterial>,
    pub water: Handle<StandardMaterial>,
    pub glass: Handle<StandardMaterial>,
    /// Hull glass: the outer pane of a window, flush in the skin; tinted,
    /// glossy enough to catch the light.
    pub hull_glass: Handle<StandardMaterial>,
    /// The same glass over a window's well on the hull: seen only from
    /// outside (from in the room you look straight through it).
    pub outer_pane: Handle<StandardMaterial>,
    /// The black inside of a gun's barrel.
    pub bore: Handle<StandardMaterial>,
    pub flesh: Handle<StandardMaterial>,
    pub bone: Handle<StandardMaterial>,
    pub hazard: Handle<StandardMaterial>,
    pub light: Color,
    pub lumens: f32,
    pub doors: Doors,
    /// Standard ceiling height and corridor half-width.
    pub ceiling: f32,
    pub corridor: f32,
}

/// Props from the asset packs, loaded once.
#[derive(Resource, Clone)]
#[allow(dead_code)]
pub(crate) struct FleetAssets {
    pub desk: Handle<Scene>,
    pub locker: Handle<Scene>,
    pub crate_small: Handle<Scene>,
    pub chair: Handle<Scene>,
    pub shelves: Handle<Scene>,
    pub shelves_short: Handle<Scene>,
    pub barrel: Handle<Scene>,
    pub medkit: Handle<Scene>,
    pub ammo: Handle<Scene>,
    pub crate_big: Handle<Scene>,
    pub crate_tarp: Handle<Scene>,
    pub computer: Handle<Scene>,
    pub computer_small: Handle<Scene>,
    pub container: Handle<Scene>,
    pub pod: Handle<Scene>,
    pub capsule: Handle<Scene>,
    pub teleporter: Handle<Scene>,
    pub pipes: Handle<Scene>,
    pub column: Handle<Scene>,
    pub rifle: Handle<Scene>,
    pub fighter: Handle<Scene>,
    pub turret: Handle<Scene>,
    pub dish: Handle<Scene>,
    pub specimens: [Handle<Scene>; 3],
    pub kits: Vec<Kit>,
    /// What a bow camera sees, for cockpits with screens instead of
    /// windows; and the screen material showing it.
    pub feed_image: Handle<Image>,
    pub feed: Handle<StandardMaterial>,
    /// A station's ops band: six views round it (see `plan::OPS_TILES`).
    pub ops_image: Handle<Image>,
    pub ops: Handle<StandardMaterial>,
    /// Work-light beams, faint and additive: warm, the Ancients' teal, the
    /// Silent's green.
    pub beams: [[Handle<StandardMaterial>; 4]; 3],
    /// Door signs' pictures (see `signs`), lit.
    pub signs: Handle<StandardMaterial>,
}

impl FleetAssets {
    pub fn kit(&self, race: Race) -> &Kit {
        self.kits.iter().find(|k| k.race == race).unwrap_or(&self.kits[0])
    }
}

fn repeat(s: &mut bevy::image::ImageLoaderSettings) {
    s.sampler = bevy::image::ImageSampler::Descriptor(bevy::image::ImageSamplerDescriptor {
        address_mode_u: bevy::image::ImageAddressMode::Repeat,
        address_mode_v: bevy::image::ImageAddressMode::Repeat,
        ..bevy::image::ImageSamplerDescriptor::linear()
    });
}

fn linear(s: &mut bevy::image::ImageLoaderSettings) {
    s.is_srgb = false;
    repeat(s);
}

pub(crate) fn load(assets: &AssetServer, materials: &mut Assets<StandardMaterial>, images: &mut Assets<Image>, mats: &Mats) -> FleetAssets {
    let scene = |p: &str| assets.load::<Scene>(GltfAssetLabel::Scene(0).from_asset(p.to_string()));
    let ess = |n: &str| scene(&format!("models/props/essentials/{n}.gltf"));
    let sci = |n: &str| scene(&format!("models/scifi/{n}.glb"));
    // The SciFi Corridor kit's panel sets: base colour, normal, ORM.
    let panel = |materials: &mut Assets<StandardMaterial>, name: &str, tint: Color, metal: f32, rough: f32| {
        let dir = "models/corridor/textures";
        let has_orm = crate::assets_dir().join(format!("{dir}/{name}_ORM.jpg")).exists();
        let orm = has_orm.then(|| assets.load_with_settings(format!("{dir}/{name}_ORM.jpg"), linear));
        materials.add(StandardMaterial {
            base_color: tint,
            base_color_texture: Some(assets.load_with_settings(format!("{dir}/{name}_BaseColor.jpg"), repeat)),
            normal_map_texture: Some(assets.load_with_settings(format!("{dir}/{name}_Normal.jpg"), linear)),
            metallic_roughness_texture: orm.clone(),
            occlusion_texture: orm,
            metallic: if has_orm { 1.0 } else { metal },
            perceptual_roughness: if has_orm { 1.0 } else { rough },
            ..default()
        })
    };
    let h_grey = panel(materials, "tile_panel_grey", Color::srgb(0.72, 0.77, 0.84), 0.5, 0.5);
    let _h_white = panel(materials, "tile_panel_white", Color::srgb(0.85, 0.86, 0.88), 0.2, 0.5);
    let h_steel = panel(materials, "tile_steel", Color::WHITE, 0.6, 0.45);
    let h_blue = panel(materials, "tile_panel_blue", Color::WHITE, 0.4, 0.5);
    let h_orange = panel(materials, "tile_panel_orange", Color::WHITE, 0.4, 0.5);
    let t_white = panel(materials, "tile_panel_white", Color::srgb(0.95, 0.93, 0.88), 0.15, 0.35);
    let t_floor = panel(materials, "tile_panel_white", Color::srgb(0.62, 0.6, 0.55), 0.3, 0.4);
    let v_steel = panel(materials, "tile_steel", Color::srgb(0.45, 0.4, 0.38), 0.7, 0.5);
    let v_rust = panel(materials, "tile_steel", Color::srgb(0.5, 0.28, 0.2), 0.6, 0.6);
    let v_grey = panel(materials, "tile_panel_grey", Color::srgb(0.32, 0.3, 0.3), 0.6, 0.5);

    let alien = crate::textures::alien_textures(29);
    let a_alb = images.add(alien.albedo);
    let a_nrm = images.add(alien.normal);
    let organic = |materials: &mut Assets<StandardMaterial>, c: Color, metal: f32, rough: f32, e: LinearRgba| {
        materials.add(StandardMaterial { base_color: c, base_color_texture: Some(a_alb.clone()), normal_map_texture: Some(a_nrm.clone()), metallic: metal, perceptual_roughness: rough, emissive: e, ..default() })
    };
    let plain = |materials: &mut Assets<StandardMaterial>, c: Color, metal: f32, rough: f32| materials.add(StandardMaterial { base_color: c, metallic: metal, perceptual_roughness: rough, ..default() });
    let glow = |materials: &mut Assets<StandardMaterial>, c: LinearRgba| materials.add(StandardMaterial { base_color: Color::BLACK, emissive: c, ..default() });
    // Instrument screens: the station's display textures in the race's own
    // colour, dim enough to read as readouts, not as lamps.
    let tex_a = materials.get(&mats.amber_screen).and_then(|m| m.emissive_texture.clone());
    let tex_b = materials.get(&mats.green_screen).and_then(|m| m.emissive_texture.clone());
    let display = |materials: &mut Assets<StandardMaterial>, c: LinearRgba, second: bool| {
        let tex = if second { tex_b.clone() } else { tex_a.clone() };
        materials.add(StandardMaterial { base_color: Color::srgb(0.01, 0.01, 0.012), emissive: c * 0.55, emissive_texture: tex, perceptual_roughness: 0.2, ..default() })
    };
    let hull_glass = |materials: &mut Assets<StandardMaterial>, c: Color| {
        materials.add(StandardMaterial { base_color: c, alpha_mode: AlphaMode::Blend, perceptual_roughness: 0.04, reflectance: 0.8, metallic: 0.0, double_sided: true, cull_mode: None, ..default() })
    };
    let outer_pane = |materials: &mut Assets<StandardMaterial>, c: Color| {
        materials.add(StandardMaterial { base_color: c, alpha_mode: AlphaMode::Blend, perceptual_roughness: 0.04, reflectance: 0.8, metallic: 0.0, ..default() })
    };
    let glass = |materials: &mut Assets<StandardMaterial>, c: Color, e: LinearRgba| {
        materials.add(StandardMaterial { base_color: c, emissive: e, alpha_mode: AlphaMode::Blend, perceptual_roughness: 0.05, reflectance: 0.6, double_sided: true, cull_mode: None, ..default() })
    };

    // Hull plating, a style per race (see `textures::hull_plating`): one tile
    // covers 8 m of hull (hull UVs run a unit per 4 m).
    use crate::textures::{hull_plating, Plating};
    let plating: Vec<(Plating, Handle<Image>, Handle<Image>)> = [(Plating::Panels, 41u32), (Plating::Armour, 42), (Plating::Smooth, 43), (Plating::Carapace, 44), (Plating::Stone, 45)]
        .into_iter()
        .map(|(s, seed)| {
            let t = hull_plating(seed, s);
            (s, images.add(t.albedo), images.add(t.normal))
        })
        .collect();
    let plated = |materials: &mut Assets<StandardMaterial>, style: Plating, c: Color, metal: f32, rough: f32, coat: f32| {
        let (_, alb, nrm) = plating.iter().find(|(s, ..)| *s == style).unwrap();
        materials.add(StandardMaterial {
            base_color: c,
            base_color_texture: Some(alb.clone()),
            normal_map_texture: Some(nrm.clone()),
            metallic: metal,
            perceptual_roughness: rough,
            clearcoat: coat,
            uv_transform: bevy::math::Affine2::from_scale(Vec2::splat(0.5)),
            ..default()
        })
    };
    let pane_glow = images.add(crate::textures::window_glow(5));
    let pane = |materials: &mut Assets<StandardMaterial>, e: LinearRgba| {
        materials.add(StandardMaterial {
            base_color: Color::srgb(0.02, 0.025, 0.03),
            emissive: e,
            emissive_texture: Some(pane_glow.clone()),
            metallic: 0.0,
            perceptual_roughness: 0.06,
            reflectance: 0.9,
            ..default()
        })
    };
    let pane_dark = materials.add(StandardMaterial { base_color: Color::srgb(0.015, 0.02, 0.025), metallic: 0.0, perceptual_roughness: 0.05, reflectance: 0.9, ..default() });
    let red = glow(materials, LinearRgba::rgb(14.0, 0.6, 0.3));
    let green = glow(materials, LinearRgba::rgb(0.3, 12.0, 1.0));
    let white = glow(materials, LinearRgba::rgb(10.0, 10.0, 11.0));
    let plant = plain(materials, Color::srgb(0.17, 0.38, 0.12), 0.0, 0.8);
    let soil = plain(materials, Color::srgb(0.12, 0.08, 0.05), 0.0, 1.0);
    let leaf = |materials: &mut Assets<StandardMaterial>, c: [(f32, f32, f32); 3], glow: f32| {
        c.map(|(r, g, b)| materials.add(StandardMaterial { base_color: Color::srgb(r, g, b), perceptual_roughness: 0.85, emissive: LinearRgba::rgb(r, g, b) * glow, diffuse_transmission: 0.3, ..default() }))
    };

    let human = Kit {
        race: Race::Human,
        hull: plated(materials, Plating::Panels, Color::srgb(0.68, 0.72, 0.78), 0.5, 0.5, 0.0),
        hull_dark: plated(materials, Plating::Panels, Color::srgb(0.3, 0.31, 0.34), 0.6, 0.45, 0.0),
        accent: plated(materials, Plating::Panels, Color::srgb(0.16, 0.23, 0.42), 0.4, 0.45, 0.0),
        metal: mats.trim.clone(),
        glow: glow(materials, LinearRgba::rgb(3.0, 5.5, 14.0)),
        window: glow(materials, LinearRgba::rgb(3.2, 2.5, 1.5)),
        pane: pane(materials, LinearRgba::rgb(1.6, 1.25, 0.75)),
        pane_dark: pane_dark.clone(),
        shutter: plated(materials, Plating::Armour, Color::srgb(0.22, 0.23, 0.25), 0.7, 0.45, 0.0),
        red: red.clone(),
        green: green.clone(),
        white: white.clone(),
        style: Style { wall: h_grey.clone(), floor: h_steel.clone(), ceiling: panel(materials, "tile_panel_grey", Color::srgb(0.7, 0.7, 0.72), 0.5, 0.5), trim: mats.trim.clone(), tile: 2.0 },
        wall_alt: h_blue,
        panel: mats.wall_dark.clone(),
        screen: mats.amber_screen.clone(),
        screen2: mats.green_screen.clone(),
        fabric: plain(materials, Color::srgb(0.2, 0.24, 0.3), 0.0, 0.85),
        strip: mats.light_strip.clone(),
        floor_glow: mats.amber_screen.clone(),
        reactor: glow(materials, LinearRgba::rgb(1.5, 4.0, 9.0)),
        plant: plant.clone(),
        soil: soil.clone(),
        leaves: leaf(materials, [(0.07, 0.2, 0.05), (0.13, 0.32, 0.08), (0.28, 0.45, 0.12)], 0.0),
        bark: plain(materials, Color::srgb(0.22, 0.16, 0.1), 0.0, 0.95),
        water: glass(materials, Color::srgba(0.1, 0.25, 0.35, 0.5), LinearRgba::rgb(0.05, 0.2, 0.3)),
        glass: mats.glass.clone(),
        hull_glass: hull_glass(materials, Color::srgba(0.1, 0.14, 0.18, 0.3)),
        outer_pane: outer_pane(materials, Color::srgba(0.1, 0.14, 0.18, 0.3)),
        bore: materials.add(StandardMaterial { base_color: Color::srgb(0.012, 0.012, 0.014), perceptual_roughness: 1.0, reflectance: 0.0, ..default() }),
        flesh: plain(materials, Color::srgb(0.5, 0.42, 0.38), 0.0, 0.7),
        bone: plain(materials, Color::srgb(0.7, 0.66, 0.56), 0.0, 0.5),
        hazard: mats.hazard.clone(),
        light: Color::srgb(1.0, 0.86, 0.68),
        lumens: 60_000.0,
        doors: Doors::Slide,
        ceiling: 2.8,
        corridor: 1.0,
    };
    let tessari = Kit {
        race: Race::Tessari,
        hull: plated(materials, Plating::Smooth, Color::srgb(0.95, 0.96, 0.93), 0.25, 0.3, 0.6),
        hull_dark: plated(materials, Plating::Smooth, Color::srgb(0.6, 0.55, 0.42), 0.8, 0.25, 0.0),
        accent: plated(materials, Plating::Smooth, Color::srgb(0.82, 0.68, 0.35), 0.9, 0.22, 0.0),
        metal: plain(materials, Color::srgb(0.72, 0.64, 0.45), 0.9, 0.25),
        glow: glow(materials, LinearRgba::rgb(0.6, 6.0, 7.0)),
        window: glow(materials, LinearRgba::rgb(1.6, 3.8, 4.0)),
        pane: pane(materials, LinearRgba::rgb(0.8, 1.9, 2.0)),
        pane_dark: pane_dark.clone(),
        shutter: plated(materials, Plating::Smooth, Color::srgb(0.6, 0.55, 0.42), 0.8, 0.25, 0.0),
        red: red.clone(),
        green: green.clone(),
        white: white.clone(),
        style: Style { wall: t_white.clone(), floor: t_floor, ceiling: t_white.clone(), trim: plain(materials, Color::srgb(0.7, 0.6, 0.4), 0.9, 0.25), tile: 3.0 },
        wall_alt: plain(materials, Color::srgb(0.82, 0.8, 0.74), 0.1, 0.3),
        panel: plain(materials, Color::srgb(0.88, 0.86, 0.8), 0.2, 0.25),
        screen: display(materials, LinearRgba::rgb(0.5, 3.5, 4.2), false),
        screen2: display(materials, LinearRgba::rgb(3.0, 2.6, 1.2), true),
        fabric: plain(materials, Color::srgb(0.32, 0.5, 0.52), 0.0, 0.7),
        strip: glow(materials, LinearRgba::rgb(2.6, 4.2, 4.4)),
        floor_glow: glow(materials, LinearRgba::rgb(0.3, 3.0, 3.4)),
        reactor: glow(materials, LinearRgba::rgb(2.0, 9.0, 8.0)),
        plant: plain(materials, Color::srgb(0.2, 0.45, 0.3), 0.0, 0.7),
        soil: plain(materials, Color::srgb(0.3, 0.25, 0.2), 0.0, 1.0),
        leaves: leaf(materials, [(0.45, 0.52, 0.48), (0.66, 0.72, 0.62), (0.9, 0.86, 0.66)], 0.05),
        bark: plain(materials, Color::srgb(0.85, 0.83, 0.78), 0.0, 0.5),
        water: glass(materials, Color::srgba(0.2, 0.6, 0.6, 0.45), LinearRgba::rgb(0.1, 0.8, 0.8)),
        glass: glass(materials, Color::srgba(0.7, 0.95, 1.0, 0.15), LinearRgba::rgb(0.0, 0.05, 0.06)),
        hull_glass: hull_glass(materials, Color::srgba(0.3, 0.32, 0.22, 0.3)),
        outer_pane: outer_pane(materials, Color::srgba(0.3, 0.32, 0.22, 0.3)),
        bore: materials.add(StandardMaterial { base_color: Color::srgb(0.012, 0.012, 0.014), perceptual_roughness: 1.0, reflectance: 0.0, ..default() }),
        flesh: plain(materials, Color::srgb(0.6, 0.55, 0.5), 0.0, 0.6),
        bone: plain(materials, Color::srgb(0.8, 0.76, 0.66), 0.1, 0.4),
        hazard: plain(materials, Color::srgb(0.75, 0.62, 0.32), 0.9, 0.22),
        light: Color::srgb(0.75, 0.95, 1.0),
        lumens: 70_000.0,
        doors: Doors::Arch,
        ceiling: 3.4,
        corridor: 1.3,
    };
    let vorr = Kit {
        race: Race::Vorr,
        hull: plated(materials, Plating::Armour, Color::srgb(0.46, 0.42, 0.4), 0.7, 0.55, 0.0),
        hull_dark: plated(materials, Plating::Armour, Color::srgb(0.13, 0.12, 0.12), 0.7, 0.55, 0.0),
        accent: plated(materials, Plating::Armour, Color::srgb(0.55, 0.31, 0.22), 0.6, 0.6, 0.0),
        metal: plain(materials, Color::srgb(0.2, 0.18, 0.17), 0.85, 0.45),
        glow: glow(materials, LinearRgba::rgb(12.0, 2.5, 0.4)),
        window: glow(materials, LinearRgba::rgb(9.0, 1.6, 0.3)),
        pane: pane(materials, LinearRgba::rgb(3.0, 0.6, 0.12)),
        pane_dark: pane_dark.clone(),
        shutter: plated(materials, Plating::Armour, Color::srgb(0.13, 0.12, 0.12), 0.7, 0.55, 0.0),
        red: red.clone(),
        green: green.clone(),
        white: white.clone(),
        style: Style { wall: v_grey.clone(), floor: v_steel.clone(), ceiling: plain(materials, Color::srgb(0.12, 0.11, 0.11), 0.6, 0.6), trim: plain(materials, Color::srgb(0.08, 0.07, 0.07), 0.8, 0.4), tile: 2.0 },
        wall_alt: v_rust.clone(),
        panel: plain(materials, Color::srgb(0.15, 0.13, 0.13), 0.7, 0.5),
        screen: display(materials, LinearRgba::rgb(5.0, 0.8, 0.2), false),
        screen2: display(materials, LinearRgba::rgb(4.0, 2.2, 0.3), true),
        fabric: plain(materials, Color::srgb(0.25, 0.12, 0.1), 0.0, 0.9),
        strip: glow(materials, LinearRgba::rgb(5.0, 0.9, 0.3)),
        floor_glow: glow(materials, LinearRgba::rgb(4.0, 0.6, 0.1)),
        reactor: glow(materials, LinearRgba::rgb(9.0, 3.0, 0.6)),
        plant: plant.clone(),
        soil: soil.clone(),
        leaves: leaf(materials, [(0.25, 0.12, 0.04), (0.45, 0.22, 0.06), (0.62, 0.38, 0.1)], 0.0),
        bark: plain(materials, Color::srgb(0.12, 0.09, 0.07), 0.0, 1.0),
        water: glass(materials, Color::srgba(0.3, 0.1, 0.05, 0.6), LinearRgba::rgb(0.3, 0.05, 0.0)),
        glass: mats.glass.clone(),
        hull_glass: hull_glass(materials, Color::srgba(0.16, 0.08, 0.05, 0.3)),
        outer_pane: outer_pane(materials, Color::srgba(0.16, 0.08, 0.05, 0.3)),
        bore: materials.add(StandardMaterial { base_color: Color::srgb(0.012, 0.012, 0.014), perceptual_roughness: 1.0, reflectance: 0.0, ..default() }),
        flesh: plain(materials, Color::srgb(0.45, 0.3, 0.28), 0.0, 0.7),
        bone: plain(materials, Color::srgb(0.75, 0.7, 0.6), 0.0, 0.5),
        hazard: mats.hazard.clone(),
        light: Color::srgb(1.0, 0.45, 0.25),
        lumens: 45_000.0,
        doors: Doors::Blast,
        ceiling: 2.6,
        corridor: 0.85,
    };
        let chitin_dark = organic(materials, Color::srgb(0.22, 0.16, 0.28), 0.5, 0.25, LinearRgba::BLACK);
    let ixil = Kit {
        race: Race::Ixil,
        // Outside, a lacquered carapace: beetle-black shot with violet,
        // plates of bottle green, bone-pale mandibles.
        hull: plated(materials, Plating::Carapace, Color::srgb(0.17, 0.14, 0.2), 0.55, 0.26, 1.0),
        hull_dark: plated(materials, Plating::Carapace, Color::srgb(0.12, 0.1, 0.14), 0.5, 0.22, 1.0),
        accent: plated(materials, Plating::Carapace, Color::srgb(0.07, 0.19, 0.12), 0.6, 0.24, 1.0),
        metal: organic(materials, Color::srgb(0.62, 0.58, 0.48), 0.2, 0.35, LinearRgba::BLACK),
        glow: glow(materials, LinearRgba::rgb(0.6, 9.0, 2.0)),
        window: glow(materials, LinearRgba::rgb(0.4, 3.5, 0.9)),
        pane: pane(materials, LinearRgba::rgb(0.25, 1.8, 0.5)),
        pane_dark: pane_dark.clone(),
        shutter: plated(materials, Plating::Carapace, Color::srgb(0.12, 0.1, 0.14), 0.5, 0.22, 1.0),
        red: red.clone(),
        green: green.clone(),
        white: white.clone(),
        style: Style {
            wall: organic(materials, Color::srgb(0.36, 0.28, 0.42), 0.3, 0.35, LinearRgba::BLACK),
            floor: organic(materials, Color::srgb(0.25, 0.2, 0.28), 0.2, 0.5, LinearRgba::BLACK),
            ceiling: chitin_dark.clone(),
            trim: organic(materials, Color::srgb(0.16, 0.2, 0.17), 0.3, 0.3, LinearRgba::rgb(0.0, 0.012, 0.003)),
            tile: 3.0,
        },
        wall_alt: organic(materials, Color::srgb(0.28, 0.36, 0.3), 0.3, 0.35, LinearRgba::BLACK),
        panel: chitin_dark.clone(),
        screen: display(materials, LinearRgba::rgb(0.4, 5.0, 1.2), false),
        screen2: display(materials, LinearRgba::rgb(3.0, 4.0, 0.4), true),
        fabric: organic(materials, Color::srgb(0.4, 0.42, 0.3), 0.0, 0.6, LinearRgba::BLACK),
        strip: glow(materials, LinearRgba::rgb(0.3, 3.5, 0.9)),
        floor_glow: glow(materials, LinearRgba::rgb(0.2, 2.5, 0.6)),
        reactor: glow(materials, LinearRgba::rgb(1.0, 14.0, 3.0)),
        plant: organic(materials, Color::srgb(0.3, 0.45, 0.2), 0.0, 0.5, LinearRgba::rgb(0.0, 0.1, 0.02)),
        soil: plain(materials, Color::srgb(0.08, 0.06, 0.08), 0.0, 1.0),
        leaves: leaf(materials, [(0.05, 0.2, 0.12), (0.1, 0.35, 0.2), (0.2, 0.6, 0.35)], 0.15),
        bark: plain(materials, Color::srgb(0.08, 0.07, 0.09), 0.0, 0.6),
        water: glass(materials, Color::srgba(0.3, 0.8, 0.4, 0.35), LinearRgba::rgb(0.05, 0.6, 0.15)),
        glass: glass(materials, Color::srgba(0.6, 0.85, 0.5, 0.3), LinearRgba::rgb(0.02, 0.3, 0.08)),
        hull_glass: hull_glass(materials, Color::srgba(0.06, 0.16, 0.07, 0.3)),
        outer_pane: outer_pane(materials, Color::srgba(0.06, 0.16, 0.07, 0.3)),
        bore: materials.add(StandardMaterial { base_color: Color::srgb(0.012, 0.012, 0.014), perceptual_roughness: 1.0, reflectance: 0.0, ..default() }),
        flesh: plain(materials, Color::srgb(0.55, 0.5, 0.42), 0.0, 0.6),
        bone: organic(materials, Color::srgb(0.75, 0.72, 0.6), 0.1, 0.4, LinearRgba::BLACK),
        hazard: organic(materials, Color::srgb(0.3, 0.5, 0.25), 0.2, 0.4, LinearRgba::rgb(0.0, 0.3, 0.05)),
        light: Color::srgb(0.45, 1.0, 0.55),
        lumens: 35_000.0,
        doors: Doors::Arch,
        ceiling: 3.2,
        corridor: 1.1,
    };
    let o_hull = plated(materials, Plating::Panels, Color::srgb(0.64, 0.66, 0.69), 0.35, 0.55, 0.0);
    let o_dark = plated(materials, Plating::Panels, Color::srgb(0.28, 0.28, 0.3), 0.5, 0.5, 0.0);
    let o_rust = plated(materials, Plating::Panels, Color::srgb(0.53, 0.4, 0.3), 0.35, 0.6, 0.0);
    let oruun = Kit {
        race: Race::Oruun,
        hull: o_hull.clone(),
        hull_dark: o_dark.clone(),
        accent: o_rust.clone(),
        metal: mats.trim.clone(),
        glow: glow(materials, LinearRgba::rgb(9.0, 6.0, 2.2)),
        window: glow(materials, LinearRgba::rgb(5.0, 3.3, 1.4)),
        pane: pane(materials, LinearRgba::rgb(2.0, 1.35, 0.6)),
        pane_dark: pane_dark.clone(),
        shutter: o_dark.clone(),
        red: red.clone(),
        green: green.clone(),
        white: white.clone(),
        style: Style { wall: panel(materials, "tile_panel_grey", Color::srgb(0.7, 0.66, 0.6), 0.4, 0.55), floor: o_dark.clone(), ceiling: panel(materials, "tile_panel_grey", Color::srgb(0.5, 0.48, 0.45), 0.4, 0.55), trim: o_rust.clone(), tile: 2.2 },
        wall_alt: h_orange.clone(),
        panel: plain(materials, Color::srgb(0.22, 0.2, 0.18), 0.5, 0.5),
        screen: mats.amber_screen.clone(),
        screen2: display(materials, LinearRgba::rgb(4.5, 2.0, 0.6), true),
        fabric: plain(materials, Color::srgb(0.38, 0.26, 0.18), 0.0, 0.85),
        strip: glow(materials, LinearRgba::rgb(5.0, 3.6, 1.8)),
        floor_glow: glow(materials, LinearRgba::rgb(3.5, 2.2, 0.6)),
        reactor: glow(materials, LinearRgba::rgb(8.0, 5.0, 1.5)),
        plant: plant.clone(),
        soil: soil.clone(),
        leaves: leaf(materials, [(0.15, 0.1, 0.25), (0.3, 0.2, 0.42), (0.55, 0.4, 0.62)], 0.05),
        bark: plain(materials, Color::srgb(0.2, 0.17, 0.16), 0.0, 0.9),
        water: glass(materials, Color::srgba(0.15, 0.25, 0.3, 0.5), LinearRgba::rgb(0.05, 0.15, 0.2)),
        glass: mats.glass.clone(),
        hull_glass: hull_glass(materials, Color::srgba(0.18, 0.13, 0.08, 0.3)),
        outer_pane: outer_pane(materials, Color::srgba(0.18, 0.13, 0.08, 0.3)),
        bore: materials.add(StandardMaterial { base_color: Color::srgb(0.012, 0.012, 0.014), perceptual_roughness: 1.0, reflectance: 0.0, ..default() }),
        flesh: plain(materials, Color::srgb(0.5, 0.45, 0.4), 0.0, 0.7),
        bone: plain(materials, Color::srgb(0.7, 0.66, 0.56), 0.0, 0.5),
        hazard: mats.hazard.clone(),
        light: Color::srgb(1.0, 0.78, 0.52),
        lumens: 55_000.0,
        doors: Doors::Slide,
        ceiling: 2.8,
        corridor: 1.0,
    };
    let ancient = Kit {
        race: Race::Ancient,
        // Outside, dressed stone: dark basalt blocks, polished black trim,
        // a paler stone for the carving.
        // (Filmed with the dust of ages: the stone dulled and browned, the
        // black trim long past polished.)
        hull: plated(materials, Plating::Stone, Color::srgb(0.25, 0.235, 0.22), 0.05, 0.9, 0.0),
        hull_dark: plain(materials, Color::srgb(0.04, 0.037, 0.034), 0.15, 0.6),
        accent: plated(materials, Plating::Stone, Color::srgb(0.42, 0.39, 0.34), 0.05, 0.88, 0.0),
        metal: plain(materials, Color::srgb(0.06, 0.065, 0.07), 0.4, 0.3),
        // (Its seams barely lit after all this time.)
        glow: glow(materials, LinearRgba::rgb(0.04, 0.26, 0.23)),
        window: glow(materials, LinearRgba::rgb(0.02, 0.12, 0.11)),
        pane: pane(materials, LinearRgba::rgb(0.03, 0.2, 0.18)),
        pane_dark: pane_dark.clone(),
        shutter: plain(materials, Color::srgb(0.018, 0.02, 0.024), 0.25, 0.15),
        red: red.clone(),
        green: green.clone(),
        white: white.clone(),
        style: Style {
            wall: organic(materials, Color::srgb(0.55, 0.53, 0.5), 0.35, 0.32, LinearRgba::BLACK),
            floor: organic(materials, Color::srgb(0.32, 0.31, 0.29), 0.3, 0.5, LinearRgba::BLACK),
            ceiling: organic(materials, Color::srgb(0.2, 0.19, 0.18), 0.35, 0.25, LinearRgba::BLACK),
            trim: organic(materials, Color::srgb(0.38, 0.36, 0.33), 0.4, 0.3, LinearRgba::BLACK),
            tile: 8.0,
        },
        wall_alt: organic(materials, Color::srgb(0.42, 0.4, 0.37), 0.35, 0.3, LinearRgba::BLACK),
        panel: organic(materials, Color::srgb(0.2, 0.19, 0.18), 0.35, 0.25, LinearRgba::BLACK),
        screen: display(materials, LinearRgba::rgb(0.15, 0.9, 0.8), false),
        screen2: display(materials, LinearRgba::rgb(1.2, 3.0, 2.8), true),
        fabric: organic(materials, Color::srgb(0.42, 0.44, 0.38), 0.0, 0.55, LinearRgba::BLACK),
        strip: glow(materials, LinearRgba::rgb(0.08, 0.5, 0.45)),
        floor_glow: glow(materials, LinearRgba::rgb(0.05, 0.4, 0.36)),
        reactor: glow(materials, LinearRgba::rgb(0.3, 2.0, 1.8)),
        plant: plant.clone(),
        soil: soil.clone(),
        leaves: leaf(materials, [(0.1, 0.18, 0.15), (0.2, 0.3, 0.25), (0.35, 0.45, 0.38)], 0.0),
        bark: plain(materials, Color::srgb(0.2, 0.2, 0.18), 0.0, 1.0),
        water: glass(materials, Color::srgba(0.1, 0.3, 0.3, 0.5), LinearRgba::rgb(0.02, 0.15, 0.14)),
        glass: glass(materials, Color::srgba(0.4, 0.6, 0.55, 0.2), LinearRgba::rgb(0.0, 0.08, 0.07)),
        hull_glass: hull_glass(materials, Color::srgba(0.06, 0.14, 0.13, 0.3)),
        outer_pane: outer_pane(materials, Color::srgba(0.06, 0.14, 0.13, 0.3)),
        bore: materials.add(StandardMaterial { base_color: Color::srgb(0.012, 0.012, 0.014), perceptual_roughness: 1.0, reflectance: 0.0, ..default() }),
        flesh: organic(materials, Color::srgb(0.42, 0.44, 0.38), 0.0, 0.55, LinearRgba::BLACK),
        bone: organic(materials, Color::srgb(0.7, 0.66, 0.56), 0.1, 0.3, LinearRgba::BLACK),
        hazard: organic(materials, Color::srgb(0.38, 0.36, 0.33), 0.4, 0.3, LinearRgba::BLACK),
        light: Color::srgb(0.4, 0.9, 0.85),
        lumens: 25_000.0,
        doors: Doors::Arch,
        ceiling: 9.0,
        corridor: 3.0,
    };
    let ops_image = images.add(Image::new_target_texture(super::plan::OPS_TILE.x * 3, super::plan::OPS_TILE.y * 2, bevy::render::render_resource::TextureFormat::Rgba8Unorm, Some(bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb)));
    let feed_image = images.add(Image::new_target_texture(2048, 512, bevy::render::render_resource::TextureFormat::Rgba8Unorm, Some(bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb)));
    // The Silent: the green sphere's makers. Outside, near-black green,
    // glossy, banded; seams of green light. Inside, dim green rooms ribbed
    // like the inside of a shell.
    let s_hull = plated(materials, Plating::Smooth, Color::srgb(0.05, 0.11, 0.07), 0.8, 0.22, 0.6);
    let s_band = plated(materials, Plating::Smooth, Color::srgb(0.03, 0.06, 0.04), 0.9, 0.35, 0.3);
    let s_wall = organic(materials, Color::srgb(0.08, 0.16, 0.1), 0.5, 0.25, LinearRgba::rgb(0.0, 0.04, 0.01));
    let s_floor = organic(materials, Color::srgb(0.05, 0.09, 0.06), 0.5, 0.4, LinearRgba::BLACK);
    let s_rib = organic(materials, Color::srgb(0.1, 0.25, 0.14), 0.5, 0.2, LinearRgba::rgb(0.05, 0.6, 0.15));
    let silent = Kit {
        race: Race::Silent,
        hull: s_hull.clone(),
        hull_dark: s_band.clone(),
        accent: s_band.clone(),
        metal: plain(materials, Color::srgb(0.04, 0.07, 0.05), 0.9, 0.3),
        glow: glow(materials, LinearRgba::rgb(1.0, 12.0, 2.0)),
        window: glow(materials, LinearRgba::rgb(0.3, 3.5, 0.7)),
        pane: pane(materials, LinearRgba::rgb(0.2, 1.6, 0.4)),
        pane_dark: pane_dark.clone(),
        shutter: s_band.clone(),
        red: red.clone(),
        green: green.clone(),
        white: white.clone(),
        style: Style { wall: s_wall.clone(), floor: s_floor.clone(), ceiling: s_wall.clone(), trim: s_rib.clone(), tile: 6.0 },
        wall_alt: s_wall.clone(),
        panel: s_floor.clone(),
        screen: display(materials, LinearRgba::rgb(0.3, 5.0, 1.0), false),
        screen2: display(materials, LinearRgba::rgb(1.5, 6.0, 2.0), true),
        fabric: organic(materials, Color::srgb(0.1, 0.18, 0.12), 0.0, 0.6, LinearRgba::BLACK),
        strip: glow(materials, LinearRgba::rgb(0.3, 4.0, 0.8)),
        floor_glow: glow(materials, LinearRgba::rgb(0.2, 2.6, 0.6)),
        reactor: glow(materials, LinearRgba::rgb(1.0, 14.0, 3.0)),
        plant: plant.clone(),
        soil: soil.clone(),
        leaves: leaf(materials, [(0.06, 0.15, 0.12), (0.12, 0.28, 0.22), (0.25, 0.5, 0.4)], 0.1),
        bark: plain(materials, Color::srgb(0.1, 0.1, 0.1), 0.0, 0.7),
        water: glass(materials, Color::srgba(0.3, 0.9, 0.45, 0.3), LinearRgba::rgb(0.1, 0.9, 0.25)),
        glass: glass(materials, Color::srgba(0.3, 0.9, 0.45, 0.25), LinearRgba::rgb(0.1, 0.9, 0.25)),
        hull_glass: hull_glass(materials, Color::srgba(0.04, 0.16, 0.07, 0.3)),
        outer_pane: outer_pane(materials, Color::srgba(0.04, 0.16, 0.07, 0.3)),
        bore: materials.add(StandardMaterial { base_color: Color::srgb(0.012, 0.012, 0.014), perceptual_roughness: 1.0, reflectance: 0.0, ..default() }),
        flesh: plain(materials, Color::srgb(0.4, 0.45, 0.38), 0.0, 0.6),
        bone: organic(materials, Color::srgb(0.6, 0.66, 0.58), 0.1, 0.3, LinearRgba::BLACK),
        hazard: s_rib.clone(),
        light: Color::srgb(0.45, 1.0, 0.55),
        lumens: 30_000.0,
        doors: Doors::Arch,
        ceiling: 3.0,
        corridor: 1.0,
    };
    FleetAssets {
        desk: scene("models/corridor/models/Console_Desk.glb"),
        locker: scene("models/corridor/models/Locker_Single.glb"),
        crate_small: scene("models/corridor/models/Crate_Small.glb"),
        chair: scene("models/props/chair/Prop_Chair.gltf"),
        shelves: ess("Prop_Shelves_WideTall"),
        shelves_short: ess("Prop_Shelves_WideShort"),
        barrel: ess("Prop_Barrel1"),
        medkit: ess("Prop_HealthPack"),
        ammo: ess("Prop_Ammo_Closed"),
        crate_big: ess("Prop_Crate_Large"),
        crate_tarp: ess("Prop_Crate_Tarp_Large"),
        computer: sci("Props_Computer"),
        computer_small: sci("Props_ComputerSmall"),
        container: sci("Props_ContainerFull"),
        pod: sci("Props_Pod"),
        capsule: sci("Props_Capsule"),
        teleporter: sci("Props_Teleporter_1"),
        pipes: sci("Pipes"),
        column: sci("Column_1"),
        rifle: scene("models/weapons/essentials/Gun_Rifle.gltf"),
        fighter: scene("models/fighterjet/fighterjet.glb"),
        turret: scene("models/props/turret.glb"),
        dish: scene("models/props/radio_dish.glb"),
        specimens: ["models/aliens/Alien_Oculichrysalis.gltf", "models/aliens/Alien_Cyclop.gltf", "models/aliens/Alien_Scolitex.gltf"].map(|f| scene(f)),
        feed_image: feed_image.clone(),
        ops_image: ops_image.clone(),
        ops: materials.add(StandardMaterial { base_color: Color::WHITE, base_color_texture: Some(ops_image), unlit: true, ..default() }),
        feed: materials.add(StandardMaterial { base_color: Color::WHITE, base_color_texture: Some(feed_image.clone()), unlit: true, ..default() }),
        beams: [Color::srgb(1.0, 0.92, 0.78), Color::srgb(0.55, 1.0, 0.95), Color::srgb(0.6, 1.0, 0.65)].map(|c| {
            // (Additive: the colour is the brightness; black adds nothing.)
            [0.02f32, 0.01, 0.0045, 0.0015].map(|a| {
                let l = c.to_linear() * a;
                materials.add(StandardMaterial { base_color: Color::LinearRgba(l.with_alpha(1.0)), alpha_mode: AlphaMode::Add, unlit: true, double_sided: true, cull_mode: None, fog_enabled: false, ..default() })
            })
        }),
        kits: vec![human, tessari, vorr, ixil, oruun, ancient, silent],
        signs: materials.add(StandardMaterial { base_color: Color::srgb(0.9, 0.9, 0.9), base_color_texture: Some(images.add(super::signs::atlas())), unlit: true, ..default() }),
    }
}
