//! Pages and feeds, compressed once for everybody who gets the same one.

use crate::assets;
use axum::body::Bytes;
use axum::http::{HeaderMap, HeaderValue, header};
use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

/// Smaller answers fit into one packet either way.
const WORTH_IT: usize = 512;
/// About 10 KB each. Pages that carry the time are different for everybody and push the others out.
const KEPT: usize = 256;

#[derive(Default)]
pub struct Packed(Mutex<HashMap<String, Bytes>>);

impl Packed {
    /// Compresses an answer with this `hash`, unless it is one that does not get smaller.
    pub fn pack(&self, hash: &str, headers: &mut HeaderMap, bytes: Bytes) -> Bytes {
        let text = headers.get(header::CONTENT_TYPE).and_then(|kind| kind.to_str().ok());
        let text = text.is_some_and(|kind| ["text/", "json", "xml"].iter().any(|part| kind.contains(part)));
        if !text || bytes.len() < WORTH_IT || headers.contains_key(header::CONTENT_ENCODING) {
            return bytes;
        }
        let kept = || self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let known = kept().get(hash).cloned();
        let packed = known.unwrap_or_else(|| {
            let packed = Bytes::from(assets::pack_quickly(&bytes));
            let mut kept = kept();
            if kept.len() >= KEPT {
                kept.clear();
            }
            kept.insert(hash.to_owned(), packed.clone());
            packed
        });
        headers.insert(header::CONTENT_ENCODING, HeaderValue::from_static("br"));
        headers.append(header::VARY, HeaderValue::from_static("accept-encoding"));
        headers.remove(header::CONTENT_LENGTH);
        packed
    }
}
