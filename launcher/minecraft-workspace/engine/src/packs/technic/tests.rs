use super::*;

#[test]
fn catalog_client_id_and_query_are_separate_and_limited_to_search_and_trending() {
    let root = tempfile::tempdir().unwrap();
    let (engine, _) = Engine::open(root.path().join("data"), root.path().to_owned()).unwrap();
    let set = |value: &str| {
        engine
            .settings_update([("TechnicClientID".into(), value.into())].into())
            .unwrap();
    };
    let params = |endpoint: &str, query: &str| {
        engine
            .technic_url(endpoint, query)
            .unwrap()
            .query_pairs()
            .into_owned()
            .collect::<Vec<_>>()
    };
    let client_id = "qa+fixture &extra=1";
    let query = "pack+name / 2";
    let build = ("build".to_owned(), "multimc".to_owned());
    let cid = ("cid".to_owned(), client_id.to_owned());
    let search = ("q".to_owned(), query.to_owned());
    assert_eq!(params("trending", ""), std::slice::from_ref(&build));
    set(client_id);
    assert_eq!(
        params("search", query),
        [build.clone(), search.clone(), cid.clone()]
    );
    assert_eq!(params("trending", ""), [build.clone(), cid]);
    assert_eq!(params("modpack/example", ""), std::slice::from_ref(&build));
    set("");
    assert_eq!(params("search", query), [build, search]);
}

#[test]
fn technic_search_and_solder_versions_are_stable() {
    let state = PackState::default();
    let result = projects(
        &state,
        &json!({"modpacks":[
            {"slug":"vanilla","name":"Vanilla"},
            {"slug":"../unsafe","name":"Unsafe"},
            {"slug":"one","name":"One"},
            {"slug":"one","name":"Repeated"},
            {"slug":"two","name":"Two","iconUrl":"https://cdn.technicpack.net/fixture.png"}
        ]}),
        1,
    )
    .unwrap();
    assert_eq!(result.projects.len(), 1);
    let row = &result.projects[0];
    assert_eq!(row.id, "two");
    assert_eq!(row.name, "Two");
    assert!(row.description.is_empty());
    let key = row.logo_key.as_ref().unwrap();
    assert_eq!(
        state.logos.lock().unwrap()[key],
        "https://cdn.technicpack.net/fixture.png"
    );
    let (versions,recommended)=builds(&json!({"recommended":"stable","latest":"new","builds":["stable","new","../escape","new","bad%2F"]})).unwrap();
    assert_eq!(versions, ["new", "stable"]);
    assert_eq!(recommended, "stable");
    assert!(builds(&json!({"recommended":"one","latest":"one","builds":[1]})).is_err());
    assert!(project(&json!({"name":"other","displayName":"Example"}), "one").is_none());
    assert!(
        project(
            &json!({"name":"one","displayName":"Example","error":"Unknown"}),
            "one"
        )
        .is_none()
    );
}

#[test]
fn solder_downloads_require_checked_urls_and_hashes() {
    let base = Url::parse("https://example.invalid/api/").unwrap();
    assert_eq!(
        path(&base, "test", Some("1.0 beta")).unwrap().as_str(),
        "https://example.invalid/api/modpack/test/1.0%20beta"
    );
    let mut manifest = json!({"minecraft":"1.20.1","mods":[{"name":"Example","url":"https://example.invalid/pack.zip","md5":"a".repeat(32)}]});
    assert_eq!(entries(&manifest).unwrap().len(), 1);
    for url in [
        "file:///tmp/pack.zip",
        "https://user@example.invalid/pack.zip",
        "https://example.invalid:4000/test",
    ] {
        manifest["mods"][0]["url"] = json!(url);
        assert!(entries(&manifest).is_err());
    }
    manifest["mods"][0]["url"] = json!("https://example.invalid/pack.zip");
    manifest["mods"][0]["md5"] = json!("unverified");
    assert!(entries(&manifest).is_err());
}

#[test]
fn solder_checksum_must_be_a_string_and_is_verified_only_when_present() {
    let mut manifest = json!({"minecraft":"1.20.1","mods":[{"name":"Example","url":"http://example.invalid/pack.zip"}]});
    assert!(entries(&manifest).is_err());
    for invalid in [json!(null), json!(0), json!("g".repeat(32)), json!(" ")] {
        manifest["mods"][0]["md5"] = invalid;
        assert!(entries(&manifest).is_err());
    }
    for (value, ok) in [
        ("", true),
        ("900150983CD24FB0D6963F7D28E17F72", true),
        ("00000000000000000000000000000000", false),
    ] {
        manifest["mods"][0]["md5"] = json!(value);
        let (_, hash) = entries(&manifest).unwrap()[0];
        assert_eq!(hash, value);
        let staged = super::super::stage_download(
            PackRequest::TechnicArchive,
            &b"abc"[..],
            hash,
            3,
            None,
            &|| false,
        );
        assert_eq!(staged.is_ok(), ok);
    }
}

#[test]
fn only_technic_downloads_accept_legacy_http_and_never_downgrade_tls() {
    let legacy = "http://example.invalid/modpack/slug";
    for kind in [PackRequest::Api, PackRequest::Logo, PackRequest::File] {
        assert!(kind.url(legacy).is_err());
    }
    for kind in [PackRequest::TechnicManifest, PackRequest::TechnicArchive] {
        let url = kind.url(legacy).unwrap();
        let secure = kind
            .redirect(&url, "https://example.invalid/build")
            .unwrap();
        assert!(kind.redirect(&secure, legacy).is_err());
        assert!(kind.redirect(&url, "file:///invalid").is_err());
        assert!(
            kind.redirect(&url, "http://user@example.invalid/file")
                .is_err()
        );
        assert!(
            kind.redirect(&url, "http://example.invalid:9001/file")
                .is_err()
        );
        assert_eq!(
            kind.redirect(&url, "https://cdn.example.invalid/file")
                .is_ok(),
            kind == PackRequest::TechnicArchive
        );
    }
}

#[test]
fn solder_build_minecraft_overrides_catalog_fallback() {
    assert_eq!(
        selected_minecraft(&json!({"minecraft":"1.5.2"}), "1.20.1"),
        "1.5.2"
    );
    assert_eq!(
        selected_minecraft(&json!({"minecraft":""}), "1.20.1"),
        "1.20.1"
    );
}
