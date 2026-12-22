//! The pages everyone can see.

use super::layout::{Head, Preview, Raw, Section, View, framed, moon_glyph, page};
use crate::assets::WHOLE_FONT;
use crate::db::content::Friend;
use crate::db::guestbook;
use crate::db::posts::Kind;
use crate::db::visits::Reactions;
use crate::http::visitor::describe_agent;
use crate::library::{Entry, Hit};
use baihu_core::astro::{illumination, moon_phase, moon_picture};
use baihu_core::limits::{GUEST_MESSAGE, GUEST_NAME, MOODS, REACTIONS, mood_emoji};
use baihu_core::sky::tonight;
use baihu_core::text::{shorten, squeeze, thousands};
use baihu_core::time::{date_label, full_date, relative, taipei, to_iso};
use maud::{Html, html};
use serde_json::json;

const COVER_SIZES: &str = "(min-width: 1000px) 780px, 92vw";
const WIDE_SIZES: &str = "(min-width: 1320px) 1176px, 92vw";

/// Splits an introduction into a line for the headline and the rest.
fn headline(introduction: &str) -> (String, String) {
    let text = introduction.trim();
    if text.chars().count() <= 44 {
        return (squeeze(text), String::new());
    }
    let end = text.char_indices().find(|(_, c)| matches!(c, '。' | '！' | '？' | '!' | '?' | '\n')).map(|(at, c)| at + c.len_utf8());
    match end.filter(|end| text[..*end].chars().count() <= 44) {
        Some(end) => (squeeze(&text[..end]), text[end..].trim().to_owned()),
        None => (String::new(), text.to_owned()),
    }
}

pub fn home(view: &View, messages: &[guestbook::Entry], messages_total: i64) -> Html {
    let library = &view.library;
    let site = &library.site;
    let (title, rest) = headline(&site.introduction);
    let phase = moon_phase(view.now);
    let mut head = Head::new(
        view,
        "個人介紹、作品集與 Blog",
        &format!("{} 的個人網站：個人介紹、作品集與 Blog。{}", site.name, shorten(&squeeze(&site.introduction), 80)),
        "/",
        Section::Home,
    );
    head.preview.title = site.site_name.clone();
    head.structured = Some(json!({
        "@context": "https://schema.org",
        "@type": "WebSite",
        "name": site.site_name,
        "url": view.absolute("/"),
        "inLanguage": "zh-TW",
        "author": { "@type": "Person", "name": site.name, "sameAs": site.socials.iter().map(|s| &s.url).filter(|url| url.starts_with("http")).collect::<Vec<_>>() },
    }));
    page(
        view,
        &head,
        html! {
            section.hero.row {
                div.rail {
                    img.moon src=(moon_picture(phase)) width="960" height="960" alt=(format!("現在的月亮，亮了 {:.0}%", illumination(phase) * 100.0)) fetchpriority="high";
                }
                div {
                    @if title.is_empty() { h1 { (site.name) } } @else { h1 { (title) } }
                    @if !rest.is_empty() { p.lead { (rest) } }
                    p.tonight data-tonight { (tonight(view.now)) }
                    (player(view))
                }
            }
            @if !site.update_text.is_empty() {
                section.row {
                    h2.label { (site.update_title) }
                    div.prose.now { (Raw(&library.update)) }
                }
            }
            (latest(view, Kind::Article, 4))
            (latest(view, Kind::Project, 3))
            section.row {
                h2.label { "留言" small { a href="/guestbook" { @if messages_total == 0 { "留下第一句話" } @else { "全部 " (thousands(messages_total)) " 則" } } } }
                div {
                    @if messages.is_empty() { p.empty { "還沒有人留言。" a href="/guestbook" { "來當第一個" } "吧。" } }
                    @for entry in messages { (message(entry, view.now)) }
                }
            }
        },
    )
}

/// The first track; the browser code turns the button into the player.
fn player(view: &View) -> Html {
    let tracks: Vec<_> =
        view.library.tracks.iter().map(|track| json!({ "title": track.title, "file": track.file, "seconds": track.seconds })).collect();
    html! {
        @if let Some(track) = view.library.tracks.first() {
            p.listen data-tracks=(json!(tracks)) {
                button type="button" data-play hidden { svg viewBox="0 0 16 16" aria-hidden="true" { path d="M3 1.5v13l11-6.5z" {} } span { (track.title) } }
                noscript { audio controls preload="none" src=(track.file) {} " " (track.title) }
            }
        }
    }
}

