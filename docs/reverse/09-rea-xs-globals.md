# XS shader globals: `i_rand`, `i_axis`, `i_mirror`, `i_iter` — REA report

Target (read-only, never executed): `MagicaVoxel-0.99.7.1-win64/MagicaVoxel.exe`,
PE32+ x86-64, ImageBase `0x140000000`,
SHA-256 `cfdf78ad4695912e1635b98c762f8793334c554e9b2e6bb7d1f8ec3af3ac69af`.
Provider: Ghidra 12.2 via REA. Session Evidence exported to
`/tmp/opencode/rea-evidence-xs-globals.json` (545 records).

## 1. Registration: exact strings and GLSL types [H]

Source of truth in the binary is the uniform declaration block at **`0x140313840`**
(368 bytes), plus the alias block at **`0x140313740`** and one standalone
name string per uniform (used by the `glGetUniformLocation`-equivalent calls):

```glsl
uniform vec3 i_volume_size;   uniform float i_color_index;
uniform int  i_num_color_sels; uniform float i_color_sels[256];
uniform vec3 i_mirror;        uniform vec3 i_axis;
uniform float i_args[16];     uniform float i_frame;
uniform float i_num_frames;   uniform vec4 i_rand;
uniform float i_iter;
float voxel( vec3 v ); float color_sel( float index ); vec4 palette( float index );
```

| Name (exact) | Standalone string addr | GLSL type | Notes |
|---|---|---|---|
| `i_mirror` | `0x1403142b0` | `vec3` | alias `#define iMirror i_mirror` |
| `i_axis` | `0x1403142bc` | `vec3` | alias `#define iAxis i_axis` |
| `i_frame` | `0x1403142d0` | `float` | alias `#define iFrame i_frame` |
| `i_num_frames` | `0x1403142d8` | `float` | alias `#define iNumFrames i_num_frames` |
| `i_rand` | `0x1403142e8` | **`vec4`** (not vec3) | alias `#define iRand i_rand` |
| `i_iter` | `0x1403142f0` | **`float`** (not int) | alias `#define iIter i_iter`; exact name is `i_iter` — no `xs_iter` string exists in this inventory [H] |

The standalone names sit in one table at `0x140314290…0x140314320`
(`i_volume_size`, `i_color_index`, `i_mirror`, `i_axis`, `i_args`, `i_frame`,
`i_num_frames`, `i_rand`, `i_iter`, `i_num_color_sels`, `i_color_sels`). [H]

Upload mechanics (both setter functions): `loc = (*DAT_14036d228)(program, "name")`
then a uniform upload through a function-pointer table —
`DAT_14036e108` (float, count=1) for `i_frame`/`i_num_frames`/`i_color_index`/`i_iter`,
`DAT_14036d098` (vec3, count=1) for `i_mirror`/`i_axis`/`i_volume_size`,
`DAT_14036d9e0` (vec4, count=1) for `i_rand`, `DAT_14036dc58` (int, count=1) for the
texture-unit samplers and `i_num_color_sels`, `DAT_14036daf0` (vec2) for
`i_image_buffer_size`. [H for calling convention/arity; M for the exact
`glUniform*` symbol names — the pointers are dynamically loaded and
`find_xrefs_to_name("glUniform3fv")` etc. resolve as not-found.]

## 2. The two setter functions

There are exactly two code sites that upload these uniforms (xrefs to each
name string return exactly two code addresses). [H]

### B — iterative VoxelShader path: `FUN_1400bc2d0` (`0x1400bc2d0–0x1400bd33d`)

`void FUN_1400bc2d0(this, volume_size*, dst_buffer*, GLuint* program, uint iter_count)`

- Reached only via wrapper `FUN_1400bc050` (itself a vtable method; xrefs are
  data/vtable entries at `0x14033d8f8`, `0x14033d934`, … — no direct callers).
- Wrapper branch 1 (`*(char*)(this+0x1b9) != 0`, the constructor default):
  args copied from the global args vector at `DAT_14036e878` (stride `0x60`),
  then `FUN_1400bc2d0(this, p2, p3, &DAT_14036e890_program, DAT_14036e8b8_iter_count)`.
