use super::{Resource, enabled_name, metadata, valid_name};
use crate::{
    Engine, Reply,
    content::{ModMetadataSave, ResourceExport},
    storage::documents::Directory,
};
use serde_json::json;
use std::collections::{HashMap, HashSet};
use unicode_normalization::UnicodeNormalization;

const CHANGED: &str = "The export destination changed. Choose it again.";
const INVALID: &str = "Choose a writable folder and a regular file you own, up to 16 MiB.";
const LIMIT: usize = 2 * 1024 * 1024;
const TOO_LARGE: &str = "The metadata export is too large. Select fewer mods or fields.";

fn html(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn markdown(input: &str) -> String {
    let mut output = String::new();
    for c in input.chars() {
        if "\\\x60*_{}[]<>()#+-.!|".contains(c) {
            output.push('\\');
        }
        output.push(if matches!(c, '\n' | '\r') { ' ' } else { c });
    }
    output
}

fn csv(input: &str) -> String {
    let mut value = input.to_owned();
    if input.starts_with(['\r', '\n', '\t'])
        || input
            .trim()
            .nfkc()
            .next()
            .is_some_and(|c| "=+-@".contains(c))
    {
        value.insert(0, '\'');
    }
    if value.contains([',', '"', '\r', '\n']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value
    }
}

fn homepage(resource: &Resource) -> String {
    url::Url::parse(&resource.homepage)
        .ok()
        .filter(|url| {
            matches!(url.scheme(), "http" | "https")
                && url.has_host()
                && url.username().is_empty()
                && url.password().is_none()
                && url.as_str().len() <= 8192
        })
        .map(|url| url.to_string())
        .unwrap_or_default()
}

fn fallback_id(resource: &Resource, index: Option<&metadata::Index>) -> String {
    if let Some(index) = index
        && !index.name.is_empty()
    {
        return metadata::display(&index.name, 256);
    }
    let mut name = resource.id.as_str();
    if !resource.directory {
        name = enabled_name(name);
        for extension in [".jar", ".zip", ".nilmod", ".litemod"] {
            if let Some(stem) = name.strip_suffix(extension) {
                name = stem;
                break;
            }
        }
    }
    metadata::display(name, 256)
}

fn line(
    resource: &Resource,
    index: Option<&metadata::Index>,
    format: &str,
    fields: u64,
    template: &str,
) -> String {
    let url = homepage(resource);
    let name = &resource.name;
    let fallback_version;
    let version = if resource.version.is_empty()
        && let Some(index) = index
    {
        fallback_version = metadata::display(&index.file_id, 256);
        &fallback_version
    } else {
        &resource.version
    };
    let authors = resource.authors.join(", ");
    let id = &resource.id;
    if format == "custom" {
        let fallback;
        let mod_id = if resource.mod_id.is_empty() {
            fallback = fallback_id(resource, index);
            &fallback
        } else {
            &resource.mod_id
        };
        let mut out = String::new();
        let mut input = template;
        while let Some((prefix, next)) = input.split_once('{') {
            out.push_str(prefix);
            if let Some((key, tail)) = next.split_once('}') {
                let value = match key {
                    "name" => Some(name),
                    "mod_id" => Some(mod_id),
                    "url" => Some(&url),
                    "version" => Some(version),
                    "authors" => Some(&authors),
                    "filename" => Some(id),
                    _ => None,
                };
                if let Some(value) = value {
                    out.push_str(value);
                    input = tail;
                } else {
                    out.push('{');
                    input = next;
                }
            } else {
                out.push('{');
                input = next;
                break;
            }
            if out.len() > LIMIT {
                break;
            }
        }
        out.push_str(input);
        return out;
    }
    if format == "json" {
        let mut out = json!({"name":name});
        if fields & 1 != 0 && !authors.is_empty() {
            out["authors"] = json!(resource.authors);
        }
        if fields & 2 != 0 && !url.is_empty() {
            out["url"] = json!(url);
        }
        if fields & 4 != 0 && !version.is_empty() {
            out["version"] = json!(version);
        }
        if fields & 8 != 0 {
            out["filename"] = json!(id);
        }
        return out.to_string();
    }
    if format == "csv" {
        let mut data = vec![csv(name)];
        if fields & 2 != 0 {
            data.push(csv(&url));
        }
        if fields & 4 != 0 {
            data.push(csv(version));
        }
        if fields & 1 != 0 {
            data.push(csv(&resource.authors.join(",")));
        }
        if fields & 8 != 0 {
            data.push(csv(id));
        }
        return data.join(",");
    }
    let escape = |text: &str| match format {
        "html" => html(text),
        "markdown" => markdown(text),
        _ => text.to_owned(),
    };
    let mut output = escape(name);
    if fields & 2 != 0 && !url.is_empty() {
        output = match format {
            "html" => format!("<a href=\"{}\">{output}</a>", html(&url)),
            "markdown" => format!("[{output}](<{url}>)"),
            _ => format!("{output} ({url})"),
        };
    }
    if fields & 4 != 0 && !version.is_empty() {
        output.push_str(&format!(" [{}]", escape(version)));
    }
    if fields & 1 != 0 && !authors.is_empty() {
        output.push_str(&format!(" by {}", escape(&authors)));
    }
    if fields & 8 != 0 {
        output.push_str(&format!(" ({})", escape(id)));
    }
    match format {
        "html" => format!("\t<li>{output}</li>"),
        "markdown" => format!("- {output}"),
        _ => output,
    }
}

pub(super) fn write(
    resources: &[Resource],
    indexes: &[metadata::Index],
    export: &ResourceExport,
) -> Reply<(String, u64)> {
    let error = "Choose an export format and a supported template.";
    let format = export.format.as_str();
    let fields = export.fields;
    let template = export.template.as_str();
    if !matches!(
        format,
        "html" | "markdown" | "text" | "json" | "csv" | "custom"
    ) || fields > 15
        || template.encode_utf16().count() > 4096
        || (format == "custom" && template.is_empty())
    {
        return Err(error.into());
    }
    let mut selected = HashSet::new();
    if export
        .ids
        .iter()
        .any(|name| !valid_name(name) || !selected.insert(name.as_str()))
    {
        return Err("The mod export selection is invalid.".into());
    }
    let mut items = resources
        .iter()
        .filter(|r| selected.is_empty() || selected.contains(r.id.as_str()))
        .collect::<Vec<_>>();
    if !selected.is_empty() && selected.len() != items.len() {
        return Err(
            "Some selected mods are unavailable. Reopen the mod list and select them again.".into(),
        );
    }
    if items.is_empty() {
        return Err("There are no installed mods to export.".into());
    }
    items.sort_by_key(|r| (&r.name, &r.id));
    let mut output = match format {
        "html" => "<html><body><ul>\n",
        "json" => "[\n  ",
        _ => "",
    }
    .to_owned();
    let by_name: HashMap<_, _> = indexes
        .iter()
        .map(|index| (enabled_name(&index.filename), index))
        .collect();
    for (index, item) in items.iter().enumerate() {
        if index > 0 {
            output.push_str(if format == "json" { ",\n  " } else { "\n" });
        }
        let metadata = by_name.get(enabled_name(&item.id)).copied();
        output.push_str(&line(item, metadata, format, fields, template));
        if output.len() > LIMIT {
            return Err(TOO_LARGE.into());
        }
    }
    output.push_str(match format {
        "html" => "\n</ul></body></html>",
        "json" => "\n]\n",
        _ => "",
    });
    if output.len() > LIMIT {
        return Err(TOO_LARGE.into());
    }
    Ok((output, items.len() as u64))
}

impl Engine {
    pub fn save_mod_metadata(&self, save: ModMetadataSave) -> Reply<()> {
        let _staging = self.begin_staging()?;
        let id = self.editor_id()?;
        self.instance(id)?;
        if save.text.len() > LIMIT {
            return Err(TOO_LARGE.into());
        }
        let parent = save.path.parent().ok_or(INVALID)?;
        let name = save
            .path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or(INVALID)?;
        let directory = Directory::open(parent, CHANGED, INVALID)?;
        let previous = directory.read(name)?;
        if previous.as_ref().is_some_and(|file| !file.owned_by_user()) {
            return Err(INVALID.into());
        }
        let staged = directory.stage(save.text.into_bytes())?;
        staged.sync_all()?;
        #[cfg(feature = "qa-fixtures")]
        self.hold_qa_operation("stage-mod-metadata-export")?;
        let _guard = self.library_mutation()?;
        self.instance(id)?;
        staged.publish(name, previous.as_ref())?;
        Ok(())
    }
}
