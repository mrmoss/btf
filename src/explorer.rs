//! Ship explorer: a debug mode for looking at and walking the fleet. Only
//! in builds with the `explorer` feature, and only when started with
//! `--explore`:
//!
//!     cargo run --release --features explorer -- --explore
//!
//! Every fleet ship and station is lined up in one review: a row per race,
//! a column per class, bows level, so you can compare them on one screen.
//!
//! - F1: overview (fly the camera over the lineup) / walk (back aboard).
//! - ESC: the settings menu (from the overview too); with the blueprint up,
//!   ESC puts it away first. The mouse is free in the overview and over the
//!   blueprint, and taken back when you're walking again.
//! - F2: blueprint of the selected ship (overview) or the one you're on:
//!   every deck, rooms named, you marked. Click anywhere on a deck to walk
//!   there.
//! - In the overview: arrows (or [ ]) pick a ship, PgUp/PgDn a race,
//!   Home the whole lineup; drag to orbit, wheel to zoom; Enter boards.
//! - Walking: F3 / F4 board the previous / next ship; F5 takes you to its
//!   helm seat (F to sit and fly; left mouse and B fire its weapons).

use bevy::{
    asset::RenderAssetUsages,
    input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
    transform::TransformSystems,
    ui::RelativeCursorPosition,
    window::{CursorGrabMode, CursorOptions},
};

use crate::{
    docking::DockingPort,
    fleet::{
        arms::{doctrine, Arms},
        kit::Race,
        plan::{FleetLevel, FleetRooms, FleetShip},
        plan_floors, rasterize, Class, FleetEntry,
    },
    player::{Controls, Mode, Player, PlayerCamera},
    ship::Deck,
};

pub struct ExplorerPlugin;

impl Plugin for ExplorerPlugin {
    fn build(&self, app: &mut App) {
        if !crate::net::explore_requested() {
            // (The test script works in a plain game too.)
            if std::env::var_os("BTF_EXPLORE_SCRIPT").is_some() {
                app.add_systems(Update, script.before(crate::player::PlayerSet));
            }
            return;
        }
        // (No target drones round your ship any more when the turrets are
        // set loose: BTF_DRONES=1 still brings them, for testing.)
        app.init_resource::<Ex>()
            .add_systems(Startup, (lineup.after(crate::fleet::spawn_fleet), setup_ui))
            .add_systems(Update, (script.before(crate::player::PlayerSet), input, share, labels, panel, blueprint, markers, click).chain())
            .add_systems(PostUpdate, camera.before(TransformSystems::Propagate))
            .add_systems(PostUpdate, pin_camera.after(crate::origin::recentre));
    }
}

/// Where the lineup is reviewed: well clear of the station and its traffic.
const LINEUP: Vec3 = Vec3::new(0.0, 2600.0, 3500.0);

const RACES: [Race; 7] = [Race::Human, Race::Tessari, Race::Vorr, Race::Ixil, Race::Oruun, Race::Ancient, Race::Silent];
const CLASSES: [Class; 8] = [Class::Fighter, Class::Bomber, Class::Runabout, Class::Small, Class::Cargo, Class::Warship, Class::Big, Class::Station];

fn race_name(r: Race) -> &'static str {
    match r {
        Race::Human => "CONCORD",
        Race::Tessari => "TESSARI",
        Race::Vorr => "VORR",
        Race::Ixil => "IXIL",
        Race::Oruun => "ORUUN",
        Race::Ancient => "ANCIENTS",
        Race::Silent => "SILENT",
    }
}

fn race_color(r: Race) -> Color {
    match r {
        Race::Human => Color::srgb(0.6, 0.8, 1.0),
        Race::Tessari => Color::srgb(1.0, 0.88, 0.6),
        Race::Vorr => Color::srgb(1.0, 0.45, 0.25),
        Race::Ixil => Color::srgb(0.5, 1.0, 0.55),
        Race::Oruun => Color::srgb(1.0, 0.78, 0.45),
        Race::Ancient => Color::srgb(0.45, 0.85, 0.8),
        Race::Silent => Color::srgb(0.3, 1.0, 0.4),
    }
}

#[derive(Resource)]
struct Ex {
    overview: bool,
    blueprint: bool,
    /// Ships in review order: (root, race, class).
    list: Vec<(Entity, Race, Class)>,
    sel: usize,
    /// Orbit camera: target, yaw, pitch, distance, and where it's easing to.
    target: Vec3,
    yaw: f32,
    pitch: f32,
    dist: f32,
    want: (Vec3, f32),
    whole: (Vec3, f32),
    /// The ship the blueprint shows, and its deck images (level entities,
    /// x offsets, image corner, px per metre, display scale).
    bp_ship: Option<Entity>,
    bp_floors: Vec<BpFloor>,
}

impl Default for Ex {
    fn default() -> Self {
        Self { overview: true, blueprint: false, list: Vec::new(), sel: 0, target: LINEUP, yaw: 0.0, pitch: 1.0, dist: 1500.0, want: (LINEUP, 1500.0), whole: (LINEUP, 1500.0), bp_ship: None, bp_floors: Vec::new() }
    }
}

struct BpFloor {
    node: Entity,
    levels: Vec<(Entity, f32)>,
    corner: Vec2,
    ppm: f32,
    scale: f32,
    size: Vec2,
    marker: Entity,
}

