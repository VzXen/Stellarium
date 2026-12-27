//! Shareable presets: one app override set, one automation rule or one
//! custom theme pack exported as JSON plus a `stellarium://import` deep link.
//! Imports always go through a preview and validation before anything is
//! written, and payloads never carry device identifiers or session data.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::backup;
use crate::choices::OVERRIDE_KEYS;
use crate::dom;
use crate::extras;
use crate::host;
use crate::modals;
use crate::state::{App, AutomationRule};
use crate::themes::{self, ThemePack, MAX_CUSTOM_PACKS};

pub const SCHEMA: &str = "stellarium-preset";
pub const PACK_SCHEMA: &str = "stellarium-preset-pack";
pub const VERSION: u32 = 1;
pub const MAX_PACK_PRESETS: usize = 50;
const IMPORT_PREFIX: &str = "stellarium://import";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct PresetFile {
    pub schema: String,
    pub version: u32,
    pub kind: String,
    pub name: String,
    pub data: Value,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
struct AppPresetData {
    pkg: String,
    name: String,
    overrides: BTreeMap<String, String>,
}

fn valid_pkg(pkg: &str) -> bool {
    !pkg.is_empty()
        && pkg.len() <= 96
        && pkg
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_'))
}

fn safe_file_part(input: &str) -> String {
    let mut out: String = input
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '_'
            }
        })
        .take(40)
        .collect();
    if out.is_empty() {
        out.push_str("preset");
    }
    out
}

fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for byte in input.as_bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(*byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn percent_decode(input: &str) -> Result<String, String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'%' => {
                if index + 2 >= bytes.len() {
                    return Err("Import link has an incomplete escape".into());
                }
                let high = (bytes[index + 1] as char)
                    .to_digit(16)
                    .ok_or_else(|| "Import link has an invalid escape".to_string())?;
                let low = (bytes[index + 2] as char)
                    .to_digit(16)
                    .ok_or_else(|| "Import link has an invalid escape".to_string())?;
                out.push(((high << 4) | low) as u8);
                index += 3;
            }
            byte => {
                out.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8(out).map_err(|_| "Import link is not valid UTF-8".into())
}

fn clean_overrides(raw: &Value) -> BTreeMap<String, String> {
    let mut clean = BTreeMap::new();
    let Some(map) = raw.as_object() else {
        return clean;
    };
    for key in OVERRIDE_KEYS {
        let Some(value) = map.get(key).and_then(|value| value.as_str()) else {
            continue;
        };
        if backup::override_value_allowed(key, value) {
            clean.insert(key.to_string(), value.trim().to_string());
        }
    }
    clean
}

/// Validates a decoded payload and returns the cleaned preset that would be
/// applied. Unknown override keys and unsafe values are dropped, and empty
/// presets are rejected so the preview never offers a no-op import.
pub fn validate_preset(mut file: PresetFile) -> Result<PresetFile, String> {
    if file.schema != SCHEMA {
        return Err("Not a Stellarium preset file".into());
    }
    if file.version != VERSION {
        return Err(format!(
            "Preset version {} is not supported (expected {VERSION})",
            file.version
        ));
    }
    file.name = file
        .name
        .chars()
        .filter(|c| !c.is_control())
        .take(48)
        .collect::<String>()
        .trim()
        .to_string();
    match file.kind.as_str() {
        "app_override" => {
            let raw: AppPresetData = serde_json::from_value(file.data.clone())
                .map_err(|_| "App preset is missing its package or overrides".to_string())?;
            if !valid_pkg(&raw.pkg) {
                return Err("App preset has an invalid package name".into());
            }
            let overrides = clean_overrides(&Value::Object(
                serde_json::to_value(&raw.overrides)
                    .ok()
                    .and_then(|value| value.as_object().cloned())
                    .unwrap_or_default(),
            ));
            if overrides.is_empty() {
                return Err("App preset has no supported overrides".into());
            }
            let name = raw
                .name
                .chars()
                .filter(|c| !c.is_control())
                .take(64)
                .collect::<String>();
            if file.name.is_empty() {
                file.name = format!("{name} overrides");
            }
            file.data = serde_json::to_value(AppPresetData {
                pkg: raw.pkg,
                name,
                overrides,
            })
            .map_err(|_| "Could not normalize app preset".to_string())?;
        }
        "automation_rule" => {
            let raw: AutomationRule = serde_json::from_value(file.data.clone())
                .map_err(|_| "Automation preset is not a valid rule".to_string())?;
            let mut raw = raw;
            raw.id = "rule-import-check".into();
            let mut clean = extras::sanitize_full_rule(&raw)
                .ok_or_else(|| "Automation preset has an invalid trigger or action".to_string())?;
            clean.id = "rule-import".into();
            if file.name.is_empty() {
                file.name = if clean.name.is_empty() {
                    extras::rule_summary(&clean)
                } else {
                    clean.name.clone()
                };
            }
            file.data = serde_json::to_value(clean)
                .map_err(|_| "Could not normalize automation preset".to_string())?;
        }
        "theme" => {
            let raw: ThemePack = serde_json::from_value(file.data.clone())
                .map_err(|_| "Theme preset is not a valid theme pack".to_string())?;
            let clean = themes::sanitize_pack(raw)
                .ok_or_else(|| "Theme preset has invalid appearance values".to_string())?;
            if file.name.is_empty() {
                file.name = clean.name.clone();
            }
            file.data = serde_json::to_value(clean)
                .map_err(|_| "Could not normalize theme preset".to_string())?;
        }
        "pack" => {
            let raw: Vec<PresetFile> = serde_json::from_value(file.data.clone())
                .map_err(|_| "Preset pack contents are not valid".to_string())?;
            if raw.is_empty() {
                return Err("Preset pack is empty".into());
            }
            if raw.len() > MAX_PACK_PRESETS {
                return Err(format!("Preset pack has more than {MAX_PACK_PRESETS} presets"));
            }
            let mut clean = Vec::new();
            for item in raw {
                if item.kind == "pack" {
                    return Err("Preset packs cannot contain another pack".into());
                }
                clean.push(validate_preset(item)?);
            }
            if file.name.is_empty() {
                file.name = format!("Community pack · {}", clean.len());
            }
            file.data = serde_json::to_value(clean)
                .map_err(|_| "Could not normalize preset pack".to_string())?;
        }
        _ => return Err("Unknown preset type".into()),
    }
    if file.name.is_empty() {
        return Err("Preset has no name".into());
    }
    Ok(file)
}

pub fn parse_preset_input(input: &str) -> Result<PresetFile, String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err("Paste a preset JSON or stellarium://import link first".into());
    }
    let raw = if trimmed.to_ascii_lowercase().starts_with(IMPORT_PREFIX) {
        let rest = &trimmed[IMPORT_PREFIX.len()..];
        let rest = rest.strip_prefix('?').ok_or_else(|| "Import link has no data".to_string())?;
        let encoded = rest
            .split('&')
            .find_map(|pair| {
                let (key, value) = pair.split_once('=')?;
                (key.eq_ignore_ascii_case("data") || key.eq_ignore_ascii_case("payload"))
                    .then_some(value)
            })
            .ok_or_else(|| "Import link is missing its data parameter".to_string())?;
        percent_decode(encoded)?
    } else if trimmed.starts_with("stellarium://") {
        return Err("Only stellarium://import links are supported".into());
    } else {
        trimmed.to_string()
    };
    if raw.len() > 64 * 1024 {
        return Err("Preset payload is too large".into());
    }
    let value: Value = serde_json::from_str(&raw)
        .map_err(|_| "That text is not a Stellarium preset JSON".to_string())?;
    if value.get("schema").and_then(|v| v.as_str()) == Some(PACK_SCHEMA) {
        if value.get("version").and_then(|v| v.as_u64()) != Some(VERSION as u64) {
            return Err(format!("Preset pack version is not supported (expected {VERSION})"));
        }
        let name = value.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let presets = value.get("presets").cloned().unwrap_or(Value::Null);
        let file = PresetFile {
            schema: SCHEMA.into(),
            version: VERSION,
            kind: "pack".into(),
            name,
            data: presets,
        };
        return validate_preset(file);
    }
    let file: PresetFile = serde_json::from_value(value)
        .map_err(|_| "That text is not a Stellarium preset JSON".to_string())?;
    validate_preset(file)
}

fn deep_link(file: &PresetFile) -> String {
    let json = serde_json::to_string(file).unwrap_or_default();
    format!("{IMPORT_PREFIX}?data={}", percent_encode(&json))
}

fn preset_filename(kind: &str, name: &str) -> String {
    format!(
        "stellarium-preset-{}-{}.json",
        safe_file_part(kind),
        safe_file_part(name)
    )
}

