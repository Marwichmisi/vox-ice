//! Serializable commands + undo journal.
//!
//! UI gestures, CLI invocations, script/MCP calls and importers all emit the
//! same [`Command`] enum. Each applied command records its before-image so
//! undo/redo are symmetric and `replay(empty, journal) == document` holds
//! (MCP invariant #8, audit §04).

use serde::{Deserialize, Serialize};

use crate::{model::ModelError, Document};

mod journal;

pub use journal::Journal;
use journal::JournalEntry;

/// Every mutation of a [`Document`] is one of these (plus future variants;
/// the enum is the versioned contract, hence `#[serde(tag)]`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum Command {
    /// Absolute assignment (idempotent): set each voxel to its index,
    /// 0 = erase. Coordinates are model-local.
    SetVoxels {
        model: usize,
        voxels: Vec<VoxelEdit>,
    },
    /// Set the palette entry `index` (0 = transparent slot).
    SetPalette { index: u8, rgba: [u8; 4] },
    /// Replace a whole model (size + sparse voxels) — the journaled form
    /// of the pure transforms in [`crate::transform`].
    ReplaceModel {
        model: usize,
        size: [u32; 3],
        voxels: Vec<VoxelEdit>,
    },
    /// Append a new empty model of `size` (world-editor "New Object").
    AddModel { size: [u32; 3] },
    /// Remove model `index` (animation frame deletion, object delete).
    RemoveModel { index: usize },
    /// Replace the typed scene graph (nodes + layers); raw chunks are
    /// rebuilt from it, non-scene chunks preserved.
    ReplaceScene { graph: crate::scene::SceneGraph },
    /// Replace all DICT properties of material `id` (1..=256).
    SetMaterial {
        id: u16,
        props: Vec<(String, String)>,
    },
    /// Set palette note line `index` (0..32).
    SetNote { index: usize, text: String },
    /// Replace the whole 256-entry palette (exactly 256 RGBA quads).
    ReplacePalette { entries: Vec<[u8; 4]> },
    /// Fill the inclusive axis-aligned box `min..=max` with `index`
    /// (0 = erase the box).
    FillBox {
        model: usize,
        min: [u8; 3],
        max: [u8; 3],
        index: u8,
    },
    /// Replace every voxel of palette index `from` (must be != 0) by `to`
    /// (0 = erase them) within one model.
    ReplaceIndex { model: usize, from: u8, to: u8 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoxelEdit {
    pub x: u8,
    pub y: u8,
    pub z: u8,
    pub index: u8,
}

/// Hard cap on voxels touched by one command (DoS/context guard).
pub const MAX_EDITS_PER_COMMAND: usize = 1 << 22;

#[derive(Debug, thiserror::Error)]
pub enum ApplyError {
    #[error("model {0} does not exist")]
    NoSuchModel(usize),
    #[error("command would touch {0} voxels (cap {MAX_EDITS_PER_COMMAND})")]
    TooManyEdits(usize),
    #[error("min {min:?} must be componentwise <= max {max:?}")]
    InvertedBox { min: [u8; 3], max: [u8; 3] },
    #[error("ReplaceIndex source index must be != 0 (0 is empty)")]
    ReplaceFromEmpty,
    #[error("duplicate scene node id {0}")]
    DuplicateNodeId(i32),
    #[error("material id {0} out of range 1..=256")]
    BadMaterialId(u16),
    #[error("note index {0} out of range 0..32")]
    BadNoteIndex(usize),
    #[error("palette needs exactly 256 entries, got {0}")]
    BadPaletteLen(usize),
    #[error(transparent)]
    Model(#[from] ModelError),
}

/// Apply `command` to `doc`, journaling its before-image in `journal`.
/// Atomic for [`Command::SetVoxels`]: all coordinates are validated before
/// any cell is touched. Returns the number of voxels/palette entries changed.
pub fn apply(
    doc: &mut Document,
    journal: &mut Journal,
    command: &Command,
) -> Result<usize, ApplyError> {
    // Validate + snapshot before-images first (atomicity).
    let mut entry = JournalEntry {
        command: command.clone(),
        voxel_before: Vec::new(),
        palette_before: None,
        model_before: None,
        scene_before: None,
        added_model: None,
        material_before: None,
        palette_replace_before: None,
        notes_before: None,
        removed_model: None,
        revision_before: doc.revision,
    };
    match command {
        Command::SetVoxels { model, voxels } => {
            let m = doc
                .models
                .get(*model)
                .ok_or(ApplyError::NoSuchModel(*model))?;
            for v in voxels {
                // `get` performs the bounds check (validation phase).
                let prev = m.get(v.x as u32, v.y as u32, v.z as u32)?;
                entry.voxel_before.push((*model, v.x, v.y, v.z, prev));
            }
        }
        Command::ReplaceModel {
            model,
            size,
            voxels,
        } => {
            let old = doc
                .models
                .get(*model)
                .ok_or(ApplyError::NoSuchModel(*model))?
                .clone();
            if voxels.len() > MAX_EDITS_PER_COMMAND {
                return Err(ApplyError::TooManyEdits(voxels.len()));
            }
            // Build the replacement fully first: any error here leaves the
            // document untouched (atomicity).
            let mut fresh = crate::Model::new(*size)?;
            for v in voxels {
                fresh.set(v.x as u32, v.y as u32, v.z as u32, v.index)?;
            }
            entry.model_before = Some((*model, old));
        }
        Command::AddModel { size } => {
            let _ = crate::Model::new(*size)?;
            entry.added_model = Some(doc.models.len());
        }
        Command::RemoveModel { index } => {
            let old = doc
                .models
                .get(*index)
                .ok_or(ApplyError::NoSuchModel(*index))?
                .clone();
            entry.removed_model = Some((*index, old));
        }
        Command::ReplaceScene { graph } => {
            let mut seen = std::collections::HashSet::new();
            for n in &graph.nodes {
                if !seen.insert(n.id()) {
                    return Err(ApplyError::DuplicateNodeId(n.id()));
                }
            }
            entry.scene_before = Some(doc.raw_chunks.clone());
        }
        Command::ReplacePalette { entries } => {
            if entries.len() != 256 {
                return Err(ApplyError::BadPaletteLen(entries.len()));
            }
            entry.palette_replace_before = Some(doc.palette.clone());
        }
        Command::SetMaterial { id, .. } => {
            if !(1..=256).contains(id) {
                return Err(ApplyError::BadMaterialId(*id));
            }
            let slot = (*id - 1) as usize;
            entry.material_before = Some((slot, doc.materials[slot].clone()));
        }
        Command::SetNote { index, .. } => {
            if *index >= 32 {
                return Err(ApplyError::BadNoteIndex(*index));
            }
            entry.notes_before = Some(doc.notes.clone());
        }
        Command::SetPalette { index, .. } => {
            let c = doc.palette.get(*index);
            entry.palette_before = Some((*index, [c.r, c.g, c.b, c.a]));
        }
        Command::FillBox {
            model, min, max, ..
        } => {
            if min.iter().zip(max).any(|(a, b)| a > b) {
                return Err(ApplyError::InvertedBox {
                    min: *min,
                    max: *max,
                });
            }
            let m = doc
                .models
                .get(*model)
                .ok_or(ApplyError::NoSuchModel(*model))?;
            // Corner checks validate the whole box (rectangular model).
            let _ = m.get(min[0] as u32, min[1] as u32, min[2] as u32)?;
            let _ = m.get(max[0] as u32, max[1] as u32, max[2] as u32)?;
            let volume = (max[0] - min[0] + 1) as usize
                * (max[1] - min[1] + 1) as usize
                * (max[2] - min[2] + 1) as usize;
            if volume > MAX_EDITS_PER_COMMAND {
                return Err(ApplyError::TooManyEdits(volume));
            }
            for z in min[2]..=max[2] {
                for y in min[1]..=max[1] {
                    for x in min[0]..=max[0] {
                        let prev = m.get(x as u32, y as u32, z as u32)?;
                        entry.voxel_before.push((*model, x, y, z, prev));
                    }
                }
            }
        }
        Command::ReplaceIndex { model, from, .. } => {
            if *from == 0 {
                return Err(ApplyError::ReplaceFromEmpty);
            }
            let m = doc
                .models
                .get(*model)
                .ok_or(ApplyError::NoSuchModel(*model))?;
            let hits = m.voxels().filter(|v| v.index == *from).count();
            if hits > MAX_EDITS_PER_COMMAND {
                return Err(ApplyError::TooManyEdits(hits));
            }
            for v in m.voxels().filter(|v| v.index == *from) {
                entry.voxel_before.push((*model, v.x, v.y, v.z, v.index));
            }
        }
    }
    let changed = apply_inner(doc, command)?;
    doc.revision += 1;
    if changed > 0 {
        journal.undo_stack.push(entry);
        journal.redo_stack.clear();
    }
    Ok(changed)
}

pub(super) fn apply_inner(doc: &mut Document, command: &Command) -> Result<usize, ApplyError> {
    match command {
        Command::SetVoxels { model, voxels } => {
            let m = doc
                .models
                .get_mut(*model)
                .ok_or(ApplyError::NoSuchModel(*model))?;
            let mut changed = 0;
            for v in voxels {
                let cur = m.get(v.x as u32, v.y as u32, v.z as u32)?;
                if cur != v.index {
                    m.set(v.x as u32, v.y as u32, v.z as u32, v.index)?;
                    changed += 1;
                }
            }
            Ok(changed)
        }
        Command::ReplaceModel {
            model,
            size,
            voxels,
        } => {
            let slot = doc
                .models
                .get_mut(*model)
                .ok_or(ApplyError::NoSuchModel(*model))?;
            let mut fresh = crate::Model::new(*size)?;
            for v in voxels {
                fresh.set(v.x as u32, v.y as u32, v.z as u32, v.index)?;
            }
            let changed = if fresh == *slot { 0 } else { 1 };
            *slot = fresh;
            Ok(changed)
        }
        Command::AddModel { size } => {
            doc.models.push(crate::Model::new(*size)?);
            Ok(1)
        }
        Command::RemoveModel { index } => {
            if *index >= doc.models.len() {
                return Err(ApplyError::NoSuchModel(*index));
            }
            doc.models.remove(*index);
            Ok(1)
        }
        Command::ReplaceScene { graph } => {
            let rebuilt = crate::world::with_scene_chunks(doc.raw_chunks.clone(), graph);
            let changed = if rebuilt == doc.raw_chunks { 0 } else { 1 };
            doc.raw_chunks = rebuilt;
            Ok(changed)
        }
        Command::ReplacePalette { entries } => {
            if entries.len() != 256 {
                return Err(ApplyError::BadPaletteLen(entries.len()));
            }
            let mut arr = [crate::Rgba::TRANSPARENT; 256];
            for (i, e) in entries.iter().enumerate() {
                arr[i] = crate::Rgba::new(e[0], e[1], e[2], e[3]);
            }
            let new_pal = crate::Palette::from_entries(arr);
            if new_pal == doc.palette {
                Ok(0)
            } else {
                doc.palette = new_pal;
                Ok(1)
            }
        }
        Command::SetMaterial { id, props } => {
            if !(1..=256).contains(id) {
                return Err(ApplyError::BadMaterialId(*id));
            }
            let slot = doc
                .materials
                .get_mut((*id - 1) as usize)
                .ok_or(ApplyError::BadMaterialId(*id))?;
            if slot.props == *props {
                Ok(0)
            } else {
                slot.props = props.clone();
                Ok(1)
            }
        }
        Command::SetNote { index, text } => {
            if *index >= 32 {
                return Err(ApplyError::BadNoteIndex(*index));
            }
            if *index >= doc.notes.len() {
                doc.notes.resize(*index + 1, String::new());
            }
            if doc.notes[*index] == *text {
                Ok(0)
            } else {
                doc.notes[*index] = text.clone();
                Ok(1)
            }
        }
        Command::SetPalette { index, rgba } => {
            doc.palette
                .set(*index, crate::Rgba::new(rgba[0], rgba[1], rgba[2], rgba[3]));
            Ok(1)
        }
        Command::FillBox {
            model,
            min,
            max,
            index,
        } => {
            let m = doc
                .models
                .get_mut(*model)
                .ok_or(ApplyError::NoSuchModel(*model))?;
            let mut changed = 0;
            for z in min[2]..=max[2] {
                for y in min[1]..=max[1] {
                    for x in min[0]..=max[0] {
                        if m.get(x as u32, y as u32, z as u32)? != *index {
                            m.set(x as u32, y as u32, z as u32, *index)?;
                            changed += 1;
                        }
                    }
                }
            }
            Ok(changed)
        }
        Command::ReplaceIndex { model, from, to } => {
            let m = doc
                .models
                .get_mut(*model)
                .ok_or(ApplyError::NoSuchModel(*model))?;
            let coords: Vec<(u8, u8, u8)> = m
                .voxels()
                .filter(|v| v.index == *from)
                .map(|v| (v.x, v.y, v.z))
                .collect();
            let changed = if from == to { 0 } else { coords.len() };
            for (x, y, z) in coords {
                m.set(x as u32, y as u32, z as u32, *to)?;
            }
            Ok(changed)
        }
    }
}

#[cfg(test)]
mod tests;
