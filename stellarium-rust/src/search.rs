use gloo_timers::callback::Timeout;
use wasm_bindgen::JsCast;
use web_sys::HtmlInputElement;

use crate::data;
use crate::dom;
use crate::state::{App, SearchEntry, SearchKind};

const HISTORY_KEY: &str = storage_key!("searchHistory");
const HISTORY_LIMIT: usize = 5;
const HISTORY_QUERY_MAX: usize = 60;

pub fn load_search_history() -> Vec<String> {
    let raw = dom::window()
        .local_storage()
        .ok()
        .flatten()
        .and_then(|storage| storage.get_item(HISTORY_KEY).ok().flatten());
    let Some(raw) = raw else {
        return Vec::new();
    };
    let items: Vec<String> = serde_json::from_str(&raw).unwrap_or_default();
    let mut history: Vec<String> = Vec::new();
    for item in items {
        let cleaned = normalize_query(&item);
        if cleaned.is_empty()
            || history
                .iter()
                .any(|existing| existing.eq_ignore_ascii_case(&cleaned))
        {
            continue;
        }
        history.push(cleaned);
        if history.len() == HISTORY_LIMIT {
            break;
        }
    }
    history
}

fn save_search_history(items: &[String]) {
    if let Some(storage) = dom::window().local_storage().ok().flatten() {
        if let Ok(raw) = serde_json::to_string(items) {
            let _ = storage.set_item(HISTORY_KEY, &raw);
        }
    }
}

fn normalize_query(query: &str) -> String {
    query
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(HISTORY_QUERY_MAX)
        .collect()
}

fn matches(entry: &SearchEntry, term: &str) -> bool {
    if term.is_empty() {
        return true;
    }
    let haystack = format!("{} {} {}", entry.title, entry.sub, entry.keywords).to_lowercase();
    // Every word has to appear somewhere, so "saver battery" finds Battery saver.
    term.split_whitespace().all(|word| haystack.contains(word))
}

/// Ranks title matches above keyword-only matches so "battery" leads with
/// Battery saver rather than a row that merely mentions battery in its notes.
fn relevance(entry: &SearchEntry, term: &str) -> u8 {
    if term.is_empty() {
        return 0;
    }
    let title = entry.title.to_lowercase();
    if title.contains(term) {
        return 0;
    }
    let words: Vec<&str> = term.split_whitespace().collect();
    if words.iter().all(|word| title.contains(word)) {
        return 1;
    }
    if words.iter().any(|word| title.contains(word)) {
        return 2;
    }
    3
}

fn ranked(mut group: Vec<SearchEntry>, term: &str) -> Vec<SearchEntry> {
    group.sort_by_key(|entry| relevance(entry, term));
    group
}

/// Escapes `text` and wraps every occurrence of a search word in a `<mark>`.
/// Matching is ASCII case-insensitive so byte offsets line up with the source.
fn highlight_text(text: &str, words: &[&str]) -> String {
    let lower = text.to_ascii_lowercase();
    let mut out = String::with_capacity(text.len() + 16);
    let mut cursor = 0usize;
    while cursor < text.len() {
        let mut next: Option<(usize, usize)> = None;
        for word in words {
            if word.is_empty() {
                continue;
            }
            if let Some(offset) = lower[cursor..].find(word) {
                let start = cursor + offset;
                let end = start + word.len();
                if next.is_none_or(|(best, _)| start < best) {
                    next = Some((start, end));
                }
            }
        }
        let Some((start, end)) = next else {
            out.push_str(&dom::html_escape(&text[cursor..]));
            break;
        };
        if start > cursor {
            out.push_str(&dom::html_escape(&text[cursor..start]));
        }
        out.push_str(r#"<mark class="search-hit">"#);
        out.push_str(&dom::html_escape(&text[start..end]));
        out.push_str("</mark>");
        cursor = end;
    }
    out
}

fn recent_markup(query: &str) -> String {
    let escaped = dom::html_escape(query);
    format!(
        r##"<button class="search-result search-recent" data-recent-search="{escaped}" aria-label="Search again for {escaped}">
      <span class="icon-tile"><svg class="i"><use href="#i-clock"></use></svg></span>
      <span class="search-result-main">
        <span class="search-result-title">{escaped}</span>
        <span class="search-result-sub">Recent search</span>
      </span>
      <svg class="chev"><use href="#i-chevron-right"></use></svg>
    </button>"##
    )
}

fn entry_markup(entry: &SearchEntry, index: usize, words: &[&str]) -> String {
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
        highlight_text(&entry.title, words),
        highlight_text(&entry.sub, words)
    )
}

