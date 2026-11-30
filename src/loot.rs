//! Things worth picking up (F when close): the colonists' heavy carbine and
//! medkits, and from the derelict an alien relic weapon and glyph-stones.

use bevy::{light::NotShadowCaster, prelude::*};

use crate::{gear::Scannable, ship::Spin};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LootKind {
    Carbine,
    Medkit,
    Relic,
    Glyph,
}

#[derive(Component)]
pub struct Loot {
    pub kind: LootKind,
    pub label: &'static str,
}

impl LootKind {
    pub fn label(self) -> &'static str {
        match self {
            LootKind::Carbine => "TAKE HEAVY CARBINE",
            LootKind::Medkit => "TAKE MEDKIT",
            LootKind::Relic => "TAKE THE RELIC",
            LootKind::Glyph => "TAKE GLYPH-STONE",
        }
    }
}

/// Spawns a pickup at `pos` in `parent`'s frame.
pub fn spawn_loot(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    parent: Entity,
    pos: Vec3,
    yaw: f32,
    kind: LootKind,
) -> Entity {
    let root = commands
        .spawn((
            Loot { kind, label: kind.label() },
            Transform::from_translation(pos).with_rotation(Quat::from_rotation_y(yaw)),
            Visibility::default(),
            ChildOf(parent),
        ))
        .id();
    let mut m = |c: Color, metal: f32, rough: f32, glow: LinearRgba| {
        materials.add(StandardMaterial { base_color: c, metallic: metal, perceptual_roughness: rough, emissive: glow, ..default() })
    };
    let mut part = |commands: &mut Commands, mesh: Mesh, mat: Handle<StandardMaterial>, t: Transform| {
        commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(mat), t, NotShadowCaster, ChildOf(root)));
    };
    match kind {
        LootKind::Carbine => {
            let dark = m(Color::srgb(0.08, 0.08, 0.09), 0.7, 0.4, LinearRgba::BLACK);
            let grey = m(Color::srgb(0.3, 0.3, 0.32), 0.7, 0.4, LinearRgba::BLACK);
            part(commands, Cuboid::new(0.07, 0.1, 0.55).into(), dark.clone(), Transform::default());
            part(commands, Cylinder::new(0.02, 0.45).into(), grey.clone(), Transform::from_xyz(0.0, 0.02, -0.48).with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)));
            part(commands, Cuboid::new(0.05, 0.16, 0.06).into(), grey, Transform::from_xyz(0.0, -0.11, 0.12));
            commands.entity(root).insert(Scannable::new("M-7 HEAVY CARBINE", "Colony security issue. Full auto, armour-piercing. Someone died reaching for this.", 0.6));
        }
        LootKind::Medkit => {
            let white = m(Color::srgb(0.85, 0.85, 0.82), 0.1, 0.5, LinearRgba::BLACK);
            let red = m(Color::srgb(0.8, 0.05, 0.05), 0.1, 0.5, LinearRgba::rgb(0.4, 0.0, 0.0));
            part(commands, Cuboid::new(0.35, 0.18, 0.25).into(), white, Transform::from_xyz(0.0, 0.09, 0.0));
            part(commands, Cuboid::new(0.2, 0.01, 0.06).into(), red.clone(), Transform::from_xyz(0.0, 0.185, 0.0));
            part(commands, Cuboid::new(0.06, 0.01, 0.2).into(), red, Transform::from_xyz(0.0, 0.185, 0.0));
        }
        LootKind::Relic => {
            let bone = m(Color::srgb(0.62, 0.6, 0.52), 0.3, 0.3, LinearRgba::BLACK);
            let core = m(Color::BLACK, 0.0, 0.2, LinearRgba::rgb(0.3, 2.5, 2.0));
            // A ribbed, organic grip around a glowing core: not made for hands.
            part(commands, Capsule3d::new(0.06, 0.5).into(), bone.clone(), Transform::from_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)));
            for k in 0..6 {
                part(commands, Torus::new(0.06, 0.09).into(), bone.clone(), Transform::from_xyz(0.0, 0.0, -0.25 + k as f32 * 0.1).with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)));
            }
            part(commands, Sphere::new(0.055).into(), core, Transform::from_xyz(0.0, 0.0, -0.33));
            commands.entity(root).insert((
                Spin(Vec3::Y * 0.4),
                Scannable::new("RELIC", "Grown, not built. Fires dense crystalline slugs it seems to make itself. Warm to the touch.", 0.6),
            ));
            commands.spawn((PointLight { color: Color::srgb(0.3, 1.0, 0.85), intensity: 8_000.0, range: 8.0, ..default() }, Transform::default(), ChildOf(root)));
        }
        LootKind::Glyph => {
            let stone = m(Color::srgb(0.12, 0.12, 0.13), 0.6, 0.15, LinearRgba::BLACK);
            let glow = m(Color::BLACK, 0.0, 0.3, LinearRgba::rgb(0.2, 1.6, 1.4));
            part(commands, crate::meshes::shard().scaled_by(Vec3::splat(0.14)), stone, Transform::from_xyz(0.0, 0.25, 0.0));
            part(commands, Torus::new(0.07, 0.085).into(), glow, Transform::from_xyz(0.0, 0.25, 0.0));
            commands.entity(root).insert((
                Spin(Vec3::Y * 0.6),
                Scannable::new("GLYPH-STONE", "A palm-sized shard etched with the same marks as the walls. Hum audible through the suit.", 0.4),
            ));
        }
    }
    root
}
