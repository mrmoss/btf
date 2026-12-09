//! Clothes with a shape of their own, made the way games make them: each
//! garment is cut from the body mesh itself (the patch it covers), pushed out
//! from the skin, smoothed so it stops following every muscle, flared at the
//! cuffs and hems, given a few folds, and skinned with the body's own weights
//! so it bends exactly as the body does. Coats and robes add a real skirt
//! below the waist that hangs from the hips and only partly follows the legs.

use std::collections::HashMap;

use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor},
    light::NotShadowCaster,
    math::Affine2,
    mesh::{
        skinning::{SkinnedMesh, SkinnedMeshInverseBindposes},
        Indices, PrimitiveTopology, VertexAttributeValues,
    },
    prelude::*,
    render::render_resource::{Extent3d, Face, TextureDimension, TextureFormat},
};

use crate::rig::{FirstPersonRig, Kit, RigModel};

pub struct ClothesPlugin;

impl Plugin for ClothesPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<GarmentCache>().add_systems(Startup, load_kit).add_systems(Update, dress_bodies.in_set(DressBodies))
            .add_systems(PostUpdate, rigid_heads.after(bevy::transform::TransformSystems::Propagate));
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[allow(dead_code)]
pub enum Garment {
    Trousers,
    Shirt,
    ShortShirt,
    Jacket,
    Vest,
    /// Torso and wide bell sleeves (the skirt is separate).
    #[allow(dead_code)]
    RobeTop,
    /// Hanging from the waist to mid-thigh.
    #[allow(dead_code)]
    CoatSkirt,
    /// Hanging from the waist to the shins.
    #[allow(dead_code)]
    RobeSkirt,
    Boots,
    /// Trousers cut narrow below the knee, tucked into high boots.
    Breeches,
    /// Knee-high: pilots, officers, security.
    HighBoots,
    Gloves,
    /// A coloured stripe down the outside of each trouser leg.
    Stripe,
    /// The suit's neck: a snug sleeve from under the collar to the jaw, worn
    /// with every player outfit so no skin shows between suit and helmet.
    Hood,
    /// Armour: a plate shaped from the body itself, over the clothes.
    Armor(Plate, Style),
    /// Light strips along a suit of armour's plate edges.
    ArmorLights(Style),
    /// Markers in outfit lists, expanded into boot parts.
    MagBoots,
    FlightBoots,
    /// One part of a built boot.
    Boot(BootKind, BootPart),
    /// Shirt cuts in other fabrics: a flight-suit top (nylon), a work
    /// coverall top (canvas), an officer's tunic (wool, jacket cut).
    SuitTop,
    WorkTop,
    Tunic,
    /// Bulky, quilted EVA pressure suit (top and legs).
    EvaTop,
    EvaLegs,
    /// Loose PVC quarantine suit (cut like the EVA suit, in glossy plastic).
    HazTop,
    HazLegs,
    /// Detail cut from the body over the clothes: pockets, straps, pads.
    Patch(Patch),
    /// Small rigid pieces riding one bone: collar, buttons, boxes, lamp.
    Part(Part),
    /// A piece from the Quaternius modular outfits, rebound to this body's
    /// skeleton and repainted.
    Kit(KitPiece),
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[allow(dead_code)]
pub enum Patch {
    ChestPockets,
    ThighPockets,
    KneePads,
    /// Webbing: shoulder straps, chest strap, waist belt, leg loops.
    Harness,
    /// Retro-reflective hi-vis bands round arms, legs and chest.
    Reflective,
    Zipper,
    ShoulderBoards,
    Belt,
    Backpack,
    PackStraps,
    /// A suit computer and its glowing readout, and status LEDs: where they
    /// sit depends on who made the suit (0-3).
    WristPad(u8),
    WristScreen(u8),
    StatusLights(u8),
    /// Contrast panel across the shoulders, chest top and back.
    Yoke,
    /// Contrast strips down the sides of the torso and the outside of the legs.
    SidePanels,
    /// Ribbed rings at elbows, knees and waist (pressure-suit joints).
    Bellows,
    /// Metal bearing rings where the arms join the suit.
    ShoulderRings,
    /// Gauntlet cuffs over the gloves.
    Cuffs,
    /// A hard chest plate (EVA suits).
    ChestPlate,
    /// Corrugated hoses from the chest unit round to the pack.
    Hoses,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[allow(dead_code)]
pub enum Part {
    /// A stand collar round the neck.
    Collar,
    /// Seals the suit to the helmet ring (worn with the helmet).
    NeckSeal,
    /// Two rows of buttons down a tunic.
    Buttons,
    /// A flight suit's chest control box.
    ChestBox,
    ChestLights,
    /// Pouches round the belt.
    Pouches,
    Radio,
    PackPockets,
    Lamp(Mount),
    LampLens(Mount),
}

/// Where an outfit carries its lamp.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Mount {
    /// Out on the left shoulder.
    Shoulder,
    /// On the right of the chest.
    Chest,
    /// High on the left collarbone.
    Collar,
}

impl Mount {
    /// The bone it rides on.
    pub fn bone(self) -> &'static str {
        match self {
            Mount::Shoulder => "clavicle_l",
            _ => "spine_03",
        }
    }
    /// (x, height below the neck, standoff from the chest surface).
    fn spot(self) -> (f32, f32, f32) {
        match self {
            Mount::Shoulder => (0.13, 0.17, 0.05),
            Mount::Chest => (-0.165, 0.13, 0.055),
            Mount::Collar => (0.1, 0.035, 0.035),
        }
    }
}

/// Which lamp mount each of your outfits uses.
pub fn player_mount(i: u8) -> Mount {
    match i as usize % PLAYER_OUTFITS {
        1 | 3 | 8 => Mount::Collar,
        2 | 5 | 7 | 9 | 10 => Mount::Chest,
        _ => Mount::Shoulder,
    }
}

/// Where a lamp's lens sits (T-pose model space), for the beam.
pub fn lamp_point(src: &Mesh, joints: &[String], rest: &[Vec3], mount: Mount) -> Option<Vec3> {
    let neck = joints.iter().position(|j| j == "neck_01").and_then(|i| rest.get(i))?.y;
    let Some(VertexAttributeValues::Float32x3(pos)) = src.attribute(Mesh::ATTRIBUTE_POSITION) else { return None };
    let (x, dy, off) = mount.spot();
    let y = neck - dy;
    let z = pos.iter().map(|p| Vec3::from(*p)).filter(|p| (p.x - x).abs() < 0.03 && (p.y - y).abs() < 0.03).map(|p| p.z).fold(-1.0, f32::max);
    Some(Vec3::new(x, y, z + off + 0.035))
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum KitPiece {
    /// Ranger: the vest becomes a fitted armoured jerkin; arms, bracers,
    /// pauldron, belts, legs, boots.
    ScoutBody,
    ScoutArms,
    ScoutBracers,
    ScoutPauldron,
    ScoutBelts,
    ScoutLegs,
    ScoutBoots,
    /// Peasant: loose work shirt, trousers, wrapped boots.
    HandBody,
    HandArms,
    HandLegs,
    HandFeet,
}

impl KitPiece {
    fn file(self, sex: crate::rig::Sex) -> &'static str {
        let male = sex == crate::rig::Sex::Male;
        match self {
            KitPiece::HandBody | KitPiece::HandArms | KitPiece::HandLegs | KitPiece::HandFeet => if male { "Male_Peasant" } else { "Female_Peasant" },
            _ => if male { "Male_Ranger" } else { "Female_Ranger" },
        }
    }
    /// Node names (after the sex prefix) this piece takes.
    fn nodes(self) -> &'static [&'static str] {
        match self {
            KitPiece::ScoutBody => &["_Ranger_Body"],
            KitPiece::ScoutArms => &["_Ranger_Arms"],
            KitPiece::ScoutBracers => &["_Ranger_Arms_Bracer"],
            KitPiece::ScoutPauldron => &["_Ranger_Acc_Pauldron", "_Ranger_Acc_Pauldrons"],
            KitPiece::ScoutBelts => &["_Ranger_Body_Belt_1", "_Ranger_Body_Belt_2", "_Ranger_Body_Belt_1.001"],
            KitPiece::ScoutLegs => &["_Ranger_Legs"],
            KitPiece::ScoutBoots => &["_Ranger_Feet_Boots", "_Ranger_Feet"],
            KitPiece::HandBody => &["_Peasant_Body"],
            KitPiece::HandArms => &["_Peasant_Arms"],
            KitPiece::HandLegs => &["_Peasant_Legs"],
            KitPiece::HandFeet => &["_Peasant_Feet"],
        }
    }
}

