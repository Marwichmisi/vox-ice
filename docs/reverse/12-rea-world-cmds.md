# World commands: Paste/Copy, Union/Intersect, AddFrame — REA report

Target (read-only, never executed): `MagicaVoxel-0.99.7.1-win64/MagicaVoxel.exe`,
PE32+ x86-64, ImageBase `0x140000000`,
SHA-256 `cfdf78ad4695912e1635b98c762f8793334c554e9b2e6bb7d1f8ec3af3ac69af`.
Provider: Ghidra 12.2 via REA (session confirmed open via `binary_session`;
target left open, no `close_binary`/`reset_investigation` issued).
Prior context: command factories `ocopy`/`opaste`/`ounion`/`ointer`/`ooper`
and first vtable entries as given in the mission brief; all decodings below
were re-verified with `read_bytes` in this session.

Confidence tags: **[H]** = directly observed in pseudocode/assembly ·
**[M]** = interpretation corroborated by structure/call graph ·
**[U]** = not established.

Evidence IDs below are shortened (`ev_xxxxxxxx…`); full records are retained
in the REA investigation.

## 0. Executive answer

1. **Paste captures nothing at construction and never offsets translations.
   [H]** `MV_CMD_PasteNodes` is an empty shell (`FUN_1400cfd40`, 0x1e8 bytes,
   base `MV_CMD_AddNodes` zeroing its vectors). At execute time it pulls the
   clipboard payload from the document (`doc+0x14c8` map, entry type
   `EPH_MetaData<MV_NodeCopy>`), converts it twice through `FUN_140063690`,
   stores the resulting node list into `this+0x1d0`, then runs the common
   `MV_CMD_AddNodes` tail `FUN_1400be300` (capture before-selection, splice,
   select new nodes). Mode 2 = verbatim shared node pointers; modes 0/1 =
   fresh `MV_XformNode` clones whose transforms are copied verbatim
   (`FUN_14005cc50`). No stacking/offset arithmetic exists anywhere on the
   Paste path. The only transform adjustment in the whole copy/paste chain
   happens **at copy time** (context premultiply in `FUN_1400640e0`), and it
   is a no-op for an identity context. The `ocopy` factory `FUN_1400cf9b0`
   itself only allocates a 0x18-byte `MV_CMD_CopyNodes`; capture happens in
   its slot-8 execute `FUN_1400cf9e0`.

2. **Union/Intersect are N-ary folds over a document list read at execute
   time — not two fixed operands. [H]** Both constructors
   (`FUN_1400c2e30` / `FUN_1400c3950`, base `FUN_1400be9a0` =
   `MV_CMD_RemoveAndAddNodes`) take no node arguments and zero four vectors.
   Execute copies `doc+0xd0` into `this+0x1b8` (the operand list) and
   `doc+0xa0` into a stack context, folds **every** operand into one voxel
   buffer (Union: OR into a zeroed byte buffer, first-writer-wins;
   Intersect: int32 coverage stamps, keep `stamp == validOperandCount`),
   builds one `XformNode(ShapeNode(ShapeModel))` result into `this+0x1d0`,
   then the shared tail `FUN_1400be7c0` removes the operands and adds/selects
   the result.

3. **`aadd` is two registrations of one name: `MV_CMD_AddShapeFrame`
   (`FUN_1400b1500`, table RDI) and `MV_CMD_AddXformFrame` (`FUN_1400b1590`,
   table RBX). [H]** Add neither appends at end nor inserts after-current by
   default. The command carries an explicit frame-id range
   (`this+0x210` lo / `this+0x214` hi, factory default `-1/-1`); the slot-13
   hook materializes frames `[lo..hi]` as copies of the current node's
   payload (flag = 1), and the slot-8 engine rebuilds the node's frame list
   **sorted by id** from an id-indexed temp array — which makes Add an
   *upsert*: an existing id in range is overwritten. **`arev` is Reverse,
   not Replace. [H]** (`MV_CMD_ReverseShapeFrames`; hook swaps payloads).
   No frame-Replace command exists in the `a*` set; separately,
   `MV_CMD_ReplaceSelection` / `MV_CMD_ReplaceByColor` classes and a
   `"replace"` UI action do exist elsewhere in the binary. [M]

## 1. Vtable slot map (verified by `read_bytes`)

