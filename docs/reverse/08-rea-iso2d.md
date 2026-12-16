# REA/Ghidra 12.2 — ISO / 2D rasterizers, MC subdivision, OIDN interface, `io_*` defaults

Target (read-only, never executed): `MagicaVoxel-0.99.7.1-win64/MagicaVoxel.exe`,
SHA-256 `cfdf78ad4695912e1635b98c762f8793334c554e9b2e6bb7d1f8ec3af3ac69af` (PE32+ x86-64,
ImageBase `0x140000000`). Prior session overview: Evidence `ev_4b06f6e9…`
(6 409 procedures, 4 750 strings). This session re-opened the same target;
all addresses below are VA in that image. Companion: `07-rea-formats.md`
(ACT/XRAW/QB/SLAB/MC tables) — MC corner/table layout from §07 is reused and
re-verified here, not re-derived.

Method: string/xref traces (`io_iso` @ `0x140314ffc`, `io_2d` @ `0x140314fec`,
`io_mc` @ `0x1403154b0`, `io_obj` @ `0x140315300`, `intel_oidn` @ `0x1403170c0`)
→ plugin factories → vtable slot `+0x10` (`exportModel`, layout per §07) →
decompile + assembly cross-check of every call site quoted. Sample sizes in
§6 were computed by a local read-only `.vox` parser from the shipped
`vox/*.vox` samples (no reference PNG/PLY outputs ship in the bundle, so
sizes are formula predictions, not diffs against reference output).

Confidence notation: **[H]** direct decompile/assembly, **[M]** reconstructed
from decompile with one ambiguous step noted, **[U]** unverifiable from the
binary alone.

---

## 0. Plugin map (how the exporters were located)

Plugin registrar `FUN_1400a20e0` (Evidence
`ev_333b9bda2f961eadf8f42a38f4011fbd7158fa6fbd11d4ccea9ef80d97df90ee`) registers
0x68-byte descriptors `{ext, category, display_name, factory}`; factories:

| Plugin | Factory | Object size | Vtable | `exportModel` (`+0x10`) | Config loader |
|---|---|---|---|---|---|
| Iso | `0x1400968e0` | `0xb0` | `0x1402ff200` | **`0x1400954d0`** | `0x140095010` |
| 2D | `0x140094f30` | `0x78` | `0x1403012f0` | **`0x140094df0`** | `0x140094ad0` |
| MC | `0x1400a2000` | `0x158` | `0x140301830` | **`0x14009f440`** | base `0x14009ac90` (`io_mc`) |
| OBJ | `0x14009f350` | `0x130` | — | — | base `0x14009ac90` (`io_obj`) |
| PLY | `0x14009bb80` | `0x130` | `0x1402ffce0` | `0x14009b6f0` (voxel-face PLY, **not** MC) | base (`io_ply` @ `0x140315174`) |
| Cube | `0x14009c680` | `0x130` | — | — | base (`io_cube`) |
| PCL (points) | `0x14009bfe0` | `0x130` | — | — | base (`io_point`) |

Vtable slots read with `read_bytes` (Iso `ev_cb5f21e1…`, 2D
`ev_2430173b…`, MC `ev_d54f8b71…`, PLY `ev_b065866c…`): slot `+0x00` =
dtor/scalar-deleting, `+0x08` = `importModel` (stub `0x14001c220` for
Iso/2D/MC), **`+0x10` = `exportModel`** as above, `+0x18/+0x20` = palette
stubs. Factories set hard-coded defaults, then call the loader, which
re-reads `<workspace>/config.txt` and overrides per-key present. **Code
defaults and shipped `config.txt` values differ** — both are tabled in §5.

Both image exporters share: build an RGBA8 image zero-filled
(`0x00000000` = transparent black), draw, flip rows vertically
(row-swap loop calling `0x140227a24`), then PNG-save via
`FUN_14000af20(path, image)` returning success byte. PNG encoder internals
were not analysed **[U]** — pixel data below is exact, file bytes are not
claimed.

Exporter signature (all plugins): `bool exportModel(this, path, ?, model)`
where `model` is the sparse model struct `{dims[3] @+0, count @+0x10,
palette_u32* @+0x18, voxel_words* @+0x20}`; each voxel word is 4 bytes
`[x, y, z, color_index]`.

---

## 1. ISO export (isometric sprite PNG)

Evidence: exporter `ev_0a582364…` (`0x1400954d0`), assembly cross-check
`ev_4bbed5a5…`, plain draw `ev_849eef2a…` (`0x140095e70`), outline draw
`ev_ea65b283…` (`0x140096130`), loader `ev_70a0ae1d…`, ctor assembly
`ev_ec78dd6e…`, dense builder `ev_a9d7b1f3…` (`0x1400583b0`), rotate
`ev_57e6698f…` (`0x140054e40`), colour conversion `ev_aecc4173…`
(`0x140007720`).

### 1.1 Fields and basis **[H]**

Plugin fields (offsets used verbatim in the drawing helpers):

