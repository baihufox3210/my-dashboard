//! What the public pages do in the browser. Every page works without this; with it, links open
//! in place, so music keeps playing and the moon travels from page to page.

mod first;
mod forms;
mod here;
mod nav;
mod player;
mod reading;
mod sky;

use baihu_dom::wasm_bindgen::{self, prelude::wasm_bindgen};
use baihu_dom::web_sys::{Event, MouseEvent};
use baihu_dom::{Ext, after, announce, body, document, explain_panics, find, find_all, make, on, root, window, within};

#[wasm_bindgen(start)]
fn start() {
    explain_panics();
    sky::start();
    forms::start();
    reading::start();
    nav::start();
    first::start();
    player::start();
    here::start();
    // The letters of the titles may arrive after this program.
    for kind in ["resize", "load"] {
        on(&window(), kind, |_: Event| fit()).forever();
    }
    opened();
    later();
}

/// Shows what is hidden from people without this program.
pub fn reveal() {
    for hidden in find_all("[data-share][hidden], .player[hidden], .progress[hidden], .terminal[hidden]") {
        hidden.show(true);
    }
    fit();
}

/// Finds out whether everything has its place without scrolling: on phones what is on the first
/// page, on wide screens the music under the rest of the plane on the right.
fn fit() {
    let page = root();
    page.class("crowded", false);
    let arrow = find(".down").filter(|arrow| arrow.client_height() > 0);
    let crowded = if let (Some(arrow), Some(last)) = (arrow, find("#main>.person>:last-child")) {
        last.html().offset_top() + last.html().offset_height() > arrow.html().offset_top()
    } else {
        find("#main>.more:has(>.dock)").is_some_and(|plane| plane.scroll_height() > plane.client_height())
    };
    page.class("crowded", crowded);
}

/// Runs for every page, whether it was loaded or opened in place.
pub fn opened() {
    reveal();
    reading::opened();
    forms::opened();
    first::opened();
    here::opened();
    announce("opened");
    if find("[data-unlock], [data-panel], [data-certificate]").is_some() {
        fetch_eggs();
    }
}

/// The easter eggs are only for people who stay, so they are fetched when the page is quiet, or
/// as soon as someone wants the terminal, which is one of them.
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
