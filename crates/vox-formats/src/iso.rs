//! `io_iso`: isometric sprite PNG, pixel-exact per REA/Ghidra
//! analysis of the reference exporters (`0x1400954d0` plain draw
//! `0x140095e70`, outline draw `0x140096130`; see
//! `docs/reverse/08-rea-iso2d.md` §1).
//!
//! Basis (pre-flip, y down): `px = (x-y)*B + ox`,
//! `py = (x+y)*A + z*C + oy` with `B = 2*A`, `ox = (DY-1)*B +
//! v*W_view`, `oy = B - 2*A - C`. Canvas (bbox extents `dx,dy,dz`):
//! `W_view = (dx+dy+2)*B + outline`, `H = 1 + 2*B + (dx+dy)*A +
//! dz*C`. Painter order over the pad-1 dense volume is `z` up, `x`
//! down, `y` down; faces are culled by the outward neighbour
//! (`(0,-1,0)`, `(-1,0,0)`, `(0,0,+1)`), the diamond slope is
//! `i>>1`, and the image is flipped vertically once at the end.
//! Background is transparent black; every drawn pixel is opaque
//! (palette alpha is discarded).

use vox_core::Document;

use crate::volumes::{encode_png, VolumesError};

/// ISO export parameters (reference plugin fields, §1.1).
/// `Default` is the shipped `config.txt` configuration.
#[derive(Clone, Copy, Debug)]
pub struct IsoParams {
    /// `size`: vertical step per `(x+y)` (loader clamp 1..=8).
    pub a: i32,
    /// Derived `2*size`: horizontal step per `(x-y)`.
    pub b: i32,
    /// `height`: vertical step per `z` (loader: <=0 -> 1, max 24).
    pub c: i32,
    /// `view`: strip views (loader clamp 1..=4).
    pub views: u32,
    /// `outline`: bevel/black edge overwrites (§1.6).
    pub outline: bool,
    pub top: [f32; 3],
    pub left: [f32; 3],
    pub right: [f32; 3],
    pub bevel: [f32; 3],
}

impl Default for IsoParams {
    fn default() -> Self {
        Self {
            a: 2,
            b: 4,
            c: 4,
            views: 4,
            outline: true,
            top: [1.17, 1.15, 1.25],
            left: [0.37, 0.35, 0.55],
            right: [0.87, 0.85, 0.95],
            bevel: [0.13, 0.13, 0.13],
        }
    }
}

impl IsoParams {
    /// Parameters from the legacy `(size, height_px, views)` triple,
    /// with the shipped-config light factors and outline mode.
    pub fn from_legacy(size: u32, height_px: u32, views: u32) -> Self {
        let a = size.clamp(1, 8) as i32;
        Self {
            a,
            b: 2 * a,
            c: if height_px == 0 {
                1
            } else {
                height_px.min(24) as i32
            },
            views: views.clamp(1, 4),
            ..Self::default()
        }
    }

    /// Canvas `(W, H)` for bbox extents, §1.2.
    pub fn canvas(&self, dx: i32, dy: i32, dz: i32) -> (u32, u32) {
        let w_view = (dx + dy + 2) * self.b + self.outline as i32;
        let h = 1 + 2 * self.b + (dx + dy) * self.a + dz * self.c;
        ((w_view * self.views as i32).max(0) as u32, h.max(0) as u32)
    }

    /// Width of one view strip, §1.2.
    pub fn view_width(&self, dx: i32, dy: i32) -> i32 {
        (dx + dy + 2) * self.b + self.outline as i32
    }
}

fn pack(v: [f32; 3]) -> [u8; 4] {
    // §1.3: clamp(floor(v*255 + 0.5), 0, 255), alpha forced 0xff.
    let ch = |c: f32| (c * 255.0 + 0.5).floor().clamp(0.0, 255.0) as u8;
    [ch(v[0]), ch(v[1]), ch(v[2]), 255]
}

/// Precomputed per-index face colours (§1.3): component-wise
/// multiply for top/left/right, component-wise ADD for bevel.
struct FaceColours {
    top: [[u8; 4]; 256],
    left: [[u8; 4]; 256],
    right: [[u8; 4]; 256],
    bevel: [[u8; 4]; 256],
}

fn face_colours(doc: &Document, p: &IsoParams) -> FaceColours {
    let mut fc = FaceColours {
        top: [[0; 4]; 256],
        left: [[0; 4]; 256],
        right: [[0; 4]; 256],
        bevel: [[0; 4]; 256],
    };
    for i in 0..256usize {
        let c = doc.palette.get(i as u8);
        let n = [
            (c.r as f32 / 255.0).clamp(0.0, 1.0),
            (c.g as f32 / 255.0).clamp(0.0, 1.0),
            (c.b as f32 / 255.0).clamp(0.0, 1.0),
        ];
        let mul = |f: [f32; 3]| pack([n[0] * f[0], n[1] * f[1], n[2] * f[2]]);
        fc.top[i] = mul(p.top);
        fc.left[i] = mul(p.left);
        fc.right[i] = mul(p.right);
        fc.bevel[i] = pack([n[0] + p.bevel[0], n[1] + p.bevel[1], n[2] + p.bevel[2]]);
    }
    fc
}