fn append_group(
    html: &mut String,
    entries: &mut Vec<SearchEntry>,
    label: &str,
    group: Vec<SearchEntry>,
    words: &[&str],
) {
    if group.is_empty() {
        return;
    }
    html.push_str(&format!(r#"<div class="search-group">{label}</div>"#));
    for entry in group {
        let index = entries.len();
        html.push_str(&entry_markup(&entry, index, words));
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
        let raw_term = dom::input_value("#globalSearch").trim().to_string();
        let term = raw_term.to_lowercase();
        let words: Vec<&str> = term.split_whitespace().collect();
        let filter = self.search_filter.clone();
        let shortcuts: Vec<SearchEntry> = ranked(
            data::SEARCH_SHORTCUTS
                .iter()
                .map(|page| page_entry(page, SearchKind::Shortcut, "accent"))
                .filter(|entry| matches(entry, &term))
                .collect(),
            &term,
        );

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
        let pages: Vec<SearchEntry> = ranked(
            pages
                .into_iter()
                .filter(|entry| matches(entry, &term))
                .filter(|entry| {
                    !term.is_empty()
                        || matches!(
                            entry.screen.as_str(),
                            "home" | "apps" | "tweaks" | "more"
                        )
                })
                .collect(),
            &term,
        );

        let apps: Vec<SearchEntry> = ranked(
            self.apps
            .iter()
            .map(|app| SearchEntry {
                kind: SearchKind::App,
                screen: String::new(),
                app_id: Some(app.id.clone()),
                target: None,
                title: app.name.clone(),
                sub: format!("{} · {} · {}", app.pkg, app.cat, if app.service { "Active" } else { "Inactive" }),
                icon: app.icon.clone(),
                icon_data: app.icon_data.clone(),
                initials: app.initials.clone(),
                keywords: format!(
                    "{} {} {}", app.cat, app.category, app.pkg
                ),
                tone: String::new(),
            })
            .filter(|entry| matches(entry, &term))
            .collect(),
            &term,
        );

        // Individual settings only appear once the user starts typing, so an
        // empty field stays a compact launcher for screens, shortcuts and apps.
        // Picking the Settings filter explicitly browses them without typing.
        let settings_all: Vec<SearchEntry> = ranked(
            data::SETTING_ENTRIES
                .iter()
                .map(setting_entry)
                .filter(|entry| matches(entry, &term))
                .collect(),
            &term,
        );
        let settings: Vec<SearchEntry> = if term.is_empty() && filter != "setting" {
            Vec::new()
        } else {
            settings_all.clone()
        };

        // The All chip counts what the unfiltered view shows: settings stay
        // folded away on an empty query until the Settings chip is picked.
        let total = shortcuts.len()
            + pages.len()
            + apps.len()
            + if term.is_empty() { 0 } else { settings_all.len() };
        for chip in dom::qsa("#searchFilters [data-search-filter]") {
            let key = dom::get_attr_el(&chip, "data-search-filter").unwrap_or_default();
            let active = key == filter;
            dom::toggle_class(&chip, "is-active", active);
            dom::set_attr_el(&chip, "aria-pressed", if active { "true" } else { "false" });
        }
        for (key, count) in [
            ("all", total),
            ("app", apps.len()),
            ("setting", settings_all.len()),
            ("screen", pages.len() + shortcuts.len()),
        ] {
            dom::set_text(&format!("#searchCount-{key}"), &count.to_string());
        }

        let (show_shortcuts, show_pages, show_settings, show_apps) = match filter.as_str() {
            "app" => (false, false, false, true),
            "setting" => (false, false, true, false),
            "screen" => (true, true, false, false),
            _ => (true, true, true, true),
        };

        let mut entries: Vec<SearchEntry> = Vec::new();
        let mut html = String::new();
        if term.is_empty() && filter == "all" && !self.search_history.is_empty() {
            html.push_str(r#"<div class="search-group">Recent</div>"#);
            for query in &self.search_history {
                html.push_str(&recent_markup(query));
            }
        }
        if show_shortcuts {
            append_group(
                &mut html,
                &mut entries,
                if term.is_empty() { "Quick links" } else { "Shortcuts" },
                shortcuts,
                &words,
            );
        }
        if show_pages {
            append_group(&mut html, &mut entries, "Screens", pages, &words);
        }
        if show_settings {
            append_group(&mut html, &mut entries, "Settings", settings, &words);
        }
        if show_apps {
            append_group(&mut html, &mut entries, "Apps", apps, &words);
        }

        if html.is_empty() {
            html = format!(
                r##"<div class="search-empty">
      {}
      <b>No matches</b>
      Nothing found for “{}”.
    </div>"##,
                dom::mascot_svg("curious", "empty-mascot"),
                dom::html_escape(&raw_term)
            );
        }

        self.search_entries = entries;
        self.search_index = 0;
        if let Some(results) = dom::by_id("searchResults") {
            results.set_inner_html(&html);
            if let Some(first) = dom::qs_within(&results, ".search-result[data-search-index]") {
                dom::add_class(&first, "is-active");
            }
        }
    }

    /// Records a non-empty query at the front of the recent-searches list.
    fn remember_search(&mut self, query: &str) {
        let cleaned = normalize_query(query);
        if cleaned.is_empty() {
            return;
        }
        self.search_history
            .retain(|existing| !existing.eq_ignore_ascii_case(&cleaned));
        self.search_history.insert(0, cleaned);
        self.search_history.truncate(HISTORY_LIMIT);
        save_search_history(&self.search_history);
    }

    pub fn open_search(&mut self) {
        if self.layer_open("searchLayer") {
            dom::focus("#globalSearch");
            return;
        }
        self.search_filter = "all".into();
        self.render_search();
        self.open_layer("searchLayer");
        Timeout::new(20, || dom::focus("#globalSearch")).forget();
    }

    pub fn close_search(&mut self) {
        dom::set_input_value("#globalSearch", "");
        self.search_filter = "all".into();
        self.search_index = 0;
        self.close_layer("searchLayer");
    }

    pub fn move_search(&mut self, delta: i32) {
        let items = dom::qsa("#searchResults .search-result[data-search-index]");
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
        let query = dom::input_value("#globalSearch");
        self.remember_search(&query);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn highlight_wraps_matches_and_escapes_markup() {
        let html = highlight_text("Battery <saver> & more", &["battery", "saver"]);
        assert_eq!(
            html,
            "<mark class=\"search-hit\">Battery</mark> &lt;<mark class=\"search-hit\">saver</mark>&gt; &amp; more"
        );
        assert_eq!(highlight_text("Plain text", &["zzz"]), "Plain text");
    }

    #[test]
    fn queries_are_normalized_for_history() {
        assert_eq!(normalize_query("  battery   saver  "), "battery saver");
        assert_eq!(normalize_query(""), "");
        assert_eq!(normalize_query(&"a".repeat(100)).len(), 60);
    }

    fn fake_entry(title: &str, keywords: &str) -> SearchEntry {
        SearchEntry {
            kind: SearchKind::Setting,
            screen: "tweaks".into(),
            app_id: None,
            target: None,
            title: title.into(),
            sub: "Tweaks".into(),
            icon: "zap".into(),
            icon_data: String::new(),
            initials: String::new(),
            keywords: keywords.into(),
            tone: String::new(),
        }
    }

    #[test]
    fn title_matches_rank_above_keyword_only_matches() {
        let group = ranked(
            vec![
                fake_entry("Bypass Charging", "battery bypass"),
                fake_entry("Battery saver", "battery saver powersave"),
            ],
            "battery",
        );
        assert_eq!(group[0].title, "Battery saver");
        assert_eq!(relevance(&fake_entry("Other", "battery"), "battery"), 3);
        assert!(matches(&group[0], "battery"));
        assert!(!matches(&group[0], "zzz"));
    }
}
