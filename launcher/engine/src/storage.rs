use crate::platform_fs::{MetadataExt, Snapshot};
use std::{
    collections::{BTreeMap, HashSet},
    io::{self, Read, Write},
    path::{Component, Path, PathBuf},
};

#[cfg(target_os = "macos")]
pub(crate) mod bookmarks;
pub(crate) mod documents;
mod qsettings;

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Deserialize)]
#[serde(transparent)]
pub struct Config {
    values: BTreeMap<String, String>,
    #[serde(skip)]
    typed: BTreeMap<String, String>,
}

impl Config {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, key: String, value: String) -> Option<String> {
        self.typed.remove(&key);
        self.values.insert(key, value)
    }

    pub(crate) fn insert_default(&mut self, key: String, value: impl FnOnce() -> String) {
        self.values.entry(key).or_insert_with(value);
    }

    pub fn remove(&mut self, key: &str) -> Option<String> {
        self.typed.remove(key);
        self.values.remove(key)
    }
}

impl std::ops::Deref for Config {
    type Target = BTreeMap<String, String>;

    fn deref(&self) -> &Self::Target {
        &self.values
    }
}

impl<const N: usize> From<[(String, String); N]> for Config {
    fn from(entries: [(String, String); N]) -> Self {
        Self {
            values: BTreeMap::from(entries),
            ..Self::default()
        }
    }
}

impl FromIterator<(String, String)> for Config {
    fn from_iter<T: IntoIterator<Item = (String, String)>>(entries: T) -> Self {
        Self {
            values: entries.into_iter().collect(),
            ..Self::default()
        }
    }
}

impl Extend<(String, String)> for Config {
    fn extend<T: IntoIterator<Item = (String, String)>>(&mut self, entries: T) {
        for (key, value) in entries {
            self.insert(key, value);
        }
    }
}

impl IntoIterator for Config {
    type Item = (String, String);
    type IntoIter = std::collections::btree_map::IntoIter<String, String>;

    fn into_iter(self) -> Self::IntoIter {
        self.values.into_iter()
    }
}

impl<'a> IntoIterator for &'a Config {
    type Item = (&'a String, &'a String);
    type IntoIter = std::collections::btree_map::Iter<'a, String, String>;

    fn into_iter(self) -> Self::IntoIter {
        self.values.iter()
    }
}

const CONFIG_LIMIT: usize = 16 * 1024 * 1024;

pub(super) fn has_directory_bookmark(key: &str) -> bool {
    matches!(
        key,
        "InstanceDir"
            | "CentralModsDir"
            | "IconsDir"
            | "DownloadsDir"
            | "SkinsDir"
            | "JavaDir"
            | "TemplateDir"
    )
}

fn is_directory_bookmark(key: &str) -> bool {
    key.strip_suffix("Bookmark")
        .is_some_and(has_directory_bookmark)
}

