// =============================================================================
// EH3D-COMMON - crates/project/src/elf.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! Removing the names and the source paths of an ELF image before it leaves: the symbol table, the debug sections and
//! what only serves them. What is loaded into the chip (the segments and the sections with memory) keeps its place and
//! its bytes. A path that is inside the loaded data itself cannot be removed, so such an image is refused. Nothing in
//! the image is run.

/// A section header, as both classes hold it.
#[derive(Clone, Copy, Default)]
struct Section {
    name: u32,
    kind: u32,
    flags: u64,
    address: u64,
    offset: u64,
    size: u64,
    link: u32,
    info: u32,
    align: u64,
    entry: u64,
}

const SYMBOL_TABLE: u32 = 2;
const RELOCATIONS_ADDEND: u32 = 4;
const NO_BITS: u32 = 8;
const RELOCATIONS: u32 = 9;
const SYMBOL_INDEXES: u32 = 18;
const ALLOCATED: u64 = 2;
const DEBUG: [&[u8]; 6] = [
    b".debug",
    b".zdebug",
    b".stab",
    b".gnu.debug",
    b".gnu_debug",
    b".comment",
];

#[derive(Clone, Copy)]
struct Shape {
    wide: bool,
    big: bool,
}

impl Shape {
    fn read(self, data: &[u8], at: usize, width: usize) -> Option<u64> {
        let bytes = data.get(at..at.checked_add(width)?)?;
        let add = |n: u64, b: &u8| (n << 8) | u64::from(*b);
        Some(if self.big {
            bytes.iter().fold(0, add)
        } else {
            bytes.iter().rev().fold(0, add)
        })
    }

    fn write(self, out: &mut [u8], at: usize, width: usize, value: u64) -> Option<()> {
        let target = out.get_mut(at..at.checked_add(width)?)?;
        if self.big {
            target.copy_from_slice(&value.to_be_bytes()[8 - width..]);
        } else {
            target.copy_from_slice(&value.to_le_bytes()[..width]);
        }
        Some(())
    }

    fn word(self) -> usize {
        if self.wide {
            8
        } else {
            4
        }
    }

    fn header_size(self) -> usize {
        if self.wide {
            64
        } else {
            40
        }
    }

    fn section(self, data: &[u8], at: usize) -> Option<Section> {
        let w = self.word();
        let narrow = |v: u64| u32::try_from(v).ok();
        Some(Section {
            name: narrow(self.read(data, at, 4)?)?,
            kind: narrow(self.read(data, at + 4, 4)?)?,
            flags: self.read(data, at + 8, w)?,
            address: self.read(data, at + 8 + w, w)?,
            offset: self.read(data, at + 8 + 2 * w, w)?,
            size: self.read(data, at + 8 + 3 * w, w)?,
            link: narrow(self.read(data, at + 8 + 4 * w, 4)?)?,
            info: narrow(self.read(data, at + 12 + 4 * w, 4)?)?,
            align: self.read(data, at + 16 + 4 * w, w)?,
            entry: self.read(data, at + 16 + 5 * w, w)?,
        })
    }

    fn put_section(self, out: &mut [u8], at: usize, s: &Section) -> Option<()> {
        let w = self.word();
        self.write(out, at, 4, s.name.into())?;
        self.write(out, at + 4, 4, s.kind.into())?;
        self.write(out, at + 8, w, s.flags)?;
        self.write(out, at + 8 + w, w, s.address)?;
        self.write(out, at + 8 + 2 * w, w, s.offset)?;
        self.write(out, at + 8 + 3 * w, w, s.size)?;
        self.write(out, at + 8 + 4 * w, 4, s.link.into())?;
        self.write(out, at + 12 + 4 * w, 4, s.info.into())?;
        self.write(out, at + 16 + 4 * w, w, s.align)?;
        self.write(out, at + 16 + 5 * w, w, s.entry)
    }
}

/// The image without its symbol table, its debug sections and the other sections that only tools read, or why it
/// cannot be given so.
pub(crate) fn strip(data: &[u8]) -> Result<Vec<u8>, &'static str> {
    const BAD: &str = "the ELF image cannot be read, so it cannot be cleaned";
    let out = rewrite(data).ok_or(BAD)??;
    if holds_source_path(&out) {
        return Err("the loaded data of the ELF image holds a path of the computer that built it; build it with the paths remapped");
    }
    Ok(out)
}

