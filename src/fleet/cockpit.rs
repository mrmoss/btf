//! A race's own cockpit. While you fly one of their craft the HUD takes
//! their colours, the screen gets their frame, and a panel reads out their
//! weapons and defences in their own voice:
//!
//! - Concord: steel blue, square brackets, stencil capitals.
//! - Tessari: gold on pearl, rounded, soft-spoken.
//! - Vorr: red-orange on black, thick slabs, shouting.
//! - Ixil: green, uneven, whispering.
//! - Oruun: warm white and amber, rounded, a ship's log.

use bevy::prelude::*;

use super::{
    arms::{doctrine, Arms, Defence},
    kit::Race,
    FleetEntry,
};
use crate::{
    combat::Health,
    hud::HudTheme,
    player::{vessel_of, Mode, Player},
    ship::{Ship, Vessel},
};

pub struct CockpitPlugin;

impl Plugin for CockpitPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn).add_systems(Update, update);
    }
}

#[derive(Component)]
struct Root;
#[derive(Component)]
struct Panel;
#[derive(Component)]
struct PanelText;
#[derive(Component)]
struct Corner(u8);

struct Look {
    accent: Color,
    dim: Color,
    faint: Color,
    panel: Color,
    border: f32,
    radius: [f32; 4],
    corner: f32,
}

fn look(race: Race) -> Look {
    let c = |r: f32, g: f32, b: f32, a: f32| Color::srgba(r, g, b, a);
    match race {
        Race::Human => Look { accent: c(0.6, 0.8, 1.0, 1.0), dim: c(0.6, 0.8, 1.0, 0.5), faint: c(0.6, 0.8, 1.0, 0.22), panel: c(0.02, 0.05, 0.1, 0.7), border: 2.0, radius: [0.0; 4], corner: 2.0 },
        Race::Tessari => Look { accent: c(1.0, 0.88, 0.6, 1.0), dim: c(1.0, 0.88, 0.6, 0.55), faint: c(1.0, 0.88, 0.6, 0.25), panel: c(0.16, 0.13, 0.09, 0.55), border: 1.0, radius: [18.0; 4], corner: 1.0 },
        Race::Vorr => Look { accent: c(1.0, 0.38, 0.16, 1.0), dim: c(1.0, 0.38, 0.16, 0.55), faint: c(1.0, 0.38, 0.16, 0.25), panel: c(0.06, 0.02, 0.01, 0.8), border: 6.0, radius: [0.0; 4], corner: 7.0 },
        Race::Ixil => Look { accent: c(0.5, 1.0, 0.55, 1.0), dim: c(0.5, 1.0, 0.55, 0.5), faint: c(0.5, 1.0, 0.55, 0.22), panel: c(0.01, 0.07, 0.03, 0.7), border: 2.0, radius: [34.0, 4.0, 26.0, 9.0], corner: 3.0 },
        Race::Oruun => Look { accent: c(1.0, 0.9, 0.74, 1.0), dim: c(1.0, 0.72, 0.38, 0.6), faint: c(1.0, 0.72, 0.38, 0.25), panel: c(0.07, 0.05, 0.03, 0.75), border: 2.0, radius: [10.0; 4], corner: 2.0 },
        Race::Ancient => Look { accent: c(0.4, 0.8, 0.75, 1.0), dim: c(0.4, 0.8, 0.75, 0.5), faint: c(0.4, 0.8, 0.75, 0.2), panel: c(0.0, 0.03, 0.03, 0.7), border: 1.0, radius: [0.0; 4], corner: 1.0 },
        Race::Silent => Look { accent: c(0.45, 1.0, 0.55, 1.0), dim: c(0.45, 1.0, 0.55, 0.45), faint: c(0.45, 1.0, 0.55, 0.15), panel: c(0.0, 0.02, 0.01, 0.8), border: 1.0, radius: [60.0; 4], corner: 0.0 },
    }
}

/// A bar of `n` cells, `f` full, in the race's own marks.
fn bar(race: Race, f: f32, n: usize) -> String {
    let full = ((f.clamp(0.0, 1.0) * n as f32).round()) as usize;
    let (open, on, off, close) = match race {
        Race::Human => ("[", "|", ".", "]"),
        Race::Tessari => ("( ", "~", " ", " )"),
        Race::Vorr => ("[", "#", "-", "]"),
        Race::Ixil => ("<", "o", ".", ">"),
        Race::Oruun => ("{", "=", "-", "}"),
        Race::Ancient => ("", "|", ".", ""),
        Race::Silent => ("( ", "o", " ", " )"),
    };
    format!("{open}{}{}{close}", on.repeat(full), off.repeat(n - full))
}

