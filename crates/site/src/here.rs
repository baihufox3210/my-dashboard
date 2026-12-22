//! Tells the server that a page was opened, and now and then that it still is.

use baihu_dom::web_sys::{Event, VisibilityState};
use baihu_dom::{Body, Ext, Store, document, every, fetch, find_all, member, now, on, parse, random_code, spawn, window};
use std::cell::Cell;

const BETWEEN: i64 = 30_000;

thread_local! {
    static LAST: Cell<i64> = const { Cell::new(0) };
    static FIRST: Cell<bool> = const { Cell::new(true) };
}

pub fn start() {
    every(BETWEEN as i32, still_here).forever();
    on(&document(), "visibilitychange", |_: Event| {
        if now() - LAST.get() >= BETWEEN {
            still_here();
        }
    })
    .forever();
}

/// Counts as one view of the page.
pub fn opened() {
    let location = window().location();
    let path = location.pathname().unwrap_or_default();
    let from = if FIRST.replace(false) { came_from(&location.host().unwrap_or_default()) } else { String::new() };
    send(format!(r#"{{"session":"{}","opened":"{}","from":"{from}"}}"#, session(), path.replace(['"', '\\'], "")));
}

fn still_here() {
    if document().visibility_state() == VisibilityState::Visible {
        send(format!(r#"{{"session":"{}"}}"#, session()));
    }
}

/// Host name of the site with the link that brought the visitor here.
fn came_from(own: &str) -> String {
    let referrer = document().referrer();
    let host = referrer.split("://").nth(1).unwrap_or_default().split(['/', '?', '#']).next().unwrap_or_default();
    if host == own || !host.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-')) {
        String::new()
    } else {
        host.to_owned()
    }
}

/// One tab, for as long as it is open.
fn session() -> String {
    Store::Session.get("tab").filter(|id| id.len() == 24).unwrap_or_else(|| {
        let id = random_code(24);
        Store::Session.set("tab", &id);
        id
    })
}

fn send(body: String) {
    LAST.set(now());
    spawn(async move {
        let Ok(reply) = fetch("POST", "/api/here", "application/json", Body::Json(body)).await else { return };
        if !reply.ok {
            return;
        }
        let numbers = parse(&reply.text);
        for name in ["online", "today", "total"] {
            let Some(number) = member(&numbers, name).as_f64() else { continue };
            for place in find_all(&format!("[data-{name}]")) {
                place.say(&baihu_core::text::thousands(number as i64));
            }
        }
    });
}
