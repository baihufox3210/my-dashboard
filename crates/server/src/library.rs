//! Everything public, kept in memory and rebuilt after each change in the admin, so pages are
//! made without touching the database.

use crate::config::Config;
use crate::db::Db;
use crate::db::content::{self, Friend, Site, Track, Upload, upload_name};
use crate::db::posts::{self, Kind, Post};
use crate::error::Result;
use crate::figures;
use crate::media::font::Subset;
use crate::media::pictures::Variant;
use crate::media::{font, pictures};
use crate::pages::figures::draw;
use crate::wallpaper::{self, Wall, Wallpaper};
use baihu_core::achievements::BIG_WORDS;
use baihu_core::crop::{COVER_RATIO, Crop};
use baihu_core::markdown::{self, Heading, Options, Picture};
use baihu_core::story::{self, Story};
use baihu_core::text::{self, Stats};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

const INLINE_WIDTHS: [u32; 3] = [640, 1280, 1920];
const COVER_WIDTHS: [u32; 4] = [640, 1280, 1920, 2560];
/// How much of the introduction the front page shows; the rest is one link away.
const STATEMENT: usize = 120;

/// Titles that are part of the pages themselves; their characters go into the title font.
const FIXED_TITLES: &str = "自動昼夜端末文章作品朋友關於留言近況搜尋登入管理全部篇件位則找不到這一頁現在興趣網站怎麼做的隱私出處年月日總覽流量音樂個人資料系統草稿新增編輯設定會記錄用最造訪看目呢，。？！、：「」（）…與還沒寫完回兩週瀏半來發布了什舊版本刪掉和中裝置備份程式客紀面地區從哪裡源器業加其他標籤簡單介紹我點問題桌畫事だちわたし伝板検索達成証明書閉じるメニュー放進";

pub struct Entry {
    pub post: Post,
    pub html: String,
    pub headings: Vec<Heading>,
    pub excerpt: String,
    pub stats: Stats,
    /// Lower-case text for searching.
    haystack: String,
}

impl Entry {
    pub fn path(&self) -> String {
        format!("{}/{}", self.post.kind.path(), self.post.id)
    }

    pub fn cover(&self) -> Option<&str> {
        Some(self.post.fields.cover.as_str()).filter(|cover| !cover.is_empty())
    }

    /// First eight digits of the id, which short share links start with.
    pub fn short_id(&self) -> String {
        self.post.id.chars().filter(|c| *c != '-').take(8).collect::<String>().to_lowercase()
    }
}

/// A picture cut to a frame. `style` is set when the browser has to do the cutting.
#[derive(Clone, Debug, Default)]
pub struct Framed {
    pub src: String,
    pub srcset: String,
    pub style: String,
}

/// Adds a proof to picture addresses, so nobody can make the server draw arbitrary sizes.
#[derive(Clone)]
pub struct Signer(Arc<str>);

impl Signer {
    pub fn new(secret: &str) -> Self {
        Self(secret.into())
    }

    fn sign(&self, file: &str, name: &str) -> String {
        let inner = Sha256::digest(format!("{}|{file}|{name}", self.0));
        Sha256::digest([self.0.as_bytes(), &inner[..]].concat()).iter().take(6).map(|byte| format!("{byte:02x}")).collect()
    }

    pub fn address(&self, upload: &Upload, variant: Variant) -> String {
        let name = format!("{}.{}", variant.key(), if upload.opaque { "jpg" } else { "webp" });
        format!("/img/{}/{}-{name}", upload.name, self.sign(&upload.name, &name))
    }

    /// Reads the last part of a picture's address back, if it was made here.
    pub fn check(&self, file: &str, name: &str) -> Option<Variant> {
        let (signature, name) = name.split_once('-')?;
        let (key, _) = name.rsplit_once('.').filter(|_| self.sign(file, name) == signature)?;
        Variant::parse(key)
    }
}

pub struct Library {
    pub site: Site,
    pub articles: Vec<Entry>,
    pub projects: Vec<Entry>,
    pub collections: Vec<Entry>,
    pub friends: Vec<Friend>,
    pub tracks: Vec<Track>,
    pub uploads: HashMap<String, Upload>,
    /// The introduction as it stands on the front page, in large letters, and what is new.
    pub statement: String,
    pub update: String,
    /// The page about the owner.
    pub story: Story,
    /// What there is to show about accounts on GitHub, by their names in small letters.
    pub accounts: BTreeMap<String, String>,
    pub wallpaper: Option<Wallpaper>,
    /// How pages show the wallpaper.
    pub wall: Option<Wall>,
    pub font: Subset,
    /// The style sheet, compressed, and the hash that is part of its address.
    pub styles: (String, Vec<u8>),
    pub signer: Signer,
}

