//! Keeps the sky and the sentence about it up to date.

use crate::motion::transition;
use baihu_core::sky::{Sky, moon_day, tonight};
use baihu_dom::js_sys::Reflect;
use baihu_dom::wasm_bindgen::JsCast;
use baihu_dom::wasm_bindgen_futures::JsFuture;
use baihu_dom::web_sys::{Document, Event, HtmlElement, SubmitEvent};
use baihu_dom::{Ext, body, computed, document, every, find, find_all, make, now, on, root, spawn, window, within};
use std::cell::Cell;

const YEAR: i64 = 31_536_000;

thread_local! {
    /// The sky the page has, or is about to have, and the one that was chosen. The colours go by both.
    static SHOWN: Cell<[Option<Sky>; 2]> = const { Cell::new([None; 2]) };
}

pub fn start() {
    SHOWN.set(["data-sky", "data-choice"].map(|name| Sky::from_key(&root().attr(name)?)));
    every(20_000, refresh).forever();
    // A tab that was asleep can be hours behind.
    on(&document(), "visibilitychange", |_: Event| refresh()).forever();
    on(&document(), "submit", |event: SubmitEvent| {
        if within(&event, "form.sky").is_none() {
            return;
        }
        event.prevent_default();
        let chosen = event.submitter().and_then(|button: HtmlElement| button.attr("value")).unwrap_or_default();
        choose(&chosen);
    })
    .forever();
}

pub fn choose(choice: &str) {
    let chosen = Sky::from_key(choice);
    let (value, seconds) = chosen.map_or(("auto", 0), |sky| (sky.key(), YEAR));
    let secure = if window().location().protocol().is_ok_and(|protocol| protocol == "https:") { "; Secure" } else { "" };
    set_cookie(&document(), &format!("sky={value}; Path=/; SameSite=Lax; Max-Age={seconds}{secure}"));
    for button in find_all("form.sky button") {
        button.set("aria-pressed", if button.attr("value").as_deref() == Some(value) { "true" } else { "false" });
    }
    show(chosen);
}

/// The next choice, for a switch with only one button. The first is one that looks different from
/// what the time of day gives, so that it can be seen to do something. Returns what it is called.
pub fn turn() -> &'static str {
    const DAY: (&str, &str) = ("day", "昼");
    const NIGHT: (&str, &str) = ("night", "夜");
    let (first, second) = if Sky::at(now()) == Sky::Day { (NIGHT, DAY) } else { (DAY, NIGHT) };
    let (key, word) = match SHOWN.get()[1].map(Sky::key) {
        None => first,
        Some(chosen) if chosen == first.0 => second,
        Some(_) => ("auto", "自動"),
    };
    choose(key);
    word
}

fn set_cookie(document: &Document, cookie: &str) {
    let _ = Reflect::set(document.unchecked_ref(), &"cookie".into(), &cookie.into());
}

fn refresh() {
    if let (Some(moon), Some(day)) = (find("[data-tonight]"), find("[data-moon-day]")) {
        moon.set("title", &tonight(now()));
        day.say(&moon_day(now()));
    }
    show(SHOWN.get()[1]);
}

fn show(chosen: Option<Sky>) {
    let sky = chosen.unwrap_or_else(|| Sky::at(now()));
    let next = [Some(sky), chosen];
    if SHOWN.replace(next) == next {
        return;
    }
    let page = root();
    page.class("turning", true);
    spawn(async move {
        let turned = transition(move || {
            // Together, because one without the other has colours that belong to neither of the skies.
            root().set("data-sky", sky.key());
            root().set("data-choice", chosen.map_or("auto", Sky::key));
            frame(sky);
        });
        if let Some(over) = turned.await {
            let _ = JsFuture::from(over).await;
        }
        // Unless the next one has begun already.
        if SHOWN.get() == next {
            page.class("turning", false);
        }
    });
}

/// Gives the bars of the browser the colour of the bar at the top.
fn frame(sky: Sky) {
    let probe = make("i", "");
    probe.set("data-sky", sky.key());
    probe.set("data-choice", &root().attr("data-choice").unwrap_or_default());
    probe.show(false);
    body().add(&probe);
    let colour = computed(&probe, "--pale");
    probe.remove();
    for meta in find_all("meta[name=theme-color]:not([data-opening])") {
        meta.set("content", &colour);
    }
}
