# REA/Ghidra 12.2 — Resolving the two `[M]` uncertainties of `08-rea-iso2d.md`

Target (read-only, never executed): `MagicaVoxel-0.99.7.1-win64/MagicaVoxel.exe`,
SHA-256 `cfdf78ad4695912e1635b98c762f8793334c554e9b2e6bb7d1f8ec3af3ac69af` (PE32+ x86-64,
ImageBase `0x140000000`). This note resolves, instruction-by-instruction:

1. the two least-certain compound neighbour conditions and the four face-loop
   index conventions of the ISO outline drawer `0x140096130` (§08 §1.6);
2. the monochromatic fan helper `0x1400a0dd0`, the n=5 emitter `0x1400a0f70`
   and the n=6 emitter `0x1400a1b10` (mono branch), plus the n=4
   alternating-mask second-quad pairing in `0x1400a0800` (§08 §3.2/§3.4).

All addresses are VA in that image. Evidence exported to
`/tmp/opencode/rea-evidence-m-confidence.json` (session bundle). Key records:
ISO outline pseudocode `ev_ea65b283…`, ISO assembly `ev_422fcf93…`, fan-helper
assembly `ev_ee9fcfeb…` / pseudocode `ev_807bdab7…`, n=5 `ev_a3934553…`,
n=6 `ev_25d0f66d…`, n=4 `ev_74843457…`, quad `ev_94079de7…`, constants
`ev_9bbfd3e6…` / `ev_3bd76313…` / `ev_80fc43a2…`. Confidence notation as in §08:
**[H]** direct assembly, **[M]** reconstructed, **[U]** unverifiable.

## Verdict summary

| Item | Verdict | Confidence |
|---|---|---|
| §1.6 right corner `dense(+1,-1,-1)/dense(+1,0,-1)` | **CONFIRMED** exactly as written | [H] |
| §1.6 left corner first term `dense(-1,+1,+1)` | **CORRECTED** → `dense(-1,+1,-1)` (z = −1); second term `dense(0,+1,-1)` confirmed; operator `!=0 \|\| ==0` confirmed | [H] |
| Outline right-face loop `bx+i`, i=0..=B | **CONFIRMED** | [H] |
| Outline left-face loop `bx-i`, i=0..=B | **CONFIRMED** | [H] |
| Outline top-right loop `bx+i`, i=0..=B | **CONFIRMED** | [H] |
| Outline top-left loop `bx-i`, i=0..=B | **CONFIRMED** | [H] |
| MC quad helper `0x14009ff00` order | **CONFIRMED** `(a,b,c),(a,c,d)` | [H] |
| MC fan helper `0x1400a0dd0` diagonal rule | **CORRECTED** vs §08 §3.4 guess: it is a one-step quad rotation gated by an argmin-component comparison (below), not a shortest-diagonal test | [H] |
| n=5 mono ear `(v0,v1,v4)` | **CONFIRMED** | [H] |
| n=5 mono quad `(v1,v2,v3,v4)` via helper | **CONFIRMED** (args at call site) | [H] |
| n=6 mono rotations by the `0.001` tests | **RESOLVED** exactly (three rotations tabled below) | [H] |
| n=4 alternating second-quad endpoint pairing | **RESOLVED**; also the mask-5 first quad's third point is `mid(v1,v2)`, not `mid(v2,v3)` as §08's note implied | [H] |

Nothing in scope remains `[U]`.

---

## 1. ISO outline draw `0x140096130` — neighbour conditions and face loops **[H]**

Notation as in §08 §1.5/§1.6: `(x,y,z)` = voxel in rotated padded dense space,
`dense(dx,dy,dz)` = occupancy byte at `(x+dx, y+dy, z+dz)`; dense index arithmetic
in the binary is `x + z*Sz + y*Sy` with `Sz = *(dims+0x14)`, `Sy = *(dims+0x10)`
(assembly: `R14D = [RDI+0x14]`, `R11D = [RDI+0x10]`, `RDI = dense_base`); the
base pixel is in `R10` (side faces) / `RBX` (= R10 + C*W, top face), `ESI = W`
(canvas stride), `[RCX+0x68] = A`, `[RCX+0x6c] = B`, `[RCX+0x70] = C`.

