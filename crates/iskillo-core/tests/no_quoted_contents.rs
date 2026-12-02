//! A settings file that can't be parsed is reported by file, line and column,
//! never by what's in it (#51). A parser's own message can quote the faulty
//! line, and settings hold secrets (API keys, bearer tokens). Every broken
//! file here holds a fake secret; nothing iskillo returns, reports or refuses
//! with may carry any of it.

use iskillo_core::inventory::{Problem, Scope};
use iskillo_core::stand_in::CannedSources;
use iskillo_core::{Environment, Harness, HarnessChoice, InstallChoices, Iskillo, Sharing};
use iskillo_testkit::github::FakeRepo;
use iskillo_testkit::{FakeHome, names};
use std::path::Path;

/// What every fake secret starts with.
const SECRET: &str = "FAKE-SECRET-";

/// One settings file, broken, and how iskillo must report it.
struct Broken {
    /// Home-relative, `/` separators.
    file: &'static str,
    text: String,
    /// The whole reason, worked out by hand from `text`.
    reason: &'static str,
}

/// TOML: the third line holds the secret, then a stray word at column 35.
fn toml(tag: &str) -> String {
    format!("# Codex settings\n[mcp_servers.demo]\nbearer_token = \"{SECRET}{tag}\" oops\n")
}

/// JSON: a stray word at line 2, column 37, right after the secret.
fn json(tag: &str) -> String {
    format!("{{\n  \"env\": {{\"KEY\": \"{SECRET}{tag}\" oops}}\n}}\n")
}

/// JSONC (comments allowed): a stray word at line 3, column 37.
fn jsonc(tag: &str) -> String {
    format!("{{\n  // settings\n  \"env\": {{\"KEY\": \"{SECRET}{tag}\" oops}}\n}}\n")
}

/// Valid JSON whose value has the wrong type: the secret where a number goes,
/// ending at line 2, column 31.
fn wrong_shape(tag: &str) -> String {
    format!("{{\n  \"version\": \"{SECRET}{tag}\",\n  \"skills\": {{}}\n}}\n")
}

const TOML: &str = "it isn't valid TOML (line 3, column 35)";
const JSON: &str = "it isn't valid JSON (line 2, column 37)";
const JSONC: &str = "it isn't valid JSONC (line 3, column 37)";
const SHAPE: &str = "it isn't in the form expected (line 2, column 31)";

/// Every settings file a Harness (or `npx skills`) keeps that iskillo reads,
/// Everywhere and in a Project, each broken. Tags are four characters, so the
/// columns above hold for all.
fn broken_files() -> Vec<Broken> {
    let acme = names::ACME_WEB;
    let notes = names::NOTES_CLI;
    let leak = |s: String| -> &'static str { Box::leak(s.into_boxed_str()) };
    vec![
        // Codex.
        Broken {
            file: ".codex/config.toml",
            text: toml("cx01"),
            reason: TOML,
        },
        Broken {
            file: leak(format!("{acme}/.codex/config.toml")),
            text: toml("cx02"),
            reason: TOML,
        },
        // Claude Code.
        Broken {
            file: ".claude/settings.json",
            text: json("cc01"),
            reason: JSON,
        },
        Broken {
            file: ".claude.json",
            text: json("cc02"),
            reason: JSON,
        },
        Broken {
            file: ".claude/plugins/installed_plugins.json",
            text: json("cc03"),
            reason: JSON,
        },
        Broken {
            file: "etc/claude-code/managed-settings.json",
            text: json("cc05"),
            reason: JSON,
        },
        Broken {
            file: "etc/claude-code/managed-mcp.json",
            text: json("cc06"),
            reason: JSON,
        },
        Broken {
            file: leak(format!("{acme}/.claude/settings.json")),
            text: json("cc07"),
            reason: JSON,
        },
        Broken {
            file: leak(format!("{acme}/.claude/settings.local.json")),
            text: json("cc08"),
            reason: JSON,
        },
        Broken {
            file: leak(format!("{acme}/.mcp.json")),
            text: json("cc09"),
            reason: JSON,
        },
        // OpenCode: both global files, and a Project's.
        Broken {
            file: ".config/opencode/opencode.jsonc",
            text: jsonc("oc01"),
            reason: JSONC,
        },
        Broken {
            file: ".config/opencode/opencode.json",
            text: jsonc("oc02"),
            reason: JSONC,
        },
        Broken {
            file: leak(format!("{notes}/opencode.jsonc")),
            text: jsonc("oc03"),
            reason: JSONC,
        },
        // `npx skills`'s lock: not JSON, and JSON of the wrong shape.
        Broken {
            file: ".agents/.skill-lock.json",
            text: json("lk01"),
            reason: JSON,
        },
        Broken {
            file: ".agents/.skill-lock.json",
            text: wrong_shape("lk02"),
            reason: SHAPE,
        },
    ]
}

