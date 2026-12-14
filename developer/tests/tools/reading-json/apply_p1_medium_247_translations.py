#!/usr/bin/env python3
"""Check or reapply the source-bound castle passage translations for issue #351."""
from __future__ import annotations

import argparse
import copy
import html
import json
import re
from pathlib import Path

from sync_passage_release import digest, read_object, translated_passage_notes, write_object

ROOT = Path(__file__).resolve().parents[4]
EXAM_ID = 'p1-medium-247'
SOURCE = Path('developer/data/reading-passage-translations/p1-medium-247.json')
EXAM = Path('assets/generated/reading-exams/p1-medium-247.js')
OUTPUT = Path('assets/generated/reading-explanations/p1-medium-247.js')


def require(condition, message):
    if not condition:
        raise ValueError(message)


def passage_source(exam):
    """Adapt this committed, unlettered HTML passage to the sidecar contract.

    p-1..p-9 are local reader block IDs, not claimed upstream Passage IDs.
    The full passage hash is checked before this deliberately bounded adapter.
    """
    markup = '\n'.join(block.get('bodyHtml') or block.get('html', '') for block in exam['passage']['blocks'])
    visible = lambda value: html.unescape(re.sub(r'<[^>]*>', '', value)).strip()
    titles = re.findall(r'<h3\b[^>]*>(.*?)</h3>', markup, re.S | re.I)
    paragraphs = [visible(value) for value in re.findall(r'<p\b[^>]*>(.*?)</p>', markup, re.S | re.I)]
    require(len(titles) == 1 and visible(titles[0]) == 'Building a castle', 'castle_title_mismatch')
    require(len(paragraphs) == 10 and paragraphs[0].startswith('You should spend about 20 minutes'),
            'castle_paragraph_structure_mismatch')
    blocks = [{'blockId': f'p-{index}', 'type': 'paragraph', 'label': chr(64 + index), 'text': text}
              for index, text in enumerate(paragraphs[1:], 1)]
    require(all(block['text'] for block in blocks), 'castle_empty_source_paragraph')
    return {'passageId': exam['sourceRefs']['passageRelease']['passageId'],
            'part': {'passage': {'title': visible(titles[0]), 'blocks': blocks}}}


def build_notes(exam, correction):
    require(correction['schemaVersion'] == 'ReadingPassageTranslationCorrectionV1', 'correction_schema_mismatch')
    require(correction['examId'] == exam['examId'] == EXAM_ID, 'correction_identity_mismatch')
    provenance = correction['provenance']
    require(provenance['kind'] == 'newly-authored' and provenance['sourcePath'] == EXAM.as_posix(),
            'correction_provenance_mismatch')
    require(digest(exam['passage']) == provenance['sourcePassageSha256'],
            'source_passage_changed: review all translations before updating the source binding')
    source = passage_source(exam)
    units = correction['units']
    # The shared helper validates coverage, exact source text and both hashes;
    # enforce order and types here because the review consumer pairs by position.
    expected = [('title', 'title', None)] + [(f'block:p-{i}', 'paragraph', f'p-{i}') for i in range(1, 10)]
    require([(u['unitId'], u['unitType'], u.get('blockId')) for u in units] == expected,
            'translation_order_or_type_mismatch')
    notes = translated_passage_notes(source, correction)
    require(len(notes) == 9 and [note['label'] for note in notes] == [f'Paragraph {c}' for c in 'ABCDEFGHI'],
            'translation_label_mismatch')
    return notes


def correct(root=ROOT, apply=False):
    correction = json.loads((root / SOURCE).read_text(encoding='utf-8'))
    exam = read_object(root / EXAM, '.register(')[0]
    notes = build_notes(exam, correction)
    parsed = read_object(root / OUTPUT, '.register(')
    explanation = parsed[0]
    require(explanation['schemaVersion'] == 'ReadingExplanationV1' and explanation['examId'] == EXAM_ID,
            'explanation_identity_mismatch')
    payload = copy.deepcopy(explanation)
    payload['passageNotes'] = notes
    payload['meta']['passageTranslationSource'] = {'path': SOURCE.as_posix(), **correction['provenance']}
    if apply:
        # Own only the paragraph notes and their provenance; preserve every
        # existing question explanation, other metadata and the module wrapper.
        write_object(root / OUTPUT, parsed, payload)
    else:
        require(explanation == payload, 'translation_module_drift: rerun with --apply')
    return {'examId': EXAM_ID, 'paragraphs': len(notes),
            'sourcePassageSha256': correction['provenance']['sourcePassageSha256'],
            'mode': 'apply' if apply else 'check'}


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument('--apply', action='store_true', help='Update only this module\'s paragraph notes and provenance.')
    mode.add_argument('--check', action='store_true', help='Check source binding and generated notes (default).')
    args = parser.parse_args()
    print(json.dumps(correct(apply=args.apply)))