Relevant neighbour bytes are materialised once, up front, into stack slots.
The slots decoded from their load blocks (compiler interleaves each block's
precomputation into the previous block's tail; the adds consumed by the `CDQE`
before each `MOVZX` are the ones that count):

| Slot | Offset | Load block (consumed adds) | Meaning |
|---|---|---|---|
| `R13D` reg | — | `DEC EAX` @`0x1400961cb` (x−1), `+z*Sz`, `+y*Sy`; `MOVZX R13D` @`0x1400961ec` | `dense(-1,0,0)` |
| `[RBP+0x68]` | — | store @`0x140096216` | `dense(0,-1,0)` |
| `[RBP+0x60]` | — | store @`0x140096227` | `dense(0,0,+1)` |
| `[RBP-0x19]` | `(+1,-1,-1)` | `INC EAX` @`0x140096422`; `ADD EAX,R8D` @`0x140096429` with `R8D=(z-1)*Sz` (`DEC R8D` @`0x140096406`, `IMUL R8D,R14D` @`0x140096414`); `ADD EAX,EDX` @`0x140096430` with `EDX=(y-1)*Sy` (`DEC EDX` @`0x14009640e`, `IMUL EDX,R11D` @`0x140096410`); `MOVZX` @`0x140096439`, store @`0x14009643d` | `dense(+1,-1,-1)` |
| `[RBP-0x18]` | `(+1,0,-1)` | `INC EAX` @`0x140096478`; `ADD EAX,R8D` @`0x14009647f` with `R8D=(z-1)*Sz` (`DEC R8D` @`0x14009645e` on `R8D=z` from @`0x140096458`, `IMUL R8D,R14D` @`0x140096466`); `ADD EAX,EDX` @`0x140096486` with `EDX=y*Sy` (`MOV EDX,y` @`0x140096461`, `IMUL EDX,R11D` @`0x14009646a`); `MOVZX` @`0x14009649e`, store @`0x1400964a2` | `dense(+1,0,-1)` |
| `[RBP-0x15]` | `(-1,+1,-1)` | `DEC EAX` @`0x140096443` (x−1); `ADD EAX,R8D` @`0x140096455` with `R8D=(z-1)*Sz` (`DEC R8D` @`0x140096445` on `R8D=z` from @`0x14009642c`, `IMUL R8D,R14D` @`0x140096448`); `ADD EAX,EDX` @`0x14009645c` with `EDX=(y+1)*Sy` (`MOV EDX,y` @`0x140096432`, `INC EDX` @`0x140096437`, `IMUL EDX,R11D` @`0x14009644c`); `MOVZX` @`0x14009646e`, store @`0x140096472` | `dense(-1,+1,-1)` |
| `[RBP-0x14]` | `(0,+1,-1)` | `MOV EAX,x` @`0x1400964a5` (no inc/dec); `ADD EAX,EDX` @`0x1400964a8` with `EDX=(z-1)*Sz` (`DEC EDX` @`0x140096491`, `IMUL EDX,R14D` @`0x140096493`); `ADD EAX,R8D` @`0x1400964ad` with `R8D=(y+1)*Sy` (`INC R8D` @`0x140096488`, `IMUL R8D,R11D` @`0x14009649a`); `MOVZX` @`0x1400964b2`, store @`0x1400964b6` | `dense(0,+1,-1)` |

### 1.1 Right-face corner pixel — CONFIRMED [H]

Guarded by the right face being drawn (`TEST DIL,DIL` @`0x140096687`, DIL =
`MOVZX EDI,[RBP+0x68]` = `dense(0,-1,0)` @`0x140096625`; `JNZ` skips):

```text
0x14009670e: CMP byte ptr [RBP-0x19], R14B   ; dense(+1,-1,-1) vs 0   (R14 = 0)
0x140096712: JNZ  0x14009671a                ; != 0  -> draw corner
0x140096714: CMP byte ptr [RBP-0x18], R14B   ; dense(+1,0,-1)  vs 0
0x140096718: JNZ  0x140096734                ; != 0  -> skip
0x14009671a: MOV EAX,ESI; IMUL EAX,[RCX+0x68]; ADD EAX,[RCX+0x6c]  ; W*A + B
             MOV dword ptr [R10+RDX*4], black
```

