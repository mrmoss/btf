//! Real characters: Quaternius' CC0 *Universal Base Characters*, dressed with
//! outfits baked by `tools/bake_outfits.py`, animated with the CC0 *Universal
//! Animation Library* 1 and 2 (same skeleton: the clips drive the bones
//! directly).
//!
//! The procedural humanoid from `humanoid.rs` still exists underneath as the
//! logical body (positions, hit spheres, ragdoll-free bookkeeping), but every
//! one of its meshes is hidden once the real model has loaded. Gear (helmet,
//! pack, harness, pouches, armour, the shoulder lamp) is rebuilt on the real
//! model's bones, and held weapons sit in its right hand.

use std::collections::HashMap;

use bevy::{
    animation::{AnimatedBy, AnimationTargetId},
    gltf::Gltf,
    light::NotShadowCaster,
    prelude::*,
    transform::TransformSystems,
};

use crate::humanoid::{HairPart, HelmetPart};
use bevy::app::AnimationSystems;

pub struct RigPlugin;

impl Plugin for RigPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, far_rigs);
        app.init_resource::<OutfitMaterials>()
            .init_resource::<crate::alien::UniverseSeed>()
            .add_systems(Startup, load_anims)
            .add_systems(Update, (build_graph, dress, bind_rig, skin_outfits, tint_hair, choose_anims, blend_anims, draw_weapons, reveal).chain())
            .add_systems(PostUpdate, (keep_scales, blade_stance, hold_items).chain().after(AnimationSystems).before(TransformSystems::Propagate))
            .add_systems(PostUpdate, arms_to_gun.after(TransformSystems::Propagate));
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Sex {
    Male,
    Female,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Kit {
    Player,
    Guard,
    Worker,
    Spacer,
    /// A wild beast's body: nothing worn.
    Beast,
}

impl Kit {
    pub(crate) fn file(self) -> &'static str {
        match self {
            Kit::Player => "player",
            Kit::Guard => "guard",
            Kit::Worker => "worker",
            Kit::Spacer | Kit::Beast => "spacer",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HairStyle {
    Buzzed,
    Parted,
    Beard,
    Long,
    Buns,
    BuzzedFemale,
}

impl HairStyle {
    fn file(self) -> &'static str {
        match self {
            HairStyle::Buzzed => "Hair_Buzzed",
            HairStyle::Parted => "Hair_SimpleParted",
            HairStyle::Beard => "Hair_Beard",
            HairStyle::Long => "Hair_Long",
            HairStyle::Buns => "Hair_Buns",
            HairStyle::BuzzedFemale => "Hair_BuzzedFemale",
        }
    }
}

/// Put on a humanoid root (from `humanoid::spawn`) to give it a real body.
#[derive(Component, Clone)]
pub struct Outfit {
    pub sex: Sex,
    /// Hair tint (the hair textures are pale, meant to be coloured).
    pub hair_color: Color,
    pub kit: Kit,
    pub hair: Vec<HairStyle>,
    /// Kept for callers; the whole block body is hidden now.
    pub hide: Vec<Handle<StandardMaterial>>,
    /// This is you: helmet, shoulder lamp, hair hides under the helmet.
    pub helmeted: bool,
    /// Proportions, skin and features (aliens, and everyday human variety).
    pub morph: Option<crate::alien::Morph>,
}

impl Outfit {
    pub fn for_look(sex: Sex, kit: Kit, hair: Vec<HairStyle>, look: &crate::humanoid::Look) -> Self {
        let _ = look;
        Self { sex, kit, hair, hide: Vec::new(), helmeted: false, hair_color: Color::srgb(0.12, 0.08, 0.05), morph: None }
    }
}

#[derive(Component)]
struct Dressed;

/// Died in vacuum: frost-pale skin, and the body stays as it fell (floating
/// ones locked limp mid-collapse; ones on a deck where they dropped).
#[derive(Component, Clone, Copy)]
pub struct Frozen {
    pub floating: bool,
}

/// The skinned model under a dressed humanoid.
#[derive(Component)]
pub struct RigModel {
    /// The humanoid root this model replaces.
    pub person: Entity,
    pub(crate) sex: Sex,
    pub(crate) kit: Kit,
    hair: Vec<HairStyle>,
    helmeted: bool,
    hair_color: Color,
    pub(crate) morph: Option<crate::alien::Morph>,
    /// The skeleton's root (carries the animation player), once loaded.
    pub armature: Option<Entity>,
}

/// A hair model, to be tinted once it loads.
#[derive(Component)]
struct HairTint(Color);

/// Bone scale to reapply after each animation frame (proportions).
#[derive(Component, Clone, Copy)]
pub(crate) struct KeepScale(pub(crate) Vec3);

/// A turn laid over a bone after every animation frame (in its own frame):
/// how digitigrade legs bend knees forward and stand on their toes.
#[derive(Component, Clone, Copy)]
pub(crate) struct Bend(pub(crate) Quat, pub(crate) Option<Quat>);

/// An item held in a model's right hand, kept pointing where its owner aims.
#[derive(Component)]
pub struct HeldItem {
    /// Whose facing (and, for you, look pitch) the item follows.
    pub owner: Entity,
    pub player: bool,
    /// Item-space point the right hand closes on (the pistol grip).
    pub grip: Vec3,
    /// Item-space point for the supporting left hand: a rifle's foregrip.
    /// None = a pistol, held two-handed at the grip.
    pub fore: Option<Vec3>,
    /// Item-space point of a long gun's stock butt: it goes in the shoulder.
    pub butt: Option<Vec3>,
    /// Your first-person arms: carried a little lower and further out.
    pub view: bool,
    /// Carried, not aimed (set each frame): pistol down at the side, rifle
    /// at low ready.
    pub relaxed: bool,
}

/// The copy of your body on the first-person camera: only its arms show.
#[derive(Component)]
pub struct FirstPersonRig;

/// A guard's rifle: `true` = the one in hand (shown on alert), `false` = slung.
#[derive(Component)]
pub struct DrawnOnAlert(pub bool);

fn draw_weapons(law: Res<crate::law::Law>, mut q: Query<(&DrawnOnAlert, &mut Visibility)>) {
    let alert = law.station > 0.0;
    for (d, mut vis) in &mut q {
        vis.set_if_neq(if d.0 == alert { Visibility::Inherited } else { Visibility::Hidden });
    }
}

/// Your shoulder lamp: the light comes from here; the lens glows when it's on.
#[derive(Component)]
pub struct LampSocket;
#[derive(Component)]
pub struct LampLens;

#[derive(Resource, Default)]
struct OutfitMaterials(Vec<((Sex, Kit, u32), Handle<StandardMaterial>)>);

/// Model faces +Z, the game's people face -Z.
const FLIP: Quat = Quat::from_xyzw(0.0, 1.0, 0.0, 0.0);
/// Model is 1.81 m tall; the humanoid is 1.78 m before physique scale.
const MODEL_SCALE: f32 = 1.78 / 1.81;

fn body_path(sex: Sex, kit: Kit, morph: Option<&crate::alien::Morph>) -> &'static str {
    // Every species wears the slender race body (Quaternius Fantasy Races
    // kit: same skeleton, so every animation fits), its head reshaped into
    // the species' own (sculpt.rs).
    match (morph.map(|m| m.key), sex) {
        (Some(100..500), Sex::Male) => "quaternius/races/Elf_Male.glb",
        (Some(100..500), Sex::Female) => "quaternius/races/Elf_Female.glb",
        // Uncatalogued species: the slender or the heavy body, head sculpted.
        (Some(k), sx) if k >= 1000 && kit != Kit::Beast => match (k % 2, sx) {
            (0, Sex::Male) => "quaternius/races/Elf_Male.glb",
            (0, Sex::Female) => "quaternius/races/Elf_Female.glb",
            (_, Sex::Male) => "quaternius/races/Orc_Male.glb",
            (_, Sex::Female) => "quaternius/races/Orc_Female.glb",
        },
        // Beasts: one of the race bodies, by their key.
        (Some(k), sx) if k >= 1000 => match (k % 4, sx) {
            (0, _) => "quaternius/races/Imp.glb",
            (1, _) => "quaternius/races/Puglin.glb",
            (2, Sex::Male) => "quaternius/races/Elf_Male.glb",
            (2, Sex::Female) => "quaternius/races/Elf_Female.glb",
            (_, Sex::Male) => "quaternius/races/Orc_Male.glb",
            (_, Sex::Female) => "quaternius/races/Orc_Female.glb",
        },
        (_, Sex::Male) => "quaternius/body/Superhero_Male_FullBody.gltf",
        (_, Sex::Female) => "quaternius/body/Superhero_Female_FullBody.gltf",
    }
}

/// A race-kit body mesh (Elf_Male_Body, Orc_Female_Body...).
pub(crate) fn is_race_body(name: &str) -> bool {
    name.ends_with("_Body") && (name.starts_with("Elf") || name.starts_with("Orc") || name.starts_with("Imp") || name.starts_with("Puglin"))
}

// ---------------------------------------------------------------------------
// Animation library and graph
// ---------------------------------------------------------------------------

/// Which part of the body a graph node animates.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Part {
    Full,
    /// Legs and hips only (the upper body is free to aim).
    Lower,
    /// Spine, arms and head only.
    Upper,
}

