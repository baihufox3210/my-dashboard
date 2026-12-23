//! Moves the page from what it was to what it becomes by fading pictures of it.

use baihu_dom::js_sys::{Function, Promise, Reflect};
use baihu_dom::wasm_bindgen::closure::Closure;
use baihu_dom::wasm_bindgen::{JsCast, JsValue};
use baihu_dom::wasm_bindgen_futures::JsFuture;
use baihu_dom::web_sys::{Animation, MouseEvent};
use baihu_dom::{Ext, animate, calm, document, member, on, root, spawn};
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
    root().class("live", false);
    let there = move || {
        change();
        root().class("live", true);
    };
    let running = start.call1(&document, &Closure::once_into_js(there)).ok()?;
    LATEST.set(Some(running.clone()));
    // They fail when another change starts before this one is over, which is fine.
    let moving = running.clone();
    spawn(async move {
        let lighter = if reached(&moving, "ready").await { lighten() } else { Vec::new() };
        reached(&moving, "finished").await;
        // Without this they would hold the parts of the next change where these came to rest.
        lighter.iter().for_each(Animation::cancel);
        if LATEST.with_borrow(|latest| latest.as_ref() == Some(&moving)) {
            root().class("live", false);
        }
    });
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

async fn reached(running: &JsValue, moment: &str) -> bool {
    match promise(running, moment) {
        Some(promise) => JsFuture::from(promise).await.is_ok(),
        None => false,
    }
}

/// Browsers give a part that goes to another place a new size for every picture, and the page has
/// to work that out. Scaled from the size it had, it moves apart from the page.
fn lighten() -> Vec<Animation> {
    let mut lighter = Vec::new();
    for animation in document().get_animations() {
        let effect = member(&animation, "effect");
        let part = member(&effect, "pseudoElement").as_string().unwrap_or_default();
        if !part.starts_with("::view-transition-group") {
            continue;
        }
        let ask = |name: &str| member(&effect, name).dyn_into::<Function>().and_then(|ask| ask.call0(&effect)).unwrap_or_default();
        let (places, timing) = (ask("getKeyframes"), ask("getTiming"));
        let last = member(&places, "length").as_f64().unwrap_or(1.0) - 1.0;
        let (from, to) = (member(&places, "0"), member(&places, &last.to_string()));
        let text = |place: &JsValue, name: &str| member(place, name).as_string().unwrap_or_default();
        let size = |place: &JsValue, name: &str| text(place, name).trim_end_matches("px").parse::<f64>().ok();
        let grown = |name: &str| Some(size(&from, name)? / size(&to, name).filter(|size| *size > 0.0)?);
        let (Some(wide), Some(high)) = (grown("width"), grown("height")) else { continue };
        let (before, after) = (text(&from, "transform"), text(&to, "transform"));
        let still = before == after && wide == 1.0 && high == 1.0;
        let way = [("transform", vec![format!("{before} scale({wide},{high})"), after])];
        let long = member(&timing, "duration").as_f64().unwrap_or(250.0);
        let instead = if still { None } else { animate(&root(), &part, &way, long, &text(&from, "easing")) };
        if still || instead.is_some() {
            animation.unchecked_ref::<Animation>().cancel();
        }
        lighter.extend(instead);
    }
    lighter
}
