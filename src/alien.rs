//! Aliens made by modding the human base model at runtime.
//!
//! A [`Morph`] says how to change a body: bone proportions (head, chest,
//! arms, legs, hands), skin colour and pattern, how glossy the skin is, a hue
//! shift for the clothes, and bits bolted onto the head (crests, horns, tusks,
//! compound eyes, mandibles, antennae, frills...). Skin textures are generated
//! when first needed by recolouring the baked outfit through its skin/cloth
//! mask. Each new game also rolls a few never-before-seen species.

use bevy::{
    asset::RenderAssetUsages,
    image::{CompressedImageFormats, ImageSampler, ImageType},
    light::NotShadowCaster,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

use crate::{
    meshes::{profile, spline, tube},
    rig::{Kit, Sex},
    textures::{fbm3, hash3},
};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Pattern {
    Plain,
    Spots,
    Stripes,
    Scales,
}

#[allow(dead_code)]
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Extra {
    Crest(Color),
    Horns,
    Tusks,
    BrowPlate,
    CompoundEyes,
    Mandibles,
    Antennae,
    Frill(Color),
    ThirdEye(Color),
    GlowEyes(Color),
}

#[derive(Component, Clone, Debug)]
pub struct Morph {
    /// Identifies the generated skin texture (same key, same texture).
    pub key: u32,
    pub head: f32,
    pub chest: f32,
    pub arms: f32,
    pub legs: f32,
    pub hands: f32,
    pub skin: Color,
    pub pattern: Pattern,
    pub pattern_color: Color,
    /// 0 = matte hide, 1 = glossy chitin.
    pub gloss: f32,
    /// Clothing hue rotation in degrees.
    pub cloth_hue: f32,
    pub extras: Vec<Extra>,
    /// Belly and hip width (1 = average; up to ~1.4 heavy, ~0.8 slight).
    pub girth: f32,
    /// A second pair of arms, below the first.
    pub arms4: bool,
    /// Neck length (1 = human).
    pub neck: f32,
    /// A tail, in this colour.
    pub tail: Option<Color>,
    /// The head's shape: the race-kit mesh itself, reshaped (sculpt.rs).
    pub face: crate::sculpt::Face,
    /// Hands: three digits (two big fingers and a thumb: the ring and little
    /// fingers are merged into the middle in the mesh), and how big the
    /// fingers are.
    pub fingers3: bool,
    pub finger: f32,
    /// Foot width (1 = human).
    pub feet: f32,
    /// Walks high on the balls of its feet, knees forward, heels raised
    /// (limbs.rs bends the legs over every animation).
    pub digitigrade: bool,
    /// The outfitter's skin colour, laid over a species' own skin.
    pub tint: Option<Color>,
    /// The outfitter's hair colour (people with hair).
    pub hair: Option<Color>,
}

impl Morph {
    /// Tall, slender, blue-grey, a swept crest.
    pub fn tessari(variant: u32) -> Self {
        let _ = variant;
        Self {
            key: 100 + variant % 3,
            // Tall and slender: long legs and arms, a narrow trunk.
            head: 1.02,
            chest: 0.88,
            arms: 1.08,
            legs: 1.1,
            hands: 1.15,
            skin: Color::srgb(0.45, 0.56, 0.66),
            pattern: Pattern::Stripes,
            pattern_color: Color::srgb(0.3, 0.38, 0.5),
            gloss: 0.2,
            cloth_hue: 150.0,
            // Subtle: striped blue-grey skin and pale glowing eyes.
            extras: vec![Extra::GlowEyes(Color::srgb(0.6, 0.9, 1.0))],
            girth: 0.84,
            arms4: false,
            neck: 1.1,
            tail: None,
            face: crate::sculpt::Face::Tessari,
            // Long, elegant fingers.
            fingers3: false,
            finger: 1.22,
            feet: 0.9,
            digitigrade: false,
            tint: None,
            hair: None,
        }
    }

    /// The Vorr: tall, lean hunters with a long, low, crested skull, a short
    /// blunt muzzle and frilled temples; brick-red scaled hide, three thick
    /// clawed digits, and they walk high on their toes.
    pub fn vorr(variant: u32) -> Self {
        Self {
            key: 200 + variant % 2,
            head: 1.02,
            chest: 1.02,
            arms: 1.06,
            legs: 1.06,
            hands: 1.12,
            skin: Color::srgb(0.55, 0.3, 0.22),
            pattern: Pattern::Scales,
            pattern_color: Color::srgb(0.3, 0.14, 0.1),
            gloss: 0.35,
            cloth_hue: if variant % 2 == 0 { -20.0 } else { 40.0 },
            extras: Vec::new(),
            girth: 1.02,
            arms4: false,
            neck: 1.2,
            tail: None,
            face: crate::sculpt::Face::Vorr,
            fingers3: true,
            finger: 1.25,
            feet: 1.1,
            digitigrade: true,
            tint: None,
            hair: None,
        }
    }

    /// The Oruun (the Wheelborn): tall and unhurried, violet-skinned and
    /// darker-mottled, a high dome swept back over ridged brows and a ridged
    /// nose; patient walkers, slow to move.
    pub fn oruun(variant: u32) -> Self {
        Self {
            key: 400 + variant % 2,
            head: 1.03,
            chest: 0.94,
            arms: 1.04,
            legs: 1.04,
            hands: 1.08,
            skin: Color::srgb(0.42, 0.3, 0.55),
            pattern: Pattern::Spots,
            pattern_color: Color::srgb(0.26, 0.17, 0.38),
            gloss: 0.25,
            cloth_hue: if variant % 2 == 0 { 0.0 } else { 160.0 },
            extras: Vec::new(),
            girth: 0.95,
            arms4: false,
            neck: 1.08,
            tail: None,
            face: crate::sculpt::Face::Oruun,
            fingers3: false,
            finger: 1.15,
            feet: 1.0,
            digitigrade: false,
            tint: None,
            hair: None,
        }
    }

    /// The Silent, makers of the green sphere: chitin-skinned and
    /// four-armed, with a mantis head of great dark eyes; matte, earthy green
    /// hide, and short, thick-thighed legs on wide flat feet.
    pub fn silent(variant: u32) -> Self {
        Self {
            key: 300 + variant % 2,
            head: 1.08,
            chest: 0.9,
            arms: 1.1,
            legs: 0.92,
            hands: 1.25,
            skin: Color::srgb(0.12, 0.2, 0.13),
            pattern: Pattern::Scales,
            pattern_color: Color::srgb(0.06, 0.11, 0.07),
            gloss: 0.15,
            cloth_hue: if variant % 2 == 0 { 220.0 } else { 280.0 },
            // Huge dark eyes in a sculpted mantis head; a second pair of
            // arms, rigged and animated (limbs.rs).
            extras: vec![Extra::GlowEyes(Color::srgb(0.02, 0.025, 0.03))],
            girth: 1.25,
            arms4: true,
            neck: 1.1,
            tail: None,
            face: crate::sculpt::Face::Silent,
            fingers3: true,
            finger: 1.4,
            feet: 1.4,
            digitigrade: false,
            tint: None,
            hair: None,
        }
    }

    /// The Ixil: tall, gaunt and long-necked, obsidian hide veined with
    /// green, arms to the knee, a great smooth mask of a face, thin slits of
    /// green light for eyes. They stand very straight.
    pub fn ixil(variant: u32) -> Self {
        Self {
            // (The slender body, the sealed suit cut: see rig.rs / clothes.rs.)
            key: 200_000 + (variant % 2) * 4,
            head: 1.12,
            chest: 0.8,
            arms: 1.28,
            legs: 1.1,
            hands: 1.35,
            skin: Color::srgb(0.05, 0.055, 0.06),
            pattern: Pattern::Stripes,
            pattern_color: Color::srgb(0.1, 0.35, 0.16),
            gloss: 0.7,
            cloth_hue: 120.0,
            extras: vec![Extra::GlowEyes(Color::srgb(0.35, 1.0, 0.45))],
            girth: 0.8,
            arms4: false,
            neck: 1.35,
            tail: None,
            face: crate::sculpt::Face::Ixil,
            fingers3: false,
            finger: 1.6,
            feet: 0.8,
            digitigrade: false,
            tint: None,
            hair: None,
        }
    }

    /// An ordinary human, varied: skin tone, build, and the colour of their
    /// clothes. `uniform` keeps the clothes as issued (guards).
    pub fn human(seed: u32, uniform: bool) -> Self {
        let r = |k: i32| hash3(seed as i32, k, 23, 811);
        const TONES: [(f32, f32, f32); 5] = [(0.86, 0.68, 0.57), (0.76, 0.57, 0.45), (0.62, 0.44, 0.32), (0.47, 0.32, 0.22), (0.33, 0.22, 0.15)];
        let tone = (r(0) * TONES.len() as f32) as usize % TONES.len();
        let (sr, sg, sb) = TONES[tone];
        let hue = if uniform { 0 } else { (r(1) * 4.0) as u32 % 4 };
        Self {
            // Textures are shared between people with the same tone and clothing hue.
            key: 500 + tone as u32 * 10 + hue,
            head: 0.93 + r(2) * 0.14,
            chest: 0.9 + r(3) * 0.18,
            arms: 0.94 + r(4) * 0.12,
            legs: 0.9 + r(5) * 0.18,
            hands: 1.0,
            girth: 0.84 + r(6).powf(1.8) * 0.5,
            skin: Color::srgb(sr, sg, sb),
            pattern: Pattern::Plain,
            pattern_color: Color::srgb(sr, sg, sb),
            gloss: 0.05,
            cloth_hue: [0.0, 35.0, -40.0, 160.0][hue as usize],
            extras: Vec::new(),
            arms4: false,
            neck: 1.0,
            tail: None,
            face: crate::sculpt::Face::None,
            fingers3: false,
            finger: 1.0,
            feet: 1.0,
            digitigrade: false,
            tint: None,
            hair: None,
        }
    }

    /// A species nobody has catalogued: rolled from the universe seed.
    pub fn random(seed: u32) -> Self {
        let r = |k: i32| hash3(seed as i32, k, 17, 404);
        let hue = r(0) * 360.0;
        let skin = Color::hsl(hue, 0.15 + r(1) * 0.3, 0.25 + r(2) * 0.25);
        let accent = Color::hsl((hue + 120.0 + r(3) * 120.0) % 360.0, 0.7, 0.5);
        // Subtle, like most aliens on screen: patterned skin, a brow ridge,
        // odd eyes; or the classic big-headed grey. No horns, no tails.
        let kind = (r(4) * 4.0) as usize % 4;
        let pattern = [Pattern::Spots, Pattern::Scales, Pattern::Stripes, Pattern::Plain][kind];
        // (Brows, crests and ridges are sculpted into the head: sculpt.rs.)
        let mut extras = Vec::new();
        if kind == 3 || r(12) < 0.3 {
            extras.push(Extra::GlowEyes(if kind == 3 { Color::srgb(0.03, 0.03, 0.04) } else { accent }));
        }
        let skin = if kind == 3 { Color::srgb(0.55, 0.6, 0.58) } else { skin };
        Self {
            key: 1000 + seed % 100_000,
            head: if kind == 3 { 1.15 } else { 0.95 + r(5) * 0.12 },
            chest: 0.85 + r(6) * 0.4,
            arms: 0.9 + r(7) * 0.3,
            legs: 0.9 + r(8) * 0.2,
            hands: 0.9 + r(9) * 0.45,
            skin,
            pattern,
            pattern_color: skin.darker(0.12),
            gloss: r(31),
            cloth_hue: r(32) * 360.0,
            extras,
            girth: 0.85 + r(37) * 0.45,
            arms4: false,
            neck: 0.95 + r(35) * 0.15,
            tail: None,
            face: crate::sculpt::Face::Unknown(seed),
            // Hands and legs of their own too.
            fingers3: r(40) < 0.35,
            finger: 0.9 + r(41) * 0.5,
            feet: 0.85 + r(42) * 0.45,
            digitigrade: r(43) < 0.3,
            tint: None,
            hair: None,
        }
    }

    /// Bone scales by name (non-uniform: necks stretch along their length).
    pub fn bone_scale3(&self, bone: &str) -> Option<Vec3> {
        match bone {
            // The neck bone runs along its local Y; stretch it, and squash the
            // head back so it isn't stretched too.
            "neck_01" if self.neck != 1.0 => Some(Vec3::new(1.0, self.neck, 1.0)),
            // Girth: a wider middle and heavier legs; the chest above is
            // scaled back so shoulders, arms and head stay in proportion.
            "spine_01" if self.girth != 1.0 => Some(Vec3::new(self.girth, 1.0, self.girth)),
            "spine_03" if self.girth != 1.0 => Some(Vec3::new(self.chest / self.girth.sqrt(), self.chest, self.chest / self.girth.sqrt())),
            "thigh_l" | "thigh_r" if self.girth != 1.0 => Some(Vec3::new(self.legs * self.girth.sqrt(), self.legs, self.legs * self.girth.sqrt())),
            "Head" => Some(Vec3::new(self.head, self.head / self.neck, self.head)),
            "foot_l" | "foot_r" if self.feet != 1.0 => Some(Vec3::new(self.feet, 1.0 + (self.feet - 1.0) * 0.4, self.feet)),
            n if self.finger != 1.0 && ["index_01", "middle_01", "ring_01", "thumb_01"].iter().any(|f| n.starts_with(f)) => Some(Vec3::splat(self.finger)),
            _ => self.bone_scale(bone).map(Vec3::splat),
        }
    }

    /// Bone scales by name.
    pub fn bone_scale(&self, bone: &str) -> Option<f32> {
        Some(match bone {
            "Head" => self.head,
            "spine_03" => self.chest,
            "upperarm_l" | "upperarm_r" => self.arms,
            "thigh_l" | "thigh_r" => self.legs,
            "hand_l" | "hand_r" => self.hands / self.arms.max(0.01),
            _ => return None,
        })
    }
}

/// This universe's random seed (a new one each run, or BTF_SEED=<n>).
#[derive(Resource, Clone, Copy)]
pub struct UniverseSeed(pub u32);

impl Default for UniverseSeed {
    fn default() -> Self {
        let seed = std::env::var("BTF_SEED").ok().and_then(|s| s.parse().ok()).unwrap_or_else(|| {
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos() ^ d.as_secs() as u32).unwrap_or(7)
        });
        Self(seed)
    }
}

