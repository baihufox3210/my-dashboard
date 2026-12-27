//! Articles: the moon that fills up while reading, the place in the table of contents, hidden
//! text and links to share.

use baihu_core::astro::lit_path;
use baihu_dom::js_sys::Function;
use baihu_dom::wasm_bindgen::JsCast;
use baihu_dom::wasm_bindgen_futures::JsFuture;
use baihu_dom::web_sys::{Element, Event, HtmlTextAreaElement, KeyboardEvent, MouseEvent};
use baihu_dom::{Ext, after, announce, body, document, find, find_all, frames, make, member, on, random_code, say, spawn, window, within};
use std::cell::Cell;

thread_local! {
    static WAITING: Cell<bool> = const { Cell::new(false) };
    static FINISHED: Cell<bool> = const { Cell::new(false) };
    /// How full the moon is, in steps that can just be seen.
    static SHOWN: Cell<f64> = const { Cell::new(0.0) };
}

const STEPS: f64 = 200.0;

pub fn start() {
    for kind in ["scroll", "resize"] {
        on(&window(), kind, |_: Event| {
            if !WAITING.replace(true) {
                frames(|_| {
                    WAITING.set(false);
                    follow();
                    false
                });
            }
        })
        .forever();
    }
    on(&document(), "click", |event: MouseEvent| {
        if let Some(spoiler) = within(&event, ".spoiler") {
            uncover(&spoiler);
        } else if let Some(button) = within(&event, "[data-share]") {
            share(button);
        }
    })
    .forever();
    on(&document(), "keydown", |event: KeyboardEvent| {
        if matches!(event.key().as_str(), "Enter" | " ")
            && let Some(spoiler) = within(&event, ".spoiler")
        {
            event.prevent_default();
            uncover(&spoiler);
        }
    })
    .forever();
}

pub fn opened() {
    FINISHED.set(false);
    SHOWN.set(-1.0);
    follow();
}

/// A covered link is not followed by the click that uncovers it.
fn uncover(spoiler: &Element) {
    if spoiler.attr("aria-expanded").as_deref() == Some("true") {
        return;
    }
    spoiler.set("aria-expanded", "true");
    for name in ["role", "tabindex", "aria-label"] {
        spoiler.unset(name);
    }
}

fn follow() {
    let Some(text) = find("article.reading:not(.collection) .prose") else { return };
    let height = window().inner_height().ok().and_then(|height| height.as_f64()).unwrap_or(800.0);
    let place = text.get_bounding_client_rect();
    // Full when the end of the text comes into view, not when it leaves the top.
    let read = ((height * 0.3 - place.top()) / (place.height() - height * 0.6).max(1.0)).clamp(0.0, 1.0);
    let step = (read * STEPS).round();
    if SHOWN.replace(step) != step
        && let Some(moon) = find(".progress path")
    {
        moon.set("d", &lit_path(step / STEPS / 2.0, 7.0));
    }
    if read >= 1.0 && !FINISHED.replace(true) {
        announce("read");
    }
    let mut current = None;
    for heading in text.all(":is(h2,h3,h4,h5,h6)[id]") {
        if heading.get_bounding_client_rect().top() > height * 0.3 {
            break;
        }
        current = Some(format!("#{}", heading.id()));
    }
    for link in find_all(".toc a") {
        let here = link.attr("href") == current;
        if here != link.has_attribute("aria-current") {
            if here { link.set("aria-current", "true") } else { link.unset("aria-current") }
        }
    }
}

/// Every copied link is a new address, so chat apps cannot answer with a preview they kept.
fn share(button: Element) {
    let address =
        format!("{}{}{}", window().location().origin().unwrap_or_default(), button.attr("data-share").unwrap_or_default(), random_code(3));
    spawn(async move {
        if copy(&address).await {
            let before = button.words();
            if before != "已複製連結" {
                button.say("已複製連結");
                after(2_000, move || button.say(&before)).forever();
            }
        } else {
            say(&address);
        }
    });
}

pub async fn copy(text: &str) -> bool {
    let window = window();
    if window.is_secure_context() && JsFuture::from(window.navigator().clipboard().write_text(text)).await.is_ok() {
        return true;
    }
    let before = document().active_element();
    let field = make("textarea", "quiet");
    field.set_value(text);
    body().add(&field);
    field.unchecked_ref::<HtmlTextAreaElement>().select();
    let done = member(&document(), "execCommand")
        .dyn_into::<Function>()
        .ok()
        .and_then(|command| command.call1(&document(), &"copy".into()).ok())
        .and_then(|done| done.as_bool());
    field.remove();
    if let Some(before) = before {
        Ext::focus(&before);
    }
    done.unwrap_or(false)
}
