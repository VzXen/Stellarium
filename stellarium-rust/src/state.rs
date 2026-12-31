use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

use gloo_timers::callback::Timeout;
use serde::{Deserialize, Serialize};
use web_sys::Element;

use crate::data;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BannerConf {
    pub x: f64,
    pub y: f64,
    pub on: bool,
    pub opacity: f64,
    pub z: i32,
}

impl Default for BannerConf {
    fn default() -> Self {
        Self {
            x: 50.0,
            y: 50.0,
            on: true,
            opacity: 1.0,
            z: 0,
        }
    }
}

/// One completed game session written by the AZenith daemon to
/// `session_history.json`. Negative numbers and nulls mean "not reported";
/// they are never displayed as real readings.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct SessionRecord {
    pub pkg: String,
    pub label: String,
    pub started: u64,
    pub ended: u64,
    pub duration: u64,
    pub profile: String,
    /// Average FPS; negative means unavailable.
    pub fps_avg: i64,
    /// Minimum FPS; negative means unavailable.
    pub fps_min: i64,
    pub low1: Option<f64>,
    pub low01: Option<f64>,
    pub jank: Option<u64>,
    /// Peak SoC temperature in tenths of a degree Celsius; -1 is unavailable.
    pub cpu_max: i64,
    pub bat_start: Option<i64>,
    pub bat_end: Option<i64>,
    pub bat_delta: Option<i64>,
    pub boost_secs: u64,
    /// Average TCP probe latency in milliseconds during the session.
    pub ping_avg: Option<u32>,
    pub ping_min: Option<u32>,
    pub ping_max: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CustomText {
    pub id: String,
    pub text: String,
    pub x: f64,
    pub y: f64,
    pub base_x: f64,
    pub base_y: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TextStyle {
    pub font: String,
    pub size: f64,
}

/// Everything a Banner Studio edit can change, captured for undo and redo.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BannerSnapshot {
    pub layout: HashMap<String, BannerConf>,
    pub custom_texts: Vec<CustomText>,
    pub text_styles: HashMap<String, TextStyle>,
    pub text_seq: u32,
}

impl Default for BannerSnapshot {
    fn default() -> Self {
        Self {
            layout: data::default_banner_layout(),
            custom_texts: Vec::new(),
            text_styles: HashMap::new(),
            text_seq: 0,
        }
    }
}

/// Bounded undo/redo history for Banner Studio edits. Edits that end up
/// identical to their starting snapshot are ignored.
#[derive(Default)]
pub struct BannerHistory {
    undo: VecDeque<BannerSnapshot>,
    redo: Vec<BannerSnapshot>,
}

impl BannerHistory {
    pub const MAX: usize = 40;

    pub fn record(&mut self, before: BannerSnapshot, after: BannerSnapshot) -> bool {
        if before == after {
            return false;
        }
        self.undo.push_back(before);
        while self.undo.len() > Self::MAX {
            self.undo.pop_front();
        }
        self.redo.clear();
        true
    }

    pub fn undo(&mut self, current: &BannerSnapshot) -> Option<BannerSnapshot> {
        let previous = self.undo.pop_back()?;
        self.redo.push(current.clone());
        Some(previous)
    }

    pub fn redo(&mut self, current: &BannerSnapshot) -> Option<BannerSnapshot> {
        let next = self.redo.pop()?;
        self.undo.push_back(current.clone());
        while self.undo.len() > Self::MAX {
            self.undo.pop_front();
        }
        Some(next)
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
    }
}

#[derive(Clone, Debug)]
pub struct BannerFont {
    pub id: String,
    pub family: String,
    pub name: String,
}

