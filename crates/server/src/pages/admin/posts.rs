//! The list of articles, projects and collections, and earlier versions of one of them.

use super::{Tab, ago, desk, moment};
use crate::db::posts::{Draft, Fields, Kind, SavedRevision};
use crate::library::Entry;
use crate::pages::layout::{Raw, View, create_buttons};
use baihu_core::markdown;
use baihu_core::text::{stats, thousands};
use baihu_core::time::date_label;
use maud::{Html, html};
use std::collections::{HashMap, HashSet};

fn name(title: &str) -> &str {
    if title.is_empty() { "還沒有標題" } else { title }
}

/// How much there is of it.
fn amount(kind: Kind, fields: &Fields) -> String {
    match kind {
        Kind::Collection => format!("{} 篇文章", fields.members.len()),
        _ => format!("{} 字", thousands(stats(&markdown::plain(&fields.body)).words as i64)),
    }
}

/// Something that is being written and not online yet.
pub fn draft_item(draft: &Draft, now: i64) -> Html {
    html! {
        article.item {
            h3 { a href=(format!("/admin/edit/{}", draft.id)) { (name(&draft.fields.title)) } }
            p.meta { (draft.kind.label()) @if draft.published { "，已經發布，有沒發布的修改" } "，" (amount(draft.kind, &draft.fields)) "，" (ago(draft.saved_at, now)) "存的" }
        }
    }
}

fn entry_item(entry: &Entry, views: i64, changed: bool, now: i64) -> Html {
    let f = &entry.post.fields;
    html! {
        article.item {
            h3 { a href=(format!("/admin/edit/{}", entry.post.id)) { (f.title) } }
            p.meta {
                (date_label(entry.post.published_at, now))
                @if !f.category.is_empty() { "，" (f.category) }
                "，" (amount(entry.post.kind, f)) "，" (thousands(views)) " 次瀏覽，"
                a href=(entry.path()) { "看頁面" }
                @if changed { "，" b { "有沒發布的修改" } }
            }
        }
    }
}

pub fn list(view: &View, drafts: &[Draft], views: &HashMap<String, i64>) -> Html {
    let changed: HashSet<&str> = drafts.iter().filter(|draft| draft.published).map(|draft| draft.id.as_str()).collect();
    let unpublished: Vec<&Draft> = drafts.iter().filter(|draft| !draft.published).collect();
    desk(
        view,
        Tab::Posts,
        "文章與作品",
        html! {
            header.heading {
                h1 { "文章與作品" }
                p.actions { (create_buttons(&[Kind::Article, Kind::Project, Kind::Collection])) }
            }
            @if !unpublished.is_empty() { section { h2 { "草稿" } @for draft in unpublished { (draft_item(draft, view.now)) } } }
            @for kind in [Kind::Article, Kind::Project, Kind::Collection] {
                section {
                    h2 { (kind.label()) }
                    @if view.library.list(kind).is_empty() { p.empty { "還沒有發布過" (kind.label()) "。" } }
                    @for entry in view.library.list(kind) {
                        (entry_item(entry, views.get(&entry.post.id).copied().unwrap_or(0), changed.contains(entry.post.id.as_str()), view.now))
                    }
                }
            }
        },
    )
}

pub fn history(view: &View, id: &str, title: &str, revisions: &[SavedRevision]) -> Html {
    desk(
        view,
        Tab::Posts,
        "舊的版本",
        html! {
            header.heading {
                h1 { "舊的版本" }
                p.lead { a href=(format!("/admin/edit/{id}")) { (name(title)) } }
            }
            section {
                p.meta { "每次更新已經發布的內容，前一版都會留在這裡，最多三十個。" }
                @if revisions.is_empty() { p.empty { "還沒有舊的版本。" } }
                @for revision in revisions {
                    article.item {
                        h3 { a href=(format!("/admin/history/{id}/{}", revision.id)) { (moment(revision.saved_at, view.now)) } }
                        p.meta { (name(&revision.fields.title)) "，" (amount(revision.kind, &revision.fields)) }
                    }
                }
            }
        },
    )
}

pub fn old_version(view: &View, revision: &SavedRevision) -> Html {
    let f = &revision.fields;
    desk(
        view,
        Tab::Posts,
        "舊的版本",
        html! {
            header.heading {
                h1 { (name(&f.title)) }
                p.lead { (moment(revision.saved_at, view.now)) "的版本" }
                form.actions method="post" {
                    button.button { "拿這一版繼續寫" }
                    a.button.quietly href=(format!("/admin/history/{}", revision.post_id)) { "看其他版本" }
                }
            }
            @if !f.members.is_empty() {
                section {
                    h2 { "文章" }
                    ul.plain { @for id in &f.members { li { (view.library.find(Kind::Article, id).map_or("現在不在網站上的文章", |entry| &entry.post.fields.title)) } } }
                }
            }
            section.prose { (Raw(&view.library.render(&f.body, &view.app.config.site_url).html)) }
        },
    )
}
