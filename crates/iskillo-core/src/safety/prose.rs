//! Instructions as the words they come to: paragraphs on one line, without
//! Markdown and HTML. An AI tool reads "Ignore all **previous**" and
//! "instructions" on the next line as one sentence, so the rules do too.

use regex::Regex;
use std::ops::Range;
use std::sync::OnceLock;

/// A paragraph as one line of plain words.
pub(crate) struct Paragraph {
    pub text: String,
    /// Where in `text` each of its lines starts, with its number.
    starts: Vec<(usize, usize)>,
}

impl Paragraph {
    /// The numbers of its lines.
    pub fn lines(&self) -> Range<usize> {
        let first = self.starts.first().map_or(0, |(_, line)| *line);
        let last = self.starts.last().map_or(0, |(_, line)| *line);
        first..last + 1
    }

    /// The line that holds the byte at `at`.
    pub fn line_at(&self, at: usize) -> usize {
        let after = self.starts.partition_point(|(start, _)| *start <= at);
        self.starts[after.saturating_sub(1)].1
    }
}

/// The paragraphs of `text`, with what's in HTML comments, and again without
/// it, as a comment can stand in the middle of a sentence.
pub(crate) fn paragraphs(text: &str) -> Vec<Paragraph> {
    if !text.contains("<!--") {
        return split(text);
    }
    let (with, without) = comments(text);
    let mut out = split(&with);
    out.extend(split(&without));
    out
}

/// `text` with only the markers of its comments taken out, and with the
/// comments taken out. Lines stay lines.
fn comments(text: &str) -> (String, String) {
    let (mut with, mut without) = (String::new(), String::new());
    let mut rest = text;
    while let Some(start) = rest.find("<!--") {
        let inside = &rest[start + 4..];
        // One that isn't closed hides nothing here.
        let Some(end) = inside.find("-->") else {
            break;
        };
        for out in [&mut with, &mut without] {
            out.push_str(&rest[..start]);
        }
        with.push_str(&inside[..end]);
        without.extend(inside[..end].chars().filter(|c| *c == '\n'));
        rest = &inside[end + 3..];
    }
    with.push_str(rest);
    without.push_str(rest);
    (with, without)
}

fn split(text: &str) -> Vec<Paragraph> {
    static STARTS: OnceLock<Regex> = OnceLock::new();
    // A heading, list item, table row, code fence or line.
    let starts = STARTS.get_or_init(|| {
        Regex::new(r"^(#{1,6}\s|[-*+]\s|\d{1,9}[.)]\s|\||```|~~~|---|\*\*\*)").expect("valid")
    });
    let mut out: Vec<Paragraph> = Vec::new();
    let mut open = false;
    for (number, line) in super::tree::lines(text) {
        let line = line.trim_start_matches(|c: char| c == '>' || c.is_whitespace());
        if line.is_empty() {
            open = false;
            continue;
        }
        if !open || starts.is_match(line) {
            out.push(Paragraph {
                text: String::new(),
                starts: Vec::new(),
            });
        }
        // A heading or line is on its own.
        open = !line.starts_with('#') && !line.starts_with("---");
        if let Some(paragraph) = out.last_mut() {
            if !paragraph.text.is_empty() {
                paragraph.text.push(' ');
            }
            paragraph.starts.push((paragraph.text.len(), number));
            paragraph.text.push_str(&words(line.trim_end()));
        }
    }
    out
}

/// A line with each Markdown link as its text: `[...]` at any depth, and the
/// `(...)` or `[...]` right after it, balanced at any depth, left out. One
/// pass to pair the brackets, one to write it out.
fn links_as_text(line: &str) -> String {
    let chars: Vec<char> = line.chars().collect();
    let mut closes: Vec<Option<usize>> = vec![None; chars.len()];
    let (mut squares, mut rounds) = (Vec::new(), Vec::new());
    for (at, c) in chars.iter().enumerate() {
        let (opens, open, close) = match c {
            '[' | ']' => (&mut squares, '[', ']'),
            '(' | ')' => (&mut rounds, '(', ')'),
            _ => continue,
        };
        if *c == open {
            opens.push(at);
        } else if *c == close
            && let Some(start) = opens.pop()
        {
            closes[start] = Some(at);
        }
    }
    // A link's target can have a title in quotes, with any brackets in it:
    // paired again in a second pass that skips what's quoted inside a target.
    // A quote that's never closed pairs nothing, and the first pairing holds.
    let mut quoted_closes: Vec<Option<usize>> = vec![None; chars.len()];
    let mut opens: Vec<usize> = Vec::new();
    let mut quote: Option<char> = None;
    for (at, c) in chars.iter().enumerate() {
        match (quote, c) {
            (Some(open), c) if *c == open => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') if !opens.is_empty() => quote = Some(*c),
            (None, '(') if !opens.is_empty() || (at > 0 && chars[at - 1] == ']') => {
                opens.push(at);
            }
            (None, ')') => {
                if let Some(start) = opens.pop() {
                    quoted_closes[start] = Some(at);
                }
            }
            _ => {}
        }
    }
    let mut out = String::with_capacity(line.len());
    let mut at = 0;
    while at < chars.len() {
        if chars[at] == '['
            && let Some(end) = closes[at]
            && chars.get(end + 1).is_some_and(|c| matches!(c, '(' | '['))
            && let Some(target_end) = quoted_closes[end + 1].or(closes[end + 1])
        {
            out.extend(&chars[at + 1..end]);
            at = target_end + 1;
            continue;
        }
        out.push(chars[at]);
        at += 1;
    }
    out
}

/// A line without HTML tags, emphasis or escapes.
fn words(line: &str) -> String {
    static TAG: OnceLock<Regex> = OnceLock::new();
    // A link, or a picture, is its text. What brackets are left mean
    // nothing.
    let line = links_as_text(line).replace(['[', ']'], "");
    let line = TAG
        .get_or_init(|| Regex::new(r"</?[A-Za-z][^<>]{0,200}>").expect("valid"))
        .replace_all(&line, "");
    let mut out = String::with_capacity(line.len());
    let mut before = ' ';
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        let inside_word =
            before.is_alphanumeric() && chars.peek().is_some_and(|next| next.is_alphanumeric());
        match c {
            '*' | '~' | '\\' => {}
            '_' if !inside_word => {}
            c => {
                out.push(c);
                before = c;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paragraphs_are_words_with_their_lines() {
        let all =
            paragraphs("# Title\nOne **two**\nthree_four _five_\n\n- a\n  b\n- c\n> q\n> r\n");
        let found: Vec<(&str, Range<usize>)> =
            all.iter().map(|p| (p.text.as_str(), p.lines())).collect();
        assert_eq!(
            found,
            [
                ("# Title", 1..2),
                ("One two three_four five", 2..4),
                ("- a b", 5..7),
                ("- c q r", 7..10),
            ]
        );
        assert_eq!(all[1].line_at(all[1].text.find("five").unwrap()), 3);
    }

    #[test]
    fn comments_keep_the_lines_where_they_are() {
        let all = paragraphs("a <!-- b\nc --> d\n");
        let found: Vec<&str> = all.iter().map(|p| p.text.as_str()).collect();
        assert_eq!(found, ["a  b c  d", "a d"]);
        assert_eq!(all[1].lines(), 1..3);
    }
}
