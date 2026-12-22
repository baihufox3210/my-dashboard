//! Files built into the program.

use std::io::Read;

/// Township boundaries, brotli-compressed; see `geo`.
pub static TOWNS: &[u8] = include_bytes!("../assets/data/towns.json.br");

/// The part of the style sheet that never changes; `library` adds colours and the font.
pub static STYLES: &str = include_str!("../assets/styles/site.css");

pub static ICON: &[u8] = include_bytes!("../assets/static/icon.png");
pub static FAVICON: &[u8] = include_bytes!("../assets/static/favicon.png");
pub static COMIC: &[u8] = include_bytes!("../assets/static/xkcd-327-bobby-tables.jpg");
pub static GOOGLE: &[u8] = include_bytes!("../assets/static/google9c172585145d0cb6.html");
pub static ROBOTS: &str = include_str!("../assets/static/robots.txt");

/// Addresses of the scripts every page loads.
pub fn scripts() -> &'static [&'static str] {
    &[]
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
