use super::*;

const INVALID: &str = "Invalid ATLauncher optional mod selection.";
const SHARE_ERROR: &str = "ATLauncher returned an invalid share code response.";
const SHARE_NETWORK: &str = "Could not load the ATLauncher share code.";

pub(in crate::packs) fn valid_share_code(code: &str) -> bool {
    (1..=256).contains(&code.encode_utf16().count())
        && !matches!(code, "." | "..")
        && !code.contains(['/', '\\', '%', '?', '#'])
        && !code.chars().any(|c| c.is_whitespace() || c.is_control())
}

fn warning(message: &str) -> String {
    let plain = regex::Regex::new(r"<[^>]*>")
        .unwrap()
        .replace_all(message, "")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&nbsp;", " ");
    let trimmed = plain.trim();
    if trimmed.is_empty() {
        "This mod has an ATLauncher warning.".into()
    } else {
        trimmed.to_owned()
    }
}

fn set(items: &mut [PackPromptItem], index: usize, selected: bool) -> Result<(), String> {
    let mut stack = vec![(index, selected)];
    let mut visited = HashSet::new();
    while let Some((index, enable)) = stack.pop() {
        if items[index].selected == enable {
            continue;
        }
        if !visited.insert((index, enable)) {
            return Err(INVALID.into());
        }
        items[index].selected = enable;
        let name = &items[index].name;
        let group = &items[index].group;
        for (n, item) in items.iter().enumerate().rev() {
            if n == index {
                continue;
            }
            let dependency = items[index].depends.contains(&item.name);
            let dependent = item.depends.contains(name);
            if enable {
                if !group.is_empty() && &item.group == group {
                    stack.push((n, false));
                } else if dependency {
                    stack.push((n, true));
                }
            } else if dependent
                || (dependency
                    && item.hidden
                    && !items
                        .iter()
                        .any(|parent| parent.selected && parent.depends.contains(&item.name)))
            {
                stack.push((n, false));
            }
        }
    }
    Ok(())
}

pub(super) fn prompt(manifest: &Value, interactive: bool) -> Result<Vec<PackPromptItem>, String> {
    let mut items = Vec::new();
    let mut defaults = Vec::new();
    for row in array(&manifest["mods"])
        .iter()
        .filter(|row| row["optional"] == true)
    {
        let name = text(&row["name"]);
        if name.is_empty() || items.len() >= 4096 {
            return Err(INVALID.into());
        }
        let mut item = PackPromptItem {
            name: name.to_owned(),
            recommended: row["recommended"] == true,
            group: text(&row["group"]).to_owned(),
            hidden: row["hidden"] == true || row["library"] == true,
            depends: array(&row["depends"])
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect(),
            description: row["description"]
                .as_str()
                .filter(|s| !s.is_empty())
                .map(str::to_owned),
            ..Default::default()
        };
        let warning_id = text(&row["warning"]);
        if !warning_id.is_empty()
            && let Some(message) = manifest["warnings"][warning_id]
                .as_str()
                .filter(|s| !s.is_empty())
        {
            item.warning = Some(warning(message));
        }
        if row["selected"] == true && (interactive || row["client"] == true) {
            defaults.push(items.len());
        }
        items.push(item);
    }
    for index in defaults {
        set(&mut items, index, true)?;
    }
    Ok(items)
}

pub(in crate::packs) fn change_selection(
    state: &mut PackPrompt,
    action: &PackAction,
) -> Result<(), String> {
    match *action {
        PackAction::Toggle { index, confirmed } => {
            let item = state.items.get(index).ok_or(INVALID)?;
            let enable = !item.selected;
            if enable && item.warning.is_some() && !confirmed {
                return Err("Review the warning before enabling this mod.".into());
            }
            let mut updated = state.items.clone();
            set(&mut updated, index, enable)?;
            state.items = updated;
        }
        PackAction::None | PackAction::Recommended => {
            for item in &mut state.items {
                item.selected = *action == PackAction::Recommended && item.recommended;
            }
        }
        _ => return Err("Invalid ATLauncher optional mod action.".into()),
    }
    state.error = None;
    Ok(())
}

