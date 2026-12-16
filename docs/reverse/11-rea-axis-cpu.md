# Axis flags on the CPU side: what `b_axis_x/y/z` do in voxel editing — REA report

Target (read-only, never executed): `MagicaVoxel-0.99.7.1-win64/MagicaVoxel.exe`,
PE32+ x86-64, ImageBase `0x140000000`,
SHA-256 `cfdf78ad4695912e1635b98c762f8793334c554e9b2e6bb7d1f8ec3af3ac69af`.
Provider: Ghidra 12.2 via REA. Session Evidence (177 records) exported to
`/tmp/opencode/rea-evidence-axis-cpu.json`.
Prior context: `09-rea-xs-globals.md` §3 (XS uniform upload, settings storage).

Confidence tags: **[H]** = directly observed in pseudocode/assembly ·
**[M]** = interpretation corroborated by structure/call graph ·
**[U]** = not established.

## 0. Executive answer

`b_axis_*` is **not** a plane position and **not** merely "disable mirror
on this axis". On the CPU edit paths it has **two coupled effects per axis**
[H]:

```
effective_mirror[i] = mirror[i] & ~axis[i]          (bitwise, i32)
bounds[i] replaced by the full model extent on axis i:  min=0, max=size[i]-1
```

So an axis flag turns a local stamp/box into a **full-extent extrusion
(slab / line / plane) along that axis**, and simultaneously suppresses the
mirrored copy on that axis (which would be redundant anyway: the mirror of
a full-extent interval is itself). The brush-sphere path
(`FUN_14005a750`) implements the same semantics differently: it collapses
the flagged dimension to a single representative slice for its sphere
test, then fills the full-extent line/plane/box with a box-fill.

Exceptions (axis **ignored**, mirror still applies): the single-point
click path passes an all-zero axis vector (§6.2), and the line/stamp/preview
paths `FUN_140059b00`/`FUN_140053330` and `FUN_14005af50` never receive
axis at all (§6.3). Some paths force axis on the working plane locally
(preview only, §5.2).

## 1. Complete reader inventory for `b_axis_*`

Globals (i32 settings, default 0, bound as editable settings in
`FUN_14011b9e0` at `0x1401217d0`/`0x140121860`/`0x1401218f0`, zeroed in
`FUN_14006e510`): `b_axis_x @0x14036e2cc`, `b_axis_y @0x14036e2d0`,
`b_axis_z @0x14036e2d4` (mirror at `0x14036e2c0/c4/c8`). [H]

Direct xrefs (Ghidra inventory; evidence `ev_e581dd42…` (x),
`ev_c9098811…` (y), `ev_bd946f04…` (z)):

| Site(s) | Containing function | Use |
|---|---|---|
| `0x14007bc8f/a0/b1`, `0x1400bce41/52/63` | `FUN_14007b1a0`, `FUN_1400bc2d0` | XS `i_axis` upload (prior report; excluded here) |
| `0x1400fd4a1` (`LEA R13,[0x14036e2cc]`), `0x1400fd57f` (arg5 store) | `FUN_1400fd450` | passes `&b_axis` to brush stamp `FUN_1400fd940`/`FUN_1400fd630` |
| `0x1400fe1a3` | `FUN_140140`→`FUN_1400fe140` | passes `&b_axis` to bounds helper `FUN_1400fee00` |
| `0x1400fe3aa/42e/44d` | `FUN_1400fe310` | reads all three globals: `eff = mirror & ~axis` |
| `0x1400fe75b/769` (qword+dword copy) | `FUN_1400fe720` | copies globals to locals, then forces `axis[plane]=1`, `mirror[plane]=0` |
| `0x1400ff467/496/4ba` (indexed `[base+idx*4]`) | `FUN_1400fefb0` | `+0xf0 = (axis[plane]==1)`, `+0xf1 = any axis on other planes` (§5.3) |
| `0x140104947/979/998` | `FUN_1401047a0` | bounds reset when (re)computing box-drag bounds |
| `0x140105fa7/fae` | `FUN_140105e00` | passes `&b_axis` (arg5) to `FUN_14005a040` |
| `0x14006e56e/6eb23`, `0x1401217d0/860/8f0` | init / settings registration | zeroing / editable binding |

