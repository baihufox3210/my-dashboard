//! Timers, animation and waiting.

use crate::window;
use js_sys::{Function, Promise};
use std::cell::RefCell;
use std::future::Future;
use std::rc::Rc;
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use wasm_bindgen_futures::JsFuture;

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
