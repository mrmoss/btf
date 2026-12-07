//! Procedural humanoids. Bodies are lofted from elliptical cross-sections
//! (so they read as sculpted forms rather than stacked boxes) and hang off a
//! joint hierarchy that can be animated (the player's walk cycle) or posed
//! (the long-dead giants aboard the derelict).
//!
//! Frame: feet at y = 0, facing -Z, about 1.78 m tall at scale 1.

use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};

#[derive(Clone, Copy)]
pub struct Ring {
    pub y: f32,
    pub rx: f32,
    pub rz: f32,
    /// Centre offset (z positive = toward the back).
    pub cz: f32,
}

const fn r(y: f32, rx: f32, rz: f32, cz: f32) -> Ring {
    Ring { y, rx, rz, cz }
}

/// Lofts a closed, capped tube through `rings`. `power` > 2 squares off the
/// cross-section (torsos), 2 is a true ellipse.
pub fn loft(rings: &[Ring], segs: u32, power: f32) -> Mesh {
    let mut pos: Vec<[f32; 3]> = Vec::new();
    let mut idx: Vec<u32> = Vec::new();
    let e = 2.0 / power;
    for ring in rings {
        for s in 0..segs {
            let t = s as f32 / segs as f32 * std::f32::consts::TAU;
            let (c, sn) = (t.cos(), t.sin());
            let x = c.signum() * c.abs().powf(e) * ring.rx;
            let z = sn.signum() * sn.abs().powf(e) * ring.rz + ring.cz;
            pos.push([x, ring.y, z]);
        }
    }
    let n = rings.len() as u32;
    let tri = |a: u32, b: u32, c: u32, outward: Vec3, pos: &Vec<[f32; 3]>, idx: &mut Vec<u32>| {
        let (pa, pb, pc) = (Vec3::from(pos[a as usize]), Vec3::from(pos[b as usize]), Vec3::from(pos[c as usize]));
        if (pb - pa).cross(pc - pa).dot(outward) >= 0.0 {
            idx.extend([a, b, c]);
        } else {
            idx.extend([a, c, b]);
        }
    };
    for i in 0..n - 1 {
        let ci = Vec3::new(0.0, rings[i as usize].y, rings[i as usize].cz);
        for s in 0..segs {
            let a = i * segs + s;
            let b = i * segs + (s + 1) % segs;
            let c = (i + 1) * segs + s;
            let d = (i + 1) * segs + (s + 1) % segs;
            let out = Vec3::from(pos[a as usize]) - ci;
            let out = Vec3::new(out.x, 0.0, out.z);
            tri(a, c, b, out, &pos, &mut idx);
            tri(b, c, d, out, &pos, &mut idx);
        }
    }
    // Caps.
    for (ring_i, other) in [(0u32, 1u32), (n - 1, n - 2)] {
        let rr = rings[ring_i as usize];
        let center = pos.len() as u32;
        pos.push([0.0, rr.y, rr.cz]);
        let dir = Vec3::Y * (rr.y - rings[other as usize].y).signum();
        for s in 0..segs {
            tri(center, ring_i * segs + s, ring_i * segs + (s + 1) % segs, dir, &pos, &mut idx);
        }
    }
    let uvs = vec![[0.0f32, 0.0]; pos.len()];
    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_indices(Indices::U32(idx));
    mesh.compute_smooth_normals();
    mesh
}

/// Body joints, in hierarchy order.
#[derive(Component, Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Joint {
    Pelvis,
    Spine,
    Neck,
    Shoulder(Side),
    Elbow(Side),
    Hip(Side),
    Knee(Side),
    Ankle(Side),
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Side {
    Left,
    Right,
}

impl Side {
    pub fn sign(self) -> f32 {
        match self {
            Side::Left => -1.0,
            Side::Right => 1.0,
        }
    }
}

pub struct Look {
    pub skin: Handle<StandardMaterial>,
    pub suit: Handle<StandardMaterial>,
    pub trim: Handle<StandardMaterial>,
    pub boots: Handle<StandardMaterial>,
    pub hair: Option<Handle<StandardMaterial>>,
    pub eyes: Handle<StandardMaterial>,
    /// Bulk multiplier on girth (1 = average build).
    pub build: f32,
    /// Bare-headed giants get a smooth, heavier skull and no ears.
    pub giant: bool,
    /// Ribbed armour bands over the suit.
    pub ribbed: bool,
    /// Work kit: hard-shell helmet, harness, pack, hi-vis bands, gloves.
    pub spacesuit: Option<SpaceKit>,
    pub physique: Physique,
}

