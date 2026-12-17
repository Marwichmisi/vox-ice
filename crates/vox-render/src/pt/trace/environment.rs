//! Sky models (gradient/uniform/atmosphere + IBL), horizon band,
//! sun disc and exponential fog (extracted from trace.rs).
//!
//! Atmosphere is the reference single-scattering integral (REA
//! report 14 §3.4, decoded GLSL): 16 view segments × 8-step
//! midpoint `optic`, density `exp(−max(r−10000,0))`, Rayleigh +
//! Mie phases, CPU coefficients per §3.2. The segment sample uses
//! the deterministic midpoint (reference jitters it; expectation
//! identical). Sun intensity scale maps the reference defaults
//! (`5·_inf_i` with `_inf_i=0.7`, ×2 in atmosphere mode) onto our
//! `sun_color` (which replaces `pow(_inf_k/255, _gam)`).

use super::{add, dot, norm, scale};
use crate::pt::{PtOpts, SkyMode};

/// CPU atmosphere coefficients (report 14 §3.2 formulas).
#[derive(Clone, Copy, Debug)]
pub(super) struct AtmCoeffs {
    pub k_ray: [f32; 3],
    pub k_mie: [f32; 3],
    pub k_ext: [f32; 3],
    pub g_mie: f32,
    pub r_h: [f32; 2],
}

fn col(b: [u8; 3]) -> [f32; 3] {
    [
        (b[0] as f32 / 255.0).clamp(0.0, 1.0),
        (b[1] as f32 / 255.0).clamp(0.0, 1.0),
        (b[2] as f32 / 255.0).clamp(0.0, 1.0),
    ]
}

pub(super) fn atm_coeffs(opts: &PtOpts) -> AtmCoeffs {
    let ray_c = col(opts.atm_ray_k);
    let mie_c = col(opts.atm_mie_k);
    let o3_c = col(opts.atm_o3_k);
    let fr = (10.0f32.powf(1.5 * opts.atm_ray_d) - 1.0) * 0.05;
    let fm = (10.0f32.powf(1.5 * opts.atm_mie_d) - 1.0) * 0.0033333334;
    let fo = (10.0f32.powf(1.5 * opts.atm_o3_d) - 1.0) * 0.05;
    let k_ray = [ray_c[0] * fr, ray_c[1] * fr, ray_c[2] * fr];
    let k_mie = [mie_c[0] * fm, mie_c[1] * fm, mie_c[2] * fm];
    let k_o3 = [o3_c[0] * fo, o3_c[1] * fo, o3_c[2] * fo];
    let k_ext = [
        k_ray[0] + 1.1 * k_mie[0] + k_o3[0],
        k_ray[1] + 1.1 * k_mie[1] + k_o3[1],
        k_ray[2] + 1.1 * k_mie[2] + k_o3[2],
    ];
    let m = k_ray
        .iter()
        .chain(k_mie.iter())
        .fold(0.0f32, |a, &b| a.max(b));
    let r_h = [10000.0, 10000.0 + ((m + 1e-6) / 1e-6).ln()];
    AtmCoeffs {
        k_ray,
        k_mie,
        k_ext,
        g_mie: opts.atm_mie_g,
        r_h,
    }
}

fn density(p: [f32; 3], r_h: [f32; 2]) -> f32 {
    let r = dot(p, p).sqrt();
    (-(r - r_h[0]).max(0.0)).exp()
}

fn sphere_exit(p: [f32; 3], dir: [f32; 3], r: f32) -> f32 {
    let b = dot(p, dir);
    let c = dot(p, p) - r * r;
    (-b + (b * b - c).max(0.0).sqrt()).max(0.0)
}

fn optic(o: [f32; 3], dir: [f32; 3], t0: f32, t1: f32, r_h: [f32; 2]) -> f32 {
    let len = (t1 - t0) / 8.0;
    let mut t = t0 + 0.5 * len;
    let mut sum = 0.0f32;
    for _ in 0..8 {
        sum += density(add(o, scale(dir, t)), r_h);
        t += len;
    }
    sum * len
}

