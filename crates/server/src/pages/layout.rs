//! What all pages share: the head, the navigation and the footer.

use crate::app::App;
use crate::assets;
use crate::http::visitor::Visitor;
use crate::library::{Framed, Library};
use baihu_core::astro::{lit_path, moon_phase};
use baihu_core::sky::Sky;
use baihu_core::text::thousands;
use baihu_core::time::{DAY, taipei};
use maud::{DOCTYPE, Html, Output, ToHtml, html};
use std::sync::Arc;

/// Read by people who look at the source.
const SOURCE_NOTE: &str = "<!--
  Talk is cheap. Show me the code.     —— Linus Torvalds
  Code is cheap. Show me your prompt.  —— 2026

  嗨，正在看原始碼的你 🦊
  這個網站從伺服器到你瀏覽器裡的程式都是 Rust。
  按 ` 打開終端機，試試 prompt。
-->";

const GOOGLE_VERIFICATION: &str = "ZCBtzIBzAsp4Pu8SL9WZRWZNyfEYpKwzIXrLYDBNNT0";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Home,
    Articles,
    Projects,
    Friends,
    About,
    Guestbook,
    Search,
    Admin,
    /// Without the header and the footer of the site.
    Bare,
    Other,
}

const NAVIGATION: [(Section, &str, &str); 5] = [
    (Section::Articles, "/blog", "文章"),
    (Section::Projects, "/projects", "作品"),
    (Section::Friends, "/friends", "朋友"),
    (Section::About, "/about", "關於"),
    (Section::Guestbook, "/guestbook", "留言"),
];

/// HTML made by `core::markdown` or written here, which must not be escaped again.
pub struct Raw<'a>(pub &'a str);

impl ToHtml for Raw<'_> {
    fn append_html_to(&self, out: &mut Output) {
        out.push_already_escaped(self.0);
    }
}

/// Everything a page needs to draw itself.
pub struct View {
    pub app: Arc<App>,
    pub library: Arc<Library>,
    pub visitor: Visitor,
    pub admin: bool,
    pub now: i64,
}

impl View {
    pub fn sky(&self) -> Sky {
        self.visitor.sky.unwrap_or_else(|| Sky::at(self.now))
    }

    pub fn absolute(&self, path: &str) -> String {
        format!("{}{path}", self.visitor.base)
    }
}

pub struct Head {
    /// The whole `<title>`.
    pub title: String,
    pub description: String,
    /// Path of the page search engines should list. Pages without one are not listed.
    pub canonical: Option<String>,
    pub section: Section,
    /// For link previews.
    pub preview: Preview,
    pub structured: Option<serde_json::Value>,
}

#[derive(Default)]
pub struct Preview {
    pub title: String,
    pub description: String,
    pub image: String,
    pub large: bool,
    pub article: bool,
}

impl Head {
    pub fn new(view: &View, title: &str, description: &str, path: &str, section: Section) -> Self {
        let site = &view.library.site;
        Self {
            title: format!("{title} | {}", site.site_name),
            description: description.to_owned(),
            canonical: Some(path.to_owned()),
            section,
            preview: Preview {
                title: title.to_owned(),
                description: description.to_owned(),
                image: "/card/site.jpg".into(),
                large: false,
                article: false,
            },
            structured: None,
        }
    }

    /// A page that search engines should leave out.
    pub fn hidden(view: &View, title: &str, section: Section) -> Self {
        Self { canonical: None, ..Self::new(view, title, "", "", section) }
    }
}

pub fn page(view: &View, head: &Head, main: Html) -> Html {
    let site = &view.library.site;
    let sky = view.sky();
    let choice = view.visitor.sky.map_or("auto", Sky::key);
    let (admin, bare) = (head.section == Section::Admin, head.section == Section::Bare);
    let fools = april_fools(view.now) && !admin;
    html! {
        (DOCTYPE)
        (Raw(SOURCE_NOTE))
        html lang="zh-Hant-TW" data-sky=(sky.key()) data-choice=(choice) {
            head {
                meta charset="utf-8";
                meta name="viewport" content="width=device-width, initial-scale=1";
                title { (head.title) }
                @if !head.description.is_empty() { meta name="description" content=(head.description); }
                meta name="theme-color" content=(sky.palette().sky);
                meta name="google-site-verification" content=(GOOGLE_VERIFICATION);
                @match &head.canonical {
                    Some(path) => {
                        link rel="canonical" href=(view.absolute(path));
                        meta name="robots" content="max-image-preview:large";
                        (preview(view, head, path))
                    }
                    None => meta name="robots" content="noindex";
                }
                @if let Some(data) = &head.structured {
                    script type="application/ld+json" { (Raw(&data.to_string().replace('<', "\\u003c"))) }
                }
                link rel="preload" as="font" type="font/ttf" href=(format!("/font/{}.ttf", view.library.font.hash)) crossorigin;
                link rel="stylesheet" href=(format!("/style/{}.css", view.library.styles.0));
                @if admin { link rel="stylesheet" href=(format!("/style/desk-{}.css", assets::DESK.0)); }
                link rel="icon" type="image/png" href="/favicon.png";
                link rel="apple-touch-icon" href="/icon.png";
                link rel="alternate" type="application/rss+xml" title=(site.site_name) href="/feed.xml";
                @for name in ["site", "studio"] {
                    @if let Some(app) = assets::app(name).filter(|_| name == "site" || admin) {
                        link rel="preload" as="fetch" type="application/wasm" href=(app.wasm()) crossorigin;
                        script type="module" src=(app.script()) {}
                    }
                }
            }
            body.april[fools] data-plain[admin || bare] data-eggs=[assets::app("eggs").filter(|_| !admin).map(assets::App::script)] {
                @if !bare { a.skip href="#main" { "跳到內容" } (header(view, head.section)) }
                main #main tabindex="-1" { (main) }
                @if !bare { (footer(view, fools, admin)) }
            }
        }
    }
}

fn april_fools(now: i64) -> bool {
    let today = taipei(now);
    (today.month, today.day) == (4, 1)
}

fn header(view: &View, current: Section) -> Html {
    let site = &view.library.site;
    html! {
                header.top.row {
                    a.mark href="/" aria-label=(format!("{}，回首頁", site.name)) { (moon_glyph(view.now)) span { (site.name) } }
                    nav aria-label="主選單" {
                        @for (section, path, label) in NAVIGATION {
                            a href=(path) aria-current=[(section == current).then_some("page")] { (label) }
                        }
                        a.find href="/search" aria-current=[(current == Section::Search).then_some("page")] { "搜尋" }
                        @if view.admin { a href="/admin" aria-current=[(current == Section::Admin).then_some("page")] { "管理" } }
                    }
                }
    }
}

fn preview(view: &View, head: &Head, path: &str) -> Html {
    let p = &head.preview;
    html! {
        meta property="og:type" content=(if p.article { "article" } else { "website" });
        meta property="og:site_name" content=(view.library.site.site_name);
        meta property="og:title" content=(p.title);
        @if !p.description.is_empty() { meta property="og:description" content=(p.description); }
        meta property="og:url" content=(view.absolute(path));
        meta property="og:locale" content="zh_TW";
        meta property="og:image" content=(view.absolute(&p.image));
        @if p.large {
            meta property="og:image:width" content="1200";
            meta property="og:image:height" content="630";
        }
        meta name="twitter:card" content=(if p.large { "summary_large_image" } else { "summary" });
    }
}

fn footer(view: &View, fools: bool, admin: bool) -> Html {
    let site = &view.library.site;
    let (today, total) = view.app.views.get(view.now);
    let days = (view.now - view.app.config.started).max(0) / DAY + 1;
    let online = view.app.presence.count(view.now).max(1);
    html! {
        footer.bottom.row {
            div.rail {
                p { "© " (taipei(view.now).year) " " (site.site_name) }
                @if fools { p { "今天寫的都是真的 🤥" } }
            }
            div {
                p.numbers {
                    "這個網站上線第 " (thousands(days)) " 天。今天有 "
                    span data-today { (thousands(today)) } " 次瀏覽，累計 " span data-total { (thousands(total)) } " 次，現在 "
                    span data-online { (online) } " 個人在看。"
                }
                (sky_form(view))
                p.links {
                    @for social in &site.socials { a href=(social.url) rel="me noopener" target="_blank" { (social.name) } }
                    a href="/feed.xml" data-plain { "RSS" }
                    a href="/colophon" { "關於這個網站" }
                    @if !admin { button.terminal type="button" hidden aria-label="開啟終端機" title="終端機（按 ` 也可以）" { ">_" } }
                }
            }
        }
    }
}

