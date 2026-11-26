"""Piper neural voices as a speech engine (https://github.com/OHF-Voice/piper1-gpl).

Piper is not bundled. Install it with `pip install piper-tts` and put voice models in the voices folder,
`<voices_dir>/piper/`. A model is a pair of files, e.g. `ru_RU-irina-medium.onnx` and
`ru_RU-irina-medium.onnx.json`. Voices can be downloaded from https://huggingface.co/rhasspy/piper-voices.
Each model file found in the folder becomes one selectable voice. Piper has no pitch control.
"""

import importlib.util
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import wave
from pathlib import Path

from .common import validate_params, wav_info

ID_PREFIX = "piper:"
TIMEOUT_SEC = 120
NAME_PATTERN = re.compile(r"^(?P<lang>[a-z]{2,3}_[A-Z]{2})-(?P<name>.+)-(?P<quality>x_low|low|medium|high)$")


def describe_model(stem):
    """Returns (display name, language) for a model file name such as ru_RU-irina-medium."""
    match = NAME_PATTERN.match(stem)
    if not match:
        return stem, "any"
    name = match["name"].replace("_", " ").title()
    return f"{name} ({match['lang']}, {match['quality']})", match["lang"]


class PiperEngine:
    name = "piper"
    label = "Piper (neural voices)"
    fallback = False

    def __init__(self, voices_dir=None, command=None):
        self._root = None
        self._command_override = command
        self._flag_style = None
        self._hinted = False
        self._voice_key = None
        self._voice = None
        if voices_dir:
            self.configure(voices_dir)

    def configure(self, voices_dir):
        self._root = os.path.join(voices_dir, "piper") if voices_dir else None
        self._voice_key = self._voice = None

    def unavailable_reason(self):
        if self._command() is None:
            return "PIPER_RUNTIME_MISSING: install piper-tts in the speech worker's Python environment"
        return None

    def _check_pair(self, model):
        root = os.path.realpath(self._root)
        config = model + ".json"
        for path in (model, config):
            if not os.path.isfile(path) or os.path.commonpath([root, os.path.realpath(path)]) != root:
                raise ValueError(f"PIPER_PAIR: missing or out-of-folder asset: {os.path.basename(path)}")
        if not 0 < os.path.getsize(model) <= 1024 ** 3:
            raise ValueError("PIPER_MODEL: expected a nonempty model of at most 1 GiB")
        with open(config, "rb") as stream:
            raw = stream.read(1024 ** 2 + 1)
        if len(raw) > 1024 ** 2:
            raise ValueError("PIPER_CONFIG: configuration exceeds 1 MiB")
        data = json.loads(raw)
        audio = data.get("audio") if isinstance(data, dict) else None
        rate = audio.get("sample_rate") if isinstance(audio, dict) else None
        if not isinstance(rate, int) or not 8000 <= rate <= 192000 or not isinstance(data.get("phoneme_id_map"), dict):
            raise ValueError("PIPER_CONFIG: expected audio.sample_rate and phoneme_id_map")

    def _command(self):
        if self._command_override:
            return list(self._command_override)
        exe = shutil.which("piper")
        if exe:
            return [exe]
        if importlib.util.find_spec("piper") is not None:
            return [sys.executable, "-m", "piper"]
        return None

    def _models(self):
        if not self._root or not os.path.isdir(self._root):
            return []
        found = []
        for folder, _dirs, files in os.walk(self._root):
            for file in sorted(files):
                if file.lower().endswith(".onnx"):
                    found.append(os.path.join(folder, file))
        return sorted(found)

    def list_voices(self, refresh=False):
        models = self._models()
        if not models:
            self._hint(f"no voice models found in {self._root} (see engines/python-runtime/engines/piper_engine.py)")
            return []
        if self._command() is None:
            self._hint("voice models were found but Piper is not installed: run  pip install piper-tts")
            return []
        voices = []
        for path in models:
            try:
                self._check_pair(path)
            except (OSError, ValueError) as error:
                print(f"[piper] {os.path.basename(path)}: {error}", file=sys.stderr, flush=True)
                continue
            relative = os.path.relpath(path, self._root).replace(os.sep, "/")
            name, language = describe_model(os.path.splitext(os.path.basename(path))[0])
            voices.append(
                {
                    "id": ID_PREFIX + relative[: -len(".onnx")],
                    "name": name,
                    "languages": [language],
                    "engine": self.name,
                    "gender": "",
                    "supportsPitch": False,
                }
            )
        return voices

    def _hint(self, message):
        if not self._hinted:
            self._hinted = True
            print(f"[piper] {message}", file=sys.stderr, flush=True)

    def _length_flag(self, command):
        """Older Piper builds spell the option --length_scale, newer ones --length-scale. Ask the tool."""
        if self._flag_style is None:
            try:
                done = subprocess.run([*command, "--help"], capture_output=True, timeout=30)
                text = (done.stdout + done.stderr).decode("utf-8", errors="replace")
                self._flag_style = "underscore" if "--length_scale" in text else "dash"
            except (OSError, subprocess.SubprocessError):
                self._flag_style = "dash"
        return "--length_scale" if self._flag_style == "underscore" else "--length-scale"

    def _render_module(self, model, output, text, speed):
        """The worker serves one request at a time. Keep one CPU model across takes."""
        if self._command_override or importlib.util.find_spec("piper") is None:
            return False
        from piper import PiperVoice
        if not hasattr(PiperVoice, "synthesize_wav"):
            return False  # Older releases support the CLI contract below.
        from piper import SynthesisConfig
        from piper.phonemize_espeak import ESPEAK_DATA_DIR

        model = Path(model).resolve()
        key = [str(model)]
        for path in (model, Path(str(model) + ".json")):
            stat = path.stat()
            key.extend((stat.st_size, stat.st_mtime_ns))
        if self._voice_key != key:
            self._voice_key = self._voice = None
            self._voice = PiperVoice.load(model, use_cuda=False, espeak_data_dir=ESPEAK_DATA_DIR.name)
            self._voice_key = key
        # The Windows eSpeak bridge in Piper 1.3 cannot open an absolute Unicode
        # data path. Its ASCII package-relative directory works with the same files.
        previous = os.getcwd()
        try:
            os.chdir(ESPEAK_DATA_DIR.parent)
            with wave.open(output, "wb") as wav:
                self._voice.synthesize_wav(text, wav, SynthesisConfig(length_scale=1.0 / speed))
        finally:
            os.chdir(previous)
        return True

    def synthesize(self, text, voice_id, output_path, speed, pitch, progress):
        validate_params(text, speed, pitch)
        if not voice_id.startswith(ID_PREFIX):
            raise ValueError(f"unknown voice: {voice_id}")
        if not self._root:
            raise RuntimeError("Piper voices folder is not configured")
        root = os.path.normpath(self._root)
        model = os.path.normpath(os.path.join(root, voice_id[len(ID_PREFIX):] + ".onnx"))
        try:
            inside = os.path.commonpath([root, model]) == root
        except ValueError:  # different drives
            inside = False
        if not inside or not os.path.isfile(model):
            raise ValueError(f"unknown voice: {voice_id}")
        self._check_pair(model)
        command = self._command()
        if command is None:
            raise RuntimeError("Piper is not installed: run  pip install piper-tts")
        if round(pitch) != 0:
            print("[piper] Piper voices have no pitch control; the pitch setting was ignored", file=sys.stderr, flush=True)
        progress(0.1)
        text = " ".join(text.split())
        with tempfile.NamedTemporaryFile(dir=os.path.dirname(os.path.abspath(output_path)), suffix=".wav", delete=False) as stage:
            temporary = stage.name
        try:
            if not self._render_module(model, temporary, text, speed):
                args = [*command, "-m", model, "-f", temporary, self._length_flag(command), f"{1.0 / speed:.4f}"]
                done = subprocess.run(args, input=text.encode("utf-8"), capture_output=True, timeout=TIMEOUT_SEC)
                if done.returncode != 0:
                    details = (done.stderr or b"").decode("utf-8", errors="replace").strip()[-400:] or "no details"
                    raise RuntimeError(f"Piper failed: {details}")
            sample_rate, duration = wav_info(temporary)
            os.replace(temporary, output_path)
        finally:
            if os.path.exists(temporary):
                os.unlink(temporary)
        progress(1.0)
        return {"path": output_path, "sample_rate": sample_rate, "duration_sec": duration}
