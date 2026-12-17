//! Path tracing core: medium-aware traversal (glass), sky/fog.

use super::PtOpts;
use crate::raycast::{pick_voxel, pick_voxel_excluding, pick_voxel_sparse, SparseGrid};
use vox_core::{Material, Model, Palette};

mod environment;
mod pdf;

use environment::{apply_fog, sky};
use pdf::{cosine_dir, ggx_pdf, ggx_reflect, hg_dir, hg_pdf};
pub(super) use pdf::{power_heuristic, shadow_transmittance, sun_disc_pdf};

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
/// Exact unpolarized Fresnel reflectance for incidence cosine
/// `cosi` entering a medium of relative IOR `ior` (eta = 1/ior):
/// Snell-derived rs/rp average, with total internal reflection
/// returning exactly 1. Replaces the former Schlick approximation
/// so the glass Bernoulli branch probabilities (and their MIS
/// pairing pdfs `f` / `1-f` on the next vertex) are exact.
pub(super) fn fresnel(cosi: f32, ior: f32) -> f32 {
    let cosi = cosi.clamp(0.0, 1.0);
    let eta = 1.0 / ior.max(1.0);
    let sin2_t = eta * eta * (1.0 - cosi * cosi);
    if sin2_t >= 1.0 {
        return 1.0; // total internal reflection
    }
    let cost = (1.0 - sin2_t).sqrt();
    let rs = ((eta * cosi - cost) / (eta * cosi + cost)).powi(2);
    let rp = ((eta * cost - cosi) / (eta * cost + cosi)).powi(2);
    ((rs + rp) * 0.5).clamp(0.0, 1.0)
}

fn mat_float(m: &Material, key: &str, default: f32) -> f32 {
    m.get(key)
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(default)
}

/// Glass medium state: (palette index, ior, tint, current cell).
type Medium = (usize, f32, [f32; 3], [i32; 3]);

/// Shared scene/options bundle for [`trace_path`] (keeps the
/// signature small; `sparse` is the optional acceleration grid).
pub(super) struct TraceScene<'a> {
    pub(super) model: &'a Model,
    pub(super) palette: &'a Palette,
    pub(super) materials: &'a [Material],
    pub(super) opts: &'a PtOpts,
    pub(super) sparse: Option<&'a SparseGrid>,
}

