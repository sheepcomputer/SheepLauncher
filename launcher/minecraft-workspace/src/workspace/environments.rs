use super::Workspace;
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, fs, io, path::Path};
use uuid::Uuid;

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub(super) enum Layout {
    #[default]
    Grid,
    PrimaryWithSidebar,
    SideBySide,
    Stacked,
    Tabs,
}

impl Layout {
    pub(super) const PRIMARY_WIDTH: f32 = 0.65;

    pub(super) fn grid_rows<T>(items: &[T]) -> impl ExactSizeIterator<Item = &[T]> {
        let columns = items.len().isqrt();
        let columns = columns + usize::from(columns * columns < items.len());
        let rows = items.len().div_ceil(columns.max(1));
        let mut remaining = items;
        (0..rows).rev().map(move |remaining_rows| {
            let count = remaining_rows + 1;
            let (row, rest) = remaining.split_at(remaining.len().div_ceil(count));
            remaining = rest;
            row
        })
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(super) struct Player {
    pub id: String,
    pub name: String,
    pub instance_uuid: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub account_id: Option<String>,
    pub enabled: bool,
}

impl Default for Player {
    fn default() -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            name: "Player 1".into(),
            instance_uuid: String::new(),
            account_id: None,
            enabled: true,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(super) struct Environment {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    pub server: Option<String>,
    pub auto_connect: bool,
    pub layout: Layout,
    pub players: Vec<Player>,
}

impl Default for Environment {
    fn default() -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            name: String::new(),
            group: None,
            server: None,
            auto_connect: false,
            layout: Layout::default(),
            players: vec![Player::default()],
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    schema_version: u32,
    environment: Environment,
}

fn valid_id(id: &str) -> bool {
    Uuid::parse_str(id).is_ok_and(|value| !value.is_nil() && value.to_string() == id)
}

fn valid_name(name: &str) -> bool {
    !name.trim().is_empty() && !name.contains(char::is_control)
}

fn valid_server(address: &str) -> bool {
    if address.is_empty()
        || address.len() > 255
        || address.ends_with(':')
        || address.contains(['/', '@', '?', '#', '\\', '%'])
        || address.contains(char::is_whitespace)
        || address.contains(char::is_control)
    {
        return false;
    }
    url::Url::parse(&format!("minecraft://{address}")).is_ok_and(|url| {
        url.host_str()
            .is_some_and(|host| !host.is_empty() && host != ".")
            && url.port() != Some(0)
    })
}

impl Environment {
    pub fn validate(&self) -> Result<(), String> {
        if !valid_id(&self.id) {
            return Err("Invalid environment ID.".into());
        }
        if !valid_name(&self.name) {
            return Err("Enter an environment name.".into());
        }
        if self
            .server
            .as_deref()
            .is_some_and(|server| !valid_server(server))
        {
            return Err("Enter a server address such as example.org or example.org:25565.".into());
        }
        if !self.players.iter().any(|p| p.enabled) {
            return Err("Enable at least one player.".into());
        }
        let mut ids = HashSet::new();
        let mut names = HashSet::new();
        let mut accounts = HashSet::new();
        for player in &self.players {
            if !valid_id(&player.id) || !ids.insert(&player.id) {
                return Err("Invalid or repeated player ID.".into());
            }
            if !valid_name(&player.name) || !names.insert(player.name.trim().to_lowercase()) {
                return Err("Give each player a unique name.".into());
            }
            if player.instance_uuid.trim().is_empty() {
                return Err(format!("Choose an instance for {}.", player.name));
            }
            if self.server.is_some()
                && self.auto_connect
                && player.enabled
                && let Some(id) = &player.account_id
                && !accounts.insert(id)
            {
                return Err(
                    "Choose a different account for each player joining the server.".into(),
                );
            }
        }
        Ok(())
    }

    fn refresh_ids(&mut self) {
        self.id = Uuid::new_v4().to_string();
        for player in &mut self.players {
            player.id = Uuid::new_v4().to_string();
        }
    }

    pub fn duplicate(&self) -> Self {
        let mut copy = self.clone();
        copy.refresh_ids();
        copy.name = format!("{} Copy", self.name);
        copy
    }

    fn json(&self) -> Result<String, String> {
        self.validate()?;
        serde_json::to_string_pretty(&Document {
            schema_version: 1,
            environment: self.clone(),
        })
        .map_err(|e| e.to_string())
    }

    fn parse(input: &str) -> Result<Self, String> {
        let doc: Document =
            serde_json::from_str(input).map_err(|_| "Invalid environment file.".to_string())?;
        if doc.schema_version != 1 {
            return Err("Unsupported environment file version.".into());
        }
        doc.environment.validate()?;
        Ok(doc.environment)
    }

    pub fn export_json(&self) -> Result<String, String> {
        let mut portable = self.clone();
        portable.group = None;
        for player in &mut portable.players {
            player.account_id = None;
        }
        portable.json()
    }

    pub fn import_json(input: &str) -> Result<Self, String> {
        let mut value = Self::parse(input)?;
        value.refresh_ids();
        value.group = None;
        for player in &mut value.players {
            player.account_id = None;
        }
        Ok(value)
    }
}

fn load(root: &Path) -> Result<Vec<Environment>, String> {
    let entries = match fs::read_dir(root) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.to_string()),
    };
    let mut result = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        if path.extension().is_none_or(|ext| ext != "json")
            || !entry.file_type().is_ok_and(|ft| ft.is_file())
        {
            continue;
        }
        let Some(id) = path
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|id| valid_id(id))
        else {
            continue;
        };
        let contents = fs::read_to_string(&path).map_err(|e| e.to_string())?;
        match Environment::parse(&contents) {
            Ok(value) if value.id == id => result.push(value),
            _ => eprintln!("Skipped an unreadable environment definition."),
        }
    }
    result.sort_by_cached_key(|env| env.name.to_lowercase());
    Ok(result)
}