/// The modular outfit files, loaded once.
#[derive(Resource)]
struct KitOutfits(HashMap<&'static str, Handle<bevy::gltf::Gltf>>);

fn load_kit(mut commands: Commands, assets: Res<AssetServer>) {
    let m = ["Male_Ranger", "Female_Ranger", "Male_Peasant", "Female_Peasant"].into_iter().map(|n| (n, assets.load(format!("quaternius/fantasy/{n}.gltf")))).collect();
    commands.insert_resource(KitOutfits(m));
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum BootKind {
    /// Ankle-high, chunky lugged sole, rubber toe cap, laces.
    Work,
    /// Knee-high riding boot: slim, strap rings, a buckle.
    Tall,
    /// Magnetic deck boots: armoured shaft, steel toe and shin plate, a thick
    /// mag-plate band round the sole with a status light.
    Mag,
    /// Padded mid-calf flight boots with strap rings.
    Flight,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum BootPart {
    Upper,
    Sole,
    Trim,
    /// Straps, laces, collars: a second material.
    Accent,
    Glow,
}

fn continue_mag() -> Color {
    Color::BLACK
}

/// Boot markers in an outfit become the boot's separate parts.
fn expand_boots(w: Vec<(Garment, Color)>) -> Vec<(Garment, Color)> {
    let mut out = Vec::new();
    for (g, c) in w {
        let kind = match g {
            Garment::Boots => BootKind::Work,
            Garment::HighBoots => BootKind::Tall,
            Garment::MagBoots => BootKind::Mag,
            Garment::FlightBoots => BootKind::Flight,
            _ => {
                out.push((g, c));
                continue;
            }
        };
        out.push((Garment::Boot(kind, BootPart::Upper), c));
        out.push((Garment::Boot(kind, BootPart::Sole), Color::srgb(0.05, 0.05, 0.055)));
        let trim = match kind {
            BootKind::Work => Color::srgb(0.07, 0.065, 0.06),
            BootKind::Tall => Color::srgb(0.62, 0.55, 0.38),
            BootKind::Mag => Color::srgb(0.52, 0.54, 0.57),
            BootKind::Flight => Color::srgb(0.07, 0.07, 0.07),
        };
        out.push((Garment::Boot(kind, BootPart::Trim), trim));
        let accent = match kind {
            BootKind::Work => Color::srgb(0.2, 0.16, 0.1),
            BootKind::Tall => Color::srgb(0.05, 0.04, 0.035),
            BootKind::Mag => continue_mag(),
            BootKind::Flight => Color::srgb(0.16, 0.17, 0.16),
        };
        if kind != BootKind::Mag {
            out.push((Garment::Boot(kind, BootPart::Accent), accent));
        }
        if kind == BootKind::Mag {
            out.push((Garment::Boot(kind, BootPart::Glow), Color::srgb(0.3, 0.9, 1.0)));
        }
    }
    out
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Plate {
    /// Breastplate and backplate.
    Chest,
    Pauldrons,
    Bracers,
    Thighs,
    Knees,
    Shins,
    Belt,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Style {
    /// Smooth, moulded shells.
    Rounded,
    /// Heavy, faceted, flat-shaded plates.
    Blocky,
    /// Overlapping bands with gaps between.
    Segmented,
}

/// A whole suit of armour in one style.
fn armor(style: Style, plates: &[Plate], c: Color) -> Vec<(Garment, Color)> {
    let mut w: Vec<(Garment, Color)> = plates.iter().map(|p| (Garment::Armor(*p, style), c)).collect();
    let glow = match style {
        Style::Rounded => Color::srgb(0.3, 0.85, 1.0),
        Style::Blocky => Color::srgb(1.0, 0.6, 0.15),
        Style::Segmented => Color::srgb(1.0, 0.7, 0.2),
    };
    w.push((Garment::ArmorLights(style), glow));
    w
}

/// The electronics on a working suit: wrist computer, readout, status LEDs.
fn suit_kit(led: Color, maker: u8) -> Vec<(Garment, Color)> {
    vec![
        (Garment::Patch(Patch::WristPad(maker)), Color::srgb(0.12, 0.13, 0.14)),
        (Garment::Patch(Patch::WristScreen(maker)), Color::srgb(0.3, 1.0, 0.55)),
        (Garment::Patch(Patch::StatusLights(maker)), led),
    ]
}

/// Your outfits (O cycles through them): name and pieces.
pub const PLAYER_OUTFITS: usize = 13;

pub fn player_outfit(i: u8) -> (&'static str, Vec<(Garment, Color)>) {
    use Garment::*;
    use Plate::*;
    let c = Color::srgb;
    let black = c(0.05, 0.05, 0.06);
    let brown = c(0.17, 0.11, 0.07);
    let webbing = c(0.12, 0.12, 0.11);
    let p = |x: self::Patch| Patch(x);
    let pt = |x: self::Part| Part(x);
    let (name, mut w): (&str, Vec<(Garment, Color)>) = match i as usize % PLAYER_OUTFITS {
        // Indoors: work clothes.
        0 => ("SPACER", vec![
            (Trousers, c(0.2, 0.21, 0.2)), (p(self::Patch::ThighPockets), c(0.17, 0.18, 0.17)),
            (WorkTop, c(0.33, 0.3, 0.25)), (p(self::Patch::ChestPockets), c(0.29, 0.26, 0.21)), (p(self::Patch::Zipper), c(0.5, 0.5, 0.5)),
            (p(self::Patch::Belt), brown), (pt(self::Part::Pouches), c(0.25, 0.22, 0.16)), (Boots, brown),
        ]),
        // A two-tone one-piece flight suit: dark yoke and side panels, harness, pads.
        1 => {
            let suit = c(0.36, 0.4, 0.44);
            let mut w = vec![
                (Breeches, suit), (SuitTop, suit), (p(self::Patch::Yoke), c(0.12, 0.13, 0.15)), (p(self::Patch::SidePanels), c(0.12, 0.13, 0.15)),
                (p(self::Patch::Zipper), c(0.6, 0.6, 0.6)), (p(self::Patch::ThighPockets), c(0.3, 0.33, 0.37)), (p(self::Patch::KneePads), black),
                (p(self::Patch::Harness), webbing), (Gloves, black), (FlightBoots, black),
            ];
            w.extend(suit_kit(c(0.3, 1.0, 0.4), 1));
            ("FLIGHT SUIT", w)
        }
        // Strike pilot: a slate jumpsuit, dark side panels, harness and a chest life-support unit.
        2 => {
            let suit = c(0.22, 0.28, 0.34);
            let mut w = vec![
                (Breeches, suit), (SuitTop, suit), (p(self::Patch::SidePanels), c(0.14, 0.17, 0.2)),
                (p(self::Patch::Harness), c(0.12, 0.12, 0.12)), (pt(self::Part::ChestBox), c(0.3, 0.31, 0.33)), (pt(self::Part::ChestLights), c(0.3, 0.9, 1.0)),
                (p(self::Patch::ThighPockets), c(0.19, 0.24, 0.29)), (Gloves, black), (FlightBoots, black),
            ];
            w.extend(suit_kit(c(0.3, 0.9, 1.0), 2));
            ("STRIKE PILOT", w)
        }
        // Void pilot: black pressure suit, chest unit and hoses, ribbed joints.
        3 => {
            let suit = c(0.06, 0.06, 0.07);
            let mut w = vec![
                (Breeches, suit), (SuitTop, suit), (p(self::Patch::Yoke), c(0.14, 0.14, 0.16)), (pt(self::Part::ChestBox), c(0.2, 0.21, 0.23)), (pt(self::Part::ChestLights), c(0.3, 0.6, 1.0)), (p(self::Patch::Harness), c(0.1, 0.1, 0.1)), (Gloves, black), (HighBoots, black),
            ];
            w.extend(suit_kit(c(0.3, 0.6, 1.0), 3));
            ("VOID PILOT", w)
        }
        // EVA engineer: a bulky padded hazard-yellow pressure suit.
        4 => {
            let suit = c(0.82, 0.6, 0.05);
            let mut w = vec![
                (Breeches, suit), (SuitTop, suit), (p(self::Patch::SidePanels), c(0.75, 0.76, 0.75)), (p(self::Patch::ChestPlate), c(0.25, 0.25, 0.26)), (pt(self::Part::Pouches), c(0.22, 0.2, 0.17)), (Gloves, c(0.2, 0.19, 0.17)), (MagBoots, c(0.2, 0.2, 0.2)),
            ];
            w.extend(suit_kit(c(1.0, 0.7, 0.1), 0));
            ("EVA ENGINEER", w)
        }
        // Salvager: grey coverall, orange yokes, heavy harness, chest unit.
        5 => {
            let suit = c(0.34, 0.36, 0.38);
            let mut w = vec![
                (Breeches, suit), (SuitTop, suit), (p(self::Patch::Yoke), c(0.75, 0.38, 0.08)), (p(self::Patch::Harness), c(0.15, 0.15, 0.14)),
                (pt(self::Part::ChestBox), c(0.1, 0.45, 0.45)), (pt(self::Part::ChestLights), c(0.3, 1.0, 0.9)), (p(self::Patch::Belt), c(0.75, 0.38, 0.08)),
                (p(self::Patch::KneePads), c(0.12, 0.12, 0.12)), (p(self::Patch::ThighPockets), c(0.28, 0.3, 0.32)), (Gloves, c(0.1, 0.1, 0.1)), (MagBoots, c(0.25, 0.26, 0.27)),
            ];
            w.extend(suit_kit(c(0.3, 1.0, 0.9), 1));
            ("SALVAGER", w)
        }
        // Light armour: white plates over a black and red undersuit.
        6 => {
            let mut w = vec![(Breeches, black), (SuitTop, black), (p(self::Patch::SidePanels), c(0.3, 0.31, 0.33)), (Gloves, black), (FlightBoots, black)];
            w.extend(armor(Style::Rounded, &[Chest, Pauldrons, Bracers, Thighs, Knees], c(0.85, 0.86, 0.84)));
            w.extend(suit_kit(c(0.3, 0.85, 1.0), 2));
            ("LIGHT ARMOUR", w)
        }
        // Heavy armour: black and white plate over a grey suit.
        7 => {
            let mut w = vec![(Breeches, c(0.18, 0.18, 0.19)), (SuitTop, c(0.18, 0.18, 0.19)), (pt(self::Part::Pouches), c(0.1, 0.1, 0.11)), (Gloves, black), (MagBoots, c(0.12, 0.12, 0.13))];
            w.extend(armor(Style::Blocky, &[Chest, Pauldrons, Bracers, Thighs, Knees, Belt], c(0.1, 0.1, 0.11)));
            w.push((p(self::Patch::Yoke), c(0.82, 0.83, 0.82)));
            w.extend(suit_kit(c(0.3, 0.85, 1.0), 3));
            ("HEAVY ARMOUR", w)
        }
        // Marine: sand-coloured segmented plate over an olive suit.
        8 => {
            let mut w = vec![(Breeches, c(0.24, 0.26, 0.19)), (SuitTop, c(0.24, 0.26, 0.19)), (p(self::Patch::Belt), black), (Gloves, black), (MagBoots, c(0.1, 0.1, 0.11))];
            w.extend(armor(Style::Segmented, &[Chest, Pauldrons, Bracers, Thighs, Knees], c(0.62, 0.55, 0.42)));
            w.extend(suit_kit(c(1.0, 0.7, 0.2), 0));
            ("MARINE", w)
        }
        // Scout: a fitted armoured jerkin, pauldron and bracers over a dark
        // flight suit, belts, armoured boots.
        11 => {
            let mut w = vec![
                (Kit(KitPiece::ScoutBody), c(0.3, 0.32, 0.34)), (Kit(KitPiece::ScoutArms), c(0.14, 0.15, 0.16)), (Kit(KitPiece::ScoutBracers), c(0.42, 0.44, 0.46)),
                (Kit(KitPiece::ScoutPauldron), c(0.42, 0.44, 0.46)), (Kit(KitPiece::ScoutBelts), c(0.12, 0.12, 0.12)), (Kit(KitPiece::ScoutLegs), c(0.16, 0.17, 0.18)),
                (MagBoots, c(0.2, 0.21, 0.22)),
            ];
            w.extend(suit_kit(c(0.3, 0.85, 1.0), 2));
            ("SCOUT", w)
        }
        // Deckhand: loose work shirt and trousers, wrapped work boots.
        12 => ("DECKHAND", vec![
            (Kit(KitPiece::HandBody), c(0.36, 0.38, 0.4)), (Kit(KitPiece::HandArms), c(0.36, 0.38, 0.4)), (Kit(KitPiece::HandLegs), c(0.22, 0.22, 0.24)),
            (Kit(KitPiece::HandFeet), c(0.18, 0.15, 0.12)), (p(self::Patch::Belt), brown), (pt(self::Part::Pouches), c(0.25, 0.22, 0.16)),
        ]),
        // Quarantine, present-day: a loose sealed yellow PVC coverall, taped rubber cuffs,
        // rubber gloves and boots, a zip flap down the front.
        9 => {
            let suit = c(0.88, 0.74, 0.1);
            let rubber = c(0.2, 0.21, 0.2);
            let w = vec![
                (HazLegs, suit), (HazTop, suit), (p(self::Patch::Zipper), c(0.7, 0.58, 0.08)), (p(self::Patch::Cuffs), rubber),
                (Gloves, rubber), (Boots, rubber),
            ];
            ("HAZMAT", w)
        }
        // Tactical, present-day: black fatigues, a soft plate carrier with
        // pouches and a radio, knee pads, a duty belt.
        _ => {
            let navy = c(0.06, 0.07, 0.09);
            let w = vec![
                (Breeches, navy), (p(self::Patch::ThighPockets), c(0.05, 0.06, 0.08)), (p(self::Patch::KneePads), black),
                (WorkTop, navy), (Vest, c(0.09, 0.1, 0.11)), (p(self::Patch::ChestPockets), c(0.08, 0.09, 0.1)),
                (pt(self::Part::Pouches), c(0.08, 0.09, 0.1)), (pt(self::Part::Radio), black), (p(self::Patch::Belt), black),
                (Gloves, black), (FlightBoots, black),
            ];
            ("SWAT", w)
        }
    };
    // Everything you carry, built onto you: the life-support pack and its
    // straps, pockets on the pack, the shoulder lamp.
    // (Not on today's gear: hazmat and SWAT carry a plain chest torch only.)
    if matches!(i as usize % PLAYER_OUTFITS, 9 | 10 | 12) {
        w.extend([(Part(self::Part::Lamp(player_mount(i))), c(0.1, 0.1, 0.1)), (Part(self::Part::LampLens(player_mount(i))), c(1.0, 0.95, 0.8))]);
        return (name, w);
    }
    w.extend([
        (Patch(self::Patch::Backpack), c(0.22, 0.23, 0.22)),
        (Part(self::Part::PackPockets), c(0.17, 0.18, 0.17)),
        (Part(self::Part::Lamp(player_mount(i))), c(0.25, 0.26, 0.27)),
        (Part(self::Part::LampLens(player_mount(i))), c(1.0, 0.95, 0.8)),
    ]);
    (name, w)
}

#[derive(Resource, Default)]
struct GarmentCache {
    meshes: HashMap<(AssetId<Mesh>, Garment, u8), Handle<Mesh>>,
    /// Surface normal maps by kind (weave, canvas, leather, knit).
    surfaces: HashMap<u8, Handle<Image>>,
    /// Bodies with the skin under their clothes removed.
    bodies: HashMap<(AssetId<Mesh>, u32), Handle<Mesh>>,
}

const TOPS: [Garment; 8] = [Garment::Shirt, Garment::ShortShirt, Garment::SuitTop, Garment::WorkTop, Garment::EvaTop, Garment::HazTop, Garment::Jacket, Garment::Tunic];
const LEGS: [Garment; 4] = [Garment::Trousers, Garment::Breeches, Garment::EvaLegs, Garment::HazLegs];

/// Which body regions an outfit covers, as bits (for caching cut bodies).
fn coverage_key(gs: &[Garment]) -> u32 {
    let has = |g: Garment| gs.contains(&g);
    let top = TOPS.iter().any(|t| has(*t) && *t != Garment::ShortShirt) as u32;
    let short = (has(Garment::ShortShirt) && top == 0) as u32;
    let legs = LEGS.iter().any(|l| has(*l)) as u32;
    let kit = |p: KitPiece| has(Garment::Kit(p));
    let top = top | (kit(KitPiece::ScoutBody) || kit(KitPiece::HandBody)) as u32;
    let legs = legs | (kit(KitPiece::ScoutLegs) || kit(KitPiece::HandLegs)) as u32;
    let gloves = has(Garment::Gloves) as u32;
    let boots = (gs.iter().any(|g| matches!(g, Garment::Boot(_, BootPart::Upper))) || kit(KitPiece::ScoutBoots) || kit(KitPiece::HandFeet)) as u32;
    let hood = has(Garment::Hood) as u32;
    top | short << 1 | legs << 2 | gloves << 3 | boots << 4 | hood << 16
}

/// How far above the neck joint the suit's neck reaches (under the jaw).
const HOOD_TOP: f32 = 0.075;

/// The body mesh without the triangles the clothes cover (kept a little
/// inside every hem so no gap opens).
fn hide_covered(src: &Mesh, joints: &[String], rest: &[Vec3], gs: &[Garment], brow: bool) -> Option<Mesh> {
    let key = coverage_key(gs) | (brow as u32) << 5;
    if key == 0 {
        return Some(src.clone());
    }
    let joint = |name: &str| joints.iter().position(|j| j == name).and_then(|i| rest.get(i).copied());
    let (waist, ankle, neck) = (joint("spine_01")?.y, joint("foot_l")?.y, joint("neck_01")?.y);
    let (shoulder_x, elbow_x, wrist_x) = (joint("upperarm_l")?.x.abs(), joint("lowerarm_l")?.x.abs(), joint("hand_l")?.x.abs());
    let Some(VertexAttributeValues::Float32x3(pos)) = src.attribute(Mesh::ATTRIBUTE_POSITION) else { return None };
    let Some(VertexAttributeValues::Uint16x4(ji)) = src.attribute(Mesh::ATTRIBUTE_JOINT_INDEX) else { return None };
    let Some(VertexAttributeValues::Float32x4(jw)) = src.attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT) else { return None };
    let bone = |v: usize| {
        let (mut b, mut w) = (0usize, -1.0f32);
        for k in 0..4 {
            if jw[v][k] > w {
                w = jw[v][k];
                b = ji[v][k] as usize;
            }
        }
        joints.get(b).map(|s| s.as_str()).unwrap_or("")
    };
    let hidden = |v: usize| -> bool {
        let b = bone(v);
        let p = Vec3::from(pos[v]);
        let ax = p.x.abs();
        let hand = ["hand", "index", "middle", "ring", "pinky", "thumb"].iter().any(|f| b.starts_with(f));
        let foot = b.starts_with("foot") || b.starts_with("ball");
        let body = b.starts_with("spine") || b.starts_with("clavicle") || b == "pelvis";
        let arm = b.starts_with("upperarm") || b.starts_with("lowerarm");
        let leg = b.starts_with("thigh") || b.starts_with("calf");
        let sleeve = if key & 1 != 0 { wrist_x - 0.09 } else { shoulder_x + (elbow_x - shoulder_x) * 0.55 - 0.05 };
        if key & 3 != 0 && body && p.y > waist - 0.05 && (p.y < neck - 0.02 || p.x.abs() > 0.09) {
            return true;
        }
        if key & 3 != 0 && arm && ax < sleeve {
            return true;
        }
        if key & 4 != 0 && (leg || b == "pelvis") && p.y < waist + 0.02 && p.y > ankle + 0.16 {
            return true;
        }
        if key & 8 != 0 && hand {
            return true;
        }
        if key & 16 != 0 && (foot || (b.starts_with("calf") && p.y < ankle + 0.1)) {
            return true;
        }
        // The suit's neck: the whole neck, the throat up to the jaw, and the
        // base of the neck between the shoulders.
        if key & (1 << 16) != 0 && (b.starts_with("neck") || (b == "Head" && p.y < neck + HOOD_TOP - 0.01) || (body && p.y > neck - 0.03 && ax < 0.1)) {
            return true;
        }
        false
    };
    let idx: Vec<u32> = src.indices()?.iter().map(|i| i as u32).collect();
    let keep: Vec<u32> = idx.chunks_exact(3).filter(|t| !t.iter().all(|v| hidden(*v as usize))).flatten().copied().collect();
    let mut m = src.clone();
    m.insert_indices(Indices::U32(keep));
    // A brow ridge, sculpted into the face (bit 5).
    if key & 32 != 0 {
        let brow = neck + 0.225;
        if let Some(VertexAttributeValues::Float32x3(p)) = m.attribute_mut(Mesh::ATTRIBUTE_POSITION) {
            for (v, q) in p.iter_mut().enumerate() {
                if bone(v) != "Head" || q[2] < 0.055 {
                    continue;
                }
                let k = (1.0 - ((q[1] - brow) / 0.022).abs()).max(0.0) * (1.0 - (q[0].abs() / 0.075).powi(2)).max(0.0);
                q[2] += 0.009 * k;
                q[1] += 0.003 * k;
            }
        }
    }
    Some(m)
}

/// What a garment is made of.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Cloth {
    /// Shirts: fine plain weave.
    Cotton,
    /// Work trousers, coveralls, heavy jackets: coarse twill.
    Canvas,
    /// Flight suits and harness webbing: slick synthetic.
    Nylon,
    /// Robes: ribbed knit.
    Wool,
    /// Boots, gloves, coats: grained, with a waxed sheen.
    Leather,
    /// Work boots and gloves: smooth and matte.
    Rubber,
    /// Armour plate, painted.
    PaintedMetal,
    /// Armour plate, bare and polished.
    Metal,
    /// Status lights.
    Glow,
    /// Hi-vis retro-reflective tape.
    Reflective,
    /// Hard-shell armour: matte painted composite.
    Composite,
    /// A glowing readout display.
    Screen,
    /// Quilted pressure-suit fabric.
    Padded,
    /// A space suit's segmented, panelled shell fabric.
    Plated,
    /// Glossy plastic sheeting (quarantine suits).
    Pvc,
}

/// The material that suits each garment (and its colour).
fn cloth_for(g: Garment, color: Color) -> Cloth {
    let h = Hsla::from(color);
    let brown = (15.0..50.0).contains(&h.hue) && h.saturation > 0.25 && h.lightness < 0.45;
    let neutral = h.saturation < 0.12;
    match g {
        Garment::Boot(_, BootPart::Sole) => Cloth::Rubber,
        Garment::Boot(BootKind::Work, BootPart::Accent) => Cloth::Canvas,
        Garment::Boot(BootKind::Flight, BootPart::Accent) => Cloth::Nylon,
        Garment::Boot(_, BootPart::Accent) => Cloth::Leather,
        Garment::SuitTop => Cloth::Nylon,
        Garment::Kit(_) => Cloth::Canvas,
        Garment::EvaTop | Garment::EvaLegs => Cloth::Padded,
        Garment::HazTop | Garment::HazLegs => Cloth::Pvc,
        Garment::Patch(Patch::Bellows | Patch::Cuffs | Patch::Hoses) => Cloth::Rubber,
        Garment::Patch(Patch::ShoulderRings) => Cloth::Metal,
        Garment::Patch(Patch::ChestPlate) => Cloth::Composite,
        Garment::Part(Part::NeckSeal) | Garment::Hood => Cloth::Rubber,
        Garment::WorkTop => Cloth::Canvas,
        Garment::Tunic => Cloth::Wool,
        Garment::Patch(Patch::WristPad(_)) => Cloth::Composite,
        Garment::Patch(Patch::WristScreen(_)) => Cloth::Screen,
        Garment::Patch(Patch::StatusLights(_)) | Garment::ArmorLights(_) => Cloth::Glow,
        Garment::Patch(Patch::Harness | Patch::PackStraps) => Cloth::Nylon,
        Garment::Patch(Patch::Reflective) => Cloth::Reflective,
        Garment::Patch(Patch::Zipper) => Cloth::Metal,
        Garment::Patch(Patch::KneePads) => Cloth::Rubber,
        Garment::Patch(Patch::Belt) => Cloth::Leather,
        Garment::Patch(Patch::ShoulderBoards) => Cloth::Wool,
        Garment::Patch(_) => Cloth::Canvas,
        Garment::Part(Part::Collar) => Cloth::Wool,
        Garment::Part(Part::Buttons) => Cloth::Metal,
        Garment::Part(Part::ChestBox | Part::Lamp(_)) => Cloth::PaintedMetal,
        Garment::Part(Part::ChestLights | Part::LampLens(_)) => Cloth::Glow,
        Garment::Part(Part::Radio) => Cloth::Rubber,
        Garment::Part(_) => Cloth::Canvas,
        Garment::Boot(_, BootPart::Glow) => Cloth::Glow,
        Garment::Boot(BootKind::Work, BootPart::Trim) => Cloth::Rubber,
        Garment::Boot(BootKind::Flight, BootPart::Trim) => Cloth::Rubber,
        Garment::Boot(_, BootPart::Trim) => Cloth::Metal,
        Garment::Boot(BootKind::Mag, BootPart::Upper) => Cloth::PaintedMetal,
        Garment::Boot(..) => Cloth::Leather,
        Garment::MagBoots | Garment::FlightBoots => Cloth::Leather,
        Garment::Boots | Garment::HighBoots | Garment::Gloves => {
            if neutral && h.lightness > 0.12 { Cloth::Rubber } else { Cloth::Leather }
        }
        Garment::Jacket | Garment::CoatSkirt => {
            if brown { Cloth::Leather } else if h.lightness > 0.7 { Cloth::Cotton } else { Cloth::Canvas }
        }
        Garment::Vest => if neutral && h.lightness > 0.35 { Cloth::Nylon } else { Cloth::Canvas },
        Garment::Shirt | Garment::ShortShirt | Garment::Stripe => Cloth::Cotton,
        Garment::Trousers => Cloth::Canvas,
        Garment::Breeches => Cloth::Nylon,
        Garment::RobeTop | Garment::RobeSkirt => Cloth::Wool,
        // Hard-shell plates: painted composite, like a real armoured suit.
        Garment::Armor(..) => Cloth::Composite,
    }
}

impl Cloth {
    fn material(self, color: Color, g: Garment, cache: &mut GarmentCache, images: &mut Assets<Image>) -> StandardMaterial {
        let mut surface = |k: u8| cache.surfaces.entry(k).or_insert_with(|| images.add(if k >= 10 { surface_albedo(k) } else { surface_normal(k) })).clone();
        let skirt = matches!(g, Garment::CoatSkirt | Garment::RobeSkirt);
        // Skirts have their own (metre-ish) UVs; everything else the body's atlas.
        let tile = |body: f32, own: f32| Affine2::from_scale(Vec2::splat(if skirt || matches!(g, Garment::Boot(..)) { own } else { body }));
        let base = StandardMaterial { base_color: color, double_sided: true, cull_mode: None::<Face>, ..default() };
        match self {
            Cloth::Cotton => StandardMaterial { base_color_texture: Some(surface(11)), normal_map_texture: Some(surface(0)), perceptual_roughness: 0.9, reflectance: 0.3, uv_transform: tile(30.0, 12.0), ..base },
            Cloth::Canvas => StandardMaterial { base_color_texture: Some(surface(11)), normal_map_texture: Some(surface(1)), perceptual_roughness: 0.95, reflectance: 0.25, uv_transform: tile(16.0, 7.0), ..base },
            Cloth::Nylon => StandardMaterial { normal_map_texture: Some(surface(0)), perceptual_roughness: 0.5, reflectance: 0.45, uv_transform: tile(40.0, 16.0), ..base },
            Cloth::Wool => StandardMaterial { base_color_texture: Some(surface(11)), normal_map_texture: Some(surface(3)), perceptual_roughness: 1.0, reflectance: 0.2, uv_transform: tile(22.0, 9.0), ..base },
            Cloth::Leather => StandardMaterial { base_color_texture: Some(surface(10)), normal_map_texture: Some(surface(2)), perceptual_roughness: 0.68, reflectance: 0.28, clearcoat: 0.06, clearcoat_perceptual_roughness: 0.5, uv_transform: tile(10.0, 5.0), ..base },
            Cloth::Rubber => StandardMaterial { perceptual_roughness: 0.65, reflectance: 0.3, ..base },
            Cloth::PaintedMetal => StandardMaterial {
                metallic: 0.35,
                perceptual_roughness: if matches!(g, Garment::Armor(_, Style::Blocky)) { 0.55 } else { 0.4 },
                reflectance: 0.5,
                clearcoat: 0.2,
                uv_transform: tile(5.0, 5.0),
                ..base
            },
            Cloth::Pvc => StandardMaterial { perceptual_roughness: 0.28, reflectance: 0.55, clearcoat: 0.6, clearcoat_perceptual_roughness: 0.2, ..base },
            Cloth::Plated => StandardMaterial { base_color_texture: Some(surface(11)), normal_map_texture: Some(surface(0)), perceptual_roughness: 0.42, reflectance: 0.5, clearcoat: 0.3, clearcoat_perceptual_roughness: 0.4, uv_transform: tile(34.0, 14.0), ..base },
            Cloth::Padded => StandardMaterial { base_color_texture: Some(surface(11)), normal_map_texture: Some(surface(4)), perceptual_roughness: 0.62, reflectance: 0.4, uv_transform: tile(14.0, 6.0), ..base },
            Cloth::Composite => StandardMaterial { metallic: 0.05, perceptual_roughness: 0.48, reflectance: 0.45, clearcoat: 0.25, clearcoat_perceptual_roughness: 0.4, ..base },
            Cloth::Screen => StandardMaterial {
                base_color: Color::BLACK,
                emissive: LinearRgba::from(color) * 3.0,
                emissive_texture: Some(surface(12)),
                uv_transform: Affine2::IDENTITY,
                ..base
            },
            Cloth::Reflective => StandardMaterial { metallic: 0.35, perceptual_roughness: 0.3, reflectance: 0.9, ..base },
            Cloth::Glow => StandardMaterial { base_color: color, emissive: LinearRgba::from(color) * 2.2, ..base },
            Cloth::Metal => StandardMaterial { metallic: 0.9, perceptual_roughness: 0.28, reflectance: 0.6, uv_transform: tile(5.0, 5.0), ..base },
        }
    }
}

/// Something already dressed.
#[derive(Component)]
pub(crate) struct Clothed;

/// Where bodies are dressed (the alien sculpts go before, extra arms after).
#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct DressBodies;

/// A garment (a skinned mesh, but not a body to dress or paint).
#[derive(Component)]
pub struct GarmentPiece;

/// A joint that follows this head bone rigidly: its turn and place, and one
/// even scale, without the shear the bone picks up from its parents.
#[derive(Component)]
pub(crate) struct RigidHead(pub(crate) Entity);

/// (After transforms are propagated: the head's final place this frame.)
pub(crate) fn rigid_heads(mut joints: Query<(&RigidHead, &mut GlobalTransform)>, heads: Query<&GlobalTransform, Without<RigidHead>>) {
    for (rh, mut g) in &mut joints {
        let Ok(h) = heads.get(rh.0) else { continue };
        let a = h.affine();
        let (cx, cy, cz) = (Vec3::from(a.matrix3.x_axis), Vec3::from(a.matrix3.y_axis), Vec3::from(a.matrix3.z_axis));
        let k = (cx.length() * cy.length() * cz.length()).cbrt();
        let y = cy.normalize_or_zero();
        let x = y.cross(cz).normalize_or_zero();
        let z = x.cross(y);
        *g = GlobalTransform::from(bevy::math::Affine3A::from_mat3_translation(Mat3::from_cols(x * k, y * k, z * k), Vec3::from(a.translation)));
    }
}

/// What someone wears, and in what colours.
fn wardrobe(rig: &RigModel, role: Option<crate::boarding::Role>, look: &crate::player::PlayerLook) -> Vec<(Garment, Color)> {
    if rig.kit == Kit::Beast {
        return Vec::new();
    }
    if rig.kit == Kit::Player {
        return expand_boots(customize(player_outfit(look.outfit).1, look));
    }
    if let Some(w) = role.and_then(|r| uniform(r, rig)) {
        return expand_boots(w);
    }
    // Aliens mostly dress their own species' way; about one in four wear the
    // standard issue for their job instead.
    let alien = rig.morph.as_ref().is_some_and(|m| (100..500).contains(&m.key) || m.key >= 1000);
    if alien && crate::textures::hash3(rig.person.index().index() as i32, 4, 4, 404) < 0.25 {
        if let Some(w) = role.and_then(|r| uniform_parts_any(r, rig)) {
            let tucked = w.iter().any(|(g, _)| matches!(g, Garment::HighBoots | Garment::MagBoots | Garment::FlightBoots));
            return expand_boots(w.into_iter().map(|(g, c)| (if tucked && g == Garment::Trousers { Garment::Breeches } else { g }, c)).collect());
        }
    }
    let mut w = outfit(rig);
    let boots = match rig.kit {
        Kit::Guard => (Garment::HighBoots, Color::srgb(0.04, 0.04, 0.05)),
        Kit::Worker => (Garment::Boots, Color::srgb(0.22, 0.15, 0.08)),
        _ => (Garment::Boots, Color::srgb(0.1, 0.08, 0.07)),
    };
    w.push(boots);
    expand_boots(w)
}

/// Shipboard uniforms by job (humans; aliens keep their own dress). One-piece
/// flight suits, officers' tunics with striped trousers, hi-vis engineers.
fn uniform(role: crate::boarding::Role, rig: &RigModel) -> Option<Vec<(Garment, Color)>> {
    let w = uniform_parts(role, rig)?;
    // Anyone in high boots tucks their trousers in.
    let tucked = w.iter().any(|(g, _)| matches!(g, Garment::HighBoots | Garment::MagBoots | Garment::FlightBoots));
    Some(w.into_iter().map(|(g, c)| (if tucked && g == Garment::Trousers { Garment::Breeches } else { g }, c)).collect())
}

fn uniform_parts(role: crate::boarding::Role, rig: &RigModel) -> Option<Vec<(Garment, Color)>> {
    if rig.morph.as_ref().is_some_and(|m| (100..500).contains(&m.key) || m.key >= 1000) {
        return None;
    }
    uniform_parts_any(role, rig)
}

fn uniform_parts_any(role: crate::boarding::Role, rig: &RigModel) -> Option<Vec<(Garment, Color)>> {
    use crate::boarding::Role;
    use Garment::*;
    // Each ship's line has its own colours (from the person's cloth hue).
    let hue = rig.morph.as_ref().map(|m| m.cloth_hue).unwrap_or(0.0);
    let line = |c: Color| Color::from(Hsla::from(c).rotate_hue(hue));
    let c = Color::srgb;
    let black = c(0.05, 0.05, 0.06);
    Some(match role {
        Role::Pilot => {
            let suit = line(c(0.22, 0.28, 0.34));
            vec![(Breeches, suit), (SuitTop, suit), (Patch(self::Patch::SidePanels), c(0.12, 0.12, 0.13)), (Patch(self::Patch::Harness), c(0.12, 0.12, 0.12)), (Part(self::Part::ChestBox), c(0.35, 0.36, 0.38)), (Part(self::Part::ChestLights), c(0.3, 0.9, 1.0)), (Gloves, black), (FlightBoots, black)]
        }
        Role::Captain | Role::Navigator => {
            let tunic = line(c(0.1, 0.11, 0.16));
            // Command: a dark flight suit with the ship's colour on yoke and sides.
            let mark = line(c(0.6, 0.12, 0.08));
            let mut w = vec![(Breeches, tunic), (SuitTop, tunic), (Patch(self::Patch::Yoke), mark), (Patch(self::Patch::SidePanels), mark), (Patch(self::Patch::Zipper), c(0.6, 0.6, 0.6)), (Patch(self::Patch::Belt), black), (Gloves, black), (HighBoots, black)];
            w.extend(suit_kit(c(0.3, 0.85, 1.0), 1));
            w
        }
        Role::Engineer => {
            let suit = c(0.75, 0.55, 0.06);
            vec![(Breeches, suit), (SuitTop, suit), (Patch(self::Patch::SidePanels), c(0.75, 0.76, 0.75)), (Patch(self::Patch::ChestPlate), c(0.25, 0.25, 0.26)), (Gloves, c(0.2, 0.19, 0.17)), (MagBoots, c(0.2, 0.2, 0.2))]
        }
        Role::Security => {
            let kit = c(0.12, 0.13, 0.14);
            let mut w = vec![(Trousers, kit), (Jacket, kit), (Gloves, black), (Part(self::Part::Pouches), kit), (Part(self::Part::Radio), black), (MagBoots, c(0.14, 0.15, 0.16))];
            w.extend(armor(Style::Blocky, &[Plate::Chest, Plate::Pauldrons, Plate::Belt], line(c(0.3, 0.32, 0.36))));
            w
        }
        Role::Doctor => vec![(Trousers, c(0.6, 0.65, 0.68)), (Shirt, c(0.6, 0.65, 0.68)), (Jacket, c(0.85, 0.86, 0.84)), (Boots, c(0.15, 0.15, 0.16))],
        Role::Cook => vec![(Trousers, c(0.2, 0.2, 0.22)), (Shirt, c(0.82, 0.8, 0.74)), (Vest, c(0.82, 0.8, 0.74)), (Boots, black)],
        Role::Worker => {
            let suit = line(c(0.32, 0.36, 0.38));
            vec![(Breeches, suit), (SuitTop, suit), (Patch(self::Patch::Yoke), c(0.75, 0.38, 0.08)), (Patch(self::Patch::Harness), c(0.15, 0.15, 0.14)), (Patch(self::Patch::ThighPockets), suit), (Patch(self::Patch::KneePads), c(0.1, 0.1, 0.1)), (Gloves, c(0.1, 0.1, 0.1)), (MagBoots, c(0.25, 0.26, 0.27))]
        }
        Role::Vendor => vec![(Trousers, c(0.16, 0.16, 0.18)), (Shirt, line(c(0.5, 0.34, 0.22))), (Vest, line(c(0.28, 0.2, 0.14))), (Boots, black)],
        // (Residents wear their own clothes.)
        Role::Passenger | Role::Resident => return None,
    })
}

fn outfit(rig: &RigModel) -> Vec<(Garment, Color)> {
    let hue = rig.morph.as_ref().map(|m| m.cloth_hue).unwrap_or(0.0);
    let key = rig.morph.as_ref().map(|m| m.key).unwrap_or(0);
    let shift = |c: Color| if hue == 0.0 || rig.kit == Kit::Guard { c } else { Color::from(Hsla::from(c).rotate_hue(hue)) };
    let c = Color::srgb;
    match key {
        // Tessari: long robes.
        // Tessari: a close-cut flight suit with a sash-coloured harness.
        100..200 => vec![(Garment::Breeches, shift(c(0.3, 0.14, 0.16))), (Garment::Shirt, shift(c(0.3, 0.14, 0.16))), (Garment::Vest, shift(c(0.6, 0.5, 0.3))), (Garment::Gloves, c(0.08, 0.06, 0.06)), (Garment::FlightBoots, c(0.08, 0.06, 0.06))],
        // Vorr: a hunter's long jacket and segmented bracers and greaves.
        200..300 => {
            let mut w = vec![(Garment::Trousers, c(0.16, 0.15, 0.13)), (Garment::Jacket, shift(c(0.32, 0.24, 0.16))), (Garment::Gloves, c(0.08, 0.07, 0.06))];
            w.extend(armor(Style::Segmented, &[Plate::Bracers, Plate::Shins], shift(c(0.35, 0.3, 0.22))));
            w
        }
        // Oruun: a long-sleeved shirt under a vest, all one quiet colour.
        400..500 => vec![(Garment::Trousers, shift(c(0.2, 0.2, 0.24))), (Garment::Shirt, shift(c(0.3, 0.28, 0.34))), (Garment::Vest, shift(c(0.45, 0.38, 0.22))), (Garment::FlightBoots, c(0.1, 0.09, 0.1))],
        // This game's unknown species: one of several cuts.
        k if k >= 1000 => match k % 4 {
            0 => vec![(Garment::Breeches, shift(c(0.2, 0.25, 0.3))), (Garment::Shirt, shift(c(0.2, 0.25, 0.3))), (Garment::Gloves, c(0.1, 0.1, 0.12)), (Garment::MagBoots, c(0.15, 0.16, 0.18))],
            1 => {
                let mut w = vec![(Garment::Trousers, c(0.18, 0.17, 0.2)), (Garment::Shirt, shift(c(0.3, 0.32, 0.2)))];
                w.extend(armor(Style::Segmented, &[Plate::Chest, Plate::Pauldrons, Plate::Bracers, Plate::Shins], shift(c(0.25, 0.4, 0.35))));
                w
            }
            2 => vec![(Garment::Trousers, c(0.15, 0.15, 0.17)), (Garment::Jacket, shift(c(0.28, 0.2, 0.3)))],
            _ => vec![(Garment::Trousers, c(0.2, 0.2, 0.22)), (Garment::Shirt, shift(c(0.4, 0.35, 0.3)))],
        },
        _ => match rig.kit {
            Kit::Player => vec![(Garment::Trousers, c(0.15, 0.17, 0.19)), (Garment::Shirt, c(0.26, 0.27, 0.25))],
            Kit::Guard => {
                let mut w = vec![
                    (Garment::Breeches, c(0.07, 0.09, 0.14)),
                    (Garment::Jacket, c(0.09, 0.11, 0.18)),
                    (Garment::Gloves, c(0.04, 0.04, 0.05)),
                    (Garment::Patch(Patch::Belt), c(0.04, 0.04, 0.05)),
                    (Garment::Part(Part::Pouches), c(0.06, 0.07, 0.1)),
                    (Garment::Part(Part::Radio), c(0.05, 0.05, 0.05)),
                ];
                w.extend(armor(Style::Rounded, &[Plate::Chest, Plate::Pauldrons, Plate::Knees, Plate::Shins], c(0.55, 0.58, 0.62)));
                w
            }
            Kit::Worker => vec![
                (Garment::Trousers, shift(c(0.3, 0.24, 0.16))),
                (Garment::Patch(Patch::KneePads), c(0.1, 0.1, 0.1)),
                (Garment::ShortShirt, shift(c(0.55, 0.32, 0.14))),
                (Garment::Patch(Patch::Belt), c(0.2, 0.14, 0.08)),
                (Garment::Part(Part::Pouches), c(0.25, 0.2, 0.13)),
            ],
            Kit::Beast => Vec::new(),
            Kit::Spacer => vec![
                (Garment::Trousers, c(0.16, 0.15, 0.14)),
                (Garment::Patch(Patch::ThighPockets), c(0.13, 0.12, 0.11)),
                (Garment::Shirt, shift(c(0.4, 0.38, 0.33))),
                (Garment::Jacket, shift(c(0.3, 0.21, 0.13))),
                (Garment::Patch(Patch::Belt), c(0.15, 0.1, 0.06)),
            ],
        },
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn dress_bodies(
    mut commands: Commands,
    mut cache: ResMut<GarmentCache>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut binds: ResMut<Assets<SkinnedMeshInverseBindposes>>,
    bodies: Query<(Entity, &Mesh3d, &SkinnedMesh, &Transform, &ChildOf), Without<Clothed>>,
    names: Query<&Name>,
    parents: Query<&ChildOf>,
    models: Query<&RigModel>,
    fp: Query<(), With<FirstPersonRig>>,
    roles: Query<&crate::boarding::Role>,
    (look, worn): (Option<Res<crate::player::PlayerLook>>, Query<&crate::player::WornLook>),
    (kit_files, gltfs, gnodes, gmeshes, gskins, assets): (Option<Res<KitOutfits>>, Res<Assets<bevy::gltf::Gltf>>, Res<Assets<bevy::gltf::GltfNode>>, Res<Assets<bevy::gltf::GltfMesh>>, Res<Assets<bevy::gltf::GltfSkin>>, Res<AssetServer>),
) {
    let mine = look.map(|l| *l).unwrap_or_default();
    for (e, mesh, skin, tf, parent) in &bodies {
        // Another player wears their own look (carried on their body); you, yours.
        let worn = parents.iter_ancestors(e).find_map(|a| worn.get(a).ok()).map(|w| w.0);
        let look_now = worn.unwrap_or(mine);
        let outfit_index = look_now.outfit;
        let race = names.get(parent.parent()).is_ok_and(|n| crate::rig::is_race_body(n.as_str()));
        if !race && !names.get(parent.parent()).is_ok_and(|n| n.as_str().to_ascii_lowercase().starts_with("superhero")) {
            continue;
        }
        let Some(rig) = parents.iter_ancestors(e).find_map(|a| models.get(a).ok()) else { continue };
        let (Some(src), Some(ibp)) = (meshes.get(&mesh.0).cloned(), binds.get(&skin.inverse_bindposes)) else { continue };
        // Kit pieces need their outfit file loaded first: wait for it.
        {
            let role = parents.get(rig.person).ok().and_then(|o| roles.get(o.parent()).ok()).copied();
            let wants_kit = wardrobe(rig, role, &look_now).iter().any(|(g, _)| matches!(g, Garment::Kit(_)));
            let ready = kit_files.as_ref().is_some_and(|k| k.0.values().all(|h| gltfs.contains(h)));
            if wants_kit && !ready {
                continue;
            }
        }
        commands.entity(e).insert(Clothed);
        let joints: Vec<String> = skin.joints.iter().map(|j| names.get(*j).map(|n| n.as_str().to_string()).unwrap_or_default()).collect();
        let rest: Vec<Vec3> = ibp.iter().map(|m| m.inverse().w_axis.truncate()).collect();
        let first_person = parents.iter_ancestors(e).any(|a| fp.contains(a));
        // The base mesh is a superhero sculpt: slim it to an ordinary build
        // (by species) before anything is cut to fit it.
        let class = build_class(rig);
        let src = if race { src } else { slim(&src, &joints, &rest, class) };

        let role = parents.get(rig.person).ok().and_then(|o| roles.get(o.parent()).ok()).copied();
        let mut list: Vec<(Garment, Color, bool)> = wardrobe(rig, role, &look_now).into_iter().map(|(g, c)| (g, c, false)).collect();
        if rig.kit == Kit::Player {
            // Out in vacuum nothing shows: gloves go on with the helmet (if
            // the outfit has none).
            if !list.iter().any(|(g, ..)| *g == Garment::Gloves) {
                list.push((Garment::Gloves, Color::srgb(0.08, 0.08, 0.09), true));
            }
        }
        if rig.kit == Kit::Player {
            // Every outfit is sealed at the neck, helmet or not.
            list.push((Garment::Hood, Color::srgb(0.07, 0.07, 0.08), false));
            // Where the lamp's beam comes from: on the bone under this outfit's lamp.
            // (Your lamp only: another player's beam isn't yours to aim.)
            if !first_person && worn.is_none() {
                let mount = player_mount(outfit_index);
                if let (Some(at), Some(j)) = (lamp_point(&src, &joints, &rest, mount), joints.iter().position(|n| n == mount.bone())) {
                    if let (Some(bone), Some(m)) = (skin.joints.get(j), ibp.get(j)) {
                        commands.spawn((crate::rig::LampSocket, Transform::from_translation(m.transform_point3(at)), Visibility::default(), ChildOf(*bone)));
                    }
                }
            }
        }
        // Suits for vacuum: no canvas anywhere, sealed nylon instead.
        // The skin under the clothes is never seen: cut it away, so it can't
        // poke through when the body bends.
        {
            let gs: Vec<Garment> = list.iter().filter(|(_, _, airless)| !airless).map(|(g, ..)| *g).collect();
            let brow = rig.morph.as_ref().is_some_and(|m| m.extras.contains(&crate::alien::Extra::BrowPlate));
            let key = coverage_key(&gs) | (brow as u32) << 5 | (class as u32) << 6;
            let cut = match cache.bodies.get(&(mesh.0.id(), key)) {
                Some(h) => Some(h.clone()),
                None => hide_covered(&src, &joints, &rest, &gs, brow).map(|m| {
                    let h = meshes.add(m);
                    cache.bodies.insert((mesh.0.id(), key), h.clone());
                    h
                }),
            };
            if let Some(h) = cut {
                commands.entity(e).insert(Mesh3d(h));
            }
        }
        // One light colour across the suit: status lights, armour strips,
        // mag-boot strips and the helmet's lights all match.
        let led = list
            .iter()
            .find(|(g, ..)| matches!(g, Garment::Patch(Patch::StatusLights(_)) | Garment::ArmorLights(_) | Garment::Part(Part::ChestLights)))
            .map(|x| x.1)
            .unwrap_or(Color::srgb(0.3, 0.85, 1.0));
        for (g, c, _) in &mut list {
            if matches!(g, Garment::Boot(_, BootPart::Glow)) {
                *c = led;
            }
        }
        // Your helmet (shown where there's no air, or with J), on the head bone.
        if rig.kit == Kit::Player && !first_person {
            if let (Some(head), Some(neck)) = (joints.iter().position(|n| n == "Head"), joints.iter().position(|n| n == "neck_01").and_then(|i| rest.get(i))) {
                let style = if look_now.helmet > 0 { look_now.helmet } else { default_helmet(outfit_index) };
                let shell_c = pal(look_now.plate).unwrap_or(Color::srgb(0.86, 0.87, 0.85));
                let glow_c = LinearRgba::from(led);
                // The helmet rides its own joint, which follows the head
                // rigidly: skinned to the head bone itself, it took on the
                // shear of the body's non-uniform proportions (narrow and
                // pointed on the slender species).
                let head_bone = skin.joints[head];
                let joint = commands.spawn((GarmentPiece, RigidHead(head_bone), Transform::default(), Visibility::default(), ChildOf(parent.parent()))).id();
                let head_bind = ibp[head];
                let helmet_skin = SkinnedMesh { inverse_bindposes: binds.add(SkinnedMeshInverseBindposes::from(vec![head_bind])), joints: vec![joint] };
                let neck = *neck;
                for (m, which) in helmet_parts(neck.y + 0.2, style) {
                    let n = m.count_vertices();
                    let m = m
                        .with_inserted_attribute(Mesh::ATTRIBUTE_JOINT_INDEX, VertexAttributeValues::Uint16x4(vec![[0, 0, 0, 0]; n]))
                        .with_inserted_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT, vec![[1.0f32, 0.0, 0.0, 0.0]; n]);
                    let mat = match which {
                        HelmetMat::Shell => StandardMaterial { base_color: shell_c, perceptual_roughness: 0.42, clearcoat: 0.4, reflectance: 0.45, ..default() },
                        HelmetMat::Visor => StandardMaterial { base_color: Color::srgb(0.25, 0.18, 0.06), metallic: 0.95, perceptual_roughness: 0.06, reflectance: 0.9, ..default() },
                        HelmetMat::Smoke => StandardMaterial { base_color: Color::srgb(0.03, 0.035, 0.045), metallic: 0.6, perceptual_roughness: 0.05, reflectance: 0.9, ..default() },
                        HelmetMat::Glass => StandardMaterial { base_color: Color::srgba(0.75, 0.85, 0.9, 0.18), perceptual_roughness: 0.03, reflectance: 0.9, alpha_mode: AlphaMode::Blend, ..default() },
                        HelmetMat::Trim => StandardMaterial { base_color: Color::srgb(0.3, 0.31, 0.33), metallic: 0.8, perceptual_roughness: 0.32, ..default() },
                        HelmetMat::Dark => StandardMaterial { base_color: Color::srgb(0.06, 0.06, 0.07), perceptual_roughness: 0.6, ..default() },
                        HelmetMat::Glow => StandardMaterial { base_color: Color::from(glow_c), emissive: glow_c * 2.2, ..default() },
                    };
                    let mat = materials.add(StandardMaterial { double_sided: true, cull_mode: None::<Face>, ..mat });
                    commands.spawn((GarmentPiece, Clothed, crate::humanoid::HelmetPart, Visibility::Hidden, Mesh3d(meshes.add(m)), MeshMaterial3d(mat), helmet_skin.clone(), *tf, ChildOf(parent.parent()), bevy::camera::visibility::NoFrustumCulling));
                }
            }
        }
        let space = list.iter().any(|(g, ..)| matches!(g, Garment::SuitTop | Garment::EvaTop));
        let _ = led;
        // Armoured suits: the whole shell is hard, glossy, painted plate.
        let armoured = list.iter().any(|(g, ..)| matches!(g, Garment::Armor(..)));
        for (g, color, airless_only) in list {
            if let Garment::Kit(piece) = g {
                // Rebind the piece's own mesh to this body's bones, by name.
                let Some(file) = kit_files.as_ref().and_then(|k| k.0.get(piece.file(rig.sex))).and_then(|h| gltfs.get(h)) else { continue };
                let prefix = if rig.sex == crate::rig::Sex::Male { "Male" } else { "Female" };
                for nh in &file.nodes {
                    let Some(node) = gnodes.get(nh) else { continue };
                    if !piece.nodes().iter().any(|n| node.name == format!("{prefix}{n}")) {
                        continue;
                    }
                    let (Some(gm), Some(gs)) = (node.mesh.as_ref().and_then(|h| gmeshes.get(h)), node.skin.as_ref().and_then(|h| gskins.get(h))) else { continue };
                    let ours: HashMap<String, Entity> = skin.joints.iter().filter_map(|j| names.get(*j).ok().map(|n| (n.as_str().to_string(), *j))).collect();
                    let joints: Option<Vec<Entity>> = gs.joints.iter().map(|jh| gnodes.get(jh).and_then(|n| ours.get(&n.name).copied())).collect();
                    let Some(joints) = joints else { continue };
                    let (set, rough, metal) = if piece.file(rig.sex).ends_with("Ranger") { ("Ranger", 0.5, 0.35) } else { ("Peasant", 0.85, 0.0) };
                    let hard = matches!(piece, KitPiece::ScoutBody | KitPiece::ScoutBracers | KitPiece::ScoutPauldron | KitPiece::ScoutBoots);
                    let lin = |s: &mut bevy::image::ImageLoaderSettings| s.is_srgb = false;
                    let orm: Handle<Image> = assets.load_with_settings(format!("quaternius/fantasy/T_{set}_ORM.png"), lin);
                    let mat = materials.add(StandardMaterial {
                        base_color: color,
                        base_color_texture: Some(assets.load(format!("quaternius/fantasy/T_{set}_Grey.png"))),
                        normal_map_texture: Some(assets.load_with_settings(format!("quaternius/fantasy/T_{set}_Normal.png"), lin)),
                        metallic_roughness_texture: if hard { None } else { Some(orm.clone()) },
                        occlusion_texture: Some(orm),
                        metallic: if hard { 0.45 } else { metal },
                        perceptual_roughness: if hard { 0.38 } else { rough },
                        clearcoat: if hard { 0.3 } else { 0.0 },
                        ..default()
                    });
                    // Only the outfit's own surfaces (primitive 0), not the skin bits.
                    for prim in gm.primitives.iter().filter(|p| p.index == 0) {
                        let mut c = commands.spawn((
                            GarmentPiece,
                            Clothed,
                            Mesh3d(prim.mesh.clone()),
                            MeshMaterial3d(mat.clone()),
                            SkinnedMesh { inverse_bindposes: gs.inverse_bind_matrices.clone(), joints: joints.clone() },
                            *tf,
                            ChildOf(parent.parent()),
                            bevy::camera::visibility::NoFrustumCulling,
                        ));
                        if first_person {
                            c.insert(NotShadowCaster);
                        }
                    }
                }
                continue;
            }
            let key = (mesh.0.id(), g, class);
            let handle = match cache.meshes.get(&key) {
                Some(h) => h.clone(),
                None => {
                    let Some(m) = build(&src, &joints, &rest, g) else { continue };
                    let h = meshes.add(m);
                    cache.meshes.insert(key, h.clone());
                    h
                }
            };
            let cloth = match cloth_for(g, color) {
                // Space suits: the body shell is segmented plating, the rest sealed nylon.
                _ if armoured && matches!(g, Garment::SuitTop | Garment::Breeches) => Cloth::Composite,
                _ if space && matches!(g, Garment::SuitTop | Garment::Breeches | Garment::EvaTop | Garment::EvaLegs) => Cloth::Plated,
                Cloth::Canvas | Cloth::Cotton if space => Cloth::Nylon,
                c => c,
            };
            let mat = cloth.material(color, g, &mut cache, &mut images);
            let mut mat = mat;
            if matches!(g, Garment::Part(Part::LampLens(_))) {
                // Dark glass until the lamp's switched on.
                mat.base_color = Color::srgb(0.05, 0.05, 0.05);
            }
            let mat = materials.add(mat);
            // Skinned garments move far from their bind-pose bounds: never cull them.
            let mut c = commands.spawn((GarmentPiece, Clothed, Mesh3d(handle), MeshMaterial3d(mat), skin.clone(), *tf, ChildOf(parent.parent()), bevy::camera::visibility::NoFrustumCulling));
            if first_person {
                c.insert(NotShadowCaster);
            }
            if airless_only {
                c.insert((crate::humanoid::HelmetPart, Visibility::Hidden));
            }
            if matches!(g, Garment::Part(Part::LampLens(_))) {
                c.insert((crate::rig::LampLens, NotShadowCaster));
            }
        }
    }
}

/// Tileable surface normal maps: 0 fine weave, 1 coarse twill (canvas),
/// 2 leather grain, 3 knit ribbing.
fn surface_normal(kind: u8) -> Image {
    if kind == 5 {
        let s = 256.0;
        return build_normal(256, 6.0, move |x, y| panels(x / s, y / s).0 * 0.35);
    }
    const S: u32 = 64;
    let cell = |x: f32, y: f32| -> f32 {
        // Leather: soft pebbled cells (wrapping Worley noise).
        let (u, v) = (x / S as f32 * 6.0, y / S as f32 * 6.0);
        let mut d = 9.0f32;
        for i in -1..=1 {
            for j in -1..=1 {
                let (ci, cj) = ((u.floor() as i32 + i).rem_euclid(6), (v.floor() as i32 + j).rem_euclid(6));
                let jitter = Vec2::new(crate::textures::hash3(ci, cj, 1, 77), crate::textures::hash3(ci, cj, 2, 77));
                let c = Vec2::new(u.floor() + i as f32, v.floor() + j as f32) + jitter;
                d = d.min(Vec2::new(u, v).distance(c));
            }
        }
        d.min(1.0)
    };
    let h = |x: f32, y: f32| -> f32 {
        match kind {
            1 => {
                // Twill: diagonal ribs.
                let t = (x + y) / S as f32 * 16.0;
                (t.fract() * std::f32::consts::PI).sin() * 0.8
            }
            2 => -cell(x, y) * 0.6,
            4 => {
                // Quilting: puffy diamonds between stitched seams.
                let (u, v) = (x / S as f32 * 4.0, y / S as f32 * 4.0);
                let (a, b) = ((u + v).fract(), (u - v).rem_euclid(1.0));
                ((a * std::f32::consts::PI).sin() * (b * std::f32::consts::PI).sin()).sqrt()
            }
            3 => {
                // Knit: vertical ribs of little V stitches.
                let u = x / S as f32 * 10.0;
                let v = y / S as f32 * 14.0;
                let ridge = (u.fract() * std::f32::consts::PI).sin();
                ridge * 0.7 + ((v + (u.fract() - 0.5).abs() * 2.0).fract() * std::f32::consts::PI).sin() * 0.3
            }
            _ => weave(x, y),
        }
    };
    let strength = match kind {
        4 => 2.4,
        1 => 2.2,
        2 => 2.6,
        3 => 2.0,
        _ => 1.5,
    };
    build_normal(S, strength, h)
}

/// Tileable colour variation (multiplied over the garment colour): 10 leather
/// (mottled, with darker creases), 11 heathered cloth.
fn surface_albedo(kind: u8) -> Image {
    const S: u32 = 128;
    let mut data = Vec::with_capacity((S * S * 4) as usize);
    for y in 0..S {
        for x in 0..S {
            let (u, v) = (x as f32 / S as f32 * std::f32::consts::TAU, y as f32 / S as f32 * std::f32::consts::TAU);
            let p = Vec3::new(u.cos(), u.sin(), v.cos()) * 1.5 + Vec3::new(0.0, 0.0, v.sin() * 1.5);
            if kind == 13 {
                // Plating: a slightly different tone per panel, dark grimy seams.
                let (_, seam, id) = panels(x as f32 / S as f32, y as f32 / S as f32);
                let tone = 0.9 + crate::textures::hash3(id, 5, 5, 5) * 0.12;
                let grime = crate::textures::fbm3(Vec3::new(x as f32 * 0.05, y as f32 * 0.05, 1.0), 3, 9) * 0.08;
                let k = (tone - grime) * (1.0 - seam * 0.55);
                let c = (k.clamp(0.0, 1.0) * 255.0) as u8;
                data.extend_from_slice(&[c, c, c, 255]);
                continue;
            }
            if kind == 12 {
                // A readout: a waveform, bar graph, and lines of text-ish dashes.
                let (fx, fy) = (x as f32 / S as f32, y as f32 / S as f32);
                let wave = (0.3 + 0.12 * (fx * 25.0).sin() * (fx * 7.0).cos() - fy).abs() < 0.012;
                let bars = fy > 0.55 && fy < 0.95 && fx > 0.05 && fx < 0.45 && ((fx * 20.0).fract() < 0.6) && (0.95 - fy) < crate::textures::hash3((fx * 20.0) as i32, 3, 3, 3) * 0.4;
                let text = fx > 0.55 && fx < 0.95 && fy > 0.55 && ((fy * 14.0).fract() < 0.35) && crate::textures::hash3((fx * 30.0) as i32, (fy * 14.0) as i32, 1, 9) > 0.35;
                let frame = fx < 0.02 || fx > 0.98 || fy < 0.02 || fy > 0.98;
                let k = if wave || bars || text || frame { 1.0 } else { 0.06 };
                let c = (k * 255.0) as u8;
                data.extend_from_slice(&[c, c, c, 255]);
                continue;
            }
            let k = match kind {
                10 => {
                    let mottle = crate::textures::fbm3(p * 1.5, 4, 31);
                    let crease = (crate::textures::fbm3(p * Vec3::new(6.0, 1.0, 6.0), 3, 7) - 0.5).abs();
                    0.72 + mottle * 0.32 - if crease < 0.025 { 0.12 } else { 0.0 }
                }
                _ => {
                    let heather = crate::textures::fbm3(p * 9.0, 2, 5);
                    0.86 + heather * 0.18
                }
            };
            let c = (k.clamp(0.0, 1.0) * 255.0) as u8;
            data.extend_from_slice(&[c, c, c, 255]);
        }
    }
    let mut img = Image::new(Extent3d { width: S, height: S, depth_or_array_layers: 1 }, TextureDimension::D2, data, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::RENDER_WORLD);
    let mut sampler = ImageSamplerDescriptor::linear();
    sampler.address_mode_u = ImageAddressMode::Repeat;
    sampler.address_mode_v = ImageAddressMode::Repeat;
    img.sampler = ImageSampler::Descriptor(sampler);
    img
}

/// Segmented suit plating in one tile (u, v in 0..1): rows of different
/// heights, each split into a few panels. Returns (height 0..1, how close to a
/// seam 0..1, which panel).
fn panels(u: f32, v: f32) -> (f32, f32, i32) {
    const ROWS: [f32; 4] = [0.0, 0.3, 0.52, 0.78];
    let row = ROWS.iter().rposition(|r| v >= *r).unwrap_or(0);
    let (r0, r1) = (ROWS[row], if row + 1 < ROWS.len() { ROWS[row + 1] } else { 1.0 });
    let n = [2, 3, 2, 4][row];
    let shift = [0.0, 0.17, 0.4, 0.08][row];
    let uu = (u + shift).rem_euclid(1.0);
    let col = (uu * n as f32).floor();
    let (c0, c1) = (col / n as f32, (col + 1.0) / n as f32);
    // Distance to this panel's nearest edge (tile units).
    let d = (uu - c0).min(c1 - uu).min(v - r0).min(r1 - v);
    let groove = 0.006;
    let bevel = 0.03;
    let h = if d < groove { 0.0 } else { ((d - groove) / bevel).min(1.0).powf(0.7) };
    // Rivets near the corners of some panels.
    let id = row as i32 * 7 + col as i32;
    let mut h = h;
    if id % 3 == 0 {
        for (cu, cv) in [(c0 + 0.025, r0 + 0.025), (c1 - 0.025, r0 + 0.025), (c0 + 0.025, r1 - 0.025), (c1 - 0.025, r1 - 0.025)] {
            let dd = Vec2::new(uu - cu, v - cv).length();
            if dd < 0.008 {
                h += (1.0 - dd / 0.008) * 0.6;
            }
        }
    }
    (h, (1.0 - d / 0.02).clamp(0.0, 1.0), id)
}

fn weave(x: f32, y: f32) -> f32 {
    const S: f32 = 64.0;
    let (u, v) = (x / S * 8.0, y / S * 8.0);
    let over = ((u.floor() + v.floor()) as i32 & 1) == 0;
    let a = (u.fract() * std::f32::consts::PI).sin();
    let b = (v.fract() * std::f32::consts::PI).sin();
    if over { a * 0.6 + b * 0.25 } else { b * 0.6 + a * 0.25 }
}

fn build_normal(size: u32, strength: f32, h: impl Fn(f32, f32) -> f32) -> Image {
    let s = size as f32;
    let wrap = |x: f32| x.rem_euclid(s);
    let mut data = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let (xf, yf) = (x as f32, y as f32);
            let dx = h(wrap(xf + 1.0), yf) - h(wrap(xf - 1.0), yf);
            let dy = h(xf, wrap(yf + 1.0)) - h(xf, wrap(yf - 1.0));
            let n = Vec3::new(-dx * strength, -dy * strength, 1.0).normalize();
            data.extend_from_slice(&[((n.x * 0.5 + 0.5) * 255.0) as u8, ((n.y * 0.5 + 0.5) * 255.0) as u8, ((n.z * 0.5 + 0.5) * 255.0) as u8, 255]);
        }
    }
    let mut img = Image::new(Extent3d { width: size, height: size, depth_or_array_layers: 1 }, TextureDimension::D2, data, TextureFormat::Rgba8Unorm, RenderAssetUsages::RENDER_WORLD);
    let mut sampler = ImageSamplerDescriptor::linear();
    sampler.address_mode_u = ImageAddressMode::Repeat;
    sampler.address_mode_v = ImageAddressMode::Repeat;
    img.sampler = ImageSampler::Descriptor(sampler);
    img
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Joint positions in the bind pose that garments are cut against.
struct Fit {
    waist: f32,
    hip: f32,
    knee: f32,
    ankle: f32,
    neck: f32,
    shoulder_x: f32,
    elbow_x: f32,
    wrist_x: f32,
}

fn build(src: &Mesh, joints: &[String], rest: &[Vec3], g: Garment) -> Option<Mesh> {
    let baggy = matches!(g, Garment::HazTop | Garment::HazLegs);
    let g = match g {
        Garment::HazTop => Garment::EvaTop,
        Garment::HazLegs => Garment::EvaLegs,
        x => x,
    };
    let joint = |name: &str| joints.iter().position(|j| j == name).and_then(|i| rest.get(i).copied());
    let fit = Fit {
        waist: joint("spine_01")?.y,
        hip: joint("thigh_l")?.y,
        knee: joint("calf_l")?.y,
        ankle: joint("foot_l")?.y,
        neck: joint("neck_01")?.y,
        shoulder_x: joint("upperarm_l")?.x.abs(),
        elbow_x: joint("lowerarm_l")?.x.abs(),
        wrist_x: joint("hand_l")?.x.abs(),
    };
    let Some(VertexAttributeValues::Float32x3(pos)) = src.attribute(Mesh::ATTRIBUTE_POSITION) else { return None };
    let Some(VertexAttributeValues::Float32x3(nrm)) = src.attribute(Mesh::ATTRIBUTE_NORMAL) else { return None };
    let Some(VertexAttributeValues::Float32x2(uv)) = src.attribute(Mesh::ATTRIBUTE_UV_0) else { return None };
    let Some(VertexAttributeValues::Uint16x4(ji)) = src.attribute(Mesh::ATTRIBUTE_JOINT_INDEX) else { return None };
    let Some(VertexAttributeValues::Float32x4(jw)) = src.attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT) else { return None };
    let idx: Vec<usize> = src.indices()?.iter().collect();
    if matches!(g, Garment::CoatSkirt | Garment::RobeSkirt) {
        return Some(skirt(pos, joints, &fit, g));
    }
    if let Garment::Boot(kind, part) = g {
        return boot(pos, ji, jw, joints, rest, &fit, kind, part);
    }
    if let Garment::Part(part) = g {
        return rigid_part(pos, ji, jw, joints, &fit, part);
    }
    if matches!(g, Garment::Patch(_) | Garment::Armor(..) | Garment::ArmorLights(_)) {
        return detail(pos, ji, jw, joints, rest, &fit, g);
    }
    let n = pos.len();
    let bone = |v: usize| {
        let (mut best, mut w) = (0usize, -1.0f32);
        for k in 0..4 {
            if jw[v][k] > w {
                w = jw[v][k];
                best = ji[v][k] as usize;
            }
        }
        joints.get(best).map(|s| s.as_str()).unwrap_or("")
    };
    let p = |v: usize| Vec3::from(pos[v]);
    // Which vertices the garment covers.
    let legs = |v: usize| {
        let b = bone(v);
        let y = p(v).y;
        (b.starts_with("thigh") || b.starts_with("calf") || b == "pelvis" || (b == "spine_01" && y < fit.waist + 0.06)) && y > fit.ankle + 0.1 && y < fit.waist + 0.06
    };
    let sleeve_end = match g {
        Garment::ShortShirt => fit.shoulder_x + (fit.elbow_x - fit.shoulder_x) * 0.55,
        Garment::Vest => 0.0,
        Garment::RobeTop => fit.wrist_x - 0.02,
        _ => fit.wrist_x - 0.045,
    };
    let torso = |v: usize| {
        let b = bone(v);
        let q = p(v);
        let body = b.starts_with("spine") || b.starts_with("clavicle") || (b == "pelvis" && q.y > fit.waist - 0.1) || (b == "neck_01" && q.y < fit.neck + 0.015);
        let arm = (b.starts_with("upperarm") || b.starts_with("lowerarm")) && q.x.abs() < sleeve_end;
        // A vest stops at the shoulder.
        let vest_ok = g != Garment::Vest || q.x.abs() < fit.shoulder_x - 0.01;
        // Everything on the shoulders and trunk, whatever its height (the
        // trapezius rises above the neck joint); only the neck itself has a
        // collar line.
        (body || arm) && vest_ok && (b != "neck_01" || q.y < fit.neck + 0.015)
    };
    let feet = |v: usize| {
        let b = bone(v);
        b.starts_with("foot") || b.starts_with("ball") || (b.starts_with("calf") && p(v).y < fit.ankle + 0.17)
    };
    let high = |v: usize| {
        let b = bone(v);
        b.starts_with("foot") || b.starts_with("ball") || (b.starts_with("calf") && p(v).y < fit.knee - 0.05)
    };
    let hands = |v: usize| {
        let b = bone(v);
        ["hand", "index", "middle", "ring", "pinky", "thumb"].iter().any(|f| b.starts_with(f)) || (b.starts_with("lowerarm") && p(v).x.abs() > fit.wrist_x - 0.05)
    };
    let stripe = |v: usize| {
        let n = Vec3::from(nrm[v]);
        legs(v) && p(v).y < fit.hip - 0.02 && p(v).y > fit.knee - 0.1 && n.x * p(v).x.signum() > 0.96
    };
    let shoulder_y = joint("upperarm_l")?.y;
    let plate = |v: usize, pl: Plate| -> bool {
        let b = bone(v);
        let q = p(v);
        let n = Vec3::from(nrm[v]);
        let ax = q.x.abs();
        match pl {
            Plate::Chest => (b.starts_with("spine_02") || b.starts_with("spine_03") || (b.starts_with("clavicle") && ax < fit.shoulder_x - 0.03)) && q.y > fit.waist + 0.1 && q.y < fit.neck - 0.04 && ax < fit.shoulder_x - 0.02,
            Plate::Pauldrons => (b.starts_with("clavicle") || b.starts_with("upperarm")) && ax > fit.shoulder_x - 0.09 && ax < fit.shoulder_x + 0.13 && q.y > shoulder_y - 0.07,
            Plate::Bracers => b.starts_with("lowerarm") && ax > fit.elbow_x + 0.05 && ax < fit.wrist_x - 0.04,
            Plate::Thighs => b.starts_with("thigh") && q.y < fit.hip - 0.08 && q.y > fit.knee + 0.1 && (n.z > -0.1 || n.x * q.x.signum() > 0.5),
            Plate::Knees => (b.starts_with("calf") || b.starts_with("thigh")) && (q.y - fit.knee).abs() < 0.065 && n.z > 0.25,
            Plate::Shins => b.starts_with("calf") && q.y < fit.knee - 0.06 && q.y > fit.ankle + 0.13 && n.z > -0.35,
            Plate::Belt => (b == "pelvis" || b.starts_with("spine_01")) && (q.y - (fit.waist - 0.01)).abs() < 0.035,
        }
    };
    let body_bone = |b: &str| b.starts_with("spine") || b.starts_with("clavicle") || b == "pelvis";
    let sx = fit.shoulder_x;
    let patch = |v: usize, pk: Patch| -> bool {
        let b = bone(v);
        let q = p(v);
        let n = Vec3::from(nrm[v]);
        let ax = q.x.abs();
        let arm = b.starts_with("upperarm") || b.starts_with("lowerarm");
        match pk {
            Patch::ChestPockets => body_bone(b) && n.z > 0.5 && ax > 0.3 * sx && ax < 0.72 * sx && q.y > fit.neck - 0.26 && q.y < fit.neck - 0.13,
            Patch::ThighPockets => b.starts_with("thigh") && n.x * q.x.signum() > 0.5 && q.y > fit.knee + 0.08 && q.y < fit.knee + (fit.hip - fit.knee) * 0.6,
            Patch::KneePads => (b.starts_with("calf") || b.starts_with("thigh")) && (q.y - fit.knee).abs() < 0.075 && n.z > 0.15,
            Patch::Harness => {
                (body_bone(b) && (ax - 0.42 * sx).abs() < 0.022 && q.y > fit.waist - 0.02 && q.y < fit.neck + 0.01)
                    || (body_bone(b) && (q.y - (fit.waist + 0.01)).abs() < 0.022)
                    || (body_bone(b) && n.z > 0.3 && (q.y - (fit.neck - 0.24)).abs() < 0.016 && ax < 0.42 * sx)
                    || (b.starts_with("thigh") && (q.y - (fit.hip - 0.13)).abs() < 0.02)
            }
            Patch::Reflective => {
                (arm && ((ax - (fit.elbow_x - 0.07)).abs() < 0.016 || (ax - (fit.elbow_x + 0.09)).abs() < 0.016))
                    || (legs(v) && ((q.y - (fit.knee - 0.16)).abs() < 0.018 || (q.y - (fit.knee + 0.15)).abs() < 0.018))
            }
            Patch::Zipper => body_bone(b) && q.x.abs() < 0.011 && n.z > 0.5 && q.y > fit.waist - 0.05 && q.y < fit.neck - 0.005,
            Patch::ShoulderBoards => (b.starts_with("clavicle") || b.starts_with("upperarm")) && n.y > 0.5 && ax > sx - 0.09 && ax < sx + 0.06,
            Patch::Belt => (b == "pelvis" || b.starts_with("spine_01")) && (q.y - (fit.waist - 0.01)).abs() < 0.028,
            Patch::Backpack => b.starts_with("spine") && n.z < -0.3 && ax < 0.6 * sx + 0.02 && q.y > fit.waist + 0.07 && q.y < fit.neck - 0.07,
            Patch::PackStraps => body_bone(b) && (ax - 0.4 * sx).abs() < 0.02 && n.z > -0.3 && q.y > fit.neck - 0.32 && q.y < fit.neck + 0.02,
            // (Built procedurally in `detail`.)
            _ => false,
        }
    };
    let covers = |v: usize| match g {
        Garment::Patch(pk) => patch(v, pk),
        Garment::Armor(pl, _) => plate(v, pl),
        Garment::Trousers | Garment::Breeches | Garment::EvaLegs => legs(v) && (g != Garment::Breeches || p(v).y > fit.knee - 0.22),
        Garment::Boots => feet(v),
        Garment::HighBoots => high(v),
        Garment::Gloves => hands(v),
        Garment::Stripe => stripe(v),
        Garment::Hood => {
            let b = bone(v);
            let q = p(v);
            b.starts_with("neck") || (b == "Head" && q.y < fit.neck + HOOD_TOP) || ((b.starts_with("spine") || b.starts_with("clavicle")) && q.y > fit.neck - 0.05 && q.x.abs() < 0.11)
        }
        _ => torso(v),
    };
    // How far each point stands off the skin.
    let thick = |v: usize| -> f32 {
        let q = p(v);
        let ax = q.x.abs();
        let along_arm = smoothstep(fit.shoulder_x, sleeve_end.max(fit.shoulder_x + 0.01), ax);
        match g {
            Garment::Trousers => {
                // Roomy, and flaring from the knee down over the boot.
                let flare = smoothstep(fit.knee + 0.1, fit.ankle + 0.1, q.y);
                0.014 + flare * 0.03 + smoothstep(fit.hip - 0.25, fit.hip, q.y) * 0.006
            }
            Garment::Shirt | Garment::ShortShirt | Garment::SuitTop | Garment::WorkTop => {
                // Blousing a little at the belt, loose at the cuff.
                let belly = smoothstep(fit.waist + 0.3, fit.waist + 0.05, q.y) * 0.012;
                0.012 + belly + along_arm * 0.012
            }
            // Bulky pressure suit: thick everywhere, more so at the joints.
            Garment::EvaTop if baggy => 0.045 + along_arm * 0.02 + smoothstep(fit.waist + 0.3, fit.waist, q.y) * 0.02,
            Garment::EvaLegs if baggy => 0.045 + smoothstep(fit.knee + 0.1, fit.ankle + 0.1, q.y) * 0.025,
            Garment::EvaTop => 0.032 + along_arm * 0.016 + smoothstep(fit.waist + 0.25, fit.waist + 0.05, q.y) * 0.01,
            Garment::EvaLegs => 0.03 + smoothstep(fit.knee + 0.1, fit.ankle + 0.1, q.y) * 0.02 + smoothstep(fit.hip - 0.25, fit.hip, q.y) * 0.008,
            Garment::Jacket | Garment::Tunic => 0.034 + along_arm * 0.012 + smoothstep(fit.neck - 0.12, fit.neck - 0.02, q.y) * 0.008,
            Garment::Vest => 0.044,
            // Leather: snug, a thicker sole.
            Garment::Gloves => 0.004,
            Garment::Patch(pk) => {
                // Over whatever's under it (trousers on the legs; shirt, vest
                // or jacket on the body).
                let leg_under = 0.016 + smoothstep(fit.knee + 0.1, fit.ankle + 0.1, q.y) * 0.03;
                let arm_under = 0.012 + along_arm * 0.014;
                let on_leg = legs(v);
                let arm = bone(v).starts_with("upperarm") || bone(v).starts_with("lowerarm");
                match pk {
                    Patch::ChestPockets => 0.042,
                    Patch::ThighPockets => leg_under + 0.012,
                    Patch::KneePads => leg_under + 0.02,
                    Patch::Harness => if on_leg { leg_under + 0.012 } else { 0.045 },
                    Patch::Reflective => if on_leg { leg_under + 0.008 } else if arm { arm_under + 0.008 } else { 0.03 },
                    Patch::Zipper => 0.03,
                    Patch::ShoulderBoards => 0.05,
                    Patch::Belt => 0.042,
                    Patch::Backpack => 0.1,
                    Patch::PackStraps => 0.048,
                    _ => 0.05,
                }
            }
            Garment::Armor(pl, st) => {
                let base = match pl {
                    Plate::Chest => 0.048,
                    Plate::Pauldrons => 0.055,
                    Plate::Bracers => 0.04,
                    Plate::Thighs => 0.042,
                    Plate::Knees => 0.06,
                    Plate::Shins => 0.055,
                    Plate::Belt => 0.045,
                };
                base + if st == Style::Blocky { 0.01 } else { 0.0 }
            }
            Garment::Breeches => 0.016 + smoothstep(fit.hip - 0.25, fit.hip, q.y) * 0.008,
            Garment::Stripe => 0.022 + smoothstep(fit.knee + 0.1, fit.ankle + 0.1, q.y) * 0.03,
            // Thin where it tucks under the suit's collar, thicker up the neck.
            Garment::Hood => 0.002 + smoothstep(fit.neck - 0.02, fit.neck + 0.025, q.y) * 0.014,
            Garment::HighBoots => 0.02 + smoothstep(fit.knee - 0.3, fit.knee - 0.08, q.y) * 0.01,
            Garment::Boots => 0.012 + smoothstep(fit.ankle - 0.03, fit.ankle - 0.08, q.y) * 0.008 + if bone(v).starts_with("ball") { 0.012 } else { 0.0 },
            Garment::RobeTop => 0.022 + along_arm * along_arm * 0.07,
            _ => 0.02,
        }
    };
    // Weld split vertices (UV seams) so the garment doesn't tear along them.
    let mut group = vec![0usize; n];
    let mut weld: HashMap<[i32; 3], usize> = HashMap::new();
    let mut gpos: Vec<Vec3> = Vec::new();
    let mut gnrm: Vec<Vec3> = Vec::new();
    for v in 0..n {
        let k = [(pos[v][0] * 1e4) as i32, (pos[v][1] * 1e4) as i32, (pos[v][2] * 1e4) as i32];
        let id = *weld.entry(k).or_insert_with(|| {
            gpos.push(Vec3::from(pos[v]));
            gnrm.push(Vec3::ZERO);
            gpos.len() - 1
        });
        group[v] = id;
        gnrm[id] += Vec3::from(nrm[v]);
    }
    for nn in &mut gnrm {
        *nn = nn.normalize_or(Vec3::Y);
    }
    let ng = gpos.len();
    // The covered triangles, and who neighbours whom.
    let tris: Vec<[usize; 3]> = idx.chunks_exact(3).filter(|t| t.iter().all(|v| covers(*v))).map(|t| [t[0], t[1], t[2]]).collect();
    if tris.is_empty() {
        return None;
    }
    let mut nbr: Vec<Vec<usize>> = vec![Vec::new(); ng];
    let mut edges: HashMap<(usize, usize), u32> = HashMap::new();
    for t in &tris {
        for k in 0..3 {
            let (a, b) = (group[t[k]], group[t[(k + 1) % 3]]);
            if !nbr[a].contains(&b) {
                nbr[a].push(b);
                nbr[b].push(a);
            }
            *edges.entry((a.min(b), a.max(b))).or_insert(0) += 1;
        }
    }
    // Hem: groups on an edge only one covered triangle uses.
    let mut hem = vec![false; ng];
    for ((a, b), c) in &edges {
        if *c == 1 {
            hem[*a] = true;
            hem[*b] = true;
        }
    }
    let mut want = vec![0.0f32; ng];
    for v in 0..n {
        want[group[v]] = thick(v);
    }
    // Out from the skin, then smoothed (fabric bridges the hollows), never
    // sinking back below most of its thickness.
    let mut q: Vec<Vec3> = (0..ng).map(|i| gpos[i] + gnrm[i] * want[i]).collect();
    // Boots get far more: a toe box, not toes.
    let passes = match g {
        Garment::Boots | Garment::HighBoots => 18,
        Garment::Gloves | Garment::Stripe => 1,
        // Plates are rigid: no muscle shows through at all.
        Garment::Armor(..) => 16,
        Garment::Patch(Patch::Backpack) => 20,
        Garment::Patch(_) => 4,
        _ => 6,
    };
    for _ in 0..passes {
        let prev = q.clone();
        for i in 0..ng {
            if nbr[i].is_empty() {
                continue;
            }
            // Edges stay put (otherwise a patch shrinks in on itself).
            if hem[i] {
                continue;
            }
            let avg = nbr[i].iter().map(|j| prev[*j]).sum::<Vec3>() / nbr[i].len() as f32;
            q[i] = prev[i].lerp(avg, 0.55);
            let d = (q[i] - gpos[i]).dot(gnrm[i]);
            let floor = want[i] * 0.75;
            if d < floor {
                q[i] += gnrm[i] * (floor - d);
            }
        }
    }
    if matches!(g, Garment::Boots | Garment::HighBoots) {
        // A flat sole just under the foot.
        let sole = (0..ng).filter(|i| !nbr[*i].is_empty()).map(|i| gpos[i].y).fold(f32::MAX, f32::min) - 0.012;
        for i in 0..ng {
            if !nbr[i].is_empty() && q[i].y < sole + 0.02 {
                q[i].y = sole;
            }
        }
    }
    for i in 0..ng {
        let at = gpos[i];
        // A rolled, slightly thicker hem.
        if hem[i] {
            q[i] += gnrm[i] * 0.005;
        }
        // Folds: bunching at the inside of elbows and knees, creases at the waist.
        let ax = at.x.abs();
        let elbow = (1.0 - ((ax - fit.elbow_x) / 0.07).abs()).max(0.0);
        let knee = if matches!(g, Garment::Trousers | Garment::Breeches) { (1.0 - ((at.y - fit.knee) / 0.08).abs()).max(0.0) } else { 0.0 };
        let ankle = if g == Garment::Trousers { smoothstep(fit.ankle + 0.3, fit.ankle + 0.12, at.y) } else { 0.0 };
        let wave = (at.y * 90.0 + at.x * 13.0 + at.z * 7.0).sin();
        let wave2 = (ax * 80.0 + at.z * 21.0).sin();
        q[i] += gnrm[i] * (0.004 * knee * wave + 0.004 * elbow * wave2 + 0.006 * ankle * wave);
    }
    // Space-suit shells: segmented like the muscles beneath (pectorals, a grid
    // of abdominal plates, obliques, back, deltoids, biceps, triceps, forearms,
    // quads, hamstrings, kneecaps, shins, calves), with recessed seams where
    // segments meet and each segment a touch proud.
    let mut shade = vec![1.0f32; ng];
    if matches!(g, Garment::SuitTop | Garment::Breeches | Garment::EvaTop | Garment::EvaLegs) {
        let mut rep_v = vec![usize::MAX; ng];
        for v in 0..n {
            rep_v[group[v]] = v;
        }
        let sx = fit.shoulder_x;
        let seg = |v: usize| -> i32 {
            let b = bone(v);
            let q = p(v);
            let nn = Vec3::from(nrm[v]);
            let ax = q.x.abs();
            let s = (q.x >= 0.0) as i32;
            let outer = nn.x * q.x.signum() > 0.6;
            if b.starts_with("upperarm") {
                return if ax < sx + 0.07 { 100 + s } else if nn.z >= 0.0 { 110 + s } else { 112 + s };
            }
            if b.starts_with("lowerarm") {
                return if ax > fit.wrist_x - 0.07 { 124 + s } else if nn.z >= 0.0 || nn.y > 0.4 { 120 + s } else { 122 + s };
            }
            if b.starts_with("thigh") || b.starts_with("calf") {
                if (q.y - fit.knee).abs() < 0.05 && nn.z > 0.2 {
                    return 220 + s;
                }
                if b.starts_with("calf") {
                    return if nn.z > 0.2 { 230 + s } else { 232 + s };
                }
                return if q.y > fit.hip - 0.08 { 200 + s } else if outer { 212 + s } else if nn.z > 0.3 { 210 + s } else { 214 + s };
            }
            if b == "pelvis" && q.y < fit.waist - 0.02 {
                return if nn.z > 0.3 { 50 } else if nn.z < -0.3 { 52 + s } else { 54 + s };
            }
            if b.starts_with("clavicle") || (ax > sx - 0.05 && q.y > fit.neck - 0.12) {
                return 100 + s;
            }
            if nn.z > 0.3 {
                let pec_line = fit.neck - 0.25 + 0.15 * (ax / sx).powi(2);
                if q.y > pec_line {
                    return 10 + s;
                }
                if ax > 0.105 {
                    return 20 + s;
                }
                let row = ((fit.neck - 0.25 - q.y) / 0.075).floor().clamp(0.0, 3.0) as i32;
                return 30 + row * 2 + s;
            }
            if nn.z < -0.3 {
                return if q.y > fit.neck - 0.2 { 40 + s } else if q.y > fit.waist + 0.1 { 42 + s } else { 44 };
            }
            20 + s
        };
        let segs: Vec<i32> = (0..ng).map(|i| if rep_v[i] == usize::MAX { -1 } else { seg(rep_v[i]) }).collect();
        let seam: Vec<bool> = (0..ng).map(|i| nbr[i].iter().any(|j| segs[*j] != segs[i])).collect();
        // Each segment flattens into its own rigid plate: smoothed only
        // against neighbours in the same segment.
        for _ in 0..6 {
            let prev = q.clone();
            for i in 0..ng {
                let same: Vec<usize> = nbr[i].iter().copied().filter(|j| segs[*j] == segs[i]).collect();
                if same.len() < 2 {
                    continue;
                }
                let avg = same.iter().map(|j| prev[*j]).sum::<Vec3>() / same.len() as f32;
                q[i] = prev[i].lerp(avg, 0.5);
                let d = (q[i] - gpos[i]).dot(gnrm[i]);
                if d < want[i] * 0.8 {
                    q[i] += gnrm[i] * (want[i] * 0.8 - d);
                }
            }
        }
        let near: Vec<bool> = (0..ng).map(|i| !seam[i] && nbr[i].iter().any(|j| seam[*j])).collect();
        for i in 0..ng {
            if nbr[i].is_empty() {
                continue;
            }
            // Deep seams between plates, plates standing proud.
            let (dent, sh) = if seam[i] { (0.0045, 0.72) } else if near[i] { (0.0015, 0.9) } else { (-0.003, 1.0) };
            q[i] -= gnrm[i] * dent;
            shade[i] = sh;
        }
    }
    // Fabric detail: compression wrinkles at elbows, knees, waist and armpits,
    // quilted padding lines on flight-suit chests and thighs, and a fine
    // all-over crumple. Grooves shade a little darker.
    let fabric = matches!(g, Garment::SuitTop | Garment::Breeches | Garment::Trousers | Garment::Shirt | Garment::ShortShirt | Garment::WorkTop | Garment::EvaTop | Garment::EvaLegs | Garment::Jacket);
    if fabric {
        let shoulder_y = joint("upperarm_l").map(|j| j.y).unwrap_or(fit.neck - 0.07);
        let quilted = matches!(g, Garment::SuitTop | Garment::Breeches | Garment::EvaTop | Garment::EvaLegs);
        for i in 0..ng {
            if nbr[i].is_empty() {
                continue;
            }
            let at = gpos[i];
            let nn = gnrm[i];
            let ax = at.x.abs();
            let tri = |m: f32| m.max(0.0);
            let elbow = tri(1.0 - ((ax - fit.elbow_x) / 0.09).abs());
            let round_arm = at.z.atan2(at.y - shoulder_y);
            let e = elbow * (ax * 150.0 + 2.0 * (round_arm * 2.0).sin()).sin();
            let knee = tri(1.0 - ((at.y - fit.knee) / 0.1).abs()) * if ax < 0.25 { 1.0 } else { 0.0 };
            let round_leg = at.z.atan2(at.x - at.x.signum() * 0.11);
            let k = knee * (at.y * 160.0 + 2.0 * (round_leg * 2.0).sin()).sin();
            let waist = tri(1.0 - ((at.y - fit.waist) / 0.07).abs()) * if ax < fit.shoulder_x - 0.03 { 1.0 } else { 0.0 };
            let w = waist * (at.y * 170.0 + 1.5 * (at.x * 30.0).sin()).sin();
            let pit = tri(1.0 - Vec2::new(ax - (fit.shoulder_x - 0.05), at.y - (shoulder_y - 0.08)).length() / 0.08);
            let pw = pit * ((at.y - ax) * 140.0).sin();
            let ankle = if matches!(g, Garment::Trousers | Garment::EvaLegs) { tri(1.0 - (at.y - (fit.ankle + 0.18)) / 0.12) * if at.y < fit.ankle + 0.3 { 1.0 } else { 0.0 } } else { 0.0 };
            let a = ankle * (at.y * 120.0 + 2.0 * (round_leg * 3.0).sin()).sin();
            let crumple = crate::textures::fbm3(at * 38.0, 2, 77) - 0.5;
            // Quilting: horizontal padded channels across chest sides and thighs.
            let mut quilt = 0.0;
            if quilted {
                let chest = at.y > fit.waist + 0.05 && at.y < fit.neck - 0.08 && ax > 0.045 && ax < fit.shoulder_x - 0.02 && nn.z > 0.2;
                let thigh = at.y > fit.knee + 0.1 && at.y < fit.hip - 0.1 && nn.z > 0.1 && ax < 0.25;
                if chest || thigh {
                    let f = (at.y / 0.03).fract();
                    quilt = if (f - 0.5).abs() > 0.38 { -1.0 } else { 0.25 };
                }
            }
            let _ = pw;
            let disp = 0.0032 * (e + k) + 0.0024 * w + 0.003 * a + 0.0014 * crumple + 0.0022 * quilt;
            q[i] += nn * disp;
            // Only a hint of shading: on a coarse mesh more reads as black triangles.
            shade[i] = (shade[i] * (1.0 + disp * 15.0)).clamp(0.85, 1.04);
        }
    }
    // Segmented plates: bands with gaps, each lame standing a little proud of
    // the next so they overlap like real lamellar armour.
    let band = |at: Vec3| -> f32 {
        match g {
            Garment::Armor(Plate::Pauldrons | Plate::Bracers, _) => at.x.abs() / 0.045,
            Garment::Armor(..) => at.y / 0.05,
            _ => 0.0,
        }
    };
    let tris: Vec<[usize; 3]> = if matches!(g, Garment::Armor(_, Style::Segmented)) {
        for i in 0..ng {
            q[i] += gnrm[i] * 0.008 * band(gpos[i]).fract();
        }
        tris.into_iter().filter(|t| band((gpos[group[t[0]]] + gpos[group[t[1]]] + gpos[group[t[2]]]) / 3.0).fract() < 0.8).collect()
    } else {
        tris
    };
    // Normals from the new surface.
    let mut fn_: Vec<Vec3> = vec![Vec3::ZERO; ng];
    for t in &tris {
        let (a, b, c) = (group[t[0]], group[t[1]], group[t[2]]);
        let f = (q[b] - q[a]).cross(q[c] - q[a]);
        fn_[a] += f;
        fn_[b] += f;
        fn_[c] += f;
    }
    // Blocky plates are flat-shaded: every triangle its own facet.
    let faceted = matches!(g, Garment::Armor(_, Style::Blocky));
    let (mut op, mut on, mut ou, mut oj, mut ow, mut oi): (Vec<[f32; 3]>, Vec<[f32; 3]>, Vec<[f32; 2]>, Vec<[u16; 4]>, Vec<[f32; 4]>, Vec<u32>) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut oc: Vec<[f32; 4]> = Vec::new();
    let mut remap = vec![u32::MAX; n];
    for t in &tris {
        let face = (q[group[t[1]]] - q[group[t[0]]]).cross(q[group[t[2]]] - q[group[t[0]]]).normalize_or(Vec3::Y);
        for &v in t {
            if faceted || remap[v] == u32::MAX {
                let gi = group[v];
                op.push(q[gi].to_array());
                oc.push([shade[gi], shade[gi], shade[gi], 1.0]);
                on.push(if faceted { face.to_array() } else { fn_[gi].normalize_or(gnrm[gi]).to_array() });
                ou.push(uv[v]);
                oj.push(ji[v]);
                ow.push(jw[v]);
                if !faceted {
                    remap[v] = (op.len() - 1) as u32;
                }
            }
            oi.push(if faceted { (op.len() - 1) as u32 } else { remap[v] });
        }
    }
    // Plates and patches have real thickness: walls down from every open
    // edge toward the clothes beneath, so they read as solid pieces.
    if matches!(g, Garment::Armor(..) | Garment::Patch(_)) {
        let mut count: HashMap<(usize, usize), u32> = HashMap::new();
        for t in &tris {
            for k in 0..3 {
                let (a, b) = (group[t[k]], group[t[(k + 1) % 3]]);
                *count.entry((a.min(b), a.max(b))).or_insert(0) += 1;
            }
        }
        let mut rep_vert = vec![usize::MAX; ng];
        for t in &tris {
            for &v in t {
                rep_vert[group[v]] = v;
            }
        }
        for t in &tris {
            for k in 0..3 {
                let (va, vb) = (t[k], t[(k + 1) % 3]);
                let (a, b) = (group[va], group[vb]);
                if count[&(a.min(b), a.max(b))] != 1 {
                    continue;
                }
                let inner = |i: usize| gpos[i] + gnrm[i] * (want[i] * 0.4);
                let quad = [q[a], q[b], inner(b), inner(a)];
                let nrm_w = (quad[1] - quad[0]).cross(quad[3] - quad[0]).normalize_or(Vec3::Y).to_array();
                let base = op.len() as u32;
                for (corner, src_v) in quad.iter().zip([va, vb, vb, va]) {
                    op.push(corner.to_array());
                    on.push(nrm_w);
                    ou.push(uv[src_v]);
                    oj.push(ji[src_v]);
                    ow.push(jw[src_v]);
                }
                let _ = &rep_vert;
                oi.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
            }
        }
    }
    oc.resize(op.len(), [1.0; 4]);
    Some(
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, oc)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, op)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, on)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, ou)
            .with_inserted_attribute(Mesh::ATTRIBUTE_JOINT_INDEX, VertexAttributeValues::Uint16x4(oj))
            .with_inserted_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT, ow)
            .with_inserted_indices(Indices::U32(oi)),
    )
}

