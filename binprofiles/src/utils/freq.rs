//! CPU frequency reads/writes (plain sysfs and the MediaTek PPM path).

use crate::utils::logging::log_debug;
use crate::utils::props::{
    cfg, cpu_big_cap, cpu_little_cap, effective_sustained_gaming, get_curprofile, get_limiter,
    get_litemode,
};
use crate::utils::sysfs::{chmod, hide_val, hide_write_multi, unhide_val, write_lock, write_unlock};
use std::fs;
use std::path::Path;

const PPM_SHIELD_NODES: [&str; 5] = [
    "/proc/ppm/policy_status",
    "/proc/ppm/policy/hard_userlimit_max_cpu_freq",
    "/proc/ppm/policy/hard_userlimit_min_cpu_freq",
    "/proc/ppm/policy/userlimit_max_cpu_freq",
    "/proc/ppm/policy/userlimit_min_cpu_freq",
];

pub fn unshield_cpu_freq_nodes() {
    for node in PPM_SHIELD_NODES {
        unhide_val(node);
    }
    if let Ok(paths) = glob::glob("/sys/devices/system/cpu/cpufreq/policy*/scaling_*_freq") {
        for path in paths.flatten() {
            if let Some(p_str) = path.to_str() {
                unhide_val(p_str);
            }
        }
    }
}

pub fn read_freqs(path: &str) -> Vec<u64> {
    let mut freqs: Vec<u64> = fs::read_to_string(path)
        .unwrap_or_default()
        .split_whitespace()
        .filter_map(|s: &str| s.parse().ok())
        .collect();
    freqs.sort_unstable();
    freqs
}

pub fn which_maxfreq(path: &str) -> Option<u64> {
    read_freqs(path).into_iter().max()
}

pub fn which_minfreq(path: &str) -> Option<u64> {
    read_freqs(path).into_iter().min()
}

pub fn which_midfreq(path: &str) -> Option<u64> {
    let freqs = read_freqs(path);
    if freqs.is_empty() {
        return None;
    }
    // Equivalent to the awk middle-value logic
    Some(freqs[freqs.len() / 2])
}

/// Find the frequency in `file` that is closest to `target`.
pub fn setfreqs(file: &str, target: u64) -> u64 {
    let freqs = read_freqs(file);
    if freqs.is_empty() {
        return target;
    }
    *freqs
        .iter()
        .min_by_key(|&&f| (f as i64 - target as i64).abs())
        .unwrap_or(&target)
}

/// Maximum GPU frequency parsed from the MediaTek OPP dump.
pub fn get_mtk_gpu_max_freq() -> Option<u64> {
    let content = fs::read_to_string("/proc/gpufreq/gpufreq_opp_dump").unwrap_or_default();
    content.lines()
        .filter(|line: &&str| line.contains("freq = "))
        .filter_map(|line: &str| line.split("freq = ").nth(1)?.split_whitespace().next()?.parse::<u64>().ok())
        .max()
}

/// Re-apply the balanced frequency at runtime
pub fn applyfreqbalance() {
    if Path::new("/proc/ppm").exists() {
        setfreqppm();
    } else {
        setfreq();
    }
}

/// Re-apply the performance frequency at runtime.
pub fn applyfreqgame() {
    if Path::new("/proc/ppm").exists() {
        setgamefreqppm();
    } else {
        setgamefreq();
    }
}

/// Highest `cpuinfo_max_freq` across every CPU cluster, used to tell the big
/// cluster apart from the little ones.
pub fn cpu_global_max_freq() -> Option<u64> {
    let mut global: Option<u64> = None;
    if let Ok(paths) = glob::glob("/sys/devices/system/cpu/cpufreq/policy*/cpuinfo_max_freq") {
        for path in paths.flatten() {
            let Ok(raw) = fs::read_to_string(&path) else {
                continue;
            };
            let Ok(freq) = raw.trim().parse::<u64>() else {
                continue;
            };
            if freq > 0 {
                global = Some(global.map_or(freq, |current| current.max(freq)));
            }
        }
    }
    global
}