fn spawn(mut commands: Commands) {
    commands
        .spawn((Root, Node { position_type: PositionType::Absolute, width: percent(100), height: percent(100), ..default() }, Visibility::Hidden, Pickable::IGNORE))
        .with_children(|p| {
            // The race's frame: four corner brackets.
            for i in 0..4u8 {
                // Round the aiming reticle, like a gunsight.
                let mut n = Node { position_type: PositionType::Absolute, width: px(70), height: px(46), ..default() };
                if i % 2 == 0 { n.left = percent(27) } else { n.right = percent(27) }
                if i < 2 { n.top = percent(22) } else { n.bottom = percent(22) }
                p.spawn((Corner(i), n, BorderColor::all(Color::NONE)));
            }
            p.spawn((
                Panel,
                Node {
                    position_type: PositionType::Absolute,
                    top: px(410),
                    right: px(14),
                    padding: UiRect::axes(px(14), px(10)),
                    ..default()
                },
                BackgroundColor(Color::NONE),
                BorderColor::all(Color::NONE),
            ))
            .with_child((PanelText, Text::new(""), TextFont { font_size: 14.0, ..default() }, TextColor(Color::WHITE)));
        });
}

#[allow(clippy::type_complexity)]
fn update(
    mut theme: ResMut<HudTheme>,
    mut last: Local<Option<Race>>,
    player: Single<(&Player, &ChildOf)>,
    is_ship: Query<(), With<Ship>>,
    parents: Query<&ChildOf>,
    craft: Query<(&FleetEntry, &Arms, &Defence, &Health, &Ship, Option<&Vessel>)>,
    mut root: Single<&mut Visibility, With<Root>>,
    mut panel: Single<(&mut Node, &mut BackgroundColor, &mut BorderColor), (With<Panel>, Without<Corner>)>,
    mut text: Single<(&mut Text, &mut TextColor), With<PanelText>>,
    mut corners: Query<(&Corner, &mut Node, &mut BorderColor), Without<Panel>>,
) {
    let (p, parent) = *player;
    let flying = (p.mode == Mode::Piloting).then(|| vessel_of(parent.parent(), &is_ship, &parents)).flatten().and_then(|v| craft.get(v).ok());
    let Some((entry, arms, def, hp, ship, vessel)) = flying else {
        if last.take().is_some() {
            *theme = HudTheme::default();
            **root = Visibility::Hidden;
        }
        return;
    };
    let race = entry.race;
    let l = look(race);
    if *last != Some(race) {
        *last = Some(race);
        **root = Visibility::Inherited;
        *theme = HudTheme { accent: l.accent, dim: l.dim, faint: l.faint, panel: l.panel };
        let (ref mut node, ref mut bg, ref mut bc) = *panel;
        node.border = if race == Race::Vorr { UiRect::all(px(l.border)) } else { UiRect::all(px(l.border)) };
        node.border_radius = BorderRadius { top_left: px(l.radius[0]), top_right: px(l.radius[1]), bottom_right: px(l.radius[2]), bottom_left: px(l.radius[3]) };
        bg.0 = l.panel;
        **bc = BorderColor::all(l.accent);
        text.1 .0 = l.accent;
        for (c, mut n, mut b) in &mut corners {
            let w = px(l.corner);
            n.border = match c.0 {
                0 => UiRect { left: w, top: w, ..default() },
                1 => UiRect { right: w, top: w, ..default() },
                2 => UiRect { left: w, bottom: w, ..default() },
                _ => UiRect { right: w, bottom: w, ..default() },
            };
            let r = if race == Race::Tessari { px(24) } else if race == Race::Ixil { px(10.0 + c.0 as f32 * 8.0) } else { px(0) };
            n.border_radius = BorderRadius::all(r);
            *b = BorderColor::all(l.dim);
        }
    }
    let d = doctrine(race);
    let (r1, r2) = arms.ready();
    let (dtext, dbar) = def.status(hp);
    let hull = hp.hp / hp.max;
    let name = vessel.map(|v| v.name).unwrap_or("");
    let speed = ship.vel.length();
    let down = def.disabled;
    text.0 .0 = match race {
        Race::Human => format!(
            "{} // HELM\n{name}\n----------------------------\nGUN  {:<15}{}\n{}  {:<15}{}\n{}ARM  {:<15}{}\nHULL {:>3.0}%          {}\nVEL  {speed:>5.1} M/S\n{}",
            d.maker, d.primary, bar(race, r1, 8), if arms.laser { "LSR" } else { "MSL" }, super::arms::secondary_name(race, arms.laser), bar(race, r2, 8),
            arms.ready3().map(|r3| format!("LSR  {:<15}{}\n", "TWIN LASER", bar(race, r3, 8))).unwrap_or_default(),
            d.defence, dtext, hull * 100.0, bar(race, hull, 8),
            if down { "*** DRIVES AND GUNS OFFLINE ***" } else if arms.third.is_some() { "LMB GUN  B MISSILES  R LASERS" } else if arms.laser { "LMB GUN    B LASERS" } else { "LMB GUN    B MISSILES" }
        ),
        Race::Tessari => format!(
            "{}\n~ {name} ~\n\n{:<12} {}\n{:<12} {}\n{:<12} {}\nthe hull      {}\nwe move at {speed:.0}\n\n{}",
            d.maker, d.primary, bar(race, r1, 8), d.secondary, bar(race, r2, 8), d.defence, bar(race, dbar, 8), bar(race, hull, 8),
            if down { "she is still. she cannot answer." } else { "~ the way is open ~" }
        ),
        Race::Vorr => format!(
            "## {} ##\n>> {name} <<\n{:<14}{}\n{:<14}{}\n{:<14}{}\nHULL {:>3.0}%     {}\nSPEED {speed:>5.0}\n{}",
            d.maker, d.primary, bar(race, r1, 8), d.secondary, bar(race, r2, 8), d.defence, dtext, hull * 100.0, bar(race, hull, 8),
            if down { "!! DEAD IN SPACE. FIGHT ON FOOT !!" } else { ">> BREAK THEM <<" }
        ),
        Race::Ixil => format!(
            "{}\n:: {} ::\n\n{:<14}{}\n{:<14}{}\n{:<14}{} {}\nflesh         {}\ndrift {speed:.0}\n\n{}",
            d.maker, name.to_lowercase(), d.primary, bar(race, r1, 8), d.secondary, bar(race, r2, 8), d.defence, bar(race, dbar, 8), dtext, bar(race, hull, 8),
            if down { "...it sleeps. it is hurt. it sleeps." } else { d.motto }
        ),
        Race::Oruun => format!(
            "{}\nlog of the {name}\n- - - - - - - - - - - - - -\n{:<14}{}\n{:<14}{}\n{:<14}{}  {}\nhull          {}\nway on {speed:.1}\n\n{}",
            d.maker, d.primary, bar(race, r1, 8), d.secondary, bar(race, r2, 8), d.defence, bar(race, dbar, 6), dtext, bar(race, hull, 8),
            if down { "the wheel has stopped. note it in the log." } else { d.motto }
        ),
        // They say nothing: only marks, and the name you gave it.
        Race::Silent => format!(
            "{name}\n\n{:<8}{}\n{:<8}{}\n{:<8}{}  {}\n{:<8}{}\n\n{}",
            d.primary, bar(race, r1, 8), d.secondary, bar(race, r2, 8), d.defence, bar(race, dbar, 4), dtext, "whole", bar(race, hull, 8),
            if down { "( . )" } else { "( o )" }
        ),
        Race::Ancient => format!(
            "{name}\n\n{:<14}{}\n{:<14}{}\n{:<14}{}\n{:<14}{}\n\n{}",
            d.primary, bar(race, r1, 8), d.secondary, bar(race, r2, 8), d.defence, dtext, "WHOLE", bar(race, hull, 8),
            if down { "( it is quiet now )" } else { "( something in the seat remembers the way )" }
        ),
    };
    // Whether the turrets are choosing their own targets (T).
    if !down && arms.mounts.iter().any(|m| !m.fixed) {
        text.0 .0.push_str(if arms.auto { "\n[T] TURRETS: AUTO" } else if arms.target.is_some() { "\n[T] turrets: on the target" } else { "\n[T] turrets: on your sight" });
    }
    // Targets: lock the one nearest the reticle; step through the rest.
    if !down {
        text.0 .0.push_str(if arms.target.is_some() { "\n[Z] nearest  [,][.] cycle  [SHIFT+Z] let go" } else { "\n[Z] lock nearest the reticle  [,][.] cycle" });
        text.0 .0.push_str("\n+ where your guns will hit (red: none can bear)");
    }
}
