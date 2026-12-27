//! Requests against the whole site.

use super::{distance, guess};
use crate::assets;
use crate::db::posts::{Fields, Kind};
use crate::pages::public::encode;
use crate::testing::{Answer, PASSWORD, Site, USERNAME, site, site_with};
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
    let titles = Regex::new(concat!(
        r#"(?s)<h[1-6][^>]*>(.*?)</h[1-6]>"#,
        r#"|<[a-z]+ class="label"[^>]*>(.*?)</(?:p|h2|h3|div)>"#,
        r#"|<nav id="menu"[^>]*>(.*?)</nav>"#,
        r#"|<nav class="filters" aria-label="管理">(.*?)</nav>"#,
        r#"|<p class="(?:quote|statement)"[^>]*>(.*?)</p>"#,
        r#"|<details class="fold[^>]*><summary[^>]*>(.*?)</summary>"#,
        r#"|<figure class="bars"><figcaption[^>]*>(.*?)</figcaption>"#,
    ))
    .unwrap();
    let markup = Regex::new(r"(?s)<small.*?</small>|<[^>]+>|&[a-z]+;").unwrap();
    let post = format!("/blog/post/{id}");
    let mut pages = Vec::new();
    for path in PAGES.iter().chain(ADMIN_PAGES).copied().chain([
        post.as_str(),
        "/nothing-here",
        "/wp-admin",
        "/b/00000000",
        "/search?q=特選",
        "/blog?tag=特選",
        "/blog?category=升學",
    ]) {
        pages.push((path, site.get_as(path, &cookie).await.text()));
    }
    let injection = site.post("/login", "username=%27+OR+1%3D1+--&password=x").await.text();
    assert!(injection.contains("Bobby Tables"));
    let trouble = site.post("/blog", "").await.text();
    assert!(trouble.contains("這裡出了點問題"), "{trouble}");
    pages.extend([("an injection", injection), ("a problem", trouble)]);
    let (mut checked, mut problems) = (0, String::new());
    for (path, page) in &pages {
        for found in titles.captures_iter(page) {
            let title = found.iter().skip(1).flatten().next().unwrap().as_str();
            let title = markup.replace_all(title, "");
            let missing = site.app.library().font.missing(&title);
            if !missing.is_empty() {
                problems += &format!("\n{path}: {missing} in {title}");
            }
            checked += 1;
        }
    }
    assert!(problems.is_empty(), "add these to FIXED_TITLES:{problems}");
    assert!(checked > 30, "{checked}");
}

const PAGES: &[&str] = &[
    "/",
    "/blog",
    "/blog/collections",
    "/projects",
    "/friends",
    "/about",
    "/guestbook",
    "/search",
    "/colophon",
    "/login",
    "/certificate",
    "/panel",
];
const ADMIN_PAGES: &[&str] = &[
    "/admin",
    "/admin/posts",
    "/admin/guestbook",
    "/admin/friends",
    "/admin/music",
    "/admin/profile",
    "/admin/wallpaper",
    "/admin/visits",
    "/admin/visits/log",
    "/admin/system",
    "/admin/edit/7d9f0c3e-9a3c-4a53-8f0e-0d6b8a1c2e3f?new=article",
    "/admin/edit/7d9f0c3e-9a3c-4a53-8f0e-0d6b8a1c2e3f?new=project",
    "/admin/edit/7d9f0c3e-9a3c-4a53-8f0e-0d6b8a1c2e3f?new=collection",
];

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
async fn unchanged_answers_are_not_sent_again() {
    // Not a page, because those carry the time while a holiday is on.
    let site = site();
    let tag = site.get("/feed.xml").await.header("etag").to_owned();
    assert!(tag.starts_with("W/\""));
    let again = site.send(Request::get("/feed.xml").header("if-none-match", tag).body(Body::empty()).unwrap()).await;
    assert_eq!((again.status, again.body.len()), (304, 0));
}

#[tokio::test]
async fn links_open_in_the_app() {
    let answer = site().get("/.well-known/assetlinks.json").await;
    assert_eq!((answer.status, answer.header("content-type")), (200, "application/json"));
    let said: serde_json::Value = serde_json::from_str(&answer.text()).unwrap();
    let build = include_str!("../../../../android/app/build.gradle");
    let name = said[0]["target"]["package_name"].as_str().unwrap();
    assert!(build.contains(&format!("applicationId '{name}'")));
}

#[tokio::test]
async fn pages_are_compressed_and_stay_the_same() {
    let site = site();
    site.publish(Kind::Article, fields("一篇文章", "開頭的第一句話。")).await;
    let ask = |accepts: &str| site.send(Request::get("/feed.xml").header("accept-encoding", accepts).body(Body::empty()).unwrap());
    let plain = ask("identity").await;
    for turn in ["made", "kept"] {
        let packed = ask("gzip, br").await;
        assert_eq!(packed.header("content-encoding"), "br", "{turn}");
        assert_eq!(packed.header("etag"), plain.header("etag"), "{turn}");
        assert!(packed.body.len() < plain.body.len() && crate::assets::unpack(&packed.body) == plain.body, "{turn}");
    }
    assert_eq!(ask("gzip").await.header("content-encoding"), "gzip");
}

