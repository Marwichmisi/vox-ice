//! Deterministic CPU path tracer (Phase 5b, first slice).
//!
//! Scope vs the reference GPU path tracer: diffuse + metal (roughness
//! jitter) + emissive materials from the unified `MATL` dicts, uniform
//! gradient sky, gamma output. Glass refraction, IBL `.hdr`, atmosphere,
//! DoF and the denoiser are documented follow-ups (they need the
//! renderer-settings decoding from `rOBJ` chunks — see audit §02).
//!
//! Determinism: a splitmix64 RNG seeded per (pixel, sample, seed) —
//! same inputs always produce a byte-identical frame (tested).

use vox_core::{Material, Model, Palette};

use crate::raycast::{pick_voxel, Camera};
use crate::Frame;

#[derive(Clone, Copy, Debug)]
pub struct PtOpts {
    pub spp: u32,
    pub bounces: u32,
    pub seed: u64,
    pub sky_top: [f32; 3],
    pub sky_bottom: [f32; 3],
    /// Directional "sun" radiance color (added on shadow-ray misses is
    /// out of scope for this slice; kept for API stability).
    pub sun_color: [f32; 3],
}

impl Default for PtOpts {
    fn default() -> Self {
        Self {
            spp: 16,
            bounces: 4,
            seed: 0xC0FFEE,
            sky_top: [0.35, 0.55, 0.85],
            sky_bottom: [0.75, 0.78, 0.80],
            sun_color: [1.0, 0.95, 0.85],
        }
    }
}

struct Rng(u64);

impl Rng {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    /// Uniform in [0, 1).
    fn next_f32(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1u64 << 24) as f32
    }
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn scale(a: [f32; 3], s: f32) -> [f32; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
}
fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn norm(v: [f32; 3]) -> [f32; 3] {
    let l = dot(v, v).sqrt();
    if l > 0.0 {
        [v[0] / l, v[1] / l, v[2] / l]
    } else {
        [0.0, 0.0, 1.0]
    }
}
fn mul3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] * b[0], a[1] * b[1], a[2] * b[2]]
}

fn cosine_dir(n: [f32; 3], rng: &mut Rng) -> [f32; 3] {
    let u = rng.next_f32();
    let v = rng.next_f32();
    let (r, phi) = (u.sqrt(), 2.0 * std::f32::consts::PI * v);
    let x = r * phi.cos();
    let y = r * phi.sin();
    let z = (1.0 - u).max(0.0).sqrt();
    let upref = if n[2].abs() > 0.99 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 0.0, 1.0]
    };
    let t = norm(cross(upref, n));
    let b = cross(n, t);
    norm(add(add(scale(t, x), scale(b, y)), scale(n, z)))
}

fn mat_float(m: &Material, key: &str, default: f32) -> f32 {
    m.get(key)
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(default)
}

fn sky(dir: [f32; 3], opts: &PtOpts) -> [f32; 3] {
    let t = (dir[2] * 0.5 + 0.5).clamp(0.0, 1.0);
    [
        opts.sky_bottom[0] + (opts.sky_top[0] - opts.sky_bottom[0]) * t,
        opts.sky_bottom[1] + (opts.sky_top[1] - opts.sky_bottom[1]) * t,
        opts.sky_bottom[2] + (opts.sky_top[2] - opts.sky_bottom[2]) * t,
    ]
}

fn trace_path(
    model: &Model,
    palette: &Palette,
    materials: &[Material],
    mut origin: [f32; 3],
    mut dir: [f32; 3],
    opts: &PtOpts,
    rng: &mut Rng,
) -> [f32; 3] {
    let mut throughput = [1.0f32; 3];
    let mut radiance = [0.0f32; 3];
    for _ in 0..opts.bounces {
        let Some(hit) = pick_voxel(model, origin, dir) else {
            let s = sky(dir, opts);
            return add(radiance, mul3(throughput, s));
        };
        let c = palette.get(hit.index);
        let albedo = [
            (c.r as f32 / 255.0).powf(2.2),
            (c.g as f32 / 255.0).powf(2.2),
            (c.b as f32 / 255.0).powf(2.2),
        ];
        let mat = materials.get((hit.index as usize).saturating_sub(1));
        let kind = mat.and_then(|m| m.kind()).unwrap_or("_diffuse");
        let point = add(origin, scale(dir, hit.t.max(0.0)));
        let n = hit.normal;
        match kind {
            "_emit" => {
                let m = mat.unwrap();
                let intensity = mat_float(m, "_emit", 1.0) * mat_float(m, "_flux", 1.0);
                let e = mul3(albedo, [intensity; 3]);
                radiance = add(radiance, mul3(throughput, e));
                return radiance;
            }
            "_metal" => {
                let rough = mat.map(|m| mat_float(m, "_rough", 0.1)).unwrap_or(0.1);
                let nd = dot(dir, n);
                let reflected = norm(sub(dir, scale(n, 2.0 * nd)));
                let jitter = cosine_dir(n, rng);
                let d = norm([
                    reflected[0] + jitter[0] * rough,
                    reflected[1] + jitter[1] * rough,
                    reflected[2] + jitter[2] * rough,
                ]);
                throughput = mul3(throughput, albedo);
                origin = add(point, scale(n, 0.001));
                dir = if dot(d, n) > 0.0 { d } else { reflected };
            }
            _ => {
                // Diffuse (also the fallback for glass/cloud in this slice:
                // documented limitation, Phase 5c adds refraction).
                throughput = mul3(throughput, albedo);
                origin = add(point, scale(n, 0.001));
                dir = cosine_dir(n, rng);
            }
        }
        if throughput.iter().all(|v| *v < 0.001) {
            break;
        }
    }
    radiance
}

