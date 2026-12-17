#![allow(unsafe_code)]

use std::io;
use std::thread;
use std::time::{Duration, Instant};

use windows::Win32::Media::Audio::{
    CALLBACK_NULL, HWAVEIN, WAVE_FORMAT_PCM, WAVE_MAPPER, WAVEFORMATEX, WAVEHDR, waveInAddBuffer,
    waveInClose, waveInOpen, waveInPrepareHeader, waveInReset, waveInStart, waveInStop,
    waveInUnprepareHeader,
};
use windows::core::PSTR;

const SAMPLE_RATE: u32 = 16_000;
const CHANNELS: u16 = 1;
const BITS_PER_SAMPLE: u16 = 16;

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
            speech_rms_threshold: 650.0,
            silence_rms_threshold: 450.0,
            trailing_silence_ms: 700,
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
}

impl VadTracker {
    pub fn new(config: VadConfig) -> Self {
        Self {
            config,
            heard_speech: false,
            silence_ms: 0,
            elapsed_ms: 0,
        }
    }

    pub fn feed(&mut self, chunk_pcm16: &[u8], chunk_ms: u64) -> bool {
        self.elapsed_ms = self.elapsed_ms.saturating_add(chunk_ms);
        let rms = rms_pcm16(chunk_pcm16);
        if rms >= self.config.speech_rms_threshold {
            self.heard_speech = true;
            self.silence_ms = 0;
        } else if self.heard_speech && rms < self.config.silence_rms_threshold {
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

pub fn record_wav(max_duration_ms: u64) -> io::Result<Vec<u8>> {
    record_wav_with_level(max_duration_ms, VadConfig::default(), |_| {})
}

pub fn record_wav_vad(max_duration_ms: u64, vad_config: VadConfig) -> io::Result<Vec<u8>> {
    record_wav_with_level(max_duration_ms, vad_config, |_| {})
}

pub fn record_wav_with_level<F>(
    max_duration_ms: u64,
    vad_config: VadConfig,
    mut on_rms: F,
) -> io::Result<Vec<u8>>
where
    F: FnMut(f32),
{
    let clamped_ms = max_duration_ms.clamp(1000, 15_000);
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

    let total_bytes =
        usize::try_from((u64::from(avg_bytes_per_sec) * clamped_ms) / 1000).unwrap_or(160_000);
    let mut pcm = vec![0u8; total_bytes];
    let mut header = WAVEHDR {
        lpData: PSTR(pcm.as_mut_ptr()),
        dwBufferLength: u32::try_from(pcm.len()).unwrap_or(0),
        ..Default::default()
    };
    let hdr_size = u32::try_from(size_of::<WAVEHDR>()).unwrap_or(0);

    let prep = unsafe { waveInPrepareHeader(handle, &mut header, hdr_size) };
    if prep != 0 {
        unsafe {
            let _ = waveInClose(handle);
        }
        return Err(io::Error::other(format!(
            "waveInPrepareHeader failed with code {prep}"
        )));
    }
    let add = unsafe { waveInAddBuffer(handle, &mut header, hdr_size) };
    if add != 0 {
        unsafe {
            let _ = waveInUnprepareHeader(handle, &mut header, hdr_size);
            let _ = waveInClose(handle);
        }
        return Err(io::Error::other(format!(
            "waveInAddBuffer failed with code {add}"
        )));
    }
    let start = unsafe { waveInStart(handle) };
    if start != 0 {
        unsafe {
            let _ = waveInUnprepareHeader(handle, &mut header, hdr_size);
            let _ = waveInClose(handle);
        }
        return Err(io::Error::other(format!(
            "waveInStart failed with code {start}"
        )));
    }

    let started = Instant::now();
    let mut tracker = VadTracker::new(vad_config);
    let mut cursor = 0usize;
    let tick_ms = 100u64;
    let bytes_per_tick = ((avg_bytes_per_sec as usize) * (tick_ms as usize)) / 1000;
    while started.elapsed() < Duration::from_millis(clamped_ms) {
        thread::sleep(Duration::from_millis(tick_ms));
        let end = (cursor + bytes_per_tick).min(pcm.len());
        if end > cursor {
            let chunk = &pcm[cursor..end];
            on_rms(rms_pcm16(chunk));
            if tracker.feed(chunk, tick_ms) {
                break;
            }
        }
        cursor = end;
    }

    unsafe {
        let _ = waveInStop(handle);
        let _ = waveInReset(handle);
        let _ = waveInUnprepareHeader(handle, &mut header, hdr_size);
        let _ = waveInClose(handle);
    }

    let recorded_len = usize::try_from(header.dwBytesRecorded)
        .unwrap_or(0)
        .min(pcm.len());
    Ok(encode_pcm_wav(
        &pcm[..recorded_len],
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
