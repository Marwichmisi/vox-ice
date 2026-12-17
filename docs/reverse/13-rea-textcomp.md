# Text components (`i_comp`/`o_comp`): exact textual format — REA report

Target (read-only, never executed): `MagicaVoxel-0.99.7.1-win64/MagicaVoxel.exe`,
PE32+ x86-64, ImageBase `0x140000000`,
SHA-256 `cfdf78ad4695912e1635b98c762f8793334c554e9b2e6bb7d1f8ec3af3ac69af`
(verified by `open_binary` in this session).
Provider: Ghidra 12.2 via REA (`binary_session` reported closed, target opened
with `provider_id: "ghidra"`; target left open at the end, no
`close_binary`/`reset_investigation` issued, as instructed).
Method and vtable-slot map (slot 8 = Do, slot 9 = argument hook, slot 10 =
execute wrapper on the NodeEdit branch) follow
`docs/reverse/12-rea-world-cmds.md`, re-verified here for this command pair.

Confidence tags: **[H]** = directly observed in pseudocode/assembly ·
**[M]** = interpretation corroborated by structure/call graph ·
**[U]** = not established.

Evidence IDs are shortened (`ev_xxxxxxxx…`); full records are retained in the
REA investigation. Where no ID is given, the address is the stable locator.

## 0. Executive answer

1. **Five kinds, selected by one string field. [H]** `mtl`, `render`,
   `camera`, `note`, `arg` — nothing else. The kind is the `std::string` at
   `this+0x10` of the 0x30-byte command object, written by the slot-9 hook
   (see §1.3): **Export copies the raw argument verbatim; Import lexes the
   first identifier token and lowercases it** — an asymmetry that makes
   `o_comp MTL` write an empty file while `i_comp MTL` works.

2. **The format is not `key = value` lines at file level. [H]** It is the
   generic EPH lexer/parser structure (`"[Error] EPH_Lexer :: …"` strings):
   blocks `kind : { … }`, entries `key = 'value'` or bare `'value'`:

   ```
   mtl : {
       _id = '5'
       _type = '_metal'
       _metal = '0.5'
   }
   ```

   Writer lines are exactly `"%s : {\n"`, `"    %s = '%s'\n"`,
   `"    '%s'\n"`, `"}\n"` (`FUN_14000a6c0` = fprintf wrapper,
   ev_c299b314…; closing literal `DAT_140319698` = `"}\n"`,
   ev_98dfc402…). **All values are single-quoted, raw, unescaped**; bare
   form is used iff the value string is empty. No header, no footer, no
   blank lines between blocks. LF in the format strings; the file is
   opened with `_wfopen(path, L"w")` (mode at `0x14030a8cc`, ev_0aa9cfe6…),
   so on Windows text-mode CRT translation yields CRLF on disk **[M]**.

3. **Reader tolerates a lot, writer emits little. [H]** Import skips
   `<= 0x20` whitespace anywhere, `//` and `/*…*/` comments (not `#`),
   accepts `:` or `=` interchangeably (any number of separators), bare or
   double/single-quoted values, hex/octal/binary integers, multi-line
   quoted strings, and header names case-insensitively. Duplicate keys:
   last wins (unordered_map). Unknown keys: silently ignored. Malformed
   file: lexer logs `[Error] …` and the import becomes a no-op (§3.4).

4. **Camera slot = `_id` key inside the block. [H]** Each camera block's
   first entry is `_id = '<decimal slot index>'` (0-based position in the
   global camera vector). Render has no `_id`: it is 15 sub-dicts
   discriminated by their own `_type` key (`_bounce`, `_env`, …).
   Materials likewise key by `_id` (palette byte value, plus a fixed
   slot 256). Notes/args are purely positional bare entries.

5. **This invalidates the current `textcomp.rs` grammar** (dotted keys,
   `#` comments, unquoted values, `mat.N.`/`camera.N.` prefixes,
   rOBJ/rCAM dict dumping). §6 lists the rewrite.

## 1. Registration, factories, vtables, kind selection

### 1.1 Finding the commands

`search_strings("i_comp")` → `0x140316b68` (ev_93f416a5…);
`search_strings("o_comp")` → `0x140316b70` (ev_a7b9b159…);
`search_bytes` confirms both singletons in `.rdata`
(ev_991321fa…/ev_a2842893…). The blob at `0x140316b00` (ev_d630013c…)
shows the neighbouring registrations `i_pal`/`o_pal`/`i_patt`/`s_patt`.
Xrefs: `"i_comp"` ← `0x1400ddf6e` (ev_54360a71…), `"o_comp"` ←
`0x1400ddfb5` (ev_e1a97815…) — both inside the command-table registration
function `FUN_1400ddc80` already mapped in report 12. Its assembly
(ev_48240e3f…) shows the uniform idiom
(`FUN_14012c080` string ctor, then `FUN_14001d4d0(table,&name,&factory,flags)`):

