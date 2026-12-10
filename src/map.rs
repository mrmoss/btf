//! Navigation aids for exploring and debugging: a north-up minimap (top-down
//! on the galactic X/Z plane, -Z is "north") showing every point of interest,
//! plus your global X/Y/Z position and sector.
//!
//! M cycles the map range. Markers beyond range pin to the rim so you can
//! always see which way things are.

use bevy::prelude::*;

use crate::player::{Controls, PlayerCamera};

pub struct MapPlugin;

impl Plugin for MapPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(MapRange(1))
            .add_systems(PostStartup, spawn_map)
            .add_systems(Update, (update_map, deck_plan).chain());
    }
}

/// A place worth showing on the map.
#[derive(Component, Clone)]
pub struct Poi {
    pub name: &'static str,
    pub color: Color,
    /// Drawn as a ring of this radius (metres) instead of a dot.
    pub area: Option<f32>,
}

impl Poi {
    pub fn new(name: &'static str, color: Color) -> Self {
        Self { name, color, area: None }
    }
}

/// Galaxy sectors are cubes this many metres on a side.
pub const SECTOR: f32 = 10_000.0;
const RANGES: [f32; 5] = [1_500.0, 6_000.0, 25_000.0, 80_000.0, 200_000.0];
const SIZE: f32 = 300.0;

#[derive(Resource)]
struct MapRange(usize);

#[derive(Component)]
struct Marker(Entity);
#[derive(Component)]
struct MarkerLabel(Entity);
#[derive(Component)]
struct AreaRing(Entity);
#[derive(Component)]
struct PlayerArrow;
#[derive(Component)]
struct CoordText;
#[derive(Component)]
struct RangeText;
#[derive(Component)]
struct MapFrame;

fn spawn_map(mut commands: Commands, pois: Query<(Entity, &Poi)>) {
    let amber = Color::srgb(1.0, 0.68, 0.22);
    let frame = commands
        .spawn((
            MapFrame,
            Node {
                position_type: PositionType::Absolute,
                top: px(14),
                right: px(14),
                width: px(SIZE),
                height: px(SIZE),
                border: UiRect::all(px(1)),
                border_radius: BorderRadius::all(px(SIZE * 0.5)),
                overflow: Overflow::clip(),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.6)),
            BorderColor::all(Color::srgba(1.0, 0.68, 0.22, 0.6)),
        ))
        .id();
    // On foot aboard: the deck you're on, drawn under everything else.
    commands.spawn((DeckPlan, ImageNode::default(), Node { position_type: PositionType::Absolute, ..default() }, Visibility::Hidden, ChildOf(frame)));
    for _ in 0..PEOPLE {
        commands.spawn((
            PlanDot,
            Node { position_type: PositionType::Absolute, width: px(6), height: px(6), border_radius: BorderRadius::all(px(3)), ..default() },
            BackgroundColor(Color::srgb(0.4, 0.9, 1.0)),
            Visibility::Hidden,
            ChildOf(frame),
        ));
    }
    // Range rings and crosshair.
    for f in [0.5, 1.0] {
        let d = SIZE * f - 2.0;
        commands.spawn((
            Node {
                position_type: PositionType::Absolute,
                width: px(d),
                height: px(d),
                border: UiRect::all(px(1)),
                border_radius: BorderRadius::all(px(d * 0.5)),
                ..default()
            },
            BorderColor::all(Color::srgba(1.0, 0.68, 0.22, 0.15)),
            ChildOf(frame),
        ));
    }
    for (w, h) in [(SIZE, 1.0), (1.0, SIZE)] {
        commands.spawn((
            Node { position_type: PositionType::Absolute, width: px(w), height: px(h), ..default() },
            BackgroundColor(Color::srgba(1.0, 0.68, 0.22, 0.12)),
            ChildOf(frame),
        ));
    }
    for (e, poi) in &pois {
        if poi.area.is_some() {
            commands.spawn((
                AreaRing(e),
                Node { position_type: PositionType::Absolute, border: UiRect::all(px(1)), ..default() },
                BorderColor::all(poi.color.with_alpha(0.5)),
                ChildOf(frame),
            ));
        }
        commands.spawn((
            Marker(e),
            Node {
                position_type: PositionType::Absolute,
                width: px(7),
                height: px(7),
                border_radius: BorderRadius::all(px(3.5)),
                ..default()
            },
            BackgroundColor(poi.color),
            ChildOf(frame),
        ));
        commands.spawn((
            MarkerLabel(e),
            Node { position_type: PositionType::Absolute, ..default() },
            Text::new(poi.name),
            TextFont { font_size: 10.0, ..default() },
            TextColor(poi.color),
            ChildOf(frame),
        ));
    }
    // You: a small arrow (a rotated square with a nose).
    let arrow = commands
        .spawn((
            PlayerArrow,
            Node { position_type: PositionType::Absolute, width: px(10), height: px(10), ..default() },
            BackgroundColor(Color::WHITE),
            ChildOf(frame),
        ))
        .id();
    commands.spawn((
        Node { position_type: PositionType::Absolute, left: px(3), top: px(-6), width: px(4), height: px(8), ..default() },
        BackgroundColor(Color::WHITE),
        ChildOf(arrow),
    ));
    commands.spawn((
        Node {
            position_type: PositionType::Absolute,
            top: px(4),
            width: percent(100),
            justify_content: JustifyContent::Center,
            ..default()
        },
        ChildOf(frame),
        children![(RangeText, Text::new(""), TextFont { font_size: 10.0, ..default() }, TextColor(amber))],
    ));
    // Coordinates under the map.
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                top: px(SIZE + 22.0),
                right: px(14),
                padding: UiRect::axes(px(10), px(6)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.55)),
        ))
        .with_child((CoordText, Text::new(""), TextFont { font_size: 12.0, ..default() }, TextColor(amber)));
}

