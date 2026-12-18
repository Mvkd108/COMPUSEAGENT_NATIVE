use std::sync::mpsc;
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, SizedSample, Stream};

pub struct Recording {
    pub samples: Vec<f32>,
    pub sample_rate: u32,
}

struct Block {
    samples: Vec<f32>,
    captured_at: Instant,
}

pub(crate) fn rms(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        0.
    } else {
        (samples.iter().map(|sample| sample * sample).sum::<f32>() / samples.len() as f32).sqrt()
    }
}

pub(crate) fn voice_active(rms: f32) -> bool {
    rms.is_finite() && rms >= 0.015
}

#[derive(Default)]
pub(crate) struct VoiceEndpoint {
    speech: Duration,
    silence: Duration,
    peak_rms: f32,
}

impl VoiceEndpoint {
    pub(crate) fn observe(&mut self, rms: f32, duration: Duration) -> bool {
        let active = if self.speech.is_zero() {
            voice_active(rms)
        } else {
            let release_threshold = (self.peak_rms * 0.05).clamp(0.002, 0.005);
            rms.is_finite() && rms >= release_threshold
        };
        if active {
            self.peak_rms = self.peak_rms.max(rms);
            self.speech += duration;
            self.silence = Duration::ZERO;
        } else if !self.speech.is_zero() {
            self.silence += duration;
            if self.silence >= Duration::from_millis(600) {
                if self.speech >= Duration::from_millis(150) {
                    return true;
                }
                *self = Self::default();
            }
        }
        false
    }
}

fn mono<T: Sample>(input: &[T], channels: usize) -> Vec<f32>
where
    f32: FromSample<T>,
{
    input
        .chunks_exact(channels)
        .map(|frame| {
            frame
                .iter()
                .map(|&sample| sample.to_sample::<f32>())
                .sum::<f32>()
                / channels as f32
        })
        .collect()
}

fn stream<T: SizedSample>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    samples: mpsc::SyncSender<Block>,
    errors: mpsc::SyncSender<String>,
) -> Result<Stream, String>
where
    f32: FromSample<T>,
{
    let channels = usize::from(config.channels);
    device
        .build_input_stream(
            config,
            move |input: &[T], info| {
                let now = Instant::now();
                let stamp = info.timestamp();
                let captured_at = now
                    .checked_sub(stamp.callback.duration_since(stamp.capture))
                    .unwrap_or(now);
                let _ = samples.try_send(Block {
                    samples: mono(input, channels),
                    captured_at,
                });
            },
            move |error| {
                let _ = errors.try_send(error.to_string());
            },
            None,
        )
        .map_err(|error| error.to_string())
}

pub fn record(
    duration: Duration,
    started: impl FnOnce(),
    mut on_block: impl FnMut(&[f32], Instant),
) -> Result<Recording, String> {
    record_until(duration, started, |samples, captured_at, _| {
        on_block(samples, captured_at);
        false
    })
}

fn record_until(
    duration: Duration,
    started: impl FnOnce(),
    mut should_end: impl FnMut(&[f32], Instant, u32) -> bool,
) -> Result<Recording, String> {
    let device = cpal::default_host()
        .default_input_device()
        .ok_or("No audio input device. Check System Settings > Sound > Input.")?;
    let supported = device
        .default_input_config()
        .map_err(|error| error.to_string())?;
    let mut config = supported.config();
    if let cpal::SupportedBufferSize::Range { min, max } = supported.buffer_size() {
        config.buffer_size = cpal::BufferSize::Fixed(1024_u32.clamp(*min, *max));
    }
    if config.channels == 0 || config.sample_rate == 0 {
        return Err("Invalid microphone input format.".to_owned());
    }
    let sample_rate = config.sample_rate;
    let (send, receive) = mpsc::sync_channel(32);
    let (errors, error) = mpsc::sync_channel(1);
    let stream = match supported.sample_format() {
        SampleFormat::F32 => stream::<f32>(&device, config, send, errors),
        SampleFormat::I16 => stream::<i16>(&device, config, send, errors),
        SampleFormat::U16 => stream::<u16>(&device, config, send, errors),
        format => Err(format!("Unsupported microphone sample format: {format}")),
    }?;
    stream.play().map_err(|error| error.to_string())?;
    let first = receive.recv_timeout(Duration::from_secs(2)).map_err(|_| {
        error.try_recv().unwrap_or_else(|_| {
            "No microphone audio received. Check microphone permission.".to_owned()
        })
    })?;
    let duration = duration.min(Duration::from_secs(15));
    let deadline = Instant::now() + duration;
    let limit = (duration.as_secs_f64() * f64::from(sample_rate)) as usize;
    let mut samples = Vec::with_capacity(limit);
    started();
    let mut pending = Some(first);
    loop {
        let block = pending.take().or_else(|| {
            let remaining = deadline.saturating_duration_since(Instant::now());
            receive.recv_timeout(remaining).ok()
        });
        let Some(block) = block else {
            break;
        };
        let audio = &block.samples[..block.samples.len().min(limit - samples.len())];
        let end = should_end(audio, block.captured_at, sample_rate);
        samples.extend_from_slice(audio);
        if end || samples.len() == limit || Instant::now() >= deadline {
            break;
        }
    }
    Ok(Recording {
        samples,
        sample_rate,
    })
}

