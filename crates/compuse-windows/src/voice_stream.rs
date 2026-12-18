#![allow(unsafe_code)]

use std::cell::UnsafeCell;
use std::collections::VecDeque;
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};

use windows::Win32::Media::Audio::{
    CALLBACK_FUNCTION, HWAVEIN, HWAVEOUT, WAVE_FORMAT_PCM, WAVE_MAPPER, WAVEFORMATEX, WAVEHDR,
    waveInAddBuffer, waveInClose, waveInOpen, waveInPrepareHeader, waveInReset, waveInStart,
    waveInUnprepareHeader, waveOutClose, waveOutOpen, waveOutPrepareHeader, waveOutReset,
    waveOutUnprepareHeader, waveOutWrite,
};
use windows::Win32::Media::{MM_WIM_DATA, MM_WOM_DONE};
use windows::core::PSTR;

pub const SAMPLE_RATE: u32 = 24_000;
const HEADER_SIZE: u32 = size_of::<WAVEHDR>() as u32;
const CHUNK_BYTES: usize = SAMPLE_RATE as usize / 10 * 2;

fn format() -> WAVEFORMATEX {
    WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_PCM as u16,
        nChannels: 1,
        nSamplesPerSec: SAMPLE_RATE,
        nAvgBytesPerSec: SAMPLE_RATE * 2,
        nBlockAlign: 2,
        wBitsPerSample: 16,
        cbSize: 0,
    }
}

fn check(code: u32, operation: &str) -> io::Result<()> {
    if code != 0 {
        return Err(io::Error::other(format!("{operation} failed ({code})")));
    }
    Ok(())
}

struct Buffer {
    data: Vec<u8>,
    state: Box<UnsafeCell<BufferState>>,
}

#[repr(C, align(8))]
struct BufferState {
    header: WAVEHDR,
    complete: AtomicBool,
}

extern "system" fn wave_callback(_: usize, message: u32, _: usize, param: usize, _: usize) {
    if matches!(message, MM_WIM_DATA | MM_WOM_DONE) {
        let state = param as *const BufferState;
        unsafe { &(*state).complete }.store(true, Ordering::Release);
    }
}

impl Buffer {
    fn new(mut data: Vec<u8>) -> Self {
        let state = Box::new(UnsafeCell::new(BufferState {
            header: WAVEHDR {
                lpData: PSTR(data.as_mut_ptr()),
                dwBufferLength: data.len() as u32,
                ..Default::default()
            },
            complete: AtomicBool::new(false),
        }));
        Self { data, state }
    }

    fn header(&self) -> *mut WAVEHDR {
        self.state.get().cast()
    }

    fn completion(&self) -> &AtomicBool {
        unsafe { &(*self.state.get()).complete }
    }

    fn done(&self) -> bool {
        self.completion().load(Ordering::Acquire)
    }
}

pub struct Microphone {
    device: HWAVEIN,
    buffers: VecDeque<Buffer>,
}

impl Microphone {
    pub fn start() -> io::Result<Self> {
        let mut device = HWAVEIN::default();
        check(
            unsafe {
                waveInOpen(
                    Some(&mut device),
                    WAVE_MAPPER,
                    &format(),
                    Some(wave_callback as *const () as usize),
                    None,
                    CALLBACK_FUNCTION,
                )
            },
            "waveInOpen",
        )?;
        let mut mic = Self {
            device,
            buffers: VecDeque::new(),
        };
        for _ in 0..3 {
            let buffer = Buffer::new(vec![0; CHUNK_BYTES]);
            check(
                unsafe { waveInPrepareHeader(device, buffer.header(), HEADER_SIZE) },
                "waveInPrepareHeader",
            )?;
            mic.buffers.push_back(buffer);
            let header = mic.buffers.back().expect("queued buffer").header();
            check(
                unsafe { waveInAddBuffer(device, header, HEADER_SIZE) },
                "waveInAddBuffer",
            )?;
        }
        check(unsafe { waveInStart(device) }, "waveInStart")?;
        Ok(mic)
    }

    pub fn next_chunk(&mut self) -> io::Result<Option<Vec<u8>>> {
        if !self.buffers.front().is_some_and(Buffer::done) {
            return Ok(None);
        }
        let buffer = self.buffers.front().expect("completed buffer");
        let recorded = unsafe { (*buffer.header()).dwBytesRecorded };
        let len = (recorded as usize).min(buffer.data.len()) & !1;
        let pcm = buffer.data[..len].to_vec();
        buffer.completion().store(false, Ordering::Relaxed);
        check(
            unsafe { waveInAddBuffer(self.device, buffer.header(), HEADER_SIZE) },
            "waveInAddBuffer",
        )?;
        self.buffers.rotate_left(1);
        Ok(Some(pcm))
    }
}

impl Drop for Microphone {
    fn drop(&mut self) {
        unsafe { waveInReset(self.device) };
        let mut released = true;
        for buffer in &self.buffers {
            released &=
                unsafe { waveInUnprepareHeader(self.device, buffer.header(), HEADER_SIZE) } == 0;
        }
        if unsafe { waveInClose(self.device) } != 0 || !released {
            std::mem::forget(std::mem::take(&mut self.buffers));
        }
    }
}

pub struct Speaker {
    device: HWAVEOUT,
    buffers: VecDeque<Buffer>,
}

impl Speaker {
    pub fn open() -> io::Result<Self> {
        let mut device = HWAVEOUT::default();
        check(
            unsafe {
                waveOutOpen(
                    Some(&mut device),
                    WAVE_MAPPER,
                    &format(),
                    Some(wave_callback as *const () as usize),
                    None,
                    CALLBACK_FUNCTION,
                )
            },
            "waveOutOpen",
        )?;
        Ok(Self {
            device,
            buffers: VecDeque::new(),
        })
    }

    pub fn enqueue(&mut self, pcm: Vec<u8>) -> io::Result<()> {
        let buffer = Buffer::new(pcm);
        check(
            unsafe { waveOutPrepareHeader(self.device, buffer.header(), HEADER_SIZE) },
            "waveOutPrepareHeader",
        )?;
        self.buffers.push_back(buffer);
        let header = self.buffers.back().expect("queued buffer").header();
        check(
            unsafe { waveOutWrite(self.device, header, HEADER_SIZE) },
            "waveOutWrite",
        )
    }

    pub fn idle(&mut self) -> io::Result<bool> {
        while self.buffers.front().is_some_and(Buffer::done) {
            let buffer = self.buffers.front().expect("completed buffer");
            check(
                unsafe { waveOutUnprepareHeader(self.device, buffer.header(), HEADER_SIZE) },
                "waveOutUnprepareHeader",
            )?;
            self.buffers.pop_front();
        }
        Ok(self.buffers.is_empty())
    }
}

impl Drop for Speaker {
    fn drop(&mut self) {
        unsafe { waveOutReset(self.device) };
        let mut released = true;
        for buffer in &self.buffers {
            released &=
                unsafe { waveOutUnprepareHeader(self.device, buffer.header(), HEADER_SIZE) } == 0;
        }
        if unsafe { waveOutClose(self.device) } != 0 || !released {
            std::mem::forget(std::mem::take(&mut self.buffers));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn completion_is_published_for_the_returned_buffer_only() {
        let first = Buffer::new(vec![0; CHUNK_BYTES]);
        let second = Buffer::new(vec![0; CHUNK_BYTES]);
        wave_callback(0, MM_WIM_DATA, 0, second.header() as usize, 0);
        assert!(!first.done());
        assert!(second.done());
        wave_callback(0, MM_WOM_DONE, 0, first.header() as usize, 0);
        assert!(first.done());
    }
}