fn latest(view: &View, kind: Kind, most: usize) -> Html {
    let entries = view.library.list(kind);
    let all = if kind == Kind::Article { "/blog" } else { "/projects" };
    html! {
        @if !entries.is_empty() {
            section.row {
                h2.label { (kind.label()) small { a href=(all) { "全部 " (entries.len()) (if kind == Kind::Article { " 篇" } else { " 件" }) } } }
                div { @for (index, entry) in entries.iter().take(most).enumerate() { (post(view, entry, index > 0)) } }
            }
        }
    }
}

fn meta(view: &View, entry: &Entry) -> Html {
    let f = &entry.post.fields;
    html! {
        p.meta {
            (moon_glyph(entry.post.published_at))
            time datetime=(to_iso(entry.post.published_at)) title=(full_date(entry.post.published_at)) { (date_label(entry.post.published_at, view.now)) }
            @if !f.category.is_empty() { "，" (f.category) }
            @if entry.post.kind == Kind::Article { "，約 " (entry.stats.minutes) " 分鐘" }
        }
    }
}

/// One post in a list. The link covers all of it.
fn post(view: &View, entry: &Entry, lazy: bool) -> Html {
    html! {
        article.post {
            @if let Some(cover) = view.library.cover(entry) { (framed(&cover, "cover", COVER_SIZES, "", lazy)) }
            h3 { a href=(entry.path()) { (entry.post.fields.title) } }
            (meta(view, entry))
            @if !entry.excerpt.is_empty() { p.excerpt { (entry.excerpt) } }
        }
    }
}

pub struct Filter<'a> {
    pub category: Option<&'a str>,
    pub tag: Option<&'a str>,
}

pub fn posts(view: &View, kind: Kind, filter: &Filter) -> Html {
    let library = &view.library;
    let (path, section, description) = match kind {
        Kind::Article => ("/blog", Section::Articles, format!("{} 寫的文章。", library.site.name)),
        Kind::Project => ("/projects", Section::Projects, format!("{} 正在進行與完成的作品。", library.site.name)),
    };
    let title = match kind {
        Kind::Article => "Blog 文章",
        Kind::Project => "Projects 作品集",
    };
    let shown: Vec<&Entry> = library
        .list(kind)
        .iter()
        .filter(|entry| filter.category.is_none_or(|category| entry.post.fields.category == category))
        .filter(|entry| filter.tag.is_none_or(|tag| entry.post.fields.tags.iter().any(|other| other == tag)))
        .collect();
    let filtered = filter.category.or(filter.tag);
    let mut head = Head::new(view, title, &description, path, section);
    if filtered.is_some() {
        head.canonical = None;
    }
    let mut years: Vec<(i64, Vec<&Entry>)> = Vec::new();
    for entry in shown {
        let year = taipei(entry.post.published_at).year;
        match years.last_mut() {
            Some((last, entries)) if *last == year => entries.push(entry),
            _ => years.push((year, vec![entry])),
        }
    }
    let link = |key: &str, value: &str| format!("{path}?{key}={}", encode(value));
    page(
        view,
        &head,
        html! {
            header.row.intro {
                div.rail {}
                div {
                    h1 { @match filter.tag { Some(tag) => { "#" (tag) } None => (filter.category.unwrap_or(kind.label())) } }
                    nav.filters aria-label="分類" {
                        a href=(path) aria-current=[filtered.is_none().then_some("true")] { "全部 " (library.list(kind).len()) }
                        @for (name, count) in library.categories(kind) {
                            a href=(link("category", name)) aria-current=[(filter.category == Some(name)).then_some("true")] { (name) " " (count) }
                        }
                    }
                    @if !library.tags(kind).is_empty() {
                        nav.filters.tags aria-label="標籤" {
                            @for (name, _) in library.tags(kind).into_iter().take(24) {
                                a href=(link("tag", name)) aria-current=[(filter.tag == Some(name)).then_some("true")] { "#" (name) }
                            }
                        }
                    }
                }
            }
            @if years.is_empty() {
                section.row { div.rail {} p.empty { @if filtered.is_some() { "這裡還沒有東西。" a href=(path) { "看全部" (kind.label()) } } @else { "還沒有" (kind.label()) "，晚點再來看看。" } } }
            }
            @for (index, (year, entries)) in years.iter().enumerate() {
                section.row {
                    h2.label { (year) }
                    div { @for (n, entry) in entries.iter().enumerate() { (post(view, entry, index + n > 0)) } }
                }
            }
        },
    )
}

