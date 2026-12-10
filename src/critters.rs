//! Robots (Quaternius Sci-Fi Essentials kit, CC0): eye drones and small
//! four-legged maintenance walkers aboard ships and the station, and a
//! stranded, hostile group (a big crawler among them) around the crashed
//! colony ship. They wander, idle, look about; the stranded walkers turn on
//! you if you get too close.

use std::{collections::HashMap, time::Duration};

use bevy::{gltf::Gltf, prelude::*};

use crate::{
    combat::{Health, HitSphere},
    projectile::Bleeds,
    gear::Scannable,
    player::Player,
    textures::hash3,
};

pub struct CrittersPlugin;

impl Plugin for CrittersPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, load).add_systems(Update, (populate, bind, roam).chain());
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Trilobite,
    QuadShell,
    EyeDrone,
}

impl Kind {
    fn file(self) -> &'static str {
        match self {
            Kind::Trilobite => "models/creatures/Enemy_Trilobite.gltf",
            Kind::QuadShell => "models/creatures/Enemy_QuadShell.gltf",
            Kind::EyeDrone => "models/creatures/Enemy_EyeDrone.gltf",
        }
    }
}

#[derive(Resource)]
struct CritterAssets {
    gltf: HashMap<&'static str, Handle<Gltf>>,
}

fn load(mut commands: Commands, assets: Res<AssetServer>) {
    let gltf = [Kind::Trilobite, Kind::QuadShell, Kind::EyeDrone].iter().map(|k| (k.file(), assets.load(k.file()))).collect();
    commands.insert_resource(CritterAssets { gltf });
}

#[derive(Component)]
pub(crate) struct Critter {
    kind: Kind,
    heading: f32,
    speed: f32,
    timer: f32,
    /// Hostile and close: closing in to attack.
    angry: bool,
    /// Stranded robots defend the wreck; shipboard ones mind their work.
    hostile: bool,
    /// Wander radius (planet ground) or 0 = keep to the deck's floors.
    range: f32,
}

/// Its animation player, once the model has loaded.
#[derive(Component)]
struct CritterAnims {
    owner: Entity,
    nodes: HashMap<String, AnimationNodeIndex>,
    playing: String,
}

#[derive(Component)]
struct Populated;

