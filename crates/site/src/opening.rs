//! People who come from somewhere else see black first, and the moon on its way out of the shadow
//! of the earth. That gives the pictures and the letters time to arrive. Then the black lifts, and
//! the moon goes to its place on the page: on the front page it becomes the portrait.

use baihu_dom::js_sys::{Array, Function, Promise};
use baihu_dom::wasm_bindgen::{JsCast, JsValue};
use baihu_dom::wasm_bindgen_futures::{JsFuture, future_to_promise};
use baihu_dom::web_sys::{Animation, Element, Event, HtmlImageElement};
use baihu_dom::{Ext, How, animate, computed, document, find, find_all, finished, listen, member, redraws, root, sleep, spawn, window};

/// Nobody waits longer than this, in milliseconds since they asked for the page.
const PATIENCE: f64 = 3_500.0;
/// Milliseconds until the black is gone, until the moon is in its place, and until it has become
/// what is there.
const LIFTING: f64 = 700.0;
const WAY: f64 = 900.0;
const BECOMING: f64 = 380.0;
/// The picture behind the page comes to rest a little later than everything else.
const SETTLING: f64 = 1_800.0;
/// Where the moon can go, the best place first, and how much of that place is moon.
const PLACES: [(&str, f64); 3] =
    [("#main .portrait .avatar", 1.0), ("#main .moonlight .moon", 1.0), ("#main .progress .moon-glyph", 0.875)];
/// How large the moon is drawn and shown, see `.orb`.
const DRAWN: f64 = 320.0;
const SHOWN: f64 = 0.27;

/// Whether the page is still behind the black.
pub fn covers() -> bool {
    find(".opening:not(.over)").is_some_and(|sky| sky.client_height() > 0 && computed(&sky, "visibility") == "visible")
}

/// Returns when nothing of it is left. `wall` is for the picture behind the page.
pub async fn play(wall: Promise) {
    let Some(sky) = find(".opening") else { return };
    if covers()
        && let (Some(night), Some(light), Some(moon)) = (sky.one(".night"), sky.one(".light"), sky.one(".orb"))
    {
        let mut hands = Vec::new();
        let hurry = Promise::new(&mut |done, _| {
            for kind in ["pointerdown", "keydown", "wheel"] {
                let (first, done) = (How { capture: true, ..How::default() }, done.clone());
                hands.push(listen(&window(), kind, first, move |_: Event| drop(done.call1(&JsValue::NULL, &true.into()))));
            }
            if came_back() {
                let _ = done.call1(&JsValue::NULL, &true.into());
            }
        });
        let ready = Promise::all_settled(&Array::of4(&risen(&moon), &wall, &letters(), &pictures()));
        let hurried = first(&[&ready, &enough(), &hurry]).await;
        // It breathes while it waits, and goes on from there.
        let bright = computed(&light, "opacity");
        sky.class("over", true);
        colour();
        lift(&night, &moon, bright, &hurry, hurried).await;
    }
    colour();
    sky.remove();
}

/// Whichever comes first. `true` when somebody does not want to wait.
async fn first(moments: &[&Promise]) -> bool {
    let moments: Array = moments.iter().collect();
    JsFuture::from(Promise::race(&moments)).await.is_ok_and(|what| what.as_bool() == Some(true))
}

