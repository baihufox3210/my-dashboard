//! Small help for the other forms of the admin pages.

use crate::pictures;
use baihu_dom::wasm_bindgen::JsCast;
use baihu_dom::web_sys::{BeforeUnloadEvent, Element, Event, HtmlFormElement, SubmitEvent, css};
use baihu_dom::{Ext, How, Reply, document, find_all, listen, make, on, say, sleep, spawn, window, within};
use std::cell::Cell;
use std::rc::Rc;

pub fn start() {
    grow();
    for form in find_all("form[data-unsaved]") {
        warn(&form);
    }
    for list in find_all("[data-pairs]") {
        pairs(list);
    }
    wait_for_pictures();
}

/// Makes a text field as tall as its text, for browsers that cannot do it themselves.
pub fn fit(field: &Element) {
    if field.has_attribute("data-fits") {
        field.css("height", "auto");
        field.css("height", &format!("{}px", field.scroll_height()));
    }
}

fn grow() {
    if css::supports_with_value("field-sizing", "content").unwrap_or(false) {
        return;
    }
    for field in find_all(".editor .title,.editor .summary") {
        field.set("data-fits", "");
        fit(&field);
        on(&field.clone(), "input", move |_: Event| fit(&field)).forever();
    }
}

/// Asks before changes are lost. Says whether there are any.
pub fn warn(form: &Element) -> Rc<Cell<bool>> {
    let changed = Rc::new(Cell::new(false));
    for kind in ["input", "change"] {
        let changed = changed.clone();
        on(form, kind, move |event: Event| {
            // A switch only shows another part of the form.
            if within(&event, ".switch").is_none() {
                changed.set(true);
            }
        })
        .forever();
    }
    let sent = changed.clone();
    on(form, "submit", move |_: SubmitEvent| sent.set(false)).forever();
    let lost = changed.clone();
    on(&window(), "beforeunload", move |event: BeforeUnloadEvent| {
        if lost.get() {
            event.prevent_default();
        }
    })
    .forever();
    changed
}

/// Says why something was not saved.
pub fn explain(place: &Element, reply: &Result<Reply, String>) {
    match reply {
        Ok(reply) if reply.status == 401 => {
            place.say("登入過期了。");
            let link = make("a", "");
            link.set("href", "/login?next=/admin");
            link.set("target", "_blank");
            link.say("在新分頁登入");
            place.add(&link);
        }
        Ok(reply) => place.say(&reply.problem()),
        Err(problem) => place.say(problem),
    }
}

/// There is always one empty row left.
fn pairs(list: Element) {
    on(&list.clone(), "input", move |_: Event| {
        let Some(last) = list.all(".pair").pop() else { return };
        if last.all("input").iter().all(|field| field.value().is_empty()) {
            return;
        }
        if let Some(new) = last.clone_node_with_deep(true).ok().and_then(|new| new.dyn_into::<Element>().ok()) {
            for field in new.all("input") {
                field.unset("value");
                field.set_value("");
            }
            list.add(&new);
        }
    })
    .forever();
}

/// A form that is sent too early would go without its picture.
fn wait_for_pictures() {
    listen(&document(), "submit", How { capture: true, ..How::default() }, |event: SubmitEvent| {
        let Some(form) = within(&event, "form:not([data-editor])").and_then(|form| form.dyn_into::<HtmlFormElement>().ok()) else { return };
        if !pictures::busy() {
            return;
        }
        event.prevent_default();
        event.stop_propagation();
        say("圖片傳完就會送出。");
        let button = event.submitter();
        spawn(async move {
            while pictures::busy() {
                sleep(80).await;
            }
            let _ = form.request_submit_with_submitter(button.as_ref());
        });
    })
    .forever();
}