/// One padded dense volume (bbox + 1 empty layer per side, §1.4).
struct Dense {
    dims: [usize; 3],
    data: Vec<u8>,
}

impl Dense {
    fn build(voxels: &[(i32, i32, i32, u8)], extents: [i32; 3]) -> Self {
        let dims = [
            (extents[0] + 2) as usize,
            (extents[1] + 2) as usize,
            (extents[2] + 2) as usize,
        ];
        let mut data = vec![0u8; dims[0] * dims[1] * dims[2]];
        for &(x, y, z, idx) in voxels {
            let (x, y, z) = ((x + 1) as usize, (y + 1) as usize, (z + 1) as usize);
            data[x + dims[0] * (y + dims[1] * z)] = idx;
        }
        Self { dims, data }
    }

    /// Neighbour lookup. Interior voxels always have their ±1
    /// neighbourhood inside the padded volume; indices are clamped
    /// defensively (the reference relies on the pad instead).
    fn at(&self, x: i32, y: i32, z: i32) -> u8 {
        let (x, y, z) = (
            x.clamp(0, self.dims[0] as i32 - 1) as usize,
            y.clamp(0, self.dims[1] as i32 - 1) as usize,
            z.clamp(0, self.dims[2] as i32 - 1) as usize,
        );
        self.data[x + self.dims[0] * (y + self.dims[1] * z)]
    }

    fn occ(&self, x: i32, y: i32, z: i32, dx: i32, dy: i32, dz: i32) -> bool {
        self.at(x + dx, y + dy, z + dz) != 0
    }
}

/// Per-voxel drawing context (dense coords + base pixel + index).
#[derive(Clone, Copy)]
struct VoxCtx {
    x: i32,
    y: i32,
    z: i32,
    bx: i32,
    by: i32,
    idx: u8,
}

impl VoxCtx {
    fn occ(&self, d: &Dense, dx: i32, dy: i32, dz: i32) -> bool {
        d.occ(self.x, self.y, self.z, dx, dy, dz)
    }
}

const BLACK: [u8; 4] = [0, 0, 0, 255];

struct Painter<'a> {
    buf: &'a mut [[u8; 4]],
    w: i32,
    h: i32,
    p: &'a IsoParams,
    fc: &'a FaceColours,
}

