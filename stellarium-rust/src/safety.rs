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

//! Config safety sheet: audit trail, last-known-good status, startup
//! attempts, watchdog health, Stellarium Doctor checks, undo and panic
//! restore-stock. Every value comes from the Android bridge; nothing is
//! fabricated when root or the daemon is missing.

use gloo_timers::callback::Timeout;
use serde_json::Value;

use crate::dom;
use crate::host;
use crate::modals::ModalOptions;
use crate::state::{App, ModalAction, SafetyAuditEntry, SafetyChange, SafetyRecovery, SafetyState};

fn config_status_copy(exists: bool, valid: bool) -> (&'static str, &'static str) {
    if valid {
        ("Valid", "config.json parsed")
    } else if exists {
        ("Unreadable", "config.json could not be parsed")
    } else {
        ("Missing", "Defaults apply until saved")
    }
}

fn vbool(value: &Value, key: &str) -> bool {
    value.get(key).and_then(Value::as_bool).unwrap_or(false)
}

fn vstr(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

fn vu64(value: &Value, key: &str) -> u64 {
    value.get(key).and_then(Value::as_u64).unwrap_or(0)
}

fn vvalue(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => "—".into(),
        Value::Bool(flag) => flag.to_string(),
        other => other.to_string(),
    }
}

fn parse_audit(value: &Value) -> Vec<SafetyAuditEntry> {
    let mut out = Vec::new();
    let Some(list) = value.as_array() else {
        return out;
    };
    for entry in list {
        let mut changes = Vec::new();
        if let Some(items) = entry.get("changes").and_then(Value::as_array) {
            for change in items {
                changes.push(SafetyChange {
                    key: vstr(change, "key"),
                    before: change.get("before").map(vvalue).unwrap_or_default(),
                    after: change.get("after").map(vvalue).unwrap_or_default(),
                });
            }
        }
        out.push(SafetyAuditEntry {
            ts: vu64(entry, "ts"),
            source: vstr(entry, "source"),
            changes,
        });
    }
    out
}

fn parse_recovery(value: &Value) -> Option<SafetyRecovery> {
    if value.is_null() {
        return None;
    }
    if value.as_object().is_none() {
        return None;
    }
    Some(SafetyRecovery {
        at: vu64(value, "at"),
        reason: vstr(value, "reason"),
        failed_starts: vu64(value, "failed_starts") as u32,
        restored_from: vstr(value, "restored_from"),
        backup: vstr(value, "backup"),
    })
}

fn parse_bridge_state(root: &Value) -> SafetyState {
    let mut state = SafetyState::default();
    state.available = vbool(root, "available");
    if !state.available {
        state.error = vstr(root, "error");
        if state.error.is_empty() {
            state.error = "Config safety state unavailable".into();
        }
        return state;
    }
    let inner = root.get("state").cloned().unwrap_or(Value::Null);
    state.now = vu64(&inner, "now");
    state.config_exists = vbool(&inner, "config_exists");
    state.config_valid = vbool(&inner, "config_valid");
    state.config_warnings = inner
        .get("config_warnings")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    state.last_good = vbool(&inner, "last_good");
    state.last_good_ts = vu64(&inner, "last_good_ts");
    state.attempts = vu64(&inner, "attempts") as u32;
    state.max_attempts = vu64(&inner, "max_attempts") as u32;
    state.audit = inner
        .get("audit")
        .map(parse_audit)
        .unwrap_or_default();
    state.recovery = inner.get("recovery").and_then(parse_recovery);
    if let Some(watchdog) = inner.get("watchdog") {
        state.watchdog_pid = watchdog
            .get("pid")
            .and_then(Value::as_i64)
            .unwrap_or(0) as i32;
        state.watchdog_alive = vbool(watchdog, "alive");
    }
    if let Some(daemon) = root.get("daemon") {
        state.daemon_pid = vstr(daemon, "pid");
        state.daemon_state = vstr(daemon, "state");
        state.daemon_service = vstr(daemon, "service");
        state.daemon_running = vbool(daemon, "running");
        state.daemon_pid_matches = vbool(daemon, "pid_matches_service");
    }
    if let Some(module) = root.get("module") {
        state.module_present = vbool(module, "prop_present");
        state.module_version = vstr(module, "version");
        state.service_bin = vbool(module, "service_bin");
        state.profile_bin = vbool(module, "profile_bin");
        state.config_file = vbool(module, "config_file");
        state.config_dir_writable = vbool(module, "config_dir_writable");
        state.module_prop_readable = vbool(module, "module_prop_readable");
        state.config_mode = vstr(module, "config_mode");
        state.service_mode = vstr(module, "service_mode");
    }
    state
}

