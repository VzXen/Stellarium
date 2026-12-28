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

//! Utility commands merged from `binutils` (`sys.azenith-utilityconf`).

use crate::utils::logging::{log_debug, log_error, log_info, log_warn};
use crate::utils::{
    MY_PATH, apply_sustained_cpu_cap, applyfreqgame, cfg, chmod, cpu_capped_freq,
    cpu_global_max_freq, effective_flag, effective_ged_aniso, effective_sustained_gaming,
    get_curprofile, get_litemode, getprop, hide_val, hide_write_multi, setprop, systemv,
    unshield_cpu_freq_nodes, which_midfreq, write_unlock,
};
use glob::glob;
use std::fs;
use std::path::Path;
use std::process::Command;
use std::thread;
use std::time::Duration;

fn execute_command(command: &str) -> Option<String> {
    match Command::new("/system/bin/sh")
        .arg("-c")
        .arg(command)
        .env("PATH", MY_PATH)
        .output()
    {
        Ok(output) if output.status.success() => {
            Some(String::from_utf8_lossy(&output.stdout).trim().to_string())
        }
        Ok(output) => {
            log_warn("shell", &format!("command failed command={} status={}", command, output.status));
            None
        }
        Err(e) => {
            log_error("shell", &format!("execute_command failed command={} err={}", command, e));
            None
        }
    }
}

pub fn setsgov(gov: &str) {
    match glob("/sys/devices/system/cpu/cpu*/cpufreq/scaling_governor") {
        Ok(paths) => {
            let mut applied = false;
            for path in paths.flatten() {
                if let Some(p_str) = path.to_str() {
                    chmod(p_str, 0o644);
                    if let Err(e) = fs::write(p_str, gov) {
                        log_error("cpu", &format!("governor write failed path={} err={}", p_str, e));
                    } else {
                        applied = true;
                    }
                    chmod(p_str, 0o444);
                }
            }
            if applied {
                log_info("cpu", &format!("governor applied gov={}", gov));
            } else {
                log_warn("cpu", &format!("governor not applied gov={} reason=no_paths", gov));
            }
        }
        Err(e) => log_error("cpu", &format!("governor glob failed err={}", e)),
    }
}

pub fn sets_io(scheduler: &str) {
    let mut applied = false;
    for block in &["sda", "sdb", "sdc", "mmcblk0", "mmcblk1"] {
        let path = format!("/sys/block/{}/queue/scheduler", block);
        if Path::new(&path).exists() {
            chmod(&path, 0o644);
            if let Err(e) = fs::write(&path, scheduler) {
                log_error("io", &format!("scheduler write failed path={} err={}", path, e));
            } else {
                applied = true;
            }
            chmod(&path, 0o444);
        }
    }
    if applied {
        log_info("io", &format!("scheduler applied sched={}", scheduler));
    } else {
        log_warn("io", &format!("scheduler not applied sched={} reason=no_paths", scheduler));
    }
}

pub fn sets_mali_gov(gov: &str) {
    match glob("/sys/class/devfreq/*.mali/governor") {
        Ok(paths) => {
            let mut applied = false;
            for path in paths.flatten() {
                if let Some(p_str) = path.to_str() {
                    chmod(p_str, 0o644);
                    if let Err(e) = fs::write(p_str, gov) {
                        log_error("gpu", &format!("mali governor write failed path={} err={}", p_str, e));
                    } else {
                        applied = true;
                    }
                    chmod(p_str, 0o444);
                }
            }
            if applied {
                log_info("gpu", &format!("mali governor applied gov={}", gov));
            } else {
                log_warn("gpu", "mali governor not applied reason=no_paths");
            }
        }
        Err(e) => log_error("gpu", &format!("mali governor glob failed err={}", e)),
    }
}

