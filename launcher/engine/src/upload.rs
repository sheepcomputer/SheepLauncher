use crate::platform_fs::Snapshot;
use crate::{
    Engine, Reply,
    content::{FileSelection, SCREENSHOT_UPLOAD_LIMIT, regular, revision, screenshot},
    library::{read_file, safe_game},
};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    borrow::Cow,
    collections::HashSet,
    net::IpAddr,
    path::Path,
    sync::{
        LazyLock,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use url::{Position, Url};

const CHANGED: &str = "The selected files or upload service changed. Review the selection again.";
const BAD: &str = "The upload service did not return a valid hosted link.";

pub enum UploadRequest {
    Console {
        instance: String,
        snapshot: String,
    },
    ArchivedLog {
        instance: String,
        name: String,
        revision: String,
    },
    LauncherLog {
        name: String,
        revision: String,
    },
    Screenshots {
        instance: String,
        files: Vec<FileSelection>,
    },
}

pub struct UploadPlan {
    request: UploadRequest,
    revision: String,
    host: String,
    count: usize,
}

impl UploadPlan {
    pub fn screenshots(&self) -> Option<&[FileSelection]> {
        match &self.request {
            UploadRequest::Screenshots { files, .. } => Some(files),
            _ => None,
        }
    }

    pub fn host(&self) -> &str {
        &self.host
    }

    pub fn count(&self) -> usize {
        self.count
    }
}

#[derive(Debug)]
pub enum UploadResult {
    Complete(String),
    Partial(Vec<String>),
}

struct ResolvedUpload {
    destination: Destination,
    files: Vec<(String, Vec<u8>)>,
    revision: String,
    launch: Option<String>,
}

struct Destination {
    base: Url,
    endpoint: Url,
    screenshots: bool,
    loopback: bool,
    client_id: &'static str,
}

fn loopback(url: &Url) -> bool {
    url.host_str()
        .and_then(|s| s.trim_matches(['[', ']']).parse::<IpAddr>().ok())
        .is_some_and(|ip| ip.is_loopback())
}

fn valid_destination(url: &Url) -> bool {
    url.has_host()
        && url.username().is_empty()
        && url.password().is_none()
        && url.query().is_none()
        && url.fragment().is_none()
        && (url.scheme() == "https" || (url.scheme() == "http" && loopback(url)))
}

impl Destination {
    fn new(engine: &Engine, screenshots: bool) -> Result<Self, String> {
        let global = engine.effective_global()?;
        let custom = global["PastebinCustomAPIBase"].trim();
        let text = if screenshots {
            "https://api.imgur.com/3/"
        } else if custom.is_empty() {
            "https://api.mclo.gs"
        } else {
            custom
        };
        let mut base = Url::parse(text)
            .map_err(|_| "Configure a supported upload service before uploading.")?;
        #[cfg(feature = "qa-fixtures")]
        if let Ok(mock) = std::env::var("SHEEP_UPLOAD_MOCK_BASE") {
            base = Url::parse(&mock)
                .ok()
                .filter(loopback)
                .ok_or("Configure a supported upload service before uploading.")?;
        }
        if !valid_destination(&base) {
            return Err("Configure a supported upload service before uploading.".into());
        }
        let loopback = loopback(&base);
        let client_id = if screenshots && !loopback {
            option_env!("SHEEP_IMGUR_CLIENT_ID").unwrap_or_default()
        } else {
            ""
        };
        if screenshots && !loopback && client_id.is_empty() {
            return Err("Screenshot uploads are unavailable.".into());
        }
        if !base.path().ends_with('/') {
            base.set_path(&format!("{}/", base.path()));
        }
        let endpoint = base
            .join(if screenshots { "image" } else { "1/log" })
            .map_err(|_| BAD)?;
        Ok(Self {
            base,
            endpoint,
            screenshots,
            loopback,
            client_id,
        })
    }

    fn link(&self, text: &str) -> bool {
        if text.len() > 2048 || text.contains(char::is_whitespace) {
            return false;
        }
        let Ok(url) = Url::parse(text) else {
            return false;
        };
        url.has_host()
            && url.username().is_empty()
            && url.password().is_none()
            && if self.loopback {
                url.origin() == self.base.origin()
            } else {
                url.scheme() == "https"
            }
    }

    fn revision(&self, files: &[(String, Vec<u8>)], source: &[&str]) -> String {
        let mut digest = Sha256::new();
        let mut append = |value: &[u8]| {
            digest.update(format!("{}:", value.len()).as_bytes());
            digest.update(value);
        };
        for part in source {
            append(part.as_bytes());
        }
        append(self.base.as_str().as_bytes());
        append(self.endpoint.as_str().as_bytes());
        append(if self.screenshots {
            b"screenshots"
        } else {
            b"3"
        });
        for (name, data) in files {
            append(name.as_bytes());
            append(data);
        }
        hex::encode(digest.finalize())
    }

    fn send(&self, agent: &ureq::Agent, url: &Url, kind: &str, body: &[u8]) -> Reply<Value> {
        let mut request = agent
            .post(url.as_str())
            .header("Content-Type", kind)
            .header("Accept", "application/json");
        if !self.client_id.is_empty() {
            request = request.header("Authorization", format!("Client-ID {}", self.client_id));
        }
        let mut response = request.send(body).map_err(|_| BAD)?;
        if !response.status().is_success() {
            return Err(BAD.into());
        }
        let reply: Value = response
            .body_mut()
            .with_config()
            .limit(1024 * 1024)
            .read_json()
            .map_err(|_| BAD)?;
        if reply["success"] != true {
            return Err(BAD.into());
        }
        Ok(reply)
    }

    fn publish(&self, engine: &Engine, files: &[(String, Vec<u8>)]) -> Reply<UploadResult> {
        let agent = if self.loopback {
            ureq::Agent::config_builder()
                .proxy(None)
                .max_redirects(0)
                .timeout_global(Some(Duration::from_secs(60)))
                .build()
                .new_agent()
        } else {
            engine.http()?
        };
        crate::metadata::files::interruptible(&agent, &|| engine.stopping(), |stop| {
            if !self.screenshots {
                let log = anonymize_log(std::str::from_utf8(&files[0].1).map_err(|_| BAD)?);
                let body = url::form_urlencoded::Serializer::new(String::new())
                    .append_pair("content", &log)
                    .finish();
                let response = self.send(
                    &agent,
                    &self.endpoint,
                    "application/x-www-form-urlencoded",
                    body.as_bytes(),
                )?;
                let link = response["url"]
                    .as_str()
                    .filter(|text| self.link(text))
                    .ok_or(BAD)?;
                return Ok(UploadResult::Complete(link.to_owned()));
            }
            let mut links = Vec::new();
            let mut hashes = Vec::new();
            for (name, bytes) in files {
                if stop() {
                    return Err(BAD.into());
                }
                let boundary = uuid::Uuid::new_v4().simple().to_string();
                let (filename, kind) = if name.to_ascii_lowercase().ends_with(".png") {
                    ("screenshot.png", "image/png")
                } else {
                    ("screenshot.jpg", "image/jpeg")
                };
                let mut body=format!("--{boundary}\r\nContent-Disposition: form-data; name=\"image\"; filename=\"{filename}\"\r\nContent-Type: {kind}\r\n\r\n").into_bytes();
                body.extend(bytes);
                body.extend(format!("\r\n--{boundary}\r\nContent-Disposition: form-data; name=\"type\"\r\n\r\nfile\r\n--{boundary}\r\nContent-Disposition: form-data; name=\"title\"\r\n\r\nMinecraft screenshot\r\n--{boundary}--\r\n").as_bytes());
                let Ok(response) = self.send(
                    &agent,
                    &self.endpoint,
                    &format!("multipart/form-data; boundary={boundary}"),
                    &body,
                ) else {
                    break;
                };
                let data = &response["data"];
                if let Some(link) = data["link"].as_str().filter(|text| self.link(text)) {
                    links.push(link.to_owned());
                }
                if let Some(hash) = data["deletehash"]
                    .as_str()
                    .filter(|v| !v.is_empty() && v.len() <= 128)
                {
                    hashes.push(hash.to_owned());
                }
            }
            if stop() {
                return Err(BAD.into());
            }
            if files.len() > 1 && hashes.len() == files.len() {
                let mut form = url::form_urlencoded::Serializer::new(String::new());
                for hash in hashes {
                    form.append_pair("deletehashes", &hash);
                }
                let body = form
                    .append_pair("title", "Minecraft Screenshots")
                    .append_pair("privacy", "hidden")
                    .finish();
                let url = self.base.join("album").map_err(|_| BAD)?;
                if let Ok(response) = self.send(
                    &agent,
                    &url,
                    "application/x-www-form-urlencoded",
                    body.as_bytes(),
                ) && let Some(id) = response["data"]["id"].as_str().filter(|s| {
                    (1..=64).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric())
                }) {
                    let link = if self.loopback {
                        self.base
                            .join(&format!("/a/{id}"))
                            .map_err(|_| BAD)?
                            .to_string()
                    } else {
                        format!("https://imgur.com/a/{id}")
                    };
                    return Ok(UploadResult::Complete(link));
                }
            }
            if links.is_empty() {
                return Err(BAD.into());
            }
            if files.len() == 1 {
                return Ok(UploadResult::Complete(links.remove(0)));
            }
            Ok(UploadResult::Partial(links))
        })
    }
}

