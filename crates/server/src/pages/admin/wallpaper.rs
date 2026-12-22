//! The pictures behind the pages, one for computers and one for phones, in the same place.

use super::{Tab, desk, picture_field};
use crate::pages::layout::View;
use crate::wallpaper::{Device, Wallpaper};
use baihu_core::crop::CENTER;
use baihu_core::sky::Sky;
use maud::{Html, html};

/// `shown` is the one to begin with; a switch shows the other. That works without a script.
pub fn wallpaper(view: &View, shown: Device, problem: &str) -> Html {
    let wallpaper = view.library.wallpaper.as_ref();
    let names = [(Device::Computer, "電腦"), (Device::Phone, "手機")];
    desk(
        view,
        Tab::Wallpaper,
        Tab::Wallpaper.name(),
        html! {
            header.heading { h1 lang="ja" { (Tab::Wallpaper.name()) } }
            form.write method="post" action="/admin/wallpaper" enctype="multipart/form-data" data-unsaved {
                p.problem role="alert" { (problem) }
                fieldset.switch {
                    legend.quiet { "哪一種螢幕" }
                    @for (device, name) in names {
                        label { input type="radio" name="screen" value=(device.key()) checked[device == shown]; span { (name) } }
                    }
                }
                @for (device, _) in names {
                    @let chosen = wallpaper.map(|wallpaper| wallpaper.on(device)).filter(|screen| !screen.borrowed);
                    div data-for=(device.key()) {
                        (picture_field(device.key(), chosen.map_or("", |screen| &screen.url), Some(chosen.map_or(CENTER, |screen| screen.crop())), "桌布"))
                        p.meta { "沒有放的話，會用" (if device == Device::Phone { "電腦" } else { "手機" }) "的那一張。" }
                    }
                }
                label.check { input type="checkbox" name="colours" value="1" checked[wallpaper.is_none_or(|wallpaper| wallpaper.colours)]; "網站的顏色跟著桌布走" }
                button.button { "儲存" }
            }
            @if let Some(wallpaper) = wallpaper {
                section { h2 lang="ja" { "一日のうつろい" } @for (device, _) in names { (samples(wallpaper, device)) } }
            }
        },
    )
}

/// The front page in small, once for every sky, because the owner cannot wait for the night to
/// see how a picture looks then.
fn samples(wallpaper: &Wallpaper, device: Device) -> Html {
    let screen = wallpaper.on(device);
    html! {
        div.samples data-for=(device.key()) {
            @for (sky, name) in Sky::ALL.into_iter().zip(["清晨", "白天", "黃昏", "夜晚"]) {
                figure data-sky=(sky.key()) data-choice="auto" {
                    div class=(device.key()) { img src=(screen.url) alt="" style=(screen.crop().style()) loading="lazy"; p { "Aa" } }
                    figcaption { (name) }
                }
            }
        }
    }
}
