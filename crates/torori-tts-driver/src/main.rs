//! torori-tts-driver — the on-device synthesis driver behind
//! torori's voice-lane driver contract.
//!
//! The contract (owned by `src/voice.rs`; this driver changes no
//! server code):
//! - Invoked as `<cmd...> --request <req.json> --out <dir>`, where
//!   the command prefix comes from `TORORI_QWEN_DRIVER`.
//! - `req.json` is `{"text", "instruct", "seed", "takes",
//!   "temperature", "top_p", "max_new_tokens"}` written by the
//!   server. `text` is the line to speak; `instruct` is the
//!   VoiceDesign instruction that designs the voice; `seed` is the
//!   base seed (take *i* uses `seed + i`, mirroring the desktop
//!   driver's per-take `torch.manual_seed(seed)`).
//! - The driver writes `take{i}.wav` files (mono WAV; the server
//!   reads them back, resamples to its 48 kHz master rate, and runs
//!   its own QC) plus `<out>/result.json`:
//!   `{"model", "weights_sha256", "sample_rate",
//!     "takes": [{"file", "seed"}]}`.
//! - `weights_sha256` must be a sha256 hex pinning the exact
//!   weights used; an unreported or malformed pin refuses the
//!   takes server-side. Here it is sha256 over the sorted
//!   `name:sha256(file)` lines of the ONNX graphs loaded — the
//!   same construction the desktop driver applies to the
//!   snapshot's `*.safetensors`.
//! - Exit 0 on success. Any failure exits non-zero with the reason
//!   on stderr (the server surfaces the last stderr line as
//!   `driver_failed`).
//!
//! Model: Qwen/Qwen3-TTS-12Hz-1.7B-VoiceDesign (Apache-2.0) — the
//! same checkpoint the desktop CUDA driver serves — as the
//! ONNX conversion `onnx-community/Qwen3-TTS-12Hz-1.7B-VoiceDesign`
//! (cpu_int4 graphs; every graph passed the estate model gate
//! v1.8.1 before first load). The voice is DESIGNED from
//! `instruct` by the model itself, exactly as on desktop: no
//! reference audio, no recorded person, ever (lane rights law).
//! The generation loop is a faithful port of the conversion's
//! reference `inference.py` voice-design path (KV-cache talker):
//! sampling parameters mirror the checkpoint's
//! `generation_config.json` — the request's temperature/top_p drive
//! the talker; the sub-talker (code predictor) keeps the
//! generation-config defaults (temperature 0.9, top_k 50,
//! top_p 1.0); repetition penalty 1.05 on first-codebook codes;
//! language is English, as in the desktop driver.
//!
//! The model directory is located via `TORORI_TTS_MODEL_DIR`,
//! falling back to `<exe_dir>/torori-tts-model`. It holds the six
//! graphs (`talker_cache`, `text_embed`, `codec_embed`,
//! `residual_embed`, `code_predictor`, `tok_decoder`), the
//! checkpoint's `config.json`, and its `tokenizer.json`.
//!
//! Sampling uses a SplitMix64 stream seeded per take: output is
//! reproducible for a given (seed, model pin) within this driver,
//! though the stream differs from PyTorch's (different runtime).

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use ort::environment::Environment;
use ort::session::Session;
use ort::value::{Tensor, Value};
use serde::Deserialize;
use serde_json::{json, Value as Json};
use sha2::{Digest, Sha256};
use tokenizers::Tokenizer;

const MODEL_ID: &str = "Qwen/Qwen3-TTS-12Hz-1.7B-VoiceDesign";
const SAMPLE_RATE: u32 = 24_000;
const DEC_FRAMES: usize = 25;
/// Generation-config defaults (checkpoint `generation_config.json`).
const TOP_K: usize = 50;
const REPETITION_PENALTY: f64 = 1.05;
const SUB_TEMPERATURE: f64 = 0.9;
const SUB_TOP_K: usize = 50;
const SUB_TOP_P: f64 = 1.0;

type R<T> = Result<T, String>;

fn err<T>(msg: impl Into<String>) -> R<T> {
    Err(msg.into())
}

