//! The menu on phones closes gently: the moon goes down and the page returns. When somebody
//! chose another page, the word they chose stays until that page is there, and then moves to
//! where its title stands, because that is the same word.

use baihu_dom::wasm_bindgen::JsCast;
use baihu_dom::web_sys::{Document, DomRect, Element, Event};
use baihu_dom::{Ext, How, Timer, after, calm, computed, document, find, listen, make, member, on, repaint, root, window};
use std::cell::RefCell;

/// Milliseconds until the moon is down, and until a word has become a title.
const CLOSING: i32 = 700;
const LANDING: i32 = 640;

thread_local! {
    /// Takes the closed menu off the screen.
    static ENDING: RefCell<Option<Timer>> = const { RefCell::new(None) };
    /// What the links say about the page that is shown, for when nobody sees them change.
    static CURRENT: RefCell<Vec<(Element, Option<String>)>> = const { RefCell::new(Vec::new()) };
}

pub fn start() {
    // This event does not rise from the menu to the page, but it does come down to it.
    let first = How { capture: true, ..How::default() };
    listen(&document(), "beforetoggle", first, |event: Event| {
        let target = event.target().and_then(|target| target.dyn_into::<Element>().ok());
        let Some(menu) = target.filter(|target| target.id() == "menu") else { return };
        if member(&event, "newState").as_string().as_deref() == Some("open") {
            ENDING.set(None);
            root().class("away", false);
            if let Some(frame) = find("#frame.page-arriving") {
                frame.class("page-arriving", false);
            }
            forget(&menu);
            hold(&menu);
            // The browser has to know where the moon comes from before it lets it rise.
            computed(&menu, "display");
        } else {
            hold(&menu);
            if !covers() {
                ENDING.set(Some(after(CLOSING, end)));
            }
        }
    })
    .forever();
    // The browser may keep this page and show it again.
    on(&window(), "pagehide", |_: Event| {
        root().class("away", false);
        end();
        if let Some(tabs) = find("#tabs:popover-open") {
            let _ = tabs.html().hide_popover();
        }
    })
    .forever();
}

/// Another page was asked for. When the menu is there, it closes and hides the page that is left.
pub fn leave(chosen: Option<&Element>) {
    let Some(menu) = find("#menu:popover-open").or_else(|| find("#menu.held")) else { return };
    ENDING.set(None);
    root().class("away", true);
    hold(&menu);
    if let Some(word) = chosen.filter(|_| !calm()) {
        // It leaves the moon, which goes down without it.
        let (at, around) = (word.get_bounding_client_rect(), menu.get_bounding_client_rect());
        word.css("left", &format!("{}px", at.left() - around.left()));
        word.css("top", &format!("{}px", at.top() - around.top()));
        word.class("chosen", true);
    }
    let _ = menu.html().hide_popover();
}

/// Whether the menu hides the page until the next one is there.
pub fn covers() -> bool {
    root().has_class("away")
}

/// Waits until the menu can be seen closing. Once it moves, nothing the page does holds it up, but
/// putting the next page together would keep it from starting.
pub async fn moving() {
    if covers() {
        repaint().await;
        repaint().await;
    }
}

/// Finds out which link leads to the new page, for the menu that is still closing. `false` when
/// the links themselves are others.
pub fn follow(page: &Document) -> bool {
    let links = |document: &Document| document.query_selector("#menu").ok().flatten().map(|menu| menu.all("a")).unwrap_or_default();
    let (old, new) = (links(&document()), links(page));
    let same = old.len() == new.len() && old.iter().zip(&new).all(|(old, new)| old.attr("href") == new.attr("href"));
    if same {
        CURRENT.set(old.into_iter().zip(new.iter().map(|link| link.attr("aria-current"))).collect());
    }
    same
}

/// The new page is in its place, still hidden.
pub fn arrive() {
    if let (Some(word), Some(title)) = (find("#menu .chosen"), find("#main h1"))
        && word.words().trim() == title.words().trim()
    {
        land(&word, &title);
    }
    root().class("away", false);
    ENDING.set(Some(after(LANDING, end)));
}

fn land(word: &Element, title: &Element) {
    let (Some(from), Some(to)) = (letters(word), letters(title)) else { return };
    let size = to.height() / from.height();
    let spacing = |line: &Element| computed(line, "letter-spacing").trim_end_matches("px").parse::<f64>().unwrap_or(0.0);
    let closer = spacing(word) - spacing(title) / size;
    // Letters that move on their own come closer together without the line being set again.
    let line = word.words();
    word.say("");
    for letter in line.chars() {
        let part = make("span", "");
        part.say(&letter.to_string());
        word.add(&part);
    }
    // Read after that, so that the browser knows where the letters stand before they move.
    let place = word.get_bounding_client_rect();
    word.css("transform-origin", &format!("{}px {}px", from.left() - place.left(), from.top() - place.top()));
    word.class("landing", true);
    word.css("transform", &format!("translate({}px,{}px) scale({size})", to.left() - from.left(), to.top() - from.top()));
    for (nth, part) in word.all("span").iter().enumerate() {
        part.css("transform", &format!("translateX({}px)", -closer * nth as f64));
    }
    title.css("visibility", "hidden");
}

/// Where the letters of a line are, without the space around them.
fn letters(element: &Element) -> Option<DomRect> {
    let range = document().create_range().ok()?;
    range.select_node_contents(element).ok()?;
    Some(range.get_bounding_client_rect()).filter(|place| place.height() > 0.0)
}

fn hold(menu: &Element) {
    menu.class("gone", false);
    menu.class("held", true);
}

fn forget(menu: &Element) {
    for word in menu.all(".chosen") {
        for property in ["left", "top", "transform", "transform-origin"] {
            word.css(property, "");
        }
        word.set_text_content(Some(&word.words()));
        word.class("landing", false);
        word.class("chosen", false);
    }
    for (link, current) in CURRENT.take() {
        match current {
            Some(current) => link.set("aria-current", &current),
            None => link.unset("aria-current"),
        }
    }
    if let Some(title) = find("#main h1") {
        title.css("visibility", "");
    }
}

fn end() {
    ENDING.set(None);
    if let Some(menu) = find("#menu.held") {
        menu.class("gone", true);
        menu.class("held", false);
        forget(&menu);
    }
}