/// Lines every fleet ship up: a row per race, a column per class.
fn lineup(mut ex: ResMut<Ex>, mut ships: Query<(Entity, &FleetShip, &FleetEntry, &mut Transform)>) {
    let all: Vec<(Entity, Race, Class, Vec3, Vec3)> = ships.iter().map(|(e, s, f, _)| (e, f.race, f.class, s.bounds.0, s.bounds.1)).collect();
    // Column widths (widest ship in each class, side by side when a race
    // has several of a class) and row depths (longest ship in each race).
    let cell = |r: Race, c: Class| all.iter().filter(move |a| a.1 == r && a.2 == c);
    let col_w: Vec<f32> = CLASSES.iter().map(|c| RACES.iter().map(|r| cell(*r, *c).map(|a| a.4.x - a.3.x + 20.0).sum::<f32>()).fold(0.0, f32::max)).collect();
    let row_d: Vec<f32> = RACES.iter().map(|r| all.iter().filter(|a| a.1 == *r).map(|a| a.4.z - a.3.z).fold(0.0, f32::max) + 120.0).collect();
    let total_w: f32 = col_w.iter().sum::<f32>() + 40.0 * CLASSES.len() as f32;
    let total_d: f32 = row_d.iter().sum();
    let origin = LINEUP - Vec3::new(total_w * 0.5, 0.0, total_d * 0.5);
    let mut z = 0.0;
    let mut list = Vec::new();
    for (ri, r) in RACES.iter().enumerate() {
        let mut x = 0.0;
        for (ci, c) in CLASSES.iter().enumerate() {
            let mut cx = x;
            for a in cell(*r, *c) {
                let w = a.4.x - a.3.x;
                // Bows on the row line, the ship centred in its slot.
                let at = origin + Vec3::new(cx + w * 0.5 + 10.0 - (a.3.x + a.4.x) * 0.5, 0.0, z - a.3.z);
                if let Ok((_, _, _, mut tf)) = ships.get_mut(a.0) {
                    *tf = Transform::from_translation(at);
                }
                list.push((a.0, *r, *c));
                cx += w + 20.0;
            }
            x += col_w[ci] + 40.0;
        }
        z += row_d[ri];
    }
    ex.list = list;
    let size = total_w.max(total_d);
    ex.whole = (LINEUP + Vec3::Y * 20.0, size * 0.62);
    ex.want = ex.whole;
    ex.target = ex.whole.0;
    ex.dist = ex.whole.1;
    info!("explorer: {} ships lined up at {LINEUP} ({total_w:.0} x {total_d:.0} m)", ex.list.len());
}

#[derive(Component)]
struct Label(Entity);
#[derive(Component)]
struct RowLabel(usize);
#[derive(Component)]
struct PanelText;
#[derive(Component)]
struct PanelNode;
#[derive(Component)]
struct Blueprint;
#[derive(Component)]
struct BpTitle;
#[derive(Component)]
struct BpRow;

fn setup_ui(mut commands: Commands) {
    let font = |s: f32| TextFont { font_size: s, ..default() };
    commands
        .spawn((
            PanelNode,
            Node {
                position_type: PositionType::Absolute,
                top: px(215),
                left: px(14),
                padding: UiRect::axes(px(12), px(8)),
                border: UiRect::left(px(2)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.0, 0.02, 0.05, 0.7)),
            BorderColor::all(Color::srgb(0.5, 0.8, 1.0)),
            GlobalZIndex(5),
            Pickable::IGNORE,
        ))
        .with_child((PanelText, Text::new(""), font(12.0), TextColor(Color::srgb(0.75, 0.85, 0.95))));
    for i in 0..RACES.len() {
        commands.spawn((RowLabel(i), Text::new(race_name(RACES[i])), font(16.0), TextColor(race_color(RACES[i])), Node { position_type: PositionType::Absolute, ..default() }, Visibility::Hidden, Pickable::IGNORE));
    }
    // The blueprint sheet.
    commands
        .spawn((
            Blueprint,
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                padding: UiRect::all(px(20)),
                row_gap: px(10),
                ..default()
            },
            BackgroundColor(Color::srgba(0.02, 0.06, 0.14, 0.92)),
            Visibility::Hidden,
            GlobalZIndex(50),
        ))
        .with_children(|p| {
            p.spawn((BpTitle, Text::new(""), font(15.0), TextColor(Color::srgb(0.8, 0.9, 1.0)), TextLayout::new_with_justify(Justify::Center)));
            p.spawn((BpRow, Node { flex_direction: FlexDirection::Row, column_gap: px(18), align_items: AlignItems::FlexStart, ..default() }));
        });
}

/// The ship the player is aboard (walking or at a helm), if a fleet ship.
fn aboard(player_parent: Entity, parents: &Query<&ChildOf>, fleet: &Query<(), With<FleetShip>>) -> Option<Entity> {
    let mut e = player_parent;
    for _ in 0..4 {
        if fleet.contains(e) {
            return Some(e);
        }
        e = parents.get(e).ok()?.parent();
    }
    None
}