pub fn anonymize_log(source: &str) -> String {
    static RULES: LazyLock<[(regex::Regex, &str); 5]> = LazyLock::new(|| {
        [
            (r"(?i)(/users/|/home/)[^/\r\n]+/", r"$1********/"),
            (r"(?i)(C:\\Users\\)[^\\\r\n]+\\", r"$1********\"),
            (
                r"(?i)\(Session ID is [^)]+\)",
                "(Session ID is <SESSION_TOKEN>)",
            ),
            (
                r#"(?i)new refresh token: "[^"]+""#,
                r#"new refresh token: "<TOKEN>""#,
            ),
            (
                r#"(?i)"device_code"\s*:\s*"[^"]+""#,
                r#""device_code": "<DEVICE_CODE>""#,
            ),
        ]
        .map(|(pattern, replacement)| (regex::Regex::new(pattern).unwrap(), replacement))
    });
    let mut text = Cow::Borrowed(source);
    for (pattern, replacement) in RULES.iter() {
        if let Cow::Owned(masked) = pattern.replace_all(&text, *replacement) {
            text = Cow::Owned(masked);
        }
    }
    text.into_owned()
}

struct UploadGuard<'a>(&'a AtomicBool);

impl Drop for UploadGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

fn read_screenshot(path: &Path, selection: &FileSelection, limit: usize) -> Reply<Vec<u8>> {
    use std::io::Read;

    const ERROR: &str = "A selected screenshot could not be read or exceeds the upload size limit.";
    let file = read_file(path, u64::MAX).map_err(|_| CHANGED)?;
    let before = file.snapshot().map_err(|_| CHANGED)?;
    let stamp = revision(&before);
    let check = |meta: &crate::platform_fs::Metadata| regular(meta) && revision(meta) == stamp;
    if !check(&before) {
        return Err(CHANGED.into());
    }
    if before.len() > limit as u64 {
        return Err(ERROR.into());
    }
    let mut bytes = Vec::new();
    (&file)
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| ERROR)?;
    let expected = if cfg!(windows) {
        format!("{stamp}:{}", hex::encode(Sha256::digest(&bytes)))
    } else {
        stamp.clone()
    };
    if selection.revision != expected
        || bytes.len() as u64 != before.len()
        || !check(&file.snapshot().map_err(|_| CHANGED)?)
        || !check(&path.linked_snapshot().map_err(|_| CHANGED)?)
    {
        return Err(CHANGED.into());
    }
    Ok(bytes)
}

