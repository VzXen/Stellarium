//! Host synchronisation: daemon config to UI state and back.
//!
//! Every function here is a no-op without the Android shell, so the web build
//! keeps its local demo state. With the shell present the AZenith daemons are
//! the source of truth for profiles, the 40 shared toggles, guard limits,
//! bypass thresholds, governor choices, color calibration and the app list.

use std::collections::{HashMap, HashSet, VecDeque};

use gloo_timers::callback::Timeout;
use serde_json::{Map, Value};

use crate::data;
use crate::dom;
use crate::host;
use crate::state::{App, AppProfile, CpuCluster, GpuOppInfo};

/// How old an in-memory bridge cache may be and still count as live on the
/// first read. These include a small grace window over the Java TTLs.
const SNAPSHOT_FRESH_MS: f64 = 21_000.0;
const TELEMETRY_FRESH_MS: f64 = 6_000.0;

impl App {
    /// Restores the mirrored preferences before the first paint, so a cold
    /// start opens with the saved theme, sizes and name instead of flashing
    /// the defaults and then jumping once the host snapshot arrives.
    pub fn load_local_prefs(&mut self) {
        // The banner photo lives in its own storage key (too large to be a
        // preference); restoring it keeps Home and the photo palette matched.
        if let Some(photo) = host::load_banner_photo() {
            self.appearance.banner_photo = photo;
            self.banner_photo_unsaved = false;
        }
        self.load_custom_theme_packs();
        self.load_prefs_presets();
        self.load_banner_layout();
        if let Some(prefs) = host::local_prefs() {
            self.apply_prefs(Some(&prefs));
        }
    }

    /// Restores the last-known Home dashboard on boot. The persisted snapshot
    /// only hydrates when the native shell is present and is labelled as
    /// cached until a fresh live read arrives.
    pub fn load_home_cache(&mut self) -> bool {
        if !host::present() {
            return false;
        }
        let Some(raw) = host::load_home_cache_raw() else {
            return false;
        };
        let now = js_sys::Date::now();
        let Some(cache) = crate::home_cache::HomeCache::decode(&raw, now) else {
            host::clear_home_cache();
            return false;
        };
        self.host = cache.host;
        self.telemetry_history = cache.history;
        self.host_cached = true;
        self.host_cached_at = cache.saved_at;
        self.host_live = false;
        true
    }

    fn persist_home_cache(&self) {
        if !host::present() {
            return;
        }
        let now = js_sys::Date::now();
        let Some(cache) =
            crate::home_cache::HomeCache::from_live(&self.host, &self.telemetry_history, now)
        else {
            return;
        };
        let Some(raw) = cache.encode() else {
            return;
        };
        let _ = host::save_home_cache_raw(&raw);
    }

    /// Refreshes host state. With the cached bridge API this never blocks the
    /// JavaScript thread: the background worker rebuilds and the UI polls for
    /// a new build stamp. Older bridges keep the synchronous behaviour.
    pub fn refresh_host(&mut self, full: bool) {
        if !host::present() {
            return;
        }
        if !host::has_cached_api() {
            self.refresh_host_sync(full);
            return;
        }
        if full {
            self.request_host_snapshot(true, true);
        } else {
            self.request_host_telemetry();
        }
    }

    /// Legacy bridge path: call the blocking bridge methods directly. Boot
    /// still reaches this only after the first frame so the initial paint is
    /// not held up by the root probe.
    fn refresh_host_sync(&mut self, full: bool) {
        let Some(snapshot) = (if full {
            host::snapshot()
        } else {
            host::telemetry()
        }) else {
            if full {
                self.render_apps();
            }
            return;
        };
        let stamp = js_sys::Date::now();
        self.apply_host_payload(&snapshot, full, stamp, full);
    }

    /// Starts the deferred host sync after the first Home frame has painted.
    pub fn start_host_sync(&mut self) {
        if !host::present() || self.host_sync_started {
            return;
        }
        self.host_sync_started = true;
        if !host::has_cached_api() {
            self.refresh_host_sync(true);
            return;
        }
        let before = host::snapshot_stamp();
        let fetched = host::snapshot_cached_with_stamp();
        let now = js_sys::Date::now();
        if let Some((value, stamp)) = &fetched {
            let age = now - *stamp;
            if age >= -60_000.0 && age <= SNAPSHOT_FRESH_MS {
                self.apply_host_payload(value, true, *stamp, false);
                return;
            }
        }
        // The bridge cache was empty or stale; snapshotCached() has already
        // asked the Java worker to rebuild it. Poll briefly for the new stamp.
        let baseline = if let Some((_, stamp)) = &fetched {
            *stamp
        } else {
            before
        };
        if !self.host_poll_full_pending {
            self.host_poll_full_pending = true;
            self.host_poll_full_baseline = baseline;
            self.host_poll_full_announce = false;
        }
        self.host_poll_attempts = 0;
        self.schedule_host_poll(150);
    }

    fn request_host_snapshot(&mut self, force: bool, announce: bool) {
        let before = host::snapshot_stamp();
        if force {
            host::refresh_snapshot();
        }
        if !self.host_poll_full_pending {
            self.host_poll_full_pending = true;
            self.host_poll_full_baseline = before;
            self.host_poll_full_announce = announce;
            self.host_poll_attempts = 0;
            self.schedule_host_poll(150);
        } else if announce {
            self.host_poll_full_announce = true;
        }
    }

    fn request_host_telemetry(&mut self) {
        let before = host::telemetry_stamp();
        let fetched = host::telemetry_cached_with_stamp();
        let now = js_sys::Date::now();
        if let Some((value, stamp)) = &fetched {
            let age = now - *stamp;
            if *stamp > self.host_telemetry_stamp && age <= TELEMETRY_FRESH_MS {
                self.apply_host_payload(value, false, *stamp, false);
                return;
            }
            if age <= TELEMETRY_FRESH_MS && *stamp <= self.host_telemetry_stamp {
                // This build was already applied and is still fresh.
                return;
            }
        }
        if self.host_poll_full_pending {
            // A full snapshot rebuild publishes a fresh telemetry cache too.
            return;
        }
        let baseline = if let Some((_, stamp)) = &fetched {
            *stamp
        } else {
            before
        };
        if !self.host_poll_telemetry_pending {
            self.host_poll_telemetry_pending = true;
            self.host_poll_telemetry_baseline = baseline;
        }
        self.host_poll_attempts = 0;
        self.schedule_host_poll(150);
    }

    pub fn host_poll_tick(&mut self, generation: u32) {
        if generation != self.host_sync_gen {
            return;
        }
        if !host::present() || !host::has_cached_api() {
            return;
        }
        let mut applied_full = false;
        if self.host_poll_full_pending {
            let stamp = host::snapshot_stamp();
            if stamp > 0.0 && stamp != self.host_poll_full_baseline {
                if let Some((value, actual_stamp)) = host::snapshot_cached_with_stamp() {
                    if actual_stamp != self.host_poll_full_baseline {
                        let announce = self.host_poll_full_announce;
                        self.host_poll_full_pending = false;
                        self.host_poll_full_announce = false;
                        self.host_poll_telemetry_pending = false;
                        self.apply_host_payload(&value, true, actual_stamp, announce);
                        applied_full = true;
                    }
                }
            }
        }
        if !applied_full && self.host_poll_telemetry_pending {
            let stamp = host::telemetry_stamp();
            if stamp > 0.0 && stamp != self.host_poll_telemetry_baseline {
                if let Some((value, actual_stamp)) = host::telemetry_cached_with_stamp() {
                    if actual_stamp != self.host_poll_telemetry_baseline {
                        let new_build = actual_stamp != self.host_telemetry_stamp;
                        self.host_poll_telemetry_pending = false;
                        if new_build {
                            self.apply_host_payload(&value, false, actual_stamp, false);
                        }
                    }
                }
            }
        }
        if !self.host_poll_full_pending && !self.host_poll_telemetry_pending {
            self.host_poll_attempts = 0;
            return;
        }
        self.host_poll_attempts = self.host_poll_attempts.saturating_add(1);
        let limit = if self.host_poll_full_pending { 40 } else { 12 };
        if self.host_poll_attempts >= limit {
            self.host_poll_full_pending = false;
            self.host_poll_full_announce = false;
            self.host_poll_telemetry_pending = false;
            self.host_poll_attempts = 0;
            self.render_apps();
            return;
        }
        let shift = self.host_poll_attempts.min(3);
        let delay = (150u32 << shift).min(1000);
        self.schedule_host_poll(delay);
    }

    fn schedule_host_poll(&mut self, delay_ms: u32) {
        self.host_sync_gen = self.host_sync_gen.wrapping_add(1);
        let generation = self.host_sync_gen;
        let timer = gloo_timers::callback::Timeout::new(delay_ms, move || {
            crate::with_app_mut(|app| app.host_poll_tick(generation));
        });
        self.layer_timers.insert("host-sync-poll".into(), timer);
    }

