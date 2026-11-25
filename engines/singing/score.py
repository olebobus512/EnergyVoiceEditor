"""Versioned singing input; integer ticks, explicit English phonemes, bounded phrases."""
import math

PPQ = 960
API_VERSION = 1


def integer(value):
    return isinstance(value, int) and not isinstance(value, bool)


def validate_score(score):
    if not isinstance(score, dict) or not integer(score.get("apiVersion")) or score.get("apiVersion") != API_VERSION:
        raise ValueError("SCORE_VERSION: expected apiVersion 1")
    if set(score) != {"apiVersion", "language", "tempo", "quality", "seed", "notes"}:
        raise ValueError("SCORE_FIELDS: unexpected or missing fields")
    if score.get("language") != "en":
        raise ValueError("LANGUAGE: this adapter currently supports English only")
    tempo = score.get("tempo")
    if isinstance(tempo, bool) or not isinstance(tempo, (int, float)) or not math.isfinite(tempo) or not 30 <= tempo <= 300:
        raise ValueError("TEMPO: expected 30..300 BPM")
    if score.get("quality") not in ("draft", "final"):
        raise ValueError("QUALITY: expected draft or final")
    if not integer(score.get("seed")) or not 0 <= score["seed"] <= 2147483647:
        raise ValueError("SEED: expected 0..2147483647")
    notes = score.get("notes")
    if not isinstance(notes, list) or not 1 <= len(notes) <= 128:
        raise ValueError("NOTES: expected 1..128 notes")
    previous_end = 0
    for i, note in enumerate(notes):
        if not isinstance(note, dict):
            raise ValueError("NOTE: expected object")
        if set(note) != {"startTick", "durationTick", "midi", "lyric"}:
            raise ValueError("NOTE_FIELDS: unexpected or missing fields")
        start, duration, midi = (note.get(k) for k in ("startTick", "durationTick", "midi"))
        if not all(integer(v) for v in (start, duration, midi)):
            raise ValueError("TIMING: note timing and pitch must be integers")
        if start < previous_end or duration < 60 or not 36 <= midi <= 96:
            raise ValueError(f"NOTE {i + 1}: overlapping/unsorted notes, duration below 1/16 beat or pitch outside C2..C7")
        previous_end = start + duration
        if previous_end * 60 / (tempo * PPQ) > 30:
            raise ValueError("DURATION: maximum phrase length is 30 seconds")
        lyric = note.get("lyric")
        if not isinstance(lyric, str) or not lyric.strip() or len(lyric) > 128:
            raise ValueError(f"LYRIC {i + 1}: use an English word or [phoneme sequence]")
    return score


def pronunciation(lyric, dictionary, inventory):
    text = lyric.strip().lower()
    if text.startswith("[") and text.endswith("]"):
        phones = text[1:-1].split()
    else:
        # No silent guessed pronunciation: an unknown word requires an override.
        phones = dictionary.get(text)
        if phones is None:
            raise ValueError(f"UNKNOWN_WORD: '{lyric}'. Use explicit phonemes, e.g. [hh eh l ow].")
    phones = [p.upper() if p.upper() in ("SP", "AP") else p if "/" in p else "en/" + p for p in phones]
    if not 1 <= len(phones) <= 32 or any(p not in inventory for p in phones):
        raise ValueError(f"PHONEMES: unsupported pronunciation for '{lyric}': {' '.join(phones)}")
    return phones


def load_dictionary(path):
    import yaml
    # The bank supplies the actual pronunciations; no network G2P service.
    data = yaml.load(path.read_text(encoding="utf-8-sig"), Loader=yaml.CSafeLoader)
    return {e["grapheme"].lower(): e["phonemes"] for e in data["entries"]}
