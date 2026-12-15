#![allow(unsafe_code)]

use std::io;
use std::thread;
use std::time::Duration;

use windows::Win32::Media::Audio::{
    CALLBACK_NULL, HWAVEIN, WAVE_FORMAT_PCM, WAVE_MAPPER, WAVEFORMATEX, WAVEHDR, waveInAddBuffer,
    waveInClose, waveInOpen, waveInPrepareHeader, waveInReset, waveInStart, waveInStop,
    waveInUnprepareHeader,
};
use windows::core::PSTR;

const SAMPLE_RATE: u32 = 16_000;
const CHANNELS: u16 = 1;
const BITS_PER_SAMPLE: u16 = 16;

pub fn record_wav(duration_ms: u64) -> io::Result<Vec<u8>> {
    let clamped_ms = duration_ms.clamp(500, 15_000);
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

    thread::sleep(Duration::from_millis(clamped_ms));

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
