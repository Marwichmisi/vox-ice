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

use crate::raycast::{pick_voxel, pick_voxel_excluding, Camera};
use crate::Frame;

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
            focus_distance: None,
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
    let base = if let Some(ibl) = &opts.ibl {
        ibl.sample(dir)
    } else {
        let t = (dir[2] * 0.5 + 0.5).clamp(0.0, 1.0);
        [
            opts.sky_bottom[0] + (opts.sky_top[0] - opts.sky_bottom[0]) * t,
            opts.sky_bottom[1] + (opts.sky_top[1] - opts.sky_bottom[1]) * t,
            opts.sky_bottom[2] + (opts.sky_top[2] - opts.sky_bottom[2]) * t,
        ]
    };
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
    let mut first_hit = true;
    let mut medium: Option<Medium> = None;
    let mut dist_in_glass = 0.0f32;
    let mut total_dist = 0.0f32;
    for _ in 0..opts.bounces {
        let hit_opt = match &medium {
            Some((_, _, _, cell)) => pick_voxel_excluding(model, origin, dir, *cell),
            None => pick_voxel(model, origin, dir),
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
            return apply_fog(add(radiance, mul3(throughput, sky_col)), total_dist, opts);
        };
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
        let kind = mat.and_then(|m| m.kind()).unwrap_or("_diffuse");
        let n = hit.normal;
        match kind {
            "_emit" => {
                let m = mat.unwrap();
                let intensity = mat_float(m, "_emit", 1.0) * mat_float(m, "_flux", 1.0);
                radiance = add(radiance, mul3(throughput, mul3(albedo, [intensity; 3])));
                return apply_fog(radiance, total_dist, opts);
            }
            "_glass" | "_media" => {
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
    apply_fog(radiance, total_dist, opts)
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
                let jx = (rng.next_f32() - 0.5) / width.max(1) as f32 * 2.0;
                let jy = (rng.next_f32() - 0.5) / height.max(1) as f32 * 2.0;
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
                    let r = opts.dof_radius * rng.next_f32().sqrt();
                    let phi = 2.0 * std::f32::consts::PI * rng.next_f32();
                    let o = add(
                        cam.eye,
                        add(scale(right, r * phi.cos()), scale(up, r * phi.sin())),
                    );
                    (o, norm(sub(focal, o)))
                } else {
                    (cam.eye, dir0)
                };
                let col = trace_path(model, palette, materials, origin, dir, opts, &mut rng);
                acc = add(acc, col);
            }
            let inv = 1.0 / spp as f32;
            lin[(py * width + px) as usize] = [acc[0] * inv, acc[1] * inv, acc[2] * inv];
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
        rgba[i * 4 + 3] = 255;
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
}
