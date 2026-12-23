//! What happens when nobody is looking: the title of a hidden tab, and a screensaver.

use crate::achievements::unlock;
use crate::effects::{Effect, play};
use baihu_core::sky::Sky;
use baihu_dom::web_sys::{Element, Event, VisibilityState};
use baihu_dom::{
    Ext, How, after, body, calm, computed, document, every, find, frames, from_html, listen, now, on, random, root, typing, window,
};
use std::cell::{Cell, RefCell};

const AWAY: &str = "🦊 你去哪了？快回來～";
const BACK: &str = "🦊 歡迎回來！";
/// Reading an article takes a while without touching anything.
const PATIENCE: i64 = 90_000;
const PATIENCE_WHILE_READING: i64 = 300_000;
/// Hitting both walls within this many pixels counts as the corner.
const CORNER: f64 = 6.0;

thread_local! {
    static TITLE: RefCell<String> = RefCell::default();
    static TOUCHED: Cell<i64> = const { Cell::new(0) };
    static SCREEN: RefCell<Option<Element>> = const { RefCell::new(None) };
}

pub fn start() {
    on(&document(), "visibilitychange", |_: Event| {
        let page = document();
        if page.visibility_state() == VisibilityState::Hidden {
            let title = page.title();
            if title != AWAY && title != BACK {
                TITLE.set(title);
            }
            page.set_title(AWAY);
        } else if page.title() == AWAY {
            page.set_title(BACK);
            after(2_000, || {
                if document().title() == BACK {
                    document().set_title(&TITLE.with_borrow(String::clone));
                }
            })
            .forever();
        }
        wake();
    })
    .forever();
    for kind in ["pointermove", "pointerdown", "keydown", "scroll", "touchstart", "wheel"] {
        listen(&window(), kind, How { capture: true, active: false }, |_: Event| wake()).forever();
    }
    wake();
    every(1_000, || {
        let patience = if find("article.reading").is_some() { PATIENCE_WHILE_READING } else { PATIENCE };
        let busy = document().visibility_state() == VisibilityState::Hidden || typing() || find("dialog[open]").is_some();
        if now() - TOUCHED.get() > patience && !busy && !calm() && SCREEN.with_borrow(Option::is_none) {
            sleep();
        }
    })
    .forever();
}

fn wake() {
    TOUCHED.set(now());
    if let Some(screen) = SCREEN.take() {
        screen.remove();
    }
}

/// The logo of a DVD player. Instead of its own colour it changes the sky at every wall.
fn sleep() {
    let Some(screen) = from_html(r#"<div class="egg saver" aria-hidden="true"><div class="disc"><b>baihu</b><i>VIDEO</i></div></div>"#)
    else {
        return;
    };
    let Some(disc) = screen.one(".disc") else { return };
    let mut sky = root().attr("data-sky").and_then(|key| Sky::ALL.iter().position(|sky| sky.key() == key)).unwrap_or(0);
    screen.set("data-choice", &root().attr("data-choice").unwrap_or_default());
    screen.set("data-sky", Sky::ALL[sky].key());
    body().add(&screen);
    SCREEN.set(Some(screen.clone()));

    let mut at = [random(500) as f64, random(300) as f64];
    let mut speed = [132.0, 108.0];
    let mut last = None;
    frames(move |time| {
        if !screen.is_connected() {
            return false;
        }
        let passed = (time - last.unwrap_or(time)).clamp(0.0, 50.0) / 1_000.0;
        last = Some(time);
        let room = [
            f64::from(screen.client_width() - disc.client_width()).max(1.0),
            f64::from(screen.client_height() - disc.client_height()).max(1.0),
        ];
        let mut hits = 0;
        for side in 0..2 {
            at[side] += speed[side] * passed;
            if at[side] <= 0.0 || at[side] >= room[side] {
                speed[side] = if at[side] <= 0.0 { speed[side].abs() } else { -speed[side].abs() };
                at[side] = at[side].clamp(0.0, room[side]);
                hits += 1;
            }
        }
        if hits > 0 {
            // Over a dark picture some of the skies look the same.
            let before = computed(&screen, "--sky");
            for _ in Sky::ALL {
                sky = (sky + 1) % Sky::ALL.len();
                screen.set("data-sky", Sky::ALL[sky].key());
                if computed(&screen, "--sky") != before {
                    break;
                }
            }
            if (0..2).all(|side| at[side] < CORNER || at[side] > room[side] - CORNER) {
                unlock("dvd-corner");
                play(Effect::Fireworks);
            }
        }
        disc.css("translate", &format!("{:.1}px {:.1}px", at[0], at[1]));
        true
    });
}
