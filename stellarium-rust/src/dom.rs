use wasm_bindgen::closure::Closure;
use wasm_bindgen::JsCast;
use web_sys::{Document, Element, Event, EventTarget, HtmlElement, HtmlInputElement, Node};

pub fn window() -> web_sys::Window {
    web_sys::window().expect("window")
}

pub fn document() -> Document {
    window().document().expect("document")
}

pub fn by_id(id: &str) -> Option<Element> {
    document().get_element_by_id(id)
}

pub fn qs(selector: &str) -> Option<Element> {
    document().query_selector(selector).ok().flatten()
}

pub fn qsa(selector: &str) -> Vec<Element> {
    let list = document().query_selector_all(selector).ok();
    let mut out = Vec::new();
    if let Some(list) = list {
        for i in 0..list.length() {
            if let Some(node) = list.get(i) {
                if let Some(el) = node.dyn_ref::<Element>() {
                    out.push(el.clone());
                }
            }
        }
    }
    out
}

pub fn qs_within(root: &Element, selector: &str) -> Option<Element> {
    root.query_selector(selector).ok().flatten()
}

pub fn qsa_within(root: &Element, selector: &str) -> Vec<Element> {
    let list = root.query_selector_all(selector).ok();
    let mut out = Vec::new();
    if let Some(list) = list {
        for i in 0..list.length() {
            if let Some(node) = list.get(i) {
                if let Some(el) = node.dyn_ref::<Element>() {
                    out.push(el.clone());
                }
            }
        }
    }
    out
}

pub fn set_text(selector: &str, text: &str) {
    if let Some(el) = qs(selector) {
        set_text_el(&el, text);
    }
}

pub fn set_text_el(el: &Element, text: &str) {
    // Repeated renders (clock ticks, battery-saver bumps, screen switches)
    // touch the same nodes with identical strings; skipping those writes
    // avoids needless text-node replacement and layout invalidation.
    if el.text_content().as_deref() == Some(text) {
        return;
    }
    el.set_text_content(Some(text));
}

pub fn set_html(selector: &str, html: &str) {
    if let Some(el) = qs(selector) {
        set_html_el(&el, html);
    }
}

pub fn set_html_el(el: &Element, html: &str) {
    if el.inner_html() == html {
        return;
    }
    el.set_inner_html(html);
}

pub fn set_attr(selector: &str, name: &str, value: &str) {
    if let Some(el) = qs(selector) {
        let _ = el.set_attribute(name, value);
    }
}

pub fn set_attr_el(el: &Element, name: &str, value: &str) {
    let _ = el.set_attribute(name, value);
}

pub fn get_attr_el(el: &Element, name: &str) -> Option<String> {
    el.get_attribute(name)
}

pub fn set_hidden(selector: &str, hidden: bool) {
    if let Some(el) = qs(selector) {
        set_hidden_el(&el, hidden);
    }
}

pub fn set_hidden_el(el: &Element, hidden: bool) {
    if hidden {
        let _ = el.set_attribute("hidden", "");
    } else {
        let _ = el.remove_attribute("hidden");
    }
}

pub fn add_class(el: &Element, class: &str) {
    let _ = el.class_list().add_1(class);
}

pub fn remove_class(el: &Element, class: &str) {
    let _ = el.class_list().remove_1(class);
}

pub fn toggle_class(el: &Element, class: &str, on: bool) {
    let _ = el.class_list().toggle_with_force(class, on);
}

pub fn has_class(el: &Element, class: &str) -> bool {
    el.class_list().contains(class)
}

pub fn set_style(el: &Element, name: &str, value: &str) {
    if let Some(html) = el.dyn_ref::<HtmlElement>() {
        let _ = html.style().set_property(name, value);
    }
}

pub fn set_style_sel(selector: &str, name: &str, value: &str) {
    if let Some(el) = qs(selector) {
        set_style(&el, name, value);
    }
}

pub fn remove_style(el: &Element, name: &str) {
    if let Some(html) = el.dyn_ref::<HtmlElement>() {
        let _ = html.style().remove_property(name);
    }
}

