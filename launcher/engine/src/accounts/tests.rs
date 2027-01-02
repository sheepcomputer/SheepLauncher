use super::*;
use crate::{Engine, launch::AccountSelection, write_config};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use std::fs;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use tempfile::TempDir;

const OWNER: &str = "11111111111141118111111111111111";
const GUEST: &str = "22222222222242228222222222222222";

fn login_request(id: &str) -> LoginRequest {
    LoginRequest {
        login_id: id.into(),
        account_id: None,
        method: SignInMethod::Device,
    }
}

fn refresh_request(account_id: &str, refresh_id: &str) -> RefreshRequest {
    RefreshRequest {
        account_id: account_id.into(),
        refresh_id: refresh_id.into(),
    }
}

pub(super) fn enabled() -> (TempDir, Engine) {
    let root = tempfile::tempdir().unwrap();
    let data = root.path().join("data");
    let engine = Engine::open(data, root.path().to_owned()).unwrap().0;
    write_config(
        &engine.data.join("sheeplauncher.cfg"),
        &crate::Config::from([("MSAClientIDOverride".into(), "fixture".into())]),
    )
    .unwrap();
    (root, engine)
}

#[test]
fn microsoft_client_selection_uses_the_saved_override_until_cleared() {
    let (root, engine) = enabled();
    let key = "MSAClientIDOverride";
    let synthetic = "00000000-0000-4000-8000-000000000001";
    assert!(engine.client_id().unwrap() == "fixture");
    engine
        .settings_update([(key.into(), synthetic.into())].into())
        .unwrap();
    drop(engine);
    let (engine, _) = Engine::open(root.path().join("data"), root.path().to_owned()).unwrap();
    assert!(engine.client_id().unwrap() == synthetic);
    engine
        .settings_update([(key.into(), String::new())].into())
        .unwrap();
    assert!(engine.client_id().unwrap() == crate::MSA_CLIENT_ID);
}

fn fixture(id: &str, active: bool) -> Value {
    json!({
        "type":"MSA", "msa-client-id":"fixture", "active":active,
        "profile":{"id":id, "name":"Fixture", "skin":{"id":"","url":"","variant":"classic"}, "capes":[]},
        "entitlement":{"ownsMinecraft":true,"canPlayMinecraft":true}
    })
}

fn populate(engine: &Engine, rows: Value) {
    let path = engine.data.join("accounts.json");
    #[cfg(windows)]
    if !path.exists() {
        drop(crate::platform_fs::create_user_file(&path).unwrap());
    }
    fs::write(
        &path,
        json!({"formatVersion":3,"accounts":rows}).to_string(),
    )
    .unwrap();
    #[cfg(unix)]
    fs::set_permissions(path, fs::Permissions::from_mode(0o600)).unwrap();
}

