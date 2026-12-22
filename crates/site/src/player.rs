//! Music. The front page has the controls; with the first song a copy of them appears along the
//! bottom of the screen and stays while the pages above it change. Songs start only when someone
//! asks for them, and repeat until told otherwise.

use baihu_core::text::clock;
use baihu_dom::wasm_bindgen::{JsCast, JsValue};
use baihu_dom::web_sys::{CustomEvent, DomParser, Element, Event, HtmlAudioElement, MouseEvent, SupportedType};
use baihu_dom::{Ext, announce, body, document, find, find_all, get, member, on, parse, spawn, within};
use std::cell::RefCell;

struct Track {
    title: String,
    url: String,
    seconds: f64,
}

struct Player {
    audio: HtmlAudioElement,
    strip: Element,
    tracks: Vec<Track>,
    current: usize,
    /// The time shown stays under the finger while it is being dragged.
    dragging: bool,
}

thread_local! {
    static PLAYER: RefCell<Option<Player>> = const { RefCell::new(None) };
}

const PLAY: &str = "M3 1.5v13l11-6.5z";
const PAUSE: &str = "M3 2h3.6v12H3zM9.4 2H13v12H9.4z";

pub fn start() {
    on(&document(), "click", |event: MouseEvent| {
        if let Some(button) = within(&event, ".player [data-do]") {
            control(&button.attr("data-do").unwrap_or_default());
        }
    })
    .forever();
    for (kind, dragging) in [("input", true), ("change", false)] {
        on(&document(), kind, move |event: Event| {
            if let Some(slider) = within(&event, ".player input") {
                drag(&slider, dragging);
            }
        })
        .forever();
    }
    // The terminal can do this too.
    on(&document(), "baihu-music", |event: CustomEvent| control(&event.detail().as_string().unwrap_or_default())).forever();
}

fn control(what: &str) {
    match (what, playing()) {
        ("close", _) => close(),
        ("pause", None) => {}
        (_, None) => spawn(begin(0.0)),
        ("previous", _) => skip(-1),
        ("next", _) => skip(1),
        ("play", Some(true)) | ("pause", Some(false)) => {}
        _ => toggle(),
    }
}

/// The controls on the front page show what is going on when it is opened.
pub fn opened() {
    show();
}

fn with<T>(work: impl FnOnce(&mut Player) -> T) -> Option<T> {
    PLAYER.with_borrow_mut(|player| player.as_mut().map(work))
}

fn playing() -> Option<bool> {
    with(|player| !player.audio.paused())
}

/// The part of the front page with the list and the controls. On other pages that is fetched.
async fn source() -> Option<Element> {
    if let Some(here) = find("[data-tracks]") {
        return Some(here);
    }
    let home = get("/").await.ok()?;
    DomParser::new().ok()?.parse_from_string(&home.text, SupportedType::TextHtml).ok()?.query_selector("[data-tracks]").ok()?
}

fn tracks(list: &str) -> Vec<Track> {
    let list = parse(list);
    (0..)
        .map(|index: usize| member(&list, &index.to_string()))
        .take_while(JsValue::is_object)
        .map(|track| {
            let text = |name| member(&track, name).as_string().unwrap_or_default();
            Track { title: text("title"), url: text("file"), seconds: member(&track, "seconds").as_f64().unwrap_or(0.0) }
        })
        .collect()
}

async fn begin(at: f64) {
    let Some(source) = source().await else { return };
    let tracks = tracks(&source.attr("data-tracks").unwrap_or_default());
    if tracks.is_empty() || playing().is_some() {
        return;
    }
    let copy = source.one(".player").and_then(|controls| document().import_node_with_deep(&controls, true).ok());
    let (Ok(audio), Some(strip)) = (HtmlAudioElement::new(), copy.and_then(|copy| copy.dyn_into::<Element>().ok())) else { return };
    strip.unset("hidden");
    audio.set_loop(true);
    for kind in ["play", "pause", "timeupdate", "durationchange", "emptied"] {
        on(&audio, kind, |_: Event| show()).forever();
    }
    on(&audio, "error", |_: Event| {
        // Turning the music off ends in an error as well.
        if playing().is_some() {
            show_name("這首歌放不出來，換一首試試。");
        }
    })
    .forever();
    body().add(&strip);
    PLAYER.set(Some(Player { audio, strip, tracks, current: 0, dragging: false }));
    load(0);
    if at > 0.0 {
        with(|player| player.audio.set_current_time(at));
    }
    announce("dj");
}

