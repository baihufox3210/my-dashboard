//! The front page, and on phones the page about the owner, consists of pages as large as the
//! screen. A swipe, a turn of the wheel, a key or the arrow at the foot of a page brings the next
//! one. The last page, or the first that does not fit the screen, is as long as it needs to be, and
//! from there on everything scrolls as usual. A finger moves the page directly, and when it lets go
//! the page comes to rest by itself.
//!
//! Between two pages the window is scrolled to the lower of them, and everything is pushed down
//! from there. The browser can do that apart from the page and as often as the screen allows,
//! which it cannot do for scrolling. In Firefox it is the other way round: it draws anew what is
//! pushed and keeps what is scrolled, so there the window itself goes along.

use baihu_dom::web_sys::{Element, Event, KeyboardEvent, MouseEvent, TouchEvent, WheelEvent};
use baihu_dom::{
    Ext, How, Listener, Timer, after, animate, calm, computed, document, find, find_all, frames, listen, member, on, redraws, root, typing,
    window, within,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// Milliseconds to come to rest right here, and to cross the whole screen.
const SHORT: f64 = 420.0;
const LONG: f64 = 1_000.0;
/// The wheel and the keys give the page this much of a start; a finger gives its own.
const PUSH: f64 = 700.0;
/// A scroll that ends between two pages goes on after resting for this long.
const REST: i32 = 160;
/// Fingers are never quite still.
const STILL: f64 = 4.0;
/// Pixels in a millisecond that make a swipe, unless the finger rested this long afterwards.
const QUICK: f64 = 0.25;
const PAUSE: f64 = 90.0;
/// A trackpad goes on for a while after the fingers have left it. What comes after a break this
/// long, or suddenly gets stronger, is meant for the next page.
const BREAK: f64 = 140.0;
/// Pixels of the wheel that turn a page, so that a finger can rest on the trackpad.
const TURN: f64 = 24.0;
/// A movement is described to the browser by this many places on its way.
const PLACES: u32 = 60;

#[derive(Clone, Copy)]
struct Finger {
    x: f64,
    y: f64,
    /// What was seen when the finger came down.
    from: f64,
    /// Whether it moves the page here, or the browser takes care of it.
    ours: Option<bool>,
    last: (f64, f64),
    speed: f64,
}

/// What came from the wheel since it was last at rest.
#[derive(Clone, Copy, Default)]
struct Wheel {
    at: f64,
    size: f64,
    sum: f64,
    /// Whether it has turned a page already.
    spent: bool,
}

/// What ends a movement before it is over.
type Stop = Box<dyn FnOnce()>;

/// The page on its way to a place, until this is dropped.
struct Movement {
    to: f64,
    stop: Option<Stop>,
}

impl Drop for Movement {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            stop();
        }
    }
}

thread_local! {
    /// What listens to fingers and the wheel, and where.
    static ON_PAGE: RefCell<Option<(Element, [Listener; 5])>> = const { RefCell::new(None) };
    static FINGER: Cell<Option<Finger>> = const { Cell::new(None) };
    static WHEEL: Cell<Wheel> = Cell::default();
    static MOVEMENT: RefCell<Option<Movement>> = const { RefCell::new(None) };
    /// How far the page is pushed down while nothing moves it.
    static PUSHED: Cell<f64> = const { Cell::new(0.0) };
    static RESTING: RefCell<Option<Timer>> = const { RefCell::new(None) };
    static LAST: Cell<f64> = const { Cell::new(0.0) };
    /// The page that fills the screen, to keep it there when the screen changes its size.
    static SHOWN: Cell<Option<usize>> = const { Cell::new(None) };
}

pub fn start() {
    on(&window(), "scroll", |_: Event| moved()).forever();
    on(&window(), "resize", |_: Event| {
        if let Some(stop) = SHOWN.get().and_then(|page| stops().get(page).copied()).filter(|_| !moving()) {
            stand(stop);
        }
        moved();
    })
    .forever();
    on(&document(), "click", |event: MouseEvent| {
        let Some(page) = within(&event, ".down").and_then(|arrow| find(&arrow.attr("href")?)).filter(|_| !stops().is_empty()) else {
            return;
        };
        event.prevent_default();
        Ext::focus(&page);
        bring(&page);
    })
    .forever();
    // The page follows the focus. A pointer is where it wants to be already.
    on(&document(), "focusin", |event: Event| {
        if within(&event, ":focus-visible").is_some()
            && let Some(page) = within(&event, "#main>[data-page]")
        {
            bring(&page);
        }
    })
    .forever();
    on(&document(), "keydown", |event: KeyboardEvent| pressed(&event)).forever();
}

