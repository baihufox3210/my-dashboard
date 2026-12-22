//! Files built into the program.

use std::io::Read;
use std::sync::LazyLock;

/// Township boundaries, brotli-compressed; see `geo`.
pub static TOWNS: &[u8] = include_bytes!("../assets/data/towns.json.br");

/// The part of the style sheet that never changes; `library` adds colours and the font.
pub static STYLES: &str = include_str!("../assets/styles/site.css");

/// What only the admin pages need: the hash for the address, and the compressed style sheet.
pub static DESK: LazyLock<(String, Vec<u8>)> = LazyLock::new(|| {
    let css = format!("{}\n{}", *WHOLE_FONT, include_str!("../assets/styles/desk.css"));
    (crate::media::font::hash(css.as_bytes()), pack(css.as_bytes(), 9))
});

/// The title font with all of its characters, for titles and names typed into the page.
pub static WHOLE_FONT: LazyLock<String> = LazyLock::new(|| {
    let font = crate::media::font::hash(crate::media::font::PACKED);
    format!("@font-face{{font-family:TitleAll;src:url(/font/all-{font}.ttf) format(\"truetype\");font-display:swap}}")
});

/// The name of the site drawn as lettering, and the name it says.
pub static LOGO: &str = include_str!("../assets/static/logo.svg");
pub const LOGO_SAYS: &str = "Baihu Personal Website";

pub static ICON: &[u8] = include_bytes!("../assets/static/icon.png");
pub static FAVICON: &[u8] = include_bytes!("../assets/static/favicon.png");
pub static COMIC: &[u8] = include_bytes!("../assets/static/xkcd-327-bobby-tables.jpg");
/// By ManaAlchemist; see the credits in `pages/public.rs`.
pub static PADORU: &[u8] = include_bytes!("../assets/static/padoru.webp");
pub static GOOGLE: &[u8] = include_bytes!("../assets/static/google9c172585145d0cb6.html");
pub static ROBOTS: &str = include_str!("../assets/static/robots.txt");

/// A part of the site that runs in the browser: the script that starts it and the WebAssembly
/// it consists of, both brotli-compressed and named after their contents.
pub struct App {
    pub name: &'static str,
    files: [(&'static str, &'static [u8]); 2],
}

include!(concat!(env!("OUT_DIR"), "/apps.rs"));

impl App {
    pub fn script(&self) -> String {
        format!("/app/{}", self.files[0].0)
    }

    pub fn wasm(&self) -> String {
        format!("/app/{}", self.files[1].0)
    }
}

pub fn app(name: &str) -> Option<&'static App> {
    APPS.iter().find(|app| app.name == name)
}

/// A file of an app. A page that was opened before an update asks for one that no longer
/// exists; it gets the current one instead.
pub fn app_file(name: &str) -> Option<(&'static [u8], &'static str)> {
    let app = app(name.split('-').next()?)?;
    match name.rsplit_once('.')?.1 {
        "js" => Some((app.files[0].1, "text/javascript; charset=utf-8")),
        "wasm" => Some((app.files[1].1, "application/wasm")),
        _ => None,
    }
}

pub fn unpack(packed: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    if let Err(error) = brotli::Decompressor::new(packed, 64 * 1024).read_to_end(&mut out) {
        tracing::error!("a built-in file is damaged: {error}");
    }
    out
}

pub fn pack(bytes: &[u8], quality: i32) -> Vec<u8> {
    let mut out = Vec::new();
    let params = brotli::enc::BrotliEncoderParams { quality, size_hint: bytes.len(), ..Default::default() };
    if let Err(error) = brotli::BrotliCompress(&mut &bytes[..], &mut out, &params) {
        tracing::error!("compression failed: {error}");
    }
    out
}
