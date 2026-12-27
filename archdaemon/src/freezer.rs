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

//! App Freezer: freezes user-selected background apps with SIGSTOP while a
//! game session is running, and resumes every frozen process (SIGCONT) when
//! the game ends, crashes, the daemon stops, or panic restore runs.
//!
//! Per-app selections come from `app_freezer` in the applist:
//! `true` = freeze during games, `whitelist` = keep running, `default` = leave
//! alone. A built-in whitelist always protects system, launcher, input,
//! telephony, audio and management packages.

use std::collections::BTreeSet;
use std::fs;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::core::DaemonContext;

const APPLIST: &str = "/data/adb/.config/AZenith/gamelist/azenithApplist.json";
const STATE_FILE: &str = "/data/adb/.config/AZenith/.frozen.json";
const MAX_FROZEN: usize = 64;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Frozen {
    pid: i32,
    pkg: String,
}

#[derive(Default)]
struct Meta {
    last_check: Option<Instant>,
    last_refresh: Option<Instant>,
    game: Option<String>,
    targets: Vec<String>,
    whitelist: Vec<String>,
}

static FROZEN: Mutex<Vec<Frozen>> = Mutex::new(Vec::new());
static META: Mutex<Option<Meta>> = Mutex::new(None);

const BUILTIN_WHITELIST: &[&str] = &[
    "android",
    "com.android.systemui",
    "com.android.launcher",
    "com.android.inputmethod",
    "com.google.android.inputmethod",
    "com.android.phone",
    "com.android.server.telecom",
    "com.android.bluetooth",
    "com.android.providers",
    "com.android.keychain",
    "com.android.settings",
    "com.android.networkstack",
    "com.google.android.gms",
    "com.google.android.gsf",
    "com.google.android.ext.services",
    "com.mediatek",
    "com.oplus",
    "com.miui",
    "com.sec.android",
    "com.samsung.android",
    "dev.vzxen.stellarium",
    "zx.azenith",
    "bin.mt.plus",
    "com.termux",
    "surfaceflinger",
    "system_server",
    "zygote",
    "netd",
];

fn builtin_protected(pkg: &str) -> bool {
    BUILTIN_WHITELIST
        .iter()
        .any(|protected| pkg == *protected || pkg.starts_with(&format!("{protected}.")))
}

fn user_protected(pkg: &str, whitelist: &[String]) -> bool {
    whitelist.iter().any(|entry| entry == pkg)
}

fn valid_pkg(pkg: &str) -> bool {
    !pkg.is_empty()
        && pkg.len() <= 96
        && pkg
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_'))
}

fn read_applist() -> (Vec<String>, Vec<String>) {
    let Ok(raw) = fs::read_to_string(APPLIST) else {
        return (Vec::new(), Vec::new());
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return (Vec::new(), Vec::new());
    };
    let Some(map) = value.as_object() else {
        return (Vec::new(), Vec::new());
    };
    let mut targets = Vec::new();
    let mut whitelist = Vec::new();
    for (pkg, entry) in map {
        if !valid_pkg(pkg) {
            continue;
        }
        let Some(fields) = entry.as_object() else {
            continue;
        };
        match fields.get("app_freezer").and_then(|value| value.as_str()) {
            Some("true") => targets.push(pkg.clone()),
            Some("whitelist") => whitelist.push(pkg.clone()),
            _ => {}
        }
    }
    (targets, whitelist)
}

fn proc_read(path: &str) -> String {
    fs::read_to_string(path).unwrap_or_default()
}

/// Returns `(pid, package)` for user app processes currently visible in /proc.
fn list_app_processes() -> Vec<(i32, String)> {
    let mut out = Vec::new();
    let own_pid = std::process::id() as i32;
    let Ok(entries) = fs::read_dir("/proc") else {
        return out;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(pid) = name.to_str().and_then(|value| value.parse::<i32>().ok()) else {
            continue;
        };
        if pid <= 0 || pid == own_pid {
            continue;
        }
        let cmdline = proc_read(&format!("/proc/{pid}/cmdline"));
        let first = cmdline.split('\0').next().unwrap_or("").trim();
        if first.is_empty() {
            continue;
        }
        let pkg = first.split(':').next().unwrap_or(first).to_string();
        if !valid_pkg(&pkg) || !pkg.contains('.') {
            continue;
        }
        let status = proc_read(&format!("/proc/{pid}/status"));
        let mut state = '?';
        let mut uid = 10000;
        for line in status.lines() {
            if let Some(rest) = line.strip_prefix("State:") {
                state = rest.trim().chars().next().unwrap_or('?');
            } else if let Some(rest) = line.strip_prefix("Uid:") {
                uid = rest
                    .split_whitespace()
                    .next()
                    .and_then(|value| value.parse::<i32>().ok())
                    .unwrap_or(10000);
            }
        }
        if matches!(state, 'Z' | 'X' | 'x') || uid < 10000 {
            continue;
        }
        out.push((pid, pkg));
    }
    out
}

