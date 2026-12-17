//! Turntable export action (frames/angle params, optional
//! temporal motion blur; PT when path tracing is on, raycast
//! otherwise). Extracted from render_tab.rs.

use super::*;

impl VoxIceApp {
    pub(super) fn turntable_panel(&mut self, ui: &mut egui::Ui) {
        ui.add(
            egui::DragValue::new(&mut self.turntable_frames)
                .range(1..=720)
                .prefix("TT frames"),
        );
        ui.add(egui::Slider::new(&mut self.turntable_angle_deg, 1.0..=90.0).text("TT angle"));
        ui.checkbox(
            &mut self.turntable_blur,
            tr_key(&self.dict, "TT motion blur"),
        );
        if ui
            .button(format!("Turntable {}", self.turntable_frames))
            .clicked()
        {
            if let Some(m) = self.doc.models.first().cloned() {
                let mut last = String::new();
                let snap_size = 256u32.min(self.prefs.render_buffer.max(64));
                let frames = self.turntable_frames;
                let step = self.turntable_angle_deg;
                let pt_opts = self.pt_opts_for(0);
                for i in 0..frames {
                    let az = i as f32 * step;
                    let render_at = |azimuth: f32| {
                        let cam = vox_render::raycast::frame_camera(&m, azimuth, 20.0, 50.0);
                        vox_render::render_model(
                            &m,
                            &self.doc.palette,
                            &cam,
                            snap_size,
                            snap_size,
                            &vox_render::raycast::RenderOpts {
                                ambient: self.prefs.ambient,
                                ..Default::default()
                            },
                        )
                    };
                    let render_pt_at = |azimuth: f32| {
                        let cam = vox_render::raycast::frame_camera(&m, azimuth, 20.0, 50.0);
                        vox_render::render_path_hdr(
                            &m,
                            &self.doc.palette,
                            &self.doc.materials,
                            &cam,
                            snap_size,
                            snap_size,
                            &pt_opts,
                        )
                    };
                    let f = if self.render_pt {
                        // PT turntable: HDR temporal blur when asked.
                        if self.turntable_blur && frames > 1 {
                            let a = render_pt_at(az - step * 0.5);
                            let b = render_pt_at(az + step * 0.5);
                            let mixed: Vec<[f32; 4]> = a
                                .iter()
                                .zip(&b)
                                .map(|(x, y)| {
                                    [
                                        (x[0] + y[0]) * 0.5,
                                        (x[1] + y[1]) * 0.5,
                                        (x[2] + y[2]) * 0.5,
                                        (x[3] + y[3]) * 0.5,
                                    ]
                                })
                                .collect();
                            vox_render::apply_film(&mixed, snap_size, snap_size, &pt_opts)
                        } else {
                            vox_render::apply_film(
                                &render_pt_at(az),
                                snap_size,
                                snap_size,
                                &pt_opts,
                            )
                        }
                    } else if self.turntable_blur && frames > 1 {
                        // Motion blur: average the temporal
                        // neighbours of this frame's azimuth.
                        let a = render_at(az - step * 0.5);
                        let b = render_at(az + step * 0.5);
                        let mut mixed = a;
                        for (dst, src) in mixed.rgba.iter_mut().zip(&b.rgba) {
                            *dst = ((*dst as u16 + *src as u16) / 2) as u8;
                        }
                        mixed
                    } else {
                        render_at(az)
                    };
                    let p = std::path::PathBuf::from(format!(
                        "{}/turntable_{i:02}.png",
                        self.prefs.export_dir
                    ));
                    if let Some(img) = image::RgbaImage::from_raw(f.width, f.height, f.rgba.clone())
                    {
                        let _ = std::fs::create_dir_all(&self.prefs.export_dir);
                        let _ = img.save(&p);
                        last = p.display().to_string();
                    }
                }
                self.status = format!("turntable: wrote {frames} frames, last {last}");
            }
        }
    }
}
