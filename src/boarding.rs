//! Every ship out there is crewed and can be boarded.
//!
//! Each traffic ship gets a walkable interior (a bridge forward with a pilot
//! at the controls, a corridor, crew quarters and a hold aft), an airlock on
//! its starboard side and a docking port. Ships that aren't hostile heave to
//! when you come alongside, so you can match speed and dock (G). Kill the
//! pilot and the ship drifts.

use bevy::prelude::*;

use crate::{
    bazaar::{spawn_person, Species},
    combat::Health,
    docking::DockingPort,
    ship::{airlock, door, Builder, HullClass, Mats, Style},
    textures::hash3,
    universe::Traffic,
};

pub struct BoardingPlugin;

impl Plugin for BoardingPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, (fit_out.after(crate::universe::spawn_traffic).after(crate::ship::spawn_ship), fit_globe.after(crate::universe::spawn_wreck).after(crate::ship::spawn_ship)))
            .add_systems(Update, (debug_board, take_helm))
            .add_systems(Update, (heave_to, crew_at_stations).after(crate::ship::ShipSim).before(crate::universe::fly_traffic_set));
    }
}

/// The pilot sits at the controls (animation: hands on the controls).
#[derive(Component)]
pub struct AtConsole;

/// Who's flying this ship.
#[derive(Component)]
pub struct Crewed {
    pub pilot: Entity,
}

/// What a crew member does aboard: shown when scanned, and decides how they
/// stand and move.
#[derive(Component, Clone, Copy, PartialEq, Debug)]
pub enum Role {
    Captain,
    Pilot,
    Navigator,
    Engineer,
    Security,
    Doctor,
    Cook,
    Worker,
    Passenger,
    /// Behind a shop's counter.
    Vendor,
    /// Lives here: out walking, shopping, sitting in the park.
    Resident,
}

impl Role {
    pub fn title(self) -> &'static str {
        match self {
            Role::Captain => "CAPTAIN",
            Role::Doctor => "DOCTOR",
            Role::Worker => "DECKHAND",
            Role::Pilot => "PILOT",
            Role::Navigator => "NAVIGATOR",
            Role::Engineer => "ENGINEER",
            Role::Security => "SECURITY",
            Role::Cook => "COOK",
            Role::Passenger => "PASSENGER",
            Role::Vendor => "SHOPKEEPER",
            Role::Resident => "RESIDENT",
        }
    }
    /// The animation they idle in.
    pub fn clip(self, seed: u32) -> &'static str {
        match self {
            Role::Captain => ["Idle_FoldArms_Loop", "Idle_Talking_Loop"][seed as usize % 2],
            Role::Doctor => ["Interact", "Idle_Loop"][seed as usize % 2],
            Role::Worker => ["Fixing_Kneeling", "Interact", "Idle_Lantern_Loop"][seed as usize % 3],
            Role::Pilot => "Driving_Loop",
            Role::Navigator => "Idle_TalkingPhone_Loop",
            Role::Engineer => ["Fixing_Kneeling", "Interact"][seed as usize % 2],
            Role::Security => "Pistol_Idle_Loop",
            Role::Cook => "Interact",
            Role::Passenger => "Sitting_Idle_Loop",
            Role::Vendor => ["Idle_Talking_Loop", "Interact", "Idle_FoldArms_Loop"][seed as usize % 3],
            Role::Resident => ["Idle_Loop", "Idle_FoldArms_Loop", "Idle_TalkingPhone_Loop", "Idle_Talking_Loop"][seed as usize % 4],
        }
    }
}

/// The chair model (Quaternius sci-fi chair): which way it faces, and how
/// big it's drawn (its seat should meet a seated person).
pub(crate) const CHAIR_FACING: f32 = 0.0;
pub(crate) const CHAIR_SCALE: f32 = 0.85;
/// Seated, a person's hips sit this far behind their feet (the seated clips'
/// pelvis offset): someone in a seat is placed this far forward of its
/// middle so they sit on it rather than in its backrest.
pub(crate) const SEAT_REACH: f32 = 0.33;

/// Sitting down (in a seat that's really there).
#[derive(Component)]
pub struct Seated;

/// Where a boarded ship's gangway meets its hull, and its captain's chair.
#[derive(Component)]
pub struct Fitted {
    pub skin: f32,
    pub half_len: f32,
}

