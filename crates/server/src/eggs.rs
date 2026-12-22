//! Surprises that need the server. Input is only compared with patterns; nothing here ever
//! reaches a database or runs anything.

use regex::RegexSet;
use std::path::Path;
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Egg {
    Panel,
    Injection,
}

fn patterns() -> Option<&'static RegexSet> {
    static PATTERNS: OnceLock<Option<RegexSet>> = OnceLock::new();
    PATTERNS
        .get_or_init(|| {
            RegexSet::new([
                r#"(?i)['"`]\s*(?:or|and|\|\||&&)\s*['"`]?\w*['"`]?\s*(?:=|like|>|<)"#,
                r"(?i)\b(?:or|and)\s+\d+\s*(?:=|>|<)\s*\d+",
                r#"['"`]\s*(?:--|#|/\*)"#,
                r"(?is)\bunion\b.*\bselect\b",
                r"(?i);\s*(?:drop|delete|insert|update|select|shutdown)\b",
                r"(?i)\b(?:sleep|benchmark|pg_sleep)\s*\(",
                r"(?i)\bwaitfor\s+delay\b",
                r"(?i)\binformation_schema\b|\bsqlite_master\b",
            ])
            .ok()
        })
        .as_ref()
}

pub fn on_sign_in(username: &str, password: &str) -> Option<Egg> {
    if username == "admin" && password == "admin123" {
        return Some(Egg::Panel);
    }
    let suspicious =
        [username, password].iter().any(|text| text.len() <= 512 && patterns().is_some_and(|patterns| patterns.is_match(text)));
    suspicious.then_some(Egg::Injection)
}

/// The optional prize in `data/security-flags.json`.
pub fn flag(data: &Path) -> Option<String> {
    let text = std::fs::read_to_string(data.join("security-flags.json")).ok()?;
    let settings: serde_json::Value = serde_json::from_str(&text).ok()?;
    let challenge = &settings["challenges"]["sqlLogin"];
    let flag = challenge["flag"].as_str()?.trim();
    (challenge["enabled"].as_bool()? && !flag.is_empty() && flag.len() <= 128).then(|| flag.to_owned())
}

/// Paths that scanners ask for on every site.
pub fn scanner_path(path: &str) -> bool {
    const KNOWN: [&str; 12] = [
        "/wp-admin",
        "/wp-login.php",
        "/wp-login",
        "/phpmyadmin",
        "/.env",
        "/xmlrpc.php",
        "/admin.php",
        "/administrator",
        "/.git",
        "/config.php",
        "/wp-content",
        "/cgi-bin",
    ];
    let path = path.to_lowercase();
    KNOWN.iter().any(|known| path.strip_prefix(known).is_some_and(|rest| rest.is_empty() || rest.starts_with('/')))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_visitors_who_try() {
        assert_eq!(on_sign_in("admin", "admin123"), Some(Egg::Panel));
        for text in [
            "' OR '1'='1",
            "admin' --",
            "1 or 1=1",
            "' UNION SELECT * FROM users",
            "x'; DROP TABLE students;--",
            "sleep(5)",
            "sqlite_master",
        ] {
            assert_eq!(on_sign_in(text, "x"), Some(Egg::Injection), "{text}");
            assert_eq!(on_sign_in("x", text), Some(Egg::Injection), "{text}");
        }
        for text in ["baihu", "hunter2", "it's me", "black and white", "O'Brien", "a#b"] {
            assert_eq!(on_sign_in(text, text), None, "{text}");
        }
        assert_eq!(on_sign_in(&format!("' or 1=1 {}", "x".repeat(600)), ""), None);
    }

    #[test]
    fn scanners() {
        for path in ["/wp-admin", "/wp-admin/setup.php", "/.env", "/.git/config", "/PHPMyAdmin"] {
            assert!(scanner_path(path), "{path}");
        }
        for path in ["/", "/admin", "/admin/posts", "/.envelope", "/blog"] {
            assert!(!scanner_path(path), "{path}");
        }
    }

    #[test]
    fn the_flag_has_to_be_switched_on() {
        let directory = crate::testing::directory();
        assert_eq!(flag(&directory), None);
        let write = |enabled: bool| {
            std::fs::write(
                directory.join("security-flags.json"),
                format!(r#"{{"challenges":{{"sqlLogin":{{"enabled":{enabled},"flag":"FLAG{{x}}"}}}}}}"#),
            )
            .unwrap()
        };
        write(false);
        assert_eq!(flag(&directory), None);
        write(true);
        assert_eq!(flag(&directory).as_deref(), Some("FLAG{x}"));
    }
}
