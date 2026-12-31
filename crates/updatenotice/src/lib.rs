// =============================================================================
// EH3D-COMMON - crates/updatenotice/src/lib.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The notice of a new version of a program of the suite.
//!
//! It is **off** until the person turns it on: with it off no connection is opened and nothing is read from any server. Turned on, it asks GitHub for the latest
//! published release of the program (and only that), reads its signed record (`eh3d-release.json` and `eh3d-release.json.sig`) and tells the version only when the
//! signature of the release key verifies and the record names this repository and this version. It downloads no package, installs nothing and sends nothing about the
//! person or the files: the requests carry the name and the version of the program. Every answer has a size limit and every request a time limit, and it looks at
//! most once per interval (24 hours).
//!
//! The switch, the interval and the last answer are kept in a small file of the person ([`default_path`]).

#![forbid(unsafe_code)]

pub mod release;
pub mod sshsig;
pub mod words;

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The owner of the repositories of the suite.
pub const OWNER: &str = "JuanenRac";
const MAX_JSON_BYTES: u64 = 1024 * 1024;
const MAX_RECORD_BYTES: u64 = 256 * 1024;
const MAX_SETTINGS_BYTES: u64 = 4 * 1024;

/// The program that asks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct App {
    /// The name of its repository (`EH3D-ISOCAM`).
    pub repository: &'static str,
    /// The name of the program (`eh3d-isocam`).
    pub program: &'static str,
    /// The version that is running.
    pub version: &'static str,
}

impl App {
    /// Where a person gets the releases of this program. It is made here, never taken from an answer of a server.
    pub fn page(&self) -> String {
        format!(
            "https://github.com/{OWNER}/{}/releases/latest",
            self.repository
        )
    }
}

/// Where the releases are asked for and which key signs them. The programs use [`Channel::default`]; the tests put a server of this computer and a key of their own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Channel {
    /// The address of the API.
    pub api_base: String,
    /// The public key of the releases, in the base64 of an OpenSSH public key.
    pub key_b64: String,
}

impl Default for Channel {
    fn default() -> Self {
        Channel {
            api_base: "https://api.github.com".to_string(),
            key_b64: sshsig::RELEASE_KEY.to_string(),
        }
    }
}

/// What is kept between two runs of a program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    /// Whether the notice is on. Off unless the person turned it on.
    pub enabled: bool,
    /// Hours between two looks (1 to 8760).
    pub interval_hours: u64,
    /// Seconds a request may take in all (1 to 120).
    pub timeout_seconds: u64,
    /// Seconds since 1970 of the last look.
    pub last_check: u64,
    /// The last version that was told by a signed record, empty when none.
    pub latest: String,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            enabled: false,
            interval_hours: 24,
            timeout_seconds: 15,
            last_check: 0,
            latest: String::new(),
        }
    }
}