pub fn setthermalcore(state: &str) -> bool {
    if state == "1" {
        if systemv("sys.azenith-rianixiathermalcore &") != 0 {
            log_error("thermal", "spawn failed");
            return false;
        }
        thread::sleep(Duration::from_secs(1));

        if let Some(pid) = execute_command("pgrep -f sys.azenith-rianixiathermalcore") {
            if !pid.is_empty() {
                log_info("thermal", &format!("started pid={}", pid));
                return true;
            }
            log_warn("thermal", "started but pid not found");
            return false;
        }
        log_error("thermal", "pgrep failed");
        false
    } else if systemv("pkill -9 -f sys.azenith-rianixiathermalcore") != 0 {
        // `pkill` also exits non-zero when no matching process is running, so
        // confirm with pgrep whether ThermalCore is really still alive.
        let still_running = execute_command("pgrep -f sys.azenith-rianixiathermalcore")
            .map(|pid| !pid.is_empty())
            .unwrap_or(false);
        if still_running {
            log_error("thermal", "stop failed");
            false
        } else {
            log_info("thermal", "stopped (no running process)");
            true
        }
    } else {
        log_info("thermal", "stopped");
        true
    }
}

pub fn fstrim() {
    if cfg().fstrim {
        fstrim_now();
    }
}

/// Trim unused blocks immediately, ignoring the persisted toggle. Used by the
/// manager's "Trim now" action.
pub fn fstrim_now() {
    log_debug("fstrim", "trying native framework");

    let mut status = systemv("vdc fstrim dotrim");

    if status != 0 {
        log_debug("fstrim", "native failed, retrying via sm");
        status = systemv("sm fstrim");
    }

    if status == 0 {
        log_info("fstrim", "trimmed unused blocks");
    } else {
        log_error("fstrim", &format!("all trim commands failed status={}", status));
    }
}

pub fn enable_dnd() {
    if systemv("cmd notification set_dnd priority") == 0 {
        log_info("dnd", "enabled");
    } else {
        log_error("dnd", "enable failed");
    }
}

pub fn disable_dnd() {
    if systemv("cmd notification set_dnd off") == 0 {
        log_info("dnd", "disabled");
    } else {
        log_error("dnd", "disable failed");
    }
}

pub fn setrefreshrates(rate: &str) {
    let target_fps = rate.parse::<i32>().unwrap_or(60);

    let status = systemv(&format!(
        "am broadcast -a zx.azenith.SET_FPS -n zx.azenith/.RefreshRateReceiver --ei fps {}",
        target_fps
    ));

    if status == 0 {
        log_info("refresh", &format!("applied fps={}", target_fps));
    } else {
        log_warn("refresh", "receiver did not report success");
    }
}

/// PIDs whose executable name (argv[0] basename) equals `name`.
fn service_pids(name: &str) -> Vec<u32> {
    let mut pids = Vec::new();
    let Ok(entries) = fs::read_dir("/proc") else {
        return pids;
    };
    for entry in entries.flatten() {
        let Some(pid) = entry
            .file_name()
            .to_str()
            .and_then(|value| value.parse::<u32>().ok())
        else {
            continue;
        };
        if pid <= 1 {
            continue;
        }
        let Ok(cmdline) = fs::read(entry.path().join("cmdline")) else {
            continue;
        };
        let first = cmdline.split(|byte| *byte == 0).next().unwrap_or(&[]);
        let argv0 = String::from_utf8_lossy(first);
        let base = argv0.rsplit('/').next().unwrap_or("");
        if base == name {
            pids.push(pid);
        }
    }
    pids.sort_unstable();
    pids
}

fn is_azenith_watchdog(pid: u32) -> bool {
    if pid <= 1 {
        return false;
    }
    std::fs::read(format!("/proc/{pid}/cmdline"))
        .map(|raw| {
            let cmd = String::from_utf8_lossy(&raw).replace('\0', " ");
            cmd.contains("AZenith") && cmd.contains("service.sh")
        })
        .unwrap_or(false)
}