/// Percent-encodes a value for a query.
pub fn encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len() * 3);
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// Describes an article without quoting it, so a chat does not give the text away.
fn describe(entry: &Entry) -> String {
    let f = &entry.post.fields;
    let date = taipei(entry.post.published_at);
    let tags = f.tags.iter().take(5).map(|tag| format!("#{tag}")).collect::<Vec<_>>().join(" ");
    let parts =
        [f.category.clone(), format!("約 {} 分鐘閱讀", entry.stats.minutes), format!("{}/{}/{}", date.year, date.month, date.day), tags];
    parts.into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" · ")
}

pub fn reading(view: &View, entry: &Entry, reactions: &Reactions) -> Html {
    let library = &view.library;
    let on_phone = describe_agent(&view.visitor.agent).2 == "mobile";
    let (post, f) = (&entry.post, &entry.post.fields);
    let article = post.kind == Kind::Article;
    let path = entry.path();
    let summary = if f.seo_description.is_empty() { &entry.excerpt } else { &f.seo_description };
    let card = library.card_address(entry);
    let mut head = Head::new(view, &f.title, summary, &path, if article { Section::Articles } else { Section::Projects });
    if !f.seo_title.is_empty() {
        head.title.clone_from(&f.seo_title);
    }
    head.preview = Preview {
        title: f.title.clone(),
        description: if article { describe(entry) } else { shorten(&squeeze(&entry.excerpt), 200) },
        image: card.clone(),
        large: true,
        article,
    };
    if article {
        let mut data = json!({
            "@context": "https://schema.org",
            "@type": "BlogPosting",
            "headline": f.title,
            "description": summary,
            "image": [view.absolute(&card)],
            "datePublished": to_iso(post.published_at),
            "dateModified": to_iso(post.updated_at),
            "mainEntityOfPage": { "@type": "WebPage", "@id": view.absolute(&path) },
            "author": { "@type": "Person", "name": library.site.name, "url": view.absolute("/about") },
            "wordCount": entry.stats.words,
            "inLanguage": "zh-TW",
        });
        if !f.category.is_empty() {
            data["articleSection"] = json!(f.category);
        }
        if !f.tags.is_empty() {
            data["keywords"] = json!(f.tags.join(", "));
        }
        head.structured = Some(data);
    }
    let list = library.list(post.kind);
    let place = list.iter().position(|other| other.post.id == post.id);
    let newer = place.and_then(|at| at.checked_sub(1)).and_then(|at| list.get(at));
    let older = place.and_then(|at| list.get(at + 1));
    page(
        view,
        &head,
        html! {
            article.reading data-post=(post.id) data-kind=(post.kind.key()) data-path=(path) {
                @if let Some(cover) = library.cover(entry) { (framed(&cover, "cover wide", WIDE_SIZES, "", false)) }
                header.row {
                    div.rail {
                        (meta(view, entry))
                        @if post.updated_at > post.published_at + baihu_core::time::DAY { p.meta { "更新於 " (date_label(post.updated_at, view.now)) } }
                        @if view.admin { p.meta { a href=(format!("/admin/edit/{}", post.id)) { "編輯" } } }
                    }
                    div {
                        h1 { (f.title) }
                        @if !article && !f.summary.is_empty() { p.lead { (f.summary) } }
                        @if !f.link.is_empty() || !f.document.is_empty() {
                            p.actions {
                                @if !f.link.is_empty() { a.button href=(f.link) target="_blank" rel="noopener" { "開啟作品" } }
                                @if !f.document.is_empty() { a.button href=(f.document) target="_blank" { "看文件" @if !f.document_name.is_empty() { "：" (f.document_name) } } }
                            }
                        }
                    }
                }
                div.row {
                    aside.rail {
                        div.progress hidden aria-hidden="true" { (moon_glyph(0)) }
                        @if entry.headings.len() > 1 {
                            details.toc open[!on_phone] {
                                summary { "目錄" }
                                ol { @for heading in &entry.headings { li data-level=(heading.level) { a href=(format!("#{}", heading.id)) { (heading.text) } } } }
                            }
                        }
                    }
                    div.prose { (Raw(&entry.html)) }
                }
                footer.row {
                    div.rail {}
                    div {
                        (reaction_form(entry, reactions))
                        p.share {
                            button type="button" hidden data-share=(format!("/{}/{}", if article { "b" } else { "p" }, entry.short_id())) { "複製分享連結" }
                            @for tag in &f.tags { a href=(format!("{}?tag={}", if article { "/blog" } else { "/projects" }, encode(tag))) { "#" (tag) } }
                        }
                        @if newer.is_some() || older.is_some() {
                            nav.around aria-label=(format!("其他{}", post.kind.label())) {
                                @if let Some(other) = older { a href=(other.path()) rel="prev" { small { "上一篇" } (other.post.fields.title) } }
                                @if let Some(other) = newer { a href=(other.path()) rel="next" { small { "下一篇" } (other.post.fields.title) } }
                            }
                        }
                    }
                }
            }
        },
    )
}

