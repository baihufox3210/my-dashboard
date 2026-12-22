//! Logic shared by the server and the browser: the sky, the calendar, Markdown and limits.
//! Nothing here does I/O, so the same code renders an article on the server and in the editor.

pub mod achievements;
pub mod astro;
pub mod colour;
pub mod crop;
pub mod greeting;
pub mod highlight;
pub mod limits;
pub mod lunar;
pub mod markdown;
pub mod sky;
pub mod text;
pub mod time;
