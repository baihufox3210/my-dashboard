//! The field for Markdown: line numbers, softer signs, the `/` menu, the bar for selected words,
//! and pictures that are pasted or dropped.
//!
//! The words on the screen are drawn behind the text field, one element per line, and the text
//! of the field itself is transparent. So lines can have numbers and colours, and it is known
//! where every character is.

use crate::edit::{self, Around, Block, COMMANDS, Command, Edit, Mark, Slash};
use crate::pictures;
use baihu_core::markdown::Picture;
use baihu_dom::wasm_bindgen::JsCast;
use baihu_dom::web_sys::{
    ClipboardEvent, CompositionEvent, DragEvent, Element, Event, EventInit, File, FocusEvent, HtmlDocument, HtmlInputElement,
    HtmlTextAreaElement, KeyboardEvent, MouseEvent, Node, PointerEvent,
};
use baihu_dom::{Ext, document, from_html, make, on, random_code, say, sleep, spawn, window, within};
use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::Rc;

const PHONE: &str = "(pointer: coarse)";

struct Row {
    text: String,
    around: Around,
    element: Element,
}

#[derive(Default)]
struct Menu {
    slash: Option<Slash>,
    /// What the word after the `/` finds, as places in `COMMANDS`.
    found: Vec<usize>,
    chosen: usize,
    /// The `/` whose menu was closed with Esc.
    closed: Option<usize>,
}

pub struct Source {
    root: Element,
    pub field: HtmlTextAreaElement,
    lines: Element,
    rows: RefCell<Vec<Row>>,
    menu: RefCell<Menu>,
    list: Element,
    bar: Element,
    /// The selection whose bar was closed with Esc.
    bar_closed: RefCell<Option<Range<usize>>>,
    composing: Cell<bool>,
    /// The pointer is down, so the selection is not finished.
    holding: Cell<bool>,
    here: Cell<Option<usize>>,
    /// Whether this is the introduction, which knows more than posts do.
    introduction: bool,
}

/// How the browser counts characters.
fn units(text: &str) -> u32 {
    text.chars().map(|c| c.len_utf16() as u32).sum()
}

fn byte_at(text: &str, wanted: u32) -> usize {
    let mut passed = 0;
    for (at, c) in text.char_indices() {
        if passed >= wanted {
            return at;
        }
        passed += c.len_utf16() as u32;
    }
    text.len()
}

const BAR: [(&str, &str, &str); 12] = [
    ("text", "內文", "一般的文字"),
    ("h1", "大", "大標題"),
    ("h2", "中", "中標題"),
    ("h3", "小", "小標題"),
    ("quote", "引用", "引用"),
    ("list", "清單", "清單"),
    ("bold", "<b>B</b>", "粗體（Ctrl B）"),
    ("italic", "<em>I</em>", "斜體（Ctrl I）"),
    ("strike", "<s>S</s>", "刪除線"),
    ("code", "&lt;&gt;", "程式碼（Ctrl E）"),
    ("link", "連結", "連結（Ctrl K）"),
    ("spoiler", "<span class=\"veil\">暴雷</span>", "暴雷"),
];

enum Format {
    Block(Block),
    Mark(Mark),
    Link,
}

fn format_of(id: &str) -> Format {
    match id {
        "h1" => Format::Block(Block::Heading(1)),
        "h2" => Format::Block(Block::Heading(2)),
        "h3" => Format::Block(Block::Heading(3)),
        "quote" => Format::Block(Block::Quote),
        "list" => Format::Block(Block::List),
        "bold" => Format::Mark(Mark::Bold),
        "italic" => Format::Mark(Mark::Italic),
        "strike" => Format::Mark(Mark::Strike),
        "code" => Format::Mark(Mark::Code),
        "spoiler" => Format::Mark(Mark::Spoiler),
        "link" => Format::Link,
        _ => Format::Block(Block::Text),
    }
}

