//! On phones the front page and the introduction begin with a page that fills the screen. One
//! swipe, or the arrow at its foot, brings the next page up over it; another takes it down again.
//! The page follows the finger and settles by itself when the finger lets go.

use baihu_dom::web_sys::{Event, MouseEvent, TouchEvent};
use baihu_dom::{Ext, How, Listener, Timer, after, calm, document, find, frames, listen, on, root, window, within};
use std::cell::{Cell, RefCell};

/// Milliseconds to come to rest right here, and to cross the whole screen.
const SHORT: f64 = 420.0;
const LONG: f64 = 1_000.0;
/// A scroll that ends between the two pages goes on after resting for this long.
const REST: i32 = 140;
/// Fingers are never quite still.
const STILL: f64 = 4.0;
/// Pixels in a millisecond that make a swipe, unless the finger rested this long afterwards.
const QUICK: f64 = 0.25;
const PAUSE: f64 = 90.0;

#[derive(Clone, Copy)]
struct Finger {
    x: f64,
    y: f64,
    /// How far the page was scrolled when the finger came down.
    from: f64,
    /// Whether it moves the page here, or the browser takes care of it.
    ours: Option<bool>,
    last: (f64, f64),
    speed: f64,
}

thread_local! {
    static ON_PAGE: RefCell<Vec<Listener>> = const { RefCell::new(Vec::new()) };
    static FINGER: Cell<Option<Finger>> = const { Cell::new(None) };
    static SETTLING: Cell<bool> = const { Cell::new(false) };
    /// Counts the movements, so that a new one ends the one before.
    static MOVEMENT: Cell<u32> = const { Cell::new(0) };
    static RESTING: RefCell<Option<Timer>> = const { RefCell::new(None) };
    static LAST: Cell<f64> = const { Cell::new(0.0) };
}

pub fn start() {
    on(&window(), "scroll", |_: Event| moved()).forever();
    on(&window(), "resize", |_: Event| moved()).forever();
    on(&window(), "wheel", |_: Event| hold()).forever();
    on(&document(), "click", |event: MouseEvent| {
        if within(&event, ".down").is_some()
            && let Some(next) = next().filter(|_| !calm())
        {
            event.prevent_default();
            settle(next, 0.0);
            if let Some(stage) = find("#main>.stage") {
                Ext::focus(&stage);
            }
        }
    })
    .forever();
    // The first page is still there under the next one, where nobody could see the focus.
    on(&document(), "focusin", |event: Event| {
        if within(&event, "#main>.person").is_some() && next().is_some() {
            settle(0.0, 0.0);
        }
    })
    .forever();
}

pub fn opened() {
    hold();
    FINGER.set(None);
    RESTING.set(None);
    moved();
    let page = find("#main:has(>.down)").filter(|_| !calm());
    ON_PAGE.set(page.map_or_else(Vec::new, |page| {
        let active = How { active: true, ..How::default() };
        vec![
            on(&page, "touchstart", |event: TouchEvent| touched(&event)),
            listen(&page, "touchmove", active, |event: TouchEvent| dragged(&event)),
            on(&page, "touchend", |event: TouchEvent| released(&event)),
            on(&page, "touchcancel", |event: TouchEvent| released(&event)),
        ]
    }));
}

/// Goes back to the first page. `false` when this page has none.
pub fn to_first() -> bool {
    let there = next().is_some() && !calm();
    if there {
        settle(0.0, 0.0);
    }
    there
}

fn scrolled() -> f64 {
    window().scroll_y().unwrap_or_default()
}

/// How far to scroll for the next page, on screens where the first one fills the screen.
fn next() -> Option<f64> {
    find(".down").filter(|arrow| arrow.client_height() > 0)?;
    let magnified = window().visual_viewport().is_some_and(|view| view.scale() > 1.01);
    let (stage, bar) = (find("#main>.stage")?, find(".top")?);
    (!magnified).then(|| stage.get_bounding_client_rect().top() + scrolled() - bar.get_bounding_client_rect().height())
}

/// Ends the movement there is, where it is.
fn hold() {
    MOVEMENT.set(MOVEMENT.get() + 1);
    SETTLING.set(false);
}

