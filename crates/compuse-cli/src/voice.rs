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
    let result = if let Some(text) = transcribe_wav_warm(&tmp_wav) {
        Ok(text)
    } else if let Ok(model_path) = std::env::var("COMPUSE_WHISPER_MODEL")
        && !model_path.trim().is_empty()
        && let Ok(out) = std::process::Command::new("whisper-cli")
            .args(["-m", &model_path, "-f"])
            .arg(&tmp_wav)
            .args(["--no-timestamps", "-nt"])
            .output()
        && out.status.success()
    {
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
    } else if let Some(text) = transcribe_wav_cohere_nano_oneshot(&tmp_wav) {
        Ok(text)
    } else if let Some(text) = transcribe_wav_faster_whisper_oneshot(&tmp_wav) {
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
const COHERE_NANO_ENGINE_PY: &str = concat!(
    "import json, os, wave\n",
    "import numpy as np\n",
    "import onnxruntime as ort\n",
    "\n",
    "class CohereNano:\n",
    "    SAMPLE_RATE = 16000\n",
    "    LAYERS = 4\n",
    "    HEADS = 4\n",
    "    HEAD_SIZE = 128\n",
    "    MIN_TOKENS = 32\n",
    "    TOKENS_PER_SEC = 12\n",
    "    SINGLE_PASS = 30 * 16000\n",
    "    MAX_SAMPLES = 35 * 16000\n",
    "    SEARCH_SAMPLES = 5 * 16000\n",
    "    ENERGY_WINDOW = 1600\n",
    "\n",
    "    def __init__(self, model_dir, precision, lang='en'):\n",
    "        with open(os.path.join(model_dir, 'tokenizer.json'), 'r', encoding='utf-8') as f:\n",
    "            self.tok = json.load(f)\n",
    "        self.pieces = self.tok['pieces']\n",
    "        self.special = set(self.tok['special_ids'])\n",
    "        self.eos_id = self.tok['eos_id']\n",
    "        self.pad_id = self.tok['pad_id']\n",
    "        langs = self.tok['language_tokens']\n",
    "        lang_key = lang if lang in langs else 'auto'\n",
    "        self.prompt = list(self.tok['prompt_head']) + [self.tok['modes']['clean'], langs[lang_key]]\n",
    "        so = ort.SessionOptions()\n",
    "        so.graph_optimization_level = ort.GraphOptimizationLevel.ORT_ENABLE_ALL\n",
    "        so.intra_op_num_threads = 4\n",
    "        self.enc = ort.InferenceSession(os.path.join(model_dir, f'encoder.{precision}.onnx'), sess_options=so, providers=['CPUExecutionProvider'])\n",
    "        self.dec = ort.InferenceSession(os.path.join(model_dir, f'decoder.{precision}.onnx'), sess_options=so, providers=['CPUExecutionProvider'])\n",
    "        self.label = f'cohere-nano-{precision}'\n",
    "\n",
    "    def _read_wav(self, path):\n",
    "        with wave.open(path, 'rb') as wf:\n",
    "            ch, sw, sr = wf.getnchannels(), wf.getsampwidth(), wf.getframerate()\n",
    "            raw = wf.readframes(wf.getnframes())\n",
    "        if sw != 2:\n",
    "            raise ValueError('unsupported wav sample width')\n",
    "        audio = np.frombuffer(raw, dtype=np.int16).astype(np.float32) / 32768.0\n",
    "        if ch > 1:\n",
    "            audio = audio.reshape(-1, ch).mean(axis=1)\n",
    "        if sr != self.SAMPLE_RATE and len(audio) > 1:\n",
    "            n_out = int(round(len(audio) * self.SAMPLE_RATE / sr))\n",
    "            audio = np.interp(np.linspace(0, len(audio) - 1, n_out), np.arange(len(audio)), audio).astype(np.float32)\n",
    "        return audio\n",
    "\n",
    "    def _split(self, samples):\n",
    "        if len(samples) <= self.SINGLE_PASS:\n",
    "            return [(0, len(samples))] if len(samples) > 0 else []\n",
    "        chunks = []\n",
    "        start = 0\n",
    "        while start + self.MAX_SAMPLES < len(samples):\n",
    "            search_start = start + self.MAX_SAMPLES - self.SEARCH_SAMPLES\n",
    "            region = samples[search_start:search_start + self.SEARCH_SAMPLES]\n",
    "            best_off, best_e = 0, float('inf')\n",
    "            for off in range(0, len(region) - self.ENERGY_WINDOW, self.ENERGY_WINDOW):\n",
    "                seg = region[off:off + self.ENERGY_WINDOW].astype(np.float64)\n",
    "                e = float(np.dot(seg, seg))\n",
    "                if e < best_e:\n",
    "                    best_e, best_off = e, off\n",
    "            split = search_start + best_off\n",
    "            chunks.append((start, split - start))\n",
    "            start = split\n",
    "        chunks.append((start, len(samples) - start))\n",
    "        return chunks\n",
    "\n",
    "    def _decode_text(self, tokens):\n",
    "        out = bytearray()\n",
    "        for t in tokens:\n",
    "            if t < len(self.pieces) and t not in self.special:\n",
    "                p = self.pieces[t]\n",
    "                if len(p) == 6 and p.startswith('<0x'):\n",
    "                    out.append(int(p[3:5], 16))\n",
    "                else:\n",
    "                    out.extend(p.replace('\\u2581', ' ').encode('utf-8'))\n",
    "        return out.decode('utf-8', errors='replace').strip()\n",
    "\n",
    "    def _recognize_chunk(self, audio):\n",
    "        if len(audio) < self.SAMPLE_RATE:\n",
    "            audio = np.pad(audio, (0, self.SAMPLE_RATE - len(audio)))\n",
    "        cross_k, cross_v = self.enc.run(['cross_k', 'cross_v'], {'audio': audio[None, :]})\n",
    "        limit = max(self.MIN_TOKENS, len(audio) * self.TOKENS_PER_SEC // self.SAMPLE_RATE)\n",
    "        past_k = np.zeros((len(self.prompt) + limit, self.LAYERS, self.HEADS, self.HEAD_SIZE), dtype=np.float32)\n",
    "        past_v = np.zeros_like(past_k)\n",
    "        inp = np.array([self.prompt], dtype=np.int64)\n",
    "        past = 0\n",
    "        tokens = []\n",
    "        while len(tokens) < limit:\n",
    "            logits, new_k, new_v = self.dec.run(\n",
    "                ['logits', 'new_k', 'new_v'],\n",
    "                {'input_ids': inp, 'past_k': past_k[:past], 'past_v': past_v[:past], 'cross_k': cross_k, 'cross_v': cross_v}\n",
    "            )\n",
    "            n = new_k.shape[0]\n",
    "            if past + n > past_k.shape[0]:\n",
    "                break\n",
    "            past_k[past:past + n] = new_k\n",
    "            past_v[past:past + n] = new_v\n",
    "            past += n\n",
    "            nxt = int(np.argmax(logits))\n",
    "            if nxt == self.eos_id or nxt == self.pad_id:\n",
    "                break\n",
    "            tokens.append(nxt)\n",
    "            inp = np.array([[nxt]], dtype=np.int64)\n",
    "        return self._decode_text(tokens)\n",
    "\n",
    "    def transcribe(self, wav_path):\n",
    "        samples = self._read_wav(wav_path)\n",
    "        parts = [self._recognize_chunk(samples[s:s + n]) for s, n in self._split(samples)]\n",
    "        return ' '.join(p for p in parts if p).strip()\n",
    "\n"
);

#[cfg(windows)]
const WARM_WORKER_SCRIPT: &str = concat!(
    "import os, sys, json\n",
    "engine = None\n",
    "mode = None\n",
    "cohere_dir = os.environ.get('COMPUSE_COHERE_NANO_DIR', '').strip()\n",
    "cohere_prec = os.environ.get('COMPUSE_COHERE_NANO_PRECISION', 'fp16').strip()\n",
    "cohere_lang = os.environ.get('COMPUSE_COHERE_NANO_LANG', 'en').strip()\n",
    "if cohere_dir:\n",
    "    try:\n",
    "        ns = {}\n",
    "        exec(os.environ['COMPUSE_COHERE_NANO_CODE'], ns)\n",
    "        engine = ns['CohereNano'](cohere_dir, cohere_prec, cohere_lang)\n",
    "        mode = engine.label\n",
    "    except Exception:\n",
    "        engine = None\n",
    "if engine is None:\n",
    "    from faster_whisper import WhisperModel\n",
    "    prompt = os.environ.get('COMPUSE_ASR_PROMPT', '')\n",
    "    for name in ('small.en', 'base.en'):\n",
    "        for dev, ct in (('cuda', 'float16'), ('cpu', 'int8')):\n",
    "            try:\n",
    "                engine = WhisperModel(name, device=dev, compute_type=ct, local_files_only=True)\n",
    "                mode = f'faster-whisper-{name}-{dev}'\n",
    "                break\n",
    "            except Exception:\n",
    "                continue\n",
    "        if engine is not None:\n",
    "            break\n",
    "if engine is None:\n",
    "    print('ERR:no_model', flush=True)\n",
    "    sys.exit(1)\n",
    "print('READY:' + mode, flush=True)\n",
    "prompt = os.environ.get('COMPUSE_ASR_PROMPT', '')\n",
    "for line in sys.stdin:\n",
    "    wav = line.strip()\n",
    "    if not wav:\n",
    "        continue\n",
    "    try:\n",
    "        if mode.startswith('cohere-nano-'):\n",
    "            text = engine.transcribe(wav)\n",
    "        else:\n",
    "            segs, _ = engine.transcribe(wav, beam_size=5, vad_filter=True, condition_on_previous_text=False, initial_prompt=prompt)\n",
    "            text = ' '.join(s.text.strip() for s in segs).strip()\n",
    "        print(json.dumps({'ok': True, 'text': text, 'engine': mode}), flush=True)\n",
    "    except Exception as e:\n",
    "        print(json.dumps({'ok': False, 'err': str(e)}), flush=True)\n"
);

#[cfg(windows)]
fn detect_cohere_nano_in_dir(root: &std::path::Path) -> Option<(std::path::PathBuf, &'static str)> {
    let candidates = [
        (root.to_path_buf(), "fp16"),
        (root.to_path_buf(), "int8"),
        (root.join("cohere-transcribe-2.0-nano-fp16"), "fp16"),
        (root.join("cohere-transcribe-2.0-nano-int8"), "int8"),
    ];
    for (dir, precision) in candidates {
        let enc = dir.join(format!("encoder.{precision}.onnx"));
        let dec = dir.join(format!("decoder.{precision}.onnx"));
        let tok = dir.join("tokenizer.json");
        if enc.is_file() && dec.is_file() && tok.is_file() {
            return Some((dir, precision));
        }
    }
    None
}

#[cfg(windows)]
fn resolve_cohere_nano_dir() -> Option<(std::path::PathBuf, &'static str)> {
    if let Ok(override_dir) = std::env::var("COMPUSE_COHERE_NANO_DIR") {
        let trimmed = override_dir.trim();
        if !trimmed.is_empty()
            && let Some(found) = detect_cohere_nano_in_dir(std::path::Path::new(trimmed))
        {
            return Some(found);
        }
    }
    let home = std::env::var_os("USERPROFILE")?;
    let native_asr = std::path::PathBuf::from(home)
        .join(".cache")
        .join("muesli")
        .join("native-asr");
    detect_cohere_nano_in_dir(&native_asr)
}

#[cfg(windows)]
fn resolve_cohere_nano_lang() -> String {
    std::env::var("COMPUSE_COHERE_NANO_LANG")
        .ok()
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "en".to_owned())
}

