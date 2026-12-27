use wasm_bindgen::JsCast;
use web_sys::HtmlButtonElement;

use crate::data;
use crate::dom;
use crate::host;
use crate::modals::ModalOptions;
use crate::state::{App, GpuOppInfo, HostStatus, ModalAction, Parity, Tweaks};

/// The nineteen per-app override keys shown in App settings.
pub const OVERRIDE_KEYS: [&str; 20] = [
    "performanceLite",
    "preload",
    "priority",
    "dnd",
    "refresh",
    "renderer",
    "gpuCap",
    "cpuBigCap",
    "cpuLittleCap",
    "fpsgo",
    "bypass",
    "launchBoost",
    "boostDuration",
    "memBoost",
    "sustainedGaming",
    "dynamicGpuCap",
    "disableAniso",
    "guardTemp",
    "guardBat",
    "freezer",
];

#[derive(Clone, Debug)]
pub struct ChoiceOption {
    pub value: String,
    pub title: String,
    pub sub: String,
}

impl ChoiceOption {
    fn new(value: &str, title: &str, sub: &str) -> Self {
        Self {
            value: value.into(),
            title: title.into(),
            sub: sub.into(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct ChoiceSpec {
    pub title: String,
    pub subtitle: String,
    pub foot: String,
    pub options: Vec<ChoiceOption>,
}

fn opts(list: &[(&str, &str, &str)]) -> Vec<ChoiceOption> {
    list.iter()
        .map(|(value, title, sub)| ChoiceOption::new(value, title, sub))
        .collect()
}

fn override_spec(title: &str, subtitle: &str, values: &[&str]) -> ChoiceSpec {
    let owned: Vec<String> = values.iter().map(|value| value.to_string()).collect();
    override_spec_values(title, subtitle, &owned)
}

fn override_spec_values(title: &str, subtitle: &str, values: &[String]) -> ChoiceSpec {
    let options = values
        .iter()
        .map(|value| {
            ChoiceOption::new(
                value,
                value,
                if value == "Default" {
                    "Use the global preference"
                } else {
                    "Applied only while this app is active"
                },
            )
        })
        .collect();
    ChoiceSpec {
        title: title.into(),
        subtitle: subtitle.into(),
        foot: "Default follows the global setting. On or Off applies only while this app is active."
            .into(),
        options,
    }
}

/// The concrete renderers the daemon can select on this device.
pub fn sanitize_renderer_value(choices: &[String], value: &str) -> String {
    if choices.iter().any(|choice| choice == value) {
        return value.to_string();
    }
    let wants_vulkan = matches!(
        value,
        "SkiaVK" | "SkiaVK (Threaded)" | "Vulkan" | "OpenGL ES" | "OpenGL ES (Threaded)"
    );
    if wants_vulkan && choices.iter().any(|choice| choice == "SkiaVK") {
        "SkiaVK".to_string()
    } else if choices.iter().any(|choice| choice == "SkiaGL") {
        "SkiaGL".to_string()
    } else if choices.iter().any(|choice| choice == "Default") {
        "Default".to_string()
    } else {
        choices.first().cloned().unwrap_or_else(|| "Default".into())
    }
}

fn renderer_sub(value: &str) -> &'static str {
    match value {
        "Default" => "Follow the system renderer",
        "SkiaVK" => "Vulkan-backed Skia",
        "SkiaGL" => "OpenGL-backed Skia",
        _ => "Available on this device",
    }
}

fn driver_sub(value: &str) -> &'static str {
    if value.contains("Turnip") {
        "Adreno Vulkan driver"
    } else if value.contains("Mesa") {
        "Open-source driver · experimental"
    } else if value.contains("Mali") {
        "Vendor Mali driver · most compatible"
    } else if value.contains("Adreno") {
        "Vendor Adreno driver · most compatible"
    } else {
        "Detected on this device"
    }
}

fn override_key(choice: &str) -> Option<&'static str> {
    match choice {
        "app_performanceLite" => Some("performanceLite"),
        "app_preload" => Some("preload"),
        "app_priority" => Some("priority"),
        "app_dnd" => Some("dnd"),
        "app_refresh" => Some("refresh"),
        "app_renderer" => Some("renderer"),
        "app_gpuCap" => Some("gpuCap"),
        "app_cpuBigCap" => Some("cpuBigCap"),
        "app_cpuLittleCap" => Some("cpuLittleCap"),
        "app_fpsgo" => Some("fpsgo"),
        "app_bypass" => Some("bypass"),
        "app_launchBoost" => Some("launchBoost"),
        "app_boostDuration" => Some("boostDuration"),
        "app_memBoost" => Some("memBoost"),
        "app_sustainedGaming" => Some("sustainedGaming"),
        "app_dynamicGpuCap" => Some("dynamicGpuCap"),
        "app_disableAniso" => Some("disableAniso"),
        "app_guardTemp" => Some("guardTemp"),
        "app_guardBat" => Some("guardBat"),
        "app_freezer" => Some("freezer"),
        _ => None,
    }
}

/// Voltage/power detail for one real GPU OPP row. Nothing is invented when
/// the kernel row did not report a voltage or power value.
fn opp_sub(opp: &GpuOppInfo, suffix: &str) -> String {
    let mut bits: Vec<String> = Vec::new();
    if opp.volt_mv > 0.0 && opp.volt_mv.is_finite() {
        bits.push(format!("{:.1} mV", opp.volt_mv));
    }
    if opp.power_mw > 0 {
        bits.push(format!("{} mW", opp.power_mw));
    }
    if bits.is_empty() {
        bits.push("Read from this device GPU OPP table".to_string());
    }
    if !suffix.is_empty() {
        bits.push(suffix.to_string());
    }
    bits.join(" · ")
}

fn sorted_opps(opps: &[GpuOppInfo]) -> Vec<&GpuOppInfo> {
    let mut list: Vec<&GpuOppInfo> = opps.iter().collect();
    list.sort_by(|a, b| b.freq_mhz.cmp(&a.freq_mhz).then(a.index.cmp(&b.index)));
    list
}

/// Human-readable value of the global setting an app row inherits when its
/// override is left on Default. Kept free of DOM state so it can be unit-tested.
pub fn override_hint_text(
    parity: &Parity,
    host: &HostStatus,
    tweaks: &Tweaks,
    key: &str,
) -> String {
    let toggle = |name: &str, fallback: bool| -> &'static str {
        if parity.toggles.get(name).copied().unwrap_or(fallback) {
            "On"
        } else {
            "Off"
        }
    };
    let value = match key {
        "performanceLite" => toggle("performanceLite", false).to_string(),
        "preload" => toggle("gamePreloading", true).to_string(),
        "priority" => toggle("appPriorityControl", true).to_string(),
        "dnd" => toggle("dndGaming", false).to_string(),
        "refresh" => {
            let hz = if host.refresh > 0 {
                host.refresh
            } else {
                tweaks
                    .refresh
                    .trim()
                    .trim_end_matches(" Hz")
                    .parse::<u32>()
                    .unwrap_or(0)
            };
            if hz > 0 {
                format!("{hz} Hz")
            } else {
                "Auto".to_string()
            }
        }
        "renderer" => {
            if parity.render_engine == "Default" {
                "System default".to_string()
            } else {
                parity.render_engine.clone()
            }
        }
        "gpuCap" => {
            if parity.gpu_power_cap.eq_ignore_ascii_case("disabled")
                || parity.gpu_power_cap.is_empty()
            {
                "Disabled".to_string()
            } else {
                parity.gpu_power_cap.clone()
            }
        }
        "cpuBigCap" => host::cpu_cap_label(&host::cpu_cap_from_config(&parity.cpu_big_cap)),
        "cpuLittleCap" => host::cpu_cap_label(&host::cpu_cap_from_config(&parity.cpu_little_cap)),
        "fpsgo" => toggle("fpsgoEnabled", true).to_string(),
        "bypass" => toggle("bypassEnabled", true).to_string(),
        "launchBoost" => toggle("gameLaunchBoost", true).to_string(),
        "boostDuration" => format!("{}s", parity.boost_duration.round() as i64),
        "memBoost" => toggle("launchMemoryBoost", true).to_string(),
        "sustainedGaming" => toggle("prefSustainedGaming", false).to_string(),
        "dynamicGpuCap" => toggle("prefDynamicGpuCap", true).to_string(),
        "disableAniso" => toggle("prefDisableAnisotropic", true).to_string(),
        "guardTemp" => format!("Global: {:.0}°C", parity.guard_temp),
        "guardBat" => format!("Global: {:.0}%", parity.guard_battery),
        "freezer" => "Other apps only".to_string(),
        _ => return String::new(),
    };
    format!("Global: {value}")
}

/// "N overrides · M inherit" summary shared by the App settings card and tests.
pub fn override_summary_label(overridden: usize, total: usize) -> String {
    let inherit = total.saturating_sub(overridden);
    format!(
        "{overridden} override{} · {inherit} inherit",
        if overridden == 1 { "" } else { "s" }
    )
}

