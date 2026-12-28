// =============================================================================
// EH3D-COMMON - crates/project/src/secrets.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! Files that look like a private key or hold a credential are never put into a branch of manufacture nor into a
//! package: a project is passed on.
//!
//! This is a check of names, text and the shape of DER keys. In a file with zero bytes (a compiled image) the header
//! of a PEM key alone is a text of the program that reads keys, so only a whole block counts. The check cannot find
//! every secret (nothing is looked for inside archives, compressed data, a key kept as bytes in an image or text that
//! is not one byte per character), and the person who exports stays responsible for what leaves.

/// The ends of the headers of a private key in PEM. A text file may hold none of them; a binary file may, as a
/// firmware image with a TLS library does, but not a whole block ([`holds_pem_block`]).
const PEM_MARKERS: [&[u8]; 2] = [b"PRIVATE KEY-----", b"PRIVATE KEY BLOCK-----"];

/// The fewest base64 digits of the body of a private key: an Ed25519 key, the shortest, has 64.
const MIN_PEM_BODY: usize = 32;

/// The other texts that no file of a branch of manufacture may hold.
const MARKERS: [&[u8]; 3] = [
    b"PuTTY-User-Key-File-",
    b"eh3d-ed25519-secret-v1",
    b"eh3d-ed25519-locked-v1",
];

/// The extensions of key stores: what is inside cannot be shown to hold no private key, so they are refused.
const STORES: [&str; 8] = ["p12", "pfx", "jks", "keystore", "ppk", "p8", "pk8", "skr"];

/// The names that SSH and other tools give to a file of credentials.
const CREDENTIAL_NAMES: [&str; 10] = [
    "id_rsa",
    "id_dsa",
    "id_ecdsa",
    "id_ecdsa_sk",
    "id_ed25519",
    "id_ed25519_sk",
    ".netrc",
    "_netrc",
    ".git-credentials",
    ".htpasswd",
];

/// The beginnings of the tokens and station keys of the server; at least 32 hexadecimal digits follow.
const TOKENS: [&[u8]; 2] = [b"eh3d_", b"eh3dst_"];

/// The extensions of the files whose lines are settings, `key = value` or `key: value`.
const SETTINGS: [&str; 7] = ["ini", "cfg", "conf", "properties", "toml", "yaml", "yml"];

fn holds(bytes: &[u8], what: &[u8]) -> bool {
    bytes.windows(what.len()).any(|w| w == what)
}

/// True when `bytes` hold a whole private key block in PEM or OpenPGP armour: the header, a body of base64 (the
/// header lines of an encrypted or armoured key before it) and the `END` line of the same label. Line ends may be
/// real ones, written as `\n` in a text constant, or none.
fn holds_pem_block(bytes: &[u8]) -> bool {
    const BEGIN: &[u8] = b"-----BEGIN ";
    bytes
        .windows(BEGIN.len())
        .enumerate()
        .any(|(at, w)| w == BEGIN && is_private_block(&bytes[at + BEGIN.len()..]))
}

/// The rest of a PEM block after `-----BEGIN `.
fn is_private_block(after: &[u8]) -> bool {
    let Some(length) = after.windows(5).take(64).position(|w| w == b"-----") else {
        return false;
    };
    let label = &after[..length];
    if !(label.ends_with(b"PRIVATE KEY") || label.ends_with(b"PRIVATE KEY BLOCK"))
        || !label
            .iter()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || *b == b' ')
    {
        return false;
    }
    let mut rest = &after[length + 5..];
    let mut body = 0;
    loop {
        if let Some(end) = rest.strip_prefix(b"-----END ") {
            return body >= MIN_PEM_BODY
                && end
                    .strip_prefix(label)
                    .is_some_and(|tail| tail.starts_with(b"-----"));
        }
        // one line: it ends at a line break, real or written, or at the next dashes
        let mut at = 0;
        let step = loop {
            match &rest[at..] {
                [b'\n', ..] => break 1,
                [b'\\', b'n' | b'r', ..] => break 2,
                [b'-', b'-', b'-', b'-', b'-', ..] => break 0,
                // the end of a text constant or bytes that are no text: the block is not whole
                [] => return false,
                [b, ..] if *b < b' ' && *b != b'\t' && *b != b'\r' => return false,
                _ => at += 1,
            }
        };
        let line = rest[..at].trim_ascii();
        // dashes that do not start a line of their own nor close the body
        if step == 0 && line.is_empty() && !rest.starts_with(b"-----END ") {
            return false;
        }
        if body == 0 && line.contains(&b':') {
            // `Proc-Type:`, `DEK-Info:`, `Version:` and the like
        } else if line.iter().all(|b| {
            b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'=' | b' ' | b'\t' | b'\\')
        }) {
            body += line
                .iter()
                .filter(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/'))
                .count();
        } else {
            return false;
        }
        rest = &rest[at + step..];
    }
}

