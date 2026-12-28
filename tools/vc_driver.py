#!/usr/bin/env python3
"""torori vc driver: the neural half of the voice-changer node.

Batch contract (the qwen_driver shape): invoked as
`<driver command> --request <req.json> --out <dir>`. The request
names exactly two artefacts — the estate-converted ONNX graphs
`hubert_base.onnx` and `rmvpe.onnx` — whose sha256 the server has
already verified against its pins before invoking this driver.
This driver loads NOTHING else: no pickle checkpoints, no network,
no other model files. It reports the sha256 of the two files it
actually loaded in result.json; the server refuses the conversion
if those hashes differ from its pins.

Per request segment (a 16 kHz mono WAV slice cut by the server's
chunk plan) the driver writes:
  seg<i>.feat.f32  HuBERT features768, float32 LE, frames x 768
  seg<i>.f0.json   {"f0_hz": [...]} RMVPE pitch at 100 fps,
                   0.0 on frames whose salience peak is <= 0.03

All streaming math (chunk plan, stitch, retrieval blend, protect,
F0 conditioning) lives in the Rust core (src/vc.rs); this driver is
a thin neural runner over the two pinned graphs.

RMVPE frontend/decode follow the upstream RMVPE spec (the same
reconstruction verified in the conversion stage): conv-style STFT
(no centering, no padding, periodic Hann, win 1024, hop 160),
librosa HTK mel (128 bins, 30-8000 Hz), log clamp 1e-5; decode by
local average (+/-4 bins) around the salience argmax with
cents(b) = 20*b + 1997.3794084376191, f0 = 10 * 2^(cents/1200).
"""

import argparse
import hashlib
import json
import os
import sys

import numpy as np

SR = 16000
WIN = 1024
HOP = 160
N_MELS = 128
CENTS_OFFSET = 1997.3794084376191
VOICED_THRED = 0.03


def sha256_file(path):
    h = hashlib.sha256()
    with open(path, "rb") as fh:
        for block in iter(lambda: fh.read(1 << 20), b""):
            h.update(block)
    return h.hexdigest()


def mel_basis():
    import librosa

    return librosa.filters.mel(
        sr=SR, n_fft=WIN, n_mels=N_MELS, fmin=30.0, fmax=8000.0, htk=True
    ).astype(np.float32)


def mel_spectrogram(wav, basis, window):
    """Magnitude STFT (no centering/padding) projected to log-mel."""
    n_frames = (len(wav) - WIN) // HOP + 1
    if n_frames < 1:
        raise ValueError("segment shorter than one RMVPE window")
    frames = np.lib.stride_tricks.as_strided(
        wav, shape=(n_frames, WIN), strides=(wav.strides[0] * HOP, wav.strides[0])
    )
    spec = np.abs(np.fft.rfft(frames * window, n=WIN, axis=1))  # (T, 513)
    mel = spec @ basis.T  # (T, 128)
    return np.log(np.maximum(mel, 1e-5)).astype(np.float32)


def decode_f0(salience):
    """salience: (T, 360) probabilities -> f0 Hz list, 0.0 unvoiced."""
    out = []
    for row in salience:
        peak = int(np.argmax(row))
        if row[peak] <= VOICED_THRED:
            out.append(0.0)
            continue
        lo = max(0, peak - 4)
        hi = min(row.shape[0], peak + 5)
        cents = 20.0 * np.arange(lo, hi) + CENTS_OFFSET
        avg = float(np.sum(cents * row[lo:hi]) / np.sum(row[lo:hi]))
        out.append(float(10.0 * 2.0 ** (avg / 1200.0)))
    return out


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--request", required=True)
    ap.add_argument("--out", required=True)
    args = ap.parse_args()

    with open(args.request, encoding="utf-8") as fh:
        req = json.load(fh)
    os.makedirs(args.out, exist_ok=True)

    import onnxruntime as ort
    import soundfile as sf

    device = os.environ.get("TORORI_VC_DEVICE", "cpu").lower()
    providers = (
        ["CUDAExecutionProvider", "CPUExecutionProvider"]
        if device == "cuda"
        else ["CPUExecutionProvider"]
    )
    hubert = ort.InferenceSession(req["hubert_onnx"], providers=providers)
    rmvpe = ort.InferenceSession(req["rmvpe_onnx"], providers=providers)

    basis = mel_basis()
    window = np.hanning(WIN + 1)[:-1].astype(np.float32)  # periodic Hann

    segments = []
    for i, seg in enumerate(req["segments"]):
        wav, sr = sf.read(seg["wav"], dtype="float32", always_2d=False)
        if sr != SR:
            raise ValueError(f"segment sample rate {sr} != {SR}")
        if wav.ndim > 1:
            wav = wav[:, 0]
        wav = np.ascontiguousarray(wav, dtype=np.float32)

        feats = hubert.run(["features768"], {"audio": wav[None, :]})[0][0]
        feat_name = f"seg{i}.feat.f32"
        np.ascontiguousarray(feats, dtype=np.float32).tofile(
            os.path.join(args.out, feat_name)
        )

        mel = mel_spectrogram(wav, basis, window)
        salience = rmvpe.run(["salience"], {"mel": mel[None, None, :, :]})[0][0]
        f0 = decode_f0(salience)
        f0_name = f"seg{i}.f0.json"
        with open(os.path.join(args.out, f0_name), "w", encoding="utf-8") as fh:
            json.dump({"f0_hz": f0}, fh)

        segments.append(
            {
                "features": feat_name,
                "feature_frames": int(feats.shape[0]),
                "f0": f0_name,
                "f0_frames": len(f0),
            }
        )

    result = {
        "hubert_sha256": sha256_file(req["hubert_onnx"]),
        "rmvpe_sha256": sha256_file(req["rmvpe_onnx"]),
        "segments": segments,
    }
    with open(os.path.join(args.out, "result.json"), "w", encoding="utf-8") as fh:
        json.dump(result, fh)
    return 0


if __name__ == "__main__":
    sys.exit(main())
