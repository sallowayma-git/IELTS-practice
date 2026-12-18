"""Exercise the bounded correction command, including refusal of stale sources."""
import copy
import json
import shutil
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / 'developer/tests/tools/reading-json'))
import apply_p3_low_240_explanations as correction


class PredatorCorrectionTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        for relative in (correction.SOURCE, correction.EXAM, correction.MANIFEST):
            target = self.root / relative
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(ROOT / relative, target)
        manifest_path = self.root / correction.MANIFEST
        parsed = correction.read_object(manifest_path, 'global.__READING_EXPLANATION_MANIFEST__ =')
        self.other_entries = copy.deepcopy(parsed[0])
        self.other_entries.pop(correction.EXAM_ID, None)
        correction.write_object(manifest_path, parsed, self.other_entries)
        self.unrelated = self.root / correction.OUTPUT.parent / 'unrelated.js'
        self.unrelated.write_bytes(b'// unrelated module must remain byte-identical\n')

    def snapshot(self):
        return {p.relative_to(self.root).as_posix(): p.read_bytes() for p in self.root.rglob('*') if p.is_file()}

    def test_recreates_missing_assets_repeatably_without_touching_other_content(self):
        before = self.snapshot()
        with self.assertRaisesRegex(ValueError, 'correction_manifest_drift'):
            correction.correct(self.root)
        correction.correct(self.root, apply=True)
        first = self.snapshot()
        correction.correct(self.root, apply=True)
        self.assertEqual(first, self.snapshot(), 'repeat application must be byte-identical')
        correction.correct(self.root)
        for path, content in before.items():
            if path != correction.MANIFEST.as_posix():
                self.assertEqual(first[path], content, path)
        manifest = correction.read_object(self.root / correction.MANIFEST,
                                          'global.__READING_EXPLANATION_MANIFEST__ =')[0]
        manifest.pop(correction.EXAM_ID)
        self.assertEqual(manifest, self.other_entries)

    def test_changed_passage_questions_or_grading_refuse_writes(self):
        path = self.root / correction.EXAM
        parsed = correction.read_object(path, '.register(')
        mutations = [
            lambda e: e['passage']['blocks'][0].update(html='<p>A replacement passage.</p>'),
            lambda e: e['questionGroups'][0].update(bodyHtml='<input name="q1"> Changed question'),
            lambda e: e['answerKey'].update(q1='A'),
            lambda e: e['questionDisplayMap'].update(q1='1'),
            lambda e: e['questionOrder'].reverse(),
        ]
        for mutate in mutations:
            with self.subTest(mutation=mutations.index(mutate)):
                exam = copy.deepcopy(parsed[0])
                mutate(exam)
                correction.write_object(path, parsed, exam)
                before = self.snapshot()
                with self.assertRaisesRegex(ValueError, 'source_contract_changed'):
                    correction.correct(self.root, apply=True)
                self.assertEqual(self.snapshot(), before)

    def test_incorrect_answers_or_untraceable_evidence_refuse_writes(self):
        path = self.root / correction.SOURCE
        original = json.loads(path.read_text(encoding='utf-8'))
        for field, value, error in [
            ('answer', 'A', 'correction_answer_mismatch'),
            ('evidence', [{'quote': 'An invented finding.', 'translation': '不存在的发现。'}],
             'correction_evidence_not_in_passage'),
        ]:
            with self.subTest(field=field):
                source = copy.deepcopy(original)
                source['sections'][0]['items'][0][field] = value
                path.write_text(json.dumps(source, ensure_ascii=False), encoding='utf-8')
                before = self.snapshot()
                with self.assertRaisesRegex(ValueError, error):
                    correction.correct(self.root, apply=True)
                self.assertEqual(self.snapshot(), before)

    def test_check_detects_generated_drift_without_repairing_it(self):
        correction.correct(self.root, apply=True)
        path = self.root / correction.OUTPUT
        path.write_text(path.read_text(encoding='utf-8').replace('答案：D', '答案：A', 1), encoding='utf-8')
        before = self.snapshot()
        with self.assertRaisesRegex(ValueError, 'correction_module_drift'):
            correction.correct(self.root)
        self.assertEqual(self.snapshot(), before)


if __name__ == '__main__':
    unittest.main()
