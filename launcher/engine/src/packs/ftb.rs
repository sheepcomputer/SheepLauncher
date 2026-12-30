use super::{
    CatalogInstall, Engine, PackCatalog, PackProject, PackQuery, PackState, PackVersion, Reply,
    array, page, plain_description, text,
};
use serde_json::Value;
use serde_json::json;
use std::{
    collections::{BTreeMap, HashSet},
    path::Path,
    time::{Duration, Instant},
};

mod install;

const API: &str = "https://api.feed-the-beast.com/v1/modpacks/public/modpack";
const PAGE_SIZE: usize = 20;
const INVALID: &str = "Invalid FTB project or version ID.";

#[derive(Default)]
pub(super) struct Catalog {
    created: Option<Instant>,
    ids: Vec<u32>,
    projects: BTreeMap<u32, Value>,
    unavailable: HashSet<u32>,
}

fn id(text: &str) -> Result<u32, String> {
    text.parse::<u32>()
        .ok()
        .filter(|id| *id > 0 && *id <= i32::MAX as u32 && id.to_string() == text)
        .ok_or_else(|| INVALID.to_owned())
}

fn index(data: &Value) -> Result<Vec<u32>, String> {
    let list = data["packs"]
        .as_array()
        .ok_or("FTB returned an invalid catalog.")?;
    let mut ids = Vec::new();
    let mut seen = HashSet::new();
    for value in list {
        let id = value
            .as_u64()
            .filter(|id| *id > 0 && *id <= i32::MAX as u64)
            .ok_or("The FTB catalog contains an invalid project ID.")? as u32;
        if seen.insert(id) {
            ids.push(id);
        }
    }
    Ok(ids)
}

fn project(data: Value, expected: u32) -> Reply<Value> {
    if data["id"] != expected {
        return Err("FTB returned an unexpected project ID.".into());
    }
    if text(&data["name"]).is_empty()
        || !data["versions"].is_array()
        || !data["description"].is_string()
    {
        return Err("FTB returned an invalid project.".into());
    }
    Ok(data)
}

fn versions(pack: &Value) -> Vec<PackVersion> {
    let mut seen = HashSet::new();
    let mut rows = Vec::new();
    for release in array(&pack["versions"]).iter().rev() {
        let Some(id) = release["id"]
            .as_u64()
            .filter(|id| *id > 0 && *id <= i32::MAX as u64)
        else {
            continue;
        };
        let name = text(&release["name"]);
        if name.is_empty() || !seen.insert(id) {
            continue;
        }
        rows.push(PackVersion {
            id: id.to_string(),
            name: name.into(),
            recommended: rows.is_empty(),
        });
    }
    rows
}

fn summary(state: &PackState, data: &Value) -> PackProject {
    let logo = array(&data["art"])
        .iter()
        .find(|entry| entry["type"] == "square" && !text(&entry["url"]).is_empty())
        .map(|entry| text(&entry["url"]))
        .unwrap_or_default();
    let synopsis = text(&data["synopsis"]);
    state.project(
        &data["id"].to_string(),
        text(&data["name"]),
        if synopsis.is_empty() {
            text(&data["description"])
        } else {
            synopsis
        },
        logo,
        "cdn.feed-the-beast.com",
    )
}

fn name_key(input: &str) -> Vec<(String, usize, String)> {
    let mut parts = Vec::new();
    let mut rest = input;
    while !rest.is_empty() {
        let end = rest
            .find(|c: char| c.is_ascii_digit())
            .unwrap_or(rest.len());
        let (text, next) = rest.split_at(end);
        let end = next
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(next.len());
        let (number, next) = next.split_at(end);
        let number = number.trim_start_matches('0');
        parts.push((text.to_owned(), number.len(), number.to_owned()));
        rest = next;
    }
    parts
}

impl Catalog {
    fn current(&self) -> bool {
        self.created
            .is_some_and(|t| t.elapsed() < Duration::from_secs(600))
    }

