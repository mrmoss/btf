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
            .add_systems(PostUpdate, (play_queue.in_set(SfxPlay), engine_hum));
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
    /// Ship weapons: a laser bolt (Tessari lance).
    Laser,
    /// A thin, high needle of a beam (Silent stare).
    Needle,
    /// A long, held beam (the Ancient keening).
    Keen,
    /// A wet bolt of plasma (Ixil bile, spore clusters).
    Plasma,
    /// A crackling arc of lightning (Oruun caster).
    Arc,
    /// A mass driver: a kinetic crack with a coil's whine (Concord).
    Driver,
    /// A missile off its rail: a thump and a rocket's roar.
    Missile,
    /// A heavy charge let go: a deep, swelling boom (sunburst).
    Burst,
    /// A mine or canister thrown out of a tube: a thunk and a hum.
    Mine,
    /// A burst of heavy beams (the Silent cut).
    Cut,
    /// The Ancient hush: a slow, falling drone.
    Hush,
    /// A spinal railgun: a rising whine, then the crack.
    Rail,
    /// Something hitting your hull: a deep boom through the frame, ringing.
    Hull,
    /// Your hull striking something: a crunch and a long groan of metal.
    Crash,
    /// Into the water: a slap and a rush of spray.
    Splash,
    /// A swimming stroke: a soft swirl of water.
    Stroke,
    /// Breath let out under water: a string of bubbles.
    Bubbles,
    /// A flock of little birds going up: a whirr of wings and alarm calls.
    Chirp,
    /// A seabird's call: a long, falling cry.
    Gull,
}

impl Sfx {
    /// Every sound, in order (a sound's number on the network is its place here).
    pub const ALL: [Sfx; 33] = [
        Sfx::Pistol, Sfx::Carbine, Sfx::Cannon, Sfx::Roar, Sfx::Bite, Sfx::Flesh, Sfx::Metal, Sfx::Door, Sfx::Clamp, Sfx::Beep,
        Sfx::Gate, Sfx::Pickup, Sfx::Hurt, Sfx::Hiss, Sfx::Laser, Sfx::Needle, Sfx::Keen, Sfx::Plasma, Sfx::Arc, Sfx::Driver,
        Sfx::Missile, Sfx::Burst, Sfx::Mine, Sfx::Cut, Sfx::Hush, Sfx::Rail, Sfx::Hull, Sfx::Crash, Sfx::Splash, Sfx::Stroke,
        Sfx::Bubbles, Sfx::Chirp, Sfx::Gull,
    ];

    pub fn code(self) -> u8 {
        Self::ALL.iter().position(|s| *s == self).unwrap_or(0) as u8
    }
}

/// Where queued sounds are played (anything adding to the queue goes before).
#[derive(SystemSet, Debug, Hash, PartialEq, Eq, Clone)]
pub struct SfxPlay;

/// Fire-and-forget sound requests: (kind, world position, volume).
#[derive(Resource, Default)]
///
/// The second list is sounds made by a ship (or anything on one) out in
/// space: no air carries them, so they're only heard by someone aboard,
/// through the hull.
pub struct SfxQueue(pub Vec<(Sfx, Vec3, f32)>, pub Vec<(Sfx, Vec3, f32, Entity)>);

impl SfxQueue {
    pub fn play(&mut self, s: Sfx, at: Vec3, volume: f32) {
        self.0.push((s, at, volume));
    }

    /// A sound made on `ship` (or on anything of it) out in space: heard
    /// only aboard it.
    pub fn play_on(&mut self, s: Sfx, at: Vec3, volume: f32, ship: Entity) {
        self.1.push((s, at, volume, ship));
    }
}

#[derive(Resource)]
struct Sounds(Vec<(Sfx, Handle<AudioSource>)>);

/// An engine loop, by race (None: everything else).
#[derive(Component)]
struct EngineHum(Option<crate::fleet::kit::Race>);

