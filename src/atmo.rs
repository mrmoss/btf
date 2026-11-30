//! Atmospheres: a glowing shell you can see from space (brightest at the
//! planet's edge), and entry heat when you hit the air too fast: a plasma
//! sheath building around the ship, a hot glow, buffeting drag.

use bevy::{light::NotShadowCaster, prelude::*, render::render_resource::AsBindGroup, shader::ShaderRef};

pub struct AtmoPlugin;

impl Plugin for AtmoPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(MaterialPlugin::<AtmoMaterial>::default())
            .add_systems(PostStartup, add_shells)
            .add_systems(Update, entry_heat.after(crate::ship::ShipSim));
    }
}

#[derive(Asset, TypePath, AsBindGroup, Clone)]
pub struct AtmoMaterial {
    #[uniform(0)]
    pub color: LinearRgba,
}

impl Material for AtmoMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/atmosphere.wgsl".into()
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Add
    }
}

/// A world with air: its colour and how high it reaches (m above sea level).
#[derive(Component, Clone, Copy)]
pub struct Atmosphere {
    pub height: f32,
}

fn add_shells(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut atmos: ResMut<Assets<AtmoMaterial>>,
    worlds: Query<(Entity, &crate::moon::Surface, Has<crate::moon::JungleMoon>)>,
) {
    for (e, s, moon) in &worlds {
        let (color, height) = match (moon, s.world) {
            (true, _) => (LinearRgba::new(0.35, 0.6, 1.0, 1.4), 220.0),
            (_, 2) => (LinearRgba::new(1.0, 0.45, 0.15, 1.2), 260.0),
            (_, 3) => (LinearRgba::new(0.95, 0.75, 0.5, 0.7), 300.0),
            _ => continue, // Rime: airless.
        };
        let base = if moon { crate::moon::R } else { s.radius + crate::worlds::DEPTH };
        commands.entity(e).insert(Atmosphere { height });
        commands.spawn((
            Mesh3d(meshes.add(Sphere::new(base + height).mesh().uv(96, 48))),
            MeshMaterial3d(atmos.add(AtmoMaterial { color })),
            Transform::default(),
            NotShadowCaster,
            ChildOf(e),
        ));
    }
}

/// The glow around a ship hitting the air too fast.
#[derive(Component)]
struct Sheath;

#[allow(clippy::too_many_arguments)]
fn entry_heat(
    mut commands: Commands,
    time: Res<Time>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    you: Res<crate::law::PlayerVessel>,
    worlds: Query<(&GlobalTransform, &crate::moon::Surface, &Atmosphere)>,
    mut ships: Query<(&mut crate::ship::Ship, &GlobalTransform, Option<&Children>)>,
    mut sheaths: Query<(Entity, &mut Transform, &MeshMaterial3d<StandardMaterial>, &mut PointLight), With<Sheath>>,
    mut mat: Local<Option<Handle<StandardMaterial>>>,
) {
    let dt = time.delta_secs();
    let Some((ship_e, pos, vel)) = you.0 else {
        for (e, ..) in &sheaths {
            commands.entity(e).despawn();
        }
        return;
    };
    // How deep into air are we (0 = out of it, 1 = at the ground)?
    let mut density = 0.0f32;
    for (gt, s, a) in &worlds {
        let local = gt.affine().inverse().transform_point3(pos);
        let ground = crate::planet::surface_radius_on(s.world, local).max(s.radius);
        let alt = local.length() - ground;
        density = density.max((1.0 - alt / a.height).clamp(0.0, 1.0));
    }
    let speed = vel.length();
    let heat = density.sqrt() * ((speed - 60.0) / 180.0).clamp(0.0, 1.0);
    let Ok((mut ship, sgt, kids)) = ships.get_mut(ship_e) else { return };
    // Air drag: real, and stronger the deeper and faster you go.
    if density > 0.0 && !ship.docked {
        let v = ship.vel;
        ship.vel -= v * (density * 0.25 * dt).min(0.5);
    }
    let existing = kids.and_then(|k| k.iter().find(|c| sheaths.contains(*c)));
    if heat <= 0.01 {
        if let Some(s) = existing {
            commands.entity(s).despawn();
        }
        return;
    }
    let m = mat
        .get_or_insert_with(|| materials.add(StandardMaterial { base_color: Color::srgba(1.0, 0.5, 0.2, 0.6), emissive: LinearRgba::BLACK, alpha_mode: AlphaMode::Add, unlit: true, ..default() }))
        .clone();
    // The sheath sits ahead of the ship along its direction of travel, a
    // flattened cone of plasma that grows with the heat.
    let dir_local = sgt.rotation().inverse() * vel.normalize_or(Vec3::NEG_Z);
    let t = Transform::from_translation(dir_local * 6.0).with_rotation(Quat::from_rotation_arc(Vec3::NEG_Y, dir_local)).with_scale(Vec3::new(1.0 + heat * 2.0, 1.0 + heat * 3.0, 1.0 + heat * 2.0));
    match existing.and_then(|s| sheaths.get_mut(s).ok()) {
        Some((_, mut tf, mh, mut light)) => {
            *tf = t;
            light.intensity = heat * 4.0e7;
            if let Some(mm) = materials.get_mut(&mh.0) {
                let flicker = 0.85 + (time.elapsed_secs() * 31.0).sin() * 0.15;
                mm.emissive = LinearRgba::rgb(30.0, 10.0, 2.5) * heat * flicker;
            }
        }
        None => {
            commands.spawn((
                Sheath,
                Mesh3d(meshes.add(Cone { radius: 9.0, height: 14.0 })),
                MeshMaterial3d(m),
                PointLight { color: Color::srgb(1.0, 0.55, 0.2), intensity: 0.0, range: 120.0, ..default() },
                t,
                NotShadowCaster,
                ChildOf(ship_e),
            ));
        }
    }
}