/// Eases the camera to the selected ship. (Camera positions are kept in
/// universe space: the floating origin moves the world under the camera.)
fn frame(ex: &mut Ex, ships: &Query<(&FleetShip, &GlobalTransform)>, origin: Vec3) {
    if let Some((e, ..)) = ex.list.get(ex.sel) {
        if let Ok((s, gt)) = ships.get(*e) {
            let size = (s.bounds.1 - s.bounds.0).max_element();
            ex.want = (gt.transform_point((s.bounds.0 + s.bounds.1) * 0.5) + origin, (size * 1.3).max(28.0));
        }
    }
}

/// Puts you aboard a ship: at a point on one of its decks, or inside its
/// first docking collar.
fn board(commands: &mut Commands, player: (Entity, &mut Transform, &mut Player), level: Entity, deck: &Deck, at: Option<Vec2>) {
    let (pe, tf, p) = player;
    p.mode = Mode::Walking;
    if let Some(a) = at {
        tf.translation = Vec3::new(a.x, 0.0, a.y);
        p.yaw = 0.0;
    } else if let Some(a) = deck.airlocks.first() {
        tf.translation = a.center - a.outward * 3.5;
        tf.translation.y = 0.0;
        p.yaw = (a.outward.x).atan2(a.outward.z);
    } else if let Some(f) = deck.floors.first() {
        tf.translation = Vec3::new(f.center().x, 0.0, f.center().y);
    }
    tf.rotation = Quat::IDENTITY;
    p.pitch = 0.0;
    commands.entity(pe).insert(ChildOf(level));
}

/// The deck to board a ship at: the one with a collar, else the first.
/// Fleet decks (never the player's own transform).
type Decks<'w, 's> = Query<'w, 's, (&'static Deck, &'static Transform), (With<FleetLevel>, Without<Player>)>;

/// Where to board a ship: on its bridge, just behind the helm (facing
/// forward), else in its collar.
fn go_aboard(commands: &mut Commands, player: (Entity, &mut Transform, &mut Player), ship: Entity, kids: &Query<&Children>, decks: &Decks) -> bool {
    // (Testing: BTF_BOARD_AT=deck,x,z,yaw boards onto that deck, counted
    // from the lowest, at that spot.)
    if let Some(n) = std::env::var("BTF_BOARD_AT").ok().map(|v| v.split(',').filter_map(|x| x.parse::<f32>().ok()).collect::<Vec<_>>()).filter(|n| n.len() == 4) {
        let mut levels: Vec<(Entity, &Deck, f32)> = kids.get(ship).ok().into_iter().flat_map(|k| k.iter()).filter_map(|k| decks.get(k).ok().map(|(d, t)| (k, d, t.translation.y))).collect();
        levels.sort_by(|a, b| a.2.total_cmp(&b.2));
        levels.dedup_by(|a, b| (a.2 - b.2).abs() < 0.5);
        if let Some((le, deck, _)) = levels.get(n[0] as usize) {
            let (le, deck) = (*le, *deck);
            board(commands, (player.0, &mut *player.1, &mut *player.2), le, deck, Some(Vec2::new(n[1], n[2])));
            player.2.yaw = n[3];
            return true;
        }
    }
    let helm = kids.get(ship).ok().and_then(|k| k.iter().find_map(|l| decks.get(l).ok().filter(|(d, _)| !d.chairs.is_empty()).map(|(d, _)| (l, d))));
    if let Some((le, deck)) = helm {
        let c = deck.chairs[0];
        board(commands, player, le, deck, Some(Vec2::new(c.x, c.z + 0.9)));
        return true;
    }
    if let Some((le, deck)) = entry_deck(ship, kids, decks) {
        board(commands, player, le, deck, None);
        return true;
    }
    false
}

fn entry_deck<'a>(ship: Entity, kids: &Query<&Children>, decks: &'a Decks) -> Option<(Entity, &'a Deck)> {
    let levels: Vec<(Entity, &Deck)> = kids.get(ship).ok()?.iter().filter_map(|k| decks.get(k).ok().map(|(d, _)| (k, d))).collect();
    levels.iter().find(|(_, d)| !d.airlocks.is_empty()).or(levels.first()).copied()
}

#[allow(clippy::too_many_arguments)]
fn set_overview(on: bool, ex: &mut Ex, controls: &mut Controls, cursor: &mut CursorOptions) {
    ex.overview = on;
    controls.scripted = on;
    if on {
        controls.grabbed = false;
        cursor.visible = true;
        cursor.grab_mode = CursorGrabMode::None;
    }
}