fn export_preset(state: &mut App, file: PresetFile) {
    let json = match serde_json::to_string_pretty(&file) {
        Ok(json) => json,
        Err(_) => {
            state.preset_error = "Could not build that preset".into();
            state.render_preset_sheet();
            return;
        }
    };
    let filename = preset_filename(&file.kind, &file.name);
    let link = deep_link(&file);
    let downloaded = backup::download_json(&filename, &json);
    if downloaded {
        modals::copy_text(
            &link,
            &format!("Preset exported · {filename} · import link copied"),
            &format!("Preset exported · {filename}"),
        );
    } else {
        modals::copy_text(
            &json,
            &format!("Preset JSON copied · {filename} download blocked"),
            "Could not download or copy the preset",
        );
    }
    state.preset_note = format!("Exported {} · {filename}", file.name);
    state.preset_error.clear();
    state.render_preset_sheet();
}

pub fn export_app(state: &mut App, pkg: &str) {
    let Some(app) = state.apps.iter().find(|app| app.pkg == pkg) else {
        state.preset_error = "That app is no longer in the list".into();
        state.render_preset_sheet();
        return;
    };
    let mut overrides = BTreeMap::new();
    for key in OVERRIDE_KEYS {
        if let Some(value) = app.overrides.get(key) {
            if backup::override_value_allowed(key, value) {
                overrides.insert(key.to_string(), value.trim().to_string());
            }
        }
    }
    if overrides.is_empty() {
        state.preset_error = format!("{} has no saved overrides to export", app.name);
        state.render_preset_sheet();
        return;
    }
    let data = AppPresetData {
        pkg: app.pkg.clone(),
        name: app.name.clone(),
        overrides,
    };
    let file = PresetFile {
        schema: SCHEMA.into(),
        version: VERSION,
        kind: "app_override".into(),
        name: format!("{} overrides", app.name),
        data: serde_json::to_value(data).unwrap_or(Value::Null),
    };
    export_preset(state, file);
}

pub fn export_rule(state: &mut App, index: usize) {
    let Some(rule) = state.automation_rules.get(index).cloned() else {
        state.preset_error = "That automation rule no longer exists".into();
        state.render_preset_sheet();
        return;
    };
    let Some(clean) = extras::sanitize_full_rule(&rule) else {
        state.preset_error = "That automation rule cannot be exported".into();
        state.render_preset_sheet();
        return;
    };
    let name = if clean.name.is_empty() {
        extras::rule_summary(&clean)
    } else {
        clean.name.clone()
    };
    let file = PresetFile {
        schema: SCHEMA.into(),
        version: VERSION,
        kind: "automation_rule".into(),
        name,
        data: serde_json::to_value(clean).unwrap_or(Value::Null),
    };
    export_preset(state, file);
}

pub fn export_theme(state: &mut App, index: usize) {
    let Some(pack) = state.theme_custom.get(index).cloned() else {
        state.preset_error = "That theme pack no longer exists".into();
        state.render_preset_sheet();
        return;
    };
    let Some(clean) = themes::sanitize_pack(pack) else {
        state.preset_error = "That theme pack cannot be exported".into();
        state.render_preset_sheet();
        return;
    };
    let file = PresetFile {
        schema: SCHEMA.into(),
        version: VERSION,
        kind: "theme".into(),
        name: clean.name.clone(),
        data: serde_json::to_value(clean).unwrap_or(Value::Null),
    };
    export_preset(state, file);
}