/// Small rigid pieces, each riding the skin of the body point it sits on
/// (it copies that vertex's bone weights): buttons, a stand collar, boxes.
fn rigid_part(pos: &[[f32; 3]], ji: &[[u16; 4]], jw: &[[f32; 4]], joints: &[String], fit: &Fit, part: Part) -> Option<Mesh> {
    let dominant = |v: usize| {
        let (mut b, mut w) = (0usize, -1.0f32);
        for k in 0..4 {
            if jw[v][k] > w {
                w = jw[v][k];
                b = ji[v][k] as usize;
            }
        }
        joints.get(b).map(|s| s.as_str()).unwrap_or("")
    };
    let body: Vec<usize> = (0..pos.len()).filter(|v| {
        let b = dominant(*v);
        b.starts_with("spine") || b.starts_with("clavicle") || b == "pelvis" || b.starts_with("neck")
    }).collect();
    let near = |p: Vec3| -> usize { *body.iter().min_by(|a, b| Vec3::from(pos[**a]).distance_squared(p).total_cmp(&Vec3::from(pos[**b]).distance_squared(p))).unwrap_or(&0) };
    let skin_at = |p: Vec3| -> ([u16; 4], [f32; 4]) { let v = near(p); (ji[v], jw[v]) };
    // The body's front (or back) surface at (x, y).
    let surface = |x: f32, y: f32, front: bool| -> f32 {
        let zs = body.iter().map(|v| Vec3::from(pos[*v])).filter(|p| (p.x - x).abs() < 0.03 && (p.y - y).abs() < 0.03).map(|p| p.z);
        if front { zs.fold(-1.0, f32::max) } else { zs.fold(1.0, f32::min) }
    };
    let mut buf = Buf::default();
    let cube = |buf: &mut Buf, c: Vec3, h: Vec3| {
        let sk = skin_at(c - Vec3::Z * c.z.signum() * 0.05);
        buf.cube(c, h, &move |_| sk);
    };
    match part {
        Part::Collar => {
            let neck: Vec<Vec3> = (0..pos.len()).filter(|v| dominant(*v).starts_with("neck") || dominant(*v).starts_with("spine_03")).map(|v| Vec3::from(pos[v])).collect();
            let ring = |y: f32, grow: f32| -> Option<Vec<Vec3>> {
                let band: Vec<&Vec3> = neck.iter().filter(|p| (p.y - y).abs() < 0.02 && p.x.abs() < 0.09).collect();
                if band.is_empty() {
                    return None;
                }
                let (xl, xh) = (band.iter().map(|p| p.x).fold(f32::MAX, f32::min), band.iter().map(|p| p.x).fold(f32::MIN, f32::max));
                let (zl, zh) = (band.iter().map(|p| p.z).fold(f32::MAX, f32::min), band.iter().map(|p| p.z).fold(f32::MIN, f32::max));
                let (cx, cz, rx, rz) = ((xl + xh) * 0.5, (zl + zh) * 0.5, (xh - xl) * 0.5 + grow, (zh - zl) * 0.5 + grow);
                Some((0..20).map(|k| { let a = k as f32 / 20.0 * std::f32::consts::TAU; Vec3::new(cx + a.cos() * rx, y, cz + a.sin() * rz) }).collect())
            };
            let rings: Vec<Vec<Vec3>> = [(fit.neck - 0.035, 0.03), (fit.neck + 0.0, 0.022), (fit.neck + 0.035, 0.024)].iter().filter_map(|(y, gr)| ring(*y, *gr)).collect();
            if rings.len() > 1 {
                buf.loft(&rings, (false, false), &|p| skin_at(p));
            }
        }
        Part::Buttons => {
            for x in [-0.042f32, 0.042] {
                for k in 0..5 {
                    let y = fit.waist + 0.1 + k as f32 * (fit.neck - 0.14 - fit.waist - 0.1) / 4.0;
                    let z = surface(x, y, true) + 0.036;
                    cube(&mut buf, Vec3::new(x, y, z), Vec3::splat(0.008));
                }
            }
        }
        Part::ChestBox => {
            let y = fit.neck - 0.2;
            cube(&mut buf, Vec3::new(0.0, y, surface(0.0, y, true) + 0.06), Vec3::new(0.06, 0.04, 0.02));
        }
        Part::ChestLights => {
            let y = fit.neck - 0.2;
            let z = surface(0.0, y, true) + 0.082;
            for x in [-0.03f32, 0.0, 0.03] {
                cube(&mut buf, Vec3::new(x, y + 0.015, z), Vec3::new(0.006, 0.004, 0.002));
            }
        }
        Part::Pouches => {
            let y = fit.waist - 0.04;
            for x in [-0.13f32, -0.05, 0.05, 0.13] {
                cube(&mut buf, Vec3::new(x, y, surface(x, y, true) + 0.055), Vec3::new(0.03, 0.04, 0.022));
            }
        }
        Part::Radio => {
            let (x, y) = (0.1, fit.neck - 0.08);
            let z = surface(x, y, true) + 0.058;
            cube(&mut buf, Vec3::new(x, y, z), Vec3::new(0.022, 0.035, 0.014));
            cube(&mut buf, Vec3::new(x + 0.012, y + 0.065, z), Vec3::new(0.003, 0.035, 0.003));
        }
        Part::PackPockets => {
            let yb = fit.waist + 0.16;
            for x in [-0.09f32, 0.09] {
                cube(&mut buf, Vec3::new(x, yb, surface(x, yb, false) - 0.125), Vec3::new(0.035, 0.05, 0.028));
            }
            let yt = fit.neck - 0.15;
            cube(&mut buf, Vec3::new(0.0, yt, surface(0.0, yt, false) - 0.075), Vec3::new(0.11, 0.022, 0.055));
        }
        Part::Lamp(m) => {
            let (x, dy, off) = m.spot();
            let y = fit.neck - dy;
            cube(&mut buf, Vec3::new(x, y, surface(x, y, true) + off), Vec3::new(0.028, 0.024, 0.03));
        }
        Part::LampLens(m) => {
            let (x, dy, off) = m.spot();
            let y = fit.neck - dy;
            cube(&mut buf, Vec3::new(x, y, surface(x, y, true) + off + 0.031), Vec3::new(0.018, 0.016, 0.002));
        }
        Part::NeckSeal => {
            // A rubber neck dam: wide where it rests on the shoulders (inside
            // the collar), narrowing up the neck and into the helmet ring, so
            // nothing shows between suit and helmet. Bottom rides the chest,
            // middle the neck, top the head.
            let ji_of = |n: &str| joints.iter().position(|j| j == n).unwrap_or(0) as u16;
            let (chest, neck_j, head) = (ji_of("spine_03"), ji_of("neck_01"), ji_of("Head"));
            let neck_pts: Vec<Vec3> = (0..pos.len()).filter(|v| dominant(*v).starts_with("neck")).map(|v| Vec3::from(pos[v])).collect();
            let cz = if neck_pts.is_empty() { -0.02 } else { neck_pts.iter().map(|p| p.z).sum::<f32>() / neck_pts.len() as f32 };
            let rings: Vec<Vec<Vec3>> = [(-0.07f32, 0.16f32, 0.13f32), (-0.035, 0.125, 0.105), (0.0, 0.09, 0.085), (0.04, 0.078, 0.078), (0.08, 0.08, 0.08), (0.12, 0.084, 0.084)]
                .iter()
                .map(|(dy, rx, rz)| (0..=24).map(|k| { let a = k as f32 / 24.0 * std::f32::consts::TAU; Vec3::new(a.cos() * rx, fit.neck + dy, cz + a.sin() * rz) }).collect())
                .collect();
            let ny = fit.neck;
            buf.loft(&rings, (false, false), &|p| {
                let t = ((p.y - (ny - 0.07)) / 0.19).clamp(0.0, 1.0);
                if t < 0.4 {
                    let k = t / 0.4;
                    ([chest, neck_j, 0, 0], [1.0 - k, k, 0.0, 0.0])
                } else {
                    let k = ((t - 0.4) / 0.6).min(1.0);
                    ([neck_j, head, 0, 0], [1.0 - k, k, 0.0, 0.0])
                }
            });
        }
    }
    buf.finish()
}