impl Settings {
    /// Reads `key = value` lines. What is not understood keeps its default, so a damaged file never turns the notice on.
    pub fn parse(text: &str) -> Settings {
        let mut s = Settings::default();
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let value = value.trim();
            let number = |low: u64, high: u64| {
                value
                    .parse::<u64>()
                    .ok()
                    .filter(|n| (low..=high).contains(n))
            };
            match key.trim() {
                "check_updates" => s.enabled = value == "on",
                "interval_hours" => {
                    s.interval_hours = number(1, 8760).unwrap_or(s.interval_hours);
                }
                "timeout_seconds" => {
                    s.timeout_seconds = number(1, 120).unwrap_or(s.timeout_seconds);
                }
                "last_check" => s.last_check = number(0, u64::MAX).unwrap_or(0),
                "latest" if release::is_plain_version(value) => s.latest = value.to_string(),
                _ => {}
            }
        }
        s
    }

    /// The text of the settings file.
    pub fn to_text(&self) -> String {
        format!(
            "check_updates = {}\ninterval_hours = {}\ntimeout_seconds = {}\nlast_check = {}\nlatest = {}\n",
            if self.enabled { "on" } else { "off" },
            self.interval_hours,
            self.timeout_seconds,
            self.last_check,
            self.latest
        )
    }

    /// Reads the file; a file that is not there, is too big or cannot be read gives the defaults (off).
    pub fn load(path: &Path) -> Settings {
        let mut text = String::new();
        let read = std::fs::File::open(path)
            .and_then(|f| f.take(MAX_SETTINGS_BYTES + 1).read_to_string(&mut text));
        match read {
            Ok(n) if n as u64 <= MAX_SETTINGS_BYTES => Settings::parse(&text),
            _ => Settings::default(),
        }
    }

    /// Writes the file, making its folder.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        // aside and then in place: a cut in the middle leaves the settings that were there
        let mut aside = path.as_os_str().to_owned();
        aside.push(".tmp");
        std::fs::write(&aside, self.to_text())?;
        std::fs::rename(&aside, path)
    }

    /// Whether it is time to look again at the time `now`. A last look in the future (a clock that was put back) does not stop the looks.
    pub fn due(&self, now: u64) -> bool {
        self.enabled
            && (now < self.last_check
                || now - self.last_check >= self.interval_hours.saturating_mul(3600))
    }
}

