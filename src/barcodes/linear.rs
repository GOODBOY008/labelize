//! Linear bar widths in printer dots. Field anchoring and rasterization
//! must use identical rounded run lengths, including the stop pattern.
use super::symbols::{self, EncodedBars};
use crate::elements::barcode_symbol::{BarcodeKind, BarcodeSymbol};
use anyd::output::{Encoding, LinearPattern};

pub(crate) fn scaled_runs(
    bits: impl IntoIterator<Item = bool>,
    module: u32,
    ratio: Option<f64>,
) -> Vec<(bool, u32)> {
    let mut runs = Vec::new();
    for bit in bits {
        match runs.last_mut() {
            Some((dark, width)) if *dark == bit => *width += 1u32,
            _ => runs.push((bit, 1u32)),
        }
    }
    for (_, width) in &mut runs {
        *width = match ratio {
            Some(ratio) if *width > 1 => (f64::from(module) * ratio).round() as u32,
            _ => width.saturating_mul(module),
        };
    }
    runs
}

pub(crate) fn run_width(runs: &[(bool, u32)]) -> Result<u32, String> {
    runs.iter().try_fold(0u32, |sum, (_, n)| {
        sum.checked_add(*n)
            .ok_or_else(|| "Barcode width overflow".into())
    })
}

pub(crate) fn linear_runs(
    spec: &BarcodeSymbol,
    row: LinearPattern,
) -> Result<Vec<(bool, u32)>, String> {
    use BarcodeKind::*;
    let module = spec.module;
    let ratio = match spec.kind {
        Code11 { .. }
        | Industrial2of5
        | Standard2of5
        | Codabar { .. }
        | Plessey
        | Logmars
        | Msi { .. }
        | Tlc39 { .. } => Some(spec.ratio),
        _ => None,
    };
    let mut runs = scaled_runs(row.modules, module, ratio);
    if matches!(spec.kind, Plessey) {
        // The nine-run stop begins with a full bit cell (wide plus
        // narrow). The encoder marks that transition as a wide bar.
        let Some([(true, transition), ..]) = runs.last_chunk_mut::<9>() else {
            return Err("Invalid Plessey stop pattern".into());
        };
        *transition = transition.saturating_add(module);
    }
    Ok(runs)
}

/// Total width, bar pitch and adjustment to the first gap.
pub(crate) fn postal_dimensions(columns: u32, spec: &BarcodeSymbol) -> (u32, u32, u32) {
    let module = spec.module;
    let standard = spec.ratio == 2.5;
    let bar_pitch = if standard {
        module.saturating_mul(5) / 2
    } else {
        (f64::from(module) * spec.ratio)
            .round()
            .max(f64::from(module)) as u32
    };
    // Three-dot postal symbols have a three-dot first gap, then
    // four-dot gaps. All other pitches use uniform spacing.
    let lead = u32::from(standard && module == 3);
    let width = (columns / 2)
        .saturating_mul(bar_pitch)
        .saturating_add(module)
        .saturating_sub(lead);
    (width, bar_pitch, lead)
}

pub(crate) fn symbol_width(spec: &BarcodeSymbol, data: &[u8]) -> Result<u32, String> {
    let (bars, _) = symbols::encode(&spec.kind, data, spec.caption_checks)?;
    match bars {
        EncodedBars::Single(Encoding::Linear(row)) => run_width(&linear_runs(spec, row)?),
        EncodedBars::Single(Encoding::Matrix(m)) if matches!(spec.kind, BarcodeKind::Postal(_)) => {
            Ok(postal_dimensions(m.width() as u32, spec).0)
        }
        _ => Err("Expected a linear or postal barcode".into()),
    }
}