| Name | String addr | Table (RCX) | Factory (R8) | Flags (R9) | Class (RTTI strings) |
|---|---|---|---|---|---|
| `i_comp` @`0x1400ddf6e` | `0x140316b68` | RSI = `RBX+0x16d0` | **`0x1400d6930`** | 1 | `MV_CMD_ImportComponent` (`0x140316830`, `.?AV…@@` @`0x1403682e0`) |
| `o_comp` @`0x1400ddfb5` | `0x140316b70` | RSI | **`0x1400d5af0`** | 1 | `MV_CMD_ExportComponent` (`0x140316818`, `.?AV…@@` @`0x140369af8`) |

`find_xrefs_to_name("MV_CMD_ImportComponent")` is unresolved (ev_84989360…,
ev_feef4a2a…) — expected: these are RTTI/data names, not symbols; the plain
strings are referenced only from `0x140360398`/`0x140360898` (RTTI
descriptors, ev_c0e3dc07…/ev_1c100a0b…).

### 1.2 Factories and vtables

Both factories are identical modulo vtable (Import ev_31df7e3b…, asm
ev_dbc1f59d…; Export ev_fdf52ac1…, asm ev_6e6dfd50…):

```c
puVar1 = operator_new(0x30);              // FUN_140228a94
puVar1[1] = 0;                            // +0x08 doc pointer (set by dispatcher)
*puVar1 = MV_CMD_ImportComponent::vftable; // 0x140306760
puVar1[2] = 0;  puVar1[4] = 0;  puVar1[5] = 0xf;   // std::string at +0x10: empty SSO
```

Object layout: `+0x00` vtable, `+0x08` doc*, `+0x10` **kind string**
(`_Ptr/_Buf`, `_Len` at +0x20, `_Cap` at +0x28). The factory never writes
`+0x18` (inline-buffer tail) — harmless: length 0, and slot 9 clears the
string before assigning.

Vtables (13 slots, direct `MV_CMD` branch like `CopyNodes` in report 12;
slot 8 = Do, slot 9 = kind hook, slots 10–12 stubs):

| Slot | Import `0x140306760` (ev_8c6ae407…) | Export `0x1402bc340` (ev_18056d5a…) | Role |
|---|---|---|---|
| 8 (+0x40) | **`0x1400d6970`** | **`0x1400d5b30`** | Do/execute core |
| 9 (+0x48) | `0x1400d80c0` | `0x1400d68f0` | set kind from argument (§1.3) |
| 10–12 | `0x14001cc90/a0/c0` | same | stubs (no undo snapshots; object is 0x30 bytes) |

### 1.3 How the kind is selected — slot 9 asymmetry [H]

- **Export** slot 9 `FUN_1400d68f0(this, char* arg)` (ev_9ee05c47…):
  `FUN_14012c080(this+0x10, arg, strlen(arg)); return 1;` — whole argument
  copied verbatim, no validation, no case folding.
- **Import** slot 9 `FUN_1400d80c0(this, char* arg)` (ev_1e1d8040…):
  re-lexes `arg` with the EPH tokeniser; succeeds only if the first token
  has flag bit 2 set (identifier token, type 4); assigns the raw token
  text to `this+0x10`, then lowercases every byte (`tolower` loop).
  Quoted or numeric arguments return 0.

Consequence: kind comparisons in Export slot 8 are byte-exact
(`"mtl"`, `"render"`, `"camera"`, `"note"`, `"arg"`), so an uppercase or
otherwise decorated Export kind matches nothing (§2.1). Import kind is
pre-lowercased, and block-header matching is case-insensitive anyway (§3.3).

## 2. Writer — Export slot 8 `FUN_1400d5b30` (ev_43727075…)

### 2.1 File-dialog prologue and dispatch

- Default filename: document name string copied from `*(doc+0x90)`; if
  empty, `"untitled"`; `".txt"` (`DAT_1403167e4`, ev_2f43803c…) appended
  via `FUN_14012f730` when missing **[M]**.
- If `*(doc+0x1588) == 0` (no file-dialog owner) return 0. Otherwise
  `FUN_140020740(owner+8, &DAT_14036e6c0, name, "Setting (*.txt)")` shows
  the save dialog; cancel ⇒ return 0. `FUN_14000a5b0` opens the chosen
  path (`_wfopen(path, L"w")`, path converted UTF-8→wide codepage
  65001, ev_6afb0c4c…); failure ⇒ return 0.
- Dispatch on the kind string (`this+0x10`) in this order, all byte-exact:
  `mtl` (len 3) → `render` (len 6) → `camera` (len 6) → `note` (len 4,
  `DAT_140315908` = `"note"`, ev_c9aba43a…) → `arg` (len 3, `a`,`r`,`g`).
  **Unknown kind: no branch runs, the (already created) file is closed
  empty, and the function returns 1.** [H]

### 2.2 The one printing loop (all kinds) [H]

Every kind builds a `vector<pair<string,string>>` dict (stride 0x40:
key string at +0, value string at +0x20), then (only if non-empty):

```c
fprintf(file, "%s : {\n", kindString);            // this+0x10 verbatim
for (entry : dict) {
  if (entry.value.empty()) fprintf(file, "    '%s'\n", entry.key);
  else                     fprintf(file, "    %s = '%s'\n", entry.key, entry.value);
}
fprintf(file, "}\n");                              // DAT_140319698
```