pub struct Hit<'a> {
    pub entry: &'a Entry,
    pub snippet: String,
}

impl Library {
    pub fn load(db: &Db, signer: &Signer, config: &Config) -> Result<Self> {
        let (site, posts, friends, tracks, mut uploads, wallpaper) = db.read_now(|c| {
            Ok((content::site(c)?, posts::all(c)?, content::friends(c)?, content::tracks(c)?, content::uploads(c)?, wallpaper::load(c)?))
        })?;
        let figures = db.read_now(figures::load)?;
        let accounts = figures.iter().map(|(login, figures)| (login.clone(), draw(figures))).collect();
        for upload in uploads.values_mut().filter(|upload| upload.mime.starts_with("image/")) {
            upload.opaque = pictures::opaque(&config.uploads.join(&upload.name));
        }
        let picture = |url: &str| inline(&uploads, signer, url);
        let options = Options { site: &config.site_url, picture: &picture };
        let story =
            Story::read(site.story(), &story::Options { page: Options { ..options }, github: &|login| figures_of(&accounts, login) });
        let (mut articles, mut projects, mut collections) = (Vec::new(), Vec::new(), Vec::new());
        for post in posts {
            let page = markdown::render(&post.fields.body, &options);
            let plain = markdown::plain(&post.fields.body);
            let f = &post.fields;
            let entry = Entry {
                excerpt: if f.summary.is_empty() { markdown::excerpt(&f.body, 110) } else { f.summary.clone() },
                stats: text::stats(&plain),
                haystack: [&f.title, &f.category, &f.tags.join(" "), &f.summary, &f.seo_title, &plain]
                    .map(|part| part.to_lowercase())
                    .join("\n"),
                html: page.html,
                headings: page.headings,
                post,
            };
            match entry.post.kind {
                Kind::Article => articles.push(entry),
                Kind::Project => projects.push(entry),
                Kind::Collection => collections.push(entry),
            }
        }
        let statement = text::shorten(&text::squeeze(&site.introduction), STATEMENT);
        let update = markdown::render(&site.update_text, &options);
        let own = story.titles();
        let mut titles: Vec<&str> = vec![FIXED_TITLES, BIG_WORDS, &site.site_name, &site.name, &site.quote, &site.update_title, &statement];
        titles.extend(own.iter().map(String::as_str).chain(update.headings.iter().map(|heading| heading.text.as_str())));
        titles.extend(figures.values().flat_map(|figures| &figures.numbers).map(|(_, number)| number.as_str()));
        for entry in articles.iter().chain(&projects).chain(&collections) {
            let f = &entry.post.fields;
            titles.extend([&f.title, &f.category].into_iter().chain(&f.tags).map(String::as_str));
            titles.extend(entry.headings.iter().map(|heading| heading.text.as_str()));
        }
        titles.extend(friends.iter().map(|friend| friend.name.as_str()));
        let font = Subset::new(titles.into_iter().map(str::to_owned))?;
        let css = stylesheet(&font.hash, wallpaper.as_ref());
        let styles = (font::hash(css.as_bytes()), crate::assets::pack(css.as_bytes(), 9));
        let wall = wallpaper.as_ref().map(|wallpaper| wallpaper::wall(wallpaper, &uploads, signer));
        Ok(Self {
            articles,
            projects,
            collections,
            friends,
            tracks,
            statement,
            update: update.html,
            story,
            accounts,
            wallpaper,
            wall,
            font,
            styles,
            signer: signer.clone(),
            uploads,
            site,
        })
    }

    pub fn entries(&self) -> impl Iterator<Item = &Entry> {
        self.articles.iter().chain(&self.projects).chain(&self.collections)
    }

    pub fn list(&self, kind: Kind) -> &[Entry] {
        match kind {
            Kind::Article => &self.articles,
            Kind::Project => &self.projects,
            Kind::Collection => &self.collections,
        }
    }

    /// The published articles in a collection, in the order of the owner.
    pub fn members(&self, collection: &Entry) -> Vec<&Entry> {
        collection.post.fields.members.iter().filter_map(|id| self.find(Kind::Article, id)).collect()
    }

    /// The collections an article is in.
    pub fn collected_in(&self, id: &str) -> impl Iterator<Item = &Entry> {
        self.collections.iter().filter(move |entry| entry.post.fields.members.iter().any(|member| member == id))
    }