#[derive(Deserialize)]
struct Request {
    text: String,
    instruct: String,
    seed: u64,
    takes: u64,
    #[serde(default = "d_temperature")]
    temperature: f64,
    #[serde(default = "d_top_p")]
    top_p: f64,
    #[serde(default = "d_max_new_tokens")]
    max_new_tokens: usize,
}
fn d_temperature() -> f64 {
    0.9
}
fn d_top_p() -> f64 {
    0.95
}
fn d_max_new_tokens() -> usize {
    1024
}

/// Token ids pulled from the checkpoint's `config.json` at runtime
/// (no hand-copied constants beyond the template structure).
#[derive(Clone)]
struct Ids {
    tts_bos: i64,
    tts_eos: i64,
    tts_pad: i64,
    codec_bos: i64,
    codec_eos: i64,
    codec_pad: i64,
    codec_think: i64,
    codec_nothink: i64,
    codec_think_bos: i64,
    codec_think_eos: i64,
    codec_lang_en: i64,
    vocab: usize,
    n_groups: usize,
    hidden: usize,
}

fn load_ids(model_dir: &Path) -> R<Ids> {
    let text = fs::read_to_string(model_dir.join("config.json"))
        .map_err(|e| format!("read config.json: {e}"))?;
    let cfg: Json = serde_json::from_str(&text).map_err(|e| format!("config.json parse: {e}"))?;
    let tc = &cfg["talker_config"];
    let get = |v: &Json, key: &str| -> R<i64> {
        v[key]
            .as_i64()
            .ok_or_else(|| format!("config.json: missing numeric {key}"))
    };
    Ok(Ids {
        tts_bos: get(&cfg, "tts_bos_token_id")?,
        tts_eos: get(&cfg, "tts_eos_token_id")?,
        tts_pad: get(&cfg, "tts_pad_token_id")?,
        codec_bos: get(tc, "codec_bos_id")?,
        codec_eos: get(tc, "codec_eos_token_id")?,
        codec_pad: get(tc, "codec_pad_id")?,
        codec_think: get(tc, "codec_think_id")?,
        codec_nothink: get(tc, "codec_nothink_id")?,
        codec_think_bos: get(tc, "codec_think_bos_id")?,
        codec_think_eos: get(tc, "codec_think_eos_id")?,
        codec_lang_en: tc["codec_language_id"]["english"]
            .as_i64()
            .ok_or_else(|| "config.json: missing codec_language_id.english".to_string())?,
        vocab: get(tc, "vocab_size")? as usize,
        n_groups: get(tc, "num_code_groups")? as usize,
        hidden: get(tc, "hidden_size")? as usize,
    })
}

/// sha256 over the sorted `name:sha256(file)` lines of the loaded
/// graphs — the desktop driver's weights-pin construction, applied
/// to the ONNX artefact set.
fn weights_sha256(model_dir: &Path, files: &[&str]) -> R<String> {
    let mut names: Vec<&str> = files.to_vec();
    names.sort_unstable();
    let mut lines = Vec::new();
    for name in names {
        let bytes = fs::read(model_dir.join(name))
            .map_err(|e| format!("read graph {name}: {e}"))?;
        lines.push(format!("{name}:{:x}", Sha256::digest(&bytes)));
    }
    Ok(format!("{:x}", Sha256::digest(lines.join("\n").as_bytes())))
}

fn load_session(env: &Environment, model_dir: &Path, file: &str) -> R<Session> {
    Session::builder(env)
        .map_err(|e| format!("ort builder: {e}"))?
        .with_intra_threads(4)
        .map_err(|e| format!("ort threads: {e}"))?
        .commit_from_file(model_dir.join(file))
        .map_err(|e| format!("load {file}: {e}"))
}

/// Run a session with named owned tensors; return every output as
/// (shape, data) in graph output order.
fn run_f32(session: &mut Session, inputs: Vec<(String, Value)>) -> R<Vec<(Vec<i64>, Vec<f32>)>> {
    let out_names: Vec<String> = session
        .outputs()
        .iter()
        .map(|o| o.name().to_string())
        .collect();
    let outputs = session
        .run(inputs)
        .map_err(|e| format!("session run: {e}"))?;
    let mut collected = Vec::with_capacity(out_names.len());
    for name in &out_names {
        let value = &outputs[name.as_str()];
        let (shape, data) = value
            .try_extract_tensor::<f32>()
            .map_err(|e| format!("extract {name}: {e}"))?;
        collected.push((shape.to_vec(), data.to_vec()));
    }
    Ok(collected)
}

