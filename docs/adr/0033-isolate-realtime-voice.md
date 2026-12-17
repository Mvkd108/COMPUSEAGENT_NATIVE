# 0033 — Isolate Realtime voice from desktop execution

Use a single opt-in OpenAI Realtime TLS WebSocket for a bounded Windows voice turn. Send 24 kHz PCM microphone chunks as they arrive, poll for server events on the same connection, and queue audio output as it arrives. Own the turn boundary locally with VAD and a capture deadline. Reuse the existing offline voice path by default.

The conventional alternatives are uploading a completed WAV and synthesizing a reply locally, or a speech-to-speech session with tools for desktop actions. The first cannot overlap audio upload and capture; the second creates another action interface outside the agent. The Realtime model receives no tools or screenshots. A matching completed input transcript may submit task text to the existing voice/HUD run path with GUI confirmation, but generated speech and assistant transcript events cannot initiate a task. A failed or incomplete live turn does not dispatch. See [Windows Realtime voice research](../research/windows-realtime-voice.md).

Streaming the first response audio straight to the playback queue avoids buffering an entire reply. Starting playback before the microphone turn ends could overlap more latency but risks transcribing output through the speakers; this is not enabled. Neither latency gain is quantified without a live credential and audio test.
