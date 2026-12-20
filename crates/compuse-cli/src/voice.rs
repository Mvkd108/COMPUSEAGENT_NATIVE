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
pub fn transcribe_wav_offline(wav_bytes: &[u8]) -> Result<String, String> {
    let tmp_wav = std::env::temp_dir().join(format!("compuse_voice_{}.wav", std::process::id()));
    std::fs::write(&tmp_wav, wav_bytes)
        .map_err(|error| format!("could not write temporary audio file: {error}"))?;
    let result = if let Ok(model_path) = std::env::var("COMPUSE_WHISPER_MODEL")
        && !model_path.trim().is_empty()
        && let Ok(out) = std::process::Command::new("whisper-cli")
            .args(["-m", &model_path, "-f"])
            .arg(&tmp_wav)
            .args(["--no-timestamps", "-nt"])
            .output()
        && out.status.success()
    {
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
    } else if let Some(text) = transcribe_wav_faster_whisper(&tmp_wav) {
        Ok(text)
    } else {
        let script = concat!(
            "Add-Type -AssemblyName System.Speech; ",
            "$r = New-Object System.Speech.Recognition.SpeechRecognitionEngine; ",
            "$r.LoadGrammar((New-Object System.Speech.Recognition.DictationGrammar)); ",
            "$r.SetInputToWaveFile($env:COMPUSE_WAV_PATH); ",
            "$res = $r.Recognize(); ",
            "if ($res) { Write-Output $res.Text }"
        );
        std::process::Command::new("powershell")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-WindowStyle",
                "Hidden",
                "-Command",
                script,
            ])
            .env("COMPUSE_WAV_PATH", &tmp_wav)
            .output()
            .map_err(|error| format!("offline Windows speech recognition failed: {error}"))
            .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_owned())
    };
    let _ = std::fs::remove_file(&tmp_wav);
    let transcript = result?;
    if transcript.is_empty() {
        return Err("no speech detected offline".to_owned());
    }
    Ok(transcript)
}

#[cfg(windows)]
const FASTER_WHISPER_PROMPT: &str = "Computer use voice command for Windows apps like Chrome, WhatsApp, YouTube, Spotify, Calculator, Notepad, File Explorer, VS Code, Settings, and Compuse.";

#[cfg(windows)]
const WARM_WORKER_SCRIPT: &str = concat!(
    "import os, sys, json\n",
    "from faster_whisper import WhisperModel\n",
    "prompt = os.environ.get('COMPUSE_ASR_PROMPT', '')\n",
    "model = None\n",
    "for name in ('small.en', 'base.en'):\n",
    "    for dev, ct in (('cuda', 'float16'), ('cpu', 'int8')):\n",
    "        try:\n",
    "            model = WhisperModel(name, device=dev, compute_type=ct, local_files_only=True)\n",
    "            break\n",
    "        except Exception:\n",
    "            continue\n",
    "    if model is not None:\n",
    "        break\n",
    "if model is None:\n",
    "    print('ERR:no_model', flush=True)\n",
    "    sys.exit(1)\n",
    "print('READY', flush=True)\n",
    "for line in sys.stdin:\n",
    "    wav = line.strip()\n",
    "    if not wav:\n",
    "        continue\n",
    "    try:\n",
    "        segs, _ = model.transcribe(wav, beam_size=5, vad_filter=True, condition_on_previous_text=False, initial_prompt=prompt)\n",
    "        text = ' '.join(s.text.strip() for s in segs).strip()\n",
    "        print(json.dumps({'ok': True, 'text': text}), flush=True)\n",
    "    except Exception as e:\n",
    "        print(json.dumps({'ok': False, 'err': str(e)}), flush=True)\n"
);

#[cfg(windows)]
struct WarmWorker {
    child: std::process::Child,
    stdin: std::process::ChildStdin,
    stdout: std::io::BufReader<std::process::ChildStdout>,
}

#[cfg(windows)]
static WARM_ASR: std::sync::OnceLock<std::sync::Mutex<Option<WarmWorker>>> =
    std::sync::OnceLock::new();

#[cfg(windows)]
fn spawn_warm_worker() -> Option<WarmWorker> {
    use std::io::BufRead;
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut child = std::process::Command::new("python")
        .args(["-u", "-c", WARM_WORKER_SCRIPT])
        .env("COMPUSE_ASR_PROMPT", FASTER_WHISPER_PROMPT)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .ok()?;
    let stdin = child.stdin.take()?;
    let mut stdout = std::io::BufReader::new(child.stdout.take()?);
    let mut ready = String::new();
    if stdout.read_line(&mut ready).ok()? == 0 || ready.trim() != "READY" {
        let _ = child.kill();
        let _ = child.wait();
        return None;
    }
    Some(WarmWorker {
        child,
        stdin,
        stdout,
    })
}

