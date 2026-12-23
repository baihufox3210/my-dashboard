//! Music. A note in the corner opens the controls. It belongs to the frame, which stays while the
//! pages change, so a song goes on. The last part of the front page has controls of its own if
//! there is room for them, and the note is gone there. Songs start only when someone asks for
//! them, and repeat until told otherwise.

use baihu_core::text::clock;
use baihu_dom::wasm_bindgen::{JsCast, JsValue};
use baihu_dom::web_sys::{CustomEvent, Element, Event, HtmlAudioElement, KeyboardEvent, MouseEvent, PointerEvent};
use baihu_dom::{Ext, announce, document, find, find_all, member, on, parse, spawn, window, within};
use std::cell::RefCell;

struct Track {
    title: String,
    url: String,
}

struct Player {
    audio: HtmlAudioElement,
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
        if let Some(button) = within(&event, ".controls [data-do]") {
            control(&button.attr("data-do").unwrap_or_default());
        } else if within(&event, ".player .note").is_some() {
            unfold(!unfolded());
        }
    })
    .forever();
    on(&document(), "pointerdown", |event: PointerEvent| {
        if unfolded() && within(&event, ".player").is_none() {
            unfold(false);
        }
    })
    .forever();
    on(&document(), "keydown", |event: KeyboardEvent| {
        if event.key() == "Escape" && unfolded() {
            unfold(false);
            if let Some(note) = find(".player .note") {
                Ext::focus(&note);
            }
        }
    })
    .forever();
    for (kind, dragging) in [("input", true), ("change", false)] {
        on(&document(), kind, move |event: Event| {
            if let Some(slider) = within(&event, ".controls input") {
                drag(&slider, dragging);
            }
        })
        .forever();
    }
    // The terminal can do this too.
    on(&document(), "baihu-music", |event: CustomEvent| control(&event.detail().as_string().unwrap_or_default())).forever();
}

/// The controls of a new page do not know yet what is playing.
pub fn opened() {
    show();
}

fn unfolded() -> bool {
    find(".player").is_some_and(|player| player.has_class("open"))
}

fn unfold(on: bool) {
    let Some(player) = find(".player") else { return };
    player.class("open", on);
    if let Some(note) = player.one(".note") {
        note.set("aria-expanded", if on { "true" } else { "false" });
        note.set("aria-label", if on { "收起音樂" } else { "音樂" });
    }
}

fn control(what: &str) {
    match (what, playing()) {
        ("pause", None) => {}
        (_, None) => begin(0.0),
        ("previous", _) => skip(-1),
        ("next", _) => skip(1),
        ("play", Some(true)) | ("pause", Some(false)) => {}
        _ => toggle(),
    }
}

fn with<T>(work: impl FnOnce(&mut Player) -> T) -> Option<T> {
    PLAYER.with_borrow_mut(|player| player.as_mut().map(work))
}

fn playing() -> Option<bool> {
    with(|player| !player.audio.paused())
}

fn tracks() -> Vec<Track> {
    let list = parse(&find("[data-tracks]").and_then(|player| player.attr("data-tracks")).unwrap_or_default());
    (0..)
        .map(|index: usize| member(&list, &index.to_string()))
        .take_while(JsValue::is_object)
        .map(|track| {
            let text = |name| member(&track, name).as_string().unwrap_or_default();
            Track { title: text("title"), url: text("file") }
        })
        .collect()
}

fn begin(at: f64) {
    let tracks = tracks();
    let Some(audio) = HtmlAudioElement::new().ok().filter(|_| !tracks.is_empty()) else { return };
    audio.set_loop(true);
    for kind in ["play", "pause", "timeupdate", "durationchange", "emptied"] {
        on(&audio, kind, |_: Event| show()).forever();
    }
    on(&audio, "error", |_: Event| {
        for name in find_all(".controls .name") {
            name.say("這首歌現在放不出來。");
        }
    })
    .forever();
    PLAYER.set(Some(Player { audio, tracks, current: 0, dragging: false }));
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
        None if !dragging => begin(at),
        None => {}
    }
}

fn show() {
    let now = with(|player| {
        let at = (!player.dragging).then(|| player.audio.current_time());
        (player.tracks[player.current].title.clone(), at, player.audio.duration(), !player.audio.paused())
    });
    let (Some((title, at, whole, on)), Some(player)) = (now, find(".player")) else { return };
    let state = if on { "playing" } else { "paused" };
    if player.attr("data-state").as_deref() != Some(state) {
        player.set("data-state", state);
    }
    for name in find_all(".controls .name") {
        name.say(&title);
    }
    for button in find_all(".controls [data-do=toggle]") {
        let label = if on { "暫停" } else { "播放" };
        if button.attr("aria-label").as_deref() != Some(label) {
            button.set("aria-label", label);
            if let Some(path) = button.one("path") {
                path.set("d", if on { PAUSE } else { PLAY });
            }
        }
    }
    if let Some(at) = at {
        show_time(at, whole);
    }
}

fn show_time(at: f64, whole: f64) {
    if !whole.is_finite() {
        return;
    }
    let text = format!("{}／{}", clock(at), clock(whole));
    for place in find_all(".player,.dock") {
        place.css("--played", &format!("{:.2}%", if whole > 0.0 { at / whole * 100.0 } else { 0.0 }));
    }
    for slider in find_all(".controls input") {
        slider.set("max", &format!("{:.1}", whole.max(1.0)));
        slider.set_value(&at.to_string());
        slider.set("aria-valuetext", &text);
    }
    for time in find_all(".controls .time") {
        time.say(&text);
    }
}

/// What phones show on the lock screen.
fn describe(title: &str) {
    use baihu_dom::js_sys::{Array, Function, Object, Reflect};
    let global = window();
    let (Ok(session), Ok(kind)) =
        (Reflect::get(&global.navigator(), &"mediaSession".into()), Reflect::get(&global, &"MediaMetadata".into()))
    else {
        return;
    };
    let Some(kind) = kind.dyn_ref::<Function>() else { return };
    let about = Object::new();
    let artist = find(".mark").map(|name| name.words()).unwrap_or_default();
    let _ = Reflect::set(&about, &"title".into(), &title.into());
    let _ = Reflect::set(&about, &"artist".into(), &artist.into());
    if let Ok(metadata) = Reflect::construct(kind, &Array::of1(&about)) {
        let _ = Reflect::set(&session, &"metadata".into(), &metadata);
    }
}
