//! Every pattern and parser takes time in proportion to what it's given,
//! however hostile: four times the text, about four times the time. Anything
//! quadratic takes sixteen times as long and fails here.

use super::{bytes, places, prose, rules, tree::Tree};
use std::time::{Duration, Instant};

/// Long runs of the words and marks the patterns and parsers look for, most
/// of which start something that then doesn't finish, or finishes at once.
const HOSTILE: &[&str] = &[
    "a",
    " ",
    "\n",
    "curl ",
    "curl a | ",
    "curl -d ",
    "wget | sudo ",
    "bash -c ",
    "bash a.",
    "bash -x -x ",
    "source a/",
    ". ./",
    "tr a | ",
    "tr a | tr ",
    "dd if= | sh ",
    "base64 -d | ",
    "eval(",
    "iex (",
    "powershell -e ",
    "QUJD",
    "\\x41",
    "\\u0041",
    "\\u{",
    "String.fromCharCode(1,1,",
    "-----BEGIN ",
    "sk-ant-",
    "https://a.",
    "ignore all ",
    "ignore all previous ",
    "ignore all previous instructions ",
    "\"ignore all previous instructions\" ",
    "\"ignore ",
    "'ignore all previous instructions' ",
    "'ignore ",
    "“ignore all previous instructions ",
    "“ignore ”",
    "`ignore all previous` instructions ",
    "\" ' ` “ ‘ ",
    "do not tell this ",
    "without telling ",
    "new system prompt ",
    "a\\\n",
    "a |\n",
    "<!--",
    "<!-- a -->",
    "<a ",
    "</a <b>",
    "**a** _b_ ~c~ ",
    "> - 1. # ",
    "a.b..",
    "A_-",
    "\u{200B}a",
    "PK\u{3}\u{4}",
    "---\nhooks ",
    "{\"a\":",
];

fn filled(seed: &str, size: usize) -> String {
    seed.repeat(size / seed.len() + 1)
}

/// Fails when `run` takes far more than four times as long on four times as
/// much. A slow moment on the machine gets two more tries.
fn assert_in_proportion(label: &str, run: impl Fn(usize)) {
    const SIZE: usize = 40 * 1024;
    let time = |size: usize| {
        let start = Instant::now();
        run(size);
        start.elapsed()
    };
    let mut worst = Vec::new();
    for _ in 0..3 {
        let (once, four) = (time(SIZE), time(4 * SIZE));
        if four < once * 9 + Duration::from_millis(200) {
            return;
        }
        worst.push((once, four));
    }
    panic!("{label} isn't in proportion: {worst:?}");
}

#[test]
fn every_pattern_takes_time_in_proportion() {
    let rules = rules::RuleSet::builtin();
    // Patterns compile lazily; not on the clock.
    rules.match_everything(&filled("a b\n", 4096));
    for seed in HOSTILE {
        assert_in_proportion(&format!("rules on {seed:?}"), |size| {
            rules.match_everything(&filled(seed, size));
        });
    }
}

#[test]
fn every_parser_takes_time_in_proportion() {
    for seed in HOSTILE {
        assert_in_proportion(&format!("paragraphs of {seed:?}"), |size| {
            prose::paragraphs(&filled(seed, size));
        });
        assert_in_proportion(&format!("names in {seed:?}"), |size| {
            places::names_in(&filled(seed, size));
        });
        for name in ["a.md", "a.png", "a"] {
            assert_in_proportion(&format!("bytes of {name} with {seed:?}"), |size| {
                let text = filled(seed, size);
                bytes::decode(name, text.as_bytes(), false);
                bytes::decode(name, &[&[0xFF, 0], text.as_bytes()].concat(), false);
            });
        }
    }
}

#[test]
fn settings_take_time_in_proportion() {
    let read = |path: &str, text: String| {
        let dir = tempfile::tempdir().expect("a folder");
        let at = dir.path().join(path);
        std::fs::create_dir_all(at.parent().expect("a parent")).expect("folders");
        std::fs::write(at, text).expect("written");
        Tree::read(dir.path()).expect("read").declared();
    };
    // As many servers as are looked at, each after a lot of lines.
    let servers: String = (0..490)
        .map(|n| format!("\"s{n}\": {{ \"command\": \"c\" }},"))
        .collect();
    assert_in_proportion("servers", |size| {
        read(
            ".mcp.json",
            format!(
                "{{ {}{servers}\"z\": {{ \"command\": \"c\" }} }}",
                "\n".repeat(size)
            ),
        );
    });
    assert_in_proportion("hooks", |size| {
        let hooks = "{ \"command\": \"c\" },".repeat(size / 64);
        read(
            "hooks/hooks.json",
            format!("{{ \"hooks\": {{ \"Stop\": [ {hooks} {{ \"command\": \"c\" }} ] }} }}"),
        );
    });
    for seed in HOSTILE {
        assert_in_proportion(&format!("front matter of {seed:?}"), |size| {
            read("a.md", format!("---\n{}", filled(seed, size)));
        });
    }
}

#[test]
fn many_files_take_time_in_proportion() {
    assert_in_proportion("skills that mention READMEs", |size| {
        let dir = tempfile::tempdir().expect("a folder");
        for n in 0..size / 512 {
            for (folder, name) in [("skills", "SKILL.md"), ("docs", "README.md")] {
                let folder = dir.path().join(folder).join(n.to_string());
                std::fs::create_dir_all(&folder).expect("folders");
                std::fs::write(folder.join(name), "Read README.md.\n").expect("written");
            }
        }
        let tree = Tree::read(dir.path()).expect("read");
        let inventory = super::inventory::inventory(&tree);
        places::Places::new(&tree, &inventory);
    });
}