i.e. the pixel `(bx+B, by+A)` is written iff
`dense(+1,-1,-1) != 0 || dense(+1,0,-1) == 0` — exactly §08 §1.6. The operator
is a logical **OR** of `!=0` on the first neighbour and `==0` on the second
(second `JNZ` jumps *over* the write). **CONFIRMED [H].**

### 1.2 Left-face corner pixel — CORRECTED [H]

Guarded by `TEST R13B,R13B` @`0x140096734` (`dense(-1,0,0)`, `JNZ` skips):

```text
0x1400967be: CMP byte ptr [RBP-0x15], R14B   ; dense(-1,+1,-1) vs 0   (slot table above)
0x1400967c2: JNZ  0x1400967ca                ; != 0  -> draw corner
0x1400967c4: CMP byte ptr [RBP-0x14], R14B   ; dense(0,+1,-1)  vs 0
0x1400967c8: JNZ  0x1400967dd                ; != 0  -> skip
0x1400967ca: MOV EAX,ESI; IMUL EAX,[RCX+0x68]; SUB EAX,[RCX+0x6c]  ; W*A - B
             MOV dword ptr [R10+RDX*4], black
```

i.e. `(bx-B, by+A)` is written iff
`dense(-1,+1,-1) != 0 || dense(0,+1,-1) == 0`. §08 §1.6 wrote
`dense(-1,+1,+1)` for the first term; the assembly load for slot `[RBP-0x15]`
uses `(z-1)*Sz` (`DEC R8D` @`0x140096445`), so **z = −1, not +1 — CORRECTED [H]**.
Both corner conditions thus probe the `z−1` plane, symmetrically. Structurally
the boolean shape (`!=0` OR `==0`, OR-operator) is as §08 had it; only the
first left neighbour's z sign changes.

### 1.3 Face-loop index conventions — all CONFIRMED [H]

Each loop's counter is zero-initialised (`R14D` is zeroed by
`XOR R14D,R14D` @`0x140096497` and reused as the constant 0) and runs
`i = 0..=B` (`INC` + `CMP i,B` + `JLE`). The x-offset addend differs per face:

| Loop | Guard (slot) | Counter init | x-offset computation | Verdict |
|---|---|---|---|---|
| Right face | `CMP [RBP+0x68],0` @`0x1400964b9` → `dense(0,-1,0)==0` | `MOV R11D,R14D` @`0x1400964bf` (i=0) | `SAR R8D,1` @`0x1400964d6`; `IMUL R8D,ESI`; **`ADD R8D,R11D`** @`0x1400964e2` → `(i>>1)*W + i` | `bx+i` **CONFIRMED** |
| Left face | `TEST R13B,R13B` @`0x140096514` → `dense(-1,0,0)==0` | `MOV R11D,R14D` @`0x140096519` | `SAR` @`0x140096536`; `IMUL`; **`SUB R8D,R11D`** @`0x140096541` → `(i>>1)*W - i` | `bx-i` **CONFIRMED** |
| Top-right | `MOVZX R12D,[RBP+0x60]` @`0x140096571`, `TEST` @`0x140096576` → `dense(0,0,+1)==0` | `MOV R15D,R14D` @`0x140096582` | `SAR EDI,1` @`0x140096596` (k=i>>1); inner base **`ADD R9D,R15D`** @`0x1400965a8` → `k*W + i` (+ C*W via RBX) | `bx+i` **CONFIRMED** |
| Top-left | same guard | `MOV R15D,R14D` @`0x1400965d5` | `SAR EDI,1` @`0x1400965e6`; **`SUB R8D,R15D`** @`0x1400965fa` → `k*W - i` | `bx-i` **CONFIRMED** |

So the outline loops genuinely start at `i=0` (unlike the plain drawer's
`i=1..=B` with `bx+i-1`, §08 §1.5): the right/top-right halves include the
centre column at `bx+0`, the left/top-left halves repeat it at `bx-0`. The
implementation's convention (`bx+i` right/top-right, `bx-i` left/top-left)
needs **no change [H]**.

### 1.4 Rust pseudocode (transcribe verbatim)

