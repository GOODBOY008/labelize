pub const STORED_FORMAT_DEFAULT_PATH: &str = "R:UNKNOWN.ZPL";
pub const STORED_GRAPHICS_DEFAULT_PATH: &str = "R:UNKNOWN.GRF";

/// A download defaults to RAM. An unqualified recall searches these
/// devices in order, while a named device never falls back to another one.
pub(super) const FORMAT_SEARCH: [&str; 4] = ["R", "E", "B", "A"];

pub(super) fn format_key(path: &str, default_device: &str) -> Result<String, String> {
    let (device, name) = path
        .trim()
        .split_once(':')
        .unwrap_or((default_device, path.trim()));
    let name = if name.is_empty() || name.starts_with('.') {
        "UNKNOWN"
    } else {
        name
    };
    let key = format!("{device}:{name}");
    validate_device(&key)?;
    Ok(ensure_extension(&key, "ZPL"))
}

const VALID_DEVICES: &[&str] = &["R", "E", "B", "A", "Z"];

pub fn validate_device(path: &str) -> Result<(), String> {
    if let Some(idx) = path.find(':') {
        let device = &path[..idx];
        if VALID_DEVICES.contains(&device) {
            return Ok(());
        }
        return Err(format!(
            "invalid device name {}, must be one of {:?}",
            device, VALID_DEVICES
        ));
    }
    Err("path does not contain device name".to_string())
}

pub fn ensure_extension(path: &str, ext: &str) -> String {
    if let Some(idx) = path.find('.') {
        format!("{}.{}", &path[..idx], ext)
    } else {
        format!("{}.{}", path, ext)
    }
}
