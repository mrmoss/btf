//! Your starting ships are different every game: names, paint, and how the
//! engines were tuned by whoever owned them before you.

use bevy::prelude::*;

use crate::{
    fighter::Fighter,
    ship::{Mats, PlayerShip, Thrusters, Vessel},
    textures::hash3,
};

pub struct ShipyardPlugin;

impl Plugin for ShipyardPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(PostStartup, refit.after(crate::player::spawn_player));
    }
}

const FREIGHTER_NAMES: [&str; 12] = [
    "KESTREL", "PATIENT MULE", "RUST BUCKET", "MARGIN CALL", "SECOND WIND", "OLD FAITHFUL", "HALF MEASURE", "LONG ODDS", "IRON MAIDEN", "LUCKY STRIKE", "SLOW BURN", "NO REFUNDS",
];
const FIGHTER_NAMES: [&str; 8] = ["WASP", "HORNET", "MAGPIE", "SPARROWHAWK", "GADFLY", "STILETTO", "WHIPPET", "JACKDAW"];

#[allow(clippy::type_complexity)]
fn refit(
    seed: Res<crate::alien::UniverseSeed>,
    mats: Res<Mats>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut ships: Query<(Entity, &mut Vessel, &mut Thrusters, Has<PlayerShip>, Has<Fighter>)>,
    children: Query<&Children>,
    mut meshes: Query<&mut MeshMaterial3d<StandardMaterial>>,
) {
    let r = |k: i32| hash3(seed.0 as i32, k, 61, 17);
    // Hull paint: a muted colour, and a brighter accent.
    let hue = r(0) * 360.0;
    let paint = Color::hsl(hue, 0.15 + r(1) * 0.25, 0.32 + r(2) * 0.2);
    let accent = Color::hsl((hue + 150.0 + r(3) * 60.0) % 360.0, 0.6, 0.42);
    let recolor = |materials: &mut Assets<StandardMaterial>, h: &Handle<StandardMaterial>, c: Color| -> Handle<StandardMaterial> {
        let mut m = materials.get(h).cloned().unwrap_or_default();
        m.base_color = c;
        materials.add(m)
    };
    // The same colours the refit parts got (shipgen::Paint, same seed).
    let refit = crate::shipgen::Paint::new(&mut materials, &mats, seed.0);
    let (hull, hull_dark) = (refit.hull.clone(), refit.dark.clone());
    let _ = paint;
    let fighter_paint = recolor(&mut materials, &mats.hull, accent);
    let fighters: Vec<Entity> = ships.iter().filter(|s| s.4).map(|s| s.0).collect();
    for (e, mut vessel, mut thr, freighter, fighter) in &mut ships {
        if !freighter && !fighter {
            continue;
        }
        // Engines tuned by someone else, for better or worse.
        let k = 0.8 + r(if fighter { 10 } else { 11 }) * 0.45;
        thr.main *= k;
        thr.retro *= 0.7 + r(12) * 0.6;
        thr.lateral *= 0.85 + r(13) * 0.3;
        thr.max_rate *= 0.85 + r(14) * 0.3;
        let name = if fighter {
            format!("FIGHTER {}", FIGHTER_NAMES[(r(20) * FIGHTER_NAMES.len() as f32) as usize % FIGHTER_NAMES.len()])
        } else {
            format!("FREIGHTER {}", FREIGHTER_NAMES[(r(21) * FREIGHTER_NAMES.len() as f32) as usize % FREIGHTER_NAMES.len()])
        };
        vessel.name = Box::leak(name.into_boxed_str());
        // Repaint the hull (the freighter's paint stops at the docked fighter).
        for d in children.iter_descendants(e) {
            if !fighter && fighters.iter().any(|f| *f == d || children.iter_descendants(*f).any(|x| x == d)) {
                continue;
            }
            let Ok(mut m) = meshes.get_mut(d) else { continue };
            if m.0 == mats.hull {
                m.0 = if fighter { fighter_paint.clone() } else { hull.clone() };
            } else if m.0 == mats.hull_dark && !fighter {
                m.0 = hull_dark.clone();
            }
        }
    }
}
