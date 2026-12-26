//! DSP of record for the torori speech-enhancement build.
//!
//! Constants come from the speech-enhancement study's gated config
//! (hatch `speech-enhancement-study-20261219/RECORD.md`): 48 kHz,
//! STFT fft 960 / hop 480, 32 ERB bands, deep filtering over the
//! lowest 96 bins with order 5 and lookahead 2. The implementation
//! is clean-room: periodic-Hann STFT with centre framing (output
//! length equals input length, lag 0 by construction), an ERB-rate
//! triangular filterbank, and per-bin FIR deep filtering.
//!
//! Spectra are stored as flat `f32` in `[frame][bin][2]` layout
//! (real, imag). Everything here is deterministic: fixed planner,
//! fixed arithmetic order, no threads over data.

use rustfft::FftPlanner;
use rustfft::num_complex::Complex32;

pub const SR: u32 = 48_000;
pub const FFT: usize = 960;
pub const HOP: usize = 480;
pub const N_BINS: usize = FFT / 2 + 1; // 481
pub const N_ERB: usize = 32;
pub const N_DF: usize = 96;
pub const DF_ORDER: usize = 5;
pub const DF_LOOKAHEAD: usize = 2;
/// Spectral compression exponent (feature + loss space).
pub const COMP: f32 = 0.3;
/// ERB gain floor: no band is ever attenuated below this gain
/// (structural guard against over-suppression of synthetic voice).
pub const GAIN_FLOOR: f32 = 0.05;
pub const FEAT_DIM: usize = N_ERB + 2 * N_DF; // 224

fn hann_window() -> Vec<f32> {
    (0..FFT)
        .map(|n| {
            let x = std::f32::consts::PI * n as f32 / FFT as f32;
            x.sin() * x.sin()
        })
        .collect()
}

/// Number of STFT frames for a signal of `len` samples under centre
/// framing (FFT/2 zero padding on both sides).
pub fn n_frames(len: usize) -> usize {
    len / HOP + 1
}

/// Forward STFT. Returns `n_frames(len) * N_BINS * 2` floats.
pub fn stft(x: &[f32]) -> Vec<f32> {
    let frames = n_frames(x.len());
    let win = hann_window();
    let mut planner = FftPlanner::<f32>::new();
    let fft = planner.plan_fft_forward(FFT);
    let mut out = vec![0f32; frames * N_BINS * 2];
    let mut buf = vec![Complex32::new(0.0, 0.0); FFT];
    let pad = FFT / 2;
    for t in 0..frames {
        let start = t * HOP;
        for n in 0..FFT {
            // padded index: signal index = start + n - pad
            let idx = start as isize + n as isize - pad as isize;
            let s = if idx >= 0 && (idx as usize) < x.len() {
                x[idx as usize]
            } else {
                0.0
            };
            buf[n] = Complex32::new(s * win[n], 0.0);
        }
        fft.process(&mut buf);
        for (k, b) in buf.iter().enumerate().take(N_BINS) {
            let o = (t * N_BINS + k) * 2;
            out[o] = b.re;
            out[o + 1] = b.im;
        }
    }
    out
}

/// Inverse STFT with weighted overlap-add. `spec` must hold
/// `frames * N_BINS * 2` floats; the output is trimmed to `len`
/// samples (centre framing removed).
pub fn istft(spec: &[f32], len: usize) -> Vec<f32> {
    let frames = spec.len() / (N_BINS * 2);
    let win = hann_window();
    let mut planner = FftPlanner::<f32>::new();
    let ifft = planner.plan_fft_inverse(FFT);
    let pad = FFT / 2;
    let total = frames * HOP + FFT;
    let mut acc = vec![0f32; total];
    let mut wsum = vec![0f32; total];
    let mut buf = vec![Complex32::new(0.0, 0.0); FFT];
    let scale = 1.0 / FFT as f32;
    for t in 0..frames {
        for (k, b) in buf.iter_mut().enumerate().take(N_BINS) {
            let o = (t * N_BINS + k) * 2;
            *b = Complex32::new(spec[o], spec[o + 1]);
        }
        for k in N_BINS..FFT {
            // conjugate symmetry for a real signal
            let src = FFT - k;
            buf[k] = buf[src].conj();
        }
        ifft.process(&mut buf);
        let start = t * HOP;
        for n in 0..FFT {
            let v = buf[n].re * scale * win[n];
            acc[start + n] += v;
            wsum[start + n] += win[n] * win[n];
        }
    }
    let mut out = vec![0f32; len];
    for (i, o) in out.iter_mut().enumerate() {
        let idx = i + pad;
        let w = wsum[idx];
        *o = if w > 1e-8 { acc[idx] / w } else { 0.0 };
    }
    out
}

fn erb_rate(f: f64) -> f64 {
    21.4 * (4.37 * f / 1000.0 + 1.0).log10()
}

