// Copyright (C) 2026-2027 Zexshia
// Licensed under the Apache License, Version 2.0.
//! Scheduled config + automation backups with rotation and selective restore.
//! Restore previews go through the same archconfig validation/audit path as
//! normal config edits, and `--dry-run` never writes anything.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

const DIR: &str = "/data/adb/.config/AZenith/backups";
const AUTOMATION: &str = "/data/adb/.config/AZenith/automation.json";
const LAST_MARKER: &str = "/data/adb/.config/AZenith/.backup_last";
const INTERVAL_S: i64 = 24 * 3600;
static LAST_TICK: Mutex<Option<Instant>> = Mutex::new(None);

const CHARGING_KEYS: &[&str] = &[
    "bypass_chg",
    "bypass_path",
    "bypass_chg_threshold",
    "bypass_chg_threshold_enabled",
    "auto_cutoff_charging",
    "auto_cutoff_threshold",
    "charge_hold_enabled",
    "charge_hold_level",
    "charge_hold_until",
    "battery_alerts",
    "battery_alert_temp",
];
const DISPLAY_KEYS: &[&str] = &[
    "renderer",
    "scheme_config",
    "sfl",
    "mali_sched",
    "gpu_cap",
    "cpu_big_cap",
    "cpu_little_cap",
    "external_thermal",
    "sustained_gaming",
    "dynamic_gpu_cap",
    "ue4_affinity",
    "touch_rate",
    "sf_image",
];
const THERMAL_KEYS: &[&str] = &[
    "thermal_guard",
    "thermal_guard_temp",
    "thermal_guard_battery",
    "thermalcore",
    "disable_thermal",
];

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn ensure_dir() -> Result<(), String> {
    fs::create_dir_all(DIR).map_err(|e| format!("create backup dir failed: {e}"))?;
    let _ = fs::set_permissions(DIR, fs::Permissions::from_mode(0o700));
    Ok(())
}

fn write_atomic(path: &Path, body: &str) -> Result<(), String> {
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, body).map_err(|e| format!("write failed: {e}"))?;
    let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600));
    fs::rename(&tmp, path).map_err(|e| format!("rename failed: {e}"))?;
    Ok(())
}

fn list_files() -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = fs::read_dir(DIR)
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.starts_with("backup-") && n.ends_with(".json"))
                .unwrap_or(false)
        })
        .collect();
    files.sort_by(|a, b| b.file_name().cmp(&a.file_name()));
    files
}

fn prune(keep: usize) {
    for path in list_files().into_iter().skip(keep) {
        let _ = fs::remove_file(path);
    }
}

/// Creates a backup bundle now. Returns the file name.
pub fn create_backup(manual: bool) -> Result<String, String> {
    ensure_dir()?;
    let cfg_raw = fs::read_to_string(archconfig::CONFIG_PATH)
        .map_err(|e| format!("config.json unreadable: {e}"))?;
    let config: Value = serde_json::from_str(&cfg_raw)
        .map_err(|e| format!("config.json is not valid JSON: {e}"))?;
    let automation: Value = fs::read_to_string(AUTOMATION)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or(Value::Null);
    let ts = now();
    let file = format!("backup-{ts}.json");
    let doc = json!({
        "schema": "stellarium-backup",
        "version": 1,
        "ts": ts,
        "manual": manual,
        "config": config,
        "automation": automation
    });
    write_atomic(&Path::new(DIR).join(&file), &doc.to_string())?;
    let _ = fs::write(LAST_MARKER, ts.to_string());
    let keep = archconfig::load().auto_backup_keep.clamp(2, 20) as usize;
    prune(keep);
    crate::log_info!("backup", "backup created file={} manual={} keep={}", file, manual, keep);
    Ok(file)
}

/// Called on the daemon loop tick; creates one backup per day when enabled.
pub fn tick() {
    let due = {
        let Ok(mut guard) = LAST_TICK.lock() else { return };
        let due = guard
            .map(|at| at.elapsed() >= Duration::from_secs(300))
            .unwrap_or(true);
        if due {
            *guard = Some(Instant::now());
        }
        due
    };
    if !due {
        return;
    }
    let cfg = archconfig::load();
    if !cfg.auto_backup_enabled {
        return;
    }
    let last = fs::read_to_string(LAST_MARKER)
        .ok()
        .and_then(|v| v.trim().parse::<i64>().ok())
        .or_else(|| {
            list_files()
                .first()
                .and_then(|p| p.file_name()?.to_str().map(String::from))
                .and_then(|n| n.trim_start_matches("backup-").trim_end_matches(".json").parse::<i64>().ok())
        })
        .unwrap_or(0);
    if now() - last >= INTERVAL_S {
        if let Err(err) = create_backup(false) {
            crate::log_warn!("backup", "scheduled backup failed reason={}", err);
        }
    }
}

pub fn list_backups() -> Value {
    let items: Vec<Value> = list_files()
        .into_iter()
        .filter_map(|path| {
            let name = path.file_name()?.to_str()?.to_string();
            let meta = fs::metadata(&path).ok()?;
            let doc: Value = fs::read_to_string(&path).ok().and_then(|r| serde_json::from_str(&r).ok())?;
            let config_keys = doc.get("config").and_then(|c| c.as_object()).map(|o| o.len()).unwrap_or(0);
            let has_automation = doc.get("automation").map(|a| !a.is_null()).unwrap_or(false);
            Some(json!({
                "file": name,
                "ts": doc.get("ts").and_then(|v| v.as_i64()).unwrap_or(0),
                "size": meta.len(),
                "manual": doc.get("manual").and_then(|v| v.as_bool()).unwrap_or(false),
                "config_keys": config_keys,
                "has_automation": has_automation
            }))
        })
        .collect();
    json!(items)
}

