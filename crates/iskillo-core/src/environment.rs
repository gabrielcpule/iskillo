use crate::stand_in::{CannedExplainRunner, CannedSources, FixedClock, ScriptedHarnessRunner};
use crate::{
    Clock, Error, ExplainRunner, HarnessExplainRunner, HarnessRunner, HttpSources,
    ProcessHarnessRunner, SourceClient, SystemClock,
};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Everything the core needs from the world outside the process.
///
/// Fields are public so tests can swap one dependency and keep the rest:
/// `Environment { sources: Box::new(my_sources), ..Environment::stand_in(home) }`.
pub struct Environment {
    /// The user's home folder. Every Harness path is resolved from it.
    pub home: PathBuf,
    /// Which OS's paths and link rules apply.
    pub platform: Platform,
    /// Fetches from Sources on the network (catalogs, GitHub).
    pub sources: Box<dyn SourceClient>,
    /// Runs Harness command lines, such as `claude plugin`.
    pub harness_runner: Box<dyn HarnessRunner>,
    /// Asks the user's own Harness to explain an Item (Explain this).
    pub explain_runner: Box<dyn ExplainRunner>,
    /// What time it is, for ages such as "created 3 weeks ago".
    pub clock: Box<dyn Clock>,
    /// `$XDG_STATE_HOME`, when set. `npx skills` keeps its lock file there
    /// (`skills/.skill-lock.json`) instead of in `~/.agents`.
    pub xdg_state_home: Option<PathBuf>,
    /// `$XDG_DATA_HOME`, when set. OpenCode keeps its database, which records
    /// the projects it was used in, in `opencode/` there (in
    /// `~/.local/share/opencode` otherwise).
    pub xdg_data_home: Option<PathBuf>,
    /// `$CODEX_HOME`, when set: the folder Codex keeps everything it keeps
    /// in `~/.codex` otherwise (`config.toml`, `skills`, its Plugin cache,
    /// `hooks.json`, `AGENTS.md`). Read once by
    /// [`Environment::for_this_machine`] the way Codex reads it (see
    /// `codex_home_from`); every Codex path iskillo reads or writes is
    /// under it.
    pub codex_home: Option<PathBuf>,
    /// `$XDG_CONFIG_HOME`, when set: OpenCode keeps its settings folder,
    /// `~/.config/opencode` otherwise, in `opencode/` there, on every OS
    /// (see `xdg_config_home_from`). Nothing else iskillo reads moves with
    /// it.
    pub xdg_config_home: Option<PathBuf>,
    /// Claude Code's system folder, where an organization puts
    /// `managed-mcp.json` and `managed-settings.json`
    /// (<https://code.claude.com/docs/en/managed-mcp>): `/etc/claude-code` on
    /// Linux, `/Library/Application Support/ClaudeCode` on macOS,
    /// `C:\Program Files\ClaudeCode` on Windows. Only read.
    pub claude_code_system: PathBuf,
    /// iskillo's own data folder (ADR 0004): backups, the Activity log and
    /// settings.
    /// Nothing a Harness needs to run is kept here.
    pub data_dir: PathBuf,
    /// The folders programs are looked for in (the `PATH`), to recognise a
    /// Bundle's program: only whether a file of that name exists is checked;
    /// nothing found there is ever read or run. `~/.local/bin` and
    /// `~/.cargo/bin` are always looked in as well.
    pub program_folders: Vec<PathBuf>,
    /// How long a change waits for another iskillo process (another window,
    /// or the CLI) to finish its own change in the data folder before it's
    /// refused as [`WriteError::Busy`](crate::WriteError::Busy).
    pub busy_wait: Duration,
    /// How long a search waits for the catalogs before it reports the ones
    /// that haven't answered as not answering in time.
    pub search_wait: Duration,
}

