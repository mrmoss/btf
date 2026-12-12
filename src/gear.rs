//! Personal kit: a laser pistol, a handheld scanner and a flashlight.
//!
//! 1 = hands, 2 = laser, 3 = scanner, L = flashlight. On foot, left mouse
//! fires the laser (hitscan against the deck you're on) or, held, scans the
//! [`Scannable`] under the crosshair.

use bevy::{light::NotShadowCaster, prelude::*};

use crate::{
    player::{Controls, Mode, Player, PlayerCamera, PlayerSet},
    ship::Deck,
};

pub struct GearPlugin;

impl Plugin for GearPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Gear {
            // Test loadout: everything unlocked.
            credits: 100_000,
            has_carbine: true,
            has_relic: true,
            medkits: 20,
            glyphs: 10,
            vest: true,
            trauma: true,
            bright_lamp: true,
            jump_jets: true,
            ..default()
        })
            .add_systems(PostStartup, spawn_gear.after(crate::player::spawn_player))
            .add_systems(Update, (attach_props, first_person_rig, gear_keys, pickup, use_gear, show_gear, fade_fx, gear_ui).chain().after(PlayerSet))
            .add_systems(Update, (their_props, show_their_gear).chain().after(PlayerSet));
    }
}

/// Something the scanner can identify.
#[derive(Component, Clone)]
pub struct Scannable {
    pub title: String,
    pub body: String,
    /// Bounding sphere radius, metres (before entity scale).
    pub radius: f32,
}

impl Scannable {
    pub fn new(title: &str, body: &str, radius: f32) -> Self {
        Self { title: title.into(), body: body.into(), radius }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Item {
    #[default]
    Hands,
    Pistol,
    Scanner,
    /// Heavy carbine, found aboard the colony ship.
    Carbine,
    /// Alien relic, found aboard the derelict.
    Relic,
}

#[derive(Resource, Default)]
pub struct Gear {
    pub item: Item,
    /// Seconds left of standing ready (gun up, facing the aim) after firing.
    pub ready: f32,
    pub flashlight: bool,
    /// Picked up the carbine / relic yet?
    pub has_carbine: bool,
    pub has_relic: bool,
    pub medkits: u32,
    pub glyphs: u32,
    /// Label of a pickup within reach.
    pub near_loot: Option<&'static str>,
    pub cooldown: f32,
    pub scan_target: Option<Entity>,
    /// The scanner's beam this frame (world: from, to), for the network.
    pub scan_beam: Option<(Vec3, Vec3)>,
    pub scan_progress: f32,
    /// Title, body, seconds left on screen.
    pub result: Option<(String, String, f32)>,
    /// Money, and upgrades bought in the bazaar.
    pub credits: u32,
    pub vest: bool,
    pub trauma: bool,
    pub bright_lamp: bool,
    pub jump_jets: bool,
}

#[derive(Component)]
struct Viewmodel(Item);
#[derive(Component)]
struct HandProp(Item);
#[derive(Component)]
struct Muzzle {
    third_person: bool,
    item: Item,
}
#[derive(Component)]
struct Flashlight;
#[derive(Component)]
struct Fx {
    life: f32,
    max: f32,
    fade_light: bool,
}
#[derive(Component)]
struct GearText;
#[derive(Component)]
struct ScanPanel;
#[derive(Component)]
struct ScanText;

#[derive(Resource)]
pub struct FxAssets {
    beam: Handle<Mesh>,
    pub(crate) scan_mat: Handle<StandardMaterial>,
}

const RANGE: f32 = 40.0;
const SCAN_RANGE: f32 = 15.0;

/// Materials for held items.
#[derive(Resource, Clone)]
pub struct GearAssets {
    dark: Handle<StandardMaterial>,
    grey: Handle<StandardMaterial>,
    relic_bone: Handle<StandardMaterial>,
    relic_core: Handle<StandardMaterial>,
    screen: Handle<StandardMaterial>,
    /// Imported weapon models (converted from the open_models OBJs).
    pistol: Handle<Scene>,
    carbine: Handle<Scene>,
}

/// Which way round the imported guns sit (their barrels along -Z).

/// Builds a held item with its barrel along -Z under `parent`; returns its root.
fn build_item(commands: &mut Commands, meshes: &mut Assets<Mesh>, ga: &GearAssets, parent: Entity, item: Item, t: Transform, third: bool) -> Entity {
    let (dark, grey, relic_bone, relic_core, screen) = (&ga.dark, &ga.grey, &ga.relic_bone, &ga.relic_core, &ga.screen);
        let root = commands.spawn((t, Visibility::Hidden, ChildOf(parent))).id();
    if third {
        commands.entity(root).insert(HandProp(item));
    } else {
        commands.entity(root).insert(Viewmodel(item));
    }
    let mut part = |commands: &mut Commands, mesh: Mesh, mat: &Handle<StandardMaterial>, t: Transform| {
        commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(mat.clone()), t, NotShadowCaster, ChildOf(root)));
    };
    let barrel_end;
    let mut model: Option<(Handle<Scene>, Transform)> = None;
    let along = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
    match item {
        Item::Pistol => {
            // Imported sidearm model, laid over where the grip sits.
            model = Some((ga.pistol.clone(), crate::guns::PISTOL.model_transform()));
            barrel_end = crate::guns::PISTOL.muzzle_item();
        }
        Item::Carbine => {
            // Imported PBR rifle.
            model = Some((ga.carbine.clone(), crate::guns::ES_RIFLE.model_transform()));
            barrel_end = crate::guns::ES_RIFLE.muzzle_item();
        }
        Item::Relic => {
            // Organic, ribbed, a glowing core near the business end.
            part(commands, Capsule3d::new(0.035, 0.28).into(), relic_bone, Transform::from_xyz(0.0, 0.0, -0.1).with_rotation(along));
            for k in 0..5 {
                part(commands, Torus::new(0.032, 0.05).into(), relic_bone, Transform::from_xyz(0.0, 0.0, -0.22 + k as f32 * 0.07).with_rotation(along));
            }
            part(commands, Sphere::new(0.03).into(), relic_core, Transform::from_xyz(0.0, 0.0, -0.27));
            part(commands, Cuboid::new(0.03, 0.09, 0.04).into(), relic_bone, Transform::from_xyz(0.0, -0.06, 0.0).with_rotation(Quat::from_rotation_x(-0.3)));
            barrel_end = Vec3::new(0.0, 0.0, -0.33);
        }
        _ => {
            part(commands, Cuboid::new(0.09, 0.05, 0.15).into(), grey, Transform::from_xyz(0.0, 0.0, -0.05));
            part(commands, Cuboid::new(0.07, 0.005, 0.08).into(), screen, Transform::from_xyz(0.0, 0.027, -0.03));
            part(commands, Cylinder::new(0.02, 0.05).into(), dark, Transform::from_xyz(0.0, 0.0, -0.14).with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)));
            part(commands, Cuboid::new(0.035, 0.09, 0.04).into(), dark, Transform::from_xyz(0.0, -0.06, 0.0));
            barrel_end = Vec3::new(0.0, 0.0, -0.17);
        }
    }
    if let Some((scene, t)) = model {
        commands.spawn((SceneRoot(scene), t, ChildOf(root)));
    }
    commands.spawn((Muzzle { third_person: third, item }, Transform::from_translation(barrel_end), Visibility::default(), ChildOf(root)));
    root
}