/// Robots on: traffic ships (once fitted out), the station, and around the
/// crashed colony ship on the moon.
#[allow(clippy::type_complexity)]
fn populate(
    mut commands: Commands,
    ca: Option<Res<CritterAssets>>,
    assets: Res<AssetServer>,
    ships: Query<Entity, (With<crate::boarding::Fitted>, Without<Populated>)>,
    station: Query<Entity, (With<crate::station::StationDeck>, Without<Populated>)>,
    moon: Query<Entity, (With<crate::moon::MoonDeck>, Without<Populated>)>,
) {
    let Some(_) = ca else { return };
    let spawn = |commands: &mut Commands, deck: Entity, kind: Kind, at: Vec2, hostile: bool, range: f32, k: i32| {
        let (scale, title, blurb, radius, hp) = match (kind, hostile) {
            (Kind::Trilobite, _) => (0.55, "SALVAGE CRAWLER", "Heavy industrial crawler from the colony ship. Its safeties are long gone.", 0.9, 60.0),
            (Kind::QuadShell, true) => (0.9, "SECURITY WALKER", "The colony ship's security walker, still guarding a wreck nobody's coming back for.", 0.6, 30.0),
            (Kind::QuadShell, false) => (0.5, "MAINTENANCE WALKER", "Crawls the ducts and the hold, fixing what breaks. Ignore it and it ignores you.", 0.35, 15.0),
            (Kind::EyeDrone, _) => (0.45, "SURVEY DRONE", "Floats through the corridors, logging everything. Ship's eyes.", 0.3, 8.0),
        };
        let root = commands
            .spawn((
                Critter { kind, heading: hash3(k, 1, 1, 1) * 6.28, speed: 0.0, timer: hash3(k, 2, 2, 2) * 3.0, angry: false, hostile, range },
                Health::new(hp),
                Bleeds,
                Scannable::new(title, blurb, radius + 0.3),
                Transform::from_xyz(at.x, 0.0, at.y),
                Visibility::default(),
                ChildOf(deck),
            ))
            .id();
        if range > 0.0 {
            commands.entity(root).insert(crate::moon::Grounded::default());
        }
        let lift = if kind == Kind::EyeDrone { 1.7 } else { 0.0 };
        commands.spawn((SceneRoot(assets.load(GltfAssetLabel::Scene(0).from_asset(kind.file()))), Transform::from_xyz(0.0, lift, 0.0).with_scale(Vec3::splat(scale)), ChildOf(root)));
        commands.spawn((HitSphere { radius, owner: root }, Transform::from_xyz(0.0, lift + radius, 0.0), Visibility::default(), ChildOf(root)));
    };
    for (n, deck) in ships.iter().enumerate() {
        commands.entity(deck).insert(Populated);
        spawn(&mut commands, deck, Kind::EyeDrone, Vec2::new(0.0, 0.0), false, 0.0, n as i32 * 7);
        if n % 2 == 0 {
            spawn(&mut commands, deck, Kind::QuadShell, Vec2::new(0.0, 3.0), false, 0.0, n as i32 * 7 + 1);
        }
    }
    for deck in &station {
        commands.entity(deck).insert(Populated);
        for k in 0..4 {
            spawn(&mut commands, deck, Kind::EyeDrone, Vec2::new(-20.0, 150.0 + k as f32 * 25.0), false, 0.0, 900 + k);
        }
    }
    for deck in &moon {
        commands.entity(deck).insert(Populated);
        // Stranded round the wreck of the colony ship.
        for (k, kind) in [Kind::Trilobite, Kind::QuadShell, Kind::QuadShell, Kind::EyeDrone, Kind::QuadShell].into_iter().enumerate() {
            let a = k as f32 * 1.3;
            spawn(&mut commands, deck, kind, Vec2::new(a.cos(), a.sin()) * (22.0 + k as f32 * 4.0), true, 60.0, 500 + k as i32);
        }
    }
}

/// When a creature's model has loaded, give its animation player a graph of
/// the model's own clips.
fn bind(
    mut commands: Commands,
    ca: Option<Res<CritterAssets>>,
    gltfs: Res<Assets<Gltf>>,
    mut graphs: ResMut<Assets<AnimationGraph>>,
    players: Query<Entity, Added<AnimationPlayer>>,
    parents: Query<&ChildOf>,
    critters: Query<&Critter>,
) {
    let Some(ca) = ca else { return };
    for e in &players {
        let Some((owner, c)) = parents.iter_ancestors(e).find_map(|a| critters.get(a).ok().map(|c| (a, c))) else { continue };
        let Some(g) = ca.gltf.get(c.kind.file()).and_then(|h| gltfs.get(h)) else { continue };
        let mut graph = AnimationGraph::new();
        let mut nodes = HashMap::new();
        for (name, clip) in &g.named_animations {
            nodes.insert(name.to_string(), graph.add_clip(clip.clone(), 1.0, graph.root));
        }
        if std::env::var_os("BTF_DUMP_CRIT").is_some() { println!("CRIT bound {:?}", nodes.keys().collect::<Vec<_>>()); }
        commands.entity(e).insert((AnimationGraphHandle(graphs.add(graph)), AnimationTransitions::new(), CritterAnims { owner, nodes, playing: String::new() }));
    }
}

