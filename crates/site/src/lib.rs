//! What the public pages do in the browser. Every page works without this; with it, links open
//! in place, so music keeps playing and the moon travels from page to page.

mod forms;
mod here;
mod nav;
mod player;
mod reading;
mod sky;

use baihu_dom::wasm_bindgen::{self, prelude::wasm_bindgen};
use baihu_dom::web_sys::MouseEvent;
use baihu_dom::{Ext, after, announce, body, document, explain_panics, find, find_all, make, on, within};

#[wasm_bindgen(start)]
fn start() {
    explain_panics();
    sky::start();
    forms::start();
    reading::start();
    nav::start();
    player::start();
    here::start();
    opened();
    later();
}

/// Runs for every page, whether it was loaded or opened in place.
pub fn opened() {
    for hidden in find_all("[data-share][hidden], [data-play][hidden], .progress[hidden], .terminal[hidden]") {
        hidden.show(true);
    }
    reading::opened();
    forms::opened();
    player::opened();
    here::opened();
}

/// The easter eggs are only for people who stay, so they are fetched when the page is quiet, or
/// when someone wants the terminal, which is one of them.
fn later() {
    after(1_800, fetch_eggs).forever();
    on(&document(), "click", |event: MouseEvent| {
        if within(&event, ".terminal").is_some() {
            announce("terminal");
            fetch_eggs();
        }
    })
    .forever();
}

fn fetch_eggs() {
    let Some(address) = body().attr("data-eggs") else { return };
    body().unset("data-eggs");
    let script = make("script", "");
    script.set("type", "module");
    script.set("src", &address);
    body().add(&script);
}

/// Says something short to people who cannot see the page, and shows it at the bottom to
/// everyone else for a moment.
pub fn say(text: &str) {
    let line = find("#said").unwrap_or_else(|| {
        let line = make("p", "said");
        line.set_id("said");
        line.set("role", "status");
        body().add(&line);
        line
    });
    line.say(text);
    line.class("on", true);
    after(2_600, move || line.class("on", false)).forever();
}
