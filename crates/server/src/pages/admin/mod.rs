//! Pages only the owner can open. Everything on them is an ordinary form or link;
//! `crates/studio` makes writing, uploading and sorting nicer.

pub mod charts;
pub mod editor;
pub mod guestbook;
pub mod lists;
pub mod overview;
pub mod posts;
pub mod profile;
pub mod system;
pub mod visits;
pub mod wallpaper;

use super::layout::{Head, Section, View, page};
use baihu_core::crop::Crop;
use baihu_core::time::{clock_label, date_label, full_date, local_day, relative, to_iso};
use maud::{Html, html};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Overview,
    Posts,
    Guestbook,
    Friends,
    Music,
    Profile,
    Wallpaper,
    Visits,
    System,
}

/// The last column is what a link says to people who point at it.
const TABS: [(Tab, &str, &str, &str); 9] = [
    (Tab::Overview, "/admin", "概要", "總覽"),
    (Tab::Posts, "/admin/posts", "記事と作品", "文章與作品"),
    (Tab::Guestbook, "/admin/guestbook", "伝言板", "留言板"),
    (Tab::Friends, "/admin/friends", "友だち", "朋友"),
    (Tab::Music, "/admin/music", "音楽", "音樂"),
    (Tab::Profile, "/admin/profile", "プロフィール", "個人資料"),
    (Tab::Wallpaper, "/admin/wallpaper", "壁紙", "桌布"),
    (Tab::Visits, "/admin/visits", "アクセス解析", "流量"),
    (Tab::System, "/admin/system", "システム", "系統"),
];

impl Tab {
    fn name(self) -> &'static str {
        TABS.iter().find(|(tab, ..)| *tab == self).map_or("", |(_, _, name, _)| name)
    }
}

/// What a form says after it has worked. Forms answer with a redirect to `…?done=<key>`.
const NOTICES: [(&str, &str); 14] = [
    ("saved", "存好了。"),
    ("unpublished", "已經下架，內容留在草稿裡。"),
    ("deleted", "刪掉了。30 天內可以在「システム」找回來。"),
    ("discarded", "丟掉沒發布的修改了，下面是網站上的版本。"),
    ("restored", "找回來了，放在草稿裡。"),
    ("revived", "下面是舊的版本，發布之後才會換上去。"),
    ("added", "加進去了。"),
    ("known", "這首歌已經有了。"),
    ("removed", "刪掉了。"),
    ("moved", "順序換好了。"),
    ("replied", "回覆存好了。"),
    ("unreplied", "回覆拿掉了。"),
    ("backup", "備份好了。"),
    ("ended", "已經登出那邊了。"),
];

fn notice(address: &str) -> Option<&'static str> {
    let query = address.split_once('?')?.1;
    let done = query.split('&').find_map(|pair| pair.strip_prefix("done="))?;
    NOTICES.iter().find(|(key, _)| *key == done).map(|(_, text)| *text)
}

/// The frame of an admin page: where to go on the left plane, the work on the wide one.
pub fn desk(view: &View, tab: Tab, title: &str, main: Html) -> Html {
    page(
        view,
        &Head::hidden(view, title, Section::Admin),
        html! {
            aside.side {
                nav.filters lang="ja" aria-label="管理" { @for (other, path, name, meaning) in TABS { a href=(path) title=(meaning) aria-current=[(other == tab).then_some("page")] { (name) } } }
                form.leave method="post" action="/logout" { button { "登出" } }
            }
            div.stage.bench {
                @if let Some(text) = notice(&view.visitor.address) { p.notice role="status" { (text) } }
                (main)
            }
        },
    )
}

/// A button that asks once more before something is lost.
fn confirm(label: &str, question: &str, name: &str, value: &str) -> Html {
    html! {
        details.confirm {
            summary { (label) }
            div { p { (question) } button.button name=(name) value=(value) { (label) } }
        }
    }
}

/// `晚上 10:41` today, with the date in front on other days.
fn moment(at: i64, now: i64) -> Html {
    let clock = clock_label(at);
    let text = if local_day(at) == local_day(now) { clock.clone() } else { format!("{} {clock}", date_label(at, now)) };
    html! { time datetime=(to_iso(at)) title=(format!("{} {clock}", full_date(at))) { (text) } }
}

/// `3 小時前`, with the exact time under the pointer.
fn ago(at: i64, now: i64) -> Html {
    html! { time datetime=(to_iso(at)) title=(format!("{} {}", full_date(at), clock_label(at))) { (relative(at, now)) } }
}

/// A picture that can be exchanged and moved inside its frame. In the browser the file is sent
/// at once and `studio` fills in the hidden fields; without it the file goes with the form.
///
/// `name` is also the shape of the frame.
fn picture_field(name: &str, url: &str, crop: Option<Crop>, words: &str) -> Html {
    html! {
        div.picture-field data-picture=(name) data-moves[crop.is_some()] {
            input type="hidden" name=(name) value=(url);
            @if let Some(crop) = crop {
                input type="hidden" name=(format!("{name}_x")) value=(format!("{:.2}", crop.x));
                input type="hidden" name=(format!("{name}_y")) value=(format!("{:.2}", crop.y));
                input type="hidden" name=(format!("{name}_scale")) value=(format!("{:.3}", crop.scale));
            }
            span class=(name) data-frame hidden[url.is_empty()] {
                @if !url.is_empty() { img src=(url) alt="" style=(crop.unwrap_or_default().style()); }
            }
            p.picture-tools {
                label.pick { span { (if url.is_empty() { format!("加上{words}") } else { format!("換{words}") }) } input type="file" name=(format!("{name}_file")) accept="image/*"; }
                button type="button" data-move hidden { "調整位置" }
                label.drop hidden[url.is_empty()] { input type="checkbox" name=(format!("{name}_remove")) value="1"; span { "拿掉" } }
            }
        }
    }
}

/// Where a visitor's single visits are listed.
fn log_link(ip: &str) -> Html {
    html! { a href=(format!("/admin/visits/log?ip={}", super::public::encode(ip))) { (ip) } }
}

pub fn megabytes(bytes: i64) -> String {
    let bytes = bytes as f64;
    if bytes < 1_048_576.0 { format!("{:.0} KB", (bytes / 1024.0).ceil()) } else { format!("{:.1} MB", bytes / 1_048_576.0) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notices_come_from_a_list() {
        assert_eq!(notice("/admin/posts?done=deleted"), Some("刪掉了。30 天內可以在「システム」找回來。"));
        assert_eq!(notice("/admin/x?a=1&done=saved"), Some("存好了。"));
        assert_eq!(notice("/admin/x?done=%3Cb%3E"), None);
        assert_eq!(notice("/admin"), None);
    }

    #[test]
    fn sizes() {
        assert_eq!(megabytes(1), "1 KB");
        assert_eq!(megabytes(20_000), "20 KB");
        assert_eq!(megabytes(5 * 1024 * 1024 + 300_000), "5.3 MB");
    }
}