fn governor_key(choice: &str) -> Option<(&'static str, &'static str)> {
    match choice {
        "govCpuDefault" => Some(("cpuDefault", "cpu")),
        "govCpuPerformance" => Some(("cpuPerformance", "cpu")),
        "govCpuPowersave" => Some(("cpuPowersave", "cpu")),
        "govIoBalanced" => Some(("ioBalanced", "io")),
        "govIoPerformance" => Some(("ioPerformance", "io")),
        "govIoPowersave" => Some(("ioPowersave", "io")),
        "govGpuBalanced" => Some(("gpuBalanced", "gpu")),
        "govGpuPerformance" => Some(("gpuPerformance", "gpu")),
        "govGpuPowersave" => Some(("gpuPowersave", "gpu")),
        _ => None,
    }
}

impl App {
    pub fn choice_value(&self, key: &str) -> String {
        if let Some(override_key) = override_key(key) {
            return self.app_override(override_key);
        }
        if let Some((governor_key, _)) = governor_key(key) {
            return self
                .parity
                .governor
                .get(governor_key)
                .cloned()
                .unwrap_or_default();
        }
        match key {
            "cpu" => self.tweaks.cpu.clone(),
            "gpu" => self.tweaks.gpu.clone(),
            "io" => self.tweaks.io.clone(),
            "thermal" => self.tweaks.thermal.clone(),
            "profile" => host::profile_key(self.host.profile as i64).to_string(),
            "refresh" => self.tweaks.refresh.clone(),
            "charging" => self.tweaks.charging.clone(),
            "graphics" => self
                .current_app()
                .map(|app| app.graphics.clone())
                .unwrap_or_else(|| "Balanced".into()),
            "texture" => self
                .current_app()
                .map(|app| app.texture.clone())
                .unwrap_or_else(|| "High".into()),
            "displayColor" => data::display_color_label(&self.parity.color.preset).to_string(),
            "gpuPowerCap" => self.parity.gpu_power_cap.clone(),
            "cpuBigCap" => host::cpu_cap_from_config(&self.parity.cpu_big_cap),
            "cpuLittleCap" => host::cpu_cap_from_config(&self.parity.cpu_little_cap),
            "logcatBuffer" => self.parity.logcat_buffer.clone(),
            "logcatVerbosity" => self.parity.logcat_verbosity.clone(),
            "preloadBudget" => self.parity.preload_budget.clone(),
            "renderEngine" => self.parity.render_engine.clone(),
            "scheduler" => self.advanced.scheduler.clone(),
            "gpuDriver" => self.advanced.gpu_driver.clone(),
            "sort" => self.sort_mode.clone(),
            "dnsMode" => {
                if !self.host.connected || !self.extras.dns_available {
                    String::new()
                } else {
                    match crate::extras::dns_value_label(
                        &self.extras.dns_mode,
                        &self.extras.dns_specifier,
                        true,
                    )
                    .as_str()
                    {
                        label @ ("Off" | "Automatic" | "AdGuard" | "Cloudflare") => {
                            label.to_string()
                        }
                        _ => "Custom".to_string(),
                    }
                }
            }
            "chargeLimit" => {
                if !self.host.connected || !self.extras.charge_supported {
                    String::new()
                } else {
                    match self.extras.charge_current {
                        value if value >= 100 => "Off".to_string(),
                        80 => "80%".to_string(),
                        85 => "85%".to_string(),
                        90 => "90%".to_string(),
                        value => format!("{value}%"),
                    }
                }
            }
            "tcpCongestion" => {
                if self.extras.tcp_current.is_empty() {
                    String::new()
                } else if self.extras.tcp_current == self.extras.tcp_default {
                    "Default".to_string()
                } else {
                    self.extras.tcp_current.clone()
                }
            }
            "cpuIdleGovernor" => {
                if self.extras.cpu_idle_current.is_empty() {
                    String::new()
                } else if self.extras.cpu_idle_current == self.extras.cpu_idle_default {
                    "Default".to_string()
                } else {
                    self.extras.cpu_idle_current.clone()
                }
            }
            "automation_charging" => self
                .pending_automation
                .as_ref()
                .map(|draft| draft.value.clone())
                .filter(|value| value == "unplugged")
                .unwrap_or_else(|| "plugged".to_string()),
            "automation_profile" => self
                .pending_automation
                .as_ref()
                .map(|draft| draft.profile.to_string())
                .unwrap_or_else(|| "2".to_string()),
            "automation_action" => self
                .pending_automation
                .as_ref()
                .map(|draft| draft.action.clone())
                .unwrap_or_else(|| "profile".to_string()),
            "automation_refresh_rate" | "automation_tweak_key" => self
                .pending_automation
                .as_ref()
                .map(|draft| draft.action_value.clone())
                .unwrap_or_default(),
            key if key.starts_with("profileRefresh_") => key
                .strip_prefix("profileRefresh_")
                .and_then(|raw| raw.parse::<u8>().ok())
                .filter(|profile| (1..=3).contains(profile))
                .map(|profile| self.profile_refresh_label(profile))
                .unwrap_or_default(),
            _ => String::new(),
        }
    }

