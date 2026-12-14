#!/usr/bin/env python3
"""Check or reapply the source-bound explanation correction for issue #350."""
from __future__ import annotations

import argparse
import html
import json
import re
from pathlib import Path

from sync_passage_release import digest, read_object, write_object, write_registered_payload

ROOT = Path(__file__).resolve().parents[4]
EXAM_ID = 'p3-low-240'
SOURCE = Path('developer/data/reading-explanation-corrections/p3-low-240.json')
EXAM = Path('assets/generated/reading-exams/p3-low-240.js')
OUTPUT = Path('assets/generated/reading-explanations/p3-low-240.js')
MANIFEST = OUTPUT.parent / 'manifest.js'
CONTRACT_FIELDS = ('examId', 'passage', 'questionGroups', 'questionOrder', 'questionDisplayMap', 'answerKey')
RANGES = [(27, 32), (33, 36), (37, 40)]


def require(condition, message):
    if not condition:
        raise ValueError(message)


def visible(text):
    return ' '.join(html.unescape(re.sub(r'<[^>]*>', ' ', text)).split())


def build_payload(exam, source):
    require(source['schemaVersion'] == 'ReadingExplanationCorrectionV1', 'correction_schema_mismatch')
    require(source['examId'] == exam['examId'] == EXAM_ID, 'correction_identity_mismatch')
    provenance = source['provenance']
    require(provenance['kind'] == 'newly-authored' and provenance['sourcePath'] == EXAM.as_posix(),
            'correction_provenance_mismatch')
    require(digest({key: exam[key] for key in CONTRACT_FIELDS}) == provenance['sourceContractSha256'],
            'source_contract_changed: review the passage, questions and answers before updating the correction')
    sections = source['sections']
    require([(s['questionRange']['start'], s['questionRange']['end']) for s in sections] == RANGES,
            'correction_ranges_mismatch')
    require(len(exam['questionGroups']) == len(sections), 'correction_groups_mismatch')
    ids = [item['questionId'] for section in sections for item in section['items']]
    require(ids == exam['questionOrder'] and len(ids) == len(set(ids)) == 14 and set(ids) == set(exam['answerKey']),
            'correction_question_coverage_mismatch')
    passage = visible(' '.join(block['html'] for block in exam['passage']['blocks']))
    rendered_sections = []
    for section, group in zip(sections, exam['questionGroups']):
        require([item['questionId'] for item in section['items']] == group['questionIds'],
                'correction_group_order_mismatch')
        items = []
        for item in section['items']:
            qid = item['questionId']
            number = item['questionNumber']
            require(str(number) == exam['questionDisplayMap'][qid], 'correction_display_mismatch:' + qid)
            require(item['answer'] == exam['answerKey'][qid], 'correction_answer_mismatch:' + qid)
            require(item['location'].strip() and len(item['rationale'].strip()) >= 30,
                    'correction_explanation_empty:' + qid)
            require(item['evidence'], 'correction_evidence_empty:' + qid)
            answer = item['answer']
            if item.get('answerLabel'):
                answer += '（' + item['answerLabel'] + '）'
            lines = [f'第{number}题', '答案：' + answer, '定位：' + item['location']]
            for evidence in item['evidence']:
                quote = visible(evidence['quote'])
                require(quote and quote in passage, 'correction_evidence_not_in_passage:' + qid)
                require(evidence['translation'].strip(), 'correction_translation_empty:' + qid)
                lines.extend(['原文：' + evidence['quote'], '译文：' + evidence['translation']])
            lines.append('解析：' + item['rationale'])
            items.append({'questionId': qid, 'questionNumber': number, 'text': '\n'.join(lines)})
        question_range = section['questionRange']
        rendered_sections.append({
            'sectionTitle': f"Questions {question_range['start']}–{question_range['end']}",
            'questionRange': question_range,
            'items': items,
        })
    return {
        'schemaVersion': 'ReadingExplanationV1', 'examId': EXAM_ID,
        'meta': {
            'examId': EXAM_ID, 'title': exam['meta']['title'], 'category': exam['meta']['category'],
            'sourceDoc': SOURCE.as_posix(), 'noteType': '详解', 'matchedTitle': exam['meta']['title'],
            'provenance': provenance,
        },
        'passageNotes': [], 'questionExplanations': rendered_sections,
    }


def correct(root=ROOT, apply=False):
    source = json.loads((root / SOURCE).read_text(encoding='utf-8'))
    exam = read_object(root / EXAM, '.register(')[0]
    payload = build_payload(exam, source)
    entry = {
        'examId': EXAM_ID, 'dataKey': EXAM_ID, 'script': '../reading-explanations/' + OUTPUT.name,
        'title': payload['meta']['title'], 'sourceDoc': SOURCE.as_posix(),
        'matchedTitle': payload['meta']['matchedTitle'],
    }
    manifest_parsed = read_object(root / MANIFEST, 'global.__READING_EXPLANATION_MANIFEST__ =')
    manifest = manifest_parsed[0]
    if apply:
        # Validate every input before writing; only these two assets are owned here.
        write_registered_payload(root / OUTPUT, '__READING_EXPLANATION_DATA__', payload)
        manifest[EXAM_ID] = entry
        write_object(root / MANIFEST, manifest_parsed, manifest)
    else:
        require(manifest.get(EXAM_ID) == entry, 'correction_manifest_drift: rerun with --apply')
        require((root / OUTPUT).is_file(), 'correction_module_missing: rerun with --apply')
        module = (root / OUTPUT).read_text(encoding='utf-8')
        require('__READING_EXPLANATION_DATA__.register("' + EXAM_ID + '"' in module,
                'correction_registry_mismatch')
        require(read_object(root / OUTPUT, '.register(')[0] == payload,
                'correction_module_drift: rerun with --apply')
    return {'examId': EXAM_ID, 'questions': 14, 'ranges': RANGES,
            'sourceContractSha256': source['provenance']['sourceContractSha256'],
            'mode': 'apply' if apply else 'check'}


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument('--apply', action='store_true', help='Reapply only the module and its manifest entry.')
    mode.add_argument('--check', action='store_true', help='Check source binding and generated content (default).')
    args = parser.parse_args()
    print(json.dumps(correct(apply=args.apply)))
