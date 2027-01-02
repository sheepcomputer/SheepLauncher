use std::io::Write;
use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use crate::keybindings::TabKeybindings;

const CONFIG: &str = "launcher.cfg";
const SETTINGS: &str = "launcher-settings.json";

pub use sheep_engine::{Instance, QuickPlay};

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(default)]
pub struct LauncherSettings {
    pub selected_instance: Option<String>,
    pub collapsed_groups: std::collections::BTreeSet<String>,
    pub instance_sidebar_hidden: bool,
    pub instance_sidebar_components: Option<Vec<String>>,
    pub keybindings: TabKeybindings,
}

impl LauncherSettings {
    pub(crate) fn move_group_state(&mut self, old: &str, new: Option<&str>) -> bool {
        if old.is_empty() || new == Some(old) {
            return false;
        }
        let collapsed = self.collapsed_groups.remove(old);
        match new.filter(|name| !name.is_empty()) {
            Some(name) if collapsed => {
                self.collapsed_groups.insert(name.to_owned());
                true
            }
            Some(name) => self.collapsed_groups.remove(name),
            None => collapsed,
        }
    }
}

#[derive(Clone, Default)]
pub(crate) struct BackgroundWrites {
    closed: std::sync::Arc<std::sync::RwLock<bool>>,
}

impl BackgroundWrites {
    pub(crate) fn run(&self, save: impl FnOnce() -> Result<(), String>) -> Result<(), String> {
        let closed = self.closed.read().unwrap();
        if *closed {
            return Err("The launcher is closing.".into());
        }
        save()
    }

    pub(crate) fn close(&self) {
        *self.closed.write().unwrap() = true;
    }
}

#[derive(Clone)]
pub struct WorkspaceStore {
    pub(crate) root: PathBuf,
    pub(crate) data: PathBuf,
    pub(crate) custom_icons: std::collections::HashMap<String, PathBuf>,
}

pub(crate) fn create_private_directory(path: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.recursive(true).create(path)
}

impl WorkspaceStore {
    pub(crate) fn application_support() -> io::Result<PathBuf> {
        #[cfg(windows)]
        let home = env::var_os("LOCALAPPDATA").map(PathBuf::from);
        #[cfg(not(windows))]
        let home = env::home_dir();
        let home = home.filter(|home| home.is_absolute()).ok_or_else(|| {
            io::Error::new(io::ErrorKind::NotFound, "Couldn’t locate the home folder.")
        })?;
        #[cfg(windows)]
        return Ok(home);
        #[cfg(not(windows))]
        Ok(home.join("Library/Application Support"))
    }

    pub(crate) fn open(support: &Path) -> io::Result<Self> {
        let sheep = support.join("SheepLauncher");
        existing_directory(&sheep)?;
        let root = sheep.join("workspace");
        if !existing_directory(&root)? {
            create_private_directory(&root)?;
        }
        let data = root.join("library");
        if !existing_directory(&data)? {
            fs::create_dir_all(&data)?;
        }
        Ok(Self {
            root,
            data,
            custom_icons: Default::default(),
        })
    }

    pub(crate) fn set_custom_icons(&mut self, icons: &[crate::backend::CustomIcon]) {
        self.custom_icons = icons
            .iter()
            .filter(|icon| icon.path.is_absolute())
            .map(|icon| (icon.key.clone(), icon.path.clone()))
            .collect();
    }

    pub fn settings(&self) -> io::Result<LauncherSettings> {
        let settings: LauncherSettings = match read_optional(self.root.join(SETTINGS))? {
            Some(contents) => serde_json::from_str(&contents)?,
            None => LauncherSettings::default(),
        };
        settings.keybindings.validate().map_err(io::Error::other)?;
        Ok(settings)
    }

    pub fn save_keybindings(&self, keybindings: &TabKeybindings) -> io::Result<()> {
        keybindings.validate().map_err(io::Error::other)?;
        self.save_setting("keybindings", keybindings)
    }

    pub fn save_selected_instance(&self, id: Option<&str>) -> io::Result<()> {
        self.save_setting("selected_instance", id)
    }

    pub fn save_sidebar_hidden(&self, hidden: bool) -> io::Result<()> {
        self.save_setting("instance_sidebar_hidden", hidden)
    }

