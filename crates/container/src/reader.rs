// =============================================================================
// EH3D-COMMON - crates/container/src/reader.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The generic container reader: bounded, streaming and strict.
//!
//! [`Container::open`] reads the central directory only (no entry is decompressed), checks every
//! rule of the spec that can be checked from it and refuses the package before reserving memory
//! for what it announces. Entries are read afterwards through [`Container::read_stream`] or
//! [`Container::read_limited`]; both stop at the limits and the budget of the spec while
//! decompressing, whatever the archive claims about its own sizes.

use std::collections::HashMap;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};
use zip::ZipArchive;

use crate::codes::PkgCode;
use crate::error::{stream_error, ContainerError, Violation};
use crate::integrity::{Integrity, ALGORITHM};
use crate::policy::{check_name, collision_key, Policy};
use crate::spec::{ContainerSpec, Method, INTEGRITY_ENTRY, PROJECT_ENTRY};
use crate::strictjson;

const EOCD_SIGNATURE: u32 = 0x0605_4b50;
const ZIP64_LOCATOR_SIGNATURE: u32 = 0x0706_4b50;
const ZIP64_EOCD_SIGNATURE: u32 = 0x0606_4b50;
const CENTRAL_SIGNATURE: u32 = 0x0201_4b50;
const LOCAL_SIGNATURE: u32 = 0x0403_4b50;
const EOCD_LEN: usize = 22;
const FLAG_ENCRYPTED: u16 = 0x0001;
const FLAG_DESCRIPTOR: u16 = 0x0008;
const FLAG_STRONG_ENCRYPTION: u16 = 0x0040;
const FLAG_UTF8: u16 = 0x0800;
/// The largest `integrity.json` the reader will hold in memory, besides the memory budget.
const MAX_INTEGRITY_BYTES: u64 = 64 * 1024 * 1024;
/// The largest central directory the reader will hold in memory.
const MAX_DIRECTORY_BYTES: u64 = 64 * 1024 * 1024;

/// What the central directory says about one entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryInfo {
    /// The name.
    pub name: String,
    /// The size once decompressed, as the archive announces it.
    pub size: u64,
    /// The size in the archive.
    pub compressed_size: u64,
    /// The CRC-32 the archive announces.
    pub crc32: u32,
    /// The compression method.
    pub method: Method,
}

/// An open container: the validated list of its entries and the stream to read them from.
pub struct Container<R: Read + Seek> {
    spec: ContainerSpec,
    entries: Vec<EntryInfo>,
    index: HashMap<String, usize>,
    archive: ZipArchive<Clipped<R>>,
    spent: Duration,
    /// The nanoseconds waited for the source (a disk, a network drive), which the time budget does not count.
    waited: Arc<AtomicU64>,
}

/// The archive as the ZIP library is let to see it: it ends with the end record that was checked
/// here, and that record says it has no comment. A comment may hold bytes that look like another
/// end record and another central directory; a library that took those would read entries that
/// none of the checks of [`Container::open`] saw.
pub(crate) struct Clipped<R> {
    inner: R,
    /// The offset of the two bytes of the comment length in the end record.
    comment_length: u64,
    position: u64,
    waited: Arc<AtomicU64>,
}

/// Adds the time since `since` to what was waited for the source.
fn note_wait(waited: &AtomicU64, since: Instant) {
    let nanos = u64::try_from(since.elapsed().as_nanos()).unwrap_or(u64::MAX);
    waited.fetch_add(nanos, Ordering::Relaxed);
}

impl<R> Clipped<R> {
    fn end(&self) -> u64 {
        self.comment_length + 2
    }
}

impl<R: Read> Read for Clipped<R> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let left = self.end().saturating_sub(self.position);
        let want = out.len().min(usize::try_from(left).unwrap_or(usize::MAX));
        if want == 0 {
            return Ok(0);
        }
        let since = Instant::now();
        let read = self.inner.read(&mut out[..want]);
        note_wait(&self.waited, since);
        let n = read?;
        for (i, byte) in out[..n].iter_mut().enumerate() {
            if self.position + i as u64 >= self.comment_length {
                *byte = 0;
            }
        }
        self.position += n as u64;
        Ok(n)
    }
}

impl<R: Read + Seek> Seek for Clipped<R> {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let target = match to {
            SeekFrom::Start(at) => Some(at),
            SeekFrom::End(by) => self.end().checked_add_signed(by),
            SeekFrom::Current(by) => self.position.checked_add_signed(by),
        };
        self.position = target.ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidInput, "a seek before the start")
        })?;
        let since = Instant::now();
        let sought = self.inner.seek(SeekFrom::Start(self.position));
        note_wait(&self.waited, since);
        sought?;
        Ok(self.position)
    }
}