    fn choice_spec(&self, key: &str) -> Option<ChoiceSpec> {
        let spec = match key {
            "cpu" => ChoiceSpec {
                title: "CPU governor".into(),
                subtitle: "How the eight cores ramp under load.".into(),
                foot: "The governor is applied immediately and saved to this device.".into(),
                options: self
                    .governor_options("cpu")
                    .iter()
                    .map(|value| {
                        ChoiceOption::new(
                            value,
                            value,
                            if value == "schedutil" {
                                "Balanced ramp · recommended"
                            } else if value == "performance" {
                                "Holds peak clocks · more heat"
                            } else if value == "powersave" {
                                "Locks low clocks · best battery"
                            } else {
                                "Read from this kernel"
                            },
                        )
                    })
                    .collect(),
            },
            "gpu" => ChoiceSpec {
                title: "GPU governor".into(),
                subtitle: "How the Mali GPU responds to load.".into(),
                foot: "A per-device setting, not a per-app profile.".into(),
                options: self
                    .governor_options("gpu")
                    .iter()
                    .map(|value| {
                        ChoiceOption::new(
                            value,
                            value,
                            if value == "simple_ondemand" {
                                "Dynamic scaling · recommended"
                            } else if value == "performance" {
                                "Highest clocks · runs hotter"
                            } else if value == "powersave" {
                                "Lower clocks · longer battery"
                            } else {
                                "Read from this Mali driver"
                            },
                        )
                    })
                    .collect(),
            },
            "io" => ChoiceSpec {
                title: "I/O scheduler".into(),
                subtitle: "Queueing strategy for storage requests.".into(),
                foot: "Changing this can briefly stutter heavy writes.".into(),
                options: self
                    .governor_options("io")
                    .iter()
                    .map(|value| {
                        ChoiceOption::new(
                            value,
                            value,
                            if value == "bfq" {
                                "Fair queueing · desktop feel"
                            } else if value == "none" {
                                "Minimal overhead · UFS friendly"
                            } else {
                                "Read from this kernel"
                            },
                        )
                    })
                    .collect(),
            },
            "thermal" => ChoiceSpec {
                title: "Thermal profile".into(),
                subtitle: "How aggressively the phone protects itself.".into(),
                foot: "The profile never disables thermal protection entirely.".into(),
                options: opts(&[
                    ("balanced", "Balanced", "Comfortable skin temps · recommended"),
                    ("performance", "Performance", "Holds clocks longer · warmer"),
                    ("battery", "Battery first", "Lower clocks · quieter games"),
                ]),
            },
            "profile" if crate::preview::active() => ChoiceSpec {
                title: "Change profile".into(),
                subtitle: "Try a performance profile in the web preview.".into(),
                foot: "The preview uses simulated readings. Your device stays unchanged.".into(),
                options: opts(&[
                    ("performance", "Performance", "Prioritize frame rate and responsiveness"),
                    ("balanced", "Balanced", "Balance performance and battery life"),
                    ("battery", "Eco", "Limit power use for longer sessions"),
                ]),
            },
            "profile" => ChoiceSpec {
                title: "Stellarium profile".into(),
                subtitle: "The daemon applies the same three profiles as AZenith.".into(),
                foot: "Choosing a profile turns auto mode off so the daemon accepts the manual pick."
                    .into(),
                options: opts(&[
                    ("performance", "Performance", "1 · Peak clocks, maximum frames"),
                    ("balanced", "Balanced", "2 · Adaptive, recommended daily"),
                    ("battery", "Eco", "3 · Battery first, lower ceilings"),
                ]),
            },
            "refresh" => ChoiceSpec {
                title: "Refresh rate".into(),
                subtitle: "The panel mode the system will resolve to.".into(),
                foot: "No “Default” ambiguity — the active value is always shown.".into(),
                options: opts(&[
                    ("120", "120 Hz", "Matches the panel · adaptive LTPO"),
                    ("90", "90 Hz", "Middle ground · a little cooler"),
                    ("60", "60 Hz", "Battery saver · most consistent"),
                ]),
            },
            "charging" => ChoiceSpec {
                title: "Charging limit".into(),
                subtitle: "Stop at a level that puts less stress on the cell.".into(),
                foot: "A notification appears when the limit is reached.".into(),
                options: opts(&[
                    ("80", "80%", "Longest cell life"),
                    ("85", "85%", "Recommended balance"),
                    ("90", "90%", "A little more headroom"),
                    ("100", "100%", "Full charge · more heat"),
                ]),
            },
            "graphics" => ChoiceSpec {
                title: "Graphics preset".into(),
                subtitle: "Shape detail, frame rate, and heat together.".into(),
                foot: "Per-app values are saved even when the service is paused.".into(),
                options: opts(&[
                    ("Battery saver", "Battery saver", "Low detail · longest sessions"),
                    ("Performance", "Performance", "Consistent frames · lighter detail"),
                    ("Balanced", "Balanced", "Good detail · comfortable thermals"),
                    ("Quality", "Quality", "Maximum detail · runs warmer"),
                ]),
            },
            "texture" => ChoiceSpec {
                title: "Texture quality".into(),
                subtitle: "Higher textures use more memory and bandwidth.".into(),
                foot: "Most games need a restart to reload textures.".into(),
                options: opts(&[
                    ("Low", "Low", "Least memory · softest detail"),
                    ("Medium", "Medium", "Small footprint"),
                    ("High", "High", "Recommended for 8 GB+"),
                    ("Ultra", "Ultra", "Sharpest · may stutter"),
                ]),
            },
            "displayColor" => ChoiceSpec {
                title: "Display color".into(),
                subtitle: "A panel-wide preset, applied through SurfaceFlinger.".into(),
                foot: "Pick a quick look here. Tweaks > Color Scheme exposes the exact RGB balance and saturation behind the preset.".into(),
                options: opts(&[
                    ("Natural", "Natural", "Stock panel balance · closest to sRGB"),
                    ("Vivid", "Vivid", "More saturation · punchier games"),
                    ("Warm", "Warm", "Softer whites · easier at night"),
                    ("Cool", "Cool", "Bluer whites · sharper daylight"),
                    ("AMOLED", "AMOLED", "Deep blacks · high contrast"),
                ]),
            },
            "app_performanceLite" => override_spec(
                "Performance Lite",
                "Limit peak CPU frequency for this app.",
                &["Default", "On", "Off"],
            ),
            "app_preload" => override_spec(
                "Game Preloading",
                "Warm runtime libraries when this app starts.",
                &["Default", "On", "Off"],
            ),
            "app_priority" => override_spec(
                "App Priority",
                "Boost I/O scheduling priority for this app.",
                &["Default", "On", "Off"],
            ),
            "app_dnd" => override_spec(
                "Do Not Disturb",
                "Silence notifications while this app is active.",
                &["Default", "On", "Off"],
            ),
            "app_refresh" => override_spec(
                "Refresh Rate",
                "Override the global panel refresh mode.",
                &["Default", "60 Hz", "90 Hz", "120 Hz"],
            ),
            "app_renderer" => {
                let values = self.renderer_options();
                override_spec_values(
                    "Render Engine",
                    "Select a graphics backend for this app.",
                    &values,
                )
            }
            "app_gpuCap" => {
                let mut options = vec![
                    ChoiceOption::new("Default", "Default", "Use the global GPU Power Cap"),
                    ChoiceOption::new("Disabled", "Disabled", "No GPU clock cap for this app"),
                ];
                for opp in sorted_opps(&self.host.gpu_opps) {
                    let title = format!("{} MHz", opp.freq_mhz);
                    options.push(ChoiceOption::new(
                        &title,
                        &title,
                        &opp_sub(opp, "Only while this app is active"),
                    ));
                }
                let foot = if self.host.gpu_opps.is_empty() {
                    "The GPU OPP table could not be read on this device, so only Default and Disabled are offered (Status unknown).".to_string()
                } else {
                    "Clocks, voltages and power come from this device's kernel OPP table. Per-app values apply only while this app is active; Default inherits the global GPU Power Cap.".to_string()
                };
                ChoiceSpec {
                    title: "Per-game GPU Cap".into(),
                    subtitle: "Limit the GPU clock for this app only.".into(),
                    foot,
                    options,
                }
            }
            "app_cpuBigCap" | "app_cpuLittleCap" => {
                let is_big = key == "app_cpuBigCap";
                let cluster = if is_big {
                    self.host.big_cpu_cluster()
                } else {
                    self.host.little_cpu_cluster()
                };
                let mut options = vec![ChoiceOption::new(
                    "Default",
                    "Default",
                    if is_big {
                        "Follow the global big-core cap"
                    } else {
                        "Follow the global little-core cap"
                    },
                )];
                let foot;
                match cluster {
                    None => {
                        foot = "CPU cluster frequencies could not be read from this kernel (Status unknown). Default and Disabled are still saved for this app; no clock is invented.".to_string();
                    }
                    Some(cluster) if cluster.freqs_khz.is_empty() => {
                        foot = format!(
                            "The kernel did not expose scaling_available_frequencies for {} (Status unknown). Default and Disabled are still saved for this app.",
                            if cluster.policy.is_empty() {
                                "this cluster"
                            } else {
                                cluster.policy.as_str()
                            }
                        );
                    }
                    Some(cluster) => {
                        let mut freqs = cluster.freqs_khz.clone();
                        freqs.sort_unstable();
                        freqs.dedup();
                        freqs.reverse();
                        for khz in &freqs {
                            let title = host::cpu_khz_label(*khz);
                            let sub = if *khz == cluster.max_khz {
                                "Kernel maximum · effectively no extra ceiling"
                            } else {
                                "Applied only while this app is active"
                            };
                            options.push(ChoiceOption::new(&khz.to_string(), &title, sub));
                        }
                        foot = "Options are the real scaling_available_frequencies reported by this kernel cluster. Default follows the global CPU cap; Disabled removes the ceiling while this app is active.".to_string();
                    }
                }
                options.push(ChoiceOption::new(
                    "Disabled",
                    "Disabled",
                    if is_big {
                        "No big-core ceiling for this app"
                    } else {
                        "No little-core ceiling for this app"
                    },
                ));
                ChoiceSpec {
                    title: if is_big {
                        "Per-game big-core cap".into()
                    } else {
                        "Per-game little-core cap".into()
                    },
                    subtitle: if is_big {
                        "Maximum clock for the highest-frequency CPU cluster while this app is active."
                            .into()
                    } else {
                        "Maximum clock for the efficiency CPU cluster while this app is active."
                            .into()
                    },
                    foot,
                    options,
                }
            }
            "app_sustainedGaming" => override_spec(
                "Sustained Gaming",
                "Cap CPU and GPU clocks for this app only.",
                &["Default", "On", "Off"],
            ),
            "app_dynamicGpuCap" => override_spec(
                "Dynamic GPU Cap",
                "Override the global dynamic GPU OPP cap for this app.",
                &["Default", "On", "Off"],
            ),
            "app_disableAniso" => override_spec(
                "Disable Anisotropic Filtering",
                "Raise GPU fill rate at the cost of texture sharpness for this app.",
                &["Default", "On", "Off"],
            ),
            "app_guardTemp" => override_spec(
                "Thermal Guard temperature",
                "SoC temperature limit used for this game only while Thermal guard is on.",
                &["Default", "40", "42", "45", "48", "50", "55"],
            ),
            "app_guardBat" => override_spec(
                "Thermal Guard battery",
                "Battery level limit used for this game only while discharging.",
                &["Default", "10", "15", "20", "25", "30"],
            ),
            "app_freezer" => override_spec(
                "App Freezer",
                "Freeze this app while a game runs so it cannot steal CPU or RAM. Choose Keep running to whitelist it instead.",
                &["Default", "Freeze", "Keep running"],
            ),
            "app_fpsgo" => override_spec(
                "Per-game FPSGO",
                "Override the global MediaTek frame-rate governor.",
                &["Default", "On", "Off"],
            ),
            "app_bypass" => override_spec(
                "Bypass Charging",
                "Override bypass charging for this app.",
                &["Default", "On", "Off"],
            ),
            "app_launchBoost" => override_spec(
                "Per-game Launch Boost",
                "Override the launch boost for this game.",
                &["Default", "On", "Off"],
            ),
            "app_boostDuration" => override_spec(
                "Per-game Boost Duration",
                "How long the launch boost holds the raised ceilings.",
                &["Default", "15s", "20s", "25s", "30s", "45s", "60s"],
            ),
            "app_memBoost" => override_spec(
                "Per-game Memory & I/O Boost",
                "Override the one-shot memory compaction and I/O burst on launch.",
                &["Default", "On", "Off"],
            ),
            "preloadBudget" => ChoiceSpec {
                title: "Preload budget".into(),
                subtitle: "How much memory the daemon may spend warming game runtimes.".into(),
                foot: "Higher budgets preload more libraries and can speed up first launch, at the cost of RAM.".into(),
                options: opts(&[
                    ("250M", "250 MB", "Lightest · low-RAM devices"),
                    ("500M", "500 MB", "AZenith default"),
                    ("750M", "750 MB", "More preloaded libraries"),
                    ("1G", "1 GB", "Aggressive · 8 GB+ devices"),
                    ("2G", "2 GB", "Maximum preload · 12 GB+ devices"),
                ]),
            },
            "gpuPowerCap" => {
                let mut options = vec![ChoiceOption::new(
                    "Disabled",
                    "Disabled",
                    "Use the kernel default GPU clock ceiling",
                )];
                for opp in sorted_opps(&self.host.gpu_opps) {
                    let title = format!("{} MHz", opp.freq_mhz);
                    options.push(ChoiceOption::new(&title, &title, &opp_sub(opp, "")));
                }
                let (subtitle, foot) = if self.host.gpu_opps.is_empty() {
                    (
                        "The GPU OPP table could not be read from this device (Status unknown)."
                            .to_string(),
                        "Only Disabled is offered until the kernel exposes a real OPP table. No hardcoded clock list is used.".to_string(),
                    )
                } else {
                    (
                        "Pick the exact GPU clock from the kernel OPP table, with the voltage and power reported for each step.".to_string(),
                        "Options come from your device's OPP table and show the real voltage and power per step. Live clock and GPU temperature are shown when the kernel exposes them. Applied immediately when Performance is active.".to_string(),
                    )
                };
                ChoiceSpec {
                    title: "GPU Power Cap".into(),
                    subtitle,
                    foot,
                    options,
                }
            }
            "cpuBigCap" | "cpuLittleCap" => {
                let is_big = key == "cpuBigCap";
                let cluster = if is_big {
                    self.host.big_cpu_cluster()
                } else {
                    self.host.little_cpu_cluster()
                };
                let saved = if is_big {
                    &self.parity.cpu_big_cap
                } else {
                    &self.parity.cpu_little_cap
                };
                let saved_clean = host::cpu_cap_from_config(saved);
                let mut options = vec![ChoiceOption::new(
                    "Disabled",
                    "Disabled",
                    if is_big {
                        "Let the big cluster scale to its kernel maximum"
                    } else {
                        "Let the little cluster scale to its kernel maximum"
                    },
                )];
                let foot;
                match cluster {
                    None => {
                        foot = "CPU cluster frequencies could not be read from this kernel (Status unknown). Only Disabled is offered; no clock is invented.".to_string();
                    }
                    Some(cluster) if cluster.freqs_khz.is_empty() => {
                        foot = format!(
                            "The kernel did not expose scaling_available_frequencies for {} (Status unknown). Only Disabled is offered.",
                            if cluster.policy.is_empty() {
                                "this cluster"
                            } else {
                                cluster.policy.as_str()
                            }
                        );
                    }
                    Some(cluster) => {
                        let mut freqs = cluster.freqs_khz.clone();
                        freqs.sort_unstable();
                        freqs.dedup();
                        freqs.reverse();
                        for khz in &freqs {
                            let title = host::cpu_khz_label(*khz);
                            let sub = if *khz == cluster.max_khz {
                                "Kernel maximum · effectively no extra ceiling"
                            } else {
                                "Applied to this cluster immediately"
                            };
                            options.push(ChoiceOption::new(&khz.to_string(), &title, sub));
                        }
                        let mut text = "Options are the real scaling_available_frequencies reported by this kernel cluster. Disabled removes the ceiling; ceilings also apply while gaming profiles are active.".to_string();
                        if saved_clean != "Disabled"
                            && !options.iter().any(|option| option.value == saved_clean)
                        {
                            text.push_str(&format!(
                                " Saved ceiling {} is not listed by this cluster.",
                                host::cpu_cap_label(&saved_clean)
                            ));
                        }
                        foot = text;
                    }
                }
                ChoiceSpec {
                    title: if is_big {
                        "CPU big-core cap".into()
                    } else {
                        "CPU little-core cap".into()
                    },
                    subtitle: if is_big {
                        "Maximum clock for the highest-frequency CPU cluster (big cores)."
                            .into()
                    } else {
                        "Optional maximum clock for the efficiency CPU cluster (little cores)."
                            .into()
                    },
                    foot,
                    options,
                }
            }
            "logcatBuffer" => ChoiceSpec {
                title: "Logcat buffer size".into(),
                subtitle: "Size of the Android logcat ring buffers held by logd.".into(),
                foot: "Sets persist.logd.size and runs logcat -G, then verifies with logcat -g. Skipped while Disable System Logging is on: nothing is restarted in that state and only the saved value changes.".into(),
                options: opts(&[
                    ("Default", "Default", "Keep the platform default buffer size"),
                    ("64 KB", "64 KB", "Smallest ring · least RAM"),
                    ("256 KB", "256 KB", "Modest ring buffer"),
                    ("1 MB", "1 MB", "Larger ring · more history"),
                    ("4 MB", "4 MB", "Largest ring · most RAM"),
                ]),
            },
            "logcatVerbosity" => ChoiceSpec {
                title: "Logcat verbosity".into(),
                subtitle: "Global minimum priority written to logcat via persist.log.tag.".into(),
                foot: "Sets persist.log.tag; Default resets it to the platform value. Apps and services may need a restart to pick up the new level, and file logs such as the AZenith log are unaffected.".into(),
                options: opts(&[
                    ("Default", "Default", "Platform default · reset persist.log.tag"),
                    ("Warnings", "Warnings", "W and above · warnings and errors"),
                    ("Errors", "Errors", "E and above · errors only"),
                    ("Silent", "Silent", "Suppress logcat output · file logs still work"),
                ]),
            },
            "govCpuDefault" => ChoiceSpec {
                title: "Default CPU Governor".into(),
                subtitle: "Governor used by the Balanced profile.".into(),
                foot: "Available values are representative of this MediaTek kernel.".into(),
                options: self.governor_options("cpu")
                    .iter()
                    .map(|value| {
                        ChoiceOption::new(
                            value,
                            value,
                            if *value == "schedutil" {
                                "Balanced ramp · recommended"
                            } else {
                                "Use this kernel policy"
                            },
                        )
                    })
                    .collect(),
            },
            "govCpuPerformance" => ChoiceSpec {
                title: "Performance CPU Governor".into(),
                subtitle: "CPU policy while Performance mode is active.".into(),
                foot: "Thermal protection remains enabled.".into(),
                options: self.governor_options("cpu")
                    .iter()
                    .map(|value| ChoiceOption::new(value, value, "Performance profile policy"))
                    .collect(),
            },
            "govCpuPowersave" => ChoiceSpec {
                title: "Powersave CPU Governor".into(),
                subtitle: "CPU policy while Battery Saver is active.".into(),
                foot: "Available values are representative of this MediaTek kernel.".into(),
                options: self.governor_options("cpu")
                    .iter()
                    .map(|value| ChoiceOption::new(value, value, "Powersave profile policy"))
                    .collect(),
            },
            "govIoBalanced" => ChoiceSpec {
                title: "Balanced I/O Scheduler".into(),
                subtitle: "Storage queue policy for Balanced mode.".into(),
                foot: "Changing the scheduler may briefly interrupt heavy writes.".into(),
                options: self.governor_options("io")
                    .iter()
                    .map(|value| ChoiceOption::new(value, value, "I/O queue policy"))
                    .collect(),
            },
            "govIoPerformance" => ChoiceSpec {
                title: "Performance I/O Scheduler".into(),
                subtitle: "Storage queue policy for Performance mode.".into(),
                foot: "Only schedulers exposed by the kernel are selectable.".into(),
                options: self.governor_options("io")
                    .iter()
                    .map(|value| ChoiceOption::new(value, value, "I/O queue policy"))
                    .collect(),
            },
            "govIoPowersave" => ChoiceSpec {
                title: "Powersave I/O Scheduler".into(),
                subtitle: "Storage queue policy for Battery Saver.".into(),
                foot: "Only schedulers exposed by the kernel are selectable.".into(),
                options: self.governor_options("io")
                    .iter()
                    .map(|value| ChoiceOption::new(value, value, "I/O queue policy"))
                    .collect(),
            },
            "govGpuBalanced" => ChoiceSpec {
                title: "Balanced GPU Governor".into(),
                subtitle: "Mali policy used by Balanced mode.".into(),
                foot: "Available options depend on the GPU driver and kernel.".into(),
                options: self.governor_options("gpu")
                    .iter()
                    .map(|value| ChoiceOption::new(value, value, "Mali GPU policy"))
                    .collect(),
            },
            "govGpuPerformance" => ChoiceSpec {
                title: "Performance GPU Governor".into(),
                subtitle: "Mali policy used by Performance mode.".into(),
                foot: "Thermal protection remains enabled.".into(),
                options: self.governor_options("gpu")
                    .iter()
                    .map(|value| ChoiceOption::new(value, value, "Mali GPU policy"))
                    .collect(),
            },
            "govGpuPowersave" => ChoiceSpec {
                title: "Powersave GPU Governor".into(),
                subtitle: "Mali policy used by Battery Saver.".into(),
                foot: "Available options depend on the GPU driver and kernel.".into(),
                options: self.governor_options("gpu")
                    .iter()
                    .map(|value| ChoiceOption::new(value, value, "Mali GPU policy"))
                    .collect(),
            },
            "renderEngine" => {
                let values = self.renderer_options();
                ChoiceSpec {
                    title: "Current Render Engine".into(),
                    subtitle: "Select a preferred Android composition backend.".into(),
                    foot: "Only renderers this device can actually switch to are listed. The daemon falls back to SkiaGL when Vulkan composition is disabled.".into(),
                    options: values
                        .iter()
                        .map(|value| {
                            ChoiceOption::new(value, value, renderer_sub(value))
                        })
                        .collect(),
                }
            }
            "scheduler" => ChoiceSpec {
                title: "CPU scheduler".into(),
                subtitle: "The algorithm that places tasks on cores.".into(),
                foot: "A reboot is recommended after changing the scheduler.".into(),
                options: opts(&[
                    ("CFS", "CFS", "Completely fair · mature default"),
                    ("EEVDF", "EEVDF", "Latency-aware · newer kernel"),
                ]),
            },
            "gpuDriver" => {
                let values = if self.host.gpu_drivers.is_empty() {
                    vec![
                        "Turnip 24.1".to_string(),
                        "Mesa 24.2".to_string(),
                        "Stock Adreno".to_string(),
                    ]
                } else {
                    self.host.gpu_drivers.clone()
                };
                ChoiceSpec {
                    title: "GPU driver".into(),
                    subtitle: if self.host.gpu_vendor.is_empty() {
                        "Vulkan driver used by supported apps.".into()
                    } else {
                        format!(
                            "{} · {}",
                            self.host.gpu_vendor,
                            if self.host.gpu_model.is_empty() {
                                "detected driver"
                            } else {
                                self.host.gpu_model.as_str()
                            }
                        )
                    },
                    foot: "Only driver families that match this GPU are listed. Stock is the safest fallback.".into(),
                    options: values
                        .iter()
                        .map(|value| ChoiceOption::new(value, value, driver_sub(value)))
                        .collect(),
                }
            }
            "sort" => ChoiceSpec {
                title: "Sort apps".into(),
                subtitle: "Applies to the profile library only.".into(),
                foot: "Recently opened puts the apps you tune most at the top.".into(),
                options: opts(&[
                    ("name", "Name (A–Z)", "Alphabetical order"),
                    ("recent", "Recently opened", "Most recently tuned first"),
                    ("category", "Category", "Games, media, then tools"),
                ]),
            },
            "dnsMode" => ChoiceSpec {
                title: "Private DNS".into(),
                subtitle: "Android's global Private DNS mode and TLS hostname.".into(),
                foot: "Writes private_dns_mode and private_dns_specifier, then reads them back. Custom asks for a valid hostname before writing.".into(),
                options: opts(&[
                    ("Off", "Off", "Use the network-provided DNS only"),
                    ("Automatic", "Automatic", "Opportunistic DNS-over-TLS · opportunistic"),
                    ("AdGuard", "AdGuard", "dns.adguard-dns.com"),
                    ("Cloudflare", "Cloudflare", "one.one.one.one"),
                    ("Custom", "Custom…", "Enter your own DNS-over-TLS hostname"),
                ]),
            },
            "chargeLimit" => {
                let foot = if !self.extras.charge_supported {
                    "No writable charge limit node was found on this device, so nothing is written. Off, 80%, 85% and 90% are only offered once the kernel exposes a real node.".to_string()
                } else if self.extras.charge_path.is_empty() {
                    "Writes the probed charge limit node and reads it back. Off releases the limit (100%).".to_string()
                } else {
                    format!(
                        "Writes {} and reads it back. Off releases the limit (100%).",
                        self.extras.charge_path
                    )
                };
                ChoiceSpec {
                    title: "Charge limit".into(),
                    subtitle: "Stop charging at a fixed level to put less stress on the cell.".into(),
                    foot,
                    options: opts(&[
                        ("Off", "Off (100%)", "Release the charge limit"),
                        ("80%", "80%", "Longest cell life"),
                        ("85%", "85%", "Recommended balance"),
                        ("90%", "90%", "A little more headroom"),
                    ]),
                }
            }
            "tcpCongestion" => {
                let default = if self.extras.tcp_default.is_empty() {
                    "device default".to_string()
                } else {
                    self.extras.tcp_default.clone()
                };
                let mut options = vec![ChoiceOption::new(
                    "Default",
                    "Default",
                    &format!("Restore the device default ({default})"),
                )];
                for value in &self.extras.tcp_available {
                    if value.is_empty() {
                        continue;
                    }
                    options.push(ChoiceOption::new(
                        value,
                        value,
                        if value == "bbr" {
                            "Bottleneck bandwidth and RTT · experimental"
                        } else {
                            "Listed by this kernel · experimental"
                        },
                    ));
                }
                ChoiceSpec {
                    title: "TCP congestion control".into(),
                    subtitle: "Experimental · kernel congestion control algorithm.".into(),
                    foot: "Writes /proc/sys/net/ipv4/tcp_congestion_control and reads it back. Default restores the value saved before the first change; if the kernel rejects a value, the previous value stays.".into(),
                    options,
                }
            }
            "cpuIdleGovernor" => {
                let default = if self.extras.cpu_idle_default.is_empty() {
                    "device default".to_string()
                } else {
                    self.extras.cpu_idle_default.clone()
                };
                let mut options = vec![ChoiceOption::new(
                    "Default",
                    "Default",
                    &format!("Restore the device default ({default})"),
                )];
                for value in &self.extras.cpu_idle_available {
                    if value.is_empty() {
                        continue;
                    }
                    options.push(ChoiceOption::new(
                        value,
                        value,
                        if value == "teo" {
                            "Timer events oriented · experimental"
                        } else if value == "menu" {
                            "Menu governor · experimental"
                        } else {
                            "Listed by this kernel · experimental"
                        },
                    ));
                }
                ChoiceSpec {
                    title: "CPU idle governor".into(),
                    subtitle: "Experimental · cpuidle governor for idle states.".into(),
                    foot: "Writes /sys/devices/system/cpu/cpuidle/current_governor and reads it back. Default restores the value saved before the first change; if the kernel rejects a value, the previous value stays.".into(),
                    options,
                }
            }
            "automation_charging" => ChoiceSpec {
                title: "Charger state".into(),
                subtitle: "Pick when the rule should switch profiles.".into(),
                foot: "Evaluated by the AZenith daemon in the background. Plug state comes from /sys/class/power_supply online nodes; rules do nothing when it is unknown. When the daemon is unavailable, the rule falls back to evaluating while Stellarium is open.".into(),
                options: opts(&[
                    ("plugged", "Charger connected", "When a charger is plugged in"),
                    ("unplugged", "Charger disconnected", "When the charger is unplugged"),
                ]),
            },
            "automation_action" => ChoiceSpec {
                title: "What should this rule do?".into(),
                subtitle: "Pick the action the daemon runs when the trigger matches.".into(),
                foot: "The daemon applies the action through the normal config path, so each change is recorded in the audit log with the automation source. Rules can also be tested from the list without changing anything.".into(),
                options: opts(&[
                    ("profile", "Switch profile", "Performance, Balanced or Eco"),
                    ("bypass_on", "Bypass charging on", "Enable charging bypass"),
                    ("bypass_off", "Bypass charging off", "Disable charging bypass"),
                    ("refresh_rate", "Refresh rate", "Auto or a fixed Hz"),
                    ("thermal_core_on", "ThermalCore on", "Enable ThermalCore"),
                    ("thermal_core_off", "ThermalCore off", "Disable ThermalCore"),
                    ("recorder_start", "Start FPS recorder", "Record the running game"),
                    ("recorder_stop", "Stop FPS recorder", "Finalize the recording"),
                    ("dnd_on", "Do Not Disturb on", "Enable DND"),
                    ("dnd_off", "Do Not Disturb off", "Disable DND"),
                    ("tweak_on", "Turn a tweak on", "Enable one boolean setting"),
                    ("tweak_off", "Turn a tweak off", "Disable one boolean setting"),
                ]),
            },
            "automation_refresh_rate" => ChoiceSpec {
                title: "Refresh rate".into(),
                subtitle: "Rate applied when the rule fires".into(),
                foot: "Auto clears the per-app refresh-rate overrides so Android chooses; a fixed rate applies it through the daemon refresh-rate helper.".into(),
                options: opts(&[
                    ("auto", "Auto", "Let Android pick the rate"),
                    ("60", "60 Hz", "Fixed 60 Hz"),
                    ("90", "90 Hz", "Fixed 90 Hz"),
                    ("120", "120 Hz", "Fixed 120 Hz"),
                    ("144", "144 Hz", "Fixed 144 Hz"),
                ]),
            },
            "automation_tweak_key" => ChoiceSpec {
                title: "Tweak to change".into(),
                subtitle: "Only boolean settings can be switched by a rule".into(),
                foot: "The after value is written to config.json with the automation audit source. Core switches such as auto_mode, disable_tweak and bypass_path are intentionally not available.".into(),
                options: opts(&[
                    ("launch_boost", "Launch boost", "Boost on game launch"),
                    ("thermal_guard", "Thermal guard", "Throttle near the temperature cap"),
                    ("sustained_gaming", "Sustained gaming", "Long-session governor profile"),
                    ("dynamic_gpu_cap", "Dynamic GPU cap", "Adapt GPU ceiling"),
                    ("app_preload", "App preload", "Preload game libraries"),
                    ("ged_aniso", "GED anisotropic", "Texture filtering tweak"),
                    ("fstrim", "FSTRIM", "Trim free blocks on launch"),
                    ("gaming_io", "Gaming I/O", "I/O tuning"),
                    ("gaming_memory", "Gaming memory", "Memory tuning"),
                    ("justintime", "Just-in-time compile", "JIT tuning"),
                    ("kill_logd", "Kill logd", "Stop logging during games"),
                    ("ksm", "KSM", "Kernel same-page merging"),
                    ("schedtunes", "Schedtunes", "CPU scheduler tuning"),
                    ("sf_image", "SF image pipeline", "SurfaceFlinger image pipeline"),
                    ("sfl", "SurfaceFlinger latency", "SF latency tuning"),
                    ("touch_rate", "Touch rate", "Touch sampling tweak"),
                    ("ue4_affinity", "UE4 affinity", "Unreal Engine CPU affinity"),
                    ("use_fpsgo", "MediaTek FPSGO", "Use FPSGO"),
                    ("fpsged", "FPSGED", "FPSGO parameters"),
                    ("mali_sched", "Mali scheduler", "GPU scheduling tweak"),
                    ("clear_bg", "Clear background", "Free background apps"),
                    ("disable_trace", "Disable tracing", "Turn off trace during games"),
                ]),
            },
            "automation_profile" => ChoiceSpec {
                title: "Switch to profile".into(),
                subtitle: "The profile this automation rule applies.".into(),
                foot: "Uses the same profile switch as the profile sheet, including the saved per-profile refresh rate. A rule firing switches AZenith to manual mode for that profile.".into(),
                options: opts(&[
                    ("1", "Performance", "1 · Peak clocks, maximum frames"),
                    ("2", "Balanced", "2 · Adaptive, recommended daily"),
                    ("3", "Eco", "3 · Battery first, lower ceilings"),
                ]),
            },
            key if key.starts_with("profileRefresh_") => {
                let profile = key
                    .strip_prefix("profileRefresh_")
                    .and_then(|raw| raw.parse::<u8>().ok())
                    .filter(|profile| (1..=3).contains(profile))
                    .unwrap_or(0);
                if profile == 0 {
                    return None;
                }
                let mut options = vec![ChoiceOption::new(
                    "Auto",
                    "Auto",
                    "Follow the system refresh rate",
                )];
                for hz in &self.host.refresh_rates {
                    let title = format!("{hz} Hz");
                    options.push(ChoiceOption::new(
                        &title,
                        &title,
                        "Applied when this profile is active",
                    ));
                }
                let foot = if !self.host.connected {
                    "Connect to the Android host to apply saved refresh rates.".to_string()
                } else if self.host.refresh_rates.is_empty() {
                    "The display did not report supported refresh rates (Status unknown), so only Auto is offered.".to_string()
                } else {
                    format!(
                        "Selectable rates come from the display modes reported by this device. Saved per profile and applied when switching profiles, including the profile Quick Settings tile."
                    )
                };
                let name = crate::extras::rule_profile_label(profile);
                ChoiceSpec {
                    title: format!("{name} refresh rate"),
                    subtitle: format!("Panel refresh rate applied while {name} is active."),
                    foot,
                    options,
                }
            }
            _ => return None,
        };
        Some(spec)
    }