    /// Applies a full snapshot or a lightweight telemetry payload. `full`
    /// also loads prefs, app list, config and engine choices. `stamp` is the
    /// bridge build time in epoch milliseconds (0 when unknown).
    pub fn apply_host_payload(&mut self, snapshot: &Value, full: bool, stamp: f64, announce: bool) {
        let was_cached = self.host_cached;
        let was_live = self.host_live;
        let root = snapshot
            .get("root")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        self.host.root = root;
        self.host.connected = root;
        self.host_live = true;
        self.host_cached = false;
        self.host_cached_at = 0.0;
        if stamp > 0.0 {
            if full {
                self.host_snapshot_stamp = stamp;
                self.host_telemetry_stamp = stamp;
            } else {
                self.host_telemetry_stamp = stamp;
            }
        }

        if let Some(device) = snapshot.get("device") {
            self.apply_device_snapshot(device);
        }

        if full {
            self.apply_prefs(snapshot.get("prefs"));
            self.apply_hardware_snapshot(snapshot.get("hardware"));
            match snapshot.get("extras") {
                Some(extras) => self.apply_extras_snapshot(extras),
                None => self.extras = Default::default(),
            }
            match snapshot.get("recorder") {
                Some(recorder) => self.apply_recorder_snapshot(recorder),
                None => self.recorder = Default::default(),
            }
            match snapshot.get("automation") {
                Some(automation) => self.apply_automation_snapshot(automation),
                None => {
                    self.automation_daemon_available = false;
                    self.automation_daemon_rules_present = false;
                    self.automation_last_fired.clear();
                    self.automation_last_fired_at = 0;
                }
            }
            self.sanitize_hardware_choices();
            self.icon_attempted.clear();
            self.load_host_applist(snapshot);
        }

        if !root {
            self.host.service = false;
            self.host.features.clear();
            self.host.walt = false;
            self.host.gpu_opps.clear();
            self.host.cpu_clusters.clear();
            self.host.gpu_freq_mhz = 0.0;
            self.host.gpu_temp = 0.0;
            self.host.logging_available = false;
            self.host.logd_state.clear();
            self.host.traced_state.clear();
            self.host.statsd_state.clear();
            self.host.tracing_on.clear();
            self.host.persist_logd_size.clear();
            self.host.persist_log_tag.clear();
            self.host.logcat_ring.clear();
            self.host.azenith_log_bytes = 0.0;
            self.host.azenith_log_exists = false;
            self.host.refresh_rates.clear();
            self.extras = Default::default();
            self.recorder = Default::default();
            // Status reads are unavailable without root. Clear any transient
            // values (possibly hydrated from the cache) instead of letting
            // stale battery, CPU or PID numbers look live next to the gate.
            self.host.battery = -1;
            self.host.temperature = 0.0;
            self.host.cpu = 0;
            self.host.ram_used = 0.0;
            self.host.ram_percent = 0;
            self.host.uptime = 0;
            self.host.fps = 0.0;
            self.host.fpsgo_node = -1;
            self.host.pid.clear();
            self.host.sessions.clear();
            self.automation_daemon_available = false;
            self.automation_daemon_rules_present = false;
            self.automation_dirty = false;
            self.automation_last_fired.clear();
            self.automation_last_fired_at = 0;
            // A denied root read cannot verify daemon writes. Drop any
            // in-flight verification instead of leaving a false "Applying…".
            self.prefs_pending = None;
            self.prefs_failed.clear();
            self.prefs_failed_expected.clear();
            self.render_session_history();
            // A root-denied read invalidates the last-known dashboard: drop
            // the persisted cache and the cached sparkline window so a later
            // grant never mixes stale cached samples with fresh live ones.
            self.telemetry_history.clear();
            if host::present() {
                host::clear_home_cache();
            }
            if full && announce {
                self.toast("Root access required", "lock");
            }
            if full {
                self.render_advanced();
                self.render_apps();
                self.render_prefs_ui();
                self.render_extras();
                self.render_recorder();
                self.render_automation();
            }
            if full || was_cached || !was_live {
                self.tweaks.thermal = "balanced".to_string();
                self.render_tweaks();
                self.render_parity_summaries();
                self.render_game_space();
            }
            self.sync_status_notification();
            self.render_host_telemetry_view(false);
            self.render_guard_live_context();
            return;
        }

        let previous_profile = self.host.profile;
        if let Some(available) = snapshot.get("available") {
            self.host.available_cpu = strings(available.get("cpu"));
            self.host.available_io = strings(available.get("io"));
            self.host.available_mali = strings(available.get("mali"));
        }
        if let Some(status) = snapshot.get("status") {
            self.apply_status_snapshot(status);
        }

        if full {
            self.apply_logging_status(host::logging_status());
            self.load_host_config(snapshot.get("config"));
            if host::present() {
                self.parity
                    .toggles
                    .insert("showAppIcon".into(), host::launcher_visible());
            }
            self.host.features.clear();
            self.host.walt = false;
            if let Some(features) = snapshot.get("features") {
                if let Some(map) = features.as_object() {
                    for (key, value) in map {
                        if let Some(flag) = value.as_bool() {
                            if key.chars().count() <= 40 {
                                self.host.features.insert(key.clone(), flag);
                            }
                        }
                    }
                }
                self.host.walt = features
                    .get("walt")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                self.host.soc = text(features.get("soc")).unwrap_or_default();
                if let Some(value) = text(features.get("preloadBudget")) {
                    self.parity.preload_budget = value;
                }
                if let Some(value) = text(features.get("bypassPath")) {
                    self.parity.bypass_node = value;
                }
                // KSM is applied straight to the kernel, so its switch follows
                // the real /sys/kernel/mm/ksm/run state when the bridge
                // reported it (falling back to the honest unsupported state).
                let memory_paused = self
                    .parity
                    .toggles
                    .get("prefGameMemoryPreset")
                    .copied()
                    .unwrap_or(false);
                if let Some(on) = features.get("ksmOn").and_then(Value::as_bool) {
                    if !memory_paused {
                        self.parity.toggles.insert("prefKsm".into(), on);
                    }
                } else if matches!(features.get("ksm"), Some(Value::Bool(false))) {
                    self.parity.toggles.insert("prefKsm".into(), false);
                }
            }
            if let Some(engine) = snapshot.get("engine") {
                if let Some(value) = text(engine.get("version")) {
                    self.host.engine_version = value;
                }
                if let Some(value) = text(engine.get("versionCode")) {
                    self.host.engine_code = value;
                }
            }
        }

        // Completed game sessions only come from live payloads that carry the
        // daemon's history. The first live read seeds the baseline so old
        // history never pops up as if it had just finished.
        self.observe_sessions(snapshot.get("sessions"));
        crate::benchmark::step_soak(self);
        self.render_session_history();

        let profile = self.host.profile;
        self.tweaks.thermal = match profile {
            1 => "performance".to_string(),
            3 => "battery".to_string(),
            _ => "balanced".to_string(),
        };
        if full || previous_profile != profile || was_cached || !was_live {
            self.render_tweaks();
            self.render_parity_summaries();
        }
        if full {
            self.render_governor();
            self.render_bypass();
            self.render_color();
            self.render_guard_controls();
            self.render_prefs_ui();
            self.render_advanced();
            self.render_more();
            self.render_apps();
            self.render_game_space();
            self.populate_app();
            self.render_extras();
            self.render_recorder();
            self.render_automation();
        }
        self.sync_status_notification();
        self.render_host_telemetry_view(true);
        self.render_guard_live_context();
        self.persist_home_cache();
        if full {
            self.schedule_visible_icons();
        }
    }

    fn apply_device_snapshot(&mut self, device: &Value) {
        if let Some(model) = text(device.get("model")) {
            self.host.model = model;
        }
        if let Some(android) = text(device.get("android")) {
            self.host.android = android;
        }
        if let Some(cores) = number(device.get("cores")) {
            self.host.cores = (cores as u32).max(1);
        }
        if let Some(value) = text(device.get("soc")) {
            self.host.soc_model = value;
        }
        if let Some(value) = text(device.get("kernel")) {
            self.host.kernel = value;
        }
        if let Some(value) = text(device.get("rootManager")) {
            self.host.root_manager = value;
        }
        if let Some(value) = text(device.get("appVersion")) {
            self.host.app_version = value;
        }
        if let Some(value) = number(device.get("appVersionCode")) {
            self.host.app_version_code = value as i64;
        }
        if let Some(value) = text(device.get("appPackage")) {
            self.host.app_package = value;
        }
        if let Some(value) = text(device.get("cache")) {
            self.cache = value;
        }
        if let Some(value) = text(device.get("appUpdated")) {
            self.host.app_updated = value;
        }
        let width = number(device.get("width")).unwrap_or(0.0) as i32;
        let height = number(device.get("height")).unwrap_or(0.0) as i32;
        if width > 0 && height > 0 {
            self.host.width = width;
            self.host.height = height;
            self.host.display = format!("{width} \u{00d7} {height}");
        }
        if let Some(refresh) = number(device.get("refresh")) {
            let refresh = refresh as u32;
            if refresh > 0 {
                self.host.refresh = refresh;
            }
        }
        if device.get("refreshRates").is_some() {
            self.host.refresh_rates = crate::extras::parse_refresh_rates(device.get("refreshRates"));
        }
        if let Some(gpu) = device.get("gpu") {
            if let Some(value) = text(gpu.get("vendor")) {
                self.host.gpu_vendor = value;
            }
            if let Some(value) = text(gpu.get("model")) {
                self.host.gpu_model = value;
            }
            self.host.hwui_vulkan = gpu
                .get("vulkan")
                .and_then(Value::as_bool)
                .unwrap_or(self.host.hwui_vulkan);
            let renderers = strings(gpu.get("renderers"));
            if !renderers.is_empty() {
                self.host.renderer_options = renderers;
            }
            let drivers = strings(gpu.get("drivers"));
            if !drivers.is_empty() {
                self.host.gpu_drivers = drivers;
            }
        }
    }

    /// Real kernel frequency tables from the bridge (`hardware` in the full
    /// snapshot). Missing or unreadable tables leave the UI fields empty so the
    /// menus can say "Status unknown" instead of inventing clocks.
    fn apply_hardware_snapshot(&mut self, hardware: Option<&Value>) {
        let Some(hardware) = hardware.and_then(Value::as_object) else {
            self.host.gpu_opps.clear();
            self.host.cpu_clusters.clear();
            return;
        };
        let mut opps: Vec<GpuOppInfo> = Vec::new();
        if let Some(rows) = hardware.get("gpuOpp").and_then(Value::as_array) {
            for row in rows {
                let Some(freq) = number(row.get("freqMhz")) else {
                    continue;
                };
                if !(100.0..=3000.0).contains(&freq) {
                    continue;
                }
                opps.push(GpuOppInfo {
                    index: number(row.get("index")).map(|value| value as i32).unwrap_or(0),
                    freq_mhz: freq as u32,
                    volt_mv: number(row.get("voltMv"))
                        .filter(|value| *value > 0.0 && value.is_finite())
                        .unwrap_or(0.0),
                    power_mw: number(row.get("powerMw"))
                        .filter(|value| *value > 0.0)
                        .map(|value| value as u32)
                        .unwrap_or(0),
                });
            }
        }
        opps.sort_by(|a, b| b.freq_mhz.cmp(&a.freq_mhz).then(a.index.cmp(&b.index)));
        self.host.gpu_opps = opps;

        let mut clusters: Vec<CpuCluster> = Vec::new();
        if let Some(rows) = hardware.get("cpuClusters").and_then(Value::as_array) {
            for row in rows {
                let policy = text(row.get("policy")).unwrap_or_default();
                let mut freqs: Vec<u64> = row
                    .get("freqsKhz")
                    .and_then(Value::as_array)
                    .map(|items| {
                        items
                            .iter()
                            .filter_map(|item| number(Some(item)))
                            .filter(|value| *value > 0.0 && value.is_finite())
                            .map(|value| value as u64)
                            .collect()
                    })
                    .unwrap_or_default();
                freqs.sort_unstable();
                freqs.dedup();
                let mut max_khz = number(row.get("maxKhz"))
                    .filter(|value| *value > 0.0 && value.is_finite())
                    .map(|value| value as u64)
                    .unwrap_or(0);
                if max_khz == 0 {
                    max_khz = freqs.last().copied().unwrap_or(0);
                }
                if policy.is_empty() && max_khz == 0 && freqs.is_empty() {
                    continue;
                }
                clusters.push(CpuCluster {
                    policy,
                    max_khz,
                    freqs_khz: freqs,
                });
            }
        }
        self.host.cpu_clusters = clusters;
    }

