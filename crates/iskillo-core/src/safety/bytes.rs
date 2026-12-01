//! What a file really is, from its bytes: text (however it's encoded), an
//! image or font, or something whose contents can't be read. A file's name
//! only counts when its bytes agree with it.
//!
//! The Safety Check assumes someone is trying to hide text from it, so a file
//! is never skipped for being odd: every way its bytes could be read as text
//! is kept, to be scanned too.

/// What a file holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    /// Text, scanned in full.
    Text,
    /// An image, font, sound, video or another file an ordinary repository
    /// holds that has no text to read. Searched for commands, as one can be
    /// stuck onto it.
    Media,
    /// A compiled program or library.
    Program,
    /// Python's cache of a script beside it, which Python makes again when
    /// it isn't what the script says.
    PythonCache,
    /// A packed file, such as a ZIP, which isn't opened.
    Archive,
    /// A document whose text is encoded, such as a PDF.
    Document,
    /// Anything else that isn't text.
    Unknown,
}

/// What's odd about how a text file's bytes are written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Odd {
    /// NUL bytes, which many programs skip, so they can split up a word
    /// someone searches for; or lots of other control characters.
    Control,
    /// Bytes that aren't valid in its encoding, or an encoding other than
    /// UTF-8.
    Encoding,
}

/// A file's bytes, read.
pub(crate) struct Decoded {
    pub kind: Kind,
    /// The file as text, when it is text.
    pub text: Option<String>,
    /// Other ways the same bytes could be read. For files that aren't text:
    /// what in them is.
    pub also: Vec<String>,
    pub odd: Option<Odd>,
    /// The name says it's an image, program, archive or such, and it's text.
    pub mislabelled: bool,
}