#[allow(clippy::too_many_arguments)]
fn fit_out(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mats: Res<Mats>,
    seed: Res<crate::alien::UniverseSeed>,
    traffic: Query<(Entity, &Traffic, &crate::gear::Scannable)>,
    assets: Res<AssetServer>,
) {
    let m = mats.clone();
    // Panel materials from the SciFi Corridor kit (textures under
    // assets/models/corridor): base colour, normal, and an ORM map.
    let mut panel = |name: &str, tint: Color| {
        let dir = "models/corridor/textures";
        let lin = |s: &mut bevy::image::ImageLoaderSettings| {
            s.is_srgb = false;
            s.sampler = bevy::image::ImageSampler::Descriptor(bevy::image::ImageSamplerDescriptor { address_mode_u: bevy::image::ImageAddressMode::Repeat, address_mode_v: bevy::image::ImageAddressMode::Repeat, ..bevy::image::ImageSamplerDescriptor::linear() });
        };
        let rep = |s: &mut bevy::image::ImageLoaderSettings| {
            s.sampler = bevy::image::ImageSampler::Descriptor(bevy::image::ImageSamplerDescriptor { address_mode_u: bevy::image::ImageAddressMode::Repeat, address_mode_v: bevy::image::ImageAddressMode::Repeat, ..bevy::image::ImageSamplerDescriptor::linear() });
        };
        // Not every set has an ORM map (the white panels don't).
        let has_orm = crate::assets_dir().join(format!("{dir}/{name}_ORM.jpg")).exists();
        let orm = has_orm.then(|| assets.load_with_settings(format!("{dir}/{name}_ORM.jpg"), lin));
        materials.add(StandardMaterial {
            base_color: tint,
            base_color_texture: Some(assets.load_with_settings(format!("{dir}/{name}_BaseColor.jpg"), rep)),
            normal_map_texture: Some(assets.load_with_settings(format!("{dir}/{name}_Normal.jpg"), lin)),
            metallic_roughness_texture: orm.clone(),
            occlusion_texture: orm,
            metallic: if has_orm { 1.0 } else { 0.1 },
            perceptual_roughness: if has_orm { 1.0 } else { 0.55 },
            ..default()
        })
    };
    let walls = [panel("tile_panel_white", Color::WHITE), panel("tile_panel_grey", Color::WHITE), panel("tile_panel_blue", Color::WHITE), panel("tile_panel_orange", Color::WHITE)];
    let steel = panel("tile_steel", Color::WHITE);
    let ceiling = panel("tile_panel_grey", Color::srgb(0.8, 0.8, 0.82));
    let kit = |n: &str| assets.load::<Scene>(GltfAssetLabel::Scene(0).from_asset(format!("models/corridor/models/{n}.glb")));
    let (desk, locker, crate_small) = (kit("Console_Desk"), kit("Locker_Single"), kit("Crate_Small"));
    let chair: Handle<Scene> = assets.load(GltfAssetLabel::Scene(0).from_asset("models/props/chair/Prop_Chair.gltf"));
    let prop = |n: &str| assets.load::<Scene>(GltfAssetLabel::Scene(0).from_asset(format!("models/props/essentials/{n}.gltf")));
    let (shelves, barrel, medkit, ammo) = (prop("Prop_Shelves_WideTall"), prop("Prop_Barrel1"), prop("Prop_HealthPack"), prop("Prop_Ammo_Closed"));
    let reactor = materials.add(StandardMaterial { base_color: Color::BLACK, emissive: LinearRgba::rgb(1.5, 4.0, 9.0), ..default() });
    for (k, (ship, t, scan)) in traffic.iter().enumerate() {
        let len = scan.radius * 2.0;
        // Interior size, from the hull's length (small ships are cramped).
        let hw = (len * 0.045).clamp(1.8, 4.5);
        let hl = (len * 0.2).clamp(6.0, 22.0);
        // The hull: built from parts around the rooms, in a style that suits the ship.
        let ship_seed = seed.0.wrapping_add(k as u32 * 7919);
        // Whose ship it is: their own design line, mostly their own crew.
        let owner = match (hash3(ship_seed as i32, 2, 2, 5) * 4.0) as i32 {
            0 => Species::Tessari,
            1 => Species::Vorr,
            _ => Species::Human,
        };
        let hull_style = match owner {
            Species::Tessari => crate::shipgen::HullStyle::Blade,
            Species::Vorr => crate::shipgen::HullStyle::Bastion,
            _ => crate::shipgen::HullStyle::Spine,
        };
        let paint = crate::shipgen::Paint::new(&mut materials, &m, ship_seed);
        let _ = t.width;
        // Inside: clean modular panelling, each ship its own scheme.
        let style = Style { wall: walls[(ship_seed % 4) as usize].clone(), floor: steel.clone(), ceiling: ceiling.clone(), trim: m.trim.clone(), tile: 2.0 };
        let mut b = Builder { c: &mut commands, meshes: &mut meshes, parent: ship, deck: Default::default(), height: 2.7, style };
        // Where the gangway ends: the hull's skin amidships.
        let skin = crate::shipgen::traffic_hull(&mut b, &paint, ship_seed, hull_style, hw, hl, len);
        let bridge = -hl + 5.0;
        let eng = hl - 4.0;
        let hold = eng - 5.0;
        b.room(-hw, hw, -hl, hl, &m);
        // Bridge: a wide window forward, smaller ones down each side.
        b.wall_x(-hl, -hw, hw, &[crate::ship::window(-hw + 0.4, hw - 0.4, 0.95, 2.3)], &m);
        b.wall_z(-hw, -hl, hl, &[crate::ship::window(-hl + 0.6, bridge - 0.6, 1.1, 2.1)], &m);
        b.wall_z(hw, -hl, hl, &[crate::ship::window(-hl + 0.6, bridge - 0.6, 1.1, 2.1), door(-0.6, 0.6)], &m);
        b.wall_x(hl, -hw, hw, &[], &m);
        b.wall_x(bridge, -hw, hw, &[door(-0.6, 0.6)], &m);
        b.wall_x(hold, -hw, hw, &[door(-0.6, 0.6)], &m);
        b.wall_x(eng, -hw, hw, &[door(-0.6, 0.6)], &m);
        // Consoles under the windows, screens, the captain's chair you can fly from.
        // A row of console desks under the forward window.
        b.collide(Vec3::new(-hw + 0.3, 0.0, -hl + 0.15), Vec3::new(hw - 0.3, 0.85, -hl + 0.95));
        let n = (((2.0 * hw - 0.6) / 1.7).floor() as i32).max(1);
        for i in 0..n {
            let x = -(n - 1) as f32 * 0.85 + i as f32 * 1.7;
            b.spawn((SceneRoot(desk.clone()), Transform::from_xyz(x, 0.0, -hl + 0.55)));
        }
        for sx in [-1.0f32, 1.0] {
            b.solid(Vec3::new(sx * hw - 0.5 * sx.max(0.0) - 0.0, 0.0, -hl + 1.6).min(Vec3::new(sx * (hw - 0.6), 0.0, -hl + 1.6)), Vec3::new(sx * hw, 0.95, bridge - 1.2).max(Vec3::new(sx * (hw - 0.6), 0.95, bridge - 1.2)), &m.hull_dark, 1.0);
        }
        let helm = Vec3::new(0.0, 0.0, -hl + 2.0);
        b.deck.chairs.push(helm);
        b.deck.circles.push((helm.xz(), 0.45));
        b.spawn((SceneRoot(chair.clone()), Transform::from_translation(helm).with_rotation(Quat::from_rotation_y(CHAIR_FACING)).with_scale(Vec3::splat(CHAIR_SCALE))));
        b.light_strip(0.0, -hl + 0.5, bridge - 0.5, &m);
        // Corridor and quarters: bunks, a galley table.
        b.light_strip(0.0, bridge + 0.5, hold - 0.5, &m);
        let mut z = bridge + 1.0;
        while z + 2.2 < hold - 3.0 {
            b.solid(Vec3::new(-hw + 0.1, 0.4, z), Vec3::new(-hw + 1.0, 0.65, z + 2.0), &m.fabric, 1.0);
            z += 2.6;
        }
        b.solid(Vec3::new(hw - 1.6, 0.0, hold - 2.6), Vec3::new(hw - 0.4, 0.8, hold - 1.2), &m.hull_dark, 1.0);
        // Crew lockers down the starboard side of the corridor.
        let mut z = bridge + 3.0;
        while z < hold - 3.2 {
            if (z.abs() > 1.6) && !(z > hold - 2.9 && z < hold - 0.9) {
                b.spawn((SceneRoot(locker.clone()), Transform::from_xyz(hw - 0.32, 0.0, z).with_rotation(Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2))));
                b.collide(Vec3::new(hw - 0.62, 0.0, z - 0.3), Vec3::new(hw, 2.0, z + 0.3));
            }
            z += 0.62;
        }
        // Medbay: a treatment bed and a vitals screen, starboard behind the bridge.
        b.solid(Vec3::new(hw - 0.95, 0.0, bridge + 0.4), Vec3::new(hw - 0.1, 0.7, bridge + 2.4), &m.fabric, 1.0);
        b.screen(Vec3::new(hw - 0.05, 1.6, bridge + 1.4), Vec2::new(0.9, 0.5), &m.green_screen, Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2));
        // Hold and engineering: crates, and a reactor column.
        b.crates(Vec3::new(-hw + 0.2, 0.0, hold + 0.6), Vec3::new(-0.8, 1.9, eng - 0.4), &m, true);
        // Loose small crates on the other side of the hold.
        for (i, (dx, dz)) in [(0.0f32, 0.0f32), (0.7, 0.1), (0.3, 0.75), (0.35, 0.3)].iter().enumerate() {
            let y = if i == 3 { 0.66 } else { 0.0 };
            let p = Vec3::new(hw - 1.4 + dx, y, hold + 1.0 + dz);
            b.spawn((SceneRoot(crate_small.clone()), Transform::from_translation(p).with_rotation(Quat::from_rotation_y(i as f32 * 0.4))));
        }
        b.collide(Vec3::new(hw - 1.75, 0.0, hold + 0.65), Vec3::new(hw - 0.35, 0.7, hold + 2.1));
        // Racked shelving against the hold's starboard wall, ammo cases on it.
        let face_port = Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2);
        if eng - hold > 4.4 {
            let z = hold + 3.4;
            b.spawn((SceneRoot(shelves.clone()), Transform::from_xyz(hw - 0.3, 0.0, z).with_rotation(face_port).with_scale(Vec3::splat(0.95))));
            b.collide(Vec3::new(hw - 0.6, 0.0, z - 1.0), Vec3::new(hw, 2.6, z + 1.0));
            b.spawn((SceneRoot(ammo.clone()), Transform::from_xyz(hw - 0.3, 1.32, z - 0.4).with_rotation(face_port)));
        }
        // Coolant drums by the reactor.
        for (i, dz) in [0.9f32, 1.7].iter().enumerate() {
            let p = Vec3::new(-hw + 0.55, 0.0, eng + dz);
            b.spawn((SceneRoot(barrel.clone()), Transform::from_translation(p).with_rotation(Quat::from_rotation_y(i as f32))));
            b.deck.circles.push((p.xz(), 0.38));
        }
        // A trauma kit on the medbay wall.
        b.spawn((SceneRoot(medkit.clone()), Transform::from_xyz(hw - 0.12, 1.25, bridge + 2.6).with_rotation(face_port)));
        b.mesh(Cylinder::new(0.55, 2.6), &reactor, Transform::from_xyz(0.0, 1.3, (eng + hl) * 0.5));
        b.deck.circles.push((Vec2::new(0.0, (eng + hl) * 0.5), 0.75));
        b.point_light(Vec3::new(0.0, 2.3, -hl + 2.0), Color::srgb(0.6, 0.9, 1.0), 40_000.0, 8.0, false);
        b.point_light(Vec3::new(0.0, 2.3, 0.0), Color::srgb(1.0, 0.8, 0.55), 50_000.0, 10.0, false);
        b.point_light(Vec3::new(0.0, 2.2, (eng + hl) * 0.5), Color::srgb(0.5, 0.7, 1.0), 60_000.0, 8.0, false);
        // The gangway: from the starboard door out to the hull's skin, ending in the airlock.
        b.room(hw, skin, -1.2, 1.2, &m);
        b.wall_x(-1.2, hw, skin, &[], &m);
        b.wall_x(1.2, hw, skin, &[], &m);
        b.wall_z(skin, -1.2, 1.2, &[airlock(-0.7, 0.7, 1.0)], &m);
        // Its docking collar, out to where a visiting ship's collar meets it.
        let lock = b.deck.airlocks.len() - 1;
        b.collar(lock, 0.6, &m);
        b.light_strip(0.0, -1.0, 1.0, &m);
        let deck = std::mem::take(&mut b.deck);
        commands.entity(ship).insert((
            deck,
            Fitted { skin, half_len: hl },
            DockingPort {
                fixed: None,
                landing: false,
                entry: Some((Vec3::new(skin + 0.6, 0.0, 0.0), Vec3::X)),
                // Come alongside the starboard side, by the gangway.
                zone: (Vec3::new(skin - 5.0, -40.0, -hl - 40.0), Vec3::new(skin + 140.0, 40.0, hl + 40.0)),
                max_speed: 15.0,
                accepts: vec![HullClass::Freighter],
                occupant: None,
                extra: 0.0, theirs: 0.0,
            },
        ));

        // Crew, each with a job (and the odd passenger).
        let r = |j: i32| hash3(k as i32, j, 3, 913);
        let pick = |x: f32| -> Species {
            if x < 0.75 {
                return owner;
            }
            match ((x - 0.75) * 32.0) as i32 {
                0 => Species::Tessari,
                1 => Species::Vorr,
                2 => Species::Human,
                3 => Species::Oruun,
                4 => Species::Vorr,
                _ => Species::Human,
            }
        };
        // Everyone has a job and a post; small crews double up.
        let liner = scan.title == "PASSENGER LINER";
        let hauler = scan.title == "BULK HAULER";
        let pi = std::f32::consts::PI;
        let half = std::f32::consts::FRAC_PI_2;
        let mut crew = vec![
            (Role::Captain, Vec3::new(-0.9, 0.0, -hl + 2.9), 0.0),
            (Role::Pilot, Vec3::new(hw - 0.9, 0.0, -hl + 1.9), -half),
            (Role::Engineer, Vec3::new(0.9, 0.0, (eng + hl) * 0.5), half),
            (Role::Security, Vec3::new(hw - 0.8, 0.0, 1.6), half),
        ];
        if len > 30.0 {
            crew.push((Role::Navigator, Vec3::new(-hw + 0.9, 0.0, -hl + 1.9), half));
            crew.push((Role::Cook, Vec3::new(hw - 1.0, 0.0, hold - 3.2), pi));
        }
        if len > 40.0 || liner {
            crew.push((Role::Doctor, Vec3::new(hw - 1.4, 0.0, bridge + 1.5), half));
        }
        if hauler {
            crew.push((Role::Worker, Vec3::new(0.6, 0.0, hold + 1.5), -half));
            crew.push((Role::Worker, Vec3::new(-0.4, 0.0, eng - 1.2), half));
        }
        if t_armed(&t) && len > 40.0 {
            crew.push((Role::Security, Vec3::new(-hw * 0.4, 0.0, bridge + 1.2), 0.0));
        }
        if liner {
            for c in 0..4 {
                crew.push((Role::Passenger, Vec3::new(-hw + 1.3, 0.0, bridge + 1.6 + c as f32 * 2.0), -half));
            }
        }
        let mut pilot = None;
        for (c, (role, at, yaw)) in crew.into_iter().enumerate() {
            let species = pick(r(30 + c as i32));
            // (The Ixil don't sit.)
            let sits = matches!(role, Role::Pilot | Role::Passenger) && species != Species::Ixil;
            let fwd = Quat::from_rotation_y(yaw) * Vec3::NEG_Z;
            let place = if sits { at + fwd * SEAT_REACH } else { at };
            let who = spawn_person(&mut commands, &mut meshes, &mut materials, ship, species, place, yaw, 3000 + k as i32 * 11 + c as i32);
            if sits {
                commands.entity(who).insert(Seated);
            }
            commands.entity(who).insert((role, crate::gear::Scannable::new(role.title(), "Ship's crew, going about their work.", 1.2)));
            if role == Role::Pilot {
                commands.entity(who).insert(AtConsole);
                pilot = Some(who);
            }
            // Anyone sitting gets a seat under them.
            if sits {
                commands.spawn((SceneRoot(chair.clone()), Transform::from_translation(at).with_rotation(Quat::from_rotation_y(yaw + CHAIR_FACING)).with_scale(Vec3::splat(CHAIR_SCALE)), ChildOf(ship)));
            }
        }
        if let Some(pilot) = pilot {
            commands.entity(ship).insert(Crewed { pilot });
        }
    }
}