fn relative_time(ts: u64, now: u64) -> String {
    if ts == 0 || now == 0 {
        return "unknown".into();
    }
    let diff = now.saturating_sub(ts);
    match diff {
        0..=4 => "just now".into(),
        5..=59 => format!("{diff}s ago"),
        60..=3599 => format!("{}m ago", diff / 60),
        3600..=86399 => format!("{}h ago", diff / 3600),
        _ => format!("{}d ago", diff / 86400),
    }
}

fn recovery_reason(reason: &str) -> &str {
    match reason {
        "startup_failures" => "Daemon failed to start repeatedly",
        "corrupt_config" => "Config file was unreadable",
        "restore_stock" => "Stock settings restored",
        "" => "Recovery recorded",
        other => other,
    }
}

fn restored_source(source: &str) -> &str {
    match source {
        "last_good" => "last-known-good config",
        "defaults" | "safe_defaults" => "safe defaults",
        "" => "unknown source",
        other => other,
    }
}

fn source_label(source: &str) -> &str {
    match source {
        "app" | "manual" => "Manual",
        "automation" => "Automation",
        "auto_mode" => "Auto mode",
        "profile" => "Profile",
        "startup" => "Startup",
        "restore_stock" => "Restore stock",
        "cli" => "Command line",
        "" => "Unknown source",
        other => other,
    }
}

fn version_bases_match(app: &str, module: &str) -> bool {
    let app_base = app.split_whitespace().next().unwrap_or(app);
    let module_base = module.split_whitespace().next().unwrap_or(module);
    !app_base.is_empty() && app_base == module_base
}

fn config_mode_issue(mode: &str) -> Option<String> {
    let trimmed = mode.trim();
    if trimmed.is_empty() {
        return None;
    }
    match u32::from_str_radix(trimmed, 8) {
        Ok(bits) if bits & 0o022 != 0 => {
            Some(format!("config.json mode {trimmed} is group/world writable"))
        }
        Ok(_) => None,
        Err(_) => Some(format!("config.json mode {trimmed} is unreadable")),
    }
}

fn value_preview(value: &str) -> String {
    let max = 72usize;
    if value.chars().count() <= max {
        return value.to_string();
    }
    let mut out: String = value.chars().take(max).collect();
    out.push('…');
    out
}

fn set_button_disabled(id: &str, disabled: bool) {
    let Some(el) = dom::by_id(id) else {
        return;
    };
    if disabled {
        let _ = el.set_attribute("disabled", "");
    } else {
        let _ = el.remove_attribute("disabled");
    }
}

impl App {
    pub fn open_safety_sheet(&mut self) {
        self.safety.loading = true;
        self.safety.error.clear();
        self.safety.doctor_ran = false;
        self.render_safety_sheet();
        if !self.layer_open("safetySheetLayer") {
            self.open_layer("safetySheetLayer");
        }
        Timeout::new(20, || {
            if let Some(target) = dom::qs("#safetySheetLayer .sheet-head button")
                .or_else(|| dom::qs("#safetySheetLayer button"))
            {
                dom::focus_el(&target);
            }
        })
        .forget();
        self.refresh_safety_state();
    }

    pub fn close_safety_sheet(&mut self) {
        self.close_layer("safetySheetLayer");
    }

    /// Reads config safety, audit trail, daemon health and module presence in
    /// one bridge probe. Missing bridge/root states are reported honestly.
    pub fn refresh_safety_state(&mut self) {
        let prev = self.safety.clone();
        self.safety.loading = true;
        self.render_safety_sheet();
        if !host::present() {
            let mut state = SafetyState::default();
            state.carry_aux_from(&prev);
            state.error = "Config safety is available in the Android app".into();
            state.loading = false;
            self.safety = state;
            self.render_safety_sheet();
            return;
        }
        match host::safety_state() {
            Some(value) => {
                let mut state = parse_bridge_state(&value);
                state.carry_aux_from(&prev);
                state.loading = false;
                self.safety = state;
            }
            None => {
                let root = self.host.root;
                let mut state = SafetyState::default();
                state.carry_aux_from(&prev);
                state.error = if root {
                    "Could not read config safety state".into()
                } else {
                    "Root access is required to read config safety state".into()
                };
                state.loading = false;
                self.safety = state;
            }
        }
        self.render_safety_sheet();
    }

