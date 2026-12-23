use super::{custom_theme::Definition, schemes};
use crate::workspace::theme::{self, BuiltinPalette, contrasting_text, mix, readable_text};
use serde_json::{Value, json};
use std::io;

const FORMAT: &str = "sheep-theme-v2";
pub(super) const PALETTE: &[(&str, &str)] = &[
    ("background", "Background"),
    ("surface", "Surface"),
    ("text", "Text"),
    ("accent", "Accent"),
    ("border", "Border"),
    ("sidebarBorder", "Sidebar border"),
    ("raised", "Raised surface"),
    ("secondary", "Secondary text"),
    ("onAccent", "Text on accent"),
    ("success", "Success"),
    ("warning", "Warning"),
    ("danger", "Danger"),
];

pub(super) const LOGS: &[(&str, &str)] = &[
    ("Launcher", "Launcher"),
    ("Message", "Messages"),
    ("Debug", "Debug"),
    ("Warning", "Warning"),
    ("Error", "Error"),
    ("Fatal", "Fatal"),
    ("FatalHighlight", "Fatal background"),
];
pub(super) const ANSI: &[(&str, &str)] = &[
    ("0", "Black"),
    ("1", "Red"),
    ("2", "Green"),
    ("3", "Yellow"),
    ("4", "Blue"),
    ("5", "Magenta"),
    ("6", "Cyan"),
    ("7", "White"),
];

macro_rules! families {
    ($($name:literal, $label:literal => [$($path:literal),+];)+) => {
        pub(super) const SEMANTIC: &[(&str, &str)] = &[$(($name, $label)),+];
        const FAMILIES: &[(&str, &[&str])] = &[$(($name, &[$($path),+])),+];
    }
}
families! {
    "background.canvas","Canvas" => ["workspace.canvas","window.background","window.settingsBackground","settings.background"];
    "background.surface","Pane surface" => ["workspace.library","panes.background","preview.background"];
    "background.sidebar","Sidebar" => ["workspace.sidebar","settings.sidebar","sidebar.background","controls.navigation","controls.thumbnail"];
    "background.raised","Floating panels" => ["window.surface","tabs.background","commandPalette.background"];
    "background.card","Cards" => ["settings.card","controls.card"];
    "background.control","Buttons" => ["window.control","controls.button"];
    "background.input","Input fields" => ["controls.field","controls.insetInput","commandPalette.input","controls.search","settings.search"];
    "background.hover","Hover" => ["window.hover","controls.fieldHover","controls.buttonHover","controls.controlHover","controls.navHover","controls.rowHover","tabs.hoverBackground","commandPalette.hover"];
    "background.pressed","Pressed" => ["window.selection","controls.selectedItem"];
    "background.selected","Selected" => ["sidebar.selection","settings.selectedNav","workspace.tile"];
    "border.default","Dividers and outlines" => ["window.border","workspace.libraryBorder","panes.divider","commandPalette.divider","controls.thumbnailBorder","controls.divider","controls.insetBorder"];
    "border.panel","Panel outline" => ["workspace.sidebarBorder","settings.sidebarBorder","sidebar.border"];
    "border.focus","Focus" => ["panes.activeBorder","controls.focus"];
    "border.strong","Control outline" => ["controls.inputBorder","commandPalette.border","commandPalette.keyBorder","controls.swatchBorder","controls.switchTrack"];
    "text.primary","Primary text" => ["window.text","tabs.activeText","sidebar.text","commandPalette.text","controls.text","settings.navText","settings.inactiveNavText"];
    "text.secondary","Secondary text" => ["window.mutedText","tabs.inactiveText","sidebar.mutedText","commandPalette.mutedText","commandPalette.searchIcon","controls.searchIcon","controls.placeholder","controls.secondary"];
    "text.muted","Muted text" => ["controls.subdued"];
    "text.onAccent","Accent labels" => ["controls.primaryText","sidebar.launchText"];
    "accent.default","Accent" => ["window.accent","window.accentText","controls.link","settings.switchActive","controls.switchActive"];
    "accent.subtle","Accent selection" => ["commandPalette.selection"];
    "accent.hover","Primary hover" => ["controls.primaryHover"];
    "accent.pressed","Primary pressed" => ["controls.primaryPressed"];
    "status.success","Success" => ["window.success","controls.signedIn"];
    "status.warning","Warning" => ["window.warning"];
    "status.danger","Danger" => ["window.danger","commandPalette.danger","controls.dangerBorder"];
    "status.successBackground","Success fill" => ["controls.successBackground"];
    "status.dangerBackground","Danger fill" => ["controls.deletionBackground","controls.dangerButton"];
    "overlay.backdrop","Modal backdrop" => ["window.modalBackdrop","commandPalette.backdrop"];
    "terminal.background","Console background" => ["controls.logBackground"];
    "terminal.selection","Console selection" => ["controls.logSelection","preview.selection"];
    "terminal.selectedText","Selected console text" => ["controls.selectedLogText","preview.selectedText"];
}