All mission-brief decodings reproduced exactly. NodeEdit-branch vtables
(Paste/Union/Intersect/Add*/Reverse) have 13 slots (0–12); the frame-command
branch adds slot 13. `CopyNodes` (direct `MV_CMD` branch) has a different
tail but the same slot 8 execute.

| Slot | Offset | Paste `0x140302168` ev_e188a201… | Union `0x140304cc0` ev_0f004502… | Intersect `0x140306f18` ev_9ca0c39a… | Role |
|---|---|---|---|---|---|
| 0 | +0x00 | `0x1400cfd30` | `0x1400c2e20` | `0x1400c3940` | scalar deleting dtor [M] |
| 1 | +0x08 | `0x1400be510` | `0x1400bea40` | `0x1400bea40` | complete dtor — proven for AddShape: `FUN_1400b1540` calls base dtor, frees 0x218 if `(flags&1)` (ev_f7b17366…) [H] |
| 2–4 | +0x10… | `0x14001cc80` ×3 (stub) | same | same | no-op stubs [M] |
| 5 | +0x28 | `0x14001c220` | same | same | unidentified [U] |
| 6 | +0x30 | `0x1400be460` | `0x1400be930` | `0x1400be930` | Undo hook, called by slot 11 [M] |
| 7 | +0x38 | `0x1400be440` | `0x1400be8d0` | `0x1400be8d0` | Redo hook, called by slot 12 [M] |
| **8** | **+0x40** | **`0x1400cfd70`** | **`0x1400c2e60`** | **`0x1400c3980`** | **Do/Redo core — per-class unique; performs the work [H]** |
| 9 | +0x48 | stub `0x14001cc80` | stub | stub | aux [U] (frame cmds: shared `0x140125540`) |
| 10 | +0x50 | `0x1400afd30` | same | same | **Execute wrapper**: snapshots before/after doc lists, calls slot 8 [H] |
| 11 | +0x58 | `0x1400af7a0` | same | same | Undo wrapper (restore + slot 6) [M] |
| 12 | +0x60 | `0x1400af7f0` | same | same | Redo wrapper (restore + slot 7) [M] |
| 13 | +0x68 | — (vtable ends; next qword `0x14031de28` is data) | — | — | frame-branch only: build before/after frame lists [H] |

Key wrapper evidence, `FUN_1400afd30` (slot 10, ev_7d34d0bc…):

```c
if ((int)param_1[2] < 0) {                       // this+0x10 state, first run
  … FUN_140072d40(doc+0x90, this+0x10);          // snapshot "before"
  cVar2 = (**(code **)(*param_1 + 0x40))(param_1); // slot 8 = Do
  if (cVar2 == '\0') return 0;
}
FUN_140072d40(doc+0x90, this+0x1b*8);            // snapshot "after" (this+0xd8)
return 1;
```

`FUN_1400af7a0` (slot 11, ev_aaa8a8c3…) restores the `+0xd8` snapshot, calls
slot 6 (`*+0x30`), restores the `+0x10` snapshot; `FUN_1400af7f0` (slot 12,
ev_5155312b…) is the mirror image with slot 7 (`*+0x38`). So the dispatcher
entry is slot 10, and slot 8 is the per-class Do core the brief asked for.
Base constructors initialize the two snapshot vectors at `this+0x10` and
`this+0xd8` (`FUN_1400af4f0` calls in `FUN_1400be490`/`FUN_1400be9a0`/
`FUN_1400b1020`).

`CopyNodes` vtable `0x1403044a8` (ev_3b8241e5…): slot 8 = `0x1400cf9e0`
(the copy execute below), slot 9 = `0x1400cfaf0`, slots 10–12 are
`0x14001cc90/a0/c0` stubs — consistent with a shallower base (no undo
snapshots; object is only 0x18 bytes).

## 2. Q1 — `ocopy` capture and `opaste` execute: verbatim, no stacking

### 2.1 Factories capture nothing

`FUN_1400cf9b0` (`ocopy`, ev_9e7cfbf0…; asm ev_135ffedc…):

```c
puVar1 = operator_new(0x18);
puVar1[1] = 0;                                  // doc ptr slot (+8)
*puVar1 = MV_CMD_CopyNodes::vftable;            // 0x1403044a8 (LEA in asm)
*(u1*)(puVar1 + 2) = 0;                         // flag byte (+0x10)
```

