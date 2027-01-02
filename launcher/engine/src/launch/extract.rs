use super::{Job, prepare::Artifacts};
use crate::{
    metadata::files,
    platform_fs::{Snapshot, open_directory},
    runtime::Java,
};
use std::{
    collections::BTreeSet,
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

#[derive(Default)]
pub(super) struct Cleanup {
    generated: Vec<(File, PathBuf)>,
    private_dirs: Vec<(File, PathBuf)>,
}

impl Cleanup {
    fn jar_target(&mut self, job: &Job) -> Result<PathBuf, String> {
        let game = &job.game;
        let linked_bin = game.join("bin").is_symlink();
        if !linked_bin && !game.join("bin/minecraft.jar").is_symlink() {
            return files::child(game, "bin/minecraft.jar");
        }

        if linked_bin && !job.engine.game_path(game, "bin")?.is_dir() {
            return Err("Invalid linked game directory.".into());
        }
        let original = job.engine.linked_jar_output(game)?;
        if original.exists() && !original.is_file() {
            return Err("Invalid linked Minecraft jar.".into());
        }
        let scratch = tempfile::Builder::new()
            .prefix(".sheep-launch-")
            .tempdir_in(game)
            .map_err(|e| e.to_string())?;
        let bin = scratch.path().join("bin");
        fs::create_dir(&bin).map_err(|e| e.to_string())?;
        let parent = open_directory(scratch.path()).map_err(|e| e.to_string())?;
        let child = open_directory(&bin).map_err(|e| e.to_string())?;
        self.private_dirs.push((parent, scratch.keep()));
        self.private_dirs.push((child, bin.clone()));
        Ok(bin.join("minecraft.jar"))
    }
}

impl Drop for Cleanup {
    fn drop(&mut self) {
        for (created, path) in &self.generated {
            if !crate::library::matches_path(created, path) {
                continue;
            }
            if path.is_dir() {
                let _ = fs::remove_dir_all(path);
            } else {
                let _ = fs::remove_file(path);
            }
        }
        for (created, path) in self.private_dirs.iter().rev() {
            if crate::library::matches_path(created, path) {
                let _ = fs::remove_dir(path);
            }
        }
    }
}

fn zip(path: &Path) -> Result<ZipArchive<File>, String> {
    let file = File::open(path).map_err(|e| e.to_string())?;
    ZipArchive::new(file).map_err(|e| e.to_string())
}

fn copy_data(
    input: &mut impl Read,
    output: &mut impl Write,
    cancelled: &dyn Fn() -> bool,
) -> Result<(), String> {
    let mut buffer = [0u8; 65536];
    loop {
        if cancelled() {
            return Err("Aborted".into());
        }
        let count = input.read(&mut buffer).map_err(|e| e.to_string())?;
        if count == 0 {
            return Ok(());
        }
        output
            .write_all(&buffer[..count])
            .map_err(|e| e.to_string())?;
    }
}

fn merge_local(
    job: &Job,
    source: &Path,
    writer: &mut ZipWriter<File>,
    entries: &mut BTreeSet<String>,
    cancelled: &dyn Fn() -> bool,
) -> Result<(), String> {
    let parent = source.parent().ok_or("Missing jar mod directory.")?;
    let mut pending = vec![source.to_owned()];
    while let Some(path) = pending.pop() {
        if cancelled() {
            return Err("Aborted".into());
        }
        let kind = fs::symlink_metadata(&path)
            .map_err(|e| e.to_string())?
            .file_type();
        if kind.is_dir() {
            for child in fs::read_dir(&path).map_err(|e| e.to_string())? {
                if cancelled() {
                    return Err("Aborted".into());
                }
                let child = child.map_err(|e| e.to_string())?;
                pending.push(child.path());
            }
            continue;
        }
        let input = if kind.is_symlink() {
            let relative = path
                .strip_prefix(&job.path)
                .ok()
                .and_then(Path::to_str)
                .filter(|name| name.starts_with("jarmods/"))
                .ok_or("Invalid jar mod file.")?;
            let source = job.engine.linked_path(&job.path, relative)?;
            if !source.is_file() {
                return Err("Invalid jar mod file.".into());
            }
            source
        } else if kind.is_file() {
            path.clone()
        } else {
            return Err("Invalid jar mod file.".into());
        };
        if path != source
            && path
                .file_name()
                .is_some_and(|s| s.as_encoded_bytes().starts_with(b"."))
        {
            continue;
        }
        let name = path
            .strip_prefix(parent)
            .ok()
            .and_then(Path::to_str)
            .filter(|name| name.split('/').all(crate::safe_name))
            .ok_or("Invalid jar mod filename.")?;
        if entries.insert(name.to_owned()) {
            let mut file = File::open(input).map_err(|e| e.to_string())?;
            writer
                .start_file(name, SimpleFileOptions::default())
                .map_err(|e| e.to_string())?;
            copy_data(&mut file, writer, cancelled)?;
        }
    }
    Ok(())
}

fn merge(
    job: &Job,
    dest: File,
    base: &Path,
    mods: &[PathBuf],
    cancelled: &dyn Fn() -> bool,
) -> Result<(), String> {
    let mut writer = ZipWriter::new(dest);
    let mut entries = BTreeSet::new();
    for source in mods
        .iter()
        .rev()
        .map(PathBuf::as_path)
        .chain(std::iter::once(base))
    {
        if cancelled() {
            return Err("Aborted".into());
        }
        if source != base
            && source
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("disabled"))
        {
            continue;
        }
        if source.is_symlink() {
            return Err("Invalid jar mod file.".into());
        }
        if source != base {
            let extension = source
                .extension()
                .and_then(|ext| ext.to_str())
                .unwrap_or_default();
            if source.is_dir() || !matches!(extension, "jar" | "zip" | "nilmod") {
                if !source.is_dir() && extension == "litemod" {
                    return Err("Unsupported jar mod type.".into());
                }
                merge_local(job, source, &mut writer, &mut entries, cancelled)?;
                continue;
            }
        }
        let mut zip = zip(source)?;
        for index in 0..zip.len() {
            if cancelled() {
                return Err("Aborted".into());
            }
            let file = zip.by_index_data(index).map_err(|e| e.to_string())?;
            let name = file.name().map_err(|e| e.to_string())?.into_owned();
            if file.is_dir()
                || (source == base && name.contains("META-INF"))
                || file.enclosed_name().is_none()
                || !entries.insert(name.clone())
            {
                continue;
            }
            writer
                .start_file(name, SimpleFileOptions::default())
                .map_err(|e| e.to_string())?;
            let mut file =
                crate::zip_entry::by_index(&mut zip, index).map_err(|e| e.to_string())?;
            copy_data(&mut file, &mut writer, cancelled)?;
        }
    }
    writer.finish().map_err(|e| e.to_string())?;
    Ok(())
}