    pub fn save_instance_sidebar_components(&self, components: &[String]) -> io::Result<()> {
        self.save_setting("instance_sidebar_components", components)
    }

    fn save_setting(&self, key: &str, value: impl Serialize) -> io::Result<()> {
        let mut settings: serde_json::Map<String, serde_json::Value> =
            match read_optional(self.root.join(SETTINGS))? {
                Some(contents) => serde_json::from_str(&contents)?,
                None => serde_json::Map::new(),
            };
        settings.insert(key.into(), serde_json::to_value(value)?);
        self.write_settings(&settings)
    }

    fn write_settings(&self, settings: &impl Serialize) -> io::Result<()> {
        let file = tempfile::NamedTempFile::new_in(&self.root)?;
        serde_json::to_writer_pretty(file.as_file(), settings)?;
        file.persist(self.root.join(SETTINGS))?;
        Ok(())
    }

    pub(crate) fn has_existing_settings(&self) -> bool {
        self.root.join(SETTINGS).exists() || self.data.join(CONFIG).exists()
    }

    pub(crate) fn read_preferences(&self) -> io::Result<String> {
        Ok(read_optional(self.data.join(CONFIG))?.unwrap_or_default())
    }

    pub fn save_collapsed_groups(
        &self,
        names: &std::collections::BTreeSet<String>,
    ) -> io::Result<()> {
        self.save_setting("collapsed_groups", names)
    }
}

pub(crate) fn existing_directory(path: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_dir() => Ok(true),
        Ok(_) => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("Expected a directory at {}.", path.display()),
        )),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

