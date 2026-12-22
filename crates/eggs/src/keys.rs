//! Things typed or clicked outside of forms.

use crate::achievements::unlock;
use crate::effects::{Effect, play};
use crate::terminal;
use baihu_dom::web_sys::{KeyboardEvent, MouseEvent};
use baihu_dom::{document, now, on, say, typing, window, within};
use std::cell::{Cell, RefCell};

const KONAMI: [&str; 10] = ["ArrowUp", "ArrowUp", "ArrowDown", "ArrowDown", "ArrowLeft", "ArrowRight", "ArrowLeft", "ArrowRight", "b", "a"];
const WORDS: [(&str, Effect); 5] =
    [("fox", Effect::Fox), ("sus", Effect::Sus), ("nyan", Effect::Nyan), ("67", Effect::SixSeven), ("rust", Effect::Crab)];
const TAPS_WANTED: u32 = 7;

thread_local! {
    static TYPED: RefCell<String> = RefCell::default();
    static KONAMI_AT: Cell<usize> = const { Cell::new(0) };
    /// Clicks on the name of the site in a row, and when the last one was.
    static TAPS: Cell<(u32, i64)> = const { Cell::new((0, 0)) };
}

pub fn start() {
    on(&window(), "keydown", |event: KeyboardEvent| {
        let key = event.key();
        if key.eq_ignore_ascii_case("k") && (event.ctrl_key() || event.meta_key()) {
            event.prevent_default();
            terminal::toggle();
        } else if typing() || event.ctrl_key() || event.meta_key() || event.alt_key() {
        } else if key == "`" {
            event.prevent_default();
            terminal::open();
        } else {
            follow(&key);
        }
    })
    .forever();
    on(&document(), "click", |event: MouseEvent| {
        if within(&event, ".mark").is_some() {
            tap();
        } else if within(&event, "[data-rickroll]").is_some() {
            unlock("rickroll");
        }
    })
    .forever();
}

fn follow(key: &str) {
    let key = if key.chars().count() == 1 { key.to_lowercase() } else { key.to_owned() };
    let word = TYPED.with_borrow_mut(|typed| {
        typed.push_str(if key.chars().count() == 1 { &key } else { " " });
        while typed.chars().count() > 8 {
            typed.remove(0);
        }
        let word = WORDS.iter().find(|(word, _)| typed.ends_with(word));
        if word.is_some() {
            typed.clear();
        }
        word
    });
    if let Some((_, effect)) = word {
        play(*effect);
    }
    let at = KONAMI_AT.get();
    let at = if key == KONAMI[at] {
        at + 1
    } else if at == 2 && key == KONAMI[0] {
        // A third ↑ is still two of them in a row.
        2
    } else {
        usize::from(key == KONAMI[0])
    };
    KONAMI_AT.set(at % KONAMI.len());
    if at == KONAMI.len() {
        play(Effect::Petals);
    }
}

/// The way to the developer options of a phone.
fn tap() {
    let (count, last) = TAPS.get();
    let count = if now() - last < 1_500 { count + 1 } else { 1 };
    TAPS.set((count % TAPS_WANTED, now()));
    if count == TAPS_WANTED {
        unlock("developer");
        say("你現在是開發人員了！");
        terminal::open();
    } else if count >= 4 {
        say(&format!("再點 {} 次即可成為開發人員", TAPS_WANTED - count));
    }
}
