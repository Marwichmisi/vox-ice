//! Path tracing core: medium-aware traversal (glass), sky/fog.

use super::PtOpts;
use crate::raycast::{pick_voxel, pick_voxel_excluding};
use vox_core::{Material, Model, Palette};

pub(super) struct Rng(pub(super) u64);

impl Rng {
    pub(super) fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    pub(super) fn next_f32(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1u64 << 24) as f32
    }
}

pub(super) fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub(super) fn add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub(super) fn scale(a: [f32; 3], s: f32) -> [f32; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
}
pub(super) fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub(super) fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
pub(super) fn norm(v: [f32; 3]) -> [f32; 3] {
    let l = dot(v, v).sqrt();
    if l > 0.0 {
        [v[0] / l, v[1] / l, v[2] / l]
    } else {
        [0.0, 0.0, 1.0]
    }
}
pub(super) fn mul3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] * b[0], a[1] * b[1], a[2] * b[2]]
}
fn reflect(d: [f32; 3], n: [f32; 3]) -> [f32; 3] {
    sub(d, scale(n, 2.0 * dot(d, n)))
}
/// GLSL refract(I, N, eta); None on total internal reflection.
fn refract(d: [f32; 3], n: [f32; 3], eta: f32) -> Option<[f32; 3]> {
    let cosi = dot(scale(d, -1.0), n).clamp(-1.0, 1.0);
    let k = 1.0 - eta * eta * (1.0 - cosi * cosi);
    if k < 0.0 {
        None
    } else {
        Some(norm(add(scale(d, eta), scale(n, eta * cosi - k.sqrt()))))
    }
}
fn fresnel(cosi: f32, ior: f32) -> f32 {
    let f0 = ((1.0 - ior) / (1.0 + ior)).powi(2);
    let m = 1.0 - cosi.clamp(0.0, 1.0);
    f0 + (1.0 - f0) * m.powi(5)
}

/// Importance-sample a GGX half-vector (Walter et al.) for roughness
/// `rough` in (0,1], reflect `dir` about it. None if the reflected ray
/// goes below the surface (caller falls back to jittered reflection).
fn ggx_reflect(dir: [f32; 3], n: [f32; 3], rough: f32, rng: &mut Rng) -> Option<[f32; 3]> {
    let alpha = rough.clamp(0.02, 1.0).powi(2);
    let xi = rng.next_f32();
    let phi = 2.0 * std::f32::consts::PI * rng.next_f32();
    let cos_t = ((1.0 - xi) / (1.0 + (alpha * alpha - 1.0) * xi))
        .max(0.0)
        .sqrt();
    let sin_t = (1.0 - cos_t * cos_t).max(0.0).sqrt();
    let upref = if n[2].abs() > 0.99 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 0.0, 1.0]
    };
    let t = norm(cross(upref, n));
    let b = cross(n, t);
    let h = norm(add(
        add(scale(t, sin_t * phi.cos()), scale(b, sin_t * phi.sin())),
        scale(n, cos_t),
    ));
    let out = reflect(dir, h);
    if dot(out, n) > 0.0 {
        Some(norm(out))
    } else {
        None
    }
}

/// Henyey-Greenstein phase sampling around `dir` (media `_g` prop).
fn hg_dir(dir: [f32; 3], g: f32, rng: &mut Rng) -> [f32; 3] {
    let xi = rng.next_f32();
    let cos_t = if g.abs() < 1e-3 {
        2.0 * xi - 1.0
    } else {
        let x = (1.0 - g * g) / (1.0 - g + 2.0 * g * xi);
        ((1.0 + g * g - x * x) / (2.0 * g)).clamp(-1.0, 1.0)
    };
    let sin_t = (1.0 - cos_t * cos_t).max(0.0).sqrt();
    let phi = 2.0 * std::f32::consts::PI * rng.next_f32();
    let upref = if dir[2].abs() > 0.99 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 0.0, 1.0]
    };
    let t = norm(cross(upref, dir));
    let b = cross(dir, t);
    norm(add(
        add(scale(t, sin_t * phi.cos()), scale(b, sin_t * phi.sin())),
        scale(dir, cos_t),
    ))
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
    let mut base = if let Some(ibl) = &opts.ibl {
        ibl.sample(dir)
    } else {
        let t = (dir[2] * 0.5 + 0.5).clamp(0.0, 1.0);
        [
            opts.sky_bottom[0] + (opts.sky_top[0] - opts.sky_bottom[0]) * t,
            opts.sky_bottom[1] + (opts.sky_top[1] - opts.sky_bottom[1]) * t,
            opts.sky_bottom[2] + (opts.sky_top[2] - opts.sky_bottom[2]) * t,
        ]
    };
    // Horizon band blend around dir.z == horizon.
    let hb = (1.0 - (dir[2] - opts.horizon).abs() * 8.0).clamp(0.0, 1.0);
    if hb > 0.0 {
        base = [
            base[0] + (opts.horizon_color[0] - base[0]) * hb,
            base[1] + (opts.horizon_color[1] - base[1]) * hb,
            base[2] + (opts.horizon_color[2] - base[2]) * hb,
        ];
    }
    if opts.sun_enabled {
        let d = dot(dir, norm(opts.sun_dir));
        if d > 0.9993 {
            return add(base, scale(opts.sun_color, 6.0));
        }
    }
    base
}