fn screenshots(
    instance: &Path,
    selected: &[FileSelection],
) -> Result<Vec<(String, Vec<u8>)>, String> {
    let folder = safe_game(instance)?.join("screenshots");
    if folder.is_symlink() {
        return Err(CHANGED.into());
    }
    let mut seen = HashSet::new();
    if selected.is_empty() || selected.iter().any(|file| !seen.insert(&file.id)) {
        return Err("Choose the content to edit.".into());
    }
    if selected.len() > 16 {
        return Err("Select up to 16 screenshots to upload.".into());
    }
    let mut remaining = 32 * 1024 * 1024;
    let mut files = Vec::new();
    for file in selected {
        let name = &file.id;
        if !screenshot(name) {
            return Err("Choose a PNG or JPEG screenshot.".into());
        }
        let bytes = read_screenshot(
            &folder.join(name),
            file,
            remaining.min(SCREENSHOT_UPLOAD_LIMIT),
        )?;
        let format = if name.to_ascii_lowercase().ends_with(".png") {
            image::ImageFormat::Png
        } else {
            image::ImageFormat::Jpeg
        };
        let reader = image::ImageReader::with_format(std::io::Cursor::new(&bytes), format);
        if reader.into_dimensions().is_err() {
            return Err("A selected screenshot is not a valid PNG or JPEG image.".into());
        }
        remaining -= bytes.len();
        files.push((name.clone(), bytes));
    }
    Ok(files)
}