impl Source {
    pub fn attach(root: Element) -> Option<Rc<Self>> {
        let field: HtmlTextAreaElement = root.one("textarea")?.dyn_into().ok()?;
        let lines = make("div", "lines");
        lines.set("aria-hidden", "true");
        root.prepend_with_node_1(&lines).ok()?;
        let list = make("div", "slash");
        list.set("role", "listbox");
        list.set("aria-label", "插入");
        list.set_id(&format!("slash-{}", random_code(6)));
        list.show(false);
        let bar = make("div", "format");
        bar.set("role", "toolbar");
        bar.set("aria-label", "格式");
        bar.show(false);
        let mut buttons = String::new();
        for (index, (id, shown, title)) in BAR.iter().enumerate() {
            if index == 6 {
                buttons += "<i></i>";
            }
            buttons += &format!("<button type=\"button\" data-format=\"{id}\" title=\"{title}\" aria-label=\"{title}\">{shown}</button>");
        }
        bar.set_inner_html(&buttons);
        root.add(&list);
        root.add(&bar);
        field.set("aria-controls", &list.id());
        field.set("autocapitalize", "off");
        let source = Rc::new(Self {
            introduction: root.attr("data-markdown").as_deref() == Some("introduction"),
            root,
            field,
            lines,
            rows: RefCell::default(),
            menu: RefCell::default(),
            list,
            bar,
            bar_closed: RefCell::default(),
            composing: Cell::new(false),
            holding: Cell::new(false),
            here: Cell::new(None),
        });
        source.draw();
        source.root.class("lined", true);
        source.listen();
        Some(source)
    }

    pub fn text(&self) -> String {
        self.field.value()
    }

    fn selection(&self, text: &str) -> Range<usize> {
        let start = self.field.selection_start().ok().flatten().unwrap_or_default();
        let end = self.field.selection_end().ok().flatten().unwrap_or(start);
        let from = byte_at(text, start);
        from..from + byte_at(&text[from..], end - start)
    }

    fn active(&self) -> bool {
        document().active_element().is_some_and(|element| element.is_same_node(Some(&self.field)))
    }

    fn listen(self: &Rc<Self>) {
        let source = self.clone();
        on(&self.field, "input", move |_: Event| {
            source.draw();
            source.look();
        })
        .forever();
        let source = self.clone();
        on(&self.field, "keydown", move |event: KeyboardEvent| source.key(&event)).forever();
        let source = self.clone();
        on(&document(), "selectionchange", move |_: Event| {
            if source.active() {
                source.look();
            }
        })
        .forever();
        for kind in ["focus", "blur"] {
            let source = self.clone();
            on(&self.field, kind, move |_: FocusEvent| source.look()).forever();
        }
        let source = self.clone();
        on(&self.field, "compositionstart", move |_: CompositionEvent| {
            source.composing.set(true);
            source.look();
        })
        .forever();
        let source = self.clone();
        on(&self.field, "compositionend", move |_: CompositionEvent| {
            source.composing.set(false);
            source.draw();
            source.look();
        })
        .forever();
        let source = self.clone();
        on(&self.field, "pointerdown", move |_: PointerEvent| source.holding.set(true)).forever();
        for kind in ["pointerup", "pointercancel", "blur"] {
            let source = self.clone();
            on(&window(), kind, move |_: Event| {
                if source.holding.replace(false) {
                    source.look();
                }
            })
            .forever();
        }

        // Pressing a button must not take the caret out of the text.
        for popup in [&self.list, &self.bar] {
            on(popup, "mousedown", |event: MouseEvent| event.prevent_default()).forever();
        }
        let source = self.clone();
        on(&self.list, "click", move |event: MouseEvent| {
            if let Some(index) = within(&event, "[data-command]").and_then(|item| item.attr("data-command")?.parse().ok()) {
                source.choose(index);
            }
        })
        .forever();
        let source = self.clone();
        on(&self.list, "pointermove", move |event: PointerEvent| {
            if let Some(index) = within(&event, "[data-command]").and_then(|item| item.attr("data-command")?.parse::<usize>().ok()) {
                source.point_at(index);
            }
        })
        .forever();
        let source = self.clone();
        on(&self.bar, "click", move |event: MouseEvent| {
            if let Some(id) = within(&event, "[data-format]").and_then(|button| button.attr("data-format")) {
                source.format(&format_of(&id));
            }
        })
        .forever();

        let source = self.clone();
        on(&self.field, "paste", move |event: ClipboardEvent| source.paste(&event)).forever();
        let source = self.clone();
        on(&self.root, "dragover", move |event: DragEvent| {
            if pictures::drags_files(&event) {
                event.prevent_default();
                source.root.class("dropping", true);
                source.stand_on(source.row_at(event.client_y().into()));
            }
        })
        .forever();
        let source = self.clone();
        on(&self.root, "dragleave", move |event: DragEvent| {
            let into = event.related_target().and_then(|target| target.dyn_into::<Node>().ok());
            if !source.root.contains(into.as_ref()) {
                source.root.class("dropping", false);
            }
        })
        .forever();
        let source = self.clone();
        on(&self.root, "drop", move |event: DragEvent| {
            source.root.class("dropping", false);
            if !pictures::drags_files(&event) {
                return;
            }
            event.prevent_default();
            let files = pictures::files_of(event.data_transfer());
            // The pictures go below the line they are dropped on.
            let text = source.text();
            let row = source.row_at(event.client_y().into()).unwrap_or_default();
            let at = text.split('\n').take(row + 1).map(|line| line.len() + 1).sum::<usize>().saturating_sub(1).min(text.len());
            source.add_pictures(files, at..at);
        })
        .forever();
    }

