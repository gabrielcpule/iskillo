//! Parsing the files iskillo reads, all in one place (#51).
//!
//! A parser's own message can quote the line it stopped at (the TOML parser
//! always does, and serde's "invalid type" errors quote the value), and
//! settings files hold secrets: API keys, bearer tokens. So a file that can't
//! be parsed is only ever described by what it isn't and where it stopped, a
//! [`ParseFailure`]: "it isn't valid TOML (line 3, column 35)". The file it's
//! about is named by whoever reports it.
//!
//! Only this module hands a file's text to a parser. The guard in
//! `tests/no_quoted_contents.rs` fails when code anywhere else does, so a new
//! reader can't forget this.

use jsonc_parser::ParseOptions;
use jsonc_parser::cst::CstRootNode;
use jsonc_parser::errors::{ParseError, ParseErrorKind};
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::fmt;
use std::ops::Range;

/// Why a file couldn't be parsed: what it isn't, and the line and column
/// (1-based, in characters) where the parser stopped, when it said. Never
/// any of the file's text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ParseFailure {
    kind: Kind,
    at: Option<(usize, usize)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Toml,
    Json,
    Jsonc,
    /// Valid, but not what was expected there (a string where a number goes,
    /// say).
    Form,
}

impl fmt::Display for ParseFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self.kind {
            Kind::Toml => "it isn't valid TOML",
            Kind::Json => "it isn't valid JSON",
            Kind::Jsonc => "it isn't valid JSONC",
            Kind::Form => "it isn't in the form expected",
        })?;
        match self.at {
            Some((line, column)) => write!(f, " (line {line}, column {column})"),
            None => Ok(()),
        }
    }
}

impl From<ParseFailure> for String {
    fn from(failure: ParseFailure) -> String {
        failure.to_string()
    }
}

/// How OpenCode parses its JSONC settings: comments and trailing commas, and
/// nothing looser. It rejects a whole file with any other error (`sl(text,
/// errors, { allowTrailingComma: true })` and `if (errors.length)` in
/// OpenCode 2.4.1's `Config.parseInfo`), so iskillo reports such a file as
/// unreadable rather than reading what OpenCode doesn't. What these options
/// can't say is in [`as_opencode_reads`].
fn jsonc_options() -> ParseOptions {
    ParseOptions {
        allow_comments: true,
        allow_trailing_commas: true,
        allow_loose_object_property_names: false,
        allow_missing_commas: false,
        allow_single_quoted_strings: false,
        allow_hexadecimal_numbers: false,
        allow_unary_plus_numbers: false,
        allow_bare_decimal_point_numbers: false,
        allow_non_finite_numbers: false,
        allow_extended_string_escapes: false,
    }
}

/// A TOML file as a plain table.
pub(crate) fn toml_table(text: &str) -> Result<toml::Table, ParseFailure> {
    text.parse::<toml::Table>()
        .map_err(|e| toml_failure(text, e.span()))
}

/// A TOML file as an editable document, comments and layout kept.
pub(crate) fn toml_document(text: &str) -> Result<toml_edit::DocumentMut, ParseFailure> {
    text.parse::<toml_edit::DocumentMut>()
        .map_err(|e| toml_failure(text, e.span()))
}

/// One TOML value, such as `"a string"`.
pub(crate) fn toml_value(text: &str) -> Result<toml_edit::Value, ParseFailure> {
    text.parse::<toml_edit::Value>()
        .map_err(|e| toml_failure(text, e.span()))
}

/// A JSON file, as `T`.
pub(crate) fn json<T: DeserializeOwned>(text: &str) -> Result<T, ParseFailure> {
    serde_json::from_str(text).map_err(|e| json_failure(&e))
}

/// A JSON answer's bytes, as `T`.
pub(crate) fn json_bytes<T: DeserializeOwned>(bytes: &[u8]) -> Result<T, ParseFailure> {
    serde_json::from_slice(bytes).map_err(|e| json_failure(&e))
}

/// A value already parsed from a file, as `T`.
pub(crate) fn json_value<T: DeserializeOwned>(value: Value) -> Result<T, ParseFailure> {
    serde_json::from_value(value).map_err(|e| json_failure(&e))
}

