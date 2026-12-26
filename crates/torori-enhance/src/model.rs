//! The enhancement network: a clean-room instantiation of the
//! DeepFilterNet3 architecture class adopted by the study — an
//! ERB-band gain stage and a deep-filtering stage over the 48 kHz
//! STFT of record, driven by a recurrent encoder. No upstream code
//! or weights; the weights are trained in this crate (`train` verb)
//! on estate + CC-BY data only.
//!
//! Structure (per frame, features from `dsp::features`):
//!   MLP 224 -> H (GELU) + residual MLP block -> GRU(H) over time
//!   heads: ERB gains (32, sigmoid, floored), DF coefficients
//!   (96 bins x 5 taps x (re, im), tanh-bounded), alpha (1, sigmoid)
//!   gating the deep-filter contribution per frame (the LSNR role:
//!   alpha near 0 keeps the ERB-stage signal untouched in the DF
//!   band, which is the structural answer to over-suppression).

use candle_core::{DType, Device, Result, Tensor};
use candle_nn::{Linear, Module, VarBuilder, linear};
use serde::{Deserialize, Serialize};

use crate::dsp::{DF_ORDER, FEAT_DIM, GAIN_FLOOR, N_BINS, N_DF, N_ERB};

pub const HIDDEN: usize = 256;
pub const DF_COEF_SCALE: f32 = 1.5;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelConfig {
    pub sr: u32,
    pub fft: usize,
    pub hop: usize,
    pub n_erb: usize,
    pub n_df: usize,
    pub df_order: usize,
    pub df_lookahead: usize,
    pub comp: f32,
    pub gain_floor: f32,
    pub hidden: usize,
    pub feat_mean: Vec<f32>,
    pub feat_std: Vec<f32>,
}

impl ModelConfig {
    pub fn new(feat_mean: Vec<f32>, feat_std: Vec<f32>) -> Self {
        ModelConfig {
            sr: crate::dsp::SR,
            fft: crate::dsp::FFT,
            hop: crate::dsp::HOP,
            n_erb: N_ERB,
            n_df: N_DF,
            df_order: DF_ORDER,
            df_lookahead: crate::dsp::DF_LOOKAHEAD,
            comp: crate::dsp::COMP,
            gain_floor: GAIN_FLOOR,
            hidden: HIDDEN,
            feat_mean,
            feat_std,
        }
    }
}

pub struct Net {
    in_lin: Linear,
    res_lin: Linear,
    gru_in: Linear,
    gru_rec: Linear,
    head_g: Linear,
    head_df: Linear,
    head_a: Linear,
    feat_mean: Tensor,
    feat_std: Tensor,
    erb_w: Tensor,     // (1, N_ERB, N_BINS), pre-broadcast for matmul
    bin_denom: Tensor, // (N_BINS)
}

pub struct NetOut {
    /// ERB gains after flooring, (B, T, N_ERB)
    pub gains: Tensor,
    /// DF coefficients, (B, T, N_DF, DF_ORDER, 2)
    pub df: Tensor,
    /// DF gate, (B, T, 1)
    pub alpha: Tensor,
}

impl Net {
    pub fn new(vb: VarBuilder, cfg: &ModelConfig, bank: &crate::dsp::ErbBank) -> Result<Self> {
        let dev = vb.device();
        let in_lin = linear(FEAT_DIM, HIDDEN, vb.pp("in_lin"))?;
        let res_lin = linear(HIDDEN, HIDDEN, vb.pp("res_lin"))?;
        let gru_in = linear(HIDDEN, 3 * HIDDEN, vb.pp("gru_in"))?;
        let gru_rec = linear(HIDDEN, 3 * HIDDEN, vb.pp("gru_rec"))?;
        let head_g = linear(HIDDEN, N_ERB, vb.pp("head_g"))?;
        let head_df = linear(HIDDEN, N_DF * DF_ORDER * 2, vb.pp("head_df"))?;
        let head_a = linear(HIDDEN, 1, vb.pp("head_a"))?;
        let feat_mean = Tensor::from_vec(cfg.feat_mean.clone(), (1, 1, FEAT_DIM), dev)?;
        let feat_std = Tensor::from_vec(cfg.feat_std.clone(), (1, 1, FEAT_DIM), dev)?;
        let erb_w = Tensor::from_vec(bank.weights.clone(), (1, N_ERB, N_BINS), dev)?;
        let bin_denom = Tensor::from_vec(bank.bin_denom.clone(), (N_BINS,), dev)?;
        Ok(Net {
            in_lin,
            res_lin,
            gru_in,
            gru_rec,
            head_g,
            head_df,
            head_a,
            feat_mean,
            feat_std,
            erb_w,
            bin_denom,
        })
    }