fn rewrite(data: &[u8]) -> Option<Result<Vec<u8>, &'static str>> {
    let &[0x7f, b'E', b'L', b'F', class @ (1 | 2), order @ (1 | 2), ..] = data else {
        return None;
    };
    let shape = Shape {
        wide: class == 2,
        big: order == 2,
    };
    let w = shape.word();
    let size = |n: u64| usize::try_from(n).ok();
    let header = if shape.wide { 64 } else { 52 };
    if data.len() < header {
        return None;
    }
    if shape.read(data, 16, 2)? == 1 {
        return Some(Err(
            "an object file needs its symbols and cannot be cleaned",
        ));
    }
    let phoff_at = if shape.wide { 32 } else { 28 };
    let shoff_at = phoff_at + w;
    let counts = if shape.wide { 54 } else { 42 };
    let phoff = size(shape.read(data, phoff_at, w)?)?;
    let shoff = size(shape.read(data, shoff_at, w)?)?;
    let phentsize = size(shape.read(data, counts, 2)?)?;
    let phnum = size(shape.read(data, counts + 2, 2)?)?;
    let shentsize = size(shape.read(data, counts + 4, 2)?)?;
    let shnum = size(shape.read(data, counts + 6, 2)?)?;
    let shstrndx = size(shape.read(data, counts + 8, 2)?)?;
    if shoff == 0 {
        return Some(Ok(data.to_vec()));
    }
    if shentsize < shape.header_size() || shnum == 0 || shstrndx >= shnum || phnum == 0xffff {
        return None;
    }
    let mut sections = Vec::with_capacity(shnum);
    for index in 0..shnum {
        sections.push(shape.section(data, shoff.checked_add(index.checked_mul(shentsize)?)?)?);
    }
    let range = |offset: u64, length: u64| -> Option<std::ops::Range<usize>> {
        let start = size(offset)?;
        let end = start.checked_add(size(length)?)?;
        (end <= data.len()).then_some(start..end)
    };
    let names = &data[range(sections[shstrndx].offset, sections[shstrndx].size)?];
    let name_of = |s: &Section| {
        let rest = names.get(s.name as usize..).unwrap_or_default();
        &rest[..rest.iter().position(|&b| b == 0).unwrap_or(rest.len())]
    };

    let mut drop = vec![false; shnum];
    for (index, s) in sections.iter().enumerate() {
        let debug = DEBUG.iter().any(|d| name_of(s).starts_with(d));
        if s.kind == SYMBOL_TABLE || debug {
            if s.flags & ALLOCATED != 0 {
                return Some(Err(
                    "a symbol table or a debug section of the ELF image is loaded into the chip",
                ));
            }
            drop[index] = true;
        }
    }
    // what only serves a section that leaves: its names, its relocations, its indexes
    for index in 0..shnum {
        let s = sections[index];
        let link = s.link as usize;
        if s.flags & ALLOCATED != 0 {
            continue;
        }
        let serves = matches!(s.kind, RELOCATIONS | RELOCATIONS_ADDEND | SYMBOL_INDEXES)
            && (drop.get(link) == Some(&true) || drop.get(s.info as usize) == Some(&true));
        drop[index] |= serves;
    }
    for index in 0..shnum {
        let s = sections[index];
        if s.kind == SYMBOL_TABLE {
            let link = s.link as usize;
            let used = sections
                .iter()
                .enumerate()
                .any(|(i, o)| !drop[i] && o.link as usize == link);
            if link < shnum && link != shstrndx && !used && sections[link].flags & ALLOCATED == 0 {
                drop[link] = true;
            }
        }
    }
    drop[0] = false;
    drop[shstrndx] = false;

    // what is loaded keeps its place; everything else of that part of the file is zero
    let mut kept = Vec::new();
    kept.push(0..header);
    kept.push(range(phoff as u64, phentsize.checked_mul(phnum)? as u64)?);
    for index in 0..phnum {
        let at = phoff + index * phentsize;
        let (offset, length) = if shape.wide {
            (shape.read(data, at + 8, 8)?, shape.read(data, at + 32, 8)?)
        } else {
            (shape.read(data, at + 4, 4)?, shape.read(data, at + 16, 4)?)
        };
        if length != 0 {
            kept.push(range(offset, length)?);
        }
    }
    for s in &sections {
        if s.flags & ALLOCATED != 0 && s.kind != NO_BITS {
            kept.push(range(s.offset, s.size)?);
        }
    }
    let end = kept.iter().map(|r| r.end).max()?;
    let mut out = vec![0u8; end];
    for r in kept {
        out[r.clone()].copy_from_slice(&data[r]);
    }

    let mut index_of = vec![0u32; shnum];
    let mut next = 0u32;
    for index in 0..shnum {
        if !drop[index] {
            index_of[index] = next;
            next += 1;
        }
    }
    let mut new_names = vec![0u8];
    let mut headers = Vec::new();
    for index in (0..shnum).filter(|&i| !drop[i]) {
        let mut s = sections[index];
        if index != 0 {
            let name = name_of(&sections[index]).to_vec();
            s.name = u32::try_from(new_names.len()).ok()?;
            new_names.extend_from_slice(&name);
            new_names.push(0);
        }
        let relocation = matches!(s.kind, RELOCATIONS | RELOCATIONS_ADDEND);
        let renumber = |old: u32| index_of.get(old as usize).copied().unwrap_or(0);
        s.link = renumber(s.link);
        if relocation {
            s.info = renumber(s.info);
        }
        headers.push((index, s));
    }
    // the sections that are not loaded are written anew after the loaded part
    for (index, s) in &mut headers {
        if *index == 0 || s.flags & ALLOCATED != 0 {
            continue;
        }
        let bytes: &[u8] = if *index == shstrndx {
            &new_names
        } else if s.kind == NO_BITS {
            &[]
        } else {
            &data[range(s.offset, s.size)?]
        };
        let align = size(s.align)?.clamp(1, 4096);
        out.resize(out.len().checked_next_multiple_of(align)?, 0);
        s.offset = out.len() as u64;
        if s.kind != NO_BITS {
            s.size = bytes.len() as u64;
        }
        out.extend_from_slice(bytes);
    }
    out.resize(out.len().checked_next_multiple_of(w)?, 0);
    let table = out.len();
    let width = shape.header_size();
    out.resize(table + width * headers.len(), 0);
    for (place, (_, s)) in headers.iter().enumerate() {
        shape.put_section(&mut out, table + place * width, s)?;
    }
    shape.write(&mut out, shoff_at, w, table as u64)?;
    shape.write(&mut out, counts + 4, 2, width as u64)?;
    shape.write(&mut out, counts + 6, 2, headers.len() as u64)?;
    shape.write(&mut out, counts + 8, 2, index_of[shstrndx].into())?;
    Some(Ok(out))
}

