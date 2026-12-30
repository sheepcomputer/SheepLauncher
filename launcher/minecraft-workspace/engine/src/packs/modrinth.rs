use super::*;
use crate::{downloads::game_string, library::LOADERS};

pub enum ModrinthProjectType {
    Mod,
    Modpack,
}

pub struct PackOptions {
    pub categories: Vec<PackOption>,
    pub loaders: Vec<PackOption>,
    pub disclosure_types: Vec<PackOption>,
    pub exclude_disclosure_types: BTreeSet<String>,
}

pub struct PackOption {
    pub id: String,
    pub name: String,
    pub more: bool,
}

const DISCLOSURES: [&str; 15] = [
    "ai_content",
    "ai_content_code",
    "ai_content_assets",
    "ai_content_text",
    "ai_content_functionality",
    "advertisements",
    "epilepsy_triggers",
    "system_interactions",
    "telemetry",
    "telemetry_opt_in",
    "telemetry_opt_out",
    "telemetry_always_active",
    "derivative_work",
    "paid_features",
    "archived",
];
const FILTER: &str = "Enter a valid Minecraft version, mod loader and Modrinth category.";
const BAD_VERSION: &str = "That Modrinth modpack version is unavailable.";
const BAD_PROJECT: &str = "Choose a valid Modrinth project and version.";

struct Filter {
    versions: Vec<String>,
    loaders: Vec<String>,
    releases: Vec<String>,
    categories: Vec<String>,
    excluded: Vec<String>,
    open_source: bool,
}

impl Filter {
    fn new(options: &PackFilters, default: Vec<String>) -> Result<Self, String> {
        let selections = |items: &BTreeSet<String>| -> Result<Vec<String>, String> {
            if items.len() > 256 || items.iter().any(String::is_empty) {
                return Err(FILTER.into());
            }
            Ok(items.iter().cloned().collect())
        };
        let mut versions = selections(&options.versions)?;
        let loaders = selections(&options.loaders)?
            .into_iter()
            .map(|s| s.to_ascii_lowercase())
            .collect::<Vec<_>>();
        let categories = selections(&options.category_ids)?
            .into_iter()
            .map(|s| s.to_ascii_lowercase())
            .collect::<Vec<_>>();
        let releases = selections(&options.releases)?;
        let excluded = match &options.exclude_disclosure_types {
            Some(items) => {
                if items.iter().any(|id| !DISCLOSURES.contains(&id.as_str())) {
                    return Err("Choose valid Modrinth exclusions.".into());
                }
                items.iter().cloned().collect()
            }
            None => default,
        };
        if versions.iter().any(|s| s.len() > 64 || !valid_version(s))
            || loaders
                .iter()
                .any(|s| !LOADERS.iter().any(|(id, _, _)| *id == s))
            || categories.iter().any(|s| {
                s.len() > 64
                    || !s.as_bytes()[0].is_ascii_alphanumeric()
                    || !s
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"_- ".contains(&b))
            })
            || releases
                .iter()
                .any(|s| !matches!(s.as_str(), "release" | "beta" | "alpha" | "unknown"))
        {
            return Err(FILTER.into());
        }
        for version in &mut versions {
            *version = game_string(version);
        }
        Ok(Self {
            versions,
            loaders,
            releases,
            categories,
            excluded,
            open_source: options.open_source,
        })
    }

    fn facets(&self) -> String {
        let mut result = Vec::<Vec<String>>::new();
        for (key, values) in [("categories", &self.loaders), ("versions", &self.versions)] {
            if !values.is_empty() {
                result.push(values.iter().map(|s| format!("{key}:{s}")).collect());
            }
        }
        for category in &self.categories {
            result.push(vec![format!("categories:{category}")]);
        }
        for exclusion in &self.excluded {
            result.push(vec![format!("disclosure_types!={exclusion}")]);
        }
        if self.open_source {
            result.push(vec!["open_source:true".into()]);
        }
        result.push(vec!["project_type:modpack".into()]);
        json!(result).to_string()
    }

    fn allows(&self, version: &Release) -> bool {
        let mut loaders = array(&version.data["loaders"])
            .iter()
            .filter_map(Value::as_str)
            .filter(|s| *s == "datapack" || LOADERS.iter().any(|(id, _, _)| id == s))
            .peekable();
        (self.versions.is_empty()
            || array(&version.data["game_versions"])
                .iter()
                .any(|v| self.versions.contains(&game_string(text(v)))))
            && (self.loaders.is_empty()
                || loaders.peek().is_none()
                || loaders.any(|loader| self.loaders.iter().any(|s| s == loader)))
            && (self.releases.is_empty()
                || self
                    .releases
                    .iter()
                    .any(|s| version.data["version_type"] == s.as_str()))
    }
}

