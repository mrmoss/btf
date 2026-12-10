//! Consequences.
//! - **Station security**: hurt anyone aboard the station and the guards come
//!   for you. They hunt through the concourse, corridor and bazaar and open
//!   fire on sight. It blows over after a while if you stop.
//! - **Ships hold grudges**: shoot a ship and the patrol cutters turn on you.
//!   A little friendly fire is forgiven, more so while a ship is busy fighting
//!   the green sphere.
//! - **Your hull takes hits**: rounds and rays that strike a ship you're aboard
//!   shake through to you (there's no ship damage model yet).

use bevy::prelude::*;

use crate::{
    bazaar::{neighbours, spawn_person, Civilian, Species, NODES},
    combat::{Attacks, DamageQueue, DamageSet, Health, HitSphere, HullSphere, HurtFlash},
    physics::HullRadius,
    player::{vessel_of, Player, PlayerSet},
    ship::{Deck, PlayerShip, Ship, ShipSim},
    station::{Station, StationDeck},
    universe::{Globe, Traffic},
};

pub struct LawPlugin;

impl Plugin for LawPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Law>()
            .init_resource::<PlayerVessel>()
            .add_systems(Startup, spawn_guards.after(crate::station::spawn_station))
            .add_systems(PostStartup, arm_hulls.after(crate::player::spawn_player))
            .add_systems(Update, track_vessel.in_set(LawSet).after(ShipSim))
            .add_systems(Update, (guards, wanted_banner).after(PlayerSet))
            .add_systems(Startup, spawn_banner)
            .add_systems(PostUpdate, (judge, hull_to_crew, classify_harm).chain().before(DamageSet))
            .init_resource::<LastHarm>()
            .add_systems(Update, (death_screen, hit_markers))
            .init_resource::<HitFrom>()
            .init_resource::<LastShip>()
            .add_systems(Update, (note_last_ship, respawn_aboard).chain().after(PlayerSet));
    }
}

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct LawSet;

/// How much trouble you're in: seconds left on each, 0 = none.
#[derive(Resource, Default)]
pub struct Law {
    pub station: f32,
    pub space: f32,
    grudges: Vec<(Entity, f32)>,
}

/// The ship you're aboard, if it's flying free: (ship, position, velocity).
#[derive(Resource, Default)]
pub struct PlayerVessel(pub Option<(Entity, Vec3, Vec3)>);

/// A ship whose hull hits are felt by whoever is aboard.
#[derive(Component)]
pub struct ShipHull;

#[derive(Component)]
pub struct Guard {
    post: Vec2,
    cool: f32,
    revive: f32,
    /// Has you in its sights (for animation).
    pub aiming: bool,
    /// Where it stood last frame (a host's guard here: is it walking?).
    last: Vec2,
}

/// Walk-cycle state for NPCs that move themselves (read by the bazaar animator).
#[derive(Component, Default)]
pub struct Gait {
    pub phase: f32,
    pub amount: f32,
}

/// Tips a dead body over where it stands.
pub fn fall_over(tf: &mut Transform, dt: f32, floats: bool) {
    let (yaw, _, _) = tf.rotation.to_euler(EulerRot::YXZ);
    let lying = Quat::from_rotation_y(yaw) * Quat::from_rotation_x(-1.45);
    tf.rotation = tf.rotation.slerp(lying, (dt * 5.0).min(1.0));
    tf.translation.y = if floats { (tf.translation.y - dt * 2.0).max(-1.3) } else { (tf.translation.y - dt).max(0.1) };
}

fn arm_hulls(mut commands: Commands, ships: Query<(Entity, &HullRadius), (With<Ship>, Or<(With<PlayerShip>, With<crate::fighter::Fighter>)>)>) {
    for (e, r) in &ships {
        // Freighter and fighter hulls: they can be destroyed now.
        commands.entity(e).insert((ShipHull, Health::new(if r.0 > 7.0 { 2500.0 } else { 700.0 })));
        commands.spawn((HitSphere { radius: r.0 * 0.85, owner: e }, HullSphere, Transform::default(), Visibility::default(), ChildOf(e)));
    }
}

fn track_vessel(
    mut out: ResMut<PlayerVessel>,
    player: Single<&ChildOf, With<Player>>,
    is_ship: Query<(), With<Ship>>,
    parents: Query<&ChildOf>,
    ships: Query<(&Ship, &GlobalTransform), Without<Station>>,
) {
    out.0 = vessel_of(player.parent(), &is_ship, &parents).and_then(|v| ships.get(v).ok().filter(|(s, _)| !s.docked).map(|(s, gt)| (v, gt.translation(), s.vel)));
}