    // Drawing.

    fn draw(&self) {
        let text = self.text();
        let mut next = Around::default();
        let new: Vec<(&str, Around)> = text
            .split('\n')
            .map(|line| {
                let around = next;
                next = around.after(line);
                (line, around)
            })
            .collect();
        let mut rows = self.rows.borrow_mut();
        let same = |row: &Row, new: &(&str, Around)| row.text == new.0 && row.around == new.1;
        let first = rows.iter().zip(&new).take_while(|(row, new)| same(row, new)).count();
        let shorter = rows.len().min(new.len()) - first;
        let last = rows.iter().rev().zip(new.iter().rev()).take(shorter).take_while(|(row, new)| same(row, new)).count();
        let (old_end, new_end) = (rows.len() - last, new.len() - last);
        let next = rows.get(old_end).map(|row| row.element.clone());
        for row in &rows[first..old_end] {
            row.element.remove();
        }
        let added: Vec<Row> = new[first..new_end]
            .iter()
            .map(|(line, around)| {
                let element = draw_line(line, *around);
                let before: Option<&Node> = next.as_deref();
                let _ = self.lines.insert_before(&element, before);
                Row { text: (*line).to_owned(), around: *around, element }
            })
            .collect();
        rows.splice(first..old_end, added);
        drop(rows);
        self.here.set(None);
    }

    /// Marks the line the caret is on.
    fn stand_on(&self, row: Option<usize>) {
        if self.here.get() == row {
            return;
        }
        for old in self.lines.all(".here") {
            old.class("here", false);
        }
        if let Some(row) = row.and_then(|row| self.rows.borrow().get(row).map(|row| row.element.clone())) {
            row.class("here", true);
        }
        self.here.set(row);
    }

    fn row_at(&self, y: f64) -> Option<usize> {
        let rows = self.rows.borrow();
        let after = rows.partition_point(|row| row.element.get_bounding_client_rect().top() <= y);
        (!rows.is_empty()).then(|| after.saturating_sub(1))
    }

    /// The line at a height of the window, with the part of it that is above.
    pub fn line_at(&self, y: f64) -> f64 {
        let Some(row) = self.row_at(y) else { return 0.0 };
        let place = self.rows.borrow()[row].element.get_bounding_client_rect();
        row as f64 + ((y - place.top()) / place.height().max(1.0)).clamp(0.0, 1.0)
    }

    /// The line with the caret and where it is in the window, while someone writes here.
    pub fn caret(&self) -> Option<(usize, f64)> {
        let row = self.here.get().filter(|_| self.active())?;
        Some((row, self.rows.borrow().get(row)?.element.get_bounding_client_rect().top()))
    }