/// Where a kind of file has its magic bytes, and those bytes.
type Magic = (usize, &'static [u8]);

const MEDIA_MAGIC: &[Magic] = &[
    (0, b"\x89PNG\r\n\x1a\n"),
    (0, b"\xff\xd8\xff"),
    (0, b"GIF87a"),
    (0, b"GIF89a"),
    (0, b"RIFF"),
    (0, b"BM"),
    (0, b"\0\0\x01\0"),
    (0, b"\0\0\x02\0"),
    (0, b"II*\0"),
    (0, b"MM\0*"),
    (4, b"ftyp"),
    (0, b"8BPS"),
    (0, b"icns"),
    (0, b"\0\x01\0\0"),
    (0, b"OTTO"),
    (0, b"ttcf"),
    (0, b"true"),
    (0, b"wOFF"),
    (0, b"wOF2"),
    (34, b"LP"),
    (0, b"ID3"),
    (0, b"\xff\xfb"),
    (0, b"\xff\xf3"),
    (0, b"\xff\xf2"),
    (0, b"OggS"),
    (0, b"fLaC"),
    (0, b"\x1a\x45\xdf\xa3"),
];

const MEDIA_EXTENSIONS: &[&str] = &[
    "png", "apng", "jpg", "jpeg", "gif", "webp", "bmp", "ico", "cur", "tif", "tiff", "avif",
    "heic", "heif", "psd", "icns", "ttf", "otf", "ttc", "woff", "woff2", "eot", "mp3", "m4a",
    "wav", "ogg", "oga", "ogv", "flac", "mp4", "m4v", "mov", "avi", "webm", "mkv",
];

/// The first bytes of compiled programs: ELF, Windows PE, Mach-O (both byte
/// orders, 32 and 64 bit, and universal) and WebAssembly.
const PROGRAM_MAGIC: &[Magic] = &[
    (0, b"\x7fELF"),
    (0, b"MZ"),
    (0, b"\xfe\xed\xfa\xce"),
    (0, b"\xfe\xed\xfa\xcf"),
    (0, b"\xce\xfa\xed\xfe"),
    (0, b"\xcf\xfa\xed\xfe"),
    (0, b"\xca\xfe\xba\xbe"),
    (0, b"\0asm"),
];

/// File extensions of compiled programs and libraries.
const PROGRAM_EXTENSIONS: &[&str] = &[
    "exe", "dll", "so", "dylib", "wasm", "jar", "class", "node", "bin", "msi", "app", "com", "scr",
    "cpl", "sys", "pyc", "pyo", "pyd", "o", "a", "lib", "obj", "luac", "beam", "elc",
];

const ARCHIVE_MAGIC: &[Magic] = &[
    (0, b"PK\x03\x04"),
    (0, b"PK\x05\x06"),
    (0, b"\x1f\x8b"),
    (0, b"BZh"),
    (0, b"\xfd7zXZ\0"),
    (0, b"7z\xbc\xaf\x27\x1c"),
    (0, b"Rar!\x1a\x07"),
    (0, b"\x28\xb5\x2f\xfd"),
    (0, b"LZIP"),
    (0, b"MSCF"),
    (0, b"!<arch>\n"),
    (0, b"xar!"),
    (0, b"hsqs"),
    (257, b"ustar"),
];

const ARCHIVE_EXTENSIONS: &[&str] = &[
    "zip", "gz", "tgz", "bz2", "tbz", "xz", "txz", "7z", "rar", "zst", "tar", "lz", "lzma", "cab",
    "deb", "rpm", "pkg", "dmg", "iso", "img", "whl", "egg", "apk", "ipa", "crx", "xpi", "vsix",
    "docx", "xlsx", "pptx", "docm", "xlsm", "pptm", "odt", "ods", "odp", "epub", "war", "gem",
];

const DOCUMENT_MAGIC: &[Magic] = &[(0, b"%PDF-")];
const DOCUMENT_EXTENSIONS: &[&str] = &["pdf"];

/// Control characters that don't belong in text: more than this share and
/// it's not text. (In compressed data, about 1 byte in 9.)
const MAX_CONTROL_SHARE: f64 = 0.02;
/// This share of plain characters and an "image" is really text.
const MOSTLY_TEXT_SHARE: f64 = 0.9;
/// Shorter runs of plain characters in a file that isn't text are noise.
const SHORTEST_RUN: usize = 4;

/// The lower-case extension of a file name: `None` for `Makefile` and
/// `.hidden`.
pub(crate) fn extension(name: &str) -> Option<String> {
    name.rsplit_once('.')
        .filter(|(stem, _)| !stem.is_empty())
        .map(|(_, ext)| ext.to_ascii_lowercase())
}

/// Whether a path's name says it's an image, font or the like.
pub(crate) fn is_media_name(path: &str) -> bool {
    has(MEDIA_EXTENSIONS, path.rsplit('/').next().unwrap_or(path))
}

/// Whether `bytes` (the first few are enough) are an image, font or the like,
/// with a name that says so.
fn is_media(name: &str, bytes: &[u8]) -> bool {
    (has(MEDIA_EXTENSIONS, name) && starts(MEDIA_MAGIC, bytes))
        || (name == ".DS_Store" && bytes.starts_with(b"\0\0\0\x01Bud1"))
        || (name == "bun.lockb" && bytes.starts_with(b"#!/usr/bin/env bun\nbun-lockfile-format-v"))
}

/// Works out what the file called `name` (no folders) holds. `cut` is whether
/// `bytes` are only its start.
pub(crate) fn decode(name: &str, bytes: &[u8], cut: bool) -> Decoded {
    let body = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let named_for_other = [
        MEDIA_EXTENSIONS,
        PROGRAM_EXTENSIONS,
        ARCHIVE_EXTENSIONS,
        DOCUMENT_EXTENSIONS,
    ]
    .iter()
    .any(|extensions| has(extensions, name));
    let mislabelled = named_for_other && !bytes.is_empty() && !is_lfs_pointer(bytes);

    if !bytes.contains(&0)
        && let Some(text) = utf8(body, cut)
    {
        // A PDF, or an archive of plain text, can be written without a
        // single odd byte and still encode what it holds.
        // (A program can't; "MZ" starts ordinary words too.)
        let packed = by_magic(bytes).filter(|kind| *kind != Kind::Program);
        return Decoded {
            kind: packed.unwrap_or(Kind::Text),
            mislabelled: mislabelled && packed.is_none(),
            also: without_invisible(text).into_iter().collect(),
            text: Some(text.to_owned()),
            odd: (!is_textual(body)).then_some(Odd::Control),
        };
    }

    if let Some(text) = utf16(bytes).filter(|t| is_textual(t.as_bytes())) {
        // The mark can also be a lie: the bytes after it, read plainly.
        let also = readings(bytes);
        return odd_text(text, also, Odd::Encoding, mislabelled);
    }

    let without_nul: Vec<u8> = bytes.iter().copied().filter(|b| *b != 0).collect();
    if is_media(name, bytes) && plain_share(&without_nul) < MOSTLY_TEXT_SHARE {
        return not_text(Kind::Media, bytes);
    }
    if let Some(kind) = by_magic(bytes) {
        return not_text(kind, bytes);
    }
    let textual = is_textual(&without_nul);
    if has(PROGRAM_EXTENSIONS, name) && !(textual && plain_share(bytes) >= MOSTLY_TEXT_SHARE) {
        return not_text(Kind::Program, bytes);
    }
    if textual && !bytes.is_empty() {
        let nul = bytes.contains(&0);
        let mut readings = readings(bytes).into_iter();
        let text = readings.next().unwrap_or_default();
        let odd = if nul { Odd::Control } else { Odd::Encoding };
        return odd_text(text, readings.collect(), odd, mislabelled);
    }
    if has(ARCHIVE_EXTENSIONS, name) {
        return not_text(Kind::Archive, bytes);
    }
    not_text(Kind::Unknown, bytes)
}

/// Whether a `.pyc` is one Python checks against the script it was made from
/// before using it. (One marked "unchecked" is used whatever the script says.)
pub(crate) fn is_checked_python_cache(bytes: &[u8]) -> bool {
    bytes.len() >= 16
        && bytes[2..4] == *b"\r\n"
        && matches!(
            u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]),
            0 | 3
        )
}