#[allow(clippy::too_many_arguments)]
fn input(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    mut ex: ResMut<Ex>,
    mut controls: ResMut<Controls>,
    mut cursor: Single<&mut CursorOptions>,
    mut player: Single<(Entity, &mut Transform, &mut Player, &ChildOf)>,
    parents: Query<&ChildOf>,
    fleet: Query<(), With<FleetShip>>,
    ships: Query<(&FleetShip, &GlobalTransform)>,
    kids: Query<&Children>,
    decks: Decks,
    origin: Res<crate::origin::Origin>,
    mut started: Local<bool>,
) {
    if !*started {
        *started = true;
        // (Joining someone's test mode: you start beside them, in your own
        // eyes, not in the overview.)
        set_overview(std::env::var_os("BTF_NET_EXPLORE").is_none(), &mut ex, &mut controls, &mut cursor);
    }
    // (ESC put the blueprint away.)
    if controls.close_blueprint {
        controls.close_blueprint = false;
        ex.blueprint = false;
        ex.bp_ship = None;
    }
    // F1 and F2 put the outfitter away.
    if keys.just_pressed(KeyCode::F1) || keys.just_pressed(KeyCode::F2) {
        controls.customize = false;
    }
    if keys.just_pressed(KeyCode::F1) {
        let on = !ex.overview;
        set_overview(on, &mut ex, &mut controls, &mut cursor);
        if on {
            // Look at the ship you were on.
            if let Some(s) = aboard(player.3.parent(), &parents, &fleet) {
                if let Some(i) = ex.list.iter().position(|(e, ..)| *e == s) {
                    ex.sel = i;
                    frame(&mut ex, &ships, origin.0);
                }
            }
        } else if aboard(player.3.parent(), &parents, &fleet).is_none() {
            // Nowhere to walk yet: go aboard the selection.
            if let Some((e, ..)) = ex.list.get(ex.sel).copied() {
                let (pe, ref mut tf, ref mut p, _) = *player;
                go_aboard(&mut commands, (pe, tf, p), e, &kids, &decks);
            }
        }
    }
    if keys.just_pressed(KeyCode::F2) {
        ex.blueprint = !ex.blueprint;
        ex.bp_ship = None;
    }
    let n = ex.list.len().max(1);
    if ex.overview {
        let mut moved = false;
        if keys.just_pressed(KeyCode::ArrowRight) || keys.just_pressed(KeyCode::BracketRight) {
            ex.sel = (ex.sel + 1) % n;
            moved = true;
        }
        if keys.just_pressed(KeyCode::ArrowLeft) || keys.just_pressed(KeyCode::BracketLeft) {
            ex.sel = (ex.sel + n - 1) % n;
            moved = true;
        }
        let race_step = |ex: &mut Ex, d: i32| {
            let r = ex.list.get(ex.sel).map(|x| x.1).unwrap_or(Race::Human);
            let ri = RACES.iter().position(|x| *x == r).unwrap_or(0) as i32;
            let want = RACES[((ri + d).rem_euclid(RACES.len() as i32)) as usize];
            if let Some(i) = ex.list.iter().position(|x| x.1 == want) {
                ex.sel = i;
            }
        };
        if keys.just_pressed(KeyCode::ArrowDown) || keys.just_pressed(KeyCode::PageDown) {
            race_step(&mut ex, 1);
            moved = true;
        }
        if keys.just_pressed(KeyCode::ArrowUp) || keys.just_pressed(KeyCode::PageUp) {
            race_step(&mut ex, -1);
            moved = true;
        }
        if moved {
            frame(&mut ex, &ships, origin.0);
            ex.bp_ship = None;
        }
        if keys.just_pressed(KeyCode::Home) {
            ex.want = ex.whole;
        }
        if keys.just_pressed(KeyCode::Enter) {
            if let Some((e, ..)) = ex.list.get(ex.sel).copied() {
                let (pe, ref mut tf, ref mut p, _) = *player;
                if go_aboard(&mut commands, (pe, tf, p), e, &kids, &decks) {
                    set_overview(false, &mut ex, &mut controls, &mut cursor);
                    ex.blueprint = false;
                }
            }
        }
    } else if keys.just_pressed(KeyCode::F5) {
        let ship = aboard(player.3.parent(), &parents, &fleet).or(ex.list.get(ex.sel).map(|x| x.0));
        let helm = ship.and_then(|s| kids.get(s).ok()).and_then(|k| k.iter().find_map(|l| decks.get(l).ok().filter(|(d, _)| !d.chairs.is_empty()).map(|(d, _)| (l, d))));
        if let Some((le, deck)) = helm {
            let c = deck.chairs[0];
            let (pe, ref mut tf, ref mut p, _) = *player;
            board(&mut commands, (pe, tf, p), le, deck, Some(Vec2::new(c.x, c.z + 0.9)));
        }
    } else if keys.just_pressed(KeyCode::F3) || keys.just_pressed(KeyCode::F4) {
        let cur = aboard(player.3.parent(), &parents, &fleet).and_then(|s| ex.list.iter().position(|(e, ..)| *e == s)).unwrap_or(ex.sel);
        ex.sel = if keys.just_pressed(KeyCode::F4) { (cur + 1) % n } else { (cur + n - 1) % n };
        if let Some((e, ..)) = ex.list.get(ex.sel).copied() {
            let (pe, ref mut tf, ref mut p, _) = *player;
            if go_aboard(&mut commands, (pe, tf, p), e, &kids, &decks) {
                ex.bp_ship = None;
            }
        }
    }
}

/// Tell the rest of the game what's up (the mouse is freed for both).
fn share(ex: Res<Ex>, mut controls: ResMut<Controls>) {
    if controls.overview != ex.overview {
        controls.overview = ex.overview;
    }
    if controls.blueprint != ex.blueprint {
        controls.blueprint = ex.blueprint;
    }
}