    /// feat: (B, T, FEAT_DIM) raw features from `dsp::features`.
    pub fn forward(&self, feat: &Tensor) -> Result<NetOut> {
        let (b, t, _) = feat.dims3()?;
        // Standardised features clamped to +-8: a feature dim
        // whose std is small in the standardisation sample (e.g.
        // a band silent in natural speech but present in TTS)
        // would otherwise produce extreme activations on its
        // first unlike batch.
        let x = feat
            .broadcast_sub(&self.feat_mean)?
            .broadcast_div(&self.feat_std)?
            .clamp(-8.0, 8.0)?;
        let h = self.in_lin.forward(&x)?.gelu()?;
        let h = (&h + self.res_lin.forward(&h.gelu()?)?)?;
        let hseq = self.gru_seq(&h)?; // (B, T, H)
        let g = sigmoid(&self.head_g.forward(&hseq)?)?;
        let gains = g.affine(1.0 - GAIN_FLOOR as f64, GAIN_FLOOR as f64)?;
        let df = (self.head_df.forward(&hseq)?.tanh()? * DF_COEF_SCALE as f64)?
            .reshape((b, t, N_DF, DF_ORDER, 2))?;
        let alpha = sigmoid(&self.head_a.forward(&hseq)?)?;
        Ok(NetOut { gains, df, alpha })
    }

    /// Hand-rolled GRU over time (PyTorch gate order r, z, n).
    /// candle-nn's GRU routes its gates through candle_nn::ops::
    /// sigmoid, which has no CUDA kernel in candle 0.11; this
    /// implementation uses only matmul + the composed sigmoid /
    /// tanh below, so the training path runs on CUDA unchanged.
    fn gru_seq(&self, x: &Tensor) -> Result<Tensor> {
        let (b, t, _) = x.dims3()?;
        let dev = x.device();
        let mut h = Tensor::zeros((b, HIDDEN), candle_core::DType::F32, dev)?;
        // Input projections for all timesteps in one batched
        // matmul; only the recurrent projection is per-step.
        let gi_all = self.gru_in.forward(x)?;
        let mut steps: Vec<Tensor> = Vec::with_capacity(t);
        for i in 0..t {
            let gi = gi_all.narrow(1, i, 1)?.squeeze(1)?.contiguous()?;
            let gh = self.gru_rec.forward(&h)?;
            let gi_r = gi.narrow(1, 0, HIDDEN)?;
            let gi_z = gi.narrow(1, HIDDEN, HIDDEN)?;
            let gi_n = gi.narrow(1, 2 * HIDDEN, HIDDEN)?;
            let gh_r = gh.narrow(1, 0, HIDDEN)?;
            let gh_z = gh.narrow(1, HIDDEN, HIDDEN)?;
            let gh_n = gh.narrow(1, 2 * HIDDEN, HIDDEN)?;
            let r = sigmoid(&(gi_r + gh_r)?)?;
            let z = sigmoid(&(gi_z + gh_z)?)?;
            let n = tanh(&(gi_n + (r * gh_n)?)?)?;
            h = ((&z * &h)? + ((1.0f64 - &z)? * n)?)?;
            steps.push(h.clone());
        }
        Tensor::stack(&steps, 1)
    }

    /// Apply gains + deep filtering to a noisy spectrum.
    /// spec: (B, T, N_BINS, 2). Returns the enhanced spectrum,
    /// same shape. All operations are differentiable; this is the
    /// training forward path as well as the inference path.
    pub fn apply(&self, spec: &Tensor, out: &NetOut) -> Result<Tensor> {
        let (_b, _t, _, _) = spec.dims4()?;
        // band gains -> bin gains: (B,T,N_ERB) @ (N_ERB,N_BINS)
        let bin_gains = out
            .gains
            .broadcast_matmul(&self.erb_w)?
            .broadcast_div(&self.bin_denom)?;
        let s1 = spec.broadcast_mul(&bin_gains.unsqueeze(3)?)?;
        // deep filtering on the lowest N_DF bins
        let s1_df = s1.narrow(2, 0, N_DF)?; // (B,T,N_DF,2)
        let padded = s1_df.pad_with_zeros(1, crate::dsp::DF_LOOKAHEAD, crate::dsp::DF_LOOKAHEAD)?;
        let mut acc: Option<Tensor> = None;
        for i in 0..DF_ORDER {
            // tap i reads frame t + (LOOKAHEAD - i); in the padded
            // tensor that window starts at (2*LOOKAHEAD - i)
            let start = 2 * crate::dsp::DF_LOOKAHEAD - i;
            let shifted = padded.narrow(1, start, _t)?;
            let coef = out.df.narrow(3, i, 1)?.squeeze(3)?; // (B,T,N_DF,2)
            let prod = complex_mul(&coef, &shifted)?;
            acc = Some(match acc {
                None => prod,
                Some(a) => (a + prod)?,
            });
        }
        let df_out = acc.unwrap();
        let alpha = out.alpha.unsqueeze(3)?; // (B,T,1,1)
        let blended =
            (df_out.broadcast_mul(&alpha)? + s1_df.broadcast_mul(&(1.0f64 - &alpha)?)?)?;
        let rest = s1.narrow(2, N_DF, N_BINS - N_DF)?;
        Tensor::cat(&[&blended, &rest], 2)
    }
}

