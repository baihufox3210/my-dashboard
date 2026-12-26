//! The moon in the menu on phones is a switch without a sign: a touch changes the sky, and holding
//! it opens the terminal. It dims for a moment and says what it did.

use crate::sky;
use baihu_dom::web_sys::{Element, Event, MouseEvent, PointerEvent};
use baihu_dom::{Ext, How, Timer, after, document, find, listen, on, within};
use std::cell::{Cell, RefCell};

/// Milliseconds until a touch counts as holding, and for how long the moon says something.
const HOLD: i32 = 500;
const TELL: i32 = 1_100;
/// How far a finger that holds still may move.
const SLIP: i32 = 12;

thread_local! {
    static HOLDING: RefCell<Option<Timer>> = const { RefCell::new(None) };
    static TELLING: RefCell<Option<Timer>> = const { RefCell::new(None) };
    static FROM: Cell<(i32, i32)> = const { Cell::new((0, 0)) };
    /// It was held for long enough. The click that some browsers send afterwards means nothing.
    static HELD: Cell<bool> = const { Cell::new(false) };
}

pub fn start() {
    on(&document(), "pointerdown", |event: PointerEvent| {
        HELD.set(false);
        HOLDING.set(None);
        let Some(disc) = touched(&event).filter(|_| event.is_primary() && event.button() == 0) else { return };
        FROM.set((event.client_x(), event.client_y()));
        HOLDING.set(Some(after(HOLD, move || {
            HELD.set(true);
            tell(&disc, "端末");
        })));
    })
    .forever();
    on(&document(), "pointermove", |event: PointerEvent| {
        let (x, y) = FROM.get();
        if !HELD.get() && ((event.client_x() - x).abs() > SLIP || (event.client_y() - y).abs() > SLIP) {
            HOLDING.set(None);
        }
    })
    .forever();
    // Phones show their keyboard only for what happens when the finger leaves.
    on(&document(), "pointerup", |_: PointerEvent| {
        HOLDING.set(None);
        if HELD.get() {
            crate::terminal();
            after(400, || HELD.set(false)).forever();
        }
    })
    .forever();
    // Otherwise the touch would become a click, which takes the cursor out of the terminal.
    on(&document(), "touchend", |event: Event| {
        if HELD.get() {
            event.prevent_default();
        }
    })
    .forever();
    on(&document(), "pointercancel", |_: PointerEvent| {
        HOLDING.set(None);
        HELD.set(false);
    })
    .forever();
    on(&document(), "contextmenu", |event: Event| {
        if within(&event, "#menu .disc").is_some() {
            event.prevent_default();
        }
    })
    .forever();
    let first = How { capture: true, ..How::default() };
    listen(&document(), "click", first, |event: MouseEvent| {
        if HELD.take() {
            event.prevent_default();
            event.stop_propagation();
        } else if let Some(disc) = touched(&event) {
            tell(&disc, sky::turn());
        }
    })
    .forever();
}

/// The moon is round, but its button is not. A key press has no place.
fn touched(event: &MouseEvent) -> Option<Element> {
    let disc = within(event, "#menu .disc")?;
    let place = disc.get_bounding_client_rect();
    let radius = place.height() / 2.0;
    let (x, y) = (f64::from(event.client_x()) - place.left() - radius, f64::from(event.client_y()) - place.top() - radius);
    let key = event.type_() == "click" && event.detail() == 0;
    (key || x.hypot(y) <= radius).then_some(disc)
}

fn tell(disc: &Element, word: &str) {
    if let Some(place) = find("#menu .word") {
        place.say(word);
    }
    disc.class("telling", true);
    let disc = disc.clone();
    TELLING.set(Some(after(TELL, move || disc.class("telling", false))));
}
