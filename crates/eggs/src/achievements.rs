//! Keeps what this visitor has found, in their own browser only, and tells them when there is
//! something new.

use crate::certificate;
use crate::effects::{Effect, play};
use baihu_core::achievements::{ACHIEVEMENTS, Achievement, COMPLETE, required};
use baihu_core::astro::lit_path;
use baihu_dom::js_sys::{Array, Date, JSON, Object, Reflect};
use baihu_dom::wasm_bindgen::{JsCast, JsValue};
use baihu_dom::web_sys::{Element, MouseEvent};
use baihu_dom::{Ext, Store, after, body, from_html, make, member, on, parse};
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;

const FOUND: &str = "achievements";
const PROGRESS: &str = "achievement-progress";

thread_local! {
    static SHOWN: RefCell<Option<Element>> = const { RefCell::new(None) };
    static WAITING: RefCell<VecDeque<&'static Achievement>> = RefCell::default();
    static BUSY: Cell<bool> = const { Cell::new(false) };
    /// For browsers that keep nothing, so that they do not celebrate the same thing all the time.
    static KNOWN: RefCell<Vec<&'static str>> = RefCell::default();
}

pub fn start() {
    let corner = make("div", "finds-place");
    let place = make("div", "");
    place.set("role", "status");
    corner.add(&place);
    body().add(&corner);
    SHOWN.set(Some(place));
}

fn read(key: &str) -> JsValue {
    let value = Store::Local.get(key).map(|text| parse(&text)).unwrap_or_default();
    if value.is_object() && !Array::is_array(&value) { value } else { Object::new().into() }
}

fn write(key: &str, value: &JsValue) {
    if let Ok(text) = JSON::stringify(value) {
        Store::Local.set(key, &String::from(text));
    }
}

pub fn found() -> Vec<&'static Achievement> {
    let found = read(FOUND);
    ACHIEVEMENTS.iter().filter(|one| member(&found, one.id).is_truthy()).collect()
}

/// How many of those the certificate asks for have been found, and how many there are.
pub fn on_the_way() -> (usize, usize) {
    let found = read(FOUND);
    (required().filter(|one| member(&found, one.id).is_truthy()).count(), required().count())
}

pub fn unlock(id: &str) {
    let Some(new) = ACHIEVEMENTS.iter().find(|one| one.id == id) else { return };
    let found = read(FOUND);
    if member(&found, id).is_truthy() || KNOWN.with_borrow(|known| known.contains(&new.id)) {
        return;
    }
    let _ = Reflect::set(&found, &id.into(), &Date::new_0().to_iso_string());
    write(FOUND, &found);
    KNOWN.with_borrow_mut(|known| known.push(new.id));
    WAITING.with_borrow_mut(|waiting| waiting.push_back(new));
    show_next();
    certificate::show();
    if id != COMPLETE && required().all(|one| member(&found, one.id).is_truthy()) {
        unlock(COMPLETE);
        celebrate();
    }
}

/// Adds `value` to a named list, and unlocks `id` when `target` different ones are in it.
pub fn progress(name: &str, value: &str, target: u32, id: &str) {
    let all = read(PROGRESS);
    let values: Array = member(&all, name).dyn_into().unwrap_or_default();
    if !values.includes(&value.into(), 0) {
        values.push(&value.into());
        let _ = Reflect::set(&all, &name.into(), &values);
        write(PROGRESS, &all);
    }
    if values.length() >= target {
        unlock(id);
    }
}

/// One at a time. The moon beside them gets fuller with everything that is found.
fn show_next() {
    if BUSY.get() {
        return;
    }
    let Some(one) = WAITING.with_borrow_mut(VecDeque::pop_front) else { return };
    let (count, all) = (found().len().max(1), ACHIEVEMENTS.len());
    let card = from_html(&format!(
        r#"<div class="found"><svg class="moon-glyph" viewBox="-8 -8 16 16" aria-hidden="true"><circle r="7"/><path d="{}"/></svg>
<p><b>{} {}</b><span>{}</span></p><small>{count}／{all}</small></div>"#,
        lit_path(count as f64 / all as f64 / 2.0, 7.0),
        one.emoji,
        one.title,
        one.how,
    ));
    let (Some(card), Some(place)) = (card, SHOWN.with_borrow(Clone::clone)) else { return };
    BUSY.set(true);
    place.add(&card);
    after(3_600, move || {
        card.class("gone", true);
        after(260, move || {
            card.remove();
            BUSY.set(false);
            show_next();
        })
        .forever();
    })
    .forever();
}

fn celebrate() {
    play(Effect::Fireworks);
    let banner = from_html(
        r#"<div class="complete" role="status"><b lang="ja">全実績解除</b><p>月亮圓了，你找到了這個網站的所有彩蛋。</p><p class="links"><a href="/certificate">領取證書</a><button type="button">稍後</button></p></div>"#,
    );
    if let (Some(banner), Some(corner)) = (banner, SHOWN.with_borrow(|place| place.as_ref().and_then(|place| place.parent_element()))) {
        corner.add(&banner);
        let gone = banner.clone();
        on(&banner, "click", move |event: MouseEvent| {
            if baihu_dom::within(&event, "a,button").is_some() {
                gone.remove();
            }
        })
        .forever();
    }
}
