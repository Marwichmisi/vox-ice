//! Deterministic CPU path tracer (Phase 5b/5c).
//!
//! Materials from the unified `MATL` dicts: diffuse (cosine bounces),
//! metal (roughness-jittered reflection), emissive (`_emit`×`_flux`),
//! glass (Schlick Fresnel reflect/refract with Beer tint attenuation
//! while inside), gradient sky or equirectangular IBL (`.hdr`), and
//! thin-lens depth of field (`dof_radius` disc sampling around the
//! focal plane). Atmosphere, spectral effects and the OIDN denoiser
//! remain follow-ups (need `rOBJ` render-setting decoding).
//!
//! Determinism: a splitmix64 RNG seeded per (pixel, sample, seed) —
//! same inputs always produce a byte-identical frame (tested).

use vox_core::{Material, Model, Palette};

mod trace;

use crate::raycast::Camera;
use crate::Frame;
use trace::{add, cross, dot, norm, scale, sub, trace_path, Rng};

/// Equirectangular environment map (from a Radiance `.hdr` decode).
#[derive(Clone, Debug)]
pub struct IblMap {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<[f32; 3]>,
}

impl IblMap {
    /// Nearest-sample the equirect image along `dir` (z-up world:
    /// v=0 at +z pole, u wraps around the equator).
    pub fn sample(&self, dir: [f32; 3]) -> [f32; 3] {
        if self.width == 0 || self.height == 0 || self.pixels.is_empty() {
            return [0.0; 3];
        }
        let u = (dir[1].atan2(dir[0]) / (2.0 * std::f32::consts::PI) + 0.5).rem_euclid(1.0);
        let v = (dir[2].clamp(-1.0, 1.0).acos() / std::f32::consts::PI).clamp(0.0, 1.0);
        let x = ((u * self.width as f32) as u32).min(self.width - 1);
        let y = ((v * self.height as f32) as u32).min(self.height - 1);
        self.pixels[(y * self.width + x) as usize]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProjMode {
    Perspective,
    Stereographic,
    Panorama,
}

#[derive(Clone, Debug)]
pub struct PtOpts {
    pub spp: u32,
    pub bounces: u32,
    pub seed: u64,
    pub sky_top: [f32; 3],
    pub sky_bottom: [f32; 3],
    pub ibl: Option<IblMap>,
    /// Lens disc radius in world units; 0 = pinhole.
    pub dof_radius: f32,
    /// Directional sun for direct lighting + shadow rays (first hit).
    pub sun_dir: [f32; 3],
    pub sun_color: [f32; 3],
    pub sun_enabled: bool,
    /// Exponential fog density (0 = off) and fog color.
    pub fog_density: f32,
    pub fog_color: [f32; 3],
    /// Bloom luminance threshold in linear HDR (0 = off).
    pub bloom_threshold: f32,
    pub bloom_strength: f32,
    /// Edge-aware (bilateral) denoise approximation post-pass.
    pub denoise: bool,
    pub projection: ProjMode,
    /// Film: exposure scale, vignette strength 0..1, ACES toggle, gamma.
    pub expo: f32,
    pub vignette: f32,
    pub aces: bool,
    pub gamma: f32,
    /// Energy clamp (0 = off): linear colors above clamp are scaled down.
    pub clamp: f32,
    /// Ground plane shading on miss rays (grid like the raycaster).
    pub ground: bool,
    /// Pixelated sampling: no per-pixel jitter (Sample->PX parity).
    pub pixelated: bool,
    /// Horizon blend height in dir.z fraction [-1,1] (sky->horizon color).
    pub horizon: f32,
    pub horizon_color: [f32; 3],
    /// Miss rays emit alpha 0 instead of sky (transparent background).
    pub transparent_bg: bool,
    /// Aperture blades for DoF (0 = round disc).
    pub blades: u32,
    /// Focal distance along the view ray; None = distance to target.
    pub focus_distance: Option<f32>,
}

impl Default for PtOpts {
    fn default() -> Self {
        Self {
            spp: 16,
            bounces: 4,
            seed: 0xC0FFEE,
            sky_top: [0.35, 0.55, 0.85],
            sky_bottom: [0.75, 0.78, 0.80],
            ibl: None,
            dof_radius: 0.0,
            sun_dir: [-0.45, -0.35, 0.82],
            sun_color: [1.2, 1.05, 0.85],
            sun_enabled: true,
            fog_density: 0.0,
            fog_color: [0.75, 0.78, 0.80],
            bloom_threshold: 0.0,
            bloom_strength: 0.7,
            denoise: false,
            projection: ProjMode::Perspective,
            expo: 1.0,
            vignette: 0.0,
            aces: false,
            gamma: 2.2,
            clamp: 0.0,
            ground: true,
            pixelated: false,
            horizon: 0.0,
            horizon_color: [0.85, 0.82, 0.75],
            transparent_bg: false,
            blades: 0,
            focus_distance: None,
        }
    }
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
    let focus_dist = opts.focus_distance.unwrap_or_else(|| {
        let d = sub(cam.target, cam.eye);
        dot(d, d).sqrt()
    });
    let mut lin = vec![[0.0f32; 3]; (width * height) as usize];
    let mut alphas = vec![255u8; (width * height) as usize];
    for py in 0..height {
        let ndc_y = 1.0 - 2.0 * (py as f32 + 0.5) / height.max(1) as f32;
        for px in 0..width {
            let ndc_x = 2.0 * (px as f32 + 0.5) / width.max(1) as f32 - 1.0;
            let mut acc = [0.0f32; 3];
            let mut any_hit = false;
            for s in 0..spp {
                let seed = opts.seed
                    ^ ((py as u64 * width as u64 + px as u64) << 1)
                    ^ ((s as u64) << 40)
                    ^ 0x51AB_CDEF;
                let mut rng = Rng(seed);
                let (jx, jy) = if opts.pixelated {
                    (0.0, 0.0)
                } else {
                    (
                        (rng.next_f32() - 0.5) / width.max(1) as f32 * 2.0,
                        (rng.next_f32() - 0.5) / height.max(1) as f32 * 2.0,
                    )
                };
                let dir0 = match opts.projection {
                    ProjMode::Perspective => norm([
                        forward[0]
                            + right[0] * (ndc_x + jx) * aspect * tan_half
                            + up[0] * (ndc_y + jy) * tan_half,
                        forward[1]
                            + right[1] * (ndc_x + jx) * aspect * tan_half
                            + up[1] * (ndc_y + jy) * tan_half,
                        forward[2]
                            + right[2] * (ndc_x + jx) * aspect * tan_half
                            + up[2] * (ndc_y + jy) * tan_half,
                    ]),
                    ProjMode::Stereographic => {
                        let u = (ndc_x + jx) * aspect * tan_half;
                        let v = (ndc_y + jy) * tan_half;
                        let denom = 1.0 + u * u + v * v;
                        let (lx, ly, lz) = (
                            2.0 * u / denom,
                            2.0 * v / denom,
                            (u * u + v * v - 1.0) / denom,
                        );
                        norm([
                            right[0] * lx + up[0] * ly + forward[0] * lz,
                            right[1] * lx + up[1] * ly + forward[1] * lz,
                            right[2] * lx + up[2] * ly + forward[2] * lz,
                        ])
                    }
                    ProjMode::Panorama => {
                        let u01 =
                            ((px as f32 + 0.5) / width.max(1) as f32 + jx * 0.5).clamp(0.0, 1.0);
                        let v01 =
                            ((py as f32 + 0.5) / height.max(1) as f32 + jy * 0.5).clamp(0.0, 1.0);
                        let yaw = u01 * 2.0 * std::f32::consts::PI - std::f32::consts::PI;
                        let elev = (0.5 - v01) * std::f32::consts::PI;
                        [elev.cos() * yaw.cos(), elev.cos() * yaw.sin(), elev.sin()]
                    }
                };
                let (origin, dir) = if opts.dof_radius > 0.0 {
                    let focal = add(cam.eye, scale(dir0, focus_dist));
                    let mut r = opts.dof_radius * rng.next_f32().sqrt();
                    let phi = 2.0 * std::f32::consts::PI * rng.next_f32();
                    if opts.blades >= 3 {
                        // Clamp the disc sample to the blade polygon
                        // (regular n-gon with given circumradius).
                        let n = opts.blades as f32;
                        let seg = 2.0 * std::f32::consts::PI / n;
                        let rel = phi.rem_euclid(seg) - seg / 2.0;
                        let r_max = opts.dof_radius * (std::f32::consts::PI / n).cos() / rel.cos();
                        r = r.min(r_max);
                    }
                    let o = add(
                        cam.eye,
                        add(scale(right, r * phi.cos()), scale(up, r * phi.sin())),
                    );
                    (o, norm(sub(focal, o)))
                } else {
                    (cam.eye, dir0)
                };
                let (col, hit_any) =
                    trace_path(model, palette, materials, origin, dir, opts, &mut rng);
                acc = add(acc, col);
                any_hit |= hit_any;
            }
            let inv = 1.0 / spp as f32;
            lin[(py * width + px) as usize] = [acc[0] * inv, acc[1] * inv, acc[2] * inv];
            if opts.transparent_bg && !any_hit {
                alphas[(py * width + px) as usize] = 0;
            }
        }
    }
    // Optional denoise: edge-aware bilateral smoothing (2 passes).
    // Approximation of the reference OIDN plugin path (documented);
    // at 16+ spp it mainly removes residual Monte Carlo grain.
    if opts.denoise {
        let (w, h) = (width as usize, height as usize);
        for _pass in 0..2 {
            let src = lin.clone();
            for y in 0..h {
                for x in 0..w {
                    let c = src[y * w + x];
                    let mut acc = [0.0f32; 3];
                    let mut wsum = 0.0f32;
                    for dy in -1i32..=1 {
                        for dx in -1i32..=1 {
                            let (nx, ny) = (
                                (x as i32 + dx).clamp(0, w as i32 - 1) as usize,
                                (y as i32 + dy).clamp(0, h as i32 - 1) as usize,
                            );
                            let n = src[ny * w + nx];
                            let d2 = (n[0] - c[0]).powi(2)
                                + (n[1] - c[1]).powi(2)
                                + (n[2] - c[2]).powi(2);
                            let ws = if dx == 0 && dy == 0 {
                                1.0
                            } else if dx == 0 || dy == 0 {
                                0.6
                            } else {
                                0.4
                            };
                            let wgt = ws * (-d2 / (2.0 * 0.35 * 0.35)).exp();
                            acc = add(acc, scale(n, wgt));
                            wsum += wgt;
                        }
                    }
                    lin[y * w + x] = scale(acc, 1.0 / wsum.max(1e-6));
                }
            }
        }
    }
    // Optional bloom: luminance threshold + separable box blur (radius 3).
    if opts.bloom_threshold > 0.0 {
        let (w, h) = (width as usize, height as usize);
        let mut bright = vec![[0.0f32; 3]; w * h];
        for i in 0..w * h {
            let c = lin[i];
            let lum = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
            let k = ((lum - opts.bloom_threshold) / lum.max(1e-6)).clamp(0.0, 1.0);
            bright[i] = [c[0] * k, c[1] * k, c[2] * k];
        }
        let blur = |src: &[[f32; 3]], horizontal: bool| -> Vec<[f32; 3]> {
            let mut dst = vec![[0.0f32; 3]; w * h];
            for y in 0..h {
                for x in 0..w {
                    let mut acc = [0.0f32; 3];
                    for d in -3i32..=3 {
                        let (sx, sy) = if horizontal {
                            (((x as i32 + d).clamp(0, w as i32 - 1)) as usize, y)
                        } else {
                            (x, ((y as i32 + d).clamp(0, h as i32 - 1)) as usize)
                        };
                        let c = src[sy * w + sx];
                        acc[0] += c[0];
                        acc[1] += c[1];
                        acc[2] += c[2];
                    }
                    dst[y * w + x] = [acc[0] / 7.0, acc[1] / 7.0, acc[2] / 7.0];
                }
            }
            dst
        };
        let blurred = blur(&blur(&bright, true), false);
        for i in 0..w * h {
            lin[i] = [
                lin[i][0] + blurred[i][0] * opts.bloom_strength,
                lin[i][1] + blurred[i][1] * opts.bloom_strength,
                lin[i][2] + blurred[i][2] * opts.bloom_strength,
            ];
        }
    }
    let mut rgba = vec![0u8; (width * height * 4) as usize];
    let aces = |v: f32| -> f32 {
        let x = v.max(0.0);
        (x * (2.51 * x + 0.03) / (x * (2.43 * x + 0.59) + 0.14)).clamp(0.0, 1.0)
    };
    for (i, c0) in lin.iter().enumerate() {
        let (px, py) = ((i as u32) % width.max(1), (i as u32) / width.max(1));
        let ndc_x = 2.0 * (px as f32 + 0.5) / width.max(1) as f32 - 1.0;
        let ndc_y = 1.0 - 2.0 * (py as f32 + 0.5) / height.max(1) as f32;
        let vig = 1.0 - opts.vignette * ((ndc_x * ndc_x + ndc_y * ndc_y) / 2.0).clamp(0.0, 1.0);
        let mut c = [
            c0[0] * opts.expo * vig,
            c0[1] * opts.expo * vig,
            c0[2] * opts.expo * vig,
        ];
        if opts.clamp > 0.0 {
            let lum = c[0].max(c[1]).max(c[2]);
            if lum > opts.clamp {
                let s = opts.clamp / lum;
                c = [c[0] * s, c[1] * s, c[2] * s];
            }
        }
        let to_u8 = |v: f32| -> u8 {
            if opts.aces {
                (aces(v) * 255.0).round() as u8
            } else {
                (v.max(0.0).powf(1.0 / opts.gamma.max(0.1)) * 255.0)
                    .round()
                    .clamp(0.0, 255.0) as u8
            }
        };
        rgba[i * 4] = to_u8(c[0]);
        rgba[i * 4 + 1] = to_u8(c[1]);
        rgba[i * 4 + 2] = to_u8(c[2]);
        rgba[i * 4 + 3] = alphas[i];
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

    #[test]
    fn glass_transmits_and_ibl_samples() {
        // Equirect sampling sanity (u wraps atan2(y,x)).
        let ibl = IblMap {
            width: 2,
            height: 1,
            pixels: vec![[1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
        };
        assert_eq!(ibl.sample([1.0, 0.0, 0.0]), [0.0, 1.0, 0.0]);
        assert_eq!(ibl.sample([-1.0, 0.0, 0.0]), [1.0, 0.0, 0.0]);
        // Glass voxel in front of an emissive voxel: centre pixels must
        // receive transmitted light (brighter than pure sky gradient).
        let mut doc = Document::default();
        let mut m = Model::new([8, 8, 8]).unwrap();
        m.set(4, 4, 3, 5).unwrap();
        m.set(4, 4, 5, 9).unwrap();
        doc.models.push(m);
        doc.palette.set(5, Rgba::new(180, 220, 255, 255));
        doc.palette.set(9, Rgba::new(255, 180, 60, 255));
        doc.materials[4].props = vec![
            ("_type".into(), "_glass".into()),
            ("_ri".into(), "1.5".into()),
        ];
        doc.materials[8].props = vec![
            ("_type".into(), "_emit".into()),
            ("_emit".into(), "3.0".into()),
            ("_flux".into(), "1.0".into()),
        ];
        let model = &doc.models[0];
        let cam = Camera {
            eye: [4.5, 4.5, -6.0],
            target: [4.5, 4.5, 4.0],
            fov_degrees: 50.0,
            orthographic_scale: None,
        };
        let opts = PtOpts {
            spp: 16,
            bounces: 6,
            ..Default::default()
        };
        let f = render_path(model, &doc.palette, &doc.materials, &cam, 32, 32, &opts);
        let centre = f.rgba.chunks(4).nth(16 * 32 + 16).unwrap();
        // Transmitted warm emit light should dominate the centre pixel.
        assert!(centre[0] > 120, "glass transmission too dark: {centre:?}");
    }

    #[test]
    fn scatter_media_dims_emit_behind_it() {
        // A `_media` wall (sigma high) between camera and an emissive
        // voxel must attenuate/scatter the centre pixel relative to
        // the same scene without the wall, deterministically.
        let scene = |with_media: bool| {
            let mut doc = Document::default();
            let mut m = Model::new([8, 8, 8]).unwrap();
            for z in 0..8 {
                for y in 0..8 {
                    for x in 0..8 {
                        m.set(x, y, z, 3).unwrap();
                    }
                }
            }
            // Front wall at z=0 (camera side), emissive slab behind.
            if with_media {
                for y in 0..8 {
                    for x in 0..8 {
                        m.set(x, y, 0, 5).unwrap();
                        m.set(x, y, 1, 5).unwrap();
                    }
                }
                doc.materials[4].props = vec![
                    ("_type".into(), "_media".into()),
                    ("_sigma".into(), "2.5".into()),
                    ("_g".into(), "0.2".into()),
                ];
            }
            for y in 0..8 {
                for x in 0..8 {
                    m.set(x, y, 4, 9).unwrap();
                }
            }
            doc.models.push(m);
            doc.palette.set(3, Rgba::new(200, 120, 60, 255));
            doc.palette.set(5, Rgba::new(220, 220, 220, 255));
            doc.palette.set(9, Rgba::new(255, 180, 60, 255));
            doc.materials[8].props = vec![
                ("_type".into(), "_emit".into()),
                ("_emit".into(), "3.0".into()),
                ("_flux".into(), "1.0".into()),
            ];
            let cam = Camera {
                eye: [4.5, 4.5, -6.0],
                target: [4.5, 4.5, 4.0],
                fov_degrees: 50.0,
                orthographic_scale: None,
            };
            let opts = PtOpts {
                spp: 16,
                bounces: 8,
                ..Default::default()
            };
            render_path(
                &doc.models[0],
                &doc.palette,
                &doc.materials,
                &cam,
                32,
                32,
                &opts,
            )
        };
        let plain = scene(false);
        let veiled = scene(true);
        assert_eq!(plain, scene(false), "scatter scene must be deterministic");
        let centre = |f: &Frame| f.rgba.chunks(4).nth(16 * 32 + 16).unwrap()[0] as u32;
        assert!(
            centre(&veiled) < centre(&plain),
            "media wall should dim the emit behind it: {} vs {}",
            centre(&veiled),
            centre(&plain)
        );
    }
}
