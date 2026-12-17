# Copy premultiply & Paste splice — REA report (follow-up to report 12 §2)

Target (read-only, never executed): `MagicaVoxel-0.99.7.1-win64/MagicaVoxel.exe`,
PE32+ x86-64, ImageBase `0x140000000`,
SHA-256 `cfdf78ad4695912e1635b98c762f8793334c554e9b2e6bb7d1f8ec3af3ac69af`.
Provider: Ghidra 12.2 via REA. Session was closed on entry
(`binary_session` → `open:false`), reopened with
`open_binary(provider_id:"ghidra")`, and **left open** (no `close_binary`).
Static analysis only; the target was never executed.

Prior context: `docs/reverse/12-rea-world-cmds.md` §2 (ocopy/opaste mapping,
verdict "Paste verbatim [H]"). This report answers the four follow-up
questions on the premultiply context derivation, the compose step, the
splice insertion, and the no-group-ancestor failure path.

Confidence tags: **[H]** = directly observed in pseudocode/assembly ·
**[M]** = interpretation corroborated by structure/call graph ·
**[U]** = not established.

Evidence IDs (shortened `ev_xxxxxxxx…`; full records in the REA investigation):

| Batch | Evidence | Functions |
|---|---|---|
| 1 | `ev_24a5248090063eb8…` | `FUN_14005f500`, `FUN_14004f9e0`, `FUN_14005cb80`, `FUN_140076480`, `FUN_1400be300`, `FUN_1400638f0`, `FUN_1400640e0`, `FUN_14004fb00`, `FUN_140063690` |
| 2 | `ev_1e8c2db70b05a2d3…` | `FUN_14004f700`, `FUN_14004f490`, `FUN_14005ee70`, `FUN_14005c850`, `FUN_14005cc50`, `FUN_140075c20`, `FUN_1400747f0` |
| asm | `ev_7062263875b9fafe…` | assembly of `FUN_14004fb00` |
| 3 | `ev_0afa03e233e6a7ea…` | `FUN_14005f3e0`, `FUN_14014d840`, `FUN_14014dd40` |
| 4 | `ev_7de3667b13071e04…` | `FUN_140060930`, `FUN_140060a50` |
| 5 | `ev_8ab92e276eefc9d9…` | `FUN_14005cad0`, `FUN_14013c6c0` (XformNode ctor) |

## 0. Executive verdicts

| Q | Verdict |
|---|---|
| Q1 context | `vecA` = snapshot of `doc+0xa0` (selection list of `shared_ptr<MV_Node>`, stride `0x10`). `FUN_14005f500` folds **every** element's own packed transform, in list order: `ctx ← ctx ∘ elem_i` from identity — **not** the parent chain of the first/last element, and not last-element-wins. `FUN_14004f9e0` packs the resulting 3×3 signed-permutation matrix + translation to `(t[3], rotcode)`. **[H]** |
| Q2 compose | `FUN_14005cb80(clone, packedCtx)`: identity guard `t==0 && rotcode==4` → immediate return **[H]**. Otherwise `new = ctx ∘ local` (context on the left) applied to the clone's current transform (`+0x10`) **and to every animation-frame entry** of the vector at `+0x20` (stride `0x18`) — never frame 0 alone **[H]**. |
| Q3 splice | Destination parent = the `MV_GroupNode` ancestor of the **last** element of the before-selection (`this+0x1a0`), re-derived in both `FUN_140075c20` (pre-filter) and `FUN_140076480` (insert). Pasted roots do **not** keep their source group; their parent back-pointer (`+0x50`) is overwritten with the destination group, transforms are rebased by `inverse(ctx(beforeList))`, and the nodes are **prepended** to the group children vector (`group+0x68`, insert at `begin`). No group ⇒ pre-filter destroys the new-node list ⇒ splice silently no-ops. **[H]** |
| Q4 root fail | The walk anchors on the **last** selected element (not the first). No `MV_GroupNode` in its chain ⇒ `vecB` stays empty ⇒ `ocopy` execute returns 0, clipboard untouched. The document root does **not** count as a group; there is no fallback branch. **[H]** In all shipped samples the root is `Transform0 → Group1 → Transform2 → Shape3`, so ordinary leaf copies always find `Group1`; a selection anchored at a node with no group ancestor cannot occur in the shipped files but fails in user scenes without one. |