fn damaged(detail: &str) -> ContainerError {
    ContainerError::Rejected(Violation::new(PkgCode::DamagedArchive, detail))
}

/// What the central directory record of an entry states, to compare its local header with.
struct Central<'a> {
    name: &'a [u8],
    flags: u16,
    method: u16,
    crc32: u32,
    compressed: u64,
    size: u64,
}

/// Why a local header with a ZIP64 extra field is refused where ZIP64 is not allowed (`005`).
const LOCAL_ZIP64: &str = "the local header of an entry has a ZIP64 extra field";

/// Checks that the local header at `at` says what the central directory says and returns where its local record ends
/// (header, name, extra field, data and data descriptor), which has to be before `end`, the central directory.
fn local_record(
    reader: &mut (impl Read + Seek),
    at: u64,
    end: u64,
    central: &Central<'_>,
    zip64: bool,
) -> Result<u64, &'static str> {
    const CUT: &str = "the local header cannot be read";
    const OTHER_NAME: &str =
        "the local header names the entry differently from the central directory";
    const OTHER: &str = "the local header says something else than the central directory";
    const PAST: &str = "the data of an entry runs into the central directory";
    let mut header = [0u8; 30];
    reader.seek(SeekFrom::Start(at)).map_err(|_| CUT)?;
    reader.read_exact(&mut header).map_err(|_| CUT)?;
    let name_len = usize::from(le16(&header, 26));
    let extra_len = usize::from(le16(&header, 28));
    let data = at.saturating_add(30 + name_len as u64 + extra_len as u64);
    if le32(&header, 0) != LOCAL_SIGNATURE || name_len != central.name.len() {
        return Err(OTHER_NAME);
    }
    let mut rest = vec![0u8; name_len + extra_len];
    reader.read_exact(&mut rest).map_err(|_| CUT)?;
    if &rest[..name_len] != central.name {
        return Err(OTHER_NAME);
    }
    if !zip64 && extra_has_zip64(&rest[name_len..]) {
        return Err(LOCAL_ZIP64);
    }
    let crc32 = le32(&header, 14);
    let mut compressed = u64::from(le32(&header, 18));
    let mut size = u64::from(le32(&header, 22));
    if zip64 && (size == u64::from(u32::MAX) || compressed == u64::from(u32::MAX)) {
        let mut offset = 0;
        if !zip64_extra(&rest[name_len..], &mut size, &mut compressed, &mut offset) {
            return Err(OTHER);
        }
    }
    let descriptor = central.flags & FLAG_DESCRIPTOR != 0;
    let stated = (crc32, compressed, size);
    let same = stated == (central.crc32, central.compressed, central.size);
    if le16(&header, 6) != central.flags
        || le16(&header, 8) != central.method
        || !(same || (descriptor && stated == (0, 0, 0)))
    {
        return Err(OTHER);
    }
    let mut stop = data.saturating_add(central.compressed);
    if descriptor {
        // 32 bit values (64 bit ones where ZIP64 is allowed), with or without the signature of a descriptor
        let mut found = [0u8; 24];
        let have = end.saturating_sub(stop).min(24) as usize;
        reader.seek(SeekFrom::Start(stop)).map_err(|_| CUT)?;
        reader.read_exact(&mut found[..have]).map_err(|_| CUT)?;
        let mut narrow = central.crc32.to_le_bytes().to_vec();
        let mut wide = narrow.clone();
        for value in [central.compressed, central.size] {
            narrow.extend_from_slice(&(value as u32).to_le_bytes());
            wide.extend_from_slice(&value.to_le_bytes());
        }
        let mut forms = vec![narrow];
        if zip64 {
            forms.push(wide);
        }
        let length = forms
            .iter()
            .find_map(|fields| {
                let mut signed = b"PK\x07\x08".to_vec();
                signed.extend_from_slice(fields);
                if found[..have].starts_with(&signed) {
                    Some(signed.len())
                } else {
                    found[..have].starts_with(fields).then_some(fields.len())
                }
            })
            .ok_or("the data descriptor says something else than the central directory")?;
        stop = stop.saturating_add(length as u64);
    }
    if stop > end {
        return Err(PAST);
    }
    Ok(stop)
}

