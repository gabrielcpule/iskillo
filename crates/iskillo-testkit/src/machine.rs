//! The contents of the machine-shaped fixture, one function per piece.
//!
//! Small, but structurally faithful to what each installer and Harness writes.
//! Every name is invented. Templates use `{{path:<rel>}}` and `{{raw:<rel>}}`
//! for absolute paths inside the fake home (see `FakeHome::render`).

use crate::{FakeHome, LinkTarget, Piece};

pub(crate) fn build(home: &FakeHome, piece: Piece) {
    match piece {
        Piece::Projects => projects(home),
        Piece::Library => library(home),
        Piece::Orchestra => orchestra(home),
        Piece::ClaudeCode => claude_code(home),
        Piece::Codex => codex(home),
        Piece::OpenCode => opencode(home),
    }
}

// --- Projects ---------------------------------------------------------------

fn projects(home: &FakeHome) {
    git_repo(home, "code/acme-web");
    home.write("code/acme-web/README.md", "# acme-web\n");
    // Shared via git.
    home.write(
        "code/acme-web/.claude/settings.json",
        r#"{
  "skillOverrides": {
    "sql-formatter": "on"
  },
  "enabledPlugins": {
    "release-bot@acme-tools": true
  }
}
"#,
    );
    // Just me.
    home.write(
        "code/acme-web/.claude/settings.local.json",
        r#"{
  "skillOverrides": {
    "release-notes": "off"
  }
}
"#,
    );
    home.write(
        "code/acme-web/.claude/skills/acme-release/SKILL.md",
        &skill_md("acme-release", "Cut a release of acme-web."),
    );
    // Project MCP Servers, committed with the repo (Shared via git): Claude
    // Code's `.mcp.json` (https://code.claude.com/docs/en/mcp, project scope)
    // and Codex's project `.codex/config.toml`, which Codex reads in trusted
    // projects (https://learn.chatgpt.com/docs/extend/mcp).
    home.write("code/acme-web/.mcp.json", ACME_WEB_MCP_JSON);
    home.write("code/acme-web/.codex/config.toml", ACME_WEB_CODEX_CONFIG);

    // A worktree made by Claude Code, linked to the main repo the way git does.
    home.write(
        "code/acme-web/.git/worktrees/fix-login/HEAD",
        "ref: refs/heads/fix-login\n",
    );
    home.write(
        "code/acme-web/.git/worktrees/fix-login/commondir",
        "../..\n",
    );
    home.write_template(
        "code/acme-web/.git/worktrees/fix-login/gitdir",
        "{{raw:code/acme-web/.claude/worktrees/fix-login/.git}}\n",
    );
    home.write_template(
        "code/acme-web/.claude/worktrees/fix-login/.git",
        "gitdir: {{raw:code/acme-web/.git/worktrees/fix-login}}\n",
    );
    home.write(
        "code/acme-web/.claude/worktrees/fix-login/README.md",
        "# acme-web\n",
    );

    // A project Skill in the folder Codex and OpenCode read in a repo.
    home.write(
        "code/acme-web/.agents/skills/acme-lint/SKILL.md",
        &skill_md("acme-lint", "Lint acme-web the team's way."),
    );

    git_repo(home, "code/notes-cli");
    home.write("code/notes-cli/README.md", "# notes-cli\n");
    // OpenCode's project settings, committed with the repo (Shared via git).
    home.write("code/notes-cli/opencode.jsonc", NOTES_CLI_OPENCODE);
    // code/old-prototype is deliberately never created.
}

const ACME_WEB_MCP_JSON: &str = r#"{
  "mcpServers": {
    "acme-search": {
      "type": "http",
      "url": "https://search.acme.example/mcp?team=web&key=acme-fixture-secret-0003"
    }
  }
}
"#;

const ACME_WEB_CODEX_CONFIG: &str = r#"# Team Codex settings for acme-web.
[mcp_servers.acme-search]
url = "https://search.acme.example/mcp"
"#;