    fn governor_options(&self, kind: &str) -> Vec<String> {
        let live = match kind {
            "cpu" => &self.host.available_cpu,
            "io" => &self.host.available_io,
            "gpu" => &self.host.available_mali,
            _ => return Vec::new(),
        };
        if live.is_empty() {
            data::parity_governors(kind)
                .iter()
                .map(|value| value.to_string())
                .collect()
        } else {
            live.clone()
        }
    }

    /// Renderer backends the daemon can really select on this device.
    pub fn renderer_options(&self) -> Vec<String> {
        if self.host.renderer_options.is_empty() {
            return vec!["Default".to_string(), "SkiaGL".to_string()];
        }
        let mut values = self.host.renderer_options.clone();
        if !values.iter().any(|value| value == "Default") {
            values.insert(0, "Default".to_string());
        }
        values
    }

    /// Drops saved choices that this GPU/renderer stack cannot honour.
    pub fn sanitize_hardware_choices(&mut self) {
        if !self.host.gpu_drivers.is_empty()
            && !self
                .host
                .gpu_drivers
                .iter()
                .any(|driver| driver == &self.advanced.gpu_driver)
        {
            self.advanced.gpu_driver = self.host.gpu_drivers[0].clone();
            host::set_pref("ui.gpuDriver", &self.advanced.gpu_driver);
        }
        if !self.host.renderer_options.is_empty() {
            self.parity.render_engine = sanitize_renderer_value(
                &self.host.renderer_options,
                &self.parity.render_engine,
            );
        }
    }

