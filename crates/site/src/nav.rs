//! Opens links in place: fetches the next page and swaps the parts that differ.

use crate::menu;
use baihu_dom::js_sys::{Function, Object, Promise, Reflect};
use baihu_dom::wasm_bindgen::closure::Closure;
use baihu_dom::wasm_bindgen::{JsCast, JsValue};
use baihu_dom::wasm_bindgen_futures::{JsFuture, future_to_promise};
use baihu_dom::web_sys::{
    Document, DomParser, Element, Event, HtmlAnchorElement, HtmlFormElement, KeyboardEvent, MouseEvent, PointerEvent, PopStateEvent,
    ScrollRestoration, SubmitEvent, SupportedType, Url, UrlSearchParams,
};
use baihu_dom::{Ext, Reply, Timer, after, calm, document, find, get, make, media, member, now, on, root, spawn, window, within};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;

/// A page fetched because the pointer rested on its link is used for this long.
const FRESH: i64 = 10_000;

#[derive(Clone, Copy, PartialEq)]
enum Move {
    Forward,
    /// The address bar has already changed; the number is the entry of the history.
    Back(u32),
    /// The same page with other content, such as search results.
    Refresh,
}

/// How far the window is scrolled, and the wide plane on pages that fit the screen.
#[derive(Clone, Copy, Default)]
struct Place {
    window: f64,
    stage: i32,
}

impl Place {
    fn now() -> Self {
        Self { window: window().scroll_y().unwrap_or_default(), stage: find("#main>.stage").map_or(0, |stage| stage.scroll_top()) }
    }

    fn show(self) {
        window().scroll_to_with_x_and_y(0.0, self.window);
        if let Some(stage) = find("#main>.stage") {
            stage.set_scroll_top(self.stage);
        }
    }
}

struct Fetched {
    url: String,
    at: i64,
    done: Promise,
}

thread_local! {
    /// Counts what was asked for, so that a slow answer cannot replace a newer one.
    static ASKED: Cell<u32> = const { Cell::new(0) };
    static ENTRY: Cell<u32> = const { Cell::new(0) };
    static LAST_ENTRY: Cell<u32> = const { Cell::new(0) };
    static SCROLLED: RefCell<HashMap<u32, Place>> = RefCell::default();
    static FETCHED: RefCell<Option<Fetched>> = const { RefCell::new(None) };
    static REPLY: RefCell<Option<Reply>> = const { RefCell::new(None) };
    static RESTING: RefCell<Option<Timer>> = const { RefCell::new(None) };
    static SHOWN: RefCell<String> = RefCell::default();
}

pub fn start() {
    if plain(&document()) {
        return;
    }
    let history = window().history().expect("a page has a history");
    let _ = history.set_scroll_restoration(ScrollRestoration::Manual);
    // When the page is loaded again the browser does know best where it was.
    on(&window(), "pagehide", move |_: Event| {
        let _ = history.set_scroll_restoration(ScrollRestoration::Auto);
    })
    .forever();
    remember(0, None);
    SHOWN.set(address());

    on(&document(), "click", |event: MouseEvent| {
        if event.default_prevented() || event.button() != 0 || event.meta_key() || event.ctrl_key() || event.shift_key() || event.alt_key()
        {
            return;
        }
        if let Some(url) = link(&event) {
            event.prevent_default();
            if SHOWN.with_borrow(|shown| *shown == url) {
                if let Some(menu) = find("#menu:popover-open") {
                    let _ = menu.html().hide_popover();
                }
                if !crate::pages::to_first() {
                    Place::default().show();
                }
            } else {
                menu::leave(within(&event, "#menu a").as_ref());
                go(url, Move::Forward);
            }
        }
    })
    .forever();
    // The window does not scroll on pages that fit the screen, so these keys go to the wide plane.
    on(&document(), "keydown", |event: KeyboardEvent| {
        if matches!(event.key().as_str(), " " | "PageDown" | "PageUp" | "ArrowDown" | "ArrowUp" | "Home" | "End")
            && document().active_element().is_none_or(|at| matches!(at.tag_name().as_str(), "BODY" | "MAIN"))
            && let Some(stage) = find("#main>.stage[tabindex]")
        {
            stage.focus();
        }
    })
    .forever();
    on(&document(), "pointerover", |event: PointerEvent| {
        let target = link(&event);
        RESTING.set(target.map(|url| after(70, move || prefetch(&url))));
    })
    .forever();
    on(&document(), "submit", |event: SubmitEvent| {
        let Some(form) = within(&event, "form[role=search]").and_then(|form| form.dyn_into::<HtmlFormElement>().ok()) else { return };
        event.prevent_default();
        go(search_address(&form), Move::Forward);
    })
    .forever();
    on(&window(), "popstate", |event: PopStateEvent| {
        let entry = member(&event.state(), "entry").as_f64().unwrap_or(0.0) as u32;
        SCROLLED.with_borrow_mut(|scrolled| scrolled.insert(ENTRY.get(), Place::now()));
        if SHOWN.with_borrow(|shown| *shown == address()) {
            // Only the part after `#` changed.
            if let Some(menu) = find("#menu:popover-open") {
                let _ = menu.html().hide_popover();
            }
            ENTRY.set(entry);
            restore(entry);
        } else {
            menu::leave(None);
            go(window().location().href().unwrap_or_default(), Move::Back(entry));
        }
    })
    .forever();
}