fn le16(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}
fn le32(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}
fn le64(b: &[u8], at: usize) -> u64 {
    let mut a = [0u8; 8];
    a.copy_from_slice(&b[at..at + 8]);
    u64::from_le_bytes(a)
}

/// Where the central directory is and how many entries it has.
struct Directory {
    offset: u64,
    size: u64,
    count: u64,
    /// Where the end record starts.
    end_record: u64,
}

fn find_directory<R: Read + Seek>(
    reader: &mut R,
    len: u64,
    spec: &ContainerSpec,
) -> Result<Directory, ContainerError> {
    if len < EOCD_LEN as u64 {
        return Err(damaged("the file is too small to be an archive"));
    }
    let tail_len = len.min(EOCD_LEN as u64 + u64::from(u16::MAX));
    let mut tail = vec![0u8; tail_len as usize];
    reader.seek(SeekFrom::Start(len - tail_len))?;
    reader.read_exact(&mut tail)?;
    // The last signature that is consistent with its own comment length ends the archive.
    let mut trailing = false;
    let mut found = None;
    let mut at = tail.len() - EOCD_LEN;
    loop {
        if le32(&tail, at) == EOCD_SIGNATURE {
            let end = at + EOCD_LEN + usize::from(le16(&tail, at + 20));
            if end == tail.len() {
                found = Some(at);
                break;
            }
            if end < tail.len() {
                trailing = true;
            }
        }
        if at == 0 {
            break;
        }
        at -= 1;
    }
    let at = match found {
        Some(at) => at,
        None if trailing && spec.policy == Policy::Strict => {
            return Err(damaged("there is data after the end of the archive"))
        }
        None if trailing => {
            // The old reader tolerates data after the archive; this one cannot find where the
            // archive ends without it, so the legacy policy still refuses what it cannot place.
            return Err(damaged("the end of the archive cannot be placed"));
        }
        None => return Err(damaged("the archive is truncated: no end record")),
    };
    let eocd = &tail[at..at + EOCD_LEN];
    if le16(eocd, 4) != 0 || le16(eocd, 6) != 0 {
        return Err(damaged(
            "archives split over several disks are not supported",
        ));
    }
    let eocd_pos = len - tail_len + at as u64;
    let mut count = u64::from(le16(eocd, 10));
    let mut size = u64::from(le32(eocd, 12));
    let mut offset = u64::from(le32(eocd, 16));
    let announces_zip64 = le16(eocd, 10) == u16::MAX
        || le32(eocd, 12) == u32::MAX
        || le32(eocd, 16) == u32::MAX
        || (at >= 20 && le32(&tail, at - 20) == ZIP64_LOCATOR_SIGNATURE);
    let mut directory_end = eocd_pos;
    if announces_zip64 {
        if !spec.allow_zip64 {
            return Err(ContainerError::Rejected(Violation::new(
                PkgCode::Zip64,
                "the archive has ZIP64 records",
            )));
        }
        if at < 20 || le32(&tail, at - 20) != ZIP64_LOCATOR_SIGNATURE {
            return Err(damaged("the ZIP64 locator is missing"));
        }
        let record_pos = le64(&tail, at - 20 + 8);
        let mut record = [0u8; 56];
        if record_pos.checked_add(56).is_none_or(|end| end > len) {
            return Err(damaged("the ZIP64 end record is outside the file"));
        }
        reader.seek(SeekFrom::Start(record_pos))?;
        reader.read_exact(&mut record)?;
        if le32(&record, 0) != ZIP64_EOCD_SIGNATURE {
            return Err(damaged("the ZIP64 end record has a wrong signature"));
        }
        count = le64(&record, 32);
        size = le64(&record, 40);
        offset = le64(&record, 48);
        directory_end = record_pos;
    }
    if offset
        .checked_add(size)
        .is_none_or(|end| end > directory_end)
    {
        return Err(damaged("the central directory is outside the file"));
    }
    // the directory ends where the end record says, with no byte to spare
    if spec.policy == Policy::Strict && offset + size != directory_end {
        return Err(damaged(
            "there are bytes between the central directory and the end record",
        ));
    }
    Ok(Directory {
        offset,
        size,
        count,
        end_record: eocd_pos,
    })
}

