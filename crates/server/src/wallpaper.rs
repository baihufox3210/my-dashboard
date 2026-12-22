//! The pictures behind the pages, one for computers and one for phones, and the colours the
//! site takes from them.

use crate::app::App;
use crate::config::Config;
use crate::db::content::{Upload, save_setting, setting, upload_name};
use crate::db::{Db, record};
use crate::error::{Error, Result};
use crate::library::Signer;
use crate::media::pictures::{self, Variant};
use baihu_core::colour::{Colour, Light, Tone};
use baihu_core::crop::{CENTER, Crop};
use baihu_core::sky::{Palette, Sky};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fmt::Write;
use std::sync::Arc;

const KEY: &str = "wallpaper";
/// Where the style sheet begins to treat a screen as a phone's.
pub const PHONES: &str = "(max-width: 759px)";
/// How wide the small versions are that pages offer.
const WIDTHS: [u32; 4] = [720, 1080, 1920, 2560];
/// How many pixels across a picture is looked at.
const LOOK: u32 = 96;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Device {
    Computer,
    Phone,
}

impl Device {
    pub const ALL: [Self; 2] = [Self::Computer, Self::Phone];

    /// The name of its fields in the form.
    pub fn key(self) -> &'static str {
        match self {
            Self::Computer => "computer",
            Self::Phone => "phone",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|device| device.key() == key)
    }

    /// Shape of a usual screen, as width over height.
    fn ratio(self) -> f64 {
        match self {
            Self::Computer => 16.0 / 9.0,
            Self::Phone => 9.0 / 17.0,
        }
    }
}

/// A picture, the part of it to show, and what that part looks like.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Screen {
    pub url: String,
    pub x: f64,
    pub y: f64,
    pub scale: f64,
    pub tone: Tone,
    /// The owner chose no picture for this screen, so it shows the one of the other.
    pub borrowed: bool,
}

impl Screen {
    pub fn crop(&self) -> Crop {
        Crop::new(self.x, self.y, self.scale)
    }

