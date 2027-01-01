use wasm_bindgen::JsCast;
use web_sys::HtmlInputElement;

use crate::data;
use crate::dom;
use crate::host;
use crate::state::{App, AppProfile};
use crate::theme;

impl App {
    pub fn render_everything(&self) {
        self.render_apps();
        self.populate_app();
        self.render_tweaks();
        self.render_advanced();
        self.render_more();
        self.render_governor();
        self.render_bypass();
        self.render_color();
        self.render_parity_summaries();
        self.render_guard_controls();
        self.render_prefs_presets();
        self.render_prefs_ui();
        self.render_game_space();
        self.render_extras();
        self.render_recorder();
        self.render_automation();
        self.apply_appearance();
        self.apply_layout_visibility();
    }

    pub(crate) fn app_list_notice(&self, native: bool) -> Option<&'static str> {
        if !native {
            Some("Device apps unavailable in the browser")
        } else if self.apps_loaded {
            None
        } else if self.host_poll_full_pending || !self.host_sync_started {
            Some("Loading device apps…")
        } else if self.host_snapshot_stamp <= 0.0 {
            Some("Device apps could not be loaded")
        } else {
            Some("Device app list unavailable")
        }
    }

    pub fn render_apps(&self) {
        let notice = self.app_list_notice(host::present());
        let term = dom::input_value("#appSearch").trim().to_lowercase();
        let mut visible: Vec<&AppProfile> = self
            .apps
            .iter()
            .filter(|app| {
                let matches_filter = self.filter == "all" || app.category == self.filter;
                let matches_override = !self.only_overridden || app.has_active_overrides();
                let matches_search = term.is_empty()
                    || app.name.to_lowercase().contains(&term)
                    || app.pkg.to_lowercase().contains(&term);
                matches_filter && matches_override && matches_search
            })
            .collect();

        visible.sort_by(|a, b| match self.sort_mode.as_str() {
            "recent" => self
                .last_used
                .get(&b.id)
                .copied()
                .unwrap_or(0)
                .cmp(&self.last_used.get(&a.id).copied().unwrap_or(0)),
            "category" => a
                .category
                .cmp(&b.category)
                .then_with(|| a.name.cmp(&b.name)),
            _ => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
        });

        let game_space_row = if self
            .parity
            .toggles
            .get("gameSpaceShortcut")
            .copied()
            .unwrap_or(false)
        {
            r##"<button class="row app-row" data-action="enter-game-space" aria-label="Open Game Space">
          <span class="app-icon gs"><svg class="i"><use href="#i-gamepad"></use></svg></span>
          <span class="row-main">
            <span class="row-title">Game Space</span>
            <span class="pkg">com.stellarium.gamespace</span>
            <span class="row-chips"><span class="chip chip-accent">Shortcut</span><span class="chip chip-dim">Overlay</span></span>
          </span>
          <svg class="chev chev-accent"><use href="#i-external"></use></svg>
        </button>"##
        } else {
            ""
        };

        let egg_term = term == "moon" || term == "observatory";
        let egg_row = if egg_term {
            r##"<button class="row app-row egg-result" data-egg-result="observatory" aria-label="Open the hidden Observatory result">
        <span class="app-icon egg-app-icon"><svg class="i"><use href="#i-moon"></use></svg></span>
        <span class="row-main">
          <span class="row-title">Observatory</span>
          <span class="pkg">not.installed.sky</span>
          <span class="row-chips"><span class="chip chip-accent">Secret</span><span class="chip chip-dim">Search</span></span>
        </span>
        <svg class="chev"><use href="#i-chevron-right"></use></svg>
      </button>"##
        } else {
            ""
        };

        let rows: String = visible
            .iter()
            .map(|app| {
                let has_img = !app.icon_data.is_empty();
                let mark = if !has_img {
                    dom::html_escape(&app.initials)
                } else {
                    format!(
                        "<img src=\"{}\" alt=\"\" loading=\"lazy\">",
                        app.icon_data
                    )
                };
                format!(
                    r##"<button class="row app-row" data-app="{}" aria-label="Open {} settings">
        <span class="app-icon {}{}">{}</span>
        <span class="row-main">
          <span class="row-title">{}</span>
          <span class="pkg">{}</span>
          <span class="row-chips">{}</span>
        </span>
        <svg class="chev"><use href="#i-chevron-right"></use></svg>
      </button>"##,
                    dom::html_escape(&app.id),
                    dom::html_escape(&app.name),
                    dom::html_escape(&app.icon),
                    if has_img { " has-img" } else { "" },
                    mark,
                    dom::html_escape(&app.name),
                    dom::html_escape(&app.pkg),
                    app_chips(app)
                )
            })
            .collect();

        dom::set_html("#appList", &format!("{egg_row}{game_space_row}{rows}"));
        dom::set_hidden("#appEmpty", !visible.is_empty() || egg_term);
        if visible.is_empty() && !egg_term {
            let (mood, message) = if self.apps.is_empty() {
                ("sleepy", notice.unwrap_or("No device apps or configured profiles"))
            } else if self.only_overridden {
                if term.is_empty() {
                    ("curious", "No apps have overrides yet.")
                } else {
                    ("curious", "No overridden apps match that search.")
                }
            } else if term.is_empty() {
                ("curious", "No apps match this filter.")
            } else {
                ("curious", "No apps match that search.")
            };
            dom::set_html(
                "#appEmpty",
                &format!(
                    "{}<span>{}</span>",
                    dom::mascot_svg(mood, "empty-mascot"),
                    message
                ),
            );
        }

        let shortcut_count = if self
            .parity
            .toggles
            .get("gameSpaceShortcut")
            .copied()
            .unwrap_or(false)
        {
            1
        } else {
            0
        };
        let count = visible.len();
        let notice_suffix = if self.apps.is_empty() {
            String::new()
        } else {
            notice.map(|text| format!(" · {text}")).unwrap_or_default()
        };
        dom::set_text(
            "#appCount",
            &format!(
                "{} {}{}{}{}",
                count,
                if count == 1 { "app" } else { "apps" },
                if shortcut_count > 0 {
                    " · 1 shortcut"
                } else {
                    ""
                },
                if egg_term { " · 1 hidden result" } else { "" },
                notice_suffix
            ),
        );
        if self.apps.is_empty() {
            if let Some(notice) = notice {
                dom::set_text(
                    "#appCount",
                    &format!("{notice}{}", if shortcut_count > 0 { " · 1 shortcut" } else { "" }),
                );
            }
        }
        dom::set_text(
            "#sortLabel",
            match self.sort_mode.as_str() {
                "recent" => "Recent",
                "category" => "Grouped",
                _ => "A–Z",
            },
        );

        for chip in dom::qsa(".filter-chip[data-filter]") {
            let active = dom::get_attr_el(&chip, "data-filter").as_deref() == Some(&self.filter);
            dom::toggle_class(&chip, "is-active", active);
        }
        for chip in dom::qsa("[data-filter-overridden]") {
            dom::toggle_class(&chip, "is-active", self.only_overridden);
            dom::set_attr_el(
                &chip,
                "aria-pressed",
                if self.only_overridden { "true" } else { "false" },
            );
        }
        let overridden_apps = self
            .apps
            .iter()
            .filter(|app| app.has_active_overrides())
            .count();
        dom::set_text("#overriddenCount", &overridden_apps.to_string());
        for counter in dom::qsa("[data-count-for]") {
            let key = dom::get_attr_el(&counter, "data-count-for").unwrap_or_default();
            let count = if key == "all" {
                self.apps.len()
            } else {
                self.apps.iter().filter(|app| app.category == key).count()
            };
            dom::set_text_el(&counter, &count.to_string());
        }
    }

    pub fn render_service(&self) {
        if let Some(app) = self.current_app() {
            if let Some(chip) = dom::qs("[data-app-service-chip]") {
                let _ = chip.set_attribute(
                    "class",
                    &format!(
                        "chip {}",
                        if app.service { "chip-green" } else { "chip-red" }
                    ),
                );
                chip.set_inner_html(if app.service {
                    "<span class=\"dot green\"></span> Active"
                } else {
                    "<span class=\"dot\" style=\"background:var(--red)\"></span> Paused"
                });
            }
        }
        self.sync_switches();
    }

    /// Per-app resolution copy built from the real panel size reported by the
    /// Android shell, instead of assuming the demo device's 1080 × 2460 panel.
    pub(crate) fn res_help(&self, res: f64) -> String {
        let width = self.host.width;
        let height = self.host.height;
        if res >= 99.5 {
            if width > 0 && height > 0 {
                format!("Native {width} × {height}")
            } else {
                "Native resolution".to_string()
            }
        } else if width > 0 && height > 0 {
            format!(
                "Renders at {} × {}",
                (f64::from(width) * res / 100.0).round(),
                (f64::from(height) * res / 100.0).round()
            )
        } else {
            format!("Renders at {res:.0}% of the panel")
        }
    }

    pub fn populate_app(&self) {
        let Some(app) = self.current_app() else {
            return;
        };
        dom::set_text("#appName", &app.name);
        dom::set_text("#appCardName", &app.name);
        dom::set_text("#appPkg", &app.pkg);
        dom::set_text("#appVersion", &format!("v{}", app.version));
        if let Some(icon) = dom::by_id("appIcon") {
            let mut class = format!("app-icon xl {}", app.icon);
            if !app.icon_data.is_empty() {
                class.push_str(" has-img");
            }
            let _ = icon.set_attribute("class", &class);
            if app.icon_data.is_empty() {
                dom::set_text_el(&icon, &app.initials);
            } else {
                dom::set_html_el(
                    &icon,
                    &format!("<img src=\"{}\" alt=\"\">", app.icon_data),
                );
            }
        }
        if let Some(chip) = dom::qs("[data-app-cat-chip]") {
            dom::set_text_el(&chip, &app.cat);
        }

        dom::set_input_value("#resSlider", &app.res.to_string());
        dom::set_input_value("#fpsSlider", &app.fps.to_string());
        dom::set_text("#resValue", &format!("{}%", app.res));
        dom::set_text("#fpsValue", &format!("{} fps", app.fps));
        let help = self.res_help(app.res);
        dom::set_text("#resHelp", &help);
        dom::paint_range_sel("#resSlider");
        dom::paint_range_sel("#fpsSlider");

        if let Some(graphics) = dom::qs("[data-setting='graphics']") {
            dom::set_text_el(&graphics, &app.graphics);
        }
        if let Some(texture) = dom::qs("[data-setting='texture']") {
            dom::set_text_el(&texture, &app.texture);
        }
        dom::set_text("#uninstallLabel", &format!("Remove {} profile", app.name));
        self.render_service();
        self.render_parity_summaries();
    }

    pub fn render_tweaks(&self) {
        let tweaks = &self.tweaks;
        for key in ["cpu", "gpu", "io", "thermal"] {
            let value = match key {
                "cpu" => &tweaks.cpu,
                "gpu" => &tweaks.gpu,
                "io" => &tweaks.io,
                _ => &tweaks.thermal,
            };
            let (label, sub) = data::tweak_display(key, value);
            if let Some(el) = dom::qs(&format!("[data-tweak-value='{key}']")) {
                dom::set_text_el(&el, &label);
            }
            if let Some(el) = dom::qs(&format!("[data-tweak-sub='{key}']")) {
                dom::set_text_el(&el, &sub);
            }
        }
        let refresh = if tweaks.refresh.is_empty() || tweaks.refresh == "—" {
            "—".to_string()
        } else {
            format!("{} Hz", tweaks.refresh)
        };
        dom::set_text("#tweakRefreshValue", &refresh);
        dom::set_text("#preloadBudgetValue", &self.parity.preload_budget);
        dom::set_text(
            "#homeProfileValue",
            if self.host.connected {
                match self.host.profile {
                    1 => "Performance",
                    3 => "Eco",
                    _ => "Balanced",
                }
            } else {
                match tweaks.thermal.as_str() {
                    "performance" => "Performance",
                    "battery" => "Eco",
                    _ => "Balanced",
                }
            },
        );
        let active_cpu = if self.host.connected {
            let slot = match self.host.profile {
                1 => "cpuPerformance",
                3 => "cpuPowersave",
                _ => "cpuDefault",
            };
            self.parity.governor.get(slot).unwrap_or(&tweaks.cpu)
        } else {
            &tweaks.cpu
        };
        dom::set_text("#homeProfileSub", &data::tweak_display("cpu", active_cpu).0);
        let auto_profile = self.auto_mode();
        dom::set_text(
            "#homeProfileCard span",
            if auto_profile { "Auto mode" } else { "Change profile" },
        );
        if let Some(card) = dom::by_id("homeProfileCard") {
            dom::toggle_class(&card, "is-auto", auto_profile);
            dom::set_attr_el(
                &card,
                "aria-disabled",
                if auto_profile { "true" } else { "false" },
            );
        }
        dom::set_text(
            "#homeProfileKicker",
            if self.host_cached {
                "Last known profile"
            } else if auto_profile {
                "Auto profile"
            } else {
                "Current profile"
            },
        );
        let (swap_value, swap_sub) = if !self.host.connected {
            ("—".to_string(), "Needs live host".to_string())
        } else if self.host.swap_total_kb == 0 {
            ("—".to_string(), "No active swap reported by the kernel".to_string())
        } else {
            let total = self.host.swap_total_kb as f64 / 1048576.0;
            let used = self.host.swap_total_kb.saturating_sub(self.host.swap_free_kb) as f64 / 1048576.0;
            let pct = if self.host.swap_total_kb > 0 {
                self.host.swap_total_kb.saturating_sub(self.host.swap_free_kb) * 100 / self.host.swap_total_kb
            } else { 0 };
            let mut sub = format!("{}% used", pct);
            if self.host.zram_disksize_bytes > 0 {
                sub.push_str(&format!(" · {} GB ZRAM", self.host.zram_disksize_bytes as f64 / 1073741824.0));
            }
            (format!("{:.2} / {:.2} GB", used, total), sub)
        };
        dom::set_text("#zramMonitorValue", &swap_value);
        dom::set_text("#zramMonitorSub", &swap_sub);
        if let Some(row) = dom::qs("#screen-tweaks [data-nav='fpsgo']") {
            let hidden = crate::prefs::host_is_live(self)
                && self.host.features.get("fpsgo").copied() == Some(false);
            dom::set_hidden_el(&row, hidden);
        }
        self.sync_switches();
    }

    pub fn render_advanced(&self) {
        if let Some(el) = dom::qs("[data-advanced-value='gpuDriver']") {
            dom::set_text_el(
                &el,
                if self.advanced.gpu_driver.is_empty() {
                    "Detecting…"
                } else {
                    &self.advanced.gpu_driver
                },
            );
        }
        self.sync_switches();
    }

    pub fn render_more(&self) {
        dom::set_text("#moreNameValue", &self.more.display_name);
        dom::set_text("#cacheValue", &self.cache);
        self.render_session_history();
    }

    pub fn render_governor(&self) {
        for (key, value) in &self.parity.governor {
            if let Some(el) = dom::qs(&format!("[data-governor-value='{key}']")) {
                dom::set_text_el(&el, value);
            }
        }
        let offset = self
            .parity
            .governor
            .get("offset")
            .cloned()
            .unwrap_or_else(|| "100".into());
        let offset_value = ((offset.parse::<f64>().unwrap_or(100.0) / 10.0).round() * 10.0)
            .clamp(10.0, 100.0);
        let offset = format!("{offset_value:.0}");
        dom::set_input_value("#govOffset", &offset);
        dom::set_text("#govOffsetValue", &format!("{offset}%"));
        dom::set_text(
            "#govOffsetHelp",
            if offset == "100" {
                "Use the full frequency table. Applies in Balanced and Eco."
            } else {
                "Cap each policy at a share of its maximum frequency. Applies in Balanced and Eco; Performance keeps its own clock locks."
            },
        );
        dom::paint_range_sel("#govOffset");
    }

    pub fn render_bypass(&self) {
        let threshold = self.parity.bypass.threshold;
        let cutoff = self.parity.bypass.cutoff;
        dom::set_input_value("#bypassThreshold", &threshold.to_string());
        dom::set_input_value("#cutOffLevel", &cutoff.to_string());
        dom::set_text("#bypassThresholdValue", &format!("{threshold}%"));
        dom::set_text("#cutOffLevelValue", &format!("{cutoff}%"));
        dom::set_text("#bypassHeroValue", &format!("{threshold}%"));
        dom::set_text("#bypassCutOffHero", &format!("{cutoff}%"));
        dom::set_text("#bypassSummary", &format!("{threshold}% / {cutoff}%"));
        dom::set_style_sel("#bypassFill", "width", &format!("{threshold}%"));
        dom::paint_range_sel("#bypassThreshold");
        dom::paint_range_sel("#cutOffLevel");
        let node = self.parity.bypass_node.trim();
        dom::set_text(
            "#bypassNodeValue",
            if node.is_empty() {
                "Not configured"
            } else {
                node
            },
        );
        dom::set_text(
            "#bypassCheckState",
            if self.parity.bypass_running {
                "Scanning charge nodes…"
            } else if !self.parity.bypass_message.is_empty() {
                self.parity.bypass_message.as_str()
            } else if node.is_empty() {
                "Run a scan or pick a detected node."
            } else {
                "Charge node saved to the daemon config."
            },
        );
        dom::set_text(
            "#bypassCheckChip",
            if self.parity.bypass_running {
                "Running"
            } else if !node.is_empty() {
                "Ready"
            } else {
                "Scan"
            },
        );
    }

    pub fn render_bypass_nodes(&self) {
        if self.parity.bypass_nodes.is_empty() {
            let label = if self.parity.bypass_nodes_scanned {
                "No charge node detected"
            } else {
                "Run a node scan to list charge nodes."
            };
            dom::set_html(
                "#bypassNodeList",
                &format!(
                    r##"<div class="node-empty"><svg class="i"><use href="#i-database"></use></svg><span>{label}</span></div>"##
                ),
            );
            dom::set_text(
                "#bypassNodeCount",
                if self.parity.bypass_nodes_scanned {
                    "No compatible nodes"
                } else {
                    "No scan yet"
                },
            );
            return;
        }
        let selected = if !self.parity.bypass_selected.is_empty()
            && self
                .parity
                .bypass_nodes
                .iter()
                .any(|(name, _)| name == &self.parity.bypass_selected)
        {
            self.parity.bypass_selected.clone()
        } else if self
            .parity
            .bypass_nodes
            .iter()
            .any(|(name, _)| name == &self.parity.bypass_node)
        {
            self.parity.bypass_node.clone()
        } else {
            self.parity
                .bypass_nodes
                .first()
                .map(|(name, _)| name.clone())
                .unwrap_or_default()
        };
        let options: String = self
            .parity
            .bypass_nodes
            .iter()
            .map(|(name, path)| {
                let is_selected = name == &selected;
                let path_html = if path.is_empty() {
                    String::new()
                } else {
                    format!(
                        r#"<span class="node-option-path">{}</span>"#,
                        dom::html_escape(path)
                    )
                };
                format!(
                    r##"<button class="node-option{}" type="button" role="option" aria-selected="{}" data-bypass-node="{}">
  <span class="node-option-icon"><svg class="i"><use href="#i-database"></use></svg></span>
  <span class="node-option-copy">
    <span class="node-option-name">{}</span>
    {}
  </span>
  <span class="node-option-check"><svg class="i"><use href="#i-check"></use></svg></span>
</button>"##,
                    if is_selected { " is-selected" } else { "" },
                    if is_selected { "true" } else { "false" },
                    dom::html_escape(name),
                    dom::html_escape(name),
                    path_html
                )
            })
            .collect();
        dom::set_html("#bypassNodeList", &options);
        let count = self.parity.bypass_nodes.len();
        dom::set_text(
            "#bypassNodeCount",
            &format!("{count} candidate{}", if count == 1 { "" } else { "s" }),
        );
    }

    pub fn render_color(&self) {
        let color = &self.parity.color;
        let pairs = [
            ("colorR", "R", color.red),
            ("colorG", "G", color.green),
            ("colorB", "B", color.blue),
            ("colorSat", "Sat", color.saturation),
        ];
        for (id, suffix, value) in pairs {
            dom::set_input_value(&format!("#{id}"), &value.to_string());
            dom::set_text(&format!("#color{suffix}Value"), &value.to_string());
            dom::paint_range_sel(&format!("#{id}"));
        }
        dom::set_text("#colorPresetLabel", &color.preset);
        dom::set_text("#colorSchemeValue", &color.preset);
        dom::set_text("#displayColorValue", data::display_color_label(&color.preset));
        if let Some(fan) = dom::by_id("colorFan") {
            dom::set_style(&fan, "--r", &format!("{}", color.red / 1000.0));
            dom::set_style(&fan, "--g", &format!("{}", color.green / 1000.0));
            dom::set_style(&fan, "--b", &format!("{}", color.blue / 1000.0));
            dom::set_style(&fan, "--sat", &format!("{}", color.saturation / 1000.0));
        }
        for button in dom::qsa("[data-color-preset]") {
            let active = dom::get_attr_el(&button, "data-color-preset").as_deref()
                == Some(color.preset.as_str());
            dom::toggle_class(&button, "is-active", active);
            dom::set_attr_el(&button, "aria-pressed", if active { "true" } else { "false" });
        }
    }

    pub fn render_parity_summaries(&self) {
        let fpsgo_on = self
            .parity
            .toggles
            .get("fpsgoEnabled")
            .copied()
            .unwrap_or(false);
        dom::set_text(
            "#fpsgoSummary",
            if !self.host.connected {
                "Unknown"
            } else if fpsgo_on {
                "Enabled"
            } else {
                "Off"
            },
        );
        let ged_on = self
            .parity
            .toggles
            .get("fpsgoGed")
            .copied()
            .unwrap_or(false);
        let fpsgo_node = self.host.fpsgo_node;
        if let Some(chip) = dom::by_id("fpsgoStateChip") {
            dom::remove_class(&chip, "chip-green");
            dom::remove_class(&chip, "chip-outline");
            dom::remove_class(&chip, "chip-dim");
            let (label, class) = if !self.host.connected {
                ("Unknown", "chip-dim")
            } else if fpsgo_node > 0 {
                ("Active", "chip-green")
            } else if fpsgo_node == 0 {
                ("Off", "chip-dim")
            } else {
                // No readable force_onoff node; do not claim a state.
                ("Unavailable", "chip-dim")
            };
            dom::add_class(&chip, class);
            dom::set_text_el(&chip, label);
        }
        dom::set_text(
            "#fpsgoGedState",
            if !self.host.connected {
                "—"
            } else if ged_on {
                "On"
            } else {
                "Off"
            },
        );
        dom::set_text(
            "#fpsgoProfileState",
            if !self.host.connected {
                "—"
            } else {
                match self.host.profile {
                    1 => "Performance",
                    3 => "Eco",
                    _ => "Balanced",
                }
            },
        );
        dom::set_text(
            "#tweakRendererValue",
            if self.parity.render_engine == "Default" {
                "System default"
            } else {
                &self.parity.render_engine
            },
        );
        dom::set_text(
            "#bypassSummary",
            &format!(
                "{}% / {}%",
                self.parity.bypass.threshold, self.parity.bypass.cutoff
            ),
        );
        dom::set_text("#colorSchemeValue", &self.parity.color.preset);
        for target in dom::qsa("[data-override-value]") {
            let key = dom::get_attr_el(&target, "data-override-value").unwrap_or_default();
            dom::set_text_el(&target, &self.app_override_label(&key));
        }
        self.render_override_state();
        self.sync_app_boost_lock();
    }

    pub fn render_game_space(&self) {
        let mut games: Vec<&AppProfile> = self.apps.iter().filter(|app| app.service).collect();
        games.sort_by(|a, b| {
            self.last_used
                .get(&b.id)
                .copied()
                .unwrap_or(0)
                .cmp(&self.last_used.get(&a.id).copied().unwrap_or(0))
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });

        let profile = match self.host.profile {
            1 => "Performance",
            3 => "Eco",
            _ => "Balanced",
        };
        dom::set_text("#gsProfileCardValue", &format!("{profile} mode"));
        dom::set_text("#gsSetProfile", profile);

        let mut rail = String::from(
            r##"<button class="gs-rail-item" data-action="gs-view-games" aria-label="Game Space home">
  <span class="gs-home-tile"><svg class="i"><use href="#i-home"/></svg></span>
  <span class="gs-tile-label">Home</span>
</button>"##,
        );
        for (index, app) in games.iter().take(6).enumerate() {
            let tone = index % 6 + 1;
            let art = if app.icon_data.is_empty() {
                format!(
                    r#"<span class="gs-game-art">{}</span>"#,
                    dom::html_escape(&app.initials)
                )
            } else {
                format!(r#"<img src="{}" alt="">"#, app.icon_data)
            };
            rail.push_str(&format!(
                r##"<button class="gs-rail-item" data-gs-launch="{}" aria-label="Launch {}">
  <span class="gs-game-tile gs-tone-{}{}">{}</span>
  <span class="gs-tile-label">{}</span>
</button>"##,
                dom::html_escape(&app.pkg),
                dom::html_escape(&app.name),
                tone,
                if app.icon_data.is_empty() { "" } else { " has-img" },
                art,
                dom::html_escape(&app.name),
            ));
        }
        rail.push_str(&format!(
            r##"<button class="gs-rail-item" data-action="gs-open-apps" aria-label="Open game library">
  <span class="gs-library-tile"><svg class="i"><use href="#i-apps"/></svg><span class="gs-lib-badge">{}</span></span>
  <span class="gs-tile-label">Library</span>
</button>"##,
            games.len()
        ));
        dom::set_html("#gsRail", &rail);

        let mut recent = String::new();
        for (index, app) in games.iter().take(4).enumerate() {
            let tone = index % 6 + 1;
            let mut chips = String::new();
            if app.fps > 0.0 {
                chips.push_str(&format!(
                    r##"<span class="gs-mini-chip"><svg class="i xs"><use href="#i-gauge"/></svg><b>{:.0} fps</b></span>"##,
                    app.fps
                ));
            }
            let tuned = app.override_count();
            chips.push_str(&format!(
                r##"<span class="gs-mini-chip"><svg class="i xs"><use href="#i-sliders"/></svg><b>{}</b></span>"##,
                if tuned == 0 {
                    "Default profile".to_string()
                } else {
                    format!("{tuned} override{}", if tuned == 1 { "" } else { "s" })
                }
            ));
            if !app.graphics.is_empty() {
                chips.push_str(&format!(
                    r##"<span class="gs-mini-chip"><svg class="i xs"><use href="#i-cpu"/></svg><b>{}</b></span>"##,
                    dom::html_escape(&app.graphics)
                ));
            }
            let mut category = app.category.clone();
            if let Some(first) = category.get_mut(0..1) {
                first.make_ascii_uppercase();
            }
            let recent_icon = if app.icon_data.is_empty() {
                format!(
                    r#"<span class="gs-recent-icon gs-tone-{}">{}</span>"#,
                    tone,
                    dom::html_escape(&app.initials)
                )
            } else {
                format!(
                    r#"<span class="gs-recent-icon gs-tone-{} has-img"><img src="{}" alt=""></span>"#,
                    tone, app.icon_data
                )
            };
            recent.push_str(&format!(
                r##"<button class="gs-recent-card" data-gs-launch="{}" aria-label="Launch {}">
  {}
  <span class="gs-recent-main">
    <strong>{}</strong>
    <small>{}</small>
    <span class="gs-recent-chips">{}</span>
  </span>
  <span class="gs-recent-play"><svg class="i"><use href="#i-play"/></svg></span>
</button>"##,
                dom::html_escape(&app.pkg),
                dom::html_escape(&app.name),
                recent_icon,
                dom::html_escape(&app.name),
                dom::html_escape(&category),
                chips,
            ));
        }
        let recent_html = if games.is_empty() {
            format!(
                r##"<div class="gs-recent-empty">
  {}
  <strong>No game profiles yet</strong>
  <span>Game profiles from Apps appear here — recent games are ranked by when you last opened their profile, not by launch history.</span>
</div>"##,
                dom::mascot_svg("sleepy", "empty-mascot")
            )
        } else {
            recent
        };
        dom::set_html("#gsRecent", &recent_html);

        dom::set_text("#gsLibraryGames", &games.len().to_string());
        dom::set_text("#gsLibraryApps", &self.apps.len().to_string());

        let model = if self.host.model.is_empty() {
            "Stellarium device".to_string()
        } else {
            self.host.model.clone()
        };
        let soc = if self.host.soc.is_empty() {
            "SoC unavailable".to_string()
        } else {
            self.host.soc.clone()
        };
        let android = if self.host.android.is_empty() {
            "Android".to_string()
        } else {
            self.host.android.clone()
        };
        dom::set_text("#gsDeviceName", &model);
        dom::set_text("#gsDeviceSoc", &android);
        dom::set_text("#gsDeviceModel", &model);
        dom::set_text("#gsDeviceSocLine", &format!("{soc} · {android}"));
        dom::set_text(
            "#gsDeviceHz",
            &if self.host.refresh > 0 {
                format!("{} Hz", self.host.refresh)
            } else {
                "— Hz".to_string()
            },
        );
        dom::set_text("#gsDeviceAndroid", &android);
        dom::set_text(
            "#gsDeviceCores",
            &if self.host.cores > 0 {
                format!("{} cores", self.host.cores)
            } else {
                "— cores".to_string()
            },
        );
        dom::set_text(
            "#gsDeviceRoot",
            if !self.host.connected {
                "Root —"
            } else if self.host.root {
                "Rooted"
            } else {
                "No root"
            },
        );

        let (module, module_sub) = if !self.host.connected {
            ("Preview", "Web preview")
        } else if self.host.service {
            ("Active", "Daemon running")
        } else {
            ("Stopped", "Service offline")
        };
        dom::set_text("#gsModuleValue", module);
        dom::set_text("#gsModuleSub", module_sub);
        dom::set_text("#gsSetModule", module);
        if let Some(card) = dom::by_id("gsModuleCard") {
            dom::toggle_class(&card, "is-live", self.host.service);
        }
        dom::set_text(
            "#gsPid",
            &if self.host.pid.is_empty() {
                "PID: —".to_string()
            } else {
                format!("PID: {}", self.host.pid)
            },
        );

        dom::set_text(
            "#gsRootValue",
            if self.host.root { "Granted" } else { "Not granted" },
        );
        dom::set_text(
            "#gsRootSub",
            if self.host.root {
                if self.host.root_manager.is_empty() {
                    "Root manager"
                } else {
                    self.host.root_manager.as_str()
                }
            } else if self.host.connected {
                "Root unavailable"
            } else {
                "Open the Android app"
            },
        );
        dom::set_text("#gsSetRoot", if self.host.root { "Granted" } else { "Not granted" });
        let version = if self.host.app_version.is_empty() {
            "Stellarium".to_string()
        } else {
            format!("Stellarium {}", self.host.app_version)
        };
        dom::set_text("#gsSetVersion", &version);
        dom::set_text(
            "#gsSetVersionValue",
            if self.host.app_version.is_empty() {
                "—"
            } else {
                self.host.app_version.as_str()
            },
        );
        let auto_profile = !self
            .parity
            .toggles
            .get("disableAutoMode")
            .copied()
            .unwrap_or(false);
        dom::set_text(
            "#gsProfileMode",
            if !self.host.connected {
                "Preview"
            } else if auto_profile {
                "Auto mode"
            } else {
                "Manual mode"
            },
        );

        let refresh = if self.host.refresh > 0 {
            format!("{} Hz", self.host.refresh)
        } else if self.tweaks.refresh.is_empty() || self.tweaks.refresh == "—" {
            "—".to_string()
        } else {
            format!("{} Hz", self.tweaks.refresh)
        };
        dom::set_text("#gsSetRefresh", &refresh);

        dom::set_text(
            "#gsSetWallpaper",
            if self.appearance.banner_photo.trim().is_empty() {
                "MoonShot"
            } else {
                "Custom photo"
            },
        );
        dom::set_text("#gsSetPalette", &self.active_palette().name);

        if let Some(wall) = dom::by_id("gsWallpaper") {
            if self.appearance.banner_photo.trim().is_empty() {
                dom::add_class(&wall, "is-default");
                dom::set_style(&wall, "background-image", "");
            } else {
                dom::remove_class(&wall, "is-default");
                dom::set_style(
                    &wall,
                    "background-image",
                    &format!(
                        "url(\"{}\")",
                        self.appearance.banner_photo.replace('"', "%22")
                    ),
                );
            }
        }

        self.render_gs_view();
        self.sync_switches();
    }

    pub fn render_gs_view(&self) {
        let settings = self.gs_view == "settings";
        for tab in dom::qsa(".gs-tab") {
            let action = dom::get_attr_el(&tab, "data-action").unwrap_or_default();
            let active = if settings {
                action == "gs-view-settings"
            } else {
                action == "gs-view-games"
            };
            dom::toggle_class(&tab, "is-active", active);
            dom::set_attr_el(&tab, "aria-selected", if active { "true" } else { "false" });
        }
        if let Some(main) = dom::by_id("gsGamesView") {
            dom::toggle_class(&main, "is-hidden", settings);
        }
        if let Some(root) = dom::qs(".gs-root") {
            dom::toggle_class(&root, "is-settings", settings);
        }
        if let Some(view) = dom::by_id("gsSettingsView") {
            dom::toggle_class(&view, "is-active", settings);
        }
        let section = if self.gs_settings_section.is_empty() {
            "general"
        } else {
            self.gs_settings_section.as_str()
        };
        for pane in dom::qsa("[data-gs-pane]") {
            let key = dom::get_attr_el(&pane, "data-gs-pane").unwrap_or_default();
            dom::toggle_class(&pane, "is-active", key == section);
        }
        for tab in dom::qsa(".gs-set-tab") {
            let action = dom::get_attr_el(&tab, "data-action").unwrap_or_default();
            dom::toggle_class(&tab, "is-active", action == format!("gs-settings-{section}"));
        }
    }

    pub fn render_guard_controls(&self) {
        let guard_locked = !self
            .parity
            .toggles
            .get("thermalGuard")
            .copied()
            .unwrap_or(false);
        let boost_locked = !self
            .parity
            .toggles
            .get("gameLaunchBoost")
            .copied()
            .unwrap_or(false);
        let rows = [
            (
                "guardTemp",
                "guardTempVal",
                format!("{}°C", self.parity.guard_temp),
                self.parity.guard_temp,
                guard_locked,
            ),
            (
                "guardBattery",
                "guardBatteryVal",
                format!("{}%", self.parity.guard_battery),
                self.parity.guard_battery,
                guard_locked,
            ),
            (
                "boostDuration",
                "boostDurationVal",
                format!("{}s", self.parity.boost_duration),
                self.parity.boost_duration,
                boost_locked,
            ),
        ];
        for (id, label_id, label, value, locked) in rows {
            dom::set_text(&format!("#{label_id}"), &label);
            if let Some(input_el) = dom::by_id(id) {
                if let Some(input) = input_el.dyn_ref::<HtmlInputElement>() {
                    if dom::document().active_element().as_ref() != Some(&input_el) {
                        input.set_value(&value.to_string());
                    }
                    input.set_disabled(locked);
                    dom::paint_range(input);
                }
                if let Some(card) = dom::closest(&input_el, ".slider-card") {
                    dom::toggle_class(&card, "is-locked", locked);
                }
            }
        }
        dom::set_text("#gpuPowerCapValue", &self.parity.gpu_power_cap);
        self.render_guard_live_context();
    }

    pub fn read_toggle(&self, key: &str) -> bool {
        match key {
            "appService" => self.current_app().map(|app| app.service).unwrap_or(false),
            "appBypass" => self.current_app().map(|app| app.bypass).unwrap_or(false),
            "appBoot" => self.current_app().map(|app| app.boot).unwrap_or(false),
            "zram" => self.tweaks.zram,
            "zramWriteback" => self.tweaks.zram_writeback,
            "batterySaver" => self.tweaks.battery_saver,
            "boost" => self.advanced.boost,
            "coreIsolation" => self.advanced.core_isolation,
            "adb" => self.advanced.adb,
            "forceGpu" => self.advanced.force_gpu,
            "blurEffects" => self.appearance.blur,
            "motion" => self.appearance.reduce_motion,
            "navVibrant" => self.appearance.nav_vibrant,
            "bannerImage" => self.appearance.banner,
            "scrollAnimation" => !self.appearance.reduce_motion,
            _ => self.parity.toggles.get(key).copied().unwrap_or(false),
        }
    }

    pub fn sync_switches(&self) {
        for button in dom::qsa("[data-toggle]") {
            let key = dom::get_attr_el(&button, "data-toggle").unwrap_or_default();
            let on = self.read_toggle(&key);
            dom::toggle_class(&button, "is-on", on);
            dom::set_attr_el(&button, "aria-checked", if on { "true" } else { "false" });
        }

        let fpsgo_locked = !self
            .parity
            .toggles
            .get("fpsgoEnabled")
            .copied()
            .unwrap_or(false);
        for id in ["fpsgoGedRow"] {
            if let Some(row) = dom::by_id(id) {
                dom::toggle_class(&row, "is-locked", fpsgo_locked);
                if let Some(control) = dom::qs_within(&row, ".switch") {
                    if let Some(input) = control.dyn_ref::<HtmlInputElement>() {
                        input.set_disabled(fpsgo_locked);
                    }
                }
            }
        }

        if let Some(shortcut) = dom::by_id("gameSpaceShortcut") {
            dom::set_hidden_el(
                &shortcut,
                !self
                    .parity
                    .toggles
                    .get("gameSpaceShortcut")
                    .copied()
                    .unwrap_or(false),
            );
        }

        let chips = [
            (
                "shortcutStateChip",
                self.parity
                    .toggles
                    .get("gameSpaceShortcut")
                    .copied()
                    .unwrap_or(false),
            ),
            (
                "sidePanelStateChip",
                self.parity
                    .toggles
                    .get("sidePanel")
                    .copied()
                    .unwrap_or(false),
            ),
        ];
        for (id, on) in chips {
            if let Some(chip) = dom::by_id(id) {
                let _ = chip.set_attribute(
                    "class",
                    &format!("chip {}", if on { "chip-green" } else { "chip-dim" }),
                );
                dom::set_text_el(&chip, if on { "On" } else { "Off" });
            }
        }

        if let Some(app) = self.current_app() {
            if let Some(body) = dom::by_id("appSettingsBody") {
                dom::toggle_class(&body, "is-locked", !app.service);
                if !app.service {
                    let _ = body.set_attribute("inert", "");
                } else {
                    let _ = body.remove_attribute("inert");
                }
            }
            dom::set_hidden("#serviceNote", app.service);
            dom::set_html(
                "#serviceMeta",
                if app.service {
                    "<span class=\"dot green\"></span> Active · foreground service"
                } else {
                    "<span class=\"dot\" style=\"background:var(--red)\"></span> Paused · profile saved"
                },
            );
        }
        self.sync_app_boost_lock();
    }

    /// Boost Duration is meaningless while Launch Boost is off for this game.
    /// A per-app On/Off override wins over the global Launch Boost switch.
    pub fn sync_app_boost_lock(&self) {
        let override_value = self
            .current_app()
            .and_then(|app| app.overrides.get("launchBoost"))
            .map(String::as_str);
        let enabled = match override_value {
            Some("On") => true,
            Some("Off") => false,
            _ => self.read_toggle("gameLaunchBoost"),
        };
        let locked = !enabled;
        for row in dom::qsa("[data-choice='app_boostDuration']") {
            dom::toggle_class(&row, "is-locked", locked);
            dom::set_attr_el(
                &row,
                "aria-disabled",
                if locked { "true" } else { "false" },
            );
            if let Some(sub) = dom::qs_within(&row, ".row-sub") {
                dom::set_text_el(
                    &sub,
                    if locked {
                        "Turn Launch Boost on to choose a duration"
                    } else {
                        "How long the launch boost stays active"
                    },
                );
            }
        }
    }

    pub fn apply_appearance(&self) {
        let look = &self.appearance;
        let palette = self.active_palette();
        let system_prefers_dark = dom::window()
            .match_media("(prefers-color-scheme: dark)")
            .ok()
            .flatten()
            .map(|media| media.matches())
            .unwrap_or(true);
        let resolved_theme: &str = match look.theme.as_str() {
            "system" => {
                if system_prefers_dark {
                    "dark"
                } else {
                    "light"
                }
            }
            "auto" => data::auto_theme_for_hour(js_sys::Date::new_0().get_hours()),
            other => other,
        };
        let light = resolved_theme == "light";
        let Some(device) = dom::by_id("device") else {
            return;
        };
        let _ = device.set_attribute("data-theme", resolved_theme);
        let _ = device.set_attribute("data-tab-labels", &look.tab_labels);
        dom::toggle_class(&device, "docked-nav", look.nav_style == "docked");
        dom::toggle_class(&device, "no-blur", !look.blur);
        dom::toggle_class(&device, "no-motion", look.reduce_motion);
        dom::toggle_class(&device, "nav-vibrant", look.nav_vibrant);
        dom::toggle_class(&device, "no-banner", !look.banner);

        let intensity = look.accent_intensity / 100.0;
        let accent = theme::accent_hex(&palette.hex, intensity);
        let accent_2 = theme::accent_hex(&palette.hex2, intensity);
        let accent_text = if light {
            theme::accent_hex(&palette.light_text, intensity)
        } else {
            theme::accent_hex(&palette.dark_text, intensity)
        };
        let accent_rgb = theme::rgb_string(&accent);
        let material_you = self.parity.color_engine == "material-you";
        let _ = device.set_attribute("data-theme-engine", &self.parity.color_engine);

        if material_you {
            let roles = theme::noph_scheme(&accent, !light, intensity);
            for (name, value) in &roles {
                dom::set_style(&device, &format!("--np-color-{name}"), value);
            }
            let role = |name: &str| theme::role(&roles, name).to_string();
            let primary = role("primary");
            let primary_rgb = theme::rgb_string(&primary);
            let outline = theme::rgb_string(&role("outline-variant"));
            let outline_strong = theme::rgb_string(&role("outline"));
            dom::set_style(&device, "--accent", &primary);
            dom::set_style(&device, "--accent-2", &role("primary-fixed-dim"));
            dom::set_style(&device, "--accent-ink", &role("on-primary"));
            dom::set_style(&device, "--accent-text", &primary);
            dom::set_style(&device, "--accent-soft", &format!("rgba({primary_rgb}, .14)"));
            dom::set_style(&device, "--accent-line", &format!("rgba({primary_rgb}, .34)"));
            dom::set_style(&device, "--accent-wash", &format!("rgba({primary_rgb}, .20)"));
            dom::set_style(&device, "--bg", &role("surface-container-low"));
            dom::set_style(&device, "--bg-2", &role("surface-container-lowest"));
            dom::set_style(&device, "--surface", &role("surface-container"));
            dom::set_style(&device, "--surface-2", &role("surface-container-high"));
            dom::set_style(&device, "--surface-3", &role("surface-container-highest"));
            dom::set_style(&device, "--text", &role("on-surface"));
            dom::set_style(&device, "--text-2", &role("on-surface-variant"));
            dom::set_style(&device, "--text-3", &role("outline"));
            dom::set_style(&device, "--line", &format!("rgba({outline}, .42)"));
            dom::set_style(&device, "--line-strong", &format!("rgba({outline_strong}, .55)"));
            dom::set_style(
                &device,
                "--bar-bg",
                &format!(
                    "rgba({}, .84)",
                    theme::rgb_string(&role("surface-container"))
                ),
            );
            dom::set_style(
                &device,
                "--nav-bg",
                &format!(
                    "rgba({}, .92)",
                    theme::rgb_string(&role("surface-container-high"))
                ),
            );
        } else {
            for name in [
                "--bg",
                "--bg-2",
                "--surface",
                "--surface-2",
                "--surface-3",
                "--text",
                "--text-2",
                "--text-3",
                "--line",
                "--line-strong",
                "--bar-bg",
                "--nav-bg",
            ] {
                dom::remove_style(&device, name);
            }
            dom::set_style(&device, "--accent", &accent);
            dom::set_style(&device, "--accent-2", &accent_2);
            dom::set_style(&device, "--accent-ink", &palette.ink);
            dom::set_style(&device, "--accent-text", &accent_text);
            dom::set_style(&device, "--accent-soft", &format!("rgba({accent_rgb}, .12)"));
            dom::set_style(&device, "--accent-line", &format!("rgba({accent_rgb}, .30)"));
            dom::set_style(&device, "--accent-wash", &format!("rgba({accent_rgb}, .18)"));
        }
        dom::set_style(&device, "--accent-sat", &format!("{intensity:.2}"));
        dom::set_style(&device, "--text-scale", &format!("{:.2}", look.text_size / 100.0));
        dom::set_style(&device, "--nav-gap", &format!("{:.2}", look.nav_spacing / 100.0));
        dom::set_style(&device, "--nav-scale", &format!("{:.2}", look.nav_size / 100.0));
        dom::set_style(
            &device,
            "--banner-dim",
            &format!("{:.3}", look.gradient / 100.0 * 0.85),
        );

        let radii = match look.corners.as_str() {
            "smooth" => ["16px", "19px", "11px"],
            "soft" => ["11px", "13px", "8px"],
            _ => ["22px", "26px", "14px"],
        };
        dom::set_style(&device, "--radius-card", radii[0]);
        dom::set_style(&device, "--radius-lg", radii[1]);
        dom::set_style(&device, "--radius-sm", radii[2]);
        dom::set_style(&device, "--nav-radius", &format!("{}px", look.nav_radius));

        for button in dom::qsa("#themeSeg .seg-btn") {
            let active =
                dom::get_attr_el(&button, "data-theme-choice").as_deref() == Some(&look.theme);
            dom::toggle_class(&button, "is-active", active);
            dom::set_attr_el(&button, "aria-pressed", if active { "true" } else { "false" });
        }
        let follows_clock = look.theme == "auto";
        dom::set_hidden("#themeAutoNote", !follows_clock);
        if follows_clock {
            let note = format!(
                "Following local time · now {} · Light 06:00–18:00, Dark otherwise",
                data::theme_label(resolved_theme)
            );
            dom::set_text("#themeAutoNote", &note);
        }
        for button in dom::qsa("#paletteGrid .swatch") {
            let key = dom::get_attr_el(&button, "data-palette").unwrap_or_default();
            let active = key == look.palette && (key != "photo" || look.photo_palette.is_some());
            dom::toggle_class(&button, "is-active", active);
            dom::set_attr_el(&button, "aria-pressed", if active { "true" } else { "false" });
        }
        self.render_photo_palette_state();
        for button in dom::qsa("#cornerSeg .seg-btn") {
            let active =
                dom::get_attr_el(&button, "data-corner").as_deref() == Some(&look.corners);
            dom::toggle_class(&button, "is-active", active);
            dom::set_attr_el(&button, "aria-pressed", if active { "true" } else { "false" });
        }
        for button in dom::qsa("#navStyleSeg .seg-btn") {
            let active =
                dom::get_attr_el(&button, "data-nav-style").as_deref() == Some(&look.nav_style);
            dom::toggle_class(&button, "is-active", active);
            dom::set_attr_el(&button, "aria-pressed", if active { "true" } else { "false" });
        }
        for button in dom::qsa("#colorEngineSeg .seg-btn") {
            let active = dom::get_attr_el(&button, "data-color-engine").as_deref()
                == Some(self.parity.color_engine.as_str());
            dom::toggle_class(&button, "is-active", active);
            dom::set_attr_el(&button, "aria-pressed", if active { "true" } else { "false" });
        }
        for button in dom::qsa("#tabLabelsSeg .seg-btn") {
            let active = dom::get_attr_el(&button, "data-tab-labels-choice").as_deref()
                == Some(&look.tab_labels);
            dom::toggle_class(&button, "is-active", active);
            dom::set_attr_el(&button, "aria-pressed", if active { "true" } else { "false" });
        }

        dom::set_text("#paletteName", &palette.name);
        dom::set_text("#cornerName", data::corner_label(&look.corners));
        dom::set_text("#navCornerVal", &format!("{} px", look.nav_radius));
        dom::set_input_value_if_unfocused("#navCorner", &look.nav_radius.to_string());
        dom::paint_range_sel("#navCorner");

        let ranges = [
            ("navSpacing", "navSpacingVal", format!("{}%", look.nav_spacing), look.nav_spacing),
            ("navSize", "navSizeVal", format!("{}%", look.nav_size), look.nav_size),
            (
                "accentIntensity",
                "accentIntensityVal",
                format!("{}%", look.accent_intensity),
                look.accent_intensity,
            ),
            ("textSize", "textSizeVal", format!("{}%", look.text_size), look.text_size),
            (
                "bannerGradient",
                "bannerGradientVal",
                format!("{}%", look.gradient),
                look.gradient,
            ),
        ];
        for (id, label_id, text, value) in ranges {
            dom::set_text(&format!("#{label_id}"), &text);
            dom::set_input_value_if_unfocused(&format!("#{id}"), &value.to_string());
            dom::paint_range_sel(&format!("#{id}"));
        }

        dom::set_text(
            "#moreAppearanceValue",
            &format!("{} · {}", data::theme_label(&look.theme), palette.name),
        );
        self.apply_banner_look();
        self.render_theme_packs();
        self.sync_switches();
    }

    /// Keeps the photo-palette swatch, its sampling row and the banner studio
    /// shortcut in step with the current banner photo and saved palette.
    fn render_photo_palette_state(&self) {
        let look = &self.appearance;
        let has_photo = !look.banner_photo.trim().is_empty();
        let custom = look.photo_palette.as_ref();
        // A saved palette only counts as "matched" while the photo it was
        // sampled from is still the banner photo.
        let matched = custom.is_some()
            && has_photo
            && look.photo_palette_fp == Some(crate::photo::photo_fingerprint(&look.banner_photo));
        let stale = custom.is_some() && has_photo && !matched;
        let active = look.palette == "photo" && custom.is_some();

        if let Some(swatch) = dom::by_id("palettePhotoSwatch") {
            dom::toggle_class(&swatch, "is-empty", custom.is_none());
            dom::toggle_class(&swatch, "is-stale", stale);
            if let Some(palette) = custom {
                dom::set_style(&swatch, "--sw", &palette.hex);
                dom::set_style(&swatch, "--sw2", &palette.hex2);
            }
        }
        let photo_name = custom.map(|palette| palette.name.as_str()).unwrap_or("From photo");
        dom::set_text("#palettePhotoName", photo_name);
        dom::set_text(
            "#palettePhotoSwatchSub",
            match (custom, has_photo, matched) {
                (Some(_), _, true) => "Sampled from banner photo",
                (Some(_), true, false) => "Photo changed · tap to re-match",
                (Some(_), false, _) => "Saved palette · choose a photo",
                (None, true, _) => "Tap to sample banner photo",
                (None, false, _) => "Pick a banner photo to start",
            },
        );
        let card_sub = match (custom, has_photo, matched) {
            (Some(palette), true, true) => {
                if active {
                    format!("{} · matched to your banner photo.", palette.name)
                } else {
                    format!("{} · sampled from your banner photo.", palette.name)
                }
            }
            (Some(palette), true, false) => {
                format!("{} · photo changed. Match again to refresh.", palette.name)
            }
            (Some(palette), false, _) => {
                format!("{} · saved photo palette. Choose a photo to resample.", palette.name)
            }
            (None, true, _) => "Banner photo ready. Match it to sample its colors.".to_string(),
            (None, false, _) => "Choose a banner photo to sample its colors.".to_string(),
        };
        dom::set_text("#photoPaletteSub", &card_sub);
        let swatch_label = match (custom, has_photo, matched) {
            (Some(palette), _, true) => format!("{} photo palette", palette.name),
            (Some(palette), true, false) => {
                format!("{} photo palette, banner photo changed, tap to re-sample", palette.name)
            }
            (Some(palette), false, _) => format!("{} saved photo palette", palette.name),
            (None, true, _) => "Sample a palette from the banner photo".into(),
            (None, false, _) => "Choose a banner photo and sample its palette".into(),
        };
        dom::set_attr("#palettePhotoSwatch", "aria-label", &swatch_label);
        dom::set_hidden("#photoPaletteApply", !has_photo);
        if let Some(button) = dom::by_id("bannerPaletteMatch") {
            dom::toggle_class(&button, "is-ready", has_photo);
            dom::set_attr_el(
                &button,
                "aria-label",
                if has_photo {
                    "Match accent palette to the banner photo"
                } else {
                    "Choose a banner photo and match its colors"
                },
            );
        }
        let banner_sub = match (custom, has_photo, matched) {
            (Some(palette), true, true) => {
                if active {
                    format!("{} is matched to your banner photo.", palette.name)
                } else {
                    format!("{} ready · tap Match to apply.", palette.name)
                }
            }
            (Some(_), true, false) => "Banner photo changed · match to refresh.".to_string(),
            (Some(palette), false, _) => format!("Saved photo palette · {}", palette.name),
            (None, true, _) => "Sample colors from your banner photo.".to_string(),
            (None, false, _) => "Select a banner photo first.".to_string(),
        };
        dom::set_text("#bannerPaletteSub", &banner_sub);
    }

    pub fn apply_color_preset(&mut self, preset: &str) {
        self.parity.color.preset = preset.to_string();
        if let Some(values) = data::color_preset(preset) {
            self.parity.color.red = values[0];
            self.parity.color.green = values[1];
            self.parity.color.blue = values[2];
            self.parity.color.saturation = values[3];
        }
        self.render_color();
    }

    pub fn set_color_channel(&mut self, key: &str, value: f64) {
        match key {
            "red" => self.parity.color.red = value,
            "green" => self.parity.color.green = value,
            "blue" => self.parity.color.blue = value,
            "saturation" => self.parity.color.saturation = value,
            _ => {}
        }
        self.parity.color.preset = "Custom".into();
        self.render_color();
    }

    pub fn set_color_engine(&mut self, engine: &str) {
        self.parity.color_engine = engine.to_string();
        host::set_pref("ui.colorEngine", engine);
        self.apply_appearance();
        let label = dom::qs(&format!("#colorEngineSeg [data-color-engine='{engine}']"))
            .map(|el| el.text_content().unwrap_or_default())
            .unwrap_or_else(|| engine.to_string());
        self.toast(&format!("Color engine · {}", label.trim()), "palette");
    }

    pub fn apply_heavy_preset(&mut self) {
        let name = {
            let Some(app) = self.current_app_mut() else {
                return;
            };
            app.res = 85.0;
            app.fps = 60.0;
            app.graphics = "Performance".into();
            app.texture = "High".into();
            app.bypass = true;
            app.name.clone()
        };
        self.tweaks.gpu = "performance".into();
        self.tweaks.thermal = "balanced".into();
        self.populate_app();
        self.render_tweaks();
        self.render_apps();
        self.toast(&format!("Heavy UE4 preset applied to {name}"), "sparkles");
    }

    pub fn uninstall_current_app(&mut self) {
        let Some(app) = self.current_app().cloned() else {
            return;
        };
        // Drop the daemon-side profile as well, otherwise the next full
        // snapshot would put the app straight back into the list.
        if self.host.connected {
            host::set_app_enabled(&app.pkg, false);
        }
        let _ = host::set_pref(&format!("app.boot.{}", app.pkg), "false");
        self.apps.retain(|item| item.id != app.id);
        if self.current_app_id.as_deref() == Some(app.id.as_str()) {
            self.current_app_id = self.apps.first().map(|item| item.id.clone());
        }
        self.render_apps();
        if self.current_app_id.is_some() {
            self.populate_app();
        }
        self.go("apps");
        self.toast(&format!("{} profile removed", app.name), "trash");
    }
}