    /// Runs the Stellarium Doctor checks on a fresh bridge snapshot.
    pub fn run_safety_doctor(&mut self) {
        self.safety.doctor_ran = true;
        self.refresh_safety_state();
        if self.safety.available && !self.safety.loading {
            self.toast("Stellarium Doctor check complete", "shield");
        }
    }

    /// Undoes the newest audited config change through `--undo-last`.
    pub fn undo_last_config(&mut self) {
        if self.safety.undo_busy || self.safety.restore_busy {
            return;
        }
        if !host::present() {
            self.toast("Undo is available in the Android app", "alert");
            return;
        }
        self.safety.undo_busy = true;
        self.render_safety_sheet();
        let result = host::undo_last_config();
        self.safety.undo_busy = false;
        match result {
            Some(value) if vbool(&value, "ok") => {
                if vbool(&value, "undone") {
                    self.toast("Last config change undone", "undo");
                } else {
                    self.toast("Nothing to undo", "info");
                }
                self.refresh_safety_state();
            }
            Some(value) => {
                let error = vstr(&value, "error");
                self.toast(
                    &format!(
                        "Undo failed{}",
                        if error.is_empty() {
                            String::new()
                        } else {
                            format!(" · {error}")
                        }
                    ),
                    "alert",
                );
                self.refresh_safety_state();
            }
            None => {
                self.toast("Undo failed · root access is required", "alert");
                self.refresh_safety_state();
            }
        }
    }

    pub fn confirm_restore_stock(&mut self) {
        let mut options = ModalOptions::new("Restore stock settings?");
        options.body =
            "Panic restore stops the tweak engine, returns every charging bypass node to normal charging, and saves safe defaults with all tweaks disabled.".into();
        options.icon = "i-shield".into();
        options.tone = "danger".into();
        options.confirm_label = "Restore stock".into();
        options.list = vec![
            "Every AZenith tweak disabled and saved as safe defaults".into(),
            "Watchdog and daemon stopped; charging bypass nodes released".into(),
            "Last-known-good replaced so rollback cannot re-enable old tweaks".into(),
            "The module and app stay installed; you can restart the service later".into(),
        ];
        options.action = Some(ModalAction::RestoreStock);
        self.open_modal(options);
    }

    /// Executes the confirmed panic restore through `--restore-stock`.
    pub fn restore_stock_now(&mut self) {
        if self.safety.restore_busy || self.safety.undo_busy {
            return;
        }
        if !host::present() {
            self.toast("Restore stock is available in the Android app", "alert");
            return;
        }
        self.safety.restore_busy = true;
        self.render_safety_sheet();
        let result = host::restore_stock();
        self.safety.restore_busy = false;
        match result {
            Some(value) if vbool(&value, "ok") => {
                self.toast(
                    "Stock settings restored · tweaks disabled, daemon stopped",
                    "shield",
                );
                self.refresh_safety_state();
            }
            Some(value) => {
                let error = vstr(&value, "error");
                self.toast(
                    &format!(
                        "Restore stock failed{}",
                        if error.is_empty() {
                            String::new()
                        } else {
                            format!(" · {error}")
                        }
                    ),
                    "alert",
                );
                self.refresh_safety_state();
            }
            None => {
                self.toast("Restore stock failed · root access is required", "alert");
                self.refresh_safety_state();
            }
        }
    }

