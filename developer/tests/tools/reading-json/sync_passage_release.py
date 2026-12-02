#!/usr/bin/env python3
"""Statically unpack a Passage release and audit/sync existing reading assets.

No JavaScript from the supplied document is executed. Existing exam identities,
PDF availability, manifest wrappers and unaffected HTML are retained.
"""
from __future__ import annotations

import argparse
import base64
import copy
import hashlib
import html
import json
import re
import unicodedata
from collections import Counter
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
EXAMS = ROOT / 'assets/generated/reading-exams'
EXPLANATIONS = ROOT / 'assets/generated/reading-explanations'
FREQUENCIES = {'high': '高频', 'medium': '中频', 'low': '低频'}
# Reviewed title aliases: the first paragraph must also match before use.
ALIASES = {}
# Released IDs are permanent even when a later monthly frequency changes.
NEW_SOURCE_EXAM_IDS = {
    'passage.owner.20261005.overnight.n046': 'p2-low-252',
    'passage.owner.20261005.overnight.n094-n122': 'p2-low-253',
    'passage.owner.20261005.overnight.n063': 'p1-high-254',
    'passage.owner.20261004.intake2.f14': 'p3-high-255',
    'passage.owner.20261004.intake2.f16': 'p3-high-256',
    'passage.owner.20261005.adjudication.n062': 'p1-high-257',
}


def canonical(text):
    text = html.unescape(re.sub(r'<[^>]*>', ' ', str(text)))
    text = unicodedata.normalize('NFKD', text).casefold()
    return ''.join(c for c in text if c.isalpha())


def answer_token(value):
    return ''.join(c for c in unicodedata.normalize('NFKD', str(value)).casefold() if c.isalnum())


def contains_text(text, markup):
    visible = html.unescape(re.sub(r'<[^>]*>', ' ', markup))
    # Blank controls insert question numbers inside completion sentences. Match
    # their surrounding fragments without discarding numbers in the source text.
    parts = re.split(r'_{2,}', text)
    return all(answer_token(part) in answer_token(visible) for part in parts if answer_token(part))


def changed_word_limit(task, markup):
    limit = task.get('rules', {}).get('wordLimit') or {}
    source_text = limit.get('sourceText', '')
    old_limits = re.findall(r'NO MORE THAN (?:ONE|TWO|THREE|FOUR) WORDS?|ONE WORD ONLY', html.unescape(re.sub(r'<[^>]*>', ' ', markup)).upper())
    return bool(source_text and old_limits and not any(answer_token(old) in answer_token(source_text) for old in old_limits))


def digest(value):
    return hashlib.sha256(json.dumps(value, sort_keys=True, ensure_ascii=False).encode()).hexdigest()


def read_object(path, marker):
    text = path.read_text(encoding='utf-8')
    start = text.index('{', text.index(marker) + len(marker))
    value, length = json.JSONDecoder().raw_decode(text[start:])
    return value, text, start, start + length


def write_object(path, parsed, value):
    _, text, start, end = parsed
    path.write_text(text[:start] + json.dumps(value, ensure_ascii=False, indent=2) + text[end:], encoding='utf-8')


def release_text(path):
    raw = path.read_bytes()
    text = raw.decode('utf-8-sig')
    envelope = re.search(r'<script\b[^>]*id=["\']zyz-integrity-payload["\'][^>]*>(.*?)</script>', text, re.S)
    if envelope:
        text = base64.b64decode(re.sub(r'\s+', '', envelope[1]), validate=True).decode('utf-8')
    return text, hashlib.sha256(raw).hexdigest()


def unpack(path):
    text, file_sha = release_text(path)
    objects = {}
    for key in ('LIBRARY', 'MANIFEST'):
        match = re.search(r'window\.__STUDENT_' + key + r'__\s*=\s*', text)
        if not match:
            raise ValueError(f'missing_student_{key.lower()}')
        objects[key], _ = json.JSONDecoder().raw_decode(text[match.end():])
    library, manifest = objects['LIBRARY'], objects['MANIFEST']
    source_ids = [s['passageId'] for s in library['sources']]
    monthly_ids = [s['passageId'] for s in manifest['passages']]
    if len(source_ids) != len(set(source_ids)) or len(monthly_ids) != len(set(monthly_ids)):
        raise ValueError('duplicate_source_identity')
    if set(source_ids) != set(monthly_ids):
        raise ValueError('library_manifest_identity_mismatch')
    return library, manifest, file_sha


def unpack_translations(path):
    text, _ = release_text(path)
    match = re.search(r'window\.__IELTS_STUDENT_RUNTIME_TEMPLATE__\s*=\s*', text)
    if not match:
        raise ValueError('missing_translation_runtime')
    runtime, _ = json.JSONDecoder().raw_decode(text[match.end():])
    match = re.search(r'window\.__IELTS_REVIEW_TRANSLATIONS__\s*=\s*', runtime)
    if not match:
        raise ValueError('missing_full_translation_sidecar')
    sidecar, _ = json.JSONDecoder().raw_decode(runtime[match.end():])
    passages = sidecar['passages']
    if len({p['passageId'] for p in passages}) != len(passages):
        raise ValueError('duplicate_translation_identity')
    return {p['passageId']: p for p in passages}