// OpenCode reads project settings from `opencode.json(c)` in the project and
// adds its `permissions` rules after the global ones, so the last matching
// rule wins (verified in OpenCode's source, `config/plugin/agent.ts`).
const NOTES_CLI_OPENCODE: &str = r#"{
  // Team settings for notes-cli.
  "$schema": "https://opencode.ai/config.json",
  "mcp": {
    "servers": {
      "notes-db": { "type": "local", "command": ["notes-db-mcp", "--readonly"] },
    },
  },
  "permissions": [
    { "action": "skill", "resource": "csv-wrangler", "effect": "deny" }, // not here
  ],
}
"#;

fn git_repo(home: &FakeHome, rel: &str) {
    home.write(&format!("{rel}/.git/HEAD"), "ref: refs/heads/main\n");
    home.write(
        &format!("{rel}/.git/config"),
        "[core]\n\trepositoryformatversion = 0\n\tbare = false\n",
    );
    // Git only accepts a git folder that has these.
    for folder in ["objects", "refs"] {
        let path = home.join(&format!("{rel}/.git/{folder}"));
        std::fs::create_dir_all(&path).unwrap_or_else(|e| panic!("create {path:?}: {e}"));
    }
    // What `git init` puts there from its default template.
    home.write(
        &format!("{rel}/.git/info/exclude"),
        "# git ls-files --others --exclude-from=.git/info/exclude\n\
         # Lines that start with '#' are comments.\n",
    );
}

// --- Library (`npx skills`) --------------------------------------------------

fn library(home: &FakeHome) {
    let skills = [
        ("release-notes", "Draft release notes from merged changes."),
        ("sql-formatter", "Format SQL to the team style."),
        ("legacy-deploy", "Deploy to the old servers."),
    ];
    for (name, description) in skills {
        home.write(
            &format!(".agents/skills/{name}/SKILL.md"),
            &skill_md(name, description),
        );
        // `npx skills` Links each Skill into the Harnesses that don't read the
        // Library natively, with a relative link.
        home.link_dir(
            &format!(".claude/skills/{name}"),
            LinkTarget::Relative(&format!("../../.agents/skills/{name}")),
        );
    }
    home.write(
        ".agents/skills/release-notes/templates/notes.md",
        "## What changed\n\n- \n",
    );
    home.write(".agents/.skill-lock.json", SKILL_LOCK_V3);
}

const SKILL_LOCK_V3: &str = r#"{
  "version": 3,
  "skills": {
    "release-notes": {
      "source": "acme-labs/agent-skills",
      "sourceType": "github",
      "sourceUrl": "https://github.com/acme-labs/agent-skills.git",
      "skillPath": "skills/release-notes/SKILL.md",
      "skillFolderHash": "1f0c9a3be2d4c5e6f708192a3b4c5d6e7f809112",
      "installedAt": "2026-06-02T09:14:05.120Z",
      "updatedAt": "2026-10-28T16:40:11.004Z"
    },
    "sql-formatter": {
      "source": "acme-labs/agent-skills",
      "sourceType": "github",
      "sourceUrl": "https://github.com/acme-labs/agent-skills.git",
      "skillPath": "skills/sql-formatter/SKILL.md",
      "skillFolderHash": "2a1b0c9d8e7f6a5b4c3d2e1f0a9b8c7d6e5f4a3b",
      "installedAt": "2026-06-02T09:14:05.120Z",
      "updatedAt": "2026-06-02T09:14:05.120Z"
    },
    "legacy-deploy": {
      "source": "jordan-example/deploy-skills",
      "sourceType": "github",
      "sourceUrl": "https://github.com/jordan-example/deploy-skills.git",
      "skillPath": "legacy-deploy/SKILL.md",
      "skillFolderHash": "3c2d1e0f9a8b7c6d5e4f3a2b1c0d9e8f7a6b5c4d",
      "installedAt": "2026-03-19T21:02:47.903Z",
      "updatedAt": "2026-03-19T21:02:47.903Z"
    }
  },
  "dismissed": {
    "findSkillsPrompt": true
  },
  "lastSelectedAgents": [
    "claude-code",
    "codex",
    "opencode"
  ]
}
"#;