    /// Human-readable value of the global setting an app row inherits when
    /// its override is left on Default.
    pub fn override_global_hint(&self, key: &str) -> String {
        override_hint_text(&self.parity, &self.host, &self.tweaks, key)
    }

    /// Counts active overrides on the app currently open in App settings
    /// against the seventeen known override rows.
    /// Human-readable text for an App settings override row. Per-app CPU
    /// caps are stored as kHz strings but shown in MHz like their sheet options.
    pub fn app_override_label(&self, key: &str) -> String {
        let value = self.app_override(key);
        match key {
            "cpuBigCap" | "cpuLittleCap" if value != "Default" && value != "Disabled" => {
                host::cpu_cap_label(&value)
            }
            _ => value,
        }
    }

    pub fn current_app_overrides(&self) -> (usize, usize) {
        let total = OVERRIDE_KEYS.len();
        let overridden = self
            .current_app()
            .map(|app| {
                OVERRIDE_KEYS
                    .iter()
                    .filter(|key| {
                        app.overrides
                            .get(**key)
                            .is_some_and(|value| !value.is_empty() && value != "Default")
                    })
                    .count()
            })
            .unwrap_or(0);
        (overridden, total.saturating_sub(overridden))
    }

    pub fn override_summary_text(&self) -> String {
        let (overridden, inherit) = self.current_app_overrides();
        override_summary_label(overridden, overridden + inherit)
    }

