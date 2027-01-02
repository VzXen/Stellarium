//! JSON backup and restore for the settings Stellarium owns itself.
//!
//! The file carries UI preferences, per-app overrides, saved theme presets
//! and the Banner Studio layout. Every section is validated on import, one
//! entry at a time, and the report says honestly how many entries were
//! restored and how many were skipped. The banner photo is a blob and stays
//! on the device; the encrypted `.azenith` backup keeps its own native flow.

use std::collections::{BTreeMap, HashMap, HashSet};

use gloo_timers::callback::Timeout;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use wasm_bindgen::closure::Closure;
use wasm_bindgen::JsCast;
use js_sys::JsString;
use web_sys::{Blob, BlobPropertyBag, File, FileReader, HtmlAnchorElement, HtmlElement, HtmlInputElement, Url};

use crate::banner::sanitize_banner_layout;
use crate::choices::OVERRIDE_KEYS;
use crate::dom;
use crate::host;
use crate::modals::{copy_text, ModalOptions};
use crate::prefs::{self, PrefsPreset};
use crate::state::{App, AppProfile, BannerConf, BannerSnapshot, CustomText, TextStyle};
use crate::themes::{self, ThemePack};
use crate::with_app_mut;

pub const SCHEMA: &str = "stellarium.backup";
pub const VERSION: u32 = 1;

const MAX_BACKUP_BYTES: f64 = 512.0 * 1024.0;
const MAX_PREF_KEY_CHARS: usize = 96;
const MAX_PREF_VALUE_CHARS: usize = 256;
const MAX_OVERRIDE_VALUE_CHARS: usize = 32;
const MAX_CUSTOM_TEXTS: usize = 64;
const MAX_TEXT_STYLES: usize = 80;
const MAX_TEXT_CHARS: usize = 32;
const MAX_CUSTOM_FONT_ID_CHARS: usize = 40;

const BUILTIN_BANNER_KEYS: [&str; 5] = ["kernel", "alive", "word", "beta", "status"];

/// The exact JSON document written by "Export backup JSON".
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BackupFile {
    pub schema: String,
    pub version: u32,
    #[serde(default)]
    pub exported_at: String,
    #[serde(default)]
    pub preferences: BTreeMap<String, String>,
    #[serde(default)]
    pub app_overrides: BTreeMap<String, BTreeMap<String, String>>,
    #[serde(default)]
    pub theme_presets: Vec<ThemePack>,
    #[serde(default)]
    pub prefs_presets: Vec<PrefsPreset>,
    #[serde(default)]
    pub banner: BannerSnapshot,
}

impl Default for BackupFile {
    fn default() -> Self {
        Self {
            schema: SCHEMA.into(),
            version: VERSION,
            exported_at: String::new(),
            preferences: BTreeMap::new(),
            app_overrides: BTreeMap::new(),
            theme_presets: Vec::new(),
            prefs_presets: Vec::new(),
            banner: BannerSnapshot::default(),
        }
    }
}

/// Result of validating a backup file before it touches the app state.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ParsedBackup {
    pub exported_at: String,
    pub preferences: BTreeMap<String, String>,
    pub rejected_preferences: usize,
    pub app_overrides: BTreeMap<String, BTreeMap<String, String>>,
    pub rejected_overrides: usize,
    pub presets: Vec<ThemePack>,
    pub rejected_presets: usize,
    pub prefs_presets: Vec<PrefsPreset>,
    pub rejected_prefs_presets: usize,
    /// `None` when the file has no banner section or the section is unusable.
    pub banner: Option<BannerSnapshot>,
    pub rejected_banner: usize,
}

/// What actually reached the app after an import, used for the report modal.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BackupReport {
    pub preferences: usize,
    pub rejected_preferences: usize,
    pub override_entries: usize,
    pub override_apps: usize,
    pub rejected_overrides: usize,
    pub presets: usize,
    pub presets_saved: bool,
    pub rejected_presets: usize,
    pub prefs_presets: usize,
    pub prefs_presets_saved: bool,
    pub rejected_prefs_presets: usize,
    pub banner: bool,
    pub banner_saved: bool,
    pub rejected_banner: usize,
}

impl BackupReport {
    pub fn rejected_total(&self) -> usize {
        self.rejected_preferences
            + self.rejected_overrides
            + self.rejected_presets
            + self.rejected_prefs_presets
            + self.rejected_banner
    }

    pub fn applied_total(&self) -> usize {
        self.preferences
            + self.override_entries
            + self.presets
            + self.prefs_presets
            + usize::from(self.banner)
    }

    /// Title and icon for the report modal, kept honest when nothing applied.
    pub fn headline(&self) -> (&'static str, &'static str, &'static str) {
        let rejected = self.rejected_total();
        let applied = self.applied_total();
        if rejected == 0 && applied > 0 {
            ("Backup restored", "i-check-circle", "primary")
        } else if rejected == 0 {
            ("Nothing to restore", "i-info", "neutral")
        } else if applied > 0 {
            ("Backup restored with skipped entries", "i-alert", "neutral")
        } else {
            ("Backup skipped", "i-alert", "danger")
        }
    }

