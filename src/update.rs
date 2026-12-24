//! Update checks against this fork's GitHub releases.
//!
//! This fork never downloads or installs an update by itself, and it trusts no release-signing
//! key: the upstream maintainer's key is not this fork's to trust, and the fork has no key of its
//! own. Every 10 minutes the installed copy asks github.com which release of
//! `aldifhr/AccountSwitcher` is the latest (where the "latest release" page redirects to). A
//! newer release is only announced in Settings; clicking it opens this fork's releases page in
//! the browser, where the user downloads the executable themselves and can check its SHA-256
//! against the release's `SHA256SUMS.txt` (both built by the public CI workflow). Installing is
//! always the user's own action, never the app's.
//!
//! Only `api.github.com` (for Deceive's release list) and `github.com` are contacted, over
//! HTTPS, with every redirect followed by hand and checked against that list. Nothing about the
//! user is sent.

use std::fmt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use windows::core::HSTRING;
use windows::Win32::Security::Cryptography::{BCryptHash, BCRYPT_SHA256_ALG_HANDLE};
use windows::Win32::Storage::FileSystem::{MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH};

use crate::fileversion::VersionInfo;
use crate::{http, json, profile};

pub const REPOSITORY: &str = "aldifhr/AccountSwitcher";
/// How often the installed copy asks which release is the latest.
pub const CHECK_EVERY: Duration = Duration::from_secs(10 * 60);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(pub u16, pub u16, pub u16);

impl Version {
    /// `1.2.3` or `v1.2.3`; no leading zeros, nothing after.
    pub fn parse(text: &str) -> Option<Version> {
        let text = text.strip_prefix('v').unwrap_or(text);
        let mut parts = text.split('.');
        let mut part = || -> Option<u16> {
            let p = parts.next()?;
            let plain = !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()) && (p == "0" || !p.starts_with('0'));
            plain.then(|| p.parse().ok()).flatten()
        };
        let v = Version(part()?, part()?, part()?);
        parts.next().is_none().then_some(v)
    }

    pub fn current() -> Version {
        Version::parse(env!("CARGO_PKG_VERSION")).expect("Cargo.toml's version is MAJOR.MINOR.PATCH")
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

/// This fork's releases page, opened in the browser when the user chooses to update.
pub fn releases_page() -> String {
    format!("https://github.com/{REPOSITORY}/releases/latest")
}

/// The release file for `version`, as named on the releases page and in `SHA256SUMS.txt`.
pub fn exe_name(version: Version) -> String {
    format!("AccountSwitcher-{version}.exe")
}

pub fn sha256(data: &[u8]) -> Option<[u8; 32]> {
    let mut out = [0u8; 32];
    unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, data, &mut out) }.ok().ok()?;
    Some(out)
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

// ---- HTTPS -----------------------------------------------------------------------------------

/// Hosts a request may go to. A URL must start with one of these exactly.
const ALLOWED: &[&str] = &["https://api.github.com/", "https://github.com/"];

/// (host, path with query) for an allowed URL.
fn split_url(url: &str) -> Option<(&str, &str)> {
    if url.bytes().any(|b| b <= b' ' || b == b'#' || b == b'\\' || b >= 0x7F) {
        return None;
    }
    let prefix = ALLOWED.iter().find(|p| url.starts_with(**p))?;
    let host = &prefix["https://".len()..prefix.len() - 1];
    Some((host, &url[prefix.len() - 1..]))
}

enum Got {
    Body(Vec<u8>),
    Status(u32),
    /// Where a redirect points (only when asked not to follow it).
    Redirect(String),
}

/// GET `url` and up to `limit` bytes of its body, following up to five redirects, each one
/// checked against the allowed hosts.
fn https_get(url: &str, limit: u64, accept_json: bool, follow: bool) -> Result<Got, String> {
    let offline = || "Couldn't reach GitHub. Check your internet connection and try again.".to_string();
    let agent = format!("AccountSwitcher/{}", Version::current());
    let session = http::Session::new(&agent, true).map_err(|_| offline())?;
    let headers =
        if accept_json { "Accept: application/vnd.github+json\r\nX-GitHub-Api-Version: 2022-11-28\r\n" } else { "" };
    let mut url = url.to_string();
    for _ in 0..=5 {
        let (host, path) = split_url(&url).ok_or("The update address isn't one AccountSwitcher trusts.")?;
        let request = http::Request { host, port: 443, path, headers, tls: http::Tls::Checked, limit };
        let got = session.get(&request).map_err(|e| match e {
            http::Error::Offline => offline(),
            http::Error::TooBig => "GitHub sent more than expected, so the check was stopped.".to_string(),
            http::Error::TooSlow => "GitHub took too long to answer. Try again later.".to_string(),
        })?;
        match got.status {
            301 | 302 | 303 | 307 | 308 => {
                url = got.location.ok_or_else(offline)?;
                if !follow {
                    return Ok(Got::Redirect(url));
                }
            }
            200 => return Ok(Got::Body(got.body)),
            other => return Ok(Got::Status(other)),
        }
    }
    Err("GitHub redirected too many times. Try again later.".into())
}

