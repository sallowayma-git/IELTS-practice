"""Independent verification of persisted vocabulary and paragraph snapshots."""
import datetime
import json
import re
import unicodedata
import uuid


def word(value):
    return unicodedata.normalize("NFC", value).strip().lower()


def meaning(value):
    # Unicode White_Space, matching the JVM UNICODE_CHARACTER_CLASS definition.
    return re.sub(r"[\t\n\v\f\r \u0085\u00a0\u1680\u2000-\u200a\u2028\u2029\u202f\u205f\u3000]+", " ", unicodedata.normalize("NFC", value)).strip()


def identity(term, definition):
    return json.dumps([word(term), meaning(definition)], ensure_ascii=False, separators=(",", ":"))


def validate_vocabulary(rows):
    ids, identities = set(), set()
    for row in rows:
        value = json.loads(row["entryJson"])
        if set(value) != {"id", "word", "meaning", "note", "dictionary", "contexts", "createdAt", "updatedAt", "revision"}:
            raise ValueError("Unexpected vocabulary fields")
        if any(not isinstance(value[key], str) for key in ("id", "word", "meaning", "note", "createdAt", "updatedAt")):
            raise ValueError("Invalid vocabulary text")
        if str(uuid.UUID(value["id"])) != value["id"] or not word(value["word"]) or not meaning(value["meaning"]):
            raise ValueError("Invalid vocabulary identity or definition")
        key = identity(value["word"], value["meaning"])
        if value["id"] in ids or key in identities:
            raise ValueError("Duplicate vocabulary entry")
        ids.add(value["id"]); identities.add(key)
        if type(value["revision"]) is not int or value["revision"] < 0:
            raise ValueError("Invalid vocabulary revision")
        if any(row[key] != value[key] for key in ("id", "createdAt", "updatedAt", "revision")) or row["identity"] != key:
            raise ValueError("Vocabulary columns differ from frozen JSON")
        dates = [datetime.datetime.fromisoformat(value[k].replace("Z", "+00:00")) for k in ("createdAt", "updatedAt")]
        if any(d.tzinfo is None for d in dates) or dates[1] < dates[0]:
            raise ValueError("Invalid vocabulary timestamps")
        dictionary = value["dictionary"]
        if dictionary is not None:
            if (dictionary["key"] != word(dictionary["word"]) or dictionary["key"] != word(value["word"]) or
                    not (dictionary["translation"].strip() or dictionary["definition"].strip()) or
                    not re.fullmatch("[0-9a-f]{40}", dictionary["sourceCommit"]) or
                    not re.fullmatch("[0-9a-f]{64}", dictionary["sourceSha256"])):
                raise ValueError("Invalid dictionary source snapshot")
        contexts, blocks = set(), {}
        for context in value["contexts"]:
            key = (context["versionId"], context["blockIndex"], context["start"], context["end"])
            if key in contexts:
                raise ValueError("Duplicate vocabulary context")
            contexts.add(key)
            if (not context["assetId"].strip() or not context["title"].strip() or context["schemaVersion"] != 1 or
                    not re.fullmatch("[0-9a-f]{64}", context["versionId"]) or
                    not re.fullmatch("[0-9a-f]{64}", context["source"]["sha256"]) or
                    not context["source"]["commit"].strip() or not context["source"]["path"].strip()):
                raise ValueError("Invalid vocabulary source identity")
            raw = context["text"].encode("utf-16-le")
            start, end = context["start"], context["end"]
            if any(type(context[k]) is not int for k in ("start", "end", "blockIndex")) or context["blockIndex"] < 0 or not 0 <= start < end <= len(raw) // 2:
                raise ValueError("Invalid context range")
            if not context["quote"].strip() or raw[start * 2:end * 2].decode("utf-16-le") != context["quote"]:
                raise ValueError("Context quote differs from its original paragraph")
            block = (context["assetId"], context["title"], context["source"], context["text"])
            previous = blocks.setdefault(key[:2], block)
            if previous != block:
                raise ValueError("Conflicting frozen paragraph snapshots")
    return {"entries": len(ids)}