// --- Orchestra ----------------------------------------------------------------

fn orchestra(home: &FakeHome) {
    let skills = [
        (
            "01-data-tools",
            "csv-wrangler",
            "Clean and reshape CSV files.",
        ),
        ("01-data-tools", "chart-maker", "Turn a table into a chart."),
        (
            "02-testing",
            "flaky-test-hunter",
            "Find tests that fail at random.",
        ),
    ];
    for (category, name, description) in skills {
        let stored = format!(".orchestra/skills/{category}/{name}");
        home.write(&format!("{stored}/SKILL.md"), &skill_md(name, description));
        home.write(
            &format!("{stored}/references/notes.md"),
            "Background reading.\n",
        );
        // Orchestra Links into each Harness's own folder with absolute links.
        for harness_folder in [".claude/skills", ".config/opencode/skills"] {
            home.link_dir(
                &format!("{harness_folder}/{name}"),
                LinkTarget::InHome(&stored),
            );
        }
    }
    home.write(".orchestra/.lock.json", ORCHESTRA_LOCK);
}

const ORCHESTRA_LOCK: &str = r#"{
  "version": "1.0.0",
  "installedAt": "2026-07-11T08:30:00.000Z",
  "skills": [
    { "category": "01-data-tools", "skill": "csv-wrangler", "standalone": false },
    { "category": "01-data-tools", "skill": "chart-maker", "standalone": false },
    { "category": "02-testing", "skill": "flaky-test-hunter", "standalone": false }
  ],
  "agents": ["claude", "opencode"]
}
"#;

// --- Claude Code ------------------------------------------------------------

fn claude_code(home: &FakeHome) {
    home.write(".claude/settings.json", CLAUDE_SETTINGS);
    home.write_template(".claude.json", CLAUDE_JSON);
    home.write(
        ".claude/skills/meeting-notes/SKILL.md",
        &skill_md("meeting-notes", "Summarise a meeting transcript."),
    );

    // Plugins: the install records, the known marketplaces, and the cache.
    home.write_template(".claude/plugins/installed_plugins.json", INSTALLED_PLUGINS);
    home.write_template(
        ".claude/plugins/known_marketplaces.json",
        KNOWN_MARKETPLACES,
    );
    let commit_helper = ".claude/plugins/cache/acme-tools/commit-helper/1.2.0";
    home.write(
        &format!("{commit_helper}/.claude-plugin/plugin.json"),
        &plugin_json("commit-helper", "1.2.0", "Write commit messages."),
    );
    home.write(
        &format!("{commit_helper}/skills/write-commit/SKILL.md"),
        &skill_md("write-commit", "Write a commit message for staged changes."),
    );
    // Commands (one in a subfolder, `/commit-helper:vcs:amend`), an agent
    // and a hook that runs a command before each tool call.
    home.write(
        &format!("{commit_helper}/commands/commit.md"),
        "Write a commit message.\n",
    );
    home.write(
        &format!("{commit_helper}/commands/vcs/amend.md"),
        "Amend the last commit.\n",
    );
    home.write(
        &format!("{commit_helper}/agents/reviewer.md"),
        "---\nname: reviewer\ndescription: Review a commit.\n---\n",
    );
    home.write(
        &format!("{commit_helper}/hooks/hooks.json"),
        r#"{
  "hooks": {
    "PreToolUse": [
      {
        "matcher": "Bash",
        "hooks": [
          { "type": "command", "command": "${CLAUDE_PLUGIN_ROOT}/scripts/check.sh" }
        ]
      }
    ]
  }
}
"#,
    );
    // Nested Skills, reached only through the folders its manifest lists
    // (like mattpocock-skills' `skills/engineering/tdd`).
    let eng_kit = ".claude/plugins/cache/acme-tools/eng-kit/2.0.0";
    home.write(
        &format!("{eng_kit}/.claude-plugin/plugin.json"),
        r#"{
  "name": "eng-kit",
  "version": "2.0.0",
  "description": "Engineering habits.",
  "skills": [
    "./skills/engineering/tdd",
    "./skills/engineering/code-review"
  ]
}
"#,
    );
    for (name, description) in [
        ("tdd", "Work test-first."),
        ("code-review", "Review a change."),
    ] {
        home.write(
            &format!("{eng_kit}/skills/engineering/{name}/SKILL.md"),
            &skill_md(name, description),
        );
    }
    // Installed for acme-web only (`--scope project`): turned on in its
    // shared settings.
    let release_bot = ".claude/plugins/cache/acme-tools/release-bot/0.9.0";
    home.write(
        &format!("{release_bot}/.claude-plugin/plugin.json"),
        &plugin_json("release-bot", "0.9.0", "Cut releases."),
    );
    home.write(
        &format!("{release_bot}/skills/cut-release/SKILL.md"),
        &skill_md("cut-release", "Cut a release."),
    );
    let pdf_kit = ".claude/plugins/cache/acme-tools/pdf-kit/0.3.1";
    home.write(
        &format!("{pdf_kit}/.claude-plugin/plugin.json"),
        &plugin_json("pdf-kit", "0.3.1", "Read and fill PDF forms."),
    );
    home.write(
        &format!("{pdf_kit}/.mcp.json"),
        r#"{
  "mcpServers": {
    "pdf": { "command": "npx", "args": ["-y", "pdf-kit-mcp@0.3.1"] }
  }
}
"#,
    );
    home.write(
        ".claude/plugins/marketplaces/acme-tools/.claude-plugin/marketplace.json",
        MARKETPLACE_JSON,
    );
}

