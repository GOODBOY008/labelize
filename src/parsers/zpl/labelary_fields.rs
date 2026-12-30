//! Labelary's numbered-field semantics, as measured by sending the same
//! command stream to the PNG and JSON endpoints. This is an opt-in preview.
//! Resolve after ^XF has spliced in its fields, but before ^PQ makes copies.

use super::{stored_formats::ImplicitFields, variable_fields, ZplFieldMode};
use crate::elements::field_info::FieldSequence;
use crate::elements::label_element::LabelElement;
use crate::elements::stored_format::RecalledFormat;
use crate::job::ScanError;
use crate::parsers::graphics::MAX_JOB_BYTES;
use std::collections::HashMap;

pub(super) fn bind(
    format: &mut RecalledFormat,
    implicit: &mut ImplicitFields,
) -> Result<(), ScanError> {
    let mut pending: HashMap<i32, Vec<usize>> = HashMap::new();
    let mut refs = variable_fields::References::default();
    let has_embeds = format.elements.iter().any(|el| {
        matches!(el, LabelElement::RecalledField(f) if f.stored.field.reference_delimiter.is_some())
    });
    let mut embed_budget = MAX_JOB_BYTES;
    let mut binding_budget = MAX_JOB_BYTES;
    for slot in 0..format.elements.len() {
        let (previous, rest) = format.elements.split_at_mut(slot);
        let LabelElement::RecalledField(source) = &mut rest[0] else {
            continue;
        };
        let number = source.stored.number;
        let delimiter = source.stored.field.reference_delimiter.take();
        if source.data_bytes.is_none() && source.data.is_empty() {
            if number >= 0 {
                pending.entry(number).or_default().push(slot);
            }
            continue;
        }
        // A later supply must never rewrite an earlier ^FE expression.
        if let Some(delimiter) = delimiter {
            refs.expand(source, delimiter, &mut embed_budget, ZplFieldMode::Labelary)
                .map_err(ScanError::Limit)?;
        }
        if number < 0 {
            continue;
        }

        // Embeds see the first value, with ^SN at its initial width but
        // before the receiving field applies any clock indicators.
        let field = &source.stored.field;
        // ^FN0 can supply a default slot, but #0# expands to empty.
        if has_embeds && number > 0 && !refs.text.contains_key(&number) {
            let initial = |data: &[u8]| match &field.sequence {
                Some(rule @ FieldSequence::Numeric { .. }) => {
                    variable_fields::serialize(data, rule, 0, ZplFieldMode::Labelary)
                }
                _ => data.to_vec(),
            };
            refs.text.insert(number, initial(source.data.as_bytes()));
            refs.bytes.insert(
                number,
                initial(
                    source
                        .data_bytes
                        .as_deref()
                        .unwrap_or(source.data.as_bytes()),
                ),
            );
        }
        let Some(targets) = pending.remove(&number) else {
            // With no preceding placeholder this is an ordinary drawable
            // field, including its origin, if any, and its own ^FC or ^SN.
            continue;
        };
        let size = source.data.len() + source.data_bytes.as_ref().map_or(0, Vec::len);
        binding_budget = binding_budget
            .checked_sub(size.saturating_mul(targets.len()))
            .ok_or(ScanError::Limit(
                "ZPL numbered fields exceed expansion limit",
            ))?;
        for index in targets {
            let LabelElement::RecalledField(target) = &mut previous[index] else {
                unreachable!()
            };
            target.data.clone_from(&source.data);
            target.data_bytes.clone_from(&source.data_bytes);
            let dest = &mut target.stored.field;
            dest.variable |= field.variable;
            if matches!(field.sequence, Some(FieldSequence::Numeric { .. })) {
                dest.sequence.clone_from(&field.sequence);
            }
            if !implicit.contains(&slot) && implicit.remove(&index) {
                dest.current_charset = field.current_charset;
                dest.character_map.clone_from(&field.character_map);
            }
        }
        // Suppress only this supplier. Keep indices stable for symbol
        // provenance, unbound fields and PDF417 diagnostics.
        source.data.clear();
        source.data_bytes = None;
    }
    Ok(())
}