/// A skirt (coat tails, robe) from the waist down: an ellipse round the hips
/// that widens as it falls, hanging from the pelvis and following each leg
/// only partway, so it swings rather than splitting into trouser legs.
fn skirt(pos: &[[f32; 3]], joints: &[String], fit: &Fit, g: Garment) -> Mesh {
    let ji = |name: &str| joints.iter().position(|j| j == name).unwrap_or(0) as u16;
    let (pelvis, tl, tr) = (ji("pelvis"), ji("thigh_l"), ji("thigh_r"));
    // How big round the hips the body is.
    let band: Vec<Vec3> = pos.iter().map(|p| Vec3::from(*p)).filter(|p| (p.y - fit.hip).abs() < 0.06 && p.x.abs() < 0.3).collect();
    let rx = band.iter().map(|p| p.x.abs()).fold(0.15, f32::max);
    let zf = band.iter().map(|p| p.z).fold(-1.0, f32::max);
    let zb = band.iter().map(|p| p.z).fold(1.0, f32::min);
    let (zc, rz) = ((zf + zb) * 0.5, ((zf - zb) * 0.5).max(0.1));
    let top = fit.waist + 0.02;
    let (bottom, flare, follow) = match g {
        Garment::RobeSkirt => (fit.ankle + 0.12, 0.45, 0.6),
        _ => (fit.knee + 0.06, 0.22, 0.65),
    };
    const RINGS: usize = 12;
    const SEGS: usize = 32;
    let (mut op, mut on, mut ou, mut oj, mut ow, mut oi) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for r in 0..=RINGS {
        let t = r as f32 / RINGS as f32;
        let y = top + (bottom - top) * t;
        let grow = 1.0 + flare * t * t + 0.03;
        let (ax, az) = (rx * grow + 0.02, rz * grow + 0.03);
        let f = follow * t.powf(1.3);
        for s in 0..=SEGS {
            let a = s as f32 / SEGS as f32 * std::f32::consts::TAU;
            let (c, sn) = (a.cos(), a.sin());
            // Folds falling from the waist, deeper toward the hem.
            let fold = 1.0 + (a * 9.0).sin() * 0.03 * t;
            op.push([c * ax * fold, y, zc + sn * az * fold]);
            on.push(Vec3::new(c / ax, (ax - rx) * 0.5, sn / az).normalize().to_array());
            ou.push([s as f32 / SEGS as f32 * 2.0, t * 1.2]);
            let left = smoothstep(-0.5, 0.5, c);
            oj.push([pelvis, tl, tr, 0]);
            ow.push([1.0 - f, f * left, f * (1.0 - left), 0.0]);
        }
    }
    for r in 0..RINGS {
        for s in 0..SEGS {
            let a = (r * (SEGS + 1) + s) as u32;
            let b = a + (SEGS + 1) as u32;
            oi.extend_from_slice(&[a, b, a + 1, a + 1, b, b + 1]);
        }
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, op)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, on)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, ou)
        .with_inserted_attribute(Mesh::ATTRIBUTE_JOINT_INDEX, VertexAttributeValues::Uint16x4(oj))
        .with_inserted_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT, ow)
        .with_inserted_indices(Indices::U32(oi))
}

