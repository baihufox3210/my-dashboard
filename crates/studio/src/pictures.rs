//! Choosing, sending and framing pictures, and attaching a PDF.

use baihu_core::crop::{CENTER, Crop, MAX_SCALE};
use baihu_core::markdown::Picture;
use baihu_dom::js_sys::{Promise, Reflect};
use baihu_dom::wasm_bindgen::closure::Closure;
use baihu_dom::wasm_bindgen::{JsCast, JsValue};
use baihu_dom::wasm_bindgen_futures::JsFuture;
use baihu_dom::web_sys::{
    Blob, CanvasRenderingContext2d, DataTransfer, DragEvent, Element, Event, EventInit, File, FormData, HtmlCanvasElement,
    HtmlImageElement, HtmlInputElement, KeyboardEvent, MouseEvent, PointerEvent, Url, WheelEvent,
};
use baihu_dom::{Ext, How, find_all, from_html, listen, make, member, on, parse, send_files, spawn};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

/// Larger pictures than this are made smaller by the server anyway.
const LONGEST_SIDE: f64 = 2560.0;
/// Files up to this size are sent as they are.
const SMALL: f64 = 1_048_576.0;

thread_local! {
    static SENDING: Cell<u32> = const { Cell::new(0) };
    /// What is known about the pictures of the text, by the address in the text.
    static KNOWN: RefCell<HashMap<String, Picture>> = RefCell::default();
}

/// Whether some file is still on its way.
pub fn busy() -> bool {
    SENDING.get() > 0
}

struct Sending;

impl Sending {
    fn start() -> Self {
        SENDING.set(SENDING.get() + 1);
        Self
    }
}

impl Drop for Sending {
    fn drop(&mut self) {
        SENDING.set(SENDING.get() - 1);
    }
}

pub fn known(address: &str) -> Option<Picture> {
    KNOWN.with_borrow(|known| known.get(address).cloned())
}

pub fn remember(address: &str, picture: Picture) {
    KNOWN.with_borrow_mut(|known| known.insert(address.to_owned(), picture));
}

/// An address for a file that has not been sent yet.
pub fn local_address(file: &Blob) -> String {
    Url::create_object_url_with_blob(file).unwrap_or_default()
}

pub fn is_picture(file: &File) -> bool {
    // Some browsers do not know the type of photos from an iPhone.
    let name = file.name().to_lowercase();
    file.type_().starts_with("image/") || [".heic", ".heif", ".avif"].iter().any(|end| name.ends_with(end))
}

pub fn files_of(data: Option<DataTransfer>) -> Vec<File> {
    let Some(files) = data.and_then(|data| data.files()) else { return Vec::new() };
    (0..files.length()).filter_map(|index| files.get(index)).collect()
}

/// Whether files are being dragged, as opposed to text.
pub fn drags_files(event: &DragEvent) -> bool {
    event.data_transfer().is_some_and(|data| data.types().iter().any(|kind| kind.as_string().as_deref() == Some("Files")))
}

pub struct Uploaded {
    pub url: String,
    pub width: u32,
    pub height: u32,
}

async fn send(kind: &str, file: &Blob, name: &str) -> Result<Uploaded, String> {
    let form = FormData::new().map_err(|_| "檔案讀不到。".to_owned())?;
    form.append_with_blob_and_filename("file", file, name).map_err(|_| "檔案讀不到。".to_owned())?;
    let reply = send_files(&format!("/admin/upload?kind={kind}"), &form, |_| {}).await?;
    if !reply.ok {
        return Err(reply.problem());
    }
    let answer = parse(&reply.text);
    let number = |name: &str| member(&answer, name).as_f64().unwrap_or_default() as u32;
    Ok(Uploaded { url: member(&answer, "url").as_string().unwrap_or_default(), width: number("width"), height: number("height") })
}

pub async fn upload(file: &File) -> Result<Uploaded, String> {
    let _sending = Sending::start();
    let (file, name) = smaller(file).await.unwrap_or_else(|| (file.clone().into(), file.name()));
    send("picture", &file, &name).await
}

