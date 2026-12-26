//! Training for the enhancement network. Data: pre-mixed
//! (noisy, clean) WAV pairs from the seat data prep (estate +
//! CC-BY carriers only; every eval carrier excluded upstream in
//! the prep). Loss, an own implementation of the DFN-class recipe:
//! compressed-complex spectral MSE (c = 0.3) + compressed-magnitude
//! MSE + an auxiliary ERB-gain loss against the ideal ratio target.
//! Optimiser AdamW with a cosine LR schedule. Checkpoints are
//! selected on a held-out dev split by SI-SDR (never on the study
//! eval set; the eval set is touched only by the gate run).

use candle_core::{DType, Device, Tensor};
use candle_nn::{AdamW, Optimizer, ParamsAdamW, VarBuilder, VarMap};
use serde::Deserialize;

use crate::dsp::{self, ErbBank, FEAT_DIM, N_BINS, N_ERB};
use crate::model::{self, ModelConfig, Net};
use crate::{Error, Result};

#[derive(Debug, Deserialize)]
struct MixRow {
    split: String,
    noisy: String,
    clean: String,
    class: String,
}

pub struct TrainArgs {
    pub data_dir: String,
    pub out_dir: String,
    pub epochs: usize,
    pub batch: usize,
    pub lr: f64,
    pub device: Device,
    pub seed: u64,
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn shuffle(&mut self, v: &mut [usize]) {
        for i in (1..v.len()).rev() {
            let j = (self.next() % (i as u64 + 1)) as usize;
            v.swap(i, j);
        }
    }
}

fn load_rows(data_dir: &str) -> Result<Vec<MixRow>> {
    let text = std::fs::read_to_string(format!("{data_dir}/mix_manifest.jsonl"))?;
    let mut rows = Vec::new();
    for line in text.lines() {
        if line.trim().is_empty() {
            continue;
        }
        rows.push(serde_json::from_str(line)?);
    }
    Ok(rows)
}

