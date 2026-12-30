use super::{Resource, enabled_name, metadata, valid_name};
use crate::{
    Engine, Reply,
    content::{ModMetadataSave, ResourceExport},
    storage::documents::Directory,
};
use std::collections::{HashMap, HashSet};
use unicode_normalization::UnicodeNormalization;

const CHANGED: &str = "The export destination changed. Choose it again.";
const INVALID: &str = "Choose a writable folder and a regular file you own, up to 16 MiB.";
const LIMIT: usize = 2 * 1024 * 1024;
const TOO_LARGE: &str = "The metadata export is too large. Select fewer mods or fields.";

#[derive(Default)]
struct Output(Vec<u8>);

impl Output {
    fn push(&mut self, text: &str) -> Reply<()> {
        std::io::Write::write_all(self, text.as_bytes()).map_err(|_| TOO_LARGE.into())
    }

    fn escaped(&mut self, format: &str, text: &str) -> Reply<()> {
        if !matches!(format, "html" | "markdown" | "csv") {
            return self.push(text);
        }
        let mut start = 0;
        for (offset, ch) in text.char_indices() {
            let replacement = match (format, ch) {
                ("html", '&') => "&amp;",
                ("html", '<') => "&lt;",
                ("html", '>') => "&gt;",
                ("html", '"') => "&quot;",
                ("markdown", '\n' | '\r') => " ",
                ("markdown", ch) if "\\\x60*_{}[]<>()#+-.!|".contains(ch) => {
                    self.push(&text[start..offset])?;
                    self.push("\\")?;
                    start = offset;
                    continue;
                }
                ("csv", '"') => "\"\"",
                _ => continue,
            };
            self.push(&text[start..offset])?;
            self.push(replacement)?;
            start = offset + ch.len_utf8();
        }
        self.push(&text[start..])
    }

    fn csv(&mut self, input: &str) -> Reply<()> {
        let quoted = input.contains([',', '"', '\r', '\n']);
        if quoted {
            self.push("\"")?;
        }
        if input.starts_with(['\r', '\n', '\t'])
            || input
                .trim()
                .nfkc()
                .next()
                .is_some_and(|c| "=+-@".contains(c))
        {
            self.push("'")?;
        }
        self.escaped("csv", input)?;
        if quoted {
            self.push("\"")?;
        }
        Ok(())
    }
}

