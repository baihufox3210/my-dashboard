//! The title font, Cactus Classical Serif. All of it is 6 MB, so pages get a copy with only the
//! characters that titles on this site use.

use crate::assets;
use crate::error::{Error, Result};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::sync::OnceLock;

/// The whole font: every character of Big5 and of the Japanese standard JIS X 0208, kana, Latin
/// and punctuation. The admin pages fall back to it while someone writes a title with new
/// characters.
pub static PACKED: &[u8] = include_bytes!("../../assets/fonts/title.ttf.br");

pub fn full() -> &'static [u8] {
    static FONT: OnceLock<Vec<u8>> = OnceLock::new();
    FONT.get_or_init(|| assets::unpack(PACKED))
}

pub fn hash(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().take(6).map(|byte| format!("{byte:02x}")).collect()
}

#[derive(Clone, Debug, Default)]
pub struct Subset {
    pub hash: String,
    /// Brotli-compressed.
    pub packed: Vec<u8>,
}

impl Subset {
    pub fn new(texts: impl IntoIterator<Item = impl AsRef<str>>) -> Result<Self> {
        let mut wanted: HashSet<char> = (' '..='~').collect();
        for text in texts {
            wanted.extend(text.as_ref().chars().filter(|c| !c.is_control()));
        }
        let font = fontcull::subset_font_data(full(), &wanted, &[]).map_err(|error| Error::internal(format!("title font: {error:?}")))?;
        Ok(Self { hash: hash(&font), packed: assets::pack(&font, 6) })
    }

    /// Characters of a text that are not in the subset.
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