fn asset_root() -> std::path::PathBuf {
    crate::assets_dir()
}

fn read_rgba(path: &std::path::Path, srgb: bool) -> Option<(Vec<u8>, u32, u32)> {
    let fail = |why: &str| {
        warn!("alien skin: {why}: {}", path.display());
        None
    };
    let Ok(bytes) = std::fs::read(path) else { return fail("can't read") };
    let ext = path.extension()?.to_str()?;
    let img = match Image::from_buffer(&bytes, ImageType::Extension(ext), CompressedImageFormats::NONE, srgb, ImageSampler::Default, RenderAssetUsages::default()) {
        Ok(i) => i,
        Err(e) => return fail(&format!("can't decode ({e})")),
    };
    let format = img.texture_descriptor.format;
    let img = if matches!(format, TextureFormat::Rgba8UnormSrgb | TextureFormat::Rgba8Unorm) {
        img
    } else {
        match img.convert(if srgb { TextureFormat::Rgba8UnormSrgb } else { TextureFormat::Rgba8Unorm }) {
            Some(i) => i,
            None => return fail(&format!("can't convert from {format:?}")),
        }
    };
    let (w, h) = (img.width(), img.height());
    match img.data {
        Some(d) => Some((d, w, h)),
        None => fail("no pixel data"),
    }
}