/// The settings file of a program in the folder of the person: `%APPDATA%\EH3D\<program>` on Windows, `~/Library/Application Support/EH3D/<program>` on macOS and
/// `$XDG_CONFIG_HOME/eh3d/<program>` (or `~/.config/eh3d/<program>`) elsewhere. `None` when the system does not say where that is.
pub fn default_path(program: &str) -> Option<PathBuf> {
    let var = |name: &str| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    let base = if cfg!(windows) {
        var("APPDATA")?.join("EH3D")
    } else if cfg!(target_os = "macos") {
        var("HOME")?.join("Library/Application Support/EH3D")
    } else {
        var("XDG_CONFIG_HOME")
            .or_else(|| var("HOME").map(|h| h.join(".config")))?
            .join("eh3d")
    };
    Some(base.join(program).join("update-notice.cfg"))
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn read_text(
    app: &App,
    channel: &Channel,
    url: &str,
    timeout_seconds: u64,
    max: u64,
) -> Result<String, String> {
    if !release::address_allowed(url, &channel.api_base) {
        return Err(format!("the address {url} is not allowed"));
    }
    let t = Duration::from_secs(timeout_seconds);
    let response = ureq::AgentBuilder::new()
        .timeout_connect(t)
        .timeout(t)
        .redirects(5)
        // a redirection never goes from https to plain http
        .https_only(channel.api_base.starts_with("https://"))
        .user_agent(&format!("{}/{} (update notice)", app.program, app.version))
        .build()
        .get(url)
        .set(
            "Accept",
            "application/vnd.github+json, application/octet-stream",
        )
        .call()
        .map_err(|e| match e {
            ureq::Error::Status(code, _) => format!("HTTP {code}"),
            other => format!("network: {other}"),
        })?;
    let mut buf = Vec::new();
    response
        .into_reader()
        .take(max + 1)
        .read_to_end(&mut buf)
        .map_err(|e| format!("network: {e}"))?;
    if buf.len() as u64 > max {
        return Err("the answer is too long".into());
    }
    String::from_utf8(buf).map_err(|_| "the answer is not text".into())
}

/// Asks for the latest release and gives its version when its signed record agrees. This opens connections: the callers hold the switch.
pub fn latest_signed_version(
    app: &App,
    channel: &Channel,
    timeout_seconds: u64,
) -> Result<String, String> {
    let url = format!(
        "{}/repos/{OWNER}/{}/releases/latest",
        channel.api_base, app.repository
    );
    let get = |url: &str, max: u64| read_text(app, channel, url, timeout_seconds, max);
    let latest = release::parse_latest(&get(&url, MAX_JSON_BYTES)?)?;
    let record = get(&latest.record_url, MAX_RECORD_BYTES)?;
    let signature = get(&latest.signature_url, sshsig::MAX_SIGNATURE_BYTES)?;
    sshsig::verify_with(&signature, &channel.key_b64, record.as_bytes())
        .map_err(|e| format!("{}: {e}", release::RECORD))?;
    release::check_record(
        &record,
        &format!("{OWNER}/{}", app.repository),
        &latest.version,
    )?;
    Ok(latest.version)
}

/// The notice as a window holds it: it reads the settings, looks in a thread when the notice is on and a look is due, and says what to show.
#[derive(Debug)]
pub struct Notifier {
    app: App,
    channel: Channel,
    path: Option<PathBuf>,
    settings: Settings,
    looking: Option<Receiver<Result<String, String>>>,
    failure: Option<String>,
}

impl Notifier {
    /// The notice of `app` with the settings file of the person. Reading it opens no connection; call [`Notifier::start`] to look.
    pub fn new(app: App) -> Notifier {
        Notifier::with_channel(app, Channel::default(), default_path(app.program))
    }

    /// The same with another server, key or settings file (the tests).
    pub fn with_channel(app: App, channel: Channel, path: Option<PathBuf>) -> Notifier {
        let settings = path.as_deref().map(Settings::load).unwrap_or_default();
        Notifier {
            app,
            channel,
            path,
            settings,
            looking: None,
            failure: None,
        }
    }

    /// Whether the notice is on.
    pub fn enabled(&self) -> bool {
        self.settings.enabled
    }

    /// Looks for a new version in a thread, only when the notice is on, none is being asked and the interval has passed.
    pub fn start(&mut self) {
        if self.looking.is_some() || !self.settings.due(now()) {
            return;
        }
        let (send, receive) = mpsc::channel();
        let (app, channel, timeout) = (
            self.app,
            self.channel.clone(),
            self.settings.timeout_seconds,
        );
        std::thread::spawn(move || {
            let _ = send.send(latest_signed_version(&app, &channel, timeout));
        });
        self.looking = Some(receive);
    }

    /// Takes the answer of the look when it has come. `true` while one is still being asked.
    pub fn poll(&mut self) -> bool {
        let answer = match &self.looking {
            None => return false,
            Some(r) => match r.try_recv() {
                Ok(answer) => answer,
                Err(TryRecvError::Empty) => return true,
                Err(TryRecvError::Disconnected) => Err("the look ended without an answer".into()),
            },
        };
        self.looking = None;
        // a look that failed also counts, so that a server that is down is not asked at every start
        self.settings.last_check = now();
        match answer {
            Ok(version) => {
                self.settings.latest = version;
                self.failure = None;
            }
            Err(e) => self.failure = Some(e),
        }
        // not kept: the next start looks again
        let _ = self.save();
        false
    }

    /// Turns the notice on or off and keeps it. Off, the answer of a look that is under way is not used.
    pub fn set_enabled(&mut self, enabled: bool) -> Result<(), String> {
        // the person turns it on: look now, whenever the last look was (one that failed counted too)
        if enabled && !self.settings.enabled {
            self.settings.last_check = 0;
        }
        self.settings.enabled = enabled;
        if enabled {
            self.start();
        } else {
            self.looking = None;
            self.failure = None;
        }
        self.save()
    }

    fn save(&self) -> Result<(), String> {
        let path = self
            .path
            .as_deref()
            .ok_or("there is no folder for the settings of this person")?;
        self.settings
            .save(path)
            .map_err(|e| format!("{}: {e}", path.display()))
    }

    /// The later version that is published, when the notice is on and there is one.
    pub fn available(&self) -> Option<&str> {
        (self.settings.enabled && release::is_newer(&self.settings.latest, self.app.version))
            .then_some(self.settings.latest.as_str())
    }

    /// The notice to show, in the language of the window.
    pub fn message(&self, lang: eh3d_i18n::Lang) -> Option<String> {
        self.available()
            .map(|v| words::available(lang, v, &self.app.page()))
    }

    /// Why the last look did not end well (in English, for a log).
    pub fn failure(&self) -> Option<&str> {
        self.failure.as_deref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::io::Write;
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    // A record of version 0.3.1 and its signature, made by `ssh-keygen -Y sign -n eh3d-release` with a key that exists only for these tests.
    const KEY: &str = "AAAAC3NzaC1lZDI1NTE5AAAAIAFUsLcCqoMDBShu4SfB1yzrFwOeU6b6ZcgYALJONIgu";
    const RECORD_TEXT: &str = r#"{
  "format": "eh3d-release",
  "format_version": 1,
  "repository": "JuanenRac/EH3D-BUNGARD-GUI",
  "version": "0.3.1",
  "files": [
    {
      "name": "bungard-gui-0.3.1-linux-x86_64.tar.gz",
      "arch": "linux-x86_64",
      "size": 23,
      "sha256": "385a866ef9fe053776ac449c66414ca6889c2310416f2661e3137d8d6665c573"
    }
  ]
}
"#;
    const SIGNATURE: &str = "-----BEGIN SSH SIGNATURE-----
U1NIU0lHAAAAAQAAADMAAAALc3NoLWVkMjU1MTkAAAAgAVSwtwKqgwMFKG7hJ8HXLOsXA5
5TpvplyBgAsk40iC4AAAAMZWgzZC1yZWxlYXNlAAAAAAAAAAZzaGE1MTIAAABTAAAAC3Nz
aC1lZDI1NTE5AAAAQBeERe+KxKetFBuY3TKzlQf9Tyl9g1gPI82rxpBxKcEHW9oAsLJUxX
MP5ybj3XrHMeWyyalsFfXyuNONOP/JdAI=
-----END SSH SIGNATURE-----
";

    const APP: App = App {
        repository: "EH3D-BUNGARD-GUI",
        program: "bungard-gui",
        version: "0.3.0",
    };

    /// A server of this computer that answers a release of `tag` with the record, and counts the connections.
    fn serve(tag: &str, record: &str) -> (Channel, Arc<AtomicUsize>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
        let latest = format!(
            r#"{{"tag_name":"{tag}","assets":[{{"name":"eh3d-release.json","browser_download_url":"{base}/r"}},{{"name":"eh3d-release.json.sig","browser_download_url":"{base}/s"}}]}}"#
        );
        let routes = HashMap::from([
            (
                "/repos/JuanenRac/EH3D-BUNGARD-GUI/releases/latest".to_string(),
                latest,
            ),
            ("/r".to_string(), record.to_string()),
            ("/s".to_string(), SIGNATURE.to_string()),
        ]);
        let hits = Arc::new(AtomicUsize::new(0));
        let counted = hits.clone();
        std::thread::spawn(move || {
            for connection in listener.incoming() {
                let Ok(mut c) = connection else { break };
                counted.fetch_add(1, Ordering::SeqCst);
                let mut buf = [0u8; 4096];
                let n = c.read(&mut buf).unwrap_or(0);
                let request = String::from_utf8_lossy(&buf[..n]).to_string();
                let path = request.split_whitespace().nth(1).unwrap_or("/");
                let (code, body) = match routes.get(path) {
                    Some(b) => ("200 OK", b.as_str()),
                    None => ("404 Not Found", "no"),
                };
                let _ = write!(
                    c,
                    "HTTP/1.1 {code}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
            }
        });
        let channel = Channel {
            api_base: base,
            key_b64: KEY.to_string(),
        };
        (channel, hits)
    }

    fn file(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("eh3d-notice-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d.join("update-notice.cfg")
    }

    fn clean(path: &Path) {
        if let Some(dir) = path.parent() {
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    fn finish(n: &mut Notifier) {
        for _ in 0..2000 {
            if !n.poll() {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("the look did not end");
    }

    #[test]
    fn off_as_it_comes_no_connection_is_opened() {
        let (channel, hits) = serve("v0.3.1", RECORD_TEXT);
        let path = file("off");
        let mut n = Notifier::with_channel(APP, channel, Some(path.clone()));
        assert!(!n.enabled());
        n.start();
        assert!(!n.poll());
        assert_eq!(n.available(), None);
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(hits.load(Ordering::SeqCst), 0);
        assert!(!path.exists(), "nothing is written either");
        clean(&path);
    }

    #[test]
    fn on_a_later_signed_version_is_told_once_per_interval() {
        let (channel, hits) = serve("v0.3.1", RECORD_TEXT);
        let path = file("on");
        let mut n = Notifier::with_channel(APP, channel.clone(), Some(path.clone()));
        n.set_enabled(true).unwrap();
        finish(&mut n);
        assert_eq!(n.failure(), None);
        assert_eq!(n.available(), Some("0.3.1"));
        let said = n.message(eh3d_i18n::Lang::Es).unwrap();
        assert!(
            said.contains("0.3.1") && said.contains(&APP.page()),
            "{said}"
        );
        // only the release, its record and its signature
        assert_eq!(hits.load(Ordering::SeqCst), 3);
        // the next start shows the same without asking again
        let mut again = Notifier::with_channel(APP, channel, Some(path.clone()));
        again.start();
        assert!(!again.poll());
        assert_eq!(again.available(), Some("0.3.1"));
        assert_eq!(hits.load(Ordering::SeqCst), 3);
        // and the running version that already is that one says nothing
        let newest = App {
            version: "0.3.1",
            ..APP
        };
        let same = Notifier::with_channel(newest, Channel::default(), Some(path.clone()));
        assert_eq!(same.available(), None);
        // turned off, nothing is shown
        again.set_enabled(false).unwrap();
        assert_eq!(again.available(), None);
        assert!(!Settings::load(&path).enabled);
        clean(&path);
    }

    #[test]
    fn a_record_that_does_not_agree_is_never_told() {
        for (name, tag, record) in [
            (
                "changed",
                "v0.3.1",
                RECORD_TEXT.replace("\"size\": 23", "\"size\": 24"),
            ),
            ("othertag", "v0.9.0", RECORD_TEXT.to_string()),
        ] {
            let (channel, _) = serve(tag, &record);
            let path = file(name);
            let mut n = Notifier::with_channel(APP, channel, Some(path.clone()));
            n.set_enabled(true).unwrap();
            finish(&mut n);
            assert_eq!(n.available(), None, "{name}");
            assert!(n.failure().is_some(), "{name}");
            assert!(Settings::load(&path).last_check > 0);
            clean(&path);
        }
    }

    #[test]
    fn a_damaged_file_never_turns_the_notice_on_and_the_values_have_limits() {
        for text in ["", "check_updates = yes", "check_updates=ON", "\u{0}\u{1}"] {
            assert!(!Settings::parse(text).enabled, "{text:?}");
        }
        let s = Settings::parse(
            "check_updates = on\ninterval_hours = 0\ntimeout_seconds = 9999\nlatest = 1.0\u{202e}\n",
        );
        assert_eq!(
            (s.enabled, s.interval_hours, s.timeout_seconds),
            (true, 24, 15)
        );
        assert!(s.latest.is_empty());
        assert_eq!(Settings::parse(&s.to_text()), s);
    }

    #[test]
    fn turning_the_notice_on_looks_at_once_whenever_the_last_look_was() {
        let (channel, _) = serve("v0.9.0", RECORD_TEXT);
        let mut n = Notifier::with_channel(APP, channel, None);
        n.settings.last_check = now();
        let _ = n.set_enabled(true);
        assert!(n.looking.is_some());
    }

    #[test]
    fn a_look_is_due_when_the_interval_passed_or_the_clock_went_back() {
        let s = Settings {
            enabled: true,
            last_check: 100_000,
            ..Settings::default()
        };
        assert!(!s.due(100_000 + 24 * 3600 - 1));
        assert!(s.due(100_000 + 24 * 3600));
        assert!(s.due(1));
        assert!(!Settings {
            enabled: false,
            ..s
        }
        .due(u64::MAX));
    }
}