All other axis accesses are **indirect through a pointer parameter**:
`FUN_14005a040` (arg5), `FUN_14005a750` (arg4), `FUN_140059d80` (arg4),
`FUN_1400fee00` (arg4). Callers of those helpers (direct-call inventory):
`14005a040←{140105e00}`, `14005a750←{1400fd940}`,
`140059d80←{1400fd630}`, `1400fee00←{1400fe140, 1400fe720}`,
`140053470←{140059d80, 14005a040, 14005af50, 1400fe310, 1400fe720}`,
`140059c20←{140059d80, 14005a750}`, `14005a3d0←{14005a750}`,
`140059b00←{1400ff9f0, 140100fb0}`, `140053330←{140059b00, 14005af50}`,
`14005af50←{1401006b0}`, `1400fd940←{1400fce20, 1400fd450}`,
`1400fd630←{1400fce20, 1400fd450}`. [H]

No other direct readers exist in the xref inventory — in particular no
world-editor, gizmo, or XS-pre-transform reader (§6.4). [H bounded by
inventory]

## 2. The shared helpers (pseudocode paraphrase)

Conventions: `size[3]` = model size (model obj `+0x260/+0x264/+0x268`);
`bounds` is `int[6] = [minx,miny,minz,maxx,maxy,maxz]`, inclusive.
`mirror`/`axis` are `int[3]`, domain {0,1} (code only behaves sensibly
there; §7).

### 2.1 Bounds reset + clamp (identical shape in four places) [H]

`FUN_14005a040` (ev `ev_9211d5e2…`), `FUN_140059d80`
(ev `ev_3d292824…`), `FUN_1400fee00` (ev `ev_ee385cf3…`, after its
plane adjustment, §5.2), and `FUN_1401047a0` (ev `ev_b586bcef…`, in
exclusive-max representation `[min, max+1)` clamped to `size`):

```
for i in 0..3:
    if axis[i] != 0:  bounds[i] = 0;  bounds[i+3] = size[i]-1   // 1047a0: size[i]
for i in 0..3:  // clamp, in place
    bounds[i]   = max(bounds[i],   0)
    bounds[i+3] = min(bounds[i+3], size[i]-1)                    // if max > size-1
if any min > max: no edits (05a040/059d80) / empty bounds (fee00)
```

The reset test is `!= 0`; gated consumers elsewhere use `== 1`
(§5.3) — identical on the {0,1} domain. [H]

### 2.2 Effective mirror [H]

In `FUN_14005a040`, `FUN_140059d80`, `FUN_1400fe310`, `FUN_1400fe720`,
`FUN_14005a750`: `eff[i] = mirror[i] & ~axis[i]` bitwise per component
(assembly-confirmed in `1400fe720`, ev `ev_28b7d492…`). **Yes —
effective-mirror = `mirror & ~axis` exactly**, in every CPU consumer
that receives both. [H]

### 2.3 Box-list generation `FUN_140053470(size, effMirror*, bounds, out)` [H]

(ev `ev_e26e98c7…`; overlap merge verified in assembly ev `ev_67fc92a0…`
— Ghidra pseudocode drops the min-side `CMOV`, assembly is authoritative.)

```
mirrored[i] = [size[i]-1-bounds.max[i], size[i]-1-bounds.min[i]]
for i in 0..3:  // overlap merge
    if eff[i] != 0 and mirrored[i] overlaps bounds[i]:
        eff[i] = 0
        bounds[i] = union(bounds[i], mirrored[i])   // both ends
out = []
for zc in choices(z):        // choice 0 = original interval, 1 = mirrored
  for yc in choices(y):
    for xc in choices(x):
        out.push(box(xc_interval, yc_interval, zc_interval))
return out.count            // product of (eff[i]!=0 ? 2 : 1), domain {0,1}
```

