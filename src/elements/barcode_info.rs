#[derive(Clone, Debug)]
pub struct BarcodeDimensions {
    pub module_width: i32,
    pub height: i32,
    pub width_ratio: f64,
}

impl Default for BarcodeDimensions {
    fn default() -> Self {
        BarcodeDimensions {
            module_width: 2,
            height: 10,
            width_ratio: 3.0,
        }
    }
}

/// Geometry below the data-bar baseline for EAN-8, EAN-13 and UPC-A.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RetailGuards {
    /// Extension in printer dots, independent of the module width.
    pub height: u8,
    /// Extend the number system and check digit alongside the UPC-A guards.
    pub extend_upca_digits: bool,
}

impl RetailGuards {
    /// The default twelve-dot guard layout uses compact cells at small
    /// pitches. Extended guards share the full-size UPC-E digit layout.
    pub(crate) fn compact_caption(self, module: i32) -> bool {
        module <= 2 && self == Self::default()
    }
}

impl Default for RetailGuards {
    fn default() -> Self {
        Self {
            height: 12,
            extend_upca_digits: false,
        }
    }
}