pub struct SpaceKit {
    pub shell: Handle<StandardMaterial>,
    pub visor: Handle<StandardMaterial>,
    /// Hi-vis reflective bands and hose caps.
    pub gear: Handle<StandardMaterial>,
    pub metal: Handle<StandardMaterial>,
    pub gloves: Handle<StandardMaterial>,
    pub lamp: Handle<StandardMaterial>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hair {
    Cropped,
    Long,
    Mid,
}

/// Body proportions, as multipliers on an average build.
#[derive(Clone, Copy, Debug)]
pub struct Physique {
    pub shoulder: f32,
    pub chest: f32,
    pub waist: f32,
    pub hip: f32,
    pub limb: f32,
    pub neck: f32,
    pub jaw: f32,
    pub bust: f32,
    pub height: f32,
    pub hair: Hair,
}

impl Default for Physique {
    fn default() -> Self {
        Self { shoulder: 1.0, chest: 1.0, waist: 1.0, hip: 1.0, limb: 1.0, neck: 1.0, jaw: 1.0, bust: 0.0, height: 1.0, hair: Hair::Cropped }
    }
}

impl Physique {
    pub fn male() -> Self {
        Self { shoulder: 1.2, chest: 1.12, waist: 1.04, hip: 0.96, limb: 1.16, neck: 1.25, jaw: 1.12, bust: 0.0, height: 1.03, hair: Hair::Cropped }
    }
    pub fn female() -> Self {
        Self { shoulder: 0.92, chest: 0.94, waist: 0.84, hip: 1.12, limb: 0.9, neck: 0.88, jaw: 0.9, bust: 1.0, height: 0.96, hair: Hair::Long }
    }
    pub fn androgynous() -> Self {
        Self { shoulder: 1.02, chest: 0.98, waist: 0.92, hip: 1.0, limb: 0.96, neck: 0.98, jaw: 0.98, bust: 0.0, height: 1.0, hair: Hair::Mid }
    }
}

/// Helmet pieces (hidden where there's air) and hair (hidden under it).
#[derive(Component)]
pub struct HelmetPart;
#[derive(Component)]
pub struct HairPart;

/// Static pose: rotation per joint (missing = rest).
pub type Pose = Vec<(Joint, Quat)>;

/// Key joints of a spawned humanoid, for attaching extra parts.
#[derive(Clone, Copy)]
pub struct Parts {
    pub root: Entity,
    #[allow(dead_code)]
    pub pelvis: Entity,
    pub spine: Entity,
    #[allow(dead_code)]
    pub neck: Entity,
}

/// Spawns a humanoid under `parent`, returns the root. Joint entities carry
/// [`Joint`] so systems can animate them.
pub fn spawn(commands: &mut Commands, meshes: &mut Assets<Mesh>, parent: Entity, look: &Look, transform: Transform, pose: &Pose) -> Entity {
    spawn_parts(commands, meshes, parent, look, transform, pose).root
}

pub fn spawn_parts(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    parent: Entity,
    look: &Look,
    transform: Transform,
    pose: &Pose,
) -> Parts {
    let b = look.build;
    let ph = look.physique;
    let posed = |j: Joint| pose.iter().find(|(k, _)| *k == j).map(|(_, q)| *q).unwrap_or(Quat::IDENTITY);
    let root = commands.spawn((transform.with_scale(transform.scale * ph.height), Visibility::default(), ChildOf(parent))).id();
    let mut mesh = |commands: &mut Commands, parent: Entity, m: Mesh, mat: &Handle<StandardMaterial>, t: Transform| {
        commands.spawn((Mesh3d(meshes.add(m)), MeshMaterial3d(mat.clone()), t, ChildOf(parent))).id()
    };
    let joint = |commands: &mut Commands, parent: Entity, j: Joint, at: Vec3| {
        commands
            .spawn((j, Transform::from_translation(at).with_rotation(posed(j)), Visibility::default(), ChildOf(parent)))
            .id()
    };

    // Pelvis and hips.
    let pelvis = joint(commands, root, Joint::Pelvis, Vec3::new(0.0, 0.98, 0.0));
    let hips = [
        r(-0.12, 0.15 * b * ph.hip, 0.1 * b, 0.0),
        r(-0.04, 0.17 * b * ph.hip, 0.115 * b, 0.0),
        r(0.06, 0.16 * b * ph.waist.max(ph.hip * 0.9), 0.11 * b, 0.0),
    ];
    mesh(commands, pelvis, loft(&hips, 20, 2.4), &look.suit, Transform::default());
    mesh(commands, pelvis, loft(&[r(0.035, 0.168 * b, 0.115 * b, 0.0), r(0.085, 0.17 * b, 0.117 * b, 0.0)], 20, 2.4), &look.trim, Transform::default());

    // Torso: waist, ribcage, chest, shoulders.
    let spine = joint(commands, pelvis, Joint::Spine, Vec3::new(0.0, 0.06, 0.0));
    let torso = [
        r(0.0, 0.15 * b * ph.waist, 0.105 * b, 0.0),
        r(0.12, 0.145 * b * ph.waist, 0.1 * b * ph.waist, 0.0),
        r(0.24, 0.165 * b * (ph.chest + ph.waist) * 0.5, 0.115 * b * ph.chest, -0.01),
        r(0.34, 0.18 * b * ph.chest, 0.12 * b * ph.chest, -0.015),
        r(0.42, 0.2 * b * ph.shoulder, 0.11 * b * ph.chest, 0.0),
        r(0.47, 0.17 * b * ph.shoulder, 0.09 * b, 0.01),
        r(0.5, 0.07 * b * ph.neck, 0.06 * b * ph.neck, 0.01),
    ];
    mesh(commands, spine, loft(&torso, 24, 2.6), &look.suit, Transform::default());
    if ph.bust > 0.0 {
        for sx in [-1.0f32, 1.0] {
            mesh(commands, spine, Sphere::new(0.06 * ph.bust).mesh().uv(12, 8), &look.suit, Transform::from_xyz(sx * 0.065, 0.32, -0.095 * ph.chest).with_scale(Vec3::new(1.0, 0.9, 0.75)));
        }
    }
    if look.ribbed {
        for k in 0..5 {
            let y = 0.1 + k as f32 * 0.07;
            let w = torso[2].rx * (1.02 + 0.04 * (k as f32 - 2.0).abs().min(1.0));
            mesh(commands, spine, loft(&[r(y, w + 0.008, 0.125 * b, -0.01), r(y + 0.03, w + 0.008, 0.125 * b, -0.01)], 20, 2.6), &look.trim, Transform::default());
        }
    } else if let Some(kit) = &look.spacesuit {
        // Work harness: shoulder straps, chest pockets, a compact life-support
        // pack with hose caps, a neck ring for the helmet seal.
        let front = -0.125 * b * ph.chest;
        for sx in [-1.0f32, 1.0] {
            mesh(commands, spine, Cuboid::new(0.045, 0.36, 0.02).into(), &look.trim, Transform::from_xyz(sx * 0.085 * ph.shoulder, 0.28, front).with_rotation(Quat::from_rotation_z(sx * 0.12)));
            mesh(commands, spine, Cuboid::new(0.075, 0.085, 0.03).into(), &look.trim, Transform::from_xyz(sx * 0.075, 0.25, front - 0.012));
            mesh(commands, spine, Cuboid::new(0.075, 0.012, 0.032).into(), &kit.gear, Transform::from_xyz(sx * 0.075, 0.29, front - 0.012));
        }
        mesh(commands, spine, Cuboid::new(0.28 * b * ph.shoulder, 0.34, 0.1).into(), &look.trim, Transform::from_xyz(0.0, 0.28, 0.16 * b * ph.chest));
        mesh(commands, spine, Cuboid::new(0.2, 0.06, 0.11).into(), &kit.metal, Transform::from_xyz(0.0, 0.4, 0.165 * b * ph.chest));
        for sx in [-0.09, 0.09] {
            mesh(commands, spine, Cylinder::new(0.022, 0.05).into(), &kit.gear, Transform::from_xyz(sx, 0.46, 0.15 * b * ph.chest));
        }
        mesh(commands, spine, Torus::new(0.07 * b * ph.neck, 0.1 * b * ph.neck).into(), &kit.metal, Transform::from_xyz(0.0, 0.5, 0.01));
        // Belt pouches.
        for (sx, z) in [(-0.14f32, -0.06), (0.14, -0.06), (0.0, 0.12)] {
            mesh(commands, pelvis, Cuboid::new(0.07, 0.08, 0.05).into(), &look.trim, Transform::from_xyz(sx * ph.hip, 0.04, z * ph.hip + if z < 0.0 { -0.06 } else { 0.0 }));
        }
    } else {
        // Collar and shoulder stripe on the jumpsuit.
        mesh(commands, spine, loft(&[r(0.46, 0.072 * b, 0.062 * b, 0.005), r(0.53, 0.068 * b, 0.06 * b, 0.005)], 16, 2.0), &look.trim, Transform::default());
    }

    // Neck and head.
    let neck = joint(commands, spine, Joint::Neck, Vec3::new(0.0, 0.5, 0.01));
    mesh(commands, neck, loft(&[r(-0.02, 0.05 * b * ph.neck, 0.055 * b * ph.neck, 0.0), r(0.08, 0.048 * b * ph.neck, 0.05 * b * ph.neck, 0.0)], 14, 2.0), &look.skin, Transform::default());
    let hs = if look.giant { 1.06 } else { 1.0 };
    let head = [
        r(0.05, 0.035 * ph.jaw, 0.04, -0.03),   // chin
        r(0.075, 0.06 * ph.jaw, 0.07, -0.005),  // jaw
        r(0.11, 0.072 * ph.jaw.max(1.0), 0.09, 0.005),
        r(0.15, 0.077 * hs, 0.1 * hs, 0.01),  // cheekbones
        r(0.19, 0.08 * hs, 0.105 * hs, 0.015), // brow
        r(0.23, 0.077 * hs, 0.104 * hs, 0.02),
        r(0.265, 0.064 * hs, 0.088 * hs, 0.025),
        r(0.29, 0.038 * hs, 0.055 * hs, 0.025),
        r(0.3, 0.008, 0.01, 0.025),
    ];
    mesh(commands, neck, loft(&head, 22, 2.0), &look.skin, Transform::default());
    // Nose, brow ridge, eyes, ears.
    mesh(commands, neck, loft(&[r(0.14, 0.012, 0.012, -0.093), r(0.175, 0.014, 0.018, -0.1), r(0.19, 0.01, 0.01, -0.095)], 8, 2.0), &look.skin, Transform::default());
    mesh(commands, neck, Cuboid::new(0.13, 0.018, 0.02).into(), &look.skin, Transform::from_xyz(0.0, 0.193, -0.088));
    for s in [-1.0f32, 1.0] {
        mesh(commands, neck, Sphere::new(0.011).mesh().uv(8, 6), &look.eyes, Transform::from_xyz(s * 0.032, 0.178, -0.083));
        if !look.giant {
            mesh(commands, neck, Sphere::new(0.022).mesh().uv(8, 6), &look.skin, Transform::from_xyz(s * 0.078, 0.17, 0.012).with_scale(Vec3::new(0.35, 1.2, 0.8)));
        }
    }
    if let Some(hair) = &look.hair {
        let cap = [r(0.17, 0.083, 0.106, 0.03), r(0.22, 0.083, 0.108, 0.025), r(0.27, 0.068, 0.092, 0.025), r(0.305, 0.03, 0.05, 0.025)];
        let e = mesh(commands, neck, loft(&cap, 20, 2.0), hair, Transform::default());
        commands.entity(e).insert(HairPart);
        match ph.hair {
            Hair::Long => {
                // Tied back in a long tail.
                let tail = loft(&[r(0.22, 0.03, 0.03, 0.1), r(0.12, 0.035, 0.03, 0.12), r(-0.05, 0.025, 0.02, 0.13), r(-0.12, 0.01, 0.01, 0.12)], 10, 2.0);
                let e = mesh(commands, neck, tail, hair, Transform::default());
                commands.entity(e).insert(HairPart);
            }
            Hair::Mid => {
                let sides = [r(0.24, 0.088, 0.11, 0.03), r(0.12, 0.086, 0.1, 0.035), r(0.09, 0.07, 0.08, 0.04)];
                let e = mesh(commands, neck, loft(&sides, 20, 2.0), hair, Transform::default());
                commands.entity(e).insert(HairPart);
            }
            Hair::Cropped => {}
        }
    }
    if let Some(kit) = &look.spacesuit {
        // Hard-shell work helmet: shell, clear visor, ear cups, a headlamp.
        let mut part = |commands: &mut Commands, m: Mesh, mat: &Handle<StandardMaterial>, t: Transform| {
            let e = mesh(commands, neck, m, mat, t);
            commands.entity(e).insert(HelmetPart);
        };
        part(commands, Sphere::new(0.16).mesh().uv(24, 16), &kit.shell, Transform::from_xyz(0.0, 0.19, 0.01).with_scale(Vec3::new(1.0, 0.95, 1.1)));
        part(commands, Sphere::new(0.15).mesh().uv(24, 16), &kit.visor, Transform::from_xyz(0.0, 0.15, -0.035).with_scale(Vec3::new(0.95, 0.72, 0.9)));
        part(commands, Cuboid::new(0.3, 0.025, 0.04).into(), &kit.shell, Transform::from_xyz(0.0, 0.26, -0.15));
        part(commands, Cuboid::new(0.05, 0.03, 0.03).into(), &kit.lamp, Transform::from_xyz(0.0, 0.29, -0.16));
        for sx in [-1.0f32, 1.0] {
            part(commands, Cylinder::new(0.045, 0.04).into(), &kit.metal, Transform::from_xyz(sx * 0.165, 0.16, 0.0).with_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)));
        }
    }

    // Arms.
    for side in [Side::Left, Side::Right] {
        let sg = side.sign();
        let shoulder = joint(commands, spine, Joint::Shoulder(side), Vec3::new(sg * 0.2 * b * ph.shoulder, 0.42, 0.0));
        let b = b * ph.limb;
        mesh(commands, shoulder, Sphere::new(0.062 * b).mesh().uv(12, 8), &look.suit, Transform::default());
        let upper = [r(0.0, 0.058 * b, 0.06 * b, 0.0), r(-0.12, 0.054 * b, 0.057 * b, 0.0), r(-0.27, 0.042 * b, 0.045 * b, 0.0)];
        mesh(commands, shoulder, loft(&upper, 14, 2.0), &look.suit, Transform::default());
        if !look.ribbed {
            let band = look.spacesuit.as_ref().map(|k| &k.gear).unwrap_or(&look.trim);
            mesh(commands, shoulder, loft(&[r(-0.07, 0.06 * b, 0.062 * b, 0.0), r(-0.1, 0.059 * b, 0.061 * b, 0.0)], 14, 2.0), band, Transform::default());
        }
        let elbow = joint(commands, shoulder, Joint::Elbow(side), Vec3::new(0.0, -0.28, 0.0));
        let fore = [r(0.0, 0.042 * b, 0.045 * b, 0.0), r(-0.08, 0.045 * b, 0.042 * b, 0.0), r(-0.24, 0.033 * b, 0.028 * b, 0.0)];
        mesh(commands, elbow, loft(&fore, 14, 2.0), &look.suit, Transform::default());
        // Hand: flattened palm with a thumb.
        let hand = [r(-0.235, 0.028 * b, 0.022, 0.0), r(-0.28, 0.04 * b, 0.016, 0.0), r(-0.33, 0.036 * b, 0.013, 0.0), r(-0.36, 0.02 * b, 0.01, 0.0)];
        let mut hand_mesh = loft(&hand, 12, 2.4);
        // Palms face the body.
        hand_mesh.rotate_by(Quat::from_rotation_y(std::f32::consts::FRAC_PI_2));
        let hand_mat = look.spacesuit.as_ref().map(|k| &k.gloves).unwrap_or(&look.skin);
        mesh(commands, elbow, hand_mesh, hand_mat, Transform::default());
        if look.spacesuit.is_some() {
            // Gauntlet cuff.
            mesh(commands, elbow, loft(&[r(-0.17, 0.045 * b, 0.045 * b, 0.0), r(-0.245, 0.05 * b, 0.05 * b, 0.0)], 14, 2.0), hand_mat, Transform::default());
        }
        mesh(
            commands,
            elbow,
            loft(&[r(0.0, 0.012, 0.012, 0.0), r(-0.06, 0.01, 0.01, 0.0)], 8, 2.0),
            hand_mat,
            Transform::from_xyz(-sg * 0.005, -0.265, -0.03).with_rotation(Quat::from_rotation_x(0.5)),
        );
    }

    // Legs.
    for side in [Side::Left, Side::Right] {
        let sg = side.sign();
        let hip = joint(commands, pelvis, Joint::Hip(side), Vec3::new(sg * 0.095 * b * ph.hip, -0.04, 0.0));
        let b = b * (ph.limb + ph.hip) * 0.5;
        let thigh = [r(0.04, 0.085 * b, 0.09 * b, 0.0), r(-0.12, 0.08 * b, 0.085 * b, -0.005), r(-0.3, 0.06 * b, 0.065 * b, 0.0), r(-0.44, 0.05 * b, 0.055 * b, 0.0)];
        mesh(commands, hip, loft(&thigh, 16, 2.0), &look.suit, Transform::default());
        let knee = joint(commands, hip, Joint::Knee(side), Vec3::new(0.0, -0.44, 0.0));
        let calf = [r(0.0, 0.052 * b, 0.056 * b, 0.0), r(-0.1, 0.055 * b, 0.065 * b, 0.01), r(-0.28, 0.042 * b, 0.045 * b, 0.0), r(-0.4, 0.035 * b, 0.038 * b, 0.0)];
        mesh(commands, knee, loft(&calf, 16, 2.0), &look.suit, Transform::default());
        if let Some(kit) = &look.spacesuit {
            // Knee pad and a hi-vis band on the shin.
            mesh(commands, knee, Cuboid::new(0.09 * b, 0.11, 0.04).into(), &look.trim, Transform::from_xyz(0.0, -0.02, -0.055 * b));
            mesh(commands, knee, loft(&[r(-0.2, 0.05 * b, 0.058 * b, 0.005), r(-0.23, 0.049 * b, 0.056 * b, 0.005)], 14, 2.0), &kit.gear, Transform::default());
        }
        let ankle = joint(commands, knee, Joint::Ankle(side), Vec3::new(0.0, -0.42, 0.0));
        // Boot: shaft plus a foot lofted along the ground.
        mesh(commands, ankle, loft(&[r(0.12, 0.048 * b, 0.05 * b, 0.0), r(-0.02, 0.05 * b, 0.055 * b, 0.0)], 14, 2.0), &look.boots, Transform::default());
        let mut foot = loft(&[r(0.05, 0.045, 0.035, 0.0), r(-0.05, 0.05, 0.05, 0.0), r(-0.16, 0.045, 0.04, 0.0), r(-0.2, 0.025, 0.02, 0.0)], 12, 2.6);
        foot.rotate_by(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2));
        mesh(commands, ankle, foot, &look.boots, Transform::from_xyz(0.0, -0.065, -0.01).with_scale(Vec3::new(1.0, 0.7, 1.0)));
    }
    Parts { root, pelvis, spine, neck }
}

