use super::{
    CatalogInstall, Engine, MAX_FILE, PackCatalog, PackProject, PackQuery, PackRequest, PackState,
    PackVersion, Reply, array, text, valid_id,
};
use serde_json::Value;
#[cfg(test)]
use serde_json::json;
use std::{collections::HashSet, path::Path};
use url::Url;

struct Pack {
    description: String,
    website: String,
    minecraft: String,
    source: Url,
    solder: bool,
    versions: Vec<String>,
    preferred: String,
}

fn slug_ok(slug: &str) -> bool {
    slug != "vanilla" && valid_id(slug)
}

fn build_ok(build: &str) -> bool {
    crate::safe_name(build) && build.encode_utf16().count() <= 128 && !build.contains('%')
}

fn project<'a>(data: &'a Value, slug: &str) -> Option<&'a str> {
    let name = text(&data["displayName"]);
    (data.get("error").is_none() && data["name"] == slug && !name.is_empty()).then_some(name)
}

fn summary(state: &PackState, slug: &str, name: &str, data: &Value, logo: &str) -> PackProject {
    state.project(
        slug,
        name,
        text(&data["description"]),
        logo,
        "cdn.technicpack.net",
    )
}

fn projects(state: &PackState, data: &Value, offset: usize) -> Reply<PackCatalog> {
    let items = data["modpacks"]
        .as_array()
        .ok_or("Technic returned an invalid catalog.")?;
    let mut seen = HashSet::new();
    let projects = items
        .iter()
        .filter_map(|item| {
            let slug = text(&item["slug"]);
            let name = text(&item["name"]);
            if !slug_ok(slug) || name.is_empty() || !seen.insert(slug) || seen.len() <= offset {
                return None;
            }
            Some(summary(state, slug, name, item, text(&item["iconUrl"])))
        })
        .collect();
    Ok(PackCatalog {
        projects,
        ..Default::default()
    })
}

fn builds(data: &Value) -> Result<(Vec<String>, String), String> {
    const ERROR: &str = "Technic Solder returned invalid pack versions.";
    let preferred = data["recommended"].as_str().ok_or(ERROR)?;
    if !data["latest"].is_string()
        || !data["builds"].is_array()
        || array(&data["builds"]).iter().any(|v| !v.is_string())
    {
        return Err(ERROR.into());
    }
    let mut seen = HashSet::new();
    let versions: Vec<_> = array(&data["builds"])
        .iter()
        .rev()
        .map(text)
        .filter(|v| build_ok(v) && seen.insert(*v))
        .map(str::to_owned)
        .collect();
    let first = versions
        .first()
        .ok_or("This Technic pack has no installable versions.")?;
    let selected = if seen.contains(preferred) {
        preferred.to_owned()
    } else {
        first.clone()
    };
    Ok((versions, selected))
}

fn path(base: &Url, slug: &str, build: Option<&str>) -> Result<Url, String> {
    let mut url = base.clone();
    let mut parts = url
        .path_segments_mut()
        .map_err(|_| "Invalid Technic Solder address.")?;
    parts.pop_if_empty().push("modpack").push(slug);
    if let Some(build) = build {
        parts.push(build);
    }
    drop(parts);
    Ok(url)
}

fn selected_minecraft<'a>(manifest: &'a Value, fallback: &'a str) -> &'a str {
    manifest["minecraft"]
        .as_str()
        .filter(|s| !s.is_empty())
        .unwrap_or(fallback)
}

fn entries(manifest: &Value) -> Result<Vec<(&str, &str)>, String> {
    const ERROR: &str = "Could not understand pack manifest.";
    let mods = manifest["mods"].as_array().ok_or(ERROR)?;
    if !manifest["minecraft"].is_string() || mods.is_empty() || mods.len() > 4096 {
        return Err(ERROR.into());
    }
    let mut entries = Vec::with_capacity(mods.len());
    for item in mods {
        let name = item["name"].as_str().ok_or(ERROR)?;
        let hash = item["md5"].as_str().ok_or(ERROR)?;
        let url = item["url"].as_str().ok_or(ERROR)?;
        if !hash.is_empty() && (hash.len() != 32 || !hash.bytes().all(|c| c.is_ascii_hexdigit())) {
            return Err("Technic Solder returned an invalid checksum.".into());
        }
        PackRequest::TechnicArchive
            .url(url)
            .map_err(|_| format!("Technic Solder returned an invalid download URL for {name}."))?;
        entries.push((url, hash));
    }
    Ok(entries)
}

impl Engine {
    fn technic_url(&self, endpoint: &str, query: &str) -> Reply<Url> {
        let mut url = Url::parse(&format!("https://api.technicpack.net/{endpoint}"))
            .map_err(|e| e.to_string())?;
        let mut parameters = url.query_pairs_mut();
        parameters.append_pair("build", "multimc");
        if !query.is_empty() {
            parameters.append_pair("q", query);
        }
        if matches!(endpoint, "search" | "trending")
            && let Some(id) = self
                .global()?
                .get("TechnicClientID")
                .filter(|s| !s.is_empty())
        {
            parameters.append_pair("cid", id);
        }
        drop(parameters);
        Ok(url)
    }

