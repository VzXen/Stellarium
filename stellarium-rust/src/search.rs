use gloo_timers::callback::Timeout;
use wasm_bindgen::JsCast;
use web_sys::HtmlInputElement;

use crate::data;
use crate::dom;
use crate::state::{App, SearchEntry, SearchKind};

fn matches(entry: &SearchEntry, term: &str) -> bool {
    if term.is_empty() {
        return true;
    }
    let haystack = format!("{} {} {}", entry.title, entry.sub, entry.keywords).to_lowercase();
    // Every word has to appear somewhere, so "saver battery" finds Battery saver.
    term.split_whitespace().all(|word| haystack.contains(word))
}

fn entry_markup(entry: &SearchEntry, index: usize) -> String {
    let visual = if entry.kind == SearchKind::App {
        if entry.icon_data.is_empty() {
            format!(
                r#"<span class="app-icon {}">{}</span>"#,
                dom::html_escape(&entry.icon),
                dom::html_escape(&entry.initials)
            )
        } else {
            format!(
                r#"<span class="app-icon {} has-img"><img src="{}" alt=""></span>"#,
                dom::html_escape(&entry.icon),
                entry.icon_data
            )
        }
    } else {
        format!(
            r##"<span class="icon-tile {}"><svg class="i"><use href="#i-{}"></use></svg></span>"##,
            dom::html_escape(&entry.tone),
            dom::html_escape(&entry.icon)
        )
    };
    format!(
        r##"<button class="search-result" data-search-index="{index}" aria-label="Open {}">
      {visual}
      <span class="search-result-main">
        <span class="search-result-title">{}</span>
        <span class="search-result-sub">{}</span>
      </span>
      <svg class="chev"><use href="#i-chevron-right"></use></svg>
    </button>"##,
        dom::html_escape(&entry.title),
        dom::html_escape(&entry.title),
        dom::html_escape(&entry.sub)
    )
}