## 1. Q1 — What `vecA` contains and what transform is derived

### 1.1 `vecA` is the `doc+0xa0` snapshot, element type unchecked

`FUN_1400638f0(out, docPtr+0xa0, flag)` (batch 1) begins with the
vector-assign `FUN_140127fb0` copying `doc+0xa0` into `out.vecA`
(`{vecA@+0x00, vecB@+0x18, mode@+0x30}`, stride-`0x10` `shared_ptr` pairs,
refcount++). The same list type is the `beforeList` (`cmd+0x1a0`) captured
from `doc+0xa0` in the AddNodes tail `FUN_1400be300` when empty.

`FUN_14005f500(list, outMat)` (batch 1) then iterates **all** elements:
`for (e = list.begin; e != list.end; e += 2 qwords) node = *e; …` and reads,
unconditionally and with **no RTTI/type check** **[H]**:

```c
flags = *(u32*)(node + 0x1c);   // rotcode word: bits0-1 perm0, bits2-3 perm1, 0x10/0x20/0x40 flips
t     = (*(i32*)(node+0x10), *(i32*)(node+0x14), *(i32*)(node+0x18));
```

i.e. every element is treated as an `MV_XformNode`-layout object (current
transform at `+0x10`, rotcode word at `+0x1c`; layout confirmed by the
ctor `FUN_14013c6c0`, batch 5: object size `0xa8`, `+0x1c` initialised to
`4`, frames vector zeroed at `+0x20`, name string at `+0x80`). **[H]**
That `doc+0xa0` only ever holds XformNodes in shipped UI flows is **[M]**
(selection = Transform objects); a Group/Shape element would be misread —
whether the UI can place one there is **[U]**.

### 1.2 The context is a left fold over the whole list

`FUN_14005f500` initialises `outMat` to the identity **[H]**:

```c
M = I3;  t = (0,0,0);                       // ints 0,4,8 = 1, everything else 0
for each element e of list, in order:
    Me, te = elementMatrix(e)               // signed permutation from flags (see §1.3)
    (M, t) = composeMat((M,t), (Me,te))     // FUN_14004f700, in place
```

`FUN_14004f700(accum, out, elem)` (batch 2) computes, row-major **[H]**:

```c
t_out = t_accum + M_accum · t_elem;
M_out = M_accum · M_elem;
```

(the first loop forms `M_accum · t_elem` component-wise from
`elem+0x24/+0x28/+0x2c`; the second is the standard 3×3 product
`out[i][j] = Σk Accum[i][k]·Elem[k][j]`). After the loop `FUN_14005f500`
copies the accumulator back to `param_2` each iteration, so the final
context is:

```
ctxMat = elem_0 ∘ elem_1 ∘ … ∘ elem_{n-1}        (identity when list empty)
```

Composition order: `ctx_{k+1} = ctx_k ∘ elem_k` — earlier list elements
end up **outermost**. There is no parent-chain walk here at all. **[H]**
(Empty list ⇒ identity ⇒ packed identity ⇒ every downstream premultiply
is a no-op; this is exactly why the paste-side converter, whose `vecA`
was cleared at copy time, does nothing — report 12 §2.3.)

Where the context is derived:

- **Copy:** `FUN_1400640e0(clip)` (batch 1): if `vecA` non-empty,
  `ctxMat = FUN_14005f500(vecA)`, then for each clone in `vecB`:
  `FUN_14005cb80(clone, pack(ctxMat))`; finally `vecA` is cleared
  (destroyed + `end = begin`) before the payload is stored. **[H]**
- **Paste splice:** `FUN_140076480` (§3) derives the same fold over the
  before-selection and **inverts** it. **[H]**

### 1.3 Element matrix convention and packing (`FUN_14004f9e0`)

Packed rotcode semantics, proven instruction-by-instruction from the
`FUN_14004fb00` assembly (asm evidence) and corroborated by the
row-scan in `FUN_14004f9e0`:

```
perm(r) = [r & 3, (r >> 2) & 3, 3 - (r & 3) - ((r >> 2) & 3)]     // p0, p1, p2 (p2 implied)
flip_i(r) = bit (0x10 << i) of r, i = 0,1,2
sign_i(r) = flip_i ? -1 : +1
R(r)[i][perm_i] = sign_i        // row i, single non-zero entry
apply:  (R·v)[i] = sign_i · v[perm_i]
```

