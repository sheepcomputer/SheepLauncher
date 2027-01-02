use super::*;
use std::time::Duration;

const ID: &str = "2147483647";
const INVALID: &str = "Invalid ATLauncher pack fixture.";

pub(super) fn sort_catalog(engine: &Engine, request: &PackQuery) -> Reply<Option<Value>> {
    if !matches!(request, PackQuery::Search { query, .. } if query == "Wool Sort Fixture") {
        return Ok(None);
    }
    check_guest(engine)?;
    Ok(Some(json!([
        {"id":2147483646,"name":"Wool Sort Fixture Preview","position":1,"type":"public",
            "versions":[{"version":"1","minecraft":"1.20-pre1"},{"version":"2","minecraft":"1.21"}]},
        {"id":2147483645,"name":"Wool Sort Fixture Release","position":2,"type":"public",
            "versions":[{"version":"1","minecraft":"1.20"}]},
        {"id":2147483644,"name":"Wool Sort Fixture Patch","position":3,"type":"public",
            "versions":[{"version":"1","minecraft":"1.20.1"}]}
    ])))
}

pub(super) struct Fixture<'a> {
    engine: &'a Engine,
    port: u16,
}

pub(super) fn for_request<'a>(
    engine: &'a Engine,
    project_id: &str,
) -> Result<Option<Fixture<'a>>, String> {
    for_match(
        engine,
        project_id == ID,
        std::env::var_os("SHEEP_ATL_PACK_MOCK_PORT"),
    )
}

pub(super) fn for_catalog<'a>(
    engine: &'a Engine,
    request: &PackQuery,
) -> Result<Option<Fixture<'a>>, String> {
    let matches = matches_fixture(request);
    for_match(
        engine,
        matches,
        std::env::var_os("SHEEP_ATL_PACK_MOCK_PORT"),
    )
}

fn matches_fixture(request: &PackQuery) -> bool {
    match request {
        PackQuery::Project(id) => id == ID,
        PackQuery::Search { query, .. } => query.trim() == "#2147483647",
    }
}

fn for_match(
    engine: &Engine,
    matches: bool,
    port: Option<std::ffi::OsString>,
) -> Result<Option<Fixture<'_>>, String> {
    let Some(port) = port.filter(|_| matches) else {
        return Ok(None);
    };
    check_guest(engine)?;
    let port = port
        .to_str()
        .and_then(|value| value.parse::<u16>().ok())
        .filter(|port| *port >= 1024)
        .ok_or(INVALID)?;
    Ok(Some(Fixture { engine, port }))
}

fn check_guest(engine: &Engine) -> Reply<()> {
    let root = engine.home.join("SheepQA");
    if engine.data != root.join("sheep")
        || root.is_symlink()
        || engine.data.is_symlink()
        || !root
            .join(".guest-only")
            .symlink_metadata()
            .is_ok_and(|meta| meta.is_file())
    {
        return Err(INVALID.into());
    }
    Ok(())
}

#[test]
fn fixture_requires_an_explicit_port_project_and_regular_guest_marker() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().canonicalize().unwrap();
    let marker = home.join("SheepQA/.guest-only");
    let (engine, _) = Engine::open(home.join("SheepQA/sheep"), home.clone()).unwrap();
    let matches = matches_fixture(&PackQuery::Search {
        query: "#2147483647".into(),
        sort: "popularity".into(),
        offset: 0,
    });
    let port = || Some("8123".into());
    assert!(for_match(&engine, matches, None).unwrap().is_none());
    assert!(for_match(&engine, matches, port()).is_err());
    crate::platform_fs::symlink(&home, &marker).unwrap();
    assert!(for_match(&engine, matches, port()).is_err());
    fs::remove_file(&marker).unwrap();
    fs::write(&marker, b"").unwrap();
    assert!(for_match(&engine, matches, Some("1023".into())).is_err());
    assert!(
        for_match(
            &engine,
            matches_fixture(&PackQuery::Project("12".into())),
            port()
        )
        .unwrap()
        .is_none()
    );
    assert!(for_match(&engine, matches, port()).unwrap().is_some());
    assert!(
        for_match(
            &engine,
            matches_fixture(&PackQuery::Project(ID.into())),
            port()
        )
        .unwrap()
        .is_some()
    );
    let (other, _) = Engine::open(home.join("other"), home).unwrap();
    assert!(for_match(&other, matches, port()).is_err());
}