/// The ZIP64 extended information of a central record: the fields that were 0xFFFFFFFF.
fn zip64_extra(extra: &[u8], size: &mut u64, compressed: &mut u64, offset: &mut u64) -> bool {
    let mut at = 0;
    while at + 4 <= extra.len() {
        let id = le16(extra, at);
        let len = usize::from(le16(extra, at + 2));
        let body = &extra[(at + 4).min(extra.len())..(at + 4 + len).min(extra.len())];
        if id == 1 {
            let mut p = 0;
            for field in [&mut *size, &mut *compressed, &mut *offset] {
                if *field == u64::from(u32::MAX) {
                    if p + 8 > body.len() {
                        return false;
                    }
                    *field = le64(body, p);
                    p += 8;
                }
            }
            return true;
        }
        at += 4 + len;
    }
    false
}

/// True when the extra field carries a ZIP64 block.
fn extra_has_zip64(extra: &[u8]) -> bool {
    let mut at = 0;
    while at + 4 <= extra.len() {
        if le16(extra, at) == 1 {
            return true;
        }
        at += 4 + usize::from(le16(extra, at + 2));
    }
    false
}

impl Container<File> {
    /// Opens the container stored at `path`.
    pub fn open_path(path: &Path, spec: &ContainerSpec) -> Result<Self, ContainerError> {
        Container::open(File::open(path)?, spec)
    }
}

