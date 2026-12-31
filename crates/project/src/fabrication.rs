// =============================================================================
// EH3D-COMMON - crates/project/src/fabrication.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The checks of the records of the branches of manufacture (`code`, `firmware`, `assembly`, `test`, `product`,
//! `production`) and of a package for a factory (`common/release.json`).
//!
//! These are the checks only ([`crate::manufacture`] reads and writes the records): nothing here runs a build, programs
//! a chip or acts on any step a record holds. A record that does not fit is the finding `EH3D-PKG-015` of its branch.

use std::collections::{BTreeMap, BTreeSet};

use eh3d_container::strictjson;
use serde_json::{Map, Value};

use crate::project::Branch;
use crate::project::FileInfo;
use crate::records::{try_signing_message, SignatureRecord};
use crate::security::{status_of, SignatureStatus, Verifier};

/// The label of the message of the signature of a production lot.
const LOT_SIGNATURE_LABEL: &str = "eh3d-lot-signature-v1";
/// The signature file of a lot, inside its folder.
pub(crate) const LOT_SIGNATURE_FILE: &str = "signature.json";
/// The languages whose texts are looked at; a language of a later version is carried and not judged.
const LANGUAGES: [&str; 8] = ["en", "es", "de", "fr", "it", "ja", "zh", "pt-PT"];

/// The branches that have one record named after them.
pub(crate) const RECORD_BRANCHES: [&str; 5] = ["code", "firmware", "assembly", "test", "product"];

/// What goes wrong, in English.
type Outcome = Result<(), String>;

/// The bytes of one file of the branch being checked, by its name inside the branch.
pub(crate) type Read<'a> = dyn FnMut(&str) -> Result<Vec<u8>, String> + 'a;

/// The files of a branch, by their name inside it.
pub(crate) type Files = BTreeMap<String, FileInfo>;

// ----- shapes --------------------------------------------------------------------------------