def content_texts(value):
    if isinstance(value, list):
        for child in value:
            yield from content_texts(child)
    elif isinstance(value, dict):
        for key, child in value.items():
            if key in {'text', 'stem', 'caption'} and isinstance(child, str):
                if canonical(child) and not re.fullmatch(r'(?:Paragraph|Section) [A-Z]', child):
                    yield child
            elif key not in {'inlines', 'stemInlines', 'extensions', 'targets', 'mapping', 'choice', 'edges'}:
                yield from content_texts(child)


def option_values(task):
    result = {}
    content = task['content']
    lists = [content.get('options', [])] + [item.get('options', []) for item in content.get('items', [])]
    for options in lists:
        for i, option in enumerate(options):
            label = option.get('label')
            if not label:
                if task['questionType'] in {'true_false_not_given', 'yes_no_not_given'}:
                    label = option['text']
                elif task['questionType'] == 'matching_headings':
                    tail = option['optionId'].rsplit('.', 1)[-1]
                    label = tail if re.fullmatch('[ivxlcdm]+', tail) else ['i', 'ii', 'iii', 'iv', 'v', 'vi', 'vii', 'viii', 'ix', 'x', 'xi', 'xii', 'xiii', 'xiv', 'xv'][i]
                else:
                    label = chr(65 + i)
            result[option['optionId']] = str(label)
    return result


def escape(value):
    return html.escape(str(value), quote=True)


def render_passage(source):
    passage = source['part']['passage']
    markup = '<h2>' + escape(passage.get('label', '')) + '</h2><h3>' + escape(source['title']) + '</h3>'
    if passage.get('lead'):
        markup += '<p class="passage-lead"><em>' + escape(passage['lead']) + '</em></p>'
    for block in passage['blocks']:
        if block.get('type') not in {'paragraph', 'heading', 'subheading', 'standfirst', 'footnote'}:
            raise ValueError('unsupported_passage_block:' + str(block.get('type')))
        markup += '<p>' + ('<strong>' + escape(block['label']) + '</strong> ' if block.get('label') else '') + escape(block.get('text', '')) + '</p>'
    return markup