    pub fn lines(&self) -> Vec<String> {
        let mut lines = Vec::new();
        lines.push(match (self.preferences, self.rejected_preferences) {
            (0, 0) => "Preferences · none in backup".to_string(),
            (n, 0) => format!("Preferences · {n} restored"),
            (n, r) => format!("Preferences · {n} restored · {r} skipped"),
        });
        if self.override_apps == 0 && self.rejected_overrides == 0 {
            lines.push("App overrides · none in backup".to_string());
        } else if self.override_apps == 0 {
            lines.push(format!(
                "App overrides · {} skipped (no valid entries for a known app)",
                self.rejected_overrides
            ));
        } else {
            let mut line = format!(
                "App overrides · {} restored on {} {}",
                self.override_entries,
                self.override_apps,
                if self.override_apps == 1 { "app" } else { "apps" }
            );
            if self.rejected_overrides > 0 {
                line.push_str(&format!(" · {} skipped", self.rejected_overrides));
            }
            lines.push(line);
        }
        let preset_line = if self.presets > 0 {
            let saved = if self.presets_saved {
                String::new()
            } else {
                " (this session only — storage rejected the save)".to_string()
            };
            let skipped = if self.rejected_presets > 0 {
                format!(" · {} skipped", self.rejected_presets)
            } else {
                String::new()
            };
            format!(
                "Theme presets · {} restored{saved}{skipped}",
                self.presets
            )
        } else if self.rejected_presets > 0 {
            format!(
                "Theme presets · kept current · {} skipped",
                self.rejected_presets
            )
        } else {
            "Theme presets · none in backup".to_string()
        };
        lines.push(preset_line);
        let prefs_preset_line = if self.prefs_presets > 0 {
            let saved = if self.prefs_presets_saved {
                String::new()
            } else {
                " (this session only — storage rejected the save)".to_string()
            };
            let skipped = if self.rejected_prefs_presets > 0 {
                format!(" · {} skipped", self.rejected_prefs_presets)
            } else {
                String::new()
            };
            format!(
                "Preference presets · {} restored{saved}{skipped}",
                self.prefs_presets
            )
        } else if self.rejected_prefs_presets > 0 {
            format!(
                "Preference presets · kept current · {} skipped",
                self.rejected_prefs_presets
            )
        } else {
            "Preference presets · none in backup".to_string()
        };
        lines.push(prefs_preset_line);
        let banner_line = if self.banner {
            let saved = if self.banner_saved {
                String::new()
            } else {
                " (this session only — layout not saved on this device)".to_string()
            };
            let skipped = if self.rejected_banner > 0 {
                format!(" · {} skipped", self.rejected_banner)
            } else {
                String::new()
            };
            format!("Banner layout · restored{saved}{skipped}")
        } else if self.rejected_banner > 0 {
            "Banner layout · skipped (invalid data)".to_string()
        } else {
            "Banner layout · none in backup".to_string()
        };
        lines.push(banner_line);
        lines.push("Banner photo · not included in JSON backups".to_string());
        lines
    }
}

fn valid_pref_entry(key: &str, value: &str) -> bool {
    (key.starts_with("ui.") || key.starts_with("app."))
        && key.len() <= MAX_PREF_KEY_CHARS
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        && value.chars().count() <= MAX_PREF_VALUE_CHARS
        && !value.chars().any(|c| c.is_control())
}

fn valid_package(pkg: &str) -> bool {
    (3..=128).contains(&pkg.len())
        && pkg.contains('.')
        && pkg
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_'))
}

/// True when an override value is one the app can apply to the daemon.
pub fn override_value_allowed(key: &str, value: &str) -> bool {
    if !OVERRIDE_KEYS.contains(&key) {
        return false;
    }
    let value = value.trim();
    if value.is_empty()
        || value.len() > MAX_OVERRIDE_VALUE_CHARS
        || value.eq_ignore_ascii_case("default")
        || value.chars().any(|c| c.is_control())
    {
        return false;
    }
    if key == "boostDuration" {
        let Some(digits) = value.strip_suffix('s') else {
            return false;
        };
        return digits
            .parse::<u32>()
            .map(|seconds| (5..=300).contains(&seconds))
            .unwrap_or(false);
    }
    if key == "refresh" {
        let digits = value.strip_suffix(" Hz").unwrap_or(value);
        return digits
            .parse::<u32>()
            .map(|hz| (30..=240).contains(&hz))
            .unwrap_or(false);
    }
    let Some((_, config_value)) = host::app_override_to_config(key, value) else {
        return false;
    };
    !config_value.is_empty() && config_value != "default"
}

/// Merges the in-memory prefs with the local mirror, keeping only the
/// namespaced UI preferences with bounded values.
pub fn collect_preferences(
    state_prefs: &HashMap<String, String>,
    local: Option<&Value>,
) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for (key, value) in state_prefs {
        if valid_pref_entry(key, value) {
            out.insert(key.clone(), value.clone());
        }
    }
    if let Some(Value::Object(map)) = local {
        for (key, value) in map {
            if let Some(text) = value.as_str() {
                if valid_pref_entry(key, text) {
                    out.insert(key.clone(), text.to_string());
                }
            }
        }
    }
    out
}

/// Collects the active per-app overrides worth carrying to another device.
pub fn collect_overrides(apps: &[AppProfile]) -> BTreeMap<String, BTreeMap<String, String>> {
    let mut out = BTreeMap::new();
    for app in apps {
        if !valid_package(&app.pkg) {
            continue;
        }
        let mut map = BTreeMap::new();
        for key in OVERRIDE_KEYS {
            let Some(value) = app.overrides.get(key) else {
                continue;
            };
            let value = value.trim();
            if override_value_allowed(key, value) {
                map.insert(key.to_string(), value.to_string());
            }
        }
        if !map.is_empty() {
            out.insert(app.pkg.clone(), map);
        }
    }
    out
}

