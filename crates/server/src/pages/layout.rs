//! What all pages share: the head, the navigation and the footer.

use crate::app::App;
use crate::assets;
use crate::db::content::Track;
use crate::faces::Faces;
use crate::http::visitor::{Visitor, describe_agent};
use crate::library::{Framed, Library};
use crate::wallpaper::{self, Device, PHONES, Shown, Wall};
use baihu_core::astro::{lit_path, moon_phase, moon_picture, moon_pictures};
use baihu_core::sky::Sky;
use baihu_core::text::{clock, thousands};
use baihu_core::time::taipei;
use maud::{DOCTYPE, Html, Output, ToHtml, html};
use serde_json::json;
use std::sync::Arc;

/// Read by people who look at the source.
const SOURCE_NOTE: &str = "<!--
  Talk is cheap. Show me the code.     —— Linus Torvalds
  Code is cheap. Show me your prompt.  —— 2026

  嗨，正在看原始碼的你 🦊
  這個網站從伺服器到你瀏覽器裡的程式都是 Rust。
  按 ` 打開終端機，試試 prompt。
-->";

/// Where the opening can be seen, as in the style sheet.
const OPENS: &str = "(scripting:enabled) and (prefers-reduced-motion:no-preference)";

/// Black, and a moon with the shadow of the earth on it.
const OPENING: Raw = Raw(
    r#"<div class="opening" aria-hidden="true"><div class="night"></div><div class="light"><div class="orb"><i></i></div></div></div>"#,
);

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

/// Japanese navigation labels and their Chinese equivalents.
const NAVIGATION: [(Section, &str, &str, &str); 7] = [
    (Section::Articles, "/blog", "記事", "文章"),
    (Section::Projects, "/projects", "作品", "作品"),
    (Section::Friends, "/friends", "友だち", "朋友"),
    (Section::About, "/about", "わたし", "關於我"),
    (Section::Guestbook, "/guestbook", "伝言板", "留言板"),
    (Section::Search, "/search", "検索", "搜尋"),
    (Section::Admin, "/admin", "管理", "管理"),
];

/// The Chinese name used when suggesting a page.
pub fn name_of(path: &str) -> &'static str {
    NAVIGATION.iter().find(|(_, other, ..)| *other == path).map_or("", |(_, _, _, meaning)| meaning)
}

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

    /// Belongs next to the sky, because the colours of the style sheet go by both.
    pub fn choice(&self) -> &'static str {
        self.visitor.sky.map_or("auto", Sky::key)
    }

    /// What the browser has to know before the style sheet is there. The empty page is white
    /// otherwise, and so are the bars around it.
    pub fn colours(&self, opening: bool) -> Html {
        let wallpaper = self.library.wallpaper.as_ref();
        let [computer, phone] = Device::ALL.map(|device| wallpaper::palette(wallpaper, device, self.sky(), self.visitor.sky.is_some()));
        let here = if describe_agent(&self.visitor.agent).2 == "mobile" { phone } else { computer };
        html! {
            @if opening || here.dark { meta name="color-scheme" content="dark"; }
            // The opening is black, also in the bars of the browser.
            @if opening { meta name="theme-color" media=(OPENS) content="#000" data-opening; }
            @if phone.pale != computer.pale { meta name="theme-color" media=(PHONES) content=(phone.pale); }
            meta name="theme-color" content=(computer.pale);
        }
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
    let (admin, bare) = (head.section == Section::Admin, head.section == Section::Bare);
    let fools = april_fools(view.now) && !admin;
    let public = !admin && !bare;
    let opening = public && view.visitor.arrives;
    let wall = view.library.wall.as_ref().filter(|_| public);
    html! {
        (DOCTYPE)
        (Raw(SOURCE_NOTE))
        html lang="zh-Hant-TW" data-sky=(view.sky().key()) data-choice=(view.choice()) data-wall[wall.is_some()] data-version=(crate::version()) {
            head {
                meta charset="utf-8";
                meta name="viewport" content="width=device-width, initial-scale=1";
                // Phones make links out of long numbers otherwise.
                meta name="format-detection" content="telephone=no";
                title { (head.title) }
                @if !head.description.is_empty() { meta name="description" content=(head.description); }
                (view.colours(opening))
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
                @if opening { (OPENING) }
                @if public { (backdrop(view, wall)) }
                @if public && christmas(view.now) { (snow()) }
                @if !bare { a.skip href="#main" { "跳到內容" } (header(view, head.section)) }
                div #frame {
                    main #main tabindex="-1" { (main) }
                    @if !bare && head.section != Section::Home { (footer(view, head.section)) }
                }
                @if public { (player(view)) }
            }
        }
    }
}

/// What is behind the page: the picture of the owner, or the sky itself with the moon of tonight.
/// It stays while the pages above it change, and each of them decides how much of it can be seen.
/// Nobody sees it before the program runs, so that comes first.
fn backdrop(view: &View, wall: Option<&Wall>) -> Html {
    let Some(wall) = wall else {
        let phase = moon_phase(view.now);
        return html! {
            div.wall.own aria-hidden="true" inert {
                img src=(moon_picture(phase)) srcset=(moon_pictures(phase)) sizes="min(48vh, 46vw)" width="960" height="960" alt="" decoding="async";
            }
        };
    };
    let some = |text: &str| (!text.is_empty()).then(|| text.to_owned());
    let Shown { src, srcset, sizes } = &wall.computer;
    let phone = &wall.phone;
    html! {
        div.wall aria-hidden="true" inert style=(wall.style) {
            picture {
                source media=(PHONES) srcset=(if phone.srcset.is_empty() { &phone.src } else { &phone.srcset }) sizes=[some(&phone.sizes)];
                img src=(src) srcset=[some(srcset)] sizes=[some(sizes)] alt="" decoding="async";
            }
        }
    }
}

fn april_fools(now: i64) -> bool {
    let today = taipei(now);
    (today.month, today.day) == (4, 1)
}

/// The days it snows on the site.
fn christmas(now: i64) -> bool {
    let today = taipei(now);
    today.month == 12 && (20..=26).contains(&today.day)
}

/// Flakes that fall all the time, each at its own pace. Every fifth is a crystal, the others are
/// too far away to see more than a dot.
fn snow() -> Html {
    const FLAKES: u32 = 40;
    // Spread evenly without looking regular: steps of irrational length around a circle.
    let spread = |index: u32, step: f64| (f64::from(index) * step).fract();
    html! {
        div.snow aria-hidden="true" {
            @for index in 0..FLAKES {
                @let crystal = index % 5 == 2;
                @let near = spread(index, 0.754_877_666);
                @let size = if crystal { 12.0 + 9.0 * near } else { 3.0 + 5.0 * near };
                @let fall = 21.0 - 9.0 * near;
                @let style = format!(
                    "--x:{:.1}%;--size:{size:.1}px;--fall:{fall:.1}s;--since:-{:.1}s;--sway:{:.0}px;--swing:{:.1}s;--clear:{:.2}",
                    100.0 * spread(index + 1, 0.618_033_989),
                    fall * spread(index, 0.569_840_291),
                    14.0 + 26.0 * spread(index, 0.414_213_562),
                    3.2 + 2.6 * spread(index, 0.732_050_808),
                    0.5 + 0.45 * near,
                );
                i style=(style) {
                    @if crystal {
                        svg viewBox="-12 -12 24 24" {
                            @for turn in [0, 60, 120] {
                                path transform=(format!("rotate({turn})")) d="M0-11V11M-3-9.5 0-6.5 3-9.5M-3 9.5 0 6.5 3 9.5" {}
                            }
                        }
                    }
                }
            }
        }
    }
}

/// The lettering, or plain text when the owner calls the site something else.
fn name(site: &str) -> Html {
    html! { @if site == assets::LOGO_SAYS { (Raw(assets::LOGO)) span.quiet { (site) } } @else { (site) } }
}

/// On phones the links are a menu: they stand along the edge of the moon of tonight, each at its
/// own angle. The owner's pages have a plain list there instead, see `admin::tabs`.
fn header(view: &View, current: Section) -> Html {
    let admin = current == Section::Admin;
    let places: Vec<_> = NAVIGATION.into_iter().filter(|(section, ..)| view.admin || *section != Section::Admin).collect();
    let moon = moon_picture(moon_phase(view.now));
    html! {
        header.top {
            a.mark href="/" { (name(&view.library.site.site_name)) }
            button.menu type="button" popovertarget=(if admin { "tabs" } else { "menu" }) {
                span.menu-open {
                    span.quiet { "開啟選單" }
                    svg viewBox="0 0 24 24" width="24" height="24" aria-hidden="true" {
                        path d="M3 6h18M3 12h18M3 18h18" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round";
                    }
                }
                @if admin { span.menu-close { "關閉" } } @else { span.menu-close lang="ja" { "閉じる" } }
            }
            nav #menu popover=[(!admin).then_some("auto")] lang="ja" aria-label="メニュー" style=(format!("--last:{}", places.len() - 1)) {
                span.disc { img.moon src=(moon) width="960" height="960" alt="" loading="lazy"; }
                @for (index, (section, path, name, meaning)) in places.into_iter().enumerate() {
                    a href=(path) title=[(name != meaning).then_some(meaning)] style=(format!("--nth:{index}")) aria-current=[(section == current).then_some("page")] { (name) }
                }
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

pub(super) fn footer(view: &View, section: Section) -> Html {
    let admin = section == Section::Admin;
    let fools = april_fools(view.now) && !admin;
    let (today, _) = view.app.views.get(view.now);
    html! {
        footer.bottom role="contentinfo" {
            p.views { "今天 " span data-today { (thousands(today)) } " 次瀏覽" @if fools { "，今天寫的都是真的 🤥" } }
            p.copyright { a href="/colophon" { "© " (taipei(view.now).year) " " (view.library.site.site_name) } }
            div.corner {
                (sky_form(view))
                @if !admin { button.terminal type="button" hidden aria-label="開啟終端機" title="終端機（按 ` 也可以）" { ">_" } }
            }
        }
    }
}