    /// Updates the override summary, per-row inherited hints and highlight
    /// state from the current app and global settings.
    pub fn render_override_state(&self) {
        let (overridden, inherit) = self.current_app_overrides();
        dom::set_text(
            "#overrideCounts",
            &override_summary_label(overridden, overridden + inherit),
        );
        if let Some(button) = dom::by_id("resetOverridesBtn") {
            if let Some(button) = button.dyn_ref::<HtmlButtonElement>() {
                button.set_disabled(overridden == 0);
            }
            dom::set_attr_el(
                &button,
                "aria-disabled",
                if overridden == 0 { "true" } else { "false" },
            );
        }
        for row in dom::qsa("[data-choice]") {
            let choice = dom::get_attr_el(&row, "data-choice").unwrap_or_default();
            let Some(key) = override_key(&choice) else {
                continue;
            };
            let active = self
                .current_app()
                .and_then(|app| app.overrides.get(key))
                .is_some_and(|value| !value.is_empty() && value != "Default");
            dom::toggle_class(&row, "is-overridden", active);
            if let Some(hint) = dom::qs_within(&row, "[data-global-hint]") {
                let text = self.override_global_hint(key);
                if !text.is_empty() {
                    dom::set_text_el(&hint, &text);
                }
            }
        }
    }

    pub fn confirm_reset_overrides(&mut self) {
        let (overridden, _) = self.current_app_overrides();
        if overridden == 0 {
            self.toast("No overrides to reset", "rotate");
            return;
        }
        let name = self
            .current_app()
            .map(|app| app.name.clone())
            .unwrap_or_else(|| "this app".into());
        let mut options = ModalOptions::new("Reset app overrides?");
        options.body = format!(
            "All {overridden} override{} for {name} return to Default and inherit the global settings again.",
            if overridden == 1 { "" } else { "s" }
        );
        options.icon = "i-rotate".into();
        options.tone = "danger".into();
        options.confirm_label = "Reset overrides".into();
        options.action = Some(ModalAction::ResetOverrides);
        self.open_modal(options);
    }

