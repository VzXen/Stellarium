//
// Copyright (C) 2026-2027 Zexshia
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//      http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.
//

use crate::utils::{cfg, log_debug, log_info as bp_log_info, log_warn as bp_log_warn, write_unlock_core};
use std::process::{Command, Stdio};
use std::thread;

/// Keep the preference helpers' original log component inside the merged binary.
const LOG_COMPONENT: &str = "AZenith_Prefs";

fn log_verbose(message: &str) { log_debug(LOG_COMPONENT, message); }
fn log_info(message: &str) { bp_log_info(LOG_COMPONENT, message); }
fn log_warn(message: &str) { bp_log_warn(LOG_COMPONENT, message); }

/// Preserve the old `resetprop -n` behaviour (do not create missing props).
fn resetprop(key: &str, val: &str) {
    let _ = Command::new("resetprop").arg("-n").arg(key).arg(val).status();
}

/// Thin adapter over the profiler's sysfs writer.
fn write_val(value: &str, path: &str, lock: bool) -> bool {
    write_unlock_core(value, path, lock)
}

const PREF_RESTORE_DIR: &str = "/data/adb/.config/AZenith/pref_restore";

fn restore_state_path(feature: &str, node: &str) -> String {
    let safe: String = node
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    format!("{PREF_RESTORE_DIR}/{feature}__{safe}")
}

fn remember_original(feature: &str, node: &str) {
    if !std::path::Path::new(node).exists() {
        return;
    }
    let state = restore_state_path(feature, node);
    if std::path::Path::new(&state).exists() {
        return;
    }
    let Ok(raw) = std::fs::read_to_string(node) else {
        return;
    };
    let _ = std::fs::create_dir_all(PREF_RESTORE_DIR);
    let _ = std::fs::write(&state, raw.trim().to_string());
}

fn saved_original(feature: &str, node: &str) -> Option<String> {
    std::fs::read_to_string(restore_state_path(feature, node))
        .ok()
        .map(|value| value.trim().to_string())
}

fn forget_original(feature: &str, node: &str) {
    let _ = std::fs::remove_file(restore_state_path(feature, node));
}

fn write_verified(value: &str, node: &str) -> bool {
    if !write_val(value, node, true) {
        return false;
    }
    match std::fs::read_to_string(node) {
        Ok(raw) => {
            let got = raw.trim();
            let tokens = value.split_whitespace().count();
            got.is_empty()
                || got == value
                || (tokens > 1 && got.split_whitespace().eq(value.split_whitespace()))
        }
        Err(_) => true,
    }
}

/// Writes one optional sysfs node. Returns `None` when the node is absent so
/// callers can tell "not present on this kernel" from "write failed".
fn set_if_present(feature: &str, node: &str, value: &str) -> Option<bool> {
    if !std::path::Path::new(node).exists() {
        return None;
    }
    remember_original(feature, node);
    let ok = write_verified(value, node);
    if !ok {
        log_warn(&format!(
            "{feature}: node {} rejected value '{}'",
            node, value
        ));
    }
    Some(ok)
}

fn restore_saved_nodes(feature: &str, nodes: &[String]) -> bool {
    let mut failed = 0usize;
    for node in nodes {
        if !std::path::Path::new(node).exists() {
            forget_original(feature, node);
            continue;
        }
        let Some(original) = saved_original(feature, node) else {
            continue;
        };
        if write_verified(&original, node) {
            forget_original(feature, node);
        } else {
            log_warn(&format!(
                "{feature}: failed to restore {} to '{}'",
                node, original
            ));
            failed += 1;
        }
    }
    failed == 0
}

/// Aggregates optional node writes; success means at least one node existed
/// and every present node accepted the value.
struct NodeApply {
    attempted: usize,
    failed: usize,
}

impl NodeApply {
    fn new() -> Self {
        Self {
            attempted: 0,
            failed: 0,
        }
    }

    fn set(&mut self, feature: &str, node: &str, value: &str) {
        if let Some(ok) = set_if_present(feature, node, value) {
            self.attempted += 1;
            if !ok {
                self.failed += 1;
            }
        }
    }

    fn ok(&self, feature: &str) -> bool {
        if self.attempted == 0 {
            log_warn(&format!("{feature}: no supported sysfs node found"));
            return false;
        }
        self.failed == 0
    }
}

fn prop_value(key: &str) -> String {
    crate::utils::getprop(key).trim().to_string()
}

fn apply_prop(key: &str, value: &str) -> bool {
    if value.is_empty() {
        let _ = Command::new("resetprop")
            .args(["--delete", key])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        return prop_value(key).is_empty();
    }
    let attempts: [Vec<&str>; 2] = [vec!["-n", key, value], vec![key, value]];
    for args in attempts {
        let status = Command::new("resetprop")
            .args(&args)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        if status.map(|s| s.success()).unwrap_or(false) && prop_value(key) == value {
            return true;
        }
        if prop_value(key) == value {
            return true;
        }
    }
    crate::utils::setprop(key, value);
    for _ in 0..5 {
        if prop_value(key) == value {
            return true;
        }
        thread::sleep(std::time::Duration::from_millis(20));
    }
    log_warn(&format!(
        "Property {} not applied: wanted='{}' got='{}'",
        key,
        value,
        prop_value(key)
    ));
    false
}

fn props_state_path(feature: &str) -> String {
    format!("{PREF_RESTORE_DIR}/{feature}.props")
}

fn save_prop_originals(feature: &str, keys: &[&str]) {
    let state = props_state_path(feature);
    if std::path::Path::new(&state).exists() {
        return;
    }
    let mut out = String::new();
    for key in keys {
        let value = prop_value(key).replace('\n', " ");
        out.push_str(&format!("{key}={value}\n"));
    }
    let _ = std::fs::create_dir_all(PREF_RESTORE_DIR);
    // Write through a temp file + rename so a concurrent restore never reads a
    // half-written snapshot and mistakes it for the real original values.
    let tmp = format!("{state}.tmp");
    if std::fs::write(&tmp, out).is_ok() {
        if let Err(err) = std::fs::rename(&tmp, &state) {
            let _ = std::fs::remove_file(&tmp);
            log_warn(&format!("sfl: could not save prop snapshot: {err}"));
        }
    }
}

fn restore_prop_originals(feature: &str, keys: &[&str]) -> bool {
    let state = props_state_path(feature);
    let Ok(raw) = std::fs::read_to_string(&state) else {
        // Nothing was saved (feature was never enabled); the device is at its
        // original state already.
        return true;
    };
    let mut saved = std::collections::HashMap::new();
    for line in raw.lines() {
        if let Some((key, value)) = line.split_once('=') {
            saved.insert(key.to_string(), value.to_string());
        }
    }
    let mut failed = 0usize;
    for key in keys {
        let value = saved.get(*key).cloned().unwrap_or_default();
        if !apply_prop(key, &value) {
            log_warn(&format!(
                "{feature}: failed to restore property {}='{}'",
                key, value
            ));
            failed += 1;
        }
    }
    if failed == 0 {
        let _ = std::fs::remove_file(state);
        true
    } else {
        false
    }
}

fn chmod_glob(pattern: &str, mode: u32) {
    if let Ok(paths) = glob::glob(pattern) {
        for path in paths.flatten() {
            if let Some(p) = path.to_str() {
                crate::utils::chmod(p, mode);
            }
        }
    }
}

