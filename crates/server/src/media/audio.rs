//! MP3 files: length and title.

use lofty::file::{AudioFile, TaggedFileExt};
use lofty::tag::Accessor;
use std::path::Path;

/// Length in seconds, or 0 when it cannot be told.
pub fn seconds(file: &Path) -> i64 {
    lofty::read_from_path(file).map_or(0, |audio| audio.properties().duration().as_secs() as i64)
}

/// The title from the file's tag.
pub fn title(file: &Path) -> Option<String> {
    let audio = lofty::read_from_path(file).ok()?;
    let title = audio.primary_tag().or_else(|| audio.first_tag())?.title()?.trim().to_owned();
    (!title.is_empty()).then_some(title)
}
