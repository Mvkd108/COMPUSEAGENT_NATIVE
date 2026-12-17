use std::io::{self, Write};
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, MutexGuard};

static SPEECH: Mutex<Option<Child>> = Mutex::new(None);

fn stop(speech: &mut Option<Child>) -> io::Result<()> {
    if let Some(child) = speech.as_mut() {
        if child.try_wait()?.is_none() {
            match child.kill() {
                Ok(()) => {}
                Err(error) => {
                    if child.try_wait()?.is_none() {
                        return Err(error);
                    }
                }
            }
            child.wait()?;
        }
        *speech = None;
    }
    Ok(())
}

pub fn stop_speaking() -> io::Result<()> {
    stop(&mut *lock()?)
}

fn lock() -> io::Result<MutexGuard<'static, Option<Child>>> {
    SPEECH
        .lock()
        .map_err(|_| io::Error::other("speech state unavailable"))
}

pub fn speak(text: &str) -> io::Result<()> {
    let mut speech = lock()?;
    stop(&mut speech)?;
    if text.trim().is_empty() {
        return Ok(());
    }
    let child = Command::new("/usr/bin/say")
        .args(["-f", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let child = speech.insert(child);
    let text: String = text.chars().take(4096).collect();
    let result = child
        .stdin
        .take()
        .ok_or_else(|| io::Error::other("speech input unavailable"))?
        .write_all(text.as_bytes());
    if result.is_err() {
        stop(&mut speech)?;
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "speaks through the active macOS audio session"]
    fn speech_barge_in_reaps_the_owned_process() {
        speak(&"This is a local speech test. ".repeat(100)).unwrap();
        {
            let mut speech = SPEECH.lock().unwrap();
            assert!(speech.as_mut().unwrap().try_wait().unwrap().is_none());
        }
        let start = std::time::Instant::now();
        stop_speaking().unwrap();
        println!(
            "say stop and reap ms: {:.2}",
            start.elapsed().as_secs_f64() * 1000.0
        );
        assert!(SPEECH.lock().unwrap().is_none());
    }
}
