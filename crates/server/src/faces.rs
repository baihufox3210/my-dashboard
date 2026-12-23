//! The pictures of guests who signed in with GitHub. The server fetches them and keeps small
//! copies, so the browsers of visitors never have to ask anyone but this site.

use crate::error::{Error, Result};
use crate::media::font::hash;
use crate::media::pictures::{self, Variant};
use baihu_core::crop::Crop;
use baihu_core::time::DAY;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard};
use std::time::UNIX_EPOCH;

/// Three pixels for every one of the largest place on the site.
pub const WIDTH: u32 = 132;
/// Far more than GitHub sends for this width.
const WIDEST: u32 = 1_024;
/// People change their picture now and then.
const FRESH: i64 = 7 * DAY;
/// How many are fetched in one go.
const AT_ONCE: usize = 60;

struct Face {
    /// `octocat.1a2b3c4d5e6f`, so a new picture has a new address. Nothing when there is none.
    file: Option<String>,
    asked_at: i64,
}

pub struct Faces {
    directory: PathBuf,
    /// By the name of the account in small letters.
    known: RwLock<HashMap<String, Face>>,
}

/// GitHub's names are letters, digits and hyphens, which are safe in addresses and file names.
fn key(login: &str) -> Option<String> {
    let fine = !login.is_empty() && login.len() <= 100 && login.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-');
    fine.then(|| login.to_ascii_lowercase())
}

impl Faces {
    /// Only looks at what is there: `baihu check` does this next to the running site.
    pub fn open(directory: PathBuf) -> Self {
        let mut found: Vec<(i64, String)> = std::fs::read_dir(&directory)
            .into_iter()
            .flatten()
            .filter_map(|entry| {
                let entry = entry.ok()?;
                let written = entry.metadata().ok()?.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
                Some((written.as_millis() as i64, entry.file_name().into_string().ok()?))
            })
            .collect();
        found.sort();
        let account = |file: &str| file.split_once('.').filter(|(_, rest)| !rest.contains('.')).and_then(|(login, _)| key(login));
        let known = found.into_iter().filter_map(|(asked_at, file)| Some((account(&file)?, Face { file: Some(file), asked_at }))).collect();
        Self { directory, known: RwLock::new(known) }
    }

