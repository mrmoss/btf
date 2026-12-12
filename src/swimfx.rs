//! What swimming looks and sounds like: a splash as you go in (or come up
//! hard), strokes heard as you swim along the surface, and under the water
//! a breath of bubbles now and then that rises to the surface and bursts.
//! The same for other players (from what their games say they're doing).

use bevy::{light::NotShadowCaster, prelude::*};

use crate::{
    audio::{Sfx, SfxQueue},
    player::{Mimic, Player, PlayerSet},
    ship::Deck,
};

pub struct SwimFxPlugin;

impl Plugin for SwimFxPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup).add_systems(Update, (swimmers, rise_bubbles, fly_spray, spread_rings).chain().after(PlayerSet));
    }
}

#[derive(Resource)]
struct SwimAssets {
    bead: Handle<Mesh>,
    ring: Handle<Mesh>,
    bubble: Handle<StandardMaterial>,
    spray: Handle<StandardMaterial>,
    foam: Handle<StandardMaterial>,
}

fn setup(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>) {
    commands.insert_resource(SwimAssets {
        bead: meshes.add(Sphere::new(1.0).mesh().ico(1).unwrap()),
        ring: meshes.add(Annulus::new(0.8, 1.0).mesh().resolution(32)),
        // Silvery, catching the light: an air bubble seen from under water.
        bubble: materials.add(StandardMaterial {
            base_color: Color::srgba(0.85, 0.95, 1.0, 0.55),
            emissive: LinearRgba::rgb(0.15, 0.2, 0.22),
            perceptual_roughness: 0.05,
            reflectance: 0.9,
            alpha_mode: AlphaMode::Blend,
            ..default()
        }),
        spray: materials.add(StandardMaterial { base_color: Color::srgba(0.92, 0.97, 1.0, 0.8), perceptual_roughness: 0.2, alpha_mode: AlphaMode::Blend, ..default() }),
        foam: materials.add(StandardMaterial {
            base_color: Color::srgba(0.95, 0.98, 1.0, 0.6),
            perceptual_roughness: 0.6,
            alpha_mode: AlphaMode::Blend,
            unlit: true,
            double_sided: true,
            cull_mode: None,
            ..default()
        }),
    });
}

/// A bubble rising (deck frame): speed, wobble phase, where it bursts.
#[derive(Component)]
struct Bubble {
    rise: f32,
    phase: f32,
    top: f32,
    life: f32,
}

/// A drop of spray thrown up by a splash (deck frame).
#[derive(Component)]
struct Spray {
    vel: Vec3,
    life: f32,
    sea: f32,
}

/// A ring of foam spreading on the surface.
#[derive(Component)]
struct Foam {
    t: f32,
    life: f32,
    size: f32,
}