    /// Where a character is, from the corner of `.source`: left, top, bottom.
    fn place(&self, text: &str, at: usize) -> Option<(f64, f64, f64)> {
        let start = text[..at].rfind('\n').map_or(0, |end| end + 1);
        let rows = self.rows.borrow();
        let row = &rows.get(text[..start].matches('\n').count())?.element;
        let origin = self.root.get_bounding_client_rect();
        let column = units(&text[start..at]);
        let mut passed = 0;
        let mut found = None;
        let parts = row.child_nodes();
        for part in (0..parts.length()).filter_map(|index| parts.get(index)) {
            let node = part.first_child().unwrap_or(part);
            let length = units(&node.text_content().unwrap_or_default());
            if column <= passed + length {
                found = Some((node, column - passed, length));
                if column < passed + length {
                    break;
                }
            }
            passed += length;
        }
        let Some((node, offset, length)) = found else {
            // An empty line: its text would start after the number.
            let place = row.get_bounding_client_rect();
            let style = window().get_computed_style(row).ok().flatten();
            let numbers = style.and_then(|style| style.get_property_value("padding-left").ok()?.trim_end_matches("px").parse::<f64>().ok());
            let left = place.left() + numbers.unwrap_or_default() - origin.left();
            return Some((left, place.top() - origin.top(), place.bottom() - origin.top()));
        };
        let range = document().create_range().ok()?;
        // After the last character there is nothing to measure, so its right side counts.
        let past = offset == length;
        range.set_start(&node, if past { length.saturating_sub(1) } else { offset }).ok()?;
        range.set_end(&node, if past { length } else { offset + 1 }).ok()?;
        let place = range.get_bounding_client_rect();
        let left = if past { place.right() } else { place.left() };
        Some((left - origin.left(), place.top() - origin.top(), place.bottom() - origin.top()))
    }

    // The menu and the bar.

    /// Looks where the caret is and shows what belongs there.
    fn look(&self) {
        let text = self.text();
        let selected = self.selection(&text);
        let active = self.active();
        self.stand_on(active.then(|| text[..selected.start].matches('\n').count()));
        let calm = active && !self.composing.get();

        let slash = (calm && selected.is_empty()).then(|| edit::slash(&text, selected.start)).flatten();
        let mut menu = self.menu.borrow_mut();
        if slash.as_ref().map(|slash| slash.at) != menu.closed {
            menu.closed = None;
        }
        let slash = slash.filter(|slash| menu.closed != Some(slash.at));
        let found = slash.as_ref().map(|slash| edit::matching(&slash.word, self.introduction)).unwrap_or_default();
        if menu.slash != slash {
            menu.chosen = 0;
        }
        let show = !found.is_empty();
        let new = menu.found != found;
        menu.slash = slash.filter(|_| show);
        menu.found = found;
        let open = menu.slash.as_ref().map(|slash| (slash.at, menu.found[menu.chosen]));
        drop(menu);
        if show && (new || self.list.html().hidden()) {
            self.fill_list();
        }
        self.list.show(show);
        self.field.set("aria-expanded", if show { "true" } else { "false" });
        if let Some((at, chosen)) = open {
            self.point_at(chosen);
            self.put(&self.list, self.place(&text, at), true);
        } else {
            self.field.unset("aria-activedescendant");
        }

        let closed = self.bar_closed.borrow().as_ref() == Some(&selected);
        if !closed {
            self.bar_closed.take();
        }
        let show = calm && !self.holding.get() && !closed && !text[selected.clone()].trim().is_empty();
        if show {
            let block = edit::block_at(&text, selected.start);
            for (id, ..) in BAR {
                let on = match format_of(id) {
                    Format::Block(other) => other == block,
                    Format::Mark(mark) => edit::marked(&text, selected.clone(), mark),
                    Format::Link => false,
                };
                if let Some(button) = self.bar.one(&format!("[data-format={id}]")) {
                    button.set("aria-pressed", if on { "true" } else { "false" });
                }
            }
        }
        self.bar.show(show);
        if show {
            // Phones show their own menu above the words.
            let below = baihu_dom::media(PHONE);
            let last = text[..selected.end].char_indices().next_back().map_or(0, |(at, _)| at).max(selected.start);
            self.put(&self.bar, self.place(&text, if below { last } else { selected.start }), below);
        }
    }

