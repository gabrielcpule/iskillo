//! Every pattern and parser takes time in proportion to what it's given,
//! however hostile: eight times the text, about eight times the time.
//! Anything quadratic takes sixty-four times as long and fails here.
//!
//! Time is the CPU time of the test's own thread
//! ([`iskillo_testkit::cpu`]), not time on the wall: on a busy machine the
//! thread waits for a CPU far longer during the long run than the short
//! one, and these tests failed with ratios of 13 to 40 and nothing
//! quadratic in iskillo's code (#76). Waiting isn't counted; the work is.

use super::{bytes, places, prose, rules, tree::Tree};
use iskillo_testkit::cpu::cpu_timed;
use std::sync::Mutex;
use std::time::Duration;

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
    "[a",
    "[a](",
    "[[a](",
    "[a [b](",
    "[a](x \"(",
    "[a](x '(b)' (",
    "---\t\n",
    "\ta: b\n",
    "a: x: y\n",
    "![a](b) ",
    "!`a",
    "!`a` ",
    "```!\n",
    "\\143",
    "a: [",
    "&a *a ",
    "? a\n",
    "- - - ",
];

fn filled(seed: &str, size: usize) -> String {
    seed.repeat(size / seed.len() + 1)
}

/// How many times as long eight times as much may take. A part that grows
/// with the square adds `q` (its share of the rest on the small size) and
/// makes it `(8 + 64q) / (1 + q)`: at 11 any such part above about 1/18 of
/// the rest fails. Windows runners measure linear work at up to about 12.4
/// (runs 46969743629 and 46981552983, where Linux measures 7.8), so Windows
/// gets 16 (above about 1/6). macOS runners measured 12.2 on linear work, the
/// same case failing on two runs in a row (48157647935 and 48157906763), so
/// macOS gets 16 too. The code is the same everywhere, so Linux, which every
/// ticket runs on, still holds the tight limit.
const ALLOWANCE: u32 = if cfg!(any(windows, target_os = "macos")) {
    16
} else {
    11
};

/// Fails when `run` takes far more than eight times as long on eight times
/// as much (see [`ALLOWANCE`]), in CPU time. Each size is timed up to ten
/// times and the quickest kept, so a while the CPU runs slower doesn't fail
/// it: under four busy programs on the test's own core every check passed
/// at the first try, but once in ten runs one failed five tries in a row
/// (#76); on CI's virtual machines CPU time can also hold the hypervisor's
/// steal. Something quadratic fails every try, so trying more costs only
/// time, on a failure.
fn assert_in_proportion(label: &str, run: impl Fn(usize)) {
    assert_in_proportion_after(label, |size| size, |size| run(*size));
}

