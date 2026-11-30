//! Imported models dressing the interiors and hulls: Quaternius' Ultimate
//! Modular Sci-Fi props (CC0, darkened to fit), Nobiax's bins and weapon/ammo
//! cases (CC-BY 3.0), and the radio dish. Converted to .glb by
//! `tools/obj_to_glb.py`; see `assets/models/CREDITS.md`.

use bevy::prelude::*;

use crate::{
    colony::ColonyShip,
    ship::{Deck, PlayerShip},
    station::{Station, StationDeck},
};

pub struct PropsPlugin;

impl Plugin for PropsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Startup,
            place_props.after(crate::station::spawn_station).after(crate::colony::spawn_colony).after(crate::bazaar::spawn_bazaar).after(crate::ship::spawn_ship),
        );
    }
}

fn model(assets: &AssetServer, path: &str) -> SceneRoot {
    SceneRoot(assets.load(GltfAssetLabel::Scene(0).from_asset(format!("models/{path}.glb"))))
}

/// Places a prop on a deck at (x, y, z) facing `yaw`; `block` is the
/// half-size of the footprint that stops walking (0 = walk-through).
#[allow(clippy::too_many_arguments)]
fn put(commands: &mut Commands, assets: &AssetServer, deck_e: Entity, deck: &mut Deck, path: &str, at: Vec3, yaw: f32, scale: f32, block: Vec2) {
    commands.spawn((model(assets, path), Transform::from_translation(at).with_rotation(Quat::from_rotation_y(yaw)).with_scale(Vec3::splat(scale)), ChildOf(deck_e)));
    if block != Vec2::ZERO {
        deck.boxes.push(Rect::from_center_half_size(at.xz(), block));
        deck.tops.push(at.y + 2.0 * scale);
    }
}