/// [`Environment::busy_wait`] unless a test changes it: long enough for any
/// other change to finish, short enough not to feel stuck.
pub(crate) const BUSY_WAIT: Duration = Duration::from_secs(5);
/// How long a search waits for the catalogs (see [`Environment::search_wait`]).
pub(crate) const SEARCH_WAIT: Duration = Duration::from_secs(12);

impl Environment {
    /// An environment over `home` on the current platform, with stand-ins that
    /// never leave the process: no Source answers, no Harness command line is
    /// installed, Explain this is unavailable, and the clock is stopped at
    /// [`stand_in::NOW`](crate::stand_in::NOW), and `$XDG_STATE_HOME`,
    /// `$XDG_DATA_HOME`, `$CODEX_HOME` and `$XDG_CONFIG_HOME` are unset, so
    /// Codex and OpenCode keep their folders in `home`.
    /// iskillo's data folder is where this platform keeps it, inside `home`.
    /// Swap fields to script them.
    pub fn stand_in(home: impl AsRef<Path>) -> Environment {
        let platform = Platform::current();
        Environment {
            home: home.as_ref().to_path_buf(),
            data_dir: data_dir_in(home.as_ref(), platform, None),
            platform,
            sources: Box::new(CannedSources::new()),
            harness_runner: Box::new(ScriptedHarnessRunner::new()),
            explain_runner: Box::new(CannedExplainRunner::unavailable()),
            clock: Box::new(FixedClock::at(crate::stand_in::NOW)),
            xdg_state_home: None,
            xdg_data_home: None,
            codex_home: None,
            xdg_config_home: None,
            // Inside the fake home, so tests never read the real system folder.
            claude_code_system: home.as_ref().join("etc").join("claude-code"),
            // No real `PATH`: tests name their program folders.
            program_folders: Vec::new(),
            busy_wait: BUSY_WAIT,
            search_wait: SEARCH_WAIT,
        }
    }
}

impl Environment {
    /// The real environment: the user's home folder, the current platform,
    /// Sources over HTTPS, Harness command lines run as processes (with a
    /// time limit), Explain this through the Harness's own command line
    /// (read-only, no tools) and the computer's clock.
    pub fn for_this_machine() -> Result<Environment, Error> {
        // Not deprecated in practice since Rust 1.85, which fixed it on
        // Windows; the allow keeps older toolchains quiet.
        #[allow(deprecated)]
        let home = std::env::home_dir().ok_or_else(|| Error::HomeNotFound(PathBuf::new()))?;
        let platform = Platform::current();
        let os_data_home = match platform {
            Platform::Linux => std::env::var_os("XDG_DATA_HOME"),
            Platform::Windows => std::env::var_os("APPDATA"),
            Platform::MacOs => None,
        }
        .filter(|value| !value.is_empty())
        .map(PathBuf::from);
        Ok(Environment {
            data_dir: data_dir_in(&home, platform, os_data_home.as_deref()),
            home,
            platform,
            sources: Box::new(HttpSources::new()),
            harness_runner: Box::new(ProcessHarnessRunner::default()),
            explain_runner: Box::new(HarnessExplainRunner::for_this_machine()),
            clock: Box::new(SystemClock),
            xdg_state_home: std::env::var_os("XDG_STATE_HOME")
                .filter(|value| !value.is_empty())
                .map(PathBuf::from),
            xdg_data_home: std::env::var_os("XDG_DATA_HOME")
                .filter(|value| !value.is_empty())
                .map(PathBuf::from),
            codex_home: codex_home_from(std::env::var_os("CODEX_HOME")),
            xdg_config_home: xdg_config_home_from(std::env::var_os("XDG_CONFIG_HOME")),
            claude_code_system: claude_code_system(platform),
            program_folders: program_folders(platform),
            busy_wait: BUSY_WAIT,
            search_wait: SEARCH_WAIT,
        })
    }
}

