"""Contracts that prevent silent corruption when importing a new Passage release."""
import base64
import importlib.util
import json
import hashlib
import tempfile
import unittest
from pathlib import Path

MODULE = Path(__file__).resolve().parents[1] / 'tools/reading-json/sync_passage_release.py'
spec = importlib.util.spec_from_file_location('passage_sync', MODULE)
sync = importlib.util.module_from_spec(spec)
spec.loader.exec_module(sync)


class PassageSyncTests(unittest.TestCase):
    def new_source_fixture(self):
        source = {'passageId': 'passage.owner.20261005.overnight.n063', 'title': 'A new source', 'passagePosition': 1, 'difficulty_current': 3, 'source': {'packageId': 'source-package'}, 'part': {'passage': {'title': 'A new source', 'blocks': [{'blockId': 'b1', 'type': 'paragraph', 'text': 'Hooks were made of wood.'}]}, 'tasks': [{'taskId': 't1', 'questionType': 'note_completion', 'interactionVariant': 'text_entry', 'layoutVariant': 'notes', 'heading': 'Questions 1–1', 'instructions': ['Write ONE WORD ONLY.'], 'responseSlotIds': ['s1'], 'content': {'items': [{'itemId': 'i1', 'text': 'Made of ________.', 'responseSlotIds': ['s1']}]}}]}, 'responseSlots': [{'responseSlotId': 's1', 'displayNumber': 1}], 'scoreSlots': [{'scoreSlotId': 'score1', 'taskId': 't1', 'responseSlotIds': ['s1'], 'evaluation': 'normalized-text', 'accepted': [{'kind': 'text', 'value': 'wood'}]}], 'reviewEntries': [{'scoreSlotId': 'score1', 'answerDisplay': 'wood', 'evidence': [{'quote': 'Hooks were made of wood.', 'translation': '鱼钩由木材制成。'}], 'explanation': '材料对应 wood。'}]}
        units = []
        for unit_id, kind, block, text, zh in [('title', 'title', None, source['title'], '新题源'), ('block:b1', 'paragraph', 'b1', 'Hooks were made of wood.', '鱼钩由木材制成。')]:
            units.append({'unitId': unit_id, 'unitType': kind, 'blockId': block, 'sourceText': text, 'translationZh': zh, 'sourceTextSha256': hashlib.sha256(text.encode()).hexdigest(), 'translationSha256': hashlib.sha256(zh.encode()).hexdigest()})
        return source, {'passageId': source['passageId'], 'units': units}

    def test_new_source_has_no_pdf_and_complete_bound_explanations(self):
        source, translation = self.new_source_fixture()
        entry, exam, explanation = sync.new_exam_assets(source, {'frequency': 'high'}, '2026-12', 'release-sha', 'release.html', translation)
        self.assertFalse(entry['hasPdf'])
        self.assertEqual(entry['pdfFilename'], '')
        self.assertNotIn('pdf', exam['sourceRefs'])
        self.assertEqual(exam['answerKey'], {'q1': 'wood'})
        self.assertEqual(exam['questionDisplayMap'], {'q1': '1'})
        self.assertEqual(len(explanation['passageNotes']), 1, 'translated title must not displace paragraph notes')
        self.assertEqual(explanation['passageNotes'][0]['sourceText'], 'Hooks were made of wood.')
        item = explanation['questionExplanations'][0]['items'][0]
        self.assertEqual(item['questionId'], 'q1')
        self.assertIn('答案：wood', item['text'])
        self.assertIn('原文：Hooks were made of wood.', item['text'])

    def test_new_source_rejects_mismatched_or_incomplete_translation(self):
        source, translation = self.new_source_fixture()
        translation['units'][1]['sourceText'] = 'An unrelated passage.'
        with self.assertRaisesRegex(ValueError, 'translation_source_binding_mismatch'):
            sync.translated_passage_notes(source, translation)
        source, translation = self.new_source_fixture()
        translation['units'].pop()
        with self.assertRaisesRegex(ValueError, 'translation_coverage_mismatch'):
            sync.translated_passage_notes(source, translation)

    def test_nested_translation_extraction_never_executes_scripts(self):
        sidecar = {'passages': [{'passageId': 'one', 'units': []}]}
        runtime = '<script>throw new Error("do not run"); window.__IELTS_REVIEW_TRANSLATIONS__ = ' + json.dumps(sidecar) + ';</script>'
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / 'release.html'
            path.write_text('window.__IELTS_STUDENT_RUNTIME_TEMPLATE__ = ' + json.dumps(runtime) + ';', encoding='utf8')
            self.assertEqual(sync.unpack_translations(path), {'one': sidecar['passages'][0]})

    def test_passage_preserves_the_separate_lead(self):
        source = {'title': 'Title', 'part': {'passage': {'lead': 'A separate introduction & context.', 'blocks': [{'type': 'paragraph', 'label': 'A', 'text': 'Body.'}]}}}
        markup = sync.render_passage(source)
        self.assertIn('A separate introduction &amp; context.', markup)
        self.assertIn('<strong>A</strong> Body.', markup)

    def test_static_unpack_never_executes_javascript(self):
        library = {'sources': [{'passageId': 'one'}]}
        manifest = {'passages': [{'passageId': 'one'}]}
        payload = 'window.__STUDENT_LIBRARY__ = ' + json.dumps(library) + '; throw new Error("do not run"); window.__STUDENT_MANIFEST__ = ' + json.dumps(manifest) + ';'
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / 'release.html'
            path.write_text('<script id="zyz-integrity-payload" type="application/octet-stream">' + base64.b64encode(payload.encode()).decode() + '</script>', encoding='utf8')
            self.assertEqual(sync.unpack(path)[:2], (library, manifest))
            library['sources'].append({'passageId': 'one'})
            path.write_text('window.__STUDENT_LIBRARY__ = ' + json.dumps(library) + '; window.__STUDENT_MANIFEST__ = ' + json.dumps(manifest), encoding='utf8')
            with self.assertRaisesRegex(ValueError, 'duplicate_source_identity'):
                sync.unpack(path)

    def test_number_changes_are_not_formatting_noise(self):
        self.assertTrue(sync.contains_text('Around 2 million ________ lived here.', '<p>Around 2 million <strong>14</strong><input> lived here.</p>'))
        self.assertFalse(sync.contains_text('Around 3 million ________ lived here.', '<p>Around 2 million <strong>14</strong><input> lived here.</p>'))
        self.assertEqual(sync.preserve_equivalent_answer('19 centimetres', '29 centimetres', {'content': {}, 'questionType': 'short_answer'}), '29 centimetres')

    def test_word_limit_changes_trigger_a_task_update(self):
        task = {'rules': {'wordLimit': {'sourceText': 'NO MORE THAN TWO WORDS'}}}
        self.assertTrue(sync.changed_word_limit(task, '<p>Write <strong>ONE WORD ONLY</strong>.</p>'))
        self.assertFalse(sync.changed_word_limit(task, '<p>Write NO MORE THAN TWO WORDS.</p>'))

    def test_collapsed_choice_keeps_released_id_and_display_range(self):
        source = {'responseSlots': [{'responseSlotId': f's{i}', 'displayNumber': 38 + i} for i in range(3)]}
        old = {'questionOrder': ['q12'], 'answerKey': {'q12': ['A', 'D', 'E']}, 'questionDisplayMap': {'q12': '38-40'}, 'questionGroups': [{'kind': 'multi_choice', 'questionIds': ['q12']}]}
        mapping, display = sync.slot_mapping(source, old)
        self.assertEqual(list(mapping.values()), ['q12'] * 3)
        self.assertEqual(display, {'q12': '38-40'})

    def test_unordered_scores_are_assigned_once_per_storage_slot(self):
        task = {'taskId': 't', 'questionType': 'multiple_choice', 'interactionVariant': 'choice_set', 'responseSlotIds': ['s1', 's2'], 'content': {'options': [{'optionId': f'o{i}', 'text': str(i)} for i in range(3)]}}
        source = {'part': {'tasks': [task]}, 'scoreSlots': [{'scoreSlotId': f'k{i}', 'taskId': 't', 'responseSlotIds': ['s1', 's2'], 'evaluation': 'unordered-membership', 'accepted': [{'kind': 'option-id', 'value': f'o{i}'}]} for i in [0, 2]]}
        self.assertEqual(sync.source_answers(source, {'s1': 'q1', 's2': 'q2'}), {'q1': 'A', 'q2': 'C'})
        self.assertEqual(sync.source_answers(source, {'s1': 'q1', 's2': 'q1'}), {'q1': ['A', 'C']})

    def test_renderer_rejects_lost_response_inlines(self):
        task = {'taskId': 't', 'questionType': 'note_completion', 'interactionVariant': 'text_entry', 'layoutVariant': 'notes', 'heading': 'Questions 1–2', 'responseSlotIds': ['s1', 's2'], 'content': {'items': [{'itemId': 'i1', 'text': 'One blank', 'inlines': [{'type': 'response', 'responseSlotId': 's1'}]}]}}
        with self.assertRaisesRegex(ValueError, 'rendered_response_mismatch'):
            sync.render_task(task, {}, {'s1': 'q1', 's2': 'q2'}, {'q1': '1', 'q2': '2'})


if __name__ == '__main__':
    unittest.main()
