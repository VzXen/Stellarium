use gloo_timers::callback::Timeout;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::JsCast;
use web_sys::{Element, File, FileReader, HtmlInputElement, KeyboardEvent, PointerEvent};

use crate::data;
use crate::dom;
use crate::state::{App, BannerConf, CustomText, TextStyle};
use crate::{with_app_mut};

const BANNER_LABEL_SLOTS: [(f64, f64); 7] = [
    (50.0, 45.0),
    (20.0, 40.0),
    (78.0, 42.0),
    (36.0, 14.0),
    (82.0, 74.0),
    (66.0, 86.0),
    (88.0, 58.0),
];

const BANNER_THEME_LABELS: [(&str, &str); 4] = [
    ("morning", "Morning"),
    ("afternoon", "Afternoon"),
    ("evening", "Evening"),
    ("night", "Night"),
];

impl App {
    pub fn init_banner_studio(&self) {
        if let Some(studio) = dom::by_id("bannerStudioPreview") {
            dom::on_element(&studio, "keydown", |event| {
                if let Some(keyboard) = event.dyn_ref::<KeyboardEvent>() {
                    with_app_mut(|app| app.nudge_banner_element(keyboard));
                }
            });
        }
        if let Some(input) = dom::by_id("bannerCustomInput") {
            dom::on_element(&input, "keydown", |event| {
                if let Some(keyboard) = event.dyn_ref::<KeyboardEvent>() {
                    if keyboard.key() == "Enter" {
                        keyboard.prevent_default();
                        with_app_mut(|app| app.add_banner_custom_text());
                    }
                }
            });
        }
        self.render_banner_custom_texts();
        self.render_banner_custom_list();
        self.render_banner_type_options(None);
        self.sync_banner_composer();
    }

    pub fn banner_follows_clock(&self) -> bool {
        self.appearance.banner_theme_mode != "fixed"
    }