pub fn safe_name(name: &str) -> bool {
    #[cfg(windows)]
    {
        let stem = name
            .split('.')
            .next()
            .unwrap_or_default()
            .trim_end()
            .to_ascii_uppercase();
        if name.ends_with(['.', ' '])
            || name.contains([':', '<', '>', '*', '?', '"', '|'])
            || matches!(
                stem.as_str(),
                "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
            )
            || ["COM", "LPT"].iter().any(|prefix| {
                stem.strip_prefix(prefix).is_some_and(|suffix| {
                    matches!(
                        suffix,
                        "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                    )
                })
            })
        {
            return false;
        }
    }
    !name.trim().is_empty()
        && !matches!(name, "." | "..")
        && !name.contains(['/', '\\'])
        && !name.chars().any(char::is_control)
}

pub fn game_root(instance: &Path) -> PathBuf {
    let visible = instance.join("minecraft");
    let hidden = instance.join(".minecraft");
    if !visible.exists() && hidden.exists() {
        hidden
    } else {
        visible
    }
}

pub(crate) const ROOT_ERROR: &str =
    "Choose separate, non-linked instance folders inside the Sheep data folder.";

#[derive(Debug)]
enum RootIssue {
    Invalid,
    Overlap,
    Unavailable,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum RootSource {
    Saved,
    Edited,
}

impl From<RootIssue> for String {
    fn from(issue: RootIssue) -> String {
        match issue {
            RootIssue::Invalid => ROOT_ERROR.into(),
            RootIssue::Overlap => "The saved instance folders overlap. Choose separate folders in sheeplauncher.cfg and try again.".into(),
            RootIssue::Unavailable => {
                "Could not read the instance folders. Check folder access and try again.".into()
            }
        }
    }
}

fn instance_roots(
    data: &Path,
    config: &Config,
    source: RootSource,
) -> Result<Vec<PathBuf>, RootIssue> {
    let primary = config
        .get("InstanceDir")
        .map(String::as_str)
        .unwrap_or("instances");
    let extra: Vec<String> = serde_json::from_str(
        config
            .get("AdditionalInstanceDirs")
            .map(String::as_str)
            .unwrap_or("[]"),
    )
    .map_err(|_| RootIssue::Invalid)?;
    if extra.len() > 128 {
        return Err(RootIssue::Invalid);
    }
    let canonical_data = data.canonicalize().map_err(|_| RootIssue::Unavailable)?;
    let mut roots = Vec::<PathBuf>::new();
    let mut root_ids = HashSet::new();
    let mut ancestor_ids = HashSet::new();
    'entries: for entry in std::iter::once(primary).chain(extra.iter().map(String::as_str)) {
        if entry.trim().is_empty() || entry.contains('\0') {
            return Err(RootIssue::Invalid);
        }
        let path = data.join(entry);
        if source == RootSource::Saved && roots.contains(&path) {
            continue;
        }
        if roots
            .iter()
            .any(|other| path.starts_with(other) || other.starts_with(&path))
        {
            return Err(RootIssue::Overlap);
        }
        let mut components = path
            .strip_prefix(data)
            .map_err(|_| RootIssue::Invalid)?
            .components()
            .peekable();
        let Some(Component::Normal(first)) = components.peek() else {
            return Err(RootIssue::Invalid);
        };
        let first = first.to_string_lossy().to_lowercase();
        if first.starts_with('.')
            || matches!(
                first.as_str(),
                "assets"
                    | "cache"
                    | "libraries"
                    | "meta"
                    | "logs"
                    | "icons"
                    | "java"
                    | "skins"
                    | "mods"
                    | "instance-template"
            )
        {
            return Err(RootIssue::Invalid);
        }
        let mut full = data.to_owned();
        while let Some(component) = components.next() {
            let Component::Normal(name) = component else {
                return Err(RootIssue::Invalid);
            };
            #[cfg(windows)]
            if !name.to_str().is_some_and(safe_name) {
                return Err(RootIssue::Invalid);
            }
            full.push(name);
            let info = match full.linked_snapshot() {
                Ok(info) if info.is_dir() => info,
                Ok(_) => return Err(RootIssue::Invalid),
                Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                Err(_) => return Err(RootIssue::Unavailable),
            };
            if full
                .join("instance.cfg")
                .try_exists()
                .map_err(|_| RootIssue::Unavailable)?
            {
                return Err(RootIssue::Invalid);
            }
            let identity = (info.dev(), info.ino());
            if root_ids.contains(&identity) {
                if source == RootSource::Saved && components.peek().is_none() {
                    continue 'entries;
                }
                return Err(RootIssue::Overlap);
            }
            if components.peek().is_some() {
                ancestor_ids.insert(identity);
            } else {
                if ancestor_ids.contains(&identity) {
                    return Err(RootIssue::Overlap);
                }
                root_ids.insert(identity);
                let resolved = full.canonicalize().map_err(|_| RootIssue::Unavailable)?;
                let relative = resolved
                    .strip_prefix(&canonical_data)
                    .map_err(|_| RootIssue::Invalid)?;
                full = data.join(relative);
            }
        }
        roots.push(full);
    }
    Ok(roots)
}

fn protect_workspace(data: &Path, home: &Path, roots: &[PathBuf]) -> Result<(), String> {
    if roots.iter().any(|root| {
        root.strip_prefix(data)
            .ok()
            .and_then(|path| path.iter().next())
            .is_some_and(|name| name.eq_ignore_ascii_case("workspace"))
    }) {
        #[cfg(not(windows))]
        let default_data = home.join("Library/Application Support/SheepLauncher");
        #[cfg(windows)]
        let default_data = {
            let _ = home;
            let Some(root) = std::env::var_os("LOCALAPPDATA")
                .map(PathBuf::from)
                .filter(|root| root.is_absolute())
            else {
                return Ok(());
            };
            root.join("SheepLauncher")
        };
        if data == default_data || default_data.canonicalize().is_ok_and(|path| path == data) {
            return Err("An instance folder overlaps Sheep’s workspace. Choose a separate library folder in sheeplauncher.cfg.".into());
        }
    }
    Ok(())
}

pub(crate) fn configured_roots(
    data: &Path,
    home: &Path,
    config: &Config,
) -> Result<Vec<PathBuf>, String> {
    let roots = instance_roots(data, config, RootSource::Saved)?;
    protect_workspace(data, home, &roots)?;
    Ok(roots)
}

pub(crate) fn ensure_instance_roots(
    data: &Path,
    home: &Path,
    config: &Config,
    source: RootSource,
) -> Result<bool, String> {
    let validate = || match instance_roots(data, config, source) {
        Ok(roots) => Ok(Some(roots)),
        Err(RootIssue::Invalid) => Ok(None),
        Err(RootIssue::Overlap) if source == RootSource::Edited => Ok(None),
        Err(issue) => Err(String::from(issue)),
    };
    let Some(roots) = validate()? else {
        return Ok(false);
    };
    protect_workspace(data, home, &roots)?;
    for root in roots {
        crate::platform_fs::private_directory()
            .recursive(true)
            .create(root)
            .map_err(|e| e.to_string())?;
    }
    Ok(validate()?.is_some())
}

pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = path.parent().ok_or("Invalid destination.")?;
    if parent.is_symlink() || path.is_symlink() || (path.exists() && !path.is_file()) {
        return Err("The destination must be a regular file.".into());
    }
    let mut file = tempfile::NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
    file.write_all(bytes).map_err(|e| e.to_string())?;
    file.persist(path).map_err(|e| e.error.to_string())?;
    Ok(())
}