    /// Applies the bridge's logging diagnostics. A missing or failed read
    /// clears every field and marks logging unavailable so the UI shows
    /// "Unavailable" instead of stale numbers.
    pub fn apply_logging_status(&mut self, value: Option<Value>) {
        let Some(value) = value else {
            self.host.logging_available = false;
            self.host.logd_state.clear();
            self.host.traced_state.clear();
            self.host.statsd_state.clear();
            self.host.auditd_state.clear();
            self.host.printk_levels.clear();
            self.host.dmesg_restrict.clear();
            self.host.tracing_on.clear();
            self.host.persist_logd_size.clear();
            self.host.persist_log_tag.clear();
            self.host.logcat_ring.clear();
            self.host.azenith_log_bytes = 0.0;
            self.host.azenith_log_exists = false;
            return;
        };
        let available = value
            .get("available")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        self.host.logging_available = available;
        if !available {
            self.host.logd_state.clear();
            self.host.traced_state.clear();
            self.host.statsd_state.clear();
            self.host.auditd_state.clear();
            self.host.printk_levels.clear();
            self.host.dmesg_restrict.clear();
            self.host.tracing_on.clear();
            self.host.persist_logd_size.clear();
            self.host.persist_log_tag.clear();
            self.host.logcat_ring.clear();
            self.host.azenith_log_bytes = 0.0;
            self.host.azenith_log_exists = false;
            return;
        }
        self.host.logd_state = text(value.get("logd")).unwrap_or_default();
        self.host.traced_state = text(value.get("traced")).unwrap_or_default();
        self.host.statsd_state = text(value.get("statsd")).unwrap_or_default();
        self.host.auditd_state = text(value.get("auditd")).unwrap_or_default();
        self.host.printk_levels = text(value.get("printk")).unwrap_or_default();
        self.host.dmesg_restrict = text(value.get("dmesgRestrict")).unwrap_or_default();
        self.host.tracing_on = text(value.get("tracingOn")).unwrap_or_default();
        self.host.persist_logd_size = text(value.get("persistLogdSize")).unwrap_or_default();
        self.host.persist_log_tag = text(value.get("persistLogTag")).unwrap_or_default();
        self.host.logcat_ring = text(value.get("logcatG")).unwrap_or_default();
        self.host.azenith_log_bytes = number(value.get("azenithLogBytes"))
            .filter(|bytes| *bytes > 0.0 && bytes.is_finite())
            .unwrap_or(0.0);
        self.host.azenith_log_exists = value
            .get("azenithLogExists")
            .and_then(Value::as_bool)
            .unwrap_or(false);
    }

    fn apply_status_snapshot(&mut self, status: &Value) {
        self.host.game_session = text(status.get("gameSession")).unwrap_or_default();
        self.host.game_mode = text(status.get("gameMode")).unwrap_or_default();
        if let Some(profile) = number(status.get("profile")) {
            let profile = profile as i64;
            if (1..=3).contains(&profile) {
                self.host.profile = profile as u8;
            }
        }
        self.host.battery = number(status.get("battery"))
            .map(|value| value as i32)
            .unwrap_or(-1);
        self.host.temperature = number(status.get("temperature")).unwrap_or(0.0);
        self.host.cpu = number(status.get("cpu"))
            .map(|value| value as i32)
            .unwrap_or(0);
        self.host.ram_used = number(status.get("ramUsedGb")).unwrap_or(0.0);
        self.host.ram_percent = number(status.get("ramPercent"))
            .map(|value| value as i32)
            .unwrap_or(0);
        self.host.uptime = number(status.get("uptime"))
            .map(|value| value as u64)
            .unwrap_or(0);
        self.host.fps = number(status.get("fps")).unwrap_or(0.0);
        self.host.fpsgo_node = number(status.get("fpsgoNode"))
            .map(|value| value as i32)
            .unwrap_or(-1);
        self.host.gpu_freq_mhz = number(status.get("gpuFreq"))
            .filter(|value| *value > 0.0 && value.is_finite())
            .unwrap_or(0.0);
        self.host.gpu_temp = number(status.get("gpuTemp"))
            .filter(|value| *value > 0.0 && value.is_finite())
            .unwrap_or(0.0);
        self.host.swap_total_kb = number(status.get("swapTotalKb")).map(|value| value as u64).unwrap_or(0);
        self.host.swap_free_kb = number(status.get("swapFreeKb")).map(|value| value as u64).unwrap_or(0);
        self.host.zram_disksize_bytes = number(status.get("zramDisksizeBytes")).map(|value| value as u64).unwrap_or(0);
        if let Some(refresh) = number(status.get("refresh")) {
            let refresh = refresh as u32;
            if refresh > 0 {
                self.host.refresh = refresh;
            }
        }
        if self.host.refresh > 0 {
            self.tweaks.refresh = self.host.refresh.to_string();
        }
        self.host.service = status
            .get("service")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        self.host.pid = text(status.get("pid")).unwrap_or_default();
    }

    /* ------------------------------------------------------------------ */
    /* Config to UI                                                        */
    /* ------------------------------------------------------------------ */

    fn load_host_config(&mut self, config: Option<&Value>) {
        // Start from the daemon's own defaults so a sparse config.json (or a
        // config file the daemon has not created yet) never leaves a switch lit
        // for a feature the daemon has off.
        for (ui, default_on) in data::default_toggles() {
            if host::toggle_key(&ui).is_some() {
                self.parity.toggles.insert(ui, default_on);
            }
        }
        let Some(Value::Object(config)) = config else {
            return;
        };
        if config.is_empty() {
            return;
        }

        for ui in data::default_toggles().keys() {
            let Some((key, inverted)) = host::toggle_key(ui) else {
                continue;
            };
            if let Some(raw) = text(config.get(key)) {
                if let Some(value) = bool_value(&raw) {
                    self.parity
                        .toggles
                        .insert(ui.clone(), if inverted { !value } else { value });
                }
            }
        }

        // Keep the app-local toast switch in step with the daemon config the
        // first time it is seen, so the native Android toast never ignores a
        // preference saved by an older build.
        if let Some(on) = self.parity.toggles.get("toastNotifications").copied() {
            if !self.prefs.contains_key("ui.toastNotifications") {
                let raw = if on { "true" } else { "false" };
                self.prefs.insert("ui.toastNotifications".into(), raw.into());
                host::set_pref("ui.toastNotifications", raw);
            }
        }

        if let Some(raw) = text(config.get("gpu_cap")) {
            self.parity.gpu_power_cap = host::gpu_cap_from_config(&raw);
        }
        if let Some(raw) = text(config.get("cpu_big_cap")) {
            self.parity.cpu_big_cap = host::cpu_cap_from_config(&raw);
        }
        if let Some(raw) = text(config.get("cpu_little_cap")) {
            self.parity.cpu_little_cap = host::cpu_cap_from_config(&raw);
        }
        if let Some(value) = number(config.get("thermal_guard_temp")) {
            self.parity.guard_temp = value;
        }
        if let Some(value) = number(config.get("thermal_guard_battery")) {
            self.parity.guard_battery = value;
        }
        if let Some(value) = number(config.get("launch_boost_duration")) {
            self.parity.boost_duration = value;
        }
        if let Some(raw) = text(config.get("logcat_buffer")) {
            self.parity.logcat_buffer = crate::prefs::sanitize_logcat_buffer(&raw);
        }
        if let Some(raw) = text(config.get("logcat_verbosity")) {
            self.parity.logcat_verbosity = crate::prefs::sanitize_logcat_verbosity(&raw);
        }
        if let Some(value) = number(config.get("bypass_chg_threshold")) {
            self.parity.bypass.threshold = value;
        }
        if let Some(value) = number(config.get("auto_cutoff_threshold")) {
            self.parity.bypass.cutoff = value;
        }
        if let Some(raw) = text(config.get("scheme_config")) {
            self.load_host_color(&raw);
        }
        if let Some(raw) = text(config.get("renderer")) {
            let value = host::renderer_from_config(&raw);
            self.parity.render_engine = if self.host.renderer_options.is_empty() {
                value
            } else {
                crate::choices::sanitize_renderer_value(&self.host.renderer_options, &value)
            };
        }
        if let Some(raw) = text(config.get("preload_budget")) {
            self.parity.preload_budget = raw;
        }
        if let Some(raw) = text(config.get("bypass_path")) {
            self.parity.bypass_node = raw;
        }

        let default_cpu = text(config.get("default_cpu_gov")).unwrap_or_default();
        let default_io = text(config.get("default_io")).unwrap_or_default();
        let default_mali = text(config.get("default_mali_gov")).unwrap_or_default();
        for (ui, custom_key, fallback) in [
            ("cpuDefault", "custom_default_cpu_gov", default_cpu.as_str()),
            ("cpuPerformance", "custom_performance_cpu_gov", ""),
            ("cpuPowersave", "custom_powersave_cpu_gov", ""),
            ("ioBalanced", "custom_default_io", default_io.as_str()),
            ("ioPerformance", "custom_performance_io", ""),
            ("ioPowersave", "custom_powersave_io", ""),
            ("gpuBalanced", "custom_default_mali_gov", default_mali.as_str()),
            ("gpuPerformance", "custom_performance_mali_gov", ""),
            ("gpuPowersave", "custom_powersave_mali_gov", ""),
        ] {
            let value = text(config.get(custom_key))
                .filter(|value| !value.is_empty())
                .or_else(|| {
                    if fallback.is_empty() {
                        None
                    } else {
                        Some(fallback.to_string())
                    }
                });
            if let Some(value) = value {
                self.parity.governor.insert(ui.to_string(), value);
            }
        }

        if let Some(raw) = text(config.get("freq_offset")) {
            let offset = if raw.eq_ignore_ascii_case("disabled") {
                100.0
            } else {
                raw.parse::<f64>().unwrap_or(100.0)
            };
            self.parity
                .governor
                .insert("offset".to_string(), offset.to_string());
        }

        self.tweaks.cpu = self
            .parity
            .governor
            .get("cpuDefault")
            .cloned()
            .unwrap_or_else(|| "schedutil".into());
        self.tweaks.gpu = self
            .parity
            .governor
            .get("gpuBalanced")
            .cloned()
            .unwrap_or_else(|| "simple_ondemand".into());
        self.tweaks.io = self
            .parity
            .governor
            .get("ioBalanced")
            .cloned()
            .unwrap_or_else(|| "none".into());
        if let Some(value) = number(config.get("auto_cutoff_threshold")) {
            self.tweaks.charging = format!("{value}");
        }
        self.verify_prefs_pending(config);
    }