    fn matching<'a>(&'a self, query: &str) -> Vec<&'a Value> {
        self.ids
            .iter()
            .filter_map(|id| self.projects.get(id))
            .filter(|pack| {
                !array(&pack["versions"]).is_empty()
                    && text(&pack["name"]).to_lowercase().contains(query)
            })
            .collect()
    }

    fn page(&self, state: &PackState, query: &str, sort: &str, offset: usize) -> PackCatalog {
        let mut search = self.matching(query);
        match sort {
            "name" => search.sort_by_cached_key(|item| name_key(text(&item["name"]))),
            "plays" | "installs" => search
                .sort_by_key(|item| std::cmp::Reverse(item[sort].as_u64().unwrap_or_default())),
            _ => {}
        }
        page(search, offset, PAGE_SIZE, |item| summary(state, item))
    }
}

impl Engine {
    fn ftb_project(&self, id: u32) -> Reply<Value> {
        project(self.pack_json(&format!("{API}/{id}"))?, id)
    }

    fn ftb_cached(&self, id: u32) -> Reply<Value> {
        let cache = self.packs.ftb.lock().unwrap();
        if cache.current()
            && let Some(pack) = cache.projects.get(&id)
        {
            return Ok(pack.clone());
        }
        drop(cache);
        self.ftb_project(id)
    }

    pub(super) fn ftb_catalog(&self, request: &PackQuery) -> Reply<PackCatalog> {
        let (query, sort, offset) = match request {
            PackQuery::Project(project) => {
                let data = self.ftb_cached(id(project)?)?;
                return Ok(PackCatalog {
                    versions: versions(&data),
                    description: plain_description(text(&data["description"])),
                    ..Default::default()
                });
            }
            PackQuery::Search {
                query,
                sort,
                offset,
            } => (query.trim().to_lowercase(), sort.as_str(), *offset),
        };
        if !matches!(sort, "catalog" | "plays" | "installs" | "name") {
            return Err("Choose a supported FTB sort.".into());
        }
        let mut cache = self.packs.ftb.lock().unwrap();
        if !cache.current() {
            *cache = Catalog {
                created: Some(Instant::now()),
                ids: index(&self.pack_json(&format!("{API}/all"))?)?,
                ..Default::default()
            };
        }
        let mut failure = None;
        loop {
            let pending: Vec<_> = cache
                .ids
                .iter()
                .filter(|id| !cache.projects.contains_key(id) && !cache.unavailable.contains(id))
                .take(8)
                .copied()
                .collect();
            if pending.is_empty()
                || (sort == "catalog" && cache.matching(&query).len() > offset + PAGE_SIZE)
            {
                break;
            }
            for group in pending.chunks(4) {
                let responses = std::thread::scope(|scope| {
                    group
                        .iter()
                        .map(|&id| scope.spawn(move || (id, self.ftb_project(id))))
                        .collect::<Vec<_>>()
                        .into_iter()
                        .map(|task| task.join().map_err(|_| "Could not load the FTB catalog."))
                        .collect::<Result<Vec<_>, _>>()
                })?;
                for (id, response) in responses {
                    match response {
                        Ok(pack) => {
                            cache.projects.insert(id, pack);
                        }
                        Err(error) if error.contains("HTTP 404") => {
                            cache.unavailable.insert(id);
                        }
                        Err(error) if error.starts_with("FTB returned") => {
                            cache.unavailable.insert(id);
                            failure = Some(error);
                        }
                        Err(error) => return Err(error),
                    }
                }
            }
        }
        if cache.projects.is_empty()
            && let Some(error) = failure
        {
            return Err(error);
        }
        Ok(cache.page(&self.packs, &query, sort, offset))
    }

    pub(super) fn install_ftb(
        &self,
        install: &CatalogInstall,
        root: &Path,
    ) -> Reply<Option<String>> {
        let project = id(install.project_id)?;
        let release = id(install.version_id)?;
        let pack = self.ftb_cached(project)?;
        if !versions(&pack).iter().any(|v| v.id == install.version_id) {
            return Err("The selected FTB version is unavailable.".into());
        }
        let manifest = self.pack_json(&format!("{API}/{project}/{release}"))?;
        if manifest["id"] != release || manifest["parent"] != project {
            return Err("The FTB manifest does not match the selected pack version.".into());
        }
        self.install_ftb_manifest(&pack, &manifest, root)
    }
}

#[cfg(test)]
mod tests;
