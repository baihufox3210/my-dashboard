//! The picture behind the pages comes in once all of it is there, so nobody sees it load. The moon
//! in the menu is fetched after it, before somebody opens the menu.

use baihu_dom::wasm_bindgen::JsCast;
use baihu_dom::wasm_bindgen_futures::JsFuture;
use baihu_dom::web_sys::HtmlImageElement;
use baihu_dom::{Ext, find, spawn};

pub fn start() {
    spawn(async {
        if let Some(wall) = find(".wall") {
            if let Some(picture) = wall.one("img").and_then(|picture| picture.dyn_into::<HtmlImageElement>().ok()) {
                // This fails when the file is gone, and the page is fine without it.
                let _ = JsFuture::from(picture.decode()).await;
            }
            wall.class("there", true);
        }
        if find(".menu").is_some_and(|button| button.client_height() > 0)
            && let Some(moon) = find("#menu .moon")
        {
            moon.set("loading", "eager");
        }
    });
}
