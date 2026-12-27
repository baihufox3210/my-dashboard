//! The pages everyone can see.

use super::layout::{Fetched, Head, Preview, Raw, Section, View, controls, create_buttons, face, footer, framed, moon_glyph, page};
use super::season;
use crate::assets::WHOLE_FONT;
use crate::db::content::Friend;
use crate::db::guestbook;
use crate::db::posts::Kind;
use crate::db::visits::Reactions;
use crate::faces::Faces;
use crate::http::visitor::describe_agent;
use crate::library::{Entry, Hit};
use baihu_core::astro::{illumination, moon_phase, moon_picture, moon_pictures};
use baihu_core::limits::{GUEST_MESSAGE, MOODS, REACTIONS, mood_emoji};
use baihu_core::sky::{moon_day, tonight};
use baihu_core::story::{statement, topics};
use baihu_core::text::{shorten, squeeze, thousands};
use baihu_core::time::{DAY, date_label, duration, full_date, relative, taipei, to_iso};
use maud::{DOCTYPE, Html, html};
use serde_json::json;

/// How wide a cover is on the screen, and the moon on a cover without a picture. The moon is a
/// little wider than it says here, so that phones get by with the small picture of it.
struct Sizes {
    cover: &'static str,
    moon: &'static str,
}

/// On the front page.
const HOME: Sizes = Sizes {
    cover: "(min-width: 2178px) 30vw, (min-width: 1080px) 52vw, (min-width: 760px) 72vw, 100vw",
    moon: "(min-width: 2178px) 13vw, (min-width: 1080px) 22vw, 36vw",
};
/// Next to the articles there.
const WORKS: Sizes = Sizes { cover: "(min-width: 1080px) 21vw, (min-width: 760px) 27vw, 100vw", moon: "(min-width: 760px) 10vw, 36vw" };
/// In the list of articles and projects.
const LIST: Sizes = Sizes {
    cover: "(min-width: 2800px) 23vw, (min-width: 2208px) 28vw, (min-width: 1524px) 38vw, (min-width: 760px) 74vw, calc(100vw - 34px)",
    moon: "(min-width: 2208px) 12vw, (min-width: 1524px) 17vw, (min-width: 760px) 33vw, 36vw",
};
/// In a row of the editor, which shows only the middle of it.
const THUMB: Sizes = Sizes { cover: "260px", moon: "116px" };
/// From one side of the wide plane to the other.
const WIDE: Sizes = Sizes { cover: "(min-width: 760px) 80vw, 100vw", moon: "36vw" };

