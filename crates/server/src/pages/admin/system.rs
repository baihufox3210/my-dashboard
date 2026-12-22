//! Backups, devices that are signed in, and what the program knows about itself.

use super::overview::activity_list;
use super::{Tab, confirm, desk, log_link, megabytes, moment};
use crate::db::Activity;
use crate::db::posts::SavedRevision;
use crate::db::visits::Session;
use crate::pages::layout::View;
use baihu_core::text::thousands;
use maud::{Html, html};

pub struct Backup {
    pub name: String,
    pub bytes: i64,
    pub made: i64,
}

pub struct Facts {
    pub sessions: Vec<Session>,
    /// Hash of the token of the session that is asking.
    pub token: String,
    pub backups: Vec<Backup>,
    pub deleted: Vec<SavedRevision>,
    pub activity: Vec<Activity>,
    pub database: i64,
}

/// Sessions from before the move to this program have no details.
fn device(session: &Session) -> Html {
    let known = !matches!(session.browser.as_str(), "" | "其他，其他");
    html! { @if known { (session.browser) } @else { "不明的裝置" } "，" @if !session.ip.is_empty() { (log_link(&session.ip)) "，" } }
}

pub fn system(view: &View, facts: &Facts) -> Html {
    let library = &view.library;
    let stored: i64 = library.uploads.values().map(|upload| upload.bytes).sum();
    let others = facts.sessions.iter().filter(|session| session.token != facts.token).count();
    desk(
        view,
        Tab::System,
        Tab::System.name(),
        html! {
            header.heading { h1 lang="ja" { (Tab::System.name()) } }
            section {
                h2 lang="ja" { "バックアップ" }
                p { "每天自動備份一次資料庫，留最近 14 份。圖片、音樂和 PDF 在 " code { (view.app.config.uploads.display()) } "，要另外備份。" }
                form.actions method="post" action="/admin/system/backup" { button.button.quietly { "現在備份" } }
                @if !facts.backups.is_empty() {
                    ul.plain {
                        @for backup in &facts.backups { li { a href=(format!("/admin/system/backup/{}", backup.name)) download { (moment(backup.made, view.now)) } " " small.meta { (megabytes(backup.bytes)) } } }
                    }
                }
            }
            @if !facts.deleted.is_empty() {
                section {
                    h2 lang="ja" { "削除した記事と作品" }
                    p.meta { "30 天後會真的消失。" }
                    ul.plain {
                        @for revision in &facts.deleted {
                            li {
                                form.inline method="post" action=(format!("/admin/system/restore/{}", revision.id)) {
                                    span { @if revision.fields.title.is_empty() { "沒有標題的" (revision.kind.label()) } @else { (revision.fields.title) } }
                                    button { "找回來" }
                                }
                            }
                        }
                    }
                }
            }
            section {
                h2 lang="ja" { "ログイン中の端末" }
                ul.plain {
                    @for session in &facts.sessions {
                        li {
                            form.inline method="post" action="/admin/system/sessions" {
                                input type="hidden" name="token" value=(session.token);
                                span { (device(session)) (moment(session.created_at, view.now)) " 登入" }
                                @if session.token == facts.token { span.meta { "就是這裡" } } @else { button name="do" value="end" { "登出" } }
                            }
                        }
                    }
                }
                @if others > 0 {
                    form method="post" action="/admin/system/sessions" { (confirm("登出其他裝置", "其他地方要重新登入。", "do", "others")) }
                }
            }
            section {
                h2 lang="ja" { "このプログラム" }
                p {
                    "baihu " (crate::version()) "，" (moment(view.app.awake_since, view.now)) " 啟動。資料庫 " (megabytes(facts.database)) "，"
                    (thousands(library.uploads.len() as i64)) " 個檔案共 " (megabytes(stored)) "。"
                    @if view.app.geo.available() { "訪客地區可以查到城市和鄉鎮市區。" } @else { "沒有地區資料庫，只看得到 Cloudflare 提供的地區。" }
                }
            }
            @if !facts.activity.is_empty() { section { h2 lang="ja" { "最近の操作" } (activity_list(&facts.activity, view.now)) } }
        },
    )
}
