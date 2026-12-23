//! Short names for what the browser offers, shared by everything that runs there.
//!
//! Failures here mean that the page changed underneath or that the browser refuses something
//! (private windows without storage, for example). Nothing useful can be done about either, so
//! they turn into `None` instead of errors.

mod net;
mod sight;
mod time;

pub use js_sys;
pub use net::{Body, Reply, fetch, get, member, parse, send_files, submit};
pub use sight::{Sight, seen};
pub use time::{Timer, after, animate, every, finished, frames, repaint, rest, sleep, spawn};
pub use wasm_bindgen;
pub use wasm_bindgen_futures;
pub use web_sys;

use js_sys::{Function, Reflect};
use std::any::Any;
use std::cell::RefCell;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{
    AddEventListenerOptions, Document, Element, Event, EventTarget, HtmlElement, HtmlInputElement, HtmlSelectElement, HtmlTextAreaElement,
    KeyboardEvent, Node, NodeList, Storage, Window,
};

thread_local! {
    static LAST_SAID: RefCell<Option<Timer>> = const { RefCell::new(None) };
}

pub fn window() -> Window {
    web_sys::window().expect("this only runs in a page")
}

pub fn document() -> Document {
    window().document().expect("a page has a document")
}

pub fn root() -> HtmlElement {
    document().document_element().and_then(|element| element.dyn_into().ok()).expect("a page has <html>")
}

pub fn body() -> HtmlElement {
    document().body().expect("scripts are modules, so <body> has been read")
}

pub fn find(selector: &str) -> Option<Element> {
    document().query_selector(selector).ok().flatten()
}

pub fn find_all(selector: &str) -> Vec<Element> {
    document().query_selector_all(selector).map(|list| elements(&list)).unwrap_or_default()
}

fn elements(list: &NodeList) -> Vec<Element> {
    (0..list.length()).filter_map(|index| list.get(index)?.dyn_into().ok()).collect()
}

/// Whether the browser has no layers for what moves, but draws it anew for every step together with
/// what is around it. That is how Firefox works. It keeps what is scrolled and only moves that.
pub fn redraws() -> bool {
    web_sys::css::supports_with_value("-moz-appearance", "none").unwrap_or(false)
}

/// A new element that is not on the page yet.
pub fn make(tag: &str, class: &str) -> Element {
    let element = document().create_element(tag).expect("the name of an element is valid");
    if !class.is_empty() {
        element.set_class_name(class);
    }
    element
}

/// The first element of some HTML written in this program.
pub fn from_html(html: &str) -> Option<Element> {
    let holder = make("div", "");
    holder.set_inner_html(html.trim());
    holder.first_element_child()
}

pub trait Ext {
    fn one(&self, selector: &str) -> Option<Element>;
    fn all(&self, selector: &str) -> Vec<Element>;
    fn attr(&self, name: &str) -> Option<String>;
    fn set(&self, name: &str, value: &str);
    fn unset(&self, name: &str);
    fn words(&self) -> String;
    fn say(&self, text: &str);
    fn class(&self, name: &str, on: bool);
    fn has_class(&self, name: &str) -> bool;
    /// Sets a CSS property; an empty value takes it back.
    fn css(&self, name: &str, value: &str);
    fn show(&self, on: bool);
    fn focus(&self);
    fn add(&self, child: &Node);
    fn html(&self) -> &HtmlElement;
    /// What is typed into a form field.
    fn value(&self) -> String;
    fn set_value(&self, value: &str);
    fn checked(&self) -> bool;
}

impl Ext for Element {
    fn one(&self, selector: &str) -> Option<Element> {
        self.query_selector(selector).ok().flatten()
    }

    fn all(&self, selector: &str) -> Vec<Element> {
        self.query_selector_all(selector).map(|list| elements(&list)).unwrap_or_default()
    }

    fn attr(&self, name: &str) -> Option<String> {
        self.get_attribute(name)
    }

    fn set(&self, name: &str, value: &str) {
        let _ = self.set_attribute(name, value);
    }

    fn unset(&self, name: &str) {
        let _ = self.remove_attribute(name);
    }