pub(super) fn trace_path(
    scene: &TraceScene<'_>,
    mut origin: [f32; 3],
    mut dir: [f32; 3],
    rng: &mut Rng,
) -> ([f32; 3], bool) {
    let TraceScene {
        model,
        palette,
        materials,
        opts,
        sparse,
    } = *scene;
    let mut hit_any = false;
    let mut throughput = [1.0f32; 3];
    let mut radiance = [0.0f32; 3];
    // Per-lobe bounce budgets + pdf of the direction that led here
    // (for MIS weighting of the sun disc on the next miss).
    let mut diff_left = opts.diffuse_bounces;
    let mut spec_left = opts.specular_bounces;
    let mut scat_left = opts.scatter_bounces;
    let mut last_pdf = 0.0f32;
    let mut medium: Option<Medium> = None;
    // Scatter medium state: (albedo tint, sigma, g, current cell).
    let mut scatter: Option<([f32; 3], f32, f32, [i32; 3])> = None;
    let mut dist_in_glass = 0.0f32;
    let mut total_dist = 0.0f32;
    for _ in 0..opts.bounces {
        let exclude = match (&medium, &scatter) {
            (Some((_, _, _, cell)), _) => Some(*cell),
            (_, Some((_, _, _, cell))) => Some(*cell),
            _ => None,
        };
        let hit_opt = match sparse {
            Some(g) => pick_voxel_sparse(model, origin, dir, exclude, g),
            None => match exclude {
                Some(c) => pick_voxel_excluding(model, origin, dir, c),
                None => pick_voxel(model, origin, dir),
            },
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
            // MIS: weight the sun disc by this technique's share
            // against direct sun sampling (primary rays: weight 1).
            let sun_w = if opts.sun_enabled && last_pdf > 0.0 {
                power_heuristic(last_pdf, sun_disc_pdf(opts))
            } else {
                1.0
            };
            let sky_col = if opts.ground && dir[2] < -0.001 {
                let tg = -origin[2] / dir[2];
                if tg > 0.0 {
                    let px = origin[0] + dir[0] * tg;
                    let py = origin[1] + dir[1] * tg;
                    let on_grid = opts.ground_grid
                        && (px.fract().abs() < 0.04
                            || px.fract() > 0.96
                            || py.fract().abs() < 0.04
                            || py.fract() > 0.96);
                    let f = if on_grid { 0.6 } else { 1.0 };
                    [0.42 * f, 0.40 * f, 0.35 * f]
                } else {
                    sky(dir, opts, sun_w)
                }
            } else {
                sky(dir, opts, sun_w)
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
                if scat_left == 0 {
                    break;
                }
                scat_left -= 1;
                total_dist += s;
                let sp = add(origin, scale(dir, s));
                throughput = mul3(throughput, salbedo);
                if throughput.iter().all(|v| *v < 0.001) {
                    break;
                }
                let nd = hg_dir(dir, g, rng);
                last_pdf = hg_pdf(dir, nd, g);
                dir = nd;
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
                    last_pdf = 1.0;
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
            "_metal" | "_glass" | "_plastic" => {
                if spec_left == 0 {
                    break;
                }
                spec_left -= 1;
            }
            "_media" | "_scatter" => {
                if scat_left == 0 {
                    break;
                }
            }
            _ => {
                if diff_left == 0 {
                    break;
                }
                diff_left -= 1;
            }
        }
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
                last_pdf = 1.0;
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
                // Exact Fresnel (TIR included). The reflect/refract
                // choice is Bernoulli(f): the emitted directions are
                // delta lobes, so their MIS pairing pdfs on the next
                // vertex are exactly the discrete choice
                // probabilities f and 1-f (TIR forces f = 1).
                let f = fresnel(cosi, ior);
                if rng.next_f32() < f {
                    dir = reflect(dir, n);
                    last_pdf = f.max(0.001);
                    origin = add(point, scale(n, 0.001));
                } else if let Some(rd) = refract(dir, n, 1.0 / ior) {
                    let tint = [
                        0.65 + 0.35 * albedo[0],
                        0.65 + 0.35 * albedo[1],
                        0.65 + 0.35 * albedo[2],
                    ];
                    medium = Some((hit.index as usize, ior, tint, hit.cell));
                    dist_in_glass = 0.0;
                    last_pdf = (1.0 - f).max(0.001);
                    dir = rd;
                    origin = add(point, scale(rd, 0.001));
                } else {
                    dir = reflect(dir, n);
                    last_pdf = 1.0;
                    origin = add(point, scale(n, 0.001));
                }
                let _ = &mut hit;
            }
            "_metal" | "_plastic" => {
                // _plastic: glossy coated diffuse (REA unified
                // materials) — GGX lobe with a rougher default and
                // a slight diffuse tint retention.
                let rough_default = if kind == "_plastic" { 0.35 } else { 0.1 };
                let rough = mat
                    .map(|m| mat_float(m, "_rough", rough_default))
                    .unwrap_or(rough_default);
                let reflected = reflect(dir, n);
                // GGX importance sampling: direct sun is evaluated
                // (MIS-weighted) at every diffuse vertex, including
                // vertices reached through this specular bounce, and
                // the sun disc seen on the ensuing miss is weighted
                // against `last_pdf` below — the two estimators are
                // the complementary MIS pair for the specular lobe.
                let incoming = dir;
                let (d, used_ggx) = match ggx_reflect(dir, n, rough, rng) {
                    Some(v) => (v, true),
                    None => {
                        let jitter = cosine_dir(n, rng);
                        let j = norm([
                            reflected[0] + jitter[0] * rough,
                            reflected[1] + jitter[1] * rough,
                            reflected[2] + jitter[2] * rough,
                        ]);
                        (if dot(j, n) > 0.0 { j } else { reflected }, false)
                    }
                };
                last_pdf = if used_ggx {
                    ggx_pdf(incoming, d, n, rough)
                } else {
                    (dot(d, n) / std::f32::consts::PI).max(0.0)
                };
                let tint = if kind == "_plastic" {
                    mul3(albedo, [0.9, 0.9, 0.9])
                } else {
                    albedo
                };
                throughput = mul3(throughput, tint);
                origin = add(point, scale(n, 0.001));
                dir = d;
            }
            _ => {
                // Direct sun lighting with shadow ray at EVERY
                // diffuse vertex (incl. after specular/scatter
                // bounces), MIS-weighted against the cosine BSDF
                // continuation pdf — paired with the sun-disc MIS
                // weight applied on a miss via `last_pdf`.
                if opts.sun_enabled {
                    let sun_dir = norm(opts.sun_dir);
                    let ndl = dot(n, sun_dir);
                    if ndl > 0.0 {
                        let s_origin = add(point, scale(n, 0.001));
                        let pdf_bsdf = ndl / std::f32::consts::PI;
                        let w_light = power_heuristic(sun_disc_pdf(opts), pdf_bsdf);
                        let direct = mul3(albedo, scale(opts.sun_color, ndl * 1.5 * w_light));
                        if opts.translucent_shadow {
                            let tr = shadow_transmittance(
                                model, palette, materials, s_origin, sun_dir, opts,
                            );
                            radiance = add(radiance, mul3(throughput, mul3(direct, tr)));
                        } else if pick_voxel(model, s_origin, sun_dir).is_none() {
                            radiance = add(radiance, mul3(throughput, direct));
                        }
                    }
                }
                if opts.ambient > 0.0 {
                    let amb = mul3(albedo, scale(opts.sky_bottom, opts.ambient * 0.3));
                    radiance = add(radiance, mul3(throughput, amb));
                }
                throughput = mul3(throughput, albedo);
                origin = add(point, scale(n, 0.001));
                dir = cosine_dir(n, rng);
                last_pdf = (dot(dir, n) / std::f32::consts::PI).max(0.0);
            }
        }
        if throughput.iter().all(|v| *v < 0.001) {
            break;
        }
    }
    (apply_fog(radiance, total_dist, opts), hit_any)
}