fn pick_cap(
    cpuinfo_max: u64,
    global_max: u64,
    big_cap: Option<u64>,
    little_cap: Option<u64>,
) -> Option<u64> {
    if cpuinfo_max == 0 || global_max == 0 {
        return None;
    }
    if cpuinfo_max >= global_max {
        big_cap
    } else {
        little_cap
    }
}

/// Ceiling configured for the cluster whose `cpuinfo_max_freq` is
/// `cpuinfo_max`. The cluster reaching `global_max` is the big cluster; every
/// other cluster uses the little ceiling.
pub fn cpu_cap_limit(cpuinfo_max: u64, global_max: u64) -> Option<u64> {
    pick_cap(cpuinfo_max, global_max, cpu_big_cap(), cpu_little_cap())
}

/// Highest advertised frequency at or below `limit`.
pub fn which_maxfreq_at_most(path: &str, limit: u64) -> Option<u64> {
    read_freqs(path)
        .into_iter()
        .filter(|freq| *freq <= limit)
        .max()
        .or_else(|| which_minfreq(path))
}

/// Resolve the configured CPU ceiling for one cluster against its available
/// frequency table. `None` when no cap applies to the cluster.
pub fn cpu_capped_freq(avail_file: &str, cpu_maxfreq: u64, global_max: u64) -> Option<u64> {
    let limit = cpu_cap_limit(cpu_maxfreq, global_max)?;
    let target = limit.min(cpu_maxfreq);
    Some(which_maxfreq_at_most(avail_file, target).unwrap_or(target))
}

/// Re-apply the active profile's CPU frequencies after the CPU cap config
/// changed mid-session. In Performance this re-applies Sustained Gaming or the
/// full game ceiling; Balanced/Eco keeps the configured limiter.
pub fn apply_cpu_cap_now() {
    if get_curprofile() == "1" {
        if effective_sustained_gaming() {
            apply_sustained_cpu_cap(90);
        } else {
            applyfreqgame();
        }
    } else {
        applyfreqbalance();
    }
}

pub fn setfreqppm() {
    if !Path::new("/proc/ppm").exists() {
        return;
    }

    unshield_cpu_freq_nodes();

    let limiter = get_limiter();
    let curprofile = get_curprofile();
    let lock_max = limiter < 100 || curprofile == "3";
    let global_max = cpu_global_max_freq().unwrap_or(0);
    let mut cluster = 0;

    if let Ok(paths) = glob::glob("/sys/devices/system/cpu/cpufreq/policy*") {
        for path in paths.flatten() {
            let p_str = path.to_str().unwrap();
            let policy_name = path.file_name().unwrap_or_default().to_string_lossy();

            let cpu_maxfreq: u64 = fs::read_to_string(format!("{}/cpuinfo_max_freq", p_str))
                .unwrap_or_default().trim().parse().unwrap_or(0);
            let cpu_minfreq: u64 = fs::read_to_string(format!("{}/cpuinfo_min_freq", p_str))
                .unwrap_or_default().trim().parse().unwrap_or(0);

            let new_max_target = cpu_maxfreq * limiter / 100;
            let avail_file = format!("{}/scaling_available_frequencies", p_str);
            let mut new_maxfreq = setfreqs(&avail_file, new_max_target);

            if let Some(capped) = cpu_capped_freq(&avail_file, cpu_maxfreq, global_max) {
                new_maxfreq = new_maxfreq.min(capped);
            }

            if curprofile == "3" {
                if let Some(mid) = which_midfreq(&avail_file) {
                    new_maxfreq = new_maxfreq.min(mid);
                }
            }

            // Never leave the minimum above a lowered ceiling.
            let new_minfreq = if cpu_minfreq == 0 {
                0
            } else {
                cpu_minfreq.min(new_maxfreq)
            };

            let max_cmd = format!("{} {}", cluster, new_maxfreq);
            let min_cmd = format!("{} {}", cluster, new_minfreq);
            if lock_max {
                write_lock(&max_cmd, "/proc/ppm/policy/hard_userlimit_max_cpu_freq");
                write_lock(&max_cmd, "/proc/ppm/policy/userlimit_max_cpu_freq");
                write_lock(&new_maxfreq.to_string(), &format!("{}/scaling_max_freq", p_str));
            } else {
                write_unlock(&max_cmd, "/proc/ppm/policy/hard_userlimit_max_cpu_freq");
                write_unlock(&max_cmd, "/proc/ppm/policy/userlimit_max_cpu_freq");
                write_unlock(&new_maxfreq.to_string(), &format!("{}/scaling_max_freq", p_str));
            }
            write_unlock(&min_cmd, "/proc/ppm/policy/hard_userlimit_min_cpu_freq");
            write_unlock(&min_cmd, "/proc/ppm/policy/userlimit_min_cpu_freq");
            write_unlock(&new_minfreq.to_string(), &format!("{}/scaling_min_freq", p_str));

            log_debug("cpu", &format!("set policy={} maxfreq={} minfreq={}", policy_name, new_maxfreq, new_minfreq));
            cluster += 1;
        }
    }
}