    fn banner_theme_for_hour(hour: i32) -> &'static str {
        if (5..12).contains(&hour) {
            "morning"
        } else if (12..17).contains(&hour) {
            "afternoon"
        } else if (17..21).contains(&hour) {
            "evening"
        } else {
            "night"
        }
    }

    pub fn current_banner_theme(&self, hour: i32) -> String {
        if !self.banner_follows_clock()
            && BANNER_THEME_LABELS
                .iter()
                .any(|(key, _)| *key == self.appearance.banner_theme)
        {
            return self.appearance.banner_theme.clone();
        }
        Self::banner_theme_for_hour(hour).to_string()
    }

    pub fn apply_banner_theme(&self, hour: f64) -> String {
        let theme = self.current_banner_theme(hour as i32);
        if let Some(device) = dom::by_id("device") {
            let _ = device.set_attribute("data-banner-theme", &theme);
        }
        self.sync_banner_theme_controls(&theme);
        theme
    }

    fn sync_banner_theme_controls(&self, theme: &str) {
        let fixed = !self.banner_follows_clock();
        let label = BANNER_THEME_LABELS
            .iter()
            .find(|(key, _)| *key == theme)
            .map(|(_, label)| *label)
            .unwrap_or("Night");
        if let Some(value) = dom::by_id("bannerThemeValue") {
            dom::set_text_el(&value, label);
            dom::toggle_class(&value, "accent", fixed);
        }
        let theme_sub = if fixed {
            format!("Locked to {}. Ignores the clock.", label.to_lowercase())
        } else {
            "Following your local clock.".to_string()
        };
        dom::set_text("#bannerThemeSub", &theme_sub);
        if let Some(follow) = dom::qs("[data-banner-follow]") {
            dom::toggle_class(&follow, "is-on", !fixed);
            dom::set_attr_el(&follow, "aria-checked", if fixed { "false" } else { "true" });
        }
        dom::set_text(
            "#bannerFollowSub",
            if fixed {
                "Off. The selected banner stays all day."
            } else {
                "On. The banner follows morning, afternoon, evening, and night."
            },
        );
        for button in dom::qsa(".theme-choice") {
            let active =
                dom::get_attr_el(&button, "data-banner-theme-choice").as_deref() == Some(theme);
            dom::toggle_class(&button, "is-active", active);
            dom::set_attr_el(&button, "aria-pressed", if active { "true" } else { "false" });
        }
    }

    fn set_banner_theme_panel(&self, open: bool) {
        if let Some(panel) = dom::by_id("bannerThemeChoices") {
            dom::set_hidden_el(&panel, !open);
        }
        if let Some(trigger) = dom::qs("[data-action='banner-theme-picker']") {
            dom::set_attr_el(&trigger, "aria-expanded", if open { "true" } else { "false" });
        }
    }

    pub fn toggle_banner_theme_panel(&self) {
        if let Some(panel) = dom::by_id("bannerThemeChoices") {
            self.set_banner_theme_panel(panel.has_attribute("hidden"));
        }
    }

    pub fn choose_banner_theme(&mut self, theme: &str) {
        if !BANNER_THEME_LABELS.iter().any(|(key, _)| *key == theme) {
            return;
        }
        self.appearance.banner_theme = theme.to_string();
        self.appearance.banner_theme_mode = "fixed".into();
        self.apply_banner_theme(js_sys::Date::new_0().get_hours() as f64);
        self.set_banner_theme_panel(false);
        let label = BANNER_THEME_LABELS
            .iter()
            .find(|(key, _)| *key == theme)
            .map(|(_, label)| *label)
            .unwrap_or("Night");
        self.toast(&format!("Banner locked · {label}"), "lock");
    }

    pub fn set_banner_follow(&mut self, follow: bool) {
        if follow {
            self.appearance.banner_theme_mode = "auto".into();
            let theme = self.apply_banner_theme(js_sys::Date::new_0().get_hours() as f64);
            let label = BANNER_THEME_LABELS
                .iter()
                .find(|(key, _)| *key == theme)
                .map(|(_, label)| *label)
                .unwrap_or("Night");
            self.toast(&format!("Following time of day · {label}"), "clock");
            return;
        }
        self.appearance.banner_theme = self.current_banner_theme(js_sys::Date::new_0().get_hours() as i32);
        self.appearance.banner_theme_mode = "fixed".into();
        self.apply_banner_theme(js_sys::Date::new_0().get_hours() as f64);
        let label = BANNER_THEME_LABELS
            .iter()
            .find(|(key, _)| *key == self.appearance.banner_theme)
            .map(|(_, label)| *label)
            .unwrap_or("Night");
        self.toast(&format!("Banner locked · {label}"), "lock");
    }

    pub fn banner_text_style(&self, key: &str) -> TextStyle {
        let stored = self.appearance.banner_text_styles.get(key);
        let mut font = "default".to_string();
        let mut size = 100.0;
        if let Some(style) = stored {
            font = style.font.clone();
            if style.size.is_finite() {
                size = style.size.clamp(60.0, 180.0);
            }
        }
        TextStyle { font, size }
    }

    fn banner_font_family(&self, value: &str) -> Option<String> {
        if value.is_empty() || value == "default" {
            return None;
        }
        if let Some(stack) = data::banner_font_stack(value) {
            return Some(stack.to_string());
        }
        if let Some(id) = value.strip_prefix("font:") {
            if let Some(font) = self.appearance.banner_fonts.iter().find(|font| font.id == id) {
                return Some(format!("\"{}\", var(--sans)", font.family));
            }
        }
        None
    }

    pub fn apply_banner_text_styles(&self) {
        for el in dom::qsa("[data-banner-el], [data-banner-custom]") {
            let key = dom::get_attr_el(&el, "data-banner-el")
                .or_else(|| dom::get_attr_el(&el, "data-banner-custom"))
                .unwrap_or_default();
            if key.is_empty() {
                continue;
            }
            let style = self.banner_text_style(&key);
            dom::set_style(
                &el,
                "--banner-text-scale",
                &format!("{}", style.size / 100.0),
            );
            let Some(label) = el.first_element_child() else {
                continue;
            };
            if let Some(family) = self.banner_font_family(&style.font) {
                dom::set_style(&label, "font-family", &family);
            } else {
                dom::remove_style(&label, "font-family");
            }
        }
    }

    pub fn banner_text_keys(&self) -> Vec<String> {
        let mut keys = vec![
            "kernel".to_string(),
            "alive".to_string(),
            "word".to_string(),
            "beta".to_string(),
            "status".to_string(),
        ];
        keys.extend(self.appearance.banner_custom_texts.iter().map(|item| item.id.clone()));
        keys
    }

    pub fn banner_type_target(&self) -> String {
        if let Some(target) = dom::by_id("bannerTextTarget") {
            if let Some(input) = target.dyn_ref::<HtmlInputElement>() {
                let value = input.value();
                if self.banner_text_keys().contains(&value) {
                    return value;
                }
            }
        }
        "word".into()
    }

    pub fn render_banner_font_options(&self) {
        let Some(select) = dom::by_id("bannerFontSelect") else {
            return;
        };
        let mut html = String::from(
            r#"<option value="default">Default</option>
      <option value="sans">Google Sans</option>
      <option value="serif">Instrument Serif</option>
      <option value="mono">JetBrains Mono</option>"#,
        );
        for font in &self.appearance.banner_fonts {
            html.push_str(&format!(
                r#"<option value="font:{}">{}</option>"#,
                dom::html_escape(&font.id),
                dom::html_escape(&font.name)
            ));
        }
        select.set_inner_html(&html);
    }

    pub fn render_banner_type_options(&self, preferred: Option<&str>) {
        let Some(target) = dom::by_id("bannerTextTarget") else {
            return;
        };
        let current = preferred
            .map(|value| value.to_string())
            .unwrap_or_else(|| self.banner_type_target());
        let mut html = String::from(r#"<optgroup label="Built-in labels">"#);
        for key in ["kernel", "alive", "word", "beta", "status"] {
            html.push_str(&format!(
                r#"<option value="{key}">{}</option>"#,
                dom::html_escape(data::banner_label(key))
            ));
        }
        html.push_str("</optgroup>");
        if !self.appearance.banner_custom_texts.is_empty() {
            html.push_str(r#"<optgroup label="Custom labels">"#);
            for item in &self.appearance.banner_custom_texts {
                html.push_str(&format!(
                    r#"<option value="{}">{}</option>"#,
                    dom::html_escape(&item.id),
                    dom::html_escape(&item.text)
                ));
            }
            html.push_str("</optgroup>");
        }
        target.set_inner_html(&html);
        if let Some(select) = target.dyn_ref::<web_sys::HtmlSelectElement>() {
            let value = if self.banner_text_keys().contains(&current) {
                current
            } else {
                "word".into()
            };
            select.set_value(&value);
        }
        self.render_banner_font_options();
        self.sync_banner_type_controls();
    }

    pub fn sync_banner_type_controls(&self) {
        let key = self.banner_type_target();
        let style = self.banner_text_style(&key);
        if let Some(select) = dom::by_id("bannerFontSelect") {
            if let Some(select) = select.dyn_ref::<web_sys::HtmlSelectElement>() {
                select.set_value(&style.font);
                if select.value() != style.font {
                    select.set_value("default");
                }
            }
        }
        dom::set_input_value_if_unfocused("#bannerTextSize", &style.size.to_string());
        dom::set_text("#bannerTextSizeVal", &format!("{}%", style.size));
        dom::paint_range_sel("#bannerTextSize");
        let count = self.appearance.banner_fonts.len();
        let font_count = if count > 0 {
            format!("{count} custom")
        } else {
            "3 built-in".to_string()
        };
        dom::set_text("#bannerFontCount", &font_count);
        for el in dom::qsa(".studio-frame [data-banner-el], .studio-frame [data-banner-custom]") {
            let el_key = dom::get_attr_el(&el, "data-banner-el")
                .or_else(|| dom::get_attr_el(&el, "data-banner-custom"))
                .unwrap_or_default();
            dom::toggle_class(&el, "is-selected", el_key == key);
        }
    }

    pub fn set_banner_text_style(&mut self, key: &str, font: Option<String>, size: Option<f64>) {
        if key.is_empty() {
            return;
        }
        let mut style = self.banner_text_style(key);
        if let Some(font) = font {
            style.font = font;
        }
        if let Some(size) = size {
            style.size = size.clamp(60.0, 180.0);
        }
        self.appearance
            .banner_text_styles
            .insert(key.to_string(), style);
        self.apply_banner_text_styles();
        self.sync_banner_type_controls();
    }

    pub fn reset_banner_text_style(&mut self, key: &str) {
        if key.is_empty() {
            return;
        }
        self.appearance.banner_text_styles.remove(key);
        self.apply_banner_text_styles();
        self.sync_banner_type_controls();
        self.toast("Text style reset", "rotate");
    }

    pub fn select_banner_type_target(&mut self, key: &str) {
        if !self.banner_text_keys().iter().any(|item| item == key) {
            return;
        }
        if let Some(target) = dom::by_id("bannerTextTarget") {
            if let Some(select) = target.dyn_ref::<web_sys::HtmlSelectElement>() {
                select.set_value(key);
            }
        }
        self.sync_banner_type_controls();
    }

    pub fn render_banner_custom_texts(&self) {
        for layer in dom::qsa("[data-banner-custom-layer]") {
            layer.set_text_content(Some(""));
            let studio = dom::closest(&layer, ".studio-frame").is_some();
            for item in &self.appearance.banner_custom_texts {
                let Ok(el) = dom::document().create_element("div") else {
                    continue;
                };
                let _ = el.set_attribute("class", "banner-el");
                let _ = el.set_attribute("data-banner-custom", &item.id);
                dom::set_style(&el, "--bx", &item.x.to_string());
                dom::set_style(&el, "--by", &item.y.to_string());
                if studio {
                    let _ = el.set_attribute("tabindex", "0");
                    let _ = el.set_attribute("role", "button");
                    let _ = el.set_attribute("aria-describedby", "bannerStudioHint");
                    let _ = el.set_attribute(
                        "aria-label",
                        &format!("Move custom text {}", item.text),
                    );
                }
                let Ok(label) = dom::document().create_element("span") else {
                    continue;
                };
                let _ = label.set_attribute("class", "banner-custom-label");
                label.set_text_content(Some(&item.text));
                let _ = el.append_child(&label);
                let _ = layer.append_child(&el);
            }
        }
        self.apply_banner_text_styles();
    }

    pub fn render_banner_custom_list(&self) {
        let Some(list) = dom::by_id("bannerCustomList") else {
            return;
        };
        if self.appearance.banner_custom_texts.is_empty() {
            list.set_inner_html(
                r#"<p class="custom-empty">No custom text yet. Type a label above and tap Add. Drag it anywhere on the banner.</p>"#,
            );
        } else {
            let rows: String = self
                .appearance
                .banner_custom_texts
                .iter()
                .map(|item| {
                    format!(
                        r##"<div class="custom-row">
          <span class="custom-row-icon"><svg class="i"><use href="#i-file-lines"/></svg></span>
          <span class="custom-row-main">
            <span class="custom-row-text">{}</span>
            <span class="custom-row-sub">Draggable label</span>
          </span>
          <button class="icon-btn sm custom-delete" data-banner-text-delete="{}" aria-label="Delete custom text {}">
            <svg class="i"><use href="#i-trash"/></svg>
          </button>
        </div>"##,
                        dom::html_escape(&item.text),
                        dom::html_escape(&item.id),
                        dom::html_escape(&item.text)
                    )
                })
                .collect();
            list.set_inner_html(&rows);
        }
        dom::set_text(
            "#bannerCustomCount",
            &format!(
                "{} {}",
                self.appearance.banner_custom_texts.len(),
                if self.appearance.banner_custom_texts.len() == 1 {
                    "label"
                } else {
                    "labels"
                }
            ),
        );
    }

    pub fn sync_banner_composer(&self) {
        if let Some(button) = dom::qs("[data-action='banner-text-add']") {
            let empty = dom::input_value("#bannerCustomInput").trim().is_empty();
            if empty {
                let _ = button.set_attribute("disabled", "");
            } else {
                let _ = button.remove_attribute("disabled");
            }
        }
    }

    pub fn add_banner_custom_text(&mut self) {
        let text = dom::input_value("#bannerCustomInput")
            .trim()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if text.is_empty() {
            self.toast("Type a label first", "alert");
            dom::focus("#bannerCustomInput");
            return;
        }
        self.banner_text_seq += 1;
        let seq = self.banner_text_seq;
        let slot = BANNER_LABEL_SLOTS.get((seq - 1) as usize).copied();
        let (x, y) = slot.unwrap_or((
            12.0 + ((seq as f64 * 29.0) % 76.0),
            10.0 + ((seq as f64 * 37.0) % 78.0),
        ));
        let entry = CustomText {
            id: format!("label-{seq}"),
            text: text.chars().take(32).collect(),
            x,
            y,
            base_x: x,
            base_y: y,
        };
        let id = entry.id.clone();
        self.appearance.banner_custom_texts.push(entry);
        dom::set_input_value("#bannerCustomInput", "");
        self.sync_banner_composer();
        self.render_banner_custom_texts();
        self.render_banner_custom_list();
        self.render_banner_type_options(Some(&id));
        self.toast("Custom text added", "sparkles");
        if let Some(preview) = dom::qs(&format!(
            "#bannerStudioPreview [data-banner-custom='{id}']"
        )) {
            dom::focus_el(&preview);
        }
    }

    pub fn remove_banner_custom_text(&mut self, id: &str) {
        let mut was_selected = false;
        if let Some(target) = dom::by_id("bannerTextTarget") {
            if let Some(select) = target.dyn_ref::<web_sys::HtmlSelectElement>() {
                was_selected = select.value() == id;
            }
        }
        let Some(index) = self
            .appearance
            .banner_custom_texts
            .iter()
            .position(|item| item.id == id)
        else {
            return;
        };
        self.appearance.banner_custom_texts.remove(index);
        self.appearance.banner_text_styles.remove(id);
        self.render_banner_custom_texts();
        self.render_banner_custom_list();
        self.render_banner_type_options(if was_selected { Some("word") } else { None });
        self.sync_banner_composer();
        self.toast("Custom text removed", "trash");
        dom::focus("#bannerCustomInput");
    }

    pub fn apply_banner_look(&self) {
        let look = &self.appearance;
        let photo = look.banner_photo.clone();
        if let Some(device) = dom::by_id("device") {
            dom::toggle_class(&device, "has-banner-photo", !photo.is_empty());
        }
        for layer in dom::qsa("[data-banner-photo]") {
            if photo.is_empty() {
                dom::set_style(&layer, "background-image", "");
            } else {
                dom::set_style(&layer, "background-image", &format!("url(\"{photo}\")"));
            }
        }
        for el in dom::qsa("[data-banner-el]") {
            let key = dom::get_attr_el(&el, "data-banner-el").unwrap_or_default();
            let conf = look
                .banner_layout
                .get(&key)
                .cloned()
                .or_else(|| data::default_banner_layout().remove(&key));
            let Some(conf) = conf else {
                continue;
            };
            dom::set_style(&el, "--bx", &conf.x.to_string());
            dom::set_style(&el, "--by", &conf.y.to_string());
            dom::toggle_class(&el, "is-hidden", !conf.on);
        }
        self.apply_banner_text_styles();
        self.sync_banner_controls();
    }

    pub fn sync_banner_controls(&self) {
        for button in dom::qsa("[data-banner-toggle]") {
            let key = dom::get_attr_el(&button, "data-banner-toggle").unwrap_or_default();
            let on = self
                .appearance
                .banner_layout
                .get(&key)
                .map(|conf| conf.on)
                .unwrap_or(true);
            dom::toggle_class(&button, "is-on", on);
            dom::set_attr_el(&button, "aria-checked", if on { "true" } else { "false" });
        }
        let visible = self
            .appearance
            .banner_layout
            .values()
            .filter(|conf| conf.on)
            .count();
        dom::set_text("#bannerVisibilityCount", &format!("{visible} shown"));
        dom::set_text(
            "#bannerPhotoSub",
            if self.appearance.banner_photo.is_empty() {
                "Using the default MoonShot artwork."
            } else {
                "Custom photo applied. Select another file to replace it."
            },
        );
        dom::set_text(
            "#bannerPhotoValue",
            if self.appearance.banner_photo.is_empty() {
                "Default art"
            } else {
                "Custom photo"
            },
        );
        self.apply_banner_theme(js_sys::Date::new_0().get_hours() as f64);
        self.sync_banner_type_controls();
    }

    pub fn set_banner_position(&mut self, key: &str, x: f64, y: f64) {
        let fixed = self.appearance.banner_layout.contains_key(key);
        if fixed {
            if let Some(conf) = self.appearance.banner_layout.get_mut(key) {
                conf.x = x;
                conf.y = y;
            }
        } else if let Some(item) = self
            .appearance
            .banner_custom_texts
            .iter_mut()
            .find(|item| item.id == key)
        {
            item.x = x;
            item.y = y;
        } else {
            return;
        }
        for el in dom::qsa("[data-banner-el], [data-banner-custom]") {
            let el_key = dom::get_attr_el(&el, "data-banner-el")
                .or_else(|| dom::get_attr_el(&el, "data-banner-custom"))
                .unwrap_or_default();
            if el_key != key {
                continue;
            }
            dom::set_style(&el, "--bx", &x.to_string());
            dom::set_style(&el, "--by", &y.to_string());
        }
    }

    pub fn reset_banner_layout(&mut self) {
        self.appearance.banner_layout = data::default_banner_layout();
        for item in &mut self.appearance.banner_custom_texts {
            item.x = if item.base_x.is_finite() { item.base_x } else { 50.0 };
            item.y = if item.base_y.is_finite() { item.base_y } else { 38.0 };
        }
        self.apply_banner_look();
        self.render_banner_custom_texts();
        self.toast("Banner layout reset", "rotate");
    }

    pub fn toggle_banner_element(&mut self, key: &str) {
        let Some(conf) = self.appearance.banner_layout.get_mut(key) else {
            return;
        };
        conf.on = !conf.on;
        let on = conf.on;
        self.apply_banner_look();
        let label = data::banner_label(key);
        self.toast(
            &format!("{label} {}", if on { "shown" } else { "hidden" }),
            if on { "check" } else { "x" },
        );
    }

    fn open_banner_file_picker(&self) {
        // Defer the click out of the document click handler: dispatching it
        // synchronously would re-enter the handler's closure.
        Timeout::new(0, || {
            if let Some(input) = dom::by_id("bannerFileInput") {
                if let Some(input) = input.dyn_ref::<HtmlInputElement>() {
                    input.set_value("");
                    if let Some(html) = input.dyn_ref::<web_sys::HtmlElement>() {
                        let _ = html.click();
                    }
                }
            }
        })
        .forget();
    }

    pub fn pick_banner_photo(&mut self) {
        self.palette_pick_pending = false;
        self.open_banner_file_picker();
    }

    /// Opens the picker in palette mode: the chosen photo becomes the banner
    /// and its colors are sampled as soon as the file is read.
    pub fn pick_photo_for_palette(&mut self) {
        self.palette_pick_pending = true;
        self.open_banner_file_picker();
    }

    /// Samples the current banner photo into a palette and selects it. When
    /// there is no banner photo yet, asks for one first.
    pub fn match_palette_from_photo(&mut self) {
        let photo = self.appearance.banner_photo.trim().to_string();
        if photo.is_empty() {
            self.pick_photo_for_palette();
            return;
        }
        self.apply_photo_palette(&photo);
    }

    fn apply_photo_palette(&mut self, url: &str) {
        let source = url.to_string();
        crate::photo::palette_from_image_url(url, move |palette| {
            let source = source.clone();
            with_app_mut(|app| {
                let Some(palette) = palette else {
                    app.toast("Couldn't read colors from that photo", "alert");
                    return;
                };
                let name = palette.name.clone();
                let fingerprint = crate::photo::photo_fingerprint(&source);
                app.save_ui_text("photoPalette", &palette.encode());
                app.save_ui_text("photoPaletteFp", &fingerprint.to_string());
                app.save_ui_text("palette", "photo");
                app.appearance.photo_palette = Some(palette);
                app.appearance.photo_palette_fp = Some(fingerprint);
                app.appearance.palette = "photo".into();
                app.apply_appearance();
                app.render_game_space();
                let message = if app.banner_photo_unsaved {
                    format!("Photo palette · {name} · photo not saved")
                } else {
                    format!("Photo palette · {name}")
                };
                app.toast(&message, "palette");
            });
        });
    }

    pub fn use_default_banner(&mut self) {
        self.appearance.banner_photo.clear();
        self.appearance.banner = true;
        self.banner_photo_unsaved = false;
        crate::host::clear_banner_photo();
        self.apply_appearance();
        self.render_game_space();
        self.toast("Default banner restored", "rotate");
    }

    pub fn handle_banner_file_input(&mut self) {
        let Some(input) = dom::by_id("bannerFileInput") else {
            return;
        };
        let Some(input) = input.dyn_ref::<HtmlInputElement>() else {
            return;
        };
        let file = input.files().and_then(|files| files.get(0));
        input.set_value("");
        if let Some(file) = file {
            self.handle_banner_file(file);
        }
    }

    fn handle_banner_file(&mut self, file: File) {
        let kind = file.type_();
        if !kind.starts_with("image/") {
            self.palette_pick_pending = false;
            self.toast("Choose an image file", "alert");
            return;
        }
        if file.size() > 12.0 * 1024.0 * 1024.0 {
            self.palette_pick_pending = false;
            self.toast("Image is too large · max 12 MB", "alert");
            return;
        }
        let Ok(reader) = FileReader::new() else {
            self.palette_pick_pending = false;
            self.toast("Could not read that image", "alert");
            return;
        };
        let reader_clone = reader.clone();
        let onload = Closure::wrap(Box::new(move || {
            if let Ok(result) = reader_clone.result() {
                if let Some(url) = result.as_string() {
                    if !url.is_empty() {
                        let (wants_palette, keeps_photo_palette) = with_app_mut(|app| {
                            let wants_palette = app.palette_pick_pending;
                            let keeps_photo_palette = app.appearance.palette == "photo";
                            app.palette_pick_pending = false;
                            (wants_palette, keeps_photo_palette)
                        });
                        // Re-encode the picked file into a compact stored copy
                        // before it becomes the banner and the palette source.
                        crate::photo::compress_banner_photo(&url, move |compact| {
                            with_app_mut(|app| {
                                let saved = crate::host::save_banner_photo(&compact);
                                if !saved {
                                    // Never leave an older photo on disk that
                                    // would silently replace this one later.
                                    crate::host::clear_banner_photo();
                                }
                                app.banner_photo_unsaved = !saved;
                                app.appearance.banner_photo = compact.clone();
                                app.appearance.banner = true;
                                app.apply_appearance();
                                app.render_game_space();
                                if wants_palette || keeps_photo_palette {
                                    // Keep an active photo accent in step with
                                    // the photo the user just chose.
                                    app.apply_photo_palette(&compact);
                                } else if saved {
                                    app.toast("Banner photo applied", "image");
                                } else {
                                    app.toast("Banner photo applied · not saved", "alert");
                                }
                            });
                        });
                    }
                }
            }
        }) as Box<dyn FnMut()>);
        reader.set_onload(Some(onload.as_ref().unchecked_ref()));
        onload.forget();
        let onerror = Closure::wrap(Box::new(|| {
            with_app_mut(|app| {
                app.palette_pick_pending = false;
                app.toast("Could not read that image", "alert");
            });
        }) as Box<dyn FnMut()>);
        reader.set_onerror(Some(onerror.as_ref().unchecked_ref()));
        onerror.forget();
        let _ = reader.read_as_data_url(&file);
    }

    pub fn pick_banner_font(&self) {
        if let Some(input) = dom::by_id("bannerFontInput") {
            if let Some(input) = input.dyn_ref::<HtmlInputElement>() {
                input.set_value("");
                if let Some(html) = input.dyn_ref::<web_sys::HtmlElement>() {
                    let _ = html.click();
                }
            }
        }
    }

    pub fn handle_banner_font_input(&mut self) {
        self.toast("Custom fonts are not supported in this build", "alert");
    }

    pub fn open_banner_menu(&mut self) {
        if self.layer_open("bannerMenuLayer") {
            return;
        }
        self.open_layer("bannerMenuLayer");
        if let Some(first) = dom::qs("#bannerMenuLayer .banner-menu-btn") {
            dom::focus_el(&first);
        }
    }

    pub fn close_banner_menu(&mut self) {
        self.close_layer("bannerMenuLayer");
    }

    pub fn schedule_banner_whisper(&mut self, delay: u32) {
        if let Some(timer) = self.banner_whisper_timer.take() {
            timer.cancel();
        }
        self.banner_whisper_timer = Timeout::new(delay, || {
            with_app_mut(|app| app.show_banner_whisper());
        })
        .into();
    }

    pub fn show_banner_whisper(&mut self) {
        if self.active_screen != "home" {
            self.schedule_banner_whisper(12_000 + (js_sys::Math::random() * 16_000.0) as u32);
            return;
        }
        let special = self.special_whisper_for_now();
        let line = special
            .as_ref()
            .map(|(_, text)| text.clone())
            .unwrap_or_else(|| {
                data::BANNER_WHISPERS
                    [(js_sys::Math::random() * data::BANNER_WHISPERS.len() as f64) as usize
                        % data::BANNER_WHISPERS.len()]
                    .to_string()
            });
        let shown = self.spawn_banner_whisper(&line);
        if shown {
            if let Some((key, _)) = special {
                if self.egg.whisper_flags.insert(key.clone()) {
                    self.mark_egg_found("night-whisper", false);
                }
            }
        }
        self.schedule_banner_whisper(12_000 + (js_sys::Math::random() * 16_000.0) as u32);
    }

    pub fn whisper_now(&self, text: &str) -> bool {
        self.spawn_banner_whisper(text)
    }

    fn spawn_banner_whisper(&self, text: &str) -> bool {
        let Some(layer) = dom::by_id("bannerWhisperLayer") else {
            return false;
        };
        let spot = data::BANNER_WHISPER_SPOTS
            [(js_sys::Math::random() * data::BANNER_WHISPER_SPOTS.len() as f64) as usize
                % data::BANNER_WHISPER_SPOTS.len()];
        let x = spot.0 + (js_sys::Math::random() * 10.0 - 5.0);
        let y = spot.1 + (js_sys::Math::random() * 10.0 - 5.0);
        let rotation = js_sys::Math::random() * 5.0 - 2.5;
        let Ok(node) = dom::document().create_element("span") else {
            return false;
        };
        let _ = node.set_attribute("class", "banner-whisper");
        node.set_text_content(Some(text));
        dom::set_style(&node, "--wx", &format!("{x:.1}%"));
        dom::set_style(&node, "--wy", &format!("{y:.1}%"));
        dom::set_style(&node, "--wr", &format!("{rotation:.1}deg"));
        let _ = layer.append_child(&node);
        if self.appearance.reduce_motion {
            dom::add_class(&node, "is-visible");
            let node_clone = node.clone();
            Timeout::new(5_000, move || {
                let _ = node_clone.remove();
            })
            .forget();
        } else {
            let node_visible = node.clone();
            Timeout::new(16, move || {
                dom::add_class(&node_visible, "is-visible");
            })
            .forget();
            let node_leaving = node.clone();
            Timeout::new(4_400, move || {
                dom::add_class(&node_leaving, "is-leaving");
            })
            .forget();
            let node_remove = node.clone();
            Timeout::new(5_400, move || {
                let _ = node_remove.remove();
            })
            .forget();
        }
        true
    }

    pub fn start_banner_drag(&mut self, event: &PointerEvent) {
        let Some(frame) = dom::by_id("bannerStudioPreview") else {
            return;
        };
        if event.pointer_type() == "mouse" && event.button() != 0 {
            return;
        }
        let Some(target) = event.target().and_then(|t| t.dyn_into::<Element>().ok()) else {
            return;
        };
        let Some(el) = dom::closest(&target, "[data-banner-el], [data-banner-custom]") else {
            return;
        };
        if !frame.contains(Some(el.as_ref())) {
            return;
        }
        let key = dom::get_attr_el(&el, "data-banner-el")
            .or_else(|| dom::get_attr_el(&el, "data-banner-custom"))
            .unwrap_or_default();
        if key.is_empty() {
            return;
        }
        let visible = if let Some(conf) = self.appearance.banner_layout.get(&key) {
            conf.on
        } else {
            self.appearance
                .banner_custom_texts
                .iter()
                .any(|item| item.id == key)
        };
        if !visible {
            return;
        }
        self.select_banner_type_target(&key);

        let frame_rect = frame.get_bounding_client_rect();
        let el_rect = el.get_bounding_client_rect();
        let offset_x = (el_rect.left() - frame_rect.left() + el_rect.width() / 2.0)
            - (event.client_x() as f64 - frame_rect.left());
        let offset_y = (el_rect.top() - frame_rect.top() + el_rect.height() / 2.0)
            - (event.client_y() as f64 - frame_rect.top());
        self.banner_drag = Some(crate::state::BannerDrag {
            el: el.clone(),
            key,
            pointer_id: event.pointer_id(),
            offset_x,
            offset_y,
            half_w: el_rect.width() / 2.0,
            half_h: el_rect.height() / 2.0,
            moved: false,
        });
        dom::add_class(&el, "is-dragging");
        dom::focus_el(&el);
        event.prevent_default();
    }

    pub fn move_banner_drag(&mut self, event: &PointerEvent) {
        let Some(drag) = self.banner_drag.as_mut() else {
            return;
        };
        if event.pointer_id() != drag.pointer_id {
            return;
        }
        let Some(frame) = dom::by_id("bannerStudioPreview") else {
            return;
        };
        let rect = frame.get_bounding_client_rect();
        let min_x = drag.half_w.min(rect.width() / 2.0);
        let max_x = (rect.width() - drag.half_w).max(rect.width() / 2.0);
        let min_y = drag.half_h.min(rect.height() / 2.0);
        let max_y = (rect.height() - drag.half_h).max(rect.height() / 2.0);
        let center_x = (event.client_x() as f64 - rect.left() + drag.offset_x)
            .clamp(min_x, max_x);
        let center_y = (event.client_y() as f64 - rect.top() + drag.offset_y)
            .clamp(min_y, max_y);
        let x = (center_x / rect.width() * 100.0 * 100.0).round() / 100.0;
        let y = (center_y / rect.height() * 100.0 * 100.0).round() / 100.0;
        drag.moved = true;
        let key = drag.key.clone();
        self.set_banner_position(&key, x, y);
        event.prevent_default();
    }

    pub fn end_banner_drag(&mut self) {
        let Some(drag) = self.banner_drag.take() else {
            return;
        };
        dom::remove_class(&drag.el, "is-dragging");
        if drag.moved {
            let label = data::banner_label(&drag.key);
            self.toast(&format!("{label} moved"), "sliders");
        }
    }

    pub fn nudge_banner_element(&mut self, event: &KeyboardEvent) {
        let Some(target) = event.target().and_then(|t| t.dyn_into::<Element>().ok()) else {
            return;
        };
        let Some(el) = dom::closest(&target, "[data-banner-el], [data-banner-custom]") else {
            return;
        };
        let Some(frame) = dom::by_id("bannerStudioPreview") else {
            return;
        };
        let delta = match event.key().as_str() {
            "ArrowLeft" => (-1.0, 0.0),
            "ArrowRight" => (1.0, 0.0),
            "ArrowUp" => (0.0, -1.0),
            "ArrowDown" => (0.0, 1.0),
            _ => return,
        };
        let key = dom::get_attr_el(&el, "data-banner-el")
            .or_else(|| dom::get_attr_el(&el, "data-banner-custom"))
            .unwrap_or_default();
        let conf = self
            .appearance
            .banner_layout
            .get(&key)
            .cloned()
            .or_else(|| {
                self.appearance
                    .banner_custom_texts
                    .iter()
                    .find(|item| item.id == key)
                    .map(|item| BannerConf {
                        x: item.x,
                        y: item.y,
                        on: true,
                    })
            });
        let Some(conf) = conf else {
            return;
        };
        if !conf.on {
            return;
        }
        event.prevent_default();
        let rect = frame.get_bounding_client_rect();
        let el_rect = el.get_bounding_client_rect();
        let pct_half_w = el_rect.width() / 2.0 / rect.width() * 100.0;
        let pct_half_h = el_rect.height() / 2.0 / rect.height() * 100.0;
        let step = if event.shift_key() { 2.0 } else { 0.5 };
        let x = (conf.x + delta.0 * step).clamp(pct_half_w, 100.0 - pct_half_w);
        let y = (conf.y + delta.1 * step).clamp(pct_half_h, 100.0 - pct_half_h);
        self.set_banner_position(
            &key,
            (x * 100.0).round() / 100.0,
            (y * 100.0).round() / 100.0,
        );
    }
}