/// One DER value: its tag, its content and what follows it.
fn der(bytes: &[u8]) -> Option<(u8, &[u8], &[u8])> {
    let (&tag, rest) = bytes.split_first()?;
    let (&first, mut rest) = rest.split_first()?;
    let length = if first < 0x80 {
        usize::from(first)
    } else {
        let count = usize::from(first & 0x7f);
        if count == 0 || count > 4 || count > rest.len() {
            return None;
        }
        let (digits, after) = rest.split_at(count);
        rest = after;
        digits
            .iter()
            .fold(0usize, |n, &d| (n << 8) | usize::from(d))
    };
    (length <= rest.len()).then(|| {
        let (content, after) = rest.split_at(length);
        (tag, content, after)
    })
}

/// The values inside `bytes` when the whole of it is one DER sequence.
fn der_sequence(bytes: &[u8]) -> Option<Vec<(u8, &[u8])>> {
    let (0x30, mut inside, []) = der(bytes)? else {
        return None;
    };
    let mut values = Vec::new();
    while !inside.is_empty() {
        let (tag, content, after) = der(inside)?;
        values.push((tag, content));
        inside = after;
    }
    Some(values)
}

/// True when the whole file is a private key in DER: PKCS#8 (encrypted or not), RSA, DSA or EC.
fn is_der_private_key(bytes: &[u8]) -> bool {
    let Some(values) = der_sequence(bytes) else {
        return false;
    };
    match values.as_slice() {
        // PKCS#8: version, algorithm, key
        [(0x02, [0 | 1]), (0x30, [0x06, ..]), (0x04, _), ..] => true,
        // EC (SEC 1): version 1, key, then only tagged values
        [(0x02, [1]), (0x04, _), rest @ ..] => rest.iter().all(|(t, _)| matches!(t, 0xa0 | 0xa1)),
        // PKCS#8 under a password: PKCS#5 or PKCS#12 algorithm, then the encrypted key
        [(0x30, [0x06, _, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x05 | 0x0c, ..]), (0x04, _)] => {
            true
        }
        // RSA and DSA: version 0 and nothing but numbers
        [(0x02, [0]), rest @ ..] => rest.len() >= 5 && rest.iter().all(|(t, _)| *t == 0x02),
        _ => false,
    }
}

/// True when a DER file shows that it is public: a certificate or a public key ends with a bit string.
fn is_der_public(bytes: &[u8]) -> bool {
    der_sequence(bytes)
        .is_some_and(|v| matches!(v.as_slice(), [(0x30, _), .., (0x03, _)] if v.len() <= 3))
}

/// True when an OpenPGP file shows that it holds a public key or a signature, armoured or binary.
fn is_pgp_public(bytes: &[u8]) -> bool {
    holds(bytes, b"-----BEGIN PGP PUBLIC KEY BLOCK")
        || holds(bytes, b"-----BEGIN PGP SIGNATURE")
        || matches!(bytes.first(), Some(0x88..=0x8a | 0x98..=0x9a | 0xc2 | 0xc6))
}

fn holds_token(bytes: &[u8]) -> bool {
    TOKENS.iter().any(|prefix| {
        bytes.windows(prefix.len()).enumerate().any(|(at, w)| {
            w == *prefix
                && bytes[at + prefix.len()..]
                    .iter()
                    .take_while(|b| b.is_ascii_hexdigit())
                    .take(32)
                    .count()
                    == 32
        })
    })
}

/// True when the value of a setting is a password or a key, not an empty one nor something to be filled in.
fn is_filled_in(value: &str) -> bool {
    let value = value.trim().trim_matches(['"', '\'']).trim();
    !(value.is_empty()
        || value.starts_with(['<', '$', '%', '{', '[', '|', '>', '#'])
        || value.chars().all(|c| c == '*')
        || ["null", "none", "~", "true", "false", "on", "off"]
            .iter()
            .any(|w| value.eq_ignore_ascii_case(w)))
}