/// Stop every AZenith daemon and start a fresh service instance.
///
/// The old implementation used `pkill -9 -f <name>` from a shell whose own
/// argv contained `<name>`, so the killing shell matched itself and died
/// before `service.sh` could run; a plain `service.sh &` could then also be
/// reaped with the `su` session that launched it. The restart now:
///   1. brackets the first pattern letter (`[s]ys...`) so `pkill -f` never
///      matches the shell running it,
///   2. waits for the old daemons to disappear,
///   3. starts `service.sh` in its own session with stdio detached, and
///   4. verifies a fresh PID reports `running` before claiming success.
pub fn restartservice() -> bool {
    let script = "/data/adb/modules/AZenith/service.sh";
    if !Path::new(script).exists() {
        log_error("daemon", &format!("service script missing path={script}"));
        return false;
    }
    // Stop the service.sh watchdog first so it cannot respawn the daemon
    // while the restart is in progress, and treat a manual restart as fresh.
    let watchdog_pid_path = "/data/adb/.config/AZenith/.watchdog.pid";
    if let Ok(raw) = std::fs::read_to_string(watchdog_pid_path) {
        if let Ok(pid) = raw.trim().parse::<i32>() {
            if pid > 1 && pid != std::process::id() as i32 && is_azenith_watchdog(pid as u32) {
                let _ = systemv(&format!("kill -9 {pid} 2>/dev/null"));
            }
        }
    }
    let _ = std::fs::remove_file(watchdog_pid_path);
    let _ = std::fs::remove_file("/data/adb/.config/AZenith/.startup_attempts");

    let old_pids = service_pids("sys.azenith-service");

    for target in [
        "sys.azenith-rianixiathermalcore",
        "sys.azenith-service",
        "sys.azenith-appmonitoring",
        "sys.azenith-fpsclient",
    ] {
        let pattern = format!("[{}]{}", &target[..1], &target[1..]);
        let _ = systemv(&format!("pkill -9 -f '{pattern}' 2>/dev/null"));
    }

    for _ in 0..30 {
        if service_pids("sys.azenith-service").is_empty()
            && service_pids("sys.azenith-appmonitoring").is_empty()
        {
            break;
        }
        thread::sleep(Duration::from_millis(100));
    }

    setprop("sys.azenith.state", "stopped");
    setprop("sys.azenith.service", "");

    // `setsid` gives service.sh its own session and process group so it no
    // longer dies when the caller's su/CLI session ends. If setsid is absent,
    // ignore SIGHUP in the background subshell and detach stdio instead.
    let launch = systemv(&format!(
        "if command -v setsid >/dev/null 2>&1; then \
         setsid sh '{script}' </dev/null >/dev/null 2>&1 & \
         else \
         (trap '' HUP; sh '{script}' </dev/null >/dev/null 2>&1 &) \
         fi; exit 0"
    ));
    if launch != 0 {
        log_error("daemon", &format!("service launch failed exit={launch}"));
        return false;
    }

    let deadline = std::time::Instant::now() + Duration::from_secs(25);
    let mut last = String::new();
    loop {
        let pids = service_pids("sys.azenith-service");
        let fresh = !pids.is_empty() && !pids.iter().any(|pid| old_pids.contains(pid));
        let state = getprop("sys.azenith.state");
        let prop_pid = getprop("sys.azenith.service");
        let prop_pid = prop_pid.trim();
        let prop_match = prop_pid
            .parse::<u32>()
            .map(|pid| pids.contains(&pid))
            .unwrap_or(false);
        if fresh && state.trim() == "running" && prop_match {
            log_info("daemon", &format!("services restarted pids={pids:?}"));
            return true;
        }
        last = format!("pids={pids:?} state={state} service_prop={prop_pid}");
        if std::time::Instant::now() >= deadline {
            break;
        }
        thread::sleep(Duration::from_millis(200));
    }

    log_error("daemon", &format!("service restart not verified ({last})"));
    false
}

pub fn setrender(renderer: &str) {
    // Single implementation lives in `utils::governor` so the CLI and the
    // boot-time initializer cannot drift apart.
    crate::utils::governor::setrender(renderer);
}

pub fn check_mali_path() {
    let mut found = false;
    if let Ok(paths) = glob("/sys/class/devfreq/*.mali") {
        if paths.flatten().next().is_some() {
            found = true;
        }
    }

    if found {
        println!("true");
        std::process::exit(0);
    } else {
        println!("false");
        std::process::exit(1);
    }
}

