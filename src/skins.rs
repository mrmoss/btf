//! Every creature's procedural body swapped for a supplied model, keeping
//! its behaviour (AI, health, hit spheres). Two kinds of skin:
//! - beasts on the shared character skeleton (Bestiary Imp and Puglin
//!   bodies), animated by the Universal Animation Library through the rig;
//! - stand-alone animated models (MegaKit aliens), playing their own clips.
//! The old procedural meshes are hidden.

use std::collections::{HashMap, HashSet};

use bevy::{gltf::Gltf, prelude::*};

use crate::{gear::Scannable, rig::{Kit, Outfit, Sex}, textures::hash3};

pub struct SkinsPlugin;

impl Plugin for SkinsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, (reskin, hide_procedural, bind_models, animate_models, dump_skins, dump_model_anims, dump_unbound, dump_feet).chain()).add_systems(PostUpdate, look_at_creature.after(bevy::transform::TransformSystems::Propagate)).add_systems(Update, far_models);
    }
}

/// Marks a creature as reskinned.
#[derive(Component)]
pub struct Reskinned;

/// The supplied model under a reskinned creature (its meshes stay visible).
#[derive(Component)]
pub struct SkinModel;

/// A stand-alone model's file, and its clips once bound.
#[derive(Component)]
struct ModelAnims {
    owner: Entity,
    nodes: HashMap<String, AnimationNodeIndex>,
    playing: String,
}