/// (Re)attaches in-hand props to the player's right hand whenever the body
/// has been rebuilt.
fn attach_props(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    ga: Option<Res<GearAssets>>,
    props: Query<(), (With<HandProp>, Without<TheirProp>)>,
    body: Query<(Entity, &ChildOf), With<crate::player::Body>>,
    children: Query<&Children>,
    names: Query<&Name>,
) {
    let Some(ga) = ga else { return };
    if !props.is_empty() {
        return;
    }
    let Ok((body, owner)) = body.single() else { return };
    // Held in your body's frame (the arms are solved to it), once the model has loaded.
    if crate::rig::right_hand(body, &children, &names).is_none() {
        return;
    }
    for item in [Item::Pistol, Item::Scanner, Item::Carbine, Item::Relic] {
        let root = build_item(&mut commands, &mut meshes, &ga, body, item, Transform::default(), true);
        commands.entity(root).insert(crate::rig::HeldItem { owner: owner.parent(), player: true, grip: grip_point(item), fore: fore_point(item), butt: butt_point(item), view: false, relaxed: false });
    }
}

/// Another player's gun or scanner (whose: their avatar).
#[derive(Component)]
pub struct TheirProp;

/// Another player's lamp.
#[derive(Component)]
struct TheirLamp;

/// Their props are in their hand (once their body has loaded).
#[derive(Component)]
struct Kitted(Entity);