fn plugin_json(name: &str, version: &str, description: &str) -> String {
    format!(
        "{{\n  \"name\": \"{name}\",\n  \"version\": \"{version}\",\n  \"description\": \"{description}\",\n  \"author\": {{ \"name\": \"Acme Tools\" }}\n}}\n"
    )
}

const INSTALLED_PLUGINS: &str = r#"{
  "version": 2,
  "plugins": {
    "commit-helper@acme-tools": [
      {
        "scope": "user",
        "installPath": "{{path:.claude/plugins/cache/acme-tools/commit-helper/1.2.0}}",
        "version": "1.2.0",
        "installedAt": "2026-08-01T10:00:00.000Z",
        "lastUpdated": "2026-10-12T10:00:00.000Z",
        "gitCommitSha": "4d3c2b1a0f9e8d7c6b5a4f3e2d1c0b9a8f7e6d5c"
      }
    ],
    "pdf-kit@acme-tools": [
      {
        "scope": "user",
        "installPath": "{{path:.claude/plugins/cache/acme-tools/pdf-kit/0.3.1}}",
        "version": "0.3.1",
        "installedAt": "2026-08-01T10:05:00.000Z",
        "lastUpdated": "2026-08-01T10:05:00.000Z",
        "gitCommitSha": "5e4d3c2b1a0f9e8d7c6b5a4f3e2d1c0b9a8f7e6d"
      }
    ],
    "eng-kit@acme-tools": [
      {
        "scope": "user",
        "installPath": "{{path:.claude/plugins/cache/acme-tools/eng-kit/2.0.0}}",
        "version": "2.0.0",
        "installedAt": "2026-09-03T08:00:00.000Z",
        "lastUpdated": "2026-09-03T08:00:00.000Z",
        "gitCommitSha": "6f5e4d3c2b1a0f9e8d7c6b5a4f3e2d1c0b9a8f7e"
      }
    ],
    "release-bot@acme-tools": [
      {
        "scope": "project",
        "projectPath": "{{path:code/acme-web}}",
        "installPath": "{{path:.claude/plugins/cache/acme-tools/release-bot/0.9.0}}",
        "version": "0.9.0",
        "installedAt": "2026-10-01T09:00:00.000Z",
        "lastUpdated": "2026-10-01T09:00:00.000Z",
        "gitCommitSha": "7a6f5e4d3c2b1a0f9e8d7c6b5a4f3e2d1c0b9a8f"
      }
    ]
  }
}
"#;

