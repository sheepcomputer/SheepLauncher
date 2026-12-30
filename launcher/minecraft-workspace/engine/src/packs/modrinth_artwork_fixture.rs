use super::*;
use std::io::Cursor;
use zip::{ZipWriter, write::SimpleFileOptions};

const URL: &str = "https://cdn.modrinth.com/data/WoolIcon/versions/WoolArt1/fixture.mrpack";
const ERROR: &str = "Invalid Modrinth artwork fixture.";

pub(super) fn active(engine: &Engine) -> Reply<bool> {
    if std::env::var("SHEEP_MODRINTH_ARTWORK_FIXTURE").as_deref() != Ok("1") {
        return Ok(false);
    }
    let root = engine.home.join("SheepQA");
    if engine.data != root.join("sheep")
        || root.is_symlink()
        || engine.data.is_symlink()
        || !root
            .join(".guest-only")
            .symlink_metadata()
            .is_ok_and(|meta| meta.is_file())
    {
        return Err(ERROR.into());
    }
    Ok(true)
}

pub(super) fn response(path: &str) -> Reply<Value> {
    let project = json!({
        "id":"WoolIcon", "title":"Wool Artwork", "project_type":"modpack",
        "description":"Synthetic bundled artwork"
    });
    match path {
        "tag/category" => Ok(json!([])),
        "search" => Ok(json!({"hits":[project]})),
        "project/WoolIcon" => Ok(project),
        "project/WoolIcon/version" => {
            let hash = hex::encode(sha2::Sha512::digest(download(URL)?));
            Ok(json!([{
                "project_id":"WoolIcon", "id":"WoolArt1", "name":"Artwork",
                "version_number":"1", "date_published":"2026-01-01T00:00:00Z",
                "version_type":"release", "game_versions":["1.21.1"], "loaders":[],
                "files":[{"primary":true, "filename":"fixture.mrpack", "url":URL,
                    "hashes":{"sha512":hash}}]
            }]))
        }
        _ => Err(ERROR.into()),
    }
}

pub(super) fn download(url: &str) -> Reply<Vec<u8>> {
    if url != URL {
        return Err(ERROR.into());
    }
    let image = |color| {
        let pixels = image::RgbaImage::from_pixel(8, 8, image::Rgba(color));
        crate::icons::encode(&pixels.into(), image::ImageFormat::Png)
    };
    let root = image([255, 0, 0, 255])?;
    let fallback = image([0, 0, 255, 255])?;
    let index = br#"{"formatVersion":1,"game":"minecraft","name":"Wool Artwork","versionId":"1","files":[],"dependencies":{"minecraft":"1.21.1"}}"#;
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().last_modified_time(zip::DateTime::default());
    for (name, bytes) in [
        ("modrinth.index.json", index.as_slice()),
        ("icon.png", root.as_slice()),
        ("overrides/expected.png", root.as_slice()),
        ("overrides/icon.png", fallback.as_slice()),
    ] {
        zip.start_file(name, options).map_err(|_| ERROR)?;
        zip.write_all(bytes).map_err(|_| ERROR)?;
    }
    Ok(zip.finish().map_err(|_| ERROR)?.into_inner())
}