| Offset | Name here | Config key | Ctor default | Meaning |
|---|---|---|---|---|
| `+0x68` | `A` | `size` | `3` | vertical step per (x+y) |
| `+0x6c` | `B` | derived `2*size` | `6` | horizontal step per (x−y) |
| `+0x70` | `C` | `height` | `6` | vertical step per z; side-face height |
| `+0x74` | `top[3]` | `top` | `(1.1, 1.1, 1.1)` | top-face light factors |
| `+0x80` | `left[3]` | `left` | `(0.3, 0.3, 0.4)` | left-face factors |
| `+0x8c` | `right[3]` | `right` | `(0.8, 0.8, 0.8)` | right-face factors |
| `+0x98` | `bevel[3]` | `bevel` | `(0.12, 0.12, 0.12)` | additive bevel highlight |
| `+0xa4` | `views` | `view` | `4` | 1..4 views |
| `+0xa8` | `outline` | `outline` | `1` | 0/1 |

Projection of a voxel corner in the (padded, rotated) dense volume —
buffer coordinates, y down, **before** the final row flip **[H]**:

```text
px = (x - y) * B + ox
py = (x + y) * A + z * C + oy
basis:  X -> (+B, +A)   Y -> (-B, +A)   Z -> (0, +C)
ox(view v) = (DY_rot_padded - 1) * B + v * W_view
oy         = B - 2*A - C
```

`DY_rot_padded = bbox_y_extent + 2` (dense builder pads by 1 on every side,
§1.4). Note the face loops use `i >> 1` for the diamond slope, **not** `A`:
the 2:1 slope is hard-wired to `B/2`; if `B != 2*A` (only possible when the
`height`/`size` keys are partially edited) the tiles still slope at `B/2`
while voxel spacing uses `A`.

### 1.2 Canvas size **[H]** (assembly `0x14009593e`–`0x1400959f0`)

Computed from the *bounding box of the sparse voxel list* (min/max of
`x,y,z` bytes; max tracked as `coord+1`, so extents `dx,dy,dz ≥ 1`):

```text
W_view  = (dx + dy + 2) * B + outline_flag        // outline_flag ∈ {0,1}
W_total = W_view * views
H       = 1 + 2*B + (dx + dy) * A + dz * C
```

Degenerate input (no voxels, or any `max ≤ min`): exporter returns `0`
and writes nothing (cleanup path `LAB_140095dbc`).

### 1.3 Colour precomputation **[H]**

For each palette index `i ∈ 0..256` (palette RGB bytes from
`param4+0x60`, alpha ignored), with `n = clamp01(byte/255)` per channel:

```text
top_px[i]   = pack(n * top)        // component-wise multiply
left_px[i]  = pack(n * left)
right_px[i] = pack(n * right)
bevel_px[i] = pack(n + bevel)      // component-wise ADD, then pack
pack(v) channel = clamp(floor(v_c * 255 + 0.5), 0, 255);  alpha = 0xff
```

(`FUN_140007720`.) Palette alpha is **discarded**; every drawn ISO pixel is
opaque. Background is the zero-filled buffer: transparent black `(0,0,0,0)`.

### 1.4 Per-view pipeline and painter algorithm **[H]**

```text
model_copy = copy(sparse model)                    // FUN_1400545d0
for v in 0..views:
    dense = build_padded_dense(model_copy, pad=1)  // FUN_1400583b0:
        // dims = bbox_extent + 2 per axis; index = x + DX*(y + DY*z)
        // voxel placed at (coord - bbox_min + 1); border = 0
    for z in 1..=(DZ-2):            // ascending z = back/bottom first
      for x in (DX-2)..=1:          // descending x
        for y in (DY-2)..=1:        // descending y
          idx = dense[x][y][z]; if idx == 0: continue
          draw_voxel(x, y, z, px, py, palette_arrays[idx], outline?)
    rotate_z_90(model_copy)         // (x,y,z) -> (SY-1-y, x, z); dims swap x/y
```

Painter order is lexicographic **z↑, then x↓, then y↓** per view — not a
sort by `x+y`. (Front direction is `(−x,−y,+z)`: the two visible side faces
are those whose outward neighbour at `(0,−1,0)` resp. `(−1,0,0)` is empty,
and the top face needs `(0,0,+1)` empty — §1.5.) Between views the sparse
model itself is rotated (`0x140054e40`, `param3=1`, axis 2):
`(x,y,z) → (SY−1−y, x, z)`, `SX↔SY`. Views are laid left→right in one strip
of width `W_view` each; the image is flipped vertically once at the end.

### 1.5 Face rasterization and hidden-voxel culling **[H]**

Base pixel `(bx,by)` from §1.1. No bounds checking — the canvas formula
guarantees in-bounds writes. Faces are drawn in this order per voxel:
right, left, top. A face is drawn iff the neighbour voxel in its outward
normal direction is empty (`dense == 0`); the padded border makes the
±1 neighbourhood always addressable.