fn load(index: usize) {
    with(|player| {
        player.current = index;
        let track = &player.tracks[index];
        player.audio.set_src(&track.url);
        describe(&track.title);
        play(player);
    });
    show();
}

/// Browsers answer with a promise that fails when the song is changed too quickly.
fn play(player: &Player) {
    if let Ok(started) = player.audio.play() {
        spawn(async move { drop(baihu_dom::wasm_bindgen_futures::JsFuture::from(started).await) });
    }
}

fn toggle() {
    with(|player| if player.audio.paused() { play(player) } else { drop(player.audio.pause()) });
}

fn skip(by: isize) {
    if let Some(next) = with(|player| (player.current as isize + by).rem_euclid(player.tracks.len() as isize) as usize) {
        load(next);
    }
}

/// Moving the slider before anything plays starts the song there.
fn drag(slider: &Element, dragging: bool) {
    let at = slider.value().parse().unwrap_or(0.0);
    let moved = with(|player| {
        player.dragging = dragging;
        if !dragging {
            player.audio.set_current_time(at);
        }
        player.audio.duration()
    });
    match moved {
        Some(whole) => show_time(at, whole),
        None if !dragging => spawn(begin(at)),
        None => {}
    }
}

fn close() {
    if let Some(player) = PLAYER.take() {
        let _ = player.audio.pause();
        player.audio.set_src("");
        player.strip.remove();
        // The next time it starts with the first song again.
        show_name(&player.tracks[0].title);
        show_time(0.0, player.tracks[0].seconds);
    }
    show();
}

fn show() {
    let on = playing() == Some(true);
    for button in find_all(".player [data-do=toggle]") {
        button.set("aria-label", if on { "暫停" } else { "播放" });
        if let Some(path) = button.one("path") {
            path.set("d", if on { PAUSE } else { PLAY });
        }
    }
    let now = with(|player| {
        let at = if player.dragging { None } else { Some(player.audio.current_time()) };
        (player.tracks[player.current].title.clone(), at, player.audio.duration())
    });
    match now {
        Some((title, at, whole)) => {
            show_name(&title);
            if let Some(at) = at {
                show_time(at, whole);
            }
        }
        None => {
            for slider in find_all(".player input") {
                slider.set_value("0");
                slider.css("--played", "0%");
            }
        }
    }
}

fn show_name(name: &str) {
    for place in find_all(".player .name") {
        place.say(name);
    }
}

fn show_time(at: f64, whole: f64) {
    if !whole.is_finite() {
        return;
    }
    let time = format!("{}／{}", clock(at), clock(whole));
    for slider in find_all(".player input") {
        slider.set("max", &format!("{:.1}", whole.max(1.0)));
        slider.set_value(&at.to_string());
        slider.css("--played", &format!("{:.2}%", if whole > 0.0 { at / whole * 100.0 } else { 0.0 }));
        slider.set("aria-valuetext", &time);
    }
    for place in find_all(".player .time") {
        place.say(&time);
    }
}

/// What phones show on the lock screen.
fn describe(title: &str) {
    use baihu_dom::js_sys::{Array, Function, Object, Reflect};
    let global = baihu_dom::window();
    let (Ok(session), Ok(kind)) =
        (Reflect::get(&global.navigator(), &"mediaSession".into()), Reflect::get(&global, &"MediaMetadata".into()))
    else {
        return;
    };
    let Some(kind) = kind.dyn_ref::<Function>() else { return };
    let about = Object::new();
    let artist = find(".mark span").map(|name| name.words()).unwrap_or_default();
    let _ = Reflect::set(&about, &"title".into(), &title.into());
    let _ = Reflect::set(&about, &"artist".into(), &artist.into());
    if let Ok(metadata) = Reflect::construct(kind, &Array::of1(&about)) {
        let _ = Reflect::set(&session, &"metadata".into(), &metadata);
    }
}
