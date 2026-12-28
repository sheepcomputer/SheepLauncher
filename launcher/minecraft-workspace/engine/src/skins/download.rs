use super::{Directory, LocalSkin, SkinDownload, SkinModel, install, skin_name, valid_skin};
use crate::{Engine, Reply};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use percent_encoding::percent_decode_str;
use serde_json::Value;
use std::time::Duration;
use url::Url;

const NOT_FOUND: &str = "Could not find this Minecraft player.";
const PLAYER_SKIN: &str = "Could not load this player’s Minecraft skin.";
const TEXTURE: &str = "https://textures.minecraft.net/texture/";

pub(crate) fn texture_url(value: &str) -> Option<String> {
    let hash = value
        .strip_prefix(TEXTURE)
        .or_else(|| value.strip_prefix("http://textures.minecraft.net/texture/"))?;
    (hash.len() <= 64 && !hash.is_empty() && hash.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| format!("{TEXTURE}{hash}"))
}

pub(crate) fn download(agent: &ureq::Agent, url: &str, timeout: Duration) -> Option<Vec<u8>> {
    let mut response = agent
        .get(url)
        .config()
        .timeout_global(Some(timeout))
        .build()
        .call()
        .ok()?;
    if response.status().as_u16() != 200 {
        return None;
    }
    response
        .body_mut()
        .with_config()
        .limit(super::MAX_TEXTURE as u64)
        .read_to_vec()
        .ok()
}

fn player_texture(profile: &Value, id: &str) -> Option<(String, SkinModel)> {
    if !profile["id"].as_str()?.eq_ignore_ascii_case(id) || !profile["name"].is_string() {
        return None;
    }
    let textures = profile["properties"]
        .as_array()?
        .iter()
        .find(|entry| entry["name"] == "textures")?;
    let payload: Value =
        serde_json::from_slice(&STANDARD.decode(textures["value"].as_str()?).ok()?).ok()?;
    let data = payload["textures"].as_object()?;
    if let Some(skin) = data.get("SKIN") {
        let url = texture_url(skin["url"].as_str()?)?;
        let model = SkinModel::from_variant(skin["metadata"]["model"].as_str());
        return Some((url, model));
    }
    let uuid = uuid::Uuid::try_parse(id).ok()?.as_u128();
    let hash = uuid ^ (uuid >> 32) ^ (uuid >> 64) ^ (uuid >> 96);
    let (texture, model) = if hash & 1 == 0 {
        (
            "1a4af718455d4aab528e7a61f86fa25e6a369d1768dcb13f7df319a713eb810b",
            SkinModel::Classic,
        )
    } else {
        (
            "83cee5ca6afcdb171285aa00e8049c297b2dbeba0efb8ff970a5677a1b644032",
            SkinModel::Slim,
        )
    };
    Some((format!("{TEXTURE}{texture}"), model))
}