/// The manoeuvring jets' hiss, while they fire.
#[derive(Component)]
struct JetHiss;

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
    // (BTF_DUMP_SFX=dir: every sound written there as a WAV, to check.)
    let dump = std::env::var("BTF_DUMP_SFX").ok();
    let mut add = |s: Sfx, samples: Vec<f32>| {
        let src = wav(&samples);
        if let Some(d) = &dump {
            let _ = std::fs::write(format!("{d}/{s:?}.wav"), &*src.bytes);
        }
        list.push((s, assets.add(src)));
    };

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
    // Door: a low, soft air sigh, rising and falling (lower and gentler
    // than a hiss, so it sits in the background).
    {
        let mut n = Noise(15);
        let mut bp = Bp { low: 0.0, band: 0.0 };
        add(Sfx::Door, synth(0.7, |t, _| {
            let env = (t * std::f32::consts::PI / 0.7).sin();
            bp.run(n.next(), 320.0 + (t * 4.5).sin() * 260.0, 0.9) * env * env
        }));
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
    // Water. A splash: the slap of hitting it, a rush of spray falling
    // (band-passed noise sweeping down) and a few droplets after.
    {
        let mut n = Noise(71);
        let mut bp = Bp { low: 0.0, band: 0.0 };
        let mut bp2 = Bp { low: 0.0, band: 0.0 };
        let mut lp = Lp(0.0);
        add(Sfx::Splash, synth(1.1, |t, _| {
            let slap = lp.run(n.next(), 0.25) * (-t * 40.0).exp() * 2.0;
            let rush = bp.run(n.next(), 1800.0 * (1.0 - t * 0.6), 0.6) * (t * 30.0).min(1.0) * (-t * 4.5).exp() * 1.6;
            // (Droplets: sparse little plinks.)
            let drop = if n.next() > 0.9985 && t > 0.15 { 1.0 } else { 0.0 };
            let plink = bp2.run(drop * 6.0, 1300.0 + 600.0 * (t * 7.0).sin(), 0.05) * (-t * 2.5).exp();
            slap + rush + plink * 0.5
        }));
    }
    // A stroke: a soft swirl, rising and falling, low and muffled.
    {
        let mut n = Noise(73);
        let mut bp = Bp { low: 0.0, band: 0.0 };
        add(Sfx::Stroke, synth(0.6, |t, _| {
            let env = (t / 0.6 * std::f32::consts::PI).sin().powi(2);
            bp.run(n.next(), 500.0 + 500.0 * (t / 0.6), 0.9) * env * 1.2
        }));
    }
    // Bubbles: a string of little rising bloops (each a bubble ringing as
    // it forms), quick at first, then fewer.
    {
        let starts: Vec<(f32, f32)> = (0..9).map(|k| {
            let h = ((k as f32 * 12.9898).sin() * 43758.547).fract().abs();
            (0.04 + k as f32 * 0.055 + h * 0.03 + (k as f32 * 0.011).powi(2) * 40.0, 380.0 + h * 650.0)
        }).collect();
        add(Sfx::Bubbles, synth(0.9, |t, _| {
            starts.iter().map(|&(t0, f)| {
                let u = t - t0;
                if !(0.0..0.06).contains(&u) {
                    return 0.0;
                }
                (u * f * tau * (1.0 + u * 14.0)).sin() * (-u * 70.0).exp()
            }).sum::<f32>()
        }));
    }
    // A flock going up: a whirr of many small wings (noise, fluttering
    // at wingbeat rates) and a scatter of thin, quick alarm notes.
    {
        let mut n = Noise(91);
        let mut bp = Bp { low: 0.0, band: 0.0 };
        let notes: Vec<(f32, f32)> = (0..11).map(|k| {
            let h = ((k as f32 * 7.31).sin() * 9631.7).fract().abs();
            (0.03 + k as f32 * 0.07 + h * 0.05, 3400.0 + h * 1800.0)
        }).collect();
        add(Sfx::Chirp, synth(1.0, |t, _| {
            let beat = ((t * 31.0 * tau).sin() * 0.5 + 0.5) * ((t * 23.0 * tau).sin() * 0.3 + 0.7);
            let whirr = bp.run(n.next(), 900.0, 0.8) * beat * (t * 25.0).min(1.0) * (-t * 3.2).exp() * 1.4;
            let calls: f32 = notes.iter().map(|&(t0, f)| {
                let u = t - t0;
                if !(0.0..0.05).contains(&u) {
                    return 0.0;
                }
                // (Each a quick down-slurred chip.)
                (u * f * tau * (1.0 - u * 4.0)).sin() * (u * 300.0).min(1.0) * (1.0 - u / 0.05) * 0.5
            }).sum();
            whirr + calls
        }));
    }
    // A seabird's cry: a reedy tone (a pulse wave, filtered) sliding down,
    // twice, the second shorter.
    {
        let mut bp = Bp { low: 0.0, band: 0.0 };
        let mut ph = 0.0f32;
        add(Sfx::Gull, synth(1.3, |t, _| {
            let (u, len, f0) = if t < 0.65 { (t, 0.65, 1500.0) } else { (t - 0.7, 0.45, 1350.0) };
            if !(0.0..len).contains(&u) {
                return bp.run(0.0, 1400.0, 0.4);
            }
            let k = u / len;
            let f = f0 * (1.0 - 0.35 * k) * (1.0 + (u * 32.0 * tau).sin() * 0.03);
            ph = (ph + f / RATE as f32).fract();
            let pulse = if ph < 0.18 { 1.0 } else { -0.22 };
            let env = (k * 12.0).min(1.0) * (1.0 - k).powf(0.7);
            bp.run(pulse, f * 1.6, 0.35) * env * 1.6
        }));
    }
    // Ship weapons. Beams are swept tones, bolts are swept noise, and
    // anything with mass in it has a crack and a thump.
    let sweep = |f0: f32, f1: f32, t: f32, len: f32| f0 * (f1 / f0).powf((t / len).min(1.0));
    {
        // Laser (Tessari): a warm energy blast, not a "pew": a short, low,
        // chorused growl that drops away fast, a zap of sparkle swept down
        // over the top of it, and a soft air tail. No bare sine tones.
        let mut n = Noise(29);
        let (mut bp, mut lp, mut lp2) = (Bp { low: 0.0, band: 0.0 }, Lp(0.0), Lp(0.0));
        let mut ph = [0.0f32; 3];
        add(Sfx::Laser, synth(0.42, |t, _| {
            let f = sweep(260.0, 95.0, t, 0.16);
            let mut saw = 0.0;
            for (k, d) in [0.995f32, 1.0, 1.007].iter().enumerate() {
                ph[k] = (ph[k] + f * d / RATE as f32).fract();
                saw += ph[k] * 2.0 - 1.0;
            }
            let body = (lp.run(saw, 0.12) * 2.4).tanh() * (t * 500.0).min(1.0) * (-t * 13.0).exp();
            let zap = bp.run(n.next(), sweep(3200.0, 500.0, t, 0.13), 0.35) * (-t * 22.0).exp() * 0.9;
            let air = lp2.run(n.next(), 0.05) * (-t * 7.0).exp() * 1.6;
            body * 0.9 + zap + air
        }));
    }
    {
        // Needle (the Silent's stare): nothing bright about it. A low,
        // dissonant pair of tones beating against each other, a cold glassy
        // shimmer far above them (ring-modulated, so it never quite sits in
        // tune), and a breath of filtered static sucked in rather than out.
        let mut n = Noise(53);
        let (mut bp, mut lp) = (Bp { low: 0.0, band: 0.0 }, Lp(0.0));
        let (mut a, mut b2, mut c) = (0.0f32, 0.0f32, 0.0f32);
        add(Sfx::Needle, synth(0.65, |t, _| {
            let f = sweep(92.0, 61.0, t, 0.65);
            a = (a + f / RATE as f32).fract();
            b2 = (b2 + f * 1.059 / RATE as f32).fract();
            c = (c + sweep(2900.0, 3400.0, t, 0.65) / RATE as f32).fract();
            let low = lp.run((a * tau).sin() + (b2 * tau).sin() * 0.8 + ((a * 2.0) * tau).sin() * 0.25, 0.2);
            let glass = (c * tau).sin() * (t * 173.0 * tau).sin() * 0.22;
            let breath = bp.run(n.next(), 1400.0 + 900.0 * t, 0.5) * (t / 0.65) * 0.5;
            let env = (t * 18.0).min(1.0) * (1.0 - t / 0.65).max(0.0).powf(1.5);
            ((low * 1.2 + glass + breath) * env * 1.4).tanh() * 0.85
        }));
    }
    {
        // Keen: an Ancient bolt. A swirling, whooshing whine (noise through
        // a resonance sweeping up and back down, a fast swirl in it) over a
        // pure tone that climbs and falls away.
        let mut n = Noise(31);
        let (mut bp, mut bp2) = (Bp { low: 0.0, band: 0.0 }, Bp { low: 0.0, band: 0.0 });
        let mut a = 0.0f32;
        add(Sfx::Keen, synth(1.1, |t, _| {
            let arc = (t / 1.1 * std::f32::consts::PI).sin();
            let f = 700.0 + 1300.0 * arc.powf(0.6) * (1.0 - t / 1.1 * 0.5);
            a = (a + f / RATE as f32).fract();
            let swirl = 0.65 + 0.35 * (t * 17.0 * tau).sin();
            let x = n.next();
            let whoosh = bp.run(x, 400.0 + 2400.0 * arc, 0.25) + bp2.run(x, 600.0 + 3600.0 * arc, 0.3) * 0.6;
            let env = (t * 30.0).min(1.0) * (1.0 - t / 1.1).powf(1.3);
            ((a * tau).sin() * 0.35 + whoosh * 0.9 * swirl) * env
        }));
    }
    {
        // Plasma (the Ixil): something living spat across space. A short,
        // wet spit: a few throaty clicks dropping in pitch through a soft
        // formant, a squelch on the front, and only a breath of gurgle
        // after (the old one bubbled on too long).
        let mut n = Noise(57);
        let (mut bp, mut bp2, mut bp3) = (Bp { low: 0.0, band: 0.0 }, Bp { low: 0.0, band: 0.0 }, Bp { low: 0.0, band: 0.0 });
        let mut lp = Lp(0.0);
        let mut a = 0.0f32;
        add(Sfx::Plasma, synth(0.42, |t, _| {
            let f = sweep(170.0, 70.0, t, 0.3);
            a = (a + f / RATE as f32).fract();
            let click = (-a * 12.0).exp() * 2.0 - 0.33;
            let throat = bp.run(click, 680.0 + 110.0 * (t * 14.0 * tau).sin() - 300.0 * t, 0.22);
            let x = n.next();
            let squelch = bp2.run(x, sweep(2600.0, 600.0, t, 0.07), 0.35) * (-t * 24.0).exp();
            let gurgle = bp3.run(lp.run(x, 0.2), 300.0, 0.2) * (t * 8.0).min(1.0) * (-t * 12.0).exp();
            let env = (t * 250.0).min(1.0) * (-t * 9.0).exp();
            ((throat * 1.5 * env + squelch * 1.0 + gurgle * 0.35) * 1.3).tanh() * 0.85
        }));
    }
    {
        // Arc: a buzz under a crackle of sparks.
        let mut n = Noise(35);
        let mut bp = Bp { low: 0.0, band: 0.0 };
        let mut spark = 0.0f32;
        add(Sfx::Arc, synth(0.4, |t, i| {
            if i % 260 == 0 {
                spark = if n.next() > 0.2 { 1.0 } else { 0.25 };
            }
            spark *= 0.9993;
            let buzz = ((t * 120.0).fract() * 2.0 - 1.0) * 0.25;
            (bp.run(n.next(), 2400.0, 0.3) * spark * 1.4 + buzz) * (-t * 8.0).exp()
        }));
    }
    {
        // Driver: a rail cannon round. A tight, deep, mechanical thump:
        // a low punch, the click of the breech, a short metal ring, done.
        let mut n = Noise(41);
        let (mut lp, mut lp2) = (Lp(0.0), Lp(0.0));
        add(Sfx::Driver, synth(0.32, |t, _| {
            let thump = (t * sweep(160.0, 55.0, t, 0.08) * tau).sin() * (-t * 18.0).exp();
            let click = n.next() * (-t * 260.0).exp();
            let ring = ((t * 1180.0 * tau).sin() * 0.5 + (t * 1730.0 * tau).sin() * 0.3) * (-t * 28.0).exp() * 0.3;
            let air = lp.run(n.next(), 0.2) * (-t * 22.0).exp();
            let low = lp2.run(n.next(), 0.03) * (-t * 10.0).exp() * 2.0;
            thump * 1.5 + click * 0.5 + ring + air + low
        }));
    }
    {
        // Missile: off the rail with a thump, then the motor's roar fading out.
        let mut n = Noise(43);
        let (mut bp, mut lp) = (Bp { low: 0.0, band: 0.0 }, Lp(0.0));
        add(Sfx::Missile, synth(1.3, |t, _| {
            let thump = (t * 70.0 * tau).sin() * (-t * 22.0).exp();
            let roar = bp.run(n.next(), 500.0 + t * 400.0, 0.7) * (t * 12.0).min(1.0) * (1.0 - t / 1.3).powf(1.3);
            thump * 1.2 + roar * 1.3 + lp.run(n.next(), 0.03) * (-t * 4.0).exp() * 2.0
        }));
    }
    {
        // Burst: a deep swell, a shimmer rising over it.
        let mut n = Noise(45);
        let mut bp = Bp { low: 0.0, band: 0.0 };
        let mut a = 0.0f32;
        add(Sfx::Burst, synth(1.3, |t, _| {
            let f = sweep(140.0, 55.0, t, 1.3);
            a = (a + f / RATE as f32).fract();
            let env = (t * 10.0).min(1.0) * (1.0 - t / 1.3).powf(1.6);
            ((a * tau).sin() * 0.9 + bp.run(n.next(), 1200.0 + t * 1500.0, 0.3) * 0.4) * env
        }));
    }
    {
        // Mine: a hollow thunk out of a tube, a small electric hum after.
        let mut n = Noise(47);
        let mut lp = Lp(0.0);
        add(Sfx::Mine, synth(0.7, |t, _| {
            lp.run(n.next(), 0.06) * (-t * 14.0).exp() * 2.0 + (t * 85.0 * tau).sin() * (-t * 12.0).exp() + (t * 240.0 * tau).sin() * (t * 10.0).min(1.0) * (-t * 5.0).exp() * 0.25
        }));
    }
    {
        // Cut (the Silent's burst): a deep, slow-swelling tear. A detuned
        // cluster of saws a hair apart grinding down through a resonant
        // filter, a sub drop under it, and a metallic ring-mod shriek that
        // rises as everything else sinks.
        let (mut lp, mut bp) = (Lp(0.0), Bp { low: 0.0, band: 0.0 });
        let mut ph = [0.0f32; 4];
        let (mut sub, mut ring) = (0.0f32, 0.0f32);
        add(Sfx::Cut, synth(1.3, |t, _| {
            let f = sweep(150.0, 41.0, t, 1.1);
            let mut saw = 0.0;
            for (k, d) in [0.985f32, 1.0, 1.013, 1.502].iter().enumerate() {
                ph[k] = (ph[k] + f * d / RATE as f32).fract();
                saw += ph[k] * 2.0 - 1.0;
            }
            let growl = bp.run(saw, 180.0 + 900.0 * (-t * 3.0).exp(), 0.25);
            sub = (sub + f * 0.5 / RATE as f32).fract();
            ring = (ring + sweep(700.0, 2300.0, t, 1.3) / RATE as f32).fract();
            let shriek = (ring * tau).sin() * (sub * tau * 3.0).sin() * 0.25 * (t / 1.3);
            let env = (t * 9.0).min(1.0) * (1.0 - t / 1.3).max(0.0).powf(1.1);
            ((growl * 1.4 + lp.run((sub * tau).sin(), 0.3) * 1.1 + shriek) * env * 1.5).tanh() * 0.9
        }));
    }
    {
        // Hush: a drone falling away to nothing.
        let mut n = Noise(49);
        let mut lp = Lp(0.0);
        let mut a = 0.0f32;
        add(Sfx::Hush, synth(1.8, |t, _| {
            let f = sweep(110.0, 38.0, t, 1.8);
            a = (a + f / RATE as f32).fract();
            ((a * tau).sin() + (a * 2.0 * tau).sin() * 0.3 + lp.run(n.next(), 0.02) * 2.0) * (t * 4.0).min(1.0) * (1.0 - t / 1.8).powf(1.2) * 0.9
        }));
    }
    {
        // Rail: a coil charging up through a rising whine, then the crack.
        let crack = gunshot(51, 38.0, 1.0, 0.2);
        let mut a = 0.0f32;
        add(Sfx::Rail, synth(1.25, |t, i| {
            let pre = 0.25;
            let f = sweep(200.0, 2400.0, t, pre);
            a = (a + f / RATE as f32).fract();
            let whine = if t < pre { (a * tau).sin() * (t / pre) * 0.4 } else { 0.0 };
            let k = i as i64 - (pre * RATE as f32) as i64;
            whine + if k >= 0 { crack.get(k as usize).copied().unwrap_or(0.0) * 1.2 } else { 0.0 }
        }));
    }

    {
        // Hull: a deep boom through the frame, then the frame ringing.
        let mut n = Noise(53);
        let (mut lp, mut lp2) = (Lp(0.0), Lp(0.0));
        add(Sfx::Hull, synth(1.4, |t, _| {
            let boom = (t * 46.0 * tau * (1.0 - t * 0.3)).sin() * (-t * 5.0).exp();
            let body = lp.run(n.next(), 0.04) * (-t * 7.0).exp() * 3.0;
            let ring = ((t * 310.0 * tau).sin() * 0.5 + (t * 487.0 * tau).sin() * 0.35 + (t * 731.0 * tau).sin() * 0.2) * (-t * 3.2).exp() * 0.35;
            let grit = lp2.run(n.next(), 0.3) * (-t * 30.0).exp();
            boom * 1.2 + body + ring + grit
        }));
    }
    {
        // Crash: two hulls meeting, heard through your own frame. A short
        // broadband crunch, a heavy thump falling in pitch, then the
        // structure itself: a cluster of inharmonic plate and beam modes,
        // each dying at its own rate (no held tone, nothing wobbling), loose
        // fittings rattling for a moment, and a low rumble settling out.
        let mut n = Noise(55);
        let (mut lp, mut lp2, mut lp3, mut lp4) = (Lp(0.0), Lp(0.0), Lp(0.0), Lp(0.0));
        let mut modes: Vec<(Bp, f32, f32, f32)> = [(61.0, 1.6, 0.9), (97.0, 2.2, 0.8), (143.0, 2.9, 0.6), (211.0, 3.6, 0.45), (287.0, 4.4, 0.35), (379.0, 5.5, 0.25), (523.0, 7.0, 0.18), (691.0, 8.5, 0.12), (947.0, 11.0, 0.08)]
            .into_iter()
            .map(|(f, d, g)| (Bp { low: 0.0, band: 0.0 }, f, d, g))
            .collect();
        // Rattles: sparse grains of filtered noise, thinning out.
        let mut grain = 0.0f32;
        let mut ph = 0.0f32;
        add(Sfx::Crash, synth(2.2, |t, _| {
            let x = n.next();
            let crunch = lp.run(x, 0.35) * (-t * 28.0).exp() * 1.6 + x * (-t * 90.0).exp() * 0.5;
            ph += 52.0 * (1.0 - t * 0.6).max(0.3) / RATE as f32;
            let thump = (ph * tau).sin() * (-t * 9.0).exp() * (t * 400.0).min(1.0);
            let body = lp2.run(x, 0.03) * (-t * 4.0).exp() * 3.5;
            // The frame, rung by the hit (and by the crunch still going).
            let excite = x * ((-t * 22.0).exp() + 0.04 * (-t * 3.0).exp());
            let mut frame = 0.0;
            for (bp, f, d, g) in &mut modes {
                frame += bp.run(excite, *f, 0.02) * *g * (-t * *d).exp();
            }
            if n.next() > 0.9993 - 0.002 * (-t * 3.0).exp() {
                grain = 1.0;
            }
            grain *= 0.9965;
            let rattle = lp3.run(n.next(), 0.5) * grain * 0.35 * (-t * 2.2).exp();
            let rumble = lp4.run(x, 0.008) * 6.0 * (t * 8.0).min(1.0) * (-t * 1.6).exp();
            (crunch + thump * 1.1 + body + frame * 0.9 + rattle + rumble).tanh() * 0.95
        }));
    }

    // Hurt: two heavy heartbeat thumps.
    add(Sfx::Hurt, synth(0.7, |t, _| {
        let beat = |t0: f32| if t >= t0 { (((t - t0) * 55.0 * tau).sin()) * (-(t - t0) * 18.0).exp() } else { 0.0 };
        beat(0.0) + beat(0.28) * 0.8
    }));

    // Engine rumble loops, one per race (and one for everything else): the
    // same deep rumble, each with its own signature. Seamless: every tone
    // and throb a whole number of cycles in the 2 s loop.
    use crate::fleet::kit::Race;
    for (k, race) in [None, Some(Race::Human), Some(Race::Tessari), Some(Race::Vorr), Some(Race::Ixil), Some(Race::Oruun), Some(Race::Ancient), Some(Race::Silent)].into_iter().enumerate() {
        let mut n = Noise(21 + k as u32 * 7);
        let (mut lp, mut lp2) = (Lp(0.0), Lp(0.0));
        let sin = |f: f32, t: f32| (t * f * tau).sin();
        let hum = synth(2.0, |t, _| {
            let rumble = lp.run(n.next(), 0.01) * 4.0;
            match race {
                // The Concord: the old rumble, with a faint turbine whine.
                Some(Race::Human) => rumble + sin(55.0, t) * 0.5 + sin(110.0, t) * 0.25 + sin(880.0, t) * 0.035,
                // The Tessari: a smoother, higher purr, its harmonics singing.
                Some(Race::Tessari) => rumble * 0.7 + sin(62.0, t) * 0.45 + sin(124.0, t) * 0.3 + sin(186.0, t) * 0.12,
                // The Vorr: lower, rougher, a heavy throb in it.
                Some(Race::Vorr) => (rumble * 1.3 + (sin(46.0, t) + sin(92.0, t) * 0.5 + sin(138.0, t) * 0.3).clamp(-0.8, 0.8)) * (0.75 + 0.25 * sin(4.0, t)),
                // The Ixil: a slow breathing swell, a wet low churn.
                Some(Race::Ixil) => (rumble + lp2.run(n.next(), 0.03) * 2.0 + sin(50.0, t) * 0.5 + sin(75.0, t) * 0.15) * (0.8 + 0.2 * sin(1.5, t)),
                // The Oruun: an electric buzz on top of the hum.
                Some(Race::Oruun) => rumble + sin(58.0, t) * 0.45 + sin(174.0, t) * 0.18 + ((t * 120.0).fract() * 2.0 - 1.0) * 0.05,
                // The Ancients: deeper, with a far-off chord above.
                Some(Race::Ancient) => rumble * 0.8 + sin(41.0, t) * 0.55 + sin(82.0, t) * 0.2 + (sin(330.0, t) + sin(495.0, t)) * 0.04 * (0.7 + 0.3 * sin(0.5, t)),
                // The Silent: hardly any roar at all, a clean tone and a high hum.
                Some(Race::Silent) => rumble * 0.35 + sin(72.0, t) * 0.55 + sin(144.0, t) * 0.12 + sin(1440.0, t) * 0.02,
                None => rumble + sin(55.0, t) * 0.5 + sin(110.0, t) * 0.25,
            }
        });
        let hum_handle = assets.add(wav(&hum));
        if let Some(d) = &dump {
            let _ = std::fs::write(format!("{d}/Engine{}.wav", race.map_or("".into(), |r| format!("{r:?}"))), &*wav(&hum).bytes);
        }
        commands.spawn((EngineHum(race), AudioPlayer::new(hum_handle), PlaybackSettings::LOOP.with_volume(Volume::Linear(0.0))));
    }
    // Manoeuvring jets: a dry, gusty hiss (a seamless loop).
    let mut n = Noise(27);
    let (mut lp, mut slow) = (Lp(0.0), Lp(0.0));
    let jets = synth(1.5, |t, _| {
        let x = n.next();
        let hp = x - lp.run(x, 0.08);
        let gust = 0.7 + 0.3 * slow.run(n.next(), 0.0005) * 30.0;
        hp * gust * (1.0 - ((t / 1.5) * 2.0 - 1.0).powi(16))
    });
    let jets_handle = assets.add(wav(&jets));
    commands.spawn((JetHiss, AudioPlayer::new(jets_handle), PlaybackSettings::LOOP.with_volume(Volume::Linear(0.0))));
    commands.insert_resource(Sounds(list));
}