Pairs are built by `FUN_140131f70` (vector insert copying two strings,
ev_f1c1ff50…) / append idiom. **No escaping anywhere**: a value containing
`'` or `\n` is written raw and will not round-trip (§3.2). Floats use
MSVC `snprintf` with `"%g"` (`DAT_1403112e4`, ev_93c4f6a8… is `"%f"` for
arg; `"%g"` read at `0x1403112e4` in §2.3), ints use the hand-rolled
decimal `FUN_140002330` (ev_2f4a658c…). `fclose` on all paths; return 1.

### 2.3 Per-kind sources and dict construction

#### `mtl` — materials array `*(doc+0xe68)`, stride 0x30 [H]

Gate: `*(doc+0xe68) != 0`. Palette order comes from the byte array behind
`*(doc+0x90)+0x30` (count `(end-begin)>>2`); iteration starts at index 1.
For each palette byte `b` (a material id 1–255):

1. seed dict with `("_id", itoa(b))` — so the dict is **always non-empty**
   and a block is always printed, even for an all-default material;
2. `FUN_140050ce0(materials + b*0x30, &dict)` (ev_7b00d38e…) appends, in
   this order (material struct = `int f[12]`, `f[0]` type, `f[1]` media,
   `f[2..11]` floats):

   | Key | Condition | Value |
   |---|---|---|
   | `_type` | `f[0] != 0` | type-name table `0x14035d1a8`[f[0]]: 0=`_diffuse`, 1=`_emit`, 2=`_blend`, 3=`_metal`, 4=`_glass`, 5=`_media` |
   | `_media_type` | `f[1] != 0` | media table `0x14035d180`[f[1]]: 0=`_absorb`, 1=`_scatter`, 2=`_emit`, 3=`_sss` |
   | `_media` | `f[1] != 0` | `itoa(f[1])` |
   | loop `i=0..9` over `f[i+2]` | skip when equal to default (0.0, except `f[5]`/`f[6]` default 1.0) | key/value per below, `"%g"` |

   Loop keys: `i=0` → `"_alpha"` = `f[2]`; `i=3` → `"_ior"` = `f[5]-1.0`;
   otherwise table `0x1402d9160`[i] = `_trans,_metal,_rough,_ri,_sp,_g,_d,_emit,_flux,_ldr`
   for `i=0..9` (so `i=0`/`i=3` table names `_trans`/`_ri` are shadowed by
   the special cases), value = `f[i+2]` raw.

3. print block if dict non-empty (always). After the loop, one extra block
   for slot 256: `("_id","256")` + `FUN_140050ce0(materials+0x3000,…)`
   (0x100 × 0x30), printed under the same rule.

Block order = palette order (not sorted by `_id`). [H]

#### `render` — settings struct at `doc+0xe28` via `FUN_140089ea0` [H]

`FUN_140089ea0(doc+0xe28, &vec<dict>)` (ev_4e392b94…) appends **15 dicts**;
Export prints each non-empty dict as its own `render : { … }` block
(each dict starts with `_type`, so all 15 blocks are always written).
Fields are offsets into the settings struct; `itoa`/`%g` as noted:

| # | `_type` value | Keys (in order) |
|---|---|---|
| 1 | `_bounce` | `_diffuse`=itoa(i32@+0xb8), `_specular`=itoa(+0xbc), `_scatter`=itoa(+0xc0), `_energy`=%g f32@+0xc4 |
| 2 | `_env` | `_mode`=itoa(i32@+0x180) |
| 3 | `_inf` | `_i`=%g f32@+0x194, `_k`=`"%d %d %d"` bytes @+0x190,+0x191,+0x192, `_angle`=`"%g %g"` f32@+0x184,+0x188, `_area`=%g @+0x18c, `_disk`=itoa(i32@+0x198) |
| 4 | `_uni` | `_i`=%g @+0x1a0, `_k`=`"%d %d %d"` bytes @+0x19c… |
| 5 | `_ibl` | `_path`=string @+0x1a8, `_i`=%g @+0x1e8, `_rot`=%g @+0x1ec, `_angle`=`"%g %g"` (two f32s; offsets elided in pseudocode) |
| 6 | `_atm` | `_ray_d`=%g, `_ray_k`=`"%d %d %d"`, `_mie_d`=%g, `_mie_k`=triple, `_o3_d`=%g, `_o3_k`=triple, `_mie_g`=%g |
| 7 | `_fog_uni` | `_d`=%g @+0x204, `_k`=triple @+0x200…, `_g`=%g @+0x20c |
| 8 | `_lens` | `_proj`=itoa(i32@+0x13c), `_fov`=%g @+0x138, `_aperture`=%g @+0xe0, `_blade_n`=itoa(roundf(f32@+0xe4)), `_blade_r`=%g @+0xe8 |
| 9 | `_film` | `_expo`=%g @+0x140, `_vig`=%g @+0x144, `_aces`=itoa(i32@+0x14c), `_gam`=%g @+0x148 |
| 10 | `_bloom` | `_mix`=%g @+0x150, `_scale`=%g @+0x154, `_aspect`=%g @+0x158, `_threshold`=%g @+0x15c |
| 11 | `_ground` | `_color`=`"%d %d %d"` bytes @+0x20…, `_hor`=%g @+0x210 |
| 12 | `_bg` | `_color`=`"%d %d %d"` bytes @+0x30… |
| 13 | `_edge` | `_color` triple @+0x28…, `_width`=%g @+0x3c |
| 14 | `_grid` | `_color` triple @+0x2c…, `_spacing`=itoa(i32@+0x34), `_width`=%g @+0x38, `_display`=itoa(bit 0x10000 of flags@+0x1c) |
| 15 | `_setting` | flag bits of @+0x1c as itoa(0/1): `_ground`(0x20), `_grid`(0x2), `_edge`(0x1), `_bg_c`(0x100), … (tail elided; mirror of §3.5) |

