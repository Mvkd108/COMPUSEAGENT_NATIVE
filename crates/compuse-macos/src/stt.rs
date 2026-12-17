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
    let mut options = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
    if context.is_multilingual() {
        options.set_language(None);
    }
    options.set_print_special(false);
    options.set_print_progress(false);
    options.set_print_realtime(false);
    options.set_print_timestamps(false);
    options.set_no_timestamps(true);
    options.set_no_context(true);
    state
        .full(options, &samples)
        .map_err(|error| error.to_string())?;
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
