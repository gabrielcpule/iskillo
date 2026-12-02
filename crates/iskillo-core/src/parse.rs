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
/// unreadable rather than reading what OpenCode doesn't.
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

/// A JSONC file (JSON with comments and trailing commas), as `T`.
pub(crate) fn jsonc<T: DeserializeOwned>(text: &str) -> Result<T, ParseFailure> {
    jsonc_parser::parse_to_serde_value::<T>(text, &jsonc_options()).map_err(|e| jsonc_failure(&e))
}

/// A JSON or JSONC file as an editable tree, comments and layout kept.
pub(crate) fn jsonc_tree(text: &str) -> Result<CstRootNode, ParseFailure> {
    CstRootNode::parse(text, &jsonc_options()).map_err(|e| jsonc_failure(&e))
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

    #[test]
    fn jsonc_is_read_as_opencode_reads_it() {
        assert!(jsonc::<Value>("{ // note\n \"a\": [1, 2,],\n}").is_ok());
        for looser in [
            "{ a: 1 }",
            "{ \"a\": 'x' }",
            "{ \"a\": 1 \"b\": 2 }",
            "{ \"a\": 0x10 }",
        ] {
            assert!(jsonc::<Value>(looser).is_err(), "{looser}");
        }
    }
}