/// Other players get their kit in hand, as you have yours: every item, the
/// one they hold shown; and a lamp on the shoulder.
fn their_props(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    ga: Option<Res<GearAssets>>,
    avatars: Query<(Entity, &Children, Option<&Kitted>), With<crate::player::Mimic>>,
    children: Query<&Children>,
    names: Query<&Name>,
) {
    let Some(ga) = ga else { return };
    for (root, kids, kitted) in &avatars {
        // (A body rebuilt: kit it again.)
        if kitted.is_some_and(|k| kids.contains(&k.0)) {
            continue;
        }
        let Some(body) = kids.iter().find(|b| crate::rig::right_hand(*b, &children, &names).is_some()) else { continue };
        for item in [Item::Pistol, Item::Scanner, Item::Carbine, Item::Relic] {
            let r = build_item(&mut commands, &mut meshes, &ga, body, item, Transform::default(), true);
            commands.entity(r).insert((TheirProp, crate::rig::HeldItem { owner: root, player: true, grip: grip_point(item), fore: fore_point(item), butt: butt_point(item), view: false, relaxed: false }));
        }
        if kitted.is_none() {
            commands.spawn((
                TheirLamp,
                SpotLight { intensity: 0.0, range: 30.0, outer_angle: 0.45, inner_angle: 0.25, shadows_enabled: false, ..default() },
                Transform::from_xyz(0.15, 1.4, -0.1).with_rotation(Quat::from_rotation_x(-0.12)),
                ChildOf(root),
            ));
        }
        commands.entity(root).insert(Kitted(body));
    }
}

/// What other players hold shows, as they hold it; their lamps shine.
fn show_their_gear(
    avatars: Query<&crate::player::Mimic>,
    mut props: Query<(&HandProp, &crate::rig::HeldItem, &mut Visibility), With<TheirProp>>,
    mut lamps: Query<(&ChildOf, &mut SpotLight), With<TheirLamp>>,
) {
    for (p, held, mut vis) in &mut props {
        let show = avatars.get(held.owner).is_ok_and(|m| !m.piloting && !m.dead && m.item == p.0);
        vis.set_if_neq(if show { Visibility::Inherited } else { Visibility::Hidden });
    }
    for (c, mut l) in &mut lamps {
        let on = avatars.get(c.parent()).is_ok_and(|m| m.flashlight);
        let want = if on { 2_500_000.0 } else { 0.0 };
        if l.intensity != want {
            l.intensity = want;
        }
    }
}

/// First person: a copy of your body on the camera (only its arms show),
/// rebuilt when you change body type; the held items go in its right hand.
fn first_person_rig(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    ga: Option<Res<GearAssets>>,
    body: Res<crate::player::BodyType>,
    look: Option<Res<crate::player::PlayerLook>>,
    seed: Res<crate::alien::UniverseSeed>,
    camera: Single<Entity, With<PlayerCamera>>,
    rigs: Query<Entity, With<crate::rig::FirstPersonRig>>,
    views: Query<(), With<Viewmodel>>,
    children: Query<&Children>,
    names: Query<&Name>,
) {
    let Some(ga) = ga else { return };
    let Some(look) = look else { return };
    if body.is_changed() || look.is_changed() || rigs.is_empty() {
        for r in &rigs {
            commands.entity(r).despawn();
        }
        let sex = if *body == crate::player::BodyType::Male { crate::rig::Sex::Male } else { crate::rig::Sex::Female };
        commands.spawn((
            crate::rig::FirstPersonRig,
            crate::rig::Outfit { sex, kit: crate::rig::Kit::Player, hair: Vec::new(), hide: Vec::new(), helmeted: false, hair_color: Color::BLACK, morph: Some(look.morph(seed.0)) },
            // Eyes at the camera; nudged right and down so the gun sits low-right.
            Transform::from_xyz(0.0, -1.6, 0.12),
            Visibility::Hidden,
            ChildOf(*camera),
        ));
        return;
    }
    if !views.is_empty() {
        return;
    }
    let Some(rig) = rigs.iter().next() else { return };
    if crate::rig::right_hand(rig, &children, &names).is_none() {
        return;
    }
    for item in [Item::Pistol, Item::Scanner, Item::Carbine, Item::Relic] {
        let root = build_item(&mut commands, &mut meshes, &ga, rig, item, Transform::default(), false);
        commands.entity(root).insert(crate::rig::HeldItem { owner: *camera, player: false, grip: grip_point(item), fore: fore_point(item), butt: butt_point(item), view: true, relaxed: false });
    }
}