fn send_signal(pid: i32, signal: i32) {
    if pid > 1 {
        unsafe {
            libc::kill(pid, signal);
        }
    }
}

fn pid_alive(pid: i32) -> bool {
    if pid <= 1 {
        return false;
    }
    let status = proc_read(&format!("/proc/{pid}/status"));
    let state = status
        .lines()
        .find_map(|line| line.strip_prefix("State:"))
        .map(|rest| rest.trim().chars().next().unwrap_or('?'))
        .unwrap_or(' ');
    !matches!(state, 'Z' | 'X' | 'x' | ' ')
}

fn save_state(frozen: &[Frozen]) {
    if frozen.is_empty() {
        let _ = fs::remove_file(STATE_FILE);
        return;
    }
    let body = serde_json::json!(frozen
        .iter()
        .map(|item| serde_json::json!({"pid": item.pid, "pkg": item.pkg}))
        .collect::<Vec<_>>());
    let tmp = format!("{STATE_FILE}.tmp");
    if fs::write(&tmp, body.to_string()).is_ok() {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600));
        let _ = fs::rename(&tmp, STATE_FILE);
    } else {
        let _ = fs::remove_file(&tmp);
    }
}

/// SIGCONT every process recorded in `.frozen.json`. Used by panic restore
/// before it kills the daemon, so no app can stay stopped with the freezer
/// gone.
pub fn restore_frozen_from_file() -> usize {
    let Ok(raw) = fs::read_to_string(STATE_FILE) else {
        return 0;
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw) else {
        let _ = fs::remove_file(STATE_FILE);
        return 0;
    };
    let mut resumed = 0usize;
    if let Some(list) = value.as_array() {
        for item in list {
            let pid = item
                .get("pid")
                .and_then(|value| value.as_i64())
                .unwrap_or(0) as i32;
            if pid > 1 {
                send_signal(pid, libc::SIGCONT);
                resumed += 1;
            }
        }
    }
    let _ = fs::remove_file(STATE_FILE);
    if let Ok(mut frozen) = FROZEN.lock() {
        frozen.clear();
    }
    if let Ok(mut meta) = META.lock() {
        *meta = None;
    }
    resumed
}

/// Resumes every frozen app and clears state. Safe to call repeatedly.
pub fn unfreeze_all(reason: &str) {
    let mut frozen = match FROZEN.lock() {
        Ok(guard) => guard,
        Err(_) => return,
    };
    if frozen.is_empty() {
        save_state(&[]);
        return;
    }
    for item in frozen.iter() {
        send_signal(item.pid, libc::SIGCONT);
    }
    crate::log_info!(
        "freezer",
        "resumed count={} reason={}",
        frozen.len(),
        reason
    );
    frozen.clear();
    save_state(&[]);
}

fn prune_and_resume(frozen: &mut Vec<Frozen>, targets: &[String], game: &str, whitelist: &[String]) {
    let mut resumed = 0usize;
    frozen.retain(|item| {
        let keep = pid_alive(item.pid)
            && targets.iter().any(|target| target == &item.pkg)
            && item.pkg != game
            && !builtin_protected(&item.pkg)
            && !user_protected(&item.pkg, whitelist);
        if !keep {
            send_signal(item.pid, libc::SIGCONT);
            resumed += 1;
        }
        keep
    });
    if resumed > 0 {
        crate::log_info!("freezer", "resumed count={} reason=target_changed", resumed);
    }
}