`FUN_1400cfd40` (`opaste` ctor, ev_93701e98…): `operator_new(0x1e8)`, base
`FUN_1400be490`, set `MV_CMD_PasteNodes::vftable`. Base `FUN_1400be490`
(ev_40901198…) chains `MV_CMD_NodeEdit` → `MV_CMD_AddNodes`, zeroing three
vectors: `+0x1a0` (before-capture), `+0x1b8`, `+0x1d0` (new nodes). **No node
operands are taken by either factory. [H]**

### 2.2 What `ocopy` execute captures (slot 8 = `FUN_1400cf9e0`, ev_216f193b…)

```c
local_18 = 2;                                            // payload mode field init
FUN_1400638f0(&local_48, *(this+8) + 0xa0, *(this+0x10) != 0);
if (lStack_30 == local_28) return 0;                     // vecB empty → no-op
entry = operator_new(0x40);  *entry = EPH_MetaData<MV_NodeCopy>::vftable;
FUN_140063370(entry+1, &local_48);                       // struct → entry payload
old = map_insert(doc+0x14c8, entry);                     // replaces previous copy
if (old) old->vtable[0](old, 1);                         // destroy old payload
return 1;
```

`FUN_1400638f0(out, doc+0xa0, flag)` (ev_6df6cf49…) builds the clipboard
struct `{vecA@0, vecB@+0x18, mode@+0x30}`:

- `vecA` = copy of the current selection (`doc+0xa0`) via the vector-assign
  `FUN_140127fb0` (ev_c1fdff3a…; stride-0x10 shared-ptr pairs, refcount++).
- `vecB` = the **selected children (node byte `+0xa0 != 0`) of the
  `MV_GroupNode` ancestor** of the selection: it walks the last selected
  node's `+0x40` parent chain looking for `MV_GroupNode`
  (`PTR_s_MV_GroupNode_140360710`), `dynamic_cast`s via `FUN_1402561c4`,
  then filters group children at `group+0x68/+0x70` by the `+0xa0` flag.
  No group / no selected children ⇒ `vecB` empty ⇒ copy returns 0.
- If `flag != 2` (always true from `ocopy`, flag ∈ {0,1}): every `vecB`
  element is **replaced in place by a clone** — fresh `MV_XformNode`
  (`FUN_14013c6c0`, ev_ec114ac4…, alloc 0xb8) filled by `FUN_14005cc50`
  (mode 1) or by vcall slot 4 `(*dst+0x20)` (mode 0) — then
  `FUN_1400640e0(out)` runs.

`FUN_1400640e0` (ev_e794c50d…) extracts a context transform from `vecA`
(`FUN_14005f500` → `FUN_14004f9e0`, ev_881b95e5…: 3×3 signed-permutation
matrix + translation → packed `(t[3], rotcode)`) and premultiplies it onto
each clone with `FUN_14005cb80` (ev_39a5e6a1…), which **returns immediately
for the identity transform** (`t == 0 && rotcode == 4`); otherwise it
composes node `+0x10` transform and every child transform at `+0x20`
(stride 0x18) via `FUN_14004fb00`. Finally `vecA` is cleared. So the only
translation adjustment in the chain is this copy-time, group-context
premultiply — identity ⇒ verbatim. [H]

### 2.3 Paste execute (slot 8 = `FUN_1400cfd70`, ev_c257f334…)

```c
cVar1 = FUN_14013ed70(*(this+8) + 0x14c8, &local_98);   // clipboard lookup
if (!cVar1 || lStack_80 == local_78) return 0;          // vecB empty → fail
FUN_14005fae0(local_28, &local_98);                     // copy vecA
FUN_140063690(&local_60, local_28, &lStack_80, local_68); // reconvert (mode incl.)
FUN_140127fb0(this+0x1d0, &local_48);                   // result vecB → this+0x1d0
return FUN_1400be300(this);                             // AddNodes tail
```

- Getter `FUN_14013ed70(doc+0x14c8, out)` (ev_8926dfd7…) walks the
  type-tagged map (tag `PTR_vftable_140360e40`), copies payload `vecA`, and
  calls the same converter with the **stored** mode:
  `FUN_140063690(out, vecCopy, payload+0x20 /*vecB*/, *(payload+0x38) /*mode*/)`.