fn t_armed(t: &Traffic) -> bool {
    t.is_armed()
}

/// Sitting in a ship's captain's chair takes it over: it becomes yours to fly.
#[allow(clippy::type_complexity)]
fn take_helm(
    mut commands: Commands,
    player: Single<(&crate::player::Player, &ChildOf)>,
    ships: Query<(&Traffic, &Fitted, &crate::gear::Scannable), Without<crate::ship::Ship>>,
) {
    let (p, parent) = *player;
    if p.mode != crate::player::Mode::Piloting {
        return;
    }
    let ship = parent.parent();
    let Ok((t, fit, scan)) = ships.get(ship) else { return };
    let len = scan.radius * 2.0;
    let name: &'static str = Box::leak(scan.title.clone().into_boxed_str());
    let mut s = crate::ship::Ship::at_rest();
    s.vel = t.vel;
    // Big ships are sluggish, small ones nimble.
    let k = (30.0 / len).clamp(0.15, 1.6);
    let thr = crate::ship::Thrusters {
        main: 18.0 * k,
        retro: 6.0 * k,
        lateral: 4.0 * k,
        vertical: 4.0 * k,
        max_rate: Vec3::new(0.9, 0.7, 1.2) * k.sqrt(),
        ang_accel: 1.4 * k.sqrt(),
    };
    commands.entity(ship).remove::<Traffic>().insert((
        s,
        thr,
        HullClass::Freighter,
        crate::ship::Airlock { center: Vec3::new(fit.skin + 0.6, 0.0, 0.0), outward: Vec3::X },
        crate::physics::HullRadius(len * 0.3),
        crate::ship::Vessel { name, chase: Vec3::new(0.0, len * 0.35 + 4.0, fit.half_len + len * 0.9), bounds: (Vec3::splat(-len * 0.6), Vec3::splat(len * 0.6)) },
        crate::law::ShipHull,
    ));
}