pub(super) struct Release {
    pub data: Value,
    pub hash: String,
    pub url: String,
}

impl Release {
    fn from_api(data: &Value, id: &str) -> Option<Self> {
        if data["project_id"] != id
            || !valid_id(text(&data["id"]))
            || ["name", "version_number", "date_published", "version_type"]
                .iter()
                .any(|key| !data[*key].is_string())
            || array(&data["game_versions"]).is_empty()
            || !data["loaders"].is_array()
        {
            return None;
        }
        let files = array(&data["files"]);
        let mut file = None;
        for candidate in files {
            candidate["filename"].as_str()?;
            file = Some(candidate);
            if candidate["primary"].as_bool()? {
                break;
            }
        }
        let file = file?;
        if !text(&file["filename"])
            .to_ascii_lowercase()
            .ends_with(".mrpack")
        {
            return None;
        }
        let url = https(text(&file["url"])).ok()?;
        if url.host_str() != Some("cdn.modrinth.com") {
            return None;
        }
        let hash = [("sha512", 128), ("sha1", 40)]
            .into_iter()
            .find_map(|(key, len)| {
                file["hashes"][key]
                    .as_str()
                    .filter(|s| s.len() == len && s.bytes().all(|b| b.is_ascii_hexdigit()))
            })?;
        Some(Self {
            data: data.clone(),
            url: url.to_string(),
            hash: hash.to_owned(),
        })
    }
    pub(super) fn label(&self) -> String {
        let title = text(&self.data["name"]);
        let number = text(&self.data["version_number"]);
        let versions = array(&self.data["game_versions"]);
        let display = |v: &Value| {
            let raw = text(v);
            let display = raw.replace('-', " ");
            if raw.contains("-pre") {
                display.replace(" pre", " Pre-Release ")
            } else {
                display
            }
        };
        let game = if versions
            .iter()
            .any(|v| title.contains(text(v)) || title.contains(&display(v)))
        {
            String::new()
        } else {
            versions
                .first()
                .map(|v| format!(" for {}", display(v)))
                .unwrap_or_default()
        };
        let suffix = match text(&self.data["version_type"]) {
            key @ ("release" | "alpha" | "beta") => format!(" [{key}]"),
            _ => String::new(),
        };
        let number = if title.contains(number) { "" } else { number };
        format!("{title}{game} — {number}{suffix}")
    }
}

fn summary(state: &PackState, project: &Value) -> Option<PackProject> {
    let id = project["project_id"]
        .as_str()
        .unwrap_or_else(|| text(&project["id"]));
    if !valid_id(id) || project["project_type"] != "modpack" {
        return None;
    }
    Some(state.project(
        id,
        text(&project["title"]),
        text(&project["description"]),
        text(&project["icon_url"]),
        "cdn.modrinth.com",
    ))
}

fn details(project: &Value) -> PackCatalog {
    let mut links = BTreeMap::from([(
        "project".into(),
        format!("https://modrinth.com/modpack/{}", text(&project["id"])),
    )]);
    for key in ["wiki", "source", "issues", "discord"] {
        let raw = text(&project[format!("{key}_url")]);
        if https(raw).is_ok() {
            links.insert(key.into(), raw.into());
        }
    }
    let mut pieces = vec![];
    if project["status"] == "archived" {
        pieces.push("This project has been archived.");
    }
    pieces.push(text(&project["description"]));
    let body = plain_description(&text(&project["body"]).replace("<br>", ""));
    pieces.push(&body);
    let description = pieces.join("\n\n");
    PackCatalog {
        description: description.trim().into(),
        links,
        ..Default::default()
    }
}

fn capitalize(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        None => String::new(),
        Some(c) => c.to_uppercase().to_string() + chars.as_str(),
    }
}

impl Engine {
    fn saved_exclusions(&self) -> Result<Vec<String>, String> {
        Ok(self
            .global()?
            .get("DisclosureFilter")
            .and_then(|raw| serde_json::from_str::<Vec<String>>(raw).ok())
            .unwrap_or_default()
            .into_iter()
            .filter(|s| DISCLOSURES.contains(&s.as_str()))
            .collect())
    }

