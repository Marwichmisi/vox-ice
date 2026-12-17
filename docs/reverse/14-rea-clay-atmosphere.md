# Clay SDF form + Atmosphere sky mode — REA report

Target (read-only, never executed): `MagicaVoxel-0.99.7.1-win64/MagicaVoxel.exe`,
PE32+ x86-64, ImageBase `0x140000000`,
SHA-256 `cfdf78ad4695912e1635b98c762f8793334c554e9b2e6bb7d1f8ec3af3ac69af`
(verified by `open_binary` in this session).
Provider: Ghidra 12.2 via REA (`binary_session` reported closed, target opened
with `provider_id: "ghidra"`; target left open at the end, no
`close_binary`/`reset_investigation` issued, as instructed).
Method: vtable/slot conventions and Evidence style of
`docs/reverse/12-rea-world-cmds.md` §1; `_atm` field names from
`docs/reverse/13-rea-textcomp.md` §2.3.

Confidence tags: **[H]** = directly observed in pseudocode/assembly ·
**[M]** = interpretation corroborated by structure/call graph ·
**[U]** = not established.

Evidence IDs are shortened (`ev_xxxxxxxx…`); full records are retained in the
REA investigation. Where no ID is given, the address is the stable locator.

## 0. Executive answer

1. **Clay is NOT a smooth-min / metaball SDF. [H]** There is no `smin`,
   no smoothing radius `k`, no sphere radius per voxel. The PT fragment
   shader (embedded GLSL, §1) intersects each voxel cell with a
   **trilinear interpolation of its 8 corner-occupancy bits**, isosurface
   **0.5**, root-found per cell along the ray (cubic through 4 samples +
   extremum-bracket refinement + **10 bisection steps**), normal =
   **−analytic trilinear gradient** (normalized by the caller). Cell size
   (`_cell`) does **not** enter the clay field at all; it only sets the
   sphere/cylinder radius via `cell_sq` (formula in §2.4).

2. **Atmosphere is a directional single-scattering integral in GLSL,
   fed by CPU-computed uniforms. [H]** 16 jittered view segments ×
   8-step midpoint optical-depth (`optic`), density
   `exp(−max(r−R,0))` with planet radius `R = 10000` (shader units),
   Rayleigh phase `3(1+c²)/(16π)`, Mie HG-variant phase with `g = _mie_g`,
   extinction `k_ext = k_ray + 1.1·k_mie + k_o3`, atmosphere-top radius
   `R_H.y = 10000 + ln((m+1e-6)/1e-6)`,
   `m = max` component of `k_ray`/`k_mie`. Coefficients:
   `k_ray = ray_k·(10^{1.5·ray_d}−1)·0.05`,
   `k_mie = mie_k·(10^{1.5·mie_d}−1)/300`,
   `k_o3 = o3_k·(10^{1.5·o3_d}−1)·0.05` (o3 only in `k_ext`).
   `_env` modes: **0 = uniform `Le`, 1 = sun+atmosphere, 2 = IBL** [H].
   There is no gradient-sky mode in the PT shader.

3. **Exact defaults** (settings ctor `FUN_140082560` @`0x140082560`,
   ev_5d95c908…): `_env._mode=0`; `_inf`: `_i=0.7`, `_k=(255,255,255)`,
   `_angle=(50°,50°)`, `_area=0.07`, `_disk=0`; `_uni`: `_i=0.7`, white;
   `_atm`: `_ray_d=0.4`, `_ray_k=(45,104,255)`, `_mie_d=0.4`,
   `_mie_k=(255,255,255)`, `_o3_d=0.0`, `_o3_k=(105,255,110)`,
   `_mie_g=0.85`; `_cell=1.0`; `_gam=2.2`; prim default = cube (0).

## 1. Where the PT shader lives: obfuscated chunks + decoder

Plain-text searches find the define/uniform-name tables
(`#define PRIM_CLAY\n` @`0x1403146a8`, `#define OPT_ATMO\n` @`0x1403147f8`,
`#define OPT_MARCH\n` @`0x140314918`, uniform names `k_ray` @`0x140314b00`,
`cell_sq` @`0x1403149c0`, `R_H` @`0x140314afc`; ev_47565b77… cluster read)
but **no** PT fragment source: `search_strings` for `smoothmin`,
`metaball`, `raymarch`, `sdSphere` = 0 hits;
`search_bytes` for `march`/`Rayleigh`/`pow(`/`#version` = 0 hits in the
whole image. A full-`.rdata` scan (0x14026a000–0x14035c000) for printable
runs ≥200 chars containing GLSL tokens finds only small utility shaders
(max 1193 chars @`0x1403139b0`); `.rsrc`/`.data` scans find none.

Xrefs to the define strings lead to the shader-build function
`FUN_1400837c0` @`0x1400837c0` (5308 B, ev_4acb1b24…), which:

1. builds a bitmask `uVar12` from settings fields (incl. prim enum →
   `PRIM_*` define, `_env` mode → `OPT_SUN`/`OPT_ATMO`/`OPT_IBL`; §3.3);
2. appends the selected `#define …\n` literals to two strings
   (`local_358`, `local_380`) via `FUN_140004100`;
3. decodes 14 binary blobs with `FUN_14006c190(N, blob, outString)`;
4. compiles 3 fragment programs (vertex = inline literal
   `"varying vec2 st; void main( void ) { st = gl_MultiTexCoord0.xy; gl_Position = gl_Vertex; }"`)
   via GL pointers `DAT_14036d228` (glGetUniformLocation),
   `DAT_14036df90` (glShaderSource), `DAT_14036d3c8` (glCompileShader),
   `DAT_14036d0a8` (glCreateShader), `DAT_14036dc98` (glCreateProgram),
   `DAT_14036d0a0` (glAttachShader), `DAT_14036d2d8` (glLinkProgram),
   `DAT_14036d570`/`DAT_14036ce68` (delete shader/program).

**Decoder `FUN_14006c190(int N, blob, out)`** @`0x14006c190`
(ev_41cd8c0a…) — literal algorithm, verified by re-implementing it over
`read_bytes` output (all 14 chunks decode to clean minified GLSL,
decoded length == N chars in every case):

```c
// keystream: 256 dwords at DAT_1402be270, index cycles mod 256
for (i = 0; i < N; i++) {
  uint w = *(uint*)(blob + 4*i) ^ *(uint*)(DAT_1402be270 + 4*(i & 0xFF));
  // count set bits of sign-extended low byte of w (32 single-bit tests
  // against a rotating 1<<k pattern, 16 iterations x 2):
  int cnt = popcount32((uint)(int)(int8_t)w);   // bits 8..31 = bit7 copies
  char c = ((uint8_t*)&w)[cnt % 3 + 1];          // bytes 1..3 (LE)
  if (c != 0) out += c;
}
out += CStringAt(DAT_14030a89c);   // empty in practice [M]
```

Decoded chunks (blob address, dwords `N`, destination local in
`FUN_1400837c0`, role by content head):

| Blob | N | Local | Content |
|---|---|---|---|
| `0x1402ef470` | 0xa3f (2623) | `local_330` | constants/helpers: `PI`, `V0..V7`, `tri_weight` |
| `0x1402fcaa0` | 0x2be (702) | `local_218` | jitter RNG (`jitter1..4`, tex_rand uniforms) |
| `0x1402d6200` | 0xa60 (2656) | `local_240` | sampling: cone/disc, `phase_ray`, `phase_mie` |
| `0x1402d91c0` | 0x646 (1606) | `local_100` | Cook/GGX helpers |
| `0x1402fb7e0` | 0x4b0 (1200) | `local_268` | globals: `world_scale`, `cell_sq`, `air_Ks/et/eg`, `hor_et` uniforms |
| `0x1402e49b0` | 0x2ab0 (10928) | `local_290` | core: `voxel()`, `ray_vs_cell`, `CorrectDepth`, `ray_vs_world` |
| `0x1402be670` | 0x213d (8509) | `local_2b8` | **prims: SPHR/CYLI/LEGO/CLAY/MC `ray_vs_prim`** |
| `0x1402f6c00` | 0x12f8 (4856) | `local_128` | **atmosphere + light sampling** |
| `0x1402dbd20` | 0x2323 (8995) | `local_150` | radiance helpers (`surface_n_to_rot` defines) |
| `0x1402ceb90` | 0x69e (1694) | `local_2e0` | view uniforms / `sample_ray` |
| `0x1402bdc80` | 0x17b (379) | `local_178` | `pt()` raycast wrapper + `main` (program for `ray_vs_world`-only path) |
| `0x1402f2b70` | 0x101b (4123) | `local_1a0` | full `pt()` radiance loop + `main` |
| `0x1402dabe0` | 0x44e (1102) | `local_1c8` | post (accum/tonemap uniforms) |
| `0x1402f1d70` | 0x380 (896) | `local_1f0` | bloom |

Exact concatenation order into the 3 programs (the `local_d0[]` arrays in
`FUN_1400837c0`) was **not** fully reconstructed [U]; roles above are by
decoded content. All formulas below are verbatim from the decoded text.

## 2. Q1 — Clay: trilinear corner-bit isosurface (no smin)

### 2.1 Prim selection [H]

Settings inner struct (`*(S+0)`, initialized by `FUN_140080ed0`
@`0x140080ed0`, ev_eeb77e13…): `int primMode@+0`, `char cubeFlag@+8`.
`FUN_1400837c0` (clay define @`0x140083c72`):

