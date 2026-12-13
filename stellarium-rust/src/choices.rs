use crate::data;
use crate::dom;
use crate::host;
use crate::state::App;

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
        "app_fpsgo" => Some("fpsgo"),
        "app_bypass" => Some("bypass"),
        "app_launchBoost" => Some("launchBoost"),
        "app_boostDuration" => Some("boostDuration"),
        "app_memBoost" => Some("memBoost"),
        _ => None,
    }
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
            "displayColor" => self.more.display_color.clone(),
            "gpuPowerCap" => self.parity.gpu_power_cap.clone(),
            "preloadBudget" => self.parity.preload_budget.clone(),
            "renderEngine" => self.parity.render_engine.clone(),
            "haptics" => self.more.haptics.clone(),
            "scheduler" => self.advanced.scheduler.clone(),
            "gpuDriver" => self.advanced.gpu_driver.clone(),
            "sort" => self.sort_mode.clone(),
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
                subtitle: "How the AMOLED panel renders colour.".into(),
                foot: "This changes the panel profile only, not the app theme.".into(),
                options: opts(&[
                    ("Natural", "Natural", "Closest to sRGB · calmer"),
                    ("Vivid", "Vivid", "Saturated · punchier games"),
                    ("sRGB", "sRGB", "Strict colour accuracy"),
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
                let mut values: Vec<&str> = vec!["Default"];
                values.extend(data::DEVICE_GPU_OPP.iter());
                override_spec("Per-game GPU Cap", "Limit Mali GPU clock for this app.", &values)
            }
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
                let options = data::DEVICE_GPU_OPP
                    .iter()
                    .map(|value| {
                        ChoiceOption::new(
                            value,
                            value,
                            if *value == "Disabled" {
                                "Use the kernel default clock ceiling"
                            } else {
                                "Read from this device GPU OPP table"
                            },
                        )
                    })
                    .collect();
                ChoiceSpec {
                    title: "GPU Power Cap".into(),
                    subtitle: "Pick the exact Mali GPU clock in the Performance profile to cut heat and power draw.".into(),
                    foot: "The list is read from your device OPP table, so it only offers clocks this GPU actually supports. MediaTek only; applied immediately when Performance is active.".into(),
                    options,
                }
            }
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
            "haptics" => ChoiceSpec {
                title: "Haptics".into(),
                subtitle: "Strength of taps, toggles, and sliders.".into(),
                foot: "This prototype previews the picker; hardware vibration is unchanged.".into(),
                options: opts(&[
                    ("Off", "Off", "No haptic feedback"),
                    ("Light", "Light", "Subtle taps"),
                    ("Medium", "Medium", "Recommended balance"),
                    ("Strong", "Strong", "Firm, noticeable feedback"),
                ]),
            },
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

    pub fn open_choice(&mut self, key: &str) {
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
        self.apply_choice_value(&key, value);
        self.close_sheet();
        self.toast(
            &format!("{} · {}", spec.title, option.title),
            "check",
        );
    }

    fn apply_choice_value(&mut self, key: &str, value: &str) {
        if let Some(override_key) = override_key(key) {
            self.set_app_override(override_key, value);
            if let Some(target) =
                dom::qs(&format!("[data-override-value='{override_key}']"))
            {
                dom::set_text_el(&target, value);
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
                    host::set_refresh_rate(hz);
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
                self.more.display_color = value.into();
                self.render_more();
            }
            "gpuPowerCap" => {
                self.parity.gpu_power_cap = value.into();
                dom::set_text("#gpuPowerCapValue", value);
                if self.host.connected {
                    let config = host::gpu_cap_to_config(value);
                    host::set_config("gpu_cap", &config);
                    host::profilesettings("SetGpuCap", &config);
                }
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
            "haptics" => {
                self.more.haptics = value.into();
                self.render_more();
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
