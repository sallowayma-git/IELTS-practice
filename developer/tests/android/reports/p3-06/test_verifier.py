"""Focused verifier contract tests; run explicitly so historical suite counts stay meaningful."""
import argparse
import importlib.util
from pathlib import Path
import unittest

spec = importlib.util.spec_from_file_location('stable_verifier', Path(__file__).parents[1] / 'p3-04/verify_evidence.py')
verifier = importlib.util.module_from_spec(spec)
spec.loader.exec_module(verifier)


class PythonEvidenceTests(unittest.TestCase):
    def log(self, count):
        return f'Reading pack verified: 12 passages, 160 questions\nRan {count} tests in 1.0s\nOK\n'

    def test_original_inventory(self):
        self.assertEqual(verifier.verify_python_tests(self.log(88), 88), 88)

    def test_integrated_inventory(self):
        self.assertEqual(verifier.verify_python_tests(self.log(98), 98), 98)

    def test_mismatched_inventory_rejected(self):
        for actual, expected in ((88, 98), (98, 88), (97, 98), (99, 98)):
            with self.subTest(actual=actual, expected=expected), self.assertRaises(ValueError):
                verifier.verify_python_tests(self.log(actual), expected)

    def test_missing_or_multiple_runs_rejected(self):
        for value in ('', 'Reading pack verified: 12 passages, 160 questions', self.log(98) * 2):
            with self.subTest(value=value), self.assertRaises(ValueError):
                verifier.verify_python_tests(value, 98)

    def test_missing_content_check_rejected(self):
        with self.assertRaises(ValueError):
            verifier.verify_python_tests('Ran 98 tests', 98)

    def test_positive_integer_argument(self):
        self.assertEqual(verifier.positive_int('88'), 88)
        self.assertEqual(verifier.positive_int('98'), 98)
        for value in ('0', '-1', '1.5', 'invalid', ''):
            with self.subTest(value=value), self.assertRaises(argparse.ArgumentTypeError):
                verifier.positive_int(value)


if __name__ == '__main__':
    unittest.main()
