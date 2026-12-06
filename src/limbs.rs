//! A second pair of arms, grown on the model itself and properly rigged.
//!
//! Once a four-armed alien is dressed, its arms (skin, sleeves, gloves,
//! bracers: every skinned piece that follows the upper-arm bones) are cut
//! out of their meshes and copied a hand-span lower on the torso. The copies
//! are skinned to a cloned bone chain (clavicle, upper arm, forearm, hand,
//! fingers) hung from the lower spine, so they bend with the body.
//!
//! The clone chain answers to its own animation player, fed from the same
//! animation library: it mirrors what the body is doing, half a stride out
//! of step when walking or running (the arms swing in alternation), and
//! folds its hands across the belly while the upper pair aims, carries a
//! lamp, works a console or flies.

use std::collections::{HashMap, HashSet};

use bevy::{
    animation::{AnimatedBy, AnimationTargetId},
    asset::RenderAssetUsages,
    mesh::{
        skinning::{SkinnedMesh, SkinnedMeshInverseBindposes},
        Indices, PrimitiveTopology, VertexAttributeValues,
    },
    prelude::*,
};

use crate::rig::{AnimWants, Anims, FirstPersonRig, KeepScale, Kit, Part, RigModel};

pub struct LimbsPlugin;

impl Plugin for LimbsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, grow_arms.after(crate::clothes::DressBodies))
            .add_systems(Update, lower_arm_anims.after(crate::rig::choose_anims).before(crate::rig::blend_anims));
    }
}

/// How the lower pair sits against the upper: lower down the torso, a
/// little forward, a little smaller.
const DROP: Vec3 = Vec3::new(0.0, -0.22, 0.03);
const SHRINK: f32 = 0.88;

/// Arms already grown (or none to grow).
#[derive(Component)]
struct ArmsGrown;

/// The root of the lower pair's bones; it carries their animation player.
#[derive(Component)]
pub struct LowerArms {
    /// The body's own armature (its player and wants).
    main: Entity,
}