pub fn export_pack(state: &mut App) {
    let mut presets: Vec<PresetFile> = Vec::new();
    for app in &state.apps {
        let mut overrides = BTreeMap::new();
        for key in OVERRIDE_KEYS {
            if let Some(value) = app.overrides.get(key) {
                if backup::override_value_allowed(key, value) {
                    overrides.insert(key.to_string(), value.trim().to_string());
                }
            }
        }
        if overrides.is_empty() {
            continue;
        }
        presets.push(PresetFile {
            schema: SCHEMA.into(),
            version: VERSION,
            kind: "app_override".into(),
            name: format!("{} overrides", app.name),
            data: serde_json::json!({"pkg": app.pkg, "name": app.name, "overrides": overrides}),
        });
    }
    for rule in &state.automation_rules {
        if let Some(clean) = extras::sanitize_full_rule(rule) {
            let name = if clean.name.is_empty() {
                extras::rule_summary(&clean)
            } else {
                clean.name.clone()
            };
            presets.push(PresetFile {
                schema: SCHEMA.into(),
                version: VERSION,
                kind: "automation_rule".into(),
                name,
                data: serde_json::to_value(clean).unwrap_or(Value::Null),
            });
        }
    }
    for pack in &state.theme_custom {
        if let Some(clean) = themes::sanitize_pack(pack.clone()) {
            presets.push(PresetFile {
                schema: SCHEMA.into(),
                version: VERSION,
                kind: "theme".into(),
                name: clean.name.clone(),
                data: serde_json::to_value(clean).unwrap_or(Value::Null),
            });
        }
    }
    if presets.is_empty() {
        state.preset_error = "Nothing to pack yet: save an app override, automation rule or custom theme first".into();
        state.render_preset_sheet();
        return;
    }
    presets.truncate(MAX_PACK_PRESETS);
    let file = PresetFile {
        schema: SCHEMA.into(),
        version: VERSION,
        kind: "pack".into(),
        name: format!("Community pack · {}", presets.len()),
        data: serde_json::to_value(presets).unwrap_or(Value::Null),
    };
    export_preset(state, file);
}

/// Built-in example pack shown in the share sheet. It contains one app
/// override, one automation rule and one theme pack so users can preview the
/// combined format before importing community packs.
pub fn sample_pack_file() -> PresetFile {
    let app = PresetFile {
        schema: SCHEMA.into(),
        version: VERSION,
        kind: "app_override".into(),
        name: "Soul Knight tuned".into(),
        data: serde_json::json!({
            "pkg": "com.ChillyRoom.DungeonShooter",
            "name": "Soul Knight",
            "overrides": {"dnd": "On", "launchBoost": "On", "freezer": "Freeze", "guardTemp": "42"}
        }),
    };
    let rule = PresetFile {
        schema: SCHEMA.into(),
        version: VERSION,
        kind: "automation_rule".into(),
        name: "Night Eco sample".into(),
        data: serde_json::json!({
            "id": "sample-night-eco",
            "trigger": "time",
            "value": "22:00",
            "profile": 3,
            "action": "profile",
            "action_value": "3",
            "priority": 5,
            "lock_minutes": 480,
            "name": "Night Eco sample",
            "enabled": true
        }),
    };
    let theme = PresetFile {
        schema: SCHEMA.into(),
        version: VERSION,
        kind: "theme".into(),
        name: "Midnight sample".into(),
        data: serde_json::json!({
            "name": "Midnight sample",
            "theme": "dark",
            "palette": "periwinkle",
            "corners": "rounded",
            "nav_style": "floating",
            "tab_labels": "selected",
            "gradient": 50.0,
            "accent_intensity": 100.0,
            "nav_radius": 20.0,
            "nav_vibrant": true,
            "blur": true,
            "banner_theme_mode": "auto",
            "banner_theme": "night"
        }),
    };
    PresetFile {
        schema: SCHEMA.into(),
        version: VERSION,
        kind: "pack".into(),
        name: "Stellarium starter pack".into(),
        data: serde_json::json!([app, rule, theme]),
    }
}

pub fn preview_sample_pack(state: &mut App) {
    let file = sample_pack_file();
    match validate_preset(file) {
        Ok(clean) => {
            state.preset_note = format!("Ready to import · {} · {}", kind_label(&clean.kind), clean.name);
            state.preset_error.clear();
            state.preset_preview = Some(clean);
        }
        Err(error) => {
            state.preset_preview = None;
            state.preset_note.clear();
            state.preset_error = error;
        }
    }
    state.render_preset_sheet();
}