Type-name literals verified by `read_bytes`: `_env`@`0x140314dc0`,
`_inf`@`0x140314dc8`, `_uni`@`0x140314df0`, `_ibl`@`0x140314df8`,
`_atm`@`0x140314e08`, `_lens`@`0x140314e54`, `_film`@`0x140314e94`,
`_mix`@`0x140314ec4`, `_hor`@`0x140314ef8`, `_bg`@`0x140314f00`,
`_i`@`0x140314dd0`, `_k`@`0x140314dd4` (all ev_… in §2.3 batch; see §7).
Colour triples format via `FUN_140132190` = `snprintf("%d %d %d")`
(ev_f0edc866…); `%g` floats via `FUN_140138550`/`FUN_1400016b0` with
`DAT_1403112e4` = `"%g"` (read in the material-table batch).

**This is not a dump of an `rOBJ` dict.** [H] The source is a typed
settings struct; the exported keys are the 15 sub-dict keys above
(`_env` block = `_type = '_env'` + `_mode = '…'`, never `_env._mode`).

#### `camera` — global camera slots `DAT_14036e808`, stride 0xa0 [H]

Count = `(DAT_14036e810-DAT_14036e808)/0xa0`. For slot `i = 0,1,…`:
seed `("_id", itoa(i))`, then `FUN_14001b4a0(slot, &dict)`
(ev_d83baf1c…) appends in order:

| Key | Source |
|---|---|
| `_mode` | mode-name table[`i32 @ slot+0x98`]: 0=`pers`, 1=`free`, 2=`orth`, 3=`iso`, 4=`none` (strings @`0x140311298`…) |
| `_focus` | `"%g %g %g"` (`FUN_140132260`, ev_a3ba8fdf…) of vec3 @ slot+0x58 |
| `_angle` | `"%g %g %g"` of vec3 @ slot+0x54 area |
| `_radius` | `"%g"` f32 @ slot+0x70 |
| `_frustum` | `"%g"` f32 @ slot+0x40 |
| `_fov` | `"%g"` f32 @ slot+0x9c (key `DAT_1403112fc` = `"_fov"`) |

Printed if non-empty (always, due to the `_id` seed). **Q(e) answer: the
slot is designated solely by the `_id` entry, first in every camera block.
[H]**

#### `note` — global `vector<string>` `DAT_14036e738`, stride 0x20 [H]

Dict = one pair per note, in global order: `(noteText, "")`. Because the
value is empty, notes print bare: `    '<text>'\n`. Single block, printed
iff the vector is non-empty. No `_id`, no numbering in the text.

#### `arg` — global XS arg descriptors `DAT_14036e878`, stride 0x60 [H]

Iterate entries while `*(int*)entry >= 0` (break on first negative).
Dict pairs: `(snprintf("%f", (double)*(float*)(entry+0x50)), "")` —
i.e. the current **value** (`+0x50`; min/max live at +0x48/+0x4c per
report 09) formatted with `%f` (six decimals, e.g. `1.500000`), printed
bare-quoted like notes. Names/types of the descriptors are **not**
exported; the file is a positional float list. [H]

## 3. Reader — Import slot 8 `FUN_1400d6970`

Evidence: analyze summary ev_36699722…, parent ev_95b680fc…, pseudocode
pages ev_71abf8e5…, ev_83240cff…, ev_0891fdb6…, ev_5031e62d…,
ev_05d2aed7…, ev_0550200b…, ev_b52c706f…, ev_76c7a4db… (43 553 code units).

### 3.1 File loading [H]

`*(doc+0x1588)==0` ⇒ return 0. Save dialog
`FUN_140020dc0(owner+8, &DAT_14036e6c0, path, "Setting (*.txt)")`; cancel
⇒ return 0. Chosen path stored to global `DAT_14036e2b0`
(`FUN_14006f600`). `FUN_14000a710` (ev_6d3e294b…) opens `_wfopen(path,
L"rb")` (mode `DAT_14030a8c4`, ev_0aa9cfe6…), `fseek/ftell` sizes the
buffer, `fread`s exactly, NUL-terminates. Read failure ⇒ return 0.
The parser then treats the buffer as a C string (`strlen` in
`FUN_140005df0`): **an embedded NUL truncates the input**. [H]

### 3.2 The EPH lexer/parser — exact grammar machinery