fn tensor_f32(shape: Vec<usize>, data: Vec<f32>) -> R<Value> {
    Tensor::from_array((shape, data))
        .map(|t| t.into())
        .map_err(|e| format!("tensor build: {e}"))
}

fn tensor_i64(shape: Vec<usize>, data: Vec<i64>) -> R<Value> {
    Tensor::from_array((shape, data))
        .map(|t| t.into())
        .map_err(|e| format!("tensor build: {e}"))
}

/// One graph call: int64 ids `[1, T]` in → fp32 tensor out.
fn embed(session: &mut Session, input: &str, ids: &[i64]) -> R<(Vec<i64>, Vec<f32>)> {
    let value = tensor_i64(vec![1, ids.len()], ids.to_vec())?;
    let mut out = run_f32(session, vec![(input.to_string(), value)])?;
    if out.len() != 1 {
        return err(format!("embed graph returned {} outputs", out.len()));
    }
    Ok(out.remove(0))
}

// ── sampling (port of the reference `_sample` + penalty) ────────

struct Rng(u64);

impl Rng {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    /// Uniform in [0, 1).
    fn next_f64(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }
}

fn apply_repetition_penalty(logits: &mut [f64], prev: &[usize], penalty: f64) {
    if penalty == 1.0 {
        return;
    }
    let mut seen: Vec<usize> = prev.to_vec();
    seen.sort_unstable();
    seen.dedup();
    for i in seen {
        if logits[i] < 0.0 {
            logits[i] *= penalty;
        } else {
            logits[i] /= penalty;
        }
    }
}

fn sample(logits: &[f32], temperature: f64, top_k: usize, top_p: f64, rng: &mut Rng) -> usize {
    let mut l: Vec<f64> = logits
        .iter()
        .map(|&x| x as f64 / temperature.max(1e-6))
        .collect();
    if top_k > 0 {
        let k = top_k.min(l.len());
        let mut sorted = l.clone();
        sorted.sort_by(|a, b| b.partial_cmp(a).unwrap_or(std::cmp::Ordering::Equal));
        let kth = sorted[k - 1];
        for v in l.iter_mut() {
            if *v < kth {
                *v = f64::NEG_INFINITY;
            }
        }
    }
    let max = l.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
    let mut probs: Vec<f64> = l.iter().map(|&v| (v - max).exp()).collect();
    let sum: f64 = probs.iter().sum();
    for p in probs.iter_mut() {
        *p /= sum;
    }
    if top_p < 1.0 {
        let mut order: Vec<usize> = (0..probs.len()).collect();
        order.sort_by(|&a, &b| probs[b].partial_cmp(&probs[a]).unwrap_or(std::cmp::Ordering::Equal));
        let mut keep = vec![false; probs.len()];
        let mut csum = 0.0;
        for &idx in &order {
            keep[idx] = true;
            csum += probs[idx];
            if csum >= top_p {
                break;
            }
        }
        let mut kept_sum = 0.0;
        for (i, p) in probs.iter_mut().enumerate() {
            if keep[i] {
                kept_sum += *p;
            } else {
                *p = 0.0;
            }
        }
        for p in probs.iter_mut() {
            *p /= kept_sum;
        }
    }
    let u = rng.next_f64();
    let mut acc = 0.0;
    for (i, &p) in probs.iter().enumerate() {
        acc += p;
        if u < acc {
            return i;
        }
    }
    probs.len() - 1
}

// ── the model ────────────────────────────────────────────────────

struct Model {
    _env: Environment,
    ids: Ids,
    tok: Tokenizer,
    text_embed: Session,
    codec_embed: Session,
    residual_embed: Session,
    code_predictor: Session,
    talker: Session,
    tok_decoder: Session,
    past_names: Vec<String>,
}