fn persist(root: &Path, env: &Environment) -> Result<(), String> {
    let data = env.json()?;
    fs::create_dir_all(root).map_err(|e| e.to_string())?;
    let mut file = tempfile::NamedTempFile::new_in(root).map_err(|e| e.to_string())?;
    io::Write::write_all(&mut file, data.as_bytes()).map_err(|e| e.to_string())?;
    file.persist(root.join(format!("{}.json", env.id)))
        .map_err(|e| e.to_string())?;
    Ok(())
}

impl Workspace {
    pub(super) fn refresh_environment_cards(
        &mut self,
        cx: &mut gpui::Context<Self>,
    ) -> Result<(), String> {
        self.environment_cards = self.environments()?;
        cx.notify();
        Ok(())
    }

    fn update_environment_card(
        &mut self,
        id: &str,
        edit: impl FnOnce(&mut Environment),
        cx: &mut gpui::Context<Self>,
    ) -> Result<(), String> {
        let mut env = self
            .environment_cards
            .iter()
            .find(|env| env.id == id)
            .cloned()
            .ok_or("Environment not found.")?;
        edit(&mut env);
        self.save_environment(&env)?;
        self.refresh_environment_cards(cx)
    }

    pub(super) fn rename_environment_target(
        &mut self,
        id: &str,
        name: String,
        cx: &mut gpui::Context<Self>,
    ) -> Result<(), String> {
        self.update_environment_card(id, |env| env.name = name, cx)
    }

    pub(super) fn move_environment(
        &mut self,
        id: &str,
        group: Option<String>,
        cx: &mut gpui::Context<Self>,
    ) {
        if group
            .as_ref()
            .is_some_and(|name| !self.groups.contains_key(name))
        {
            return;
        }
        if let Err(error) = self.update_environment_card(id, |env| env.group = group, cx) {
            self.report_error(error, cx);
        }
    }

    pub(super) fn regroup_environments(
        &mut self,
        old: &str,
        new: Option<String>,
        cx: &mut gpui::Context<Self>,
    ) {
        if new.as_deref() == Some(old)
            || !self
                .environment_cards
                .iter()
                .any(|env| env.group.as_deref() == Some(old))
        {
            return;
        }
        let mut failure = None;
        for env in self
            .environment_cards
            .iter()
            .filter(|env| env.group.as_deref() == Some(old))
        {
            let mut updated = env.clone();
            updated.group.clone_from(&new);
            if let Err(error) = self.save_environment(&updated) {
                failure = Some(format!("Could not move {}: {error}", env.name));
            }
        }
        if let Err(error) = self.refresh_environment_cards(cx) {
            failure = Some(error);
        }
        if let Some(error) = failure {
            self.report_error(error, cx);
        }
    }

    fn environment_directory(&self) -> Result<std::path::PathBuf, String> {
        self.workspace_store()
            .map(|s| s.root.join("environments"))
            .ok_or_else(|| "The library is unavailable.".to_string())
    }
    pub(super) fn environments(&self) -> Result<Vec<Environment>, String> {
        load(&self.environment_directory()?)
    }
    pub(super) fn save_environment(&self, env: &Environment) -> Result<(), String> {
        persist(&self.environment_directory()?, env)
    }
    pub(super) fn delete_environment(&self, id: &str) -> Result<(), String> {
        if !valid_id(id) {
            return Err("Invalid environment ID.".into());
        }
        fs::remove_file(self.environment_directory()?.join(format!("{id}.json")))
            .map_err(|e| e.to_string())
    }
}

impl Workspace {
    pub(super) fn environment_memory(&self, players: &[Player]) -> (u64, u64, u64) {
        let sessions = self.sessions.iter().map(|session| session.uuid.as_str());
        let requested = players
            .iter()
            .filter(|p| p.enabled)
            .map(|p| p.instance_uuid.as_str());
        let (min, max) = sessions
            .chain(requested)
            .filter_map(|id| self.instances.iter().find(|i| i.uuid == id))
            .fold((0u64, 0u64), |(min, max), i| {
                (
                    min.saturating_add(i.min_mib.unwrap_or(self.sheep.default_min_mib)),
                    max.saturating_add(i.max_mib.unwrap_or(self.sheep.default_max_mib)),
                )
            });
        (min, max, self.sheep.system_memory_mib)
    }

