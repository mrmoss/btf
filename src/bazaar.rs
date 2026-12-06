//! The station's bazaar: a long, warm, crowded market hall off the concourse.
//! Stalls under coloured awnings, vendors of half a dozen species, a crowd
//! drifting between them, and four traders you can deal with (F).
//!
//! Species (all original):
//! - **Tessari**: tall, slender, blue-grey, a swept-back crest; robed.
//! - **Vorr**: broad and heavy, ochre hide, brow plates and tusks.
//! - **Ixil**: chitinous insectoids with compound eyes, mandibles, antennae.
//! - **Humans**: dock workers and spacers in coveralls.
//! - **Bloom**: a floating, glowing, tendrilled thing in a pressure veil.

use bevy::{light::NotShadowCaster, prelude::*};

use crate::{
    gear::{Gear, Scannable},
    humanoid::{self, Hair, Joint, Look, Physique, SpaceKit},
    meshes::{profile, spline, tube},
    planet::scene,
    player::{Controls, Mode, Player, PlayerSet},
    ship::{Builder, Deck, Mats, Style},
    station::StationDeck,
    textures::hash3,
};

pub struct BazaarPlugin;

impl Plugin for BazaarPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ShopUi>()
            .add_systems(Startup, spawn_bazaar.after(crate::station::spawn_station))
            .add_systems(Update, (wander, animate_npcs, animate_striders, trade, shop_panel).chain().after(PlayerSet))
            .add_systems(PostUpdate, people_collide.before(bevy::transform::TransformSystems::Propagate));
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ShopKind {
    Arms,
    Medic,
    Outfitter,
    Curios,
}

impl ShopKind {
    fn name(self) -> &'static str {
        match self {
            ShopKind::Arms => "VORR ARMS EXCHANGE",
            ShopKind::Medic => "TESSARI MEDICAL",
            ShopKind::Outfitter => "IXIL OUTFITTERS",
            ShopKind::Curios => "THE CURIO DEN",
        }
    }
}

/// A trader you can deal with, standing behind a counter.
#[derive(Component)]
pub struct Shop {
    pub kind: ShopKind,
    /// Where you stand to trade (deck-local).
    pub front: Vec2,
}

/// Which shop's panel is open.
#[derive(Resource, Default)]
pub struct ShopUi {
    pub open: Option<ShopKind>,
    pub near: Option<ShopKind>,
    pub message: String,
}

#[derive(Component)]
struct ShopText;

/// A walking member of the crowd.
#[derive(Component)]
pub(crate) struct Npc {
    at: usize,
    next: usize,
    pub(crate) wait: f32,
    pub(crate) speed: f32,
    phase: f32,
    floats: bool,
}

/// Body root of an NPC, for animation.
#[derive(Component)]
pub(crate) struct NpcBody {
    pub(crate) owner: Entity,
}

/// Aisle graph through the concourse, bazaar and main corridor (deck-local).
pub(crate) const NODES: [Vec2; 13] = [
    Vec2::new(-23.0, 246.0),
    Vec2::new(-17.0, 236.0),
    Vec2::new(-17.0, 226.0),
    Vec2::new(-17.0, 190.0),
    Vec2::new(-17.0, 160.0),
    Vec2::new(-28.0, 257.0),
    Vec2::new(-35.0, 257.0),
    Vec2::new(-42.5, 257.0),
    Vec2::new(-42.5, 230.0),
    Vec2::new(-42.5, 200.0),
    Vec2::new(-42.5, 187.0),
    Vec2::new(-35.0, 200.0),
    Vec2::new(-35.0, 230.0),
];
pub(crate) const EDGES: [(usize, usize); 15] = [(0, 1), (0, 5), (1, 2), (2, 3), (3, 4), (5, 6), (6, 7), (6, 12), (7, 8), (8, 9), (9, 10), (8, 12), (12, 11), (11, 9), (10, 11)];

