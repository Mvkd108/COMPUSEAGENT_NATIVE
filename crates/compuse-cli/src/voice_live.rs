use std::io;
use std::net::{TcpStream, ToSocketAddrs};
use std::time::{Duration, Instant};

use base64::{Engine, engine::general_purpose::STANDARD};
use compuse_windows::voice::{VadConfig, VadTracker, rms_pcm16};
use compuse_windows::voice_stream::{Microphone, SAMPLE_RATE, Speaker};
use serde_json::{Value, json};
use tungstenite::client::IntoClientRequest;
use tungstenite::protocol::WebSocketConfig;
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Message, WebSocket};

use crate::args::Arguments;

const HOST: &str = "api.openai.com";
const URL: &str = "wss://api.openai.com/v1/realtime?model=gpt-realtime-2.1";
type Socket = WebSocket<MaybeTlsStream<TcpStream>>;

fn connect(key: &str) -> Result<Socket, String> {
    let mut request = URL.into_client_request().map_err(network_error)?;
    request.headers_mut().insert(
        "authorization",
        format!("Bearer {key}")
            .parse()
            .map_err(|_| "invalid OpenAI key")?,
    );
    let addresses = (HOST, 443).to_socket_addrs().map_err(network_error)?;
    let tcp = addresses
        .filter_map(|addr| TcpStream::connect_timeout(&addr, Duration::from_secs(4)).ok())
        .next()
        .ok_or("could not connect to OpenAI Realtime")?;
    tcp.set_read_timeout(Some(Duration::from_secs(5)))
        .map_err(network_error)?;
    tcp.set_write_timeout(Some(Duration::from_secs(2)))
        .map_err(network_error)?;
    let config = WebSocketConfig::default()
        .max_message_size(Some(1024 * 1024))
        .max_frame_size(Some(1024 * 1024));
    let (mut socket, _) = tungstenite::client_tls_with_config(request, tcp, Some(config), None)
        .map_err(|_| "OpenAI Realtime TLS or WebSocket handshake failed")?;
    let MaybeTlsStream::Rustls(tls) = socket.get_mut() else {
        return Err("OpenAI Realtime requires TLS".to_owned());
    };
    tls.sock
        .set_read_timeout(Some(Duration::from_millis(10)))
        .map_err(network_error)?;
    Ok(socket)
}

fn network_error(error: impl std::fmt::Display) -> String {
    format!("Realtime connection failed: {error}")
}

fn session_update() -> Value {
    json!({
        "type": "session.update",
        "session": {
            "type": "realtime",
            "output_modalities": ["audio"],
            "instructions": "Briefly acknowledge what you heard. You cannot take actions or confirm that any action happened. Never request passwords or payment card details.",
            "tools": [],
            "audio": {
                "input": {
                    "format": {"type": "audio/pcm", "rate": SAMPLE_RATE},
                    "transcription": {"model": "gpt-4o-mini-transcribe"},
                    "turn_detection": null
                },
                "output": {"format": {"type": "audio/pcm", "rate": SAMPLE_RATE}, "voice": "marin"}
            }
        }
    })
}

fn audio_append(pcm: &[u8]) -> Value {
    json!({"type": "input_audio_buffer.append", "audio": STANDARD.encode(pcm)})
}

fn image_item(data_url: &str) -> Value {
    json!({
        "type": "conversation.item.create",
        "item": {
            "type": "message",
            "role": "user",
            "content": [{"type": "input_image", "image_url": data_url}]
        }
    })
}

fn should_push_frame(last_dhash: Option<u64>, next_dhash: u64) -> bool {
    match last_dhash {
        None => true,
        Some(prev) => compuse_windows::capture::hamming_distance(prev, next_dhash) >= 4,
    }
}

fn send(socket: &mut Socket, event: Value) -> Result<(), String> {
    socket
        .send(Message::Text(event.to_string().into()))
        .map_err(|_| "could not send OpenAI Realtime event".to_owned())
}

enum Incoming {
    Ready,
    Committed(String),
    Transcript(String, String),
    TranscriptionFailed(String),
    Audio(Vec<u8>),
    Done,
    Ignore,
}

fn parse_event(text: &str) -> Result<Incoming, String> {
    let event: Value = serde_json::from_str(text).map_err(|_| "invalid Realtime JSON")?;
    let field = |key| {
        event[key]
            .as_str()
            .ok_or_else(|| format!("missing Realtime {key}"))
    };
    Ok(match event["type"].as_str() {
        Some("session.updated") => Incoming::Ready,
        Some("input_audio_buffer.committed") => Incoming::Committed(field("item_id")?.to_owned()),
        Some("conversation.item.input_audio_transcription.completed") => Incoming::Transcript(
            field("item_id")?.to_owned(),
            field("transcript")?.trim().to_owned(),
        ),
        Some("conversation.item.input_audio_transcription.failed") => {
            Incoming::TranscriptionFailed(field("item_id")?.to_owned())
        }
        Some("response.output_audio.delta") => {
            let pcm = STANDARD
                .decode(field("delta")?)
                .map_err(|_| "invalid Realtime audio")?;
            if pcm.is_empty() || pcm.len() % 2 != 0 {
                return Err("invalid Realtime PCM16 length".to_owned());
            }
            Incoming::Audio(pcm)
        }
        Some("response.done") if event["response"]["status"] == "completed" => Incoming::Done,
        Some("response.done") => return Err("OpenAI Realtime response did not complete".to_owned()),
        Some("error") => return Err("OpenAI Realtime rejected a session event".to_owned()),
        _ => Incoming::Ignore,
    })
}