fn open(home: &FakeHome) -> Iskillo {
    Iskillo::new(Environment::stand_in(home.path())).expect("opens")
}

/// The machine fixture with `broken` written over its file.
fn home_with(broken: &Broken) -> FakeHome {
    let home = FakeHome::machine();
    home.write(broken.file, &broken.text);
    home
}

/// Runs `check` over the machine fixture with each of [`broken_files`]
/// written over its file, one thread per file.
fn each_broken_file(check: impl Fn(&Broken, &FakeHome, &Iskillo) + Sync) {
    std::thread::scope(|threads| {
        for broken in broken_files() {
            let check = &check;
            threads.spawn(move || {
                let home = home_with(&broken);
                check(&broken, &home, &open(&home));
            });
        }
    });
}

fn scopes(home: &FakeHome) -> [Scope; 3] {
    [
        Scope::Global,
        Scope::Project(home.join(names::ACME_WEB)),
        Scope::Project(home.join(names::NOTES_CLI)),
    ]
}

fn assert_no_secret(what: &str, words: &str, broken: &Broken) {
    let leak = [SECRET, "oops"]
        .iter()
        .find_map(|quoted| words.find(quoted));
    if let Some(at) = leak {
        let start = (0..=at.saturating_sub(200))
            .rev()
            .find(|&i| words.is_char_boundary(i))
            .unwrap_or(0);
        let around: String = words[start..].chars().take(400).collect();
        panic!("{what} quotes {}: ...{around}...", broken.file);
    }
}

/// Every problem iskillo reports about `broken.file`, from every list that
/// reports problems, as reasons.
fn reasons_for(iskillo: &Iskillo, home: &FakeHome, broken: &Broken) -> Vec<String> {
    let mut problems = Vec::new();
    for scope in scopes(home) {
        problems.extend(iskillo.inventory(scope.clone()).problems);
        problems.extend(iskillo.plugins(scope).problems);
    }
    problems
        .into_iter()
        .filter_map(|p| match p {
            Problem::UnreadableFile { file, reason } if is(&file.path, broken.file) => Some(reason),
            _ => None,
        })
        .collect()
}

fn is(path: &Path, rel: &str) -> bool {
    path.to_string_lossy()
        .replace('\\', "/")
        .ends_with(&format!("/{rel}"))
}

#[test]
fn a_broken_settings_file_is_reported_by_line_and_column_and_never_quoted() {
    each_broken_file(|broken, home, iskillo| {
        let reasons = reasons_for(iskillo, home, broken);

        assert!(!reasons.is_empty(), "{} isn't reported", broken.file);
        for reason in &reasons {
            assert_eq!(reason, broken.reason, "{}", broken.file);
        }
    });
}