#[cfg(windows)]
pub fn warm_local_asr_async() {
    std::thread::spawn(|| {
        let cell = WARM_ASR.get_or_init(|| std::sync::Mutex::new(None));
        let mut guard = cell.lock().unwrap();
        if guard.is_none() {
            *guard = spawn_warm_worker();
        }
    });
}

#[cfg(windows)]
fn transcribe_wav_warm(wav_path: &std::path::Path) -> Option<String> {
    use std::io::{BufRead, Write};
    let cell = WARM_ASR.get_or_init(|| std::sync::Mutex::new(None));
    let mut guard = cell.lock().unwrap();
    if guard.is_none() {
        *guard = spawn_warm_worker();
    }
    let worker = guard.as_mut()?;
    let line = format!("{}\n", wav_path.display());
    if worker.stdin.write_all(line.as_bytes()).is_err() || worker.stdin.flush().is_err() {
        let _ = worker.child.kill();
        let _ = worker.child.wait();
        *guard = None;
        return None;
    }
    let mut resp = String::new();
    if worker.stdout.read_line(&mut resp).ok()? == 0 {
        let _ = worker.child.kill();
        let _ = worker.child.wait();
        *guard = None;
        return None;
    }
    let parsed: serde_json::Value = serde_json::from_str(resp.trim()).ok()?;
    if parsed.get("ok").and_then(serde_json::Value::as_bool) != Some(true) {
        return None;
    }
    let text = parsed
        .get("text")
        .and_then(serde_json::Value::as_str)?
        .trim()
        .to_owned();
    (!text.is_empty()).then_some(text)
}

#[cfg(windows)]
fn transcribe_wav_faster_whisper(wav_path: &std::path::Path) -> Option<String> {
    if let Some(text) = transcribe_wav_warm(wav_path) {
        return Some(text);
    }
    let script = concat!(
        "import os\n",
        "from faster_whisper import WhisperModel\n",
        "wav = os.environ['COMPUSE_WAV_PATH']\n",
        "prompt = os.environ.get('COMPUSE_ASR_PROMPT', '')\n",
        "text = ''\n",
        "for name in ('small.en', 'base.en'):\n",
        "    for dev, ct in (('cuda', 'float16'), ('cpu', 'int8')):\n",
        "        try:\n",
        "            m = WhisperModel(name, device=dev, compute_type=ct, local_files_only=True)\n",
        "            segs, _ = m.transcribe(wav, beam_size=5, vad_filter=True, condition_on_previous_text=False, initial_prompt=prompt)\n",
        "            text = ' '.join(s.text.strip() for s in segs).strip()\n",
        "            break\n",
        "        except Exception:\n",
        "            continue\n",
        "    if text:\n",
        "        break\n",
        "print(text)\n"
    );
    let out = std::process::Command::new("python")
        .args(["-c", script])
        .env("COMPUSE_WAV_PATH", wav_path)
        .env("COMPUSE_ASR_PROMPT", FASTER_WHISPER_PROMPT)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    (!text.is_empty()).then_some(text)
}

