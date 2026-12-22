//! Things that happen to the whole page. Layers sit above it and take no clicks; the parts of
//! the page itself are moved with styles that are taken back at the end.

use crate::achievements::unlock;
use crate::pixels::{GALLOP, strip};
use crate::{fountain, life, runner, zerg};
use baihu_core::astro::{moon_phase, moon_picture};
use baihu_core::time::taipei;
use baihu_dom::wasm_bindgen::JsCast;
use baihu_dom::web_sys::{CanvasRenderingContext2d, CustomEvent, CustomEventInit, Element, Event, HtmlCanvasElement, KeyboardEvent};
use baihu_dom::{
    Ext, How, after, body, calm, computed, document, find, find_all, frames, from_html, listen, make, now, on, pick, random, root, say,
    window,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    BarrelRoll,
    Askew,
    TableFlip,
    SixSeven,
    Blink,
    Snap,
    Gravity,
    Life,
    Matrix,
    Runner,
    Zerg,
    Sus,
    Nyan,
    Fox,
    Crab,
    Padoru,
    NewYear,
    Petals,
    Fireworks,
}

/// The parts of a page that can go their own way.
const THINGS: &str = ".mark,.top nav a,.moon,.above p,.portrait,h1,.quote,.lead,.words,.places a,.label,.lines,.player,.post,.friend,\
    .message,.prose>*,.filters a,.back,.facts,.toc,.progress,.side .meta,.reading>.cover,.actions,.reactions,.share,.around a,\
    .write label,.moods,.write .button,.search,.links,.numbers,.sky,.finds li,.way";
const PAGE: &str = "header.top,main,#frame>footer.bottom";

pub fn start() {
    on(&window(), "offline", |_: Event| runner::open(true)).forever();
}

