//! Mesh helpers: boxes with world-scaled UVs (so panel textures tile at a
//! constant size regardless of box dimensions) and lumpy flat-shaded rocks.

use bevy::{mesh::VertexAttributeValues, prelude::*};

use crate::textures::fbm3;

/// A box whose UVs are planar-projected from `origin + local position`, scaled
/// by `tile` metres per texture repeat. Neighbouring boxes built with their
/// true ship-space origin line up seamlessly.
pub fn tiled_box(size: Vec3, origin: Vec3, tile: f32) -> Mesh {
    let mut mesh = Mesh::from(Cuboid::from_size(size));
    reproject_uvs(&mut mesh, origin, tile);
    mesh
}

pub fn reproject_uvs(mesh: &mut Mesh, origin: Vec3, tile: f32) {
    let Some(VertexAttributeValues::Float32x3(pos)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        return;
    };
    let Some(VertexAttributeValues::Float32x3(nrm)) = mesh.attribute(Mesh::ATTRIBUTE_NORMAL)
    else {
        return;
    };
    let uvs: Vec<[f32; 2]> = pos
        .iter()
        .zip(nrm.iter())
        .map(|(p, n)| {
            let p = Vec3::from(*p) + origin;
            let n = Vec3::from(*n);
            let a = n.abs();
            let uv = if a.x >= a.y && a.x >= a.z {
                Vec2::new(p.z * n.x.signum(), -p.y)
            } else if a.y >= a.z {
                Vec2::new(p.x, p.z * n.y.signum())
            } else {
                Vec2::new(-p.x * n.z.signum(), -p.y)
            };
            (uv / tile).to_array()
        })
        .collect();
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    let _ = mesh.generate_tangents();
}

/// Low-poly asteroid: a displaced icosphere with flat shading.
pub fn asteroid(seed: u32) -> Mesh {
    rock(seed, 1.0, 3)
}

/// Displaced, flat-shaded rock. `amp` scales how lumpy it is (1 = asteroid).
pub fn rock(seed: u32, amp: f32, detail: u32) -> Mesh {
    let mut mesh = Sphere::new(1.0).mesh().ico(detail).unwrap();
    if let Some(VertexAttributeValues::Float32x3(pos)) =
        mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION)
    {
        for p in pos.iter_mut() {
            let v = Vec3::from(*p);
            let big = fbm3(v * 1.3 + seed as f32 * 0.37, 3, seed);
            let small = fbm3(v * 4.0, 2, seed ^ 5);
            let r = 1.0 + ((0.65 + big * 0.7 + small * 0.12) - 1.0) * amp;
            *p = (v * r).to_array();
        }
    }
    mesh.duplicate_vertices();
    mesh.compute_flat_normals();
    mesh
}

/// A tall, faceted crystal shard for the alien construct.
pub fn shard() -> Mesh {
    let mut mesh = Sphere::new(1.0).mesh().ico(0).unwrap();
    mesh.duplicate_vertices();
    mesh.compute_flat_normals();
    mesh.scaled_by(Vec3::new(0.35, 1.6, 0.35))
}

/// Catmull-Rom spline through control points, `per` samples per segment.
pub fn spline(ctrl: &[Vec3], per: usize) -> Vec<Vec3> {
    let n = ctrl.len();
    let at = |i: isize| ctrl[i.clamp(0, n as isize - 1) as usize];
    let mut out = Vec::new();
    for i in 0..n - 1 {
        let (p0, p1, p2, p3) = (at(i as isize - 1), at(i as isize), at(i as isize + 1), at(i as isize + 2));
        for k in 0..per {
            let t = k as f32 / per as f32;
            let (t2, t3) = (t * t, t * t * t);
            out.push(0.5 * ((2.0 * p1) + (-p0 + p2) * t + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t2 + (-p0 + 3.0 * p1 - 3.0 * p2 + p3) * t3));
        }
    }
    out.push(ctrl[n - 1]);
    out
}

/// Linearly resample a radius profile (given at evenly spaced stations) to `n` points.
pub fn profile(stations: &[Vec2], n: usize) -> Vec<Vec2> {
    (0..n)
        .map(|i| {
            let t = i as f32 / (n - 1).max(1) as f32 * (stations.len() - 1) as f32;
            let a = t.floor() as usize;
            let b = (a + 1).min(stations.len() - 1);
            stations[a].lerp(stations[b], t - a as f32)
        })
        .collect()
}

/// A smooth tube swept along `path` with an elliptical cross-section per
/// point (x = width along the side, y = height). Capped at both ends.
pub fn tube(path: &[Vec3], radii: &[Vec2], segs: u32) -> Mesh {
    use bevy::{asset::RenderAssetUsages, mesh::{Indices, PrimitiveTopology}};
    let n = path.len();
    let mut pos: Vec<[f32; 3]> = Vec::with_capacity(n * segs as usize + 2);
    // Parallel-transported frames; start with "up" as the reference.
    let tangent = |i: usize| (path[(i + 1).min(n - 1)] - path[i.saturating_sub(1)]).normalize_or(Vec3::Z);
    let t0 = tangent(0);
    let mut normal = if t0.y.abs() > 0.9 { Vec3::X } else { Vec3::Y };
    normal = (normal - t0 * normal.dot(t0)).normalize();
    let mut centers = Vec::with_capacity(n);
    for i in 0..n {
        let t = tangent(i);
        normal = (normal - t * normal.dot(t)).normalize_or(normal);
        let side = t.cross(normal).normalize_or(Vec3::X);
        let r = radii[i.min(radii.len() - 1)];
        for s in 0..segs {
            let a = s as f32 / segs as f32 * std::f32::consts::TAU;
            pos.push((path[i] + side * a.cos() * r.x + normal * a.sin() * r.y).to_array());
        }
        centers.push(path[i]);
    }
    let mut idx: Vec<u32> = Vec::new();
    let push = |a: u32, b: u32, c: u32, out: Vec3, pos: &Vec<[f32; 3]>, idx: &mut Vec<u32>| {
        let (pa, pb, pc) = (Vec3::from(pos[a as usize]), Vec3::from(pos[b as usize]), Vec3::from(pos[c as usize]));
        if (pb - pa).cross(pc - pa).dot(out) >= 0.0 {
            idx.extend([a, b, c]);
        } else {
            idx.extend([a, c, b]);
        }
    };
    for i in 0..n as u32 - 1 {
        for s in 0..segs {
            let a = i * segs + s;
            let b = i * segs + (s + 1) % segs;
            let c = (i + 1) * segs + s;
            let d = (i + 1) * segs + (s + 1) % segs;
            let out = Vec3::from(pos[a as usize]) - centers[i as usize];
            push(a, c, b, out, &pos, &mut idx);
            push(b, c, d, out, &pos, &mut idx);
        }
    }
    for (ring, dir) in [(0u32, -tangent(0)), (n as u32 - 1, tangent(n - 1))] {
        let c = pos.len() as u32;
        pos.push(centers[ring as usize].to_array());
        for s in 0..segs {
            push(c, ring * segs + s, ring * segs + (s + 1) % segs, dir, &pos, &mut idx);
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

/// Tube with planar UVs regenerated from world-ish position, so tiled
/// textures (scales, ribs) show on it.
pub fn textured_tube(path: &[Vec3], radii: &[Vec2], segs: u32, tile: f32) -> Mesh {
    let mut m = tube(path, radii, segs);
    reproject_uvs(&mut m, Vec3::ZERO, tile);
    m
}