#[cfg(unix)]
#[test]
fn saved_rows_and_recovery() {
    let (_root, engine) = enabled();
    populate(
        &engine,
        json!([fixture(OWNER, true), fixture(GUEST, false)]),
    );
    let snapshot = engine.account_snapshot().unwrap();
    let row = &snapshot.accounts[0];
    assert_eq!(row.id, OWNER);
    assert_eq!(row.name, "Fixture");
    assert!(row.owns_minecraft && !row.offline && !row.launch_eligible);
    assert_eq!(row.status.as_deref(), Some("Expired"));
    assert!(row.capes.is_empty() && row.skin.is_none() && row.face_bgra.is_none());
    assert_eq!(row.skin_variant.as_deref(), Some("CLASSIC"));
    assert_eq!(snapshot.active_id, OWNER);
    for offline in [true, false] {
        let error: LaunchAuthError = engine
            .launch_account(
                AccountSelection::Inherited(OWNER, 0),
                offline,
                &|| false,
                &|| panic!(),
            )
            .err()
            .unwrap();
        assert_eq!(
            error.recovery,
            Some(crate::AccountRecovery::Reauthenticate {
                account_id: OWNER.to_owned()
            })
        );
        assert!(error.message.contains("signed in again"));
    }
    assert!(engine.accounts_add_offline("Other").is_err());
    assert!(
        engine
            .accounts_refresh(refresh_request(OWNER, "test"))
            .is_err()
    );
    engine.accounts_move(OWNER, GUEST).unwrap();
    engine.accounts_select(GUEST).unwrap();
    let reopened = Engine::open(engine.data.clone(), engine.home.clone())
        .unwrap()
        .0;
    let result = reopened.account_snapshot().unwrap();
    assert_eq!(result.active_id, GUEST);
    assert_eq!(result.accounts[0].id, GUEST);
    assert_eq!(
        fs::metadata(engine.data.join("accounts.json"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o600
    );
    reopened.accounts_remove(GUEST).unwrap();
    let (snapshot, revision) = reopened.launch_account_snapshot().unwrap();
    assert!(snapshot.active_id.is_empty());
    assert_ne!(revision, 0);
    assert_eq!(
        reopened
            .launch_account(
                AccountSelection::Inherited("", revision),
                false,
                &|| false,
                &|| {}
            )
            .err()
            .unwrap()
            .recovery,
        Some(crate::AccountRecovery::SignIn)
    );
}

#[cfg(unix)]
#[test]
fn private_store_fails_closed() {
    for rows in [
        json!([fixture(OWNER, true), fixture(GUEST, true)]),
        json!([fixture(OWNER, true), fixture(OWNER, false)]),
        json!([{"type":"Offline", "profile":{"id":OWNER,"name":"FakeUser","skin":{"id":"","url":"","variant":""},"capes":[]},"ygg":{"token":"0"}}]),
    ] {
        let (_root, engine) = enabled();
        populate(&engine, rows);
        let path = engine.data.join("accounts.json");
        let original = fs::read(&path).unwrap();
        assert!(engine.account_snapshot().is_err());
        assert!(engine.accounts_select("").is_err());
        assert_eq!(fs::read(path).unwrap(), original);
    }
    for kind in ["public", "hard", "symbolic"] {
        let (_root, engine) = enabled();
        populate(&engine, json!([fixture(OWNER, true)]));
        let path = engine.data.join("accounts.json");
        let copy = engine.data.join("copy");
        match kind {
            "public" => fs::set_permissions(path, fs::Permissions::from_mode(0o644)).unwrap(),
            "hard" => fs::hard_link(path, copy).unwrap(),
            _ => {
                fs::rename(&path, &copy).unwrap();
                crate::platform_fs::symlink(copy, path).unwrap();
            }
        }
        assert!(engine.account_snapshot().is_err());
    }
}

#[test]
fn a_second_game_reuses_only_an_authenticated_current_session() {
    let (_root, engine) = enabled();
    let now = time::OffsetDateTime::now_utc().unix_timestamp();
    let mut owner = fixture(OWNER, true);
    owner["msa"] = json!({"refresh_token":"synthetic-refresh"});
    owner["ygg"] = json!({"token":"synthetic-game", "exp":now + 86400});
    populate(&engine, json!([owner]));
    engine.account_state().unwrap().store.accounts[0].verified = true;
    engine.with_test_launch(OWNER, |authenticated| {
        assert!(!engine.account_game_in_use(OWNER));
        let first = engine
            .authenticate_launch(
                AccountSelection::Inherited(OWNER, 0),
                false,
                authenticated,
                &|| false,
                &|| panic!("unexpected refresh"),
            )
            .ok()
            .unwrap();
        assert!(engine.account_game_in_use(OWNER));
        engine.account_state().unwrap().store.accounts[0].ygg.exp = Some(now + 600);
        let second = || {
            engine.launch_account(AccountSelection::Pinned(OWNER), false, &|| false, &|| {
                panic!("refreshed an in-use account")
            })
        };
        assert!(engine.account_state().unwrap().store.accounts[0].should_refresh());
        assert_eq!(second().ok().unwrap().access_token, first.access_token);
        assert!(
            engine
                .accounts_refresh(refresh_request(OWNER, "manual"))
                .unwrap_err()
                .contains("Close the games")
        );
        assert!(
            engine
                .refresh_account(OWNER, None)
                .unwrap_err()
                .contains("Close the games")
        );
        for (expires, verified, failure) in [
            (now - 1, true, None),
            (now + 600, false, None),
            (now + 600, true, Some(auth::Failure::Offline)),
            (now + 600, true, Some(auth::Failure::Expired)),
        ] {
            {
                let mut state = engine.account_state().unwrap();
                let account = &mut state.store.accounts[0];
                account.ygg.exp = Some(expires);
                account.verified = verified;
                account.failure = failure;
            }
            assert!(second().is_err());
            assert!(engine.account_state().unwrap().refreshes.is_empty());
        }
        engine.account_state().unwrap().store.accounts[0].failure = None;
    });
    assert!(!engine.account_game_in_use(OWNER));
    assert!(engine.account_state().unwrap().store.accounts[0].should_refresh());
}

#[test]
fn a_refresh_started_during_login_is_joined_before_claiming_the_session() {
    let (_root, engine) = enabled();
    let mut owner = fixture(OWNER, true);
    owner["msa"] = json!({"refresh_token":"synthetic-refresh"});
    owner["ygg"] =
        json!({"token":"old", "exp":time::OffsetDateTime::now_utc().unix_timestamp() + 86400});
    populate(&engine, json!([owner]));
    let mut next = {
        let mut state = engine.account_state().unwrap();
        state.store.accounts[0].verified = true;
        state.store.accounts[0].clone()
    };
    next.ygg.token = "renewed".into();
    let refresh = Arc::new(refresh::Refresh::default());
    refresh.join(Some("manual")).unwrap();
    let started = std::cell::Cell::new(false);
    let notified = std::cell::Cell::new(false);
    engine.with_test_launch(OWNER, |authenticated| {
        let result = engine
            .authenticate_launch(
                AccountSelection::Pinned(OWNER),
                false,
                authenticated,
                &|| {
                    if !started.replace(true) {
                        engine
                            .account_state()
                            .unwrap()
                            .refreshes
                            .insert(OWNER.into(), refresh.clone());
                    }
                    false
                },
                &|| {
                    assert!(!engine.account_game_in_use(OWNER));
                    assert!(!notified.replace(true));
                    engine.finish_refresh(OWNER, &refresh, Ok(next.clone()));
                },
            )
            .ok()
            .unwrap();
        assert!(notified.get() && engine.account_game_in_use(OWNER));
        assert_eq!(result.access_token, "renewed");
    });
    assert!(refresh.wait(Some("manual")).is_ok());
}

#[test]
fn a_completed_manual_refresh_is_consumed_by_the_next_launch() {
    let (_root, engine) = enabled();
    let mut owner = fixture(OWNER, true);
    owner["msa"] = json!({"refresh_token":"synthetic-refresh"});
    owner["ygg"] =
        json!({"token":"old", "exp":time::OffsetDateTime::now_utc().unix_timestamp() + 86400});
    populate(&engine, json!([owner]));
    let refresh = Arc::new(refresh::Refresh::default());
    refresh.join(Some("manual")).unwrap();
    let mut next = {
        let mut state = engine.account_state().unwrap();
        state.refreshes.insert(OWNER.into(), refresh.clone());
        state.store.accounts[0].clone()
    };
    next.verified = true;
    next.ygg.token = "renewed".into();
    let completed = std::cell::Cell::new(false);
    let session = engine
        .launch_account(
            AccountSelection::Pinned(OWNER),
            false,
            &|| {
                if !completed.replace(true) {
                    engine.finish_refresh(OWNER, &refresh, Ok(next.clone()));
                    engine.account_state().unwrap().changes.insert(OWNER.into());
                }
                false
            },
            &|| panic!("A completed session must not start a second refresh"),
        )
        .ok()
        .unwrap();
    assert_eq!(session.access_token, "renewed");
    assert!(refresh.wait(Some("manual")).is_ok());
    let state = engine.account_state().unwrap();
    assert!(state.refreshes.is_empty());
    assert!(state.store.accounts[0].current_token());
}

#[test]
fn a_launch_waits_for_each_replacement_before_claiming_the_session() {
    let (_root, engine) = enabled();
    let mut owner = fixture(OWNER, true);
    owner["msa"] = json!({"refresh_token":"synthetic-refresh"});
    owner["ygg"] =
        json!({"token":"old", "exp":time::OffsetDateTime::now_utc().unix_timestamp() + 86400});
    populate(&engine, json!([owner]));
    let first = Arc::new(refresh::Refresh::default());
    let second = Arc::new(refresh::Refresh::default());
    first.join(Some("first")).unwrap();
    second.join(Some("second")).unwrap();
    let mut next = {
        let mut state = engine.account_state().unwrap();
        state.refreshes.insert(OWNER.into(), first.clone());
        state.store.accounts[0].clone()
    };
    next.verified = true;
    let count = std::cell::Cell::new(0);
    engine.with_test_launch(OWNER, |authenticated| {
        let session = engine
            .authenticate_launch(
                AccountSelection::Pinned(OWNER),
                false,
                authenticated,
                &|| false,
                &|| {
                    assert!(!engine.account_game_in_use(OWNER));
                    let mut refreshed = next.clone();
                    match count.get() {
                        0 => {
                            refreshed.ygg.token = "intermediate".into();
                            engine.finish_refresh(OWNER, &first, Ok(refreshed));
                            engine
                                .account_state()
                                .unwrap()
                                .refreshes
                                .insert(OWNER.into(), second.clone());
                        }
                        1 => {
                            refreshed.ygg.token = "latest".into();
                            engine.finish_refresh(OWNER, &second, Ok(refreshed));
                        }
                        _ => panic!("A completed refresh was joined twice"),
                    }
                    count.set(count.get() + 1);
                },
            )
            .ok()
            .unwrap();
        assert_eq!(count.get(), 2);
        assert!(engine.account_game_in_use(OWNER));
        assert_eq!(session.access_token, "latest");
    });
    assert!(first.wait(Some("first")).is_ok());
    assert!(second.wait(Some("second")).is_ok());
}

#[test]
fn offline_profiles_and_tokens_are_isolated() {
    let (_root, engine) = enabled();
    let mut owner = fixture(OWNER, true);
    owner["msa"] = json!({"refresh_token":"opaque-refresh"});
    owner["ygg"] =
        json!({"token":"opaque-game","exp":time::OffsetDateTime::now_utc().unix_timestamp()+86400});
    owner["xrp-mc"] = json!({"extra":{"xid":"12345"}});
    populate(&engine, json!([owner]));
    for name in ["a", "a b", "name\n", "abcdefghijklmnopq"] {
        assert!(engine.accounts_add_offline(name).is_err());
    }
    let name = "Fixture_Offline";
    let result = engine.accounts_add_offline(name).unwrap();
    assert_eq!(result.active_id, OWNER);
    let id = offline_uuid("Fixture_Offline");
    assert_eq!(result.accounts[1].id, id);
    let diagnostic = format!("{result:?}");
    for hidden in ["opaque-", OWNER, "Fixture", id.as_str()] {
        assert!(!diagnostic.contains(hidden));
    }
    for profile in &result.accounts {
        let ProfileSummary {
            id,
            name,
            owns_minecraft: _,
            offline: _,
            launch_eligible: _,
            status,
            skin,
            face_bgra,
            skin_variant,
            capes,
        } = profile;
        for field in [Some(id), Some(name), status.as_ref(), skin_variant.as_ref()]
            .into_iter()
            .flatten()
        {
            assert!(!field.contains("opaque-"));
        }
        assert!(skin.is_none() && face_bgra.is_none() && capes.is_empty());
    }
    assert!(engine.accounts_add_offline(name).is_err());
    engine.account_state().unwrap().store.accounts[0].verified = true;
    let online = engine
        .launch_account(
            AccountSelection::Inherited(OWNER, 0),
            false,
            &|| false,
            &|| panic!(),
        )
        .ok()
        .unwrap();
    assert_eq!(online.access_token, "opaque-game");
    assert_eq!(online.client_id, "fixture");
    assert_eq!(online.xuid, "12345");
    let player = engine
        .launch_account(AccountSelection::Pinned(&id), false, &|| false, &|| {})
        .ok()
        .unwrap();
    assert!(player.offline && player.access_token == "0" && player.xuid.is_empty());
    assert!(!player.network_offline);
    assert!(player.client_id.is_empty());
    let explicit = engine
        .launch_account(AccountSelection::Pinned(&id), true, &|| false, &|| {})
        .ok()
        .unwrap();
    assert!(explicit.network_offline && explicit.offline && explicit.access_token == "0");
    assert_eq!(player.name, "Fixture_Offline");
    assert_eq!(player.id, id);
    engine.accounts_remove(OWNER).unwrap();
    assert!(engine.accounts_select(&id).is_err());
    assert!(!engine.account_snapshot().unwrap().accounts[0].launch_eligible);
}

#[test]
fn skin_changes_require_confirmation_and_valid_png_before_upload() {
    let (_root, engine) = enabled();
    let mut row = fixture(OWNER, true);
    row["msa"] = json!({"refresh_token":"synthetic"});
    populate(&engine, json!([row]));
    let upload = || SkinUpload {
        png: vec![0; 64],
        model: crate::SkinModel::Slim,
    };
    let change = |confirmed, upload| SkinChange {
        account_id: OWNER.into(),
        confirmed,
        upload,
    };
    for selection in [None, Some(upload())] {
        assert_eq!(
            engine
                .accounts_change_skin(change(false, selection))
                .unwrap_err(),
            "Confirm a skin change for a saved Minecraft profile."
        );
    }
    assert_eq!(
        engine
            .accounts_change_skin(change(true, Some(upload())))
            .unwrap_err(),
        "Select a valid Minecraft skin and model."
    );
    assert!(engine.account_state().unwrap().changes.is_empty());
}

#[test]
fn png_faces_and_saved_capes() {
    let (_root, engine) = enabled();
    let mut skin = image::RgbaImage::new(64, 32);
    skin.put_pixel(8, 8, image::Rgba([255, 0, 0, 255]));
    skin.put_pixel(9, 8, image::Rgba([255, 0, 0, 255]));
    skin.put_pixel(41, 8, image::Rgba([0, 0, 255, 128]));
    let mut bytes = std::io::Cursor::new(Vec::new());
    skin.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
    let png = STANDARD.encode(bytes.get_ref());
    let mut row = fixture(OWNER, true);
    row["profile"]["skin"]["data"] = json!(png);
    row["profile"]["capes"] = json!([{"id":"one","url":"","alias":"Cape","data":png}]);
    row["profile"]["cape"] = json!("one");
    populate(&engine, json!([row]));
    let snapshot = engine.account_snapshot().unwrap();
    let entry = &snapshot.accounts[0];
    let face = entry.face_bgra.as_ref().unwrap();
    assert_eq!(&face[..8], &[0, 0, 255, 255, 128, 0, 127, 255]);
    assert_eq!(entry.capes.len(), 1);
    assert!(entry.capes[0].id == "one" && entry.capes[0].name == "Cape" && entry.capes[0].active);
    assert_eq!(engine.cape_bytes(OWNER, "one").unwrap(), *bytes.get_ref());
    let path = engine.data.join("skin.png");
    fs::write(&path, bytes.get_ref()).unwrap();
    let item = engine.skins_import(path).unwrap();
    assert_eq!(item.model, crate::SkinModel::Classic);
    assert_eq!(item.png.as_ref(), bytes.get_ref());
    let deletion = crate::SkinDelete {
        selection: crate::SkinSelection {
            filename: item.filename,
            png: item.png,
        },
        confirmed: true,
    };
    assert_eq!(
        engine.skins_delete(deletion).unwrap_err(),
        "This skin is in use by a saved profile."
    );
}

#[test]
fn rollback_and_pagination() {
    let (_root, engine) = enabled();
    let skin = image::RgbaImage::new(64, 64);
    let mut png = std::io::Cursor::new(Vec::new());
    skin.write_to(&mut png, image::ImageFormat::Png).unwrap();
    let path = engine.data.join("fixture_slim.PNG");
    fs::write(&path, png.get_ref()).unwrap();
    use crate::{SkinDelete, SkinExport, SkinModel, SkinRename, SkinSelection};
    let item = engine.skins_import(path.clone()).unwrap();
    assert_eq!(item.model, SkinModel::Slim);
    let library = engine.data.join("skins");
    let index = library.join("index.json");
    fs::write(&index, b"broken").unwrap();
    let rename = SkinRename {
        selection: SkinSelection {
            filename: item.filename,
            png: item.png,
        },
        name: "Renamed".to_owned(),
    };
    assert!(engine.skins_rename(rename.clone()).is_err());
    assert!(!library.join("Renamed.png").exists());
    assert!(library.join("fixture_slim.png").exists());
    fs::remove_file(index).unwrap();
    let renamed = engine.skins_rename(rename).unwrap();
    assert_eq!(renamed.model, SkinModel::Slim);
    assert_eq!(
        engine.skins_list(String::new()).unwrap().items,
        std::slice::from_ref(&renamed)
    );
    let mut deletion = SkinDelete {
        selection: SkinSelection {
            filename: renamed.filename,
            png: renamed.png,
        },
        confirmed: false,
    };
    assert!(engine.skins_delete(deletion.clone()).is_err());
    deletion.confirmed = true;
    engine.skins_delete(deletion).unwrap();
    for i in 0..25 {
        fs::write(library.join(format!("skin{i:02}.png")), png.get_ref()).unwrap();
    }
    let first = engine.skins_list(String::new()).unwrap();
    assert_eq!(first.items.len(), 24);
    let next = engine.skins_list(first.next).unwrap();
    assert_eq!(next.items.len(), 1);
    assert!(next.next.is_empty());
    assert!(
        engine
            .skins_export(SkinExport {
                path,
                png: png.into_inner().into()
            })
            .is_err()
    );
}

#[test]
fn cancellation_preserves_other_waiters_and_shared_launch_refresh() {
    let (_root, engine) = enabled();
    let mut row = fixture(OWNER, true);
    row["msa"] = json!({"refresh_token":"synthetic"});
    populate(&engine, json!([row]));
    let refresh = Arc::new(refresh::Refresh::default());
    refresh.join(Some("first")).unwrap();
    refresh.join(Some("second")).unwrap();
    assert!(refresh.join(Some("second")).is_err());
    refresh.join(None).unwrap();
    assert!(refresh.attach(&engine.http().unwrap()).is_ok());
    engine
        .account_state()
        .unwrap()
        .refreshes
        .insert(OWNER.into(), refresh.clone());
    for request in ["first", "second"] {
        let result = engine
            .accounts_cancel_refresh(refresh_request(OWNER, request))
            .unwrap();
        assert_eq!(result.accounts[0].status.as_deref().unwrap(), "Refreshing");
        assert!(refresh.attached());
        assert_eq!(
            refresh.wait(Some(request)).unwrap_err(),
            "Account refresh cancelled."
        );
    }
    assert!(engine.accounts_remove(OWNER).is_err());
    engine.account_state().unwrap().refreshes.remove(OWNER);
    let refresh = Arc::new(refresh::Refresh::default());
    refresh.join(Some("last")).unwrap();
    assert!(refresh.attach(&engine.http().unwrap()).is_ok());
    engine
        .account_state()
        .unwrap()
        .refreshes
        .insert(OWNER.into(), refresh.clone());
    let result = engine
        .accounts_cancel_refresh(refresh_request(OWNER, "last"))
        .unwrap();
    assert_eq!(result.accounts[0].status.as_deref().unwrap(), "Signed In");
    assert!(!refresh.attached());
    assert!(matches!(
        refresh.attach(&engine.http().unwrap()),
        Err(auth::Failure::Cancelled)
    ));
    assert_eq!(
        refresh.wait(Some("last")).unwrap_err(),
        "Account refresh cancelled."
    );
}

#[test]
fn refreshed_profile_discards_inactive_skin_and_preserves_owned_cape() {
    let data = json!({"id":OWNER,"name":"Fixture","skins":[{"state":"INACTIVE","id":"old","url":"https://textures.minecraft.net/texture/123","variant":"SLIM"}],
        "capes":[{"state":"ACTIVE","id":"cape","url":"https://textures.minecraft.net/texture/abc","alias":"Cape"}]});
    let profile = auth::profile(&data).ok().unwrap();
    assert!(
        profile.skin.id.is_empty()
            && profile.skin.data.is_empty()
            && profile.skin.variant.is_empty()
    );
    assert_eq!(profile.cape, "cape");
    assert_eq!(profile.capes[0].id, "cape");
    let token = auth::oauth_token(
        200,
        &json!({"access_token":"synthetic","expires_in":3600}),
        "previous",
    )
    .ok()
    .unwrap();
    assert_eq!(token.refresh_token, "previous");
    assert!(
        auth::oauth_token(
            200,
            &json!({"access_token":"synthetic","expires_in":-1}),
            "previous"
        )
        .is_err()
    );
}

#[test]
fn interactive_flows_only_export_the_public_challenge() {
    let data = json!({"verification_uri":"https://www.microsoft.com/link","user_code":"123-ABC","device_code":"private","expires_in":900});
    let (challenge, seconds) = login::device_challenge(&data).ok().unwrap();
    assert_eq!(seconds, 900);
    assert_eq!(
        challenge,
        json!({"url":"https://www.microsoft.com/link","userCode":"123-ABC"})
    );
    for (key, value) in [
        ("verification_uri", json!("https://example.invalid")),
        ("user_code", json!("123\n")),
        ("expires_in", json!(3601)),
    ] {
        let mut invalid = data.clone();
        invalid[key] = value;
        assert!(login::device_challenge(&invalid).is_err());
    }
    let code = login::callback_code("GET /?code=abc%2Bdef&state=expected HTTP/1.1", "expected")
        .unwrap()
        .ok();
    assert_eq!(code.as_deref(), Some("abc+def"));
    for query in [
        "code=abc&state=unexpected",
        "code=abc&state=expected&state=expected",
        "code=abc&code=def&state=expected",
    ] {
        assert!(login::callback_code(&format!("GET /?{query} HTTP/1.1"), "expected").is_none());
    }
}

#[test]
fn refresh_classification_is_redacted() {
    use auth::Failure;
    for (status, error, expected) in [
        (400, "invalid_grant", Failure::Expired),
        (401, "login_required", Failure::Disabled),
        (400, "temporarily_unavailable", Failure::Offline),
        (429, "invalid_grant", Failure::Offline),
        (503, "server_error", Failure::Offline),
        (400, "bad", Failure::Invalid),
    ] {
        assert!(auth::classify(status, error) == expected);
        let response = json!({"error":error,"error_description":"opaque-details"});
        let result = auth::oauth_token(status, &response, "").err().unwrap();
        assert!(!result.refresh_error().contains("opaque"));
    }
}

#[test]
fn confirmed_expiry_persists_without_expiring_other_accounts_or_transient_errors() {
    let (_root, engine) = enabled();
    let account = |id, active| {
        let mut row = fixture(id, active);
        row["msa"] = json!({"token":"synthetic","refresh_token":"synthetic"});
        row
    };
    populate(
        &engine,
        json!([account(OWNER, true), account(GUEST, false)]),
    );
    let register = || {
        let refresh = Arc::new(refresh::Refresh::default());
        refresh.join(None).unwrap();
        engine
            .account_state()
            .unwrap()
            .refreshes
            .insert(OWNER.into(), refresh.clone());
        refresh
    };
    let stale = register();
    let current = register();
    engine.finish_refresh(OWNER, &stale, Err(auth::Failure::Expired));
    engine.finish_refresh(OWNER, &current, Err(auth::Failure::Offline));
    assert!(current.wait(None).is_err());
    assert!(
        !Store::load(&engine.data)
            .unwrap()
            .find(OWNER)
            .unwrap()
            .msa
            .refresh_token
            .is_empty()
    );
    assert!(
        !engine
            .account_state()
            .unwrap()
            .store
            .find(OWNER)
            .unwrap()
            .msa
            .refresh_token
            .is_empty()
    );
    let final_request = register();
    engine.finish_refresh(OWNER, &final_request, Err(auth::Failure::Expired));
    assert_eq!(final_request.wait(None).unwrap_err(), SIGN_IN_AGAIN);
    let saved = Store::load(&engine.data).unwrap();
    assert_eq!(saved.active_id(), OWNER);
    let row = saved.find(OWNER).unwrap();
    assert!(row.msa.token.is_empty() && row.msa.refresh_token.is_empty());
    assert_eq!(row.status("fixture", false), "Expired");
    assert_eq!(
        saved.find(GUEST).unwrap().status("fixture", false),
        "Signed In"
    );
}

#[test]
fn failed_refresh_publication_never_authenticates_an_uncommitted_account() {
    let (_root, engine) = enabled();
    let mut row = fixture(OWNER, true);
    row["msa"] = json!({"refresh_token":"old-fixture"});
    populate(&engine, json!([row]));
    let refresh = Arc::new(refresh::Refresh::default());
    refresh.join(None).unwrap();
    let mut next = {
        let mut state = engine.account_state().unwrap();
        state.refreshes.insert(OWNER.into(), refresh.clone());
        state.store.accounts[0].clone()
    };
    next.profile.name = "Changed".into();
    next.msa.refresh_token = "new-fixture".into();
    next.verified = true;
    populate(&engine, json!([fixture(GUEST, true)]));
    engine.finish_refresh(OWNER, &refresh, Ok(next));
    assert_eq!(refresh.wait(None).unwrap_err(), store::SAVE_ERROR);
    let state = engine.account_state().unwrap();
    let current = state.store.find(OWNER).unwrap();
    assert!(!current.verified);
    assert!(current.msa.refresh_token == "old-fixture");
    assert_eq!(current.profile.name, "Fixture");
    assert_eq!(current.status("fixture", false), "Refresh Failed");
    assert_eq!(Store::load(&engine.data).unwrap().active_id(), GUEST);
}

#[cfg(unix)]
#[test]
fn unusable_store_reports_expiry_save_failure() {
    let (_root, engine) = enabled();
    let mut row = fixture(OWNER, true);
    row["msa"] = json!({"refresh_token":"synthetic"});
    populate(&engine, json!([row]));
    let refresh = Arc::new(refresh::Refresh::default());
    refresh.join(None).unwrap();
    engine
        .account_state()
        .unwrap()
        .refreshes
        .insert(OWNER.into(), refresh.clone());
    fs::set_permissions(
        engine.data.join("accounts.json"),
        fs::Permissions::from_mode(0o644),
    )
    .unwrap();
    engine.finish_refresh(OWNER, &refresh, Err(auth::Failure::Expired));
    assert_eq!(refresh.wait(None).unwrap_err(), store::SAVE_ERROR);
    assert_eq!(
        engine
            .account_state()
            .unwrap()
            .store
            .find(OWNER)
            .unwrap()
            .status("fixture", false),
        "Expired"
    );
}

#[test]
fn launch_reports_a_shared_refresh_once_and_cancellation_leaves_its_owner_attached() {
    use std::time::Duration;
    let (_root, original) = enabled();
    let mut owner = fixture(OWNER, true);
    owner["msa"] = json!({"refresh_token":"synthetic"});
    populate(&original, json!([owner]));
    let instance = original.data.join("instances/Seed");
    fs::create_dir_all(instance.join(".minecraft")).unwrap();
    fs::write(
        instance.join("instance.cfg"),
        "InstanceType=OneSix\nname=Seed\n",
    )
    .unwrap();
    let (engine, events) = Engine::open(original.data.clone(), original.home.clone()).unwrap();
    let refresh = Arc::new(refresh::Refresh::default());
    refresh.join(Some("manual")).unwrap();
    engine
        .account_state()
        .unwrap()
        .refreshes
        .insert(OWNER.into(), refresh.clone());
    let (send, received) = std::sync::mpsc::channel();
    let pending = engine
        .queue_launch(
            crate::LaunchRequest {
                account_id: Some(OWNER.into()),
                ..crate::LaunchRequest::new("waiting", "Seed")
            },
            move |text, level| {
                let _ = send.send((text.to_owned(), level));
            },
        )
        .unwrap();
    assert_eq!(
        pending.recv_blocking().unwrap().unwrap(),
        crate::LaunchReceipt {
            launch_id: "waiting".into(),
            account_default_changed: false
        }
    );
    assert_eq!(
        received.recv_timeout(Duration::from_secs(1)).unwrap(),
        (
            "[Launcher] Refreshing the Microsoft account".into(),
            crate::LogLevel::Launcher
        )
    );
    engine.launch_cancel("waiting".to_owned()).unwrap();
    engine.finish_refresh(OWNER, &refresh, Err(auth::Failure::Timeout));
    assert_eq!(
        refresh.wait(Some("manual")).unwrap_err(),
        auth::Failure::Timeout.refresh_error()
    );
    assert!(
        matches!(events.recv_blocking().unwrap(), crate::Event::Launch(event)
        if event.state == crate::LaunchState::progress("Refreshing the Microsoft account".into(), 0, -1))
    );
    assert!(
        matches!(events.recv_blocking().unwrap(), crate::Event::Launch(event)
        if event.state == crate::LaunchState::aborted())
    );
    assert!(received.try_recv().is_err());
    assert!(events.try_recv().is_err());

    engine.accounts_select("").unwrap();
    let refresh = Arc::new(refresh::Refresh::default());
    refresh.join(Some("manual")).unwrap();
    engine
        .account_state()
        .unwrap()
        .refreshes
        .insert(OWNER.into(), refresh.clone());
    let mut request = crate::LaunchRequest::new("remembered", "Seed");
    request.chosen_profile_id = Some(OWNER.into());
    request.remember_account = true;
    assert_eq!(
        engine.launch_start(request).unwrap(),
        crate::LaunchReceipt {
            launch_id: "remembered".into(),
            account_default_changed: true,
        }
    );
    assert_eq!(Store::load(&engine.data).unwrap().active_id(), OWNER);
    engine.launch_cancel("remembered".into()).unwrap();
    engine.finish_refresh(OWNER, &refresh, Err(auth::Failure::Timeout));
    engine.stop_launches();
}

#[test]
fn cancelling_one_launch_detaches_without_aborting_the_shared_refresh() {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;
    let refresh = Arc::new(refresh::Refresh::default());
    refresh.join(Some("manual")).unwrap();
    refresh.join(None).unwrap();
    let cancelled = AtomicBool::new(false);
    let (started, ready) = std::sync::mpsc::sync_channel(1);
    let (sent, received) = std::sync::mpsc::channel();
    std::thread::scope(|scope| {
        scope.spawn(|| {
            let result = refresh.wait_until(None, &|| {
                let _ = started.try_send(());
                cancelled.load(Ordering::Acquire)
            });
            sent.send(result).unwrap();
        });
        ready.recv_timeout(Duration::from_secs(1)).unwrap();
        cancelled.store(true, Ordering::Release);
        assert_eq!(
            received
                .recv_timeout(Duration::from_secs(1))
                .unwrap()
                .unwrap_err(),
            "Account refresh cancelled."
        );
    });
    let (_root, engine) = enabled();
    let mut row = fixture(OWNER, true);
    row["msa"] = json!({"refresh_token":"synthetic"});
    populate(&engine, json!([row]));
    engine
        .account_state()
        .unwrap()
        .refreshes
        .insert(OWNER.into(), refresh.clone());
    engine.finish_refresh(OWNER, &refresh, Err(auth::Failure::Timeout));
    assert_eq!(
        refresh.wait(Some("manual")).unwrap_err(),
        auth::Failure::Timeout.refresh_error()
    );
}

#[test]
fn queued_login_cancels_before_registration_and_allows_retry() {
    let (_root, engine) = enabled();
    let pause = engine.accounts.queue_pause.lock().unwrap();
    let login = login_request("first");
    let waiting = engine.queue_login(login.clone()).unwrap();
    assert!(engine.queue_login(login.clone()).is_err());
    let cancelled = engine.queue_cancel_login(&login.login_id).unwrap();
    assert!(cancelled.recv_blocking().unwrap().unwrap().login.is_none());
    let retry = engine
        .queue_login(LoginRequest {
            account_id: Some("invalid".into()),
            ..login_request("second")
        })
        .unwrap();
    drop(pause);
    assert_eq!(
        waiting.recv_blocking().unwrap().unwrap_err(),
        login::CANCELLED
    );
    assert!(
        retry
            .recv_blocking()
            .unwrap()
            .unwrap_err()
            .contains("Specify the saved Microsoft account ID")
    );
    assert!(engine.accounts.queued.lock().unwrap().is_empty());
    assert!(engine.account_state().unwrap().used_login_ids.is_empty());
}

#[test]
fn queued_refresh_cancellation_is_targeted_and_never_starts_late() {
    let (_root, engine) = enabled();
    populate(&engine, json!([fixture(OWNER, true)]));
    let pause = engine.accounts.queue_pause.lock().unwrap();
    let params = refresh_request(OWNER, "first");
    let first = engine.queue_refresh(params.clone()).unwrap();
    assert!(engine.queue_refresh(params.clone()).is_err());
    assert!(
        engine
            .accounts_cancel_refresh(refresh_request(GUEST, "first"))
            .is_err()
    );
    let cancelled = engine.queue_cancel_refresh(params.clone()).unwrap();
    assert_eq!(
        cancelled.recv_blocking().unwrap().unwrap().accounts[0]
            .status
            .as_deref()
            .unwrap(),
        "Expired"
    );
    let retry = engine.queue_refresh(params).unwrap();
    drop(pause);
    assert_eq!(
        first.recv_blocking().unwrap().unwrap_err(),
        "Account refresh cancelled."
    );
    assert_eq!(retry.recv_blocking().unwrap().unwrap_err(), SIGN_IN_AGAIN);
    assert!(engine.accounts.queued.lock().unwrap().is_empty());
    assert!(engine.account_state().unwrap().refreshes.is_empty());
}

#[test]
fn shutdown_clears_queued_account_requests_and_wakes_refresh_waiters() {
    let (_root, engine) = enabled();
    let active = Arc::new(refresh::Refresh::default());
    active.join(Some("active")).unwrap();
    engine
        .account_state()
        .unwrap()
        .refreshes
        .insert(OWNER.into(), active.clone());
    let pause = engine.accounts.queue_pause.lock().unwrap();
    let login = engine.queue_login(login_request("queued")).unwrap();
    let refresh = engine
        .queue_refresh(refresh_request(OWNER, "queued"))
        .unwrap();
    engine.shutdown();
    assert!(engine.accounts.queued.lock().unwrap().is_empty());
    assert!(engine.queue_login(login_request("new")).is_err());
    assert_eq!(
        active.wait(Some("active")).unwrap_err(),
        "Account refresh cancelled."
    );
    drop(pause);
    assert!(login.recv_blocking().unwrap().is_err());
    assert!(refresh.recv_blocking().unwrap().is_err());
    assert!(engine.account_state().unwrap().login.is_none());
}

#[test]
fn local_account_edits_commit_in_submission_order_even_if_replies_are_dropped() {
    let (_root, engine) = enabled();
    populate(
        &engine,
        json!([fixture(OWNER, true), fixture(GUEST, false)]),
    );
    let pause = engine.accounts.queue_pause.lock().unwrap();
    let select = |id: &str| {
        engine
            .queue_account_edit(AccountEdit::Select(id.into()))
            .unwrap()
    };
    let first = select(GUEST);
    drop(select(""));
    let third = select(OWNER);
    let last = select(GUEST);
    assert_eq!(engine.accounts.edits.lock().unwrap().pending.len(), 4);
    drop(pause);
    assert_eq!(first.recv_blocking().unwrap().unwrap().active_id, GUEST);
    assert_eq!(third.recv_blocking().unwrap().unwrap().active_id, OWNER);
    assert_eq!(last.recv_blocking().unwrap().unwrap().active_id, GUEST);
    assert_eq!(Store::load(&engine.data).unwrap().active_id(), GUEST);
}

#[test]
fn shutdown_drains_local_account_edits_and_invalid_requests_cannot_overwrite_saved_rows() {
    let (_root, engine) = enabled();
    let mut owner = fixture(OWNER, true);
    owner["msa"] = json!({"refresh_token":"synthetic"});
    populate(&engine, json!([owner, fixture(GUEST, false)]));
    let pause = engine.accounts.queue_pause.lock().unwrap();
    let offline = offline_uuid("Fixture_Offline");
    let add = engine
        .queue_account_edit(AccountEdit::AddOffline("Fixture_Offline".into()))
        .unwrap();
    let duplicate = engine
        .queue_account_edit(AccountEdit::AddOffline("Fixture_Offline".into()))
        .unwrap();
    let select = engine
        .queue_account_edit(AccountEdit::Select(offline.clone()))
        .unwrap();
    let moved = engine
        .queue_account_edit(AccountEdit::Move {
            account_id: offline.clone(),
            target_id: OWNER.into(),
        })
        .unwrap();
    let removed = engine
        .queue_account_edit(AccountEdit::Remove(GUEST.into()))
        .unwrap();
    let stale = engine
        .queue_account_edit(AccountEdit::Select(GUEST.into()))
        .unwrap();
    let invalid = engine
        .queue_account_edit(AccountEdit::Move {
            account_id: OWNER.into(),
            target_id: GUEST.into(),
        })
        .unwrap();
    let login = engine
        .queue_login(login_request("cancelled-on-quit"))
        .unwrap();
    engine.shutdown();
    assert!(
        engine
            .queue_account_edit(AccountEdit::Select(OWNER.into()))
            .is_err()
    );
    assert!(engine.accounts.edits.lock().unwrap().pending.is_empty());
    assert_eq!(add.try_recv().unwrap().unwrap().accounts[2].id, offline);
    assert!(duplicate.try_recv().unwrap().is_err());
    assert_eq!(select.try_recv().unwrap().unwrap().active_id, offline);
    assert_eq!(moved.try_recv().unwrap().unwrap().accounts[0].id, offline);
    assert_eq!(removed.try_recv().unwrap().unwrap().accounts.len(), 2);
    assert_eq!(stale.try_recv().unwrap().unwrap_err(), UNKNOWN);
    assert_eq!(invalid.try_recv().unwrap().unwrap_err(), UNKNOWN);
    let saved = Store::load(&engine.data).unwrap();
    assert_eq!(saved.active_id(), offline);
    assert_eq!(saved.accounts[0].id(), offline);
    assert_eq!(saved.accounts[1].id(), OWNER);
    drop(pause);
    assert!(login.recv_blocking().unwrap().is_err());
    assert!(engine.account_state().unwrap().login.is_none());
}

#[test]
fn remember_launch_rechecks_current_default_eligibility_and_cancellation() {
    let (_root, engine) = enabled();
    let mut owner = fixture(OWNER, false);
    owner["msa"] = json!({"refresh_token":"synthetic"});
    populate(&engine, json!([owner, fixture(GUEST, false)]));
    let offline = engine.accounts_add_offline("Fixture_Offline").unwrap();
    let offline = &offline.accounts[2].id;
    let stale = "The launch account preferences have changed. Launch the instance again.";
    assert_eq!(
        engine.remember_launch_account(OWNER, &|| true).unwrap_err(),
        "Aborted"
    );
    assert_eq!(
        engine
            .remember_launch_account(GUEST, &|| false)
            .unwrap_err(),
        stale
    );
    assert_eq!(
        engine
            .remember_launch_account("missing", &|| false)
            .unwrap_err(),
        stale
    );
    assert!(Store::load(&engine.data).unwrap().active_id().is_empty());

    let first = engine.account_snapshot().unwrap();
    let selected = engine.accounts_select(OWNER).unwrap();
    assert!(selected.sequence > first.sequence);
    assert_eq!(
        engine
            .remember_launch_account(offline, &|| false)
            .unwrap_err(),
        stale
    );
    assert_eq!(Store::load(&engine.data).unwrap().active_id(), OWNER);
    engine.accounts_select("").unwrap();
    engine.remember_launch_account(offline, &|| false).unwrap();
    assert_eq!(Store::load(&engine.data).unwrap().active_id(), *offline);

    engine.accounts_select("").unwrap();
    engine.remember_launch_account(OWNER, &|| false).unwrap();
    assert_eq!(Store::load(&engine.data).unwrap().active_id(), OWNER);
    engine.accounts_remove(OWNER).unwrap();
    assert_eq!(
        engine
            .remember_launch_account(offline, &|| false)
            .unwrap_err(),
        stale
    );
    engine.shutdown();
    assert_eq!(
        engine
            .remember_launch_account(offline, &|| false)
            .unwrap_err(),
        "Aborted"
    );
    assert!(Store::load(&engine.data).unwrap().active_id().is_empty());
}

#[test]
fn concurrent_remember_requests_only_commit_one_default() {
    let (_root, engine) = enabled();
    let mut owner = fixture(OWNER, false);
    owner["msa"] = json!({"refresh_token":"synthetic"});
    populate(&engine, json!([owner]));
    let offline = engine.accounts_add_offline("Fixture_Offline").unwrap();
    let offline = &offline.accounts[1].id;
    let barrier = std::sync::Barrier::new(2);
    let results = std::thread::scope(|scope| {
        let choose = |id: &str| {
            barrier.wait();
            engine.remember_launch_account(id, &|| false)
        };
        let first = scope.spawn(move || choose(OWNER));
        let second = scope.spawn(move || choose(offline));
        [first.join().unwrap(), second.join().unwrap()]
    });
    assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 1);
    let expected = if results[0].is_ok() { OWNER } else { offline };
    assert_eq!(Store::load(&engine.data).unwrap().active_id(), expected);
}

#[cfg(unix)]
#[test]
fn account_store_refuses_external_changes_and_updates_revision_after_each_commit() {
    for change in ["new", "replaced", "deleted", "rewritten"] {
        let (_root, engine) = enabled();
        let path = engine.data.join("accounts.json");
        if change == "new" {
            let mut missing = Store::load(&engine.data).unwrap();
            populate(&engine, json!([fixture(OWNER, true)]));
            let external = fs::read(&path).unwrap();
            assert_eq!(missing.save(&engine.data).unwrap_err(), store::SAVE_ERROR);
            assert_eq!(fs::read(&path).unwrap(), external);
            continue;
        }
        populate(
            &engine,
            json!([fixture(OWNER, true), fixture(GUEST, false)]),
        );
        engine.accounts_select(GUEST).unwrap();
        engine.accounts_select(OWNER).unwrap();
        let original = fs::read(&path).unwrap();
        match change {
            "replaced" => {
                fs::rename(&path, engine.data.join("previous")).unwrap();
                fs::write(&path, &original).unwrap();
                fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
            }
            "deleted" => fs::remove_file(&path).unwrap(),
            "rewritten" => populate(&engine, json!([fixture(OWNER, true)])),
            _ => unreachable!(),
        }
        let external = fs::read(&path).ok();
        assert_eq!(
            engine.accounts_select(GUEST).unwrap_err(),
            store::SAVE_ERROR
        );
        assert_eq!(fs::read(&path).ok(), external);
        assert_eq!(engine.account_snapshot().unwrap().active_id, OWNER);
    }
}

#[test]
fn account_snapshots_are_monotone_across_reads_and_queued_commits() {
    let (_root, engine) = enabled();
    populate(&engine, json!([fixture(OWNER, false)]));
    let first = engine.account_snapshot().unwrap();
    let select = engine
        .queue_account_edit(AccountEdit::Select(OWNER.into()))
        .unwrap();
    let clear = engine
        .queue_account_edit(AccountEdit::Select("".into()))
        .unwrap();
    let cleared = clear.recv_blocking().unwrap().unwrap();
    let selected = select.recv_blocking().unwrap().unwrap();
    let final_snapshot = engine.account_snapshot().unwrap();
    assert!(first.sequence < selected.sequence);
    assert!(selected.sequence < cleared.sequence);
    assert!(cleared.sequence < final_snapshot.sequence);
    assert_eq!(selected.active_id, OWNER);
    assert!(cleared.active_id.is_empty());
}

#[test]
fn explicit_offline_launch_reuses_only_an_eligible_cached_owner() {
    let (_root, engine) = enabled();
    let mut owner = fixture(OWNER, true);
    owner["msa"] = json!({"refresh_token":"synthetic"});
    populate(&engine, json!([owner]));
    let mut config = engine.global().unwrap();
    config.insert("ProxyType".into(), "HTTP".into());
    config.insert("ProxyAddr".into(), "invalid host".into());
    write_config(&engine.data.join("sheeplauncher.cfg"), &config).unwrap();
    assert!(engine.http().is_err());
    let cancelled = std::cell::Cell::new(0);
    for failure in [auth::Failure::Offline, auth::Failure::Timeout] {
        engine.account_state().unwrap().store.accounts[0].failure = Some(failure);
        cancelled.set(0);
        let player = engine
            .launch_account(
                AccountSelection::Inherited(OWNER, 0),
                true,
                &|| {
                    cancelled.set(cancelled.get() + 1);
                    cancelled.get() > 1
                },
                &|| {},
            )
            .ok()
            .unwrap();
        assert_eq!(cancelled.get(), 1);
        assert!(player.network_offline && player.offline);
        assert_eq!(player.access_token, "0");
        assert!(player.client_id.is_empty() && player.xuid.is_empty());
    }
    engine.account_state().unwrap().store.accounts[0].entitlement = None;
    assert!(
        engine
            .launch_account(
                AccountSelection::Inherited(OWNER, 0),
                true,
                &|| false,
                &|| {}
            )
            .is_err()
    );
    let mut state = engine.account_state().unwrap();
    state.store.accounts[0].msa.refresh_token.clear();
    drop(state);
    assert!(
        engine
            .launch_account(
                AccountSelection::Inherited(OWNER, 0),
                true,
                &|| false,
                &|| {}
            )
            .is_err()
    );
}

pub(super) fn blocked_request(agent: &ureq::Agent, cancel: impl FnOnce()) {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::time::Duration;
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    server.set_nonblocking(true).unwrap();
    let url = format!("http://{}/fixture", server.local_addr().unwrap());
    let (ready, started) = std::sync::mpsc::sync_channel(1);
    std::thread::scope(|scope| {
        let worker = scope.spawn(|| {
            let mut response = agent
                .get(&url)
                .config()
                .timeout_global(Some(Duration::from_secs(3)))
                .build()
                .call()
                .unwrap();
            ready.send(()).unwrap();
            response.body_mut().read_to_vec()
        });
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        let mut stream = loop {
            match server.accept() {
                Ok((stream, _)) => break stream,
                Err(error)
                    if error.kind() == std::io::ErrorKind::WouldBlock
                        && std::time::Instant::now() < deadline =>
                {
                    std::thread::sleep(Duration::from_millis(1));
                }
                Err(error) => panic!("Fixture request did not arrive: {error}"),
            }
        };
        stream.set_nonblocking(false).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(1)))
            .unwrap();
        let mut data = [0; 4096];
        let size = stream.read(&mut data).unwrap();
        assert!(data[..size].starts_with(b"GET /fixture "));
        stream
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 4096\r\n\r\npartial")
            .unwrap();
        started.recv_timeout(Duration::from_secs(1)).unwrap();
        cancel();
        assert_eq!(stream.read(&mut data).unwrap(), 0);
        assert!(worker.join().unwrap().is_err());
    });
}

