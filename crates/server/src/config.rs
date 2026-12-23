//! Settings come from the environment, with a `.env` file filling in what is not set.

use baihu_core::time::parse_iso;
use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct Config {
    pub address: SocketAddr,
    pub data: PathBuf,
    pub uploads: PathBuf,
    pub geoip: Option<PathBuf>,
    /// Public address without a trailing slash; empty when it has to be taken from each request.
    pub site_url: String,
    pub started: i64,
    pub username: String,
    pub password: String,
    /// For signing in with GitHub on the guestbook. Without it every message is anonymous.
    pub github: Option<GitHub>,
    pub trusted: Vec<Network>,
    /// How long single visits, with their IP addresses, are kept.
    pub visit_days: i64,
}

/// An OAuth App or a GitHub App: https://github.com/settings/developers
#[derive(Clone, Debug)]
pub struct GitHub {
    pub client_id: String,
    pub client_secret: String,
}

/// An address or a CIDR range.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Network {
    address: IpAddr,
    bits: u8,
}

impl Network {
    pub fn parse(text: &str) -> Option<Self> {
        let (address, bits) = text.trim().split_once('/').map_or((text.trim(), None), |(address, bits)| (address, Some(bits)));
        let address: IpAddr = address.parse().ok()?;
        let longest = if address.is_ipv4() { 32 } else { 128 };
        let bits = bits.map_or(Some(longest), |bits| bits.parse().ok())?;
        (bits <= longest).then_some(Self { address, bits })
    }

    pub fn contains(self, other: IpAddr) -> bool {
        let masked = |value: u128, width: u8| if self.bits == 0 { 0 } else { value >> (width - self.bits) };
        match (self.address, other.to_canonical()) {
            (IpAddr::V4(a), IpAddr::V4(b)) => masked(u32::from(a).into(), 32) == masked(u32::from(b).into(), 32),
            (IpAddr::V6(a), IpAddr::V6(b)) => masked(a.into(), 128) == masked(b.into(), 128),
            _ => false,
        }
    }
}

fn read_env_file(file: &Path) -> HashMap<String, String> {
    let text = std::fs::read_to_string(file).unwrap_or_default();
    text.lines()
        .filter_map(|line| {
            let line = line.trim().strip_prefix("export ").unwrap_or(line.trim());
            let (key, value) = line.split_once('=')?;
            let value = value.trim();
            let quoted = ['"', '\''].into_iter().find_map(|quote| value.strip_prefix(quote)?.split_once(quote).map(|(inside, _)| inside));
            let value = quoted.unwrap_or_else(|| value.split(" #").next().unwrap_or("").trim_end());
            (!key.starts_with('#')).then(|| (key.trim().to_owned(), value.to_owned()))
        })
        .collect()
}

/// The project directory: where `data/` and `.env` are. The program may be started from anywhere.
fn project_root() -> PathBuf {
    let looks_right = |directory: &Path| directory.join(".env").exists() || directory.join("data").is_dir();
    let current = std::env::current_dir().unwrap_or_default();
    if let Some(root) = std::env::var_os("BAIHU_ROOT") {
        return PathBuf::from(root);
    }
    if looks_right(&current) {
        return current;
    }
    let program = std::env::current_exe().and_then(|path| path.canonicalize()).unwrap_or_default();
    program.ancestors().skip(1).find(|directory| looks_right(directory)).map_or(current, Path::to_path_buf)
}

impl Config {
    pub fn load() -> Result<Self, String> {
        let root = project_root();
        let file = read_env_file(&root.join(".env"));
        Self::from_values(&root, |key| std::env::var(key).ok().or_else(|| file.get(key).cloned()).filter(|value| !value.is_empty()))
    }

