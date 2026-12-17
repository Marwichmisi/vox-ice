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
        // Poll background job state; clear the handle on completion.
        if self.turntable_cancel.is_some() {
            if let Ok(state) = self.turntable_progress.lock() {
                if state.starts_with("done:") || state.starts_with("cancelled:") {
                    self.status = format!("turntable: {state}");
                    self.turntable_cancel = None;
                }
            }
        }
        if self.turntable_cancel.is_some() {
            ui.label(tr_key(&self.dict, "Turntable running…"));
            if ui.button(tr_key(&self.dict, "Stop Turntable")).clicked() {
                if let Some(c) = &self.turntable_cancel {
                    c.store(true, std::sync::atomic::Ordering::Relaxed);
                }
                self.status = "turntable: cancelling…".into();
            }
        } else if ui
            .button(format!("Turntable {}", self.turntable_frames))
            .clicked()
        {
            if let Some(m) = self.doc.models.first().cloned() {
                let job = super::turntable_job::TurntableJob {
                    model: m,
                    palette: self.doc.palette.clone(),
                    materials: self.doc.materials.clone(),
                    frames: self.turntable_frames,
                    angle_deg: self.turntable_angle_deg,
                    azimuth0_deg: 0.0,
                    elevation_deg: 20.0,
                    blur: self.turntable_blur,
                    pt_opts: if self.render_pt {
                        Some(self.pt_opts_for(0))
                    } else {
                        None
                    },
                    size: 256u32.min(self.prefs.render_buffer.max(64)),
                    ambient: self.prefs.ambient,
                    lego_inset: 0.0,
                    export_dir: self.prefs.export_dir.clone(),
                };
                let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
                if let Ok(mut prog) = self.turntable_progress.lock() {
                    *prog = "running".into();
                }
                super::turntable_job::spawn_turntable_job(
                    job,
                    cancel.clone(),
                    self.turntable_progress.clone(),
                );
                self.turntable_cancel = Some(cancel);
                self.status = "turntable: running in background".into();
            }
        }
    }
}