/// The outfit texture for (sex, kit), with alien skin painted through the mask
/// and the clothes hue-shifted. Half resolution (1024²) to keep memory sane.
pub fn alien_texture(sex: Sex, kit: Kit, m: &Morph) -> Option<Image> {
    let sex_s = match sex {
        Sex::Male => "male",
        Sex::Female => "female",
    };
    let base = asset_root().join("quaternius/outfits").join(format!("{sex_s}_{}", kit.file()));
    let (color, cw, ch) = read_rgba(&base.with_file_name(format!("{sex_s}_{}_color.jpg", kit.file())), true)?;
    let (mask, mw, mh) = read_rgba(&base.with_file_name(format!("{sex_s}_{}_mask.png", kit.file())), false)?;
    let (w, h) = (mw, mh);
    let step = (cw / w).max(1);
    let skin = m.skin.to_srgba();
    let spot = m.pattern_color.to_srgba();
    let mut out = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            // Downsample the colour map to the mask's resolution.
            let (sx, sy) = ((x * step).min(cw - 1), (y * step).min(ch - 1));
            let ci = ((sy * cw + sx) * 4) as usize;
            let c = Vec3::new(color[ci] as f32, color[ci + 1] as f32, color[ci + 2] as f32) / 255.0;
            let mi = ((y * w + x) * 4) as usize;
            let (ks, kc) = (mask[mi] as f32 / 255.0, mask[mi + 1] as f32 / 255.0);
            let mut px = c;
            if ks > 0.0 {
                // Keep the painted shading, swap the colour.
                let lum = c.dot(Vec3::new(0.3, 0.55, 0.15));
                let shade = (lum / 0.5).powf(0.8).clamp(0.3, 1.6);
                let uv = Vec3::new(x as f32 / w as f32, y as f32 / h as f32, 0.0);
                let p = match m.pattern {
                    Pattern::Plain => 0.0,
                    Pattern::Spots => ((fbm3(uv * 38.0, 2, m.key) - 0.55) * 8.0).clamp(0.0, 1.0),
                    Pattern::Stripes => (((uv.y * 90.0 + fbm3(uv * 12.0, 3, m.key) * 14.0).sin() - 0.3) * 2.0).clamp(0.0, 1.0),
                    Pattern::Scales => {
                        let q = uv.truncate() * 160.0;
                        let cell = (q - q.round()).length();
                        (cell * 2.4).clamp(0.0, 1.0) * 0.8
                    }
                };
                let tint = Vec3::new(skin.red, skin.green, skin.blue).lerp(Vec3::new(spot.red, spot.green, spot.blue), p);
                let alien = tint * shade;
                px = px.lerp(alien, ks);
            }
            if kc > 0.0 && m.cloth_hue != 0.0 {
                let shifted: Srgba = Hsla::from(Srgba::new(c.x, c.y, c.z, 1.0)).rotate_hue(m.cloth_hue).into();
                px = px.lerp(Vec3::new(shifted.red, shifted.green, shifted.blue), kc);
            }
            out[mi] = (px.x.clamp(0.0, 1.0) * 255.0) as u8;
            out[mi + 1] = (px.y.clamp(0.0, 1.0) * 255.0) as u8;
            out[mi + 2] = (px.z.clamp(0.0, 1.0) * 255.0) as u8;
            out[mi + 3] = 255;
        }
    }
    Some(Image::new(
        Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        TextureDimension::D2,
        out,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    ))
}

