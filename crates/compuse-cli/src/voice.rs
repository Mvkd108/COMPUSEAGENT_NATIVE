#[cfg(windows)]
use std::time::Duration;

use crate::args::Arguments;

#[cfg(windows)]
const FIREWORKS_AUDIO_URL: &str =
    "https://audio-turbo.us-virginia-1.direct.fireworks.ai/v1/audio/transcriptions";

#[cfg(windows)]
pub fn transcribe_wav_fireworks(wav_bytes: &[u8]) -> Result<String, String> {
    let key = crate::config::stored_key("FIREWORKS_API_KEY")
        .ok_or("set FIREWORKS_API_KEY for Fireworks Whisper voice transcription")?;
    let boundary = "----CompuseAudioBoundary7MA4YWxkTrZu0gW";
    let mut body = Vec::with_capacity(wav_bytes.len() + 512);
    body.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"model\"\r\n\r\nwhisper-v3-turbo\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"voice.wav\"\r\nContent-Type: audio/wav\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(wav_bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());

    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(30)))
        .http_status_as_error(false)
        .build()
        .into();
    let mut resp = agent
        .post(FIREWORKS_AUDIO_URL)
        .header("authorization", format!("Bearer {key}"))
        .header(
            "content-type",
            format!("multipart/form-data; boundary={boundary}"),
        )
        .send(body.as_slice())
        .map_err(|error| format!("voice transcription request failed: {error}"))?;
    let status = resp.status().as_u16();
    let text = resp
        .body_mut()
        .read_to_string()
        .map_err(|error| format!("could not read transcription response: {error}"))?;
    if status != 200 {
        return Err(format!("Fireworks Whisper returned HTTP {status}: {text}"));
    }
    let parsed: serde_json::Value =
        serde_json::from_str(&text).map_err(|error| format!("invalid Whisper JSON: {error}"))?;
    let transcript = parsed
        .get("text")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("")
        .trim()
        .to_owned();
    if transcript.is_empty() {
        return Err("no speech detected".to_owned());
    }
    Ok(transcript)
}

#[cfg(windows)]
pub fn run_voice(arguments: &Arguments) -> Result<(), String> {
    let seconds = arguments.number("seconds")?.unwrap_or(8).clamp(1, 15);
    eprintln!("Listening (auto-stops on silence, max {seconds} s)...");
    let pill = compuse_windows::pill::StatusPill::show("Compuse: Listening...").ok();
    let wav = compuse_windows::voice::record_wav(seconds * 1000)
        .map_err(|error| format!("microphone capture failed: {error}"))?;
    if let Some(p) = &pill {
        p.set_text("Compuse: Transcribing...");
    }
    let transcript = transcribe_wav_fireworks(&wav)?;
    if let Some(p) = pill {
        p.close();
    }
    println!("Heard: {transcript}");
    if arguments.value("dry-run").is_some() {
        return Ok(());
    }
    let active_app = compuse_windows::desktop::list_windows()
        .into_iter()
        .find(|win| win.is_foreground && !win.image_name.eq_ignore_ascii_case("compuse.exe"))
        .map(|win| win.image_name);
    compuse_windows::tts::speak_async(&format!("On it. {transcript}"));
    crate::watch::dispatch_hud_input(&transcript, active_app);
    Ok(())
}

#[cfg(not(windows))]
pub fn run_voice(_arguments: &Arguments) -> Result<(), String> {
    Err("compuse voice is currently supported on Windows".to_owned())
}