def render_task(task, slots, qmap, display):
    """Render source semantics using controls already supported by the runtime."""
    content = task['content']
    options = content.get('options', [])
    labels = option_values(task)
    rendered_slots = []

    def field(slot_id):
        rendered_slots.append(slot_id)
        qid = qmap[slot_id]
        number = display[qid]
        if task['interactionVariant'] == 'option_mapping':
            opts = ''.join(f'<option value="{escape(labels[o["optionId"]])}">{escape(labels[o["optionId"]])}</option>' for o in options)
            return f'<strong>{escape(number)}</strong> <select name="{qid}" id="{qid}" aria-label="Question {escape(number)}"><option value=""></option>{opts}</select>'
        return f'<strong>{escape(number)}</strong> <input type="text" name="{qid}" id="{qid}" aria-label="Question {escape(number)}" autocomplete="off">'

    def item_markup(item):
        if item.get('inlines'):
            parts = []
            for inline in item['inlines']:
                if inline.get('type') == 'response':
                    parts.append(field(inline['responseSlotId']))
                else:
                    parts.append(escape(inline.get('text', '')))
            return ''.join(parts)
        ids = iter(item.get('responseSlotIds', []))
        text = str(item.get('text', ''))
        used = []

        def blank(_):
            slot_id = next(ids, None)
            if slot_id is None:
                raise ValueError(f'excess_blank:{task["taskId"]}:{item.get("itemId")}')
            used.append(slot_id)
            return field(slot_id)

        markup = re.sub(r'_{2,}|\[\[blank\]\]', blank, escape(text))
        for slot_id in ids:
            markup += ' ' + field(slot_id)
        return markup

    def item_paragraph(item):
        return '<p>' + item_markup(item) + '</p>'

    numbers = [display[qmap[s]] for s in task['responseSlotIds']]
    heading = 'Questions ' + numbers[0].split('-')[0] + '–' + numbers[-1].split('-')[-1]
    title = '<h4>' + escape(heading) + '</h4>'
    lead = ''.join('<p>' + escape(s) + '</p>' for s in task.get('instructions', []))
    body = title + lead
    if content.get('listTitle'):
        body += '<h5>' + escape(content['listTitle']) + '</h5>'
    variant = task['interactionVariant']
    kind = task['questionType']
    items = content.get('items', [])
    item_lookup = {i['itemId']: i for i in items}
    if variant == 'single_choice':
        for item in items:
            slot_id = item['responseSlotIds'][0]
            rendered_slots.append(slot_id)
            qid = qmap[slot_id]
            body += f'<div class="question-item" id="{qid}-anchor"><p><strong>{escape(display[qid])}</strong> {escape(item["text"])}</p><div class="radio-options">'
            item_options = item.get('options', options)
            if not item_options:
                raise ValueError('missing_single_choice_options:' + task['taskId'])
            for option in item_options:
                label = labels[option['optionId']]
                text = option['text'] if kind in {'true_false_not_given', 'yes_no_not_given'} else label + '. ' + option['text']
                body += f'<label><input type="radio" name="{qid}" value="{escape(label)}">{escape(text)}</label>'
            body += '</div></div>'
    elif variant == 'choice_set':
        rendered_slots.extend(task['responseSlotIds'])
        qids = list(dict.fromkeys(qmap[s] for s in task['responseSlotIds']))
        name = '-'.join(qids)
        body += ''.join('<p>' + escape(p['text']) + '</p>' for p in content.get('contextParagraphs', []))
        body += '<p>' + escape(content.get('stem', '')) + '</p><div class="checkbox-options">'
        for option in options:
            label = labels[option['optionId']]
            body += f'<label><input type="checkbox" name="{name}" value="{escape(label)}">{escape(label)}. {escape(option["text"])}</label>'
        body += '</div>'
    elif kind == 'matching_headings':
        for target in content['targets']:
            slot_id = next(s for s in task['responseSlotIds'] if slots[s].get('targetId') == target['targetId'])
            body += '<p>' + escape(target.get('label', '')) + ' ' + field(slot_id) + '</p>'
    elif task['layoutVariant'] == 'table':
        table = content['table']
        body += '<table>'
        if table.get('caption'):
            body += '<caption>' + escape(table['caption']) + '</caption>'
        for row in table['rows']:
            body += '<tr>'
            for cell in row['cells']:
                tag = 'th' if cell.get('kind') == 'header' else 'td'
                attrs = f' colspan="{int(cell.get("colSpan", 1))}" rowspan="{int(cell.get("rowSpan", 1))}"'
                value = item_markup(item_lookup[cell['itemId']]) if cell.get('itemId') else escape(cell.get('text', ''))
                body += f'<{tag}{attrs}>{value}</{tag}>'
            body += '</tr>'
        body += '</table>'
    elif task['layoutVariant'] == 'flow_chart':
        flow = content['flowChart']
        if flow.get('topology', 'linear') != 'linear':
            raise ValueError('unsupported_branching_flow:' + task['taskId'])
        body += '<h5>' + escape(flow.get('title', '')) + '</h5>'
        for index, node in enumerate(flow['nodes']):
            if index:
                body += '<p aria-hidden="true">↓</p>'
            body += item_paragraph(item_lookup[node['itemId']]) if node.get('itemId') else '<p>' + escape(node.get('text', '')) + '</p>'
    elif task['layoutVariant'] == 'diagram':
        raise ValueError('diagram_requires_visual_review:' + task['taskId'])
    elif content.get('sections'):
        for section in content['sections']:
            if section.get('label'):
                body += '<h5>' + escape(section['label']) + '</h5>'
            body += ''.join(item_paragraph(i) for i in section.get('items', []))
    else:
        body += ''.join(item_paragraph(i) for i in items)
    if variant == 'option_mapping':
        captions = []
        for option in options:
            label = labels[option['optionId']]
            caption = option['text'] if re.match(r'^' + re.escape(label) + r'[.)]\s', option['text'], re.I) else label + '. ' + option['text']
            captions.append('<p>' + escape(caption) + '</p>')
        body += '<div class="options-pool">' + ''.join(captions) + '</div>'
    if Counter(rendered_slots) != Counter(task['responseSlotIds']):
        raise ValueError('rendered_response_mismatch:' + task['taskId'])
    return '<div class="group">' + body + '</div>'


def slot_mapping(source, old):
    responses = source['responseSlots']
    old_order = old.get('questionOrder') or list(old['answerKey'])
    # Preserve released collapsed multi-answer ranges (one qid for several marks).
    if len(old_order) != len(responses):
        expanded = []
        for qid in old_order:
            value = str(old.get('questionDisplayMap', {}).get(qid, ''))
            match = re.fullmatch(r'(\d+)\s*[-–]\s*(\d+)', value)
            collapsed = any(g['questionIds'] == [qid] and g['kind'] in {'multi_choice', 'multiple_choice'} for g in old['questionGroups'])
            count = int(match[2]) - int(match[1]) + 1 if match else len(old['answerKey'][qid]) if collapsed and isinstance(old['answerKey'][qid], list) else 1
            expanded.extend([qid] * count)
        if len(expanded) == len(responses):
            old_order = expanded
        else:
            old_order = [f'q{i + 1}' for i in range(len(responses))]
    qmap = {s['responseSlotId']: qid for s, qid in zip(responses, old_order)}
    display = {}
    for response in responses:
        qid = qmap[response['responseSlotId']]
        number = str(response['displayNumber'])
        display[qid] = number if qid not in display else display[qid].split('-')[0] + '-' + number
    # Preserve released numbering wherever the storage slot survives.
    old_display = old.get('questionDisplayMap', {})
    if set(display) == set(old_order) and set(display) == set(old.get('answerKey', {})):
        display = {qid: str(old_display.get(qid, value)) for qid, value in display.items()}
    return qmap, display