pub(super) fn is_v2(doc: &Value) -> bool {
    doc["format"] == FORMAT
}
fn invalid(msg: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg.into())
}
fn hex(color: u32) -> String {
    format!("#{color:06X}")
}
fn rgb(value: &Value) -> Option<u32> {
    let s = value.as_str()?;
    if !matches!(s.len(), 4 | 7) {
        return None;
    }
    Some(u32::from(theme::parse_color(s)?) >> 8)
}

pub(super) fn from_preset(name: &str, id: &str, light: bool) -> Value {
    json!({"format": FORMAT, "name": name, "extends": id, "mode": if light {"light"} else {"dark"}})
}

pub(super) fn new_document(name: &str, light: bool) -> Value {
    let p = &schemes::DEFAULT_PRESETS[light as usize].palette;
    json!({"format":FORMAT,"name":name,"mode":if light {"light"}else{"dark"},
        "palette":{"background":hex(p.canvas),"surface":hex(p.pane),"text":hex(p.text),"accent":hex(p.accent)}})
}

fn validate(doc: &Value) -> io::Result<()> {
    if !is_v2(doc) || !matches!(doc["mode"].as_str(), Some("light" | "dark")) {
        return Err(invalid("Choose a light or dark Sheep theme."));
    }
    for key in doc
        .as_object()
        .ok_or_else(|| invalid("Expected a theme object."))?
        .keys()
    {
        if !matches!(
            key.as_str(),
            "format"
                | "mode"
                | "name"
                | "extends"
                | "palette"
                | "overrides"
                | "semantic"
                | "logColors"
                | "ansi"
                | "metadata"
        ) {
            return Err(invalid(format!("Unknown theme section {key}.")));
        }
    }
    if doc.get("name").is_some_and(|v| !v.is_string()) {
        return Err(invalid("Theme name must be text."));
    }
    for group in ["palette", "semantic", "overrides", "ansi", "logColors"] {
        let Some(values) = doc.get(group) else {
            continue;
        };
        for (key, v) in values
            .as_object()
            .ok_or_else(|| invalid(format!("Expected an object for {group}.")))?
        {
            let known = match group {
                "overrides" => theme::registered_colors().any(|k| k == key),
                _ => match group {
                    "palette" => PALETTE,
                    "semantic" => SEMANTIC,
                    "ansi" => ANSI,
                    _ => LOGS,
                }
                .iter()
                .any(|(k, _)| k == key),
            };
            if !known {
                return Err(invalid(format!("Unknown theme color {group}.{key}.")));
            }
            let alpha = matches!(
                key.as_str(),
                "overlay.backdrop" | "window.modalBackdrop" | "commandPalette.backdrop"
            );
            if rgb(v).is_none() && !(alpha && v.as_str().and_then(theme::parse_color).is_some()) {
                return Err(invalid(format!("Enter a hex color for {group}.{key}.")));
            }
        }
    }
    if doc.get("extends").is_none()
        && PALETTE[..4]
            .iter()
            .any(|(k, _)| doc["palette"][k].is_null())
    {
        return Err(invalid("Set background, surface, text and accent colors."));
    }
    Ok(())
}