```c
if (cubeFlag != 0) emit "#define PRIM_CUBE\n";
else switch (primMode) {
  case 1: "#define PRIM_SPHR\n";  case 2: "#define PRIM_CYLI\n";
  case 3: "#define PRIM_LEGO\n";  case 4: "#define PRIM_CLAY\n";
  case 5: "#define PRIM_MC\n";    // case 0: no define (cube default)
}
```

Name↔mode setter `FUN_140123100` @`0x140123100` (ev_24d92f8d…):
`{"cube"→0, "sphr"→1, "cyli"→2, "lego"→3, "clay"→4, "mc"→5}`
(strings @`0x140311f8c`, `0x140317990`, `0x140315f10`, `0x140317998`,
`0x1403179a0`, `0x140315520`); stores to `*(int*)(doc+0xe28)` =
settings+0x00's target struct @+0; rebuild groups {3}→evt1,
{4,5}→evt2, {1,2}→evt3, {0}→evt0 via doc+0x1928 vcall slot +0x58.
Defaults (`FUN_140080ed0`): `primMode=0`, `cubeFlag=1` → cube.

### 2.2 The field: 8-bit corner mask per cell [H]

`voxel(pos)` (core chunk) returns `tex_df.xy` = `(id, scale)` sampled at
`(pos+0.5)·tex_df_inv_size` (sparse-LUT variant under `OPT_SPARSE`).
For clay/MC, `tex_df.x` is an **8-bit occupancy mask** of the cell's
corners, generated CPU-side by `FUN_140081680` @`0x140081680`
(ev_4ff6727c…), gated on `primMode−4 < 2` (clay/MC):

```c
for z in 0..sz-2: for y in 0..sy-2: for x in 0..sx-2:
  mask = 0;
  for k in 0..8:
    (dx,dy,dz) = CORNERS[k];            // table DAT_14035f5d4
    if (voxelData[x+dx, y+dy, z+dz] != 0) mask |= 1 << k;
  if (mask) store(mask at (x,y,z));      // FUN_14006d000(inner+0x16, ...)
```

Corner table `DAT_14035f5d4` (ev_eff237c2…, ev_0b4ddc3f… for the −1 slot):
triples in (first,second,third) component order =
`(0,0,0) (1,0,0) (0,1,0) (1,1,0) (0,0,1) (1,0,1) (0,1,1) (1,1,1)`,
i.e. **bit k ↔ corner V_k with bit = dx + 2·dy + 4·dz** — identical to the
shader's `V0..V7` (constants chunk) and to `trilinear_filter` indexing.
`mask == 255` (all corners solid) is the opaque sentinel (shader:
`id >= 255` fast path, §2.3). `tex_df.y` (cell scale) for clay cells is
assumed `1.0` [M]; the sparse-LUT (`tex_lut`, 8³ tiles) path exists but
was not traced [U].

`voxel_ct(pos)` (clay/MC only) samples `tex_ct` (per-voxel palette
index, same `(pos+0.5)·tex_df_inv_size` mapping) — used for the hit
material id, not for occupancy.

### 2.3 Ray–cell intersection (decoded GLSL, verbatim logic) [H]

Caller `ray_vs_cell` (core chunk): DDA over cells, **max 2048·3 = 6144
steps**; per visited cell: `local_o = o + dir·t_d − i_pos ∈ [0,1)³`,
`e = (0, min3((i_pos+i_next−o)·inv) − t_d)`, calls
`ray_vs_prim(local_o, dir, e, i_pos, id=vox.x, …)` when `scale < 0.5`
(single-voxel cells); on hit returns with `norm(out_n)`.

Clay `ray_vs_prim` (prims chunk @blob `0x1402be670`):

