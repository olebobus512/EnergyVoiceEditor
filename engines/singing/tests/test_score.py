import copy
import json
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from score import validate_score, pronunciation
from backend import cache_key, asset


class ScoreTests(unittest.TestCase):
    def setUp(self):
        self.score = json.loads((Path(__file__).resolve().parents[3] / "examples/singing/english-light.json").read_text())

    def test_shared_rust_fixture(self):
        validate_score(self.score)

    def test_reject_invalid_time_and_pitch(self):
        for field, value in [("startTick", -1), ("durationTick", 0), ("midi", 128), ("durationTick", True), ("startTick", 1.5)]:
            with self.subTest(field=field, value=value):
                score = copy.deepcopy(self.score); score["notes"][0][field] = value
                with self.assertRaises(ValueError): validate_score(score)

    def test_overlap_and_duration_limit(self):
        self.score["notes"][1]["startTick"] = 0
        with self.assertRaises(ValueError): validate_score(self.score)
        self.score["notes"] = [dict(startTick=0, durationTick=100000, midi=60, lyric="we")]
        with self.assertRaises(ValueError): validate_score(self.score)

    def test_unknown_word_is_explicit_error(self):
        with self.assertRaisesRegex(ValueError, "UNKNOWN_WORD"):
            pronunciation("unknown", {}, {"en/iy": 1})
        self.assertEqual(pronunciation("[iy]", {}, {"en/iy": 1}), ["en/iy"])
        self.assertEqual(pronunciation("[SP]", {}, {"SP": 1}), ["SP"])
        with self.assertRaisesRegex(ValueError, "PHONEMES"):
            pronunciation("[foreign]", {}, {"en/iy": 1})

    def test_cache_covers_score_and_model_identity(self):
        baseline = cache_key(self.score, {"model": "a", "vocoder": "b"})
        reordered = dict(reversed(list(self.score.items())))
        self.assertEqual(baseline, cache_key(reordered, {"vocoder": "b", "model": "a"}))
        self.assertEqual(baseline, cache_key({**self.score, "tempo": 120.0}, {"model": "a", "vocoder": "b"}))
        self.assertNotEqual(baseline, cache_key(self.score, {"model": "changed", "vocoder": "b"}))
        for field, value in [("tempo", 130), ("seed", 7), ("quality", "final")]:
            changed = {**self.score, field: value}
            self.assertNotEqual(baseline, cache_key(changed, {"model": "a", "vocoder": "b"}))
        self.score["notes"][0]["lyric"] = "you"
        self.assertNotEqual(baseline, cache_key(self.score, {"model": "a", "vocoder": "b"}))

    def test_asset_cannot_escape_root(self):
        with self.assertRaises(ValueError): asset(Path(__file__).parent, "../score.py")

    def test_version_and_unknown_fields_match_rust_contract(self):
        for changed in ({**self.score, "apiVersion": True}, {**self.score, "expression": {}}, {**self.score, "language": "ja"}):
            with self.assertRaises(ValueError): validate_score(changed)

    def test_parameters_and_melisma_contract(self):
        params = {"pitchShift": 2.0, "vibratoDepth": 0.5, "vibratoRate": 5.5,
                  "breathiness": -0.2, "energy": 0.3, "gender": 0.1, "phonemeTiming": 1.1}
        valid = {**self.score, "parameters": params}
        validate_score(valid)
        self.assertNotEqual(cache_key(self.score, {"m": "1"}), cache_key(valid, {"m": "1"}))
        for bad in ({"pitchShift": 20}, {"vibratoDepth": 1.5}, {"unknown": 0.1}, {"gender": True}, {"phonemeTiming": 0.1}):
            with self.assertRaises(ValueError):
                validate_score({**self.score, "parameters": bad})
        melisma = copy.deepcopy(self.score)
        melisma["notes"][1]["lyric"] = "-"
        validate_score(melisma)
        bad_melisma = copy.deepcopy(self.score)
        bad_melisma["notes"][0]["lyric"] = "-"
        with self.assertRaises(ValueError):
            validate_score(bad_melisma)


if __name__ == "__main__": unittest.main()