pub fn read_config(path: &Path) -> Result<Config, String> {
    let file = match crate::platform_fs::open_read(path) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Config::new()),
        Err(e) => return Err(e.to_string()),
    };
    let meta = file.snapshot().map_err(|e| e.to_string())?;
    if !meta.is_file() || meta.len() > CONFIG_LIMIT as u64 {
        return Err("Invalid launcher configuration file.".into());
    }
    let mut source = String::new();
    file.take(CONFIG_LIMIT as u64 + 1)
        .read_to_string(&mut source)
        .map_err(|e| e.to_string())?;
    if source.len() > CONFIG_LIMIT {
        return Err("Launcher configuration is too large.".into());
    }
    parse_config(&source)
}

pub(crate) fn parse_config(source: &str) -> Result<Config, String> {
    let mut values = Config::new();
    let mut section = String::new();
    let mut links = None;
    let source = source.trim_start_matches('\u{feff}');
    let modern = source
        .lines()
        .any(|line| line.trim_start().starts_with("ConfigVersion=") || line.trim() == "[General]");
    for raw in source.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with(['#', ';']) {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            let name = &line[1..line.len() - 1];
            section = if name.eq_ignore_ascii_case("General") {
                String::new()
            } else if name.eq_ignore_ascii_case("%General") {
                format!("{}/", &name[1..])
            } else {
                format!("{name}/")
            };
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = format!("{section}{}", key.trim().replace('\\', "/"));
        if key.is_empty() || key.contains(['\0', '\r', '\n']) {
            return Err("Invalid setting name.".into());
        }
        let value = value.trim();
        if is_directory_bookmark(&key) {
            values.insert(key, value.to_owned());
            continue;
        }
        if key == "linkedInstances" {
            links = Some(value);
        }
        values.insert(key.clone(), decode(value, modern));
        if modern && key != "linkedInstances" && qsettings::typed(value) {
            values.typed.insert(key, value.to_owned());
        }
    }
    let version = values.get("ConfigVersion").map(String::as_str);
    let upgrade = matches!(version, Some("1.1" | "1.2"));
    let versionless = version.is_none();
    if !modern || version == Some("1.1") {
        for (key, value) in &mut values.values {
            if !is_directory_bookmark(key)
                && value.contains([';', '=', ','])
                && value.starts_with('"')
                && value.ends_with('"')
            {
                value.pop();
                value.remove(0);
            }
        }
    }
    if (upgrade || versionless)
        && let Some(raw) = links
        && serde_json::from_str::<Vec<String>>(&values["linkedInstances"]).is_err()
    {
        let names = if versionless {
            serde_json::from_str::<Vec<String>>(raw)
                .unwrap_or_else(|_| vec![values["linkedInstances"].clone()])
        } else {
            decode_link_names(raw)
        };
        values.insert(
            "linkedInstances".into(),
            serde_json::to_string(&names).unwrap(),
        );
    }
    if upgrade {
        let encoded = values.typed.keys().cloned().collect::<Vec<_>>();
        for key in encoded {
            let saved = &values[&key];
            let converted = match key.as_str() {
                "Env" => qsettings::environment(saved),
                "MainWindowState"
                | "MainWindowGeometry"
                | "ConsoleWindowState"
                | "ConsoleWindowGeometry"
                | "PagedGeometry"
                | "NewInstanceGeometry"
                | "ModDownloadGeometry"
                | "RPDownloadGeometry"
                | "TPDownloadGeometry"
                | "ShaderDownloadGeometry" => qsettings::byte_array(saved, false),
                key if key.starts_with("UI/") && key.ends_with("_Page/Columns") => {
                    qsettings::byte_array(saved, true)
                }
                _ => None,
            };
            if let Some(converted) = converted {
                values.insert(key, converted);
            }
        }
        values.insert("ConfigVersion".into(), "1.3".into());
    }
    for (legacy, current) in [
        ("ModsDir", "CentralModsDir"),
        ("MCWindowMaximize", "LaunchMaximized"),
        ("MCWindowWidth", "MinecraftWinWidth"),
        ("MCWindowHeight", "MinecraftWinHeight"),
        ("ProxyHostName", "ProxyAddr"),
        ("ProxyUsername", "ProxyUser"),
        ("ProxyPassword", "ProxyPass"),
        ("MinMemoryAlloc", "MinMemAlloc"),
        ("MaxMemoryAlloc", "MaxMemAlloc"),
        ("OverrideLaunchCmd", "OverrideCommands"),
        ("PreLoadCmd", "PreLoadCommand"),
        ("PreLaunchCmd", "PreLaunchCommand"),
        ("PostExitCmd", "PostExitCommand"),
        ("ResourceURL", "ResourceURLOverride"),
    ] {
        if let Some(value) = values.remove(legacy) {
            values.insert_default(current.into(), || value);
        }
    }
    Ok(values)
}

