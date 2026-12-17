//! Render-tab frame production (raycast/PT/SDF shapes) and PNG
//! snap saving, plus the PT edge post-pass. Extracted from ui.rs.

use super::*;

impl VoxIceApp {
    /// Path-tracer options from the current sun/sky/display state
    /// (shared by the single-frame path and progressive HDR
    /// accumulation in the Render tab).
    pub(super) fn pt_opts_for(&self, seed: u64) -> vox_render::PtOpts {
        let el = self.sun_pitch_deg.to_radians();
        let az = self.sun_yaw_deg.to_radians();
        let sun_dir = [el.cos() * az.cos(), el.cos() * az.sin(), el.sin()];
        vox_render::PtOpts {
            spp: self.render_spp,
            seed: 0xC0FFEE ^ seed.wrapping_mul(0x9E37_79B9_7F4A_7C15),
            ground: self.pt_ground,
            ground_grid: self.pt_grid,
            sun_enabled: self.pt_sun,
            sun_dir,
            sun_radius_deg: self.sun_radius_deg,
            sun_color: self.sun_color_v,
            sky_top: self.sky_top_v,
            sky_bottom: self.sky_bottom_v,
            sky_mode: self.sky_mode,
            ambient: self.prefs.ambient,
            translucent_shadow: self.pt_translucent,
            sparse_volume: self.pt_sparse,
            transparent_bg: self.pt_transparent,
            bounces: self.pt_bounces,
            diffuse_bounces: clamp_lobe(self.pt_diffuse_bounces),
            specular_bounces: clamp_lobe(self.pt_specular_bounces),
            scatter_bounces: clamp_lobe(self.pt_scatter_bounces),
            expo: self.pt_expo,
            vignette: self.pt_vignette,
            aces: self.pt_aces,
            gamma: self.pt_gamma,
            dof_radius: self.pt_dof_radius,
            blades: self.pt_blades,
            focus_distance: self.pt_focus,
            bloom_threshold: self.pt_bloom_threshold,
            bloom_strength: self.pt_bloom_strength,
            atm_ray_d: self.pt_atm_ray_d,
            atm_mie_d: self.pt_atm_mie_d,
            atm_o3_d: self.pt_atm_o3_d,
            atm_mie_g: self.pt_atm_mie_g,
            projection: self.pt_projection,
            ibl: self.ibl_map.clone(),
            ..Default::default()
        }
    }

    pub(super) fn render_current_frame(
        &self,
        model: &Model,
        size: u32,
        seed: u64,
    ) -> vox_render::Frame {
        let pt_opts = if self.render_pt {
            Some(self.pt_opts_for(seed))
        } else {
            None
        };
        render_frame_snapshot(FrameSnapshot {
            model,
            palette: &self.doc.palette,
            materials: &self.doc.materials,
            shape: self.render_shape,
            pt_opts: pt_opts.as_ref(),
            pt_edge: self.pt_edge,
            size,
            ambient: self.prefs.ambient,
            cell_size: self.cell_size,
            lego_inset: self.lego_inset,
        })
    }

