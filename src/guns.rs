//! Gun models, measured: where on each model the pistol grip, foregrip,
//! stock butt and muzzle are (model units, from its geometry profile), how
//! big it really is, and which way it faces. Everything that holds a gun
//! works in "item space": grip at the origin, barrel along -Z.

use bevy::prelude::*;

#[derive(Clone, Copy)]
pub struct GunSpec {
    pub path: &'static str,
    /// Metres per model unit (the models are normalised to ~1 unit long).
    pub scale: f32,
    /// The model's barrel points +Z (so it's turned round).
    pub flipped: bool,
    pub grip: Vec3,
    pub fore: Option<Vec3>,
    pub butt: Option<Vec3>,
    pub muzzle: Vec3,
}

pub const CARBINE: GunSpec = GunSpec { path: "models/weapons/carbine.glb", scale: 0.72, flipped: false, grip: Vec3::new(0.0, 0.1, 0.15), fore: Some(Vec3::new(0.0, 0.2, -0.25)), butt: Some(Vec3::new(0.0, 0.27, 0.47)), muzzle: Vec3::new(0.0, 0.3, -0.49) };
#[allow(dead_code)]
pub const RIFLE_A: GunSpec = GunSpec { path: "models/weapons/rifle_a.glb", scale: 0.88, flipped: false, grip: Vec3::new(0.0, 0.12, 0.2), fore: Some(Vec3::new(0.0, 0.25, -0.2)), butt: Some(Vec3::new(0.0, 0.1, 0.47)), muzzle: Vec3::new(0.0, 0.37, -0.49) };
#[allow(dead_code)]
pub const RIFLE_B: GunSpec = GunSpec { path: "models/weapons/rifle_b.glb", scale: 0.95, flipped: false, grip: Vec3::new(0.0, 0.12, 0.18), fore: Some(Vec3::new(0.0, 0.22, -0.15)), butt: Some(Vec3::new(0.0, 0.22, 0.48)), muzzle: Vec3::new(0.0, 0.27, -0.49) };
#[allow(dead_code)]
pub const RIFLE_C: GunSpec = GunSpec { path: "models/weapons/rifle_c.glb", scale: 0.85, flipped: false, grip: Vec3::new(0.0, 0.14, 0.2), fore: Some(Vec3::new(0.0, 0.24, -0.25)), butt: Some(Vec3::new(0.0, 0.2, 0.48)), muzzle: Vec3::new(0.0, 0.25, -0.49) };
pub const PISTOL: GunSpec = GunSpec { path: "models/weapons/pistol.glb", scale: 0.22, flipped: true, grip: Vec3::new(0.0, 0.25, -0.36), fore: None, butt: None, muzzle: Vec3::new(0.0, 0.55, 0.49) };

#[allow(dead_code)]
pub const RIFLES: [GunSpec; 4] = [RIFLE_A, RIFLE_B, RIFLE_C, CARBINE];

impl GunSpec {
    fn rot(&self) -> Quat {
        if self.flipped { Quat::from_rotation_y(std::f32::consts::PI) } else { Quat::IDENTITY }
    }
    /// A model point in item space.
    pub fn item(&self, p: Vec3) -> Vec3 {
        self.rot() * ((p - self.grip) * self.scale)
    }
    /// Where the model sits inside its item.
    pub fn model_transform(&self) -> Transform {
        Transform::from_translation(self.item(Vec3::ZERO)).with_rotation(self.rot()).with_scale(Vec3::splat(self.scale))
    }
    pub fn fore_item(&self) -> Option<Vec3> {
        self.fore.map(|p| self.item(p))
    }
    pub fn butt_item(&self) -> Option<Vec3> {
        self.butt.map(|p| self.item(p))
    }
    pub fn muzzle_item(&self) -> Vec3 {
        self.item(self.muzzle)
    }
}