/// A mesh of the lower pair.
#[derive(Component)]
pub struct ExtraArm;

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn grow_arms(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut binds: ResMut<Assets<SkinnedMeshInverseBindposes>>,
    anims: Res<Anims>,
    models: Query<(Entity, &RigModel), Without<ArmsGrown>>,
    children: Query<&Children>,
    names: Query<&Name>,
    parents: Query<&ChildOf>,
    skinned: Query<(&Mesh3d, &SkinnedMesh, &MeshMaterial3d<StandardMaterial>, Option<&Visibility>, Has<crate::clothes::GarmentPiece>), Without<ExtraArm>>,
    clothed: Query<(), With<crate::clothes::Clothed>>,
    bones: Query<(&Transform, Option<&AnimationTargetId>, Option<&KeepScale>)>,
    fp: Query<(), With<FirstPersonRig>>,
    mut wait: Local<HashMap<Entity, u8>>,
) {
    let Some(graph) = anims.graph.clone() else { return };
    for (model, rig) in &models {
        let Some(armature) = rig.armature else { continue };
        if !rig.morph.as_ref().is_some_and(|m| m.arms4) || rig.kit == Kit::Beast || fp.contains(rig.person) {
            commands.entity(model).try_insert(ArmsGrown);
            continue;
        }
        // The body, once it's been dressed (its clothes are cut from it).
        let body = children.iter_descendants(model).find(|e| {
            skinned.get(*e).is_ok_and(|s| !s.4)
                && parents.get(*e).ok().and_then(|p| names.get(p.parent()).ok()).is_some_and(|n| crate::rig::is_race_body(n.as_str()) || n.as_str().to_ascii_lowercase().starts_with("superhero"))
        });
        let Some(body) = body else { continue };
        if !clothed.contains(body) {
            continue;
        }
        // A couple of frames more, for the garments to be spawned.
        let n = wait.entry(model).or_insert(0);
        *n += 1;
        if *n < 3 {
            continue;
        }
        wait.remove(&model);
        commands.entity(model).try_insert(ArmsGrown);

        // The bind pose (model space), from the body's skin.
        let Ok((_, skin, ..)) = skinned.get(body) else { continue };
        let Some(ibp) = binds.get(&skin.inverse_bindposes) else { continue };
        let rest: HashMap<Entity, Mat4> = skin.joints.iter().zip(ibp.iter()).map(|(j, m)| (*j, m.inverse())).collect();
        let by_name = |n: &str| skin.joints.iter().copied().find(|j| names.get(*j).is_ok_and(|x| x.as_str() == n));
        let (Some(chest), Some(waist)) = (by_name("spine_03"), by_name("spine_02")) else { continue };
        let (Some(&chest_rest), Some(&waist_rest)) = (rest.get(&chest), rest.get(&waist)) else { continue };
        // Model-space map from the upper pair to the lower.
        let c = chest_rest.w_axis.truncate();
        let a = Mat4::from_translation(DROP + c) * Mat4::from_scale(Vec3::splat(SHRINK)) * Mat4::from_translation(-c);
        let a_inv = a.inverse();

        // The lower pair's root: where the chest would be, moved down, hung
        // from the waist so it bends with the body.
        let root_rest = a * chest_rest;
        let root = commands
            .spawn((
                Name::new("lower_arms"),
                Transform::from_matrix(waist_rest.inverse() * root_rest),
                Visibility::default(),
                AnimationPlayer::default(),
                AnimationGraphHandle(graph.clone()),
                AnimWants::default(),
                LowerArms { main: armature },
                ChildOf(waist),
            ))
            .id();
        // Clone both arm chains, clavicle down, under the root. Each clone
        // answers to the clips by the original's name path, but through the
        // root's own player.
        let mut clones: HashMap<Entity, Entity> = HashMap::new();
        let mut stack: Vec<(Entity, Entity)> = ["clavicle_l", "clavicle_r"].iter().filter_map(|n| by_name(n)).map(|b| (b, root)).collect();
        while let Some((orig, parent)) = stack.pop() {
            let Ok((tf, target, keep)) = bones.get(orig) else { continue };
            let mut e = commands.spawn((*tf, Visibility::default(), AnimatedBy(root), ChildOf(parent)));
            if let Ok(n) = names.get(orig) {
                e.insert(n.clone());
            }
            if let Some(t) = target {
                e.insert(*t);
            }
            if let Some(k) = keep {
                e.insert(*k);
            }
            let id = e.id();
            clones.insert(orig, id);
            if let Ok(kids) = children.get(orig) {
                stack.extend(kids.iter().map(|k| (k, id)));
            }
        }
        // The arm proper (what gets copied): the upper arms and everything below.
        let mut arm: HashSet<Entity> = HashSet::new();
        for n in ["upperarm_l", "upperarm_r"] {
            if let Some(b) = by_name(n) {
                arm.insert(b);
                arm.extend(children.iter_descendants(b));
            }
        }

        // Copy the arms out of every skinned piece that shows.
        let pieces: Vec<Entity> = children.iter_descendants(model).filter(|e| skinned.get(*e).is_ok_and(|s| s.3 != Some(&Visibility::Hidden))).collect();
        for piece in pieces {
            let Ok((mesh, skin, mat, ..)) = skinned.get(piece) else { continue };
            // Not the eyes, or anything else off the arms.
            let Some(src) = meshes.get(&mesh.0) else { continue };
            let Some(ibp) = binds.get(&skin.inverse_bindposes) else { continue };
            let ibp: Vec<Mat4> = ibp.to_vec();
            let Some((out, joints, new_ibp)) = copy_arms(src, &skin.joints, &ibp, &arm, &clones, root, root_rest, a, a_inv) else { continue };
            let inverse_bindposes = binds.add(SkinnedMeshInverseBindposes::from(new_ibp));
            commands.spawn((
                ExtraArm,
                Mesh3d(meshes.add(out)),
                mat.clone(),
                SkinnedMesh { inverse_bindposes, joints },
                Transform::default(),
                Visibility::default(),
                bevy::camera::visibility::NoFrustumCulling,
                ChildOf(model),
            ));
        }
    }
}