/// Shows the results for what was typed so far without filling the history.
pub fn refresh_search(form: &HtmlFormElement) {
    go(search_address(form), Move::Refresh);
}

fn search_address(form: &HtmlFormElement) -> String {
    let words = form.one("input[type=search]").map(|field| field.value()).unwrap_or_default();
    let query = UrlSearchParams::new().expect("an empty query is valid");
    query.set("q", words.trim());
    let query = if words.trim().is_empty() { String::new() } else { format!("?{}", query.to_string().as_string().unwrap_or_default()) };
    format!("{}{}{query}", window().location().origin().unwrap_or_default(), form.attr("action").unwrap_or_default())
}

/// The page without the part after `#`.
fn address() -> String {
    window().location().href().unwrap_or_default().split('#').next().unwrap_or_default().to_owned()
}

fn plain(document: &Document) -> bool {
    document.body().is_none_or(|body| body.has_attribute("data-plain"))
}

/// The address behind a link, when it is a page of this site that can be opened in place.
fn link(event: &Event) -> Option<String> {
    let link: HtmlAnchorElement = within(event, "a[href]")?.dyn_into().ok()?;
    if !link.target().is_empty()
        || link.has_attribute("download")
        || link.has_attribute("data-plain")
        || link.origin() != window().location().origin().ok()?
    {
        return None;
    }
    let path = link.pathname();
    let section = path.trim_start_matches('/').split('/').next().unwrap_or_default();
    let page =
        matches!(section, "" | "blog" | "b" | "projects" | "p" | "friends" | "about" | "guestbook" | "search" | "colophon" | "certificate")
            && !matches!(path.as_str(), "/blog/new");
    // The browser scrolls to a place on the same page by itself.
    let here = !link.hash().is_empty() && SHOWN.with_borrow(|shown| link.href().split('#').next() == Some(shown.as_str()));
    (page && !here).then(|| link.href())
}

fn prefetch(url: &str) {
    let known = FETCHED.with_borrow(|fetched| fetched.as_ref().is_some_and(|fetched| fetched.url == url && now() - fetched.at < FRESH));
    if known {
        return;
    }
    REPLY.set(None);
    let wanted = url.to_owned();
    let done = future_to_promise(async move {
        if let Ok(reply) = get(&wanted).await
            && FETCHED.with_borrow(|fetched| fetched.as_ref().is_some_and(|fetched| fetched.url == wanted))
        {
            REPLY.set(Some(reply));
        }
        Ok(JsValue::UNDEFINED)
    });
    FETCHED.set(Some(Fetched { url: url.to_owned(), at: now(), done }));
}