fn player(agent: &ureq::Agent, name: &str) -> Result<(String, SkinModel), String> {
    if name.is_empty()
        || name.len() > 16
        || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    {
        return Err(
            "Enter a Minecraft player name of up to 16 letters, digits or underscores.".into(),
        );
    }
    let lookup = format!("https://api.minecraftservices.com/minecraft/profile/lookup/name/{name}");
    let timeout = Duration::from_secs(15);
    let data = download(agent, &lookup, timeout).ok_or(NOT_FOUND)?;
    let found: Value = serde_json::from_slice(&data).map_err(|_| NOT_FOUND)?;
    let id = found["id"]
        .as_str()
        .filter(|id| id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or(NOT_FOUND)?;
    let profile_url = format!("https://sessionserver.mojang.com/session/minecraft/profile/{id}");
    let data = download(agent, &profile_url, timeout).ok_or(PLAYER_SKIN)?;
    let profile: Value = serde_json::from_slice(&data).map_err(|_| PLAYER_SKIN)?;
    player_texture(&profile, id).ok_or_else(|| PLAYER_SKIN.into())
}

fn direct(value: &str) -> Result<(String, String), String> {
    let error = "Enter a direct HTTPS link to a PNG skin.";
    if value.encode_utf16().count() > 4096
        || value.contains('\\')
        || value.chars().any(|c| c.is_control() || c.is_whitespace())
        || value.as_bytes().iter().enumerate().any(|(index, b)| {
            *b == b'%'
                && !value
                    .as_bytes()
                    .get(index + 1..index + 3)
                    .is_some_and(|s| s.iter().all(u8::is_ascii_hexdigit))
        })
    {
        return Err(error.into());
    }
    let url = Url::parse(value).map_err(|_| error)?;
    if url.scheme() != "https"
        || url.host().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
        || value
            .split('/')
            .nth(2)
            .is_some_and(|host| host.contains('@'))
    {
        return Err(error.into());
    }
    let segment = url
        .path_segments()
        .and_then(|mut segments| segments.next_back())
        .unwrap_or_default();
    let name = percent_decode_str(segment).decode_utf8_lossy();
    let stem = skin_name(&name).unwrap_or(&name);
    let name = if skin_name(&format!("{stem}.png")) == Some(stem) {
        stem
    } else {
        "Downloaded skin"
    };
    Ok((url.as_str().to_owned(), name.to_owned()))
}

impl Engine {
    pub fn skins_download(&self, request: SkinDownload) -> Reply<LocalSkin> {
        let path = self.skin_path()?;
        let agent = self.http()?;
        let (url, name, model) = match request {
            SkinDownload::Player(source) => {
                let name = source.trim();
                let (url, model) = player(&agent, name)?;
                (url, name.to_owned(), Some(model))
            }
            SkinDownload::Url(source) => {
                let (url, name) = direct(source.trim())?;
                (url, name, None)
            }
        };
        let png = download(&agent, &url, Duration::from_secs(15))
            .filter(|bytes| !bytes.is_empty())
            .ok_or("Could not download the skin. Use a direct HTTPS image link.")?;
        if !valid_skin(&png) {
            return Err("Skin images must be 64 × 64 or 64 × 32 PNG files.".into());
        }
        let _guard = self.accounts.skins.lock().unwrap();
        let _staging = self.begin_staging()?;
        if self.skin_path()? != path {
            return Err("The skins folder changed. Try again.".into());
        }
        install(&Directory::open(&path, true)?, &name, png, model)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn direct_skin_links_require_safe_https_urls() {
        for input in [
            "file:///skin.png",
            "http://example.invalid/skin.png",
            "https://user@example.invalid/skin.png",
            "https://example.invalid/skin.png#fragment",
            "https://example.invalid/skin%xx.png",
            "https://example.invalid/skin name.png",
        ] {
            assert!(direct(input).is_err());
        }
        let url = "https://example.invalid/skin%20name.PNG?version=1";
        assert_eq!(direct(url).unwrap(), (url.to_owned(), "skin name".into()));
        assert_eq!(
            direct("https://example.invalid/a%2Fb.png").unwrap().1,
            "Downloaded skin"
        );
    }

    #[test]
    fn player_texture_preserves_model_and_default_selection() {
        let id = "00000000000000000000000000000001";
        let profile = |textures: Value| {
            json!({
                "id": id,
                "name": "Fixture",
                "properties": [{
                    "name": "textures",
                    "value": STANDARD.encode(json!({"textures": textures}).to_string())
                }]
            })
        };
        let skin = profile(json!({"SKIN": {
            "url": "http://textures.minecraft.net/texture/abcd",
            "metadata": {"model": "slim"}
        }}));
        assert_eq!(
            player_texture(&skin, id),
            Some((format!("{TEXTURE}abcd"), SkinModel::Slim))
        );
        assert!(player_texture(&skin, "00000000000000000000000000000000").is_none());
        let invalid = profile(json!({"SKIN": {"url": "https://example.invalid/texture/abcd"}}));
        assert!(player_texture(&invalid, id).is_none());
        assert_eq!(
            player_texture(&profile(json!({})), id).unwrap().1,
            SkinModel::Slim
        );
    }
}
