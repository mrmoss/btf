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
        app.add_systems(Update, (add_detail, build_mips));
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

/// Textures load without mipmaps, so at a distance fine detail (hull panel
/// lines) aliases and crawls as things move: it reads as shaking. Every
/// 8-bit colour texture gets a full mip chain (box-filtered, built on a
/// background thread so no frame waits for it) and trilinear, anisotropic
/// sampling.
#[derive(Default)]
pub struct MipJobs(Vec<(AssetId<Image>, usize, bevy::tasks::Task<(Vec<u8>, u32)>)>);

pub fn build_mips(mut events: MessageReader<AssetEvent<Image>>, mut images: ResMut<Assets<Image>>, mut jobs: Local<MipJobs>) {
    use bevy::image::{ImageFilterMode, ImageSamplerDescriptor};
    use bevy::render::render_resource::{TextureFormat, TextureUsages};
    if std::env::var_os("BTF_NO_MIPS").is_some() {
        events.clear();
        return;
    }
    // Only textures loaded from files (never the engine's own render targets
    // or font atlases).
    let ids: Vec<AssetId<Image>> = events.read().filter_map(|e| match e { AssetEvent::LoadedWithDependencies { id } => Some(*id), _ => None }).collect();
    for id in ids {
        let Some(img) = images.get(id) else { continue };
        let d = &img.texture_descriptor;
        if d.usage.intersects(TextureUsages::RENDER_ATTACHMENT | TextureUsages::STORAGE_BINDING) || d.mip_level_count > 1 || d.size.depth_or_array_layers != 1 {
            continue;
        }
        if !matches!(d.format, TextureFormat::Rgba8Unorm | TextureFormat::Rgba8UnormSrgb) {
            continue;
        }
        let (w, h) = (img.width(), img.height());
        if w < 64 || h < 64 || !w.is_power_of_two() || !h.is_power_of_two() {
            continue;
        }
        let Some(base) = img.data.clone() else { continue };
        if base.len() != (w * h * 4) as usize {
            continue;
        }
        let srgb = d.format == TextureFormat::Rgba8UnormSrgb;
        let len = base.len();
        // Nothing bigger than 2048 across (1024 on a built-in GPU; BTF_TEX_MAX
        // to change): the
        // 4096 and 8192 textures some models bring cost four and sixteen
        // times the memory for detail you'd need your nose on the wall to
        // see, and memory is what a built-in GPU runs short of first.
        let cap = std::env::var("BTF_TEX_MAX").ok().and_then(|v| v.parse::<u32>().ok()).unwrap_or(crate::settings::TEX_CAP.load(std::sync::atomic::Ordering::Relaxed)).max(64);
        let task = bevy::tasks::AsyncComputeTaskPool::get().spawn(async move {
            let (data, levels) = mip_chain(base, w, h, srgb);
            let (mut off, mut lw, mut lh, mut k) = (0usize, w, h, 0u32);
            while (lw > cap || lh > cap) && k + 1 < levels {
                off += (lw * lh * 4) as usize;
                lw = (lw / 2).max(1);
                lh = (lh / 2).max(1);
                k += 1;
            }
            (if k == 0 { data } else { data[off..].to_vec() }, levels - k)
        });
        jobs.0.push((id, len, task));
    }
    // Finished chains go onto their images.
    let mut i = 0;
    while i < jobs.0.len() {
        if !jobs.0[i].2.is_finished() {
            i += 1;
            continue;
        }
        let (id, len, task) = jobs.0.swap_remove(i);
        let Some((data, levels)) = bevy::tasks::block_on(task).into() else { continue };
        let Some(img) = images.get_mut(id) else { continue };
        if img.data.as_ref().is_none_or(|d| d.len() != len) || img.texture_descriptor.mip_level_count > 1 {
            continue;
        }
        // (Fewer levels than a full chain: the top ones were dropped.)
        let full = 32 - img.width().max(img.height()).leading_zeros();
        let shift = full.saturating_sub(levels);
        img.texture_descriptor.size.width = (img.width() >> shift).max(1);
        img.texture_descriptor.size.height = (img.height() >> shift).max(1);
        img.data = Some(data);
        img.texture_descriptor.mip_level_count = levels;
        let mut d = match &img.sampler {
            bevy::image::ImageSampler::Descriptor(d) => d.clone(),
            _ => ImageSamplerDescriptor::linear(),
        };
        d.mag_filter = ImageFilterMode::Linear;
        d.min_filter = ImageFilterMode::Linear;
        d.mipmap_filter = ImageFilterMode::Linear;
        d.anisotropy_clamp = 8;
        img.sampler = bevy::image::ImageSampler::Descriptor(d);
    }
}

/// The base level followed by every smaller level down to 1x1, averaged in
/// linear light. Returns the data and the number of levels.
fn mip_chain(base: Vec<u8>, w: u32, h: u32, srgb: bool) -> (Vec<u8>, u32) {
    let lut: Vec<f32> = (0..256).map(|c| if srgb { (c as f32 / 255.0).powf(2.2) } else { c as f32 / 255.0 }).collect();
    // Back from linear, via a fine table (no powf per pixel).
    let back: Vec<u8> = (0..4096).map(|i| {
        let v = i as f32 / 4095.0;
        ((if srgb { v.powf(1.0 / 2.2) } else { v }) * 255.0).round().clamp(0.0, 255.0) as u8
    }).collect();
    let mut data = base.clone();
    let mut level = base;
    let (mut lw, mut lh) = (w, h);
    let mut levels = 1;
    while lw > 1 || lh > 1 {
        let (nw, nh) = ((lw / 2).max(1), (lh / 2).max(1));
        let mut next = vec![0u8; (nw * nh * 4) as usize];
        for y in 0..nh {
            for x in 0..nw {
                let (x0, x1) = (x * 2, (x * 2 + 1).min(lw - 1));
                let (y0, y1) = (y * 2, (y * 2 + 1).min(lh - 1));
                let at = |sx: u32, sy: u32| ((sy * lw + sx) * 4) as usize;
                let px = [at(x0, y0), at(x1, y0), at(x0, y1), at(x1, y1)];
                let o = ((y * nw + x) * 4) as usize;
                for c in 0..3 {
                    let acc: f32 = px.iter().map(|&p| lut[level[p + c] as usize]).sum::<f32>() * 0.25;
                    next[o + c] = back[(acc * 4095.0).round().clamp(0.0, 4095.0) as usize];
                }
                let a: u32 = px.iter().map(|&p| level[p + 3] as u32).sum();
                next[o + 3] = ((a + 2) / 4) as u8;
            }
        }
        data.extend_from_slice(&next);
        level = next;
        lw = nw;
        lh = nh;
        levels += 1;
    }
    (data, levels)
}