/// The overview camera: eases toward what's selected; drag to orbit,
/// wheel to zoom.
fn camera(
    time: Res<Time>,
    mut ex: ResMut<Ex>,
    mouse: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    scroll: Res<AccumulatedMouseScroll>,
    mut cam: Single<(&mut Transform, &ChildOf), With<PlayerCamera>>,
    globals: Query<&GlobalTransform, Without<PlayerCamera>>,
    origin: Res<crate::origin::Origin>,
    menu: Res<crate::settings::Menu>,
) {
    if !ex.overview {
        return;
    }
    let dt = time.delta_secs();
    // (Not while the settings menu is up: the mouse is working that.)
    let free = !ex.blueprint && !menu.open;
    if (mouse.pressed(MouseButton::Left) || mouse.pressed(MouseButton::Right)) && free {
        ex.yaw -= motion.delta.x * 0.005;
        ex.pitch = (ex.pitch + motion.delta.y * 0.005).clamp(-1.4, 1.4);
    }
    if scroll.delta.y != 0.0 && free {
        ex.want.1 = (ex.want.1 * (1.0 - scroll.delta.y.clamp(-3.0, 3.0) * 0.12)).clamp(8.0, 20_000.0);
    }
    let k = (dt * 4.0).min(1.0);
    ex.target = ex.target.lerp(ex.want.0, k);
    ex.dist += (ex.want.1 - ex.dist) * k;
    let (ref mut ctf, parent) = *cam;
    let Ok(pgt) = globals.get(parent.parent()) else { return };
    let want = view(&ex, origin.0);
    **ctf = Transform::from_matrix(pgt.affine().inverse() * want.to_matrix());
}

/// The overview camera in render space.
fn view(ex: &Ex, origin: Vec3) -> Transform {
    let dir = Quat::from_rotation_y(ex.yaw) * Quat::from_rotation_x(-ex.pitch) * Vec3::NEG_Z;
    let target = ex.target - origin;
    let eye = target - dir * ex.dist;
    Transform::from_translation(eye).looking_at(target, Vec3::Y)
}

/// The camera hangs off you, and you're aboard a ship that drifts and
/// turns: placed through last frame's pose of your ship, the camera, a
/// kilometre or more out, swung with every small turn of it (the far view
/// shook). So once everything has moved, it's pinned where it belongs.
fn pin_camera(ex: Res<Ex>, origin: Res<crate::origin::Origin>, mut cam: Query<&mut GlobalTransform, With<PlayerCamera>>) {
    if !ex.overview {
        return;
    }
    for mut g in &mut cam {
        *g = GlobalTransform::from(view(&ex, origin.0));
    }
}

/// Names over the ships, and over each race's row.
#[allow(clippy::type_complexity)]
fn labels(
    mut commands: Commands,
    ex: Res<Ex>,
    camera: Single<(&Camera, &GlobalTransform), With<PlayerCamera>>,
    window: Single<&Window>,
    ships: Query<(&FleetShip, &GlobalTransform)>,
    mut existing: Query<(&Label, &mut Node, &mut Visibility, &mut TextColor, &mut TextFont), Without<RowLabel>>,
    mut rows: Query<(&RowLabel, &mut Node, &mut Visibility), Without<Label>>,
    mut spawned: Local<bool>,
) {
    if !*spawned && !ex.list.is_empty() {
        *spawned = true;
        for (e, ..) in &ex.list {
            let name = ships.get(*e).map(|(s, _)| s.name).unwrap_or("");
            commands.spawn((Label(*e), Text::new(name), TextFont { font_size: 11.0, ..default() }, TextColor(Color::WHITE), Node { position_type: PositionType::Absolute, ..default() }, Visibility::Hidden, Pickable::IGNORE));
        }
        return;
    }
    let (cam, cgt) = *camera;
    let show = ex.overview && !ex.blueprint;
    // (Drawn smaller than the window when the render scale is down: its
    // viewport points scale up to the window's.)
    let k = cam.logical_viewport_size().map_or(1.0, |v| window.width() / v.x.max(1.0));
    let sel = ex.list.get(ex.sel).map(|x| x.0);
    for (l, mut node, mut vis, mut col, mut font) in &mut existing {
        let Ok((s, gt)) = ships.get(l.0) else { continue };
        let top = gt.transform_point(Vec3::new((s.bounds.0.x + s.bounds.1.x) * 0.5, s.bounds.1.y + 2.0, (s.bounds.0.z + s.bounds.1.z) * 0.5));
        let race = ex.list.iter().find(|x| x.0 == l.0).map(|x| x.1).unwrap_or(Race::Human);
        let on = sel == Some(l.0);
        match cam.world_to_viewport(cgt, top).map(|p| p * k) {
            Ok(p) if show && (cgt.translation() - top).dot(cgt.forward().as_vec3()) < 0.0 => {
                *vis = Visibility::Inherited;
                node.left = px(p.x - 30.0);
                node.top = px(p.y - 16.0);
                col.0 = if on { Color::WHITE } else { race_color(race).with_alpha(0.8) };
                font.font_size = if on { 15.0 } else { 10.0 };
            }
            _ => *vis = Visibility::Hidden,
        }
    }
    for (r, mut node, mut vis) in &mut rows {
        // At the start of the row, just ahead of the bows.
        let first = ex.list.iter().find(|x| x.1 == RACES[r.0]).and_then(|x| ships.get(x.0).ok());
        let Some((s, gt)) = first else { continue };
        let at = gt.transform_point(Vec3::new(s.bounds.0.x - 60.0, 0.0, s.bounds.0.z));
        match cam.world_to_viewport(cgt, at).map(|p| p * k) {
            Ok(p) if show && (cgt.translation() - at).dot(cgt.forward().as_vec3()) < 0.0 => {
                *vis = Visibility::Inherited;
                node.left = px(p.x - 40.0);
                node.top = px(p.y);
            }
            _ => *vis = Visibility::Hidden,
        }
    }
}

