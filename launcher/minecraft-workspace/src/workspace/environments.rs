use super::Workspace;
pub(super) use sheep_engine::environments::{
    Environment, Layout, Player, Selection, change_group, create_definition, save_memberships,
};
use sheep_engine::environments::{load, save_definition};

pub(super) struct PendingEnvironment {
    pub id: String,
    pub group: String,
    pub preview: super::creation::feedback::CreationPreview,
}

impl Workspace {
    pub(super) fn environment_icon_key<'a>(&'a self, env: &'a Environment) -> &'a str {
        if let Some(key) = &env.icon_key {
            return key;
        }
        env.players
            .first()
            .and_then(|player| {
                self.instances
                    .iter()
                    .find(|instance| instance.uuid == player.instance_uuid)
            })
            .map_or("grass", |instance| self.displayed_icon_key(instance))
    }

    pub(super) fn refresh_environment_cards(
        &mut self,
        cx: &mut gpui::Context<Self>,
    ) -> Result<(), String> {
        self.environment_cards = self.environments()?;
        cx.notify();
        Ok(())
    }

    pub(super) fn update_environment_card(
        &mut self,
        id: &str,
        edit: impl FnOnce(&mut Environment),
        cx: &mut gpui::Context<Self>,
    ) -> Result<(), String> {
        let original = self
            .environment_cards
            .iter()
            .find(|env| env.id == id)
            .ok_or("Environment not found.")?;
        let mut updated = original.clone();
        edit(&mut updated);
        self.save_environment(Some(original), &updated)?;
        self.refresh_environment_cards(cx)
    }

    pub(super) fn check_environment_group(&self, group: Option<&str>) -> Result<(), String> {
        if group.is_some() && group == self.sheep.changing_group.as_deref() {
            return Err("Wait for the group change to finish and try again.".into());
        }
        Ok(())
    }

    pub(super) fn select_environment(&self, env: &Environment) -> Result<Selection, String> {
        Selection::capture(&self.environment_directory()?, env)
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

    pub(super) fn environment_directory(&self) -> Result<std::path::PathBuf, String> {
        self.workspace_store()
            .map(|s| s.root.join("environments"))
            .ok_or_else(|| "The library is unavailable.".to_string())
    }
    pub(super) fn environments(&self) -> Result<Vec<Environment>, String> {
        load(&self.environment_directory()?)
    }
    pub(super) fn save_environment(
        &self,
        original: Option<&Environment>,
        env: &Environment,
    ) -> Result<(), String> {
        self.check_environment_group(env.group.as_deref())?;
        if let Some(saved) = original {
            self.check_environment_group(saved.group.as_deref())?;
        }
        if env
            .group
            .as_ref()
            .is_some_and(|group| !self.groups.contains_key(group))
        {
            return Err("Choose an available group.".into());
        }
        let root = self.environment_directory()?;
        match original {
            Some(saved) => save_definition(&root, saved, env),
            None => create_definition(&root, env),
        }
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