    /// Puts a popup next to a character, on the other side when there is no room.
    fn put(&self, popup: &Element, place: Option<(f64, f64, f64)>, below: bool) {
        let Some((left, top, bottom)) = place else { return };
        let origin = self.root.get_bounding_client_rect();
        let (width, height) = (f64::from(popup.html().offset_width()), f64::from(popup.html().offset_height()));
        let window_height = window().visual_viewport().map_or_else(
            || window().inner_height().ok().and_then(|height| height.as_f64()).unwrap_or_default(),
            |seen| seen.offset_top() + seen.height(),
        );
        // The header stays at the top of the window, and on phones the commands do.
        let covered = [".top", ".commands"]
            .into_iter()
            .filter_map(|bar| document().query_selector(bar).ok().flatten().map(|bar| bar.get_bounding_client_rect()))
            .filter(|bar| bar.right() > origin.left() + 1.0)
            .map(|bar| bar.bottom())
            .fold(0.0, f64::max);
        let (room_below, room_above) = (window_height - (origin.top() + bottom), origin.top() + top - covered);
        let below = if below { room_below > height + 12.0 || room_below > room_above } else { room_above < height + 12.0 };
        let y = if below { bottom + 7.0 } else { top - height - 7.0 };
        let widest = f64::from(self.root.client_width());
        popup.css("left", &format!("{:.0}px", left.min(widest - width - 6.0).max(6.0)));
        popup.css("top", &format!("{y:.0}px"));
    }

    fn fill_list(&self) {
        let menu = self.menu.borrow();
        let mut items = String::new();
        for index in &menu.found {
            let (_, name, sign, _) = COMMANDS[*index];
            items += &format!(
                "<button type=\"button\" role=\"option\" tabindex=\"-1\" id=\"{}-{index}\" data-command=\"{index}\"><span>{name}</span><small>{}</small></button>",
                self.list.id(),
                baihu_core::text::escape(sign)
            );
        }
        self.list.set_inner_html(&items);
    }

    /// Marks a command of the open menu.
    fn point_at(&self, command: usize) {
        let mut menu = self.menu.borrow_mut();
        let Some(chosen) = menu.found.iter().position(|other| *other == command) else { return };
        menu.chosen = chosen;
        drop(menu);
        for item in self.list.all("[data-command]") {
            let on = item.attr("data-command").as_deref() == Some(command.to_string().as_str());
            if on && item.attr("aria-selected").as_deref() != Some("true") {
                // Only the list may scroll, not the page.
                let (top, bottom) = (item.html().offset_top(), item.html().offset_top() + item.html().offset_height());
                if top < self.list.scroll_top() {
                    self.list.set_scroll_top(top);
                } else if bottom > self.list.scroll_top() + self.list.client_height() {
                    self.list.set_scroll_top(bottom - self.list.client_height());
                }
            }
            item.set("aria-selected", if on { "true" } else { "false" });
        }
        self.field.set("aria-activedescendant", &format!("{}-{command}", self.list.id()));
    }

    fn choose(&self, index: usize) {
        let Some(slash) = self.menu.borrow().slash.clone() else { return };
        let text = self.text();
        let caret = self.selection(&text).start;
        let command = COMMANDS[index].0;
        self.apply(&edit::choose(&text, &slash, caret, command));
        if command == Command::Picture {
            self.pick_pictures();
        }
    }

    fn format(&self, format: &Format) {
        let text = self.text();
        let selected = self.selection(&text);
        let edit = match format {
            Format::Block(block) => edit::set_block(&text, selected, *block),
            Format::Mark(mark) => edit::toggle(&text, selected, *mark),
            Format::Link => edit::link(&text, selected, None),
        };
        self.apply(&edit);
    }