/// Browsers and Cloudflare still have pages and names from before an update.
#[tokio::test]
async fn an_update_does_not_mix_with_what_was_there_before() {
    let site = site();
    let page = site.get("/friends").await;
    assert_eq!(page.header("vary"), "*", "nobody shows a copy of it without asking");
    assert!(page.text().contains(&format!("data-version=\"{}\"", crate::version())));

    let (library, app) = (site.app.library(), assets::app("site").unwrap());
    let whole_font = assets::WHOLE_FONT.split(['(', ')']).nth(1).unwrap().to_owned();
    let styles = [format!("/style/{}.css", library.styles.0), format!("/style/desk-{}.css", assets::DESK.0)];
    for current in [app.script(), app.wasm(), format!("/font/{}.ttf", library.font.hash), whole_font].iter().chain(&styles) {
        let answer = site.get(current).await;
        assert_eq!((answer.status, answer.header("cache-control")), (200, "public, max-age=31536000, immutable"), "{current}");
    }
    for old in ["style/0.css", "style/desk-0.css", "font/0.ttf", "font/all-0.ttf", "app/site-0.js", "app/eggs-0.js"] {
        let answer = site.get(&format!("/{old}")).await;
        assert_eq!((answer.status, answer.header("cache-control")), (200, "no-store"), "{old}");
        assert_eq!(answer.text().contains("location.reload()"), old.ends_with(".js"), "{old}");
    }
    assert_eq!(site.get("/app/site-0.wasm").await.status, 404);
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
async fn pictures_come_in_the_order_people_see_them() {
    let site = site();
    for title in ["甲", "乙", "丙"] {
        site.publish(Kind::Article, fields(title, "x")).await;
    }
    let cover = Regex::new(r#"<span class="cover night"><img [^>]*? (loading="lazy"|fetchpriority="[a-z]+") decoding"#).unwrap();
    let covers = |page: &str| cover.captures_iter(page).map(|found| found[1].to_owned()).collect::<Vec<_>>();
    let [first, next, near] = ["fetchpriority=\"high\"", "fetchpriority=\"low\"", "loading=\"lazy\""];
    assert_eq!(covers(&site.get("/blog").await.text()), [first, first, near]);
    assert_eq!(covers(&site.get("/").await.text()), [next, next, near], "they are on the last page");
}

#[tokio::test]
async fn text_from_people_is_escaped() {
    let site = site();
    let id = site.publish(Kind::Article, fields("<script>alert(1)</script>", "<img src=x onerror=alert(1)>")).await;
    site.post("/guestbook", "message=%3Cscript%3Ealert(2)%3C/script%3E&mood=").await;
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
    let page = site.get("/guestbook").await.text();
    assert!(page.contains("你的文章很有用") && page.contains("<b>匿名</b>"), "without signing in a message is anonymous");
    assert!(!page.contains("小宇") && !page.contains("name=\"name\""), "and nobody types a name");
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
async fn guests_sign_in_with_github() {
    use crate::db::guestbook::{Guest, add_guest};
    let site = site_with(&[("GITHUB_CLIENT_ID", "the-id"), ("GITHUB_CLIENT_SECRET", "the-secret")]);
    let page = site.get("/guestbook").await.text();
    assert!(page.contains("href=\"/guestbook/github\" data-plain"), "it leads away, so the site must not fetch it as one of its pages");

    let leave = site.get("/guestbook/github").await;
    let to = leave.header("location");
    assert!(to.starts_with(
        "https://github.com/login/oauth/authorize?client_id=the-id&redirect_uri=http%3A%2F%2Flocalhost%2Fguestbook%2Fgithub%2Fback&state="
    ));
    assert!(!to.contains("the-secret"));
    let state = to.rsplit("state=").next().unwrap();
    assert!(leave.header("set-cookie").starts_with(&format!("github_state={state}; Path=/guestbook/github; HttpOnly")));

    let back = site.get("/guestbook/github/back?code=c%22%3E&state=s").await;
    assert_eq!((back.status, back.header("cache-control")), (200, "no-store"));
    let on = "content=\"0;url=/guestbook/github/in?code=c%22%3E&amp;state=s\"";
    assert!(back.text().contains(on), "a page of this site leads on, because the cookies can be missing on the way here");
    assert_eq!(back.header("set-cookie"), "");

    let start_again = |answer: crate::testing::Answer| (answer.status, answer.header("location").to_owned());
    let once_more = (303, "/guestbook/github?again".to_owned());
    let forged = site.get_as("/guestbook/github/in?code=c&state=forged", &format!("github_state={state}")).await;
    assert_eq!(start_again(forged), once_more, "the state has to be the one this browser left with");
    assert_eq!(start_again(site.get("/guestbook/github/in?code=c&state=lost").await), once_more);
    let second = site.get(&once_more.1).await;
    let state = second.header("location").rsplit("state=").next().unwrap();
    assert!(state.starts_with("again-") && second.header("set-cookie").starts_with(&format!("github_state={state};")));
    let lost = site.get(&format!("/guestbook/github/in?code=c&state={state}")).await;
    assert_eq!(lost.status, 400, "but not for ever");
    assert!(lost.text().contains("Cookie"));
    let declined = site.get("/guestbook/github/back?error=access_denied").await;
    assert_eq!((declined.status, declined.header("location")), (303, "/guestbook"));

    let token = "a".repeat(64);
    let cookie = format!("guest_session={token}");
    let guest = Guest { login: "octocat".into(), name: "<b>Octo</b>".into() };
    let hashed = super::visitor::hash_token(&token);
    site.app.db.write_now(move |c| add_guest(c, &hashed, 1, &guest, 0, crate::now() + 60_000)).unwrap();
    let page = site.get_as("/guestbook", &cookie).await.text();
    assert!(page.contains("action=\"/guestbook/github/out\"") && !page.contains("<b>Octo"));
    site.post_as("/guestbook", "name=someone&message=%E5%97%A8%EF%BC%8C%E7%B6%B2%E7%AB%99%E5%BE%88%E6%BC%82%E4%BA%AE&mood=", &cookie).await;
    let page = site.get("/guestbook").await.text();
    assert!(page.contains("href=\"https://github.com/octocat\"") && page.contains("&lt;b&gt;Octo&lt;/b&gt;"));
    assert!(!page.contains("someone") && !page.contains("<b>匿名</b>"), "the name comes from GitHub");
    assert!(page.contains("<span class=\"avatar letter face\" aria-hidden=\"true\">&lt;</span>") && !page.contains("/face/"));

    site.app.faces.keep("octocat", &crate::testing::drawing(300, 300, 1), crate::now()).unwrap();
    let address = site.app.faces.address("octocat").unwrap();
    let shown = format!("<img src=\"{address}\" alt=\"\"");
    assert_eq!(site.get("/guestbook").await.text().matches(&shown).count(), 1, "their picture stands by the message");
    assert_eq!(site.get_as("/guestbook", &cookie).await.text().matches(&shown).count(), 2, "and by the form while they are signed in");
    let picture = site.get(&address).await;
    assert_eq!((picture.status, picture.header("content-type")), (200, "image/jpeg"));
    assert!(picture.header("cache-control").contains("immutable"));
    for wrong in ["/face/octocat", "/face/octocat.0000", "/face/..%2F..%2Fbaihu.db"] {
        assert_eq!(site.get(wrong).await.status, 404, "{wrong}");
    }

    let out = site.post_as("/guestbook/github/out", "", &cookie).await;
    assert!(out.header("set-cookie").starts_with("guest_session=; Path=/;"));
    assert!(site.get_as("/guestbook", &cookie).await.text().contains("用 GitHub 登入"), "the session is gone");

    let without = crate::testing::site();
    assert!(!without.get("/guestbook").await.text().contains("/guestbook/github"));
    for path in ["", "/back?code=c&state=s", "/in?code=c&state=s"] {
        assert_eq!(without.get(&format!("/guestbook/github{path}")).await.status, 404);
    }
    let ignored = without.get_as("/guestbook", &cookie).await.text();
    assert!(!ignored.contains("/guestbook/github/out"));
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
    assert_eq!((opened.to_string(), site.app.presence.count(crate::now())), (r#"{"today":1}"#.into(), 1));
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
    assert!(missing.text().contains("data-unlock=\"lost\""));
    let trap = site.get("/wp-login.php").await;
    assert_eq!(trap.status, 404);
    assert!(trap.text().contains("data-unlock=\"scanner\""));
    let script = site.send(Request::get("/nothing").body(Body::empty()).unwrap()).await;
    assert!(script.json()["error"].is_string());
    let slash = site.get("/blog/?tag=a").await;
    assert_eq!((slash.status, slash.header("location")), (308, "/blog?tag=a"));
    assert_eq!(site.send(Request::delete("/").body(Body::empty()).unwrap()).await.status, 405);
}

#[tokio::test]
async fn arrivals_see_the_opening() {
    let site = site();
    let cookie = site.sign_in().await;
    let opens = async |path: &str, from: &str, again: &str| {
        let request = Request::get(path).header("accept", "text/html").header("sec-fetch-dest", "document").header("sec-fetch-site", from);
        let page = site.send(request.header("cache-control", again).header("cookie", &cookie).body(Body::empty()).unwrap()).await.text();
        let (black, bars) = (page.contains("<div class=\"opening\""), page.contains("content=\"#000\" data-opening"));
        assert_eq!(black, bars, "{path}");
        black
    };
    assert!(opens("/", "none", "").await && opens("/blog", "cross-site", "").await && opens("/about", "same-origin", "max-age=0").await);
    assert!(!opens("/blog", "same-origin", "").await, "not between the pages of the site");
    assert!(!opens("/admin", "none", "").await && !opens("/panel", "none", "").await);
    assert!(!site.get("/").await.text().contains("class=\"opening\""), "programs that read the site do not wait");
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

/// Between GitHub and the guestbook people see a page that must not be the only light one, and the
/// browser shows a white one as long as nothing says that a dark one is coming.
#[tokio::test]
async fn a_dark_site_is_dark_from_the_first_moment() {
    let site = site_with(&[("GITHUB_CLIENT_ID", "Iv1.test"), ("GITHUB_CLIENT_SECRET", "secret")]);
    let cookie = site.sign_in().await;
    let dark = painted(1600, 900, [18, 20, 56]);
    let form = [("screen", "computer"), ("colours", "1")];
    assert_eq!(send_form(&site, "/admin/wallpaper", &cookie, PAGE, &form, &[("computer_file", "a.png", &dark)]).await.status, 303);
    let colours = Regex::new(r#"data-sky="[a-z]+" data-choice="[a-z]+"|<meta name="(?:color-scheme|theme-color)"[^>]*>"#).unwrap();
    let of = async |path: &str, sky: &str| {
        let page = site.get_as(path, sky).await.text();
        colours.find_iter(&page).map(|found| found.as_str().to_owned()).collect::<Vec<_>>()
    };
    for (sky, dark) in [("", true), ("sky=day", false), ("sky=night", true)] {
        let passage = of("/guestbook/github/back?code=c&state=s", sky).await;
        assert_eq!(passage, of("/guestbook", sky).await, "{sky}");
        assert_eq!(passage.iter().any(|found| found == "<meta name=\"color-scheme\" content=\"dark\">"), dark, "{sky}");
    }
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
        ("/moon/960/0.webp".into(), "image/webp"),
        ("/moon/480/239.webp".into(), "image/webp"),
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

/// The body of a form with files, and its content type.
fn multipart(values: &[(&str, &str)], files: &[(&str, &str, &[u8])]) -> (String, Vec<u8>) {
    let mark = "----------------------------baihu-test";
    let mut body = Vec::new();
    for (name, value) in values {
        body.extend(format!("--{mark}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n").bytes());
    }
    for (name, file, bytes) in files {
        body.extend(format!("--{mark}\r\nContent-Disposition: form-data; name=\"{name}\"; filename=\"{file}\"\r\n\r\n").bytes());
        body.extend(*bytes);
        body.extend(b"\r\n");
    }
    body.extend(format!("--{mark}--\r\n").bytes());
    (format!("multipart/form-data; boundary={mark}"), body)
}

async fn send_form(site: &Site, path: &str, cookie: &str, accept: &str, values: &[(&str, &str)], files: &[(&str, &str, &[u8])]) -> Answer {
    let (kind, body) = multipart(values, files);
    let request = Request::post(path).header("accept", accept).header("cookie", cookie).header("content-type", kind);
    site.send(request.body(Body::from(body)).unwrap()).await
}

const PAGE: &str = "text/html";
const SCRIPT: &str = "*/*";

fn png(width: u32, height: u32) -> Vec<u8> {
    painted(width, height, [90, 120, 180])
}

fn painted(width: u32, height: u32, colour: [u8; 3]) -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_pixel(width, height, image::Rgb(colour)).write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

#[tokio::test]
async fn admin_pages_are_only_for_the_owner() {
    let site = site();
    let cookie = site.sign_in().await;
    for path in ADMIN_PAGES {
        let stranger = site.get(path).await;
        assert_eq!(stranger.status, 303, "{path}");
        assert!(stranger.header("location").starts_with("/login?next=%2Fadmin"), "{path}");
        let owner = site.get_as(path, &cookie).await;
        assert_eq!((owner.status, owner.header("cache-control")), (200, "private, no-store"), "{path}");
        let page = owner.text();
        assert_eq!(page.matches("<h1").count(), 1, "{path}");
        assert!(page.contains("name=\"robots\" content=\"noindex\"") && page.contains("/style/desk-"), "{path}");
        let tabs = &page[page.find(" id=\"tabs\" popover").unwrap()..];
        let tabs = &tabs[..tabs.find("</aside>").unwrap()];
        assert!(page.contains("popovertarget=\"tabs\"") && !page.contains("popovertarget=\"menu\""), "{path}: the button in the bar");
        assert_eq!(tabs.matches("aria-current=\"page\"").count(), 1, "{path}");
        assert!(tabs.contains("<a href=\"/\">回到首頁</a>"), "{path}");
    }
    for path in [
        "/admin/edit/7d9f0c3e-9a3c-4a53-8f0e-0d6b8a1c2e3f",
        "/admin/history/7d9f0c3e-9a3c-4a53-8f0e-0d6b8a1c2e3f/1",
        "/admin/upload?kind=picture",
        "/admin/guestbook/x",
        "/admin/friends",
        "/admin/friends/order",
        "/admin/friends/x",
        "/admin/music",
        "/admin/music/order",
        "/admin/music/x",
        "/admin/profile",
        "/admin/wallpaper",
        "/admin/system/sessions",
        "/admin/system/backup",
        "/admin/system/restore/1",
    ] {
        assert_eq!(site.post(path, "").await.status, 401, "{path}");
        assert_eq!(
            site.post_as(path, "", "admin_session=0000000000000000000000000000000000000000000000000000000000000000").await.status,
            401,
            "{path}"
        );
    }
    assert_eq!(site.get("/admin/system/backup/2026-12-22-120000.db").await.status, 303);
    assert_eq!(site.get("/blog/new").await.status, 303);
    let moved = site.get_as("/blog/edit/abc", &cookie).await;
    assert_eq!((moved.status, moved.header("location")), (308, "/admin/edit/abc"));
}

fn version(page: &str) -> String {
    Regex::new(r#"name="version" value="([^"]*)""#).unwrap().captures(page).unwrap()[1].to_owned()
}

#[tokio::test]
async fn writing_and_publishing() {
    let site = site();
    let cookie = site.sign_in().await;
    let new = site.get_as("/admin/new/article", &cookie).await;
    assert_eq!(new.status, 303);
    let address = new.header("location").to_owned();
    let path = address.split('?').next().unwrap().to_owned();
    let id = path.rsplit('/').next().unwrap().to_owned();
    let open = version(&site.get_as(&address, &cookie).await.text());
    assert_eq!(site.get_as(&path, &cookie).await.status, 404, "nothing is saved by looking");

    // Saving while writing.
    let first = [
        ("kind", "article"),
        ("version", open.as_str()),
        ("do", "save"),
        ("title", "草稿"),
        ("body", "一段\r\n文字"),
        ("tags", "特選、Rust, 特選"),
    ];
    let saved = send_form(&site, &path, &cookie, SCRIPT, &first, &[]).await.json();
    assert_eq!((saved["draft"].as_bool(), saved["published"].as_bool()), (Some(true), Some(false)), "{saved}");
    let page = site.get_as(&path, &cookie).await.text();
    assert!(page.contains("一段\n文字</textarea>") && page.contains("value=\"特選、Rust\""), "{page}");
    assert!(!site.get("/blog").await.text().contains("草稿"));
    assert_eq!(site.get(&format!("/blog/post/{id}")).await.status, 404);

    // An old tab cannot overwrite it.
    let stale = send_form(&site, &path, &cookie, SCRIPT, &[("kind", "article"), ("version", "0-0"), ("title", "舊的分頁")], &[]).await;
    assert_eq!(stale.status, 409);
    let stale = send_form(&site, &path, &cookie, PAGE, &[("kind", "article"), ("version", "0-0"), ("title", "舊的分頁")], &[]).await;
    assert!(stale.status == 409 && stale.text().contains("舊的分頁</textarea>") && stale.text().contains("name=\"force\""));

    // Publishing.
    let current = version(&page);
    let empty = send_form(
        &site,
        &path,
        &cookie,
        PAGE,
        &[("kind", "article"), ("version", &current), ("do", "publish"), ("title", ""), ("body", "寫了很多")],
        &[],
    )
    .await;
    assert!(empty.status == 400 && empty.text().contains("寫了很多</textarea>") && empty.text().contains("發布前要先寫標題"));
    let picture = png(40, 30);
    let form =
        [("kind", "article"), ("version", current.as_str()), ("do", "publish"), ("title", "第一篇"), ("body", "內文"), ("cover_y", "20")];
    let published = send_form(&site, &path, &cookie, PAGE, &form, &[("cover_file", "a.png", &picture)]).await;
    assert_eq!((published.status, published.header("location")), (303, format!("/blog/post/{id}").as_str()));
    let page = site.get(&format!("/blog/post/{id}")).await.text();
    assert!(page.contains("第一篇") && page.contains("<span class=\"cover\"><img src=\"/img/"), "{page}");

    // Changes to something published wait as a draft, and going back to the same text drops it.
    let current = version(&site.get_as(&path, &cookie).await.text());
    let changed =
        send_form(&site, &path, &cookie, SCRIPT, &[("version", &current), ("title", "改過的"), ("body", "內文")], &[]).await.json();
    assert_eq!((changed["draft"].as_bool(), changed["published"].as_bool()), (Some(true), Some(true)));
    assert!(site.get("/blog").await.text().contains("第一篇"));
    assert!(site.get_as("/admin/posts", &cookie).await.text().contains("有沒發布的修改"));
    let discarded = send_form(&site, &path, &cookie, PAGE, &[("do", "discard")], &[]).await;
    assert_eq!(discarded.header("location"), format!("{path}?done=discarded"));
    assert!(site.get_as(&path, &cookie).await.text().contains("第一篇</textarea>"));

    // Taking it offline keeps the text and the date.
    let date = site.app.library().articles[0].post.published_at;
    let current = version(&site.get_as(&path, &cookie).await.text());
    let form = [("version", current.as_str()), ("do", "unpublish"), ("title", "下架前改的"), ("body", "內文")];
    assert_eq!(send_form(&site, &path, &cookie, PAGE, &form, &[]).await.status, 303);
    assert_eq!(site.get(&format!("/blog/post/{id}")).await.status, 404);
    let page = site.get_as(&path, &cookie).await.text();
    assert!(page.contains("下架前改的</textarea>"));
    send_form(&site, &path, &cookie, PAGE, &[("version", &version(&page)), ("do", "publish"), ("title", "回來了"), ("body", "內文")], &[])
        .await;
    assert_eq!(site.app.library().articles[0].post.published_at, date);

    // Deleting, and changing one's mind.
    assert_eq!(send_form(&site, &path, &cookie, PAGE, &[("do", "delete")], &[]).await.header("location"), "/admin/posts?done=deleted");
    assert!(site.app.library().articles.is_empty());
    let page = site.get_as("/admin/system", &cookie).await.text();
    let restore = Regex::new(r"/admin/system/restore/\d+").unwrap().find(&page).unwrap().as_str().to_owned();
    assert_eq!(site.post_as(&restore, "", &cookie).await.header("location"), format!("{path}?done=restored"));
    assert!(site.get_as(&path, &cookie).await.text().contains("回來了</textarea>"));
}

#[tokio::test]
async fn articles_in_a_collection() {
    let site = site();
    let cookie = site.sign_in().await;
    let [first, second, other] = ["第一章", "第二章", "不相關"].map(|title| site.publish(Kind::Article, fields(title, "內文")));
    let (first, second, other) = (first.await, second.await, other.await);
    let draft = "7d9f0c3e-9a3c-4a53-8f0e-0d6b8a1c2e3f";
    let saving = [("kind", "article"), ("version", "0-0"), ("title", "還在寫的一章"), ("body", "x")];
    assert_eq!(send_form(&site, &format!("/admin/edit/{draft}"), &cookie, SCRIPT, &saving, &[]).await.status, 200);

    let address = site.get_as("/admin/new/collection", &cookie).await.header("location").to_owned();
    let path = address.split('?').next().unwrap().to_owned();
    let id = path.rsplit('/').next().unwrap().to_owned();
    let page = site.get_as(&address, &cookie).await.text();
    assert!(page.contains("第一章") && page.contains("還在寫的一章") && !page.contains("name=\"document\""), "{page}");
    let open = version(&page);
    let base = [("kind", "collection"), ("version", open.as_str()), ("do", "publish"), ("title", "一套書")];
    let empty = send_form(&site, &path, &cookie, PAGE, &base, &[]).await;
    assert!(empty.status == 400 && empty.text().contains("至少一篇文章"));

    let picture = png(40, 30);
    let mut form = base.to_vec();
    form.extend([("members", second.as_str()), ("members", draft), ("members", first.as_str())]);
    let published = send_form(&site, &path, &cookie, PAGE, &form, &[("cover_file", "a.png", &picture)]).await;
    let public = format!("/blog/collections/{id}");
    assert_eq!((published.status, published.header("location")), (303, public.as_str()));

    let page = site.get(&public).await.text();
    let at = |page: &str, id: &str| page.find(&format!("href=\"/blog/post/{id}\""));
    assert!(at(&page, &second).unwrap() < at(&page, &first).unwrap(), "in the order of the owner");
    assert!(at(&page, &other).is_none() && !page.contains("還在寫的一章") && !page.contains(draft), "drafts stay hidden: {page}");
    assert!(page.contains("<span class=\"cover\"><img src=\"/img/") && page.contains("2 篇文章"), "{page}");
    assert_eq!(site.get(&format!("/c/{}x7k", &id[..8])).await.status, 200);
    assert_eq!(site.get(&format!("/blog/post/{id}")).await.status, 404);
    assert!(site.get("/sitemap.xml").await.text().contains(&public));
    assert!(!site.get("/feed.xml").await.text().contains("一套書"));
    let link = format!("href=\"{public}\"");
    for list in ["/blog", "/blog/collections", "/search?q=一套書", &format!("/blog/post/{first}")] {
        assert!(site.get(&list.replace("一套書", &encode("一套書"))).await.text().contains(&link), "{list}");
    }
    assert!(!site.get(&format!("/blog/post/{other}")).await.text().contains(&link));

    let page = site.get_as(&path, &cookie).await.text();
    let ticked = Regex::new("value=\"([^\"]+)\" checked").unwrap();
    assert_eq!(ticked.captures_iter(&page).map(|found| found[1].to_owned()).collect::<Vec<_>>(), [second.as_str(), draft, &first]);

    // What happens to an article shows in the collection at once.
    send_form(&site, &format!("/admin/edit/{second}"), &cookie, PAGE, &[("do", "delete")], &[]).await;
    let page = site.get(&public).await.text();
    assert!(at(&page, &second).is_none() && at(&page, &first).is_some());
}

#[tokio::test]
async fn the_owner_starts_from_the_lists() {
    let site = site();
    let cookie = site.sign_in().await;
    for (path, kinds) in
        [("/blog", &["article", "collection"][..]), ("/blog/collections", &["collection", "article"]), ("/projects", &["project"])]
    {
        let (theirs, own) = (site.get(path).await.text(), site.get_as(path, &cookie).await.text());
        assert!(!theirs.contains("/admin/new/"), "{path}");
        for kind in kinds {
            assert!(own.contains(&format!("href=\"/admin/new/{kind}\"")), "{path} {kind}");
        }
    }
}

#[tokio::test]
async fn earlier_versions() {
    let site = site();
    let cookie = site.sign_in().await;
    let id = site.publish(Kind::Project, fields("第一版", "一")).await;
    let path = format!("/admin/edit/{id}");
    let current = version(&site.get_as(&path, &cookie).await.text());
    send_form(&site, &path, &cookie, PAGE, &[("version", &current), ("do", "publish"), ("title", "第二版"), ("body", "二")], &[]).await;
    let list = site.get_as(&format!("/admin/history/{id}"), &cookie).await.text();
    let old = Regex::new(&format!("/admin/history/{id}/\\d+")).unwrap().find(&list).unwrap().as_str().to_owned();
    assert!(site.get_as(&old, &cookie).await.text().contains("第一版"));
    assert_eq!(site.post_as(&old, "", &cookie).await.header("location"), format!("{path}?done=revived"));
    assert!(site.get_as(&path, &cookie).await.text().contains("第一版</textarea>"));
    assert!(site.get(&format!("/projects/{id}")).await.text().contains("第二版"), "visitors see nothing of it");
}

#[tokio::test]
async fn uploads() {
    let site = site();
    let cookie = site.sign_in().await;
    let picture = png(3000, 1000);
    let answer = send_form(&site, "/admin/upload?kind=picture", &cookie, SCRIPT, &[], &[("file", "寬的.png", &picture)]).await.json();
    assert_eq!((answer["width"].as_i64(), answer["height"].as_i64()), (Some(2560), Some(853)), "{answer}");
    let url = answer["url"].as_str().unwrap();
    assert!(url.ends_with(".jpg"), "{url}");
    assert_eq!(site.get(url).await.header("content-type"), "image/jpeg");
    let id = site.publish(Kind::Article, Fields { title: "一".into(), cover: url.into(), ..Fields::default() }).await;
    let page = site.get(&format!("/blog/post/{id}")).await.text();
    let shown = Regex::new("/img/[^\" ]+").unwrap().find(&page).unwrap().as_str();
    let first = site.get(shown).await;
    assert_eq!((first.status, first.header("content-type")), (200, "image/jpeg"), "{shown}");
    let made = site.app.config.cache().join("img").join(url.rsplit('/').next().unwrap());
    let made = std::fs::read_dir(made).unwrap().next().unwrap().unwrap().path();
    std::fs::write(&made, "").unwrap();
    assert_eq!(site.get(shown).await.body, first.body, "a file left empty is made again");
    let wrong = send_form(&site, "/admin/upload?kind=picture", &cookie, SCRIPT, &[], &[("file", "a.png", b"<svg/>")]).await;
    assert_eq!((wrong.status, wrong.json()["error"].as_str()), (400, Some("這不是能用的圖片。請用 JPEG、PNG、WebP 或 GIF。")));
    assert_eq!(send_form(&site, "/admin/upload?kind=picture", &cookie, SCRIPT, &[], &[]).await.status, 400);
    let huge = vec![0; 35 * 1024 * 1024];
    let huge = send_form(&site, "/admin/upload?kind=document", &cookie, SCRIPT, &[], &[("file", "a.pdf", &huge)]).await;
    assert_eq!((huge.status, huge.json()["error"].as_str()), (413, Some("檔案太大了。")));
}

#[tokio::test]
async fn friends_and_their_order() {
    let site = site();
    let cookie = site.sign_in().await;
    for name in ["甲", "乙", "丙"] {
        let added = send_form(&site, "/admin/friends", &cookie, PAGE, &[("name", name), ("url", "https://example.com")], &[]).await;
        assert_eq!(added.header("location"), "/admin/friends?done=added");
    }
    let names = || site.app.library().friends.iter().map(|friend| friend.name.clone()).collect::<String>();
    let id = |name: &str| site.app.library().friends.iter().find(|friend| friend.name == name).unwrap().id.clone();
    assert_eq!(names(), "甲乙丙");
    site.post_as(&format!("/admin/friends/{}", id("丙")), "do=up", &cookie).await;
    assert_eq!(names(), "甲丙乙");
    site.post_as(&format!("/admin/friends/{}", id("乙")), "do=down", &cookie).await;
    assert_eq!(names(), "甲丙乙", "the last one stays last");
    site.post_as("/admin/friends/order", &format!("ids={},{},{}", id("乙"), id("甲"), id("丙")), &cookie).await;
    assert_eq!(names(), "乙甲丙");
    let wrong =
        send_form(&site, &format!("/admin/friends/{}", id("甲")), &cookie, PAGE, &[("name", "甲改"), ("url", "javascript:alert(1)")], &[])
            .await;
    assert!(wrong.status == 400 && wrong.text().contains("value=\"甲改\"") && wrong.text().contains("網址要用"));
    let picture = png(50, 90);
    let form = [("name", "甲改"), ("url", "https://a.example"), ("avatar_y", "10"), ("do", "save")];
    send_form(&site, &format!("/admin/friends/{}", id("甲")), &cookie, PAGE, &form, &[("avatar_file", "a.png", &picture)]).await;
    let friend = site.app.library().friends[1].clone();
    assert!(friend.name == "甲改" && friend.avatar.starts_with("/uploads/") && friend.crop.y == 50.0);
    site.post_as(&format!("/admin/friends/{}", id("丙")), "do=delete", &cookie).await;
    assert_eq!(names(), "乙甲改");
}

#[tokio::test]
async fn songs() {
    let site = site();
    let cookie = site.sign_in().await;
    let files: [(&str, &str, &[u8]); 3] =
        [("songs", "春日影.mp3", b"ID3 one"), ("songs", "同一首.mp3", b"ID3 one"), ("songs", "影色舞.mp3", b"ID3 two")];
    let added = send_form(&site, "/admin/music", &cookie, PAGE, &[], &files).await;
    assert_eq!(added.header("location"), "/admin/music?done=added");
    let titles = || site.app.library().tracks.iter().map(|track| track.title.clone()).collect::<Vec<_>>();
    assert_eq!(titles(), ["春日影", "影色舞"]);
    let keys = |page: Answer| page.text().matches("data-do=\"toggle\"").count();
    assert_eq!((keys(site.get("/").await), keys(site.get("/about").await)), (2, 1), "in the corner, and on the front page as well");
    let id = site.app.library().tracks[0].id.clone();
    site.post_as(&format!("/admin/music/{id}"), "do=rename&title=Haruhikage", &cookie).await;
    site.post_as(&format!("/admin/music/{id}"), "do=down", &cookie).await;
    assert_eq!(titles(), ["影色舞", "Haruhikage"]);
    site.post_as(&format!("/admin/music/{id}"), "do=delete", &cookie).await;
    assert_eq!(titles(), ["影色舞"]);
    let wrong = send_form(&site, "/admin/music", &cookie, PAGE, &[], &[("songs", "a.mp3", b"nothing")]).await;
    assert!(wrong.status == 400 && wrong.text().contains("a.mp3：這不是 MP3 檔案。"));
}

#[tokio::test]
async fn the_profile() {
    let site = site();
    let cookie = site.sign_in().await;
    let drawn = site.get("/").await.text();
    assert!(
        drawn.contains("<a class=\"mark\" href=\"/\"><svg") && drawn.contains(r#"<span class="quiet">Baihu Personal Website</span></a>"#)
    );
    let form = "site_name=S&name=N&introduction=%E5%97%A8&quote=&tags=a%2Cb&update_title=&update_text=&\
        story=%23%20%E5%97%A8%0D%0A%0D%0A%23%23%20A%0D%0A%0D%0A**x**&avatar_messages=one%0D%0Atwo&social_name=GitHub&social_url=https%3A%2F%2Fgithub.com%2Fx&social_name=&social_url=";
    assert_eq!(site.post_as("/admin/profile", form, &cookie).await.header("location"), "/admin/profile?done=saved");
    let saved = site.app.library().site.clone();
    assert_eq!((saved.introduction.as_str(), saved.story()), ("嗨", "# 嗨\n\n## A\n\n**x**"));
    assert_eq!((saved.tags.len(), saved.avatar_messages.len(), saved.socials.len()), (2, 2, 1));
    let renamed = site.get("/about").await.text();
    assert!(renamed.contains("<strong>x</strong>") && renamed.contains(r#"<a class="mark" href="/">S</a>"#));
    let wrong = site.post_as("/admin/profile", "site_name=S&name=&story=kept", &cookie).await;
    assert!(wrong.status == 400 && wrong.text().contains("kept</textarea>"));
    let long = format!("site_name=S&name=N&story={}", "x".repeat(100_001));
    assert!(site.post_as("/admin/profile", &long, &cookie).await.text().contains("自我介紹"));
    assert_eq!(site.app.library().site, saved);
}

#[tokio::test]
async fn the_front_page_has_three_pages() {
    let site = site();
    let parts = |page: &str| {
        let whole = Regex::new(r#"<(?:section|div|aside) class="([a-z .]+)"[^>]* data-page"#).unwrap();
        whole.captures_iter(page).map(|found| found[1].to_owned()).collect::<Vec<_>>()
    };
    let page = site.get("/").await.text();
    assert_eq!(parts(&page), ["person page", "introduction page", "page"]);
    assert!(page.contains("class=\"page\" id=\"latest\" data-page"));
    assert_eq!(page.matches("<footer class=\"bottom\"").count(), 1);
    assert!(page.contains("</footer></div></main>"), "the footer belongs to the last page");
    let about = site.get("/about").await.text();
    assert_eq!(parts(&about), ["side person", "stage story"], "what phones show one after the other");
    assert_eq!(about.matches("class=\"down\" href=\"#story\"").count(), 1);
    for (from, to) in [("person", "introduction"), ("introduction", "latest")] {
        let [start, end] = [format!("class=\"{from} page"), format!("id=\"{to}\"")].map(|at| page.find(&at).unwrap());
        assert!(page[start..end].contains(&format!("href=\"#{to}\"")), "from {from} on to {to}");
    }
    let cookie = site.sign_in().await;
    assert_eq!(site.post_as("/admin/profile", "site_name=S&name=N&story=", &cookie).await.status, 303);
    let page = site.get("/").await.text();
    assert_eq!(parts(&page), ["person page", "page"], "nothing to introduce, no empty page");
    assert!(page.contains("href=\"#latest\""));
}

#[tokio::test]
async fn the_page_about_the_owner() {
    let site = site();
    let cookie = site.sign_in().await;
    let write = async |story: &str| {
        let form = format!("site_name=S&name=N&introduction={}&tags=c%2Cd&story={}", encode("自己打的，照樣"), encode(story));
        assert_eq!(site.post_as("/admin/profile", &form, &cookie).await.status, 303);
        site.get("/about").await.text()
    };
    let begun = site.get("/about").await.text();
    assert!(
        begun.contains("<div class=\"card\"><pre class=\"shell\">") && begun.contains("<div class=\"projects\"><article class=\"card\">")
    );
    assert!(!begun.contains("經歷"));

    let words = "喜歡動手做，也喜歡把想法變成作品。";
    let about = write(&format!("# {words}\n\n#a #b\n\n暱稱：baihu\n興趣：好玩就好\n\n**還有**這些\n\n```console\n$ ls\n```")).await;
    for part in [
        "<div class=\"stage story\" id=\"story\" data-page tabindex=\"0\" role=\"region\"",
        "<p class=\"statement\"><span>喜歡動手做，</span><span>也喜歡把想法變成作品。</span></p><p class=\"words\"><span>#a</span><span>#b</span></p>",
        "<div class=\"card prose\"><p>暱稱：baihu<br>興趣：好玩就好</p><p><strong>還有</strong>這些</p></div>",
    ] {
        assert_eq!(about.matches(part).count(), 1, "{part}");
    }
    let front = site.get("/").await.text();
    let own = "<p class=\"statement\"><span>自己打的，</span><span>照樣</span></p><p class=\"words\"><span>#c</span><span>#d</span></p>";
    assert!(front.contains(own) && front.contains("<a href=\"/about#story\">更多關於我</a>"));
    assert!(!front.contains("喜歡動手做") && !front.contains("class=\"shell\""), "the front page has words of its own");

    let about = write("## 甲\n\n<p align=\"center\" onclick=\"x()\">中</p>\n<script>alert(1)</script>\n\n<!-- 給自己看的 -->").await;
    assert!(about.contains("<p align=\"center\">中</p>") && !about.contains("alert(1)") && !about.contains("給自己"));
    let about = write(&format!("# {}", words.repeat(3))).await;
    assert!(about.contains(&format!("<p class=\"statement\" data-long><span>{}</span></p>", words.repeat(3))));
    let about = write("").await;
    assert!(about.contains("還沒寫。") && !about.contains("statement"));
}

/// The program next to the code saves in place, and is told what there is to show from GitHub.
#[tokio::test]
async fn numbers_from_github() {
    let site = site();
    let cookie = site.sign_in().await;
    let figures = serde_json::json!({ "someone": {
        "numbers": [["過去一年貢獻", "1,327"]], "languages": [["Rust", 64.9]], "days": "0012340", "until": 20443, "asked_at": crate::now(),
    } });
    let sql = "INSERT INTO settings (key, value, saved_at) VALUES ('github', ?1, 0)";
    site.app.db.write_now(|c| c.execute(sql, [figures.to_string()]).map(drop)).unwrap();
    let story = "## 甲\n\n```github\nSomeone\n```";
    let saved = send_form(&site, "/admin/profile", &cookie, SCRIPT, &[("site_name", "S"), ("name", "N"), ("story", story)], &[]).await;
    let answer: serde_json::Value = serde_json::from_slice(&saved.body).unwrap();
    assert_eq!(answer["done"], "saved");
    let drawn = answer["github"]["someone"].as_str().unwrap();
    assert!(drawn.contains("<dd>1,327</dd>") && drawn.contains("<path data-busy=\"4\""), "{drawn}");
    assert!(site.get("/about").await.text().contains(drawn));
    assert!(site.get_as("/admin/profile", &cookie).await.text().contains("<template data-github=\"someone\">"));
}

#[tokio::test]
async fn the_wallpaper() {
    let site = site();
    let cookie = site.sign_in().await;
    let styles = || site.app.library().styles.0.clone();
    let plain = site.get("/").await.text();
    assert!(plain.contains("<div class=\"wall own\"") && !plain.contains(" data-wall"));
    let before = styles();
    let form = "/admin/wallpaper";

    let sunset = painted(1600, 900, [214, 130, 90]);
    let one =
        send_form(&site, form, &cookie, PAGE, &[("screen", "computer"), ("colours", "1")], &[("computer_file", "a.png", &sunset)]).await;
    assert_eq!(one.header("location"), "/admin/wallpaper?screen=computer&done=saved");
    let saved = site.app.library().wallpaper.clone().unwrap();
    assert!(!saved.computer.borrowed && saved.phone.borrowed && saved.colours);
    assert_eq!(saved.computer.url, saved.phone.url, "a phone without its own shows that of the computer");
    let page = site.get("/").await.text();
    assert!(page.contains(" data-wall") && page.contains("<source media=\"(max-width: 759px)\"") && !page.contains("wall own"));
    assert!(!site.get("/panel").await.text().contains("class=\"wall"), "some pages stand for themselves");
    assert!(!site.get_as(form, &cookie).await.text().contains("class=\"wall"));
    assert_ne!(styles(), before, "other colours, another address");

    let forest = painted(900, 1700, [40, 96, 60]);
    let (url, chosen) = (saved.computer.url, [("computer_x", "20"), ("computer_y", "80"), ("computer_scale", "1.5")]);
    let values = [&[("screen", "phone"), ("computer", url.as_str())][..], &chosen].concat();
    let both = send_form(&site, form, &cookie, PAGE, &values, &[("phone_file", "b.png", &forest)]).await;
    assert_eq!(both.header("location"), "/admin/wallpaper?screen=phone&done=saved", "it stays with the phone");
    let saved = site.app.library().wallpaper.clone().unwrap();
    assert!(saved.computer.url == url && saved.phone.url != url && !saved.phone.borrowed && !saved.colours);
    assert_eq!((saved.computer.x, saved.computer.y, saved.computer.scale), (20.0, 80.0, 1.5));
    let page = site.get_as("/admin/wallpaper?screen=phone", &cookie).await.text();
    assert!(page.contains("value=\"phone\" checked") && page.contains(&saved.phone.url) && page.contains(&url));

    let wrong = send_form(&site, form, &cookie, PAGE, &values, &[("phone_file", "b.png", b"nothing")]).await;
    assert!(wrong.status == 400 && wrong.text().contains("這不是能用的圖片"));
    for address in ["https://example.com/a.png", "/uploads/nothing.png", "/uploads/../data/baihu.db"] {
        assert_eq!(send_form(&site, form, &cookie, PAGE, &[("computer", address)], &[]).await.status, 400, "{address}");
    }
    assert_eq!(site.app.library().wallpaper.as_ref(), Some(&saved), "what cannot be used changes nothing");

    let gone = [("computer", url.as_str()), ("computer_remove", "1"), ("phone", &saved.phone.url), ("phone_remove", "1"), ("colours", "1")];
    assert_eq!(send_form(&site, form, &cookie, PAGE, &gone, &[]).await.status, 303);
    assert!(site.app.library().wallpaper.is_none());
    assert!(site.get("/").await.text().contains("wall own") && styles() == before);
}

#[tokio::test]
async fn answering_messages() {
    let site = site();
    let cookie = site.sign_in().await;
    site.post("/guestbook", "name=a&message=hello+there&mood=").await;
    let page = site.get_as("/admin/guestbook", &cookie).await.text();
    let form = Regex::new(r#"/admin/guestbook/[^"]+"#).unwrap().find(&page).unwrap().as_str().replace("&amp;", "&");
    assert_eq!(site.post_as(&form, "do=reply&reply=%E8%AC%9D%E8%AC%9D", &cookie).await.status, 303);
    assert!(site.get("/guestbook").await.text().contains("<blockquote><p>謝謝</p>"));
    site.post_as(&form, "do=delete", &cookie).await;
    assert!(!site.get("/guestbook").await.text().contains("hello there"));
    assert_eq!(site.post_as(&form, "do=delete", &cookie).await.status, 404);
}

#[tokio::test]
async fn backups_and_devices() {
    let site = site();
    let (here, there) = (site.sign_in().await, site.sign_in().await);
    assert_eq!(site.post_as("/admin/system/backup", "", &here).await.status, 303);
    let page = site.get_as("/admin/system", &here).await.text();
    let file = Regex::new(r"/admin/system/backup/[0-9-]+\.db").unwrap().find(&page).unwrap().as_str().to_owned();
    let backup = site.get_as(&file, &here).await;
    assert!(backup.body.starts_with(b"SQLite format 3") && backup.header("content-disposition").starts_with("attachment"));
    assert_eq!(site.get_as("/admin/system/backup/..%2Fbaihu.db", &here).await.status, 404);
    assert_eq!(page.matches("就是這裡").count(), 1);
    site.post_as("/admin/system/sessions", "do=others", &here).await;
    assert_eq!(site.get_as("/admin", &there).await.status, 303);
    assert_eq!(site.get_as("/admin", &here).await.status, 200);
}

#[tokio::test]
async fn single_visits_can_be_followed() {
    let site = site();
    let cookie = site.sign_in().await;
    for path in ["/", "/about", "/"] {
        let body = format!(r#"{{"session":"tab-000001","opened":"{path}"}}"#);
        site.send(Request::post("/api/here").header("content-type", "application/json").body(Body::from(body)).unwrap()).await;
    }
    for days in [1, 7, 30, 90, 5] {
        let page = site.get_as(&format!("/admin/visits?days={days}"), &cookie).await.text();
        assert!(
            page.contains("<b>3</b> 次瀏覽") && page.contains("<b>2</b> 次是同一個 IP") && page.contains("/admin/visits/log?ip=127.0.0.1"),
            "{days}"
        );
    }
    let log = site.get_as("/admin/visits/log?ip=127.0.0.1", &cookie).await.text();
    assert_eq!(log.matches("<tr>").count(), 4, "a heading and three visits");
    assert!(site.get_as("/admin/visits/log?ip=1.2.3.4", &cookie).await.text().contains("還沒有紀錄"));
}