fn sky_form(view: &View) -> Html {
    let choices = [
        ("auto", "跟著天色", "M8 2.2a5.8 5.8 0 1 0 0 11.6A5.8 5.8 0 0 0 8 2.2ZM8 3.5v9a4.5 4.5 0 0 1 0-9Z"),
        (
            "day",
            "白天",
            "M8 4.8a3.2 3.2 0 1 0 0 6.4 3.2 3.2 0 0 0 0-6.4ZM7.4.8h1.2v2H7.4ZM7.4 13.2h1.2v2H7.4ZM.8 7.4h2v1.2h-2ZM13.2 7.4h2v1.2h-2ZM2.5 3.3l.8-.8 1.5 1.5-.8.8ZM11.2 12l.8-.8 1.5 1.5-.8.8ZM2.5 12.7 4 11.2l.8.8-1.5 1.5ZM11.2 4l1.5-1.5.8.8L12 4.8Z",
        ),
        ("night", "夜晚", "M6.3 1.9a6.3 6.3 0 1 0 7.8 7.8 5.4 5.4 0 0 1-7.8-7.8Z"),
    ];
    let chosen = view.visitor.sky.map_or("auto", Sky::key);
    html! {
        form.sky method="post" action="/sky" aria-label="天色" {
            @for (key, label, shape) in choices {
                button name="sky" value=(key) title=(label) aria-label=(label) aria-pressed=(if key == chosen { "true" } else { "false" }) {
                    svg viewBox="0 0 16 16" aria-hidden="true" { path fill-rule="evenodd" d=(shape) {} }
                }
            }
        }
    }
}

