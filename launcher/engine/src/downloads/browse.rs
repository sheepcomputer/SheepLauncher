use super::*;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

fn valid_category(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.as_bytes()[0].is_ascii_alphanumeric()
        && s.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'_' | b' ')
        })
}

fn link(raw: &Value) -> String {
    let raw = text(raw);
    if raw.len() <= 8192
        && let Ok(url) = url::Url::parse(raw)
        && url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
    {
        return url.to_string();
    }
    String::new()
}

fn project_id(project: &Value) -> &str {
    project["project_id"]
        .as_str()
        .or_else(|| project["id"].as_str())
        .unwrap_or_default()
}

fn generic_url(kind: &str, project: &str) -> String {
    format!("https://modrinth.com/{kind}/{project}")
}

fn normalized_file(version: &Value) -> Option<&Value> {
    let files = array(&version["files"]);
    files
        .iter()
        .find(|f| f["primary"] == true)
        .or_else(|| files.last())
}

fn published(entry: &Value) -> Option<OffsetDateTime> {
    OffsetDateTime::parse(text(&entry["date_published"]), &Rfc3339).ok()
}

fn newer_version(current: &Value, candidate: &Resource, hash: &str) -> Result<bool, String> {
    let invalid = "Could not compare Modrinth release dates.";
    let current_time = published(current).ok_or(invalid)?;
    let candidate_time = published(&candidate.version).ok_or(invalid)?;
    Ok(candidate_time > current_time
        && candidate.version_id() != text(&current["id"])
        && (candidate.hash_type != "sha512" || candidate.hash != hash))
}