async fn lift(night: &Element, moon: &Element, mut bright: String, hurry: &Promise, hurried: bool) {
    let quick = if hurried { 0.5 } else { 1.0 };
    // Both look the same. Firefox needs half as long for a colour, and a picture that covers the
    // window would keep it from everything else for as long as that moves.
    let gone =
        if redraws() { ("backgroundColor", vec!["#000".into(), "transparent".into()]) } else { ("opacity", vec!["1".into(), "0".into()]) };
    let black = animate(night, "", &[gone], LIFTING * quick, "ease-in-out");
    if !redraws() {
        settle();
    }
    if let Some((place, share)) = place().filter(|_| !hurried) {
        place.css("opacity", "0");
        let (from, to) = (moon.get_bounding_client_rect(), place.get_bounding_client_rect());
        let across = to.left() + to.width() / 2.0 - from.left() - from.width() / 2.0;
        let down = to.top() + to.height() / 2.0 - from.top() - from.height() / 2.0;
        let way = vec![
            format!("translate(0px,0px) scale({SHOWN})"),
            format!("translate({across:.2}px,{down:.2}px) scale({:.4})", to.width() * share / DRAWN),
        ];
        let flight = animate(moon, "", &[("transform", way), ("opacity", vec![bright, "1".into()])], WAY, "cubic-bezier(.6,0,.2,1)");
        if let Some(end) = flight.and_then(|flight| flight.finished().ok()) {
            first(&[end.as_ref(), hurry]).await;
        }
        place.css("opacity", "");
        bright = "1".into();
    }
    let becoming = animate(moon, "", &[("opacity", vec![bright, "0".into()])], BECOMING * quick, "ease-out");
    for end in [becoming, black].into_iter().flatten() {
        finished(&end).await;
    }
}

/// The picture behind the page comes to rest, as if somebody had just looked up.
fn settle() {
    let Some(wall) = find(".wall") else { return };
    spawn(async move {
        let way = vec!["scale(1.07)".into(), "scale(1)".into()];
        if let Some(settling) = animate(&wall, "", &[("transform", way)], SETTLING, "cubic-bezier(.2,.6,.2,1)") {
            finished(&settling).await;
            settling.cancel();
        }
    });
}

/// Where the moon goes, unless that is out of sight.
fn place() -> Option<(Element, f64)> {
    let (wide, high) = (f64::from(root().client_width()), f64::from(root().client_height()));
    PLACES.iter().find_map(|(place, share)| {
        let place = find(place)?;
        let at = place.get_bounding_client_rect();
        let seen = at.width() > 0.0 && at.left() >= 0.0 && at.right() <= wide && at.top() >= 0.0 && at.bottom() <= high;
        seen.then_some((place, *share))
    })
}

/// The bars of the browser were black as well.
fn colour() {
    if let Some(black) = find("meta[name=theme-color][data-opening]") {
        black.remove();
    }
}

/// Somebody who goes back has seen the page before.
fn came_back() -> bool {
    let loaded = window().performance().map(|clock| clock.get_entries_by_type("navigation").get(0));
    loaded.is_some_and(|loaded| member(&loaded, "type").as_string().as_deref() == Some("back_forward"))
}

fn enough() -> Promise {
    let passed = window().performance().map_or(0.0, |clock| clock.now());
    future_to_promise(async move {
        sleep((PATIENCE - passed).max(0.0) as i32).await;
        Ok(JsValue::UNDEFINED)
    })
}

/// The moon has left the shadow.
fn risen(moon: &Element) -> Promise {
    let leaving = || {
        let shadow = moon.one("i")?;
        let ask: Function = member(&shadow, "getAnimations").dyn_into().ok()?;
        member(&ask.call0(&shadow).ok()?, "0").dyn_into::<Animation>().ok()?.finished().ok()
    };
    leaving().unwrap_or_else(|| Promise::resolve(&JsValue::UNDEFINED))
}

fn letters() -> Promise {
    member(&member(&document(), "fonts"), "ready").dyn_into().unwrap_or_else(|_| Promise::resolve(&JsValue::UNDEFINED))
}

/// The pictures that can be seen without scrolling.
fn pictures() -> Promise {
    let high = f64::from(root().client_height());
    let seen = Array::new();
    for picture in find_all("#main img") {
        let at = picture.get_bounding_client_rect();
        if at.width() > 0.0 && at.top() < high && at.bottom() > 0.0 {
            seen.push(&picture.unchecked_ref::<HtmlImageElement>().decode());
        }
    }
    Promise::all_settled(&seen)
}
