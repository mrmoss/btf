//! The outfitter (I): mix and match what you wear and see it on you. Up/down
//! picks a line, left/right changes it; the mouse turns the camera round you.

use bevy::prelude::*;

use crate::{
    clothes::{default_helmet, player_outfit, ARMOUR_NAMES, BOOT_NAMES, HELMET_NAMES, LIGHTS, PALETTE, PLAYER_OUTFITS},
    player::{BodyType, Controls, ForceBody, Mode, Player, PlayerLook, ALIEN_SKIN, HAIR_COLOURS, HUMAN_SKIN},
};

pub struct CustomizePlugin;

impl Plugin for CustomizePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Outfitter>().add_systems(Update, (outfitter.before(crate::player::PlayerSet), studio));
    }
}

#[derive(Resource, Default)]
struct Outfitter {
    row: usize,
}

#[derive(Component)]
struct Panel;

const ROWS: [&str; 13] = ["BODY", "SPECIES", "ARMS", "SKIN", "HAIR", "OUTFIT", "HELMET", "ARMOUR", "BOOTS", "MAIN COLOUR", "TRIM COLOUR", "PLATE COLOUR", "LIGHTS"];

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
    mut opened: Local<bool>,
) {
    let Some(mut look) = look else { return };
    if keys.just_pressed(KeyCode::KeyI) && !controls.scripted && (controls.customize || player.mode == Mode::Walking) {
        controls.customize = !controls.customize;
        if controls.customize {
            controls.external = true;
            controls.studio_yaw = player.body_yaw - player.yaw + std::f32::consts::PI;
            // (It replaces the explorer's blueprint, if that's up.)
            controls.close_blueprint = controls.blueprint;
        }
    }
    if std::env::var_os("BTF_OUTFITTER").is_some() && !controls.customize && !*opened && time.elapsed_secs() > 2.0 {
        *opened = true;
        controls.customize = true;
        controls.external = true;
        controls.studio_yaw = player.body_yaw - player.yaw + std::f32::consts::PI;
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
            1 => {
                // (4 was an uncatalogued species: no more.)
                look.species = cycle(look.species, 7);
                if look.species == 4 {
                    look.species = cycle(look.species, 7);
                }
                // (People and other species have different skin choices.)
                look.skin = 0;
            }
            2 => {
                if look.species != 0 {
                    look.arms = cycle(look.arms, 3);
                }
            }
            3 => look.skin = cycle(look.skin, if look.species == 0 { HUMAN_SKIN.len() } else { ALIEN_SKIN.len() }),
            4 => {
                // (Only people have hair.)
                if look.species == 0 {
                    look.hair = cycle(look.hair, HAIR_COLOURS.len());
                }
            }
            5 => look.outfit = cycle(look.outfit, PLAYER_OUTFITS),
            6 => look.helmet = cycle(look.helmet, HELMET_NAMES.len()),
            7 => look.armour = cycle(look.armour, ARMOUR_NAMES.len()),
            8 => look.boots = cycle(look.boots, BOOT_NAMES.len()),
            9 => look.primary = cycle(look.primary, PALETTE.len()),
            10 => look.secondary = cycle(look.secondary, PALETTE.len()),
            11 => look.plate = cycle(look.plate, PALETTE.len()),
            _ => look.lights = cycle(look.lights, LIGHTS.len()),
        }
    }
    let helmet = if look.helmet == 0 { format!("{} ({})", HELMET_NAMES[0], HELMET_NAMES[default_helmet(look.outfit) as usize]) } else { HELMET_NAMES[look.helmet as usize].to_string() };
    let morph = look.morph(universe.0);
    let species = look.species_name().to_string();
    let arms = match (look.species, look.arms, morph.arms4) {
        (0, ..) => "TWO".to_string(),
        (_, 0, four) => format!("SPECIES ({})", if four { "FOUR" } else { "TWO" }),
        (_, _, four) => if four { "FOUR" } else { "TWO" }.to_string(),
    };
    let values = [
        body.label().to_string(),
        species,
        arms,
        if look.species == 0 { HUMAN_SKIN[look.skin as usize % HUMAN_SKIN.len()].0 } else { ALIEN_SKIN[look.skin as usize % ALIEN_SKIN.len()].0 }.to_string(),
        if look.species == 0 { HAIR_COLOURS[look.hair as usize % HAIR_COLOURS.len()].0 } else { "NONE" }.to_string(),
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

/// The studio's own lights and backdrop (gone when the outfitter closes).
#[derive(Component)]
struct StudioPart;

/// The studio sees only layer 1: you (your meshes are put on it too), its
/// backdrop and its lights. The ship goes away while you look yourself over.
const STUDIO: usize = 1;

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn studio(
    mut commands: Commands,
    controls: Res<Controls>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    player: Single<Entity, With<Player>>,
    parts: Query<Entity, With<StudioPart>>,
    mut anchor: Local<Option<Entity>>,
    cams: Query<(Entity, Has<bevy::camera::visibility::RenderLayers>), With<crate::player::PlayerCamera>>,
    children: Query<&Children>,
    unlayered: Query<(), (With<Mesh3d>, Without<bevy::camera::visibility::RenderLayers>)>,
    guests: Query<Entity, With<StudioGuest>>,
    mut skybox: Query<&mut bevy::core_pipeline::Skybox, With<crate::player::PlayerCamera>>,
) {
    use bevy::camera::visibility::RenderLayers;
    let me = *player;
    if !controls.customize {
        if anchor.is_some() {
            for e in &parts {
                commands.entity(e).try_despawn();
            }
            *anchor = None;
            for (cam, _) in &cams {
                commands.entity(cam).try_remove::<RenderLayers>();
            }
            for mut sky in &mut skybox {
                sky.brightness = 900.0;
            }
        }
        return;
    }
    // You, on both layers (what you're wearing arrives as it loads).
    for e in guests.iter().flat_map(|g| children.iter_descendants(g)).chain(children.iter_descendants(me)).collect::<Vec<_>>() {
        if unlayered.contains(e) {
            commands.entity(e).try_insert(RenderLayers::from_layers(&[0, STUDIO]));
        }
    }
    for (cam, layered) in &cams {
        if !layered {
            commands.entity(cam).try_insert(RenderLayers::layer(STUDIO));
        }
    }
    for mut sky in &mut skybox {
        sky.brightness = 0.0;
    }
    // The lights turn with the camera, so you're always lit from where
    // you're looked at: a warm key to one side, a cool fill to the other,
    // and a hard rim from behind to pick out the silhouette.
    let yaw = controls.studio_yaw + controls.spin;
    if let Some(a) = *anchor {
        commands.entity(a).try_insert(Transform::from_rotation(Quat::from_rotation_y(yaw)));
        return;
    }
    let layer = RenderLayers::layer(STUDIO);
    let a = commands.spawn((StudioPart, Transform::from_rotation(Quat::from_rotation_y(yaw)), Visibility::default(), ChildOf(me))).id();
    *anchor = Some(a);
    let spot = |c: Color, lm: f32, at: Vec3, shadows: bool| {
        (
            StudioPart,
            SpotLight { color: c, intensity: lm, range: 14.0, radius: 0.4, shadows_enabled: shadows, outer_angle: 0.75, inner_angle: 0.35, ..default() },
            Transform::from_translation(at).looking_at(Vec3::new(0.0, 1.1, 0.0), Vec3::Y),
            layer.clone(),
            ChildOf(a),
        )
    };
    commands.spawn(spot(Color::srgb(1.0, 0.9, 0.78), 900_000.0, Vec3::new(2.2, 2.9, 2.4), true));
    commands.spawn(spot(Color::srgb(0.7, 0.8, 1.0), 260_000.0, Vec3::new(-2.6, 1.6, 2.0), false));
    commands.spawn(spot(Color::srgb(0.85, 0.95, 1.0), 1_100_000.0, Vec3::new(-0.6, 2.6, -2.6), false));
    commands.spawn(spot(Color::srgb(1.0, 0.75, 0.5), 500_000.0, Vec3::new(1.8, 2.0, -2.4), false));
    // A floor to stand on and a soft backdrop all round.
    let floor = materials.add(StandardMaterial { base_color: Color::srgb(0.16, 0.17, 0.19), perceptual_roughness: 0.55, metallic: 0.1, ..default() });
    commands.spawn((StudioPart, Mesh3d(meshes.add(Cylinder::new(1.6, 0.06))), MeshMaterial3d(floor), Transform::from_xyz(0.0, -0.03, 0.0), layer.clone(), ChildOf(me)));
    let ring = materials.add(StandardMaterial { base_color: Color::srgb(0.9, 0.55, 0.2), emissive: LinearRgba::rgb(3.0, 1.4, 0.4), unlit: true, ..default() });
    commands.spawn((StudioPart, Mesh3d(meshes.add(Torus::new(1.58, 1.62))), MeshMaterial3d(ring), Transform::from_xyz(0.0, 0.005, 0.0), layer.clone(), ChildOf(me)));
    let mut back = Mesh::from(Sphere::new(40.0).mesh().uv(48, 24));
    // (Darker below the horizon, a faint glow above it.)
    if let Some(bevy::mesh::VertexAttributeValues::Float32x3(pos)) = back.attribute(Mesh::ATTRIBUTE_POSITION).cloned() {
        let cols: Vec<[f32; 4]> = pos.iter().map(|p| {
            let k = (p[1] / 40.0 * 0.5 + 0.5).clamp(0.0, 1.0);
            let c = Vec3::new(0.012, 0.014, 0.02).lerp(Vec3::new(0.06, 0.075, 0.1), k.powf(0.8));
            [c.x, c.y, c.z, 1.0]
        }).collect();
        back.insert_attribute(Mesh::ATTRIBUTE_COLOR, cols);
    }
    let bmat = materials.add(StandardMaterial { base_color: Color::WHITE, unlit: true, cull_mode: None, ..default() });
    commands.spawn((StudioPart, Mesh3d(meshes.add(back)), MeshMaterial3d(bmat), Transform::from_xyz(0.0, 1.0, 0.0), layer.clone(), bevy::light::NotShadowCaster, ChildOf(me)));
}

/// Someone shown in the studio beside you (a test lineup).
#[derive(Component)]
pub struct StudioGuest;
