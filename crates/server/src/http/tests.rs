//! Requests against the whole site.

use super::{distance, guess};
use crate::db::posts::{Fields, Kind};
use crate::testing::{PASSWORD, USERNAME, site, site_with};
use axum::body::Body;
use axum::http::Request;
use regex::Regex;

fn fields(title: &str, body: &str) -> Fields {
    Fields { title: title.into(), body: body.into(), category: "升學".into(), tags: vec!["特選".into()], ..Fields::default() }
}

#[test]
fn guesses_pages() {
    for (path, page) in
        [("/blgo", "/blog"), ("/projets/1", "/projects"), ("/abuot", "/about"), ("/articles", "/blog"), ("/Friend", "/friends")]
    {
        assert_eq!(guess(path).map(|(page, _)| page), Some(page), "{path}");
    }
    for path in ["/", "/xyzzy", "/q", "/completely-different"] {
        assert_eq!(guess(path), None, "{path}");
    }
    assert_eq!(distance("kitten", "sitting"), 3);
}

/// Characters missing from the title font would show up in another typeface, one by one.
#[tokio::test]
async fn titles_have_their_font() {
    let site = site();
    let id = site.publish(Kind::Article, fields("成大資工特選心得", "## 時程\n\n### 面試\n\n內文")).await;
    site.publish(Kind::Project, fields("會叫你去睡覺的機器人", "")).await;
    let cookie = site.sign_in().await;
    let titles =
        Regex::new(r#"(?s)<h[1-6][^>]*>(.*?)</h[1-6]>|<[a-z]+ class="label"[^>]*>(.*?)</(?:p|h2|h3|div)>|<summary[^>]*>(.*?)</summary>"#)
            .unwrap();
    let markup = Regex::new(r"(?s)<small.*?</small>|<[^>]+>|&[a-z]+;").unwrap();
    let post = format!("/blog/post/{id}");
    let (mut checked, mut problems) = (0, String::new());
    for path in PAGES.iter().chain(ADMIN_PAGES).copied().chain([
        post.as_str(),
        "/nothing-here",
        "/wp-admin",
        "/b/00000000",
        "/search?q=特選",
        "/blog?tag=特選",
    ]) {
        let page = site.get_as(path, &cookie).await.text();
        for found in titles.captures_iter(&page) {
            let title = found.iter().skip(1).flatten().next().unwrap().as_str();
            let title = markup.replace_all(title, "");
            let missing: String = title.chars().filter(|c| !c.is_whitespace() && !site.app.library().font.characters.contains(c)).collect();
            if !missing.is_empty() {
                problems += &format!("\n{path}: {missing} in {title}");
            }
            checked += 1;
        }
    }
    assert!(problems.is_empty(), "add these to FIXED_TITLES:{problems}");
    assert!(checked > 30, "{checked}");
}

const PAGES: &[&str] = &["/", "/blog", "/projects", "/friends", "/about", "/guestbook", "/search", "/colophon", "/login"];
const ADMIN_PAGES: &[&str] = &[];

#[tokio::test]
async fn pages_answer() {
    let site = site();
    for path in PAGES {
        let answer = site.get(path).await;
        assert_eq!(answer.status, 200, "{path}");
        let page = answer.text();
        assert!(page.starts_with("<!DOCTYPE html>") && page.ends_with("</html>"), "{path}");
        assert_eq!(page.matches("<h1").count(), 1, "{path} needs one main heading");
        assert!(answer.header("content-security-policy").contains("script-src 'self'"), "{path}");
        assert_eq!(answer.header("cache-control"), "private, no-cache", "{path}");
    }
}

#[tokio::test]
async fn unchanged_pages_are_not_sent_again() {
    let site = site();
    let tag = site.get("/colophon").await.header("etag").to_owned();
    assert!(tag.starts_with("W/\""));
    let again =
        site.send(Request::get("/colophon").header("accept", "text/html").header("if-none-match", tag).body(Body::empty()).unwrap()).await;
    assert_eq!((again.status, again.body.len()), (304, 0));
}

#[tokio::test]
async fn articles_and_their_short_links() {
    let site = site_with(&[("SITE_URL", "https://example.com")]);
    let id = site.publish(Kind::Article, fields("一篇文章", "開頭的第一句話。\n\n![圖](/uploads/a.png)")).await;
    let page = site.get(&format!("/blog/post/{id}")).await.text();
    assert!(page.contains("<title>一篇文章 | "), "{page}");
    assert!(page.contains(&format!("<link rel=\"canonical\" href=\"https://example.com/blog/post/{id}\">")));
    assert!(page.contains("og:image\" content=\"https://example.com/card/"));
    let preview = Regex::new(r#"og:description" content="([^"]*)""#).unwrap().captures(&page).unwrap()[1].to_owned();
    assert!(!preview.contains("第一句話") && preview.contains("升學"), "previews do not quote the article: {preview}");

    let short = site.get(&format!("/b/{}x7k", &id[..8])).await;
    assert_eq!(short.status, 200, "a shared link shows the page without a redirect");
    assert!(short.text().contains(&format!("https://example.com/blog/post/{id}")));

    for missing in ["/blog/post/00000000-0000-0000-0000-000000000000", "/b/00000000", &format!("/projects/{id}")] {
        assert_eq!(site.get(missing).await.status, 404, "{missing}");
    }
    assert!(site.get("/sitemap.xml").await.text().contains(&id));
    let feed = site.get("/feed.xml").await;
    assert!(feed.text().contains("一篇文章") && feed.header("content-type").contains("charset=utf-8"));
}

#[tokio::test]
async fn text_from_people_is_escaped() {
    let site = site();
    let id = site.publish(Kind::Article, fields("<script>alert(1)</script>", "<img src=x onerror=alert(1)>")).await;
    site.post("/guestbook", "name=%3Cb%3EA%3C/b%3E&message=%3Cscript%3Ealert(2)%3C/script%3E&mood=").await;
    for path in ["/", "/blog", "/guestbook", "/search?q=%3Cscript%3E", &format!("/blog/post/{id}"), "/feed.xml"] {
        let page = site.get(path).await.text();
        assert!(!page.contains("<script>alert") && !page.contains("<img src=x") && !page.contains("<b>A"), "{path}");
    }
}

#[tokio::test]
async fn messages() {
    let site = site();
    let sent = site
        .post(
            "/guestbook",
            "name=%E5%B0%8F%E5%AE%87&message=%E5%97%A8%EF%BC%8C%E4%BD%A0%E7%9A%84%E6%96%87%E7%AB%A0%E5%BE%88%E6%9C%89%E7%94%A8&mood=",
        )
        .await;
    assert_eq!((sent.status, sent.header("location")), (303, "/guestbook?sent=1"));
    assert!(site.get("/guestbook").await.text().contains("你的文章很有用"));
    let twice = site
        .post("/guestbook", "name=a&message=%E5%97%A8%EF%BC%8C%E4%BD%A0%E7%9A%84%E6%96%87%E7%AB%A0%E5%BE%88%E6%9C%89%E7%94%A8&mood=")
        .await;
    assert_eq!(twice.status, 400);
    let impolite = site.post("/guestbook", "name=a&message=%E7%89%B9%E9%81%B8&mood=").await;
    assert_eq!(impolite.status, 400);
    assert!(impolite.text().contains("拿出你們的禮貌"));
    let program = site.post("/guestbook", "name=a&message=buy+this+now&mood=&website=http://spam.example").await;
    assert_eq!(program.status, 303, "programs are not told that they were noticed");
    assert!(!site.get("/guestbook").await.text().contains("buy this now"));
}

#[tokio::test]
async fn reactions_can_be_taken_back() {
    let site = site();
    let id = site.publish(Kind::Article, fields("一篇文章", "內文")).await;
    let react = |kind: &'static str| {
        let request = Request::post(format!("/react/{id}"))
            .header("content-type", "application/x-www-form-urlencoded")
            .body(Body::from(format!("kind={kind}")))
            .unwrap();
        site.send(request)
    };
    let first = react("love").await.json();
    assert_eq!((first["counts"][1].as_i64(), first["mine"][1].as_bool()), (Some(1), Some(true)), "{first}");
    assert_eq!(react("love").await.json()["counts"][1], 0);
    let wrong = react("hate").await;
    assert_eq!((wrong.status, wrong.json()["error"].as_str()), (400, Some("沒有這種反應。")));
}

#[tokio::test]
async fn views_are_counted_by_the_browser() {
    let site = site();
    let id = site.publish(Kind::Article, fields("一篇文章", "內文")).await;
    let cookie = site.sign_in().await;
    let here = |body: String, cookie: String| {
        let request =
            Request::post("/api/here").header("content-type", "application/json").header("cookie", cookie).body(Body::from(body)).unwrap();
        site.send(request)
    };
    site.get("/").await;
    assert_eq!(site.app.views.get(crate::now()).1, 0, "asking for a page is not a view");
    let opened =
        here(format!(r#"{{"session":"tab-000001","opened":"/blog/post/{id}","from":"www.google.com"}}"#), String::new()).await.json();
    assert_eq!((opened["total"].as_i64(), opened["today"].as_i64(), opened["online"].as_i64()), (Some(1), Some(1), Some(1)));
    here(r#"{"session":"tab-000001"}"#.into(), String::new()).await;
    here(r#"{"session":"tab-000001","opened":"/no-such-page"}"#.into(), String::new()).await;
    here(r#"{"session":"tab-000002","opened":"/"}"#.into(), cookie).await;
    assert_eq!(site.app.views.get(crate::now()).1, 1, "signs of life, unknown pages and the owner do not count");
    assert_eq!(here(r#"{"session":"x"}"#.into(), String::new()).await.status, 400);
}

#[tokio::test]
async fn signing_in() {
    let site = site();
    let wrong = site.post("/login", "username=tester&password=nope").await;
    assert_eq!(wrong.status, 401);
    assert!(wrong.text().contains("帳號或密碼不對") && wrong.header("set-cookie").is_empty());
    let right = site.post("/login", &format!("username={USERNAME}&password={PASSWORD}&next=/about")).await;
    assert_eq!((right.status, right.header("location")), (303, "/about"));
    let cookie = right.header("set-cookie");
    assert!(cookie.contains("HttpOnly") && cookie.contains("SameSite=Lax"), "{cookie}");
    let cookie = cookie.split(';').next().unwrap();
    assert!(site.get_as("/", cookie).await.text().contains("href=\"/admin\""));
    assert!(!site.get("/").await.text().contains("href=\"/admin\""));
    site.post_as("/logout", "", cookie).await;
    assert!(!site.get_as("/", cookie).await.text().contains("href=\"/admin\""), "the session is over");

    for _ in 0..5 {
        site.post("/login", "username=tester&password=nope").await;
    }
    assert_eq!(site.post("/login", &format!("username={USERNAME}&password={PASSWORD}")).await.status, 429);
}

#[tokio::test]
async fn sign_in_eggs() {
    let site = site();
    let panel = site.post("/login", "username=admin&password=admin123").await;
    assert_eq!((panel.status, panel.header("location")), (303, "/panel"));
    let injection = site.post("/login", "username=%27+OR+1%3D1+--&password=x").await;
    assert_eq!(injection.status, 200);
    assert!(injection.text().contains("/eggs/xkcd-327-bobby-tables.jpg") && injection.header("set-cookie").is_empty());
}

#[tokio::test]
async fn forms_from_other_sites_are_refused() {
    let site = site();
    for (name, value) in [("origin", "https://evil.example"), ("sec-fetch-site", "cross-site"), ("origin", "null")] {
        let request = Request::post("/guestbook")
            .header("host", "localhost")
            .header(name, value)
            .header("content-type", "application/x-www-form-urlencoded");
        let answer = site.send(request.body(Body::from("name=a&message=hello there&mood=")).unwrap()).await;
        assert_eq!(answer.status, 403, "{name}: {value}");
    }
}

#[tokio::test]
async fn problems_are_explained() {
    let site = site();
    let missing = site.get("/blgo").await;
    assert_eq!(missing.status, 404);
    assert!(missing.text().contains("href=\"/blog\"") && missing.text().contains("noindex"));
    let trap = site.get("/wp-login.php").await;
    assert_eq!(trap.status, 404);
    assert!(trap.text().contains("data-unlock=\"honeypot\""));
    let script = site.send(Request::get("/nothing").body(Body::empty()).unwrap()).await;
    assert!(script.json()["error"].is_string());
    let slash = site.get("/blog/?tag=a").await;
    assert_eq!((slash.status, slash.header("location")), (308, "/blog?tag=a"));
    assert_eq!(site.send(Request::delete("/").body(Body::empty()).unwrap()).await.status, 405);
}

#[tokio::test]
async fn the_sky_is_remembered() {
    let site = site();
    let chosen = site.post("/sky", "sky=night").await;
    assert_eq!(chosen.status, 303);
    assert!(chosen.header("set-cookie").starts_with("sky=night;"));
    assert!(site.get_as("/", "sky=night").await.text().contains("data-sky=\"night\" data-choice=\"night\""));
    assert!(site.get("/").await.text().contains("data-choice=\"auto\""));
}

#[tokio::test]
async fn files() {
    let site = site();
    let uploads = site.app.config.uploads.clone();
    std::fs::write(uploads.join("a.svg"), "<svg/>").unwrap();
    std::fs::write(uploads.join("song.mp3"), b"ID3 not really a song").unwrap();
    std::fs::write(site.app.config.data.join("secret.txt"), "secret").unwrap();
    let song = site.send(Request::get("/uploads/song.mp3").header("range", "bytes=0-2").body(Body::empty()).unwrap()).await;
    assert_eq!((song.status, song.body.as_slice(), song.header("content-range")), (206, b"ID3".as_slice(), "bytes 0-2/21"));
    assert!(song.header("cache-control").contains("immutable"));
    assert!(
        site.get("/uploads/a.svg").await.header("content-disposition").starts_with("attachment"),
        "pictures that could hold scripts are not shown"
    );
    for path in [
        "/uploads/../data/secret.txt",
        "/uploads/..%2Fdata%2Fsecret.txt",
        "/uploads/%2e%2e",
        "/uploads/nothing.png",
        "/img/nothing.png/abc",
    ] {
        assert_eq!(site.get(path).await.status, 404, "{path}");
    }
    let library = site.app.library();
    for (path, kind) in [
        (format!("/font/{}.ttf", library.font.hash), "font/ttf"),
        (format!("/style/{}.css", library.styles.0), "text/css"),
        ("/moon/0.webp".into(), "image/webp"),
        ("/card/site.jpg".into(), "image/jpeg"),
        ("/icon.png".into(), "image/png"),
        ("/favicon.ico".into(), "image/png"),
        ("/robots.txt".into(), "text/plain"),
        ("/google9c172585145d0cb6.html".into(), "text/html"),
        ("/healthz".into(), "text/plain"),
    ] {
        let answer = site.get(&path).await;
        assert_eq!(answer.status, 200, "{path}");
        assert!(answer.header("content-type").starts_with(kind), "{path}: {}", answer.header("content-type"));
        assert!(!answer.body.is_empty(), "{path}");
    }
}
