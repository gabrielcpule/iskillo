//! A fake of the catalogs Search and add asks: canned answers at the exact
//! addresses iskillo uses, in the shapes each catalog answers in (checked
//! against the live catalogs and their docs in December 2026; see the
//! sources in `iskillo-core/src/search/mod.rs`). Every name is invented.
//!
//! [`answers`] is what each catalog says for [`QUERY`]. The skills.sh
//! results point at the testkit's reference repositories
//! ([`FakeRepo::known_clean`](crate::github::FakeRepo::known_clean) and
//! [`FakeRepo::known_risky`](crate::github::FakeRepo::known_risky)), so a
//! result leads into a Safety Check the other fixtures can answer.

/// What the canned answers are for.
pub const QUERY: &str = "pdf";

/// skills.sh's search address for [`QUERY`].
pub const SKILLS_SH: &str = "https://skills.sh/api/search?q=pdf";
/// The official MCP Registry's search address for [`QUERY`].
pub const MCP_REGISTRY: &str =
    "https://registry.modelcontextprotocol.io/v0.1/servers?search=pdf&version=latest&limit=30";
/// Anthropic's official Claude Code marketplace, fetched when Claude Code
/// has no copy of it.
pub const CLAUDE_OFFICIAL: &str = "https://raw.githubusercontent.com/anthropics/claude-plugins-official/HEAD/.claude-plugin/marketplace.json";
/// OpenAI's curated Codex marketplace, fetched when Codex has no copy of it.
pub const CODEX_OFFICIAL: &str =
    "https://raw.githubusercontent.com/openai/plugins/HEAD/.agents/plugins/marketplace.json";

/// What skills.sh answers: `{ skills: [{ id, source, skillId, name, installs }] }`.
pub const SKILLS_SH_ANSWER: &str = r#"{
  "query": "pdf",
  "searchType": "fuzzy",
  "skills": [
    { "id": "brightline-labs/agent-skills/pdf-tools", "source": "brightline-labs/agent-skills", "skillId": "pdf-tools", "name": "pdf-tools", "installs": 18400 },
    { "id": "quickship--invalid/deploy-helper/pdf-export", "source": "quickship--invalid/deploy-helper", "skillId": "pdf-export", "name": "pdf-export", "installs": 4 }
  ],
  "count": 2
}"#;

/// What the MCP Registry answers: one server run from a package, one only
/// reachable over SSE with no repository, and one deprecated.
pub const MCP_REGISTRY_ANSWER: &str = r#"{
  "servers": [
    {
      "server": {
        "name": "io.github.acme-labs/pdf-reader",
        "title": "PDF Reader",
        "description": "Reads PDF files page by page.",
        "version": "1.2.0",
        "repository": { "url": "https://github.com/acme-labs/mcp-servers", "source": "github", "subfolder": "servers/pdf" },
        "packages": [
          { "registryType": "npm", "identifier": "@acme-labs/pdf-reader", "version": "1.2.0", "transport": { "type": "stdio" } }
        ]
      },
      "_meta": { "io.modelcontextprotocol.registry/official": { "status": "active", "isLatest": true } }
    },
    {
      "server": {
        "name": "com.pdfcloud/pdf-cloud",
        "description": "Converts documents to PDF in the cloud.",
        "version": "0.3.0",
        "remotes": [ { "type": "sse", "url": "https://mcp.pdfcloud.example/sse" } ]
      },
      "_meta": { "io.modelcontextprotocol.registry/official": { "status": "active", "isLatest": true } }
    },
    {
      "server": {
        "name": "io.github.old-labs/pdf-legacy",
        "description": "Old PDF tools.",
        "version": "0.1.0",
        "repository": { "url": "https://github.com/old-labs/pdf-legacy", "source": "github" },
        "packages": [ { "registryType": "npm", "identifier": "pdf-legacy", "version": "0.1.0", "transport": { "type": "stdio" } } ]
      },
      "_meta": { "io.modelcontextprotocol.registry/official": { "status": "deprecated", "isLatest": true } }
    }
  ],
  "metadata": { "count": 3 }
}"#;

/// Anthropic's official Claude Code marketplace: a Plugin kept in the
/// marketplace's repository, one from npm, and one that doesn't match.
pub const CLAUDE_OFFICIAL_ANSWER: &str = r#"{
  "name": "claude-plugins-official",
  "owner": { "name": "Anthropic" },
  "plugins": [
    { "name": "pdf-studio", "description": "Edit and annotate PDF files.", "category": "productivity", "source": "./plugins/pdf-studio" },
    { "name": "pdf-forms", "description": "Fill in PDF forms.", "source": { "source": "npm", "package": "@forms/pdf-forms" } },
    { "name": "commit-commands", "description": "Commit, push and open pull requests.", "source": "./plugins/commit-commands" }
  ]
}"#;

/// OpenAI's curated Codex marketplace: entries carry no description.
pub const CODEX_OFFICIAL_ANSWER: &str = r#"{
  "name": "openai-curated",
  "interface": { "displayName": "Codex official" },
  "plugins": [
    { "name": "pdf-viewer", "source": { "source": "local", "path": "./plugins/pdf-viewer" }, "policy": { "installation": "AVAILABLE" }, "category": "Productivity" },
    { "name": "gmail", "source": { "source": "local", "path": "./plugins/gmail" }, "category": "Communication" }
  ]
}"#;

/// Every catalog's canned answer for [`QUERY`].
pub fn answers() -> Vec<(&'static str, &'static str)> {
    vec![
        (SKILLS_SH, SKILLS_SH_ANSWER),
        (MCP_REGISTRY, MCP_REGISTRY_ANSWER),
        (CLAUDE_OFFICIAL, CLAUDE_OFFICIAL_ANSWER),
        (CODEX_OFFICIAL, CODEX_OFFICIAL_ANSWER),
    ]
}

/// A copy of the `acme-tools` marketplace as Codex keeps it, relative to the
/// home (`~/.codex/.tmp/marketplaces/<name>`, `marketplace_install_root` in
/// `codex-rs/core-plugins/src/installed_marketplaces.rs`); the machine
/// fixture's `config.toml` lists it under `[marketplaces.acme-tools]`.
pub const CODEX_ACME_MARKETPLACE: &str =
    ".codex/.tmp/marketplaces/acme-tools/.agents/plugins/marketplace.json";

/// What [`CODEX_ACME_MARKETPLACE`] holds.
pub const CODEX_ACME_MARKETPLACE_JSON: &str = r#"{
  "name": "acme-tools",
  "plugins": [
    { "name": "lint-pack", "source": { "source": "local", "path": "./plugins/lint-pack" }, "category": "Coding" },
    { "name": "pdf-annotate", "source": { "source": "local", "path": "./plugins/pdf-annotate" } }
  ]
}"#;

/// The manifest of `pdf-annotate` in that copy, which gives its description.
pub const CODEX_ACME_PDF_MANIFEST: &str =
    ".codex/.tmp/marketplaces/acme-tools/plugins/pdf-annotate/.codex-plugin/plugin.json";

/// What [`CODEX_ACME_PDF_MANIFEST`] holds.
pub const CODEX_ACME_PDF_MANIFEST_JSON: &str = r#"{
  "name": "pdf-annotate",
  "version": "0.2.0",
  "description": "Add notes to PDF pages."
}"#;