    pub fn render_safety_sheet(&self) {
        let state = &self.safety;
        let has_state = state.available;
        let status = if state.loading {
            "Checking config safety…".to_string()
        } else if !has_state {
            if state.error.is_empty() {
                "Config safety state unavailable".into()
            } else {
                state.error.clone()
            }
        } else if !state.config_valid {
            "Config unreadable · recovery will repair it".into()
        } else if state.recovery.is_some() {
            "Protected · config valid after recovery".into()
        } else {
            "Protected · config valid".into()
        };
        dom::set_text("#safetySheetStatus", &status);

        let stats_html = if has_state {
            let config_class = if state.config_valid {
                "is-ok"
            } else if state.config_exists {
                "is-bad"
            } else {
                "is-warn"
            };
            let (config_value, config_sub) =
                config_status_copy(state.config_exists, state.config_valid);
            let last_good_value = if state.last_good {
                relative_time(state.last_good_ts, state.now)
            } else {
                "Not saved".into()
            };
            let max_attempts = if state.max_attempts == 0 {
                3
            } else {
                state.max_attempts
            };
            let attempts_value = format!("{} / {}", state.attempts, max_attempts);
            let attempts_class = if state.attempts == 0 {
                "is-ok"
            } else {
                "is-warn"
            };
            let watchdog_value = if state.watchdog_alive {
                "Running"
            } else {
                "Stopped"
            };
            let watchdog_sub = if state.watchdog_alive && state.watchdog_pid > 0 {
                format!("Supervisor PID {}", state.watchdog_pid)
            } else if state.watchdog_alive {
                "service.sh supervisor".into()
            } else {
                "No supervisor detected".into()
            };
            format!(
                r##"<div class="safety-stat {config_class}">
  <span class="safety-stat-label">Config</span>
  <strong>{config_value}</strong>
  <small>{config_sub}</small>
</div>
<div class="safety-stat {lg_class}">
  <span class="safety-stat-label">Last-known-good</span>
  <strong>{last_good_value}</strong>
  <small>{lg_sub}</small>
</div>
<div class="safety-stat {attempts_class}">
  <span class="safety-stat-label">Startup attempts</span>
  <strong>{attempts_value}</strong>
  <small>Rollback after {max_attempts} attempts without 60 s healthy</small>
</div>
<div class="safety-stat {wd_class}">
  <span class="safety-stat-label">Watchdog</span>
  <strong>{watchdog_value}</strong>
  <small>{watchdog_sub}</small>
</div>"##,
                lg_class = if state.last_good { "is-ok" } else { "is-warn" },
                lg_sub = if state.last_good {
                    "Healthy snapshot saved"
                } else {
                    "Written after 60 s healthy"
                },
                wd_class = if state.watchdog_alive { "is-ok" } else { "is-warn" },
            )
        } else {
            String::new()
        };
        dom::set_html("#safetyStats", &stats_html);
        dom::set_hidden("#safetyStats", !has_state);

        let recovery_html = match (&state.recovery, has_state) {
            (Some(rec), true) => format!(
                r##"<svg class="i"><use href="#i-alert"/></svg>
<div>
  <strong>{reason}</strong>
  <small>{at} · restored {source}{backup}</small>
</div>"##,
                reason = dom::html_escape(recovery_reason(&rec.reason)),
                at = dom::html_escape(&relative_time(rec.at, state.now)),
                source = dom::html_escape(restored_source(&rec.restored_from)),
                backup = if rec.backup.is_empty() {
                    String::new()
                } else {
                    " · earlier config quarantined".to_string()
                },
            ),
            _ => String::new(),
        };
        dom::set_html("#safetyRecovery", &recovery_html);
        dom::set_hidden("#safetyRecovery", recovery_html.is_empty());

        self.render_safety_doctor();
        self.render_safety_audit();
        self.render_safety_dry();
        self.render_safety_bug();

        let busy = state.undo_busy || state.restore_busy;
        let undo_blocked = state
            .audit
            .last()
            .map(|entry| entry.source == "restore_stock")
            .unwrap_or(false);
        set_button_disabled("safetyRefreshBtn", state.loading || busy);
        set_button_disabled(
            "safetyUndoBtn",
            state.loading || busy || !has_state || state.audit.is_empty() || undo_blocked,
        );
        if let Some(button) = dom::by_id("safetyUndoBtn") {
            dom::set_attr_el(
                &button,
                "title",
                if undo_blocked {
                    "Restore stock cannot be undone; change settings manually"
                } else {
                    "Undo the newest config change"
                },
            );
        }
        set_button_disabled("safetyRestoreBtn", state.loading || busy || !has_state);
        set_button_disabled("safetyDoctorBtn", state.loading || busy);
        set_button_disabled(
            "safetyDryBtn",
            state.loading || busy || state.dry_busy || !has_state,
        );
        set_button_disabled(
            "safetyBugBtn",
            state.loading || busy || state.bug_busy || !has_state,
        );
    }