/// Large photos are sent smaller, and formats only this browser can read as WebP. `None` when
/// the file is fine as it is or cannot be opened; the server then says what is wrong with it.
async fn smaller(file: &File) -> Option<(Blob, String)> {
    let kind = file.type_();
    if kind == "image/gif" || matches!(kind.as_str(), "image/jpeg" | "image/png" | "image/webp") && file.size() <= SMALL {
        return None;
    }
    let picture = HtmlImageElement::new().ok()?;
    let address = local_address(file);
    picture.set_src(&address);
    let opened = JsFuture::from(picture.decode()).await;
    let _ = Url::revoke_object_url(&address);
    opened.ok()?;
    let (width, height) = (f64::from(picture.natural_width()), f64::from(picture.natural_height()));
    let scale = (LONGEST_SIDE / width.max(height)).min(1.0);
    let canvas: HtmlCanvasElement = make("canvas", "").dyn_into().ok()?;
    let (width, height) = ((width * scale).round().max(1.0), (height * scale).round().max(1.0));
    canvas.set_width(width as u32);
    canvas.set_height(height as u32);
    let context: CanvasRenderingContext2d = canvas.get_context("2d").ok()??.dyn_into().ok()?;
    let _ = Reflect::set(&context, &"imageSmoothingQuality".into(), &"high".into());
    context.draw_image_with_html_image_element_and_dw_and_dh(&picture, 0.0, 0.0, width, height).ok()?;
    let name = file.name();
    let name = name.rsplit_once('.').map_or(name.as_str(), |(name, _)| name);
    if let Some(webp) = encode(&canvas, "image/webp").await {
        return Some((webp, format!("{name}.webp")));
    }
    // JPEG has no transparency, so there has to be something behind the picture.
    let _ = context.set_global_composite_operation("destination-over");
    context.set_fill_style_str("#fff");
    context.fill_rect(0.0, 0.0, width, height);
    encode(&canvas, "image/jpeg").await.map(|jpeg| (jpeg, format!("{name}.jpg")))
}

/// `None` when the browser cannot write this format; it would make a PNG instead.
async fn encode(canvas: &HtmlCanvasElement, kind: &str) -> Option<Blob> {
    let done = Promise::new(&mut |done, _| {
        let ready = Closure::once_into_js(move |blob: JsValue| drop(done.call1(&JsValue::NULL, &blob)));
        let _ = canvas.to_blob_with_type_and_encoder_options(ready.unchecked_ref(), kind, &0.86.into());
    });
    let blob: Blob = JsFuture::from(done).await.ok()?.dyn_into().ok()?;
    (blob.type_() == kind).then_some(blob)
}

/// Lets the form know that a hidden field changed.
fn changed(field: &Element) {
    let bubbles = EventInit::new();
    bubbles.set_bubbles(true);
    if let Ok(event) = Event::new_with_event_init_dict("change", &bubbles) {
        let _ = field.dispatch_event(&event);
    }
}

pub fn start() {
    for root in find_all("[data-picture]") {
        if let Some(field) = Field::new(root) {
            Rc::new(field).start();
        }
    }
    for root in find_all("[data-document]") {
        attach(root);
    }
}

/// One picture of a form, such as a cover.
struct Field {
    root: Element,
    name: String,
    frame: Element,
    note: Element,
    crop: Cell<Crop>,
    /// Pointers that are down, and where they were last.
    fingers: RefCell<Vec<(i32, f64, f64)>>,
    zoom: Option<Element>,
}

impl Field {
    fn new(root: Element) -> Option<Self> {
        let name = root.attr("data-picture")?;
        let frame = root.one("[data-frame]")?;
        let tools = root.one(".picture-tools")?;
        let note = make("span", "meta");
        note.set("role", "status");
        tools.add(&note);
        let number = |part: &str, other: f64| {
            root.one(&format!("[name={name}_{part}]")).and_then(|field| field.value().parse().ok()).unwrap_or(other)
        };
        let crop = Cell::new(Crop::new(number("x", 50.0), number("y", 50.0), number("scale", 1.0)));
        let zoom = root.has_attribute("data-moves").then(|| {
            from_html(&format!(
                "<p class=\"picture-tools framing\"><label class=\"zoom\">放大 <input type=\"range\" min=\"1\" max=\"{MAX_SCALE}\" step=\"0.01\"></label>\
                 <button type=\"button\" data-reset>還原</button><button type=\"button\" class=\"button\" data-done>好了</button></p>"
            ))
        });
        let zoom = zoom.flatten();
        if let Some(zoom) = &zoom {
            root.add(zoom);
        }
        Some(Self { name, frame, note, crop, fingers: RefCell::default(), zoom, root })
    }

