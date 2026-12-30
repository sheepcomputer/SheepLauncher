use crate::{Engine, Reply, read_config};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ManagedPack {
    #[serde(rename = "type")]
    pub platform: String,
    pub name: String,
    pub version: String,
    pub project: Option<String>,
    pub version_id: Option<String>,
    pub homepage: Option<String>,
}

impl ManagedPack {
    pub(super) fn read(root: &Path) -> Reply<Option<Self>> {
        let cfg = read_config(&root.join("instance.cfg"))?;
        let get = |key: &str| cfg.get(key).map(String::as_str).unwrap_or_default();
        if !matches!(get("ManagedPack"), "true" | "1") {
            return Ok(None);
        }
        let kind = get("ManagedPackType");
        let identifier = |key| {
            let id = get(key);
            let valid = match kind {
                "modrinth" => {
                    (1..=128).contains(&id.len())
                        && id
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
                }
                "flame" => {
                    (1..=16).contains(&id.len())
                        && !id.starts_with('0')
                        && id.bytes().all(|b| b.is_ascii_digit())
                }
                _ => false,
            };
            valid.then(|| id.to_owned())
        };
        let project = identifier("ManagedPackID");
        let homepage = project
            .as_ref()
            .filter(|_| kind == "modrinth")
            .map(|id| format!("https://modrinth.com/modpack/{id}"));
        Ok(Some(Self {
            platform: kind.to_owned(),
            name: get("ManagedPackName").to_owned(),
            version: get("ManagedPackVersionName").to_owned(),
            version_id: identifier("ManagedPackVersionID"),
            project,
            homepage,
        }))
    }
}

impl Engine {
    pub async fn managed_pack(&self, instance: String) -> Reply<Option<ManagedPack>> {
        self.background(move |engine| ManagedPack::read(&engine.instance(&instance)?))
            .await
    }
}
