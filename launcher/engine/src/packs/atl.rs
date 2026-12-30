#[cfg(feature = "qa-fixtures")]
mod fixture;
mod install;
mod optional;
#[cfg(test)]
mod tests;

use super::*;
use crate::{metadata::Profile, order::natural_cmp};

pub(super) use optional::{apply_share, change_selection, valid_share_code};

const CDN: &str = "https://download.nodecdn.net/containers/atl/";
const CATALOG: &str = "https://download.nodecdn.net/containers/atl/launcher/json/packsnew.json";
const BAD_CATALOG: &str = "ATLauncher returned an invalid catalog.";
const UNKNOWN: &str = "Unknown ATLauncher pack.";

struct Pack<'a> {
    id: String,
    name: &'a str,
    safe: String,
    description: &'a str,
    position: i64,
    versions: Vec<(&'a str, &'a str)>,
}

fn version_valid(s: &str) -> bool {
    (1..=128).contains(&s.encode_utf16().count())
        && !s.trim().is_empty()
        && !matches!(s, "." | "..")
        && !s.contains(['/', '\\', '%', '?', '#', ':'])
        && !s.chars().any(char::is_control)
}

impl<'a> Pack<'a> {
    fn read(entry: &'a Value) -> Option<Self> {
        let id = entry["id"].as_i64().filter(|id| *id > 0)?;
        if entry["system"] == true || entry["type"].as_str()? == "private" {
            return None;
        }
        let name = entry["name"].as_str()?;
        let safe = name
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .collect::<String>();
        if safe.is_empty() {
            return None;
        }
        let mut versions = Vec::new();
        for row in entry["versions"].as_array()? {
            let version = row["version"].as_str()?;
            let minecraft = row["minecraft"].as_str()?;
            if version_valid(version) {
                versions.push((version, minecraft));
            }
        }
        if versions.is_empty() {
            return None;
        }
        Some(Self {
            id: id.to_string(),
            name,
            safe,
            description: text(&entry["description"]),
            position: entry["position"].as_i64()?,
            versions,
        })
    }

    fn row(&self, state: &PackState, artwork: bool) -> PackProject {
        let logo = if artwork {
            format!(
                "{CDN}launcher/images/{}.png",
                self.safe.to_ascii_lowercase()
            )
        } else {
            String::new()
        };
        state.project(
            &self.id,
            self.name,
            self.description,
            &logo,
            "download.nodecdn.net",
        )
    }

    fn details(&self) -> PackCatalog {
        let versions = self
            .versions
            .iter()
            .enumerate()
            .map(|(n, (version, minecraft))| {
                let name = if minecraft.is_empty() {
                    version.to_string()
                } else {
                    format!("{version} · {minecraft}")
                };
                PackVersion {
                    id: version.to_string(),
                    name,
                    recommended: n == 0,
                }
            })
            .collect::<Vec<_>>();
        PackCatalog {
            versions,
            description: self.description.into(),
            ..Default::default()
        }
    }
}

fn valid_project(id: &str) -> bool {
    id.parse::<i32>()
        .is_ok_and(|n| n > 0 && n.to_string() == id)
}

fn validate(install: &CatalogInstall) -> Result<(), String> {
    if !valid_project(install.project_id) || !version_valid(install.version_id) {
        return Err("Invalid ATLauncher catalog request.".into());
    }
    Ok(())
}

fn catalog(
    state: &PackState,
    data: &Value,
    request: &PackQuery,
    artwork: bool,
) -> Reply<PackCatalog> {
    let rows = data.as_array().ok_or(BAD_CATALOG)?;
    let mut packs = rows.iter().filter_map(Pack::read).collect::<Vec<_>>();
    let (query, sort, offset) = match request {
        PackQuery::Project(id) => {
            return packs
                .iter()
                .find(|pack| pack.id == *id)
                .map(Pack::details)
                .ok_or_else(|| UNKNOWN.into());
        }
        PackQuery::Search {
            query,
            sort,
            offset,
        } => (query.trim().to_lowercase(), sort.as_str(), *offset),
    };
    packs.retain(|pack| {
        query.strip_prefix('#').map_or_else(
            || pack.name.to_lowercase().contains(&query),
            |search| pack.id == search,
        )
    });
    match sort {
        "game-version" => {
            packs.sort_by(|a, b| Profile::compare_versions(b.versions[0].1, a.versions[0].1))
        }
        "name" => packs.sort_by(|a, b| natural_cmp(a.name, b.name)),
        _ => packs.sort_by_key(|pack| pack.position),
    }
    Ok(page(packs, offset, 30, |pack| pack.row(state, artwork)))
}

impl Engine {
    fn atl_json(&self, project_id: &str, url: &str) -> Reply<Value> {
        #[cfg(feature = "qa-fixtures")]
        if let Some(fixture) = fixture::for_request(self, project_id)? {
            return fixture.json(url);
        }
        let _ = project_id;
        self.pack_json(url)
    }

    pub(super) fn atl_catalog(&self, request: &PackQuery) -> Reply<PackCatalog> {
        match request {
            PackQuery::Project(id) if !valid_project(id) => {
                return Err("Invalid ATLauncher catalog request.".into());
            }
            PackQuery::Search { sort, .. }
                if !matches!(sort.as_str(), "popularity" | "name" | "game-version") =>
            {
                return Err("Choose a supported ATLauncher sort.".into());
            }
            _ => {}
        }
        #[cfg(feature = "qa-fixtures")]
        if let Some(rows) = fixture::sort_catalog(self, request)? {
            return catalog(&self.packs, &rows, request, false);
        }
        #[cfg(feature = "qa-fixtures")]
        if let Some(fixture) = fixture::for_catalog(self, request)? {
            return catalog(&self.packs, &fixture.json(CATALOG)?, request, false);
        }
        let data = self
            .pack_json(CATALOG)
            .map_err(|e| format!("Could not load the ATLauncher catalog. {e}"))?;
        catalog(&self.packs, &data, request, true)
    }

    pub(super) fn install_atl(
        &self,
        install: &CatalogInstall,
        root: &Path,
    ) -> Reply<Option<String>> {
        validate(install)?;
        let data = self
            .atl_json(install.project_id, CATALOG)
            .map_err(|e| format!("Could not load the ATLauncher catalog. {e}"))?;
        let pack = data
            .as_array()
            .ok_or(BAD_CATALOG)?
            .iter()
            .filter_map(Pack::read)
            .find(|pack| pack.id == install.project_id)
            .ok_or(UNKNOWN)?;
        let version = install.version_id;
        if !pack.versions.iter().any(|(known, _)| *known == version) {
            return Err("Unknown ATLauncher pack version.".into());
        }
        let mut base = Url::parse(CDN).unwrap();
        base.path_segments_mut().unwrap().pop_if_empty().extend([
            "packs",
            pack.safe.as_str(),
            "versions",
            version,
            "",
        ]);
        let manifest = self.atl_json(
            install.project_id,
            base.join("Configs.json").unwrap().as_str(),
        )?;
        self.install_atl_manifest(install, root, &pack, &base, &manifest)
    }
}