/// What the music is controlled with: the window in the corner has it, and the last part of the
/// front page. The site program keeps both up to date.
pub(super) fn controls(tracks: &[Track]) -> Html {
    let key = |what: &str, label: &str, shape: &str| {
        html! { button type="button" data-do=(what) aria-label=(label) { svg viewBox="0 0 16 16" aria-hidden="true" { path d=(shape) {} } } }
    };
    html! {
        @if let Some(track) = tracks.first() {
            div.controls {
                p.name { (track.title) }
                p.time { "0:00／" (clock(track.seconds as f64)) }
                input type="range" min="0" max=(track.seconds.max(1)) step="any" value="0" aria-label="播放位置";
                div.keys {
                    @if tracks.len() > 1 { (key("previous", "上一首", "M13 2v12L5 8zM3 2h1.6v12H3z")) }
                    (key("toggle", "播放", "M3 1.5v13l11-6.5z"))
                    @if tracks.len() > 1 { (key("next", "下一首", "M3 2v12l8-6zM11.4 2H13v12h-1.6z")) }
                }
            }
        }
    }
}

/// Stays while the pages above it change, so that a song goes on.
fn player(view: &View) -> Html {
    let tracks = &view.library.tracks;
    let list: Vec<_> = tracks.iter().map(|track| json!({ "title": track.title, "file": track.file, "seconds": track.seconds })).collect();
    html! {
        @if !tracks.is_empty() {
            div.player hidden role="group" aria-label="音樂" data-tracks=(json!(list)) {
                div.sheet #music { (controls(tracks)) }
                button.note type="button" aria-label="音樂" aria-controls="music" aria-expanded="false" {
                    svg viewBox="0 0 24 24" aria-hidden="true" { path d="M19.6 3.2v12.5a3 2.5 0 1 1-1.7-2.2V8.3l-8 1.8v7.7a3 2.5 0 1 1-1.7-2.2V5.8Z" {} }
                }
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

/// The round picture of a guest who signed in with GitHub, or the first letter of their name.
pub fn face(faces: &Faces, login: &str, name: &str) -> Html {
    html! {
        @if let Some(address) = faces.address(login) { span.avatar.face { img src=(address) alt="" decoding="async"; } }
        @else { span.avatar.letter.face aria-hidden="true" { (name.chars().next().unwrap_or('?')) } }
    }
}

/// When a picture is fetched: before others, because people see it first, after them, or not
/// until somebody comes near.
#[derive(Clone, Copy, PartialEq)]
pub enum Fetched {
    First,
    Next,
    Near,
}

impl Fetched {
    pub fn loading(self) -> Option<&'static str> {
        (self == Self::Near).then_some("lazy")
    }

    pub fn priority(self) -> Option<&'static str> {
        match self {
            Self::First => Some("high"),
            Self::Next => Some("low"),
            Self::Near => None,
        }
    }
}

/// A picture cut to a frame by the server, or by the browser when it moves.
pub fn framed(picture: &Framed, class: &str, sizes: &str, alt: &str, when: Fetched) -> Html {
    let srcset = (!picture.srcset.is_empty()).then_some(&picture.srcset);
    html! {
        span class=(class) {
            img src=(picture.src) srcset=[srcset] sizes=[srcset.map(|_| sizes)] style=[(!picture.style.is_empty()).then_some(&picture.style)]
                alt=(alt) loading=[when.loading()] fetchpriority=[when.priority()] decoding="async";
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

    #[test]
    fn it_snows_around_christmas_in_taiwan() {
        for (moment, expected) in [
            ("2026-12-19T15:59:59.000Z", false),
            ("2026-12-19T16:00:00.000Z", true),
            ("2026-12-26T15:59:59.000Z", true),
            ("2026-12-26T16:00:00.000Z", false),
            ("2026-11-24T04:00:00.000Z", false),
        ] {
            assert_eq!(christmas(parse_iso(moment).unwrap()), expected, "{moment}");
        }
    }
}