```glsl
#if defined(PRIM_CLAY)
float trilinear_filter(float v[8], vec3 p) {
  return mix(mix(mix(v[0],v[1],p.x), mix(v[2],v[3],p.x), p.y),
             mix(mix(v[4],v[5],p.x), mix(v[6],v[7],p.x), p.y), p.z);
}
float cubic_param(vec4 c, float t) { return c.x + t*(c.y + t*(c.z + t*c.w)); }
vec3 map_grad(float v[8], vec3 p) {          // analytic dT/dp over unit cell
  float x0 = mix(mix(v[0],v[2],p.y), mix(v[4],v[6],p.y), p.z);
  float x1 = mix(mix(v[1],v[3],p.y), mix(v[5],v[7],p.y), p.z);
  float y0 = mix(mix(v[0],v[4],p.z), mix(v[1],v[5],p.z), p.x);
  float y1 = mix(mix(v[2],v[6],p.z), mix(v[3],v[7],p.z), p.x);
  float z0 = mix(mix(v[0],v[1],p.x), mix(v[2],v[3],p.x), p.y);
  float z1 = mix(mix(v[4],v[5],p.x), mix(v[6],v[7],p.x), p.y);
  return vec3(x1-x0, y1-y0, z1-z0);
}
vec4 ray_cast_trilinear_coeff(vec3 o, vec3 dir, float v[8]) {
  float v0 = T(o), v1 = T(o+dir), v2 = T(o-dir), v3 = T(o+2*dir);
  float A = v0;
  float C = (v1+v2)*0.5 - A;
  float D = (v3 - v1 - v1 + A - C - C) * (1.0/6.0);
  float B = v1 - A - C - D;
  return vec4(A,B,C,D);                      // P(t) = A + B t + C t^2 + D t^3 ~ T(o + t*dir)
}
vec2 ray_vs_prim(o, dir, e, ipos, id, out_d, out_n) {
  if (id >= 255.0) return vec2(ID_AIR, voxel_ct(ipos));
  extract_bits(id);                          // v[k] = bit k of id (128,64,...,2,rem)
  vec4 coeff = ray_cast_trilinear_coeff(o, dir, v);
  coeff.x -= 0.5;                            // ISO = 0.5
  float v0 = P(e.x), v1 = P(e.y);
  if (v0 < 0.0) {                            // move bracket to a sign change
    if (solve_quadratics(coeff.yzw * vec3(1,2,3), eq))   // critical points of P
      for each root r in e.x..e.y: { vm = P(r);
        if (sign(v0)==sign(vm)) { e.x=r; v0=vm; } else { e.y=r; v1=vm; } }
    if (sign(v0) == sign(v1)) return AIR;    // no crossing in this cell
    for (i = 0; i < 10; i++) {               // 10 bisection steps
      mid = (e.x+e.y)*0.5; vm = P(mid);
      if (sign(v0)==sign(vm)) { e.x=mid; v0=vm; } else { e.y=mid; v1=vm; }
    }
  }
  vec3 loc = o + dir*e.x;
  out_d = e.x;
  out_n = -map_grad(v, loc);                 // unnormalized; caller norms it
  return vec2(ID_AIR, voxel_ct(ipos + nearest_lookup(loc)));
}
#endif
```

`solve_quadratics(c3, e)`: standard reduced quadratic
(`b/=2a; c/=a; d=b²−c`), linear fallback `|a|≤1e-6`, `|b|≤1e-6` → miss.
`nearest_lookup(loc)`: `argmax_k tri_weight(loc − V[7−k]) · v[k]` with
`tri_weight(w) = |w.x·w.y·w.z|` (constants chunk), returns corner offset
`V_k` — i.e. the occupied corner with maximal opposite-corner trilinear
weight; its `voxel_ct` is the hit material id.

Notes for Rust replication:

- The ray polynomial is a **Catmull-Rom-style cubic through samples at
  t = −1,0,1,2**, *not* the exact trilinear∩ray cubic (which is also
  cubic but with different coefficients). Bit-parity requires the
  approximation as written; exact-trilinear is a documented divergence.
- The `v0 < 0` guard: refinement/bisection only runs when the field at
  cell entry is negative; if `P(e.x) ≥ 0` the entered crossing is at
  `e.x` directly (hit at entry face) [H from code]. Sign equality after
  extremum refinement ⇒ miss.
- Normal is **not** normalized in `ray_vs_prim`; `ray_vs_cell` applies
  `norm(out_n)` (in-place normalize, `len>1e-6` guard) [H].
- There are **no** marching steps / step count in the SDF sense: the
  6144 cap is the DDA cell-traversal bound; the per-cell solver is the
  cubic + 10× bisection above.

### 2.4 Cell size: clay-independent; `cell_sq` formula (SPHR/CYLI) [H]

`FUN_140085a50` @`0x140085a50` (ev_c3cd7888…) uploads uniforms; key lines:

```c
float cell = *(float*)(S + 0x230);              // _cell (writer-verified)
cell_sq = (cell * 0.24990001 + 0.25) squared;   // glUniform1f("cell_sq")
if (primMode in {4,5} && cubeFlag == 0) {
  vol_origin_i -= 0.5 (per axis, before negation);
  depth_offset = 0x3a83126f;                    // 0.001f as vec2 w/ cell_sq
}
```

GLSL use: `PRIM_SPHR`: `rr = cell_sq`, sphere centre at cell centre
(`o -= 0.5`), radius = √cell_sq = `0.25 + 0.24990001·cell` ∈ [0.25, 0.4999]
for cell∈[0,1]; `PRIM_CYLI`: same `rr` on xy. `PRIM_LEGO`: constants
`rr = 0.3² = 0.09`, `h = 0.1875`. **Clay/MC never read `cell_sq`** [H].
The only clay-specific CPU adjustments are the `vol_origin −0.5` corner
alignment, `depth_offset = 0.001`, and a ground offset of `−0.005`
(`local_80`, exact field role [M]).