    pub fn find(&self, kind: Kind, id: &str) -> Option<&Entry> {
        self.list(kind).iter().find(|entry| entry.post.id == id)
    }

    /// Short links are the first eight digits of the id and up to eight more characters that
    /// change with every copy, so chat apps fetch a fresh preview.
    pub fn find_short(&self, kind: Kind, code: &str) -> Option<&Entry> {
        let valid = (8..=16).contains(&code.len()) && code.bytes().all(|b| b.is_ascii_alphanumeric());
        let key = code.get(..8).filter(|_| valid)?.to_lowercase();
        self.list(kind).iter().find(|entry| entry.short_id() == key)
    }

    pub fn inline(&self, url: &str) -> Option<Picture> {
        inline(&self.uploads, &self.signer, url)
    }

    /// Renders text that is not published, the way it will look when it is.
    pub fn render(&self, source: &str, site_url: &str) -> markdown::Page {
        markdown::render(source, &Options { site: site_url, picture: &|url| self.inline(url) })
    }

    /// The same for the introduction. Accounts that nothing is known about say so here.
    pub fn introduction(&self, source: &str, site_url: &str) -> Story {
        let github = |login: &str| Some(figures_of(&self.accounts, login).unwrap_or_else(|| story::unknown(login)));
        Story::read(source, &story::Options { page: Options { site: site_url, picture: &|url| self.inline(url) }, github: &github })
    }

    pub fn cover(&self, entry: &Entry) -> Option<Framed> {
        entry.cover().map(|url| self.framed(url, entry.post.fields.crop(), COVER_RATIO, &COVER_WIDTHS))
    }

    pub fn avatar(&self, url: &str, crop: Crop, size: u32) -> Option<Framed> {
        (!url.is_empty()).then(|| self.framed(url, crop, 1.0, &[size, size * 2]))
    }

    fn framed(&self, url: &str, crop: Crop, ratio: f64, widths: &[u32]) -> Framed {
        let upload =
            upload_name(url).and_then(|name| self.uploads.get(name)).filter(|upload| !upload.animated && pictures::resizable(&upload.mime));
        let Some(upload) = upload else {
            return Framed { src: url.to_owned(), srcset: String::new(), style: crop.style() };
        };
        let widest = crop.region(upload.width.into(), upload.height.into(), ratio)[2].round() as u32;
        let mut widths: Vec<u32> = widths.iter().map(|width| (*width).min(widest.max(1))).collect();
        widths.dedup();
        let address = |width: u32| self.signer.address(upload, Variant { width, frame: Some((crop, ratio)) });
        Framed {
            src: address(widths[widths.len() / 2]),
            srcset: widths.iter().map(|width| format!("{} {width}w", address(*width))).collect::<Vec<_>>().join(", "),
            style: String::new(),
        }
    }

    /// The preview picture of a post. The version changes with everything that is in the picture.
    pub fn card_address(&self, entry: &Entry) -> String {
        let f = &entry.post.fields;
        let parts = format!("{}|{}|{}|{}|{}", f.title, f.cover, f.cover_x, f.cover_y, self.site.site_name);
        format!("/card/{}/{}.jpg", entry.post.id, font::hash(parts.as_bytes()))
    }

    /// Posts that contain every word of the query, best matches first.
    pub fn search(&self, query: &str) -> Vec<Hit<'_>> {
        let words: Vec<String> = query.to_lowercase().split_whitespace().take(8).map(Into::into).collect();
        if words.is_empty() {
            return Vec::new();
        }
        let mut hits: Vec<(usize, i64, Hit)> = self
            .entries()
            .filter(|entry| words.iter().all(|word| entry.haystack.contains(word.as_str())))
            .map(|entry| {
                let f = &entry.post.fields;
                let (title, labels) = (f.title.to_lowercase(), format!("{} {}", f.category, f.tags.join(" ")).to_lowercase());
                let score = words
                    .iter()
                    .map(|word| 10 * usize::from(title.contains(word.as_str())) + 4 * usize::from(labels.contains(word.as_str())))
                    .sum();
                (
                    score,
                    entry.post.published_at,
                    Hit { entry, snippet: snippet(&f.body, &words).unwrap_or_else(|| text::shorten(&entry.excerpt, 70)) },
                )
            })
            .collect();
        hits.sort_by_key(|(score, at, _)| std::cmp::Reverse((*score, *at)));
        hits.into_iter().map(|(.., hit)| hit).collect()
    }

    /// How often each category is used, most used first.
    pub fn categories(&self, kind: Kind) -> Vec<(&str, usize)> {
        count(self.list(kind).iter().map(|entry| entry.post.fields.category.as_str()))
    }

    pub fn tags(&self, kind: Kind) -> Vec<(&str, usize)> {
        count(self.list(kind).iter().flat_map(|entry| entry.post.fields.tags.iter().map(String::as_str)))
    }

    /// When anything public last changed.
    pub fn changed(&self) -> Option<i64> {
        self.entries().map(|entry| entry.post.updated_at).max()
    }
}

