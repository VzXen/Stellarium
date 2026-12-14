use gloo_timers::callback::Timeout;
use wasm_bindgen::JsCast;
use web_sys::HtmlInputElement;

use crate::data;
use crate::dom;
use crate::state::{App, SearchEntry, SearchKind};

fn matches(entry: &SearchEntry, term: &str) -> bool {
    term.is_empty()
        || format!("{} {} {}", entry.title, entry.sub, entry.keywords)
            .to_lowercase()
            .contains(term)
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
        title: page.title.into(),
        sub: page.sub.into(),
        icon: page.icon.into(),
        icon_data: String::new(),
        initials: String::new(),
        keywords: page.keywords.into(),
        tone: tone.into(),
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

        let mut entries: Vec<SearchEntry> = Vec::new();
        let mut html = String::new();
        append_group(
            &mut html,
            &mut entries,
            if term.is_empty() { "Quick links" } else { "Shortcuts" },
            shortcuts,
        );
        append_group(&mut html, &mut entries, "Screens", pages);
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