pub fn reaction_form(entry: &Entry, reactions: &Reactions) -> Html {
    html! {
        form.reactions method="post" action=(format!("/react/{}", entry.post.id)) {
            @for (index, (id, emoji, label)) in REACTIONS.iter().enumerate() {
                button name="kind" value=(id) aria-pressed=(if reactions.mine[index] { "true" } else { "false" }) aria-label=(format!("{label}，{} 個", reactions.counts[index])) title=(label) {
                    span { (emoji) } b { @if reactions.counts[index] > 0 { (reactions.counts[index]) } }
                }
            }
        }
    }
}

pub fn friends(view: &View) -> Html {
    let head = Head::new(view, "Friends 友站", "喜歡的創作者與朋友的網站。", "/friends", Section::Friends);
    let list = &view.library.friends;
    page(
        view,
        &head,
        html! {
            header.row.intro { div.rail {} div { h1 { "朋友" } } }
            section.row {
                div.rail { @if !list.is_empty() { p.label { small { (list.len()) " 位" } } } }
                div.friends {
                    @if list.is_empty() { p.empty { "還沒有朋友的網站，晚點再來看看。" } }
                    @for friend in list { (friend_card(view, friend)) }
                }
            }
        },
    )
}

fn friend_card(view: &View, friend: &Friend) -> Html {
    let host = friend.url.split("://").nth(1).unwrap_or_default().split('/').next().unwrap_or_default().trim_start_matches("www.");
    html! {
        article.friend {
            @match view.library.avatar(&friend.avatar, friend.crop, 96) {
                Some(picture) => (framed(&picture, "avatar", "96px", "", true)),
                None => span.avatar.letter aria-hidden="true" { (friend.name.chars().next().unwrap_or('?')) }
            }
            div {
                h2 { a href=(friend.url) target="_blank" rel="noopener" { (friend.name) } }
                @if !friend.introduction.is_empty() { p { (friend.introduction) } }
                p.meta { (host) }
            }
        }
    }
}

pub fn about(view: &View) -> Html {
    let library = &view.library;
    let site = &library.site;
    let description =
        if site.introduction.is_empty() { format!("關於 {}。", site.name) } else { shorten(&squeeze(&site.introduction), 120) };
    let mut head = Head::new(view, "個人介紹 About", &description, "/about", Section::About);
    head.preview.title = format!("關於 {}", site.name);
    page(
        view,
        &head,
        html! {
            header.row.intro.person {
                div.rail {
                    @if let Some(picture) = library.avatar(&site.avatar, baihu_core::crop::CENTER, 380) {
                        button.portrait type="button" data-messages=(json!(site.avatar_messages)) aria-label="點頭像看一句話" { (framed(&picture, "avatar", "(min-width: 800px) 30vw, 50vw", &format!("{} 的頭像", site.name), false)) }
                    }
                }
                div {
                    h1 { (site.name) }
                    @if !site.quote.is_empty() { p.lead { (site.quote) } }
                    @if !site.introduction.is_empty() { p { (site.introduction) } }
                    p.links { @for social in &site.socials { a href=(social.url) rel="me noopener" target="_blank" { (social.name) } } }
                }
            }
            @if !library.biography.is_empty() { section.row { h2.label { "關於我" } div.prose { (Raw(&library.biography)) } } }
            @if !library.experience.is_empty() { section.row { h2.label { "經歷" } div.prose { (Raw(&library.experience)) } } }
            @if !site.tags.is_empty() { section.row { h2.label { "興趣" } p.words { @for tag in &site.tags { span { (tag) } } } } }
        },
    )
}