pub fn opened() {
    MOVEMENT.take();
    PUSHED.set(0.0);
    FINGER.set(None);
    RESTING.set(None);
    moved();
}

/// Listens where there are pages to turn, which can change with the size of the screen. Everywhere
/// else the browser does not have to ask before it scrolls.
pub fn attend() {
    let turns = !calm() && find("#main>[data-page]").is_some_and(|page| leads_on(&page));
    let page = find("#main").filter(|_| turns);
    if ON_PAGE.with_borrow(|there| there.as_ref().map(|(page, _)| page) == page.as_ref()) {
        return;
    }
    ON_PAGE.set(page.map(|page| {
        let active = How { active: true, ..How::default() };
        let hands = [
            on(&page, "touchstart", |event: TouchEvent| touched(&event)),
            listen(&page, "touchmove", active, |event: TouchEvent| dragged(&event)),
            on(&page, "touchend", |event: TouchEvent| released(&event)),
            on(&page, "touchcancel", |event: TouchEvent| released(&event)),
            listen(&page, "wheel", active, |event: WheelEvent| rolled(&event)),
        ];
        (page, hands)
    }));
}

/// An arrow that can be seen says that the page fits and that there is another one.
fn leads_on(page: &Element) -> bool {
    page.one(".down").is_some_and(|arrow| arrow.client_height() > 0)
}

fn bring(page: &Element) {
    let stops = stops();
    let index = find_all("#main>[data-page]").iter().position(|other| other == page);
    let Some(stop) = index.and_then(|index| stops.get(index).copied()) else { return };
    let here = place();
    if here < stop - 1.0 || here > stop + 1.0 && stops.last() != Some(&stop) {
        settle(stop, (stop - seen()) / PUSH);
    }
}

/// Goes back to the first page. `false` when there are none.
pub fn to_first() -> bool {
    let there = !stops().is_empty();
    if there {
        settle(0.0, -seen() / PUSH);
    }
    there
}

/// Where the page is, or will be once it has come to rest.
pub fn place() -> f64 {
    target().unwrap_or_else(seen)
}

fn scrolled() -> f64 {
    window().scroll_y().unwrap_or_default()
}

/// The place that is at the top of the screen. All places are measured by how far the window has
/// to be scrolled to get there.
fn seen() -> f64 {
    scrolled() - pushed()
}

fn pushed() -> f64 {
    if MOVEMENT.with_borrow(Option::is_none) {
        return PUSHED.get();
    }
    // `matrix(1, 0, 0, 1, 0, 123.4)`
    let matrix = find("#main").map(|main| computed(&main, "transform")).unwrap_or_default();
    matrix.trim_end_matches(')').rsplit(',').next().and_then(|down| down.trim().parse().ok()).unwrap_or_default()
}

fn push(by: f64) {
    if PUSHED.replace(by) != by
        && let Some(main) = find("#main")
    {
        main.css("transform", &if by == 0.0 { String::new() } else { format!("translateY({by:.2}px)") });
    }
}

fn scroll_to(place: f64) {
    if (scrolled() - place).abs() > 0.5 {
        window().scroll_to_with_x_and_y(0.0, place);
    }
}

/// Shows a place at once, and nothing is pushed any more.
pub fn stand(place: f64) {
    MOVEMENT.take();
    scroll_to(place);
    push(0.0);
}

/// Shows a place between two pages, as if everything was one long sheet.
fn slide(place: f64, stops: &[f64]) {
    if redraws() {
        return window().scroll_to_with_x_and_y(0.0, place);
    }
    scroll_to(stops.iter().copied().find(|stop| *stop > place - 0.5).unwrap_or(place));
    push(scrolled() - place);
}

fn height() -> f64 {
    window().inner_height().ok().and_then(|height| height.as_f64()).unwrap_or(800.0)
}

fn target() -> Option<f64> {
    MOVEMENT.with_borrow(|movement| movement.as_ref().map(|movement| movement.to))
}

fn moving() -> bool {
    target().is_some() || FINGER.get().is_some()
}

fn top(element: &Element) -> f64 {
    element.get_bounding_client_rect().top()
}

/// How far to scroll for each page. Nothing where they do not fill the screen one by one.
fn stops() -> Vec<f64> {
    let magnified = window().visual_viewport().is_some_and(|view| view.scale() > 1.01);
    let Some(start) = find("#main").filter(|_| !magnified && !calm()).map(|main| top(&main)) else { return Vec::new() };
    let most = (f64::from(root().scroll_height()) - height()).max(0.0);
    let mut stops = Vec::new();
    for page in find_all("#main>[data-page]") {
        stops.push((top(&page) - start).clamp(0.0, most));
        if !leads_on(&page) {
            break;
        }
    }
    if stops.last().is_none_or(|last| *last < 1.0) { Vec::new() } else { stops }
}