    fn render_safety_doctor(&self) {
        let state = &self.safety;
        let ready = state.doctor_ran && state.available && !state.loading;
        dom::set_hidden("#safetyDoctorEmpty", ready);
        dom::set_hidden("#safetyDoctorList", !ready);
        let hint = if state.doctor_ran && !state.available && !state.error.is_empty() {
            state.error.as_str()
        } else if state.loading {
            "Running checks…"
        } else {
            "Run the check to validate root, the daemon, the watchdog, config files and module binaries on this device."
        };
        dom::set_text("#safetyDoctorHint", hint);
        if !ready {
            dom::set_html("#safetyDoctorList", "");
            return;
        }

        // (tone, title, detail): tone 0 ok, 1 warning, 2 problem.
        let mut checks: Vec<(u8, String, String)> = Vec::new();
        if self.host.root {
            checks.push((0, "Root access verified".into(), "su available to inspect the daemon".into()));
        } else {
            checks.push((
                2,
                "No root access".into(),
                "Doctor cannot inspect the daemon without root".into(),
            ));
        }

        if state.daemon_running {
            checks.push((
                0,
                "Daemon running".into(),
                format!("PID {}", state.daemon_pid),
            ));
        } else {
            let detail = format!(
                "state={} · service PID={}{}",
                if state.daemon_state.is_empty() {
                    "unknown"
                } else {
                    state.daemon_state.as_str()
                },
                if state.daemon_service.is_empty() {
                    "unknown"
                } else {
                    state.daemon_service.as_str()
                },
                if !state.daemon_pid.is_empty() && !state.daemon_pid_matches {
                    " · PID mismatch"
                } else {
                    ""
                }
            );
            checks.push((2, "Daemon is not running".into(), detail));
        }

        if state.watchdog_alive {
            checks.push((
                0,
                "Watchdog active".into(),
                format!("service.sh supervisor PID {}", state.watchdog_pid),
            ));
        } else {
            checks.push((
                1,
                "Watchdog stopped".into(),
                "Start or restart the service to supervise the daemon".into(),
            ));
        }

        if state.config_valid {
            checks.push((
                0,
                "config.json is valid".into(),
                "Parsed by archconfig without errors".into(),
            ));
        } else if !state.config_exists {
            checks.push((
                1,
                "config.json is missing".into(),
                "Defaults apply until a setting is saved".into(),
            ));
        } else {
            checks.push((
                2,
                "config.json is unreadable".into(),
                "Next daemon start repairs it from last-known-good".into(),
            ));
        }

        if state.last_good {
            checks.push((
                0,
                "Last-known-good saved".into(),
                format!("Snapshot from {}", relative_time(state.last_good_ts, state.now)),
            ));
        } else {
            checks.push((
                1,
                "No last-known-good yet".into(),
                "Written once the daemon stays healthy for 60 s".into(),
            ));
        }

        let max_attempts = if state.max_attempts == 0 {
            3
        } else {
            state.max_attempts
        };
        if state.attempts == 0 {
            checks.push((
                0,
                "No startup attempts pending".into(),
                "Counter is clear; a healthy minute resets it automatically".into(),
            ));
        } else {
            let title = if state.daemon_running {
                format!("Startup grace: attempt {} of {max_attempts}", state.attempts)
            } else {
                format!("{} startup attempt(s) since healthy", state.attempts)
            };
            let detail = if state.attempts >= max_attempts {
                "Next restart rolls back to last-known-good or safe defaults".to_string()
            } else {
                format!("Rollback after {max_attempts} attempts without a healthy minute")
            };
            checks.push((1, title, detail));
        }

        if state.service_bin && state.profile_bin {
            let detail = if state.module_version.is_empty() {
                "AZenith module binaries executable".to_string()
            } else {
                format!("AZenith module version {}", state.module_version)
            };
            checks.push((0, "Module binaries present".into(), detail));
        } else {
            let mut missing = Vec::new();
            if !state.service_bin {
                missing.push("sys.azenith-service");
            }
            if !state.profile_bin {
                missing.push("sys.azenith-profilesettings");
            }
            checks.push((
                2,
                "Module binaries missing".into(),
                format!("Missing: {}", missing.join(", ")),
            ));
        }

        let app_version = self
            .host
            .app_version
            .trim()
            .trim_start_matches(['v', 'V'])
            .to_string();
        let module_version = state
            .module_version
            .trim()
            .trim_start_matches(['v', 'V'])
            .to_string();
        if module_version.is_empty() {
            checks.push((
                1,
                "Module version unavailable".into(),
                "module.prop has no version field".into(),
            ));
        } else if app_version.is_empty() {
            checks.push((
                0,
                format!("Module version {module_version}"),
                "App version has not been reported yet".into(),
            ));
        } else if version_bases_match(&app_version, &module_version) {
            let base = app_version.split_whitespace().next().unwrap_or(&app_version);
            let detail = if module_version == app_version {
                format!("Both report {base}")
            } else {
                format!("Both on {base} · module {module_version}")
            };
            checks.push((0, "Module matches app version".into(), detail));
        } else {
            checks.push((
                1,
                "Module version differs from app".into(),
                format!("module {module_version} · app {app_version}"),
            ));
        }

        let mut perm_issues = Vec::new();
        if !state.config_dir_writable {
            perm_issues.push("config directory is not writable".to_string());
        }
        if state.module_present && !state.module_prop_readable {
            perm_issues.push("module.prop is not readable".to_string());
        }
        if let Some(issue) = config_mode_issue(&state.config_mode) {
            perm_issues.push(issue);
        }
        if perm_issues.is_empty() {
            let detail = if state.config_mode.is_empty() {
                "Config directory writable; binaries executable".to_string()
            } else {
                format!(
                    "config.json mode {} · config directory writable",
                    state.config_mode
                )
            };
            checks.push((0, "Permissions look correct".into(), detail));
        } else {
            checks.push((
                2,
                "Permission problem".into(),
                perm_issues.join(" · "),
            ));
        }

        if state.config_warnings.is_empty() {
            checks.push((
                0,
                "No config anomalies".into(),
                "All checked values are inside valid ranges".into(),
            ));
        } else {
            checks.push((
                1,
                "Config anomalies".into(),
                state.config_warnings.join(" · "),
            ));
        }

        if let Some(rec) = &state.recovery {
            checks.push((
                1,
                "Recovery recorded".into(),
                format!(
                    "{} · {} · restored {}",
                    recovery_reason(&rec.reason),
                    relative_time(rec.at, state.now),
                    restored_source(&rec.restored_from)
                ),
            ));
        } else {
            checks.push((
                0,
                "No recovery events".into(),
                "Nothing has needed rollback or repair".into(),
            ));
        }

        let html = checks
            .into_iter()
            .map(|(tone, title, detail)| {
                let (class, icon) = match tone {
                    0 => ("is-ok", "i-check-circle"),
                    1 => ("is-warn", "i-alert"),
                    _ => ("is-bad", "i-alert"),
                };
                format!(
                    r##"<div class="safety-check {class}">
  <svg class="i"><use href="#{icon}"/></svg>
  <div>
    <strong>{title}</strong>
    <small>{detail}</small>
  </div>
</div>"##,
                    title = dom::html_escape(&title),
                    detail = dom::html_escape(&detail),
                )
            })
            .collect::<Vec<_>>()
            .join("\n");
        dom::set_html("#safetyDoctorList", &html);
    }

