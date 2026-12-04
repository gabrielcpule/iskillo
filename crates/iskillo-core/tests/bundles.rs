//! Bundles: tools such as headroom, RTK, graphify and caveman recognised as
//! one card listing their parts, from the built-in definitions in
//! `rules/bundles/` and from heuristics. Item parts switch through the same
//! planners as everywhere else; the other parts are only shown.

use iskillo_core::bundles::{
    Bundle, BundlePart, Bundles, Clue, HookFrom, InstructionLine, Recognised,
};
use iskillo_core::inventory::{Placement, Scope, State};
use iskillo_core::{Environment, Harness, Iskillo};
use iskillo_testkit::{FakeHome, bundles as fixture, names};
use std::path::MAIN_SEPARATOR as SEP;

fn iskillo(home: &FakeHome) -> Iskillo {
    Iskillo::new(Environment {
        program_folders: vec![home.join(fixture::PATH_FOLDER)],
        ..Environment::stand_in(home.path())
    })
    .expect("opens")
}

fn bundle<'a>(bundles: &'a Bundles, id: &str) -> &'a Bundle {
    bundles
        .bundles
        .iter()
        .find(|b| b.id == id)
        .unwrap_or_else(|| {
            panic!(
                "no bundle {id} in {:?}",
                bundles.bundles.iter().map(|b| &b.id).collect::<Vec<_>>()
            )
        })
}

/// Each part as one short line, in the order the card lists them.
fn parts(bundle: &Bundle) -> Vec<String> {
    bundle
        .parts
        .iter()
        .map(|part| match part {
            BundlePart::Program { name, at } => format!("program {name} at {}", at.shown),
            BundlePart::Plugin { plugin } => format!("plugin {}", plugin.id),
            BundlePart::Skill { item } => format!("skill {}", item.name),
            BundlePart::McpServer { server } => format!("mcp {}", server.name),
            BundlePart::Hook {
                harness,
                event,
                from,
            } => {
                let event = event.as_deref().unwrap_or("-");
                match from {
                    HookFrom::Plugin { plugin } => {
                        format!("hook {} {event} from {plugin}", id(harness))
                    }
                    HookFrom::Settings { file } => {
                        format!("hook {} {event} in {}", id(harness), file.shown)
                    }
                }
            }
            BundlePart::Instructions {
                harness,
                line,
                file,
            } => match line {
                InstructionLine::Include { file: included } => {
                    format!("include {included} in {} {}", id(harness), file.shown)
                }
                InstructionLine::Section { heading } => {
                    format!("section {heading} in {} {}", id(harness), file.shown)
                }
            },
        })
        .collect()
}

fn id(harness: &Harness) -> &'static str {
    match harness {
        Harness::ClaudeCode => "claude",
        Harness::Codex => "codex",
        Harness::OpenCode => "opencode",
    }
}

fn shown(rel: &str) -> String {
    format!("~{SEP}{}", rel.replace('/', std::path::MAIN_SEPARATOR_STR))
}

#[test]
fn a_machine_without_any_of_these_tools_has_no_bundles() {
    let home = FakeHome::machine();

    let bundles = iskillo(&home).bundles(Scope::Global);

    assert_eq!(bundles.bundles, []);
}

#[test]
fn lists_each_known_tool_once_then_the_ones_heuristics_found() {
    let home = fixture::with_bundles();

    let bundles = iskillo(&home).bundles(Scope::Global);

    let ids: Vec<&str> = bundles.bundles.iter().map(|b| b.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "caveman",
            "graphify",
            "headroom",
            "rtk",
            "guess:lintel",
            "guess:tokenwise"
        ]
    );
}

#[test]
fn headroom_is_its_program_its_plugins_their_skill_and_hooks_and_its_mcp_server() {
    let home = fixture::with_bundles();

    let bundles = iskillo(&home).bundles(Scope::Global);

    let headroom = bundle(&bundles, "headroom");
    assert_eq!(headroom.name, "headroom");
    assert_eq!(
        headroom.recognised,
        Recognised::Known {
            repository: "headroomlabs-ai/headroom".into()
        }
    );
    assert_eq!(
        parts(headroom),
        [
            format!("program headroom at {}", shown(".local/bin/headroom")),
            "plugin claude:headroom-skill@headroom-marketplace".into(),
            "plugin claude:headroom@headroom-marketplace".into(),
            "skill headroom".into(),
            "mcp headroom".into(),
            "hook claude PreToolUse from headroom".into(),
            "hook claude SessionStart from headroom".into(),
        ]
    );
}