#[derive(Component)]
pub struct ModelFile(pub &'static str);

/// What each creature becomes.
enum Skin {
    /// A rigged beast: which body (0 Imp, 1 Puglin), size, skin colour.
    Beast(u32, f32, Color),
    /// A stand-alone model: file, size, height above the ground.
    Model(&'static str, f32, f32),
}

/// How far each stand-alone model reaches below its origin, at size 1 (from
/// its meshes' bounds): these models are centred on their middle, not their
/// feet, and stood at the origin they sank into the ground.
fn under_origin(file: &str) -> f32 {
    match file {
        "models/aliens/Alien_Cyclop.gltf" => 1.09,
        "models/aliens/Alien_Oculichrysalis.gltf" => 0.87,
        "models/aliens/Alien_Scolitex.gltf" => 1.08,
        _ => 0.0,
    }
}

fn pick(title: &str) -> Option<(Skin, &'static str, &'static str)> {
    Some(match title {
        "RAZORBACK" => (Skin::Beast(0, 2.6, Color::srgb(0.32, 0.26, 0.3)), "RAZORBACK", "Horned, clawed, twice your height. Hunts alone, runs you down, eats whatever it kills."),
        "GREAT SERPENT" => (Skin::Beast(1, 2.4, Color::srgb(0.42, 0.36, 0.22)), "MAULER", "Squat, tusked, as heavy as a groundcar. Waits in cover, then charges."),
        "GRAZER" => (Skin::Model("models/aliens/Alien_Cyclop.gltf", 2.2, 0.0), "GRAZER", "One great eye, a soft blue hide. Herds drift together, grazing. Everything here eats them."),
        "SKITTERER" => (Skin::Model("models/aliens/Alien_Oculichrysalis.gltf", 0.8, 0.0), "SKITTERER", "Small, many-eyed, quick. Mostly nerves."),
        "BLOOM" => (Skin::Model("models/aliens/Alien_Oculichrysalis.gltf", 1.5, 0.9), "BLOOM", "A drifting colony organism, all eyes and soft folds. Communicates in light. Nobody is sure what it buys."),
        "STRIDER" => (Skin::Model("models/aliens/Alien_Scolitex.gltf", 1.05, 0.0), "STRIDER", "Tall, many-limbed, patient, precise, and very good with machinery."),
        "GLIDER" => (Skin::Model("models/aliens/Alien_Scolitex.gltf", 0.6, 0.0), "GLIDER", "Paces long loops through the scrub on stilt legs, trailing its feelers. Harmless, as far as anyone knows."),
        // The worlds' set pieces (sites.rs).
        "THE SLEEPER" => (Skin::Model("models/aliens/Alien_Oculichrysalis.gltf", 9.0, 0.0), "THE SLEEPER", "Forty metres of folded flesh and eyes under the great dome. It breathes about once an hour. The city was built around it, or for it."),
        "ICE STRIDER" => (Skin::Model("models/aliens/Alien_Scolitex.gltf", 1.6, 0.0), "ICE STRIDER", "Long-legged and slow, picking its way between the domes. It keeps the city's glass clean. Nobody told it the city died."),
        "MAGMA GRAZER" => (Skin::Model("models/aliens/Alien_Cyclop.gltf", 2.8, 0.0), "MAGMA GRAZER", "Wades the lava shallows, cropping something off the cooling crust. Its hide smokes. The colossus doesn't seem to bother it."),
        "DUNE GLIDER" => (Skin::Model("models/aliens/Alien_Scolitex.gltf", 0.9, 0.0), "DUNE GLIDER", "Skims the sand between the towers on stilt legs, feeling for something under the dunes."),
        _ => return None,
    })
}

#[allow(clippy::type_complexity)]
fn reskin(mut commands: Commands, assets: Res<AssetServer>, q: Query<(Entity, &Scannable), Without<Reskinned>>) {
    for (e, s) in &q {
        let Some((skin, title, blurb)) = pick(&s.title) else { continue };
        commands.entity(e).insert((Reskinned, Scannable::new(title, blurb, s.radius)));
        match skin {
            Skin::Beast(body, scale, colour) => {
                // A morph that picks the race body (key % 4) and its colour.
                let k = hash3(e.index().index() as i32, 3, 3, 3);
                let mut m = crate::alien::Morph::random((k * 1e6) as u32);
                m.key = 1000 + 4 * (1 + (k * 1000.0) as u32) + body;
                m.skin = colour;
                m.extras.clear();
                m.arms4 = false;
                m.tail = None;
                let outfit = Outfit { sex: Sex::Male, hair_color: Color::BLACK, kit: Kit::Beast, hair: Vec::new(), hide: Vec::new(), helmeted: false, morph: Some(m) };
                commands.spawn((SkinModel, outfit, Transform::from_scale(Vec3::splat(scale)), Visibility::default(), ChildOf(e)));
            }
            Skin::Model(file, scale, lift) => {
                // (Raised so its lowest point, not its middle, is at the ground.)
                let lift = lift + under_origin(file) * scale;
                commands.spawn((SkinModel, ModelFile(file), SceneRoot(assets.load(GltfAssetLabel::Scene(0).from_asset(file))), Transform::from_xyz(0.0, lift, 0.0).with_scale(Vec3::splat(scale)), Visibility::default(), ChildOf(e)));
            }
        }
    }
}

/// Keep the procedural body hidden (its parts keep animating unseen).
fn hide_procedural(
    creatures: Query<Entity, With<Reskinned>>,
    children: Query<&Children>,
    models: Query<(), With<SkinModel>>,
    mut meshes: Query<&mut Visibility, With<Mesh3d>>,
) {
    for c in &creatures {
        let mut keep = HashSet::new();
        for d in children.iter_descendants(c) {
            if models.contains(d) {
                keep.insert(d);
                keep.extend(children.iter_descendants(d));
            }
        }
        for d in children.iter_descendants(c) {
            if keep.contains(&d) {
                continue;
            }
            if let Ok(mut v) = meshes.get_mut(d) {
                v.set_if_neq(Visibility::Hidden);
            }
        }
    }
}

fn bind_models(
    mut commands: Commands,
    assets: Res<AssetServer>,
    gltfs: Res<Assets<Gltf>>,
    mut graphs: ResMut<Assets<AnimationGraph>>,
    players: Query<Entity, (With<AnimationPlayer>, Without<ModelAnims>)>,
    parents: Query<&ChildOf>,
    files: Query<&ModelFile>,
    reskinned: Query<(), With<Reskinned>>,
    // Held, so the files' animation data stays loaded (a handle that's
    // dropped straight away never finishes loading).
    mut held: Local<HashMap<&'static str, Handle<Gltf>>>,
) {
    for e in &players {
        let Some(file) = parents.iter_ancestors(e).find_map(|a| files.get(a).ok()) else { continue };
        let Some(owner) = parents.iter_ancestors(e).find(|a| reskinned.contains(*a)) else { continue };
        let h = held.entry(file.0).or_insert_with(|| assets.load::<Gltf>(file.0)).clone();
        let Some(g) = gltfs.get(&h) else { continue };
        let mut graph = AnimationGraph::new();
        let mut nodes = HashMap::new();
        for (name, clip) in &g.named_animations {
            nodes.insert(name.to_string(), graph.add_clip(clip.clone(), 1.0, graph.root));
        }
        commands.entity(e).insert((AnimationGraphHandle(graphs.add(graph)), AnimationTransitions::new(), ModelAnims { owner, nodes, playing: String::new() }));
    }
}

/// Plays a model's clip by how it's moving (most of these only idle).
fn animate_models(
    time: Res<Time>,
    owners: Query<(&GlobalTransform, Option<&crate::combat::Health>)>,
    mut q: Query<(&mut ModelAnims, &mut AnimationPlayer, &mut AnimationTransitions)>,
    mut last: Local<HashMap<Entity, Vec3>>,
) {
    let dt = time.delta_secs().max(1e-4);
    for (mut a, mut player, mut tr) in &mut q {
        let Ok((gt, hp)) = owners.get(a.owner) else { continue };
        let p = gt.translation();
        let speed = last.insert(a.owner, p).map(|q| q.distance(p) / dt).unwrap_or(0.0);
        let want = if hp.is_some_and(|h| !h.alive()) {
            "Hit"
        } else if speed > 4.0 {
            "Run"
        } else if speed > 0.3 {
            "Walk"
        } else {
            "Idle"
        };
        let pick = [want, "Walk", "Idle", "Alien_Idle"].into_iter().find(|n| a.nodes.contains_key(*n)).unwrap_or("");
        if pick.is_empty() || a.playing == pick {
            // Moving faster plays the idle faster (they undulate along).
            if let Some(&i) = a.nodes.get(&a.playing) {
                if let Some(anim) = player.animation_mut(i) {
                    anim.set_speed(1.0 + speed * 0.25);
                }
            }
            continue;
        }
        if let Some(&i) = a.nodes.get(pick) {
            tr.play(&mut player, i, std::time::Duration::from_millis(250)).repeat();
            a.playing = pick.to_string();
        }
    }
}

/// BTF_DUMP_SKINS: what each reskinned creature has.
pub fn dump_skins(
    time: Res<Time>,
    q: Query<(Entity, &Scannable, &GlobalTransform), With<Reskinned>>,
    children: Query<&Children>,
    rigs: Query<(&crate::rig::RigModel, &Visibility, &InheritedVisibility)>,
    models: Query<(&Visibility, &InheritedVisibility), With<SkinModel>>,
    player: Single<&GlobalTransform, With<crate::player::Player>>,
) {
    if std::env::var_os("BTF_DUMP_SKINS").is_none() || (time.elapsed_secs() - 6.0).abs() > 0.02 {
        return;
    }
    for (e, s, gt) in &q {
        let mut rig = None;
        let mut model = None;
        for d in children.iter_descendants(e) {
            if let Ok((r, v, iv)) = rigs.get(d) {
                rig = Some((r.armature.is_some(), *v, iv.get()));
            }
            if let Ok((v, iv)) = models.get(d) {
                model = Some((*v, iv.get()));
            }
        }
        println!("SKIN {} dist {:.0} rig {:?} model {:?}", s.title, gt.translation().distance(player.translation()), rig, model);
    }
}

/// BTF_DUMP_MODELANIMS: each creature model's clip and how far it's played
/// (at 12 s), with its owner's name.
fn dump_model_anims(
    time: Res<Time>,
    mut done: Local<bool>,
    q: Query<(&ModelAnims, &AnimationPlayer)>,
    names: Query<&Scannable>,
    unbound: Query<Entity, (With<SkinModel>, Without<ModelAnims>)>,
) {
    if std::env::var_os("BTF_DUMP_MODELANIMS").is_none() || *done || time.elapsed_secs() < 12.0 {
        return;
    }
    *done = true;
    for (a, p) in &q {
        let t = a.nodes.get(&a.playing).and_then(|i| p.animation(*i)).map(|x| x.seek_time()).unwrap_or(-1.0);
        println!("MANIM {} playing '{}' t {t:.2} clips {:?}", names.get(a.owner).map(|s| s.title.as_str()).unwrap_or("?"), a.playing, a.nodes.keys().collect::<Vec<_>>());
    }
    println!("MANIM skin models {}", unbound.iter().count());
}

/// BTF_DUMP_MODELANIMS (also): why creature models aren't bound.
fn dump_unbound(
    time: Res<Time>,
    mut done: Local<bool>,
    models: Query<(Entity, &ModelFile), With<SkinModel>>,
    children: Query<&Children>,
    players: Query<(), With<AnimationPlayer>>,
    stowed: Query<(), With<crate::rig::StowedPlayer>>,
    assets: Res<AssetServer>,
    gltfs: Res<Assets<Gltf>>,
) {
    if std::env::var_os("BTF_DUMP_MODELANIMS").is_none() || *done || time.elapsed_secs() < 12.0 {
        return;
    }
    *done = true;
    for (e, f) in models.iter().take(6) {
        let n = children.iter_descendants(e).filter(|d| players.contains(*d)).count();
        let s = children.iter_descendants(e).filter(|d| stowed.contains(*d)).count();
        let loaded = gltfs.get(&assets.load::<Gltf>(f.0)).map(|g| g.named_animations.len());
        println!("UNBOUND {} players {n} stowed {s} descendants {} gltf anims {loaded:?}", f.0, children.iter_descendants(e).count());
    }
}

/// BTF_DUMP_FEET: for each creature model, the lowest point of its meshes
/// against the ground under it (on a ground patch), at 13 s.
fn dump_feet(
    time: Res<Time>,
    mut done: Local<bool>,
    models: Query<(Entity, &ChildOf), With<SkinModel>>,
    children: Query<&Children>,
    meshes: Query<(&GlobalTransform, &bevy::camera::primitives::Aabb, Option<&bevy::mesh::skinning::SkinnedMesh>, &Mesh3d)>,
    owners: Query<(&GlobalTransform, &Scannable, &ChildOf)>,
    decks: Query<(&crate::ship::Deck, &GlobalTransform)>,
    joints: Query<&GlobalTransform>,
    mesh_assets: Res<Assets<Mesh>>,
    ibms: Res<Assets<bevy::mesh::skinning::SkinnedMeshInverseBindposes>>,
) {
    if std::env::var_os("BTF_DUMP_FEET").is_none() || *done || time.elapsed_secs() < 13.0 {
        return;
    }
    *done = true;
    for (m, owner) in models.iter() {
        let Ok((ogt, sc, odeck)) = owners.get(owner.parent()) else { continue };
        let Ok((deck, dgt)) = decks.get(odeck.parent()) else { continue };
        let mut low = f32::MAX;
        for d in children.iter_descendants(m) {
            if let Ok((gt, aabb, skin, mesh)) = meshes.get(d) {
                // Skinned: where its vertices are drawn in the current pose.
                if let (Some(skin), Some(m)) = (skin, mesh_assets.get(&mesh.0)) {
                    use bevy::mesh::VertexAttributeValues as V;
                    let (Some(V::Float32x3(pos)), Some(V::Uint16x4(ji)), Some(V::Float32x4(jw)), Some(ib)) = (m.attribute(Mesh::ATTRIBUTE_POSITION), m.attribute(Mesh::ATTRIBUTE_JOINT_INDEX), m.attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT), ibms.get(&skin.inverse_bindposes)) else { continue };
                    let mats: Vec<Mat4> = skin.joints.iter().zip(ib.iter()).map(|(j, b)| joints.get(*j).map(|g| g.to_matrix()).unwrap_or(Mat4::IDENTITY) * *b).collect();
                    for ((p, i), w) in pos.iter().zip(ji.iter()).zip(jw.iter()) {
                        let v = Vec3::from(*p);
                        let mut out = Vec3::ZERO;
                        for k in 0..4 {
                            if let Some(m) = mats.get(i[k] as usize) {
                                out += m.transform_point3(v) * w[k];
                            }
                        }
                        low = low.min(dgt.affine().inverse().transform_point3(out).y);
                    }
                    continue;
                }
                let c = Vec3::from(aabb.center);
                let h = Vec3::from(aabb.half_extents);
                for k in 0..8 {
                    let corner = c + h * Vec3::new(if k & 1 == 0 { -1.0 } else { 1.0 }, if k & 2 == 0 { -1.0 } else { 1.0 }, if k & 4 == 0 { -1.0 } else { 1.0 });
                    let w = dgt.affine().inverse().transform_point3(gt.transform_point(corner));
                    low = low.min(w.y);
                }
            }
        }
        let at = dgt.affine().inverse().transform_point3(ogt.translation());
        println!("FEET {} owner-above-ground {:.2} model-low-above-ground {:.2}", sc.title, at.y - deck.ground_y(at.xz()), low - deck.ground_y(at.xz()));
    }
}

/// BTF_LOOKAT=<title>: the camera looks at the nearest creature of that
/// kind, from 9 m off and a little above (for screenshots).
#[allow(clippy::type_complexity)]
pub fn look_at_creature(
    who: Query<(&GlobalTransform, &Scannable), With<Reskinned>>,
    mut cam: Query<(&mut Transform, &mut GlobalTransform, &ChildOf), (With<crate::player::PlayerCamera>, Without<Reskinned>)>,
    globals: Query<&GlobalTransform, (Without<Reskinned>, Without<crate::player::PlayerCamera>)>,
    mut target: Local<Option<Vec3>>,
) {
    let Some(title) = std::env::var("BTF_LOOKAT").ok() else { return };
    let Ok((mut tf, mut cgt, parent)) = cam.single_mut() else { return };
    let Ok(pgt) = globals.get(parent.parent()) else { return };
    let here = cgt.translation();
    let Some((gt, _)) = who.iter().filter(|(_, s)| s.title == title).min_by(|a, b| a.0.translation().distance(here).total_cmp(&b.0.translation().distance(here))) else { return };
    let at = gt.translation();
    let up = (pgt.up().as_vec3()).normalize();
    let side = up.any_orthonormal_vector();
    let eye = at + side * 9.0 + up * 2.0;
    *target = Some(at);
    let want = Transform::from_translation(eye).looking_at(at + up * 0.5, up);
    *tf = Transform::from_matrix(pgt.affine().inverse() * want.to_matrix());
    *cgt = GlobalTransform::from(want);
}

/// Creature models far from you are hidden and their animation put aside
/// (a paused player still poses every bone); they come back as you near.
fn far_models(
    time: Res<Time>,
    mut next: Local<f32>,
    cam: Query<&GlobalTransform, With<crate::player::PlayerCamera>>,
    mut models: Query<(Entity, &GlobalTransform, &mut Visibility), With<SkinModel>>,
    children: Query<&Children>,
    players: Query<&AnimationPlayer>,
    stowed: Query<&StowedModelPlayer>,
    mut commands: Commands,
) {
    if time.elapsed_secs() < *next {
        return;
    }
    *next = time.elapsed_secs() + 0.3;
    let Some(c) = cam.iter().next().map(|g| g.translation()) else { return };
    for (m, gt, mut vis) in &mut models {
        let far = gt.translation().distance(c) > 150.0;
        vis.set_if_neq(if far { Visibility::Hidden } else { Visibility::Inherited });
        for d in children.iter_descendants(m) {
            if far {
                if let Ok(p) = players.get(d) {
                    commands.entity(d).insert(StowedModelPlayer(p.clone())).remove::<AnimationPlayer>();
                }
            } else if let Ok(st) = stowed.get(d) {
                commands.entity(d).insert(st.0.clone()).remove::<StowedModelPlayer>();
            }
        }
    }
}

/// A far creature model's animation player, kept until it's near again.
#[derive(Component)]
struct StowedModelPlayer(AnimationPlayer);