fn figures_of(accounts: &BTreeMap<String, String>, login: &str) -> Option<String> {
    accounts.get(&login.to_ascii_lowercase()).cloned()
}

fn count<'a>(names: impl Iterator<Item = &'a str>) -> Vec<(&'a str, usize)> {
    let mut counts: Vec<(&str, usize)> = Vec::new();
    for name in names.filter(|name| !name.is_empty()) {
        match counts.iter_mut().find(|(other, _)| *other == name) {
            Some((_, count)) => *count += 1,
            None => counts.push((name, 1)),
        }
    }
    counts.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
    counts
}

fn inline(uploads: &HashMap<String, Upload>, signer: &Signer, url: &str) -> Option<Picture> {
    let upload = uploads.get(upload_name(url)?)?;
    let mut picture = Picture { src: url.to_owned(), srcset: String::new(), width: upload.width, height: upload.height };
    if !upload.animated && pictures::resizable(&upload.mime) && upload.width > INLINE_WIDTHS[0] {
        let widths = INLINE_WIDTHS
            .into_iter()
            .filter(|width| *width < upload.width)
            .chain((upload.width <= INLINE_WIDTHS[2]).then_some(upload.width));
        let address = |width| signer.address(upload, Variant { width, frame: None });
        picture.srcset = widths.map(|width| format!("{} {width}w", address(width))).collect::<Vec<_>>().join(", ");
        picture.src = address(INLINE_WIDTHS[1].min(upload.width));
    }
    Some(picture)
}

/// The words around the first match in the text. Spoilers stay hidden.
fn snippet(body: &str, words: &[String]) -> Option<String> {
    let plain = text::squeeze(&markdown::plain(body));
    let lower = plain.to_lowercase();
    let at = words.iter().filter_map(|word| lower.find(word.as_str())).min()?;
    // Lower-casing keeps the number of characters the same for the scripts used here.
    let start = lower[..at].chars().count().saturating_sub(18);
    let part: String = plain.chars().skip(start).take(80).collect();
    let more = plain.chars().count() > start + 80;
    Some(format!("{}{}{}", if start > 0 { "…" } else { "" }, part.trim(), if more { "…" } else { "" }))
}

