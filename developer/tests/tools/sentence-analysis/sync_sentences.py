"""Prepare a fresh run_luna_batch.py input directory, then merge its new/ output."""

import argparse
import hashlib
import json
from pathlib import Path

from export_sentences import PAYLOADS, ROOT, export_exam
from import_analyses import encode

OUTPUT = ROOT / "assets/generated/sentence-analysis"


def load(path):
    return json.loads(path.read_text(encoding="utf-8")) if path.exists() else []


def reconcile(path, fresh):
    old = load(OUTPUT / path.name)
    known = {row["text"]: row for row in old}
    generated = {row["sentenceId"]: row for row in fresh}
    merged, missing = [], []
    for source in export_exam(load(path)):
        sid, text = source["sentenceId"], source["text"]
        row = known.get(text) or generated.get(sid)
        if row is None:
            missing.append(source)
            continue
        if row["text"] != text:
            raise ValueError(f"Stale sentence: {sid}")
        if (
            "analysis" in row
            and row["analysis"]["textHash"] != hashlib.sha256(text.encode()).hexdigest()
        ):
            raise ValueError(f"Analysis hash mismatch: {sid}")
        merged.append({**row, "sentenceId": sid})
    return merged, missing, old


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("action", choices=["prepare", "merge", "check"])
    cli.add_argument(
        "work", type=Path, help="Batch directory containing input/ and new/"
    )
    args = cli.parse_args()
    inputs = args.work / "input"
    if args.action == "prepare":
        inputs.mkdir(parents=True, exist_ok=False)
    pending = {}
    total = analysed = missing_count = 0
    for path in sorted(PAYLOADS.glob("*.json")):
        fresh = load(args.work / "new" / path.name) if args.action == "merge" else []
        merged, missing, old = reconcile(path, fresh)
        total += len(merged) + len(missing)
        analysed += sum("analysis" in row for row in merged)
        missing_count += len(missing)
        if missing and args.action == "prepare":
            target = inputs / path.with_suffix(".jsonl").name
            target.write_text(
                "".join(encode(row) + "\n" for row in missing),
                encoding="utf-8",
                newline="\n",
            )
        if merged != old:
            pending[OUTPUT / path.name] = merged
    print(
        f"{total} sentences, {analysed} analyses, {missing_count} missing, {len(pending)} changed files"
    )
    if (
        not total
        or (args.action != "prepare" and missing_count)
        or (args.action == "check" and pending)
    ):
        raise SystemExit(1)
    if args.action == "merge":
        for path, rows in pending.items():
            stage = path.with_suffix(".json.tmp")
            stage.write_text(encode(rows), encoding="utf-8")
            stage.replace(path)


if __name__ == "__main__":
    main()
