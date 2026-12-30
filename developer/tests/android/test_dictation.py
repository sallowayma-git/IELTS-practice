import copy
import json
import unittest

from dictation_contract import normalize, score, validate_dictation
from test_vocabulary import fixture as vocabulary_fixture


def fixture():
    entry = json.loads(vocabulary_fixture()["entryJson"])
    voice = dict(engine="fixture.offline", engineLabel="Offline", engineVersion="1", name="en-GB", locale="en-GB")
    value = dict(id="e384e8a9-6a39-416e-89cb-ab7955e1d693", items=[dict(key="study", entries=[entry])],
        progress=[dict(input=" STUDY ", plays=1, voice=voice, answer=dict(input=" STUDY ", unknown=False, correct=True, submittedAt=entry["updatedAt"]))],
        voice=voice, createdAt=entry["createdAt"], updatedAt=entry["updatedAt"], index=0, durationMs=1234, revision=2, paused=False, policyVersion=1)
    attempt = dict(id=value["id"], submittedAt=value["updatedAt"], draft=value)
    row = dict(id=value["id"], submittedAt=value["updatedAt"], correct=1, total=1, durationMs=1234, attemptJson="\n" + json.dumps(attempt, ensure_ascii=False))
    return dict(dictationDrafts=[], dictationAttempts=[row])


class DictationContractTests(unittest.TestCase):
    def test_frozen_white_space_and_exact_comparison(self):
        spaces = [*range(9, 14), 32, 0x85, 0xa0, 0x1680, *range(0x2000, 0x200b), 0x2028, 0x2029, 0x202f, 0x205f, 0x3000]
        for code in spaces:
            self.assertEqual("ice cream", normalize(chr(code) + "ICE" + chr(code) * 2 + "CREAM" + chr(code)))
        self.assertTrue(score("café", " CAFE\u0301 "))
        for original, actual in (("study", "studies"), ("ice-cream", "ice cream"), ("word", "word."), ("word", ""), ("word", "\x1cword"), ("word", "\u200bword")):
            self.assertFalse(score(original, actual))

    def test_independent_snapshot_and_raw_json_are_preserved(self):
        data = fixture(); before = copy.deepcopy(data); validate_dictation(data); self.assertEqual(before, data)

    def test_tampered_score_provenance_and_playback_are_rejected(self):
        for key, value in (("correct", 0), ("total", 2), ("durationMs", 0), ("id", "wrong")):
            data = fixture(); data["dictationAttempts"][0][key] = value
            with self.assertRaises(ValueError): validate_dictation(data)
        for field, value in (("plays", 0), ("input", "rewritten")):
            data = fixture(); row = data["dictationAttempts"][0]; attempt = json.loads(row["attemptJson"])
            attempt["draft"]["progress"][0][field] = value; row["attemptJson"] = json.dumps(attempt)
            with self.assertRaises(ValueError): validate_dictation(data)

    def test_unknown_policy_and_overlapping_rounds_are_rejected(self):
        data = fixture(); data["dictationAttempts"] *= 2
        with self.assertRaises(ValueError): validate_dictation(data)
        data = fixture(); row = data["dictationAttempts"][0]; value = json.loads(row["attemptJson"])
        value["draft"]["policyVersion"] = 2; row["attemptJson"] = json.dumps(value)
        with self.assertRaises(ValueError): validate_dictation(data)


if __name__ == "__main__": unittest.main()