/// Whether the bytes hold what looks like a path of the computer that built them: a folder of a person, or an absolute
/// name of a source file.
pub(crate) fn holds_source_path(bytes: &[u8]) -> bool {
    const HOMES: [&str; 4] = ["/home/", "/users/", "\\users\\", ":/users/"];
    const SOURCES: [&str; 8] = [".c", ".h", ".cpp", ".hpp", ".cc", ".rs", ".s", ".ino"];
    // what ESP-IDF and Rust put in place of the folders of the computer that built: they name no person and no disk
    const NEUTRAL: [&str; 5] = [
        "/idf/",
        "/idf_project/",
        "/toolchain/",
        "/component_",
        "/rustc/",
    ];
    bytes
        .split(|&b| !(0x20..0x7f).contains(&b))
        .filter(|run| run.len() > 3)
        .any(|run| {
            let text = String::from_utf8_lossy(run).to_ascii_lowercase();
            if HOMES.iter().any(|h| text.contains(h)) {
                return true;
            }
            let drive = text.as_bytes().get(1) == Some(&b':')
                && matches!(text.as_bytes().get(2), Some(b'/' | b'\\'));
            (drive || (text.starts_with('/') && !NEUTRAL.iter().any(|p| text.starts_with(p))))
                && SOURCES.iter().any(|s| {
                    text.split([':', ' '])
                        .any(|part| part.len() > s.len() && part.ends_with(s))
                })
        })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A little 32 bit executable: one loaded section, a symbol table with its names and a debug section.
    pub(crate) fn image(loaded: &[u8]) -> Vec<u8> {
        let shape = Shape {
            wide: false,
            big: false,
        };
        let names = b"\0.text\0.symtab\0.strtab\0.debug_info\0.shstrtab\0";
        let debug = b"/home/someone/project/main.c\0";
        let symbols = [1u8; 16];
        let strings = b"\0secret_function\0";
        let mut out = vec![0u8; 52 + 32];
        out[..7].copy_from_slice(&[0x7f, b'E', b'L', b'F', 1, 1, 1]);
        let mut at = Vec::new();
        for part in [loaded, &symbols, strings, debug, names] {
            at.push((out.len() as u64, part.len() as u64));
            out.extend_from_slice(part);
        }
        let section = |name, kind, flags, place: (u64, u64), link| Section {
            name,
            kind,
            flags,
            offset: place.0,
            size: place.1,
            link,
            align: 1,
            ..Section::default()
        };
        let sections = [
            Section::default(),
            section(1, 1, ALLOCATED, at[0], 0),
            section(7, SYMBOL_TABLE, 0, at[1], 3),
            section(15, 3, 0, at[2], 0),
            section(23, 1, 0, at[3], 0),
            section(35, 3, 0, at[4], 0),
        ];
        out.resize(out.len().next_multiple_of(4), 0);
        let table = out.len();
        out.resize(table + 40 * sections.len(), 0);
        for (i, s) in sections.iter().enumerate() {
            shape.put_section(&mut out, table + 40 * i, s).unwrap();
        }
        for (place, width, value) in [
            (16, 2, 2),
            (28, 4, 52),
            (32, 4, table as u64),
            (42, 2, 32),
            (44, 2, 1),
            (46, 2, 40),
            (48, 2, 6),
            (50, 2, 5),
        ] {
            shape.write(&mut out, place, width, value).unwrap();
        }
        // one segment over the loaded section
        for (place, value) in [(52, 1), (56, at[0].0), (68, at[0].1)] {
            shape.write(&mut out, place, 4, value).unwrap();
        }
        out
    }

    #[test]
    fn symbols_names_and_debug_leave_and_the_loaded_bytes_stay() {
        let code = b"CODE that is loaded";
        let source = image(code);
        let clean = strip(&source).unwrap();
        let holds = |bytes: &[u8], what: &[u8]| bytes.windows(what.len()).any(|w| w == what);
        assert!(holds(&source, b"secret_function") && holds(&source, b"/home/someone"));
        assert!(!holds(&clean, b"secret_function") && !holds(&clean, b"/home/"));
        assert!(!holds(&clean, b".symtab") && !holds(&clean, b".debug"));
        assert_eq!(&clean[84..84 + code.len()], code);
        assert!(clean.len() < source.len());
        assert_eq!(strip(&clean).unwrap(), clean);
    }

    #[test]
    fn an_image_that_cannot_be_cleaned_is_refused() {
        assert!(strip(b"\x7fELF").is_err());
        assert!(strip(&image(b"C:/Users/someone/fw/main.c")).is_err());
        assert!(strip(&image(b"/opt/sdk/components/x.c:12")).is_err());
        assert!(strip(&image(b"main/app.c and /dev/ttyS0")).is_ok());
    }

    #[test]
    fn the_neutral_paths_of_a_toolchain_are_not_paths_of_a_computer() {
        for neutral in [
            "/IDF/components/hal/cache_hal.c",
            "/IDF_PROJECT/main/app.cpp:12",
            "/TOOLCHAIN/include/string.h",
            "/COMPONENT_LWIP_DIR/port/sys_arch.c",
            "/rustc/0123abcd/library/core/src/fmt/mod.rs",
        ] {
            assert!(strip(&image(neutral.as_bytes())).is_ok(), "{neutral}");
        }
        for own in [
            "C:/Users/ana/x.c",
            "/home/ana/IDF/x.c",
            "D:/IDF/components/x.c",
            "/work/fw/x.c",
        ] {
            assert!(strip(&image(own.as_bytes())).is_err(), "{own}");
        }
    }
}
