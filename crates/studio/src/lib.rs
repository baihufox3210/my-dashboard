//! Writing, uploading and sorting in the browser. Without it the admin pages are plain forms
//! that do the same.

mod edit;
mod editor;
mod forms;
mod introduction;
mod lists;
mod pictures;
mod preview;
mod source;

use baihu_dom::wasm_bindgen::{self, prelude::wasm_bindgen};

#[wasm_bindgen(start)]
fn start() {
    baihu_dom::explain_panics();
    source::start();
    pictures::start();
    forms::start();
    editor::start();
    introduction::start();
    lists::start();
}