impl Engine {
    fn resolve_upload(&self, request: &UploadRequest) -> Reply<ResolvedUpload> {
        let launch = if let UploadRequest::Console { instance, .. } = request {
            Some(
                self.console_launch(instance)
                    .ok_or("The console session has ended.")?,
            )
        } else {
            None
        };
        let images = matches!(request, UploadRequest::Screenshots { .. });
        let destination = Destination::new(self, images)?;
        let (files, source) = match request {
            UploadRequest::Console { instance, snapshot } => {
                self.instance(instance)?;
                if snapshot.is_empty() || snapshot.len() > 8 * 1024 * 1024 {
                    return Err("Choose a readable live console snapshot up to 8 MiB.".into());
                }
                (
                    vec![("console.txt".into(), snapshot.as_bytes().to_vec())],
                    vec![
                        "console",
                        instance,
                        launch.as_deref().ok_or("The console session has ended.")?,
                    ],
                )
            }
            UploadRequest::ArchivedLog {
                instance,
                name,
                revision,
            } => {
                let bytes =
                    self.read_upload_log(Some(&self.instance(instance)?), name, revision)?;
                (
                    vec![(name.clone(), bytes)],
                    vec!["instance.logs", instance.as_str()],
                )
            }
            UploadRequest::LauncherLog { name, revision } => {
                let bytes = self.read_upload_log(None, name, revision)?;
                (vec![(name.clone(), bytes)], vec!["launcher.logs"])
            }
            UploadRequest::Screenshots { instance, files } => (
                screenshots(&self.instance(instance)?, files)?,
                vec!["screenshots", instance.as_str()],
            ),
        };
        if !images && files[0].1.iter().filter(|&&c| c == b'\n').count() > 25000 {
            return Err(
                "This log exceeds the configured paste service’s 25,000-line limit.".into(),
            );
        }
        let revision = destination.revision(&files, &source);
        Ok(ResolvedUpload {
            destination,
            files,
            revision,
            launch,
        })
    }

    pub fn prepare_upload(&self, request: UploadRequest) -> Reply<UploadPlan> {
        let resolved = self.resolve_upload(&request)?;
        let endpoint = resolved.destination.endpoint;
        Ok(UploadPlan {
            request,
            revision: resolved.revision,
            host: endpoint[Position::BeforeHost..Position::AfterPort].to_owned(),
            count: resolved.files.len(),
        })
    }