/// Reads this frame's hits and decides who's angry with you.
#[allow(clippy::too_many_arguments)]
fn judge(
    time: Res<Time>,
    attacks: Res<Attacks>,
    mut law: ResMut<Law>,
    player: Single<(Entity, &Health), With<Player>>,
    player_ships: Query<(), With<Ship>>,
    people: Query<(), Or<(With<Civilian>, With<Guard>)>>,
    traffic: Query<&GlobalTransform, With<Traffic>>,
    globe: Single<(&GlobalTransform, &Health), With<Globe>>,
) {
    let dt = time.delta_secs();
    let (pe, php) = *player;
    let (ggt, ghp) = *globe;
    for &(victim, attacker, amount) in &attacks.0 {
        let ours = attacker == pe || player_ships.contains(attacker);
        if !ours || victim == pe {
            continue;
        }
        if people.contains(victim) {
            law.station = 90.0;
        }
        if let Ok(gt) = traffic.get(victim) {
            // Stray rounds in the middle of a fight with the sphere are forgiven more readily.
            let busy = ghp.alive() && gt.translation().distance(ggt.translation()) < 6000.0;
            let tolerance = if busy { 80.0 } else { 20.0 };
            let g = match law.grudges.iter_mut().find(|(e, _)| *e == victim) {
                Some((_, g)) => {
                    *g += amount;
                    *g
                }
                None => {
                    law.grudges.push((victim, amount));
                    amount
                }
            };
            if g > tolerance {
                law.space = 150.0;
            }
        }
    }
    for (_, g) in &mut law.grudges {
        *g -= dt * 4.0;
    }
    law.grudges.retain(|(_, g)| *g > 0.0);
    law.station = (law.station - dt).max(0.0);
    if std::env::var_os("BTF_WANTED").is_some() {
        // Debug: keep security on alert.
        law.station = law.station.max(30.0);
        law.space = law.space.max(30.0);
    }
    law.space = (law.space - dt).max(0.0);
    if !php.alive() {
        law.station = 0.0;
        law.space = 0.0;
    }
}

/// Damage to a ship you're aboard comes through to you, softened. Hits on a
/// ship nobody is in are shrugged off (no ship damage yet).
fn hull_to_crew(
    mut queue: ResMut<DamageQueue>,
    mut hurt: ResMut<HurtFlash>,
    hulls: Query<(), With<ShipHull>>,
    player: Single<(Entity, &ChildOf), With<Player>>,
    is_ship: Query<(), With<Ship>>,
    parents: Query<&ChildOf>,
) {
    let (pe, deck) = *player;
    let aboard = vessel_of(deck.parent(), &is_ship, &parents);
    let mut felt = 0.0;
    queue.0.retain(|&(victim, amount)| {
        if !hulls.contains(victim) {
            return true;
        }
        if Some(victim) == aboard {
            felt += amount * 0.15;
        }
        // The hull takes the hit too.
        true
    });
    if felt > 0.0 {
        queue.0.push((pe, felt));
        hurt.0 = hurt.0.max(0.5);
    }
}

// ---------------------------------------------------------------------------
// Station security
// ---------------------------------------------------------------------------

const POSTS: [Vec2; 7] = [
    Vec2::new(-23.0, 244.0),
    Vec2::new(-20.0, 236.0),
    Vec2::new(-17.0, 200.0),
    Vec2::new(-17.0, 165.0),
    Vec2::new(-40.0, 262.0),
    Vec2::new(-42.5, 215.0),
    Vec2::new(-35.0, 188.0),
];

fn spawn_guards(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>, deck: Single<Entity, With<StationDeck>>) {
    for (k, post) in POSTS.into_iter().enumerate() {
        let g = spawn_person(&mut commands, &mut meshes, &mut materials, *deck, Species::Guard, Vec3::new(post.x, 0.0, post.y), k as f32 * 1.3, 900 + k as i32);
        commands.entity(g).insert((Guard { post, cool: 0.0, revive: 0.0, aiming: false, last: post }, Gait::default()));
    }
}

fn walkable(deck: &Deck, p: Vec2) -> bool {
    deck.on_floor(p) && !deck.boxes.iter().zip(&deck.tops).any(|(r, top)| *top > 0.4 && r.inflate(0.3).contains(p))
}