    fn technic_request(&self, endpoint: &str, query: &str) -> Reply<Value> {
        self.pack_json(self.technic_url(endpoint, query)?.as_str())
    }

    fn technic_pack(&self, slug: &str) -> Result<Pack, String> {
        let data = self
            .technic_request(&format!("modpack/{slug}"), "")
            .map_err(|e| format!("Could not load the Technic pack. {e}"))?;
        if project(&data, slug).is_none() {
            return Err("Unknown Technic pack.".into());
        }
        let solder = text(&data["url"]).is_empty();
        let raw = if solder {
            text(&data["solder"])
        } else {
            text(&data["url"])
        };
        let request = if solder {
            PackRequest::TechnicManifest
        } else {
            PackRequest::TechnicArchive
        };
        let source = request
            .url(raw)
            .map_err(|_| "Technic returned an invalid download for this pack.")?;
        let (versions, preferred) = if solder {
            let url = path(&source, slug, None)?;
            let data = self
                .read_pack_json(url.as_str(), PackRequest::TechnicManifest)
                .map_err(|e| format!("Could not load Technic Solder versions. {e}"))?;
            builds(&data)?
        } else {
            let current = text(&data["version"]);
            if !build_ok(current) {
                return Err("This Technic pack has no installable versions.".into());
            }
            (vec![current.to_owned()], current.to_owned())
        };
        Ok(Pack {
            description: text(&data["description"]).to_owned(),
            website: text(&data["platformUrl"]).to_owned(),
            minecraft: text(&data["minecraft"]).to_owned(),
            source,
            solder,
            versions,
            preferred,
        })
    }

    pub(super) fn technic_catalog(&self, request: &PackQuery) -> Reply<PackCatalog> {
        let (query, offset) = match request {
            PackQuery::Project(id) => {
                if !slug_ok(id) {
                    return Err("Invalid Technic catalog request.".into());
                }
                let pack = self.technic_pack(id)?;
                let versions = pack
                    .versions
                    .into_iter()
                    .map(|id| PackVersion {
                        recommended: id == pack.preferred,
                        name: id.clone(),
                        id,
                    })
                    .collect();
                return Ok(PackCatalog {
                    versions,
                    description: pack.description,
                    links: [("project".into(), pack.website)].into(),
                    ..Default::default()
                });
            }
            PackQuery::Search { query, offset, .. } => (query.trim(), *offset),
        };
        if let Some(slug) = query.strip_prefix('#') {
            if !slug_ok(slug) {
                return Err("Invalid Technic pack ID.".into());
            }
            if offset > 0 {
                return Ok(PackCatalog::default());
            }
            let data = self
                .technic_request(&format!("modpack/{slug}"), "")
                .map_err(|e| format!("Could not load the Technic pack. {e}"))?;
            let projects = project(&data, slug)
                .map(|name| summary(&self.packs, slug, name, &data, text(&data["icon"]["url"])))
                .into_iter()
                .collect();
            return Ok(PackCatalog {
                projects,
                ..Default::default()
            });
        }
        let endpoint = if query.is_empty() {
            "trending"
        } else {
            "search"
        };
        let data = self
            .technic_request(endpoint, query)
            .map_err(|e| format!("Could not load the Technic catalog. {e}"))?;
        projects(&self.packs, &data, offset)
    }

    pub(super) fn install_technic(
        &self,
        install: &CatalogInstall,
        root: &Path,
    ) -> Reply<Option<String>> {
        let slug = install.project_id;
        let build = install.version_id;
        if !slug_ok(slug) || !build_ok(build) {
            return Err("Invalid Technic catalog request.".into());
        }
        let pack = self.technic_pack(slug)?;
        if !pack.versions.iter().any(|v| v == build) {
            return Err("Unknown Technic pack version.".into());
        }
        let download = |url: &str, hash: &str, limit| {
            self.download_pack_file(PackRequest::TechnicArchive, url, hash, limit, None, &|| {
                self.stopping()
            })
        };
        if !pack.solder {
            let zip = download(pack.source.as_str(), "", MAX_FILE)?;
            return self.stage_technic_archives(
                Some(&pack.minecraft),
                root,
                &[zip.path().to_owned()],
            );
        }
        let url = path(&pack.source, slug, Some(build))?;
        let manifest = self.read_pack_json(url.as_str(), PackRequest::TechnicManifest)?;
        let minecraft = selected_minecraft(&manifest, &pack.minecraft);
        let mut files = Vec::new();
        let mut total = 0u64;
        for (url, hash) in entries(&manifest)? {
            let file = download(url, hash, MAX_FILE - total)?;
            total += file.as_file().metadata().map_err(|e| e.to_string())?.len();
            files.push(file);
        }
        let paths: Vec<_> = files.iter().map(|f| f.path().to_owned()).collect();
        self.stage_technic_archives(Some(minecraft), root, &paths)
    }
}

#[cfg(test)]
mod tests;