const LOWER_GROUP: u32 = 0;
const UPPER_GROUP: u32 = 1;

/// Clips used, from both libraries.
const CLIPS: &[&str] = &[
    "Idle_Loop",
    "Idle_Talking_Loop",
    "Idle_FoldArms_Loop",
    "Idle_TalkingPhone_Loop",
    "Idle_Torch_Loop",
    "Walk_Loop",
    "Jog_Fwd_Loop",
    "Sprint_Loop",
    "Crouch_Idle_Loop",
    "Crouch_Fwd_Loop",
    "Roll",
    "Jump_Loop",
    "Jump_Start",
    "Jump_Land",
    "Death01",
    "Driving_Loop",
    "Sitting_Idle_Loop",
    "Pistol_Idle_Loop",
    "Pistol_Aim_Neutral",
    "Pistol_Aim_Up",
    "Pistol_Aim_Down",
    "Interact",
    "Fixing_Kneeling",
    "Consume",
    "Idle_Rail_Loop",
    "Idle_No_Loop",
    "Yes",
    "Idle_Lantern_Loop",
    "Idle_Talking_Loop",
    "Swim_Fwd_Loop",
    "Swim_Idle_Loop",
];
/// Clips that also get legs-only and arms-only copies, for layering.
const LAYERED: &[&str] = &[
    "Jump_Loop",
    "Idle_Loop",
    "Walk_Loop",
    "Jog_Fwd_Loop",
    "Sprint_Loop",
    "Crouch_Idle_Loop",
    "Crouch_Fwd_Loop",
    "Pistol_Idle_Loop",
    "Pistol_Aim_Neutral",
    "Pistol_Aim_Up",
    "Pistol_Aim_Down",
];