/// Shapes of the places people can be found at, on a grid of 24.
const PLACES: [(&str, &str); 4] = [
    (
        "instagram",
        "M8 2h8a6 6 0 0 1 6 6v8a6 6 0 0 1-6 6H8a6 6 0 0 1-6-6V8a6 6 0 0 1 6-6Zm0 2a4 4 0 0 0-4 4v8a4 4 0 0 0 4 4h8a4 4 0 0 0 4-4V8a4 4 0 0 0-4-4H8Zm4 3.1a4.9 4.9 0 1 1 0 9.8 4.9 4.9 0 0 1 0-9.8Zm0 2a2.9 2.9 0 1 0 0 5.8 2.9 2.9 0 0 0 0-5.8ZM17.3 5.5a1.2 1.2 0 1 1 0 2.4 1.2 1.2 0 0 1 0-2.4Z",
    ),
    (
        "linkedin",
        "M8 2h8a6 6 0 0 1 6 6v8a6 6 0 0 1-6 6H8a6 6 0 0 1-6-6V8a6 6 0 0 1 6-6Zm0 2a4 4 0 0 0-4 4v8a4 4 0 0 0 4 4h8a4 4 0 0 0 4-4V8a4 4 0 0 0-4-4H8Zm-.1 2.2a1.2 1.2 0 1 1 0 2.4 1.2 1.2 0 0 1 0-2.4ZM6.9 9.9h2V17h-2ZM10.6 9.9h1.9v.95c.5-.72 1.3-1.12 2.3-1.12 1.9 0 2.9 1.2 2.9 3.25V17h-2v-3.65c0-1.1-.5-1.75-1.42-1.75-1 0-1.68.7-1.68 1.9V17h-2Z",
    ),
    (
        "discord",
        "M19.7 5.4a17.7 17.7 0 0 0-4.35-1.35l-.54 1.1a16 16 0 0 0-5.62 0l-.55-1.1A17.8 17.8 0 0 0 4.3 5.4C1.55 9.45.8 13.4 1.18 17.3a17.9 17.9 0 0 0 5.35 2.7l1.15-1.87c-.63-.23-1.23-.52-1.8-.86l.44-.35c3.47 1.6 7.23 1.6 10.66 0l.45.35c-.57.34-1.17.63-1.8.86l1.14 1.87a17.9 17.9 0 0 0 5.36-2.7c.45-4.53-.77-8.45-3.43-11.9ZM8.8 14.95c-1.04 0-1.9-.96-1.9-2.13s.84-2.14 1.9-2.14 1.91.97 1.9 2.14c0 1.17-.84 2.13-1.9 2.13Zm6.4 0c-1.05 0-1.9-.96-1.9-2.13s.84-2.14 1.9-2.14 1.9.97 1.9 2.14c0 1.17-.83 2.13-1.9 2.13Z",
    ),
    (
        "github",
        "M12 1.8a10.3 10.3 0 0 0-3.26 20.07c.52.1.7-.22.7-.5v-1.93c-2.86.62-3.47-1.22-3.47-1.22-.47-1.19-1.14-1.51-1.14-1.51-.93-.64.07-.62.07-.62 1.03.07 1.57 1.06 1.57 1.06.92 1.57 2.41 1.12 2.99.85.1-.66.36-1.12.65-1.37-2.28-.26-4.69-1.14-4.69-5.09 0-1.12.4-2.04 1.06-2.76-.1-.26-.46-1.31.1-2.72 0 0 .87-.28 2.83 1.05a9.8 9.8 0 0 1 5.16 0c1.96-1.33 2.83-1.05 2.83-1.05.56 1.41.2 2.46.1 2.72.66.72 1.06 1.64 1.06 2.76 0 3.96-2.41 4.83-4.7 5.08.37.32.7.95.7 1.91v2.84c0 .28.19.6.71.5A10.3 10.3 0 0 0 12 1.8Z",
    ),
];

/// The way from a page that fills the screen to the next one.
fn onward(to: &str) -> Html {
    html! { a.down href=(to) aria-label="往下看" { svg viewBox="0 0 30 16" aria-hidden="true" { path d="M2 2l13 11L28 2" {} } } }
}

/// Whose site this is: the first page of the front page, and what the page about them begins with.
fn person(view: &View) -> Html {
    let site = &view.library.site;
    html! {
        button.portrait type="button" data-messages=(json!(site.avatar_messages)) aria-label="點頭像看一句話" {
            @match view.library.avatar(&site.avatar, baihu_core::crop::CENTER, 300) {
                Some(picture) => (framed(&picture, "avatar", "300px", &format!("{} 的頭像", site.name), Fetched::First)),
                None => span.avatar.letter aria-hidden="true" { (site.name.chars().next().unwrap_or('?')) }
            }
        }
        h1 { (site.name) }
        @if !site.quote.is_empty() { p.quote { (site.quote) } }
        @if !site.socials.is_empty() {
            p.places {
                @for social in &site.socials {
                    a href=(social.url) rel="me noopener" target="_blank" title=(social.name) {
                        @match PLACES.iter().find(|(name, _)| social.name.eq_ignore_ascii_case(name)) {
                            Some((_, shape)) => { svg viewBox="0 0 24 24" aria-hidden="true" { path fill-rule="evenodd" d=(shape) {} } span.quiet { (social.name) } }
                            None => (social.name)
                        }
                    }
                }
            }
        }
    }
}

