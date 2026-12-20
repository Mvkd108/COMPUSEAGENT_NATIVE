#![allow(unsafe_code)]

use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use windows::Win32::Media::Audio::{
    CALLBACK_NULL, HWAVEIN, WAVE_FORMAT_PCM, WAVE_MAPPER, WAVEFORMATEX, WAVEHDR, WHDR_DONE,
    waveInAddBuffer, waveInClose, waveInOpen, waveInPrepareHeader, waveInReset, waveInStart,
    waveInStop, waveInUnprepareHeader,
};
use windows::core::PSTR;

const SAMPLE_RATE: u32 = 16_000;
const CHANNELS: u16 = 1;
const BITS_PER_SAMPLE: u16 = 16;
const CHUNK_MS: u64 = 100;
const BUFFER_SLOTS: usize = 8;

#[derive(Clone, Copy, Debug)]
pub struct VadConfig {
    pub speech_rms_threshold: f32,
    pub silence_rms_threshold: f32,
    pub trailing_silence_ms: u64,
    pub min_record_ms: u64,
}

impl Default for VadConfig {
    fn default() -> Self {
        Self {
            speech_rms_threshold: 240.0,
            silence_rms_threshold: 150.0,
            trailing_silence_ms: 1350,
            min_record_ms: 1000,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct VadTracker {
    config: VadConfig,
    heard_speech: bool,
    silence_ms: u64,
    elapsed_ms: u64,
    noise_floor: f32,
    calibration_chunks: u32,
}

impl VadTracker {
    pub fn new(config: VadConfig) -> Self {
        Self {
            config,
            heard_speech: false,
            silence_ms: 0,
            elapsed_ms: 0,
            noise_floor: 0.0,
            calibration_chunks: 0,
        }
    }

    pub fn feed(&mut self, chunk_pcm16: &[u8], chunk_ms: u64) -> bool {
        self.elapsed_ms = self.elapsed_ms.saturating_add(chunk_ms);
        let rms = rms_pcm16(chunk_pcm16);
        if !self.heard_speech && self.calibration_chunks < 3 {
            self.calibration_chunks += 1;
            let n = self.calibration_chunks as f32;
            self.noise_floor = ((self.noise_floor * (n - 1.0)) + rms) / n;
        }
        let adaptive_speech = (self.noise_floor * 2.2)
            .max(self.config.speech_rms_threshold)
            .min(1200.0);
        let adaptive_silence = (self.noise_floor * 1.45)
            .max(self.config.silence_rms_threshold)
            .min(adaptive_speech * 0.75);
        if rms >= adaptive_speech {
            self.heard_speech = true;
            self.silence_ms = 0;
        } else if self.heard_speech && rms < adaptive_silence {
            self.silence_ms = self.silence_ms.saturating_add(chunk_ms);
        }
        self.heard_speech
            && self.elapsed_ms >= self.config.min_record_ms
            && self.silence_ms >= self.config.trailing_silence_ms
    }
}

pub fn rms_pcm16(pcm: &[u8]) -> f32 {
    let samples = pcm.len() / 2;
    if samples == 0 {
        return 0.0;
    }
    let mut sum_sq = 0.0f64;
    for pair in pcm.chunks_exact(2) {
        let sample = i16::from_le_bytes([pair[0], pair[1]]) as f64;
        sum_sq += sample * sample;
    }
    (sum_sq / samples as f64).sqrt() as f32
}

pub fn normalize_pcm16(pcm: &mut [u8]) {
    let mut peak = 0i32;
    for pair in pcm.chunks_exact(2) {
        let sample = i32::from(i16::from_le_bytes([pair[0], pair[1]])).abs();
        if sample > peak {
            peak = sample;
        }
    }
    if !(120..18_000).contains(&peak) {
        return;
    }
    let gain = (24_000.0 / peak as f32).min(12.0);
    for pair in pcm.chunks_exact_mut(2) {
        let sample = f32::from(i16::from_le_bytes([pair[0], pair[1]]));
        let scaled = (sample * gain).clamp(f32::from(i16::MIN), f32::from(i16::MAX)) as i16;
        let bytes = scaled.to_le_bytes();
        pair[0] = bytes[0];
        pair[1] = bytes[1];
    }
}

pub fn record_wav(max_duration_ms: u64) -> io::Result<Vec<u8>> {
    record_wav_with_level(max_duration_ms, VadConfig::default(), |_| {})
}

pub fn record_wav_vad(max_duration_ms: u64, vad_config: VadConfig) -> io::Result<Vec<u8>> {
    record_wav_with_level(max_duration_ms, vad_config, |_| {})
}

pub fn record_wav_with_level<F>(
    max_duration_ms: u64,
    vad_config: VadConfig,
    on_rms: F,
) -> io::Result<Vec<u8>>
where
    F: FnMut(f32),
{
    let never_stop = AtomicBool::new(false);
    record_wav_with_stop(max_duration_ms, vad_config, &never_stop, on_rms)
}

pub fn record_wav_with_stop<F>(
    max_duration_ms: u64,
    vad_config: VadConfig,
    stop_flag: &AtomicBool,
    mut on_rms: F,
) -> io::Result<Vec<u8>>
where
    F: FnMut(f32),
{
    let clamped_ms = max_duration_ms.clamp(1000, 20_000);
    let block_align = CHANNELS * (BITS_PER_SAMPLE / 8);
    let avg_bytes_per_sec = SAMPLE_RATE * u32::from(block_align);
    let format = WAVEFORMATEX {
        wFormatTag: u16::try_from(WAVE_FORMAT_PCM).unwrap_or(1),
        nChannels: CHANNELS,
        nSamplesPerSec: SAMPLE_RATE,
        nAvgBytesPerSec: avg_bytes_per_sec,
        nBlockAlign: block_align,
        wBitsPerSample: BITS_PER_SAMPLE,
        cbSize: 0,
    };

    let mut handle = HWAVEIN::default();
    let open_res = unsafe {
        waveInOpen(
            Some(&mut handle),
            WAVE_MAPPER,
            &format,
            None,
            None,
            CALLBACK_NULL,
        )
    };
    if open_res != 0 {
        return Err(io::Error::other(format!(
            "waveInOpen failed with code {open_res} (no microphone available?)"
        )));
    }

    let chunk_bytes =
        usize::try_from((u64::from(avg_bytes_per_sec) * CHUNK_MS) / 1000).unwrap_or(3200);
    let hdr_size = u32::try_from(size_of::<WAVEHDR>()).unwrap_or(0);
    let mut buffers: Vec<Vec<u8>> = (0..BUFFER_SLOTS).map(|_| vec![0u8; chunk_bytes]).collect();
    let mut headers: Vec<WAVEHDR> = buffers
        .iter_mut()
        .map(|buf| WAVEHDR {
            lpData: PSTR(buf.as_mut_ptr()),
            dwBufferLength: u32::try_from(buf.len()).unwrap_or(0),
            ..Default::default()
        })
        .collect();

    for idx in 0..headers.len() {
        if unsafe { waveInPrepareHeader(handle, &mut headers[idx], hdr_size) } != 0 {
            for h in &mut headers[..idx] {
                let _ = unsafe { waveInUnprepareHeader(handle, h, hdr_size) };
            }
            let _ = unsafe { waveInClose(handle) };
            return Err(io::Error::other("waveInPrepareHeader failed"));
        }
        if unsafe { waveInAddBuffer(handle, &mut headers[idx], hdr_size) } != 0 {
            let _ = unsafe { waveInReset(handle) };
            for h in &mut headers[..=idx] {
                let _ = unsafe { waveInUnprepareHeader(handle, h, hdr_size) };
            }
            let _ = unsafe { waveInClose(handle) };
            return Err(io::Error::other("waveInAddBuffer failed"));
        }
    }

    if unsafe { waveInStart(handle) } != 0 {
        let _ = unsafe { waveInReset(handle) };
        for h in &mut headers {
            let _ = unsafe { waveInUnprepareHeader(handle, h, hdr_size) };
        }
        let _ = unsafe { waveInClose(handle) };
        return Err(io::Error::other("waveInStart failed"));
    }

    let started = Instant::now();
    let mut tracker = VadTracker::new(vad_config);
    let mut recorded = Vec::with_capacity(
        usize::try_from((u64::from(avg_bytes_per_sec) * clamped_ms) / 1000).unwrap_or(160_000),
    );
    let mut next_slot = 0usize;
    let mut should_stop = false;

    while started.elapsed() < Duration::from_millis(clamped_ms) && !should_stop {
        if stop_flag.load(Ordering::SeqCst) {
            break;
        }
        let mut drained_any = false;
        for _ in 0..BUFFER_SLOTS {
            let header = &mut headers[next_slot];
            std::sync::atomic::fence(Ordering::Acquire);
            let flags = unsafe { std::ptr::addr_of!(header.dwFlags).read_unaligned() };
            if (flags & WHDR_DONE) == 0 {
                break;
            }
            drained_any = true;
            let bytes = usize::try_from(unsafe {
                std::ptr::addr_of!(header.dwBytesRecorded).read_unaligned()
            })
            .unwrap_or(0)
            .min(buffers[next_slot].len());
            if bytes > 0 {
                let slice = &buffers[next_slot][..bytes];
                recorded.extend_from_slice(slice);
                on_rms(rms_pcm16(slice));
                if tracker.feed(slice, CHUNK_MS) {
                    should_stop = true;
                }
            }
            if !should_stop {
                header.dwFlags &= !WHDR_DONE;
                header.dwBytesRecorded = 0;
                let _ = unsafe { waveInAddBuffer(handle, header, hdr_size) };
            }
            next_slot = (next_slot + 1) % BUFFER_SLOTS;
            if should_stop {
                break;
            }
        }
        if !drained_any {
            thread::sleep(Duration::from_millis(20));
        }
    }

    unsafe {
        let _ = waveInStop(handle);
        let _ = waveInReset(handle);
    }
    for offset in 0..BUFFER_SLOTS {
        let idx = (next_slot + offset) % BUFFER_SLOTS;
        let header = &headers[idx];
        let bytes = usize::try_from(header.dwBytesRecorded)
            .unwrap_or(0)
            .min(buffers[idx].len());
        if (header.dwFlags & WHDR_DONE) != 0 && bytes > 0 && !should_stop {
            recorded.extend_from_slice(&buffers[idx][..bytes]);
        }
    }
    for header in &mut headers {
        let _ = unsafe { waveInUnprepareHeader(handle, header, hdr_size) };
    }
    let _ = unsafe { waveInClose(handle) };

    normalize_pcm16(&mut recorded);
    Ok(encode_pcm_wav(
        &recorded,
        SAMPLE_RATE,
        CHANNELS,
        BITS_PER_SAMPLE,
    ))
}

pub fn encode_pcm_wav(
    pcm: &[u8],
    sample_rate: u32,
    channels: u16,
    bits_per_sample: u16,
) -> Vec<u8> {
    let data_len = u32::try_from(pcm.len()).unwrap_or(0);
    let riff_len = 36u32.saturating_add(data_len);
    let block_align = channels * (bits_per_sample / 8);
    let byte_rate = sample_rate * u32::from(block_align);

    let mut wav = Vec::with_capacity(44 + pcm.len());
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&riff_len.to_le_bytes());
    wav.extend_from_slice(b"WAVE");
    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&channels.to_le_bytes());
    wav.extend_from_slice(&sample_rate.to_le_bytes());
    wav.extend_from_slice(&byte_rate.to_le_bytes());
    wav.extend_from_slice(&block_align.to_le_bytes());
    wav.extend_from_slice(&bits_per_sample.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_len.to_le_bytes());
    wav.extend_from_slice(pcm);
    wav
}
