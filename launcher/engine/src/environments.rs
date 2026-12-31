use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use uuid::Uuid;

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum Layout {
    #[default]
    Grid,
    PrimaryWithSidebar,
    SideBySide,
    Stacked,
    Tabs,
}

impl Layout {
    pub const PRIMARY_WIDTH: f32 = 0.65;

    pub fn grid_rows<T>(items: &[T]) -> impl ExactSizeIterator<Item = &[T]> {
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
pub struct Player {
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
pub struct Environment {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon_key: Option<String>,
    #[serde(default, rename = "server", skip_serializing)]
    pub _legacy_server: Option<String>,
    #[serde(default, rename = "auto_connect", skip_serializing)]
    pub _legacy_auto_connect: bool,
    pub layout: Layout,
    pub players: Vec<Player>,
}

impl Default for Environment {
    fn default() -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            name: String::new(),
            group: None,
            icon_key: None,
            _legacy_server: None,
            _legacy_auto_connect: false,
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

impl Environment {
    pub fn validate(&self) -> Result<(), String> {
        if !valid_id(&self.id) {
            return Err("Invalid environment ID.".into());
        }
        if self.icon_key.as_deref().is_some_and(|key| !valid_name(key)) {
            return Err("Invalid environment icon.".into());
        }
        if !valid_name(&self.name) {
            return Err("Enter an environment name.".into());
        }
        if !self.players.iter().any(|p| p.enabled) {
            return Err("Enable at least one player.".into());
        }
        let mut ids = HashSet::new();
        let mut names = HashSet::new();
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

mod storage;
pub use storage::{
    Selection, change_group, create_definition, export_definition, load, save_definition,
    save_memberships,
};

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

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

    pub(super) fn example() -> Environment {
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
    fn environment_creation_and_membership_changes_preserve_other_edits() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        let mut original = example();
        original.group = Some("Earlier".into());
        let mut second = original.duplicate();
        create_definition(root, &original).unwrap();
        create_definition(root, &second).unwrap();
        let mut clash = original.clone();
        clash.name = "Collision".into();
        assert!(create_definition(root, &clash).is_err());
        let initial = vec![original.clone(), second.clone()];
        assert_eq!(load(root).unwrap(), initial);
        let repeated = vec![original.clone(), original.clone()];
        assert!(save_memberships(root, &repeated, Some("Changed")).is_err());
        assert_eq!(load(root).unwrap(), initial);
        second.name.push_str(" edited");
        save_definition(root, &initial[1], &second).unwrap();
        assert!(save_memberships(root, &initial, Some("Stale")).is_err());
        let mut renamed = initial[1].clone();
        renamed.name.push_str(" renamed");
        assert!(save_definition(root, &initial[1], &renamed).is_err());
        assert_eq!(load(root).unwrap(), vec![original.clone(), second.clone()]);
        save_memberships(root, &[original.clone(), second.clone()], Some("Moved")).unwrap();
        original.group = Some("Moved".into());
        second.group = Some("Moved".into());
        let moved = vec![original, second];
        assert_eq!(load(root).unwrap(), moved);
        save_memberships(root, &moved, None).unwrap();
        let reloaded = load(root).unwrap();
        assert_eq!(reloaded.len(), 2);
        assert!(reloaded.iter().all(|env| env.group.is_none()));
        assert_eq!(fs::read_dir(root).unwrap().count(), 2);
    }

    #[test]
    fn environments_reload_independently_and_invalid_edits_preserve_saved_data() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        let mut first = example();
        create_definition(root, &first).unwrap();
        let second = first.duplicate();
        assert_ne!(first.id, second.id);
        assert_ne!(first.players[0].id, second.players[0].id);
        create_definition(root, &second).unwrap();
        let original = first.clone();
        first.players.clear();
        assert!(save_definition(root, &original, &first).is_err());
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
    fn legacy_server_overrides_are_ignored_and_not_exported() {
        let mut doc =
            serde_json::from_str::<serde_json::Value>(&example().json().unwrap()).unwrap();
        doc["environment"]["server"] = "example.org:25565".into();
        doc["environment"]["auto_connect"] = true.into();
        let env = Environment::parse(&doc.to_string()).unwrap();
        for json in [env.json().unwrap(), env.export_json().unwrap()] {
            assert!(!json.contains("example.org"));
            assert!(!json.contains("auto_connect"));
        }
    }

    #[test]
    fn deleting_and_renaming_check_the_reviewed_file_and_revision() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("environments");
        let env = example();
        create_definition(&root, &env).unwrap();
        let file = root.join(format!("{}.json", env.id));
        let bytes = fs::read(&file).unwrap();
        for replace in [true, false] {
            let reviewed = Selection::capture(&root, &env).unwrap();
            if replace {
                fs::remove_file(&file).unwrap();
                fs::write(&file, &bytes).unwrap();
            } else {
                let mut changed = bytes.clone();
                changed.push(b' ');
                fs::write(&file, &changed).unwrap();
            }
            let expected = fs::read(&file).unwrap();
            assert!(reviewed.rename("Stale".into()).is_err());
            assert!(reviewed.delete().is_err());
            assert_eq!(fs::read(&file).unwrap(), expected);
        }
        let reviewed = Selection::capture(&root, &env).unwrap();
        reviewed.rename("New name".into()).unwrap();
        assert!(reviewed.delete().is_err());
        let fresh = load(&root).unwrap().remove(0);
        assert_eq!(fresh.name, "New name");
        Selection::capture(&root, &fresh).unwrap().delete().unwrap();
        assert!(load(&root).unwrap().is_empty());
        assert_eq!(fs::read_dir(&root).unwrap().count(), 0);
    }

    #[test]
    fn linked_or_replaced_environment_folders_never_redirect_an_edit() {
        use crate::platform_fs::symlink;

        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("environments");
        let moved = temp.path().join("moved");
        let env = example();
        create_definition(&root, &env).unwrap();
        let reviewed = Selection::capture(&root, &env).unwrap();
        fs::rename(&root, &moved).unwrap();
        symlink(&moved, &root).unwrap();
        assert!(load(&root).is_err());
        assert!(create_definition(&root, &env.duplicate()).is_err());
        assert!(reviewed.rename("Stale".into()).is_err());
        assert!(reviewed.delete().is_err());
        fs::remove_file(&root).unwrap();
        fs::create_dir(&root).unwrap();
        let name = format!("{}.json", env.id);
        fs::rename(moved.join(&name), root.join(&name)).unwrap();
        assert!(reviewed.delete().is_err());
        let fresh = Selection::capture(&root, &env).unwrap();
        fs::rename(root.join(&name), moved.join(&name)).unwrap();
        symlink(moved.join(&name), root.join(&name)).unwrap();
        assert!(fresh.delete().is_err());
        assert!(fresh.rename("Stale".into()).is_err());
        assert!(Selection::capture(&root, &env).is_err());
        assert_eq!(load(&moved).unwrap(), [env]);
        assert!(root.join(name).is_symlink());
    }

    #[test]
    fn exporting_cannot_replace_live_definitions_through_aliases() {
        use crate::platform_fs::symlink;

        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("environments");
        let mut source = example();
        source.group = Some("Local".into());
        let other = source.duplicate();
        create_definition(&root, &source).unwrap();
        create_definition(&root, &other).unwrap();
        let alias = temp.path().join("linked");
        symlink(&root, &alias).unwrap();
        for destination in [
            root.join(format!("{}.json", source.id)),
            alias.join(format!("{}.json", other.id)),
            alias.join("out.json"),
        ] {
            assert_eq!(
                export_definition(&root, &source, &destination).unwrap_err(),
                "Choose a folder outside the saved environments."
            );
        }
        let exported = temp.path().join("shared.json");
        fs::write(&exported, "previous").unwrap();
        export_definition(&root, &source, &exported).unwrap();
        assert_eq!(
            fs::read_to_string(exported).unwrap(),
            source.export_json().unwrap()
        );
        assert_eq!(load(&root).unwrap(), [source, other]);
        assert_eq!(fs::read_dir(&root).unwrap().count(), 2);
    }

    #[test]
    fn environments_guard_player_identity() {
        let mut value = example();
        let mut another = value.players[0].clone();
        another.name = "Player 2".into();
        value.players.push(another);
        assert!(value.validate().is_err());
        value.players[1].id = Uuid::new_v4().to_string();
        assert!(value.validate().is_ok());
        value.id = "../escape".into();
        assert!(value.validate().is_err());
    }
}