impl Model {
    fn load(model_dir: &Path) -> R<(Model, String)> {
        let env = ort::init()
            .with_name("torori-tts-driver")
            .build()
            .map_err(|e| format!("ort environment: {e}"))?;
        let ids = load_ids(model_dir)?;
        let tok = Tokenizer::from_file(model_dir.join("tokenizer.json"))
            .map_err(|e| format!("tokenizer.json: {e}"))?;
        let text_embed = load_session(&env, model_dir, "text_embed.onnx")?;
        let codec_embed = load_session(&env, model_dir, "codec_embed.onnx")?;
        let residual_embed = load_session(&env, model_dir, "residual_embed.onnx")?;
        let code_predictor = load_session(&env, model_dir, "code_predictor.onnx")?;
        let talker = load_session(&env, model_dir, "talker_cache.onnx")?;
        let tok_decoder = load_session(&env, model_dir, "tok_decoder.onnx")?;
        let past_names: Vec<String> = talker
            .inputs()
            .iter()
            .skip(3)
            .map(|i| i.name().to_string())
            .collect();
        if past_names.is_empty() {
            return err("talker_cache.onnx exposes no past_kv inputs");
        }
        let graph_files = vec![
            "talker_cache.onnx",
            "text_embed.onnx",
            "codec_embed.onnx",
            "residual_embed.onnx",
            "code_predictor.onnx",
            "tok_decoder.onnx",
        ];
        let pin = weights_sha256(model_dir, &graph_files)?;
        Ok((
            Model {
                _env: env,
                ids,
                tok,
                text_embed,
                codec_embed,
                residual_embed,
                code_predictor,
                talker,
                tok_decoder,
                past_names,
            },
            pin,
        ))
    }

    /// Encode plain text (no added specials) to ids.
    fn encode_text(&self, text: &str) -> R<Vec<i64>> {
        let enc = self
            .tok
            .encode(text, false)
            .map_err(|e| format!("tokenize: {e}"))?;
        Ok(enc.get_ids().iter().map(|&i| i as i64).collect())
    }

    /// The assistant-template ids for `text`:
    /// `<|im_start|>assistant\n{text}<|im_end|>\n<|im_start|>assistant\n`.
    /// Assembled from segments so the special-token ids are exact;
    /// structure is asserted against the checkpoint's known ids.
    fn assistant_ids(&self, text: &str) -> R<Vec<i64>> {
        let mut ids = vec![151_644];
        ids.extend(self.encode_text("assistant\n")?);
        ids.extend(self.encode_text(text)?);
        ids.push(151_645);
        ids.extend(self.encode_text("\n")?);
        ids.push(151_644);
        ids.extend(self.encode_text("assistant\n")?);
        if ids.len() < 9
            || ids[..3] != [151_644, 77_091, 198]
            || ids[ids.len() - 5..] != [151_645, 198, 151_644, 77_091, 198]
        {
            return err(format!(
                "tokenizer template mismatch: assistant ids {ids:?} do not carry the expected role/trailing structure"
            ));
        }
        Ok(ids)
    }

    /// The user-template ids for the VoiceDesign instruction:
    /// `<|im_start|>user\n{instruct}<|im_end|>\n`.
    fn instruct_ids(&self, instruct: &str) -> R<Vec<i64>> {
        let mut ids = vec![151_644];
        ids.extend(self.encode_text("user\n")?);
        ids.extend(self.encode_text(instruct)?);
        ids.push(151_645);
        ids.extend(self.encode_text("\n")?);
        Ok(ids)
    }

    fn embed_text(&mut self, ids: &[i64]) -> R<Vec<f32>> {
        Ok(embed(&mut self.text_embed, "text_ids", ids)?.1)
    }

    fn embed_codec(&mut self, ids: &[i64]) -> R<Vec<f32>> {
        Ok(embed(&mut self.codec_embed, "codec_ids", ids)?.1)
    }