/// Sanitizes the banner section entry by entry. Returns the cleaned snapshot
/// plus how many entries were skipped because they were malformed or outside
/// the ranges the Banner Studio accepts.
pub fn sanitize_backup_banner(value: &Value) -> Result<(BannerSnapshot, usize), ()> {
    let Some(obj) = value.as_object() else {
        return Err(());
    };
    let mut rejected = 0usize;

    // Custom labels first: layout and style keys are checked against them.
    let mut custom_texts: Vec<CustomText> = Vec::new();
    let mut ids: HashSet<String> = HashSet::new();
    match obj.get("custom_texts") {
        None | Some(Value::Null) => {}
        Some(Value::Array(entries)) => {
            for entry in entries {
                let Ok(item) = serde_json::from_value::<CustomText>(entry.clone()) else {
                    rejected += 1;
                    continue;
                };
                if custom_texts.len() >= MAX_CUSTOM_TEXTS {
                    rejected += 1;
                    continue;
                }
                let Some(seq) = item.id.strip_prefix("label-").and_then(|n| n.parse::<u32>().ok())
                else {
                    rejected += 1;
                    continue;
                };
                if seq == 0 || item.id.len() > 32 || ids.contains(&item.id) {
                    rejected += 1;
                    continue;
                }
                let clean: String = item
                    .text
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
                    .chars()
                    .take(MAX_TEXT_CHARS)
                    .collect();
                if clean.is_empty() {
                    rejected += 1;
                    continue;
                }
                ids.insert(item.id.clone());
                let coord = |raw: f64| {
                    if raw.is_finite() {
                        (raw.clamp(0.0, 100.0) * 100.0).round() / 100.0
                    } else {
                        50.0
                    }
                };
                let x = coord(item.x);
                let y = coord(item.y);
                custom_texts.push(CustomText {
                    id: item.id,
                    text: clean,
                    x,
                    y,
                    base_x: coord(item.base_x),
                    base_y: coord(item.base_y),
                });
            }
        }
        Some(_) => rejected += 1,
    }

    let mut raw_layout: HashMap<String, BannerConf> = HashMap::new();
    match obj.get("layout") {
        None | Some(Value::Null) => {}
        Some(Value::Object(map)) => {
            for (key, entry) in map {
                match serde_json::from_value::<BannerConf>(entry.clone()) {
                    Ok(conf) => {
                        raw_layout.insert(key.clone(), conf);
                    }
                    Err(_) => rejected += 1,
                }
            }
        }
        Some(_) => rejected += 1,
    }
    let mut layout = sanitize_banner_layout(&raw_layout);
    // Orphan custom-label entries have no matching label in this backup.
    layout.retain(|key, _| !key.starts_with("label-") || ids.contains(key));
    rejected += raw_layout
        .keys()
        .filter(|key| !layout.contains_key(*key))
        .count();

    let mut text_styles: HashMap<String, TextStyle> = HashMap::new();
    match obj.get("text_styles") {
        None | Some(Value::Null) => {}
        Some(Value::Object(map)) => {
            for (key, entry) in map {
                if text_styles.len() >= MAX_TEXT_STYLES {
                    rejected += 1;
                    continue;
                }
                let known = BUILTIN_BANNER_KEYS.contains(&key.as_str()) || ids.contains(key);
                if !known {
                    rejected += 1;
                    continue;
                }
                let Ok(style) = serde_json::from_value::<TextStyle>(entry.clone()) else {
                    rejected += 1;
                    continue;
                };
                let font = clean_style_font(&style.font);
                let size = if style.size.is_finite() {
                    style.size.clamp(60.0, 180.0)
                } else {
                    100.0
                };
                text_styles.insert(key.clone(), TextStyle { font, size });
            }
        }
        Some(_) => rejected += 1,
    }

    let max_label = ids
        .iter()
        .filter_map(|id| id.strip_prefix("label-").and_then(|n| n.parse::<u32>().ok()))
        .max()
        .unwrap_or(0);
    let raw_seq = obj
        .get("text_seq")
        .and_then(Value::as_u64)
        .unwrap_or(0)
        .min(100_000) as u32;
    let text_seq = raw_seq.max(max_label);

    Ok((
        BannerSnapshot {
            layout,
            custom_texts,
            text_styles,
            text_seq,
        },
        rejected,
    ))
}

fn clean_style_font(raw: &str) -> String {
    let value = raw.trim();
    if matches!(value, "default" | "sans" | "serif" | "mono") {
        return value.to_string();
    }
    if let Some(id) = value.strip_prefix("font:") {
        if !id.is_empty()
            && id.len() <= MAX_CUSTOM_FONT_ID_CHARS
            && id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
        {
            return format!("font:{id}");
        }
    }
    "default".to_string()
}