/// Git's own packed data in an installed copy's `.git` folder.
pub(crate) fn is_git_data(path: &str, head: &[u8]) -> bool {
    let Some(inside) = path.strip_prefix(".git/") else {
        return false;
    };
    let magic: &[&[u8]] = &[
        b"PACK", b"\xfftOc", b"RIDX", b"BITM", b"MIDX", b"CGPH", b"\x78",
    ];
    let name = inside.rsplit('/').next().unwrap_or(inside);
    let object = (inside.starts_with("objects/") || inside.contains("/objects/"))
        && magic.iter().any(|m| head.starts_with(m));
    let index = name == "index" && head.starts_with(b"DIRC");
    // Packed data has control characters all through; a script has none.
    (object || index) && !is_textual(head)
}

fn odd_text(text: String, mut also: Vec<String>, odd: Odd, mislabelled: bool) -> Decoded {
    also.extend(without_invisible(&text));
    Decoded {
        kind: Kind::Text,
        text: Some(text),
        also,
        odd: Some(odd),
        mislabelled,
    }
}

fn not_text(kind: Kind, bytes: &[u8]) -> Decoded {
    Decoded {
        kind,
        text: None,
        also: strings(bytes),
        odd: None,
        mislabelled: false,
    }
}

fn by_magic(bytes: &[u8]) -> Option<Kind> {
    [
        (PROGRAM_MAGIC, Kind::Program),
        (ARCHIVE_MAGIC, Kind::Archive),
        (DOCUMENT_MAGIC, Kind::Document),
    ]
    .into_iter()
    .find(|(magic, _)| starts(magic, bytes))
    .map(|(_, kind)| kind)
}

fn starts(magic: &[Magic], bytes: &[u8]) -> bool {
    magic
        .iter()
        .any(|(at, magic)| bytes.get(*at..).is_some_and(|b| b.starts_with(magic)))
}

fn has(extensions: &[&str], name: &str) -> bool {
    extension(name).is_some_and(|ext| extensions.contains(&ext.as_str()))
}

fn is_lfs_pointer(bytes: &[u8]) -> bool {
    bytes.len() < 300 && bytes.starts_with(b"version https://git-lfs.github.com/spec/v1\n")
}

/// The bytes as UTF-8. When they're cut short, up to the last whole
/// character.
fn utf8(bytes: &[u8], cut: bool) -> Option<&str> {
    match std::str::from_utf8(bytes) {
        Ok(text) => Some(text),
        Err(e) if cut && e.error_len().is_none() => {
            std::str::from_utf8(&bytes[..e.valid_up_to()]).ok()
        }
        Err(_) => None,
    }
}

