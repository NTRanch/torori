//! WAV file I/O (hound). Mono f32 at the DSP sample rate;
//! multi-channel input is averaged to mono. Files only — this
//! crate has no playback path, per torori standing law.

use crate::{Error, Result};

pub fn read_wav(path: &str) -> Result<(Vec<f32>, u32)> {
    let mut reader = hound::WavReader::open(path)?;
    let spec = reader.spec();
    let ch = spec.channels.max(1) as usize;
    let mut samples: Vec<f32> = Vec::new();
    match spec.sample_format {
        hound::SampleFormat::Float => {
            for s in reader.samples::<f32>() {
                samples.push(s?);
            }
        }
        hound::SampleFormat::Int => {
            let scale = 1.0f32 / (1u64 << (spec.bits_per_sample - 1)) as f32;
            for s in reader.samples::<i32>() {
                samples.push(s? as f32 * scale);
            }
        }
    }
    if ch > 1 {
        let frames = samples.len() / ch;
        let mut mono = vec![0f32; frames];
        for f in 0..frames {
            let mut s = 0f32;
            for c in 0..ch {
                s += samples[f * ch + c];
            }
            mono[f] = s / ch as f32;
        }
        samples = mono;
    }
    Ok((samples, spec.sample_rate))
}

pub fn write_wav(path: &str, x: &[f32], sr: u32) -> Result<()> {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: sr,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut writer = hound::WavWriter::create(path, spec)?;
    for &s in x {
        writer.write_sample(s)?;
    }
    writer.finalize()?;
    Ok(())
}

impl From<hound::Error> for Error {
    fn from(e: hound::Error) -> Self {
        Error::Wav(e)
    }
}