/// Clear line of fire between two points at chest height?
fn sight(deck: &Deck, a: Vec2, b: Vec2) -> bool {
    let n = (a.distance(b) / 0.4).ceil().max(1.0) as i32;
    (1..n).all(|k| {
        let p = a.lerp(b, k as f32 / n as f32);
        !deck.solid_at(Vec3::new(p.x, 1.4, p.y))
    })
}

fn nearest_node(deck: &Deck, p: Vec2) -> usize {
    // Prefer nodes in plain sight; otherwise just the closest.
    let mut best = (0, f32::MAX);
    for (i, n) in NODES.iter().enumerate() {
        let d = n.distance(p) + if sight(deck, p, *n) { 0.0 } else { 1000.0 };
        if d < best.1 {
            best = (i, d);
        }
    }
    best.0
}

/// Next node on the shortest hop path from `a` toward `b`.
fn next_hop(a: usize, b: usize) -> usize {
    if a == b {
        return a;
    }
    let mut prev = [usize::MAX; NODES.len()];
    let mut queue = std::collections::VecDeque::from([a]);
    prev[a] = a;
    while let Some(n) = queue.pop_front() {
        if n == b {
            break;
        }
        for m in neighbours(n) {
            if prev[m] == usize::MAX {
                prev[m] = n;
                queue.push_back(m);
            }
        }
    }
    let mut cur = b;
    while prev[cur] != a && prev[cur] != usize::MAX && cur != a {
        cur = prev[cur];
    }
    cur
}

