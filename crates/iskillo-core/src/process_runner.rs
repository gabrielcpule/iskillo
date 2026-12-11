//! The real [`HarnessRunner`]: starts the Harness's command line as a process,
//! with no input unless the command brings some, and stops it if it runs past
//! a time limit.

use crate::{CommandOutput, HarnessCommand, HarnessRunner, RunError};
use std::io::{self, Read, Write};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

/// Runs Harness command lines as real processes, found on the `PATH`.
#[derive(Debug, Clone)]
pub struct ProcessHarnessRunner {
    timeout: Duration,
}

impl ProcessHarnessRunner {
    /// A runner that stops any command still running after `timeout`.
    pub fn new(timeout: Duration) -> Self {
        ProcessHarnessRunner { timeout }
    }
}

impl Default for ProcessHarnessRunner {
    /// Ten seconds: plenty for `--version`, short enough not to hang the app.
    fn default() -> Self {
        ProcessHarnessRunner::new(Duration::from_secs(10))
    }
}

impl HarnessRunner for ProcessHarnessRunner {
    fn run(&self, command: &HarnessCommand) -> Result<CommandOutput, RunError> {
        let deadline = Instant::now() + self.timeout;
        let mut child = spawn(command)?;
        write_in_background(child.stdin.take(), command.stdin.clone());
        let stdout = read_in_background(child.stdout.take());
        let stderr = read_in_background(child.stderr.take());

        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) if Instant::now() >= deadline => {
                    stop(&mut child);
                    return Err(RunError::TimedOut {
                        program: command.program.clone(),
                    });
                }
                Ok(None) => thread::sleep(Duration::from_millis(10)),
                Err(error) => {
                    stop(&mut child);
                    return Err(failed(command, &error));
                }
            }
        };
        // A process the command left behind can keep its output open, so
        // don't wait for the output much past the deadline either.
        let wait = deadline
            .saturating_duration_since(Instant::now())
            .max(Duration::from_millis(100));
        let collect = |output: mpsc::Receiver<String>| {
            output.recv_timeout(wait).map_err(|_| RunError::TimedOut {
                program: command.program.clone(),
            })
        };
        Ok(CommandOutput {
            exit_code: status.code(),
            stdout: collect(stdout)?,
            stderr: collect(stderr)?,
        })
    }
}

fn spawn(command: &HarnessCommand) -> Result<Child, RunError> {
    let start = |program: &str| {
        let mut process = Command::new(program);
        process
            .args(&command.args)
            .stdin(if command.stdin.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if let Some(dir) = &command.working_dir {
            process.current_dir(dir);
        }
        process.envs(command.env.iter().map(|(name, value)| (name, value)));
        process.spawn()
    };
    let spawned = match start(&command.program) {
        // On Windows, npm installs command lines as `claude.cmd`, which
        // `Command` doesn't find by the bare name.
        Err(error) if cfg!(windows) && error.kind() == io::ErrorKind::NotFound => {
            start(&format!("{}.cmd", command.program))
        }
        other => other,
    };
    spawned.map_err(|error| match error.kind() {
        io::ErrorKind::NotFound => RunError::NotFound {
            program: command.program.clone(),
        },
        _ => failed(command, &error),
    })
}

/// Writes `text` to the process's input on its own thread, then closes it, so
/// a process that doesn't read its input can't block the runner.
fn write_in_background(pipe: Option<impl Write + Send + 'static>, text: Option<String>) {
    if let (Some(mut pipe), Some(text)) = (pipe, text) {
        thread::spawn(move || {
            // A process that exits without reading just ends the input early.
            let _ = pipe.write_all(text.as_bytes());
        });
    }
}

/// Reads a pipe to its end on its own thread; the text arrives on the channel.
fn read_in_background(pipe: Option<impl Read + Send + 'static>) -> mpsc::Receiver<String> {
    let (send, receive) = mpsc::channel();
    thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut pipe) = pipe {
            // A broken pipe just ends the output early.
            let _ = pipe.read_to_end(&mut bytes);
        }
        let _ = send.send(String::from_utf8_lossy(&bytes).into_owned());
    });
    receive
}

fn stop(child: &mut Child) {
    // It may have just exited on its own; either way, reap it.
    let _ = child.kill();
    let _ = child.wait();
}

fn failed(command: &HarnessCommand, error: &io::Error) -> RunError {
    RunError::Failed {
        program: command.program.clone(),
        reason: error.to_string(),
    }
}