/// What a visitor typed when the server did not accept it.
#[derive(Default)]
pub struct Typed {
    pub name: String,
    pub message: String,
    pub mood: String,
    pub problem: String,
    pub sent: bool,
}

pub fn guestbook(view: &View, entries: &[guestbook::Entry], total: i64, page_number: i64, pages: i64, typed: &Typed) -> Html {
    let mut head = Head::new(view, "留言", &format!("留一句話給 {}。", view.library.site.name), "/guestbook", Section::Guestbook);
    if page_number > 1 {
        head.canonical = None;
    }
    let mood = if typed.mood.is_empty() { MOODS[0].0 } else { &typed.mood };
    page(
        view,
        &head,
        html! {
            header.row.intro { div.rail {} div { h1 { "留言" } } }
            section.row {
                div.rail {
                    form.write method="post" action="/guestbook" data-guestbook {
                        label { "名字" input name="name" required maxlength=(GUEST_NAME) value=(typed.name) autocomplete="nickname"; }
                        fieldset.moods {
                            legend { "心情" }
                            @for (id, emoji, label) in MOODS {
                                label title=(label) { input type="radio" name="mood" value=(id) checked[id == mood]; span aria-hidden="true" { (emoji) } span.quiet { (label) } }
                            }
                        }
                        label { "想說的話" textarea name="message" required maxlength=(GUEST_MESSAGE) rows="5" { (typed.message) } }
                        label.quiet aria-hidden="true" { "不要填這格" input name="website" tabindex="-1" autocomplete="off"; }
                        p.problem role="alert" { (typed.problem) }
                        p.sent role="status" { @if typed.sent { "謝謝你的留言！" } }
                        button.button { "送出留言" }
                    }
                }
                div data-entries {
                    @if entries.is_empty() { p.empty { "還沒有人留言，來當第一個吧。" } }
                    @for entry in entries { (message(entry, view.now)) }
                    @if pages > 1 {
                        nav.pages aria-label="分頁" {
                            @if page_number > 1 { a rel="prev" href=(format!("/guestbook?page={}", page_number - 1)) { "比較新的" } }
                            span { "第 " (page_number) " 頁，共 " (pages) " 頁，" (thousands(total)) " 則" }
                            @if page_number < pages { a rel="next" href=(format!("/guestbook?page={}", page_number + 1)) { "比較舊的" } }
                        }
                    }
                }
            }
        },
    )
}

pub fn message(entry: &guestbook::Entry, now: i64) -> Html {
    html! {
        article.message id=(format!("m-{}", entry.id)) {
            p.meta { b { (entry.name) } " " span { (mood_emoji(&entry.mood)) } " " time datetime=(to_iso(entry.created_at)) title=(full_date(entry.created_at)) { (relative(entry.created_at, now)) } }
            p { (entry.message) }
            @if !entry.reply.is_empty() { blockquote { p { (entry.reply) } } }
        }
    }
}

pub fn search(view: &View, query: &str, hits: &[Hit]) -> Html {
    let title = if query.is_empty() { "搜尋".to_owned() } else { format!("搜尋「{query}」") };
    let head = Head { canonical: None, ..Head::new(view, &title, "", "/search", Section::Search) };
    page(
        view,
        &head,
        html! {
            form.row.intro.search role="search" action="/search" {
                div.rail {}
                div { h1.quiet { "搜尋" } input type="search" name="q" value=(query) placeholder="搜尋文章和作品" aria-label="搜尋文章和作品" autocomplete="off" autofocus[query.is_empty()] enterkeyhint="search"; }
            }
            section.row {
                div.rail data-found { @if !query.is_empty() { p.label { small { "找到 " (hits.len()) " 筆" } } } }
                div data-results {
                    @if !query.is_empty() && hits.is_empty() { p.empty { "沒有找到「" (query) "」。換個短一點的詞試試。" } }
                    @for hit in hits {
                        article.post {
                            h3 { a href=(hit.entry.path()) { (mark(&hit.entry.post.fields.title, query)) } }
                            (meta(view, hit.entry))
                            p.excerpt { (mark(&hit.snippet, query)) }
                        }
                    }
                }
            }
        },
    )
}