    /// Local preferences for controls the daemon does not own.
    pub(crate) fn apply_prefs(&mut self, prefs: Option<&Value>) {
        let Some(Value::Object(map)) = prefs else {
            return;
        };
        // Merge instead of clearing: the local mirror loads first and a host
        // snapshot only overrides the keys it actually contains.
        for (key, value) in map {
            if let Some(text) = text(Some(value)) {
                if key.starts_with("ui.") || key.starts_with("app.") {
                    host::remember_pref(key, Some(&text));
                }
                self.prefs.insert(key.clone(), text);
            }
        }
        let flag = |key: &str| -> Option<bool> {
            map.get(key).and_then(|value| match value {
                Value::String(value) => Some(matches!(value.as_str(), "true" | "1" | "on" | "yes")),
                Value::Bool(value) => Some(*value),
                _ => None,
            })
        };
        if let Some(value) = flag("ui.zram") {
            self.tweaks.zram = value;
        }
        if let Some(value) = flag("ui.zramWriteback") {
            self.tweaks.zram_writeback = value;
        }
        if let Some(value) = flag("ui.batterySaver") {
            self.tweaks.battery_saver = value;
        }
        if let Some(value) = flag("ui.boost") {
            self.advanced.boost = value;
        }
        if let Some(value) = flag("ui.coreIsolation") {
            self.advanced.core_isolation = value;
        }
        if let Some(value) = flag("ui.adb") {
            self.advanced.adb = value;
        }
        if let Some(value) = flag("ui.forceGpu") {
            self.advanced.force_gpu = value;
        }
        if let Some(value) = flag("ui.blurEffects") {
            self.appearance.blur = value;
        }
        if let Some(value) = flag("ui.motion") {
            self.appearance.reduce_motion = value;
        }
        if let Some(value) = flag("ui.navVibrant") {
            self.appearance.nav_vibrant = value;
        }
        if let Some(value) = flag("ui.bannerImage") {
            self.appearance.banner = value;
        }
        if let Some(value) = flag("ui.gameSpaceShortcut") {
            self.parity
                .toggles
                .insert("gameSpaceShortcut".into(), value);
        }
        if let Some(value) = self.prefs.get("ui.swappiness").cloned() {
            if let Ok(value) = value.parse::<f64>() {
                self.advanced.swappiness = value.clamp(0.0, 100.0);
            }
        }
        if let Some(value) = self.prefs.get("ui.scheduler").cloned() {
            self.advanced.scheduler = value;
        }
        if let Some(value) = self.prefs.get("ui.gpuDriver").cloned() {
            self.advanced.gpu_driver = value;
        }
        if let Some(value) = self.prefs.get("ui.colorEngine").cloned() {
            if value == "material-you" || value == "expressive" {
                self.parity.color_engine = value;
            }
        }
        if let Some(value) = self.prefs.get("ui.theme").cloned() {
            if matches!(value.as_str(), "light" | "dark" | "black" | "system" | "auto") {
                self.appearance.theme = value;
            }
        }
        if let Some(value) = self.prefs.get("ui.photoPalette").cloned() {
            self.appearance.photo_palette = data::Palette::decode(&value);
        }
        if let Some(value) = self.prefs.get("ui.photoPaletteFp").cloned() {
            self.appearance.photo_palette_fp = value.parse::<u64>().ok();
        }
        if let Some(value) = self.prefs.get("ui.palette").cloned() {
            let known = matches!(
                value.as_str(),
                "copper" | "periwinkle" | "mint" | "peach" | "rose" | "sky" | "gold"
            );
            if known || (value == "photo" && self.appearance.photo_palette.is_some()) {
                self.appearance.palette = value;
            }
        }
        if let Some(value) = self.prefs.get("ui.corners").cloned() {
            if matches!(value.as_str(), "rounded" | "round" | "smooth" | "soft") {
                // Older builds wrote "round"; the picker and CSS use "rounded".
                self.appearance.corners = if value == "round" {
                    "rounded".to_string()
                } else {
                    value
                };
            }
        }
        if let Some(value) = self.prefs.get("ui.displayName").cloned() {
            let cleaned = value
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            if !cleaned.is_empty() {
                self.more.display_name = cleaned.chars().take(24).collect();
            }
        }
        if let Some(value) = self.prefs.get("ui.navStyle").cloned() {
            if value == "floating" || value == "docked" {
                self.appearance.nav_style = value;
            }
        }
        if let Some(value) = self.prefs.get("ui.tabLabels").cloned() {
            if matches!(value.as_str(), "always" | "selected" | "never") {
                self.appearance.tab_labels = value;
            }
        }
        let number = |key: &str| {
            self.prefs
                .get(key)
                .and_then(|value| value.parse::<f64>().ok())
        };
        if let Some(value) = number("ui.navRadius") {
            self.appearance.nav_radius = value.clamp(0.0, 28.0);
        }
        if let Some(value) = number("ui.navSpacing") {
            self.appearance.nav_spacing = value.clamp(0.0, 200.0);
        }
        if let Some(value) = number("ui.navSize") {
            self.appearance.nav_size = value.clamp(80.0, 140.0);
        }
        if let Some(value) = number("ui.accentIntensity") {
            self.appearance.accent_intensity = value.clamp(0.0, 200.0);
        }
        if let Some(value) = number("ui.textSize") {
            self.appearance.text_size = value.clamp(85.0, 125.0);
        }
        if let Some(value) = number("ui.gradient") {
            self.appearance.gradient = value.clamp(0.0, 100.0);
        }
        // Preferences shape the whole shell, not just these controls. Apply
        // them here so the theme, palette, navigation and colour engine also
        // survive a cold start when root is unavailable.
        self.apply_appearance();
        // Hidden Tweaks and Settings rows/sections follow the mirrored
        // preference store and must survive a late host snapshot merge.
        self.apply_layout_visibility();
    }

    fn load_host_color(&mut self, raw: &str) {
        let parts: Vec<f64> = raw
            .split_whitespace()
            .filter_map(|part| part.parse().ok())
            .collect();
        if parts.len() < 4 {
            return;
        }
        self.parity.color.red = parts[0];
        self.parity.color.green = parts[1];
        self.parity.color.blue = parts[2];
        self.parity.color.saturation = parts[3];
        self.parity.color.preset = ["Default", "Vivid", "Warm", "Cool", "AMOLED"]
            .iter()
            .find(|preset| {
                data::color_preset(preset)
                    .map(|values| {
                        (values[0] - parts[0]).abs() < 1.0
                            && (values[1] - parts[1]).abs() < 1.0
                            && (values[2] - parts[2]).abs() < 1.0
                            && (values[3] - parts[3]).abs() < 1.0
                    })
                    .unwrap_or(false)
            })
            .map(|preset| preset.to_string())
            .unwrap_or_else(|| "Custom".to_string());
    }

    /* ------------------------------------------------------------------ */
    /* App list                                                            */
    /* ------------------------------------------------------------------ */

