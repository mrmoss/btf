//! Jump gates. Each gate has a mate; fly through one and you come out of the
//! other, tens of kilometres away, with your speed carried through. The
//! vortex only spins up when a ship comes near.

use bevy::{light::NotShadowCaster, prelude::*};

use crate::{
    ship::{Blinker, HullClass, Ship, ShipSim, Spin},
    textures,
};

pub struct GatePlugin;

impl Plugin for GatePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<JumpFlash>()
            .add_systems(Startup, spawn_gates.after(crate::ship::spawn_ship))
            .add_systems(Update, (gate_transit.after(ShipSim), fade_flash));
    }
}

#[derive(Component)]
pub struct Gate {
    pub mate: Entity,
    pub radius: f32,
    /// 0 = dormant, 1 = vortex fully open.
    pub open: f32,
    /// Each ship's signed distance from the gate plane last frame.
    prev_z: std::collections::HashMap<Entity, f32>,
    vortex: Vec<(Entity, Handle<StandardMaterial>)>,
}

/// Brightness of the white-out after a jump, read by the HUD.
#[derive(Resource, Default)]
pub struct JumpFlash(pub f32);

const OPEN_RANGE: f32 = 2500.0;
const VORTEX_COLOR: LinearRgba = LinearRgba::rgb(1.6, 3.2, 5.0);

/// Gate positions. The far one sits out near the gas giant.
pub fn gate_transforms() -> [Transform; 2] {
    let planet = Vec3::new(-55_000.0, -14_000.0, -110_000.0);
    [
        Transform::from_xyz(700.0, 60.0, -1100.0).looking_at(Vec3::new(0.0, 0.0, 0.0), Vec3::Y),
        Transform::from_xyz(-20_000.0, 3_000.0, -40_000.0).looking_at(planet, Vec3::Y),
    ]
}

fn spawn_gates(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mats: Res<crate::ship::Mats>,
) {
    let vortex_tex = images.add(textures::vortex_texture(3));
    let frame = materials.add(StandardMaterial {
        // Plated with the corridor kit's steel panels.
        base_color: Color::srgb(0.62, 0.62, 0.64),
        base_color_texture: Some(mats.kit.get(1).map(|k| k.0.clone()).unwrap_or(mats.panel_albedo.clone())),
        normal_map_texture: Some(mats.kit.get(1).map(|k| k.1.clone()).unwrap_or(mats.panel_normal.clone())),
        metallic: 0.5,
        perceptual_roughness: 0.5,
        ..default()
    });
    let dark = mats.trim.clone();
    let emitter = materials.add(StandardMaterial {
        base_color: Color::BLACK,
        emissive: LinearRgba::rgb(2.0, 5.0, 9.0),
        ..default()
    });
    let red = mats.red_light.clone();

    let radius = 90.0;
    let ring = meshes.add(Torus { minor_radius: 7.0, major_radius: radius + 8.0 }.mesh().major_resolution(96).minor_resolution(12).build());
    let inner = meshes.add(Torus { minor_radius: 2.0, major_radius: radius + 1.0 }.mesh().major_resolution(96).minor_resolution(8).build());
    let pylon = meshes.add(Cuboid::new(10.0, 26.0, 18.0));
    let pylon_face = meshes.add(Cuboid::new(4.0, 18.0, 18.6));
    let disc = meshes.add(Circle::new(radius).mesh().resolution(64).build());
    let lamp = meshes.add(Sphere::new(1.5).mesh().uv(8, 6));
    let rot_z = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);

    let names = ["GATE ALPHA", "GATE BETA"];
    let tfs = gate_transforms();
    let ids: Vec<Entity> = tfs.iter().map(|_| commands.spawn_empty().id()).collect();
    for (i, tf) in tfs.into_iter().enumerate() {
        let root = ids[i];
        let mut vortex = Vec::new();
        commands.entity(root).insert((
            Name::new(names[i]),
            tf,
            Visibility::default(),
            crate::map::Poi::new(names[i], Color::srgb(0.55, 0.8, 1.0)),
        ));
        let child = |commands: &mut Commands, mesh: &Handle<Mesh>, mat: &Handle<StandardMaterial>, t: Transform| {
            commands.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(mat.clone()), t, ChildOf(root))).id()
        };
        child(&mut commands, &ring, &frame, Transform::from_rotation(rot_z));
        commands.spawn((Transform::from_rotation(rot_z), crate::physics::Collider { shape: crate::physics::Shape::Torus { major: radius + 8.0, minor: 8.0 }, owner: root }, ChildOf(root)));
        let e = child(&mut commands, &inner, &emitter, Transform::from_rotation(rot_z));
        commands.entity(e).insert(NotShadowCaster);
        // Eight emitter pylons around the rim, alternately long and short.
        for k in 0..8 {
            let a = k as f32 / 8.0 * std::f32::consts::TAU;
            let r = radius + 16.0 + if k % 2 == 0 { 6.0 } else { 0.0 };
            let place = Transform::from_xyz(a.cos() * r, a.sin() * r, 0.0).with_rotation(Quat::from_rotation_z(a - std::f32::consts::FRAC_PI_2));
            child(&mut commands, &pylon, &dark, place);
            let e = child(&mut commands, &pylon_face, &emitter, place.with_translation(place.translation * 0.985));
            commands.entity(e).insert(NotShadowCaster);
            let tip = place.translation.normalize() * (r + 15.0);
            let e = child(&mut commands, &lamp, &red, Transform::from_translation(tip));
            commands.entity(e).insert((NotShadowCaster, Blinker { period: 1.6, phase: k as f32 * 0.2, duty: 0.2 }));
        }
        // Two counter-rotating vortex layers, seen from both sides.
        for (layer, spin) in [(0, 0.6f32), (1, -0.35)] {
            let mat = materials.add(StandardMaterial {
                base_color: Color::BLACK,
                base_color_texture: Some(vortex_tex.clone()),
                alpha_mode: AlphaMode::Add,
                unlit: true,
                double_sided: true,
                cull_mode: None,
                ..default()
            });
            let e = commands
                .spawn((
                    Mesh3d(disc.clone()),
                    MeshMaterial3d(mat.clone()),
                    Transform::from_xyz(0.0, 0.0, layer as f32 * 0.5).with_scale(Vec3::splat(0.001)),
                    Spin(Vec3::Z * spin),
                    NotShadowCaster,
                    ChildOf(root),
                ))
                .id();
            vortex.push((e, mat));
        }
        commands.entity(root).insert(Gate {
            mate: ids[1 - i],
            radius,
            open: 0.0,
            prev_z: default(),
            vortex,
        });
    }
}

