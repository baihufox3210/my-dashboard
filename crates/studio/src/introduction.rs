//! The introduction: code, the page it makes next to it, and saving without leaving.

use crate::forms::{explain, warn};
use crate::preview::Desk;
use crate::{pictures, source};
use baihu_core::markdown::{self, Block};
use baihu_core::story::{Options, Story, unknown};
use baihu_dom::js_sys::{Array, Object};
use baihu_dom::wasm_bindgen::JsCast;
use baihu_dom::web_sys::{Element, HtmlFormElement, KeyboardEvent, SubmitEvent};
use baihu_dom::{Ext, Reply, document, find, find_all, member, on, parse, spawn, submit, window};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

thread_local! {
    /// What there is to show about accounts on GitHub.
    static ACCOUNTS: RefCell<HashMap<String, String>> = RefCell::default();
}

struct Introduction {
    form: HtmlFormElement,
    desk: Rc<Desk>,
    state: Element,
    problem: Element,
    unsaved: Rc<Cell<bool>>,
    saving: Cell<bool>,
}

pub fn start() {
    let Some(form) = find("form[data-introduction]").and_then(|form| form.dyn_into::<HtmlFormElement>().ok()) else { return };
    for figures in find_all("template[data-github]") {
        know(figures.attr("data-github").unwrap_or_default(), figures.inner_html());
    }
    let (Some(source), Some(state), Some(problem)) = (source::of(&form), form.one(".state"), form.one(".problem")) else { return };
    let Some(desk) = Desk::attach(&form, source, read, |_| ()) else { return };
    let introduction = Rc::new(Introduction { unsaved: warn(&form), form: form.clone(), desk, state, problem, saving: Cell::new(false) });
    on(&form, "submit", move |event: SubmitEvent| {
        event.prevent_default();
        if !introduction.saving.replace(true) {
            spawn(introduction.clone().save());
        }
    })
    .forever();
    on(&document(), "keydown", move |event: KeyboardEvent| {
        if (event.meta_key() || event.ctrl_key()) && event.key().eq_ignore_ascii_case("s") {
            event.prevent_default();
            let _ = form.request_submit();
        }
    })
    .forever();
}

fn know(account: String, figures: String) {
    ACCOUNTS.with_borrow_mut(|accounts| accounts.insert(account, figures));
}

fn read(source: &str) -> Vec<Block> {
    let site = window().location().origin().unwrap_or_default();
    let known = |login: &str| ACCOUNTS.with_borrow(|accounts| accounts.get(&login.to_ascii_lowercase()).cloned());
    let options = Options {
        page: markdown::Options { site: &site, picture: &pictures::known },
        github: &|login| Some(known(login).unwrap_or_else(|| unknown(login))),
    };
    Story::read(source, &options).blocks
}

impl Introduction {
    async fn save(self: Rc<Self>) {
        self.state.say("存檔中…");
        let reply = submit(&self.form, None).await;
        self.saving.set(false);
        match reply {
            Ok(reply) if reply.ok => self.saved(&reply),
            reply => {
                self.unsaved.set(true);
                self.state.say("還沒存到。");
                explain(&self.problem, &reply);
                self.problem.scroll_into_view_with_bool(false);
            }
        }
    }

    fn saved(&self, reply: &Reply) {
        self.state.say("存好了。");
        self.problem.set_inner_html("");
        // The server may have asked GitHub for something new.
        if let Ok(accounts) = member(&parse(&reply.text), "github").dyn_into::<Object>() {
            for entry in Object::entries(&accounts).iter() {
                let words = |at: u32| entry.unchecked_ref::<Array>().get(at).as_string().unwrap_or_default();
                know(words(0), words(1));
            }
        }
        self.desk.draw_soon();
    }
}