/// Logistic sigmoid composed from exp + powf: candle_nn's
/// sigmoid op has no CUDA kernel in candle 0.11 ("no cuda
/// implementation for sigmoid"), and this crate trains on CUDA.
fn sigmoid(x: &Tensor) -> Result<Tensor> {
    // Input clamped to +-30: sigma is within 1e-13 of saturation
    // there, and the clamp keeps exp's argument <= 30 — beyond
    // ~88 exp overflows to inf and the composed backward hits
    // inf * 0 = NaN (the step-38 NaN of record: encoder-only bad
    // grads on the first extreme-feature batch).
    let x = x.clamp(-30.0, 30.0)?;
    ((x.affine(-1.0, 0.0)?.exp()? + 1.0)?).powf(-1.0)
}

/// Hyperbolic tangent composed from the stable sigmoid above
/// (tanh(x) = 2*sigmoid(2x) - 1); the native tanh op is avoided
/// on the same CUDA-kernel grounds as sigmoid.
fn tanh(x: &Tensor) -> Result<Tensor> {
    sigmoid(&(x * 2.0)?)?.affine(2.0, -1.0)
}

/// Complex multiply on (.., 2) tensors: last dim is (re, im).
pub fn complex_mul(a: &Tensor, b: &Tensor) -> Result<Tensor> {
    let a_re = a.narrow(a.rank() - 1, 0, 1)?;
    let a_im = a.narrow(a.rank() - 1, 1, 1)?;
    let b_re = b.narrow(b.rank() - 1, 0, 1)?;
    let b_im = b.narrow(b.rank() - 1, 1, 1)?;
    let re = ((&a_re * &b_re)? - (&a_im * &b_im)?)?;
    let im = ((&a_re * &b_im)? + (&a_im * &b_re)?)?;
    Tensor::cat(&[&re, &im], a.rank() - 1)
}

/// Compressed complex spectrum: S * |S|^(comp-1) elementwise on a
/// (.., 2) spectrum tensor. Differentiable.
pub fn compress(spec: &Tensor, comp: f32) -> Result<Tensor> {
    let re = spec.narrow(spec.rank() - 1, 0, 1)?;
    let im = spec.narrow(spec.rank() - 1, 1, 1)?;
    // mag2 floored at 1e-8 before the fractional pow: the
    // derivative of mag2^(-0.35) at mag2 ~ 1e-12 is ~1e16 and
    // NaN'd training at step ~30 before this floor (silent bins
    // carry no signal; a floored bin's scale is constant, which
    // is the correct gradient there: zero).
    let mag2 = ((&re * &re)? + (&im * &im)?)?.clamp(1e-8, 1e30)?;
    let scale = mag2.powf(((comp - 1.0) / 2.0) as f64)?;
    spec.broadcast_mul(&scale)
}

/// Magnitude^comp of a (.., 2) spectrum tensor, (.., 1).
pub fn comp_mag(spec: &Tensor, comp: f32) -> Result<Tensor> {
    let re = spec.narrow(spec.rank() - 1, 0, 1)?;
    let im = spec.narrow(spec.rank() - 1, 1, 1)?;
    let mag2 = ((&re * &re)? + (&im * &im)?)?.clamp(1e-8, 1e30)?;
    mag2.powf((comp / 2.0) as f64)
}

pub fn device(cpu: bool) -> Result<Device> {
    if cpu {
        Ok(Device::Cpu)
    } else {
        Device::new_cuda(0)
    }
}

pub fn dtype() -> DType {
    DType::F32
}