/// Where the right hand closes on each item (item space): the pistol grip.
pub fn grip_point(item: Item) -> Vec3 {
    match item {
        Item::Pistol | Item::Carbine => Vec3::ZERO,
        Item::Relic => Vec3::new(0.0, -0.06, 0.0),
        _ => Vec3::new(0.0, -0.04, 0.0),
    }
}

/// Where the supporting left hand goes on two-handed weapons: the foregrip.
pub fn fore_point(item: Item) -> Option<Vec3> {
    match item {
        Item::Carbine => crate::guns::ES_RIFLE.fore_item(),
        Item::Relic => Some(Vec3::new(0.0, -0.03, -0.17)),
        _ => None,
    }
}

/// Where a long gun's stock sits against the shoulder (item space).
pub fn butt_point(item: Item) -> Option<Vec3> {
    match item {
        Item::Carbine => crate::guns::ES_RIFLE.butt_item(),
        Item::Relic => Some(Vec3::new(0.0, 0.03, 0.12)),
        _ => None,
    }
}

pub fn spawn_gear(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    player: Single<Entity, With<Player>>,
    assets: Res<AssetServer>,
) {
    let dark = materials.add(StandardMaterial { base_color: Color::srgb(0.08, 0.08, 0.09), metallic: 0.7, perceptual_roughness: 0.35, ..default() });
    let grey = materials.add(StandardMaterial { base_color: Color::srgb(0.32, 0.32, 0.34), metallic: 0.6, perceptual_roughness: 0.4, ..default() });
    let relic_bone = materials.add(StandardMaterial { base_color: Color::srgb(0.6, 0.58, 0.5), perceptual_roughness: 0.3, ..default() });
    let relic_core = materials.add(StandardMaterial { base_color: Color::BLACK, emissive: LinearRgba::rgb(0.3, 2.5, 2.0), ..default() });
    let screen = materials.add(StandardMaterial { base_color: Color::BLACK, emissive: LinearRgba::rgb(0.15, 0.9, 0.35), ..default() });
    let pistol = assets.load(GltfAssetLabel::Scene(0).from_asset(crate::guns::PISTOL.path));
    let carbine = assets.load(GltfAssetLabel::Scene(0).from_asset(crate::guns::ES_RIFLE.path));
    let ga = GearAssets { dark, grey, relic_bone, relic_core, screen, pistol, carbine };
    let unlit = |materials: &mut Assets<StandardMaterial>, c: LinearRgba| {
        materials.add(StandardMaterial { base_color: Color::from(c), unlit: true, alpha_mode: AlphaMode::Add, ..default() })
    };
    commands.insert_resource(FxAssets { beam: meshes.add(Cylinder::new(1.0, 1.0)), scan_mat: unlit(&mut materials, LinearRgba::rgb(0.4, 2.5, 1.0)) });

    commands.insert_resource(ga);
    commands.spawn((
        Flashlight,
        SpotLight {
            color: Color::srgb(1.0, 0.95, 0.85),
            intensity: 0.0,
            range: 70.0,
            radius: 0.02,
            shadows_enabled: true,
            outer_angle: 0.55,
            inner_angle: 0.3,
            ..default()
        },
        // Worn on the helmet, out in front of the face: follows your aim.
        Transform::from_xyz(0.12, crate::player::EYE_STANDING + 0.12, -0.45),
        ChildOf(*player),
    ));

    // UI: gear strip and scan readout.
    commands
        .spawn(Node {
            position_type: PositionType::Absolute,
            bottom: px(24),
            width: percent(100),
            justify_content: JustifyContent::Center,
            ..default()
        })
        .with_child((GearText, Text::new(""), TextFont { font_size: 13.0, ..default() }, TextColor(Color::srgba(1.0, 0.68, 0.22, 0.8))));
    commands
        .spawn((
            ScanPanel,
            Node {
                position_type: PositionType::Absolute,
                top: percent(38),
                left: percent(56),
                max_width: px(380),
                padding: UiRect::all(px(10)),
                border: UiRect::left(px(3)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.0, 0.04, 0.02, 0.7)),
            BorderColor::all(Color::srgb(0.4, 1.0, 0.6)),
            Visibility::Hidden,
        ))
        .with_child((ScanText, Text::new(""), TextFont { font_size: 14.0, ..default() }, TextColor(Color::srgb(0.55, 1.0, 0.7))));
}

