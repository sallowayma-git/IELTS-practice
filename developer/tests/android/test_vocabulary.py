import copy
import json
import unittest

from vocabulary_contract import identity, validate_vocabulary


def fixture():
    value = dict(id="84ea0ccd-fbd0-4113-a69f-7a7ce0b2123c", word="Study", meaning="学习", note="keep",
                 dictionary=None, contexts=[dict(assetId="a", title="Original", versionId="a" * 64, schemaVersion=1,
                 source=dict(commit="original", path="passage.json", sha256="b" * 64), blockIndex=1,
                 text="A 😀 word.", start=5, end=9, quote="word")],
                 createdAt="2026-12-29T00:00:00Z", updatedAt="2026-12-29T00:00:00Z", revision=0)
    return dict(id=value["id"], identity='["study","学习"]', createdAt=value["createdAt"], updatedAt=value["updatedAt"],
                revision=0, entryJson="\n" + json.dumps(value, ensure_ascii=False) + " ")


class VocabularyContractTests(unittest.TestCase):
    def test_raw_snapshot_and_independent_context_are_preserved(self):
        rows = [fixture()]; before = copy.deepcopy(rows)
        self.assertEqual({"entries": 1}, validate_vocabulary(rows))
        self.assertEqual(before, rows)

    def test_word_and_meaning_identity_is_textual_and_unambiguous(self):
        self.assertEqual('["study","n. 学习"]', identity(" STUDY ", "n.\u00a0学习"))
        self.assertNotEqual(identity("re-sign", "sign"), identity("resign", "sign"))
        self.assertNotEqual(identity("a:b", "c"), identity("a", "b:c"))

    def test_duplicates_and_redundant_columns_cannot_hide_data_changes(self):
        row = fixture()
        for rows in ([row, row], [dict(row, identity="wrong")], [dict(row, revision=1)]):
            with self.assertRaises(ValueError): validate_vocabulary(rows)

    def test_invalid_anchors_and_surrogate_boundaries_are_rejected(self):
        for mutation in (dict(quote="other"), dict(start=3, end=4, quote="x"), dict(start=-1), dict(end=100), dict(versionId="bad")):
            row = fixture(); value = json.loads(row["entryJson"])
            value["contexts"][0].update(mutation)
            row["entryJson"] = json.dumps(value)
            with self.assertRaises(ValueError): validate_vocabulary([row])

    def test_duplicate_context_is_not_counted_as_new_collection(self):
        row = fixture(); value = json.loads(row["entryJson"])
        value["contexts"] *= 2; row["entryJson"] = json.dumps(value)
        with self.assertRaises(ValueError): validate_vocabulary([row])


if __name__ == "__main__": unittest.main()
