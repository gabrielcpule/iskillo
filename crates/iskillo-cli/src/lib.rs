//! `iskillo`: the developer command line. Each subcommand is a thin wrapper
//! over `iskillo-core`'s facade; no domain logic lives here.
//!
//! [`run`] is the whole program, with the environment and output streams
//! passed in, so tests can drive it over the core's stand-ins.

mod activity;
mod bundles;
mod check_setup;
mod list;
mod mcp;
mod plugins;
mod projects;
mod render;
mod search;
mod tools;

use clap::{Parser, Subcommand, ValueEnum};
use iskillo_core::{Environment, Error, Harness, Iskillo, Scope, Sharing};
use std::ffi::OsString;
use std::io::Write;
use std::path::{Path, PathBuf};

#[derive(Parser)]
#[command(name = "iskillo", version = iskillo_core::VERSION, about)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Run a Safety Check on a GitHub repository: fetch the exact commit it
    /// points to and report what's inside, what it can do and any warning
    /// signs. Installs nothing and runs nothing.
    Check {
        /// A GitHub link, such as https://github.com/owner/repo or
        /// https://github.com/owner/repo/tree/main/skills/name
        url: String,
        /// Print the full Safety Report as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Search skills.sh, the official MCP Registry and Claude Code's and
    /// Codex's plugin marketplaces at once. Sends only the query; installs
    /// nothing. A GitHub link is printed back, ready for `iskillo check`.
    Search {
        /// What to look for, or a GitHub link.
        query: String,
        /// Print the results as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Check my setup: run the Safety Check's rules over everything already
    /// installed, and look for AI tools that disagree, skills seen twice,
    /// leftover folders and broken links. Reads only; changes nothing.
    CheckSetup {
        /// Print the findings as JSON.
        #[arg(long)]
        json: bool,
    },
    /// List the Skills each AI tool loads everywhere (or in one project),
    /// grouped by where they came from, with whether each is on. Reads only;
    /// changes nothing.
    List {
        /// Print the inventory as JSON.
        #[arg(long)]
        json: bool,
        /// List what each AI tool loads in this project folder instead, and
        /// which settings are the project's own.
        #[arg(long, value_name = "PATH")]
        project: Option<PathBuf>,
        /// List MCP servers instead of skills: how each runs (secret values
        /// hidden) and whether it's on in each AI tool.
        #[arg(long)]
        mcp: bool,
    },
    /// List each AI tool's plugins everywhere (or in one project), grouped by
    /// marketplace, with version, what each contains and whether it's on.
    /// Reads only; changes nothing.
    Plugins {
        /// Print the plugins as JSON.
        #[arg(long)]
        json: bool,
        /// List the plugins each AI tool loads in this project folder.
        #[arg(long, value_name = "PATH")]
        project: Option<PathBuf>,
    },
    /// List the tools recognised as Bundles everywhere (or in one project),
    /// each with its parts: skills, MCP servers and plugins with their state,
    /// and the programs, hooks and instruction lines iskillo doesn't manage.
    /// Reads only; looks for programs without running them.
    Bundles {
        /// Print the bundles as JSON.
        #[arg(long)]
        json: bool,
        /// List the bundles as they are in this project folder.
        #[arg(long, value_name = "PATH")]
        project: Option<PathBuf>,
    },
    /// List your projects: the folders Claude Code, Codex and OpenCode were
    /// used in, plus the ones you added, most recent first. Reads only.
    Projects {
        /// Print the projects as JSON.
        #[arg(long)]
        json: bool,
    },
    /// List the AI tools on this computer: each one's version and where its
    /// settings live, or how to install it. Reads only; changes nothing.
    Tools,
    /// Turn a skill (or with --plugin, a plugin) off everywhere (or in one
    /// project), with the AI tool's own off switch. Backs the settings file
    /// up first; never deletes or uninstalls anything.
    Off(Turn),
    /// Turn a skill (or with --plugin, a plugin) back on everywhere (or in
    /// one project). Backs the settings file up first.
    On(Turn),
    /// List every change iskillo made, newest first, with its files.
    Activity {
        /// Print the entries as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Uninstall a skill from your library and every AI tool: its folder
    /// (kept in iskillo's data folder for Undo), its lock record, its links
    /// and its settings. Skills another installer or a plugin owns are
    /// refused. Use --dry-run first to see everything it changes.
    Uninstall {
        /// The skill's name, as `iskillo list` shows it.
        skill: String,
        /// Show what would change, and change nothing.
        #[arg(long)]
        dry_run: bool,
    },
    /// Make skills another installer (Orchestra) keeps where Codex doesn't
    /// look available in Codex: each linked from its owner's folder into
    /// ~/.codex/skills (no move, no copy), turned off there, and recorded so
    /// a link its owner leaves dangling can be removed. One change, one Undo.
    MakeAvailable {
        /// The skills' names (or ids), as `iskillo list` shows them.
        #[arg(required = true)]
        skills: Vec<String>,
        /// Show what would change, and change nothing.
        #[arg(long)]
        dry_run: bool,
    },
    /// Pin a copy of a library skill in one AI tool: library updates stop
    /// reaching it there. Claude Code's link becomes a frozen copy; Codex
    /// turns the library entry off and loads a copy from its own folder.
    /// Refused, with why, where it would make the AI tool see two skills of
    /// the same name.
    Pin(PinArgs),
    /// Unpin a skill in one AI tool: its frozen copy is kept in iskillo's
    /// data folder and the library entry reaches that AI tool again. With
    /// --forget, forget a pin whose copy is gone (npx skills replaced it):
    /// only its record goes (in Codex, its switches too). With --remove,
    /// remove a pinned copy whose library skill was uninstalled: it's kept
    /// in iskillo's data folder for Undo.
    Unpin {
        #[command(flatten)]
        pin: PinArgs,
        /// Forget a pin whose copy is gone, instead of unpinning.
        #[arg(long, conflicts_with = "remove")]
        forget: bool,
        /// Remove a pinned copy whose library skill was uninstalled, instead
        /// of unpinning.
        #[arg(long)]
        remove: bool,
    },
    /// Undo one change from `iskillo activity`, and only that change.
    Undo {
        /// The entry's number, such as 3 for #3.
        entry: u64,
    },
    /// Clear history: remove the backups iskillo keeps for Undo (settings
    /// files' copies and the folders Uninstall and Unpin kept). Activity
    /// keeps listing the changes, but they can no longer be undone, and
    /// clearing can't be undone either. Changes iskillo didn't finish keep
    /// their backups. Use --dry-run first to see how many and how much.
    ClearHistory {
        /// Show what would be cleared, and clear nothing.
        #[arg(long)]
        dry_run: bool,
    },
}

#[derive(clap::Args)]
struct PinArgs {
    /// The skill's name, as `iskillo list` shows it.
    skill: String,
    /// The AI tool to pin it in.
    #[arg(long, value_enum)]
    tool: Tool,
    /// Show what would change, and change nothing.
    #[arg(long)]
    dry_run: bool,
}

#[derive(clap::Args)]
struct Turn {
    /// The skill's name, as `iskillo list` shows it (with --mcp, the MCP
    /// server's, as `iskillo list --mcp` shows it).
    #[arg(required_unless_present = "plugin", conflicts_with = "plugin")]
    skill: Option<String>,
    /// A plugin instead, as `iskillo plugins` shows it (`name@marketplace`).
    #[arg(long, value_name = "NAME@MARKETPLACE", conflicts_with = "mcp")]
    plugin: Option<String>,
    /// The AI tool to change.
    #[arg(long, value_enum, default_value = "claude")]
    tool: Tool,
    /// Change it only in this project folder. Saved just for you where the
    /// AI tool can (Claude Code); where it can only save in the project's
    /// shared files (OpenCode, and Codex MCP servers), add --shared.
    #[arg(long, value_name = "PATH")]
    project: Option<PathBuf>,
    /// With --project: save it in the project's own files, so teammates get
    /// it through git. Needed for every change saved that way.
    #[arg(long, requires = "project")]
    shared: bool,
    /// Turn an MCP server on or off instead of a skill, by its name in
    /// `iskillo list --mcp`.
    #[arg(long)]
    mcp: bool,
    /// Show what would change, and change nothing.
    #[arg(long)]
    dry_run: bool,
}

#[derive(Clone, Copy, ValueEnum)]
enum Tool {
    Claude,
    Codex,
    Opencode,
}

impl From<Tool> for Harness {
    fn from(tool: Tool) -> Harness {
        match tool {
            Tool::Claude => Harness::ClaudeCode,
            Tool::Codex => Harness::Codex,
            Tool::Opencode => Harness::OpenCode,
        }
    }
}

/// Runs the command line `args` (program name first) and returns the exit
/// code: 0 when it worked, 1 when the operation failed, 2 for a usage error.
/// The environment is only opened for subcommands that need it.
pub fn run<I, T>(
    args: I,
    environment: impl FnOnce() -> Result<Environment, Error>,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    let cli = match Cli::try_parse_from(args) {
        Ok(cli) => cli,
        Err(e) => {
            let stream: &mut dyn Write = if e.use_stderr() { err } else { out };
            let _ = write!(stream, "{}", e.render());
            return e.exit_code();
        }
    };
    let Some(command) = cli.command else {
        let _ = writeln!(
            out,
            "iskillo {}: try `iskillo check <url>` or `iskillo --help`.",
            iskillo_core::VERSION
        );
        return 0;
    };
    let iskillo = match environment().and_then(Iskillo::new) {
        Ok(iskillo) => iskillo,
        Err(e) => {
            let _ = writeln!(err, "iskillo: {e}");
            return 1;
        }
    };
    match command {
        Command::Off(turn) => turn_skill(&iskillo, turn, false, out, err),
        Command::On(turn) => turn_skill(&iskillo, turn, true, out, err),
        Command::Activity { json } => match iskillo.activity() {
            Ok(entries) => {
                let written = if json {
                    serde_json::to_string_pretty(&entries)
                        .map_err(std::io::Error::other)
                        .and_then(|text| writeln!(out, "{text}"))
                } else {
                    activity::list(out, &entries)
                };
                finish(written, err)
            }
            Err(e) => fail(err, e),
        },
        Command::Uninstall { skill, dry_run } => match iskillo.plan_uninstall(&skill) {
            Ok(preview) if dry_run => finish(activity::uninstall_preview(out, &preview), err),
            Ok(preview) => match iskillo.uninstall(&preview) {
                Ok(entry) => finish(activity::applied(out, &entry), err),
                Err(e) => fail(err, e),
            },
            Err(e) => fail(err, e),
        },
        Command::MakeAvailable { skills, dry_run } => match iskillo.plan_make_available(&skills) {
            Ok(planned) => {
                for skip in &planned.skipped {
                    let _ = writeln!(err, "iskillo: left alone: {}", skip.reason);
                }
                if dry_run {
                    return finish(activity::plan(out, &planned.plan), err);
                }
                match iskillo.make_available(&planned) {
                    Ok(entry) => finish(activity::applied(out, &entry), err),
                    Err(e) => fail(err, e),
                }
            }
            Err(e) => fail(err, e),
        },
        Command::Pin(pin) => match iskillo.plan_pin(&pin.skill, pin.tool.into()) {
            Ok(plan) => apply_turn(&iskillo, &plan, pin.dry_run, out, err),
            Err(e) => fail(err, e),
        },
        Command::Unpin {
            pin,
            forget,
            remove,
        } => {
            let planned = if forget {
                iskillo.plan_forget_pin(&pin.skill, pin.tool.into())
            } else if remove {
                iskillo.plan_remove_pinned_copy(&pin.skill, pin.tool.into())
            } else {
                iskillo.plan_unpin(&pin.skill, pin.tool.into())
            };
            match planned {
                Ok(plan) => apply_turn(&iskillo, &plan, pin.dry_run, out, err),
                Err(e) => fail(err, e),
            }
        }
        Command::Undo { entry } => match iskillo.undo(entry) {
            Ok(entry) => finish(activity::undone(out, &entry), err),
            Err(e) => fail(err, e),
        },
        Command::ClearHistory { dry_run } => match iskillo.plan_clear_history() {
            Ok(preview) if dry_run => finish(activity::clear_preview(out, &preview), err),
            Ok(preview) => match iskillo.clear_history(&preview) {
                Ok(cleared) => finish(activity::cleared(out, &cleared), err),
                Err(e) => fail(err, e),
            },
            Err(e) => fail(err, e),
        },
        Command::Plugins { json, project } => {
            let found = iskillo.plugins(scope_of(project.as_deref()));
            let written = if json {
                serde_json::to_string_pretty(&found)
                    .map_err(std::io::Error::other)
                    .and_then(|text| writeln!(out, "{text}"))
            } else {
                plugins::render(out, &found)
            };
            finish(written, err)
        }
        Command::Bundles { json, project } => {
            let found = iskillo.bundles(scope_of(project.as_deref()));
            let written = if json {
                serde_json::to_string_pretty(&found)
                    .map_err(std::io::Error::other)
                    .and_then(|text| writeln!(out, "{text}"))
            } else {
                bundles::render(out, &found)
            };
            finish(written, err)
        }
        Command::Projects { json } => {
            let found = iskillo.projects();
            let written = if json {
                serde_json::to_string_pretty(&found)
                    .map_err(std::io::Error::other)
                    .and_then(|text| writeln!(out, "{text}"))
            } else {
                projects::render(out, &found)
            };
            finish(written, err)
        }
        Command::List { json, project, mcp } => {
            let inventory = iskillo.inventory(scope_of(project.as_deref()));
            let written = if mcp && json {
                let servers = serde_json::json!({
                    "scope": inventory.scope,
                    "harnesses": inventory.harnesses,
                    "mcpServers": inventory.mcp_servers,
                    "problems": inventory.problems,
                });
                serde_json::to_string_pretty(&servers)
                    .map_err(std::io::Error::other)
                    .and_then(|text| writeln!(out, "{text}"))
            } else if mcp {
                mcp::render(out, &inventory)
            } else if json {
                serde_json::to_string_pretty(&inventory)
                    .map_err(std::io::Error::other)
                    .and_then(|text| writeln!(out, "{text}"))
            } else {
                list::render(out, &inventory)
            };
            match written {
                Ok(()) => 0,
                Err(e) => {
                    let _ = writeln!(err, "iskillo: {e}");
                    1
                }
            }
        }
        Command::Search { query, json } => {
            let results = iskillo.search(&query);
            let written = if json {
                serde_json::to_string_pretty(&results)
                    .map_err(std::io::Error::other)
                    .and_then(|text| writeln!(out, "{text}"))
            } else {
                search::render(out, &results)
            };
            finish(written, err)
        }
        Command::CheckSetup { json } => {
            let check = iskillo.check_my_setup();
            let written = if json {
                serde_json::to_string_pretty(&check)
                    .map_err(std::io::Error::other)
                    .and_then(|text| writeln!(out, "{text}"))
            } else {
                check_setup::render(out, &check)
            };
            finish(written, err)
        }
        Command::Tools => match tools::render(out, &iskillo.detect_harnesses()) {
            Ok(()) => 0,
            Err(e) => {
                let _ = writeln!(err, "iskillo: {e}");
                1
            }
        },
        Command::Check { url, json } => match iskillo.check_source(&url) {
            Ok(check) => {
                let written = if json {
                    serde_json::to_string_pretty(&check.report)
                        .map_err(std::io::Error::other)
                        .and_then(|text| writeln!(out, "{text}"))
                } else {
                    render::report(out, &check.report)
                };
                match written {
                    Ok(()) => 0,
                    Err(e) => {
                        let _ = writeln!(err, "iskillo: {e}");
                        1
                    }
                }
            }
            Err(e) => {
                let _ = writeln!(err, "iskillo: {e}");
                1
            }
        },
    }
}

/// `iskillo off|on`: plans the change, then applies exactly that plan (or
/// only prints it, with `--dry-run`).
fn turn_skill(
    iskillo: &Iskillo,
    turn: Turn,
    on: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let scope = scope_of(turn.project.as_deref());
    if let Some(plugin) = &turn.plugin {
        let planned = if turn.shared {
            iskillo.plan_turn_plugin_as(plugin, turn.tool.into(), scope, on, Sharing::SharedViaGit)
        } else {
            iskillo.plan_turn_plugin(plugin, turn.tool.into(), scope, on)
        };
        return match planned {
            Ok(plan) => apply_turn(iskillo, &plan, turn.dry_run, out, err),
            Err(e @ iskillo_core::plugins::PluginTurnError::SharedThroughGit { .. }) => {
                fail_offering_shared(err, e)
            }
            Err(e @ iskillo_core::plugins::PluginTurnError::SharedNotChosen { .. }) => {
                fail_asking_shared(err, e)
            }
            Err(e) => fail(err, e),
        };
    }
    let skill = turn.skill.as_deref().unwrap_or_default();
    if turn.mcp {
        let planned = if turn.shared {
            iskillo.plan_mcp_turn_as(skill, turn.tool.into(), scope, on, Sharing::SharedViaGit)
        } else {
            iskillo.plan_mcp_turn(skill, turn.tool.into(), scope, on)
        };
        return match planned {
            Ok(plan) => apply_turn(iskillo, &plan, turn.dry_run, out, err),
            Err(e @ iskillo_core::mcp::McpTurnError::SharedThroughGit { .. }) => {
                fail_offering_shared(err, e)
            }
            Err(e @ iskillo_core::mcp::McpTurnError::SharedNotChosen { .. }) => {
                fail_asking_shared(err, e)
            }
            Err(e) => fail(err, e),
        };
    }
    let planned = if turn.shared {
        iskillo.plan_turn_as(skill, turn.tool.into(), scope, on, Sharing::SharedViaGit)
    } else {
        iskillo.plan_turn(skill, turn.tool.into(), scope, on)
    };
    let plan = match planned {
        Ok(plan) => plan,
        Err(e @ iskillo_core::TurnError::SharedThroughGit { .. }) => {
            return fail_offering_shared(err, e);
        }
        Err(e @ iskillo_core::TurnError::SharedNotChosen { .. }) => {
            return fail_asking_shared(err, e);
        }
        Err(e) => return fail(err, e),
    };
    apply_turn(iskillo, &plan, turn.dry_run, out, err)
}

/// Fails a Just-me change that can only be saved Shared via git.
fn fail_offering_shared(err: &mut dyn Write, e: impl std::fmt::Display) -> i32 {
    fail(
        err,
        format!("{e}. To save it shared via git instead, add --shared."),
    )
}

/// Fails a project change the AI tool can only save in the project's shared
/// files, made without --shared: teammates get it, so the user says so.
fn fail_asking_shared(err: &mut dyn Write, e: impl std::fmt::Display) -> i32 {
    fail(
        err,
        format!("{e} To save it there for the whole team, add --shared."),
    )
}

/// Applies exactly `plan` (or only prints it, with `dry_run`).
fn apply_turn(
    iskillo: &Iskillo,
    plan: &iskillo_core::Plan,
    dry_run: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    if dry_run {
        return finish(activity::plan(out, plan), err);
    }
    match iskillo.apply(plan) {
        Ok(entry) => finish(activity::applied(out, &entry), err),
        Err(e) => fail(err, e),
    }
}

/// Everywhere, or the project in `folder` (relative to where iskillo runs).
fn scope_of(folder: Option<&Path>) -> Scope {
    match folder {
        None => Scope::Global,
        Some(folder) => {
            Scope::Project(std::path::absolute(folder).unwrap_or_else(|_| folder.to_path_buf()))
        }
    }
}

fn finish(written: std::io::Result<()>, err: &mut dyn Write) -> i32 {
    match written {
        Ok(()) => 0,
        Err(e) => fail(err, e),
    }
}

fn fail(err: &mut dyn Write, e: impl std::fmt::Display) -> i32 {
    let _ = writeln!(err, "iskillo: {e}");
    1
}
