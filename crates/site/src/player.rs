//! Music: a strip at the bottom that appears with the first song and stays while the pages
//! above it change. Songs start only when someone asks for them, and repeat until told
//! otherwise.

use baihu_core::text::clock;
use baihu_dom::wasm_bindgen::{JsCast, JsValue};
use baihu_dom::web_sys::{CustomEvent, DomParser, Element, Event, HtmlAudioElement, HtmlElement, MouseEvent, SupportedType};
use baihu_dom::{Ext, announce, body, document, find, from_html, get, member, on, parse, spawn, within};
use std::cell::RefCell;

struct Track {
    title: String,
    url: String,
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

const STRIP: &str = r#"<section class="player" aria-label="音樂">
<button type="button" data-do="previous" aria-label="上一首"><svg viewBox="0 0 16 16" aria-hidden="true"><path d="M13 2v12L5 8zM3 2h1.6v12H3z"/></svg></button>
<button type="button" data-do="toggle" aria-label="播放"><svg viewBox="0 0 16 16" aria-hidden="true"><path d="M3 1.5v13l11-6.5z"/></svg></button>
<button type="button" data-do="next" aria-label="下一首"><svg viewBox="0 0 16 16" aria-hidden="true"><path d="M3 2v12l8-6zM11.4 2H13v12h-1.6z"/></svg></button>
<p class="name"></p>
<input type="range" min="0" max="1" step="any" value="0" aria-label="播放位置">
<p class="time"></p>
<button type="button" data-do="close" aria-label="關掉音樂"><svg viewBox="0 0 16 16" aria-hidden="true"><path d="M3.4 2.3 8 6.9l4.6-4.6 1.1 1.1L9.1 8l4.6 4.6-1.1 1.1L8 9.1l-4.6 4.6-1.1-1.1L6.9 8 2.3 3.4z"/></svg></button>
</section>"#;

pub fn start() {
    on(&document(), "click", |event: MouseEvent| {
        if within(&event, "[data-play]").is_some() {
            control("toggle");
        } else if let Some(button) = within(&event, ".player [data-do]") {
            control(&button.attr("data-do").unwrap_or_default());
        }
    })
    .forever();
    // The terminal can do this too.
    on(&document(), "baihu-music", |event: CustomEvent| control(&event.detail().as_string().unwrap_or_default())).forever();
}

fn control(what: &str) {
    match (what, playing()) {
        ("close", _) => close(),
        ("pause", None) => {}
        (_, None) => spawn(begin()),
        ("previous", _) => skip(-1),
        ("next", _) => skip(1),
        ("play", Some(true)) | ("pause", Some(false)) => {}
        _ => toggle(),
    }
}

/// The button on the front page shows what the strip does.
pub fn opened() {
    show();
}

fn with<T>(work: impl FnOnce(&mut Player) -> T) -> Option<T> {
    PLAYER.with_borrow_mut(|player| player.as_mut().map(work))
}

fn playing() -> Option<bool> {
    with(|player| !player.audio.paused())
}

/// The list is part of the front page, so on other pages that is fetched first.
async fn tracks() -> Vec<Track> {
    let mut holder = find("[data-tracks]");
    if holder.is_none()
        && let Ok(home) = get("/").await
        && let Ok(home) = DomParser::new().and_then(|parser| parser.parse_from_string(&home.text, SupportedType::TextHtml))
    {
        holder = home.query_selector("[data-tracks]").ok().flatten();
    }
    let list: JsValue = parse(&holder.and_then(|holder| holder.attr("data-tracks")).unwrap_or_default());
    (0..)
        .map(|index: usize| member(&list, &index.to_string()))
        .take_while(JsValue::is_object)
        .map(|track| {
            let text = |name| member(&track, name).as_string().unwrap_or_default();
            Track { title: text("title"), url: text("file") }
        })
        .collect()
}

async fn begin() {
    let tracks = tracks().await;
    if tracks.is_empty() || playing().is_some() {
        return;
    }
    let (Ok(audio), Some(strip)) = (HtmlAudioElement::new(), from_html(STRIP)) else { return };
    audio.set_loop(true);
    for kind in ["play", "pause", "timeupdate", "durationchange", "emptied"] {
        on(&audio, kind, |_: Event| show()).forever();
    }
    on(&audio, "error", |_: Event| {
        if let Some(name) = find(".player .name") {
            name.say("這首歌放不出來，換一首試試。");
        }
    })
    .forever();
    if let Some(slider) = strip.one("input") {
        on(&slider, "input", |_: Event| {
            with(|player| player.dragging = true);
            show_time();
        })
        .forever();
        on(&slider, "change", |event: Event| {
            let Some(slider) = event.target().and_then(|slider| slider.dyn_into::<Element>().ok()) else { return };
            with(|player| {
                player.dragging = false;
                player.audio.set_current_time(slider.value().parse().unwrap_or(0.0));
            });
        })
        .forever();
    }
    body().add(&strip);
    PLAYER.set(Some(Player { audio, strip, tracks, current: 0, dragging: false }));
    load(0);
    announce("dj");
}

fn load(index: usize) {
    with(|player| {
        player.current = index;
        let track = &player.tracks[index];
        player.audio.set_src(&track.url);
        if let Some(name) = player.strip.one(".name") {
            name.say(&track.title);
        }
        let several = player.tracks.len() > 1;
        for button in player.strip.all("[data-do=previous], [data-do=next]") {
            button.show(several);
        }
        describe(&track.title);
        play(player);
    });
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

fn close() {
    if let Some(player) = PLAYER.take() {
        let _ = player.audio.pause();
        player.audio.set_src("");
        player.strip.remove();
    }
    show();
}

fn show() {
    let on = playing();
    let icon = if on == Some(true) { PAUSE } else { PLAY };
    let label = if on == Some(true) { "暫停" } else { "播放" };
    for (selector, labelled) in [("[data-do=toggle]", true), ("[data-play]", false)] {
        let Some(button) = find(selector) else { continue };
        if labelled {
            button.set("aria-label", label);
        }
        if let Some(path) = button.one("path") {
            path.set("d", icon);
        }
    }
    if let (Some(title), Some(name)) = (with(|player| player.tracks[player.current].title.clone()), find("[data-play] span")) {
        name.say(&title);
    }
    show_time();
}

fn show_time() {
    with(|player| {
        let whole = player.audio.duration();
        let whole = if whole.is_finite() { whole } else { 0.0 };
        let Some(slider) = player.strip.one("input") else { return };
        let at = if player.dragging { slider.value().parse().unwrap_or(0.0) } else { player.audio.current_time() };
        slider.set("max", &format!("{:.1}", whole.max(1.0)));
        if !player.dragging {
            slider.set_value(&at.to_string());
        }
        slider
            .html()
            .unchecked_ref::<HtmlElement>()
            .style()
            .set_property("--played", &format!("{:.2}%", if whole > 0.0 { at / whole * 100.0 } else { 0.0 }))
            .ok();
        let time = format!("{}／{}", clock(at), clock(whole));
        slider.set("aria-valuetext", &time);
        if let Some(place) = player.strip.one(".time") {
            place.say(&time);
        }
    });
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
