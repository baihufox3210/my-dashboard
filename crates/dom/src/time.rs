//! Timers, animation and waiting.

use crate::{member, window};
use js_sys::{Array, Function, Object, Promise, Reflect};
use std::cell::RefCell;
use std::future::Future;
use std::rc::Rc;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::{Animation, Element};

pub fn spawn(work: impl Future<Output = ()> + 'static) {
    wasm_bindgen_futures::spawn_local(work);
}

pub async fn sleep(milliseconds: i32) {
    let promise = Promise::new(&mut |done, _| {
        let _ = window().set_timeout_with_callback_and_timeout_and_arguments_0(&done, milliseconds);
    });
    let _ = JsFuture::from(promise).await;
}

/// Waits until the browser is about to repaint.
pub async fn repaint() {
    let promise = Promise::new(&mut |done, _| {
        let _ = window().request_animation_frame(&done);
    });
    let _ = JsFuture::from(promise).await;
}

/// Stops when it is dropped.
#[must_use = "the timer is stopped when this is dropped; use `forever` to keep it"]
pub struct Timer {
    id: i32,
    repeats: bool,
    _closure: Closure<dyn FnMut()>,
}

impl Timer {
    pub fn forever(self) {
        std::mem::forget(self);
    }
}

impl Drop for Timer {
    fn drop(&mut self) {
        if self.repeats { window().clear_interval_with_handle(self.id) } else { window().clear_timeout_with_handle(self.id) }
    }
}

pub fn after(milliseconds: i32, work: impl FnOnce() + 'static) -> Timer {
    let mut work = Some(work);
    let closure = Closure::<dyn FnMut()>::new(move || {
        if let Some(work) = work.take() {
            work();
        }
    });
    let id = window().set_timeout_with_callback_and_timeout_and_arguments_0(function(&closure), milliseconds).unwrap_or_default();
    Timer { id, repeats: false, _closure: closure }
}

pub fn every(milliseconds: i32, work: impl FnMut() + 'static) -> Timer {
    let closure = Closure::<dyn FnMut()>::new(work);
    let id = window().set_interval_with_callback_and_timeout_and_arguments_0(function(&closure), milliseconds).unwrap_or_default();
    Timer { id, repeats: true, _closure: closure }
}

fn function<T: ?Sized>(closure: &Closure<T>) -> &Function {
    closure.as_ref().unchecked_ref()
}

/// Takes an element, or a pseudo-element of it if `part` names one, through some values of its
/// styles. It stays at the last ones until the animation is cancelled. As long as those styles are
/// `transform` and `opacity`, or a colour in Firefox, the browser does this apart from the page,
/// whatever the page is busy with, and as often as the screen allows.
pub fn animate(element: &Element, part: &str, styles: &[(&str, Vec<String>)], milliseconds: f64, easing: &str) -> Option<Animation> {
    let (places, how) = (Object::new(), Object::new());
    let set = |object: &Object, name: &str, value: &JsValue| drop(Reflect::set(object, &name.into(), value));
    for (name, values) in styles {
        set(&places, name, &values.iter().map(JsValue::from).collect::<Array>());
    }
    set(&how, "duration", &milliseconds.into());
    set(&how, "easing", &easing.into());
    set(&how, "fill", &"forwards".into());
    if !part.is_empty() {
        set(&how, "pseudoElement", &part.into());
    }
    let animate: Function = member(element, "animate").dyn_into().ok()?;
    animate.call2(element, &places, &how).ok()?.dyn_into().ok()
}

/// Waits until an animation has come to its end or was cancelled.
pub async fn finished(animation: &Animation) {
    if let Ok(end) = animation.finished() {
        let _ = JsFuture::from(end).await;
    }
}

/// Waits until everything that moves within an element by now has come to its end.
pub async fn rest(element: &Element) {
    let (how, ends) = (Object::new(), Array::new());
    let _ = Reflect::set(&how, &"subtree".into(), &true.into());
    if let Ok(ask) = member(element, "getAnimations").dyn_into::<Function>()
        && let Ok(moving) = ask.call1(element, &how).and_then(|moving| moving.dyn_into::<Array>())
    {
        for animation in moving.iter() {
            ends.push(&member(&animation, "finished"));
        }
    }
    let _ = JsFuture::from(Promise::all_settled(&ends)).await;
}

type Frame = Rc<RefCell<Option<Closure<dyn FnMut(f64)>>>>;

/// Calls `draw` before every repaint, with the time in milliseconds, for as long as it returns
/// `true`.
pub fn frames(mut draw: impl FnMut(f64) -> bool + 'static) {
    let holder: Frame = Rc::default();
    let next = holder.clone();
    *holder.borrow_mut() = Some(Closure::new(move |at| {
        if draw(at) {
            request(&next);
        } else {
            // wasm-bindgen waits with freeing a closure until it has returned.
            next.borrow_mut().take();
        }
    }));
    request(&holder);
}

fn request(frame: &Frame) {
    if let Some(closure) = frame.borrow().as_ref() {
        let _ = window().request_animation_frame(function(closure));
    }
}