fn phase_ray(cc: f32) -> f32 {
    (3.0 / (16.0 * std::f32::consts::PI)) * (1.0 + cc)
}

fn phase_mie(g: f32, c: f32, cc: f32) -> f32 {
    let gg = g * g;
    let t = 1.0 + gg - 2.0 * g * c;
    (3.0 / (8.0 * std::f32::consts::PI)) * (1.0 - gg) * (1.0 + cc) / ((2.0 + gg) * t.sqrt())
}

/// Reference `in_scatter(dir, sun_dir)` (16 segments, midpoint
/// samples in place of the reference jitter).
pub(super) fn in_scatter(dir: [f32; 3], l: [f32; 3], cf: &AtmCoeffs) -> [f32; 3] {
    let o = [0.0, 0.0, cf.r_h[0]];
    let seg = sphere_exit(o, dir, cf.r_h[1]) / 16.0;
    let mut n = 0.0f32;
    let mut seg_t = 0.0f32;
    let mut sum = [0.0f32; 3];
    for _ in 0..16 {
        let t = seg * 0.5;
        let p = add(o, scale(dir, seg_t + t));
        let den = density(p, cf.r_h);
        let n0 = den * t;
        let n1 = optic(p, l, 0.0, sphere_exit(p, l, cf.r_h[1]), cf.r_h);
        let att = n + n0 + n1;
        for (sa, ke) in sum.iter_mut().zip(&cf.k_ext) {
            *sa += den * (-(att * ke)).exp();
        }
        n += den * seg;
        seg_t += seg;
    }
    let c = dot(dir, l);
    let cc = c * c;
    let pr = phase_ray(cc);
    let pm = phase_mie(cf.g_mie, c, cc);
    [
        sum[0] * seg * (cf.k_ray[0] * pr + cf.k_mie[0] * pm),
        sum[1] * seg * (cf.k_ray[1] * pr + cf.k_mie[1] * pm),
        sum[2] * seg * (cf.k_ray[2] * pr + cf.k_mie[2] * pm),
    ]
}

/// Reference `out_scatter(dir)` transmittance to atmosphere top.
pub(super) fn out_scatter(dir: [f32; 3], cf: &AtmCoeffs) -> [f32; 3] {
    let o = [0.0, 0.0, cf.r_h[0]];
    let n = optic(o, dir, 0.0, sphere_exit(o, dir, cf.r_h[1]), cf.r_h);
    [
        (-n * cf.k_ext[0]).exp(),
        (-n * cf.k_ext[1]).exp(),
        (-n * cf.k_ext[2]).exp(),
    ]
}

pub(super) fn sky(dir: [f32; 3], opts: &PtOpts, sun_weight: f32) -> [f32; 3] {
    let mut base = if let Some(ibl) = &opts.ibl {
        ibl.sample(dir)
    } else {
        match opts.sky_mode {
            SkyMode::Uniform => opts.sky_bottom,
            SkyMode::Gradient => {
                let t = (dir[2] * 0.5 + 0.5).clamp(0.0, 1.0);
                [
                    opts.sky_bottom[0] + (opts.sky_top[0] - opts.sky_bottom[0]) * t,
                    opts.sky_bottom[1] + (opts.sky_top[1] - opts.sky_bottom[1]) * t,
                    opts.sky_bottom[2] + (opts.sky_top[2] - opts.sky_bottom[2]) * t,
                ]
            }
            SkyMode::Atmosphere if opts.sun_enabled => {
                // Reference mode 1: sun_I * in_scatter, with
                // sun_I = sun_color * (5 * 0.7 * 2) at defaults
                // (_inf_i = 0.7, mode-1 doubles the sun).
                let cf = atm_coeffs(opts);
                let scat = in_scatter(dir, norm(opts.sun_dir), &cf);
                [
                    scat[0] * opts.sun_color[0] * 7.0,
                    scat[1] * opts.sun_color[1] * 7.0,
                    scat[2] * opts.sun_color[2] * 7.0,
                ]
            }
            SkyMode::Atmosphere => opts.sky_bottom,
        }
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
        let cos_t = opts.sun_radius_deg.to_radians().cos();
        if d > cos_t {
            // Atmosphere mode: disc light is attenuated by the
            // reference out_scatter transmittance (report 14 §3.4).
            let disc = if opts.sky_mode == SkyMode::Atmosphere {
                let cf = atm_coeffs(opts);
                let tr = out_scatter(dir, &cf);
                [
                    opts.sun_color[0] * 6.0 * sun_weight * tr[0],
                    opts.sun_color[1] * 6.0 * sun_weight * tr[1],
                    opts.sun_color[2] * 6.0 * sun_weight * tr[2],
                ]
            } else {
                scale(opts.sun_color, 6.0 * sun_weight)
            };
            return add(base, disc);
        }
    }
    base
}