#[test]
fn sole_manual_refresh_cancellation_interrupts_its_transport() {
    let (_root, engine) = enabled();
    let mut row = fixture(OWNER, true);
    row["msa"] = json!({"refresh_token":"synthetic"});
    populate(&engine, json!([row]));
    let refresh = Arc::new(refresh::Refresh::default());
    let agent = engine.http().unwrap();
    refresh.join(Some("request")).unwrap();
    assert!(refresh.attach(&agent).is_ok());
    engine
        .account_state()
        .unwrap()
        .refreshes
        .insert(OWNER.into(), refresh.clone());
    blocked_request(&agent, || {
        engine
            .accounts_cancel_refresh(refresh_request(OWNER, "request"))
            .unwrap();
    });
    assert!(!refresh.attached());
    assert!(engine.account_state().unwrap().refreshes.is_empty());
}

#[test]
fn switched_default_detaches_inherited_launch_but_preserves_shared_refresh() {
    let (_root, engine) = enabled();
    let mut owner = fixture(OWNER, true);
    owner["msa"] = json!({"refresh_token":"synthetic"});
    populate(&engine, json!([owner, fixture(GUEST, false)]));
    let refresh = Arc::new(refresh::Refresh::default());
    refresh.join(Some("manual")).unwrap();
    engine
        .account_state()
        .unwrap()
        .refreshes
        .insert(OWNER.into(), refresh.clone());
    let ticks = std::cell::Cell::new(0);
    let error = engine
        .launch_account(
            AccountSelection::Inherited(OWNER, 0),
            false,
            &|| {
                ticks.set(ticks.get() + 1);
                if ticks.get() == 2 {
                    engine.accounts_select(GUEST).unwrap();
                }
                ticks.get() > 3
            },
            &|| {},
        )
        .err()
        .unwrap();
    assert!(
        error
            .message
            .contains("active Minecraft account has changed")
    );
    assert!(error.recovery.is_none());
    assert!(
        engine
            .account_state()
            .unwrap()
            .refreshes
            .contains_key(OWNER)
    );
    let cancelled = engine
        .accounts_cancel_refresh(refresh_request(OWNER, "manual"))
        .unwrap();
    assert_eq!(cancelled.accounts[0].status.as_deref(), Some("Refreshing"));
    engine.finish_refresh(OWNER, &refresh, Err(auth::Failure::Expired));
    let stale = engine
        .launch_account(
            AccountSelection::Inherited(OWNER, 0),
            false,
            &|| false,
            &|| {},
        )
        .err()
        .unwrap();
    assert_eq!(stale.message, error.message);
    assert!(stale.recovery.is_none());
    let pinned = engine
        .launch_account(AccountSelection::Pinned(OWNER), false, &|| false, &|| {})
        .err()
        .unwrap();
    assert_eq!(
        pinned.recovery,
        Some(crate::AccountRecovery::Reauthenticate {
            account_id: OWNER.to_owned()
        })
    );
    assert_eq!(engine.account_snapshot().unwrap().active_id, GUEST);
}