    /// One talker_cache call. `embeds` is `[cur, hidden]` row-major;
    /// `past` holds one (shape, data) per past input, in order.
    /// Returns (logits `[cur, vocab]`, hidden `[cur, hidden]`, present).
    fn talker_step(
        &mut self,
        embeds: &[f32],
        cur: usize,
        total_before: usize,
        past: &[(Vec<i64>, Vec<f32>)],
    ) -> R<(Vec<f32>, Vec<f32>, Vec<(Vec<i64>, Vec<f32>)>)> {
        let total = total_before + cur;
        let mut pos = Vec::with_capacity(3 * cur);
        for _ in 0..3 {
            for i in 0..cur {
                pos.push((total_before + i) as i64);
            }
        }
        let mut inputs: Vec<(String, Value)> = Vec::with_capacity(3 + past.len());
        inputs.push((
            "inputs_embeds".to_string(),
            tensor_f32(vec![1, cur, self.ids.hidden], embeds.to_vec())?,
        ));
        inputs.push((
            "position_ids".to_string(),
            tensor_i64(vec![3, 1, cur], pos)?,
        ));
        inputs.push((
            "attention_mask".to_string(),
            tensor_i64(vec![1, total], vec![1i64; total])?,
        ));
        for (name, (shape, data)) in self.past_names.iter().zip(past.iter()) {
            let shape_usize: Vec<usize> = shape.iter().map(|&d| d as usize).collect();
            inputs.push((name.clone(), tensor_f32(shape_usize, data.clone())?));
        }
        let out = run_f32(&mut self.talker, inputs)?;
        if out.len() != 2 + past.len() {
            return err(format!(
                "talker_cache returned {} outputs, expected {}",
                out.len(),
                2 + past.len()
            ));
        }
        let mut it = out.into_iter();
        let logits = it.next().unwrap().1;
        let hidden = it.next().unwrap().1;
        let present: Vec<(Vec<i64>, Vec<f32>)> = it.collect();
        Ok((logits, hidden, present))
    }

    /// Code predictor: (talker hidden `[hidden]`, codes `[n_groups]`)
    /// → group logits `[n_groups - 1, group_vocab]` row-major.
    fn predict_residual(&mut self, hidden: &[f32], codes: &[i64]) -> R<Vec<f32>> {
        let h = tensor_f32(vec![1, self.ids.hidden], hidden.to_vec())?;
        let c = tensor_i64(vec![1, codes.len()], codes.to_vec())?;
        let mut out = run_f32(
            &mut self.code_predictor,
            vec![
                ("talker_hidden".to_string(), h),
                ("codec_ids".to_string(), c),
            ],
        )?;
        if out.len() != 1 {
            return err("code_predictor returned != 1 outputs");
        }
        Ok(out.remove(0).1)
    }

    /// Sum of per-group codec embeddings: codes `[n_groups]` → `[hidden]`.
    fn step_embed(&mut self, codes: &[i64]) -> R<Vec<f32>> {
        let (_, data) = embed(&mut self.residual_embed, "codec_ids", codes)?;
        Ok(data)
    }

    /// Decode codes to a 24 kHz mono waveform through the
    /// fixed-25-frame codec decoder (chunked, tail trimmed — the
    /// reference `decode_chunked` construction).
    fn decode(&mut self, frames: &[Vec<i64>]) -> R<Vec<f32>> {
        let g = self.ids.n_groups;
        let mut out: Vec<f32> = Vec::new();
        let mut s = 0;
        while s < frames.len() {
            let chunk_len = DEC_FRAMES.min(frames.len() - s);
            let mut codes = vec![0i64; DEC_FRAMES * g];
            for i in 0..DEC_FRAMES {
                let src = &frames[s + (i % chunk_len)];
                codes[i * g..(i + 1) * g].copy_from_slice(src);
            }
            let input = tensor_i64(vec![1, DEC_FRAMES, g], codes)?;
            let mut res = run_f32(
                &mut self.tok_decoder,
                vec![("audio_codes".to_string(), input)],
            )?;
            if res.len() != 1 {
                return err("tok_decoder returned != 1 outputs");
            }
            let wav = res.remove(0).1;
            if chunk_len < DEC_FRAMES {
                let keep = (wav.len() as f64 * chunk_len as f64 / DEC_FRAMES as f64).round()
                    as usize;
                out.extend_from_slice(&wav[..keep.min(wav.len())]);
                break;
            }
            out.extend_from_slice(&wav);
            s += DEC_FRAMES;
        }
        Ok(out)
    }