pub fn setfreq() {
    unshield_cpu_freq_nodes();

    let limiter = get_limiter();
    let curprofile = get_curprofile();
    let lock_max = limiter < 100 || curprofile == "3";
    let global_max = cpu_global_max_freq().unwrap_or(0);

    if let Ok(paths) = glob::glob("/sys/devices/system/cpu/*/cpufreq") {
        for path in paths.flatten() {
            let p_str = path.to_str().unwrap();

            let policy_name = path.parent()
                .and_then(|p: &Path| p.file_name())
                .unwrap_or_default()
                .to_string_lossy();

            let cpu_maxfreq: u64 = fs::read_to_string(format!("{}/cpuinfo_max_freq", p_str))
                .unwrap_or_default().trim().parse().unwrap_or(0);
            let cpu_minfreq: u64 = fs::read_to_string(format!("{}/cpuinfo_min_freq", p_str))
                .unwrap_or_default().trim().parse().unwrap_or(0);

            let new_max_target = cpu_maxfreq * limiter / 100;
            let avail_file = format!("{}/scaling_available_frequencies", p_str);
            let mut new_maxfreq = setfreqs(&avail_file, new_max_target);

            if let Some(capped) = cpu_capped_freq(&avail_file, cpu_maxfreq, global_max) {
                new_maxfreq = new_maxfreq.min(capped);
            }

            if curprofile == "3" {
                if let Some(mid) = which_midfreq(&avail_file) {
                    new_maxfreq = new_maxfreq.min(mid);
                }
            }

            let new_minfreq = if cpu_minfreq == 0 {
                0
            } else {
                cpu_minfreq.min(new_maxfreq)
            };

            if lock_max {
                write_lock(&new_maxfreq.to_string(), &format!("{}/scaling_max_freq", p_str));
            } else {
                write_unlock(&new_maxfreq.to_string(), &format!("{}/scaling_max_freq", p_str));
            }
            write_unlock(&new_minfreq.to_string(), &format!("{}/scaling_min_freq", p_str));

            log_debug("cpu", &format!("set policy={} maxfreq={} minfreq={}", policy_name, new_maxfreq, new_minfreq));
        }
    }

    if let Ok(sc_paths) = glob::glob("/sys/devices/system/cpu/cpufreq/policy*/scaling_min_freq") {
        for sp in sc_paths.flatten() {
            chmod(sp.to_str().unwrap(), 0o644);
        }
    }
    if let Ok(sc_paths) = glob::glob("/sys/devices/system/cpu/cpufreq/policy*/scaling_max_freq") {
        let mode = if lock_max { 0o444 } else { 0o644 };
        for sp in sc_paths.flatten() {
            chmod(sp.to_str().unwrap(), mode);
        }
    }
}

