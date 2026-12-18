"""Issue #352: enforce the repaired contracts even when whole assets disappear.

The committed-asset tests are discovered by normal CI, without a git diff or an
import first. READING_CONTENT_REPO_ROOT can point those tests at an extracted
historical tree for before/after evidence.
Negative fixtures always start from the current, committed-format assets.
"""
from __future__ import annotations

import copy
import hashlib
import html
import json
import os
import re
import sys
import tempfile
import unittest
from collections import Counter
from pathlib import Path

from test_reading_generated_data_regressions import load_manifest, load_registered_payload, normalise_visible_text

ROOT = Path(__file__).resolve().parents[3]
COMMITTED_ROOT = Path(os.environ.get('READING_CONTENT_REPO_ROOT') or ROOT)
sys.path.insert(0, str(ROOT / 'developer/tests/ci'))
sys.path.insert(0, str(ROOT / 'developer/tests/tools/reading-json'))
import check_reading_explanation_quality as quality
import apply_p3_low_240_explanations as predator
import apply_p1_medium_247_translations as castle
from sync_passage_release import read_object, write_object

CONTRACTS = {'p3-low-240': (14, 27), 'p1-medium-247': (13, 1)}
EXAMS = Path('assets/generated/reading-exams')
EXPLANATIONS = Path('assets/generated/reading-explanations')
MANIFEST_MARKERS = {EXAMS: 'const manifest =', EXPLANATIONS: 'global.__READING_EXPLANATION_MANIFEST__ ='}


def require(condition, reason):
    if not condition:
        raise AssertionError(reason)


def registered_asset(root, directory, exam_id):
    manifest_path = root / directory / 'manifest.js'
    require(manifest_path.is_file(), f'{exam_id}: missing_manifest_file:{directory.name}')
    manifest = load_manifest(manifest_path, MANIFEST_MARKERS[directory])
    require(exam_id in manifest, f'{exam_id}: missing_manifest_entry:{directory.name}')
    entry = manifest[exam_id]
    require(entry.get('examId') == entry.get('dataKey') == exam_id, f'{exam_id}: manifest_identity')
    path = root / directory / f'{exam_id}.js'
    require(bool(entry.get('script')) and (root / directory / entry['script']).resolve() == path.resolve(),
            f'{exam_id}: manifest_script')
    require(path.is_file(), f'{exam_id}: missing_module:{directory.name}')
    key, payload = load_registered_payload(path)
    require(key == payload.get('examId') == exam_id, f'{exam_id}: registry_identity')
    if directory == EXPLANATIONS:
        require(payload.get('schemaVersion') == 'ReadingExplanationV1', f'{exam_id}: explanation_schema')
        require(payload.get('meta', {}).get('examId') == exam_id, f'{exam_id}: metadata_identity')
    return payload