fn play_queue(
    mut commands: Commands,
    mut queue: ResMut<SfxQueue>,
    sounds: Option<Res<Sounds>>,
    camera: Single<&GlobalTransform, With<crate::player::PlayerCamera>>,
    player: Single<&ChildOf, With<crate::player::Player>>,
    is_ship: Query<(), With<crate::ship::Ship>>,
    parents: Query<&ChildOf>,
) {
    let Some(sounds) = sounds else {
        queue.1.clear();
        return;
    };
    let ear = camera.translation();
    // Ship sounds: only the ship you're aboard, carried through its frame
    // (so they fall away slowly with distance).
    let aboard = crate::player::vessel_of(player.parent(), &is_ship, &parents);
    for (kind, at, vol, ship) in std::mem::take(&mut queue.1) {
        if aboard.is_none() || crate::player::vessel_of(ship, &is_ship, &parents) != aboard {
            continue;
        }
        let Some((_, h)) = sounds.0.iter().find(|(k, _)| *k == kind) else { continue };
        let v = vol * 0.7 / (1.0 + at.distance(ear) / 60.0);
        if v < 0.01 {
            continue;
        }
        commands.spawn((AudioPlayer::new(h.clone()), PlaybackSettings::DESPAWN.with_volume(Volume::Linear(v))));
    }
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
    mut sink: Query<(&mut AudioSink, &EngineHum), Without<JetHiss>>,
    races: Query<&crate::fleet::FleetEntry>,
    mut jets: Query<&mut AudioSink, With<JetHiss>>,
    time: Res<Time>,
    mut puff: Local<(Vec3, f32)>,
) {
    let (p, parent) = *player;
    let vessel = crate::player::vessel_of(parent.parent(), &is_ship, &parents);
    let thrust = vessel
        .and_then(|v| ships.get(v).ok())
        .filter(|s| !s.docked)
        .map(|s| s.thrust.length().min(1.0) * 0.8 + s.rot_cmd.length().min(1.0) * 0.2 + 0.08)
        .unwrap_or(0.0);
    let aboard = if p.mode == crate::player::Mode::Piloting { 1.0 } else { 0.6 };
    // The jets: sideways and vertical thrust; turning only puffs them as a
    // turn starts, stops or changes (a held turn coasts quietly).
    let ship = vessel.and_then(|v| ships.get(v).ok()).filter(|s| !s.docked);
    let rot = ship.map(|s| s.rot_cmd).unwrap_or(Vec3::ZERO);
    let dt = time.delta_secs();
    puff.1 = (puff.1 - dt * 2.5).max(0.0).max((rot - puff.0).length().min(1.0));
    puff.0 = rot;
    let jet = ship
        .map(|s| (Vec2::new(s.thrust.x, s.thrust.y).length() * 0.7 + rot.length().min(1.0) * 0.03 + puff.1 * 0.35).min(1.0))
        .unwrap_or(0.0);
    for mut s in &mut jets {
        let cur = s.volume().to_linear();
        let want = jet * aboard * 0.05;
        s.set_volume(Volume::Linear(cur + (want - cur) * 0.25));
    }
    let race = vessel.and_then(|v| races.get(v).ok()).map(|f| f.race);
    for (mut s, hum) in &mut sink {
        let cur = s.volume().to_linear();
        let want = if hum.0 == race { thrust * aboard * 0.38 } else { 0.0 };
        s.set_volume(Volume::Linear(cur + (want - cur) * 0.1));
    }
}