/// Ships that aren't hostile hold position when you come alongside, so you
/// can dock; a ship whose pilot is dead just drifts.
fn heave_to(
    law: Res<crate::law::Law>,
    you: Res<crate::law::PlayerVessel>,
    mut traffic: Query<(&mut Traffic, &GlobalTransform, &crate::gear::Scannable, Option<&Crewed>, Option<&DockingPort>)>,
    health: Query<&Health>,
) {
    for (mut t, gt, scan, crew, port) in &mut traffic {
        let pilot_dead = crew.is_some_and(|c| health.get(c.pilot).is_ok_and(|h| !h.alive()));
        let docked_here = port.is_some_and(|p| p.occupant.is_some());
        let alongside = law.space <= 0.0 && you.0.is_some_and(|(_, p, _)| p.distance(gt.translation()) < scan.radius * 3.0 + 250.0);
        if pilot_dead || docked_here || alongside {
            t.hold();
        }
    }
}

/// Crew keep to their posts.
fn crew_at_stations() {}

/// Debug: BTF_BOARD=<n> puts you aboard the nth traffic ship at launch.
fn debug_board(
    mut commands: Commands,
    mut frame: Local<u32>,
    ships: Query<(Entity, &crate::gear::Scannable), (With<Traffic>, With<crate::ship::Deck>)>,
    mut player: Single<(Entity, &mut Transform, &mut crate::player::Player)>,
    globe: Query<Entity, With<crate::universe::Globe>>,
    names: Query<(Entity, &Name), With<crate::ship::Deck>>,
) {
    if std::env::var("BTF_BOARD").is_ok_and(|v| v == "liner") {
        *frame += 1;
        if *frame == 5 {
            if let Some(d) = names.iter().find(|(_, n)| n.as_str() == "Liner Astraea").map(|(e, _)| e) {
                let (pe, ref mut tf, ref mut p) = *player;
                p.mode = crate::player::Mode::Walking;
                tf.translation = Vec3::new(0.0, 0.0, 45.0);
                p.yaw = 0.0;
                commands.entity(pe).insert(ChildOf(d));
            }
        }
        return;
    }
    if std::env::var("BTF_BOARD").is_ok_and(|v| v == "sphere") {
        *frame += 1;
        if *frame == 5 {
            if let Ok(g) = globe.single() {
                let (pe, ref mut tf, ref mut p) = *player;
                p.mode = crate::player::Mode::Walking;
                tf.translation = Vec3::new(11.0, 0.0, 3.0);
                p.yaw = 1.2;
                // BTF_AT=x,z,yaw: somewhere else aboard.
                if let Some(n) = std::env::var("BTF_AT").ok().map(|v| v.split(',').filter_map(|x| x.parse::<f32>().ok()).collect::<Vec<_>>()).filter(|n| n.len() == 3) {
                    tf.translation = Vec3::new(n[0], 0.0, n[1]);
                    p.yaw = n[2];
                }
                commands.entity(pe).insert(ChildOf(g));
            }
        }
        return;
    }
    let Some(k) = std::env::var("BTF_BOARD").ok().and_then(|v| v.parse::<usize>().ok()) else { return };
    *frame += 1;
    if *frame != 5 {
        return;
    }
    let mut list: Vec<_> = ships.iter().collect();
    list.sort_by_key(|(e, _)| *e);
    let Some((e, scan)) = list.get(k) else { return };
    let hl = (scan.radius * 2.0 * 0.2).clamp(4.5, 22.0);
    let (pe, ref mut tf, ref mut p) = *player;
    p.mode = crate::player::Mode::Walking;
    p.yaw = 0.0;
    tf.translation = Vec3::new(-0.8, 0.0, -hl + 3.6);
    tf.rotation = Quat::IDENTITY;
    commands.entity(pe).insert(ChildOf(*e));
}

