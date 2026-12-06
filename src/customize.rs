//! The outfitter (I): mix and match what you wear and see it on you. Up/down
//! picks a line, left/right changes it; the mouse turns the camera round you.

use bevy::prelude::*;

use crate::{
    clothes::{default_helmet, player_outfit, ARMOUR_NAMES, BOOT_NAMES, HELMET_NAMES, LIGHTS, PALETTE, PLAYER_OUTFITS},
    player::{BodyType, Controls, ForceBody, Mode, Player, PlayerLook},
};

pub struct CustomizePlugin;

impl Plugin for CustomizePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Outfitter>().add_systems(Update, outfitter.before(crate::player::PlayerSet));
    }
}

#[derive(Resource, Default)]
struct Outfitter {
    row: usize,
}

#[derive(Component)]
struct Panel;

const ROWS: [&str; 12] = ["BODY", "SPECIES", "HEAD SHAPE", "ARMS", "OUTFIT", "HELMET", "ARMOUR", "BOOTS", "MAIN COLOUR", "TRIM COLOUR", "PLATE COLOUR", "LIGHTS"];

#[allow(clippy::too_many_arguments)]
fn outfitter(
    mut commands: Commands,
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mut controls: ResMut<Controls>,
    mut state: ResMut<Outfitter>,
    look: Option<ResMut<PlayerLook>>,
    body: Res<BodyType>,
    mut force: ResMut<ForceBody>,
    player: Single<&Player>,
    mut panel: Query<(Entity, &mut Text), With<Panel>>,
    mouse: Res<bevy::input::mouse::AccumulatedMouseMotion>,
    scroll: Res<bevy::input::mouse::AccumulatedMouseScroll>,
    universe: Res<crate::alien::UniverseSeed>,
) {
    let Some(mut look) = look else { return };
    if keys.just_pressed(KeyCode::KeyI) && !controls.scripted && (controls.customize || player.mode == Mode::Walking) {
        controls.customize = !controls.customize;
        if controls.customize {
            controls.external = true;
            // (It replaces the explorer's blueprint, if that's up.)
            controls.close_blueprint = controls.blueprint;
        }
    }
    if std::env::var_os("BTF_OUTFITTER").is_some() && !controls.customize && time.elapsed_secs() > 2.0 && time.elapsed_secs() < 2.1 {
        controls.customize = true;
        controls.external = true;
    }
    if !controls.customize {
        for (e, _) in &panel {
            commands.entity(e).despawn();
        }
        return;
    }
    // The mouse turns the camera round you (up/down tilts it); the wheel
    // zooms. (Not while it's free, working the settings menu.)
    if controls.grabbed {
        controls.spin -= mouse.delta.x * 0.0033;
        controls.tilt = (controls.tilt - mouse.delta.y * 0.0022).clamp(-0.5, 0.9);
        let z = if controls.zoom > 0.0 { controls.zoom } else { 2.5 };
        let k = if scroll.unit == bevy::input::mouse::MouseScrollUnit::Pixel { 0.004 } else { 0.25 };
        controls.zoom = (z - scroll.delta.y * k).clamp(0.7, 5.0);
    }
    if keys.just_pressed(KeyCode::ArrowDown) {
        state.row = (state.row + 1) % ROWS.len();
    }
    if keys.just_pressed(KeyCode::ArrowUp) {
        state.row = (state.row + ROWS.len() - 1) % ROWS.len();
    }
    let step = keys.just_pressed(KeyCode::ArrowRight) as i32 - keys.just_pressed(KeyCode::ArrowLeft) as i32;
    if step != 0 {
        let cycle = |v: u8, n: usize| ((v as i32 + step).rem_euclid(n as i32)) as u8;
        match state.row {
            0 => {
                let order = [BodyType::Male, BodyType::Female, BodyType::Androgynous];
                let i = order.iter().position(|b| *b == *body).unwrap_or(0) as i32;
                force.0 = Some(order[(i + step).rem_euclid(3) as usize]);
            }
            1 => look.species = cycle(look.species, 7),
            // Head shapes: every one an uncatalogued species of its own.
            2 => {
                if look.species == 4 {
                    look.variant = cycle(look.variant, 256);
                } else {
                    look.species = 4;
                }
            }
            3 => {
                if look.species != 0 {
                    look.arms = cycle(look.arms, 3);
                }
            }
            4 => look.outfit = cycle(look.outfit, PLAYER_OUTFITS),
            5 => look.helmet = cycle(look.helmet, HELMET_NAMES.len()),
            6 => look.armour = cycle(look.armour, ARMOUR_NAMES.len()),
            7 => look.boots = cycle(look.boots, BOOT_NAMES.len()),
            8 => look.primary = cycle(look.primary, PALETTE.len()),
            9 => look.secondary = cycle(look.secondary, PALETTE.len()),
            10 => look.plate = cycle(look.plate, PALETTE.len()),
            _ => look.lights = cycle(look.lights, LIGHTS.len()),
        }
    }
    let helmet = if look.helmet == 0 { format!("{} ({})", HELMET_NAMES[0], HELMET_NAMES[default_helmet(look.outfit) as usize]) } else { HELMET_NAMES[look.helmet as usize].to_string() };
    let morph = look.morph(universe.0);
    let species = if look.species == 4 { format!("{} (UNKNOWN)", crate::alien::species_name(look.unknown_seed(universe.0))) } else { look.species_name().to_string() };
    let head = match morph.face {
        crate::sculpt::Face::None => "HUMAN".to_string(),
        f @ crate::sculpt::Face::Unknown(_) => format!("#{} {}", look.variant, f.describe().to_uppercase()),
        _ => format!("{} (RIGHT: UNKNOWN)", look.species_name()),
    };
    let arms = match (look.species, look.arms, morph.arms4) {
        (0, ..) => "TWO".to_string(),
        (_, 0, four) => format!("SPECIES ({})", if four { "FOUR" } else { "TWO" }),
        (_, _, four) => if four { "FOUR" } else { "TWO" }.to_string(),
    };
    let values = [
        body.label().to_string(),
        species,
        head,
        arms,
        player_outfit(look.outfit).0.to_string(),
        helmet,
        ARMOUR_NAMES[look.armour as usize].to_string(),
        BOOT_NAMES[look.boots as usize].to_string(),
        PALETTE[look.primary as usize].0.to_string(),
        PALETTE[look.secondary as usize].0.to_string(),
        PALETTE[look.plate as usize].0.to_string(),
        LIGHTS[look.lights as usize].0.to_string(),
    ];
    let mut s = String::from("OUTFITTER\n---------------------------------\n");
    for (i, (label, value)) in ROWS.iter().zip(values.iter()).enumerate() {
        let mark = if i == state.row { ">" } else { " " };
        s += &format!("{mark} {label:<13} < {value} >\n");
    }
    s += "\nMOUSE turn the view   WHEEL zoom\nUP/DOWN pick   LEFT/RIGHT change\nJ helmet on/off   I close";
    match panel.single_mut() {
        Ok((_, mut t)) => {
            if t.0 != s {
                t.0 = s;
            }
        }
        Err(_) => {
            commands.spawn((
                Panel,
                Text::new(s),
                TextFont { font_size: 15.0, ..default() },
                TextColor(Color::srgb(1.0, 0.72, 0.3)),
                BackgroundColor(Color::srgba(0.02, 0.02, 0.03, 0.82)),
                Node { position_type: PositionType::Absolute, left: Val::Px(24.0), top: Val::Px(220.0), padding: UiRect::all(Val::Px(14.0)), ..default() },
            ));
        }
    }
}
