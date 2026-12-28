use super::*;
use crate::metadata::files;
use std::{fs, path::Path};

impl Engine {
    pub(crate) fn linked_path(&self, instance: &Path, relative: &str) -> Result<PathBuf, String> {
        self.resolve_linked_path(instance, relative, false)
    }

    fn resolve_linked_path(
        &self,
        instance: &Path,
        relative: &str,
        generated_jar: bool,
    ) -> Result<PathBuf, String> {
        let Err(error) = files::child(instance, relative) else {
            return Ok(instance.join(relative));
        };
        if instance.is_symlink() || relative.split('/').any(|part| !crate::safe_name(part)) {
            return Err(error);
        }
        let config = crate::read_config(&instance.join("instance.cfg"))?;
        let links =
            serde_json::from_str::<Value>(setting(&config, "linkedInstances")).unwrap_or_default();
        let mut current = instance.to_owned();
        for part in relative.split('/') {
            current.push(part);
            if !current.is_symlink() {
                continue;
            }
            let target = fs::read_link(&current).map_err(|e| e.to_string())?;
            let prefix = current.strip_prefix(instance).map_err(|e| e.to_string())?;
            for id in array(&links).iter().filter_map(Value::as_str) {
                let Ok(source) = self.instance(id) else {
                    continue;
                };
                if source == instance || target != source.join(prefix) {
                    continue;
                }
                let verified = files::child(&source, relative)?;
                let generated_leaf = generated_jar && target == verified;
                if !target.try_exists().map_err(|e| e.to_string())? && !generated_leaf {
                    return Err("The linked instance content is missing.".into());
                }
                return Ok(verified);
            }
            return Err(error);
        }
        Err(error)
    }

    pub(super) fn game_path(&self, game: &Path, relative: &str) -> Result<PathBuf, String> {
        self.resolve_game_path(game, relative, false)
    }

    pub(super) fn linked_jar_output(&self, game: &Path) -> Result<PathBuf, String> {
        self.resolve_game_path(game, "bin/minecraft.jar", true)
    }

    fn resolve_game_path(
        &self,
        game: &Path,
        relative: &str,
        generated_jar: bool,
    ) -> Result<PathBuf, String> {
        let root = game.parent().ok_or("Missing game directory.")?;
        let name = game
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or("Invalid game directory.")?;
        self.resolve_linked_path(root, &format!("{name}/{relative}"), generated_jar)
    }
}