#[test]
fn no_list_iskillo_reads_carries_a_broken_files_contents() {
    each_broken_file(|broken, home, iskillo| {
        for scope in scopes(home) {
            let inventory = iskillo.inventory(scope.clone());
            let words = serde_json::to_string(&inventory).unwrap();
            assert_no_secret("the inventory (Skills, MCP servers)", &words, broken);
            let words = serde_json::to_string(&iskillo.plugins(scope.clone())).unwrap();
            assert_no_secret("the Plugins", &words, broken);
            // One Item of each Source: they're read the same way.
            let ids = inventory
                .skills
                .iter()
                .filter_map(|group| group.items.first().map(|item| item.id.clone()))
                .chain(
                    inventory
                        .mcp_servers
                        .iter()
                        .filter_map(|group| group.items.first().map(|server| server.id.clone())),
                );
            for id in ids {
                let words =
                    serde_json::to_string(&iskillo.item_detail(&id, scope.clone())).unwrap();
                assert_no_secret("an Item's detail", &words, broken);
            }
        }
        let words = serde_json::to_string(&iskillo.projects()).unwrap();
        assert_no_secret("the Projects", &words, broken);
        let words = serde_json::to_string(&iskillo.detect_harnesses()).unwrap();
        assert_no_secret("detection", &words, broken);
        let words = serde_json::to_string(&iskillo.check_my_setup()).unwrap();
        assert_no_secret("Check my setup", &words, broken);
    });
}

/// Every change iskillo could be asked to plan over `home`, refused or not:
/// each Skill, MCP Server and Plugin, for each Harness, in each Scope and way
/// of saving, plus Use Everywhere and every Check my setup fix. Returns the
/// refusals, as the UI and the command line would word them and as Debug.
fn every_refusal(iskillo: &Iskillo, home: &FakeHome) -> Vec<String> {
    let mut refusals = Vec::new();
    let mut note = |words: String| refusals.push(words);
    for scope in scopes(home) {
        let ways: &[Option<Sharing>] = match scope {
            Scope::Project(_) => &[None, Some(Sharing::JustMe), Some(Sharing::SharedViaGit)],
            _ => &[None],
        };
        let inventory = iskillo.inventory(scope.clone());
        for item in inventory.all_skills() {
            for entry in &item.harnesses {
                let on = entry.state != iskillo_core::inventory::State::On;
                for way in ways {
                    let planned = match way {
                        None => iskillo.plan_turn(&item.id, entry.harness, scope.clone(), on),
                        Some(sharing) => iskillo.plan_turn_as(
                            &item.id,
                            entry.harness,
                            scope.clone(),
                            on,
                            *sharing,
                        ),
                    };
                    if let Err(e) = planned {
                        note(format!("{e} {e:?}"));
                    }
                }
                if let Err(e) = iskillo.plan_use_everywhere(&item.id, entry.harness, scope.clone())
                {
                    note(format!("{e} {e:?}"));
                }
            }
        }
        for server in inventory.all_mcp_servers() {
            for entry in &server.harnesses {
                let on = entry.state != iskillo_core::inventory::State::On;
                for way in ways {
                    let planned = match way {
                        None => iskillo.plan_mcp_turn(&server.id, entry.harness, scope.clone(), on),
                        Some(sharing) => iskillo.plan_mcp_turn_as(
                            &server.id,
                            entry.harness,
                            scope.clone(),
                            on,
                            *sharing,
                        ),
                    };
                    if let Err(e) = planned {
                        note(format!("{e} {e:?}"));
                    }
                }
            }
        }
        for plugin in iskillo.plugins(scope.clone()).all() {
            for on in [true, false] {
                for way in ways {
                    let planned = match way {
                        None => {
                            iskillo.plan_turn_plugin(&plugin.id, plugin.harness, scope.clone(), on)
                        }
                        Some(sharing) => iskillo.plan_turn_plugin_as(
                            &plugin.id,
                            plugin.harness,
                            scope.clone(),
                            on,
                            *sharing,
                        ),
                    };
                    if let Err(e) = planned {
                        note(format!("{e} {e:?}"));
                    }
                }
            }
        }
    }
    for finding in iskillo.check_my_setup().findings {
        if let Err(e) = iskillo.plan_setup_fix(&finding.id) {
            note(format!("{e} {e:?}"));
        }
    }
    refusals
}