    pub fn reset_current_app_overrides(&mut self) {
        let Some(app) = self.current_app() else {
            return;
        };
        let pkg = app.pkg.clone();
        let service = app.service;
        let keys: Vec<&'static str> = OVERRIDE_KEYS
            .iter()
            .copied()
            .filter(|key| {
                app.overrides
                    .get(*key)
                    .is_some_and(|value| !value.is_empty() && value != "Default")
            })
            .collect();
        if keys.is_empty() {
            self.toast("No overrides to reset", "rotate");
            return;
        }
        if let Some(app) = self.current_app_mut() {
            for key in &keys {
                app.overrides.remove(*key);
            }
        }
        if self.host.connected && service {
            for key in &keys {
                if let Some((config_key, config_value)) =
                    host::app_override_to_config(key, "Default")
                {
                    host::set_app_config(&pkg, config_key, &config_value);
                }
            }
        }
        self.render_parity_summaries();
        self.render_apps();
        self.sync_switches();
        self.toast(
            &format!(
                "{} override{} reset · inheriting global",
                keys.len(),
                if keys.len() == 1 { "" } else { "s" }
            ),
            "rotate",
        );
    }

    pub fn open_choice(&mut self, key: &str) {
        if matches!(key, "gpuPowerCap" | "cpuBigCap" | "cpuLittleCap")
            && crate::prefs::pref_support(self, key) == crate::prefs::Support::Unsupported
        {
            let message = format!(
                "{} is not supported on this device",
                crate::prefs::label(key)
            );
            self.toast(&message, "alert");
            return;
        }
        let Some(spec) = self.choice_spec(key) else {
            return;
        };
        let selected = self.choice_value(key);
        self.sheet_key = Some(key.to_string());
        dom::set_text("#sheetTitle", &spec.title);
        dom::set_text("#sheetSubtitle", &spec.subtitle);
        dom::set_text("#sheetFoot", &spec.foot);
        let html: String = spec
            .options
            .iter()
            .map(|option| {
                let active = option.value == selected;
                format!(
                    r#"<button type="button" class="sheet-option {}" data-sheet-value="{}" aria-pressed="{}">
          <span class="so-main">
            <span class="so-title">{}</span>
            {}
          </span>
          <span class="so-radio" aria-hidden="true"></span>
        </button>"#,
                    if active { "is-selected" } else { "" },
                    dom::html_escape(&option.value),
                    active,
                    dom::html_escape(&option.title),
                    if option.sub.is_empty() {
                        String::new()
                    } else {
                        format!(
                            r#"<span class="so-sub">{}</span>"#,
                            dom::html_escape(&option.sub)
                        )
                    }
                )
            })
            .collect();
        dom::set_html("#sheetOptions", &html);
        self.open_layer("sheetLayer");
        gloo_timers::callback::Timeout::new(20, || {
            if let Some(target) = dom::qs("#sheetOptions .is-selected")
                .or_else(|| dom::qs("#sheetOptions .sheet-option"))
            {
                dom::focus_el(&target);
            }
        })
        .forget();
    }

    pub fn apply_sheet_choice(&mut self, value: &str) {
        let Some(key) = self.sheet_key.clone() else {
            return;
        };
        let Some(spec) = self.choice_spec(&key) else {
            return;
        };
        let Some(option) = spec.options.iter().find(|option| option.value == value) else {
            return;
        };
        if key == "automation_charging" {
            // The choice opens the action picker next, so do not close it after.
            self.close_sheet();
            self.automation_set_charging(value);
            return;
        }
        if key == "automation_action" {
            self.close_sheet();
            self.automation_set_action(value);
            return;
        }
        if key == "automation_refresh_rate" || key == "automation_tweak_key" {
            self.close_sheet();
            self.automation_set_action_value(value);
            return;
        }
        if key == "automation_profile" {
            let profile = value.parse::<u8>().unwrap_or(0);
            self.close_sheet();
            self.automation_finish(profile);
            return;
        }
        if matches!(
            key.as_str(),
            "dnsMode" | "chargeLimit" | "tcpCongestion" | "cpuIdleGovernor"
        ) || key.starts_with("profileRefresh_")
        {
            // These rows report their own outcome and may open a follow-up
            // modal (Custom DNS hostname), so close the sheet first.
            self.close_sheet();
            match key.as_str() {
                "dnsMode" => self.apply_dns_choice(value),
                "chargeLimit" => self.apply_charge_choice(value),
                "tcpCongestion" => self.apply_tcp_congestion_choice(value),
                "cpuIdleGovernor" => self.apply_cpu_idle_choice(value),
                _ => {
                    if let Some(profile) = key
                        .strip_prefix("profileRefresh_")
                        .and_then(|raw| raw.parse::<u8>().ok())
                    {
                        self.set_profile_refresh_value(profile, value);
                    }
                }
            }
            return;
        }
        self.apply_choice_value(&key, value);
        self.close_sheet();
        if matches!(
            key.as_str(),
            "gpuPowerCap" | "cpuBigCap" | "cpuLittleCap" | "logcatBuffer" | "logcatVerbosity"
        ) {
            // The Preferences commit already reported the outcome (with Undo).
            return;
        }
        self.toast(&format!("{} · {}", spec.title, option.title), "check");
    }