fn cmd_split(parts: &[&str]) {
    if parts.is_empty() { return; }
    let _ = Command::new(parts[0])
        .args(&parts[1..])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

const LIST_LOGGER: [&str; 8] = [
    "logd",
    "traced",
    "statsd",
    "tcpdump",
    "cnss_diag",
    "subsystem_ramdump",
    "charge_logger",
    "wlan_logging",
];

fn top_freqs(available: &str, max: usize) -> Vec<u64> {
    let mut freqs: Vec<u64> = available
        .split_whitespace()
        .filter_map(|s| s.parse().ok())
        .collect();
    freqs.sort_unstable();
    freqs.reverse();
    freqs.truncate(max);
    freqs
}

fn join_u64(nums: &[u64]) -> String {
    nums.iter()
        .map(|n| n.to_string())
        .collect::<Vec<String>>()
        .join(" ")
}

fn apply_jit() {
    log_info("Applying JIT Compiler");

    let output = Command::new("cmd")
        .args(["package", "list", "packages", "-3"])
        .output();

    let packages = match output {
        Ok(o) => String::from_utf8_lossy(&o.stdout)
            .lines()
            .filter_map(|line| {
                line.split_once(':').map(|(_, pkg)| pkg.trim().to_string())
            })
            .collect::<Vec<String>>(),
        Err(_) => Vec::new(),
    };

    let mut handles = Vec::new();
    for pkg in packages {
        handles.push(thread::spawn(move || {
            let ok = Command::new("cmd")
                .args(["package", "compile", "-m", "speed-profile", &pkg])
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
            if ok {
                log_verbose(&format!("{} | Success", pkg));
            }
        }));
    }
    for handle in handles {
        let _ = handle.join();
    }
}

fn schedtunes_nodes(policy_path: &str) -> Vec<String> {
    let schedhorizon = format!("{}/schedhorizon", policy_path);
    let schedutil = format!("{}/schedutil", policy_path);
    let mut nodes = vec![
        format!("{}/up_delay", schedhorizon),
        format!("{}/efficient_freq", schedhorizon),
        format!("{}/up_rate_limit_us", schedhorizon),
        format!("{}/rate_limit_us", schedhorizon),
        format!("{}/down_rate_limit_us", schedhorizon),
        format!("{}/up_rate_limit_us", schedutil),
        format!("{}/rate_limit_us", schedutil),
        format!("{}/down_rate_limit_us", schedutil),
    ];
    nodes.retain(|node| std::path::Path::new(node).exists());
    nodes
}

fn settunes(policy_path: &str, state: &mut NodeApply) {
    if !std::path::Path::new(policy_path).is_dir() {
        return;
    }

    let freqs = std::fs::read_to_string(format!("{}/scaling_available_frequencies", policy_path))
        .unwrap_or_default();
    if freqs.trim().is_empty() {
        return;
    }

    let selected = top_freqs(&freqs, 6);
    if selected.is_empty() {
        return;
    }
    let selected_str = join_u64(&selected);

    let up_delay = (1..=selected.len())
        .map(|i| (50 * i).to_string())
        .collect::<Vec<String>>()
        .join(" ");

    let up_rate = 6500usize;
    let down_rate = 12000usize;
    let rate_limit = 7000usize;

    let schedhorizon = format!("{}/schedhorizon", policy_path);
    if std::path::Path::new(&schedhorizon).is_dir() {
        state.set("schedtunes", &format!("{}/up_delay", schedhorizon), &up_delay);
        state.set("schedtunes", &format!("{}/efficient_freq", schedhorizon), &selected_str);

        if std::path::Path::new(&format!("{}/up_rate_limit_us", schedhorizon)).exists() {
            state.set(
                "schedtunes",
                &format!("{}/up_rate_limit_us", schedhorizon),
                &up_rate.to_string(),
            );
        } else if std::path::Path::new(&format!("{}/rate_limit_us", schedhorizon)).exists() {
            state.set(
                "schedtunes",
                &format!("{}/rate_limit_us", schedhorizon),
                &rate_limit.to_string(),
            );
        }

        if std::path::Path::new(&format!("{}/down_rate_limit_us", schedhorizon)).exists() {
            state.set(
                "schedtunes",
                &format!("{}/down_rate_limit_us", schedhorizon),
                &down_rate.to_string(),
            );
        }
    }

    let schedutil = format!("{}/schedutil", policy_path);
    if std::path::Path::new(&schedutil).is_dir() {
        if std::path::Path::new(&format!("{}/up_rate_limit_us", schedutil)).exists() {
            state.set(
                "schedtunes",
                &format!("{}/up_rate_limit_us", schedutil),
                &up_rate.to_string(),
            );
        } else if std::path::Path::new(&format!("{}/rate_limit_us", schedutil)).exists() {
            state.set(
                "schedtunes",
                &format!("{}/rate_limit_us", schedutil),
                &rate_limit.to_string(),
            );
        }

        if std::path::Path::new(&format!("{}/down_rate_limit_us", schedutil)).exists() {
            state.set(
                "schedtunes",
                &format!("{}/down_rate_limit_us", schedutil),
                &down_rate.to_string(),
            );
        }
    }
}

pub fn apply_schedtunes(override_value: Option<&str>) -> bool {
    let enabled = override_value
        .and_then(parse_pref_flag)
        .unwrap_or_else(|| cfg().schedtunes);
    let policies: Vec<String> = match glob::glob("/sys/devices/system/cpu/cpufreq/policy*") {
        Ok(paths) => paths
            .flatten()
            .filter_map(|p| p.to_str().map(str::to_string))
            .collect(),
        Err(_) => Vec::new(),
    };

    if !enabled {
        log_info("Restoring Scheduler tuning");
        let mut all_ok = true;
        for policy in &policies {
            let nodes = schedtunes_nodes(policy);
            if !restore_saved_nodes("schedtunes", &nodes) {
                all_ok = false;
            }
        }
        return all_ok;
    }

    log_info("Applying Schedtunes for Schedutil and Schedhorizon");
    let mut state = NodeApply::new();
    for policy in &policies {
        settunes(policy, &mut state);
    }
    state.ok("schedtunes")
}

fn walt_nodes(policy_path: &str) -> Vec<String> {
    let walt = format!("{}/walt", policy_path);
    [
        "hispeed_load",
        "hispeed_freq",
        "rtg_boost_freq",
        "target_loads",
        "efficient_freq",
        "up_rate_limit_us",
        "down_rate_limit_us",
    ]
    .iter()
    .map(|name| format!("{}/{}", walt, name))
    .filter(|node| std::path::Path::new(node).exists())
    .collect()
}

fn setwalt(policy_path: &str, params: &WaltParams, state: &mut NodeApply) {
    let walt = format!("{}/walt", policy_path);
    let walt_path = std::path::Path::new(&walt);
    if !walt_path.is_dir() {
        log_verbose(&format!("Skipped: {} (WALT NA)", policy_path));
        return;
    }

    let available_freqs = std::fs::read_to_string(format!("{}/scaling_available_frequencies", policy_path))
        .unwrap_or_default();
    if available_freqs.trim().is_empty() {
        return;
    }

    let all_freqs: Vec<u64> = available_freqs
        .split_whitespace()
        .filter_map(|s| s.parse().ok())
        .collect();
    if all_freqs.is_empty() {
        return;
    }

    let mut sorted = all_freqs.clone();
    sorted.sort_unstable();

    let selected: Vec<u64> = sorted
        .iter()
        .rev()
        .take(params.wt_cnt)
        .copied()
        .collect();
    if selected.is_empty() {
        return;
    }
    let selected_str = join_u64(&selected);

    let highest = selected[0];
    let second = if selected.len() > 1 { selected[1] } else { highest };

    let num_freqs = selected.len();
    let mut tloads = Vec::new();
    let mut cur = params.wt_st;
    for _ in 0..num_freqs {
        tloads.push(cur.to_string());
        cur = if cur >= params.wt_sp { cur - params.wt_sp } else { 0 };
        if cur < 10 {
            cur = 10;
        }
    }
    let tloads_str = tloads.join(" ");

    state.set("walt", &format!("{}/hispeed_load", walt), &params.wl_hi.to_string());
    state.set("walt", &format!("{}/hispeed_freq", walt), &second.to_string());
    state.set("walt", &format!("{}/rtg_boost_freq", walt), &highest.to_string());
    state.set("walt", &format!("{}/target_loads", walt), &tloads_str);
    state.set("walt", &format!("{}/efficient_freq", walt), &selected_str);
    state.set("walt", &format!("{}/up_rate_limit_us", walt), &params.wr_up.to_string());
    state.set("walt", &format!("{}/down_rate_limit_us", walt), &params.wr_dn.to_string());

    log_info(&format!("WALT Tuning Applied on {}", policy_path.rsplit('/').next().unwrap_or(policy_path)));
}

struct WaltParams {
    wr_up: u64,
    wr_dn: u64,
    wl_hi: u64,
    wt_cnt: usize,
    wt_st: i64,
    wt_sp: i64,
}

pub fn apply_walt(override_value: Option<&str>) -> bool {
    let enabled = override_value
        .and_then(parse_pref_flag)
        .unwrap_or_else(|| cfg().walttunes);
    let policies: Vec<String> = match glob::glob("/sys/devices/system/cpu/cpufreq/policy*") {
        Ok(paths) => paths
            .flatten()
            .filter_map(|p| p.to_str().map(str::to_string))
            .collect(),
        Err(_) => Vec::new(),
    };

    if !enabled {
        log_info("Restoring WALT governor tuning");
        let mut all_ok = true;
        for policy in &policies {
            let nodes = walt_nodes(policy);
            if !restore_saved_nodes("walt", &nodes) {
                all_ok = false;
            }
        }
        return all_ok;
    }

    log_info("Applying WALT governor tuning");
    let params = WaltParams {
        wr_up: 8000,
        wr_dn: 12000,
        wl_hi: 92,
        wt_cnt: 6,
        wt_st: 95,
        wt_sp: 8,
    };

    let mut state = NodeApply::new();
    for policy in &policies {
        setwalt(policy, &params, &mut state);
    }
    if state.attempted == 0 {
        log_warn("walt: no WALT governor node found on this kernel");
    }
    state.ok("walt")
}

fn fpsged_params() -> Vec<(&'static str, &'static str)> {
    vec![
        ("/sys/module/ged/parameters/ged_smart_boost", "1"),
        ("/sys/module/ged/parameters/boost_upper_bound", "100"),
        ("/sys/module/ged/parameters/enable_gpu_boost", "1"),
        ("/sys/module/ged/parameters/enable_cpu_boost", "1"),
        ("/sys/module/ged/parameters/ged_boost_enable", "1"),
        ("/sys/module/ged/parameters/boost_gpu_enable", "1"),
        ("/sys/module/ged/parameters/gpu_dvfs_enable", "1"),
        ("/sys/module/ged/parameters/gx_frc_mode", "1"),
        ("/sys/module/ged/parameters/gx_dfps", "1"),
        ("/sys/module/ged/parameters/gx_force_cpu_boost", "1"),
        ("/sys/module/ged/parameters/gx_boost_on", "1"),
        ("/sys/module/ged/parameters/gx_game_mode", "1"),
        ("/sys/module/ged/parameters/gx_3D_benchmark_on", "1"),
        ("/sys/module/ged/parameters/gpu_loading", "0"),
        ("/sys/module/ged/parameters/cpu_boost_policy", "1"),
        ("/sys/module/ged/parameters/boost_extra", "1"),
        ("/sys/module/ged/parameters/is_GED_KPI_enabled", "0"),
        ("/sys/kernel/fpsgo/fbt/boost_ta", "0"),
        ("/sys/kernel/fpsgo/fbt/enable_switch_down_throttle", "1"),
        ("/sys/kernel/fpsgo/fstb/adopt_low_fps", "1"),
        ("/sys/kernel/fpsgo/fstb/fstb_self_ctrl_fps_enable", "1"),
        ("/sys/kernel/fpsgo/fstb/boost_ta", "0"),
        ("/sys/kernel/fpsgo/fstb/enable_switch_sync_flag", "1"),
        ("/sys/kernel/fpsgo/fbt/boost_VIP", "0"),
        ("/sys/kernel/fpsgo/fstb/gpu_slowdown_check", "1"),
        ("/sys/kernel/fpsgo/fbt/thrm_limit_cpu", "1"),
        ("/sys/kernel/fpsgo/fbt/thrm_temp_th", "0"),
        ("/sys/kernel/fpsgo/fbt/llf_task_policy", "0"),
        ("/sys/module/mtk_fpsgo/parameters/uboost_enhance_f", "100"),
        ("/sys/module/mtk_fpsgo/parameters/isolation_limit_cap", "0"),
        ("/sys/pnpmgr/fpsgo_boost/boost_enable", "1"),
        ("/sys/pnpmgr/fpsgo_boost/boost_mode", "1"),
        ("/sys/pnpmgr/install", "1"),
        ("/sys/kernel/ged/hal/gpu_boost_level", "100"),
    ]
}

pub fn apply_fpsged(override_value: Option<&str>) -> bool {
    let enabled = override_value
        .and_then(parse_pref_flag)
        .unwrap_or_else(|| cfg().fpsged);
    let params = fpsged_params();

    if !enabled {
        log_info("Restoring FPSGO Parameters");
        let nodes: Vec<String> = params.iter().map(|(node, _)| (*node).to_string()).collect();
        return restore_saved_nodes("fpsged", &nodes);
    }

    log_info("Applying FPSGO Parameters");
    let mut state = NodeApply::new();
    for (node, value) in &params {
        state.set("fpsged", node, value);
    }
    if state.attempted == 0 {
        log_warn("fpsged: no MediaTek FPSGO/GED parameter node found on this kernel");
    }
    state.ok("fpsged")
}

fn mali_sched_nodes(pattern_list: &[&str]) -> Vec<String> {
    let mut nodes: Vec<String> = Vec::new();
    for pattern in pattern_list {
        if let Ok(paths) = glob::glob(pattern) {
            for path in paths.flatten() {
                if let Some(p) = path.to_str() {
                    nodes.push(p.to_string());
                }
            }
        }
    }
    nodes.sort();
    nodes.dedup();
    nodes
}

pub fn apply_mali_sched(override_value: Option<&str>) -> bool {
    let enabled = override_value
        .and_then(parse_pref_flag)
        .unwrap_or_else(|| cfg().mali_sched);
    let serialize = mali_sched_nodes(&[
        "/sys/devices/platform/soc/*mali*/scheduling/serialize_jobs",
        "/sys/class/misc/mali0/scheduling/serialize_jobs",
        "/sys/class/misc/mali0/device/scheduling/serialize_jobs",
    ]);
    let ctx = mali_sched_nodes(&[
        "/sys/devices/platform/soc/*mali*/js_ctx_scheduling_mode",
        "/sys/class/misc/mali0/js_ctx_scheduling_mode",
        "/sys/class/misc/mali0/device/js_ctx_scheduling_mode",
    ]);

    if !enabled {
        log_info("Restoring GPU Mali Sched");
        let mut all_nodes = serialize.clone();
        all_nodes.extend(ctx.iter().cloned());
        return restore_saved_nodes("mali_sched", &all_nodes);
    }

    log_info("Applying GPU Mali Sched");
    let mut state = NodeApply::new();
    for node in &serialize {
        state.set("mali_sched", node, "full");
    }
    for node in &ctx {
        state.set("mali_sched", node, "1");
    }
    if state.attempted == 0 {
        log_warn("mali_sched: no Mali scheduling node found on this kernel");
    }
    state.ok("mali_sched")
}

fn get_stable_refresh_rate() -> u64 {
    let mut samples: Vec<u64> = Vec::new();

    for _ in 0..5 {
        let output = Command::new("dumpsys")
            .args(["SurfaceFlinger", "--latency"])
            .output();

        let period = match output {
            Ok(o) => String::from_utf8_lossy(&o.stdout)
                .lines()
                .next()
                .unwrap_or_default()
                .trim()
                .split_whitespace()
                .next()
                .unwrap_or_default()
                .to_string(),
            Err(_) => String::new(),
        };

        if let Ok(period_num) = period.parse::<u64>() {
            if period_num > 0 {
                let rate = (1_000_000_000u64 + (period_num / 2)) / period_num;
                if (30..=240).contains(&rate) {
                    samples.push(rate);
                }
            }
        }

        std::thread::sleep(std::time::Duration::from_millis(50));
    }

    if samples.is_empty() {
        return 60;
    }

    samples.sort_unstable();
    let count = samples.len();
    if count % 2 == 1 {
        samples[count / 2]
    } else {
        (samples[count / 2 - 1] + samples[count / 2]) / 2
    }
}

fn get_cpu_load() -> f64 {
    let output = Command::new("top")
        .args(["-n", "1", "-b"])
        .output();

    let stdout = match output {
        Ok(o) => String::from_utf8_lossy(&o.stdout).into_owned(),
        Err(_) => return 0.0,
    };

    for line in stdout.lines() {
        if line.contains("Cpu(s)") {
            let fields: Vec<&str> = line.split_whitespace().collect();
            let load = fields
                .get(1)
                .and_then(|f| f.parse::<f64>().ok())
                .unwrap_or(0.0)
                + fields
                    .get(3)
                    .and_then(|f| f.parse::<f64>().ok())
                    .unwrap_or(0.0);
            return load;
        }
    }
    0.0
}

const SFL_PROP_KEYS: [&str; 56] = [
    "debug.sf.early.app.duration",
    "debug.sf.earlyGl.app.duration",
    "debug.sf.late.app.duration",
    "debug.sf.early.sf.duration",
    "debug.sf.earlyGl.sf.duration",
    "debug.sf.late.sf.duration",
    "debug.sf.early_app_phase_offset_ns",
    "debug.sf.high_fps_early_app_phase_offset_ns",
    "debug.sf.high_fps_late_app_phase_offset_ns",
    "debug.sf.early_phase_offset_ns",
    "debug.sf.high_fps_early_phase_offset_ns",
    "debug.sf.high_fps_late_sf_phase_offset_ns",
    "debug.sf.phase_offset_threshold_for_next_vsync_ns",
    "debug.sf.enable_advanced_sf_phase_offset",
    "debug.sf.predict_hwc_composition_strategy",
    "debug.sf.use_phase_offsets_as_durations",
    "debug.sf.disable_hwc_vds",
    "debug.sf.show_refresh_rate_overlay_spinner",
    "debug.sf.show_refresh_rate_overlay_render_rate",
    "debug.sf.show_refresh_rate_overlay_in_middle",
    "debug.sf.kernel_idle_timer_update_overlay",
    "debug.sf.dump.enable",
    "debug.sf.dump.external",
    "debug.sf.dump.primary",
    "debug.sf.treat_170m_as_sRGB",
    "debug.sf.luma_sampling",
    "debug.sf.showupdates",
    "debug.sf.disable_client_composition_cache",
    "debug.sf.treble_testing_override",
    "debug.sf.enable_layer_caching",
    "debug.sf.enable_cached_set_render_scheduling",
    "debug.sf.layer_history_trace",
    "debug.sf.edge_extension_shader",
    "debug.sf.enable_egl_image_tracker",
    "debug.sf.layer_caching_highlight",
    "debug.sf.enable_hwc_vds",
    "debug.sf.vsp_trace",
    "debug.sf.enable_transaction_tracing",
    "debug.hwui.filter_test_overhead",
    "debug.hwui.show_layers_updates",
    "debug.hwui.capture_skp_enabled",
    "debug.hwui.trace_gpu_resources",
    "debug.hwui.skia_tracing_enabled",
    "debug.hwui.nv_profiling",
    "debug.hwui.skia_use_perfetto_track_events",
    "debug.hwui.show_dirty_regions",
    "debug.hwui.profile",
    "debug.hwui.overdraw",
    "debug.hwui.show_non_rect_clip",
    "debug.hwui.webview_overlays_enabled",
    "debug.hwui.skip_empty_damage",
    "debug.hwui.use_gpu_pixel_buffers",
    "debug.hwui.use_buffer_age",
    "debug.hwui.use_partial_updates",
    "debug.hwui.skip_eglmanager_telemetry",
    "debug.hwui.level",
];

pub fn apply_surfaceflinger(override_value: Option<&str>) -> bool {
    let enabled = override_value
        .and_then(parse_pref_flag)
        .unwrap_or_else(|| cfg().sfl);
    if !enabled {
        log_info("Restoring SurfaceFlinger Latency");
        return restore_prop_originals("sfl", &SFL_PROP_KEYS);
    }

    log_info("Applying SurfaceFlinger Latency");

    let refresh_rate = get_stable_refresh_rate();
    let frame_duration_ns = (1_000_000_000f64 / refresh_rate as f64).round() as i64;

    let cpu_load = get_cpu_load();
    let base_margin = 0.07f64;
    let margin_ratio = if cpu_load > 70.0 { base_margin + 0.01 } else { base_margin };
    let min_margin = (frame_duration_ns as f64 * margin_ratio).round() as i64;

    let (app_phase_ratio, sf_phase_ratio, app_duration_ratio, sf_duration_ratio) = match refresh_rate {
        r if r >= 120 => (0.68, 0.85, 0.58, 0.32),
        r if r >= 90 => (0.66, 0.82, 0.60, 0.30),
        r if r >= 75 => (0.64, 0.80, 0.62, 0.28),
        _ => (0.62, 0.75, 0.65, 0.25),
    };

    let app_phase_offset_ns = -(frame_duration_ns as f64 * app_phase_ratio).round() as i64;
    let sf_phase_offset_ns = -(frame_duration_ns as f64 * sf_phase_ratio).round() as i64;
    let mut app_duration = (frame_duration_ns as f64 * app_duration_ratio).round() as i64;
    let mut sf_duration = (frame_duration_ns as f64 * sf_duration_ratio).round() as i64;

    let app_end_time = app_phase_offset_ns + app_duration;
    let dead_time = -(app_end_time + sf_phase_offset_ns);

    if dead_time < min_margin {
        let adjustment = min_margin - dead_time;
        log_verbose(&format!(
            "Optimization: Adjusted app duration by -{}ns for dynamic margin",
            adjustment
        ));
        let new_app_duration = app_duration - adjustment;
        app_duration = if new_app_duration > 0 { new_app_duration } else { 0 };
    }

    let min_phase_duration = (frame_duration_ns as f64 * 0.12).round() as i64;
    if app_duration < min_phase_duration {
        app_duration = min_phase_duration;
    }
    if sf_duration < min_phase_duration {
        sf_duration = min_phase_duration;
    }

    let app_duration_str = app_duration.to_string();
    let sf_duration_str = sf_duration.to_string();
    let app_phase_str = app_phase_offset_ns.to_string();
    let sf_phase_str = sf_phase_offset_ns.to_string();

    let threshold_ratio = match refresh_rate {
        r if r >= 120 => 0.28,
        r if r >= 90 => 0.32,
        r if r >= 75 => 0.35,
        _ => 0.38,
    };

    let mut phase_offset_threshold_ns = (frame_duration_ns as f64 * threshold_ratio).round() as i64;
    let max_threshold = (frame_duration_ns as f64 * 0.45).round() as i64;
    let min_threshold = (frame_duration_ns as f64 * 0.22).round() as i64;

    if phase_offset_threshold_ns > max_threshold {
        phase_offset_threshold_ns = max_threshold;
    } else if phase_offset_threshold_ns < min_threshold {
        phase_offset_threshold_ns = min_threshold;
    }

    let threshold_str = phase_offset_threshold_ns.to_string();
    let props: Vec<(&'static str, String)> = vec![
        ("debug.sf.early.app.duration", app_duration_str.clone()),
        ("debug.sf.earlyGl.app.duration", app_duration_str.clone()),
        ("debug.sf.late.app.duration", app_duration_str.clone()),
        ("debug.sf.early.sf.duration", sf_duration_str.clone()),
        ("debug.sf.earlyGl.sf.duration", sf_duration_str.clone()),
        ("debug.sf.late.sf.duration", sf_duration_str.clone()),
        ("debug.sf.early_app_phase_offset_ns", app_phase_str.clone()),
        ("debug.sf.high_fps_early_app_phase_offset_ns", app_phase_str.clone()),
        ("debug.sf.high_fps_late_app_phase_offset_ns", app_phase_str.clone()),
        ("debug.sf.early_phase_offset_ns", sf_phase_str.clone()),
        ("debug.sf.high_fps_early_phase_offset_ns", sf_phase_str.clone()),
        ("debug.sf.high_fps_late_sf_phase_offset_ns", sf_phase_str.clone()),
        ("debug.sf.phase_offset_threshold_for_next_vsync_ns", threshold_str),
        ("debug.sf.enable_advanced_sf_phase_offset", "1".into()),
        ("debug.sf.predict_hwc_composition_strategy", "1".into()),
        ("debug.sf.use_phase_offsets_as_durations", "false".into()),
        ("debug.sf.disable_hwc_vds", "1".into()),
        ("debug.sf.show_refresh_rate_overlay_spinner", "0".into()),
        ("debug.sf.show_refresh_rate_overlay_render_rate", "0".into()),
        ("debug.sf.show_refresh_rate_overlay_in_middle", "0".into()),
        ("debug.sf.kernel_idle_timer_update_overlay", "0".into()),
        ("debug.sf.dump.enable", "0".into()),
        ("debug.sf.dump.external", "0".into()),
        ("debug.sf.dump.primary", "0".into()),
        ("debug.sf.treat_170m_as_sRGB", "0".into()),
        ("debug.sf.luma_sampling", "0".into()),
        ("debug.sf.showupdates", "0".into()),
        ("debug.sf.disable_client_composition_cache", "0".into()),
        ("debug.sf.treble_testing_override", "false".into()),
        ("debug.sf.enable_layer_caching", "false".into()),
        ("debug.sf.enable_cached_set_render_scheduling", "true".into()),
        ("debug.sf.layer_history_trace", "false".into()),
        ("debug.sf.edge_extension_shader", "false".into()),
        ("debug.sf.enable_egl_image_tracker", "false".into()),
        ("debug.sf.layer_caching_highlight", "false".into()),
        ("debug.sf.enable_hwc_vds", "false".into()),
        ("debug.sf.vsp_trace", "false".into()),
        ("debug.sf.enable_transaction_tracing", "false".into()),
        ("debug.hwui.filter_test_overhead", "false".into()),
        ("debug.hwui.show_layers_updates", "false".into()),
        ("debug.hwui.capture_skp_enabled", "false".into()),
        ("debug.hwui.trace_gpu_resources", "false".into()),
        ("debug.hwui.skia_tracing_enabled", "false".into()),
        ("debug.hwui.nv_profiling", "false".into()),
        ("debug.hwui.skia_use_perfetto_track_events", "false".into()),
        ("debug.hwui.show_dirty_regions", "false".into()),
        ("debug.hwui.profile", "false".into()),
        ("debug.hwui.overdraw", "false".into()),
        ("debug.hwui.show_non_rect_clip", "hide".into()),
        ("debug.hwui.webview_overlays_enabled", "false".into()),
        ("debug.hwui.skip_empty_damage", "true".into()),
        ("debug.hwui.use_gpu_pixel_buffers", "true".into()),
        ("debug.hwui.use_buffer_age", "true".into()),
        ("debug.hwui.use_partial_updates", "true".into()),
        ("debug.hwui.skip_eglmanager_telemetry", "true".into()),
        ("debug.hwui.level", "0".into()),
    ];

    let keys: Vec<&str> = props.iter().map(|(key, _)| *key).collect();
    save_prop_originals("sfl", &keys);
    let mut failed = 0usize;
    for (key, value) in &props {
        if !apply_prop(key, value) {
            failed += 1;
        }
    }
    if failed > 0 {
        log_warn(&format!(
            "sfl: {} of {} SurfaceFlinger properties were not applied",
            failed,
            props.len()
        ));
    }
    failed == 0
}

fn find_thermal_init_services() -> Vec<String> {
    let mut services = Vec::new();
    for dir in ["/system/etc/init", "/vendor/etc/init", "/odm/etc/init"] {
        if let Ok(read_dir) = std::fs::read_dir(dir) {
            for entry in read_dir.flatten() {
                if let Ok(content) = std::fs::read_to_string(entry.path()) {
                    for line in content.lines() {
                        let trimmed = line.trim_start();
                        if trimmed.starts_with("service") && line.contains("thermal") {
                            if let Some(name) = trimmed.split_whitespace().nth(1) {
                                services.push(name.to_string());
                            }
                        }
                    }
                }
            }
        }
    }
    services
}

fn thermal_prop_matches(key: &str) -> bool {
    key.contains("init.svc.thermal")
        || key.contains("thermal-cutoff")
        || (key.contains("ro.vendor.") && key.contains("thermal"))
        || key.contains("debug.thermal")
        || (key.contains("debug_pid") && key.contains("thermal"))
        || (key.contains("boottime") && key.contains("thermal"))
        || (key.contains("thermal") && key.contains("running"))
}

fn apply_disable_thermal() {
    log_info("Disabling Thermal Engine");

    let _ = Command::new("pkill")
        .args(["-9", "-f", "thermald|thermal-engine|mtk_thermal|mi_thermald"])
        .status();

    let _ = Command::new("stop")
        .arg("vendor.thermal-hal-2-0.mtk")
        .status();

    for svc in find_thermal_init_services() {
        let _ = Command::new("stop").arg(&svc).status();
    }

    // Prohibit Xiaomi mi_thermald from capping CPU frequencies via thermal_message
    let cpu_limits = "/sys/devices/virtual/thermal/thermal_message/cpu_limits";
    if std::path::Path::new(cpu_limits).exists() {
        if let Ok(paths) = glob::glob("/sys/devices/system/cpu/cpu[0-9]*") {
            for path in paths.flatten() {
                if let Some(cpu_name) = path.file_name().and_then(|n| n.to_str()) {
                    let max_path = path.join("cpufreq/cpuinfo_max_freq");
                    if let Ok(raw) = std::fs::read_to_string(&max_path) {
                        if let Ok(freq) = raw.trim().parse::<u64>() {
                            if freq > 0 {
                                write_val(&format!("{} {}", cpu_name, freq), cpu_limits, true);
                            }
                        }
                    }
                }
            }
        }
    }

    if let Ok(output) = Command::new("getprop").output() {
        let stdout = String::from_utf8_lossy(&output.stdout);
        for line in stdout.lines() {
            if let Some(key) = bracket_key(line) {
                if thermal_prop_matches(&key) {
                    resetprop(&key, "suspended");
                }
            }
        }
    }

    if let Ok(paths) = glob::glob("/sys/class/thermal/thermal_zone*/mode") {
        for path in paths.flatten() {
            if let Some(p_str) = path.to_str() {
                write_val("disabled", p_str, false);
            }
        }
    }

    if let Ok(paths) = glob::glob("/sys/class/thermal/thermal_zone*/policy") {
        for path in paths.flatten() {
            if let Some(p_str) = path.to_str() {
                write_val("userspace", p_str, false);
            }
        }
    }

    chmod_glob("/sys/devices/virtual/thermal/thermal_zone*/temp", 0o000);
    chmod_glob("/sys/devices/virtual/thermal/thermal_zone*/trip_point_*", 0o000);

    // Qualcomm / Snapdragon msm_thermal & KGSL thermal throttling
    write_val("0", "/sys/module/msm_thermal/core_control/enabled", true);
    write_val("N", "/sys/module/msm_thermal/parameters/enabled", true);
    write_val("0", "/sys/class/kgsl/kgsl-3d0/thermal_pwrlevel", true);
    write_val("0", "/sys/class/kgsl/kgsl-3d0/throttling", true);

    if let Ok(content) = std::fs::read_to_string("/proc/ppm/policy_status") {
        for line in content.lines() {
            if line.contains("FORCE_LIMIT") || line.contains("PWR_THRO") || line.contains("THERMAL") {
                if let Some(idx) = bracket_key(line) {
                    write_val(&format!("{} 0", idx), "/proc/ppm/policy_status", true);
                }
            }
        }
    }

    // MediaTek GPU thermal limit tables (gpufreqv2 & legacy gpufreq)
    let gpufreqv2_limit = "/proc/gpufreqv2/limit_table";
    if std::path::Path::new(gpufreqv2_limit).exists() {
        for i in 0..=10 {
            write_val(&format!("{} 0 0", i), gpufreqv2_limit, true);
        }
        write_val("1 1 1", gpufreqv2_limit, true);
        write_val("3 1 1", gpufreqv2_limit, true);
    }

    let gpufreq_limit_table = "/proc/gpufreq/gpufreq_limit_table";
    if std::path::Path::new(gpufreq_limit_table).exists() {
        for i in 0..=8 {
            write_val(&format!("{} 0 0", i), gpufreq_limit_table, true);
        }
        write_val("1 1 1", gpufreq_limit_table, true);
    }

    let gpu_limit = "/proc/gpufreq/gpufreq_power_limited";
    if std::path::Path::new(gpu_limit).exists() {
        for key in [
            "ignore_batt_oc",
            "ignore_batt_percent",
            "ignore_low_batt",
            "ignore_thermal_protect",
            "ignore_pbm_limited",
        ] {
            write_val(&format!("{} 1", key), gpu_limit, true);
        }
    }

    // MediaTek FPSGO thermal, EARA thermal & WMT TX throttling
    write_val("0", "/sys/kernel/fpsgo/fbt/thrm_enable", true);
    write_val("300000", "/sys/kernel/fpsgo/fbt/thrm_temp_th", true);
    write_val("-1", "/sys/kernel/fpsgo/fbt/thrm_limit_cpu", true);
    write_val("-1", "/sys/kernel/fpsgo/fbt/thrm_sub_cpu", true);
    write_val("0", "/sys/kernel/eara_thermal/enable", true);
    write_val("0", "/proc/wmt_tm/tx_thro", true);
    write_val("-1", "/proc/wmt_tm/tx_thro_limit", true);

    let _ = Command::new("cmd")
        .args(["thermalservice", "override-status", "0"])
        .status();

    write_val("stop 1", "/proc/mtk_batoc_throttling/battery_oc_protect_stop", true);

    log_verbose("Thermal is disabled");
}

fn bracket_key(line: &str) -> Option<String> {
    let start = line.find('[')?;
    let rest = &line[start + 1..];
    let end = rest.find(']')?;
    Some(rest[..end].to_string())
}

fn truncate_tracing_files(dir: &std::path::Path) {
    let Ok(read_dir) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in read_dir.flatten() {
        let path = entry.path();
        if path.is_dir() {
            truncate_tracing_files(&path);
        } else if path.file_name().and_then(|n| n.to_str()) == Some("trace") {
            let _ = std::fs::write(&path, "");
        }
    }
}

const TRACE_MARKER: &str = "/data/adb/.config/AZenith/.trace_disabled";

fn apply_disable_trace() -> bool {
    log_info("Applying disable trace");

    if !write_marker(TRACE_MARKER, "1\n") {
        log_warn("Tracing options applied but restore marker could not be saved");
    }
    truncate_tracing_files(std::path::Path::new("/sys/kernel/tracing"));

    write_val("0", "/sys/kernel/tracing/options/overwrite", true);
    write_val("0", "/sys/kernel/tracing/options/record-tgids", true);

    let trace_cmds: Vec<&[&str]> = vec![
        &["accessibility", "stop-trace"],
        &["input_method", "tracing", "stop"],
        &["window", "tracing", "stop"],
        &["window", "tracing", "size", "0"],
        &["migard", "dump-trace", "false"],
        &["migard", "start-trace", "false"],
        &["migard", "stop-trace", "true"],
        &["migard", "trace-buffer-size", "0"],
    ];

    for args in &trace_cmds {
        cmd_split(args);
    }
    true
}

/// Restores the tracing kernel options this feature quieted, but only when the
/// marker shows it actually applied them before.
fn restore_trace() -> bool {
    if !std::path::Path::new(TRACE_MARKER).exists() {
        return true;
    }
    log_info("Restoring tracing options");
    let mut ok = true;
    for option in ["overwrite", "record-tgids"] {
        for root in ["/sys/kernel/tracing", "/sys/kernel/debug/tracing"] {
            let node = format!("{}/options/{}", root, option);
            if std::path::Path::new(&node).exists() && !write_val("1", &node, true) {
                ok = false;
            }
        }
    }
    if ok {
        let _ = std::fs::remove_file(TRACE_MARKER);
    } else {
        log_warn("Tracing options could not be fully restored; keeping restore marker");
    }
    ok
}

fn apply_logd(kill_logd: bool) {
    if kill_logd {
        log_info("Applying Kill Logd");
        for logger in &LIST_LOGGER {
            let _ = Command::new("stop")
                .arg(logger)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
    } else {
        for logger in &LIST_LOGGER {
            let _ = Command::new("start")
                .arg(logger)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
    }
}

const AUDITD_MARKER: &str = "/data/adb/.config/AZenith/.auditd_disabled";
const PRINTK_SAVED: &str = "/data/adb/.config/AZenith/.printk_restore";
const KERNEL_PRINTK: &str = "/proc/sys/kernel/printk";
const KERNEL_DMESG_RESTRICT: &str = "/proc/sys/kernel/dmesg_restrict";
const PRINTK_RESTORE_FALLBACK: &str = "7 4 1 7";
const DMESG_RESTORE_FALLBACK: &str = "0";

/// Reads a `/proc/sys` control and normalizes its internal whitespace so the
/// four printk levels always render as `7 4 1 7`.
fn read_sysctl(path: &str) -> String {
    std::fs::read_to_string(path)
        .map(|raw| raw.split_whitespace().collect::<Vec<_>>().join(" "))
        .unwrap_or_default()
}

/// Writes a `/proc/sys` control, reporting the real error instead of claiming
/// success when the kernel or SELinux rejects the write.
fn write_sysctl(path: &str, value: &str) -> bool {
    match std::fs::write(path, format!("{value}\n")) {
        Ok(()) => true,
        Err(err) => {
            log_warn(&format!("Could not write {path}='{value}': {err}"));
            false
        }
    }
}

fn write_marker(path: &str, contents: &str) -> bool {
    if let Some(parent) = std::path::Path::new(path).parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    match std::fs::write(path, contents) {
        Ok(()) => true,
        Err(err) => {
            log_warn(&format!("Could not write state file {path}: {err}"));
            false
        }
    }
}

/// Runs `auditctl` with the given arguments. `None` means the binary is not
/// available on this ROM, which is reported honestly and never treated as
/// success.
fn run_auditctl(args: &[&str]) -> Option<bool> {
    match Command::new("auditctl")
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
    {
        Ok(status) => Some(status.success()),
        Err(_) => None,
    }
}

/// Disable auditd and kernel auditing when `disabled` is true; otherwise
/// restore only if this feature stopped them before (`.auditd_disabled`).
///
/// Safety: never touches logd, tracing, printk, dmesg or thermal nodes. On
/// ROMs without `auditctl` the kernel audit state is left unchanged and the
/// limitation is logged. `auditctl -e 2` (locked) failures keep the restore
/// marker so the next attempt can retry instead of pretending it worked.
fn apply_auditd(disabled: bool) -> bool {
    if disabled {
        let state = getprop_trim("init.svc.auditd");
        if matches!(state.as_str(), "running" | "restarting") {
            let _ = Command::new("stop")
                .arg("auditd")
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
        match run_auditctl(&["-e", "0"]) {
            Some(true) => {
                log_info(&format!(
                    "auditd disabled (service='{}', auditctl -e 0 applied)",
                    if state.is_empty() { "none" } else { state.as_str() }
                ));
            }
            Some(false) => log_warn("auditctl -e 0 failed; kernel auditing may still be active"),
            None => log_info("auditctl not available; kernel auditing state left unchanged"),
        }
        if !write_marker(AUDITD_MARKER, "1\n") {
            log_warn("auditd will be stopped but may return after reboot (marker not saved)");
        }
        return true;
    }

    if !std::path::Path::new(AUDITD_MARKER).exists() {
        return true;
    }
    let state = getprop_trim("init.svc.auditd");
    let restored = match run_auditctl(&["-e", "1"]) {
        Some(true) => {
            log_info("Kernel auditing re-enabled (auditctl -e 1)");
            true
        }
        Some(false) => {
            log_warn("auditctl -e 1 failed; keeping restore marker for the next attempt");
            false
        }
        None => {
            log_info("auditctl not available; kernel auditing state left unchanged");
            true
        }
    };
    if !state.is_empty() && !matches!(state.as_str(), "running" | "restarting") {
        let _ = Command::new("start")
            .arg("auditd")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        log_info(&format!("auditd service restarted (previous state='{state}')"));
    }
    if restored {
        let _ = std::fs::remove_file(AUDITD_MARKER);
    }
    restored
}

/// Quiet kernel console printk (`0 0 0 0`) and restrict dmesg to root (`1`)
/// when `disabled` is true. The previous printk/dmesg values are saved in
/// `.printk_restore` before the first overwrite, so turning the option off
/// restores what this device actually used instead of guessing.
///
/// Safety: only `/proc/sys/kernel/printk` and `dmesg_restrict` are written.
/// Thermal, logd, tracing and auditd are never touched here.
fn apply_printk(disabled: bool) -> bool {
    if disabled {
        if !std::path::Path::new(PRINTK_SAVED).exists() {
            let current_printk = read_sysctl(KERNEL_PRINTK);
            let current_dmesg = read_sysctl(KERNEL_DMESG_RESTRICT);
            let saved_printk = if current_printk.is_empty() {
                PRINTK_RESTORE_FALLBACK
            } else {
                current_printk.as_str()
            };
            let saved_dmesg = if current_dmesg.is_empty() {
                DMESG_RESTORE_FALLBACK
            } else {
                current_dmesg.as_str()
            };
            if !write_marker(PRINTK_SAVED, &format!("{saved_printk}\n{saved_dmesg}\n")) {
                log_warn("Previous printk/dmesg values could not be saved");
            }
        }
        let printk_ok = write_sysctl(KERNEL_PRINTK, "0 0 0 0");
        let dmesg_ok = write_sysctl(KERNEL_DMESG_RESTRICT, "1");
        if printk_ok && dmesg_ok {
            log_info("Kernel printk quieted (0 0 0 0) and dmesg restricted to root");
        } else {
            log_warn(&format!(
                "Kernel printk/dmesg only partially applied (printk={} dmesg_restrict={})",
                printk_ok, dmesg_ok
            ));
        }
        return printk_ok && dmesg_ok;
    }

    if !std::path::Path::new(PRINTK_SAVED).exists() {
        return true;
    }
    let saved = std::fs::read_to_string(PRINTK_SAVED).unwrap_or_default();
    let mut lines = saved.lines().map(str::trim).filter(|line| !line.is_empty());
    let printk = lines.next().unwrap_or(PRINTK_RESTORE_FALLBACK);
    let dmesg = lines.next().unwrap_or(DMESG_RESTORE_FALLBACK);
    let printk_ok = write_sysctl(KERNEL_PRINTK, printk);
    let dmesg_ok = write_sysctl(KERNEL_DMESG_RESTRICT, dmesg);
    if printk_ok && dmesg_ok {
        let _ = std::fs::remove_file(PRINTK_SAVED);
        log_info(&format!(
            "Kernel printk/dmesg restored (printk='{printk}' dmesg_restrict='{dmesg}')"
        ));
        true
    } else {
        log_warn("Kernel printk/dmesg restore failed; keeping restore state for the next attempt");
        false
    }
}

/// Applies every runtime Logging & Debug option: logcat buffer/verbosity,
/// system log services, tracing disable, auditd and kernel printk/dmesg.
/// Called from the Logging & Debug controls and from boot (`prefsettings`).
pub fn apply_log_tuning() -> bool {
    let c = cfg();
    let mut ok = apply_logcat_tuning();
    apply_logd(c.kill_logd);
    let trace_ok = if c.disable_trace {
        apply_disable_trace()
    } else {
        restore_trace()
    };
    if !trace_ok {
        ok = false;
    }
    if !apply_auditd(c.disable_auditd) {
        ok = false;
    }
    if !apply_printk(c.disable_printk) {
        ok = false;
    }
    ok
}

fn getprop_trim(key: &str) -> String {
    Command::new("getprop")
        .arg(key)
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default()
}

fn prop_eq(a: &str, b: &str) -> bool {
    a.trim().eq_ignore_ascii_case(b.trim())
}

/// `logcat -G` size argument for a canonical buffer label.
fn logcat_buffer_size_arg(label: &str) -> Option<&'static str> {
    match label {
        "64 KB" => Some("64K"),
        "256 KB" => Some("256K"),
        "1 MB" => Some("1M"),
        "4 MB" => Some("4M"),
        _ => None,
    }
}

/// Global `persist.log.tag` value for a canonical verbosity label. Empty
/// means "unset / platform default".
fn logcat_verbosity_tag(label: &str) -> &'static str {
    match label {
        "Warnings" => "W",
        "Errors" => "E",
        "Silent" => "S",
        _ => "",
    }
}

/// Rewrites one persistent property only when its value differs, using plain
/// `resetprop` (or `resetprop --delete` for an empty target).
fn sync_persist_prop(key: &str, desired: &str, current: &str) -> bool {
    if prop_eq(current, desired) {
        return false;
    }
    crate::utils::props::resetprop(key, desired);
    true
}

fn reinit_logd() -> bool {
    // `ctl.start` is handled by init; setting it through bionic is the same
    // write `setprop ctl.start logd-reinit` performs.
    crate::android_ffi::prop_set("ctl.start", "logd-reinit")
}

/// Applies the Logcat ring-buffer size and global verbosity choices.
///
/// Safety: `kill_logd` means logging is intentionally disabled, so only the
/// persistent properties are written and no `logcat`/init runtime command is
/// run. When logd is not running, runtime commands are skipped as well.
/// Tracing, auditd, printk, dmesg and thermal nodes are never touched here.
pub fn apply_logcat_tuning() -> bool {
    let c = cfg();

    let buffer_arg = logcat_buffer_size_arg(&c.logcat_buffer);
    let desired_size = buffer_arg.unwrap_or("");
    let current_size = getprop_trim("persist.logd.size");
    let size_changed = sync_persist_prop("persist.logd.size", desired_size, &current_size);

    let desired_tag = logcat_verbosity_tag(&c.logcat_verbosity);
    let current_tag = getprop_trim("persist.log.tag");
    let verbosity_changed = sync_persist_prop("persist.log.tag", desired_tag, &current_tag);

    // Verify what actually stuck on the property service before touching the
    // running logd.
    let applied_size = getprop_trim("persist.logd.size");
    let applied_tag = getprop_trim("persist.log.tag");
    let size_ok = prop_eq(&applied_size, desired_size);
    let verbosity_ok = prop_eq(&applied_tag, desired_tag);
    if !size_ok {
        log_warn(&format!(
            "Logcat buffer property not applied: wanted '{}' got '{}'",
            if desired_size.is_empty() { "<unset>" } else { desired_size },
            if applied_size.is_empty() { "<unset>" } else { applied_size.as_str() }
        ));
    }
    if !verbosity_ok {
        log_warn(&format!(
            "Logcat verbosity property not applied: wanted '{}' got '{}'",
            if desired_tag.is_empty() { "<unset>" } else { desired_tag },
            if applied_tag.is_empty() { "<unset>" } else { applied_tag.as_str() }
        ));
    }

    if c.kill_logd {
        if size_changed || verbosity_changed {
            log_info(&format!(
                "Logcat tuning saved (buffer='{}' verbosity='{}'); runtime skipped because system logging is disabled",
                c.logcat_buffer, c.logcat_verbosity
            ));
        }
        return size_ok && verbosity_ok;
    }

    if getprop_trim("init.svc.logd") != "running" {
        if size_changed || verbosity_changed {
            log_info(&format!(
                "Logcat tuning saved (buffer='{}' verbosity='{}'); logd is not running",
                c.logcat_buffer, c.logcat_verbosity
            ));
        }
        return size_ok && verbosity_ok;
    }

    // Only touch the running logd when the persisted buffer choice actually
    // changed and was verified. Removing an override ("Default") restores the
    // platform default on reinit; an explicit size is also pushed through
    // logcat -G so it takes effect immediately.
    if size_changed && size_ok {
        let mut parts: Vec<String> = Vec::new();
        if let Some(arg) = buffer_arg {
            let status = Command::new("logcat")
                .args(["-b", "all", "-G", arg])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            match status {
                Ok(s) if s.success() => parts.push(format!("logcat -G {}", arg)),
                Ok(s) => log_warn(&format!(
                    "logcat -b all -G {} failed exit={}",
                    arg,
                    s.code().unwrap_or(-1)
                )),
                Err(e) => log_warn(&format!("logcat -b all -G {} unavailable: {}", arg, e)),
            }
        }
        if reinit_logd() {
            parts.push("logd-reinit triggered".to_string());
        } else {
            log_warn("logd-reinit trigger failed");
        }
        log_info(&format!(
            "Logcat buffer applied: '{}' ({})",
            c.logcat_buffer,
            if parts.is_empty() { "persist property only".to_string() } else { parts.join(", ") }
        ));
    }

    if verbosity_changed && verbosity_ok {
        log_info(&format!(
            "Logcat verbosity applied: '{}' (persist.log.tag='{}')",
            c.logcat_verbosity,
            if desired_tag.is_empty() { "<unset>" } else { desired_tag }
        ));
    }
    size_ok && verbosity_ok
}

fn parse_pref_flag(raw: &str) -> Option<bool> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "on" | "yes" => Some(true),
        "0" | "false" | "off" | "no" => Some(false),
        _ => None,
    }
}

