use super::*;
use crate::{
    Config,
    library::{LockedInstance, matches_path},
    metadata::supports_minecraft,
    settings::flag,
    storage::{
        documents::{Directory, Revision, Staged},
        encode_config, parse_config,
    },
};

const CONFLICTS_CHANGED: &str =
    "The loader conflicts changed. Go back and review the installation again.";

impl Profile {
    fn selection(&self, engine: &Engine, uid: &str, requested: &str) -> Reply<Value> {
        let base = self.base();
        if !self.official(uid)
            || !safe_name(requested)
            || requested.len() > 256
            || !loader_supported(uid, base)
        {
            return Err("Choose a supported component and version.".into());
        }
        let index = engine.metadata_list(uid, false)?;
        let selected = array(&index["versions"])
            .iter()
            .find(|entry| entry["version"] == requested)
            .ok_or("Load the component's version catalog before choosing a version.")?;
        if !valid_relationships(selected, ["requires", "conflicts"]) {
            return Err("Could not read component metadata.".into());
        }
        if !supports_minecraft(selected, base) {
            return Err(format!(
                "This version is incompatible with Minecraft {base}."
            ));
        }
        Ok(selected.clone())
    }

    fn conflicts(&self, selected: &Value) -> Vec<&Value> {
        let mut seen = HashSet::new();
        array(&selected["conflicts"])
            .iter()
            .filter_map(|conflict| {
                let uid = text(&conflict["uid"]);
                self.row(uid).filter(|r| enabled(r) && seen.insert(uid))
            })
            .collect()
    }

    fn stock(&self, row: &Value) -> bool {
        patch_path(&self.root, text(&row["uid"])).is_some_and(|f| !f.exists())
    }

    pub(super) fn preview(
        self,
        engine: &Engine,
        request: LoaderPreviewRequest,
    ) -> Reply<LoaderInstallPreview> {
        let LoaderPreviewRequest {
            uid,
            version: requested,
            ..
        } = request;
        if self.row(&uid).is_some() {
            return Err("Choose a loader that is not installed on this instance.".into());
        }
        let selected = self.selection(engine, &uid, &requested)?;
        let mut conflicts = Vec::new();
        for row in self.conflicts(&selected) {
            if !self.stock(row) {
                return Err(format!(
                    "Disable or remove {} before installing this version.",
                    name(row)
                ));
            }
            conflicts.push(LoaderConflict {
                uid: text(&row["uid"]).into(),
                name: name(row),
                version: stored_version(row).into(),
                can_disable: toggleable(row),
                can_uninstall: row["important"] != true,
            });
        }
        Ok(LoaderInstallPreview {
            root: self.root,
            pack_digest: self.pack_digest,
            uid,
            version: requested,
            conflicts,
        })
    }

    pub(super) fn recheck_selection(&self, uid: &str) -> Reply<()> {
        if patch_path(&self.root, uid).is_none_or(|file| file.exists())
            || !self.files.patches_current(&self.root)
        {
            return Err(CHANGED.into());
        }
        Ok(())
    }