pub fn home(view: &View) -> Html {
    let library = &view.library;
    let site = &library.site;
    let phase = moon_phase(view.now);
    let introduced = !library.statement.is_empty() || !site.update_text.is_empty();
    let mut head = Head::new(
        view,
        &site.site_name,
        &format!("{} 的個人網站：個人介紹、作品集與 Blog。{}", site.name, shorten(&squeeze(&site.introduction), 80)),
        "/",
        Section::Home,
    );
    head.title.clone_from(&site.site_name);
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
            section.person.page data-page aria-label="首頁" { (person(view)) (onward(if introduced { "#introduction" } else { "#latest" })) }
            @if introduced {
                section.introduction.page #introduction data-page tabindex="-1" aria-label="介紹" {
                    div.story {
                        (Raw(&statement(&library.statement)))
                        (Raw(&topics(&site.tags)))
                        @if !site.update_text.is_empty() { section { h2 { (site.update_title) } div.prose { (Raw(&library.update)) } } }
                        p { a href="/about#story" { "更多關於我" } }
                    }
                    (onward("#latest"))
                }
            }
            div.page #latest data-page tabindex="-1" {
                div.shelf {
                    div.stage role="region" aria-label="文章" {
                        @if library.articles.is_empty() { p.empty { "還沒有文章，晚點再來看看。" } }
                        (latest(view, Kind::Article, 8))
                    }
                    @if !library.projects.is_empty() { div.side.works role="region" aria-label="作品" { (latest(view, Kind::Project, 4)) } }
                    aside.more {
                        section.above {
                            img.moon src=(moon_picture(phase)) srcset=(moon_pictures(phase)) sizes="30vh" width="960" height="960" alt=(format!("現在的月亮，亮了 {:.0}%", illumination(phase) * 100.0)) title=(tonight(view.now)) data-tonight loading="lazy";
                            p.meta data-moon-day { (moon_day(view.now)) }
                        }
                        @if let Some(track) = library.tracks.first() {
                            noscript { p { (track.title) } audio controls preload="none" src=(track.file) {} }
                            div.dock hidden role="group" aria-label="音樂" { (controls(&library.tracks)) }
                        }
                    }
                }
                (footer(view, Section::Home))
            }
        },
    )
}

fn latest(view: &View, kind: Kind, most: usize) -> Html {
    let entries = view.library.list(kind);
    let (all, title, sizes) = if kind == Kind::Article { ("/blog", "最新文章", &HOME) } else { ("/projects", "作品", &WORKS) };
    html! {
        @if !entries.is_empty() {
            section {
                h2.label { (title) small { a href=(all) aria-label=(format!("全部{}", kind.label())) { "全部" } } }
                div.posts { @for (index, entry) in entries.iter().take(most).enumerate() {
                        (post(view, entry, sizes, if index < 2 { Fetched::Next } else { Fetched::Near }))
                    } }
            }
        }
    }
}

fn meta(view: &View, entry: &Entry) -> Html {
    let f = &entry.post.fields;
    html! {
        p.meta {
            (moon_glyph(entry.post.published_at))
            @if entry.post.kind == Kind::Collection { "書籤，" (view.library.members(entry).len()) " 篇文章" }
            @else { time datetime=(to_iso(entry.post.published_at)) title=(full_date(entry.post.published_at)) { (date_label(entry.post.published_at, view.now)) } }
            @if !f.category.is_empty() { "，" (f.category) }
        }
    }
}

/// The cover of a post, or the moon as it was on the day it came out.
fn cover(view: &View, entry: &Entry, class: &str, sizes: &Sizes, when: Fetched) -> Html {
    match view.library.cover(entry) {
        Some(picture) => framed(&picture, class, sizes.cover, "", when),
        None => {
            let phase = moon_phase(entry.post.published_at);
            html! {
                span class=(format!("{class} night")) {
                    img src=(moon_picture(phase)) srcset=(moon_pictures(phase)) sizes=(sizes.moon) width="960" height="960" alt="" loading=[when.loading()] fetchpriority=[when.priority()] decoding="async";
                }
            }
        }
    }
}

/// The same, small enough for a row in the admin pages.
pub fn thumbnail(view: &View, entry: &Entry) -> Html {
    cover(view, entry, "cover thumb", &THUMB, Fetched::Near)
}

