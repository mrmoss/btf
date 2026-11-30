//! No more flat-colour surfaces: any plain material (no texture of its own,
//! not glowing, not see-through) gets a subtle tileable grime-and-wear
//! texture multiplied over its colour.

use std::collections::HashSet;

use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

pub struct DetailPlugin;

impl Plugin for DetailPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, add_detail);
    }
}

fn grime(seed: u32) -> Image {
    const S: u32 = 256;
    let mut data = vec![0u8; (S * S * 4) as usize];
    for y in 0..S {
        for x in 0..S {
            // Tileable: sample noise on a torus.
            let (u, v) = (x as f32 / S as f32 * std::f32::consts::TAU, y as f32 / S as f32 * std::f32::consts::TAU);
            let p = Vec3::new(u.cos() * 2.0, u.sin() * 2.0, v.cos() * 2.0) + Vec3::new(0.0, 0.0, v.sin() * 2.0);
            let broad = crate::textures::fbm3(p, 4, seed);
            let fine = crate::textures::fbm3(p * 6.0, 3, seed ^ 9);
            let scratch = (crate::textures::fbm3(p * Vec3::new(30.0, 2.0, 2.0), 2, seed ^ 3) - 0.5).abs() < 0.02;
            let k = (0.78 + broad * 0.22 + (fine - 0.5) * 0.12 + if scratch { 0.08 } else { 0.0 }).clamp(0.5, 1.0);
            let i = ((y * S + x) * 4) as usize;
            let c = (k * 255.0) as u8;
            data[i] = c;
            data[i + 1] = c;
            data[i + 2] = c;
            data[i + 3] = 255;
        }
    }
    let mut img = Image::new(Extent3d { width: S, height: S, depth_or_array_layers: 1 }, TextureDimension::D2, data, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::RENDER_WORLD);
    let mut sampler = ImageSamplerDescriptor::linear();
    sampler.address_mode_u = ImageAddressMode::Repeat;
    sampler.address_mode_v = ImageAddressMode::Repeat;
    img.sampler = ImageSampler::Descriptor(sampler);
    img
}

fn add_detail(
    time: Res<Time>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut tex: Local<Option<Handle<Image>>>,
    mut seen: Local<HashSet<AssetId<StandardMaterial>>>,
    mut next: Local<f32>,
) {
    // New materials keep appearing (models loading, ships spawning): check every second.
    if time.elapsed_secs() < *next {
        return;
    }
    *next = time.elapsed_secs() + 1.0;
    let t = tex.get_or_insert_with(|| images.add(grime(77))).clone();
    let ids: Vec<AssetId<StandardMaterial>> = materials.ids().filter(|id| !seen.contains(id)).collect();
    for id in ids {
        seen.insert(id);
        let Some(m) = materials.get_mut(id) else { continue };
        let glowing = m.emissive.red + m.emissive.green + m.emissive.blue > 0.05;
        if m.base_color_texture.is_none() && !m.unlit && !glowing && matches!(m.alpha_mode, AlphaMode::Opaque | AlphaMode::Mask(_)) {
            m.base_color_texture = Some(t.clone());
        }
    }
}