#[test]
fn rtk_is_its_program_hooks_and_instruction_lines_and_its_opencode_plugin() {
    let home = fixture::with_bundles();

    let bundles = iskillo(&home).bundles(Scope::Global);

    let rtk = bundle(&bundles, "rtk");
    assert_eq!(rtk.name, "RTK");
    assert_eq!(
        parts(rtk),
        [
            format!("program rtk at {}", shown(".cargo/bin/rtk")),
            "plugin opencode:rtk".into(),
            format!(
                "hook claude PreToolUse in {}",
                shown(".claude/settings.json")
            ),
            format!("hook codex PreToolUse in {}", shown(".codex/hooks.json")),
            format!("include RTK.md in claude {}", shown(".claude/CLAUDE.md")),
            format!("include RTK.md in codex {}", shown(".codex/AGENTS.md")),
        ]
    );
}

#[test]
fn graphify_is_its_program_its_skill_and_its_section_in_claude_md() {
    let home = fixture::with_bundles();

    let bundles = iskillo(&home).bundles(Scope::Global);

    assert_eq!(
        parts(bundle(&bundles, "graphify")),
        [
            format!("program graphify at {}", shown(".local/bin/graphify")),
            "skill graphify".into(),
            format!("section graphify in claude {}", shown(".claude/CLAUDE.md")),
        ]
    );
}

#[test]
fn caveman_is_the_skills_from_its_repository_its_opencode_plugin_and_its_program_on_the_path() {
    let home = fixture::with_bundles();

    let bundles = iskillo(&home).bundles(Scope::Global);

    assert_eq!(
        parts(bundle(&bundles, "caveman")),
        [
            format!("program caveman at {}", shown("opt/node/bin/caveman")),
            "plugin opencode:caveman".into(),
            "skill caveman".into(),
            "skill caveman-commit".into(),
        ]
    );
}

#[test]
fn a_program_is_only_looked_for_in_the_program_folders_and_never_counts_alone() {
    let home = fixture::with_bundles();
    let without_path = Iskillo::new(Environment::stand_in(home.path())).expect("opens");

    let bundles = without_path.bundles(Scope::Global);

    let caveman = bundle(&bundles, "caveman");
    assert!(
        !parts(caveman).iter().any(|p| p.starts_with("program")),
        "{:?}",
        parts(caveman)
    );

    let only_a_program = FakeHome::machine();
    fixture::program(&only_a_program, ".cargo/bin/rtk");
    assert_eq!(iskillo(&only_a_program).bundles(Scope::Global).bundles, []);
}

#[test]
fn a_folder_named_like_a_program_is_not_the_program() {
    let home = fixture::with_bundles();
    std::fs::remove_file(home.join(".cargo/bin/rtk")).unwrap();
    std::fs::create_dir_all(home.join(".cargo/bin/rtk")).unwrap();

    let bundles = iskillo(&home).bundles(Scope::Global);

    assert!(!parts(bundle(&bundles, "rtk"))[0].starts_with("program"));
}

#[test]
fn a_plugin_with_a_program_and_hooks_is_guessed_with_what_came_from_its_repository() {
    let home = fixture::with_bundles();

    let bundles = iskillo(&home).bundles(Scope::Global);

    let tokenwise = bundle(&bundles, "guess:tokenwise");
    assert_eq!(tokenwise.name, "tokenwise");
    assert_eq!(
        tokenwise.recognised,
        Recognised::Guessed {
            clue: Clue::PluginWithProgramAndHooks
        }
    );
    assert_eq!(
        parts(tokenwise),
        [
            format!(
                "program tokenwise at {}",
                shown(".claude/plugins/cache/tokenwise/tokenwise/1.0.0/bin/tokenwise")
            ),
            "plugin claude:tokenwise@tokenwise".into(),
            "skill tokenwise-tips".into(),
            "hook claude UserPromptSubmit from tokenwise".into(),
        ]
    );
}

#[test]
fn an_included_file_named_like_a_program_on_the_path_is_guessed_with_the_hooks_that_run_it() {
    let home = fixture::with_bundles();

    let bundles = iskillo(&home).bundles(Scope::Global);

    let lintel = bundle(&bundles, "guess:lintel");
    assert_eq!(
        lintel.recognised,
        Recognised::Guessed {
            clue: Clue::IncludeAndProgram
        }
    );
    assert_eq!(
        parts(lintel),
        [
            format!("program lintel at {}", shown(".local/bin/lintel")),
            format!("hook claude Stop in {}", shown(".claude/settings.json")),
            format!("include LINTEL.md in claude {}", shown(".claude/CLAUDE.md")),
        ]
    );
}

#[test]
fn an_include_without_a_matching_program_is_no_bundle() {
    let home = FakeHome::machine();
    fixture::append(&home, ".claude/CLAUDE.md", "@NOTES.md\n");

    assert_eq!(iskillo(&home).bundles(Scope::Global).bundles, []);
}