/// An OpenCode JSONC file (JSON with comments and trailing commas), as `T`,
/// read as OpenCode reads it (see [`as_opencode_reads`]).
pub(crate) fn jsonc<T: DeserializeOwned>(text: &str) -> Result<T, ParseFailure> {
    let (text, restore) = as_opencode_reads(text)?;
    let value = jsonc_parser::parse_to_serde_value::<Value>(&text, &jsonc_options())
        .map_err(|e| jsonc_failure(&e))?;
    json_value(restore.readable(value))
}

/// A JSON file as an editable tree, comments and layout kept.
pub(crate) fn jsonc_tree(text: &str) -> Result<CstRootNode, ParseFailure> {
    CstRootNode::parse(text, &jsonc_options()).map_err(|e| jsonc_failure(&e))
}

/// An OpenCode JSONC file as an editable tree, read as [`jsonc`] reads it,
/// with what puts back the bytes the tree was given in place of others.
pub(crate) fn opencode_tree(text: &str) -> Result<(CstRootNode, Restore), ParseFailure> {
    let (prepared, restore) = as_opencode_reads(text)?;
    let root = CstRootNode::parse(&prepared, &jsonc_options()).map_err(|e| jsonc_failure(&e))?;
    Ok((root, restore))
}

/// Puts back what [`as_opencode_reads`] swapped out, so an edited file keeps
/// every byte iskillo didn't edit.
#[derive(Debug, Default)]
pub(crate) struct Restore {
    bom: bool,
    /// (stand-in, original), each stand-in found once in the text.
    swaps: Vec<(String, String)>,
}

/// Why iskillo won't change or remove a value it read through a stand-in.
pub(crate) const ENV_VALUE: &str = "the setting iskillo would change takes its value from {env:…}, which only OpenCode fills in, so iskillo leaves it alone; change it in the file yourself";

impl Restore {
    /// What each stand-in reads as in a parsed value, and what to show for
    /// it: an `{env:…}` as its own text, a lone surrogate as U+FFFD.
    fn read_as(&self) -> Vec<(String, String)> {
        self.swaps
            .iter()
            .map(|(stand_in, original)| match stand_in.strip_prefix('"') {
                Some(inside) => (inside.trim_end_matches('"').to_owned(), original.clone()),
                None => {
                    let unit = u32::from_str_radix(&stand_in[2..], 16).unwrap_or(0xfffd);
                    let read = char::from_u32(unit).unwrap_or('\u{fffd}').to_string();
                    (read, '\u{fffd}'.to_string())
                }
            })
            .collect()
    }

    /// Whether `value` holds anything read through a stand-in, which no edit
    /// may change, remove or copy.
    pub(crate) fn holds_stand_in(&self, value: &Value) -> bool {
        let read_as = self.read_as();
        let mut found = false;
        walk_strings(value, &mut |s| {
            found |= read_as.iter().any(|(read, _)| s.contains(read.as_str()));
        });
        found
    }

    /// `value` with every stand-in shown as what it stands for.
    pub(crate) fn readable(&self, value: Value) -> Value {
        let read_as = self.read_as();
        if read_as.is_empty() {
            return value;
        }
        let swap = |s: String| {
            read_as
                .iter()
                .fold(s, |s, (read, shown)| s.replace(read.as_str(), shown))
        };
        map_strings(value, &swap)
    }

    pub(crate) fn apply(&self, text: String) -> String {
        let mut text = self.swaps.iter().fold(text, |text, (stand_in, original)| {
            text.replacen(stand_in, original, 1)
        });
        if self.bom {
            text.insert(0, BOM);
        }
        text
    }
}

const BOM: char = '\u{feff}';
/// Marks a stand-in; a file that already holds it gets none.
const MARK: char = '\u{e000}';

/// Whether `after` holds more of iskillo's stand-ins (or the private-use
/// characters and escapes they're made of) than `before`: a write that
/// would leave one in a file. A last check; edits never copy one.
pub(crate) fn adds_stand_in(before: Option<&str>, after: &str) -> bool {
    let count = |text: &str| {
        let chars = text
            .chars()
            .filter(|&c| ('\u{e000}'..='\u{f8ff}').contains(&c))
            .count();
        let lower = text.to_lowercase();
        let escapes = lower
            .match_indices("\\u")
            .filter(|(at, _)| {
                u32::from_str_radix(lower.get(at + 2..at + 6).unwrap_or(""), 16)
                    .is_ok_and(|u| (0xe000..=0xf8ff).contains(&u))
            })
            .count();
        chars + escapes
    };
    count(after) > before.map_or(0, count)
}