/// Parses and validates a backup document. Schema and version mismatches are
/// refused outright; inside a supported file each section is cleaned entry
/// by entry so one bad row cannot discard the rest.
pub fn parse_backup(raw: &str) -> Result<ParsedBackup, String> {
    let value: Value =
        serde_json::from_str(raw).map_err(|_| "That file is not valid JSON".to_string())?;
    let Some(obj) = value.as_object() else {
        return Err("That file is not a Stellarium backup".to_string());
    };
    match obj.get("schema").and_then(Value::as_str) {
        Some(SCHEMA) => {}
        _ => return Err("That file is not a Stellarium backup".to_string()),
    }
    let version = obj.get("version").and_then(Value::as_u64).unwrap_or(0);
    if version == 0 {
        return Err("This backup has no valid version number".to_string());
    }
    if version > u64::from(VERSION) {
        return Err(format!(
            "This backup uses format v{version}, made by a newer Stellarium; this build reads up to v{VERSION}"
        ));
    }

    let mut parsed = ParsedBackup {
        exported_at: obj
            .get("exported_at")
            .and_then(Value::as_str)
            .unwrap_or("")
            .chars()
            .take(40)
            .collect(),
        ..Default::default()
    };

    match obj.get("preferences") {
        None | Some(Value::Null) => {}
        Some(Value::Object(map)) => {
            for (key, value) in map {
                match value.as_str() {
                    Some(text) if valid_pref_entry(key, text) => {
                        parsed.preferences.insert(key.clone(), text.to_string());
                    }
                    _ => parsed.rejected_preferences += 1,
                }
            }
        }
        Some(_) => parsed.rejected_preferences += 1,
    }

    match obj.get("app_overrides") {
        None | Some(Value::Null) => {}
        Some(Value::Object(packages)) => {
            for (pkg, entries) in packages {
                if !valid_package(pkg) {
                    let count = entries.as_object().map(|m| m.len().max(1)).unwrap_or(1);
                    parsed.rejected_overrides += count;
                    continue;
                }
                let Some(entries) = entries.as_object() else {
                    parsed.rejected_overrides += 1;
                    continue;
                };
                let mut clean: BTreeMap<String, String> = BTreeMap::new();
                for (key, value) in entries {
                    match value.as_str() {
                        Some(text) if override_value_allowed(key, text) => {
                            clean.insert(key.clone(), text.trim().to_string());
                        }
                        _ => parsed.rejected_overrides += 1,
                    }
                }
                if !clean.is_empty() {
                    parsed.app_overrides.insert(pkg.clone(), clean);
                }
            }
        }
        Some(_) => parsed.rejected_overrides += 1,
    }

    match obj.get("theme_presets") {
        None | Some(Value::Null) => {}
        Some(Value::Array(entries)) => {
            let (packs, rejected) = themes::sanitize_preset_values(entries);
            parsed.presets = packs;
            parsed.rejected_presets = rejected;
        }
        Some(_) => parsed.rejected_presets += 1,
    }

    match obj.get("prefs_presets") {
        None | Some(Value::Null) => {}
        Some(Value::Array(entries)) => {
            let (presets, rejected) = prefs::sanitize_preset_values(entries);
            parsed.prefs_presets = presets;
            parsed.rejected_prefs_presets = rejected;
        }
        Some(_) => parsed.rejected_prefs_presets += 1,
    }

    match obj.get("banner") {
        None | Some(Value::Null) => {}
        Some(banner) => match sanitize_backup_banner(banner) {
            Ok((snapshot, rejected)) => {
                parsed.banner = Some(snapshot);
                parsed.rejected_banner = rejected;
            }
            Err(()) => parsed.rejected_banner += 1,
        },
    }

    Ok(parsed)
}

fn backup_filename(exported_at: &str) -> String {
    let date: String = exported_at.chars().take(10).collect();
    let valid = date.len() == 10 && date.chars().all(|c| c.is_ascii_digit() || c == '-');
    if valid {
        format!("stellarium-backup-{date}.json")
    } else {
        "stellarium-backup.json".to_string()
    }
}

pub(crate) fn download_json(filename: &str, json: &str) -> bool {
    let Some(document) = web_sys::window().and_then(|window| window.document()) else {
        return false;
    };
    let parts = js_sys::Array::of1(&wasm_bindgen::JsValue::from_str(json));
    let bag = BlobPropertyBag::new();
    bag.set_type("application/json");
    let Ok(blob) = Blob::new_with_str_sequence_and_options(parts.as_ref(), &bag) else {
        return false;
    };
    let Ok(url) = Url::create_object_url_with_blob(&blob) else {
        return false;
    };
    let Some(anchor) = document
        .create_element("a")
        .ok()
        .and_then(|el| el.dyn_into::<HtmlAnchorElement>().ok())
    else {
        let _ = Url::revoke_object_url(&url);
        return false;
    };
    anchor.set_href(&url);
    anchor.set_download(filename);
    let _ = anchor.style().set_property("display", "none");
    // Export runs inside the document click handler. Letting the synthetic
    // anchor click bubble would re-enter that same wasm closure recursively.
    let stop = Closure::wrap(Box::new(|event: web_sys::Event| {
        event.stop_propagation();
    }) as Box<dyn FnMut(_)>);
    let _ = anchor.add_event_listener_with_callback("click", stop.as_ref().unchecked_ref());
    if let Some(body) = document.body() {
        let _ = body.append_child(&anchor);
    }
    anchor.click();
    let _ = anchor.remove_event_listener_with_callback("click", stop.as_ref().unchecked_ref());
    anchor.remove();
    let revoke_url = url.clone();
    Timeout::new(1_000, move || {
        let _ = Url::revoke_object_url(&revoke_url);
    })
    .forget();
    true
}

impl App {
    /// Downloads the JSON backup through the browser, falling back to
    /// copying the JSON to the clipboard when a download cannot start.
    pub fn export_backup_json(&mut self) {
        let exported_at: String = JsString::from(js_sys::Date::new_0().to_iso_string()).into();
        let local = host::local_prefs();
        let payload = BackupFile {
            schema: SCHEMA.to_string(),
            version: VERSION,
            exported_at: exported_at.clone(),
            preferences: collect_preferences(&self.prefs, local.as_ref()),
            app_overrides: collect_overrides(&self.apps),
            theme_presets: self.theme_custom.clone(),
            prefs_presets: self.prefs_presets.clone(),
            banner: self.banner_snapshot(),
        };
        let Ok(json) = serde_json::to_string_pretty(&payload) else {
            self.toast("Could not build the backup file", "alert");
            return;
        };
        let filename = backup_filename(&exported_at);
        if download_json(&filename, &json) {
            self.toast(&format!("Backup JSON saved · {filename}"), "download");
        } else {
            copy_text(
                &json,
                "Download unavailable · backup JSON copied to clipboard",
                "Could not download or copy the backup JSON",
            );
        }
    }