/// Where `$CODEX_HOME` (`value`) puts Codex's folder, as Codex reads it
/// (`find_codex_home` in openai/codex `codex-rs/utils/home-dir/src/lib.rs`,
/// 114057a): an empty value counts as unset, and so does one that isn't
/// UTF-8 (Codex reads it with `std::env::var(..).ok()`); a set value must be an
/// existing folder, which Codex canonicalizes (following links, and
/// resolving a relative value against its working folder). When it isn't
/// one, Codex refuses to start ("CODEX_HOME points to ..., but that path
/// does not exist") rather than fall back to `~/.codex`, so iskillo keeps
/// the value too, made absolute: it finds nothing of Codex's there, and
/// never makes that folder (see `Iskillo::apply`).
pub(crate) fn codex_home_from(value: Option<OsString>) -> Option<PathBuf> {
    let value = PathBuf::from(value.filter(|value| !value.is_empty() && value.to_str().is_some())?);
    match dunce::canonicalize(&value) {
        Ok(real) if real.is_dir() => Some(real),
        _ => Some(std::path::absolute(&value).unwrap_or(value)),
    }
}

/// Where `$XDG_CONFIG_HOME` (`value`) puts the config folders, as OpenCode
/// reads it (sst/opencode cc6477a, `packages/util/src/global-roots.ts` and
/// `packages/cli-rs/crates/local/src/paths.rs`): an empty value counts as
/// unset; any other is used as it is (`paths.rs` reads it with `var_os`, so
/// a value that isn't UTF-8 too), on every OS, existing or not
/// (OpenCode makes its folder there when it starts), and a relative one
/// against the working folder, so iskillo makes it absolute.
pub(crate) fn xdg_config_home_from(value: Option<OsString>) -> Option<PathBuf> {
    let value = PathBuf::from(value.filter(|value| !value.is_empty())?);
    Some(std::path::absolute(&value).unwrap_or(value))
}

/// The folders in `PATH`, plus, on macOS, Homebrew's: an app started from
/// the Dock gets a short `PATH` without them.
fn program_folders(platform: Platform) -> Vec<PathBuf> {
    let mut folders: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|path| std::env::split_paths(&path).collect())
        .unwrap_or_default();
    if platform == Platform::MacOs {
        for brew in ["/opt/homebrew/bin", "/usr/local/bin"] {
            let brew = PathBuf::from(brew);
            if !folders.contains(&brew) {
                folders.push(brew);
            }
        }
    }
    folders.retain(|folder| folder.is_absolute());
    folders
}

/// iskillo's data folder on `platform`: an `iskillo` folder in the OS's
/// per-user app-data folder. `os_data_home` is that folder when the OS names
/// it (`$XDG_DATA_HOME` on Linux, `%APPDATA%` on Windows); otherwise the
/// default inside `home` is used:
///
/// - Linux: `~/.local/share/iskillo`
/// - macOS: `~/Library/Application Support/iskillo`
/// - Windows: `~\AppData\Roaming\iskillo`
///
/// The desktop app and the `iskillo` CLI share it, so either can undo what
/// the other did.
pub fn data_dir_in(home: &Path, platform: Platform, os_data_home: Option<&Path>) -> PathBuf {
    let base = match (os_data_home, platform) {
        (Some(base), Platform::Linux | Platform::Windows) => base.to_path_buf(),
        (_, Platform::Linux) => home.join(".local").join("share"),
        (_, Platform::MacOs) => home.join("Library").join("Application Support"),
        (_, Platform::Windows) => home.join("AppData").join("Roaming"),
    };
    base.join("iskillo")
}

/// Claude Code's system folder on `platform`.
fn claude_code_system(platform: Platform) -> PathBuf {
    PathBuf::from(match platform {
        Platform::Linux => "/etc/claude-code",
        Platform::MacOs => "/Library/Application Support/ClaudeCode",
        Platform::Windows => r"C:\Program Files\ClaudeCode",
    })
}

/// The desktop OSes iskillo runs on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Platform {
    Linux,
    MacOs,
    Windows,
}