impl<R: Read + Seek> Container<R> {
    /// Reads and validates the central directory. Nothing is decompressed. Checked here: the
    /// structure of the archive (007), ZIP64 (005), encryption and methods (006), flags (008),
    /// links and special entries (003), directory entries (004), names (001), duplicates (002),
    /// and the limits on counts and announced sizes (011). The roots, the integrity record and the
    /// format version are checked by [`Container::check_layout`],
    /// [`Container::verify_integrity`] and [`Container::open_checked`].
    pub fn open(mut reader: R, spec: &ContainerSpec) -> Result<Self, ContainerError> {
        let len = reader.seek(SeekFrom::End(0))?;
        let directory = find_directory(&mut reader, len, spec)?;
        let limits = &spec.limits;
        if directory.count > limits.max_entries as u64 {
            return Err(Violation::new(
                PkgCode::Limit,
                format!("more than {} entries", limits.max_entries),
            )
            .into());
        }
        if directory.size > MAX_DIRECTORY_BYTES {
            return Err(Violation::new(
                PkgCode::Limit,
                format!("the central directory is larger than {MAX_DIRECTORY_BYTES} bytes"),
            )
            .into());
        }
        // A record is at least 46 bytes; this also keeps the directory small enough to hold.
        let most_per_record = 46 + 3 * u64::from(u16::MAX);
        if directory.size < directory.count * 46
            || directory.size > directory.count.saturating_mul(most_per_record)
        {
            return Err(damaged(
                "the size of the central directory does not fit its entries",
            ));
        }
        let mut bytes = vec![0u8; directory.size as usize];
        reader.seek(SeekFrom::Start(directory.offset))?;
        reader.read_exact(&mut bytes)?;

        let mut entries = Vec::with_capacity(directory.count as usize);
        let mut seen: HashMap<String, String> = HashMap::new();
        let mut total: u64 = 0;
        // where each local record starts and ends (strict policy)
        let mut spans: Vec<(u64, u64)> = Vec::new();
        let mut at = 0usize;
        for _ in 0..directory.count {
            if at + 46 > bytes.len() || le32(&bytes, at) != CENTRAL_SIGNATURE {
                return Err(damaged("a record of the central directory is damaged"));
            }
            let made_by = le16(&bytes, at + 4);
            let flags = le16(&bytes, at + 8);
            let method = le16(&bytes, at + 10);
            let method_code = method;
            let crc32 = le32(&bytes, at + 16);
            let mut compressed = u64::from(le32(&bytes, at + 20));
            let mut size = u64::from(le32(&bytes, at + 24));
            let name_len = usize::from(le16(&bytes, at + 28));
            let extra_len = usize::from(le16(&bytes, at + 30));
            let comment_len = usize::from(le16(&bytes, at + 32));
            let external = le32(&bytes, at + 38);
            let mut local = u64::from(le32(&bytes, at + 42));
            let next = at + 46 + name_len + extra_len + comment_len;
            if next > bytes.len() {
                return Err(damaged("a record of the central directory is cut short"));
            }
            let name_bytes = &bytes[at + 46..at + 46 + name_len];
            let extra = &bytes[at + 46 + name_len..at + 46 + name_len + extra_len];
            at = next;

            // Names first: every later message is tied to one.
            let name = match std::str::from_utf8(name_bytes) {
                Ok(n) => n.to_owned(),
                Err(_) => {
                    return Err(Violation::new(
                        PkgCode::InvalidName,
                        "an entry name is not valid UTF-8",
                    )
                    .into())
                }
            };
            if spec.policy == Policy::Strict && !name.is_ascii() && flags & FLAG_UTF8 == 0 {
                return Err(Violation::new(
                    PkgCode::InvalidName,
                    "a name with non-ASCII characters lacks the UTF-8 flag, so its encoding would be a guess",
                )
                .at(name)
                .into());
            }

            let sizes_are_64 = size == u64::from(u32::MAX)
                || compressed == u64::from(u32::MAX)
                || local == u64::from(u32::MAX);
            if sizes_are_64 || extra_has_zip64(extra) {
                if !spec.allow_zip64 {
                    return Err(
                        Violation::new(PkgCode::Zip64, "an entry uses ZIP64 records")
                            .at(name)
                            .into(),
                    );
                }
                if !zip64_extra(extra, &mut size, &mut compressed, &mut local) {
                    return Err(damaged("a ZIP64 field is missing"));
                }
            }

            if flags & (FLAG_ENCRYPTED | FLAG_STRONG_ENCRYPTION) != 0 {
                return Err(Violation::new(PkgCode::Method, "an entry is encrypted")
                    .at(name)
                    .into());
            }
            let method = match method {
                0 => Method::Stored,
                8 => Method::Deflate,
                other => {
                    return Err(Violation::new(
                        PkgCode::Method,
                        format!("compression method {other} is not supported"),
                    )
                    .at(name)
                    .into())
                }
            };
            if !spec.methods.contains(&method) {
                return Err(Violation::new(
                    PkgCode::Method,
                    format!(
                        "compression method {method:?} is not allowed by {}",
                        spec.format_id
                    ),
                )
                .at(name)
                .into());
            }
            if spec.policy == Policy::Strict && flags & !(FLAG_UTF8 | FLAG_DESCRIPTOR) != 0 {
                return Err(Violation::new(
                    PkgCode::Flags,
                    format!("general-purpose flags {flags:#06x} are not allowed"),
                )
                .at(name)
                .into());
            }

            let host = (made_by >> 8) as u8;
            let unix_kind = if host == 3 {
                (external >> 16) & 0o170_000
            } else {
                0
            };
            if unix_kind != 0 && unix_kind != 0o100_000 && unix_kind != 0o040_000 {
                return Err(Violation::new(
                    PkgCode::SpecialEntry,
                    "a link, device or special entry",
                )
                .at(name)
                .into());
            }
            if name.ends_with('/') || unix_kind == 0o040_000 || external & 0x10 != 0 {
                return Err(
                    Violation::new(PkgCode::DirectoryEntry, "an explicit directory entry")
                        .at(name)
                        .into(),
                );
            }

            check_name(spec.policy, &name, limits.max_name_bytes).map_err(ContainerError::from)?;
            let key = if spec.policy == Policy::Strict {
                collision_key(&name)
            } else {
                name.clone()
            };
            if let Some(first) = seen.insert(key, name.clone()) {
                return Err(Violation::new(
                    PkgCode::DuplicateName,
                    format!("same as '{first}' once case and Unicode form are ignored"),
                )
                .at(name)
                .into());
            }

            let allowed = limits.max_entry_bytes_for(&name);
            if size > allowed {
                return Err(Violation::new(
                    PkgCode::Limit,
                    format!("the entry announces {size} bytes, the limit is {allowed}"),
                )
                .at(name)
                .into());
            }
            total = total.saturating_add(size);
            if total > limits.max_total_bytes {
                return Err(Violation::new(
                    PkgCode::Limit,
                    format!(
                        "the entries announce more than {} bytes",
                        limits.max_total_bytes
                    ),
                )
                .into());
            }
            if local.saturating_add(30) > directory.offset {
                return Err(damaged("an entry starts after the central directory"));
            }
            // Another reader may take what the local header says: both have to say the same.
            if spec.policy == Policy::Strict {
                let central = Central {
                    name: name_bytes,
                    flags,
                    method: method_code,
                    crc32,
                    compressed,
                    size,
                };
                match local_record(
                    &mut reader,
                    local,
                    directory.offset,
                    &central,
                    spec.allow_zip64,
                ) {
                    Ok(stop) => spans.push((local, stop)),
                    Err(why) => {
                        let code = if why == LOCAL_ZIP64 {
                            PkgCode::Zip64
                        } else {
                            PkgCode::DamagedArchive
                        };
                        return Err(Violation::new(code, why).at(name).into());
                    }
                }
            }
            entries.push(EntryInfo {
                name,
                size,
                compressed_size: compressed,
                crc32,
                method,
            });
        }
        if at != bytes.len() {
            return Err(damaged(
                "the central directory has bytes beyond its records",
            ));
        }
        // no two local records share a byte: one file holds one thing
        spans.sort_unstable();
        if spans.windows(2).any(|pair| pair[1].0 < pair[0].1) {
            return Err(damaged("the records of two entries overlap"));
        }
        let index = entries
            .iter()
            .enumerate()
            .map(|(i, e)| (e.name.clone(), i))
            .collect();
        let waited = Arc::new(AtomicU64::new(0));
        let clipped = Clipped {
            waited: Arc::clone(&waited),
            inner: reader,
            comment_length: directory.end_record + EOCD_LEN as u64 - 2,
            position: 0,
        };
        let archive = ZipArchive::new(clipped)
            .map_err(|e| damaged(&format!("the archive cannot be read: {e}")))?;
        if archive.len() != entries.len() {
            return Err(damaged("the entry count differs between the two readings"));
        }
        Ok(Container {
            spec: spec.clone(),
            entries,
            index,
            archive,
            spent: Duration::ZERO,
            waited,
        })
    }

