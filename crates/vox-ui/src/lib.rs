//! User interface for Vox Ice (Phase 6).
//!
//! Planned stack (ADR-0001 / audit §05): **egui + eframe** with the wgpu
//! renderer; the 3D viewport is an `egui-wgpu` paint callback fed by
//! `vox-render`. Every user gesture is translated into a
//! `vox_core::Command` — the UI never mutates a document directly.
//!
//! Design tokens implement the **« Clair minéral chaud »** DA decided in
//! Phase 1 (warm light mineral surfaces, terracotta/ochre accents, free
//! geometric typography — final tokens in Phase 6, `docs/brand/`).
//!
//! No widgets ship yet; this crate pins the boundary so `vox-app` can
//! compose `vox-core + vox-formats + vox-ice + vox-render + vox-ui`
//! without circular dependencies.