    fn apply_choice_value(&mut self, key: &str, value: &str) {
        self.pending_choice_note = None;
        if let Some(override_key) = override_key(key) {
            self.set_app_override(override_key, value);
            if let Some(target) =
                dom::qs(&format!("[data-override-value='{override_key}']"))
            {
                let label = self.app_override_label(override_key);
                dom::set_text_el(&target, &label);
            }
            if self.host.connected {
                if let Some(app) = self.current_app() {
                    if app.service {
                        if let Some((config_key, config_value)) =
                            host::app_override_to_config(override_key, value)
                        {
                            host::set_app_config(&app.pkg, config_key, &config_value);
                        }
                    }
                }
            }
            self.sync_app_boost_lock();
            self.render_override_state();
            return;
        }
        if let Some((governor_key, kind)) = governor_key(key) {
            self.parity
                .governor
                .insert(governor_key.to_string(), value.to_string());
            if kind == "cpu" {
                self.tweaks.cpu = value.into();
            } else if kind == "io" {
                self.tweaks.io = value.into();
            } else if kind == "gpu" {
                self.tweaks.gpu = value.into();
            }
            if self.host.connected {
                if let Some(config_key) = host::governor_config_key(governor_key) {
                    host::set_config(config_key, value);
                }
                let current = self.host.profile;
                if host::governor_profile(governor_key) == Some(current) {
                    if let Some(command) = host::governor_command(governor_key) {
                        host::profilesettings(command, value);
                    }
                }
            }
            self.render_governor();
            self.render_tweaks();
            return;
        }
        match key {
            "cpu" => {
                self.tweaks.cpu = value.into();
                self.parity
                    .governor
                    .insert("cpuDefault".into(), value.into());
                if self.host.connected {
                    host::set_config("custom_default_cpu_gov", value);
                    if self.host.profile == 2 {
                        host::profilesettings("setsgov", value);
                    }
                }
                self.render_tweaks();
            }
            "gpu" => {
                self.tweaks.gpu = value.into();
                self.parity
                    .governor
                    .insert("gpuBalanced".into(), value.into());
                if self.host.connected {
                    host::set_config("custom_default_mali_gov", value);
                    if self.host.profile == 2 {
                        host::profilesettings("setsMaliGov", value);
                    }
                }
                self.render_tweaks();
            }
            "io" => {
                self.tweaks.io = value.into();
                self.parity
                    .governor
                    .insert("ioBalanced".into(), value.into());
                if self.host.connected {
                    host::set_config("custom_default_io", value);
                    if self.host.profile == 2 {
                        host::profilesettings("setsIO", value);
                    }
                }
                self.render_tweaks();
            }
            "thermal" | "profile" => {
                self.push_profile(value);
            }
            "refresh" => {
                self.tweaks.refresh = value.into();
                if let Ok(hz) = value.parse::<u32>() {
                    if crate::preview::active() {
                        self.host.refresh = hz;
                        dom::set_text("#homeRefreshValue", &format!("{hz} Hz"));
                    } else {
                        host::set_refresh_rate(hz);
                    }
                }
                self.render_tweaks();
            }
            "charging" => {
                self.tweaks.charging = value.into();
                if self.host.connected {
                    if let Ok(level) = value.parse::<i64>() {
                        host::set_config_int("auto_cutoff_threshold", level);
                    }
                }
                self.render_tweaks();
            }
            "graphics" => {
                if let Some(app) = self.current_app_mut() {
                    app.graphics = value.into();
                }
                if let Some(target) = dom::qs("[data-setting='graphics']") {
                    dom::set_text_el(&target, value);
                }
                self.render_apps();
            }
            "texture" => {
                if let Some(app) = self.current_app_mut() {
                    app.texture = value.into();
                }
                if let Some(target) = dom::qs("[data-setting='texture']") {
                    dom::set_text_el(&target, value);
                }
                self.render_apps();
            }
            "displayColor" => {
                let preset = data::display_color_key(value);
                self.apply_color_preset(preset);
                self.push_color_scheme();
                host::set_pref("ui.displayColor", value);
                self.render_more();
                self.toast(&format!("Display color · {value}"), "palette");
            }
            "gpuPowerCap" => {
                let before = crate::prefs::pref_values(self);
                let mut after = before.clone();
                after.gpu_power_cap = value.into();
                if after.gpu_power_cap != "Disabled"
                    && after
                        .toggles
                        .get("prefDynamicGpuCap")
                        .copied()
                        .unwrap_or(false)
                {
                    after.toggles.insert("prefDynamicGpuCap".into(), false);
                    self.pending_choice_note =
                        Some("Dynamic GPU cap off · conflicts with GPU Power Cap".into());
                }
                let action = format!("GPU Power Cap · {}", value);
                let outcome =
                    crate::prefs::commit_pref_values(self, before, &mut after, &action);
                let note = self.pending_choice_note.take();
                crate::prefs::finish_choice_outcome(
                    self,
                    &outcome,
                    &action,
                    "check",
                    note.as_deref(),
                );
            }
            "cpuBigCap" | "cpuLittleCap" => {
                let before = crate::prefs::pref_values(self);
                let mut after = before.clone();
                if key == "cpuBigCap" {
                    after.cpu_big_cap = value.into();
                } else {
                    after.cpu_little_cap = value.into();
                }
                let action = format!(
                    "{} · {}",
                    crate::prefs::label(key),
                    host::cpu_cap_label(value)
                );
                let outcome = crate::prefs::commit_pref_values(self, before, &mut after, &action);
                crate::prefs::finish_choice_outcome(self, &outcome, &action, "check", None);
            }
            "logcatBuffer" => {
                let before = crate::prefs::pref_values(self);
                let mut after = before.clone();
                after.logcat_buffer = crate::prefs::sanitize_logcat_buffer(value);
                let action = format!("{} · {}", crate::prefs::label(key), after.logcat_buffer);
                let outcome = crate::prefs::commit_pref_values(self, before, &mut after, &action);
                crate::prefs::finish_choice_outcome(self, &outcome, &action, "check", None);
            }
            "logcatVerbosity" => {
                let before = crate::prefs::pref_values(self);
                let mut after = before.clone();
                after.logcat_verbosity = crate::prefs::sanitize_logcat_verbosity(value);
                let action = format!(
                    "{} · {}",
                    crate::prefs::label(key),
                    after.logcat_verbosity
                );
                let outcome = crate::prefs::commit_pref_values(self, before, &mut after, &action);
                crate::prefs::finish_choice_outcome(self, &outcome, &action, "check", None);
            }
            "preloadBudget" => {
                self.parity.preload_budget = value.into();
                if self.host.connected {
                    host::set_config("preload_budget", value);
                }
                self.render_tweaks();
            }
            "renderEngine" => {
                self.parity.render_engine = value.into();
                if self.host.connected {
                    let config = host::renderer_to_config(value);
                    host::set_config("renderer", config);
                    host::profilesettings("setrender", config);
                }
                self.render_parity_summaries();
            }
            "scheduler" => {
                self.advanced.scheduler = value.into();
                host::set_pref("ui.scheduler", value);
                self.render_advanced();
            }
            "gpuDriver" => {
                self.advanced.gpu_driver = value.into();
                host::set_pref("ui.gpuDriver", value);
                self.render_advanced();
            }
            "sort" => {
                self.sort_mode = value.into();
                self.render_apps();
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn override_keys_cover_every_choice_row_once() {
        assert_eq!(OVERRIDE_KEYS.len(), 19);
        let mut seen = std::collections::HashSet::new();
        for key in OVERRIDE_KEYS {
            assert!(seen.insert(key), "duplicate override key {key}");
            let choice = format!("app_{key}");
            assert_eq!(override_key(&choice), Some(key), "choice {choice}");
        }
        assert_eq!(override_key("app_unknown"), None);
        assert_eq!(override_key("refresh"), None);
    }

    #[test]
    fn override_hints_follow_global_settings() {
        let parity = Parity::default();
        let mut host = HostStatus::default();
        let mut tweaks = Tweaks::default();
        assert_eq!(
            override_hint_text(&parity, &host, &tweaks, "performanceLite"),
            "Global: Off"
        );
        assert_eq!(override_hint_text(&parity, &host, &tweaks, "preload"), "Global: Off");
        assert_eq!(override_hint_text(&parity, &host, &tweaks, "priority"), "Global: On");
        assert_eq!(override_hint_text(&parity, &host, &tweaks, "dnd"), "Global: Off");
        assert_eq!(override_hint_text(&parity, &host, &tweaks, "refresh"), "Global: Auto");
        tweaks.refresh = "120 Hz".into();
        assert_eq!(
            override_hint_text(&parity, &host, &tweaks, "refresh"),
            "Global: 120 Hz"
        );
        host.refresh = 90;
        assert_eq!(
            override_hint_text(&parity, &host, &tweaks, "refresh"),
            "Global: 90 Hz"
        );
        for (key, expected) in [
            ("renderer", "Global: System default"),
            ("gpuCap", "Global: Disabled"),
            ("cpuBigCap", "Global: Disabled"),
            ("cpuLittleCap", "Global: Disabled"),
            ("fpsgo", "Global: Off"),
            ("bypass", "Global: Off"),
            ("launchBoost", "Global: On"),
            ("boostDuration", "Global: 25s"),
            ("memBoost", "Global: On"),
            ("sustainedGaming", "Global: Off"),
            ("dynamicGpuCap", "Global: Off"),
            ("disableAniso", "Global: Off"),
        ] {
            assert_eq!(override_hint_text(&parity, &host, &tweaks, key), expected, "{key}");
        }
        let mut parity = Parity::default();
        parity.render_engine = "Vulkan".into();
        parity.gpu_power_cap = "1750 MHz".into();
        parity.boost_duration = 12.6;
        parity.toggles.insert("dndGaming".into(), true);
        parity.toggles.insert("prefSustainedGaming".into(), true);
        parity.toggles.insert("prefDynamicGpuCap".into(), false);
        parity.toggles.insert("prefDisableAnisotropic".into(), false);
        assert_eq!(
            override_hint_text(&parity, &host, &tweaks, "sustainedGaming"),
            "Global: On"
        );
        assert_eq!(
            override_hint_text(&parity, &host, &tweaks, "dynamicGpuCap"),
            "Global: Off"
        );
        assert_eq!(
            override_hint_text(&parity, &host, &tweaks, "disableAniso"),
            "Global: Off"
        );
        assert_eq!(
            override_hint_text(&parity, &host, &tweaks, "renderer"),
            "Global: Vulkan"
        );
        assert_eq!(
            override_hint_text(&parity, &host, &tweaks, "gpuCap"),
            "Global: 1750 MHz"
        );
        assert_eq!(
            override_hint_text(&parity, &host, &tweaks, "boostDuration"),
            "Global: 13s"
        );
        assert_eq!(override_hint_text(&parity, &host, &tweaks, "dnd"), "Global: On");
        assert_eq!(override_hint_text(&parity, &host, &tweaks, "missing"), "");
        parity.cpu_big_cap = "1800000".into();
        parity.cpu_little_cap = "Disabled".into();
        assert_eq!(
            override_hint_text(&parity, &host, &tweaks, "cpuBigCap"),
            "Global: 1800 MHz"
        );
        assert_eq!(
            override_hint_text(&parity, &host, &tweaks, "cpuLittleCap"),
            "Global: Disabled"
        );
    }

    #[test]
    fn override_summary_and_profile_count_ignore_default_values() {
        assert_eq!(override_summary_label(0, 17), "0 overrides · 17 inherit");
        assert_eq!(override_summary_label(1, 17), "1 override · 16 inherit");
        assert_eq!(override_summary_label(3, 17), "3 overrides · 14 inherit");
        assert_eq!(override_summary_label(20, 17), "20 overrides · 0 inherit");

        let mut apps = data::seed_apps();
        let app = &mut apps[0];
        let base = app.override_count();
        app.overrides.insert("dnd".into(), "Default".into());
        app.overrides.insert("refresh".into(), String::new());
        app.overrides.insert("preload".into(), "Off".into());
        app.overrides.insert("renderer".into(), "Vulkan".into());
        assert_eq!(app.override_count(), base + 2);
        assert!(app.has_active_overrides());
        app.overrides.clear();
        assert_eq!(app.override_count(), 0);
        assert!(!app.has_active_overrides());
    }

    #[test]
    fn opp_sub_reports_real_voltage_and_power_only() {
        let full = GpuOppInfo {
            index: 0,
            freq_mhz: 1750,
            volt_mv: 1087.5,
            power_mw: 2505,
        };
        assert_eq!(opp_sub(&full, ""), "1087.5 mV · 2505 mW");
        assert_eq!(
            opp_sub(&full, "Only while this app is active"),
            "1087.5 mV · 2505 mW · Only while this app is active"
        );
        let bare = GpuOppInfo {
            index: 3,
            freq_mhz: 1500,
            volt_mv: 0.0,
            power_mw: 0,
        };
        assert_eq!(
            opp_sub(&bare, ""),
            "Read from this device GPU OPP table"
        );
    }
}