#[test]
fn changing_the_default_back_does_not_revive_an_interrupted_launch() {
    let (_root, engine) = enabled();
    let mut owner = fixture(OWNER, true);
    owner["msa"] = json!({"refresh_token":"synthetic"});
    populate(&engine, json!([owner, fixture(GUEST, false)]));
    let (_, revision) = engine.launch_account_snapshot().unwrap();
    engine.accounts_select(OWNER).unwrap();
    assert_eq!(engine.launch_account_snapshot().unwrap().1, revision);
    let refresh = Arc::new(refresh::Refresh::default());
    refresh.join(Some("manual")).unwrap();
    engine
        .account_state()
        .unwrap()
        .refreshes
        .insert(OWNER.into(), refresh.clone());
    let polls = std::cell::Cell::new(0);
    let error = engine
        .launch_account(
            AccountSelection::Inherited(OWNER, revision),
            false,
            &|| {
                polls.set(polls.get() + 1);
                if polls.get() == 2 {
                    engine.accounts_select(GUEST).unwrap();
                    engine.accounts_select(OWNER).unwrap();
                }
                polls.get() > 3
            },
            &|| {},
        )
        .err()
        .unwrap();
    assert!(
        error
            .message
            .contains("active Minecraft account has changed")
    );
    assert!(error.recovery.is_none());
    assert_eq!(engine.account_snapshot().unwrap().active_id, OWNER);
    assert_ne!(engine.launch_account_snapshot().unwrap().1, revision);
    engine.finish_refresh(OWNER, &refresh, Err(auth::Failure::Expired));
    assert!(refresh.wait(Some("manual")).is_err());
}

