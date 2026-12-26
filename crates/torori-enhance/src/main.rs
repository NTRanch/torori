//! torori-enhance CLI — the comp/QC verb pattern of the torori
//! workspace, as files + metrics only:
//!   enhance  one WAV in, one enhanced WAV out
//!   qc       score an enhanced set against a study-format eval
//!            manifest (SI-SDR + segmental SNR, the 48 kHz metrics)
//!   train    fit estate weights on pre-mixed (noisy, clean) pairs
//! No playback path exists in this crate, by torori standing law.

use std::process::ExitCode;

use torori_enhance::dsp;
use torori_enhance::metrics;
use torori_enhance::model;
use torori_enhance::{Error, Result};

fn get(args: &[String], flag: &str) -> Option<String> {
    args.windows(2).find(|w| w[0] == flag).map(|w| w[1].clone())
}
fn has(args: &[String], flag: &str) -> bool {
    args.iter().any(|a| a == flag)
}
fn need(args: &[String], flag: &str) -> Result<String> {
    get(args, flag).ok_or_else(|| Error::Msg(format!("missing required {flag}")))
}

fn verb_enhance(args: &[String]) -> Result<()> {
    let weights = need(args, "--weights")?;
    let input = need(args, "--in")?;
    let output = need(args, "--out")?;
    let device = model::device(has(args, "--cpu"))?;
    let (net, _cfg) = torori_enhance::load_model(&weights, &device)?;
    let bank = dsp::ErbBank::new();
    let (x, sr) = torori_enhance::audio::read_wav(&input)?;
    if sr != dsp::SR {
        return Err(Error::Msg(format!(
            "input sample rate {sr} != {} (the DSP of record)",
            dsp::SR
        )));
    }
    let y = torori_enhance::enhance_waveform(&net, &bank, &x, &device)?;
    torori_enhance::audio::write_wav(&output, &y, dsp::SR)?;
    println!("enhanced {input} -> {output} ({} samples)", y.len());
    Ok(())
}

#[derive(serde::Deserialize)]
struct EvalManifest {
    items: Vec<EvalItem>,
}
#[derive(serde::Deserialize)]
struct EvalItem {
    id: String,
    class: String,
    clean: String,
    noisy: String,
}

fn verb_qc(args: &[String]) -> Result<()> {
    let eval_dir = need(args, "--eval-dir")?;
    let enh_dir = need(args, "--enhanced-dir")?;
    let text = std::fs::read_to_string(format!("{eval_dir}/manifest.json"))?;
    let manifest: EvalManifest = serde_json::from_str(&text)?;
    let mut rows = Vec::new();
    for item in &manifest.items {
        let (clean, _) = torori_enhance::audio::read_wav(&format!("{eval_dir}/{}", item.clean))?;
        let (noisy, _) = torori_enhance::audio::read_wav(&format!("{eval_dir}/{}", item.noisy))?;
        let fname = format!("{}.wav", item.id);
        let (enh, _) = torori_enhance::audio::read_wav(&format!("{enh_dir}/{fname}"))?;
        let (n_sdr, n_seg, _) = metrics::score_pair(&clean, &noisy);
        let (e_sdr, e_seg, lag) = metrics::score_pair(&clean, &enh);
        rows.push(serde_json::json!({
            "id": item.id, "class": item.class,
            "noisy": {"si_sdr": n_sdr, "seg_snr": n_seg},
            "enhanced": {"si_sdr": e_sdr, "seg_snr": e_seg},
            "lag": lag,
        }));
    }
    let mut summary = serde_json::Map::new();
    for cls in ["synthetic", "prima", "overall"] {
        let sel: Vec<&serde_json::Value> = rows
            .iter()
            .filter(|r| cls == "overall" || r["class"] == cls)
            .collect();
        if sel.is_empty() {
            continue;
        }
        let mean = |path: &[&str]| -> f64 {
            let mut v = sel.iter().map(|r| {
                let mut cur = *r;
                for p in path {
                    cur = &cur[*p];
                }
                cur.as_f64().unwrap_or(f64::NAN)
            });
            let (mut s, mut n) = (0f64, 0usize);
            for x in v.by_ref() {
                if x.is_finite() {
                    s += x;
                    n += 1;
                }
            }
            if n == 0 { f64::NAN } else { s / n as f64 }
        };
        summary.insert(
            cls.to_string(),
            serde_json::json!({
                "n": sel.len(),
                "noisy_si_sdr": mean(&["noisy", "si_sdr"]),
                "enhanced_si_sdr": mean(&["enhanced", "si_sdr"]),
                "noisy_seg_snr": mean(&["noisy", "seg_snr"]),
                "enhanced_seg_snr": mean(&["enhanced", "seg_snr"]),
            }),
        );
    }
    println!(
        "{}",
        serde_json::to_string_pretty(&serde_json::json!({"summary": summary, "items": rows}))?
    );
    Ok(())
}

fn verb_train(args: &[String]) -> Result<()> {
    let data_dir = need(args, "--data")?;
    let out_dir = need(args, "--out")?;
    let epochs: usize = get(args, "--epochs")
        .map(|v| v.parse().map_err(|_| Error::Msg("bad --epochs".into())))
        .transpose()?
        .unwrap_or(24);
    let batch: usize = get(args, "--batch")
        .map(|v| v.parse().map_err(|_| Error::Msg("bad --batch".into())))
        .transpose()?
        .unwrap_or(16);
    let lr: f64 = get(args, "--lr")
        .map(|v| v.parse().map_err(|_| Error::Msg("bad --lr".into())))
        .transpose()?
        .unwrap_or(2e-3);
    let device = model::device(has(args, "--cpu"))?;
    torori_enhance::train::run(torori_enhance::train::TrainArgs {
        data_dir,
        out_dir,
        epochs,
        batch,
        lr,
        device,
        seed: 20261220,
    })
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let verb = args.first().map(|s| s.as_str()).unwrap_or("");
    let rest = &args[args.len().min(1)..];
    let r = match verb {
        "enhance" => verb_enhance(rest),
        "qc" => verb_qc(rest),
        "train" => verb_train(rest),
        _ => Err(Error::Msg(
            "usage: torori-enhance <enhance|qc|train> [flags]".into(),
        )),
    };
    match r {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("torori-enhance: {e}");
            ExitCode::FAILURE
        }
    }
}
