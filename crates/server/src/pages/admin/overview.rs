//! What is going on, at a glance.

use super::charts::{Column, columns};
use super::posts::draft_item;
use super::{Tab, ago, desk, log_link, moment};
use crate::db::Activity;
use crate::db::guestbook;
use crate::db::posts::{Draft, Kind};
use crate::db::visits::Report;
use crate::pages::layout::{View, face};
use baihu_core::limits::mood_emoji;
use baihu_core::text::thousands;
use baihu_core::time::{DAY, civil_from_days, local_day, parse_day_key, taipei};
use maud::{Html, html};

pub struct Facts {
    pub drafts: Vec<Draft>,
    pub waiting: Vec<guestbook::Entry>,
    pub unanswered: i64,
    pub today: Report,
    pub fortnight: Report,
    pub activity: Vec<Activity>,
}

const WEEKDAYS: [&str; 7] = ["週日", "週一", "週二", "週三", "週四", "週五", "週六"];

/// `12 月 3 日 週四` and `12/3` for a day of the statistics.
pub fn day_names(key: &str) -> (String, String) {
    let Some(day) = parse_day_key(key) else { return (key.to_owned(), key.to_owned()) };
    let (_, month, date) = civil_from_days(day);
    (format!("{month} 月 {date} 日 {}", WEEKDAYS[(day + 4).rem_euclid(7) as usize]), format!("{month}/{date}"))
}

pub fn daily_columns(report: &Report) -> Vec<Column> {
    let every = report.daily.len().div_ceil(8).max(1);
    let last = report.daily.len().saturating_sub(1);
    report
        .daily
        .iter()
        .enumerate()
        .map(|(index, (day, views))| {
            let (name, tick) = day_names(day);
            Column { name, tick: if (last - index).is_multiple_of(every) { tick } else { String::new() }, values: vec![*views] }
        })
        .collect()
}

/// How many posts came out and how many were changed later, for the last six months.
fn months(view: &View) -> Vec<Column> {
    let now = taipei(view.now);
    let this = now.year * 12 + i64::from(now.month) - 1;
    let month_of = |at: i64| {
        let civil = taipei(at);
        civil.year * 12 + i64::from(civil.month) - 1
    };
    (this - 5..=this)
        .map(|month| {
            let (year, number) = (month.div_euclid(12), month.rem_euclid(12) + 1);
            let count = |matches: &dyn Fn(i64, i64) -> bool| {
                view.library.entries().filter(|entry| matches(entry.post.published_at, entry.post.updated_at)).count() as i64
            };
            let published = count(&|published, _| month_of(published) == month);
            let updated = count(&|published, updated| updated > published + DAY && month_of(updated) == month);
            Column { name: format!("{year} 年 {number} 月"), tick: format!("{number} 月"), values: vec![published, updated] }
        })
        .collect()
}

fn describe(activity: &Activity) -> String {
    let subject = match activity.subject.as_str() {
        "article" => "文章",
        "project" => "作品",
        "collection" => "書籤",
        "guestbook" => "留言",
        "friend" => "朋友",
        "track" => "音樂",
        "site" => "個人資料",
        "wallpaper" => "桌布",
        _ => "",
    };
    let action = match activity.action.as_str() {
        "published" => "發布",
        "updated" | "saved" => "更新",
        "unpublished" => "下架",
        "deleted" => "刪除",
        "restored" => "找回",
        "replied" => "回覆",
        "added" => "加入",
        other => other,
    };
    match (activity.subject.as_str(), activity.title.is_empty()) {
        ("guestbook", false) => format!("{action}{}的留言", activity.title),
        (_, false) => format!("{action}{subject}「{}」", activity.title),
        _ => format!("{action}{subject}"),
    }
}

pub fn activity_list(list: &[Activity], now: i64) -> Html {
    html! {
        ul.plain {
            @for entry in list { li { (describe(entry)) " " small.meta { (ago(entry.at, now)) } } }
        }
    }
}

