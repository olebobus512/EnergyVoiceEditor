"""EVE local DiffSinger ONNX adapter, verified with Qixuan 2.7 + PC-NSF 2025.02.

One bounded job per process. stdout is JSONL control/events; WAV never travels as
JSON. Rust supervises timeout/cancel by terminating this process, including ONNX.
No code from a voicebank is imported or executed.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import sys
import time
import wave

from score import PPQ, validate_score, pronunciation, load_dictionary

ADAPTER = "eve-diffsinger-onnx/1"
BANK_FOLDER = "models/qixuan/Qixuan_v2.7.0_DiffSinger_OpenUtau"
ENGLISH_VOWELS = {
    "en/aa", "en/ae", "en/ah", "en/ao", "en/aw", "en/ay", "en/eh", "en/er",
    "en/ey", "en/ih", "en/iy", "en/ow", "en/oy", "en/uh", "en/uw",
}


def emit(event, **data):
    print(json.dumps({"apiVersion": 1, "event": event, **data}, ensure_ascii=False), flush=True)


def file_hash(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def cache_key(score, assets):
    # JSON 120 and 120.0 represent the same tempo across TS/Rust/Python.
    payload = {"adapter": ADAPTER, "score": {**score, "tempo": float(score["tempo"])}, "assets": assets}
    return hashlib.sha256(json.dumps(payload, sort_keys=True, separators=(",", ":"), ensure_ascii=False).encode()).hexdigest()


def asset(root, relative):
    path = (root / relative).resolve()
    if not path.is_relative_to(root.resolve()) or not path.is_file():
        raise ValueError(f"MODEL_PATH: missing or out-of-root model asset: {relative}")
    if path.stat().st_size > 1024 * 1024 * 1024:
        raise ValueError("MODEL_SIZE: asset exceeds 1 GiB")
    return path


def verify_assets(root):
    expected = json.loads(Path(__file__).with_name("model-assets.json").read_text())
    for relative, digest in expected.items():
        if file_hash(asset(root, relative)) != digest:
            raise ValueError(f"MODEL_HASH: unexpected asset {relative}; install the supported, unmodified release")
    return expected


def render(root, output, score):
    import numpy as np
    import onnxruntime as ort
    import yaml
    started = time.monotonic()
    score = validate_score(score)
    emit("progress", progress=0.02, stage="verify")
    hashes = verify_assets(root)
    requested_provider = os.environ.get("EVE_ONNX_PROVIDER", "cpu").strip().lower()
    available_providers = ort.get_available_providers()
    if requested_provider == "dml" and "DmlExecutionProvider" in available_providers:
        active_providers = ["DmlExecutionProvider", "CPUExecutionProvider"]
    else:
        active_providers = ["CPUExecutionProvider"]
    try:
        onnx_threads = max(1, min(16, int(os.environ.get("EVE_ONNX_THREADS", "4"))))
    except ValueError:
        onnx_threads = 4
    cache_enabled = os.environ.get("EVE_SINGING_CACHE", "1") != "0"

    hashes = {**hashes, "backend.py": file_hash(Path(__file__)), "score.py": file_hash(Path(__file__).with_name("score.py")),
              "onnxruntime": ort.__version__, "numpy": np.__version__, "provider": active_providers[0]}
    key = cache_key(score, hashes)
    output.mkdir(parents=True, exist_ok=True)
    final, metadata = output / (key + ".wav"), output / (key + ".json")
    if cache_enabled and final.is_file() and metadata.is_file():
        try:
            result = json.loads(metadata.read_text(encoding="utf-8"))
            if result["sha256"] == file_hash(final):
                emit("complete", **{**result, "path": str(final.resolve()), "cacheHit": True, "elapsedSec": time.monotonic() - started})
                return
        except (OSError, ValueError, KeyError):
            pass
    bank = root / BANK_FOLDER
    def config(folder):
        return yaml.load((folder / "dsconfig.yaml").read_text(encoding="utf-8"), Loader=yaml.CSafeLoader)
    acoustic_cfg = config(bank)
    sr, hop = acoustic_cfg["sample_rate"], acoustic_cfg["hop_size"]
    frame_sec = hop / sr
    head, tail = round(.12 / frame_sec), round(.18 / frame_sec)
    inventory = json.loads((bank / acoustic_cfg["phonemes"]).read_text())
    dictionary = load_dictionary(bank / "dsdur/dsdict-en.yaml")
    params = score.get("parameters") or {}
    pitch_shift = float(params.get("pitchShift", 0.0))
    vibrato_depth = float(params.get("vibratoDepth", 0.0))
    vibrato_rate = float(params.get("vibratoRate", 5.5))
    breathiness_offset = float(params.get("breathiness", 0.0))
    energy_offset = float(params.get("energy", 0.0))
    gender_val = float(params.get("gender", 0.0))
    phoneme_timing = float(params.get("phonemeTiming", 1.0))

    groups = [(["SP"], head, score["notes"][0]["midi"])]
    previous = 0
    last_vowel = None
    for index, note in enumerate(score["notes"], start=1):
        start = round(note["startTick"] * 60 / (score["tempo"] * PPQ * frame_sec))
        end = round((note["startTick"] + note["durationTick"]) * 60 / (score["tempo"] * PPQ * frame_sec))
        if start > previous:
            groups.append((["SP"], start - previous, note["midi"]))
        raw_lyric = note["lyric"].strip()
        if raw_lyric == "-":
            if not last_vowel:
                raise ValueError(f"NOTE {index}: continuation '-' requires a preceding sung note")
            phones = [last_vowel]
        else:
            try:
                phones = pronunciation(raw_lyric, dictionary, inventory)
            except ValueError as error:
                raise ValueError(f"NOTE {index}: {error}") from error
            vowels = [p for p in phones if p in ENGLISH_VOWELS]
            non_sp = [p for p in phones if p not in ("SP", "AP")]
            if vowels:
                last_vowel = vowels[-1]
            elif non_sp:
                last_vowel = non_sp[-1]
        if end - start < len(phones):
            raise ValueError("TIMING: too many phonemes for the note duration")
        groups.append((phones, end - start, note["midi"]))
        previous = end
    groups.append((["SP"], tail, score["notes"][-1]["midi"]))
    phones = [p for g, _, _ in groups for p in g]
    def i64(v): return np.asarray(v, dtype=np.int64)
    def f32(v): return np.asarray(v, dtype=np.float32)
    steps = i64(8 if score["quality"] == "draft" else 32)
    ort.set_seed(score["seed"])
    def session(path):
        options = ort.SessionOptions()
        options.intra_op_num_threads = onnx_threads
        options.inter_op_num_threads = 1
        options.log_severity_level = 3
        # Avoid expensive model rewrite/constant-folding at each cold start.
        options.graph_optimization_level = ort.GraphOptimizationLevel.ORT_ENABLE_BASIC
        return ort.InferenceSession(str(path), options, providers=active_providers)
    def run(path, values):
        s = session(path)
        expected = {i.name for i in s.get_inputs()}
        if expected != set(values):
            raise ValueError(f"MODEL_INPUTS: incompatible {path.name}: {expected ^ set(values)}")
        return s.run(None, values)
    def encoded(folder, cfg):
        inv = json.loads((folder / cfg["phonemes"]).read_text())
        languages = json.loads((folder / cfg["languages"]).read_text())
        return {"tokens": i64([[inv[p] for p in phones]]),
                "languages": i64([[languages.get(p.split('/')[0], 0) for p in phones]])}
    emit("progress", progress=.15, stage="phonemes")
    dur_dir = bank / "dsdur"
    dur_cfg = config(dur_dir)
    encoder, masks = run(dur_dir / dur_cfg["linguistic"], {
        **encoded(dur_dir, dur_cfg), "word_div": i64([[len(g) for g, _, _ in groups]]),
        "word_dur": i64([[n for _, n, _ in groups]])})
    shifted_ph_midi = [max(36, min(96, round(midi + pitch_shift))) for g, _, midi in groups for _ in g]
    predictions = run(dur_dir / dur_cfg["dur"], {"encoder_out": encoder, "x_masks": masks,
        "ph_midi": i64([shifted_ph_midi])})[0][0]
    # Preserve every note boundary exactly after model duration prediction.
    durations, cursor = [], 0
    for g, frames, _ in groups:
        weights = np.maximum(predictions[cursor:cursor + len(g)], .001)
        if not np.isfinite(weights).all(): raise ValueError("MODEL_OUTPUT: invalid durations")
        values = (frames - len(g)) * weights / weights.sum()
        counts = np.floor(values).astype(np.int64) + 1
        for idx in np.argsort(-(values - np.floor(values)))[:frames - int(counts.sum())]:
            counts[idx] += 1
        durations.extend(counts.tolist()); cursor += len(g)
    ph_dur = i64([durations])
    pitch_frames = []
    for g, frames, midi in groups:
        base_pitch = max(36.0, min(96.0, float(midi) + pitch_shift))
        is_voiced = any(p not in ("SP", "AP") for p in g)
        dur_sec = frames * frame_sec
        if is_voiced and vibrato_depth > 0.001 and dur_sec >= 0.30:
            amp_st = vibrato_depth * 0.80
            for k in range(frames):
                t_note = k * frame_sec
                ramp = min(1.0, t_note / 0.18)
                pitch_frames.append(base_pitch + amp_st * ramp * np.sin(2.0 * np.pi * vibrato_rate * t_note))
        else:
            pitch_frames.extend([base_pitch] * frames)
    pitch = f32([pitch_frames])
    f0 = (440 * np.power(2, (pitch - 69) / 12)).astype(np.float32)
    emit("progress", progress=.3, stage="expression")
    var_dir = bank / "dsvariance"
    var_cfg = config(var_dir)
    encoder, _ = run(var_dir / var_cfg["linguistic"], {**encoded(var_dir, var_cfg), "ph_dur": ph_dur})
    breath, voicing = run(var_dir / var_cfg["variance"], {"encoder_out": encoder, "ph_dur": ph_dur,
        "pitch": pitch, "breathiness": np.zeros_like(pitch), "voicing": np.zeros_like(pitch),
        "retake": np.ones((*pitch.shape, 2), dtype=bool), "steps": steps})
    if abs(breathiness_offset) > 1e-4:
        breath = np.clip(breath + breathiness_offset * 12.0, -96.0, 0.0).astype(np.float32)
    if abs(energy_offset) > 1e-4:
        voicing = np.clip(voicing + energy_offset * 12.0, -96.0, 0.0).astype(np.float32)
    emit("progress", progress=.45, stage="acoustic")
    mel = run(bank / acoustic_cfg["acoustic"], {**encoded(bank, acoustic_cfg), "durations": ph_dur,
        "f0": f0, "breathiness": breath, "voicing": voicing,
        "gender": np.full_like(pitch, gender_val, dtype=np.float32),
        "velocity": np.full_like(pitch, phoneme_timing, dtype=np.float32),
        "depth": f32(acoustic_cfg["max_depth"]), "steps": steps})[0]
    emit("progress", progress=.8, stage="vocoder")
    voc_dir = root / "models/vocoder"
    voc_cfg = yaml.load((voc_dir / "vocoder.yaml").read_text(), Loader=yaml.CSafeLoader)
    if any(acoustic_cfg[k] != voc_cfg[k] for k in ("sample_rate", "hop_size", "num_mel_bins", "mel_base")):
        raise ValueError("VOCODER: incompatible acoustic/vocoder configuration")
    samples = run(voc_dir / voc_cfg["model"], {"mel": mel, "f0": f0})[0].reshape(-1)[head * hop:]
    if not len(samples) or not np.isfinite(samples).all() or len(samples) > 31 * sr:
        raise ValueError("MODEL_OUTPUT: invalid or excessive audio")
    peak = float(np.abs(samples).max())
    if peak < 1e-6: raise ValueError("MODEL_OUTPUT: silent audio")
    # Prevent clipping, without amplifying quiet phrases/noise.
    samples = samples * min(1.0, .98 / peak)
    pcm = (np.clip(samples, -1, 1) * 32767).astype('<i2')
    temporary = output / (key + ".partial.wav")
    with wave.open(str(temporary), "wb") as wav:
        wav.setparams((1, 2, sr, 0, "NONE", "not compressed")); wav.writeframes(pcm.tobytes())
    os.replace(temporary, final)
    offset = -head
    spans = []
    for p, frames in zip(phones, durations):
        spans.append({"phoneme": p, "startSec": offset * frame_sec, "durationSec": frames * frame_sec})
        offset += frames
    result = {"path": str(final.resolve()), "durationSec": len(samples) / sr, "sampleRate": sr,
              "frames": len(samples), "channels": 1, "sha256": file_hash(final), "cacheKey": key,
              "cacheHit": False, "elapsedSec": time.monotonic() - started,
              "attribution": "AI-generated singing: Qixuan (绮萱) / DiffSinger; vocoder: OpenVPI / DiffSinger Community",
              "phonemes": spans, "adapter": ADAPTER}
    temp_meta = metadata.with_suffix(".partial.json")
    temp_meta.write_text(json.dumps(result, ensure_ascii=False), encoding="utf-8")
    os.replace(temp_meta, metadata)
    emit("complete", **result)


if __name__ == "__main__":
    sys.stdin.reconfigure(encoding="utf-8")
    sys.stdout.reconfigure(encoding="utf-8")
    parser = argparse.ArgumentParser()
    parser.add_argument("--root", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--score", type=Path)
    args = parser.parse_args()
    try:
        raw = args.score.read_text(encoding="utf-8") if args.score else sys.stdin.buffer.readline(65537).decode("utf-8")
        if len(raw.encode()) > 65536: raise ValueError("REQUEST_SIZE: exceeds 64 KiB")
        render(args.root.resolve(), args.output.resolve(), json.loads(raw))
    except Exception as error:
        emit("failed", message=str(error)[:2000])
        sys.exit(1)