fn walk_strings(value: &Value, f: &mut impl FnMut(&str)) {
    match value {
        Value::String(s) => f(s),
        Value::Array(items) => items.iter().for_each(|v| walk_strings(v, f)),
        Value::Object(map) => map.iter().for_each(|(k, v)| {
            f(k);
            walk_strings(v, f);
        }),
        _ => {}
    }
}

fn map_strings(value: Value, f: &impl Fn(String) -> String) -> Value {
    match value {
        Value::String(s) => Value::String(f(s)),
        Value::Array(items) => Value::Array(items.into_iter().map(|v| map_strings(v, f)).collect()),
        Value::Object(map) => Value::Object(
            map.into_iter()
                .map(|(k, v)| (f(k), map_strings(v, f)))
                .collect(),
        ),
        other => other,
    }
}

/// `text` as OpenCode's parser sees it, for jsonc-parser, where their rules
/// differ. Every swap keeps each character's line and column, so a failure
/// still points at the right place. From OpenCode 2.4.1's binary (not run):
///
/// - Files are decoded with `new TextDecoder()`, which drops a leading BOM.
/// - `{env:NAME}` and `{file:path}` are put in before parsing
///   (`ConfigVariable.substitute`). An `{env:…}` value isn't known here and is
///   never looked up: one outside a string reads as a string of the same
///   length (put back by [`Restore`], shown as its own text, and never
///   changed, removed or copied by an edit). A file's contents go in escaped
///   and unquoted, so a `{file:…}` outside a string is invalid to OpenCode
///   too and isn't swapped. Inside a string or a comment both are text.
/// - Its scanner takes only space and tab as whitespace and CR and LF as
///   line breaks, and refuses any character 0-31 inside a string.
/// - It takes any `\uXXXX` escape. A lone surrogate, which a Rust string
///   can't hold, is swapped for an unused private-use escape of the same
///   length (put back by [`Restore`]).
pub(crate) fn as_opencode_reads(text: &str) -> Result<(String, Restore), ParseFailure> {
    let mut restore = Restore::default();
    let text = match text.strip_prefix(BOM) {
        Some(rest) => {
            restore.bom = true;
            rest
        }
        None => text,
    };
    let chars: Vec<char> = text.chars().collect();
    let can_mark = !chars.contains(&MARK);
    let mut out = String::with_capacity(text.len());
    let (mut line, mut column) = (1, 1);
    let fail = |line, column| ParseFailure {
        kind: Kind::Jsonc,
        at: Some((line, column)),
    };
    let mut state = State::Code;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        let mut taken = 1;
        match state {
            State::Code => match c {
                ' ' | '\t' | '\r' | '\n' => out.push(c),
                c if c.is_whitespace() || c == BOM => return Err(fail(line, column)),
                '"' => {
                    state = State::Str;
                    out.push(c);
                }
                '/' if next == Some('/') => {
                    state = State::LineComment;
                    out.push_str("//");
                    taken = 2;
                }
                '/' if next == Some('*') => {
                    state = State::BlockComment;
                    out.push_str("/*");
                    taken = 2;
                }
                '{' if can_mark => match token_at(&chars[i..]) {
                    Some(len) => {
                        let original: String = chars[i..i + len].iter().collect();
                        let stand_in = stand_in(restore.swaps.len(), len);
                        out.push_str(&stand_in);
                        restore.swaps.push((stand_in, original));
                        taken = len;
                    }
                    None => out.push(c),
                },
                _ => out.push(c),
            },
            State::Str => match c {
                '"' => {
                    state = State::Code;
                    out.push(c);
                }
                '\\' if next == Some('u') => {
                    let escape: String = chars[i..chars.len().min(i + 6)].iter().collect();
                    taken = escape.chars().count();
                    match lone_surrogate(&chars, i) {
                        true if can_mark => {
                            let unused = (0xe000..=0xf8ff_u32)
                                .map(|n| format!("\\u{n:04x}"))
                                .find(|escape| {
                                    !text.to_lowercase().contains(escape.as_str())
                                        && restore.swaps.iter().all(|(s, _)| s != escape)
                                })
                                .ok_or_else(|| fail(line, column))?;
                            out.push_str(&unused);
                            restore.swaps.push((unused, escape));
                        }
                        _ => out.push_str(&escape),
                    }
                }
                '\\' => {
                    out.push(c);
                    if let Some(escaped) = next {
                        if (escaped as u32) < 0x20 {
                            return Err(fail(line, column + 1));
                        }
                        out.push(escaped);
                        taken = 2;
                    }
                }
                c if (c as u32) < 0x20 => return Err(fail(line, column)),
                _ => out.push(c),
            },
            State::LineComment => {
                if c == '\r' || c == '\n' {
                    state = State::Code;
                }
                out.push(c);
            }
            State::BlockComment => {
                if c == '*' && next == Some('/') {
                    state = State::Code;
                    out.push_str("*/");
                    taken = 2;
                } else {
                    out.push(c);
                }
            }
        }
        for j in i..i + taken {
            let c = chars[j];
            if c == '\n' || (c == '\r' && chars.get(j + 1) != Some(&'\n')) {
                (line, column) = (line + 1, 1);
            } else {
                column += 1;
            }
        }
        i += taken;
    }
    Ok((out, restore))
}

