use crate::archive::{Operation, fs::Folder, profile::valid_version};
use crate::{Config, CreationSettings, Engine, InstalledInstance, Reply, write_config};
use image::{DynamicImage, ImageFormat, ImageReader, RgbaImage};
use serde_json::{Value, json};
use std::io::{Cursor, Write};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use uuid::Uuid;

const INVALID: &str = "The FTB App folder has missing or invalid instance metadata.";
const MISSING: &str = "The selected FTB App instance folder is no longer available.";
const UNSAFE: &str = "FTB App instances containing links or special files cannot be imported.";

pub struct FtbAppCatalog<I> {
    pub directory: String,
    pub items: Vec<FtbAppInstance<I>>,
}

pub struct FtbAppInstance<I> {
    pub path: String,
    pub name: String,
    pub mc_version: String,
    pub version: String,
    pub loader: String,
    pub icon: Option<I>,
}

impl<I> FtbAppCatalog<I> {
    pub fn map_icons<T>(self, mut render: impl FnMut(I) -> T) -> FtbAppCatalog<T> {
        FtbAppCatalog {
            directory: self.directory,
            items: self
                .items
                .into_iter()
                .map(|item| FtbAppInstance {
                    path: item.path,
                    name: item.name,
                    mc_version: item.mc_version,
                    version: item.version,
                    loader: item.loader,
                    icon: item.icon.map(&mut render),
                })
                .collect(),
        }
    }
}

struct Pack {
    name: String,
    version: String,
    minecraft: String,
    loader: Option<Loader>,
    icon: Option<DynamicImage>,
    jvm: Option<String>,
    playtime: i64,
    unsupported: bool,
}

struct Loader {
    name: &'static str,
    uid: &'static str,
    version: String,
}

fn directory(path: &str) -> Option<String> {
    let path = Path::new(path);
    if !path.is_absolute() || path.is_symlink() {
        return None;
    }
    let canonical = path.canonicalize().ok()?;
    Folder::open(&canonical).ok()?;
    canonical.into_os_string().into_string().ok()
}

fn metadata(folder: &Folder, name: &str) -> Option<Value> {
    serde_json::from_slice(&folder.read(name, 1024 * 1024)?).ok()
}

fn loader(name: &str, version: &str) -> Option<Loader> {
    let version = version.trim();
    if !valid_version(version) {
        return None;
    }
    let (uid, name) = match name.trim().to_ascii_lowercase().as_str() {
        "forge" => ("net.minecraftforge", "Forge"),
        "neoforge" => ("net.neoforged", "NeoForge"),
        "fabric" => ("net.fabricmc.fabric-loader", "Fabric"),
        "quilt" => ("org.quiltmc.quilt-loader", "Quilt"),
        "liteloader" => ("com.mumfrey.liteloader", "LiteLoader"),
        _ => return None,
    };
    Some(Loader {
        uid,
        name,
        version: version.into(),
    })
}

fn version_loader(folder: &Folder) -> Option<Loader> {
    metadata(folder, "version.json")?["targets"]
        .as_array()?
        .iter()
        .find_map(|row| loader(row["name"].as_str()?, row["version"].as_str()?))
}

fn artwork(bytes: &[u8], format: Option<ImageFormat>) -> Option<DynamicImage> {
    let reader = match format {
        Some(format) => ImageReader::with_format(Cursor::new(bytes), format),
        None => ImageReader::new(Cursor::new(bytes))
            .with_guessed_format()
            .ok()?,
    };
    if !matches!(
        reader.format(),
        Some(ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::Gif | ImageFormat::WebP)
    ) {
        return None;
    }
    let mut reader = reader;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    reader.limits(limits);
    let image = reader.decode().ok()?;
    Some(if image.width() > 128 || image.height() > 128 {
        image.thumbnail(128, 128)
    } else {
        image
    })
}

fn icon(folder: &Folder, app: Option<&Folder>) -> Option<DynamicImage> {
    let limit = 8 * 1024 * 1024;
    if let Some(bytes) = folder.read("folder.jpg", limit)
        && let Some(image) = artwork(&bytes, None)
    {
        return Some(image);
    }
    let logo = app?.read("logo", limit)?;
    let (format, bytes) = logo.split_first()?;
    let format = [
        ImageFormat::Png,
        ImageFormat::Jpeg,
        ImageFormat::Gif,
        ImageFormat::WebP,
    ]
    .get(*format as usize)?;
    artwork(bytes, Some(*format))
}

