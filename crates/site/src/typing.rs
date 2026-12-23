//! The terminal of the introduction is typed when somebody sees it for the first time. The styles
//! do that (`.shell[data-live]`); this says when.

use crate::opening;
use baihu_dom::{Ext, Sight, calm, find, rest, seen, sleep, spawn};
use std::cell::{Cell, RefCell};

/// The page is still coming in when the first of it can be seen.
const ARRIVING: i32 = 350;

thread_local! {
    static TYPED: Cell<bool> = const { Cell::new(false) };
    static SIGHT: RefCell<Option<Sight>> = const { RefCell::new(None) };
}

/// Hides what is not typed yet, before anybody can see the page.
pub fn wait() {
    if !TYPED.get()
        && !calm()
        && let Some(shell) = find("#main .shell")
        // The one next to the code that makes it changes while somebody writes.
        && shell.closest("[data-preview]").is_ok_and(|preview| preview.is_none())
    {
        shell.set("data-live", "wait");
    }
}

pub fn opened() {
    SIGHT.take();
    let Some(shell) = find("#main .shell[data-live=wait]").filter(|_| !opening::covers()) else { return };
    let typed = shell.clone();
    let sight = seen(&shell, "0px 0px -20%", move || {
        TYPED.set(true);
        spawn(async move {
            sleep(ARRIVING).await;
            typed.set("data-live", "run");
            rest(&typed).await;
            typed.unset("data-live");
        });
    });
    if sight.is_none() {
        shell.unset("data-live");
    }
    SIGHT.set(sight);
}
