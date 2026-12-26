//! torori-enhance — speech enhancement for the torori workspace.
//!
//! A clean-room build of the DeepFilterNet3 architecture class
//! (ERB-band gains + deep filtering over a 48 kHz STFT), adopted by
//! the speech-enhancement study of 2026-12-19 (ADOPT with the
//! Prima qualification). Weights are estate-trained only: no
//! upstream code and no upstream weights are used anywhere.
//!
//! Torori standing law applies: files + metrics only. This crate
//! contains no audio playback path.

pub mod audio;
pub mod dsp;
pub mod metrics;
pub mod model;
pub mod train;

use candle_core::{Device, Tensor};

#[derive(Debug)]
pub enum Error {
    Candle(candle_core::Error),
    Io(std::io::Error),
    Wav(hound::Error),
    Json(serde_json::Error),
    Msg(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Candle(e) => write!(f, "candle: {e}"),
            Error::Io(e) => write!(f, "io: {e}"),
            Error::Wav(e) => write!(f, "wav: {e}"),
            Error::Json(e) => write!(f, "json: {e}"),
            Error::Msg(m) => write!(f, "{m}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<candle_core::Error> for Error {
    fn from(e: candle_core::Error) -> Self {
        Error::Candle(e)
    }
}
impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e)
    }
}
impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Error::Json(e)
    }
}

pub type Result<T> = std::result::Result<T, Error>;

/// Load a trained model directory (weights.safetensors +
/// config.json) onto `device`.
pub fn load_model(dir: &str, device: &Device) -> Result<(model::Net, model::ModelConfig)> {
    let cfg_text = std::fs::read_to_string(format!("{dir}/config.json"))?;
    let cfg: model::ModelConfig = serde_json::from_str(&cfg_text)?;
    if cfg.sr != dsp::SR || cfg.fft != dsp::FFT || cfg.n_erb != dsp::N_ERB || cfg.n_df != dsp::N_DF
    {
        return Err(Error::Msg(format!(
            "weights config does not match the DSP of record: {cfg:?}"
        )));
    }
    let bank = dsp::ErbBank::new();
    let vb = unsafe {
        candle_nn::VarBuilder::from_mmaped_safetensors(
            &[format!("{dir}/weights.safetensors")],
            model::dtype(),
            device,
        )?
    };
    let net = model::Net::new(vb, &cfg, &bank)?;
    Ok((net, cfg))
}

/// Enhance one waveform end to end (STFT -> features -> network ->
/// gains/DF -> iSTFT). Deterministic on CPU.
pub fn enhance_waveform(
    net: &model::Net,
    bank: &dsp::ErbBank,
    x: &[f32],
    device: &Device,
) -> Result<Vec<f32>> {
    let spec = dsp::stft(x);
    let frames = dsp::n_frames(x.len());
    let feat = dsp::features(&spec, frames, bank);
    let feat_t = Tensor::from_vec(feat, (1, frames, dsp::FEAT_DIM), device)?;
    let spec_t = Tensor::from_vec(spec, (1, frames, dsp::N_BINS, 2), device)?;
    let out = net.forward(&feat_t)?;
    let enh = net.apply(&spec_t, &out)?;
    let enh_vec: Vec<f32> = enh.squeeze(0)?.flatten_all()?.to_vec1()?;
    Ok(dsp::istft(&enh_vec, x.len()))
}
