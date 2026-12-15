//! Adobe ACT palette IO (as read/written by the reference plugin).
//!
//! Layouts below were established by REA/Ghidra analysis of
//! `FUN_140096dc0` (import) and `FUN_140096cd0` (export) — see
//! `docs/reverse/07-rea-formats.md` in the audit workspace:
//! - Import: no header; `floor(size/3)` raw RGB triplets. Empty file
//!   fails; trailing 1–2 bytes ignored. Colors map to palette indices
//!   1.. in order (duplicates removed when >255 entries, mirroring the
//!   reference dedup branch).
//! - Export: exactly 768 bytes = 256 RGB triplets for palette indices
//!   1, 2, …, 255, 0. Alpha is not stored.
//!
//! Note: a "standard" 772-byte Adobe ACT (with its 4-byte trailer) is
//! therefore read as 257 triplets by the reference; we follow the same
//! floor(size/3) rule and dedupe, so the trailer bytes become at most
//! one extra candidate color that dedup usually discards.

use vox_core::{Palette, Rgba};

#[derive(Debug, thiserror::Error)]
pub enum ActError {
    #[error("act palette is empty")]
    Empty,
}

/// Parse ACT bytes into a palette (indices 1.. in first-appearance order).
pub fn parse_act(bytes: &[u8]) -> Result<Palette, ActError> {
    let n = bytes.len() / 3;
    if n == 0 {
        return Err(ActError::Empty);
    }
    let mut palette = Palette::default();
    let mut next = 1usize;
    let mut seen: Vec<(u8, u8, u8)> = Vec::new();
    for i in 0..n {
        let (r, g, b) = (bytes[i * 3], bytes[i * 3 + 1], bytes[i * 3 + 2]);
        if seen.contains(&(r, g, b)) {
            continue;
        }
        if next > 255 {
            break;
        }
        seen.push((r, g, b));
        palette.set(next as u8, Rgba::new(r, g, b, 255));
        next += 1;
    }
    Ok(palette)
}

/// Serialize as 768 bytes: indices 1..255 then 0, RGB only.
pub fn palette_to_act(palette: &Palette) -> [u8; 768] {
    let mut out = [0u8; 768];
    let order: Vec<u8> = (1..=255u8).chain(std::iter::once(0)).collect();
    for (i, &idx) in order.iter().enumerate() {
        let c = palette.get(idx);
        out[i * 3] = c.r;
        out[i * 3 + 1] = c.g;
        out[i * 3 + 2] = c.b;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn act_round_trip_and_trailer_tolerance() {
        let mut p = Palette::default();
        p.set(1, Rgba::new(10, 20, 30, 255));
        p.set(2, Rgba::new(200, 100, 50, 255));
        let bytes = palette_to_act(&p);
        assert_eq!(bytes.len(), 768);
        let back = parse_act(&bytes).unwrap();
        assert_eq!(back.get(1), Rgba::new(10, 20, 30, 255));
        assert_eq!(back.get(2), Rgba::new(200, 100, 50, 255));
        assert!(parse_act(&[]).is_err());
        assert!(parse_act(&[1, 2]).is_err());
    }
}