    pub fn packs_set_disclosure_filter(&self, values: Vec<String>) -> Reply<()> {
        if values.len() > DISCLOSURES.len()
            || values.iter().any(|id| !DISCLOSURES.contains(&id.as_str()))
        {
            return Err("Choose valid Modrinth exclusions.".into());
        }
        let _guard = self.library_mutation()?;
        let mut cfg = self.global()?;
        cfg.insert(
            "DisclosureFilter".into(),
            serde_json::to_string(&values).map_err(|error| error.to_string())?,
        );
        write_config(&self.data.join("sheeplauncher.cfg"), &cfg)
    }

    pub fn packs_filter_options(&self, project_type: ModrinthProjectType) -> Reply<PackOptions> {
        self.filter_options(project_type, self.modrinth_json("tag/category", &[]))
    }

    fn filter_options(
        &self,
        project_type: ModrinthProjectType,
        categories: Reply<Value>,
    ) -> Reply<PackOptions> {
        let kind = match project_type {
            ModrinthProjectType::Mod => "mod",
            ModrinthProjectType::Modpack => "modpack",
        };
        let response = match categories {
            Ok(v) => v,
            Err(_) if kind == "modpack" => Value::Null,
            Err(_) => return Err("Could not load Modrinth categories.".into()),
        };
        let categories = array(&response)
            .iter()
            .filter(|v| v["project_type"] == kind)
            .filter_map(|item| {
                let id = item["name"].as_str()?;
                let label = id
                    .replace('-', " ")
                    .split_whitespace()
                    .map(capitalize)
                    .collect::<Vec<_>>()
                    .join(" ");
                Some(PackOption {
                    id: id.to_owned(),
                    name: label,
                    more: false,
                })
            })
            .collect::<Vec<_>>();
        let loaders = LOADERS
            .iter()
            .map(|(id, name, uid)| PackOption {
                id: id.to_string(),
                name: name.to_string(),
                more: uid.is_empty(),
            })
            .collect::<Vec<_>>();
        let disclosure = DISCLOSURES
            .iter()
            .map(|id| {
                let label = capitalize(&id.replace('_', " "))
                    .replace("Ai content", "AI content")
                    .replace("opt in", "opt-in")
                    .replace("opt out", "opt-out");
                PackOption {
                    id: id.to_string(),
                    name: label,
                    more: false,
                }
            })
            .collect::<Vec<_>>();
        Ok(PackOptions {
            categories,
            loaders,
            disclosure_types: disclosure,
            exclude_disclosure_types: self.saved_exclusions()?.into_iter().collect(),
        })
    }

    fn modrinth_project(&self, id: &str) -> Reply<Value> {
        if !valid_id(id) {
            return Err(BAD_PROJECT.into());
        }
        let project = self.modrinth_json(&format!("project/{id}"), &[])?;
        if project["project_type"] != "modpack" || !valid_id(text(&project["id"])) {
            return Err("Choose a Modrinth modpack project.".into());
        }
        Ok(project)
    }

    pub(super) fn releases(&self, id: &str, changelog: bool) -> Result<Vec<Release>, String> {
        if !valid_id(id) {
            return Err(BAD_PROJECT.into());
        }
        let list = self.modrinth_json(
            &format!("project/{id}/version"),
            &[(
                "include_changelog",
                if changelog { "true" } else { "false" },
            )],
        )?;
        let mut releases = list
            .as_array()
            .ok_or("Modrinth returned an invalid version catalog.")?
            .iter()
            .filter_map(|v| Release::from_api(v, id))
            .collect::<Vec<_>>();
        releases.sort_by(|a, b| {
            text(&b.data["date_published"])
                .cmp(text(&a.data["date_published"]))
                .then_with(|| text(&a.data["id"]).cmp(text(&b.data["id"])))
        });
        Ok(releases)
    }

