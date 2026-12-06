//! A fighter's cockpit, from the pilot's seat: flying a fighter or a bomber
//! in first person you sit under its canopy, not in a little room looking
//! at a screen. The cabin round the seat is hidden; round you instead are
//! the dash (its screens lit), the canopy's bow and spine, the sills and
//! the headrest, and past them open space and your own wings.

use bevy::{light::NotShadowCaster, prelude::*};

use super::{kit::FleetAssets, Class, FleetEntry};
use crate::player::{Controls, Mode, Player, EYE_SEATED};

pub struct CanopyPlugin;

impl Plugin for CanopyPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, canopy);
    }
}

/// The cockpit built round a seat, and what of its deck it hid.
#[derive(Component)]
struct Canopy {
    deck: Entity,
    hidden: Vec<Entity>,
}

#[allow(clippy::too_many_arguments)]
fn canopy(
    mut commands: Commands,
    controls: Res<Controls>,
    fa: Option<Res<FleetAssets>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    player: Query<(Entity, &Player, &ChildOf)>,
    parents: Query<&ChildOf>,
    entries: Query<&FleetEntry>,
    kids: Query<&Children>,
    mut vis: Query<&mut Visibility>,
    built: Query<(Entity, &Canopy)>,
) {
    let Some(fa) = fa else { return };
    let Ok((pe, p, parent)) = player.single() else { return };
    let deck = parent.parent();
    // The craft: the deck's ship, if it's a fighter or a bomber.
    let ship = parents.get(deck).ok().map(|c| c.parent());
    let craft = ship.and_then(|v| entries.get(v).ok()).filter(|f| matches!(f.class, Class::Fighter | Class::Bomber));
    let want = (p.mode == Mode::Piloting && !controls.external && !controls.customize).then_some(craft).flatten();
    // Take down one that's no longer wanted (or is round another seat).
    for (e, c) in &built {
        if want.is_none() || c.deck != deck {
            for h in &c.hidden {
                if let Ok(mut v) = vis.get_mut(*h) {
                    *v = Visibility::Inherited;
                }
            }
            commands.entity(e).try_despawn();
        }
    }
    let Some(entry) = want else { return };
    if built.iter().any(|(_, c)| c.deck == deck) {
        return;
    }
    // Hide the cabin (everything on the deck but you), and the craft's own
    // hull round it: from in here you see the cockpit, not its shell.
    let mut hidden = Vec::new();
    for owner in [Some(deck), ship].into_iter().flatten() {
        let Ok(ch) = kids.get(owner) else { continue };
        for k in ch.iter() {
            if k == pe || k == deck {
                continue;
            }
            if let Ok(mut v) = vis.get_mut(k) {
                if *v != Visibility::Hidden {
                    *v = Visibility::Hidden;
                    hidden.push(k);
                }
            }
        }
    }
    let kit = fa.kit(entry.race);
    let at = p.seat;
    let e = EYE_SEATED;
    let frame = kit.hull_dark.clone();
    let trim = kit.metal.clone();
    let dash = kit.panel.clone();
    let glass = materials.add(StandardMaterial { base_color: Color::srgba(0.6, 0.75, 0.85, 0.05), perceptual_roughness: 0.05, reflectance: 0.5, alpha_mode: AlphaMode::Blend, double_sided: true, cull_mode: None, ..default() });
    let root = commands.spawn((Transform::from_translation(at), Visibility::Inherited, Canopy { deck, hidden }, ChildOf(deck))).id();
    let mut part = |mesh: Mesh, mat: &Handle<StandardMaterial>, t: Transform| {
        commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(mat.clone()), t, NotShadowCaster, ChildOf(root)));
    };
    let hull = kit.hull.clone();
    // The nose ahead of you, below your sight line, and the tub you sit in.
    part(Cone { radius: 0.62, height: 5.0 }.mesh().resolution(24).build(), &hull, Transform::from_xyz(0.0, e - 0.98, -3.6).with_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)).with_scale(Vec3::new(1.0, 1.0, 0.75)));
    part(Cylinder::new(0.74, 2.6).mesh().resolution(24).build(), &frame, Transform::from_xyz(0.0, e - 1.0, 0.0).with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)).with_scale(Vec3::new(1.05, 1.0, 0.75)));
    // Wing roots out to both sides, swept back, a running light at each tip.
    for s in [-1.0f32, 1.0] {
        part(Cuboid::new(3.6, 0.08, 1.6).into(), &hull, Transform::from_xyz(s * 2.4, e - 0.95, 1.2).with_rotation(Quat::from_rotation_y(s * 0.45)));
        part(Cuboid::new(3.0, 0.1, 0.12).into(), &frame, Transform::from_xyz(s * 2.3, e - 0.92, 0.55).with_rotation(Quat::from_rotation_y(s * 0.45)));
        part(Sphere::new(0.06).into(), if s < 0.0 { &kit.red } else { &kit.green }, Transform::from_xyz(s * 3.9, e - 0.93, 2.3));
    }
    // The dash: a cowl before you, just under your sight line, its screens
    // tilted up at you.
    part(Cuboid::new(1.3, 0.42, 0.7).into(), &dash, Transform::from_xyz(0.0, e - 0.5, -0.8));
    part(Cuboid::new(1.36, 0.06, 0.1).into(), &frame, Transform::from_xyz(0.0, e - 0.27, -1.12));
    for (i, x) in [-0.42f32, 0.0, 0.42].iter().enumerate() {
        let m = if i == 1 { &kit.screen2 } else { &kit.screen };
        part(Plane3d::new(Vec3::Y, Vec2::new(0.17, 0.13)).into(), m, Transform::from_xyz(*x, e - 0.285, -0.68).with_rotation(Quat::from_rotation_y(-x * 0.6) * Quat::from_rotation_x(0.5)));
    }
    // A stick and a throttle.
    part(Cylinder::new(0.02, 0.4).into(), &trim, Transform::from_xyz(0.0, e - 0.75, -0.42).with_rotation(Quat::from_rotation_x(-0.25)));
    part(Capsule3d::new(0.035, 0.07).into(), &frame, Transform::from_xyz(0.0, e - 0.55, -0.47));
    part(Cuboid::new(0.07, 0.12, 0.16).into(), &frame, Transform::from_xyz(-0.5, e - 0.5, -0.2));
    // Sills down both sides, the side consoles under them.
    for s in [-1.0f32, 1.0] {
        part(Cuboid::new(0.12, 0.08, 1.9).into(), &frame, Transform::from_xyz(s * 0.7, e - 0.34, 0.1));
        part(Cuboid::new(0.2, 0.3, 1.3).into(), &dash, Transform::from_xyz(s * 0.6, e - 0.5, 0.05));
        part(Plane3d::new(Vec3::Y, Vec2::new(0.07, 0.25)).into(), &kit.screen, Transform::from_xyz(s * 0.58, e - 0.345, -0.05).with_rotation(Quat::from_rotation_z(-s * 0.3)));
    }
    // The canopy: a bow frame ahead, the spine back over your head, a hoop
    // behind; glass between, hardly there.
    let bow = |r: f32| Torus { minor_radius: 0.035, major_radius: r }.mesh().major_resolution(48).minor_resolution(6).build();
    part(bow(0.72), &frame, Transform::from_xyz(0.0, e - 0.3, -0.95).with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2 - 0.5)).with_scale(Vec3::new(0.97, 1.0, 0.9)));
    part(bow(0.74), &frame, Transform::from_xyz(0.0, e - 0.34, 0.6).with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)).with_scale(Vec3::new(0.95, 1.0, 0.95)));
    part(Sphere::new(1.0).mesh().uv(32, 16).into(), &glass, Transform::from_xyz(0.0, e - 0.34, -0.25).with_scale(Vec3::new(0.72, 0.95, 1.35)));
    // The seat back and headrest, behind you.
    part(Cuboid::new(0.5, 0.95, 0.14).into(), &frame, Transform::from_xyz(0.0, e - 0.3, 0.42));
    let _ = trim;
}