```rust
// RIGHT face (normal (0,-1,0), colour right_px) — culled iff dense[x][y-1][z] != 0
if dense(x, y-1, z) == 0 {
    for i in 1..=B { for j in 0..C {
        put(bx + i - 1, by + (i >> 1) + j, right_color) } }
}
// LEFT face (normal (-1,0,0), colour left_px) — culled iff dense[x-1][y][z] != 0
if dense(x-1, y, z) == 0 {
    for i in 1..=B { for j in 0..C {
        put(bx - i,     by + (i >> 1) + j, left_color) } }
}
// TOP face (normal (0,0,+1), colour top_px) — culled iff dense[x][y][z+1] != 0
if dense(x, y, z+1) == 0 {
    for i in 1..=B { let k = i >> 1;
        if k <= B - k { for t in k..=(B-k) {
            put(bx + i - 1, by + C + k + t, top_color) } } }
    for i in 1..=B { let k = i >> 1;
        if k <= B - k { for t in k..=(B-k) {
            put(bx - i,     by + C + k + t, top_color) } } }
}
```

Exact asymmetries to replicate: right face includes the centre column
(`bx+i-1`, i=1 → `bx`), left face excludes it (`bx-i`); total tile width is
`2B` pixels spanning `bx-B .. bx+B-1`. A voxel whose three outward
neighbours `(0,−1,0)`, `(−1,0,0)`, `(0,0,+1)` are all occupied draws
**nothing at all** (fully occluded from this view).

### 1.6 Outline mode (`0x140096130`) **[M]**

Same faces/culling, but: (a) the whole voxel is skipped unless at least one
of the three outward neighbours is empty (same net effect as per-face
culling); (b) face loops run `i = 0..=B` (extra centre column vs §1.5);
(c) after the faces, bevel/black edge pixels overwrite. Colours:
`*param9 = bevel_px[idx]`, `*param10 = 0xff000000` (opaque black).
Neighbour offsets are `(dx,dy,dz)` in rotated dense space. Order of
overwrites (later wins):

```text
// centre vertical bevel line
if dense(0,-1,0)==0 && dense(-1,0,0)==0:
    for k in 0..C: put(bx, by+k, bevel)
// top-of-tile black triple
if dense(-1,-1,-1)!=0:
    put(bx-1,by,black); put(bx,by,black); put(bx+1,by,black)
// right-face edges, if dense(0,-1,0)==0:
if dense(+1,0,0)==0 || dense(+1,-1,0)!=0:
    for k in 0..C: put(bx+B, by+A+k, black)
if dense(0,0,-1)==0 || dense(0,-1,-1)!=0:
    for k in 0..=B: put(bx+k, by+(k>>1), black)
if dense(+1,-1,-1)!=0 || dense(+1,0,-1)==0:
    put(bx+B, by+A, black)
// left-face edges, if dense(-1,0,0)==0: (mirror)
if dense(0,+1,0)==0 || dense(-1,+1,0)!=0:
    for k in 0..C: put(bx-B, by+A+k, black)
if dense(0,0,-1)==0 || dense(-1,-1,0)!=0:
    for k in 0..=B: put(bx-k, by+(k>>1), black)
if dense(-1,+1,+1)!=0 || dense(0,+1,-1)==0:
    put(bx-B, by+A, black)
// top-face edges, if dense(0,0,+1)==0:
if dense(0,-1,0)==0:
    for k in 0..=B: put(bx+k, by+C+(k>>1), bevel)
if dense(+1,0,0)==0 || dense(+1,0,+1)!=0:
    for k in 0..=B: put(bx+k, by+C+B-(k>>1), black)
if dense(-1,0,0)==0:
    for k in 0..=B: put(bx-k, by+C+(k>>1), bevel)
if dense(0,+1,0)==0 || dense(0,+1,+1)!=0:
    for k in 0..=B: put(bx-k, by+C+B-(k>>1), black)
if dense(+1,+1,0)==0:
    put(bx, by+C+B, black)
```

Confidence **[M]**: neighbour mapping was traced variable-by-variable
(`cVar2..cVar19` in the decompile); the two conditions mixing
`dense(+1,-1,-1)/dense(+1,0,-1)` and `dense(-1,+1,+1)/dense(0,+1,-1)` are
the least certain (Ghidra reuses the same scratch registers there).

---

## 2. 2D export (side/orthographic sprite PNG)

Evidence: exporter `ev_631db97c…` (`0x140094df0`, a thin wrapper), core
`ev_3020d8f5…` (`0x14006a9b0`), core assembly `ev_a2cc78dd…`, loader
`ev_f5cf1af1…`, ctor assembly `ev_863ae9dd…`.

Exporter: calls core with `(model, image, size@+0x68, shadow@+0x6c,
outline@+0x70)`; on success flips rows vertically and PNG-saves. Fields:
`size` ctor `16`, loader clamp `1..32` (values `≤0` → `1`); `shadow` ctor
`1`; `outline` ctor `0` (both parsed as plain ints, tested `!= 0`).

### 2.1 Projection **[H]**

Front orthographic projection collapsing the **y axis**:

```text
image W = SX * size,  H = SZ * size        // full SIZE dims, NOT bbox
for voxel (x, y, z, idx) in list order:
    depth_key = 256 - y
    cell = z * SX + x
    if depth_grid[cell] < depth_key {           // strict <: first wins ties
        depth_grid[cell] = depth_key
        px_buffer[(z * W + x) * size] = palette_u32[idx]   // block origin only
    }
// block expansion: every pixel copies its block-origin pixel
for (px, py): px_buffer[py*W+px] = px_buffer[(py - py%size)*W + (px - px%size)]
```

So the viewer is at **−y** (smallest y wins), x right, z down in the
pre-flip buffer; after the exporter's row flip, final PNG top row = `z = SZ-1`.
Empty cells stay `0x00000000` (transparent). Voxel pixels initially copy the
palette u32 **verbatim including alpha**; shadow/outline passes then force
alpha `0xff` on the pixels they touch. Empty model (`count < 1`) → return 0,
no file.

### 2.2 Shadow pass (`shadow != 0`) **[M–H]**

Depth grid `D[cell] = 256 − y_front` (0 = empty). For each pixel whose voxel
cell has `D0 = D[vx][vz] != 0`, with `fx = (px % size)/size`,
`fy = (py % size)/size` (pre-flip rows), define neighbour booleans with
**edge-replicated (clamped) indices**
`b(dx,dz) = (D[clamp(vx+dx,0,SX-1)][clamp(vz+dz,0,SZ-1)] <= D0) ? 1 : 0`
(`b=1` ⇔ neighbour is not closer to the viewer than the centre):

```text
C00 = 1 + b(-1,0) + b(0,-1) + b(-1,-1)     // corner (vx-1, vz-1)
C10 = 1 + b(+1,0) + b(0,-1) + b(+1,-1)
C01 = 1 + b(-1,0) + b(0,+1) + b(-1,+1)
C11 = 1 + b(+1,0) + b(0,+1) + b(+1,+1)
interp = lerp( lerp(C00, C10, fx), lerp(C01, C11, fx), fy )
shade  = interp * 0.25 * 55.0              // f32, evaluated left-to-right
for c in {R, G, B}:  c' = clamp( floor((c - 55) as f32 + shade), 0, 255 )
alpha = 0xff
```

Flat areas (`interp = 4`) are unchanged (`c−55+55 = c`); a neighbour-occlusion
step darkens by multiples of `55/4 = 13.75` per missing rank, max −55.
Confidence **[M–H]**: the count/interpolation/channel algebra is direct from
decompile + assembly (`0x14006ae80`–`0x14006af44`, `MULSS` by `0.25` then
`55.0`, `floorf` call `0x140256d88`); the assignment of which boolean feeds
which corner was recovered from the shared scratch slots in assembly
(`[-0x5d]` shared by C00/C10 = `b(0,-1)`, `[-0x49]` by C10/C11 = `b(+1,0)`,
`[-0x4d]` by C00/C01 = `b(-1,0)`, `[-0x51]` by C01/C11 = `b(0,+1)`), which
uniquely determines the table above.

### 2.3 Outline pass (`outline != 0`, runs after shadow) **[H]**

Per pixel with `D0 != 0`: write opaque black `0xff000000` iff

```text
px==0 || px==W-1 || py==0 || py==H-1                      (image border), or
any of the 8 neighbour cells (vx±1, vz±1 incl. diagonals) has depth == 0, or
D0 < D[any of those 8 neighbours]                          (centre not frontmost)
```

Note the test is per neighbour *cell*, not per pixel — whole blocks at a
depth cliff go black. Edge replication is only via the image-border clause
(neighbour cells outside the grid are reads of the clamped index in the
assembly's `getDepth` pattern; the border clause fires first for block-edge
pixels, so the distinction is unobservable).

---

## 3. MC export (`io_mc`, marching-cubes → PLY) — colour subdivision

Evidence: exporter `ev_190b8497…` (`0x14009f440`), cell loop `ev_59c3e4df…`
(`0x14009f8f0`), polygonizer `ev_a684e0bb…` (`0x14009faf0`), emitters n=3
`ev_a64c3aed…`, n=4 `ev_74843457…`, n=5 `ev_a3934553…`, n=6 `ev_2ef7247c…`,
vertex emit `ev_64eb2adc…`, quad `ev_94079de7…`, fan helper `ev_807bdab7…`,
transform setup `ev_331b6c44…`.

Vocabulary note: `.mc` here is the **file format** (folder `mc`, display
name “Marching Cubes”, PLY content) from §07 — not the renderer's
marching-cubes display mode. Table/corner layout is §07's (verified again
in `0x14009faf0`): case index bit *k* ⇔ corner byte *k* ≠ 0, corners
`(0,0,0)(1,0,0)(0,1,0)(1,1,0)(0,0,1)(1,0,1)(0,1,1)(1,1,1)`; triangulation
table VA `0x1402c6b90`, row = 32 u32, groups `(count n, edge ids…)`
terminated by 0. Dense volume is the padded bbox volume of §1.4
(`0x1400583b0` with pad 1); cells iterate z, then y, then x over
`dims−1` per axis. **No interpolation**: vertices sit at edge midpoints.

