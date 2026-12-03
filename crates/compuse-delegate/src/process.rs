use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, ExitStatus, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

pub const MAX_OUTPUT_BYTES: u64 = 16 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Output {
    pub stdout: Vec<u8>,
    pub success: Option<bool>,
    pub timed_out: bool,
}

pub fn run(
    program: &Path,
    arguments: &[String],
    workspace: &Path,
    stdin_text: &str,
    timeout: Duration,
) -> Result<Output, String> {
    if !workspace.is_dir() {
        return Err("the job folder does not exist".to_owned());
    }
    let resolved = if program.is_relative() && program.components().count() > 1 {
        std::env::current_dir()
            .map_err(|error| format!("no current directory: {}", error.kind()))?
            .join(program)
    } else {
        program.to_path_buf()
    };
    let mut child = Command::new(&resolved)
        .args(arguments)
        .current_dir(workspace)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("could not start {}: {}", program.display(), error.kind()))?;
    let stdout = child.stdout.take().ok_or("no stdout")?;
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let mut buffer = Vec::new();
        let _ = stdout.take(MAX_OUTPUT_BYTES).read_to_end(&mut buffer);
        let _ = sender.send(buffer);
    });
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(stdin_text.as_bytes());
    }
    let deadline = Instant::now() + timeout;
    let status: Option<ExitStatus> = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
            Ok(None) => thread::sleep(Duration::from_millis(50)),
            Err(error) => return Err(format!("could not wait: {}", error.kind())),
        }
    };
    let stdout = receiver
        .recv_timeout(Duration::from_secs(5))
        .unwrap_or_default();
    Ok(Output {
        stdout,
        success: status.map(|status| status.success()),
        timed_out: status.is_none(),
    })
}
