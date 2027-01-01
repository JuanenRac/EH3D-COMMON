// =============================================================================
// EH3D-COMMON - crates/project/src/inventory.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The inventory of third party components (`inventory.cdx.json`, CycloneDX in JSON) from the lock file of a build:
//! `Cargo.lock`, the `dependencies.lock` of ESP-IDF or the `package-lock.json` of npm.
//!
//! A lock file rarely states the licence, so it is asked to the caller. A licence that is missing or not recognised
//! is **unknown**, and unknown and copyleft components are named in [`warnings`]. Nothing is decided for the person:
//! a licence may require the sources to be offered, and only the person can judge that.

use std::collections::BTreeSet;
use std::path::Path;

use serde_json::{json, Value};

/// One third party component.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Component {
    /// The name.
    pub name: String,
    /// The version.
    pub version: String,
    /// The licence as an SPDX expression or the text the source gives.
    pub licence: Option<String>,
    /// Where it comes from, as a package URL.
    pub purl: String,
}

/// What a licence asks for, as far as a name can tell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum LicenceClass {
    /// Does not ask for the sources.
    Permissive,
    /// Not stated or not recognised.
    Unknown,
    /// May ask for the sources to be offered.
    Copyleft,
}

fn class_of_name(name: &str) -> LicenceClass {
    const COPYLEFT: [&str; 10] = [
        "gpl", "lgpl", "agpl", "mpl", "epl", "cddl", "eupl", "osl", "cc-by-sa", "sspl",
    ];
    const PERMISSIVE: [&str; 16] = [
        "mit",
        "apache",
        "bsd",
        "0bsd",
        "isc",
        "zlib",
        "unlicense",
        "cc0",
        "bsl",
        "unicode",
        "ofl",
        "cc-by",
        "psf",
        "python",
        "blueoak",
        "ncsa",
    ];
    let name = name.trim().trim_end_matches('+').to_ascii_lowercase();
    let family = |f: &str| {
        name == f
            || name
                .strip_prefix(f)
                .is_some_and(|r| r.starts_with('-') || r.starts_with(' '))
    };
    // these start like a permissive licence and forbid a commercial use or a changed copy
    if ["cc-by-nc", "cc-by-nd", "bsl-1.1"]
        .iter()
        .any(|f| family(f))
    {
        LicenceClass::Unknown
    } else if name.starts_with("cern-ohl-s") || name.starts_with("cern-ohl-w") || family("ms-rl") {
        LicenceClass::Copyleft
    } else if name.starts_with("cern-ohl-p") {
        LicenceClass::Permissive
    } else if COPYLEFT.iter().any(|f| family(f)) {
        LicenceClass::Copyleft
    } else if PERMISSIVE.iter().any(|f| family(f)) {
        LicenceClass::Permissive
    } else {
        LicenceClass::Unknown
    }
}

/// The class of an SPDX expression: with `OR` the person may take the easiest one, with `AND` all of them apply.
pub fn classify(licence: Option<&str>) -> LicenceClass {
    let Some(text) = licence.filter(|t| !t.trim().is_empty()) else {
        return LicenceClass::Unknown;
    };
    let spaced = text
        .replace('(', " ( ")
        .replace(')', " ) ")
        .replace('/', " OR ");
    let words: Vec<&str> = spaced.split_whitespace().collect();
    let mut at = 0;
    let found = any_of(&words, &mut at, 0);
    if at == words.len() {
        found
    } else {
        LicenceClass::Unknown
    }
}

fn any_of(words: &[&str], at: &mut usize, depth: usize) -> LicenceClass {
    let mut best = all_of(words, at, depth);
    while words.get(*at).is_some_and(|w| w.eq_ignore_ascii_case("or")) {
        *at += 1;
        best = best.min(all_of(words, at, depth));
    }
    best
}

fn all_of(words: &[&str], at: &mut usize, depth: usize) -> LicenceClass {
    let mut worst = one(words, at, depth);
    while words
        .get(*at)
        .is_some_and(|w| w.eq_ignore_ascii_case("and"))
    {
        *at += 1;
        worst = worst.max(one(words, at, depth));
    }
    worst
}

