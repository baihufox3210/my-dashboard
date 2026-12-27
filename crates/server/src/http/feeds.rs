//! What machines read: the sitemap, the feed and robots.txt.

use super::visitor::Visitor;
use crate::app::App;
use crate::assets;
use crate::db::posts::Kind;
use crate::library::Entry;
use axum::extract::State;
use axum::http::header;
use axum::response::{IntoResponse, Response};
use baihu_core::text::escape;
use baihu_core::time::{http_date, to_iso};
use std::fmt::Write;
use std::sync::Arc;

const TEN_MINUTES: &str = "public, max-age=600";

fn text(mime: &'static str, body: String) -> Response {
    ([(header::CONTENT_TYPE, mime), (header::CACHE_CONTROL, TEN_MINUTES)], body).into_response()
}

pub async fn sitemap(State(app): State<Arc<App>>, visitor: Visitor) -> Response {
    let library = app.library();
    let mut out =
        String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n");
    let mut add = |path: &str, changed: Option<i64>| {
        let changed = changed.map(|at| format!("<lastmod>{}</lastmod>", to_iso(at))).unwrap_or_default();
        let _ = writeln!(out, "  <url><loc>{}</loc>{changed}</url>", escape(&format!("{}{path}", visitor.base)));
    };
    let latest = |entries: &[Entry]| entries.iter().map(|entry| entry.post.updated_at).max();
    add("/", library.changed());
    add("/blog", latest(&library.articles));
    if !library.collections.is_empty() {
        add(Kind::Collection.path(), latest(&library.collections));
    }
    add("/projects", latest(&library.projects));
    for page in ["/about", "/friends", "/guestbook", "/colophon"] {
        add(page, None);
    }
    for entry in library.entries() {
        add(&entry.path(), Some(entry.post.updated_at));
    }
    out.push_str("</urlset>\n");
    text("application/xml; charset=utf-8", out)
}

/// The newest articles. Only the beginning of each, so the text stays on the site.
pub async fn feed(State(app): State<Arc<App>>, visitor: Visitor) -> Response {
    let library = app.library();
    let (site, base) = (&library.site, &visitor.base);
    let mut out = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<rss version=\"2.0\" xmlns:atom=\"http://www.w3.org/2005/Atom\"><channel>\n\
         <title>{}</title><link>{base}/</link><description>{}</description><language>zh-TW</language>\n\
         <atom:link href=\"{base}/feed.xml\" rel=\"self\" type=\"application/rss+xml\"/>\n",
        escape(&site.site_name),
        escape(&site.introduction)
    );
    if let Some(changed) = library.changed() {
        let _ = writeln!(out, "<lastBuildDate>{}</lastBuildDate>", http_date(changed));
    }
    for entry in library.articles.iter().take(20) {
        let f = &entry.post.fields;
        let link = escape(&format!("{base}{}", entry.path()));
        let _ = write!(
            out,
            "<item><title>{}</title><link>{link}</link><guid isPermaLink=\"true\">{link}</guid><pubDate>{}</pubDate><description>{}</description>",
            escape(&f.title),
            http_date(entry.post.published_at),
            escape(&entry.excerpt)
        );
        for label in f.tags.iter().chain((!f.category.is_empty()).then_some(&f.category)) {
            let _ = write!(out, "<category>{}</category>", escape(label));
        }
        out.push_str("</item>\n");
    }
    out.push_str("</channel></rss>\n");
    text("application/rss+xml; charset=utf-8", out)
}

pub async fn robots(visitor: Visitor) -> Response {
    text("text/plain; charset=utf-8", format!("{}\nSitemap: {}/sitemap.xml\n", assets::ROBOTS.trim_end(), visitor.base))
}