```rust
// (a) the two corner conditions, inside `if dense(0,-1,0) == 0` resp.
//     `if dense(-1,0,0) == 0`, after the edge loops of §08 §1.6:
if dense(x + 1, y - 1, z - 1) != 0 || dense(x + 1, y, z - 1) == 0 {
    put(bx + B, by + A, black);
}
if dense(x - 1, y + 1, z - 1) != 0 || dense(x, y + 1, z - 1) == 0 {
    put(bx - B, by + A, black);
}

// (b) face-loop heads (outline mode), i.e. i ranges over 0..=B inclusive:
if dense(x, y - 1, z) == 0 {                       // right face
    for i in 0..=B { for j in 0..C {
        put(bx + i, by + (i >> 1) + j, right_color) } }
}
if dense(x - 1, y, z) == 0 {                       // left face
    for i in 0..=B { for j in 0..C {
        put(bx - i, by + (i >> 1) + j, left_color) } }
}
if dense(x, y, z + 1) == 0 {                       // top face
    for i in 0..=B { let k = i >> 1;               // right half: bx+i
        if k <= B - k { for t in k..=(B - k) {
            put(bx + i, by + C + k + t, top_color) } } }
    for i in 0..=B { let k = i >> 1;               // left half: bx-i
        if k <= B - k { for t in k..=(B - k) {
            put(bx - i, by + C + k + t, top_color) } } }
}
```

Only the first line of block (a)'s second condition differs from §08 §1.6:
`dense(x-1, y+1, z-1)`, not `z+1`.

---

## 2. MC mono fan: quad helper, fan helper, n=5/n=6 emitters, n=4 alternating **[H]**

Vertices below are cell-local `float[3]`; `v[i]` is the i-th polygon vertex in
table order (§08 §3.1), colour byte `col[i]`. The vertex-emit sink is
`0x14009fd80(ctx, &point, colour)` — its internals are §08's [H] and untouched
here; what is pinned down is *which points, in which order, with which colour*.

### 2.1 Quad helper `0x14009ff00(ctx, colour, a, b, c, d)` — CONFIRMED [H]

Assembly emits, in order: `a` (`R8`, call @`0x14009ff3c`), `b` (`R9`→RBX, call
@`0x14009ff5e`), `c` (`[RSP+0x60]` incoming arg5, call @`0x14009ff85`), `a`
again (@`0x14009ffa7`), `c` again (@`0x14009ffc9`), `d` (`[RSP+0x68]` arg6,
call @`0x14009fff0`). I.e.

```text
quad(a,b,c,d) = triangles (a,b,c), (a,c,d)      // diagonal a-c
```

exactly as §08 §3.2 stated. (Ghidra's pseudocode for the first emit shows a
garbage ctx register; the assembly keeps `RCX` untouched through the first
call — `MOV RBP,RCX` @`0x14009ff39` is only a save for later calls.)

### 2.2 Fan helper `0x1400a0dd0(ctx, colour, p0, p1, p2, p3)` — CORRECTED rule [H]

Full 6-argument MS-x64 signature: `RCX=ctx, DL=colour, R8=p0, R9=p1,
[RSP+0x20]=p2, [RSP+0x28]=p3` at entry. Inside, after `PUSH R14; SUB RSP,0x60`,
`R11 = [RSP+0x90]` (= incoming p2) and `RDI = [RSP+0x98]` (= incoming p3);
`RBX = R9` (p1), `R10 = R8` (p0), `RBP = RCX` (ctx), `ESI = colour`.

It computes, with `ANDPS` against the abs-mask constant at `0x14031a340`
(bytes `ffffff7f` = `0x7fffffff`, `ev_80fc43a2…`):

```text
A = |p1 - p0|  componentwise   -> [RSP+0x30..0x38]  (dx: SUBSS @0x1400a0e1d/ANDPS/store @0x1400a0e72;
                                                      dy: SHUFPS+SUBSS @0x1400a0e22/@0x1400a0e29, store @0x1400a0e53;
                                                      dz: SUBSS @0x1400a0e65, store @0x1400a0e84)
B = |p3 - p2|  componentwise   -> [RSP+0x40..0x48]  (dx: SUBSS @0x1400a0e38, store @0x1400a0e7b;
                                                      dy: SUBSS @0x1400a0e8f, store @0x1400a0e98;
                                                      dz: SUBSS @0x1400a0ea4, store @0x1400a0ead)
```