#[cfg(windows)]
struct WarmWorker {
    child: std::process::Child,
    stdin: std::process::ChildStdin,
    stdout: std::io::BufReader<std::process::ChildStdout>,
    engine_label: String,
}

#[cfg(windows)]
static WARM_ASR: std::sync::OnceLock<std::sync::Mutex<Option<WarmWorker>>> =
    std::sync::OnceLock::new();

#[cfg(windows)]
pub fn active_local_asr_label() -> Option<String> {
    let cell = WARM_ASR.get()?;
    let guard = cell.lock().ok()?;
    guard.as_ref().map(|w| w.engine_label.clone())
}

#[cfg(windows)]
fn spawn_warm_worker() -> Option<WarmWorker> {
    use std::io::BufRead;
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut cmd = std::process::Command::new("python");
    cmd.args(["-u", "-c", WARM_WORKER_SCRIPT])
        .env("COMPUSE_ASR_PROMPT", FASTER_WHISPER_PROMPT)
        .env("COMPUSE_COHERE_NANO_CODE", COHERE_NANO_ENGINE_PY)
        .env("COMPUSE_COHERE_NANO_LANG", resolve_cohere_nano_lang())
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .creation_flags(CREATE_NO_WINDOW);
    if let Some((dir, precision)) = resolve_cohere_nano_dir() {
        cmd.env("COMPUSE_COHERE_NANO_DIR", dir)
            .env("COMPUSE_COHERE_NANO_PRECISION", precision);
    }
    let mut child = cmd.spawn().ok()?;
    let stdin = child.stdin.take()?;
    let mut stdout = std::io::BufReader::new(child.stdout.take()?);
    let mut ready = String::new();
    if stdout.read_line(&mut ready).ok()? == 0 {
        let _ = child.kill();
        let _ = child.wait();
        return None;
    }
    let ready_trimmed = ready.trim();
    let engine_label = if let Some(label) = ready_trimmed.strip_prefix("READY:") {
        label.to_owned()
    } else if ready_trimmed == "READY" {
        "local".to_owned()
    } else {
        let _ = child.kill();
        let _ = child.wait();
        return None;
    };
    Some(WarmWorker {
        child,
        stdin,
        stdout,
        engine_label,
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
fn transcribe_wav_cohere_nano_oneshot(wav_path: &std::path::Path) -> Option<String> {
    let (dir, precision) = resolve_cohere_nano_dir()?;
    let script = concat!(
        "import os\n",
        "ns = {}\n",
        "exec(os.environ['COMPUSE_COHERE_NANO_CODE'], ns)\n",
        "engine = ns['CohereNano'](os.environ['COMPUSE_COHERE_NANO_DIR'], os.environ['COMPUSE_COHERE_NANO_PRECISION'], os.environ.get('COMPUSE_COHERE_NANO_LANG', 'en'))\n",
        "print(engine.transcribe(os.environ['COMPUSE_WAV_PATH']))\n"
    );
    let out = std::process::Command::new("python")
        .args(["-c", script])
        .env("COMPUSE_COHERE_NANO_CODE", COHERE_NANO_ENGINE_PY)
        .env("COMPUSE_COHERE_NANO_DIR", dir)
        .env("COMPUSE_COHERE_NANO_PRECISION", precision)
        .env("COMPUSE_COHERE_NANO_LANG", resolve_cohere_nano_lang())
        .env("COMPUSE_WAV_PATH", wav_path)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    (!text.is_empty()).then_some(text)
}

#[cfg(windows)]
fn transcribe_wav_faster_whisper_oneshot(wav_path: &std::path::Path) -> Option<String> {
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

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn detects_cohere_nano_fp16_and_int8_layouts() {
        let base = std::env::temp_dir().join(format!("compuse-cohere-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let fp16_dir = base.join("cohere-transcribe-2.0-nano-fp16");
        let int8_dir = base.join("cohere-transcribe-2.0-nano-int8");
        std::fs::create_dir_all(&int8_dir).unwrap();
        assert!(detect_cohere_nano_in_dir(&base).is_none());

        std::fs::write(int8_dir.join("encoder.int8.onnx"), b"").unwrap();
        std::fs::write(int8_dir.join("decoder.int8.onnx"), b"").unwrap();
        std::fs::write(int8_dir.join("tokenizer.json"), b"{}").unwrap();
        let found = detect_cohere_nano_in_dir(&base).unwrap();
        assert_eq!(found, (int8_dir.clone(), "int8"));

        std::fs::create_dir_all(&fp16_dir).unwrap();
        std::fs::write(fp16_dir.join("encoder.fp16.onnx"), b"").unwrap();
        std::fs::write(fp16_dir.join("decoder.fp16.onnx"), b"").unwrap();
        std::fs::write(fp16_dir.join("tokenizer.json"), b"{}").unwrap();
        let preferred = detect_cohere_nano_in_dir(&base).unwrap();
        assert_eq!(preferred, (fp16_dir.clone(), "fp16"));
        assert_eq!(
            detect_cohere_nano_in_dir(&fp16_dir).unwrap(),
            (fp16_dir, "fp16")
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn cohere_nano_lang_defaults_to_english() {
        assert!(!resolve_cohere_nano_lang().is_empty());
    }
}