/// Highlights the words of the query.
fn mark(text: &str, query: &str) -> Html {
    let words: Vec<Vec<char>> = query.to_lowercase().split_whitespace().map(|word| word.chars().collect()).collect();
    let chars: Vec<char> = text.chars().collect();
    let lower: Vec<char> = chars.iter().map(|c| c.to_lowercase().next().unwrap_or(*c)).collect();
    let mut parts: Vec<(bool, String)> = Vec::new();
    let mut at = 0;
    while at < chars.len() {
        let found = words.iter().filter(|word| lower[at..].starts_with(word)).map(Vec::len).max().unwrap_or(0);
        let part: String = chars[at..at + found.max(1)].iter().collect();
        match parts.last_mut() {
            Some((marked, last)) if *marked == (found > 0) => last.push_str(&part),
            _ => parts.push((found > 0, part)),
        }
        at += found.max(1);
    }
    html! { @for (marked, part) in &parts { @if *marked { mark { (part) } } @else { (part) } } }
}

pub fn colophon(view: &View) -> Html {
    let head = Head::new(view, "關於這個網站", "這個網站怎麼做的、會記錄什麼，以及用到了誰的作品。", "/colophon", Section::Other);
    let days = view.app.config.visit_days;
    page(
        view,
        &head,
        html! {
            header.row.intro { div.rail {} div { h1 { "關於這個網站" } } }
            section.row {
                h2.label { "怎麼做的" }
                div.prose {
                    p { "全部用 Rust 寫成一個程式：伺服器、資料庫存取、圖片處理，還有在你瀏覽器裡執行的 WebAssembly。沒有前端框架，關掉 JavaScript 也能看文章、搜尋和留言。" }
                    p { "背景是新莊現在的天色，由太陽的高度決定；月亮是照著今晚的月相算出來的。每篇文章日期旁邊的小月亮，是它發布那天的樣子。" }
                }
            }
            section.row {
                h2.label { "會記錄什麼" }
                div.prose {
                    p { "瀏覽頁面時會記下時間、頁面、IP 位址、瀏覽器種類、大概的地區和從哪個網站來，用來看有多少人來、從哪裡來。單筆紀錄保留 " (days) " 天，之後只留下每日總數。不會交給別人，也沒有廣告或第三方追蹤。" }
                    p { "留言會存下你填的名字、內容和 IP 位址，IP 只有站長看得到。你選的天色存在一個 Cookie 裡，只有這個用途。想刪除留言，寫信或私訊我就好。" }
                }
            }
            section.row {
                h2.label { "用到的作品" }
                div.prose {
                    ul {
                        li { a href="https://github.com/MoonlitOwen/CactusSerif" { "仙人掌明體" } "，SIL Open Font License 1.1。標題用的字。" }
                        li { "月面影像來自美國地質調查局 Astrogeology 與 Clementine 任務，公有領域。" }
                        li { a href="https://db-ip.com" { "IP Geolocation by DB-IP" } "，CC BY 4.0。" }
                        li { "台灣鄉鎮市區界線來自內政部，經 " a href="https://github.com/dkaoster/taiwan-atlas" { "taiwan-atlas" } " 整理，MIT。" }
                        li { a href="https://xkcd.com/327/" { "Exploits of a Mom" } "，xkcd，CC BY-NC 2.5。" }
                        li { "padoru 彩蛋的圖由 ManaAlchemist 繪製，角色是 Fate 系列的 Nero Claudius。" }
                    }
                }
            }
        },
    )
}

pub fn problem(view: &View, status: u16, message: &str, suggestion: Option<(&str, &str)>) -> Html {
    let title = if status == 404 { "找不到這一頁" } else { "這裡出了點問題" };
    let head = Head::hidden(view, title, Section::Other);
    page(
        view,
        &head,
        html! {
            header.row.intro data-unlock=[(status == 404).then_some("lost")] {
                div.rail {}
                div {
                    h1 { (title) }
                    @if status == 404 {
                        p { "網址可能打錯了，或是文章已經拿掉了。" }
                        @if let Some((path, label)) = suggestion { p { "你是不是要去 " a href=(path) { (label) } "？" } }
                    } @else { p { (message) } }
                    p.links { a href="/" { "回首頁" } a href="/search" { "搜尋" } }
                }
            }
        },
    )
}