/// Picks up loot within reach (F), and uses medkits (Q).
#[allow(clippy::too_many_arguments)]
fn pickup(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    controls: Res<Controls>,
    mut gear: ResMut<Gear>,
    mut sfx: ResMut<crate::audio::SfxQueue>,
    mut player: Single<(&Player, &GlobalTransform, &mut crate::combat::Health)>,
    loot: Query<(Entity, &crate::loot::Loot, &GlobalTransform)>,
) {
    let (p, pgt, ref mut hp) = *player;
    gear.near_loot = None;
    if p.mode != Mode::Walking || controls.scripted {
        return;
    }
    let me = pgt.translation() + pgt.up() * 1.0;
    let near = loot.iter().filter(|(_, _, gt)| gt.translation().distance(me) < 1.9).min_by(|a, b| a.2.translation().distance(me).total_cmp(&b.2.translation().distance(me)));
    if let Some((e, l, gt)) = near {
        gear.near_loot = Some(l.label);
        if keys.just_pressed(KeyCode::KeyF) && controls.near_chair.is_none() && controls.near_hatch.is_none() {
            match l.kind {
                crate::loot::LootKind::Carbine => {
                    gear.has_carbine = true;
                    gear.item = Item::Carbine;
                }
                crate::loot::LootKind::Relic => {
                    gear.has_relic = true;
                    gear.item = Item::Relic;
                }
                crate::loot::LootKind::Medkit => gear.medkits += 1,
                crate::loot::LootKind::Glyph => gear.glyphs += 1,
            }
            sfx.play(crate::audio::Sfx::Pickup, gt.translation(), 0.8);
            commands.entity(e).despawn();
        }
    }
    if keys.just_pressed(KeyCode::KeyQ) && gear.medkits > 0 && hp.hp < hp.max {
        gear.medkits -= 1;
        hp.hp = (hp.hp + 60.0).min(hp.max);
        sfx.play(crate::audio::Sfx::Pickup, me, 0.6);
    }
}

fn gear_keys(keys: Res<ButtonInput<KeyCode>>, controls: Res<Controls>, shop: Res<crate::bazaar::ShopUi>, mut gear: ResMut<Gear>, mut debug_item: Local<bool>, piloting: Option<Single<&crate::player::Player>>) {
    // (Debug: BTF_ITEM=2 starts you holding the pistol, 4 the carbine.)
    if !*debug_item {
        *debug_item = true;
        match std::env::var("BTF_ITEM").as_deref() {
            Ok("2") => gear.item = Item::Pistol,
            Ok("3") => gear.item = Item::Scanner,
            Ok("4") => gear.item = Item::Carbine,
            _ => {}
        }
    }
    if controls.scripted || shop.open.is_some() {
        return;
    }
    for (k, item) in [
        (KeyCode::Digit1, Item::Hands),
        (KeyCode::Digit2, Item::Pistol),
        (KeyCode::Digit3, Item::Scanner),
        (KeyCode::Digit4, Item::Carbine),
        (KeyCode::Digit5, Item::Relic),
    ] {
        let owned = match item {
            Item::Carbine => gear.has_carbine,
            Item::Relic => gear.has_relic,
            _ => true,
        };
        if keys.just_pressed(k) && owned {
            gear.item = item;
            gear.scan_progress = 0.0;
        }
    }
    // (At a helm, L is the ship's lights, not your lamp.)
    if keys.just_pressed(KeyCode::KeyL) && !piloting.is_some_and(|p| p.mode == crate::player::Mode::Piloting) {
        gear.flashlight = !gear.flashlight;
    }
}

/// Marches a ray through a deck's collision; returns hit distance and normal (deck-local).
fn march(deck: &Deck, origin: Vec3, dir: Vec3, max: f32) -> Option<(f32, Vec3)> {
    let step = 0.04;
    let mut prev = origin;
    let mut t = 0.0;
    while t < max {
        t += step;
        let p = origin + dir * t;
        if deck.solid_at(p) {
            let normal = surface_normal(deck, prev, p);
            return Some((t - step * 0.5, normal));
        }
        prev = p;
    }
    None
}

