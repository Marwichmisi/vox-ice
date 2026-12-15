# Vox Ice

Éditeur voxel 3D et renderer **100 % Rust**, reconstruction propre (clean-room) des
fonctionnalités de MagicaVoxel 0.99.7.1 : éditeur modèle (brosses vox/face/box/géométrie/XS/pattern),
éditeur monde (scène, groupes, références, layers), palette 256 couleurs et matériaux unifiés,
renderer path-tracing, animation, console — plus le format natif **`.ice`** et une CLI headless.

**Licence : MIT.** Aucun code ni asset MagicaVoxel n’est copié : l’implémentation est fondée sur
les spécifications publiques du format `.vox` (repo MIT d’ephtracy) et sur l’analyse des fichiers
échantillons livrés. Voir `docs/adr/0001-decisions-and-stack.md`.

## État (Phase 3 en cours)

- [x] `vox-core` : document voxel, palette, matériaux préservés, commandes sérialisables + journal undo/redo
- [x] `vox-formats` : lecteur/écrivain `.vox` borné (v150/v200, chunks préservés, refus atomique)
- [x] `vox-ice` : format `.ice` v1 (en-tête + sections CRC-32, spec `docs/formats/ice.md`)
- [x] `vox-cli` : `inspect` / `convert` (.vox ↔ .ice) sans fenêtre
- [ ] Rendu wgpu + path-tracer CPU déterministe (Phase 5)
- [ ] UI egui + DA « Clair minéral chaud » (Phase 6)
- [ ] AppImage + `.deb` Linux, `.exe` Windows en CI (Phase 7)

## Utilisation (headless, dès maintenant)

```bash
cargo run -p vox-cli -- inspect path/to/model.vox
cargo run -p vox-cli -- convert model.vox model.ice
cargo run -p vox-cli -- convert model.ice model.vox
cargo test --workspace
```

## Architecture

| Crate | Rôle |
|---|---|
| `vox-core` | Document, commandes, undo — aucune dépendance UI/GPU |
| `vox-formats` | `.vox` (puis obj/ply/qb/xraw/png/hdr…) bornés et testés |
| `vox-ice` | Format natif `.ice` versionné |
| `vox-render` | Rendu wgpu (Phase 5) |
| `vox-ui` | Interface egui + tokens DA (Phase 6) |
| `vox-app` | Binaire desktop (composition) |
| `vox-cli` | CLI headless — surface testable du futur MCP |

La parité fonctionnelle est mesurée par une matrice pondérée (score cible ≥ 97 %,
fonctionnalités critiques à 100 %) ; la recherche MCP (sans implémentation) est documentée
dans le workspace d’audit d’origine.