    /// Simulates a `--config-set` through the daemon's `--dry-run` without
    /// writing config.json, the mirror or the audit log.
    pub fn run_safety_dry_run(&mut self) {
        if self.safety.dry_busy {
            return;
        }
        let key = dom::input_value("#safetyDryKey").trim().to_string();
        let value = dom::input_value("#safetyDryValue").trim().to_string();
        if key.is_empty() {
            self.safety.dry_done = true;
            self.safety.dry_error = "Enter a config key to preview".into();
            self.render_safety_sheet();
            return;
        }
        if !host::present() {
            self.safety.dry_done = true;
            self.safety.dry_error = "Dry-run preview is available in the Android app".into();
            self.render_safety_sheet();
            return;
        }
        self.safety.dry_busy = true;
        self.safety.dry_done = false;
        self.safety.dry_error.clear();
        self.render_safety_sheet();
        let result = host::dry_run_config(&key, &value);
        self.safety.dry_busy = false;
        self.safety.dry_done = true;
        match result {
            Some(v) if vbool(&v, "ok") => {
                let returned = vstr(&v, "key");
                self.safety.dry_key = if returned.is_empty() { key } else { returned };
                self.safety.dry_before = v
                    .get("before")
                    .map(vvalue)
                    .unwrap_or_else(|| "—".into());
                self.safety.dry_after = v.get("after").map(vvalue).unwrap_or_default();
                self.safety.dry_changed = vbool(&v, "changed");
                self.safety.dry_daemon_running = vbool(&v, "daemon_running");
                self.safety.dry_effects = v
                    .get("effects")
                    .and_then(Value::as_array)
                    .map(|items| {
                        items
                            .iter()
                            .filter_map(Value::as_str)
                            .map(str::to_string)
                            .collect()
                    })
                    .unwrap_or_default();
                self.safety.dry_error.clear();
            }
            Some(v) => {
                let error = vstr(&v, "error");
                self.safety.dry_error = if error.is_empty() {
                    "Dry-run preview failed".into()
                } else {
                    error
                };
                self.safety.dry_effects.clear();
            }
            None => {
                self.safety.dry_error = "Dry-run preview failed · root access is required".into();
                self.safety.dry_effects.clear();
            }
        }
        self.render_safety_sheet();
    }