impl std::io::Write for Output {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        if bytes.len() > LIMIT - self.0.len() {
            return Err(std::io::Error::other(TOO_LARGE));
        }
        self.0.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[derive(serde::Serialize)]
struct JsonLine<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    authors: Option<&'a [String]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    filename: Option<&'a str>,
    name: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    url: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    version: Option<&'a str>,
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

fn fallback_name<'a>(resource: &'a Resource, index: Option<&'a metadata::Index>) -> &'a str {
    if let Some(index) = index
        && !index.name.is_empty()
    {
        return &index.name;
    }
    let mut name = resource.id.as_str();
    if !resource.directory {
        name = enabled_name(name);
        if let Some((stem, _)) = name.rsplit_once('.') {
            return stem;
        }
    }
    name
}

fn line(
    output: &mut Output,
    resource: &Resource,
    index: Option<&metadata::Index>,
    format: &str,
    fields: u64,
    template: &str,
) -> Reply<()> {
    let url = homepage(resource);
    let fallback = metadata::without_controls(fallback_name(resource, index));
    let name = if resource.name.is_empty() {
        &fallback
    } else {
        &resource.name
    };
    let version = metadata::without_controls(if resource.version.is_empty() {
        index.map_or("", |index| index.file_id.as_str())
    } else {
        &resource.version
    });
    let id = &resource.id;
    if format == "json" {
        let row = JsonLine {
            authors: (fields & 1 != 0
                && (!resource.authors.is_empty() && resource.authors.as_slice() != [""]))
            .then_some(resource.authors.as_slice()),
            filename: (fields & 8 != 0).then_some(id),
            name,
            url: (fields & 2 != 0 && !url.is_empty()).then_some(&url),
            version: (fields & 4 != 0 && !version.is_empty()).then_some(&version),
        };
        return serde_json::to_writer(output, &row).map_err(|_| TOO_LARGE.into());
    }
    let authors = if (format != "custom" && fields & 1 != 0)
        || (format == "custom" && template.contains("{authors}"))
    {
        let separator = if format == "csv" { "," } else { ", " };
        let length = resource.authors.iter().map(String::len).sum::<usize>()
            + resource.authors.len().saturating_sub(1) * separator.len();
        if length > LIMIT - output.0.len() {
            return Err(TOO_LARGE.into());
        }
        resource.authors.join(separator)
    } else {
        String::new()
    };
    if format == "custom" {
        let mod_id = if resource.mod_id.is_empty() {
            &fallback
        } else {
            &resource.mod_id
        };
        let mut input = template;
        while let Some((prefix, next)) = input.split_once('{') {
            output.push(prefix)?;
            if let Some((key, tail)) = next.split_once('}') {
                let value = match key {
                    "name" => Some(name),
                    "mod_id" => Some(mod_id),
                    "url" => Some(&url),
                    "version" => Some(&version),
                    "authors" => Some(&authors),
                    "filename" => Some(id),
                    _ => None,
                };
                if let Some(value) = value {
                    output.push(value)?;
                    input = tail;
                    continue;
                }
            }
            output.push("{")?;
            input = next;
        }
        return output.push(input);
    }
    if format == "csv" {
        output.csv(name)?;
        for (flag, value) in [(2, &url), (4, &version), (1, &authors), (8, id)] {
            if fields & flag != 0 {
                output.push(",")?;
                output.csv(value)?;
            }
        }
        return Ok(());
    }
    let linked = fields & 2 != 0 && !url.is_empty();
    match format {
        "html" => {
            output.push("\t<li>")?;
            if linked {
                output.push("<a href=\"")?;
                output.escaped(format, &url)?;
                output.push("\">")?;
            }
        }
        "markdown" => {
            output.push("- ")?;
            if linked {
                output.push("[")?;
            }
        }
        _ => {}
    }
    output.escaped(format, name)?;
    if linked {
        match format {
            "html" => output.push("</a>")?,
            "markdown" => {
                output.push("](<")?;
                output.push(&url)?;
                output.push(">)")?;
            }
            _ => {
                output.push(" (")?;
                output.push(&url)?;
                output.push(")")?;
            }
        }
    }
    if fields & 4 != 0 && !version.is_empty() {
        output.push(" [")?;
        output.escaped(format, &version)?;
        output.push("]")?;
    }
    if fields & 1 != 0 && !authors.is_empty() {
        output.push(" by ")?;
        output.escaped(format, &authors)?;
    }
    if fields & 8 != 0 {
        output.push(" (")?;
        output.escaped(format, id)?;
        output.push(")")?;
    }
    if format == "html" {
        output.push("</li>")?;
    }
    Ok(())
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
    items.sort_by_key(|r| {
        let name = if r.name.is_empty() {
            fallback_name(r, None)
        } else {
            &r.name
        };
        (name, &r.id)
    });
    let mut output = Output::default();
    output.push(match format {
        "html" => "<html><body><ul>\n",
        "json" => "[\n  ",
        _ => "",
    })?;
    let by_name: HashMap<_, _> = indexes
        .iter()
        .map(|index| (enabled_name(&index.filename), index))
        .collect();
    for (index, item) in items.iter().enumerate() {
        if index > 0 {
            output.push(if format == "json" { ",\n  " } else { "\n" })?;
        }
        let metadata = by_name.get(enabled_name(&item.id)).copied();
        line(&mut output, item, metadata, format, fields, template)?;
    }
    output.push(match format {
        "html" => "\n</ul></body></html>",
        "json" => "\n]\n",
        _ => "",
    })?;
    let output = String::from_utf8(output.0).map_err(|_| error)?;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeated_metadata_and_escaping_respect_the_remaining_export_budget() {
        let mut item = Resource {
            id: "Example.jar".into(),
            name: "é".repeat(LIMIT / 8),
            ..Default::default()
        };
        let mut request = ResourceExport {
            ids: Vec::new(),
            format: "custom".into(),
            fields: 0,
            template: "{name}".repeat(4),
        };
        let export = |item: &Resource, request: &ResourceExport| {
            write(std::slice::from_ref(item), &[], request)
        };
        assert_eq!(export(&item, &request).unwrap().0.len(), LIMIT);
        request.template.push_str("{name}");
        assert_eq!(export(&item, &request).unwrap_err(), TOO_LARGE);
        request.template = "{name}".repeat(4) + "!";
        assert_eq!(export(&item, &request).unwrap_err(), TOO_LARGE);
        item.name = "\"".repeat(LIMIT / 2);
        for format in ["html", "csv", "json"] {
            request.format = format.into();
            assert_eq!(export(&item, &request).unwrap_err(), TOO_LARGE);
        }
        item.name = "*".repeat(LIMIT / 2);
        request.format = "markdown".into();
        assert_eq!(export(&item, &request).unwrap_err(), TOO_LARGE);
    }
}