    pub fn pick_backup_file(&self) {
        Timeout::new(0, || {
            if let Some(input) = dom::by_id("backupFileInput") {
                if let Some(input) = input.dyn_ref::<HtmlInputElement>() {
                    input.set_value("");
                    if let Some(html) = input.dyn_ref::<HtmlElement>() {
                        let _ = html.click();
                    }
                }
            }
        })
        .forget();
    }

    pub fn handle_backup_file_input(&mut self) {
        let Some(input) = dom::by_id("backupFileInput") else {
            return;
        };
        let Some(input) = input.dyn_ref::<HtmlInputElement>() else {
            return;
        };
        let file = input.files().and_then(|files| files.get(0));
        input.set_value("");
        if let Some(file) = file {
            self.handle_backup_file(file);
        }
    }

    fn handle_backup_file(&mut self, file: File) {
        if file.size() > MAX_BACKUP_BYTES {
            self.toast("Backup file is too large · max 512 KB", "alert");
            return;
        }
        let Ok(reader) = FileReader::new() else {
            self.toast("Could not read that backup file", "alert");
            return;
        };
        let reader_clone = reader.clone();
        let onload = Closure::wrap(Box::new(move || {
            let Ok(result) = reader_clone.result() else {
                return;
            };
            let Some(text) = result.as_string() else {
                with_app_mut(|app| app.toast("Could not read that backup file", "alert"));
                return;
            };
            with_app_mut(|app| app.import_backup_json(&text));
        }) as Box<dyn FnMut()>);
        reader.set_onload(Some(onload.as_ref().unchecked_ref()));
        onload.forget();
        let onerror = Closure::wrap(Box::new(|| {
            with_app_mut(|app| app.toast("Could not read that backup file", "alert"));
        }) as Box<dyn FnMut()>);
        reader.set_onerror(Some(onerror.as_ref().unchecked_ref()));
        onerror.forget();
        let _ = reader.read_as_text(&file);
    }

    /// Validates and applies a backup document, then opens an honest report
    /// of what was restored and what was skipped.
    pub fn import_backup_json(&mut self, raw: &str) {
        let parsed = match parse_backup(raw) {
            Ok(parsed) => parsed,
            Err(message) => {
                self.toast(&message, "alert");
                return;
            }
        };
        let report = self.apply_parsed_backup(parsed);
        let (title, icon, tone) = report.headline();
        let lines = report.lines();
        let mut options = ModalOptions::new(title);
        options.body = "JSON backups cover UI preferences, per-app overrides, theme presets, preference presets and Banner Studio layout.".into();
        options.icon = icon.into();
        options.tone = tone.into();
        options.list = lines;
        options.hide_cancel = true;
        options.confirm_label = "Done".into();
        options.action = None;
        self.open_modal(options);
    }