/// The green sphere, inside: an airlock collar on its skin, a long tube in,
/// a domed central hall around a glowing core, a ring of side chambers, and
/// whatever it is that crews it.
#[allow(clippy::too_many_arguments)]
fn fit_globe(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mats: Res<Mats>,
    globe: Single<Entity, With<crate::universe::Globe>>,
    assets: Res<AssetServer>,
) {
    let g = *globe;
    const SPECIMENS: [&str; 3] = ["models/aliens/Alien_Oculichrysalis.gltf", "models/aliens/Alien_Cyclop.gltf", "models/aliens/Alien_Scolitex.gltf"];
    let specimens = SPECIMENS.map(|f| assets.load::<Scene>(GltfAssetLabel::Scene(0).from_asset(f)));
    let tank_glass = materials.add(StandardMaterial { base_color: Color::srgba(0.3, 0.9, 0.45, 0.25), emissive: LinearRgba::rgb(0.1, 0.9, 0.25), alpha_mode: AlphaMode::Blend, perceptual_roughness: 0.05, reflectance: 0.8, ..default() });
    let m = mats.clone();
    let mut mat = |c: Color, e: LinearRgba, rough: f32| materials.add(StandardMaterial { base_color: c, emissive: e, perceptual_roughness: rough, metallic: 0.5, ..default() });
    let wall = mat(Color::srgb(0.08, 0.16, 0.1), LinearRgba::rgb(0.0, 0.04, 0.01), 0.25);
    let floor = mat(Color::srgb(0.05, 0.09, 0.06), LinearRgba::BLACK, 0.4);
    let rib = mat(Color::srgb(0.1, 0.25, 0.14), LinearRgba::rgb(0.05, 0.6, 0.15), 0.2);
    let core = mat(Color::BLACK, LinearRgba::rgb(1.0, 14.0, 3.0), 1.0);
    let style = Style { wall: wall.clone(), floor: floor.clone(), ceiling: wall.clone(), trim: rib.clone(), tile: 6.0 };
    let mut b = Builder { c: &mut commands, meshes: &mut meshes, parent: g, deck: Default::default(), height: 7.0, style };
    // Central hall.
    b.room(-14.0, 14.0, -14.0, 14.0, &m);
    // The helm: a high seat facing forward, a curved console of green light.
    // Dead, the sphere answers to whoever sits here.
    {
        let helm = Vec3::new(0.0, 0.0, -8.0);
        b.deck.chairs.push(helm);
        b.deck.circles.push((helm.xz(), 0.5));
        b.mesh(Cylinder::new(0.18, 0.5), &m.trim, Transform::from_translation(helm + Vec3::Y * 0.25));
        b.mesh(Cuboid::new(0.7, 0.14, 0.7), &m.hull_dark, Transform::from_translation(helm + Vec3::Y * 0.55));
        b.mesh(Cuboid::new(0.7, 1.3, 0.12), &m.hull_dark, Transform::from_translation(helm + Vec3::new(0.0, 1.2, 0.33)));
        for k in -2..=2 {
            let a = k as f32 * 0.32;
            let p = helm + Vec3::new(a.sin() * 1.6, 0.0, -a.cos() * 1.6);
            b.solid(p + Vec3::new(-0.3, 0.0, -0.15), p + Vec3::new(0.3, 0.9, 0.15), &m.hull_dark, 1.0);
            b.screen(p + Vec3::new(0.0, 1.0, 0.05), Vec2::new(0.5, 0.3), &m.green_screen, Quat::from_rotation_y(-a) * Quat::from_rotation_x(-0.5));
        }
    }
    b.wall_x(-14.0, -14.0, 14.0, &[door(-1.0, 1.0)], &m);
    b.wall_x(14.0, -14.0, 14.0, &[door(-1.0, 1.0)], &m);
    b.wall_z(-14.0, -14.0, 14.0, &[door(-1.0, 1.0)], &m);
    b.wall_z(14.0, -14.0, 14.0, &[door(-1.0, 1.0)], &m);
    // The core: a column of green light, ringed by consoles.
    b.mesh(Cylinder::new(1.6, 7.0), &core, Transform::from_xyz(0.0, 3.5, 0.0));
    b.deck.circles.push((Vec2::ZERO, 2.2));
    for k in 0..8 {
        let a = k as f32 / 8.0 * std::f32::consts::TAU;
        let at = Vec3::new(a.cos() * 6.0, 0.0, a.sin() * 6.0);
        b.mesh(Cuboid::new(1.2, 1.0, 0.5), &rib, Transform::from_translation(at + Vec3::Y * 0.5).with_rotation(Quat::from_rotation_y(-a + std::f32::consts::FRAC_PI_2)));
        b.deck.circles.push((at.xz(), 0.6));
        // Ribs up the walls, like the inside of a shell.
        let w = Vec3::new(a.cos() * 13.6, 3.5, a.sin() * 13.6);
        b.mesh(Cuboid::new(0.4, 7.0, 0.4), &rib, Transform::from_translation(w));
    }
    b.point_light(Vec3::new(0.0, 5.5, 0.0), Color::srgb(0.3, 1.0, 0.45), 600_000.0, 24.0, false);
    // Side chambers through each doorway (the east one leads to the airlock tube).
    b.height = 4.0;
    for (x0, x1, z0, z1) in [(-24.0, -14.0, -6.0, 6.0), (-6.0, 6.0, -24.0, -14.0), (-6.0, 6.0, 14.0, 24.0)] {
        b.room(x0, x1, z0, z1, &m);
        // Skip the wall shared with the hall: the hall's own wall has the doorway.
        if z0 != 14.0 {
            b.wall_x(z0, x0, x1, &[], &m);
        }
        if z1 != -14.0 {
            b.wall_x(z1, x0, x1, &[], &m);
        }
        b.wall_z(x0, z0, z1, &[], &m);
        if x1 != -14.0 {
            b.wall_z(x1, z0, z1, &[], &m);
        }
        let c = Vec3::new((x0 + x1) * 0.5, 0.0, (z0 + z1) * 0.5);
        b.point_light(c + Vec3::Y * 3.3, Color::srgb(0.3, 1.0, 0.5), 80_000.0, 12.0, false);
        // Specimen tanks: something alive (or once alive) floating in each.
        for (k, dx) in [-2.5f32, 0.0, 2.5].iter().enumerate() {
            let along_x = (x1 - x0) > (z1 - z0);
            let tc = c + if along_x { Vec3::new(*dx, 0.0, 0.0) } else { Vec3::new(0.0, 0.0, *dx) };
            b.mesh(Cylinder::new(0.95, 0.3), &rib, Transform::from_translation(tc + Vec3::Y * 0.15));
            b.mesh(Cylinder::new(0.95, 0.3), &rib, Transform::from_translation(tc + Vec3::Y * 3.55));
            let glass = b.mesh(Cylinder::new(0.85, 3.1).mesh().resolution(32).build(), &tank_glass, Transform::from_translation(tc + Vec3::Y * 1.85));
            b.c.entity(glass).insert(bevy::light::NotShadowCaster);
            let scale = [0.9, 1.1, 0.55][k];
            // Alive in there: each drifts through its own idle (skins.rs binds
            // and plays its clips, like the creatures outside).
            let holder = b.spawn((crate::skins::Reskinned, Transform::from_translation(tc + Vec3::Y * 0.6).with_rotation(Quat::from_rotation_y(k as f32 * 1.7)), Visibility::default()));
            b.c.spawn((crate::skins::SkinModel, crate::skins::ModelFile(SPECIMENS[k]), SceneRoot(specimens[k].clone()), Transform::from_scale(Vec3::splat(scale)), Visibility::default(), ChildOf(holder)));
            b.deck.circles.push((tc.xz(), 1.0));
        }
        let _ = &core;
    }
    // The tube out to the skin, and the collar's airlock.
    let skin = 40.0;
    b.room(14.0, skin, -1.6, 1.6, &m);
    b.wall_x(-1.6, 14.0, skin, &[], &m);
    b.wall_x(1.6, 14.0, skin, &[], &m);
    b.wall_z(skin, -1.6, 1.6, &[airlock(-0.8, 0.8, 1.0)], &m);
    let lock = b.deck.airlocks.len() - 1;
    b.collar(lock, 0.6, &m);
    for k in 0..8 {
        b.mesh(Torus::new(1.55, 1.75), &rib, Transform::from_xyz(16.0 + k as f32 * 3.0, 2.0, 0.0).with_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)));
    }
    b.point_light(Vec3::new(27.0, 3.0, 0.0), Color::srgb(0.3, 1.0, 0.45), 60_000.0, 14.0, false);
    let deck = std::mem::take(&mut b.deck);
    commands.entity(g).insert((
        deck,
        crate::moon::NoAir,
        DockingPort {
            fixed: None,
            landing: false,
            entry: Some((Vec3::new(skin + 0.6, 0.0, 0.0), Vec3::X)),
            zone: (Vec3::new(skin - 5.0, -60.0, -60.0), Vec3::new(skin + 160.0, 60.0, 60.0)),
            max_speed: 15.0,
            accepts: vec![HullClass::Freighter],
            occupant: None,
            extra: 0.0, theirs: 0.0,
        },
    ));
    // Its crew: whatever this universe's strangest species are.
    let seed = 0x5EED;
    // The insectoid Ixil: this is their ship, and the only place they're found.
    let _ = seed;
    let crew: [(Species, Role, Vec3, f32); 8] = [
        (Species::Ixil, Role::Pilot, Vec3::new(4.5, 0.0, 4.5), 2.4),
        (Species::Ixil, Role::Engineer, Vec3::new(-4.5, 0.0, -4.5), -0.8),
        (Species::Ixil, Role::Navigator, Vec3::new(-4.0, 0.0, 5.0), 0.0),
        (Species::Ixil, Role::Security, Vec3::new(6.0, 0.0, -3.0), 1.0),
        (Species::Ixil, Role::Security, Vec3::new(9.0, 0.0, -8.0), 0.5),
        (Species::Ixil, Role::Passenger, Vec3::new(-19.0, 0.0, 0.0), 1.57),
        (Species::Ixil, Role::Engineer, Vec3::new(0.0, 0.0, -19.0), 0.0),
        (Species::Ixil, Role::Cook, Vec3::new(0.0, 0.0, 19.0), 3.1),
    ];
    for (k, (sp, role, at, yaw)) in crew.into_iter().enumerate() {
        let who = spawn_person(&mut commands, &mut meshes, &mut materials, g, sp, at, yaw, 7000 + k as i32);
        commands.entity(who).insert((role, crate::gear::Scannable::new(role.title(), "Crew of the green sphere. They watch you, and say nothing.", 1.2)));
    }
}