/// The side panel: the roster, what's selected, and the keys.
#[allow(clippy::too_many_arguments)]
fn panel(
    ex: Res<Ex>,
    mut text: Single<&mut Text, With<PanelText>>,
    mut node: Single<&mut Visibility, With<PanelNode>>,
    ships: Query<(&FleetShip, Option<&Arms>, Option<&crate::combat::Health>)>,
    kids: Query<&Children>,
    levels: Query<(), With<FleetLevel>>,
    ports: Query<&DockingPort>,
    controls: Res<crate::player::Controls>,
) {
    // (Out of the way of the outfitter's panel.)
    **node = if ex.blueprint || controls.customize { Visibility::Hidden } else { Visibility::Inherited };
    let mut s = String::from("SHIP EXPLORER\n");
    if ex.overview {
        s += "arrows / [ ]  pick   PgUp/PgDn  race   Home  all\ndrag  orbit   wheel  zoom   ENTER  board\nF2  blueprint   F1  walk\n\n";
    } else {
        s += "F1  overview   F2  blueprint   F3/F4  prev/next ship\nF5  to the helm seat (then F to fly)\nat the helm: T turrets loose\n\n";
    }
    let cur = ex.list.get(ex.sel).map(|x| x.1);
    s += &RACES.iter().map(|r| if Some(*r) == cur { format!("[{}]", race_name(*r)) } else { race_name(*r).to_string() }).collect::<Vec<_>>().join(" ");
    s += "\n";
    for (i, (e, r, c)) in ex.list.iter().enumerate() {
        if Some(*r) != cur {
            continue;
        }
        let name = ships.get(*e).map(|x| x.0.name).unwrap_or("?");
        s += &format!("{} {:<22} {}\n", if i == ex.sel { ">" } else { " " }, name, c.label());
    }
    if let Some((e, r, c)) = ex.list.get(ex.sel) {
        if let Ok((fs, arms, hp)) = ships.get(*e) {
            let d = fs.bounds.1 - fs.bounds.0;
            let lv: Vec<Entity> = kids.get(*e).map(|k| k.iter().filter(|x| levels.contains(*x)).collect()).unwrap_or_default();
            let collars: usize = lv.iter().map(|l| kids.get(*l).map(|k| k.iter().filter(|x| ports.contains(*x)).count()).unwrap_or(0)).sum();
            let doc = doctrine(*r);
            s += &format!(
                "\n{}  ({} {})\n{:.0} m long, {:.0} wide, {:.0} high\n{} decks, {} docking collars\nweapons: {} / {} ({} mounts)\ndefence: {}   hull {:.0}\n",
                fs.name,
                race_name(*r),
                c.label(),
                d.z,
                d.x,
                d.y,
                lv.len(),
                collars,
                doc.primary,
                format!("{}{}", crate::fleet::arms::secondary_name(*r, arms.is_some_and(|a| a.laser)), if arms.is_some_and(|a| a.third.is_some()) { " / TWIN LASER" } else { "" }),
                arms.map(|a| a.mounts.len()).unwrap_or(0),
                doc.defence,
                hp.map(|h| h.max).unwrap_or(0.0),
            );
        }
    }
    text.0 = s;
}