fn one(words: &[&str], at: &mut usize, depth: usize) -> LicenceClass {
    let Some(&word) = words.get(*at) else {
        return LicenceClass::Unknown;
    };
    *at += 1;
    if word == "(" {
        if depth > 16 {
            *at = words.len();
            return LicenceClass::Unknown;
        }
        let inside = any_of(words, at, depth + 1);
        if words.get(*at) == Some(&")") {
            *at += 1;
        }
        return inside;
    }
    // an exception only adds permissions
    if words
        .get(*at)
        .is_some_and(|w| w.eq_ignore_ascii_case("with"))
    {
        *at += 2.min(words.len() - *at);
    }
    class_of_name(word)
}

/// What gives the licence of a component from its name and version.
pub type LicenceOf<'a> = dyn Fn(&str, &str) -> Option<String> + 'a;

fn toml_text(line: &str, key: &str) -> Option<String> {
    let rest = line.strip_prefix(key)?.trim_start().strip_prefix('=')?;
    let rest = rest.trim_start().strip_prefix('"')?;
    Some(rest.split('"').next().unwrap_or("").to_owned())
}

/// The components of a `Cargo.lock`, and the names of the packages without a source (the members of the workspace and
/// the path dependencies), which are not listed and are told to the person. A lock file does not tell which packages
/// only serve the tests or the build, so all are listed.
pub fn from_cargo_lock(text: &str, licence: &LicenceOf<'_>) -> (Vec<Component>, Vec<String>) {
    let mut found = BTreeSet::new();
    let mut local = BTreeSet::new();
    for block in text.split("[[package]]").skip(1) {
        let field = |key: &str| block.lines().find_map(|l| toml_text(l, key));
        let (Some(name), Some(version)) = (field("name"), field("version")) else {
            continue;
        };
        if field("source").is_none() {
            local.insert(name);
            continue;
        }
        found.insert(Component {
            licence: licence(&name, &version),
            purl: format!("pkg:cargo/{name}@{version}"),
            name,
            version,
        });
    }
    (found.into_iter().collect(), local.into_iter().collect())
}

/// The licence a crate states in the registry of Cargo (`<cargo home>/registry/src/*/<name>-<version>/Cargo.toml`).
pub fn cargo_registry_licence(cargo_home: &Path, name: &str, version: &str) -> Option<String> {
    let safe = |t: &str| !t.is_empty() && !t.contains(['/', '\\', ':']) && t != "..";
    if !safe(name) || !safe(version) {
        return None;
    }
    let indexes = std::fs::read_dir(cargo_home.join("registry").join("src")).ok()?;
    for index in indexes.flatten() {
        let manifest = index
            .path()
            .join(format!("{name}-{version}"))
            .join("Cargo.toml");
        if let Ok(text) = std::fs::read_to_string(manifest) {
            return text.lines().find_map(|l| toml_text(l, "license"));
        }
    }
    None
}

/// The components of the `dependencies.lock` of an ESP-IDF project. ESP-IDF itself is Apache-2.0; for the others the
/// caller looks in `managed_components`.
pub fn from_idf_lock(text: &str, licence: &LicenceOf<'_>) -> Vec<Component> {
    let mut found = BTreeSet::new();
    let mut inside = false;
    let mut name: Option<String> = None;
    let mut version: Option<String> = None;
    let mut keep = |name: &mut Option<String>, version: &mut Option<String>| {
        if let (Some(name), Some(version)) = (name.take(), version.take()) {
            let stated = if name == "idf" {
                Some("Apache-2.0".to_owned())
            } else {
                licence(&name, &version)
            };
            found.insert(Component {
                licence: stated,
                purl: format!("pkg:generic/esp-idf/{name}@{version}"),
                name,
                version,
            });
        }
    };
    for line in text.lines() {
        let indent = line.len() - line.trim_start().len();
        let word = line.trim();
        if word.is_empty() || word.starts_with('#') {
            continue;
        }
        if indent == 0 {
            keep(&mut name, &mut version);
            inside = word == "dependencies:";
        } else if inside && indent == 2 {
            keep(&mut name, &mut version);
            name = word
                .strip_suffix(':')
                .map(|n| n.trim_matches(['"', '\'']).to_owned());
        } else if inside && indent == 4 {
            if let Some(value) = word.strip_prefix("version:") {
                version = Some(value.trim().trim_matches(['"', '\'']).to_owned());
            }
        }
    }
    keep(&mut name, &mut version);
    found.into_iter().collect()
}

