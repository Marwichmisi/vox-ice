//! Undo/redo journal: before-images per command (extracted from
//! command.rs; behaviour unchanged).

use super::{apply_inner, Command};
use crate::Document;

/// One journaled command with everything needed to undo/redo it.
#[derive(Clone, Debug)]
pub(super) struct JournalEntry {
    pub command: Command,
    /// (model, x, y, z, previous index) for every voxel actually changed.
    pub(super) voxel_before: Vec<(usize, u8, u8, u8, u8)>,
    pub(super) palette_before: Option<(u8, [u8; 4])>,
    /// Whole-model before-image for `ReplaceModel` (bounded by the
    /// 256^3 canvas cap enforced at apply time).
    pub(super) model_before: Option<(usize, crate::Model)>,
    /// Raw-chunk before-image for `ReplaceScene`.
    pub(super) scene_before: Option<Vec<crate::RawChunk>>,
    /// Model index appended by `AddModel` (undo removes it).
    pub(super) added_model: Option<usize>,
    pub(super) removed_model: Option<(usize, crate::Model)>,
    pub(super) material_before: Option<(usize, crate::Material)>,
    pub(super) palette_replace_before: Option<crate::Palette>,
    pub(super) notes_before: Option<Vec<String>>,
    pub revision_before: u64,
}

/// Undo/redo stacks. `undo()` pops the last entry and pushes it to redo.
#[derive(Clone, Debug, Default)]
pub struct Journal {
    pub(super) undo_stack: Vec<JournalEntry>,
    pub(super) redo_stack: Vec<JournalEntry>,
}

impl Journal {
    pub fn undo_depth(&self) -> usize {
        self.undo_stack.len()
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    /// Undo the most recent command. Returns false when nothing to undo.
    pub fn undo(&mut self, doc: &mut Document) -> bool {
        let Some(entry) = self.undo_stack.pop() else {
            return false;
        };
        revert(doc, &entry);
        self.redo_stack.push(entry);
        true
    }

    /// Redo the most recently undone command.
    pub fn redo(&mut self, doc: &mut Document) -> bool {
        let Some(entry) = self.redo_stack.pop() else {
            return false;
        };
        if apply_inner(doc, &entry.command).is_ok() {
            self.undo_stack.push(entry);
            true
        } else {
            false
        }
    }
}

fn revert(doc: &mut Document, entry: &JournalEntry) {
    if let Some(old) = &entry.palette_replace_before {
        doc.palette = old.clone();
        doc.revision = entry.revision_before;
        return;
    }
    if let Some((slot, old)) = &entry.material_before {
        if let Some(m) = doc.materials.get_mut(*slot) {
            *m = old.clone();
        }
        doc.revision = entry.revision_before;
        return;
    }
    if let Some(notes) = &entry.notes_before {
        doc.notes = notes.clone();
        doc.revision = entry.revision_before;
        return;
    }
    if let Some(raw) = &entry.scene_before {
        doc.raw_chunks = raw.clone();
        doc.revision = entry.revision_before;
        return;
    }
    if let Some((idx, old)) = &entry.removed_model {
        let at = (*idx).min(doc.models.len());
        doc.models.insert(at, old.clone());
        doc.revision = entry.revision_before;
        return;
    }
    if let Some(idx) = entry.added_model {
        if idx < doc.models.len() {
            doc.models.remove(idx);
        }
        doc.revision = entry.revision_before;
        return;
    }
    if let Some((idx, old)) = &entry.model_before {
        if let Some(slot) = doc.models.get_mut(*idx) {
            *slot = old.clone();
        }
        doc.revision = entry.revision_before;
        return;
    }
    for &(model, x, y, z, prev) in &entry.voxel_before {
        if let Some(m) = doc.models.get_mut(model) {
            let _ = m.set(x as u32, y as u32, z as u32, prev);
        }
    }
    if let Some((index, rgba)) = entry.palette_before {
        doc.palette
            .set(index, crate::Rgba::new(rgba[0], rgba[1], rgba[2], rgba[3]));
    }
    doc.revision = entry.revision_before;
}