fn describe(file: &PresetFile) -> Vec<String> {
    match file.kind.as_str() {
        "app_override" => match serde_json::from_value::<AppPresetData>(file.data.clone()) {
            Ok(data) => {
                let mut lines = vec![format!("App: {} ({})", data.name, data.pkg)];
                for (key, value) in &data.overrides {
                    lines.push(format!("{key} = {value}"));
                }
                lines
            }
            Err(_) => Vec::new(),
        },
        "automation_rule" => match serde_json::from_value::<AutomationRule>(file.data.clone()) {
            Ok(rule) => vec![
                format!("Rule: {}", extras::rule_summary(&rule)),
                format!("Priority {} · lock {} min", rule.priority, rule.lock_minutes),
            ],
            Err(_) => Vec::new(),
        },
        "theme" => match serde_json::from_value::<ThemePack>(file.data.clone()) {
            Ok(pack) => vec![
                format!("Theme: {} · palette {}", pack.theme, pack.palette),
                format!("Corners {} · navigation {}", pack.corners, pack.nav_style),
                format!("Gradient {:.0}% · blur {}", pack.gradient, if pack.blur { "on" } else { "off" }),
            ],
            Err(_) => Vec::new(),
        },
        "pack" => match serde_json::from_value::<Vec<PresetFile>>(file.data.clone()) {
            Ok(items) => {
                let mut lines = vec![format!("Pack with {} preset(s)", items.len())];
                for item in items.iter().take(12) {
                    lines.push(format!("{} · {}", kind_label(&item.kind), item.name));
                }
                if items.len() > 12 {
                    lines.push(format!("... and {} more", items.len() - 12));
                }
                lines
            }
            Err(_) => Vec::new(),
        },
        _ => Vec::new(),
    }
}

fn kind_label(kind: &str) -> &'static str {
    match kind {
        "app_override" => "App overrides",
        "automation_rule" => "Automation rule",
        "theme" => "Theme pack",
        "pack" => "Preset pack",
        _ => "Preset",
    }
}

pub fn preview_input(state: &mut App, input: &str) {
    match parse_preset_input(input) {
        Ok(file) => {
            state.preset_note = format!("Ready to import · {} · {}", kind_label(&file.kind), file.name);
            state.preset_error.clear();
            state.preset_preview = Some(file);
        }
        Err(error) => {
            state.preset_preview = None;
            state.preset_note.clear();
            state.preset_error = error;
        }
    }
    state.render_preset_sheet();
}

pub fn import_link(state: &mut App, payload: &str) {
    state.preset_preview = None;
    state.preset_error.clear();
    state.preset_note.clear();
    preview_input(state, payload);
    if !state.layer_open("presetSheetLayer") {
        state.open_layer("presetSheetLayer");
    }
    if !state.preset_error.is_empty() {
        let error = state.preset_error.clone();
        state.toast(&error, "alert");
    }
}

pub fn apply_preview(state: &mut App) {
    let Some(file) = state.preset_preview.clone() else {
        state.toast("Preview a preset first", "info");
        return;
    };
    let result = match file.kind.as_str() {
        "app_override" => apply_app(state, &file),
        "automation_rule" => apply_rule(state, &file),
        "theme" => apply_theme(state, &file),
        "pack" => apply_pack(state, &file),
        _ => Err("Unknown preset type".to_string()),
    };
    match result {
        Ok(message) => {
            state.preset_preview = None;
            state.preset_error.clear();
            state.preset_note = message.clone();
            state.toast(&message, "check");
            state.render_preset_sheet();
        }
        Err(error) => {
            state.preset_note.clear();
            state.preset_error = error.clone();
            state.toast(&error, "alert");
            state.render_preset_sheet();
        }
    }
}

fn apply_pack(state: &mut App, file: &PresetFile) -> Result<String, String> {
    let items: Vec<PresetFile> = serde_json::from_value(file.data.clone())
        .map_err(|_| "Preset pack is no longer valid".to_string())?;
    if items.is_empty() {
        return Err("Preset pack is empty".into());
    }
    let mut applied = 0usize;
    let mut failures: Vec<String> = Vec::new();
    for item in &items {
        let clean = validate_preset(item.clone())?;
        let result = match clean.kind.as_str() {
            "app_override" => apply_app(state, &clean),
            "automation_rule" => apply_rule(state, &clean),
            "theme" => apply_theme(state, &clean),
            _ => Err("Unknown preset type".to_string()),
        };
        match result {
            Ok(_) => applied += 1,
            Err(error) => failures.push(format!("{}: {error}", clean.name)),
        }
    }
    if applied == 0 {
        return Err(format!("No presets from that pack could be applied · {}", failures.join("; ")));
    }
    if failures.is_empty() {
        Ok(format!("Imported {} preset(s) from the pack", applied))
    } else {
        Ok(format!("Imported {applied} preset(s); skipped {}: {}", failures.len(), failures.join("; ")))
    }
}