#[derive(Clone, Copy)]
enum State {
    Code,
    Str,
    LineComment,
    BlockComment,
}

/// The length of the `{env:…}` at the start of `chars`, as OpenCode finds
/// one (`/\{env:([^}]+)\}/`), when it's on one line.
fn token_at(chars: &[char]) -> Option<usize> {
    const PREFIX: &str = "{env:";
    if !chars.iter().copied().take(PREFIX.len()).eq(PREFIX.chars()) {
        return None;
    }
    let prefix = PREFIX.len();
    let end = chars.iter().skip(prefix).position(|&c| c == '}')? + prefix;
    let name = &chars[prefix..end];
    let one_line = !name.is_empty() && !name.iter().any(|&c| c == '\n' || c == '\r');
    one_line.then_some(end + 1)
}

/// A JSON string of exactly `len` characters, marked as iskillo's.
fn stand_in(n: usize, len: usize) -> String {
    let inside = format!("{MARK}{n}");
    let fill = len.saturating_sub(2 + inside.chars().count());
    format!("\"{inside}{}\"", "_".repeat(fill))
}

/// Whether the `\uXXXX` at `chars[i]` is half a surrogate pair without its
/// other half.
fn lone_surrogate(chars: &[char], i: usize) -> bool {
    let unit = |at: usize| -> Option<u32> {
        if chars.get(at) != Some(&'\\') || chars.get(at + 1) != Some(&'u') {
            return None;
        }
        let hex: String = chars.get(at + 2..at + 6)?.iter().collect();
        u32::from_str_radix(&hex, 16).ok()
    };
    let high = |u: u32| (0xd800..0xdc00).contains(&u);
    let low = |u: u32| (0xdc00..0xe000).contains(&u);
    match unit(i) {
        Some(u) if high(u) => !unit(i + 6).is_some_and(low),
        Some(u) if low(u) => !(i >= 6 && unit(i - 6).is_some_and(high)),
        _ => false,
    }
}

fn toml_failure(text: &str, span: Option<Range<usize>>) -> ParseFailure {
    ParseFailure {
        kind: Kind::Toml,
        at: span.map(|span| line_and_column(text, span.start)),
    }
}

fn json_failure(e: &serde_json::Error) -> ParseFailure {
    ParseFailure {
        kind: match e.classify() {
            serde_json::error::Category::Data => Kind::Form,
            _ => Kind::Json,
        },
        // serde_json says line 0 when it has no position.
        at: (e.line() > 0).then(|| (e.line(), e.column())),
    }
}

fn jsonc_failure(e: &ParseError) -> ParseFailure {
    let custom = matches!(e.kind(), ParseErrorKind::Custom(_));
    let range = e.range();
    // A Custom error with no range has no position (it says line 1, column 1).
    let positioned = !(custom && range.start == 0 && range.end == 0);
    ParseFailure {
        kind: if custom { Kind::Form } else { Kind::Jsonc },
        at: positioned.then(|| (e.line_display(), e.column_display())),
    }
}

