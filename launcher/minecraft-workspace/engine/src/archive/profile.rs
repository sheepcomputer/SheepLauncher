use crate::{Reply, write_atomic};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::path::Path;

pub(super) const LOADERS: [(&str, &str, &str); 4] = [
    ("net.minecraftforge", "forge", "forge"),
    ("net.neoforged", "neoforge", "neoforge"),
    ("net.fabricmc.fabric-loader", "fabric", "fabric-loader"),
    ("org.quiltmc.quilt-loader", "quilt", "quilt-loader"),
];

const INVALID: &str = "The instance has an invalid Minecraft component profile.";

pub(crate) fn valid_version(version: &str) -> bool {
    !version.is_empty()
        && version.len() <= 128
        && !matches!(version, "." | "..")
        && version
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'+' | b'.' | b'-'))
}

pub(super) fn portable(profile: &Value) -> Reply<Value> {
    let mut seen = HashSet::new();
    let mut sanitized = Vec::new();
    let components = profile["components"]
        .as_array()
        .filter(|a| !a.is_empty() && a.len() <= 64 && profile["formatVersion"] == 1)
        .ok_or(INVALID)?;
    for component in components {
        let uid = component["uid"].as_str().unwrap_or_default();
        if !matches!(
            uid,
            "net.minecraft"
                | "org.lwjgl"
                | "org.lwjgl3"
                | "net.minecraftforge"
                | "net.neoforged"
                | "net.fabricmc.intermediary"
                | "net.fabricmc.fabric-loader"
                | "org.quiltmc.hashed"
                | "org.quiltmc.quilt-loader"
                | "com.mumfrey.liteloader"
                | "com.mojang.logging"
        ) || component["custom"] == true
        {
            return Err(
                "Instance archives support standard Minecraft and loader components.".into(),
            );
        }
        if !seen.insert(uid) || (uid == "net.minecraft" && component["disabled"] == true) {
            return Err(INVALID.into());
        }
        let mut item = json!({"uid":uid});
        if let Some(version) = component.get("version") {
            if !version.as_str().is_some_and(valid_version) {
                return Err(INVALID.into());
            }
            item["version"] = version.clone();
        } else if uid == "net.minecraft" || component["dependencyOnly"] != true {
            return Err(INVALID.into());
        }
        for key in ["dependencyOnly", "important", "disabled"] {
            if component[key] == true || (key == "important" && uid == "net.minecraft") {
                item[key] = json!(true);
            }
        }
        sanitized.push(item);
    }
    if !seen.contains("net.minecraft") {
        return Err("The instance archive has no Minecraft version.".into());
    }
    Ok(json!({"formatVersion":1,"components":sanitized}))
}

pub(super) fn save(path: &Path, components: Vec<Value>) -> Result<(), String> {
    let profile = portable(&json!({"formatVersion":1,"components":components}))?;
    write_atomic(
        &path.join("mmc-pack.json"),
        &serde_json::to_vec_pretty(&profile).unwrap(),
    )
}

pub(super) fn references(value: &Value) -> Reply<Value> {
    let items = value
        .as_array()
        .filter(|list| list.len() <= 10_000)
        .ok_or("Invalid CurseForge file list.")?;
    let mut files = Vec::new();
    for item in items {
        let project = item["projectID"].as_i64().filter(|id| *id > 0);
        let file = item["fileID"].as_i64().filter(|id| *id > 0);
        let required = item["required"].as_bool();
        let (Some(project), Some(file), Some(required)) = (project, file, required) else {
            return Err("Invalid CurseForge file reference.".into());
        };
        files.push(json!({"projectID":project,"fileID":file,"required":required}));
    }
    Ok(Value::Array(files))
}
