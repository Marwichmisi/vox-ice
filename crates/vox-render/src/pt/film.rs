//! Filmic pipeline: exposure, vignette, clamp, ACES/gamma from
//! linear HDR samples to a display frame (extracted from pt.rs).

use super::PtOpts;
use crate::Frame;

/// Apply the filmic pipeline (exposure, vignette, clamp, ACES/gamma)
/// to linear HDR samples, producing the display frame.
pub fn apply_film(hdr: &[[f32; 4]], width: u32, height: u32, opts: &PtOpts) -> Frame {
    let mut rgba = vec![0u8; (width * height * 4) as usize];
    let aces = |v: f32| -> f32 {
        let x = v.max(0.0);
        (x * (2.51 * x + 0.03) / (x * (2.43 * x + 0.59) + 0.14)).clamp(0.0, 1.0)
    };
    for (i, hp) in hdr.iter().enumerate() {
        let c0 = [hp[0], hp[1], hp[2]];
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
        rgba[i * 4 + 3] = (hp[3] * 255.0).round().clamp(0.0, 255.0) as u8;
    }
    Frame {
        width,
        height,
        rgba,
    }
}