fn valid_file_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() < 80
        && !name.contains("..")
        && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

fn value_to_config_string(value: &Value) -> Option<String> {
    match value {
        Value::String(s) => Some(s.clone()),
        Value::Bool(b) => Some(if *b { "true".into() } else { "false".into() }),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn section_claims(section: &str, key: &str, is_bool: bool, current_obj: &serde_json::Map<String, Value>) -> bool {
    match section {
        "charging" => CHARGING_KEYS.contains(&key),
        "display" => DISPLAY_KEYS.contains(&key),
        "thermal" => THERMAL_KEYS.contains(&key),
        "tweaks" => {
            if !is_bool {
                return false;
            }
            !CHARGING_KEYS.contains(&key)
                && !DISPLAY_KEYS.contains(&key)
                && !THERMAL_KEYS.contains(&key)
                && current_obj.get(key).map(|v| v.is_boolean()).unwrap_or(false)
        }
        _ => false,
    }
}

/// Previews or applies a selective restore. Returns the JSON result printed by
/// the CLI. `sections` is a comma-separated list of charging, display, thermal,
/// tweaks and automation. Never writes when `dry_run` is true.
pub fn restore_backup(file: &str, sections: &str, dry_run: bool) -> Result<Value, String> {
    if !valid_file_name(file) {
        return Err("Invalid backup file name".into());
    }
    let path = Path::new(DIR).join(file);
    let doc: Value = serde_json::from_str(
        &fs::read_to_string(&path).map_err(|_| format!("Backup not found: {file}"))?,
    )
    .map_err(|_| "Backup file is not valid JSON".to_string())?;
    if doc.get("schema").and_then(|v| v.as_str()) != Some("stellarium-backup") {
        return Err("Not a Stellarium backup file".into());
    }
    let wanted: Vec<&str> = sections
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    if wanted.is_empty() {
        return Err("Pick at least one section to restore".into());
    }
    let valid = ["charging", "display", "thermal", "tweaks", "automation"];
    for section in &wanted {
        if !valid.contains(section) {
            return Err(format!("Unknown restore section: {section}"));
        }
    }
    let current = archconfig::load();
    let current_value = serde_json::to_value(&current).map_err(|e| e.to_string())?;
    let current_obj = current_value.as_object().cloned().unwrap_or_default();
    let saved_obj = doc
        .get("config")
        .and_then(|v| v.as_object())
        .cloned()
        .unwrap_or_default();
    let mut working = current.clone();
    let mut changes: Vec<Value> = Vec::new();
    let mut skipped: Vec<String> = Vec::new();
    let mut assignments: Vec<(String, String)> = Vec::new();
    for (key, saved) in &saved_obj {
        let is_bool = saved.is_boolean();
        if !wanted
            .iter()
            .any(|section| section_claims(section, key, is_bool, &current_obj))
        {
            continue;
        }
        if current_obj.get(key) == Some(saved) {
            continue;
        }
        let Some(value_str) = value_to_config_string(saved) else {
            skipped.push(key.clone());
            continue;
        };
        match working.set_key(key, &value_str) {
            Ok(()) => {
                assignments.push((key.clone(), value_str));
                changes.push(json!({
                    "key": key,
                    "before": current_obj.get(key).cloned().unwrap_or(Value::Null),
                    "after": saved
                }));
            }
            Err(_) => skipped.push(key.clone()),
        }
    }
    let automation_requested = wanted.contains(&"automation");
    let saved_automation = doc.get("automation").cloned().unwrap_or(Value::Null);
    let automation_available = automation_requested && !saved_automation.is_null();
    let result = json!({
        "ok": true,
        "dry_run": dry_run,
        "file": file,
        "sections": wanted,
        "changes": changes,
        "skipped": skipped,
        "automation_requested": automation_requested,
        "automation_available": automation_available,
        "automation_restored": automation_available && !dry_run
    });
    if dry_run {
        return Ok(result);
    }
    if !assignments.is_empty() {
        let mut invalid: Vec<String> = Vec::new();
        archconfig::update(|cfg| {
            for (key, value) in &assignments {
                if cfg.set_key(key, value).is_err() {
                    invalid.push(key.clone());
                }
            }
        })
        .map_err(|e| format!("Could not write config.json: {e}"))?;
        crate::log_info!(
            "backup",
            "selective restore applied file={} sections={} changes={} invalid={}",
            file,
            sections,
            assignments.len(),
            invalid.len()
        );
    }
    if automation_available {
        if let Err(err) = write_atomic(Path::new(AUTOMATION), &saved_automation.to_string()) {
            crate::log_warn!("backup", "automation restore failed reason={}", err);
            return Err(format!("Config restored but automation.json failed: {err}"));
        }
        crate::log_info!("backup", "automation.json restored from backup file={}", file);
    }
    Ok(result)
}

pub fn print_result(result: &Value) {
    println!("{}", result);
}