    /// Opens the picture and looks at it.
    pub fn new(config: &Config, device: Device, url: &str, crop: Crop) -> Result<Self> {
        let name = upload_name(url).ok_or_else(|| Error::invalid("桌布必須先上傳到這個網站。"))?;
        let bytes = std::fs::read(config.uploads.join(name)).map_err(|_| Error::invalid("找不到這張桌布的檔案，請再上傳一次。"))?;
        let part = Variant { width: LOOK, frame: Some((crop, device.ratio())) }.cut(&pictures::open(&bytes)?);
        let pixels: Vec<Colour> = part.to_rgb8().pixels().map(|pixel| Colour(pixel.0)).collect();
        Ok(Self {
            url: url.to_owned(),
            x: crop.x,
            y: crop.y,
            scale: crop.scale,
            tone: Tone::of(&pixels, part.width() as usize),
            borrowed: false,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Wallpaper {
    pub computer: Screen,
    pub phone: Screen,
    /// Whether the site takes its colours from the pictures.
    pub colours: bool,
}

impl Wallpaper {
    /// `None` when there is no picture for either of them.
    pub fn new(config: &Config, chosen: [(String, Crop); 2], colours: bool) -> Result<Option<Self>> {
        let Some(any) = chosen.iter().map(|(url, _)| url).find(|url| !url.is_empty()) else { return Ok(None) };
        let screen = |device: Device| {
            let (url, crop) = &chosen[device as usize];
            if url.is_empty() {
                Ok(Screen { borrowed: true, ..Screen::new(config, device, any, CENTER)? })
            } else {
                Screen::new(config, device, url, *crop)
            }
        };
        Ok(Some(Self { computer: screen(Device::Computer)?, phone: screen(Device::Phone)?, colours }))
    }

    pub fn on(&self, device: Device) -> &Screen {
        match device {
            Device::Computer => &self.computer,
            Device::Phone => &self.phone,
        }
    }
}

pub fn load(connection: &Connection) -> rusqlite::Result<Option<Wallpaper>> {
    Ok(setting(connection, KEY)?.and_then(|text| serde_json::from_str(&text).ok()).flatten())
}

pub fn save(connection: &Connection, wallpaper: Option<&Wallpaper>, now: i64) -> rusqlite::Result<()> {
    save_setting(connection, KEY, &serde_json::to_string(&wallpaper).unwrap_or_default(), now)?;
    record(connection, "updated", KEY, "")
}

/// The previous version of the site had one background with a place for each kind of screen.
/// It is taken over once, until the owner chooses something else.
pub fn adopt(config: &Config, db: &Db) -> Result<()> {
    let (chosen, before) = db.read_now(|c| Ok((setting(c, KEY)?, setting(c, "legacy-site")?)))?;
    let before: Option<serde_json::Value> = before.and_then(|text| serde_json::from_str(&text).ok());
    let (None, Some(before)) = (chosen, before) else { return Ok(()) };
    let Some(url) = before["backgroundUrl"].as_str().filter(|url| upload_name(url).is_some()) else { return Ok(()) };
    let chosen = ["Desktop", "Mobile"].map(|screen| {
        let place = |axis: &str| {
            let named = |name: String| before[name].as_f64();
            named(format!("background{screen}Position{axis}")).or_else(|| named(format!("backgroundPosition{axis}"))).unwrap_or(50.0)
        };
        (url.to_owned(), Crop::new(place("X"), place("Y"), 1.0))
    });
    match Wallpaper::new(config, chosen, true) {
        Ok(wallpaper) => {
            db.write_now(|c| save_setting(c, KEY, &serde_json::to_string(&wallpaper).unwrap_or_default(), crate::now()))?;
            tracing::info!("took over the background of the previous version");
        }
        Err(error) => tracing::warn!("the background of the previous version cannot be used: {error}"),
    }
    Ok(())
}

/// The colours of a page, and how it goes together with the picture behind it.
#[derive(Clone, Copy, PartialEq)]
struct Scheme {
    palette: Palette,
    /// How much of the picture shows through the planes, from the deep one to the pale one.
    through: [f64; 3],
    light: Light,
}

/// `chosen` is whether the visitor picked this sky. If not, a dark picture keeps the pages dark
/// by day as well.
fn scheme(screen: Option<&Screen>, colours: bool, sky: Sky, chosen: bool) -> Scheme {
    let Some(screen) = screen else { return Scheme { palette: sky.palette(), through: [0.0; 3], light: Light::PLAIN } };
    let tone = &screen.tone;
    let sky = if colours && !chosen && tone.is_dark() && matches!(sky, Sky::Dawn | Sky::Day) { Sky::Dusk } else { sky };
    let palette = if colours { sky.tinted(tone) } else { sky.palette().with_room() };
    let light = sky.light(tone, &palette);
    let through = [palette.deep, palette.sky, palette.pale].map(|plane| palette.through(plane, tone, light));
    Scheme { palette, through, light }
}

pub fn palette(wallpaper: Option<&Wallpaper>, device: Device, sky: Sky, chosen: bool) -> Palette {
    scheme(wallpaper.map(|wallpaper| wallpaper.on(device)), wallpaper.is_some_and(|wallpaper| wallpaper.colours), sky, chosen).palette
}

/// The lit part of a small moon is light on every sky. The ribbon through the name in the corner
/// is deep enough to be seen on the sky it is on.
const ON_LIGHT: &str =
    "--moon:#fff;--shade:color-mix(in srgb,var(--soft) 60%,var(--sky));--r1:#e0524f;--r2:#ee7a45;--r3:#e0980f;--r4:#7fa92f;--r5:#1a9ea6";
const ON_DARK: &str = "--moon:var(--ink);--shade:transparent;--r1:#ff6b64;--r2:#ff9b66;--r3:#ffd54a;--r4:#aee05c;--r5:#35cdd0";

fn rules(screen: Option<&Screen>, colours: bool) -> String {
    let mut css = String::new();
    let mut write = |selector: &str, scheme: &Scheme| {
        let p = &scheme.palette;
        let (kind, rest) = if p.dark { ("dark", ON_DARK) } else { ("light", ON_LIGHT) };
        let _ = write!(
            css,
            "{selector}{{--deep:{};--sky:{};--pale:{};--ink:{};--soft:{};color-scheme:{kind};{rest}",
            p.deep, p.sky, p.pale, p.ink, p.soft
        );
        if screen.is_some() {
            let [deep, sky, pale] = scheme.through.map(|share| (100.0 - share * 100.0).round());
            let _ = write!(
                css,
                ";--deep-over:{deep}%;--sky-over:{sky}%;--pale-over:{pale}%;--light:{};--vivid:{:.2}",
                scheme.light.colour, scheme.light.vivid
            );
        }
        css.push_str("}\n");
    };
    for sky in Sky::ALL {
        let chosen = scheme(screen, colours, sky, true);
        write(&format!("[data-sky={}]", sky.key()), &chosen);
        let auto = scheme(screen, colours, sky, false);
        if auto != chosen {
            write(&format!("[data-sky={}][data-choice=auto]", sky.key()), &auto);
        }
    }
    css
}

/// The part of the style sheet with the colours of the four skies on each kind of screen.
pub fn styles(wallpaper: Option<&Wallpaper>) -> String {
    let on = |device| rules(wallpaper.map(|wallpaper| wallpaper.on(device)), wallpaper.is_some_and(|wallpaper| wallpaper.colours));
    let (computer, phone) = (on(Device::Computer), on(Device::Phone));
    if computer == phone { computer } else { format!("{computer}@media {PHONES}{{\n{phone}}}\n") }
}

/// What a page needs to show a picture that covers the screen.
#[derive(Clone, Debug, Default)]
pub struct Shown {
    pub src: String,
    pub srcset: String,
    pub sizes: String,
}

pub struct Wall {
    pub computer: Shown,
    pub phone: Shown,
    /// Where each picture sits, for the style sheet to choose from.
    pub style: String,
}

fn versions(upload: &Upload) -> Vec<Variant> {
    if upload.animated || !pictures::resizable(&upload.mime) || upload.width == 0 {
        return Vec::new();
    }
    let mut widths: Vec<u32> = WIDTHS.iter().map(|width| (*width).min(upload.width)).collect();
    widths.dedup();
    widths.into_iter().map(|width| Variant { width, frame: None }).collect()
}

fn shown(screen: &Screen, uploads: &HashMap<String, Upload>, signer: &Signer) -> Shown {
    let upload = upload_name(&screen.url).and_then(|name| uploads.get(name));
    let versions = upload.map(versions).unwrap_or_default();
    let (Some(upload), Some(middle)) = (upload, versions.get(versions.len() / 2)) else {
        return Shown { src: screen.url.clone(), ..Shown::default() };
    };
    let ratio = f64::from(upload.width) / f64::from(upload.height.max(1));
    Shown {
        src: signer.address(&upload.name, *middle),
        srcset: versions.iter().map(|v| format!("{} {}w", signer.address(&upload.name, *v), v.width)).collect::<Vec<_>>().join(", "),
        // It covers the screen, so on a narrow one it is wider than that.
        sizes: format!("max({:.0}vw, {:.0}vh)", 100.0 * screen.scale, 100.0 * ratio * screen.scale),
    }
}

pub fn wall(wallpaper: &Wallpaper, uploads: &HashMap<String, Upload>, signer: &Signer) -> Wall {
    let (computer, phone) = (&wallpaper.computer, &wallpaper.phone);
    Wall {
        computer: shown(computer, uploads, signer),
        phone: shown(phone, uploads, signer),
        style: format!(
            "--at:{:.2}% {:.2}%;--zoom:{:.3};--phone-at:{:.2}% {:.2}%;--phone-zoom:{:.3}",
            computer.x, computer.y, computer.scale, phone.x, phone.y, phone.scale
        ),
    }
}

/// Makes the small versions before somebody has to wait for them.
pub async fn prepare(app: Arc<App>) {
    let library = app.library();
    let Some(wallpaper) = &library.wallpaper else { return };
    for screen in Device::ALL.map(|device| wallpaper.on(device)) {
        let Some(upload) = upload_name(&screen.url).and_then(|name| library.uploads.get(name)) else { continue };
        for variant in versions(upload) {
            if let Err(error) = app.picture(&upload.name, variant).await {
                tracing::warn!("a smaller version of the wallpaper could not be made: {error}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{Site, site};

    fn keep(site: &Site, name: &str, colour: [u8; 3]) {
        image::RgbImage::from_pixel(320, 180, image::Rgb(colour)).save(site.app.config.uploads.join(name)).unwrap();
    }

    fn screen(colour: &str, rough: f64) -> Screen {
        Screen { url: "/uploads/a.png".into(), tone: Tone { rough, ..Tone::of(&[Colour::hex(colour); 96], 96) }, ..Screen::default() }
    }

    #[test]
    fn the_background_of_the_previous_version_is_taken_over_once() {
        let site = site();
        let (config, db) = (&site.app.config, &site.app.db);
        let found = || db.read_now(load).unwrap();
        adopt(config, db).unwrap();
        assert!(found().is_none(), "nothing to take over");
        let old = |url: &str| {
            let old = serde_json::json!({
                "backgroundUrl": url, "backgroundPositionX": 10, "backgroundPositionY": 20,
                "backgroundDesktopPositionX": 0, "backgroundDesktopPositionY": 0, "backgroundMobilePositionX": 53.37
            });
            db.write_now(|c| save_setting(c, "legacy-site", &old.to_string(), 1)).unwrap();
        };
        for url in ["/profile-background.jpg", "/uploads/gone.png", "https://example.com/a.png"] {
            old(url);
            adopt(config, db).unwrap();
            assert!(found().is_none(), "{url} is not there");
        }
        keep(&site, "old.png", [90, 120, 180]);
        old("/uploads/old.png");
        adopt(config, db).unwrap();
        let taken = found().unwrap();
        assert!(taken.computer.url == "/uploads/old.png" && taken.phone.url == taken.computer.url && taken.colours);
        assert_eq!((taken.computer.x, taken.computer.y, taken.phone.x, taken.phone.y), (0.0, 0.0, 53.37, 20.0));
        db.write_now(|c| save(c, None, 2)).unwrap();
        adopt(config, db).unwrap();
        assert!(found().is_none(), "the owner removed it");
    }

    #[test]
    fn dark_pictures_keep_the_day_dark_unless_somebody_wants_it() {
        let night = Wallpaper { computer: screen("#101830", 0.0), phone: screen("#c8d8e8", 0.0), colours: true };
        assert!(palette(Some(&night), Device::Computer, Sky::Day, false).dark);
        assert!(!palette(Some(&night), Device::Computer, Sky::Day, true).dark);
        assert!(!palette(Some(&night), Device::Phone, Sky::Day, false).dark, "every screen has its own picture");
        let css = styles(Some(&night));
        let (computer, phone) = css.split_once("@media (max-width: 759px)").unwrap();
        assert!(computer.contains("[data-sky=day][data-choice=auto]") && !phone.contains("[data-choice=auto]"));
        let unmoved = Wallpaper { colours: false, ..night };
        let plain = Sky::Day.palette();
        let kept = palette(Some(&unmoved), Device::Computer, Sky::Day, false);
        assert_eq!((kept.deep, kept.sky, kept.pale), (plain.deep, plain.sky, plain.pale));
    }

    #[test]
    fn styles_without_a_picture_know_nothing_of_one() {
        let css = styles(None);
        assert_eq!(css.matches("[data-sky=").count(), Sky::ALL.len());
        assert!(!css.contains("-over:") && !css.contains("@media"));
        assert!(css.contains(&format!("--sky:{};", Sky::Night.palette().sky)));
    }
}