fn apply_app(state: &mut App, file: &PresetFile) -> Result<String, String> {
    let data: AppPresetData = serde_json::from_value(file.data.clone())
        .map_err(|_| "App preset is no longer valid".to_string())?;
    let overrides = clean_overrides(
        &serde_json::to_value(&data.overrides).unwrap_or(Value::Null),
    );
    if overrides.is_empty() {
        return Err("App preset has no supported overrides".into());
    }
    let Some(app) = state.apps.iter_mut().find(|app| app.pkg == data.pkg) else {
        return Err(format!("No installed app matches {}", data.pkg));
    };
    for (key, value) in &overrides {
        app.overrides.insert(key.clone(), value.clone());
    }
    let count = overrides.len();
    let name = app.name.clone();
    let service = app.service;
    if host::present() {
        for (key, value) in &overrides {
            if let Some((config_key, config_value)) =
                host::app_override_to_config(key, value)
            {
                host::set_app_config(&data.pkg, config_key, &config_value);
            }
        }
        if service {
            host::set_app_enabled(&data.pkg, true);
        }
    }
    state.render_apps();
    state.render_parity_summaries();
    state.sync_switches();
    Ok(format!("Imported {count} override(s) for {name}"))
}

fn apply_rule(state: &mut App, file: &PresetFile) -> Result<String, String> {
    let mut rule: AutomationRule = serde_json::from_value(file.data.clone())
        .map_err(|_| "Automation preset is no longer valid".to_string())?;
    let stamp = (js_sys::Date::now() as u64) & 0xFFFF_FFFF;
    let id = format!("rule-{stamp:x}-i{}", state.automation_rules.len());
    rule.id = id;
    let clean = extras::sanitize_full_rule(&rule)
        .ok_or_else(|| "Automation preset has an invalid trigger or action".to_string())?;
    let label = extras::rule_summary(&clean);
    state.automation_rules.push(clean);
    state
        .automation_rules
        .sort_by(|a, b| b.priority.cmp(&a.priority));
    state.persist_automation_rules();
    state.render_automation();
    Ok(format!("Imported automation rule · {label}"))
}