`FUN_14004f9e0(packedOut, matIn)` (batch 1) **[H]**:

```c
packedOut.t = matIn.t;                       // ints 9,10,11 (offsets 0x24,0x28,0x2c)
rot = 4;                                     // identity default, overwritten below
for row i in 0..3, scan j in 0..3 for matIn[i][j] != 0:
    perm_i = j;  if (matIn[i][j] < 0) set flip bit (0x10 << i);
rot = flip0<<4 | flip1<<5 | flip2<<6 | (perm_1 << 2) | perm_0;   // perm_2 not stored
```

A valid signed-permutation row always has exactly one non-zero entry;
an all-zero row would leave `perm_i = 0, flip_i = 0` (degenerate guard
behaviour, unreachable for real transforms). **[H]**
The matrix-build placements inside `FUN_14005f500`/`FUN_14005cc50`
(stack-buffer aliasing in the pseudocode) follow the same convention —
the clone (`FUN_14005cc50`) builds a matrix from the source rotcode and
repacks with `FUN_14004f9e0`, a verbatim round-trip **[H]** — but the
exact buffer offsets are **[M]** (assembly of the builders not fetched).

### 1.4 Inverse (`FUN_14004f490`) — used by the splice

For a rigid signed-permutation transform `(M, t)` (batch 2) **[H]**:

```c
Minv = transpose(M);
tinv = -Minv · t;        // per component: -(t0·Minv[i][0] + t1·Minv[i][1] + t2·Minv[i][2])
```

i.e. the exact inverse in the same packed algebra; packed via
`FUN_14004f9e0` before use.

## 2. Q2 — `FUN_14005cb80(clone, packedCtx)`: fields, order, identity, frames

Batch 1, verbatim logic:

```c
void FUN_14005cb80(node, ctxPacked) {
  if (ctxPacked.t == (0,0,0) && ctxPacked.rot == 4) return;   // identity guard [H]
  node.main (+0x10..0x1c) = composePacked(ctx, node.main);
  for (f = frames.begin(+0x20); f != frames.end(+0x28); f += 0x18)
      *(f+4) = composePacked(ctx, *(f+4));                    // 4 ints at entry+4
  if (*(node + 0x50) != 0) FUN_14005c850(node);                // dirty-mark, see below
}
```

### 2.1 Identity case — confirmed, and stronger than a no-op compose

The guard is a literal early return: no transform writes **and** no
dirty-marking calls happen for `t == (0,0,0) && rotcode == 4`. **[H]**
`rotcode 4` decodes (per §1.3) to `perm = [0,1,2]`, flips `0,0,0` — the
identity rotation. The splice path (`FUN_14005ee70`, §3) repeats the
same identity test once before looping, then calls `FUN_14005cb80`
per node (which re-tests). **[H]**

### 2.2 Composition order: `ctx ∘ local`

`composePacked` is `FUN_14004fb00(A=ctx, out, B=local)` (batch 1 pseudo +
asm evidence). Decoded from the assembly **[H]**:

```
permA = perm(A.rot), signA_i = A.flip_i ? -1 : +1      // EBX = A.rot&3, R10 = (A.rot>>2)&3
permB = perm(B.rot), signB_i = B.flip_i ? -1 : +1      // array at [rbp-0x10] / [rbp-0x20]

out.t[i]    = A.t[i] + signA_i · B.t[permA[i]]
out.perm[i] = permB[permA[i]]                          // packed: perm_0 | (perm_1 << 2)
out.flip_i  = A.flip_i XOR B.flip_{permA[i]}           // sign negated when A.flip_i set
```

Matrix form: `R_out = R_A · R_B`, `t_out = t_A + R_A · t_B` with `A` =
the context (param_1/RCX) and `B` = the node's local transform
(param_3/R8: `t` at `+0x0/+0x4/+0x8`, rotcode at `+0xc` — asm
`MOV R8D,[R8+0xc]`, `MOV R10D,[R12+RBX*4]` etc.). In `FUN_14005cb80`
the call is `FUN_14004fb00(ctxPacked, tmp, node+0x10)`, so every
transformed field becomes **`ctx ∘ local`** (context outermost). **[H]**