    fn part(&self, part: &str) -> Option<Element> {
        self.root.one(&format!("[name={}{part}]", self.name))
    }

    fn start(self: Rc<Self>) {
        if let Some(file) = self.part("_file").and_then(|file| file.dyn_into::<HtmlInputElement>().ok()) {
            let field = self.clone();
            on(&file.clone(), "change", move |event: Event| {
                // The form would send the file again.
                event.stop_propagation();
                let chosen = file.files().and_then(|files| files.get(0));
                file.set_value("");
                if let Some(chosen) = chosen {
                    spawn(field.clone().choose(chosen));
                }
            })
            .forever();
        }
        if let Some(remove) = self.part("_remove").and_then(|remove| remove.dyn_into::<HtmlInputElement>().ok()) {
            let field = self.clone();
            on(&remove.clone(), "change", move |event: Event| {
                event.stop_propagation();
                remove.set_checked(false);
                field.set("");
                field.show("");
            })
            .forever();
        }
        let field = self.clone();
        on(&self.root, "dragover", move |event: DragEvent| {
            if drags_files(&event) {
                event.prevent_default();
                field.root.class("dropping", true);
            }
        })
        .forever();
        let field = self.clone();
        on(&self.root, "dragleave", move |_: DragEvent| field.root.class("dropping", false)).forever();
        let field = self.clone();
        on(&self.root, "drop", move |event: DragEvent| {
            field.root.class("dropping", false);
            if let Some(file) = files_of(event.data_transfer()).into_iter().find(is_picture) {
                event.prevent_default();
                spawn(field.clone().choose(file));
            }
        })
        .forever();
        self.start_framing();
        self.show(&self.part("").map(|field| field.value()).unwrap_or_default());
    }

    fn set(&self, address: &str) {
        if let Some(field) = self.part("") {
            field.set_value(address);
            changed(&field);
        }
    }

    fn picture(&self) -> Option<HtmlImageElement> {
        self.frame.one("img")?.dyn_into().ok()
    }

    /// Shows a picture, or that there is none.
    fn show(&self, address: &str) {
        let there = !address.is_empty();
        if there && self.picture().is_none_or(|picture| picture.attr("src").as_deref() != Some(address)) {
            let picture = make("img", "");
            picture.set("src", address);
            picture.set("alt", "");
            self.frame.set_inner_html("");
            self.frame.add(&picture);
            self.place(self.crop.get());
        }
        self.frame.show(there);
        for tool in [self.root.one("[data-move]").filter(|_| self.zoom.is_some()), self.root.one(".drop")].into_iter().flatten() {
            tool.show(there);
        }
        if let Some(words) = self.root.one(".pick span") {
            let text = words.words();
            let name = text.trim_start_matches("加上").trim_start_matches('換');
            words.say(&format!("{}{name}", if there { "換" } else { "加上" }));
        }
        if !there {
            self.framing(false);
        }
    }

    async fn choose(self: Rc<Self>, file: File) {
        let before = (self.part("").map(|field| field.value()).unwrap_or_default(), self.crop.get());
        let address = local_address(&file);
        self.framing(false);
        self.crop.set(CENTER);
        self.show(&address);
        self.note.say("上傳中…");
        match upload(&file).await {
            Ok(uploaded) => {
                self.note.say("");
                self.write_crop();
                self.set(&uploaded.url);
            }
            Err(problem) => {
                self.note.say(&problem);
                self.crop.set(before.1);
                self.show(&before.0);
            }
        }
    }

    // Moving the picture inside its frame.

    fn place(&self, crop: Crop) {
        self.crop.set(crop);
        if self.zoom.is_none() {
            return;
        }
        if let Some(picture) = self.picture() {
            picture.set("style", &crop.style());
        }
        if let Some(slider) = self.zoom.as_ref().and_then(|zoom| zoom.one("input")) {
            slider.set_value(&format!("{:.2}", crop.scale));
        }
    }