### 3.1 Polygon construction and vertex colour — prior finding CONFIRMED **[H]**

For each table group of `n` edges (in table order), `0x14009faf0` builds
polygon vertices (cell-local, each component ∈ {0, ½, 1}):

```text
for k, e in enumerate(edges):
    (a, b) = EDGE_PAIRS[e]                 // table @0x1402fd610, 12×(i32,i32)
    pos[k] = 0.5 * EDGE_SUMS[e]            // table @0x14035f920, 12×3 i32:
                                           //   corner_a + corner_b coords
    col[k] = wrapping_add(corner_byte[a], corner_byte[b])   // u8 sum mod 256
```

The colour rule is exactly the documented upstream bug: `col[k]` is the
**wrapping u8 sum of the two corner colour indices** (decompile:
`*pcVar14 = cVar1 + param_2[pair1]` with `char` operands; the palette entry
`palette[col[k]]` is taken at emit time). It is *not* an average, and an
edge between corner indices 200 and 100 yields index 44. At emit time
(`0x14009fd80`) the vertex world position is
`M · (cell_coord + pos) + t` (axis perm/sign/scale/pivot matrix built by
`0x14009b2c0` from `io_mc` fields) and the colour written is
`palette_u32[col[k]]`'s RGB bytes. For identity axis `XYZ`, scale `s`:
`world = (dense_pos − 1 + bbox_min) * s` component-wise.

### 3.2 Subdivision rule (the approximation in Vox Ice, now exact) **[H, with §3.4 caveats]**

Dispatch is purely by polygon size `n` — there is **no threshold on colour
distance**; subdivision is driven by equality of the §3.1 vertex colours.
Let `eq[i] = (col[i] == col[(i+1) mod n])`, mask bits LSB-first.

**Monochromatic** (`mask == (1<<n)−1`): fan-triangulate with the single
colour `col[0]` (vertices duplicated per triangle, soup):

- n=3: `(v0, v1, v2)`.
- n=4: quad helper `0x14009ff00`: `(v0,v1,v2), (v0,v2,v3)`.
- n=5: emit `(v0, v1, v4)`, then triangulate quad `(v1,v2,v3,v4)` with
  diagonal chosen by helper `0x1400a0dd0` (see §3.4).
- n=6: two `0x1400a0dd0` quad calls on rotated vertex quadruples
  (total 4 triangles); the rotation is selected by the `0.001` tests in
  §3.4.

**Multi-colour**: fan around an interior point `C`, splitting every
bichromatic edge at its midpoint `m(i) = (v[i]+v[i+1])·½`:

```text
for i in 0..n:
    if col[i] != col[i+1]:   // bichromatic edge: TWO triangles, each monochromatic
        emit(C, v[i], m(i))        colour col[i]
        emit(C, m(i), v[i+1])      colour col[i+1]
    else:                    // monochromatic edge: ONE triangle
        emit(C, v[i], v[i+1])      colour col[i]
```

Every emitted vertex carries its triangle's colour — the centroid/centre
and midpoints are **re-emitted per triangle with different colour bytes**
(soup), never interpolated. Interior point `C` per `n` **[H]**:

| n | Apex `C` (cell-local) |
|---|---|
| 3 | polygon centroid `(v0+v1+v2)/3` |
| 4 | polygon centroid `(v0+v1+v2+v3)/4` — **except** alternating masks `0b0101`/`0b1010`, see below |
| 5 | see §3.3 |
| 6 | cell centre `(½, ½, ½)` |

**n=4 alternating masks** (`mask == 5` or `mask == 10`, i.e. colours
`a b a b`): no centroid; the quad is split into two monochromatic quads via
`0x14009ff00`, joined along the segment between midpoints of opposite
edges. For `mask==5` (`col0==col1`, `col2==col3`, `col0≠col2`): quad A =
`(v0, v1, mid(v2,v3), mid(v3,v0))` colour `col0`, quad B =
`(mid(v3,v0)?…)` — precisely, helper calls in `0x1400a0800` pass
`(v0, v1, m23, m30)` with `col[0]`… the two quads emitted are
`(p0=v0, p1=v1, p2=m(v2,v3), p3=m(v3,v0))` and
`(p0=m(v2,v3)…)` — implementers should mirror the two `0x14009ff00` arg
lists in `ev_74843457…` (mask 5: `(param_2, param_2+3, &mid23, &mid30)`
col `c0`, then `(pfVar1, pfVar2, &mid30, &mid23)` col `param_3[2]`;
mask 10 symmetric). **[M]** for the exact endpoint pairing of the second
quad (stack-arg truncation in decompile); the split geometry (segment
joining midpoints of opposite edges, both quads monochromatic) is **[H]**.

### 3.3 n=5 multi-colour apex **[M]**