/// The licence a managed component states (`managed_components/<namespace>__<name>/idf_component.yml`).
pub fn idf_component_licence(project: &Path, name: &str) -> Option<String> {
    let folder = name.replace('/', "__");
    if folder.contains(['\\', ':']) || folder.starts_with('.') {
        return None;
    }
    let file = project
        .join("managed_components")
        .join(folder)
        .join("idf_component.yml");
    std::fs::read_to_string(file)
        .ok()?
        .lines()
        .find_map(|l| l.strip_prefix("license:"))
        .map(|v| v.trim().trim_matches(['"', '\'']).to_owned())
        .filter(|v| !v.is_empty())
}

/// The components of a `package-lock.json` (version 2 or 3). What only serves development is left out.
pub fn from_package_lock(text: &str) -> Result<Vec<Component>, String> {
    let lock: Value =
        serde_json::from_str(text).map_err(|e| format!("not a package-lock.json: {e}"))?;
    let packages = lock
        .get("packages")
        .and_then(Value::as_object)
        .ok_or("package-lock.json has no \"packages\": write it again with npm 7 or later")?;
    let mut found = BTreeSet::new();
    for (path, package) in packages {
        let flag = |key: &str| package.get(key).and_then(Value::as_bool) == Some(true);
        let Some((_, name)) = path.rsplit_once("node_modules/") else {
            continue;
        };
        if flag("dev") || flag("link") {
            continue;
        }
        let text = |key: &str| package.get(key).and_then(Value::as_str);
        // an alias states the real name
        let name = text("name").unwrap_or(name).to_owned();
        let version = text("version")
            .ok_or_else(|| format!("{path} of package-lock.json has no version"))?
            .to_owned();
        found.insert(Component {
            licence: text("license").map(str::to_owned),
            purl: format!("pkg:npm/{}@{version}", name.replace('@', "%40")),
            name,
            version,
        });
    }
    Ok(found.into_iter().collect())
}

/// The CycloneDX 1.6 document of these components, the same bytes for the same components.
pub fn cyclonedx(components: &[Component]) -> Vec<u8> {
    let mut sorted: Vec<&Component> = components.iter().collect();
    sorted.sort();
    sorted.dedup();
    let list: Vec<Value> = sorted
        .into_iter()
        .map(|c| {
            let mut one =
                json!({"type": "library", "name": c.name, "version": c.version, "purl": c.purl});
            if let Some(licence) = &c.licence {
                one["licenses"] = if licence.contains([' ', '/', '(']) {
                    json!([{"expression": licence}])
                } else if class_of_name(licence) == LicenceClass::Unknown {
                    json!([{"license": {"name": licence}}])
                } else {
                    json!([{"license": {"id": licence}}])
                };
            }
            one
        })
        .collect();
    let document =
        json!({"bomFormat": "CycloneDX", "specVersion": "1.6", "version": 1, "components": list});
    let mut out = serde_json::to_vec_pretty(&document).unwrap_or_default();
    out.push(b'\n');
    out
}

fn warning(name: &str, version: &str, licence: Option<&str>) -> Option<String> {
    match classify(licence) {
        LicenceClass::Permissive => None,
        LicenceClass::Copyleft => Some(format!(
            "copyleft licence: {name} {version} ({}); it may require the sources to be offered",
            licence.unwrap_or("")
        )),
        LicenceClass::Unknown => Some(format!(
            "unknown licence: {name} {version} ({})",
            licence.unwrap_or("not stated")
        )),
    }
}

/// What the person is told about these components.
pub fn warnings(components: &[Component]) -> Vec<String> {
    components
        .iter()
        .filter_map(|c| warning(&c.name, &c.version, c.licence.as_deref()))
        .collect()
}