pub fn html_escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

pub fn on(target: &EventTarget, event: &str, cb: impl FnMut(Event) + 'static) {
    let closure = Closure::wrap(Box::new(cb) as Box<dyn FnMut(Event)>);
    let _ = target.add_event_listener_with_callback(event, closure.as_ref().unchecked_ref());
    closure.forget();
}

pub fn on_element(el: &Element, event: &str, cb: impl FnMut(Event) + 'static) {
    on(el.as_ref(), event, cb);
}

pub fn on_window(event: &str, cb: impl FnMut(Event) + 'static) {
    on(window().as_ref(), event, cb);
}

pub fn on_document(event: &str, cb: impl FnMut(Event) + 'static) {
    on(document().as_ref(), event, cb);
}

pub fn input_value(selector: &str) -> String {
    qs(selector)
        .and_then(|el| el.dyn_into::<HtmlInputElement>().ok())
        .map(|input| input.value())
        .unwrap_or_default()
}

pub fn input_value_el(el: &Element) -> String {
    el.dyn_ref::<HtmlInputElement>()
        .map(|input| input.value())
        .unwrap_or_default()
}

pub fn set_input_value(selector: &str, value: &str) {
    if let Some(el) = qs(selector) {
        if let Some(input) = el.dyn_ref::<HtmlInputElement>() {
            input.set_value(value);
        }
    }
}

pub fn set_input_value_if_unfocused(selector: &str, value: &str) {
    if let Some(el) = qs(selector) {
        if document().active_element().as_ref() != Some(&el) {
            if let Some(input) = el.dyn_ref::<HtmlInputElement>() {
                input.set_value(value);
            }
        }
    }
}

pub fn set_input_value_if_unfocused_el(el: &Element, value: &str) {
    if document().active_element().as_ref() != Some(el) {
        if let Some(input) = el.dyn_ref::<HtmlInputElement>() {
            input.set_value(value);
        }
    }
}

pub fn focus(selector: &str) {
    if let Some(el) = qs(selector) {
        focus_el(&el);
    }
}

pub fn focus_el(el: &Element) {
    if let Some(html) = el.dyn_ref::<HtmlElement>() {
        let _ = html.focus();
    }
}

pub fn closest(el: &Element, selector: &str) -> Option<Element> {
    el.closest(selector).ok().flatten()
}

pub fn target_element(event: &Event) -> Option<Element> {
    event
        .target()
        .and_then(|t| t.dyn_into::<Element>().ok())
}

pub fn prevent(event: &Event) {
    event.prevent_default();
}

pub fn paint_range(input: &HtmlInputElement) {
    let min = input.min().parse::<f64>().unwrap_or(0.0);
    let max = input.max().parse::<f64>().unwrap_or(100.0);
    let value = input.value().parse::<f64>().unwrap_or(0.0);
    let percent = if (max - min).abs() < f64::EPSILON {
        0.0
    } else {
        ((value - min) / (max - min)) * 100.0
    };
    if let Some(html) = input.dyn_ref::<HtmlElement>() {
        let _ = html
            .style()
            .set_property("--p", &format!("{percent:.2}%"));
    }
}

pub fn paint_range_sel(selector: &str) {
    if let Some(el) = qs(selector) {
        if let Some(input) = el.dyn_ref::<HtmlInputElement>() {
            paint_range(input);
        }
    }
}

pub fn is_connected(el: &Element) -> bool {
    el.dyn_ref::<Node>().map(|node| node.is_connected()).unwrap_or(false)
}

/// Builds an inline mascot SVG for one of the contextual moods. Unknown moods
/// fall back to the neutral crescent so callers cannot point at a missing
/// symbol id.
pub fn mascot_svg(mood: &str, class: &str) -> String {
    let id = match mood {
        "sleepy" | "curious" | "happy" | "offline" => format!("mascot-{mood}"),
        _ => "mascot".to_string(),
    };
    format!(
        r##"<svg class="{}" viewBox="0 0 100 100" aria-hidden="true"><use href="#{}"></use></svg>"##,
        html_escape(class),
        id
    )
}