pub fn setgamefreqppm() {
    if !Path::new("/proc/ppm").exists() {
        return;
    }

    unshield_cpu_freq_nodes();

    let litemode = get_litemode();
    let global_max = cpu_global_max_freq().unwrap_or(0);
    let mut cluster = 0;
    let mut max_cmds = Vec::new();
    let mut min_cmds = Vec::new();

    if let Ok(paths) = glob::glob("/sys/devices/system/cpu/cpufreq/policy*") {
        for path in paths.flatten() {
            let p_str = path.to_str().unwrap();
            let policy_name = path.file_name().unwrap_or_default().to_string_lossy();

            let cpu_maxfreq: u64 = fs::read_to_string(format!("{}/cpuinfo_max_freq", p_str))
                .unwrap_or_default().trim().parse().unwrap_or(0);
            let avail_file = format!("{}/scaling_available_frequencies", p_str);
            let max_freq = cpu_capped_freq(&avail_file, cpu_maxfreq, global_max)
                .unwrap_or(cpu_maxfreq);

            // Encore: lite mode => max stays at the ceiling, min goes to mid freq
            let cpu_minfreq = if litemode {
                which_midfreq(&avail_file).unwrap_or(max_freq).min(max_freq)
            } else {
                max_freq
            };

            max_cmds.push(format!("{} {}", cluster, max_freq));
            min_cmds.push(format!("{} {}", cluster, cpu_minfreq));

            hide_val(&max_freq.to_string(), &format!("{}/scaling_max_freq", p_str));
            hide_val(&cpu_minfreq.to_string(), &format!("{}/scaling_min_freq", p_str));

            log_debug("cpu", &format!("set policy={} maxfreq={} minfreq={}", policy_name, max_freq, cpu_minfreq));
            cluster += 1;
        }
    }

    // PPM is disabled by external thermal controllers (LickingT writes
    // `/proc/ppm/enabled`). Keep writing the cpufreq ceiling, but do not fight
    // over the PPM limit nodes in that mode.
    if !cfg().external_thermal {
        hide_write_multi(&max_cmds, "/proc/ppm/policy/hard_userlimit_max_cpu_freq");
        hide_write_multi(&min_cmds, "/proc/ppm/policy/hard_userlimit_min_cpu_freq");
        hide_write_multi(&max_cmds, "/proc/ppm/policy/userlimit_max_cpu_freq");
        hide_write_multi(&min_cmds, "/proc/ppm/policy/userlimit_min_cpu_freq");
    }
}

/// Cap every CPU cluster at `pct`% of its maximum and pin it there.
///
/// Used by Sustained Gaming so a long UE4 session does not sit at the
/// absolute boost clock the whole time. Runs after [`setgamefreqppm`], which
/// has already removed the PPM thermal/user policies.
pub fn apply_sustained_cpu_cap(pct: u64) {
    let pct = pct.clamp(50, 100);
    unshield_cpu_freq_nodes();
    let global_max = cpu_global_max_freq().unwrap_or(0);

    let mut max_cmds = Vec::new();
    let mut min_cmds = Vec::new();
    let mut cluster = 0;

    if let Ok(paths) = glob::glob("/sys/devices/system/cpu/cpufreq/policy*") {
        for path in paths.flatten() {
            let Some(p_str) = path.to_str() else { continue };
            let cpu_maxfreq: u64 = fs::read_to_string(format!("{}/cpuinfo_max_freq", p_str))
                .unwrap_or_default()
                .trim()
                .parse()
                .unwrap_or(0);
            if cpu_maxfreq == 0 {
                continue;
            }
            let avail_file = format!("{}/scaling_available_frequencies", p_str);
            let sustained = which_maxfreq_at_most(&avail_file, cpu_maxfreq * pct / 100)
                .unwrap_or(cpu_maxfreq);
            // The configured CPU cap is a ceiling: sustained gaming may lower
            // it further, never raise it.
            let target = match cpu_capped_freq(&avail_file, cpu_maxfreq, global_max) {
                Some(capped) => sustained.min(capped),
                None => sustained,
            };

            write_lock(&target.to_string(), &format!("{}/scaling_max_freq", p_str));
            write_lock(&target.to_string(), &format!("{}/scaling_min_freq", p_str));
            max_cmds.push(format!("{} {}", cluster, target));
            min_cmds.push(format!("{} {}", cluster, target));
            cluster += 1;
        }
    }

    if !cfg().external_thermal {
        hide_write_multi(&max_cmds, "/proc/ppm/policy/hard_userlimit_max_cpu_freq");
        hide_write_multi(&min_cmds, "/proc/ppm/policy/hard_userlimit_min_cpu_freq");
        hide_write_multi(&max_cmds, "/proc/ppm/policy/userlimit_max_cpu_freq");
        hide_write_multi(&min_cmds, "/proc/ppm/policy/userlimit_min_cpu_freq");
    }
    log_debug("cpu", &format!("sustained gaming cap={pct}% clusters={cluster}"));
}