fn surface_normal(deck: &Deck, free: Vec3, hit: Vec3) -> Vec3 {
    if hit.y < 0.0 {
        return Vec3::Y;
    }
    if let Some(c) = deck.ceiling_at(hit.xz()) {
        if hit.y > c {
            return Vec3::NEG_Y;
        }
    }
    for (r, top) in deck.boxes.iter().zip(&deck.tops) {
        if hit.y < *top && r.contains(hit.xz()) {
            if free.y >= *top {
                return Vec3::Y;
            }
            if free.x < r.min.x {
                return Vec3::NEG_X;
            }
            if free.x > r.max.x {
                return Vec3::X;
            }
            if free.z < r.min.y {
                return Vec3::NEG_Z;
            }
            return Vec3::Z;
        }
    }
    for (c, _) in &deck.circles {
        let d = hit.xz() - *c;
        if d.length() < 3.0 {
            let n = d.normalize_or(Vec2::X);
            return Vec3::new(n.x, 0.0, n.y);
        }
    }
    // Off the floor plan: treat as a wall facing back at us.
    (free - hit).normalize_or(Vec3::Y)
}

#[allow(clippy::too_many_arguments)]
fn use_gear(
    mut commands: Commands,
    time: Res<Time>,
    mouse: Res<ButtonInput<MouseButton>>,
    controls: Res<Controls>,
    fx: Res<FxAssets>,
    mut gear: ResMut<Gear>,
    player: Single<(Entity, &Player, &ChildOf)>,
    camera: Single<&GlobalTransform, With<PlayerCamera>>,
    decks: Query<(&Deck, &GlobalTransform)>,
    scannables: Query<(Entity, &Scannable, &GlobalTransform)>,
    muzzles: Query<(&Muzzle, &GlobalTransform)>,
    bullets: Option<Res<crate::projectile::BulletAssets>>,
    mut sfx: ResMut<crate::audio::SfxQueue>,
) {
    let dt = time.delta_secs();
    gear.scan_beam = None;
    gear.cooldown = (gear.cooldown - dt).max(0.0);
    gear.ready = (gear.ready - dt).max(0.0);
    // (Debug: BTF_READY holds the gun up.)
    if (mouse.pressed(MouseButton::Right) || std::env::var_os("BTF_READY").is_some()) && gear.item != Item::Hands {
        gear.ready = 2.5;
    }
    if let Some(r) = &mut gear.result {
        r.2 -= dt;
        if r.2 <= 0.0 {
            gear.result = None;
        }
    }
    let (player_e, player, parent) = *player;
    // (Swimming, the gun's put away: no shooting, no scanning.)
    if player.mode != Mode::Walking || !controls.grabbed || controls.scripted || gear.item == Item::Hands || player.swim > 0.5 {
        gear.scan_progress = 0.0;
        return;
    }
    let Ok((deck, deck_gt)) = decks.get(parent.parent()) else { return };
    let deck_e = parent.parent();
    let to_deck = deck_gt.affine().inverse();
    // (In the outfitter the camera looks at you: shots leave the muzzle
    // straight ahead of your body instead.)
    let (origin, dir) = if controls.customize {
        let d = deck_gt.rotation() * (Quat::from_rotation_y(player.body_yaw) * Vec3::NEG_Z);
        let m = muzzles.iter().find(|(m, _)| m.third_person && m.item == gear.item).map(|(_, g)| g.translation()).unwrap_or(camera.translation());
        (m + d * 0.05, d)
    } else {
        (camera.translation(), camera.forward().as_vec3())
    };
    let lo = to_deck.transform_point3(origin);
    let ld = to_deck.transform_vector3(dir).normalize();
    let env = march(deck, lo, ld, RANGE);
    let env_t = env.map(|(t, _)| t).unwrap_or(RANGE);

    // Nearest scannable sphere along the ray that isn't behind a wall.
    let mut best: Option<(Entity, f32)> = None;
    for (e, s, gt) in &scannables {
        let c = gt.translation();
        let r = s.radius * gt.scale().max_element();
        let oc = origin - c;
        let b = oc.dot(dir);
        let disc = b * b - (oc.length_squared() - r * r);
        if disc < 0.0 {
            continue;
        }
        let t = (-b - disc.sqrt()).max(0.0);
        if t < env_t + r && best.is_none_or(|(_, bt)| t < bt) {
            best = Some((e, t));
        }
    }

    match gear.item {
        Item::Pistol | Item::Carbine | Item::Relic => {
            let auto = gear.item == Item::Carbine;
            let relic = gear.item == Item::Relic;
            let trigger = if auto { mouse.pressed(MouseButton::Left) } else { mouse.just_pressed(MouseButton::Left) };
            if !trigger || gear.cooldown > 0.0 {
                return;
            }
            gear.cooldown = if auto { 0.11 } else if relic { 0.6 } else { 0.18 };
            gear.ready = 2.5;
            let Some(bullets) = bullets else { return };
            let muzzle = muzzles
                .iter()
                .find(|(m, _)| m.third_person == controls.external && m.item == gear.item)
                .map(|(_, g)| g.translation())
                .unwrap_or(origin + dir * 0.3);
            // Aim from the muzzle at whatever the crosshair is on.
            let aim = origin + dir * env_t.min(RANGE);
            let shot_dir = to_deck.transform_vector3((aim - muzzle).normalize_or(dir)).normalize();
            let spread = if auto { 0.012 } else { 0.004 };
            let t = time.elapsed_secs();
            let jitter = Vec3::new((t * 91.7).sin(), (t * 57.3).cos(), (t * 33.1).sin()) * spread;
            let (speed, dmg) = if auto { (260.0, 1.6) } else if relic { (140.0, 6.0) } else { (200.0, 1.0) };
            crate::projectile::fire(&mut commands, &bullets, Some(deck_e), to_deck.transform_point3(muzzle), (shot_dir + jitter).normalize() * speed, dmg, Some(player_e), relic);
            sfx.play(if auto { crate::audio::Sfx::Carbine } else if relic { crate::audio::Sfx::Cannon } else { crate::audio::Sfx::Pistol }, muzzle, if relic { 0.5 } else { 1.0 });
        }
        Item::Scanner => {
            let target = best.filter(|(_, t)| *t < SCAN_RANGE).map(|(e, _)| e);
            if !mouse.pressed(MouseButton::Left) {
                gear.scan_progress = 0.0;
                gear.scan_target = target;
                return;
            }
            if target != gear.scan_target {
                gear.scan_target = target;
                gear.scan_progress = 0.0;
            }
            let Some(target) = target else { return };
            let Ok((_, s, gt)) = scannables.get(target) else { return };
            let muzzle = muzzles
                .iter()
                .find(|(m, _)| m.third_person == controls.external && m.item == Item::Scanner)
                .map(|(_, g)| g.translation())
                .unwrap_or(origin + dir * 0.3);
            gear.scan_progress += dt / 1.2;
            let flicker = 0.006 + 0.004 * (time.elapsed_secs() * 40.0).sin().abs();
            spawn_beam(&mut commands, &fx, &fx.scan_mat, muzzle, gt.translation(), flicker, 0.03);
            gear.scan_beam = Some((muzzle, gt.translation()));
            if gear.scan_progress >= 1.0 {
                gear.result = Some((s.title.clone(), s.body.clone(), 9.0));
                gear.scan_progress = 0.0;
                sfx.play(crate::audio::Sfx::Beep, muzzle, 0.6);
            }
        }
        Item::Hands => {}
    }
}