    pub(super) fn modrinth_catalog(
        &self,
        request: &PackQuery,
        filters: &PackFilters,
    ) -> Reply<PackCatalog> {
        let filter = Filter::new(filters, self.saved_exclusions()?)?;
        let (query, sort, offset) = match request {
            PackQuery::Search {
                query,
                sort,
                offset,
            } => (query.trim(), sort.as_str(), *offset),
            PackQuery::Project(id) => {
                let project = self.modrinth_project(id)?;
                let mut details = details(&project);
                let releases = self
                    .releases(text(&project["id"]), false)?
                    .into_iter()
                    .filter(|v| filter.allows(v))
                    .collect::<Vec<_>>();
                let recommended = releases
                    .iter()
                    .position(|v| v.data["version_type"] == "release")
                    .unwrap_or(0);
                details.versions = releases
                    .iter()
                    .enumerate()
                    .map(|(i, v)| PackVersion {
                        id: text(&v.data["id"]).into(),
                        name: v.label(),
                        recommended: i == recommended,
                    })
                    .collect();
                return Ok(details);
            }
        };
        if let Some(id) = query.strip_prefix('#') {
            let project = self.modrinth_project(id.trim())?;
            return Ok(PackCatalog {
                projects: vec![summary(&self.packs, &project).ok_or(BAD_PROJECT)?],
                ..Default::default()
            });
        }
        if !matches!(
            sort,
            "relevance" | "downloads" | "follows" | "newest" | "updated"
        ) {
            return Err("Choose a supported Modrinth sort.".into());
        }
        if query.len() > 256 {
            return Err("Invalid Modrinth search query or page.".into());
        }
        let result = self.modrinth_json(
            "search",
            &[
                ("query", query),
                ("offset", &offset.to_string()),
                ("index", sort),
                ("limit", &PAGE.to_string()),
                ("facets", &filter.facets()),
            ],
        )?;
        let hits = result["hits"]
            .as_array()
            .ok_or("Modrinth returned an invalid search result.")?;
        Ok(PackCatalog {
            projects: hits
                .iter()
                .filter_map(|hit| summary(&self.packs, hit))
                .take(PAGE)
                .collect(),
            next_offset: (hits.len() >= PAGE && offset + PAGE <= 10000).then_some(offset + PAGE),
            ..Default::default()
        })
    }

