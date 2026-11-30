//! Sound effects, synthesised at startup (no asset files): gunfire, ship
//! cannons, alien roars, bites, flesh and metal impacts, doors, docking
//! clamps, scanner beeps, the jump gate, and a looping engine rumble whose
//! volume follows your thrust.
//!
//! Playback is distance-attenuated from the camera rather than fully
//! spatial, which keeps loud things loud and far things quiet.

use std::sync::Arc;

use bevy::{
    audio::{AudioSink, AudioSinkPlayback, Volume},
    prelude::*,
};

use crate::textures::hash_u32;

pub struct SfxPlugin;

impl Plugin for SfxPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SfxQueue>()
            .add_systems(Startup, build_sounds)
            .add_systems(PostUpdate, (play_queue, engine_hum));
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Sfx {
    Pistol,
    Carbine,
    Cannon,
    Roar,
    Bite,
    Flesh,
    Metal,
    Door,
    Clamp,
    Beep,
    Gate,
    Pickup,
    Hurt,
    Hiss,
}

/// Fire-and-forget sound requests: (kind, world position, volume).
#[derive(Resource, Default)]
pub struct SfxQueue(pub Vec<(Sfx, Vec3, f32)>);

impl SfxQueue {
    pub fn play(&mut self, s: Sfx, at: Vec3, volume: f32) {
        self.0.push((s, at, volume));
    }
}

#[derive(Resource)]
struct Sounds(Vec<(Sfx, Handle<AudioSource>)>);

#[derive(Component)]
struct EngineHum;

const RATE: u32 = 44_100;

/// Encodes mono f32 samples as a 16-bit PCM WAV file.
fn wav(samples: &[f32]) -> AudioSource {
    let data_len = (samples.len() * 2) as u32;
    let mut b = Vec::with_capacity(44 + data_len as usize);
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + data_len).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&RATE.to_le_bytes());
    b.extend_from_slice(&(RATE * 2).to_le_bytes());
    b.extend_from_slice(&2u16.to_le_bytes());
    b.extend_from_slice(&16u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&data_len.to_le_bytes());
    let peak = samples.iter().fold(0.0f32, |m, s| m.max(s.abs())).max(1e-6);
    for s in samples {
        let v = (s / peak * 0.9 * 32767.0) as i16;
        b.extend_from_slice(&v.to_le_bytes());
    }
    AudioSource { bytes: Arc::from(b.into_boxed_slice()) }
}

struct Noise(u32);
impl Noise {
    fn next(&mut self) -> f32 {
        self.0 = hash_u32(self.0.wrapping_add(0x9e37_79b9));
        (self.0 & 0xffff) as f32 / 32768.0 - 1.0
    }
}

/// One-pole low-pass.
struct Lp(f32);
impl Lp {
    fn run(&mut self, x: f32, a: f32) -> f32 {
        self.0 += (x - self.0) * a;
        self.0
    }
}

/// Simple resonant band-pass (state-variable filter).
struct Bp {
    low: f32,
    band: f32,
}
impl Bp {
    fn run(&mut self, x: f32, freq: f32, q: f32) -> f32 {
        let f = 2.0 * (std::f32::consts::PI * freq / RATE as f32).sin();
        self.low += f * self.band;
        let high = x - self.low - q * self.band;
        self.band += f * high;
        self.band
    }
}

fn synth(len: f32, mut f: impl FnMut(f32, usize) -> f32) -> Vec<f32> {
    let n = (len * RATE as f32) as usize;
    (0..n).map(|i| f(i as f32 / RATE as f32, i)).collect()
}

fn gunshot(seed: u32, boom: f32, len: f32, bright: f32) -> Vec<f32> {
    let mut n = Noise(seed);
    let mut lp = Lp(0.0);
    let mut lp2 = Lp(0.0);
    synth(len, |t, _| {
        let crack = n.next() * (-t * 60.0).exp();
        let body = lp.run(n.next(), bright) * (-t * 9.0).exp();
        let thump = (t * boom * std::f32::consts::TAU * (1.0 - t * 0.8)).sin() * (-t * 14.0).exp();
        let tail = lp2.run(n.next(), 0.02) * (-t * 3.0).exp() * 3.0;
        crack * 0.6 + body + thump * 1.4 + tail
    })
}