Then `iA = argmin(A)` (loop @`0x1400a0eb3`–`0x1400a0ef0`, over the three
components with `COMISS`/`CMOVBE`) and `iB = argmin(B)` (@`0x1400a0ef2`–
`0x1400a0f16`). The tie-breaking is identical in both and reads directly off
the `CMOVBE`s: the lower-indexed component wins ties —

```text
argmin(d) = 0  if d.x <= d.y && d.x <= d.z
            1  else if d.y <= d.z          (i.e. d.y < d.x && d.y <= d.z)
            2  else                        (d.z strictly smallest)
```

(`CMOVBE R8D,ECX` @`0x1400a0ed0`: pair-argmin is 0 when `dx <= dy`;
`CMOVBE ECX,R8D` @`0x1400a0ee2`: pair-argmin kept when `min(dx,dy) <= dz`,
else 2; same pattern @`0x1400a0f07`/`0x1400a0f16` for B.)

The decision (`CMP ECX,EDX` @`0x1400a0f1a` — ECX=iA, EDX=iB; three `CMOVGE`s
@`0x1400a0f23`/`0x1400a0f27`/`0x1400a0f2b` plus stores @`0x1400a0f2f`/
`0x1400a0f3b`) is:

```text
if iA >= iB:   quad args <- (p3, p0, p1, p2)     // [RSP+0x90]=p1, [RSP+0x98]=p2, R8=p3, R9=p0
else:          quad args <- (p0, p1, p2, p3)     // unchanged
tail-call quad  (JMP 0x14009ff00 @0x1400a0f63, after restoring frame so the
                slots land in quad's incoming arg5/arg6 positions)
```

So the helper does **not** compare diagonals or edge lengths; it rotates the
quad by one vertex iff `argmin(|p3-p2|) <= argmin(|p1-p0|)`. §08 §3.4's
"shortest diagonal heuristic" gloss is superseded by this. Resulting triangles:

```text
default (iA <  iB):  (p0,p1,p2), (p0,p2,p3)     // diagonal p0-p2
rotated (iA >= iB):  (p3,p0,p1), (p3,p1,p2)     // diagonal p3-p1
```

### 2.3 n=5 mono (`0x1400a0f70`, mask `0x1f`) — CONFIRMED [H]

Ear: three emit calls copy, in order, `[RDX]` = v0 (call @`0x1400a1027`),
`[R13]` with `R13 = param2+0xc` = v1 (@`0x1400a104c`), `[RDI+0x30]` = v4
(@`0x1400a1073`) — triangle **(v0, v1, v4)**, CONFIRMED.

Quad call @`0x1400a109a`: `R8 = R13` = v1 (@`0x1400a1091`),
`R9 = [RDI+0x18]` = v2 (@`0x1400a1086`), `[RSP+0x20] = RAX` with
`RAX = [RDI+0x24]` = v3 (@`0x1400a1078`/`0x1400a1081`),
`[RSP+0x28] = RSI` with `RSI = [RDI+0x30]` = v4 (@`0x1400a1056`/`0x1400a107c`),
colour = col0. Hence helper `(p0,p1,p2,p3) = (v1,v2,v3,v4)`: A-edge `v2-v1`,
B-edge `v4-v3`, and

```text
iB <= iA :  (v4,v1,v2), (v4,v2,v3)      where iA = argmin(|v2-v1|), iB = argmin(|v4-v3|)
else     :  (v1,v2,v3), (v1,v3,v4)
```

plus the ear — 3 triangles total, all colour col0.

### 2.4 n=6 mono (`0x1400a1b10`, mask `0x3f`) — RESOLVED [H]

