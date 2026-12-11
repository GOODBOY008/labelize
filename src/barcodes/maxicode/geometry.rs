use super::{module_is_dark, BITNR};
#[cfg(feature = "vector")]
use crate::elements::maxicode::MaxicodeAppearance;
use image::RgbaImage;
use tiny_skia::{Color, FillRule, Paint, Path, PathBuilder, Pixmap, Transform};

/// Fixed-size MaxiCode without its quiet zone. Grid and finder measurements
/// use the same symbol units as OkapiBarcode (0.34 mm per unit in our
/// reference captures). The finder is centred on the reserved grid cell.
pub(crate) struct SymbolGeometry {
    pub width: u32,
    pub height: u32,
    unit: f32,
}

impl SymbolGeometry {
    pub(crate) fn at_density(dpmm: i32) -> Result<Self, String> {
        let scale = dpmm as f64 / 8.0;
        let width = (200.0 * scale).floor();
        let height = (193.0 * scale).floor();
        if dpmm <= 0 || width * height > 16.0 * 1024.0 * 1024.0 {
            return Err("MaxiCode dimensions exceed the supported raster size".into());
        }
        Ok(Self {
            width: width as u32,
            height: height as u32,
            unit: dpmm as f32 * 0.34,
        })
    }

    #[cfg(feature = "vector")]
    pub(crate) fn paths(
        &self,
        words: &[u8; 144],
        appearance: MaxicodeAppearance,
    ) -> Vec<(Path, FillRule)> {
        match appearance {
            MaxicodeAppearance::Circular => super::circular::paths(self, words),
            MaxicodeAppearance::Hexagonal => self.hexagonal_paths(words).into(),
        }
    }

    fn hexagonal_paths(&self, words: &[u8; 144]) -> [(Path, FillRule); 2] {
        let mut modules = PathBuilder::new();
        for (row, entries) in BITNR.iter().enumerate() {
            for (column, &bit) in entries.iter().enumerate() {
                if module_is_dark(words, bit) {
                    self.hexagon(&mut modules, row, column);
                }
            }
        }

        let mut finder = PathBuilder::new();
        for radius in [1.43, 3.31, 5.22, 7.10, 8.97, 10.85] {
            finder.push_circle(35.76 * self.unit, 35.60 * self.unit, radius * self.unit);
        }
        [
            (
                modules.finish().expect("fixed orientation marks"),
                FillRule::Winding,
            ),
            (
                finder.finish().expect("six finder contours"),
                FillRule::EvenOdd,
            ),
        ]
    }

    fn hexagon(&self, path: &mut PathBuilder, row: usize, column: usize) {
        let cx = (column as f32 + 0.5 + (row % 2) as f32 * 0.5) * 2.46;
        let cy = row as f32 * 2.135 + 1.43;
        // Snap the six vertices in source printer dots before PDF or preview
        // scaling. Rounding the centre first displaces alternating modules.
        let x = |offset: f32| ((cx + offset) * self.unit).floor();
        let y = |offset: f32| ((cy + offset) * self.unit).floor();
        let half_width = 0.86 * 1.25;
        path.move_to(x(0.0), y(-1.25));
        path.line_to(x(half_width), y(-0.625));
        path.line_to(x(half_width), y(0.625));
        path.line_to(x(0.0), y(1.25));
        path.line_to(x(-half_width), y(0.625));
        path.line_to(x(-half_width), y(-0.625));
        path.close();
    }

    pub(super) fn rasterize(&self, words: &[u8; 144]) -> Result<RgbaImage, String> {
        let mut pixmap =
            Pixmap::new(self.width, self.height).ok_or("Invalid MaxiCode dimensions")?;
        let mut paint = Paint::default();
        paint.set_color(Color::BLACK);
        for (path, rule) in self.hexagonal_paths(words) {
            pixmap.fill_path(&path, &paint, rule, Transform::identity(), None);
        }
        // All samples are black with a coverage alpha, so premultiplication
        // does not change any RGB component.
        Ok(RgbaImage::from_raw(self.width, self.height, pixmap.take()).expect("RGBA pixmap"))
    }
}