Loop guards are `if (-1 < eff[i])` with count `eff[i]+1` — for {0,1} this
is 1 resp. 2 choices (indexing `[orig, mirrored]` arrays); `eff=-1`
would yield zero boxes (never produced by 0/1 settings). [H]

### 2.4 Point-copy generation `FUN_140053330(size, mirror, point, out)` [H]

(ev `ev_e8c41239…`) Same choice structure for a single voxel:
mirrored coord `size[i]-1-p[i]`; loops z/y/x over `mirror[i]+1` choices;
**no overlap dedup** (duplicate points are harmless: callers fill only
empty voxels). Takes **mirror only — no axis parameter**. [H]

### 2.5 Fill primitives [H]

- `FUN_140059c20(model, box, fillByte)` (ev `ev_080d99b1…`): box-fill.
  Clamps box in place to `[0,size-1]`; for every voxel in box, if
  `voxel==0` set `=fillByte`, count++. `model` here is the edit-model
  struct (size, strides `1, size_x, size_x*size_y`, data ptr at `+0x18`);
  index `x + size_x*(y + size_y*z)`. [H]
- `FUN_14005a3d0(model, box, fillByte)` (ev `ev_aaa38b30…`): sphere-fill
  of one box. Center/radius from the **pre-clamp** box:
  `c[i]=(min[i]+max[i]+1)*0.5`, `r=max_i((max[i]+1)-c[i])`; voxel accepted
  iff `Σ (coord-c+0.5)² ≤ r²` and `voxel==0`. Then writes `fillByte`.
  (For a cube box this is the inscribed sphere of radius = largest
  half-extent.) [H]

## 3. Q1 — Combined per-axis geometry in the main edit paths

Main actual-edit paths (all write into the edit buffer at
`model+0x590`, data `+0x5a8`, zero-initialised `size_x*size_y*size_z`
bytes; fill byte = `0xff` or `DAT_14036e730` depending on tool mode
`*(editor+0xbc)` ∈ {1,3} → `DAT_14036e730`, else `0xff` [M identity of
the global; initial bytes are 0]):

**(a) Cube brush stroke** — `FUN_1400fd450` (drag; ev `ev_8578eef4…`,
asm ev `ev_77d1f2a5…`: `R9=&mirror`, arg5=`R13=&axis`) →
`FUN_1400fd630` (ev `ev_285750d5…`; chosen when global
`DAT_14036e3dc != 0`) builds a cube `bounds` around the stroke point
(size `DAT_14036e3e0`, parity adjustments by face/mode) →
`FUN_140059d80(model, bounds&, mirrorCopy, &axis, fill)`:
§2.1 reset → `eff=mirror&~axis` → §2.3 boxes → §2.5 box-fill each.
**[H]**

**(b) Sphere brush stroke** — `FUN_1400fd450` →
`FUN_1400fd940` (ev `ev_01a19ef8…`; `DAT_14036e3dc == 0`) builds the
same cube bounds → `FUN_14005a750(model, bounds, mirror, axis, fill)`
(ev `ev_18777a61…`):
1. `eff = mirror & ~axis`; generate boxes by the §2.3 choice loops
   **inlined, without the overlap merge** (duplicates possible).
2. If **any** `axis[i] != 0` (first such `i` triggers; all flags are
   still applied inside): per box, collapse each flagged dimension's
   interval to `[0,0]` for the sphere test (§5.1), then `FUN_140059c20`
   box-fills the line/plane/box that is full-extent `[0,size-1]` on
   flagged dims and the single current coordinate on unflagged dims
   (fill byte forwarded in `R8D` from arg5 — asm ev `ev_0cfca80e…`).
   Return after this branch; the normal sphere fill is skipped.
3. Else (`axis == {0,0,0}`): `FUN_14005a3d0` sphere-fill per box. [H]

Per-axis outcome table (box path (a)/(059d80), and identically the
preview paths of §4; `B` = input interval on that axis):

