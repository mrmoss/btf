//! Minimal amber-on-black HUD: vessel status, nav, context prompts, a
//! crosshair on foot, and a mouse-aim reticle at the helm.

use bevy::{
    diagnostic::{DiagnosticsStore, FrameTimeDiagnosticsPlugin},
    prelude::*,
};

use crate::{
    docking::DockInfo,
    gate::JumpFlash,
    player::{vessel_of, Controls, Mode, Player, AIM_DEADZONE},
    ship::{Ship, Thrusters, Vessel},
};

pub struct HudPlugin;

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(FrameTimeDiagnosticsPlugin::default())
            .init_resource::<HelpVisible>()
            .init_resource::<HudTheme>()
            .add_systems(Startup, spawn_hud)
            .add_systems(Update, (update_hud, fullscreen, vitals, apply_theme));
    }
}

#[derive(Resource)]
struct HelpVisible(bool);

impl Default for HelpVisible {
    fn default() -> Self {
        Self(true)
    }
}

/// The HUD's colours. Amber by default; a race's own craft repaint it in
/// their colours while you fly one (see `fleet::cockpit`).
#[derive(Resource, Clone, PartialEq)]
pub struct HudTheme {
    pub accent: Color,
    pub dim: Color,
    pub faint: Color,
    pub panel: Color,
}

impl Default for HudTheme {
    fn default() -> Self {
        Self { accent: AMBER, dim: AMBER_DIM, faint: AMBER_FAINT, panel: PANEL }
    }
}

/// Which theme colour a HUD element takes.
#[derive(Component, Clone, Copy)]
enum Themed {
    Text,
    TextDim,
    Border,
    BorderDim,
    BorderFaint,
    FillDim,
    Panel,
    PanelBorder,
}

fn apply_theme(
    theme: Res<HudTheme>,
    mut q: Query<(&Themed, Option<&mut TextColor>, Option<&mut BorderColor>, Option<&mut BackgroundColor>)>,
) {
    if !theme.is_changed() {
        return;
    }
    for (t, text, border, bg) in &mut q {
        match t {
            Themed::Text => text.map(|mut c| c.0 = theme.accent),
            Themed::TextDim => text.map(|mut c| c.0 = theme.dim),
            Themed::Border => border.map(|mut c| *c = BorderColor::all(theme.accent)),
            Themed::BorderDim => border.map(|mut c| *c = BorderColor::all(theme.dim)),
            Themed::BorderFaint => border.map(|mut c| *c = BorderColor::all(theme.faint)),
            Themed::FillDim => bg.map(|mut c| c.0 = theme.dim),
            Themed::Panel => bg.map(|mut c| c.0 = theme.panel),
            Themed::PanelBorder => {
                if let Some(mut b) = border {
                    *b = BorderColor::all(theme.accent);
                }
                bg.map(|mut c| c.0 = theme.panel)
            }
        };
    }
}

#[derive(Component)]
struct StatusText;
#[derive(Component)]
struct PromptText;
#[derive(Component)]
struct HelpText;
#[derive(Component)]
struct Crosshair;
#[derive(Component)]
struct Reticle;
#[derive(Component)]
struct AimDot;
#[derive(Component)]
struct AimLine;
#[derive(Component)]
struct Flash;

const AMBER: Color = Color::srgb(1.0, 0.68, 0.22);
const AMBER_DIM: Color = Color::srgba(1.0, 0.68, 0.22, 0.5);
const AMBER_FAINT: Color = Color::srgba(1.0, 0.68, 0.22, 0.25);
const PANEL: Color = Color::srgba(0.0, 0.0, 0.0, 0.55);
/// Reticle radius in pixels; the aim cursor's full deflection.
const RING: f32 = 170.0;

fn font(size: f32) -> TextFont {
    TextFont { font_size: size, ..default() }
}