/// What a text must look like.
#[derive(Clone, Copy)]
enum Text {
    Any,
    /// Between these numbers of characters.
    Length(usize, usize),
    /// An identifier of a record: 1 to 64 letters, digits and `._-`, starting with a letter or digit.
    Id,
    /// 64 lowercase hexadecimal digits.
    Hash,
    /// A UUID of version 7.
    Uuid7,
    /// The name of a lot.
    Lot,
    /// The code of an operator or a station, never a name.
    Code,
    /// A file below this folder.
    Below(&'static str),
    /// `1.<digits>`.
    CycloneVersion,
}

impl Text {
    fn fits(self, text: &str) -> bool {
        let id_byte = |b: u8| b.is_ascii_alphanumeric() || b"._-".contains(&b);
        let code_byte = |b: u8| b.is_ascii_uppercase() || b.is_ascii_digit() || b"_-".contains(&b);
        let low = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit();
        let hex = |b: u8| b.is_ascii_digit() || (b'a'..=b'f').contains(&b);
        let bytes = text.as_bytes();
        match self {
            Text::Any => true,
            Text::Length(least, most) => (least..=most).contains(&text.chars().count()),
            Text::Id => {
                (1..=64).contains(&bytes.len())
                    && bytes[0].is_ascii_alphanumeric()
                    && bytes.iter().all(|&b| id_byte(b))
            }
            Text::Hash => bytes.len() == 64 && bytes.iter().all(|&b| hex(b)),
            Text::Uuid7 => {
                bytes.len() == 36
                    && bytes.iter().enumerate().all(|(at, &b)| match at {
                        8 | 13 | 18 | 23 => b == b'-',
                        14 => b == b'7',
                        19 => b"89ab".contains(&b),
                        _ => hex(b),
                    })
            }
            Text::Lot => {
                (1..=32).contains(&bytes.len())
                    && low(bytes[0])
                    && low(bytes[bytes.len() - 1])
                    && bytes.iter().all(|&b| low(b) || b == b'-')
            }
            Text::Code => {
                (1..=16).contains(&bytes.len())
                    && (bytes[0].is_ascii_uppercase() || bytes[0].is_ascii_digit())
                    && bytes.iter().all(|&b| code_byte(b))
            }
            Text::Below(folder) => text.strip_prefix(folder).is_some_and(|r| !r.is_empty()),
            Text::CycloneVersion => text
                .strip_prefix("1.")
                .is_some_and(|r| !r.is_empty() && r.bytes().all(|b| b.is_ascii_digit())),
        }
    }
}

/// The shape of a value.
#[derive(Clone, Copy)]
enum Shape {
    Bool,
    Text(Text),
    Number,
    /// A number that is not negative.
    NotNegative,
    /// An integer of at least this.
    Integer(u64),
    /// The version of a record.
    SchemaOne,
    /// The word `CycloneDX`.
    CycloneDx,
    /// A number, a text or null.
    Measure,
    /// A list of any values.
    List,
    /// A list of at most so many items of one shape.
    Items(&'static Shape, usize),
    /// An object with these members; others are carried and not judged.
    Object(&'static [Member]),
    /// An object whose every member has one shape.
    Each(&'static Shape),
}

/// One member of an object.
struct Member {
    name: &'static str,
    required: bool,
    shape: Shape,
}

const fn must(name: &'static str, shape: Shape) -> Member {
    Member {
        name,
        required: true,
        shape,
    }
}

const fn may(name: &'static str, shape: Shape) -> Member {
    Member {
        name,
        required: false,
        shape,
    }
}

const ANY_LIST: usize = usize::MAX;
const TEXT: Shape = Shape::Text(Text::Any);
const WORD: Shape = Shape::Text(Text::Length(1, usize::MAX));
const ID: Shape = Shape::Text(Text::Id);
const HASH: Shape = Shape::Text(Text::Hash);
const PROJECT_ID: Shape = Shape::Text(Text::Length(1, 128));
const TEXTS: Shape = Shape::Each(&TEXT);

const TOOL: Shape = Shape::Object(&[must("name", WORD), must("version", WORD)]);
const TOOLS: Shape = Shape::Items(&TOOL, ANY_LIST);

const RELEASE: Shape = Shape::Object(&[
    must("schema", Shape::SchemaOne),
    must("id", Shape::Text(Text::Uuid7)),
    may("created", TEXT),
    must("profile", WORD),
    must("project_id", PROJECT_ID),
    may("marked", Shape::Items(&WORD, ANY_LIST)),
    may("revision", TEXT),
    must(
        "source",
        Shape::Object(&[
            must("content_hash", HASH),
            must(
                "branches",
                Shape::Items(
                    &Shape::Object(&[
                        must("id", WORD),
                        must("format", WORD),
                        must("content_hash", HASH),
                        must("included", Shape::Bool),
                    ]),
                    ANY_LIST,
                ),
            ),
        ]),
    ),
]);

const CODE: Shape = Shape::Object(&[
    must("schema", Shape::SchemaOne),
    must(
        "projects",
        Shape::Items(
            &Shape::Object(&[
                must("id", ID),
                must("name", WORD),
                may("components", Shape::Items(&WORD, ANY_LIST)),
                may(
                    "revision",
                    Shape::Object(&[
                        must("vcs", WORD),
                        must("commit", WORD),
                        may("dirty", Shape::Bool),
                    ]),
                ),
                must(
                    "build",
                    Shape::Object(&[
                        must("toolchain", TOOLS),
                        must("command", TEXT),
                        may("options", TEXT),
                        may(
                            "dependencies",
                            Shape::Items(
                                &Shape::Object(&[
                                    must("name", WORD),
                                    must("version", WORD),
                                    may("sha256", HASH),
                                    may("url", TEXT),
                                ]),
                                ANY_LIST,
                            ),
                        ),
                    ]),
                ),
            ]),
            1000,
        ),
    ),
]);

const FIRMWARE: Shape = Shape::Object(&[
    must("schema", Shape::SchemaOne),
    must(
        "targets",
        Shape::Items(
            &Shape::Object(&[
                must("id", ID),
                must(
                    "component",
                    Shape::Object(&[
                        must("chip", WORD),
                        may("reference", WORD),
                        may("part_number", WORD),
                    ]),
                ),
                must("interface", WORD),
                must(
                    "images",
                    Shape::Items(
                        &Shape::Object(&[
                            must("id", ID),
                            must("file", Shape::Text(Text::Below("images/"))),
                            must("kind", WORD),
                            may("address", Shape::Integer(0)),
                            must("version", WORD),
                            must("size", Shape::Integer(0)),
                            must("sha256", HASH),
                            may("reproducible", Shape::Bool),
                            may(
                                "source",
                                Shape::Object(&[
                                    may("branch_hash", HASH),
                                    may("revision", TEXT),
                                    may("toolchain", TOOLS),
                                ]),
                            ),
                            may("signed_with", TEXT),
                        ]),
                        ANY_LIST,
                    ),
                ),
                must(
                    "steps",
                    Shape::Items(
                        &Shape::Object(&[
                            must("kind", WORD),
                            may("image", ID),
                            may(
                                "region",
                                Shape::Object(&[
                                    must("address", Shape::Integer(0)),
                                    must("size", Shape::Integer(0)),
                                ]),
                            ),
                            may("name", WORD),
                            may("value", TEXT),
                            may("irreversible", Shape::Bool),
                        ]),
                        ANY_LIST,
                    ),
                ),
            ]),
            1000,
        ),
    ),
]);

const ASSEMBLY: Shape = Shape::Object(&[
    must("schema", Shape::SchemaOne),
    must(
        "parts",
        Shape::Items(
            &Shape::Object(&[
                must("id", ID),
                must("name", WORD),
                must("quantity", Shape::Integer(1)),
                may("manufacturer", TEXT),
                may("part_number", TEXT),
                may("file", WORD),
            ]),
            ANY_LIST,
        ),
    ),
    must(
        "steps",
        Shape::Items(
            &Shape::Object(&[
                must("id", ID),
                must("title", TEXTS),
                may("text", TEXTS),
                may(
                    "parts",
                    Shape::Items(
                        &Shape::Object(&[must("id", ID), must("quantity", Shape::Integer(1))]),
                        ANY_LIST,
                    ),
                ),
                may(
                    "media",
                    Shape::Items(&Shape::Text(Text::Below("media/")), ANY_LIST),
                ),
                may("torque_nm", Shape::NotNegative),
                may("adhesive", TEXT),
            ]),
            ANY_LIST,
        ),
    ),
]);

const TEST: Shape = Shape::Object(&[
    must("schema", Shape::SchemaOne),
    must(
        "plan",
        Shape::Object(&[must("id", ID), must("version", Shape::Integer(1))]),
    ),
    may(
        "instruments",
        Shape::Items(
            &Shape::Object(&[must("id", ID), must("name", WORD)]),
            ANY_LIST,
        ),
    ),
    must(
        "steps",
        Shape::Items(
            &Shape::Object(&[
                must("id", ID),
                must("title", TEXTS),
                must("kind", WORD),
                may("instrument", ID),
                may("unit", TEXT),
                may("min", Shape::Number),
                may("max", Shape::Number),
                may("expected", TEXT),
                may("required", Shape::Bool),
                may(
                    "firmware",
                    Shape::Object(&[must("target", ID), must("image", ID)]),
                ),
            ]),
            ANY_LIST,
        ),
    ),
]);

const PRINTED: Shape = Shape::Items(
    &Shape::Object(&[must("id", ID), must("file", WORD), may("variant", ID)]),
    ANY_LIST,
);

const PRODUCT: Shape = Shape::Object(&[
    must("schema", Shape::SchemaOne),
    must(
        "variants",
        Shape::Items(
            &Shape::Object(&[must("id", ID), must("name", TEXTS), may("sku", TEXT)]),
            ANY_LIST,
        ),
    ),
    may("labels", PRINTED),
    may("packaging", PRINTED),
    may(
        "manuals",
        Shape::Items(
            &Shape::Object(&[may("lang", TEXT), may("path", WORD), may("url", TEXT)]),
            ANY_LIST,
        ),
    ),
    may(
        "declarations",
        Shape::Items(
            &Shape::Object(&[
                must("kind", WORD),
                must("file", WORD),
                may("standard", TEXT),
            ]),
            ANY_LIST,
        ),
    ),
    may(
        "spares",
        Shape::Items(
            &Shape::Object(&[must("part_number", WORD), must("name", WORD)]),
            ANY_LIST,
        ),
    ),
    may("support", Shape::Object(&[must("url", TEXT)])),
]);

const INVENTORY: Shape = Shape::Object(&[
    must("bomFormat", Shape::CycloneDx),
    must("specVersion", Shape::Text(Text::CycloneVersion)),
    may("version", Shape::Integer(0)),
    must(
        "components",
        Shape::Items(
            &Shape::Object(&[
                must("type", WORD),
                must("name", WORD),
                may("version", TEXT),
                may("licenses", Shape::List),
            ]),
            ANY_LIST,
        ),
    ),
]);

const LOT: Shape = Shape::Object(&[
    must("schema", Shape::SchemaOne),
    must("lot", Shape::Text(Text::Lot)),
    must("project_id", PROJECT_ID),
    may("release", TEXT),
    may("prototype", Shape::Bool),
    must("quantity", Shape::Integer(0)),
    may("started", TEXT),
    may("finished", TEXT),
    may("built_from", Shape::Each(&HASH)),
]);

const UNIT: Shape = Shape::Object(&[
    must("serial", Shape::Text(Text::Length(1, 128))),
    must("result", WORD),
    may("operator", Shape::Text(Text::Code)),
    may("station", Shape::Text(Text::Code)),
    may("at", TEXT),
    may("device_id", Shape::Text(Text::Length(0, 128))),
    may(
        "programmed",
        Shape::Items(
            &Shape::Object(&[
                must("target", ID),
                must("image", ID),
                must("sha256", HASH),
                must("verified", Shape::Bool),
            ]),
            ANY_LIST,
        ),
    ),
    may(
        "test",
        Shape::Object(&[
            must("plan", ID),
            must("version", Shape::Integer(1)),
            must(
                "steps",
                Shape::Items(
                    &Shape::Object(&[
                        must("id", ID),
                        must("pass", Shape::Bool),
                        may("value", Shape::Measure),
                    ]),
                    ANY_LIST,
                ),
            ),
        ]),
    ),
]);

const ISSUE: Shape = Shape::Object(&[
    must("code", ID),
    may("serial", WORD),
    may("step", ID),
    may("action", WORD),
    may("note", Shape::Text(Text::Length(0, 1000))),
]);

/// Where `value` does not have `shape`, naming the member.
fn fits(shape: Shape, value: &Value, path: &str) -> Outcome {
    let ok = match shape {
        Shape::Bool => value.is_boolean(),
        Shape::Text(text) => value.as_str().is_some_and(|s| text.fits(s)),
        Shape::Number => value.is_number(),
        Shape::NotNegative => value.as_f64().is_some_and(|n| n >= 0.0),
        Shape::Integer(least) => value.as_u64().is_some_and(|n| n >= least),
        Shape::SchemaOne => value.as_u64() == Some(1),
        Shape::CycloneDx => value.as_str() == Some("CycloneDX"),
        Shape::Measure => value.is_number() || value.is_string() || value.is_null(),
        Shape::List => value.is_array(),
        Shape::Items(item, most) => {
            let Some(items) = value.as_array().filter(|i| i.len() <= most) else {
                return Err(format!("{path} is not a list of the allowed length"));
            };
            for (at, one) in items.iter().enumerate() {
                fits(*item, one, &format!("{path}[{at}]"))?;
            }
            true
        }
        Shape::Object(members) => {
            let Some(object) = value.as_object() else {
                return Err(format!("{path} is not an object"));
            };
            for member in members {
                let at = format!("{path}.{}", member.name);
                match object.get(member.name) {
                    Some(found) => fits(member.shape, found, &at)?,
                    None if member.required => return Err(format!("{at} is missing")),
                    None => {}
                }
            }
            true
        }
        Shape::Each(item) => {
            let Some(object) = value.as_object() else {
                return Err(format!("{path} is not an object"));
            };
            for (name, one) in object {
                fits(*item, one, &format!("{path}.{name}"))?;
            }
            true
        }
    };
    if ok {
        Ok(())
    } else {
        Err(format!("{path} has not the shape of the record"))
    }
}

/// Reads one JSON record of a branch and checks its shape.
fn record(read: &mut Read<'_>, name: &str, shape: Shape) -> Result<Value, String> {
    let value: Value = strictjson::from_slice(&read(name)?)
        .map_err(|e| format!("{name} is not a valid record: {e}"))?;
    fits(shape, &value, name)?;
    Ok(value)
}

// ----- rules that a shape does not say -------------------------------------------------------

fn require(ok: bool, why: &str) -> Outcome {
    if ok {
        Ok(())
    } else {
        Err(why.to_owned())
    }
}

/// The items of a member that is a list, none when it is not there.
fn items<'a>(value: &'a Value, member: &str) -> &'a [Value] {
    value
        .get(member)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

/// A text member, empty when it is not there.
fn text<'a>(value: &'a Value, member: &str) -> &'a str {
    value.get(member).and_then(Value::as_str).unwrap_or("")
}

/// The items of a list by their `id`, which appears once.
fn unique(list: &[Value]) -> Result<BTreeMap<&str, &Value>, String> {
    let mut found = BTreeMap::new();
    for item in list {
        let id = text(item, "id");
        require(
            found.insert(id, item).is_none(),
            "an identifier appears twice",
        )?;
    }
    Ok(found)
}

/// A text in several languages: English is there when any is, and no control character but a line feed.
fn localized(value: Option<&Value>) -> Outcome {
    let Some(map) = value.and_then(Value::as_object) else {
        return Ok(());
    };
    require(
        map.is_empty() || map.contains_key("en"),
        "a text lacks English",
    )?;
    let clean = map
        .iter()
        .filter(|(language, _)| LANGUAGES.contains(&language.as_str()))
        .all(|(_, t)| {
            t.as_str()
                .is_some_and(|t| !t.chars().any(|c| c.is_control() && c != '\n'))
        });
    require(clean, "a text holds a control character")
}

fn web_address(value: Option<&Value>) -> Outcome {
    let ok = value.and_then(Value::as_str).is_some_and(|url| {
        (url.starts_with("http://") || url.starts_with("https://"))
            && url.chars().count() <= 2048
            && !url.chars().any(|c| c.is_whitespace() || c.is_control())
    });
    require(ok, "an address is not a web address")
}

fn check_firmware(record: &Value, files: &Files) -> Outcome {
    for target in unique(items(record, "targets"))?.values() {
        let images = unique(items(target, "images"))?;
        for image in images.values() {
            let held = files.get(text(image, "file"));
            let same = held.is_some_and(|f| {
                image.get("size").and_then(Value::as_u64) == Some(f.size)
                    && text(image, "sha256") == f.sha256
            });
            require(same, "an image is not the file of the branch it states")?;
            require(
                text(image, "kind") != "bin" || image.get("address").is_some(),
                "a raw image has no address",
            )?;
        }
        for step in items(target, "steps") {
            match text(step, "kind") {
                "write" | "verify" => require(
                    images.contains_key(text(step, "image")),
                    "a step names no image of its target",
                )?,
                "fuse" => require(
                    step.get("name").is_some() && step.get("value").is_some(),
                    "a fuse step needs a name and a value",
                )?,
                // the value of a credential is made where the unit is made, never written here
                "provision" => require(
                    step.get("name").is_some() && step.get("value").is_none(),
                    "a provisioning step needs a name and holds no value",
                )?,
                _ => {}
            }
        }
    }
    Ok(())
}

fn check_assembly(record: &Value, files: &Files) -> Outcome {
    let parts = unique(items(record, "parts"))?;
    let held = |name: &str| files.contains_key(name);
    require(
        parts
            .values()
            .all(|p| p.get("file").and_then(Value::as_str).is_none_or(held)),
        "a part names a file that is not in the branch",
    )?;
    for step in unique(items(record, "steps"))?.values() {
        localized(step.get("title"))?;
        localized(step.get("text"))?;
        require(
            items(step, "parts")
                .iter()
                .all(|used| parts.contains_key(text(used, "id"))),
            "a step uses a part that is not listed",
        )?;
        require(
            items(step, "media")
                .iter()
                .all(|m| m.as_str().is_some_and(held)),
            "a step shows a file that is not in the branch",
        )?;
    }
    Ok(())
}

fn check_test(record: &Value) -> Outcome {
    let instruments = unique(items(record, "instruments"))?;
    for step in unique(items(record, "steps"))?.values() {
        localized(step.get("title"))?;
        require(
            step.get("instrument").is_none() || instruments.contains_key(text(step, "instrument")),
            "a step uses an instrument that is not listed",
        )?;
        let limit = |m: &str| step.get(m).and_then(Value::as_f64);
        if let (Some(min), Some(max)) = (limit("min"), limit("max")) {
            require(min <= max, "a minimum is above its maximum")?;
        }
    }
    Ok(())
}

fn check_product(record: &Value, files: &Files) -> Outcome {
    let variants = unique(items(record, "variants"))?;
    for variant in variants.values() {
        localized(variant.get("name"))?;
    }
    let held = |item: &Value| files.contains_key(text(item, "file"));
    for member in ["labels", "packaging"] {
        for item in unique(items(record, member))?.values() {
            require(
                held(item)
                    && (item.get("variant").is_none()
                        || variants.contains_key(text(item, "variant"))),
                "a label or a package names a file or a variant that is not there",
            )?;
        }
    }
    require(
        items(record, "declarations").iter().all(held),
        "a declaration names a file that is not in the branch",
    )?;
    for manual in items(record, "manuals") {
        require(
            manual.get("path").is_some() != manual.get("url").is_some(),
            "a manual has a path or an address",
        )?;
        if manual.get("url").is_some() {
            web_address(manual.get("url"))?;
        } else {
            require(
                text(manual, "path").starts_with("docs/"),
                "a manual is a document of docs/",
            )?;
        }
    }
    if let Some(support) = record.get("support") {
        web_address(support.get("url"))?;
    }
    Ok(())
}

/// Checks `<branch>/<branch>.json` of one of the [`RECORD_BRANCHES`].
pub(crate) fn check_record(branch: &str, files: &Files, read: &mut Read<'_>) -> Outcome {
    let name = format!("{branch}.json");
    match branch {
        "code" => unique(items(&record(read, &name, CODE)?, "projects")).map(|_| ()),
        "firmware" => check_firmware(&record(read, &name, FIRMWARE)?, files),
        "assembly" => check_assembly(&record(read, &name, ASSEMBLY)?, files),
        "test" => check_test(&record(read, &name, TEST)?),
        "product" => check_product(&record(read, &name, PRODUCT)?, files),
        _ => Ok(()),
    }
}

/// Checks the inventory of the software of `code` or `firmware` (CycloneDX, the members used).
pub(crate) fn check_inventory(name: &str, read: &mut Read<'_>) -> Outcome {
    record(read, name, INVENTORY).map(|_| ())
}

/// Checks `common/release.json`, which says what a package for a factory was made from. Editable sources (`code`,
/// `cad` and the imported originals under `origin/`) leave only when the person marked them, except for a developer.
pub(crate) fn check_release(
    name: &str,
    read: &mut Read<'_>,
    project_id: &str,
    branches: &BTreeMap<String, Branch>,
) -> Outcome {
    let release = record(read, name, RELEASE)?;
    require(
        text(&release, "project_id") == project_id,
        "the package was made from another project",
    )?;
    let there = |id: &str| branches.contains_key(id) && !id.starts_with("x-");
    let listed = release
        .get("source")
        .map_or(&[][..], |s| items(s, "branches"));
    require(
        listed
            .iter()
            .filter(|b| b.get("included").and_then(Value::as_bool) == Some(true))
            .all(|b| there(text(b, "id"))),
        "a branch stated as included is not in the file",
    )?;
    if text(&release, "profile") == "developer" {
        return Ok(());
    }
    let mut present: BTreeSet<&str> = ["code", "cad"]
        .into_iter()
        .filter(|word| there(word) || there(&format!("docs/{word}")))
        .collect();
    present.extend(
        branches
            .values()
            .filter(|b| !b.is_extension())
            .flat_map(|b| b.files.keys())
            .filter_map(|f| crate::project::export::source_word(f)),
    );
    let marked: BTreeSet<&str> = items(&release, "marked")
        .iter()
        .filter_map(Value::as_str)
        .collect();
    require(
        present.is_subset(&marked),
        "editable sources are in the package and were not marked for it",
    )
}

// ----- the lots of production ----------------------------------------------------------------

/// The files of `production` grouped by lot: `lots/<lot>/<file>`, keyed by the name inside the lot.
pub(crate) fn lots(files: &Files) -> BTreeMap<&str, BTreeMap<&str, &FileInfo>> {
    let mut lots: BTreeMap<&str, BTreeMap<&str, &FileInfo>> = BTreeMap::new();
    for (name, info) in files {
        let mut parts = name.splitn(3, '/');
        if let (Some("lots"), Some(lot), Some(inside)) = (parts.next(), parts.next(), parts.next())
        {
            lots.entry(lot).or_default().insert(inside, info);
        }
    }
    lots
}

/// The records of a lines file: each line ends with a line feed.
fn lines(bytes: &[u8], shape: Shape, name: &str) -> Result<Vec<Value>, String> {
    if bytes.is_empty() {
        return Ok(Vec::new());
    }
    let Some(body) = bytes.strip_suffix(b"\n") else {
        return Err(format!("{name} does not end with a line feed"));
    };
    body.split(|&b| b == b'\n')
        .map(|line| {
            let value: Value = strictjson::from_slice(line)
                .map_err(|e| format!("a line of {name} is not a valid record: {e}"))?;
            fits(shape, &value, name)?;
            Ok(value)
        })
        .collect()
}

/// Checks the records of one lot.
pub(crate) fn check_lot(
    lot: &str,
    held: &BTreeMap<&str, &FileInfo>,
    read: &mut Read<'_>,
    project_id: &str,
) -> Outcome {
    require(Text::Lot.fits(lot), "the name of a lot is not valid")?;
    let folder = format!("lots/{lot}/");
    require(held.contains_key("lot.json"), "a lot has no lot.json")?;
    let found = record(read, &format!("{folder}lot.json"), LOT)?;
    require(
        text(&found, "lot") == lot && text(&found, "project_id") == project_id,
        "the record of the lot names another lot or another project",
    )?;
    if held.contains_key("units.jsonl") {
        let name = format!("{folder}units.jsonl");
        let mut serials = BTreeSet::new();
        for unit in lines(&read(&name)?, UNIT, &name)? {
            require(
                serials.insert(text(&unit, "serial").to_owned()),
                "a serial number appears twice in a lot",
            )?;
        }
    }
    if held.contains_key("issues.jsonl") {
        let name = format!("{folder}issues.jsonl");
        lines(&read(&name)?, ISSUE, &name)?;
    }
    Ok(())
}

/// The state of the signature of a lot, which stays valid when the lot is copied into another file: it covers the
/// names, sizes and hashes of the files of the lot, the lot and the project. `None` when the lot has none.
pub(crate) fn lot_signature(
    lot: &str,
    held: &BTreeMap<&str, &FileInfo>,
    read: &mut Read<'_>,
    project_id: &str,
    verifier: Option<&dyn Verifier>,
) -> Option<SignatureStatus> {
    if !held.contains_key(LOT_SIGNATURE_FILE) {
        return None;
    }
    let signature = read(&format!("lots/{lot}/{LOT_SIGNATURE_FILE}"))
        .ok()
        .and_then(|bytes| strictjson::from_slice::<SignatureRecord>(&bytes).ok());
    let Some(signature) = signature else {
        return Some(SignatureStatus::Invalid);
    };
    Some(match lot_message(lot, held, project_id) {
        Some(message) => status_of(Some(&signature), &message, verifier),
        None => SignatureStatus::Invalid,
    })
}

/// The message of the signature of a lot.
pub(crate) fn lot_message(
    lot: &str,
    held: &BTreeMap<&str, &FileInfo>,
    project_id: &str,
) -> Option<Vec<u8>> {
    // the map is sorted by the bytes of the names
    let rows: Vec<Value> = held
        .iter()
        .filter(|(name, _)| **name != LOT_SIGNATURE_FILE)
        .map(|(name, f)| {
            Value::from(vec![
                Value::from(*name),
                f.size.into(),
                f.sha256.clone().into(),
            ])
        })
        .collect();
    let mut covered = Map::new();
    covered.insert("files".into(), rows.into());
    covered.insert("lot".into(), lot.into());
    covered.insert("project_id".into(), project_id.into());
    // the message leaves the member `signature` of the record out
    try_signing_message(LOT_SIGNATURE_LABEL, &covered)
}

// ----- the images of a package ---------------------------------------------------------------

/// Whether an ELF image holds no symbol table and no debug section; `None` when it cannot be read, so that it cannot be
/// shown to be clean (extended numbering of sections included).
fn elf_is_clean(data: &[u8]) -> Option<bool> {
    let &[0x7f, b'E', b'L', b'F', class @ (1 | 2), order @ (1 | 2), ..] = data else {
        return None;
    };
    if data.len() < 52 {
        return None;
    }
    let number = |at: usize, width: usize| -> Option<u64> {
        let bytes = data.get(at..at.checked_add(width)?)?;
        let add = |n: u64, b: &u8| (n << 8) | u64::from(*b);
        Some(if order == 1 {
            bytes.iter().rev().fold(0, add)
        } else {
            bytes.iter().fold(0, add)
        })
    };
    let wide = class == 2;
    let size = |n: u64| usize::try_from(n).ok();
    let table = size(number(
        if wide { 40 } else { 32 },
        if wide { 8 } else { 4 },
    )?)?;
    let start = if wide { 58 } else { 46 };
    let width = size(number(start, 2)?)?;
    let count = size(number(start + 2, 2)?)?;
    let names = size(number(start + 4, 2)?)?;
    if table == 0 {
        return Some(true);
    }
    let end = table.checked_add(width.checked_mul(count)?)?;
    if width < if wide { 64 } else { 40 } || count == 0 || names >= count || end > data.len() {
        return None;
    }
    // (name, type, offset, size) of each section
    let mut sections = Vec::with_capacity(count);
    for index in 0..count {
        let at = table + index * width;
        let (offset, length) = if wide {
            (number(at + 24, 8)?, number(at + 32, 8)?)
        } else {
            (number(at + 16, 4)?, number(at + 20, 4)?)
        };
        sections.push((
            size(number(at, 4)?)?,
            number(at + 4, 4)?,
            size(offset)?,
            size(length)?,
        ));
    }
    let (_, _, offset, length) = sections[names];
    let text = data.get(offset..offset.checked_add(length)?)?;
    const DEBUG: [&[u8]; 5] = [
        b".debug",
        b".zdebug",
        b".stab",
        b".gnu.debug",
        b".gnu_debug",
    ];
    Some(!sections.iter().any(|&(name, kind, _, _)| {
        // type 2 is a symbol table
        let name = text.get(name..).unwrap_or_default();
        kind == 2 || DEBUG.iter().any(|d| name.starts_with(d))
    }))
}

/// In a package for a factory every ELF image of `firmware` is left without its symbols and debug sections.
/// `elves` names the files whose first bytes are those of an ELF image, so other images are not read whole.
pub(crate) fn check_clean_images(
    files: &Files,
    read: &mut Read<'_>,
    elves: &BTreeSet<String>,
) -> Outcome {
    let firmware = record(read, "firmware.json", FIRMWARE)?;
    for target in items(&firmware, "targets") {
        for image in items(target, "images") {
            let file = text(image, "file");
            require(files.contains_key(file), "an image is not in the branch")?;
            if text(image, "kind") == "elf" || elves.contains(file) {
                let data = read(file)?;
                require(
                    elf_is_clean(&data) == Some(true),
                    "an ELF image of a package keeps symbols or debug sections",
                )?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// An ELF64 little-endian image with one section of the given type and name.
    fn elf(kind: u32, name: &str) -> Vec<u8> {
        let names = format!("\0{name}\0");
        let table = 64 + names.len();
        let mut data = vec![0u8; table + 3 * 64];
        data[..6].copy_from_slice(&[0x7f, b'E', b'L', b'F', 2, 1]);
        data[40..48].copy_from_slice(&(table as u64).to_le_bytes());
        data[58..60].copy_from_slice(&64u16.to_le_bytes());
        data[60..62].copy_from_slice(&3u16.to_le_bytes());
        data[62..64].copy_from_slice(&1u16.to_le_bytes());
        data[64..table].copy_from_slice(names.as_bytes());
        let strings = table + 64;
        data[strings + 4..strings + 8].copy_from_slice(&3u32.to_le_bytes());
        data[strings + 24..strings + 32].copy_from_slice(&64u64.to_le_bytes());
        data[strings + 32..strings + 40].copy_from_slice(&(names.len() as u64).to_le_bytes());
        let other = table + 128;
        data[other..other + 4].copy_from_slice(&1u32.to_le_bytes());
        data[other + 4..other + 8].copy_from_slice(&kind.to_le_bytes());
        data
    }

    #[test]
    fn an_elf_image_with_symbols_or_debug_sections_is_not_clean() {
        assert_eq!(elf_is_clean(&elf(1, ".text")), Some(true));
        assert_eq!(elf_is_clean(&elf(2, ".symtab")), Some(false));
        assert_eq!(elf_is_clean(&elf(1, ".debug_info")), Some(false));
        assert_eq!(elf_is_clean(&elf(1, ".gnu_debuglink")), Some(false));
        assert_eq!(elf_is_clean(b"\x7fELF"), None);
        // a table that does not fit cannot be shown to be clean
        let cut = elf(1, ".text");
        assert_eq!(elf_is_clean(&cut[..cut.len() - 1]), None);
    }

    #[test]
    fn the_words_of_a_record_have_their_form() {
        assert!(Text::Uuid7.fits("0190a1b2-c3d4-7e5f-8a6b-001122334455"));
        assert!(!Text::Uuid7.fits("0190a1b2-c3d4-4e5f-8a6b-001122334455"));
        assert!(Text::Code.fits("OP-07") && !Text::Code.fits("Ana Lopez"));
        assert!(Text::Lot.fits("lot-1") && !Text::Lot.fits("-lot"));
        assert!(Text::Id.fits("esp32.main") && !Text::Id.fits(""));
        assert!(Text::CycloneVersion.fits("1.6") && !Text::CycloneVersion.fits("2.0"));
    }

    fn checked(branch: &str, record: Value, files: &[(&str, u64, &str)]) -> Outcome {
        let files: Files = files
            .iter()
            .map(|(n, size, sha256)| {
                let info = FileInfo {
                    size: *size,
                    sha256: (*sha256).to_owned(),
                };
                ((*n).to_owned(), info)
            })
            .collect();
        let bytes = serde_json::to_vec(&record).unwrap();
        check_record(branch, &files, &mut |_| Ok(bytes.clone()))
    }

    #[test]
    fn a_firmware_record_matches_its_images_and_holds_no_credential() {
        let sha = "ab".repeat(32);
        let record = |steps: Value| {
            json!({"schema": 1, "targets": [{
                "id": "main", "component": {"chip": "example"}, "interface": "uart",
                "images": [{"id": "app", "file": "images/app.bin", "kind": "bin", "address": 0,
                            "version": "1", "size": 3, "sha256": sha}],
                "steps": steps,
            }]})
        };
        let files = [("images/app.bin", 3, sha.as_str())];
        let good = record(json!([{"kind": "write", "image": "app"}, {"kind": "a new word"}]));
        assert_eq!(checked("firmware", good.clone(), &files), Ok(()));
        assert!(checked("firmware", good, &[("images/app.bin", 4, sha.as_str())]).is_err());
        for bad in [
            json!([{"kind": "write", "image": "other"}]),
            json!([{"kind": "provision", "name": "wifi", "value": "x"}]),
            json!([{"kind": "fuse", "name": "lock"}]),
        ] {
            assert!(checked("firmware", record(bad), &files).is_err());
        }
    }

    #[test]
    fn the_records_of_manufacture_name_what_is_there() {
        let assembly = json!({"schema": 1,
            "parts": [{"id": "lid", "name": "Lid", "quantity": 1}],
            "steps": [{"id": "close", "title": {"en": "Close"}, "parts": [{"id": "lid", "quantity": 1}]}]});
        assert_eq!(checked("assembly", assembly.clone(), &[]), Ok(()));
        let mut bad = assembly;
        bad["steps"][0]["parts"][0]["id"] = json!("base");
        assert!(checked("assembly", bad, &[]).is_err());
        let test = json!({"schema": 1, "plan": {"id": "p", "version": 1},
            "steps": [{"id": "v", "title": {"en": "Volts"}, "kind": "measure", "min": 3.4, "max": 3.2}]});
        assert!(checked("test", test, &[]).is_err());
        let product = json!({"schema": 1, "variants": [{"id": "a", "name": {"es": "A"}}]});
        assert!(checked("product", product, &[]).is_err());
        assert!(checked("code", json!({"schema": 2, "projects": []}), &[]).is_err());
    }
}