/// Builds the blueprint sheet for the ship on show.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn blueprint(
    mut commands: Commands,
    mut ex: ResMut<Ex>,
    mut images: ResMut<Assets<Image>>,
    window: Single<&Window>,
    player: Single<&ChildOf, With<Player>>,
    parents: Query<&ChildOf>,
    fleet: Query<(), With<FleetShip>>,
    ships: Query<(&FleetShip, &Children, Option<&FleetEntry>)>,
    levels: Query<(&Deck, &Transform, Option<&FleetRooms>), With<FleetLevel>>,
    mut sheet: Single<&mut Visibility, With<Blueprint>>,
    mut title: Single<&mut Text, With<BpTitle>>,
    row: Single<Entity, With<BpRow>>,
) {
    if !ex.blueprint {
        **sheet = Visibility::Hidden;
        return;
    }
    **sheet = Visibility::Inherited;
    let want = if ex.overview { ex.list.get(ex.sel).map(|x| x.0) } else { aboard(player.parent(), &parents, &fleet).or(ex.list.get(ex.sel).map(|x| x.0)) };
    if want == ex.bp_ship {
        return;
    }
    ex.bp_ship = want;
    commands.entity(*row).despawn_related::<Children>();
    ex.bp_floors.clear();
    let Some(ship) = want else {
        title.0 = "Not aboard a fleet ship.".into();
        return;
    };
    let Ok((fs, kids, entry)) = ships.get(ship) else { return };
    let lv: Vec<(Entity, &Deck, &Transform, Option<&FleetRooms>)> = kids.iter().filter_map(|k| levels.get(k).ok().map(|(d, t, r)| (k, d, t, r))).collect();
    let floors = plan_floors(fs, lv.iter().map(|(_, d, t, _)| (*d, *t)));
    let d = fs.bounds.1 - fs.bounds.0;
    title.0 = format!(
        "{}   ({} {})   {:.0} x {:.0} x {:.0} m   {} floor{}\nred: docking collars   cyan: lifts & ladders   green: stairs   yellow: helm seats   white: walls\nclick a deck to walk there   F2 close",
        fs.name,
        entry.map(|e| race_name(e.race)).unwrap_or(""),
        entry.map(|e| e.class.label()).unwrap_or(""),
        d.z,
        d.x,
        d.y,
        floors.len(),
        if floors.len() == 1 { "" } else { "s" }
    );
    // Fit every floor side by side on the screen.
    let rasters: Vec<_> = floors.iter().map(|(_, decks)| rasterize(fs, decks, true)).collect();
    let total_w: f32 = rasters.iter().map(|r| r.0 as f32).sum::<f32>() + 18.0 * rasters.len() as f32;
    let max_h = rasters.iter().map(|r| r.1 as f32).fold(1.0, f32::max);
    let scale = ((window.width() - 60.0) / total_w).min((window.height() - 150.0) / max_h).min(8.0);
    for (fi, ((y, _), (w, h, img, corner, ppm))) in floors.iter().zip(rasters).enumerate() {
        let mut data = Vec::with_capacity(w * h * 4);
        for p in &img {
            data.extend_from_slice(&[p[0], p[1], p[2], 255]);
        }
        let image = images.add(Image::new(Extent3d { width: w as u32, height: h as u32, depth_or_array_layers: 1 }, TextureDimension::D2, data, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::RENDER_WORLD));
        let size = Vec2::new(w as f32, h as f32) * scale;
        let level_ents: Vec<(Entity, f32)> = lv.iter().filter(|(_, _, t, _)| (t.translation.y - y).abs() < 0.01).map(|(e, _, t, _)| (*e, t.translation.x)).collect();
        let mut marker = Entity::PLACEHOLDER;
        let col = commands
            .spawn(Node { flex_direction: FlexDirection::Column, align_items: AlignItems::Center, row_gap: px(4), ..default() })
            .with_children(|c| {
                c.spawn((Text::new(format!("DECK {}   (y {:+.1})", fi + 1, y)), TextFont { font_size: 12.0, ..default() }, TextColor(Color::srgb(0.7, 0.85, 1.0))));
                c.spawn((ImageNode::new(image), Node { width: px(size.x), height: px(size.y), ..default() }, RelativeCursorPosition::default(), Interaction::default()))
                    .with_children(|im| {
                        // Room names, where there's room to write them.
                        for (le, ox) in &level_ents {
                            let Some(rooms) = lv.iter().find(|x| x.0 == *le).and_then(|x| x.3) else { continue };
                            for (kind, r) in &rooms.0 {
                                let a = (Vec2::new(r.min.x + ox, r.min.y) - corner) * ppm * scale + Vec2::splat(4.0 * scale);
                                let b = (Vec2::new(r.max.x + ox, r.max.y) - corner) * ppm * scale + Vec2::splat(4.0 * scale);
                                let (rw, rh) = (b.x - a.x, b.y - a.y);
                                if rw < 26.0 || rh < 10.0 {
                                    continue;
                                }
                                let fsz = (rh * 0.35).clamp(7.0, 11.0);
                                im.spawn((
                                    Text::new(format!("{kind:?}")),
                                    TextFont { font_size: fsz, ..default() },
                                    TextColor(Color::srgba(0.85, 0.93, 1.0, 0.85)),
                                    Node { position_type: PositionType::Absolute, left: px(a.x + 2.0), top: px(a.y + rh * 0.5 - fsz * 0.6), max_width: px(rw - 2.0), ..default() },
                                    Pickable::IGNORE,
                                ));
                            }
                        }
                        // You are here.
                        marker = im
                            .spawn((
                                Node { position_type: PositionType::Absolute, width: px(12), height: px(12), border: UiRect::all(px(2)), border_radius: BorderRadius::all(px(6)), ..default() },
                                BorderColor::all(Color::srgb(1.0, 0.3, 0.9)),
                                BackgroundColor(Color::srgba(1.0, 0.3, 0.9, 0.5)),
                                Visibility::Hidden,
                                Pickable::IGNORE,
                            ))
                            .id();
                    });
            })
            .id();
        commands.entity(*row).add_child(col);
        ex.bp_floors.push(BpFloor { node: Entity::PLACEHOLDER, levels: level_ents, corner, ppm, scale, size, marker });
    }
}

/// Moves the you-are-here marker on the blueprint.
fn markers(ex: Res<Ex>, player: Single<(&Transform, &ChildOf), With<Player>>, mut nodes: Query<(&mut Node, &mut Visibility)>) {
    if !ex.blueprint {
        return;
    }
    let (tf, parent) = *player;
    for f in &ex.bp_floors {
        let Ok((mut n, mut v)) = nodes.get_mut(f.marker) else { continue };
        match f.levels.iter().find(|(e, _)| *e == parent.parent()) {
            Some((_, ox)) => {
                let p = (Vec2::new(tf.translation.x + ox, tf.translation.z) - f.corner) * f.ppm * f.scale + Vec2::splat(4.0 * f.scale);
                n.left = px(p.x - 6.0);
                n.top = px(p.y - 6.0);
                *v = Visibility::Inherited;
            }
            None => *v = Visibility::Hidden,
        }
    }
    let _ = ex.bp_floors.first().map(|f| f.node);
}