fn spawn_hud(mut commands: Commands) {
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                top: px(14),
                left: px(14),
                padding: UiRect::axes(px(12), px(8)),
                border: UiRect::left(px(3)),
                ..default()
            },
            BackgroundColor(PANEL),
            BorderColor::all(AMBER),
            Themed::PanelBorder,
        ))
        .with_child((StatusText, Text::new(""), font(14.0), TextColor(AMBER), Themed::Text));

    commands
        .spawn(Node {
            position_type: PositionType::Absolute,
            bottom: px(60),
            width: percent(100),
            justify_content: JustifyContent::Center,
            ..default()
        })
        .with_child((PromptText, Themed::Text, Text::new(""), font(18.0), TextColor(AMBER), TextLayout::new_with_justify(Justify::Center)));

    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                bottom: px(14),
                left: px(14),
                padding: UiRect::axes(px(10), px(6)),
                ..default()
            },
            BackgroundColor(PANEL),
            Themed::Panel,
        ))
        .with_child((HelpText, Text::new(""), font(12.0), TextColor(AMBER_DIM), Themed::TextDim));

    // Centre markers.
    commands
        .spawn(Node {
            position_type: PositionType::Absolute,
            width: percent(100),
            height: percent(100),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        })
        .with_children(|p| {
            p.spawn((
                Crosshair,
                Node {
                    position_type: PositionType::Absolute,
                    width: px(4),
                    height: px(4),
                    border_radius: BorderRadius::all(px(2)),
                    ..default()
                },
                BackgroundColor(Color::srgba(1.0, 0.9, 0.7, 0.7)),
            ));
            let ring = |size: f32, color: Color| {
                (
                    Node {
                        position_type: PositionType::Absolute,
                        width: px(size),
                        height: px(size),
                        border: UiRect::all(px(1)),
                        border_radius: BorderRadius::all(px(size * 0.5)),
                        ..default()
                    },
                    BorderColor::all(color),
                )
            };
            p.spawn((Reticle, ring(RING * 2.0, AMBER_FAINT), Visibility::Hidden, Themed::BorderFaint));
            p.spawn((Reticle, ring(RING * 2.0 * AIM_DEADZONE + 6.0, AMBER_DIM), Visibility::Hidden, Themed::BorderDim));
            p.spawn((
                AimLine,
                Node { position_type: PositionType::Absolute, width: px(0), height: px(1), ..default() },
                BackgroundColor(AMBER_DIM),
                Visibility::Hidden,
                Themed::FillDim,
            ));
            p.spawn((
                AimDot,
                Node {
                    position_type: PositionType::Absolute,
                    width: px(14),
                    height: px(14),
                    border: UiRect::all(px(2)),
                    border_radius: BorderRadius::all(px(7)),
                    ..default()
                },
                BorderColor::all(AMBER),
                Visibility::Hidden,
                Themed::Border,
            ));
        });

    // White-out for gate jumps.
    commands.spawn((
        Flash,
        Node { position_type: PositionType::Absolute, width: percent(100), height: percent(100), ..default() },
        BackgroundColor(Color::NONE),
    ));
}

#[derive(Component)]
struct VitalsText;
#[derive(Component)]
struct DeathOverlay;
/// The big title and the cause line on the death screen.
#[derive(Component)]
pub struct DeathTitle;
#[derive(Component)]
pub struct DeathCause;