/// The 1-based line and column (in characters) of byte `offset` in `text`.
fn line_and_column(text: &str, offset: usize) -> (usize, usize) {
    let mut end = offset.min(text.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    let before = &text[..end];
    let line = before.matches('\n').count() + 1;
    let column = before.rsplit('\n').next().unwrap_or("").chars().count() + 1;
    (line, column)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failure_says_what_and_where_and_nothing_else() {
        let text = "a = 1\nkey = \"sk-live-123\" oops\n";

        let failure = toml_table(text).unwrap_err();

        assert_eq!(
            failure.to_string(),
            "it isn't valid TOML (line 2, column 21)"
        );
    }

    #[test]
    fn a_value_of_the_wrong_type_isnt_quoted() {
        #[derive(serde::Deserialize, Debug)]
        struct Lock {
            #[allow(dead_code)]
            version: u32,
        }

        let failure = json::<Lock>("{\"version\": \"sk-live-123\"}").unwrap_err();

        assert_eq!(
            failure.to_string(),
            "it isn't in the form expected (line 1, column 25)"
        );
    }

    #[test]
    fn columns_count_characters_not_bytes() {
        assert_eq!(line_and_column("é = x", 4), (1, 4));
        assert_eq!(line_and_column("a\r\nbc", 4), (2, 2));
    }

    /// What OpenCode 2.4.1 accepts, read from its binary (not run): its
    /// files are decoded with `new TextDecoder()` (which drops a leading
    /// BOM), `{env:…}` and `{file:…}` are put in, then Microsoft's
    /// jsonc-parser runs with `{ allowTrailingComma: true }` and any error
    /// rejects the file. Its scanner takes only space and tab as whitespace
    /// and CR and LF as line breaks, any `\uXXXX` escape (a lone surrogate
    /// too), and no character 0–31 inside a string.
    #[test]
    fn jsonc_is_read_as_opencode_reads_it() {
        let accepted = [
            "{ // note\n \"a\": [1, 2,],\n}",
            "{ /* block */ \"a\": 1 }",
            "\r\n{\t\"a\":\t1\r\n}\r\n",
            "{ \"a\": \"\\ud800\" }",
            "{ \"a\": \"\\udfff and \\ud83d\\ude00\" }",
            "\u{feff}{ \"a\": 1 }",
            // Put in by OpenCode before it parses: never resolved here.
            "{ \"port\": {env:PORT} }",
            "{ \"key\": \"{env:API_KEY}\", \"prompt\": \"{file:./prompt.txt}\" }",
            "{ {env:NAME}: 1 }",
            // OpenCode rejects a file with no value, which comes to the same
            // as an empty object (nothing in it applies); iskillo reads it
            // as one, so it can write the first setting there.
            "",
            "// only a comment\n",
        ];
        for text in accepted {
            assert!(jsonc::<Value>(text).is_ok(), "rejected {text:?}");
        }
        let rejected = [
            "{ a: 1 }",
            "{ \"a\": 'x' }",
            "{ \"a\": 1 \"b\": 2 }",
            "{ \"a\": 0x10 }",
            "{ \"a\": +1 }",
            "{ \"a\": .5 }",
            "{ \"a\": NaN }",
            "{ \"a\": \"\\x41\" }",
            // Whitespace OpenCode doesn't take.
            "{\u{a0}\"a\": 1 }",
            "{\u{b}\"a\": 1 }",
            "{\u{c}\"a\": 1 }",
            "{\u{3000}\"a\": 1 }",
            "{\u{2028}\"a\": 1 }",
            "{ \"a\": 1 }\u{feff}",
            // Raw characters 0–31 inside a string.
            "{ \"a\": \"tab\there\" }",
            "{ \"a\": \"two\nlines\" }",
            "{ \"a\": \"nul\u{0}\" }",
            "{ \"a\": 1 /* open",
            "{ \"a\": {env:PORT }",
            // OpenCode puts a file's contents in escaped but unquoted.
            "{ \"prompt\": {file:./prompt.txt} }",
        ];
        for text in rejected {
            assert!(jsonc::<Value>(text).is_err(), "accepted {text:?}");
        }
    }

    #[test]
    fn a_jsonc_failure_points_at_the_character_opencode_stops_at() {
        let failure = jsonc::<Value>("{\n  \"a\": \"x\ty\"\n}").unwrap_err();
        assert_eq!(
            failure.to_string(),
            "it isn't valid JSONC (line 2, column 10)"
        );

        let failure = jsonc::<Value>("{\n \u{a0}\"a\": 1\n}").unwrap_err();
        assert_eq!(
            failure.to_string(),
            "it isn't valid JSONC (line 2, column 2)"
        );

        // Line 1 counts from after the BOM, as OpenCode's decoder drops it.
        let failure = jsonc::<Value>("\u{feff}{ \"a\" 1 }").unwrap_err();
        assert_eq!(
            failure.to_string(),
            "it isn't valid JSONC (line 1, column 7)"
        );
    }
}
