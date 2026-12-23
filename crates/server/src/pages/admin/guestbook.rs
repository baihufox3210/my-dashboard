//! Messages with their replies.

use super::{Tab, ago, confirm, desk, log_link};
use crate::db::guestbook::Entry;
use crate::pages::layout::{View, face};
use baihu_core::limits::{GUEST_REPLY, mood_emoji};
use baihu_core::text::thousands;
use maud::{Html, html};

pub fn guestbook(view: &View, entries: &[Entry], total: i64, unanswered: i64, page: i64, pages: i64) -> Html {
    desk(
        view,
        Tab::Guestbook,
        "留言",
        html! {
            header.heading {
                h1 { "留言" }
                p.lead { @if total == 0 { "還沒有人留言。" } @else { "一共 " (thousands(total)) " 則" @if unanswered > 0 { "，" (thousands(unanswered)) " 則還沒回" } "。" } }
            }
            section {
                @for entry in entries {
                    article.item.answerable id=(format!("m-{}", entry.id)) {
                        p.meta { @if !entry.github.is_empty() { (face(&view.app.faces, &entry.github, &entry.name)) } b { (entry.name) } @if !entry.github.is_empty() { "（GitHub：" (entry.github) "）" } " " (mood_emoji(&entry.mood)) " " (ago(entry.created_at, view.now)) @if !entry.ip.is_empty() { "，" (log_link(&entry.ip)) } }
                        p.said-text { (entry.message) }
                        form method="post" action=(format!("/admin/guestbook/{}?page={page}", entry.id)) {
                            label.quiet for=(format!("r-{}", entry.id)) { "回覆" (entry.name) }
                            textarea id=(format!("r-{}", entry.id)) name="reply" rows="2" maxlength=(GUEST_REPLY) placeholder="回覆" { (entry.reply) }
                            p.actions { button.button.quietly name="do" value="reply" { @if entry.reply.is_empty() { "回覆" } @else { "改回覆" } } }
                            (confirm("刪除", "這則留言和回覆都會不見，沒辦法復原。", "do", "delete"))
                        }
                    }
                }
                @if pages > 1 {
                    nav.pages aria-label="分頁" {
                        @if page > 1 { a rel="prev" href=(format!("/admin/guestbook?page={}", page - 1)) { "比較新的" } }
                        span { "第 " (page) " 頁，共 " (pages) " 頁" }
                        @if page < pages { a rel="next" href=(format!("/admin/guestbook?page={}", page + 1)) { "比較舊的" } }
                    }
                }
            }
        },
    )
}