/// Health, and the colony-ship defence status while you're at the moon.
fn vitals(
    mut hurt: ResMut<crate::combat::HurtFlash>,
    time: Res<Time>,
    mut commands: Commands,
    mut spawned: Local<bool>,
    status: Res<crate::moon::MoonStatus>,
    player: Single<&crate::combat::Health, With<Player>>,
    mut text: Query<&mut Text, With<VitalsText>>,
    mut overlay: Query<(&mut BackgroundColor, &mut Visibility), With<DeathOverlay>>,
) {
    hurt.0 = (hurt.0 - time.delta_secs() * 1.2).max(0.0);
    if !*spawned {
        *spawned = true;
        commands
            .spawn(Node {
                position_type: PositionType::Absolute,
                top: px(14),
                width: percent(100),
                justify_content: JustifyContent::Center,
                ..default()
            })
            .with_child((VitalsText, Text::new(""), font(15.0), TextColor(AMBER), TextLayout::new_with_justify(Justify::Center)));
        commands
            .spawn((
                DeathOverlay,
                Node {
                    position_type: PositionType::Absolute,
                    width: percent(100),
                    height: percent(100),
                    flex_direction: FlexDirection::Column,
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    row_gap: px(10),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.0)),
                Visibility::Hidden,
            ))
            .with_children(|o| {
                o.spawn((DeathTitle, Text::new("FLATLINED"), font(76.0), TextColor(Color::srgba(0.85, 0.12, 0.08, 0.0))));
                o.spawn((DeathCause, Text::new(""), font(22.0), TextColor(Color::srgba(0.95, 0.9, 0.85, 0.0))));
            });
        return;
    }
    let bar = |f: f32| {
        let n = (f.clamp(0.0, 1.0) * 20.0).round() as usize;
        format!("[{}{}]", "|".repeat(n), ".".repeat(20 - n))
    };
    let mut s = String::new();
    if player.hp < player.max || status.near {
        s += &format!("SUIT {} {:3.0}%", bar(player.hp / player.max), player.hp / player.max * 100.0);
    }
    if status.near {
        if status.ship_hp > 0.0 {
            s += &format!("\nDEFEND THE MERIDIAN   HULL {} {:3.0}%   THREATS {}", bar(status.ship_hp), status.ship_hp * 100.0, status.threats);
        } else {
            s += &format!("\nCOLONY SHIP LOST - relief crew in {:.0}s", (60.0 - status.lost_t).max(0.0));
        }
    }
    for mut t in &mut text {
        if t.0 != s {
            t.0 = s.clone();
        }
    }
    for (mut bg, mut vis) in &mut overlay {
        let dead = !player.alive();
        vis.set_if_neq(if dead { Visibility::Inherited } else { Visibility::Hidden });
        // Fade to a dark, washed-out frame while the camera pulls away.
        bg.0 = Color::srgba(0.04, 0.03, 0.03, (status.player_dead_t * 0.18).min(0.5));
    }
}