fn sky_form(view: &View) -> Html {
    let choices = [("auto", "跟著新莊的天色"), ("day", "白天"), ("night", "夜晚")];
    let chosen = view.visitor.sky.map_or("auto", Sky::key);
    html! {
        form.sky method="post" action="/sky" {
            @for (key, label) in choices {
                button name="sky" value=(key) aria-pressed=(if key == chosen { "true" } else { "false" }) { (label) }
            }
        }
    }
}

/// The moon as it looked at a moment, small enough to sit in a line of text.
pub fn moon_glyph(at: i64) -> Html {
    html! {
        svg.moon-glyph viewBox="-8 -8 16 16" aria-hidden="true" {
            circle r="7" {}
            path d=(lit_path(moon_phase(at), 7.0)) {}
        }
    }
}

/// A picture cut to a frame by the server, or by the browser when it moves.
pub fn framed(picture: &Framed, class: &str, sizes: &str, alt: &str, lazy: bool) -> Html {
    let srcset = (!picture.srcset.is_empty()).then_some(&picture.srcset);
    html! {
        span class=(class) {
            img src=(picture.src) srcset=[srcset] sizes=[srcset.map(|_| sizes)] style=[(!picture.style.is_empty()).then_some(&picture.style)]
                alt=(alt) loading=[lazy.then_some("lazy")] fetchpriority=[(!lazy).then_some("high")] decoding="async";
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use baihu_core::time::parse_iso;

    #[test]
    fn the_first_of_april_is_a_day_in_taiwan() {
        for (moment, expected) in [
            ("2027-03-31T15:59:59.000Z", false),
            ("2027-03-31T16:00:00.000Z", true),
            ("2027-04-01T15:59:59.000Z", true),
            ("2027-04-01T16:00:00.000Z", false),
        ] {
            assert_eq!(april_fools(parse_iso(moment).unwrap()), expected, "{moment}");
        }
    }
}