/// One post in a list. The link covers all of it.
fn post(view: &View, entry: &Entry, sizes: &Sizes, when: Fetched) -> Html {
    html! {
        article.post.collection[entry.post.kind == Kind::Collection] {
            (cover(view, entry, "cover", sizes, when))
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
    let (section, description) = match kind {
        Kind::Article => (Section::Articles, format!("{} 寫的文章。", library.site.name)),
        Kind::Project => (Section::Projects, format!("{} 正在進行與完成的作品。", library.site.name)),
        Kind::Collection => (Section::Articles, format!("{} 整理在一起的文章。", library.site.name)),
    };
    let title = kind.label();
    // Collections stand before the articles, and share their categories and tags.
    let first: &[Entry] = if kind == Kind::Article { &library.collections } else { &[] };
    let labels = if kind == Kind::Collection { Kind::Article } else { kind };
    let path = labels.list_path();
    let new: &[Kind] = match kind {
        Kind::Article => &[Kind::Article, Kind::Collection],
        Kind::Project => &[Kind::Project],
        Kind::Collection => &[Kind::Collection, Kind::Article],
    };
    let shown: Vec<&Entry> = first
        .iter()
        .chain(library.list(kind))
        .filter(|entry| filter.category.is_none_or(|category| entry.post.fields.category == category))
        .filter(|entry| filter.tag.is_none_or(|tag| entry.post.fields.tags.iter().any(|other| other == tag)))
        .collect();
    let filtered = filter.category.or(filter.tag);
    let title = match (filter.tag, filter.category) {
        (Some(tag), _) => format!("{title}：#{tag}"),
        (None, Some(category)) => format!("{title}：{category}"),
        (None, None) => title.to_owned(),
    };
    let mut head = Head::new(view, &title, &description, kind.list_path(), section);
    if filtered.is_some() {
        head.canonical = None;
    }
    let link = |key: &str, value: &str| format!("{path}?{key}={}", encode(value));
    page(
        view,
        &head,
        html! {
            aside.side {
                h1 { @match filter.tag { Some(tag) => { "#" (tag) } None => (filter.category.unwrap_or(kind.label())) } }
                @if view.admin { p.actions.create { (create_buttons(new)) } }
                nav.filters aria-label="分類" {
                    a href=(path) aria-current=[(filtered.is_none() && kind == labels).then_some("true")] { "全部" }
                    @if labels == Kind::Article && !library.collections.is_empty() {
                        a href=(Kind::Collection.path()) aria-current=[(filtered.is_none() && kind == Kind::Collection).then_some("true")] { (Kind::Collection.label()) }
                    }
                    @for (name, _) in library.categories(labels) {
                        a href=(link("category", name)) aria-current=[(filter.category == Some(name)).then_some("true")] { (name) }
                    }
                }
                @if !library.tags(labels).is_empty() {
                    details.fold open[filter.tag.is_some()] {
                        summary { "標籤" }
                        nav.filters.tags aria-label="標籤" {
                            @for (name, _) in library.tags(labels).into_iter().take(24) {
                                a href=(link("tag", name)) aria-current=[(filter.tag == Some(name)).then_some("true")] { "#" (name) }
                            }
                        }
                    }
                }
            }
            div.stage {
                @if shown.is_empty() {
                    p.empty { @if filtered.is_some() { "這裡還沒有東西。" a href=(path) { "看全部" (labels.label()) } } @else { "還沒有" (kind.label()) "，晚點再來看看。" } }
                }
                div.posts.index {
                    @for (index, entry) in shown.iter().enumerate() {
                        (post(view, entry, &LIST, if index < 2 { Fetched::First } else { Fetched::Near }))
                    }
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
    let (path, list_path) = (entry.path(), post.kind.list_path());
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
            aside.side {
                a.back href=(list_path) { "回" (post.kind.label()) "列表" }
                div.progress hidden aria-hidden="true" { (moon_glyph(0)) }
                div.facts {
                    p.meta { time datetime=(to_iso(post.published_at)) { (full_date(post.published_at)) } }
                    @if post.updated_at > post.published_at + DAY { p.meta { (date_label(post.updated_at, view.now)) "更新過" } }
                    @if !f.category.is_empty() { p.meta { a href=(format!("{list_path}?category={}", encode(&f.category))) { (f.category) } } }
                    @if article { p.meta { "約 " (entry.stats.minutes) " 分鐘" } }
                    @for collection in library.collected_in(&post.id) { p.meta { "收在 " a href=(collection.path()) { (collection.post.fields.title) } } }
                    @if view.admin { p.meta { a href=(format!("/admin/edit/{}", post.id)) { "編輯" } } }
                }
                @if entry.headings.len() > 1 {
                    details.fold.toc open[!on_phone] {
                        summary { "目錄" }
                        ol { @for heading in &entry.headings { li data-level=(heading.level) { a href=(format!("#{}", heading.id)) { (heading.text) } } } }
                    }
                }
            }
            article.stage.reading data-post=(post.id) data-kind=(post.kind.key()) data-path=(path) {
                (cover(view, entry, "cover", &WIDE, Fetched::First))
                header {
                    h1 { (f.title) }
                    @if !article && !f.summary.is_empty() { p.lead { (f.summary) } }
                    @if !f.link.is_empty() || !f.document.is_empty() {
                        p.actions {
                            @if !f.link.is_empty() { a.button href=(f.link) target="_blank" rel="noopener" { "開啟作品" } }
                            @if !f.document.is_empty() { a.button href=(f.document) target="_blank" { "看文件" @if !f.document_name.is_empty() { "：" (f.document_name) } } }
                        }
                    }
                }
                div.prose { (Raw(&entry.html)) }
                footer {
                    (reaction_form(entry, reactions))
                    p.share {
                        button type="button" hidden data-share=(format!("/{}/{}", post.kind.short(), entry.short_id())) { "複製分享連結" }
                        @for tag in &f.tags { a href=(format!("{list_path}?tag={}", encode(tag))) { "#" (tag) } }
                    }
                    @if newer.is_some() || older.is_some() {
                        nav.around aria-label=(format!("其他{}", post.kind.label())) {
                            @if let Some(other) = older { a href=(other.path()) rel="prev" { small { "上一篇" } (other.post.fields.title) } }
                            @if let Some(other) = newer { a href=(other.path()) rel="next" { small { "下一篇" } (other.post.fields.title) } }
                        }
                    }
                }
            }
        },
    )
}

/// Several articles under one cover, with a few words before them if there are any.
pub fn collection(view: &View, entry: &Entry, reactions: &Reactions) -> Html {
    let library = &view.library;
    let (post, f) = (&entry.post, &entry.post.fields);
    let members = library.members(entry);
    let (path, list_path) = (entry.path(), Kind::Article.list_path());
    let count = format!("{} 篇文章", members.len());
    let words = if entry.excerpt.is_empty() { &count } else { &entry.excerpt };
    let summary = if f.seo_description.is_empty() { words } else { &f.seo_description };
    let mut head = Head::new(view, &f.title, summary, &path, Section::Articles);
    if !f.seo_title.is_empty() {
        head.title.clone_from(&f.seo_title);
    }
    head.preview = Preview {
        title: f.title.clone(),
        description: shorten(&squeeze(words), 200),
        image: library.card_address(entry),
        large: true,
        article: false,
    };
    head.structured = Some(json!({
        "@context": "https://schema.org",
        "@type": "CollectionPage",
        "name": f.title,
        "description": summary,
        "url": view.absolute(&path),
        "inLanguage": "zh-TW",
        "hasPart": members.iter().map(|member| json!({
            "@type": "BlogPosting", "headline": member.post.fields.title, "url": view.absolute(&member.path()),
        })).collect::<Vec<_>>(),
    }));
    page(
        view,
        &head,
        html! {
            aside.side {
                a.back href=(list_path) { "回文章列表" }
                div.facts {
                    p.meta { "書籤，" (count) }
                    @if !f.category.is_empty() { p.meta { a href=(format!("{list_path}?category={}", encode(&f.category))) { (f.category) } } }
                    @if view.admin { p.meta { a href=(format!("/admin/edit/{}", post.id)) { "編輯" } } }
                }
            }
            article.stage.reading.collection data-post=(post.id) data-kind=(post.kind.key()) data-path=(path) {
                (cover(view, entry, "cover", &WIDE, Fetched::First))
                header {
                    h1 { (f.title) }
                    @if !f.summary.is_empty() { p.lead { (f.summary) } }
                }
                @if !entry.html.is_empty() { div.prose { (Raw(&entry.html)) } }
                @if members.is_empty() { p.empty { "裡面還沒有文章，晚點再來看看。" } }
                div.posts.index { @for member in members { (self::post(view, member, &LIST, Fetched::Near)) } }
                footer {
                    (reaction_form(entry, reactions))
                    p.share {
                        button type="button" hidden data-share=(format!("/{}/{}", post.kind.short(), entry.short_id())) { "複製分享連結" }
                        @for tag in &f.tags { a href=(format!("{list_path}?tag={}", encode(tag))) { "#" (tag) } }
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
    let head = Head::new(view, "朋友", "喜歡的創作者與朋友的網站。", "/friends", Section::Friends);
    let list = &view.library.friends;
    page(
        view,
        &head,
        html! {
            aside.side { h1 { "朋友" } }
            div.stage {
                @if list.is_empty() { p.empty { "還沒有朋友的網站，晚點再來看看。" } }
                div.friends { @for friend in list { (friend_card(view, friend)) } }
            }
        },
    )
}

fn friend_card(view: &View, friend: &Friend) -> Html {
    let host = friend.url.split("://").nth(1).unwrap_or_default().split('/').next().unwrap_or_default().trim_start_matches("www.");
    html! {
        article.friend {
            @match view.library.avatar(&friend.avatar, friend.crop, 136) {
                Some(picture) => (framed(&picture, "avatar", "136px", "", Fetched::Near)),
                None => span.avatar.letter aria-hidden="true" { (friend.name.chars().next().unwrap_or('?')) }
            }
            div {
                h2 { a href=(friend.url) target="_blank" rel="noopener" title=(host) { (friend.name) } }
                @if !friend.introduction.is_empty() { p { (friend.introduction) } }
            }
        }
    }
}

pub fn about(view: &View) -> Html {
    let library = &view.library;
    let site = &library.site;
    let story = &library.story;
    let description = if story.statement.is_empty() { format!("關於 {}。", site.name) } else { shorten(&story.statement, 120) };
    let mut head = Head::new(view, &format!("關於 {}", site.name), &description, "/about", Section::About);
    head.title = format!("關於 {} | {}", site.name, site.site_name);
    page(
        view,
        &head,
        html! {
            aside.side.person data-page { (person(view)) (onward("#story")) }
            div.stage.story #story data-page tabindex="0" role="region" aria-label="關於我" {
                @if story.blocks.is_empty() { p.empty { "還沒寫。" } }
                (Raw(&story.html()))
            }
        },
    )
}

/// What a visitor typed when the server did not accept it.
#[derive(Default)]
pub struct Typed {
    pub message: String,
    pub mood: String,
    pub problem: String,
    pub sent: bool,
}

pub fn guestbook(
    view: &View,
    entries: &[guestbook::Entry],
    total: i64,
    page_number: i64,
    pages: i64,
    guest: Option<&guestbook::Guest>,
    typed: &Typed,
) -> Html {
    let mut head = Head::new(view, "留言板", &format!("留一句話給 {}。", view.library.site.name), "/guestbook", Section::Guestbook);
    if page_number > 1 {
        head.canonical = None;
    }
    let mood = if typed.mood.is_empty() { MOODS[0].0 } else { &typed.mood };
    page(
        view,
        &head,
        html! {
            aside.side {
                h1 { "留言" }
                div.guest-who.signed[guest.is_some()] {
                    @if let Some(guest) = guest {
                        (face(&view.app.faces, &guest.login, &guest.name))
                        p { "以 " a href=(github_profile(&guest.login)) rel="noopener" { b { (guest.name) } } " 的身分留言" }
                        form method="post" action="/guestbook/github/out" { button.guest-out { "登出" } }
                    } @else {
                        p { "沒有登入的話，留言會顯示為「" (guestbook::ANONYMOUS) "」。" }
                        @if view.app.config.github.is_some() { a.button.quietly href="/guestbook/github" data-plain { "用 GitHub 登入" } }
                    }
                }
                form.write method="post" action="/guestbook" data-guestbook {
                    fieldset.moods {
                        legend { "心情" }
                        @for (id, emoji, label) in MOODS {
                            label title=(label) { input type="radio" name="mood" value=(id) checked[id == mood]; span aria-hidden="true" { (emoji) } span.quiet { (label) } }
                        }
                    }
                    label { "想說的話" textarea name="message" required maxlength=(GUEST_MESSAGE) rows="4" { (typed.message) } }
                    label.quiet aria-hidden="true" { "不要填這格" input name="website" tabindex="-1" autocomplete="off"; }
                    p.problem role="alert" { (typed.problem) }
                    p.sent role="status" { @if typed.sent { "謝謝你的留言！" } }
                    button.button { "送出留言" }
                }
            }
            div.stage.guestbook-thread tabindex="0" role="region" aria-label="留言串" {
                div.messages data-entries data-first-page[page_number == 1] {
                    @if entries.is_empty() { p.empty { "還沒有人留言，來當第一個吧。" } }
                    @for entry in entries { (message(entry, &view.app.faces, view.now)) }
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

/// What people see for a moment while the server asks GitHub who they are.
pub fn passage(view: &View, to: &str) -> Html {
    html! {
        (DOCTYPE)
        html lang="zh-Hant-TW" data-sky=(view.sky().key()) data-choice=(view.choice()) {
            head {
                meta charset="utf-8";
                meta name="viewport" content="width=device-width, initial-scale=1";
                meta name="robots" content="noindex";
                meta http-equiv="refresh" content=(format!("0;url={to}"));
                title { "登入中" }
                (view.colours(false))
                link rel="stylesheet" href=(format!("/style/{}.css", view.library.styles.0));
            }
            body.passage { @if let Some(layer) = season::layer(view.now) { (layer) } a href=(to) { "登入中" } }
        }
    }
}

fn github_profile(login: &str) -> String {
    format!("https://github.com/{}", encode(login))
}

pub fn message(entry: &guestbook::Entry, faces: &Faces, now: i64) -> Html {
    let signed = !entry.github.is_empty();
    html! {
        article.message.signed[signed] id=(format!("m-{}", entry.id)) {
            p.meta {
                @if signed {
                    a href=(github_profile(&entry.github)) rel="nofollow ugc noopener" { (face(faces, &entry.github, &entry.name)) b { (entry.name) } }
                } @else { b { (entry.name) } }
                " " span.message-mood { (mood_emoji(&entry.mood)) } " " time datetime=(to_iso(entry.created_at)) title=(full_date(entry.created_at)) { (relative(entry.created_at, now)) } }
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
            aside.side {
                h1 { "搜尋" }
                form.search role="search" action="/search" {
                    input type="search" name="q" value=(query) placeholder="文章和作品" aria-label="搜尋文章和作品" autocomplete="off" autofocus[query.is_empty()] enterkeyhint="search";
                }
                p data-found { @if !query.is_empty() { "找到 " (hits.len()) " 筆" } }
            }
            div.stage {
                div.hits data-results {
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
            aside.side { h1 { "關於這個網站" } }
            div.stage {
                section {
                    h2.label { "怎麼做的" }
                    div.prose {
                        p { "全部用 Rust 寫成一個程式：伺服器、資料庫存取、圖片處理，還有在你瀏覽器裡執行的 WebAssembly。沒有前端框架，關掉 JavaScript 也能看文章、搜尋和留言。" }
                        p {
                            @if view.library.wall.is_some() { "背景的深淺跟著新莊現在的天色，由太陽的高度決定，天黑了桌布也會暗下來；" }
                            @else { "背景是新莊現在的天色，由太陽的高度決定，從左邊的地平線一路深到右邊的天頂；" }
                            "月亮是照著今晚的月相算出來的。每篇文章日期旁邊的小月亮，是它發布那天的樣子，沒有封面的文章就用那天的月亮當封面。"
                        }
                        p {
                            "上線第 " (thousands((view.now - view.app.config.started).max(0) / DAY + 1)) " 天了，伺服器這次已經跑了 " (duration(view.now - view.app.awake_since)) "。"
                            @if let Some(changed) = view.library.changed() { "上次更新內容是" (relative(changed, view.now)) "，可以用 " a href="/feed.xml" data-plain { "RSS" } " 訂閱。" }
                        }
                    }
                }
                section {
                    h2.label { "會記錄什麼" }
                    div.prose {
                        p { "瀏覽頁面時會記下時間、頁面、IP 位址、瀏覽器種類、大概的地區和從哪個網站來，用來看有多少人來、從哪裡來。單筆紀錄保留 " (days) " 天，之後只留下每日總數。不會交給別人，也沒有廣告或第三方追蹤。" }
                        p {
                            "留言會存下內容和 IP 位址，IP 只有站長看得到。"
                            @if view.app.config.github.is_some() { "用 GitHub 登入的話，還會存下你公開的帳號、名字和頭像。頭像由這個網站提供，看留言的人不會因此連到 GitHub。" }
                            "想刪除留言，寫信或私訊我就好。你選的天色存在一個 Cookie 裡，只有這個用途。"
                        }
                    }
                }
                section {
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
            aside.side data-unlock=[(status == 404).then_some("lost")] {
                h1 { (title) }
                @if status == 404 {
                    p { "網址可能打錯了，或是文章已經拿掉了。" }
                    @if let Some((path, label)) = suggestion { p { "你是不是要去 " a href=(path) { (label) } "？" } }
                } @else { p { (message) } }
                p.links { a href="/" { "回首頁" } a href="/search" { "搜尋" } }
            }
            (moonlight(view))
        },
    )
}

/// For pages with nothing to say on the wide plane: the picture behind it, or else the moon of
/// tonight, as large as it gets.
pub fn moonlight(view: &View) -> Html {
    let moon = view.library.wall.is_none().then(|| moon_picture(moon_phase(view.now)));
    html! { div.stage.moonlight { @if let Some(moon) = moon { img.moon src=(moon) width="960" height="960" alt=""; } } }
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
            aside.side data-unlock="scanner" { h1 { "你在找什麼呢？" } }
            div.stage {
                p.lead { "這裡沒有 WordPress，沒有 phpMyAdmin，也沒有忘記刪掉的設定檔。整個網站是一個 Rust 程式。" }
                div.prose {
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
    let head = Head::hidden(view, "達成証明書", Section::Other);
    page(
        view,
        &head,
        html! {
            aside.side {
                h1 lang="ja" { "達成" wbr; "証明書" }
                p { "找齊這個網站的彩蛋，就能領一張寫著你名字的證書。" }
                div.way {}
            }
            style { (Raw(&WHOLE_FONT)) }
            div.stage {
                section data-certificate { p { "正在看你找到了哪些…" } noscript { p { "你找到的彩蛋只記在你的瀏覽器裡，所以這一頁要開啟 JavaScript 才能看。" } } }
                section { h2.label { "全部的彩蛋" } ul.finds data-finds {} }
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
    fn marks_words() {
        assert_eq!(mark("116 成大資工，Rust <b>", "成大 rust").into_string(), "116 <mark>成大</mark>資工，<mark>Rust</mark> &lt;b&gt;");
        assert_eq!(mark("aaa", "").into_string(), "aaa");
    }

    #[test]
    fn encodes_queries() {
        assert_eq!(encode("程式 C++&a=b"), "%E7%A8%8B%E5%BC%8F%20C%2B%2B%26a%3Db");
    }
}