/// SurfaceFlinger composition/render pipeline tuning. `apply_surfaceflinger`
/// owns the phase-offset (latency) keys, so this only touches keys it does not
/// write. Safe to call on every boot and on toggle.
pub fn apply_sf_image(override_value: Option<&str>) -> bool {
    let enabled = override_value
        .and_then(parse_pref_flag)
        .unwrap_or_else(|| cfg().sf_image);
    let sf_running = Command::new("getprop")
        .arg("init.svc.surfaceflinger")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim() == "running")
        .unwrap_or(false);
    if !sf_running {
        if enabled {
            log_info("SurfaceFlinger is not running, skipping image pipeline");
            return false;
        }
        return true;
    }

    log_info(if enabled {
        "Applying SurfaceFlinger Image Pipeline"
    } else {
        "Restoring SurfaceFlinger Image Pipeline"
    });

    // Opt-in: unsynchronized buffer latching lowers present latency at the
    // cost of a small tearing risk in rare cases.
    let latch = if enabled { "1" } else { "0" };
    let mut ok = true;
    for (key, value) in [
        ("debug.sf.latch_unsignaled", latch),
        ("debug.sf.auto_latch_unsignaled", latch),
        // Re-assert the stock GPU-composition backpressure and hint manager so
        // a previous experiment cannot leak into the next boot.
        ("debug.sf.enable_gl_backpressure", "1"),
        ("debug.hwui.use_hint_manager", "true"),
    ] {
        if !apply_prop(key, value) {
            ok = false;
        }
    }
    ok
}