    fn known(&self) -> RwLockReadGuard<'_, HashMap<String, Face>> {
        self.known.read().unwrap_or_else(PoisonError::into_inner)
    }

    fn known_mut(&self) -> RwLockWriteGuard<'_, HashMap<String, Face>> {
        self.known.write().unwrap_or_else(PoisonError::into_inner)
    }

    /// The address of somebody's picture on this site.
    pub fn address(&self, login: &str) -> Option<String> {
        let known = self.known();
        known.get(&login.to_ascii_lowercase())?.file.as_ref().map(|file| format!("/face/{file}"))
    }

    /// Where the picture behind an address is kept.
    pub fn path(&self, file: &str) -> Option<PathBuf> {
        let known = self.known();
        known.get(file.split_once('.')?.0)?.file.as_deref().filter(|kept| *kept == file).map(|file| self.directory.join(file))
    }

    /// Keeps a small copy of a picture as that of an account.
    pub fn keep(&self, login: &str, picture: &[u8], now: i64) -> Result<()> {
        let login = key(login).ok_or_else(|| Error::internal("not the name of an account"))?;
        let shape = pictures::shape(picture).filter(|shape| shape.width.max(shape.height) <= WIDEST);
        shape.ok_or_else(|| Error::internal("not a picture of this size"))?;
        let small = Variant { width: WIDTH, frame: Some((Crop::default(), 1.0)) }.render(picture)?;
        let file = format!("{login}.{}", hash(&small));
        let mut known = self.known_mut();
        std::fs::create_dir_all(&self.directory)?;
        let part = self.directory.join(format!("{file}.part"));
        std::fs::write(&part, &small)?;
        std::fs::rename(&part, self.directory.join(&file))?;
        known.insert(login, Face { file: Some(file), asked_at: now });
        Ok(())
    }

    /// Fetches what is missing or old, and forgets accounts that are no longer needed. `fetch`
    /// answers with the picture behind an address, or with nothing when the account has none.
    pub fn renew(&self, accounts: &[String], now: i64, fetch: impl Fn(&str) -> std::result::Result<Option<Vec<u8>>, String>) -> usize {
        let accounts: Vec<String> = accounts.iter().filter_map(|login| key(login)).collect();
        self.forget(&accounts, now);
        let fresh = |login: &String| {
            let known = self.known();
            let there = |face: &Face| face.file.as_ref().is_none_or(|file| self.directory.join(file).exists());
            known.get(login).is_some_and(|face| now - face.asked_at < FRESH && there(face))
        };
        let mut kept = 0;
        for login in accounts.iter().filter(|login| !fresh(login)).take(AT_ONCE) {
            let gone = match fetch(&format!("https://github.com/{login}.png?size={WIDTH}")) {
                Ok(Some(picture)) => match self.keep(login, &picture, now) {
                    Ok(()) => {
                        kept += 1;
                        continue;
                    }
                    Err(error) => {
                        tracing::warn!(login, "no use for the picture of a guest: {error}");
                        false
                    }
                },
                Ok(None) => true,
                Err(problem) => {
                    tracing::warn!(login, problem, "GitHub does not answer, the other pictures have to wait");
                    break;
                }
            };
            let mut known = self.known_mut();
            let face = known.entry(login.clone()).or_insert(Face { file: None, asked_at: now });
            face.asked_at = now;
            face.file = face.file.take().filter(|_| !gone);
        }
        kept
    }

    /// Removes the files that nobody needs any more.
    fn forget(&self, accounts: &[String], now: i64) {
        let mut known = self.known_mut();
        // Not those of today: somebody may be signing in right now.
        known.retain(|login, face| accounts.contains(login) || now - face.asked_at < DAY);
        for entry in std::fs::read_dir(&self.directory).into_iter().flatten().flatten() {
            let name = entry.file_name();
            if !known.values().any(|face| face.file.as_deref().is_some_and(|file| name == file)) {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{directory, drawing};
    use baihu_core::time::HOUR;
    use std::cell::RefCell;

    fn files(faces: &Faces) -> usize {
        std::fs::read_dir(&faces.directory).map_or(0, Iterator::count)
    }

    #[test]
    fn keeps_small_square_copies() {
        let place = directory();
        let faces = Faces::open(place.join("face"));
        assert_eq!(faces.address("Octocat"), None);
        faces.keep("Octocat", &drawing(460, 400, 1), 5).unwrap();
        let first = faces.address("octocat").unwrap();
        assert!(first.starts_with("/face/octocat.") && faces.address("OCTOCAT").as_ref() == Some(&first));
        let path = faces.path(first.trim_start_matches("/face/")).unwrap();
        let shape = pictures::shape(&std::fs::read(path).unwrap()).unwrap();
        assert_eq!((shape.width, shape.height), (WIDTH, WIDTH));

        faces.keep("octocat", &drawing(460, 400, 1), 6).unwrap();
        assert_eq!(faces.address("octocat").as_ref(), Some(&first), "the same picture stays where it is");
        faces.keep("octocat", &drawing(460, 400, 2), 7).unwrap();
        let second = faces.address("octocat").unwrap();
        assert!(second != first, "another one has another address");
        assert_eq!(faces.path(first.trim_start_matches("/face/")), None);

        std::fs::write(place.join("face/octocat.1a2b.part"), "x").unwrap();
        faces.renew(&["octocat".into()], 8, |_| unreachable!());
        assert_eq!((faces.address("octocat").as_ref(), files(&faces)), (Some(&second), 1), "what is left over goes with the next look");
        assert_eq!(Faces::open(place.join("face")).address("octocat"), Some(second), "known again after a restart");
    }

    #[test]
    fn takes_nothing_else() {
        let place = directory();
        let faces = Faces::open(place.join("face"));
        assert!(faces.keep("../evil", &drawing(9, 9, 1), 0).is_err() && faces.keep("", &drawing(9, 9, 1), 0).is_err());
        assert!(faces.keep("octocat", b"<svg onload=alert(1)>", 0).is_err());
        assert!(faces.keep("octocat", &drawing(WIDEST + 1, 9, 1), 0).is_err());
        assert_eq!((files(&faces), faces.path("../../baihu.db"), faces.path("octocat")), (0, None, None));
    }

    #[test]
    fn asks_only_for_what_is_missing_or_old() {
        let place = directory();
        let faces = Faces::open(place.join("face"));
        let asked = RefCell::new(Vec::new());
        let answer = |address: &str| {
            asked.borrow_mut().push(address.to_owned());
            Ok((!address.contains("/gone.")).then(|| if address.contains("/broken.") { b"?".to_vec() } else { drawing(132, 132, 3) }))
        };
        let run = |accounts: &[&str], now: i64| {
            asked.borrow_mut().clear();
            let kept = faces.renew(&accounts.iter().map(|login| (*login).to_owned()).collect::<Vec<_>>(), now, answer);
            (kept, asked.borrow().len())
        };
        let now = 100 * DAY;
        assert_eq!(run(&["octocat", "gone", "broken", "a b"], now), (1, 3));
        assert_eq!(asked.borrow()[0], "https://github.com/octocat.png?size=132");
        assert!(faces.address("octocat").is_some() && faces.address("gone").is_none() && faces.address("broken").is_none());
        assert_eq!(run(&["octocat", "gone", "broken"], now + HOUR), (0, 0), "not again within a week");
        assert_eq!(run(&["octocat", "gone"], now + 8 * DAY), (1, 2));

        std::fs::remove_dir_all(place.join("face")).unwrap();
        assert_eq!(run(&["octocat"], now + 8 * DAY + HOUR), (1, 1), "the cache can be emptied at any time");
        assert_eq!(run(&[], now + 8 * DAY + 2 * HOUR), (0, 0));
        assert!(faces.address("octocat").is_some(), "it may belong to somebody who is just signing in");
        run(&[], now + 10 * DAY);
        assert!(faces.address("octocat").is_none() && files(&faces) == 0, "nobody needs it any more");

        faces.keep("octocat", &drawing(132, 132, 4), now).unwrap();
        let kept = faces.address("octocat");
        assert_eq!(faces.renew(&["octocat".into()], now + 8 * DAY, |_| Ok(Some(b"?".to_vec()))), 0);
        assert_eq!(faces.address("octocat"), kept, "a picture stays when the next one is of no use");
        assert_eq!(run(&["octocat"], now + 9 * DAY), (0, 0));
        faces.renew(&["octocat".into()], now + 16 * DAY, |_| Ok(None));
        assert!(faces.address("octocat").is_none(), "but not longer than the account");

        let tries = RefCell::new(0);
        let silent = |_: &str| {
            *tries.borrow_mut() += 1;
            Err("timeout".to_owned())
        };
        assert_eq!((faces.renew(&["a".into(), "b".into()], now, silent), *tries.borrow()), (0, 1), "waits when GitHub does not answer");
    }
}