pub fn run(args: TrainArgs) -> Result<()> {
    let bank = ErbBank::new();
    let rows = load_rows(&args.data_dir)?;
    let train_rows: Vec<&MixRow> = rows.iter().filter(|r| r.split == "train").collect();
    let dev_rows: Vec<&MixRow> = rows.iter().filter(|r| r.split == "dev").collect();
    println!(
        "train rows: {} (natural {}, tts {}), dev rows: {}",
        train_rows.len(),
        train_rows.iter().filter(|r| r.class == "natural").count(),
        train_rows.iter().filter(|r| r.class == "tts").count(),
        dev_rows.len()
    );

    // --- feature standardisation from a sample of train items ---
    let mut mean = vec![0f64; FEAT_DIM];
    let mut sq = vec![0f64; FEAT_DIM];
    let mut count = 0usize;
    for row in train_rows.iter().take(240) {
        let (x, sr) = crate::audio::read_wav(&format!("{}/{}", args.data_dir, row.noisy))?;
        if sr != dsp::SR {
            return Err(Error::Msg(format!("{}: sr {sr} != {}", row.noisy, dsp::SR)));
        }
        let spec = dsp::stft(&x);
        let feat = dsp::features(&spec, dsp::n_frames(x.len()), &bank);
        for (i, v) in feat.iter().enumerate() {
            mean[i % FEAT_DIM] += *v as f64;
            sq[i % FEAT_DIM] += (*v as f64).powi(2);
        }
        count += feat.len() / FEAT_DIM;
    }
    let mut feat_mean = vec![0f32; FEAT_DIM];
    let mut feat_std = vec![1f32; FEAT_DIM];
    for i in 0..FEAT_DIM {
        let m = mean[i] / count as f64;
        let var = (sq[i] / count as f64 - m * m).max(1e-6);
        feat_mean[i] = m as f32;
        feat_std[i] = var.sqrt() as f32;
    }
    let cfg = ModelConfig::new(feat_mean, feat_std);

    // --- model + optimiser ---
    let varmap = VarMap::new();
    let vb = VarBuilder::from_varmap(&varmap, DType::F32, &args.device);
    let net = Net::new(vb, &cfg, &bank)?;
    let mut opt = AdamW::new(
        varmap.all_vars(),
        ParamsAdamW {
            lr: args.lr,
            weight_decay: 1e-4,
            ..Default::default()
        },
    )?;

    let steps_per_epoch = train_rows.len() / args.batch;
    let total_steps = (steps_per_epoch * args.epochs).max(1) as f64;
    let mut step = 0usize;
    let mut rng = Rng(args.seed | 1);
    let mut best_dev = f64::MIN;

    // ERB weight matrix in (bin, erb) orientation for gain targets:
    let mut w_be = vec![0f32; N_BINS * N_ERB];
    for b in 0..N_ERB {
        for k in 0..N_BINS {
            w_be[k * N_ERB + b] = bank.weights[b * N_BINS + k];
        }
    }
    let w_be = Tensor::from_vec(w_be, (1, N_BINS, N_ERB), &args.device)?;

    for epoch in 0..args.epochs {
        let mut order: Vec<usize> = (0..train_rows.len()).collect();
        rng.shuffle(&mut order);
        let mut epoch_loss = 0f64;
        let mut n_batches = 0usize;
        for chunk in order.chunks(args.batch) {
            if chunk.len() < args.batch {
                continue;
            }
            let (noisy_specs, clean_specs, feats) = load_batch(&args, chunk, &train_rows, &bank)?;
            let out = net.forward(&feats)?;
            let enh = net.apply(&noisy_specs, &out)?;
            // losses
            let enh_c = model::compress(&enh, dsp::COMP)?;
            let tgt_c = model::compress(&clean_specs, dsp::COMP)?;
            let l_spec = (enh_c - tgt_c)?.sqr()?.mean_all()?;
            let enh_m = model::comp_mag(&enh, dsp::COMP)?;
            let tgt_m = model::comp_mag(&clean_specs, dsp::COMP)?;
            let l_mag = (enh_m - tgt_m)?.sqr()?.mean_all()?;
            // gain target: sqrt(eS / eX) clamped to [0, 1]
            let x_mag2 = noisy_specs.sqr()?.sum(3)?; // (B,T,481): |X|^2 per bin
            let s_mag2 = clean_specs.sqr()?.sum(3)?;
            let e_x = x_mag2.broadcast_matmul(&w_be)?;
            let e_s = s_mag2.broadcast_matmul(&w_be)?;
            let g_tgt = ((&e_s / (e_x + 1e-8)?)?.sqrt()?).clamp(0.0, 1.0)?;
            let l_gain = (out.gains - g_tgt)?.sqr()?.mean_all()?;
            if step.is_multiple_of(5) {
                println!(
                    "  comp step {step}: spec {:.5} mag {:.5} gain {:.5}",
                    l_spec.to_scalar::<f32>()?,
                    l_mag.to_scalar::<f32>()?,
                    l_gain.to_scalar::<f32>()?
                );
                use std::io::Write;
                std::io::stdout().flush().ok();
            }
            let loss = ((l_spec + (l_mag * 0.5)?)? + (l_gain * 0.5)?)?;
            let loss_val = loss.to_scalar::<f32>()? as f64;
            if !loss_val.is_finite() {
                return Err(Error::Msg(format!(
                    "non-finite loss at epoch {epoch} step {step}: {loss_val}"
                )));
            }
            // Manual backward + global-norm clip (5.0) + step:
            // 501-frame BPTT through the GRU and DF taps can spike
            // gradients; backward_step offers no clipping hook.
            let mut grads = loss.backward()?;
            let mut total = 0f64;
            for var in varmap.all_vars() {
                if let Some(g) = grads.get(var.as_tensor()) {
                    total += g.sqr()?.sum_all()?.to_scalar::<f32>()? as f64;
                }
            }
            let norm = total.sqrt();
            if step.is_multiple_of(5) {
                println!("  grad-norm step {step}: {norm:.4}");
                use std::io::Write;
                std::io::stdout().flush().ok();
            }
            if !norm.is_finite() {
                // Name the offending parameters before bailing:
                // a NaN gradient at one step poisons every later
                // forward, so the loss error alone misleads.
                let data = varmap.data().lock().unwrap();
                let mut bad: Vec<String> = Vec::new();
                for (name, var) in data.iter() {
                    if let Some(g) = grads.get(var.as_tensor()) {
                        let v: Vec<f32> = g.flatten_all()?.to_vec1()?;
                        if v.iter().any(|x| !x.is_finite()) {
                            bad.push(name.clone());
                        }
                    }
                }
                return Err(Error::Msg(format!(
                    "non-finite grad norm at epoch {epoch} step {step}; bad grads: {bad:?}"
                )));
            }
            if norm > 5.0 {
                let scale = 5.0 / norm;
                for var in varmap.all_vars() {
                    if let Some(g) = grads.remove(var.as_tensor()) {
                        grads.insert(var.as_tensor(), (g * scale)?);
                    }
                }
            }
            opt.step(&grads)?;
            epoch_loss += loss_val;
            n_batches += 1;
            step += 1;
            let frac = step as f64 / total_steps;
            let lr = args.lr * (0.05 + 0.95 * 0.5 * (1.0 + (std::f64::consts::PI * frac).cos()));
            opt.set_learning_rate(lr);
            if step.is_multiple_of(25) {
                println!(
                    "epoch {epoch} step {step} loss {:.5} lr {:.2e}",
                    epoch_loss / n_batches.max(1) as f64,
                    lr
                );
                use std::io::Write;
                std::io::stdout().flush().ok();
            }
        }
        // --- dev monitor: SI-SDR on held-out mixtures ---
        let dev_score = dev_eval(&args, &net, &bank, &dev_rows)?;
        println!(
            "epoch {epoch} done: train loss {:.5}, dev SI-SDR noisy {:.3} -> enhanced {:.3}",
            epoch_loss / n_batches.max(1) as f64,
            dev_score.0,
            dev_score.1
        );
        use std::io::Write;
        std::io::stdout().flush().ok();
        if dev_score.1 > best_dev {
            best_dev = dev_score.1;
            save_model(&varmap, &cfg, &args.out_dir)?;
            println!("  saved checkpoint (dev SI-SDR {best_dev:.3})");
        }
    }
    save_model(&varmap, &cfg, &format!("{}/final", args.out_dir))?;
    println!("training done; best dev SI-SDR {best_dev:.3}");
    Ok(())
}