`_cell` field: settings+0x230 f32 (writer `_setting._cell`,
`FUN_140089ea0` @`0x140089ea0` ev_68057707…: `*(float*)(param_1+0x230)`);
XS descriptor `pt_cell` @`0x14011ec52` in `FUN_14011b9e0` (ev_0967a87f…):
range **[0, 1]**, default **1.0** (ctor `FUN_140082560`:
`*(param_1+0x46) = 0x3f800000`).

### 2.5 Q1 verdict

**[H]** Clay = per-cell trilinear isosurface (iso 0.5) of the 8 corner
occupancy bits; ray intersection by Catmull-Rom cubic along the ray +
derivative-extremum bracketing + 10 bisection iterations; normal =
−∇T (analytic trilinear gradient), normalized by `ray_vs_cell`; DDA cap
6144 cells; no sphere radius, no smooth-min `k`, no `_cell` dependence.
Mask generation: `FUN_140081680`; corner bits `dx+2dy+4dz`.

## 3. Q2 — Atmosphere sky mode

### 3.1 Settings layout (authoritative: writer/reader/init) [H]

Settings base `S` = `doc+0xe28`. Field offsets (byte, from
`FUN_140089ea0` writer ev_68057707…, `FUN_14008c7e0` reader
ev_c23ac59c…, ctor `FUN_140082560` ev_5d95c908…):

| Field | Offset | Type | Default |
|---|---|---|---|
| `_env._mode` | S+0x180 | i32 0..2 | 0 |
| `_inf._angle[0..1]` | S+0x184, S+0x188 | f32 deg | 50.0, 50.0 |
| `_inf._area` | S+0x18c | f32 | 0.07 |
| `_inf._k` | S+0x190..192 | u8×3 | (255,255,255) |
| `_inf._i` | S+0x194 | f32 | 0.7 |
| `_inf._disk` | S+0x198 | i32 | 0 |
| `_uni._k` | S+0x19c..19e | u8×3 | white |
| `_uni._i` | S+0x1a0 | f32 | 0.7 |
| `_ibl._i` / `_rot` | S+0x1e8 / S+0x1ec | f32 | 1.0 / 0.0 |
| `_fog_uni._k` | S+0x200..202 | u8×3 | white |
| `_fog_uni._d` | S+0x204 | f32 | 0.0 |
| `_fog_uni._g` | S+0x20c | f32 | 0.0 |
| `_ground._hor` | S+0x210 | f32 | 0.1 |
| `_atm._ray_k` | S+0x214..216 | u8×3 | (45,104,255) |
| `_atm._ray_d` | S+0x218 | f32 | 0.4 |
| `_atm._o3_k` | S+0x21c..21e | u8×3 | (105,255,110) |
| `_atm._o3_d` | S+0x220 | f32 | 0.0 |
| `_atm._mie_k` | S+0x224..226 | u8×3 | (255,255,255) |
| `_atm._mie_d` | S+0x228 | f32 | 0.4 |
| `_atm._mie_g` | S+0x22c | f32 | 0.85 |
| `_cell` | S+0x230 | f32 | 1.0 |
| `_gam` | S+0x148 | f32 | 2.2 |
| flags (engine bits) | S+0x234 | u32 | −1 (recomputed per rebuild) |

XS descriptor ranges (`FUN_14011b9e0` ev_0967a87f…):
`pt_ray_d/pt_o3_d/pt_mie_d` [0,1]; `pt_mie_g` [−0.8, 0.9];
`pt_sun_p` [−90,90]; `pt_sun_y` [0,360]; `pt_sun_area` [0,1];
`pt_isun/pt_isky/pt_ibl_i` [0,5]; `pt_env` [0,2].
Reader clamps (`FUN_14008c7e0` `_atm` branch @`0x14008d648`):
`_mie_g` → parsed ? clamp-to-[0,0.99] (outside/parse-fail ⇒ **0.0**) :
unchanged; all other `_atm` fields plain parse, **no clamp observed** [M].
`_env` mode clamp 0..2 (report 13). Writer dict order for `_atm`
(observed): `_type, _ray_d, _ray_k, _mie_g, _o3_d, _mie_d, _mie_k, _o3_k`.

### 3.2 CPU uniform computation [H]

`FUN_1400864e0` @`0x1400864e0` (ev_3168312d…; assembly-verified call
sites @`0x140086716`…), gated on engine flag bit 0x10
(`(flags>>0x10)&1`, i.e. `OPT_ATMO` built §3.3).
`FUN_14023e410` = `powf`, `FUN_140257050` = `logf` (vectorized MSVC
intrinsics; identities by series/branch analysis of their bodies).
Constants (read from `.rdata`): base `10.0f` @`0x140319f28`
(ev_8377afdb…), exponent scale `1.5f` @`0x140319e38` (ev_0f51ddd5…),
`0.05f` @`0x140319d6c` (ev_a4726673…), `0.0033333334f` @`0x140319d54`
(ev_3e6f66cd…), `1e-6f` @`0x140319d40` (ev_a84790a0…),
`10000.0f` @`0x140319f9c` (ev_7c9c6026…), `255.0f` @`0x140319f70`.