### 2.3 Which fields: current transform + **all** frames

- Current: 4 ints at `node+0x10` (`tx, ty, tz, rot`), written back
  unconditionally after the compose in the non-identity branch. **[H]**
- Frames: vector `{begin@+0x20, end@+0x28, cap@+0x30}`, stride `0x18`.
  The loop starts at `begin+4`, composes the 4 ints there
  (`tx, ty, tz, rot` at entry `+4..+20`), and advances `0x18` per entry
  until `end`. **Every stored frame is composed, not frame 0 alone.**
  **[H]** Entry layout beyond the packed quad: `+0x00` (4 bytes before
  the packed transform) and `+0x14` (4 trailing bytes) are not touched
  by the compose — **[M]** `+0x00` is the frame id (cf. report 12 §4:
  Xform hook copies transform ints at stride `0x18`; the `.vox` frame
  list is id-sorted), trailing word **[U]**.
- `FUN_14005c850(node)` (batch 2), called when `*(node+0x50) != 0`
  (has parent), is **not** frame handling: it is a dirty/subtree-notify
  walk — sets a flag byte once (guard `byte+0x48 == 0` in
  ContentNode-subobject space), then recurses over children reached via
  the intrusive list at `+0x50/+0x60`, casting each to
  `MV_ContentNode`. **[M]** (exact complete-object offsets of the flag
  and list head: **[U]** — pseudocode shows ContentNode-relative
  `+0x48/+0x50/+0x60`; irrelevant to Rust semantics.)

Clone context (for completeness, report 12 §2.2 + batch 2
`FUN_14005cc50`): the clone deep-copies name (`+0x80`), content ref
(`+0x40`, via `FUN_14005cad0`), models ref (`+0x70`), the frames vector
(`+0x20`, via `FUN_140128860`), byte `+0x38`, and round-trips the main
transform through matrix→packed form with **no added offset** — the
premultiply in `FUN_1400640e0` is applied afterwards, at copy time only.
**[H]**

### 2.4 Net copy→paste arithmetic

```
storedLocal   = ctx(copySelection) ∘ originalLocal        // copy time, modes 0/1
pastedLocal   = inverse(ctx(beforeSelection)) ∘ storedLocal   // splice time
              = inverse(ctxBefore) ∘ ctxCopy ∘ originalLocal
```

If the before-selection at paste equals the copy selection (same
elements, same order) the two context factors cancel exactly
(signed-permutation inverse is exact) and the paste is verbatim —
the report-12 verdict. With a different selection/group at paste, the
node is **rebased** so its frame relative to the selected-anchor
transform is preserved. **[M]** (arithmetic consequence of the [H]
steps above; the cancellation itself was not executed — static only.)

## 3. Q3 — Splice: where pasted nodes land, parentage, pre-filter

### 3.1 AddNodes tail order (`FUN_1400be300`, batch 1) **[H]**

```c
if (this->before (+0x1a0) empty) this->before = snapshot(doc+0xa0);
this->operands (+0x1b8) = snapshot(doc+0xd0);
clear selected byte (+0xa0) on operands;            // + notify(doc+0x90, 8) if any
FUN_140075c20(doc+0x90?, this->before, this->newNodes (+0x1d0));   // pre-filter §3.2
FUN_140076480(doc+0x90, this->before, this->newNodes);             // splice §3.3
set selected byte (+0xa0) = 1 on newNodes;         // + notify(doc+0x90, 8) if any
return !newNodes.empty();                          // post-filter list
```

(`FUN_140075c20`'s first argument is lost in the pseudocode — only
`before`/`newNodes` are demonstrably read; **[M]** `doc+0x90`.)

### 3.2 Pre-filter `FUN_140075c20` (batches 1–4) **[H]** unless noted

Runs **before** the splice, on `newNodes` (this+0x1d0):

1. `G` = group ancestor of the **last** before-element (same walk as
   §4). If there is none — **including when `before` is empty** — the
   entire `newNodes` list is destroyed (range-destroy + `end=begin`):
   paste inserts nothing. **[H]**