`0x1400a0f70` unrolls the fan. Edges `(v4→v0)` and `(v0→v1)` are fanned
around `mid(v1, v4)` (the midpoint of the polygon diagonal closing the
ear at `v0`); the remaining chain `v1→v2→v3→v4` is fanned around the cell
centre `(½,½,½)`. A guard compares `v1+v4` against `(1,1,1)` componentwise:
if every `|v1+v4 − 1| ≤ 1e-06` the second (equivalent) code path is taken
where `mid(v1,v4) ≡ (½,½,½)` and the whole pentagon uses the centre. So in
exact arithmetic: ear triangles use apex `mid(v1,v4)`, chain triangles use
`(½,½,½)`, with the §3.2 split rule per edge. The 1e-06 test is a
degeneracy guard, not a colour threshold.

### 3.4 Thresholds and the mono fan helper **[M]**

Constants appearing in the emitters (all **geometry** guards, never colour):

- n=3 multi: normal centroid fan iff `|(v1−v0)·(v2−v0)| ≥ 0.001`
  (dot product, computed as sum of component products). Otherwise a
  degenerate fallback fans around edge midpoints
  (`mid(v1,v2)` etc.) in a fixed order — replicate from `ev_a64c3aed…`
  else-branch if pixel-exact degenerate cases matter. **[M]**
- n=5 multi: `1e-06` component test of §3.3.
- n=6 mono: if any component of `(v1+v4) − (v0+v3)` has `|·| > 0.001`, the
  straightforward two-quad fan is used; else the vertex order is rotated
  according to `0.001 ≤ |v2_z − v1_z|` / `|v3_z − v2_z|` tests (only the z
  components are tested in the decompiled path) before the same two calls.
- `0x1400a0dd0` (mono quad/pentagon fan): chooses between the two diagonals
  of its quad by comparing absolute component differences of opposite
  edges (`|Δx|,|Δy|,|Δz|` of `(p4−p3)` vs `(p6−p5)`, same pattern as a
  “shortest diagonal” heuristic), then calls `0x14009ff00`. Its full
  parameter list extends past Ghidra's 6-arg signature (stack args carry
  the remaining polygon points), so the exact point order for n=5/n=6 mono
  fans should be taken from the call sites in `ev_a3934553…` /
  `ev_2ef7247c…` rather than from this helper alone. **[M]**

Emit/count plumbing **[H]**: two passes over all cells. Pass 1
(`*(this+0x13c) = 1`) only increments the vertex counter `*(this+0x140)`
per emitted vertex. Header written from the counter:
`element vertex %d` = counter, `element face %d` = counter/3, with literal
lines `ply / format ascii 1.0 / comment : <model name> / comment :
MagicaVoxel @ Ephtracy / property float x|y|z / property uchar
red|green|blue / property list uchar int vertex_index / end_header`.
Pass 2 (`*(this+0x13c) = 0`) re-runs the identical subdivision emitting
`"%g %g %g %d %d %d\n"` per vertex. Faces are then written by the exporter
loop over sequential triples `(i, i+1, i+2)`: if effective-CW
(`*(this+0x104)`, computed in `0x14009b2c0` as
`(det(axis_matrix) >> 31) XOR cw_config`) is 0 the line is
`3 {i+2} {i+1} {i}`, else `3 {i} {i+1} {i+2}`. (For default `XYZ`, cw=0:
faces are emitted reversed relative to soup order.)

**Net effect vs current Vox Ice `mc.rs`**: single-colour cells already match.
Multi-colour cells differ exactly as §3.2: insert midpoint+centroid/centre
vertices per bichromatic edge (2 triangles instead of 1 fan triangle) and
use the alternating-quad split for n=4 masks 5/10. Vertex colours of the
original polygon vertices remain the wrapping corner-index sums of §3.1.

---

## 4. OIDN denoise plugin — interface facts only

Evidence: loader `ev_6c74b039…` (`0x1400eb3a0`), LoadLibrary wrapper
`ev_c06495bb…` (`0x14001e1e0`), manual run `ev_71ab1a5e…` (`0x1400d9030`) +
assembly `ev_63ff2e04…`, auto run `ev_795a07a8…` (`0x1400eb720`) + assembly
`ev_a16dd4e9…`, task init `ev_5d2b30fa…` / `ev_b4187f39…`, command wrapper
`ev_d78ed021…` (`0x1400d8860`, `MV_CMD_Denoiser::execute`), auto call sites
`ev_2c8f0cc7…` (`0x1400ee450`), `ev_…` (`0x1400ef7c0`).

### 4.1 Loading **[H]**

```text
path = <plugin_dir_global> + "intel_oidn" + ".dll"     // std::string ops
hmod = LoadLibraryW(mbstowcs(path))                    // wrapper 0x14001e1e0:
                                                       //   FreeLibrary(old) first
proc = GetProcAddress(hmod, "denoise")                 // stored at ctx+0xe0,
                                                       // hmod at ctx+0xd8
if (!proc) log "[Error] denoise api is not found"
```