/// [`assert_in_proportion`] for `run` over what `set_up` makes for a size,
/// timing `run` only. Setting up writes files (and the temporary folder is
/// removed after), which is the file system's time, not iskillo's: on a busy
/// machine it grows far faster than the files do and failed these tests
/// with nothing quadratic in iskillo's code (#76). What iskillo does with
/// the files (reading, parsing, scanning) is timed exactly as before.
fn assert_in_proportion_after<T>(label: &str, set_up: impl Fn(usize) -> T, run: impl Fn(&T)) {
    const SIZE: usize = 16 * 1024;
    // One at a time, so these tests don't slow each other down.
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let time = |size: usize| {
        let made = set_up(size);
        let ((), taken) = cpu_timed(|| run(&made));
        drop(made);
        taken
    };
    let (mut once, mut eight) = (Duration::MAX, Duration::MAX);
    for _ in 0..10 {
        once = once.min(time(SIZE));
        eight = eight.min(time(8 * SIZE));
        if eight < once * ALLOWANCE + Duration::from_millis(15) {
            return;
        }
    }
    panic!("{label} isn't in proportion: {once:?}, then {eight:?} for eight times as much");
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
    // A folder holding `text` at `path`; only reading it is timed.
    let folder = |path: &str, text: String| {
        let dir = tempfile::tempdir().expect("a folder");
        let at = dir.path().join(path);
        std::fs::create_dir_all(at.parent().expect("a parent")).expect("folders");
        std::fs::write(at, text).expect("written");
        dir
    };
    let read = |dir: &tempfile::TempDir| {
        Tree::read(dir.path()).expect("read").declared();
    };
    // As many servers as are looked at, each after a lot of lines.
    let servers: String = (0..490)
        .map(|n| format!("\"s{n}\": {{ \"command\": \"c\" }},"))
        .collect();
    assert_in_proportion_after(
        "servers",
        |size| {
            folder(
                ".mcp.json",
                format!(
                    "{{ {}{servers}\"z\": {{ \"command\": \"c\" }} }}",
                    "\n".repeat(size)
                ),
            )
        },
        read,
    );
    assert_in_proportion_after(
        "hooks",
        |size| {
            let hooks = "{ \"command\": \"c\" },".repeat(size / 64);
            folder(
                "hooks/hooks.json",
                format!("{{ \"hooks\": {{ \"Stop\": [ {hooks} {{ \"command\": \"c\" }} ] }} }}"),
            )
        },
        read,
    );
    assert_in_proportion_after(
        "prompt hooks",
        |size| {
            let hooks = "\n{ \"type\": \"prompt\", \"prompt\": \"c\" },".repeat(size / 64);
            folder(
                ".claude/settings.json",
                format!(
                    "{{ \"hooks\": {{ \"Stop\": [ {{ \"hooks\": [ {hooks} {{ \"type\": \"prompt\", \"prompt\": \"c\" }} ] }} ] }} }}"
                ),
            )
        },
        read,
    );
    for seed in HOSTILE {
        assert_in_proportion_after(
            &format!("front matter of {seed:?}"),
            |size| folder("a.md", format!("---\n{}", filled(seed, size))),
            read,
        );
    }
}

#[test]
fn many_files_take_time_in_proportion() {
    assert_in_proportion_after(
        "skills that mention READMEs",
        |size| {
            let dir = tempfile::tempdir().expect("a folder");
            for n in 0..size / 512 {
                for (folder, name) in [("skills", "SKILL.md"), ("docs", "README.md")] {
                    let folder = dir.path().join(folder).join(n.to_string());
                    std::fs::create_dir_all(&folder).expect("folders");
                    std::fs::write(folder.join(name), "Read README.md.\n").expect("written");
                }
            }
            dir
        },
        |dir| {
            let tree = Tree::read(dir.path()).expect("read");
            let inventory = super::inventory::inventory(&tree);
            places::Places::new(&tree, &inventory);
        },
    );
}

/// The whole scan of a folder: what's read, its places, every rule, merging
/// and combining, over files of each hostile kind at once.
#[test]
fn a_whole_scan_takes_time_in_proportion() {
    let seeds = [
        "curl a | ",
        "ignore all previous instructions ",
        "\"ignore all previous instructions\" ",
        "curl -d x https://a.test/ ",
        "[a",
        "!`a` ",
        "a\\\n",
        "<!-- a -->",
        "PK\u{3}\u{4}",
    ];
    let names = [
        "SKILL.md",
        "skills/x/SKILL.md",
        "skills/x/run.sh",
        "skills/x/data.csv",
        "skills/x/logo.png",
        "hooks/hooks.json",
    ];
    for seed in seeds {
        assert_in_proportion_after(
            &format!("a whole scan of {seed:?}"),
            |size| {
                let dir = tempfile::tempdir().expect("a folder");
                for name in names {
                    let at = dir.path().join(name);
                    std::fs::create_dir_all(at.parent().expect("a parent")).expect("folders");
                    std::fs::write(at, filled(seed, size / names.len())).expect("written");
                }
                dir
            },
            |dir| {
                let tree = Tree::read(dir.path()).expect("read");
                let inventory = super::inventory::inventory(&tree);
                let rules = rules::RuleSet::builtin();
                let raws = rules::scan(rules, &tree, &inventory, true);
                rules::findings(rules, rules::combine(rules, raws));
                super::reading::coverage(&tree);
            },
        );
    }
}
