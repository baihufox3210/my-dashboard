//! The page as readers will see it, next to the text it is made of.

use crate::pictures;
use crate::source::Source;
use baihu_core::markdown::{Block, Picture};
use baihu_dom::web_sys::{Element, Event, EventTarget, MouseEvent};
use baihu_dom::{Ext, document, frames, make, on, window, within};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// Makes a page in pieces out of what was written.
type Read = Box<dyn Fn(&str) -> Vec<Block>>;

struct Piece {
    line: usize,
    html: String,
    /// The elements of this piece. Usually one; pictures in a row are several.
    parts: Vec<Element>,
}

struct Preview {
    root: Element,
    read: Read,
    pieces: RefCell<Vec<Piece>>,
}

fn parts(html: &str) -> Vec<Element> {
    let holder = make("div", "");
    holder.set_inner_html(html);
    let list = holder.children();
    (0..list.length()).filter_map(|index| list.item(index)).collect()
}

impl Preview {
    /// Takes over what the server printed for the same text.
    fn attach(root: Element, read: Read, source: &str) -> Self {
        for picture in root.all("img") {
            let size = |name: &str| picture.attr(name).and_then(|size| size.parse().ok()).unwrap_or(0);
            let src = picture.attr("src").unwrap_or_default();
            let known = Picture { srcset: picture.attr("srcset").unwrap_or_default(), width: size("width"), height: size("height"), src };
            pictures::remember(&known.src.clone(), known);
        }
        let preview = Self { read, pieces: RefCell::default(), root };
        let mut printed = preview.root.all(":scope > *").into_iter();
        let mut pieces = preview.pieces(source);
        for piece in &mut pieces {
            piece.parts = printed.by_ref().take(parts(&piece.html).len()).collect();
        }
        preview.pieces.replace(pieces);
        preview
    }

    fn pieces(&self, source: &str) -> Vec<Piece> {
        (self.read)(source).into_iter().map(|block| Piece { line: block.line, html: block.html, parts: Vec::new() }).collect()
    }

    /// Exchanges the pieces that changed and leaves the others alone.
    fn draw(&self, source: &str) {
        let mut new = self.pieces(source);
        let mut old = self.pieces.borrow_mut();
        let first = old.iter().zip(&new).take_while(|(old, new)| old.html == new.html).count();
        let shorter = old.len().min(new.len()) - first;
        let last = old.iter().rev().zip(new.iter().rev()).take(shorter).take_while(|(old, new)| old.html == new.html).count();
        let (old_end, new_end) = (old.len() - last, new.len() - last);
        let next = old[old_end..].iter().find_map(|piece| piece.parts.first().cloned());
        for piece in &old[first..old_end] {
            piece.parts.iter().for_each(Element::remove);
        }
        for piece in &mut new[first..new_end] {
            piece.parts = parts(&piece.html);
            for part in &piece.parts {
                let _ = self.root.insert_before(part, next.as_deref());
            }
        }
        for (index, piece) in new.iter_mut().enumerate() {
            if index < first {
                piece.parts = std::mem::take(&mut old[index].parts);
            } else if index >= new_end {
                piece.parts = std::mem::take(&mut old[old_end + index - new_end].parts);
            }
        }
        *old = new;
    }

    /// Whether the preview scrolls by itself, which it does when it stands next to the text.
    fn scrolls(&self) -> bool {
        self.root.scroll_height() > self.root.client_height() + 1
    }

    /// Where a line of the source is in the preview, counted from the start of its content.
    fn place(&self, line: f64) -> f64 {
        let pieces = self.pieces.borrow();
        let origin = self.root.get_bounding_client_rect().top() - f64::from(self.root.scroll_top());
        let top = |piece: &Piece| piece.parts.first().map_or(0.0, |part| part.get_bounding_client_rect().top() - origin);
        let next = pieces.partition_point(|piece| piece.line as f64 <= line);
        let (from, start) = next.checked_sub(1).map_or((0.0, 0.0), |index| (pieces[index].line as f64, top(&pieces[index])));
        let (to, end) =
            pieces.get(next).map_or((from + 1.0, f64::from(self.root.scroll_height())), |piece| (piece.line as f64, top(piece)));
        start + (end - start) * ((line - from) / (to - from).max(1.0)).clamp(0.0, 1.0)
    }

