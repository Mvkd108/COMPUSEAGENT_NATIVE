use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, ChildStdin, Command, Stdio as Pipe};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::McpError;

pub const MAX_MESSAGE_BYTES: u64 = 8 * 1024 * 1024;

pub trait Transport {
    fn send(&mut self, message: &Value) -> Result<(), McpError>;
    fn receive(&mut self, timeout: Duration) -> Result<Value, McpError>;
}

pub struct Stdio {
    child: Child,
    stdin: Option<ChildStdin>,
    lines: Receiver<Result<Value, McpError>>,
}

impl Stdio {
    pub fn spawn(command: &mut Command) -> Result<Self, McpError> {
        let mut child = command
            .stdin(Pipe::piped())
            .stdout(Pipe::piped())
            .stderr(Pipe::null())
            .spawn()
            .map_err(|error| McpError::Io(error.kind().to_string()))?;
        let stdin = child.stdin.take();
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| McpError::Io("no stdout".to_owned()))?;
        let (sender, lines) = mpsc::channel();
        thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            loop {
                let message = read_message(&mut reader);
                let stop = matches!(
                    message,
                    Err(McpError::Closed | McpError::TooLarge | McpError::Io(_))
                );
                if sender.send(message).is_err() || stop {
                    return;
                }
            }
        });
        Ok(Self {
            child,
            stdin,
            lines,
        })
    }
}

fn read_message(reader: &mut impl BufRead) -> Result<Value, McpError> {
    loop {
        let mut line = Vec::new();
        let read = reader
            .by_ref()
            .take(MAX_MESSAGE_BYTES + 1)
            .read_until(b'\n', &mut line)
            .map_err(|error| McpError::Io(error.kind().to_string()))?;
        if read == 0 {
            return Err(McpError::Closed);
        }
        if u64::try_from(line.len()).unwrap_or(u64::MAX) > MAX_MESSAGE_BYTES {
            return Err(McpError::TooLarge);
        }
        if line.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        return serde_json::from_slice(&line)
            .map_err(|_| McpError::Protocol("a line on stdout was not JSON".to_owned()));
    }
}

impl Transport for Stdio {
    fn send(&mut self, message: &Value) -> Result<(), McpError> {
        let stdin = self.stdin.as_mut().ok_or(McpError::Closed)?;
        let mut line =
            serde_json::to_vec(message).map_err(|error| McpError::Protocol(error.to_string()))?;
        line.push(b'\n');
        stdin
            .write_all(&line)
            .and_then(|()| stdin.flush())
            .map_err(|_| McpError::Closed)
    }

    fn receive(&mut self, timeout: Duration) -> Result<Value, McpError> {
        match self.lines.recv_timeout(timeout) {
            Ok(message) => message,
            Err(RecvTimeoutError::Timeout) => Err(McpError::Timeout),
            Err(RecvTimeoutError::Disconnected) => Err(McpError::Closed),
        }
    }
}

impl Drop for Stdio {
    fn drop(&mut self) {
        drop(self.stdin.take());
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline {
            if matches!(self.child.try_wait(), Ok(Some(_))) {
                return;
            }
            thread::sleep(Duration::from_millis(20));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