fn apply_fog(col: [f32; 3], dist: f32, opts: &PtOpts) -> [f32; 3] {
    if opts.fog_density <= 0.0 {
        return col;
    }
    let f = 1.0 - (-opts.fog_density * dist.max(0.0)).exp();
    [
        col[0] + (opts.fog_color[0] - col[0]) * f,
        col[1] + (opts.fog_color[1] - col[1]) * f,
        col[2] + (opts.fog_color[2] - col[2]) * f,
    ]
}

/// Glass medium state: (palette index, ior, tint, current cell).
type Medium = (usize, f32, [f32; 3], [i32; 3]);

pub(super) fn trace_path(
    model: &Model,
    palette: &Palette,
    materials: &[Material],
    mut origin: [f32; 3],
    mut dir: [f32; 3],
    opts: &PtOpts,
    rng: &mut Rng,
) -> ([f32; 3], bool) {
    let mut hit_any = false;
    let mut throughput = [1.0f32; 3];
    let mut radiance = [0.0f32; 3];
    let mut first_hit = true;
    let mut medium: Option<Medium> = None;
    // Scatter medium state: (albedo tint, sigma, g, current cell).
    let mut scatter: Option<([f32; 3], f32, f32, [i32; 3])> = None;
    let mut dist_in_glass = 0.0f32;
    let mut total_dist = 0.0f32;
    for _ in 0..opts.bounces {
        let hit_opt = match (&medium, &scatter) {
            (Some((_, _, _, cell)), _) => pick_voxel_excluding(model, origin, dir, *cell),
            (_, Some((_, _, _, cell))) => pick_voxel_excluding(model, origin, dir, *cell),
            _ => pick_voxel(model, origin, dir),
        };
        let Some(mut hit) = hit_opt else {
            if let Some((_, _, tint, _)) = medium {
                let att = [
                    tint[0].powf(dist_in_glass),
                    tint[1].powf(dist_in_glass),
                    tint[2].powf(dist_in_glass),
                ];
                throughput = mul3(throughput, att);
            }
            let sky_col = if opts.ground && dir[2] < -0.001 {
                let tg = -origin[2] / dir[2];
                if tg > 0.0 {
                    let px = origin[0] + dir[0] * tg;
                    let py = origin[1] + dir[1] * tg;
                    let on_grid = px.fract().abs() < 0.04
                        || px.fract() > 0.96
                        || py.fract().abs() < 0.04
                        || py.fract() > 0.96;
                    let f = if on_grid { 0.6 } else { 1.0 };
                    [0.42 * f, 0.40 * f, 0.35 * f]
                } else {
                    sky(dir, opts)
                }
            } else {
                sky(dir, opts)
            };
            return (
                apply_fog(add(radiance, mul3(throughput, sky_col)), total_dist, opts),
                hit_any,
            );
        };
        // Scatter medium: sample an exponential free flight inside the
        // medium; a scatter event before the boundary resamples the
        // direction (Henyey-Greenstein), otherwise we exit the medium.
        if let Some((salbedo, sigma, g, _)) = scatter {
            let s = (-(1.0 - rng.next_f32()).ln()) / sigma.max(1e-4);
            if s < hit.t {
                total_dist += s;
                let sp = add(origin, scale(dir, s));
                throughput = mul3(throughput, salbedo);
                if throughput.iter().all(|v| *v < 0.001) {
                    break;
                }
                dir = hg_dir(dir, g, rng);
                origin = add(sp, scale(dir, 0.001));
                continue;
            }
            scatter = None;
        }
        total_dist += hit.t.max(0.0);
        let point = add(origin, scale(dir, hit.t.max(0.0)));
        // Exiting a glass medium at this boundary: refract out (or TIR).
        if let Some((_, gior, gtint, _)) = medium {
            dist_in_glass += hit.t.max(0.0);
            match refract(dir, hit.normal, gior) {
                Some(out_dir) => {
                    let att = [
                        gtint[0].powf(dist_in_glass),
                        gtint[1].powf(dist_in_glass),
                        gtint[2].powf(dist_in_glass),
                    ];
                    throughput = mul3(throughput, att);
                    dist_in_glass = 0.0;
                    medium = None;
                    dir = out_dir;
                    // fall through: hit is now an outside surface
                    // (each surface branch re-origins the ray)
                }
                None => {
                    dir = reflect(dir, hit.normal);
                    origin = add(point, scale(dir, 0.001));
                    continue;
                }
            }
        }
        let c = palette.get(hit.index);
        let albedo = [
            (c.r as f32 / 255.0).powf(2.2),
            (c.g as f32 / 255.0).powf(2.2),
            (c.b as f32 / 255.0).powf(2.2),
        ];
        let mat = materials.get((hit.index as usize).saturating_sub(1));
        hit_any = true;
        let kind = mat.and_then(|m| m.kind()).unwrap_or("_diffuse");
        let n = hit.normal;
        match kind {
            "_emit" => {
                let m = mat.unwrap();
                let intensity = mat_float(m, "_emit", 1.0) * mat_float(m, "_flux", 1.0);
                radiance = add(radiance, mul3(throughput, mul3(albedo, [intensity; 3])));
                hit_any = true;
                return (apply_fog(radiance, total_dist, opts), hit_any);
            }
            "_media" | "_scatter" => {
                // Volumetric scattering medium (cloud/smoke): enter it;
                // free-flight sampling happens at the top of the loop.
                let m = mat.unwrap();
                let sigma = mat_float(m, "_sigma", mat_float(m, "_density", 1.0)).max(0.01);
                let g = mat_float(m, "_g", 0.41).clamp(-0.9, 0.9);
                scatter = Some((albedo, sigma, g, hit.cell));
                origin = add(point, scale(dir, 0.001));
                let _ = &mut hit;
            }
            "_glass" => {
                let m = mat.unwrap();
                let ior = {
                    let ri = mat_float(m, "_ri", 0.0);
                    if ri > 1.0 {
                        ri
                    } else {
                        mat_float(m, "_ior", 1.5)
                    }
                };
                let cosi = dot(scale(dir, -1.0), n).clamp(0.0, 1.0);
                let f = fresnel(cosi, ior);
                if rng.next_f32() < f {
                    dir = reflect(dir, n);
                    origin = add(point, scale(n, 0.001));
                } else if let Some(rd) = refract(dir, n, 1.0 / ior) {
                    let tint = [
                        0.65 + 0.35 * albedo[0],
                        0.65 + 0.35 * albedo[1],
                        0.65 + 0.35 * albedo[2],
                    ];
                    medium = Some((hit.index as usize, ior, tint, hit.cell));
                    dist_in_glass = 0.0;
                    dir = rd;
                    origin = add(point, scale(rd, 0.001));
                } else {
                    dir = reflect(dir, n);
                    origin = add(point, scale(n, 0.001));
                }
                let _ = &mut hit;
            }
            "_metal" => {
                let rough = mat.map(|m| mat_float(m, "_rough", 0.1)).unwrap_or(0.1);
                let reflected = reflect(dir, n);
                // GGX importance sampling (MIS-style gloss): the sun is
                // a delta light evaluated on the first diffuse hit, so
                // the GGX-sampled indirect lobe is the complementary
                // estimator for the specular bounce.
                let d = match ggx_reflect(dir, n, rough, rng) {
                    Some(v) => v,
                    None => {
                        let jitter = cosine_dir(n, rng);
                        let j = norm([
                            reflected[0] + jitter[0] * rough,
                            reflected[1] + jitter[1] * rough,
                            reflected[2] + jitter[2] * rough,
                        ]);
                        if dot(j, n) > 0.0 {
                            j
                        } else {
                            reflected
                        }
                    }
                };
                throughput = mul3(throughput, albedo);
                origin = add(point, scale(n, 0.001));
                dir = d;
            }
            _ => {
                // Direct sun lighting with shadow ray (first hit only).
                if first_hit && opts.sun_enabled {
                    let sun_dir = norm(opts.sun_dir);
                    let ndl = dot(n, sun_dir);
                    if ndl > 0.0 {
                        let s_origin = add(point, scale(n, 0.001));
                        if pick_voxel(model, s_origin, sun_dir).is_none() {
                            let direct = mul3(albedo, scale(opts.sun_color, ndl * 1.5));
                            radiance = add(radiance, mul3(throughput, direct));
                        }
                    }
                }
                throughput = mul3(throughput, albedo);
                origin = add(point, scale(n, 0.001));
                dir = cosine_dir(n, rng);
            }
        }
        first_hit = false;
        if throughput.iter().all(|v| *v < 0.001) {
            break;
        }
    }
    (apply_fog(radiance, total_dist, opts), hit_any)
}