    pub(super) fn check_environment_memory(&self, players: &[Player]) -> Result<(), String> {
        let (min, _, total) = self.environment_memory(players);
        if total > 0 && min > total {
            return Err(format!(
                "Running and selected games need at least {min} MiB of Java memory. This computer has {total} MiB. Reduce the minimum memory or start fewer players."
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn environment_grid_balances_in_launch_order() {
        for (count, expected) in [
            (0, vec![]),
            (1, vec![1]),
            (3, vec![2, 1]),
            (5, vec![3, 2]),
            (7, vec![3, 2, 2]),
            (10, vec![4, 3, 3]),
        ] {
            let items: Vec<_> = (0..count).collect();
            assert_eq!(
                Layout::grid_rows(&items)
                    .map(<[_]>::len)
                    .collect::<Vec<_>>(),
                expected
            );
            assert!(Layout::grid_rows(&items).flatten().eq(items.iter()));
        }
    }

    fn example() -> Environment {
        let mut value = Environment {
            name: "Multiplayer Testing".into(),
            layout: Layout::PrimaryWithSidebar,
            ..Default::default()
        };
        value.players[0].instance_uuid = "fixture".into();
        value.players[0].account_id = Some("fixture-profile".into());
        value
    }

    #[test]
    fn library_group_is_local_and_legacy_environments_start_ungrouped() {
        let mut env = example();
        let legacy = env.json().unwrap();
        assert!(!legacy.contains("\"group\""));
        assert_eq!(Environment::parse(&legacy).unwrap().group, None);
        env.group = Some("Local group".into());
        assert_eq!(Environment::parse(&env.json().unwrap()).unwrap(), env);
        assert_eq!(env.duplicate().group, env.group);
        assert!(!env.export_json().unwrap().contains("Local group"));
        assert_eq!(
            Environment::import_json(&env.json().unwrap())
                .unwrap()
                .group,
            None
        );
    }

    #[test]
    fn environments_reload_independently_and_invalid_edits_preserve_saved_data() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        let mut first = example();
        persist(root, &first).unwrap();
        let second = first.duplicate();
        assert_ne!(first.id, second.id);
        assert_ne!(first.players[0].id, second.players[0].id);
        persist(root, &second).unwrap();
        let original = first.clone();
        first.players.clear();
        assert!(persist(root, &first).is_err());
        fs::write(root.join(format!("{}.json", Uuid::new_v4())), b"invalid").unwrap();
        assert_eq!(load(root).unwrap(), vec![original, second]);
    }

    #[test]
    fn environments_share_layout_without_account_assignments_or_reusing_runtime_ids() {
        let mut original = example();
        for layout in [
            Layout::Grid,
            Layout::SideBySide,
            Layout::Stacked,
            Layout::PrimaryWithSidebar,
            Layout::Tabs,
        ] {
            original.layout = layout;
            let json = original.export_json().unwrap();
            assert!(!json.contains("fixture-profile"));
            assert!(!json.contains("account_id"));
            let imported = Environment::import_json(&json).unwrap();
            assert_eq!(imported.layout, layout);
            assert_ne!(imported.id, original.id);
            assert_ne!(imported.players[0].id, original.players[0].id);
            assert_eq!(imported.players[0].instance_uuid, "fixture");
            assert!(imported.players[0].account_id.is_none());
        }
        let local = original.json().unwrap();
        assert!(
            Environment::import_json(&local).unwrap().players[0]
                .account_id
                .is_none()
        );
        let mut doc: serde_json::Value = serde_json::from_str(&local).unwrap();
        doc["schema_version"] = 2.into();
        assert!(Environment::import_json(&doc.to_string()).is_err());
        doc["schema_version"] = 1.into();
        doc["environment"]["players"][0]["role"] = "admin".into();
        assert!(Environment::import_json(&doc.to_string()).is_err());
    }

    #[test]
    fn environments_guard_player_identity_and_remote_targets() {
        let mut value = example();
        let mut another = value.players[0].clone();
        another.name = "Player 2".into();
        value.players.push(another);
        assert!(value.validate().is_err());
        value.players[1].id = Uuid::new_v4().to_string();
        assert!(value.validate().is_ok());
        value.server = Some("play.example.org:25565".into());
        value.auto_connect = true;
        assert!(value.validate().is_err());
        value.players[1].enabled = false;
        assert!(value.validate().is_ok());
        for target in [
            "",
            ":25565",
            "example.org:0",
            "example.org:65536",
            "example.org:",
            "user@example.org",
            "https://example.org",
            "example.org/a",
            "two hosts",
        ] {
            assert!(!valid_server(target), "{target}");
        }
        for target in [
            "localhost",
            "127.0.0.1:1234",
            "[::1]:25565",
            "play.example.org",
        ] {
            assert!(valid_server(target), "{target}");
        }
        value.id = "../escape".into();
        assert!(value.validate().is_err());
    }
}