`FUN_140005df0(parser, text)` (ev_0dd5689e…) runs two passes over a
lexer context whose flags word is hardcoded `0x5e0` (bits 5–8, 10 set).
Consequences, all [H] from `FUN_1400054a0` (ev_facd1fa4…),
`FUN_140005520` (ev_3e9c931d…), `FUN_140004840` (ev_5fe3aa46…):

- **Whitespace:** any byte `<= 0x20` (space, `\t`, `\r`, `\n`, …) is
  skipped between tokens; `\n` advances the line counter used in errors.
- **Comments:** `/* … */` (to `*/`, unterminated ⇒ error 7 logged) and
  `//` to end-of-line are skipped. **`#` is not a comment**: it lexes as
  an operator attempt (`##` exists in the operator table, single `#`
  fails with error 13 `undefined punctuation`) — a `#` comment line makes
  the parse fail. [H/M]
- **Identifiers:** `[A-Za-z_]` followed by `[A-Za-z0-9_]` plus — because
  flags bits 6/7/8 are set — `/`, `\`, `.`, `-`. Hence `_env._mode`,
  `a/b`, `x-1` are single bare tokens. Type flag 4.
- **Numbers:** decimal int/float (`digits [.digits] [(e|E)[+-]digits]`,
  `.5` allowed, float must have exponent digits; a trailing `[A-Za-z]`
  is error 16/17 `integer/float bad suffix`), hex `0x…`, octal `0o…`,
  binary `0b…` (FUN_140005090 ev_f5d3517c…, FUN_140005260 ev_c2712a8f…).
- **Quoted strings:** `'…'` (type 2) and `"…"` (type 1); content is the
  raw span (backslashes retained) with flag `0x800` set iff any backslash
  was seen. Newlines inside quotes are **allowed** (line counter bumps).
  Unterminated ⇒ error 5/4, parse fails. Materialisation
  (`FUN_140004360`, ev_2672fbb3…) copies raw text when no backslash;
  otherwise unescapes via `FUN_1401319e0` (ev_837998d2…):
  `\a\b\f\n\r\t\v\'\"\\\?`, `\0`→0, `\xHH…` hex, `\cOOO` octal (digits
  after `c`), and decimal `\DDD` (default case accumulates decimal
  digits). A decoded 0 (from `\0` or an unknown escape like `\q`)
  **truncates the string there**. The tokeniser's escape skipper
  (`FUN_140004f90`, ev_29f16691…) keeps `\'` from ending a `'…'` token.
- **Block string:** `[---[ … ]---]` (type 1, flag bit 5) is also lexed.
- **Operators:** maximal-munch against a table (`FUN_1400053c0`,
  ev_ee555153…; strings at `0x14030a5c0`…: `:`, `=`, `{`, `}`, `(`, `)`,
  `[`, `]`, `<`, `>`, `>=`, `<=`, `==`, `->`, `::`, `++`, …).
  `FUN_140005bb0` (ev_cc2809e5…) consumes the next token iff it is a
  given operator string — exact `memcmp` for quoted tokens, exact
  compare for bare tokens (`FUN_1400044b0`, ev_ca627c67…).
- **Lists/statements:** an element is a token or a list
  `{…}`/`(…)`/`[…]`/`<…>` (`FUN_140006630`, ev_ff90ef2c…;
  `FUN_140006aa0` links children, terminator mismatch logs
  `"expect <op>"`). A statement is `element ((":" | "=") element)*`
  (`FUN_140006500`, ev_84f91ffb…): **colon and equals are interchangeable
  chain linkers**, any count ≥ 0. First pass (`FUN_1400060b0`,
  ev_fb40d9ea… + `FUN_140006160`, ev_5cd08f72…) builds the top-level
  chain. There is no comma/semicolon separator in this grammar.

Net reader grammar for component files (exported shape, with tolerated
variations marked):

```
file      := statement* EOF
statement := element ( (":" | "=") element )*
element   := IDENT | NUMBER | STRING | list
list      := "{" statement* "}"        -- "("…")", "["…"]", "<"…">" also parse
block     := IDENT (":" | "=") "{" entry* "}"
entry     := IDENT ((":" | "=") value)?       -- bare entry: value-less
STRING    := "'" … "'" | '"' … '"'            -- escapes §3.2, newlines allowed
IDENT     := [A-Za-z_][A-Za-z0-9_./\\-]*
```

### 3.3 From parse tree to dicts [H/M]

- Import first counts top-level nodes whose header token matches the
  kind string via `FUN_1400045c0` (ev_58b99575…): length check then
  **case-insensitive** ASCII compare (quoted headers compare after
  unescaping). Count 0 ⇒ no branch runs, return 1 (no-op).
- For `mtl`/`render`/`camera`, each matching block's entries are folded
  into an `unordered_map<string,string>` by `FUN_140138ed0`
  (ev_6eb8fc84…): key = first element's token text, value = second
  element's token text (empty/absent for bare entries — with the quirk
  that a bare token's "value" resolves to the *next sibling's* string
  **[M]**). Insertion is `unordered_map::operator[]` (`FUN_1401484a0`,
  ev_13b2e221…) followed by value overwrite ⇒ **duplicate keys: last
  wins** [H]. Key equality is exact memcmp (`FUN_140151790`,
  ev_d64e0585…); lookups are case-sensitive except `_type`, which goes
  through `FUN_1400072f0` (ev_5335ab07…): exact hit returns the value;
  miss scans case-insensitively only to log a warning and returns a
  static empty string (so `_TYPE` never dispatches).