    /// The spec this container was opened with.
    pub fn spec(&self) -> &ContainerSpec {
        &self.spec
    }

    /// The entries, in archive order. Metadata only.
    pub fn entries(&self) -> impl Iterator<Item = &EntryInfo> {
        self.entries.iter()
    }

    /// The entry called `name`, if there is one.
    pub fn entry(&self, name: &str) -> Option<&EntryInfo> {
        self.index.get(name).map(|&i| &self.entries[i])
    }

    /// The time spent decompressing so far.
    pub fn time_spent(&self) -> Duration {
        self.spent
    }

    /// Checks that every required entry exists (009) and that every other entry is under an
    /// allowed root or an extension folder (009). `integrity.json` missing is 010.
    pub fn check_layout(&self) -> Result<(), ContainerError> {
        for required in &self.spec.required_entries {
            if !self.index.contains_key(required) {
                let code = if required == INTEGRITY_ENTRY {
                    PkgCode::Integrity
                } else {
                    PkgCode::OutsideRoots
                };
                return Err(Violation::new(code, "a required entry is missing")
                    .at(required.clone())
                    .into());
            }
        }
        for e in &self.entries {
            let known = self.spec.required_entries.contains(&e.name)
                || self.spec.is_data_entry(&e.name)
                || self.spec.is_extension_entry(&e.name);
            if !known {
                return Err(Violation::new(
                    PkgCode::OutsideRoots,
                    "the entry is not under a root this format allows",
                )
                .at(e.name.clone())
                .into());
            }
        }
        Ok(())
    }