fn build_sounds(mut commands: Commands, mut assets: ResMut<Assets<AudioSource>>) {
    let tau = std::f32::consts::TAU;
    let mut list = Vec::new();
    let mut add = |s: Sfx, samples: Vec<f32>| list.push((s, assets.add(wav(&samples))));

    add(Sfx::Pistol, gunshot(1, 90.0, 0.45, 0.35));
    add(Sfx::Carbine, gunshot(2, 70.0, 0.35, 0.5));
    add(Sfx::Cannon, gunshot(3, 42.0, 1.1, 0.15));

    // Roar: a growling sawtooth sliding down, through two vocal-ish formants,
    // with rasping noise and a slow tremolo.
    {
        let mut n = Noise(7);
        let (mut f1, mut f2) = (Bp { low: 0.0, band: 0.0 }, Bp { low: 0.0, band: 0.0 });
        let mut phase = 0.0f32;
        add(
            Sfx::Roar,
            synth(2.2, |t, _| {
                let env = (t * 6.0).min(1.0) * (1.0 - (t / 2.2)).powf(1.5);
                let pitch = 95.0 - t * 22.0 + (t * 7.0 * tau).sin() * 4.0;
                phase = (phase + pitch / RATE as f32).fract();
                let saw = phase * 2.0 - 1.0;
                let src = saw * 0.7 + n.next() * 0.5;
                let growl = 0.6 + 0.4 * (t * 28.0 * tau).sin();
                let v = f1.run(src, 420.0 - t * 60.0, 0.25) + f2.run(src, 1100.0 - t * 150.0, 0.35) * 0.7;
                v * env * growl
            }),
        );
    }
    // Bite: a wet snap and crunch.
    {
        let mut n = Noise(9);
        let mut lp = Lp(0.0);
        add(
            Sfx::Bite,
            synth(0.4, |t, _| {
                let snap = n.next() * (-t * 80.0).exp();
                let crunch = lp.run(n.next(), 0.3) * ((t * 40.0).sin().abs()) * (-t * 7.0).exp();
                snap + crunch * 1.5
            }),
        );
    }
    // Flesh hit: a low, wet thud.
    {
        let mut n = Noise(11);
        let mut lp = Lp(0.0);
        add(
            Sfx::Flesh,
            synth(0.25, |t, _| lp.run(n.next(), 0.08) * (-t * 18.0).exp() * 3.0 + (t * 110.0 * tau * (1.0 - t)).sin() * (-t * 25.0).exp()),
        );
    }
    // Ricochet off metal: a click and a couple of ringing partials.
    {
        let mut n = Noise(13);
        add(
            Sfx::Metal,
            synth(0.5, |t, _| {
                n.next() * (-t * 120.0).exp() * 0.8
                    + ((t * 2350.0 * tau).sin() * 0.4 + (t * 3710.0 * tau).sin() * 0.25) * (-t * 9.0).exp()
            }),
        );
    }
    // Door: a filtered air hiss sweeping up then down.
    {
        let mut n = Noise(15);
        let mut bp = Bp { low: 0.0, band: 0.0 };
        add(Sfx::Door, synth(0.6, |t, _| bp.run(n.next(), 600.0 + (t * 5.2).sin() * 900.0, 0.6) * (t * std::f32::consts::PI / 0.6).sin()));
    }
    // Docking clamp: heavy clunk with a metallic ring.
    {
        let mut n = Noise(17);
        let mut lp = Lp(0.0);
        add(
            Sfx::Clamp,
            synth(1.2, |t, _| {
                lp.run(n.next(), 0.05) * (-t * 10.0).exp() * 2.0
                    + (t * 48.0 * tau).sin() * (-t * 6.0).exp()
                    + (t * 820.0 * tau).sin() * (-t * 4.0).exp() * 0.25
            }),
        );
    }
    add(Sfx::Beep, synth(0.25, |t, _| (t * if t < 0.1 { 1320.0 } else { 1760.0 } * tau).sin() * if (0.09..0.13).contains(&t) { 0.0 } else { 0.5 }));
    // Jump gate: a rising, breathy roar.
    {
        let mut n = Noise(19);
        let mut bp = Bp { low: 0.0, band: 0.0 };
        add(Sfx::Gate, synth(2.5, |t, _| bp.run(n.next(), 150.0 + t * t * 500.0, 0.3) * (t / 2.5 * std::f32::consts::PI).sin() + (t * (60.0 + t * 40.0) * tau).sin() * 0.3));
    }
    add(Sfx::Pickup, synth(0.4, |t, _| ((t * 880.0 * tau).sin() + (t * 1320.0 * tau).sin() * (t > 0.12) as i32 as f32) * (-t * 6.0).exp()));
    // Hiss: a long, breathy, high-passed rasp with a rattle.
    {
        let mut n = Noise(23);
        let mut lp = Lp(0.0);
        add(Sfx::Hiss, synth(1.6, |t, _| {
            let x = n.next();
            let hp = x - lp.run(x, 0.15);
            let env = (t * 8.0).min(1.0) * (1.0 - t / 1.6).powf(1.2);
            hp * env * (0.75 + 0.25 * (t * 37.0 * std::f32::consts::TAU).sin())
        }));
    }
    // Hurt: two heavy heartbeat thumps.
    add(Sfx::Hurt, synth(0.7, |t, _| {
        let beat = |t0: f32| if t >= t0 { (((t - t0) * 55.0 * tau).sin()) * (-(t - t0) * 18.0).exp() } else { 0.0 };
        beat(0.0) + beat(0.28) * 0.8
    }));

    // Engine rumble loop (seamless: integer cycles of the base tone).
    let mut n = Noise(21);
    let mut lp = Lp(0.0);
    let hum = synth(2.0, |t, _| lp.run(n.next(), 0.01) * 4.0 + (t * 55.0 * tau).sin() * 0.5 + (t * 110.0 * tau).sin() * 0.25);
    let hum_handle = assets.add(wav(&hum));
    commands.spawn((
        EngineHum,
        AudioPlayer::new(hum_handle),
        PlaybackSettings::LOOP.with_volume(Volume::Linear(0.0)),
    ));
    commands.insert_resource(Sounds(list));
}