#[test]
fn item_parts_carry_their_state_and_switch_with_the_usual_planners() {
    let home = fixture::with_bundles();
    let iskillo = iskillo(&home);
    let bundles = iskillo.bundles(Scope::Global);

    let skill = bundle(&bundles, "graphify")
        .parts
        .iter()
        .find_map(|p| match p {
            BundlePart::Skill { item } => Some(item.clone()),
            _ => None,
        })
        .expect("graphify's skill");
    let claude = skill
        .entry(Harness::ClaudeCode)
        .expect("Claude Code sees it");
    assert_eq!(claude.state, State::On);
    assert_eq!(claude.placement, Placement::OwnFolder);
    let plan = iskillo
        .plan_turn(&skill.id, Harness::ClaudeCode, Scope::Global, false)
        .expect("plans");
    iskillo.apply(&plan).expect("applies");

    let plugin = bundle(&bundles, "headroom")
        .parts
        .iter()
        .find_map(|p| match p {
            BundlePart::Plugin { plugin } if plugin.name == "headroom" => Some(plugin.clone()),
            _ => None,
        })
        .expect("headroom's plugin");
    let plan = iskillo
        .plan_turn_plugin(&plugin.id, Harness::ClaudeCode, Scope::Global, false)
        .expect("plans");
    iskillo.apply(&plan).expect("applies");

    let after = iskillo.bundles(Scope::Global);
    let skill_after = bundle(&after, "graphify")
        .parts
        .iter()
        .find_map(|p| match p {
            BundlePart::Skill { item } => item.entry(Harness::ClaudeCode).map(|e| e.state),
            _ => None,
        });
    assert_eq!(skill_after, Some(State::Off));
    let plugin_after = bundle(&after, "headroom")
        .parts
        .iter()
        .find_map(|p| match p {
            BundlePart::Plugin { plugin } if plugin.name == "headroom" => Some(plugin.state),
            _ => None,
        });
    assert_eq!(plugin_after, Some(State::Off));
}

#[test]
fn an_mcp_server_part_switches_with_the_mcp_planner() {
    let home = fixture::with_bundles();
    let iskillo = iskillo(&home);
    let bundles = iskillo.bundles(Scope::Global);
    let server = bundle(&bundles, "headroom")
        .parts
        .iter()
        .find_map(|p| match p {
            BundlePart::McpServer { server } => Some(server.clone()),
            _ => None,
        })
        .expect("headroom's MCP server");

    let plan = iskillo.plan_mcp_turn(
        &server.id,
        Harness::ClaudeCode,
        Scope::Project(home.join(names::ACME_WEB)),
        false,
    );

    assert!(plan.is_ok(), "{plan:?}");
}

#[test]
fn what_reaches_a_front_end_never_quotes_a_hook_command_or_an_instruction_file() {
    let home = fixture::with_bundles();

    let json = serde_json::to_string(&iskillo(&home).bundles(Scope::Global)).unwrap();

    for quoted in [
        "rtk hook claude",
        "rtk hook codex",
        "headroom init hook ensure",
        "lintel check",
        "tokenwise count",
        "This project has a graphify",
    ] {
        assert!(!json.contains(quoted), "{quoted:?} in {json}");
    }
}

#[test]
fn in_a_project_parts_carry_the_projects_settings_and_its_own_instruction_lines() {
    let home = fixture::with_bundles();
    fixture::append(
        &home,
        &format!("{}/CLAUDE.md", names::ACME_WEB),
        "@RTK.md\n",
    );
    let project = home.join(names::ACME_WEB);

    let bundles = iskillo(&home).bundles(Scope::Project(project));

    assert!(
        parts(bundle(&bundles, "rtk")).contains(&format!(
            "include RTK.md in claude {}",
            shown(&format!("{}/CLAUDE.md", names::ACME_WEB))
        )),
        "{:?}",
        parts(bundle(&bundles, "rtk"))
    );
    let skill = bundle(&bundles, "graphify")
        .parts
        .iter()
        .find_map(|p| match p {
            BundlePart::Skill { item } => item.entry(Harness::ClaudeCode).cloned(),
            _ => None,
        })
        .expect("graphify's skill");
    assert!(skill.project.is_some(), "{skill:?}");
}

#[cfg(unix)]
#[test]
fn a_project_instruction_file_that_leads_outside_the_project_is_not_read() {
    let home = fixture::with_bundles();
    let outside = home.write("elsewhere/CLAUDE.md", "@RTK.md\n");
    std::os::unix::fs::symlink(
        &outside,
        home.join(&format!("{}/CLAUDE.md", names::ACME_WEB)),
    )
    .unwrap();

    let bundles = iskillo(&home).bundles(Scope::Project(home.join(names::ACME_WEB)));

    assert!(
        !parts(bundle(&bundles, "rtk"))
            .iter()
            .any(|p| p.contains(names::ACME_WEB.split('/').next_back().unwrap())),
        "{:?}",
        parts(bundle(&bundles, "rtk"))
    );
}