impl Catalog<'_> {
    fn texture_filter(&self, version: &str) -> Result<(), String> {
        if version == self.game {
            return Ok(());
        }
        let support = match self.engine.metadata_version("net.minecraft", version, true) {
            Ok(data) => {
                let has = |name: &str| {
                    array(&data["traits"])
                        .iter()
                        .chain(array(&data["+traits"]))
                        .any(|item| item == name)
                };
                let texture = has("texturepacks");
                let resource = !texture && !has("no-texturepacks");
                (resource, texture)
            }
            Err(_) => crate::content::historical_pack_support(version),
        };
        require_texture(support)
    }

    pub(super) fn search(&self, request: &Search) -> Reply<Projects> {
        let query = &request.query;
        let offset = request.offset;
        if !(0..=1000).contains(&offset) || query.len() > 256 {
            return Err("Invalid Modrinth search query or page.".into());
        }
        let sort = request.sort;
        if !matches!(
            sort,
            "relevance" | "downloads" | "follows" | "newest" | "updated"
        ) {
            return Err("Choose a supported Modrinth search sort.".into());
        }
        let filters = &request.filters;
        let mut facets = Vec::<Vec<String>>::new();
        let game = filters.game_version.trim();
        let mut versions = Vec::new();
        if let Some(selected) = &filters.versions {
            if selected.len() > 256 {
                return Err("Choose a valid list of Minecraft versions.".into());
            }
            for v in selected {
                if !valid_version(v) {
                    return Err("Choose a valid Minecraft version.".into());
                }
                versions.push(v.as_str());
            }
        } else {
            versions.push(if game.is_empty() { &self.game } else { game });
        }
        if !game.is_empty() && !valid_version(game) {
            return Err("Enter a valid Minecraft version or Modrinth category.".into());
        }
        if self.section == "texturepacks" {
            for version in &versions {
                self.texture_filter(version)?;
            }
        }
        if !versions.is_empty() {
            facets.push(
                versions
                    .iter()
                    .map(|v| format!("versions:{}", game_string(v)))
                    .collect(),
            );
        }
        if filters.loaders.len() > 16 || filters.categories.len() > 32 {
            return Err("Too many Modrinth search filters.".into());
        }
        let mut loaders = if filters.any_loader || !filters.loaders.is_empty() {
            Vec::new()
        } else {
            self.loaders.clone()
        };
        loaders.extend(filters.loaders.iter().cloned());
        if loaders
            .iter()
            .any(|l| self.kind != "mod" || !LOADERS.contains(&l.as_str()))
        {
            return Err("Choose a Modrinth loader for mod searches.".into());
        }
        if !loaders.is_empty() {
            facets.push(loaders.iter().map(|s| format!("categories:{s}")).collect());
        }
        for category in &filters.categories {
            if !valid_category(category) {
                return Err("Choose a valid Modrinth category.".into());
            }
            facets.push(vec![format!("categories:{category}")]);
        }
        let category = filters.category.trim().to_ascii_lowercase();
        if !category.is_empty() {
            if !valid_category(&category) {
                return Err("Enter a valid Minecraft version or Modrinth category.".into());
            }
            facets.push(vec![format!("categories:{category}")]);
        }
        let sides: &[&str] = match filters.side {
            "client" => &[
                "client_only",
                "client_only_server_optional",
                "singleplayer_only",
                "client_or_server",
                "client_or_server_prefers_both",
            ],
            "server" => &[
                "server_only",
                "server_only_client_optional",
                "dedicated_server_only",
                "client_or_server",
                "client_or_server_prefers_both",
            ],
            "both" => &["client_and_server", "client_or_server_prefers_both"],
            _ => &[],
        };
        if !sides.is_empty() {
            facets.push(sides.iter().map(|s| format!("environment:{s}")).collect());
        }
        if filters.open_source {
            facets.push(vec!["open_source:true".into()]);
        }
        let disclosures = serde_json::from_str::<Vec<String>>(setting(
            &self.engine.global()?,
            "DisclosureFilter",
        ))
        .unwrap_or_default();
        for item in disclosures.into_iter().filter(|s| valid_category(s)) {
            facets.push(vec![format!("disclosure_types!={item}")]);
        }
        facets.push(vec![format!("project_type:{}", self.kind)]);
        let installed = if self.kind == "mod" && filters.hide_installed {
            self.engine.installed_modrinth_projects(&self.instance)?
        } else {
            BTreeSet::new()
        };
        let response = self.engine.modrinth_json(
            "search",
            &[
                ("query", query.trim()),
                ("index", sort),
                ("offset", &offset.to_string()),
                ("limit", "25"),
                ("facets", &json!(facets).to_string()),
            ],
        )?;
        let items = response["hits"]
            .as_array()
            .ok_or("Modrinth returned an invalid project list.")?;
        Ok(self.search_results(items, &installed, offset))
    }

    fn search_results(
        &self,
        items: &[Value],
        installed: &BTreeSet<String>,
        offset: i32,
    ) -> Projects {
        let projects: Vec<_> = items
            .iter()
            .filter(|p| {
                project_kind(p) == self.kind
                    && valid_id(project_id(p))
                    && p["title"].is_string()
                    && !installed.contains(project_id(p))
            })
            .take(25)
            .map(|p| Project {
                id: project_id(p).to_owned(),
                name: limit(&p["title"], 128),
                description: limit(&p["description"], 512),
                author: limit(&p["author"], 128),
                logo_key: self.engine.register_resource_logo(&link(&p["icon_url"])),
            })
            .collect();
        Projects {
            projects,
            next_offset: (items.len() >= 25 && offset + 25 <= 1000).then_some(offset + 25),
            instance_version: self.game.clone(),
            instance_loaders: self.loaders.iter().cloned().collect(),
            missing_loader: false,
        }
    }

    fn project(&self, project: &str) -> Reply<Value> {
        if !valid_id(project) {
            return Err("Invalid Modrinth project or version request.".into());
        }
        let pack = self
            .engine
            .modrinth_json(&format!("project/{project}"), &[])?;
        if project_kind(&pack) != self.kind
            || !valid_id(project_id(&pack))
            || !pack["title"].is_string()
            || (project_id(&pack) != project && !text(&pack["slug"]).eq_ignore_ascii_case(project))
        {
            return Err("This Modrinth project does not match the instance content type.".into());
        }
        Ok(pack)
    }

    pub(super) fn version_list(
        &self,
        project: &str,
        changelog: bool,
    ) -> Result<Vec<Resource>, String> {
        let pack = self.project(project)?;
        self.versions_for(&pack, changelog)
    }

    fn versions_for(&self, pack: &Value, changelog: bool) -> Result<Vec<Resource>, String> {
        let id = project_id(pack);
        if !valid_id(id) {
            return Err("Invalid Modrinth project or version request.".into());
        }
        let game = json!([game_string(&self.game)]).to_string();
        let loaders = json!(self.loaders).to_string();
        let mut query = vec![
            ("game_versions", game.as_str()),
            (
                "include_changelog",
                if changelog { "true" } else { "false" },
            ),
        ];
        if !self.loaders.is_empty() {
            query.push(("loaders", loaders.as_str()));
        }
        let result = self
            .engine
            .modrinth_json(&format!("project/{id}/version"), &query)?;
        self.parse_versions(pack, &result)
    }

    fn parse_versions(&self, pack: &Value, result: &Value) -> Result<Vec<Resource>, String> {
        let id = project_id(pack);
        let mut versions = Vec::new();
        for entry in result
            .as_array()
            .ok_or("Modrinth returned an invalid version catalog.")?
        {
            if entry["project_id"] != id
                || !valid_id(text(&entry["id"]))
                || !entry["date_published"].is_string()
                || !entry["name"].is_string()
                || !entry["version_number"].is_string()
                || !entry["loaders"].is_array()
                || !matches!(text(&entry["version_type"]), "release" | "beta" | "alpha")
                || !valid_dependencies(entry)
                || !array(&entry["game_versions"])
                    .iter()
                    .any(|v| v == &self.game || v == &game_string(&self.game))
                || (self.kind == "mod"
                    && !array(&entry["loaders"])
                        .iter()
                        .any(|v| self.loaders.iter().any(|l| l == text(v))))
            {
                continue;
            }
            let Some(file) = normalized_file(entry) else {
                continue;
            };
            let Some(url) = url::Url::parse(text(&file["url"])).ok() else {
                continue;
            };
            if url.scheme() != "https"
                || url.host_str() != Some("cdn.modrinth.com")
                || url.port_or_known_default() != Some(443)
                || !url.username().is_empty()
                || url.password().is_some()
                || !valid_file(text(&file["filename"]), self.kind)
            {
                continue;
            }
            let Some((hash_type, hash)) =
                [("sha512", 128), ("sha1", 40)]
                    .into_iter()
                    .find_map(|(key, size)| {
                        let hash = text(&file["hashes"][key]);
                        (hash.len() == size && hash.bytes().all(|c| c.is_ascii_hexdigit()))
                            .then_some((key, hash.to_ascii_lowercase()))
                    })
            else {
                continue;
            };
            versions.push(Resource {
                project: pack.clone(),
                version: entry.clone(),
                file: file.clone(),
                hash,
                hash_type,
            });
        }
        versions.sort_by(|a, b| {
            published(&b.version)
                .cmp(&published(&a.version))
                .then(a.version_id().cmp(b.version_id()))
        });
        Ok(versions)
    }

    pub(super) fn inline_versions(&self, request: &Browse) -> Reply<Vec<Version>> {
        let pack = if self.kind == "datapack" {
            self.project(&request.project_id)?
        } else {
            json!({"id":request.project_id})
        };
        self.browse_versions(&pack, request)
    }

    fn browse_versions(&self, pack: &Value, request: &Browse) -> Reply<Vec<Version>> {
        let versions = self.versions_for(pack, false)?;
        let releases = &request.releases;
        let side = request.side;
        let mut rows = Vec::new();
        for item in &versions {
            if !self.allowed(item)
                || (!releases.is_empty()
                    && !releases
                        .iter()
                        .any(|v| v.eq_ignore_ascii_case(item.release())))
            {
                continue;
            }
            let other = if side == "client" {
                "server_side"
            } else {
                "client_side"
            };
            if matches!(side, "client" | "server")
                && item.project[other] == "required"
                && item.project[format!("{side}_side")] == "unsupported"
            {
                continue;
            }
            rows.push(Version {
                id: item.version_id().to_owned(),
                name: limit(&item.version["name"], 128),
                filename: item.filename().to_owned(),
                release_type: item.release().to_owned(),
                required_dependencies: required(&item.version).len(),
                optional_dependencies: if self.kind == "mod" {
                    array(&item.version["dependencies"])
                        .iter()
                        .filter(|v| v["dependency_type"] == "optional")
                        .count()
                } else {
                    0
                },
            });
            if rows.len() == 80 {
                break;
            }
        }
        Ok(rows)
    }

    pub(super) fn browse(&self, request: &Browse) -> Reply<Versions> {
        let pack = self.project(&request.project_id)?;
        let versions = self.browse_versions(&pack, request)?;
        let body = if text(&pack["body"]).is_empty() {
            &pack["description"]
        } else {
            &pack["body"]
        };
        Ok(Versions {
            versions,
            project: ProjectDetails {
                body: limit(body, 32768),
                archived: pack["status"] == "archived",
                homepage: generic_url(self.kind, project_id(&pack)),
                issues: link(&pack["issues_url"]),
                source: link(&pack["source_url"]),
                wiki: link(&pack["wiki_url"]),
                discord: link(&pack["discord_url"]),
            },
        })
    }

    pub(super) fn identify_version(&self, hash: &str) -> Reply<Value> {
        let item = self
            .engine
            .modrinth_json(&format!("version_file/{hash}"), &[("algorithm", "sha512")])?;
        if !valid_id(text(&item["project_id"])) || !valid_id(text(&item["id"])) {
            return Err("Modrinth did not identify this file.".into());
        }
        if !array(&item["files"])
            .iter()
            .any(|f| text(&f["hashes"]["sha512"]).eq_ignore_ascii_case(hash))
        {
            return Err("The identified version does not contain the selected file.".into());
        }
        Ok(item)
    }

    fn lookup_installed(
        &self,
        file: &FileSelection,
        expected: Option<&str>,
    ) -> Reply<(super::install::Fingerprint, Value)> {
        if !valid_file(enabled_name(&file.id), self.kind)
            || expected.is_some_and(|hash| {
                hash.len() != 128 || !hash.bytes().all(|b| b.is_ascii_hexdigit())
            })
        {
            return Err("Select one supported local content file.".into());
        }
        let current = self.selected_fingerprint(file, expected)?;
        let found = self.identify_version(&current.sha512)?;
        if !valid_dependencies(&found) {
            return Err("Modrinth returned invalid dependency information.".into());
        }
        let project = text(&found["project_id"]);
        if self
            .resource
            .as_ref()
            .filter(|_| self.metadata && (self.updating || expected.is_some()))
            .is_some_and(|file| !file.project.is_empty() && file.project != project)
        {
            return Err(
                "The saved project metadata does not match this file. Check its update metadata."
                    .into(),
            );
        }
        Ok((current, found))
    }

    pub(super) fn identify(
        &self,
        file: &FileSelection,
        expected: Option<&str>,
    ) -> Reply<Identified> {
        let (current, found) = self.lookup_installed(file, expected)?;
        let project = text(&found["project_id"]);
        Ok(Identified {
            source: Source {
                file: file.clone(),
                sha512: current.sha512,
            },
            project_id: project.to_owned(),
            current_version_id: text(&found["id"]).to_owned(),
            current_version: limit(&found["name"], 128),
            homepage: generic_url(self.kind, project),
            dependencies: required(&found),
        })
    }

    pub(super) fn check(&self, file: &FileSelection) -> Reply<Outcome> {
        let (current, found) = self.lookup_installed(file, None)?;
        let project = text(&found["project_id"]);
        let versions = self.version_list(project, true)?;
        let extension = Path::new(enabled_name(&file.id))
            .extension()
            .unwrap_or_default();
        let next = versions
            .iter()
            .find(|v| {
                self.allowed(v)
                    && (v.file["primary"] == true || array(&v.version["files"]).len() == 1)
                    && Path::new(v.filename())
                        .extension()
                        .is_some_and(|ext| ext.eq_ignore_ascii_case(extension))
            })
            .ok_or("No compatible version matches the selected update channels.")?;
        if !newer_version(&found, next, &current.sha512)? {
            return Ok(Outcome::Current);
        }
        Ok(Outcome::Available(Box::new(Update {
            project_id: project.to_owned(),
            version_id: next.version_id().to_owned(),
            name: next.name(),
            current_version: limit(&found["name"], 128),
            new_version: limit(&next.version["name"], 128),
            release_type: next.release().to_owned(),
            changelog: limit(&next.version["changelog"], 4096),
            source: Source {
                file: file.clone(),
                sha512: current.sha512,
            },
        })))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texture_filters_follow_game_boundaries_and_offline_traits() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().canonicalize().unwrap();
        let (engine, _) = Engine::open(home.join("data"), home).unwrap();
        let mut catalog = super::super::tests::catalog(&engine, "resourcepack");
        catalog.section = "texturepacks".into();
        catalog.game = "b1.7.3".into();
        let unsupported = "This Minecraft version does not support texture packs.";
        let modern = "Use Resource Packs for this Minecraft version.";
        for version in ["a1.2.2", "a1.2.3_01", "b1.7.3", "1.5.2", "12w08a", "13w23b"] {
            catalog.texture_filter(version).unwrap();
        }
        for version in ["a1.2.0", "a1.2.1", "rd-132211"] {
            assert_eq!(catalog.texture_filter(version).unwrap_err(), unsupported);
        }
        for version in ["1.6", "13w24a", "1.20.1"] {
            assert_eq!(catalog.texture_filter(version).unwrap_err(), modern);
        }
        let cache = engine.data.join("meta/net.minecraft");
        fs::create_dir_all(&cache).unwrap();
        for (version, flag) in [("1.20.1", "texturepacks"), ("1.5.2", "no-texturepacks")] {
            let entry =
                json!({"formatVersion":1,"uid":"net.minecraft","version":version,"+traits":[flag]});
            fs::write(cache.join(format!("{version}.json")), entry.to_string()).unwrap();
        }
        catalog.texture_filter("1.20.1").unwrap();
        assert_eq!(catalog.texture_filter("1.5.2").unwrap_err(), unsupported);
        let profile =
            json!({"formatVersion":1,"components":[{"uid":"net.minecraft","version":"1.5.2"}]});
        fs::write(catalog.root.join("mmc-pack.json"), profile.to_string()).unwrap();
        let request = Search {
            target: Target {
                instance_id: "Seed".into(),
                section: "texturepacks".into(),
                world: None,
            },
            query: String::new(),
            offset: 0,
            sort: "relevance",
            filters: SearchFilters::default(),
        };
        assert_eq!(
            engine.instances_download_search(request).err().unwrap(),
            unsupported
        );
    }

    #[test]
    fn resource_search_registers_only_approved_artwork_without_exposing_urls() {
        use sha2::{Digest, Sha256};
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().canonicalize().unwrap();
        let (engine, _) = Engine::open(home.join("data"), home).unwrap();
        let catalog = super::super::tests::catalog(&engine, "mod");
        let approved = "https://cdn.modrinth.com/data/fixture/icon.png";
        let urls = [
            approved,
            "https://other.invalid/fixture.png",
            "https://cdn.modrinth.com:8443/icon.png",
            "https://cdn.modrinth.com/icon.png#fragment",
            "http://cdn.modrinth.com/icon.png",
        ];
        let projects = urls.iter().enumerate().map(|(i, url)| json!({
            "project_id":format!("item{i}"),"project_type":"mod","title":"Fixture","icon_url":url
        })).collect::<Vec<_>>();
        let result = catalog.search_results(&projects, &BTreeSet::new(), 0);
        let rows = result.projects;
        assert_eq!(rows.len(), urls.len());
        assert!(rows[1..].iter().all(|row| row.logo_key.is_none()));
        let key = hex::encode(Sha256::digest(approved));
        assert_eq!(rows[0].logo_key.as_ref(), Some(&key));
        let folder = engine.data.join("cache/pack-logos");
        std::fs::create_dir_all(&folder).unwrap();
        let cache = folder.join(&key);
        std::fs::write(&cache, b"synthetic artwork").unwrap();
        let result = engine.packs_logo(key).unwrap();
        assert_eq!(result, Some(cache));
    }

    #[test]
    fn version_catalog_rejects_wrong_loaders_projects_and_unsafe_artifacts() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().canonicalize().unwrap();
        let (engine, _) = Engine::open(home.join("data"), home).unwrap();
        let catalog = super::super::tests::catalog(&engine, "mod");
        let project = json!({"id":"fixture","title":"Synthetic"});
        let entry = json!({
            "id":"one","project_id":"fixture","name":"One","version_number":"1",
            "date_published":"2025-02-15T12:00:00Z","version_type":"release",
            "game_versions":["1.21.1"],"loaders":["fabric"],
            "files":[{"primary":true,"filename":"Fixture.jar",
                "url":"https://cdn.modrinth.com/fixture.jar","hashes":{"sha512":"1".repeat(128)}}]
        });
        let mut wrong_loader = entry.clone();
        wrong_loader["loaders"] = json!(["forge"]);
        let mut wrong_project = entry.clone();
        wrong_project["project_id"] = json!("other");
        let mut wrong_url = entry.clone();
        wrong_url["files"][0]["url"] = json!("https://example.invalid/fixture.jar");
        let mut bad_pin = entry.clone();
        bad_pin["dependencies"] =
            json!([{"dependency_type":"required","project_id":"dep","version_id":42}]);
        let list = json!([wrong_loader, wrong_project, wrong_url, bad_pin, entry]);
        let versions = catalog.parse_versions(&project, &list).unwrap();
        assert_eq!(versions.len(), 1);
        assert_eq!(versions[0].filename(), "Fixture.jar");
        assert!(catalog.parse_versions(&project, &json!({})).is_err());
    }

    #[test]
    fn release_dates_are_ordered_by_instant_and_invalid_dates_fail_closed() {
        let current = json!({"id":"old","date_published":"2025-02-15T12:00:00Z"});
        let mut candidate = Resource {
            project: Value::Null,
            version: json!({"id":"new","date_published":"2025-02-15T12:00:00.125Z"}),
            file: Value::Null,
            hash: "next".into(),
            hash_type: "sha512",
        };
        assert!(newer_version(&current, &candidate, "old").unwrap());
        candidate.version["date_published"] = json!("2025-02-15T13:00:00+01:00");
        assert!(!newer_version(&current, &candidate, "old").unwrap());
        candidate.version["date_published"] = json!("invalid");
        assert!(newer_version(&current, &candidate, "old").is_err());
    }

    #[test]
    fn malformed_required_pins_cannot_turn_into_unpinned_dependencies() {
        for pin in [json!(1), json!("invalid/id"), json!("a".repeat(65))] {
            let version = json!({"dependencies":[{"dependency_type":"required","project_id":"dep","version_id":pin}]});
            assert!(!valid_dependencies(&version));
        }
        assert!(valid_dependencies(&json!({"dependencies":[
            {"dependency_type":"required","project_id":null,"version_id":"pin"},
            {"dependency_type":"required","project_id":"dep","version_id":null}
        ]})));
        assert_eq!(limit(&json!("abc😀"), 4), "abc");
    }
}