/// The next stop from a place.
fn beyond(stops: &[f64], place: f64, down: bool) -> Option<f64> {
    let mut stops = stops.iter().copied();
    if down { stops.find(|stop| *stop > place + 1.0) } else { stops.rfind(|stop| *stop < place - 1.0) }
}

/// Where to come to rest between two stops: an eighth of the way is enough to go on.
fn rest(stops: &[f64], here: f64, before: f64) -> f64 {
    let (Some(above), Some(below)) = (beyond(stops, here + 2.0, false), beyond(stops, here - 2.0, true)) else { return here };
    let eighth = (below - above) / 8.0;
    if here - above > if here >= before { eighth } else { 7.0 * eighth } { below } else { above }
}

/// Ends the movement there is, where it is.
fn hold() {
    let by = pushed();
    if MOVEMENT.take().is_some() {
        push(by);
    }
}

fn touched(event: &TouchEvent) {
    hold();
    RESTING.set(None);
    let only = event.touches().get(0).filter(|_| event.touches().length() == 1);
    FINGER.set(only.map(|touch| {
        let (x, y) = (f64::from(touch.client_x()), f64::from(touch.client_y()));
        Finger { x, y, from: seen(), ours: None, last: (y, event.time_stamp()), speed: 0.0 }
    }));
}