def source_answers(source, qmap):
    task_options = {t['taskId']: option_values(t) for t in source['part']['tasks']}
    answers = {}
    for score in source['scoreSlots']:
        values = []
        for accepted in score['accepted']:
            value = accepted['value']
            if accepted['kind'] == 'option-id':
                value = task_options[score['taskId']][value]
            if value not in values:
                values.append(value)
        qids = list(dict.fromkeys(qmap[s] for s in score['responseSlotIds']))
        if score['evaluation'] == 'atomic-unordered-text-set':
            # Existing runtime accepts either member per slot; retain this
            # established representation rather than invent a new scoring mode.
            for qid in qids:
                answers[qid] = values
        elif score['evaluation'] == 'unordered-membership':
            for qid in qids:
                answers[qid] = list(dict.fromkeys((answers.get(qid, []) if isinstance(answers.get(qid), list) else [answers[qid]] if qid in answers else []) + values))
        else:
            if len(qids) != 1:
                raise ValueError('unsupported_multi_response_score:' + score['scoreSlotId'])
            answers[qids[0]] = values[0] if len(values) == 1 else values
    # Split unordered-membership slots require one canonical letter per slot.
    for task in source['part']['tasks']:
        if task['interactionVariant'] != 'choice_set':
            continue
        qids = list(dict.fromkeys(qmap[s] for s in task['responseSlotIds']))
        if len(qids) > 1:
            values = list(dict.fromkeys(v for qid in qids for v in (answers[qid] if isinstance(answers[qid], list) else [answers[qid]])))
            if len(values) != len(qids):
                raise ValueError('choice_set_cardinality:' + task['taskId'])
            for qid, value in zip(qids, values):
                answers[qid] = value
    return answers


def preserve_equivalent_answer(old_answer, new_answer, task):
    if old_answer is None:
        return new_answer
    old_values = old_answer if isinstance(old_answer, list) else [old_answer]
    new_values = new_answer if isinstance(new_answer, list) else [new_answer]
    accepted = {answer_token(v) for v in new_values}
    labels = option_values(task)
    content = task['content']
    options = content.get('options', []) + [o for i in content.get('items', []) for o in i.get('options', [])]
    for option in options:
        if answer_token(labels[option['optionId']]) in accepted:
            accepted.add(answer_token(option['text']))
    if all(answer_token(value) in accepted for value in old_values):
        return old_answer
    return new_answer


def explanation_from_source(old, source, qmap, display, answers, changed_questions, passage_changed):
    explanation = copy.deepcopy(old)
    old_items = {i['questionId']: i for s in old.get('questionExplanations', []) for i in s.get('items', [])}
    by_score = {s['scoreSlotId']: s for s in source['scoreSlots']}
    by_task = {t['taskId']: t for t in source['part']['tasks']}
    grouped = {}
    for review in source['reviewEntries']:
        score = by_score[review['scoreSlotId']]
        for slot_id in score['responseSlotIds']:
            qid = qmap[slot_id]
            if score['evaluation'] == 'unordered-membership' and not isinstance(answers[qid], list):
                labels = option_values(by_task[score['taskId']])
                if answers[qid] not in [labels[a['value']] for a in score['accepted']]:
                    continue
            grouped.setdefault(score['taskId'], {}).setdefault(qid, []).append(review)
    sections = []
    for task_id, rows in grouped.items():
        task = by_task[task_id]
        items = []
        for qid, reviews in rows.items():
            if not passage_changed and qid not in changed_questions and qid in old_items:
                retained = copy.deepcopy(old_items[qid])
                value = answers[qid]
                answer = str(value[0]) if isinstance(value, list) and '-' not in display[qid] else ', '.join(value) if isinstance(value, list) else str(value)
                # A retained explanation may use an obsolete letter while
                # the established input expects the option's full text.
                if not re.fullmatch('[A-Z]', answer):
                    retained['text'] = re.sub(r'(?m)^答案[：:]\s*[^\n]+', lambda _: '答案：' + answer, retained['text'])
                items.append(retained)
                continue
            value = answers[qid]
            collapsed = '-' in display[qid]
            answer = ', '.join(value) if isinstance(value, list) and collapsed else str(value[0]) if isinstance(value, list) else str(value)
            visible_number = display[qid].replace('-', '–')
            detail = ''
            if re.fullmatch('[A-Z]', answer):
                labels = option_values(task)
                options = task['content'].get('options', []) + [o for i in task['content'].get('items', []) for o in i.get('options', [])]
                option = next((o for o in options if labels[o['optionId']] == answer and (task['interactionVariant'] == 'choice_set' or o['text'] == reviews[0].get('answerDisplay'))), None)
                if option:
                    detail = '（' + option['text'] + '）'
            lines = [f'第{visible_number}题', f'答案：{answer}{detail}']
            for review in reviews:
                if review.get('answerDisplay'):
                    lines.append('对应内容：' + review['answerDisplay'])
                for evidence in review.get('evidence', []):
                    if evidence.get('location'):
                        lines.append('定位：' + evidence['location'])
                    if evidence.get('quote'):
                        lines.append('原文：' + evidence['quote'])
                    if evidence.get('translation'):
                        lines.append('译文：' + evidence['translation'])
                if review.get('explanation'):
                    lines.append('解析：' + review['explanation'])
            items.append({'questionId': qid, 'questionNumber': int(display[qid].split('-')[0]), 'text': '\n'.join(dict.fromkeys(lines))})
        numbers = [int(display[q].split('-')[0]) for q in rows]
        ends = [int(display[q].split('-')[-1]) for q in rows]
        sections.append({'sectionTitle': task['heading'], 'questionRange': {'start': min(numbers), 'end': max(ends)}, 'items': items, 'text': '\n\n'.join(i['text'] for i in items)})
    explanation['questionExplanations'] = sections
    if passage_changed:
        # The release does not include a full translated passage. Do not retain
        # translations of superseded paragraphs beside the new source text.
        explanation['passageNotes'] = []
    explanation['meta']['passageReleaseSource'] = source['source']
    return explanation