- Typed value parsers re-lex the *value string* and read one token:
  - int (`FUN_14000a020`→`FUN_1400057f0`, ev_dc7229b6…/ev_ef4d7bc8…):
    optional `+`/`-` operator token (`DAT_14030a640`=`"-"`,
    `DAT_14030a63c`=`"+"`), then an integer token in dec/hex/oct/bin
    (`FUN_140004750`, ev_a7547e50…). Trailing junk after the first token
    is ignored. Empty/non-integer ⇒ fail.
  - float (`FUN_14000a1c0`→`FUN_140005950`, ev_383f3641…/ev_6973a01c…):
    optional sign, then integer token (→double) or decimal float token
    (strtod helper `FUN_140131c30`, ev_6be768e1…). Fail ⇒ caller leaves
    the field unchanged (most keys).
  - vec3 (`FUN_14014d190`, ev_8b385aa4…): 1 float broadcasts to all
    three components; exactly 3 floats succeeds; 2 floats fails.
  - colour (`FUN_14000a290`): up to 4 ints via the int parser, each
    clamped 0–255, missing components 0, base value preset `0xff000000`.
- Map-get helpers `FUN_140138610` (float), `FUN_140138c60` (int),
  `FUN_140138bc0` (colour) implement "find exact key; parse; assign
  only on success" (ev_0e5a70f8…/ev_7aecc3d7…/ev_20916018…).

### 3.4 Failure behaviour [M]

Lexer errors set an error code and log
`"[Error] EPH_Lexer :: ( %d : %d ) : %s\n"` (or `"[Error] ( %d : %d ) : %s\n"`
for structural errors like `empty list` / `unsupported list type` /
`expect }`). `FUN_140005df0` then resets the parser and returns 0;
Import ignores that return value, the block count is 0, and the command
returns 1 having changed nothing. (Read failure and dialog cancel are
the only return-0 paths.) Treat "parse failure ⇒ silent no-op + log"
as [M] (return-value handling read from slot 8, reset semantics from
`FUN_140005df0`).

### 3.5 Per-kind apply [H unless noted]

- **`mtl`:** per matching block, in file order: FNV-1a hash of `"_id"`
  is computed inline (`0xcbf29ce484222325` / `0x100000001b3` — MSVC
  `std::hash<string>`), `_id` looked up and int-parsed; missing/unparsed/
  negative/`>= materialSlotCount` ⇒ block skipped. `FUN_140051320`
  (ev_de6472bd…) then **zeroes the temp material first**
  (`f[5]=f[6]=1.0`, all else 0) and fills it from the block: `_type` via
  `FUN_1400072f0` + case-insensitive table search
  (`FUN_140002760`, ev_0c0c3f54…; unknown ⇒ −1 stored), `_media_type`
  likewise, the 10 `_trans`-table keys as floats, `_media` as
  `roundf`→media index (`FUN_14022f938`, ev_7bcc19e9…), `_alpha`,
  `_ior` (stored +1.0), then `_weight` dispatch by type
  (1→`f[9]`; 3→`f[3]` + `_spec`→`f[6]+1`; 4→`f[2]` + `_att` gate +
  randomised `f[8]`, media:=0; 5→`f[8]` randomised, media:=1;
  `_plastic` alias→type 3 + `_spec_p`→`f[5]+1`, reachable only when
  `_weight` parsed), then the `_g0/_g1/_gw` triple (all three required:
  `f[7]=(g1-g0)*gw+g0`), then `FUN_1400509e0` finalise **[U]**.
  Consequence: a second block for the same `_id` **replaces** the first
  from defaults — no merging. After all blocks, temp slots are copied
  back to `*(doc+0xe68)` for the palette byte list (or the global
  `DAT_14036e718` index list when `DAT_14036e714 != 0`), and slot 256
  unconditionally. Unknown keys ignored. [H]
- **`render`:** per matching block, `FUN_14008c7e0(doc+0xe28, blockMap)`
  (ev_bbdebfe5…) reads `_type` via `FUN_1400072f0`; exact (case-sensitive)
  dispatch on `_bounce|_env|_inf|_uni|_ibl|_atm|_fog_uni|_lens|_film|_bloom|_ground|_bg|_edge|_grid|_setting`
  (`memcmp` against the literals of §2.3); unrecognised/missing `_type`
  ⇒ block ignored. Within a branch only known keys are read (missing/
  unparseable ⇒ field unchanged), then branch clamps apply — e.g.
  `_bounce`: diffuse clamp 0..15 (negative→0), specular/scatter clamp
  5..15, energy clamp [1,5000] defaulting to 1 out of range; `_env`:
  mode clamp 0..2. Multiple render blocks merge key-by-key, later wins.
  [H for structure; clamp table beyond `_bounce`/`_env` not fully read — U]
  After all blocks: notify via `*(doc+0x1928)` vcall slot (0x58), broadcast
  `MV_Event` type 4, and a `"]]"` (`DAT_14031661c`) log-string artefact
  through `FUN_1400920c0` **[U, peripheral]**.