fn fmt_dist(d: f32) -> String {
    if d < 1000.0 {
        format!("{d:.0}m")
    } else {
        format!("{:.1}km", d / 1000.0)
    }
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn update_map(
    keys: Res<ButtonInput<KeyCode>>,
    controls: Res<Controls>,
    mut range: ResMut<MapRange>,
    camera: Single<&GlobalTransform, With<PlayerCamera>>,
    (pois, origin): (Query<(&Poi, &GlobalTransform)>, Res<crate::origin::Origin>),
    mut markers: Query<(&Marker, &mut Node, &mut UiTransform), (Without<MarkerLabel>, Without<AreaRing>, Without<PlayerArrow>)>,
    mut labels: Query<
        (&MarkerLabel, &mut Node, &mut Text),
        (Without<Marker>, Without<AreaRing>, Without<PlayerArrow>, Without<CoordText>, Without<RangeText>),
    >,
    mut rings: Query<(&AreaRing, &mut Node, &mut Visibility), (Without<Marker>, Without<MarkerLabel>, Without<PlayerArrow>)>,
    mut arrow: Single<(&mut Node, &mut UiTransform), (With<PlayerArrow>, Without<Marker>)>,
    mut texts: ParamSet<(Single<&mut Text, With<CoordText>>, Single<&mut Text, With<RangeText>>)>,
) {
    if keys.just_pressed(KeyCode::KeyM) && !controls.scripted {
        range.0 = (range.0 + 1) % RANGES.len();
    }
    let r = RANGES[range.0];
    let half = SIZE * 0.5;
    let me = camera.translation();
    let to_screen = |p: Vec3| -> (Vec2, bool) {
        let rel = Vec2::new(p.x - me.x, p.z - me.z) / r * (half - 8.0);
        if rel.length() > half - 8.0 {
            (rel.normalize() * (half - 8.0), false)
        } else {
            (rel, true)
        }
    };

    for (m, mut node, mut tf) in &mut markers {
        let Ok((_, gt)) = pois.get(m.0) else { continue };
        let (s, inside) = to_screen(gt.translation());
        node.left = px(half + s.x - 3.5);
        node.top = px(half + s.y - 3.5);
        tf.scale = if inside { Vec2::ONE } else { Vec2::splat(0.6) };
    }
    for (l, mut node, mut text) in &mut labels {
        let Ok((poi, gt)) = pois.get(l.0) else { continue };
        let (s, _) = to_screen(gt.translation());
        let d = gt.translation().distance(me);
        let dy = gt.translation().y - me.y;
        node.left = px((half + s.x + 6.0).min(SIZE - 70.0));
        node.top = px(half + s.y - 6.0);
        // Off-scale markers sit on the rim: name only, to cut the clutter.
        let t = if d > r { poi.name.to_string() } else { format!("{} {} {:+.0}", poi.name, fmt_dist(d), dy) };
        if text.0 != t {
            text.0 = t;
        }
    }
    for (a, mut node, mut vis) in &mut rings {
        let Ok((poi, gt)) = pois.get(a.0) else { continue };
        let rad = poi.area.unwrap_or(0.0) / r * (half - 8.0);
        let (s, inside) = to_screen(gt.translation());
        let show = inside || rad > 4.0;
        vis.set_if_neq(if show { Visibility::Inherited } else { Visibility::Hidden });
        let c = Vec2::new(gt.translation().x - me.x, gt.translation().z - me.z) / r * (half - 8.0);
        let c = if inside { s } else { c };
        node.left = px(half + c.x - rad);
        node.top = px(half + c.y - rad);
        node.width = px(rad * 2.0);
        node.height = px(rad * 2.0);
        node.border_radius = BorderRadius::all(px(rad));
    }
    let fwd = camera.forward().as_vec3();
    let (ref mut anode, ref mut atf) = *arrow;
    anode.left = px(half - 5.0);
    anode.top = px(half - 5.0);
    atf.rotation = Rot2::radians(fwd.x.atan2(-fwd.z));

    let me = me + origin.0;
    let sector = (me / SECTOR).floor();
    let heading = (fwd.x.atan2(-fwd.z).to_degrees() + 360.0) % 360.0;
    texts.p0().0 = format!(
        "GLOBAL  X {:+9.3} km\n        Y {:+9.3} km\n        Z {:+9.3} km\nSECTOR  [{:+.0} {:+.0} {:+.0}]\nHEADING {:05.1}",
        me.x / 1000.0,
        me.y / 1000.0,
        me.z / 1000.0,
        sector.x,
        sector.y,
        sector.z,
        heading
    );
    texts.p1().0 = format!("RANGE {}  [M]", fmt_dist(r));
}

// ---------------------------------------------------------------------------
// On foot aboard a ship or station, the radar shows the deck you're on.

/// The picture of the deck you're on (a child of the map).
#[derive(Component)]
struct DeckPlan;

/// Another player on your deck.
#[derive(Component)]
struct PlanDot;

const PEOPLE: usize = 8;
/// Metres from the middle of the map to its rim, aboard.
const DECK_REACH: f32 = 22.0;

/// The deck drawn last: which, its picture, its ship-space corner, pixels per metre.
#[derive(Default)]
struct DrawnDeck(Option<(Entity, Handle<Image>, Vec2, f32, Vec2)>);

/// A deck's plan, in the radar's amber: floors faint, walls bright, low
/// furniture dim, stairs green, lifts and ladders cyan, airlocks red, helm
/// seats yellow. Transparent where there's no deck. Returns the picture,
/// its corner (deck space) and pixels per metre.
fn draw_deck(deck: &crate::ship::Deck) -> Option<(Image, Vec2, f32)> {
    let (lo, hi) = deck.floors.iter().fold((Vec2::splat(f32::MAX), Vec2::splat(f32::MIN)), |(a, b), r| (a.min(r.min), b.max(r.max)));
    if lo.x >= hi.x {
        return None;
    }
    let (lo, hi) = (lo - 2.0, hi + 2.0);
    let ppm = (2048.0 / (hi - lo).max_element()).min(8.0);
    let (w, h) = (((hi.x - lo.x) * ppm).ceil() as usize + 1, ((hi.y - lo.y) * ppm).ceil() as usize + 1);
    let mut px = vec![[0u8; 4]; w * h];
    let mut fill = |a: Vec2, b: Vec2, c: [u8; 4]| {
        let to = |p: Vec2| (((p.x - lo.x) * ppm) as i64, ((p.y - lo.y) * ppm) as i64);
        let ((x0, y0), (x1, y1)) = (to(a.min(b)), to(a.max(b)));
        for y in y0.max(0)..=y1.min(h as i64 - 1) {
            for x in x0.max(0)..=x1.min(w as i64 - 1) {
                px[y as usize * w + x as usize] = c;
            }
        }
    };
    for f in &deck.floors {
        fill(f.min, f.max, [120, 80, 30, 110]);
    }
    for r in &deck.ramps {
        fill(r.rect.min, r.rect.max, [70, 200, 90, 200]);
    }
    for (b, top) in deck.boxes.iter().zip(&deck.tops) {
        let c = if *top > 1.9 { [255, 190, 90, 255] } else { [170, 110, 40, 170] };
        fill(b.min, b.max, c);
    }
    for (c, r) in &deck.circles {
        fill(*c - Vec2::splat(*r * 0.7), *c + Vec2::splat(*r * 0.7), [170, 110, 40, 170]);
    }
    for a in &deck.airlocks {
        let c = a.center.xz();
        fill(c - Vec2::splat(0.7), c + Vec2::splat(0.7), [255, 60, 40, 255]);
    }
    for hch in deck.hatches.iter().filter(|h| h.target.is_some()) {
        let c = hch.pos.xz();
        fill(c - Vec2::splat(0.5), c + Vec2::splat(0.5), [60, 230, 255, 255]);
    }
    for c in &deck.chairs {
        fill(c.xz() - Vec2::splat(0.4), c.xz() + Vec2::splat(0.4), [255, 235, 60, 255]);
    }
    let img = Image::new(
        bevy::render::render_resource::Extent3d { width: w as u32, height: h as u32, depth_or_array_layers: 1 },
        bevy::render::render_resource::TextureDimension::D2,
        px.concat(),
        bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb,
        bevy::asset::RenderAssetUsages::RENDER_WORLD | bevy::asset::RenderAssetUsages::MAIN_WORLD,
    );
    Some((img, lo, ppm))
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn deck_plan(
    mut drawn: Local<DrawnDeck>,
    mut images: ResMut<Assets<Image>>,
    player: Single<(&crate::player::Player, &ChildOf, &Transform)>,
    (decks, is_ship, parents, vessels): (Query<&crate::ship::Deck>, Query<(), With<crate::ship::Ship>>, Query<&ChildOf>, Query<&crate::ship::Vessel>),
    camera: Single<&GlobalTransform, With<PlayerCamera>>,
    frames: Query<&GlobalTransform>,
    others: Query<(&ChildOf, &Transform), With<crate::net::Remote>>,
    mut plan: Single<(&mut ImageNode, &mut Node, &mut Visibility), (With<DeckPlan>, Without<PlanDot>)>,
    mut dots: Query<(&mut Node, &mut Visibility), (With<PlanDot>, Without<DeckPlan>, Without<PlayerArrow>)>,
    mut pois: Query<&mut Visibility, (Or<(With<Marker>, With<MarkerLabel>, With<AreaRing>)>, Without<DeckPlan>, Without<PlanDot>)>,
    mut arrow: Single<&mut UiTransform, With<PlayerArrow>>,
    mut range: Single<&mut Text, With<RangeText>>,
) {
    let (p, parent, ptf) = *player;
    let deck_e = parent.parent();
    let vessel = crate::player::vessel_of(deck_e, &is_ship, &parents);
    let aboard = p.mode != crate::player::Mode::Piloting && vessel.is_some() && decks.get(deck_e).is_ok_and(|d| d.ground.is_none());
    let (ref mut image, ref mut node, ref mut vis) = *plan;
    if !aboard {
        vis.set_if_neq(Visibility::Hidden);
        for (_, mut v) in &mut dots {
            v.set_if_neq(Visibility::Hidden);
        }
        return;
    }
    // (Drawn once for each deck you step onto.)
    if drawn.0.as_ref().is_none_or(|d| d.0 != deck_e) {
        let Some((img, lo, ppm)) = decks.get(deck_e).ok().and_then(draw_deck) else { return };
        let size = Vec2::new(img.width() as f32, img.height() as f32);
        if let Some((_, old, ..)) = drawn.0.take() {
            images.remove(&old);
        }
        let h = images.add(img);
        image.image = h.clone();
        drawn.0 = Some((deck_e, h, lo, ppm, size));
    }
    let Some((_, _, lo, ppm, size)) = drawn.0.as_ref().map(|d| (d.0, d.1.clone(), d.2, d.3, d.4)) else { return };
    vis.set_if_neq(Visibility::Inherited);
    for mut v in &mut pois {
        v.set_if_neq(Visibility::Hidden);
    }
    // Deck forward (-Z) up; you in the middle.
    let half = SIZE * 0.5;
    let k = (half - 8.0) / DECK_REACH / ppm;
    let me = (ptf.translation.xz() - lo) * ppm * k;
    node.left = px(half - me.x);
    node.top = px(half - me.y);
    node.width = px(size.x * k);
    node.height = px(size.y * k);
    // Which way you look, on the deck.
    if let Ok(dg) = frames.get(deck_e) {
        let f = dg.affine().inverse().transform_vector3(camera.forward().as_vec3());
        arrow.rotation = Rot2::radians(f.x.atan2(-f.z));
    }
    // Other players here.
    let mut slots = dots.iter_mut();
    for (_, tf) in others.iter().filter(|(c, _)| c.parent() == deck_e).take(PEOPLE) {
        let Some((mut n, mut v)) = slots.next() else { break };
        let at = (tf.translation.xz() - ptf.translation.xz()) * ppm * k;
        if at.length() < half - 6.0 {
            n.left = px(half + at.x - 3.0);
            n.top = px(half + at.y - 3.0);
            v.set_if_neq(Visibility::Inherited);
        } else {
            v.set_if_neq(Visibility::Hidden);
        }
    }
    for (_, mut v) in slots {
        v.set_if_neq(Visibility::Hidden);
    }
    let name = vessel.and_then(|v| vessels.get(v).ok()).map(|v| v.name).unwrap_or("");
    let t = format!("DECK PLAN  {name}");
    if range.0 != t {
        range.0 = t;
    }
}
