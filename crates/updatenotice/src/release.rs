// =============================================================================
// EH3D-COMMON - crates/updatenotice/src/release.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! Reading a published release: versions, the addresses that may be used, the answer of the API about the latest release and the record the release is signed with.
//! Nothing here touches the network.

/// The record of a release and its signature.
pub const RECORD: &str = "eh3d-release.json";
/// The signature of [`RECORD`].
pub const RECORD_SIG: &str = "eh3d-release.json.sig";

/// The numbers of a version (`0.2.0`, `v0.8.0.1`): one to four parts.
pub fn version_parts(v: &str) -> Option<Vec<u64>> {
    let v = v.trim().trim_start_matches(['v', 'V']);
    let parts: Vec<u64> = v
        .split('.')
        .map(|p| p.parse::<u64>().ok())
        .collect::<Option<_>>()?;
    (1..=4).contains(&parts.len()).then_some(parts)
}

/// Whether `new` is a later version than `current` (a part that is missing counts as zero). A version that cannot be read is never later.
pub fn is_newer(new: &str, current: &str) -> bool {
    let (Some(mut a), Some(mut b)) = (version_parts(new), version_parts(current)) else {
        return false;
    };
    let n = a.len().max(b.len());
    a.resize(n, 0);
    b.resize(n, 0);
    a > b
}

/// Whether an address may be used: `https`, or plain `http` only towards this same computer and only when the API address is also of this computer (the tests
/// and a local mirror).
pub fn address_allowed(url: &str, api_url: &str) -> bool {
    // The authority is read the way a browser reads it: it ends at the first `/`, `?` or `#`, and anything that
    // could hide another host (a user name before `@`, a `%` escape, a space or a control character) makes the address not local.
    fn local(u: &str) -> bool {
        let Some(rest) = u.strip_prefix("http://") else {
            return false;
        };
        // a `\` is read as a `/` by a browser and as part of a name by other readers: an address with one is not trusted
        if u.chars()
            .any(|c| c.is_control() || c.is_whitespace() || c == '\\')
        {
            return false;
        }
        let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
        if authority.contains(['@', '%']) {
            return false;
        }
        let (host, port) = if let Some(h) = authority.strip_prefix('[') {
            let Some((host, after)) = h.split_once(']') else {
                return false;
            };
            if after.is_empty() {
                (host, None)
            } else if let Some(port) = after.strip_prefix(':') {
                (host, Some(port))
            } else {
                return false;
            }
        } else {
            match authority.split_once(':') {
                Some((host, port)) => (host, Some(port)),
                None => (authority, None),
            }
        };
        // a port is one to five digits that fit 16 bits; an empty one (`host:`) is not an address to trust
        let port_ok = match port {
            None => true,
            Some(p) => {
                !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()) && p.parse::<u16>().is_ok()
            }
        };
        port_ok && matches!(host, "127.0.0.1" | "localhost" | "::1")
    }
    url.starts_with("https://")
        || (local(url) && (local(api_url) || api_url.starts_with("https://")))
}

/// The latest release as the server tells it. None of this is trusted until the signed record agrees.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Latest {
    /// The version of the tag, without the `v`.
    pub version: String,
    /// The address of the record.
    pub record_url: String,
    /// The address of its signature.
    pub signature_url: String,
}

/// Reads the answer of the API about the latest release. A draft, a pre-release, a tag that is not a version and a release without its record and signature are
/// refused.
pub fn parse_latest(text: &str) -> Result<Latest, String> {
    let v: serde_json::Value = serde_json::from_str(text).map_err(|e| format!("not JSON: {e}"))?;
    let flag = |k: &str| v.get(k).and_then(|x| x.as_bool()).unwrap_or(false);
    if flag("draft") || flag("prerelease") {
        return Err("the latest release is a draft or a pre-release".into());
    }
    let tag = v.get("tag_name").and_then(|x| x.as_str()).unwrap_or("");
    let version = tag.strip_prefix('v').unwrap_or(tag);
    if !is_plain_version(version) {
        return Err("the tag is not a version".into());
    }
    let url_of = |name: &str| {
        v.get("assets")?
            .as_array()?
            .iter()
            .find(|a| a.get("name").and_then(|n| n.as_str()) == Some(name))?
            .get("browser_download_url")?
            .as_str()
            .map(String::from)
    };
    let (Some(record_url), Some(signature_url)) = (url_of(RECORD), url_of(RECORD_SIG)) else {
        return Err(format!(
            "the release {version} has no {RECORD} with its {RECORD_SIG}"
        ));
    };
    Ok(Latest {
        version: version.to_string(),
        record_url,
        signature_url,
    })
}