fn apply_theme(state: &mut App, file: &PresetFile) -> Result<String, String> {
    let raw: ThemePack = serde_json::from_value(file.data.clone())
        .map_err(|_| "Theme preset is no longer valid".to_string())?;
    let Some(mut pack) = themes::sanitize_pack(raw) else {
        return Err("Theme preset has invalid appearance values".into());
    };
    if state.theme_custom.len() >= MAX_CUSTOM_PACKS {
        return Err("Theme preset limit reached · delete one first".into());
    }
    let mut name = pack.name.clone();
    let mut suffix = 2;
    while state
        .theme_custom
        .iter()
        .any(|existing| existing.name.eq_ignore_ascii_case(&name))
        || themes::builtin_packs()
            .iter()
            .any(|builtin| builtin.name.eq_ignore_ascii_case(&name))
    {
        name = format!("{} {}", pack.name, suffix);
        suffix += 1;
        if suffix > 50 {
            return Err("Could not find a free name for that theme preset".into());
        }
    }
    pack.name = name.clone();
    state.theme_custom.push(pack);
    state.persist_theme_presets();
    let applied = state.apply_theme_pack(&name);
    state.render_theme_packs();
    if applied {
        Ok(format!("Imported theme preset · {name}"))
    } else {
        Err(format!("Saved {name} but could not apply it"))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ExportChoice {
    pub label: String,
    pub detail: String,
    pub action: &'static str,
    pub attr: &'static str,
    pub value: String,
}

pub fn export_choices(state: &App) -> Vec<ExportChoice> {
    let mut out = Vec::new();
    for app in &state.apps {
        let count = OVERRIDE_KEYS
            .iter()
            .filter(|key| {
                app.overrides
                    .get(**key)
                    .is_some_and(|value| backup::override_value_allowed(key, value))
            })
            .count();
        if count > 0 {
            out.push(ExportChoice {
                label: app.name.clone(),
                detail: format!("{count} override{} · {}", if count == 1 { "" } else { "s" }, app.pkg),
                action: "preset-export-app",
                attr: "data-pkg",
                value: app.pkg.clone(),
            });
        }
    }
    for (index, rule) in state.automation_rules.iter().enumerate() {
        out.push(ExportChoice {
            label: if rule.name.is_empty() {
                extras::rule_summary(rule)
            } else {
                rule.name.clone()
            },
            detail: extras::rule_summary(rule),
            action: "preset-export-rule",
            attr: "data-index",
            value: index.to_string(),
        });
    }
    for (index, pack) in state.theme_custom.iter().enumerate() {
        out.push(ExportChoice {
            label: pack.name.clone(),
            detail: format!("{} · {}", pack.theme, pack.palette),
            action: "preset-export-theme",
            attr: "data-index",
            value: index.to_string(),
        });
    }
    out
}

impl App {
    pub fn render_preset_sheet(&self) {
        let mut exports = String::new();
        let choices = export_choices(self);
        if choices.is_empty() {
            exports.push_str(
                r##"<p class="bench-empty">No app overrides, automation rules or custom themes to share yet.</p>"##,
            );
        }
        for choice in choices {
            exports.push_str(&format!(
                r##"<button class="row" type="button" data-action="{}" {}="{}"><span class="row-main"><span class="row-title">{}</span><span class="row-sub">{}</span></span><span class="row-tail">Export</span></button>"##,
                choice.action,
                choice.attr,
                dom::html_escape(&choice.value),
                dom::html_escape(&choice.label),
                dom::html_escape(&choice.detail),
            ));
        }
        dom::set_html("#presetExports", &exports);

        let status_html = if !self.preset_error.is_empty() {
            format!(
                r##"<p class="safety-doctor-empty" style="color:var(--danger)">{}</p>"##,
                dom::html_escape(&self.preset_error)
            )
        } else if !self.preset_note.is_empty() {
            format!(
                r##"<p class="safety-doctor-empty">{}</p>"##,
                dom::html_escape(&self.preset_note)
            )
        } else {
            String::new()
        };
        dom::set_html("#presetStatus", &status_html);
        dom::set_hidden("#presetStatus", status_html.is_empty());

        let preview_html = match &self.preset_preview {
            Some(file) => {
                let lines = describe(file)
                    .into_iter()
                    .map(|line| format!("<li>{}</li>", dom::html_escape(&line)))
                    .collect::<Vec<_>>()
                    .join("");
                format!(
                    r##"<div class="safety-section" id="presetPreviewCard">
  <div class="safety-section-head"><div><h3>Import preview · {}</h3><p>{}</p></div></div>
  <ul class="safety-preview-list">{lines}</ul>
  <div class="safety-dry-actions">
    <button class="btn btn-primary safety-small-btn" type="button" data-action="preset-apply"><svg class="i"><use href="#i-check"/></svg>Apply preset</button>
    <button class="btn btn-ghost safety-small-btn" type="button" data-action="preset-discard">Discard</button>
  </div>
</div>"##,
                    dom::html_escape(kind_label(&file.kind)),
                    dom::html_escape(&file.name),
                )
            }
            None => String::new(),
        };
        dom::set_html("#presetPreview", &preview_html);
    }

    pub fn open_preset_sheet(&mut self) {
        self.preset_error.clear();
        self.preset_note.clear();
        self.render_preset_sheet();
        if !self.layer_open("presetSheetLayer") {
            self.open_layer("presetSheetLayer");
        }
    }

    pub fn close_preset_sheet(&mut self) {
        self.close_layer("presetSheetLayer");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn app_file() -> PresetFile {
        PresetFile {
            schema: SCHEMA.into(),
            version: VERSION,
            kind: "app_override".into(),
            name: "Demo overrides".into(),
            data: json!({"pkg": "com.example.game", "name": "Demo", "overrides": {"dnd": "On", "bogus": "On"}}),
        }
    }

    #[test]
    fn validates_and_drops_unknown_app_overrides() {
        let cleaned = validate_preset(app_file()).expect("valid preset");
        let data: AppPresetData = serde_json::from_value(cleaned.data).unwrap();
        assert_eq!(data.overrides.len(), 1);
        assert_eq!(data.overrides.get("dnd").map(String::as_str), Some("On"));
    }

    #[test]
    fn deep_link_round_trip() {
        let file = app_file();
        let link = deep_link(&file);
        assert!(link.starts_with("stellarium://import?data="));
        let parsed = parse_preset_input(&link).expect("link parses");
        assert_eq!(parsed.kind, "app_override");
    }

    #[test]
    fn rejects_other_schemes_and_bad_schema() {
        assert!(parse_preset_input("stellarium://profile/eco").is_err());
        let mut file = app_file();
        file.schema = "other".into();
        assert!(validate_preset(file).is_err());
    }
}