    fn key(&self, event: &KeyboardEvent) {
        if event.is_composing() || event.key_code() == 229 {
            return;
        }
        let key = event.key();
        let menu = self.menu.borrow();
        if menu.slash.is_some() {
            let count = menu.found.len();
            let (chosen, found) = (menu.chosen, menu.found.clone());
            let at = menu.slash.as_ref().map(|slash| slash.at);
            drop(menu);
            match key.as_str() {
                "ArrowDown" => self.point_at(found[(chosen + 1) % count]),
                "ArrowUp" => self.point_at(found[(chosen + count - 1) % count]),
                "Enter" | "Tab" => self.choose(found[chosen]),
                "Escape" => {
                    self.menu.borrow_mut().closed = at;
                    self.look();
                }
                _ => return,
            }
            event.prevent_default();
            event.stop_propagation();
            return;
        }
        drop(menu);
        let text = self.text();
        let selected = self.selection(&text);
        if key == "Escape" && !self.bar.html().hidden() {
            event.stop_propagation();
            self.bar_closed.replace(Some(selected));
            self.look();
            return;
        }
        if (event.meta_key() || event.ctrl_key()) && !event.alt_key() && !event.shift_key() {
            let format = match key.to_lowercase().as_str() {
                "b" => Format::Mark(Mark::Bold),
                "i" => Format::Mark(Mark::Italic),
                "e" => Format::Mark(Mark::Code),
                "k" => Format::Link,
                _ => return,
            };
            event.prevent_default();
            event.stop_propagation();
            self.format(&format);
            return;
        }
        let edit = match key.as_str() {
            "Enter" if !event.shift_key() && selected.is_empty() => edit::enter(&text, selected.start, self.introduction),
            "Tab" => edit::tab(&text, selected, event.shift_key()),
            _ => None,
        };
        if let Some(edit) = edit {
            event.prevent_default();
            self.apply(&edit);
        }
    }

    // Changing the text.

    /// Makes a change the way typing does, so that it can be undone.
    fn replace(&self, text: &str, edit: &Edit) -> u32 {
        let from = units(&text[..edit.range.start]);
        let to = from + units(&text[edit.range.clone()]);
        if text[edit.range.clone()] == edit.text {
            return from;
        }
        // The one from `Ext`, which does not scroll.
        Ext::focus(&**self.field);
        let _ = self.field.set_selection_range(from, to);
        let page: HtmlDocument = document().unchecked_into();
        let done = if edit.text.is_empty() {
            page.exec_command("delete")
        } else {
            page.exec_command_with_show_ui_and_value("insertText", false, &edit.text)
        };
        if !done.unwrap_or(false) {
            let _ = self.field.set_range_text_with_start_and_end(&edit.text, from, to);
            self.typed();
        }
        from
    }

    fn apply(&self, edit: &Edit) {
        let text = self.text();
        let from = self.replace(&text, edit);
        let start = from + units(&edit.text[..edit.select.start]);
        let end = start + units(&edit.text[edit.select.clone()]);
        let _ = self.field.set_selection_range(start, end);
        self.look();
    }

    /// Tells everyone who listens that the text changed.
    pub fn typed(&self) {
        let bubbles = EventInit::new();
        bubbles.set_bubbles(true);
        if let Ok(event) = Event::new_with_event_init_dict("input", &bubbles) {
            let _ = self.field.dispatch_event(&event);
        }
    }

    // Pictures.

    fn paste(self: &Rc<Self>, event: &ClipboardEvent) {
        let Some(data) = event.clipboard_data() else { return };
        let words = data.get_data("text/plain").unwrap_or_default();
        let text = self.text();
        let selected = self.selection(&text);
        if let Some(edit) = edit::paste_over(&text, selected.clone(), &words) {
            event.prevent_default();
            self.apply(&edit);
            return;
        }
        // Programs like Word put a picture of the words next to the words.
        let files = pictures::files_of(Some(data));
        if words.trim().is_empty() && files.iter().any(pictures::is_picture) {
            event.prevent_default();
            self.add_pictures(files, selected);
        }
    }