    pub(super) fn save_frame_png(
        &mut self,
        frame: &vox_render::Frame,
        path: &std::path::Path,
        label: &str,
    ) {
        let Some(img) = image::RgbaImage::from_raw(frame.width, frame.height, frame.rgba.clone())
        else {
            self.status = "snap: frame size mismatch".into();
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        match img.save(path) {
            Ok(()) => self.status = format!("{label}: wrote {}", path.display()),
            Err(e) => self.status = format!("{label} failed: {e}"),
        }
    }
}

/// One progressive-PT accumulation step (R-01): running mean of
/// linear HDR samples. `pass` is the 0-based index of the incoming
/// pass (0 = first, replaces the zero buffer). Length mismatches
/// (size change) reinitialize the buffer to the first sample's mean.
/// Pure helper so the accumulation math is testable headlessly.
pub(super) fn accumulate_pass(accum: &mut Vec<[f32; 3]>, hdr: &[[f32; 4]], pass: u32) {
    if accum.len() != hdr.len() {
        accum.clear();
        accum.resize(hdr.len(), [0.0; 3]);
    }
    if pass == 0 {
        for (a, px) in accum.iter_mut().zip(hdr) {
            *a = [px[0], px[1], px[2]];
        }
        return;
    }
    let n = (pass + 1) as f32;
    for (a, px) in accum.iter_mut().zip(hdr) {
        a[0] += (px[0] - a[0]) / n;
        a[1] += (px[1] - a[1]) / n;
        a[2] += (px[2] - a[2]) / n;
    }
}

/// Renderer `pt_b_edge` display: darken pixels on strong luminance
/// gradients (Sobel magnitude), approximating the reference edge
/// overlay pass in the CPU preview/snap path.
pub(super) fn edge_darken(frame: &mut vox_render::Frame) {
    let (w, h) = (frame.width as usize, frame.height as usize);
    if w < 3 || h < 3 {
        return;
    }
    let lum = |x: usize, y: usize| -> f32 {
        let o = (y * w + x) * 4;
        (frame.rgba[o] as f32 * 0.299
            + frame.rgba[o + 1] as f32 * 0.587
            + frame.rgba[o + 2] as f32 * 0.114)
            / 255.0
    };
    let mut src = frame.rgba.clone();
    for y in 1..h - 1 {
        for x in 1..w - 1 {
            let gx = lum(x + 1, y - 1) + 2.0 * lum(x + 1, y) + lum(x + 1, y + 1)
                - lum(x - 1, y - 1)
                - 2.0 * lum(x - 1, y)
                - lum(x - 1, y + 1);
            let gy = lum(x - 1, y + 1) + 2.0 * lum(x, y + 1) + lum(x + 1, y + 1)
                - lum(x - 1, y - 1)
                - 2.0 * lum(x, y - 1)
                - lum(x + 1, y - 1);
            let mag = (gx * gx + gy * gy).sqrt();
            if mag > 0.08 {
                let o = (y * w + x) * 4;
                for c in &mut src[o..o + 3] {
                    *c = (*c as f32 * (1.0 - mag.min(1.0) * 0.85)).clamp(0.0, 255.0) as u8;
                }
            }
        }
    }
    frame.rgba = src;
}

/// App bounce-budget encoding: -1 (or any negative) = unlimited.
pub(super) fn clamp_lobe(v: i32) -> u32 {
    if v < 0 {
        u32::MAX
    } else {
        v.min(64) as u32
    }
}

/// Render one frame from an owned snapshot (no `&VoxIceApp`):
/// shared by the interactive path and background batch jobs
/// (turntable/anim threads) so both produce identical frames.
/// Parameters for [`render_frame_snapshot`] (bundled to keep call
/// sites readable across the interactive and background paths).
pub(super) struct FrameSnapshot<'a> {
    pub model: &'a Model,
    pub palette: &'a vox_core::Palette,
    pub materials: &'a vox_core::material::Materials,
    pub shape: RenderShape,
    pub pt_opts: Option<&'a vox_render::PtOpts>,
    pub pt_edge: bool,
    pub size: u32,
    pub ambient: f32,
    pub cell_size: f32,
    pub lego_inset: f32,
}

pub(super) fn render_frame_snapshot(snap: FrameSnapshot<'_>) -> vox_render::Frame {
    let FrameSnapshot {
        model,
        palette,
        materials,
        shape,
        pt_opts,
        pt_edge,
        size,
        ambient,
        cell_size,
        lego_inset,
    } = snap;
    let cam = vox_render::raycast::frame_camera(model, 45.0, 35.0, 50.0);
    if let Some(opts) = pt_opts {
        let mut frame = vox_render::render_path(model, palette, materials, &cam, size, size, opts);
        if pt_edge {
            edge_darken(&mut frame);
        }
        return frame;
    }
    let ray_opts = |inset: f32| vox_render::raycast::RenderOpts {
        ambient,
        cell_size,
        cell_inset: inset,
        ..Default::default()
    };
    match shape {
        RenderShape::Cube => {
            vox_render::render_model(model, palette, &cam, size, size, &ray_opts(0.0))
        }
        RenderShape::Lego => vox_render::render_model(
            model,
            palette,
            &cam,
            size,
            size,
            &vox_render::raycast::RenderOpts {
                cell_inset: lego_inset,
                ..Default::default()
            },
        ),
        RenderShape::MarchingCubes => {
            let mopts = vox_formats::mesh::MeshOptions {
                y_up: false,
                ..Default::default()
            };
            let mesh = vox_formats::mc::marching_cubes(model, palette, &mopts);
            vox_render::raster::render_mesh(
                &mesh.verts,
                &mesh.faces,
                &cam,
                size,
                size,
                [-0.45, -0.35, 0.82],
                0.3,
            )
        }
        RenderShape::Sphere => vox_render::sdf::render_sdf(
            model,
            palette,
            &cam,
            size,
            size,
            &ray_opts(0.0),
            vox_render::sdf::SdfShape::Sphere,
        ),
        RenderShape::Cylinder => vox_render::sdf::render_sdf(
            model,
            palette,
            &cam,
            size,
            size,
            &ray_opts(0.0),
            vox_render::sdf::SdfShape::Cylinder,
        ),
        RenderShape::Clay => vox_render::sdf::render_sdf(
            model,
            palette,
            &cam,
            size,
            size,
            &ray_opts(0.0),
            vox_render::sdf::SdfShape::Clay,
        ),
    }
}