/// Where to head for to reach `goal` from `me`: straight there if it's in
/// sight, otherwise along the aisle graph.
fn waypoint(deck: &Deck, me: Vec2, goal: Vec2) -> Vec2 {
    if sight(deck, me, goal) {
        return goal;
    }
    let a = nearest_node(deck, me);
    if NODES[a].distance(me) > 1.0 {
        return NODES[a];
    }
    NODES[next_hop(a, nearest_node(deck, goal))]
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn guards(
    mut commands: Commands,
    time: Res<Time>,
    law: Res<Law>,
    bullets: Option<Res<crate::projectile::BulletAssets>>,
    mut sfx: ResMut<crate::audio::SfxQueue>,
    station: Single<(Entity, &Deck, &GlobalTransform), With<StationDeck>>,
    player: Single<(&Transform, &ChildOf, &Health), (With<Player>, Without<Guard>)>,
    mut guards: Query<(Entity, &mut Guard, &mut Gait, &mut Transform, &mut Health, Has<crate::netsync::Puppet>), Without<Player>>,
    mut civilians: Query<(&mut Health, &mut Transform), (With<Civilian>, Without<Guard>, Without<Player>)>,
) {
    let dt = time.delta_secs().min(0.05);
    let (deck_e, deck, deck_gt) = *station;
    let (ptf, pdeck, php) = *player;
    let hunting = law.station > 0.0 && pdeck.parent() == deck_e && php.alive();
    let target = ptf.translation.xz();
    for (ge, mut g, mut gait, mut tf, mut hp, puppet) in &mut guards {
        g.cool -= dt;
        // (In a joined game the host's guards do as the host's game says:
        // where they go, whom they aim at and shoot, when they fall. Here
        // they only walk the way they're moving.)
        if puppet {
            let me = tf.translation.xz();
            let moving = hp.alive() && me.distance(g.last) > 0.2 * dt;
            g.last = me;
            gait.amount += ((if moving { 1.0 } else { 0.0 }) - gait.amount) * (dt * 8.0).min(1.0);
            gait.phase += 1.4 * dt * 2.4 * gait.amount;
            continue;
        }
        if !hp.alive() {
            gait.amount = 0.0;
            if law.station <= 0.0 {
                g.revive += dt;
                if g.revive > 45.0 {
                    // A replacement comes on shift.
                    hp.hp = hp.max;
                    g.revive = 0.0;
                    tf.translation = Vec3::new(g.post.x, 0.0, g.post.y);
                    tf.rotation = Quat::IDENTITY;
                }
            }
            continue;
        }
        let me = tf.translation.xz();
        let (goal, speed, stop) = if hunting { (target, 3.6, 7.0) } else { (g.post, 1.4, 0.4) };
        let see = hunting && me.distance(target) < 32.0 && sight(deck, me, target);
        let mut moving = false;
        if me.distance(goal) > stop || (hunting && !see) {
            let wp = waypoint(deck, me, goal);
            let to = wp - me;
            if to.length() > 0.05 {
                let step = to.normalize() * speed * dt;
                let next = if walkable(deck, me + step) {
                    Some(me + step)
                } else if walkable(deck, me + Vec2::new(step.x, 0.0)) {
                    Some(me + Vec2::new(step.x, 0.0))
                } else if walkable(deck, me + Vec2::new(0.0, step.y)) {
                    Some(me + Vec2::new(0.0, step.y))
                } else {
                    None
                };
                if let Some(n) = next {
                    tf.translation.x = n.x;
                    tf.translation.z = n.y;
                    moving = true;
                }
                if !see {
                    tf.rotation = tf.rotation.slerp(Quat::from_rotation_y((-to.x).atan2(-to.y)), (dt * 8.0).min(1.0));
                }
            }
        }
        gait.amount += ((if moving { 1.0 } else { 0.0 }) - gait.amount) * (dt * 8.0).min(1.0);
        gait.phase += speed * dt * 2.4 * gait.amount;
        g.aiming = see;
        if see {
            let to = target - me;
            tf.rotation = tf.rotation.slerp(Quat::from_rotation_y((-to.x).atan2(-to.y)), (dt * 10.0).min(1.0));
            if g.cool <= 0.0 {
                if let Some(b) = &bullets {
                    g.cool = 0.5;
                    let from = tf.translation + Vec3::new(0.0, 1.45, 0.0) + (tf.rotation * Vec3::NEG_Z) * 0.6;
                    let aim = ptf.translation + Vec3::new(0.0, 1.0 - 0.4 * 0.0, 0.0);
                    let t = time.elapsed_secs() + ge.index().index() as f32;
                    let jitter = Vec3::new((t * 37.1).sin(), (t * 23.7).cos() * 0.5, (t * 51.3).sin()) * 0.035;
                    let dir = ((aim - from).normalize() + jitter).normalize();
                    crate::projectile::fire(&mut commands, b, Some(deck_e), from, dir * 180.0, 6.0, Some(ge), false);
                    sfx.play(crate::audio::Sfx::Carbine, deck_gt.transform_point(from), 1.0);
                }
            }
        }
    }
    // Once things have calmed down, the injured are patched up and back on their feet.
    if law.station <= 0.0 && (time.elapsed_secs() % 60.0) < dt {
        for (mut hp, mut tf) in &mut civilians {
            if !hp.alive() {
                hp.hp = hp.max;
                tf.rotation = Quat::IDENTITY;
                tf.translation.y = 0.0;
            }
        }
    }
}

#[derive(Component)]
struct WantedBanner;

fn spawn_banner(mut commands: Commands) {
    commands.spawn((
        WantedBanner,
        Text::new(""),
        TextFont { font_size: 18.0, ..default() },
        TextColor(Color::srgb(1.0, 0.25, 0.15)),
        Node { position_type: PositionType::Absolute, top: px(70), left: percent(40), ..default() },
    ));
}

fn wanted_banner(law: Res<Law>, mut text: Single<&mut Text, With<WantedBanner>>) {
    let mut s = String::new();
    if law.station > 0.0 {
        s += &format!("STATION SECURITY ALERT  {:.0}s\n", law.station);
    }
    if law.space > 0.0 {
        s += &format!("PATROLS HOSTILE  {:.0}s", law.space);
    }
    if text.0 != s {
        text.0 = s;
    }
}

/// What hurt you last: shown on the death screen.
#[derive(Resource)]
pub struct LastHarm(pub String);

impl Default for LastHarm {
    fn default() -> Self {
        Self("YOUR LUCK RAN OUT".into())
    }
}

/// Works out what's hurting you from this frame's hits.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn classify_harm(
    queue: Res<DamageQueue>,
    attacks: Res<Attacks>,
    mut harm: ResMut<LastHarm>,
    player: Single<(Entity, &ChildOf, &Transform, &Health), With<Player>>,
    is_ship: Query<(), With<Ship>>,
    parents: Query<&ChildOf>,
    globes: Query<(), With<Globe>>,
    traffic: Query<(), With<Traffic>>,
    guards: Query<(), With<Guard>>,
    dinos: Query<(&crate::trex::Dino, &Transform, &ChildOf), Without<Player>>,
    snakes: Query<&crate::snake::Snake>,
    globals: Query<&GlobalTransform>,
    mut hit_from: ResMut<HitFrom>,
) {
    let (pe, deck, ptf, hp) = *player;
    if !hp.alive() || !queue.0.iter().any(|(v, _)| *v == pe) {
        return;
    }
    let aboard = vessel_of(deck.parent(), &is_ship, &parents);
    let by = attacks.0.iter().rev().find(|(v, _, _)| *v == pe || Some(*v) == aboard).map(|(_, a, _)| *a);
    // Where it came from, for the on-screen hit markers.
    let source = by.and_then(|a| globals.get(a).ok().map(|g| g.translation())).or_else(|| {
        // Bites: the nearest razorback or serpent.
        let me = ptf.translation.xz();
        let dgt = globals.get(deck.parent()).ok()?;
        let dino = dinos
            .iter()
            .filter(|(_, _, p)| p.parent() == deck.parent())
            .min_by(|a, b| a.1.translation.xz().distance(me).total_cmp(&b.1.translation.xz().distance(me)))
            .map(|(_, t, _)| t.translation);
        let snake = snakes.iter().filter(|s| s.deck == deck.parent()).map(|s| Vec3::new(s.head.x, 1.0, s.head.y)).min_by(|a, b| a.xz().distance(me).total_cmp(&b.xz().distance(me)));
        let near = [dino, snake].into_iter().flatten().min_by(|a, b| a.xz().distance(me).total_cmp(&b.xz().distance(me)))?;
        Some(dgt.transform_point(near))
    });
    if let Some(src) = source {
        // Refresh a marker already pointing that way, else add one.
        match hit_from.0.iter_mut().find(|(p, _)| p.distance(src) < 3.0) {
            Some(m) => *m = (src, 1.5),
            None => {
                hit_from.0.push((src, 1.5));
                if hit_from.0.len() > 4 {
                    hit_from.0.remove(0);
                }
            }
        }
    }
    let text = match by {
        Some(a) if globes.contains(a) => "SLICED IN HALF BY THE GREEN SPHERE",
        Some(a) if traffic.contains(a) => "SHOT DOWN BY A PATROL CUTTER",
        Some(a) if guards.contains(a) => "GUNNED DOWN BY STATION SECURITY",
        Some(a) if a == pe || is_ship.contains(a) => "CAUGHT IN YOUR OWN BLAST",
        Some(_) => "KILLED",
        None => {
            // Bites don't come with a shooter: look for what's close enough to bite.
            let me = ptf.translation.xz();
            let razor = dinos.iter().any(|(d, tf, p)| p.parent() == deck.parent() && d.state != crate::trex::DinoState::Dead && tf.translation.xz().distance(me) < 14.0);
            let serpent = snakes.iter().any(|s| s.deck == deck.parent() && s.state != crate::snake::SnakeState::Dead && s.head.distance(me) < 12.0);
            if razor {
                "EATEN BY A RAZORBACK"
            } else if serpent {
                "SWALLOWED BY A SERPENT"
            } else {
                return;
            }
        }
    };
    if harm.0 != text {
        harm.0 = text.into();
    }
}