/// Mesh under construction: positions, UVs, skin.
#[derive(Default)]
struct Buf {
    p: Vec<[f32; 3]>,
    uv: Vec<[f32; 2]>,
    j: Vec<[u16; 4]>,
    w: Vec<[f32; 4]>,
    idx: Vec<u32>,
}

impl Buf {
    fn vert(&mut self, p: Vec3, uv: [f32; 2], skin: ([u16; 4], [f32; 4])) -> u32 {
        self.p.push(p.to_array());
        self.uv.push(uv);
        self.j.push(skin.0);
        self.w.push(skin.1);
        (self.p.len() - 1) as u32
    }
    /// Rings of equal length joined into a tube; optional end caps.
    fn loft(&mut self, rings: &[Vec<Vec3>], caps: (bool, bool), skin: &dyn Fn(Vec3) -> ([u16; 4], [f32; 4])) {
        let m = rings[0].len();
        let base = self.p.len() as u32;
        for (r, ring) in rings.iter().enumerate() {
            for (k, q) in ring.iter().enumerate() {
                self.vert(*q, [k as f32 / m as f32 * 2.0, r as f32 * 0.25], skin(*q));
            }
        }
        for r in 0..rings.len() - 1 {
            for k in 0..m {
                let a = base + (r * m + k) as u32;
                let b = base + (r * m + (k + 1) % m) as u32;
                self.idx.extend_from_slice(&[a, a + m as u32, b, b, a + m as u32, b + m as u32]);
            }
        }
        for (on, r, flip) in [(caps.0, 0usize, false), (caps.1, rings.len() - 1, true)] {
            if !on {
                continue;
            }
            let c = rings[r].iter().copied().sum::<Vec3>() / m as f32;
            let ci = self.vert(c, [0.5, 0.5], skin(c));
            let first = base + (r * m) as u32;
            for k in 0..m {
                let (a, b) = (first + k as u32, first + ((k + 1) % m) as u32);
                if flip { self.idx.extend_from_slice(&[ci, a, b]) } else { self.idx.extend_from_slice(&[ci, b, a]) }
            }
        }
    }
    /// An axis-aligned box (flat faces), all on one bone set.
    fn cube(&mut self, c: Vec3, h: Vec3, skin: &dyn Fn(Vec3) -> ([u16; 4], [f32; 4])) {
        let sk = skin(c);
        for axis in 0..3 {
            for sgn in [-1.0f32, 1.0] {
                let mut n = Vec3::ZERO;
                n[axis] = sgn;
                let (u, v) = (Vec3::new(n.y.abs() + n.z.abs(), n.x.abs(), 0.0).normalize_or(Vec3::X), Vec3::ZERO);
                let _ = (u, v);
                let (a1, a2) = ((axis + 1) % 3, (axis + 2) % 3);
                let base = self.p.len() as u32;
                for (s1, s2) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                    let mut q = c;
                    q[axis] += sgn * h[axis];
                    q[a1] += s1 * h[a1];
                    q[a2] += s2 * h[a2];
                    self.vert(q, [(s1 + 1.0) * 0.5, (s2 + 1.0) * 0.5], sk);
                }
                if sgn > 0.0 {
                    self.idx.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
                } else {
                    self.idx.extend_from_slice(&[base, base + 2, base + 1, base, base + 3, base + 2]);
                }
            }
        }
    }
    fn finish(self) -> Option<Mesh> {
        if self.idx.is_empty() {
            return None;
        }
        let mut acc = vec![Vec3::ZERO; self.p.len()];
        for t in self.idx.chunks_exact(3) {
            let (a, b, c) = (Vec3::from(self.p[t[0] as usize]), Vec3::from(self.p[t[1] as usize]), Vec3::from(self.p[t[2] as usize]));
            let f = (b - a).cross(c - a);
            for &i in t {
                acc[i as usize] += f;
            }
        }
        let n: Vec<[f32; 3]> = acc.iter().map(|v| v.normalize_or(Vec3::Y).to_array()).collect();
        Some(
            Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
                .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.p)
                .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, n)
                .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uv)
                .with_inserted_attribute(Mesh::ATTRIBUTE_JOINT_INDEX, VertexAttributeValues::Uint16x4(self.j))
                .with_inserted_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT, self.w)
                .with_inserted_indices(Indices::U32(self.idx)),
        )
    }
}