def translated_passage_notes(source, translation):
    passage = source['part']['passage']
    expected = {'title': passage['title']}
    if passage.get('lead'):
        expected['lead'] = passage['lead']
    expected.update({'block:' + b['blockId']: b['text'] for b in passage['blocks'] if b.get('text')})
    units = translation['units']
    if translation['passageId'] != source['passageId'] or Counter(u['unitId'] for u in units) != Counter(expected.keys()):
        raise ValueError('translation_coverage_mismatch:' + source['passageId'])
    notes = []
    for unit in units:
        if unit['sourceText'] != expected[unit['unitId']] or not unit.get('translationZh', '').strip():
            raise ValueError('translation_source_binding_mismatch:' + unit['unitId'])
        for text_key, hash_key in [('sourceText', 'sourceTextSha256'), ('translationZh', 'translationSha256')]:
            if hashlib.sha256(unit[text_key].encode('utf8')).hexdigest() != unit[hash_key]:
                raise ValueError('translation_hash_mismatch:' + unit['unitId'])
        if unit['unitType'] == 'title':
            # The runtime pairs notes positionally with <p> elements. The title
            # is already translated in meta.title, and is not a paragraph.
            continue
        elif unit['unitType'] == 'lead':
            label = '导语'
        else:
            index = next(i for i, b in enumerate(passage['blocks']) if b['blockId'] == unit['blockId'])
            block = passage['blocks'][index]
            label = 'Paragraph ' + block['label'] if block.get('label') else '第' + str(index + 1) + '段'
            if block['type'] == 'footnote':
                label = '注释'
        notes.append({'label': label, 'text': unit['translationZh'], 'sourceText': unit['sourceText'], 'sourceUnitId': unit['unitId'], 'sourceTextSha256': unit['sourceTextSha256']})
    return notes


def new_exam_assets(source, monthly_entry, month, file_sha, release_doc, translation):
    """Convert an authorized new passage into the two native register payloads."""
    exam_id = NEW_SOURCE_EXAM_IDS[source['passageId']]
    notes = translated_passage_notes(source, translation)
    chinese_title = next(u['translationZh'] for u in translation['units'] if u['unitType'] == 'title')
    title = source['title'] + ' ' + chinese_title
    frequency = monthly_entry['frequency']
    category = 'P' + str(source['passagePosition'])
    qmap = {s['responseSlotId']: f'q{i + 1}' for i, s in enumerate(source['responseSlots'])}
    slots = {s['responseSlotId']: s for s in source['responseSlots']}
    display = {qmap[s['responseSlotId']]: str(s['displayNumber']) for s in source['responseSlots']}
    answers = source_answers(source, qmap)
    groups, details = [], {}
    for i, task in enumerate(source['part']['tasks']):
        qids = [qmap[s] for s in task['responseSlotIds']]
        kind = {'multiple_choice': 'multi_choice' if task['interactionVariant'] == 'choice_set' else 'single_choice', 'matching_headings': 'matching', 'matching_information': 'matching', 'matching_features': 'matching', 'matching_sentence_endings': 'matching', 'note_completion': 'summary_completion', 'flowchart_completion': 'summary_completion'}.get(task['questionType'], task['questionType'])
        groups.append({'groupId': f'group-{i + 1}', 'kind': kind, 'questionType': task['questionType'], 'interactionVariant': task['interactionVariant'], 'layoutVariant': task['layoutVariant'], 'questionIds': qids, 'sourceTaskId': task['taskId'], 'rules': copy.deepcopy(task.get('rules', {})), 'bodyHtml': render_task(task, slots, qmap, display), 'allowOptionReuse': task.get('rules', {}).get('optionReuse') == 'allowed'})
        type_name = {'matching_headings': 'heading-matching', 'flowchart_completion': 'flow-chart'}.get(task['questionType'], task['questionType'].replace('_', '-'))
        variants = details.setdefault(type_name, [])
        if task['interactionVariant'] not in variants:
            variants.append(task['interactionVariant'])
    grouped_ids = [q for g in groups for q in g['questionIds']]
    if Counter(grouped_ids) != Counter(answers.keys()) or set(qmap.values()) != set(answers):
        raise ValueError('new_exam_question_coverage:' + exam_id)
    provenance = {'passageId': source['passageId'], 'month': month, 'htmlSha256': file_sha, 'source': source['source'], 'semanticSha256': digest({'part': source['part'], 'scores': source['scoreSlots']})}
    exam = {'schemaVersion': 'ReadingExamSourceV1', 'examId': exam_id, 'meta': {'title': title, 'titleZh': chinese_title, 'category': category, 'frequency': frequency, 'frequencyMonth': month, 'difficultyScore': monthly_entry.get('difficulty_current', source['difficulty_current']), 'pdfFilename': '', 'questionIntroHtml': '<h3>Questions</h3>'}, 'passage': {'blocks': [{'blockId': 'passage-main', 'kind': 'html', 'html': render_passage(source)}]}, 'questionGroups': groups, 'answerKey': answers, 'questionOrder': list(qmap.values()), 'questionDisplayMap': display, 'sourceRefs': {'passageRelease': provenance}, 'audit': {'matchStatus': 'source-import', 'notes': 'Imported from the supplied December release, including its bound full Chinese translation and per-question reviews.'}}
    entry = {'examId': exam_id, 'dataKey': exam_id, 'script': './' + exam_id + '.js', 'title': title, 'category': category, 'frequency': FREQUENCIES[frequency], 'frequencyMonth': month, 'difficultyScore': exam['meta']['difficultyScore'], 'path': 'assets/generated/reading-exams/', 'filename': exam_id + '.js', 'hasHtml': True, 'hasPdf': False, 'pdfFilename': '', 'sourceKind': 'generated-reading', 'zyzPassageId': source['passageId'], 'questionTypes': list(details), 'questionTypeDetails': details}
    explanation_seed = {'schemaVersion': 'ReadingExplanationV1', 'examId': exam_id, 'meta': {'examId': exam_id, 'title': title, 'category': category, 'sourceDoc': release_doc, 'matchedTitle': source['title'], 'translationSource': 'embedded full-translation sidecar'}, 'passageNotes': [], 'questionExplanations': []}
    explanation = explanation_from_source(explanation_seed, source, qmap, display, answers, set(answers), False)
    explanation['passageNotes'] = notes
    explanation_ids = [item['questionId'] for section in explanation['questionExplanations'] for item in section['items']]
    if Counter(explanation_ids) != Counter(answers.keys()):
        raise ValueError('new_exam_explanation_coverage:' + exam_id)
    return entry, exam, explanation