```rust
fn clamp01(x: f32) -> f32 { x.clamp(0.0, 1.0) }   // byte/255 then minss/maxss chain
let ray = col(_ray_k) * (powf(10.0, 1.5*_ray_d) - 1.0) * 0.05;        // -> uniform k_ray
let mie = col(_mie_k) * (powf(10.0, 1.5*_mie_d) - 1.0) * 0.0033333334; // -> uniform k_mie (1/300)
let o3  = col(_o3_k ) * (powf(10.0, 1.5*_o3_d ) - 1.0) * 0.05;        // extinction only
let k_ext = ray + 1.1*mie + o3;                                        // -> uniform k_ext
let m = max(ray.rgb, mie.rgb);              // o3 EXCLUDED (MAXSS chain @0x1400869d5)
let r_h = vec2(10000.0, 10000.0 + ln((m + 1e-6) / 1e-6));              // -> uniform R_H
g_mie = _mie_g;                                                         // raw -> uniform g_mie
```

Also in the same function: `Le` (mode-0 sky) =
`pow(col(_uni_k)/255, _gam) · _uni_i`, zeroed when `_env._mode != 0`;
`air_Ks/air_et/air_eg` from `_fog_uni` (`air_et = _d·0.001`, `air_eg = _g`
raw); `hor_et = _hor·0.0005`. **Defaults evaluated**:
ray factor `(10^0.6−1)·0.05 ≈ 0.14905` → `k_ray ≈ (0.0263, 0.0608, 0.1491)`;
mie factor `(10^0.6−1)/300 ≈ 0.009937` → `k_mie ≈ (0.00994,)³`×white;
`k_o3 = 0`; `k_ext ≈ (0.0372, 0.0717, 0.1600)`; `m ≈ 0.14905`;
`R_H.y ≈ 10000 + ln(149054) ≈ 10011.91` [M arithmetic].

Sun uniforms — `FUN_140086d50` @`0x140086d50` (ev_0fb3c60c…) and
`FUN_1401419e0` @`0x1401419e0` (ev_a0af98bd…):

```rust
let a0 = _angle[0] * DEG2RAD;  let a1 = _angle[1] * DEG2RAD;  // DEG2RAD @0x140319d64 = pi/180
sun_dir0 = normalize(vec3(sin(a1)*cos(a0), -cos(a1)*cos(a0), sin(a0))); // x,y asm-verified [H]; z [M]
sun_rot  = orthonormal_basis(sun_dir0);       // columns built by cross w/ dominant axis; sun_rot[2] = dir
sun_I    = pow(col(_inf_k)/255, _gam) * (5.0 * _inf_i);   // x2.0 if _env._mode == 1
SUN_TOTAL= max(sun_I.rgb) -> S+0x308          // for light masks (FUN_140085d30)
sun_cmax = cosf(_inf._area * 20.0 * DEG2RAD); // FUN_1402565e0 = cosf [H by small-arg series 1-x^2/2,
                                              //  ev_990b4481...]; call @FUN_1401419e0
```

Default sun: `a = (50°,50°)` → dir ≈ `(0.4924, −0.4132, 0.7660)`;
`sun_I = 1·(5·0.7) = 3.5` (mode 0/2) or `7.0` (mode 1);
`sun_cmax = cos(1.4°) ≈ 0.99970` (cone half-angle ≈1.4°).

### 3.3 Engine-flag gating (`FUN_1400837c0`) [H]

```c
if (_inf._i > 0 && max(_inf._k)/255 > 0) {
  flags |= 0x4000;                                   // OPT_SUN
  if (_inf._disk != 0 && _inf._area > 0) flags |= 0xc000;  // + OPT_SUN_DISK (0x8000)
  if (_env._mode == 1) flags |= 0x10000;             // OPT_ATMO
}
if (_env._mode == 2 && _ibl._i > 0) flags |= 0x20000;        // OPT_IBL
if ((flags & 0xa0000000) != 0) emit "#define OPT_MARCH\n";   // bits 29/31 (surface types)
```

GLSL dispatch (atmosphere chunk): `OPT_ATMO && OPT_SUN` →
`light_sky(dir) = sun_I · in_scatter(dir, sun_dir_sampled)`
(`sun_dir` re-sampled in the `sun_cmax` cone per call, `pdf_o = 0`);
`OPT_IBL` → texture sky; else `light_sky = Le` (uniform).
`light_sun(dir)`: cone-pdf × `sun_I · out_scatter(dir)` when
`dot(dir, sun_rot[2]) > sun_cmax`, else 0 (disk path [M]).

### 3.4 GLSL atmosphere, verbatim [H]

From the decoded atmosphere chunk (blob `0x1402f6c00`) + sampling chunk
(blob `0x1402d6200`, phases). `R = R_H.x` = 10000, top `R_H.y` above.