- **`camera`:** per matching block: `_id` lookup + int parse, bounds
  `0 <= id < globalCameraCount`, else skip; `FUN_14001ba60(slot+id*0xa0,
  blockMap)` (ev_7cef9ee9…) applies: `_mode` case-insensitive match
  against `pers/free/orth/iso/none` (match ⇒ `FUN_14001a930(slot)`,
  unmatched ⇒ −1 sentinel, no apply), `_fov`→f32@+0x9c, `_frustum`
  (rescales f32@+0x3c preserving ratio to f32@+8), `_angle` vec3 via
  `FUN_14001af10`, `_focus` vec3→@+0x58 with derived-field recompute,
  `_radius`→f32@+0x38 clamped ≥0 with recompute. Missing keys leave the
  slot unchanged (no zeroing, unlike materials). [H]
- **`note`:** `FUN_14013fb40` (ev_5ead0456…) collects
  `(firstString, secondString)` pairs from the parsed root; then for
  `i` in `0..<globalNotesCount`: `notes[i] = pairs[i].first` if
  `i < pairsCount`, else `""`. The global vector is **not resized**:
  extra pairs are dropped, missing pairs clear. The branch never checks
  the `note` header name itself (matching happened only in the count
  loop). [H for assign/clear; U for exact pair indexing through the
  iterator reconstruction — see §7]
- **`arg`:** same pair collection; for each global descriptor `i`:
  `value = parseFloat(pairs[i].first)` or `0.0` on missing/unparseable,
  then `FUN_14013e930(doc, &entry.f50, &value)` (ev_5f2e6430…) stores it
  and, if the pointer is registered in the doc map, notifies through
  doc vtable slot 2 with a one-entry map `{existingName: "%f"}`. [H]

## 4. Answers by question

**a. Kinds and selection [H].** `mtl`, `render`, `camera`, `note`, `arg`.
Selected by the command's kind string `this+0x10`, set by slot 9 from the
command argument (Export: verbatim; Import: first identifier token,
lowercased). There is no file-name/extension or in-file kind inference.

**b. Writing format [H].** §2.2 lines; key/value separator is
` = '` … `'` with single quotes around values only; 4-space indent;
`kind : {` header with spaces around `:`; `}` alone on its line; LF in
format strings (CRLF on disk via text mode **[M]**); keys in construction
order (§2.3 tables — for materials `_id` first, then `_type`, `_media_type`,
`_media`, then float loop order); values raw strings (ints decimal,
floats `%g`, arg floats `%f`, triples `"%d %d %d"`, camera vec3
`"%g %g %g"`); no escaping, no comments emitted. Octet-exact example for
the `_env` render sub-dict with mode 1 (second block of a render file):

```
render : {\n    _type = '_env'\n    _mode = '1'\n}\n
```
i.e. bytes `72 65 6e 64 65 72 20 3a 20 7b 0a 20 20 20 20 5f 74 79 70 65
20 3d 20 27 5f 65 6e 76 27 0a 20 20 20 20 5f 6d 6f 64 65 20 3d 20 27 31
27 0a 7d 0a` (LF version; text-mode CRLF doubles each `0a` as `0d 0a`).

**c. Reading tolerances [H].** Whitespace/comments per §3.2 (`//`,
`/*…*/` yes; `#` no); blank lines irrelevant (whitespace); `:`/`=` any
mix/count; values bare/quoted/number tokens; escapes processed only in
quoted strings containing `\` (§3.2 list), unknown escapes truncate;
duplicate keys last-wins; unknown keys ignored; keys case-sensitive
except `_type` lookup warning path and header matching (case-insensitive);
int/float parsing re-lexes the value, ignores trailing junk, accepts
signs and 0x/0o/0b ints; parse failure ⇒ logged no-op returning success
**[M]**.

**d. Sources per kind [H].** §2.3: materials array (palette order, then
slot 256), settings struct `doc+0xe28` (15 sub-dicts), global camera
vector (slot order), global notes vector, global XS arg descriptors
(value field only, positional). **Not** `rOBJ`/`rCAM` chunk dicts and not
`xs_args` name/value pairs as stored by vox-ice.

**e. Camera slots [H].** `_id = '<index>'` as the first entry of each
`camera` block; index = 0-based position in the global camera vector
(`DAT_14036e808`, stride 0xa0). Import requires a parseable in-range
`_id`, otherwise the block is skipped.

## 5. Grammar (target format)

Writer-emitted subset (what vox-ice must produce byte-for-byte, LF form):

```
file    := block*
block   := KIND " : {\n" entry* "}\n"
entry   := "    " KEY " = '" VALUEraw "'\n"      -- VALUEraw non-empty
         | "    '" KEYraw "'\n"                  -- empty value (note/arg)
KIND    := "mtl" | "render" | "camera" | "note" | "arg"
VALUEraw:= <any bytes except NUL; not escaped by writer>
```

Reader-accepted superset: §3.2 EBNF (free whitespace, `//`/`/*…*/`
comments, `:`/`=` interchangeable, bare/double-quoted/list values,
identifier continuation `[A-Za-z0-9_./\\-]`, numeric tokens dec/hex/oct/
bin, escapes per §3.2).

