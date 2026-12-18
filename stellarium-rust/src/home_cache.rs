//! Persisted last-known Home dashboard data.
//!
//! Home should paint its real device state immediately on a cold start, before
//! the slow root bridge has rebuilt a live snapshot. The compact
//! [`HostStatus`] and rolling [`TelemetryHistory`] are stored under one
//! localStorage key with a version and timestamp so a stale or corrupt copy
//! can be rejected instead of shown as live.

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

use crate::state::{HostStatus, TelemetryHistory};

/// Bump when the persisted shape or meaning of the cached data changes.
pub const VERSION: u32 = 1;

/// Reject timestamps that predate the app (2020-01-01 UTC) or sit far in the
/// future; both point at a corrupt or tampered cache entry.
const MIN_SAVED_AT_MS: f64 = 1_577_836_800_000.0;
const MAX_FUTURE_SKEW_MS: f64 = 5.0 * 60.0 * 1000.0;

const MAX_TEXT_CHARS: usize = 160;
const MAX_SHORT_CHARS: usize = 64;
const MAX_LIST_ITEMS: usize = 32;
const MAX_LIST_ITEM_CHARS: usize = 120;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HomeCache {
    pub version: u32,
    pub saved_at: f64,
    #[serde(default)]
    pub host: HostStatus,
    #[serde(default)]
    pub history: TelemetryHistory,
}

impl HomeCache {
    /// Builds a sanitized snapshot worth persisting. Only a connected root
    /// session is cached; a root-denied result clears storage instead.
    pub fn from_live(host: &HostStatus, history: &TelemetryHistory, saved_at: f64) -> Option<Self> {
        if !valid_saved_at(saved_at) || !host.connected || !host.root {
            return None;
        }
        Some(Self {
            version: VERSION,
            saved_at,
            host: sanitize_host(host.clone()),
            history: sanitize_history(history),
        })
    }

    pub fn encode(&self) -> Option<String> {
        let cache = Self {
            version: VERSION,
            saved_at: self.saved_at,
            host: sanitize_host(self.host.clone()),
            history: sanitize_history(&self.history),
        };
        if !valid_saved_at(cache.saved_at) {
            return None;
        }
        serde_json::to_string(&cache).ok()
    }

    /// Parses and validates a cached entry. Returns `None` when the version is
    /// unknown, the timestamp is invalid, or the cached session was not a
    /// connected root session.
    pub fn decode(raw: &str, now_ms: f64) -> Option<Self> {
        let parsed: HomeCache = serde_json::from_str(raw).ok()?;
        if parsed.version != VERSION {
            return None;
        }
        if !valid_saved_at(parsed.saved_at) {
            return None;
        }
        if now_ms.is_finite() && parsed.saved_at > now_ms + MAX_FUTURE_SKEW_MS {
            return None;
        }
        if !parsed.host.connected || !parsed.host.root {
            return None;
        }
        Some(Self {
            version: VERSION,
            saved_at: parsed.saved_at,
            host: sanitize_host(parsed.host),
            history: sanitize_history(&parsed.history),
        })
    }
}

fn valid_saved_at(saved_at: f64) -> bool {
    saved_at.is_finite() && saved_at >= MIN_SAVED_AT_MS
}

/// Human age for the "Last known · …" label. Never returns an empty string.
pub fn format_age(saved_at_ms: f64, now_ms: f64) -> String {
    let delta = if saved_at_ms.is_finite() && now_ms.is_finite() {
        (now_ms - saved_at_ms).max(0.0)
    } else {
        0.0
    };
    let minutes = (delta / 60_000.0).floor();
    if minutes < 1.0 {
        "just now".to_string()
    } else if minutes < 60.0 {
        format!("{}m ago", minutes as u64)
    } else {
        let hours = (minutes / 60.0).floor();
        if hours < 24.0 {
            format!("{}h ago", hours as u64)
        } else {
            format!("{}d ago", (hours / 24.0).floor() as u64)
        }
    }
}

fn clamp_num(value: f64, lo: f64, hi: f64, fallback: f64) -> f64 {
    if value.is_finite() {
        value.clamp(lo, hi)
    } else {
        fallback
    }
}

fn clean_text(value: &mut String, max_chars: usize) {
    if value.chars().count() > max_chars {
        *value = value.chars().take(max_chars).collect();
    }
}

fn clean_list(list: &mut Vec<String>, max_items: usize, max_chars: usize) {
    list.truncate(max_items);
    for item in list.iter_mut() {
        clean_text(item, max_chars);
    }
}