pub fn spawn_beam(commands: &mut Commands, fx: &FxAssets, mat: &Handle<StandardMaterial>, from: Vec3, to: Vec3, radius: f32, life: f32) {
    let d = to - from;
    let len = d.length();
    if len < 0.05 {
        return;
    }
    commands.spawn((
        Mesh3d(fx.beam.clone()),
        MeshMaterial3d(mat.clone()),
        Transform::from_translation(from + d * 0.5)
            .with_rotation(Quat::from_rotation_arc(Vec3::Y, d / len))
            .with_scale(Vec3::new(radius, len, radius)),
        NotShadowCaster,
        Fx { life, max: life, fade_light: false },
    ));
}

fn fade_fx(mut commands: Commands, time: Res<Time>, mut q: Query<(Entity, &mut Fx, Option<&mut PointLight>)>) {
    for (e, mut fx, light) in &mut q {
        fx.life -= time.delta_secs();
        if fx.life <= 0.0 {
            commands.entity(e).despawn();
            continue;
        }
        if fx.fade_light {
            if let Some(mut l) = light {
                l.intensity = 6_000.0 * fx.life / fx.max;
            }
        }
    }
}

#[allow(clippy::type_complexity)]
fn show_gear(
    gear: Res<Gear>,
    controls: Res<Controls>,
    player: Single<&Player>,
    mut views: Query<(&Viewmodel, &mut Visibility), (Without<HandProp>, Without<crate::rig::FirstPersonRig>)>,
    mut props: Query<(&HandProp, &mut Visibility), (Without<Viewmodel>, Without<crate::rig::FirstPersonRig>, Without<TheirProp>)>,
    mut fp_rig: Query<&mut Visibility, (With<crate::rig::FirstPersonRig>, Without<Viewmodel>, Without<HandProp>)>,
    mut light: Single<(&mut SpotLight, &mut Transform), (With<Flashlight>, Without<Viewmodel>, Without<HandProp>)>,
    player_gt: Single<&GlobalTransform, With<Player>>,
    sockets: Query<&GlobalTransform, With<crate::rig::LampSocket>>,
    lenses: Query<&MeshMaterial3d<StandardMaterial>, With<crate::rig::LampLens>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let (ref mut light, ref mut ltf) = *light;
    // The beam comes out of the lamp on your left shoulder, aimed where you look.
    ltf.translation = match sockets.iter().next() {
        Some(s) => player_gt.affine().inverse().transform_point3(s.translation()),
        None => Vec3::new(0.15, crate::player::EYE_STANDING * (1.0 - 0.38 * player.crouch) - 0.2, -0.1),
    };
    // The lamp is on your body: it points where the body faces (a touch down),
    // not where the mouse looks. In first person, the body is the view.
    ltf.rotation = if controls.external {
        Quat::from_rotation_y(player.body_yaw - player.yaw) * Quat::from_rotation_x(-0.12)
    } else {
        Quat::from_rotation_x(player.pitch)
    };
    // The lens glows when it's on.
    for m in &lenses {
        if let Some(mat) = materials.get_mut(&m.0) {
            let on = if gear.flashlight { 12.0 } else { 0.0 };
            if mat.emissive.red != on {
                mat.emissive = LinearRgba::rgb(on, on * 0.95, on * 0.8);
            }
        }
    }
    let walking = player.mode == Mode::Walking && player.swim < 0.5;
    // Your arms in first person, when you're holding something.
    for mut vis in &mut fp_rig {
        let show = walking && !controls.external && gear.item != Item::Hands;
        vis.set_if_neq(if show { Visibility::Inherited } else { Visibility::Hidden });
    }
    for (v, mut vis) in &mut views {
        let show = walking && !controls.external && v.0 == gear.item;
        vis.set_if_neq(if show { Visibility::Inherited } else { Visibility::Hidden });
    }
    for (p, mut vis) in &mut props {
        let show = walking && controls.external && p.0 == gear.item;
        vis.set_if_neq(if show { Visibility::Inherited } else { Visibility::Hidden });
    }
    light.intensity = match (gear.flashlight, gear.bright_lamp) {
        (false, _) => 0.0,
        (true, false) => 2_500_000.0,
        (true, true) => 6_000_000.0,
    };
}