    fn words(&self) -> String {
        self.text_content().unwrap_or_default()
    }

    fn say(&self, text: &str) {
        if self.words() != text {
            self.set_text_content(Some(text));
        }
    }

    fn class(&self, name: &str, on: bool) {
        let _ = self.class_list().toggle_with_force(name, on);
    }

    fn has_class(&self, name: &str) -> bool {
        self.class_list().contains(name)
    }

    fn css(&self, name: &str, value: &str) {
        let _ = if value.is_empty() {
            self.html().style().remove_property(name).map(drop)
        } else {
            self.html().style().set_property(name, value)
        };
    }

    fn show(&self, on: bool) {
        self.html().set_hidden(!on);
    }

    fn focus(&self) {
        let options = web_sys::FocusOptions::new();
        options.set_prevent_scroll(true);
        let _ = self.html().focus_with_options(&options);
    }

    fn add(&self, child: &Node) {
        let _ = self.append_child(child);
    }

    /// Drawings (`<svg>`) have the same style and focus methods, so the cast is not checked.
    fn html(&self) -> &HtmlElement {
        self.unchecked_ref()
    }

    fn value(&self) -> String {
        if let Some(field) = self.dyn_ref::<HtmlInputElement>() {
            field.value()
        } else if let Some(field) = self.dyn_ref::<HtmlTextAreaElement>() {
            field.value()
        } else {
            self.dyn_ref::<HtmlSelectElement>().map(HtmlSelectElement::value).unwrap_or_default()
        }
    }

    fn set_value(&self, value: &str) {
        if let Some(field) = self.dyn_ref::<HtmlInputElement>() {
            field.set_value(value);
        } else if let Some(field) = self.dyn_ref::<HtmlTextAreaElement>() {
            field.set_value(value);
        } else if let Some(field) = self.dyn_ref::<HtmlSelectElement>() {
            field.set_value(value);
        }
    }

    fn checked(&self) -> bool {
        self.dyn_ref::<HtmlInputElement>().is_some_and(HtmlInputElement::checked)
    }
}

/// The element an event happened on, or the nearest one around it that matches.
pub fn within(event: &Event, selector: &str) -> Option<Element> {
    let node: Node = event.target()?.dyn_into().ok()?;
    let element = match node.dyn_into::<Element>() {
        Ok(element) => element,
        Err(node) => node.parent_element()?,
    };
    element.closest(selector).ok().flatten()
}

/// Whether someone is typing, in which case single keys mean letters and nothing else.
pub fn typing() -> bool {
    document().active_element().is_some_and(|element| {
        matches!(element.tag_name().as_str(), "TEXTAREA" | "SELECT")
            || element.html().is_content_editable()
            || element.tag_name() == "INPUT" && !matches!(element.attr("type").as_deref(), Some("checkbox" | "radio" | "button" | "submit"))
    })
}

/// An event handler that is taken off again when this is dropped.
#[must_use = "the handler is removed when this is dropped; use `forever` to keep it"]
pub struct Listener {
    target: EventTarget,
    kind: &'static str,
    capture: bool,
    function: Function,
    _closure: Box<dyn Any>,
}

impl Listener {
    pub fn forever(self) {
        std::mem::forget(self);
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        let _ = self.target.remove_event_listener_with_callback_and_bool(self.kind, &self.function, self.capture);
    }
}

/// How to listen. `passive` handlers promise not to call `prevent_default`; for touch and wheel
/// events browsers assume that promise unless told otherwise.
#[derive(Clone, Copy, Default)]
pub struct How {
    pub capture: bool,
    pub active: bool,
}

pub fn on<E: JsCast + 'static>(target: &EventTarget, kind: &'static str, work: impl FnMut(E) + 'static) -> Listener {
    listen(target, kind, How::default(), work)
}