/// What each swimmer was doing last frame: (in the water, head under,
/// time to the next breath out, the next stroke).
#[derive(Default, Clone, Copy)]
struct Was {
    swim: bool,
    under: bool,
    breath: f32,
    stroke: f32,
    pos: Vec3,
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn swimmers(
    mut commands: Commands,
    time: Res<Time>,
    a: Option<Res<SwimAssets>>,
    mut sfx: ResMut<SfxQueue>,
    player: Query<(Entity, &Player, &Transform, &ChildOf)>,
    others: Query<(Entity, &Mimic, &GlobalTransform), Without<Player>>,
    decks: Query<(Entity, &Deck, &GlobalTransform)>,
    mut was: Local<std::collections::HashMap<Entity, Was>>,
) {
    let Some(a) = a else { return };
    let dt = time.delta_secs().max(1e-4);
    let t = time.elapsed_secs();
    let mut seen = Vec::new();
    // You: from your own state, in your deck's frame.
    for (e, p, tf, parent) in &player {
        let Ok((_, deck, gt)) = decks.get(parent.parent()) else { continue };
        let Some(sea) = deck.ground.as_ref().and_then(|g| g.sea_y(tf.translation.xz())) else {
            was.remove(&e);
            continue;
        };
        let swim = p.swim > 0.5 && p.mode == crate::player::Mode::Walking;
        let head = tf.translation + Vec3::Y * 1.55;
        let w = was.entry(e).or_default();
        let vel = (tf.translation - w.pos) / dt;
        w.pos = tf.translation;
        seen.push(e);
        effects(&mut commands, &a, &mut sfx, parent.parent(), gt, w, swim, p.under, head, sea, vel, t, dt, true);
    }
    // Other players: on whichever ground they're over (sea level from it).
    for (e, m, gt) in &others {
        let at = gt.translation();
        let found = decks.iter().find_map(|(de, d, dg)| {
            let g = d.ground.as_ref()?;
            let l = dg.affine().inverse().transform_point3(at);
            if !d.on_floor(l.xz()) {
                return None;
            }
            g.sea_y(l.xz()).map(|s| (de, dg, l, s))
        });
        let Some((de, dg, local, sea)) = found else {
            was.remove(&e);
            continue;
        };
        let w = was.entry(e).or_default();
        let vel = (local - w.pos) / dt;
        w.pos = local;
        seen.push(e);
        let head = local + Vec3::Y * 1.55;
        let under = m.swim && head.y < sea - 0.2;
        effects(&mut commands, &a, &mut sfx, de, dg, w, m.swim, under, head, sea, vel, t, dt, false);
    }
    was.retain(|e, _| seen.contains(e));
}

/// One swimmer's splashes, strokes and bubbles (deck-local points).
#[allow(clippy::too_many_arguments)]
fn effects(commands: &mut Commands, a: &SwimAssets, sfx: &mut SfxQueue, deck: Entity, gt: &GlobalTransform, w: &mut Was, swim: bool, under: bool, head: Vec3, sea: f32, vel: Vec3, t: f32, dt: f32, ours: bool) {
    let world = |p: Vec3| gt.transform_point(p);
    let parent = |c: &mut EntityCommands| {
        c.insert(ChildOf(deck));
    };
    let place = |p: Vec3| p;
    let surface = Vec3::new(head.x, sea, head.z);
    // In: a splash, bigger the harder you hit it.
    if swim && !w.swim {
        let hard = (-vel.y).max(vel.xz().length() * 0.5).clamp(1.0, 8.0);
        splash(commands, a, &parent, place(surface), place(surface).y, hard, t);
        sfx.play(Sfx::Splash, world(surface), 0.5 + hard * 0.12);
    }
    // Up from under: a smaller one as you break the surface.
    if swim && w.under && !under {
        splash(commands, a, &parent, place(surface), place(surface).y, 1.2, t);
        sfx.play(Sfx::Splash, world(surface), 0.35);
    }
    w.swim = swim;
    w.under = under;
    if !swim {
        return;
    }
    let speed = vel.length();
    if under {
        // Breathing out now and then (more often swimming hard).
        w.breath -= dt * (1.0 + speed * 0.4);
        if w.breath <= 0.0 {
            w.breath = 2.6 + (t * 7.3).sin().abs() * 1.6;
            for k in 0..(5 + (t * 13.0).sin().abs() as usize * 4) {
                let j = Vec3::new((k as f32 * 2.1 + t).sin(), 0.0, (k as f32 * 1.3 + t).cos()) * 0.06;
                let mut c = commands.spawn((
                    Bubble { rise: 0.5 + (k as f32 * 0.37).fract() * 0.6, phase: k as f32 * 1.7 + t, top: place(surface).y, life: 30.0 },
                    Mesh3d(a.bead.clone()),
                    MeshMaterial3d(a.bubble.clone()),
                    Transform::from_translation(place(head + Vec3::Y * 0.05 * k as f32 + j)).with_scale(Vec3::splat(0.012 + (k as f32 * 0.53).fract() * 0.025)),
                    NotShadowCaster,
                ));
                parent(&mut c);
            }
            if ours {
                sfx.play(Sfx::Bubbles, world(head), 0.5);
            }
        }
        w.stroke = 0.0;
    } else if speed > 0.5 {
        // Along the surface: a stroke now and then, and a little wake.
        w.stroke -= dt * speed.min(3.0) / 1.7;
        if w.stroke <= 0.0 {
            w.stroke = 0.75;
            sfx.play(Sfx::Stroke, world(surface), if ours { 0.45 } else { 0.3 });
            let mut c = commands.spawn((
                Foam { t: 0.0, life: 1.6, size: 0.9 },
                Mesh3d(a.ring.clone()),
                MeshMaterial3d(a.foam.clone()),
                Transform::from_translation(place(surface + Vec3::Y * 0.03)).with_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)).with_scale(Vec3::splat(0.3)),
                NotShadowCaster,
            ));
            parent(&mut c);
        }
    }
}