fn derive(doc: &Value) -> io::Result<BuiltinPalette> {
    let light = doc["mode"] == "light";
    let parent = match doc.get("extends") {
        None => &schemes::DEFAULT_PRESETS[light as usize],
        Some(id) => id
            .as_str()
            .and_then(schemes::preset)
            .ok_or_else(|| invalid("Unknown built-in base theme."))?,
    };
    if parent.light != light {
        return Err(invalid(
            "The base theme must match the selected light or dark mode.",
        ));
    }
    let mut p = parent.palette.clone();
    let base = &doc["palette"];
    let pick = |k: &str, default| rgb(&base[k]).unwrap_or(default);
    let standalone = doc.get("extends").is_none();
    let generated = standalone || base.get("surface").is_some();
    let canvas = pick("background", p.canvas);
    let pane = pick("surface", p.pane);
    let text = pick("text", p.text);
    let accent = pick("accent", p.accent);
    let tone = |base, percent| mix(base, text, percent, 100);
    p.canvas = canvas;
    p.text = text;
    if generated || base.get("text").is_some() {
        p.secondary = readable_text(tone(pane, 66), pane);
        p.tertiary = tone(pane, 52);
        p.terminal_text = text;
        p.terminal_debug = p.secondary;
    }
    if generated || base.get("background").is_some() {
        p.card = mix(canvas, pane, 1, 2);
        p.active_tab = tone(canvas, 15);
        p.active_border = tone(canvas, 22);
    }
    if generated {
        p.pane = pane;
        p.sidebar = pane;
        p.raised = tone(pane, 6);
        p.border = tone(pane, 15);
        p.selected = tone(pane, 7);
        p.search = tone(pane, 10);
        p.strong_border = tone(pane, 25);
        p.scrollbar = tone(pane, 34);
        p.terminal = pane;
    }
    if standalone {
        p.control = 30;
        p.hover = 65;
        p.pressed = 110;
    }
    if standalone || base.get("accent").is_some() {
        p.accent = accent;
        p.accent_border = accent;
        p.on_accent = contrasting_text(accent);
        p.switch_track = accent;
        p.switch_knob = p.on_accent;
        p.terminal_cursor = accent;
        p.terminal_selection = accent;
        p.terminal_selected_text = p.on_accent;
    }
    if generated || base.get("accent").is_some() {
        p.sidebar_border = mix(pane, accent, 1, 4);
    }
    if standalone || base.get("background").is_some() || base.get("accent").is_some() {
        p.accent_container = mix(canvas, accent, 1, 7);
    }
    p.border = pick("border", p.border);
    p.sidebar_border = pick("sidebarBorder", p.sidebar_border);
    p.raised = pick("raised", p.raised);
    p.secondary = pick("secondary", p.secondary);
    p.on_accent = pick("onAccent", p.on_accent);
    if generated || base.get("raised").is_some() {
        p.overlay_control = tone(p.raised, 4);
    }
    if generated || base.get("success").is_some() {
        p.success_container = mix(pane, pick("success", p.success), 1, 10);
        p.success = pick("success", readable_text(p.success, p.success_container));
    }
    if generated || base.get("danger").is_some() {
        p.danger_container = mix(pane, pick("danger", p.danger), 1, 10);
        p.danger = pick("danger", readable_text(p.danger, p.danger_container));
    }
    if generated {
        p.warning = readable_text(p.warning, pane);
    }
    p.warning = pick("warning", p.warning);
    for (i, c) in p.ansi.iter_mut().enumerate() {
        if let Some(v) = rgb(&doc["ansi"][i.to_string()]) {
            *c = v;
        }
    }
    Ok(p)
}

fn palette_value(p: &BuiltinPalette, key: &str) -> Option<String> {
    Some(hex(match key {
        "background" => p.canvas,
        "surface" => p.pane,
        "text" => p.text,
        "accent" => p.accent,
        "border" => p.border,
        "sidebarBorder" => p.sidebar_border,
        "raised" => p.raised,
        "secondary" => p.secondary,
        "onAccent" => p.on_accent,
        "success" => p.success,
        "warning" => p.warning,
        "danger" => p.danger,
        _ => return None,
    }))
}

