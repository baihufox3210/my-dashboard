//! Lengths are in characters; the browser shows them and the server enforces them.

pub const TITLE: usize = 200;
pub const SUMMARY: usize = 500;
pub const BODY: usize = 500_000;
pub const CATEGORY: usize = 100;
pub const TAG: usize = 80;
pub const TAGS: usize = 50;
/// Articles in a collection, and the length of what they are called by.
pub const MEMBERS: usize = 200;
pub const ID: usize = 64;
pub const SEO_TITLE: usize = 100;
pub const SEO_DESCRIPTION: usize = 200;
pub const URL: usize = 2048;

pub const SITE_NAME: usize = 120;
pub const STORY: usize = 100_000;
pub const NAME: usize = 120;
pub const INTRODUCTION: usize = 5_000;
pub const QUOTE: usize = 500;
pub const UPDATE_TITLE: usize = 160;
pub const UPDATE_TEXT: usize = 5_000;
pub const SOCIALS: usize = 20;
pub const SOCIAL_NAME: usize = 80;
pub const AVATAR_MESSAGES: usize = 20;
pub const AVATAR_MESSAGE: usize = 160;
pub const FRIEND_INTRODUCTION: usize = 1_000;
pub const TRACK_TITLE: usize = 160;

pub const GUEST_NAME: usize = 24;
pub const GUEST_MESSAGE: usize = 300;
pub const GUEST_LINKS: usize = 2;
pub const GUEST_REPLY: usize = 500;

pub const IMAGE_BYTES: usize = 24 * 1024 * 1024;
pub const DOCUMENT_BYTES: usize = 25 * 1024 * 1024;
pub const AUDIO_BYTES: usize = 20 * 1024 * 1024;

pub const MOODS: [(&str, &str, &str); 5] =
    [("wave", "👋", "打招呼"), ("heart", "💖", "喜歡"), ("laugh", "😆", "開心"), ("star", "✨", "讚嘆"), ("coffee", "☕", "放鬆")];

pub const REACTIONS: [(&str, &str, &str); 4] = [("like", "👍", "讚"), ("love", "❤️", "喜歡"), ("laugh", "😂", "好笑"), ("wow", "😮", "哇")];

pub fn mood_emoji(mood: &str) -> &'static str {
    MOODS.iter().find(|(id, ..)| *id == mood).map_or("👋", |(_, emoji, _)| emoji)
}
