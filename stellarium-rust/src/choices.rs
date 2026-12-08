use crate::data;
use crate::dom;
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
    let options = values
        .iter()
        .map(|value| {
            ChoiceOption::new(
                value,
                value,
                if *value == "Default" {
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
                options: opts(&[
                    ("schedutil", "Schedutil", "Balanced ramp · recommended"),
                    ("performance", "Performance", "Holds peak clocks · more heat"),
                    ("powersave", "Powersave", "Locks low clocks · best battery"),
                ]),
            },
            "gpu" => ChoiceSpec {
                title: "GPU governor".into(),
                subtitle: "How the Mali GPU responds to load.".into(),
                foot: "A per-device setting, not a per-app profile.".into(),
                options: opts(&[
                    (
                        "simple_ondemand",
                        "Mali balanced",
                        "Dynamic scaling · recommended",
                    ),
                    ("performance", "Mali boost", "Highest clocks · runs hotter"),
                    ("powersave", "Mali powersave", "Lower clocks · longer battery"),
                ]),
            },
            "io" => ChoiceSpec {
                title: "I/O scheduler".into(),
                subtitle: "Queueing strategy for storage requests.".into(),
                foot: "Changing this can briefly stutter heavy writes.".into(),
                options: opts(&[
                    ("mq-deadline", "MQ Deadline", "Low-latency · recommended"),
                    ("bfq", "BFQ", "Fair queueing · desktop feel"),
                    ("none", "None", "Minimal overhead · UFS friendly"),
                ]),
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
            "app_renderer" => override_spec(
                "Render Engine",
                "Select a graphics backend for this app.",
                &[
                    "Default",
                    "SkiaVK",
                    "SkiaVK (Threaded)",
                    "SkiaGL",
                    "SkiaGL (Threaded)",
                    "OpenGL ES",
                    "OpenGL ES (Threaded)",
                    "Vulkan",
                ],
            ),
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
                options: data::parity_governors("cpu")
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
                options: data::parity_governors("cpu")
                    .iter()
                    .map(|value| ChoiceOption::new(value, value, "Performance profile policy"))
                    .collect(),
            },
            "govCpuPowersave" => ChoiceSpec {
                title: "Powersave CPU Governor".into(),
                subtitle: "CPU policy while Battery Saver is active.".into(),
                foot: "Available values are representative of this MediaTek kernel.".into(),
                options: data::parity_governors("cpu")
                    .iter()
                    .map(|value| ChoiceOption::new(value, value, "Powersave profile policy"))
                    .collect(),
            },
            "govIoBalanced" => ChoiceSpec {
                title: "Balanced I/O Scheduler".into(),
                subtitle: "Storage queue policy for Balanced mode.".into(),
                foot: "Changing the scheduler may briefly interrupt heavy writes.".into(),
                options: data::parity_governors("io")
                    .iter()
                    .map(|value| ChoiceOption::new(value, value, "I/O queue policy"))
                    .collect(),
            },
            "govIoPerformance" => ChoiceSpec {
                title: "Performance I/O Scheduler".into(),
                subtitle: "Storage queue policy for Performance mode.".into(),
                foot: "Only schedulers exposed by the kernel are selectable.".into(),
                options: data::parity_governors("io")
                    .iter()
                    .map(|value| ChoiceOption::new(value, value, "I/O queue policy"))
                    .collect(),
            },
            "govIoPowersave" => ChoiceSpec {
                title: "Powersave I/O Scheduler".into(),
                subtitle: "Storage queue policy for Battery Saver.".into(),
                foot: "Only schedulers exposed by the kernel are selectable.".into(),
                options: data::parity_governors("io")
                    .iter()
                    .map(|value| ChoiceOption::new(value, value, "I/O queue policy"))
                    .collect(),
            },
            "govGpuBalanced" => ChoiceSpec {
                title: "Balanced GPU Governor".into(),
                subtitle: "Mali policy used by Balanced mode.".into(),
                foot: "Available options depend on the GPU driver and kernel.".into(),
                options: data::parity_governors("gpu")
                    .iter()
                    .map(|value| ChoiceOption::new(value, value, "Mali GPU policy"))
                    .collect(),
            },
            "govGpuPerformance" => ChoiceSpec {
                title: "Performance GPU Governor".into(),
                subtitle: "Mali policy used by Performance mode.".into(),
                foot: "Thermal protection remains enabled.".into(),
                options: data::parity_governors("gpu")
                    .iter()
                    .map(|value| ChoiceOption::new(value, value, "Mali GPU policy"))
                    .collect(),
            },
            "govGpuPowersave" => ChoiceSpec {
                title: "Powersave GPU Governor".into(),
                subtitle: "Mali policy used by Battery Saver.".into(),
                foot: "Available options depend on the GPU driver and kernel.".into(),
                options: data::parity_governors("gpu")
                    .iter()
                    .map(|value| ChoiceOption::new(value, value, "Mali GPU policy"))
                    .collect(),
            },
            "renderEngine" => ChoiceSpec {
                title: "Current Render Engine".into(),
                subtitle: "Select a preferred Android composition backend.".into(),
                foot: "Default allows the system to choose the most compatible renderer.".into(),
                options: [
                    "Default",
                    "SkiaVK",
                    "SkiaVK (Threaded)",
                    "SkiaGL",
                    "SkiaGL (Threaded)",
                    "OpenGL ES",
                    "OpenGL ES (Threaded)",
                    "Vulkan",
                ]
                .iter()
                .map(|value| {
                    ChoiceOption::new(
                        value,
                        value,
                        if *value == "Default" {
                            "System managed · SkiaGL"
                        } else {
                            "Use when supported by the app"
                        },
                    )
                })
                .collect(),
            },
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
            "gpuDriver" => ChoiceSpec {
                title: "GPU driver".into(),
                subtitle: "Vulkan driver used by supported apps.".into(),
                foot: "Compatibility varies by app. Stock is the safest fallback.".into(),
                options: opts(&[
                    ("Turnip 24.1", "Turnip 24.1", "Recommended for emulators"),
                    ("Mesa 24.2", "Mesa 24.2", "Newer · experimental"),
                    ("Stock Adreno", "Stock Adreno", "Vendor driver · most compatible"),
                ]),
            },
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
            return;
        }
        if let Some((governor_key, _)) = governor_key(key) {
            self.parity
                .governor
                .insert(governor_key.to_string(), value.to_string());
            self.render_governor();
            return;
        }
        match key {
            "cpu" => {
                self.tweaks.cpu = value.into();
                self.render_tweaks();
            }
            "gpu" => {
                self.tweaks.gpu = value.into();
                self.render_tweaks();
            }
            "io" => {
                self.tweaks.io = value.into();
                self.render_tweaks();
            }
            "thermal" => {
                self.tweaks.thermal = value.into();
                self.render_tweaks();
            }
            "refresh" => {
                self.tweaks.refresh = value.into();
                self.render_tweaks();
            }
            "charging" => {
                self.tweaks.charging = value.into();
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
            }
            "renderEngine" => {
                self.parity.render_engine = value.into();
                self.render_parity_summaries();
            }
            "haptics" => {
                self.more.haptics = value.into();
                self.render_more();
            }
            "scheduler" => {
                self.advanced.scheduler = value.into();
                self.render_advanced();
            }
            "gpuDriver" => {
                self.advanced.gpu_driver = value.into();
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