    fn load_host_applist(&mut self, snapshot: &Value) {
        let applist = snapshot.get("applist").and_then(Value::as_object);
        let installed = snapshot.get("installed").and_then(Value::as_array);
        self.apps_loaded = installed.is_some();
        if applist.is_none() && installed.is_none() {
            return;
        }
        let labels = snapshot.get("labels").and_then(Value::as_object);
        let versions = snapshot.get("versions").and_then(Value::as_object);
        let renderer_choices = self.renderer_options();

        for app in &mut self.apps {
            app.service = false;
            app.overrides.clear();
        }
        let mut known: HashMap<String, usize> = self
            .apps
            .iter()
            .enumerate()
            .map(|(index, app)| (app.pkg.clone(), index))
            .collect();
        let mut seen: HashSet<String> = HashSet::new();

        // Installed launcher apps are the source of truth for the library.
        // Normal startup contains no seeded apps, including in the browser.
        if let Some(installed) = installed {
            for row in installed {
                let Some(pkg) = row.get("pkg").and_then(Value::as_str) else {
                    continue;
                };
                if !pkg.contains('.') {
                    continue;
                }
                let name = row
                    .get("label")
                    .and_then(Value::as_str)
                    .filter(|value| !value.trim().is_empty())
                    .map(str::to_string)
                    .or_else(|| label_for(labels, pkg))
                    .unwrap_or_else(|| prettify_package(pkg));
                let version = row
                    .get("version")
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .or_else(|| label_for(versions, pkg))
                    .unwrap_or_else(|| "—".to_string());
                let category = match row.get("category").and_then(Value::as_str) {
                    Some("game") => "game",
                    Some("media") => "media",
                    _ => "tools",
                };
                let cat = row
                    .get("cat")
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .unwrap_or_else(|| category_title(category).to_string());

                let index = match known.get(pkg).copied() {
                    Some(index) => index,
                    None => {
                        let app = new_app(pkg, name.clone(), version.clone(), category, &cat);
                        self.apps.push(app);
                        let index = self.apps.len() - 1;
                        known.insert(pkg.to_string(), index);
                        index
                    }
                };
                let Some(app) = self.apps.get_mut(index) else {
                    continue;
                };
                app.name = name.clone();
                app.version = version;
                app.category = category.to_string();
                app.cat = cat;
                app.initials = initials(&name);
                seen.insert(pkg.to_string());
            }
        }

        // Configured profiles keep working even if the package is currently
        // missing, so the daemon config stays visible after an uninstall.
        if let Some(applist) = applist {
            for (pkg, value) in applist {
                if !pkg.contains('.') {
                    continue;
                }
                let config = value.as_object();
                let index = if let Some(index) = known.get(pkg).copied() {
                    index
                } else {
                    let name = label_for(labels, pkg).unwrap_or_else(|| prettify_package(pkg));
                    let version = label_for(versions, pkg).unwrap_or_else(|| "—".to_string());
                    let app = new_app(pkg, name.clone(), version, "game", "Game");
                    self.apps.push(app);
                    let index = self.apps.len() - 1;
                    known.insert(pkg.clone(), index);
                    index
                };

                let Some(app) = self.apps.get_mut(index) else {
                    continue;
                };
                app.service = true;
                app.boot = self
                    .prefs
                    .get(&format!("app.boot.{}", app.pkg))
                    .map(|value| matches!(value.as_str(), "true" | "1" | "on" | "yes"))
                    .unwrap_or(false);
                if let Some(config) = config {
                    apply_app_config(app, config);
                    if let Some(value) = app.overrides.get("renderer").cloned() {
                        let sanitized =
                            crate::choices::sanitize_renderer_value(&renderer_choices, &value);
                        app.overrides.insert("renderer".into(), sanitized);
                    }
                }
                seen.insert(pkg.clone());
            }
        }

        // On a real phone, hide anything that is neither installed nor
        // configured instead of showing the demo library. Launcher icons are
        // fetched later, one per timer tick, only while a screen that shows
        // them is open; asking PackageManager for every app synchronously
        // here used to stall the full refresh and the Home first paint.
        if installed.is_some() {
            self.apps.retain(|app| seen.contains(&app.pkg));
        }
    }

    /* ------------------------------------------------------------------ */
    /* Lazy launcher icons                                                 */
    /* ------------------------------------------------------------------ */

    /// Invalidates any queued icon tick and starts a chunked loader when the
    /// screen currently on stage shows app icons. Home never triggers icon
    /// work; visiting Apps, Game Space or an app detail lazily fills the
    /// visible tiles one per tick.
    pub fn schedule_visible_icons(&mut self) {
        self.icon_load_gen = self.icon_load_gen.wrapping_add(1);
        let generation = self.icon_load_gen;
        self.layer_timers.remove("icon-load");
        if !host::present() || self.next_icon_pkg().is_none() {
            return;
        }
        self.queue_icon_tick(generation, 40);
    }

    fn queue_icon_tick(&mut self, generation: u32, delay_ms: u32) {
        let timer = Timeout::new(delay_ms, move || {
            crate::with_app_mut(|app| app.icon_tick(generation));
        });
        self.layer_timers.insert("icon-load".into(), timer);
    }

    fn next_icon_pkg(&self) -> Option<String> {
        if !host::present() || !self.host_live || !self.host.connected {
            return None;
        }
        let mut ordered: Vec<String> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        match self.active_screen.as_str() {
            "apps" => {
                for row in dom::qsa(".app-row[data-app]") {
                    let id = dom::get_attr_el(&row, "data-app").unwrap_or_default();
                    if let Some(app) = self.apps.iter().find(|app| app.id == id) {
                        push_icon_candidate(&mut ordered, &mut seen, &app.pkg);
                    }
                }
                for app in &self.apps {
                    push_icon_candidate(&mut ordered, &mut seen, &app.pkg);
                }
            }
            "gamespace" => {
                for card in dom::qsa(".gs-rail-item[data-gs-launch], .gs-recent-card[data-gs-launch]")
                {
                    let pkg = dom::get_attr_el(&card, "data-gs-launch").unwrap_or_default();
                    push_icon_candidate(&mut ordered, &mut seen, &pkg);
                }
                let mut games: Vec<&AppProfile> =
                    self.apps.iter().filter(|app| app.service).collect();
                games.sort_by(|a, b| {
                    self.last_used
                        .get(&b.id)
                        .copied()
                        .unwrap_or(0)
                        .cmp(&self.last_used.get(&a.id).copied().unwrap_or(0))
                        .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
                });
                for app in games {
                    push_icon_candidate(&mut ordered, &mut seen, &app.pkg);
                }
            }
            "app" => {
                if let Some(app) = self.current_app() {
                    push_icon_candidate(&mut ordered, &mut seen, &app.pkg);
                }
            }
            _ => {}
        }
        ordered.into_iter().find(|pkg| {
            self.apps.iter().any(|app| {
                &app.pkg == pkg
                    && app.icon_data.is_empty()
                    && !self.icon_attempted.contains(pkg.as_str())
            })
        })
    }

    fn icon_tick(&mut self, generation: u32) {
        if generation != self.icon_load_gen {
            return;
        }
        let Some(pkg) = self.next_icon_pkg() else {
            return;
        };
        // Remember the attempt even when the bridge has no icon for this
        // package so an empty result never turns into a retry loop.
        self.icon_attempted.insert(pkg.clone());
        let data = host::app_icon(&pkg);
        if !data.is_empty() {
            let current_id = self.current_app().map(|app| app.id.clone());
            let mut changed: Vec<(String, String)> = Vec::new();
            let mut active_changed = false;
            for app in &mut self.apps {
                if app.pkg == pkg {
                    app.icon_data = data.clone();
                    changed.push((app.id.clone(), app.icon.clone()));
                    if current_id.as_deref() == Some(app.id.as_str()) {
                        active_changed = true;
                    }
                }
            }
            let app_img = format!("<img src=\"{data}\" alt=\"\" loading=\"lazy\">");
            let tile_img = format!("<img src=\"{data}\" alt=\"\">");
            for (id, icon) in &changed {
                for row in dom::qsa(".app-row[data-app]") {
                    if dom::get_attr_el(&row, "data-app").as_deref() != Some(id.as_str()) {
                        continue;
                    }
                    if let Some(el) = dom::qs_within(&row, ".app-icon") {
                        dom::set_attr_el(&el, "class", &format!("app-icon {icon} has-img"));
                        dom::set_html_el(&el, &app_img);
                    }
                }
            }
            for card in dom::qsa(".gs-rail-item[data-gs-launch]") {
                if dom::get_attr_el(&card, "data-gs-launch").as_deref() != Some(pkg.as_str()) {
                    continue;
                }
                if let Some(tile) = dom::qs_within(&card, ".gs-game-tile") {
                    dom::add_class(&tile, "has-img");
                    dom::set_html_el(&tile, &tile_img);
                }
            }
            for card in dom::qsa(".gs-recent-card[data-gs-launch]") {
                if dom::get_attr_el(&card, "data-gs-launch").as_deref() != Some(pkg.as_str()) {
                    continue;
                }
                if let Some(icon_el) = dom::qs_within(&card, ".gs-recent-icon") {
                    dom::add_class(&icon_el, "has-img");
                    dom::set_html_el(&icon_el, &tile_img);
                }
            }
            if active_changed {
                self.populate_app();
            }
        }
        if generation == self.icon_load_gen && self.next_icon_pkg().is_some() {
            self.queue_icon_tick(generation, 30);
        }
    }

    /* ------------------------------------------------------------------ */
    /* Telemetry                                                           */
    /* ------------------------------------------------------------------ */

    pub fn host_pending(&self) -> bool {
        host::present() && !self.host_live && !self.host_cached
    }

    pub fn host_cached_mode(&self) -> bool {
        host::present() && self.host_cached && self.host.connected
    }

    fn cached_age_label(&self) -> String {
        crate::home_cache::format_age(self.host_cached_at, js_sys::Date::now())
    }

    /// Renders the Home telemetry cards from the current host state. Only a
    /// live connected read appends a sparkline sample; cached hydration and
    /// any pending first read never invent samples.
    pub fn render_host_telemetry(&mut self) {
        if !host::present() {
            return;
        }
        let push_sample = !self.host_cached && self.host.connected;
        self.render_host_telemetry_view(push_sample);
    }

    fn render_host_pending(&self) {
        dom::set_text("#homeGameSession", "Checking game session");
        dom::set_text("#homeGameMode", "Live daemon profile unavailable");
        self.render_host_identity();
        dom::set_html(
            "#homeServiceChip",
            "<span class=\"dot amber\"></span> Checking root",
        );
        for (selector, value) in [
            ("#homeCpuValue", "—"),
            ("#homeCpuSub", "Waiting for host"),
            ("#homeTempValue", "—"),
            ("#homeTempSub", "Waiting for host"),
            ("#homeRamValue", "—"),
            ("#homeRamSub", "Waiting for host"),
            ("#homeRefreshValue", "—"),
        ] {
            dom::set_text(selector, value);
        }
        reset_telemetry_visuals();
        dom::set_text("#homeTelemetrySamples", "Waiting for host");
        for element in dom::qsa("[data-banner-el='status'] .banner-status") {
            dom::set_html_el(
                &element,
                "<span class=\"dot amber\"></span> Checking host",
            );
        }
        for element in dom::qsa("[data-banner-el='alive'] .chip") {
            dom::set_html_el(
                &element,
                "<span class=\"dot amber\"></span>Checking daemon",
            );
        }
        for element in dom::qsa("[data-banner-el='kernel'] .chip") {
            dom::set_html_el(
                &element,
                "<span class=\"dot amber\"></span>Checking root",
            );
        }
        self.render_host_gate();
    }