    pub fn apply_parsed_backup(&mut self, parsed: ParsedBackup) -> BackupReport {
        let mut report = BackupReport {
            rejected_preferences: parsed.rejected_preferences,
            rejected_overrides: parsed.rejected_overrides,
            rejected_presets: parsed.rejected_presets,
            rejected_prefs_presets: parsed.rejected_prefs_presets,
            rejected_banner: parsed.rejected_banner,
            ..Default::default()
        };

        // 1. Preferences: mirror locally, push to the host bridge, then apply
        // them through the same loader used on boot and host snapshots.
        if !parsed.preferences.is_empty() {
            let mut map = Map::new();
            for (key, value) in &parsed.preferences {
                self.prefs.insert(key.clone(), value.clone());
                host::set_pref(key, value);
                map.insert(key.clone(), Value::String(value.clone()));
            }
            if !map.is_empty() {
                self.apply_prefs(Some(&Value::Object(map)));
            }
        }
        report.preferences = parsed.preferences.len();

        // 2. Per-app overrides: replace the profile for apps this device
        // knows and push the translated config to the daemon when connected.
        let connected = self.host.connected;
        for (pkg, map) in &parsed.app_overrides {
            let Some(index) = self.apps.iter().position(|app| &app.pkg == pkg) else {
                report.rejected_overrides += map.len();
                continue;
            };
            let previous = self.apps[index].overrides.clone();
            let bypass = map.get("bypass").map(|value| value == "On").unwrap_or(false);
            {
                let app = &mut self.apps[index];
                app.overrides = map
                    .iter()
                    .map(|(key, value)| (key.clone(), value.clone()))
                    .collect();
                app.service = true;
                app.bypass = bypass;
            }
            report.override_apps += 1;
            report.override_entries += map.len();
            if connected {
                host::set_app_enabled(pkg, true);
                for (key, value) in map {
                    if let Some((config_key, config_value)) =
                        host::app_override_to_config(key, value)
                    {
                        host::set_app_config(pkg, config_key, &config_value);
                    }
                }
                // Keys the old profile overrode but the backup does not set
                // must return to the daemon default, not linger on disk.
                for key in OVERRIDE_KEYS {
                    if !map.contains_key(key) && previous.contains_key(key) {
                        if let Some((config_key, config_value)) =
                            host::app_override_to_config(key, "Default")
                        {
                            host::set_app_config(pkg, config_key, &config_value);
                        }
                    }
                }
            }
        }

        // 3. Theme presets: only replace the saved list when at least one
        // preset validated, so a rejected backup never wipes existing ones.
        if !parsed.presets.is_empty() {
            self.theme_custom = parsed.presets;
            report.presets = self.theme_custom.len();
            report.presets_saved = self.persist_theme_presets();
            self.render_theme_packs();
        }

        // 4. Preference presets: only replace the saved list when at least one
        // preset validated, so a rejected backup never wipes existing ones.
        if !parsed.prefs_presets.is_empty() {
            self.prefs_presets = parsed.prefs_presets;
            report.prefs_presets = self.prefs_presets.len();
            report.prefs_presets_saved = self.persist_prefs_presets();
            self.render_prefs_presets();
        }

        // 5. Banner Studio layout and custom labels.
        if let Some(snapshot) = parsed.banner {
            report.banner_saved = self.restore_banner_snapshot(snapshot);
            report.banner = true;
            self.banner_history.clear();
            self.banner_slider_before = None;
            self.sync_banner_history_controls();
        }

        self.render_everything();
        self.sync_switches();
        report
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_backup() -> BackupFile {
        let mut preferences = BTreeMap::new();
        preferences.insert("ui.theme".into(), "light".into());
        preferences.insert("app.boot.com.example.game".into(), "true".into());

        let mut overrides = BTreeMap::new();
        let mut game = BTreeMap::new();
        game.insert("dnd".into(), "On".into());
        game.insert("refresh".into(), "120 Hz".into());
        overrides.insert("com.example.game".into(), game);

        let mut layout = HashMap::new();
        layout.insert(
            "kernel".into(),
            BannerConf {
                x: 12.5,
                y: 80.0,
                on: false,
                opacity: 0.5,
                z: 4,
            },
        );
        let custom_texts = vec![CustomText {
            id: "label-2".into(),
            text: "GG".into(),
            x: 20.0,
            y: 30.0,
            base_x: 20.0,
            base_y: 30.0,
        }];
        let mut text_styles = HashMap::new();
        text_styles.insert(
            "kernel".into(),
            TextStyle {
                font: "serif".into(),
                size: 130.0,
            },
        );
        let banner = BannerSnapshot {
            layout,
            custom_texts,
            text_styles,
            text_seq: 2,
        };

        BackupFile {
            schema: SCHEMA.into(),
            version: VERSION,
            exported_at: "2026-12-16T10:00:00.000Z".into(),
            preferences,
            app_overrides: overrides,
            theme_presets: vec![ThemePack {
                name: "My preset".into(),
                theme: "light".into(),
                palette: "mint".into(),
                ..ThemePack::default()
            }],
            prefs_presets: vec![PrefsPreset {
                name: "Night play".into(),
                values: {
                    let mut values = prefs::PrefValues::default();
                    values.toggles.insert("walttunes".into(), true);
                    values
                },
            }],
            banner,
        }
    }

    #[test]
    fn legacy_graphics_values_do_not_block_valid_backup_entries() {
        let raw = r#"{"schema":"stellarium.backup","version":1,
            "graphics":"Quality","texture":"Ultra",
            "app_overrides":{"com.example.game":{"graphics":"Balanced","texture":"High","launchBoost":"On"}}}"#;
        let parsed = parse_backup(raw).expect("legacy graphics fields must not fail import");
        assert_eq!(parsed.app_overrides["com.example.game"]["launchBoost"], "On");
        assert!(!parsed.app_overrides["com.example.game"].contains_key("graphics"));
        assert!(!parsed.app_overrides["com.example.game"].contains_key("texture"));
        assert_eq!(parsed.rejected_overrides, 2);
    }

    #[test]
    fn backup_roundtrip_preserves_sanitized_sections() {
        let payload = sample_backup();
        let raw = serde_json::to_string_pretty(&payload).expect("serialize backup");
        assert!(raw.contains("\"schema\": \"stellarium.backup\""));
        let parsed = parse_backup(&raw).expect("backup parses");
        assert_eq!(parsed.rejected_preferences, 0);
        assert_eq!(parsed.rejected_overrides, 0);
        assert_eq!(parsed.rejected_presets, 0);
        assert_eq!(parsed.rejected_prefs_presets, 0);
        assert_eq!(parsed.rejected_banner, 0);
        assert_eq!(parsed.preferences, payload.preferences);
        assert_eq!(parsed.app_overrides, payload.app_overrides);
        assert_eq!(parsed.presets.len(), 1);
        assert_eq!(parsed.presets[0].name, "My preset");
        assert!(!parsed.presets[0].builtin);
        assert_eq!(parsed.prefs_presets.len(), 1);
        assert_eq!(parsed.prefs_presets[0].name, "Night play");
        assert_eq!(
            parsed.prefs_presets[0].values.toggles.get("walttunes"),
            Some(&true)
        );
        assert_eq!(parsed.prefs_presets[0].values.toggles.len(), 25);
        let snapshot = parsed.banner.expect("banner section present");
        assert_eq!(snapshot.layout.get("kernel").map(|c| c.x), Some(12.5));
        assert!(!snapshot.layout["kernel"].on);
        assert_eq!(snapshot.custom_texts.len(), 1);
        assert_eq!(snapshot.custom_texts[0].id, "label-2");
        assert_eq!(snapshot.text_seq, 2);
        assert_eq!(snapshot.text_styles["kernel"].font, "serif");
        assert_eq!(snapshot.text_styles["kernel"].size, 130.0);
        assert_eq!(backup_filename(&payload.exported_at), "stellarium-backup-2026-12-16.json");
        assert_eq!(backup_filename("n/a"), "stellarium-backup.json");
    }

