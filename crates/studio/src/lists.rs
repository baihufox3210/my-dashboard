//! Sorting rows by dragging them, and sending songs one after the other.

use baihu_dom::wasm_bindgen::JsCast;
use baihu_dom::web_sys::{
    DomParser, Element, Event, EventInit, FocusOptions, FormData, HtmlElement, HtmlInputElement, KeyboardEvent, MouseEvent, PointerEvent,
    SubmitEvent, SupportedType, UrlSearchParams,
};
use baihu_dom::{
    Body, Ext, Timer, after, calm, fetch, find, find_all, frames, from_html, get, member, on, parse, say, send_files, spawn, window, within,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

const GRIP: &str = "<button type=\"button\" class=\"grip\"><svg viewBox=\"0 0 14 18\" aria-hidden=\"true\"><circle cx=\"4\" cy=\"3\" r=\"1.5\"/>\
    <circle cx=\"10\" cy=\"3\" r=\"1.5\"/><circle cx=\"4\" cy=\"9\" r=\"1.5\"/><circle cx=\"10\" cy=\"9\" r=\"1.5\"/><circle cx=\"4\" cy=\"15\" r=\"1.5\"/>\
    <circle cx=\"10\" cy=\"15\" r=\"1.5\"/></svg></button>";

pub fn start() {
    for list in find_all("[data-order]") {
        sort(list);
    }
    if let Some(picker) = find("[data-picker]") {
        pick(&picker);
    }
    if let Some(form) = find("form[data-songs]") {
        send_songs(form);
    }
}

struct Order {
    list: Element,
    /// The order the server knows.
    saved: RefCell<String>,
    held: RefCell<Option<Held>>,
    timer: RefCell<Option<Timer>>,
}

struct Held {
    row: Element,
    /// How far down the page the pointer took the row, corrected whenever the row changes places.
    from: f64,
    y: f64,
    was_open: bool,
}

fn sort(list: Element) {
    let rows = list.all(".row-item");
    if rows.len() < 2 {
        return;
    }
    add_grips(&rows);
    watch(list);
}

/// Lets the rows of a list be moved by their grips.
fn watch(list: Element) {
    list.class("sortable", true);
    let order = Rc::new(Order { saved: RefCell::new(String::new()), held: RefCell::default(), timer: RefCell::default(), list });
    order.saved.replace(order.now());
    order.listen();
}

/// The articles of a collection: ticking one moves it from the plane on the right to the end of
/// the chosen ones, which can be sorted.
fn pick(picker: &Element) {
    let (Some(chosen), Some(others)) = (picker.one(".chosen"), picker.one(".others")) else { return };
    add_grips(&picker.all(".row-item"));
    watch(chosen.clone());
    on(picker, "change", move |event: Event| {
        let Some(tick) = within(&event, "[name=members]").and_then(|tick| tick.dyn_into::<HtmlInputElement>().ok()) else { return };
        let Some(row) = tick.closest(".row-item").ok().flatten() else { return };
        let _ = if tick.checked() { chosen.append_with_node_1(&row) } else { others.prepend_with_node_1(&row) };
        // Moving it took the focus away.
        Ext::focus(tick.unchecked_ref::<Element>());
    })
    .forever();
}

fn add_grips(rows: &[Element]) {
    for row in rows {
        let Some(grip) = from_html(GRIP) else { continue };
        let name = row.one(".row-name").map(|name| name.words()).or_else(|| row.one("[name=title]").map(|field| field.value()));
        grip.set("aria-label", &format!("移動「{}」，可以拖，也可以按上下鍵", name.unwrap_or_default()));
        grip.set("title", "拖動來排順序");
        let place = row.one(":scope > summary").unwrap_or_else(|| row.clone());
        let _ = place.prepend_with_node_1(&grip);
    }
}

impl Order {
    fn now(&self) -> String {
        self.list.all(".row-item").iter().filter_map(|row| row.attr("data-id")).collect::<Vec<_>>().join(",")
    }

    fn listen(self: &Rc<Self>) {
        // A grip sits in a summary, which would open.
        on(&self.list, "click", |event: MouseEvent| {
            if baihu_dom::within(&event, ".grip").is_some() {
                event.prevent_default();
            }
        })
        .forever();
        let order = self.clone();
        on(&self.list, "pointerdown", move |event: PointerEvent| {
            let Some(grip) = baihu_dom::within(&event, ".grip").filter(|_| event.button() == 0) else { return };
            let Some(row) = grip.closest(".row-item").ok().flatten() else { return };
            event.prevent_default();
            // A ring is for people with a keyboard, but browsers also draw it around what a program focuses.
            let quietly = FocusOptions::new();
            quietly.set_prevent_scroll(true);
            quietly.set_focus_visible(false);
            let _ = grip.html().focus_with_options(&quietly);
            let _ = grip.set_pointer_capture(event.pointer_id());
            let was_open = row.has_attribute("open");
            row.unset("open");
            row.class("lifted", true);
            let y = f64::from(event.client_y());
            order.held.replace(Some(Held { row, from: y + window().scroll_y().unwrap_or_default(), y, was_open }));
            order.clone().scroll_at_edges();
        })
        .forever();
        let order = self.clone();
        on(&self.list, "pointermove", move |event: PointerEvent| {
            if let Some(held) = order.held.borrow_mut().as_mut() {
                held.y = event.client_y().into();
            }
            order.follow();
        })
        .forever();
        for kind in ["pointerup", "pointercancel"] {
            let order = self.clone();
            on(&self.list, kind, move |_: PointerEvent| order.drop_row()).forever();
        }
        let order = self.clone();
        on(&self.list, "keydown", move |event: KeyboardEvent| {
            let Some(grip) = baihu_dom::within(&event, ".grip") else { return };
            let Some(row) = grip.closest(".row-item").ok().flatten() else { return };
            let down = match event.key().as_str() {
                "ArrowUp" => false,
                "ArrowDown" => true,
                _ => return,
            };
            event.prevent_default();
            if order.step(&row, down).is_some() {
                grip.focus();
                let rows = order.list.all(".row-item");
                let at = rows.iter().position(|other| other.is_same_node(Some(&row))).unwrap_or_default();
                say(&format!("第 {} 個，共 {} 個", at + 1, rows.len()));
                let order = order.clone();
                order.clone().timer.replace(Some(after(700, move || order.save())));
            }
        })
        .forever();
    }

    /// Moves a row past its neighbour and says how far that was.
    fn step(&self, row: &Element, down: bool) -> Option<f64> {
        let other =
            if down { row.next_element_sibling() } else { row.previous_element_sibling() }.filter(|other| other.has_class("row-item"))?;
        let before = other.get_bounding_client_rect().top();
        let _ = if down { other.after_with_node_1(row) } else { other.before_with_node_1(row) };
        let moved = other.get_bounding_client_rect().top() - before;
        let height = other.get_bounding_client_rect().height();
        if !calm() {
            // The neighbour starts where it was and slides to its new place.
            other.css("transition", "none");
            other.css("translate", &format!("0 {:.1}px", -moved));
            let _ = other.html().offset_height();
            other.css("transition", "translate .16s ease-out");
            other.css("translate", "0 0");
            let other = other.clone();
            after(180, move || {
                other.css("transition", "");
                other.css("translate", "");
            })
            .forever();
        }
        Some(if down { height } else { -height })
    }

    fn follow(&self) {
        let mut held = self.held.borrow_mut();
        let Some(held) = held.as_mut() else { return };
        let at = held.y + window().scroll_y().unwrap_or_default();
        loop {
            let way = at - held.from;
            let next = if way > 0.0 { held.row.next_element_sibling() } else { held.row.previous_element_sibling() };
            let Some(next) = next.filter(|next| next.has_class("row-item")) else { break };
            if way.abs() < next.get_bounding_client_rect().height() / 2.0 {
                break;
            }
            let Some(moved) = self.step(&held.row, way > 0.0) else { break };
            held.from += moved;
        }
        held.row.css("translate", &format!("0 {:.1}px", at - held.from));
    }

    /// The nearer to the edge, the faster, however often the screen is drawn.
    fn scroll_at_edges(self: Rc<Self>) {
        let (mut before, mut rest) = (None, 0.0);
        frames(move |at| {
            let Some(y) = self.held.borrow().as_ref().map(|held| held.y) else { return false };
            let passed = (at - before.replace(at).unwrap_or(at)).min(50.0);
            let height = window().inner_height().ok().and_then(|height| height.as_f64()).unwrap_or(800.0);
            rest += passed * if y < 70.0 { y - 70.0 } else { (y - height + 70.0).max(0.0) } / 100.0;
            // Browsers forget parts of a pixel.
            let way = rest.trunc();
            if way != 0.0 {
                rest -= way;
                window().scroll_by_with_x_and_y(0.0, way);
                self.follow();
            }
            true
        });
    }

    fn drop_row(&self) {
        let Some(held) = self.held.take() else { return };
        held.row.css("translate", "");
        held.row.class("lifted", false);
        if held.was_open {
            held.row.set("open", "");
        }
        self.save();
    }

    fn save(&self) {
        let ids = self.now();
        if *self.saved.borrow() == ids {
            return;
        }
        self.saved.replace(ids.clone());
        let Some(address) = self.list.attr("data-order") else {
            // Part of a form, which goes to the server as a whole.
            let how = EventInit::new();
            how.set_bubbles(true);
            if let Ok(event) = Event::new_with_event_init_dict("change", &how) {
                let _ = self.list.dispatch_event(&event);
            }
            return;
        };
        spawn(async move {
            let form = UrlSearchParams::new().expect("an empty form is valid");
            form.set("ids", &ids);
            say(&match fetch("POST", &address, "*/*", Body::Form(form)).await {
                Ok(reply) if reply.ok => "順序存好了。".to_owned(),
                Ok(reply) => reply.problem(),
                Err(problem) => problem,
            });
        });
    }
}

fn send_songs(form: Element) {
    let sending = Rc::new(Cell::new(false));
    on(&form.clone(), "submit", move |event: SubmitEvent| {
        event.prevent_default();
        let files = form.one("[type=file]").and_then(|field| field.dyn_into::<HtmlInputElement>().ok()).and_then(|field| field.files());
        let Some(files) = files.filter(|files| files.length() > 0 && !sending.replace(true)) else { return };
        let (form, sending) = (form.clone(), sending.clone());
        spawn(async move {
            let button: Option<HtmlElement> = form.one("button").and_then(|button| button.dyn_into().ok());
            if let Some(button) = &button {
                button.set("disabled", "");
            }
            let progress = form.one("[data-progress]");
            let (mut added, mut known, mut problems) = (0, 0, Vec::new());
            for index in 0..files.length() {
                let Some(file) = files.get(index) else { continue };
                let name = file.name();
                let line = format!("第 {} 首，共 {} 首：{name}", index + 1, files.length());
                let Ok(data) = FormData::new() else { continue };
                let _ = data.append_with_blob_and_filename("songs", &file, &name);
                let place = progress.clone();
                let show = move |part: f64| {
                    if let Some(place) = &place {
                        place.say(&format!("{line}，{:.0}%", part * 100.0));
                    }
                };
                show(0.0);
                match send_files("/admin/music", &data, show).await {
                    Ok(reply) if reply.ok => {
                        let new = member(&parse(&reply.text), "added").as_f64().unwrap_or_default() > 0.0;
                        added += u32::from(new);
                        known += u32::from(!new);
                    }
                    Ok(reply) => problems.push(reply.problem()),
                    Err(problem) => problems.push(format!("{name}：{problem}")),
                }
            }
            sending.set(false);
            if let Some(button) = &button {
                button.unset("disabled");
            }
            if let Some(field) = form.one("[type=file]") {
                field.set_value("");
            }
            let mut line = if added > 0 { format!("加了 {added} 首。") } else { String::new() };
            if known > 0 {
                line += &format!("{known} 首本來就有了。");
            }
            if let Some(progress) = &progress {
                progress.say(&line);
            }
            if let Some(place) = find(".bench > .problem") {
                place.say(&problems.join(" "));
            }
            if added > 0 {
                refresh().await;
            }
        });
    })
    .forever();
}

/// Shows the new songs in the list.
async fn refresh() {
    let Ok(reply) = get("/admin/music").await else { return };
    let page = DomParser::new().and_then(|parser| parser.parse_from_string(&reply.text, SupportedType::TextHtml));
    let new = page.ok().and_then(|page| page.query_selector("[data-order]").ok().flatten());
    if let (Some(old), Some(new)) = (find("[data-order]"), new) {
        let _ = old.replace_with_with_node_1(&new);
        sort(new);
    }
}