impl Platform {
    /// The platform this build runs on.
    pub fn current() -> Platform {
        if cfg!(target_os = "windows") {
            Platform::Windows
        } else if cfg!(target_os = "macos") {
            Platform::MacOs
        } else {
            Platform::Linux
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{codex_home_from, xdg_config_home_from};
    use std::ffi::OsString;
    use std::path::Path;

    fn value(path: &Path) -> Option<OsString> {
        Some(path.as_os_str().to_owned())
    }

    #[test]
    fn an_empty_or_missing_variable_is_unset() {
        assert_eq!(codex_home_from(None), None);
        assert_eq!(codex_home_from(Some(OsString::new())), None);
        assert_eq!(xdg_config_home_from(None), None);
        assert_eq!(xdg_config_home_from(Some(OsString::new())), None);
    }

    /// Codex reads `CODEX_HOME` with `std::env::var(..).ok()`, so a value
    /// that isn't UTF-8 counts as unset and it uses `~/.codex`. OpenCode's
    /// own Rust paths read `XDG_CONFIG_HOME` with `var_os`, bytes and all.
    #[cfg(unix)]
    #[test]
    fn a_codex_home_that_is_not_utf8_is_unset_as_codex_reads_it() {
        use std::os::unix::ffi::OsStringExt;
        // The folder isn't made: macOS refuses a name that isn't UTF-8, and
        // `codex_home_from` would return a missing folder as it is, so `None`
        // shows the value itself was refused.
        let folder = tempfile::tempdir().unwrap();
        let mut bytes = folder.path().as_os_str().to_owned().into_vec();
        bytes.extend_from_slice(b"/\xff");
        let not_utf8 = OsString::from_vec(bytes);

        assert_eq!(codex_home_from(Some(not_utf8.clone())), None);
        assert_eq!(
            xdg_config_home_from(Some(not_utf8.clone())),
            Some(not_utf8.into())
        );
    }

    #[test]
    fn codex_home_is_the_real_folder_when_it_is_one() {
        let dir = tempfile::tempdir().unwrap();
        let real = dunce::canonicalize(dir.path()).unwrap();
        std::fs::create_dir(real.join("codex")).unwrap();

        let dotted = real.join("codex").join("..").join("codex");

        assert_eq!(codex_home_from(value(&dotted)), Some(real.join("codex")));
    }

    #[cfg(unix)]
    #[test]
    fn codex_home_through_a_link_is_where_the_link_leads_as_codex_reads_it() {
        let dir = tempfile::tempdir().unwrap();
        let real = dunce::canonicalize(dir.path()).unwrap();
        std::fs::create_dir(real.join("dotfiles")).unwrap();
        std::os::unix::fs::symlink(real.join("dotfiles"), real.join("link")).unwrap();

        assert_eq!(
            codex_home_from(value(&real.join("link"))),
            Some(real.join("dotfiles"))
        );
    }

    #[test]
    fn a_codex_home_that_is_not_a_folder_is_kept_as_named_and_never_made() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("missing");
        std::fs::write(dir.path().join("a-file"), "").unwrap();

        assert_eq!(codex_home_from(value(&missing)), Some(missing.clone()));
        assert_eq!(
            codex_home_from(value(&dir.path().join("a-file"))),
            Some(dir.path().join("a-file"))
        );
        assert!(!missing.exists());
    }

    #[test]
    fn relative_values_are_made_absolute() {
        let here = std::env::current_dir().unwrap();

        assert_eq!(
            xdg_config_home_from(Some("conf".into())),
            Some(here.join("conf"))
        );
        assert_eq!(
            codex_home_from(Some("no-such-codex-home".into())),
            Some(here.join("no-such-codex-home"))
        );
    }

    #[test]
    fn xdg_config_home_is_used_as_it_is_existing_or_not() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("not-yet");

        assert_eq!(xdg_config_home_from(value(&config)), Some(config));
    }
}