/// A splash at `at` (on the surface, height `sea`): spray up and out, and
/// a ring of foam.
fn splash(commands: &mut Commands, a: &SwimAssets, parent: &dyn Fn(&mut EntityCommands), at: Vec3, sea: f32, hard: f32, t: f32) {
    let n = (10.0 + hard * 6.0) as usize;
    for k in 0..n {
        let h = |j: f32| ((t * 31.0 + k as f32 * 12.9898 + j * 78.233).sin() * 43758.547).rem_euclid(1.0);
        let ang = h(1.0) * std::f32::consts::TAU;
        let out = 0.6 + h(2.0) * 1.6;
        let vel = Vec3::new(ang.cos() * out, 1.5 + h(3.0) * hard * 0.8, ang.sin() * out);
        let mut c = commands.spawn((
            Spray { vel, life: 1.6, sea },
            Mesh3d(a.bead.clone()),
            MeshMaterial3d(a.spray.clone()),
            Transform::from_translation(at + Vec3::Y * 0.05).with_scale(Vec3::splat(0.02 + h(4.0) * 0.035)),
            NotShadowCaster,
        ));
        parent(&mut c);
    }
    let mut c = commands.spawn((
        Foam { t: 0.0, life: 2.2, size: 1.2 + hard * 0.25 },
        Mesh3d(a.ring.clone()),
        MeshMaterial3d(a.foam.clone()),
        Transform::from_translation(at + Vec3::Y * 0.03).with_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)).with_scale(Vec3::splat(0.4)),
        NotShadowCaster,
    ));
    parent(&mut c);
}

/// Bubbles wobble up, swelling a little, and burst at the surface.
fn rise_bubbles(mut commands: Commands, time: Res<Time>, mut q: Query<(Entity, &mut Bubble, &mut Transform)>) {
    let dt = time.delta_secs();
    let t = time.elapsed_secs();
    for (e, mut b, mut tf) in &mut q {
        b.life -= dt;
        tf.translation.y += b.rise * dt;
        tf.translation.x += (t * 6.0 + b.phase).sin() * 0.12 * dt;
        tf.translation.z += (t * 5.3 + b.phase * 1.3).cos() * 0.12 * dt;
        // (Swelling a little as the water's weight comes off it, no more.)
        if b.life > 26.0 {
            tf.scale *= 1.0 + dt * 0.08;
        }
        b.rise = (b.rise + dt * 0.15).min(1.4);
        if tf.translation.y >= b.top - 0.02 || b.life <= 0.0 {
            commands.entity(e).despawn();
        }
    }
}

/// Spray flies up and falls back in.
fn fly_spray(mut commands: Commands, time: Res<Time>, mut q: Query<(Entity, &mut Spray, &mut Transform)>) {
    let dt = time.delta_secs();
    for (e, mut s, mut tf) in &mut q {
        s.life -= dt;
        s.vel.y -= 9.8 * dt;
        tf.translation += s.vel * dt;
        if (tf.translation.y < s.sea && s.vel.y < 0.0) || s.life <= 0.0 {
            commands.entity(e).despawn();
        }
    }
}

/// Foam rings spread and fade.
fn spread_rings(mut commands: Commands, time: Res<Time>, mut q: Query<(Entity, &mut Foam, &mut Transform)>) {
    for (e, mut f, mut tf) in &mut q {
        f.t += time.delta_secs();
        let k = f.t / f.life;
        if k >= 1.0 {
            commands.entity(e).despawn();
            continue;
        }
        let s = f.size * (0.3 + (1.0 - (1.0 - k).powi(2)) * 1.2);
        // (Fading: it thins as it spreads.)
        tf.scale = Vec3::new(s, s, s) * if k > 0.6 { 1.0 - (k - 0.6) * 0.8 } else { 1.0 };
    }
}