- Converter `FUN_140063690(out, srcVec, midVec, mode)` (ev_529e3457…):
  `out.vecA = srcVec`; `out.mode = mode`; then:
  - `mode == 2`: `out.vecB = midVec` by plain vector-assign — **same shared
    node objects, translations untouched**;
  - else: `out.vecB` = per-element clones (fresh XformNode + `FUN_14005cc50`
    for mode 1, vcall slot 4 otherwise), then `FUN_1400640e0(out)` — but on
    the Paste path `out.vecA` is empty (Copy cleared it), so the
    premultiply is a no-op. Empty `midVec` ⇒ both cleared, mode forced to 2.
- `FUN_14005cc50(dst, srcPair)` (ev_1b5ef5e6…) deep-copies verbatim: name
  string at `+0x80`, transform round-tripped through matrix→packed form
  (`src+0x10/+0x18/+0x1c` → `dst+0x10..0x1c`, no added offset), content ref
  `+0x40`, vectors `+0x70`/`+0x20`, byte `+0x38`. **No translation offset.
  [H]**
- Tail `FUN_1400be300` (ev_3cc300f4…): if `this+0x1a0` empty, capture it from
  `doc+0xa0`; always capture `this+0x1b8` from `doc+0xd0`; clear byte `+0xa0`
  on `+0x1b8` nodes (deselect); `FUN_140076480(doc+0x90, this+0x1a0,
  this+0x1d0)` splices new nodes in; set byte `+0xa0 = 1` on new nodes
  (select); return `vecNew` non-empty.

Note the double conversion (getter converts, Paste execute converts again):
with stored mode 0/1 the inserted nodes are clones-of-clones, still with
verbatim translations. Mode 2 is never written by the `ocopy` chain (Copy
passes 0/1), so the shared-verbatim branch is unreachable via
`ocopy`→`opaste` as shipped. [M]

**Q1 verdict [H]: stacking/offset = NO.** Paste inserts clipboard nodes at
their stored translations — shared pointers in mode 2, verbatim clones in
modes 0/1. The sole transform math is the copy-time context premultiply,
identity-guarded.

## 3. Q2 — Union/Intersect: N-ary fold over `doc+0xd0`, read at execute

Base `FUN_1400be9a0` (ev_0a54f2df…) = `MV_CMD_RemoveAndAddNodes`: NodeEdit
chain, then zero `[0x34..0x3f]` = vectors `+0x1a0` (before), `+0x1b8`
(operands), `+0x1d0` (result), `+0x1e8` (removed). Derived ctors
`FUN_1400c2e30` (ev_8233e0ee…) / `FUN_1400c3950` (ev_f3a17c4d…):
`operator_new(0x200)` + base + vftable store. **No operands in constructors.
[H]**

Execute prologue (Union `FUN_1400c2e60` ev_a9cdabab…; Intersect identical
lines 160–169 in ev_f4410d34…):

```c
FUN_140127fb0(this+0x1b8, *(this+8) + 0xd0);        // operands ← doc+0xd0
if (*(this+0x1b8) == *(this+0x1c0)) goto tail;      // empty → be7c0 only
if (count == 1 && chain contains MV_ShapeNode) goto tail;  // single-shape guard
FUN_14005f500(*(this+8) + 0xa0, local_ctx);         // context ← doc+0xa0
```

Then per operand (stride-0x10 loop over `this+0x1b8`): read model at
`node+0x40`, skip empty models (dims `+0x28` vs `+0x34`), decode node flags
`+0x1c` (flip bits 0x10/0x20/0x40, axis fields) into a rotation matrix
(`FUN_14004f700`/`FUN_140052120`), accumulate the union AABB, clamp to a
±0x80 box around the centre, resize+memset the work buffer at
`model+0x660` (dims `+0x660/+0x664/+0x668`, strides `+0x670/+0x674`, data
`+0x678`; `FUN_14012af90` + `FUN_14022b110(…,0,…)`), and fold each operand.

Combine helpers prove the fold direction:

- **Union** `FUN_1400c2670` (ev_479a863d…), write site lines 372–381
  (pseudocode lines of that evidence):

```c
if (inBounds && (pb = (u8*)(y*strideY + z*strideZ + x + *(dims+0x18)), *pb == 0)) {
  *pb = srcVoxel[3];  dirty = 1;        // byte buffer, first-writer-wins
}
```