/// What a line of a C header or of an `sdkconfig` gives to a name of a password, when it is a text.
fn quoted(value: &str) -> Option<&str> {
    value.trim().strip_prefix('"')?.split('"').next()
}

fn line_holds_credential(line: &str, settings: bool) -> bool {
    let line = line.trim();
    if let Some(define) = line.strip_prefix('#') {
        let Some(define) = define.trim_start().strip_prefix("define ") else {
            return false;
        };
        let Some((name, value)) = define.trim_start().split_once(char::is_whitespace) else {
            return false;
        };
        let name = name.to_ascii_uppercase();
        let secret = ["PASSWORD", "PASSWD", "_PSK"]
            .iter()
            .any(|w| name.ends_with(w))
            || (name.starts_with("CONFIG_") && name.contains("PASSWORD"));
        return secret && quoted(value).is_some_and(is_filled_in);
    }
    if line.starts_with("CONFIG_") {
        return line.split_once('=').is_some_and(|(name, value)| {
            ["PASSWORD", "PASSWD", "PSK", "SECRET", "TOKEN"]
                .iter()
                .any(|w| name.contains(w))
                && quoted(value).is_some_and(is_filled_in)
        });
    }
    if !settings || line.starts_with([';', '/']) {
        return false;
    }
    let Some(at) = line.find(['=', ':']) else {
        return false;
    };
    let name = line[..at]
        .trim()
        .trim_start_matches("- ")
        .trim_start_matches("export ")
        .trim_matches(['"', '\''])
        .to_ascii_lowercase();
    let secret = name == "token"
        || [
            "password",
            "passwd",
            "psk",
            "secret",
            "api_key",
            "_token",
            "station_key",
        ]
        .iter()
        .any(|w| name.ends_with(w));
    let value = &line[at + 1..];
    let value = value.split(" #").next().unwrap_or(value);
    secret && is_filled_in(value)
}