#[derive(Resource)]
pub struct Anims {
    pub(crate) libs: [Handle<Gltf>; 2],
    pub(crate) graph: Option<Handle<AnimationGraph>>,
    pub(crate) nodes: HashMap<(&'static str, Part), AnimationNodeIndex>,
    masks_set: bool,
}

impl Anims {
    pub(crate) fn node(&self, name: &'static str, part: Part) -> Option<AnimationNodeIndex> {
        self.nodes.get(&(name, part)).or(self.nodes.get(&(name, Part::Full))).copied()
    }
    /// Which clip (and body part) a graph node plays.
    pub(crate) fn clip_of(&self, node: AnimationNodeIndex) -> Option<(&'static str, Part)> {
        self.nodes.iter().find(|(_, i)| **i == node).map(|(k, _)| *k)
    }
}

fn load_anims(mut commands: Commands, assets: Res<AssetServer>) {
    commands.insert_resource(Anims {
        libs: [assets.load("quaternius/anim/UAL1_Standard.glb"), assets.load("quaternius/anim/UAL2_Standard.glb")],
        graph: None,
        nodes: HashMap::new(),
        masks_set: false,
    });
}

/// Once both libraries are loaded: one shared graph with every clip as a
/// whole-body node, plus legs-only / arms-only copies for layering.
fn build_graph(mut anims: ResMut<Anims>, gltfs: Res<Assets<Gltf>>, mut graphs: ResMut<Assets<AnimationGraph>>) {
    if anims.graph.is_some() {
        return;
    }
    let (Some(a), Some(b)) = (gltfs.get(&anims.libs[0]), gltfs.get(&anims.libs[1])) else { return };
    let mut graph = AnimationGraph::new();
    let root = graph.root;
    let mut nodes = HashMap::new();
    for &name in CLIPS {
        let Some(clip) = a.named_animations.get(name).or(b.named_animations.get(name)).cloned() else {
            warn!("animation library has no clip {name}");
            continue;
        };
        nodes.insert((name, Part::Full), graph.add_clip(clip.clone(), 1.0, root));
        if LAYERED.contains(&name) {
            nodes.insert((name, Part::Lower), graph.add_clip_with_mask(clip.clone(), 1 << UPPER_GROUP, 1.0, root));
            nodes.insert((name, Part::Upper), graph.add_clip_with_mask(clip, 1 << LOWER_GROUP, 1.0, root));
        }
    }
    anims.nodes = nodes;
    anims.graph = Some(graphs.add(graph));
}

fn is_lower_body(bone: &str) -> bool {
    bone == "root" || bone == "pelvis" || ["thigh", "calf", "foot", "ball"].iter().any(|p| bone.starts_with(p))
}

/// The clips a character wants right now: (node, weight, playback speed, loops).
#[derive(Component, Default)]
pub struct AnimWants(pub Vec<(AnimationNodeIndex, f32, f32, bool)>);

// ---------------------------------------------------------------------------
// Dressing and binding
// ---------------------------------------------------------------------------

/// Puts the real model in the humanoid's place.
fn dress(
    mut commands: Commands,
    assets: Res<AssetServer>,
    people: Query<(Entity, &Outfit), Without<Dressed>>,
    children: Query<&Children>,
    meshes_q: Query<(), With<Mesh3d>>,
) {
    for (person, outfit) in &people {
        commands.entity(person).insert(Dressed);
        // The stand-in body never shows: the person is invisible until the
        // real model has loaded and is animating (no T-pose flash).
        for e in children.iter_descendants(person) {
            if meshes_q.contains(e) {
                commands.entity(e).insert(Visibility::Hidden);
            }
        }
        // Longer (or shorter) legs, scaled at the hip, would push the feet
        // through the floor (or lift them off it): raise the body to match.
        let hip = if outfit.sex == Sex::Female { 0.944 } else { 0.971 };
        let lift = outfit.morph.as_ref().map(|m| (m.legs - 1.0) * hip * MODEL_SCALE).unwrap_or(0.0);
        commands.spawn((
            RigModel {
                person,
                sex: outfit.sex,
                kit: outfit.kit,
                hair: outfit.hair.clone(),
                helmeted: outfit.helmeted,
                hair_color: outfit.hair_color,
                morph: outfit.morph.clone(),
                armature: None,
            },
            SceneRoot(assets.load(GltfAssetLabel::Scene(0).from_asset(body_path(outfit.sex, outfit.kit, outfit.morph.as_ref())))),
            Transform::from_xyz(0.0, lift, 0.0).with_rotation(FLIP).with_scale(Vec3::splat(MODEL_SCALE)),
            Visibility::Hidden,
            Reveal(3),
            ChildOf(person),
        ));
        // (A second pair of arms is grown on the model itself: limbs.rs.)
    }
}

/// Materials for strapped-on gear.
#[allow(dead_code)]
struct GearMats {
    shell: Handle<StandardMaterial>,
    visor: Handle<StandardMaterial>,
    webbing: Handle<StandardMaterial>,
    pack: Handle<StandardMaterial>,
    metal: Handle<StandardMaterial>,
    hivis: Handle<StandardMaterial>,
    plate: Handle<StandardMaterial>,
    lens: Handle<StandardMaterial>,
}

/// Once the model's scene has spawned: tag its bones for the animation
/// clips, hide the block body, bolt on gear, hair and alien features.
#[allow(clippy::too_many_arguments)]
fn bind_rig(
    mut commands: Commands,
    assets: Res<AssetServer>,
    mut anims: ResMut<Anims>,
    mut graphs: ResMut<Assets<AnimationGraph>>,
    mut models: Query<(Entity, &mut RigModel)>,
    children: Query<&Children>,
    names: Query<&Name>,
    transforms: Query<&Transform>,
    parents: Query<&ChildOf>,
    meshes_q: Query<(), With<Mesh3d>>,
    fp: Query<(), With<FirstPersonRig>>,
    others: Query<(), With<RigModel>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut gear_mats: Local<Option<GearMats>>,
) {
    let Some(graph_handle) = anims.graph.clone() else { return };
    let gm = gear_mats.get_or_insert_with(|| {
        let mut m = |c: Color, rough: f32, metal: f32| materials.add(StandardMaterial { base_color: c, perceptual_roughness: rough, metallic: metal, ..default() });
        GearMats {
            shell: m(Color::srgb(0.85, 0.4, 0.1), 0.45, 0.0),
            visor: m(Color::srgb(0.03, 0.04, 0.05), 0.06, 0.6),
            webbing: m(Color::srgb(0.12, 0.12, 0.11), 0.85, 0.0),
            pack: m(Color::srgb(0.2, 0.22, 0.2), 0.7, 0.2),
            metal: m(Color::srgb(0.45, 0.45, 0.44), 0.35, 0.8),
            hivis: m(Color::srgb(0.95, 0.5, 0.1), 0.5, 0.0),
            plate: m(Color::srgb(0.13, 0.15, 0.18), 0.5, 0.45),
            lens: materials.add(StandardMaterial { base_color: Color::srgb(0.9, 0.9, 0.8), emissive: LinearRgba::BLACK, ..default() }),
        }
    });
    for (model, mut rig) in &mut models {
        if rig.armature.is_some() {
            continue;
        }
        let Some(armature) = children.iter_descendants(model).find(|e| names.get(*e).is_ok_and(|n| n.as_str() == "Armature")) else { continue };
        let bones: Vec<(Entity, String)> = children.iter_descendants(armature).filter_map(|e| names.get(e).ok().map(|n| (e, n.to_string()))).collect();
        let Some(head) = bones.iter().find(|(_, n)| n == "Head").map(|b| b.0) else { continue };
        rig.armature = Some(armature);

        // Animation: tag every node with its name path from the Armature,
        // exactly as the library's clips address them.
        let armature_name = names.get(armature).unwrap().clone();
        let path_of = |e: Entity| -> Vec<Name> {
            let mut path = vec![names.get(e).unwrap().clone()];
            let mut cur = e;
            while let Ok(p) = parents.get(cur) {
                if p.parent() == armature {
                    break;
                }
                cur = p.parent();
                if let Ok(n) = names.get(cur) {
                    path.push(n.clone());
                }
            }
            path.push(armature_name.clone());
            path.reverse();
            path
        };
        let set_masks = !anims.masks_set;
        let mut graph = if set_masks { graphs.get_mut(&graph_handle) } else { None };
        commands.entity(armature).insert((AnimationTargetId::from_names([armature_name.clone()].iter()), AnimatedBy(armature)));
        for (e, name) in &bones {
            let id = AnimationTargetId::from_names(path_of(*e).iter());
            commands.entity(*e).insert((id, AnimatedBy(armature)));
            if let Some(g) = graph.as_mut() {
                g.add_target_to_mask_group(id, if is_lower_body(name) { LOWER_GROUP } else { UPPER_GROUP });
            }
        }
        if set_masks {
            anims.masks_set = true;
        }
        let idle = anims.node("Idle_Loop", Part::Full);
        let mut player = AnimationPlayer::default();
        if let Some(i) = idle {
            player.play(i).repeat();
        }
        commands.entity(armature).insert((player, AnimationGraphHandle(graph_handle.clone()), AnimWants::default()));

        // The block body (and its gear) goes; everything is on the real model now.
        let models_here: Vec<Entity> = children.iter_descendants(rig.person).filter(|e| others.contains(*e)).collect();
        let real: Vec<Entity> = models_here.iter().flat_map(|m| std::iter::once(*m).chain(children.iter_descendants(*m))).collect();
        for e in children.iter_descendants(rig.person) {
            if !real.contains(&e) && meshes_q.contains(e) {
                commands.entity(e).insert(Visibility::Hidden).remove::<(HairPart, HelmetPart)>();
            }
        }

        if fp.contains(rig.person) {
            // First-person arms: fold away the head, legs and torso (the
            // collarbones are scaled back up so the arms stay full size).
            for (e, name) in &bones {
                // Head and legs fold away; the torso and arms stay real, so the
                // arms reach the gun from true shoulders.
                let k = match name.as_str() {
                    "neck_01" | "thigh_l" | "thigh_r" => Some(0.001),
                    _ => None,
                };
                if let Some(k) = k {
                    commands.entity(*e).insert(KeepScale(Vec3::splat(k)));
                }
            }
            // Its folded-away body shouldn't throw shadows.
            for e in children.iter_descendants(model) {
                if meshes_q.contains(e) {
                    commands.entity(e).insert(NotShadowCaster);
                }
            }
            continue;
        }
        // Model-space bind transform of a node (the T-pose), to attach things
        // modelled around the whole body.
        let model_space = |e: Entity| -> Transform {
            let mut chain = vec![e];
            let mut cur = e;
            while let Ok(p) = parents.get(cur) {
                if p.parent() == model {
                    break;
                }
                cur = p.parent();
                chain.push(cur);
            }
            chain.iter().rev().fold(Transform::IDENTITY, |acc, e| acc * transforms.get(*e).copied().unwrap_or_default())
        };
        let bone = |n: &str| bones.iter().find(|(_, b)| b == n).map(|b| b.0);
        // A holder on a bone whose children are placed in T-pose model space.
        let holder = |commands: &mut Commands, b: Entity| commands.spawn((Transform::from_matrix(model_space(b).to_matrix().inverse()), Visibility::default(), ChildOf(b))).id();

        // Proportions: aliens, and everyday variety in humans.
        if let Some(m) = &rig.morph {
            for (e, name) in &bones {
                if let Some(k) = m.bone_scale3(name) {
                    commands.entity(*e).insert(KeepScale(k));
                }
                // Reverse-kneed: the knee bends backward like a bird's, the
                // heel stands high off the floor and the toes stay flat (the
                // hip stays where it was, so every clip still fits).
                if m.digitigrade {
                    let a = match name.as_str() {
                        "thigh_l" | "thigh_r" => Some(0.35),
                        "calf_l" | "calf_r" => Some(-0.7),
                        "foot_l" | "foot_r" => Some(1.05),
                        "ball_l" | "ball_r" => Some(0.8),
                        _ => None,
                    };
                    if let Some(a) = a {
                        commands.entity(*e).insert(Bend(Quat::from_rotation_x(a), None));
                    }
                }
            }
            let h = holder(&mut commands, head);
            // Under a helmet, head features are hidden with the hair.
            if rig.helmeted {
                commands.entity(h).insert(HairPart);
            }
            crate::alien::spawn_extras(&mut commands, &mut meshes, &mut materials, h, m);
            if let Some(pelvis) = bone("pelvis") {
                let p = holder(&mut commands, pelvis);
                crate::alien::spawn_tail(&mut commands, &mut meshes, &mut materials, p, m);
            }
        }
        for style in &rig.hair {
            let path = format!("quaternius/hair/{}.gltf", style.file());
            let mut e = commands.spawn((
                SceneRoot(assets.load(GltfAssetLabel::Scene(0).from_asset(path))),
                HairTint(rig.hair_color),
                Transform::from_matrix(model_space(head).to_matrix().inverse()),
                ChildOf(head),
            ));
            if rig.helmeted {
                e.insert(HairPart);
            }
        }

        // Gear, modelled in T-pose model space (face toward +Z, feet at y=0).
        let v = Vec3::new;
        let f = if rig.sex == Sex::Female { 0.96 } else { 1.0 };
        let mut put = |commands: &mut Commands, parent: Entity, mesh: Mesh, mat: &Handle<StandardMaterial>, t: Transform| {
            commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(mat.clone()), t, ChildOf(parent))).id()
        };
        let chest = bone("spine_03");
        let pelvis = bone("pelvis");
        if let (Some(chest), Some(pelvis)) = (chest, pelvis) {
            let c = holder(&mut commands, chest);
            let p = holder(&mut commands, pelvis);
            match rig.kit {
                Kit::Player => {
                    // The pack, straps, pockets and lamp are built onto the body
                    // mesh (clothes.rs); this is just where the beam starts.
                    let lamp = v(0.17, 1.39 * f, 0.1 * f);
                    let _ = (lamp, c);
                    // (The helmet is built onto the body: clothes.rs.)
                }
                Kit::Guard => {
                    // The plate carrier is part of the uniform texture; just a
                    // shoulder radio on top of it.
                    // A sidearm: holstered on the right hip, drawn on alert.
                    if let Ok(owner) = parents.get(rig.person) {
                        let gun = crate::guns::PISTOL;
                        let pistol = assets.load(GltfAssetLabel::Scene(0).from_asset(gun.path));
                        let held = commands
                            .spawn((
                                HeldItem { owner: owner.parent(), player: false, grip: Vec3::ZERO, fore: None, butt: None, view: false, relaxed: false },
                                DrawnOnAlert(true),
                                Transform::default(),
                                Visibility::Hidden,
                                ChildOf(rig.person),
                            ))
                            .id();
                        commands.spawn((SceneRoot(pistol.clone()), gun.model_transform(), ChildOf(held)));
                        // The holster, with the gun in it, muzzle down.
                        put(&mut commands, p, Cuboid::new(0.05, 0.17, 0.09).into(), &gm.webbing, Transform::from_xyz(-0.2, 0.88 * f, 0.0));
                        let holstered = commands
                            .spawn((DrawnOnAlert(false), Transform::from_xyz(-0.2, 0.95 * f, 0.0).with_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)), Visibility::Inherited, ChildOf(p)))
                            .id();
                        commands.spawn((SceneRoot(pistol), gun.model_transform(), ChildOf(holstered)));
                    }
                }
                Kit::Worker => {
                    // (Tool belt: built onto the body mesh, clothes.rs.)
                }
                Kit::Spacer => {
                    // (Satchel: built onto the body mesh, clothes.rs.)
                }
                Kit::Beast => {}
            }
            // (Armour is built from the body mesh itself: see clothes.rs.)
        }
    }
}

