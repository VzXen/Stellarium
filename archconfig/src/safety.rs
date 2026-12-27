// Copyright (C) 2026-2027 Zexshia
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
// http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

//! Config safety helpers: audit trail, last-known-good snapshot, startup
//! failure counter and recovery metadata.
//!
//! Every helper works on paths derived from a config file so unit tests can
//! exercise the whole flow in a temporary directory without touching
//! `/data/adb/.config/AZenith`.

use super::{write_atomic_in_dir, AZenithConfig};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const AUDIT_LOG_NAME: &str = ".config.audit.jsonl";
pub const AUDIT_OLD_NAME: &str = ".config.audit.old.jsonl";
pub const LAST_GOOD_NAME: &str = "config.last_good.json";
pub const ATTEMPTS_NAME: &str = ".startup_attempts";
pub const RECOVERY_NAME: &str = ".recovery.json";
pub const AUDIT_MAX_BYTES: u64 = 128 * 1024;
pub const MAX_STARTUP_FAILURES: u32 = 3;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct AuditChange {
    pub key: String,
    pub before: Value,
    pub after: Value,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct AuditEntry {
    pub ts: u64,
    pub source: String,
    pub changes: Vec<AuditChange>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct RecoveryInfo {
    pub at: u64,
    pub reason: String,
    pub failed_starts: u32,
    pub restored_from: String,
    /// Quarantined copy of the config that was replaced, when one existed.
    #[serde(default)]
    pub backup: String,
}

pub fn epoch_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn last_good_path(config_path: &Path) -> PathBuf {
    config_path.with_file_name(LAST_GOOD_NAME)
}

pub fn audit_path(config_path: &Path) -> PathBuf {
    config_path.with_file_name(AUDIT_LOG_NAME)
}

pub fn audit_old_path(config_path: &Path) -> PathBuf {
    config_path.with_file_name(AUDIT_OLD_NAME)
}

pub fn attempts_path(config_path: &Path) -> PathBuf {
    config_path.with_file_name(ATTEMPTS_NAME)
}

pub fn recovery_path(config_path: &Path) -> PathBuf {
    config_path.with_file_name(RECOVERY_NAME)
}

/// Safe defaults used when there is no usable last-known-good config: every
/// tweak disabled so the daemon never applies stale tuning on top of recovery.
pub fn safe_defaults() -> AZenithConfig {
    let mut cfg = AZenithConfig::default();
    cfg.disable_tweak = true;
    cfg
}

pub(crate) fn value_diff(before: &AZenithConfig, after: &AZenithConfig) -> Vec<AuditChange> {
    let (Ok(Value::Object(old)), Ok(Value::Object(new))) = (
        serde_json::to_value(before),
        serde_json::to_value(after),
    ) else {
        return Vec::new();
    };
    let mut changes = Vec::new();
    for (key, new_value) in &new {
        let old_value = old.get(key).cloned().unwrap_or(Value::Null);
        if &old_value != new_value {
            changes.push(AuditChange {
                key: key.clone(),
                before: old_value,
                after: new_value.clone(),
            });
        }
    }
    changes
}

/// Append one audit entry for a committed config change. Never fails the
/// caller: a broken audit log must not block saving settings.
pub fn audit_config_change(
    config_path: &Path,
    source: &str,
    before: &AZenithConfig,
    after: &AZenithConfig,
) -> Option<AuditEntry> {
    let changes = value_diff(before, after);
    if changes.is_empty() {
        return None;
    }
    let entry = AuditEntry {
        ts: epoch_secs(),
        source: source.to_string(),
        changes,
    };
    let path = audit_path(config_path);
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if fs::metadata(&path).map(|m| m.len() >= AUDIT_MAX_BYTES).unwrap_or(false) {
        let _ = fs::rename(&path, audit_old_path(config_path));
    }
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(&path) {
        if let Ok(line) = serde_json::to_string(&entry) {
            let _ = writeln!(file, "{line}");
        }
    }
    Some(entry)
}

/// Read every parseable audit line, oldest first. Garbage lines are skipped.
pub fn load_audit_entries(config_path: &Path) -> Vec<AuditEntry> {
    let Ok(raw) = fs::read_to_string(audit_path(config_path)) else {
        return Vec::new();
    };
    raw.lines()
        .filter_map(|line| serde_json::from_str::<AuditEntry>(line.trim()).ok())
        .collect()
}

/// Rewrite the audit file atomically (used after undo removes the last entry).
pub fn write_audit_entries(config_path: &Path, entries: &[AuditEntry]) -> io::Result<()> {
    let mut body = String::new();
    for entry in entries {
        let line = serde_json::to_string(entry)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        body.push_str(&line);
        body.push('\n');
    }
    write_atomic_in_dir(&audit_path(config_path), body.as_bytes(), 0o600)
}

pub fn write_last_good(config_path: &Path, cfg: &AZenithConfig) -> io::Result<()> {
    let mut json = serde_json::to_string_pretty(cfg)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    json.push('\n');
    write_atomic_in_dir(&last_good_path(config_path), json.as_bytes(), 0o644)
}

pub fn load_last_good(config_path: &Path) -> Option<AZenithConfig> {
    let raw = fs::read_to_string(last_good_path(config_path)).ok()?;
    serde_json::from_str(&raw).ok()
}

pub fn read_attempts(config_path: &Path) -> u32 {
    fs::read_to_string(attempts_path(config_path))
        .ok()
        .and_then(|s| s.trim().parse::<u32>().ok())
        .unwrap_or(0)
}

pub fn write_attempts(config_path: &Path, count: u32) -> io::Result<()> {
    fs::write(attempts_path(config_path), format!("{count}\n"))
}

pub fn clear_attempts(config_path: &Path) {
    let _ = fs::remove_file(attempts_path(config_path));
}

pub fn load_recovery(config_path: &Path) -> Option<RecoveryInfo> {
    let raw = fs::read_to_string(recovery_path(config_path)).ok()?;
    serde_json::from_str(&raw).ok()
}

pub fn write_recovery(config_path: &Path, info: &RecoveryInfo) -> io::Result<()> {
    let mut json = serde_json::to_string_pretty(info)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    json.push('\n');
    write_atomic_in_dir(&recovery_path(config_path), json.as_bytes(), 0o600)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_config(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "azenith_safety_test_{}_{}",
            std::process::id(),
            tag
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir.join("config.json")
    }

    #[test]
    fn audit_diff_records_only_changed_keys() {
        let path = temp_config("audit");
        let before = AZenithConfig::default();
        let mut after = AZenithConfig::default();
        after.auto_mode = false;
        after.auto_cutoff_threshold = 85;

        let entry = audit_config_change(&path, "app", &before, &after).unwrap();
        assert_eq!(entry.changes.len(), 2);
        assert!(entry.changes.iter().any(|c| c.key == "auto_mode"
            && c.before == Value::Bool(true)
            && c.after == Value::Bool(false)));
        assert!(entry.changes.iter().any(|c| c.key == "auto_cutoff_threshold"
            && c.before == Value::from(80)
            && c.after == Value::from(85)));

        let loaded = load_audit_entries(&path);
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0], entry);
        assert!(audit_config_change(&path, "app", &before, &before).is_none());
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn audit_file_rotates_when_full() {
        let path = temp_config("rotate");
        let before = AZenithConfig::default();
        let mut after = AZenithConfig::default();
        after.auto_mode = false;
        // Pre-fill above the cap so the next append rotates.
        fs::write(audit_path(&path), vec![b'x'; AUDIT_MAX_BYTES as usize + 1]).unwrap();
        audit_config_change(&path, "app", &before, &after).unwrap();
        assert!(audit_old_path(&path).exists());
        assert_eq!(load_audit_entries(&path).len(), 1);
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn attempts_and_recovery_round_trip() {
        let path = temp_config("recovery");
        assert_eq!(read_attempts(&path), 0);
        write_attempts(&path, 2).unwrap();
        assert_eq!(read_attempts(&path), 2);
        clear_attempts(&path);
        assert_eq!(read_attempts(&path), 0);

        let info = RecoveryInfo {
            at: 123,
            reason: "startup_failures".into(),
            failed_starts: 3,
            restored_from: "last_good".into(),
            backup: String::new(),
        };
        write_recovery(&path, &info).unwrap();
        assert_eq!(load_recovery(&path), Some(info));
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }
}
