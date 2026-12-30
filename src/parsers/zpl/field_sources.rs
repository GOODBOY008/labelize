//! Source positions for fields whose output is decided at print time.
//! Internal to a single job. Neither stored-format IR nor rendered elements
//! need to know about byte offsets or diagnostics.
use crate::job::{BarcodeOmission, MAX_DETAILS};
use std::collections::HashMap;
use std::ops::Range;

#[derive(Default)]
pub(super) struct FieldSources {
    // Element slots before ^FN binding and copy expansion. Binding updates
    // an existing slot, so an omitted element has a source even without ink.
    pub pdf417: HashMap<usize, Range<usize>>,
    // Ordered, zero-based slots of direct and recalled barcode fields.
    pub symbols: Vec<(usize, Range<usize>)>,
    pub image_loss: Vec<BarcodeOmission>,
}

impl FieldSources {
    pub fn append(&mut self, other: &Self, offset: usize) {
        self.symbols.extend(
            other
                .symbols
                .iter()
                .map(|(slot, range)| (offset + slot, range.clone())),
        );
        self.pdf417.extend(
            other
                .pdf417
                .iter()
                .map(|(slot, range)| (offset + slot, range.clone())),
        );
        self.load_image(&other.image_loss);
    }

    pub fn load_image(&mut self, omissions: &[BarcodeOmission]) {
        let room = (MAX_DETAILS + 1).saturating_sub(self.image_loss.len());
        self.image_loss.extend(omissions.iter().take(room).cloned());
    }

    pub fn loss(
        &self,
        slots: Vec<(usize, &'static str)>,
        traced: bool,
    ) -> Result<Vec<BarcodeOmission>, String> {
        if !traced {
            return Ok(Vec::new());
        }
        let mut losses = Vec::with_capacity(slots.len());
        for (slot, reason) in slots {
            let bytes = self
                .pdf417
                .get(&slot)
                .cloned()
                .ok_or("Missing PDF417 source position")?;
            losses.push(BarcodeOmission {
                bytes,
                reason,
                symbology: "pdf417",
            });
        }
        let room = (MAX_DETAILS + 1).saturating_sub(losses.len());
        losses.extend(self.image_loss.iter().take(room).cloned());
        Ok(losses)
    }
}

#[derive(Default)]
pub(super) struct JobFields {
    pub current: FieldSources,
    // Only the static portion of the previous image survives map retention.
    pub retained: Vec<BarcodeOmission>,
    pub formats: HashMap<String, FieldSources>,
    // A save-only ^IS is not a print. Propagate a loss only to jobs that
    // actually load the affected bitmap. Replacing the image clears it.
    pub images: HashMap<String, Vec<BarcodeOmission>>,
    pub start: Option<usize>,
}