| mirror | axis | eff | Interval(s) generated on that axis |
|---|---|---|---|
| 0 | 0 | 0 | `B` only |
| 1 | 0 | 1 | `B` and mirrored `B'=[S-1-max, S-1-min]` (merged to union if they overlap, §2.3) |
| 0 | 1 | 0 | **full `[0, S-1]`** (bounds reset) — slab extrusion |
| 1 | 1 | 0 | **full `[0, S-1]`** (reset; `1 & ~1 = 0`) — same slab, single copy |

Axes combine independently (up to 8 boxes). For the sphere path,
`axis=1` (either mirror value) yields the extruded disc of §5.1. [H]

## 4. Q2 — The `axis != 0` bounds reset: what, when, visible effect

The reset writes into a **bounds struct**, never into model size
(`+0x260` is read-only here). Four sites, different lifetimes [H]:

| Site | Struct reset | Lifetime / timing |
|---|---|---|
| `FUN_14005a040` (ev `ev_9211d5e2…`) | caller's stack `bounds` (passed by ptr from `FUN_140105e00`, built from drag fields `+0x1b8/+0x1e8/+0x1f4` minus origin) | rewritten + clamped in place every preview rebuild; invalid/empty (`min>max` after clamp) → no writes |
| `FUN_140059d80` | `fd630`'s local stamp bounds | every cube-brush stamp application |
| `FUN_1400fee00` (ev `ev_ee385cf3…`) | out-param bounds: copies editor fields `+0xf4..+0x108`, adjusts plane interval (§5.2), **then resets**, then clamps | result cached by `FUN_1400fe140` into editor `+0x10c` (mins) / `+0x118` (maxs) **only if changed**; consumed by `FUN_1400fe310` preview (`FUN_140053470(size, eff, editor+0x10c, …)` — notably fe310 does **not** reset itself; reset already happened in fee00) |
| `FUN_1401047a0` (ev `ev_b586bcef…`) | drag-box fields `+0x1e8` (mins) / `+0x1f4` (maxs), exclusive-max form `[0,size]` on flagged dims | **persistent editor state**, written on mouse-drag recompute (callers `FUN_140105320` mouse-down-state2, `FUN_140105530` move-state2); early-out if stored bounds unchanged; then status text refresh |

User-visible effects [H]/[M]:
- Dragging/growing a box (or the brush bounds cache) with `axis_x=1`
  makes that dimension span the **entire model** regardless of the drag
  interval; the status readout (`FUN_140105850`, ev `ev_0f4ab971…`:
  formats `"x.%-3d y.%-3d z.%-3d"` from `+0x1f4−+0x1e8` differences)
  shows the full size. [H]
- Preview masks (`+0x5c8` buffer: 4-byte entries, byte *k* = projection
  on plane *k*, 2D index `(b<<8)|a`) show the full-width slab:
  `FUN_140105e00→FUN_14005a040` writes fill byte to all three plane
  bytes; `FUN_1400fe310` (ev `ev_8c9f1b2a…`) writes `0xff` to bytes
  ≠ current plane. [H]
- It is **not** a model-bounds recompute and not a selection-for-export
  bounds: `size` is only read. [H]

## 5. Q3 — Brush flattening, drag planes

### 5.1 Sphere stamp: collapse-then-extrude [H]

In `FUN_14005a750`'s axis branch, per generated box
`[min0..2,max0..2]`:
- flagged dim `i`: test interval forced to `min=max=0` (extent 1,
  centre contribution 0); unflagged dims keep their intervals.
- sphere test over the (collapsed) clamped loop ranges:
  `Σ (coord − (min+max+1)/2 + 0.5)² ≤ r²`, `r = max half-extent`
  (flagged dim contributes 0.5, so `r` comes from the other dims);
  additionally the voxel at the **representative** coordinate
  (loop coords, i.e. `0` on flagged dims) must be empty.
- on pass: box-fill (§2.5) of `[0 if flagged else coord,
  size-1 if flagged else coord]` per dim — a full line (1 flag),
  plane (2 flags), or whole volume (3 flags) through the stamped
  `(other)` coordinates.

So the stamp is **flattened in the test space and extruded in the fill
space** — the opposite of restricting output to a centre plane: output
spans the whole model along flagged axes, with the cross-section shape
in the remaining dims taken from the sphere test (a disc of radius =
largest half-extent). [H code; M on "dedup representative" intent]

