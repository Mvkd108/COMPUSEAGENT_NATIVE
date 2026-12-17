# Windows Realtime voice

How can Windows send microphone audio and receive speech over a WebSocket without giving the voice model access to the desktop?

- OpenAI, [Realtime WebSockets](https://developers.openai.com/api/docs/guides/voice-websockets?api=realtime) and [Realtime conversations](https://developers.openai.com/api/docs/guides/realtime-conversations), Realtime API: bearer-authenticated TLS, JSON Base64 audio append events, explicit input commit with VAD disabled, and audio output deltas.
- OpenAI, [Realtime transcription](https://developers.openai.com/api/docs/guides/realtime-transcription): the completed input transcription is a separate event keyed by the committed item ID, not the assistant output transcript.
- Microsoft, [waveInAddBuffer](https://learn.microsoft.com/en-us/windows/win32/api/mmeapi/nf-mmeapi-waveinaddbuffer) and [waveOutWrite](https://learn.microsoft.com/en-us/windows/win32/api/mmeapi/nf-mmeapi-waveoutwrite), Win32 Multimedia: prepared buffers remain owned by the application until the driver marks them done.
- Tungstenite 0.30.0, [TLS client implementation](https://docs.rs/tungstenite/0.30.0/src/tungstenite/tls.rs.html): the WebPKI-roots feature provides certificate validation and the existing synchronous interface supports read/write timeouts on TCP.

Run `compuse voice --live` with a configured `OPENAI_API_KEY`; add `--dry-run` to hear the response and print the transcription without dispatch. Audio leaves the machine only in this opt-in mode or when explicitly selecting `--fireworks` for the existing cloud transcription. Without a voice backend flag, the microphone uses local VAD and Whisper or Windows dictation, and replies use Windows TTS. The live mode handles one utterance per invocation; it is not continuous listening or barge-in.

No Realtime credential was available for end-to-end measurement. Windows audio, live provider behavior, and latency are unverified; framing and dispatch eligibility are covered by unit tests.