```glsl
uniform vec3 k_ray, k_mie, k_ext; uniform float g_mie; uniform vec2 R_H;
float density(vec3 p) { return exp(-max(length(p) - R_H.x, 0.0)); }   // scale height = 1 unit
float optic(vec3 o, vec3 dir, float t, float end) {                    // 8 midpoint steps
  float len = (end - t) / 8.0; t += 0.5*len; float sum = 0.0;
  for (int i = 0; i < 8; i++, t += len) sum += density(o + dir*t);
  return sum * len;
}
float ray_vs_sphere_exit(vec3 p, vec3 dir, float r) {                  // core chunk
  float b = dot(p,dir), c = dot(p,p) - r*r;
  return max(-b + sqrt(max(b*b - c, 0.0)), 0.0);
}
vec3 in_scatter(vec3 dir, vec3 l) {
  vec3 o = vec3(0.0, 0.0, R_H.x);                 // observer ON the planet surface
  float len = ray_vs_sphere_exit(o, dir, R_H.y) / 16.0;
  float n = 0.0, seg_t = 0.0; vec3 sum = vec3(0.0);
  for (int i = 0; i < 16; i++, seg_t += len) {    // 16 segments, jittered sample/segment
    float t = len * jitter1(dices[i].x);
    vec3 p = o + dir*(seg_t + t);
    float den = density(p);
    float n0 = den * t;
    float n1 = optic(p, l, 0.0, ray_vs_sphere_exit(p, l, R_H.y));
    sum += den * exp(-(n + n0 + n1) * k_ext);
    n += den * len;
  }
  sum *= len;
  float c = dot(dir, l), cc = c*c;
  return sum * (k_ray*phase_ray(cc) + k_mie*phase_mie(g_mie, c, cc));
}
vec3 out_scatter(vec3 dir) {
  vec3 o = vec3(0.0, 0.0, R_H.x);
  float n = optic(o, dir, 0.0, ray_vs_sphere_exit(o, dir, R_H.y));
  return exp(-n * k_ext);
}
float phase_ray(float cc) { return (3.0/(16.0*PI)) * (1.0 + cc); }
float phase_mie(float g, float c, float cc) {
  float gg = g*g, gc = g*c; float t = 1.0 + gg - gc - gc; t *= sqrt(t);   // (1+g^2-2gc)^1.5
  return (3.0/(8.0*PI)) * (1.0-gg)*(1.0+cc) / ((2.0+gg)*t);
}
```

There is **no** user-visible gradient, horizon-colour term, or sun-halo
exponent in this path beyond the cone/Mie terms above: the "halo" is
exactly `k_mie·phase_mie(g,c,c²)` + the `sun_I·in_scatter` scale, and
the disk is the `sun_cmax` cone in `light_sun`/`sample_light_sun`.
Fog is separate (`OPT_FOG`: `air_et = _fog_d·0.001`, `hor_et = _hor·0.0005`).

### 3.5 Q2 verdict

**[H]** Sky = `Le` (mode 0) | `sun_I·in_scatter` (mode 1, OPT_ATMO+OPT_SUN)
| IBL texture (mode 2). Atmosphere = the 16×8 integrator above with
`density = exp(−max(r−10000,0))`, phases as written, CPU coefficients
`k_ray/k_mie/k_ext/g_mie/R_H` per §3.2, defaults per §3.1. Sun direction
from `_inf._angle` degrees via `(sin a1·cos a0, −cos a1·cos a0, sin a0)`,
intensity `pow(_k/255,_gam)·5·_inf_i` (×2 in mode 1), disk cone
`cos(20°·_area)`.

## 4. TODO for vox-ice

### `crates/vox-render/src/sdf.rs` (Clay)

Current approximations to **replace**: `SdfShape::Clay` uses sphere
radius `0.62·radius_scale` + polynomial `smin(k=0.45·radius_scale)`
(`sdf.rs:98-112`) — neither exists in the original.

1. Implement the trilinear field: per-cell mask
   `bits = Σ occupied(x+dx,y+dy,z+dz) << (dx + 2dy + 4dz)`;
   `T(p)` trilinear on `[0,1]³` (corner order V0..V7 as §2.2);
   iso `0.5`; `mask==255` ⇒ opaque cell (material = cell voxel).
2. Ray–cell solver: replicate `ray_cast_trilinear_coeff`
   (Catmull-Rom stencil `o−d, o, o+d, o+2d`) + `coeff.x −= 0.5`,
   derivative-root bracket refinement, no-crossing miss,
   **10 bisection iterations**; normal `−∇T(p)` analytic (formulas
   §2.3) then normalize. Decide explicitly: parity (approx cubic) vs
   exact trilinear∩ray (also cubic, different coefficients) — pick
   parity for the reference look; document if exact is chosen.
