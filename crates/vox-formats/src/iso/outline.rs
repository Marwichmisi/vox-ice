//! ISO outline-mode bevel/black edge overwrites (REA 08 §1.6),
//! extracted from iso.rs (Painter impl split; behaviour unchanged).

use super::*;

impl Painter<'_> {
    pub(super) fn outline_edges(&mut self, d: &Dense, v: VoxCtx) {
        let (b, a, c) = (self.p.b, self.p.a, self.p.c);
        let bevel = self.fc.bevel[v.idx as usize];
        // Centre vertical bevel line.
        if !v.occ(d, 0, -1, 0) && !v.occ(d, -1, 0, 0) {
            for k in 0..c {
                self.put(v.bx, v.by + k, bevel);
            }
        }
        if v.occ(d, -1, -1, -1) {
            self.put(v.bx - 1, v.by, BLACK);
            self.put(v.bx, v.by, BLACK);
            self.put(v.bx + 1, v.by, BLACK);
        }
        // Right-face edges.
        if !v.occ(d, 0, -1, 0) {
            if !v.occ(d, 1, 0, 0) || v.occ(d, 1, -1, 0) {
                for k in 0..c {
                    self.put(v.bx + b, v.by + a + k, BLACK);
                }
            }
            if !v.occ(d, 0, 0, -1) || v.occ(d, 0, -1, -1) {
                for k in 0..=b {
                    self.put(v.bx + k, v.by + (k >> 1), BLACK);
                }
            }
            if v.occ(d, 1, -1, -1) || !v.occ(d, 1, 0, -1) {
                self.put(v.bx + b, v.by + a, BLACK);
            }
        }
        // Left-face edges (mirror).
        if !v.occ(d, -1, 0, 0) {
            if !v.occ(d, 0, 1, 0) || v.occ(d, -1, 1, 0) {
                for k in 0..c {
                    self.put(v.bx - b, v.by + a + k, BLACK);
                }
            }
            if !v.occ(d, 0, 0, -1) || v.occ(d, -1, -1, 0) {
                for k in 0..=b {
                    self.put(v.bx - k, v.by + (k >> 1), BLACK);
                }
            }
            if v.occ(d, -1, 1, -1) || !v.occ(d, 0, 1, -1) {
                self.put(v.bx - b, v.by + a, BLACK);
            }
        }
        // Top-face edges.
        if !v.occ(d, 0, 0, 1) {
            if !v.occ(d, 0, -1, 0) {
                for k in 0..=b {
                    self.put(v.bx + k, v.by + c + (k >> 1), bevel);
                }
            }
            if !v.occ(d, 1, 0, 0) || v.occ(d, 1, 0, 1) {
                for k in 0..=b {
                    self.put(v.bx + k, v.by + c + b - (k >> 1), BLACK);
                }
            }
            if !v.occ(d, -1, 0, 0) {
                for k in 0..=b {
                    self.put(v.bx - k, v.by + c + (k >> 1), bevel);
                }
            }
            if !v.occ(d, 0, 1, 0) || v.occ(d, 0, 1, 1) {
                for k in 0..=b {
                    self.put(v.bx - k, v.by + c + b - (k >> 1), BLACK);
                }
            }
            if !v.occ(d, 1, 1, 0) {
                self.put(v.bx, v.by + c + b, BLACK);
            }
        }
    }
}