const KNOWN_MARKETPLACES: &str = r#"{
  "acme-tools": {
    "source": {
      "source": "github",
      "repo": "acme-labs/acme-tools"
    },
    "installLocation": "{{path:.claude/plugins/marketplaces/acme-tools}}",
    "lastUpdated": "2026-11-20T12:00:00.000Z"
  }
}
"#;

const MARKETPLACE_JSON: &str = r#"{
  "name": "acme-tools",
  "owner": { "name": "Acme Labs" },
  "plugins": [
    { "name": "commit-helper", "source": "./plugins/commit-helper", "description": "Write commit messages." },
    { "name": "pdf-kit", "source": "./plugins/pdf-kit", "description": "Read and fill PDF forms." },
    { "name": "eng-kit", "source": "./plugins/eng-kit", "description": "Engineering habits." },
    { "name": "release-bot", "source": "./plugins/release-bot", "description": "Cut releases." }
  ]
}
"#;

const CLAUDE_SETTINGS: &str = r#"{
  "$schema": "https://json.schemastore.org/claude-code-settings.json",
  "model": "opus",
  "permissions": {
    "allow": [
      "Bash(git status)"
    ]
  },
  "skillOverrides": {
    "legacy-deploy": "off",
    "chart-maker": "off"
  },
  "enabledPlugins": {
    "commit-helper@acme-tools": true,
    "pdf-kit@acme-tools": false,
    "eng-kit@acme-tools": true
  }
}
"#;

// User MCP Servers are `mcpServers` at the top of `~/.claude.json`; local
// ones (Just me, one project) are `projects.<folder>.mcpServers`, and the
// `/mcp` panel's per-project off switch is `projects.<folder>.disabledMcpServers`
// (https://code.claude.com/docs/en/mcp). `claudeAiMcpEverConnected` is Claude
// Code's own record of the claude.ai connectors it has connected.
const CLAUDE_JSON: &str = r#"{
  "numStartups": 42,
  "hasCompletedOnboarding": true,
  "mcpServers": {
    "weather": {
      "type": "stdio",
      "command": "npx",
      "args": ["-y", "weather-mcp@1.4.2"],
      "env": {
        "WEATHER_API_KEY": "wx-fixture-secret-0001"
      }
    },
    "docs-search": {
      "type": "http",
      "url": "https://mcp.docs-search.example/mcp",
      "headers": {
        "Authorization": "Bearer docs-fixture-secret-0002"
      }
    }
  },
  "claudeAiMcpEverConnected": ["claude.ai Calendar"],
  "projects": {
    "{{path:code/acme-web}}": {
      "allowedTools": [],
      "mcpServers": {
        "acme-db": {
          "type": "stdio",
          "command": "node",
          "args": ["scripts/db-mcp.js"],
          "env": {}
        }
      },
      "disabledMcpServers": ["docs-search"],
      "enabledMcpjsonServers": [],
      "disabledMcpjsonServers": [],
      "hasTrustDialogAccepted": true,
      "lastSessionId": "0b5c2f1e-1111-4a2b-9c3d-000000000001",
      "lastStartTime": 1780000000000
    },
    "{{path:code/acme-web/.claude/worktrees/fix-login}}": {
      "allowedTools": [],
      "mcpServers": {},
      "hasTrustDialogAccepted": true
    },
    "{{path:code/notes-cli}}": {
      "allowedTools": [],
      "mcpServers": {},
      "hasTrustDialogAccepted": true
    },
    "{{path:code/old-prototype}}": {
      "allowedTools": [],
      "mcpServers": {},
      "hasTrustDialogAccepted": false
    }
  }
}
"#;

// --- Codex ------------------------------------------------------------------

fn codex(home: &FakeHome) {
    home.write_template(".codex/config.toml", CODEX_CONFIG);
    home.write(
        ".codex/skills/commit-style/SKILL.md",
        &skill_md("commit-style", "Follow the house commit style."),
    );
    codex_plugins(home);
}

