use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

fn private_audio_temp_path(prefix: &str) -> io::Result<PathBuf> {
    let base = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .unwrap_or_else(std::env::temp_dir);
    let dir = base.join("compuse-audio");
    fs::create_dir_all(&dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&dir, fs::Permissions::from_mode(0o700));
    }
    let seq = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let path = dir.join(format!("{prefix}_{}_{}.wav", std::process::id(), seq));
    let mut opts = OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let _ = opts.open(&path)?;
    Ok(path)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AudioCapabilities {
    pub tts_engine: Option<&'static str>,
    pub stt_engine: Option<&'static str>,
    pub recorder: Option<&'static str>,
}

fn command_exists(name: &str) -> bool {
    Command::new("which")
        .arg(name)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

pub fn detect_tts_engine() -> Option<&'static str> {
    ["spd-say", "espeak-ng", "espeak"]
        .into_iter()
        .find(|candidate| command_exists(candidate))
}

pub fn detect_stt_engine() -> Option<&'static str> {
    ["whisper-cli", "whisper"]
        .into_iter()
        .find(|candidate| command_exists(candidate))
}

pub fn detect_recorder() -> Option<&'static str> {
    ["parecord", "arecord"]
        .into_iter()
        .find(|candidate| command_exists(candidate))
}

pub fn audio_capabilities() -> AudioCapabilities {
    AudioCapabilities {
        tts_engine: detect_tts_engine(),
        stt_engine: detect_stt_engine(),
        recorder: detect_recorder(),
    }
}

pub fn speak_async(text: &str) {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return;
    }
    let Some(engine) = detect_tts_engine() else {
        return;
    };
    let owned = trimmed.to_owned();
    let _ = std::thread::Builder::new()
        .name("compuse-linux-tts".to_owned())
        .spawn(move || {
            let _ = Command::new(engine)
                .arg(&owned)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        });
}

pub fn stop_speaking() {
    if command_exists("spd-say") {
        let _ = Command::new("spd-say")
            .arg("-C")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    for proc_name in ["espeak-ng", "espeak"] {
        let _ = Command::new("pkill")
            .args(["-x", proc_name])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}

pub fn record_wav(seconds: u64) -> io::Result<Vec<u8>> {
    let secs = seconds.clamp(1, 15);
    let tmp_wav = private_audio_temp_path("compuse_rec")?;
    let recorder = detect_recorder().ok_or_else(|| {
        let _ = fs::remove_file(&tmp_wav);
        io::Error::new(
            io::ErrorKind::NotFound,
            "no Linux audio recorder found (install pulseaudio-utils for parecord or alsa-utils for arecord)",
        )
    })?;
    let status = if recorder == "arecord" {
        Command::new("arecord")
            .args([
                "-q",
                "-f",
                "S16_LE",
                "-r",
                "16000",
                "-c",
                "1",
                "-d",
                &secs.to_string(),
            ])
            .arg(&tmp_wav)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()?
    } else {
        Command::new("timeout")
            .args([
                &secs.to_string(),
                "parecord",
                "--file-format=wav",
                "--rate=16000",
                "--channels=1",
            ])
            .arg(&tmp_wav)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()?
    };
    let bytes = fs::read(&tmp_wav);
    let _ = fs::remove_file(&tmp_wav);
    if !status.success() && bytes.as_ref().map_or(true, Vec::is_empty) {
        return Err(io::Error::other(format!(
            "{recorder} failed to capture audio"
        )));
    }
    bytes
}

pub fn transcribe_wav_offline(wav_bytes: &[u8]) -> Result<String, String> {
    if wav_bytes.len() < 44 {
        return Err("audio buffer is too short to be a valid WAV file".to_owned());
    }
    let model_path = std::env::var("COMPUSE_WHISPER_MODEL")
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            "set COMPUSE_WHISPER_MODEL to a local ggml whisper model path for offline Linux STT"
                .to_owned()
        })?;
    let engine = detect_stt_engine()
        .ok_or_else(|| "whisper-cli not found in PATH for offline Linux STT".to_owned())?;
    let tmp_wav = private_audio_temp_path("compuse_stt")
        .map_err(|error| format!("could not create private temporary audio file: {error}"))?;
    {
        let mut file = OpenOptions::new()
            .write(true)
            .truncate(true)
            .open(&tmp_wav)
            .map_err(|error| format!("could not open private temporary audio file: {error}"))?;
        file.write_all(wav_bytes)
            .map_err(|error| format!("could not write temporary audio file: {error}"))?;
    }
    let output = Command::new(engine)
        .args(["-m", &model_path, "-f"])
        .arg(&tmp_wav)
        .args(["--no-timestamps", "-nt"])
        .stdin(Stdio::null())
        .output();
    let _ = fs::remove_file(&tmp_wav);
    let out = output.map_err(|error| format!("{engine} execution failed: {error}"))?;
    if !out.status.success() {
        return Err(format!(
            "{engine} exited with status {}",
            out.status.code().unwrap_or(-1)
        ));
    }
    let transcript = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    if transcript.is_empty() {
        return Err("no speech detected offline".to_owned());
    }
    Ok(transcript)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transcribe_rejects_short_wav() {
        let err = transcribe_wav_offline(&[0u8; 10]).unwrap_err();
        assert!(err.contains("too short"));
    }

    #[test]
    fn capabilities_probe_does_not_panic() {
        let _caps = audio_capabilities();
    }
}