The mono branch first forms the opposite-pair sums `v1+v4` (float3 at
`[RSP+0x30]`: `ADDSS` chain @`0x1400a1bcf`–`0x1400a1bfe`) and `v0+v3` (at
`[RSP+0x40]`: @`0x1400a1c1d`–`0x1400a1c45`), then loops over the three
components (@`0x1400a1c50`): `XMM0 = |S0-S1|_comp` (`SUBSS`/`ANDPS`),
`COMISS XMM0,XMM2` / `JA 0x1400a1cf0` @`0x1400a1c5f`–`0x1400a1c62`, where the
constant at `0x140319d4c` is bytes `6f12833a` = `0x3a83126f` = **0.001f**
(`ev_9bbfd3e6…`). So: if **any** component has `|v0+v3 - (v1+v4)| > 0.001`
(strict), the identity rotation is used (call @`0x1400a1d07`:
`R8=v0, R9=v1, [RSP+0x20]=v2, [RSP+0x28]=v3`, then register shuffle
@`0x1400a1d0c`–`0x1400a1d15` and call @`0x1400a1d2f`).

Otherwise (all three components `<= 0.001`) the two z-tests
(`COMISS XMM2,XMM0` / `JBE` = `0.001 <= |diff|`, @`0x1400a1c8c` and
@`0x1400a1ca9`) select a cyclic rotation `w` of the hexagon. The two helper
calls are then always `helper(w0,w1,w2,w3)` (call @`0x1400a1ce9`:
`R8=RSI=w0, R9=R14=w1, [RSP+0x20]=RAX=w2, [RSP+0x28]=R12=w3`) and
`helper(w3,w4,w5,w0)` (call @`0x1400a1d2f`: `R8=R12=w3, R9=R13=w4,
[RSP+0x20]=R15=w5, [RSP+0x28]=RSI=w0`). The branches, register-verified:

| Condition (all after the `>0.001` loop failed) | Assembly branch | w | Helper calls |
|---|---|---|---|
| `\|v2.z-v1.z\| < 0.001` | fallthrough @`0x1400a1c91` (`R12=v3,R13=v4,R15=v5,RSI=v0,R14=v1`) | `(v0,v1,v2,v3,v4,v5)` | `(v0,v1,v2,v3)`, `(v3,v4,v5,v0)` |
| `\|v2.z-v1.z\| >= 0.001` and `\|v3.z-v2.z\| < 0.001` | fallthrough @`0x1400a1cae` (`R12=v4,R15=v0,RSI=v1,R14=v2,RAX=v3,R13=v5`) | `(v1,v2,v3,v4,v5,v0)` | `(v1,v2,v3,v4)`, `(v4,v5,v0,v1)` |
| `\|v2.z-v1.z\| >= 0.001` and `\|v3.z-v2.z\| >= 0.001` | taken @`0x1400a1ccd` (`R12=v2,RAX=v1`; `RSI=v5,R14=v0,R13=v3,R15=v4` unchanged) | `(v5,v0,v1,v2,v3,v4)` | `(v5,v0,v1,v2)`, `(v2,v3,v4,v5)` |

Each helper call then applies §2.2 independently to its quad. The four
emitted triangles are therefore:

```text
helper(w0,w1,w2,w3):  default (w0,w1,w2),(w0,w2,w3)   | rotated (w3,w0,w1),(w3,w1,w2)
helper(w3,w4,w5,w0):  default (w3,w4,w5),(w3,w5,w0)   | rotated (w0,w3,w4),(w0,w4,w5)
```

with the rotation predicate of the first call
`argmin(|w3-w2|) <= argmin(|w1-w0|)` and of the second
`argmin(|w0-w5|) <= argmin(|w4-w3|)`. This refines §08 §3.4: the `0.001`
z-tests do not rotate blindly — the first test failing (`<0.001`) also yields
the identity rotation, and the two `>=` outcomes give the −1 and +1 cyclic
shifts in the order tabled above.

### 2.5 n=4 alternating masks (`0x1400a0800`) — RESOLVED [H]