#[allow(clippy::too_many_arguments)]
fn place_props(
    mut commands: Commands,
    assets: Res<AssetServer>,
    mut station_deck: Query<(Entity, &mut Deck), (With<StationDeck>, Without<ColonyShip>, Without<PlayerShip>)>,
    mut colony: Query<(Entity, &mut Deck), (With<ColonyShip>, Without<PlayerShip>)>,
    mut freighter: Query<(Entity, &mut Deck), With<PlayerShip>>,
    station: Query<Entity, With<Station>>,
) {
    use std::f32::consts::{FRAC_PI_2, PI};
    let v = Vec3::new;
    let a = &*assets;
    if let Ok((e, mut d)) = station_deck.single_mut() {
        let d = &mut *d;
        let mut p = |path: &str, at: Vec3, yaw: f32, scale: f32, block: Vec2| put(&mut commands, a, e, d, path, at, yaw, scale, block);
        // Bazaar: pillars between the aisles, bins by the walls, weapon cases on the arms counter.
        for z in [207.0, 228.0, 252.0] {
            p("scifi/Column_2", v(-39.0, 0.0, z), 0.0, 1.55, Vec2::splat(0.35));
        }
        for at in [v(-48.4, 0.0, 184.0), v(-33.0, 0.0, 184.5), v(-48.4, 0.0, 268.5)] {
            p("props/trash_01", at, 0.0, 1.0, Vec2::splat(0.22));
        }
        p("props/weapon_box", v(-45.6, 1.1, 200.2), FRAC_PI_2, 1.0, Vec2::ZERO);
        p("props/ammo_box", v(-45.5, 1.1, 202.2), 0.3, 1.0, Vec2::ZERO);
        p("props/ammo_box", v(-45.7, 1.1, 202.6), -0.2, 1.0, Vec2::ZERO);
        // Concourse: a statue of someone the station would rather you remembered, and bins.
        p("scifi/Props_Statue", v(-29.0, 0.0, 238.0), 0.8, 1.0, Vec2::splat(0.6));
        p("props/trash_02", v(-31.3, 0.0, 255.0), 0.0, 1.0, Vec2::splat(0.22));
        p("props/trash_05", v(-14.8, 0.0, 236.0), 1.0, 1.0, Vec2::splat(0.22));
        // Main corridor: bins every so often.
        for (k, z) in [110.0, 150.0, 195.0].into_iter().enumerate() {
            p(["props/trash_03", "props/trash_04", "props/trash_01"][k], v(-15.4, 0.0, z), 0.0, 1.0, Vec2::splat(0.22));
        }
        // Medlab: healing capsules along the back wall.
        for x in [-38.2, -36.0, -33.8] {
            p("scifi/Props_Capsule", v(x, 0.0, 117.0), 0.0, 1.15, Vec2::splat(0.45));
        }
        // Labs: stasis pods and terminals.
        for x in [-12.5, -9.5] {
            p("scifi/Props_Pod", v(x, 0.0, 93.6), 0.0, 0.85, Vec2::splat(0.8));
        }
        for x in [6.0, 8.5] {
            p("scifi/Props_Computer", v(x, 0.0, 113.4), PI, 1.0, Vec2::new(0.3, 0.3));
        }
        p("scifi/Props_Vessel_Tall", v(10.8, 0.0, 93.4), 0.0, 1.0, Vec2::splat(0.15));
        p("scifi/Props_Vessel", v(11.2, 0.0, 94.2), 0.0, 1.0, Vec2::splat(0.15));
        // Engineering: a big emitter rig.
        p("scifi/Props_Laser", v(24.0, 0.0, 154.0), PI, 1.3, Vec2::new(2.5, 1.0));
        p("scifi/Props_ComputerSmall", v(19.0, 0.0, 156.8), PI, 1.0, Vec2::splat(0.35));
        // Cargo hold: racking and containers along the far wall.
        for z in [96.0, 101.0, 106.0] {
            p("scifi/Props_Shelf_Tall", v(39.3, 0.0, z), -FRAC_PI_2, 0.9, Vec2::new(0.4, 1.0));
        }
        p("scifi/Props_ContainerFull", v(14.0, 0.0, 112.6), 0.0, 1.3, Vec2::new(0.8, 0.5));
        p("scifi/Props_CrateLong", v(17.0, 0.0, 112.8), 0.1, 1.2, Vec2::new(0.75, 0.5));
        p("props/weapon_box", v(14.0, 0.75, 112.6), 0.05, 1.0, Vec2::ZERO);
    }
    // Radio dishes on the station's spine.
    if let Ok(st) = station.single() {
        for (at, rot) in [(v(18.0, 61.0, -150.0), Quat::IDENTITY), (v(-18.0, -61.0, -420.0), Quat::from_rotation_x(PI))] {
            commands.spawn((model(a, "props/radio_dish"), Transform::from_translation(at).with_rotation(rot * Quat::from_rotation_y(0.7)).with_scale(Vec3::splat(9.0)), ChildOf(st)));
        }
    }
    // The lander's armoury: weapon cases and ammo.
    if let Ok((e, mut d)) = colony.single_mut() {
        let d = &mut *d;
        put(&mut commands, a, e, d, "props/weapon_box", v(2.2, 0.0, 8.6), FRAC_PI_2, 1.0, Vec2::new(0.25, 0.55));
        put(&mut commands, a, e, d, "props/ammo_box", v(2.3, 0.0, 6.6), 0.0, 1.0, Vec2::new(0.15, 0.32));
        put(&mut commands, a, e, d, "props/ammo_box", v(2.3, 0.25, 6.6), 0.15, 1.0, Vec2::ZERO);
    }
    // Your freighter: an ammo case on the cargo stack.
    if let Ok((e, mut d)) = freighter.single_mut() {
        put(&mut commands, a, e, &mut d, "props/ammo_box", v(3.3, 2.0, 1.8), 0.4, 1.0, Vec2::ZERO);
    }
}
