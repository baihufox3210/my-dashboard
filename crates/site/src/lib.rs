mod forms;
mod fps;
mod here;
mod menu;
mod moon;
mod motion;
mod nav;
mod opening;
mod pages;
mod pictures;
mod player;
mod reading;
mod sky;
mod typing;

use baihu_dom::wasm_bindgen::{self, prelude::wasm_bindgen};
use baihu_dom::web_sys::{Event, MouseEvent};
use baihu_dom::{Ext, after, announce, body, document, explain_panics, find, find_all, make, on, root, spawn, window, within};

#[wasm_bindgen(start)]
fn start() {
    explain_panics();
    let wall = pictures::start();
    sky::start();
    forms::start();
    reading::start();
    menu::start();
    moon::start();
    motion::start();
    nav::start();
    pages::start();
    player::start();
    here::start();
    fps::start();
    on(&document(), "touchstart", |_: Event| ()).forever();
    for kind in ["resize", "load"] {
        on(&window(), kind, |_: Event| fit()).forever();
    }
    opened();
    spawn(async {
        opening::play(wall).await;
        typing::opened();
        later();
    });
}

pub fn reveal() {
    for hidden in find_all("[data-share][hidden], .player[hidden], .dock[hidden], .progress[hidden], .terminal[hidden]") {
        hidden.show(true);
    }
    pictures::wait();
    typing::wait();
    fit();
}

fn fit() {
    if let Some(menu) = find(":is(#menu,#tabs):popover-open").filter(|_| find(".menu").is_none_or(|button| button.client_height() == 0)) {
        let _ = menu.html().hide_popover();
    }
    let room = root().client_height() - find(".top").map_or(0, |bar| bar.client_height());
    for page in find_all("#main>[data-page]") {
        page.class("crowded", page.client_height() > room + 1);
    }
    pages::attend();
}

pub fn opened() {
    reveal();
    reading::opened();
    pages::opened();
    player::opened();
    here::opened();
    typing::opened();
    announce("opened");
    if find("[data-unlock], [data-panel], [data-certificate]").is_some() {
        fetch_eggs();
    }
}

fn later() {
    after(1_800, fetch_eggs).forever();
    on(&document(), "click", |event: MouseEvent| {
        if within(&event, ".terminal").is_some() {
            terminal();
        }
    })
    .forever();
}

fn terminal() {
    if let Some(menu) = find("#menu:popover-open") {
        let _ = menu.html().hide_popover();
    }
    announce("terminal");
    fetch_eggs();
}

fn fetch_eggs() {
    let Some(address) = body().attr("data-eggs") else { return };
    body().unset("data-eggs");
    let script = make("script", "");
    script.set("type", "module");
    script.set("src", &address);
    body().add(&script);
}