fn save_model(varmap: &VarMap, cfg: &ModelConfig, dir: &str) -> Result<()> {
    std::fs::create_dir_all(dir)?;
    varmap.save(format!("{dir}/weights.safetensors"))?;
    std::fs::write(
        format!("{dir}/config.json"),
        serde_json::to_string_pretty(cfg)?,
    )?;
    Ok(())
}

fn load_batch(
    args: &TrainArgs,
    chunk: &[usize],
    rows: &[&MixRow],
    bank: &ErbBank,
) -> Result<(Tensor, Tensor, Tensor)> {
    let b = chunk.len();
    let mut noisy_all: Vec<f32> = Vec::new();
    let mut clean_all: Vec<f32> = Vec::new();
    let mut feat_all: Vec<f32> = Vec::new();
    let mut frames = 0usize;
    for &idx in chunk {
        let row = rows[idx];
        let (noisy, _) = crate::audio::read_wav(&format!("{}/{}", args.data_dir, row.noisy))?;
        let (clean, _) = crate::audio::read_wav(&format!("{}/{}", args.data_dir, row.clean))?;
        frames = dsp::n_frames(noisy.len());
        debug_assert_eq!(frames, dsp::n_frames(clean.len()));
        let nspec = dsp::stft(&noisy);
        feat_all.extend(dsp::features(&nspec, frames, bank));
        noisy_all.extend(nspec);
        clean_all.extend(dsp::stft(&clean));
    }
    let noisy_t = Tensor::from_vec(noisy_all, (b, frames, N_BINS, 2), &args.device)?;
    let clean_t = Tensor::from_vec(clean_all, (b, frames, N_BINS, 2), &args.device)?;
    let feat_t = Tensor::from_vec(feat_all, (b, frames, FEAT_DIM), &args.device)?;
    Ok((noisy_t, clean_t, feat_t))
}

fn dev_eval(
    args: &TrainArgs,
    net: &Net,
    bank: &ErbBank,
    dev_rows: &[&MixRow],
) -> Result<(f64, f64)> {
    let mut sum_noisy = 0f64;
    let mut sum_enh = 0f64;
    let mut n = 0usize;
    for row in dev_rows.iter().take(24) {
        let (noisy, _) = crate::audio::read_wav(&format!("{}/{}", args.data_dir, row.noisy))?;
        let (clean, _) = crate::audio::read_wav(&format!("{}/{}", args.data_dir, row.clean))?;
        let enh = crate::enhance_waveform(net, bank, &noisy, &args.device)?;
        sum_noisy += crate::metrics::si_sdr(&clean, &noisy);
        sum_enh += crate::metrics::si_sdr(&clean, &enh);
        n += 1;
    }
    Ok((sum_noisy / n as f64, sum_enh / n as f64))
}