#[test]
fn no_refused_change_quotes_a_broken_file() {
    each_broken_file(|broken, home, iskillo| {
        let refusals = every_refusal(iskillo, home);

        for refusal in &refusals {
            assert_no_secret("a refusal", refusal, broken);
        }
    });
}

#[test]
fn a_codex_switch_says_where_its_broken_settings_file_is() {
    let broken = &broken_files()[0];
    let home = home_with(broken);
    let iskillo = open(&home);

    let error = iskillo
        .plan_turn("commit-style", Harness::Codex, Scope::Global, false)
        .expect_err("refused");

    assert_eq!(
        error.to_string(),
        format!("couldn't read ~/.codex/config.toml: {TOML}"),
    );
}

/// OpenCode reads `opencode.json` and writes `opencode.jsonc` (the last that
/// exists): a refusal names the file that's broken, not the one it'd write.
#[test]
fn an_opencode_switch_names_the_broken_file_not_the_one_it_writes() {
    let home = FakeHome::machine();
    home.write(".config/opencode/opencode.json", &jsonc("oc09"));
    let acme = home.join(names::ACME_WEB);
    let iskillo = open(&home);
    let expected = |shown: &str| {
        format!("couldn't read {shown}: {JSONC}").replace('/', std::path::MAIN_SEPARATOR_STR)
    };

    let everywhere = iskillo
        .plan_turn("csv-wrangler", Harness::OpenCode, Scope::Global, false)
        .expect_err("refused");
    let in_project = iskillo
        .plan_turn(
            "csv-wrangler",
            Harness::OpenCode,
            Scope::Project(acme),
            false,
        )
        .expect_err("refused");

    for error in [everywhere, in_project] {
        assert_eq!(
            error.to_string(),
            expected("~/.config/opencode/opencode.json")
        );
    }

    // Installing into a Project for OpenCode reads the global files too.
    let repo = FakeRepo::known_clean();
    let iskillo = Iskillo::new(Environment {
        sources: Box::new(CannedSources::new().answer_all(repo.answers())),
        ..Environment::stand_in(home.path())
    })
    .expect("opens");
    let check = iskillo.check_source(&repo.link()).expect("checks");
    let choices = InstallChoices {
        project: Some(home.join(names::ACME_WEB)),
        harnesses: Some(vec![HarnessChoice {
            harness: Harness::OpenCode,
            sharing: Some(Sharing::SharedViaGit),
        }]),
        turn_on: true,
        ..InstallChoices::default()
    };
    let error = iskillo
        .plan_install(&check.copy, &choices)
        .expect_err("refused");
    assert_eq!(
        error.to_string(),
        expected("~/.config/opencode/opencode.json")
    );
}

#[test]
fn no_refused_install_quotes_a_broken_file() {
    let repo = FakeRepo::known_clean();
    std::thread::scope(|threads| {
        for broken in broken_files() {
            let repo = &repo;
            threads.spawn(move || {
                let home = home_with(&broken);
                let iskillo = Iskillo::new(Environment {
                    sources: Box::new(CannedSources::new().answer_all(repo.answers())),
                    ..Environment::stand_in(home.path())
                })
                .expect("opens");
                let check = iskillo.check_source(&repo.link()).expect("checks");
                let project = Some(home.join(names::ACME_WEB));
                let mut choices = Vec::new();
                for turn_on in [false, true] {
                    choices.push(InstallChoices {
                        turn_on,
                        ..InstallChoices::default()
                    });
                    for harness in [Harness::ClaudeCode, Harness::Codex, Harness::OpenCode] {
                        for sharing in [Sharing::JustMe, Sharing::SharedViaGit] {
                            choices.push(InstallChoices {
                                project: project.clone(),
                                harnesses: Some(vec![HarnessChoice {
                                    harness,
                                    sharing: Some(sharing),
                                }]),
                                turn_on,
                                ..InstallChoices::default()
                            });
                        }
                    }
                }
                // Planned only: installing plans the same again, and one
                // install would make the others "already in your Library".
                for choice in &choices {
                    if let Err(e) = iskillo.plan_install(&check.copy, choice) {
                        assert_no_secret("an install", &format!("{e} {e:?}"), &broken);
                    }
                }
            });
        }
    });
}