fn decode_link_names(raw: &str) -> Vec<String> {
    let mut quoted = false;
    let mut escaped = false;
    let mut names = Vec::new();
    let mut start = 0;
    for (offset, c) in raw.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match c {
            '\\' => escaped = true,
            '"' => quoted = !quoted,
            ',' if !quoted => {
                names.push(decode(raw[start..offset].trim(), true));
                start = offset + 1;
            }
            ';' if !quoted => break,
            _ => {}
        }
    }
    names.push(decode(raw[start..].trim(), true));
    names
}

fn decode(text: &str, modern: bool) -> String {
    let mut chars = text.chars().peekable();
    let mut result = String::new();
    let mut quoted = false;
    let mut end = 0;
    while let Some(c) = chars.next() {
        if c == '\\' {
            let Some(next) = chars.next() else {
                break;
            };
            match next {
                'a' if modern => result.push('\u{7}'),
                'b' if modern => result.push('\u{8}'),
                'f' if modern => result.push('\u{c}'),
                'v' if modern => result.push('\u{b}'),
                'n' => result.push('\n'),
                'r' if modern => result.push('\r'),
                't' => result.push('\t'),
                'x' | '0'..='7' if modern => {
                    if let Some(value) = qsettings::numeric_escape(next, &mut chars) {
                        result.push(value);
                    }
                }
                literal => result.push(literal),
            }
        } else if c == '"' && modern {
            quoted = !quoted;
        } else if !quoted && ((modern && c == ';') || (!modern && c == '#')) {
            break;
        } else {
            result.push(c);
        }
        if quoted || !c.is_whitespace() {
            end = result.len();
        }
    }
    result.truncate(end);
    if modern && result.starts_with("@@") {
        result.remove(0);
    }
    result
}

fn encode(value: &str) -> String {
    let quoted = value.trim() != value || value.contains([';', '=', ',', '#']);
    let mut result = String::new();
    if quoted {
        result.push('"');
    }
    if value.starts_with('@') {
        result.push('@');
    }
    let mut after_numeric_escape = false;
    for c in value.chars() {
        if after_numeric_escape && c.is_ascii_hexdigit() {
            use std::fmt::Write;
            write!(result, "\\x{:x}", c as u32).unwrap();
            continue;
        }
        after_numeric_escape = c == '\0';
        match c {
            '\n' => result.push_str("\\n"),
            '\r' => result.push_str("\\r"),
            '\t' => result.push_str("\\t"),
            '\0' => result.push_str("\\0"),
            '\\' | '"' => {
                result.push('\\');
                result.push(c);
            }
            c => result.push(c),
        }
    }
    if quoted {
        result.push('"');
    }
    result
}

pub fn write_config(path: &Path, values: &Config) -> Result<(), String> {
    write_atomic(path, &encode_config(values)?)
}

