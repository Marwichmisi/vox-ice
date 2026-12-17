//! Background turntable render job (R-07): the frame loop runs on
//! a worker thread with a cooperative `AtomicBool` cancellation
//! token, so `task stop` / the Stop button actually interrupt a
//! long export instead of freezing the UI until it finishes.
//! The same runner backs the synchronous console `task spin`.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use vox_core::{Material, Model, Palette};

/// Owned snapshot + parameters for one turntable batch.
pub(super) struct TurntableJob {
    pub model: Model,
    pub palette: Palette,
    pub materials: Vec<Material>,
    pub frames: u32,
    pub angle_deg: f32,
    pub azimuth0_deg: f32,
    pub elevation_deg: f32,
    pub blur: bool,
    pub pt_opts: Option<vox_render::PtOpts>,
    pub size: u32,
    pub ambient: f32,
    pub lego_inset: f32,
    pub export_dir: String,
}

fn render_at(job: &TurntableJob, azimuth: f32) -> vox_render::Frame {
    let cam = vox_render::raycast::frame_camera(&job.model, azimuth, job.elevation_deg, 50.0);
    vox_render::render_model(
        &job.model,
        &job.palette,
        &cam,
        job.size,
        job.size,
        &vox_render::raycast::RenderOpts {
            ambient: job.ambient,
            cell_inset: job.lego_inset,
            ..Default::default()
        },
    )
}

fn render_pt_hdr_at(job: &TurntableJob, azimuth: f32, opts: &vox_render::PtOpts) -> Vec<[f32; 4]> {
    let cam = vox_render::raycast::frame_camera(&job.model, azimuth, job.elevation_deg, 50.0);
    vox_render::render_path_hdr(
        &job.model,
        &job.palette,
        &job.materials,
        &cam,
        job.size,
        job.size,
        opts,
    )
}

fn render_pt_at(job: &TurntableJob, azimuth: f32, opts: &vox_render::PtOpts) -> vox_render::Frame {
    let hdr = render_pt_hdr_at(job, azimuth, opts);
    vox_render::apply_film(&hdr, job.size, job.size, opts)
}

/// Run the batch, checking `cancel` before every frame. Returns
/// the number of frames written; a cancelled run returns the
/// partial count (< job.frames).
pub(super) fn run_turntable_job(job: &TurntableJob, cancel: &AtomicBool) -> usize {
    let mut written = 0usize;
    let step = job.angle_deg;
    for i in 0..job.frames {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let az = job.azimuth0_deg + i as f32 * step;
        let f = if let Some(opts) = &job.pt_opts {
            if job.blur && job.frames > 1 {
                // Temporal blur in linear HDR, film applied after.
                let a = render_pt_hdr_at(job, az - step * 0.5, opts);
                let b = render_pt_hdr_at(job, az + step * 0.5, opts);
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
                vox_render::apply_film(&mixed, job.size, job.size, opts)
            } else {
                render_pt_at(job, az, opts)
            }
        } else if job.blur && job.frames > 1 {
            let a = render_at(job, az - step * 0.5);
            let b = render_at(job, az + step * 0.5);
            let mut mixed = a;
            for (dst, src) in mixed.rgba.iter_mut().zip(&b.rgba) {
                *dst = ((*dst as u16 + *src as u16) / 2) as u8;
            }
            mixed
        } else {
            render_at(job, az)
        };
        let p = std::path::PathBuf::from(format!("{}/turntable_{i:02}.png", job.export_dir));
        if let Some(img) = image::RgbaImage::from_raw(f.width, f.height, f.rgba.clone()) {
            let _ = std::fs::create_dir_all(&job.export_dir);
            if img.save(&p).is_ok() {
                written += 1;
            }
        }
    }
    written
}

/// Spawn the job on a worker thread; progress/final state is
/// reported through `progress` ("running" -> "done:<n>" /
/// "cancelled:<n>").
pub(super) fn spawn_turntable_job(
    job: TurntableJob,
    cancel: Arc<AtomicBool>,
    progress: Arc<std::sync::Mutex<String>>,
) {
    std::thread::spawn(move || {
        let written = run_turntable_job(&job, &cancel);
        let state = if cancel.load(Ordering::Relaxed) {
            format!("cancelled:{written}")
        } else {
            format!("done:{written}")
        };
        if let Ok(mut p) = progress.lock() {
            *p = state;
        }
    });
}