fn append_group(
    html: &mut String,
    entries: &mut Vec<SearchEntry>,
    label: &str,
    group: Vec<SearchEntry>,
) {
    if group.is_empty() {
        return;
    }
    html.push_str(&format!(r#"<div class="search-group">{label}</div>"#));
    for entry in group {
        let index = entries.len();
        html.push_str(&entry_markup(&entry, index));
        entries.push(entry);
    }
}

fn page_entry(page: &data::SearchPage, kind: SearchKind, tone: &str) -> SearchEntry {
    SearchEntry {
        kind,
        screen: page.screen.into(),
        app_id: None,
        target: None,
        title: page.title.into(),
        sub: page.sub.into(),
        icon: page.icon.into(),
        icon_data: String::new(),
        initials: String::new(),
        keywords: page.keywords.into(),
        tone: tone.into(),
    }
}

fn setting_entry(setting: &data::SearchSetting) -> SearchEntry {
    SearchEntry {
        kind: SearchKind::Setting,
        screen: setting.screen.into(),
        app_id: None,
        target: Some(setting.target.into()),
        title: setting.title.into(),
        sub: setting.sub.into(),
        icon: setting.icon.into(),
        icon_data: String::new(),
        initials: String::new(),
        keywords: setting.keywords.into(),
        tone: String::new(),
    }
}

impl App {
    pub fn render_search(&mut self) {
        let term = dom::input_value("#globalSearch").trim().to_lowercase();
        let shortcuts: Vec<SearchEntry> = data::SEARCH_SHORTCUTS
            .iter()
            .map(|page| page_entry(page, SearchKind::Shortcut, "accent"))
            .filter(|entry| matches(entry, &term))
            .collect();

        let mut pages: Vec<SearchEntry> = data::SEARCH_PAGES
            .iter()
            .map(|page| page_entry(page, SearchKind::Screen, ""))
            .collect();
        if self.egg.archive_unlocked {
            pages.push(page_entry(
                &data::search_archive_page(),
                SearchKind::Screen,
                "",
            ));
        }
        let pages: Vec<SearchEntry> = pages
            .into_iter()
            .filter(|entry| matches(entry, &term))
            .filter(|entry| {
                !term.is_empty()
                    || matches!(
                        entry.screen.as_str(),
                        "home" | "apps" | "tweaks" | "more"
                    )
            })
            .collect();

        let apps: Vec<SearchEntry> = self
            .apps
            .iter()
            .map(|app| SearchEntry {
                kind: SearchKind::App,
                screen: String::new(),
                app_id: Some(app.id.clone()),
                target: None,
                title: app.name.clone(),
                sub: format!("{} · {}", app.pkg, app.graphics),
                icon: app.icon.clone(),
                icon_data: app.icon_data.clone(),
                initials: app.initials.clone(),
                keywords: format!(
                    "{} {} {} {}",
                    app.cat, app.category, app.graphics, app.pkg
                ),
                tone: String::new(),
            })
            .filter(|entry| matches(entry, &term))
            .collect();

        // Individual settings only appear once the user starts typing, so an
        // empty field stays a compact launcher for screens, shortcuts and apps.
        let settings: Vec<SearchEntry> = if term.is_empty() {
            Vec::new()
        } else {
            data::SETTING_ENTRIES
                .iter()
                .map(setting_entry)
                .filter(|entry| matches(entry, &term))
                .collect()
        };

        let mut entries: Vec<SearchEntry> = Vec::new();
        let mut html = String::new();
        append_group(
            &mut html,
            &mut entries,
            if term.is_empty() { "Quick links" } else { "Shortcuts" },
            shortcuts,
        );
        append_group(&mut html, &mut entries, "Screens", pages);
        append_group(&mut html, &mut entries, "Settings", settings);
        append_group(&mut html, &mut entries, "Apps", apps);

        if html.is_empty() {
            html = format!(
                r##"<div class="search-empty">
      <svg class="i"><use href="#i-search"></use></svg>
      <b>No matches</b>
      Nothing found for “{}”.
    </div>"##,
                dom::html_escape(dom::input_value("#globalSearch").trim())
            );
        }

        self.search_entries = entries;
        self.search_index = 0;
        if let Some(results) = dom::by_id("searchResults") {
            results.set_inner_html(&html);
            if let Some(first) = dom::qs_within(&results, ".search-result") {
                dom::add_class(&first, "is-active");
            }
        }
    }

    pub fn open_search(&mut self) {
        if self.layer_open("searchLayer") {
            dom::focus("#globalSearch");
            return;
        }
        self.render_search();
        self.open_layer("searchLayer");
        Timeout::new(20, || dom::focus("#globalSearch")).forget();
    }

    pub fn close_search(&mut self) {
        dom::set_input_value("#globalSearch", "");
        self.search_index = 0;
        self.close_layer("searchLayer");
    }

    pub fn move_search(&mut self, delta: i32) {
        let items = dom::qsa("#searchResults .search-result");
        if items.is_empty() {
            return;
        }
        let len = items.len() as i32;
        self.search_index = ((self.search_index as i32 + delta + len) % len) as usize;
        for (index, item) in items.iter().enumerate() {
            dom::toggle_class(item, "is-active", index == self.search_index);
        }
        if let Some(target) = items.get(self.search_index) {
            target.scroll_into_view();
        }
    }

    pub fn open_search_entry(&mut self, index: usize) {
        let Some(entry) = self.search_entries.get(index).cloned() else {
            return;
        };
        self.close_search();
        if entry.kind == SearchKind::App {
            if let Some(id) = entry.app_id {
                self.open_app(&id);
            }
            return;
        }
        if entry.kind == SearchKind::Setting {
            self.go(&entry.screen);
            if let Some(target) = entry.target.as_deref() {
                self.highlight_setting(&entry.screen, target);
            }
            return;
        }
        if entry.screen == "app" {
            if let Some(app) = self.current_app() {
                let id = app.id.clone();
                self.open_app(&id);
            } else {
                self.go("apps");
            }
            return;
        }
        self.go(&entry.screen);
    }

    /// Scrolls a deep-linked setting into the middle of its screen and pulses
    /// a ring around it so the user can see exactly which control was opened.
    fn highlight_setting(&mut self, screen: &str, selector: &str) {
        let Some(screen_el) = dom::by_id(&format!("screen-{screen}")) else {
            return;
        };
        let Some(target) = dom::qs_within(&screen_el, selector) else {
            return;
        };
        let highlight = dom::closest(
            &target,
            ".row, .slider-card, .setting-block, .segmented, .swatch, .photo-palette, .color-presets, .palette-grid, .governor-card, .node-board, .node-action, .banner-action-row, .type-field, .studio-add, .btn, .reset-btn",
        )
        .unwrap_or(target);

        for el in dom::qsa(".is-setting-hit") {
            dom::remove_class(&el, "is-setting-hit");
        }
        let client_h = screen_el.client_height() as f64;
        let screen_rect = screen_el.get_bounding_client_rect();
        let rect = highlight.get_bounding_client_rect();
        let scale = if client_h > 0.0 {
            screen_rect.height() / client_h
        } else {
            1.0
        };
        if scale > 0.0 {
            let target_center =
                (rect.top() - screen_rect.top()) / scale + (rect.height() / scale) / 2.0;
            let delta = target_center - client_h / 2.0;
            let max_scroll = (screen_el.scroll_height() - screen_el.client_height()).max(0) as f64;
            let top = (screen_el.scroll_top() as f64 + delta).clamp(0.0, max_scroll);
            screen_el.set_scroll_top(top.round() as i32);
        }
        dom::add_class(&highlight, "is-setting-hit");

        self.setting_hit_seq = self.setting_hit_seq.wrapping_add(1);
        let seq = self.setting_hit_seq;
        Timeout::new(2_600, move || {
            let current = crate::with_app(|app| app.setting_hit_seq);
            if current != seq {
                return;
            }
            for el in dom::qsa(".is-setting-hit") {
                dom::remove_class(&el, "is-setting-hit");
            }
        })
        .forget();
    }

    pub fn search_focus_is_input(&self) -> bool {
        dom::document()
            .active_element()
            .map(|el| el.id() == "globalSearch")
            .unwrap_or(false)
    }

    pub fn search_input(&self) -> Option<HtmlInputElement> {
        dom::by_id("globalSearch").and_then(|el| el.dyn_into::<HtmlInputElement>().ok())
    }
}
