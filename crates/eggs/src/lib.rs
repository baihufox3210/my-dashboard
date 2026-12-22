//! Easter eggs: everything that is only here for fun. Fetched after a page has been open for a
//! moment, so nobody waits for them.

mod achievements;
mod adventure;
mod certificate;
mod console;
mod effects;
mod fountain;
mod idle;
mod keys;
mod life;
mod panel;
mod pixels;
mod runner;
mod shell;
mod snake;
mod terminal;
mod typer;
mod zerg;

use achievements::{progress, unlock};
use baihu_core::astro::{illumination, moon_phase};
use baihu_core::lunar::lunar_date;
use baihu_core::sky::Sky;
use baihu_core::time::taipei;
use baihu_dom::js_sys::Date;
use baihu_dom::wasm_bindgen::{self, prelude::wasm_bindgen};
use baihu_dom::web_sys::Event;
use baihu_dom::{Ext, Store, after, announced, calm, document, explain_panics, find, make, now, on, window};
use effects::{Effect, play};

#[wasm_bindgen(start)]
fn start() {
    explain_panics();
    let style = make("style", "");
    style.say(include_str!("eggs.css"));
    if let Some(head) = find("head") {
        head.add(&style);
    }
    achievements::start();
    keys::start();
    idle::start();
    effects::start();
    adventure::start();
    on(&document(), "baihu", |_: Event| hear()).forever();
    hear();
}

/// The pages say what happened; see `baihu_dom::announce`.
fn hear() {
    for what in announced() {
        match what.as_str() {
            "opened" => opened(),
            "terminal" => terminal::open(),
            "read" => read(),
            other => unlock(other),
        }
    }
}

/// Runs for every page, whether it was loaded or opened in place.
fn opened() {
    let path = window().location().pathname().unwrap_or_default();
    let page = match path.as_str() {
        "/" => "home",
        path => path.trim_start_matches('/'),
    };
    if matches!(page, "home" | "about" | "projects" | "blog" | "friends") {
        progress("pages", page, 5, "explorer");
    }
    if let Some(trap) = find("[data-unlock]").and_then(|place| place.attr("data-unlock")) {
        unlock(&trap);
    }
    unlock("first-visit");
    if Date::new_0().get_hours() < 5 {
        unlock("night-owl");
    }
    if Sky::at(now()) == Sky::Night && illumination(moon_phase(now())) > 0.985 {
        unlock("full-moon");
    }
    if page == "home" {
        season();
    }
    panel::opened();
    certificate::show();
}

fn read() {
    unlock("reader");
    if let Some(article) = find("form.reactions").and_then(|form| form.attr("action"))
        && let Some(id) = article.rsplit('/').next()
    {
        progress("articles", id, 3, "bookworm");
    }
}

/// Once per visit, on the front page.
fn season() {
    let (today, moon) = (taipei(now()), lunar_date(now()));
    let (name, effect) = if moon.month == 1 && moon.day <= 15 && !moon.leap {
        ("newyear", Effect::NewYear)
    } else if today.month == 12 && today.day <= 25 && !calm() {
        ("padoru", Effect::Padoru)
    } else {
        return;
    };
    let key = format!("seasonal-{name}");
    if Store::Session.get(&key).is_none() {
        after(2_500, move || {
            if window().location().pathname().is_ok_and(|path| path == "/") && Store::Session.get(&key).is_none() {
                Store::Session.set(&key, "1");
                play(effect);
            }
        })
        .forever();
    }
}