### 5.2 Working-plane forcing in `FUN_1400fe720` (preview) [H]

(ev `ev_5a9ac26c…`, asm ev `ev_28b7d492…` at `0x1400fe75b…0x1400fe7ba`.)
Let `p = *(editor+0x128)` (current face-plane index 0/1/2, set by the
pick in `FUN_1400fefb0`). Local copies: `axis[3]=b_axis`, `mirror[3]=b_mirror`,
then **forced**: `axis[p]=1`, `mirror[p]=0`. Then
`FUN_1400fee00(this, &bounds, 1, axisLocal)` (reset incl. plane dim),
`eff = mirrorLocal & ~axisLocal`, `FUN_140053470` boxes, preview byte
*p* cleared for all entries, then:
- if `*(editor+0xf1)==0`: **rebuild the stroke point list** — for each
  stored point, expand to mirrored copies using the local mirror
  (plane mirror cleared), dedup by preview plane-byte occupancy,
  replace editor vector `+0xe8/+0xd8`. [M tool-level purpose]
- else: paint preview plane-byte *p* with the fill byte over the boxes'
  projections. [H]

`FUN_1400fee00`'s pre-reset adjustment (ev above): only the plane dim
`p` is expanded/shrunk by the `param_3` size argument according to mode
`*(editor+0xbc)` and parity flag `*(editor+0x124)&1`; if `axis[p]!=0`
the reset overwrites that adjustment with the full extent. [H]

### 5.3 Pick-time plane flags `+0xf0`/`+0xf1` [H]

`FUN_1400fefb0` (ev `ev_950bc3ff…`, asm ev `ev_77b7a719…`
`0x1400ff467…0x1400ff4ca`) on stroke start, with `p=+0x128`:
```
*(editor+0xf0) = (axis[p] == 1)
*(editor+0xf1) = (axis[(p+1)%3] == 1 || axis[(p+2)%3] == 1) ? 1 : 0
```
Consumers: `FUN_1400fdee0` (ev `ev_fb7644a3…`, drag handler) updates
brush bounds via `FUN_1400fe140` **only if `+0xf0==0`** (and dragging,
face valid) — i.e. plane-axis drag-distance bounds updates are
suppressed when axis is on the working plane; `FUN_1400fe720` branches
on `+0xf1` as above. [H]

## 6. Q4 — Other consumers and non-consumers

### 6.1 Actual consumers (summary)

Brush stroke drag (sphere+cube, §3), box-drag bounds
(`1401047a0`→ fields, `140105e00`→`14005a040` preview), brush-bounds
cache + previews (`1400fe140`/`1400fee00`, `1400fe310`, `1400fe720`),
pick flags (`1400fefb0`, `1400fdee0`). All in the editor cluster
`0x1400fc000–0x140106000`. [H]

### 6.2 Asymmetry: single-click path passes **zero axis** [H]

`FUN_1400fce20` (ev `ev_75358685…`) calls `FUN_1400fd940`/`FUN_1400fd630`
twice (click branch and `+0x59` branch) with
`R9 = &b_mirror` but arg5 = pointer to a 12-byte **zeroed stack buffer**
(`0x1400fcf91…0x1400fcfc6`, `0x1400fd312…0x1400fd343`; `R14D` is the
zero constant, asm ev `ev_4b06a593…`). Hence `eff=mirror`, no reset, no
extrusion for those stamps — while the drag-stroke path
(`FUN_1400fd450`) passes the real `&b_axis`. A clone must replicate
this if it wants click≠drag behaviour under axis flags. [H]

### 6.3 Asymmetry: mirror-only tools [H]

- `FUN_1400ff9f0` (ev `ev_3d67e8dd…`, point-to-point/line stamp tool
  [M name]) and `FUN_140100fb0` (ev `ev_9cc2eb84…`, stamp/object paste
  [M name]) call `FUN_140059b00(model, point, mirrorCopy, fill)`
  (§2.4/§2.5): **mirror applies, axis is neither passed nor read** —
  no suppression, no extrusion, even with axis flags set.
