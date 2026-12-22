//! The page with everything a visitor has found, and the certificate for finding it all.

use crate::achievements::{found, on_the_way};
use crate::effects::{canvas, colours};
use baihu_core::achievements::ACHIEVEMENTS;
use baihu_core::astro::{lit_path, moon_picture};
use baihu_core::lunar::lunar_date;
use baihu_core::time::{MINUTE, full_date};
use baihu_dom::js_sys::{Function, Reflect};
use baihu_dom::wasm_bindgen::JsCast;
use baihu_dom::wasm_bindgen_futures::JsFuture;
use baihu_dom::web_sys::{Event, HtmlAnchorElement, HtmlCanvasElement, HtmlImageElement, MouseEvent, Path2d};
use baihu_dom::{Ext, Store, find, from_html, make, now, on, spawn};
use std::cell::RefCell;

const NAME: &str = "certificate-name";
const TITLE: &str = "達成証明書";
const WIDTH: f64 = 1_400.0;
const HEIGHT: f64 = 960.0;

thread_local! {
    static PICTURE: RefCell<Option<HtmlCanvasElement>> = const { RefCell::new(None) };
}

/// Draws the page, and draws it again when something is found while it is open.
pub fn show() {
    let Some(place) = find("[data-certificate]") else { return };
    let (done, all) = on_the_way();
    // New when nothing was found and nearly full just before the end; the full one is on the
    // certificate.
    if let Some(way) = find(".way") {
        let lit = lit_path(done as f64 / all as f64 / 2.0, 7.0);
        let moon = format!(
            r#"<svg class="moon-glyph" viewBox="-8 -8 16 16" aria-hidden="true"><circle r="7"/><path d="{lit}"/></svg><p class="meta">{done}／{all}</p>"#
        );
        way.set_inner_html(if done < all { &moon } else { "" });
    }
    if find(".award").is_none() {
        place.set_text_content(None);
        if done == all { award(&place) } else { place.add(&progress(done, all)) }
    }
    if let Some(list) = find("[data-finds]") {
        let found = found();
        let items: String = ACHIEVEMENTS
            .iter()
            .map(|one| match found.iter().any(|known| known.id == one.id) {
                true => format!(r#"<li><b>{} {}</b><span>{}</span></li>"#, one.emoji, one.title, one.how),
                false => {
                    format!(r#"<li class="hidden"><b>？？？</b><span>{}</span></li>"#, if one.bonus { "要靠運氣" } else { "還沒找到" })
                }
            })
            .collect();
        list.set_inner_html(&items);
    }
}

fn progress(done: usize, all: usize) -> baihu_dom::web_sys::Element {
    let text = make("div", "");
    text.set_inner_html(&format!(
        r#"<p class="lead">找到了 {done} 個，要 {all} 個才能領證書，靠運氣的不算。</p><p>打開終端機（按 <code>`</code>，或點最下面的 <code>&gt;_</code>），輸入 <code>achievements</code> 會給你一條線索。</p>"#
    ));
    text
}

fn award(place: &baihu_dom::web_sys::Element) {
    let form = from_html(
        r#"<div class="award"><label>證書上的名字<input maxlength="20" placeholder="你的名字" autocomplete="nickname"></label><div></div><button type="button" class="button">下載證書</button></div>"#,
    );
    let Some(form) = form else { return };
    let (Some(field), Some(frame), Some(button)) = (form.one("input"), form.one("div"), form.one("button")) else { return };
    let Some((picture, _)) = canvas(1.0, 1.0) else { return };
    picture.set_width(WIDTH as u32);
    picture.set_height(HEIGHT as u32);
    picture.set("role", "img");
    picture.set("aria-label", "證書");
    frame.add(&picture);
    PICTURE.set(Some(picture.clone()));
    field.set_value(&Store::Local.get(NAME).unwrap_or_default());
    on(&field, "input", {
        let field = field.clone();
        move |_: Event| {
            Store::Local.set(NAME, &field.value());
            spawn(draw(field.value()));
        }
    })
    .forever();
    on(&button, "click", move |_: MouseEvent| {
        let Ok(address) = picture.to_data_url_with_type("image/png") else { return };
        if let Ok(link) = make("a", "").dyn_into::<HtmlAnchorElement>() {
            link.set_download("baihu-certificate.png");
            link.set_href(&address);
            link.click();
        }
    })
    .forever();
    place.add(&form);
    spawn(draw(field.value()));
}

/// Waits until the letters for a text have been loaded.
async fn letters(font: &str, text: &str) {
    let fonts = Reflect::get(&baihu_dom::document(), &"fonts".into()).unwrap_or_default();
    let load = Reflect::get(&fonts, &"load".into()).ok().and_then(|load| load.dyn_into::<Function>().ok());
    if let Some(loading) = load.and_then(|load| load.call2(&fonts, &font.into(), &text.into()).ok()) {
        let _ = JsFuture::from(loading.unchecked_into::<baihu_dom::js_sys::Promise>()).await;
    }
}

async fn draw(name: String) {
    let name = name.trim();
    let name = if name.is_empty() { "神秘的訪客" } else { name };
    // The second family has every character, for names the titles of the site do not cover.
    let font = |size: u32| format!("400 {size}px Title, TitleAll, serif");
    letters(&font(80), name).await;
    letters(&font(80), TITLE).await;
    let moon = HtmlImageElement::new().ok();
    if let Some(moon) = &moon {
        moon.set_src(&moon_picture(0.5));
        let _ = JsFuture::from(moon.decode()).await;
    }
    let Some(picture) = PICTURE.with_borrow(Clone::clone) else { return };
    // Someone who types quickly is only shown the last name.
    if find(".award input").is_some_and(|field| !field.value().trim().is_empty() && field.value().trim() != name) {
        return;
    }
    let Some(pen) =
        picture.get_context("2d").ok().flatten().and_then(|pen| pen.dyn_into::<baihu_dom::web_sys::CanvasRenderingContext2d>().ok())
    else {
        return;
    };
    let colours = colours();
    pen.set_global_alpha(1.0);
    pen.set_fill_style_str(&colours.sky);
    pen.fill_rect(0.0, 0.0, WIDTH, HEIGHT);
    if let Some(moon) = moon {
        let _ = pen.set_global_composite_operation("screen");
        let _ = pen.draw_image_with_html_image_element_and_dw_and_dh(&moon, 850.0, -150.0, 760.0, 760.0);
        let _ = pen.set_global_composite_operation("source-over");
    }
    let write = |text: &str, x: f64, y: f64, size: u32, colour: &str| {
        pen.set_font(&font(size));
        pen.set_fill_style_str(colour);
        let _ = pen.fill_text(text, x, y);
    };
    write(TITLE, 96.0, 214.0, 104, &colours.ink);
    write("茲證明", 100.0, 470.0, 34, &colours.soft);
    let size = if name.chars().count() > 10 { 74 } else { 108 };
    write(name, 94.0, 596.0, size, &colours.ink);
    write(&format!("找到了 baihu 的網站的所有彩蛋，{} 個成就", found().len()), 100.0, 684.0, 34, &colours.ink);
    let today = now();
    write(&full_date(today - today.rem_euclid(MINUTE)), 100.0, 858.0, 28, &colours.soft);
    write(&format!("農曆{}", lunar_date(today).label()), 100.0, 900.0, 28, &colours.soft);
    if let Ok(path) = Path2d::new_with_path_string(&lit_path(0.5, 9.0)) {
        pen.save();
        let _ = pen.translate(WIDTH - 236.0, 890.0);
        pen.set_fill_style_str(&colours.ink);
        pen.fill_with_path_2d(&path);
        pen.restore();
    }
    write("baihu", WIDTH - 214.0, 900.0, 34, &colours.ink);
}