3. Material id on hit: replicate `nearest_lookup`
   (`argmax |Π(loc−V[7−k])|·v[k]` → corner voxel) or nearest occupied
   corner; document any simplification.
4. Cell size: clay gets **no** cell dependence. Fix Sphere/Cylinder
   radius from `0.55·radius_scale` to `0.25 + 0.24990001·cell`
   (cell∈[0,1], default 1.0 → 0.4999); `Cylinder` keeps xy-radius only.
   Keep DDA cap 6144 cells; add clay `depth_offset = 0.001` analogue
   if the tracer needs an entry epsilon (document as vox-ice policy).
5. Tests: single voxel (mask=1 at one corner → small corner blob),
   2×1×1 pair (saddle at cell edge, iso crossing midpoint),
   filled 2³ block (mask 255 interior, trilinear shell outside),
   gradient-direction check vs finite differences.

### `crates/vox-render/src/pt/trace/environment.rs` (Atmosphere)

Current `SkyMode::Atmosphere` = gradient + `pow(dot,6)·0.30` glow +
6× sun disk (`environment.rs:21-34`) — **replace entirely**:

1. Modes: `Uniform → Le` (single colour, mode 0),
   `Atmosphere → sun_I · in_scatter` (mode 1), IBL unchanged.
   `Gradient`/`sky_top`/`sky_bottom` have no PT-shader counterpart —
   remove from the PT path (keep only if another renderer uses them;
   check callers first [U]).
2. Port `in_scatter`/`out_scatter`/`optic`/`density`/`phase_ray`/
   `phase_mie` literally (16 segments — jitter optional in CPU tracer
   but keep segment count; 8 optic steps; `R=10000`, `R_H.y` formula;
   phases §3.4). CPU-side coefficients per §3.2
   (`pow(10, 1.5·d)`, scales 0.05 / 1⁄300 / 0.05, `k_ext` 1.1 weight,
   `m` excludes ozone, `1e-6` floor).
3. Sun: `sun_I = pow(k/255, gam)·5·_i` (×2 in atmosphere mode),
   `sun_dir` from degrees-pair via §3.2 formula,
   `sun_cmax = cos(20°·_area)`; disk = cone test (replace fixed
   `sun_radius_deg` disc + 6× weight with `light_sun` semantics or
   document the simplification).
4. Defaults (§3.1) for `PtOpts`/settings: ray_d/mie_d 0.4, o3_d 0.0,
   mie_g 0.85, ray_k (45,104,255), o3_k (105,255,110), mie_k white,
   env mode 0, inf (0.7, white, 50°, 50°, 0.07, disk off), uni (0.7,
   white), gam 2.2. Fog: `air_et = d·0.001`, `hor = hor·0.0005`
   (align existing `fog_density` scaling).
5. Tests: default atmosphere at zenith vs horizon (finite, blue-shifted
   horizon), `sun_I` scaling linearity, `k_ext` transmittance
   `exp(−n·k_ext)` conservation, mode-0 uniform regression.

## 5. Limitations / unknowns

- **Chunk assembly order** into the 3 PT programs (exact `local_d0[]`
  sequences in `FUN_1400837c0`) not reconstructed; chunk roles are by
  decoded content [U]. The bloom/post programs were not needed here.
- **`pdf_cone_uniform(cmax)`** exact formula (sampling chunk tail) not
  extracted [U]; `sun_cmax` itself is exact.
- **Sun basis columns**: `sun_rot[2] = sun_dir` is certain from shader
  use [H]; tangent columns (`s = cross(n, e_k)`, `t = cross(s, n)` with
  dominant-axis `e_k`) read at pattern level [M]; `sun_dir0` z-component
  `sin(a0)` inferred from the (x,y) pattern [M].
- **`tex_df.y` scale for clay** assumed 1.0 (sparse-LUT path untraced);
  mask-builder upload (`FUN_140016a50` GL enums) read at call level [M/U].
- **Decoder trailer** string at `DAT_14030a89c` assumed empty [M]
  (first byte(s) zero; all chunks decode cleanly without it).
- **`_mie_g` reader clamp** (outside [0,0.99] ⇒ 0.0) is [H] code-wise;
  whether the XS apply path (`FUN_140142ba0`, range [−0.8,0.9]) can
  produce values the reader would zero is [U].
- **`OPT_SCALE`** gating field (world_scale≠1 condition) in
  `FUN_1400837c0` (`param_1[10]` char) not pinned to a settings name [U];
  clay formulas above are in volume (voxel) space regardless.
- **Horizon band / `eval_light_sky`** (radiance chunk `0x2323…`)
  not extracted [U]; `hor_et` uniform formula is [H].
- Settings *field names* beyond the `_atm/_env/_inf` keys are inferred
  from writer/reader use [M]. Ghidra prototype losses noted in the text
  (`powf`/`logf`/`sinf`/`cosf` argument elision) were resolved from
  assembly call-site register setup where stated.
