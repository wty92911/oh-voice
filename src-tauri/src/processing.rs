use hound::{SampleFormat, WavReader, WavSpec, WavWriter};
use rubato::{
    Resampler, SincFixedIn, SincInterpolationParameters, SincInterpolationType, WindowFunction,
};
use std::path::Path;

/// Audio processing constants
pub const TARGET_SAMPLE_RATE: u32 = 16000;
pub const TARGET_CHANNELS: u16 = 1;
pub const TARGET_BITS_PER_SAMPLE: u16 = 16;

/// Minimum RMS threshold for valid audio (silence detection)
pub const MIN_RMS_THRESHOLD: f32 = 0.005;

/// Minimum duration in seconds
pub const MIN_DURATION_SECS: f32 = 0.5;

/// Maximum duration in seconds (to stay under API limit with margin)
/// At 16kHz mono 16-bit: ~32KB/sec, base64 adds 33% -> ~43KB/sec
/// 10MB limit / 43KB/sec ~= 230 seconds, use 55s for safety margin
pub const MAX_DURATION_SECS: f32 = 55.0;

/// Result of audio validation
#[derive(Debug, Clone, PartialEq)]
pub enum AudioValidation {
    Valid,
    TooShort(f32),  // actual duration
    TooQuiet(f32),  // actual RMS
    Truncated(f32), // truncated to this duration
}

/// Process audio file: downsample to 16kHz mono 16-bit
/// Returns the validation result
pub fn process_audio_file(
    input_path: &Path,
    output_path: &Path,
) -> Result<AudioValidation, anyhow::Error> {
    let mut reader = WavReader::open(input_path)?;
    let spec = reader.spec();

    println!(
        "Input audio: {}Hz, {} channels, {} bits",
        spec.sample_rate, spec.channels, spec.bits_per_sample
    );

    let samples: Vec<f32> = match spec.sample_format {
        SampleFormat::Float => reader.samples::<f32>().filter_map(|s| s.ok()).collect(),
        SampleFormat::Int => {
            let max_val = (1i32 << (spec.bits_per_sample - 1)) as f32;
            reader
                .samples::<i32>()
                .filter_map(|s| s.ok())
                .map(|s| s as f32 / max_val)
                .collect()
        }
    };

    if samples.is_empty() {
        return Err(anyhow::anyhow!("Empty audio file"));
    }

    let mono_samples: Vec<f32> = if spec.channels > 1 {
        samples
            .chunks(spec.channels as usize)
            .map(|chunk| chunk.iter().sum::<f32>() / chunk.len() as f32)
            .collect()
    } else {
        samples
    };

    let duration_secs = mono_samples.len() as f32 / spec.sample_rate as f32;

    if duration_secs < MIN_DURATION_SECS {
        return Ok(AudioValidation::TooShort(duration_secs));
    }

    let (truncated_samples, was_truncated) = if duration_secs > MAX_DURATION_SECS {
        let max_samples = (MAX_DURATION_SECS * spec.sample_rate as f32) as usize;
        (mono_samples[..max_samples].to_vec(), true)
    } else {
        (mono_samples, false)
    };

    let rms = calculate_rms(&truncated_samples);
    println!("Audio RMS: {:.6}", rms);

    if rms < MIN_RMS_THRESHOLD {
        return Ok(AudioValidation::TooQuiet(rms));
    }

    let resampled = if spec.sample_rate != TARGET_SAMPLE_RATE {
        resample(&truncated_samples, spec.sample_rate, TARGET_SAMPLE_RATE)?
    } else {
        truncated_samples
    };

    let out_spec = WavSpec {
        channels: TARGET_CHANNELS,
        sample_rate: TARGET_SAMPLE_RATE,
        bits_per_sample: TARGET_BITS_PER_SAMPLE,
        sample_format: SampleFormat::Int,
    };

    let mut writer = WavWriter::create(output_path, out_spec)?;

    for sample in &resampled {
        let clamped = sample.clamp(-1.0, 1.0);
        let int_sample = (clamped * 32767.0) as i16;
        writer.write_sample(int_sample)?;
    }

    writer.finalize()?;

    let output_duration = resampled.len() as f32 / TARGET_SAMPLE_RATE as f32;
    println!(
        "Output audio: {}Hz mono 16-bit, {:.2}s",
        TARGET_SAMPLE_RATE, output_duration
    );

    if was_truncated {
        Ok(AudioValidation::Truncated(MAX_DURATION_SECS))
    } else {
        Ok(AudioValidation::Valid)
    }
}

/// Calculate RMS (Root Mean Square) of audio samples
fn calculate_rms(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum_squares: f32 = samples.iter().map(|s| s * s).sum();
    (sum_squares / samples.len() as f32).sqrt()
}

/// Resample audio using high-quality sinc interpolation
fn resample(samples: &[f32], from_rate: u32, to_rate: u32) -> Result<Vec<f32>, anyhow::Error> {
    let params = SincInterpolationParameters {
        sinc_len: 256,
        f_cutoff: 0.95,
        interpolation: SincInterpolationType::Linear,
        oversampling_factor: 256,
        window: WindowFunction::BlackmanHarris2,
    };

    let ratio = to_rate as f64 / from_rate as f64;

    let mut resampler = SincFixedIn::<f32>::new(
        ratio,
        2.0, // max relative ratio (for variable rate, not used here)
        params,
        samples.len(),
        1, // mono
    )?;

    let waves_in = vec![samples.to_vec()];
    let waves_out = resampler.process(&waves_in, None)?;

    Ok(waves_out.into_iter().next().unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_rms_calculation() {
        let samples = vec![0.5, -0.5, 0.5, -0.5];
        let rms = calculate_rms(&samples);
        assert!((rms - 0.5).abs() < 0.001);
    }

    #[test]
    fn test_silence_detection() {
        let samples = vec![0.001, -0.001, 0.001, -0.001];
        let rms = calculate_rms(&samples);
        assert!(rms < MIN_RMS_THRESHOLD);
    }
}