pub fn overview(view: &View, facts: &Facts) -> Html {
    let library = &view.library;
    let words: usize = library.entries().map(|entry| entry.stats.words).sum();
    let days = local_day(view.now) - local_day(view.app.config.started) + 1;
    let (_, total) = view.app.views.get(view.now);
    desk(
        view,
        Tab::Overview,
        "總覽",
        html! {
            header.heading {
                h1 { "總覽" }
                p.lead { "上線第 " (thousands(days.max(1))) " 天，有 " (library.articles.len()) " 篇文章和 " (library.projects.len()) " 件作品，一共 " (thousands(words as i64)) " 個字。" }
                p.actions { a.button href="/admin/new/article" { "寫文章" } a.button.quietly href="/admin/new/project" { "新的作品" } }
            }
            @if !facts.drafts.is_empty() {
                section { h2 { "還沒寫完" } @for draft in &facts.drafts { (draft_item(draft, view.now)) } }
            }
            @if facts.unanswered > 0 {
                section {
                    h2 { "還沒回的留言" }
                    @for entry in &facts.waiting {
                        p.waiting-message { @if !entry.github.is_empty() { (face(&view.app.faces, &entry.github, &entry.name)) } b { (entry.name) } " " (mood_emoji(&entry.mood)) " " (entry.message) " " small.meta { (ago(entry.created_at, view.now)) } }
                    }
                    p { a href="/admin/guestbook" { "去回覆" @if facts.unanswered > facts.waiting.len() as i64 { "（一共 " (facts.unanswered) " 則）" } } }
                }
            }
            section {
                h2 { "這兩週的瀏覽" }
                p.lead {
                    "今天 " b { (thousands(facts.today.total)) } " 次，來自 " b { (thousands(facts.today.visitors)) } " 個 IP；昨天 " b { (thousands(facts.today.previous)) } " 次。"
                }
                p.meta { "累計 " (thousands(total)) " 次，現在 " (view.app.presence.count(view.now)) " 人在看。" }
                (columns("每天的瀏覽次數", "次", &["瀏覽"], &daily_columns(&facts.fortnight)))
                @if let Some(top) = facts.today.top.first() { p.meta { "今天看最多的是 " (log_link(&top.ip)) "，" (thousands(top.views)) " 次。" } }
                p { a href="/admin/visits" { "看完整的流量" } }
            }
            section {
                h2 { "半年來的發布" }
                (columns("每個月發布和更新的篇數", "篇", &["發布", "更新"], &months(view)))
                @let categories = library.categories(Kind::Article);
                @if !categories.is_empty() {
                    p.meta { "文章分類：" @for (index, (name, count)) in categories.iter().enumerate() { @if index > 0 { "、" } a href=(format!("/blog?category={}", crate::pages::public::encode(name))) { (name) } " " (count) } }
                }
            }
            @if !facts.activity.is_empty() { section { h2 { "最近做了什麼" } (activity_list(&facts.activity, view.now)) } }
            p.meta { "最後一次改動內容：" @match library.changed() { Some(at) => (moment(at, view.now)), None => "還沒有" } }
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_have_names() {
        assert_eq!(day_names("2026-12-22"), ("12 月 22 日 週二".into(), "12/22".into()));
        assert_eq!(day_names("?").0, "?");
    }

    #[test]
    fn a_month_has_few_ticks() {
        let daily = (1..=30).map(|day| (format!("2026-11-{day:02}"), day)).collect();
        let columns = daily_columns(&Report { daily, ..Report::default() });
        let ticks: Vec<&str> = columns.iter().map(|column| column.tick.as_str()).filter(|tick| !tick.is_empty()).collect();
        assert_eq!(ticks, ["11/2", "11/6", "11/10", "11/14", "11/18", "11/22", "11/26", "11/30"]);
    }

    #[test]
    fn describes_what_was_done() {
        let entry = |action: &str, subject: &str, title: &str| {
            describe(&Activity { at: 0, action: action.into(), subject: subject.into(), title: title.into() })
        };
        assert_eq!(entry("published", "article", "特選心得"), "發布文章「特選心得」");
        assert_eq!(entry("replied", "guestbook", "小宇"), "回覆小宇的留言");
        assert_eq!(entry("updated", "site", ""), "更新個人資料");
    }
}