pub(crate) fn encode_config(values: &Config) -> Result<Vec<u8>, String> {
    let mut content = String::from("[General]\n");
    if !values.contains_key("ConfigVersion") {
        content.push_str("ConfigVersion=1.3\n");
    }
    let mut sections: BTreeMap<&str, String> = BTreeMap::new();
    for (key, value) in values {
        if key.trim().is_empty() || key.contains(['=', '\n', '\r', '\0', '[', ']']) {
            return Err("Invalid setting name.".into());
        }
        let verbatim = if is_directory_bookmark(key) {
            Some(value)
        } else {
            values.typed.get(key)
        };
        let (target, key) = match key.split_once('/') {
            Some((section, name)) => (sections.entry(section).or_default(), name),
            None => (&mut content, key.as_str()),
        };
        target.push_str(&key.replace('/', "\\"));
        target.push('=');
        if let Some(value) = verbatim {
            if value.contains(['\0', '\n', '\r']) {
                return Err("Invalid folder bookmark.".into());
            }
            target.push_str(value);
        } else {
            target.push_str(&encode(value));
        }
        target.push('\n');
    }
    for (section, body) in sections {
        let name = if section.eq_ignore_ascii_case("General") {
            "%General"
        } else {
            section
        };
        content.push_str(&format!("\n[{name}]\n{body}"));
    }
    if content.len() > CONFIG_LIMIT {
        return Err("Launcher configuration is too large.".into());
    }
    Ok(content.into_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oversized_escaped_settings_leave_the_last_readable_file_intact() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("instance.cfg");
        let mut values = Config::from([
            ("ConfigVersion".into(), "1.3".into()),
            ("name".into(), "Original".into()),
        ]);
        write_config(&file, &values).unwrap();
        let saved = std::fs::read(&file).unwrap();
        let mut update = values.clone();
        update.insert("Other/notes".into(), "\n".repeat(CONFIG_LIMIT / 2));
        assert_eq!(
            write_config(&file, &update).unwrap_err(),
            "Launcher configuration is too large."
        );
        assert_eq!(std::fs::read(&file).unwrap(), saved);
        assert_eq!(read_config(&file).unwrap(), values);
        values.insert("name".into(), "Corrected".into());
        write_config(&file, &values).unwrap();
        assert_eq!(read_config(&file).unwrap(), values);
    }

    #[test]
    fn escaped_qt_names_notes_and_linked_folders_survive_an_unrelated_edit() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("instance.cfg");
        for version in ["1.1", "1.2", "1.3"] {
            let links = if version == "1.3" {
                r#""[\"Wool \xd83d\xdc11\",\"Peer, 2\"]""#
            } else {
                r#"Wool \xd83d\xdc11, "Peer, 2""#
            };
            let source = format!(
                r#"[General]
ConfigVersion={version}
name=Wool \xD83D\xDC11
notes=One \xd83d\xdc11\nTwo \xd83d\xdC11\x41\101
PreLaunchCommand="echo \xd83d\xdc11"
linkedInstances={links}
"#
            );
            std::fs::write(&file, &source).unwrap();
            let mut config = read_config(&file).unwrap();
            assert_eq!(std::fs::read_to_string(&file).unwrap(), source);
            assert_eq!(config["name"], "Wool 🐑");
            assert_eq!(config["notes"], "One 🐑\nTwo 🐑AA");
            assert_eq!(config["PreLaunchCommand"], "echo 🐑");
            assert_eq!(config["linkedInstances"], r#"["Wool 🐑","Peer, 2"]"#);
            config.insert("OverrideMemory".into(), "false".into());
            write_config(&file, &config).unwrap();
            assert_eq!(read_config(&file).unwrap(), config);
        }
    }

    #[test]
    fn numeric_escapes_follow_qsettings_boundaries() {
        assert_eq!(decode(r"\x0000abc\040\101", true), "\u{abc} A");
        assert_eq!(decode(r"\xd83d\x41!", true), "A!");
        assert_eq!(decode(r"\xd83d\\xdc11", true), r"\xdc11");
        assert_eq!(decode(r"\\xd83d\\xdc11", true), r"\xd83d\xdc11");
        assert_eq!(decode(r"\xd83d\xdc11", false), "xd83dxdc11");
        assert_eq!(decode(r"\xZ", true), "Z");
        assert_eq!(decode(&encode("\0a\x00123face"), true), "\0a\x00123face");
    }

    #[test]
    fn legacy_commands_survive_open_and_save_with_argument_quotes() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("instance.cfg");
        let original = r#"PreLaunchCommand="$INST_JAVA" -jar "a file.jar"
WrapperCommand="\"$INST_JAVA\" -jar \"a file.jar\" --env=test"
notes=Plain \# text # comment
linkedInstances=Original folder
"#;
        std::fs::write(&file, original).unwrap();
        let mut config = read_config(&file).unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), original);
        assert_eq!(
            config["PreLaunchCommand"],
            r#""$INST_JAVA" -jar "a file.jar""#
        );
        assert_eq!(
            config["WrapperCommand"],
            r#""$INST_JAVA" -jar "a file.jar" --env=test"#
        );
        assert_eq!(config["notes"], "Plain # text");
        assert_eq!(config["linkedInstances"], r#"["Original folder"]"#);
        write_config(&file, &config).unwrap();
        config.insert("ConfigVersion".into(), "1.3".into());
        assert_eq!(read_config(&file).unwrap(), config);
    }

    #[test]
    fn early_qsettings_upgrade_unquotes_once_and_preserves_link_targets() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("instance.cfg");
        for (version, command) in [("1.1", "env mesa=true"), ("1.2", r#""env mesa=true""#)] {
            let original = format!(
                "\u{feff}[General]\r\nConfigVersion={version}\r\nPreLaunchCommand=\"\\\"env mesa=true\\\"\"\r\nlinkedInstances=First, \"Second, edition\", Third ; ignore, rest\r\n"
            );
            std::fs::write(&file, &original).unwrap();
            let config = read_config(&file).unwrap();
            assert_eq!(std::fs::read_to_string(&file).unwrap(), original);
            assert_eq!(config["PreLaunchCommand"], command);
            assert_eq!(config["ConfigVersion"], "1.3");
            assert_eq!(
                config["linkedInstances"],
                r#"["First","Second, edition","Third"]"#
            );
            write_config(&file, &config).unwrap();
            assert_eq!(read_config(&file).unwrap(), config);
        }
    }

    #[test]
    fn bracketed_legacy_instance_ids_are_not_mistaken_for_link_lists() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("instance.cfg");
        for (source, expected) in [
            ("linkedInstances=[Forge]", r#"["[Forge]"]"#),
            ("[General]\nlinkedInstances=[Forge]", r#"["[Forge]"]"#),
            (
                "[General]\nlinkedInstances=[\"First\",\"Second\"]",
                r#"["First","Second"]"#,
            ),
            ("linkedInstances=[\"Original\"]", r#"["Original"]"#),
            (
                "[General]\nConfigVersion=1.2\nlinkedInstances=[Forge]",
                r#"["[Forge]"]"#,
            ),
            (
                "[General]\nConfigVersion=1.1\nlinkedInstances=[Forge], \"Peer, 2\"",
                r#"["[Forge]","Peer, 2"]"#,
            ),
            ("[General]\nConfigVersion=1.2\nlinkedInstances=[]", "[]"),
            (
                "[General]\nConfigVersion=1.3\nlinkedInstances=[invalid]",
                "[invalid]",
            ),
        ] {
            let config = parse_config(source).unwrap();
            assert_eq!(config["linkedInstances"], expected);
            write_config(&path, &config).unwrap();
            assert_eq!(read_config(&path).unwrap()["linkedInstances"], expected);
        }
    }

    #[test]
    fn old_command_quoting_migration_preserves_opaque_directory_bookmarks() {
        let temporary = tempfile::tempdir().unwrap();
        let path = temporary.path().join("launcher.cfg");
        let original = r#"DownloadsDirBookmark="@ByteArray(\0\xff\x9a\x62,;=)""#;
        for prefix in [
            "",
            "[General]\nConfigVersion=1.1\n",
            "[General]\nConfigVersion=1.2\n",
        ] {
            let mut values = parse_config(&format!("{prefix}{original}\n")).unwrap();
            values.insert("ShowConsole".into(), "true".into());
            write_config(&path, &values).unwrap();
            let saved = std::fs::read_to_string(&path).unwrap();
            assert!(saved.lines().any(|line| line == original));
            assert_eq!(
                read_config(&path).unwrap()["DownloadsDirBookmark"],
                values["DownloadsDirBookmark"]
            );
        }
    }

    #[test]
    fn prism_setting_synonyms_yield_to_current_keys_including_empty_and_false() {
        let path = tempfile::tempdir().unwrap();
        let cfg = path.path().join("instance.cfg");
        let source = r#"[General]
ConfigVersion=1.3
ModsDir=old-mods
MCWindowMaximize=true
LaunchMaximized=false
MCWindowWidth=912
MCWindowHeight=512
ProxyHostName=proxy.invalid
ProxyUsername=fixture
ProxyPassword=synthetic
MinMemoryAlloc=512
MaxMemoryAlloc=3072
OverrideLaunchCmd=true
PreLoadCmd=before
PreLaunchCommand=
PreLaunchCmd=unused
PostExitCmd=after
ResourceURL=https://resources.invalid
[Other]
MaxMemoryAlloc=retained
"#;
        std::fs::write(&cfg, source).unwrap();
        let values = read_config(&cfg).unwrap();
        assert_eq!(std::fs::read_to_string(&cfg).unwrap(), source);
        for (key, value) in [
            ("CentralModsDir", "old-mods"),
            ("LaunchMaximized", "false"),
            ("MinecraftWinWidth", "912"),
            ("MinecraftWinHeight", "512"),
            ("ProxyAddr", "proxy.invalid"),
            ("ProxyUser", "fixture"),
            ("ProxyPass", "synthetic"),
            ("MinMemAlloc", "512"),
            ("MaxMemAlloc", "3072"),
            ("OverrideCommands", "true"),
            ("PreLoadCommand", "before"),
            ("PreLaunchCommand", ""),
            ("PostExitCommand", "after"),
            ("ResourceURLOverride", "https://resources.invalid"),
            ("Other/MaxMemoryAlloc", "retained"),
        ] {
            assert_eq!(values[key], value);
        }
        assert!(!values.contains_key("PreLaunchCmd"));
        write_config(&cfg, &values).unwrap();
        assert_eq!(read_config(&cfg).unwrap(), values);
        assert!(
            !std::fs::read_to_string(&cfg)
                .unwrap()
                .contains("PreLaunchCmd=")
        );
    }

    #[test]
    fn prism_settings_maps_and_binary_columns_upgrade_once() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("instance.cfg");
        for version in ["1.1", "1.2"] {
            let raw = format!(
                r#"[General]
ConfigVersion={version}
Env=@Variant(\0\0\0\b\0\0\0\x2\0\0\0\x10\0Q\0\x41\0_\0\x46\0I\0R\0S\0T\0\0\0\n\0\0\0\n\0\x61\0l\0p\0h\0\x61\0\0\0\x12\0Q\0\x41\0_\0S\0\x45\0\x43\0O\0N\0\x44\0\0\0\n\0\0\0\b\0\x62\0\x65\0t\0\x61)
MainWindowGeometry=@ByteArray(YWJjZA==)

[UI]
Mods_Page\Columns="@ByteArray(\0\x1\x10 0\xf0\xff=;\\\r\n\b)"
"#
            );
            std::fs::write(&path, &raw).unwrap();
            let settings = read_config(&path).unwrap();
            assert_eq!(settings["ConfigVersion"], "1.3");
            assert_eq!(
                settings["Env"],
                r#"{"QA_FIRST":"alpha","QA_SECOND":"beta"}"#
            );
            assert_eq!(settings["UI/Mods_Page/Columns"], "AAEQIDDw/z07XA0KCA==");
            assert_eq!(settings["MainWindowGeometry"], "YWJjZA==");
            assert_eq!(std::fs::read_to_string(&path).unwrap(), raw);
            write_config(&path, &settings).unwrap();
            assert_eq!(read_config(&path).unwrap(), settings);
            assert!(
                !std::fs::read_to_string(&path)
                    .unwrap()
                    .contains("@Variant(")
            );
        }
        let values = parse_config(r#"[General]
ConfigVersion=1.2
Env="@Variant(\0\0\0\b\0\0\0\x6\0\0\0\x10\0Q\0\x41\0_\0\x42\0Y\0T\0\x45\0S\0\0\0\f\0\0\0\x4test\0\0\0\x12\0Q\0\x41\0_\0\x44\0O\0U\0\x42\0L\0\x45\0\0\0\x6?\xf4\0\0\0\0\0\0\0\0\0\x10\0Q\0\x41\0_\0\x45\0M\0P\0T\0Y\0\0\0\n\0\0\0\0\0\0\0\xe\0Q\0\x41\0_\0\x46\0L\0\x41\0G\0\0\0\x1\x1\0\0\0\x12\0Q\0\x41\0_\0N\0U\0M\0\x42\0\x45\0R\0\0\0\x2\0\0\0 \0\0\0\xe\0Q\0\x41\0_\0T\0\x45\0X\0T\0\0\0\n\0\0\0\x1e\x30r0d0X\0 \xd8=\xdc\x11\0 \0#\0\x61\0=\0,\0;\0\\\0\n\0$)"
"#).unwrap();
        let value: serde_json::Value = serde_json::from_str(&values["Env"]).unwrap();
        assert_eq!(
            value,
            serde_json::json!({
                "QA_BYTES":"test", "QA_DOUBLE":1.25, "QA_EMPTY":"", "QA_FLAG":true,
                "QA_NUMBER":32, "QA_TEXT":"ひつじ 🐑 #a=,;\\\n$"
            })
        );
        let empty = parse_config(
            r"ConfigVersion=1.1
Env=@Variant(\0\0\0\b\0\0\0\0)",
        )
        .unwrap();
        assert_eq!(empty["Env"], "{}");
        let literal = parse_config(
            r"ConfigVersion=1.2
Env=@@Variant(\0\0\0\b\0\0\0\0)",
        )
        .unwrap();
        assert!(literal["Env"].starts_with("@Variant("));
    }

    #[test]
    fn damaged_qsettings_map_never_returns_a_partial_environment() {
        let valid = decode(
            r"@Variant(\0\0\0\b\0\0\0\x2\0\0\0\x10\0Q\0\x41\0_\0\x46\0I\0R\0S\0T\0\0\0\n\0\0\0\n\0\x61\0l\0p\0h\0\x61\0\0\0\x12\0Q\0\x41\0_\0S\0\x45\0\x43\0O\0N\0\x44\0\0\0\n\0\0\0\b\0\x62\0\x65\0t\0\x61)",
            true,
        );
        for (end, _) in valid.char_indices() {
            let incomplete = format!("{})", &valid[..end]);
            if incomplete != valid {
                assert!(qsettings::environment(&incomplete).is_none());
            }
        }
        for invalid in [
            r"@Variant(\0\0\0\b\xff\xff\xff\xff)",
            r"@Variant(\0\0\0\b\0\0\0\x1\0\0\0\x1x\0\0\0\n\0\0\0\0)",
            r"@Variant(\0\0\0\b\0\0\0\0\0)",
            r"@Variant(\0\0\0\b\0\0\0\x1\0\0\0\x2\xd8\0\0\0\0\n\0\0\0\0)",
        ] {
            assert!(qsettings::environment(&decode(invalid, true)).is_none());
        }
    }

    #[test]
    fn saves_keep_unedited_typed_values_distinct_from_literal_strings() {
        let temp = tempfile::tempdir().unwrap();
        let original = r#"Blob="@ByteArray(\0\xaa\xbb\x11;\\#)"
Other=@Variant(\0\0\0\n\0\0\0\x02\0Q)
Empty=@Invalid()
Area=@Rect(11 22 33 44)
List=First, "Second, Third", Last
Literal=@@ByteArray(abc)
Repeated=@Variant(old)
Repeated=@@Variant(plain)
[Extra]
Sub\Binary=@ByteArray(\0\0\0\0)
[%25Folder]
State=@ByteArray(first)
[25Folder]
State=@ByteArray(second)
[%General]
State=@ByteArray(third)
"#;
        for name in ["sheeplauncher.cfg", "instance.cfg"] {
            let path = temp.path().join(name);
            for version in ["1.1", "1.2", "1.3"] {
                std::fs::write(
                    &path,
                    format!("[General]\nConfigVersion={version}\n{original}"),
                )
                .unwrap();
                let mut current = read_config(&path).unwrap();
                assert_eq!(current["Literal"], "@ByteArray(abc)");
                current.insert("name".into(), "Wool".into());
                current.insert("notes".into(), "@Variant(test)".into());
                write_config(&path, &current).unwrap();
                let saved = std::fs::read_to_string(&path).unwrap();
                for expected in original
                    .lines()
                    .filter(|line| *line != "Repeated=@Variant(old)")
                {
                    assert!(saved.lines().any(|line| line == expected), "{expected}");
                }
                assert!(saved.contains("notes=@@Variant(test)\n"));
                assert!(!saved.contains("Repeated=@Variant(old)"));
                assert_eq!(read_config(&path).unwrap(), current);
                current.insert("Blob".into(), "@ByteArray(new)".into());
                current.remove("Other");
                write_config(&path, &current).unwrap();
                let updated = std::fs::read_to_string(&path).unwrap();
                assert!(updated.contains("Blob=@@ByteArray(new)\n"));
                assert!(!updated.contains("Other="));
                assert!(!updated.contains("\\xaa"));
            }
        }
    }

    #[test]
    fn config_roundtrip_with_json_commands_notes_and_sections() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("instance.cfg");
        let values = Config::from([
            ("ConfigVersion".into(), "1.3".into()),
            ("Env".into(), r#"{"PATH":"/bin","JVM":"a=b"}"#.into()),
            ("notes".into(), " \n@literal# x\\y\t;=\"\n ".into()),
            ("name".into(), "@@🐑".into()),
            ("window/state/key".into(), "x".into()),
        ]);
        write_config(&file, &values).unwrap();
        assert_eq!(read_config(&file).unwrap(), values);
        let plain =
            parse_config("name=one\nname=two\\#sheep # comment\nEnv={\"key\":\"val\"}").unwrap();
        assert_eq!(plain["name"], "two#sheep");
        assert_eq!(plain["Env"], r#"{"key":"val"}"#);
    }

    #[test]
    fn isolated_roots_reject_symlinks_overlaps_and_parent_components() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        crate::platform_fs::symlink(root, root.join("link")).unwrap();
        for invalid in [
            "link",
            "link/y",
            "../elsewhere",
            "other/../x",
            "meta/a",
            ".hidden",
            "instances/extra",
            "/",
        ] {
            let extra = serde_json::json!([invalid]).to_string();
            assert!(
                instance_roots(
                    root,
                    &Config::from([("AdditionalInstanceDirs".into(), extra)]),
                    RootSource::Edited
                )
                .is_err()
            );
        }
        assert_eq!(
            instance_roots(root, &Config::new(), RootSource::Edited).unwrap(),
            vec![root.join("instances")]
        );
    }
    #[test]
    fn existing_directory_aliases_cannot_be_reused_as_roots_or_ancestors() {
        let temp = tempfile::tempdir().unwrap();
        let data = temp.path();
        std::fs::create_dir_all(data.join("Library/child")).unwrap();
        let folded = data.join("library").exists();
        for (primary, extra) in [
            ("Library", "library"),
            ("Library", "library/child"),
            ("library/child", "Library"),
        ] {
            let config = Config::from([
                ("InstanceDir".into(), primary.into()),
                (
                    "AdditionalInstanceDirs".into(),
                    serde_json::json!([extra]).to_string(),
                ),
            ]);
            assert_eq!(
                instance_roots(data, &config, RootSource::Edited).is_err(),
                folded
            );
        }
        let siblings = Config::from([
            ("InstanceDir".into(), "Library/child".into()),
            (
                "AdditionalInstanceDirs".into(),
                serde_json::json!(["library/other"]).to_string(),
            ),
        ]);
        assert!(
            ensure_instance_roots(data, &data.join("home"), &siblings, RootSource::Edited).unwrap()
        );
    }
}