    /// Brings a line to the height it has in the text beside it.
    fn follow(&self, line: f64, y: f64) {
        if self.scrolls() {
            self.root.set_scroll_top((self.place(line) - (y - self.root.get_bounding_client_rect().top())).round() as i32);
        }
    }

    /// The same, unless the line can be seen already.
    fn reveal(&self, line: f64, y: f64) {
        if !self.scrolls() {
            return;
        }
        let at = self.place(line) - f64::from(self.root.scroll_top());
        if at < 0.0 || at > f64::from(self.root.client_height()) - 60.0 {
            self.follow(line, y);
        }
    }
}

/// The text and the page it makes, which stay together.
pub struct Desk {
    source: Rc<Source>,
    preview: Preview,
    /// Told about the text whenever the page is drawn.
    drawn: Box<dyn Fn(&str)>,
    drawing: Cell<bool>,
    scrolling: Cell<bool>,
}

impl Desk {
    pub fn attach(
        form: &Element,
        source: Rc<Source>,
        read: impl Fn(&str) -> Vec<Block> + 'static,
        drawn: impl Fn(&str) + 'static,
    ) -> Option<Rc<Self>> {
        let desk = Rc::new(Self {
            preview: Preview::attach(form.one("[data-preview]")?, Box::new(read), &source.text()),
            source,
            drawn: Box::new(drawn),
            drawing: Cell::new(false),
            scrolling: Cell::new(false),
        });
        let shared = desk.clone();
        on(&desk.source.field, "input", move |_: Event| shared.draw_soon()).forever();
        let shared = desk.clone();
        on(&document(), "selectionchange", move |_: Event| shared.keep_up()).forever();
        // On wide screens the text scrolls on its own plane, on others with the window.
        let mut moving: Vec<(EventTarget, &str)> = vec![(window().into(), "scroll"), (window().into(), "resize")];
        moving.extend(form.one(".stage").map(|stage| (stage.into(), "scroll")));
        for (what, kind) in moving {
            let shared = desk.clone();
            on(&what, kind, move |_: Event| shared.follow_soon()).forever();
        }
        switch(form);
        Some(desk)
    }

    /// Shows the line that somebody writes on.
    fn keep_up(&self) {
        if let Some((row, y)) = self.source.caret() {
            self.preview.reveal(row as f64, y);
        }
    }

    fn follow_soon(self: &Rc<Self>) {
        if self.scrolling.replace(true) {
            return;
        }
        let desk = self.clone();
        frames(move |_| {
            desk.scrolling.set(false);
            let y = window().inner_height().ok().and_then(|height| height.as_f64()).unwrap_or(800.0) * 0.4;
            desk.preview.follow(desk.source.line_at(y), y);
            false
        });
    }

    pub fn draw_soon(self: &Rc<Self>) {
        if self.drawing.replace(true) {
            return;
        }
        let desk = self.clone();
        frames(move |_| {
            desk.drawing.set(false);
            let text = desk.source.text();
            desk.preview.draw(&text);
            desk.keep_up();
            (desk.drawn)(&text);
            false
        });
    }
}

/// Smaller screens have no room for the text and the preview, so there is a switch.
fn switch(form: &Element) {
    let Some(views) = form.one(".views") else { return };
    views.show(true);
    form.set("data-show", "write");
    let form = form.clone();
    on(&views.clone(), "click", move |event: MouseEvent| {
        let Some(chosen) = within(&event, "[data-show]").and_then(|button| button.attr("data-show")) else { return };
        form.set("data-show", &chosen);
        for button in views.all("[data-show]") {
            button.set("aria-pressed", if button.attr("data-show").as_ref() == Some(&chosen) { "true" } else { "false" });
        }
    })
    .forever();
}
