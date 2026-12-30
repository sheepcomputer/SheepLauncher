pub(super) use sheep_engine::direct_archive_url as direct_url;
use std::path::{Path, PathBuf};
use url::Url;

#[derive(Clone)]
pub(super) enum ImportLocation {
    Local(PathBuf),
    Remote(String),
}

pub(super) struct ImportSource {
    pub suggestion: String,
    pub location: ImportLocation,
}

fn archive_name(path: &Path) -> String {
    path.file_stem()
        .and_then(|stem| stem.to_str())
        .map(str::trim)
        .filter(|stem| {
            !stem.is_empty() && !stem.contains(['/', '\\']) && !stem.chars().any(char::is_control)
        })
        .unwrap_or("Imported Instance")
        .to_owned()
}

pub(super) fn import_source(input: &str) -> Result<ImportSource, String> {
    let input = input.trim();
    if input.is_empty() {
        return Err("Choose an archive or enter a direct HTTPS link.".into());
    }
    let invalid_file = "Choose an existing .zip or .mrpack file.";
    let path = if Path::new(input).is_absolute() {
        Path::new(input).to_owned()
    } else if let Ok(url) = Url::parse(input)
        && url.scheme() == "file"
    {
        url.to_file_path().map_err(|_| invalid_file)?
    } else {
        let url = direct_url(input)?;
        let segment = url
            .path_segments()
            .and_then(|mut parts| parts.next_back())
            .unwrap_or_default();
        let filename = percent_encoding::percent_decode_str(segment).decode_utf8_lossy();
        return Ok(ImportSource {
            suggestion: archive_name(Path::new(filename.as_ref())),
            location: ImportLocation::Remote(url.to_string()),
        });
    };
    if !path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("zip") || ext.eq_ignore_ascii_case("mrpack"))
        || !path.symlink_metadata().is_ok_and(|meta| meta.is_file())
    {
        return Err(invalid_file.into());
    }
    path.to_str().ok_or(invalid_file)?;
    Ok(ImportSource {
        suggestion: archive_name(&path),
        location: ImportLocation::Local(path),
    })
}