fn jvm_args(args: &str) -> Option<String> {
    let args = crate::settings::jvm_args(args).ok()?;
    let args = args.trim();
    if args.len() > 65536 || args.contains('\0') {
        return None;
    }
    let blocked = [
        "@",
        "-javaagent:",
        "-agentlib:",
        "-agentpath:",
        "-Xrun",
        "-XX:OnError=",
        "-XX:OnOutOfMemoryError=",
        "-XX:Flags=",
        "-XX:VMOptionsFile=",
    ];
    let normalized = args.replace(['"', '\'', '\\'], "");
    if normalized
        .split_whitespace()
        .any(|token| blocked.iter().any(|prefix| token.starts_with(prefix)))
    {
        return None;
    }
    Some(args.to_owned())
}

impl Pack {
    fn read(folder: &Folder) -> Result<Self, String> {
        let data = metadata(folder, "instance.json").ok_or(INVALID)?;
        let text = |key: &str| data[key].as_str().unwrap_or_default().trim();
        let name = text("name");
        let minecraft = text("mcVersion");
        if name.is_empty()
            || name.encode_utf16().count() > 128
            || name.chars().any(|c| c < ' ')
            || !valid_version(minecraft)
        {
            return Err(INVALID.into());
        }
        let app = folder.child(".ftbapp").ok();
        let kind = text("modLoader");
        let loader = kind
            .split_once('-')
            .and_then(|(name, version)| loader(name, version))
            .or_else(|| app.as_ref().and_then(version_loader))
            .or_else(|| version_loader(folder));
        let unsupported =
            loader.is_none() && !kind.is_empty() && !kind.eq_ignore_ascii_case("vanilla");
        Ok(Self {
            name: name.into(),
            minecraft: minecraft.into(),
            version: text("version").chars().take(128).collect(),
            loader,
            icon: icon(folder, app.as_ref()),
            jvm: jvm_args(text("jvmArgs")),
            unsupported,
            playtime: (data["totalPlayTime"].as_i64().unwrap_or_default() / 1000).max(0),
        })
    }

    fn item(self, path: String) -> FtbAppInstance<RgbaImage> {
        let loader = self
            .loader
            .map(|l| format!("{} {}", l.name, l.version))
            .unwrap_or_default();
        FtbAppInstance {
            path,
            name: self.name,
            mc_version: self.minecraft,
            version: self.version,
            loader,
            icon: self.icon.map(|icon| icon.thumbnail(128, 128).into_rgba8()),
        }
    }

    fn write(&self, path: &Path, icon: Option<&str>) -> Reply<Option<String>> {
        let mut components =
            vec![json!({"uid":"net.minecraft","version":self.minecraft,"important":true})];
        if let Some(loader) = &self.loader {
            components.push(json!({"uid":loader.uid,"version":loader.version,"important":true}));
        }
        crate::write_atomic(
            &path.join("mmc-pack.json"),
            &serde_json::to_vec_pretty(&json!({"formatVersion":1,"components":components}))
                .unwrap(),
        )?;
        let mut config = Config::from([("totalTimePlayed".into(), self.playtime.to_string())]);
        let mut warnings = Vec::new();
        if let Some(args) = &self.jvm {
            if !args.is_empty() {
                config.insert("OverrideJavaArgs".into(), "true".into());
                config.insert("JvmArgs".into(), args.clone());
            }
        } else {
            warnings
                .push("The imported JVM arguments were invalid or unsupported and were skipped.");
        }
        if self.unsupported {
            warnings.push("The FTB App instance listed an unrecognized or invalid mod loader.");
        }
        if let Some(key) = icon {
            config.insert("iconKey".into(), key.into());
        }
        write_config(&path.join("instance.cfg"), &config)?;
        Ok((!warnings.is_empty()).then(|| warnings.join("\n")))
    }
}

fn contains(ancestor: &Path, path: &Path) -> bool {
    let Ok(root) = ancestor.metadata() else {
        return false;
    };
    path.ancestors().any(|p| {
        p.metadata()
            .is_ok_and(|m| m.dev() == root.dev() && m.ino() == root.ino())
    })
}

fn copy(source: &Folder, target: &Folder, depth: usize, op: &Operation) -> Result<(), String> {
    if depth >= 64 {
        return Err("The FTB App instance contains folders nested too deeply.".into());
    }
    for name in source.names()? {
        op.check()?;
        let meta = source
            .metadata(&name)
            .map_err(|_| "An FTB App instance file is no longer available.")?;
        if rustix::fs::FileType::from_raw_mode(meta.st_mode) == rustix::fs::FileType::Directory {
            let child = source.child(&name).map_err(|_| UNSAFE)?;
            let destination = target
                .create(&name)
                .map_err(|_| "Could not copy an FTB App instance folder.")?;
            copy(&child, &destination, depth + 1, op)?;
        } else {
            let input = source.file(&name).map_err(|_| UNSAFE)?;
            let info = input.metadata().map_err(|_| UNSAFE)?;
            let mut output = target
                .output(&name, 0o600 | (info.mode() & 0o100))
                .map_err(|_| "Could not create an imported FTB App instance file.")?;
            crate::archive::fs::copy_regular(input, &mut output, &|| op.check().is_err()).map_err(
                |_| "An FTB App instance file changed during import or could not be saved.",
            )?;
            if output.flush().is_err() {
                return Err(
                    "An FTB App instance file changed during import or could not be saved.".into(),
                );
            }
        }
    }
    Ok(())
}