pub(crate) fn neighbours(n: usize) -> Vec<usize> {
    EDGES.iter().filter_map(|&(a, b)| if a == n { Some(b) } else if b == n { Some(a) } else { None }).collect()
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Species {
    Guard,
    /// One of this universe's never-catalogued species (its seed).
    Random(u32),
    Tessari,
    Vorr,
    Ixil,
    Human,
    Bloom,
    /// Six-legged, four-armed, nothing like a person: a long carapace with an
    /// upright torso at the front.
    Strider,
    /// The Wheelborn.
    Oruun,
    /// The Silent, makers of the green sphere: tall, gaunt, a smooth mask
    /// of a face.
    Silent,
}

struct Palette {
    mats: Vec<Handle<StandardMaterial>>,
}

impl Palette {
    fn get(&self, i: usize) -> Handle<StandardMaterial> {
        self.mats[i % self.mats.len()].clone()
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn spawn_person(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    deck: Entity,
    species: Species,
    at: Vec3,
    yaw: f32,
    seed: i32,
) -> Entity {
    let h = |k: i32| hash3(seed, k, 5, 99);
    let mut mat = |c: Color, rough: f32, metal: f32| materials.add(StandardMaterial { base_color: c, perceptual_roughness: rough, metallic: metal, ..default() });
    let root = commands
        .spawn((Transform::from_translation(at).with_rotation(Quat::from_rotation_y(yaw)), Visibility::default(), ChildOf(deck)))
        .id();
    let random_name;
    let (name, blurb) = match species {
        Species::Random(seed) => {
            random_name = crate::alien::species_name(seed);
            (random_name.as_str(), "Not in any database you have. Seems friendly enough. Seems.")
        }
        Species::Tessari => ("TESSARI", "Tall, long-lived traders and physicians. Their crest colour signals family, not mood. Probably."),
        Species::Vorr => ("VORR", "Heavy-worlders. Loud, honest, and very hard to cheat. Their tusks are filed for formal occasions."),
        Species::Ixil => ("IXIL", "Hive-born but working solo. Exquisite tailors and hagglers. The clicking is laughter."),
        Species::Human => ("HUMAN", "Dock worker on shift. Looks like they haven't slept in two days."),
        Species::Guard => ("STATION SECURITY", "Armoured, armed and paid to keep the peace. Leave them be and they'll leave you be."),
        Species::Bloom => ("BLOOM", "A floating colony organism in a pressure veil. Communicates in light. Nobody is sure what it buys."),
        Species::Strider => ("STRIDER", "Six legs, four hands, eyes on stalks. Patient, precise, and very good with machinery."),
        Species::Oruun => ("ORUUN", "The Wheelborn. Slow to speak, slower to decide, and they never forget a debt. They count time in turns of the wheel."),
        Species::Silent => ("SILENT", "Tall and still, with a face like a mask and slits of green light for eyes. It watches you. It has no mouth to speak with, and it doesn't seem to need one."),
    };
    commands.entity(root).insert(Scannable::new(name, blurb, 1.2));
    if species == Species::Bloom {
        // Glowing bell and drifting tendrils, hovering at head height.
        let body = commands.spawn((NpcBody { owner: root }, Transform::from_xyz(0.0, 1.7, 0.0), Visibility::default(), ChildOf(root))).id();
        let glow = materials.add(StandardMaterial {
            base_color: Color::srgba(0.4, 0.8, 1.0, 0.5),
            emissive: LinearRgba::rgb(0.6, 1.8, 2.4),
            alpha_mode: AlphaMode::Blend,
            ..default()
        });
        let veil = materials.add(StandardMaterial { base_color: Color::srgba(0.9, 0.95, 1.0, 0.15), alpha_mode: AlphaMode::Blend, perceptual_roughness: 0.05, ..default() });
        commands.spawn((Mesh3d(meshes.add(Sphere::new(0.45).mesh().uv(20, 12))), MeshMaterial3d(glow.clone()), Transform::default().with_scale(Vec3::new(1.0, 0.7, 1.0)), NotShadowCaster, ChildOf(body)));
        commands.spawn((Mesh3d(meshes.add(Sphere::new(0.7).mesh().uv(20, 12))), MeshMaterial3d(veil), Transform::from_xyz(0.0, -0.3, 0.0).with_scale(Vec3::new(1.0, 1.4, 1.0)), NotShadowCaster, ChildOf(body)));
        for k in 0..7 {
            let a = k as f32 / 7.0 * 6.28;
            let p = spline(&[Vec3::new(a.cos() * 0.25, -0.15, a.sin() * 0.25), Vec3::new(a.cos() * 0.35, -0.8, a.sin() * 0.35), Vec3::new(a.cos() * 0.2, -1.4, a.sin() * 0.2)], 4);
            commands.spawn((Mesh3d(meshes.add(tube(&p, &profile(&[Vec2::splat(0.04), Vec2::splat(0.02), Vec2::splat(0.005)], p.len()), 6))), MeshMaterial3d(glow.clone()), Transform::default(), NotShadowCaster, ChildOf(body)));
        }
        commands.spawn((PointLight { color: Color::srgb(0.5, 0.9, 1.0), intensity: 3_000.0, range: 5.0, ..default() }, Transform::default(), ChildOf(body)));
        return root;
    }
    if species == Species::Strider {
        // About as tall as a person.
        commands.entity(root).insert(Transform::from_translation(at).with_rotation(Quat::from_rotation_y(yaw)).with_scale(Vec3::splat(0.72)));
        spawn_strider(commands, meshes, materials, root, seed);
        return root;
    }
    let cloth = [
        Color::srgb(0.45, 0.12, 0.12),
        Color::srgb(0.12, 0.3, 0.35),
        Color::srgb(0.4, 0.32, 0.12),
        Color::srgb(0.25, 0.18, 0.35),
        Color::srgb(0.18, 0.28, 0.16),
    ][(h(0) * 5.0) as usize % 5];
    let (skin, suit, physique, hair) = match species {
        Species::Tessari => (
            Color::srgb(0.48, 0.58, 0.66),
            cloth,
            Physique { shoulder: 0.88, chest: 0.9, waist: 0.82, hip: 0.95, limb: 0.82, neck: 0.85, jaw: 0.85, bust: 0.0, height: 1.05, hair: Hair::Cropped },
            None,
        ),
        Species::Vorr => (
            Color::srgb(0.55, 0.36, 0.2),
            Color::srgb(0.22, 0.16, 0.12),
            Physique { shoulder: 1.35, chest: 1.3, waist: 1.25, hip: 1.1, limb: 1.35, neck: 1.5, jaw: 1.3, bust: 0.0, height: 1.02, hair: Hair::Cropped },
            None,
        ),
        Species::Ixil => (
            Color::srgb(0.12, 0.2, 0.14),
            cloth,
            Physique { shoulder: 0.95, chest: 0.85, waist: 0.6, hip: 0.85, limb: 0.7, neck: 0.7, jaw: 0.8, bust: 0.0, height: 0.98, hair: Hair::Cropped },
            None,
        ),
        _ => {
            let mut p = if (h(1) * 3.0) as i32 == 1 { Physique::female() } else { Physique::male() };
            // Everyone a different height.
            // Everyone a different height: short to very tall.
            p.height *= 0.86 + h(9) * 0.3;
            let suit = if species == Species::Guard { Color::srgb(0.1, 0.13, 0.2) } else { Color::srgb(0.22, 0.26, 0.28) };
            (Color::srgb(0.45 + h(2) * 0.3, 0.32 + h(2) * 0.22, 0.25 + h(2) * 0.18), suit, p, Some(Color::srgb(0.1 + h(3) * 0.3, 0.07 + h(3) * 0.15, 0.05)))
        }
    };
    let skin_m = mat(skin, if species == Species::Ixil { 0.15 } else { 0.55 }, if species == Species::Ixil { 0.4 } else { 0.0 });
    let look = Look {
        skin: skin_m.clone(),
        suit: mat(suit, 0.8, 0.0),
        trim: mat(Color::srgb(0.12, 0.1, 0.09), 0.7, 0.0),
        boots: mat(Color::srgb(0.1, 0.09, 0.08), 0.6, 0.0),
        hair: hair.map(|c| mat(c, 0.85, 0.0)),
        eyes: mat(Color::srgb(0.03, 0.03, 0.03), 0.2, 0.0),
        build: 1.0,
        giant: !matches!(species, Species::Human | Species::Guard),
        ribbed: species == Species::Ixil,
        spacesuit: matches!(species, Species::Human | Species::Guard).then(|| SpaceKit {
            shell: mat(if species == Species::Guard { Color::srgb(0.12, 0.14, 0.18) } else { Color::srgb(0.85, 0.4, 0.1) }, 0.45, 0.0),
            visor: mat(Color::srgb(0.03, 0.04, 0.05), 0.06, 0.6),
            gear: mat(Color::srgb(0.95, 0.5, 0.1), 0.5, 0.0),
            metal: mat(Color::srgb(0.45, 0.45, 0.44), 0.35, 0.8),
            gloves: mat(Color::srgb(0.36, 0.28, 0.19), 0.8, 0.0),
            lamp: mat(Color::srgb(0.9, 0.9, 0.8), 0.3, 0.0),
        }),
        physique,
    };
    let parts = humanoid::spawn_parts(commands, meshes, root, &look, Transform::default(), &Vec::new());
    let rigged = !matches!(species, Species::Bloom | Species::Strider);
    if rigged {
        // A real body: a worker's or spacer's clothes, or a guard's uniform.
        // Aliens are the same body, morphed: proportions, skin, head features.
        use crate::rig::{HairStyle, Kit, Outfit, Sex};
        let female = (h(1) * 3.0) as i32 == 1;
        let sex = if female { Sex::Female } else { Sex::Male };
        let kit = match species {
            Species::Guard => Kit::Guard,
            _ if h(5) < 0.5 => Kit::Worker,
            _ => Kit::Spacer,
        };
        let pick = (h(6) * 3.0) as usize % 3;
        let mut hair = if female { vec![[HairStyle::Long, HairStyle::Buns, HairStyle::BuzzedFemale][pick]] } else { vec![[HairStyle::Buzzed, HairStyle::Parted, HairStyle::Buzzed][pick]] };
        if !female && h(7) < 0.4 {
            hair.push(HairStyle::Beard);
        }
        let morph = match species {
            Species::Tessari => Some(crate::alien::Morph::tessari((h(8) * 9.0) as u32)),
            Species::Vorr => Some(crate::alien::Morph::vorr((h(8) * 9.0) as u32)),
            Species::Ixil => Some(crate::alien::Morph::ixil((h(8) * 9.0) as u32)),
            Species::Random(seed) => Some(crate::alien::Morph::random(seed)),
            Species::Oruun => Some(crate::alien::Morph::oruun((h(8) * 9.0) as u32)),
            Species::Silent => Some(crate::alien::Morph::silent((h(8) * 9.0) as u32)),
            _ => None,
        };
        let alien = morph.is_some();
        // Humans: their own build, skin tone and clothing colour.
        let morph = morph.or_else(|| Some(crate::alien::Morph::human((h(10) * 1e6) as u32, species == Species::Guard)));
        let mut outfit = Outfit::for_look(sex, kit, if alien { Vec::new() } else { hair }, &look);
        outfit.hair_color = Color::srgb(0.05 + h(3) * 0.35, 0.04 + h(3) * 0.2, 0.03 + h(3) * 0.08);
        if alien {
            // The block body's trim (ribs, plates) goes too.
            outfit.hide.push(look.trim.clone());
        }
        outfit.morph = morph;
        commands.entity(parts.root).insert(outfit);
    }
    commands.entity(parts.root).insert(NpcBody { owner: root });
    let mut put = |commands: &mut Commands, parent: Entity, m: Mesh, mat: &Handle<StandardMaterial>, t: Transform| {
        commands.spawn((Mesh3d(meshes.add(m)), MeshMaterial3d(mat.clone()), t, ChildOf(parent)));
    };
    let bone = mat(Color::srgb(0.85, 0.8, 0.68), 0.35, 0.0);
    // Everyone can be hurt.
    let (hp, chest, head) = match species {
        Species::Guard => (90.0, 1.2, 1.7),
        Species::Bloom => (20.0, 1.7, 1.7),
        Species::Tessari => (40.0, 1.35, 1.95),
        _ => (40.0, 1.2, 1.7),
    };
    commands.entity(root).insert((crate::combat::Health::new(hp), crate::projectile::Bleeds));
    if species != Species::Guard {
        commands.entity(root).insert(Civilian);
    }
    commands.spawn((crate::combat::HitSphere { radius: 0.36, owner: root }, Transform::from_xyz(0.0, chest, 0.0), Visibility::default(), ChildOf(root)));
    commands.spawn((crate::combat::HitSphere { radius: 0.2, owner: root }, Transform::from_xyz(0.0, head, 0.0), Visibility::default(), ChildOf(root)));
    commands.spawn((crate::combat::HitSphere { radius: 0.25, owner: root }, Transform::from_xyz(0.0, 0.6, 0.0), Visibility::default(), ChildOf(root)));
    match species {
        Species::Guard => {
            // Plate carrier and a rifle held across the chest.
            let plate = mat(Color::srgb(0.16, 0.18, 0.2), 0.5, 0.4);
            let gun = mat(Color::srgb(0.06, 0.06, 0.07), 0.4, 0.6);
            put(commands, parts.spine, Cuboid::new(0.42, 0.42, 0.3).into(), &plate, Transform::from_xyz(0.0, 0.32, 0.0));
            put(commands, parts.spine, Cuboid::new(0.1, 0.06, 0.12).into(), &look.trim, Transform::from_xyz(0.12, 0.42, -0.16));
            put(commands, parts.spine, Cuboid::new(0.07, 0.12, 0.8).into(), &gun, Transform::from_xyz(0.1, 0.25, -0.38).with_rotation(Quat::from_rotation_y(0.4)));
        }
        Species::Tessari if !rigged => {
            // Swept-back crest and a floor-length robe.
            let crest_col = mat([Color::srgb(0.8, 0.5, 0.2), Color::srgb(0.3, 0.6, 0.8), Color::srgb(0.7, 0.2, 0.4)][(h(4) * 3.0) as usize % 3], 0.4, 0.0);
            let c = spline(&[Vec3::new(0.0, 0.26, -0.02), Vec3::new(0.0, 0.34, 0.12), Vec3::new(0.0, 0.3, 0.32)], 4);
            put(commands, parts.neck, tube(&c, &profile(&[Vec2::new(0.03, 0.08), Vec2::new(0.025, 0.07), Vec2::new(0.005, 0.01)], c.len()), 8), &crest_col, Transform::default());
            put(commands, parts.pelvis, ConicalFrustum { radius_top: 0.2, radius_bottom: 0.38, height: 0.95 }.into(), &look.suit, Transform::from_xyz(0.0, -0.5, 0.0));
        }
        Species::Vorr if !rigged => {
            put(commands, parts.neck, Cuboid::new(0.2, 0.05, 0.06).into(), &bone, Transform::from_xyz(0.0, 0.2, -0.085));
            for s in [-1.0f32, 1.0] {
                put(commands, parts.neck, Cone { radius: 0.02, height: 0.09 }.into(), &bone, Transform::from_xyz(s * 0.045, 0.06, -0.075));
            }
            put(commands, parts.spine, Cuboid::new(0.5, 0.12, 0.3).into(), &look.trim, Transform::from_xyz(0.0, 0.44, 0.0));
        }
        Species::Ixil if !rigged => {
            let eye = mat(Color::srgb(0.05, 0.02, 0.08), 0.05, 0.7);
            for s in [-1.0f32, 1.0] {
                put(commands, parts.neck, Sphere::new(0.055).into(), &eye, Transform::from_xyz(s * 0.06, 0.19, -0.07).with_scale(Vec3::new(1.0, 1.3, 1.0)));
                let m = spline(&[Vec3::new(s * 0.04, 0.08, -0.08), Vec3::new(s * 0.06, 0.03, -0.13), Vec3::new(s * 0.015, 0.02, -0.16)], 3);
                put(commands, parts.neck, tube(&m, &profile(&[Vec2::splat(0.015), Vec2::splat(0.006)], m.len()), 6), &bone, Transform::default());
                let a = spline(&[Vec3::new(s * 0.03, 0.28, -0.04), Vec3::new(s * 0.1, 0.42, 0.0), Vec3::new(s * 0.16, 0.48, 0.08)], 3);
                put(commands, parts.neck, tube(&a, &profile(&[Vec2::splat(0.008), Vec2::splat(0.003)], a.len()), 5), &skin_m, Transform::default());
            }
        }
        _ => {}
    }
    root
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn spawn_bazaar(
    mut commands: Commands,
    assets: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mats: Res<Mats>,
    seed: Res<crate::alien::UniverseSeed>,
    mut station_deck: Single<(Entity, &mut Deck), With<StationDeck>>,
) {
    let (deck_e, ref mut station) = *station_deck;
    let m = mats.clone();
    let awnings = Palette {
        mats: [Color::srgb(0.7, 0.2, 0.12), Color::srgb(0.15, 0.45, 0.5), Color::srgb(0.75, 0.55, 0.15), Color::srgb(0.4, 0.2, 0.5), Color::srgb(0.2, 0.45, 0.2)]
            .into_iter()
            .map(|c| materials.add(StandardMaterial { base_color: c, perceptual_roughness: 0.9, double_sided: true, cull_mode: None, ..default() }))
            .collect(),
    };
    let signs = Palette {
        mats: [LinearRgba::rgb(4.0, 1.4, 0.3), LinearRgba::rgb(0.3, 2.5, 3.0), LinearRgba::rgb(3.0, 0.4, 1.6), LinearRgba::rgb(1.0, 3.0, 0.6)]
            .into_iter()
            .map(|c| materials.add(StandardMaterial { base_color: Color::BLACK, emissive: c, ..default() }))
            .collect(),
    };
    // Stall counters: brushed metal.
    let wood = m.door_metal.clone();

    let mut b = Builder { c: &mut commands, meshes: &mut meshes, parent: deck_e, deck: Deck::default(), height: 7.0, style: Style::from(&m) };
    b.room(-49.0, -32.0, 182.0, 270.0, &m);
    b.wall_x(182.0, -49.0, -32.0, &[], &m);
    b.wall_x(270.0, -49.0, -32.0, &[], &m);
    b.wall_z(-49.0, 182.0, 270.0, &[], &m);
    b.wall_z(-32.0, 182.0, 232.0, &[], &m);
    b.wall_z(-32.0, 260.0, 270.0, &[], &m);
    // Warm market lighting and strings of lamps down the aisles.
    for z in (188..268).step_by(10) {
        for x in [-44.0, -37.0] {
            b.point_light(Vec3::new(x, 5.8, z as f32), Color::srgb(1.0, 0.72, 0.45), 400_000.0, 16.0, false);
        }
    }
    let lamp = scene(&assets, "caged_hanging_light");
    for z in (186..268).step_by(8) {
        for x in [-42.5, -35.0] {
            b.spawn((SceneRoot(lamp.clone()), Transform::from_xyz(x, 6.4, z as f32).with_scale(Vec3::splat(1.5))));
            b.boxed(Vec3::new(x - 0.02, 6.7, z as f32 - 0.02), Vec3::new(x + 0.02, 7.0, z as f32 + 0.02), &m.trim, 1.0);
        }
    }
    let wares = ["brass_pot_01", "brass_vase_03", "Barrel_01", "barrel_03", "ammo_box", "cardboard_box_01", "Television_01", "CashRegister_01", "potted_plant_04"];
    let ware_scenes: Vec<Handle<Scene>> = wares.iter().map(|w| scene(&assets, w)).collect();
    let coffee = scene(&assets, "CoffeeCart_01");

    // Stalls: (counter centre, facing +X = into the aisle?, shop, vendor species)
    let mut stalls: Vec<(Vec3, f32, Option<ShopKind>, Species)> = Vec::new();
    for (i, z) in [189.0, 201.0, 213.0, 225.0, 237.0, 249.0, 261.0].into_iter().enumerate() {
        let shop = match i {
            1 => Some(ShopKind::Arms),
            3 => Some(ShopKind::Medic),
            5 => Some(ShopKind::Outfitter),
            _ => None,
        };
        let sp = [Species::Vorr, Species::Vorr, Species::Human, Species::Tessari, Species::Bloom, Species::Strider, Species::Human][i];
        stalls.push((Vec3::new(-45.6, 0.0, z), 1.0, shop, sp));
    }
    for (i, z) in [195.0, 215.0, 240.0].into_iter().enumerate() {
        let shop = if i == 1 { Some(ShopKind::Curios) } else { None };
        stalls.push((Vec3::new(-38.6, 0.0, z), -1.0, shop, [Species::Strider, Species::Tessari, Species::Vorr][i]));
    }
    let mut vendors = Vec::new();
    for (k, (c, face, shop, sp)) in stalls.iter().enumerate() {
        let (c, face) = (*c, *face);
        // Counter along z, facing the aisle; the vendor stands behind it.
        b.solid(c + Vec3::new(-0.5, 0.0, -1.6), c + Vec3::new(0.5, 1.05, 1.6), &wood, 1.0);
        b.boxed(c + Vec3::new(-0.55, 1.05, -1.65), c + Vec3::new(0.55, 1.1, 1.65), &m.trim, 1.0);
        let back = c - Vec3::X * face * 1.8;
        b.collide(back + Vec3::new(-1.2, 0.0, -1.8), back + Vec3::new(1.2, 2.0, 1.8));
        // Awning: a sloped cloth on two poles.
        for dz in [-1.7f32, 1.7] {
            b.boxed(c + Vec3::new(-face * 0.6 - 0.05, 0.0, dz - 0.05), c + Vec3::new(-face * 0.6 + 0.05, 2.9, dz + 0.05), &m.trim, 1.0);
        }
        b.mesh(
            Cuboid::new(3.2, 0.04, 3.8),
            &awnings.get(k),
            Transform::from_translation(c + Vec3::new(-face * 1.2, 2.9, 0.0)).with_rotation(Quat::from_rotation_z(face * 0.3)),
        );
        // Sign.
        let e = b.mesh(Cuboid::new(0.05, 0.5, 2.6), &signs.get(k), Transform::from_translation(c + Vec3::new(face * 0.1 - face * 0.6, 3.25, 0.0)));
        b.c.entity(e).insert(NotShadowCaster);
        // Goods on the counter.
        for j in 0..3 {
            let w = &ware_scenes[(k * 3 + j) % ware_scenes.len()];
            let dz = -1.0 + j as f32;
            let scale = if (k * 3 + j) % ware_scenes.len() < 2 { 2.5 } else { 0.9 };
            b.spawn((SceneRoot(w.clone()), Transform::from_translation(c + Vec3::new(0.0, 1.1, dz)).with_rotation(Quat::from_rotation_y(k as f32 + j as f32)).with_scale(Vec3::splat(scale))));
        }
        vendors.push((back + Vec3::X * face * 0.6, if face > 0.0 { -std::f32::consts::FRAC_PI_2 } else { std::f32::consts::FRAC_PI_2 }, *shop, *sp, c + Vec3::X * face * 1.4));
    }
    // A food cart by the door.
    b.spawn((SceneRoot(coffee), Transform::from_xyz(-36.0, 0.0, 264.0).with_rotation(Quat::from_rotation_y(2.4)).with_scale(Vec3::splat(1.2))));
    b.collide(Vec3::new(-37.5, 0.0, 262.5), Vec3::new(-34.5, 1.5, 265.5));

    // Merge into the station's deck.
    let built = std::mem::take(&mut b.deck);
    station.boxes.extend(built.boxes);
    station.tops.extend(built.tops);
    station.circles.extend(built.circles);
    station.floors.extend(built.floors);
    station.ceilings.extend(built.ceilings);

    // Vendors.
    for (k, (at, yaw, shop, sp, front)) in vendors.into_iter().enumerate() {
        let v = spawn_person(&mut commands, &mut meshes, &mut materials, deck_e, sp, at, yaw, 500 + k as i32);
        if let Some(kind) = shop {
            commands.entity(v).insert((Shop { kind, front: front.xz() }, Scannable::new(kind.name(), "Open for business. Press F at the counter to trade.", 1.5)));
        }
    }
    // The crowd.
    // Two species unique to this universe walk among the regulars.
    let (r1, r2) = (Species::Random(seed.0.wrapping_mul(2654435761)), Species::Random(seed.0.wrapping_mul(40503).wrapping_add(17)));
    let kinds = [Species::Human, Species::Tessari, Species::Vorr, Species::Strider, Species::Human, r1, Species::Human, Species::Bloom, Species::Tessari, r2, Species::Strider, Species::Vorr, Species::Vorr, Species::Human, r1, r2];
    for k in 0..20 {
        let sp = kinds[k % kinds.len()];
        let n = (hash3(k as i32, 1, 1, 7) * NODES.len() as f32) as usize % NODES.len();
        let p = NODES[n];
        let e = spawn_person(&mut commands, &mut meshes, &mut materials, deck_e, sp, Vec3::new(p.x, 0.0, p.y), 0.0, k as i32);
        let nb = neighbours(n);
        commands.entity(e).insert(Npc {
            at: n,
            next: nb[k % nb.len()],
            wait: hash3(k as i32, 2, 1, 7) * 4.0,
            speed: 1.1 + hash3(k as i32, 3, 1, 7) * 0.6,
            phase: 0.0,
            floats: sp == Species::Bloom,
        });
    }

    // Shop panel UI.
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                top: percent(25),
                left: percent(30),
                width: px(520),
                padding: UiRect::all(px(14)),
                border: UiRect::all(px(2)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.03, 0.02, 0.0, 0.88)),
            BorderColor::all(Color::srgb(1.0, 0.68, 0.22)),
            Visibility::Hidden,
            ShopText,
        ))
        .with_child((Text::new(""), TextFont { font_size: 15.0, ..default() }, TextColor(Color::srgb(1.0, 0.72, 0.3))));
}

/// Not a guard: harming one makes station security come for you.
#[derive(Component)]
pub(crate) struct Civilian;

fn wander(time: Res<Time>, law: Res<crate::law::Law>, mut npcs: Query<(&mut Npc, &mut Transform, &crate::combat::Health)>) {
    let dt = time.delta_secs();
    let t = time.elapsed_secs();
    for (mut n, mut tf, hp) in &mut npcs {
        if !hp.alive() {
            if n.floats {
                // The Bloom sinks; everyone else plays a death animation.
                crate::law::fall_over(&mut tf, dt, true);
            }
            continue;
        }
        // Panic when there's shooting.
        let panic = if law.station > 0.0 { 2.4 } else { 1.0 };
        if law.station > 0.0 {
            n.wait = 0.0;
        }
        if n.wait > 0.0 {
            n.wait -= dt;
            continue;
        }
        let target = NODES[n.next];
        let here = tf.translation.xz();
        let to = target - here;
        if to.length() < 0.3 {
            let came = n.at;
            n.at = n.next;
            let nb = neighbours(n.at);
            let h = hash3(n.at as i32, (t * 3.0) as i32, tf.translation.x as i32, 9);
            // Prefer not to turn straight back.
            let choices: Vec<usize> = nb.iter().copied().filter(|&x| x != came).collect();
            let pool = if choices.is_empty() { nb } else { choices };
            n.next = pool[(h * pool.len() as f32) as usize % pool.len()];
            if h < 0.3 {
                n.wait = 2.0 + h * 8.0;
            }
            continue;
        }
        let step = to.normalize() * n.speed * panic * dt;
        tf.translation.x += step.x;
        tf.translation.z += step.y;
        tf.rotation = tf.rotation.slerp(Quat::from_rotation_y((-to.x).atan2(-to.y)), (dt * 5.0).min(1.0));
        n.phase += n.speed * dt * 2.4;
        if n.floats {
            tf.translation.y = (t * 1.3 + tf.translation.x).sin() * 0.15;
        }
    }
}

fn animate_npcs(
    time: Res<Time>,
    npcs: Query<&Npc>,
    gaits: Query<&crate::law::Gait>,
    health: Query<&crate::combat::Health>,
    bodies: Query<(Entity, &NpcBody)>,
    children: Query<&Children>,
    mut joints: Query<(&Joint, &mut Transform)>,
) {
    let t = time.elapsed_secs();
    for (body, nb) in &bodies {
        let (phase, amount) = match (npcs.get(nb.owner), gaits.get(nb.owner)) {
            (Ok(n), _) if n.wait <= 0.0 => (n.phase, 1.0),
            (_, Ok(g)) => (g.phase, g.amount),
            _ => (0.0, 0.0),
        };
        let amount = if health.get(nb.owner).is_ok_and(|h| !h.alive()) { 0.0 } else { amount };
        let breathe = (t * 1.4 + nb.owner.index().index() as f32).sin();
        for e in children.iter_descendants(body) {
            if let Ok((j, mut tf)) = joints.get_mut(e) {
                tf.rotation = humanoid::walk_pose(*j, phase, amount, breathe);
            }
        }
    }
}

/// Trading: stand at a counter and press F.
#[allow(clippy::too_many_arguments)]
fn trade(
    keys: Res<ButtonInput<KeyCode>>,
    controls: Res<Controls>,
    mut ui: ResMut<ShopUi>,
    mut gear: ResMut<Gear>,
    mut sfx: ResMut<crate::audio::SfxQueue>,
    mut player: Single<(&Player, &Transform, &ChildOf, &GlobalTransform, &mut crate::combat::Health)>,
    shops: Query<(&Shop, &ChildOf)>,
) {
    let (p, ptf, parent, pgt, ref mut hp) = *player;
    ui.near = None;
    if p.mode != Mode::Walking || controls.scripted {
        ui.open = None;
        return;
    }
    for (s, sp) in &shops {
        if sp.parent() == parent.parent() && s.front.distance(ptf.translation.xz()) < 2.0 {
            ui.near = Some(s.kind);
        }
    }
    if ui.near.is_none() {
        ui.open = None;
        return;
    }
    if keys.just_pressed(KeyCode::KeyF) {
        ui.open = if ui.open.is_some() { None } else { ui.near };
        ui.message.clear();
        return;
    }
    let Some(kind) = ui.open else { return };
    let pressed = [KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3, KeyCode::Digit4].iter().position(|k| keys.just_pressed(*k));
    let Some(choice) = pressed else { return };
    let buy = |cost: u32, ok: bool, gear: &mut Gear| -> bool {
        if !ok {
            return false;
        }
        if gear.credits < cost {
            return false;
        }
        gear.credits -= cost;
        true
    };
    let msg = match (kind, choice) {
        (ShopKind::Arms, 0) => {
            if buy(900, !gear.has_carbine, &mut gear) {
                gear.has_carbine = true;
                "Heavy carbine. Treat her well."
            } else {
                "Not enough credits, or you already have one."
            }
        }
        (ShopKind::Arms, 1) => {
            if gear.has_relic {
                gear.has_relic = false;
                gear.credits += 2000;
                if gear.item == crate::gear::Item::Relic {
                    gear.item = crate::gear::Item::Pistol;
                }
                "The Vorr goes very quiet, then pays you 2000 without haggling."
            } else {
                "You have nothing they want."
            }
        }
        (ShopKind::Medic, 0) => {
            if buy(60, true, &mut gear) {
                gear.medkits += 1;
                "One medkit."
            } else {
                "Not enough credits."
            }
        }
        (ShopKind::Medic, 1) => {
            if buy(500, !gear.trauma, &mut gear) {
                gear.trauma = true;
                hp.max += 25.0;
                hp.hp = hp.max;
                "Trauma implant fitted. You feel sturdier already."
            } else {
                "Not enough credits, or already fitted."
            }
        }
        (ShopKind::Outfitter, 0) => {
            if buy(400, !gear.vest, &mut gear) {
                gear.vest = true;
                hp.max += 50.0;
                hp.hp = hp.max;
                "Armoured vest. It even fits."
            } else {
                "Not enough credits, or you already own one."
            }
        }
        (ShopKind::Outfitter, 1) => {
            if buy(150, !gear.bright_lamp, &mut gear) {
                gear.bright_lamp = true;
                "High-output lamp fitted to your helmet."
            } else {
                "Not enough credits, or already fitted."
            }
        }
        (ShopKind::Outfitter, 2) => {
            if buy(300, !gear.jump_jets, &mut gear) {
                gear.jump_jets = true;
                "Boot jets. Jump higher."
            } else {
                "Not enough credits, or already fitted."
            }
        }
        (ShopKind::Curios, 0) => {
            if gear.glyphs > 0 {
                gear.glyphs -= 1;
                gear.credits += 250;
                "The Ixil clicks with delight. 250 credits."
            } else {
                "No glyph-stones to sell."
            }
        }
        (ShopKind::Curios, 1) => {
            if buy(100, true, &mut gear) {
                "A star chart, hand-copied. Half the systems on it aren't on yours."
            } else {
                "Not enough credits."
            }
        }
        _ => "",
    };
    if !msg.is_empty() {
        ui.message = msg.into();
        sfx.play(crate::audio::Sfx::Pickup, pgt.translation(), 0.6);
    }
}

fn shop_panel(ui: Res<ShopUi>, gear: Res<Gear>, mut panel: Single<(&mut Visibility, &Children), With<ShopText>>, mut texts: Query<&mut Text>) {
    let (ref mut vis, children) = *panel;
    vis.set_if_neq(if ui.near.is_some() { Visibility::Inherited } else { Visibility::Hidden });
    let Some(near) = ui.near else { return };
    let Some(kind) = ui.open else {
        let hint = format!("[F] trade at {}", near.name());
        if let Some(&c) = children.first() {
            if let Ok(mut t) = texts.get_mut(c) {
                if t.0 != hint {
                    t.0 = hint;
                }
            }
        }
        return;
    };
    let items: &[&str] = match kind {
        ShopKind::Arms => &["[1] M-7 heavy carbine ........ 900 cr", "[2] Sell the relic .......... +2000 cr"],
        ShopKind::Medic => &["[1] Medkit .................... 60 cr", "[2] Trauma implant (+25 max) . 500 cr"],
        ShopKind::Outfitter => &["[1] Armoured vest (+50 max) .. 400 cr", "[2] High-output helmet lamp .. 150 cr", "[3] Boot jets (higher jump) .. 300 cr"],
        ShopKind::Curios => &["[1] Sell a glyph-stone ...... +250 cr", "[2] Hand-copied star chart ... 100 cr"],
    };
    let body = format!("{}\n--------------------------------------\n{}\n\nCREDITS {}    GLYPHS {}    MEDKITS {}\n\n{}\n\n[F] leave", kind.name(), items.join("\n"), gear.credits, gear.glyphs, gear.medkits, ui.message);
    if let Some(&c) = children.first() {
        if let Ok(mut t) = texts.get_mut(c) {
            if t.0 != body {
                t.0 = body;
            }
        }
    }
}

/// A Strider's leg: swings with its walk.
#[derive(Component)]
pub(crate) struct StriderLeg {
    owner: Entity,
    offset: f32,
}

fn spawn_strider(commands: &mut Commands, meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>, root: Entity, seed: i32) {
    let h = |k: i32| hash3(seed, k, 9, 71);
    let shell_col = [Color::srgb(0.32, 0.22, 0.12), Color::srgb(0.18, 0.24, 0.3), Color::srgb(0.35, 0.3, 0.2), Color::srgb(0.25, 0.12, 0.18)][(h(0) * 4.0) as usize % 4];
    let shell = materials.add(StandardMaterial { base_color: shell_col, perceptual_roughness: 0.3, metallic: 0.25, ..default() });
    let hide = materials.add(StandardMaterial { base_color: shell_col.lighter(0.15), perceptual_roughness: 0.7, ..default() });
    let eye = materials.add(StandardMaterial { base_color: Color::BLACK, emissive: LinearRgba::rgb(2.0, 1.4, 0.2), ..default() });
    // Its own style of gear: a woven harness with brass fittings.
    let brass = materials.add(StandardMaterial { base_color: Color::srgb(0.7, 0.5, 0.2), metallic: 0.9, perceptual_roughness: 0.3, ..default() });
    let v = Vec3::new;
    let mut put = |commands: &mut Commands, mesh: Mesh, mat: &Handle<StandardMaterial>, t: Transform, parent: Entity| {
        commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(mat.clone()), t, ChildOf(parent))).id()
    };
    // The carapace, low and long, trailing behind.
    let body = spline(&[v(0.0, 1.05, -0.55), v(0.0, 1.0, 0.2), v(0.0, 0.95, 1.0), v(0.0, 0.85, 1.7)], 5);
    let n = body.len();
    put(commands, tube(&body, &profile(&[Vec2::new(0.35, 0.3), Vec2::new(0.5, 0.38), Vec2::new(0.45, 0.33), Vec2::new(0.15, 0.12)], n), 14), &shell, Transform::default(), root);
    // Ridged plates down its back.
    for k in 0..5 {
        put(commands, Cuboid::new(0.7 - k as f32 * 0.08, 0.06, 0.25).into(), &shell, Transform::from_xyz(0.0, 1.38 - k as f32 * 0.04, -0.1 + k as f32 * 0.35).with_rotation(Quat::from_rotation_x(-0.15)), root);
    }
    // The upright torso, four arms, a stalk-eyed head.
    let torso = spline(&[v(0.0, 1.0, -0.5), v(0.0, 1.5, -0.65), v(0.0, 1.95, -0.6)], 4);
    let n = torso.len();
    put(commands, tube(&torso, &profile(&[Vec2::splat(0.26), Vec2::splat(0.22), Vec2::splat(0.14)], n), 12), &hide, Transform::default(), root);
    put(commands, Sphere::new(0.17).mesh().uv(14, 10), &hide, Transform::from_xyz(0.0, 2.1, -0.6).with_scale(v(1.0, 0.8, 1.3)), root);
    for s in [-1.0f32, 1.0] {
        let stalk = spline(&[v(s * 0.06, 2.18, -0.65), v(s * 0.14, 2.34, -0.7), v(s * 0.18, 2.42, -0.78)], 3);
        let n = stalk.len();
        put(commands, tube(&stalk, &profile(&[Vec2::splat(0.025), Vec2::splat(0.018)], n), 6), &hide, Transform::default(), root);
        put(commands, Sphere::new(0.045).into(), &eye, Transform::from_xyz(s * 0.18, 2.44, -0.79), root);
        for (y, len) in [(1.75f32, 0.75f32), (1.45, 0.6)] {
            let arm = spline(&[v(s * 0.18, y, -0.6), v(s * 0.38, y - 0.25, -0.75), v(s * 0.3, y - len * 0.55, -0.95)], 4);
            let n = arm.len();
            put(commands, tube(&arm, &profile(&[Vec2::splat(0.055), Vec2::splat(0.04), Vec2::splat(0.03)], n), 8), &hide, Transform::default(), root);
        }
    }
    put(commands, Torus::new(0.2, 0.25).into(), &brass, Transform::from_xyz(0.0, 1.62, -0.62), root);
    put(commands, Cuboid::new(0.12, 0.55, 0.06).into(), &brass, Transform::from_xyz(0.0, 1.45, -0.84).with_rotation(Quat::from_rotation_z(0.6)), root);
    // Six jointed legs.
    for (i, z) in [-0.3f32, 0.45, 1.2].into_iter().enumerate() {
        for s in [-1.0f32, 1.0] {
            let hip = commands
                .spawn((StriderLeg { owner: root, offset: i as f32 * 2.1 + if s > 0.0 { std::f32::consts::PI } else { 0.0 } }, Transform::from_xyz(s * 0.38, 1.0, z), Visibility::default(), ChildOf(root)))
                .id();
            let leg = spline(&[Vec3::ZERO, v(s * 0.55, 0.35, 0.0), v(s * 0.85, -0.2, 0.05), v(s * 0.95, -1.0, 0.1)], 4);
            let n = leg.len();
            put(commands, tube(&leg, &profile(&[Vec2::splat(0.07), Vec2::splat(0.06), Vec2::splat(0.045), Vec2::splat(0.02)], n), 8), &shell, Transform::default(), hip);
        }
    }
    commands.entity(root).insert((crate::combat::Health::new(70.0), crate::projectile::Bleeds, Civilian));
    for (y, z, r) in [(1.0, 0.4, 0.55), (1.7, -0.6, 0.3), (2.1, -0.6, 0.2)] {
        commands.spawn((crate::combat::HitSphere { radius: r, owner: root }, Transform::from_xyz(0.0, y, z), Visibility::default(), ChildOf(root)));
    }
}

