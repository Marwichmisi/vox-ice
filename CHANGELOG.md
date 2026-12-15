# Changelog

## [Unreleased]

### Added
- Workspace Rust Neu : `vox-core` (document voxel borné 256³, palette 256,
  matériaux DICT préservés, commandes sérialisables + journal undo/redo atomique).
- `vox-formats` : lecteur/écrivain `.vox` v150/v200 borné, préservation verbatim
  des chunks non modélisés (`nTRN/LAYR/rOBJ/rCAM…`), warnings explicites, refus atomique.
- `vox-ice` : format natif `.ice` v1 (en-tête 48 o + sections CRC-32
  `PAL1/MDL1/MAT1/RAW1/IMP1/NOTE/META`), spécification `docs/formats/ice.md`.
- `vox-cli` : `inspect` et `convert` (.vox ↔ .ice) headless.
- `vox-render` / `vox-ui` / `vox-app` : frontières de crates vides et documentées
  (rendu wgpu et UI egui en Phases 5–6, sans prétendre les livrer).
- ADR-0001 : décisions Phase 1 (stack egui+wgpu, XS double voie sandboxée,
  path-tracer CPU déterministe, DA « Clair minéral chaud », Ghidra ≥12.2 pour REA).