- `FUN_1401006b0` (ev `ev_eca6fcd0…`) → `FUN_14005af50`
  (ev `ev_5d40781d…`) preview: receives `&b_mirror` only; uses §2.4
  point copies and `FUN_140053470` with the **raw** mirror (no
  `& ~axis`). [H]

### 6.4 Gizmo / world editor / XS pre-transform [H]/[M]

- Gizmo move (`FUN_140105530` state 1, ev `ev_4f0e12ae…`): transforms
  the existing box via `FUN_1400f5f10` and stores bounds directly —
  **no axis read**; axis is re-applied afterwards by the preview path
  (`140105e00`/`14005a040`). Gizmo **resize** drag (state 2) goes
  through `FUN_1401047a0`, which does reset (§4). [H]
- The model/world object (`editor+0x50`: size `+0x260`, edit buffer
  `+0x590`, preview `+0x5c8`) is the *target* of writes, not a reader
  of axis; no other direct global readers exist (§1). [H]
- XS paths upload `b_axis_*` verbatim (prior report §3) — there is
  **no CPU-side bounds reset/pre-transform feeding the shader**;
  `i_axis` on GPU is independent of `i_mirror`. [H]

### 6.5 Unresolved [U]

- Which vtable/commit path turns the box-tool preview
  (`140105e00`/`+0x5c8` mask) into committed voxels (direct callers of
  `FUN_140059d80` are only `1400fd630`); the axis semantics of that
  commit are therefore inferred from the preview/bounds paths only. [U]
- Exact UI labels for `b_axis_*` and for `+0xbc` tool modes; identity of
  fill global `DAT_14036e730` (initial 0; many readers). [U]/[M]

## 7. Rust-ready semantics (clean-room)

Domain assumption: `mirror[i], axis[i] ∈ {0,1}` (settings toggles).
Helpers below are byte-faithful for that domain, including the noted
quirks. `Box6 = [minx,miny,minz,maxx,maxy,maxz]` inclusive.

```rust
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Bounds { pub min: [i32; 3], pub max: [i32; 3] }

/// §2.1 reset+clamp, in place (05a040 / 059d80 / fee00 form).
pub fn reset_and_clamp(size: [i32; 3], b: &mut Bounds, axis: [i32; 3]) {
    for i in 0..3 {
        if axis[i] != 0 { b.min[i] = 0; b.max[i] = size[i] - 1; }
    }
    for i in 0..3 {
        b.min[i] = b.min[i].max(0);
        b.max[i] = b.max[i].min(size[i] - 1);
    }
}
pub fn is_valid(b: &Bounds) -> bool { (0..3).all(|i| b.min[i] <= b.max[i]) }

/// §2.2
pub fn effective_mirror(mirror: [i32; 3], axis: [i32; 3]) -> [i32; 3] {
    [mirror[0] & !axis[0], mirror[1] & !axis[1], mirror[2] & !axis[2]]
}

/// §2.3: FUN_140053470 — box list with overlap-merge (mutates eff).
pub fn mirrored_boxes(size: [i32; 3], b_in: Bounds, eff_in: [i32; 3])
    -> Vec<Bounds>
{
    let mut b = b_in; let mut eff = eff_in;
    let mir = |i: usize, b: &Bounds| size[i] - 1 - b.max[i]; // mirrored min
    for i in 0..3 {
        let (mlo, mhi) = (size[i]-1-b.max[i], size[i]-1-b.min[i]);
        if eff[i] != 0 && mlo <= b.max[i] && b.min[i] <= mhi {
            eff[i] = 0;
            b.min[i] = b.min[i].min(mlo);
            b.max[i] = b.max[i].max(mhi);
        }
    }
    let choices = |i: usize, eff: [i32;3], b: &Bounds| -> Vec<(i32,i32)> {
        let orig = (b.min[i], b.max[i]);
        if eff[i] != 0 { vec![orig, (size[i]-1-b.max[i], size[i]-1-b.min[i])] }
        else { vec![orig] }
    };
    let (xs, ys, zs) = (choices(0,eff,&b), choices(1,eff,&b), choices(2,eff,&b));
    let mut out = Vec::new();
    for &(z0,z1) in &zs { for &(y0,y1) in &ys { for &(x0,x1) in &xs {
        out.push(Bounds{ min:[x0,y0,z0], max:[x1,y1,z1] });
    }}}
    out
}

/// §2.4: FUN_140053330 — mirrored point copies (mirror only, no dedup).
pub fn mirrored_points(size: [i32;3], mirror: [i32;3], p: [i32;3]) -> Vec<[i32;3]> {
    let ch = |i: usize| if mirror[i] != 0
        { vec![p[i], size[i]-1-p[i]] } else { vec![p[i]] };
    let (mut out, (xs,ys,zs)) = (Vec::new(), (ch(0),ch(1),ch(2)));
    for &z in &zs { for &y in &ys { for &x in &xs { out.push([x,y,z]); }}}
    out
}

/// §2.5 fills over a voxel byte buffer indexed x + Sx*(y + Sy*z);
/// only empty (0) voxels are written; returns count written.
pub fn fill_box(size:[i32;3], vox:&mut [u8], b: Bounds, fill:u8) -> usize { /* clamp, loop, if vox[idx]==0 {vox=fill; n+=1} */ }
pub fn fill_sphere(size:[i32;3], vox:&mut [u8], b_in: Bounds, fill:u8) -> usize {
    // centre/radius from b_in BEFORE clamping (05a3d0):
    let c = core::array::from_fn(|i| (b_in.min[i]+b_in.max[i]+1) as f32 * 0.5);
    let r = (0..3).map(|i| b_in.max[i] as f32 + 1.0 - c[i]).fold(f32::MIN, f32::max);
    // clamp b_in in place, then loop voxels in clamped box:
    //   d = Σ (coord - c + 0.5)^2 ; if d <= r*r && vox==0 { vox=fill; n+=1 }
}
```