/// The arm triangles of one skinned mesh, moved to the lower pair and
/// re-skinned to its bones: (mesh, joints, inverse bind poses).
#[allow(clippy::too_many_arguments)]
fn copy_arms(src: &Mesh, joints: &[Entity], ibp: &[Mat4], arm: &HashSet<Entity>, clones: &HashMap<Entity, Entity>, root: Entity, root_rest: Mat4, a: Mat4, a_inv: Mat4) -> Option<(Mesh, Vec<Entity>, Vec<Mat4>)> {
    let Some(VertexAttributeValues::Uint16x4(ji)) = src.attribute(Mesh::ATTRIBUTE_JOINT_INDEX) else { return None };
    let Some(VertexAttributeValues::Float32x4(jw)) = src.attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT) else { return None };
    let idx: Vec<u32> = match src.indices()? {
        Indices::U16(i) => i.iter().map(|x| *x as u32).collect(),
        Indices::U32(i) => i.clone(),
    };
    // How much each vertex follows the arm.
    let on_arm: Vec<bool> = ji
        .iter()
        .zip(jw)
        .map(|(j, w)| (0..4).map(|k| if joints.get(j[k] as usize).is_some_and(|e| arm.contains(e)) { w[k] } else { 0.0 }).sum::<f32>() >= 0.5)
        .collect();
    let tris: Vec<[u32; 3]> = idx.chunks_exact(3).map(|t| [t[0], t[1], t[2]]).filter(|t| t.iter().all(|i| on_arm[*i as usize])).collect();
    if tris.is_empty() {
        return None;
    }
    // Keep only the vertices used, renumbered.
    let mut remap: HashMap<u32, u32> = HashMap::new();
    let mut keep: Vec<usize> = Vec::new();
    let mut out_idx = Vec::with_capacity(tris.len() * 3);
    for t in &tris {
        for &i in t {
            let n = *remap.entry(i).or_insert_with(|| {
                keep.push(i as usize);
                (keep.len() - 1) as u32
            });
            out_idx.push(n);
        }
    }
    // The new skeleton: the root (for anything not on the arm chain), then
    // the clones of the joints this mesh uses.
    let mut new_joints = vec![root];
    let mut new_ibp = vec![root_rest.inverse()];
    let mut jmap: HashMap<u16, u16> = HashMap::new();
    let mut map_joint = |j: u16| -> u16 {
        *jmap.entry(j).or_insert_with(|| match joints.get(j as usize).and_then(|e| clones.get(e)) {
            Some(&clone) => {
                new_joints.push(clone);
                new_ibp.push(ibp[j as usize] * a_inv);
                (new_joints.len() - 1) as u16
            }
            None => 0,
        })
    };
    let mut oj = Vec::with_capacity(keep.len());
    let mut ow = Vec::with_capacity(keep.len());
    for &i in &keep {
        let mut j4 = [0u16; 4];
        let mut w4 = jw[i];
        for k in 0..4 {
            if w4[k] > 0.0 {
                j4[k] = map_joint(ji[i][k]);
            } else {
                w4[k] = 0.0;
            }
        }
        oj.push(j4);
        ow.push(w4);
    }
    let mut out = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
    for (attr, values) in src.attributes() {
        let id = attr.id;
        if id == Mesh::ATTRIBUTE_JOINT_INDEX.id || id == Mesh::ATTRIBUTE_JOINT_WEIGHT.id {
            continue;
        }
        let picked = match values {
            VertexAttributeValues::Float32x2(v) => VertexAttributeValues::Float32x2(keep.iter().map(|&i| v[i]).collect()),
            VertexAttributeValues::Float32x3(v) if id == Mesh::ATTRIBUTE_POSITION.id => VertexAttributeValues::Float32x3(keep.iter().map(|&i| a.transform_point3(Vec3::from(v[i])).to_array()).collect()),
            VertexAttributeValues::Float32x3(v) => VertexAttributeValues::Float32x3(keep.iter().map(|&i| v[i]).collect()),
            VertexAttributeValues::Float32x4(v) => VertexAttributeValues::Float32x4(keep.iter().map(|&i| v[i]).collect()),
            _ => continue,
        };
        out.insert_attribute(attr.clone(), picked);
    }
    out.insert_attribute(Mesh::ATTRIBUTE_JOINT_INDEX, VertexAttributeValues::Uint16x4(oj));
    out.insert_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT, ow);
    out.insert_indices(Indices::U32(out_idx));
    Some((out, new_joints, new_ibp))
}