/// Whether a text is a version with digits and dots only (what may be kept in a file and shown).
pub fn is_plain_version(text: &str) -> bool {
    let parts: Vec<&str> = text.split('.').collect();
    (1..=4).contains(&parts.len())
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.len() <= 9 && p.bytes().all(|b| b.is_ascii_digit()))
}

/// Checks that a record whose signature has already been checked is the record of this repository (`owner/name`) and of this version.
pub fn check_record(record: &str, repository: &str, version: &str) -> Result<(), String> {
    let bad = || format!("{RECORD} is not a record of a release");
    let v: serde_json::Value = serde_json::from_str(record).map_err(|_| bad())?;
    let s = |k: &str| v.get(k).and_then(|y| y.as_str());
    if s("format") != Some("eh3d-release")
        || v.get("format_version").and_then(|x| x.as_u64()) != Some(1)
    {
        return Err(bad());
    }
    if s("repository") != Some(repository) {
        return Err(format!("{RECORD} is the record of another program"));
    }
    if s("version") != Some(version) {
        return Err(format!(
            "{RECORD} is not the record of the version {version}"
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_compared_by_their_numbers() {
        assert!(is_newer("0.2.0", "0.1.9"));
        assert!(is_newer("v0.10.0", "0.9.9"));
        assert!(is_newer("0.8.0.1", "0.8.0"));
        assert!(!is_newer("0.2.0.0", "0.2"));
        assert!(!is_newer("0.1.9", "0.2.0"));
        assert!(!is_newer("soon", "0.2.0"));
        assert!(!is_newer("1.2.3.4.5", "0.0.1"));
    }

    #[test]
    fn plain_http_is_only_for_this_computer() {
        let api = "http://127.0.0.1:9/latest";
        assert!(address_allowed("https://github.com/x", api));
        assert!(address_allowed("http://127.0.0.1:9/r", api));
        assert!(address_allowed("http://[::1]:8080", api));
        for url in [
            "http://example.com/r",
            "http://127.0.0.1.example.com/r",
            "http://127.0.0.1@evil.example/x",
            "http://127.0.0.1\\@evil.example/x",
            "http://127.0.0.1:99999/x",
            "ftp://127.0.0.1/r",
        ] {
            assert!(!address_allowed(url, api), "{url}");
        }
        assert!(!address_allowed(
            "http://127.0.0.1:9/r",
            "http://example.com/latest"
        ));
    }

    #[test]
    fn the_latest_release_is_read_and_a_draft_a_bad_tag_or_no_record_is_refused() {
        let good = r#"{"tag_name":"v0.4.0","assets":[
            {"name":"eh3d-release.json","browser_download_url":"https://x/r"},
            {"name":"eh3d-release.json.sig","browser_download_url":"https://x/s"}]}"#;
        let latest = parse_latest(good).unwrap();
        assert_eq!(latest.version, "0.4.0");
        assert_eq!(latest.signature_url, "https://x/s");
        for bad in [
            good.replace("v0.4.0", "nightly"),
            good.replace("v0.4.0", "v0.4.0\\n"),
            good.replace("\"tag_name\"", "\"draft\":true,\"tag_name\""),
            good.replace("eh3d-release.json.sig", "other.sig"),
            "not json".to_string(),
        ] {
            assert!(parse_latest(&bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_record_is_taken_only_for_its_repository_and_version() {
        let r =
            r#"{"format":"eh3d-release","format_version":1,"repository":"o/p","version":"1.2.0"}"#;
        assert_eq!(check_record(r, "o/p", "1.2.0"), Ok(()));
        assert!(check_record(r, "o/q", "1.2.0").is_err());
        assert!(check_record(r, "o/p", "1.3.0").is_err());
        assert!(check_record("{}", "o/p", "1.2.0").is_err());
        assert!(check_record(&r.replace(":1,", ":2,"), "o/p", "1.2.0").is_err());
    }
}
