//! Shared editor state enums and small value types (extracted
//! from app.rs; behaviour unchanged).

use vox_core::Model;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Tool {
    Attach,
    Erase,
    Paint,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum BrushMode {
    Vox,
    Box,
    Face,
    GeoLine,
    GeoSquare,
    GeoCircle,
    Select,
    Pattern,
    Marquee,
    /// XS shader brush (reference `b_mode code`, key C): applies the
    /// shader from the XS panel, committing only the brush region.
    Code,
}

/// World-editor brush (reference `b_obj`): move objects, marquee
/// object select, wrap placement, pattern placement (keys M/N/P).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum WorldBrush {
    Move,
    Marquee,
    Wrap,
    Pattern,
    /// Click an object to duplicate it beside itself (matrix W-09
    /// "move/duplicate" brushes; key D in world mode).
    Duplicate,
}

/// Marquee select flavour (reference `b_msel`): screen rect, brush
/// stroke, or 3D box.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MarqueeMode {
    Rect,
    Brush,
    Box,
}

/// Region-select flavour (reference `b_region`): same palette colour
/// everywhere, or the connected region (colour/geo, 4/8 neighbours).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RegionMode {
    SameColor,
    Connected,
}

/// Snapshot of one copied world object (Ctrl+C/V/X in world editor).
#[derive(Clone)]
pub(super) struct ObjClipboard {
    /// Cloned Transform node (frames/attrs), child id remapped on paste.
    pub(super) transform: vox_core::scene::Node,
    /// Cloned Shape node (model list remapped on paste).
    pub(super) shape: vox_core::scene::Node,
    /// Cloned bound model (used for deep paste).
    pub(super) model: Model,
    /// Source model index (used for reference paste).
    pub(super) src_model_id: i32,
    /// Parent group id at copy time, if any.
    pub(super) parent_group: Option<i32>,
    /// true = paste gets a fresh model copy, false = shared reference.
    pub(super) deep: bool,
}

/// Result of a viewport pick (model index + local hit + owning transform).
pub(super) struct Pick {
    pub(super) midx: usize,
    pub(super) hit: vox_render::Hit,
    pub(super) transform_id: Option<i32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RenderShape {
    Cube,
    Lego,
    MarchingCubes,
    Sphere,
    Cylinder,
    Clay,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Mode {
    Model,
    Render,
}