fn app_chips(app: &AppProfile) -> String {
    let mut chips = format!(
        r#"<span class="chip chip-dim">{}</span><span class="chip chip-accent">{}</span>"#,
        dom::html_escape(&app.cat),
        dom::html_escape(&app.graphics)
    );
    if !app.service {
        chips.push_str("<span class=\"chip chip-red\">Paused</span>");
    }
    chips
}

#[cfg(test)]
mod app_list_tests {
    use crate::state::App;

    #[test]
    fn startup_has_no_sample_apps_or_selection() {
        let app = App::new();
        assert!(app.apps.is_empty());
        assert!(!app.apps_loaded);
        assert!(app.last_used.is_empty());
        assert!(app.current_app_id.is_none());
        assert!(app.current_app().is_none());
    }

    #[test]
    fn app_list_notices_distinguish_source_states() {
        let mut app = App::new();
        assert_eq!(
            app.app_list_notice(false),
            Some("Device apps unavailable in the browser")
        );
        assert_eq!(app.app_list_notice(true), Some("Loading device apps…"));
        app.host_sync_started = true;
        app.host_poll_full_pending = true;
        assert_eq!(app.app_list_notice(true), Some("Loading device apps…"));
        app.host_poll_full_pending = false;
        assert_eq!(
            app.app_list_notice(true),
            Some("Device apps could not be loaded")
        );
        app.host_snapshot_stamp = 1.0;
        assert_eq!(
            app.app_list_notice(true),
            Some("Device app list unavailable")
        );
        app.apps_loaded = true;
        assert_eq!(app.app_list_notice(true), None);
    }
}