    /// A reader for one entry that stops at the limits of the spec and at the budget. A wrong
    /// CRC, a size different from the announced one or a damaged stream end as an io error that
    /// carries a [`Violation`] (see [`crate::violation_in`]).
    pub fn read_stream(&mut self, name: &str) -> Result<EntryReader<'_, R>, ContainerError> {
        let &i = self.index.get(name).ok_or_else(|| {
            ContainerError::Rejected(
                Violation::new(PkgCode::OutsideRoots, "there is no such entry").at(name),
            )
        })?;
        let info = self.entries[i].clone();
        let limit = self.spec.limits.max_entry_bytes_for(name);
        let budget = self.spec.budget;
        let file = self
            .archive
            .by_index(i)
            .map_err(|e| damaged(&format!("the entry cannot be opened: {e}")))?;
        Ok(EntryReader {
            inner: file,
            info,
            limit,
            budget,
            spent: &mut self.spent,
            waited: Arc::clone(&self.waited),
            read: 0,
        })
    }

    /// The entry as it is stored: its header and its compressed bytes, nothing decompressed.
    pub(crate) fn raw_entry(
        &mut self,
        name: &str,
    ) -> Result<zip::read::ZipFile<'_, Clipped<R>>, ContainerError> {
        let &i = self.index.get(name).ok_or_else(|| {
            ContainerError::Rejected(
                Violation::new(PkgCode::OutsideRoots, "there is no such entry").at(name),
            )
        })?;
        self.archive
            .by_index_raw(i)
            .map_err(|e| damaged(&format!("the entry cannot be opened: {e}")))
    }

    /// True when the compressed size of the deflated entry `name` counts bytes after the end of its deflate stream: they
    /// are no part of the content (`EH3D-PKG-033` in a project). Data that cannot be inflated is not told here, whoever
    /// reads the entry refuses it. The output is thrown away and stops at the announced size.
    pub fn bytes_after_stream(&mut self, name: &str) -> Result<bool, ContainerError> {
        let Some(info) = self.entry(name).cloned() else {
            return Ok(false);
        };
        if info.method != Method::Deflate {
            return Ok(false);
        }
        let mut raw = self.raw_entry(name)?;
        let mut inflater = flate2::Decompress::new(false);
        let mut input = vec![0u8; 64 * 1024];
        let mut output = vec![0u8; 64 * 1024];
        loop {
            let filled = raw.read(&mut input)?;
            if filled == 0 {
                return Ok(false);
            }
            let mut used = 0;
            loop {
                let (read, written) = (inflater.total_in(), inflater.total_out());
                let Ok(status) = inflater.decompress(
                    &input[used..filled],
                    &mut output,
                    flate2::FlushDecompress::None,
                ) else {
                    return Ok(false);
                };
                if inflater.total_out() > info.size {
                    return Ok(false);
                }
                if status == flate2::Status::StreamEnd {
                    return Ok(inflater.total_in() < info.compressed_size);
                }
                used += (inflater.total_in() - read) as usize;
                let stuck = inflater.total_in() == read && inflater.total_out() == written;
                // more input is taken once this is used and nothing is left to flush
                if stuck || (used == filled && inflater.total_out() - written < output.len() as u64)
                {
                    break;
                }
            }
        }
    }

    /// Reads a whole entry into memory, at most `max_bytes`. The announced size is checked
    /// first, so a package cannot make this reserve more than the call allows.
    pub fn read_limited(&mut self, name: &str, max_bytes: u64) -> Result<Vec<u8>, ContainerError> {
        let ceiling = max_bytes.min(self.spec.budget.max_memory_bytes);
        if let Some(info) = self.entry(name) {
            if info.size > ceiling {
                let code = if info.size > max_bytes {
                    PkgCode::Limit
                } else {
                    PkgCode::Budget
                };
                return Err(Violation::new(
                    code,
                    format!(
                        "the entry announces {} bytes, this read allows {ceiling}",
                        info.size
                    ),
                )
                .at(name)
                .into());
            }
        }
        let mut stream = self.read_stream(name)?;
        let mut out = Vec::new();
        let mut buffer = [0u8; 64 * 1024];
        loop {
            let n = stream.read(&mut buffer)?;
            if n == 0 {
                break;
            }
            if out.len() as u64 + n as u64 > ceiling {
                return Err(
                    Violation::new(PkgCode::Limit, "the entry grew past the allowed size")
                        .at(name)
                        .into(),
                );
            }
            out.extend_from_slice(&buffer[..n]);
        }
        Ok(out)
    }

    /// Checks `integrity.json` against every entry, hashing each one while it streams (the
    /// memory used does not depend on the size of the entries). Returns the record on success.
    /// The order of the checks is the one of [`Integrity::verify`].
    pub fn verify_integrity(&mut self) -> Result<Integrity, ContainerError> {
        let raw = self.read_limited(INTEGRITY_ENTRY, MAX_INTEGRITY_BYTES)?;
        let wrong = |detail: &str, entry: &str| {
            ContainerError::Rejected(Violation::new(PkgCode::Integrity, detail).at(entry))
        };
        let record: Integrity = match self.spec.policy {
            Policy::Strict => strictjson::from_slice(&raw),
            Policy::Legacy => serde_json::from_slice(&raw),
        }
        .map_err(|_| wrong("integrity.json is not a valid record", INTEGRITY_ENTRY))?;
        if record.algorithm != ALGORITHM {
            return Err(wrong(
                "the record names an unknown algorithm",
                INTEGRITY_ENTRY,
            ));
        }
        for (name, expected) in &record.files {
            if name == INTEGRITY_ENTRY || self.entry(name).is_none() {
                return Err(wrong(
                    "the record lists an entry the container does not have",
                    name,
                ));
            }
            let info = self.entry(name).cloned().expect("checked above");
            if info.size != expected.size {
                return Err(wrong("the size differs from the record", name));
            }
            let mut stream = self.read_stream(name)?;
            let mut hasher = Sha256::new();
            let mut buffer = [0u8; 64 * 1024];
            let mut count: u64 = 0;
            loop {
                let n = stream.read(&mut buffer)?;
                if n == 0 {
                    break;
                }
                count += n as u64;
                hasher.update(&buffer[..n]);
            }
            if count != expected.size {
                return Err(wrong("the size differs from the record", name));
            }
            let digest: String = hasher
                .finalize()
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect();
            if digest != expected.sha256 {
                return Err(wrong("the SHA-256 differs from the record", name));
            }
        }
        if let Some(extra) = self
            .entries
            .iter()
            .find(|e| e.name != INTEGRITY_ENTRY && !record.files.contains_key(&e.name))
        {
            return Err(wrong(
                "the entry is not listed in the record",
                &extra.name.clone(),
            ));
        }
        Ok(record)
    }

    /// The content hash of the container (see [`Integrity::content_hash`]) after the integrity
    /// record has been verified.
    pub fn content_hash(&mut self) -> Result<String, ContainerError> {
        let record = self.verify_integrity()?;
        record
            .content_hash()
            .map_err(|e| ContainerError::Io(io::Error::other(e.to_string())))
    }

    /// Opens, then checks the format version before the roots (013), then the layout, then the
    /// integrity record. `version_of` receives the bytes of `project.json` and returns the
    /// `(major, minor)` of its format version, or `None` when it has none.
    pub fn open_checked(
        reader: R,
        spec: &ContainerSpec,
        version_of: impl FnOnce(&[u8]) -> Option<(u64, u64)>,
    ) -> Result<Self, ContainerError> {
        let mut container = Container::open(reader, spec)?;
        if container.entry(PROJECT_ENTRY).is_some() {
            let project = container.read_limited(PROJECT_ENTRY, MAX_INTEGRITY_BYTES)?;
            if let Some((major, minor)) = version_of(&project) {
                if !spec.supports_version(major, minor) {
                    return Err(Violation::new(
                        PkgCode::NewerVersion,
                        format!(
                            "version {major}.{minor} is newer than this reader supports ({}.{})",
                            spec.major_version, spec.known_minor
                        ),
                    )
                    .at(PROJECT_ENTRY)
                    .into());
                }
            }
        }
        container.check_layout()?;
        container.verify_integrity()?;
        Ok(container)
    }
}