#[test]
fn pinned_launch_remains_bound_across_default_change_and_refresh() {
    let (_root, engine) = enabled();
    let mut owner = fixture(OWNER, true);
    owner["msa"] = json!({"refresh_token":"synthetic"});
    populate(&engine, json!([owner, fixture(GUEST, false)]));
    let refresh = Arc::new(refresh::Refresh::default());
    refresh.join(Some("manual")).unwrap();
    let mut updated = {
        let mut state = engine.account_state().unwrap();
        state.refreshes.insert(OWNER.into(), refresh.clone());
        state.store.find(OWNER).unwrap().clone()
    };
    updated.verified = true;
    updated.ygg.token = "synthetic-game".into();
    updated.ygg.exp = Some(time::OffsetDateTime::now_utc().unix_timestamp() + 86400);
    let ticks = std::cell::Cell::new(0);
    let player = engine
        .launch_account(
            AccountSelection::Pinned(OWNER),
            false,
            &|| {
                ticks.set(ticks.get() + 1);
                if ticks.get() == 2 {
                    engine.accounts_select(GUEST).unwrap();
                    engine.finish_refresh(OWNER, &refresh, Ok(updated.clone()));
                }
                ticks.get() > 3
            },
            &|| {},
        )
        .ok()
        .unwrap();
    assert_eq!(player.id, OWNER);
    assert_eq!(player.user_type, "msa");
    assert_eq!(player.access_token, "synthetic-game");
    assert!(refresh.wait(Some("manual")).is_ok());
    assert_eq!(engine.account_snapshot().unwrap().active_id, GUEST);
}

#[cfg(windows)]
#[test]
fn windows_first_save_validates_inherited_permissions_before_publication() {
    let root = tempfile::tempdir().unwrap();
    let mut store = Store::load(root.path()).unwrap();
    store.save(root.path()).unwrap();
    assert!(Store::load(root.path()).unwrap().accounts.is_empty());

    let shared = tempfile::tempdir().unwrap();
    let result = std::process::Command::new("icacls.exe")
        .arg(shared.path())
        .args(["/grant", "*S-1-1-0:(OI)(CI)R"])
        .output()
        .unwrap();
    assert!(result.status.success());
    let mut store = Store::load(shared.path()).unwrap();
    assert!(store.save(shared.path()).is_err());
    assert_eq!(fs::read_dir(shared.path()).unwrap().count(), 0);
}