def assert_repaired_content(root, exam_id):
    """Use the exam/manifest as authority, never the list of surviving modules."""
    count, first_number = CONTRACTS[exam_id]
    exam = registered_asset(root, EXAMS, exam_id)
    explanation = registered_asset(root, EXPLANATIONS, exam_id)
    expected_ids = exam['questionOrder']
    require(expected_ids == [f'q{i}' for i in range(1, count + 1)], f'{exam_id}: exam_question_contract')
    require(set(exam['answerKey']) == set(expected_ids), f'{exam_id}: exam_answer_coverage')
    require([exam['questionDisplayMap'].get(qid) for qid in expected_ids] ==
            [str(i) for i in range(first_number, first_number + count)], f'{exam_id}: exam_display_contract')
    sections = explanation.get('questionExplanations') or []
    items = [item for section in sections for item in section.get('items', [])]
    actual_ids = [item.get('questionId') for item in items]
    require(not (set(expected_ids) - set(actual_ids)), f'{exam_id}: missing_question_id')
    require(all(n == 1 for n in Counter(actual_ids).values()), f'{exam_id}: duplicate_question_id')
    require(not (set(actual_ids) - set(expected_ids)), f'{exam_id}: unknown_question_id')
    require(actual_ids == expected_ids, f'{exam_id}: question_order')
    require(len(sections) == len(exam['questionGroups']), f'{exam_id}: question_groups')
    for section, group in zip(sections, exam['questionGroups']):
        require([item['questionId'] for item in section['items']] == group['questionIds'],
                f'{exam_id}: question_group_mapping')
        numbers = [int(exam['questionDisplayMap'][qid]) for qid in group['questionIds']]
        require(section.get('questionRange') == {'start': min(numbers), 'end': max(numbers)},
                f'{exam_id}: question_range')

    passage = normalise_visible_text(' '.join(b.get('bodyHtml') or b.get('html', '') for b in exam['passage']['blocks']))
    for item in items:
        qid = item['questionId']
        prefix = f'{exam_id}/{qid}: '
        require(str(item.get('questionNumber')) == exam['questionDisplayMap'][qid], prefix + 'display_mapping')
        text = item.get('text') or ''
        require(text.strip(), prefix + 'empty_explanation')
        require(not any(p in text for p in quality.PLACEHOLDER_PATTERNS), prefix + 'placeholder_explanation')
        require(quality.equivalent_answers(exam['answerKey'][qid], quality.extract_declared_answer(text)),
                prefix + 'answer_mapping')
        rationale = re.search(r'(?:^|\n)解析[：:]\s*([^\n]+)', text)
        require(rationale and len(rationale[1].strip()) >= 30, prefix + 'missing_meaningful_rationale')
        for label in ('定位', '原文', '译文'):
            fields = re.findall(r'(?:^|\n)' + label + r'[：:]([^\n]*)', text)
            require(fields and all(value.strip() for value in fields), prefix + 'missing_' + label)
            if label == '原文' and exam_id == predator.EXAM_ID:
                require(all(normalise_visible_text(value) in passage for value in fields), prefix + 'unbound_evidence')

    if exam_id == castle.EXAM_ID:
        markup = '\n'.join(b.get('bodyHtml') or b.get('html', '') for b in exam['passage']['blocks'])
        paragraphs = [html.unescape(re.sub(r'<[^>]*>', '', p)).strip()
                      for p in re.findall(r'<p\b[^>]*>(.*?)</p>', markup, re.S | re.I)]
        require(len(paragraphs) == 10 and paragraphs[0].startswith('You should spend about 20 minutes'),
                'castle: source_paragraph_structure')
        body = paragraphs[1:]
        notes = explanation.get('passageNotes') or []
        require(len(notes) == len(body) == 9, 'castle: translation_coverage')
        source = json.loads((root / castle.SOURCE).read_text(encoding='utf-8'))
        units = {unit['unitId']: unit for unit in source['units']}
        for index, (paragraph, note) in enumerate(zip(body, notes), 1):
            prefix = f'castle/p-{index}: '
            unit_id = f'block:p-{index}'
            require(note.get('text', '').strip(), prefix + 'empty_translation')
            require(note.get('label') == f'Paragraph {chr(64 + index)}', prefix + 'translation_label_order')
            require(note.get('sourceUnitId') == unit_id, prefix + 'translation_unit_order')
            require(note.get('sourceText') == paragraph, prefix + 'translation_source_text')
            require(note.get('sourceTextSha256') == hashlib.sha256(paragraph.encode('utf-8')).hexdigest(),
                    prefix + 'translation_source_hash')
            # This also catches swapping only Chinese text while keeping valid
            # English metadata. The reviewed sidecar binds text to stable IDs.
            require(unit_id in units and units[unit_id]['sourceText'] == paragraph, prefix + 'sidecar_source_binding')
            require(note['text'] == units[unit_id]['translationZh'], prefix + 'translation_text_binding')


class CommittedReadingContentTests(unittest.TestCase):
    def test_predator_committed_content(self):
        assert_repaired_content(COMMITTED_ROOT, predator.EXAM_ID)

    def test_castle_committed_content(self):
        assert_repaired_content(COMMITTED_ROOT, castle.EXAM_ID)

    def test_committed_corrections_match_sources_without_applying(self):
        # Existing correction tests prove reapplication and stale-source refusal.
        # These read-only checks bind their maintained inputs to shipped assets.
        predator.correct(COMMITTED_ROOT)
        castle.correct(COMMITTED_ROOT)


class ReadingContentNegativeTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        paths = [directory / 'manifest.js' for directory in MANIFEST_MARKERS]
        paths += [directory / f'{exam_id}.js' for directory in MANIFEST_MARKERS for exam_id in CONTRACTS]
        paths += [castle.SOURCE]
        self.originals = {path: (ROOT / path).read_bytes() for path in paths}
        self.restore()

    def restore(self):
        for relative, data in self.originals.items():
            path = self.root / relative
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(data)

    def mutate_payload(self, relative, mutate, marker='.register('):
        path = self.root / relative
        parsed = read_object(path, marker)
        mutate(parsed[0])
        write_object(path, parsed, parsed[0])

    def reject(self, exam_id, reason, mutate):
        self.restore()
        mutate()
        before = {p: (self.root / p).read_bytes() for p in self.originals if (self.root / p).exists()}
        with self.assertRaisesRegex(AssertionError, reason):
            assert_repaired_content(self.root, exam_id)
        after = {p: (self.root / p).read_bytes() for p in self.originals if (self.root / p).exists()}
        self.assertEqual(before, after, 'validation must not repair a failing fixture')

    def test_absent_modules_and_manifest_entries(self):
        for exam_id in CONTRACTS:
            path = EXPLANATIONS / f'{exam_id}.js'
            manifest = EXPLANATIONS / 'manifest.js'
            remove_entry = lambda: self.mutate_payload(manifest, lambda m: m.pop(exam_id), MANIFEST_MARKERS[EXPLANATIONS])
            for name, mutate, reason in [
                ('module', lambda: (self.root / path).unlink(), 'missing_module:reading-explanations'),
                ('manifest entry', remove_entry, 'missing_manifest_entry:reading-explanations'),
                ('both (original predator defect)', lambda: ((self.root / path).unlink(), remove_entry()),
                 'missing_manifest_entry:reading-explanations'),
            ]:
                with self.subTest(exam_id=exam_id, missing=name):
                    self.reject(exam_id, reason, mutate)

    def test_manifest_and_registry_identity(self):
        for exam_id in CONTRACTS:
            for field, value, reason in [('examId', 'wrong', 'manifest_identity'), ('dataKey', 'wrong', 'manifest_identity'),
                                         ('script', './wrong.js', 'manifest_script')]:
                with self.subTest(exam_id=exam_id, field=field):
                    self.reject(exam_id, reason, lambda: self.mutate_payload(
                        EXPLANATIONS / 'manifest.js', lambda m: m[exam_id].update({field: value}), MANIFEST_MARKERS[EXPLANATIONS]))
            path = EXPLANATIONS / f'{exam_id}.js'
            for name, mutate, reason in [
                ('payload ID', lambda e: e.update(examId='wrong'), 'registry_identity'),
                ('metadata ID', lambda e: e['meta'].update(examId='wrong'), 'metadata_identity'),
                ('schema', lambda e: e.update(schemaVersion='wrong'), 'explanation_schema'),
            ]:
                with self.subTest(exam_id=exam_id, field=name):
                    self.reject(exam_id, reason, lambda: self.mutate_payload(path, mutate))
            def change_registration():
                target = self.root / path
                target.write_text(target.read_text(encoding='utf-8').replace(
                    f'.register("{exam_id}",', '.register("wrong",', 1), encoding='utf-8')
            with self.subTest(exam_id=exam_id, field='registry key'):
                self.reject(exam_id, 'registry_identity', change_registration)

    def test_question_coverage_order_and_groups(self):
        mutations = [
            ('missing_question_id', lambda e: e['questionExplanations'][-1]['items'].pop()),
            ('duplicate_question_id', lambda e: e['questionExplanations'][0]['items'].append(copy.deepcopy(e['questionExplanations'][0]['items'][0]))),
            ('unknown_question_id', lambda e: e['questionExplanations'][-1]['items'].append({'questionId': 'q99'})),
            ('question_order', lambda e: e['questionExplanations'][0]['items'].reverse()),
            ('question_group_mapping', lambda e: e['questionExplanations'][1]['items'].insert(0, e['questionExplanations'][0]['items'].pop())),
            ('question_range', lambda e: e['questionExplanations'][0]['questionRange'].update(start=99)),
        ]
        for exam_id in CONTRACTS:
            for reason, mutate in mutations:
                with self.subTest(exam_id=exam_id, defect=reason):
                    self.reject(exam_id, reason, lambda: self.mutate_payload(EXPLANATIONS / f'{exam_id}.js', mutate))

    def test_answer_display_and_meaningful_explanations(self):
        mutations = [
            ('display_mapping', lambda i: i.update(questionNumber=99)),
            ('answer_mapping', lambda i: i.update(text=re.sub(r'答案：[^\n]+', '答案：WRONG', i['text']))),
            ('empty_explanation', lambda i: i.update(text=' \n')),
            ('placeholder_explanation', lambda i: i.update(text=i['text'] + '\n解析：根据具体题目分析')),
            ('missing_meaningful_rationale', lambda i: i.update(text=re.sub(r'解析：[^\n]+', '解析：', i['text']))),
            ('missing_原文', lambda i: i.update(text=re.sub(r'原文：[^\n]+', '原文：', i['text']))),
            ('missing_译文', lambda i: i.update(text=re.sub(r'译文：[^\n]+', '译文：', i['text']))),
        ]
        for exam_id in CONTRACTS:
            for reason, mutate in mutations:
                with self.subTest(exam_id=exam_id, defect=reason):
                    self.reject(exam_id, reason, lambda: self.mutate_payload(
                        EXPLANATIONS / f'{exam_id}.js', lambda e: mutate(e['questionExplanations'][0]['items'][0])))
            with self.subTest(exam_id=exam_id, defect='exam_display_contract'):
                self.reject(exam_id, 'exam_display_contract', lambda: self.mutate_payload(
                    EXAMS / f'{exam_id}.js', lambda e: e['questionDisplayMap'].update(q1='99')))

    def test_predator_evidence_must_come_from_current_passage(self):
        def mutate(explanation):
            item = explanation['questionExplanations'][0]['items'][0]
            item['text'] = re.sub(r'原文：[^\n]+', '原文：An invented source quotation.', item['text'])
        self.reject(predator.EXAM_ID, 'unbound_evidence', lambda: self.mutate_payload(predator.OUTPUT, mutate))

    def test_castle_translation_coverage_and_binding(self):
        def stale_note(notes):
            notes[0]['sourceText'] = 'Different source text with a self-consistent hash.'
            notes[0]['sourceTextSha256'] = hashlib.sha256(notes[0]['sourceText'].encode()).hexdigest()
        def swap_text(notes):
            notes[0]['text'], notes[1]['text'] = notes[1]['text'], notes[0]['text']
        mutations = [
            ('original castle defect', 'translation_coverage', lambda notes: notes.clear()),
            ('removed paragraph', 'translation_coverage', lambda notes: notes.pop()),
            ('extra paragraph', 'translation_coverage', lambda notes: notes.append(copy.deepcopy(notes[0]))),
            ('empty text', 'empty_translation', lambda notes: notes[0].update(text=' \n')),
            ('missing text', 'empty_translation', lambda notes: notes[0].pop('text')),
            ('swapped notes', 'translation_label_order', lambda notes: notes.reverse()),
            ('swapped translations only', 'translation_text_binding', swap_text),
            ('wrong unit', 'translation_unit_order', lambda notes: notes[0].update(sourceUnitId='block:p-2')),
            ('missing unit', 'translation_unit_order', lambda notes: notes[0].pop('sourceUnitId')),
            ('stale rehashed source', 'translation_source_text', stale_note),
            ('wrong source hash', 'translation_source_hash', lambda notes: notes[0].update(sourceTextSha256='0' * 64)),
        ]
        for name, reason, mutate in mutations:
            with self.subTest(defect=name):
                self.reject(castle.EXAM_ID, reason, lambda: self.mutate_payload(castle.OUTPUT, lambda e: mutate(e['passageNotes'])))

    def test_changed_source_cannot_keep_old_translations_at_the_same_count(self):
        def change_source(exam):
            block = exam['passage']['blocks'][0]
            block['html'] = block['html'].replace('1229', '1230')
        self.reject(castle.EXAM_ID, 'translation_source_text', lambda: self.mutate_payload(castle.EXAM, change_source))


if __name__ == '__main__':
    unittest.main()
