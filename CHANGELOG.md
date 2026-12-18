# Changelog

All notable changes to Vox Ice are documented here.
Format follows [Keep a Changelog](https://keepachangelog.com/) loosely.

## [0.2.0] - 2026-12-17

Parity closure wave over the `v0.1.0` baseline, driven by two
REA/Ghidra re-analysis rounds (`docs/reverse/10-rea-m-confidence.md`,
`11-rea-axis-cpu.md` — all former `[M]` export uncertainties now `[H]`).

### Added

- **Hotkeys & dialogs**: full reference `hotkey.txt` contexts (project
  Ctrl+O/P/S with native rfd dialogs, model/world/renderer contexts,
  snap 6/Ctrl+6 window screenshot, numpad slots), persisted remapping.
- **World editor**: object clipboard (deep/reference/cut-as-reference),
  olevel enter/leave with selection scoping, world brushes actually
  wired (marquee/wrap/pattern), wrap spacing, world-space boolean
  (rotations honored, multi-operand fold), hidden nodes/layers honored
  in rendering/picking/framing.
- **Animation**: replace/move-follow frames, loop-aware playback,
  range/speed/local-global time, pack/unpack, console `a*` family.
- **Console**: `o*` world family, `mtl_*` material clipboard, `cmd`
  undo/redo, `denoise exec/save/close`, `set b_mode/b_type/b_obj`,
  `o 2d|iso|slice|cube|pcl` exports.
- **Renderer**: true MIS power heuristic (sun disc vs cosine/GGX/HG
  pdfs), per-lobe bounce budgets, sparse-volume traversal (8³ blocks,
  byte-identical output), sky modes (gradient/uniform/atmosphere),
  parameterised sun (pitch/yaw/radius/color, CLI + UI), translucent
  shadows, Clay SDF shape with cell size, Lego inset, film controls
  (expo/vignette/ACES/gamma/clamp/focus) in app and CLI, linear-HDR
  progressive accumulation, OIDN plugin loader (REA-documented
  `denoise` 7-arg ABI via libloading) with CLI/console/auto wiring.
- **Exports**: REA-exact ISO/2D rasterizers, MC colour subdivision
  with the exact mono-fan rule, arbitrary axis maps (`AxisMap`,
  `--axis XZ-Y`, det-aware winding) on OBJ/PLY/MC plus CLI
  `--scale/--cw/--local/--selection`.
- **Editor**: XS code brush limited to the brush region, axis-mode
  stamp extrusion (`mirror & ~axis` + full-extent bounds reset,
  REA 11), region modes (same-colour/connected geo/26-neighbour),
  marquee Rect/Brush/Box, 2D brush flattening, screen pipette via
  window capture, palette gestures (Ctrl/Alt/Ctrl+Alt), disk palette
  loading, material `_ior/_density/_ri`, camera speeds.
- **Viewport**: ruler + orientation view-cube, customizable
  edge/grid/frame colors, AO/shadow/fade/bg-objects consumption.
- **i18n**: every UI label routed through `tr_key` (~210 keys);
  `config/dict.txt` regenerated from the call sites, with a coverage
  test (`dict_covers_every_ui_key`) pinning call sites to the file.
- **Console completion (G-01)**: `lay_vis/lay_col/lay_sort`,
  `oalign/oflip/osel_layer/onewpatt/s_patt/ounion/ointer`,
  `set opos_x|y|z`, `cam save|load`, `task play|photo|spin|anim`,
  `prim`, `sel_col`, `pal_sel/pal_set/pal_add/pal_mul`, `xs_load`
  (all journaled like mouse edits, covered by app tests).
- **Flood fill of enclosed empty space** (`floodfill` console +
  Modify button, core BFS with border-seeded exterior marking).
- **Transforms**: arbitrary-angle `rot`, axis-subset `scale`/`repeat`,
  selection gizmo RotX/RotY/RotZ; configurable primitive radius.
- **XS**: `i_color_sels[256]` palette array and camelCase aliases
  (`iMirror/iAxis/iRand/iIter/iFrame`, REA 09).
- **Palette**: HSV numeric fields; hue sort now remaps voxel indices
  (appearance preserved); palette `Random` shares the panel path.
- **Per-format export prefs**: `io_mc_axis`, `io_2d` size/shadow/
  outline, `io_iso` outline, `io_cube` margin (prefs panel + console
  wiring), plus a reference `config.txt` parser
  (`vox-formats::configtxt`) wired to CLI `export-iso/export-sprite2d
  --config`.
- **OIDN before/after**: raw and filtered frames are kept as a pair,
  shown side by side in the Render tab; `denoise save` writes the
  shown "after" frame instead of re-denoising.

### Fixed

- Camera-slot persistence: TOML cannot serialize `None`, so prefs
  save always failed; slots now serialize as an index→camera map.
- Autosave recovery path mismatch (project-folder write vs cwd-only
  probe); recovered documents no longer overwrite the autosave on
  Ctrl+S; successful saves clear autosaves.
- Scatter bounce budget double-decrement; PT reset key now includes
  sun/sky/SPP/budgets/expo; hotkey persistence for F-keys and
  punctuation keys.
- Several round-2 audit bugs: scatter budget double-decrement,
  hidden shapes still drawn/pickable, loop toggle ignored by
  playback, dead `io_cw` preference.
- OBJ import panicked on face indices referencing undeclared
  vertices (found by the new corrupt-input tests); positive indices
  are now bounds-checked like negative ones.

### Changed

- Every source file ≤ ~400 lines (except the generated MC table):
  app/world/console/CLI/render modules split by responsibility.
- Test suite grows to 180 tests, including the first `vox-app`
  suite, direct XS builtin/uniform tests, compiled identity-OIDN
  plugin test, committed `testdata/*.vox` fixtures so CI fixture
  tests are non-vacuous, and truncation/garbage corpora for
  HDR/PNG/OBJ/sprite/text-component imports.

## [0.3.0] - 2026-12-17

Parity rounds 4-6 over the `v0.2.0` baseline, driven by REA reports
12-14 (`docs/reverse/12-rea-world-cmds.md`, `13-rea-textcomp.md`,
`14-rea-clay-atmosphere.md`). Weighted parity recomputed honestly in
`docs/parity-matrix.md`: **249.5/263 ≈ 94.9 %**, 41/46 critical lines
at 100 % (the ≥97 % bar remains unmet — four critical lines are
structurally capped by clean-room constraints, itemised there).

### Added

- **Reference `config.txt` startup seeding** (F-07): shipped-layout
  `config/config.txt` seeds io_*/view prefs when present (explicit
  TOML keys still win); parser + CLI `--config` from the previous wave.
- **Independent import fixtures** (F-03): QB/XRAW/SLAB/OBJ/PNG files
  generated by a Python encoder written from the REA layouts
  (`packaging/gen_import_fixtures.py`), parsed exactly by Rust tests.
- **Text components rewritten to the reference byte format** (F-06,
  REA report 13): `kind : { key = 'value' }` blocks, EPH lexer
  (`//`/`/* */` comments, `#` rejected, `:`/`=` interchangeable,
  last-duplicate-wins), C `%g`/`%f` formatting, per-kind reset/merge
  semantics and `_bounce`/`_env` clamps.
- **Exact Clay shape** (R-02, REA report 14): trilinear corner-bit
  isosurface (iso 0.5) with Catmull-Rom ray cubic + extremum
  bracketing + 10 bisections and analytic-gradient normals;
  SPHR/CYLI radius corrected to `0.25 + 0.24990001·cell`.
- **Exact atmosphere sky** (R-03, REA report 14): 16×8 single-scatter
  integrator, CPU coefficients `10^{1.5d}`, reference defaults,
  sun-disc attenuation via `out_scatter`; app sliders + CLI `--atm-*`.
- **Cancellable background jobs** (R-07): turntable and Render Anim
  run on worker threads with cooperative cancellation (`task stop`
  works during a batch); shared snapshot renderer guarantees
  identical frames to the interactive path.
- **Composite scene snap** (C-04): key 6 renders every visible
  scene leaf at its composed world frame, not only model 0.

### Fixed

- World boolean now composes ancestor transforms (same helper as the
  viewport painter), folds N operands (REA-verified fold semantics),
  and removes operand nodes like the reference shared tail.
- Animation unpack preserves the leaf frame/layer and shape/entry
  attributes; frame add is now the REA upsert-by-id engine.
- Path tracer evaluates MIS-weighted direct sun at every diffuse
  vertex (not only the first hit); glass reflection uses the exact
  Fresnel equation with principled discrete MIS pairing pdfs.
- Voxel scale (`cell_size`) now applies to the cube raycaster too.
- Test suite grows to 233 tests.

## [0.3.1] - 2026-12-17

### Fixed

- World copy/paste rewritten to the REA-verified semantics (report 15):
  last-anchor group capture in group order, selection-fold context
  premultiply on all frames, inverse rebasing and destination-group
  prepend on paste; root-level copy now fails like the reference.
- Drop placement aims at the hover pointer's ground cell.

### Changed

- Weighted parity: 254.5/263 ≈ 96.8 % (strict scoring retained by
  user arbitration; four clean-room-capped lines documented).

## [0.1.0] - 2026-12-16

First public release: clean-room Rust voxel editor (egui) reading
`.vox` and the native `.ice` format, OBJ/PLY/MC/XRAW/QB/SLAB/ACT/PNG
formats, CPU path tracer, XS sandbox interpreter, Linux `.deb` +
AppImage and Windows `.exe` artefacts via CI.
