//! Keeping uploaded files: checked by content, renamed, and written so that a crash cannot
//! leave half a file.

use crate::app::App;
use crate::db::content::{self, Upload};
use crate::error::{Error, Result};
use crate::media::pictures;
use std::io::Write;
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Expected {
    Picture,
    Song,
    Document,
}

impl Expected {
    pub fn from_key(key: &str) -> Option<Self> {
        Some(match key {
            "picture" => Self::Picture,
            "song" => Self::Song,
            "document" => Self::Document,
            _ => return None,
        })
    }

    fn check(self, bytes: &[u8]) -> Result<&'static str> {
        let (prefix, megabytes, wrong) = match self {
            Self::Picture => ("image/", 24, "這不是能用的圖片。請用 JPEG、PNG、WebP 或 GIF。"),
            Self::Song => ("audio/", 20, "這不是 MP3 檔案。"),
            Self::Document => ("application/pdf", 25, "這不是 PDF 檔案。"),
        };
        if bytes.len() > megabytes * 1024 * 1024 {
            return Err(Error::invalid(format!("檔案太大了，最多 {megabytes} MB。")));
        }
        pictures::sniff(bytes).filter(|mime| mime.starts_with(prefix)).ok_or_else(|| Error::invalid(wrong))
    }
}

pub async fn keep(app: &Arc<App>, expected: Expected, original_name: &str, bytes: Vec<u8>) -> Result<Upload> {
    let shared = app.clone();
    let original_name: String = original_name.chars().filter(|c| !c.is_control()).take(200).collect();
    let upload = tokio::task::spawn_blocking(move || -> Result<Upload> {
        let mut mime = expected.check(&bytes)?;
        let mut upload = Upload { original_name, created_at: crate::now(), ..Upload::default() };
        let mut bytes = bytes;
        if expected == Expected::Picture {
            let stored = pictures::store(bytes)?;
            (bytes, mime) = (stored.bytes, stored.mime);
            (upload.width, upload.height, upload.animated) = (stored.shape.width, stored.shape.height, stored.shape.animated);
        }
        upload.name = format!("{}.{}", uuid::Uuid::new_v4(), pictures::extension(mime));
        upload.mime = mime.to_owned();
        upload.bytes = bytes.len() as i64;
        let directory = &shared.config.uploads;
        std::fs::create_dir_all(directory)?;
        let part = directory.join(format!(".{}.part", upload.name));
        let written = std::fs::File::create(&part).and_then(|mut file| file.write_all(&bytes).and_then(|()| file.sync_all()));
        if let Err(error) = written.and_then(|()| std::fs::rename(&part, directory.join(&upload.name))) {
            let _ = std::fs::remove_file(&part);
            return Err(error.into());
        }
        shared.db.write_now(|c| content::add_upload(c, &upload))?;
        Ok(upload)
    })
    .await
    .map_err(Error::internal)??;
    app.refresh().await?;
    Ok(upload)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn keeps_what_it_says_it_keeps() {
        let site = crate::testing::site();
        let song = keep(&site.app, Expected::Song, "春日影.mp3", b"ID3 not really".to_vec()).await.unwrap();
        assert!(song.name.ends_with(".mp3") && song.original_name == "春日影.mp3");
        assert_eq!(std::fs::read(site.app.config.uploads.join(&song.name)).unwrap(), b"ID3 not really");
        assert!(site.app.library().uploads.contains_key(&song.name));

        assert!(keep(&site.app, Expected::Picture, "a.png", b"<svg onload=alert(1)>".to_vec()).await.is_err());
        assert!(keep(&site.app, Expected::Document, "a.pdf", b"ID3 a song".to_vec()).await.is_err());
        assert!(keep(&site.app, Expected::Song, "a.mp3", [b"ID3".to_vec(), vec![0; 21 * 1024 * 1024]].concat()).await.is_err());
        let left = std::fs::read_dir(&site.app.config.uploads).unwrap().count();
        assert_eq!(left, 1, "refused files leave nothing behind");
    }
}
