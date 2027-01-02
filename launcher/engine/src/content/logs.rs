use super::{digest, folder, names, read_file, regular, revision, valid_name};
use crate::platform_fs::{MetadataExt, Snapshot};
use crate::{Engine, Reply, library::move_to_trash};
use std::{
    collections::{HashMap, HashSet},
    io::Read,
    path::{Path, PathBuf},
};

const PREFIXES: &[&str] = &["crash-reports", "logs", ""];
const BAD_LOG: &str = "Choose a valid log file.";
const LIMIT: usize = 512 * 1024;

fn location(root: &Path, id: &str, launcher: bool) -> Result<PathBuf, String> {
    let (prefix, name) = id.split_once('/').unwrap_or(("", id));
    if !valid_name(name)
        || id.starts_with('/')
        || !PREFIXES.contains(&prefix)
        || (launcher && !prefix.is_empty())
    {
        return Err(BAD_LOG.into());
    }
    let lower = name.to_ascii_lowercase();
    let base = lower.strip_suffix(".gz").unwrap_or(&lower);
    if !(base.ends_with(".log") || (!prefix.is_empty() && base.ends_with(".txt"))) {
        return Err(BAD_LOG.into());
    }
    let directory = if prefix.is_empty() {
        root.to_owned()
    } else {
        folder(root, Path::new(prefix), false)?
    };
    Ok(directory.join(name))
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum LogSource {
    Launcher,
    Instance,
}

#[derive(Clone, PartialEq, Eq, Hash)]
pub struct LogSelection {
    id: String,
    source: LogSource,
    path: PathBuf,
    revision: String,
}

pub struct LogEntry {
    pub id: String,
    pub name: String,
    pub path: PathBuf,
    pub detail: Option<String>,
    pub active: bool,
    pub size: u64,
    pub modified: i64,
    pub selection: LogSelection,
}

#[derive(Clone)]
pub struct LogFolders(Vec<(PathBuf, Option<String>)>);

impl LogFolders {
    fn stamp(path: &Path) -> Option<String> {
        let meta = path.linked_snapshot().ok()?;
        let stamp = revision(&meta);
        #[cfg(windows)]
        if meta.is_dir() {
            let mut files = names(path).ok()?;
            files.sort_unstable();
            return Some(format!("{stamp}:{}", digest(files.join("\0").as_bytes())));
        }
        Some(stamp)
    }

    fn capture(root: &Path, prefixes: &[&str]) -> Self {
        Self(
            prefixes
                .iter()
                .map(|prefix| {
                    let path = root.join(prefix);
                    let stamp = Self::stamp(&path);
                    (path, stamp)
                })
                .collect(),
        )
    }

    pub fn changed(&self) -> bool {
        self.0
            .iter()
            .any(|(path, stamp)| Self::stamp(path) != *stamp)
    }
}

pub struct LogListing {
    pub folders: LogFolders,
    pub directory: PathBuf,
    pub items: Vec<LogEntry>,
}

pub struct LogSnapshot {
    pub text: String,
    pub truncated: bool,
    pub revision: String,
}

fn archived_root(instance: &Path) -> Reply<PathBuf> {
    let game = crate::library::safe_game(instance)?;
    folder(
        instance,
        Path::new(game.file_name().ok_or("Invalid content folder.")?),
        false,
    )
}

fn read_log(root: &Path, id: &str, launcher: bool) -> Result<LogSnapshot, String> {
    if root.is_symlink() {
        return Err(BAD_LOG.into());
    }
    let path = location(root, id, launcher)?;
    let error = "Could not read the selected log file.";
    let file = read_file(&path, u64::MAX).map_err(|_| error)?;
    if !regular(&file.snapshot().map_err(|_| error)?) {
        return Err(error.into());
    }
    let mut bytes = Vec::new();
    let input: Box<dyn Read> = if path
        .extension()
        .and_then(|s| s.to_str())
        .is_some_and(|s| s.eq_ignore_ascii_case("gz"))
    {
        Box::new(flate2::read::MultiGzDecoder::new(file))
    } else {
        Box::new(file)
    };
    input
        .take(LIMIT as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| error)?;
    let truncated = bytes.len() > LIMIT;
    bytes.truncate(LIMIT);
    let revision = digest(&bytes);
    let mut text = String::from_utf8_lossy(&bytes).into_owned();
    text.retain(|c| !c.is_control() || matches!(c, '\t' | '\r' | '\n'));
    Ok(LogSnapshot {
        text,
        truncated,
        revision,
    })
}

impl Engine {
    pub(crate) fn read_upload_log(
        &self,
        instance: Option<&Path>,
        id: &str,
        revision: &str,
    ) -> Result<Vec<u8>, String> {
        let root = if let Some(instance) = instance {
            archived_root(instance)?
        } else {
            self.data.join("logs")
        };
        let log = read_log(&root, id, instance.is_none())?;
        if log.revision != revision {
            return Err(if instance.is_none() {
                "The launcher log changed. Reload it before uploading."
            } else {
                "The archived log changed. Reload it before uploading."
            }
            .into());
        }
        if log.text.is_empty() || log.truncated {
            return Err("Choose a complete, readable log to upload.".into());
        }
        Ok(log.text.into_bytes())
    }

    fn log_root(&self, source: LogSource) -> Reply<PathBuf> {
        match source {
            LogSource::Launcher => Ok(self.data.join("logs")),
            LogSource::Instance => {
                let instance = self.instance(self.editor_id()?)?;
                archived_root(&instance)
            }
        }
    }

    fn active_log(&self, source: LogSource) -> Reply<Option<(u64, u64)>> {
        if source == LogSource::Instance {
            return Ok(None);
        }
        let metadata = self
            .log
            .lock()
            .unwrap()
            .snapshot()
            .map_err(|_| "Could not identify the current launcher log.")?;
        Ok(Some((metadata.dev(), metadata.ino())))
    }

    pub fn read_log(&self, (source, id): (LogSource, String)) -> Reply<LogSnapshot> {
        read_log(&self.log_root(source)?, &id, source == LogSource::Launcher)
    }

    pub fn list_logs(&self, source: LogSource) -> Reply<LogListing> {
        let launcher = source == LogSource::Launcher;
        let root = self.log_root(source)?;
        let active = self.active_log(source)?;
        if root.is_symlink() {
            return Err(BAD_LOG.into());
        }
        let mut items = Vec::<LogEntry>::new();
        let mut first = HashMap::new();
        let prefixes = if launcher { &[""][..] } else { PREFIXES };
        let folders = LogFolders::capture(&root, prefixes);
        for &prefix in prefixes {
            let directory = root.join(prefix);
            if directory.is_symlink() {
                return Err(BAD_LOG.into());
            }
            for name in names(&directory)? {
                let id = if prefix.is_empty() {
                    name.clone()
                } else {
                    format!("{prefix}/{name}")
                };
                let Ok(path) = location(&root, &id, launcher) else {
                    continue;
                };
                let Ok(info) = path.linked_snapshot() else {
                    continue;
                };
                if !regular(&info) {
                    continue;
                }
                let selection = LogSelection {
                    id: id.clone(),
                    source,
                    revision: revision(&info),
                    path: path.clone(),
                };
                let mut item = LogEntry {
                    id,
                    name,
                    path,
                    active: active == Some((info.dev(), info.ino())),
                    detail: (!prefix.is_empty()).then(|| prefix.to_owned()),
                    size: info.len(),
                    modified: info.mtime().saturating_mul(1000),
                    selection,
                };
                if !launcher && let Some(previous) = first.insert(item.name.clone(), items.len()) {
                    let other = &mut items[previous];
                    other.name.clone_from(&other.id);
                    item.name.clone_from(&item.id);
                }
                items.push(item);
            }
        }
        Ok(LogListing {
            folders,
            directory: if launcher { root } else { root.join("logs") },
            items,
        })
    }

    pub fn trash_logs(&self, selections: Vec<LogSelection>) -> Reply<()> {
        let Some(first) = selections.first().filter(|_| selections.len() <= 64) else {
            return Err("Choose the content to edit.".into());
        };
        let source = first.source;
        let _guard = self.library_mutation()?;
        let _lock = match source {
            LogSource::Launcher => None,
            LogSource::Instance => Some(self.locked_instance(self.editor_id()?)?),
        };
        let active = self.active_log(source)?;
        let root = self.log_root(source)?;
        let check = |item: &LogSelection| -> Reply<()> {
            if item.source != source
                || root.is_symlink()
                || location(&root, &item.id, source == LogSource::Launcher)? != item.path
            {
                return Err(BAD_LOG.into());
            }
            let info = item.path.linked_snapshot().map_err(|_| BAD_LOG)?;
            if !regular(&info) {
                return Err(BAD_LOG.into());
            }
            if active == Some((info.dev(), info.ino())) {
                return Err("The current launcher log cannot be moved to the Trash.".into());
            }
            if item.revision != revision(&info) {
                return Err("The selected log changed. Refresh the list and try again.".into());
            }
            Ok(())
        };
        let mut seen = HashSet::new();
        for item in &selections {
            if !seen.insert(item.id.as_str()) {
                return Err("Choose the content to edit.".into());
            }
            check(item)?;
        }
        for item in &selections {
            check(item)?;
            move_to_trash(&item.path)
                .map_err(|_| "Could not move the selected log file to the Trash.")?;
        }
        if source == LogSource::Instance {
            self.changed();
        }
        Ok(())
    }
}