/// Codex's Plugin cache, `~/.codex/plugins/cache/<marketplace>/<plugin>/<version>`
/// (`PluginStore` in `codex-rs/core-plugins/src/store.rs`): the version is
/// the manifest's, or `local` without one. A Plugin installed from the
/// user's ChatGPT account has `.codex-remote-plugin-install.json` beside its
/// versions and no entry in `config.toml`.
fn codex_plugins(home: &FakeHome) {
    let lint_pack = ".codex/plugins/cache/acme-tools/lint-pack/1.4.0";
    home.write(
        &format!("{lint_pack}/.codex-plugin/plugin.json"),
        r#"{
  "name": "lint-pack",
  "version": "1.4.0",
  "description": "Lint fixes for Codex.",
  "skills": "./skills/"
}
"#,
    );
    home.write(
        &format!("{lint_pack}/skills/style/lint-fix/SKILL.md"),
        &skill_md("lint-fix", "Fix lint errors."),
    );
    home.write(
        &format!("{lint_pack}/.mcp.json"),
        r#"{ "mcpServers": { "eslint": { "command": "npx", "args": ["-y", "eslint-mcp@2.0.1"] } } }
"#,
    );
    home.write(
        &format!("{lint_pack}/hooks/hooks.json"),
        r#"{ "hooks": { "SessionStart": [ { "hooks": [ { "type": "command", "command": "lint-pack warm" } ] } ] } }
"#,
    );
    let notes_sync = ".codex/plugins/cache/acme-tools/notes-sync/local";
    home.write(
        &format!("{notes_sync}/.codex-plugin/plugin.json"),
        r#"{ "name": "notes-sync", "description": "Sync notes." }
"#,
    );
    let remote = ".codex/plugins/cache/openai-curated-remote/visualize";
    home.write(
        &format!("{remote}/.codex-remote-plugin-install.json"),
        r#"{ "schema_version": 1, "remote_plugin_id": "plugin_example_0001" }
"#,
    );
    home.write(
        &format!("{remote}/1.0.89/.codex-plugin/plugin.json"),
        r#"{ "name": "visualize", "version": "1.0.89", "description": "Draw charts.", "skills": "./skills/" }
"#,
    );
    home.write(
        &format!("{remote}/1.0.89/skills/chart/SKILL.md"),
        &skill_md("chart", "Draw a chart."),
    );
}

// `[[skills.config]]` with an absolute `path` to a `SKILL.md` and `enabled =
// false` is Codex's own off switch, verified against
// https://developers.openai.com/codex/config-reference and
// https://learn.chatgpt.com/docs/build-skills (November 2026).
// `[mcp_servers.<name>]` with `command`/`args`/`env` (stdio) or `url` (HTTP),
// and `enabled = false` to keep one without connecting it, verified against
// https://learn.chatgpt.com/docs/extend/mcp (November 2026).
const CODEX_CONFIG: &str = r#"# Codex settings. Edited by hand; keep the comments.
model = "gpt-5-codex"
approval_policy = "on-request"

# Projects I trust.
[projects."{{path:code/acme-web}}"]
trust_level = "trusted"

[projects."{{path:code/notes-cli}}"]
trust_level = "trusted"

# MCP Servers
[mcp_servers.weather]
command = "npx"
args = ["-y", "weather-mcp@1.4.2"] # pinned on purpose

[mcp_servers.weather.env]
WEATHER_API_KEY = "wx-fixture-secret-0001"

[mcp_servers.docs-search]
url = "https://mcp.docs-search.example/mcp"
bearer_token_env_var = "DOCS_SEARCH_TOKEN"
enabled = false # off until I get a token

# Plugins (`codex plugin add` writes these; Space in /plugins flips them).
[plugins."lint-pack@acme-tools"]
enabled = true

[plugins."notes-sync@acme-tools"]
enabled = false # too chatty

[marketplaces.acme-tools]
source_type = "git"
source = "https://github.com/acme-labs/acme-tools.git"

# Skills I keep off.
[[skills.config]]
path = "{{path:.agents/skills/legacy-deploy/SKILL.md}}"
enabled = false
"#;