fn read(socket: &mut Socket) -> Result<Incoming, String> {
    match socket.read() {
        Ok(Message::Text(text)) => parse_event(&text),
        Ok(Message::Close(_)) => Err("OpenAI Realtime closed the session early".to_owned()),
        Ok(Message::Ping(_)) => socket
            .flush()
            .map(|()| Incoming::Ignore)
            .map_err(|_| "could not acknowledge Realtime ping".to_owned()),
        Ok(_) => Ok(Incoming::Ignore),
        Err(tungstenite::Error::Io(error))
            if matches!(
                error.kind(),
                io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
            ) =>
        {
            Ok(Incoming::Ignore)
        }
        Err(_) => Err("could not read OpenAI Realtime event".to_owned()),
    }
}

#[derive(Default)]
struct Turn {
    requested: bool,
    item: Option<String>,
    transcript: Option<String>,
    done: bool,
}

impl Turn {
    fn accept(&mut self, event: Incoming) -> Result<Option<Vec<u8>>, String> {
        if !self.requested {
            return Ok(None);
        }
        match event {
            Incoming::Committed(id) if self.item.is_none() => self.item = Some(id),
            Incoming::Transcript(id, words) if self.item.as_ref() == Some(&id) => {
                if words.is_empty() || words.len() > 8192 || words.contains('\0') {
                    return Err("no usable Realtime transcription".to_owned());
                }
                self.transcript.get_or_insert(words);
            }
            Incoming::TranscriptionFailed(id) if self.item.as_ref() == Some(&id) => {
                return Err("OpenAI Realtime transcription failed".to_owned());
            }
            Incoming::Done => self.done = true,
            Incoming::Audio(pcm) if !self.done => return Ok(Some(pcm)),
            _ => {}
        }
        Ok(None)
    }
}

pub fn run(arguments: &Arguments) -> Result<(), String> {
    let seconds = arguments.number("seconds")?.unwrap_or(8).clamp(1, 15);
    let key = crate::config::stored_key("OPENAI_API_KEY")
        .ok_or("set OPENAI_API_KEY for compuse voice --live")?;
    let mut socket = connect(&key)?;
    send(&mut socket, session_update())?;
    let start = Instant::now();
    loop {
        if start.elapsed() >= Duration::from_secs(5) {
            return Err("OpenAI Realtime session setup timed out".to_owned());
        }
        if matches!(read(&mut socket)?, Incoming::Ready) {
            break;
        }
    }
    let active_win = compuse_windows::desktop::list_windows()
        .into_iter()
        .find(|w| w.is_foreground && !w.image_name.eq_ignore_ascii_case("compuse.exe"));
    let active_app = active_win.as_ref().map(|w| w.image_name.clone());
    let active_hwnd = active_win.map(|w| w.hwnd);
    compuse_windows::tts::stop_speaking();
    let pill = compuse_windows::pill::StatusPill::show("Compuse Live: Listening (OpenAI)").ok();
    eprintln!("Listening via OpenAI Realtime (max {seconds} s)...");
    let transcript = exchange(&mut socket, seconds, active_hwnd)?;
    let _ = socket.close(None);
    drop(pill);
    if arguments.value("dry-run").is_some() {
        println!("Heard: {transcript}");
    } else if let Some(worker) = crate::watch::dispatch_voice_input(&transcript, active_app) {
        worker
            .join()
            .map_err(|_| "voice command worker stopped unexpectedly".to_owned())?;
    }
    Ok(())
}

