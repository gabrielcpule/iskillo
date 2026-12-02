# Codex Skills can only be switched Everywhere (not per Project)

Codex reads `[[skills.config]]` switches only from the user's config and session flags, never from a Project's `.codex/config.toml` (`skill_config_rules_from_stack` in `codex-rs/config/src/skills_config.rs` skips the Project layer). The user config's `[projects."<path>"]` table only holds `trust_level`. So a Library or global Skill can't be turned on or off for one Project in Codex, and writing a Project-level switch would be silently ignored. This contradicts the design's "Codex: Shared via git with a notice" plan (ADR 0006 consequences). We don't offer it, because a switch that does nothing breaks trust.

## Consequences

- At Project scope, Codex cells for global/Library Skills are read-only and follow Everywhere, with the reason shown ("Codex only has one setting for this skill, used everywhere").
- Skills inside a Project's own `.agents/skills` can be switched Just me in Codex. iskillo writes a `path` rule for that Skill's `SKILL.md` in the user's `~/.codex/config.toml`, which applies to that Project only.
- Install at Project scope (#30) can't promise "Only <project> gets it" in Codex for a Library Skill. The Install dialog must say so and offer Everywhere or skipping Codex.
- Bulk and group switches (#22) skip Codex cells that can't be set per Project.
- Revisit if Codex adds Project-layer skill switches.

Found while implementing #21.