/// One part of a pair of boots, built from parts (not from the foot mesh, so
/// no toes): a shoe lofted heel to toe on a defined last, a separate sole, a
/// shaft up the leg, and the trim that makes each kind what it is. Sized to
/// each foot and skinned to the foot, toe and calf bones.
#[allow(clippy::too_many_arguments)]
fn boot(pos: &[[f32; 3]], ji: &[[u16; 4]], jw: &[[f32; 4]], joints: &[String], rest: &[Vec3], fit: &Fit, kind: BootKind, part: BootPart) -> Option<Mesh> {
    let jidx = |name: &str| joints.iter().position(|j| j == name);
    let dominant = |v: usize| {
        let (mut b, mut w) = (0usize, -1.0f32);
        for k in 0..4 {
            if jw[v][k] > w {
                w = jw[v][k];
                b = ji[v][k] as usize;
            }
        }
        joints.get(b).map(|s| s.as_str()).unwrap_or("")
    };
    // Per kind: sole thickness, toe-box height, shaft top, shaft padding.
    let (sole_h, toe_h, shaft_pad) = match kind {
        BootKind::Work => (0.032, 0.088, 0.014),
        BootKind::Tall => (0.018, 0.072, 0.009),
        BootKind::Mag => (0.046, 0.098, 0.03),
        BootKind::Flight => (0.026, 0.082, 0.02),
    };
    let shaft_top = match kind {
        BootKind::Work => fit.ankle + 0.15,
        BootKind::Tall => fit.knee - 0.04,
        BootKind::Mag => fit.knee - 0.1,
        BootKind::Flight => fit.knee - 0.14,
    };
    let mut buf = Buf::default();
    for side in ["l", "r"] {
        let (foot, ball, calf) = (jidx(&format!("foot_{side}"))? as u16, jidx(&format!("ball_{side}"))? as u16, jidx(&format!("calf_{side}"))? as u16);
        let ball_z = rest[ball as usize].z;
        let fv: Vec<Vec3> = (0..pos.len())
            .filter(|v| {
                let b = dominant(*v);
                b.ends_with(side) && (b.starts_with("foot") || b.starts_with("ball"))
            })
            .map(|v| Vec3::from(pos[v]))
            .collect();
        let leg: Vec<Vec3> = (0..pos.len())
            .filter(|v| {
                let b = dominant(*v);
                b.ends_with(side) && (b.starts_with("calf") || b.starts_with("foot"))
            })
            .map(|v| Vec3::from(pos[v]))
            .collect();
        if fv.is_empty() || leg.is_empty() {
            return None;
        }
        let lo = fv.iter().fold(Vec3::splat(f32::MAX), |a, b| a.min(*b));
        let hi = fv.iter().fold(Vec3::splat(f32::MIN), |a, b| a.max(*b));
        let skin = move |p: Vec3| -> ([u16; 4], [f32; 4]) {
            if p.y > fit.ankle + 0.03 {
                let k = smoothstep(fit.ankle + 0.03, fit.ankle + 0.15, p.y);
                ([foot, calf, 0, 0], [1.0 - k, k, 0.0, 0.0])
            } else {
                let k = smoothstep(ball_z - 0.03, ball_z + 0.04, p.z);
                ([foot, ball, 0, 0], [1.0 - k, k, 0.0, 0.0])
            }
        };
        // The last: plan width and height along the foot, heel (f=0) to toe (f=1).
        let cx = (lo.x + hi.x) * 0.5;
        let half_w = (hi.x - lo.x) * 0.5 + 0.012;
        let (z0, z1) = (lo.z - 0.014, hi.z + 0.02);
        // The sole sits on the ground the foot stands on, not below it.
        let sole_bot = lo.y - 0.001;
        let sole_top = sole_bot + sole_h;
        let round = |f: f32| -> f32 {
            if f < 0.14 {
                (1.0 - ((0.14 - f) / 0.14).powi(2)).max(0.0).sqrt().max(0.3)
            } else if f > 0.78 {
                (1.0 - ((f - 0.78) / 0.22).powi(2)).max(0.0).sqrt().max(0.22)
            } else {
                1.0
            }
        };
        let width = |f: f32| half_w * (0.8 + 0.2 * smoothstep(0.1, 0.6, f)) * round(f);
        let ankle_top = fit.ankle + 0.07;
        let top = |f: f32| {
            let box_top = sole_bot + toe_h;
            let t = if f < 0.4 { ankle_top } else { ankle_top + (box_top - ankle_top) * smoothstep(0.4, 0.72, f) };
            sole_top + (t - sole_top) * round(f).powf(0.6)
        };
        const AROUND: usize = 24;
        const SLICES: usize = 18;
        let zf = |f: f32| z0 + (z1 - z0) * f;
        // Upper cross-section: boxy sides, domed top, flat underside on the sole.
        let upper_ring = |f: f32, grow: f32| -> Vec<Vec3> {
            let (w, t) = (width(f) + grow, top(f) + grow);
            (0..AROUND)
                .map(|k| {
                    let a = k as f32 / AROUND as f32 * std::f32::consts::TAU;
                    let (c, sn) = (a.cos(), a.sin());
                    let x = cx + c.signum() * c.abs().powf(0.45) * w;
                    let y = if sn >= 0.0 { sole_top + sn.powf(0.7) * (t - sole_top) } else { sole_top - 0.004 * sn.abs() };
                    Vec3::new(x, y, zf(f))
                })
                .collect()
        };
        // Shaft ring round the leg at height y.
        // A ring of the upper cut off at a height (toe caps, heel counters).
        let low_ring = |f: f32, grow: f32, max_h: f32| -> Vec<Vec3> { upper_ring(f, grow).into_iter().map(|p| Vec3::new(p.x, p.y.min(sole_top + max_h), p.z)).collect() };
        let shaft_ring = |y: f32, grow: f32| -> Option<Vec<Vec3>> {
            let band: Vec<&Vec3> = leg.iter().filter(|p| (p.y - y).abs() < 0.025).collect();
            if band.is_empty() {
                return None;
            }
            let (xl, xh) = (band.iter().map(|p| p.x).fold(f32::MAX, f32::min), band.iter().map(|p| p.x).fold(f32::MIN, f32::max));
            let (zl, zh) = (band.iter().map(|p| p.z).fold(f32::MAX, f32::min), band.iter().map(|p| p.z).fold(f32::MIN, f32::max));
            let cuff = if kind == BootKind::Tall { smoothstep(shaft_top - 0.08, shaft_top, y) * 0.014 } else { 0.0 };
            let (rx, rz) = ((xh - xl) * 0.5 + shaft_pad + cuff + grow, (zh - zl) * 0.5 + shaft_pad + cuff + grow);
            let (ccx, ccz) = ((xl + xh) * 0.5, (zl + zh) * 0.5);
            Some(
                (0..AROUND)
                    .map(|k| {
                        let a = k as f32 / AROUND as f32 * std::f32::consts::TAU;
                        Vec3::new(ccx + a.cos() * rx, y, ccz + a.sin() * rz)
                    })
                    .collect(),
            )
        };
        let band_at = |buf: &mut Buf, y: f32, h: f32, grow: f32| {
            if let (Some(a), Some(b)) = (shaft_ring(y - h * 0.5, grow), shaft_ring(y + h * 0.5, grow)) {
                buf.loft(&[a, b], (false, false), &skin);
            }
        };
        match part {
            BootPart::Upper => {
                let rings: Vec<Vec<Vec3>> = (0..=SLICES).map(|i| upper_ring(i as f32 / SLICES as f32, 0.0)).collect();
                buf.loft(&rings, (true, true), &skin);
                let rings: Vec<Vec<Vec3>> = (0..=8).filter_map(|i| shaft_ring(fit.ankle - 0.02 + (shaft_top - fit.ankle + 0.02) * i as f32 / 8.0, 0.0)).collect();
                if rings.len() > 1 {
                    buf.loft(&rings, (false, false), &skin);
                }
            }
            BootPart::Sole => {
                // The sole: the last's outline, a little proud of the upper,
                // rounded-box section; work boots get lugs under the edge.
                let proud = if kind == BootKind::Mag { 0.012 } else { 0.006 };
                let rings: Vec<Vec<Vec3>> = (0..=SLICES)
                    .map(|i| {
                        let f = i as f32 / SLICES as f32;
                        let w = width(f) + proud;
                        let mid = (sole_bot + sole_top) * 0.5;
                        (0..AROUND)
                            .map(|k| {
                                let a = k as f32 / AROUND as f32 * std::f32::consts::TAU;
                                let (c, sn) = (a.cos(), a.sin());
                                Vec3::new(cx + c.signum() * c.abs().powf(0.3) * w, mid + sn.signum() * sn.abs().powf(0.3) * sole_h * 0.5, zf(f))
                            })
                            .collect()
                    })
                    .collect();
                buf.loft(&rings, (true, true), &skin);
                if kind == BootKind::Work {
                    for i in 0..7 {
                        let f = 0.08 + i as f32 * 0.13;
                        for s in [-1.0f32, 1.0] {
                            buf.cube(Vec3::new(cx + s * (width(f) + 0.004), sole_bot + 0.008, zf(f)), Vec3::new(0.006, 0.008, 0.012), &skin);
                        }
                    }
                }
            }
            BootPart::Trim => match kind {
                BootKind::Work | BootKind::Flight => {
                    // Rubber: a toe cap (full on work boots, a low mudguard on
                    // flight boots), a heel counter, a welt round the sole.
                    let cap_h = if kind == BootKind::Work { 1.0 } else { 0.035 };
                    let rings: Vec<Vec<Vec3>> = (0..=6).map(|i| low_ring(0.7 + 0.3 * i as f32 / 6.0, 0.004, cap_h)).collect();
                    buf.loft(&rings, (false, true), &skin);
                    let rings: Vec<Vec<Vec3>> = (0..=5).map(|i| low_ring(0.24 * i as f32 / 5.0, 0.004, 0.06)).collect();
                    buf.loft(&rings, (true, false), &skin);
                    let welt: Vec<Vec<Vec3>> = (0..=SLICES).map(|i| low_ring(i as f32 / SLICES as f32, 0.007, 0.008)).collect();
                    buf.loft(&welt, (true, true), &skin);
                }
                BootKind::Tall => {
                    // Buckles on the outside of each strap.
                    for y in [shaft_top - 0.06, fit.ankle + 0.09] {
                        if let Some(r) = shaft_ring(y, 0.009) {
                            let out = if side == "l" { r.iter().fold(r[0], |a, b| if b.x > a.x { *b } else { a }) } else { r.iter().fold(r[0], |a, b| if b.x < a.x { *b } else { a }) };
                            buf.cube(out, Vec3::new(0.005, 0.013, 0.012), &skin);
                        }
                    }
                }
                BootKind::Mag => {
                    // Steel toe cap, ankle ring, shin plate, and the mag plate
                    // band round the sole.
                    let rings: Vec<Vec<Vec3>> = (0..=6).map(|i| upper_ring(0.66 + 0.34 * i as f32 / 6.0, 0.006)).collect();
                    buf.loft(&rings, (true, true), &skin);
                    band_at(&mut buf, fit.ankle + 0.05, 0.035, 0.008);
                    band_at(&mut buf, shaft_top - 0.015, 0.03, 0.006);
                    if let Some(r) = shaft_ring((fit.ankle + shaft_top) * 0.5, 0.0) {
                        let front = r.iter().fold(r[0], |a, b| if b.z > a.z { *b } else { a });
                        let rx = r.iter().map(|p| p.x).fold(f32::MIN, f32::max) - r.iter().map(|p| p.x).fold(f32::MAX, f32::min);
                        buf.cube(front + Vec3::new(0.0, 0.0, 0.006), Vec3::new(rx * 0.32, (shaft_top - fit.ankle) * 0.28, 0.008), &skin);
                    }
                    let rings: Vec<Vec<Vec3>> = (0..=SLICES)
                        .map(|i| {
                            let f = i as f32 / SLICES as f32;
                            let w = width(f) + 0.017;
                            (0..AROUND)
                                .map(|k| {
                                    let a = k as f32 / AROUND as f32 * std::f32::consts::TAU;
                                    let (c, sn) = (a.cos(), a.sin());
                                    Vec3::new(cx + c.signum() * c.abs().powf(0.3) * w, sole_bot + sole_h * 0.55 + sn.signum() * sn.abs().powf(0.3) * 0.01, zf(f))
                                })
                                .collect()
                        })
                        .collect();
                    buf.loft(&rings, (true, true), &skin);
                }
            },
            BootPart::Accent => match kind {
                BootKind::Work => {
                    // Laces up the instep, a padded collar at the top.
                    for i in 0..5 {
                        let f = 0.38 + i as f32 * 0.065;
                        buf.cube(Vec3::new(cx, top(f) + 0.004, zf(f)), Vec3::new(width(f) * 0.45, 0.004, 0.006), &skin);
                    }
                    band_at(&mut buf, shaft_top - 0.012, 0.024, 0.006);
                }
                BootKind::Tall => {
                    // Darker leather: strap bands, heel counter, a stitched welt.
                    band_at(&mut buf, shaft_top - 0.06, 0.02, 0.004);
                    band_at(&mut buf, fit.ankle + 0.09, 0.018, 0.004);
                    let rings: Vec<Vec<Vec3>> = (0..=5).map(|i| low_ring(0.24 * i as f32 / 5.0, 0.003, 0.07)).collect();
                    buf.loft(&rings, (true, false), &skin);
                    let welt: Vec<Vec<Vec3>> = (0..=SLICES).map(|i| low_ring(i as f32 / SLICES as f32, 0.006, 0.006)).collect();
                    buf.loft(&welt, (true, true), &skin);
                }
                BootKind::Flight => {
                    // Webbing straps round the shaft and over the instep.
                    for k in 0..3 {
                        let y = fit.ankle + 0.07 + k as f32 * (shaft_top - fit.ankle - 0.1) / 2.0;
                        band_at(&mut buf, y, 0.022, 0.005);
                    }
                    let f = 0.5;
                    buf.cube(Vec3::new(cx, top(f) + 0.002, zf(f)), Vec3::new(width(f) + 0.004, 0.006, 0.016), &skin);
                }
                BootKind::Mag => {}
            },
            BootPart::Glow => {
                // Status strips along each side of the mag plate.
                for s in [-1.0f32, 1.0] {
                    let f = 0.5;
                    buf.cube(Vec3::new(cx + s * (width(f) + 0.02), sole_bot + sole_h * 0.55, zf(f)), Vec3::new(0.002, 0.003, (z1 - z0) * 0.25), &skin);
                }
            }
        }
    }
    buf.finish()
}

