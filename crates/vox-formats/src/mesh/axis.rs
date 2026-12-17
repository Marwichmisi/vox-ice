//! Axis permutation + signs for mesh export (reference `axis`
//! key). Extracted from mesh.rs; behaviour unchanged.

/// Axis permutation + signs for mesh export (reference `axis`
/// key: up to three axis letters X/Y/Z, each with an optional
/// `-`/`+` prefix, e.g. `XZ-Y`). Improper maps (det < 0) flip
/// face winding, XORed with the `cw` option like the reference.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AxisMap {
    pub perm: [usize; 3],
    pub sign: [i32; 3],
}

impl AxisMap {
    /// Identity (`XYZ`).
    pub fn xyz() -> Self {
        Self {
            perm: [0, 1, 2],
            sign: [1, 1, 1],
        }
    }

    /// Y-up (`XZ-Y`): the historical `y_up` mapping.
    pub fn xz_y() -> Self {
        Self {
            perm: [0, 2, 1],
            sign: [1, 1, -1],
        }
    }

    /// Parse the reference axis syntax (`XZ-Y`, `xyz`, `-ZXY`...).
    /// Exactly three distinct axis letters are required.
    pub fn parse(s: &str) -> Option<Self> {
        let mut perm = [usize::MAX; 3];
        let mut sign = [1i32; 3];
        let mut out = 0usize;
        let mut cur_sign = 1i32;
        for c in s.chars() {
            match c {
                '-' => cur_sign = -1,
                '+' => cur_sign = 1,
                _ => {
                    let idx = match c.to_ascii_uppercase() {
                        'X' => 0,
                        'Y' => 1,
                        'Z' => 2,
                        _ => return None,
                    };
                    if out >= 3 || perm.contains(&idx) {
                        return None;
                    }
                    perm[out] = idx;
                    sign[out] = cur_sign;
                    out += 1;
                    cur_sign = 1;
                }
            }
        }
        if out != 3 {
            return None;
        }
        Some(Self { perm, sign })
    }

    /// True when the map reverses handedness (det < 0).
    pub fn is_improper(&self) -> bool {
        let mut inversions = 0u32;
        for i in 0..3 {
            for j in i + 1..3 {
                if self.perm[i] > self.perm[j] {
                    inversions += 1;
                }
            }
        }
        let perm_sign = if inversions.is_multiple_of(2) { 1 } else { -1 };
        let sign_prod = self.sign[0] * self.sign[1] * self.sign[2];
        perm_sign * sign_prod < 0
    }

    pub fn apply_i32(self, p: [i32; 3]) -> [i32; 3] {
        [
            self.sign[0] * p[self.perm[0]],
            self.sign[1] * p[self.perm[1]],
            self.sign[2] * p[self.perm[2]],
        ]
    }

    pub fn apply_f32(self, p: [f32; 3]) -> [f32; 3] {
        [
            self.sign[0] as f32 * p[self.perm[0]],
            self.sign[1] as f32 * p[self.perm[1]],
            self.sign[2] as f32 * p[self.perm[2]],
        ]
    }
}
