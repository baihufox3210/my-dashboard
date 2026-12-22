//! Moves the page from what it was to what it becomes by fading pictures of it.

use baihu_dom::js_sys::{Function, Promise, Reflect};
use baihu_dom::wasm_bindgen::closure::Closure;
use baihu_dom::wasm_bindgen::{JsCast, JsValue};
use baihu_dom::wasm_bindgen_futures::JsFuture;
use baihu_dom::web_sys::{Animation, MouseEvent};
use baihu_dom::{Ext, calm, document, member, on, root, spawn};
use std::cell::RefCell;

/// How many times faster a movement goes once somebody clicks.
const HURRY: f64 = 6.0;

thread_local! {
    /// The latest movement.
    static LATEST: RefCell<Option<JsValue>> = const { RefCell::new(None) };
}

pub fn start() {
    // As long as the page is a picture, no click reaches what is on it, only the root.
    on(&document(), "click", |event: MouseEvent| {
        if event.target().as_ref() == Some(root().as_ref()) {
            spawn(pass_on(event));
        }
    })
    .forever();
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
    LATEST.set(Some(running.clone()));
    // They fail when another change starts before this one is over, which is fine.
    for moment in ["ready", "finished"] {
        let running = running.clone();
        spawn(async move { reached(&running, moment).await });
    }
    reached(&running, "updateCallbackDone").await;
    promise(&running, "finished")
}

/// Nobody has to wait for a movement to be over: it hurries to its end, and the click goes to
/// what is there by then.
async fn pass_on(click: MouseEvent) {
    let mut last = None;
    while let Some(running) = LATEST.with_borrow(Clone::clone).filter(|running| last.as_ref() != Some(running)) {
        reached(&running, "ready").await;
        for animation in document().get_animations() {
            let part = member(&member(&animation, "effect"), "pseudoElement").as_string();
            if part.is_some_and(|part| part.starts_with("::view-transition")) {
                animation.unchecked_ref::<Animation>().update_playback_rate(HURRY);
            }
        }
        reached(&running, "finished").await;
        last = Some(running);
    }
    let under = document().element_from_point(click.client_x() as f32, click.client_y() as f32);
    let Some(under) = under.filter(|under| !under.is_same_node(Some(&root()))) else { return };
    if let Ok(Some(field)) = under.closest("input,textarea,select") {
        field.focus();
    }
    if let Ok(again) = MouseEvent::new_with_mouse_event_init_dict("click", click.unchecked_ref()) {
        let _ = under.dispatch_event(&again);
    }
}

fn promise(running: &JsValue, moment: &str) -> Option<Promise> {
    member(running, moment).dyn_into().ok()
}

async fn reached(running: &JsValue, moment: &str) {
    if let Some(promise) = promise(running, moment) {
        let _ = JsFuture::from(promise).await;
    }
}