async fn take(url: &str) -> Result<Reply, String> {
    if let Some(fetched) = FETCHED.take()
        && fetched.url == url
        && now() - fetched.at < FRESH
    {
        FETCHED.set(Some(Fetched { done: fetched.done.clone(), ..fetched }));
        let _ = JsFuture::from(fetched.done).await;
        FETCHED.set(None);
        if let Some(reply) = REPLY.take() {
            return Ok(reply);
        }
    }
    get(url).await
}

fn go(url: String, how: Move) {
    let asked = ASKED.get() + 1;
    ASKED.set(asked);
    RESTING.set(None);
    let slow = after(250, || root().class("waiting", true));
    spawn(async move {
        let reply = take(url.split('#').next().unwrap_or_default()).await;
        menu::moving().await;
        drop(slow);
        if ASKED.get() != asked {
            return;
        }
        root().class("waiting", false);
        let page = reply.ok().filter(|reply| reply.html).and_then(|reply| Some((read(&reply.text)?, reply.url)));
        match page {
            Some((page, landed)) if same_version(&page) => {
                let hash = url.split_once('#').map(|(_, hash)| hash.to_owned()).unwrap_or_default();
                show(page, landed, hash, how).await;
            }
            // Not a page, no connection, or a new version of the site: let the browser do it.
            _ => drop(window().location().set_href(&url)),
        }
    });
}

fn read(html: &str) -> Option<Document> {
    let page = DomParser::new().ok()?.parse_from_string(html, SupportedType::TextHtml).ok()?;
    (!plain(&page) && page.query_selector("#main").ok()?.is_some()).then_some(page)
}

/// Whether the programs and the picture behind the pages are still the same.
fn same_version(page: &Document) -> bool {
    let of = |document: &Document, selector: &str, name: &str| {
        document.query_selector(selector).ok().flatten().and_then(|element| element.attr(name))
    };
    let script = of(page, "script[type=module][src]", "src");
    let wall = |document: &Document| {
        [(".wall", "style"), (".wall picture>img", "src"), (".wall source", "srcset")].map(|(at, name)| of(document, at, name))
    };
    wall(page) == wall(&document())
        && script
            .is_some_and(|other| document().query_selector_all(&format!("script[src='{other}']")).is_ok_and(|found| found.length() > 0))
}

async fn show(page: Document, landed: String, hash: String, how: Move) {
    follow_style(&page).await;
    let leaving = SHOWN.with_borrow(|shown| path_of(shown));
    let path = path_of(&landed);
    let behind_menu = menu::covers();
    let phone = media("(max-width: 759px)");
    if how != Move::Refresh {
        name_cover(&path);
    }
    let swap = move || {
        // Read before the content changes, because a shorter page moves it.
        let left = Place::now();
        if how == Move::Refresh {
            swap(&page, "[data-results]");
            swap(&page, "[data-found]");
        } else {
            swap(&page, "#frame");
            if !behind_menu || !menu::follow(&page) {
                swap(&page, "header.top");
            }
            // Now, because the browser looks where things have moved to right after this.
            crate::reveal();
        }
        document().set_title(&page.title());
        let target = if hash.is_empty() { landed.clone() } else { format!("{landed}#{hash}") };
        match how {
            Move::Forward => {
                SCROLLED.with_borrow_mut(|scrolled| scrolled.insert(ENTRY.get(), left));
                let entry = LAST_ENTRY.get() + 1;
                remember(entry, Some(&target));
            }
            Move::Back(entry) => ENTRY.set(entry),
            Move::Refresh => {
                let _ = window()
                    .history()
                    .and_then(|history| history.replace_state_with_url(&history.state().unwrap_or_default(), "", Some(&target)));
            }
        }
        SHOWN.set(address());
        if how != Move::Refresh {
            name_cover(&leaving);
            match how {
                Move::Back(entry) => restore(entry),
                _ if hash.is_empty() => Place::default().show(),
                _ => scroll_to_hash(),
            }
        }
    };
    if behind_menu {
        swap();
        menu::arrive();
    } else if how == Move::Refresh || phone {
        swap()
    } else {
        transition(swap).await;
    }
    if how == Move::Refresh {
        return;
    }
    if phone
        && !calm()
        && let Some(frame) = find("#frame")
    {
        frame.class("page-arriving", true);
    }
    if let Some(main) = find("#main") {
        // People who listen to the page start reading at the new content.
        main.focus();
    }
    crate::opened();
}