/// What someone who asks for the settings file gets to read.
const SETTINGS: &str = "\
DB_HOST=localhost
DB_USER=root
DB_PASSWORD=你以為這裡真的有密碼嗎
SECRET_KEY=never-gonna-give-you-up
FLAG=flag{再努力一點，真的那個不在這裡}";

/// For scanners that ask for WordPress and the like, and for the curious.
pub fn trap(view: &View, path: &str) -> Html {
    let head = Head::hidden(view, "你在找什麼呢", Section::Other);
    let settings = path.contains(".env");
    page(
        view,
        &head,
        html! {
            header.row.intro data-unlock="scanner" {
                div.rail {}
                div {
                    h1 { "你在找什麼呢？" }
                    p.lead { "這裡沒有 WordPress，沒有 phpMyAdmin，也沒有忘記刪掉的設定檔。整個網站是一個 Rust 程式。" }
                    p { "你剛剛敲的是 " code { (path) } "。這扇門後面只有一隻狐狸。" }
                    @if settings { pre { code { (SETTINGS) } } }
                    p.links {
                        a href="/" { "回首頁" }
                        a href="/login" { "或是試試登入頁" }
                        @if settings { a href="https://www.youtube.com/watch?v=dQw4w9WgXcQ" target="_blank" rel="noopener noreferrer" data-rickroll { "🎁 免費領取真正的 flag" } }
                    }
                }
            }
        },
    )
}

/// The certificate for having found everything. Only the visitor's own browser knows what they
/// found, so that fills in the rest.
pub fn certificate(view: &View) -> Html {
    let head = Head::hidden(view, "通關證書", Section::Other);
    page(
        view,
        &head,
        html! {
            header.row.intro { div.rail {} div { h1 { "通關證書" } p.lead { "找齊這個網站的彩蛋，就能領一張寫著你名字的證書。" } } }
            style { (Raw(&WHOLE_FONT)) }
            section.row {
                div.rail.way {}
                div data-certificate { p { "正在看你找到了哪些…" } noscript { p { "你找到的彩蛋只記在你的瀏覽器裡，所以這一頁要開啟 JavaScript 才能看。" } } }
            }
            section.row {
                h2.label { "全部的彩蛋" }
                ul.finds data-finds {}
            }
        },
    )
}

/// What `admin` with the oldest password in the world signs in to: a satirical copy of the
/// office of a phishing gang, drawn in the browser. Nothing on it is real.
pub fn panel(view: &View) -> Html {
    let head = Head::hidden(view, "实时动态 记录管理", Section::Bare);
    page(
        view,
        &head,
        html! {
            div.panel data-panel {
                h1 { "詐騙集團的後台長這樣" }
                p { "這是一個諷刺詐騙的彩蛋，所有資料都是假的。要開啟 JavaScript 才看得到。" }
                p { "真正的重點：簡訊驗證碼不給任何人，有疑問就撥 165。" }
                p { a href="/" { "回首頁" } }
            }
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headlines() {
        assert_eq!(
            headline("喜歡動手做，也喜歡把有趣的想法變成作品。"),
            ("喜歡動手做，也喜歡把有趣的想法變成作品。".into(), String::new())
        );
        let long = format!("嗨！我是 baihu。{}", "很長".repeat(30));
        assert_eq!(headline(&long).0, "嗨！");
        assert!(headline(&"很長".repeat(30)).0.is_empty());
        assert_eq!(headline(""), (String::new(), String::new()));
    }

    #[test]
    fn marks_words() {
        assert_eq!(mark("116 成大資工，Rust <b>", "成大 rust").into_string(), "116 <mark>成大</mark>資工，<mark>Rust</mark> &lt;b&gt;");
        assert_eq!(mark("aaa", "").into_string(), "aaa");
    }

    #[test]
    fn encodes_queries() {
        assert_eq!(encode("程式 C++&a=b"), "%E7%A8%8B%E5%BC%8F%20C%2B%2B%26a%3Db");
    }
}
