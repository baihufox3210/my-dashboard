//! Whether something can be seen.

use js_sys::Array;
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_sys::{Element, IntersectionObserver, IntersectionObserverEntry, IntersectionObserverInit};

/// Stops watching when it is dropped.
#[must_use = "nobody watches any more when this is dropped"]
pub struct Sight {
    observer: IntersectionObserver,
    _closure: Closure<dyn FnMut(Array, IntersectionObserver)>,
}

impl Drop for Sight {
    fn drop(&mut self) {
        self.observer.disconnect();
    }
}

/// Calls `work` once, when some of an element can be seen. `margin` moves the edges of the window
/// for this, written like in CSS.
pub fn seen(element: &Element, margin: &str, work: impl FnOnce() + 'static) -> Option<Sight> {
    let mut work = Some(work);
    let closure = Closure::<dyn FnMut(Array, IntersectionObserver)>::new(move |seen: Array, observer: IntersectionObserver| {
        if seen.iter().any(|entry| entry.unchecked_into::<IntersectionObserverEntry>().is_intersecting()) {
            observer.disconnect();
            if let Some(work) = work.take() {
                work();
            }
        }
    });
    let how = IntersectionObserverInit::new();
    how.set_root_margin(margin);
    let observer = IntersectionObserver::new_with_options(closure.as_ref().unchecked_ref(), &how).ok()?;
    observer.observe(element);
    Some(Sight { observer, _closure: closure })
}
