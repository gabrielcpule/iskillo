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
        }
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
