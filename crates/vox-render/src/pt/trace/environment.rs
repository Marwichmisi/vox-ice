//! Sky models (gradient/uniform/atmosphere + IBL), horizon band,
//! sun disc and exponential fog (extracted from trace.rs).

use super::{add, dot, norm, scale};
use crate::pt::{PtOpts, SkyMode};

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
            SkyMode::Atmosphere => {
                let t = (dir[2] * 0.5 + 0.5).clamp(0.0, 1.0);
                let mut c = [
                    opts.sky_bottom[0] + (opts.sky_top[0] - opts.sky_bottom[0]) * t,
                    opts.sky_bottom[1] + (opts.sky_top[1] - opts.sky_bottom[1]) * t,
                    opts.sky_bottom[2] + (opts.sky_top[2] - opts.sky_bottom[2]) * t,
                ];
                if opts.sun_enabled {
                    // Forward-scattering glow around the sun direction.
                    let g = dot(dir, norm(opts.sun_dir)).max(0.0).powi(6);
                    c = add(c, scale(opts.sun_color, g * 0.30));
                }
                c
            }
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
            return add(base, scale(opts.sun_color, 6.0 * sun_weight));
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