/// The text of a file with a UTF-16 byte-order mark.
fn utf16(bytes: &[u8]) -> Option<String> {
    let little = match bytes {
        [0xFF, 0xFE, ..] => true,
        [0xFE, 0xFF, ..] => false,
        _ => return None,
    };
    let units = bytes[2..].chunks_exact(2).map(|pair| {
        let pair = [pair[0], pair[1]];
        if little {
            u16::from_le_bytes(pair)
        } else {
            u16::from_be_bytes(pair)
        }
    });
    Some(
        char::decode_utf16(units)
            .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
            .collect(),
    )
}

/// Ways to read bytes that aren't plain text: without NUL bytes (as a shell
/// does, and which turns UTF-16 and UTF-32 into plain text), and with them as
/// spaces.
fn readings(bytes: &[u8]) -> Vec<String> {
    let lossy = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    if !bytes.contains(&0) {
        return vec![lossy(bytes)];
    }
    let without: Vec<u8> = bytes.iter().copied().filter(|b| *b != 0).collect();
    let spaced: Vec<u8> = bytes
        .iter()
        .map(|b| if *b == 0 { b' ' } else { *b })
        .collect();
    vec![lossy(&without), lossy(&spaced)]
}

/// The readable runs in a file that isn't text, line by line, read both
/// without NUL bytes and with them as a break.
fn strings(bytes: &[u8]) -> Vec<String> {
    let mut out = vec![runs(bytes, true)];
    if bytes.contains(&0) {
        out.push(runs(bytes, false));
    }
    out.retain(|text| !text.is_empty());
    out
}

/// Lines holding a run of plain characters, with anything else between runs
/// shown as one replacement character.
fn runs(bytes: &[u8], skip_nul: bool) -> String {
    let mut out = String::new();
    let mut line = String::new();
    for raw in bytes.split(|b| matches!(b, b'\n' | b'\r')) {
        line.clear();
        let (mut run, mut longest) = (0usize, 0usize);
        for &b in raw {
            match b {
                b' '..=b'~' | b'\t' => {
                    line.push(char::from(b));
                    run += 1;
                    longest = longest.max(run);
                }
                0 if skip_nul => {}
                _ => {
                    if run > 0 {
                        line.push(char::REPLACEMENT_CHARACTER);
                    }
                    run = 0;
                }
            }
        }
        if longest >= SHORTEST_RUN {
            out.push_str(&line);
            out.push('\n');
        }
    }
    out
}

/// The same text without characters that can't be seen, when it has any: the
/// AI tool may read the word they split up.
fn without_invisible(text: &str) -> Option<String> {
    // Skips the search for plain ASCII, which is nearly every file.
    if text.is_ascii() || !text.contains(is_invisible) {
        return None;
    }
    Some(text.chars().filter(|c| !is_invisible(*c)).collect())
}

fn is_invisible(c: char) -> bool {
    matches!(c,
        '\u{AD}' | '\u{34F}' | '\u{61C}' | '\u{115F}' | '\u{1160}' | '\u{17B4}' | '\u{17B5}'
        | '\u{180B}'..='\u{180F}' | '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}'
        | '\u{2060}'..='\u{206F}' | '\u{3164}' | '\u{FE00}'..='\u{FE0F}' | '\u{FEFF}'
        | '\u{FFA0}' | '\u{E0000}'..='\u{E0FFF}')
}

/// Whether bytes read as text: hardly any control characters in them.
fn is_textual(bytes: &[u8]) -> bool {
    let control = bytes
        .iter()
        .filter(|b| matches!(b, 0x00..=0x08 | 0x0B | 0x0E..=0x1A | 0x1C..=0x1F | 0x7F))
        .count();
    control as f64 <= bytes.len() as f64 * MAX_CONTROL_SHARE
}

fn plain_share(bytes: &[u8]) -> f64 {
    let plain = bytes
        .iter()
        .filter(|b| matches!(b, b' '..=b'~' | b'\t' | b'\n' | b'\r'))
        .count();
    plain as f64 / bytes.len().max(1) as f64
}