fn dragged(event: &TouchEvent) {
    let stops = stops();
    let (Some(mut finger), Some(touch), Some(last)) = (FINGER.get(), event.touches().get(0), stops.last()) else { return };
    let (x, y) = (f64::from(touch.client_x()), f64::from(touch.client_y()));
    let (across, up) = ((x - finger.x).abs(), finger.y - y);
    if finger.ours.is_none() && across.max(up.abs()) < STILL {
        return;
    }
    let ours = *finger.ours.get_or_insert_with(|| {
        // Pulling the first page down is how phones load a page again.
        up.abs() > across && if up > 0.0 { finger.from < last - 1.0 } else { finger.from > 1.0 && finger.from < last + 1.0 }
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
        // One swipe never goes further than the next page.
        let end = |down| beyond(&stops, finger.from, down).unwrap_or(finger.from);
        slide((finger.from + up).clamp(end(false), end(true)), &stops);
    }
    FINGER.set(Some(finger));
}

fn released(event: &TouchEvent) {
    let Some(finger) = FINGER.take() else { return };
    let stops = stops();
    if finger.ours != Some(true) || stops.is_empty() {
        moved();
        return;
    }
    let speed = if event.time_stamp() - finger.last.1 < PAUSE { finger.speed } else { 0.0 };
    let here = seen();
    let swiped = || beyond(&stops, if speed > 0.0 { here - 2.0 } else { here + 2.0 }, speed > 0.0);
    settle(if speed.abs() > QUICK { swiped().unwrap_or(here) } else { rest(&stops, here, finger.from) }, speed);
}

/// Every turn of the wheel is one page, until the last page is there.
fn rolled(event: &WheelEvent) {
    let stops = stops();
    let Some(last) = stops.last().copied() else { return };
    let unit = [1.0, 18.0, height()][(event.delta_mode() as usize).min(2)];
    let (x, y) = (event.delta_x() * unit, event.delta_y() * unit);
    if event.ctrl_key() || event.shift_key() || y == 0.0 || x.abs() > y.abs() {
        return;
    }
    let (here, down, before) = (seen(), y > 0.0, WHEEL.get());
    // Wheels with notches say so in a property that is older than the standard: 120 for each. On a
    // trackpad it is three times the way.
    let step = member(event, "wheelDeltaY").as_f64().unwrap_or_default();
    let notched = event.delta_mode() == 1 || step != 0.0 && step % 120.0 == 0.0 && (step + 3.0 * y).abs() > 1.0;
    let fresh = notched || event.time_stamp() - before.at > BREAK || before.size * y < 0.0 || y.abs() > 1.6 * before.size.abs() + 6.0;
    let mut wheel = Wheel { at: event.time_stamp(), size: y, ..if fresh { Wheel::default() } else { before } };
    wheel.sum += y;
    if here > last + 1.0 {
        // The last page scrolls freely, but one movement does not take it away.
        let kept = here + y < last + 1.0;
        if kept || moving() {
            stand(if kept { last } else { here });
        }
        if kept {
            event.prevent_default();
            wheel.spent = true;
        }
        WHEEL.set(wheel);
        return;
    }
    let target = target();
    let next = beyond(&stops, target.unwrap_or(here), down);
    if next.is_some() || target.is_some() || wheel.spent && down {
        event.prevent_default();
        if target.is_some_and(|target| (target - here).abs() > 0.35 * height()) {
            wheel.spent = true;
        } else if let Some(next) = next.filter(|_| !wheel.spent && wheel.sum.abs() > TURN) {
            wheel.spent = true;
            settle(next, (next - here) / PUSH);
        }
    }
    WHEEL.set(wheel);
}

fn pressed(event: &KeyboardEvent) {
    let stops = stops();
    let Some(last) = stops.last() else { return };
    if typing() || event.default_prevented() || event.ctrl_key() || event.alt_key() || event.meta_key() {
        return;
    }
    let here = place();
    let next = match event.key().as_str() {
        // These press the button or open the fold that has the focus.
        " " if document().active_element().is_some_and(|at| matches!(at.tag_name().as_str(), "BUTTON" | "SUMMARY" | "INPUT")) => None,
        " " | "PageDown" | "ArrowDown" if !event.shift_key() => beyond(&stops, here, true),
        " " | "PageUp" | "ArrowUp" if here < last + 1.0 => beyond(&stops, here, false),
        "Home" => Some(0.0),
        _ => None,
    };
    if let Some(next) = next {
        event.prevent_default();
        settle(next, (next - seen()) / PUSH);
    }
}

/// The page was scrolled, here or in some other way: by the browser, the keyboard or a link.
fn moved() {
    let here = seen();
    let before = LAST.replace(here);
    if moving() {
        return;
    }
    dock(here);
    let stops = stops();
    if stops.is_empty() {
        return;
    }
    let near = stops.iter().position(|stop| (stop - here).abs() <= 1.0);
    SHOWN.set(near);
    let between = near.is_none() && stops.last().is_some_and(|last| here < *last);
    RESTING.set(between.then(|| after(REST, move || settle(rest(&stops, here, before), 0.0))));
}

/// The controls for the music have their place on the last page, and need none in the corner there.
fn dock(place: f64) {
    let (Some(main), Some(shelf)) = (find("#main"), find("#main>#latest")) else { return root().class("docked", false) };
    root().class("docked", top(&shelf) - top(&main) < place + 2.0);
}

/// Starts as fast as the finger left it, or gently, and comes to rest without a jolt.
fn settle(to: f64, speed: f64) {
    hold();
    RESTING.set(None);
    let from = seen();
    let way = to - from;
    let Some(main) = find("#main").filter(|_| way.abs() >= 1.0) else {
        stand(to);
        return moved();
    };
    let long = SHORT + (LONG - SHORT) * (way.abs() / height()).min(1.0);
    let start = (speed * long / way).clamp(0.0, 2.5);
    // The polynomial of the fifth degree with this speed at the start, none at the end, and no
    // acceleration at either.
    let place = move |t: f64| {
        let done = start * t + t.powi(3) * ((10.0 - 6.0 * start) + t * ((8.0 * start - 15.0) + t * (6.0 - 3.0 * start)));
        from + way * done
    };
    let Some(stop) = (if redraws() { Some(scroll_along(to, long, place)) } else { push_along(&main, to, long, place) }) else {
        stand(to);
        return moved();
    };
    MOVEMENT.set(Some(Movement { to, stop: Some(stop) }));
    dock(to);
}

/// Pushes everything along, past the window that is scrolled to the lower of both places.
fn push_along(main: &Element, to: f64, long: f64, place: impl Fn(f64) -> f64) -> Option<Stop> {
    scroll_to(scrolled().max(to));
    let scroll = scrolled();
    let places = (0..=PLACES).map(|nth| format!("translateY({:.3}px)", scroll - place(f64::from(nth) / f64::from(PLACES))));
    let animation = animate(main, "", &[("transform", places.collect())], long, "linear")?;
    push(0.0);
    // It stays where it ends until the window is scrolled to that place, so nobody sees that.
    let over = on(&animation, "finish", move |_: Event| {
        stand(to);
        moved();
    });
    Some(Box::new(move || {
        drop(over);
        animation.cancel();
    }))
}

/// Scrolls the window along, for every picture that the browser draws.
fn scroll_along(to: f64, long: f64, place: impl Fn(f64) -> f64 + 'static) -> Stop {
    let going = Rc::new(Cell::new(true));
    let still = going.clone();
    let mut since = None;
    frames(move |at| {
        let t = (at - *since.get_or_insert(at)) / long;
        if still.get() && t < 1.0 {
            window().scroll_to_with_x_and_y(0.0, place(t));
        } else if still.get() {
            stand(to);
            moved();
        }
        still.get()
    });
    Box::new(move || going.set(false))
}
