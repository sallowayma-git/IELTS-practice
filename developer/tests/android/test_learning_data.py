import copy
import unittest

from learning_data_contract import CONTRACT, MATRIX, receiver_accepts, validate_inventory
from upgrade_support import baselines
from run_backup_compatibility_checks import counts_description


class LearningDataContractTests(unittest.TestCase):
    def test_every_room_column_has_archive_and_evidence_coverage(self):
        validate_inventory()
        for mutation in ("missing_table", "duplicate_table", "missing_column", "wrong_category"):
            value = copy.deepcopy(CONTRACT)
            if mutation == "missing_table": value["tables"].pop()
            elif mutation == "duplicate_table": value["tables"][-1] = value["tables"][0]
            elif mutation == "missing_column": value["tables"][-1]["columns"].pop()
            else: value["tables"][-1]["category"] = "unknown"
            with self.subTest(mutation=mutation), self.assertRaises(ValueError): validate_inventory(value)

    def test_original_beta5_and_stable_are_immutable_accepted_artifacts(self):
        registry = baselines()["baselines"]
        self.assertEqual((51619978853, 17781967836), tuple(registry["p3-stable"][k] for k in ("run_id", "artifact_id")))
        original = registry["p4-beta5"]
        self.assertEqual((52966418958, 18330905892, 12, 7), tuple(original[k] for k in ("run_id", "artifact_id", "version_code", "room_version")))
        self.assertEqual("d6bbc1324ad51c36218a4a7e6395cb580d9399bfa61f1acfbe9e4a17f47ac10e", original["apk_sha256"])
        self.assertEqual("1cf1f2d4d819d9905dc784b69769786eb81718d5c8eb01c89976cea28b762a27", original["test_apk_sha256"])
        self.assertEqual([26, 18, 14, 2], [2 * len(MATRIX[k]) for k in ("upgrade", "forward_import", "reject_format6", "accept_format6")])

    def test_same_format_is_accepted_and_older_receivers_reject(self):
        self.assertTrue(receiver_accepts("p4-beta5", 6, 7))
        for baseline in MATRIX["reject_format6"]:
            self.assertFalse(receiver_accepts(baseline, 6, 7))
        for pair in ((7, 8), (6, 6), (5, 6)):
            with self.subTest(pair=pair), self.assertRaises(ValueError): receiver_accepts("p4-beta5", *pair)

    def test_compatible_preview_requires_all_fourteen_counts(self):
        counts = {row["category"]: index + 1 for index, row in enumerate(CONTRACT["tables"])}
        description = counts_description(counts)
        self.assertEqual(14, len(description.split("、")))
        self.assertIn(f"{counts['vocabularyStudy']} 次词汇计时", description)
        self.assertIn(f"{counts['mistakeSources']} 份错题来源", description)
        for key in counts:
            incomplete = dict(counts); incomplete.pop(key)
            with self.subTest(category=key), self.assertRaises(KeyError): counts_description(incomplete)


if __name__ == "__main__": unittest.main()