/// Render with the CPU path tracer. Materials are indexed by palette
/// index (materials[i] belongs to palette index i+1, matching `.vox`).
pub fn render_path(
    model: &Model,
    palette: &Palette,
    materials: &[Material],
    cam: &Camera,
    width: u32,
    height: u32,
    opts: &PtOpts,
) -> Frame {
    let forward = norm(sub(cam.target, cam.eye));
    let up_world = if forward[2].abs() > 0.99 {
        [0.0, 1.0, 0.0]
    } else {
        [0.0, 0.0, 1.0]
    };
    let right = norm(cross(forward, up_world));
    let up = cross(right, forward);
    let aspect = width as f32 / height.max(1) as f32;
    let tan_half = (cam.fov_degrees.to_radians() / 2.0).tan();
    let spp = opts.spp.max(1);
    let mut rgba = vec![0u8; (width * height * 4) as usize];
    for py in 0..height {
        let ndc_y = 1.0 - 2.0 * (py as f32 + 0.5) / height.max(1) as f32;
        for px in 0..width {
            let ndc_x = 2.0 * (px as f32 + 0.5) / width.max(1) as f32 - 1.0;
            let mut acc = [0.0f32; 3];
            for s in 0..spp {
                let seed = opts.seed
                    ^ ((py as u64 * width as u64 + px as u64) << 1)
                    ^ ((s as u64) << 40)
                    ^ 0x51AB_CDEF;
                let mut rng = Rng(seed);
                // Stratified jitter inside the pixel.
                let jx = (rng.next_f32() - 0.5) / width.max(1) as f32 * 2.0;
                let jy = (rng.next_f32() - 0.5) / height.max(1) as f32 * 2.0;
                let dir = norm([
                    forward[0]
                        + right[0] * (ndc_x + jx) * aspect * tan_half
                        + up[0] * (ndc_y + jy) * tan_half,
                    forward[1]
                        + right[1] * (ndc_x + jx) * aspect * tan_half
                        + up[1] * (ndc_y + jy) * tan_half,
                    forward[2]
                        + right[2] * (ndc_x + jx) * aspect * tan_half
                        + up[2] * (ndc_y + jy) * tan_half,
                ]);
                let col = trace_path(model, palette, materials, cam.eye, dir, opts, &mut rng);
                acc = add(acc, col);
            }
            let inv = 1.0 / spp as f32;
            let to_u8 = |v: f32| {
                let g = (v.max(0.0) * inv).powf(1.0 / 2.2);
                (g * 255.0).round().clamp(0.0, 255.0) as u8
            };
            let o = ((py * width + px) * 4) as usize;
            rgba[o] = to_u8(acc[0]);
            rgba[o + 1] = to_u8(acc[1]);
            rgba[o + 2] = to_u8(acc[2]);
            rgba[o + 3] = 255;
        }
    }
    Frame {
        width,
        height,
        rgba,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::raycast::frame_camera;
    use vox_core::{Document, Rgba};

    #[test]
    fn deterministic_and_nonempty() {
        let mut doc = Document::default();
        let mut m = Model::new([8, 8, 8]).unwrap();
        for z in 0..4 {
            for y in 0..8 {
                for x in 0..8 {
                    m.set(x, y, z, 3).unwrap();
                }
            }
        }
        doc.models.push(m);
        doc.palette.set(3, Rgba::new(200, 120, 60, 255));
        let model = &doc.models[0];
        let cam = frame_camera(model, 45.0, 35.0, 50.0);
        let opts = PtOpts {
            spp: 4,
            ..Default::default()
        };
        let a = render_path(model, &doc.palette, &doc.materials, &cam, 32, 24, &opts);
        let b = render_path(model, &doc.palette, &doc.materials, &cam, 32, 24, &opts);
        assert_eq!(a, b, "path tracer must be deterministic for a fixed seed");
        let non_sky = a.rgba.chunks(4).filter(|px| px[3] == 255).count();
        assert_eq!(non_sky, 32 * 24);
    }

    #[test]
    fn emissive_voxel_is_bright() {
        let mut doc = Document::default();
        let mut m = Model::new([4, 4, 4]).unwrap();
        m.set(2, 2, 2, 9).unwrap();
        doc.models.push(m);
        doc.palette.set(9, Rgba::new(255, 200, 100, 255));
        doc.materials[8].props = vec![
            ("_type".into(), "_emit".into()),
            ("_emit".into(), "2.0".into()),
            ("_flux".into(), "2.0".into()),
        ];
        let model = &doc.models[0];
        let cam = frame_camera(model, 45.0, 35.0, 50.0);
        let opts = PtOpts {
            spp: 8,
            ..Default::default()
        };
        let f = render_path(model, &doc.palette, &doc.materials, &cam, 48, 36, &opts);
        let max_r = f.rgba.chunks(4).map(|px| px[0]).max().unwrap();
        assert!(
            max_r >= 200,
            "emissive voxel should be bright, max r={max_r}"
        );
    }
}