Midpoints are built (×0.5 at `0x140319db8` = `0x3f000000`, `ev_3bd76313…`) into
four float3s whose frame addresses (relative to this function's `RBP`) are:
`m01 = mid(v0,v1)` @`[RBP-0x10]` (build @`0x1400a08ba`–`0x1400a0958`),
`m12 = mid(v1,v2)` @`[RBP-0x4]` (@`0x1400a095d`–`0x1400a09b3`),
`m23 = mid(v2,v3)` @`[RBP+0x8]` (@`0x1400a09bd`–`0x1400a0a09`),
`m30 = mid(v3,v0)` @`[RBP+0x14]` (@`0x1400a0a0e`–`0x1400a0a79`).
Register bases: `RDI=v0, R14=v2 ([RDI+0x18]), R15=v3 ([RDI+0x24])`, `v1=[RDI+0xc]`.

Mask 5 (`CMP R8D,5` @`0x1400a0a7e`; colours `a a b b`):
- call @`0x1400a0aa1`: `R8=RDI=v0`, `R9=[RDI+0xc]=v1`, `[RSP+0x20]=&m12`
  (`LEA RAX,[RBP-0x4]` @`0x1400a0a94`, store @`0x1400a0a9c`),
  `[RSP+0x28]=&m30` (`LEA RAX,[RBP+0x14]` @`0x1400a0a84`, store @`0x1400a0a8b`),
  colour col0 → **quad(v0, v1, m12, m30)**: `(v0,v1,m12), (v0,m12,m30)`.
- call @`0x1400a0ac5`: `R8=R14=v2`, `R9=R15=v3`, `[RSP+0x20]=&m30`
  (@`0x1400a0ab6`/`0x1400a0ac0`), `[RSP+0x28]=&m12` (@`0x1400a0aaa`/`0x1400a0aae`),
  colour col2 → **quad(v2, v3, m30, m12)**: `(v2,v3,m30), (v2,m30,m12)`.

Mask 10 (`CMP R8D,0xa` @`0x1400a0acf`; colours `a b b a`):
- call @`0x1400a0af2`: `R8=[RDI+0xc]=v1`, `R9=R14=v2`, `[RSP+0x20]=&m23`
  (`LEA RAX,[RBP+0x8]` @`0x1400a0ae5`, store @`0x1400a0aed`),
  `[RSP+0x28]=&m01` (`LEA RAX,[RBP-0x10]` @`0x1400a0ad5`, store @`0x1400a0adc`),
  colour col1 → **quad(v1, v2, m23, m01)**: `(v1,v2,m23), (v1,m23,m01)`.
- call @`0x1400a0b16`: `R8=R15=v3`, `R9=RDI=v0`, `[RSP+0x20]=&m01`
  (@`0x1400a0b07`/`0x1400a0b11`), `[RSP+0x28]=&m23` (@`0x1400a0afb`/`0x1400a0aff`),
  colour col3 → **quad(v3, v0, m01, m23)**: `(v3,v0,m01), (v3,m01,m23)`.

(Sanity anchor: the mono call @`0x1400a08b0` stores `[RSP+0x20]=R14=v2`,
`[RSP+0x28]=R15=v3` with `R8=v0,R9=v1` @`0x1400a08a0`–`0x1400a08a7`, confirming
arg5=`[RSP+0x20]`=c, arg6=`[RSP+0x28]`=d.) One correction to §08 §3.2's note:
for mask 5 the first quad is `(v0,v1,mid(v1,v2),mid(v3,v0))` — the third point
is `m12`, **not** `mid(v2,v3)`. The split segment is `m12–m30` (mask 5) /
`m23–m01` (mask 10), joining midpoints of opposite edges, as §08 had
geometrically. The second-quad endpoint pairing is now **[H]**, no longer [M].

### 2.6 Rust pseudocode (transcribe verbatim)

```rust
type P3 = [f32; 3];

// quad + fan helpers: `emit_tri` appends the three vertices, each tagged
// with the given colour byte (soup; vertices duplicated per triangle).
fn quad(emit: &mut impl FnMut(P3, P3, P3, u8), a: P3, b: P3, c: P3, d: P3, col: u8) {
    emit(a, b, c, col);
    emit(a, c, d, col);
}

fn argmin3(d: P3) -> u32 {
    // ties go to the lower component index (x, then y, then z)
    if d[0] <= d[1] && d[0] <= d[2] { 0 }
    else if d[1] <= d[2] { 1 }
    else { 2 }
}

fn mono_fan(emit: &mut impl FnMut(P3, P3, P3, u8),
            p0: P3, p1: P3, p2: P3, p3: P3, col: u8) {
    let a_edge = [ (p1[0]-p0[0]).abs(), (p1[1]-p0[1]).abs(), (p1[2]-p0[2]).abs() ];
    let b_edge = [ (p3[0]-p2[0]).abs(), (p3[1]-p2[1]).abs(), (p3[2]-p2[2]).abs() ];
    if argmin3(b_edge) <= argmin3(a_edge) {
        quad(emit, p3, p0, p1, p2, col);   // (p3,p0,p1), (p3,p1,p2)
    } else {
        quad(emit, p0, p1, p2, p3, col);   // (p0,p1,p2), (p0,p2,p3)
    }
}

// n = 5, monochromatic (all col[i] equal; col = col[0]):
fn n5_mono(emit: &mut impl FnMut(P3, P3, P3, u8), v: [P3; 5], col: u8) {
    emit(v[0], v[1], v[4], col);                    // ear
    mono_fan(emit, v[1], v[2], v[3], v[4], col);    // quad (v1,v2,v3,v4)
}

fn n6_mono(emit: &mut impl FnMut(P3, P3, P3, u8), v: [P3; 6], col: u8) {
    let s1 = [v[1][0]+v[4][0], v[1][1]+v[4][1], v[1][2]+v[4][2]];
    let s0 = [v[0][0]+v[3][0], v[0][1]+v[3][1], v[0][2]+v[3][2]];
    let w: [P3; 6] = if s1.iter().zip(&s0).any(|(a, b)| (b - a).abs() > 0.001) {
        v                                               // identity
    } else if (v[2][2] - v[1][2]).abs() >= 0.001 {
        if (v[3][2] - v[2][2]).abs() >= 0.001 {
            [v[5], v[0], v[1], v[2], v[3], v[4]]        // shift -1
        } else {
            [v[1], v[2], v[3], v[4], v[5], v[0]]        // shift +1
        }
    } else {
        v                                               // identity
    };
    mono_fan(emit, w[0], w[1], w[2], w[3], col);
    mono_fan(emit, w[3], w[4], w[5], w[0], col);
}

fn n4_alternating(emit: &mut impl FnMut(P3, P3, P3, u8),
                  v: [P3; 4], col: [u8; 4], mask: u32) {
    let mid = |a: P3, b: P3| [(a[0]+b[0])*0.5, (a[1]+b[1])*0.5, (a[2]+b[2])*0.5];
    let (m01, m12, m23, m30) = (mid(v[0],v[1]), mid(v[1],v[2]), mid(v[2],v[3]), mid(v[3],v[0]));
    if mask == 5 {            // colours a a b b
        quad(emit, v[0], v[1], m12, m30, col[0]);   // (v0,v1,m12),(v0,m12,m30)
        quad(emit, v[2], v[3], m30, m12, col[2]);   // (v2,v3,m30),(v2,m30,m12)
    } else if mask == 10 {    // colours a b b a
        quad(emit, v[1], v[2], m23, m01, col[1]);   // (v1,v2,m23),(v1,m23,m01)
        quad(emit, v[3], v[0], m01, m23, col[3]);   // (v3,v0,m01),(v3,m01,m23)
    }
}
```

---

## 3. Net corrections to `08-rea-iso2d.md`

1. **§1.6 left corner**: `dense(-1,+1,+1)` → **`dense(-1,+1,-1)`** [H].
   Everything else in §1.6, including both face-loop conventions, stands.
2. **§3.2 n=4 alternating note**: mask-5 first quad's third vertex is
   `mid(v1,v2)` (not `mid(v2,v3)`); full endpoint lists in §2.5 above — the
   former [M] is now [H].
3. **§3.4 fan-helper description**: replace the "shortest diagonal" gloss with
   the argmin-rotation rule of §2.2; replace the n=6 rotation description with
   the three-case table of §2.4 (note the `|v2.z-v1.z| < 0.001` case is also
   identity).
4. §7 items 4 and 5 are thereby closed; no item in this note's scope remains
   `[U]`. (The `0x14009fd80` vertex sink and the multi-colour branches were
   not re-examined here; their §08 status is unchanged.)

Constants read from the image: `0x3a83126f` @`0x140319d4c` = 0.001f,
`0x3f000000` @`0x140319db8` = 0.5f, `0x7fffffff` @`0x14031a340` = abs mask.