    /// Builds a redacted diagnostic bundle, saves it to Download and opens the
    /// Android share sheet.
    pub fn share_bug_report(&mut self) {
        if self.safety.bug_busy {
            return;
        }
        if !host::present() {
            self.toast("Bug report is available in the Android app", "alert");
            return;
        }
        self.safety.bug_busy = true;
        self.safety.bug_error.clear();
        self.safety.bug_path.clear();
        self.safety.bug_bytes = 0;
        self.render_safety_sheet();
        let result = host::share_bug_report();
        self.safety.bug_busy = false;
        match result {
            Some(v) if vbool(&v, "ok") => {
                self.safety.bug_path = vstr(&v, "path");
                self.safety.bug_bytes = vu64(&v, "bytes");
                self.safety.bug_error.clear();
                self.toast("Redacted report bundle saved to Download", "download");
            }
            Some(v) => {
                let error = vstr(&v, "error");
                let message = if error.is_empty() {
                    "Bug report failed".to_string()
                } else {
                    error
                };
                self.safety.bug_error = message.clone();
                self.toast(&format!("Bug report failed · {message}"), "alert");
            }
            None => {
                self.safety.bug_error = "Bug report failed · root access is required".into();
                self.toast("Bug report failed · root access is required", "alert");
            }
        }
        self.render_safety_sheet();
    }

