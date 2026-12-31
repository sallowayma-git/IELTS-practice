"""Independent validation and aggregation of raw Room statistics evidence."""
from datetime import datetime, timedelta
from zoneinfo import ZoneInfo
from uuid import UUID
import json
import math

from vocabulary_contract import word as normalize_word


def instant(value):
    result = datetime.fromisoformat(value.replace("Z", "+00:00"))
    if result.tzinfo is None:
        raise ValueError("Statistics timestamps require an offset")
    return result


def validate_study(data):
    entries = {row["id"] for row in data.get("vocabulary", [])}
    ids = set()
    for row in data.get("vocabularyStudy", []):
        if set(row) != {"id", "kind", "entryId", "lookupKey", "startedAt", "updatedAt", "durationMs", "revision"}:
            raise ValueError("Unexpected vocabulary timing columns")
        if str(UUID(row["id"])) != row["id"] or row["id"] in ids:
            raise ValueError("Invalid or duplicate viewing identity")
        ids.add(row["id"])
        if any(type(row[key]) is not int or row[key] < 0 for key in ("durationMs", "revision")):
            raise ValueError("Invalid viewing duration or revision")
        if instant(row["updatedAt"]) < instant(row["startedAt"]):
            raise ValueError("Invalid viewing chronology")
        if row["kind"] == "lookup":
            if row["entryId"] is not None or not row["lookupKey"] or normalize_word(row["lookupKey"]) != row["lookupKey"]:
                raise ValueError("Invalid lookup identity")
        elif row["kind"] == "saved":
            if row["lookupKey"] is not None or row["entryId"] not in entries:
                raise ValueError("Missing saved viewing source")
        else:
            raise ValueError("Unknown viewing source")


def aggregate(data, at, zone="UTC", days=None):
    """Use saved columns, never rescore historical answers or average percentages."""
    validate_study(data)
    today = instant(at).astimezone(ZoneInfo(zone)).date()
    first = today - timedelta(days=days - 1) if days else None
    def selected(value):
        date = instant(value).astimezone(ZoneInfo(zone)).date()
        return first is None or first <= date <= today
    def practice(categories):
        rows = [row for category in categories for row in data.get(category, []) if selected(row["submittedAt"])]
        for row in rows:
            if not (math.isfinite(row["correct"]) and math.isfinite(row["total"]) and 0 <= row["correct"] <= row["total"] and row["durationMs"] >= 0):
                raise ValueError("Invalid saved score")
        return dict(count=len(rows), durationMs=sum(row["durationMs"] for row in rows), correct=sum(row["correct"] for row in rows), total=sum(row["total"] for row in rows))
    def pending(categories):
        rows = [json.loads(row["draftJson"]) for category in categories for row in data.get(category, [])]
        return dict(count=len(rows), durationMs=sum(row.get("practice", row).get("durationMs", 0) for row in rows))
    views = [row for row in data.get("vocabularyStudy", []) if selected(row["updatedAt"])]
    return dict(reading=practice(("attempts", "setAttempts")), review=practice(("reviewAttempts",)), dictation=practice(("dictationAttempts",)),
                vocabularyCount=sum(selected(row["createdAt"]) for row in data.get("vocabulary", [])),
                vocabularyViews=len(views), vocabularyDurationMs=sum(row["durationMs"] for row in views),
                unfinishedReading=pending(("drafts", "setDrafts")), unfinishedReview=pending(("reviewDrafts",)), unfinishedDictation=pending(("dictationDrafts",)))