pub fn setgamefreq() {
    unshield_cpu_freq_nodes();

    let litemode = get_litemode();
    let global_max = cpu_global_max_freq().unwrap_or(0);

    if let Ok(paths) = glob::glob("/sys/devices/system/cpu/*/cpufreq") {
        for path in paths.flatten() {
            let p_str = path.to_str().unwrap();
            let policy_name = path.parent()
                .and_then(|p: &Path| p.file_name())
                .unwrap_or_default()
                .to_string_lossy();

            let cpu_maxfreq: u64 = fs::read_to_string(format!("{}/cpuinfo_max_freq", p_str))
                .unwrap_or_default().trim().parse().unwrap_or(0);
            let avail_file = format!("{}/scaling_available_frequencies", p_str);
            let max_freq = cpu_capped_freq(&avail_file, cpu_maxfreq, global_max)
                .unwrap_or(cpu_maxfreq);

            let cpu_minfreq = if litemode {
                which_midfreq(&avail_file).unwrap_or(max_freq).min(max_freq)
            } else {
                max_freq
            };

            write_lock(&max_freq.to_string(), &format!("{}/scaling_max_freq", p_str));
            write_lock(&cpu_minfreq.to_string(), &format!("{}/scaling_min_freq", p_str));

            log_debug("cpu", &format!("set policy={} maxfreq={} minfreq={}", policy_name, max_freq, cpu_minfreq));
        }
    }

    if let Ok(sc_paths) = glob::glob("/sys/devices/system/cpu/cpufreq/policy*/scaling_*_freq") {
        for sp in sc_paths.flatten() {
            let p_str = sp.to_str().unwrap();
            let cur = fs::read_to_string(p_str).unwrap_or_default();
            hide_val(cur.trim(), p_str);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cap_limit_classifies_big_and_little_clusters() {
        let big = Some(1_800_000);
        let little = Some(1_500_000);
        // Big cluster reaches the global max; little clusters sit below it.
        assert_eq!(pick_cap(2_000_000, 2_000_000, big, little), big);
        assert_eq!(pick_cap(2_000_000, 2_000_000, None, little), None);
        assert_eq!(pick_cap(1_700_000, 2_000_000, big, little), little);
        assert_eq!(pick_cap(1_700_000, 2_000_000, big, None), None);
        // Unknown inputs never invent a ceiling.
        assert_eq!(pick_cap(0, 2_000_000, big, little), None);
        assert_eq!(pick_cap(2_000_000, 0, big, little), None);
    }

    #[test]
    fn picks_highest_frequency_at_or_below_limit() {
        let path = std::env::temp_dir().join(format!("az_freqs_{}.txt", std::process::id()));
        fs::write(&path, "800000 1000000 1200000 1500000 1800000 2000000\n").unwrap();
        let p = path.to_str().unwrap();
        assert_eq!(which_maxfreq_at_most(p, 1_700_000), Some(1_500_000));
        assert_eq!(which_maxfreq_at_most(p, 2_000_000), Some(2_000_000));
        // Below the lowest step falls back to the minimum available frequency.
        assert_eq!(which_maxfreq_at_most(p, 100_000), Some(800_000));
        let _ = fs::remove_file(&path);
    }
}
