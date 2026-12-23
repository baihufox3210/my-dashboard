//! How often the page is drawn in a second, in the corner of every page. The owner turns it on
//! for one browser, on the page about the system.

use baihu_dom::web_sys::Event;
use baihu_dom::{Ext, Store, body, find, frames, make, on, within};

const KEY: &str = "fps";
/// Milliseconds from one number to the next.
const EVERY: f64 = 500.0;

pub fn start() {
    let shown = Store::Local.get(KEY).is_some();
    if let Some(setting) = find("[data-fps]") {
        setting.show(true);
        if shown && let Some(field) = setting.one("input") {
            field.set("checked", "");
        }
        on(&setting, "change", |event: Event| {
            let Some(field) = within(&event, "input") else { return };
            if field.checked() {
                Store::Local.set(KEY, "1");
                count();
            } else {
                Store::Local.remove(KEY);
                if let Some(place) = find(".fps") {
                    place.remove();
                }
            }
        })
        .forever();
    }
    if shown {
        count();
    }
}

fn count() {
    let place = make("p", "fps");
    place.set("aria-hidden", "true");
    body().add(&place);
    let (mut since, mut drawn) = (None, 0.0);
    frames(move |at| {
        let passed = at - *since.get_or_insert(at);
        if passed >= EVERY {
            // A page that nobody sees is not drawn, and that says nothing about how fast it is.
            if passed < 2.0 * EVERY {
                place.say(&format!("{:.0} FPS", drawn * 1_000.0 / passed));
            }
            (since, drawn) = (Some(at), 0.0);
        }
        drawn += 1.0;
        place.is_connected()
    });
}
