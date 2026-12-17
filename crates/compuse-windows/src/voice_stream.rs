#![allow(unsafe_code)]

use std::cell::UnsafeCell;
use std::collections::VecDeque;
use std::io;
use std::ptr::addr_of;

use windows::Win32::Media::Audio::{
    CALLBACK_NULL, HWAVEIN, HWAVEOUT, WAVE_FORMAT_PCM, WAVE_MAPPER, WAVEFORMATEX, WAVEHDR,
    WHDR_DONE, waveInAddBuffer, waveInClose, waveInOpen, waveInPrepareHeader, waveInReset,
    waveInStart, waveInUnprepareHeader, waveOutClose, waveOutOpen, waveOutPrepareHeader,
    waveOutReset, waveOutUnprepareHeader, waveOutWrite,
};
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
    header: Box<UnsafeCell<AlignedHeader>>,
}

#[repr(C, align(8))]
struct AlignedHeader(WAVEHDR);

impl Buffer {
    fn new(mut data: Vec<u8>) -> Self {
        let header = Box::new(UnsafeCell::new(AlignedHeader(WAVEHDR {
            lpData: PSTR(data.as_mut_ptr()),
            dwBufferLength: data.len() as u32,
            ..Default::default()
        })));
        Self { data, header }
    }

    fn header(&self) -> *mut WAVEHDR {
        self.header.get().cast()
    }

    fn done(&self) -> bool {
        unsafe { addr_of!((*self.header()).dwFlags).read_volatile() & WHDR_DONE != 0 }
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
                    None,
                    None,
                    CALLBACK_NULL,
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
        let recorded = unsafe { addr_of!((*buffer.header()).dwBytesRecorded).read_volatile() };
        let len = (recorded as usize).min(buffer.data.len()) & !1;
        let pcm = buffer.data[..len].to_vec();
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
        for buffer in self.buffers.drain(..) {
            if unsafe { waveInUnprepareHeader(self.device, buffer.header(), HEADER_SIZE) } != 0 {
                std::mem::forget(buffer);
            }
        }
        unsafe { waveInClose(self.device) };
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
                    None,
                    None,
                    CALLBACK_NULL,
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
        for buffer in self.buffers.drain(..) {
            if unsafe { waveOutUnprepareHeader(self.device, buffer.header(), HEADER_SIZE) } != 0 {
                std::mem::forget(buffer);
            }
        }
        unsafe { waveOutClose(self.device) };
    }
}