    fn write_crop(&self) {
        let crop = self.crop.get();
        for (part, value) in [("_x", format!("{:.2}", crop.x)), ("_y", format!("{:.2}", crop.y)), ("_scale", format!("{:.3}", crop.scale))]
        {
            if let Some(field) = self.part(part).filter(|field| field.value() != value) {
                field.set_value(&value);
                changed(&field);
            }
        }
    }

    fn framing(&self, on: bool) {
        self.root.class("moving", on);
        if on {
            self.frame.set("tabindex", "0");
            self.frame.set("role", "application");
            self.frame.set("aria-label", "拖動圖片來調整位置。方向鍵移動，加號和減號縮放。");
            self.frame.focus();
        } else {
            self.frame.unset("tabindex");
            self.frame.unset("role");
            self.frame.unset("aria-label");
        }
    }

    /// The sizes of the picture and of its frame, once the picture is there.
    fn sizes(&self) -> Option<((f64, f64), (f64, f64))> {
        let picture = self.picture()?;
        let size = (f64::from(picture.natural_width()), f64::from(picture.natural_height()));
        let frame = (f64::from(self.frame.client_width()), f64::from(self.frame.client_height()));
        (size.0 > 0.0 && frame.0 > 0.0).then_some((size, frame))
    }

    fn zoom_to(&self, scale: f64, at: Option<(f64, f64)>) {
        if let Some((picture, frame)) = self.sizes() {
            self.place(self.crop.get().zoomed(scale, at.unwrap_or((frame.0 / 2.0, frame.1 / 2.0)), picture, frame));
        }
    }

    fn drag(&self, x: f64, y: f64) {
        if let Some((picture, frame)) = self.sizes() {
            self.place(self.crop.get().dragged((x, y), picture, frame));
        }
    }

    fn start_framing(self: &Rc<Self>) {
        let Some(tools) = &self.zoom else { return };
        let moving = |field: &Self| field.root.has_class("moving");
        if let Some(open) = self.root.one("[data-move]") {
            let field = self.clone();
            on(&open, "click", move |_: MouseEvent| field.framing(true)).forever();
        }
        let field = self.clone();
        on(tools, "click", move |event: MouseEvent| {
            if baihu_dom::within(&event, "[data-reset]").is_some() {
                field.place(CENTER);
                field.write_crop();
            } else if baihu_dom::within(&event, "[data-done]").is_some() {
                field.framing(false);
            }
        })
        .forever();
        if let Some(slider) = tools.one("input") {
            let field = self.clone();
            on(&slider.clone(), "input", move |event: Event| {
                event.stop_propagation();
                field.zoom_to(slider.value().parse().unwrap_or(1.0), None);
            })
            .forever();
            let field = self.clone();
            on(&tools.one("input").expect("it was there a moment ago"), "change", move |event: Event| {
                event.stop_propagation();
                field.write_crop();
            })
            .forever();
        }

        let field = self.clone();
        on(&self.frame, "pointerdown", move |event: PointerEvent| {
            if moving(&field) && event.button() == 0 {
                event.prevent_default();
                field.frame.focus();
                let _ = field.frame.set_pointer_capture(event.pointer_id());
                field.fingers.borrow_mut().push((event.pointer_id(), event.client_x().into(), event.client_y().into()));
                field.root.class("held", true);
            }
        })
        .forever();
        let field = self.clone();
        on(&self.frame, "pointermove", move |event: PointerEvent| field.moved(&event)).forever();
        for kind in ["pointerup", "pointercancel"] {
            let field = self.clone();
            on(&self.frame, kind, move |event: PointerEvent| {
                let mut fingers = field.fingers.borrow_mut();
                let before = fingers.len();
                fingers.retain(|finger| finger.0 != event.pointer_id());
                if before > 0 && fingers.is_empty() {
                    field.root.class("held", false);
                    field.write_crop();
                }
            })
            .forever();
        }
        let field = self.clone();
        listen(&self.frame, "wheel", How { active: true, ..How::default() }, move |event: WheelEvent| {
            if moving(&field) {
                event.prevent_default();
                let place = field.frame.get_bounding_client_rect();
                let at = (f64::from(event.client_x()) - place.left(), f64::from(event.client_y()) - place.top());
                field.zoom_to(field.crop.get().scale * (-event.delta_y() * 0.0015).exp(), Some(at));
                field.write_crop();
            }
        })
        .forever();
        let field = self.clone();
        on(&self.frame, "keydown", move |event: KeyboardEvent| {
            if !moving(&field) {
                return;
            }
            let step = if event.shift_key() { 20.0 } else { 4.0 };
            match event.key().as_str() {
                "ArrowLeft" => field.drag(-step, 0.0),
                "ArrowRight" => field.drag(step, 0.0),
                "ArrowUp" => field.drag(0.0, -step),
                "ArrowDown" => field.drag(0.0, step),
                "+" | "=" => field.zoom_to(field.crop.get().scale + 0.05, None),
                "-" => field.zoom_to(field.crop.get().scale - 0.05, None),
                "Enter" | "Escape" => field.framing(false),
                _ => return,
            }
            event.prevent_default();
            field.write_crop();
        })
        .forever();
    }