pub(crate) fn read_optional(path: PathBuf) -> io::Result<Option<String>> {
    match fs::read_to_string(path) {
        Ok(contents) => Ok(Some(contents)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

pub(crate) fn setting(contents: &str, name: &str) -> Option<String> {
    contents
        .trim_start_matches('\u{feff}')
        .lines()
        .rev()
        .filter_map(|line| line.split_once('='))
        .find_map(|(key, value)| (key.trim() == name).then(|| decode_value(value)))
}

fn decode_value(value: &str) -> String {
    let mut escaped = false;
    let end = value
        .char_indices()
        .find_map(|(index, character)| {
            let comment = !escaped && character == '#';
            escaped = !escaped && character == '\\';
            comment.then_some(index)
        })
        .unwrap_or(value.len());
    let mut result = String::new();
    let mut chars = value[..end].trim().chars();
    while let Some(character) = chars.next() {
        match character {
            '\\' => match chars.next() {
                Some('n') => result.push('\n'),
                Some('t') => result.push('\t'),
                Some(escaped) => result.push(escaped),
                None => break,
            },
            literal => result.push(literal),
        }
    }
    result
}

pub(crate) fn save_global_preferences(
    launcher: &WorkspaceStore,
    changes: &std::collections::BTreeMap<&'static str, String>,
) -> io::Result<()> {
    if changes.is_empty() {
        return Ok(());
    }
    #[cfg(windows)]
    let _guard = sheep_engine::platform::lock_preferences_directory(&launcher.data)?;
    #[cfg(unix)]
    let lock = fs::File::open(&launcher.data)?;
    #[cfg(unix)]
    lock.lock()?;
    let config = launcher.read_preferences()?;
    let mut temporary = tempfile::NamedTempFile::new_in(&launcher.data)?;
    for line in config.lines() {
        if !line
            .split_once('=')
            .is_some_and(|(name, _)| changes.contains_key(name.trim()))
        {
            writeln!(temporary, "{line}")?;
        }
    }
    for (name, value) in changes {
        writeln!(temporary, "{name}={}", encode(value))?;
    }
    temporary.persist(launcher.data.join("launcher.cfg"))?;
    Ok(())
}

#[cfg(all(test, windows))]
#[test]
fn windows_preferences_atomic_edits_and_busy_folder() {
    let temp = tempfile::tempdir().unwrap();
    let data = temp.path().join("preferences");
    fs::create_dir(&data).unwrap();
    let store = WorkspaceStore {
        root: temp.path().into(),
        data,
        custom_icons: Default::default(),
    };
    let path = store.data.join(CONFIG);
    fs::write(&path, "Theme=Custom\nDockIcon=system\n").unwrap();
    let changes = std::collections::BTreeMap::from([("DockIcon", "blue".to_string())]);
    let guard = sheep_engine::platform::lock_preferences_directory(&store.data).unwrap();
    assert_eq!(
        save_global_preferences(&store, &changes)
            .unwrap_err()
            .kind(),
        io::ErrorKind::WouldBlock
    );
    assert_eq!(
        setting(&store.read_preferences().unwrap(), "DockIcon").unwrap(),
        "system"
    );
    let moved = temp.path().join("renamed");
    assert!(fs::rename(&store.data, &moved).is_err());
    drop(guard);
    fs::rename(&store.data, &moved).unwrap();
    fs::rename(&moved, &store.data).unwrap();

    save_global_preferences(&store, &changes).unwrap();
    let text = store.read_preferences().unwrap();
    assert_eq!(setting(&text, "DockIcon").unwrap(), "blue");
    assert_eq!(setting(&text, "Theme").unwrap(), "Custom");
    assert_eq!(text.matches("DockIcon=").count(), 1);
}

fn encode(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('#', "\\#")
        .replace('\n', "\\n")
        .replace('\t', "\\t")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closing_waits_for_background_saves_and_rejects_late_writes() {
        let writes = BackgroundWrites::default();
        let writer = writes.clone();
        let (started, wait) = std::sync::mpsc::channel();
        let (finish, release) = std::sync::mpsc::channel();
        let thread = std::thread::spawn(move || {
            writer.run(|| {
                started.send(()).unwrap();
                release.recv().unwrap();
                Ok(())
            })
        });
        wait.recv().unwrap();
        assert!(writes.closed.try_write().is_err());
        let owner = writes.clone();
        let close = std::thread::spawn(move || owner.close());
        finish.send(()).unwrap();
        close.join().unwrap();
        thread.join().unwrap().unwrap();
        assert!(writes.run(|| panic!("late save")).is_err());
    }

    #[test]
    fn folded_groups_follow_successful_renames_and_do_not_outlive_deletion() {
        let support = tempfile::tempdir().unwrap();
        let store = WorkspaceStore::open(support.path()).unwrap();
        store.save_selected_instance(Some("Seed")).unwrap();
        let mut settings = store.settings().unwrap();
        settings.collapsed_groups = [String::new(), "Pasture".into(), "Other".into()].into();
        assert!(settings.move_group_state("Pasture", Some("Meadow")));
        store
            .save_collapsed_groups(&settings.collapsed_groups)
            .unwrap();
        let mut reopened = store.settings().unwrap();
        assert_eq!(
            reopened.collapsed_groups,
            [String::new(), "Meadow".into(), "Other".into()].into()
        );
        assert!(reopened.move_group_state("Meadow", None));
        assert!(!reopened.move_group_state("Meadow", None));
        assert!(!reopened.move_group_state("Other", Some("Other")));
        assert!(!reopened.move_group_state("", None));
        store
            .save_collapsed_groups(&reopened.collapsed_groups)
            .unwrap();
        let mut reopened = store.settings().unwrap();
        assert_eq!(reopened.selected_instance.as_deref(), Some("Seed"));
        assert_eq!(
            reopened.collapsed_groups,
            [String::new(), "Other".into()].into()
        );
        assert!(reopened.move_group_state("Expanded", Some("Other")));
        assert_eq!(reopened.collapsed_groups, [String::new()].into());
    }

    #[test]
    fn workspace_is_created_under_sheep_and_reused_on_reopen() {
        let support = tempfile::tempdir().unwrap();
        let store = WorkspaceStore::open(support.path()).unwrap();
        assert_eq!(store.root, support.path().join("SheepLauncher/workspace"));
        assert_eq!(store.data, store.root.join("library"));
        assert!(store.data.is_dir());
        assert!(!store.has_existing_settings());

        fs::write(store.root.join(SETTINGS), "{}").unwrap();
        let reopened = WorkspaceStore::open(support.path()).unwrap();
        assert!(reopened.has_existing_settings());
        assert_eq!(
            fs::read_to_string(reopened.root.join(SETTINGS)).unwrap(),
            "{}"
        );
    }
}
