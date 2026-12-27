//! Source positions for fields whose output is decided at print time.
//! Internal to a single job. Neither stored-format IR nor rendered elements
//! need to know about byte offsets or diagnostics.
use std::collections::HashMap;
use std::ops::Range;

#[derive(Default)]
pub(super) struct FieldSources {
    // Element slots before ^FN binding and copy expansion. Binding updates
    // an existing slot, so an omitted element has a source even without ink.
    pub pdf417: HashMap<usize, Range<usize>>,
    pub image_loss: Option<Range<usize>>,
}

impl FieldSources {
    pub fn append(&mut self, other: &Self, offset: usize) {
        self.pdf417.extend(
            other
                .pdf417
                .iter()
                .map(|(slot, range)| (offset + slot, range.clone())),
        );
        if self.image_loss.is_none() {
            self.image_loss.clone_from(&other.image_loss);
        }
    }

    pub fn loss(&self, slot: Option<usize>, traced: bool) -> Result<Option<Range<usize>>, String> {
        if traced && let Some(slot) = slot {
            return self
                .pdf417
                .get(&slot)
                .cloned()
                .map(Some)
                .ok_or_else(|| "Missing PDF417 source position".into());
        }
        Ok(self.image_loss.clone())
    }
}

#[derive(Default)]
pub(super) struct JobFields {
    pub current: FieldSources,
    pub formats: HashMap<String, FieldSources>,
    // A save-only ^IS is not a print. Propagate a loss only to jobs that
    // actually load the affected bitmap. Replacing the image clears it.
    pub images: HashMap<String, Range<usize>>,
    pub start: Option<usize>,
}