pub(crate) fn record_with_screen(
    duration: Duration,
    mut should_end: impl FnMut(&[f32], Duration) -> bool,
) -> (
    Result<Recording, String>,
    Option<crate::capture::CapturedFrame>,
) {
    let pid = crate::MacBackend::attach_frontmost()
        .ok()
        .map(|app| app.pid());
    std::thread::scope(|scope| {
        let mut capture = None;
        let audio = record_until(
            duration,
            || {
                capture = pid.map(|pid| {
                    scope.spawn(move || {
                        crate::capture::capture_window(
                            &mut crate::MacBackend::attach(pid).ok()?,
                            Some(768),
                            None,
                        )
                        .ok()
                    })
                });
            },
            |samples, _, rate| {
                let duration = Duration::from_secs_f64(samples.len() as f64 / f64::from(rate));
                should_end(samples, duration)
            },
        );
        (
            audio,
            capture.and_then(|capture| capture.join().ok().flatten()),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn downmixes_complete_frames_to_mono() {
        assert_eq!(mono(&[0.25_f32, 0.75, -1., 1., 0.5], 2), [0.5, 0.]);
        assert_eq!(mono(&[i16::MIN, 0], 1), [-1., 0.]);
    }

    #[test]
    fn endpoint_ignores_leading_silence_and_short_noise() {
        let mut endpoint = VoiceEndpoint::default();
        assert!(!endpoint.observe(0., Duration::from_secs(1)));
        assert!(!endpoint.observe(0.1, Duration::from_millis(80)));
        assert!(!endpoint.observe(0., Duration::from_millis(600)));
        assert!(!endpoint.observe(0.1, Duration::from_millis(80)));
        assert!(!endpoint.observe(f32::NAN, Duration::from_millis(600)));
    }

    #[test]
    fn endpoint_waits_for_trailing_silence_after_speech() {
        let mut endpoint = VoiceEndpoint::default();
        assert!(!endpoint.observe(0.03, Duration::from_millis(100)));
        assert!(!endpoint.observe(0., Duration::from_millis(550)));
        assert!(!endpoint.observe(0.03, Duration::from_millis(50)));
        assert!(!endpoint.observe(0., Duration::from_millis(599)));
        assert!(endpoint.observe(0., Duration::from_millis(1)));
    }

    #[test]
    fn endpoint_preserves_quiet_speech_after_a_loud_onset() {
        let mut endpoint = VoiceEndpoint::default();
        assert!(!endpoint.observe(0.1, Duration::from_millis(150)));
        for _ in 0..8 {
            assert!(!endpoint.observe(0.008, Duration::from_millis(100)));
        }
        assert!(!endpoint.observe(0.001, Duration::from_millis(599)));
        assert!(endpoint.observe(0., Duration::from_millis(1)));
    }

    #[test]
    #[ignore = "requires BlackHole as default input and output, a foreground window and screen permissions"]
    fn loopback_records_while_capturing_the_front_window() {
        let clip = std::env::var_os("COMPUSE_LOOPBACK_CLIP").unwrap();
        let mut playback = std::process::Command::new("/usr/bin/afplay")
            .arg(clip)
            .spawn()
            .unwrap();
        let start = Instant::now();
        let (audio, screenshot) = record_with_screen(Duration::from_secs(2), |_, _| false);
        let audio = audio.unwrap();
        assert!(screenshot.is_some());
        assert!(audio.samples.iter().any(|sample| sample.abs() > 0.02));
        assert!(playback.wait().unwrap().success());
        println!(
            "Loopback capture and foreground PNG: {} mono samples at {} Hz, recording_ms={:.2}",
            audio.samples.len(),
            audio.sample_rate,
            start.elapsed().as_secs_f64() * 1000.
        );
    }
}