    pub(super) fn set_version(
        &mut self,
        engine: &Engine,
        uid: &str,
        requested: &str,
        install: Option<(&LoaderInstallPreview, &BTreeMap<String, ConflictAction>)>,
    ) -> Reply<bool> {
        let selected = self.selection(engine, uid, requested)?;
        let minecraft_changed = uid == MC && requested != self.base();
        let conflicts = self.conflicts(&selected);
        if let Some((preview, actions)) = install {
            if self.row(uid).is_some()
                || preview.conflicts.len() != conflicts.len()
                || actions.len() != conflicts.len()
            {
                return Err(CONFLICTS_CHANGED.into());
            }
            for row in conflicts {
                let id = text(&row["uid"]);
                let conflict = preview
                    .conflicts
                    .iter()
                    .find(|c| c.uid == id)
                    .ok_or(CONFLICTS_CHANGED)?;
                let action = actions.get(id).ok_or(CONFLICTS_CHANGED)?;
                if !self.stock(row) || conflict.version != stored_version(row) {
                    return Err(CONFLICTS_CHANGED.into());
                }
                if !action.allowed(conflict) {
                    return Err("Choose an action available for each conflicting component.".into());
                }
            }
            self.rows
                .retain_mut(|row| match actions.get(text(&row["uid"])) {
                    Some(ConflictAction::Disable) => {
                        row["disabled"] = json!(true);
                        true
                    }
                    Some(ConflictAction::Uninstall) => false,
                    _ => true,
                });
        } else {
            if let Some(row) = conflicts.first() {
                return Err(format!(
                    "Disable or remove {} before installing this version.",
                    name(row)
                ));
            }
            if minecraft_changed {
                for row in &self.rows {
                    if enabled(row)
                        && loader(text(&row["uid"])).is_some()
                        && array(&row["cachedRequires"]).iter().any(|r| {
                            r["uid"] == MC
                                && !text(&r["equals"]).is_empty()
                                && r["equals"] != requested
                        })
                    {
                        return Err(format!(
                            "Disable or remove {} before changing Minecraft versions.",
                            name(row)
                        ));
                    }
                }
            }
            if patch_path(&self.root, uid).is_none_or(|p| p.exists()) {
                return Err("Revert this component's override before changing its version.".into());
            }
        }
        let replacing_dependency = if minecraft_changed {
            crate::metadata::reset_runtime_dependencies(
                engine,
                &self.root,
                &mut self.rows,
                requested,
                false,
                &|| engine.stopping(),
            )?
        } else {
            self.row(uid).is_some_and(|row| {
                row["dependencyOnly"] == true && stored_version(row) != requested
            })
        };
        let pos = self
            .rows
            .iter()
            .position(|r| r["uid"] == uid)
            .unwrap_or_else(|| {
                self.rows.push(json!({"uid":uid}));
                self.rows.len() - 1
            });
        let row = &mut self.rows[pos];
        if stored_version(row) != requested {
            row.as_object_mut().unwrap().remove("cachedVolatile");
        }
        row["version"] = json!(requested);
        row["cachedVersion"] = json!(requested);
        if uid == MC {
            row["important"] = json!(true);
        }
        if loader(uid).is_some() {
            row.as_object_mut().unwrap().remove("disabled");
        }
        for (key, cached) in [
            ("requires", "cachedRequires"),
            ("conflicts", "cachedConflicts"),
        ] {
            if array(&selected[key]).is_empty() {
                row.as_object_mut().unwrap().remove(cached);
            } else {
                row[cached] = selected[key].clone();
            }
        }
        Ok(replacing_dependency)
    }

    pub(super) fn save_minecraft(&mut self, engine: &Engine, locked: &LockedInstance) -> Reply<()> {
        let directory = Directory::open(&locked.path, CHANGED, BAD_PROFILE)?;
        if !matches_path(&directory.directory, &locked.path) || !locked.current() {
            return Err(CHANGED.into());
        }
        let pack = directory.read("mmc-pack.json")?.ok_or(CHANGED)?;
        if hex::encode(Sha256::digest(&pack.bytes)) != self.pack_digest {
            return Err(CHANGED.into());
        }
        let config = directory.read("instance.cfg")?.ok_or(CHANGED)?;
        let raw = parse_config(std::str::from_utf8(&config.bytes).map_err(|e| e.to_string())?)?;
        if raw.get("uuid") != locked.config.get("uuid") {
            return Err(CHANGED.into());
        }
        let updated = engine.version_settings(&locked.path, raw)?;
        let new_pack = directory.stage(self.encoded()?)?;
        let Some(updated) = updated else {
            directory.check("instance.cfg", Some(&config))?;
            new_pack.publish("mmc-pack.json", Some(&pack))?;
            return Ok(());
        };
        let new_config = directory.stage(encode_config(&updated)?)?;
        publish_minecraft(&directory, &pack, &config, new_pack, new_config)
    }
}

pub(super) fn publish_minecraft(
    directory: &Directory,
    pack: &Revision,
    config: &Revision,
    new_pack: Staged<'_>,
    new_config: Staged<'_>,
) -> Reply<()> {
    let rollback = directory.stage(pack.bytes.clone())?;
    let published = new_pack.publish("mmc-pack.json", Some(pack))?;
    if let Err(error) = new_config.publish("instance.cfg", Some(config)) {
        rollback
            .publish("mmc-pack.json", Some(&published))
            .map_err(|rollback_error| {
                format!("{error} Could not restore the component profile. {rollback_error}")
            })?;
        return Err(error);
    }
    Ok(())
}

impl Engine {
    fn version_settings(&self, path: &Path, mut raw: Config) -> Reply<Option<Config>> {
        let global = self.effective_global()?;
        let switch = flag(&global, "AutomaticJavaSwitch");
        let settings = Self::effective_for_profile(&raw, global, &self.local_profile(path));
        let latest = flag(&settings, "UseLatestMinecraftVersion");
        let automatic =
            switch && flag(&settings, "AutomaticJava") && flag(&settings, "OverrideJavaLocation");
        if latest {
            raw.insert("UseLatestMinecraftVersion".into(), "false".into());
        }
        if automatic {
            raw.insert("OverrideJavaLocation".into(), "false".into());
            raw.insert("JavaPath".into(), String::new());
        }
        Ok((latest || automatic).then_some(raw))
    }
}