Final edit-list computation per tool family:

```rust
/// (a) Cube brush / box stamp: fd630→059d80 (axis applied).
///     Also the box-preview box list (105e00→05a040) before mask paint.
pub fn cube_stamp_edits(size:[i32;3], mut b:Bounds, mirror:[i32;3], axis:[i32;3]) -> Vec<Bounds> {
    reset_and_clamp(size, &mut b, axis);
    if !is_valid(&b) { return Vec::new(); }
    mirrored_boxes(size, b, effective_mirror(mirror, axis))
}

/// (b) Sphere brush with axis: fd940→05a750 axis branch.
///     Returns the box-fill lines/planes to apply IF the representative
///     voxel (loop coords, 0 on flagged dims) is empty and the collapsed
///     sphere test passes — replicate fill_box's empty-check per voxel,
///     plus this representative check, for byte-faithful counts.
pub fn sphere_axis_lines(size:[i32;3], b:Bounds, mirror:[i32;3], axis:[i32;3]) -> Vec<Bounds> {
    // boxes from mirrored choices WITHOUT overlap-merge (05a750 inlined):
    let boxes = mirrored_boxes_no_merge(size, b, effective_mirror(mirror, axis));
    let mut lines = Vec::new();
    for bx in boxes {
        let mut t = bx;                       // collapsed test box
        for i in 0..3 { if axis[i] != 0 { t.min[i] = 0; t.max[i] = 0; } }
        // sphere test over clamped t (centre (min+max+1)/2, r = max half-extent)
        for (x,y,z) in voxels_clamped(size, t) {
            if sphere_test(size, t, [x,y,z]) && representative_empty([x,y,z]) {
                let mut l = Bounds{ min:[x,y,z], max:[x,y,z] };
                for i in 0..3 { if axis[i] != 0 { l.min[i]=0; l.max[i]=size[i]-1; } }
                lines.push(l);
            }
        }
    }
    lines
}
/// (b') Sphere brush, axis == {0,0,0}: fill_sphere per mirrored box
///      (no merge) — §3(b) step 3. Click path (fce20) always takes
///      (b')/cube-with-zero-axis: pass axis=[0,0,0] (QUIRK §6.2).
/// (c) Line/stamp tools (ff9f0, 100fb0): mirrored_points(size, mirror, p)
///     — axis ignored (QUIRK §6.3).
/// (d) Preview fe720 only: axis_local[plane]=1, mirror_local[plane]=0
///     before reset_and_clamp/effective_mirror; actual stroke edits use
///     the global mirror/axis via (a)/(b).
```