def write_registered_payload(path, registry, value):
    path.write_text('(function registerReadingData(global) {\n  \'use strict\';\n  if (!global.' + registry + ' || typeof global.' + registry + '.register !== "function") {\n    throw new Error("reading_registry_missing");\n  }\n  global.' + registry + '.register(' + json.dumps(value['examId']) + ', ' + json.dumps(value, ensure_ascii=False, indent=2) + '\n);\n})(typeof window !== "undefined" ? window : globalThis);\n', encoding='utf8')


def sync(args):
    library, monthly, file_sha = unpack(args.html)
    manifest_parsed = read_object(EXAMS / 'manifest.js', 'const manifest =')
    manifest = copy.deepcopy(manifest_parsed[0])
    sources = {s['passageId']: s for s in library['sources']}
    frequency = {s['passageId']: s for s in monthly['passages']}
    linked = {e.get('zyzPassageId'): key for key, e in manifest.items() if e.get('zyzPassageId')}
    title_matches = {}
    for key, entry in manifest.items():
        english = re.split(r'[\u3400-\u9fff]', entry['title'])[0]
        title_matches.setdefault(canonical(english), []).append(key)
    include_new = getattr(args, 'include_new', False)
    translations = unpack_translations(args.html) if include_new else {}
    explanation_manifest_parsed = read_object(EXPLANATIONS / 'manifest.js', 'global.__READING_EXPLANATION_MANIFEST__ =') if include_new else None
    explanation_manifest = copy.deepcopy(explanation_manifest_parsed[0]) if include_new else {}
    report = {'sourceSha256': file_sha, 'month': monthly['month'], 'sourcePassages': len(sources), 'existingPassages': len(manifest), 'applied': args.apply, 'matches': [], 'unmatchedSource': [], 'unmatchedExisting': [], 'contentReviewRequired': []}
    writes = []
    new_assets = []
    used = set()
    for passage_id, source in sources.items():
        key = linked.get(passage_id)
        method = 'passageId'
        if not key:
            candidates = title_matches.get(canonical(source['title']), [])
            key = candidates[0] if len(candidates) == 1 else None
            method = 'normalized-title'
        if not key and source['title'] in ALIASES:
            key = ALIASES[source['title']]
            method = 'reviewed-title-and-paragraph'
        if not key and include_new and passage_id in NEW_SOURCE_EXAM_IDS:
            entry, exam, explanation = new_exam_assets(source, frequency[passage_id], monthly['month'], file_sha, args.html.name, translations[passage_id])
            key = entry['examId']
            if key in manifest or (EXAMS / (key + '.js')).exists() or (EXPLANATIONS / (key + '.js')).exists() or key in explanation_manifest:
                raise ValueError('new_exam_identity_collision:' + key)
            manifest[key] = entry
            explanation_manifest[key] = {'examId': key, 'dataKey': key, 'script': '../reading-explanations/' + key + '.js', 'title': entry['title'], 'sourceDoc': args.html.name, 'matchedTitle': source['title']}
            new_assets.append((key, exam, explanation))
            used.add(key)
            report['matches'].append({'examId': key, 'passageId': passage_id, 'title': source['title'], 'matchMethod': 'new-authorized-source', 'created': True, 'frequencyBefore': None, 'frequencyAfter': entry['frequency'], 'passageChanged': True, 'changedGroups': [{'taskId': g['sourceTaskId'], 'questionIds': g['questionIds']} for g in exam['questionGroups']], 'answerChanges': [], 'contentStatus': 'aligned', 'hasPdf': False, 'questionCount': len(exam['answerKey']), 'translationUnits': len(translations[passage_id]['units']), 'passageNoteCount': len(explanation['passageNotes']), 'explanationItems': sum(len(s['items']) for s in explanation['questionExplanations'])})
            continue
        if not key:
            report['unmatchedSource'].append({'passageId': passage_id, 'title': source['title']})
            continue
        if key in used:
            raise ValueError('duplicate_exam_match:' + key)
        used.add(key)
        entry = manifest[key]
        exam_path = EXAMS / entry['script']
        parsed = read_object(exam_path, '.register(')
        old = parsed[0]
        new = copy.deepcopy(old)
        passage_html = '\n'.join(b.get('html', '') for b in old['passage']['blocks'])
        source_blocks = source['part']['passage']['blocks']
        if method == 'reviewed-title-and-paragraph' and canonical(source_blocks[0].get('text', '')[:180]) not in canonical(passage_html):
            raise ValueError('alias_paragraph_mismatch:' + key)
        row = {'examId': key, 'passageId': passage_id, 'title': source['title'], 'matchMethod': method, 'frequencyBefore': entry.get('frequency'), 'frequencyAfter': FREQUENCIES[frequency[passage_id]['frequency']], 'changedGroups': [], 'passageChanged': False, 'answerChanges': []}
        entry.update(frequency=row['frequencyAfter'], frequencyMonth=monthly['month'], zyzPassageId=passage_id)
        new['meta'].update(frequency=frequency[passage_id]['frequency'], frequencyMonth=monthly['month'])
        qmap, display = slot_mapping(source, old)
        try:
            answers = source_answers(source, qmap)
            for task in source['part']['tasks']:
                if task['interactionVariant'] == 'text_entry':
                    for slot_id in task['responseSlotIds']:
                        q = qmap[slot_id]
                        answers[q] = preserve_equivalent_answer(old['answerKey'].get(q), answers[q], task)
            groups = []
            old_groups = old['questionGroups']
            global_html = ' '.join(str(v) for group in old_groups for k, v in group.items() if k.endswith('Html'))
            globally_unchanged = all(contains_text(text, global_html) for task in source['part']['tasks'] for text in content_texts(task['content']))
            for task in source['part']['tasks']:
                qids = list(dict.fromkeys(qmap[s] for s in task['responseSlotIds']))
                candidate = next((g for g in old_groups if g['questionIds'] == qids), None)
                if candidate and changed_word_limit(task, ' '.join(str(v) for k, v in candidate.items() if k.endswith('Html'))):
                    globally_unchanged = False
            compatible_answers = {}
            for task in source['part']['tasks']:
                for slot_id in task['responseSlotIds']:
                    q = qmap[slot_id]
                    compatible_answers[q] = preserve_equivalent_answer(old['answerKey'].get(q), answers[q], task)
            globally_unchanged = globally_unchanged and compatible_answers == old['answerKey']
            for index, task in enumerate(source['part']['tasks']):
                if globally_unchanged:
                    continue
                qids = list(dict.fromkeys(qmap[s] for s in task['responseSlotIds']))
                candidate = next((g for g in old_groups if g['questionIds'] == qids), None)
                old_html = ' '.join(str(v) for k, v in candidate.items() if k.endswith('Html')) if candidate else ''
                missing = [t for t in content_texts(task['content']) if not contains_text(t, old_html)] if candidate else list(content_texts(task['content']))
                retained_answers = {q: preserve_equivalent_answer(old['answerKey'].get(q), answers[q], task) for q in qids}
                answer_changed = any(old['answerKey'].get(q) != retained_answers[q] for q in qids)
                rule_changed = changed_word_limit(task, old_html)
                if candidate and not missing and not answer_changed and not rule_changed:
                    group = copy.deepcopy(candidate)
                    answers.update(retained_answers)
                else:
                    markup = render_task(task, {s['responseSlotId']: s for s in source['responseSlots']}, qmap, display)
                    kind = {'multiple_choice': 'multi_choice' if task['interactionVariant'] == 'choice_set' else 'single_choice', 'matching_headings': 'matching', 'matching_information': 'matching', 'matching_features': 'matching', 'matching_sentence_endings': 'matching', 'note_completion': 'summary_completion', 'flowchart_completion': 'summary_completion'}.get(task['questionType'], task['questionType'])
                    group = {'groupId': candidate['groupId'] if candidate else f'group-{index + 1}', 'kind': kind, 'questionIds': qids, 'bodyHtml': markup, 'allowOptionReuse': task.get('rules', {}).get('optionReuse') in {'allowed', 'reusable', 'allow'}}
                    row['changedGroups'].append({'taskId': task['taskId'], 'questionIds': qids, 'missingContent': missing, 'answerChanged': answer_changed, 'wordLimitChanged': rule_changed})
                groups.append(group)
            if globally_unchanged:
                groups = copy.deepcopy(old_groups)
                answers = compatible_answers
            missing_blocks = [b for b in source_blocks if b.get('text') and not contains_text(b['text'], passage_html)]
            body_changed = bool(missing_blocks)
            if source['part']['passage'].get('lead') and not contains_text(source['part']['passage']['lead'], passage_html):
                missing_blocks.append({'type': 'lead'})
            if missing_blocks:
                # If passage markup is replaced, rebuild attached heading controls
                # as ordinary supported selects in the corresponding question group.
                for task in source['part']['tasks']:
                    if task['questionType'] == 'matching_headings':
                        qids = list(dict.fromkeys(qmap[s] for s in task['responseSlotIds']))
                        target_group = next(g for g in groups if g['questionIds'] == qids)
                        target_group['bodyHtml'] = render_task(task, {s['responseSlotId']: s for s in source['responseSlots']}, qmap, display)
                markup = render_passage(source)
                new['passage']['blocks'] = [{'blockId': 'passage-main', 'kind': 'html', 'html': markup}]
                row['passageChanged'] = True
            new['questionGroups'] = groups
            new['questionOrder'] = list(dict.fromkeys(qmap.values()))
            # Existing numbers remain valid for preserved markup. Updated markup
            # always uses the source display numbers; refresh all groups if they differ.
            old_display = old.get('questionDisplayMap', {})
            if any(str(old_display.get(q, '')) != str(display[q]) for q in display):
                for index, task in enumerate(source['part']['tasks']):
                    groups[index]['bodyHtml'] = render_task(task, {s['responseSlotId']: s for s in source['responseSlots']}, qmap, display)
            new['questionDisplayMap'] = display
            row['answerChanges'] = [{'questionId': q, 'before': old['answerKey'].get(q), 'after': a} for q, a in answers.items() if old['answerKey'].get(q) != a]
            new['answerKey'] = answers
            type_names = {'matching_headings': 'heading-matching', 'flowchart_completion': 'flow-chart'}
            details = {}
            for task in source['part']['tasks']:
                name = type_names.get(task['questionType'], task['questionType'].replace('_', '-'))
                variants = details.setdefault(name, [])
                if task['interactionVariant'] not in variants:
                    variants.append(task['interactionVariant'])
            entry['questionTypes'] = list(details)
            entry['questionTypeDetails'] = details
            new.setdefault('sourceRefs', {})['passageRelease'] = {'passageId': passage_id, 'month': monthly['month'], 'htmlSha256': file_sha, 'source': source['source'], 'semanticSha256': digest({'part': source['part'], 'scores': source['scoreSlots']})}
            explanation_path = EXPLANATIONS / (key + '.js')
            if row['changedGroups'] or row['passageChanged'] or row['answerChanges']:
                explanation_parsed = read_object(explanation_path, '.register(')
                changed_questions = {q for g in row['changedGroups'] for q in g['questionIds']} | {a['questionId'] for a in row['answerChanges']}
                updated_explanation = explanation_from_source(explanation_parsed[0], source, qmap, display, answers, changed_questions, body_changed)
                writes.append((explanation_path, explanation_parsed, updated_explanation))
            row['contentStatus'] = 'aligned'
        except (ValueError, KeyError, StopIteration) as exc:
            new = copy.deepcopy(old)
            new['meta'].update(frequency=frequency[passage_id]['frequency'], frequencyMonth=monthly['month'])
            row['contentStatus'] = 'review-required'
            row['reason'] = str(exc)
            report['contentReviewRequired'].append({'examId': key, 'reason': str(exc)})
        writes.append((exam_path, parsed, new))
        report['matches'].append(row)
    report['unmatchedExisting'] = [{'examId': k, 'title': e['title']} for k, e in manifest.items() if k not in used]
    report['summary'] = {'matched': len(used), 'created': len(new_assets), 'totalPassages': len(manifest), 'frequencyChanged': sum(not r.get('created') and r['frequencyBefore'] != r['frequencyAfter'] for r in report['matches']), 'contentUpdated': sum(r['contentStatus'] == 'aligned' and bool(r['changedGroups'] or r['passageChanged'] or r['answerChanges']) for r in report['matches']), 'reviewRequired': len(report['contentReviewRequired']), 'unmatchedSource': len(report['unmatchedSource']), 'unmatchedExisting': len(report['unmatchedExisting'])}
    if args.apply:
        for path, parsed, value in writes:
            write_object(path, parsed, value)
        write_object(EXAMS / 'manifest.js', manifest_parsed, manifest)
        if new_assets:
            for key, exam, explanation in new_assets:
                write_registered_payload(EXAMS / (key + '.js'), '__READING_EXAM_DATA__', exam)
                write_registered_payload(EXPLANATIONS / (key + '.js'), '__READING_EXPLANATION_DATA__', explanation)
            write_object(EXPLANATIONS / 'manifest.js', explanation_manifest_parsed, explanation_manifest)
    args.report.parent.mkdir(parents=True, exist_ok=True)
    args.report.write_text(json.dumps(report, ensure_ascii=False, indent=2) + '\n', encoding='utf-8')
    print(json.dumps(report['summary']))


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('html', type=Path)
    parser.add_argument('--apply', action='store_true')
    parser.add_argument('--include-new', action='store_true', help='Import the six authorized no-PDF passages and their complete translated explanations.')
    parser.add_argument('--report', type=Path, required=True)
    sync(parser.parse_args())