/// Why the file called `name` (its name inside a branch) with these bytes may not be put into a project, or `None`.
pub fn private_key_reason(name: &str, bytes: &[u8]) -> Option<&'static str> {
    let pem = if bytes.contains(&0) {
        holds_pem_block(bytes)
    } else {
        PEM_MARKERS.iter().any(|m| holds(bytes, m))
    };
    if pem || MARKERS.iter().any(|m| holds(bytes, m)) || is_der_private_key(bytes) {
        return Some("the file holds a private key");
    }
    let file = name.rsplit('/').next().unwrap_or(name).to_ascii_lowercase();
    let extension = file.rsplit_once('.').map_or("", |(_, e)| e);
    if STORES.contains(&extension) {
        return Some("a key store or a private key file is never put into a project");
    }
    // a .pem, .key, .der, .gpg or .pgp file is taken only when it shows that it is public
    if (extension == "pem" || extension == "key")
        && !(holds(bytes, b"-----BEGIN CERTIFICATE") || holds(bytes, b"PUBLIC KEY-----"))
    {
        return Some("a .pem or .key file is taken only when it is a certificate or a public key");
    }
    if extension == "der" && !is_der_public(bytes) {
        return Some("a .der file is taken only when it is a certificate or a public key");
    }
    if (extension == "gpg" || extension == "pgp") && !is_pgp_public(bytes) {
        return Some("a .gpg or .pgp file is taken only when it is a public key or a signature");
    }
    let template = [".example", ".sample", ".template"]
        .iter()
        .any(|s| file.ends_with(s));
    if !template && (file.ends_with(".env") || file.starts_with(".env.")) {
        return Some(
            "a .env file holds the secrets of one computer and is never put into a project",
        );
    }
    if CREDENTIAL_NAMES.contains(&file.as_str())
        || (file.contains("password") && (extension.is_empty() || extension == "txt"))
    {
        return Some("a file of credentials is never put into a project");
    }
    if holds_token(bytes) {
        return Some("the file holds a token or a station key of the server");
    }
    if !bytes.contains(&0) {
        let settings = SETTINGS.contains(&extension) || file.starts_with(".env.");
        let text = String::from_utf8_lossy(bytes);
        if text.lines().any(|l| line_holds_credential(l, settings)) {
            return Some("the file holds a password or a key in its settings: leave it empty");
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_keys_are_told_by_their_text_and_by_their_name() {
        // the texts are put together so that this source can itself be stored in a project
        let pem = |kind: &str| format!("-----BEGIN {kind}-----\nAAAA\n").into_bytes();
        let private = pem(&["PRIVATE", "KEY"].join(" "));
        let ssh = pem(&["OPENSSH", "PRIVATE", "KEY"].join(" "));
        let public = pem("PUBLIC KEY");
        for (name, bytes) in [
            ("src/a/key.txt", private.as_slice()),
            ("src/a/id_ed25519", ssh.as_slice()),
            ("src/a/device.pem", private.as_slice()),
            ("src/a/device.KEY", b"\x30\x82\x01\x00".as_slice()),
            ("src/a/store.p12", b"".as_slice()),
            ("src/a/release.keystore", b"\xfe\xed".as_slice()),
        ] {
            assert!(private_key_reason(name, bytes).is_some(), "{name}");
        }
        for (name, bytes) in [
            ("src/a/device.pem", public.as_slice()),
            ("src/a/ca.pem", pem("CERTIFICATE").as_slice()),
            ("src/a/main.c", b"int main(void){}".as_slice()),
        ] {
            assert_eq!(private_key_reason(name, bytes), None, "{name}");
        }
    }

    #[test]
    fn a_binary_holds_a_key_only_when_the_block_is_whole() {
        // made up here, so that this source holds no key and no header
        let kind = |k: &str| {
            if k.is_empty() {
                ["PRIVATE", "KEY"].join(" ")
            } else {
                format!("{k} {}", ["PRIVATE", "KEY"].join(" "))
            }
        };
        let begin = |k: &str| format!("-----BEGIN {}-----", kind(k));
        let end = |k: &str| format!("-----END {}-----", kind(k));
        let body = "QUJD".repeat(16);
        let image = |text: &str| {
            let mut bytes = vec![0xe9, 0, 0, 0];
            bytes.extend_from_slice(text.as_bytes());
            bytes.extend_from_slice(&[0, 0xff]);
            bytes
        };
        // what a TLS library carries: headers with nothing between them
        for text in [
            begin("RSA"),
            format!("{}\0{}\0{}", begin("RSA"), end("EC"), begin("")),
            format!("{}\n\0{}\n\0", begin("RSA"), end("RSA")),
            format!("{}\n{}\n", begin("EC"), end("EC")),
            format!("{}{}", begin(""), end("")),
            format!("{}\nnot base64, only words!\n{}", begin(""), end("")),
            format!("{}\n{body}\n{}", begin(""), end("RSA")),
            format!("{}\n{body}\0{}", begin(""), end("")),
            format!("{}\n{body}\n", begin("")),
            format!("{}\n----- {}", begin(""), end("")),
        ] {
            assert_eq!(
                private_key_reason("bin/app.bin", &image(&text)),
                None,
                "{text:?}"
            );
        }
        let pgp = format!(
            "-----BEGIN PGP {0} BLOCK-----\nVersion: 1\n\n{body}\n=AbCd\n-----END PGP {0} BLOCK-----\n",
            ["PRIVATE", "KEY"].join(" ")
        );
        let encrypted = format!(
            "{}\r\nProc-Type: 4,ENCRYPTED\r\nDEK-Info: AES-256-CBC,0A0B\r\n\r\n{body}\r\n{body}=\r\n{}\r\n",
            begin("RSA"),
            end("RSA")
        );
        for text in [
            format!("{}\n{body}\n{}\n", begin(""), end("")),
            format!("{}\n{body}\n{}", begin("OPENSSH"), end("OPENSSH")),
            format!("{}{body}{}", begin("EC"), end("EC")),
            format!("{}\\n{body}\\n{}\\n", begin(""), end("")),
            format!(
                "{}\0{}\n{body}\n{}",
                begin("RSA"),
                begin("ENCRYPTED"),
                end("ENCRYPTED")
            ),
            encrypted,
            pgp,
        ] {
            assert!(
                private_key_reason("bin/app.bin", &image(&text)).is_some(),
                "{text:?}"
            );
        }
        // a file without zeros is a text: the header is enough, as before
        assert!(private_key_reason("src/key.c", begin("").as_bytes()).is_some());
    }

    /// A DER value of a short content.
    fn value(tag: u8, content: &[u8]) -> Vec<u8> {
        let mut out = vec![tag, u8::try_from(content.len()).unwrap()];
        out.extend_from_slice(content);
        out
    }

    #[test]
    fn private_keys_without_the_usual_text_are_told() {
        let armoured = format!(
            "-----BEGIN PGP {} BLOCK-----\n",
            ["PRIVATE", "KEY"].join(" ")
        );
        let putty = format!("PuTTY-User-Key-{}-3: ssh-ed25519\n", "File");
        // an Ed25519 key in DER (PKCS#8), an EC key and an encrypted key, all of zeros
        let algorithm = value(0x30, &value(0x06, &[0x2b, 0x65, 0x70]));
        let pkcs8 = value(
            0x30,
            &[value(0x02, &[0]), algorithm, value(0x04, &[0; 34])].concat(),
        );
        let ec = value(0x30, &[value(0x02, &[1]), value(0x04, &[0; 32])].concat());
        let pbes2 = value(
            0x06,
            &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x05, 0x0d],
        );
        let locked = value(0x30, &[value(0x30, &pbes2), value(0x04, &[0; 16])].concat());
        let rsa = value(0x30, &value(0x02, &[0]).repeat(9));
        for (name, bytes) in [
            ("src/release.asc", armoured.as_bytes()),
            ("src/device.txt", putty.as_bytes()),
            ("src/signing.der", pkcs8.as_slice()),
            ("src/signing.bin", pkcs8.as_slice()),
            ("src/ec.bin", ec.as_slice()),
            ("src/locked.bin", locked.as_slice()),
            ("src/rsa.bin", rsa.as_slice()),
            ("src/other.der", b"\x01\x02".as_slice()),
            ("src/key.p8", b"".as_slice()),
            ("src/secring.gpg", b"\x95\x01\x00".as_slice()),
        ] {
            assert!(private_key_reason(name, bytes).is_some(), "{name}");
        }
        let spki = value(0x30, &[value(0x30, &[]), value(0x03, &[0; 33])].concat());
        assert_eq!(private_key_reason("src/public.der", &spki), None);
        assert_eq!(private_key_reason("src/public.gpg", b"\x99\x01\x00"), None);
    }

    #[test]
    fn credentials_are_told_and_empty_settings_are_not() {
        // made up here, so that this source holds none
        let word = "made-up".repeat(2);
        let token = |p: &str| format!("{p}_{}", "0a".repeat(24));
        let wifi = format!("CONFIG_ESP_WIFI_PASSWORD=\"{word}\"\n");
        let header = format!("#define WIFI_PASSWORD \"{word}\"\n");
        let ini = format!("[server]\nstation_password = {word}\n");
        let yaml = format!("mqtt:\n  password: '{word}'\n");
        let program = format!("key = \"{}\"", token("eh3d"));
        let station = token("eh3dst");
        for (name, text) in [
            ("src/sdkconfig", wifi.as_str()),
            ("src/sdkconfig.defaults", wifi.as_str()),
            ("src/config.h", header.as_str()),
            ("src/hmi.cfg", ini.as_str()),
            ("src/broker.yaml", yaml.as_str()),
            ("src/tool.py", program.as_str()),
            ("src/notes.md", station.as_str()),
            ("src/.env", ""),
            ("src/release.env", ""),
            ("src/.env.local", ""),
            ("src/.netrc", ""),
            ("src/id_rsa", ""),
            ("src/mqtt-password.txt", ""),
        ] {
            assert!(
                private_key_reason(name, text.as_bytes()).is_some(),
                "{name}"
            );
        }
        for (name, text) in [
            (
                "src/sdkconfig",
                "CONFIG_ESP_WIFI_PASSWORD=\"\"\nCONFIG_PASSWORD_SHOWN=y\n",
            ),
            (
                "src/config.h",
                "#define WIFI_PASSWORD \"\"\n#define PASSWORD_LENGTH 8\n",
            ),
            ("src/hmi.cfg.example", "server_password =\n"),
            ("src/hmi.cfg", "server_password =\nserver_token = <token>\n"),
            ("src/ci.yml", "api_key: ${{ secrets.KEY }}\n"),
            (
                "src/login.py",
                "password = input()\nfrom eh3d_project import x\n",
            ),
            ("src/.env.example", "PASSWORD=\n"),
        ] {
            assert_eq!(private_key_reason(name, text.as_bytes()), None, "{name}");
        }
    }
}