- **Intersect** `FUN_1400c4650` (ev_9bc5b94f…), lines 380–396: stamp buffer
  is `int32[idx]`; writes only when `stamp == param7-1`, then
  `stamp = param7` and copies the operand's voxel byte into the result
  buffer if still 0. The execute loop increments the stamp per **valid**
  operand (`local_398 = ++iVar21`, Intersect lines 474/486, call at 487;
  buffer allocated by `FUN_14012b580(local_298, sx*sy*sz)` line 455), and
  the result pass keeps voxels with `stamp == iVar21` (line 528) — “covered
  by every valid operand”, first operand's colour kept.

Both then build `MV_ShapeModel` (0xd0) → `MV_ShapeNode` (0xa8) →
`MV_XformNode` (0xb8) shared chain, register it under `doc+0xf0`
(`FUN_140128910`), append to `this+0x1d0`, and finish with `FUN_1400be7c0`
(ev_faa89527…): capture `this+0x1a0` from `doc+0xa0` if empty,
`FUN_140076a40(doc+0x90, this+0x1a0, this+0x1b8, this+0x1e8)` (remove
operands), `FUN_140076480(doc+0x90, this+0x1a0, this+0x1d0)` (add result),
select result, return `(operands || result) non-empty`.

Field semantics: `doc+0xa0` = selection list (also Copy/Paste source);
`doc+0xd0` = flat operand/shape list consumed here; `doc+0x90` = scene node
container (splice target); `doc+0xf0` = node registry append. Names are
inferred from use. [M]

**Q2 verdict [H]:** operands are a **list of N** snapshotted from
`doc+0xd0` at execute time and folded; there is no A/B pair anywhere.
Selection A/B as separate stored operands does not exist — `doc+0xa0` is
only the selection context/before-capture.

## 4. Q3 — `aadd` (AddFrame): explicit id-range upsert; `arev` = Reverse

### 4.1 Finding the handler

`search_strings("aadd", literal)` returns **nothing** in both case modes
(ev_c2b63a4b… case-sensitive, ev_3b7d33c6… case-insensitive): the 4-char
string at `0x140316e44` is not Ghidra-defined string data, so the string
inventory misses it (known inventory limitation). `search_bytes
"61 61 64 64 00"` hits exactly `0x140316e44` in `.rdata` (ev_cd938557…).
Reading the blob (ev_e982b10c…) shows the `a*` command cluster:

```
0x140316e2c "aset"   0x140316e34 "asel"   0x140316e3c "astep"
0x140316e44 "aadd"   0x140316e4c "adel"   0x140316e54 "arev"
```

Xrefs: `"astep"` ← `0x1400df774`; `"aadd"` ← `0x1400df7af`, `0x1400df860`
(ev_79b0db6f…) — two registrations. Containing function
`FUN_1400ddc80` (0x1400ddc80–0x1400df91b); its assembly (ev_48240e3f…)
shows the uniform registration idiom — build `std::string` from the literal
(`FUN_14012c080`), then `FUN_14001d4d0(table, &name, &factory, flags)`:

| Name | Table (RCX) | Factory (R8) | Class |
|---|---|---|---|
| `aset` @0x1400df70a | RSI | `0x1400afdf0` | [U] |
| `asel` @0x1400df739 | RSI | `0x1400b01d0` | [U] |
| `astep` @0x1400df774 | RSI | `0x1400b0920` | `MV_CMD_StepFrame` (ev_7b7ab65c…) |
| **`aadd` @0x1400df7af** | **RDI** | **`0x1400b1500`** | **`MV_CMD_AddShapeFrame`** |
| `adel` @0x1400df7ea | RDI | `0x1400b1620` | `MV_CMD_DeleteShapeFrames` |
| `arev` @0x1400df825 | RDI | `0x1400b16c0` | `MV_CMD_ReverseShapeFrames` |
| **`aadd` @0x1400df860** | **RBX** | **`0x1400b1590`** | **`MV_CMD_AddXformFrame`** |
| `adel` @0x1400df89f | RBX | `0x1400b1670` | `MV_CMD_DeleteXformFrames` |

Factories (all `operator_new(0x218)` except Reverse 0x210):