- DLL base name is the literal `"intel_oidn"` (string @ `0x1403170c0`),
  extension `"dll"` appended by `0x140002f40` (insert `.` if the name does
  not start with one). No version, no `OpenImageDenoise`/`oidn.dll` string
  exists in the binary. The directory prefix is a runtime global
  (`DAT_14036e5c0`, BSS) set at startup — almost certainly
  `workspace.dir_plugin` (`$/plugin` in shipped config; shipped `plugin/`
  is empty) **[M]**.
- The name passed to the loader is a parameter: the manual command takes it
  from the console (`denoise exec <name> …`), so any DLL exporting
  `denoise` with this signature can be substituted; the renderer tasks
  hard-code `"intel_oidn"`.

### 4.2 Exported function signature **[H for values, M for arg semantics]**

One export only: **`denoise`**. Both call sites (assembly-verified,
MS x64 ABI) call it identically:

```c
int denoise(int width, int height,
            const float* color_in,     // R8
            const void*  aux_a,        // R9  = NULL at both call sites
            const void*  aux_b,        // [rsp+0x20] = NULL
            float*       color_out,    // [rsp+0x28]
            const char*  mode);        // [rsp+0x30] = "" (ptr to empty string)
```

- Buffers are freshly allocated images of the render size, format token
  `0x1f0202`, filled by `glGetTexImage(target, 0, GL_RGB=0x1907,
  GL_FLOAT=0x1406, buf)` ⇒ **row-major `width*height*3` f32 RGB**, tightly
  packed. `color_in` and `color_out` are *separate* buffers.
- Args 4/5 are passed `NULL` at both sites; arg 7 is `""`. Their semantic
  roles (auxiliary-buffer pointers / mode string) are **[M]** inference —
  the reference never passes anything else.
- Return: `!= 0` success; `0` failure (logs `"denoise api failed"` manually,
  `"denoise failed"` in the auto path; caller falls back to the unfiltered
  texture).

### 4.3 When it runs **[H]**

- **Manual**: console/UI command `denoise exec [name]` →
  `0x1400d8860` → `0x1400d9030(name)`: loads the DLL *fresh*
  (`LoadLibrary`/`GetProcAddress`/`FreeLibrary` per invocation), reads the
  current render texture (`glGetTexImage` as above), denoises into a second
  buffer, uploads it as the filter texture and switches the `img_filter` /
  `v_filter` views to a before/after presentation; `denoise save` /
  `denoise close` subcommands manage that view. Logs
  `"denoiser : samples %d\n"` before the call.
- **Auto (0.99.7.1 still/animation tasks)**: task init (`0x1400ede70` /
  `0x1400ef1c0`) calls the caching loader `0x1400eb3a0(ctx, "intel_oidn")`
  once. After each finished frame batch, task step functions
  `0x1400ee450` / `0x1400ef7c0` call `0x1400eb720` **iff global flag
  `DAT_14036e8bc != 0`**; `0x1400eb720` re-reads the texture, calls the
  cached `ctx+0xe0` proc, and parallel-copies the result into the task's
  output image. If the proc is null or returns 0, the raw texture is used
  instead (silent except the log line). So: yes, auto-per-frame in
  0.99.7.1, gated by that one global enable flag **[H]** (which UI/setting
  owns the flag was not traced **[U]**).

### 4.4 Minimal equivalent integration (interface only)

To replicate: dynamically load `<plugin_dir>/intel_oidn.dll`, resolve
`denoise` with the 7-arg signature above, feed tightly-packed RGB f32
in/out buffers with `NULL,NULL,""`, treat nonzero return as success, keep
the module loaded for the duration of a render task (manual path instead
loads/frees per call). Linking libOIDN directly would replace the plugin
internals but must present the same in/out buffer contract; nothing in the
reference passes albedo/normal/depth-style aux buffers (args 4/5 are null),
so a colour-only OIDN filter config is the equivalent.

---

## 5. `io_*` export preference defaults

Two layers: **constructor defaults** (used when `config.txt` is absent or a
key is missing — loaders only overwrite keys they find) and **shipped
`config.txt`** values (which override at startup in the distributed bundle).

### 5.1 Constructor defaults (binary) **[H]**

Iso (`0x1400968e0`, assembly `ev_ec78dd6e…`):
`size=3, height_derived(B)=6, height(C)=6, view=4, outline=1,
top=(1.1,1.1,1.1), left=(0.3,0.3,0.4), right=(0.8,0.8,0.8),
bevel=(0.12,0.12,0.12)`.
Loader clamps (`0x140095010`): `size→A clamp(1,8)` and sets `B=2*A`,
`C=12`; `height→C`: `≤0→1`, else `min(v,24)`; `view clamp(1,4)`;
`outline` normalised to `0/1`.

2D (`0x140094f30`): `size=16, shadow=1, outline=0`.
Loader (`0x140094ad0`): `size`: `≤0→1`, else `min(v,32)`; `shadow`,
`outline` plain ints.

Mesh plugins OBJ/PLY/MC/Cube/PCL — shared base ctor `0x14009ab40`
(assembly `ev_01cd01c6…`) + loader `0x14009ac90` (`ev_c27c559d…`, section
name in `RDX`: `io_obj`/`io_ply`/`io_mc`/`io_cube`/`io_point`):