/// A file that breaks after a change was planned or made: applying the plan,
/// planning it again, undoing the change and the Activity all stay clean.
#[test]
fn applying_replanning_and_undoing_over_a_file_broken_since_never_quote_it() {
    type Text = fn(&str) -> String;
    let cases: [(&str, Harness, &str, Text); 3] = [
        (
            ".claude/settings.json",
            Harness::ClaudeCode,
            "csv-wrangler",
            json,
        ),
        (".codex/config.toml", Harness::Codex, "commit-style", toml),
        (
            ".config/opencode/opencode.jsonc",
            Harness::OpenCode,
            "csv-wrangler",
            jsonc,
        ),
    ];
    for (file, harness, skill, broken_text) in cases {
        let home = FakeHome::machine();
        let iskillo = open(&home);
        let plan_it = |iskillo: &Iskillo| iskillo.plan_turn(skill, harness, Scope::Global, false);
        let done = iskillo
            .apply(&plan_it(&iskillo).expect("plans"))
            .unwrap_or_else(|e| panic!("{file}: {e}"));
        let again = iskillo
            .plan_turn(skill, harness, Scope::Global, true)
            .expect("plans");
        let broken = Broken {
            file,
            text: broken_text("ap01"),
            reason: "",
        };
        home.write(file, &broken.text);

        let mut words = Vec::new();
        if let Err(e) = iskillo.apply(&again) {
            words.push(format!("{e} {e:?}"));
        }
        if let Err(e) =
            iskillo.apply_replanning(&again, |i| i.plan_turn(skill, harness, Scope::Global, true))
        {
            words.push(format!("{e} {e:?}"));
        }
        match iskillo.plan_undo(done.id) {
            Ok(plan) => {
                if let Err(e) = iskillo.apply(&plan) {
                    words.push(format!("{e} {e:?}"));
                }
            }
            Err(e) => words.push(format!("{e} {e:?}")),
        }
        if let Err(e) = iskillo.undo(done.id) {
            words.push(format!("{e} {e:?}"));
        }
        assert!(!words.is_empty(), "{file}: nothing was refused");
        for refusal in &words {
            assert_no_secret("applying or undoing", refusal, &broken);
        }
        let activity = format!("{:?}", iskillo.activity());
        assert_no_secret("the Activity", &activity, &broken);
    }
}

#[test]
fn iskillos_own_broken_files_are_never_quoted_either() {
    let home = FakeHome::machine();
    let iskillo = open(&home);
    let broken = Broken {
        file: "activity and settings",
        text: String::new(),
        reason: "",
    };
    std::fs::create_dir_all(iskillo.data_dir()).unwrap();
    std::fs::write(iskillo.data_dir().join("activity.json"), json("ow01")).unwrap();
    std::fs::write(
        iskillo.data_dir().join(iskillo_core::SETTINGS_FILE),
        format!("{{\"explainHarness\": \"{SECRET}ow02\"}}"),
    )
    .unwrap();

    let activity = format!("{:?}", iskillo.activity());
    assert_no_secret("the Activity", &activity, &broken);
    assert!(activity.contains("line 2, column 37"), "{activity}");
    let settings = serde_json::to_string(&iskillo.settings()).unwrap();
    assert_no_secret("the settings", &settings, &broken);
}

