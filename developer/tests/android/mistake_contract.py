"""Independent checks for frozen mistake sources and deterministic legacy backfill.

The verifier reads the original stored grading decisions. It never regrades or
rewrites original answers, content, or score JSON.
"""
import json

MISTAKE_TABLE_CATEGORIES = {"mistake_sources": "mistakeSources", "mistakes": "mistakes",
                            "review_drafts": "reviewDrafts", "review_attempts": "reviewAttempts"}


def identity(*parts):
    return json.dumps(list(parts), ensure_ascii=False, separators=(",", ":"))


def collected(kind, raw):
    attempt = json.loads(raw)
    key = identity(kind, attempt["id"])
    if kind == "passage":
        title = attempt["asset"]["title"]
        passages = [(attempt["asset"], attempt["score"])]
    elif kind == "set":
        title = attempt["snapshot"]["definition"]["title"]
        passages = [(asset, attempt["scores"][asset["id"]]) for asset in attempt["snapshot"]["assets"]]
    else:
        raise ValueError("Unknown mistake source kind")
    source = {"id": key, "kind": kind, "attemptId": attempt["id"], "title": title,
              "submittedAt": attempt["submittedAt"], "attemptJson": raw}
    entries = {}
    for asset, score in passages:
        question_ids = [q["id"] for group in asset["groups"] for q in group["questions"]]
        if [c["questionId"] for c in score["comparisons"]] != question_ids:
            raise ValueError("Incomplete original grading snapshot")
        wrong = {c["questionId"] for c in score["comparisons"] if c["isCorrect"] is False}
        for group in asset["groups"]:
            wrong_ids = [q["id"] for q in group["questions"] if q["id"] in wrong]
            units = [("group", group["id"], wrong_ids)] if group.get("sharedSelection", False) else [
                ("question", q, [q]) for q in wrong_ids]
            for unit_kind, unit_id, ids in units:
                if ids:
                    entry_id = identity(key, asset["id"], unit_kind, unit_id)
                    entries[entry_id] = {"id": entry_id, "sourceId": key, "assetId": asset["id"],
                                         "unitKind": unit_kind, "unitId": unit_id, "wrongQuestionIds": ids}
    return source, entries


def rows(snapshot, table):
    value = snapshot["tables"].get(table, {"columns": [], "rows": []})
    return [dict(zip(value["columns"], row)) for row in value["rows"]]


def validate_backfill(snapshot):
    sources, entries = {}, {}
    for table, kind in (("attempts", "passage"), ("set_attempts", "set")):
        for row in rows(snapshot, table):
            source, generated = collected(kind, row["attemptJson"])
            if generated:
                sources[source["id"]] = source
                entries.update(generated)
    actual_sources = {r["id"]: json.loads(r["snapshotJson"]) for r in rows(snapshot, "mistake_sources")}
    actual_entries = {r["id"]: json.loads(r["entryJson"]) for r in rows(snapshot, "mistakes")}
    if sources != actual_sources or entries != actual_entries:
        raise ValueError("Migrated mistakes differ from the original stored grading snapshots")
    if any(r["sourceId"] != entries[r["id"]]["sourceId"] for r in rows(snapshot, "mistakes")):
        raise ValueError("Migrated source relation differs")
    if rows(snapshot, "review_drafts") or rows(snapshot, "review_attempts"):
        raise ValueError("Legacy backfill must not invent review progress")
    return {"sources": len(sources), "mistakes": len(entries)}


def validate_mistakes(data):
    sources, expected, entries = {}, {}, {}
    for row in data["mistakeSources"]:
        value = json.loads(row["snapshotJson"])
        source, generated = collected(value["kind"], value["attemptJson"])
        if row["id"] != source["id"] or value != source:
            raise ValueError("Invalid frozen mistake source")
        sources[row["id"]] = source
        expected.update(generated)
    for row in data["mistakes"]:
        entry = json.loads(row["entryJson"])
        if entry != expected.get(row["id"]) or row["sourceId"] != entry["sourceId"]:
            raise ValueError("Invalid mistake identity or original wrong-question subset")
        entries[row["id"]] = entry
    if set(sources) != {e["sourceId"] for e in entries.values()}:
        raise ValueError("Unused or missing independent source")
    draft_ids, sequences = set(), {}
    result_ids = {r["id"] for r in data["reviewAttempts"]}

    def draft(value, entry_id):
        if (entry_id not in entries or value["mistakeId"] != entry_id or value["id"] != value["practice"]["id"] or
                value["practice"]["assetId"] != entries[entry_id]["assetId"] or value["practice"]["durationMs"] < 0):
            raise ValueError("Invalid review draft relation")

    for row in data["reviewDrafts"]:
        value = json.loads(row["draftJson"])
        draft(value, row["mistakeId"])
        if (row["draftId"] != value["id"] or row["revision"] != value["practice"]["revision"] or
                row["draftId"] in draft_ids | result_ids):
            raise ValueError("Duplicate or completed review draft")
        draft_ids.add(row["draftId"])
    for row in data["reviewAttempts"]:
        value = json.loads(row["attemptJson"])
        draft(value["draft"], row["mistakeId"])
        if (any(row[k] != value[k] for k in ("id", "mistakeId", "sequence", "submittedAt")) or
                row["id"] != value["draft"]["id"] or row["durationMs"] != value["draft"]["practice"]["durationMs"] or
                any(row[k] != value["score"][k] for k in ("correct", "total"))):
            raise ValueError("Review result columns disagree with its snapshot")
        sequences.setdefault(row["mistakeId"], []).append(row["sequence"])
    if any(sorted(values) != list(range(1, len(values) + 1)) for values in sequences.values()):
        raise ValueError("Review sequence must be contiguous and unique within an entry")
