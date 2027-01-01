use crate::assets;
use crate::error::{Error, Result};
use crate::hash;
use axum::body::Bytes;
use std::collections::HashSet;
use std::sync::OnceLock;

pub static PACKED: &[u8] = include_bytes!("../../assets/fonts/title.ttf.br");

pub fn full() -> &'static [u8] {
    static FONT: OnceLock<Vec<u8>> = OnceLock::new();
    FONT.get_or_init(|| assets::unpack(PACKED))
}

#[derive(Clone, Debug, Default)]
pub struct Subset {
    pub hash: String,
    pub packed: Bytes,
}

impl Subset {
    pub fn new(texts: impl IntoIterator<Item = impl AsRef<str>>) -> Result<Self> {
        let mut wanted: HashSet<char> = (' '..='~').collect();
        for text in texts {
            wanted.extend(text.as_ref().chars().filter(|c| !c.is_control()));
        }
        let font = fontcull::subset_font_data(full(), &wanted, &[]).map_err(|error| Error::internal(format!("title font: {error:?}")))?;
        Ok(Self { hash: hash::short(&font), packed: assets::pack(&font, 6, 22).into() })
    }

    #[cfg(test)]
    pub fn missing(&self, text: &str) -> String {
        use ab_glyph::Font;
        let bytes = assets::unpack(&self.packed);
        let font = ab_glyph::FontRef::try_from_slice(&bytes).unwrap();
        text.chars().filter(|c| !c.is_whitespace() && font.glyph_id(*c).0 == 0).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subsets_hold_only_what_is_asked_for() {
        let subset = Subset::new(["春日影", "特選心得，"]).unwrap();
        let bytes = assets::unpack(&subset.packed);
        assert!(bytes.len() < 60_000, "{}", bytes.len());
        assert_eq!(subset.missing("春日影特選心得，Rust 2026 月"), "月");
        assert_eq!(subset.hash, Subset::new(["特選心得，春日影"]).unwrap().hash, "the order of the texts does not matter");
    }
}