| Field (offset) | Ctor default | Loader behaviour |
|---|---|---|
| `scale` (+0x68) f32 | `1.0` | `scale` key, unclamped |
| `axis` idx (+0x6c..0x74) + signs (+0x78..0x80) | `(0,1,2)`, signs `(1,1,1)` = XYZ | `axis` key: up to 3 chars of `XYZ` (case-folded), optional `-`/`+` prefix per axis |
| `cw` (+0x100) i32 | `0` | `cw` key int |
| `margin` (+0x108) f32 | `0.0` | `margin` key clamp01 |
| `pivot` (+0x10c) vec3 f32 | `(0.5, 0.5, 0.5)` | `pivot` key, each clamp01 |
| `tc_offset` (+0x118) vec2 f32 | `(0.5, 0.5)` | `tc_offset` key |
| `sample_offset` (+0x120) vec3 f32 | `(0,0,0)` | `sample_offset` key |
| `merge` (+0x12c) i32 | `1` | `merge` key int (OBJ) |

MC factory (`0x1400a2000`) additionally zeroes its per-export scratch
(`+0x130` cell coords, `+0x138`, `+0x150` file struct) — not defaults.

### 5.2 Shipped `config.txt` effective values **[H]** (file read)

```text
io_iso:   size=2  height=4  view=4  outline=1
          top='1.17 1.15 1.25'  left='0.37 0.35 0.55'
          right='0.87 0.85 0.95'  bevel='0.13 0.13 0.13'
io_2d:    size=16  shadow=1  outline=0
io_obj:   scale=0.1  axis='XZ-Y'  cw=0  merge=1
io_ply:   scale=0.1  axis='XYZ'   cw=0
io_mc:    scale=0.1  axis='XYZ'   cw=0
io_cube:  scale=0.1  axis='XYZ'   cw=0  margin=0.1
io_point: scale=1    axis='XYZ'   sample_offset='0 0 0'
```

Note the shipped iso `size=2` ⇒ `A=2, B=4`, and `height=4` ⇒ `C=4`
(loader order: size sets `C=12`, then height overwrites). With the shipped
config the ISO tile is `8px` wide × `9px` tall per voxel (B=4, C=4:
rows `by..by+C+2·(B/2)`), slope `(i>>1)`.

---

## 6. Cross-check against shipped samples

Computed from `SIZE`/`XYZI` of the 12 samples with §1.2/§2.1 formulas
(read-only local parse; ISO with shipped-config `A=2,B=4,C=4,views=4,
outline=1`; 2D with `size=16`):

| Sample | Model SIZE | nvox | bbox | ISO canvas (pred.) | 2D canvas |
|---|---|---|---|---|---|
| 3x3x3.vox | 3,3,3 | 20 | 3,3,3 | 132×33 | 48×48 |
| teapot.vox | 126,80,61 | 28 411 | 126,79,61 | 3316×663 | 2016×976 |
| chr_knight.vox | 20,21,20 | 398 | 18,8,15 | 452×121 | 320×320 |
| doom.vox | 126,126,126 | 3 894 | 98,1,115 | 1620×667 | 2016×2016 |
| menger.vox | 81,81,81 | 160 000 | 81,81,81 | 2628×657 | 1296×1296 |

(ISO width is per single exported model; multi-model files export per
model.) Sanity: for a 1-voxel model the formula gives
`W_view = (1+1+2)·B + outline`, `H = 1+2B+2A+C` — with shipped config
`17×17` per view, tile drawn at `bx ∈ [4,11]`, rows `4..12` pre-flip:
margins are consistent with the `+2`/`+1` slack constants, supporting the
formula transcription. No reference PNG was available to diff **[U]**.

---

## 7. What remains unverifiable

1. **PNG byte layout** (encoder `0x14000af20`: filters, compression,
   chunking) — pixel arrays in §1–§2 are exact; encoded bytes are not.
2. **OIDN arg semantics** for the two `NULL` pointers and the `""` string,
   and the identity of the auto-enable global `DAT_14036e8bc` / the
   `bind` flag word at app `+0x128c`. The DLL (`intel_oidn.dll`) is not
   shipped (`plugin/` is empty), so its internals are out of scope.
3. **Plugin directory global** (`DAT_14036e5c0` is BSS; inferred to be
   `workspace.dir_plugin` from the config key and the shipped layout).
4. **MC mono-fan helper `0x1400a0dd0`** full point ordering (stack args
   beyond Ghidra's signature) and the n=4 alternating-quad second-quad
   endpoint pairing — geometry/rule **[H]**, exact endpoint lists **[M]**.
5. **ISO outline** two compound neighbour conditions (§1.6) — **[M]**.
6. **Caller side of `exportModel`** (which model a project-level export
   passes, filename construction) — not traced; algorithms above are
   per-model exactly as the plugins implement them.
7. Sample canvas sizes in §6 are formula predictions; the bundle ships no
   reference ISO/2D/MC outputs to diff against.