/// A test feed stands in for GitHub: `latest.json` names the latest release (`tag_name`).
fn feed_get(feed: &Path, url: &str) -> Result<Got, String> {
    let text = std::fs::read_to_string(feed.join("latest.json")).ok();
    let tag = text.and_then(|t| json::parse(&t)?.get("tag_name")?.str().map(str::to_string));
    let Some(tag) = tag else { return Ok(Got::Status(404)) };
    if url == format!("https://github.com/{REPOSITORY}/releases/latest") {
        return Ok(Got::Redirect(format!("https://github.com/{REPOSITORY}/releases/tag/{tag}")));
    }
    Ok(Got::Status(404))
}

/// GET a GitHub API address and up to `limit` bytes of its answer, by the same checked route as
/// updates. Err with nothing to show the user when it can't be read.
pub(crate) fn github_api(url: &str, limit: u64) -> Result<Vec<u8>, ()> {
    match https_get(url, limit, true, true) {
        Ok(Got::Body(b)) => Ok(b),
        _ => Err(()),
    }
}

/// The latest release's version, from where GitHub's "latest release" page redirects. This asks
/// github.com, not the API, whose limit for anonymous callers (60 requests an hour per internet
/// address, even for unchanged answers) regular checks from several PCs on one connection would use up.
/// None when there is no release yet.
pub fn latest_version() -> Result<Option<Version>, String> {
    let url = format!("https://github.com/{REPOSITORY}/releases/latest");
    let got = match profile::update_feed() {
        Some(feed) => feed_get(&feed, &url)?,
        None => https_get(&url, 0, false, false)?,
    };
    match got {
        Got::Redirect(to) => {
            let tag = to.strip_prefix(&format!("https://github.com/{REPOSITORY}/releases/tag/"));
            Ok(tag.and_then(Version::parse))
        }
        Got::Status(404) => Ok(None),
        _ => Err("GitHub couldn't say whether there's an update. Try again later.".into()),
    }
}

/// The file version in an executable's version resource.
pub fn file_version(path: &Path) -> Option<Version> {
    let (major, minor, build) = VersionInfo::read(path)?.file_version()?;
    Some(Version(major, minor, build))
}

fn rename(from: &Path, to: &Path) -> bool {
    unsafe {
        MoveFileExW(
            &HSTRING::from(from.as_os_str()),
            &HSTRING::from(to.as_os_str()),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    }
    .is_ok()
}

/// The names used beside `exe` while replacing it.
pub fn side_files(exe: &Path) -> (PathBuf, PathBuf) {
    (exe.with_extension("exe.new"), exe.with_extension("exe.old"))
}

/// Puts `bytes` (this same program, when it installs itself) in place of `exe`. The running copy
/// is renamed aside, since Windows lets a running program be renamed but not replaced; the next
/// start removes it. On any failure `exe` is left as it was.
pub fn replace(exe: &Path, bytes: &[u8], version: Version) -> Result<(), String> {
    let failed = || "AccountSwitcher couldn't install itself. Your current copy was kept.".to_string();
    let (new, old) = side_files(exe);
    let _ = std::fs::remove_file(&new);
    {
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new().write(true).create_new(true).open(&new).map_err(|_| failed())?;
        f.write_all(bytes).and_then(|_| f.sync_all()).map_err(|_| failed())?;
    }
    if file_version(&new) != Some(version) {
        let _ = std::fs::remove_file(&new);
        return Err("The copy didn't contain the expected version, so it wasn't installed.".into());
    }
    // A first install has nothing to set aside.
    if exe.exists() && !rename(exe, &old) {
        let _ = std::fs::remove_file(&new);
        return Err(failed());
    }
    if !rename(&new, exe) {
        rename(&old, exe);
        let _ = std::fs::remove_file(&new);
        return Err(failed());
    }
    Ok(())
}