    #[test]
    fn parse_rejects_other_schemas_and_newer_versions() {
        assert!(parse_backup("not json").unwrap_err().contains("valid JSON"));
        assert!(parse_backup("[]").unwrap_err().contains("not a Stellarium backup"));
        let other = serde_json::json!({ "schema": "other.app", "version": 1 });
        assert!(parse_backup(&other.to_string())
            .unwrap_err()
            .contains("not a Stellarium backup"));
        let no_version = serde_json::json!({ "schema": SCHEMA });
        assert!(parse_backup(&no_version.to_string())
            .unwrap_err()
            .contains("version"));
        let newer = serde_json::json!({ "schema": SCHEMA, "version": VERSION + 1 });
        let err = parse_backup(&newer.to_string()).unwrap_err();
        assert!(err.contains("newer Stellarium"));
        assert!(err.contains(&format!("v{}", VERSION + 1)));
    }

    #[test]
    fn parse_skips_invalid_entries_per_section_and_counts_them() {
        let raw = serde_json::json!({
            "schema": SCHEMA,
            "version": VERSION,
            "exported_at": "2026-12-16T10:00:00.000Z",
            "preferences": {
                "ui.theme": "light",
                "ui.bad": { "nested": true },
                "other.key": "value",
                "ui.huge": "x".repeat(300),
                "ui.control": "a\u{0007}b"
            },
            "app_overrides": {
                "com.example.game": {
                    "dnd": "On",
                    "refresh": "120 Hz",
                    "renderer": "SkiaVK",
                    "boostDuration": "25s",
                    "gpuCap": "900 MHz",
                    "unknownKey": "On",
                    "preload": "Maybe",
                    "priority": "Default"
                },
                "com.example.partial": {
                    "dnd": 5
                },
                "not a package": {
                    "dnd": "On"
                }
            },
            "theme_presets": [
                { "name": "Kept", "theme": "dark" },
                { "name": "Moonlit", "theme": "dark" },
                { "name": "kept", "theme": "dark" },
                { "name": "", "theme": "dark" },
                "not an object"
            ],
            "prefs_presets": [
                { "name": "Night", "values": { "toggles": { "walttunes": true }, "guard_temp": 90.0 } },
                { "name": "night", "values": {} },
                { "name": "", "values": {} },
                "not an object"
            ],
            "banner": {
                "layout": {
                    "kernel": { "x": 250.0, "y": -12.0, "on": false, "opacity": 0.01, "z": 99 },
                    "alive": { "x": "bad" },
                    "ghost": { "x": 50.0, "y": 50.0, "on": true, "opacity": 1.0, "z": 0 },
                    "label-9": { "x": 10.0, "y": 10.0, "on": true, "opacity": 1.0, "z": 0 }
                },
                "custom_texts": [
                    { "id": "label-2", "text": "  Game   on  ", "x": 20.0, "y": 30.0, "base_x": 20.0, "base_y": 30.0 },
                    { "id": "label-2", "text": "dup", "x": 1.0, "y": 1.0, "base_x": 1.0, "base_y": 1.0 },
                    { "id": "label-0", "text": "zero", "x": 1.0, "y": 1.0, "base_x": 1.0, "base_y": 1.0 },
                    { "id": "custom-1", "text": "bad id", "x": 1.0, "y": 1.0, "base_x": 1.0, "base_y": 1.0 },
                    { "id": "label-3", "text": "   ", "x": 1.0, "y": 1.0, "base_x": 1.0, "base_y": 1.0 },
                    { "id": "label-4", "text": 42, "x": 1.0, "y": 1.0, "base_x": 1.0, "base_y": 1.0 }
                ],
                "text_styles": {
                    "kernel": { "font": "sans", "size": 999.0 },
                    "label-2": { "font": "font:my font!", "size": 120.0 },
                    "label-9": { "font": "mono", "size": 100.0 },
                    "ghost": { "font": "mono", "size": 100.0 },
                    "alive": { "font": "sans", "size": "huge" }
                },
                "text_seq": 2
            }
        });
        let parsed = parse_backup(&raw.to_string()).expect("parses");
        assert_eq!(parsed.preferences.len(), 1);
        assert_eq!(parsed.preferences.get("ui.theme").map(String::as_str), Some("light"));
        assert_eq!(parsed.rejected_preferences, 4);

        let game = &parsed.app_overrides["com.example.game"];
        assert_eq!(game.len(), 5);
        assert_eq!(game.get("dnd").map(String::as_str), Some("On"));
        assert_eq!(game.get("gpuCap").map(String::as_str), Some("900 MHz"));
        assert!(!parsed.app_overrides.contains_key("com.example.partial"));
        // 3 invalid entries on game + 1 malformed pkg + 1 partial entry.
        assert_eq!(parsed.rejected_overrides, 5);

        assert_eq!(parsed.presets.len(), 1);
        assert_eq!(parsed.presets[0].name, "Kept");
        assert_eq!(parsed.rejected_presets, 4);

        assert_eq!(parsed.prefs_presets.len(), 1);
        assert_eq!(parsed.prefs_presets[0].name, "Night");
        assert_eq!(
            parsed.prefs_presets[0].values.toggles.get("walttunes"),
            Some(&true)
        );
        assert_eq!(parsed.prefs_presets[0].values.toggles.len(), 25);
        assert_eq!(parsed.prefs_presets[0].values.guard_temp, 55.0);
        assert_eq!(parsed.rejected_prefs_presets, 3);

        let snapshot = parsed.banner.expect("banner accepted");
        let kernel = &snapshot.layout["kernel"];
        assert_eq!(kernel.x, 100.0);
        assert_eq!(kernel.y, 0.0);
        assert_eq!(kernel.opacity, crate::banner::BANNER_MIN_OPACITY);
        assert_eq!(kernel.z, crate::banner::BANNER_MAX_Z);
        assert!(!kernel.on);
        assert!(!snapshot.layout.contains_key("ghost"));
        assert!(!snapshot.layout.contains_key("label-9"));
        assert_eq!(snapshot.custom_texts.len(), 1);
        assert_eq!(snapshot.custom_texts[0].text, "Game on");
        assert_eq!(snapshot.text_styles.len(), 2);
        assert_eq!(snapshot.text_styles["kernel"].size, 180.0);
        assert_eq!(snapshot.text_styles["label-2"].font, "default");
        assert_eq!(snapshot.text_styles["label-2"].size, 120.0);
        assert_eq!(snapshot.text_seq, 2);
        // Rejected: alive + ghost + label-9 layout, 5 custom texts, 3 styles.
        assert_eq!(parsed.rejected_banner, 11);
    }