#[derive(Clone, Debug)]
pub struct Appearance {
    pub theme: String,
    pub palette: String,
    /// Palette sampled from the banner photo when `palette` is `"photo"`.
    pub photo_palette: Option<data::Palette>,
    /// Fingerprint of the photo `photo_palette` was sampled from.
    pub photo_palette_fp: Option<u64>,
    pub corners: String,
    pub nav_style: String,
    pub tab_labels: String,
    pub nav_radius: f64,
    pub nav_spacing: f64,
    pub nav_size: f64,
    pub accent_intensity: f64,
    pub text_size: f64,
    pub nav_vibrant: bool,
    pub banner: bool,
    pub banner_photo: String,
    pub banner_theme_mode: String,
    pub banner_theme: String,
    pub gradient: f64,
    pub blur: bool,
    pub reduce_motion: bool,
    pub banner_layout: HashMap<String, BannerConf>,
    pub banner_custom_texts: Vec<CustomText>,
    pub banner_text_styles: HashMap<String, TextStyle>,
    pub banner_fonts: Vec<BannerFont>,
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            theme: "dark".into(),
            palette: "copper".into(),
            photo_palette: None,
            photo_palette_fp: None,
            corners: "rounded".into(),
            nav_style: "floating".into(),
            tab_labels: "always".into(),
            nav_radius: 20.0,
            nav_spacing: 100.0,
            nav_size: 100.0,
            accent_intensity: 100.0,
            text_size: 100.0,
            nav_vibrant: false,
            banner: true,
            banner_photo: String::new(),
            banner_theme_mode: "auto".into(),
            banner_theme: "night".into(),
            gradient: 50.0,
            blur: true,
            reduce_motion: false,
            banner_layout: data::default_banner_layout(),
            banner_custom_texts: Vec::new(),
            banner_text_styles: HashMap::new(),
            banner_fonts: Vec::new(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Tweaks {
    pub cpu: String,
    pub gpu: String,
    pub io: String,
    pub thermal: String,
    pub refresh: String,
    pub charging: String,
    pub zram: bool,
    pub zram_writeback: bool,
    pub battery_saver: bool,
}

impl Default for Tweaks {
    fn default() -> Self {
        Self {
            cpu: "schedutil".into(),
            gpu: "simple_ondemand".into(),
            io: "mq-deadline".into(),
            thermal: "balanced".into(),
            refresh: "—".into(),
            charging: "85".into(),
            zram: true,
            zram_writeback: true,
            battery_saver: false,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Advanced {
    pub scheduler: String,
    pub boost: bool,
    pub core_isolation: bool,
    pub swappiness: f64,
    pub gpu_driver: String,
    pub adb: bool,
    pub force_gpu: bool,
}

impl Default for Advanced {
    fn default() -> Self {
        Self {
            scheduler: "CFS".into(),
            boost: true,
            core_isolation: false,
            swappiness: 60.0,
            gpu_driver: String::new(),
            adb: false,
            force_gpu: true,
        }
    }
}

#[derive(Clone, Debug)]
pub struct More {
    pub display_name: String,
}

impl Default for More {
    fn default() -> Self {
        Self {
            display_name: "Rina".into(),
        }
    }
}

/// One GPU OPP row read from the kernel table (`gpufreqv2`).
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct GpuOppInfo {
    pub index: i32,
    pub freq_mhz: u32,
    pub volt_mv: f64,
    pub power_mw: u32,
}

/// One CPU cpufreq cluster read from the kernel (`policy*`).
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct CpuCluster {
    pub policy: String,
    pub max_khz: u64,
    pub freqs_khz: Vec<u64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct HostStatus {
    pub connected: bool,
    pub root: bool,
    pub profile: u8,
    pub battery: i32,
    pub game_session: String,
    pub game_mode: String,
    pub temperature: f64,
    pub cpu: i32,
    pub ram_used: f64,
    pub ram_percent: i32,
    pub uptime: u64,
    pub fps: f64,
    pub service: bool,
    pub pid: String,
    pub refresh: u32,
    pub model: String,
    pub android: String,
    pub cores: u32,
    pub soc: String,
    pub soc_model: String,
    pub kernel: String,
    pub display: String,
    pub width: i32,
    pub height: i32,
    pub root_manager: String,
    pub app_version: String,
    pub app_version_code: i64,
    pub app_package: String,
    pub app_updated: String,
    pub engine_version: String,
    pub engine_code: String,
    pub fpsgo_node: i32,
    pub walt: bool,
    pub available_cpu: Vec<String>,
    pub available_io: Vec<String>,
    pub available_mali: Vec<String>,
    pub gpu_vendor: String,
    pub gpu_model: String,
    pub hwui_vulkan: bool,
    pub renderer_options: Vec<String>,
    pub gpu_drivers: Vec<String>,
    pub sessions: Vec<SessionRecord>,
    /// Boolean kernel/device capability flags reported by the bridge.
    pub features: HashMap<String, bool>,
    /// GPU OPP table read from the live kernel; empty when unavailable.
    pub gpu_opps: Vec<GpuOppInfo>,
    /// CPU cpufreq clusters read from the live kernel; empty when unavailable.
    pub cpu_clusters: Vec<CpuCluster>,
    /// Live GPU clock in MHz and GPU thermal-zone temperature in Celsius.
    pub gpu_freq_mhz: f64,
    pub gpu_temp: f64,
    /// Live logging diagnostics reported by the bridge. `logging_available`
    /// is false when logging state could not be probed; the UI then says
    /// "Unavailable" instead of guessing.
    pub logging_available: bool,
    pub logd_state: String,
    pub traced_state: String,
    pub statsd_state: String,
    /// `init.svc.auditd` and the kernel printk/dmesg sysctl readings.
    pub auditd_state: String,
    pub printk_levels: String,
    pub dmesg_restrict: String,
    pub tracing_on: String,
    pub persist_logd_size: String,
    pub persist_log_tag: String,
    /// Compact `logcat -g` ring-buffer reading for the logd formatters.
    pub logcat_ring: String,
    /// Total on-disk size of AZenith daemon log files, in bytes.
    pub azenith_log_bytes: f64,
    pub azenith_log_exists: bool,
    /// Refresh rates reported by the display's supported modes (Hz).
    pub refresh_rates: Vec<u32>,
    /// Live swap (ZRAM) capacity and use reported by the Android bridge.
    pub swap_total_kb: u64,
    pub swap_free_kb: u64,
    pub zram_disksize_bytes: u64,
}

impl HostStatus {
    /// Index of the cluster with the highest kernel max frequency.
    pub fn big_cpu_index(&self) -> Option<usize> {
        self.cpu_clusters
            .iter()
            .enumerate()
            .filter(|(_, cluster)| cluster.max_khz > 0)
            .max_by_key(|(_, cluster)| cluster.max_khz)
            .map(|(index, _)| index)
    }

    /// Index of the slowest cluster that is not the big cluster, if any.
    pub fn little_cpu_index(&self) -> Option<usize> {
        let big = self.big_cpu_index()?;
        self.cpu_clusters
            .iter()
            .enumerate()
            .filter(|(index, cluster)| *index != big && cluster.max_khz > 0)
            .min_by_key(|(_, cluster)| cluster.max_khz)
            .map(|(index, _)| index)
    }

    pub fn big_cpu_cluster(&self) -> Option<&CpuCluster> {
        self.big_cpu_index().and_then(|index| self.cpu_clusters.get(index))
    }

    pub fn little_cpu_cluster(&self) -> Option<&CpuCluster> {
        self.little_cpu_index().and_then(|index| self.cpu_clusters.get(index))
    }
}

impl Default for HostStatus {
    fn default() -> Self {
        Self {
            connected: false,
            root: false,
            profile: 2,
            battery: -1,
            game_session: String::new(),
            game_mode: String::new(),
            temperature: 0.0,
            cpu: 0,
            ram_used: 0.0,
            ram_percent: 0,
            uptime: 0,
            fps: 0.0,
            service: false,
            pid: String::new(),
            refresh: 0,
            model: String::new(),
            android: String::new(),
            cores: 8,
            soc: String::new(),
            soc_model: String::new(),
            kernel: String::new(),
            display: String::new(),
            width: 0,
            height: 0,
            root_manager: String::new(),
            app_version: String::new(),
            app_version_code: 0,
            app_package: String::new(),
            app_updated: String::new(),
            engine_version: String::new(),
            engine_code: String::new(),
            fpsgo_node: -1,
            walt: false,
            available_cpu: Vec::new(),
            available_io: Vec::new(),
            available_mali: Vec::new(),
            gpu_vendor: String::new(),
            gpu_model: String::new(),
            hwui_vulkan: false,
            renderer_options: Vec::new(),
            gpu_drivers: Vec::new(),
            sessions: Vec::new(),
            features: HashMap::new(),
            gpu_opps: Vec::new(),
            cpu_clusters: Vec::new(),
            gpu_freq_mhz: 0.0,
            gpu_temp: 0.0,
            logging_available: false,
            logd_state: String::new(),
            traced_state: String::new(),
            statsd_state: String::new(),
            auditd_state: String::new(),
            printk_levels: String::new(),
            dmesg_restrict: String::new(),
            tracing_on: String::new(),
            persist_logd_size: String::new(),
            persist_log_tag: String::new(),
            logcat_ring: String::new(),
            azenith_log_bytes: 0.0,
            azenith_log_exists: false,
            refresh_rates: Vec::new(),
            swap_total_kb: 0,
            swap_free_kb: 0,
            zram_disksize_bytes: 0,
        }
    }
}

/// Live Android system-tweak readings reported by the bridge (`extras` in the
/// full snapshot). Every capability flag stays false when the probe could not
/// read the underlying setting or kernel node, so the UI can stay honest.
#[derive(Clone, Debug, Default)]
pub struct Extras {
    pub available: bool,
    pub anim_mode: String,
    pub anim_available: bool,
    pub dns_mode: String,
    pub dns_specifier: String,
    pub dns_available: bool,
    pub charge_supported: bool,
    pub charge_path: String,
    pub charge_current: i32,
    pub tcp_available: Vec<String>,
    pub tcp_current: String,
    pub tcp_default: String,
    pub cpu_idle_available: Vec<String>,
    pub cpu_idle_current: String,
    pub cpu_idle_default: String,
    pub wifi_power_save_supported: bool,
    pub wifi_power_save_interface: String,
    pub wifi_power_save: bool,
    pub wifi_scan_supported: bool,
    pub wifi_scan_throttle: bool,
    /// Battery/charger probe for automation rules (`powerStatus` + `plugged`).
    pub power_status: String,
    pub plugged: Option<bool>,
}

/// One saved daemon recorder session summary.
#[derive(Clone, Debug, Default)]
pub struct RecorderRecording {
    pub name: String,
    pub pkg: String,
    pub profile: String,
    pub start: i64,
    pub duration: i64,
    pub fps_avg: f64,
    pub fps_min: f64,
    pub low1: Option<f64>,
    pub low01: Option<f64>,
    pub jank: Option<i64>,
    pub incomplete: bool,
    pub size: i64,
    pub csv: bool,
    pub cpu_temp_max: f64,
    pub power_avg_mw: f64,
    pub stop_reason: String,
}

/// Recorder status and saved summaries from the AZenith daemon.
#[derive(Clone, Debug, Default)]
pub struct Recorder {
    pub available: bool,
    pub state: String,
    pub active_file: String,
    pub recordings: Vec<RecorderRecording>,
    pub auto_record: bool,
}

/// App-side automation rule. Stored in WebView localStorage; it only acts
/// while Stellarium is open and connected to the Android host.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct AutomationRule {
    pub id: String,
    pub trigger: String,
    pub value: String,
    pub profile: u8,
    pub action: String,
    pub action_value: String,
    pub priority: i32,
    pub lock_minutes: u32,
    pub name: String,
    pub enabled: bool,
}

impl Default for AutomationRule {
    fn default() -> Self {
        Self {
            id: String::new(),
            trigger: "game".into(),
            value: "any".into(),
            profile: 2,
            action: "profile".into(),
            action_value: String::new(),
            priority: 0,
            lock_minutes: 0,
            name: String::new(),
            enabled: true,
        }
    }
}

/// Rule being composed through the sheet/modal flow.
#[derive(Clone, Debug, Default)]
pub struct AutomationDraft {
    pub trigger: String,
    pub value: String,
    pub profile: u8,
    pub action: String,
    pub action_value: String,
    pub priority: i32,
    pub lock_minutes: u32,
}

#[derive(Clone, Debug)]
pub struct Bypass {
    pub threshold: f64,
    pub cutoff: f64,
}

#[derive(Clone, Debug)]
pub struct ColorState {
    pub preset: String,
    pub red: f64,
    pub green: f64,
    pub blue: f64,
    pub saturation: f64,
}

#[derive(Clone, Debug)]
pub struct Parity {
    pub toggles: HashMap<String, bool>,
    pub gpu_power_cap: String,
    pub cpu_big_cap: String,
    pub cpu_little_cap: String,
    pub guard_temp: f64,
    pub guard_battery: f64,
    pub boost_duration: f64,
    pub logcat_buffer: String,
    pub logcat_verbosity: String,
    pub governor: HashMap<String, String>,
    pub render_engine: String,
    pub bypass: Bypass,
    pub color: ColorState,
    pub color_engine: String,
    pub preload_budget: String,
    pub bypass_node: String,
    pub bypass_selected: String,
    pub bypass_running: bool,
    pub bypass_done: bool,
    pub bypass_nodes_scanned: bool,
    pub bypass_message: String,
    pub bypass_nodes: Vec<(String, String)>,
}

impl Default for Parity {
    fn default() -> Self {
        Self {
            toggles: data::default_toggles(),
            gpu_power_cap: "Disabled".into(),
            cpu_big_cap: "Disabled".into(),
            cpu_little_cap: "Disabled".into(),
            guard_temp: 45.0,
            guard_battery: 15.0,
            boost_duration: 25.0,
            logcat_buffer: "Default".into(),
            logcat_verbosity: "Default".into(),
            governor: data::default_governor(),
            render_engine: "Default".into(),
            bypass: Bypass {
                threshold: 20.0,
                cutoff: 80.0,
            },
            color: ColorState {
                preset: "Default".into(),
                red: 1000.0,
                green: 1000.0,
                blue: 1000.0,
                saturation: 1000.0,
            },
            color_engine: "expressive".into(),
            preload_budget: "500M".into(),
            bypass_node: String::new(),
            bypass_selected: String::new(),
            bypass_running: false,
            bypass_done: false,
            bypass_nodes_scanned: false,
            bypass_message: String::new(),
            bypass_nodes: Vec::new(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct AppProfile {
    pub id: String,
    pub name: String,
    pub pkg: String,
    pub version: String,
    pub cat: String,
    pub category: String,
    pub icon: String,
    pub icon_data: String,
    pub initials: String,
    pub fps: f64,
    pub res: f64,
    pub graphics: String,
    pub texture: String,
    pub bypass: bool,
    pub boot: bool,
    pub service: bool,
    pub ue4: bool,
    pub overrides: HashMap<String, String>,
}

impl AppProfile {
    /// Overrides that actually differ from the inherited (Default) value.
    pub fn override_count(&self) -> usize {
        self.overrides
            .values()
            .filter(|value| !value.is_empty() && value.as_str() != "Default")
            .count()
    }

    pub fn has_active_overrides(&self) -> bool {
        self.override_count() > 0
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct EggCatalogEntry {
    pub id: String,
    pub code: String,
    pub name: String,
    pub kind: String,
    pub category: String,
    pub surface: String,
    pub selector: String,
    pub trigger: String,
    pub hint: String,
    pub found: String,
    pub preview: String,
    pub notes: String,
    pub effort: String,
    pub phase: u32,
    pub status: String,
}

#[derive(Clone, Debug, Default)]
pub struct EggState {
    pub found: HashSet<String>,
    pub taps: HashMap<String, Vec<f64>>,
    pub whisper_flags: HashSet<String>,
    pub archive_unlocked: bool,
    pub archive_built: bool,
    pub demo: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SearchKind {
    Shortcut,
    Screen,
    Setting,
    App,
}

#[derive(Clone, Debug)]
pub struct SearchEntry {
    pub kind: SearchKind,
    pub screen: String,
    pub app_id: Option<String>,
    /// CSS selector (scoped to the entry's screen) for a setting deep link.
    pub target: Option<String>,
    pub title: String,
    pub sub: String,
    pub icon: String,
    pub icon_data: String,
    pub initials: String,
    pub keywords: String,
    pub tone: String,
}

/// Rolling window of live host telemetry samples. Only real host reads are
/// pushed here; the web build and a disconnected host leave it empty.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TelemetryHistory {
    pub cpu: VecDeque<f64>,
    pub temp: VecDeque<f64>,
    pub ram: VecDeque<f64>,
}

impl TelemetryHistory {
    pub const CAP: usize = 28;

    fn push_one(series: &mut VecDeque<f64>, value: f64) {
        if series.len() >= Self::CAP {
            series.pop_front();
        }
        series.push_back(value);
    }

    pub fn push(&mut self, cpu: f64, temp: f64, ram: Option<f64>) {
        Self::push_one(&mut self.cpu, cpu);
        if temp > 0.0 {
            Self::push_one(&mut self.temp, temp);
        }
        if let Some(ram) = ram {
            Self::push_one(&mut self.ram, ram);
        }
    }

    pub fn clear(&mut self) {
        self.cpu.clear();
        self.temp.clear();
        self.ram.clear();
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModalAction {
    ProfileBackup,
    DeviceCopy,
    Preset,
    Uninstall,
    UninstallSelf,
    ClearCache,
    ResetTweaks,
    ResetAdvanced,
    ResetAppearance,
    ResetAll,
    ResetEggs,
    DisplayName,
    ResetOverrides,
    SaveThemePreset,
    ResetPreferences,
    ResetPrefsGroup,
    SavePrefsPreset,
    EnableRiskyPref,
    ClearLogs,
    DnsHostname,
    AutomationValue,
    AutomationLock,
    RestoreStock,
    ServicePower(&'static str),
}

#[derive(Clone, Debug, Default)]
pub struct SafetyChange {
    pub key: String,
    pub before: String,
    pub after: String,
}

#[derive(Clone, Debug, Default)]
pub struct SafetyAuditEntry {
    pub ts: u64,
    pub source: String,
    pub changes: Vec<SafetyChange>,
}

#[derive(Clone, Debug, Default)]
pub struct SafetyRecovery {
    pub at: u64,
    pub reason: String,
    pub failed_starts: u32,
    pub restored_from: String,
    pub backup: String,
}

/// Config safety sheet state parsed from the Android bridge.
#[derive(Clone, Debug, Default)]
pub struct SafetyState {
    pub available: bool,
    pub loading: bool,
    pub error: String,
    pub now: u64,
    pub config_exists: bool,
    pub config_valid: bool,
    pub last_good: bool,
    pub last_good_ts: u64,
    pub attempts: u32,
    pub max_attempts: u32,
    pub audit: Vec<SafetyAuditEntry>,
    pub recovery: Option<SafetyRecovery>,
    pub watchdog_pid: i32,
    pub watchdog_alive: bool,
    pub daemon_pid: String,
    pub daemon_state: String,
    pub daemon_service: String,
    pub daemon_running: bool,
    pub daemon_pid_matches: bool,
    pub module_present: bool,
    pub module_version: String,
    pub service_bin: bool,
    pub profile_bin: bool,
    pub config_file: bool,
    pub config_dir_writable: bool,
    pub module_prop_readable: bool,
    pub config_mode: String,
    pub service_mode: String,
    pub config_warnings: Vec<String>,
    pub doctor_ran: bool,
    pub undo_busy: bool,
    pub restore_busy: bool,
    /// Non-persisting dry-run preview state for the current sheet session.
    pub dry_busy: bool,
    pub dry_done: bool,
    pub dry_key: String,
    pub dry_before: String,
    pub dry_after: String,
    pub dry_changed: bool,
    pub dry_daemon_running: bool,
    pub dry_effects: Vec<String>,
    pub dry_error: String,
    /// Redacted bug-report bundle status for the current sheet session.
    pub bug_busy: bool,
    pub bug_path: String,
    pub bug_bytes: u64,
    pub bug_error: String,
}

impl SafetyState {
    /// Keeps sheet-session-only status (dry-run result, bug report) when a live
    /// bridge snapshot replaces the parsed safety state.
    pub fn carry_aux_from(&mut self, prev: &SafetyState) {
        self.doctor_ran = prev.doctor_ran;
        self.dry_busy = prev.dry_busy;
        self.dry_done = prev.dry_done;
        self.dry_key = prev.dry_key.clone();
        self.dry_before = prev.dry_before.clone();
        self.dry_after = prev.dry_after.clone();
        self.dry_changed = prev.dry_changed;
        self.dry_daemon_running = prev.dry_daemon_running;
        self.dry_effects = prev.dry_effects.clone();
        self.dry_error = prev.dry_error.clone();
        self.bug_busy = prev.bug_busy;
        self.bug_path = prev.bug_path.clone();
        self.bug_bytes = prev.bug_bytes;
        self.bug_error = prev.bug_error.clone();
    }
}

pub struct EggPress {
    pub id: String,
    pub target: Element,
    pub x: f64,
    pub y: f64,
    pub timer: Option<Timeout>,
    pub fired: bool,
}

pub struct BannerDrag {
    pub el: Element,
    pub key: String,
    pub pointer_id: i32,
    pub offset_x: f64,
    pub offset_y: f64,
    pub half_w: f64,
    pub half_h: f64,
    pub moved: bool,
    /// Snapshot from before the drag started, recorded as one undo step.
    pub before: BannerSnapshot,
}

pub struct OnboardState {
    pub visible: bool,
    pub step: u8,
    pub root: Option<bool>,
    pub checking: bool,
    pub return_screen: Option<String>,
}

impl Default for OnboardState {
    fn default() -> Self {
        Self {
            visible: false,
            step: 0,
            root: None,
            checking: false,
            return_screen: None,
        }
    }
}

pub struct App {
    pub appearance: Appearance,
    pub tweaks: Tweaks,
    pub advanced: Advanced,
    pub more: More,
    pub parity: Parity,
    pub host: HostStatus,
    pub apps: Vec<AppProfile>,
    pub active_screen: String,
    /// True while Tweaks is in "customize layout" mode, where every row and
    /// section can be hidden or shown without running its normal action.
    pub layout_editing: bool,
    pub gs_view: String,
    pub gs_settings_section: String,
    pub onboard: OnboardState,
    pub banner_return: String,
    /// Detail-screen return target when About is opened from Game Space.
    pub about_return: Option<String>,
    pub current_app_id: Option<String>,
    pub filter: String,
    /// When true the Apps list only shows profiles with at least one override.
    pub only_overridden: bool,
    pub sort_mode: String,
    pub use_counter: u64,
    pub last_used: HashMap<String, u64>,
    pub sheet_key: Option<String>,
    pub modal_action: Option<ModalAction>,
    pub modal_input_visible: bool,
    pub last_focus: Option<Element>,
    pub search_index: usize,
    pub search_entries: Vec<SearchEntry>,
    /// Active result filter: `all`, `app`, `setting` or `screen`.
    pub search_filter: String,
    /// Most recent non-empty search queries, newest first (max 5).
    pub search_history: Vec<String>,
    pub setting_hit_seq: u32,
    pub telemetry_history: TelemetryHistory,
    /// True while Home is showing the persisted last-known host snapshot
    /// before a fresh live read has arrived in this session.
    pub host_cached: bool,
    /// Epoch milliseconds when the displayed cached snapshot was saved.
    pub host_cached_at: f64,
    /// True once a fresh live snapshot or telemetry read has been applied in
    /// this session (including an honest root-denied result).
    pub host_live: bool,
    /// Bridge build stamps (epoch ms) already applied or being awaited.
    pub host_snapshot_stamp: f64,
    pub host_telemetry_stamp: f64,
    pub host_sync_started: bool,
    pub host_sync_gen: u32,
    pub host_poll_full_pending: bool,
    pub host_poll_full_baseline: f64,
    pub host_poll_full_announce: bool,
    pub host_poll_telemetry_pending: bool,
    pub host_poll_telemetry_baseline: f64,
    pub host_poll_attempts: u32,
    /// Packages whose launcher icon was already requested from the bridge.
    pub icon_attempted: HashSet<String>,
    pub icon_load_gen: u32,
    pub toast_timer: Option<Timeout>,
    pub layer_timers: HashMap<String, Timeout>,
    pub egg: EggState,
    pub egg_press: Option<EggPress>,
    pub suppress_banner_menu_once: bool,
    pub banner_drag: Option<BannerDrag>,
    pub banner_history: BannerHistory,
    /// Snapshot captured when a range slider starts moving so the whole
    /// gesture becomes a single undo step.
    pub banner_slider_before: Option<BannerSnapshot>,
    /// Preview-only overlay showing the display cutout and gesture bar.
    pub banner_safe_area: bool,
    pub banner_text_seq: u32,
    pub banner_font_seq: u32,
    /// Set when the file picker was opened to build a palette from a new photo.
    pub palette_pick_pending: bool,
    /// True when the current banner photo could not be written to storage, so
    /// it will be gone after a restart.
    pub banner_photo_unsaved: bool,
    pub banner_whisper_timer: Option<Timeout>,
    pub cache: String,
    pub catalog: Vec<EggCatalogEntry>,
    pub prefs: HashMap<String, String>,
    /// Session currently shown in the end-of-game summary sheet, if any.
    pub session_current: Option<SessionRecord>,
    /// Session keys already offered (or observed before the game ended) so a
    /// summary is shown at most once per completed session.
    pub session_seen: HashSet<String>,
    /// True after the first live root snapshot seeded `session_seen`, so old
    /// history never pops up as if it just finished.
    pub session_baseline: bool,
    /// Session key picked as A in the A/B benchmark comparison.
    pub bench_a: Option<String>,
    /// Session key picked as B in the A/B benchmark comparison.
    pub bench_b: Option<String>,
    /// Recording CSV loaded into the session timeline sheet.
    pub bench_timeline: Option<crate::benchmark::TimelineData>,
    /// Unix seconds when the running soak test started, 0 when idle.
    pub bench_soak_started: u64,
    /// Target length of the running soak test in minutes.
    pub bench_soak_target_mins: u32,
    /// True once the recorder was seen recording during the running soak.
    pub bench_soak_saw_recording: bool,
    /// Latest soak stability analysis shown on the history screen.
    pub bench_soak_result: Option<crate::benchmark::SoakResult>,
    /// Auto-tune wizard targets and plan.
    pub autotune_target_fps: u32,
    pub autotune_target_temp: u32,
    pub autotune_target_bat: u32,
    pub autotune_pending: bool,
    pub autotune_plan: Option<Vec<crate::benchmark::AutotuneStep>>,
    /// Shareable preset import preview and status messages.
    pub preset_preview: Option<crate::presets::PresetFile>,
    pub preset_error: String,
    pub preset_note: String,
    /// User-saved theme packs (sanitized; built-ins are compiled in).
    pub theme_custom: Vec<crate::themes::ThemePack>,
    /// User-saved Preferences presets (combination of tweaks and sliders).
    pub prefs_presets: Vec<crate::prefs::PrefsPreset>,
    /// Active Preferences group filter (`all` or a group key).
    pub prefs_filter: String,
    /// When true the Preferences screen only shows values changed from defaults.
    pub prefs_only_changed: bool,
    /// Snapshot taken before the most recent Preferences change, for Undo.
    pub prefs_undo: Option<crate::prefs::PrefsUndo>,
    /// Snapshot taken when a guard/boost slider gesture starts.
    pub prefs_slider_before: Option<crate::prefs::PrefValues>,
    /// Target values pushed to the daemon, awaiting the next config snapshot.
    pub prefs_pending: Option<crate::prefs::PendingApply>,
    /// Preference keys whose daemon write was not reflected by the next config.
    pub prefs_failed: HashSet<String>,
    /// Values the daemon was expected to hold for each failed key, kept so a
    /// later config snapshot can honestly clear the warning if it catches up.
    pub prefs_failed_expected: BTreeMap<String, crate::prefs::Expected>,
    /// Risky toggle waiting for confirmation in the modal.
    pub pending_risky_toggle: Option<String>,
    /// Preferences preset waiting for confirmation because it enables risky tweaks.
    pub pending_risky_preset: Option<String>,
    /// Preferences group waiting for reset confirmation in the modal.
    pub pending_prefs_group: Option<String>,
    /// Extra explanation for the next choice toast (e.g. conflict auto-off).
    pub pending_choice_note: Option<String>,
    /// Action id attached to the visible toast (`Undo` button).
    pub toast_action_id: Option<String>,
    /// Recent daemon log sheet state. `log_tail_available` is false until the
    /// bridge answers; `log_tail_exists` is whether a log file was found.
    pub log_tail_text: String,
    pub log_tail_exists: bool,
    pub log_tail_available: bool,
    pub log_tail_loading: bool,
    pub log_tail_error: String,
    /// System tweak readings (animation scale, DNS, charge limit, experimental).
    pub extras: Extras,
    /// AZenith daemon FPS recorder status and summaries.
    pub recorder: Recorder,
    /// App-side automation rules and their last evaluation state.
    pub automation_rules: Vec<AutomationRule>,
    pub automation_active: HashMap<String, bool>,
    pub automation_fired: HashMap<String, String>,
    pub pending_automation: Option<AutomationDraft>,
    pub automation_seq: u32,
    /// True when the host snapshot exposed the daemon automation file.
    pub automation_daemon_available: bool,
    /// True when the daemon automation file exists and is authoritative.
    pub automation_daemon_rules_present: bool,
    /// Local edits waiting for the next daemon snapshot to catch up.
    pub automation_dirty: bool,
    /// One-shot migration of pre-daemon localStorage rules was attempted.
    pub automation_migrated: bool,
    pub automation_last_fired: String,
    pub automation_last_fired_at: u64,
    /// True while the Android bridge is restarting the AZenith service and
    /// waiting for the daemon to report a fresh PID.
    pub restart_pending: bool,
    /// Config safety / audit / Doctor / restore-stock sheet state.
    pub safety: SafetyState,
}

impl App {
    pub fn new() -> Self {
        let apps = data::seed_apps();
        let mut last_used = HashMap::new();
        for (index, app) in apps.iter().enumerate() {
            last_used.insert(app.id.clone(), 100u64.saturating_sub(index as u64));
        }
        let catalog: Vec<EggCatalogEntry> =
            serde_json::from_str(include_str!("catalog.json")).unwrap_or_default();
        Self {
            appearance: Appearance::default(),
            tweaks: Tweaks::default(),
            advanced: Advanced::default(),
            more: More::default(),
            parity: Parity::default(),
            host: HostStatus::default(),
            apps,
            active_screen: "home".into(),
            layout_editing: false,
            gs_view: "games".into(),
            gs_settings_section: "general".into(),
            onboard: OnboardState::default(),
            banner_return: "appearance".into(),
            about_return: None,
            current_app_id: Some("ml".into()),
            filter: "all".into(),
            only_overridden: false,
            sort_mode: "name".into(),
            use_counter: 1000,
            last_used,
            sheet_key: None,
            modal_action: None,
            modal_input_visible: false,
            last_focus: None,
            search_index: 0,
            search_entries: Vec::new(),
            search_filter: "all".into(),
            search_history: Vec::new(),
            setting_hit_seq: 0,
            telemetry_history: TelemetryHistory::default(),
            host_cached: false,
            host_cached_at: 0.0,
            host_live: false,
            host_snapshot_stamp: 0.0,
            host_telemetry_stamp: 0.0,
            host_sync_started: false,
            host_sync_gen: 0,
            host_poll_full_pending: false,
            host_poll_full_baseline: 0.0,
            host_poll_full_announce: false,
            host_poll_telemetry_pending: false,
            host_poll_telemetry_baseline: 0.0,
            host_poll_attempts: 0,
            icon_attempted: HashSet::new(),
            icon_load_gen: 0,
            toast_timer: None,
            layer_timers: HashMap::new(),
            egg: EggState::default(),
            egg_press: None,
            suppress_banner_menu_once: false,
            banner_drag: None,
            banner_history: BannerHistory::default(),
            banner_slider_before: None,
            banner_safe_area: false,
            banner_text_seq: 0,
            banner_font_seq: 0,
            palette_pick_pending: false,
            banner_photo_unsaved: false,
            banner_whisper_timer: None,
            cache: "—".into(),
            catalog,
            prefs: HashMap::new(),
            session_current: None,
            session_seen: HashSet::new(),
            session_baseline: false,
            bench_a: None,
            bench_b: None,
            bench_timeline: None,
            bench_soak_started: 0,
            bench_soak_target_mins: 20,
            bench_soak_saw_recording: false,
            bench_soak_result: None,
            autotune_target_fps: 120,
            autotune_target_temp: 45,
            autotune_target_bat: 20,
            autotune_pending: false,
            autotune_plan: None,
            preset_preview: None,
            preset_error: String::new(),
            preset_note: String::new(),
            theme_custom: Vec::new(),
            prefs_presets: Vec::new(),
            prefs_filter: "all".into(),
            prefs_only_changed: false,
            prefs_undo: None,
            prefs_slider_before: None,
            prefs_pending: None,
            prefs_failed: HashSet::new(),
            prefs_failed_expected: BTreeMap::new(),
            pending_risky_toggle: None,
            pending_risky_preset: None,
            pending_prefs_group: None,
            pending_choice_note: None,
            toast_action_id: None,
            log_tail_text: String::new(),
            log_tail_exists: false,
            log_tail_available: false,
            log_tail_loading: false,
            log_tail_error: String::new(),
            extras: Extras::default(),
            recorder: Recorder::default(),
            automation_rules: Vec::new(),
            automation_active: HashMap::new(),
            automation_fired: HashMap::new(),
            pending_automation: None,
            automation_seq: 0,
            automation_daemon_available: false,
            automation_daemon_rules_present: false,
            automation_dirty: false,
            automation_migrated: false,
            automation_last_fired: String::new(),
            automation_last_fired_at: 0,
            restart_pending: false,
            safety: SafetyState::default(),
        }
    }

    pub fn current_app(&self) -> Option<&AppProfile> {
        self.current_app_id
            .as_ref()
            .and_then(|id| self.apps.iter().find(|app| &app.id == id))
            .or_else(|| self.apps.first())
    }

    pub fn current_app_mut(&mut self) -> Option<&mut AppProfile> {
        let id = self.current_app_id.clone();
        if let Some(id) = id {
            if let Some(index) = self.apps.iter().position(|app| app.id == id) {
                return self.apps.get_mut(index);
            }
        }
        self.apps.first_mut()
    }

    pub fn live_eggs(&self) -> Vec<&EggCatalogEntry> {
        self.catalog.iter().filter(|egg| egg.kind == "live").collect()
    }

    pub fn concept_eggs(&self) -> Vec<&EggCatalogEntry> {
        self.catalog
            .iter()
            .filter(|egg| egg.kind == "concept")
            .collect()
    }

    pub fn egg_entry(&self, id: &str) -> Option<&EggCatalogEntry> {
        self.catalog.iter().find(|egg| egg.id == id)
    }

    pub fn found_count(&self) -> usize {
        self.catalog
            .iter()
            .filter(|egg| egg.kind == "live" && self.egg.found.contains(&egg.id))
            .count()
    }

    pub fn live_total(&self) -> usize {
        let total = self.catalog.iter().filter(|egg| egg.kind == "live").count();
        if total == 0 {
            6
        } else {
            total
        }
    }

    /// Auto Mode lets the daemon own the profile. The settings toggle is
    /// stored inverted as `disableAutoMode`.
    pub fn auto_mode(&self) -> bool {
        !self
            .parity
            .toggles
            .get("disableAutoMode")
            .copied()
            .unwrap_or(false)
    }

    pub fn app_override(&self, key: &str) -> String {
        self.current_app()
            .and_then(|app| app.overrides.get(key).cloned())
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| "Default".into())
    }

    pub fn set_app_override(&mut self, key: &str, value: &str) {
        if let Some(app) = self.current_app_mut() {
            if value == "Default" {
                app.overrides.remove(key);
            } else {
                app.overrides.insert(key.to_string(), value.to_string());
            }
        }
    }
}