    /// Generate the code frames for one take (the reference
    /// voice-design AR loop over the KV-cache talker).
    fn generate(
        &mut self,
        text: &str,
        instruct: &str,
        seed: u64,
        temperature: f64,
        top_p: f64,
        max_new_tokens: usize,
    ) -> R<Vec<Vec<i64>>> {
        let ids = self.ids.clone();
        let ids = &ids;
        let h = ids.hidden;
        let input_ids = self.assistant_ids(text)?;

        // Special text embeds: [bos, eos, pad] rows.
        let spec = self.embed_text(&[ids.tts_bos, ids.tts_eos, ids.tts_pad])?;
        let bos_e = &spec[0..h];
        let eos_e = &spec[h..2 * h];
        let pad_e = &spec[2 * h..3 * h];

        // Codec prefill: language tag block + [pad, bos] block.
        let mut codec_input = self.embed_codec(&[
            ids.codec_think,
            ids.codec_think_bos,
            ids.codec_lang_en,
            ids.codec_think_eos,
        ])?;
        codec_input.extend(self.embed_codec(&[ids.codec_pad, ids.codec_bos])?);
        let codec_rows = codec_input.len() / h;

        // Talker prefill assembly (non-streaming mode).
        let mut talker_in: Vec<f32> = Vec::new();
        talker_in.extend(self.embed_text(&input_ids[..3])?); // role
        // pad_block: (codec_rows - 2) pad rows + bos row, summed
        // with codec_input rows [.. codec_rows - 1].
        for r in 0..codec_rows - 1 {
            let base = if r < codec_rows - 2 { pad_e } else { bos_e };
            for k in 0..h {
                talker_in.push(base[k] + codec_input[r * h + k]);
            }
        }
        // block1: text body + eos, summed with codec_pad embeds.
        let body = &input_ids[3..input_ids.len() - 5];
        let mut block1 = self.embed_text(body)?;
        block1.extend(eos_e.iter().copied());
        let pad_row = self.embed_codec(&[ids.codec_pad])?;
        for r in 0..(body.len() + 1) {
            for k in 0..h {
                block1[r * h + k] += pad_row[k];
            }
        }
        talker_in.extend(block1);
        // block2: pad + codec_bos.
        let bos_row = self.embed_codec(&[ids.codec_bos])?;
        for k in 0..h {
            talker_in.push(pad_e[k] + bos_row[k]);
        }
        // VoiceDesign instruct prefix goes first.
        if !instruct.is_empty() {
            let prefix = self.embed_text(&self.instruct_ids(instruct)?)?;
            let mut with_prefix = prefix;
            with_prefix.extend(talker_in);
            talker_in = with_prefix;
        }
        let trailing: Vec<f32> = pad_e.to_vec();

        // KV-cache state: one empty [1, kv_heads, 0, head_dim] per
        // past input; head dims are read back from the first run.
        let mut past: Vec<(Vec<i64>, Vec<f32>)> = self
            .past_names
            .iter()
            .map(|_| (vec![1, 8, 0, 128], Vec::new()))
            .collect();
        let t0 = talker_in.len() / h;
        let (mut logits, mut hidden, present) = self.talker_step(&talker_in, t0, 0, &past)?;
        past = present;
        let mut total = t0;

        let mut rng = Rng(seed);
        let mut frames: Vec<Vec<i64>> = Vec::new();
        let mut prev_first: Vec<usize> = Vec::new();
        for _step in 0..max_new_tokens {
            // First codebook from the talker's last-position logits.
            let last = logits.len() - ids.vocab;
            let mut first: Vec<f64> = logits[last..].iter().map(|&x| x as f64).collect();
            // Suppress the codec special range except codec_eos.
            for i in (ids.vocab - 1024)..ids.vocab {
                if i as i64 != ids.codec_eos {
                    first[i] = f64::NEG_INFINITY;
                }
            }
            apply_repetition_penalty(&mut first, &prev_first, REPETITION_PENALTY);
            let first32: Vec<f32> = first.iter().map(|&x| x as f32).collect();
            let code0 = sample(&first32, temperature, TOP_K, top_p, &mut rng);
            if code0 as i64 == ids.codec_eos {
                break;
            }
            prev_first.push(code0);
            // Residual codebooks from the code predictor,
            // teacher-forced one group at a time.
            let hlast = hidden[hidden.len() - h..].to_vec();
            let mut codes = vec![0i64; ids.n_groups];
            codes[0] = code0 as i64;
            // group logits row width = predictor vocab (2048).
            for j in 1..ids.n_groups {
                let gl = self.predict_residual(&hlast, &codes)?;
                let row_width = gl.len() / (ids.n_groups - 1);
                let row = &gl[(j - 1) * row_width..j * row_width];
                codes[j] = sample(row, SUB_TEMPERATURE, SUB_TOP_K, SUB_TOP_P, &mut rng) as i64;
            }
            frames.push(codes.clone());
            // Next talker input: step embedding + trailing pad.
            let mut next = self.step_embed(&codes)?;
            for k in 0..h {
                next[k] += trailing[k];
            }
            let (l, hd, present) = self.talker_step(&next, 1, total, &past)?;
            logits = l;
            hidden = hd;
            past = present;
            total += 1;
        }
        Ok(frames)
    }
}