pub fn listen<E: JsCast + 'static>(target: &EventTarget, kind: &'static str, how: How, work: impl FnMut(E) + 'static) -> Listener {
    let mut work = work;
    // Browsers that fill in a form send "key" events which are not about a key and lack the
    // properties of one.
    let keys = kind.starts_with("key");
    let closure = Closure::<dyn FnMut(JsValue)>::new(move |event: JsValue| {
        if !keys || event.is_instance_of::<KeyboardEvent>() {
            work(event.unchecked_into());
        }
    });
    let function: Function = closure.as_ref().unchecked_ref::<Function>().clone();
    let options = AddEventListenerOptions::new();
    options.set_capture(how.capture);
    if how.active {
        options.set_passive(false);
    }
    let _ = target.add_event_listener_with_callback_and_add_event_listener_options(kind, &function, &options);
    Listener { target: target.clone(), kind, capture: how.capture, function, _closure: Box::new(closure) }
}

/// Text kept in the browser: for good, or until the tab is closed.
#[derive(Clone, Copy)]
pub enum Store {
    Local,
    Session,
}

impl Store {
    fn open(self) -> Option<Storage> {
        match self {
            Self::Local => window().local_storage(),
            Self::Session => window().session_storage(),
        }
        .ok()
        .flatten()
    }

    pub fn get(self, key: &str) -> Option<String> {
        self.open()?.get_item(key).ok().flatten()
    }

    pub fn set(self, key: &str, value: &str) {
        if let Some(store) = self.open() {
            let _ = store.set_item(key, value);
        }
    }

    pub fn remove(self, key: &str) {
        if let Some(store) = self.open() {
            let _ = store.remove_item(key);
        }
    }
}

pub fn now() -> i64 {
    js_sys::Date::now() as i64
}

/// A style as the browser worked it out. The colours of the page (`--pale`) come as they were
/// written.
pub fn computed(element: &Element, property: &str) -> String {
    let style = window().get_computed_style(element).ok().flatten();
    style.and_then(|style| style.get_property_value(property).ok()).unwrap_or_default()
}

/// At least 0 and less than `limit`.
pub fn random(limit: usize) -> usize {
    (js_sys::Math::random() * limit as f64) as usize
}

pub fn pick<T>(list: &[T]) -> &T {
    &list[random(list.len())]
}

/// Random letters and digits.
pub fn random_code(length: usize) -> String {
    (0..length).map(|_| char::from(*pick(b"abcdefghijkmnpqrstuvwxyz23456789"))).collect()
}

/// Whether the visitor asked their system for less movement.
pub fn calm() -> bool {
    media("(prefers-reduced-motion: reduce)")
}

pub fn media(query: &str) -> bool {
    window().match_media(query).ok().flatten().is_some_and(|query| query.matches())
}

/// Says something short to people who cannot see the page, and shows it at the bottom to
/// everyone else for a moment.
pub fn say(text: &str) {
    let line = find("#said").unwrap_or_else(|| {
        let line = make("p", "said");
        line.set_id("said");
        line.set("role", "status");
        body().add(&line);
        line
    });
    line.say(text);
    line.class("on", true);
    LAST_SAID.set(Some(after(2_600, move || line.class("on", false))));
}

/// Tells another part of the site that something happened, even when that part is not there
/// yet: whoever starts later finds it in the queue.
pub fn announce(what: &str) {
    let queue = queue();
    queue.push(&JsValue::from_str(what));
    let _ = document().dispatch_event(&Event::new("baihu").expect("the name of an event is valid"));
}

/// Takes everything that was announced.
pub fn announced() -> Vec<String> {
    let queue = queue();
    let all = queue.iter().filter_map(|what| what.as_string()).collect();
    queue.set_length(0);
    all
}

fn queue() -> js_sys::Array {
    let key = JsValue::from_str("baihuQueue");
    let window = window();
    if let Ok(queue) = Reflect::get(&window, &key)
        && let Ok(queue) = queue.dyn_into()
    {
        return queue;
    }
    let queue = js_sys::Array::new();
    let _ = Reflect::set(&window, &key, &queue);
    queue
}

/// Puts panics into the console, where they would otherwise only say "unreachable".
pub fn explain_panics() {
    std::panic::set_hook(Box::new(|info| web_sys::console::error_1(&info.to_string().into())));
}