#[test]
fn fixture_downloads_only_fixed_paths_and_rejects_redirects_and_wrong_hashes() {
    use std::{
        io::{BufRead, BufReader},
        net::TcpListener,
    };
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().canonicalize().unwrap();
    let (engine, _) = Engine::open(home.join("SheepQA/sheep"), home.clone()).unwrap();
    fs::write(home.join("SheepQA/.guest-only"), b"").unwrap();
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = server.local_addr().unwrap().port().to_string();
    let fixture = for_match(
        &engine,
        matches_fixture(&PackQuery::Project(ID.into())),
        Some(port.into()),
    )
    .unwrap()
    .unwrap();
    let hash = hex::encode(md5::Md5::digest(b"selected"));
    let url = Url::parse("https://example.invalid/selected.jar").unwrap();
    assert!(fixture.download(&url, "", None).is_err());
    assert!(
        fixture
            .download(
                &Url::parse("https://example.invalid/other.jar").unwrap(),
                &hash,
                None
            )
            .is_err()
    );
    let thread = std::thread::spawn(move || {
        for response in [
            "200 OK\r\nContent-Length: 8\r\nConnection: close\r\n\r\nselected",
            "200 OK\r\nContent-Length: 8\r\nConnection: close\r\n\r\nmodified",
            "302 Found\r\nLocation: /other.jar\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        ] {
            let (mut stream, _) = server.accept().unwrap();
            let mut reader = BufReader::new(&stream);
            let mut request = String::new();
            reader.read_line(&mut request).unwrap();
            assert_eq!(request, "GET /selected.jar HTTP/1.1\r\n");
            for line in reader.lines() {
                if line.unwrap().is_empty() {
                    break;
                }
            }
            write!(stream, "HTTP/1.1 {response}").unwrap();
        }
    });
    let file = fixture.download(&url, &hash, None).unwrap();
    assert_eq!(fs::read(file.path()).unwrap(), b"selected");
    assert!(fixture.download(&url, &hash, None).is_err());
    assert!(fixture.download(&url, &hash, None).is_err());
    thread.join().unwrap();
}

impl Fixture<'_> {
    fn fetch(
        &self,
        path: &str,
        hash: &str,
        folder: Option<&Path>,
        limit: u64,
    ) -> Result<NamedTempFile, String> {
        let agent = ureq::Agent::config_builder()
            .proxy(None)
            .max_redirects(0)
            .timeout_global(Some(Duration::from_secs(30)))
            .build()
            .new_agent();
        files::interruptible(&agent, &|| self.engine.stopping(), |stop| {
            let response = agent
                .get(format!("http://127.0.0.1:{}{path}", self.port))
                .call()
                .map_err(|_| INVALID)?;
            if !response.status().is_success() {
                return Err(INVALID.into());
            }
            stage_download(
                PackRequest::File,
                response.into_body().into_reader(),
                hash,
                limit,
                folder,
                stop,
            )
        })
    }

    pub(super) fn json(&self, url: &str) -> Reply<Value> {
        let path = match url {
            CATALOG => "/packsnew.json",
            "https://download.nodecdn.net/containers/atl/packs/FixturePack/versions/1.0/Configs.json" => {
                "/Configs.json"
            }
            _ => return Err(INVALID.into()),
        };
        let file = self.fetch(path, "", None, 32 * 1024 * 1024)?;
        let data: Value =
            serde_json::from_reader(fs::File::open(file.path()).map_err(|_| INVALID)?)
                .map_err(|_| INVALID)?;
        if path == "/packsnew.json" {
            let rows = data
                .as_array()
                .filter(|rows| rows.len() == 1)
                .ok_or(INVALID)?;
            let pack = Pack::read(&rows[0]).ok_or(INVALID)?;
            if pack.id != ID || pack.name != "Fixture Pack" || pack.versions != [("1.0", "1.20.1")]
            {
                return Err(INVALID.into());
            }
        } else if data["noConfigs"] != true
            || !array(&data["libraries"]).is_empty()
            || data.get("loader").is_some()
            || data["minecraft"] != "1.20.1"
        {
            return Err(INVALID.into());
        }
        Ok(data)
    }

    pub(super) fn download(
        &self,
        url: &Url,
        hash: &str,
        folder: Option<&Path>,
    ) -> Result<NamedTempFile, String> {
        let path = match url.as_str() {
            "https://example.invalid/bundle.zip" => "/bundle.zip",
            "https://example.invalid/member.zip" => "/member.zip",
            "https://example.invalid/selected.jar" => "/selected.jar",
            _ => return Err(INVALID.into()),
        };
        if hash.len() != 32 {
            return Err(INVALID.into());
        }
        self.fetch(path, hash, folder, MAX_FILE)
    }
}
