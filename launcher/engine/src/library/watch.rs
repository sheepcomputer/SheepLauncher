use super::*;
use crate::{Event, LogLevel};
#[cfg(windows)]
use notify::PollWatcher as LibraryWatcher;
#[cfg(not(windows))]
use notify::RecommendedWatcher as LibraryWatcher;
use notify::{RecursiveMode, Watcher};
use std::collections::BTreeMap;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

pub(crate) struct LibraryWatch {
    watcher: LibraryWatcher,
    folders: BTreeMap<PathBuf, (u64, u64)>,
    queued: Arc<AtomicBool>,
    roots: Arc<Mutex<Vec<PathBuf>>>,
}

impl LibraryWatch {
    fn new(engine: &Engine) -> notify::Result<Self> {
        let events = engine.events.clone();
        let queued = Arc::new(AtomicBool::new(false));
        let pending = queued.clone();
        let roots = Arc::new(Mutex::new(Vec::<PathBuf>::new()));
        let watched = roots.clone();
        #[cfg(windows)]
        let config = notify::Config::default()
            .with_poll_interval(std::time::Duration::from_millis(500))
            .with_follow_symlinks(false);
        #[cfg(not(windows))]
        let config = notify::Config::default();
        let watcher = LibraryWatcher::new(
            move |notification: notify::Result<notify::Event>| {
                if let Ok(event) = &notification {
                    if event.kind.is_access() {
                        return;
                    }
                    if !event.need_rescan() && !event.paths.is_empty() {
                        let roots = watched.lock().unwrap();
                        if !event.paths.iter().any(|path| {
                            roots
                                .iter()
                                .any(|root| path.starts_with(root) || root.starts_with(path))
                        }) {
                            return;
                        }
                    }
                }
                if !pending.swap(true, Ordering::AcqRel) {
                    let _ = events.try_send(Event::LibraryChanged);
                }
            },
            config,
        )?;
        Ok(Self {
            watcher,
            folders: BTreeMap::new(),
            queued,
            roots,
        })
    }

    fn update(&mut self, data: &Path, roots: &[PathBuf]) -> notify::Result<()> {
        *self.roots.lock().unwrap() = roots.to_vec();
        self.queued.store(false, Ordering::Release);
        let mut folders = BTreeMap::new();
        for root in roots {
            if let Ok(id) = directory_identity(root) {
                folders.insert(root.clone(), id);
            } else {
                if let Some((parent, id)) = root
                    .ancestors()
                    .skip(1)
                    .take_while(|path| path.starts_with(data))
                    .find_map(|path| directory_identity(path).ok().map(|id| (path, id)))
                {
                    folders.insert(parent.to_owned(), id);
                }
                continue;
            }
            if let Ok(entries) = fs::read_dir(root) {
                for entry in entries.flatten() {
                    if entry.file_type().is_ok_and(|t| t.is_dir())
                        && !entry.file_name().eq_ignore_ascii_case(".tmp")
                        && !entry.path().join("instance.cfg").is_file()
                        && let Ok(id) = directory_identity(&entry.path())
                    {
                        folders.insert(entry.path(), id);
                    }
                }
            }
        }
        self.folders.retain(|folder, old| {
            let keep = folders.get(folder) == Some(old);
            if !keep {
                let _ = self.watcher.unwatch(folder);
            }
            keep
        });
        let mut failure = None;
        for (folder, id) in folders {
            if self.folders.contains_key(&folder) {
                continue;
            }
            match self.watcher.watch(&folder, RecursiveMode::NonRecursive) {
                Ok(()) => {
                    self.folders.insert(folder, id);
                }
                Err(error) => failure = Some(error),
            }
        }
        if let Some(error) = failure {
            return Err(error);
        }
        Ok(())
    }
}

impl Engine {
    pub(super) fn watch_instances(&self, roots: &[PathBuf]) {
        let mut watch = self.library.watch.lock().unwrap();
        if self.stopping() {
            return;
        }
        if watch.is_none() {
            *watch = LibraryWatch::new(self).ok();
        }
        if watch
            .as_mut()
            .is_none_or(|w| w.update(&self.data, roots).is_err())
        {
            self.log_at(
                LogLevel::Warning,
                "Could not watch every instance folder for changes.",
            );
        }
    }
}