- `FUN_1400b1500` AddShapeFrame (ev_eb9bbf6b…; asm ev_504b31be…):
  base `FUN_1400b1020`, `*(this+0x210) = -1` (qword), vftable `0x1402bc958`.
- `FUN_1400b1590` AddXformFrame (ev_5f1cfb25…; asm ev_3269f4e0…):
  base `FUN_1400b11c0`, `*(this+0x210) = -1`, vftable `0x140303338`.
- `FUN_1400b1620`/`FUN_1400b1670` Delete*Frames (ev_cfbddf4a…/ev_dc5a04d1…):
  same bases, dword `-1` at `+0x210`.
- `FUN_1400b16c0` ReverseShapeFrames (ev_f2d377a6…; asm ev_d5379107…):
  base `FUN_1400b1020`, no range field, vftable `0x140304550`.

Base `FUN_1400b1020` (ev_9d65a761…) = `MV_CMD_IRemoveAndAddFrames<MV_ShapeNode>`:
NodeEdit chain + zero `[0x34..0x41]` (`+0x1a0` node pair, vectors `+0x1b0`,
`+0x1c8`, `+0x1e0`, `+0x1f8`). Xform base `FUN_1400b11c0` is its twin. [M]

### 4.2 Execute: slot-8 engine + slot-13 hook

Frame vtables (ev_68abc572…/ev_3daff35e…/ev_4f283ae0…): slot 8 =
`0x1401260d0` (shape engine, shared by Add+Reverse), `0x1401259b0` (xform
engine); slot 13 = `0x1401257a0` (AddShape hook), `0x140125680`
(AddXform hook), `0x140125150` (Reverse hook); slots 10–12 remain the
shared wrappers of §1.

Engine `FUN_1401260d0(this)` (ev_8123b7c4…): resolve current `MV_ShapeNode`
from `doc+0x90` (chain walk for `PTR_s_MV_ShapeNode_140360378` +
`FUN_1402561c4` cast) into `this+0x1a0/+0x1a8`; call hook
`slot13(this, this+0x1e0 /*before*/, this+0x1f8 /*after*/)`; copy current
frames (`node+0x78`) into an id-indexed temp of `0x169` (361) entries;
compact/merge before/after; if equal return 0; else clear before-ids in
temp, load after-entries, rebuild **ascending by id** into `this+0x1c8`,
write back `FUN_1401280d0(node+0x78, …)`, notify
`FUN_1400747f0(doc+0x90, 0x40)`, return 1.

AddShape hook `FUN_1401257a0` (ev_b905e0d3…):

```c
lo = max(*(i32*)(this+0x210), 0);  hi = min(*(i32*)(this+0x214), 0x168);
if (hi < lo) return 0;
before = ids[lo..hi];                                   // placeholders
for k in 0..(hi-lo): after[k] = { id=lo+k,
                                  payload=copy(*(node+0x1a0) + 0x68), flag=1 };
return 1;
```

AddXform hook `FUN_140125680` (ev_5c9c9bfd…) is identical except payload =
transform ints copied from `*(node+0x1a0)+0x10/+0x18`, stride 0x18.

Consequences:

- **Position semantics [H]:** frames are created at explicit ids
  `[lo..hi]` held in the command (`+0x210/+0x214`, clamped `0..0x168`).
  There is no “append at end” and no “after current frame” logic in the
  command; whatever range the dispatcher wrote before execute is upserted.
  Factory default `-1/-1` fails the hook (`lo→0 > hi=-1`) — so the range
  **must** be set by the caller after factory creation. Who sets it
  (current-frame ± UI range) is **[U]** (not traced; factories are
  registered bare as creators).
- **Overwrite semantics [H]:** because the engine rebuilds from an
  id-indexed temp, adding an id that already exists replaces its payload
  and sets flag 1. Add *is* the replace path for frames.
- **Reverse hook** `FUN_140125150` (ev_2bba1643…): `after = copy(current
  frames)`, then swap payloads `i ↔ n-1-i` in place (ids untouched) —
  temporal reversal of frame contents. `arev` ≠ replace. [H]