/// Opens gates near any free-flying ship and carries ships through. The
/// white-out only plays if you're aboard.
#[allow(clippy::type_complexity)]
fn gate_transit(
    time: Res<Time>,
    mut flash: ResMut<JumpFlash>,
    mut sfx: ResMut<crate::audio::SfxQueue>,
    player: Single<&GlobalTransform, With<crate::player::Player>>,
    mut ships: Query<(Entity, &mut Ship, &mut Transform), (With<HullClass>, Without<Gate>)>,
    mut gates: Query<(Entity, &mut Gate, &Transform)>,
    mut vortex_tf: Query<&mut Transform, (Without<Gate>, Without<HullClass>)>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let dt = time.delta_secs();
    let mut jumps: Vec<(Entity, Entity, Vec3, Quat)> = Vec::new();

    for (gate_e, mut gate, gtf) in &mut gates {
        let mut nearest = f32::MAX;
        for (ship_e, ship, stf) in &ships {
            if ship.docked {
                gate.prev_z.remove(&ship_e);
                continue;
            }
            let local = gtf.rotation.inverse() * (stf.translation - gtf.translation);
            nearest = nearest.min(local.length());
            let prev = gate.prev_z.insert(ship_e, local.z);
            let crossed = prev.is_some_and(|pz| pz.signum() != local.z.signum() && (pz - local.z).abs() < 300.0)
                && local.truncate().length() < gate.radius
                && gate.open > 0.8;
            if crossed {
                jumps.push((ship_e, gate_e, local, gtf.rotation));
            }
        }
        let target = if nearest < OPEN_RANGE { 1.0 } else { 0.0 };
        gate.open += (target - gate.open).clamp(-dt * 0.4, dt * 0.4);
        let k = gate.open * gate.open * (3.0 - 2.0 * gate.open);
        for (ve, mat) in &gate.vortex {
            if let Ok(mut t) = vortex_tf.get_mut(*ve) {
                t.scale = Vec3::splat(k.max(0.001));
            }
            if let Some(m) = materials.get_mut(mat) {
                m.base_color = Color::from(VORTEX_COLOR * k);
            }
        }
    }

    for (ship_e, from_e, local, from_rot) in jumps {
        let Ok((_, gate, _)) = gates.get(from_e) else { continue };
        let mate = gate.mate;
        let Ok((_, mut mate_gate, mate_tf)) = gates.get_mut(mate) else { continue };
        let Ok((_, mut ship, mut stf)) = ships.get_mut(ship_e) else { continue };
        // Through one side, out of the other: flip 180 degrees about the gate's up axis.
        let flip = Quat::from_rotation_y(std::f32::consts::PI);
        let map = mate_tf.rotation * flip * from_rot.inverse();
        let mut out = flip * local;
        let exit_dir = (flip * (from_rot.inverse() * ship.vel)).z.signum();
        out.z = exit_dir * 40.0;
        let before = stf.translation;
        stf.translation = mate_tf.translation + mate_tf.rotation * out;
        stf.rotation = (map * stf.rotation).normalize();
        ship.vel = map * ship.vel;
        ship.ang_vel = Vec3::ZERO;
        mate_gate.prev_z.insert(ship_e, out.z);
        mate_gate.open = 1.0;
        if player.translation().distance(before) < 60.0 {
            flash.0 = 1.0;
            sfx.play(crate::audio::Sfx::Gate, player.translation(), 1.0);
        }
    }
}

fn fade_flash(time: Res<Time>, mut flash: ResMut<JumpFlash>) {
    flash.0 = (flash.0 - time.delta_secs() * 0.7).max(0.0);
}