/// Builds the head attachments in the model's own (T-pose) space: head about
/// y = 1.70, face toward +Z. The caller parents the result to the head bone.
pub fn spawn_extras(commands: &mut Commands, meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>, parent: Entity, m: &Morph) {
    fn mat(materials: &mut Assets<StandardMaterial>, c: Color, rough: f32, metal: f32) -> Handle<StandardMaterial> {
        materials.add(StandardMaterial { base_color: c, perceptual_roughness: rough, metallic: metal, ..default() })
    }
    fn glow(materials: &mut Assets<StandardMaterial>, c: Color) -> Handle<StandardMaterial> {
        let l = c.to_linear();
        materials.add(StandardMaterial { base_color: c, emissive: LinearRgba::rgb(l.red * 6.0, l.green * 6.0, l.blue * 6.0), ..default() })
    }
    fn put(commands: &mut Commands, meshes: &mut Assets<Mesh>, parent: Entity, mesh: Mesh, mat: &Handle<StandardMaterial>, t: Transform) {
        commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(mat.clone()), t, ChildOf(parent)));
    }
    fn curve(pts: &[Vec3], r0: f32, r1: f32) -> Mesh {
        let p = spline(pts, 4);
        let n = p.len();
        tube(&p, &profile(&[Vec2::splat(r0), Vec2::splat(r1)], n), 8)
    }
    let bone = mat(materials, Color::srgb(0.85, 0.8, 0.68), 0.35, 0.0);
    let skin = mat(materials, m.skin, 0.9 - m.gloss * 0.7, m.gloss * 0.3);
    let dark = mat(materials, m.pattern_color, 0.5, 0.2);
    let v = Vec3::new;
    for e in &m.extras {
        match *e {
            Extra::Crest(c) => {
                let crest = mat(materials, c, 0.45, 0.0);
                let p = spline(&[v(0.0, 1.79, 0.06), v(0.0, 1.9, -0.02), v(0.0, 1.92, -0.12), v(0.0, 1.84, -0.24)], 4);
                let n = p.len();
                put(commands, meshes, parent, tube(&p, &profile(&[Vec2::new(0.012, 0.03), Vec2::new(0.012, 0.07), Vec2::new(0.008, 0.05), Vec2::new(0.003, 0.01)], n), 8), &crest, Transform::default());
            }
            Extra::Horns => {
                for s in [-1.0f32, 1.0] {
                    put(commands, meshes, parent, curve(&[v(s * 0.055, 1.8, 0.02), v(s * 0.11, 1.87, -0.03), v(s * 0.12, 1.95, -0.12)], 0.02, 0.004), &bone, Transform::default());
                }
            }
            Extra::Tusks => {
                for s in [-1.0f32, 1.0] {
                    put(commands, meshes, parent, curve(&[v(s * 0.03, 1.625, 0.085), v(s * 0.045, 1.655, 0.11), v(s * 0.04, 1.69, 0.12)], 0.011, 0.002), &bone, Transform::default());
                }
            }
            // Brow ridges and eye colour are made on the body mesh itself (clothes.rs / rig.rs).
            Extra::BrowPlate => {}
            Extra::CompoundEyes => {
                let eye = materials.add(StandardMaterial { base_color: Color::srgb(0.08, 0.02, 0.12), perceptual_roughness: 0.05, metallic: 0.6, emissive: LinearRgba::rgb(0.2, 0.05, 0.3), ..default() });
                for s in [-1.0f32, 1.0] {
                    commands.spawn((Mesh3d(meshes.add(Sphere::new(1.0).mesh().ico(2).unwrap())), MeshMaterial3d(eye.clone()), Transform::from_xyz(s * 0.042, 1.71, 0.072).with_scale(v(0.032, 0.04, 0.028)), ChildOf(parent)));
                }
            }
            Extra::Mandibles => {
                for s in [-1.0f32, 1.0] {
                    put(commands, meshes, parent, curve(&[v(s * 0.035, 1.63, 0.07), v(s * 0.045, 1.6, 0.11), v(s * 0.012, 1.585, 0.13)], 0.009, 0.003), &dark, Transform::default());
                }
            }
            Extra::Antennae => {
                for s in [-1.0f32, 1.0] {
                    put(commands, meshes, parent, curve(&[v(s * 0.025, 1.8, 0.06), v(s * 0.07, 1.93, 0.08), v(s * 0.13, 2.0, 0.02)], 0.005, 0.002), &skin, Transform::default());
                }
            }
            Extra::Frill(c) => {
                let frill = materials.add(StandardMaterial { base_color: c, perceptual_roughness: 0.6, double_sided: true, cull_mode: None, ..default() });
                commands.spawn((
                    Mesh3d(meshes.add(Cylinder::new(0.17, 0.006))),
                    MeshMaterial3d(frill),
                    Transform::from_xyz(0.0, 1.72, -0.06).with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2 - 0.25)),
                    NotShadowCaster,
                    ChildOf(parent),
                ));
            }
            Extra::ThirdEye(c) => {
                let g = glow(materials, c);
                put(commands, meshes, parent, Sphere::new(0.012).into(), &g, Transform::from_xyz(0.0, 1.765, 0.092));
            }
            Extra::GlowEyes(_) => {}
        }
    }
}

/// A tail from the base of the spine, in the model's T-pose space (the caller
/// parents it to the pelvis).
pub fn spawn_tail(commands: &mut Commands, meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>, parent: Entity, m: &Morph) {
    let Some(c) = m.tail else { return };
    let v = Vec3::new;
    let path = spline(&[v(0.0, 0.95, -0.12), v(0.0, 0.78, -0.42), v(0.0, 0.45, -0.75), v(0.0, 0.2, -1.1), v(0.0, 0.12, -1.35)], 5);
    let n = path.len();
    let mat = materials.add(StandardMaterial { base_color: c, perceptual_roughness: 0.9 - m.gloss * 0.6, metallic: m.gloss * 0.2, ..default() });
    commands.spawn((
        Mesh3d(meshes.add(tube(&path, &profile(&[Vec2::splat(0.1), Vec2::splat(0.08), Vec2::splat(0.055), Vec2::splat(0.03), Vec2::splat(0.006)], n), 10))),
        MeshMaterial3d(mat),
        Transform::default(),
        ChildOf(parent),
    ));
}