- **Replace elsewhere:** strings `MV_CMD_ReplaceByColor`,
  `MV_CMD_ReplaceSelection`, RTTI `.?AVMV_CMD_ReplaceSelection@@`, and a
  `"replace"` action registered in menu builder `FUN_140112840` at
  `0x1401149ae` via `FUN_140090fd0` (ev_61cf1cdb…, ev_2d072cfa…,
  ev_0147b4db…, asm ev_c8f77662…) prove a ReplaceSelection command exists
  in the binary, but it is **not** part of the `a*` frame set and its
  factory/execute were out of scope here. [M]

## 5. TODOs for vox-ice (precise)

### Paste/Copy (Q1)

- `Clipboard` store: map keyed by payload type holding
  `{selection_snapshot, cloned_nodes, mode}`; `Copy` must capture the
  **selected children of the selected group** (flag-byte filter), not the
  raw selection, and must clone at copy time (fresh nodes, verbatim
  transforms) then premultiply the selection-context transform
  (identity-guarded compose over node + children). Decide explicitly
  whether to replicate the group filter or document the divergence.
- `PasteCommand`: constructor takes **no nodes**; resolve clipboard at
  execute, deep-clone stored nodes verbatim (no offset/stacking), insert,
  select inserted, capture before/after doc lists for undo (slot-10
  pattern). Skip the original double conversion; a single clone level is
  observationally equivalent here. Mode-2 “shared nodes” aliasing: either
  omit (recommended; unreachable via `ocopy` in the original) or model as a
  distinct linked-paste mode — do not silently share mutable nodes.
- Empty clipboard / empty payload ⇒ execute returns false, no doc change.

### Union/Intersect (Q2)

- Commands take no operands; at execute, snapshot the current flat
  shape-selection list into the command (undo needs the same list for
  removal) and snapshot the selection context. Implement as N-fold:
  Union = zeroed byte volume at the operands' union AABB, first-writer-wins
  per voxel, respecting per-node rotation/flip decoding; Intersect =
  per-voxel coverage count, keep `count == valid_operands`, first
  operand's voxel byte. Both must skip empty models and replicate (or
  explicitly drop) the guards: empty list ⇒ no-op; single `ShapeNode`
  operand ⇒ abort for Union (verify Intersect guard parity before coding).
- Result is exactly one new node wrapping the baked model; operands are
  removed, result added+selected, all under one undo unit
  (before = selection capture, removed = operands, after = result).
- Voxel volume layout to mirror if interop matters: dims `(sx,sy,sz)`,
  strides `sy`, `sx*sy`, data `sx*sy*sz` bytes; AABB clamp ±0x80 around
  centre is an original quirk — replicate only if bit-parity is required.

### AddFrame / Delete / Reverse (Q3)

- `AddFrames(kind=Shape|Xform, lo, hi)`: validate/clamp `0 ≤ lo ≤ hi ≤
  0x168` (360); payload for every id in range = copy of the *current* node's
  shape reference (Shape) or transform (Xform), flag=1; upsert into the
  node's frame list sorted by id (existing ids overwritten — document this
  as the ReplaceFrame behaviour; do not add a separate Replace command for
  frames).
- `DeleteFrames(kind, lo, hi)` and `ReverseFrames` (payloads reversed,
  ids unchanged) as siblings sharing the before/after-list engine +
  slot-10-style undo snapshots of the frame list.
- Resolve `[U]` before finalizing UX: who writes `lo/hi` (UI range fields)
  and the CopyNodes `+0x10` mode flag setters in the original; if vox-ice
  chooses “append after last/current” defaults, mark them as vox-ice
  policy, not original behaviour.

## 6. Limitations / unknowns

- Document field *names* (`+0x90/+0xa0/+0xd0/+0xf0/+0x14c8`) are inferred
  from use sites only. [M]
- Slot 5 (`0x14001c220`), slot 9, and stub semantics unidentified. [U]
- Mode-2 clipboard writer and `CopyNodes+0x10` setter not traced; static
  evidence shows the `ocopy` chain only ever stores modes 0/1. [U]
- `FUN_1400638f0` group-walk + `FUN_140076480` splice internals read at
  call level, not line-by-line. [M]
- DeleteFrames executes and `MV_CMD_ReplaceSelection` factory/execute not
  decompiled (names/registration only). [U]
- Ghidra pseudocode artifacts: several calls show lost prototypes
  (`FUN_140127fb0()`/`FUN_1400640e0()` arg lists, 7-arg Intersect helper);
  argument reconstructions above follow from call sites and are marked
  where inferred.