    pub fn render_host_telemetry_view(&mut self, push_sample: bool) {
        if self.host_pending() {
            self.render_host_pending();
            return;
        }
        let cached = self.host_cached_mode();
        dom::set_text(
            "#homeGameSession",
            if cached {
                "Game status unavailable · cached readings"
            } else if !self.host.connected || !self.host.root {
                "Game status requires the rooted Android app"
            } else if !self.host.service {
                "Game status unavailable · daemon offline"
            } else if self.host.game_session.is_empty() {
                "Game status unavailable"
            } else {
                &self.host.game_session
            },
        );
        dom::set_text(
            "#homeGameMode",
            if cached || !self.host.connected || !self.host.root || !self.host.service {
                "Live daemon profile unavailable"
            } else {
                &self.host.game_mode
            },
        );
        let cached_age = if cached {
            self.cached_age_label()
        } else {
            String::new()
        };
        if push_sample {
            if self.host.connected {
                let cpu = self.host.cpu.clamp(0, 100) as f64;
                let temp = if self.host.temperature.is_finite() {
                    self.host.temperature
                } else {
                    0.0
                };
                let ram = if self.host.ram_percent > 0 {
                    Some(self.host.ram_percent.clamp(0, 100) as f64)
                } else {
                    None
                };
                self.telemetry_history.push(cpu, temp, ram);
            } else {
                self.telemetry_history.clear();
            }
        }

        let host = &self.host;
        self.render_host_identity();

        if !host.connected {
            dom::set_html(
                "#homeServiceChip",
                "<span class=\"dot\" style=\"background:var(--red,#ff5a5f)\"></span> Root offline",
            );
            for (selector, value) in [
                ("#homeCpuValue", "—"),
                ("#homeCpuSub", "Root access required"),
                ("#homeTempValue", "—"),
                ("#homeTempSub", "Root access required"),
                ("#homeRamValue", "—"),
                ("#homeRamSub", "Root access required"),
                ("#homeRefreshValue", "—"),
            ] {
                dom::set_text(selector, value);
            }
            reset_telemetry_visuals();
            for element in dom::qsa("[data-banner-el='status'] .banner-status") {
                dom::set_html_el(
                    &element,
                    "<span class=\"dot\" style=\"background:var(--red,#ff5a5f)\"></span> Root required",
                );
            }
            for element in dom::qsa("[data-banner-el='alive'] .chip") {
                dom::set_html_el(
                    &element,
                    "<span class=\"dot\" style=\"background:var(--red,#ff5a5f)\"></span> Waiting for root",
                );
            }
            for element in dom::qsa("[data-banner-el='kernel'] .chip") {
                dom::set_html_el(
                    &element,
                    "<span class=\"dot\" style=\"background:var(--red,#ff5a5f)\"></span> Root required",
                );
            }
            self.render_host_gate();
            return;
        }

        self.render_monitor(cached, &cached_age);
        self.render_host_gate();
    }

    /// The web preview supplies its own history. No synthetic sample ever
    /// goes through the host sync, cache, connection or capability checks.
    pub(crate) fn render_monitor(&self, cached: bool, cached_age: &str) {
        let host = &self.host;
        dom::set_text("#homeCpuValue", &format!("{}%", host.cpu.max(0)));
        dom::set_text(
            "#homeCpuSub",
            &format!(
                "{} cores · {}",
                host.cores,
                if host.fps > 0.0 {
                    format!("{:.0} fps", host.fps)
                } else if host.cpu < 35 {
                    "idle".to_string()
                } else if host.cpu < 70 {
                    "busy".to_string()
                } else {
                    "loaded".to_string()
                }
            ),
        );
        dom::set_text(
            "#homeTempValue",
            &if host.temperature > 0.0 {
                format!("{:.0}°C", host.temperature)
            } else {
                "—".into()
            },
        );
        dom::set_text(
            "#homeTempSub",
            if host.temperature >= 55.0 {
                "Hot · throttling likely"
            } else if host.temperature >= 45.0 {
                "Warm · guard watching"
            } else if host.temperature > 0.0 {
                "Cool · no throttling"
            } else {
                "Sensor unavailable"
            },
        );
        if host.ram_percent > 0 || host.ram_used > 0.0 {
            dom::set_text("#homeRamValue", &format!("{:.1} GB", host.ram_used));
            dom::set_text("#homeRamSub", &format!("{}% used", host.ram_percent));
        } else {
            dom::set_text("#homeRamValue", "—");
            dom::set_text("#homeRamSub", "Sensor unavailable");
        }

        if let Some(metric) = dom::qs(".telemetry .metric[data-metric=\"temp\"]") {
            dom::toggle_class(&metric, "is-hot", host.temperature >= 55.0);
            dom::toggle_class(
                &metric,
                "is-warm",
                host.temperature >= 45.0 && host.temperature < 55.0,
            );
            dom::toggle_class(
                &metric,
                "is-cool",
                host.temperature > 0.0 && host.temperature < 45.0,
            );
        }

        let history = &self.telemetry_history;
        render_spark(
            "homeCpuSpark",
            "homeCpuSparkLine",
            "homeCpuSparkArea",
            &history.cpu,
            0.0,
            100.0,
            10.0,
        );
        if host.temperature > 0.0 {
            render_spark(
                "homeTempSpark",
                "homeTempSparkLine",
                "homeTempSparkArea",
                &history.temp,
                0.0,
                120.0,
                3.0,
            );
        } else {
            clear_spark("homeTempSpark", "homeTempSparkLine", "homeTempSparkArea");
        }
        if host.ram_percent > 0 || host.ram_used > 0.0 {
            render_spark(
                "homeRamSpark",
                "homeRamSparkLine",
                "homeRamSparkArea",
                &history.ram,
                0.0,
                100.0,
                10.0,
            );
        } else {
            clear_spark("homeRamSpark", "homeRamSparkLine", "homeRamSparkArea");
        }
        let samples = history.cpu.len();
        dom::set_text(
            "#homeTelemetrySamples",
            &if cached {
                format!("Last known · {cached_age}")
            } else {
                match samples {
                    0 => String::new(),
                    1 => "1 sample".to_string(),
                    n => format!("{n} samples"),
                }
            },
        );
        for pill in dom::qsa("[data-gs-battery]") {
            dom::set_text_el(
                &pill,
                &if host.battery >= 0 {
                    format!("{}%", host.battery)
                } else {
                    "—".into()
                },
            );
        }
        for pill in dom::qsa("[data-gs-temp]") {
            dom::set_text_el(
                &pill,
                &if host.temperature > 0.0 {
                    format!("{:.0}°", host.temperature)
                } else {
                    "—".into()
                },
            );
        }
        if let Some(battery) = dom::by_id("homeBattery") {
            let state = if host.battery < 0 {
                "unknown"
            } else if host.battery <= 15 {
                "low"
            } else if host.battery <= 35 {
                "mid"
            } else {
                "ok"
            };
            dom::set_attr_el(&battery, "data-state", state);
        }
        dom::set_text(
            "#homeBatteryValue",
            &if host.battery >= 0 {
                format!("{}%", host.battery.clamp(0, 100))
            } else {
                "—".into()
            },
        );
        dom::set_style_sel(
            "#homeBatteryFill",
            "width",
            &format!("{}%", host.battery.clamp(0, 100)),
        );
        if host.refresh > 0 {
            dom::set_text("#homeRefreshValue", &format!("{} Hz", host.refresh));
        } else {
            dom::set_text("#homeRefreshValue", "—");
        }
        if !host.connected {
            return;
        }
        if cached {
            dom::set_html(
                "#homeServiceChip",
                &format!("<span class=\"dot amber\"></span> Last known · {cached_age}"),
            );
        } else {
            dom::set_html(
                "#homeServiceChip",
                if host.service {
                    "<span class=\"dot green\"></span> Service active"
                } else {
                    "<span class=\"dot\" style=\"background:var(--red,#ff5a5f)\"></span> Service offline"
                },
            );
        }

        let profile = match host.profile {
            1 => "Performance",
            3 => "Eco",
            _ => "Balanced",
        };
        let uptime = format_uptime(host.uptime);
        for element in dom::qsa("[data-banner-el='status'] .banner-status") {
            let html = if cached {
                format!(
                    "<span class=\"dot amber\"></span> {profile} <span class=\"sep\"></span> Last known · {cached_age}"
                )
            } else {
                format!(
                    "<span class=\"dot green\"></span> {profile} <span class=\"sep\"></span> {uptime}"
                )
            };
            dom::set_html_el(&element, &html);
        }
        for element in dom::qsa("[data-banner-el='alive'] .chip") {
            let html = if cached {
                if host.service {
                    "<span class=\"dot amber\"></span>Daemon · last known".to_string()
                } else {
                    "<span class=\"dot amber\"></span>Daemon offline · last known".to_string()
                }
            } else if host.service {
                "<span class=\"dot green\"></span>Alive · daemon".to_string()
            } else {
                "<span class=\"dot\" style=\"background:var(--red,#ff5a5f)\"></span>Daemon stopped"
                    .to_string()
            };
            dom::set_html_el(&element, &html);
        }
        for element in dom::qsa("[data-banner-el='kernel'] .chip") {
            dom::set_html_el(
                &element,
                if cached {
                    "<span class=\"dot amber\"></span>Kernel · last known"
                } else {
                    "<span class=\"dot green\"></span>Kernel active"
                },
            );
        }
    }

