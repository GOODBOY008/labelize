//! Text options shared by convert and template render. Only local CLI
//! arguments can name font files, including the server's startup manifest.
use clap::Args;
use labelize::{FontRegistry, TextOptions};
use serde::Deserialize;
use std::{
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
};

#[derive(Args)]
pub(super) struct TextArgs {
    /// Text handling for this job
    #[arg(long, default_value = "printer", value_parser = ["printer", "unicode"])]
    text_mode: String,
    /// Locale for Unicode font selection, e.g. ja (default: automatic)
    #[arg(long)]
    locale: Option<String>,
    /// Fail if a Unicode text glyph cannot be rendered
    #[arg(long)]
    strict_glyphs: bool,
    #[command(flatten)]
    fonts: FontArgs,
}

impl TextArgs {
    pub(super) fn options(self) -> Result<TextOptions, String> {
        let mut options =
            TextOptions::from_params(&self.text_mode, self.locale.as_deref(), self.strict_glyphs)
                .map_err(|e| e.to_string())?;
        if let Some(registry) = self.fonts.load()? {
            if !options.is_unicode() && !registry.has_family_defaults() {
                return Err(
                    "--font-config requires a default font family or --text-mode unicode".into(),
                );
            }
            options = options.with_font_registry(registry);
        }
        Ok(options)
    }
}

#[derive(Args)]
pub(super) struct FontArgs {
    /// Local font families and Unicode fallbacks (paths relative to the JSON manifest)
    #[arg(long)]
    font_config: Option<PathBuf>,
}

impl FontArgs {
    pub(super) fn load(self) -> Result<Option<FontRegistry>, String> {
        self.font_config
            .as_deref()
            .map(|path| load_manifest(path).map_err(|e| format!("{}: {e}", path.display())))
            .transpose()
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    fonts: Vec<FontEntry>,
    helvetica_neue_condensed_bold: Option<PathBuf>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FontEntry {
    id: String,
    path: PathBuf,
    family: Option<String>,
    #[serde(default)]
    locales: Vec<String>,
}

fn load_manifest(path: &Path) -> Result<FontRegistry, String> {
    let directory = path.parent().unwrap_or(Path::new("."));
    let manifest: Manifest = serde_json::from_slice(&fs::read(path).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let mut builder = FontRegistry::builder().with_embedded_fonts();
    if let Some(file) = manifest.helvetica_neue_condensed_bold {
        let path = directory.join(file);
        let bytes = read_font(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        builder = builder
            .with_helvetica_neue_condensed_bold(bytes)
            .map_err(|e| format!("{}: {e}", path.display()))?;
    }
    for entry in manifest.fonts {
        let path = directory.join(&entry.path);
        let bytes = read_font(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let locales: Vec<_> = entry.locales.iter().map(String::as_str).collect();
        builder = match entry.family {
            Some(family) => builder.register_family_bytes(
                family
                    .parse()
                    .map_err(|e: labelize::LabelizeError| e.to_string())?,
                &entry.id,
                bytes,
                &locales,
            ),
            None => builder.register_bytes(&entry.id, bytes, &locales),
        }
        .map_err(|e| format!("{}: {e}", path.display()))?;
    }
    builder.build().map_err(|e| e.to_string())
}

fn read_font(path: &Path) -> io::Result<Vec<u8>> {
    const MAX_SIZE: u64 = 16 * 1024 * 1024;
    let metadata = fs::metadata(path)?;
    if !metadata.is_file() {
        return Err(io::Error::other("expected a regular font file"));
    }
    if metadata.len() > MAX_SIZE {
        return Err(io::Error::other("font exceeds 16 MiB"));
    }
    // Bound the actual read as well, in case the file grew since metadata().
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    fs::File::open(path)?
        .take(MAX_SIZE + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_SIZE {
        return Err(io::Error::other("font exceeds 16 MiB"));
    }
    Ok(bytes)
}