    fn moved(&self, event: &PointerEvent) {
        let mut fingers = self.fingers.borrow_mut();
        let Some(index) = fingers.iter().position(|finger| finger.0 == event.pointer_id()) else { return };
        let (x, y) = (f64::from(event.client_x()), f64::from(event.client_y()));
        let (old_x, old_y) = (fingers[index].1, fingers[index].2);
        fingers[index] = (event.pointer_id(), x, y);
        let share = fingers.len() as f64;
        let other = fingers.iter().enumerate().find(|(other, _)| *other != index).map(|(_, finger)| (finger.1, finger.2));
        drop(fingers);
        // With two fingers each of them moves the picture half of the way.
        self.drag((x - old_x) / share, (y - old_y) / share);
        if let Some((other_x, other_y)) = other {
            let apart = |x: f64, y: f64| (x - other_x).hypot(y - other_y).max(1.0);
            let place = self.frame.get_bounding_client_rect();
            let middle = ((x + other_x) / 2.0 - place.left(), (y + other_y) / 2.0 - place.top());
            self.zoom_to(self.crop.get().scale * apart(x, y) / apart(old_x, old_y), Some(middle));
        }
    }
}

/// The PDF of a post.
fn attach(root: Element) {
    let Some(file) = root.one("[type=file]").and_then(|file| file.dyn_into::<HtmlInputElement>().ok()) else { return };
    let note = make("p", "meta");
    note.set("role", "status");
    root.add(&note);
    let show = {
        let root = root.clone();
        move |address: &str| {
            if let Some(hidden) = root.one("[name=document]") {
                hidden.set_value(address);
                changed(&hidden);
            }
            if let Some(attached) = root.one("[data-attached]") {
                attached.show(!address.is_empty());
                if let Some(link) = attached.one("a") {
                    link.set("href", address);
                }
            }
        }
    };
    if let Some(remove) = root.one("[name=document_remove]").and_then(|remove| remove.dyn_into::<HtmlInputElement>().ok()) {
        let show = show.clone();
        on(&remove.clone(), "change", move |event: Event| {
            event.stop_propagation();
            remove.set_checked(false);
            show("");
        })
        .forever();
    }
    on(&file.clone(), "change", move |event: Event| {
        event.stop_propagation();
        let Some(chosen) = file.files().and_then(|files| files.get(0)) else { return };
        file.set_value("");
        note.say(&format!("{}，上傳中…", chosen.name()));
        let (note, show) = (note.clone(), show.clone());
        spawn(async move {
            let _sending = Sending::start();
            let name = chosen.name();
            match send("document", &chosen, &name).await {
                Ok(uploaded) => {
                    note.say(&name);
                    if let Some(field) = baihu_dom::find("[name=document_name]").filter(|field| field.value().is_empty()) {
                        field.set_value(name.strip_suffix(".pdf").unwrap_or(&name));
                    }
                    show(&uploaded.url);
                }
                Err(problem) => note.say(&problem),
            }
        });
    })
    .forever();
}
