//! Frame pacing. On a 60 Hz screen, a game running at an uneven 35-50 fps
//! shows some frames for one refresh and some for two: anything moving
//! steadily (every ship in view) hops back and forth, a slight constant
//! shake. When the game can't hold 60, it's held to an even 30 instead (every
//! frame on screen for exactly two refreshes); when it can again, the cap
//! lifts.
//!
//! Off by default (the game normally makes 45+ fps, where the cap costs
//! more than it gains); F10 switches it on and off. BTF_PACE=1 starts with
//! it on, BTF_PACE=30 forces the cap.

use bevy::prelude::*;
use std::time::{Duration, Instant};

pub struct PacePlugin;

impl Plugin for PacePlugin {
    fn build(&self, app: &mut App) {
        let mode = std::env::var("BTF_PACE").ok();
        app.insert_resource(Pace { forced: mode.as_deref() == Some("30"), off: !matches!(mode.as_deref(), Some("1") | Some("30")), ..default() })
            .add_systems(First, frame_start)
            .add_systems(Update, toggle)
            .add_systems(Last, frame_end);
    }
}

#[derive(Resource)]
pub struct Pace {
    /// When this frame's work began (and when the last paced frame ended).
    start: Option<Instant>,
    last_end: Option<Instant>,
    /// Recent unpaced frame intervals and work times, smoothed (seconds).
    interval: f32,
    work: f32,
    pub capped: bool,
    forced: bool,
    /// Seconds the current verdict has held, before switching.
    hold: f32,
    /// Start of the frame grid while capped.
    epoch: Option<Instant>,
    /// Switched off (F10).
    pub off: bool,
}

impl Default for Pace {
    fn default() -> Self {
        Self { start: None, last_end: None, interval: 1.0 / 60.0, work: 1.0 / 60.0, capped: false, forced: false, hold: 0.0, epoch: None, off: false }
    }
}

/// Two refreshes of a 60 Hz screen.
const TARGET: f64 = 1.0 / 30.0;

fn frame_start(mut pace: ResMut<Pace>) {
    pace.start = Some(Instant::now());
}

fn toggle(keys: Res<ButtonInput<KeyCode>>, mut pace: ResMut<Pace>) {
    if keys.just_pressed(KeyCode::F10) {
        pace.off = !pace.off;
        pace.capped = false;
        pace.hold = 0.0;
        info!("frame pacing {}", if pace.off { "off" } else { "on" });
    }
}

pub(crate) fn frame_end(mut pace: ResMut<Pace>) {
    if pace.off {
        pace.last_end = None;
        pace.epoch = None;
        return;
    }
    let now = Instant::now();
    let Some(start) = pace.start else { return };
    let work = (now - start).as_secs_f32();
    let interval = pace.last_end.map(|l| (now - l).as_secs_f32()).unwrap_or(work);
    pace.work += (work - pace.work) * 0.05;
    if !pace.capped {
        pace.interval += (interval.min(0.25) - pace.interval) * 0.05;
    }
    // Verdict, with a couple of seconds' hysteresis either way: cap when
    // frames take longer than ~19 ms (can't make 60); lift it when the work
    // drops under ~11 ms (comfortably can).
    let want = pace.forced || if pace.capped { pace.work > 0.011 } else { pace.interval > 0.019 };
    if want != pace.capped {
        pace.hold += interval.min(0.25);
        if pace.hold > 2.0 {
            pace.capped = want;
            pace.hold = 0.0;
        }
    } else {
        pace.hold = 0.0;
    }
    if pace.capped {
        // Frames go out on a fixed grid of 33.33 ms slots (so the phase
        // against the screen's refresh never drifts); one that ran over
        // waits for the next slot.
        let epoch = *pace.epoch.get_or_insert(now);
        let since = (now - epoch).as_secs_f64();
        let slot = (since / TARGET).floor() + 1.0;
        let due = epoch + Duration::from_secs_f64(slot * TARGET);
        std::thread::sleep(due.saturating_duration_since(Instant::now()));
        pace.last_end = Some(due);
    } else {
        pace.epoch = None;
        pace.last_end = Some(now);
    }
}