fn exchange(
    socket: &mut Socket,
    seconds: u64,
    target_hwnd: Option<isize>,
) -> Result<String, String> {
    let mut mic = Some(Microphone::start().map_err(|e| e.to_string())?);
    let mut speaker = Speaker::open().map_err(|e| e.to_string())?;
    let vad_config = VadConfig::default();
    let mut vad = VadTracker::new(vad_config);
    let mut heard_speech = false;
    let mut turn = Turn::default();
    let start = Instant::now();
    let mut last_frame_at: Option<Instant> = None;
    let mut last_frame_dhash: Option<u64> = None;
    let mut frames_sent: usize = 0;
    let mut input_bytes = 0;
    let mut output_bytes = 0;
    loop {
        let elapsed = start.elapsed();
        if elapsed >= Duration::from_secs(seconds + 25) {
            return Err("OpenAI Realtime turn timed out".to_owned());
        }
        if mic.is_some()
            && frames_sent < 3
            && let Some(hwnd) = target_hwnd
            && last_frame_at.is_none_or(|t| t.elapsed() >= Duration::from_secs(1))
        {
            last_frame_at = Some(Instant::now());
            if let Ok((dhash, data_url)) =
                compuse_windows::capture::capture_window_jpeg_with_dhash(hwnd, Some(640))
                && should_push_frame(last_frame_dhash, dhash)
            {
                last_frame_dhash = Some(dhash);
                frames_sent += 1;
                let _ = send(socket, image_item(&data_url));
            }
        }
        let mut stop = elapsed >= Duration::from_secs(seconds);
        if let Some(mic) = &mut mic
            && let Some(pcm) = mic.next_chunk().map_err(|e| e.to_string())?
            && !pcm.is_empty()
        {
            input_bytes += pcm.len();
            heard_speech |= rms_pcm16(&pcm) >= vad_config.speech_rms_threshold;
            send(socket, audio_append(&pcm))?;
            stop |= vad.feed(&pcm, pcm.len() as u64 * 500 / u64::from(SAMPLE_RATE));
        }
        if stop && mic.take().is_some() {
            if !heard_speech || input_bytes < SAMPLE_RATE as usize / 5 {
                return Err("no speech detected for OpenAI Realtime".to_owned());
            }
            send(socket, json!({"type": "input_audio_buffer.commit"}))?;
            send(
                socket,
                json!({"type": "response.create", "response": {"max_output_tokens": 128}}),
            )?;
            turn.requested = true;
        }
        if let Some(pcm) = turn.accept(read(socket)?)? {
            output_bytes += pcm.len();
            if output_bytes > 25 * SAMPLE_RATE as usize * 2 {
                return Err("OpenAI Realtime audio exceeded the turn limit".to_owned());
            }
            speaker.enqueue(pcm).map_err(|e| e.to_string())?;
        }
        let idle = speaker.idle().map_err(|e| e.to_string())?;
        if turn.done
            && idle
            && let Some(words) = turn.transcript
        {
            return Ok(words);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_and_pcm_frames_follow_realtime_protocol() {
        let settings = session_update();
        assert_eq!(
            settings["session"]["audio"]["input"]["format"]["rate"],
            24000
        );
        assert!(settings["session"]["audio"]["input"]["turn_detection"].is_null());
        assert_eq!(settings["session"]["tools"], json!([]));
        let frame = audio_append(&[1, 2, 3, 4]);
        assert_eq!(
            frame,
            json!({"type": "input_audio_buffer.append", "audio": "AQIDBA=="})
        );
        assert!(
            matches!(parse_event(r#"{"type":"response.output_audio.delta","delta":"AQIDBA=="}"#), Ok(Incoming::Audio(pcm)) if pcm == [1, 2, 3, 4])
        );
        assert!(parse_event(r#"{"type":"response.output_audio.delta","delta":"AQ=="}"#).is_err());
    }

    #[test]
    fn only_the_committed_microphone_item_can_supply_a_task() {
        let mut turn = Turn::default();
        for event in [
            r#"{"type":"conversation.item.input_audio_transcription.completed","item_id":"mic","transcript":"too early"}"#,
            r#"{"type":"input_audio_buffer.committed","item_id":"mic"}"#,
        ] {
            turn.accept(parse_event(event).unwrap()).unwrap();
        }
        assert!(turn.item.is_none());
        turn.requested = true;
        for event in [
            r#"{"type":"input_audio_buffer.committed","item_id":"mic"}"#,
            r#"{"type":"response.output_audio_transcript.done","item_id":"mic","transcript":"model reply"}"#,
            r#"{"type":"conversation.item.input_audio_transcription.completed","item_id":"other","transcript":"unrelated"}"#,
            r#"{"type":"response.done","response":{"status":"completed"}}"#,
        ] {
            turn.accept(parse_event(event).unwrap()).unwrap();
        }
        assert!(turn.done);
        assert!(turn.transcript.is_none());
        turn.accept(parse_event(r#"{"type":"conversation.item.input_audio_transcription.completed","item_id":"mic","transcript":" open calculator "}"#).unwrap()).unwrap();
        assert_eq!(turn.transcript.as_deref(), Some("open calculator"));
    }

    #[test]
    fn live_vision_frame_item_and_dhash_dedup() {
        let item = image_item("data:image/jpeg;base64,AA==");
        assert_eq!(item["type"], "conversation.item.create");
        assert_eq!(item["item"]["content"][0]["type"], "input_image");
        assert!(should_push_frame(None, 0));
        assert!(!should_push_frame(Some(0), 0b111));
        assert!(should_push_frame(Some(0), 0b1111));
    }
}