- Wrapper branch 2: validates/clamps the saved command's arg descriptors
  (`this+0x1e8` vector, stride `0x60`; min/max/value at `+0x48/+0x4c/+0x50`),
  then `FUN_1400bc2d0(this, p2, p3, this+0x1e0_program, *(uint*)(this+0x21c))`.
- Inside B: all uniforms are uploaded **once before** the iteration loop,
  except `i_iter`, which is uploaded **inside** the loop before each draw.
  The loop ping-pongs between two FBO textures (`iter & 1`), draws with
  `FUN_140017520`, and finally `glGetTexImage`s the result into the dst buffer.
  **Constant per B call (per map() evaluation), never per voxel.** [H]

### A — single-pass path: `FUN_14007b1a0` (`0x14007b1a0–0x14007c08c`)

`void FUN_14007b1a0(gpu_ctx, GLuint* program, dst_buffer*, bounds_int6*)`

- Reached via wrapper `FUN_1401060a0` (vtable method), with
  `gpu_ctx = *(owner+0x50) + 0x6d0`, program `&DAT_14036e890`, only when that
  global program is non-zero and the owner box (`owner+0x1b8…0x1f8`) is valid.
- Single draw, no loop, no RNG step: `i_rand = vec4(0)`, `i_iter = 0.0`,
  `i_frame = 0.0`, `i_num_frames = 1.0`. [H, assembly at `0x14007bd5d`
  (`MOV [RBP-0x78],0; MOV [RBP-0x80],0` = 16 zero bytes), `0x14007bd8d`
  (`MOV [RSP+0x4c],0`), `0x14007bd0b`/`0x14007bd34` (0.0 / `0x3f800000`=1.0)]

For context, `i_frame`/`i_num_frames` have **no other setters in the binary**
(xrefs to `0x1403142d0`/`0x1403142d8` are only in A and B), and both paths set
`i_frame = 0.0f`, `i_num_frames = 1.0f` (B assembly: `0x1400bce95
MOV [RSP+0x54],0`; `0x1400bcebe MOV [RSP+0x54],0x3f800000`). [H]
So whatever animation the XS `map()` API expects, these two GPU paths always
present frame 0 of 1.

## 3. `i_mirror` and `i_axis` [H storage, H independence, M UI meaning]

Both paths upload the **same six global ints**, converted int→float per
component (`MOVD XMM0,[global]; CVTDQ2PS; MOVSS [stack]` — A at
`0x14007bc3b…0x14007bcc2`, B at `0x1400bced…0x1400bce74`), count=1 vec3 upload.
No arithmetic, no derivation of one from the other. [H]

Storage: `int32` settings at `DAT_14036e2c0`:

| Address | Setting label (string) | Uploaded as |
|---|---|---|
| `0x14036e2c0` | `b_mirror_x` (`0x140317fe0`) | `i_mirror.x` |
| `0x14036e2c4` | `b_mirror_y` (`0x140317ff0`) | `i_mirror.y` |
| `0x14036e2c8` | `b_mirror_z` (`0x140318000`) | `i_mirror.z` |
| `0x14036e2cc` | `b_axis_x` (`0x140318010`) | `i_axis.x` |
| `0x14036e2d0` | `b_axis_y` (`0x140318020`) | `i_axis.y` |
| `0x14036e2d4` | `b_axis_z` (`0x140318030`) | `i_axis.z` |

- Labels read from `0x140317fc0` bytes: `b_geo, b_obj, b_mode, b_type,
  b_mirror_x, b_mirror_y, b_mirror_z, b_axis_x, b_axis_y, b_axis_z,
  b_wrap_space_x, …` [H]
- Registration: in the huge settings function `FUN_14011b9e0`, six times:
  `LEA RDX,[&global]; LEA RCX,[RBP+0xc10]; CALL 0x1401429f0` (e.g.
  `0x140121626` mirror_x … `0x1401218f0` axis_z) followed by a label-string
  call — i.e. each global's **address is bound as an editable setting
  variable**. User edits / config load write through that pointer. [H]
