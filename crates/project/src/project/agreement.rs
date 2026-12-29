// =============================================================================
// EH3D-COMMON - crates/project/src/project/agreement.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! What a reader finds when the parts of a project do not agree: records of manufacture that cannot all be true
//! (`EH3D-PKG-028`), `x-` folders that are not those the signature of the project names (`029`) and a preview picture
//! that cannot be used (`030`). All of them are warnings: a person has to look, nothing is refused.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;

use eh3d_container::strictjson;
use serde_json::Value;

use super::{Project, COMMON_BRANCH, PRODUCTION_BRANCH, RELEASE_FILE};
use crate::fabrication;
use crate::meta::META_FILE;
use crate::records::files_hash;
use crate::spec::{entry_name, DOCS_ROOT};

/// The largest preview picture that is used.
const MAX_PREVIEW: u64 = 2 * 1024 * 1024;
/// The largest file of a lot, or inventory, that is read into memory to be judged; a larger one is told (`012`).
pub(super) const MAX_JUDGED: u64 = 64 * 1024 * 1024;

impl Project {
    fn value_of(&mut self, branch: &str, rel: &str) -> Option<Value> {
        let bytes = self
            .container
            .read_limited(&entry_name(branch, rel), MAX_JUDGED)
            .ok()?;
        strictjson::from_slice(&bytes).ok()
    }

    /// The record `<branch>/<branch>.json` of a branch that can be judged: with its record and in clear.
    fn manufacture_record(&mut self, branch: &str) -> Option<Value> {
        let found = self.branches.get(branch)?;
        let name = format!("{branch}.json");
        if found.record.is_none() || found.is_encrypted() || !found.files.contains_key(&name) {
            return None;
        }
        self.value_of(branch, &name)
    }

    /// The preview that `common/meta/meta.json` names, when it names one: the value of its member `preview`.
    pub(super) fn preview_member(&mut self) -> Option<Value> {
        let common = self.branches.get(COMMON_BRANCH)?;
        if common.is_encrypted() || !common.files.contains_key(META_FILE) {
            return None;
        }
        let meta = self.value_of(COMMON_BRANCH, META_FILE)?;
        meta.get("preview").filter(|v| !v.is_null()).cloned()
    }

    /// False when `common/meta/meta.json` names a preview that is not a picture of the project (`030`).
    pub(super) fn preview_is_usable(&mut self) -> bool {
        let Some(member) = self.preview_member() else {
            return true;
        };
        let Some(rel) = member.as_str().filter(|r| r.starts_with("preview/")) else {
            return false;
        };
        let size = self
            .branches
            .get(COMMON_BRANCH)
            .and_then(|b| b.files.get(rel))
            .map(|f| f.size);
        if size.is_none_or(|s| s > MAX_PREVIEW) {
            return false;
        }
        let mut start = Vec::new();
        let read = self
            .container
            .read_stream(&entry_name(COMMON_BRANCH, rel))
            .is_ok_and(|s| s.take(12).read_to_end(&mut start).is_ok());
        let extension = rel.rsplit_once('.').map_or("", |(_, e)| e);
        read && match extension.to_ascii_lowercase().as_str() {
            "png" => start.starts_with(b"\x89PNG\r\n\x1a\n"),
            "jpg" | "jpeg" => start.starts_with(b"\xff\xd8\xff"),
            "webp" => start.starts_with(b"RIFF") && start.get(8..12) == Some(b"WEBP"),
            _ => false,
        }
    }

    /// True when the member `extensions` of `project.json`, if it is there, names every `x-` folder of the file as it is
    /// and nothing else.
    pub(super) fn extensions_match(&self) -> bool {
        let stated = match self.record.extra.get(super::EXTENSIONS_MEMBER) {
            None | Some(Value::Null) => return true,
            Some(Value::Array(items)) => items,
            Some(_) => return false,
        };
        let now: BTreeMap<&str, String> = self
            .branches
            .values()
            .filter(|b| b.is_extension())
            .map(|b| {
                let files = b
                    .files
                    .iter()
                    .map(|(n, f)| (n.as_str(), f.size, f.sha256.as_str()));
                (b.id.as_str(), files_hash(files))
            })
            .collect();
        let mut seen = BTreeSet::new();
        stated.len() == now.len()
            && stated.iter().all(|item| {
                let id = item.get("id").and_then(Value::as_str).unwrap_or_default();
                let hash = item.get("content_hash").and_then(Value::as_str);
                seen.insert(id.to_owned()) && now.get(id).map(String::as_str) == hash
            })
    }