/// The lower pair follows the body's animation, with its own twists.
#[allow(clippy::type_complexity)]
fn lower_arm_anims(
    mut commands: Commands,
    anims: Res<Anims>,
    graphs: Res<Assets<AnimationGraph>>,
    clips: Res<Assets<AnimationClip>>,
    mut lower: Query<(Entity, &LowerArms, &mut AnimWants, Option<&mut AnimationPlayer>, Option<&crate::rig::StowedPlayer>)>,
    mains: Query<(&AnimWants, Option<&AnimationPlayer>), Without<LowerArms>>,
) {
    let fold = anims.node("Idle_FoldArms_Loop", Part::Full);
    let graph = anims.graph.as_ref().and_then(|g| graphs.get(g));
    for (e, arms, mut wants, player, stowed) in &mut lower {
        let Ok((main_wants, main_player)) = mains.get(arms.main) else {
            // The body's gone: so are these.
            commands.entity(e).try_despawn();
            continue;
        };
        // Far away, the body's player is put aside: put this one aside too.
        match (main_player.is_some(), player.is_some(), stowed.is_some()) {
            (false, true, _) => {
                commands.entity(e).try_insert(crate::rig::StowedPlayer::of(player.as_deref().unwrap())).try_remove::<AnimationPlayer>();
                continue;
            }
            (true, false, true) => {
                commands.entity(e).try_insert(stowed.unwrap().player()).try_remove::<crate::rig::StowedPlayer>();
                continue;
            }
            (false, ..) => continue,
            _ => {}
        }
        let mut out: Vec<(AnimationNodeIndex, f32, f32, bool)> = Vec::new();
        for &(node, weight, speed, looped) in &main_wants.0 {
            let Some((name, part)) = anims.clip_of(node) else { continue };
            // Leg-only layers don't touch the arms.
            if part == Part::Lower {
                continue;
            }
            // While the upper hands are busy, the lower ones fold.
            // Standing about, they rest folded too.
            let busy = name.starts_with("Pistol") || matches!(name, "Idle_Loop" | "Idle_Talking_Loop" | "Idle_No_Loop" | "Yes" | "Interact" | "Consume" | "Idle_Torch_Loop" | "Idle_TalkingPhone_Loop" | "Idle_Lantern_Loop" | "Fixing_Kneeling" | "Driving_Loop" | "Idle_Rail_Loop");
            let (node, speed, looped) = match (busy, fold) {
                (true, Some(f)) => (f, 1.0, true),
                _ => (anims.node(name, Part::Full).unwrap_or(node), speed, looped),
            };
            match out.iter_mut().find(|w| w.0 == node) {
                Some(w) => w.1 += weight,
                None => out.push((node, weight, speed, looped)),
            }
        }
        wants.0 = out;
        // Walking and running, the lower pair swings half a stride behind.
        let (Some(mut player), Some(main), Some(graph)) = (player, main_player, graph) else { continue };
        for name in ["Walk_Loop", "Jog_Fwd_Loop", "Sprint_Loop", "Crouch_Fwd_Loop"] {
            let Some(mine) = anims.node(name, Part::Full) else { continue };
            let Some(theirs) = [Part::Full, Part::Upper, Part::Lower].iter().filter_map(|p| anims.nodes.get(&(name, *p))).find_map(|n| main.animation(*n)) else { continue };
            let Some(bevy::animation::graph::AnimationNodeType::Clip(clip)) = graph.get(mine).map(|n| &n.node_type) else { continue };
            let Some(len) = clips.get(clip).map(|c| c.duration()).filter(|d| *d > 0.0) else { continue };
            if let Some(a) = player.animation_mut(mine) {
                a.seek_to((theirs.seek_time() + len * 0.5).rem_euclid(len));
            }
        }
    }
}
