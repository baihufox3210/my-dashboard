//! Forms that are answered without leaving the page, and the portrait that talks.

use crate::nav;
use baihu_core::limits::REACTIONS;
use baihu_core::text::thousands;
use baihu_dom::wasm_bindgen::JsCast;
use baihu_dom::web_sys::{Element, HtmlFormElement, InputEvent, MouseEvent, SubmitEvent};
use baihu_dom::{
    Ext, Store, Timer, after, announce, document, find, from_html, make, member, now, on, parse, pick, say, spawn, submit, window, within,
};
use std::cell::{Cell, RefCell};

thread_local! {
    static TYPED: RefCell<Option<Timer>> = const { RefCell::new(None) };
    /// How often the portrait was clicked in a row, and when it was last.
    static CLICKS: Cell<(u32, i64)> = const { Cell::new((0, 0)) };
    static BUBBLE: RefCell<Option<Timer>> = const { RefCell::new(None) };
}

pub fn start() {
    on(&document(), "submit", |event: SubmitEvent| {
        let Some(form) = within(&event, "form").and_then(|form| form.dyn_into::<HtmlFormElement>().ok()) else { return };
        if form.has_class("reactions") {
            event.prevent_default();
            let kind = event.submitter().and_then(|button| button.attr("value")).unwrap_or_default();
            spawn(react(form, kind));
        } else if form.has_attribute("data-guestbook") {
            event.prevent_default();
            spawn(send(form));
        }
    })
    .forever();
    on(&document(), "input", |event: InputEvent| {
        let Some(form) = within(&event, "form[role=search]").and_then(|form| form.dyn_into::<HtmlFormElement>().ok()) else { return };
        if event.is_composing() {
            return;
        }
        TYPED.set(Some(after(260, move || nav::refresh_search(&form))));
    })
    .forever();
    on(&document(), "click", |event: MouseEvent| {
        if let Some(portrait) = within(&event, ".portrait") {
            talk(&portrait);
        }
    })
    .forever();
}

pub fn opened() {
    if let Some(name) = find("[data-guestbook] [name=name]")
        && name.value().is_empty()
        && let Some(known) = Store::Local.get("guestbook-name")
    {
        name.set_value(&known);
    }
}

async fn react(form: HtmlFormElement, kind: String) {
    let reply = match submit(&form, Some(("kind", &kind))).await {
        Ok(reply) if reply.ok => reply,
        Ok(reply) => return say(&reply.problem()),
        Err(problem) => return say(&problem),
    };
    let answer = parse(&reply.text);
    for (index, (id, _, label)) in REACTIONS.iter().enumerate() {
        let Some(button) = form.one(&format!("button[value={id}]")) else { continue };
        let at = index.to_string();
        let count = member(&member(&answer, "counts"), &at).as_f64().unwrap_or_default() as i64;
        let mine = member(&member(&answer, "mine"), &at).as_bool() == Some(true);
        button.set("aria-pressed", if mine { "true" } else { "false" });
        button.set("aria-label", &format!("{label}，{count} 個"));
        if let Some(number) = button.one("b") {
            number.say(&if count > 0 { thousands(count) } else { String::new() });
        }
        if *id == kind && mine {
            button.class("just-now", true);
            after(500, move || button.class("just-now", false)).forever();
            announce("reaction");
        }
    }
}

async fn send(form: HtmlFormElement) {
    let button = form.one("button.button");
    let busy = |on: bool| {
        if let Some(button) = &button {
            if on { button.set("disabled", "") } else { button.unset("disabled") }
        }
    };
    let place = |selector: &str, text: &str| {
        if let Some(place) = form.one(selector) {
            place.say(text);
        }
    };
    busy(true);
    let reply = submit(&form, None).await;
    busy(false);
    place(".sent", "");
    let reply = match reply {
        Ok(reply) if reply.ok => reply,
        Ok(reply) => return place(".problem", &reply.problem()),
        Err(problem) => return place(".problem", &problem),
    };
    place(".problem", "");
    place(".sent", "謝謝你的留言！");
    if let Some(name) = form.one("[name=name]") {
        Store::Local.set("guestbook-name", &name.value());
    }
    if let Some(message) = form.one("[name=message]") {
        message.set_value("");
    }
    announce("guestbook");
    if !form.is_connected() {
        return;
    }
    if let (Some(list), Some(new)) = (find("[data-entries]"), from_html(&reply.text)) {
        if !list.has_attribute("data-first-page") {
            let _ = window().location().assign("/guestbook?sent=1");
            return;
        }
        if let Some(empty) = list.one(".empty") {
            empty.remove();
        }
        new.class("new", true);
        let _ = list.prepend_with_node_1(&new);
        if let Some(thread) = list.parent_element() {
            thread.set_scroll_top(0);
        }
    }
}

fn talk(portrait: &Element) {
    let lines = portrait.attr("data-messages").map(|lines| parse(&lines)).unwrap_or_default();
    let lines: Vec<String> =
        (0..50).map_while(|index: u32| member(&lines, &index.to_string()).as_string()).filter(|line| !line.trim().is_empty()).collect();
    let line = if lines.is_empty() { "(๑•̀ㅂ•́)و✧" } else { pick(&lines) };
    let bubble = portrait.one(".bubble").unwrap_or_else(|| {
        let bubble = make("span", "bubble");
        bubble.set("role", "status");
        portrait.add(&bubble);
        bubble
    });
    bubble.say(line);
    bubble.class("on", true);
    BUBBLE.set(Some(after(3_200, move || bubble.class("on", false))));

    let (count, last) = CLICKS.get();
    let count = if now() - last < 2_500 { count + 1 } else { 1 };
    CLICKS.set((count, now()));
    if count == 10 {
        announce("avatar-fan");
    }
}
