use super::Configuration;
use serde::{Deserialize, Serialize};
use std::{
    env,
    fs::{File, TryLockError},
    io::Write,
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
use url::Url;

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ShortcutLaunch {
    pub uuid: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub world: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub server: Option<String>,
}

fn text(s: &str, max: usize) -> bool {
    !s.trim().is_empty() && s.len() <= max && !s.chars().any(char::is_control)
}

fn valid_target(server: Option<&str>, world: Option<&str>) -> bool {
    server.is_none_or(|s| text(s, 2048))
        && world.is_none_or(|w| {
            server.is_none()
                && text(w, 2048)
                && !matches!(w, "." | "..")
                && !w.contains(['/', '\\'])
        })
}

impl ShortcutLaunch {
    pub(super) fn valid(&self) -> bool {
        let id = |s: &str| s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit());
        id(&self.uuid)
            && self.profile.as_deref().is_none_or(id)
            && valid_target(self.server.as_deref(), self.world.as_deref())
    }
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "command", rename_all = "lowercase", deny_unknown_fields)]
pub enum OpenRequest {
    Activate,
    Import {
        urls: Vec<String>,
    },
    Shortcut(ShortcutLaunch),
    Launch {
        id: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        profile: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        world: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        server: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        offline: Option<String>,
    },
}

impl OpenRequest {
    pub(crate) fn supports_import_url(raw: &str) -> bool {
        text(raw, 8192)
            && Url::parse(raw).is_ok_and(|url| {
                matches!(
                    url.scheme(),
                    "file" | "https" | "sheeplauncher" | "prismlauncher" | "modrinth"
                )
            })
    }

    pub(crate) fn valid(&self) -> bool {
        let player =
            |s: &str| text(s, 16) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
        match self {
            Self::Activate => true,
            Self::Import { urls } => {
                (1..=32).contains(&urls.len()) && urls.iter().all(|s| Self::supports_import_url(s))
            }
            Self::Shortcut(request) => request.valid(),
            Self::Launch {
                id,
                profile,
                world,
                server,
                offline,
            } => {
                text(id, 2048)
                    && profile.as_deref().is_none_or(player)
                    && offline.as_deref().is_none_or(|s| s.len() >= 3 && player(s))
                    && valid_target(server.as_deref(), world.as_deref())
            }
        }
    }
}

pub struct Invocation {
    pub data: Option<PathBuf>,
    pub request: OpenRequest,
}

const INVALID: &str = "Invalid Sheep launch or import arguments.";

impl Invocation {
    pub fn from_args() -> Result<Self, String> {
        Self::parse(
            env::args_os()
                .skip(1)
                .map(|s| s.into_string().map_err(|_| INVALID))
                .collect::<Result<Vec<_>, _>>()?,
        )
        .map_err(str::to_owned)
    }

    fn parse(args: Vec<String>) -> Result<Self, &'static str> {
        let (mut data, mut id, mut profile, mut world, mut server, mut offline) =
            (None, None, None, None, None, None);
        let mut imports = Vec::new();
        let mut shortcut = false;
        let mut args = args.into_iter().peekable();
        if args.peek().is_some_and(|s| s.starts_with("-psn_")) {
            args.next();
        }
        while let Some(flag) = args.next() {
            let (key, inline) = flag
                .split_once('=')
                .map_or((flag.as_str(), None), |(k, v)| (k, Some(v)));
            let mut value = || {
                inline
                    .map(str::to_owned)
                    .or_else(|| args.next())
                    .filter(|s| !s.is_empty())
                    .ok_or(INVALID)
            };
            let field = match key {
                "--data" | "--dir" | "-d" => {
                    if data.is_some() {
                        return Err(INVALID);
                    }
                    let path = PathBuf::from(value()?);
                    shortcut = key == "--data";
                    if shortcut && (!path.is_absolute() || !path.is_dir()) {
                        return Err(INVALID);
                    }
                    data = Some(
                        path.canonicalize()
                            .or_else(|_| std::path::absolute(path))
                            .map_err(|_| INVALID)?,
                    );
                    continue;
                }
                "--launch" | "-l" => &mut id,
                "--profile" | "-a" => &mut profile,
                "--world" | "-w" => &mut world,
                "--server" | "-s" => &mut server,
                "--offline" | "-o" => &mut offline,
                "--import" | "-I" => {
                    imports.push(value()?);
                    continue;
                }
                "--" if inline.is_none() => {
                    imports.extend(args);
                    break;
                }
                _ if !flag.starts_with('-') => {
                    imports.push(flag);
                    continue;
                }
                _ => return Err(INVALID),
            };
            if field.replace(value()?).is_some() {
                return Err(INVALID);
            }
        }
        let request = if let Some(id) = id {
            if !imports.is_empty() {
                return Err(INVALID);
            }
            if shortcut {
                if offline.is_some() {
                    return Err(INVALID);
                }
                OpenRequest::Shortcut(ShortcutLaunch {
                    uuid: id,
                    profile,
                    world,
                    server,
                })
            } else {
                if server.is_some() {
                    world = None;
                }
                OpenRequest::Launch {
                    id,
                    profile,
                    world,
                    server,
                    offline,
                }
            }
        } else if shortcut
            || profile.is_some()
            || world.is_some()
            || server.is_some()
            || offline.is_some()
        {
            return Err(INVALID);
        } else if imports.is_empty() {
            OpenRequest::Activate
        } else {
            let urls = imports
                .into_iter()
                .map(|input| {
                    if Path::new(&input).is_file() {
                        let absolute = std::path::absolute(input).map_err(|_| INVALID)?;
                        Ok(Url::from_file_path(absolute)
                            .map_err(|_| INVALID)?
                            .to_string())
                    } else {
                        Ok(input)
                    }
                })
                .collect::<Result<_, &'static str>>()?;
            OpenRequest::Import { urls }
        };
        if !request.valid() {
            return Err(INVALID);
        }
        Ok(Self { data, request })
    }
}

impl Configuration {
    pub fn claim_frontend(&mut self, invocation: &mut Invocation) -> Result<Option<File>, String> {
        self.data = self.prepare_data()?;
        invocation.data = Some(self.data.clone());
        claim(&self.data).map_err(|_| "Couldn’t lock the Sheep data directory.".into())
    }

    pub fn forward(&self, request: &OpenRequest) -> Result<(), String> {
        let failure = "Couldn’t forward the request to the running Sheep Launcher.";
        let payload = serde_json::to_vec(request).map_err(|_| failure)?;
        if !request.valid() || payload.len() > 256 * 1024 {
            return Err(INVALID.into());
        }
        let mut child = Command::new(&self.executable)
            .arg("--forward-open")
            .arg(&self.data)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .map_err(|_| failure)?;
        let sent = child.stdin.take().unwrap().write_all(&payload);
        if child.wait().is_ok_and(|status| status.success()) && sent.is_ok() {
            Ok(())
        } else {
            Err(failure.into())
        }
    }
}

fn claim(data: &Path) -> std::io::Result<Option<File>> {
    if ["prismlauncher.cfg", "multimc.cfg", "polymc.cfg"]
        .iter()
        .any(|name| data.join(name).exists())
        || data.join("instances").is_symlink()
    {
        return Err(std::io::ErrorKind::InvalidInput.into());
    }
    let lock = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(data.join(".sheep-frontend.lock"))?;
    if !lock.metadata()?.is_file() {
        return Err(std::io::ErrorKind::InvalidInput.into());
    }
    match lock.try_lock() {
        Ok(()) => Ok(Some(lock)),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(error)) => Err(error),
    }
}
