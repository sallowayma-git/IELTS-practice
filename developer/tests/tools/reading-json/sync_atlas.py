"""Sync the authoritative Atlas bank and rebuild the EVO reading pack."""

import argparse
import json
from pathlib import Path
import re
import subprocess

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[3]
OUTPUT = ROOT / "assets/generated"
PACK = ROOT / "assets/resource-pack/reading"
EXAMS = "reading-exams"
REVIEWS = "reading-explanations"
MARKERS = {
    EXAMS: "const manifest = ",
    REVIEWS: "global.__READING_EXPLANATION_MANIFEST__ = ",
}


def read(path):
    return path.read_text(encoding="utf-8-sig")


def manifest(root, kind):
    raw = read(root / kind / "manifest.js")
    start = raw.index(MARKERS[kind]) + len(MARKERS[kind])
    records, end = json.JSONDecoder().raw_decode(raw, start)
    return raw[:start], records, raw[end:]


def registration(path):
    source = read(path)
    start = source.index("{", source.index(".register("))
    record, end = json.JSONDecoder().raw_decode(source, start)
    if record["examId"] != path.stem:
        raise ValueError(f"Unexpected ID in {path}")
    return source[:start], record, source[end:]


def sync(source):
    if source.resolve() == OUTPUT.resolve():
        raise ValueError("Select the source Atlas checkout")
    changes = {}
    exams = {}
    for kind in (EXAMS, REVIEWS):
        prefix, records, suffix = manifest(source, kind)
        _, existing, _ = manifest(OUTPUT, kind)
        for key, entry in records.items():
            if (
                not re.fullmatch(r"p[123]-[a-z]+-[0-9]+", key)
                or entry["dataKey"] != key
            ):
                raise ValueError(f"Unsupported Atlas registration: {key}")
            name = key + ".js"
            _, record, _ = registration(source / kind / name)
            if kind == EXAMS:
                ids = [
                    qid
                    for group in record["questionGroups"]
                    for qid in group["questionIds"]
                ]
                if sorted(ids) != sorted(record["answerKey"]) or sorted(ids) != sorted(
                    record["questionOrder"]
                ):
                    raise ValueError(f"Question IDs do not match answers: {key}")
                exams[key] = record
            changes[OUTPUT / kind / name] = re.sub(
                r"[ \t]+$", "", read(source / kind / name), flags=re.MULTILINE
            )
        # Never silently drop a future EVO-only source or replace an unrelated ID.
        for key in existing.keys() - records.keys():
            if key != "p2-medium-258":
                raise ValueError(f"Unexpected EVO-only entry: {key}")
            records[key] = existing[key]
        changes[OUTPUT / kind / "manifest.js"] = (
            prefix + json.dumps(records, ensure_ascii=False, indent=2) + suffix
        )

    for path, data in changes.items():
        if not path.exists() or read(path) != data:
            path.write_text(data, encoding="utf-8", newline="\n")
    for media in (source / EXAMS / "media").iterdir():
        if media.is_file():
            target = OUTPUT / EXAMS / "media" / media.name
            if not target.exists() or target.read_bytes() != media.read_bytes():
                target.write_bytes(media.read_bytes())
    subprocess.run(
        [
            "node",
            HERE / "export_generated_reading_dataset.node.js",
            "--output-dir",
            PACK,
        ],
        check=True,
    )
    print(f"Synced {len(exams)} Atlas exams and kept the EVO-only material.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("atlas", type=Path, help="Path to the IELTS Atlas checkout")
    parser.add_argument(
        "--pack-only", action="store_true", help="Defer language-note compilation"
    )
    args = parser.parse_args()
    sync(args.atlas / "assets/generated")
    if not args.pack_only:
        import sys

        subprocess.run(
            [sys.executable, HERE.parent / "reading-recall/build_language.py"],
            check=True,
        )
