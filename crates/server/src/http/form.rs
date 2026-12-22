//! Forms of the admin pages, with or without files.

use crate::error::{Error, Result};
use axum::extract::multipart::{Multipart, MultipartError};
use axum::extract::{Form, FromRequest, Request};
use axum::http::{StatusCode, header};

pub struct SentFile {
    pub field: String,
    pub name: String,
    pub bytes: Vec<u8>,
}

#[derive(Default)]
pub struct Sent {
    pub values: Vec<(String, String)>,
    pub files: Vec<SentFile>,
}

impl Sent {
    /// The value of a field, or nothing when it was left out.
    pub fn get(&self, name: &str) -> Option<&str> {
        self.values.iter().find(|(field, _)| field == name).map(|(_, value)| value.as_str())
    }

    pub fn text(&self, name: &str) -> String {
        self.get(name).unwrap_or_default().to_owned()
    }

    /// Every value of a field that can appear more than once.
    pub fn all(&self, name: &str) -> Vec<String> {
        self.values.iter().filter(|(field, _)| field == name).map(|(_, value)| value.clone()).collect()
    }

    /// Takes a file out, so its contents do not have to be copied.
    pub fn take_file(&mut self, field: &str) -> Option<SentFile> {
        let at = self.files.iter().position(|file| file.field == field)?;
        Some(self.files.swap_remove(at))
    }
}

fn unreadable(error: MultipartError) -> Error {
    if error.status() == StatusCode::PAYLOAD_TOO_LARGE {
        Error::new(StatusCode::PAYLOAD_TOO_LARGE, "檔案太大了。")
    } else {
        Error::invalid("上傳到一半斷掉了，請再試一次。")
    }
}

impl<S: Send + Sync> FromRequest<S> for Sent {
    type Rejection = Error;

    async fn from_request(request: Request, state: &S) -> Result<Self> {
        let kind = request.headers().get(header::CONTENT_TYPE).and_then(|kind| kind.to_str().ok()).unwrap_or_default();
        if !kind.starts_with("multipart/form-data") {
            let Form(values) = Form::from_request(request, state).await.map_err(|_| Error::invalid("表單的內容看不懂。"))?;
            return Ok(Self { values, files: Vec::new() });
        }
        let mut parts = Multipart::from_request(request, state).await.map_err(|_| Error::invalid("表單的內容看不懂。"))?;
        let mut sent = Self::default();
        while let Some(part) = parts.next_field().await.map_err(unreadable)? {
            let field = part.name().unwrap_or_default().to_owned();
            match part.file_name().map(str::to_owned) {
                Some(name) => {
                    let bytes = part.bytes().await.map_err(unreadable)?.to_vec();
                    // Browsers send an empty file for a field that was left alone.
                    if !bytes.is_empty() {
                        sent.files.push(SentFile { field, name, bytes });
                    }
                }
                None => sent.values.push((field, part.text().await.map_err(unreadable)?)),
            }
        }
        Ok(sent)
    }
}