pub(super) fn apply_fog(col: [f32; 3], dist: f32, opts: &PtOpts) -> [f32; 3] {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atm_coeffs_match_reference_defaults() {
        let cf = atm_coeffs(&PtOpts::default());
        // k_ray = (45,104,255)/255 * (10^0.6-1)*0.05
        let fr = (10.0f32.powf(0.6) - 1.0) * 0.05;
        assert!((cf.k_ray[2] - fr).abs() < 1e-6, "{}", cf.k_ray[2]);
        assert!((cf.k_ray[0] - 45.0 / 255.0 * fr).abs() < 1e-6);
        // k_mie = white * (10^0.6-1)/300
        let fm = (10.0f32.powf(0.6) - 1.0) / 300.0;
        assert!((cf.k_mie[0] - fm).abs() < 1e-7);
        // k_ext z = ray + 1.1*mie + 0 (o3_d=0)
        assert!((cf.k_ext[2] - (fr + 1.1 * fm)).abs() < 1e-6);
        // R_H.y = 10000 + ln((m+1e-6)/1e-6), m = max component = fr
        let expect_y = 10000.0 + ((fr + 1e-6) / 1e-6).ln();
        assert!(
            (cf.r_h[1] - expect_y).abs() < 0.01,
            "{} vs {expect_y}",
            cf.r_h[1]
        );
        assert_eq!(cf.g_mie, 0.85);
    }

    #[test]
    fn atmosphere_sky_is_finite_and_sunward_brighter() {
        let opts = PtOpts {
            sky_mode: SkyMode::Atmosphere,
            ..Default::default()
        };
        let sun = norm(opts.sun_dir);
        let toward = sky(sun, &opts, 1.0);
        let away_dir = [-sun[0], -sun[1], sun[2]];
        let away = sky(norm(away_dir), &opts, 1.0);
        let zenith = sky([0.0, 0.0, 1.0], &opts, 1.0);
        let horizon = sky([1.0, 0.0, 0.0], &opts, 1.0);
        for c in [toward, away, zenith, horizon] {
            assert!(
                c.iter().all(|v| v.is_finite() && *v >= 0.0),
                "finite sky: {c:?}"
            );
        }
        let lum = |c: [f32; 3]| c[0] + c[1] + c[2];
        assert!(
            lum(toward) > lum(away),
            "sunward sky brighter: {toward:?} vs {away:?}"
        );
        assert!(
            lum(horizon) > lum(zenith),
            "horizon path brighter than zenith: {horizon:?} vs {zenith:?}"
        );
        // Zero densities -> black atmosphere (no scattering).
        let dark = PtOpts {
            atm_ray_d: 0.0,
            atm_mie_d: 0.0,
            ..opts.clone()
        };
        let c = sky(norm([0.0, 1.0, 0.8]), &dark, 1.0);
        assert!(
            c.iter().all(|v| *v == 0.0),
            "zero density = black sky: {c:?}"
        );
    }
}