/// F11 toggles borderless fullscreen.
fn fullscreen(keys: Res<ButtonInput<KeyCode>>, mut window: Single<&mut Window>) {
    use bevy::window::{MonitorSelection, WindowMode};
    if keys.just_pressed(KeyCode::F11) {
        window.mode = match window.mode {
            WindowMode::Windowed => WindowMode::BorderlessFullscreen(MonitorSelection::Current),
            _ => WindowMode::Windowed,
        };
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn update_hud(
    keys: Res<ButtonInput<KeyCode>>,
    mut help: ResMut<HelpVisible>,
    controls: Res<Controls>,
    gear: Res<crate::gear::Gear>,
    hurt: Res<crate::combat::HurtFlash>,
    (body_type, look): (Res<crate::player::BodyType>, Option<Res<crate::player::PlayerLook>>),
    dock: Res<DockInfo>,
    flash: Res<JumpFlash>,
    diagnostics: (Res<DiagnosticsStore>, Option<Res<crate::pace::Pace>>),
    player: Single<(&Player, &ChildOf)>,
    names: Query<&Name>,
    is_ship: Query<(), With<Ship>>,
    parents: Query<&ChildOf>,
    vessels: Query<(&Ship, &Thrusters, &Vessel, &GlobalTransform, Option<&crate::ship::Jets>)>,
    mut texts: ParamSet<(
        Single<&mut Text, With<StatusText>>,
        Single<&mut Text, With<PromptText>>,
        Single<&mut Text, With<HelpText>>,
    )>,
    mut markers: ParamSet<(
        Single<&mut Visibility, With<Crosshair>>,
        Query<&mut Visibility, With<Reticle>>,
        Single<(&mut Visibility, &mut UiTransform), With<AimDot>>,
        Single<(&mut Visibility, &mut UiTransform, &mut Node), With<AimLine>>,
        Single<&mut BackgroundColor, With<Flash>>,
    )>,
) {
    if keys.just_pressed(KeyCode::KeyH) {
        help.0 = !help.0;
    }
    let (player, parent) = *player;
    let piloting = player.mode == Mode::Piloting;
    let here = vessel_of(parent.parent(), &is_ship, &parents).and_then(|v| vessels.get(v).ok());
    let (diagnostics, pace) = diagnostics;
    let fps = diagnostics.get(&FrameTimeDiagnosticsPlugin::FPS).and_then(|d| d.smoothed()).unwrap_or(0.0);
    // Held to an even 30 (see pace.rs): say so.
    let paced = if pace.is_some_and(|p| p.capped && !p.off) { "  (PACED, F10)" } else { "" };
    let crew = if player.station && piloting { "AT A STATION" } else if piloting { "AT HELM" } else { "ON FOOT" };

    texts.p0().0 = match here {
        Some((ship, spec, vessel, vgt, jets)) => {
            let local_v = vgt.rotation().inverse() * ship.vel;
            let fit = |a: f32| if a > 0.0 { format!("{a:4.1}") } else { " -- ".to_string() };
            let status = if ship.docked {
                "DOCKED"
            } else if piloting && player.station {
                "THE PILOT'S"
            } else if piloting {
                "MANUAL"
            } else {
                "ATTITUDE HOLD"
            };
            format!(
                "BTF // {}\n\
                 ----------------------------\n\
                 CREW     {crew}\n\
                 HELM     {status}\n\
                 SPEED    {:8.1} m/s\n\
                 FWD/LAT  {:+7.1} / {:+7.1}\n\
                 VERT     {:+7.1}\n\
                 DAMPERS  {}\n\
                 THRUST   M{} R{} L{} V{}  m/s/s\n\
                 FPS      {fps:5.0}{paced}",
                vessel.name,
                ship.vel.length(),
                -local_v.z,
                local_v.x,
                local_v.y,
                if ship.dampers { "ON" } else { "OFF (NEWTONIAN)" },
                // (What its nozzles can actually give: none fitted, none.)
                fit(crate::ship::push_of(spec, jets, 2, -1.0)),
                fit(crate::ship::push_of(spec, jets, 2, 1.0)),
                fit(crate::ship::push_of(spec, jets, 0, 1.0).max(crate::ship::push_of(spec, jets, 0, -1.0))),
                fit(crate::ship::push_of(spec, jets, 1, 1.0).max(crate::ship::push_of(spec, jets, 1, -1.0))),
            )
        }
        None => {
            let name = names.get(parent.parent()).map(|n| n.as_str().to_uppercase()).unwrap_or_default();
            format!("BTF // {name}\n----------------------------\nCREW     {crew}\nNO LIFE SUPPORT DETECTED\nFPS      {fps:5.0}{paced}")
        }
    };

    let braking = here.is_some_and(|(s, ..)| s.braking);
    let loot_label = gear.near_loot;
    texts.p1().0 = if !controls.grabbed && !controls.scripted {
        "[ CLICK TO CAPTURE MOUSE ]".into()
    } else if controls.near_chair.is_some() && controls.near_station {
        "[F]  SIT AT THE STATION (THE HELM'S VIEW, THE TURRETS)".into()
    } else if controls.near_chair.is_some() {
        "[F]  TAKE THE HELM".into()
    } else if let Some(label) = loot_label {
        format!("[F]  {label}")
    } else if let Some(label) = controls.near_hatch {
        format!("[F]  {label}")
    } else if piloting && dock.cycling {
        "DOCKING CLAMPS ENGAGED".into()
    } else if piloting && dock.docked {
        "DOCKED  -  [G] RELEASE CLAMPS".into()
    } else if let (true, Some(guest)) = (piloting, &dock.guest) {
        format!("{guest} DOCKED WITH YOU  -  [G] RELEASE CLAMPS")
    } else if piloting && dock.in_zone {
        let port = dock.port_name.clone().unwrap_or_default();
        if let Some(why) = dock.busy {
            format!("{port}  -  {why}")
        } else if dock.rel_speed <= dock.max_speed {
            format!("{port}  -  [G] REQUEST DOCKING")
        } else {
            format!("{port}  -  TOO FAST TO DOCK  ({:.0} m/s, max {:.0})", dock.rel_speed, dock.max_speed)
        }
    } else if piloting && braking {
        "AUTO-BRAKE".into()
    } else {
        String::new()
    };

    texts.p2().0 = if !help.0 {
        "[H] controls".into()
    } else if piloting && player.station {
        "AT A STATION: the helm's view; the pilot flies\n\
         MOUSE  look round (V chase camera: swing it round the ship)\n\
         WHEEL  chase camera in / out   C  centre the view\n\
         LMB  fire the turrets where you look   R  laser turret\n\
         Z  lock target nearest the reticle   , .  cycle targets   SHIFT+Z  let go\n\
         F  leave the station   M  map range   F11  fullscreen   ESC  menu   H  hide"
            .into()
    } else if piloting {
        "W/S  main drive / retros (if fitted)     A/D  strafe\n\
         SPACE/CTRL  up/down     Q/E  roll\n\
         MOUSE  move aim cursor; ship turns toward it\n\
         C  centre cursor   X  auto-brake   TAB  dampers\n\
         G  dock / land / undock   V  chase camera (RMB drag: orbit)\n\
         F  leave helm   LMB  fire guns   B  bombs / spinal / secondary weapon\n\
         Z  lock target nearest the reticle   , .  cycle targets   SHIFT+Z  let go\n\
         L  work lights (search, landing, floods)   N  marker lights\n\
         F6-F9  fly to moon / Rime / Cinder / Ochre\n\
         M  map range   F11  fullscreen   ESC  menu   H  hide"
            .into()
    } else {
        format!("WASD  walk    SHIFT  run    MOUSE  look\n\
         F  use helm / ladder   V  third person\n\
         1-5  hands / pistol / scanner / carbine / relic   LMB  fire / scan\n\
         L  light   Q  medkit   B  body ({})   K  new look ({})   O  outfit ({})\n\
         J  helmet   I  outfitter   F6-F9  go to moon / Rime / Cinder / Ochre\n\
         M  map range   F11  fullscreen   ESC  menu   H  hide",
            body_type.label(),
            look.as_ref().map(|l| l.species_name()).unwrap_or("HUMAN"),
            crate::clothes::player_outfit(look.as_ref().map(|l| l.outfit).unwrap_or(0)).0
        )
    };

    let show = |v: bool| if v { Visibility::Inherited } else { Visibility::Hidden };
    **markers.p0() = show(!piloting);
    for mut v in markers.p1().iter_mut() {
        *v = show(piloting);
    }
    let aim = controls.aim * RING;
    {
        let mut dot = markers.p2();
        let (ref mut vis, ref mut tf) = *dot;
        **vis = show(piloting);
        tf.translation = Val2::px(aim.x, aim.y);
    }
    {
        let mut line = markers.p3();
        let (ref mut vis, ref mut tf, ref mut node) = *line;
        let len = aim.length();
        **vis = show(piloting && len > 8.0);
        node.width = px(len);
        tf.translation = Val2::px(aim.x * 0.5, aim.y * 0.5);
        tf.rotation = Rot2::radians(aim.y.atan2(aim.x));
    }
    markers.p4().0 = if hurt.0 > 0.01 {
        Color::srgba(0.6, 0.0, 0.0, hurt.0 * 0.55)
    } else {
        Color::srgba(0.85, 0.95, 1.0, flash.0.clamp(0.0, 1.0))
    };
}
