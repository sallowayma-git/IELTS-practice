"""Independent policy-1 scoring and frozen dictation snapshot validation."""
import json
import re
import unicodedata
from datetime import datetime
from uuid import UUID

from vocabulary_contract import validate_vocabulary

WHITE_SPACE = re.compile(r"[\u0009-\u000d\u0020\u0085\u00a0\u1680\u2000-\u200a\u2028\u2029\u202f\u205f\u3000]+")


def normalize(value):
    if not isinstance(value, str):
        raise ValueError("Dictation text must be a string")
    return WHITE_SPACE.sub(" ", unicodedata.normalize("NFC", value).lower()).strip(" ")


def score(word, answer):
    return bool(normalize(answer)) and normalize(word) == normalize(answer)


def require(value, message):
    if not value:
        raise ValueError(message)


def instant(value):
    result = datetime.fromisoformat(value.replace("Z", "+00:00"))
    require(result.tzinfo is not None, "Dictation time requires a timezone")
    return result


def voice(value):
    require(isinstance(value, dict) and all(isinstance(value.get(key), str) and value[key].strip()
            for key in ("engine", "engineLabel", "engineVersion", "name", "locale")), "Invalid voice provenance")
    require(value["locale"].split("-")[0] in ("en", "eng"), "Voice is not English")


def draft(value, completed=False):
    require(str(UUID(value["id"])) == value["id"], "Invalid dictation identity")
    require(value.get("policyVersion", 1) == 1, "Unknown comparison policy")
    require(type(value.get("revision", 0)) is int and value.get("revision", 0) >= 0, "Invalid revision")
    require(type(value.get("durationMs", 0)) is int and value.get("durationMs", 0) >= 0, "Invalid duration")
    created, updated = instant(value["createdAt"]), instant(value["updatedAt"])
    require(created <= updated, "Invalid dictation chronology")
    voice(value["voice"])
    items, progress, index = value["items"], value["progress"], value.get("index", 0)
    require(isinstance(items, list) and items and len(items) == len(progress) and type(index) is int and 0 <= index < len(items), "Invalid question order")
    keys, sources, answered = set(), set(), 0
    for position, (item, state) in enumerate(zip(items, progress)):
        require(item["key"] not in keys and bool(item["key"]), "Duplicate or blank question")
        keys.add(item["key"])
        require(bool(item["entries"]), "Missing frozen vocabulary")
        rows = []
        for entry in item["entries"]:
            require(entry["id"] not in sources and normalize(entry["word"]) == item["key"], "Invalid source grouping")
            sources.add(entry["id"])
            from vocabulary_contract import identity
            rows.append(dict(id=entry["id"], identity=identity(entry["word"], entry["meaning"]),
                createdAt=entry["createdAt"], updatedAt=entry["updatedAt"], revision=entry.get("revision", 0),
                entryJson=json.dumps(entry, ensure_ascii=False)))
        validate_vocabulary(rows)
        require(len(item["entries"][0]["word"].encode("utf-16-le")) // 2 <= 4000, "Word exceeds platform speech limit")
        plays, actual, answer = state.get("plays", 0), state.get("voice"), state.get("answer")
        require(type(plays) is int and plays >= 0 and (plays == 0) == (actual is None), "Invalid playback proof")
        if actual is not None:
            voice(actual)
        require(isinstance(state.get("input", ""), str), "Invalid input")
        if position < index:
            require(answer is not None, "Skipped unanswered word")
        if position > index:
            require(state.get("input", "") == "" and plays == 0 and actual is None and answer is None, "Future word was changed")
        if answer is not None:
            answered += 1
            require(plays > 0 and answer["input"] == state.get("input", ""), "Answer lacks playback or frozen input")
            require(type(answer["unknown"]) is bool and type(answer["correct"]) is bool, "Invalid answer flags")
            require(answer["correct"] == (not answer["unknown"] and score(item["entries"][0]["word"], answer["input"])), "Score differs from policy 1")
            require(created <= instant(answer["submittedAt"]) <= updated, "Invalid submission time")
    require((answered == len(items)) == completed and (not completed or index == len(items) - 1), "Invalid completion phase")
    return sum(state.get("answer", {}).get("correct", False) if state.get("answer") else 0 for state in progress)


def validate_dictation(data):
    identities = set()
    for row in data.get("dictationDrafts", []):
        require(row["id"] not in identities, "Duplicate round identity")
        identities.add(row["id"])
        value = json.loads(row["draftJson"]); draft(value)
        require(row["id"] == value["id"] and row["revision"] == value.get("revision", 0) and row["updatedAt"] == value["updatedAt"], "Draft column mismatch")
    for row in data.get("dictationAttempts", []):
        require(row["id"] not in identities, "Draft and attempt identities overlap")
        identities.add(row["id"])
        value = json.loads(row["attemptJson"]); result = value["draft"]
        correct = draft(result, completed=True)
        require(row["id"] == value["id"] == result["id"], "Attempt identity mismatch")
        require(row["submittedAt"] == value["submittedAt"] == result["updatedAt"] == result["progress"][-1]["answer"]["submittedAt"], "Attempt timestamp mismatch")
        require(row["correct"] == correct and row["total"] == len(result["items"]) and row["durationMs"] == result.get("durationMs", 0), "Attempt score or duration mismatch")