fn touched(event: &TouchEvent) {
    hold();
    RESTING.set(None);
    let only = event.touches().get(0).filter(|_| event.touches().length() == 1);
    FINGER.set(only.map(|touch| {
        let (x, y) = (f64::from(touch.client_x()), f64::from(touch.client_y()));
        Finger { x, y, from: scrolled(), ours: None, last: (y, event.time_stamp()), speed: 0.0 }
    }));
}

fn dragged(event: &TouchEvent) {
    let (Some(mut finger), Some(touch), Some(next)) = (FINGER.get(), event.touches().get(0), next()) else { return };
    let (x, y) = (f64::from(touch.client_x()), f64::from(touch.client_y()));
    let (across, up) = ((x - finger.x).abs(), finger.y - y);
    if finger.ours.is_none() && across.max(up.abs()) < STILL {
        return;
    }
    let ours = *finger.ours.get_or_insert_with(|| {
        // Pulling the first page down is how phones load a page again.
        up.abs() > across && if up > 0.0 { finger.from < next - 1.0 } else { finger.from > 1.0 && finger.from < next + 1.0 }
    });
    // A browser that scrolls already does not let go.
    finger.ours = Some(ours && event.cancelable());
    if finger.ours == Some(true) {
        event.prevent_default();
        let (before, at) = finger.last;
        let time = event.time_stamp() - at;
        if time > 0.0 {
            finger.speed = 0.3 * finger.speed + 0.7 * (before - y) / time;
            finger.last = (y, event.time_stamp());
        }
        window().scroll_to_with_x_and_y(0.0, (finger.from + up).clamp(0.0, next));
    }
    FINGER.set(Some(finger));
}

fn released(event: &TouchEvent) {
    let (Some(finger), Some(next)) = (FINGER.take(), next()) else { return };
    if finger.ours != Some(true) {
        moved();
        return;
    }
    let speed = if event.time_stamp() - finger.last.1 < PAUSE { finger.speed } else { 0.0 };
    let down = if speed.abs() > QUICK { speed > 0.0 } else { onward(scrolled(), finger.from, next) };
    settle(if down { next } else { 0.0 }, speed);
}

/// Whether a movement from `before` ends on the next page: an eighth of the way is enough.
fn onward(here: f64, before: f64, next: f64) -> bool {
    here > next / if here >= before { 8.0 } else { 8.0 / 7.0 }
}

/// The page was scrolled some other way: by the browser, the keyboard or a wheel.
fn moved() {
    let here = scrolled();
    let before = LAST.replace(here);
    let Some(next) = next() else { return };
    root().class("below", here > 4.0);
    if SETTLING.get() || FINGER.get().is_some() || calm() {
        return;
    }
    let between = here > 1.0 && here < next - 1.0;
    RESTING.set(between.then(|| after(REST, move || settle(if onward(here, before, next) { next } else { 0.0 }, 0.0))));
}

/// Starts as fast as the finger left it, or gently, and comes to rest without a jolt.
fn settle(to: f64, speed: f64) {
    let from = scrolled();
    let way = to - from;
    let movement = MOVEMENT.get() + 1;
    MOVEMENT.set(movement);
    SETTLING.set(way.abs() >= 1.0);
    if !SETTLING.get() {
        return;
    }
    let whole = window().inner_height().ok().and_then(|height| height.as_f64()).unwrap_or(way.abs());
    let long = SHORT + (LONG - SHORT) * (way.abs() / whole).min(1.0);
    let push = (speed * long / way).clamp(0.0, 2.5);
    let mut began = None;
    frames(move |at| {
        if MOVEMENT.get() != movement {
            return false;
        }
        let t = ((at - *began.get_or_insert(at)) / long).min(1.0);
        // The polynomial of the fifth degree with this speed at the start, none at the end, and
        // no acceleration at either.
        let done = push * t + t.powi(3) * ((10.0 - 6.0 * push) + t * ((8.0 * push - 15.0) + t * (6.0 - 3.0 * push)));
        window().scroll_to_with_x_and_y(0.0, from + way * done);
        SETTLING.set(t < 1.0);
        t < 1.0
    });
}
