"""Exercise the targeted castle correction's preservation and source binding."""
import copy
import hashlib
import json
import shutil
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / 'developer/tests/tools/reading-json'))
import apply_p1_medium_247_translations as correction
import sync_passage_release as sync


class CastleTranslationCorrectionTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        for relative in (correction.SOURCE, correction.EXAM, correction.OUTPUT):
            target = self.root / relative
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(ROOT / relative, target)
        self.unrelated = self.root / correction.OUTPUT.parent / 'unrelated.js'
        self.unrelated.write_bytes(b'// unrelated content\n')

    def snapshot(self):
        return {p.relative_to(self.root).as_posix(): p.read_bytes() for p in self.root.rglob('*') if p.is_file()}

    def test_restores_nine_notes_without_modifying_questions_or_other_assets(self):
        path = self.root / correction.OUTPUT
        parsed = sync.read_object(path, '.register(')
        original = parsed[0]
        original['passageNotes'] = []
        original['meta'].pop('passageTranslationSource', None)
        sync.write_object(path, parsed, original)
        before = self.snapshot()
        with self.assertRaisesRegex(ValueError, 'translation_module_drift'):
            correction.correct(self.root)
        self.assertEqual(before, self.snapshot(), 'check must never repair drift')
        correction.correct(self.root, apply=True)
        first = self.snapshot()
        correction.correct(self.root, apply=True)
        correction.correct(self.root)
        self.assertEqual(first, self.snapshot(), 'repeated correction must be byte-identical')
        for name, content in before.items():
            if name != correction.OUTPUT.as_posix():
                self.assertEqual(first[name], content, name)
        restored = sync.read_object(path, '.register(')[0]
        self.assertEqual(len(restored['passageNotes']), 9)
        self.assertEqual([n['label'] for n in restored['passageNotes']], [f'Paragraph {c}' for c in 'ABCDEFGHI'])
        exam = sync.read_object(self.root / correction.EXAM, '.register(')[0]
        self.assertEqual(len(exam['answerKey']), 13)
        self.assertEqual(sum(len(s['items']) for s in restored['questionExplanations']), 13)
        restored['passageNotes'] = []
        restored['meta'].pop('passageTranslationSource')
        self.assertEqual(restored, original, 'every existing explanation and other metadata must survive')

    def test_changed_english_is_rejected_even_with_the_same_paragraph_count(self):
        path = self.root / correction.EXAM
        parsed = sync.read_object(path, '.register(')
        for old, new in [('1229', '1230'), ('800°C', '900°C'), ('Building a castle', 'Building another castle')]:
            with self.subTest(change=old):
                exam = copy.deepcopy(parsed[0])
                exam['passage']['blocks'][0]['html'] = exam['passage']['blocks'][0]['html'].replace(old, new)
                sync.write_object(path, parsed, exam)
                before = self.snapshot()
                with self.assertRaisesRegex(ValueError, 'source_passage_changed'):
                    correction.correct(self.root, apply=True)
                self.assertEqual(before, self.snapshot(), 'invalid source must not cause partial writes')

    def test_frequency_only_changes_keep_valid_translations(self):
        path = self.root / correction.EXAM
        parsed = sync.read_object(path, '.register(')
        parsed[0]['meta']['frequency'] = 'high'
        sync.write_object(path, parsed, parsed[0])
        correction.correct(self.root, apply=True)
        correction.correct(self.root)

    def test_bad_unit_order_types_coverage_text_and_hashes_are_rejected(self):
        path = self.root / correction.SOURCE
        original = json.loads(path.read_text(encoding='utf-8'))
        mutations = [
            lambda s: s['units'].reverse(),
            lambda s: s['units'].pop(),
            lambda s: s['units'].append(copy.deepcopy(s['units'][1])),
            lambda s: s['units'][1].update(unitType='title'),
            lambda s: s['units'][1].update(blockId='p-2'),
            lambda s: s['units'][1].update(sourceText='Unrelated English.'),
            lambda s: s['units'][1].update(sourceTextSha256='0' * 64),
            lambda s: s['units'][1].update(translationZh=' '),
            lambda s: s['units'][1].update(translationSha256='0' * 64),
            lambda s: s.update(passageId='another-passage'),
        ]
        for index, mutate in enumerate(mutations):
            with self.subTest(mutation=index):
                data = copy.deepcopy(original)
                mutate(data)
                path.write_text(json.dumps(data, ensure_ascii=False), encoding='utf-8')
                before = self.snapshot()
                with self.assertRaisesRegex(ValueError, 'translation_'):
                    correction.correct(self.root, apply=True)
                self.assertEqual(before, self.snapshot())

    def test_rehashed_wrong_source_text_still_fails_exact_binding(self):
        path = self.root / correction.SOURCE
        data = json.loads(path.read_text(encoding='utf-8'))
        unit = data['units'][1]
        unit['sourceText'] = 'Different text with a valid hash.'
        unit['sourceTextSha256'] = hashlib.sha256(unit['sourceText'].encode()).hexdigest()
        path.write_text(json.dumps(data), encoding='utf-8')
        with self.assertRaisesRegex(ValueError, 'translation_source_binding_mismatch'):
            correction.correct(self.root, apply=True)

    def test_sync_retains_noop_notes_and_invalidates_changed_passages(self):
        correction.correct(self.root, apply=True)
        exam = sync.read_object(self.root / correction.EXAM, '.register(')[0]
        old = sync.read_object(self.root / correction.OUTPUT, '.register(')[0]
        source = {'source': old['meta']['passageReleaseSource'], 'part': {'tasks': []},
                  'scoreSlots': [], 'reviewEntries': []}
        for index, section in enumerate(old['questionExplanations']):
            task_id = f'task-{index}'
            source['part']['tasks'].append({'taskId': task_id, 'heading': section['sectionTitle'], 'content': {}})
            for item in section['items']:
                qid = item['questionId']
                source['scoreSlots'].append({'scoreSlotId': qid, 'taskId': task_id,
                                             'responseSlotIds': [qid], 'evaluation': 'normalized-text'})
                source['reviewEntries'].append({'scoreSlotId': qid})
        qmap = {qid: qid for qid in exam['questionOrder']}
        args = (old, source, qmap, exam['questionDisplayMap'], exam['answerKey'], set())
        retained = sync.explanation_from_source(*args, passage_changed=False)
        self.assertEqual(retained, old, 'a no-op sync must retain translations and all question explanations')
        invalidated = sync.explanation_from_source(*args, passage_changed=True)
        self.assertEqual(invalidated['passageNotes'], [])
        self.assertEqual(len(old['passageNotes']), 9, 'sync must not mutate its input')


if __name__ == '__main__':
    unittest.main()