    pub fn from_values(root: &Path, value: impl Fn(&str) -> Option<String>) -> Result<Self, String> {
        let directory = |key: &str, default: &str| root.join(value(key).unwrap_or_else(|| default.into()));
        let host = value("API_HOST").unwrap_or_else(|| "127.0.0.1".into());
        let port = value("PORT").unwrap_or_else(|| "3001".into());
        let host: IpAddr = host.parse().map_err(|_| format!("API_HOST 不是 IP 位址：{host}"))?;
        let port: u16 = port.parse().map_err(|_| format!("PORT 不是有效的連接埠：{port}"))?;
        let data = directory("DATA_DIR", "data");
        let trusted = value("TRUSTED_PROXY_IP").unwrap_or_default();
        let trusted = trusted
            .split([',', ' '])
            .filter(|part| !part.is_empty())
            .map(|part| Network::parse(part).ok_or_else(|| format!("TRUSTED_PROXY_IP 看不懂：{part}")))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Self {
            address: SocketAddr::new(host, port),
            uploads: directory("UPLOADS_DIR", "public/uploads"),
            geoip: (value("GEOIP_DISABLED").as_deref() != Some("1"))
                .then(|| value("GEOIP_DIR").map_or_else(|| data.join("geoip"), |path| root.join(path))),
            data,
            site_url: value("SITE_URL").unwrap_or_default().trim_end_matches('/').to_owned(),
            started: value("SITE_START_DATE").and_then(|date| parse_iso(&date)).unwrap_or_else(crate::now),
            username: value("ADMIN_USERNAME").unwrap_or_default(),
            password: value("ADMIN_PASSWORD").unwrap_or_default(),
            github: value("GITHUB_CLIENT_ID")
                .zip(value("GITHUB_CLIENT_SECRET"))
                .map(|(client_id, client_secret)| GitHub { client_id, client_secret }),
            trusted,
            visit_days: value("ANALYTICS_EVENT_RETENTION_DAYS").and_then(|days| days.parse().ok()).unwrap_or(90).clamp(1, 365),
        })
    }

    /// Refuses to serve with a missing or well-known password.
    pub fn check_admin(&self) -> Result<(), String> {
        let weak =
            self.username.is_empty() || self.username == "admin" || self.password.chars().count() < 8 || self.password == "change-me";
        if weak {
            Err("請在 .env 設定 ADMIN_USERNAME（不能是 admin）和至少 8 個字的 ADMIN_PASSWORD。".into())
        } else {
            Ok(())
        }
    }

    pub fn trusts(&self, address: IpAddr) -> bool {
        address.to_canonical().is_loopback() || self.trusted.iter().any(|network| network.contains(address))
    }

    pub fn secure(&self) -> bool {
        self.site_url.starts_with("https://")
    }

    pub fn database(&self) -> PathBuf {
        self.data.join("baihu.db")
    }

    pub fn cache(&self) -> PathBuf {
        self.data.join("cache")
    }

    pub fn backups(&self) -> PathBuf {
        self.data.join("backups")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn networks() {
        let docker = Network::parse("172.16.0.0/12").unwrap();
        assert!(docker.contains("172.17.0.2".parse().unwrap()));
        assert!(docker.contains("::ffff:172.17.0.2".parse().unwrap()));
        assert!(!docker.contains("172.32.0.1".parse().unwrap()));
        assert!(!docker.contains("fe80::1".parse().unwrap()));
        assert!(Network::parse("0.0.0.0/0").unwrap().contains("8.8.8.8".parse().unwrap()));
        for bad in ["", "10.0.0.0/33", "host", "1.2.3.4/x"] {
            assert_eq!(Network::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn reads_the_production_settings() {
        let values = [
            ("API_HOST", "172.17.0.1"),
            ("TRUSTED_PROXY_IP", "172.17.0.2, 10.0.0.0/8"),
            ("SITE_URL", "https://baihu-tw.com/"),
            ("SITE_START_DATE", "2026-09-22T00:00:00.000Z"),
        ];
        let config =
            Config::from_values(Path::new("/srv"), |key| values.iter().find(|(name, _)| *name == key).map(|(_, value)| (*value).into()))
                .unwrap();
        assert_eq!(config.address.to_string(), "172.17.0.1:3001");
        assert_eq!(config.site_url, "https://baihu-tw.com");
        assert_eq!(config.started, 1_790_035_200_000);
        assert_eq!(config.data, Path::new("/srv/data"));
        assert!(config.trusts("172.17.0.2".parse().unwrap()) && config.trusts("127.0.0.1".parse().unwrap()));
        assert!(!config.trusts("172.17.0.9".parse().unwrap()));
        assert!(config.check_admin().is_err());
        assert!(config.github.is_none());
    }

    #[test]
    fn env_files() {
        let directory = crate::testing::directory();
        let file = directory.join(".env");
        std::fs::write(&file, "# note\nA=1\nexport B='two # words'\nC=\"3\" # three\nD=4 # four\n\nbroken\nE=\n").unwrap();
        let values = read_env_file(&file);
        assert_eq!(values["A"], "1");
        assert_eq!(values["B"], "two # words");
        assert_eq!(values["C"], "3");
        assert_eq!(values["D"], "4");
        assert_eq!(values["E"], "");
        assert_eq!(values.len(), 5);
    }
}