fn animate_striders(time: Res<Time>, npcs: Query<&Npc>, health: Query<&crate::combat::Health>, mut legs: Query<(&StriderLeg, &mut Transform)>) {
    let t = time.elapsed_secs();
    for (leg, mut tf) in &mut legs {
        let dead = health.get(leg.owner).is_ok_and(|h| !h.alive());
        let (phase, amount) = match npcs.get(leg.owner) {
            Ok(n) if n.wait <= 0.0 => (n.phase * 1.4, 1.0),
            _ => (t * 0.6, 0.12),
        };
        let p = phase + leg.offset;
        tf.rotation = if dead { Quat::from_rotation_z(0.6) } else { Quat::from_rotation_y(p.sin() * 0.35 * amount) * Quat::from_rotation_z(p.cos().max(0.0) * 0.25 * amount) };
    }
}

/// Everyone who walks about (shoppers, guards) collides like you do: walls,
/// stalls, furniture, closed airlocks, and each other.
pub(crate) fn people_collide(
    mut people: Query<(Entity, &mut Transform, &ChildOf), Or<(With<Npc>, With<crate::law::Guard>)>>,
    decks: Query<&crate::ship::Deck>,
) {
    let spots: Vec<(Entity, Entity, Vec2)> = people.iter().map(|(e, tf, p)| (e, p.parent(), tf.translation.xz())).collect();
    for (e, mut tf, parent) in &mut people {
        let Ok(deck) = decks.get(parent.parent()) else { continue };
        let mut p = tf.translation.xz();
        // Push apart from anyone standing too close.
        for (o, od, op) in &spots {
            if *o == e || *od != parent.parent() {
                continue;
            }
            let d = p - *op;
            let l = d.length();
            if l < 0.55 && l > 1e-4 {
                p += d / l * (0.55 - l) * 0.5;
            }
        }
        let p = crate::player::resolve_collisions(p, deck, 0.0);
        tf.translation.x = p.x;
        tf.translation.z = p.y;
    }
}