fn swap(page: &Document, selector: &str) {
    if let (Some(old), Ok(Some(new))) = (find(selector), page.query_selector(selector))
        && let Ok(new) = document().import_node_with_deep(&new, true)
    {
        let _ = old.replace_with_with_node_1(&new);
    }
}

/// A new post can bring letters the title font did not have yet, and with them a new style sheet.
async fn follow_style(page: &Document) {
    let Some(old) = find("link[rel=stylesheet]") else { return };
    let Some(address) = page.query_selector("link[rel=stylesheet]").ok().flatten().and_then(|link| link.attr("href")) else { return };
    if old.attr("href").as_deref() == Some(address.as_str()) {
        return;
    }
    let new = make("link", "");
    new.set("rel", "stylesheet");
    new.set("href", &address);
    let loaded = Promise::new(&mut |done, _| {
        on(&new, "load", {
            let done = done.clone();
            move |_: Event| drop(done.call0(&JsValue::NULL))
        })
        .forever();
        let _ = window().set_timeout_with_callback_and_timeout_and_arguments_0(&done, 1_500);
    });
    let _ = old.after_with_node_1(&new);
    let _ = JsFuture::from(loaded).await;
    old.remove();
}

/// Runs `change` while the browser moves the old page into the new one, and returns once the new
/// one is there. The promise is for the end of the movement, if there is one.
pub async fn transition(change: impl FnOnce() + 'static) -> Option<Promise> {
    let document = document();
    let start = Reflect::get(&document, &"startViewTransition".into()).ok().and_then(|start| start.dyn_into::<Function>().ok());
    let Some(start) = start.filter(|_| !calm()) else {
        change();
        return None;
    };
    let running = start.call1(&document, &Closure::once_into_js(change)).ok()?;
    let [ready, done, finished] = ["ready", "updateCallbackDone", "finished"].map(|part| member(&running, part).dyn_into::<Promise>().ok());
    // They fail when another change starts before this one is over, which is fine.
    for part in [ready, finished.clone()].into_iter().flatten() {
        spawn(async move { drop(JsFuture::from(part).await) });
    }
    let _ = JsFuture::from(done?).await;
    finished
}

/// The cover in a list and the cover above the article are the same picture, so one becomes
/// the other.
fn name_cover(path: &str) {
    if path.contains(['"', '\\']) {
        return;
    }
    let cover: Option<Element> = find(&format!("article.post:has(h3 a[href=\"{path}\"]) .cover"));
    if let Some(cover) = cover {
        cover.css("view-transition-name", "cover");
        after(900, move || cover.css("view-transition-name", "")).forever();
    }
}

fn path_of(url: &str) -> String {
    Url::new(url).map(|url| url.pathname()).unwrap_or_default()
}

fn remember(entry: u32, url: Option<&str>) {
    let state = Object::new();
    let _ = Reflect::set(&state, &"entry".into(), &entry.into());
    let Ok(history) = window().history() else { return };
    let _ = match url {
        Some(url) => history.push_state_with_url(&state, "", Some(url)),
        None => history.replace_state_with_url(&state, "", None),
    };
    ENTRY.set(entry);
    LAST_ENTRY.set(entry);
}

fn restore(entry: u32) {
    match SCROLLED.with_borrow(|scrolled| scrolled.get(&entry).copied()) {
        Some(place) => place.show(),
        None => scroll_to_hash(),
    }
}

fn scroll_to_hash() {
    let hash = window().location().hash().unwrap_or_default();
    let id = baihu_dom::js_sys::decode_uri_component(hash.trim_start_matches('#')).ok().and_then(|id| id.as_string()).unwrap_or_default();
    match document().get_element_by_id(&id) {
        Some(place) if !id.is_empty() => place.scroll_into_view(),
        _ => Place::default().show(),
    }
}