    /// Device identity and version strings come from the shell, not from the
    /// demo markup. Without this the app keeps showing the values it shipped
    /// with, which makes a working install look stale.
    pub(crate) fn render_host_identity(&self) {
        if self.host_pending() {
            dom::set_text("#homeRootManager", "Checking root");
            dom::set_text("#homeRootSub", "Waiting for host");
            return;
        }
        let host = &self.host;
        dom::set_text(
            "#homeSocValue",
            if host.soc_model.is_empty() {
                "—"
            } else {
                host.soc_model.as_str()
            },
        );
        dom::set_text(
            "#homeDisplayValue",
            if host.display.is_empty() {
                "—"
            } else {
                host.display.as_str()
            },
        );
        dom::set_text(
            "#homeKernelValue",
            if host.kernel.is_empty() {
                "—"
            } else {
                host.kernel.as_str()
            },
        );
        let manager = host.root_manager.trim();
        let known_manager = !manager.is_empty() && !manager.eq_ignore_ascii_case("unknown");
        // The 24 px value is the state, not the manager name: a long manager
        // label used to collide with the chevron. The manager moves to the
        // supporting line.
        let device = if host.android.is_empty() {
            "Android version unavailable".to_string()
        } else {
            format!("Android {}", host.android)
        };
        let sub = if known_manager {
            format!("{manager} · {device}")
        } else {
            device
        };
        dom::set_text(
            "#homeRootManager",
            if host.root { "Granted" } else { "Not granted" },
        );
        dom::set_text("#homeRootSub", &sub);
        if !host.model.is_empty() {
            dom::set_text("#homeDeviceName", &host.model);
        }
        dom::set_text(
            "#settingsDeviceSub",
            &format!(
                "{} · Android {}",
                if host.model.is_empty() { "—" } else { host.model.as_str() },
                if host.android.is_empty() { "—" } else { host.android.as_str() }
            ),
        );
        dom::set_text(
            "#settingsSocValue",
            if host.soc_model.is_empty() {
                "—"
            } else {
                host.soc_model.as_str()
            },
        );
        if let Some(chip) = dom::by_id("settingsRootChip") {
            dom::remove_class(&chip, "chip-green");
            dom::remove_class(&chip, "chip-red");
            dom::remove_class(&chip, "chip-dim");
            if host.root {
                dom::add_class(&chip, "chip-green");
            } else {
                dom::add_class(&chip, "chip-red");
            }
            dom::set_text_el(&chip, if host.root { "Granted" } else { "Not granted" });
        }
        dom::set_text(
            "#settingsPackage",
            if host.app_package.is_empty() {
                "—"
            } else {
                host.app_package.as_str()
            },
        );
        dom::set_text(
            "#settingsVersionCode",
            &host.app_version_code.to_string(),
        );
        dom::set_text("#cacheValue", &self.cache);
        dom::set_text(
            "#settingsBuildDate",
            if host.app_updated.is_empty() {
                "—"
            } else {
                host.app_updated.as_str()
            },
        );
        dom::set_text(
            "#settingsIdentitySub",
            &format!(
                "v{} · {}",
                if host.app_version.is_empty() {
                    "—"
                } else {
                    host.app_version.as_str()
                },
                if host.model.is_empty() {
                    "—"
                } else {
                    host.model.as_str()
                }
            ),
        );
        dom::set_text(
            "#settingsVersionValue",
            if host.app_version.is_empty() {
                "—"
            } else {
                host.app_version.as_str()
            },
        );
        dom::set_text(
            "#settingsChangelogVersion",
            if host.app_version.is_empty() {
                "—"
            } else {
                host.app_version.as_str()
            },
        );
        let version = if host.app_version.is_empty() {
            "Stellarium".to_string()
        } else {
            format!("Version {} ({})", host.app_version, host.app_version_code)
        };
        let version = if host.engine_code.is_empty() {
            version
        } else {
            format!("{version} · Module {}", host.engine_code)
        };
        dom::set_text("#aboutVersion", &version);
    }

    /// The gate is the difference between "broken" and "needs permission".
    /// It stays hidden in the browser build because refresh_host never runs.
    fn render_host_gate(&self) {
        let Some(gate) = dom::qs("#hostGate") else {
            return;
        };
        // Before a live read lands, a cached or pending screen must not claim
        // root is missing or the daemon is down; wait for the real probe.
        if host::present() && !self.host_live {
            dom::set_hidden_el(&gate, true);
            return;
        }
        if self.host.connected && self.host.service {
            dom::set_hidden_el(&gate, true);
            return;
        }
        dom::set_hidden_el(&gate, false);
        dom::set_html(
            "#hostGateMascot",
            &dom::mascot_svg("offline", "host-gate-mascot"),
        );
        if !self.host.connected {
            dom::set_text("#hostGateTitle", "Root access required");
            dom::set_text(
                "#hostGateBody",
                "Open your root manager → Superuser → Stellarium → Allow root, then tap Retry. Without root the app cannot read the daemon.",
            );
            dom::set_hidden("#hostGateStart", true);
            dom::set_hidden("#hostGateRoot", false);
        } else {
            dom::set_text("#hostGateTitle", "Daemon offline");
            dom::set_text(
                "#hostGateBody",
                "Root is granted, but sys.azenith-service is not running. Start it here; if it stays offline, reboot and check the module Action output.",
            );
            dom::set_hidden("#hostGateStart", false);
            dom::set_hidden("#hostGateRoot", true);
        }
    }

    /* ------------------------------------------------------------------ */
    /* UI to daemon pushes                                                 */
    /* ------------------------------------------------------------------ */

    /// Pushes a toggle to the daemon and its immediate apply/restore command.
    /// Returns false when either the config write or the device apply failed
    /// so callers can keep the switch at its real state instead of lighting a
    /// change the device rejected.
    pub fn push_toggle(&self, ui: &str, on: bool) -> bool {
        let Some((key, inverted)) = host::toggle_key(ui) else {
            // App-local switch (launcher icon, shortcut, …): nothing to push.
            return true;
        };
        if !self.host.connected {
            return true;
        }
        if !host::set_config_bool(key, if inverted { !on } else { on }) {
            return false;
        }
        if let Some(command) = host::toggle_command(ui) {
            if !host::profilesettings(command, if on { "1" } else { "0" }) {
                // The device rejected the apply. Callers only push keys whose
                // value changed, so the previous value is the opposite of the
                // requested one; roll config.json back so it stays truthful.
                let previous = !on;
                let _ = host::set_config_bool(key, if inverted { !previous } else { previous });
                return false;
            }
        }
        true
    }

    pub fn push_app_resolution(&self) {
        if !self.host.connected {
            return;
        }
        let Some(app) = self.current_app() else {
            return;
        };
        if !app.service {
            return;
        }
        let value = if app.res >= 99.5 {
            "default".to_string()
        } else {
            format!("{:.2}", app.res / 100.0)
        };
        host::set_app_config(&app.pkg, "resolution_downscale", &value);
        host::set_app_config(&app.pkg, "resolution_fps", &format!("{:.0}", app.fps));
    }

    pub fn push_app_fps(&self) {
        if !self.host.connected {
            return;
        }
        let Some(app) = self.current_app() else {
            return;
        };
        if !app.service {
            return;
        }
        host::set_app_config(&app.pkg, "resolution_fps", &format!("{:.0}", app.fps));
        let downscale = if app.res >= 99.5 {
            "default".to_string()
        } else {
            format!("{:.2}", app.res / 100.0)
        };
        host::set_app_config(&app.pkg, "resolution_downscale", &downscale);
    }

    pub fn push_freq_offset(&self) {
        if !self.host.connected {
            return;
        }
        let offset = self
            .parity
            .governor
            .get("offset")
            .and_then(|value| value.parse::<f64>().ok())
            .unwrap_or(100.0);
        let value = if offset >= 99.5 {
            "Disabled".to_string()
        } else {
            format!("{offset:.0}")
        };
        host::set_config("freq_offset", &value);
        // Mirror the daemon's own transition logic: the balance pass only owns
        // the clock ceiling while Balanced or Eco is active and the screen is
        // on. Applying it in Performance would undo that profile's freq locks.
        if matches!(self.host.profile, 2 | 3) {
            host::profilesettings("applyfreqbalance", "");
        }
    }

    pub fn push_bypass(&self) {
        if !self.host.connected {
            return;
        }
        host::set_config(
            "bypass_chg_threshold",
            &format!("{:.0}", self.parity.bypass.threshold),
        );
        host::set_config(
            "auto_cutoff_threshold",
            &format!("{:.0}", self.parity.bypass.cutoff),
        );
    }

    pub fn push_guard(&self) {
        if !self.host.connected {
            return;
        }
        host::set_config(
            "thermal_guard_temp",
            &format!("{:.0}", self.parity.guard_temp),
        );
        host::set_config(
            "thermal_guard_battery",
            &format!("{:.0}", self.parity.guard_battery),
        );
        host::set_config(
            "launch_boost_duration",
            &format!("{:.0}", self.parity.boost_duration),
        );
    }

    pub fn push_color_scheme(&self) {
        if !self.host.connected {
            return;
        }
        let color = &self.parity.color;
        let value = format!(
            "{:.0} {:.0} {:.0} {:.0}",
            color.red, color.green, color.blue, color.saturation
        );
        host::set_config("scheme_config", &value);
        host::apply_color(
            color.red.round() as i32,
            color.green.round() as i32,
            color.blue.round() as i32,
            color.saturation.round() as i32,
        );
    }

    /// Apply one of the three AZenith profiles. A manual pick leaves auto mode
    /// first because the daemon rejects `--profile` while auto mode is on.
    pub fn push_profile(&mut self, key: &str) -> bool {
        let number = host::profile_number(key);
        let mut applied = false;
        if self.host.connected {
            let manual = self
                .parity
                .toggles
                .get("disableAutoMode")
                .copied()
                .unwrap_or(false);
            if !manual {
                if host::set_config_bool("auto_mode", false) {
                    self.parity.toggles.insert("disableAutoMode".into(), true);
                }
            }
            applied = host::apply_profile(number);
            if applied {
                self.host.profile = number;
            }
        } else {
            self.host.profile = number;
        }
        self.tweaks.thermal = match number {
            1 => "performance".to_string(),
            3 => "battery".to_string(),
            _ => "balanced".to_string(),
        };
        self.render_tweaks();
        self.render_parity_summaries();
        self.render_game_space();
        if crate::preview::active() {
            self.next_preview_sample();
        }
        self.sync_status_notification();
        applied
    }

