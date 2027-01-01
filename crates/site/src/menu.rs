use baihu_dom::wasm_bindgen::JsCast;
use baihu_dom::web_sys::{Document, DomRect, Element, Event};
use baihu_dom::{Ext, How, Timer, after, calm, computed, document, find, listen, make, member, on, repaint, root, window};
use std::cell::RefCell;

const CLOSING: i32 = 700;
const LANDING: i32 = 640;

thread_local! {
    static ENDING: RefCell<Option<Timer>> = const { RefCell::new(None) };
    static CURRENT: RefCell<Vec<(Element, Option<String>)>> = const { RefCell::new(Vec::new()) };
}

pub fn start() {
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
            computed(&menu, "display");
        } else {
            hold(&menu);
            if !covers() {
                ENDING.set(Some(after(CLOSING, end)));
            }
        }
    })
    .forever();
    on(&window(), "pagehide", |_: Event| {
        root().class("away", false);
        end();
        if let Some(tabs) = find("#tabs:popover-open") {
            let _ = tabs.html().hide_popover();
        }
    })
    .forever();
}

pub fn leave(chosen: Option<&Element>) {
    let Some(menu) = find("#menu:popover-open").or_else(|| find("#menu.held")) else { return };
    ENDING.set(None);
    root().class("away", true);
    hold(&menu);
    if let Some(word) = chosen.filter(|_| !calm()) {
        let (at, around) = (word.get_bounding_client_rect(), menu.get_bounding_client_rect());
        word.css("left", &format!("{}px", at.left() - around.left()));
        word.css("top", &format!("{}px", at.top() - around.top()));
        word.class("chosen", true);
    }
    let _ = menu.html().hide_popover();
}

pub fn covers() -> bool {
    root().has_class("away")
}

pub async fn moving() {
    if covers() {
        repaint().await;
        repaint().await;
    }
}

pub fn follow(page: &Document) -> bool {
    let links = |document: &Document| document.query_selector("#menu").ok().flatten().map(|menu| menu.all("a")).unwrap_or_default();
    let (old, new) = (links(&document()), links(page));
    let same = old.len() == new.len() && old.iter().zip(&new).all(|(old, new)| old.attr("href") == new.attr("href"));
    if same {
        CURRENT.set(old.into_iter().zip(new.iter().map(|link| link.attr("aria-current"))).collect());
    }
    same
}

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
    let line = word.words();
    word.say("");
    for letter in line.chars() {
        let part = make("span", "");
        part.say(&letter.to_string());
        word.add(&part);
    }
    let place = word.get_bounding_client_rect();
    word.css("transform-origin", &format!("{}px {}px", from.left() - place.left(), from.top() - place.top()));
    word.class("landing", true);
    word.css("transform", &format!("translate({}px,{}px) scale({size})", to.left() - from.left(), to.top() - from.top()));
    for (nth, part) in word.all("span").iter().enumerate() {
        part.css("transform", &format!("translateX({}px)", -closer * nth as f64));
    }
    title.css("visibility", "hidden");
}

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
