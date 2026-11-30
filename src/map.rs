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
            .add_systems(Update, update_map);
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
