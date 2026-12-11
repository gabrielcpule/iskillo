use std::ffi::OsString;
use std::path::PathBuf;

/// Runs a Harness's own command line, such as `claude plugin install`.
pub trait HarnessRunner: Send + Sync {
    fn run(&self, command: &HarnessCommand) -> Result<CommandOutput, RunError>;
}

/// One Harness command line to run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HarnessCommand {
    /// The program, such as `claude`.
    pub program: String,
    pub args: Vec<String>,
    /// The folder to run it in; the runner's own folder when `None`.
    pub working_dir: Option<PathBuf>,
    /// Text to send on its standard input; it gets no input when `None`.
    pub stdin: Option<String>,
    /// Variables set for it, over the ones it inherits from iskillo.
    pub env: Vec<(String, OsString)>,
}

impl HarnessCommand {
    pub fn new(
        program: impl Into<String>,
        args: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        HarnessCommand {
            program: program.into(),
            args: args.into_iter().map(Into::into).collect(),
            working_dir: None,
            stdin: None,
            env: Vec::new(),
        }
    }

    /// Runs it in `dir`.
    pub fn in_dir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.working_dir = Some(dir.into());
        self
    }

    /// Sets the variable `name` to `value` for it.
    pub fn with_env(mut self, name: impl Into<String>, value: impl Into<OsString>) -> Self {
        self.env.push((name.into(), value.into()));
        self
    }

    /// Sends `text` on its standard input, then closes it.
    pub fn with_stdin(mut self, text: impl Into<String>) -> Self {
        self.stdin = Some(text.into());
        self
    }
}

/// What a finished command printed and how it exited.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandOutput {
    /// `None` when the process was ended by a signal.
    pub exit_code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RunError {
    #[error("{program} isn't installed")]
    NotFound { program: String },
    #[error("{program} took too long and was stopped")]
    TimedOut { program: String },
    #[error("{program} couldn't run: {reason}")]
    Failed { program: String, reason: String },
}
