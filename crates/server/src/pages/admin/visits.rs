//! Who came, from where, and what they read.

use super::charts::{Bar, Column, bars, columns};
use super::overview::daily_columns;
use super::{Tab, desk, log_link, moment};
use crate::db::visits::{Counts, Report, Visit, place};
use crate::library::Library;
use crate::pages::layout::View;
use crate::pages::public::encode;
use baihu_core::text::thousands;
use maud::{Html, html};

pub const PERIODS: [(i64, &str); 4] = [(1, "今天"), (7, "7 天"), (30, "30 天"), (90, "90 天")];

fn page_name(key: &str) -> &str {
    match key {
        "home" => "首頁",
        "about" => "關於",
        "blog" => "文章列表",
        "article" => "文章",
        "projects" => "作品列表",
        "project" => "作品",
        "friends" => "朋友",
        "guestbook" => "留言",
        "colophon" => "關於這個網站",
        "search" => "搜尋",
        "contact" => "聯絡（舊版）",
        other => other,
    }
}

fn source_name(key: &str) -> &str {
    match key {
        "search" => "搜尋引擎",
        "social" => "社群平台",
        "referral" => "其他網站",
        "direct" => "直接進來",
        other => other,
    }
}

fn device_name(key: &str) -> &str {
    match key {
        "desktop" => "電腦",
        "mobile" => "手機",
        "tablet" => "平板",
        other => other,
    }
}

/// The title of a post, also when it is not online any more.
fn post_name(library: &Library, id: &str) -> String {
    library.entries().find(|entry| entry.post.id == id).map_or_else(|| "已經拿掉的內容".to_owned(), |entry| entry.post.fields.title.clone())
}

fn simple(counts: &Counts, name: impl Fn(&str) -> &str) -> Vec<Bar> {
    let total: i64 = counts.iter().map(|(_, count)| count).sum();
    counts
        .iter()
        .map(|(key, count)| Bar {
            name: name(key).to_owned(),
            href: None,
            value: *count,
            note: format!("{} 次，{:.0}%", thousands(*count), *count as f64 * 100.0 / total.max(1) as f64),
        })
        .collect()
}

fn period(days: i64) -> String {
    if days == 1 { "今天".into() } else { format!("最近 {days} 天") }
}

fn change(report: &Report, days: i64) -> String {
    let before = if days == 1 { "昨天".to_owned() } else { format!("前 {days} 天") };
    match report.previous {
        0 => String::new(),
        previous => {
            let percent = ((report.total - previous) as f64 * 100.0 / previous as f64).round() as i64;
            match percent {
                0 => format!("，和{before}差不多"),
                more @ 1.. => format!("，比{before}多了 {}%", thousands(more)),
                fewer => format!("，比{before}少了 {}%", thousands(-fewer)),
            }
        }
    }
}

/// The numbers in two sentences.
fn summary(report: &Report, days: i64) -> Html {
    let tracked: i64 = report.hourly.iter().sum();
    let strong = |value: i64| html! { b { (thousands(value)) } };
    html! {
        p.lead {
            (period(days)) "有 " (strong(report.total)) " 次瀏覽"
            @if days > 1 { "，平均每天 " (strong((report.total as f64 / days as f64).round() as i64)) " 次" }
            (change(report, days)) "。"
        }
        @if report.visitors > 0 {
            p.lead {
                "來自 " (strong(report.visitors)) " 個 IP，" (strong(report.sessions)) " 次造訪，每次平均看 " b { (format!("{:.1}", tracked as f64 / report.sessions.max(1) as f64)) } " 頁。"
                "其中 " (strong((tracked - report.visitors).max(0))) " 次是同一個 IP 的重複瀏覽"
                @if report.returning > 0 { "，" (strong(report.returning)) " 個 IP 隔天之後又回來過" } "。"
            }
        }
    }
}

