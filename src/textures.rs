//! Procedural textures. Everything is generated at startup so the POC has no
//! external art dependencies: hull panels, deck plating, a starfield skybox
//! cubemap and a gas giant.

use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor},
    prelude::*,
    render::render_resource::{
        Extent3d, TextureDimension, TextureFormat, TextureViewDescriptor, TextureViewDimension,
    },
};

// ---------------------------------------------------------------------------
// Noise helpers
// ---------------------------------------------------------------------------

#[inline]
pub fn hash_u32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^= x >> 16;
    x
}

#[inline]
pub fn hash3(x: i32, y: i32, z: i32, seed: u32) -> f32 {
    let h = hash_u32(
        (x as u32).wrapping_mul(0x8da6_b343)
            ^ (y as u32).wrapping_mul(0xd816_3841)
            ^ (z as u32).wrapping_mul(0xcb1a_b31f)
            ^ seed.wrapping_mul(0x9e37_79b9),
    );
    (h & 0x00ff_ffff) as f32 / 16_777_216.0
}

#[inline]
fn smooth(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

/// Trilinear value noise in [0, 1].
pub fn noise3(p: Vec3, seed: u32) -> f32 {
    let i = p.floor();
    let f = p - i;
    let (ix, iy, iz) = (i.x as i32, i.y as i32, i.z as i32);
    let (u, v, w) = (smooth(f.x), smooth(f.y), smooth(f.z));
    let mut acc = [0.0f32; 2];
    for (dz, slot) in acc.iter_mut().enumerate() {
        let z = iz + dz as i32;
        let a = hash3(ix, iy, z, seed);
        let b = hash3(ix + 1, iy, z, seed);
        let c = hash3(ix, iy + 1, z, seed);
        let d = hash3(ix + 1, iy + 1, z, seed);
        let ab = a + (b - a) * u;
        let cd = c + (d - c) * u;
        *slot = ab + (cd - ab) * v;
    }
    acc[0] + (acc[1] - acc[0]) * w
}

pub fn fbm3(p: Vec3, octaves: u32, seed: u32) -> f32 {
    let mut sum = 0.0;
    let mut amp = 0.5;
    let mut freq = 1.0;
    let mut norm = 0.0;
    for o in 0..octaves {
        sum += noise3(p * freq, seed.wrapping_add(o * 7919)) * amp;
        norm += amp;
        amp *= 0.5;
        freq *= 2.03;
    }
    sum / norm
}

/// Value noise on a 2D lattice that wraps every `period` cells (tileable).
fn noise2_tiled(p: Vec2, period: i32, seed: u32) -> f32 {
    let i = p.floor();
    let f = p - i;
    let (ix, iy) = (i.x as i32, i.y as i32);
    let w = |x: i32| x.rem_euclid(period);
    let (u, v) = (smooth(f.x), smooth(f.y));
    let a = hash3(w(ix), w(iy), 0, seed);
    let b = hash3(w(ix + 1), w(iy), 0, seed);
    let c = hash3(w(ix), w(iy + 1), 0, seed);
    let d = hash3(w(ix + 1), w(iy + 1), 0, seed);
    let ab = a + (b - a) * u;
    let cd = c + (d - c) * u;
    ab + (cd - ab) * v
}

fn fbm2_tiled(p: Vec2, period: i32, octaves: u32, seed: u32) -> f32 {
    let mut sum = 0.0;
    let mut amp = 0.5;
    let mut freq = 1;
    let mut norm = 0.0;
    for o in 0..octaves {
        sum += noise2_tiled(p * freq as f32, period * freq, seed.wrapping_add(o * 131)) * amp;
        norm += amp;
        amp *= 0.5;
        freq *= 2;
    }
    sum / norm
}

// ---------------------------------------------------------------------------
// Image building helpers
// ---------------------------------------------------------------------------

/// Builds an RGBA8 image with a full box-filtered mip chain and repeat sampling.
fn image_with_mips(size: u32, rgba: Vec<u8>, srgb: bool) -> Image {
    let mut levels = vec![rgba];
    let mut s = size;
    while s > 1 {
        let prev = levels.last().unwrap();
        let ns = s / 2;
        let mut next = vec![0u8; (ns * ns * 4) as usize];
        for y in 0..ns {
            for x in 0..ns {
                for c in 0..4 {
                    let at = |xx: u32, yy: u32| prev[((yy * s + xx) * 4 + c) as usize] as u32;
                    let v = at(2 * x, 2 * y)
                        + at(2 * x + 1, 2 * y)
                        + at(2 * x, 2 * y + 1)
                        + at(2 * x + 1, 2 * y + 1);
                    next[((y * ns + x) * 4 + c) as usize] = (v / 4) as u8;
                }
            }
        }
        levels.push(next);
        s = ns;
    }
    let mip_count = levels.len() as u32;
    let format = if srgb {
        TextureFormat::Rgba8UnormSrgb
    } else {
        TextureFormat::Rgba8Unorm
    };
    let mut image = Image::new_uninit(
        Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        format,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.data = Some(levels.concat());
    image.texture_descriptor.mip_level_count = mip_count;
    let mut sampler = ImageSamplerDescriptor::linear();
    sampler.set_address_mode(ImageAddressMode::Repeat);
    sampler.anisotropy_clamp = 16;
    image.sampler = ImageSampler::Descriptor(sampler);
    image
}

/// Derives a tangent-space normal map from a tileable height field.
fn normal_map_from_height(h: &[f32], size: u32, strength: f32) -> Vec<u8> {
    let s = size as i32;
    let at = |x: i32, y: i32| h[(y.rem_euclid(s) * s + x.rem_euclid(s)) as usize];
    let mut out = vec![0u8; (size * size * 4) as usize];
    for y in 0..s {
        for x in 0..s {
            let dx = (at(x + 1, y) - at(x - 1, y)) * strength;
            let dy = (at(x, y + 1) - at(x, y - 1)) * strength;
            let n = Vec3::new(-dx, dy, 1.0).normalize();
            let i = ((y * s + x) * 4) as usize;
            out[i] = ((n.x * 0.5 + 0.5) * 255.0) as u8;
            out[i + 1] = ((n.y * 0.5 + 0.5) * 255.0) as u8;
            out[i + 2] = ((n.z * 0.5 + 0.5) * 255.0) as u8;
            out[i + 3] = 255;
        }
    }
    out
}

fn put(rgba: &mut [u8], i: usize, c: Vec3) {
    rgba[i * 4] = (c.x.clamp(0.0, 1.0) * 255.0) as u8;
    rgba[i * 4 + 1] = (c.y.clamp(0.0, 1.0) * 255.0) as u8;
    rgba[i * 4 + 2] = (c.z.clamp(0.0, 1.0) * 255.0) as u8;
    rgba[i * 4 + 3] = 255;
}

pub struct SurfaceTextures {
    pub albedo: Image,
    pub normal: Image,
}

// ---------------------------------------------------------------------------
// Hull / wall panels
// ---------------------------------------------------------------------------

/// Industrial plating: rows of riveted panels of varying width, grime, the odd
/// vent grille and hazard stripe. Tileable. Albedo is near-neutral grey so the
/// material colour can tint it.
pub fn panel_textures(seed: u32) -> SurfaceTextures {
    const S: u32 = 512;
    let n = (S * S) as usize;
    let mut height = vec![0.0f32; n];
    let mut rgba = vec![0u8; n * 4];

    // Lay out rows of panels. Row heights and panel widths divide S so the
    // texture tiles cleanly.
    let row_h = [128u32, 64, 128, 64, 128];
    let mut y0 = 0u32;
    for (r, &rh) in row_h.iter().enumerate() {
        let mut x0 = 0u32;
        let mut k = 0u32;
        while x0 < S {
            let pick = hash_u32(seed ^ (r as u32 * 977) ^ (k * 31)) % 3;
            let w = [64u32, 128, 256][pick as usize].min(S - x0);
            let kind = hash_u32(seed ^ (r as u32 * 13) ^ (k * 7919)) % 10;
            let tone = 0.42 + 0.16 * hash3(r as i32, k as i32, 3, seed);
            for y in y0..y0 + rh {
                for x in x0..x0 + w {
                    let i = (y * S + x) as usize;
                    let lx = (x - x0) as f32;
                    let ly = (y - y0) as f32;
                    let wf = w as f32;
                    let hf = rh as f32;
                    let edge = lx.min(ly).min(wf - 1.0 - lx).min(hf - 1.0 - ly);
                    let mut h = 0.6;
                    let mut col = tone;
                    // Seams between panels.
                    if edge < 2.0 {
                        h = 0.0;
                        col *= 0.35;
                    } else if edge < 4.0 {
                        h = 0.45;
                        col *= 0.85;
                    }
                    // Rivets near the corners.
                    for (cx, cy) in [(6.0, 6.0), (wf - 7.0, 6.0), (6.0, hf - 7.0), (wf - 7.0, hf - 7.0)] {
                        let d = ((lx - cx).powi(2) + (ly - cy).powi(2)).sqrt();
                        if d < 2.5 {
                            h = 0.9 - d * 0.1;
                            col = tone * 1.15;
                        }
                    }
                    // Vent grille.
                    if kind == 0 && edge > 10.0 && (lx as u32 / 3) % 2 == 0 {
                        h = 0.25;
                        col *= 0.3;
                    }
                    // Raised inset plate.
                    if kind == 1 && edge > 12.0 {
                        h = 0.75;
                    }
                    let mut c = Vec3::splat(col);
                    // Hazard stripes, sparingly.
                    if kind == 2 && rh == 64 && edge > 8.0 {
                        let stripe = (((lx + ly) / 10.0) as i32) % 2 == 0;
                        c = if stripe {
                            Vec3::new(0.75, 0.55, 0.12)
                        } else {
                            Vec3::splat(0.08)
                        };
                    }
                    // Grime and wear.
                    let uv = Vec2::new(x as f32, y as f32) / S as f32;
                    let grime = fbm2_tiled(uv * 8.0, 8, 5, seed ^ 0xabc);
                    let streak = fbm2_tiled(Vec2::new(uv.x * 32.0, uv.y * 2.0), 2, 3, seed ^ 0x77);
                    c *= 0.72 + 0.4 * grime - 0.15 * streak;
                    h += (grime - 0.5) * 0.08;
                    height[i] = h;
                    put(&mut rgba, i, c);
                }
                let _ = y;
            }
            x0 += w;
            k += 1;
        }
        y0 += rh;
    }

    let normal = normal_map_from_height(&height, S, 6.0);
    SurfaceTextures {
        albedo: image_with_mips(S, rgba, true),
        normal: image_with_mips(S, normal, false),
    }
}

/// Diamond-plate deck flooring with worn edges.
pub fn deck_textures(seed: u32) -> SurfaceTextures {
    const S: u32 = 512;
    let n = (S * S) as usize;
    let mut height = vec![0.0f32; n];
    let mut rgba = vec![0u8; n * 4];
    let cell = 32.0;
    for y in 0..S {
        for x in 0..S {
            let i = (y * S + x) as usize;
            let (fx, fy) = (x as f32, y as f32);
            // Alternate diamond orientation per cell.
            let cx = (fx / cell).floor();
            let cy = (fy / cell).floor();
            let lx = fx - cx * cell - cell * 0.5;
            let ly = fy - cy * cell - cell * 0.5;
            let flip = ((cx + cy) as i32) % 2 == 0;
            let (a, b) = if flip { (lx + ly, lx - ly) } else { (lx - ly, lx + ly) };
            let d = (a.abs() / 18.0).max(b.abs() / 4.0);
            let mut h = 0.3;
            if d < 1.0 {
                h = 0.3 + 0.5 * (1.0 - d * d);
            }
            // Plate seams every 256px.
            let seam = (x % 256).min(256 - x % 256).min((y % 256).min(256 - y % 256));
            let uv = Vec2::new(fx, fy) / S as f32;
            let wear = fbm2_tiled(uv * 6.0, 6, 5, seed);
            let mut c = Vec3::splat(0.32 + 0.08 * h);
            if seam < 2 {
                h = 0.0;
                c *= 0.3;
            }
            // Worn, shinier raised areas.
            c *= 0.75 + 0.45 * wear;
            height[i] = h;
            put(&mut rgba, i, c);
        }
    }
    let normal = normal_map_from_height(&height, S, 4.0);
    SurfaceTextures {
        albedo: image_with_mips(S, rgba, true),
        normal: image_with_mips(S, normal, false),
    }
}

// ---------------------------------------------------------------------------
// Skybox
// ---------------------------------------------------------------------------

/// Direction for a cubemap texel. Faces in wgpu order: +X, -X, +Y, -Y, +Z, -Z.
fn cube_dir(face: usize, u: f32, v: f32) -> Vec3 {
    // u, v in [-1, 1], v pointing down the image.
    match face {
        0 => Vec3::new(1.0, -v, -u),
        1 => Vec3::new(-1.0, -v, u),
        2 => Vec3::new(u, 1.0, v),
        3 => Vec3::new(u, -1.0, -v),
        4 => Vec3::new(u, -v, 1.0),
        _ => Vec3::new(-u, -v, -1.0),
    }
    .normalize()
}

/// Inverse of [`cube_dir`]: which face and texel coordinate a direction hits.
fn dir_to_cube(d: Vec3, size: u32) -> (usize, f32, f32) {
    let a = d.abs();
    let (face, u, v) = if a.x >= a.y && a.x >= a.z {
        if d.x > 0.0 {
            (0, -d.z / a.x, -d.y / a.x)
        } else {
            (1, d.z / a.x, -d.y / a.x)
        }
    } else if a.y >= a.z {
        if d.y > 0.0 {
            (2, d.x / a.y, d.z / a.y)
        } else {
            (3, d.x / a.y, -d.z / a.y)
        }
    } else if d.z > 0.0 {
        (4, d.x / a.z, -d.y / a.z)
    } else {
        (5, -d.x / a.z, -d.y / a.z)
    };
    let s = size as f32;
    (face, (u * 0.5 + 0.5) * s, (v * 0.5 + 0.5) * s)
}

/// Dark, sparse deep-space cubemap: faint dusty nebulae, a galactic band and
/// a few thousand stars of varying temperature.
pub fn skybox(seed: u32) -> Image {
    const S: u32 = 1024;
    let face_len = (S * S) as usize;
    let mut faces: Vec<Vec<Vec3>> = vec![vec![Vec3::ZERO; face_len]; 6];
    let galactic_normal = Vec3::new(0.25, 1.0, 0.35).normalize();

    std::thread::scope(|scope| {
        for (face, buf) in faces.iter_mut().enumerate() {
            scope.spawn(move || {
                for y in 0..S {
                    for x in 0..S {
                        let u = (x as f32 + 0.5) / S as f32 * 2.0 - 1.0;
                        let v = (y as f32 + 0.5) / S as f32 * 2.0 - 1.0;
                        let d = cube_dir(face, u, v);
                        let band = (-(d.dot(galactic_normal)).powi(2) * 18.0).exp();
                        // Domain-warped nebula.
                        let warp = Vec3::new(
                            fbm3(d * 2.0, 3, seed ^ 1),
                            fbm3(d * 2.0 + 5.2, 3, seed ^ 2),
                            fbm3(d * 2.0 + 9.7, 3, seed ^ 3),
                        );
                        let n1 = fbm3(d * 3.0 + warp * 1.5, 5, seed ^ 11);
                        let n2 = fbm3(d * 5.0 - warp * 2.0, 4, seed ^ 23);
                        let dust = ((n1 - 0.45) * 2.6).clamp(0.0, 1.0).powf(2.2);
                        let wisps = ((n2 - 0.5) * 3.0).clamp(0.0, 1.0).powf(2.0);
                        let mut c = Vec3::new(0.004, 0.004, 0.007);
                        c += Vec3::new(0.10, 0.035, 0.045) * dust * (0.35 + band);
                        c += Vec3::new(0.02, 0.05, 0.08) * wisps * (0.4 + band * 0.8);
                        c += Vec3::new(0.035, 0.03, 0.028) * band * fbm3(d * 14.0, 3, seed ^ 5);
                        // Dark lanes across the band.
                        let lane = fbm3(d * 9.0 + warp, 4, seed ^ 41);
                        c *= 1.0 - band * ((lane - 0.45) * 3.0).clamp(0.0, 0.85);
                        // Dense faint background stars.
                        let h = hash3(x as i32, y as i32, face as i32, seed ^ 99);
                        let density = 0.0025 + band * 0.012;
                        if h < density {
                            let b = (h / density).powf(3.0) * 0.5 + 0.08;
                            c += Vec3::splat(b);
                        }
                        buf[(y * S + x) as usize] = c;
                    }
                }
            });
        }
    });

    // Brighter stars, splatted with a small gaussian so they bloom a little.
    let mut rng = seed;
    let mut next = || {
        rng = hash_u32(rng.wrapping_add(0x9e37_79b9));
        (rng & 0x00ff_ffff) as f32 / 16_777_216.0
    };
    for _ in 0..4500 {
        let d = Vec3::new(next() * 2.0 - 1.0, next() * 2.0 - 1.0, next() * 2.0 - 1.0);
        if d.length_squared() < 1e-4 || d.length_squared() > 1.0 {
            continue;
        }
        let d = d.normalize();
        let mag = next().powf(6.0);
        let brightness = 0.35 + mag * 3.5;
        let temp = next();
        let tint = if temp < 0.2 {
            Vec3::new(1.0, 0.72, 0.5)
        } else if temp < 0.35 {
            Vec3::new(0.7, 0.8, 1.0)
        } else if temp < 0.45 {
            Vec3::new(1.0, 0.9, 0.7)
        } else {
            Vec3::new(0.95, 0.95, 1.0)
        };
        let radius = 0.6 + mag * 2.2;
        let (face, fx, fy) = dir_to_cube(d, S);
        let r = radius.ceil() as i32 + 1;
        for oy in -r..=r {
            for ox in -r..=r {
                let px = fx as i32 + ox;
                let py = fy as i32 + oy;
                if px < 0 || py < 0 || px >= S as i32 || py >= S as i32 {
                    continue;
                }
                let dx = px as f32 + 0.5 - fx;
                let dy = py as f32 + 0.5 - fy;
                let w = (-(dx * dx + dy * dy) / (radius * radius * 0.5)).exp();
                faces[face][(py as u32 * S + px as u32) as usize] += tint * brightness * w;
            }
        }
    }

    let mut data = Vec::with_capacity(face_len * 6 * 4);
    for f in &faces {
        for c in f {
            // Simple shoulder so very bright stars stay white instead of clipping hue.
            let c = *c / (Vec3::ONE + *c * 0.25);
            data.push((c.x.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0) as u8);
            data.push((c.y.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0) as u8);
            data.push((c.z.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0) as u8);
            data.push(255);
        }
    }

    let mut image = Image::new(
        Extent3d {
            width: S,
            height: S,
            depth_or_array_layers: 6,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.texture_view_descriptor = Some(TextureViewDescriptor {
        dimension: Some(TextureViewDimension::Cube),
        ..default()
    });
    image
}

// ---------------------------------------------------------------------------
// Gas giant
// ---------------------------------------------------------------------------

/// Equirectangular gas giant: muted ochre bands, turbulence and a storm.
pub fn gas_giant(seed: u32) -> Image {
    const W: u32 = 1024;
    const H: u32 = 512;
    let mut data = vec![0u8; (W * H * 4) as usize];
    let palette = [
        Vec3::new(0.55, 0.42, 0.30),
        Vec3::new(0.72, 0.60, 0.45),
        Vec3::new(0.40, 0.28, 0.20),
        Vec3::new(0.80, 0.72, 0.58),
        Vec3::new(0.50, 0.36, 0.28),
        Vec3::new(0.62, 0.50, 0.40),
    ];
    let storm_center = Vec3::new(0.6, -0.35, 0.72).normalize();
    for y in 0..H {
        for x in 0..W {
            let lon = (x as f32 + 0.5) / W as f32 * std::f32::consts::TAU;
            let lat = ((y as f32 + 0.5) / H as f32 - 0.5) * std::f32::consts::PI;
            let d = Vec3::new(lat.cos() * lon.cos(), -lat.sin(), lat.cos() * lon.sin());
            let turb = fbm3(d * Vec3::new(4.0, 12.0, 4.0), 5, seed) - 0.5;
            let fine = fbm3(d * Vec3::new(18.0, 40.0, 18.0), 3, seed ^ 3) - 0.5;
            let mut t = d.y * 6.0 + turb * 1.1 + fine * 0.15;
            // Storm swirl.
            let sd = d.distance(storm_center);
            let storm = (1.0 - sd / 0.16).clamp(0.0, 1.0);
            t += storm * (sd * 60.0).sin() * 0.4;
            let tf = t.rem_euclid(palette.len() as f32);
            let i0 = tf.floor() as usize % palette.len();
            let i1 = (i0 + 1) % palette.len();
            let f = smooth(tf.fract());
            let mut c = palette[i0].lerp(palette[i1], f);
            c = c.lerp(Vec3::new(0.65, 0.32, 0.22), storm * 0.7);
            c *= 0.85 + fine * 0.3;
            let i = ((y * W + x) * 4) as usize;
            data[i] = (c.x.clamp(0.0, 1.0) * 255.0) as u8;
            data[i + 1] = (c.y.clamp(0.0, 1.0) * 255.0) as u8;
            data[i + 2] = (c.z.clamp(0.0, 1.0) * 255.0) as u8;
            data[i + 3] = 255;
        }
    }
    let mut image = Image::new(
        Extent3d {
            width: W,
            height: H,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    let mut sampler = ImageSamplerDescriptor::linear();
    sampler.address_mode_u = ImageAddressMode::Repeat;
    image.sampler = ImageSampler::Descriptor(sampler);
    image
}

/// Planetary ring texture. Bevy's annulus mesh maps U radially (inner to
/// outer edge), so this is a radial strip.
pub fn ring_texture(seed: u32) -> Image {
    const W: u32 = 1024;
    const H: u32 = 4;
    let mut data = vec![0u8; (W * H * 4) as usize];
    for x in 0..W {
        let t = (x as f32 + 0.5) / W as f32;
        let bands = fbm3(Vec3::new(t * 40.0, 0.5, 0.5), 4, seed);
        let gap = if (0.58..0.62).contains(&t) { 0.08 } else { 1.0 };
        let edge = smooth((t * 10.0).min(1.0)) * smooth(((1.0 - t) * 6.0).min(1.0));
        let a = (bands * 1.5 - 0.3).clamp(0.0, 1.0) * gap * edge * 0.8;
        let c = Vec3::new(0.62, 0.55, 0.47) * (0.7 + bands * 0.5);
        for y in 0..H {
            let i = ((y * W + x) * 4) as usize;
            data[i] = (c.x.clamp(0.0, 1.0) * 255.0) as u8;
            data[i + 1] = (c.y.clamp(0.0, 1.0) * 255.0) as u8;
            data[i + 2] = (c.z.clamp(0.0, 1.0) * 255.0) as u8;
            data[i + 3] = (a * 255.0) as u8;
        }
    }
    Image::new(
        Extent3d {
            width: W,
            height: H,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    )
}

/// A console display: header bar, rows of pseudo-text, a waveform and a bar
/// graph, on a dark ground. Greyscale; tint it with the material's emissive.
pub fn display_texture(seed: u32) -> Image {
    const W: u32 = 256;
    const H: u32 = 160;
    let mut v = vec![0.05f32; (W * H) as usize];
    let set = |x: u32, y: u32, val: f32, v: &mut Vec<f32>| {
        if x < W && y < H {
            let i = (y * W + x) as usize;
            v[i] = v[i].max(val);
        }
    };
    // Frame and header.
    for x in 0..W {
        for y in [2, H - 3] {
            set(x, y, 0.6, &mut v);
        }
        for y in 6..14 {
            if x > 6 && x < 120 {
                set(x, y, 0.85, &mut v);
            }
        }
    }
    for y in 0..H {
        for x in [2, W - 3, 132] {
            set(x, y, 0.6, &mut v);
        }
    }
    // Pseudo-text rows on the left.
    for row in 0..14 {
        let y0 = 20 + row * 9;
        let mut x = 8;
        let mut k = 0;
        let len = 40 + hash_u32(seed ^ row) % 80;
        while x < 8 + len {
            let w = 3 + hash_u32(seed ^ (row * 131) ^ k) % 5;
            let bright = if row % 5 == 0 { 0.95 } else { 0.6 };
            for xx in x..(x + w).min(126) {
                for yy in y0..y0 + 5 {
                    if hash_u32(seed ^ xx ^ (yy << 9) ^ k) % 4 != 0 {
                        set(xx, yy, bright, &mut v);
                    }
                }
            }
            x += w + 2 + (hash_u32(seed ^ k ^ 77) % 3 == 0) as u32 * 4;
            k += 1;
        }
    }
    // Waveform, upper right.
    for x in 138..250u32 {
        for y in (10..70).step_by(15) {
            set(x, y, 0.2, &mut v);
        }
        let t = x as f32 * 0.12 + seed as f32;
        let y = 40.0 + (t.sin() * 14.0 + (t * 2.7).sin() * 6.0) * (0.6 + 0.4 * hash3(x as i32 / 8, 0, 0, seed));
        for dy in -1..=1 {
            set(x, (y as i32 + dy) as u32, 1.0, &mut v);
        }
    }
    // Bar graph, lower right.
    for b in 0..10u32 {
        let h = 10 + hash_u32(seed ^ (b * 991)) % 60;
        for x in 140 + b * 11..148 + b * 11 {
            for y in (150 - h)..150 {
                set(x, y, if y % 3 == 0 { 0.3 } else { 0.75 }, &mut v);
            }
        }
    }
    let mut data = Vec::with_capacity((W * H * 4) as usize);
    for (i, val) in v.iter().enumerate() {
        // Faint scanlines.
        let y = i as u32 / W;
        let s = if y % 2 == 0 { 1.0 } else { 0.75 };
        let c = (val * s).clamp(0.0, 1.0);
        let b = (c.powf(1.0 / 2.2) * 255.0) as u8;
        data.extend_from_slice(&[b, b, b, 255]);
    }
    Image::new(
        Extent3d {
            width: W,
            height: H,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    )
}

/// Jump-gate vortex: spiral arms over turbulence, fading to nothing at the
/// rim and brightening toward the eye. Greyscale; tinted by the material.
pub fn vortex_texture(seed: u32) -> Image {
    const S: u32 = 512;
    let mut data = vec![0u8; (S * S * 4) as usize];
    for y in 0..S {
        for x in 0..S {
            let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5) / S as f32 * 2.0 - 1.0;
            let r = p.length();
            let a = p.y.atan2(p.x);
            let swirl = a * 3.0 + r.max(0.02).ln() * 4.0;
            let n = fbm3(Vec3::new(swirl.cos() * 2.0, swirl.sin() * 2.0, r * 6.0), 4, seed);
            let arms = (0.5 + 0.5 * (swirl * 2.0).sin()).powf(2.0);
            let rim = smooth(((1.0 - r) / 0.25).clamp(0.0, 1.0));
            let eye = (1.0 - r).powf(3.0);
            let v = ((arms * 0.6 + n * 0.8) * rim * (0.35 + eye * 1.5)).clamp(0.0, 1.0);
            let b = (v.powf(1.0 / 2.2) * 255.0) as u8;
            let i = ((y * S + x) * 4) as usize;
            data[i] = b;
            data[i + 1] = b;
            data[i + 2] = b;
            data[i + 3] = b;
        }
    }
    Image::new(
        Extent3d {
            width: S,
            height: S,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    )
}

/// Ribbed, fused, organic-looking surface for the derelict: vertical ridges
/// like stacked vertebrae, tubing, and ridged-noise sinew. Tileable.
pub fn alien_textures(seed: u32) -> SurfaceTextures {
    const S: u32 = 512;
    let n = (S * S) as usize;
    let mut height = vec![0.0f32; n];
    let mut rgba = vec![0u8; n * 4];
    for y in 0..S {
        for x in 0..S {
            let i = (y * S + x) as usize;
            let uv = Vec2::new(x as f32, y as f32) / S as f32;
            // Ridged sinew, stretched vertically.
            let f = fbm2_tiled(Vec2::new(uv.x * 10.0, uv.y * 3.0), 3, 4, seed);
            let ridge = 1.0 - (f * 2.0 - 1.0).abs();
            // Rib bands across, with lumpy vertebra-like segments.
            let band = (uv.y * 16.0 * std::f32::consts::TAU).sin() * 0.5 + 0.5;
            let seg = (uv.x * 8.0 * std::f32::consts::TAU + band * 2.0).sin() * 0.5 + 0.5;
            // Tubes running vertically.
            let tube = ((uv.x * 24.0).fract() - 0.5).abs() * 2.0;
            let tube = (1.0 - tube * tube).max(0.0).sqrt() * (fbm2_tiled(uv * 6.0, 6, 2, seed ^ 3) > 0.55) as i32 as f32;
            let h = ridge.powf(3.0) * 0.5 + band.powf(4.0) * seg * 0.35 + tube * 0.4;
            height[i] = h;
            let grime = fbm2_tiled(uv * 12.0, 12, 4, seed ^ 9);
            let base = Vec3::new(0.16, 0.15, 0.13).lerp(Vec3::new(0.22, 0.21, 0.17), h);
            let c = base * (0.6 + grime * 0.6);
            put(&mut rgba, i, c);
        }
    }
    let normal = normal_map_from_height(&height, S, 10.0);
    SurfaceTextures {
        albedo: image_with_mips(S, rgba, true),
        normal: image_with_mips(S, normal, false),
    }
}

/// Domed reptile scales in a jittered hex-ish grid: bright pulp-art green
/// with dark seams. Tileable.
pub fn scale_textures(seed: u32) -> SurfaceTextures {
    const S: u32 = 512;
    const N: i32 = 16; // cells per side
    let n = (S * S) as usize;
    let mut height = vec![0.0f32; n];
    let mut rgba = vec![0u8; n * 4];
    let cell = S as f32 / N as f32;
    let center = |cx: i32, cy: i32| {
        let wx = cx.rem_euclid(N);
        let wy = cy.rem_euclid(N);
        let off = if cy.rem_euclid(2) == 1 { 0.5 } else { 0.0 };
        Vec2::new(
            (cx as f32 + off + (hash3(wx, wy, 1, seed) - 0.5) * 0.3) * cell,
            (cy as f32 + 0.5 + (hash3(wx, wy, 2, seed) - 0.5) * 0.3) * cell,
        )
    };
    for y in 0..S {
        for x in 0..S {
            let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
            let (gx, gy) = ((p.x / cell) as i32, (p.y / cell) as i32);
            let (mut d1, mut d2, mut id) = (f32::MAX, f32::MAX, (0, 0));
            for oy in -1..=1 {
                for ox in -1..=1 {
                    let c = center(gx + ox, gy + oy);
                    let d = p.distance(c);
                    if d < d1 {
                        d2 = d1;
                        d1 = d;
                        id = (gx + ox, gy + oy);
                    } else if d < d2 {
                        d2 = d;
                    }
                }
            }
            let edge = ((d2 - d1) / cell).clamp(0.0, 1.0);
            let dome = (1.0 - (d1 / (cell * 0.7)).powi(2)).max(0.0);
            let i = (y * S + x) as usize;
            height[i] = dome * 0.8 + edge.min(0.15) * 2.0;
            let tone = hash3(id.0.rem_euclid(N), id.1.rem_euclid(N), 3, seed);
            let base = Vec3::new(0.3, 0.58, 0.14).lerp(Vec3::new(0.42, 0.66, 0.16), tone);
            let c = if edge < 0.06 { Vec3::new(0.06, 0.16, 0.05) } else { base * (0.75 + dome * 0.35) };
            put(&mut rgba, i, c);
        }
    }
    let normal = normal_map_from_height(&height, S, 5.0);
    SurfaceTextures {
        albedo: image_with_mips(S, rgba, true),
        normal: image_with_mips(S, normal, false),
    }
}

/// Pulp sunset sky for the inside of a dome: hot orange at the horizon,
/// blood-red overhead, a huge swollen sun toward `sun`. Equirectangular.
pub fn sunset_sky(sun: Vec3) -> Image {
    const W: u32 = 1024;
    const H: u32 = 512;
    let mut data = vec![0u8; (W * H * 4) as usize];
    let sun = sun.normalize();
    for y in 0..H {
        for x in 0..W {
            let lon = (x as f32 + 0.5) / W as f32 * std::f32::consts::TAU;
            let lat = (0.5 - (y as f32 + 0.5) / H as f32) * std::f32::consts::PI;
            // Matches Bevy's UV sphere: u around +Y starting at +X.
            let d = Vec3::new(lat.cos() * lon.cos(), lat.sin(), -lat.cos() * lon.sin());
            let up = d.y.max(0.0);
            let horizon = Vec3::new(1.0, 0.62, 0.28);
            let mid = Vec3::new(0.95, 0.32, 0.18);
            let top = Vec3::new(0.42, 0.08, 0.12);
            let mut c = if up < 0.25 { horizon.lerp(mid, up / 0.25) } else { mid.lerp(top, ((up - 0.25) / 0.75).min(1.0)) };
            let s = d.dot(sun);
            c += Vec3::new(1.0, 0.7, 0.35) * ((s - 0.6) / 0.4).clamp(0.0, 1.0).powf(3.0) * 0.8;
            if s > 0.985 {
                c = Vec3::new(1.0, 0.75, 0.4).lerp(Vec3::new(1.0, 0.92, 0.7), ((s - 0.985) / 0.015).min(1.0));
            }
            let streak = fbm3(Vec3::new(d.x * 2.0, d.y * 18.0, d.z * 2.0), 4, 5);
            c *= 0.9 + streak * 0.2 * (1.0 - up);
            if d.y < 0.0 {
                c = horizon * 0.6;
            }
            let i = ((y * W + x) * 4) as usize;
            data[i] = (c.x.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0) as u8;
            data[i + 1] = (c.y.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0) as u8;
            data[i + 2] = (c.z.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0) as u8;
            data[i + 3] = 255;
        }
    }
    Image::new(
        Extent3d { width: W, height: H, depth_or_array_layers: 1 },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    )
}

/// Rocky / icy world surfaces, equirectangular. Returns the albedo and, for
/// worlds with glowing lava, an emissive map.
#[derive(Clone, Copy)]
pub enum WorldKind {
    Ice,
    Volcanic,
    Desert,
}

pub fn world_texture(seed: u32, kind: WorldKind) -> (Image, Option<Image>) {
    const W: u32 = 1024;
    const H: u32 = 512;
    let mut albedo = vec![0u8; (W * H * 4) as usize];
    let mut glow = vec![0u8; (W * H * 4) as usize];
    for y in 0..H {
        for x in 0..W {
            let lon = (x as f32 + 0.5) / W as f32 * std::f32::consts::TAU;
            let lat = ((y as f32 + 0.5) / H as f32 - 0.5) * std::f32::consts::PI;
            let d = Vec3::new(lat.cos() * lon.cos(), -lat.sin(), lat.cos() * lon.sin());
            let n = fbm3(d * 3.0, 6, seed);
            let fine = fbm3(d * 22.0, 3, seed ^ 7);
            let (c, g) = match kind {
                WorldKind::Ice => {
                    // Blue-white ice sheets, dark crevasse lines and frozen seas.
                    let crack = (1.0 - ((fbm3(d * 9.0, 4, seed ^ 11) - 0.5).abs() * 30.0).min(1.0)) * 0.6;
                    let base = Vec3::new(0.78, 0.86, 0.92).lerp(Vec3::new(0.45, 0.6, 0.72), smooth(((n - 0.45) * 4.0).clamp(0.0, 1.0)));
                    (base * (0.9 + fine * 0.2) * (1.0 - crack * 0.5), Vec3::ZERO)
                }
                WorldKind::Volcanic => {
                    let crack = 1.0 - ((fbm3(d * 7.0, 4, seed ^ 5) - 0.5).abs() * 18.0).min(1.0);
                    let lava = crack * smooth(((n - 0.4) * 3.0).clamp(0.0, 1.0));
                    let rock = Vec3::new(0.12, 0.1, 0.09).lerp(Vec3::new(0.28, 0.2, 0.15), fine);
                    (rock.lerp(Vec3::new(0.9, 0.35, 0.05), lava), Vec3::new(1.0, 0.35, 0.05) * lava)
                }
                WorldKind::Desert => {
                    let dunes = ((d.y * 40.0 + n * 20.0).sin() * 0.5 + 0.5) * 0.15;
                    let base = Vec3::new(0.7, 0.5, 0.32).lerp(Vec3::new(0.45, 0.28, 0.18), smooth(((n - 0.4) * 3.0).clamp(0.0, 1.0)));
                    (base * (0.9 + dunes + fine * 0.1), Vec3::ZERO)
                }
            };
            let i = ((y * W + x) * 4) as usize;
            for (k, v) in [c.x, c.y, c.z].into_iter().enumerate() {
                albedo[i + k] = (v.clamp(0.0, 1.0) * 255.0) as u8;
            }
            for (k, v) in [g.x, g.y, g.z].into_iter().enumerate() {
                glow[i + k] = (v.clamp(0.0, 1.0) * 255.0) as u8;
            }
            albedo[i + 3] = 255;
            glow[i + 3] = 255;
        }
    }
    let make = |data: Vec<u8>| {
        let mut image = Image::new(
            Extent3d { width: W, height: H, depth_or_array_layers: 1 },
            TextureDimension::D2,
            data,
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::RENDER_WORLD,
        );
        let mut sampler = ImageSamplerDescriptor::linear();
        sampler.address_mode_u = ImageAddressMode::Repeat;
        image.sampler = ImageSampler::Descriptor(sampler);
        image
    };
    let emissive = matches!(kind, WorldKind::Volcanic).then(|| make(glow));
    (make(albedo), emissive)
}

// ---------------------------------------------------------------------------
// Ship hull plating, by race
// ---------------------------------------------------------------------------

/// How a race plates a hull (see `hull_plating`).
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Plating {
    /// Riveted panels of every size, hatches, grilles, access plates.
    Panels,
    /// Great armour slabs, deep seams, bolt heads, weld beads.
    Armour,
    /// Long smooth panels with hairline seams.
    Smooth,
    /// Overlapping carapace scales with growth lines.
    Carapace,
    /// Dressed stone in courses, chisel-bevelled.
    Stone,
}

/// Splits the S×S square into panels, guillotine-style (tileable: every
/// cut is inside the square). Returns (x0, y0, w, h).
fn panel_layout(s: u32, min: u32, max: u32, seed: u32) -> Vec<(u32, u32, u32, u32)> {
    let mut out = Vec::new();
    let mut stack = vec![(0u32, 0u32, s, s, 0u32)];
    while let Some((x, y, w, h, d)) = stack.pop() {
        let k = hash_u32(seed ^ x.wrapping_mul(7919) ^ y.wrapping_mul(104729) ^ d.wrapping_mul(31));
        let big = w.max(h);
        let stop = big <= max && (big <= min * 2 || k % 3 == 0);
        if stop {
            out.push((x, y, w, h));
            continue;
        }
        // Cut across the longer side, on a min-sized grid.
        let along_x = w > h || (w == h && k & 8 == 0);
        let len = if along_x { w } else { h };
        let cells = len / min;
        if cells < 2 {
            out.push((x, y, w, h));
            continue;
        }
        let at = (1 + (k >> 4) % (cells - 1)) * min;
        if along_x {
            stack.push((x, y, at, h, d + 1));
            stack.push((x + at, y, w - at, h, d + 1));
        } else {
            stack.push((x, y, w, at, d + 1));
            stack.push((x, y + at, w, h - at, d + 1));
        }
    }
    out
}

/// Tileable hull plating: albedo (light neutral, for the material's colour to
/// tint) and a normal map. One tile is meant to cover about 8 m of hull.
pub fn hull_plating(seed: u32, style: Plating) -> SurfaceTextures {
    const S: u32 = 512;
    let n = (S * S) as usize;
    let mut height = vec![0.5f32; n];
    let mut tone = vec![0.82f32; n];
    let sf = S as f32;
    let grime = |x: u32, y: u32, scale: i32, s: u32| fbm2_tiled(Vec2::new(x as f32, y as f32) / sf * scale as f32, scale, 4, seed ^ s);
    match style {
        Plating::Panels | Plating::Armour => {
            let armour = style == Plating::Armour;
            let (min, max) = if armour { (64, 256) } else { (32, 256) };
            for (pi, &(x0, y0, w, h)) in panel_layout(S, min, max, seed).iter().enumerate() {
                let k = hash_u32(seed ^ (pi as u32).wrapping_mul(2654435761));
                let t = 0.86 + 0.12 * ((k % 1000) as f32 / 1000.0 - 0.5) * 2.0;
                let raised = if armour { 0.55 + 0.1 * ((k >> 10) % 3) as f32 } else { 0.5 + 0.04 * ((k >> 10) % 3) as f32 };
                let kind = (k >> 14) % 12;
                let seam = if armour { 3.0 } else { 1.6 };
                for y in y0..y0 + h {
                    for x in x0..x0 + w {
                        let i = (y * S + x) as usize;
                        let (lx, ly) = ((x - x0) as f32, (y - y0) as f32);
                        let (wf, hf) = (w as f32, h as f32);
                        let edge = lx.min(ly).min(wf - 1.0 - lx).min(hf - 1.0 - ly);
                        let mut hh = raised;
                        let mut c = t;
                        if edge < seam {
                            hh = 0.0;
                            c *= 0.45;
                        } else if edge < seam + 3.0 {
                            // A bevel down into the seam.
                            hh = raised * (edge - seam) / 3.0;
                        }
                        // Fasteners along the edges (rivets) or at the
                        // corners (bolts).
                        if armour {
                            for (cx, cy) in [(9.0, 9.0), (wf - 10.0, 9.0), (9.0, hf - 10.0), (wf - 10.0, hf - 10.0)] {
                                let d = ((lx - cx).powi(2) + (ly - cy).powi(2)).sqrt();
                                if d < 4.5 {
                                    hh = raised + 0.35 * (1.0 - (d / 4.5).powi(2));
                                    c = t * 0.9;
                                }
                            }
                        } else if kind < 7 && edge > seam + 3.0 && edge < seam + 7.0 {
                            let along = if (lx - (seam + 5.0)).abs() < 2.0 || (wf - 1.0 - lx - (seam + 5.0)).abs() < 2.0 { ly } else { lx };
                            let m = along % 10.0;
                            let d = ((m - 5.0).powi(2) + (edge - (seam + 5.0)).powi(2)).sqrt();
                            if d < 1.6 {
                                hh = raised + 0.12;
                                c = t * 1.06;
                            }
                        }
                        let inner = edge - seam - 6.0;
                        if !armour && inner > 0.0 {
                            match kind {
                                // A grille.
                                0 if inner > 6.0 && (lx as u32 / 4) % 2 == 0 => {
                                    hh = raised - 0.25;
                                    c *= 0.4;
                                }
                                // An inset access plate.
                                1 | 2 if (4.0..6.0).contains(&inner) => {
                                    hh = raised - 0.15;
                                    c *= 0.6;
                                }
                                1 if inner > 6.0 => hh = raised + 0.06,
                                // A stencilled marking (paint only).
                                3 if inner > 4.0 && ly < seam + 18.0 && lx < wf * 0.45 && ((lx as u32 / 3) % 3 != 2) => c *= 0.55,
                                _ => {}
                            }
                        }
                        if armour {
                            // Weld beads beside the seams, scoring across the slab.
                            if edge >= seam && edge < seam + 2.0 {
                                hh += 0.08 * (((lx + ly) * 1.7).sin() * 0.5 + 0.5);
                            }
                            let scratch = fbm2_tiled(Vec2::new(x as f32 / sf * 64.0, y as f32 / sf * 4.0), 64, 2, seed ^ 0x51);
                            if scratch > 0.72 {
                                c *= 1.12;
                                hh -= 0.03;
                            }
                        }
                        height[i] = hh;
                        tone[i] = c;
                    }
                }
            }
            for y in 0..S {
                for x in 0..S {
                    let i = (y * S + x) as usize;
                    let g = grime(x, y, 8, 0xabc);
                    // Streaks run along the hull (texture y).
                    let streak = fbm2_tiled(Vec2::new(x as f32 / sf * 48.0, y as f32 / sf * 3.0), 48, 3, seed ^ 0x77);
                    tone[i] *= 0.8 + 0.35 * g - if armour { 0.25 } else { 0.12 } * streak;
                    height[i] += (g - 0.5) * 0.04;
                }
            }
        }
        Plating::Smooth => {
            // Rows of long panels, hairline seams, a gentle sheen variation.
            let rows = [128u32, 96, 160, 128];
            let mut y0 = 0;
            for (r, &rh) in rows.iter().enumerate() {
                let mut x0 = 0u32;
                let mut k = 0u32;
                while x0 < S {
                    let w = [256u32, 192, 320][(hash_u32(seed ^ r as u32 * 31 ^ k * 7) % 3) as usize].min(S - x0);
                    let t = 0.9 + 0.05 * hash3(r as i32, k as i32, 1, seed);
                    for y in y0..y0 + rh {
                        for x in x0..x0 + w {
                            let i = (y * S + x) as usize;
                            let edge = ((x - x0) as f32).min((y - y0) as f32).min((x0 + w - 1 - x) as f32).min((y0 + rh - 1 - y) as f32);
                            height[i] = if edge < 1.0 { 0.2 } else { 0.5 + 0.05 * (edge / 40.0).min(1.0) };
                            tone[i] = if edge < 1.0 { t * 0.7 } else { t };
                        }
                    }
                    x0 += w;
                    k += 1;
                }
                y0 += rh;
            }
            for y in 0..S {
                for x in 0..S {
                    let i = (y * S + x) as usize;
                    tone[i] *= 0.94 + 0.1 * grime(x, y, 4, 0x3c);
                }
            }
        }
        Plating::Carapace => {
            // Shingled scales: each row overlaps the one below it, every
            // other row offset by half a scale.
            let (sw, sh) = (64.0f32, 48.0f32);
            for y in 0..S {
                for x in 0..S {
                    let i = (y * S + x) as usize;
                    let (fx, fy) = (x as f32, y as f32);
                    let row = (fy / sh).floor();
                    let off = if row as i32 % 2 == 0 { 0.0 } else { sw * 0.5 };
                    let u = ((fx + off) % sw) / sw;
                    let v = (fy - row * sh) / sh;
                    // The free edge of the scale is rounded.
                    let lip = 0.82 + 0.16 * (1.0 - ((u - 0.5) * 2.0).powi(2)).max(0.0).sqrt();
                    let k = hash_u32(seed ^ ((row as u32).wrapping_mul(977)) ^ (((fx + off) / sw) as u32).wrapping_mul(31));
                    let t = 0.84 + 0.1 * ((k % 100) as f32 / 100.0);
                    let (hh, c) = if v < lip {
                        // Rising toward the free edge, a ridge down the middle.
                        let ridge = 0.06 * (1.0 - ((u - 0.5) * 6.0).abs().min(1.0));
                        (0.25 + 0.55 * (v / lip) + ridge, t * (0.85 + 0.2 * v))
                    } else {
                        (0.1, t * 0.5)
                    };
                    // Growth lines across each scale.
                    let lines = 0.03 * ((v * 40.0).sin() * 0.5 + 0.5);
                    height[i] = hh + lines;
                    tone[i] = c * (0.9 + 0.15 * grime(x, y, 4, 0x91));
                }
            }
        }
        Plating::Stone => {
            // Courses of blocks, staggered, bevelled, pitted.
            let ch = 64u32;
            for row in 0..S / ch {
                let mut x0 = (hash_u32(seed ^ row * 17) % 4) * 32;
                let start = x0;
                let mut k = 0;
                // Lay blocks round from the offset and wrap.
                let mut laid = 0;
                while laid < S {
                    let w = [96u32, 128, 160, 192][(hash_u32(seed ^ row * 131 ^ k * 7) % 4) as usize].min(S - laid);
                    let t = 0.8 + 0.18 * hash3(row as i32, k as i32, 5, seed);
                    for yy in 0..ch {
                        for xx in 0..w {
                            let x = (x0 + xx) % S;
                            let y = row * ch + yy;
                            let i = (y * S + x) as usize;
                            let edge = (xx as f32).min(yy as f32).min((w - 1 - xx) as f32).min((ch - 1 - yy) as f32);
                            let bevel = (edge / 5.0).min(1.0);
                            height[i] = 0.15 + 0.5 * bevel;
                            tone[i] = t * (0.6 + 0.4 * bevel);
                        }
                    }
                    x0 = (x0 + w) % S;
                    laid += w;
                    k += 1;
                }
                let _ = start;
            }
            for y in 0..S {
                for x in 0..S {
                    let i = (y * S + x) as usize;
                    let p = fbm2_tiled(Vec2::new(x as f32, y as f32) / sf * 32.0, 32, 4, seed ^ 0x5a);
                    height[i] += (p - 0.5) * 0.12;
                    tone[i] *= 0.85 + 0.25 * grime(x, y, 6, 0x7e);
                }
            }
        }
    }
    let mut rgba = vec![0u8; n * 4];
    for i in 0..n {
        put(&mut rgba, i, Vec3::splat(tone[i]));
    }
    if style == Plating::Stone {
        // The dust of ages: pale grey-brown drifts in broad patches, and
        // settled into every joint between the blocks. (Only colour: the
        // stone's shape stays as it was cut.)
        let dust = Vec3::new(1.3, 1.17, 0.98);
        for y in 0..S {
            for x in 0..S {
                let i = (y * S + x) as usize;
                let drift = fbm2_tiled(Vec2::new(x as f32, y as f32) / sf * 4.0, 4, 5, seed ^ 0xd5);
                let fine = fbm2_tiled(Vec2::new(x as f32, y as f32) / sf * 48.0, 48, 3, seed ^ 0xd7);
                let patch = ((drift - 0.42) / 0.25).clamp(0.0, 1.0);
                let joint = ((0.42 - height[i]) / 0.2).clamp(0.0, 1.0);
                let d = (patch * 0.65 + joint * 0.45) * (0.75 + 0.5 * fine);
                let c = Vec3::splat(tone[i]).lerp(dust * (0.8 + 0.2 * tone[i]), d.min(0.85));
                put(&mut rgba, i, c);
            }
        }
    }
    let strength = match style {
        Plating::Armour => 7.0,
        Plating::Panels => 5.0,
        Plating::Smooth => 3.0,
        Plating::Carapace => 6.0,
        Plating::Stone => 6.0,
    };
    let normal = normal_map_from_height(&height, S, strength);
    SurfaceTextures { albedo: image_with_mips(S, rgba, true), normal: image_with_mips(S, normal, false) }
}

/// A window seen from outside: glass with a frame's shadow round it, a
/// mullion or two, and the room beyond lit from its ceiling. Used as the
/// emissive map (the room's light) on dark, glossy glass.
pub fn window_glow(seed: u32) -> Image {
    const S: u32 = 64;
    let mut rgba = vec![0u8; (S * S * 4) as usize];
    for y in 0..S {
        for x in 0..S {
            let i = (y * S + x) as usize;
            let (u, v) = (x as f32 / (S - 1) as f32, y as f32 / (S - 1) as f32);
            // The room: brightest under its ceiling, falling off down to the
            // floor, a little uneven.
            let mut l = 0.35 + 0.65 * (1.0 - v).powf(1.6);
            l *= 0.85 + 0.3 * hash3((u * 6.0) as i32, (v * 4.0) as i32, 0, seed);
            // Frame shadow at the edges, and a mullion down the middle and
            // across a third of the way down.
            let edge = u.min(v).min(1.0 - u).min(1.0 - v);
            if edge < 0.06 || (u - 0.5).abs() < 0.025 || (v - 0.33).abs() < 0.02 {
                l = 0.0;
            } else if edge < 0.12 {
                l *= (edge - 0.06) / 0.06;
            }
            put(&mut rgba, i, Vec3::splat(l));
        }
    }
    image_with_mips(S, rgba, true)
}