pub(in crate::packs) fn apply_share(
    state: &mut PackPrompt,
    response: &Value,
) -> Result<(), String> {
    if !response["error"].is_boolean()
        || !response["code"].is_i64()
        || response
            .get("message")
            .is_some_and(|v| !v.is_string() && !v.is_null())
    {
        return Err(SHARE_ERROR.into());
    }
    if response["error"] == true {
        return Err("ATLauncher could not apply that share code.".into());
    }
    let data = &response["data"];
    if !data["pack"].is_string() || !data["version"].is_string() {
        return Err(SHARE_ERROR.into());
    }
    let optional = data["mods"]["optional"].as_array().ok_or(SHARE_ERROR)?;
    let mut selected = HashMap::new();
    for item in optional {
        selected.insert(
            item["name"].as_str().ok_or(SHARE_ERROR)?,
            item["selected"].as_bool().ok_or(SHARE_ERROR)?,
        );
    }
    for item in &mut state.items {
        item.selected = selected.get(item.name.as_str()).copied().unwrap_or(false);
    }
    state.error = None;
    Ok(())
}

impl Engine {
    pub(in crate::packs) fn atl_share(&self, code: &str) -> Reply<Value> {
        let code = code.trim();
        if !valid_share_code(code) {
            return Err("Enter a valid ATLauncher share code.".into());
        }
        let mut url = Url::parse("https://api.atlauncher.com/v1/share-codes/").unwrap();
        url.path_segments_mut().unwrap().pop_if_empty().push(code);
        #[cfg(feature = "qa-fixtures")]
        let mut url = self.fixture_share_url(code)?.unwrap_or(url);
        let agent = self.http().map_err(|_| SHARE_NETWORK)?;
        crate::metadata::files::interruptible(&agent, &|| self.stopping(), |stop| {
            for _ in 0..6 {
                if stop() {
                    return Err(SHARE_NETWORK.into());
                }
                let response = agent.get(url.as_str()).call().map_err(|_| SHARE_NETWORK)?;
                if response.status().as_u16() == 404 {
                    return Err("ATLauncher could not find that share code.".into());
                }
                if response.status().is_redirection() {
                    let target = response
                        .headers()
                        .get("location")
                        .and_then(|h| h.to_str().ok())
                        .and_then(|s| url.join(s).ok())
                        .ok_or(SHARE_NETWORK)?;
                    if target.origin() != url.origin()
                        || !target.username().is_empty()
                        || target.password().is_some()
                    {
                        return Err(SHARE_NETWORK.into());
                    }
                    url = target;
                    continue;
                }
                if !response.status().is_success() {
                    return Err(SHARE_NETWORK.into());
                }
                let mut bytes = Vec::new();
                response
                    .into_body()
                    .into_reader()
                    .take(1024 * 1024 + 1)
                    .read_to_end(&mut bytes)
                    .map_err(|_| SHARE_NETWORK)?;
                if bytes.len() > 1024 * 1024 {
                    return Err(SHARE_ERROR.into());
                }
                return serde_json::from_slice(&bytes).map_err(|_| SHARE_ERROR.into());
            }
            Err(SHARE_NETWORK.into())
        })
    }

    #[cfg(feature = "qa-fixtures")]
    fn fixture_share_url(&self, code: &str) -> Result<Option<Url>, String> {
        let Some(port) =
            std::env::var_os("SHEEP_ATL_SHARE_MOCK_PORT").filter(|_| code == "sheep-qa")
        else {
            return Ok(None);
        };
        let root = self.home.join("SheepQA");
        let port = port
            .to_str()
            .and_then(|s| s.parse::<u16>().ok())
            .filter(|n| *n >= 1024);
        let error = "Invalid ATLauncher share fixture port.";
        if self.data != root.join("sheep")
            || !root
                .join(".guest-only")
                .symlink_metadata()
                .is_ok_and(|m| m.is_file())
        {
            return Err(error.into());
        }
        let url = Url::parse(&format!(
            "http://127.0.0.1:{}/share-codes/sheep-qa",
            port.ok_or(error)?
        ))
        .map_err(|_| error)?;
        Ok(Some(url))
    }
}