pub fn visits(view: &View, report: &Report, days: i64, latest: &[Visit]) -> Html {
    let library = &view.library;
    let hours: Vec<Column> = report
        .hourly
        .iter()
        .enumerate()
        .map(|(hour, views)| Column {
            name: format!("{hour} 點到 {} 點", hour + 1),
            tick: if hour % 3 == 0 { hour.to_string() } else { String::new() },
            values: vec![*views],
        })
        .collect();
    let posts: Vec<Bar> = report
        .posts
        .iter()
        .map(|(id, count)| Bar {
            name: post_name(library, id),
            href: library.entries().find(|entry| entry.post.id == *id).map(crate::library::Entry::path),
            value: *count,
            note: String::new(),
        })
        .collect();
    let places: Vec<Bar> = report
        .places
        .iter()
        .map(|(name, count, visitors)| Bar {
            name: name.clone(),
            href: None,
            value: *count,
            note: format!("{} 次，{} 個 IP", thousands(*count), thousands(*visitors)),
        })
        .collect();
    let referrers: Vec<Bar> =
        report.referrers.iter().map(|(host, count)| Bar { name: host.clone(), href: None, value: *count, note: String::new() }).collect();
    desk(
        view,
        Tab::Visits,
        Tab::Visits.name(),
        html! {
            header.heading {
                h1 lang="ja" { (Tab::Visits.name()) }
                nav.filters aria-label="期間" { @for (length, label) in PERIODS { a href=(format!("/admin/visits?days={length}")) aria-current=[(length == days).then_some("true")] { (label) } } }
            }
            section.summary { (summary(report, days)) }
            section {
                @if days > 1 { (columns("日別", "次", &["瀏覽"], &daily_columns(report))) }
                (columns("時間帯別（台湾時間）", "次", &["瀏覽"], &hours))
            }
            section {
                h2 lang="ja" { "訪問者" }
                p.meta { "依瀏覽次數排，最多 50 個。點 IP 看每一次瀏覽。" }
                @if report.top.is_empty() { p.empty { "還沒有紀錄。" } } @else {
                    div.table {
                        table {
                            thead { tr { th { "IP" } th.right { "瀏覽" } th.right { "天數" } th { "地區" } th { "裝置" } th { "第一次" } th { "最近" } } }
                            tbody {
                                @for visitor in &report.top {
                                    tr {
                                        td.ip { (log_link(&visitor.ip)) }
                                        td.right { (thousands(visitor.views)) }
                                        td.right { (visitor.days) }
                                        td { (visitor.place) }
                                        td { (device_name(&visitor.device)) "，" (visitor.browser) "，" (visitor.os) }
                                        td.when { (moment(visitor.first, view.now)) }
                                        td.when { (moment(visitor.last, view.now)) }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            section {
                h2 lang="ja" { "最近の閲覧" }
                (log_table(view, latest))
                @if !latest.is_empty() { p { a href="/admin/visits/log" { "看全部紀錄" } } }
            }
            section.pairs-of-charts {
                (bars("ページ", "次", &simple(&report.pages, page_name)))
                (bars("記事と作品", "次", &posts))
                (bars("地域", "次", &places))
                (bars("流入元", "次", &simple(&report.sources, source_name)))
                (bars("参照元サイト", "次", &referrers))
                (bars("端末", "次", &simple(&report.devices, device_name)))
                (bars("ブラウザ", "次", &simple(&report.browsers, |name| name)))
                (bars("OS", "次", &simple(&report.systems, |name| name)))
            }
            p.meta { "單筆紀錄和 IP 保留 " (view.app.config.visit_days) " 天，每日總數保留 400 天。你自己登入後的瀏覽不會算進去。" }
        },
    )
}

fn log_table(view: &View, visits: &[Visit]) -> Html {
    let library = &view.library;
    html! {
        @if visits.is_empty() { p.empty { "還沒有紀錄。" } } @else {
            div.table {
                table {
                    thead { tr { th { "時間" } th { "IP" } th { "頁面" } th { "地區" } th { "裝置" } th { "來源" } th { "造訪" } } }
                    tbody {
                        @for visit in visits {
                            tr {
                                td.when { (moment(visit.at, view.now)) }
                                td.ip { (log_link(&visit.ip)) }
                                td.what { @if visit.post_id.is_empty() { (page_name(&visit.page)) } @else { (post_name(library, &visit.post_id)) } }
                                td { (place(&visit.country, &visit.region, &visit.city)) }
                                td title=(visit.user_agent) { (device_name(&visit.device)) "，" (visit.browser) "，" (visit.os) }
                                td { @if visit.referrer.is_empty() { (source_name(&visit.source)) } @else { (visit.referrer) } }
                                td.when { code { (visit.session.chars().take(6).collect::<String>()) } }
                            }
                        }
                    }
                }
            }
        }
    }
}

pub const LOG_ROWS: usize = 100;

pub fn log(view: &View, visits: &[Visit], ip: Option<&str>) -> Html {
    let more = (visits.len() == LOG_ROWS).then(|| visits.last()).flatten();
    let query = ip.map(|ip| format!("&ip={}", encode(ip))).unwrap_or_default();
    desk(
        view,
        Tab::Visits,
        "閲覧履歴",
        html! {
            header.heading {
                h1 lang="ja" { "閲覧履歴" }
                p.lead { @match ip { Some(ip) => { (ip) " 的每一次瀏覽，新的在前面。" } None => "每一次瀏覽，重複的也算，新的在前面。" } }
                form.inline action="/admin/visits/log" {
                    label.quiet for="ip" { "IP" }
                    input #ip name="ip" value=(ip.unwrap_or_default()) placeholder="只看一個 IP" autocapitalize="none" spellcheck="false";
                    button.button.quietly { "找" }
                    @if ip.is_some() { a href="/admin/visits/log" { "看全部" } }
                    a href="/admin/visits" { "回「" (Tab::Visits.name()) "」" }
                }
            }
            section {
                (log_table(view, visits))
                @if let Some(last) = more { p { a href=(format!("/admin/visits/log?before={}{query}", last.id)) { "再往前" } } }
            }
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_how_much_changed() {
        let report = |total, previous| Report { total, previous, ..Report::default() };
        assert_eq!(change(&report(12, 10), 7), "，比前 7 天多了 20%");
        assert_eq!(change(&report(5, 10), 1), "，比昨天少了 50%");
        assert_eq!(change(&report(10, 10), 30), "，和前 30 天差不多");
        assert_eq!(change(&report(10, 0), 30), "");
    }

    #[test]
    fn summarises() {
        let mut report = Report { total: 40, previous: 0, visitors: 10, sessions: 16, returning: 3, ..Report::default() };
        report.hourly[3] = 40;
        let text = summary(&report, 7).into_string();
        assert!(
            text.contains("平均每天 <b>6</b> 次") && text.contains("每次平均看 <b>2.5</b> 頁") && text.contains("<b>30</b> 次是同一個 IP"),
            "{text}"
        );
        assert!(!summary(&Report::default(), 1).into_string().contains("平均"));
    }
}
