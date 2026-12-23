//! Nobody sees a picture load: it comes in once all of it is there.

use crate::opening;
use baihu_dom::js_sys::Promise;
use baihu_dom::wasm_bindgen::{JsCast, JsValue};
use baihu_dom::wasm_bindgen_futures::{JsFuture, future_to_promise};
use baihu_dom::web_sys::{Event, HtmlImageElement};
use baihu_dom::{Ext, How, document, find, find_all, listen, now, within};
use std::cell::Cell;

/// Milliseconds. What is here sooner than this, most likely because it was kept, is just there.
const SOON: i64 = 120;

thread_local! {
    static SINCE: Cell<i64> = const { Cell::new(0) };
}

/// Returns the moment when the picture behind the pages can be shown.
pub fn start() -> Promise {
    // These events do not rise from a picture to the page, but they do come down to it.
    let first = How { capture: true, ..How::default() };
    for kind in ["load", "error"] {
        listen(&document(), kind, first, |event: Event| {
            if let Some(picture) = within(&event, "img.coming") {
                picture.class("coming", false);
                picture.class("came", now() - SINCE.get() > SOON && !opening::covers());
            }
        })
        .forever();
    }
    future_to_promise(async {
        if let Some(wall) = find(".wall") {
            if let Some(picture) = wall.one("img").and_then(|picture| picture.dyn_into::<HtmlImageElement>().ok()) {
                // This fails when the file is gone, and the page is fine without it.
                let _ = JsFuture::from(picture.decode()).await;
            }
            wall.class("unseen", opening::covers());
            wall.class("there", true);
        }
        // The moon in the menu comes after it, before somebody opens the menu.
        if find(".menu").is_some_and(|button| button.client_height() > 0)
            && let Some(moon) = find("#menu .moon")
        {
            moon.set("loading", "eager");
        }
        Ok(JsValue::UNDEFINED)
    })
}

/// Hides the pictures of a new page that are still on their way.
pub fn wait() {
    SINCE.set(now());
    for picture in find_all(":is(.cover,.avatar,.prose) img") {
        if !picture.unchecked_ref::<HtmlImageElement>().complete() {
            picture.class("coming", true);
        }
    }
}