- Defaults: all zero. File bytes at `0x14036e2b0…` are zero, and global init
  `FUN_14006e510` zeroes them again (`0x14006e567 MOVUPS [0x14036e2c0],xmm0`
  (16 bytes) + `MOV [0x14036e2d0],0`; second path `0x14006eb1b
  MOVDQA [0x14036e2c0],xmm0`). [H]
- No other direct writers were found among the analyzed xrefs to these
  addresses (other than init zeroing and the settings binding): remaining
  references are reads (viewport/editor mirror helpers) and address-taken
  registrations. [M — bounded by Ghidra xref inventory]

Semantics — **flags, not plane positions** [H against the "axis = plane
position" hypothesis]:
- CPU transform `FUN_14005a040` (called from `FUN_140105e00` with
  `mirror=&copy(b_mirror)`, `axis=&DAT_14036e2cc`): per component,
  `axis[i] != 0` resets that axis' bounds to the full `[0, size[i]-1]`, and
  the effective mirror mask is `mirror[i] & ~axis[i]` (bitwise on the int
  values). This only behaves sensibly for exact 0/1 ints.
- `FUN_1400fe310` likewise builds `mirror & ~axis` component-wise.
- `FUN_140108650` embeds a helper shader using `mirror` as a 0/1 mix factor
  (`src_p = mix(src_p0, src_p1, w * mirror)` with tile-parity `w`) and uploads
  `vec3(float(0<b_mirror_x), float(0<b_mirror_y), float(0<b_mirror_z))`.
- `i_axis` is therefore an **independent per-axis boolean setting**
  (0.0/1.0 as uploaded), **not** derived from `i_mirror` and **not** a
  coordinate. Its exact editor-UI label/wording beyond the string `b_axis_*`
  is [U] from static analysis alone; its code-level effect is the
  bounds-reset + mirror-suppression above. [M]

Timing: read+uploaded once per A/B call, before the draw(s). Constant for the
whole pass; changes only when the user edits the mirror/axis settings. [H]

## 4. `i_iter` [H]

- Type `float` (§1). 
- **B path:** set inside the iteration loop, before each ping-pong draw:
  counter `u32` → `MOVD XMM0,EDI; CVTDQ2PS; MOVSS [RSP+0x54],XMM0` at
  `0x1400bcfe0`, upload at `0x1400bcffd…` (`"i_iter"` at `0x1400bcfed`).
  Values: `0.0, 1.0, …, float(iter_count-1)`. If `iter_count == 0` the loop
  body (and thus any `i_iter` upload) never runs. [H]
- **A path:** hard `0.0f` once. [H]
- Count source (B): `this+0x21c` in wrapper branch 2, default **1**
  (constructor `FUN_1400bbf20`: `*(u32*)(this+0x21c) = 1`); global
  `DAT_14036e8b8` (zero-initialized) in wrapper branch 1. [H for the field
  default; M for who sets `DAT_14036e8b8` at runtime — xrefs at
  `0x14006ec26`, `0x1400bbb39`, `0x140120ae3` were not fully traced.]

## 5. `i_rand` [H algorithm; U reseeding]

Type `vec4`. **Not** three successive `rand()` calls, and not per-voxel. [H]

### B path (the VoxelShader command path)

Once per B call, before the iteration loop (constant across all iterations
and all voxels of that pass):

```asm
0x1400bcee7  LEA RCX,[RBX+0x1a8]     ; RBX = this (MV_CMD_VoxelShader*)
0x1400bcee8  LEA RDX,[RSP+0x78]      ; out vec4 buffer
0x1400bcef3  CALL 0x140002410        ; rng step
             ... glGetUniformLocation("i_rand") ...
0x1400bcf14  CALL qword ptr [0x14036d9e0]  ; vec4 upload, count=1, ptr=out
```

`FUN_140002410(uint state[4], float out[4]) -> out` — one step of a
xorshift128-style generator. Pseudocode (confirmed instruction-by-instruction
in assembly `0x140002410–0x14000252a`, shifts `0xb`=11 and `>>8`,
mask `0x7fffff`, double constant at `0x140319d98` = 2⁻²³):

```
t0 = s0 ^ (s0<<11);  t1 = s1 ^ (s1<<11);  t2 = s2 ^ (s2<<11);  t3 = s3 ^ (s3<<11)
n0 = ((s3>>11) ^ t0)>>8 ^ s3 ^ t0;   s0 = n0
n1 = ((n0>>11) ^ t1)>>8 ^ n0 ^ t1;   s1 = n1
n2 = ((n1>>11) ^ t2)>>8 ^ n1 ^ t2;   s2 = n2
n3 = ((n2>>11) ^ t3)>>8 ^ n2 ^ t3;   s3 = n3
f(x) = (float)( (double)(x & 0x7FFFFF) * 2^-23 )        // in [0, 1-2^-23]
out = ( f(n3), f(n2), f(n1), f(n0) )                    // note: reversed
```

An inlined copy of the same recurrence exists in `FUN_140087570`
(uniforms `"dices"`/`"lobes"`), corroborating the operation order. [H]

Seed — constructor `FUN_1400bbf20` (allocates `0x220` bytes, sets
`*this = MV_CMD_VoxelShader::vftable`):

```
*(u32*)(this+0x1a8) = 0x11     ; 17
*(u32*)(this+0x1ac) = 0x3b     ; 59
*(u32*)(this+0x1b0) = 0x67     ; 103
*(u32*)(this+0x1b4) = 0x9d     ; 157
*(u16*)(this+0x1b8) = 0x0101   ; bytes [+0x1b8]=1, [+0x1b9]=1 (wrapper branch-1 flag)
*(u32*)(this+0x21c) = 1        ; default iter count
```

i.e. initial state **`{17, 59, 103, 157}`**, no `time()`/`rand()`/`srand`
seeding found, and the classic Marsaglia seed immediates
(`362436069`, `521288629`, `88675123`) do **not** occur as instructions in
this binary (only `123456789` occurs, in unrelated functions). [H for
constructor; H for absence of those immediates in the searched inventory]

The state **persists in the command object** and advances by exactly one
step per B call (per map evaluation), so successive applies on the same
object produce successive deterministic values. Verified by executing the
recovered recurrence in Python:

```
state0 {17,59,103,157}
  call1 -> state {0x8804,0x151e7,0x26ab8,0x686cd}
           i_rand = (0.05098879, 0.01888180, 0.01031196, 0.00415087)
  call2 -> i_rand = (0.05200934, 0.01921618, 0.55106819, 0.51899350)
  call3 -> i_rand = (0.85489190, 0.42929757, 0.18557870, 0.25763047)
```

### A path

`i_rand = (0.0, 0.0, 0.0, 0.0)` — two zero qword stores, vec4 upload. [H]

### What is unknown about `i_rand` [U]

1. Whether anything **re-seeds** `this+0x1a8` after construction (e.g. on
   command load/deserialize from a `.vox`/history blob, or a UI "randomize"
   action). No such store to `+0x1a8` with an immediate was found in the
   bounded instruction search (332 instructions reference displacement
   `0x1a8` across all structs; none is an immediate store, and the
   VoxelShader-cluster functions found by intersecting `0x1a8`/`0x21c`
   references are the constructor and unrelated classes). Serialization of
   the whole `0x220`-byte object would silently overwrite the state —
   not traced. [U]
2. The exact runtime symbol names behind the GL function-pointer table
   (§1). Arity/types of the uploads are nonetheless certain from the call
   sites and GLSL declarations. [M/U]

## 6. Rust-ready semantics (clean-room)

```rust
pub struct XsGlobals {
    pub mirror: [f32; 3],   // b_mirror_x/y/z settings, each 0.0 or 1.0
    pub axis:   [f32; 3],   // b_axis_x/y/z settings, each 0.0 or 1.0, INDEPENDENT of mirror
    pub rand_state: [u32; 4], // per-VoxelShader-command, init [17, 59, 103, 157]
    pub iter_count: u32,    // default 1
}

fn rng_step(s: &mut [u32; 4]) -> [f32; 4] {
    let t = |x: u32| x ^ (x << 11);
    let (t0, t1, t2, t3) = (t(s[0]), t(s[1]), t(s[2]), t(s[3]));
    let n0 = ((s[3] >> 11) ^ t0) >> 8 ^ s[3] ^ t0;
    let n1 = ((n0 >> 11) ^ t1) >> 8 ^ n0 ^ t1;
    let n2 = ((n1 >> 11) ^ t2) >> 8 ^ n1 ^ t2;
    let n3 = ((n2 >> 11) ^ t3) >> 8 ^ n2 ^ t3;
    *s = [n0, n1, n2, n3];
    let f = |x: u32| ((x & 0x7f_ffff) as f64 * (1.0 / 8_388_608.0)) as f32;
    [f(n3), f(n2), f(n1), f(n0)]   // reversed component order!
}
```

Per map() evaluation (B semantics — the one a clone should implement):

- `i_mirror = mirror` (settings ints cast to `f32`, verbatim; do **not**
  compute plane positions, do **not** AND with axis on the GPU path).
- `i_axis = axis` (independent settings, verbatim).
- `i_rand = rng_step(&mut state)` advanced **exactly once**, uploaded once;
  constant for every iteration and every voxel of this evaluation.
- `i_frame = 0.0`, `i_num_frames = 1.0` (both observed GPU paths).
- For `iter in 0..iter_count`: set `i_iter = iter as f32`, then evaluate/draw
  (ping-pong). With `iter_count = 1` (default) user code sees `i_iter = 0.0`.

Single-pass/preview path (A semantics, only if the clone replicates it):
`i_rand = [0.0; 4]`, `i_iter = 0.0`, one evaluation, no state advance.

Unresolved for a clone to decide pragmatically: reseeding on load [U, §5];
`DAT_14036e8b8` preview iteration count source [M, §4]. Everything else
above is [H].

## 7. Key addresses

| Address | Role |
|---|---|
| `0x140313740` / `0x140313840` | alias `#define` block / GLSL uniform declarations |
| `0x1403142b0` `…2bc` `…2d0` `…2d8` `…2e8` `…2f0` | name strings `i_mirror` `i_axis` `i_frame` `i_num_frames` `i_rand` `i_iter` |
| `0x14036e2c0…0x14036e2d4` | `b_mirror_x/y/z`, `b_axis_x/y/z` int settings |
| `0x140002410` | xorshift128-style step → `vec4` in `[0,1)` |
| `0x1400bbf20` (`MV_CMD_VoxelShader` ctor) | seed `{17,59,103,157}`, `iter=1`, alloc `0x220` |
| `0x1400bc050` | VoxelShader apply wrapper (2 branches) |
| `0x1400bc2d0` | **B**: iterative setter+loop (`i_iter` in-loop at `0x1400bcfe0`) |
| `0x14007b1a0` | **A**: single-pass setter (`i_rand=0`, `i_iter=0`) |
| `0x1401060a0` | A wrapper (vtable method) |
| `0x14006e510` | global init (zeroes mirror/axis settings) |
| `0x14011b9e0` (+`0x140121626…`) | settings registration binding `&b_mirror_*`, `&b_axis_*` |
| `0x14005a040`, `0x140108650` | CPU/GLSL mirror semantics evidence (flags, `mirror & ~axis`) |

Evidence records (REA session): string searches
`ev_61242b6e…` (i_rand), `ev_3b9811f9…` (i_axis), `ev_c714fdc1…` (i_mirror),
`ev_fa94001a…` (i_iter); xrefs `ev_d6f945ac…`, `ev_8c2e22e2…`, `ev_476e7b90…`,
`ev_8c34119e…`; pseudocode A `ev_d21835da…`, B `ev_07b73010…`, wrapperB
`ev_4c25f271…`, wrapperA `ev_7af8a34c…`. Full session exported to
`/tmp/opencode/rea-evidence-xs-globals.json`.
