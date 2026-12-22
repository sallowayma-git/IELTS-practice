#!/usr/bin/env python3
"""Copy this checkout's reading bank into another Atlas product checkout.

Everything is validated before the first write. Reader pages and bundles belong
to each product, so they are not copied: rebuild bundles in the target after it.
IELTS-EVO uses its own sync_atlas.py because it ships a converted JSON pack.
"""
from __future__ import annotations

import argparse
import shutil
from pathlib import Path

from sync_passage_release import ROOT, read_object

GENERATED = Path('assets/generated')
EXAMS = GENERATED / 'reading-exams'
EXPLANATIONS = GENERATED / 'reading-explanations'
MARKERS = {
    EXAMS: 'const manifest =',
    EXPLANATIONS: 'global.__READING_EXPLANATION_MANIFEST__ =',
}


def manifest(root, kind):
    return read_object(root / kind / 'manifest.js', MARKERS[kind])[0]


def check_payload(path, kind):
    payload = read_object(path, '.register(')[0]
    if payload['examId'] != path.stem:
        raise ValueError(f'unexpected examId in {path}')
    if kind != EXAMS:
        return
    grouped = sorted(q for group in payload['questionGroups'] for q in group['questionIds'])
    if grouped != sorted(payload['answerKey']) or grouped != sorted(payload['questionOrder']):
        raise ValueError(f'question IDs do not match answers: {path.stem}')


def plan(source, target):
    """Return the relative paths to copy, or raise without touching the target."""
    files = []
    for kind in MARKERS:
        records = manifest(source, kind)
        # Practice history points at released IDs, so a sync may never drop one.
        dropped = manifest(target, kind).keys() - records.keys()
        if dropped:
            raise ValueError(f'{kind.name} would drop released exams: {sorted(dropped)}')
        for key in records:
            check_payload(source / kind / f'{key}.js', kind)
            files.append(kind / f'{key}.js')
        files.append(kind / 'manifest.js')
    media = source / EXAMS / 'media'
    files.extend(p.relative_to(source) for p in media.rglob('*') if p.is_file())
    return files


def sync(source, target):
    if source.resolve() == target.resolve():
        raise ValueError('select another product checkout as the target')
    files = plan(source, target)
    for name in files:
        (target / name).parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(source / name, target / name)
    print(f'Synced {len(files)} reading files.')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('target', type=Path, help='root of the target product checkout')
    sync(ROOT, parser.parse_args().target)
