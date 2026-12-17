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

#[derive(Default)]
pub(crate) struct VoiceBargeIn {
    heard_voice: bool,
}

impl VoiceBargeIn {
    fn onset(&mut self, rms: f32) -> bool {
        if self.heard_voice || rms < 0.015 || !rms.is_finite() {
            return false;
        }
        self.heard_voice = true;
        true
    }

    pub(crate) fn observe(&mut self, rms: f32) -> Option<io::Result<()>> {
        self.onset(rms).then(stop_speaking)
    }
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
    fn voice_onset_ignores_silence_and_fires_once() {
        let mut barge_in = VoiceBargeIn::default();
        assert!(!barge_in.onset(0.));
        assert!(!barge_in.onset(f32::NAN));
        assert!(barge_in.onset(0.02));
        assert!(!barge_in.onset(0.2));
    }

    #[test]
    #[ignore = "requires BlackHole as default input and output and a local say clip"]
    fn loopback_voice_onset_reaps_the_owned_speech_process() {
        let clip = std::env::var_os("COMPUSE_LOOPBACK_CLIP").unwrap();
        speak(&"This is a local speech test. ".repeat(100)).unwrap();
        let pid = SPEECH.lock().unwrap().as_ref().unwrap().id();
        assert!(
            Command::new("/bin/kill")
                .args(["-STOP", &pid.to_string()])
                .status()
                .unwrap()
                .success()
        );
        let mut playback = None;
        let mut detector = VoiceBargeIn::default();
        let mut elapsed = None;
        let recording = crate::mic::record(
            std::time::Duration::from_secs(3),
            || playback = Some(Command::new("/usr/bin/afplay").arg(clip).spawn().unwrap()),
            |samples, captured_at| {
                if let Some(result) = detector.observe(crate::mic::rms(samples)) {
                    result.unwrap();
                    elapsed = Some(captured_at.elapsed());
                }
            },
        );
        let _ = stop_speaking();
        assert!(playback.unwrap().wait().unwrap().success());
        recording.unwrap();
        assert!(SPEECH.lock().unwrap().is_none());
        println!(
            "First qualifying loopback block capture to say reap ms: {:.2}",
            elapsed.unwrap().as_secs_f64() * 1000.
        );
    }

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