fn sanitize_host(mut host: HostStatus) -> HostStatus {
    // Only connected root sessions are cached; keep the displayed state
    // consistent even if a caller hands over an unsanitized struct.
    host.connected = true;
    host.root = true;
    host.profile = if (1..=3).contains(&host.profile) {
        host.profile
    } else {
        2
    };
    host.battery = host.battery.clamp(-1, 100);
    host.temperature = clamp_num(host.temperature, 0.0, 150.0, 0.0);
    host.cpu = host.cpu.clamp(0, 100);
    host.ram_used = clamp_num(host.ram_used, 0.0, 1024.0, 0.0);
    host.ram_percent = host.ram_percent.clamp(0, 100);
    host.fps = clamp_num(host.fps, 0.0, 1000.0, 0.0);
    host.refresh = host.refresh.min(1000);
    host.cores = host.cores.clamp(1, 256);
    host.width = host.width.clamp(0, 20_000);
    host.height = host.height.clamp(0, 20_000);
    host.fpsgo_node = host.fpsgo_node.clamp(-1, 16);
    host.app_version_code = host.app_version_code.max(0);

    clean_text(&mut host.pid, MAX_SHORT_CHARS);
    clean_text(&mut host.model, MAX_TEXT_CHARS);
    clean_text(&mut host.android, MAX_SHORT_CHARS);
    clean_text(&mut host.soc, MAX_TEXT_CHARS);
    clean_text(&mut host.soc_model, MAX_TEXT_CHARS);
    clean_text(&mut host.kernel, MAX_TEXT_CHARS);
    clean_text(&mut host.display, MAX_SHORT_CHARS);
    clean_text(&mut host.root_manager, MAX_SHORT_CHARS);
    clean_text(&mut host.app_version, MAX_SHORT_CHARS);
    clean_text(&mut host.app_package, MAX_TEXT_CHARS);
    clean_text(&mut host.app_updated, MAX_SHORT_CHARS);
    clean_text(&mut host.engine_version, MAX_SHORT_CHARS);
    clean_text(&mut host.engine_code, MAX_SHORT_CHARS);
    clean_text(&mut host.gpu_vendor, MAX_SHORT_CHARS);
    clean_text(&mut host.gpu_model, MAX_TEXT_CHARS);

    clean_list(&mut host.available_cpu, MAX_LIST_ITEMS, MAX_SHORT_CHARS);
    clean_list(&mut host.available_io, MAX_LIST_ITEMS, MAX_SHORT_CHARS);
    clean_list(&mut host.available_mali, MAX_LIST_ITEMS, MAX_SHORT_CHARS);
    clean_list(&mut host.renderer_options, MAX_LIST_ITEMS, MAX_LIST_ITEM_CHARS);
    clean_list(&mut host.gpu_drivers, MAX_LIST_ITEMS, MAX_LIST_ITEM_CHARS);

    host.gpu_opps.truncate(64);
    host.gpu_opps.retain(|opp| {
        (50..=5000).contains(&opp.freq_mhz)
            && opp.volt_mv.is_finite()
            && opp.volt_mv >= 0.0
    });
    host.cpu_clusters.truncate(16);
    for cluster in &mut host.cpu_clusters {
        clean_text(&mut cluster.policy, MAX_SHORT_CHARS);
        cluster.freqs_khz.retain(|khz| *khz > 0 && *khz <= 10_000_000);
        cluster.freqs_khz.truncate(128);
        if cluster.max_khz == 0 {
            cluster.max_khz = cluster.freqs_khz.iter().copied().max().unwrap_or(0);
        }
    }
    host.gpu_freq_mhz = clamp_num(host.gpu_freq_mhz, 0.0, 5000.0, 0.0);
    host.gpu_temp = clamp_num(host.gpu_temp, 0.0, 150.0, 0.0);

    if host.display.is_empty() && host.width > 0 && host.height > 0 {
        host.display = format!("{} \u{00d7} {}", host.width, host.height);
    }
    // Session summaries only come from a live snapshot, never a cached one.
    host.sessions.clear();
    host.features
        .retain(|key, _| !key.is_empty() && key.len() <= 40);
    host
}

