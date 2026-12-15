# ADR-0001 — Décisions Phase 1 et stack initiale

Statut : acceptée (décisions utilisateur, Q1–Q8, 2026-12-15). Préparée à partir des audits
RE/CSP (Context7) consignés dans le workspace d’audit (`docs/reverse/05-stack-rust.md`).

## Décisions

| # | Décision | Choix retenu |
|---|---|---|
| Q1 | Emplacement | Repo `vox-ice/` en sous-dossier ; le dossier MagicaVoxel livré reste intact (fixtures en lecture seule) |
| Q2 | GUI/rendu | **egui/eframe + wgpu 30** (callbacks `egui-wgpu`) ; Iced rejeté en repli documenté |
| Q3 | Shaders XS | **Double voie** : interpréteur Rust sandboxé/déterministe par défaut (sous-ensemble couvrant les 7 shaders livrés + `voxel()/palette()/color_sel()`), WGSL/wgpu optionnel et explicite seulement. Tout exécution externe est désactivée pour les documents non fiables |
| Q4 | Rendu fidélité | Path-tracer **CPU déterministe** (headless/CLI) + passe temps réel wgpu ; tolérances image publiées par ligne de parité (pas de prétention octet-identique vs GPU OpenGL d’origine) |
| Q5 | Formats v1 | Tous les formats confirmés, par vagues : `.vox` → mesh (`obj/ply/mc`) → volumiques (`qb/xraw/slab/iso/2d/slice/pcl/cube`) + palette/`hdr`/jpeg/composants |
| Q6 | DA | **« Clair minéral chaud »** : surfaces claires minérales, accents ocre/terracotta, typographie libre géométrique (licences vérifiées en Phase DA). Logo/palette/icônes originaux, jamais dérivés des assets d’origine |
| Q7 | Publication | GitHub public `Marwichmisi/vox-ice`, MIT, dès la release Phase 8 ; clean-room documentée |
| Q8 | Reverse | Installation **Ghidra ≥ 12.2** pour REA (12.1.4 installé rejeté : `provider_unavailable`) ; en attendant, preuves par fixtures + spec publique MIT |

## Dépendances adoptées à ce stade (toutes vérifiées Context7 en Phase 1)

- `serde 1.0` (derive) — MIT OR Apache-2.0 **[confirmée Context7 `/serde-rs/serde`]**
- `thiserror 2.0` — MIT OR Apache-2.0 **[confirmée `/dtolnay/thiserror`]**, libs uniquement
- `anyhow 1.0` — MIT OR Apache-2.0 **[confirmée `/dtolnay/anyhow`]**, binaires uniquement
- `clap 4.5` (derive) — MIT OR Apache-2.0 **[confirmée `/clap-rs/clap`]**

Prévues (étapes suivantes, vérification licence + ADR avant adoption) : `egui/eframe 0.37`,
`wgpu 30` (licence à confirmer), `glam 0.34`, `tracing 0.1` (à confirmer), `toml 1.x`,
`postcard 1.0` (commandes), `bytemuck 1.25`, `criterion 0.8` (dev), `cargo-deb` + linuxdeploy,
WiX (CI Windows). Rejetés : Bevy, imgui-rs (cf. audit §05).

## Format `.ice`

En-tête maison + sections CRC-32 (plutôt que bincode brut) : format stable, versionné,
lisible sans dépendance de sérialisation externe, erreurs explicites. Voir `docs/formats/ice.md`.
Raison du refus de bincode seul : aucune garantie de compatibilité longue durée lue dans
Context7 ; l’en-tête propre porte magic/version/CRC et les sections sont indépendamment validables.