Editor-state mapping a clone replicating the tools needs:
`plane = +0x128`, `face = +0x124`, mode `+0xbc`, brush-bounds cache
`+0x10c/+0x118`, drag bounds `+0x1e8/+0x1f4`, stroke points `+0xe8`
(stride 12/16 by path), count `+0xd8`, cached last point `+0x108`,
`axis_on_plane = +0xf0`, `axis_on_other_plane = +0xf1` (§5.3). [H]

## 8. Key addresses

| Address | Role |
|---|---|
| `0x14036e2c0–d4` | `b_mirror_xyz`, `b_axis_xyz` i32 settings |
| `0x14005a040` | box-preview fill: reset + `eff` + `140053470` → mask buffer |
| `0x140059d80` | box stamp fill: reset + `eff` + `140053470` → `140059c20` |
| `0x14005a750` | sphere stamp: inlined boxes; axis collapse-extrude branch / `14005a3d0` |
| `0x140053470` / `0x140053330` | mirrored box list (overlap-merge) / mirrored point copies |
| `0x140059b00`/`0x140059c20`/`0x14005a3d0` | point stamp (mirror-only) / box fill / sphere fill |
| `0x1400fee00` | bounds = copy + plane adjust + reset + clamp |
| `0x1400fe140`/`0x1400fe310`/`0x1400fe720` | bounds-cache update / plane-mask preview / forced-plane preview+point rebuild |
| `0x1400fefb0`/`0x1400fdee0` | pick: set `+0xf0/+0xf1` / drag: bounds update gated by `+0xf0` |
| `0x1400fd450`/`0x1400fce20` | brush stroke drag (`&axis`) / click path (**zero axis**, §6.2) |
| `0x1400fd940`/`0x1400fd630` | sphere-stamp bounds / cube-stamp bounds builders |
| `0x1401047a0`/`0x140105e00` | box-drag bounds (reset→fields) / box preview (`&axis`→`14005a040`) |
| `0x1400ff9f0`/`0x140100fb0`/`0x1401006b0` | mirror-only tools (§6.3) |

Evidence: xrefs §1; pseudocode `14005a040 ev_9211d5e2…`,
`140105e00 ev_3af5ae4c…`, `140053470 ev_e26e98c7…` + asm `ev_67fc92a0…`,
`14005a750 ev_18777a61…`, `140059d80 ev_3d292824…`, `1400fd630 ev_285750d5…`,
`1400fd940 ev_01a19ef8…`, `1400fd450 ev_8578eef4…`, `1400fce20 ev_75358685…`,
`1400fee00 ev_ee385cf3…`, `1400fe140 ev_6d5e6691…`, `1400fe310 ev_8c9f1b2a…`,
`1400fe720 ev_5a9ac26c…`, `1400fefb0 ev_950bc3ff…`, `1400fdee0 ev_fb7644a3…`,
`1401047a0 ev_b586bcef…`, `140059b00 ev_55f20e4c…`, `140053330 ev_e8c41239…`,
`14005af50 ev_5d40781d…`, `1401006b0 ev_eca6fcd0…`, `140100fb0 ev_9cc2eb84…`,
`1400ff9f0 ev_3d67e8dd…`, `14005a3d0 ev_aaa38b30…`, `140059c20 ev_080d99b1…`;
assembly `1400fce20 ev_4b06a593…`, `1400fd450 ev_77d1f2a5…`,
`14005a750 ev_0cfca80e…`, `1400fefb0 ev_77b7a719…`, `1400fe720 ev_28b7d492…`.
Full session: `/tmp/opencode/rea-evidence-axis-cpu.json` (177 records).
