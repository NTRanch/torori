//! The speech-enhancement lane: the torori-enhance model's MCP
//! face.
//!
//! One operation, two faces (dual usability): `torori_enhance`
//! runs the same enhance the torori-enhance CLI's `enhance` verb
//! drives — the same crate calls in the same order — on the
//! deterministic CPU device, so a fixture input through either
//! face produces byte-identical output. Files + metrics only;
//! nothing is played (the silence rule).
//!
//! The weights are a trained model directory (config.json +
//! weights.safetensors), resolved like the voice lane's driver:
//! the `weights` argument wins, then `TORORI_ENHANCE_WEIGHTS`,
//! then the config file's `enhance_weights`. Unconfigured
//! refuses with `lane_unconfigured` — the lane never guesses a
//! model. The result pins the weights file's sha256 beside the
//! input and output hashes, so a delivery manifest can record
//! the enhance pass next to the synthesis pass that produced
//! the take (resumption plan §6 step 3).

use std::path::Path;

use serde_json::{Value, json};

use crate::error::{TororiError, TororiResult};
use crate::util::{arg_str, opt_str, sha256_file};

/// The environment variable naming the default weights
/// directory, consulted between the `weights` argument and the
/// config file.
pub const WEIGHTS_ENV_VAR: &str = "TORORI_ENHANCE_WEIGHTS";

/// Lane posture for `torori_status`.
pub fn lane_state() -> &'static str {
    if weights_dir(None).is_ok() {
        "weights-configured"
    } else {
        "weights-unconfigured"
    }
}

/// Resolve the weights directory: argument, then
/// `TORORI_ENHANCE_WEIGHTS`, then torori.toml `enhance_weights`.
/// A config that fails to load degrades to unconfigured (the
/// voice lane's posture), never to a guessed path.
fn weights_dir(arg: Option<&str>) -> TororiResult<String> {
    if let Some(dir) = arg {
        return Ok(dir.to_string());
    }
    if let Some(value) = std::env::var_os(WEIGHTS_ENV_VAR) {
        let value = value.to_string_lossy().into_owned();
        if !value.is_empty() {
            return Ok(value);
        }
    }
    if let Some(dir) = crate::fileconfig::enhance_weights().ok().flatten() {
        return Ok(dir);
    }
    Err(TororiError::new(
        "lane_unconfigured",
        "the torori-enhance weights are not configured: pass weights, set TORORI_ENHANCE_WEIGHTS, or set enhance_weights in torori.toml to the trained model directory",
    ))
}

/// Map a torori-enhance crate failure onto the typed surface.
fn enhance_failed(e: torori_enhance::Error) -> TororiError {
    TororiError::new("enhance_failed", format!("{e}"))
}

/// `torori_enhance`.
pub fn enhance(args: &Value) -> TororiResult<Value> {
    let input = arg_str(args, "input")?;
    let output = arg_str(args, "output")?;
    let weights = weights_dir(opt_str(args, "weights"))?;
    let input_sha256 = sha256_file(Path::new(input))?;
    let weights_sha256 = sha256_file(&Path::new(&weights).join("weights.safetensors"))?;
    // model::device returns candle's Result, not the crate's:
    // map its error onto the same typed refusal by hand.
    let device = torori_enhance::model::device(true)
        .map_err(|e| TororiError::new("enhance_failed", format!("candle: {e}")))?;
    let (net, _cfg) = torori_enhance::load_model(&weights, &device).map_err(enhance_failed)?;
    let bank = torori_enhance::dsp::ErbBank::new();
    let (x, sr) = torori_enhance::audio::read_wav(input).map_err(enhance_failed)?;
    if sr != torori_enhance::dsp::SR {
        return Err(TororiError::invalid_input(format!(
            "input sample rate {sr} != {} (the DSP of record)",
            torori_enhance::dsp::SR
        )));
    }
    let y = torori_enhance::enhance_waveform(&net, &bank, &x, &device).map_err(enhance_failed)?;
    torori_enhance::audio::write_wav(output, &y, torori_enhance::dsp::SR)
        .map_err(enhance_failed)?;
    let output_sha256 = sha256_file(Path::new(output))?;
    Ok(json!({
        "input": input,
        "output": output,
        "weights": weights,
        "weights_sha256": weights_sha256,
        "input_sha256": input_sha256,
        "output_sha256": output_sha256,
        "samples": y.len(),
        "sample_rate": torori_enhance::dsp::SR,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validation_argument_wins_without_touching_env_or_config() {
        // The argument leg short-circuits: resolution succeeds
        // with no environment or config premise at all.
        assert_eq!(weights_dir(Some("/weights/run1")).unwrap(), "/weights/run1");
    }

    #[test]
    fn adversarial_unconfigured_lane_refuses_typed() {
        // Premise: TORORI_ENHANCE_WEIGHTS is unset in the test
        // environment and torori.toml carries no enhance_weights;
        // if the host sets either, this test's premise changes —
        // guard accordingly (the voice lane's pattern).
        if std::env::var_os(WEIGHTS_ENV_VAR).is_some_and(|v| !v.is_empty()) {
            return;
        }
        if crate::fileconfig::enhance_weights()
            .ok()
            .flatten()
            .is_some()
        {
            return;
        }
        let err = weights_dir(None).unwrap_err();
        assert_eq!(err.code, "lane_unconfigured");
        let err = enhance(&json!({"input": "in.wav", "output": "out.wav"})).unwrap_err();
        assert_eq!(err.code, "lane_unconfigured");
    }

    #[test]
    fn adversarial_missing_required_args_refuse_typed() {
        for args in [
            json!({}),
            json!({"input": "in.wav"}),
            json!({"output": "o.wav"}),
        ] {
            let err = enhance(&args).unwrap_err();
            assert_eq!(err.code, "invalid_input", "args: {args}");
        }
    }
}