/// The style sheet with the four skies and the current title font filled in.
fn stylesheet(font: &str, wallpaper: Option<&Wallpaper>) -> String {
    let mut css = format!("@font-face{{font-family:Title;src:url(/font/{font}.ttf) format(\"truetype\");font-display:swap}}\n");
    css.push_str(&wallpaper::styles(wallpaper));
    css.push_str(crate::assets::STYLES);
    css
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::posts::Fields;

    fn library(posts: &[(&str, Kind, Fields)]) -> Library {
        let (db, directory) = (crate::testing::database(), crate::testing::directory());
        let config = Config::from_values(&directory, |_| None).unwrap();
        std::fs::create_dir_all(&config.uploads).unwrap();
        std::fs::write(config.uploads.join("big.webp"), b"RIFF\0\0\0\0WEBPVP8 ").unwrap();
        db.write_now(|c| {
            for (index, (id, kind, fields)) in posts.iter().enumerate() {
                posts::publish(c, id, *kind, fields.clone(), index as i64)?;
            }
            content::add_upload(
                c,
                &Upload { name: "big.webp".into(), mime: "image/webp".into(), width: 2560, height: 1440, ..Upload::default() },
            )?;
            content::add_upload(
                c,
                &Upload { name: "move.gif".into(), mime: "image/gif".into(), width: 900, height: 500, animated: true, ..Upload::default() },
            )
        })
        .unwrap();
        Library::load(&db, &Signer::new("secret"), &config).unwrap()
    }

    fn article(title: &str, body: &str) -> Fields {
        Fields { title: title.into(), body: body.into(), category: "程式".into(), tags: vec!["Rust".into()], ..Fields::default() }
    }

    #[test]
    fn searches_chinese_and_words() {
        let library = library(&[
            ("a", Kind::Article, article("116 成大資工特選心得", "面試那天下雨，**題目**不難。||答案是四十二||")),
            ("b", Kind::Article, article("寫 bot", "成大旁邊的咖啡廳很好寫程式，Rust 也很好玩。")),
            ("c", Kind::Project, Fields { summary: "會叫你去睡覺".into(), ..article("機器人", "") }),
        ]);
        let titles = |query: &str| library.search(query).into_iter().map(|hit| hit.entry.post.id.clone()).collect::<Vec<_>>();
        assert_eq!(titles("成大"), ["a", "b"], "titles count more");
        assert_eq!(titles("成大 咖啡"), ["b"]);
        assert_eq!(titles("rust").len(), 3);
        assert_eq!(titles("四十二"), Vec::<String>::new(), "spoilers cannot be searched out");
        assert_eq!(titles("  "), Vec::<String>::new());
        assert!(library.search("題目")[0].snippet.contains("題目不難"));
    }

    #[test]
    fn short_links() {
        let id = "84c1ecb2-7670-4d0c-9519-170cbb1a1bb8";
        let library = library(&[(id, Kind::Article, article("一", "二"))]);
        for code in ["84c1ecb2", "84c1ecb2xyz", "84C1ECB2abc12345"] {
            assert!(library.find_short(Kind::Article, code).is_some(), "{code}");
        }
        for code in ["84c1ecb", "84c1ecb2xyz123456", "84c1ecb3", "84c1ecb2/..", ""] {
            assert!(library.find_short(Kind::Article, code).is_none(), "{code}");
        }
        assert!(library.find_short(Kind::Project, "84c1ecb2").is_none());
    }

    #[test]
    fn picture_addresses_are_signed() {
        let signer = Signer::new("secret");
        let crop = Crop::new(50.0, 100.0, 1.5);
        for opaque in [true, false] {
            let upload = Upload { name: "a.webp".into(), opaque, ..Upload::default() };
            for variant in [Variant { width: 640, frame: None }, Variant { width: 640, frame: Some((crop, 4.0)) }] {
                let address = signer.address(&upload, variant);
                let name = address.strip_prefix("/img/a.webp/").unwrap();
                assert_eq!(signer.check("a.webp", name), Some(variant));
                assert_eq!(signer.check("b.webp", name), None);
                assert_eq!(signer.check("a.webp", &name.replace("w640", "w9000")), None);
                assert_eq!(signer.check("a.webp", &format!("{name}g")), None);
                assert_eq!(Signer::new("other").check("a.webp", name), None);
            }
        }
        for bad in ["", "-", "v2w640.jpg", "-v2w640.jpg"] {
            assert_eq!(signer.check("a.webp", bad), None, "{bad}");
        }
    }

    #[test]
    fn covers() {
        let with_cover = |cover: &str| Fields { cover: cover.into(), cover_y: 80.0, ..article("一", "二") };
        let library = library(&[
            ("a", Kind::Article, with_cover("/uploads/big.webp")),
            ("b", Kind::Article, with_cover("/uploads/move.gif")),
            ("c", Kind::Article, article("三", "![](/uploads/big.webp)")),
        ]);
        let cover = |id: &str| library.cover(library.find(Kind::Article, id).unwrap());
        assert_eq!(cover("a").unwrap().srcset.matches("/img/big.webp/").count(), 4);
        let animated = cover("b").unwrap();
        assert_eq!(animated.src, "/uploads/move.gif");
        assert!(animated.style.contains("object-position:50.00% 80.00%"));
        assert!(cover("c").is_none());
        let html = &library.find(Kind::Article, "c").unwrap().html;
        assert!(html.contains("width=\"2560\" height=\"1440\" srcset=\"/img/big.webp/"), "{html}");
        assert!(html.contains("-v2w1920.jpg 1920w\""), "nothing shines through this one: {html}");
    }

    #[test]
    fn the_title_font_follows_the_titles() {
        let library = library(&[("a", Kind::Article, article("鳴潮", "# 椿"))]);
        assert_eq!(library.font.missing("鳴潮椿嵩"), "嵩");
        let css = String::from_utf8(crate::assets::unpack(&library.styles.1)).unwrap();
        assert!(css.contains(&library.font.hash) && css.contains("[data-sky=night]{--deep:#0e1630;--sky:#141d3a;--pale:#1d294e"));
    }
}