/// Kernel Samepage Merging (KSM). Opt-in memory page deduplication for
/// RAM-constrained devices. The node is absent on kernels built without KSM,
/// so every write is guarded.
pub fn set_ksm(mode: &str) -> bool {
    let base = "/sys/kernel/mm/ksm";
    let run_path = format!("{base}/run");
    let enable = matches!(mode.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on");
    if !Path::new(&run_path).exists() {
        log_debug("ksm", "KSM is not available on this kernel");
        // A kernel without KSM already has KSM off: asking to keep it off is
        // already satisfied, asking to turn it on is an honest failure.
        return !enable;
    }

    if enable {
        // Conservative scan rate: enough to reclaim duplicate pages without
        // keeping a CPU core busy.
        write_unlock("512", &format!("{base}/pages_to_scan"));
        write_unlock("100", &format!("{base}/sleep_millisecs"));
        if !crate::utils::write_unlock_core("1", &run_path, false) {
            log_warn("ksm", "failed to write /sys/kernel/mm/ksm/run=1");
            return false;
        }
    } else if !crate::utils::write_unlock_core("0", &run_path, false) {
        log_warn("ksm", "failed to write /sys/kernel/mm/ksm/run=0");
        return false;
    }

    let want = if enable { "1" } else { "0" };
    for _ in 0..10 {
        if fs::read_to_string(&run_path).map(|v| v.trim() == want).unwrap_or(false) {
            log_info("ksm", if enable { "enabled" } else { "disabled" });
            return true;
        }
        thread::sleep(Duration::from_millis(20));
    }
    let got = fs::read_to_string(&run_path).unwrap_or_default();
    log_warn(
        "ksm",
        &format!("readback mismatch wanted={} got={}", want, got.trim()),
    );
    false
}

/// MediaTek GED GPU tuner: toggle anisotropic filtering.
///
/// `-1` targets every process; `1` disables the filter (higher fill rate in
/// games, softer textures), `0` restores the kernel default. The node only
/// exists on kernels that ship `ged/gpu_tuner`.
pub fn set_ged_aniso(mode: &str) -> bool {
    let node = "/sys/kernel/ged/gpu_tuner/custom_hint_set";
    let raw = mode.trim();
    let enable = if raw.is_empty() || raw.eq_ignore_ascii_case("default") {
        effective_ged_aniso()
    } else {
        let explicit = matches!(raw.to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on");
        effective_flag("ged_aniso", explicit)
    };
    if !Path::new(node).exists() {
        log_debug("ged_aniso", "GED gpu_tuner custom_hint_set is not available");
        return !enable;
    }

    let value = if enable { "1" } else { "0" };
    if !crate::utils::write_unlock_core(&format!("-1 anisotropic_disable {value}"), node, false) {
        log_warn("ged_aniso", "failed to write GED gpu_tuner custom_hint_set");
        return false;
    }
    log_info("ged_aniso", if enable { "enabled" } else { "disabled" });
    true
}

/// Per-game / global FPSGO override.
///
/// `default` restores the value implied by `use_fpsgo`, `on` lets FPSGO run in
/// its free/auto mode, `off` forces it off. The numeric values match the
/// profile code: `2` = free (FPSGO active), `0` = disabled. The node is only
/// present on MediaTek kernels that ship FPSGO.
pub fn set_fpsgo(mode: &str) -> bool {
    let enable = match mode.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" | "on" => true,
        "0" | "false" | "no" | "off" => false,
        _ => cfg().use_fpsgo,
    };
    // Match the bridge's fallback list: MediaTek exposes the switch under
    // several paths and some are plain 1/0 booleans instead of 2/0.
    const FPSGO_NODES: [&str; 7] = [
        "/sys/kernel/fpsgo/common/force_onoff",
        "/sys/kernel/debug/fpsgo/common/force_onoff",
        "/sys/module/mtk_fpsgo/parameters/force_onoff",
        "/proc/fpsgo/force_onoff",
        "/sys/kernel/fpsgo/fstb/force_onoff",
        "/sys/kernel/fpsgo/common/fpsgo_enable",
        "/sys/pnpmgr/fpsgo_boost/boost_enable",
    ];
    let mut attempted = 0usize;
    let mut applied = 0usize;
    for node in FPSGO_NODES {
        if !Path::new(node).exists() {
            continue;
        }
        let force_node = node.contains("force_onoff");
        let value = if enable {
            if force_node { "2" } else { "1" }
        } else {
            "0"
        };
        attempted += 1;
        if !crate::utils::write_unlock_core(value, node, false) {
            log_warn("fpsgo", &format!("write failed node={} value={}", node, value));
            continue;
        }
        match fs::read_to_string(node) {
            Ok(raw) => {
                let got = raw.trim();
                if got.is_empty() || got == value {
                    applied += 1;
                } else {
                    log_warn(
                        "fpsgo",
                        &format!("readback mismatch node={} wrote={} read={}", node, value, got),
                    );
                }
            }
            Err(_) => applied += 1,
        }
    }
    if attempted == 0 {
        log_debug("fpsgo", "FPSGO force node is not available");
        return !enable;
    }
    if applied == 0 {
        log_warn("fpsgo", "no FPSGO node accepted the requested value");
        return false;
    }
    log_info(
        "fpsgo",
        &format!(
            "force_onoff={} nodes={}/{}",
            if enable { "2" } else { "0" },
            applied,
            attempted
        ),
    );
    true
}

const GAMING_MEMORY_STATE: &str = "/data/adb/.config/AZenith/gaming_memory.state";

/// Game memory preset: zram-friendly swappiness, a free-page reserve, and KSM
/// paused for the duration of the game. Original values are saved once and
/// restored when the preset is disabled.
pub fn set_gaming_memory(mode: &str) {
    let swappiness = "/proc/sys/vm/swappiness";
    let extra_free = "/proc/sys/vm/extra_free_kbytes";
    let enable = matches!(mode.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on");

    if enable {
        // Only actuate while the Performance profile is active. Toggling the
        // switch outside a game persists the setting; the next game applies it.
        if get_curprofile() != "1" {
            log_debug("gaming_memory", "preset deferred until the Performance profile is active");
            return;
        }
        if !Path::new(GAMING_MEMORY_STATE).exists() {
            let sw = fs::read_to_string(swappiness).unwrap_or_default().trim().to_string();
            let ef = fs::read_to_string(extra_free).unwrap_or_default().trim().to_string();
            if let Some(parent) = Path::new(GAMING_MEMORY_STATE).parent() {
                let _ = fs::create_dir_all(parent);
            }
            let _ = fs::write(
                GAMING_MEMORY_STATE,
                format!("{}\n{}\n", if sw.is_empty() { "100" } else { &sw }, if ef.is_empty() { "0" } else { &ef }),
            );
        }

        // Android runs ZRAM; a higher swappiness lets cold pages leave RAM
        // instead of forcing the kernel to reclaim game text. Without ZRAM,
        // keep the stock-ish 60 to avoid thrashing eMMC.
        let target_swappiness = if Path::new("/sys/block/zram0").exists() { "100" } else { "60" };
        write_unlock(target_swappiness, swappiness);
        write_unlock("32768", extra_free);

        // KSM costs CPU while a game is running; pause it and restore later.
        let _ = set_ksm("0");
        log_info("gaming_memory", "game memory preset enabled");
    } else {
        if let Ok(raw) = fs::read_to_string(GAMING_MEMORY_STATE) {
            let mut lines = raw.lines();
            let sw = lines.next().unwrap_or("100").trim();
            let ef = lines.next().unwrap_or("0").trim();
            write_unlock(if sw.is_empty() { "100" } else { sw }, swappiness);
            write_unlock(if ef.is_empty() { "0" } else { ef }, extra_free);
            let _ = fs::remove_file(GAMING_MEMORY_STATE);
        }
        if cfg().ksm {
            let _ = set_ksm("1");
        }
        log_info("gaming_memory", "game memory preset disabled");
    }
}

/// Game I/O preset: larger read-ahead and queue depth for UFS/eMMC so UE4
/// texture streaming spends less time waiting on the block layer.
pub fn set_gaming_io(mode: &str) {
    let enable = matches!(mode.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on");
    // Only actuate while the Performance profile is active. Toggling the switch
    // outside a game persists the setting; the next game applies it.
    if enable && get_curprofile() != "1" {
        log_debug("gaming_io", "preset deferred until the Performance profile is active");
        return;
    }
    // Restore the value the active profile would have written instead of a
    // single hard-coded default, so toggling the preset off outside a game does
    // not leave the balanced profile with performance read-ahead values.
    let (read_ahead, nr_requests) = if enable {
        ("128", "128")
    } else if get_curprofile() == "1" {
        ("32", "32")
    } else {
        ("128", "64")
    };

    if let Ok(paths) = glob("/sys/block/*") {
        for path in paths.flatten() {
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else { continue };
            if name == "mmcblk0" || name == "mmcblk1" || name.starts_with("sd") {
                if let Some(p) = path.to_str() {
                    write_unlock(read_ahead, &format!("{}/queue/read_ahead_kb", p));
                    write_unlock(nr_requests, &format!("{}/queue/nr_requests", p));
                }
            }
        }
    }
    log_info("gaming_io", if enable { "game I/O preset enabled" } else { "game I/O preset disabled" });
}

const LAUNCH_BOOST_STATE: &str = "/data/adb/.config/AZenith/launch_boost.state";
const LAUNCH_MEMIO_STATE: &str = "/data/adb/.config/AZenith/launch_memio.state";

fn write_launch_marker(path: &str) {
    if let Some(parent) = Path::new(path).parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(path, "1\n");
}

/// Lift the CPU clock ceiling (and the MediaTek GPU ceiling) for the short
/// launch window. The marker file makes repeated `on` calls idempotent.
///
/// The state is intentionally not a per-node snapshot: when the window ends
/// the ordinary Performance profile is re-applied, so Sustained Gaming, Lite
/// Mode and the configured GPU cap all win again without guessing the old
/// values.
pub fn launch_boost(mode: &str) {
    let enable = matches!(
        mode.trim().to_ascii_lowercase().as_str(),
        "1" | "true" | "yes" | "on"
    );

    if enable {
        if get_curprofile() != "1" {
            log_debug("launch_boost", "deferred until the Performance profile is active");
            return;
        }
        if Path::new(LAUNCH_BOOST_STATE).exists() {
            return;
        }
        write_launch_marker(LAUNCH_BOOST_STATE);

        unshield_cpu_freq_nodes();
        let lite = get_litemode();
        let global_max = cpu_global_max_freq().unwrap_or(0);
        let mut policies: Vec<(String, u64, u64)> = Vec::new();
        let mut max_cmds = Vec::new();
        let mut min_cmds = Vec::new();
        let mut cluster = 0;

        if let Ok(paths) = glob("/sys/devices/system/cpu/cpufreq/policy*") {
            for path in paths.flatten() {
                let Some(p_str) = path.to_str() else { continue };
                let cpu_maxfreq: u64 = fs::read_to_string(format!("{p_str}/cpuinfo_max_freq"))
                    .unwrap_or_default()
                    .trim()
                    .parse()
                    .unwrap_or(0);
                if cpu_maxfreq == 0 {
                    cluster += 1;
                    continue;
                }

                let avail_file = format!("{p_str}/scaling_available_frequencies");
                // The configured CPU ceiling still applies during the launch
                // boost; the boost lifts profile caps, not user ceilings.
                let boost_max = cpu_capped_freq(&avail_file, cpu_maxfreq, global_max)
                    .unwrap_or(cpu_maxfreq);
                let cpu_minfreq = if lite {
                    which_midfreq(&avail_file).unwrap_or(boost_max).min(boost_max)
                } else {
                    boost_max
                };

                policies.push((p_str.to_string(), boost_max, cpu_minfreq));
                max_cmds.push(format!("{cluster} {boost_max}"));
                min_cmds.push(format!("{cluster} {cpu_minfreq}"));
                cluster += 1;
            }
        }

        // Raise the PPM hard limits before touching cpufreq. The kernel clamps
        // cluster writes to the current PPM ceiling, so the opposite order
        // would leave scaling_max_freq at the old Sustained Gaming value.
        if !cfg().external_thermal && Path::new("/proc/ppm").exists() {
            hide_write_multi(&max_cmds, "/proc/ppm/policy/hard_userlimit_max_cpu_freq");
            hide_write_multi(&min_cmds, "/proc/ppm/policy/hard_userlimit_min_cpu_freq");
            hide_write_multi(&max_cmds, "/proc/ppm/policy/userlimit_max_cpu_freq");
            hide_write_multi(&min_cmds, "/proc/ppm/policy/userlimit_min_cpu_freq");
        }

        for (p_str, cpu_maxfreq, cpu_minfreq) in &policies {
            let max_path = format!("{p_str}/scaling_max_freq");
            let min_path = format!("{p_str}/scaling_min_freq");
            let want_max = cpu_maxfreq.to_string();
            let want_min = cpu_minfreq.to_string();
            // ThermalCore can clamp the min write while it still holds the old
            // ceiling, so verify both shields and retry once.
            for attempt in 0..2 {
                hide_val(&want_max, &max_path);
                hide_val(&want_min, &min_path);
                let read_max = fs::read_to_string(&max_path).unwrap_or_default();
                let read_min = fs::read_to_string(&min_path).unwrap_or_default();
                if read_max.trim() == want_max.as_str() && read_min.trim() == want_min.as_str() {
                    break;
                }
                if attempt == 1 {
                    log_warn(
                        "launch_boost",
                        &format!(
                            "freq shield did not hold max={} min={} path={}",
                            read_max.trim(),
                            read_min.trim(),
                            p_str
                        ),
                    );
                }
            }
        }

        if cfg().soc_type == Some(1) {
            crate::chipsets::mediatek::mediatek_launch_gpu_boost(true);
        }
        log_info("launch_boost", "clock boost enabled");
    } else if Path::new(LAUNCH_BOOST_STATE).exists() {
        // A profile change while the boost was active already wrote the new
        // values; restoring the old performance ceiling then would fight it.
        if get_curprofile() == "1" {
            applyfreqgame();
            if cfg().soc_type == Some(1) && effective_sustained_gaming() {
                apply_sustained_cpu_cap(90);
            }
            if cfg().soc_type == Some(1) {
                crate::chipsets::mediatek::mediatek_launch_gpu_boost(false);
            }
        }
        let _ = fs::remove_file(LAUNCH_BOOST_STATE);
        log_info("launch_boost", "clock boost disabled");
    }
}

/// One-shot memory compaction plus a short storage queue burst at game start.
/// The normal game I/O preset is restored when the window ends.
pub fn launch_mem_io(mode: &str) {
    let enable = matches!(
        mode.trim().to_ascii_lowercase().as_str(),
        "1" | "true" | "yes" | "on"
    );

    if enable {
        if get_curprofile() != "1" {
            log_debug("launch_mem_io", "deferred until the Performance profile is active");
            return;
        }
        if Path::new(LAUNCH_MEMIO_STATE).exists() {
            return;
        }
        write_launch_marker(LAUNCH_MEMIO_STATE);

        // Synchronous compaction frees contiguous pages before the game starts
        // allocating its first big arenas.
        if Path::new("/proc/sys/vm/compact_memory").exists() {
            write_unlock("1", "/proc/sys/vm/compact_memory");
        }

        // Larger read-ahead and queue depth for the first asset burst. The
        // timeout restore puts back whatever the active gaming I/O preset wants.
        if let Ok(paths) = glob("/sys/block/*") {
            for path in paths.flatten() {
                let Some(name) = path.file_name().and_then(|n| n.to_str()) else { continue };
                if name == "mmcblk0" || name == "mmcblk1" || name.starts_with("sd") {
                    if let Some(p) = path.to_str() {
                        write_unlock("256", &format!("{p}/queue/read_ahead_kb"));
                        write_unlock("256", &format!("{p}/queue/nr_requests"));
                    }
                }
            }
        }
        log_info("launch_mem_io", "memory/I/O burst enabled");
    } else if Path::new(LAUNCH_MEMIO_STATE).exists() {
        if get_curprofile() == "1" {
            set_gaming_io(if cfg().gaming_io { "1" } else { "0" });
        }
        let _ = fs::remove_file(LAUNCH_MEMIO_STATE);
        log_info("launch_mem_io", "memory/I/O burst disabled");
    }
}