/// A bounded reader of one entry; see [`Container::read_stream`].
pub struct EntryReader<'a, R: Read> {
    inner: zip::read::ZipFile<'a, Clipped<R>>,
    info: EntryInfo,
    limit: u64,
    budget: crate::spec::Budget,
    spent: &'a mut Duration,
    waited: Arc<AtomicU64>,
    read: u64,
}

impl<R: Read> Read for EntryReader<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let started = Instant::now();
        // Never ask for more than the limit allows plus one byte, so an overrun is seen but
        // never produced.
        let allowed = self.limit.saturating_sub(self.read).saturating_add(1);
        let want = buf
            .len()
            .min(usize::try_from(allowed).unwrap_or(usize::MAX));
        let waited_before = self.waited.load(Ordering::Relaxed);
        let result = self.inner.read(&mut buf[..want]);
        let waited = self
            .waited
            .load(Ordering::Relaxed)
            .saturating_sub(waited_before);
        // only the work of decompressing counts: a slow drive is not a suspicious package
        *self.spent += started
            .elapsed()
            .saturating_sub(Duration::from_nanos(waited));
        let n = match result {
            Ok(n) => n,
            Err(e) => {
                // The zip reader reports a wrong CRC and a damaged deflate stream this way.
                return Err(
                    if e.kind() == io::ErrorKind::InvalidData
                        || e.kind() == io::ErrorKind::UnexpectedEof
                    {
                        stream_error(
                            Violation::new(
                                PkgCode::DamagedArchive,
                                format!("the entry is damaged: {e}"),
                            )
                            .at(self.info.name.clone()),
                        )
                    } else {
                        e
                    },
                );
            }
        };
        self.read += n as u64;
        if self.read > self.limit {
            return Err(stream_error(
                Violation::new(
                    PkgCode::Limit,
                    format!("the entry is larger than its limit of {} bytes", self.limit),
                )
                .at(self.info.name.clone()),
            ));
        }
        if self.budget.max_millis != 0
            && *self.spent > Duration::from_millis(self.budget.max_millis)
        {
            return Err(stream_error(Violation::new(
                PkgCode::Budget,
                format!(
                    "decompression took longer than {} ms",
                    self.budget.max_millis
                ),
            )));
        }
        if n == 0 && self.read != self.info.size {
            return Err(stream_error(
                Violation::new(
                    PkgCode::DamagedArchive,
                    "the entry has a different size than the archive announces",
                )
                .at(self.info.name.clone()),
            ));
        }
        Ok(n)
    }
}