fn gear_ui(
    gear: Res<Gear>,
    player: Single<&Player>,
    mut text: Single<&mut Text, (With<GearText>, Without<ScanText>)>,
    mut panel: Single<&mut Visibility, With<ScanPanel>>,
    mut scan_text: Single<&mut Text, (With<ScanText>, Without<GearText>)>,
) {
    let mark = |i: Item, label: &str| if gear.item == i { format!("[{label}]") } else { format!(" {label} ") };
    text.0 = if player.mode == Mode::Walking {
        format!(
            "1{}  2{}  3{}  {}    L  LIGHT {}",
            mark(Item::Hands, "HANDS"),
            mark(Item::Pistol, "PISTOL"),
            mark(Item::Scanner, "SCANNER"),
            format!(
                "{}{}{}",
                if gear.has_carbine { format!("4{}  ", mark(Item::Carbine, "CARBINE")) } else { String::new() },
                if gear.has_relic { format!("5{}  ", mark(Item::Relic, "RELIC")) } else { String::new() },
                if gear.medkits > 0 || gear.glyphs > 0 { format!("Q MEDKIT x{}  GLYPHS {}", gear.medkits, gear.glyphs) } else { String::new() }
            ),
            if gear.flashlight { "ON" } else { "OFF" }
        )
    } else {
        String::new()
    };
    let (show, body) = if let Some((title, body, _)) = &gear.result {
        (true, format!("SCAN COMPLETE\n{title}\n\n{body}"))
    } else if gear.item == Item::Scanner && gear.scan_progress > 0.0 {
        let n = (gear.scan_progress * 20.0) as usize;
        (true, format!("SCANNING\n[{}{}]", "#".repeat(n), ".".repeat(20 - n.min(20))))
    } else if gear.item == Item::Scanner && player.mode == Mode::Walking {
        (gear.scan_target.is_some(), "TARGET ACQUIRED - HOLD LMB".to_string())
    } else {
        (false, String::new())
    };
    panel.set_if_neq(if show { Visibility::Inherited } else { Visibility::Hidden });
    if scan_text.0 != body {
        scan_text.0 = body;
    }
}
