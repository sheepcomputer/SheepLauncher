use super::prepare::Artifacts;
use crate::{metadata::files, runtime::Java};
use std::{
    collections::BTreeSet,
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

pub(super) struct Cleanup(Vec<(File, PathBuf)>);

impl Drop for Cleanup {
    fn drop(&mut self) {
        for (created, path) in &self.0 {
            if !crate::library::matches_path(created, path) {
                continue;
            }
            if path.is_dir() {
                let _ = fs::remove_dir_all(path);
            } else {
                let _ = fs::remove_file(path);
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
                if child.file_name().as_encoded_bytes().starts_with(b".")
                    && child.file_type().map_err(|e| e.to_string())?.is_file()
                {
                    continue;
                }
                pending.push(child.path());
            }
            continue;
        }
        if !kind.is_file() {
            return Err("Invalid jar mod file.".into());
        }
        let name = path
            .strip_prefix(parent)
            .ok()
            .and_then(Path::to_str)
            .filter(|name| name.split('/').all(crate::safe_name))
            .ok_or("Invalid jar mod filename.")?;
        if entries.insert(name.to_owned()) {
            let mut file = File::open(&path).map_err(|e| e.to_string())?;
            writer
                .start_file(name, SimpleFileOptions::default())
                .map_err(|e| e.to_string())?;
            copy_data(&mut file, writer, cancelled)?;
        }
    }
    Ok(())
}

fn merge(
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
                merge_local(source, &mut writer, &mut entries, cancelled)?;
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
        path: &Path,
        java: &Java,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Cleanup, String> {
        if cancelled() {
            return Err("Aborted".into());
        }
        let mut cleanup = Cleanup(Vec::new());
        if !self.jar_mods.is_empty() {
            let target = files::child(path, "bin/minecraft.jar")?;
            fs::create_dir_all(target.parent().unwrap()).map_err(|e| e.to_string())?;
            if target.exists() {
                fs::remove_file(&target).map_err(|e| e.to_string())?;
            }
            let jar = File::create_new(&target).map_err(|e| e.to_string())?;
            cleanup
                .0
                .push((jar.try_clone().map_err(|e| e.to_string())?, target.clone()));
            merge(jar, &self.main_jar, &self.jar_mods, cancelled)?;
            self.main_jar = target;
        }
        if !self.natives.is_empty() {
            let dest = files::child(path, "natives")?;
            if dest.is_dir() {
                fs::remove_dir_all(&dest).map_err(|e| e.to_string())?;
            }
            fs::create_dir(&dest).map_err(|e| e.to_string())?;
            cleanup
                .0
                .push((File::open(&dest).map_err(|e| e.to_string())?, dest.clone()));
            for source in &self.natives {
                let mut zip = zip(source)?;
                for index in 0..zip.len() {
                    if cancelled() {
                        return Err("Aborted".into());
                    }
                    let file = zip.by_index_data(index).map_err(|e| e.to_string())?;
                    let mut name = file.name().map_err(|e| e.to_string())?.into_owned();
                    if file.is_dir() || name.starts_with("META-INF/") {
                        continue;
                    }
                    if java.major() >= 8 && name.ends_with(".jnilib") {
                        name = name.trim_end_matches(".jnilib").to_owned() + ".dylib";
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
    use serde_json::json;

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
        let cleanup = Cleanup(vec![
            (File::create_new(&jar).unwrap(), jar.clone()),
            (File::open(&natives).unwrap(), natives.clone()),
        ]);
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
        merge(File::create_new(&output).unwrap(), &base, &mods, &|| false).unwrap();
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
    fn merged_jar_and_native_extraction_respect_order_and_cleanup_on_cancel() {
        let (_temp, job, _) = super::super::tests::fixture();
        let java = Java {
            path: PathBuf::from("/bin/false"),
            version: "17.0.1".into(),
            arch: "aarch64".into(),
            vendor: "fixture".into(),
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
        archive(&native, &[("libfixture.jnilib", b"fixture")]);
        artifacts.natives.push(native);
        let cleanup = artifacts.extract(&job.path, &java, &|| false).unwrap();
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
        let result = artifacts.extract(&job.path, &java, &|| {
            calls.set(calls.get() + 1);
            calls.get() >= 5
        });
        assert!(matches!(result,Err(reason) if reason=="Aborted"));
        assert!(!job.path.join("bin/minecraft.jar").exists());
        artifacts.jar_mods.clear();
        let calls = std::cell::Cell::new(0);
        let result = artifacts.extract(&job.path, &java, &|| {
            calls.set(calls.get() + 1);
            calls.get() >= 3
        });
        assert!(matches!(result,Err(reason) if reason=="Aborted"));
        assert!(!job.path.join("natives").exists());
    }
}