fn roam(
    time: Res<Time>,
    player: Single<(Entity, &GlobalTransform, &ChildOf), With<Player>>,
    mut critters: Query<(Entity, &mut Critter, &mut Transform, &GlobalTransform, &Health, &ChildOf)>,
    decks: Query<&crate::ship::Deck>,
    mut anims: Query<(&mut CritterAnims, &mut AnimationPlayer, &mut AnimationTransitions)>,
    mut damage: ResMut<crate::combat::DamageQueue>,
) {
    let dt = time.delta_secs().min(0.05);
    let (pe, pgt, pdeck) = *player;
    let mut want: HashMap<Entity, &'static str> = HashMap::new();
    let dump = std::env::var_os("BTF_DUMP_CRIT").is_some() && (time.elapsed_secs() * 0.5).fract() < dt * 0.5;
    for (e, mut c, mut tf, gt, hp, deck) in &mut critters {
        if dump {
            println!("CRIT at local {:?} dist {:.1} same {}", tf.translation, gt.translation().distance(pgt.translation()), deck.parent() == pdeck.parent());
        }
        if !hp.alive() {
            tf.translation.y = 0.0;
            want.insert(e, "Hit");
            continue;
        }
        let same_deck = deck.parent() == pdeck.parent();
        let to_you = pgt.translation() - gt.translation();
        let d = to_you.length();
        // Strider-shells defend their ground; the rest just watch.
        c.angry = c.hostile && same_deck && c.kind == Kind::QuadShell && d < 14.0;
        let (run, walk) = match (c.kind, c.range > 0.0) {
            (Kind::Trilobite, _) => (2.5, 0.9),
            (Kind::QuadShell, true) => (6.5, 1.6),
            (Kind::QuadShell, false) => (2.0, 0.6),
            (Kind::EyeDrone, _) => (3.0, 0.8),
        };
        if c.angry {
            let dir = Vec2::new(to_you.x, to_you.z).normalize_or_zero();
            c.heading = (-dir.x).atan2(-dir.y);
            c.speed = if d > 2.2 { run } else { 0.0 };
            if d <= 2.2 {
                c.timer -= dt;
                if c.timer <= 0.0 {
                    c.timer = 1.4;
                    damage.0.push((pe, 8.0));
                }
                want.insert(e, "Attack");
            }
        } else {
            c.timer -= dt;
            if c.timer <= 0.0 {
                let h = hash3(e.to_bits() as i32, (time.elapsed_secs() * 2.0) as i32, 1, 77);
                c.timer = 2.0 + h * 5.0;
                c.heading += (h - 0.5) * 2.5;
                c.speed = if h < 0.45 { 0.0 } else { walk };
            }
        }
        // Keep to the ground near home, or to the deck's rooms.
        let pos = tf.translation.xz();
        if c.range > 0.0 && pos.length() > c.range {
            c.heading = (pos.x).atan2(pos.y);
        }
        let fwd = Vec2::new(-c.heading.sin(), -c.heading.cos());
        let mut next = pos + fwd * c.speed * dt;
        if c.range <= 0.0 {
            if let Ok(deck) = decks.get(deck.parent()) {
                if !deck.on_floor(next) {
                    c.heading += std::f32::consts::PI * 0.75;
                    next = pos;
                } else {
                    next = crate::player::resolve_collisions(next, deck, 0.0);
                }
            }
        }
        tf.translation.x = next.x;
        tf.translation.z = next.y;
        // Height above the ground (stick_to_ground adds the terrain), or the deck.
        tf.translation.y = 0.0;
        let turn = Quat::from_rotation_y(c.heading + std::f32::consts::PI);
        tf.rotation = tf.rotation.slerp(turn, (dt * 4.0).min(1.0));
        want.entry(e).or_insert(if c.speed > walk + 0.5 {
            "Run"
        } else if c.speed > 0.1 {
            "Walk"
        } else if c.timer > 3.0 {
            "Look"
        } else {
            "Idle"
        });
    }
    for (mut a, mut player, mut tr) in &mut anims {
        let Some(&clip) = want.get(&a.owner) else { continue };
        // Drones have no walk: they drift, idling.
        let clip = if a.nodes.contains_key(clip) { clip } else { "Idle" };
        if a.playing != clip {
            if let Some(&i) = a.nodes.get(clip) {
                let looped = !matches!(clip, "Hit");
                let p = tr.play(&mut player, i, Duration::from_millis(250));
                if looped {
                    p.repeat();
                }
                a.playing = clip.to_string();
            }
        }
    }
}