impl Painter<'_> {
    fn put(&mut self, x: i32, y: i32, c: [u8; 4]) {
        if x >= 0 && y >= 0 && x < self.w && y < self.h {
            self.buf[(y * self.w + x) as usize] = c;
        }
    }

    /// Plain face rasterization (§1.5), exact loop transcription.
    fn faces_plain(&mut self, d: &Dense, v: VoxCtx) {
        let (b, c) = (self.p.b, self.p.c);
        if !v.occ(d, 0, -1, 0) {
            for i in 1..=b {
                for j in 0..c {
                    self.put(
                        v.bx + i - 1,
                        v.by + (i >> 1) + j,
                        self.fc.right[v.idx as usize],
                    );
                }
            }
        }
        if !v.occ(d, -1, 0, 0) {
            for i in 1..=b {
                for j in 0..c {
                    self.put(v.bx - i, v.by + (i >> 1) + j, self.fc.left[v.idx as usize]);
                }
            }
        }
        if !v.occ(d, 0, 0, 1) {
            let top = self.fc.top[v.idx as usize];
            for i in 1..=b {
                let k = i >> 1;
                if k <= b - k {
                    for t in k..=(b - k) {
                        self.put(v.bx + i - 1, v.by + c + k + t, top);
                    }
                }
            }
            for i in 1..=b {
                let k = i >> 1;
                if k <= b - k {
                    for t in k..=(b - k) {
                        self.put(v.bx - i, v.by + c + k + t, top);
                    }
                }
            }
        }
    }

    /// Outline face rasterization (§1.6): loops run `i = 0..=B`.
    /// The right/top-right loops use `v.bx + i` (extra east column,
    /// matching the `v.bx+B` black edge writes and the `+outline`
    /// canvas slack); the left loops use `v.bx - i` (extra centre
    /// column). Confidence [M] per the report.
    fn faces_outline(&mut self, d: &Dense, v: VoxCtx) {
        let (b, c) = (self.p.b, self.p.c);
        if !v.occ(d, 0, -1, 0) {
            for i in 0..=b {
                for j in 0..c {
                    self.put(v.bx + i, v.by + (i >> 1) + j, self.fc.right[v.idx as usize]);
                }
            }
        }
        if !v.occ(d, -1, 0, 0) {
            for i in 0..=b {
                for j in 0..c {
                    self.put(v.bx - i, v.by + (i >> 1) + j, self.fc.left[v.idx as usize]);
                }
            }
        }
        if !v.occ(d, 0, 0, 1) {
            let top = self.fc.top[v.idx as usize];
            for i in 0..=b {
                let k = i >> 1;
                if k <= b - k {
                    for t in k..=(b - k) {
                        self.put(v.bx + i, v.by + c + k + t, top);
                    }
                }
            }
            for i in 0..=b {
                let k = i >> 1;
                if k <= b - k {
                    for t in k..=(b - k) {
                        self.put(v.bx - i, v.by + c + k + t, top);
                    }
                }
            }
        }
    }

    /// Bevel/black edge overwrites (§1.6), in the documented order.
    fn outline_edges(&mut self, d: &Dense, v: VoxCtx) {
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
            if v.occ(d, -1, 1, 1) || !v.occ(d, 0, 1, -1) {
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

    fn voxel(&mut self, d: &Dense, v: VoxCtx) {
        if self.p.outline {
            // Skipped unless some outward neighbour is empty (§1.6a).
            if v.occ(d, 0, -1, 0) && v.occ(d, -1, 0, 0) && v.occ(d, 0, 0, 1) {
                return;
            }
            self.faces_outline(d, v);
            self.outline_edges(d, v);
        } else {
            self.faces_plain(d, v);
        }
    }
}

/// Export the first model as an isometric PNG with explicit
/// parameters (the exact counterpart of the reference `io_iso`
/// plugin). Empty models are rejected, as in the reference.
pub fn export_iso_png_ex(doc: &Document, params: &IsoParams) -> Result<Vec<u8>, VolumesError> {
    let model = doc.models.first().ok_or(VolumesError::NoModels)?;
    let voxels: Vec<_> = model.voxels().collect();
    if voxels.is_empty() {
        return Err(VolumesError::EmptyModel);
    }
    let mut lo = [i32::MAX; 3];
    let mut hi = [i32::MIN; 3];
    for v in &voxels {
        lo[0] = lo[0].min(v.x as i32);
        lo[1] = lo[1].min(v.y as i32);
        lo[2] = lo[2].min(v.z as i32);
        hi[0] = hi[0].max(v.x as i32);
        hi[1] = hi[1].max(v.y as i32);
        hi[2] = hi[2].max(v.z as i32);
    }
    // Bbox-normalized sparse list; rotated between views (§1.4).
    let mut sparse: Vec<(i32, i32, i32, u8)> = voxels
        .iter()
        .map(|v| {
            (
                v.x as i32 - lo[0],
                v.y as i32 - lo[1],
                v.z as i32 - lo[2],
                v.index,
            )
        })
        .collect();
    let mut ext = [hi[0] - lo[0] + 1, hi[1] - lo[1] + 1, hi[2] - lo[2] + 1];
    let (w, h) = params.canvas(ext[0], ext[1], ext[2]);
    let view_w = params.view_width(ext[0], ext[1]);
    let fc = face_colours(doc, params);
    let mut buf = vec![[0u8; 4]; (w * h) as usize];
    let oy = params.b - 2 * params.a - params.c;
    {
        let mut painter = Painter {
            buf: &mut buf,
            w: w as i32,
            h: h as i32,
            p: params,
            fc: &fc,
        };
        for view in 0..params.views {
            let dense = Dense::build(&sparse, ext);
            let ox = (dense.dims[1] as i32 - 1) * params.b + view as i32 * view_w;
            for z in 1..=(dense.dims[2] as i32 - 2) {
                for x in (1..=(dense.dims[0] as i32 - 2)).rev() {
                    for y in (1..=(dense.dims[1] as i32 - 2)).rev() {
                        let idx = dense.at(x, y, z);
                        if idx == 0 {
                            continue;
                        }
                        let bx = (x - y) * params.b + ox;
                        let by = (x + y) * params.a + z * params.c + oy;
                        painter.voxel(
                            &dense,
                            VoxCtx {
                                x,
                                y,
                                z,
                                bx,
                                by,
                                idx,
                            },
                        );
                    }
                }
            }
            // Rotate the sparse model: (x,y,z) -> (SY-1-y, x, z).
            if view + 1 < params.views {
                let sy = ext[1];
                for s in sparse.iter_mut() {
                    *s = (sy - 1 - s.1, s.0, s.2, s.3);
                }
                ext = [ext[1], ext[0], ext[2]];
            }
        }
    }
    // Final vertical flip (§1.4).
    let mut img = image::RgbaImage::new(w, h);
    for y in 0..h {
        for x in 0..w {
            img.put_pixel(x, y, image::Rgba(buf[((h - 1 - y) * w + x) as usize]));
        }
    }
    encode_png(img)
}

/// Legacy signature: `(size, height_px, views)` with shipped-config
/// factors and outline mode. Prefer [`export_iso_png_ex`].
pub fn export_iso_png(
    doc: &Document,
    size: u32,
    height_px: u32,
    views: u32,
) -> Result<Vec<u8>, VolumesError> {
    export_iso_png_ex(doc, &IsoParams::from_legacy(size, height_px, views))
}

#[cfg(test)]
mod tests {
    use super::*;
    use vox_core::{Model, Rgba};

    fn decode(png: &[u8]) -> image::RgbaImage {
        image::load_from_memory(png).unwrap().to_rgba8()
    }

    fn single() -> Document {
        let mut doc = Document::default();
        let mut m = Model::new([1, 1, 1]).unwrap();
        m.set(0, 0, 0, 2).unwrap();
        doc.models.push(m);
        // Alpha 0 on purpose: iso pixels must still be opaque (§1.3).
        doc.palette.set(2, Rgba::new(100, 100, 100, 0));
        doc
    }

    #[test]
    fn canvas_formula_single_voxel_and_bbox() {
        // 1 voxel, shipped config: 17x17 per view (§6 of the report).
        let p1 = IsoParams {
            views: 1,
            outline: true,
            ..Default::default()
        };
        assert_eq!(p1.canvas(1, 1, 1), (17, 17));
        assert_eq!(IsoParams::default().canvas(1, 1, 1), (68, 17));
        // 3x3x3 bbox, 4 views: 132x33 (report §6 first row).
        assert_eq!(IsoParams::default().canvas(3, 3, 3), (132, 33));
    }

    #[test]
    fn plain_faces_exact_colours_and_flip() {
        let doc = single();
        let params = IsoParams {
            views: 1,
            outline: false,
            ..Default::default()
        };
        let img = decode(&export_iso_png_ex(&doc, &params).unwrap());
        assert_eq!(img.dimensions(), (16, 17), "W without outline slack");
        // Dense voxel (1,1,1): bx=8, by=4 pre-flip; final y = 16-py.
        // Top bottom tip (8,12) -> (8,4), top factors x100.
        assert_eq!(img.get_pixel(8, 4).0, [117, 115, 125, 255]);
        // Left face pixel (7,4) -> (7,12).
        assert_eq!(img.get_pixel(7, 12).0, [37, 35, 55, 255]);
        // Right face pixel (8,4) pre-flip -> (8,12).
        assert_eq!(img.get_pixel(8, 12).0, [87, 85, 95, 255]);
        // Background stays transparent black.
        assert_eq!(img.get_pixel(0, 0).0, [0, 0, 0, 0]);
        assert_eq!(img.get_pixel(15, 16).0, [0, 0, 0, 0]);
    }

    #[test]
    fn outline_mode_paints_black_and_bevel() {
        let doc = single();
        let params = IsoParams {
            views: 1,
            ..Default::default()
        };
        let img = decode(&export_iso_png_ex(&doc, &params).unwrap());
        assert_eq!(img.dimensions(), (17, 17));
        // Bottom tip of the top face (8,12 pre-flip) is overwritten
        // black by the top-edge rule -> final (8,4).
        assert_eq!(img.get_pixel(8, 4).0, [0, 0, 0, 255]);
        // Centre bevel line below the black top-edge overwrite:
        // pre-flip (8,5) -> final (8,11); pack(n + bevel) with
        // n = 100/255 and bevel 0.13 gives 133 per channel.
        assert_eq!(img.get_pixel(8, 11).0, [133, 133, 133, 255]);
        // Pre-flip (8,4) itself becomes the k=0 black top edge.
        assert_eq!(img.get_pixel(8, 12).0, [0, 0, 0, 255]);
    }

    #[test]
    fn views_strip_and_canvas_from_bbox() {
        let mut doc = Document::default();
        let mut m = Model::new([3, 2, 2]).unwrap();
        m.set(0, 0, 0, 2).unwrap();
        m.set(2, 1, 1, 2).unwrap();
        doc.models.push(m);
        doc.palette.set(2, Rgba::new(200, 50, 10, 255));
        let img = decode(&export_iso_png(&doc, 2, 4, 4).unwrap());
        // bbox 3x2x2: W_view=(3+2+2)*4+1=29, total 116; H=1+8+5*2+2*4=27.
        assert_eq!(img.dimensions(), (116, 27));
    }

    #[test]
    fn empty_model_rejected() {
        let mut doc = Document::default();
        doc.models.push(Model::new([1, 1, 1]).unwrap());
        assert!(matches!(
            export_iso_png_ex(&doc, &IsoParams::default()),
            Err(VolumesError::EmptyModel)
        ));
    }
}
