use std::os::windows::process::CommandExt;
use std::process::Command;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const MAX_SPOKEN_CHARS: usize = 260;

pub fn sanitize_speech(text: &str) -> String {
    let mut out = String::with_capacity(text.len().min(MAX_SPOKEN_CHARS));
    let mut prev_space = true;
    for ch in text.chars() {
        if out.chars().count() >= MAX_SPOKEN_CHARS {
            break;
        }
        let mapped = match ch {
            '*' | '`' | '#' | '[' | ']' | '{' | '}' | '<' | '>' | '|' => ' ',
            '\r' | '\n' | '\t' => ' ',
            other => other,
        };
        if mapped.is_whitespace() {
            if !prev_space {
                out.push(' ');
                prev_space = true;
            }
        } else {
            out.push(mapped);
            prev_space = false;
        }
    }
    out.trim().to_owned()
}

pub fn speak_async(text: &str) {
    let clean = sanitize_speech(text);
    if clean.is_empty() {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("compuse-tts".to_owned())
        .spawn(move || {
            let script = concat!(
                "Add-Type -AssemblyName System.Speech; ",
                "$s = New-Object System.Speech.Synthesis.SpeechSynthesizer; ",
                "$s.Rate = 1; ",
                "$s.Speak($env:COMPUSE_TTS_TEXT)"
            );
            let _ = Command::new("powershell")
                .args([
                    "-NoProfile",
                    "-NonInteractive",
                    "-WindowStyle",
                    "Hidden",
                    "-Command",
                    script,
                ])
                .env("COMPUSE_TTS_TEXT", clean)
                .creation_flags(CREATE_NO_WINDOW)
                .output();
        });
}
