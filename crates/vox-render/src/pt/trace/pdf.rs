//! MIS weights, lobe pdfs and translucent shadow transmittance
//! (extracted from trace.rs; behaviour unchanged).

use super::{add, cross, dot, norm, scale, sub, Rng};
use crate::pt::PtOpts;
use crate::raycast::{pick_voxel, pick_voxel_excluding};
use vox_core::{Material, Model, Palette};

fn reflect(d: [f32; 3], n: [f32; 3]) -> [f32; 3] {
    sub(d, scale(n, 2.0 * dot(d, n)))
}

/// Power-heuristic MIS weight (beta = 2) for two sampling
/// techniques with pdfs `a` (this one) and `b` (the other).
pub fn power_heuristic(a: f32, b: f32) -> f32 {
    let a2 = a * a;
    let b2 = b * b;
    if a2 + b2 <= 0.0 {
        return 0.0;
    }
    a2 / (a2 + b2)
}

/// Solid-angle pdf of a uniform direction sample over the sun disc.
pub fn sun_disc_pdf(opts: &PtOpts) -> f32 {
    let cos_t = opts.sun_radius_deg.to_radians().cos();
    let omega = 2.0 * std::f32::consts::PI * (1.0 - cos_t).max(1e-6);
    1.0 / omega
}

/// GGX reflection pdf for outgoing `out` given incident `dir`
/// (Walter et al.: D(h) * dot(h,n) / (4 * dot(out,h))).
pub(super) fn ggx_pdf(dir: [f32; 3], out: [f32; 3], n: [f32; 3], rough: f32) -> f32 {
    let h = norm(add(scale(dir, -1.0), out));
    let alpha = rough.clamp(0.02, 1.0).powi(2);
    let ndh = dot(h, n).max(0.0);
    let denom = ndh * ndh * (alpha * alpha - 1.0) + 1.0;
    let d = alpha * alpha / (std::f32::consts::PI * denom * denom);
    let odh = dot(out, h).max(1e-6);
    d * ndh / (4.0 * odh)
}

/// Henyey-Greenstein phase pdf for scattering `dir` into `out`.
pub(super) fn hg_pdf(dir: [f32; 3], out: [f32; 3], g: f32) -> f32 {
    let cos_t = dot(dir, out).clamp(-1.0, 1.0);
    let denom = (1.0 + g * g - 2.0 * g * cos_t).max(1e-6);
    (1.0 - g * g) / (4.0 * std::f32::consts::PI * denom.powf(1.5))
}

/// Transmittance along a shadow ray: steps through glass voxels
/// attenuating by their Beer tint; any opaque voxel blocks fully.
/// Returns [1,1,1] when the ray is clear (binary-shadow equivalent
/// when no glass is crossed).
pub fn shadow_transmittance(
    model: &Model,
    palette: &Palette,
    materials: &[Material],
    mut origin: [f32; 3],
    dir: [f32; 3],
    opts: &PtOpts,
) -> [f32; 3] {
    let _ = opts;
    let mut trans = [1.0f32; 3];
    let mut exclude: Option<[i32; 3]> = None;
    for _ in 0..32 {
        let hit_opt = match exclude {
            Some(cell) => pick_voxel_excluding(model, origin, dir, cell),
            None => pick_voxel(model, origin, dir),
        };
        let Some(hit) = hit_opt else {
            return trans;
        };
        exclude = Some(hit.cell);
        let mat = materials.get((hit.index as usize).saturating_sub(1));
        let kind = mat.and_then(|m| m.kind()).unwrap_or("_diffuse");
        if kind != "_glass" {
            return [0.0; 3];
        }
        let c = palette.get(hit.index);
        let albedo = [
            (c.r as f32 / 255.0).powf(2.2),
            (c.g as f32 / 255.0).powf(2.2),
            (c.b as f32 / 255.0).powf(2.2),
        ];
        for ch in 0..3 {
            trans[ch] *= 0.65 + 0.35 * albedo[ch];
        }
        if trans.iter().all(|v| *v < 0.001) {
            return trans;
        }
        origin = add(add(origin, scale(dir, hit.t.max(0.0))), scale(dir, 0.002));
    }
    trans
}

/// Importance-sample a GGX half-vector (Walter et al.) for roughness
/// `rough` in (0,1], reflect `dir` about it. None if the reflected ray
/// goes below the surface (caller falls back to jittered reflection).
pub(super) fn ggx_reflect(
    dir: [f32; 3],
    n: [f32; 3],
    rough: f32,
    rng: &mut Rng,
) -> Option<[f32; 3]> {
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
pub(super) fn hg_dir(dir: [f32; 3], g: f32, rng: &mut Rng) -> [f32; 3] {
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

pub(super) fn cosine_dir(n: [f32; 3], rng: &mut Rng) -> [f32; 3] {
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