fn play_queue(
    mut commands: Commands,
    mut queue: ResMut<SfxQueue>,
    sounds: Option<Res<Sounds>>,
    camera: Single<&GlobalTransform, With<crate::player::PlayerCamera>>,
) {
    let Some(sounds) = sounds else { return };
    let ear = camera.translation();
    for (kind, at, vol) in queue.0.drain(..) {
        let Some((_, h)) = sounds.0.iter().find(|(k, _)| *k == kind) else { continue };
        let d = at.distance(ear);
        let v = vol / (1.0 + d / 12.0).powi(2);
        if v < 0.01 {
            continue;
        }
        let pitch = 0.92 + (hash_u32((d * 1000.0) as u32) % 100) as f32 / 600.0;
        commands.spawn((AudioPlayer::new(h.clone()), PlaybackSettings::DESPAWN.with_volume(Volume::Linear(v)).with_speed(pitch)));
    }
}

/// Engine rumble follows the thrust of whatever you're flying.
fn engine_hum(
    player: Single<(&crate::player::Player, &ChildOf)>,
    is_ship: Query<(), With<crate::ship::Ship>>,
    parents: Query<&ChildOf>,
    ships: Query<&crate::ship::Ship>,
    mut sink: Query<&mut AudioSink, With<EngineHum>>,
) {
    let (p, parent) = *player;
    let vessel = crate::player::vessel_of(parent.parent(), &is_ship, &parents);
    let thrust = vessel
        .and_then(|v| ships.get(v).ok())
        .filter(|s| !s.docked)
        .map(|s| s.thrust.length().min(1.0) * 0.8 + s.rot_cmd.length().min(1.0) * 0.2 + 0.08)
        .unwrap_or(0.0);
    let aboard = if p.mode == crate::player::Mode::Piloting { 1.0 } else { 0.6 };
    for mut s in &mut sink {
        let cur = s.volume().to_linear();
        let want = thrust * aboard * 0.6;
        s.set_volume(Volume::Linear(cur + (want - cur) * 0.1));
    }
}