/// Clean-edged details: straps and bands swept round the body's real outline
/// (a rectangular section, like webbing), and pads projected onto it (pockets,
/// knee pads, shoulder boards, the pack): rectangles with bevelled edges and
/// side walls. Every vertex takes the skin of the body point under it.
#[allow(clippy::too_many_arguments)]
fn detail(pos: &[[f32; 3]], ji: &[[u16; 4]], jw: &[[f32; 4]], joints: &[String], rest: &[Vec3], fit: &Fit, g: Garment) -> Option<Mesh> {
    let dominant = |v: usize| {
        let (mut b, mut w) = (0usize, -1.0f32);
        for k in 0..4 {
            if jw[v][k] > w {
                w = jw[v][k];
                b = ji[v][k] as usize;
            }
        }
        joints.get(b).map(|s| s.as_str()).unwrap_or("")
    };
    let all: Vec<(Vec3, usize)> = (0..pos.len()).filter(|v| {
        let b = dominant(*v);
        !(b.starts_with("hand") || b.starts_with("index") || b.starts_with("middle") || b.starts_with("ring") || b.starts_with("pinky") || b.starts_with("thumb") || b.starts_with("Head") || b.starts_with("head"))
    }).map(|v| (Vec3::from(pos[v]), v)).collect();
    let skin = |p: Vec3| -> ([u16; 4], [f32; 4]) {
        let v = all.iter().min_by(|a, b| a.0.distance_squared(p).total_cmp(&b.0.distance_squared(p))).map(|x| x.1).unwrap_or(0);
        (ji[v], jw[v])
    };
    // A piece follows the body part it was cut from: skin each point from the
    // nearest vertex of that part only (else a shoulder panel half rides the
    // arm, half the chest, and tears when the arm moves).
    let key = |p: Vec3| [p.x.to_bits(), p.y.to_bits(), p.z.to_bits()];
    let index_of: HashMap<[u32; 3], usize> = all.iter().map(|(p, v)| (key(*p), *v)).collect();
    let skin_in = |p: Vec3, cloud: &[Vec3]| -> ([u16; 4], [f32; 4]) {
        match cloud.iter().min_by(|a, b| a.distance_squared(p).total_cmp(&b.distance_squared(p))).and_then(|q| index_of.get(&key(*q))) {
            Some(&v) => (ji[v], jw[v]),
            None => skin(p),
        }
    };
    let pts = |f: &dyn Fn(Vec3, &str) -> bool| -> Vec<Vec3> { all.iter().filter(|(p, v)| f(*p, dominant(*v))).map(|(p, _)| *p).collect() };
    let body = |b: &str| b.starts_with("spine") || b.starts_with("clavicle") || b == "pelvis" || b.starts_with("neck");
    let jx = |n: &str| joints.iter().position(|j| j == n).and_then(|i| rest.get(i).copied());
    let sx = fit.shoulder_x;
    let mut buf = Buf::default();

    // The body's outline in a plane (center, axes e1/e2), from angle a0 to a1:
    // the farthest skin along each direction, smoothed.
    let outline = |cloud: &[Vec3], c: Vec3, e1: Vec3, e2: Vec3, a0: f32, a1: f32, n: usize| -> Vec<(Vec3, Vec3)> {
        let axis = e1.cross(e2);
        let win = ((a1 - a0).abs() / n as f32).max(0.08) * 1.5;
        let mut r: Vec<f32> = (0..n)
            .map(|k| {
                let a = a0 + (a1 - a0) * k as f32 / (n - 1).max(1) as f32;
                let d = e1 * a.cos() + e2 * a.sin();
                cloud
                    .iter()
                    .filter_map(|p| {
                        let q = *p - c;
                        let q = q - axis * q.dot(axis);
                        let ang = q.dot(e2).atan2(q.dot(e1));
                        let da = (ang - a + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
                        (da.abs() < win).then(|| q.dot(d))
                    })
                    .fold(-1.0f32, f32::max)
            })
            .collect();
        // Fill gaps, then smooth.
        for k in 1..n {
            if r[k] < 0.0 {
                r[k] = r[k - 1];
            }
        }
        for k in (0..n.saturating_sub(1)).rev() {
            if r[k] < 0.0 {
                r[k] = r[k + 1];
            }
        }
        // Clamp spikes (stray points from a neighbouring limb), then smooth.
        let mut sorted = r.clone();
        sorted.sort_by(|a, b| a.total_cmp(b));
        let med = sorted[n / 2];
        for x in &mut r {
            *x = x.min(med * 1.25);
        }
        for _ in 0..8 {
            let prev = r.clone();
            for k in 1..n - 1 {
                r[k] = (prev[k - 1] + prev[k] * 2.0 + prev[k + 1]) * 0.25;
            }
        }
        (0..n)
            .map(|k| {
                let a = a0 + (a1 - a0) * k as f32 / (n - 1).max(1) as f32;
                let d = e1 * a.cos() + e2 * a.sin();
                (c + d * r[k].max(0.02), d)
            })
            .collect()
    };
    // A strap of rectangular section along a path: width across `side`,
    // standing `off` off the skin, `thick` deep.
    let sweep = |buf: &mut Buf, path: &[(Vec3, Vec3)], side: Vec3, w: f32, off: f32, thick: f32, closed: bool, cloud: &[Vec3]| {
        if path.len() < 2 {
            return;
        }
        let mut rings: Vec<Vec<Vec3>> = path
            .iter()
            .map(|(p, n)| {
                let (a, b) = (*p + *n * off, *p + *n * (off + thick));
                vec![a - side * w, b - side * w, b + side * w, a + side * w]
            })
            .collect();
        if closed {
            rings.push(rings[0].clone());
        }
        buf.loft(&rings, (!closed, !closed), &|q| skin_in(q, cloud));
    };
    // A ring round a limb or the waist, perpendicular to `axis` at `c`.
    let band = |buf: &mut Buf, cloud: &[Vec3], c: Vec3, axis: Vec3, w: f32, off: f32, thick: f32| {
        if cloud.len() < 6 {
            return;
        }
        let e1 = if axis.y.abs() > 0.9 { Vec3::Z } else { Vec3::Y };
        let e1 = (e1 - axis * e1.dot(axis)).normalize();
        let e2 = axis.cross(e1);
        let centre = cloud.iter().copied().sum::<Vec3>() / cloud.len() as f32;
        let centre = c + (centre - c) - axis * (centre - c).dot(axis);
        let path = outline(cloud, centre, e1, e2, 0.0, std::f32::consts::TAU * (1.0 - 1.0 / 32.0), 32);
        sweep(buf, &path, axis, w, off, thick, true, cloud);
    };
    // A pad: a rectangle projected onto the skin along `out`, `base` off the
    // skin and `thick` deep, bevelled, with walls down to the base.
    let pad = |buf: &mut Buf, cloud: &[Vec3], c: Vec3, out: Vec3, u: Vec3, half: Vec2, base: f32, thick: f32| {
        let v = out.cross(u).normalize();
        const NU: usize = 7;
        const NV: usize = 9;
        let mut h = vec![vec![f32::NAN; NU]; NV];
        for j in 0..NV {
            for i in 0..NU {
                let p0 = c + u * (half.x * (i as f32 / (NU - 1) as f32 * 2.0 - 1.0)) + v * (half.y * (j as f32 / (NV - 1) as f32 * 2.0 - 1.0));
                let best = cloud.iter().filter(|p| {
                    let d = **p - p0;
                    (d - out * d.dot(out)).length() < 0.03
                }).map(|p| (*p - p0).dot(out)).fold(f32::NAN, f32::max);
                h[j][i] = best;
            }
        }
        let fallback = h.iter().flatten().copied().filter(|x| x.is_finite()).fold(0.0f32, f32::max);
        for row in &mut h {
            for x in row.iter_mut() {
                if !x.is_finite() {
                    *x = fallback;
                }
            }
        }
        for _ in 0..2 {
            let prev = h.clone();
            for j in 0..NV {
                for i in 0..NU {
                    let mut s = 0.0;
                    let mut n = 0.0;
                    for (dj, di) in [(0i32, 0i32), (1, 0), (-1, 0), (0, 1), (0, -1)] {
                        let (jj, ii) = (j as i32 + dj, i as i32 + di);
                        if jj >= 0 && ii >= 0 && (jj as usize) < NV && (ii as usize) < NU {
                            s += prev[jj as usize][ii as usize];
                            n += 1.0;
                        }
                    }
                    h[j][i] = s / n;
                }
            }
        }
        let at = |i: usize, j: usize, extra: f32| c + u * (half.x * (i as f32 / (NU - 1) as f32 * 2.0 - 1.0)) + v * (half.y * (j as f32 / (NV - 1) as f32 * 2.0 - 1.0)) + out * (h[j][i] + extra);
        // Top surface, edges lowered a little (a bevel).
        let base_i = buf.p.len() as u32;
        for j in 0..NV {
            for i in 0..NU {
                let edge = i == 0 || j == 0 || i == NU - 1 || j == NV - 1;
                let p = at(i, j, base + thick * if edge { 0.6 } else { 1.0 });
                buf.vert(p, [i as f32 / NU as f32, j as f32 / NV as f32], skin_in(p, cloud));
            }
        }
        for j in 0..NV - 1 {
            for i in 0..NU - 1 {
                let a = base_i + (j * NU + i) as u32;
                buf.idx.extend_from_slice(&[a, a + 1, a + NU as u32, a + 1, a + NU as u32 + 1, a + NU as u32]);
            }
        }
        // Walls round the rim, down to the base.
        let rim: Vec<(usize, usize)> = (0..NU).map(|i| (i, 0)).chain((1..NV).map(|j| (NU - 1, j))).chain((0..NU - 1).rev().map(|i| (i, NV - 1))).chain((1..NV - 1).rev().map(|j| (0, j))).collect();
        let mut rings = vec![Vec::new(), Vec::new()];
        for &(i, j) in &rim {
            rings[0].push(at(i, j, base * 0.5));
            rings[1].push(at(i, j, base + thick * 0.6));
        }
        let r0 = rings[0].clone();
        let r1 = rings[1].clone();
        let mut a = r0.clone();
        a.push(r0[0]);
        let mut b = r1.clone();
        b.push(r1[0]);
        // Loft the rim as two rows (wall), closing the loop.
        let m = a.len();
        let base_w = buf.p.len() as u32;
        for p in a.iter().chain(b.iter()) {
            buf.vert(*p, [0.0, 0.0], skin_in(*p, cloud));
        }
        for k in 0..m - 1 {
            let (p0, p1) = (base_w + k as u32, base_w + k as u32 + 1);
            let (q0, q1) = (p0 + m as u32, p1 + m as u32);
            buf.idx.extend_from_slice(&[p0, q0, p1, p1, q0, q1]);
        }
    };

    let torso = pts(&|_, b| body(b));
    let side_x = |s: f32| s;
    // One armour lame: an arc of the body's outline in the slice through `c`
    // perpendicular to `axis`, from angle a0 to a1 (measured from e1), swept
    // `w` either side along the axis, `off` out from the skin, `thick` deep.
    let lame = |buf: &mut Buf, cloud: &[Vec3], c: Vec3, axis: Vec3, e1: Vec3, a0: f32, a1: f32, w: f32, off: f32, thick: f32| {
        let slice: Vec<Vec3> = cloud.iter().copied().filter(|p| (*p - c).dot(axis).abs() < 0.02).collect();
        if slice.len() < 4 {
            return;
        }
        let e1 = (e1 - axis * e1.dot(axis)).normalize();
        let e2 = axis.cross(e1);
        let mid = slice.iter().copied().sum::<Vec3>() / slice.len() as f32;
        let centre = mid - axis * (mid - c).dot(axis);
        let path = outline(&slice, centre, e1, e2, a0, a1, 18);
        sweep(buf, &path, axis, w, off, thick, false, &slice);
    };
    let pk = match g {
        Garment::Patch(pk) => pk,
        Garment::Armor(pl, st) => {
            // Overlapping hard-shell lames over the suit (sizes per style:
            // light = few big plates, heavy = thick, segmented = many thin).
            let (wk, th, many) = match st {
                Style::Rounded => (1.35, 0.011, false),
                Style::Blocky => (1.25, 0.018, false),
                Style::Segmented => (0.9, 0.01, true),
            };
            // Slim, close-fitting plates, each with a raised inner panel (an
            // engraved edge line), over the undersuit.
            let th = th * 0.7;
            let plate = |buf: &mut Buf, cloud: &[Vec3], c: Vec3, axis: Vec3, e1: Vec3, a0: f32, a1: f32, w: f32, off: f32| {
                lame(buf, cloud, c, axis, e1, a0, a1, w, off, th);
                let (m, h) = ((a0 + a1) * 0.5, (a1 - a0) * 0.5 * 0.78);
                lame(buf, cloud, c, axis, e1, m - h, m + h, w * 0.72, off + th, 0.0018);
            };
            let _ = wk;
            match pl {
                Plate::Chest => {
                    for s in [-1.0f32, 1.0] {
                        let (a0, a1) = if s > 0.0 { (0.08, 0.92) } else { (-0.92, -0.08) };
                        plate(&mut buf, &torso, Vec3::new(0.0, fit.neck - 0.17, 0.0), Vec3::Y, Vec3::Z, a0, a1, 0.045, 0.03);
                    }
                    if many {
                        for k in 0..3 {
                            plate(&mut buf, &torso, Vec3::new(0.0, fit.waist + 0.17 - k as f32 * 0.055, 0.0), Vec3::Y, Vec3::Z, -0.7, 0.7, 0.022, 0.03 - k as f32 * 0.002);
                        }
                    } else {
                        plate(&mut buf, &torso, Vec3::new(0.0, fit.waist + 0.12, 0.0), Vec3::Y, Vec3::Z, -0.7, 0.7, 0.05, 0.029);
                    }
                    plate(&mut buf, &torso, Vec3::new(0.0, fit.neck - 0.17, 0.0), Vec3::Y, Vec3::Z, std::f32::consts::PI - 1.0, std::f32::consts::PI + 1.0, 0.06, 0.03);
                }
                Plate::Pauldrons => {
                    for s in ["l", "r"] {
                        let sign = if s == "l" { 1.0 } else { -1.0 };
                        let arm = pts(&|_, b| (b.starts_with("upperarm") || b.starts_with("clavicle")) && b.ends_with(s));
                        // Two lames, the lower one riding over the upper (never through it).
                        plate(&mut buf, &arm, Vec3::new(sign * (sx - 0.005), 0.0, 0.0), Vec3::X, Vec3::Y, -1.25, 1.25, 0.034, 0.032);
                        plate(&mut buf, &arm, Vec3::new(sign * (sx + 0.058), 0.0, 0.0), Vec3::X, Vec3::Y, -1.05, 1.05, 0.024, 0.046);
                    }
                }
                Plate::Bracers => {
                    for s in ["l", "r"] {
                        let sign = if s == "l" { 1.0 } else { -1.0 };
                        let arm = pts(&|_, b| b.starts_with("lowerarm") && b.ends_with(s));
                        let x = (fit.elbow_x + fit.wrist_x) * 0.5;
                        plate(&mut buf, &arm, Vec3::new(sign * x, 0.0, 0.0), Vec3::X, Vec3::Y, -1.25, 1.25, (fit.wrist_x - fit.elbow_x) * 0.34, 0.028);
                    }
                }
                Plate::Thighs => {
                    for s in ["l", "r"] {
                        let sign = if s == "l" { 1.0 } else { -1.0 };
                        let leg = pts(&|_, b| b.starts_with("thigh") && b.ends_with(s));
                        plate(&mut buf, &leg, Vec3::new(0.0, fit.knee + (fit.hip - fit.knee) * 0.55, 0.0), Vec3::Y, Vec3::X * sign, -1.0, 1.0, 0.09, 0.03);
                    }
                }
                Plate::Knees => {
                    for s in ["l", "r"] {
                        let leg = pts(&|_, b| (b.starts_with("calf") || b.starts_with("thigh")) && b.ends_with(s));
                        plate(&mut buf, &leg, Vec3::new(0.0, fit.knee + 0.01, 0.0), Vec3::Y, Vec3::Z, -0.8, 0.8, 0.035, 0.03);
                    }
                }
                Plate::Shins => {
                    for s in ["l", "r"] {
                        let leg = pts(&|_, b| b.starts_with("calf") && b.ends_with(s));
                        plate(&mut buf, &leg, Vec3::new(0.0, (fit.knee + fit.ankle) * 0.5 + 0.03, 0.0), Vec3::Y, Vec3::Z, -1.0, 1.0, (fit.knee - fit.ankle) * 0.3, 0.05);
                    }
                }
                Plate::Belt => {
                    let y = fit.waist - 0.01;
                    let cloud = pts(&|p, b| (b == "pelvis" || b.starts_with("spine_01")) && (p.y - y).abs() < 0.02);
                    band(&mut buf, &cloud, Vec3::new(0.0, y, 0.0), Vec3::Y, 0.022, 0.034, 0.008);
                }
            }
            return buf.finish();
        }
        Garment::ArmorLights(st) => {
            // Thin light strips along the top edge of the pectoral plates and
            // down each forearm.
            let (_wk, th) = match st {
                Style::Rounded => (1.35, 0.011),
                Style::Blocky => (1.25, 0.018),
                Style::Segmented => (0.9, 0.01),
            };
            for s in [-1.0f32, 1.0] {
                let (a0, a1) = if s > 0.0 { (0.2, 0.85) } else { (-0.85, -0.2) };
                lame(&mut buf, &torso, Vec3::new(0.0, fit.neck - 0.17 + 0.039, 0.0), Vec3::Y, Vec3::Z, a0, a1, 0.003, 0.03 + th * 0.7 + 0.001, 0.002);
            }
            return buf.finish();
        }
        _ => return None,
    };
    match pk {
        Patch::Harness | Patch::PackStraps => {
            let straps = pk == Patch::Harness;
            for s in [-1.0f32, 1.0] {
                let x0 = s * if straps { 0.42 } else { 0.4 } * sx;
                // Over the shoulder, not up the neck.
                let shoulders = pts(&|p, b| (b.starts_with("spine") || b.starts_with("clavicle")) && p.y < fit.neck + 0.02);
                let cloud: Vec<Vec3> = shoulders.into_iter().filter(|p| (p.x - x0).abs() < 0.02).collect();
                if cloud.is_empty() {
                    continue;
                }
                let zc = cloud.iter().map(|p| p.z).sum::<f32>() / cloud.len() as f32;
                let c = Vec3::new(x0, fit.neck - 0.22, zc);
                let path: Vec<(Vec3, Vec3)> = outline(&cloud, c, Vec3::Z, Vec3::Y, -1.2, std::f32::consts::PI + 1.2, 40)
                    .into_iter()
                    .filter(|(p, _)| {
                        let front = p.z > zc;
                        if straps { p.y > fit.waist + 0.0 } else if front { p.y > fit.neck - 0.32 } else { p.y > fit.neck - 0.12 }
                    })
                    .collect();
                sweep(&mut buf, &path, Vec3::X, 0.02, if straps { 0.03 } else { 0.034 }, 0.007, false, &cloud);
                let _ = side_x(s);
            }
            if straps {
                // Chest strap, waist belt, leg loops.
                let y = fit.neck - 0.24;
                let cloud: Vec<Vec3> = torso.iter().copied().filter(|p| (p.y - y).abs() < 0.02).collect();
                if !cloud.is_empty() {
                    let zc = cloud.iter().map(|p| p.z).sum::<f32>() / cloud.len() as f32;
                    let path = outline(&cloud, Vec3::new(0.0, y, zc), Vec3::Z, Vec3::X, -0.6, 0.6, 14);
                    sweep(&mut buf, &path, Vec3::Y, 0.016, 0.03, 0.007, false, &cloud);
                }
                let y = fit.waist + 0.01;
                let cloud: Vec<Vec3> = torso.iter().copied().filter(|p| (p.y - y).abs() < 0.02).collect();
                band(&mut buf, &cloud, Vec3::new(0.0, y, 0.0), Vec3::Y, 0.02, 0.03, 0.007);
                for s in ["l", "r"] {
                    let y = fit.hip - 0.13;
                    let cloud = pts(&|p, b| b.starts_with("thigh") && b.ends_with(s) && (p.y - y).abs() < 0.02);
                    band(&mut buf, &cloud, Vec3::new(0.0, y, 0.0), Vec3::Y, 0.016, 0.024, 0.006);
                }
            }
        }
        Patch::Belt => {
            let y = fit.waist - 0.01;
            let cloud = pts(&|p, b| (b == "pelvis" || b.starts_with("spine_01")) && (p.y - y).abs() < 0.02);
            band(&mut buf, &cloud, Vec3::new(0.0, y, 0.0), Vec3::Y, 0.024, 0.04, 0.01);
            // The buckle.
            if let Some(front) = cloud.iter().copied().max_by(|a, b| a.z.total_cmp(&b.z)) {
                let c = Vec3::new(0.0, y, front.z + 0.055);
                let sk = skin(front);
                buf.cube(c, Vec3::new(0.026, 0.02, 0.005), &move |_| sk);
            }
        }
        Patch::Reflective => {
            for s in ["l", "r"] {
                let sign = if s == "l" { 1.0 } else { -1.0 };
                for xa in [fit.elbow_x - 0.07, fit.elbow_x + 0.09] {
                    let x0 = sign * xa;
                    let cloud = pts(&|p, b| (b.starts_with("upperarm") || b.starts_with("lowerarm")) && b.ends_with(s) && (p.x - x0).abs() < 0.015);
                    band(&mut buf, &cloud, Vec3::new(x0, 0.0, 0.0), Vec3::X, 0.014, 0.024, 0.004);
                }
                for y in [fit.knee - 0.16, fit.knee + 0.15] {
                    let cloud = pts(&|p, b| (b.starts_with("calf") || b.starts_with("thigh")) && b.ends_with(s) && (p.y - y).abs() < 0.015);
                    band(&mut buf, &cloud, Vec3::new(0.0, y, 0.0), Vec3::Y, 0.016, 0.03, 0.004);
                }
            }
        }
        Patch::Zipper => {
            let cloud: Vec<Vec3> = torso.iter().copied().filter(|p| p.x.abs() < 0.015).collect();
            if !cloud.is_empty() {
                let c = Vec3::new(0.0, (fit.waist + fit.neck) * 0.5, cloud.iter().map(|p| p.z).sum::<f32>() / cloud.len() as f32);
                let path: Vec<(Vec3, Vec3)> = outline(&cloud, c, Vec3::Z, Vec3::Y, -1.0, 1.3, 30).into_iter().filter(|(p, _)| p.y > fit.waist - 0.05 && p.y < fit.neck - 0.01).collect();
                sweep(&mut buf, &path, Vec3::X, 0.006, 0.022, 0.004, false, &cloud);
            }
        }
        Patch::ChestPockets => {
            for s in [-1.0f32, 1.0] {
                let c = Vec3::new(s * 0.52 * sx, fit.neck - 0.25, 0.0);
                pad(&mut buf, &torso, c, Vec3::Z, Vec3::X, Vec2::new(0.034, 0.05), 0.046, 0.012);
            }
        }
        Patch::ThighPockets => {
            for s in ["l", "r"] {
                let sign = if s == "l" { 1.0 } else { -1.0 };
                let cloud = pts(&|_, b| b.starts_with("thigh") && b.ends_with(s));
                let y = fit.knee + (fit.hip - fit.knee) * 0.38;
                let zc = cloud.iter().filter(|p| (p.y - y).abs() < 0.03).map(|p| p.z).sum::<f32>() / cloud.iter().filter(|p| (p.y - y).abs() < 0.03).count().max(1) as f32;
                pad(&mut buf, &cloud, Vec3::new(0.0, y, zc), Vec3::X * sign, Vec3::Z, Vec2::new(0.06, 0.075), 0.02, 0.014);
            }
        }
        Patch::KneePads => {
            for s in ["l", "r"] {
                let cloud = pts(&|_, b| (b.starts_with("calf") || b.starts_with("thigh")) && b.ends_with(s));
                let x = jx(&format!("calf_{s}")).map(|p| p.x).unwrap_or(0.1);
                pad(&mut buf, &cloud, Vec3::new(x, fit.knee, 0.0), Vec3::Z, Vec3::X, Vec2::new(0.05, 0.07), 0.022, 0.02);
            }
        }
        Patch::ShoulderBoards => {
            for s in ["l", "r"] {
                let sign = if s == "l" { 1.0 } else { -1.0 };
                let cloud = pts(&|_, b| (b.starts_with("clavicle") || b.starts_with("upperarm")) && b.ends_with(s));
                let zc = cloud.iter().map(|p| p.z).sum::<f32>() / cloud.len().max(1) as f32;
                pad(&mut buf, &cloud, Vec3::new(sign * (sx - 0.03), 0.0, zc), Vec3::Y, Vec3::X, Vec2::new(0.06, 0.03), 0.036, 0.008);
            }
        }
        Patch::Yoke => {
            let y = fit.neck - 0.09;
            lame(&mut buf, &torso, Vec3::new(0.0, y, 0.0), Vec3::Y, Vec3::Z, -1.35, 1.35, 0.05, 0.038, 0.004);
            lame(&mut buf, &torso, Vec3::new(0.0, y, 0.0), Vec3::Y, Vec3::Z, std::f32::consts::PI - 1.35, std::f32::consts::PI + 1.35, 0.05, 0.038, 0.004);
            for s in ["l", "r"] {
                let sign = if s == "l" { 1.0 } else { -1.0 };
                let arm = pts(&|_, b| b.starts_with("upperarm") && b.ends_with(s));
                lame(&mut buf, &arm, Vec3::new(sign * (sx + 0.02), 0.0, 0.0), Vec3::X, Vec3::Y, -1.7, 1.7, 0.045, 0.042, 0.004);
            }
        }
        Patch::SidePanels => {
            for sign in [-1.0f32, 1.0] {
                // Down the torso side...
                let mut path = Vec::new();
                for k in 0..14 {
                    let y = fit.waist + 0.02 + (fit.neck - 0.22 - fit.waist - 0.02) * k as f32 / 13.0;
                    let slice: Vec<&Vec3> = torso.iter().filter(|p| (p.y - y).abs() < 0.015).collect();
                    if let Some(q) = slice.iter().copied().max_by(|a, b| (a.x * sign).total_cmp(&(b.x * sign))) {
                        path.push((*q, Vec3::X * sign));
                    }
                }
                sweep(&mut buf, &path, Vec3::Z, 0.028, 0.026, 0.004, false, &torso);
                // ...and down the outside of the leg.
                let s = if sign > 0.0 { "l" } else { "r" };
                let leg = pts(&|_, b| (b.starts_with("thigh") || b.starts_with("calf")) && b.ends_with(s));
                let mut path = Vec::new();
                for k in 0..20 {
                    let y = fit.hip - 0.06 - (fit.hip - 0.06 - fit.ankle - 0.2) * k as f32 / 19.0;
                    let slice: Vec<&Vec3> = leg.iter().filter(|p| (p.y - y).abs() < 0.015).collect();
                    if let Some(q) = slice.iter().copied().max_by(|a, b| (a.x * sign).total_cmp(&(b.x * sign))) {
                        let flare = smoothstep(fit.knee + 0.1, fit.ankle + 0.1, y) * 0.03;
                        path.push((*q + Vec3::X * sign * flare, Vec3::X * sign));
                    }
                }
                sweep(&mut buf, &path, Vec3::Z, 0.022, 0.024, 0.004, false, &leg);
            }
        }
        Patch::Bellows => {
            for s in ["l", "r"] {
                let sign = if s == "l" { 1.0 } else { -1.0 };
                let arm = pts(&|_, b| (b.starts_with("upperarm") || b.starts_with("lowerarm")) && b.ends_with(s));
                for d in [-0.035f32, -0.012, 0.012, 0.035] {
                    band(&mut buf, &arm.iter().copied().filter(|p| (p.x - sign * (fit.elbow_x + d)).abs() < 0.015).collect::<Vec<_>>(), Vec3::new(sign * (fit.elbow_x + d), 0.0, 0.0), Vec3::X, 0.007, 0.045, 0.01);
                }
                let leg = pts(&|_, b| (b.starts_with("thigh") || b.starts_with("calf")) && b.ends_with(s));
                for d in [-0.04f32, -0.014, 0.014, 0.04] {
                    let y = fit.knee + d;
                    band(&mut buf, &leg.iter().copied().filter(|p| (p.y - y).abs() < 0.015).collect::<Vec<_>>(), Vec3::new(0.0, y, 0.0), Vec3::Y, 0.008, 0.045, 0.01);
                }
            }
            for d in [0.0f32, 0.03, 0.06] {
                let y = fit.waist + 0.03 + d;
                band(&mut buf, &torso.iter().copied().filter(|p| (p.y - y).abs() < 0.015).collect::<Vec<_>>(), Vec3::new(0.0, y, 0.0), Vec3::Y, 0.009, 0.045, 0.01);
            }
        }
        Patch::ShoulderRings => {
            for s in ["l", "r"] {
                let sign = if s == "l" { 1.0 } else { -1.0 };
                let x = sign * (sx + 0.03);
                let arm = pts(&|p, b| b.starts_with("upperarm") && b.ends_with(s) && (p.x - x).abs() < 0.015);
                band(&mut buf, &arm, Vec3::new(x, 0.0, 0.0), Vec3::X, 0.012, 0.05, 0.016);
            }
        }
        Patch::Cuffs => {
            for s in ["l", "r"] {
                let sign = if s == "l" { 1.0 } else { -1.0 };
                let x = sign * (fit.wrist_x - 0.06);
                let arm = pts(&|p, b| b.starts_with("lowerarm") && b.ends_with(s) && (p.x - x).abs() < 0.015);
                band(&mut buf, &arm, Vec3::new(x, 0.0, 0.0), Vec3::X, 0.022, 0.04, 0.012);
            }
        }
        Patch::ChestPlate => {
            pad(&mut buf, &torso, Vec3::new(0.0, fit.neck - 0.17, 0.0), Vec3::Z, Vec3::X, Vec2::new(0.11, 0.08), 0.048, 0.022);
        }
        Patch::Hoses => {
            // Corrugated hoses from the chest unit, under the arms, round to the pack.
            for sign in [-1.0f32, 1.0] {
                let y = fit.neck - 0.2;
                let slice: Vec<&Vec3> = torso.iter().filter(|p| (p.y - y).abs() < 0.02).collect();
                if slice.is_empty() {
                    continue;
                }
                let front = slice.iter().map(|p| p.z).fold(-1.0, f32::max);
                let back = slice.iter().map(|p| p.z).fold(1.0, f32::min);
                let side = slice.iter().map(|p| p.x * sign).fold(0.0, f32::max);
                let a = Vec3::new(sign * 0.055, y, front + 0.07);
                let b = Vec3::new(sign * (side + 0.06), y - 0.04, (front + back) * 0.5);
                let c = Vec3::new(sign * 0.1, y + 0.03, back - 0.1);
                let n = 24;
                let path: Vec<Vec3> = (0..=n).map(|k| {
                    let t = k as f32 / n as f32;
                    // A quadratic curve through the side point.
                    let ctrl = b * 2.0 - (a + c) * 0.5;
                    a * (1.0 - t) * (1.0 - t) + ctrl * 2.0 * t * (1.0 - t) + c * t * t
                }).collect();
                let rings: Vec<Vec<Vec3>> = path.iter().enumerate().map(|(k, p)| {
                    let tan = (path[(k + 1).min(n)] - path[k.saturating_sub(1)]).normalize_or(Vec3::Z);
                    let e1 = tan.cross(Vec3::Y).normalize_or(Vec3::X);
                    let e2 = tan.cross(e1);
                    let r = 0.011 * (1.0 + 0.18 * ((k as f32) * 2.1).sin().abs());
                    (0..10).map(|j| { let a = j as f32 / 10.0 * std::f32::consts::TAU; *p + (e1 * a.cos() + e2 * a.sin()) * r }).collect()
                }).collect();
                let mut closed = rings.clone();
                for r in &mut closed {
                    r.push(r[0]);
                }
                let _ = closed;
                buf.loft(&rings, (true, true), &|q| skin(q));
            }
        }
        Patch::WristPad(m) | Patch::WristScreen(m) => {
            let screen = matches!(pk, Patch::WristScreen(_));
            let (base, thick, half) = if screen { (0.0595, 0.0015, 0.76) } else { (0.045, 0.014, 1.0) };
            match m {
                // Left forearm, on top.
                0 | 1 => {
                    let side = if m == 0 { "l" } else { "r" };
                    let sign = if m == 0 { 1.0 } else { -1.0 };
                    let arm = pts(&|_, b| b.starts_with("lowerarm") && b.ends_with(side));
                    let x = sign * (fit.elbow_x + (fit.wrist_x - fit.elbow_x) * 0.55);
                    let band: Vec<&Vec3> = arm.iter().filter(|p| (p.x - x).abs() < 0.02).collect();
                    let zc = band.iter().map(|p| p.z).sum::<f32>() / band.len().max(1) as f32;
                    // Maker 1 wears it on the inside of the right wrist, facing you.
                    let out = if m == 0 { Vec3::Y } else { Vec3::Z };
                    let yc = band.iter().map(|p| p.y).sum::<f32>() / band.len().max(1) as f32;
                    let c = if m == 0 { Vec3::new(x, 0.0, zc) } else { Vec3::new(x, yc, 0.0) };
                    pad(&mut buf, &arm, c, out, Vec3::X, Vec2::new(0.05, 0.028) * half, base, thick);
                }
                // On the outside of the left upper arm.
                2 => {
                    let arm = pts(&|_, b| b.starts_with("upperarm") && b.ends_with("l"));
                    let x = (sx + fit.elbow_x) * 0.5;
                    let band: Vec<&Vec3> = arm.iter().filter(|p| (p.x - x).abs() < 0.02).collect();
                    let zc = band.iter().map(|p| p.z).sum::<f32>() / band.len().max(1) as f32;
                    pad(&mut buf, &arm, Vec3::new(x, 0.0, zc), Vec3::Y, Vec3::X, Vec2::new(0.045, 0.03) * half, base, thick);
                }
                // A chest control panel, low on the left.
                _ => {
                    pad(&mut buf, &torso, Vec3::new(0.07, fit.waist + 0.17, 0.0), Vec3::Z, Vec3::X, Vec2::new(0.045, 0.035) * half, base + 0.01, thick);
                }
            }
        }
        Patch::StatusLights(m) => {
            let spots: Vec<Vec3> = match m {
                // A row on the left chest.
                0 => (0..3).map(|k| Vec3::new(0.06 + k as f32 * 0.022, fit.neck - 0.1, 0.0)).collect(),
                // A column on the right chest.
                1 => (0..4).map(|k| Vec3::new(-0.12, fit.neck - 0.1 - k as f32 * 0.02, 0.0)).collect(),
                // High on the collar, both sides.
                2 => [-0.07f32, -0.05, 0.05, 0.07].iter().map(|x| Vec3::new(*x, fit.neck - 0.045, 0.0)).collect(),
                // Across the belly, over the belt.
                _ => (0..5).map(|k| Vec3::new(-0.04 + k as f32 * 0.02, fit.waist + 0.035, 0.0)).collect(),
            };
            for c in spots {
                pad(&mut buf, &torso, c, Vec3::Z, Vec3::X, Vec2::new(0.006, 0.004), 0.05, 0.003);
            }
        }
        Patch::Backpack => {
            // Below the shoulder line, so its top never shows over them.
            let c = Vec3::new(0.0, (fit.waist + fit.neck) * 0.5 - 0.01, 0.0);
            pad(&mut buf, &torso, c, Vec3::NEG_Z, Vec3::X, Vec2::new(0.14, 0.17), 0.03, 0.1);
        }
    }
    buf.finish()
}

/// What each helmet piece is made of.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum HelmetMat {
    /// Clear (bubble helmets).
    Glass,
    /// Dark tinted visor.
    Smoke,
    Shell,
    Visor,
    Trim,
    Dark,
    Glow,
}