    pub(super) fn install_modrinth(
        &self,
        install: &CatalogInstall,
        root: &Path,
    ) -> Reply<(Option<String>, Option<image::DynamicImage>)> {
        let project = self.modrinth_project(install.project_id)?;
        let id = text(&project["id"]);
        let release = self
            .releases(id, false)?
            .into_iter()
            .find(|r| r.data["id"] == install.version_id)
            .ok_or(BAD_VERSION)?;
        let archive = self.pack_file(&release.url, &release.hash, MAX_FILE)?;
        self.stage_modrinth(
            &crate::archive::ModrinthInstall {
                project_id: id,
                version_id: install.version_id,
                interactive: install.interactive,
                source: crate::archive::ModrinthSource::VerifiedCatalog,
                ..Default::default()
            },
            root,
            archive.path(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disclosure_filters_persist_and_category_failure_depends_on_project_type() {
        let temp = tempfile::tempdir().unwrap();
        let open = || {
            Engine::open(temp.path().join("data"), temp.path().to_owned())
                .unwrap()
                .0
        };
        let engine = open();
        let exclusions = vec!["ai_content".to_owned(), "telemetry_opt_in".to_owned()];
        engine
            .packs_set_disclosure_filter(exclusions.clone())
            .unwrap();
        assert_eq!(
            engine
                .packs_set_disclosure_filter(vec!["invalid".into()])
                .unwrap_err(),
            "Choose valid Modrinth exclusions."
        );
        assert!(
            engine
                .packs_set_disclosure_filter(vec!["archived".into(); 16])
                .is_err()
        );
        drop(engine);
        let engine = open();
        assert_eq!(
            engine.global().unwrap()["DisclosureFilter"],
            r#"["ai_content","telemetry_opt_in"]"#
        );
        let categories = json!([
            {"name":"world-gen","project_type":"mod"},
            {"name":"light-weight","project_type":"modpack"}
        ]);
        let options = engine
            .filter_options(ModrinthProjectType::Mod, Ok(categories))
            .unwrap();
        assert_eq!(options.categories.len(), 1);
        assert_eq!(options.categories[0].name, "World Gen");
        assert_eq!(
            options.exclude_disclosure_types,
            exclusions.into_iter().collect()
        );
        assert_eq!(options.disclosure_types[0].name, "AI content");
        assert!(
            options
                .disclosure_types
                .iter()
                .any(|item| item.name == "Telemetry opt-in")
        );
        let fallback = engine
            .filter_options(ModrinthProjectType::Modpack, Err("offline".into()))
            .unwrap();
        assert!(fallback.categories.is_empty());
        assert_eq!(
            fallback.exclude_disclosure_types,
            options.exclude_disclosure_types
        );
        assert_eq!(
            engine
                .filter_options(ModrinthProjectType::Mod, Err("offline".into()))
                .err()
                .unwrap(),
            "Could not load Modrinth categories."
        );
        assert!(
            Filter::new(&PackFilters::default(), engine.saved_exclusions().unwrap())
                .unwrap()
                .facets()
                .contains("disclosure_types!=ai_content")
        );
    }

    fn release() -> Value {
        json!({
            "project_id":"Sample", "id":"r1", "name":"Fresh pack", "version_number":"2.0",
            "game_versions":["1.20-pre1"],"loaders":["fabric"], "version_type":"release",
            "date_published":"2024-01-01T00:00:00Z",
            "files":[{
                "filename":"pack.mrpack", "primary":false, "url":"https://cdn.modrinth.com/pack.mrpack",
                "hashes":{"sha512":"a".repeat(128)}
            }]
        })
    }

    #[test]
    fn filter_disclosures_distinguish_saved_defaults_from_explicit_empty_selections() {
        let mut filters = PackFilters::default();
        let saved = || vec!["archived".into()];
        assert!(
            Filter::new(&filters, saved())
                .unwrap()
                .facets()
                .contains("disclosure_types!=archived")
        );
        filters.exclude_disclosure_types = Some(BTreeSet::new());
        assert!(
            !Filter::new(&filters, saved())
                .unwrap()
                .facets()
                .contains("disclosure_types")
        );
        filters.exclude_disclosure_types = Some(["unknown".into()].into());
        assert!(Filter::new(&filters, saved()).is_err());
        filters.exclude_disclosure_types = None;
        filters.category_ids.insert(String::new());
        assert!(Filter::new(&filters, saved()).is_err());
    }

    #[test]
    fn project_details_maintain_the_archived_notice_and_plain_markdown_body() {
        let response = details(&json!({
            "id":"Sample", "description":"Overview", "status":"archived",
            "body":"# Heading\n\nA **bold** [label](https://example.org) and ![icon](image.png).\n\nFinal<br> line.",
            "wiki_url":"https://example.org/wiki", "issues_url":"file:///ignored"
        }));
        assert_eq!(
            response.description,
            "This project has been archived.\n\nOverview\n\nHeading\nA bold label and icon.\nFinal line."
        );
        assert_eq!(
            response.links["project"],
            "https://modrinth.com/modpack/Sample"
        );
        assert_eq!(response.links["wiki"], "https://example.org/wiki");
        assert!(!response.links.contains_key("issues"));
    }

    #[test]
    fn prerelease_facets_and_version_labels_accept_both_spellings_and_unclassified_loaders() {
        let mut data = release();
        for version in ["1.20-pre1", "1.20 Pre-Release 1"] {
            let filter = Filter::new(
                &PackFilters {
                    versions: [version.into()].into(),
                    loaders: ["fabric".into()].into(),
                    ..Default::default()
                },
                vec![],
            )
            .unwrap();
            assert!(filter.facets().contains("versions:1.20-pre1"));
            for (loaders, expected) in [
                (json!(["fabric"]), true),
                (json!([]), true),
                (json!(["future-loader"]), true),
                (json!(["forge", "future-loader"]), false),
                (json!(["datapack"]), false),
            ] {
                data["loaders"] = loaders;
                let row = Release::from_api(&data, "Sample").unwrap();
                assert_eq!(filter.allows(&row), expected);
                assert_eq!(
                    row.label(),
                    "Fresh pack for 1.20 Pre-Release 1 — 2.0 [release]"
                );
            }
            data["name"] = json!(format!("Title {version}"));
            assert!(
                !Release::from_api(&data, "Sample")
                    .unwrap()
                    .label()
                    .contains(" for ")
            );
            data["name"] = json!("Fresh pack");
        }
    }

    #[test]
    fn malformed_versions_do_not_hide_valid_siblings_or_change_primary_file_selection() {
        let mut data = release();
        for field in [
            "name",
            "date_published",
            "version_number",
            "version_type",
            "game_versions",
            "loaders",
        ] {
            let mut bad = data.clone();
            bad.as_object_mut().unwrap().remove(field);
            assert!(Release::from_api(&bad, "Sample").is_none());
        }
        assert!(Release::from_api(&data, "Other").is_none());
        let mut mirror = data["files"][0].clone();
        mirror["url"] = json!("https://cdn.modrinth.com/last.mrpack");
        data["files"].as_array_mut().unwrap().push(mirror);
        assert!(
            Release::from_api(&data, "Sample")
                .unwrap()
                .url
                .ends_with("/last.mrpack")
        );
        data["files"][0]["primary"] = json!(true);
        assert!(
            Release::from_api(&data, "Sample")
                .unwrap()
                .url
                .ends_with("/pack.mrpack")
        );
        data["files"][0]["primary"] = json!("yes");
        assert!(Release::from_api(&data, "Sample").is_none());
        data = release();
        data["game_versions"] = json!([]);
        assert!(Release::from_api(&data, "Sample").is_none());
    }
}