// --- OpenCode ---------------------------------------------------------------

fn opencode(home: &FakeHome) {
    home.write(".config/opencode/opencode.jsonc", OPENCODE_CONFIG);
    // A Plugin OpenCode finds on its own in its `plugins` folder
    // (`packages/core/src/plugin/source-directory.ts`).
    home.write(
        ".config/opencode/plugins/notify.ts",
        "export default { id: \"acme.notify\", setup() {} }\n",
    );
    opencode_projects(home);
}

/// OpenCode's own record of the projects it was used in: the `project` table
/// of its SQLite database, `~/.local/share/opencode/opencode.db` (OpenCode
/// 2.4, checked on a real install). `worktree` is the project folder and
/// `time_updated` is in milliseconds; the row with id `global` is OpenCode's
/// stand-in for "no project".
fn opencode_projects(home: &FakeHome) {
    let db = home.join(".local/share/opencode/opencode.db");
    std::fs::create_dir_all(db.parent().expect("a parent")).expect("create the data folder");
    let conn = rusqlite::Connection::open(&db).expect("create opencode.db");
    conn.execute_batch(
        "CREATE TABLE `project` (
            `id` text PRIMARY KEY,
            `worktree` text NOT NULL,
            `vcs` text,
            `name` text,
            `icon_url` text,
            `icon_color` text,
            `time_created` integer NOT NULL,
            `time_updated` integer NOT NULL,
            `time_initialized` integer,
            `sandboxes` text NOT NULL,
            `commands` text,
            `icon_url_override` text
        );",
    )
    .expect("create the project table");
    let rows = [
        ("global", "/".to_owned(), 1_700_000_000_000_i64),
        (
            "5f0c2a9e1b3d4c6e8f7a9b0c1d2e3f4a5b6c7d8e",
            home.join("code/notes-cli").display().to_string(),
            1_790_000_000_000,
        ),
    ];
    for (id, worktree, updated) in rows {
        conn.execute(
            "INSERT INTO project (id, worktree, vcs, time_created, time_updated, sandboxes)
             VALUES (?1, ?2, 'git', ?3, ?3, '[]')",
            rusqlite::params![id, worktree, updated],
        )
        .expect("insert a project");
    }
}

// Skills are turned off with OpenCode's current permission rules: an ordered
// `permissions` list of `{ action, resource, effect }`, where the last
// matching rule wins and a Skill's resource is its folder name. Verified
// against https://opencode.ai/docs/permissions/, https://opencode.ai/docs/skills/
// and the schema at https://opencode.ai/config.json (where the older
// `permission` object is marked deprecated), for OpenCode 2.4.
// MCP Servers are in the current shape, `mcp.servers.<name>` with `disabled`
// (https://opencode.ai/docs/mcp-servers/; the schema still reads the older
// `mcp.<name>` with `enabled`, marked deprecated).
const OPENCODE_CONFIG: &str = r#"{
  // OpenCode settings.
  "$schema": "https://opencode.ai/config.json",
  "theme": "system",
  /* MCP Servers. "local" runs a command,
     "remote" talks to a URL. */
  "mcp": {
    "servers": {
      "weather": {
        "type": "local",
        "command": ["npx", "-y", "weather-mcp@1.4.2"],
        "environment": { "WEATHER_API_KEY": "wx-fixture-secret-0001" },
      },
      "docs-search": {
        "type": "remote",
        "url": "https://mcp.docs-search.example/mcp",
        "headers": { "Authorization": "Bearer docs-fixture-secret-0002" },
        "disabled": true, // not yet
      },
    },
  },
  // Plugins: npm packages (and files); "-<id>" turns one off.
  "plugins": ["opencode-wakatime@1.2.0"],
  "permissions": [
    { "action": "skill", "resource": "legacy-deploy", "effect": "deny" }, // off here too
  ],
}
"#;

// --- Shared ------------------------------------------------------------------

fn skill_md(name: &str, description: &str) -> String {
    format!("---\nname: {name}\ndescription: {description}\n---\n\n# {name}\n\n{description}\n")
}