2. Else `T = 16 - |before|` and `newNodes` is stable-partitioned
   (`FUN_14014dd40`, batch 3) keeping at the front only nodes `n` with:
   - `n.content (+0x40) != null`, and
   - `height(n) ≤ T`, where `height = FUN_140060930` (batch 4) =
     `1 + max(height(child))` over the children of `n`'s content when
     that content is a `MV_GroupNode`, else `1` (leaf) — i.e. the
     content-subtree group-nesting height, and
   - `¬contains(n.content, G)`, where `contains = FUN_140060a50`
     (batch 4): true iff `*contentPtr == *groupPtr` or any descendant
     content recursively equals the group — a cycle guard (a pasted
     subtree that contains the destination group is dropped). **[H]**
   The tail segment is destroyed (refcount decremented, end reset).
3. Cap: at most `100000 - childCount(G)` nodes survive, where
   `childCount` is `G`'s vcall slot `+0x28` (`FUN_14005f3e0`, batch 3:
   `100000 - (**(G_vftable+0x28))()`). Normally a no-op ceiling.
   **[H]** (slot-5 identity as child-count getter: **[M]**)

In ordinary single-object pastes (`height = 1`, content = ShapeNode not
containing `G`, `|before| ≤ 15`) the filter is transparent. **[M]**

### 3.3 Splice `FUN_140076480` + insertion `FUN_14005ee70` **[H]**

`FUN_140076480(docScene+0x90, beforeList, newList)` (batch 1):

```c
if (newList empty) return;
G = group ancestor of last element of beforeList;      // §4 walk + cast
if (G == null) return;                                 // silent no-op, no notify
invCtx = pack(inverse(FUN_14005f500(beforeList)));     // §1.2 + §1.4
FUN_14005ee70(G, newList, invCtx);
FUN_1400747f0(docScene+0x90, 1);                       // notify flag 1
```

`FUN_14005ee70(group, newList, packedInvCtx)` (batch 2):

```c
for n in newList:  *(n + 0x50) = group;  dirtyMark(n);        // parent back-pointer
if (packedInvCtx != identity)
    for n in newList: FUN_14005cb80(n, packedInvCtx);          // §2: main + all frames
vectorInsert(group.children (+0x68), pos = *begin, newList);   // FUN_14014d840
dirtyMark(group);
```

`FUN_14014d840` (batch 3) is the MSVC `vector::insert(pos, first, last)`
implementation: it computes `posIndex = (pos - begin) >> 4`, copies
`[begin,pos)`, the range, then `[pos,end)` into the new buffer. The
call passes `pos = *(group+0x68)` = the vector's current **begin**, so
pasted nodes are **prepended** at index 0 of the destination group's
children, preserving their relative order, pushing existing children
right. **[H]**

### 3.4 Parent/child relations — answer

- **Effective parent:** every pasted root becomes a direct child of
  `G`, the destination `MV_GroupNode` (ancestor of the last
  before-selected node at paste time). Its parent back-pointer
  (`node+0x50`, raw) is overwritten with `G`; it is inserted into
  `G.children` (`group+0x68` vector). **[H]**
- **Source group:** *not* retained for pasted roots — no copy of the
  source parent pointer survives the splice (clone initially shares
  fields verbatim, then `+0x50` is rewritten; the intrusive sibling
  links at `+0x58..0x68` are rewired by `FUN_14005cad0`/insertion
  machinery). **[M]** (sibling-link internals: **[U]** detail)
- **Descendants:** unchanged — the clone subtree (content, frames,
  models refs) is carried over intact; only each **root's** parent
  pointer and transforms (main + all frames, via `inverse(ctxBefore)`)
  are rebased. **[H]**
- **Flat doc list:** `doc+0x90` is *not* appended to directly. It is the
  scene-holder struct passed as the notify target
  (`FUN_1400747f0(doc+0x90, flags)`); storage is `G.children`. The
  holder's root field (`*doc+0x90`) and its flat-list rebuild on
  notify (batch 2, `FUN_1400747f0` flag-1 branch) are **[M]** inferred
  from use; pasted nodes enter the rebuild through `G.children`.

Edge cases: `before` empty ⇒ pre-filter clears `newNodes` (paste =
no-op, execute returns false). Multiple before-selected nodes in
different groups ⇒ only the **last** element's group receives the
paste, but **all** elements contribute to `ctxBefore` and to
`T = 16 - |before|`. **[H]**

## 4. Q4 — No group ancestor: copy fails, root is not a group

### 4.1 The walk (`FUN_1400638f0`, batch 1) **[H]**

