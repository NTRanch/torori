//! Metrics with the study scorer's exact definitions
//! (`enhance_score.py` in the study seat): SI-SDR mean-centred at
//! 48 kHz; segmental SNR over non-overlapping 960-sample frames,
//! near-silent reference frames skipped; lag estimated by
//! cross-correlation over the first 3 s within +/-50 ms and
//! corrected before scoring. PESQ-WB and STOI live in the study's
//! Python scorer (pesq/pystoi) and are run from there at gate time;
//! this module covers the two 48 kHz metrics for the `qc` verb and
//! the trainer's dev monitor.

/// Estimate the lag of `deg` relative to `ref` (samples, deg
/// delayed by lag) over the first 3 s, +/-2400 samples.
pub fn est_lag(ref_x: &[f32], deg: &[f32]) -> isize {
    let n = ref_x.len().min(deg.len()).min(48_000 * 3);
    if n == 0 {
        return 0;
    }
    let ma: f64 = ref_x[..n].iter().map(|&v| v as f64).sum::<f64>() / n as f64;
    let mb: f64 = deg[..n].iter().map(|&v| v as f64).sum::<f64>() / n as f64;
    let max_lag = 2400isize;
    let mut best_lag = 0isize;
    let mut best_val = f64::MIN;
    for lag in -max_lag..=max_lag {
        let mut c = 0f64;
        for (i, &r) in ref_x[..n].iter().enumerate() {
            let j = i as isize + lag;
            if j < 0 || j as usize >= n {
                continue;
            }
            c += (deg[j as usize] as f64 - mb) * (r as f64 - ma);
        }
        if c > best_val {
            best_val = c;
            best_lag = lag;
        }
    }
    best_lag
}

/// Shift `x` back by `lag` samples (undo a delay of `lag`).
pub fn shift(x: &[f32], lag: isize) -> Vec<f32> {
    if lag == 0 {
        return x.to_vec();
    }
    if lag > 0 {
        let l = lag as usize;
        if l >= x.len() {
            return vec![0f32; x.len()];
        }
        let mut out = x[l..].to_vec();
        out.resize(x.len(), 0.0);
        out
    } else {
        let l = (-lag) as usize;
        let mut out = vec![0f32; x.len()];
        if l < x.len() {
            out[l..].copy_from_slice(&x[..x.len() - l]);
        }
        out
    }
}

/// SI-SDR (mean-centred), dB. Inputs are trimmed to common length.
pub fn si_sdr(ref_x: &[f32], est: &[f32]) -> f64 {
    let n = ref_x.len().min(est.len());
    if n == 0 {
        return f64::NAN;
    }
    let (r, e) = (&ref_x[..n], &est[..n]);
    let mr: f64 = r.iter().map(|&v| v as f64).sum::<f64>() / n as f64;
    let me: f64 = e.iter().map(|&v| v as f64).sum::<f64>() / n as f64;
    let mut dot_er = 0f64;
    let mut dot_rr = 0f64;
    for i in 0..n {
        dot_er += (e[i] as f64 - me) * (r[i] as f64 - mr);
        dot_rr += (r[i] as f64 - mr).powi(2);
    }
    let a = dot_er / (dot_rr + 1e-12);
    let mut pt = 0f64;
    let mut pn = 0f64;
    for i in 0..n {
        let t = a * (r[i] as f64 - mr);
        let d = (e[i] as f64 - me) - t;
        pt += t * t;
        pn += d * d;
    }
    10.0 * ((pt + 1e-12) / (pn + 1e-12)).log10()
}

/// Segmental SNR (960-sample non-overlapping frames), dB.
pub fn seg_snr(ref_x: &[f32], est: &[f32]) -> f64 {
    let frame = 960usize;
    let n = ref_x.len().min(est.len());
    let mut vals = Vec::new();
    let mut i = 0usize;
    while i + frame <= n {
        let r = &ref_x[i..i + frame];
        let e = &est[i..i + frame];
        let pr: f64 = r.iter().map(|&v| (v as f64).powi(2)).sum::<f64>() / frame as f64;
        if pr > 1e-10 {
            let pn: f64 = r
                .iter()
                .zip(e.iter())
                .map(|(&a, &b)| (a as f64 - b as f64).powi(2))
                .sum::<f64>()
                / frame as f64;
            vals.push(10.0 * (pr / (pn + 1e-12)).log10());
        }
        i += frame;
    }
    if vals.is_empty() {
        f64::NAN
    } else {
        vals.iter().sum::<f64>() / vals.len() as f64
    }
}

/// Score one enhanced file against its clean reference with lag
/// correction: returns (si_sdr, seg_snr, lag).
pub fn score_pair(clean: &[f32], degraded: &[f32]) -> (f64, f64, isize) {
    let lag = est_lag(clean, degraded);
    let aligned = shift(degraded, lag);
    (si_sdr(clean, &aligned), seg_snr(clean, &aligned), lag)
}