fn death_screen(
    status: Res<crate::moon::MoonStatus>,
    harm: Res<LastHarm>,
    mut title: Single<&mut TextColor, (With<crate::hud::DeathTitle>, Without<crate::hud::DeathCause>)>,
    mut cause: Single<(&mut Text, &mut TextColor), With<crate::hud::DeathCause>>,
) {
    let t = status.player_dead_t;
    let a = ((t - 0.6) / 0.8).clamp(0.0, 1.0);
    title.0 = Color::srgba(0.85, 0.12, 0.08, a);
    let (ref mut text, ref mut color) = *cause;
    color.0 = Color::srgba(0.95, 0.9, 0.85, ((t - 1.2) / 0.8).clamp(0.0, 1.0));
    if text.0 != harm.0 {
        text.0 = harm.0.clone();
    }
}

/// Recent hits on you: (where it came from, seconds left on screen).
#[derive(Resource, Default)]
pub struct HitFrom(pub Vec<(Vec3, f32)>);

#[derive(Component)]
struct HitMarker(usize);

/// Red markers around the middle of the screen, pointing at what hit you.
fn hit_markers(
    mut commands: Commands,
    time: Res<Time>,
    mut hits: ResMut<HitFrom>,
    camera: Single<&GlobalTransform, With<crate::player::PlayerCamera>>,
    mut markers: Query<(&HitMarker, &mut Visibility, &mut UiTransform, &mut BackgroundColor)>,
) {
    if markers.is_empty() {
        commands
            .spawn(Node { position_type: PositionType::Absolute, width: percent(100), height: percent(100), justify_content: JustifyContent::Center, align_items: AlignItems::Center, ..default() })
            .with_children(|p| {
                for k in 0..4 {
                    p.spawn((
                        HitMarker(k),
                        Node { position_type: PositionType::Absolute, width: px(70), height: px(9), border_radius: BorderRadius::all(px(4)), ..default() },
                        BackgroundColor(Color::srgba(1.0, 0.1, 0.05, 0.0)),
                        UiTransform::default(),
                        Visibility::Hidden,
                    ));
                }
            });
        return;
    }
    let dt = time.delta_secs();
    for h in &mut hits.0 {
        h.1 -= dt;
    }
    hits.0.retain(|h| h.1 > 0.0);
    let inv = camera.rotation().inverse();
    for (m, mut vis, mut tf, mut bg) in &mut markers {
        let Some(&(src, left)) = hits.0.get(m.0) else {
            vis.set_if_neq(Visibility::Hidden);
            continue;
        };
        // Bearing in the view: 0 = straight ahead, positive = to the right.
        let local = inv * (src - camera.translation());
        let angle = local.x.atan2(-local.z);
        let r = 150.0;
        tf.translation = Val2::px(angle.sin() * r, -angle.cos() * r);
        tf.rotation = Rot2::radians(angle);
        bg.0 = Color::srgba(1.0, 0.1, 0.05, (left / 1.5).min(1.0) * 0.85);
        vis.set_if_neq(Visibility::Inherited);
    }
}