/// Frames to wait (after binding) before showing a model, so its first
/// animation pose is in place.
#[derive(Component)]
pub(crate) struct Reveal(u8);

fn reveal(mut commands: Commands, mut q: Query<(Entity, &RigModel, &mut Reveal, &mut Visibility)>) {
    for (e, rig, mut r, mut vis) in &mut q {
        if rig.armature.is_none() {
            continue;
        }
        if r.0 > 0 {
            r.0 -= 1;
            continue;
        }
        *vis = Visibility::Inherited;
        commands.entity(e).remove::<Reveal>();
    }
}

/// Alien and human-variety proportions survive every animation frame.
fn keep_scales(mut q: Query<(Option<&KeepScale>, Option<&mut Bend>, &mut Transform), Or<(With<KeepScale>, With<Bend>)>>) {
    for (k, b, mut tf) in &mut q {
        if let Some(k) = k {
            tf.scale = k.0;
        }
        // (Only over a fresh pose: a bone no clip moved this frame still
        // wears last frame's bend.)
        if let Some(mut b) = b {
            if b.1 != Some(tf.rotation) {
                tf.rotation *= b.0;
                b.1 = Some(tf.rotation);
            }
        }
    }
}

/// Held items sit in the right hand but point where their owner aims, so a
/// gun is level in the hand rather than flopping with the wrist.
/// With a long gun up, people stand bladed: the upper body turns so the
/// left shoulder comes forward and the support hand reaches the foregrip.
fn blade_stance(
    items: Query<(&HeldItem, &ChildOf, &InheritedVisibility)>,
    children: Query<&Children>,
    names: Query<&Name>,
    globals: Query<&GlobalTransform>,
    parents: Query<&ChildOf, Without<HeldItem>>,
    mut locals: Query<&mut Transform, Without<HeldItem>>,
) {
    for (item, holder, vis) in &items {
        if item.butt.is_none() || !vis.get() || item.relaxed {
            continue;
        }
        let person = holder.parent();
        let Some(spine) = children.iter_descendants(person).find(|e| names.get(*e).is_ok_and(|n| n.as_str() == "spine_02")) else { continue };
        let (Ok(up), Ok(sp)) = (globals.get(person).map(|g| g.up().as_vec3()), parents.get(spine)) else { continue };
        let Ok(pg) = globals.get(sp.parent()).map(|g| g.rotation()) else { continue };
        let turn = Quat::from_axis_angle(up, -0.4);
        if let Ok(mut tf) = locals.get_mut(spine) {
            tf.rotation = pg.inverse() * turn * pg * tf.rotation;
        }
        // The head stays on the target: undo the turn at the neck.
        if let Some(neck) = children.iter_descendants(person).find(|e| names.get(*e).is_ok_and(|n| n.as_str() == "neck_01")) {
            if let (Ok(np), Ok(mut tf)) = (parents.get(neck).and_then(|p| globals.get(p.parent())).map(|g| g.rotation()), locals.get_mut(neck)) {
                let back = Quat::from_axis_angle(up, 0.4);
                tf.rotation = np.inverse() * back * np * tf.rotation;
            }
        }
    }
}

/// Places held items in their holder's frame, the way people actually hold
/// guns: a rifle's stock in the right shoulder, the gun level with the eye
/// line; a pistol out in front at arm's length. The arms are then solved to
/// reach them (see `arms_to_gun`).
fn hold_items(
    mut items: Query<(&mut HeldItem, &ChildOf, &mut Transform)>,
    globals: Query<&GlobalTransform>,
    players: Query<&crate::player::Player>,
    gear: Res<crate::gear::Gear>,
    children: Query<&Children>,
    names: Query<&Name>,
    mut chests: Local<HashMap<Entity, Entity>>,
    mimics: Query<&crate::player::Mimic>,
    controls: Res<crate::player::Controls>,
) {
    for (mut item, parent, mut tf) in &mut items {
        let (Ok(holder), Ok(owner)) = (globals.get(parent.parent()), globals.get(item.owner)) else { continue };

        // The gun goes where the chest goes (walk bob, sway, crouch): where
        // the animated chest was last frame, in the holder's frame.
        let chest = if item.view {
            None
        } else {
            let person = parent.parent();
            let bone = match chests.get(&person) {
                Some(b) if globals.contains(*b) => Some(*b),
                _ => {
                    let found = children.iter_descendants(person).find(|e| names.get(*e).is_ok_and(|n| n.as_str() == "spine_03"));
                    if let Some(b) = found {
                        chests.insert(person, b);
                    }
                    found
                }
            };
            bone.and_then(|b| globals.get(b).ok()).map(|g| holder.affine().inverse().transform_point3(g.translation()))
        };
        // Offsets below are from a 1.31 m chest bone (the base body).
        let follow = chest.map(|c| c - Vec3::new(0.0, 1.31, 0.0)).unwrap_or(Vec3::ZERO);
        // (Another player's: up when theirs is.)
        let mimic = mimics.get(item.owner).ok();
        item.relaxed = item.player && !item.view && mimic.map_or(gear.ready <= 0.0, |m| !m.ready);
        if item.relaxed {
            // Carried: in the holder's own frame (the way the body faces).
            match item.butt {
                Some(butt) => {
                    // Low ready: stock at the chest, muzzle angled down and across.
                    let rot = Quat::from_rotation_y(0.35) * Quat::from_rotation_x(-0.75);
                    tf.rotation = rot;
                    tf.translation = Vec3::new(0.12, 1.2, -0.24) + follow - rot * (butt * tf.scale.x);
                }
                None => {
                    // Pistol at low ready: both hands on it in front of the
                    // belly, muzzle angled down at the floor ahead.
                    let rot = Quat::from_rotation_y(0.12) * Quat::from_rotation_x(-0.85);
                    tf.rotation = rot;
                    tf.translation = Vec3::new(0.06, 1.02, -0.3) + follow * 0.7 - rot * (item.grip * tf.scale.x);
                }
            }
            continue;
        }
        // (In the outfitter's studio the camera circles you and your body
        // turns to face it: aim straight ahead of the body, level, not the
        // way you were looking, which can be right behind you.)
        let studio = controls.customize && item.player && mimic.is_none() && !item.view;
        let pitch = if studio { 0.0 } else if item.player { players.get(item.owner).map(|p| p.pitch).ok().or(mimic.map(|m| m.pitch)).unwrap_or(0.0) } else { 0.0 };
        let want = if studio { holder.rotation() } else { owner.rotation() * Quat::from_rotation_x(pitch) };
        // In the holder's (person's) frame: y up, -Z forward, +X to the right.
        let rot = holder.rotation().inverse() * want;
        tf.rotation = rot;
        // The neck-height pivot everything swings about as you look up/down.
        let pivot = Vec3::new(0.0, 1.48, 0.0) + follow;
        let swing = |p: Vec3| pivot + Quat::from_rotation_x(pitch) * (p - pivot);
        match item.butt {
            Some(butt) => {
                // Rifle: the butt sits in the right shoulder pocket (just inside
                // the shoulder joint, a little forward), barrel along the aim.
                // First person: low on the right, angled in toward the crosshair.
                if item.view {
                    tf.rotation = rot * Quat::from_rotation_y(0.07) * Quat::from_rotation_z(-0.05);
                }
                let pocket = if item.view { Vec3::new(0.23, 1.27, -0.2) } else { Vec3::new(0.07, 1.43, -0.02) + follow };
                tf.translation = swing(pocket) - tf.rotation * (butt * tf.scale.x);
            }
            None => {
                // Pistol: arms out, two-handed, under the eye line.
                let at = if item.view { Vec3::new(0.1, 1.45, -0.42) } else { Vec3::new(0.03, 1.36, -0.44) + follow };
                tf.translation = swing(at) - rot * (item.grip * tf.scale.x);
            }
        }
    }
}

