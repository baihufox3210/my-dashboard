//! The list of articles and projects, and earlier versions of one of them.

use super::{Tab, ago, desk, moment};
use crate::db::posts::{Draft, Fields, Kind, SavedRevision};
use crate::library::Entry;
use crate::pages::layout::{Raw, View};
use baihu_core::markdown;
use baihu_core::text::{stats, thousands};
use baihu_core::time::date_label;
use maud::{Html, html};
use std::collections::{HashMap, HashSet};

fn name(title: &str) -> &str {
    if title.is_empty() { "還沒有標題" } else { title }
}

fn words(fields: &Fields) -> String {
    thousands(stats(&markdown::plain(&fields.body)).words as i64)
}

/// Something that is being written and not online yet.
pub fn draft_item(draft: &Draft, now: i64) -> Html {
    html! {
        article.item {
            h3 { a href=(format!("/admin/edit/{}", draft.id)) { (name(&draft.fields.title)) } }
            p.meta { (draft.kind.label()) @if draft.published { "，已經發布，有沒發布的修改" } "，" (words(&draft.fields)) " 字，" (ago(draft.saved_at, now)) "存的" }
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
                "，" (thousands(entry.stats.words as i64)) " 字，" (thousands(views)) " 次瀏覽，"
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
        Tab::Posts.name(),
        html! {
            header.heading {
                h1 lang="ja" { (Tab::Posts.name()) }
                p.actions { a.button href="/admin/new/article" { "寫文章" } a.button.quietly href="/admin/new/project" { "新的作品" } }
            }
            @if !unpublished.is_empty() { section { h2 lang="ja" { "下書き" } @for draft in unpublished { (draft_item(draft, view.now)) } } }
            @for kind in [Kind::Article, Kind::Project] {
                section {
                    h2 lang="ja" { (kind.title()) }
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
        "変更履歴",
        html! {
            header.heading {
                h1 lang="ja" { "変更履歴" }
                p.lead { a href=(format!("/admin/edit/{id}")) { (name(title)) } }
            }
            section {
                p.meta { "每次更新已經發布的內容，前一版都會留在這裡，最多三十個。" }
                @if revisions.is_empty() { p.empty { "還沒有舊的版本。" } }
                @for revision in revisions {
                    article.item {
                        h3 { a href=(format!("/admin/history/{id}/{}", revision.id)) { (moment(revision.saved_at, view.now)) } }
                        p.meta { (name(&revision.fields.title)) "，" (words(&revision.fields)) " 字" }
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
        "変更履歴",
        html! {
            header.heading {
                h1 { (name(&f.title)) }
                p.lead { (moment(revision.saved_at, view.now)) "的版本" }
                form.actions method="post" {
                    button.button { "拿這一版繼續寫" }
                    a.button.quietly href=(format!("/admin/history/{}", revision.post_id)) { "看其他版本" }
                }
            }
            section.prose { (Raw(&view.library.render(&f.body, &view.app.config.site_url).html)) }
        },
    )
}