    pub fn publish_upload(&self, plan: UploadPlan) -> Reply<UploadResult> {
        let resolved = self.resolve_upload(&plan.request)?;
        if resolved.revision != plan.revision {
            return Err(CHANGED.into());
        }
        if let UploadRequest::Console { instance, .. } = &plan.request
            && self.console_launch(instance) != resolved.launch
        {
            return Err("The console session has ended.".into());
        }
        if self.content.uploading.swap(true, Ordering::AcqRel) {
            return Err("An upload is already in progress.".into());
        }
        let _guard = UploadGuard(&self.content.uploading);
        resolved.destination.publish(self, &resolved.files)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screenshot_preparation_rejects_replacements_and_in_place_edits() {
        use crate::content::{FileSelection, screenshot_revision};
        use std::fs;

        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path().join(".minecraft/screenshots");
        fs::create_dir_all(&folder).unwrap();
        let path = folder.join("Shot.png");
        let save = |path: &Path, color| {
            image::RgbImage::from_pixel(2, 2, image::Rgb(color))
                .save(path)
                .unwrap();
        };
        save(&path, [20, 110, 30]);
        let select = || FileSelection {
            id: "Shot.png".into(),
            revision: screenshot_revision(&path, &path.snapshot().unwrap()).unwrap(),
        };
        let first = select();
        let load = |file| screenshots(temp.path(), &[file]);
        assert_eq!(load(first.clone()).unwrap()[0].1, fs::read(&path).unwrap());
        fs::rename(&path, folder.join("original.png")).unwrap();
        fs::copy(folder.join("original.png"), &path).unwrap();
        assert_eq!(load(first).unwrap_err(), CHANGED);
        let second = select();
        save(&path, [150, 210, 80]);
        #[cfg(windows)]
        let second = FileSelection {
            revision: format!(
                "{}:{}",
                revision(&path.snapshot().unwrap()),
                second.revision.rsplit_once(':').unwrap().1
            ),
            ..second
        };
        assert_eq!(load(second).unwrap_err(), CHANGED);
        assert!(load(select()).is_ok());
        assert!(screenshots(temp.path(), &[select(), select()]).is_err());
    }

    #[test]
    fn unavailable_screenshot_destination_returns_a_visible_error() {
        if option_env!("SHEEP_IMGUR_CLIENT_ID").is_some_and(|id| !id.is_empty())
            || std::env::var_os("SHEEP_UPLOAD_MOCK_BASE").is_some()
        {
            return;
        }
        let temp = tempfile::tempdir().unwrap();
        let (engine, _) = Engine::open(temp.path().join("data"), temp.path().to_owned()).unwrap();
        let error = engine
            .prepare_upload(UploadRequest::Screenshots {
                instance: "Seed".into(),
                files: Vec::new(),
            })
            .err()
            .unwrap();
        assert_eq!(error, "Screenshot uploads are unavailable.");
    }

    #[test]
    fn ended_console_rejects_preview_and_send_before_preparing_a_payload() {
        let temp = tempfile::tempdir().unwrap();
        let (engine, _) = Engine::open(temp.path().join("data"), temp.path().to_owned()).unwrap();
        let request = UploadRequest::Console {
            instance: "Seed".into(),
            snapshot: String::new(),
        };
        let error = "The console session has ended.";
        assert_eq!(engine.resolve_upload(&request).err().unwrap(), error);
        let plan = UploadPlan {
            request,
            revision: String::new(),
            host: String::new(),
            count: 1,
        };
        assert_eq!(engine.publish_upload(plan).unwrap_err(), error);
    }

    #[test]
    fn log_review_uses_the_supported_service_even_after_external_provider_changes() {
        let temp = tempfile::tempdir().unwrap();
        let (engine, _) = Engine::open(temp.path().join("data"), temp.path().to_owned()).unwrap();
        let log = b"synthetic log";
        std::fs::write(engine.data.join("logs/fixture.log"), log).unwrap();
        for (provider, expected) in [
            ("PastebinType=3\n", "custom.invalid"),
            ("PastebinType=1\n", "api.mclo.gs"),
            ("PastebinType=bad\n", "api.mclo.gs"),
            ("", "custom.invalid"),
        ] {
            let raw =
                format!("[General]\n{provider}PastebinCustomAPIBase=https://custom.invalid/api\n");
            std::fs::write(engine.data.join("sheeplauncher.cfg"), raw).unwrap();
            let plan = engine
                .prepare_upload(UploadRequest::LauncherLog {
                    name: "fixture.log".into(),
                    revision: hex::encode(Sha256::digest(log)),
                })
                .unwrap();
            assert_eq!(plan.host(), expected);
        }
    }

    #[test]
    fn launcher_review_rejects_a_changed_loopback_destination() {
        let temp = tempfile::tempdir().unwrap();
        let (engine, _) = Engine::open(temp.path().join("data"), temp.path().to_owned()).unwrap();
        let log = b"synthetic launcher log";
        std::fs::write(engine.data.join("logs/fixture.log"), log).unwrap();
        let set_base = |port| {
            engine
                .settings_update(crate::Config::from([(
                    "PastebinCustomAPIBase".into(),
                    format!("http://127.0.0.1:{port}/"),
                )]))
                .unwrap();
        };
        set_base(19001);
        let plan = engine
            .prepare_upload(UploadRequest::LauncherLog {
                name: "fixture.log".into(),
                revision: hex::encode(Sha256::digest(log)),
            })
            .unwrap();
        assert_eq!(plan.host(), "127.0.0.1:19001");
        set_base(19002);
        assert_eq!(engine.publish_upload(plan).unwrap_err(), CHANGED);
    }

    #[test]
    fn shutdown_interrupts_a_stalled_upload_without_retrying() {
        use std::{io::Read, net::TcpListener};
        let temp = tempfile::tempdir().unwrap();
        let (engine, _) = Engine::open(temp.path().join("data"), temp.path().to_owned()).unwrap();
        engine
            .settings_update(crate::Config::from([("RequestTimeout".into(), "0".into())]))
            .unwrap();
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = Url::parse(&format!("http://{}/", server.local_addr().unwrap())).unwrap();
        let target = Destination {
            endpoint: base.join("1/log").unwrap(),
            base,
            screenshots: false,
            loopback: true,
            client_id: "",
        };
        std::thread::scope(|scope| {
            scope.spawn(|| {
                let (mut stream, _) = server.accept().unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(3)))
                    .unwrap();
                let mut request = [0; 4096];
                assert!(stream.read(&mut request).unwrap() > 0);
                engine.shutdown();
                while stream.read(&mut request).unwrap() > 0 {}
            });
            let result = target.publish(&engine, &[("latest.log".into(), b"synthetic".to_vec())]);
            assert_eq!(result.unwrap_err(), "Aborted");
        });
    }

    #[test]
    fn upload_plan_detects_changes_and_requires_approved_links() {
        let base = Url::parse("http://127.0.0.1:8080/").unwrap();
        let target = Destination {
            endpoint: base.join("image").unwrap(),
            base,
            screenshots: true,
            loopback: true,
            client_id: "",
        };
        let initial = vec![("sample.png".to_owned(), vec![1, 2, 3])];
        let changed = vec![("sample.png".to_owned(), vec![1, 2, 4])];
        assert_ne!(
            target.revision(&initial, &["console", "first"]),
            target.revision(&initial, &["console", "replacement"])
        );
        assert_ne!(
            target.revision(&initial, &[]),
            target.revision(&changed, &[])
        );
        assert!(target.link("http://127.0.0.1:8080/hosted"));
        assert!(!target.link("http://127.0.0.1:8081/hosted"));
        assert!(!target.link("file:///test"));
        assert!(!target.link("http://user@127.0.0.1:8080/hosted"));
        assert!(!valid_destination(
            &Url::parse("http://example.invalid/").unwrap()
        ));
    }

    #[test]
    fn shared_logs_mask_private_values_and_keep_surrounding_text() {
        let redacted = anonymize_log(
            "/home/SyntheticPrivateName/game (Session ID is synthetic)\nSynthetic sky marker",
        );
        assert!(!redacted.contains("SyntheticPrivateName"));
        assert!(!redacted.contains("Session ID is synthetic"));
        assert!(redacted.contains("Synthetic sky marker"));
        let raw = concat!(
            "α /users/SheepFixture/game C:/users/SheepFixture/mods ",
            r"C:\users\SheepFixture\saves",
            "\r\n",
            r#"new refresh token: "synthetic" "device_code" :  "synthetic""#,
            "\n",
        );
        let masked = concat!(
            "α /users/********/game C:/users/********/mods ",
            r"C:\users\********\saves",
            "\r\n",
            r#"new refresh token: "<TOKEN>" "device_code": "<DEVICE_CODE>""#,
            "\n",
        );
        assert_eq!(anonymize_log(raw), masked);
        assert_eq!(anonymize_log(masked), masked);
        assert_eq!(anonymize_log("ordinary line\n"), "ordinary line\n");
    }
}