    fn pick_pictures(&self) {
        let Some(field) = from_html("<input type=\"file\" accept=\"image/*\" multiple>") else { return };
        let Ok(field) = field.dyn_into::<HtmlInputElement>() else { return };
        let Some(source) = find_source(&self.field) else { return };
        let chosen = field.clone();
        on(&field, "change", move |_: Event| {
            let files = chosen.files().map(|files| (0..files.length()).filter_map(|index| files.get(index)).collect()).unwrap_or_default();
            let text = source.text();
            let selected = source.selection(&text);
            source.add_pictures(files, selected);
        })
        .forever();
        field.click();
    }

    fn add_pictures(self: &Rc<Self>, files: Vec<File>, at: Range<usize>) {
        let files: Vec<File> = files.into_iter().filter(pictures::is_picture).collect();
        if files.is_empty() {
            say("這裡只能放圖片。");
            return;
        }
        let names: Vec<String> = files.iter().map(|_| format!("uploading-{}", random_code(8))).collect();
        for (name, file) in names.iter().zip(&files) {
            pictures::remember(name, Picture { src: pictures::local_address(file), ..Picture::default() });
        }
        self.apply(&edit::pictures(&self.text(), at, &names));
        for (name, file) in names.into_iter().zip(files) {
            let source = self.clone();
            spawn(async move {
                let address = match pictures::upload(&file).await {
                    Ok(uploaded) => {
                        let src = pictures::known(&name).map(|picture| picture.src).unwrap_or_default();
                        let picture = Picture { src, srcset: String::new(), width: uploaded.width, height: uploaded.height };
                        pictures::remember(&uploaded.url, picture);
                        Some(uploaded.url)
                    }
                    Err(problem) => {
                        say(&problem);
                        None
                    }
                };
                source.settle(&name, address.as_deref()).await;
            });
        }
    }

    /// Exchanges the name of a picture for its address without moving the caret.
    async fn settle(&self, name: &str, address: Option<&str>) {
        while self.composing.get() {
            sleep(150).await;
        }
        let text = self.text();
        let Some(edit) = edit::settle(&text, name, address) else { return };
        if self.active() {
            let selected = self.selection(&text);
            let (x, y) = (window().scroll_x().unwrap_or_default(), window().scroll_y().unwrap_or_default());
            let plane = self.root.closest(".stage").ok().flatten().map(|plane| (plane.scroll_top(), plane));
            self.replace(&text, &edit);
            let now = self.text();
            let at = |place: usize| units(&now[..edit::shifted(place, &edit).min(now.len())]);
            let _ = self.field.set_selection_range(at(selected.start), at(selected.end));
            window().scroll_to_with_x_and_y(x, y);
            if let Some((top, plane)) = plane {
                plane.set_scroll_top(top);
            }
            self.look();
        } else {
            let from = units(&text[..edit.range.start]);
            let to = from + units(&text[edit.range.clone()]);
            let _ = self.field.set_range_text_with_start_and_end_and_mode(&edit.text, from, to, "preserve");
            self.typed();
        }
    }
}

fn draw_line(line: &str, around: Around) -> Element {
    let row = make("div", "");
    let words = |text: &str| document().create_text_node(text);
    let mut at = 0;
    for sign in edit::signs(line, around) {
        if sign.start > at {
            row.add(&words(&line[at..sign.start]));
        }
        let soft = make("i", "");
        soft.add(&words(&line[sign.clone()]));
        row.add(&soft);
        at = sign.end;
    }
    if at < line.len() {
        row.add(&words(&line[at..]));
    }
    row
}

thread_local! {
    static SOURCES: RefCell<Vec<Rc<Source>>> = const { RefCell::new(Vec::new()) };
}

fn find_source(field: &Element) -> Option<Rc<Source>> {
    SOURCES.with_borrow(|sources| sources.iter().find(|source| source.field.is_same_node(Some(field))).cloned())
}

pub fn start() {
    for root in baihu_dom::find_all("[data-markdown]") {
        if let Some(source) = Source::attach(root) {
            SOURCES.with_borrow_mut(|sources| sources.push(source));
        }
    }
}

/// The one of a form.
pub fn of(form: &Element) -> Option<Rc<Source>> {
    find_source(&form.one("[data-markdown] textarea")?)
}