/// Plays an effect and remembers that it was found, even for people who asked their system for
/// less movement: they get a sentence instead.
pub fn play(effect: Effect) {
    let id = match effect {
        Effect::BarrelRoll => "barrel-roll",
        Effect::SixSeven => "six-seven",
        Effect::Snap => "thanos",
        Effect::Gravity => "gravity",
        Effect::Life => "life",
        Effect::Matrix => "matrix",
        Effect::Runner => "dino",
        Effect::Sus => "sus",
        Effect::Nyan => "nyan",
        Effect::Fox => "fox-runner",
        Effect::Crab => "ferris",
        Effect::Padoru => "padoru",
        Effect::NewYear => "lunar-new-year",
        Effect::Petals => "konami",
        // The rush has to be won first.
        Effect::Zerg | Effect::Askew | Effect::TableFlip | Effect::Blink | Effect::Fireworks => "",
    };
    unlock(id);
    if calm() && !matches!(effect, Effect::NewYear | Effect::Runner | Effect::Zerg) {
        return say("你的系統設定要少一點動態，所以這個彩蛋只在心裡播放。");
    }
    match effect {
        Effect::BarrelRoll => move_page("rolling", 1_850),
        Effect::Askew => move_page("askew", 6_000),
        Effect::TableFlip => move_page("flipped", 2_250),
        Effect::Blink => move_page("blinking", 6_000),
        Effect::SixSeven => {
            move_page("shaking", 2_650);
            show(r#"<div class="egg palms" aria-hidden="true"><span>🤷</span><b>6</b><b>7</b><span>🤷</span></div>"#, 2_600);
        }
        Effect::Snap => snap(),
        Effect::Gravity => gravity(),
        Effect::Life => life::play(),
        Effect::Matrix => matrix(),
        Effect::Runner => runner::open(false),
        Effect::Zerg => zerg::start(),
        Effect::Sus => sus(),
        Effect::Nyan => show(&format!(r#"<div class="egg flying nyan" aria-hidden="true"><i></i>{}</div>"#, strip(&GALLOP, 4)), 4_500),
        Effect::Fox => show(&format!(r#"<div class="egg running" aria-hidden="true">{}</div>"#, strip(&GALLOP, 4)), 3_200),
        Effect::Crab => show(r#"<div class="egg scuttling" aria-hidden="true"><i>用 Rust 重寫！</i><span>🦀</span></div>"#, 8_000),
        Effect::Padoru => fountain::play(),
        Effect::NewYear => new_year(),
        Effect::Petals => rain(&["🦊", "🌸", "✨", "🍡", "🦊", "🌸"]),
        Effect::Fireworks => rain(&["🎆", "🎇", "✨", "🎉", "🦊"]),
    }
}

/// Puts a layer above the page for some time. The same one is not shown twice at once.
fn show(html: &str, milliseconds: i32) {
    let Some(layer) = from_html(html) else { return };
    if let Some(old) = find(&format!(".{}", layer.class_name().trim().replace(' ', "."))) {
        old.remove();
    }
    body().add(&layer);
    after(milliseconds, move || layer.remove()).forever();
}

/// The colours of the page as they are right now.
pub struct Colours {
    pub sky: String,
    pub ink: String,
    pub soft: String,
    pub dark: bool,
}

pub fn colours() -> Colours {
    let of = |name: &str| computed(&root(), name);
    Colours { sky: of("--sky"), ink: of("--ink"), soft: of("--soft"), dark: of("color-scheme") == "dark" }
}

pub fn screen() -> (f64, f64) {
    let size = |side: Result<baihu_dom::wasm_bindgen::JsValue, _>| side.ok().and_then(|side| side.as_f64()).unwrap_or(800.0);
    (size(window().inner_width()), size(window().inner_height()))
}

/// A canvas that is sharp on every screen. Its size and everything drawn are in CSS pixels.
pub fn canvas(width: f64, height: f64) -> Option<(HtmlCanvasElement, CanvasRenderingContext2d)> {
    let canvas: HtmlCanvasElement = make("canvas", "").dyn_into().ok()?;
    let density = window().device_pixel_ratio().clamp(1.0, 2.0);
    canvas.set_width((width * density).round() as u32);
    canvas.set_height((height * density).round() as u32);
    let pen: CanvasRenderingContext2d = canvas.get_context("2d").ok()??.dyn_into().ok()?;
    pen.scale(density, density).ok()?;
    Some((canvas, pen))
}

/// What is on the screen right now, in pieces that are never inside each other.
pub fn things() -> Vec<Element> {
    let (_, height) = screen();
    find_all(THINGS)
        .into_iter()
        .filter(|thing| {
            let place = thing.get_bounding_client_rect();
            let inside = thing.parent_element().is_some_and(|parent| parent.closest(THINGS).is_ok_and(|around| around.is_some()));
            place.width() > 0.0 && place.height() > 0.0 && place.bottom() > 0.0 && place.top() < height && !inside
        })
        .collect()
}

/// Turns the page around the middle of the screen. The header, the text and the footer are
/// moved separately, around the same point, so that the music strip stays where it is.
fn move_page(how: &'static str, milliseconds: i32) {
    let (width, height) = screen();
    let parts = find_all(PAGE);
    root().class("unsteady", true);
    for part in &parts {
        part.class(how, false);
        let place = part.get_bounding_client_rect();
        part.css("transform-origin", &format!("{:.0}px {:.0}px", width / 2.0 - place.left(), height / 2.0 - place.top()));
        part.class(how, true);
    }
    after(milliseconds, move || {
        for part in &parts {
            part.class(how, false);
        }
        // Some of these take a moment to swing back.
        after(650, move || {
            for part in &parts {
                part.css("transform-origin", "");
            }
            root().class("unsteady", false);
        })
        .forever();
    })
    .forever();
}

/// Half of everything turns to dust, exactly, and comes back later.
fn snap() {
    const CLOUDS: usize = 3;
    let mut things = things();
    let half = things.len().div_ceil(2);
    let gone: Vec<Element> = (0..half).map(|_| things.swap_remove(random(things.len()))).collect();
    let clouds: String = (0..CLOUDS)
        .map(|cloud| {
            format!(
                r#"<filter id="dust-{cloud}" x="-60%" y="-60%" width="220%" height="220%"><feTurbulence type="fractalNoise" baseFrequency=".85" numOctaves="2" seed="{cloud}"/><feDisplacementMap in="SourceGraphic" scale="0" xChannelSelector="R" yChannelSelector="G"/></filter>"#
            )
        })
        .collect();
    let Some(filters) = from_html(&format!(r#"<svg class="quiet" aria-hidden="true">{clouds}</svg>"#)) else { return };
    body().add(&filters);
    for (index, thing) in gone.iter().enumerate() {
        thing.css("filter", &format!("url(#dust-{})", index % CLOUDS));
        thing.css("pointer-events", "none");
    }
    let maps = filters.all("feDisplacementMap");
    let mut start = None;
    frames(move |at| {
        let passed = (at - *start.get_or_insert(at)) / 1_000.0;
        let dust = |cloud: usize| {
            let delay = cloud as f64 * 0.35;
            let leaving = ((passed - delay) / 1.5).clamp(0.0, 1.0);
            let back = ((passed - 4.4 - delay) / 1.2).clamp(0.0, 1.0);
            leaving * (1.0 - back)
        };
        for (cloud, map) in maps.iter().enumerate() {
            map.set("scale", &format!("{:.0}", dust(cloud).powi(2) * 150.0));
        }
        for (index, thing) in gone.iter().enumerate() {
            let dust = dust(index % CLOUDS);
            thing.css("opacity", &format!("{:.3}", 1.0 - dust.powf(1.4)));
            thing.css("translate", &format!("{:.0}px {:.0}px", dust * 46.0, dust * -30.0));
        }
        if passed < 6.5 {
            return true;
        }
        for thing in &gone {
            for name in ["filter", "opacity", "translate", "pointer-events"] {
                thing.css(name, "");
            }
        }
        filters.remove();
        false
    });
}

fn gravity() {
    let (_, height) = screen();
    let things = things();
    root().class("unsteady", true);
    for thing in &things {
        let fall = (height - thing.get_bounding_client_rect().bottom() - 6.0).max(0.0);
        thing.css("transition", &format!("transform {}ms cubic-bezier(.5,0,.75,1.4) {}ms", 900 + random(500), random(260)));
        thing.css("transform", &format!("translateY({fall:.0}px) rotate({}deg)", random(25) as i32 - 12));
    }
    after(4_200, move || {
        for thing in &things {
            thing.css("transition", "transform 900ms cubic-bezier(.2,.8,.2,1)");
            thing.css("transform", "");
        }
        after(1_000, move || {
            for thing in &things {
                thing.css("transition", "");
            }
            root().class("unsteady", false);
        })
        .forever();
    })
    .forever();
}

fn rain(what: &[&str]) {
    let drops: String = (0..36)
        .map(|index| {
            format!(
                r#"<span style="left:{}%;animation-delay:{}ms;animation-duration:{}ms;font-size:{}px">{}</span>"#,
                random(100),
                random(1_600),
                2_600 + random(1_800),
                18 + random(20),
                what[index % what.len()]
            )
        })
        .collect();
    show(&format!(r#"<div class="egg rain" aria-hidden="true">{drops}</div>"#), 6_100);
}

fn new_year() {
    const ANIMALS: [&str; 12] = ["🐀", "🐂", "🐅", "🐇", "🐉", "🐍", "🐎", "🐐", "🐒", "🐓", "🐕", "🐖"];
    // Close enough to the lunar year for the weeks in which this plays by itself.
    let animal = ANIMALS[(taipei(now()).year - 4).rem_euclid(12) as usize];
    if !calm() {
        rain(&["🧧", "🧧", "🧨", "🍊", "✨", animal]);
    }
    show(
        &format!(
            r#"<div class="egg banner" role="status"><b>新年快樂 {animal}</b><p>恭喜你發財　恭喜你精彩</p><small>劉德華（大概）</small></div>"#
        ),
        5_000,
    );
}

fn sus() {
    let moon = moon_picture(moon_phase(now()));
    let stars: String = (0..90)
        .map(|_| {
            let size = 1 + random(3);
            format!(
                r#"<i style="left:{}%;top:{}%;width:{size}px;height:{size}px;opacity:.{}"></i>"#,
                random(100),
                random(100),
                2 + random(8)
            )
        })
        .collect();
    show(
        &format!(
            r#"<div class="egg space" data-sky="night">{stars}<img src="{moon}" alt=""><span aria-hidden="true">ඞ</span><p role="status">baihu was not The Impostor.<small>1 Impostor remains.</small></p></div>"#
        ),
        6_000,
    );
}

fn matrix() {
    const LETTERS: &str = "ｱｲｳｴｵｶｷｸｹｺ01BAIHU165";
    const SIZE: f64 = 17.0;
    let (width, height) = screen();
    let Some((canvas, pen)) = canvas(width, height) else { return };
    let colours = colours();
    let letters: Vec<String> = LETTERS.chars().map(String::from).collect();
    canvas.set_class_name("egg matrix");
    pen.set_fill_style_str(&colours.ink);
    pen.fill_rect(0.0, 0.0, width, height);
    pen.set_font(&format!("{SIZE}px monospace"));
    body().add(&canvas);
    let mut drops: Vec<f64> = (0..(width / SIZE).ceil() as usize).map(|_| -(random(40) as f64)).collect();
    let mut start = None;
    let mut drawn = 0;
    frames(move |at| {
        let passed = at - *start.get_or_insert(at);
        while drawn < (passed / 34.0) as u32 {
            drawn += 1;
            pen.set_global_alpha(0.1);
            pen.set_fill_style_str(&colours.ink);
            pen.fill_rect(0.0, 0.0, width, height);
            pen.set_global_alpha(1.0);
            pen.set_fill_style_str(&colours.sky);
            for (column, y) in drops.iter_mut().enumerate() {
                let _ = pen.fill_text(pick(&letters), column as f64 * SIZE, *y * SIZE);
                *y = if *y * SIZE > height && random(30) == 0 { 0.0 } else { *y + 1.0 };
            }
        }
        if passed > 5_600.0 {
            canvas.remove();
        }
        passed <= 5_600.0
    });
}

/// `rm -rf /`: the whole page goes black, as if the machine had died. Nothing is stored, so
/// loading the page again brings everything back.
pub fn crash() {
    let page = root();
    if page.has_class("crashed") {
        return;
    }
    music("pause");
    if let Some(screen) = from_html(r#"<div class="dead" role="alert"><i></i><p>（重新整理頁面即可復原）</p></div>"#) {
        // Outside of <body>, which is hidden from now on.
        page.add(&screen);
        page.class("crashed", true);
    }
    // Nothing on the page may react any more; the browser's own keys still do.
    listen(&window(), "keydown", How { capture: true, active: false }, |event: KeyboardEvent| event.stop_immediate_propagation()).forever();
}

/// Tells the player, which belongs to another program, what to do.
pub fn music(what: &str) {
    let details = CustomEventInit::new();
    details.set_detail(&what.into());
    if let Ok(event) = CustomEvent::new_with_event_init_dict("baihu-music", &details) {
        let _ = document().dispatch_event(&event);
    }
}