    /// Posts the ongoing daemon/profile card through the Android shell.
    pub fn sync_status_notification(&self) {
        // Without root the daemon state cannot be read, so a "stopped" card
        // would be a guess. Leave the last known card alone instead.
        if !host::present() || !self.host.root {
            return;
        }
        host::update_status_notification(self.host.profile, self.host.service);
    }
}

/* ---------------------------------------------------------------------- */
/* Home telemetry visuals: sparklines and battery footer                   */
/* ---------------------------------------------------------------------- */

fn apply_spark(svg_id: &str, line_id: &str, area_id: &str, line: &str, area: &str) {
    dom::set_attr(&format!("#{line_id}"), "d", line);
    dom::set_attr(&format!("#{area_id}"), "d", area);
    if let Some(svg) = dom::by_id(svg_id) {
        dom::toggle_class(&svg, "is-empty", line.is_empty());
    }
}

fn render_spark(
    svg_id: &str,
    line_id: &str,
    area_id: &str,
    series: &VecDeque<f64>,
    lo_bound: f64,
    hi_bound: f64,
    min_span: f64,
) {
    let (line, area) = spark_paths(series, lo_bound, hi_bound, min_span);
    apply_spark(svg_id, line_id, area_id, &line, &area);
}

fn clear_spark(svg_id: &str, line_id: &str, area_id: &str) {
    apply_spark(svg_id, line_id, area_id, "", "");
}

fn reset_telemetry_visuals() {
    clear_spark("homeCpuSpark", "homeCpuSparkLine", "homeCpuSparkArea");
    clear_spark("homeTempSpark", "homeTempSparkLine", "homeTempSparkArea");
    clear_spark("homeRamSpark", "homeRamSparkLine", "homeRamSparkArea");
    if let Some(metric) = dom::qs(".telemetry .metric[data-metric=\"temp\"]") {
        for class in ["is-cool", "is-warm", "is-hot"] {
            dom::remove_class(&metric, class);
        }
    }
    if let Some(battery) = dom::by_id("homeBattery") {
        dom::set_attr_el(&battery, "data-state", "unknown");
    }
    dom::set_text("#homeBatteryValue", "—");
    dom::set_style_sel("#homeBatteryFill", "width", "0%");
    dom::set_text("#homeTelemetrySamples", "");
}

/// Builds a 64×18 SVG polyline and area fill from real samples. The vertical
/// domain auto-fits the visible window (with a minimum span so noise does not
/// look like a spike) and stays inside the metric's physical bounds.
fn spark_paths(
    series: &VecDeque<f64>,
    lo_bound: f64,
    hi_bound: f64,
    min_span: f64,
) -> (String, String) {
    let n = series.len();
    if n == 0 {
        return (String::new(), String::new());
    }
    let mut min = f64::INFINITY;
    let mut max = f64::NEG_INFINITY;
    for &value in series {
        if value.is_finite() {
            min = min.min(value);
            max = max.max(value);
        }
    }
    if !min.is_finite() || !max.is_finite() {
        return (String::new(), String::new());
    }
    let span = ((max - min) * 1.4).max(min_span).max(f64::EPSILON);
    let mid = (max + min) / 2.0;
    let mut lo = mid - span / 2.0;
    let mut hi = mid + span / 2.0;
    if lo < lo_bound {
        hi += lo_bound - lo;
        lo = lo_bound;
    }
    if hi > hi_bound {
        lo -= hi - hi_bound;
        hi = hi_bound;
    }
    let lo = lo.max(lo_bound);
    let hi = hi.max(lo + f64::EPSILON);
    let width = 64.0;
    let top = 2.0;
    let bottom = 16.0;
    let y_for = |value: f64| {
        let t = ((value - lo) / (hi - lo)).clamp(0.0, 1.0);
        bottom - t * (bottom - top)
    };
    if n == 1 {
        // One real sample: a short dash at the live edge, never a fake trend.
        let y = y_for(series[0]);
        return (format!("M58.0 {y:.1} L64.0 {y:.1}"), String::new());
    }
    let mut line = String::new();
    for (index, &value) in series.iter().enumerate() {
        let x = index as f64 / (n - 1) as f64 * width;
        let y = y_for(value);
        if index == 0 {
            line.push_str(&format!("M{x:.1} {y:.1}"));
        } else {
            line.push_str(&format!(" L{x:.1} {y:.1}"));
        }
    }
    let area = format!("{line} L64.0 18.0 L0.0 18.0 Z");
    (line, area)
}

fn push_icon_candidate(ordered: &mut Vec<String>, seen: &mut HashSet<String>, pkg: &str) {
    if pkg.is_empty() || !pkg.contains('.') {
        return;
    }
    if seen.insert(pkg.to_string()) {
        ordered.push(pkg.to_string());
    }
}

fn apply_app_config(app: &mut AppProfile, config: &Map<String, Value>) {
    for (config_key, value) in config {
        let raw = text(Some(value)).unwrap_or_default();
        if raws_default(&raw) {
            continue;
        }
        if let Some((ui_key, ui_value)) = host::app_config_to_override(config_key, &raw) {
            app.overrides.insert(ui_key.to_string(), ui_value);
        }
        match config_key.as_str() {
            "resolution_downscale" => {
                if let Ok(factor) = raw.parse::<f64>() {
                    app.res = (factor * 100.0).clamp(10.0, 100.0);
                }
            }
            "resolution_fps" => {
                if let Ok(fps) = raw.parse::<f64>() {
                    app.fps = fps.clamp(30.0, 165.0);
                }
            }
            "bypass_charging" => {
                app.bypass = bool_value(&raw).unwrap_or(false);
            }
            _ => {}
        }
    }
}

fn raws_default(raw: &str) -> bool {
    raw.trim().is_empty() || raw.eq_ignore_ascii_case("default")
}

fn text(value: Option<&Value>) -> Option<String> {
    match value? {
        Value::String(value) => Some(value.clone()),
        Value::Bool(value) => Some(if *value { "true" } else { "false" }.to_string()),
        Value::Number(value) => Some(value.to_string()),
        _ => None,
    }
}

fn number(value: Option<&Value>) -> Option<f64> {
    match value? {
        Value::Number(value) => value.as_f64(),
        Value::String(value) => value.trim().parse().ok(),
        Value::Bool(value) => Some(if *value { 1.0 } else { 0.0 }),
        _ => None,
    }
}

fn strings(value: Option<&Value>) -> Vec<String> {
    value
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

fn bool_value(raw: &str) -> Option<bool> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "true" | "1" | "on" | "yes" | "enabled" => Some(true),
        "false" | "0" | "off" | "no" | "disabled" => Some(false),
        _ => None,
    }
}

fn prettify_package(pkg: &str) -> String {
    let last = pkg.rsplit('.').next().unwrap_or(pkg);
    let mut chars = last.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => pkg.to_string(),
    }
}

fn label_for(map: Option<&Map<String, Value>>, pkg: &str) -> Option<String> {
    map?.get(pkg)?.as_str().map(str::to_string)
}

fn category_title(category: &str) -> &'static str {
    match category {
        "game" => "Game",
        "media" => "Media",
        _ => "Tools",
    }
}

fn new_app(pkg: &str, name: String, version: String, category: &str, cat: &str) -> AppProfile {
    AppProfile {
        id: pkg.to_string(),
        name: name.clone(),
        pkg: pkg.to_string(),
        version,
        cat: cat.to_string(),
        category: category.to_string(),
        icon: "gen".into(),
        icon_data: String::new(),
        initials: initials(&name),
        fps: 60.0,
        res: 100.0,
        graphics: "Balanced".into(),
        texture: "High".into(),
        bypass: false,
        boot: false,
        service: false,
        ue4: false,
        overrides: HashMap::new(),
    }
}

fn initials(name: &str) -> String {
    let mut out = String::new();
    for word in name.split_whitespace().take(2) {
        if let Some(first) = word.chars().next() {
            out.extend(first.to_uppercase());
        }
    }
    if out.is_empty() {
        name.chars().take(2).collect::<String>().to_uppercase()
    } else {
        out
    }
}

fn format_uptime(seconds: u64) -> String {
    let hours = seconds / 3600;
    let minutes = (seconds % 3600) / 60;
    if hours > 0 {
        format!("{hours}h {minutes}m")
    } else {
        format!("{minutes}m")
    }
}

#[cfg(test)]
mod app_list_tests {
    use crate::state::App;
    use serde_json::json;

    #[test]
    fn installed_apps_replace_empty_startup_without_a_name_blacklist() {
        let mut app = App::new();
        app.load_host_applist(&json!({
            "installed": [
                {"pkg": "com.moonlight.stream", "label": "Moonlight", "category": "tools"},
                {"pkg": "com.nvidia.geforcenow", "label": "GeForce NOW", "category": "game"},
                {"pkg": "com.github.kr328.clash", "label": "Clash", "category": "tools"},
                {"pkg": "com.example.realapp", "label": "Real app", "category": "tools"}
            ],
            "applist": {}
        }));
        assert!(app.apps_loaded);
        assert_eq!(app.apps.len(), 4);
        assert!(app.apps.iter().any(|app| app.pkg == "com.example.realapp"));
        assert!(app.apps.iter().any(|app| app.pkg == "com.moonlight.stream"));
        assert!(app
            .apps
            .iter()
            .any(|app| app.pkg == "com.nvidia.geforcenow"));
        assert!(app
            .apps
            .iter()
            .any(|app| app.pkg == "com.github.kr328.clash"));
        assert!(app.current_app_id.is_none());
        assert!(app.current_app().is_some());

        app.load_host_applist(&json!({"installed": [], "applist": {}}));
        assert!(app.apps_loaded);
        assert!(app.apps.is_empty());
        assert!(app.current_app().is_none());

        app.load_host_applist(&json!({}));
        assert!(!app.apps_loaded);
        assert!(app.apps.is_empty());
    }

    #[test]
    fn configured_real_profiles_remain_visible_without_an_installed_entry() {
        let mut app = App::new();
        app.load_host_applist(&json!({
            "applist": {"com.moonlight.stream": {}}
        }));
        assert!(!app.apps_loaded);
        assert_eq!(app.apps.len(), 1);
        assert_eq!(app.apps[0].pkg, "com.moonlight.stream");
        assert!(app.apps[0].service);
    }
}