```c
vecB.clear();
G = null;
if (vecA non-empty) {
    last = last element of vecA;                     // param1[1] - 0x10  ← LAST, not first
    for (chain = typeChainOf(*(last.node + 0x40)); chain != null; chain = chain.next) {
        if (chain == &PTR_s_MV_GroupNode_140360710) {
            G = dynamic_cast<GroupNode>(*(last.node + 0x40));
            break;
        }
    }
}
if (G != null) {
    vecB = [c for c in G.children (+0x68..+0x70) if *(c.node + 0xA0) != 0];  // group order
    if (flag != 2) { clone each vecB element; FUN_1400640e0(out); }          // §1.2, §2
}
```

Notes:

- The anchor is the **last** element of the selection snapshot — the
  mission brief's "premier élément" is corrected. **[H]**
- `vecB` is **pre-cleared** before the walk, so failure leaves it
  empty; `ocopy` execute then returns 0 before touching the clipboard
  map (report 12 §2.2), leaving any previous clipboard payload intact.
  **[H]**
- If the chain matches but the cast returns null, `G` stays null and
  the outcome is identical (empty `vecB`). **[H]**
- There is **no fallback** substituting the document root: no branch
  treats `doc+0x90`'s root as a group. If the selected node's chain
  contains no `MV_GroupNode`, copy fails. **[H]**
- Capture order is **group-children order**, filtered by the per-node
  selected byte `+0xa0` — not selection-list order. **[H]**

The `+0x40` polarity subtlety: for `MV_XformNode`, `+0x40` is its
**content** shared_ptr (clone `FUN_14005cc50`→`FUN_14005cad0` copies it;
the cycle check `FUN_140060a50` compares it against the destination
group; ctor zeroes it — batches 2, 4, 5). **[H]** Report 12 (with asm)
reads the walk as following the last node's `+0x40` **parent chain** to
the ancestor group. **[M]** Whether the matched ancestor object or the
original `+0x40` operand is the cast source when the selection is a
leaf (content = ShapeNode) cannot be settled from the pseudocode
operand alone — **[U]** sub-point. It does not affect the failure
semantics above: either way, no match ⇒ empty `vecB` ⇒ copy returns 0.

### 4.2 What `doc+0x90` holds in the shipped scenes

Parsing the delivered `.vox` node chunks (`nTRN`: id, attr, child;
`nGRP`: id, attr, childCount, children) — all 11 samples in
`MagicaVoxel-0.99.7.1-win64/vox/` share one skeleton **[H, file evidence]**:

| File(s) | Scene graph |
|---|---|
| all except `cars.vox` | `Transform0 → Group1 → [Transform2]`, `Transform2 → Shape3` |
| `cars.vox` | `Transform0 → Group1 → [Transform2, Transform4]`, `Transform2 → Shape3`, `Transform4 → Shape5` |

So in every shipped file the root Transform's content **is** a
`MV_GroupNode` (`Group1`), and every leaf object lives under it: the
§4.1 walk always finds `Group1` for leaf selections, and selecting the
root Transform itself also resolves to `Group1` (its own content).
A no-group selection is therefore unreachable in the shipped samples;
it arises only in user scenes whose hierarchy lacks a group (the
vox-ice testdata `tiny.vox`/`two_models.vox` carry no scene chunks at
all). **[M]** for the in-memory default hierarchy built on load.

## 5. Rust formulas for `crates/vox-app/src/app/world_clip.rs`