/// A rigid mesh (no skin) from positions and triangles: smooth normals,
/// spherical-ish UVs.
fn static_mesh(p: Vec<Vec3>, idx: Vec<u32>) -> Mesh {
    let mut acc = vec![Vec3::ZERO; p.len()];
    for t in idx.chunks_exact(3) {
        let f = (p[t[1] as usize] - p[t[0] as usize]).cross(p[t[2] as usize] - p[t[0] as usize]);
        for &i in t {
            acc[i as usize] += f;
        }
    }
    let n: Vec<[f32; 3]> = acc.iter().map(|v| v.normalize_or(Vec3::Y).to_array()).collect();
    let uv: Vec<[f32; 2]> = p.iter().map(|q| [q.x * 4.0 + 0.5, q.y * 4.0]).collect();
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, p.iter().map(|v| v.to_array()).collect::<Vec<_>>())
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, n)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_indices(Indices::U32(idx))
}

/// Helmet styles (1-4; 0 means "the outfit's own").
pub const HELMET_NAMES: [&str; 5] = ["OUTFIT DEFAULT", "WRAP VISOR", "BUBBLE", "CHEVRON", "BAND"];

/// Each outfit's own helmet.
pub fn default_helmet(outfit: u8) -> u8 {
    [1, 3, 1, 3, 4, 4, 3, 4, 1, 2, 1, 3, 1][outfit as usize % PLAYER_OUTFITS]
}

/// A pressure helmet in T-pose model space round a head centred at height
/// `cy`, in one of several makes: shell, window, frame, and lights placed
/// differently for each.
pub fn helmet_parts(cy: f32, style: u8) -> Vec<(Mesh, HelmetMat)> {
    let c = Vec3::new(0.0, cy, 0.012);
    // (rx, ry up, ry down, rz, squareness)
    let (rx, ry_up, ry_down, rz, ex) = match style {
        2 => (0.168, 0.178, 0.19, 0.178, 1.0),

        _ => (0.143, 0.154, 0.182, 0.16, 0.85),
    };
    let pt = |th: f32, ph: f32, k: f32| -> Vec3 {
        let sp = |v: f32| v.signum() * v.abs().powf(ex);
        let (cp, sp_) = (ph.cos(), ph.sin());
        let ry = if sp_ >= 0.0 { ry_up } else { ry_down };
        c + Vec3::new(rx * sp(cp * th.sin()), ry * sp(sp_), rz * sp(cp * th.cos())) * k
    };
    // The bubble gets far more faces: it's a clear sphere, every facet shows.
    let (nt, np) = if style == 2 { (128usize, 64usize) } else { (112, 56) };
    let (p0, p1) = (-0.95f32, std::f32::consts::FRAC_PI_2);
    let theta = move |i: usize| -std::f32::consts::PI + std::f32::consts::TAU * i as f32 / nt as f32;
    let phi = move |j: usize| p0 + (p1 - p0) * j as f32 / np as f32;
    let window = move |th: f32, ph: f32| match style {
        2 => th.abs() < 2.0 && ph > -0.55,
        // Chevron: the visor's lower edge rises toward the sides.
        3 => th.abs() < 0.95 && ph > -0.5 + 0.32 * th.abs() && ph < 0.4,
        // Band: a wide, shallow letterbox visor.
        4 => th.abs() < 1.2 && ph > -0.1 && ph < 0.3,
        _ => th.abs() < 0.95 && ph > -0.45 && ph < 0.42,
    };
    let frame = move |th: f32, ph: f32| {
        style != 2 && !window(th, ph) && match style {
            3 => th.abs() < 1.08 && ph > -0.6 + 0.32 * th.abs() && ph < 0.5,
            4 => th.abs() < 1.32 && ph > -0.2 && ph < 0.4,
            _ => th.abs() < 1.08 && ph > -0.55 && ph < 0.52,
        }
    };
    let crest = move |th: f32, ph: f32| matches!(style, 1 | 3 | 4) && ph > 0.25 && (th.abs() < 0.14 || (std::f32::consts::PI - th.abs()) < 0.14);
    let hud = move |th: f32, ph: f32| style == 1 && th.abs() < 0.6 && ph > 0.37 && ph < 0.42;
    // Shared vertices between neighbouring cells: smooth shading, no facets.
    let grid = |keep: &dyn Fn(f32, f32) -> bool, k: f32| -> Mesh {
        let mut p: Vec<Vec3> = Vec::new();
        let mut idx = Vec::new();
        let mut at: HashMap<(usize, usize), u32> = HashMap::new();
        let mut vert = |p: &mut Vec<Vec3>, i: usize, j: usize| -> u32 {
            *at.entry((i % nt, j)).or_insert_with(|| {
                p.push(pt(theta(i), phi(j), k));
                (p.len() - 1) as u32
            })
        };
        for i in 0..nt {
            for j in 0..np {
                let (ta, tb, pa, pb) = (theta(i), theta(i + 1), phi(j), phi(j + 1));
                if !keep((ta + tb) * 0.5, (pa + pb) * 0.5) {
                    continue;
                }
                let (a, b, c, d) = (vert(&mut p, i, j), vert(&mut p, i + 1, j), vert(&mut p, i + 1, j + 1), vert(&mut p, i, j + 1));
                idx.extend([a, b, c, a, c, d]);
            }
        }
        static_mesh(p, idx)
    };
    let cube = |at: Vec3, h: Vec3| Cuboid::new(h.x * 2.0, h.y * 2.0, h.z * 2.0).mesh().build().translated_by(at);
    let strip = |th: f32, ph0: f32, ph1: f32, w: f32, k: f32| -> Mesh {
        let mut p = Vec::new();
        let mut idx = Vec::new();
        for n in 0..8 {
            let (a, b) = (ph0 + (ph1 - ph0) * n as f32 / 8.0, ph0 + (ph1 - ph0) * (n + 1) as f32 / 8.0);
            let base = p.len() as u32;
            p.extend([pt(th - w, a, k), pt(th + w, a, k), pt(th + w, b, k), pt(th - w, b, k)]);
            idx.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
        }
        static_mesh(p, idx)
    };
    let mut out = vec![
        (grid(&|t, p| !window(t, p) && !frame(t, p) && !crest(t, p), 1.0), HelmetMat::Shell),
        (grid(&|t, p| window(t, p) && !hud(t, p), 1.012), match style { 2 => HelmetMat::Glass, 3 => HelmetMat::Smoke, _ => HelmetMat::Visor }),
    ];
    if style != 2 {
        out.push((grid(&|t, p| frame(t, p), 1.03), HelmetMat::Trim));
    }
    if matches!(style, 1 | 3 | 4) {
        out.push((grid(&|t, p| crest(t, p) && !frame(t, p), 1.035), HelmetMat::Dark));
    }
    if style == 1 {
        out.push((grid(&|t, p| hud(t, p), 1.014), HelmetMat::Glow));
    }
    // Neck ring (heavier on the bubble and industrial makes).
    // Neck ring: snug round the neck, above the shoulders.
    let (ring_r, ring_t) = if style == 2 { (0.112, 0.014) } else { (0.098, 0.012) };
    out.push((Torus::new(ring_t, ring_r).mesh().build().scaled_by(Vec3::new(1.0, 1.0, 1.1)).translated_by(Vec3::new(0.0, cy - 0.165, 0.0)), HelmetMat::Trim));
    match style {
        // Wrap visor: ear pods with status lights, temple lamps, chin ports,
        // a crown beacon, a row under the visor, side strips.
        1 => {
            for s in [-1.0f32, 1.0] {
                let x = s * (rx + 0.012);
                out.push((Cylinder::new(0.048, 0.03).mesh().build().rotated_by(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)).translated_by(Vec3::new(x, cy - 0.01, 0.0)), HelmetMat::Trim));
                out.push((cube(Vec3::new(x + s * 0.016, cy - 0.01, 0.0), Vec3::new(0.002, 0.004, 0.013)), HelmetMat::Glow));
                let lamp = pt(s * 1.18, 0.28, 1.04);
                out.push((cube(lamp, Vec3::new(0.015, 0.012, 0.015)), HelmetMat::Dark));
                out.push((cube(lamp + Vec3::new(0.0, 0.0, 0.016), Vec3::new(0.01, 0.007, 0.002)), HelmetMat::Glow));
                out.push((Cylinder::new(0.018, 0.035).mesh().build().rotated_by(Quat::from_rotation_x(1.2)).translated_by(pt(s * 0.55, -0.62, 1.02)), HelmetMat::Dark));
                out.push((strip(s * 1.58, -0.15, 0.57, 0.035, 1.04), HelmetMat::Glow));
            }
            out.push((cube(pt(std::f32::consts::PI, 1.05, 1.05), Vec3::new(0.009, 0.004, 0.015)), HelmetMat::Glow));
            for k in [-0.25f32, 0.0, 0.25] {
                out.push((cube(pt(k, -0.5, 1.035), Vec3::new(0.005, 0.002, 0.002)), HelmetMat::Glow));
            }
        }
        // Bubble: clear dome over a soft cap; two lights on the collar.
        2 => {
            out.push((Sphere::new(0.105).mesh().uv(20, 12).scaled_by(Vec3::new(1.0, 0.6, 1.05)).translated_by(Vec3::new(0.0, cy + 0.06, -0.02)), HelmetMat::Dark));
            for s in [-1.0f32, 1.0] {
                out.push((cube(Vec3::new(s * 0.09, cy - 0.17, 0.1), Vec3::new(0.012, 0.008, 0.008)), HelmetMat::Glow));
            }
            out.push((cube(Vec3::new(0.0, cy - 0.175, -0.14), Vec3::new(0.04, 0.02, 0.015)), HelmetMat::Trim));
        }
        // Chevron: the wrap shell with ear pods, a light bar along the brow
        // above the visor and two lights under the chin.
        3 => {
            for s in [-1.0f32, 1.0] {
                let x = s * (rx + 0.012);
                out.push((Cylinder::new(0.044, 0.026).mesh().build().rotated_by(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)).translated_by(Vec3::new(x, cy - 0.01, 0.0)), HelmetMat::Trim));
                out.push((cube(pt(s * 0.3, -0.72, 1.03), Vec3::new(0.005, 0.003, 0.003)), HelmetMat::Glow));
            }
            out.push((strip(0.0, 0.56, 0.6, 0.75, 1.036), HelmetMat::Glow));
        }
        // Band: the wrap shell with ear pods, vertical light strips on the
        // cheeks below the visor, and a pair of crown lights.
        _ => {
            for s in [-1.0f32, 1.0] {
                let x = s * (rx + 0.012);
                out.push((Cylinder::new(0.044, 0.026).mesh().build().rotated_by(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)).translated_by(Vec3::new(x, cy - 0.01, 0.0)), HelmetMat::Trim));
                out.push((strip(s * 0.85, -0.55, -0.25, 0.03, 1.035), HelmetMat::Glow));
                out.push((cube(pt(s * 0.25, 1.0, 1.04), Vec3::new(0.006, 0.003, 0.008)), HelmetMat::Glow));
            }
        }
    }
    out
}

/// Colours the customizer offers (index 0 = keep the outfit's own).
pub const PALETTE: [(&str, [f32; 3]); 13] = [
    ("OUTFIT DEFAULT", [0.0, 0.0, 0.0]),
    ("BLACK", [0.05, 0.05, 0.06]),
    ("CHARCOAL", [0.15, 0.15, 0.16]),
    ("GREY", [0.4, 0.41, 0.42]),
    ("WHITE", [0.84, 0.85, 0.83]),
    ("NAVY", [0.08, 0.11, 0.22]),
    ("SLATE", [0.22, 0.28, 0.34]),
    ("OLIVE", [0.27, 0.3, 0.18]),
    ("SAND", [0.62, 0.55, 0.42]),
    ("RUST", [0.5, 0.24, 0.1]),
    ("HAZARD", [0.84, 0.63, 0.06]),
    ("TEAL", [0.1, 0.38, 0.4]),
    ("COPPER", [0.55, 0.33, 0.2]),
];
pub const LIGHTS: [(&str, [f32; 3]); 7] = [
    ("OUTFIT DEFAULT", [0.0, 0.0, 0.0]),
    ("CYAN", [0.3, 0.85, 1.0]),
    ("GREEN", [0.3, 1.0, 0.4]),
    ("AMBER", [1.0, 0.65, 0.15]),
    ("WHITE", [0.9, 0.95, 1.0]),
    ("VIOLET", [0.65, 0.4, 1.0]),
    ("RED", [1.0, 0.25, 0.2]),
];
pub const ARMOUR_NAMES: [&str; 5] = ["OUTFIT DEFAULT", "NONE", "LIGHT (ROUNDED)", "HEAVY (BLOCKY)", "SEGMENTED"];
pub const BOOT_NAMES: [&str; 5] = ["OUTFIT DEFAULT", "WORK BOOTS", "TALL BOOTS", "MAG BOOTS", "FLIGHT BOOTS"];

fn pal(i: u8) -> Option<Color> {
    (i > 0).then(|| { let c = PALETTE[i as usize % PALETTE.len()].1; Color::srgb(c[0], c[1], c[2]) })
}

/// Apply the customizer's choices to an outfit.
fn customize(mut w: Vec<(Garment, Color)>, look: &crate::player::PlayerLook) -> Vec<(Garment, Color)> {
    use Garment::*;
    if look.boots > 0 {
        let b = [Boots, Boots, HighBoots, MagBoots, FlightBoots][look.boots as usize % 5];
        let tall = b != Boots;
        for (g, _) in &mut w {
            if matches!(g, Boots | HighBoots | MagBoots | FlightBoots) {
                *g = b;
            }
            // Tall boots want trousers tucked in; ankle boots want them over.
            if tall && *g == Trousers {
                *g = Breeches;
            } else if !tall && *g == Breeches {
                *g = Trousers;
            }
        }
    }
    if look.armour > 0 {
        w.retain(|(g, _)| !matches!(g, Armor(..) | ArmorLights(_)));
        let style = match look.armour {
            2 => Some(Style::Rounded),
            3 => Some(Style::Blocky),
            4 => Some(Style::Segmented),
            _ => None,
        };
        if let Some(st) = style {
            w.extend(armor(st, &[Plate::Chest, Plate::Pauldrons, Plate::Bracers, Plate::Thighs, Plate::Knees], Color::srgb(0.55, 0.56, 0.57)));
        }
    }
    let light = (look.lights > 0).then(|| { let c = LIGHTS[look.lights as usize % LIGHTS.len()].1; Color::srgb(c[0], c[1], c[2]) });
    for (g, c) in &mut w {
        let main = TOPS.contains(g) || LEGS.contains(g);
        let trim = matches!(g, Vest | Patch(self::Patch::Yoke | self::Patch::SidePanels | self::Patch::Harness | self::Patch::ChestPockets | self::Patch::ThighPockets | self::Patch::KneePads | self::Patch::Belt));
        let hard = matches!(g, Armor(..) | Patch(self::Patch::ChestPlate));
        let glow = matches!(g, ArmorLights(_) | Patch(self::Patch::StatusLights(_)) | Part(self::Part::ChestLights));
        let pick = if main { pal(look.primary) } else if trim { pal(look.secondary) } else if hard { pal(look.plate) } else if glow { light } else { None };
        if let Some(n) = pick {
            *c = n;
        }
    }
    // The pack matches the suit's trim.
    let trim = w.iter().find(|(g, _)| matches!(g, Vest | Patch(self::Patch::Yoke | self::Patch::SidePanels | self::Patch::Harness | self::Patch::Belt | self::Patch::ChestPockets | self::Patch::ThighPockets))).map(|x| x.1);
    if let Some(t) = trim {
        for (g, c) in &mut w {
            if matches!(g, Patch(self::Patch::Backpack)) {
                *c = t;
            } else if matches!(g, Part(self::Part::PackPockets)) {
                *c = Color::from(Hsla::from(t).with_lightness((Hsla::from(t).lightness * 0.8).max(0.04)));
            }
        }
    }
    w
}

/// Which build a body gets: 0 human (and you), 1 Tessari (slender),
/// 2 Vorr (heavy), 3 anyone else.
fn build_class(rig: &RigModel) -> u8 {
    match rig.morph.as_ref().map(|m| m.key).unwrap_or(500) {
        100..200 => 1,
        200..300 => 2,
        k if k >= 1000 => 3,
        _ => 0,
    }
}

/// Take the bodybuilder out of the base mesh: thinner arms, flatter chest,
/// abs and lats, slimmer thighs. Each bone's change is blended by the
/// vertex's skin weights, so there are no creases where bones meet.
fn slim(src: &Mesh, joints: &[String], rest: &[Vec3], class: u8) -> Mesh {
    let (f_arm, f_chest, f_lat, f_leg) = match class {
        1 => (0.8, 0.74, 0.8, 0.88),
        2 => (0.97, 0.95, 1.0, 1.0),
        3 => (0.88, 0.84, 0.88, 0.95),
        _ => (0.86, 0.8, 0.85, 0.93),
    };
    let mut m = src.clone();
    let (Some(VertexAttributeValues::Uint16x4(ji)), Some(VertexAttributeValues::Float32x4(jw))) = (src.attribute(Mesh::ATTRIBUTE_JOINT_INDEX).cloned(), src.attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT).cloned()) else { return m };
    let Some(VertexAttributeValues::Float32x3(pos)) = m.attribute_mut(Mesh::ATTRIBUTE_POSITION) else { return m };
    let chest_z = joints.iter().position(|j| j == "spine_03").and_then(|i| rest.get(i)).map(|p| p.z).unwrap_or(0.0);
    for (v, q) in pos.iter_mut().enumerate() {
        let p = Vec3::from(*q);
        let mut d = Vec3::ZERO;
        for k in 0..4 {
            let w = jw[v][k];
            if w <= 0.0 {
                continue;
            }
            let b = joints.get(ji[v][k] as usize).map(|s| s.as_str()).unwrap_or("");
            let j = rest.get(ji[v][k] as usize).copied().unwrap_or(Vec3::ZERO);
            let one = if b.starts_with("upperarm") || b.starts_with("lowerarm") {
                // Round the arm's own line (along X in the bind pose).
                let f = if b.starts_with("lowerarm") { (f_arm * 1.04f32).min(1.0) } else { f_arm };
                let off = Vec2::new(p.y - j.y, p.z - j.z);
                let n = off * f;
                Vec3::new(0.0, n.x - off.x, n.y - off.y)
            } else if b.starts_with("spine_02") || b.starts_with("spine_03") || b.starts_with("spine_01") {
                let mut dd = Vec3::ZERO;
                if p.z > chest_z {
                    let f = if b.starts_with("spine_01") { (f_chest * 1.08f32).min(1.0) } else { f_chest };
                    dd.z = (chest_z + (p.z - chest_z) * f) - p.z;
                }
                if p.x.abs() > 0.1 {
                    let nx = p.x.signum() * (0.1 + (p.x.abs() - 0.1) * f_lat);
                    dd.x = nx - p.x;
                }
                dd
            } else if b.starts_with("thigh") || b.starts_with("calf") {
                let f = if b.starts_with("calf") { (f_leg * 1.03f32).min(1.0) } else { f_leg };
                let off = Vec2::new(p.x - j.x, p.z - j.z);
                let n = off * f;
                Vec3::new(n.x - off.x, 0.0, n.y - off.y)
            } else {
                Vec3::ZERO
            };
            d += one * w;
        }
        *q = (p + d).to_array();
    }
    m
}