#[test]
fn the_files_with_outside_parts_are_watched_so_the_cards_follow_outside_edits() {
    let home = FakeHome::machine();
    let iskillo = iskillo(&home);

    let everywhere: Vec<_> = iskillo
        .watched_paths()
        .into_iter()
        .map(|w| w.path.path)
        .collect();
    let project: Vec<_> = iskillo
        .watched_paths_in(&home.join(names::ACME_WEB))
        .into_iter()
        .map(|w| w.path.path)
        .collect();

    for file in [".claude/CLAUDE.md", ".codex/AGENTS.md", ".codex/hooks.json"] {
        assert!(everywhere.contains(&home.join(file)), "{file}");
    }
    let acme = dunce::canonicalize(home.join(names::ACME_WEB)).unwrap();
    for file in [
        acme.join("CLAUDE.md"),
        acme.join("AGENTS.md"),
        acme.join(".codex").join("hooks.json"),
    ] {
        assert!(project.contains(&file), "{file:?} in {project:?}");
    }
}

#[test]
fn an_instruction_file_pointing_at_another_ai_tools_file_does_not_make_that_tool_a_bundle() {
    let home = FakeHome::machine();
    for name in ["claude", "codex", "agents"] {
        fixture::program(&home, &format!("{}/{name}", fixture::PATH_FOLDER));
    }
    fixture::append(&home, ".codex/AGENTS.md", "Follow @CLAUDE.md as well.\n");
    fixture::append(&home, ".claude/CLAUDE.md", "@AGENTS.md\n@CODEX.md\n");
    fixture::settings_hook(
        &home,
        ".claude/settings.json",
        "Stop",
        "/x/claude-notify.sh",
    );
    let found = iskillo(&home).bundles(Scope::Global);
    assert!(
        found.bundles.is_empty(),
        "{:?}",
        found.bundles.iter().map(|b| &b.id).collect::<Vec<_>>()
    );
}

#[test]
fn a_project_agents_md_pointing_at_claude_md_does_not_make_claude_code_a_bundle() {
    let home = FakeHome::machine();
    fixture::program(&home, &format!("{}/claude", fixture::PATH_FOLDER));
    fixture::append(
        &home,
        &format!("{}/AGENTS.md", names::ACME_WEB),
        "See @CLAUDE.md\n",
    );
    let found = iskillo(&home).bundles(Scope::Project(home.join(names::ACME_WEB)));
    assert!(
        found.bundles.is_empty(),
        "{:?}",
        found.bundles.iter().map(|b| &b.id).collect::<Vec<_>>()
    );
}

#[test]
fn a_hook_event_no_ai_tool_documents_is_never_named() {
    let home = FakeHome::machine();
    fixture::settings_hook(
        &home,
        &format!("{}/.claude/settings.json", names::ACME_WEB),
        "sk-ant-api03-SECRETSECRET",
        "rtk hook claude",
    );
    fixture::rtk(&home);
    let found = iskillo(&home).bundles(Scope::Project(home.join(names::ACME_WEB)));
    let json = serde_json::to_string(&found).expect("serializes");
    assert!(!json.contains("SECRETSECRET"), "{json}");
    let rtk = parts(bundle(&found, "rtk"));
    assert!(
        rtk.iter().any(|p| p.starts_with("hook claude - in ")),
        "the hook is still listed, without its event: {rtk:?}"
    );
}

#[test]
fn graphifys_hooks_are_on_its_card_whether_its_path_is_bare_absolute_or_quoted() {
    let home = FakeHome::machine();
    fixture::graphify(&home);
    for command in [
        "C:/Users/me/.local/bin/graphify.EXE hook-guard read",
        "\"C:/Users/Sam Lee/.local/bin/graphify.exe\" hook-guard search --strict",
        "/home/sam/.local/bin/graphify hook-guard compact",
    ] {
        fixture::settings_hook(&home, ".claude/settings.json", "PreToolUse", command);
    }
    fixture::settings_hook(
        &home,
        ".codex/hooks.json",
        "PreToolUse",
        "graphify hook-check",
    );
    fixture::settings_hook(
        &home,
        ".claude/settings.json",
        "Stop",
        "graphify-notes --sync",
    );
    let found = iskillo(&home).bundles(Scope::Global);
    let hooks: Vec<String> = parts(bundle(&found, "graphify"))
        .into_iter()
        .filter(|p| p.starts_with("hook "))
        .collect();
    assert_eq!(
        hooks,
        [
            format!(
                "hook claude PreToolUse in {}",
                shown(".claude/settings.json")
            ),
            format!("hook codex PreToolUse in {}", shown(".codex/hooks.json")),
        ],
        "every graphify hook, once per file and event, and not graphify-notes"
    );
}