/// Transsion/MediaTek high touch polling rate. The knob is a Settings row, not
/// a sysfs node, so guard on the row existing and only write on change.
pub fn apply_touch_rate(override_value: Option<&str>) -> bool {
    let enabled = override_value
        .and_then(parse_pref_flag)
        .unwrap_or_else(|| cfg().touch_rate);
    let current = match Command::new("settings")
        .args(["get", "system", "high_touch_polling_rate_enable"])
        .output()
    {
        Ok(out) => String::from_utf8_lossy(&out.stdout).trim().to_string(),
        Err(_) => {
            if enabled {
                log_info("High touch polling rate is not available on this device");
                return false;
            }
            return true;
        }
    };

    // `null` means the ROM never defined the row; leave the device alone.
    if current.is_empty() || current == "null" {
        if enabled {
            log_info("High touch polling rate is not available on this device");
            return false;
        }
        return true;
    }

    let target = if enabled { "1" } else { "0" };
    if current == target {
        return true;
    }

    log_info(if enabled {
        "Applying high touch polling rate"
    } else {
        "Restoring high touch polling rate"
    });
    let put_ok = Command::new("settings")
        .args(["put", "system", "high_touch_polling_rate_enable", target])
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if !put_ok {
        log_warn("High touch polling rate settings put failed");
        return false;
    }
    let readback = Command::new("settings")
        .args(["get", "system", "high_touch_polling_rate_enable"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();
    if readback != target {
        log_warn(&format!(
            "High touch polling rate readback mismatch: wanted '{}' got '{}'",
            target, readback
        ));
        return false;
    }
    true
}

pub fn prefsettings() -> bool {
    let c = cfg();
    let mut ok = true;

    if c.justintime {
        apply_jit();
    }

    if !apply_schedtunes(None) {
        ok = false;
    }
    if !apply_walt(None) {
        ok = false;
    }
    if !apply_fpsged(None) {
        ok = false;
    }
    if !apply_mali_sched(None) {
        ok = false;
    }
    if !apply_surfaceflinger(None) {
        ok = false;
    }
    if !apply_sf_image(None) {
        ok = false;
    }
    if !apply_touch_rate(None) {
        ok = false;
    }

    if c.disable_thermal && !c.external_thermal {
        apply_disable_thermal();
    }

    // While the game memory preset is active it owns KSM (paused); otherwise
    // KSM follows the configured switch, including restoring it to off.
    if !c.gaming_memory {
        let want = if c.ksm { "1" } else { "0" };
        if !crate::utility::set_ksm(want) {
            ok = false;
        }
    }

    // Restore the GED default when disabled; the helper reports false only
    // when an enable was requested and the node is missing or unwritable. A
    // session override for the running game wins over the global toggle.
    if !crate::utility::set_ged_aniso(if crate::utils::effective_ged_aniso() { "1" } else { "0" })
    {
        ok = false;
    }

    if !apply_log_tuning() {
        ok = false;
    }

    ok
}