// ── WAV out (mono 16-bit PCM; the server's reader resamples) ────

fn write_wav16(path: &Path, samples: &[f32], sample_rate: u32) -> R<()> {
    let n = samples.len() as u32;
    let mut buf: Vec<u8> = Vec::with_capacity(44 + 2 * samples.len());
    buf.extend(b"RIFF");
    buf.extend((36 + 2 * n).to_le_bytes());
    buf.extend(b"WAVE");
    buf.extend(b"fmt ");
    buf.extend(16u32.to_le_bytes());
    buf.extend(1u16.to_le_bytes()); // PCM
    buf.extend(1u16.to_le_bytes()); // mono
    buf.extend(sample_rate.to_le_bytes());
    buf.extend((sample_rate * 2).to_le_bytes());
    buf.extend(2u16.to_le_bytes());
    buf.extend(16u16.to_le_bytes());
    buf.extend(b"data");
    buf.extend((2 * n).to_le_bytes());
    for &s in samples {
        let v = (s.clamp(-1.0, 1.0) * 32_767.0).round() as i16;
        buf.extend(v.to_le_bytes());
    }
    fs::write(path, buf).map_err(|e| format!("write {}: {e}", path.display()))
}

fn model_dir() -> PathBuf {
    if let Some(d) = env::var_os("TORORI_TTS_MODEL_DIR") {
        return PathBuf::from(d);
    }
    let exe = env::current_exe().unwrap_or_else(|_| PathBuf::from("."));
    exe.parent()
        .map(|p| p.join("torori-tts-model"))
        .unwrap_or_else(|| PathBuf::from("torori-tts-model"))
}

fn real_main() -> R<()> {
    let args: Vec<String> = env::args().collect();
    let mut request_path: Option<PathBuf> = None;
    let mut out_dir: Option<PathBuf> = None;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--request" => {
                i += 1;
                request_path = args.get(i).map(PathBuf::from);
            }
            "--out" => {
                i += 1;
                out_dir = args.get(i).map(PathBuf::from);
            }
            other => return err(format!("unknown argument {other}")),
        }
        i += 1;
    }
    let request_path = request_path.ok_or("--request is required")?;
    let out_dir = out_dir.ok_or("--out is required")?;
    let req_text = fs::read_to_string(&request_path)
        .map_err(|e| format!("read request: {e}"))?;
    let req: Request =
        serde_json::from_str(&req_text).map_err(|e| format!("request parse: {e}"))?;
    fs::create_dir_all(&out_dir).map_err(|e| format!("mkdir out: {e}"))?;

    let dir = model_dir();
    let (mut model, pin) = Model::load(&dir)?;

    let mut takes = Vec::new();
    for take in 0..req.takes {
        let seed = req.seed + take;
        let frames = model.generate(
            &req.text,
            &req.instruct,
            seed,
            req.temperature,
            req.top_p,
            req.max_new_tokens,
        )?;
        if frames.is_empty() {
            return err("model generated no frames (immediate EOS)");
        }
        let wav = model.decode(&frames)?;
        let name = format!("take{take}.wav");
        write_wav16(&out_dir.join(&name), &wav, SAMPLE_RATE)?;
        println!(
            "GEN take{take} seed={seed} sr={SAMPLE_RATE} dur={:.2}s",
            wav.len() as f64 / SAMPLE_RATE as f64
        );
        takes.push(json!({"file": name, "seed": seed}));
    }
    let result = json!({
        "model": MODEL_ID,
        "weights_sha256": pin,
        "sample_rate": SAMPLE_RATE,
        "takes": takes,
    });
    fs::write(
        out_dir.join("result.json"),
        serde_json::to_string_pretty(&result).map_err(|e| format!("result encode: {e}"))?,
    )
    .map_err(|e| format!("write result.json: {e}"))?;
    println!("TORORI_TTS_DRIVER_DONE");
    Ok(())
}

fn main() -> ExitCode {
    match real_main() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("torori-tts-driver: {e}");
            ExitCode::FAILURE
        }
    }
}