impl Engine {
    fn ftb_location(&self) -> Option<String> {
        let base = if cfg!(target_os = "macos") {
            "Library/Application Support/.ftba"
        } else {
            ".ftba"
        };
        let root = Folder::open(&self.home.join(base)).ok()?;
        ["storage", "bin"].into_iter().find_map(|name| {
            let settings = metadata(&root.child(name).ok()?, "settings.json")?;
            directory(settings["instanceLocation"].as_str()?)
        })
    }

    pub fn instances_ftb_app_list(
        &self,
        requested: Option<PathBuf>,
    ) -> Reply<FtbAppCatalog<RgbaImage>> {
        let config_guard = self.library_mutation()?;
        let mut settings = self.global()?;
        let selected = if let Some(requested) = requested {
            let path = requested
                .to_str()
                .ok_or("Choose a folder with a name that can be represented in UTF-8.")?;
            let path = directory(path).ok_or("Choose a readable FTB App instances folder.")?;
            settings.insert("FTBAppInstancesPath".into(), path.clone());
            write_config(&self.data.join("sheeplauncher.cfg"), &settings)?;
            Some(path)
        } else {
            settings
                .get("FTBAppInstancesPath")
                .and_then(|s| directory(s))
        };
        drop(config_guard);
        let detected = self.ftb_location();
        let mut items = Vec::new();
        for path in selected.iter().chain(
            detected
                .iter()
                .filter(|path| Some(*path) != selected.as_ref()),
        ) {
            let path = Path::new(path);
            let Ok(root) = Folder::open(path) else {
                continue;
            };
            for name in root.names()? {
                if let Ok(child) = root.child(&name)
                    && let Ok(pack) = Pack::read(&child)
                {
                    let path = path
                        .join(name)
                        .into_os_string()
                        .into_string()
                        .map_err(|_| MISSING)?;
                    items.push(pack.item(path));
                }
            }
        }
        let directory = selected.or(detected).unwrap_or_default();
        Ok(FtbAppCatalog { directory, items })
    }

    pub(crate) fn import_ftb_app(
        &self,
        settings: &CreationSettings,
        path: &Path,
        operation: &Operation,
    ) -> Reply<InstalledInstance> {
        if settings.template_id.is_some() {
            return Err("Choose an FTB App instance as the import source.".into());
        }
        let source = path
            .to_str()
            .and_then(directory)
            .map(PathBuf::from)
            .ok_or(MISSING)?;
        let roots = self.roots()?;
        let root = settings
            .root
            .as_deref()
            .map(Path::new)
            .or_else(|| roots.first().map(PathBuf::as_path))
            .ok_or(MISSING)?;
        if contains(&source, root) || contains(&root.join(".tmp"), &source) {
            return Err(
                "Choose an available instance destination outside the FTB App source folder."
                    .into(),
            );
        }
        let mut icon = None;
        let mut result = self.stage_instance(settings, Some(operation), |path| {
            if contains(&source,path) || contains(path,&source) {
                return Err("The selected FTB App instance folder is unavailable or overlaps the import destination.".into());
            }
            let from = Folder::open(&source).map_err(|_| MISSING)?;
            let to = Folder::open(path).map_err(|_| MISSING)?;
            let pack = Pack::read(&from)?;
            let game = to.create("minecraft").map_err(|_| "Could not create a game folder for the FTB App instance.")?;
            copy(&from,&game,0,operation)?;
            let response = pack.write(path,None)?;
            icon = pack.icon;
            Ok(response)
        })?;
        if settings
            .icon
            .as_deref()
            .is_none_or(|icon| icon == "default")
            && let Some(icon) = icon
        {
            let installed = (|| -> Result<(), String> {
                let temp = tempfile::tempdir().map_err(|_| MISSING)?;
                let path = temp
                    .path()
                    .join(format!("ftb-app-{}.png", Uuid::new_v4().simple()));
                icon.save_with_format(&path, ImageFormat::Png)
                    .map_err(|_| MISSING)?;
                let imported = self.instances_icons_import(vec![path])?;
                self.set_icon_key(&result.id, imported.first_imported.ok_or(MISSING)?)?;
                Ok(())
            })();
            if installed.is_err() {
                let warning = result.warning.as_deref().unwrap_or_default();
                result.warning = Some(format!("{warning}\nThe FTB App instance was imported with the default sheep icon because its artwork could not be saved.").trim().to_owned());
            }
        }
        Ok(result)
    }
}