#[cfg(windows)]
pub fn run_voice(arguments: &Arguments) -> Result<(), String> {
    let fireworks = arguments.value("fireworks").is_some();
    let offline = arguments.value("offline").is_some();
    if arguments.value("live").is_some() {
        if offline || fireworks {
            return Err("--live cannot be combined with --offline or --fireworks".to_owned());
        }
        return crate::voice_live::run(arguments);
    }
    if offline && fireworks {
        return Err("--offline and --fireworks cannot be combined".to_owned());
    }
    compuse_windows::tts::stop_speaking();
    let seconds = arguments.number("seconds")?.unwrap_or(8).clamp(1, 15);
    eprintln!("Listening (auto-stops on silence, max {seconds} s)...");
    let pill = compuse_windows::pill::StatusPill::show("Compuse: Listening...").ok();
    let orb =
        compuse_windows::orb::VoiceOrb::start(crate::config::load_config().orb_position, false)
            .ok();
    if let Some((ref o, _)) = orb {
        o.set_mode(compuse_windows::orb::OrbMode::Listening);
    }

    let prefetch = std::thread::spawn(|| {
        let win = compuse_windows::desktop::list_windows()
            .into_iter()
            .find(|w| w.is_foreground && !w.image_name.eq_ignore_ascii_case("compuse.exe"));
        let Some(win) = win else {
            return (None, None);
        };
        let frame = compuse_windows::capture::capture_window_png(win.hwnd, Some(768)).ok();
        (Some(win.image_name), frame)
    });

    let wav = compuse_windows::voice::record_wav_with_level(
        seconds * 1000,
        compuse_windows::voice::VadConfig::default(),
        |rms| {
            if let Some((ref o, _)) = orb {
                o.set_level(compuse_windows::orb::rms_to_orb_level(rms));
            }
        },
    )
    .map_err(|error| format!("microphone capture failed: {error}"))?;
    if let Some(p) = &pill {
        p.set_text("Compuse: Transcribing...");
    }
    if let Some((ref o, _)) = orb {
        o.set_level(0.0);
        o.set_mode(compuse_windows::orb::OrbMode::Thinking);
    }
    let transcript = if fireworks {
        transcribe_wav_fireworks(&wav).or_else(|_| transcribe_wav_offline(&wav))?
    } else {
        transcribe_wav_offline(&wav)?
    };
    let (active_app, prefetched_frame) = prefetch.join().unwrap_or((None, None));
    if let Some(p) = pill {
        p.close();
    }
    if let Some((o, _)) = orb {
        o.set_mode(compuse_windows::orb::OrbMode::Done);
        o.stop();
    }
    println!("Heard: {transcript}");
    if arguments.value("dry-run").is_some() {
        return Ok(());
    }
    let mode = crate::mode::select_mode(None, &transcript, Some(true))
        .unwrap_or(crate::mode::ExecutionMode::Foreground);
    if mode == crate::mode::ExecutionMode::Vision
        && let Some(frame) = prefetched_frame
        && let Some(key) = crate::config::stored_key("FIREWORKS_API_KEY")
    {
        let cfg = compuse_openai::OpenAiCompatibleConfig::fireworks(
            key,
            "accounts/fireworks/models/qwen4-max",
        );
        let planner = compuse_openai::OpenAiCompatiblePlanner::new(cfg);
        let data_url = frame.to_data_url();
        if let Ok(reply) = planner.ask_with_image(
            "You are Compuse Vision. Answer the user's question about this Windows screenshot concisely in 1-2 sentences.",
            &transcript,
            &data_url,
        ) {
            let answer = reply.text.trim().to_owned();
            println!("{answer}");
            let _ = crate::notify::send_notification("Compuse Vision", &answer);
            compuse_windows::tts::speak_async(&answer);
            return Ok(());
        }
    }
    compuse_windows::tts::speak_async(&format!("On it. {transcript}"));
    crate::watch::dispatch_hud_input(&transcript, active_app);
    Ok(())
}

#[cfg(target_os = "linux")]
pub fn run_voice(arguments: &Arguments) -> Result<(), String> {
    compuse_linux::audio::stop_speaking();
    let seconds = arguments.number("seconds")?.unwrap_or(5).clamp(1, 15);
    eprintln!("Listening for {seconds} s on Linux audio input...");
    let wav = compuse_linux::audio::record_wav(seconds)
        .map_err(|error| format!("microphone capture failed: {error}"))?;
    let transcript = compuse_linux::audio::transcribe_wav_offline(&wav)?;
    println!("Heard: {transcript}");
    if arguments.value("dry-run").is_some() {
        return Ok(());
    }
    compuse_linux::audio::speak_async(&format!("On it. {transcript}"));
    let exe = std::env::current_exe()
        .map_err(|error| format!("could not locate compuse binary: {error}"))?;
    let mut cmd = std::process::Command::new(exe);
    cmd.arg("run");
    if let Some(app_name) = arguments.value("app") {
        cmd.args(["--app", app_name]);
    } else {
        let active = compuse_linux::desktop::active_window()
            .ok_or_else(|| "no active Linux window found; pass --app <name>".to_owned())?;
        cmd.args(["--delay", "0", "--app", &active.image_name]);
    }
    let status = cmd
        .arg(&transcript)
        .status()
        .map_err(|error| format!("failed to dispatch spoken command: {error}"))?;
    if !status.success() {
        return Err(format!(
            "spoken command exited with status {}",
            status.code().unwrap_or(-1)
        ));
    }
    Ok(())
}

#[cfg(not(any(windows, target_os = "linux")))]
pub fn run_voice(_arguments: &Arguments) -> Result<(), String> {
    Err("compuse voice is currently supported on Windows and Linux".to_owned())
}