/// Two-bone IK: bends a shoulder-elbow-wrist chain so the hand reaches the
/// gun. Runs after transforms are propagated and writes the arm bones' final
/// global transforms (and their fingers'), which is what skinning reads.
#[allow(clippy::type_complexity)]
fn arms_to_gun(
    items: Query<(&HeldItem, &ChildOf, &GlobalTransform, &InheritedVisibility)>,
    children: Query<&Children>,
    names: Query<&Name>,
    locals: Query<&Transform>,
    cams: Query<&GlobalTransform, (With<Camera>, Without<HeldItem>)>,
    mut globals: Query<&mut GlobalTransform, (Without<HeldItem>, Without<Camera>)>,
) {
    for (item, parent, item_gt, vis) in &items {
        if !vis.get() {
            continue;
        }
        let person = parent.parent();
        let bone = |n: &str| children.iter_descendants(person).find(|e| names.get(*e).is_ok_and(|x| x.as_str() == n));
        let Some(owner) = cams.get(item.owner).ok().copied().or_else(|| globals.get(item.owner).ok().copied()) else { continue };
        // Elbows and shoulders belong to the body, not the camera: carried at
        // ease, the body can face anywhere relative to where you look.
        let body = globals.get(person).map(|g| g.rotation()).unwrap_or(owner.rotation());
        let frame = if item.relaxed { body } else { owner.rotation() };
        let right = frame * Vec3::X;
        let grip = item_gt.transform_point(item.grip);
        // The support hand: on the foregrip, or wrapped round the pistol grip
        // (palm filling the grip's left side, a little lower and forward, its
        // fingers over the shooting hand's).
        let _ = right;
        let support = match item.fore {
            Some(f) => item_gt.transform_point(f),
            None => grip + item_gt.rotation() * Vec3::new(-0.034, -0.014, -0.008),
        };
        // Hand "sockets" on the gun: where each palm goes and how the hand is
        // turned (columns = the hand bone's local X, Y (wrist->knuckles), Z
        // (pinky->index), in item space). Right palm faces -X local, left +X.
        let gun = item_gt.rotation();
        let basis = |x: Vec3, y: Vec3| {
            let y = y.normalize();
            let x = (x - y * x.dot(y)).normalize();
            Quat::from_mat3(&Mat3::from_cols(x, y, x.cross(y)))
        };
        // Right hand: on the pistol grip, palm against its left side, knuckles forward and down.
        let right_rot = gun * basis(Vec3::X, Vec3::new(0.0, -0.35, -0.94));
        let left_rot = gun
            * match item.fore {
                // Under the foregrip, palm up, fingers wrapping round its right side.
                Some(_) => basis(Vec3::new(-0.35, 0.94, 0.0), Vec3::new(0.8, 0.3, -0.5)),
                // Pistol: cupping the shooting hand from the left.
                None => basis(Vec3::X, Vec3::new(0.0, -0.45, -0.9)),
            };
        for (side, target, sign, hand_rot) in [("r", grip, 1.0f32, right_rot), ("l", support, -1.0, left_rot)] {
            let (Some(upper), Some(lower), Some(hand)) = (bone(&format!("upperarm_{side}")), bone(&format!("lowerarm_{side}")), bone(&format!("hand_{side}"))) else { continue };
            let (Ok(gu), Ok(gl), Ok(gh)) = (globals.get(upper).copied(), globals.get(lower).copied(), globals.get(hand).copied()) else { continue };
            let s = gu.translation();
            let (a, b) = (gl.translation().distance(s), gh.translation().distance(gl.translation()));
            if a < 1e-4 || b < 1e-4 {
                continue;
            }
            // The wrist goes where it must for the palm to sit on the socket.
            let hs = gh.scale();
            let palm = Vec3::new(-sign * 0.022, 0.078, 0.004) * hs;
            let t = target - hand_rot * palm;
            let to = t - s;
            let d = to.length().clamp((a - b).abs() + 1e-3, a + b - 1e-3);
            let n = to.normalize_or(Vec3::NEG_Z);
            // Elbows bend down, out to the side, and a little back.
            let pole = body * Vec3::new(sign * 1.1, -0.75, -0.2);
            let perp = (pole - n * pole.dot(n)).normalize_or(Vec3::NEG_Y);
            let cos_a = ((a * a + d * d - b * b) / (2.0 * a * d)).clamp(-1.0, 1.0);
            let elbow = s + n * a * cos_a + perp * a * (1.0 - cos_a * cos_a).sqrt();
            let wrist = s + n * d;
            // Upper arm: swing its bone direction onto the elbow.
            let du = Quat::from_rotation_arc((gl.translation() - s).normalize(), (elbow - s).normalize());
            let (us, ur, _) = gu.to_scale_rotation_translation();
            let new_upper = GlobalTransform::from(Transform { translation: s, rotation: du * ur, scale: us });
            let lower_local = locals.get(lower).copied().unwrap_or_default();
            let mid = new_upper.mul_transform(lower_local);
            // Forearm: swing onto the wrist.
            let hand_local = locals.get(hand).copied().unwrap_or_default();
            let wrist_now = mid.mul_transform(hand_local).translation();
            let dl = Quat::from_rotation_arc((wrist_now - mid.translation()).normalize(), (wrist - mid.translation()).normalize());
            let (ls, lr, lt) = mid.to_scale_rotation_translation();
            let new_lower = GlobalTransform::from(Transform { translation: lt, rotation: dl * lr, scale: ls });
            // The hand takes the socket's rotation (as in any shooter rig).
            let new_hand = GlobalTransform::from(Transform { translation: new_lower.mul_transform(hand_local).translation(), rotation: hand_rot, scale: hs });
            for (e, g) in [(upper, new_upper), (lower, new_lower), (hand, new_hand)] {
                if let Ok(mut gg) = globals.get_mut(e) {
                    *gg = g;
                }
            }
            // Fingers close round the grip (thumb a little less).
            let mut stack = vec![(hand, new_hand)];
            while let Some((e, ge)) = stack.pop() {
                let Ok(kids) = children.get(e) else { continue };
                for k in kids.iter() {
                    let Ok(lk) = locals.get(k) else { continue };
                    let name = names.get(k).map(|n| n.as_str()).unwrap_or("");
                    let curl = if name.starts_with("thumb") {
                        0.35
                    } else if ["index", "middle", "ring", "pinky"].iter().any(|f| name.starts_with(f)) && !name.contains("leaf") {
                        if name.starts_with("index") && side == "r" { 0.6 } else { 1.05 }
                    } else {
                        0.0
                    };
                    let lk = Transform { rotation: lk.rotation * Quat::from_rotation_x(curl), ..*lk };
                    let gk = ge.mul_transform(lk);
                    if let Ok(mut g) = globals.get_mut(k) {
                        *g = gk;
                    }
                    stack.push((k, gk));
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Choosing and blending animations
// ---------------------------------------------------------------------------

/// Per character: what it's doing → which clips at what weights and speeds.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn choose_anims(
    time: Res<Time>,
    anims: Res<Anims>,
    gear: Res<crate::gear::Gear>,
    status: Res<crate::moon::MoonStatus>,
    models: Query<&RigModel>,
    mut wants: Query<&mut AnimWants>,
    parents: Query<&ChildOf>,
    transforms: Query<&Transform>,
    player: Query<&crate::player::Player>,
    npcs: Query<&crate::bazaar::Npc>,
    guards: Query<(&crate::law::Guard, &crate::law::Gait)>,
    health: Query<&crate::combat::Health>,
    (fp, consoles, law, roles, frozen, seated, controls): (Query<(), With<FirstPersonRig>>, Query<(), With<crate::boarding::AtConsole>>, Res<crate::law::Law>, Query<&crate::boarding::Role>, Query<&Frozen>, Query<(), With<crate::boarding::Seated>>, Res<crate::player::Controls>),
    mimics: Query<&crate::player::Mimic>,
    mut last: Local<HashMap<Entity, Vec3>>,
    mut smooth: Local<HashMap<Entity, (f32, u8)>>,
) {
    let dt = time.delta_secs().max(1e-4);
    let t = time.elapsed_secs();
    for rig in &models {
        let Some(armature) = rig.armature else { continue };
        let Ok(mut want) = wants.get_mut(armature) else { continue };
        let Ok(owner) = parents.get(rig.person).map(|p| p.parent()) else { continue };
        // Speed over the deck, from how far the owner moved this frame.
        let (pos, up) = transforms.get(owner).map(|t| (t.translation, t.rotation * Vec3::Y)).unwrap_or((Vec3::ZERO, Vec3::Y));
        let prev = last.insert(owner, pos).unwrap_or(pos);
        // (Over its own ground: another player out on a world stands along
        // that world's up, not the universe's.)
        let moved = pos - prev;
        let mut raw = ((moved - up * moved.dot(up)).length() / dt).min(12.0);
        // (In the outfitter's studio you walk on the spot.)
        if controls.customize && player.contains(owner) {
            raw = controls.studio_speed;
        }
        // Smoothed, so frame-to-frame jitter doesn't flick between clips.
        let (speed, gait) = smooth.entry(owner).or_insert((0.0, 0));
        *speed += (raw - *speed) * (dt * 8.0).min(1.0);
        let speed = *speed;
        // Gait with hysteresis: 0 idle, 1 walk, 2 jog, 3 sprint.
        let g = *gait;
        *gait = match g {
            0 if speed > 0.45 => 1,
            1 if speed < 0.2 => 0,
            1 if speed > 3.4 => 2,
            2 if speed < 2.9 => 1,
            2 if speed > 4.7 => 3,
            3 if speed < 4.2 => 2,
            g => g,
        };
        let gait = *gait;
        let n = |name: &'static str, part: Part| anims.node(name, part);
        let mut w: Vec<(AnimationNodeIndex, f32, f32, bool)> = Vec::new();
        let mut add = |node: Option<AnimationNodeIndex>, weight: f32, speed: f32, looped: bool| {
            if let Some(i) = node {
                w.push((i, weight, speed, looped));
            }
        };
        // Legs: idle, walk, jog or sprint, played at the pace actually moved.
        let locomotion = |speed: f32, crouch: bool, part: Part, idle: &'static str| -> (Option<AnimationNodeIndex>, f32) {
            if crouch {
                return if speed > 0.3 { (n("Crouch_Fwd_Loop", part), (speed / 1.2).clamp(0.6, 1.6)) } else { (n("Crouch_Idle_Loop", part), 1.0) };
            }
            match gait {
                0 => (n(idle, part), 1.0),
                1 => (n("Walk_Loop", part), (speed / 1.55).clamp(0.7, 1.4)),
                2 => (n("Jog_Fwd_Loop", part), (speed / 3.7).clamp(0.8, 1.25)),
                _ => (n("Sprint_Loop", part), (speed / 6.0).clamp(0.8, 1.2)),
            }
        };
        let alive = health.get(owner).map(|h| h.alive()).unwrap_or(true);
        // You (from your controls), or another player (from theirs).
        let act = player.get(owner).ok().map(|p| crate::player::Mimic::of(p, &gear, status.player_dead_t > 0.0)).or_else(|| mimics.get(owner).ok().copied());
        if fp.contains(rig.person) {
            // First-person arms: raised to aim when holding something.
            let armed = gear.item != crate::gear::Item::Hands;
            add(n(if armed { "Pistol_Aim_Neutral" } else { "Idle_Loop" }, Part::Full), 1.0, 1.0, true);
        } else if let Some(p) = act {
            // A player.
            let armed = !matches!(p.item, crate::gear::Item::Hands | crate::gear::Item::Scanner) && p.ready;
            if p.dead {
                add(n("Death01", Part::Full), 1.0, 1.0, false);
            } else if p.swim {
                // Swimming: a stroke, quicker the faster you go (counting
                // diving and coming up), else treading water.
                let swim = speed.max((moved.dot(up) / dt).abs().min(4.0));
                let stroke = ((swim - 0.25) / 0.6).clamp(0.0, 1.0);
                add(n("Swim_Fwd_Loop", Part::Full), stroke, (swim / 1.7).clamp(0.6, 1.7), true);
                add(n("Swim_Idle_Loop", Part::Full), 1.0 - stroke, 1.0, true);
            } else if p.piloting {
                add(n("Driving_Loop", Part::Full), 1.0, 1.0, true);
            } else if p.rolling {
                add(n("Roll", Part::Full), 1.0, 1.3, false);
            } else if p.airborne && !armed {
                // A jump in three parts: push off, hang, and reach for the
                // ground on the way down.
                if p.rising {
                    add(n("Jump_Start", Part::Full), 1.0, 1.5, false);
                } else if p.landing {
                    add(n("Jump_Land", Part::Full), 1.0, 1.2, false);
                } else {
                    add(n("Idle_Loop", Part::Full), 0.55, 1.0, true);
                    add(n("Jump_Loop", Part::Full), 0.45, 1.0, true);
                }
            } else if p.airborne {
                // Jumping with a gun: legs hop, arms keep aiming.
                add(n("Idle_Loop", Part::Lower), 0.7, 1.0, true);
                add(n("Jump_Loop", Part::Lower), 0.3, 1.0, true);
                add(n("Pistol_Aim_Neutral", Part::Upper), 1.0, 1.0, true);
            } else if armed && matches!(p.item, crate::gear::Item::Carbine | crate::gear::Item::Relic) {
                // Long gun: the whole body moves naturally (IK puts the arms on
                // the gun, and the gun rides on the chest).
                let (clip, sp) = locomotion(speed, p.crouch > 0.5, Part::Full, "Idle_Loop");
                add(clip, 1.0, sp, true);
            } else if armed {
                let (legs, sp) = locomotion(speed, p.crouch > 0.5, Part::Lower, "Pistol_Idle_Loop");
                add(legs, 1.0, sp, true);
                // Aim up or down with the look.
                let up = (p.pitch / 0.8).clamp(0.0, 1.0);
                let down = (-p.pitch / 0.8).clamp(0.0, 1.0);
                add(n("Pistol_Aim_Neutral", Part::Upper), 1.0 - up.max(down), 1.0, true);
                add(n("Pistol_Aim_Up", Part::Upper), up, 1.0, true);
                add(n("Pistol_Aim_Down", Part::Upper), down, 1.0, true);
            } else {
                let (legs, sp) = locomotion(speed, p.crouch > 0.5, Part::Full, "Idle_Loop");
                add(legs, 1.0, sp, true);
            }
        } else if rig.kit == Kit::Beast && alive {
            // Beasts: prowl, lope, charge.
            let (clip, sp) = locomotion(speed, false, Part::Full, "Idle_Loop");
            add(clip, 1.0, sp, true);
        } else if let Ok(f) = frozen.get(owner) {
            // Speed 0 = held at one moment of the fall (see blend_anims).
            add(n("Death01", Part::Full), 1.0, if f.floating { 0.0 } else { 1.0 }, false);
        } else if !alive {
            add(n("Death01", Part::Full), 1.0, 1.0, false);
        } else if let Ok(role) = roles.get(owner) {
            // Crew at their posts: anyone in a seat sits (at a console, hands
            // on it); a passenger with no seat under them stands.
            let sits = seated.contains(owner);
            let clip = match (*role, sits) {
                (crate::boarding::Role::Passenger, true) => "Sitting_Idle_Loop",
                (crate::boarding::Role::Passenger, false) => "Idle_Loop",
                (_, true) => "Driving_Loop",
                (r, false) => r.clip(owner.index().index()),
            };
            // (Crew walking about the ship walk; back at their post, work.)
            if gait > 0 && !sits {
                let (legs, sp) = locomotion(speed, false, Part::Full, "Idle_Loop");
                add(legs, 1.0, sp, true);
            } else {
                add(n(clip, Part::Full), 1.0, 1.0, true);
            }
        } else if consoles.contains(owner) {
            add(n("Driving_Loop", Part::Full), 1.0, 1.0, true);
        } else if let Ok((g, gait)) = guards.get(owner) {
            if law.station > 0.0 {
                // On alert: rifle out, raised to aim when they see you.
                let (legs, sp) = locomotion(speed * gait.amount.max(0.3), false, Part::Lower, "Pistol_Idle_Loop");
                add(legs, 1.0, sp, true);
                add(n(if g.aiming { "Pistol_Aim_Neutral" } else { "Pistol_Idle_Loop" }, Part::Upper), 1.0, 1.0, true);
            } else {
                // On patrol: rifle slung, hands free.
                let (clip, sp) = locomotion(speed * gait.amount.max(0.3), false, Part::Full, "Idle_FoldArms_Loop");
                add(clip, 1.0, sp, true);
            }
        } else {
            // Everyone else: wander, chat, wait.
            let idles = ["Idle_Loop", "Idle_Talking_Loop", "Idle_FoldArms_Loop", "Idle_TalkingPhone_Loop", "Idle_Rail_Loop", "Consume", "Idle_No_Loop", "Yes", "Idle_Lantern_Loop"];
            // Everyone changes what they're doing on their own schedule.
            let id = owner.index().index() as usize;
            let period = 7.0 + (id % 9) as f32;
            let pick = (id * 7 + (t / period) as usize * 3) % idles.len();
            let idle = if npcs.contains(owner) { idles[pick] } else { ["Idle_Talking_Loop", "Idle_FoldArms_Loop"][pick % 2] };
            let (clip, sp) = locomotion(speed, false, Part::Full, idle);
            add(clip, 1.0, sp, true);
        }
        want.0 = w;
    }
}

/// Crossfades each character's animation player toward what it wants.
pub(crate) fn blend_anims(time: Res<Time>, mut q: Query<(Entity, &AnimWants, &mut AnimationPlayer)>) {
    let step = (time.delta_secs() * 6.0).min(1.0);
    for (who, wants, mut player) in &mut q {
        // Each character's own slight tempo, so a crowd doesn't move in step.
        let tempo = 0.9 + crate::textures::hash3(who.index().index() as i32, 1, 2, 3) * 0.2;
        // Fade out what's no longer wanted.
        let playing: Vec<AnimationNodeIndex> = player.playing_animations().map(|(i, _)| *i).collect();
        for i in playing {
            if !wants.0.iter().any(|w| w.0 == i) {
                let a = player.animation_mut(i).unwrap();
                let wgt = a.weight() - step;
                if wgt <= 0.0 {
                    player.stop(i);
                } else {
                    a.set_weight(wgt);
                }
            }
        }
        // Fade in (and pace) what is.
        for &(i, target, speed, looped) in &wants.0 {
            if !player.is_playing_animation(i) {
                let a = player.play(i);
                a.set_weight(0.0);
                if !looped && speed == 0.0 {
                    // A held pose: somewhere in the middle of the clip.
                    a.seek_to(0.45 + crate::textures::hash3(who.index().index() as i32, 9, 9, 9) * 0.5);
                }
                if looped {
                    a.repeat();
                    // Start somewhere random in the loop.
                    a.seek_to(crate::textures::hash3(who.index().index() as i32, i.index() as i32, 5, 7) * 1.2);
                }
            }
            let a = player.animation_mut(i).unwrap();
            let wgt = a.weight();
            a.set_weight(wgt + (target - wgt).clamp(-step, step)).set_speed(speed * if looped { tempo } else { 1.0 });
        }
    }
}

// ---------------------------------------------------------------------------
// Materials
// ---------------------------------------------------------------------------

/// Swap the bare body texture for the outfit (and skin).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn skin_outfits(
    mut commands: Commands,
    assets: Res<AssetServer>,
    mut cache: ResMut<OutfitMaterials>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    meshes: Query<(Entity, &ChildOf, &MeshMaterial3d<StandardMaterial>), (Added<SkinnedMeshMarker>, Without<crate::clothes::GarmentPiece>)>,
    names: Query<&Name>,
    parents: Query<&ChildOf>,
    models: Query<&RigModel>,
    frozen: Query<(), With<Frozen>>,
) {
    for (e, parent, current) in &meshes {
        // The body mesh's node is called SuperHero_<Sex>; eyes and brows keep theirs.
        let is_body = names.get(parent.parent()).is_ok_and(|n| n.as_str().to_ascii_lowercase().starts_with("superhero"));
        let node = names.get(parent.parent()).map(|n| n.as_str().to_string()).unwrap_or_default();
        // Race-kit extras we don't want: hair and horns.
        if ((node.starts_with("Elf") || node.starts_with("Orc")) && (node.ends_with("_Hair") || node.ends_with("_Horns")))
            || matches!(node.as_str(), "Imp_Chains" | "Imp_Mace" | "Imp_SpikedCollar" | "Imp_Shorts" | "Puglin_Stick")
        {
            commands.entity(e).insert(Visibility::Hidden);
            continue;
        }
        // Race-kit bodies keep their own sculpted skin, tinted to the species.
        if is_race_body(&node) {
            if let Some(m) = parents.iter_ancestors(e).find_map(|a| models.get(a).ok()).and_then(|r| r.morph.as_ref()) {
                let base = materials.get(&current.0).cloned().unwrap_or_default();
                let tint = if let Some(t) = m.tint { t } else { match m.key {
                    100..200 => Color::srgb(0.42, 0.66, 1.0),
                    // Vorr: brick-red scales.
                    200..300 => Color::srgb(0.66, 0.44, 0.36),
                    // Silent: dark green chitin.
                    300..400 => Color::srgb(0.17, 0.27, 0.17),
                    // Oruun: violet.
                    400..500 => Color::srgb(0.4, 0.3, 1.0),
                    // Ixil: dark slate with a green sheen.
                    200_000..200_100 => Color::srgb(0.07, 0.08, 0.085),
                    _ => Color::from(m.skin.to_linear() * 1.8),
                } };
                let rough = if (300..400).contains(&m.key) { 0.78 } else if (200_000..200_100).contains(&m.key) { 0.3 } else if (200..300).contains(&m.key) { 0.5 } else { base.perceptual_roughness };
                commands.entity(e).insert(MeshMaterial3d(materials.add(StandardMaterial { base_color: tint, perceptual_roughness: rough, ..base })));
            }
            continue;
        }
        if names.get(parent.parent()).is_ok_and(|n| n.as_str() == "Eyebrows") {
            // The brows share the pale hair texture: tint them to match (aliens get skin-tone ridges).
            if let Some(rig) = parents.iter_ancestors(e).find_map(|a| models.get(a).ok()) {
                let c = rig.morph.as_ref().filter(|m| m.key >= 100 && m.key < 500 || m.key >= 1000).map(|m| m.pattern_color).unwrap_or(rig.hair_color);
                let base = materials.get(&current.0).cloned().unwrap_or_default();
                let brow = materials.add(StandardMaterial { base_color: c, alpha_mode: AlphaMode::Mask(0.4), ..base });
                commands.entity(e).insert(MeshMaterial3d(brow));
            }
            continue;
        }
        // Eyes: some species' glow (or are dark and glossy): the eye mesh's own material.
        if names.get(parent.parent()).is_ok_and(|n| n.as_str() == "Eyes" || n.as_str().ends_with("_Eyes")) {
            if let Some(c) = parents.iter_ancestors(e).find_map(|a| models.get(a).ok()).and_then(|r| r.morph.as_ref()).and_then(|m| m.extras.iter().find_map(|x| if let crate::alien::Extra::GlowEyes(c) = x { Some(*c) } else { None })) {
                let base = materials.get(&current.0).cloned().unwrap_or_default();
                let l = c.to_linear();
                let dark = l.red + l.green + l.blue < 0.3;
                let eye = materials.add(StandardMaterial {
                    base_color: if dark { c } else { base.base_color },
                    base_color_texture: if dark { None } else { base.base_color_texture.clone() },
                    emissive: if dark { LinearRgba::BLACK } else { LinearRgba::rgb(l.red * 3.0, l.green * 3.0, l.blue * 3.0) },
                    perceptual_roughness: if dark { 0.05 } else { base.perceptual_roughness },
                    reflectance: if dark { 0.8 } else { base.reflectance },
                    ..base
                });
                commands.entity(e).insert(MeshMaterial3d(eye));
            }
            continue;
        }
        if !is_body {
            continue;
        }
        let Some(rig) = parents.iter_ancestors(e).find_map(|a| models.get(a).ok()) else { continue };
        let tint = rig.morph.as_ref().and_then(|m| m.tint).map_or(0, |c| {
            let s = c.to_srgba();
            1 + (((s.red * 255.0) as u32) << 16 | ((s.green * 255.0) as u32) << 8 | (s.blue * 255.0) as u32)
        });
        let key = (rig.sex, rig.kit, rig.morph.as_ref().map(|m| m.key).unwrap_or(0) ^ tint.wrapping_mul(2_654_435_761));
        let sex = if rig.sex == Sex::Male { "male" } else { "female" };
        let mat = match cache.0.iter().find(|(k, _)| *k == key) {
            Some((_, m)) => m.clone(),
            None => {
                let base = format!("quaternius/outfits/{sex}_{}", rig.kit.file());
                let normal = assets.load_with_settings(format!("{base}_normal.jpg"), |s: &mut bevy::image::ImageLoaderSettings| s.is_srgb = false);
                let h = match &rig.morph {
                    // Skin (and cloth colour) painted on the fly.
                    Some(m) => materials.add(StandardMaterial {
                        base_color_texture: crate::alien::alien_texture(rig.sex, rig.kit, m).map(|i| images.add(i)),
                        normal_map_texture: Some(normal),
                        perceptual_roughness: 0.85 - m.gloss * 0.6,
                        metallic: m.gloss * 0.15,
                        reflectance: 0.35 + m.gloss * 0.3,
                        ..default()
                    }),
                    None => materials.add(StandardMaterial {
                        base_color_texture: Some(assets.load(format!("{base}_color.jpg"))),
                        normal_map_texture: Some(normal),
                        perceptual_roughness: 0.82,
                        reflectance: 0.35,
                        ..default()
                    }),
                };
                cache.0.push((key, h.clone()));
                h
            }
        };
        // Dead in vacuum: frost-pale, bluish, a faint icy sheen.
        let mat = if parents.get(rig.person).is_ok_and(|p| frozen.contains(p.parent())) {
            let mut m = materials.get(&mat).cloned().unwrap_or_default();
            m.base_color = Color::srgb(0.7, 0.78, 0.92);
            m.perceptual_roughness = 0.32;
            m.reflectance = 0.6;
            materials.add(m)
        } else {
            mat
        };
        commands.entity(e).insert(MeshMaterial3d(mat));
    }
}

/// Colour the hair once its scene has spawned.
fn tint_hair(
    mut commands: Commands,
    mut materials: ResMut<Assets<StandardMaterial>>,
    added: Query<(Entity, &MeshMaterial3d<StandardMaterial>), Added<MeshMaterial3d<StandardMaterial>>>,
    parents: Query<&ChildOf>,
    tints: Query<&HairTint>,
) {
    for (e, m) in &added {
        let Some(tint) = parents.iter_ancestors(e).find_map(|a| tints.get(a).ok()) else { continue };
        let Some(base) = materials.get(&m.0).cloned() else { continue };
        let tinted = materials.add(StandardMaterial { base_color: tint.0, alpha_mode: AlphaMode::Mask(0.4), double_sided: true, cull_mode: None, ..base });
        commands.entity(e).insert(MeshMaterial3d(tinted));
    }
}

/// Marks skinned meshes so we can catch them as their scene spawns.
type SkinnedMeshMarker = bevy::mesh::skinning::SkinnedMesh;

/// The right hand bone of a dressed person's model, once loaded.
pub fn right_hand(person: Entity, children: &Query<&Children>, names: &Query<&Name>) -> Option<Entity> {
    children.iter_descendants(person).find(|e| names.get(*e).is_ok_and(|n| n.as_str() == "hand_r"))
}

/// Characters far from the camera (in other ships, across the station) are
/// hidden and their animation paused; they wake when you come near.
pub(crate) fn far_rigs(
    time: Res<Time>,
    mut next: Local<f32>,
    cam: Query<&GlobalTransform, With<crate::player::PlayerCamera>>,
    mut rigs: Query<(&RigModel, &GlobalTransform, &mut Visibility), Without<Reveal>>,
    players: Query<&AnimationPlayer>,
    stowed: Query<&StowedPlayer>,
    mut commands: Commands,
) {
    if time.elapsed_secs() < *next {
        return;
    }
    *next = time.elapsed_secs() + 0.25;
    let Some(c) = cam.iter().next().map(|g| g.translation()) else { return };
    for (rig, gt, mut vis) in &mut rigs {
        // (BTF_STOW_TEST: everyone counts as far for the first 6 s.)
        let test = time.elapsed_secs() < 6.0 && std::env::var_os("BTF_STOW_TEST").is_some();
        let far = test || gt.translation().distance(c) > 120.0;
        vis.set_if_neq(if far { Visibility::Hidden } else { Visibility::Inherited });
        // Far away, the animation player is put aside: a paused player still
        // poses every bone each frame, an absent one costs nothing.
        let Some(a) = rig.armature else { continue };
        if far {
            if let Ok(p) = players.get(a) {
                commands.entity(a).insert(StowedPlayer(p.clone())).remove::<AnimationPlayer>();
            }
        } else if let Ok(st) = stowed.get(a) {
            commands.entity(a).insert(st.0.clone()).remove::<StowedPlayer>();
        }
    }
}

/// A far character's animation player, kept until they're near again.
#[derive(Component)]
pub(crate) struct StowedPlayer(AnimationPlayer);

impl StowedPlayer {
    pub(crate) fn of(p: &AnimationPlayer) -> Self {
        Self(p.clone())
    }
    pub(crate) fn player(&self) -> AnimationPlayer {
        self.0.clone()
    }
}
