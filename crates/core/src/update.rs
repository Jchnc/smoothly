//! Which version there is, and whether it is newer than this one.
use serde::Deserialize;

/// Where new versions come from, and what the program is called there.
pub const REPOSITORY: &str = "Jchnc/smoothly";
pub const FILE: &str = "smoothly.exe";
/// No version is anywhere near this large.
pub const MOST: u64 = 64 << 20;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Version(pub u32, pub u32, pub u32);
impl Version {
    /// `v1.2.3` or `1.2.3`, and nothing else: what is not finished yet has more to its name.
    pub fn parse(s: &str) -> Option<Version> {
        let s = s.trim();
        let mut n = s.strip_prefix('v').unwrap_or(s).split('.').map(|p| p.parse().ok().filter(|_| p.bytes().all(|b| b.is_ascii_digit())));
        let v = Version(n.next()??, n.next()??, n.next()??);
        n.next().is_none().then_some(v)
    }
    pub fn own() -> Version {
        Version::parse(env!("CARGO_PKG_VERSION")).unwrap_or_default()
    }
}
impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

/// One that can be had.
#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: Version,
    pub url: String,
    pub size: u64,
    /// SHA-256 in small hexadecimal letters.
    pub sum: String,
}

/// How far it has come.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum State {
    /// Nobody has looked yet.
    #[default]
    Unknown,
    Looking,
    /// There is none that is newer.
    Newest,
    Fetching(Version),
    /// It lies here and can take the place of this one.
    Ready(Version),
    Failed,
}

pub fn latest() -> String {
    format!("https://api.github.com/repos/{REPOSITORY}/releases/latest")
}
pub fn page() -> String {
    format!("https://github.com/{REPOSITORY}/releases/latest")
}

/// Read what GitHub says about the latest version. Without a sum to hold it against, or from anywhere else, it is not taken.
pub fn parse(text: &str) -> Option<Release> {
    #[derive(Deserialize)]
    struct Asset {
        name: String,
        browser_download_url: String,
        size: u64,
        #[serde(default)]
        digest: Option<String>,
    }
    #[derive(Deserialize)]
    struct Latest {
        tag_name: String,
        #[serde(default)]
        draft: bool,
        #[serde(default)]
        prerelease: bool,
        assets: Vec<Asset>,
    }
    let l: Latest = serde_json::from_str(text).ok().filter(|l: &Latest| !l.draft && !l.prerelease)?;
    let a = l.assets.into_iter().find(|a| a.name == FILE)?;
    let sum = a.digest?.strip_prefix("sha256:")?.to_ascii_lowercase();
    let whole = sum.len() == 64 && sum.bytes().all(|b| b.is_ascii_hexdigit());
    let ours = a.browser_download_url.starts_with(&format!("https://github.com/{REPOSITORY}/releases/download/"));
    (whole && ours && (1..=MOST).contains(&a.size)).then_some(Release { version: Version::parse(&l.tag_name)?, url: a.browser_download_url, size: a.size, sum })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn versions_are_compared_as_numbers() {
        let v = |s| Version::parse(s);
        assert!(v("v0.10.0") > v("0.9.12") && v("1.0.0") > v("0.99.99"));
        assert_eq!(v("1.2.3").unwrap().to_string(), "1.2.3");
        assert!(["", "v", "1.2", "1.2.3.4", "1.2.3-beta", "1.+2.3", "a.b.c"].iter().all(|s| v(s).is_none()));
        assert!(Version::own() > Version(0, 0, 0));
    }
    fn answer(url: &str, digest: &str, more: &str) -> String {
        format!(
            r#"{{"tag_name":"v1.4.0","name":"x"{more},"assets":[{{"name":"notes.txt","browser_download_url":"x","size":1,"digest":null}},{{"name":"smoothly.exe","browser_download_url":"{url}","size":1000,"digest":{digest}}}]}}"#
        )
    }
    #[test]
    fn only_a_finished_one_of_ours_with_its_sum_is_taken() {
        let ours = "https://github.com/Jchnc/smoothly/releases/download/v1.4.0/smoothly.exe";
        let sum = format!("\"sha256:{}\"", "AB".repeat(32));
        let r = parse(&answer(ours, &sum, "")).unwrap();
        assert_eq!((r.version, r.size, r.sum), (Version(1, 4, 0), 1000, "ab".repeat(32)));
        assert_eq!(parse(&answer(ours, "null", "")), None);
        assert_eq!(parse(&answer(ours, "\"sha256:abc\"", "")), None);
        assert_eq!(parse(&answer("https://example.com/smoothly.exe", &sum, "")), None);
        assert_eq!(parse(&answer(ours, &sum, r#","prerelease":true"#)), None);
        assert_eq!(parse(r#"{"message":"Not Found"}"#), None);
    }
}