/// The last ship you were aboard: where you wake up after dying.
#[derive(Resource, Default)]
pub struct LastShip(pub Option<Entity>);

fn note_last_ship(
    mut last: ResMut<LastShip>,
    player: Single<(&ChildOf, &Health), With<Player>>,
    ships: Query<(), Or<(With<Ship>, With<Traffic>)>>,
    wrecks: Query<(), With<crate::universe::Wreck>>,
) {
    let (deck, hp) = *player;
    if hp.alive() && ships.contains(deck.parent()) && !wrecks.contains(deck.parent()) {
        last.0 = Some(deck.parent());
    }
}

/// After the death screen: you're back aboard your last ship, which is whole
/// again (whatever happened to it), standing on its deck.
#[allow(clippy::type_complexity)]
fn respawn_aboard(
    mut commands: Commands,
    mut was_dead: Local<bool>,
    last: Res<LastShip>,
    freighter: Single<Entity, With<PlayerShip>>,
    mut player: Single<(Entity, &mut Transform, &mut Player, &Health, &ChildOf)>,
    mut ships: Query<(&Deck, &mut Visibility, Option<&mut Health>, Option<&mut Ship>, Option<&mut Traffic>), Without<Player>>,
    moon_decks: Query<(), With<crate::moon::MoonDeck>>,
) {
    let (pe, ref mut tf, ref mut p, hp, parent) = *player;
    let dead = !hp.alive();
    let woke = *was_dead && !dead;
    *was_dead = dead;
    if !woke || moon_decks.contains(parent.parent()) {
        return;
    }
    let target = last.0.filter(|e| ships.contains(*e)).unwrap_or(*freighter);
    let Ok((deck, mut vis, h, ship, traffic)) = ships.get_mut(target) else { return };
    *vis = Visibility::Inherited;
    if let Some(mut h) = h {
        h.hp = h.max;
    }
    if let Some(mut s) = ship {
        s.vel = Vec3::ZERO;
        s.ang_vel = Vec3::ZERO;
    }
    // Traffic ships come back right here; your own ship's restore also moves
    // it clear of the sphere (universe::restore_sliced).
    if let Some(mut t) = traffic {
        t.revive();
        commands.entity(target).remove::<crate::universe::Sliced>();
    }
    // Somewhere to stand: the middle of the biggest room.
    let spot = deck.floors.iter().max_by(|a, b| a.size().length_squared().total_cmp(&b.size().length_squared())).map(|r| r.center()).unwrap_or(Vec2::ZERO);
    tf.translation = Vec3::new(spot.x, 0.0, spot.y);
    p.mode = crate::player::Mode::Walking;
    p.hop = 0.0;
    p.vy = 0.0;
    commands.entity(pe).insert(ChildOf(target));
}