    /// The branches of manufacture whose sound records say things that cannot all be true (`028`).
    pub(super) fn disagreements(&mut self) -> BTreeSet<&'static str> {
        let mut found = BTreeSet::new();
        let firmware = self.manufacture_record("firmware");
        let plan = self.manufacture_record("test");
        let product = self.manufacture_record("product");
        let images: Option<BTreeMap<(&str, &str), &str>> = firmware.as_ref().map(|record| {
            items(record, "targets")
                .iter()
                .flat_map(|target| {
                    items(target, "images").iter().map(move |image| {
                        (
                            (word(target, "id"), word(image, "id")),
                            word(image, "sha256"),
                        )
                    })
                })
                .collect()
        });
        let steps: BTreeMap<&str, &Value> = plan
            .as_ref()
            .map_or(&[][..], |p| items(p, "steps"))
            .iter()
            .map(|step| (word(step, "id"), step))
            .collect();
        if let Some(images) = &images {
            let unknown = steps.values().any(|step| {
                step.get("firmware")
                    .filter(|f| !f.is_null())
                    .is_some_and(|f| !images.contains_key(&(word(f, "target"), word(f, "image"))))
            });
            if unknown {
                found.insert("test");
            }
        }
        // a package may leave the documents out
        let package = self
            .branches
            .get(COMMON_BRANCH)
            .is_some_and(|b| b.files.contains_key(RELEASE_FILE));
        for manual in product.as_ref().map_or(&[][..], |p| items(p, "manuals")) {
            let Some(path) = manual.get("path").and_then(Value::as_str) else {
                continue;
            };
            let inside = path.split_once('/').map_or("", |(_, rest)| rest);
            let (folder, name) = inside.split_once('/').unwrap_or((inside, ""));
            let held = self
                .branches
                .get(&format!("{DOCS_ROOT}/{folder}"))
                .is_some_and(|b| b.files.contains_key(name));
            if !package && !held {
                found.insert("product");
            }
        }

        let Some(production) = self.branches.get(PRODUCTION_BRANCH) else {
            return found;
        };
        if !self.verified || production.record.is_none() || production.is_encrypted() {
            return found;
        }
        let lots: Vec<(String, bool)> = fabrication::lots(&production.files)
            .into_iter()
            .map(|(lot, held)| (lot.to_owned(), held.contains_key("units.jsonl")))
            .collect();
        let hash_of = |id: &str| self.branches.get(id).map(|b| b.hash.clone());
        let (firmware_now, test_now) = (hash_of("firmware"), hash_of("test"));
        for (lot, has_units) in lots {
            let Some(record) = self.value_of(PRODUCTION_BRANCH, &format!("lots/{lot}/lot.json"))
            else {
                continue;
            };
            let built = record.get("built_from").cloned().unwrap_or_default();
            let built_hash = |key: &str| built.get(key).and_then(Value::as_str);
            let same_images = images.is_some() && built_hash("firmware") == firmware_now.as_deref();
            let units = if has_units {
                let name = entry_name(PRODUCTION_BRANCH, &format!("lots/{lot}/units.jsonl"));
                self.container
                    .read_limited(&name, MAX_JUDGED)
                    .unwrap_or_default()
            } else {
                Vec::new()
            };
            for line in units.split(|&b| b == b'\n').filter(|l| !l.is_empty()) {
                let Ok(unit) = strictjson::from_slice::<Value>(line) else {
                    continue;
                };
                let passed = word(&unit, "result") == "pass";
                // the last thing done counts: a unit that was repaired is programmed and tested again
                let written: BTreeMap<(&str, &str), &Value> = items(&unit, "programmed")
                    .iter()
                    .map(|p| ((word(p, "target"), word(p, "image")), p))
                    .collect();
                if let Some(images) = images.as_ref().filter(|_| same_images) {
                    let other = written
                        .iter()
                        .any(|(key, p)| images.get(key) != Some(&word(p, "sha256")));
                    if other {
                        found.insert("production");
                    }
                }
                let verified =
                    |p: &&Value| p.get("verified").and_then(Value::as_bool) == Some(true);
                if passed && !written.values().all(verified) {
                    found.insert("production");
                }
                let Some(plan) = &plan else {
                    continue;
                };
                let test = unit.get("test").filter(|t| !t.is_null());
                let same_plan = match test {
                    None => built
                        .get("test")
                        .is_none_or(|hash| hash.as_str() == test_now.as_deref()),
                    Some(test) => {
                        let stated = plan.get("plan");
                        test.get("plan") == stated.and_then(|p| p.get("id"))
                            && test.get("version") == stated.and_then(|p| p.get("version"))
                    }
                };
                let done = test.map_or(&[][..], |t| items(t, "steps"));
                if same_plan && !unit_agrees(passed, done, &steps) {
                    found.insert("production");
                }
            }
        }
        found
    }
}

/// True when the results of a unit are possible under the steps of its plan.
fn unit_agrees(passed: bool, done: &[Value], steps: &BTreeMap<&str, &Value>) -> bool {
    let last: BTreeMap<&str, &Value> = done.iter().map(|d| (word(d, "id"), d)).collect();
    let ok = |d: &Value| d.get("pass").and_then(Value::as_bool) == Some(true);
    for (name, done) in &last {
        let Some(step) = steps.get(name) else {
            return false;
        };
        let min = step.get("min").and_then(Value::as_f64);
        let max = step.get("max").and_then(Value::as_f64);
        if ok(done) && (min.is_some() || max.is_some()) {
            // a value written as text, or none, cannot be checked by anybody
            let Some(value) = done.get("value").and_then(Value::as_f64) else {
                return false;
            };
            if min.is_some_and(|m| value < m) || max.is_some_and(|m| value > m) {
                return false;
            }
        }
    }
    !passed
        || steps
            .iter()
            .filter(|(_, step)| step.get("required").and_then(Value::as_bool) != Some(false))
            .all(|(name, _)| last.get(name).is_some_and(|d| ok(d)))
}

fn items<'a>(value: &'a Value, member: &str) -> &'a [Value] {
    value
        .get(member)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

fn word<'a>(value: &'a Value, member: &str) -> &'a str {
    value
        .get(member)
        .and_then(Value::as_str)
        .unwrap_or_default()
}