pub(super) fn expand(doc: &Value) -> io::Result<Value> {
    validate(doc)?;
    let p = derive(doc)?;
    let mut launcher = theme::preset_document(&p);
    launcher["paletteMode"] = doc["mode"].clone();
    let mut mapped = json!({});
    for &(family, paths) in FAMILIES {
        if let Some(v) = doc["semantic"].get(family) {
            for &path in paths {
                mapped[path] = v.clone();
            }
        }
    }
    if let Some(explicit) = doc["overrides"].as_object() {
        for (path, v) in explicit {
            mapped[path] = v.clone();
        }
    }
    if let Some(accent) = rgb(&mapped["window.accent"]) {
        let ink = rgb(&mapped["controls.primaryText"]).unwrap_or_else(|| contrasting_text(accent));
        for (key, c) in [
            ("controls.primaryText", ink),
            ("sidebar.launchText", ink),
            ("controls.primaryHover", theme::button_state(accent, ink, 1)),
            (
                "controls.primaryPressed",
                theme::button_state(accent, ink, 2),
            ),
        ] {
            if mapped.get(key).is_none() {
                mapped[key] = hex(c).into();
            }
        }
    }
    if let Some(fill) = rgb(&mapped["controls.dangerButton"]) {
        let ink = rgb(&mapped["window.danger"]).unwrap_or(p.danger);
        for (key, step) in [("controls.dangerHover", 1), ("controls.dangerPressed", 2)] {
            if mapped.get(key).is_none() {
                mapped[key] = hex(theme::button_state(fill, ink, step)).into();
            }
        }
    }
    for (fill, ink) in [
        ("settings.switchActive", "settings.activeSwitchKnob"),
        ("controls.switchActive", "controls.activeSwitchKnob"),
        ("commandPalette.selection", "commandPalette.selectedText"),
        ("controls.logSelection", "controls.selectedLogText"),
        ("preview.selection", "preview.selectedText"),
    ] {
        if let Some(c) = rgb(&mapped[fill])
            && mapped.get(ink).is_none()
        {
            mapped[ink] = hex(contrasting_text(c)).into();
        }
    }
    for (key, v) in mapped.as_object().unwrap() {
        launcher["presetDefaults"][key] = v.clone();
    }
    launcher["mappedOverrides"] = mapped;
    let mut colors = json!({});
    for (key, c) in p.widget_palette() {
        colors[key] = hex(c).into();
    }
    let mut logs = json!({});
    for (key, c) in p.log_palette() {
        logs[&key] = doc["logColors"]
            .get(&key)
            .cloned()
            .unwrap_or_else(|| hex(c).into());
    }
    Ok(
        json!({"format":super::custom_theme::COLOR_FORMAT,"name":doc["name"],"colors":colors,"logColors":logs,"launcher":launcher}),
    )
}

pub(super) fn resolve(doc: &Value) -> io::Result<theme::Resolved> {
    let d: Definition = serde_json::from_value(expand(doc)?)?;
    Ok(
        theme::resolve(&d.palette(), &d.launcher, doc["mode"] == "light")
            .with_log_palette(d.log_palette()),
    )
}

pub(super) fn value(doc: &Value, group: &str, key: &str) -> Option<String> {
    if let Some(s) = doc[group][key].as_str() {
        return Some(s.to_owned());
    }
    let p = derive(doc).ok()?;
    match group {
        "palette" => palette_value(&p, key),
        "ansi" => p.ansi.get(key.parse::<usize>().ok()?).copied().map(hex),
        "logColors" => p.log_palette().get(key).copied().map(hex),
        "semantic" => {
            let path = FAMILIES.iter().find(|(family, _)| *family == key)?.1[0];
            let rgba = u32::from(p.color(path, None)?);
            Some(if rgba & 255 == 255 {
                hex(rgba >> 8)
            } else {
                format!("#{rgba:08X}")
            })
        }
        "overrides" => expand(doc).ok()?["launcher"]["presetDefaults"][key]
            .as_str()
            .map(str::to_owned),
        _ => None,
    }
}
pub(super) fn inherited(doc: &Value, group: &str, key: &str) -> Option<String> {
    if doc[group].get(key).is_none() {
        return value(doc, group, key);
    }
    let mut clean = doc.clone();
    clean[group].as_object_mut()?.remove(key);
    value(&clean, group, key)
}

pub(super) fn contrast_warnings(doc: &Value) -> Vec<String> {
    let Ok(t) = resolve(doc) else {
        return vec![];
    };
    [
        ("Window", "window.text", "window.background"),
        ("Pane", "window.text", "panes.background"),
        ("Sidebar", "sidebar.text", "sidebar.background"),
        ("Active tab", "tabs.activeText", "tabs.activeBackground"),
        ("Primary button", "controls.primaryText", "window.accent"),
        (
            "Primary hover",
            "controls.primaryText",
            "controls.primaryHover",
        ),
        (
            "Primary pressed",
            "controls.primaryText",
            "controls.primaryPressed",
        ),
        ("Delete", "window.danger", "controls.dangerButton"),
        (
            "Command selection",
            "commandPalette.selectedText",
            "commandPalette.selection",
        ),
    ]
    .into_iter()
    .filter_map(|(label, ink, fill)| {
        let ratio = theme::contrast(t.color(ink), t.color(fill));
        (ratio < 4.5).then(|| format!("{label} {ratio:.2}:1"))
    })
    .collect()
}