/// The guard against a new reader forgetting all this. Only
/// `crates/iskillo-core/src/parse.rs` may hand a file's text to a parser or
/// handle a parser's error (which can quote the file); every other line of
/// shipped code (the core, the command line, the app's Rust side, outside
/// their test modules) is checked for parser calls and parser error types.
///
/// A check over the code rather than over error paths: a test that drives
/// error paths only reaches the ones it lists, and a new reader is exactly
/// the one it wouldn't list. This one fails on the new line itself, wherever
/// it is, whatever error type or message it ends up in.
#[test]
fn only_one_module_hands_a_files_text_to_a_parser() {
    use regex::Regex;

    let forbidden = [
        // serde_json's parsers and its error (whose Display can quote a value).
        r"\bserde_json::(from_str|from_slice|from_reader|from_value|Deserializer|Error)\b",
        r"\buse serde_json::[^;]*\b(from_str|from_slice|from_reader|from_value|Deserializer|Error)\b",
        // toml and toml_edit: their parse errors quote the faulty line.
        r"\btoml::(from_str|from_slice|de|Deserializer)\b",
        r"\buse toml::[^;]*\b(from_str|from_slice|de)\b",
        r"\btoml_edit::(de|TomlError)\b|\bTomlError\b",
        // jsonc-parser (OpenCode's JSONC, and every JSON file edited in place).
        r"\bjsonc_parser::(parse_to_serde_value|parse_to_value|parse_to_ast|errors|ParseOptions)\b",
        r"\bCstRootNode::parse\b",
        // `str::parse` into anything but a number.
        r"\.parse::<\s*[^>]*[A-Z][^>]*>",
    ];
    let forbidden: Vec<Regex> = forbidden.iter().map(|r| Regex::new(r).unwrap()).collect();
    // A bare `.parse()` must say on its line that it reads a number.
    let bare_parse = Regex::new(r"\.parse\(\)").unwrap();
    let number = Regex::new(r"\b(i|u)(8|16|32|64|128|size)\b|\bf(32|64)\b").unwrap();
    // Files that may, and why.
    let allowed = [
        // The one module.
        "crates/iskillo-core/src/parse.rs",
        // iskillo's own Safety Check rules, compiled into the binary: an error
        // is for whoever edits them, and they hold nothing of the user's.
        "crates/iskillo-core/src/safety/rules.rs",
        "crates/iskillo-core/src/safety/signals.rs",
    ];

    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut found = Vec::new();
    let mut files = 0;
    for dir in [
        "crates/iskillo-core/src",
        "crates/iskillo-cli/src",
        "app/src-tauri/src",
    ] {
        for file in rust_files(&root.join(dir)) {
            let rel = file
                .strip_prefix(&root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            if allowed.contains(&rel.as_str()) {
                continue;
            }
            files += 1;
            let text = std::fs::read_to_string(&file).unwrap();
            for (n, line) in shipped_lines(&text) {
                let code = line.split("//").next().unwrap_or("");
                let parses = forbidden.iter().any(|r| r.is_match(code))
                    || (bare_parse.is_match(code) && !number.is_match(code));
                if parses {
                    found.push(format!("{rel}:{n}: {}", line.trim()));
                }
            }
        }
    }

    assert!(files > 50, "the guard read only {files} files");
    assert!(
        found.is_empty(),
        "parse through crate::parse (its ParseFailure never quotes the file), not here:\n{}",
        found.join("\n")
    );
}

/// Every `.rs` file under `dir`.
fn rust_files(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files.extend(rust_files(&path));
        } else if path.extension().is_some_and(|e| e == "rs") {
            files.push(path);
        }
    }
    files
}

/// `text`'s lines with their numbers, up to its test module: a
/// `#[cfg(test)]` followed by `mod`, which sits at the end of a file
/// throughout the workspace.
fn shipped_lines(text: &str) -> Vec<(usize, &str)> {
    let lines: Vec<&str> = text.lines().collect();
    let end = (0..lines.len())
        .find(|&i| {
            lines[i].trim() == "#[cfg(test)]"
                && lines
                    .get(i + 1)
                    .is_some_and(|next| next.trim_start().starts_with("mod "))
        })
        .unwrap_or(lines.len());
    (1..).zip(lines[..end].iter().copied()).collect()
}