/// A click on a deck of the blueprint walks you there.
#[allow(clippy::too_many_arguments)]
fn click(
    mut commands: Commands,
    mut ex: ResMut<Ex>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut controls: ResMut<Controls>,
    mut cursor: Single<&mut CursorOptions>,
    images: Query<(&RelativeCursorPosition, &ChildOf), With<ImageNode>>,
    columns: Query<&ChildOf>,
    mut player: Single<(Entity, &mut Transform, &mut Player)>,
    decks: Query<&Deck, With<FleetLevel>>,
    row: Single<&Children, With<BpRow>>,
    menu: Res<crate::settings::Menu>,
) {
    if !ex.blueprint || menu.open || !mouse.just_pressed(MouseButton::Left) {
        return;
    }
    for (rcp, col) in &images {
        let (Some(n), true) = (rcp.normalized, rcp.cursor_over) else { continue };
        let Some(fi) = row.iter().position(|c| c == col.parent()) else { continue };
        let _ = &columns;
        let Some(f) = ex.bp_floors.get(fi) else { continue };
        let pix = (n + Vec2::splat(0.5)) * f.size;
        let world = (pix - Vec2::splat(4.0 * f.scale)) / (f.ppm * f.scale) + f.corner;
        for (le, ox) in &f.levels {
            let Ok(deck) = decks.get(*le) else { continue };
            let local = Vec2::new(world.x - ox, world.y);
            if deck.floors.iter().any(|r| r.contains(local)) {
                let (pe, ref mut tf, ref mut p) = *player;
                board(&mut commands, (pe, tf, p), *le, deck, Some(local));
                ex.blueprint = false;
                set_overview(false, &mut ex, &mut controls, &mut cursor);
                return;
            }
        }
    }
}

/// Testing: BTF_EXPLORE_SCRIPT="3:F2,5:Right,..." presses keys at those
/// seconds (F1-F4, Left/Right/Up/Down, Enter, Home, B, F, W held 3 s, L, N, V,
/// Esc, I).
#[allow(clippy::too_many_arguments)]
fn script(time: Res<Time>, mut controls: ResMut<Controls>, mut menu: ResMut<crate::settings::Menu>, mut mouse: ResMut<ButtonInput<MouseButton>>, mut lmb: Local<f32>, mut keys: ResMut<ButtonInput<KeyCode>>, mut held: Local<Vec<(KeyCode, f32)>>, mut done: Local<usize>) {
    let Ok(v) = std::env::var("BTF_EXPLORE_SCRIPT") else { return };
    let t = time.elapsed_secs();
    if *lmb > 0.0 && t > *lmb {
        *lmb = 0.0;
        mouse.release(MouseButton::Left);
    }
    held.retain(|(k, until)| {
        if t > *until {
            keys.release(*k);
            false
        } else {
            true
        }
    });
    let steps: Vec<(f32, KeyCode)> = v
        .split(',')
        .filter_map(|s| {
            let (a, b) = s.split_once(':')?;
            let k = match b {
                "F1" => KeyCode::F1,
                "F2" => KeyCode::F2,
                "F3" => KeyCode::F3,
                "F4" => KeyCode::F4,
                "F5" => KeyCode::F5,
                "Left" => KeyCode::ArrowLeft,
                "Right" => KeyCode::ArrowRight,
                "Up" => KeyCode::ArrowUp,
                "Down" => KeyCode::ArrowDown,
                "Enter" => KeyCode::Enter,
                "Home" => KeyCode::Home,
                "B" => KeyCode::KeyB,
                "T" => KeyCode::KeyT,
                "Z" => KeyCode::KeyZ,
                "." => KeyCode::Period,
                "R" => KeyCode::KeyR,
                "F" => KeyCode::KeyF,
                // (W is held for three seconds: thrust.)
                "W" => KeyCode::KeyW,
                "L" => KeyCode::KeyL,
                "V" => KeyCode::KeyV,
                "N" => KeyCode::KeyN,
                "Esc" => KeyCode::Escape,
                "I" => KeyCode::KeyI,
                // (Pretend the mouse is captured, so weapons fire.)
                "Grab" => KeyCode::Pause,
                // (Hold the left mouse button for a second and a half.)
                "LMB" => KeyCode::ScrollLock,
                _ => return None,
            };
            Some((a.parse().ok()?, k))
        })
        .collect();
    while let Some((at, k)) = steps.get(*done).copied() {
        if t < at {
            break;
        }
        if k == KeyCode::Escape {
            menu.esc = true;
        } else if k == KeyCode::Pause {
            controls.grabbed = true;
        } else if k == KeyCode::KeyV {
            // (Scripted: the player's own key handling is off.)
            controls.external = !controls.external;
        } else if k == KeyCode::ScrollLock {
            *lmb = t + 1.5;
            mouse.press(MouseButton::Left);
        } else {
            keys.press(k);
            // (A click is held a few frames, so a slow test game still sees it.)
            held.push((k, t + if k == KeyCode::KeyW { 3.0 } else if k == KeyCode::ScrollLock { 0.15 } else { 0.05 }));
        }
        *done += 1;
    }
}
