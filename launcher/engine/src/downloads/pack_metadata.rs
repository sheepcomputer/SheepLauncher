use super::*;
use crate::content::resources::metadata::indexes;
use crate::platform_fs::{MetadataExt, Snapshot};
use url::Url;

const ABORTED: &str = "Aborted";
const BATCH_SIZE: usize = 100;

fn file_for_hash<'a>(version: &'a Value, hash: &str) -> Option<&'a Value> {
    if !valid_id(text(&version["project_id"]))
        || !valid_id(text(&version["id"]))
        || !valid_dependencies(version)
        || !version["version_number"].is_string()
        || !version["loaders"].is_array()
        || !version["game_versions"].is_array()
        || !matches!(text(&version["version_type"]), "release" | "beta" | "alpha")
    {
        return None;
    }
    array(&version["files"]).iter().find(|file| {
        text(&file["hashes"]["sha512"]).eq_ignore_ascii_case(hash)
            && valid_file(text(&file["filename"]), "mod")
            && Url::parse(text(&file["url"])).is_ok_and(|url| {
                url.scheme() == "https"
                    && url.host_str() == Some("cdn.modrinth.com")
                    && url.port_or_known_default() == Some(443)
                    && url.username().is_empty()
                    && url.password().is_none()
            })
    })
}

fn check_cancel(cancel: &dyn Fn() -> bool) -> Result<(), String> {
    if cancel() {
        Err(ABORTED.into())
    } else {
        Ok(())
    }
}

pub(super) fn save_pack_metadata(
    mods: &Path,
    verified: &BTreeMap<String, String>,
    versions: impl Fn(&BTreeSet<&str>) -> Reply<Value>,
    projects: impl Fn(&BTreeSet<&str>) -> Reply<Value>,
    cancel: &dyn Fn() -> bool,
) -> Result<(), String> {
    check_cancel(cancel)?;
    if verified.is_empty() {
        return Ok(());
    }
    let mut indexed = indexes(mods, "mods", false)
        .unwrap_or_default()
        .into_iter()
        .map(|entry| enabled_name(&entry.filename).to_owned())
        .collect::<BTreeSet<_>>();
    let entries = verified.iter().collect::<Vec<_>>();
    for batch in entries.chunks(BATCH_SIZE) {
        check_cancel(cancel)?;
        let hashes = batch.iter().map(|(_, hash)| hash.as_str()).collect();
        let lookup = versions(&hashes);
        check_cancel(cancel)?;
        let Ok(lookup) = lookup else {
            continue;
        };
        let matches = batch
            .iter()
            .filter_map(|(filename, hash)| {
                let version = lookup.get(hash.as_str())?;
                let file = file_for_hash(version, hash)?;
                Some((filename, hash, version, file))
            })
            .collect::<Vec<_>>();
        let ids = matches
            .iter()
            .map(|(_, _, version, _)| text(&version["project_id"]))
            .collect::<BTreeSet<_>>();
        if ids.is_empty() {
            continue;
        }
        let response = projects(&ids);
        check_cancel(cancel)?;
        let response = response?;
        let projects = array(&response)
            .iter()
            .filter_map(|project| {
                let id = text(&project["id"]);
                let slug = text(&project["slug"]);
                (ids.contains(id)
                    && valid_id(slug)
                    && project_kind(project) == "mod"
                    && !text(&project["title"]).trim().is_empty())
                .then_some((id, project))
            })
            .collect::<BTreeMap<_, _>>();
        for (filename, hash, version, file) in matches {
            check_cancel(cancel)?;
            let Some(project) = projects.get(text(&version["project_id"])) else {
                continue;
            };
            let name = enabled_name(filename);
            if indexed.contains(name) {
                continue;
            }
            let slug = text(&project["slug"]);
            let Ok(path) = files::child(mods, &format!(".index/{slug}.pw.toml")) else {
                continue;
            };
            let item = Resource {
                project: (*project).clone(),
                version: version.clone(),
                file: file.clone(),
                hash: (*hash).clone(),
                hash_type: "sha512",
            };
            if fs::create_dir_all(path.parent().unwrap()).is_ok()
                && install::write_index(&path, &item, name, true, None).is_ok()
            {
                indexed.insert(name.to_owned());
            }
        }
    }
    check_cancel(cancel)
}

impl Engine {
    pub(crate) fn modrinth_pack_metadata<'a>(
        &self,
        game: &Path,
        downloads: impl Iterator<Item = (&'a str, &'a str)>,
        cancel: &dyn Fn() -> bool,
    ) -> Result<(), String> {
        let cancelled = || cancel() || self.stopping();
        check_cancel(&cancelled)?;
        let mut verified = BTreeMap::<&str, BTreeMap<String, String>>::new();
        for (path, hash) in downloads {
            let Some((directory, name)) = path.split_once('/') else {
                continue;
            };
            if directory.eq_ignore_ascii_case("mods")
                && valid_file(enabled_name(name), "mod")
                && hash.len() == 128
                && hash.bytes().all(|b| b.is_ascii_hexdigit())
                && files::child(game, path)?
                    .linked_snapshot()
                    .is_ok_and(|meta| meta.is_file() && meta.nlink() == 1)
            {
                verified
                    .entry(directory)
                    .or_default()
                    .insert(name.to_owned(), hash.to_ascii_lowercase());
            }
        }
        if verified.is_empty() || flag(&self.global()?, "ModMetadataDisabled") {
            return Ok(());
        }
        for (directory, verified) in verified {
            let mods = files::child(game, directory)?;
            save_pack_metadata(
                &mods,
                &verified,
                |hashes| self.lookup_versions(hashes, &cancelled),
                |ids| {
                    let mut url = Url::parse("https://api.modrinth.com/v2/projects").unwrap();
                    url.query_pairs_mut()
                        .append_pair("ids", &json!(ids).to_string());
                    let agent = self.http()?;
                    files::interruptible(&agent, &cancelled, |stop| {
                        let response = agent
                            .get(url.as_str())
                            .call()
                            .map_err(|_| "Could not look up Modrinth pack projects.")?;
                        Ok(serde_json::from_slice(&plan::lookup_bytes(response, stop)?)
                            .unwrap_or(Value::Null))
                    })
                },
                &cancelled,
            )?;
        }
        Ok(())
    }
}