Literal translations. `Transform` below = a `.vox` `nTRN` node (binary
`MV_XformNode`); `rotcode` is extracted from the frame's rotation byte
in the existing `vox_core` decode — **[M]** that the app's
`[[i32;3];3]` rotations are interchangeable with the packed form via
§1.3 (both are signed-permutation matrices; the packed form is the
binary's native storage).

```rust
// §1.3 — packed rotcode <-> signed-permutation matrix (row-major)
fn perm(r: u32) -> [usize; 3] {
    let p0 = (r & 3) as usize;
    let p1 = ((r >> 2) & 3) as usize;
    [p0, p1, 3 - p0 - p1]
}
fn sign(r: u32, i: usize) -> i32 { if r & (0x10 << i) != 0 { -1 } else { 1 } }
fn mat_of(r: u32) -> [[i32; 3]; 3] {
    let mut m = [[0; 3]; 3];
    for i in 0..3 { m[i][perm(r)[i]] = sign(r, i); }
    m
}
fn pack(m: &[[i32; 3]; 3], t: [i32; 3]) -> ([i32; 3], u32) {   // FUN_14004f9e0
    let mut rot = 4u32;
    for i in 0..3 {
        for j in 0..3 {
            if m[i][j] != 0 {
                rot |= (j as u32) << (2 * i);            // perm_0 | perm_1<<2 (perm_2 dropped)
                if m[i][j] < 0 { rot |= 0x10 << i; }
                break;
            }
        }
    }
    (t, rot)
}

// §2.2 — FUN_14004fb00: out = A ∘ B  (A = ctx/outer, B = local/inner)
fn compose_packed(a_t: [i32; 3], a_r: u32, b_t: [i32; 3], b_r: u32)
    -> ([i32; 3], u32)
{
    let pa = perm(a_r); let pb = perm(b_r);
    let mut t = [0; 3]; let mut rot = 0u32;
    for i in 0..3 {
        t[i] = a_t[i] + sign(a_r, i) * b_t[pa[i]];
        rot |= (pb[pa[i]] as u32) << (2 * i);
        if (a_r & (0x10 << i) != 0) ^ (b_r & (0x10 << pa[i]) != 0) {
            rot |= 0x10 << i;
        }
    }
    (t, rot)
}
fn is_identity(t: [i32; 3], r: u32) -> bool { t == [0, 0, 0] && r == 4 }  // §2.1 guard

// §1.2 — FUN_14005f500 + FUN_14004f700: left fold, ctx_{k+1} = ctx_k ∘ elem_k
fn context_of(list: &[[i32; 3]; 3]) // (mats, trans) pairs in list order -> (M, t)
    -> ([[i32; 3]; 3], [i32; 3])
{
    let (mut m, mut t) = ([[1,0,0],[0,1,0],[0,0,1]], [0, 0, 0]);
    for (me, te) in list {
        t = [t[0] + m[0][0]*te[0] + m[0][1]*te[1] + m[0][2]*te[2],
             t[1] + m[1][0]*te[0] + m[1][1]*te[1] + m[1][2]*te[2],
             t[2] + m[2][0]*te[0] + m[2][1]*te[1] + m[2][2]*te[2]];
        m = matmul(m, me);
    }
    (m, t)
}
// §1.4 — FUN_14004f490 inverse (signed permutation: transpose + negated rotated t)
fn inverse(m: &[[i32; 3]; 3], t: [i32; 3]) -> ([[i32; 3]; 3], [i32; 3]) {
    let mt = transpose(m);
    (mt, [-dot(mt[0], t), -dot(mt[1], t), -dot(mt[2], t)])
}
```

Apply points (mirroring the binary exactly):

1. **Copy capture** (`world_copy_object`): anchor = *last* element of
   the selection snapshot; `G` = its group ancestor (walk `parent_of`
   to the first `Node::Group`; §4.1). If none ⇒ return failure, leave
   clipboard untouched **[H]**. Payload = children of `G` **in group
   order** whose selected flag is set (not selection order) **[H]**.
   For modes 0/1 (the only modes `ocopy` writes): clone each payload
   node verbatim, then premultiply **current + every animation frame**
   by `ctx = pack(context_of(selectionSnapshot))` via `compose_packed`
   (§2) — i.e. in vox terms, rewrite *every* `TransformFrame` of the
   clone, not just frame 0. Identity ctx ⇒ skip entirely (§2.1).
2. **Paste** (`world_paste_object`): let `before` = current selection
   snapshot (captured into the command if empty, report 12 §2.3).
   - `G' ` = group ancestor of `before.last()`; if `before` empty or
     no group ⇒ insert nothing, fail **[H]** (§3.2 step 1).
   - Pre-filter payload: drop roots whose content-subtree height
     `> 16 - |before|`, roots whose subtree contains `G'` (cycle
     guard), and anything beyond `100000 - |G'.children|` kept roots
     **[H]** (§3.2). Height 1 for plain leaf objects ⇒ transparent.
   - Rebase: `inv = pack(inverse(context_of(before)))`; premultiply
     each kept root's current transform **and all its frames** by
     `inv` (§3.3). Same-selection paste ⇒ exact cancellation to
     verbatim (§2.4).
   - Insert kept roots as children of `G'` at the **front** of its
     children list, relative order preserved (§3.3) — *not* appended,
     and *not* under the source group stored in the clipboard.
3. **Selection after paste:** set selected on inserted roots only
   (§3.1 tail) **[H]**.

### Divergences in current `world_clip.rs` (for the owner to decide)

- `world_paste_object` appends (`children.push(tid)`) under the
  **source** `parent_group` stored at copy time; the binary prepends
  under the **destination** ancestor group of the last before-selected
  node. Observable difference: outline order after paste, and which
  group receives nodes when the current selection sits in another
  group. **[H file]**
- No copy-time premultiply / paste-time rebase: currently clones keep
  verbatim locals. Equivalent to the binary **only** for
  same-selection pastes (§2.4); cross-group pastes keep the source
  group's frame instead of rebasing. **[M]**
- Root-level fallback (D-08 comment, lines 29–31): current code keeps
  capturing selected leaves when there is no group ancestor; the
  binary fails the copy (§4.1). Confirmed divergence, as already
  documented. **[H]**
- Payload order currently follows selection+multi_sel order; binary
  uses group-children order (§4.1). **[H]**
- Frames: current clone copies the transform node (all frames
  verbatim); binary premultiplies **all** frames at copy and rebase
  times (§2.3). With an identity context both agree; otherwise the
  binary's animated pastes differ from frame 0. **[H]**

## 6. Uncertainties & precise TODOs

**Uncertainties**

- **[U]** `+0x40` cast operand in the ancestor walk when the anchor's
  content is a ShapeNode (§4.1 note) — failure semantics unaffected.
- **[U]** Frame entry trailing word (`entry+0x14`) and exact id field
  (`entry+0x00`) semantics; intrusive sibling-link layout
  (`+0x50..0x68`) and the `FUN_14005c850` dirty-flag offset in
  complete-object space.
- **[U]** Whether `doc+0xa0` can contain non-XformNode elements (the
  fold reads Xform layout blindly if so).
- **[M]** `FUN_14004f700` matrix-product index order taken from
  pseudocode (no asm fetched); `FUN_140075c20` arg 1 = `doc+0x90`.
- **[M]** Net-cancellation claim (§2.4) is arithmetic on [H] steps,
  not an executed trace (static-only mission).

**TODOs for vox-ice (in priority order)**

1. Paste insertion: move payload roots to the **front** of the
   destination group's children; destination group = ancestor group
   of the last element of the current selection snapshot; drop the
   stored source `parent_group` parenting (keep it, if at all, only
   as clipboard metadata). (§3.3)
2. Implement `compose_packed`/`context_of`/`inverse` (§5) and apply
   copy-premultiply + paste-rebase to **all frames** of cloned
   transforms, identity-guarded. Decide explicitly whether to keep
   the current verbatim-only behaviour as a documented divergence
   (equivalent for same-selection pastes). (§1–§2)
3. Copy capture: anchor on the **last** selected element; capture in
   group-children order filtered by the selected flag; no group
   ancestor ⇒ fail and leave clipboard untouched (or keep D-08
   fallback explicitly labelled vox-ice policy). (§4)
4. Paste guards: empty/no-group ⇒ no-op; optional height
   (`16 - |before|`) and cycle (`contains(G')`) filters (§3.2) —
   recommended only if bit-parity for deep-nested pastes is wanted.
5. Resolve [U] items only if needed for serialization parity:
   frame-entry `+0x00/+0x14` words (inspect a `.vox` with ≥2 transform
   frames through the existing parser; the shipped samples have
   single-frame transforms).

## 7. Limitations

- Ghidra pseudocode loses some argument lists (`FUN_14005c850()` in
  `FUN_14005cb80`/`FUN_14005ee70`, `FUN_140075c20()` in
  `FUN_1400be300`); reconstructions follow call sites and are marked.
- Stack-buffer aliasing in `FUN_14005f500`/`FUN_14005cc50`/
  `FUN_14004fb00` pseudocode: packed semantics were verified against
  `FUN_14004fb00` assembly (asm evidence); matrix-build placements
  remain [M].
- `.vox` sample inspection covered node-chunk edges only (frames not
  decoded); in-memory default hierarchy for sceneless files is [M].
