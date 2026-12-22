//! Friends and songs: lists whose order matters.

use super::{Tab, confirm, desk, megabytes, picture_field};
use crate::db::content::{Friend, Track, upload_name};
use crate::pages::layout::{View, framed};
use baihu_core::limits;
use baihu_core::text::clock;
use maud::{Html, html};

/// Buttons for moving a row, for keyboards and for browsers without scripts. `studio` adds a
/// handle for dragging.
fn movers(index: usize, count: usize) -> Html {
    html! {
        span.movers {
            button name="do" value="up" disabled[index == 0] aria-label="往上移" title="往上移" { "↑" }
            button name="do" value="down" disabled[index + 1 == count] aria-label="往下移" title="往下移" { "↓" }
        }
    }
}

/// What was typed into the form of one friend and why it was not accepted.
pub struct Refused {
    pub friend: Friend,
    pub problem: String,
}

fn friend_fields(friend: &Friend, problem: &str) -> Html {
    html! {
        p.problem role="alert" { (problem) }
        (picture_field("avatar", &friend.avatar, Some(friend.crop), "頭像"))
        label { "名字" input name="name" required maxlength=(limits::NAME) value=(friend.name); }
        label { "網址" input type="url" name="url" required maxlength=(limits::URL) value=(friend.url) placeholder="https://"; }
        label { "介紹" textarea name="introduction" rows="2" maxlength=(limits::FRIEND_INTRODUCTION) { (friend.introduction) } }
    }
}

pub fn friends(view: &View, refused: Option<&Refused>) -> Html {
    let list = &view.library.friends;
    let refused_new = refused.filter(|refused| refused.friend.id.is_empty());
    let blank = Friend::default();
    desk(
        view,
        Tab::Friends,
        Tab::Friends.name(),
        html! {
            header.heading { h1 lang="ja" { (Tab::Friends.name()) } @if !list.is_empty() { p.lead { "一共 " (list.len()) " 位，順序和網站上一樣。" } } }
            section data-order="/admin/friends/order" {
                @for (index, saved) in list.iter().enumerate() {
                    @let refused = refused.filter(|refused| refused.friend.id == saved.id);
                    @let friend = refused.map_or(saved, |refused| &refused.friend);
                    details.item.row-item data-id=(friend.id) open[refused.is_some()] {
                        summary {
                            @match view.library.avatar(&saved.avatar, saved.crop, 48) {
                                Some(picture) => (framed(&picture, "avatar", "48px", "", true)),
                                None => span.avatar.letter aria-hidden="true" { (saved.name.chars().next().unwrap_or('?')) }
                            }
                            span.row-name { (saved.name) }
                            small.meta { (saved.url.split("://").nth(1).unwrap_or_default().trim_end_matches('/')) }
                        }
                        form.write method="post" action=(format!("/admin/friends/{}", friend.id)) enctype="multipart/form-data" {
                            (friend_fields(friend, refused.map_or("", |refused| &refused.problem)))
                            p.actions { button.button name="do" value="save" { "儲存" } (movers(index, list.len())) }
                            (confirm("刪除", "這位朋友會從網站上拿掉。", "do", "delete"))
                        }
                    }
                }
            }
            section {
                h2 lang="ja" { "友だちを追加" }
                form.write method="post" action="/admin/friends" enctype="multipart/form-data" {
                    (friend_fields(refused_new.map_or(&blank, |refused| &refused.friend), refused_new.map_or("", |refused| &refused.problem)))
                    button.button { "加進去" }
                }
            }
        },
    )
}

pub fn music(view: &View, problem: &str) -> Html {
    let list: &[Track] = &view.library.tracks;
    let size = |track: &Track| upload_name(&track.file).and_then(|name| view.library.uploads.get(name)).map_or(0, |upload| upload.bytes);
    desk(
        view,
        Tab::Music,
        Tab::Music.name(),
        html! {
            header.heading { h1 lang="ja" { (Tab::Music.name()) } p.lead { @if list.is_empty() { "還沒有音樂。加了之後，首頁會出現播放的按鈕。" } @else { "首頁會先放第一首，不會自動播放。" } } }
            p.problem role="alert" { (problem) }
            section data-order="/admin/music/order" {
                @for (index, track) in list.iter().enumerate() {
                    form.item.row-item.track data-id=(track.id) method="post" action=(format!("/admin/music/{}", track.id)) {
                        p.track-name {
                            label.quiet for=(format!("t-{}", track.id)) { "歌名" }
                            input id=(format!("t-{}", track.id)) name="title" value=(track.title) required maxlength=(limits::TRACK_TITLE);
                            button.button.quietly name="do" value="rename" { "改名" }
                        }
                        p.track-sound { audio controls preload="none" src=(track.file) {} span.meta { (clock(track.seconds as f64)) "，" (megabytes(size(track))) } (movers(index, list.len())) }
                        (confirm("刪除", "這首歌會從網站上拿掉。", "do", "delete"))
                    }
                }
            }
            section {
                h2 lang="ja" { "曲を追加" }
                form.write method="post" action="/admin/music" enctype="multipart/form-data" data-songs {
                    label { "MP3，每首最多 " (limits::AUDIO_BYTES / 1024 / 1024) " MB，可以一次選很多首" input type="file" name="songs" accept="audio/mpeg,.mp3" multiple required; }
                    p.meta data-progress role="status" {}
                    button.button { "上傳" }
                }
            }
        },
    )
}
