use std::path::Path;

use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};

use crate::mic::Recording;

const MODEL_RATE: usize = 16_000;

fn resample(samples: &[f32], sample_rate: usize) -> Vec<f32> {
    if sample_rate == MODEL_RATE {
        return samples.to_vec();
    }
    (0..samples.len() * MODEL_RATE / sample_rate)
        .map(|index| {
            let start = index * sample_rate / MODEL_RATE;
            let end = ((index + 1) * sample_rate / MODEL_RATE).max(start + 1);
            samples[start..end].iter().sum::<f32>() / (end - start) as f32
        })
        .collect()
}

pub fn transcribe(recording: &Recording, model: &Path) -> Result<String, String> {
    if recording.sample_rate == 0 || crate::mic::rms(&recording.samples) < 0.001 {
        return Err("No speech detected.".to_owned());
    }
    whisper_rs::install_logging_hooks();
    let samples = resample(&recording.samples, recording.sample_rate as usize);
    if samples.is_empty() {
        return Err("No speech detected.".to_owned());
    }
    let mut config = WhisperContextParameters::default();
    config.use_gpu(false);
    let context = WhisperContext::new_with_params(model, config)
        .map_err(|_| "Could not load the local Whisper model.".to_owned())?;
    let mut state = context.create_state().map_err(|error| error.to_string())?;
    state
        .full(decode_options(context.is_multilingual()), &samples)
        .map_err(|error| error.to_string())?;
    transcript(&state)
}

fn decode_options(multilingual: bool) -> FullParams<'static, 'static> {
    let mut options = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
    if multilingual {
        options.set_language(None);
    }
    options.set_print_special(false);
    options.set_print_progress(false);
    options.set_print_realtime(false);
    options.set_print_timestamps(false);
    options.set_no_timestamps(true);
    options.set_no_context(true);
    options
}

fn transcript(state: &whisper_rs::WhisperState) -> Result<String, String> {
    let text = state
        .as_iter()
        .map(|segment| segment.to_str_lossy().map(|s| s.into_owned()))
        .collect::<Result<String, _>>()
        .map_err(|error| error.to_string())?;
    let text = text.trim();
    if text.is_empty() {
        Err("No speech detected.".to_owned())
    } else {
        Ok(text.to_owned())
    }
}

pub(crate) fn transcribe_configured(recording: &Recording) -> Result<String, String> {
    let model = std::env::var_os("COMPUSE_WHISPER_MODEL")
        .filter(|path| !path.is_empty())
        .ok_or("Set COMPUSE_WHISPER_MODEL to a local Whisper model for offline transcription.")?;
    transcribe(recording, Path::new(&model))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;
    use std::time::{Duration, Instant};

    #[test]
    fn resamples_48_khz_and_rejects_silence() {
        assert_eq!(resample(&[0., 1., 2., 3., 4., 5.], 48_000), [1., 4.]);
        let silent = Recording {
            samples: vec![0.; 1024],
            sample_rate: 48_000,
        };
        assert_eq!(
            transcribe(&silent, Path::new("unused")).unwrap_err(),
            "No speech detected."
        );
    }

    #[test]
    #[ignore = "requires the English fixture clip converted to f32le PCM at 16 kHz and a local Whisper model"]
    fn whisper_decode_thread_probe() {
        let clip = std::env::var_os("COMPUSE_WHISPER_PCM").unwrap();
        let bytes = std::fs::read(clip).unwrap();
        assert!(!bytes.is_empty() && bytes.len().is_multiple_of(4));
        let samples: Vec<f32> = bytes
            .chunks_exact(4)
            .map(|sample| f32::from_le_bytes(sample.try_into().unwrap()))
            .collect();
        let model = std::env::var_os("COMPUSE_WHISPER_MODEL").unwrap();
        whisper_rs::install_logging_hooks();
        let mut config = WhisperContextParameters::default();
        config.use_gpu(false);
        let context = WhisperContext::new_with_params(Path::new(&model), config).unwrap();
        let configurations = [None, Some(2), Some(8)];
        let mut times = [const { Vec::new() }; 3];
        for trial in 0..5 {
            for offset in 0..configurations.len() {
                let slot = (trial + offset) % configurations.len();
                let mut state = context.create_state().unwrap();
                let mut options = decode_options(context.is_multilingual());
                if let Some(threads) = configurations[slot] {
                    options.set_n_threads(threads);
                }
                let start = Instant::now();
                state.full(options, &samples).unwrap();
                times[slot].push(start.elapsed().as_secs_f64() * 1000.);
                let words = transcript(&state).unwrap().to_ascii_lowercase();
                let words: Vec<_> = words
                    .split(|ch: char| !ch.is_alphanumeric())
                    .filter(|word| !word.is_empty())
                    .collect();
                assert!(
                    words
                        == [
                            "the", "quick", "brown", "fox", "jumps", "over", "the", "lazy", "dog"
                        ],
                    "unexpected fixture words for threads={:?}, trial={trial}",
                    configurations[slot]
                );
            }
        }
        for (threads, timings) in configurations.into_iter().zip(&times) {
            let mut sorted = timings.clone();
            sorted.sort_by(f64::total_cmp);
            println!(
                "threads={threads:?} decode_ms={timings:.2?} median_ms={:.2} correct=5/5",
                sorted[2]
            );
        }
    }

    #[test]
    #[ignore = "requires BlackHole and local paths for a say clip and a Whisper model"]
    fn transcribes_a_synthesized_loopback_clip_offline() {
        let clip = std::env::var_os("COMPUSE_LOOPBACK_CLIP").unwrap();
        let mut playback = None;
        let recording = crate::mic::record(
            Duration::from_secs(3),
            || {
                playback = Some(Command::new("/usr/bin/afplay").arg(clip).spawn().unwrap());
            },
            |_, _| {},
        )
        .unwrap();
        assert!(playback.unwrap().wait().unwrap().success());
        let start = Instant::now();
        let transcript = transcribe_configured(&recording).unwrap();
        let expected = std::env::var("COMPUSE_LOOPBACK_EXPECTED")
            .unwrap_or_else(|_| "quick brown fox".to_owned());
        assert!(transcript.to_lowercase().contains(&expected));
        println!(
            "Local Whisper model load and recognition ms: {:.2}",
            start.elapsed().as_secs_f64() * 1000.
        );
    }
}