/// Walk cycle: `phase` advances with distance, `amount` fades it in and out.
pub fn walk_pose(joint: Joint, phase: f32, amount: f32, breathe: f32) -> Quat {
    let s = phase.sin();
    match joint {
        Joint::Pelvis => Quat::from_rotation_y(s * 0.08 * amount),
        Joint::Spine => Quat::from_rotation_y(-s * 0.12 * amount) * Quat::from_rotation_x(-0.03 * amount + breathe * 0.01),
        Joint::Neck => Quat::from_rotation_y(s * 0.05 * amount),
        Joint::Hip(side) => {
            let ph = phase + if side == Side::Left { 0.0 } else { std::f32::consts::PI };
            Quat::from_rotation_x(ph.sin() * 0.5 * amount)
        }
        Joint::Knee(side) => {
            let ph = phase + if side == Side::Left { 0.0 } else { std::f32::consts::PI };
            // Knee flexes while the leg swings forward.
            Quat::from_rotation_x(-(0.08 + (ph + 1.2).sin().max(0.0) * 0.9) * amount)
        }
        Joint::Ankle(side) => {
            let ph = phase + if side == Side::Left { 0.0 } else { std::f32::consts::PI };
            Quat::from_rotation_x(ph.cos() * 0.2 * amount)
        }
        Joint::Shoulder(side) => {
            let ph = phase + if side == Side::Left { std::f32::consts::PI } else { 0.0 };
            Quat::from_rotation_x(ph.sin() * 0.45 * amount) * Quat::from_rotation_z(side.sign() * 0.07)
        }
        Joint::Elbow(side) => {
            let ph = phase + if side == Side::Left { std::f32::consts::PI } else { 0.0 };
            Quat::from_rotation_x((0.15 + (ph.sin() * 0.5 + 0.5) * 0.45) * amount + 0.1)
        }
    }
}
