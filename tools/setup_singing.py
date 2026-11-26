"""Install the pinned local English singing prototype. Run with Python 3.12.

Downloads data from the authors' release pages, verifies SHA-256 and extracts
without executing bank contents. All dependencies live under --root/venv.
"""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import urllib.request
import venv
import zipfile

RELEASES = [
    ("qixuan", "https://github.com/yqzhishen/qixuan-diffsinger/releases/download/v2.7.0/Qixuan_v2.7.0_DiffSinger_OpenUtau.zip",
     420707627, "fe8ee7c95883d327a2b7facbbe832a7a53e1344918dc791ca83fc23b08034110"),
    ("vocoder", "https://github.com/openvpi/vocoders/releases/download/pc-nsf-hifigan-44.1k-hop512-128bin-2025.02/pc_nsf_hifigan_44.1k_hop512_128bin_2025.02.oudep",
     52760610, "ba7d43142d41f6900c8264b5662ca7125a50feb8760bb8b9615c61a8f5e6902e"),
]


def install_archive(root, name, url, expected_size, digest, assets):
    target = root / "models" / name
    if not target.resolve().is_relative_to(root.resolve()):
        raise ValueError("Model folder is outside the installation")
    prefix = f"models/{name}/"
    required = {path[len(prefix):]: checksum for path, checksum in assets.items() if path.startswith(prefix)}
    if not required:
        raise ValueError(f"No checksums for {name}")
    repairs = []
    for relative, checksum in required.items():
        file = target / relative
        if not file.resolve().is_relative_to(target.resolve()):
            raise ValueError(f"Asset outside model folder: {relative}")
        if file.is_file() and file.stat().st_size <= 1024 ** 3:
            with file.open("rb") as stream:
                if hashlib.file_digest(stream, "sha256").hexdigest() == checksum:
                    continue
        repairs.append(relative)
    if not repairs:
        print(f"Verified existing {target}", flush=True)
        return
    with tempfile.TemporaryDirectory(prefix=f".{name}-", dir=root) as staging:
        install_verified_files(Path(staging), target, url, expected_size, digest, required, repairs)


def install_verified_files(stage, target, url, expected_size, digest, required, repairs):
    archive = stage / "download.zip"
    print(f"Downloading {target.name}: {expected_size / 1e6:.1f} MB", flush=True)
    h = hashlib.sha256()
    size = 0
    with urllib.request.urlopen(url, timeout=60) as response, archive.open("wb") as output:
        while chunk := response.read(1024 * 1024):
            size += len(chunk)
            if size > expected_size: raise ValueError("Download exceeds expected size")
            h.update(chunk); output.write(chunk)
    if size != expected_size or h.hexdigest() != digest:
        raise ValueError(f"Download verification failed for {name}")
    extracted = stage / "extracted"
    extracted.mkdir(exist_ok=True)
    with zipfile.ZipFile(archive) as z:
        if sum(i.file_size for i in z.infolist()) > 1024 ** 3: raise ValueError("Archive is too large")
        for entry in z.infolist():
            path = (extracted / entry.filename).resolve()
            if not path.is_relative_to(extracted.resolve()) or entry.filename.startswith(("/", "\\")):
                raise ValueError("Unsafe archive member")
            if (entry.external_attr >> 16) & 0o170000 == 0o120000: raise ValueError("Archive symlink")
        z.extractall(extracted)
    for relative in repairs:
        with (extracted / relative).open("rb") as stream:
            if hashlib.file_digest(stream, "sha256").hexdigest() != required[relative]:
                raise ValueError(f"Asset verification failed: {relative}")
    if not target.exists():
        target.parent.mkdir(exist_ok=True)
        extracted.rename(target)
        return
    # Preserve unrelated files in an existing model installation.
    for relative in repairs:
        destination = target / relative
        destination.parent.mkdir(parents=True, exist_ok=True)
        (extracted / relative).replace(destination)


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    sys.stderr.reconfigure(encoding="utf-8")
    if sys.version_info[:2] != (3, 12):
        raise SystemExit("Use Python 3.12: py -3.12 tools/setup_singing.py")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, default=Path(__file__).resolve().parents[1] / ".local/singing")
    args = parser.parse_args()
    root = args.root.resolve()
    root.mkdir(parents=True, exist_ok=True)
    print("Qixuan terms: https://github.com/yqzhishen/qixuan-diffsinger/blob/main/terms_of_use/Terms_of_Use.zh-CN.md")
    print("Vocoder: OpenVPI / DiffSinger Community, CC BY-NC-SA 4.0. https://openvpi.github.io/vocoders/")
    print("Published audio: disclose AI synthesis, credit Qixuan (绮萱) / DiffSinger. Models are separate from EVE's code.", flush=True)
    package = Path(__file__).resolve().parents[1]
    source = package / "engines/singing"
    if not source.is_dir(): source = package / "singing"
    if not (source / "backend.py").is_file(): raise ValueError("Singing adapter resources are missing")
    assets = json.loads((source / "model-assets.json").read_text())
    for release in RELEASES: install_archive(root, *release, assets)
    runtime = root / "venv"
    if not (runtime / "pyvenv.cfg").exists(): venv.EnvBuilder(with_pip=True).create(runtime)
    executable = runtime / ("Scripts/python.exe" if sys.platform == "win32" else "bin/python")
    subprocess.run([str(executable), "-m", "pip", "install", "--only-binary=:all:", "-r", str(source / "requirements.txt")], check=True)
    sys.path.insert(0, str(source))
    from backend import verify_assets
    verify_assets(root)
    (root / "installation.json").write_text(json.dumps({"apiVersion": 1, "releases": RELEASES}, indent=2), encoding="utf-8")
    print(f"Ready. Choose this runtime folder in EVE: {root}", flush=True)


if __name__ == "__main__": main()
