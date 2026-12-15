//! GPU rendering for Vox Ice (Phase 5).
//!
//! Planned stack (ADR-0001 / audit §05): **wgpu 30** (Vulkan/Metal/DX12)
//! with `glam` math and `bytemuck` transfers. The renderer consumes an
//! immutable snapshot of `vox_core::Document` data — it never mutates the
//! document and knows nothing about egui. The interactive viewport is
//! presented to the UI through an `egui-wgpu` paint callback.
//!
//! This crate intentionally ships no rendering yet: Phase 5 adds the
//! sparse meshing pass, the display options (edges/grid/ground/AO…),
//! and the optional WGSL path-tracer preview alongside the deterministic
//! CPU tracer in `vox-core`/CLI. Keeping the crate empty-but-compiling
//! proves the workspace boundary early without pretending to render.
