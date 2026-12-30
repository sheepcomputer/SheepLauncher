use super::*;

#[test]
fn game_version_sort_places_releases_above_prereleases() {
    let source = json!([
        {"id":1,"name":"Preview","position":1,"type":"public","versions":[
            {"version":"1","minecraft":"1.20-pre1"},{"version":"2","minecraft":"1.21"}]},
        {"id":2,"name":"Release","position":2,"type":"public","versions":[{"version":"1","minecraft":"1.20"}]},
        {"id":3,"name":"Patch","position":3,"type":"public","versions":[{"version":"1","minecraft":"1.20.1"}]}
    ]);
    let results = catalog(
        &PackState::default(),
        &source,
        &PackQuery::Search {
            query: String::new(),
            sort: "game-version".into(),
            offset: 0,
        },
        false,
    )
    .unwrap();
    assert_eq!(
        results
            .projects
            .iter()
            .map(|row| row.id.as_str())
            .collect::<Vec<_>>(),
        ["3", "2", "1"]
    );
}

#[test]
fn catalog_filters_invalid_entries_and_searches_by_project_or_name() {
    let source = json!([
        {"id":1,"name":"Fixture 2","position":2,"type":"public","versions":[{"version":"1.0","minecraft":"1.9.4"}]},
        {"id":2,"name":"Fixture 10","position":1,"type":"public","versions":[{"version":"1.0","minecraft":"1.12.2"},{"version":"../bad","minecraft":"1.7.10"}]},
        {"id":3,"name":"Fixture 3","position":3,"type":"private","versions":[{"version":"2.0","minecraft":"1.12.2"}]},
        {"id":4,"name":"System","position":4,"type":"public","system":true,"versions":[{"version":"1","minecraft":"1.20"}]}
    ]);
    let state = PackState::default();
    let search = |query: &str, sort: &str| {
        catalog(
            &state,
            &source,
            &PackQuery::Search {
                query: query.into(),
                sort: sort.into(),
                offset: 0,
            },
            false,
        )
        .unwrap()
    };
    let data = search("fixture", "name");
    assert_eq!(data.projects.len(), 2);
    assert_eq!(data.projects[0].id, "1");
    assert!(data.projects[0].logo_key.is_none());
    assert_eq!(search("", "game-version").projects[0].id, "2");
    assert_eq!(search("#1", "popularity").projects.len(), 1);
    assert!(search("missing", "name").projects.is_empty());
    let details = catalog(&state, &source, &PackQuery::Project("2".into()), false).unwrap();
    assert_eq!(details.versions.len(), 1);
    assert_eq!(details.versions[0].id, "1.0");
    assert_eq!(details.versions[0].name, "1.0 · 1.12.2");
    assert!(details.versions[0].recommended);
    assert!(
        validate(&CatalogInstall {
            project_id: "02",
            version_id: "1.0",
            interactive: false
        })
        .is_err()
    );
    assert!(
        validate(&CatalogInstall {
            project_id: "2",
            version_id: "foo/bar",
            interactive: false
        })
        .is_err()
    );
}

fn options() -> PackPrompt {
    PackPrompt {
        id: String::new(),
        kind: PackPromptKind::Atlauncher,
        busy: false,
        error: None,
        ready: false,
        items: optional::prompt(
            &json!({"warnings":{"warning":"<b>Warning</b>"},"mods":[
        {"name":"Parent","optional":true,"client":true,"depends":["Dependency"]},
        {"name":"Dependency","optional":true,"client":true,"hidden":true},
        {"name":"Recommended","optional":true,"client":true,"group":"choice","recommended":true},
        {"name":"Alternative","optional":true,"client":true,"group":"choice","warning":"warning"}
    ] }),
            true,
        )
        .unwrap(),
    }
}

#[test]
fn selection_applies_dependencies_groups_and_warnings() {
    let mut state = options();
    change_selection(
        &mut state,
        &PackAction::Toggle {
            index: 0,
            confirmed: false,
        },
    )
    .unwrap();
    assert!(state.items[1].selected);
    change_selection(
        &mut state,
        &PackAction::Toggle {
            index: 1,
            confirmed: false,
        },
    )
    .unwrap();
    assert!(!state.items[0].selected);
    change_selection(&mut state, &PackAction::Recommended).unwrap();
    assert!(state.items[2].selected);
    assert_eq!(state.items[3].warning.as_deref(), Some("Warning"));
    assert!(
        change_selection(
            &mut state,
            &PackAction::Toggle {
                index: 3,
                confirmed: false
            }
        )
        .is_err()
    );
    change_selection(
        &mut state,
        &PackAction::Toggle {
            index: 3,
            confirmed: true,
        },
    )
    .unwrap();
    assert!(!state.items[2].selected);
    assert!(state.items[3].selected);
    change_selection(&mut state, &PackAction::None).unwrap();
    assert!(state.items.iter().all(|row| !row.selected));
}

