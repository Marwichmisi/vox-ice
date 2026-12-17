//! Editor display options (extracted from viewport.rs).

/// Display toggles (editor Display panel parity).
#[derive(Clone, Debug)]
pub struct PaintOpts {
    pub edges: bool,
    pub wireframe: bool,
    pub constant_shading: bool,
    pub grid: bool,
    pub frame: bool,
    pub axes: bool,
    /// Paint non-selected scene objects behind the active model.
    pub bg_objects: bool,
    /// Faces facing away from the key light are shadowed by
    /// neighbouring voxels (simple occlusion, editor preview).
    pub shadow: bool,
    /// Per-face ambient occlusion from same-face neighbours.
    pub ao: bool,
    /// Distance fade toward the background at the viewport edge.
    pub fade: bool,
    /// World-unit rulers along the viewport bottom/left edges.
    pub ruler: bool,
    /// Orientation view cube (top-right corner glyph).
    pub view_cube: bool,
    /// Fixed edge-stroke color (None = darken the face color).
    pub edge_color: Option<[u8; 3]>,
    /// Ground grid line color (RGBA).
    pub grid_color: [u8; 4],
    /// Model frame box color (RGBA).
    pub frame_color: [u8; 4],
    /// Model index treated as the active (foreground) model.
    pub active_model: usize,
    /// Current voxel selection, highlighted on the active model.
    pub selection: Option<std::collections::HashSet<(u8, u8, u8)>>,
}

impl Default for PaintOpts {
    fn default() -> Self {
        Self {
            edges: true,
            wireframe: false,
            constant_shading: false,
            grid: true,
            frame: false,
            axes: true,
            bg_objects: true,
            shadow: false,
            ao: false,
            fade: false,
            ruler: true,
            view_cube: true,
            edge_color: None,
            grid_color: [130, 118, 100, 110],
            frame_color: [196, 90, 46, 200],
            active_model: 0,
            selection: None,
        }
    }
}