fn tick_locked(game: &str) {
    let now = Instant::now();
    let (targets, whitelist, refresh) = {
        let mut meta_guard = match META.lock() {
            Ok(guard) => guard,
            Err(_) => return,
        };
        let meta = meta_guard.get_or_insert_with(Meta::default);
        let refresh = meta
            .last_refresh
            .map(|at| now.duration_since(at) > Duration::from_secs(2))
            .unwrap_or(true)
            || meta.game.as_deref() != Some(game);
        if refresh {
            meta.last_refresh = Some(now);
            meta.game = Some(game.to_string());
        }
        (
            meta.targets.clone(),
            meta.whitelist.clone(),
            refresh,
        )
    };
    let (targets, whitelist) = if refresh {
        let (targets, whitelist) = read_applist();
        if let Ok(mut meta_guard) = META.lock() {
            let meta = meta_guard.get_or_insert_with(Meta::default);
            meta.targets = targets.clone();
            meta.whitelist = whitelist.clone();
        }
        (targets, whitelist)
    } else {
        (targets, whitelist)
    };

    let mut frozen = match FROZEN.lock() {
        Ok(guard) => guard,
        Err(_) => return,
    };
    prune_and_resume(&mut frozen, &targets, game, &whitelist);
    if targets.is_empty() {
        if !frozen.is_empty() {
            for item in frozen.iter() {
                send_signal(item.pid, libc::SIGCONT);
            }
            crate::log_info!(
                "freezer",
                "resumed count={} reason=freezer_disabled",
                frozen.len()
            );
            frozen.clear();
        }
        save_state(&frozen);
        return;
    }
    let target_set: BTreeSet<&str> = targets.iter().map(String::as_str).collect();
    let processes = list_app_processes();
    let mut newly_frozen = 0usize;
    for (pid, pkg) in processes {
        if frozen.len() >= MAX_FROZEN {
            break;
        }
        if !target_set.contains(pkg.as_str()) {
            continue;
        }
        if pkg == game
            || builtin_protected(&pkg)
            || user_protected(&pkg, &whitelist)
            || frozen.iter().any(|item| item.pid == pid || item.pkg == pkg)
        {
            continue;
        }
        send_signal(pid, libc::SIGSTOP);
        // Some processes ignore the first stop while starting; verify state.
        std::thread::sleep(Duration::from_millis(5));
        let status = proc_read(&format!("/proc/{pid}/status"));
        let state = status
            .lines()
            .find_map(|line| line.strip_prefix("State:"))
            .and_then(|rest| rest.trim().chars().next())
            .unwrap_or('?');
        if matches!(state, 'T' | 't') {
            frozen.push(Frozen { pid, pkg: pkg.clone() });
            newly_frozen += 1;
            crate::log_info!("freezer", "froze pkg={} pid={}", pkg, pid);
        } else {
            send_signal(pid, libc::SIGCONT);
        }
    }
    if newly_frozen > 0 {
        save_state(&frozen);
    }
}

/// Called every daemon loop tick. Freezes selected apps while a game session
/// is active and resumes everything as soon as the game ends or crashes.
pub fn tick(ctx: &DaemonContext) {
    let game = ctx.game.gamestart.clone();
    let should_check = {
        let mut meta_guard = match META.lock() {
            Ok(guard) => guard,
            Err(_) => return,
        };
        let meta = meta_guard.get_or_insert_with(Meta::default);
        let due = meta
            .last_check
            .map(|at| at.elapsed() > Duration::from_millis(900))
            .unwrap_or(true);
        if !due {
            return;
        }
        meta.last_check = Some(Instant::now());
        true
    };
    if !should_check {
        return;
    }

    let Some(game) = game else {
        let has_frozen = FROZEN.lock().map(|guard| !guard.is_empty()).unwrap_or(false);
        if has_frozen {
            unfreeze_all("game ended");
        }
        if let Ok(mut meta_guard) = META.lock() {
            if let Some(meta) = meta_guard.as_mut() {
                meta.game = None;
            }
        }
        return;
    };

    // Game process verification: when the daemon already knows the game PIDs,
    // resume as soon as every one of them disappears (crash or kill).
    if ctx.game.game_pid_count > 0 {
        let alive = ctx
            .game
            .game_pids
            .iter()
            .take(ctx.game.game_pid_count as usize)
            .any(|pid| *pid > 0 && pid_alive(*pid as i32));
        if !alive {
            unfreeze_all("game process ended");
            return;
        }
    }

    tick_locked(&game);
}