#[test]
fn share_updates_only_after_a_valid_response() {
    let mut state = options();
    change_selection(&mut state, &PackAction::Recommended).unwrap();
    assert!(!valid_share_code("../invalid"));
    assert!(!valid_share_code("foo#bar"));
    assert!(valid_share_code("sheep-qa"));
    let previous = state.clone();
    assert!(apply_share(&mut state, &json!({"error":false,"code":200,"data":{}})).is_err());
    assert_eq!(state, previous);
    apply_share(&mut state,&json!({"error":false,"code":200,"data":{"pack":"Fixture","version":"1","mods":{"optional":[{"name":"Parent","selected":true}]}}})).unwrap();
    assert!(state.items[0].selected);
    assert!(!state.items[2].selected);
}

#[test]
fn custom_metadata_is_staged_separately_from_game_settings() {
    let temp = tempfile::tempdir().unwrap();
    let engine = Engine::open(temp.path().join("data"), temp.path().to_owned())
        .unwrap()
        .0;
    std::fs::write(
        engine.data.join("sheeplauncher.cfg"),
        "DownloadGameFilesDuringInstanceCreation=false\n",
    )
    .unwrap();
    let root = temp.path().join("staged");
    let row = json!({"id":1,"name":"Custom Pack","position":1,"type":"public","versions":[{"version":"1.0","minecraft":"1.20.1"}]});
    let pack = Pack::read(&row).unwrap();
    let manifest = json!({"version":"1.0","minecraft":"1.20.1","noConfigs":true,
        "mainClass":{"mainClass":"org.example.Main"},"extraArguments":{"arguments":"--tweakClass org.example.Tweak --tweakClass=org.example.Other"}});
    engine
        .install_atl_manifest(
            &CatalogInstall {
                project_id: "1",
                version_id: "1.0",
                interactive: false,
            },
            &root,
            &pack,
            &Url::parse(CDN).unwrap(),
            &manifest,
        )
        .unwrap();
    let profile = crate::metadata::document(&root.join("mmc-pack.json")).unwrap();
    let uid = profile["components"][1]["uid"].as_str().unwrap();
    let patch =
        crate::metadata::document(&root.join("patches").join(format!("{uid}.json"))).unwrap();
    assert_eq!(patch["mainClass"], "org.example.Main");
    assert_eq!(
        patch["+tweakers"],
        json!(["org.example.Tweak", "org.example.Other"])
    );
    assert!(
        !crate::read_config(&root.join("instance.cfg"))
            .unwrap()
            .contains_key("JvmArgs")
    );
}

#[test]
fn manifest_with_no_downloads_creates_a_managed_profile() {
    let temp = tempfile::tempdir().unwrap();
    let engine = Engine::open(temp.path().join("data"), temp.path().to_owned())
        .unwrap()
        .0;
    std::fs::write(
        engine.data.join("sheeplauncher.cfg"),
        "DownloadGameFilesDuringInstanceCreation=false\n",
    )
    .unwrap();
    let root = temp.path().join("staged");
    let row = json!({"id":1,"name":"Fixture Pack","position":1,"type":"public","versions":[{"version":"1.0","minecraft":"1.20.1"}]});
    let pack = Pack::read(&row).unwrap();
    let manifest = json!({"version":"1.0","minecraft":"1.20.1","noConfigs":true,"loader":{"type":"fabric","metadata":{"loader":"0.16.10"}}});
    engine
        .install_atl_manifest(
            &CatalogInstall {
                project_id: "1",
                version_id: "1.0",
                interactive: false,
            },
            &root,
            &pack,
            &Url::parse(CDN).unwrap(),
            &manifest,
        )
        .unwrap();
    let settings = read_config(&root.join("instance.cfg")).unwrap();
    assert_eq!(settings["ManagedPackID"], "FixturePack");
    let profile = crate::metadata::document(&root.join("mmc-pack.json")).unwrap();
    assert_eq!(
        profile["components"][1]["uid"],
        "net.fabricmc.fabric-loader"
    );
    assert_eq!(profile["components"][1]["version"], "0.16.10");
}
