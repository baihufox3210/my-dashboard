//! The page as readers will see it, next to the text it is made of.

use crate::pictures;
use baihu_core::markdown::{Options, Picture, blocks};
use baihu_dom::web_sys::Element;
use baihu_dom::{Ext, make, window};
use std::cell::RefCell;

struct Piece {
    line: usize,
    html: String,
    /// The elements of this piece. Usually one; pictures in a row are several.
    parts: Vec<Element>,
}

pub struct Preview {
    root: Element,
    pieces: RefCell<Vec<Piece>>,
}

fn parts(html: &str) -> Vec<Element> {
    let holder = make("div", "");
    holder.set_inner_html(html);
    let list = holder.children();
    (0..list.length()).filter_map(|index| list.item(index)).collect()
}

fn pieces(source: &str) -> Vec<Piece> {
    let site = window().location().origin().unwrap_or_default();
    let options = Options { site: &site, picture: &pictures::known };
    blocks(source, &options).into_iter().map(|block| Piece { line: block.line, html: block.html, parts: Vec::new() }).collect()
}

impl Preview {
    /// Takes over what the server printed for the same text.
    pub fn attach(root: Element, source: &str) -> Self {
        for picture in root.all("img") {
            let size = |name: &str| picture.attr(name).and_then(|size| size.parse().ok()).unwrap_or(0);
            let src = picture.attr("src").unwrap_or_default();
            let known = Picture { srcset: picture.attr("srcset").unwrap_or_default(), width: size("width"), height: size("height"), src };
            pictures::remember(&known.src.clone(), known);
        }
        let mut printed = root.all(":scope > *").into_iter();
        let mut pieces = pieces(source);
        for piece in &mut pieces {
            piece.parts = printed.by_ref().take(parts(&piece.html).len()).collect();
        }
        Self { root, pieces: RefCell::new(pieces) }
    }

    /// Exchanges the pieces that changed and leaves the others alone.
    pub fn draw(&self, source: &str) {
        let mut new = pieces(source);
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
    pub fn follow(&self, line: f64, y: f64) {
        if self.scrolls() {
            self.root.set_scroll_top((self.place(line) - (y - self.root.get_bounding_client_rect().top())).round() as i32);
        }
    }

    /// The same, unless the line can be seen already.
    pub fn reveal(&self, line: f64, y: f64) {
        if !self.scrolls() {
            return;
        }
        let at = self.place(line) - f64::from(self.root.scroll_top());
        if at < 0.0 || at > f64::from(self.root.client_height()) - 60.0 {
            self.follow(line, y);
        }
    }
}