impl Artifacts {
    pub(super) fn extract(
        &mut self,
        job: &Job,
        java: &Java,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Cleanup, String> {
        if cancelled() {
            return Err("Aborted".into());
        }
        let mut cleanup = Cleanup::default();
        if !self.jar_mods.is_empty() {
            job.current_config()?;
            let target = cleanup.jar_target(job)?;
            let bin = target.parent().unwrap();
            fs::create_dir_all(bin).map_err(|e| e.to_string())?;
            let directory = open_directory(bin).map_err(|e| e.to_string())?;
            let stamp = || match target.linked_snapshot() {
                Ok(info) if info.is_file() => {
                    use crate::platform_fs::MetadataExt;
                    Ok(Some((
                        crate::library::identity(&info),
                        info.len(),
                        info.ctime(),
                        info.ctime_nsec(),
                    )))
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
                _ => Err("Could not access the temporary Minecraft jar.".to_string()),
            };
            let before = stamp()?;
            let staged = tempfile::NamedTempFile::new_in(bin).map_err(|e| e.to_string())?;
            merge(
                job,
                staged.as_file().try_clone().map_err(|e| e.to_string())?,
                &self.main_jar,
                &self.jar_mods,
                cancelled,
            )?;
            if cancelled() {
                return Err("Aborted".into());
            }
            job.current_config()?;
            if !crate::library::matches_path(&directory, bin)
                || !crate::library::matches_path(staged.as_file(), staged.path())
                || stamp()? != before
            {
                return Err("The Minecraft jar changed during launch.".into());
            }
            let jar = if before.is_some() {
                staged.persist(&target)
            } else {
                staged.persist_noclobber(&target)
            }
            .map_err(|e| e.to_string())?;
            cleanup.generated.push((jar, target.clone()));
            self.main_jar = target;
        }
        if !self.natives.is_empty() {
            job.current_config()?;
            let dest = files::child(&job.path, "natives")?;
            if dest.is_dir() {
                fs::remove_dir_all(&dest).map_err(|e| e.to_string())?;
            }
            fs::create_dir(&dest).map_err(|e| e.to_string())?;
            cleanup.generated.push((
                open_directory(&dest).map_err(|e| e.to_string())?,
                dest.clone(),
            ));
            let rename_jni = java.major() >= 8;
            for source in &self.natives {
                let mut zip = zip(source)?;
                for index in 0..zip.len() {
                    if cancelled() {
                        return Err("Aborted".into());
                    }
                    let file = zip.by_index_data(index).map_err(|e| e.to_string())?;
                    let mut name = file.name().map_err(|e| e.to_string())?.into_owned();
                    if file.is_dir() {
                        continue;
                    }
                    if rename_jni && let Some(base) = name.strip_suffix(".jnilib") {
                        name = format!("{base}.dylib");
                    }
                    let mut file =
                        crate::zip_entry::by_index(&mut zip, index).map_err(|e| e.to_string())?;
                    let target = files::child(&dest, &name)?;
                    fs::create_dir_all(target.parent().unwrap()).map_err(|e| e.to_string())?;
                    let mut output = File::create(target).map_err(|e| e.to_string())?;
                    copy_data(&mut file, &mut output, cancelled)?;
                }
            }
        }
        Ok(cleanup)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use serde_json::json;

    #[cfg(unix)]
    fn archive(path: &Path, files: &[(&str, &[u8])]) {
        let mut writer = ZipWriter::new(File::create(path).unwrap());
        for (name, bytes) in files {
            writer
                .start_file(*name, SimpleFileOptions::default())
                .unwrap();
            writer.write_all(bytes).unwrap();
        }
        writer.finish().unwrap();
    }

    #[test]
    fn cleanup_ignores_files_and_directories_replaced_during_play() {
        let temp = tempfile::tempdir().unwrap();
        let jar = temp.path().join("minecraft.jar");
        let natives = temp.path().join("natives");
        fs::create_dir(&natives).unwrap();
        let cleanup = Cleanup {
            generated: vec![
                (File::create_new(&jar).unwrap(), jar.clone()),
                (open_directory(&natives).unwrap(), natives.clone()),
            ],
            private_dirs: Vec::new(),
        };
        fs::rename(&jar, temp.path().join("old.jar")).unwrap();
        fs::rename(&natives, temp.path().join("old")).unwrap();
        fs::write(&jar, b"replacement").unwrap();
        fs::create_dir(&natives).unwrap();
        fs::write(natives.join("user"), b"retained").unwrap();
        drop(cleanup);
        assert_eq!(fs::read(&jar).unwrap(), b"replacement");
        assert_eq!(fs::read(natives.join("user")).unwrap(), b"retained");
    }

    #[test]
    #[cfg(unix)]
    fn class_and_directory_mods_share_archive_priority_and_reject_links() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let base = root.join("base.jar");
        archive(
            &base,
            &[
                ("patch.class", b"base"),
                ("package/nested/file", b"original"),
            ],
        );
        let lower = root.join("older.jar");
        archive(
            &lower,
            &[("patch.class", b"older"), ("package/nested/file", b"older")],
        );
        let single = root.join("patch.class");
        fs::write(&single, b"single").unwrap();
        let folder = root.join("package");
        fs::create_dir_all(folder.join("nested")).unwrap();
        fs::write(folder.join("nested/file"), b"directory").unwrap();
        fs::write(folder.join(".DS_Store"), b"hidden").unwrap();
        let output = root.join("output.jar");
        let mods = [lower, single, folder.clone()];
        let (_temp, job, _) = super::super::tests::fixture();
        merge(
            &job,
            File::create_new(&output).unwrap(),
            &base,
            &mods,
            &|| false,
        )
        .unwrap();
        let mut merged = zip(&output).unwrap();
        assert_eq!(merged.len(), 2);
        for (name, expected) in [
            ("patch.class", "single"),
            ("package/nested/file", "directory"),
        ] {
            let mut text = String::new();
            merged
                .by_name(name)
                .unwrap()
                .read_to_string(&mut text)
                .unwrap();
            assert_eq!(text, expected);
        }
        std::os::unix::fs::symlink(&base, folder.join("link")).unwrap();
        assert!(
            merge(
                &job,
                File::create_new(root.join("invalid.jar")).unwrap(),
                &base,
                &mods,
                &|| false
            )
            .is_err()
        );
        assert_eq!(fs::read(&mods[1]).unwrap(), b"single");
    }

    #[test]
    #[cfg(unix)]
    fn recursive_jar_mods_read_only_recorded_links_and_leave_the_source_intact() {
        let (_temp, job, _) = super::super::tests::fixture();
        let source = job.engine.data.join("instances/Original");
        let folder = "jarmods/package/nested";
        for parent in [&source, &job.path] {
            fs::create_dir_all(parent.join(folder)).unwrap();
        }
        fs::write(source.join("instance.cfg"), "InstanceType=OneSix\n").unwrap();
        let config = job.path.join("instance.cfg");
        let mut settings = crate::read_config(&config).unwrap();
        settings.insert("linkedInstances".into(), json!(["Original"]).to_string());
        crate::write_config(&config, &settings).unwrap();
        let link = job.path.join(folder).join("probe.class");
        let input = source.join(folder).join("probe.class");
        fs::write(&input, b"linked").unwrap();
        std::os::unix::fs::symlink(&input, &link).unwrap();
        let java = Java {
            path: PathBuf::from("/bin/false"),
            version: "17".into(),
            arch: "aarch64".into(),
            vendor: "fixture".into(),
            runtime_home: None,
            warnings: String::new(),
        };
        let minecraft = json!({"uid":"net.minecraft","version":"1.5.2","mainJar":{"name":"qa:client:1","MMC-hint":"local"}});
        let profile = crate::metadata::Profile {
            components: vec![
                minecraft.clone(),
                json!({"uid":"qa.local","jarMods":[{"name":"qa:folder:1","MMC-hint":"local","MMC-filename":"package"}]}),
            ],
            minecraft,
            majors: vec![8],
            java_name: String::new(),
        };
        let prepare = || Artifacts::new(&job.engine, &job.path, &profile, &java, false).unwrap();
        let mut artifacts = prepare();
        fs::create_dir_all(artifacts.main_jar.parent().unwrap()).unwrap();
        archive(
            &artifacts.main_jar,
            &[("package/nested/probe.class", b"base")],
        );
        let cleanup = artifacts.extract(&job, &java, &|| false).unwrap();
        let mut payload = Vec::new();
        zip(&artifacts.main_jar)
            .unwrap()
            .by_name("package/nested/probe.class")
            .unwrap()
            .read_to_end(&mut payload)
            .unwrap();
        assert_eq!(payload, b"linked");
        drop(cleanup);
        assert!(!artifacts.main_jar.exists());
        fs::remove_file(&link).unwrap();
        std::os::unix::fs::symlink(source.join("instance.cfg"), &link).unwrap();
        assert!(prepare().extract(&job, &java, &|| false).is_err());
        assert!(!artifacts.main_jar.exists());
        assert_eq!(fs::read(input).unwrap(), b"linked");
    }

    #[test]
    #[cfg(unix)]
    fn linked_game_bin_uses_a_private_classpath_and_preserves_existing_links() {
        let (_temp, job, _) = super::super::tests::fixture();
        let source = job.engine.data.join("instances/Original");
        let game = source.join(".minecraft");
        let original = game.join("bin/minecraft.jar");
        fs::create_dir_all(game.join("bin")).unwrap();
        fs::write(&original, b"source").unwrap();
        fs::write(source.join("instance.cfg"), "InstanceType=OneSix\n").unwrap();
        let config = job.path.join("instance.cfg");
        let mut settings = crate::read_config(&config).unwrap();
        settings.insert("linkedInstances".into(), json!(["Original"]).to_string());
        crate::write_config(&config, &settings).unwrap();
        let java = Java {
            path: PathBuf::from("/bin/false"),
            version: "17".into(),
            arch: "aarch64".into(),
            vendor: "fixture".into(),
            runtime_home: None,
            warnings: String::new(),
        };
        let minecraft = json!({"uid":"net.minecraft","version":"1.5.2","mainJar":{"name":"qa:client:1","MMC-hint":"local"}});
        let profile = crate::metadata::Profile {
            components: vec![minecraft.clone()],
            minecraft,
            majors: vec![8],
            java_name: String::new(),
        };
        let prepare = || {
            let mut artifacts =
                Artifacts::new(&job.engine, &job.path, &profile, &java, false).unwrap();
            artifacts.jar_mods.push(job.path.join("patch.class"));
            artifacts
        };
        fs::write(job.path.join("patch.class"), b"patch").unwrap();
        let client = prepare().main_jar;
        fs::create_dir_all(client.parent().unwrap()).unwrap();
        archive(&client, &[("app.class", b"base")]);
        for relative in ["bin", "bin/minecraft.jar"] {
            let link = job.game.join(relative);
            fs::create_dir_all(link.parent().unwrap()).unwrap();
            std::os::unix::fs::symlink(game.join(relative), &link).unwrap();
            let mut artifacts = prepare();
            let cleanup = artifacts.extract(&job, &java, &|| false).unwrap();
            let target = &artifacts.main_jar;
            assert!(target.starts_with(&job.game.path) && target.ends_with("bin/minecraft.jar"));
            assert_ne!(target, &job.game.join("bin/minecraft.jar"));
            assert_eq!(zip(target).unwrap().len(), 2);
            let scratch = target.parent().unwrap().parent().unwrap();
            let command = job
                .game_command_with_jars(&java, &artifacts, &[], |file| Ok(job.path.join(file)))
                .unwrap();
            let mut args = command.get_args();
            args.find(|arg| *arg == "-cp").unwrap();
            assert_eq!(
                std::env::split_paths(args.next().unwrap()).last().unwrap(),
                *target
            );
            drop(cleanup);
            assert!(!scratch.exists());
            let attempted = std::cell::Cell::new(false);
            let cancelled = prepare().extract(&job, &java, &|| attempted.replace(true));
            assert!(matches!(cancelled,Err(reason) if reason=="Aborted"));
            assert!(fs::read_dir(&job.game.path).unwrap().all(|entry| {
                !entry
                    .unwrap()
                    .file_name()
                    .as_encoded_bytes()
                    .starts_with(b".sheep-launch-")
            }));
            let mut with_output = prepare();
            let cleanup = with_output.extract(&job, &java, &|| false).unwrap();
            let user_file = with_output.main_jar.with_file_name("extra");
            fs::write(&user_file, b"retained").unwrap();
            drop(cleanup);
            assert!(!with_output.main_jar.exists());
            assert_eq!(fs::read(&user_file).unwrap(), b"retained");
            fs::remove_file(&user_file).unwrap();
            fs::remove_dir(user_file.parent().unwrap()).unwrap();
            fs::remove_dir(user_file.parent().unwrap().parent().unwrap()).unwrap();
            assert_eq!(fs::read_link(&link).unwrap(), game.join(relative));
            assert_eq!(fs::read(&original).unwrap(), b"source");
            if relative == "bin/minecraft.jar" {
                fs::remove_file(&original).unwrap();
                assert!(job.engine.game_path(&job.game, relative).is_err());
                let mut next = prepare();
                let cleanup = next.extract(&job, &java, &|| false).unwrap();
                assert_ne!(next.main_jar, link);
                assert_eq!(zip(&next.main_jar).unwrap().len(), 2);
                assert!(!original.exists());
                drop(cleanup);
                assert!(!next.main_jar.exists());
                assert_eq!(fs::read_link(&link).unwrap(), original);
                assert!(!original.exists());
            }
            fs::remove_file(&link).unwrap();
            std::os::unix::fs::symlink(&client, &link).unwrap();
            assert!(prepare().extract(&job, &java, &|| false).is_err());
            fs::remove_file(&link).unwrap();
        }
    }

    #[test]
    #[cfg(unix)]
    fn merged_jar_and_native_extraction_respect_order_and_cleanup_on_cancel() {
        check_extraction(".minecraft");
    }

    #[test]
    #[cfg(unix)]
    fn jar_mod_and_native_files_stay_in_separate_roots_for_visible_game_directories() {
        check_extraction("minecraft");
    }

    #[cfg(unix)]
    fn check_extraction(folder: &str) {
        let (_temp, mut job, _) = super::super::tests::fixture();
        if folder == "minecraft" {
            fs::rename(&job.game, job.path.join(folder)).unwrap();
            job.game = super::super::GameDirectory::selected(&job.path, String::new()).unwrap();
        }
        assert_eq!(job.game.path, job.path.join(folder));
        let other = job.path.join("bin/minecraft.jar");
        fs::create_dir(job.path.join("bin")).unwrap();
        fs::write(&other, b"unrelated").unwrap();
        let target = job.game.join("bin/minecraft.jar");
        fs::create_dir(job.game.join("bin")).unwrap();
        fs::write(&target, b"stale").unwrap();
        let java = Java {
            path: PathBuf::from("/bin/false"),
            version: "17.0.1".into(),
            arch: "aarch64".into(),
            vendor: "fixture".into(),
            runtime_home: None,
            warnings: String::new(),
        };
        let minecraft = json!({"uid":"net.minecraft","version":"1.5.2","mainJar":{"name":"qa:client:1","MMC-hint":"local"}});
        let profile = crate::metadata::Profile {
            components: vec![minecraft.clone()],
            minecraft,
            majors: vec![8],
            java_name: String::new(),
        };
        let mut artifacts = Artifacts::new(&job.engine, &job.path, &profile, &java, false).unwrap();
        let client = artifacts.main_jar.clone();
        fs::create_dir_all(client.parent().unwrap()).unwrap();
        archive(
            &client,
            &[
                ("main.class", b"original"),
                ("META-INF/base.sf", b"old signatures"),
            ],
        );
        for (name, bytes) in [
            ("old.jar", b"old".as_slice()),
            ("new.jar", b"new".as_slice()),
            ("skip.jar.disabled", b"disabled".as_slice()),
        ] {
            let item = job.path.join(name);
            archive(
                &item,
                &[("main.class", bytes), ("META-INF/service", b"mod")],
            );
            artifacts.jar_mods.push(item);
        }
        let native = job.path.join("native.jar");
        archive(
            &native,
            &[
                ("libfixture.jnilib", b"fixture"),
                ("META-INF/native/libfixture.jnilib", b"nested"),
            ],
        );
        artifacts.natives.push(native);
        let cleanup = artifacts.extract(&job, &java, &|| false).unwrap();
        assert_eq!(fs::read(&other).unwrap(), b"unrelated");
        assert_eq!(artifacts.main_jar, target);
        let command = job
            .game_command_with_jars(&java, &artifacts, &[], |file| Ok(job.path.join(file)))
            .unwrap();
        let mut args = command.get_args();
        args.find(|arg| *arg == "-cp").unwrap();
        assert_eq!(
            std::env::split_paths(args.next().unwrap()).last(),
            Some(target.clone())
        );
        let mut merged = zip(&artifacts.main_jar).unwrap();
        let mut bytes = Vec::new();
        merged
            .by_name("main.class")
            .unwrap()
            .read_to_end(&mut bytes)
            .unwrap();
        assert_eq!(bytes, b"new");
        assert!(merged.by_name("META-INF/base.sf").is_err());
        assert!(merged.by_name("META-INF/service").is_ok());
        assert_eq!(
            fs::read(job.path.join("natives/libfixture.dylib")).unwrap(),
            b"fixture"
        );
        assert_eq!(
            fs::read(job.path.join("natives/META-INF/native/libfixture.dylib")).unwrap(),
            b"nested"
        );
        drop(merged);
        drop(cleanup);
        assert!(!job.path.join("natives").exists());
        assert!(!artifacts.main_jar.exists());
        artifacts.main_jar = client;
        artifacts.jar_mods.clear();
        let single = job.path.join("patch.class");
        fs::write(&single, vec![0; 131072]).unwrap();
        artifacts.jar_mods.push(single);
        let calls = std::cell::Cell::new(0);
        let result = artifacts.extract(&job, &java, &|| {
            calls.set(calls.get() + 1);
            calls.get() >= 5
        });
        assert!(matches!(result,Err(reason) if reason=="Aborted"));
        assert!(!target.exists());
        assert_eq!(fs::read(&other).unwrap(), b"unrelated");
        fs::write(&target, b"existing").unwrap();
        let calls = std::cell::Cell::new(0);
        let result = artifacts.extract(&job, &java, &|| {
            calls.set(calls.get() + 1);
            if calls.get() == 3 {
                fs::write(&target, b"replacement").unwrap();
            }
            false
        });
        assert!(matches!(result, Err(reason) if reason.contains("jar changed")));
        assert_eq!(fs::read(&target).unwrap(), b"replacement");
        assert_eq!(fs::read_dir(job.game.join("bin")).unwrap().count(), 1);
        fs::remove_file(&target).unwrap();
        std::os::unix::fs::symlink(&other, &target).unwrap();
        assert!(artifacts.extract(&job, &java, &|| false).is_err());
        assert!(target.is_symlink());
        assert_eq!(fs::read(&other).unwrap(), b"unrelated");
        fs::remove_file(&target).unwrap();
        fs::remove_dir(job.game.join("bin")).unwrap();
        std::os::unix::fs::symlink(job.path.join("bin"), job.game.join("bin")).unwrap();
        assert!(artifacts.extract(&job, &java, &|| false).is_err());
        assert_eq!(fs::read(&other).unwrap(), b"unrelated");
        artifacts.jar_mods.clear();
        let calls = std::cell::Cell::new(0);
        let result = artifacts.extract(&job, &java, &|| {
            calls.set(calls.get() + 1);
            calls.get() >= 3
        });
        assert!(matches!(result,Err(reason) if reason=="Aborted"));
        assert!(!job.path.join("natives").exists());
    }
}