/// The same for the bytes of an `inventory.cdx.json`.
pub fn document_warnings(bytes: &[u8]) -> Result<Vec<String>, String> {
    let document: Value =
        serde_json::from_slice(bytes).map_err(|e| format!("not an inventory: {e}"))?;
    let components = document
        .get("components")
        .and_then(Value::as_array)
        .ok_or("the inventory has no components")?;
    let out = components.iter().filter_map(|c| {
        let text = |v: &Value, key: &str| v.get(key).and_then(Value::as_str).map(str::to_owned);
        // several entries of the list all apply
        let stated: Vec<String> = c
            .get("licenses")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|l| {
                text(l, "expression").or_else(|| {
                    let one = l.get("license")?;
                    text(one, "id").or_else(|| text(one, "name"))
                })
            })
            .collect();
        let licence = match stated.as_slice() {
            [] => None,
            [only] => Some(only.clone()),
            many => Some(format!("({})", many.join(") AND ("))),
        };
        warning(
            &text(c, "name").unwrap_or_default(),
            &text(c, "version").unwrap_or_default(),
            licence.as_deref(),
        )
    });
    Ok(out.collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use LicenceClass::{Copyleft, Permissive, Unknown};

    #[test]
    fn a_licence_expression_is_classed() {
        for (text, class) in [
            ("MIT", Permissive),
            ("MIT OR Apache-2.0", Permissive),
            ("MIT/Apache-2.0", Permissive),
            ("Apache-2.0 WITH LLVM-exception", Permissive),
            ("MIT OR Apache-2.0 OR LGPL-2.1-or-later", Permissive),
            ("(MIT OR Apache-2.0) AND Unicode-3.0", Permissive),
            ("GPL-3.0-or-later", Copyleft),
            ("LGPL-2.1+", Copyleft),
            ("MPL-2.0", Copyleft),
            ("MIT AND GPL-2.0", Copyleft),
            ("CERN-OHL-S-2.0", Copyleft),
            ("SEE LICENSE IN LICENSE.txt", Unknown),
            ("CC-BY-4.0", Permissive),
            ("CC-BY-NC-4.0", Unknown),
            ("CC-BY-ND-4.0", Unknown),
            ("CC-BY-NC-SA-4.0", Unknown),
            ("BSL-1.0", Permissive),
            ("BSL-1.1", Unknown),
            ("", Unknown),
        ] {
            assert_eq!(classify(Some(text)), class, "{text}");
        }
        assert_eq!(classify(None), Unknown);
    }

    #[test]
    fn a_cargo_lock_lists_what_has_a_source() {
        let lock = "version = 4\n\n[[package]]\nname = \"mine\"\nversion = \"0.1.0\"\n\n[[package]]\nname = \"serde\"\nversion = \"1.0.0\"\nsource = \"registry+https://example.invalid\"\n";
        let (found, local) = from_cargo_lock(lock, &|_, _| Some("MIT".into()));
        assert_eq!(local, ["mine"]);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].purl, "pkg:cargo/serde@1.0.0");
    }

    #[test]
    fn an_idf_lock_lists_its_components() {
        let lock = "dependencies:\n  espressif/led_strip:\n    component_hash: abc\n    source:\n      type: service\n    version: 2.5.5\n  idf:\n    source:\n      type: idf\n    version: 5.3.1\ndirect_dependencies:\n- idf\nversion: 2.0.0\n";
        let found = from_idf_lock(lock, &|_, _| None);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].name, "espressif/led_strip");
        assert_eq!(
            (found[0].version.as_str(), found[0].licence.as_deref()),
            ("2.5.5", None)
        );
        assert_eq!(found[1].licence.as_deref(), Some("Apache-2.0"));
    }

    #[test]
    fn a_package_lock_leaves_out_development() {
        let lock = r#"{"lockfileVersion":3,"packages":{"":{"name":"app"},
            "node_modules/@a/b":{"version":"1.0.0","license":"GPL-3.0"},
            "node_modules/t":{"version":"2.0.0","dev":true}}}"#;
        let found = from_package_lock(lock).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].purl, "pkg:npm/%40a/b@1.0.0");
        assert_eq!(warnings(&found).len(), 1);
        assert_eq!(
            document_warnings(&cyclonedx(&found)).unwrap(),
            warnings(&found)
        );
        assert!(from_package_lock(r#"{"lockfileVersion":1,"dependencies":{}}"#).is_err());
    }
}
