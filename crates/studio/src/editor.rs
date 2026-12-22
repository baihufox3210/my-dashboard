//! Writing a post: the preview, saving while writing, and publishing.

use crate::pictures;
use crate::preview::Preview;
use crate::source::{self, Source};
use baihu_core::markdown::plain;
use baihu_core::text::stats;
use baihu_core::time::relative;
use baihu_dom::js_sys::{JSON, Object, Reflect};
use baihu_dom::wasm_bindgen::{JsCast, JsValue};
use baihu_dom::web_sys::{
    BeforeUnloadEvent, Element, Event, EventTarget, FormData, HtmlElement, HtmlFormElement, KeyboardEvent, MouseEvent, PageTransitionEvent,
    SubmitEvent, VisibilityState,
};
use baihu_dom::{
    Ext, Reply, Store, Timer, after, document, find, frames, make, member, now, on, parse, sleep, spawn, submit, window, within,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// Saved this long after the last change, and at least this often while someone keeps typing.
const PAUSE: i32 = 1_400;
const LONGEST: i64 = 12_000;
const AGAIN: i32 = 15_000;

/// The fields that are also kept in the browser, and their names there. The names are the ones
/// the site has always used, so what an older version kept is still found.
const KEPT: [(&str, &str); 7] = [
    ("title", "title"),
    ("summary", "summary"),
    ("category", "category"),
    ("tags", "tags"),
    ("body", "content"),
    ("seo_title", "seoTitle"),
    ("seo_description", "seoDescription"),
];

struct Editor {
    form: HtmlFormElement,
    key: String,
    source: Rc<Source>,
    preview: Option<Preview>,
    state: Element,
    problem: Element,
    /// When the first change since the last save was made.
    changed: Cell<Option<i64>>,
    saving: Cell<bool>,
    /// The other side has something newer, so nothing is sent until someone decides.
    stopped: Cell<bool>,
    failed: Cell<bool>,
    leaving: Cell<bool>,
    timer: RefCell<Option<Timer>>,
    copying: RefCell<Option<Timer>>,
    drawing: Cell<bool>,
    scrolling: Cell<bool>,
}

pub fn start() {
    let Some(form) = find("form[data-editor]").and_then(|form| form.dyn_into::<HtmlFormElement>().ok()) else { return };
    let (Some(source), Some(state), Some(problem)) = (source::main(), form.one(".state"), form.one(".problem")) else { return };
    let editor = Rc::new(Editor {
        key: format!("article-draft:{}", form.attr("data-editor").unwrap_or_default()),
        preview: form.one("[data-preview]").map(|root| Preview::attach(root, &source.text())),
        form,
        source,
        state,
        problem,
        changed: Cell::new(None),
        saving: Cell::new(false),
        stopped: Cell::new(false),
        failed: Cell::new(false),
        leaving: Cell::new(false),
        timer: RefCell::default(),
        copying: RefCell::default(),
        drawing: Cell::new(false),
        scrolling: Cell::new(false),
    });
    editor.offer_copy();
    editor.listen();
    // Nothing to read yet, so start writing.
    if let Some(title) = editor.form.one("[name=title]").filter(|title| title.value().is_empty() && !baihu_dom::media("(pointer: coarse)"))
    {
        title.focus();
    }
}

impl Editor {
    fn listen(self: &Rc<Self>) {
        let editor = self.clone();
        on(&self.form, "input", move |event: Event| {
            if within(&event, "[name=body]").is_some() {
                editor.draw_soon();
            }
            editor.touched();
        })
        .forever();
        let editor = self.clone();
        on(&self.form, "change", move |_: Event| editor.touched()).forever();
        let editor = self.clone();
        on(&self.form, "submit", move |event: SubmitEvent| editor.submitted(&event)).forever();
        let editor = self.clone();
        on(&document(), "keydown", move |event: KeyboardEvent| {
            if (event.meta_key() || event.ctrl_key()) && event.key().eq_ignore_ascii_case("s") {
                event.prevent_default();
                spawn(editor.clone().save());
            }
        })
        .forever();
        let editor = self.clone();
        on(&self.form, "keydown", move |event: KeyboardEvent| {
            // Titles have no line breaks, so Enter goes on to the next field.
            let next = match within(&event, "[name=title],[name=summary]").and_then(|field| field.attr("name")).as_deref() {
                Some("title") => "[name=summary]",
                Some("summary") => "[name=body]",
                _ => return,
            };
            if event.key() == "Enter" && !event.is_composing() && event.key_code() != 229 {
                event.prevent_default();
                if let Some(next) = editor.form.one(next) {
                    next.focus();
                }
            }
        })
        .forever();
        self.listen_to_page();
        self.listen_to_views();
    }

    fn listen_to_page(self: &Rc<Self>) {
        let editor = self.clone();
        on(&document(), "selectionchange", move |_: Event| {
            if let (Some(preview), Some((row, y))) = (&editor.preview, editor.source.caret()) {
                preview.reveal(row as f64, y);
            }
        })
        .forever();
        // On wide screens the text scrolls on its own plane, on others with the window.
        let mut moving: Vec<(EventTarget, &str)> = vec![(window().into(), "scroll"), (window().into(), "resize")];
        moving.extend(self.form.one(".stage").map(|stage| (stage.into(), "scroll")));
        for (what, kind) in moving {
            let editor = self.clone();
            on(&what, kind, move |_: Event| {
                if editor.scrolling.replace(true) {
                    return;
                }
                let editor = editor.clone();
                frames(move |_| {
                    editor.scrolling.set(false);
                    if let Some(preview) = &editor.preview {
                        let y = window().inner_height().ok().and_then(|height| height.as_f64()).unwrap_or(800.0) * 0.4;
                        preview.follow(editor.source.line_at(y), y);
                    }
                    false
                });
            })
            .forever();
        }
        let editor = self.clone();
        on(&document(), "visibilitychange", move |_: Event| {
            if document().visibility_state() == VisibilityState::Hidden && editor.changed.get().is_some() {
                spawn(editor.clone().save());
            }
        })
        .forever();
        let editor = self.clone();
        on(&window(), "online", move |_: Event| {
            if editor.failed.get() {
                spawn(editor.clone().save());
            }
        })
        .forever();
        let editor = self.clone();
        on(&window(), "beforeunload", move |event: BeforeUnloadEvent| {
            if editor.leaving.get() || (editor.changed.get().is_none() && !pictures::busy()) {
                return;
            }
            // Short texts can still be sent while the page closes. Longer ones stay in this browser.
            let sent = !pictures::busy() && !editor.stopped.get() && !editor.failed.get() && editor.send_last();
            if !sent {
                editor.copy();
                event.prevent_default();
            }
        })
        .forever();
        // Going back can bring this page out of memory, with an old text and an old version.
        on(&window(), "pageshow", |event: PageTransitionEvent| {
            if event.persisted() {
                let _ = window().location().reload();
            }
        })
        .forever();
    }

    /// Smaller screens have no room for the text and the preview, so there is a switch.
    fn listen_to_views(self: &Rc<Self>) {
        let Some(views) = self.form.one(".views") else { return };
        views.show(true);
        self.form.set("data-show", "write");
        let form = self.form.clone();
        on(&views.clone(), "click", move |event: MouseEvent| {
            let Some(chosen) = within(&event, "[data-show]").and_then(|button| button.attr("data-show")) else { return };
            form.set("data-show", &chosen);
            for button in views.all("[data-show]") {
                button.set("aria-pressed", if button.attr("data-show").as_ref() == Some(&chosen) { "true" } else { "false" });
            }
        })
        .forever();
    }

    fn draw_soon(self: &Rc<Self>) {
        if self.drawing.replace(true) {
            return;
        }
        let editor = self.clone();
        frames(move |_| {
            editor.drawing.set(false);
            let text = editor.source.text();
            if let Some(preview) = &editor.preview {
                preview.draw(&text);
                if let Some((row, y)) = editor.source.caret() {
                    preview.reveal(row as f64, y);
                }
            }
            if let Some(place) = editor.form.one("[data-words]") {
                let count = stats(&plain(&text));
                place.say(&format!("{} 字，約 {} 分鐘", count.words, count.minutes));
            }
            false
        });
    }

    // Saving.

    fn touched(self: &Rc<Self>) {
        let first = self.changed.get().unwrap_or_else(now);
        self.changed.set(Some(first));
        let editor = self.clone();
        self.copying.replace(Some(after(400, move || editor.copy())));
        if self.stopped.get() {
            return;
        }
        let pause = if now() - first > LONGEST { 0 } else { PAUSE };
        self.save_after(pause);
    }

    fn save_after(self: &Rc<Self>, pause: i32) {
        let editor = self.clone();
        self.timer.replace(Some(after(pause, move || spawn(editor.save()))));
    }

    /// Keeps the text in this browser until the server has it.
    fn copy(&self) {
        let copy = Object::new();
        for (name, kept) in KEPT {
            let value = self.form.one(&format!("[name={name}]")).map(|field| field.value()).unwrap_or_default();
            let _ = Reflect::set(&copy, &kept.into(), &value.into());
        }
        let _ = Reflect::set(&copy, &"savedAt".into(), &JsValue::from_f64(now() as f64));
        if let Some(text) = JSON::stringify(&copy).ok().and_then(|text| text.as_string()) {
            Store::Local.set(&self.key, &text);
        }
    }

    fn forget_copy(&self) {
        self.copying.take();
        Store::Local.remove(&self.key);
    }

    async fn save(self: Rc<Self>) {
        if self.saving.get() || self.leaving.get() || self.stopped.get() {
            return;
        }
        self.timer.take();
        if pictures::busy() {
            // The text still has names in it where the addresses of pictures will be.
            self.save_after(500);
            return;
        }
        self.saving.set(true);
        let changed = self.changed.take();
        let reply = submit(&self.form, Some(("do", "save"))).await;
        self.saving.set(false);
        match reply {
            Ok(reply) if reply.ok => {
                self.saved(&reply);
                if self.changed.get().is_none() {
                    self.forget_copy();
                } else {
                    self.save_after(PAUSE);
                }
            }
            other => {
                self.changed.set(self.changed.get().or(changed).or(Some(now())));
                self.copy();
                self.not_saved(other);
            }
        }
    }

    fn saved(&self, reply: &Reply) {
        let answer = parse(&reply.text);
        let text = |name: &str| member(&answer, name).as_string().unwrap_or_default();
        if let Some(version) = self.form.one("[name=version]") {
            version.set_value(&text("version"));
        }
        if let Some(force) = self.form.one("[name=force]") {
            force.remove();
        }
        let is = |name: &str| member(&answer, name).as_bool() == Some(true);
        self.state.say(&match (is("published"), is("draft")) {
            (true, true) => format!("已發布，有沒發布的修改，存於{}", text("at")),
            (true, false) => "已發布".to_owned(),
            (false, _) => format!("草稿，存於{}", text("at")),
        });
        self.failed.set(false);
        self.problem.set_inner_html("");
    }

    fn not_saved(self: &Rc<Self>, reply: Result<Reply, String>) {
        self.failed.set(true);
        self.state.say("還沒存到，內容先留在這台裝置上");
        match reply {
            Ok(reply) if reply.status == 409 => self.ask_which(),
            Ok(reply) if reply.status == 401 => {
                self.problem.say("登入過期了。");
                let link = make("a", "");
                link.set("href", "/login?next=/admin");
                link.set("target", "_blank");
                link.say("在新分頁登入");
                self.problem.add(&link);
                self.save_after(AGAIN);
            }
            Ok(reply) => {
                self.problem.say(&reply.problem());
                // The server will not like the same text any better later on.
                if reply.status >= 500 {
                    self.save_after(AGAIN);
                }
            }
            Err(problem) => {
                self.problem.say(&problem);
                self.save_after(AGAIN);
            }
        }
    }

    /// Two people, or two tabs, changed the same text.
    fn ask_which(self: &Rc<Self>) {
        self.stopped.set(true);
        self.problem.say("這篇在別的分頁或裝置上改過了，要留哪一份？");
        let choice = |text: &str| {
            let button = make("button", "");
            button.set("type", "button");
            button.say(text);
            self.problem.add(&button);
            button
        };
        let editor = self.clone();
        on(&choice("留這裡的"), "click", move |_: MouseEvent| {
            let force = make("input", "");
            force.set("type", "hidden");
            force.set("name", "force");
            force.set("value", "1");
            editor.form.add(&force);
            editor.stopped.set(false);
            spawn(editor.clone().save());
        })
        .forever();
        let editor = self.clone();
        on(&choice("看那邊的"), "click", move |_: MouseEvent| {
            editor.leaving.set(true);
            editor.forget_copy();
            let _ = window().location().reload();
        })
        .forever();
        self.problem.scroll_into_view_with_bool(false);
    }

    fn send_last(&self) -> bool {
        let Ok(data) = FormData::new_with_form(&self.form) else { return false };
        let _ = data.set_with_str("do", "save");
        self.copy();
        window().navigator().send_beacon_with_opt_form_data(&self.form.action(), Some(&data)).unwrap_or(false)
    }

    // Publishing and the other buttons.

    fn submitted(self: &Rc<Self>, event: &SubmitEvent) {
        let button = event.submitter();
        let what = button.as_ref().and_then(|button| button.attr("value")).unwrap_or_default();
        match what.as_str() {
            "" | "save" => {
                event.prevent_default();
                self.changed.set(self.changed.get().or(Some(now())));
                spawn(self.clone().save());
            }
            "publish" => {
                event.prevent_default();
                if let Some(button) = button {
                    spawn(self.clone().publish(button));
                }
            }
            _ if self.saving.get() || pictures::busy() => {
                event.prevent_default();
                let editor = self.clone();
                spawn(async move {
                    editor.quiet().await;
                    let _ = editor.form.request_submit_with_submitter(button.as_ref());
                });
            }
            _ => {
                self.leaving.set(true);
                self.timer.take();
                if what != "unpublish" {
                    self.forget_copy();
                }
            }
        }
    }

    /// Waits until nothing is being sent any more.
    async fn quiet(&self) {
        while self.saving.get() || pictures::busy() {
            sleep(80).await;
        }
    }

    async fn publish(self: Rc<Self>, button: HtmlElement) {
        if button.has_attribute("disabled") {
            return;
        }
        button.set("disabled", "");
        let words = button.words();
        if pictures::busy() {
            self.state.say("圖片傳完就會發布");
        }
        self.quiet().await;
        self.timer.take();
        self.copy();
        button.say("發布中…");
        self.saving.set(true);
        let reply = submit(&self.form, Some(("do", "publish"))).await;
        self.saving.set(false);
        let address = reply.as_ref().ok().filter(|reply| reply.ok).and_then(|reply| member(&parse(&reply.text), "url").as_string());
        if let Some(address) = address {
            self.leaving.set(true);
            self.forget_copy();
            let _ = window().location().set_href(&address);
            return;
        }
        button.say(&words);
        button.unset("disabled");
        self.changed.set(self.changed.get().or(Some(now())));
        self.not_saved(reply);
        self.problem.scroll_into_view_with_bool(false);
        if let Some(title) = self.form.one("[name=title]").filter(|title| title.value().trim().is_empty()) {
            title.focus();
        }
    }

    // What stayed in the browser.

    /// Offers a text that never reached the server.
    fn offer_copy(self: &Rc<Self>) {
        let empty = KEPT.iter().all(|(name, _)| self.form.one(&format!("[name={name}]")).is_none_or(|field| field.value().is_empty()));
        let article = self.form.one("[name=kind]").is_some_and(|kind| kind.value() == "article");
        // New articles used to have no number of their own yet.
        let new = (empty && article).then(|| "article-draft:new".to_owned());
        for key in [Some(self.key.clone()), new].into_iter().flatten() {
            let Some(copy) = Store::Local.get(&key) else { continue };
            let copy = parse(&copy);
            let text = |name: &str| member(&copy, name).as_string();
            if text("content").is_none() && text("title").is_none() {
                continue;
            }
            // Tags are written with other commas now, which is no difference.
            let same = |name: &str, kept: &str| {
                let tidy = |text: String| if name == "tags" { text.replace([' ', ',', '，', '、'], "") } else { text.trim().to_owned() };
                let here = self.form.one(&format!("[name={name}]")).map(|field| field.value()).unwrap_or_default();
                text(kept).is_none_or(|text| tidy(text) == tidy(here))
            };
            if KEPT.iter().all(|(name, kept)| same(name, kept)) {
                Store::Local.remove(&key);
                continue;
            }
            let at = member(&copy, "savedAt").as_f64().unwrap_or(now() as f64) as i64;
            let title = text("title").filter(|title| !title.is_empty()).map(|title| format!("「{title}」")).unwrap_or_default();
            let notice = make("p", "notice inline");
            notice.set("role", "status");
            notice.say(&format!("這台裝置上有一份沒存到的內容{title}，{}。", relative(at, now())));
            let choice = |text: &str| {
                let button = make("button", "");
                button.set("type", "button");
                button.say(text);
                notice.add(&button);
                button
            };
            let (editor, line, kept) = (self.clone(), notice.clone(), key.clone());
            let values = copy.clone();
            on(&choice("放回來"), "click", move |_: MouseEvent| {
                for (name, kept) in KEPT {
                    let field = editor.form.one(&format!("[name={name}]"));
                    if let (Some(field), Some(value)) = (field, member(&values, kept).as_string()) {
                        field.set_value(&value);
                        crate::forms::fit(&field);
                    }
                }
                editor.source.typed();
                if kept != editor.key {
                    Store::Local.remove(&kept);
                }
                line.remove();
            })
            .forever();
            let line = notice.clone();
            on(&choice("不要了"), "click", move |_: MouseEvent| {
                Store::Local.remove(&key);
                line.remove();
            })
            .forever();
            let _ = self.problem.before_with_node_1(&notice);
            return;
        }
    }
}