fn sanitize_series(series: &VecDeque<f64>, lo: f64, hi: f64, drop_zero: bool) -> VecDeque<f64> {
    let mut out: VecDeque<f64> = series
        .iter()
        .copied()
        .filter(|value| value.is_finite())
        .map(|value| value.clamp(lo, hi))
        .filter(|value| !drop_zero || *value > 0.0)
        .collect();
    while out.len() > TelemetryHistory::CAP {
        out.pop_front();
    }
    out
}

fn sanitize_history(history: &TelemetryHistory) -> TelemetryHistory {
    TelemetryHistory {
        cpu: sanitize_series(&history.cpu, 0.0, 100.0, false),
        temp: sanitize_series(&history.temp, 0.0, 150.0, true),
        ram: sanitize_series(&history.ram, 0.0, 100.0, false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    const NOW: f64 = 1_800_000_000_000.0;

    fn sample_host() -> HostStatus {
        HostStatus {
            connected: true,
            root: true,
            profile: 1,
            battery: 76,
            temperature: 41.5,
            cpu: 37,
            ram_used: 5.4,
            ram_percent: 63,
            uptime: 7200,
            fps: 120.0,
            service: true,
            pid: "4242".into(),
            refresh: 120,
            model: "ASUS ROG Phone 8".into(),
            android: "15".into(),
            cores: 8,
            soc: "Snapdragon 8 Gen 3".into(),
            soc_model: "SM8650".into(),
            kernel: "6.1.57-android14".into(),
            display: "1080 \u{00d7} 2400".into(),
            width: 1080,
            height: 2400,
            root_manager: "KernelSU".into(),
            app_version: "5.7.1".into(),
            app_version_code: 571,
            app_package: "dev.vzxen.stellarium".into(),
            app_updated: "2026-12-01".into(),
            engine_version: "1.2".into(),
            engine_code: "12".into(),
            fpsgo_node: 1,
            walt: true,
            available_cpu: vec!["schedutil".into(), "performance".into()],
            available_io: vec!["cfq".into()],
            available_mali: vec!["mali".into()],
            gpu_vendor: "Qualcomm".into(),
            gpu_model: "Adreno 750".into(),
            hwui_vulkan: true,
            renderer_options: vec!["skiagl".into(), "skiavk".into()],
            gpu_drivers: vec!["stock".into()],
            sessions: Vec::new(),
            features: HashMap::new(),
            gpu_opps: Vec::new(),
            cpu_clusters: Vec::new(),
            gpu_freq_mhz: 0.0,
            gpu_temp: 0.0,
            ..Default::default()
        }
    }

    fn sample_history() -> TelemetryHistory {
        let mut history = TelemetryHistory::default();
        history.push(30.0, 39.0, Some(55.0));
        history.push(37.0, 41.5, Some(63.0));
        history
    }

    #[test]
    fn round_trip_keeps_host_and_history() {
        let host = sample_host();
        let history = sample_history();
        let cache = HomeCache::from_live(&host, &history, NOW).expect("cache");
        let raw = cache.encode().expect("encoded");
        let decoded = HomeCache::decode(&raw, NOW + 5_000.0).expect("decoded");
        assert_eq!(decoded.version, VERSION);
        assert_eq!(decoded.saved_at, NOW);
        assert_eq!(decoded.host.model, "ASUS ROG Phone 8");
        assert_eq!(decoded.host.cpu, 37);
        assert_eq!(decoded.host.profile, 1);
        assert_eq!(decoded.host.available_cpu.len(), 2);
        assert_eq!(decoded.history.cpu.len(), 2);
        assert_eq!(decoded.history.temp.len(), 2);
        assert_eq!(decoded.history.ram.len(), 2);
        assert_eq!(decoded.history.cpu[1], 37.0);
    }

    #[test]
    fn missing_optional_fields_fall_back_to_defaults() {
        let raw = format!(
            r#"{{"version":1,"saved_at":{NOW},"host":{{"connected":true,"root":true,"profile":1,"cpu":22,"model":"Test"}}}}"#
        );
        let decoded = HomeCache::decode(&raw, NOW).expect("decoded");
        assert_eq!(decoded.host.cpu, 22);
        assert_eq!(decoded.host.model, "Test");
        assert_eq!(decoded.host.cores, 8);
        assert!(decoded.history.cpu.is_empty());
    }

    #[test]
    fn rejects_bad_version_timestamp_and_payload() {
        let host = sample_host();
        let cache = HomeCache::from_live(&host, &sample_history(), NOW).expect("cache");
        let raw = cache.encode().expect("encoded");

        let wrong_version = raw.replace("\"version\":1", "\"version\":2");
        assert!(HomeCache::decode(&wrong_version, NOW).is_none());

        let ancient = raw.replace(&format!("\"saved_at\":{NOW}"), "\"saved_at\":5");
        assert!(HomeCache::decode(&ancient, NOW).is_none());

        let future = raw.replace(
            &format!("\"saved_at\":{NOW}"),
            &format!("\"saved_at\":{}", NOW + 3_600_000.0),
        );
        assert!(HomeCache::decode(&future, NOW).is_none());

        assert!(HomeCache::decode("{not json", NOW).is_none());
        assert!(HomeCache::decode("{}", NOW).is_none());
        assert!(HomeCache::from_live(&host, &sample_history(), 0.0).is_none());
        assert!(HomeCache::from_live(&host, &sample_history(), f64::NAN).is_none());
    }

    #[test]
    fn rejects_disconnected_or_non_root_host() {
        let mut host = sample_host();
        host.root = false;
        assert!(HomeCache::from_live(&host, &sample_history(), NOW).is_none());
        let raw = format!(
            r#"{{"version":1,"saved_at":{NOW},"host":{{"connected":true,"root":false}}}}"#
        );
        assert!(HomeCache::decode(&raw, NOW).is_none());
    }

    #[test]
    fn sanitizes_ranges_text_and_history_window() {
        let mut host = sample_host();
        host.profile = 9;
        host.battery = 250;
        host.cpu = 999;
        host.temperature = f64::INFINITY;
        host.ram_used = -4.0;
        host.ram_percent = 400;
        host.fps = f64::NAN;
        host.refresh = 99_999;
        host.cores = 0;
        host.width = -10;
        host.height = 0;
        host.model = "x".repeat(400);
        host.available_cpu = (0..100).map(|i| format!("g{i}")).collect();
        let mut history = TelemetryHistory::default();
        for index in 0..40 {
            history.cpu.push_back(index as f64 * 5.0);
            history.temp.push_back(if index == 0 { 0.0 } else { 40.0 });
            history.ram.push_back(index as f64);
        }
        history.cpu.push_back(f64::NAN);
        history.temp.push_back(f64::INFINITY);

        let cache = HomeCache::from_live(&host, &history, NOW).expect("cache");
        let raw = cache.encode().expect("encoded");
        let decoded = HomeCache::decode(&raw, NOW).expect("decoded");

        assert_eq!(decoded.host.profile, 2);
        assert_eq!(decoded.host.battery, 100);
        assert_eq!(decoded.host.cpu, 100);
        assert_eq!(decoded.host.temperature, 0.0);
        assert_eq!(decoded.host.ram_used, 0.0);
        assert_eq!(decoded.host.ram_percent, 100);
        assert_eq!(decoded.host.fps, 0.0);
        assert_eq!(decoded.host.refresh, 1000);
        assert_eq!(decoded.host.cores, 1);
        assert_eq!(decoded.host.width, 0);
        assert_eq!(decoded.host.model.chars().count(), MAX_TEXT_CHARS);
        assert_eq!(decoded.host.available_cpu.len(), MAX_LIST_ITEMS);
        assert!(decoded.history.cpu.len() <= TelemetryHistory::CAP);
        assert!(decoded.history.temp.len() <= TelemetryHistory::CAP);
        assert!(decoded.history.ram.len() <= TelemetryHistory::CAP);
        assert!(decoded
            .history
            .cpu
            .iter()
            .all(|value| value.is_finite() && (0.0..=100.0).contains(value)));
        assert!(decoded.history.temp.iter().all(|value| *value > 0.0));
        // The rolling window keeps the newest real samples, not the oldest.
        assert_eq!(
            decoded.history.cpu.back().copied(),
            Some(100.0),
            "clamped newest sample survives"
        );
    }

    #[test]
    fn age_labels_are_human_readable() {
        assert_eq!(format_age(NOW, NOW + 10_000.0), "just now");
        assert_eq!(format_age(NOW, NOW + 5.0 * 60_000.0), "5m ago");
        assert_eq!(format_age(NOW, NOW + 2.0 * 3_600_000.0), "2h ago");
        assert_eq!(format_age(NOW, NOW + 3.0 * 86_400_000.0), "3d ago");
        // A slightly future clock is treated as just now, never as negative.
        assert_eq!(format_age(NOW, NOW - 10_000.0), "just now");
        assert_eq!(format_age(f64::NAN, NOW), "just now");
    }
}