    fn render_safety_dry(&self) {
        let state = &self.safety;
        if state.dry_busy {
            dom::set_html(
                "#safetyDryResult",
                r##"<p class="safety-dry-note">Simulating change…</p>"##,
            );
            dom::set_hidden("#safetyDryResult", false);
            return;
        }
        if !state.dry_done {
            dom::set_html("#safetyDryResult", "");
            dom::set_hidden("#safetyDryResult", true);
            return;
        }
        if !state.dry_error.is_empty() {
            let html = format!(
                r##"<div class="safety-dry-card">
  <div class="safety-check is-bad">
    <svg class="i"><use href="#i-alert"/></svg>
    <div><strong>Preview rejected</strong><small>{}</small></div>
  </div>
</div>"##,
                dom::html_escape(&state.dry_error)
            );
            dom::set_html("#safetyDryResult", &html);
            dom::set_hidden("#safetyDryResult", false);
            return;
        }
        let key = dom::html_escape(&state.dry_key);
        let before = dom::html_escape(&value_preview(&state.dry_before));
        let after = dom::html_escape(&value_preview(&state.dry_after));
        let diff = if state.dry_changed {
            format!(
                r##"<div class="safety-dry-diff">
    <span class="safety-key">{key}</span>
    <code class="safety-val is-before">{before}</code>
    <span class="safety-arrow">→</span>
    <code class="safety-val is-after">{after}</code>
  </div>
  <p class="safety-dry-note">A real save would change this value and record the before → after diff in the audit log.</p>"##
            )
        } else {
            format!(
                r##"<div class="safety-dry-diff">
    <span class="safety-key">{key}</span>
    <code class="safety-val is-after">{after}</code>
  </div>
  <p class="safety-dry-note">No change — this value is already saved, so nothing would be written.</p>"##
            )
        };
        let effects = state
            .dry_effects
            .iter()
            .map(|line| format!("<li>{}</li>", dom::html_escape(line)))
            .collect::<Vec<_>>()
            .join("");
        let effects_html = if effects.is_empty() {
            String::new()
        } else {
            format!(r##"<ul class="safety-dry-effects">{effects}</ul>"##)
        };
        let daemon = if state.dry_daemon_running {
            "Daemon is running and re-reads config.json after a real save."
        } else {
            "Daemon is stopped; a real save would wait for the next start."
        };
        let html = format!(
            r##"<div class="safety-dry-card">{diff}{effects_html}<p class="safety-dry-done">Preview only — config.json was not modified. {daemon}</p></div>"##
        );
        dom::set_html("#safetyDryResult", &html);
        dom::set_hidden("#safetyDryResult", false);
    }

    fn render_safety_bug(&self) {
        let state = &self.safety;
        let (text, class) = if state.bug_busy {
            ("Building redacted report…".to_string(), "safety-bug-status")
        } else if !state.bug_error.is_empty() {
            (state.bug_error.clone(), "safety-bug-status is-bad")
        } else if !state.bug_path.is_empty() {
            (
                format!(
                    "Saved to {} ({:.1} KB) · zip bundle · share sheet opened",
                    state.bug_path,
                    state.bug_bytes as f64 / 1024.0
                ),
                "safety-bug-status is-ok",
            )
        } else {
            (
                "Redacted .zip bundle: device properties, safety state, config, last session and daemon logs. Tokens, passwords, emails, IP/MAC addresses and device IDs are masked before saving or sharing."
                    .to_string(),
                "safety-bug-status",
            )
        };
        dom::set_text("#safetyBugStatus", &text);
        if let Some(el) = dom::by_id("safetyBugStatus") {
            dom::set_attr_el(&el, "class", class);
        }
    }

    fn render_safety_audit(&self) {
        let state = &self.safety;
        if state.loading && !state.available {
            dom::set_html(
                "#safetyAuditList",
                r##"<p class="safety-audit-empty">Reading the audit trail…</p>"##,
            );
            return;
        }
        if !state.available {
            let message = if state.error.is_empty() {
                "Audit trail is unavailable"
            } else {
                state.error.as_str()
            };
            dom::set_html(
                "#safetyAuditList",
                &format!(
                    r##"<p class="safety-audit-empty">{}</p>"##,
                    dom::html_escape(message)
                ),
            );
            return;
        }
        if state.audit.is_empty() {
            dom::set_html(
                "#safetyAuditList",
                r##"<p class="safety-audit-empty">No config changes recorded yet. Edits made in Stellarium are logged here with before and after values.</p>"##,
            );
            return;
        }
        let total = state.audit.len();
        let shown: Vec<&SafetyAuditEntry> = state.audit.iter().rev().take(20).collect();
        let mut html = String::new();
        if total > shown.len() {
            html.push_str(&format!(
                r##"<p class="safety-audit-meta">Showing newest {} of {total} entries</p>"##,
                shown.len()
            ));
        }
        for entry in shown {
            let changes = if entry.changes.is_empty() {
                r##"<div class="safety-change"><span class="safety-key">unknown key</span></div>"##.to_string()
            } else {
                entry
                    .changes
                    .iter()
                    .map(|change| {
                        format!(
                            r##"<div class="safety-change">
  <span class="safety-key">{key}</span>
  <code class="safety-val is-before">{before}</code>
  <span class="safety-arrow">→</span>
  <code class="safety-val is-after">{after}</code>
</div>"##,
                            key = dom::html_escape(&change.key),
                            before = dom::html_escape(&value_preview(&change.before)),
                            after = dom::html_escape(&value_preview(&change.after)),
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
            };
            html.push_str(&format!(
                r##"<div class="safety-audit-item">
  <div class="safety-audit-head">
    <span class="safety-source">{source}</span>
    <span class="safety-time">{time}</span>
  </div>
  {changes}
</div>"##,
                source = dom::html_escape(source_label(&entry.source)),
                time = dom::html_escape(&relative_time(entry.ts, state.now)),
                changes = changes,
            ));
        }
        dom::set_html("#safetyAuditList", &html);
    }
}

#[cfg(test)]
mod tests {
    use super::config_status_copy;

    #[test]
    fn valid_config_reports_successful_parsing() {
        assert_eq!(
            config_status_copy(true, true),
            ("Valid", "config.json parsed")
        );
    }

    #[test]
    fn unreadable_config_does_not_claim_successful_parsing() {
        assert_eq!(
            config_status_copy(true, false),
            ("Unreadable", "config.json could not be parsed")
        );
    }

    #[test]
    fn missing_config_explains_defaults() {
        assert_eq!(
            config_status_copy(false, false),
            ("Missing", "Defaults apply until saved")
        );
    }
}