## 6. TODO for `crates/vox-formats/src/textcomp.rs`

1. **Replace the line format entirely.** Delete `key = value`/dotted-key
   rendering and `#` handling. New writer: emit blocks per §5 (`%s : {\n`,
   4-space entries, `KEY = 'VALUE'` or bare `'KEY'`, `}\n`, no leading
   comment, order per §2.3). New parser: implement the §3.2 lexer subset
   (whitespace incl. `\r`, `//` + `/*…*/` comments, `:`/`=` chains,
   bare/single/double-quoted tokens with the escape table, numbers as
   raw token text) — or at minimum the writer subset plus the documented
   tolerances (free spacing, either separator, comments, bare values).
   Keep `UnknownKind` as a vox-ice API error (original silently writes an
   empty file / no-ops — divergence to document, or replicate).
2. **Kinds/prefixes:** drop `mat.N.`/`camera.N.`/`note.N`/`arg.K`
   prefixes. `mtl`: `_id` first (`'N'`, palette order + slot 256),
   material keys per §2.3 table with default-omission and the
   `_alpha`/`_ior` transforms (`_ior` value stored −1.0). `camera`:
   `_id` = rCAM slot prefix value, keys `_mode` (names
   `pers/free/orth/iso/none` — note: textual names, not the numeric
   rCAM dict value; translation needed), `_focus/_angle` vec3 `"%g %g %g"`,
   `_radius/_frustum/_fov` `%g`. Every float via Rust `%g`-equivalent
   (C printf `%g`: 6 significant digits) — **not** Rust `{}` formatting.
3. **`render` is not the rOBJ dict.** Emit/consume the 15 `_type`
   sub-dicts of §2.3 from a settings model; if vox-ice keeps only the
   raw `rOBJ` chunk dict, a translation table rOBJ-key ↔ settings-field
   must be derived (from the .vox load path, not traced here **[U]**)
   and `_type` must be synthesised per sub-dict. Do not dump
   `_env._mode`-style keys.
4. **`note`/`arg`:** bare quoted entries only (positional). `arg` values
   formatted `"%f"` (6 decimals); import assigns positionally, missing ⇒
   clear note / 0.0 arg; never resize target lists on import.
5. **Import semantics:** build per-block maps with last-duplicate-wins;
   unknown keys ignored; `_id` required+int-parsed for mtl/camera
   (skip block otherwise); mtl resets to defaults before applying
   (no merge with existing props); render/camera merge per-key;
   `#` lines are **errors** in the original — either reject or document
   divergence; parse failure in the original is a logged no-op.
6. **Line endings:** emit `\n` (the CRLF on Windows is CRT text-mode
   translation of the original `_wfopen(L"w")`, not part of the format
   strings) — but note the divergence if byte-parity with original
   Windows output files is ever asserted in tests.
7. **Tests:** rewrite `component_round_trips` /
   `render_and_camera_components_round_trip` expectations to §5 bytes
   (e.g. `mtl : {\n    _id = '5'\n    _type = '_metal'\n    _metal = '0.5'\n}\n`
   for a metal material with only `_metal=0.5` non-default); add cases:
   bare note/arg entries, duplicate-key last-wins, `_id` missing ⇒
   skip, `:` separator tolerated, `//` comment tolerated, `#` rejected,
   uppercase header tolerated on import, `%g` formatting (e.g. `1e+06`,
   `0.1`), quoted value with `\'` escape, multi-line quoted note.

## 7. Limitations / unknowns

- Note/arg import pair extraction through `FUN_14013fb40`'s iterator
  reconstruction: assign/clear and positional-float behaviour are [H]
  from the use sites, but the exact indexing (whether a leading
  header pair is consumed) is **[U]** — decompiler iterator voodoo,
  not fully resolved.
- Render apply clamps enumerated only for `_bounce` and `_env`;
  remaining branches read at key level only. `_ibl` `_angle` field
  offsets and `_setting` writer tail key order (`_bg_a`, `_sw`, `_aa`)
  elided in pseudocode slices. **[U]**
- `FUN_1400509e0` (material finalise), `FUN_14001a930`/`FUN_14001af10`
  (camera mode/angle apply), `FUN_140138890` (import slot 9 helper),
  and the render-import `"]]"` artefact (`FUN_1400920c0`) not
  decompiled. **[U]**
- Doc/settings field *names* (`doc+0xe28`, `doc+0x1588`, `doc+0x1928`,
  `doc+0x90`, `doc+0xe68`) are inferred from use. **[M]**
- The fprintf wrapper's callee is named `__stdio_common_vfwprintf` by
  Ghidra, but the format literals are narrow ASCII and the stream is
  `L"w"`; byte output is therefore interpreted as narrow `fprintf`
  semantics. **[M]**
- Slot 10 on these vtables is the shared stub, not the NodeEdit
  execute wrapper of report 12 (consistent with the 0x30-byte object
  and `CopyNodes` pattern). **[M]**