    #[test]
    fn override_value_allowed_matches_daemon_translation() {
        for (key, value) in [
            ("dnd", "On"),
            ("dnd", "Off"),
            ("refresh", "120 Hz"),
            ("refresh", "90"),
            ("renderer", "SkiaVK"),
            ("gpuCap", "900 MHz"),
            ("boostDuration", "25s"),
            ("bypass", "On"),
        ] {
            assert!(override_value_allowed(key, value), "{key}={value}");
        }
        for (key, value) in [
            ("dnd", "Maybe"),
            ("dnd", "Default"),
            ("refresh", ""),
            ("refresh", "999 Hz"),
            ("renderer", "OpenGL ES"),
            ("renderer", "Default"),
            ("gpuCap", ""),
            ("boostDuration", "25"),
            ("boostDuration", "2s"),
            ("unknown", "On"),
        ] {
            assert!(!override_value_allowed(key, value), "{key}={value}");
        }
        let mut apps = vec![AppProfile {
            id: "a".into(),
            name: "Game".into(),
            pkg: "com.example.game".into(),
            version: "1".into(),
            cat: "Game".into(),
            category: "game".into(),
            icon: String::new(),
            icon_data: String::new(),
            initials: "G".into(),
            fps: 60.0,
            res: 100.0,
            graphics: "Balanced".into(),
            texture: "High".into(),
            bypass: false,
            boot: false,
            service: true,
            ue4: false,
            overrides: HashMap::new(),
        }];
        apps[0].overrides.insert("dnd".into(), "On".into());
        apps[0].overrides.insert("priority".into(), "Default".into());
        apps[0].overrides.insert("bogus".into(), "On".into());
        let collected = collect_overrides(&apps);
        assert_eq!(collected.len(), 1);
        assert_eq!(collected["com.example.game"].len(), 1);
        assert_eq!(
            collected["com.example.game"].get("dnd").map(String::as_str),
            Some("On")
        );
    }

    #[test]
    fn report_lines_state_skips_and_saved_status_honestly() {
        let report = BackupReport {
            preferences: 3,
            rejected_preferences: 1,
            override_entries: 2,
            override_apps: 1,
            rejected_overrides: 2,
            presets: 1,
            presets_saved: false,
            rejected_presets: 0,
            prefs_presets: 2,
            prefs_presets_saved: true,
            rejected_prefs_presets: 1,
            banner: true,
            banner_saved: true,
            rejected_banner: 1,
        };
        let lines = report.lines();
        assert_eq!(report.headline().0, "Backup restored with skipped entries");
        assert!(lines[0].contains("3 restored") && lines[0].contains("1 skipped"));
        assert!(lines[1].contains("2 restored on 1 app") && lines[1].contains("2 skipped"));
        assert!(lines[2].contains("this session only"));
        assert!(lines[3].contains("Preference presets") && lines[3].contains("2 restored") && lines[3].contains("1 skipped"));
        assert!(lines[4].contains("restored") && lines[4].contains("1 skipped"));
        assert!(lines[5].contains("not included"));

        let skipped_only = BackupReport {
            rejected_overrides: 2,
            rejected_presets: 1,
            rejected_prefs_presets: 1,
            ..Default::default()
        };
        assert_eq!(skipped_only.headline().0, "Backup skipped");
        let lines = skipped_only.lines();
        assert!(lines[1].contains("skipped"));
        assert!(lines[2].contains("kept current"));
        assert!(lines[3].contains("kept current"));

        let empty = BackupReport::default();
        assert_eq!(empty.headline().0, "Nothing to restore");
        assert_eq!(empty.applied_total(), 0);
        assert_eq!(empty.rejected_total(), 0);
    }

    #[test]
    fn malformed_banner_section_is_rejected_as_a_whole() {
        let parsed = parse_backup(
            &serde_json::json!({
                "schema": SCHEMA,
                "version": VERSION,
                "banner": ["not", "an", "object"]
            })
            .to_string(),
        )
        .expect("envelope parses");
        assert!(parsed.banner.is_none());
        assert_eq!(parsed.rejected_banner, 1);

        let parsed = parse_backup(
            &serde_json::json!({
                "schema": SCHEMA,
                "version": VERSION,
                "banner": { "layout": [], "custom_texts": {}, "text_styles": "nope" }
            })
            .to_string(),
        )
        .expect("envelope parses");
        let snapshot = parsed.banner.expect("default layout overlays");
        assert_eq!(parsed.rejected_banner, 3);
        assert_eq!(
            snapshot.layout.len(),
            crate::data::default_banner_layout().len()
        );
        assert!(snapshot.custom_texts.is_empty());
        assert!(snapshot.text_styles.is_empty());
    }
}