fn inv_erb_rate(e: f64) -> f64 {
    (10f64.powf(e / 21.4) - 1.0) * 1000.0 / 4.37
}

/// ERB filterbank: `weights[b][k]` triangular in the ERB-rate
/// domain, each band normalised to unit sum over bins;
/// `bin_denom[k]` is the total weight covering bin k (used to
/// interpolate band gains back to bins).
pub struct ErbBank {
    pub weights: Vec<f32>,   // [N_ERB][N_BINS]
    pub bin_denom: Vec<f32>, // [N_BINS]
}

impl Default for ErbBank {
    fn default() -> Self {
        Self::new()
    }
}

impl ErbBank {
    pub fn new() -> Self {
        let top = erb_rate(SR as f64 / 2.0);
        let step = top / (N_ERB + 1) as f64;
        let mut weights = vec![0f32; N_ERB * N_BINS];
        let mut bin_denom = vec![0f32; N_BINS];
        for b in 0..N_ERB {
            let center = (b + 1) as f64 * step;
            let mut sum = 0f64;
            for k in 0..N_BINS {
                let f = k as f64 * SR as f64 / FFT as f64;
                // Triangle half-width 1.5 steps (not 1.0): with
                // centres at 1..=N_ERB steps, a 1-step half-width
                // leaves the DC bin and the Nyquist bin exactly on
                // triangle vertices (weight 0, uncovered). 1.5
                // steps covers every bin; bin_denom normalises the
                // wider overlap back out at gain interpolation.
                let d = (erb_rate(f) - center).abs() / (1.5 * step);
                let w = if d < 1.0 { 1.0 - d } else { 0.0 };
                weights[b * N_BINS + k] = w as f32;
                sum += w;
            }
            if sum > 0.0 {
                for k in 0..N_BINS {
                    weights[b * N_BINS + k] = (weights[b * N_BINS + k] as f64 / sum) as f32;
                }
            }
            let _ = inv_erb_rate(center); // documented scale; centres implicit in weights
        }
        for k in 0..N_BINS {
            let mut s = 0f32;
            for b in 0..N_ERB {
                s += weights[b * N_BINS + k];
            }
            bin_denom[k] = s;
        }
        ErbBank { weights, bin_denom }
    }

    /// Band energies: out[b] = sum_k w[b][k] * |X[k]|^2 for one frame.
    pub fn band_energies(&self, frame_spec: &[f32]) -> [f32; N_ERB] {
        let mut out = [0f32; N_ERB];
        for b in 0..N_ERB {
            let mut s = 0f32;
            for k in 0..N_BINS {
                let re = frame_spec[k * 2];
                let im = frame_spec[k * 2 + 1];
                s += self.weights[b * N_BINS + k] * (re * re + im * im);
            }
            out[b] = s;
        }
        out
    }
}

/// Per-frame model features, layout `[frame][FEAT_DIM]`:
/// ERB log band energies (32), then compressed complex DF-band
/// spectrum (96 bins x (re, im) scaled by |X|^(COMP-1)).
pub fn features(spec: &[f32], frames: usize, bank: &ErbBank) -> Vec<f32> {
    let mut out = vec![0f32; frames * FEAT_DIM];
    for t in 0..frames {
        let fs = &spec[t * N_BINS * 2..(t + 1) * N_BINS * 2];
        let e = bank.band_energies(fs);
        let o = t * FEAT_DIM;
        for b in 0..N_ERB {
            out[o + b] = (e[b] + 1e-8).log10();
        }
        for k in 0..N_DF {
            let re = fs[k * 2];
            let im = fs[k * 2 + 1];
            let m = (re * re + im * im).sqrt().max(1e-8);
            let s = m.powf(COMP - 1.0);
            out[o + N_ERB + k * 2] = re * s;
            out[o + N_ERB + k * 2 + 1] = im * s;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stft_istft_roundtrip() {
        let n = 48_000;
        let x: Vec<f32> = (0..n)
            .map(|i| {
                let t = i as f32 / SR as f32;
                (2.0 * std::f32::consts::PI * 440.0 * t).sin() * 0.5
                    + (2.0 * std::f32::consts::PI * 3000.0 * t).sin() * 0.2
            })
            .collect();
        let spec = stft(&x);
        let y = istft(&spec, n);
        let mut num = 0f64;
        let mut den = 0f64;
        for i in 0..n {
            num += ((x[i] - y[i]) as f64).powi(2);
            den += (x[i] as f64).powi(2);
        }
        let rel = (num / den).sqrt();
        assert!(rel < 1e-4, "roundtrip rel err {rel}");
    }

    #[test]
    fn erb_bank_covers_spectrum() {
        let bank = ErbBank::new();
        for (k, d) in bank.bin_denom.iter().enumerate() {
            assert!(*d > 0.0, "bin {k} uncovered");
        }
    }
}
