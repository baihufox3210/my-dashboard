//! A console that drops down from the top of the window, the way it does in games. Lines come
//! out, commands go in; what they do is up to whoever opens it.

use baihu_dom::wasm_bindgen::JsCast;
use baihu_dom::web_sys::{Element, Event, HtmlDialogElement, HtmlInputElement, KeyboardEvent, MouseEvent};
use baihu_dom::{Ext, body, from_html, make, on, window, within};
use std::cell::{Cell, RefCell};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Plain,
    Quiet,
    Strong,
    Bad,
    /// What was typed.
    Input,
}

pub type Run = fn(&'static Console, &str);
/// What the typed text could become: whole lines.
pub type Complete = fn(&str) -> Vec<String>;

pub struct Console {
    dialog: HtmlDialogElement,
    lines: Element,
    ask: Element,
    prompt: Element,
    input: HtmlInputElement,
    past: RefCell<Vec<String>>,
    at: Cell<usize>,
    /// Esc does not close it, as in vim or during a game.
    stuck: Cell<bool>,
    run: Run,
}

const CROSS: &str = "M3.4 2.3 8 6.9l4.6-4.6 1.1 1.1L9.1 8l4.6 4.6-1.1 1.1L8 9.1l-4.6 4.6-1.1-1.1L6.9 8 2.3 3.4z";

impl Console {
    /// There are two of these, made when they are first needed and kept for as long as the page.
    pub fn new(label: &str, run: Run, complete: Complete) -> Option<&'static Self> {
        let dialog = from_html(&format!(
            r#"<dialog class="console" aria-label="{label}"><div class="lines"><div role="log"></div><label class="ask"><span aria-hidden="true"></span><input aria-label="輸入指令" autocomplete="off" autocapitalize="off" autocorrect="off" spellcheck="false" enterkeyhint="go"></label></div><button type="button" class="leave" aria-label="關閉{label}"><svg viewBox="0 0 16 16" aria-hidden="true"><path d="{CROSS}"/></svg></button></dialog>"#
        ))?;
        let console: &'static Self = Box::leak(Box::new(Self {
            lines: dialog.one("[role=log]")?,
            ask: dialog.one(".ask")?,
            prompt: dialog.one(".ask span")?,
            input: dialog.one("input")?.dyn_into().ok()?,
            dialog: dialog.dyn_into().ok()?,
            past: RefCell::default(),
            at: Cell::new(0),
            stuck: Cell::new(false),
            run,
        }));
        on(&console.dialog, "keydown", move |event: KeyboardEvent| console.press(&event, complete)).forever();
        on(&console.dialog, "click", move |event: MouseEvent| {
            // A click beside a dialog is a click on it, only outside of its box.
            let outside = f64::from(event.client_y()) > console.dialog.get_bounding_client_rect().bottom();
            if outside || within(&event, ".leave, a").is_some() {
                console.close();
            } else if window().get_selection().ok().flatten().is_none_or(|selection| selection.is_collapsed()) {
                Ext::focus(&**console.input);
            }
        })
        .forever();
        // On a phone the keyboard covers the lower part of the page, and with it the prompt.
        if let Some(visible) = window().visual_viewport() {
            let fit = move || {
                if let Some(visible) = window().visual_viewport() {
                    console.dialog.css("max-height", &format!("{:.0}px", visible.height()));
                    console.scroll();
                }
            };
            fit();
            on(&visible, "resize", move |_: Event| fit()).forever();
        }
        body().add(&console.dialog);
        Some(console)
    }

    pub fn is_open(&self) -> bool {
        self.dialog.open()
    }

    pub fn open(&self) {
        if !self.is_open() {
            let _ = self.dialog.show_modal();
        }
        Ext::focus(&**self.input);
        self.scroll();
    }

    pub fn close(&self) {
        self.dialog.close();
    }

    /// Changes what stands in front of the line, and whether Esc still leaves.
    pub fn ask(&self, prompt: &str, stuck: bool) {
        self.prompt.say(prompt);
        self.stuck.set(stuck);
    }

    pub fn print(&self, tone: Tone, text: &str) {
        let line = make(
            "p",
            match tone {
                Tone::Plain => "",
                Tone::Quiet => "faint",
                Tone::Strong => "strong",
                Tone::Bad => "bad",
                Tone::Input => "typed",
            },
        );
        line.say(text);
        self.lines.add(&line);
        self.scroll();
    }

    /// A line that is also a link, for people without a keyboard.
    pub fn print_link(&self, text: &str, address: &str) {
        let (line, link) = (make("p", ""), make("a", ""));
        link.set("href", address);
        link.say(text);
        line.add(&link);
        self.lines.add(&line);
        self.scroll();
    }

    pub fn clear(&self) {
        self.lines.set_text_content(None);
    }

    pub fn past(&self) -> Vec<String> {
        self.past.borrow().clone()
    }

    /// Puts a game where the prompt was.
    pub fn stage(&self, game: &Element) {
        self.stuck.set(true);
        self.ask.show(false);
        let _ = self.ask.after_with_node_1(game);
        // Keys have to land somewhere that is not a text field.
        self.dialog.set("tabindex", "-1");
        Ext::focus(&**self.dialog);
        self.scroll();
    }

    pub fn unstage(&self) {
        if let Some(game) = self.dialog.one(".game") {
            game.remove();
        }
        self.stuck.set(false);
        self.ask.show(true);
        Ext::focus(&**self.input);
        self.scroll();
    }

    pub fn scroll(&self) {
        if let Some(lines) = self.dialog.one(".lines") {
            lines.set_scroll_top(lines.scroll_height());
        }
    }

    fn press(&'static self, event: &KeyboardEvent, complete: Complete) {
        // While Chinese is being put together, Enter and the arrows belong to that.
        if event.is_composing() {
            return;
        }
        match event.key().as_str() {
            "Escape" => {
                event.prevent_default();
                if !self.stuck.get() {
                    self.close();
                }
            }
            "Enter" if within(event, "input").is_some() => {
                event.prevent_default();
                let line = self.input.value();
                self.input.set_value("");
                self.print(Tone::Input, &format!("{} {line}", self.prompt.words()));
                if !line.trim().is_empty() {
                    let count = {
                        let mut past = self.past.borrow_mut();
                        past.push(line.clone());
                        past.len()
                    };
                    self.at.set(count);
                    (self.run)(self, &line);
                }
            }
            "ArrowUp" => {
                event.prevent_default();
                self.recall(self.at.get().saturating_sub(1));
            }
            "ArrowDown" => {
                event.prevent_default();
                self.recall(self.at.get() + 1);
            }
            "Tab" => {
                event.prevent_default();
                let typed = self.input.value();
                let options = complete(&typed);
                match options.as_slice() {
                    [] => {}
                    [only] => self.input.set_value(only),
                    several => {
                        let shared = shared_start(several);
                        if shared.len() > typed.len() {
                            self.input.set_value(&shared);
                        } else {
                            let last = |line: &String| line.trim_end().rsplit(' ').next().unwrap_or_default().to_owned();
                            self.print(Tone::Quiet, &several.iter().map(last).collect::<Vec<_>>().join("  "));
                        }
                    }
                }
            }
            "l" if event.ctrl_key() => {
                event.prevent_default();
                self.clear();
            }
            _ => {}
        }
    }

    fn recall(&self, at: usize) {
        let past = self.past.borrow();
        let at = at.min(past.len());
        self.at.set(at);
        self.input.set_value(past.get(at).map_or("", String::as_str));
    }
}

/// How far all of them are the same.
fn shared_start(lines: &[String]) -> String {
    let Some((first, rest)) = lines.split_first() else { return String::new() };
    let mut shared = first.as_str();
    for line in rest {
        while !line.starts_with(shared) {
            let mut letters = shared.chars();
            letters.next_back();
            shared = letters.as_str();
        }
    }
    shared.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn completes_as_far_as_it_is_clear() {
        let lines = |list: &[&str]| list.iter().map(|line| (*line).to_owned()).collect::<Vec<_>>();
        assert_eq!(shared_start(&lines(&["snake ", "snap "])), "sna");
        assert_eq!(shared_start(&lines(&["cd 作品", "cd 作者"])), "cd 作");
        assert_eq!(shared_start(&lines(&["a", "b"])), "");
        assert_eq!(shared_start(&[]), "");
    }
}
