"""Validate the v1 Writing feedback assets and frontend issue labels."""

import argparse
from collections import Counter
import json
from pathlib import Path
import re
import sys

FUNCTIONS = frozenset("""
trend_up trend_down stability fluctuation peak_trough proportion comparison
ranking approximation time_span overview_openers process_sequence map_change
""".split())
CHART_TYPES = frozenset("line bar pie table mixed process map".split())
CATEGORIES = frozenset("education society technology environment economy government culture".split())
KEY = re.compile(r"[a-z][a-z0-9]*(?:_[a-z0-9]+)*")
WORD = re.compile(r"[a-z]+(?:'[a-z]+)?")
FUNCTION_WORDS = frozenset("""
a an and as at be by for from in into of on one one's or the their to with
""".split())


def unique_object(pairs):
    result = {}
    for key, value in pairs:
        if key in result:
            raise ValueError(f"duplicate JSON key {key!r}")
        result[key] = value
    return result


def read_asset(path, field, errors):
    try:
        root = json.loads(path.read_text(encoding="utf-8"), object_pairs_hook=unique_object)
    except (OSError, ValueError) as exc:
        errors.append(f"{path}: {exc}")
        return {}
    if not isinstance(root, dict) or type(root.get("version")) is not int or root["version"] != 1:
        errors.append(f"{path}: expected a JSON object with integer version 1")
        return {}
    check_shape(root, {'version', field}, str(path), errors)
    return root


def nonempty(value):
    return isinstance(value, str) and bool(value.strip())


def check_shape(item, fields, location, errors):
    missing = sorted(fields - item.keys())
    unexpected = sorted(item.keys() - fields)
    if missing or unexpected:
        errors.append(f"{location}: missing fields {missing}; unexpected fields {unexpected}")


def check_fields(item, fields, location, errors):
    for field in fields:
        if not nonempty(item.get(field)):
            errors.append(f"{location}.{field}: expected non-empty text")


def check_unique(values, location, errors):
    duplicates = sorted(value for value, count in Counter(values).items() if count > 1)
    if duplicates:
        errors.append(f"{location}: duplicate values {', '.join(duplicates)}")


def normalise(text):
    return " ".join(text.casefold().replace("’", "'").split())


def word_forms(word):
    forms = {word, f"{word}s", f"{word}es", f"{word}ed", f"{word}ing"}
    if word.endswith("e"):
        forms.update((f"{word}d", f"{word[:-1]}ing"))
    if word.endswith("y"):
        forms.update((f"{word[:-1]}ies", f"{word[:-1]}ied"))
    return forms


def contains_phrase_head(phrase, example):
    # The schema has no designated head. Use the first and last content words,
    # which cover verbs and noun heads in the bank's usual collocation shapes.
    words = [word for word in WORD.findall(normalise(phrase)) if word not in FUNCTION_WORDS]
    if not words:
        return False
    example_words = set(WORD.findall(normalise(example)))
    return bool((word_forms(words[0]) | word_forms(words[-1])) & example_words)


def check_chunk(chunk, location, errors, *, check_head):
    if not isinstance(chunk, dict):
        errors.append(f"{location}: expected a chunk object")
        return
    fields = ("text", "gloss", "example", "example_zh")
    check_shape(chunk, set(fields), location, errors)
    check_fields(chunk, fields, location, errors)
    example, text = chunk.get("example"), chunk.get("text")
    if nonempty(example) and len(example.split()) > 20:
        errors.append(f"{location}.example: exceeds 20 whitespace-separated words")
    if check_head and nonempty(example) and nonempty(text) and not contains_phrase_head(text, example):
        errors.append(f"{location}.example: no phrase head from {text!r}")


def check_synonyms(synonyms, location, errors):
    if not isinstance(synonyms, dict):
        errors.append(f"{location}: expected a synonyms object")
        return
    check_unique([normalise(original) for original in synonyms], location, errors)
    for original, alternatives in synonyms.items():
        entry = f"{location}[{original!r}]"
        if not nonempty(original):
            errors.append(f"{entry}: expected a non-empty original word")
        if not isinstance(alternatives, list) or not alternatives or not all(map(nonempty, alternatives)):
            errors.append(f"{entry}: expected a non-empty array of non-empty alternatives")
            continue
        normalized = [normalise(alternative) for alternative in alternatives]
        check_unique(normalized, entry, errors)
        if normalise(original) in normalized:
            errors.append(f"{entry}: an alternative repeats the original word")


def check_task1_group(group, location, errors):
    chart_types = group.get("chart_types")
    if not isinstance(chart_types, list) or not chart_types:
        errors.append(f"{location}.chart_types: expected a non-empty array")
    else:
        for chart_type in chart_types:
            if not isinstance(chart_type, str) or chart_type not in CHART_TYPES:
                errors.append(f"{location}.chart_types: unknown chart type {chart_type!r}")
        check_unique([item for item in chart_types if isinstance(item, str)], f"{location}.chart_types", errors)
    check_synonyms(group.get("synonyms"), f"{location}.synonyms", errors)


def check_groups(path, errors, *, task1):
    field = "functions" if task1 else "themes"
    groups = read_asset(path, field, errors).get(field)
    if not isinstance(groups, list):
        errors.append(f"{path}.{field}: expected an array")
        return
    if not task1 and len(groups) < 24:
        errors.append(f"{path}.{field}: expected at least 24 themes, found {len(groups)}")
    keys = []
    categories = set()
    fields = {'key', 'label_zh', 'label_en', 'chunks'}
    fields.update({'chart_types', 'synonyms'} if task1 else {'category'})
    for index, group in enumerate(groups):
        location = f"{path}.{field}[{index}]"
        if not isinstance(group, dict):
            errors.append(f"{location}: expected an object")
            continue
        key = group.get("key")
        if isinstance(key, str) and KEY.fullmatch(key):
            keys.append(key)
            location += f" ({key})"
        else:
            errors.append(f"{location}.key: expected a snake_case key")
        check_shape(group, fields, location, errors)
        check_fields(group, ("label_zh", "label_en"), location, errors)
        if task1:
            check_task1_group(group, location, errors)
        else:
            category = group.get("category")
            if not isinstance(category, str) or category not in CATEGORIES:
                errors.append(f"{location}.category: unknown Task 2 category {category!r}")
            else:
                categories.add(category)
        minimum, maximum = (12, 20) if task1 else (18, 25)
        chunks = group.get("chunks")
        if not isinstance(chunks, list) or not minimum <= len(chunks) <= maximum:
            errors.append(f"{location}.chunks: expected {minimum}–{maximum} entries")
        if isinstance(chunks, list):
            for index, chunk in enumerate(chunks):
                check_chunk(chunk, f"{location}.chunks[{index}]", errors, check_head=not task1)
    check_unique(keys, f"{path}.{field}.key", errors)
    if not task1 and categories != CATEGORIES:
        errors.append(f"{path}.{field}: missing categories {sorted(CATEGORIES - categories)}")
    if task1:
        missing = sorted(FUNCTIONS - set(keys))
        unknown = sorted(set(keys) - FUNCTIONS)
        if missing or unknown:
            errors.append(f"{path}.{field}: missing functions {missing}; unknown functions {unknown}")


def check_basic_words(path, errors):
    words = read_asset(path, "words", errors).get("words")
    if not isinstance(words, list):
        errors.append(f"{path}.words: expected an array")
        return
    # The taskbook specifies approximately 150 entries.
    if not 135 <= len(words) <= 165:
        errors.append(f"{path}.words: expected 135–165 entries, found {len(words)}")
    normalised = []
    for index, word in enumerate(words):
        if not nonempty(word):
            errors.append(f"{path}.words[{index}]: expected a non-empty word or phrase")
            continue
        value = normalise(word)
        if word != value or not re.fullmatch(r"[a-z]+(?:[ '\-][a-z]+)*", value):
            errors.append(f"{path}.words[{index}]: expected a normalized English word or phrase, got {word!r}")
        normalised.append(value)
    check_unique(normalised, f"{path}.words", errors)


SOURCE_TOKEN = re.compile(r"""(?P<quoted>'(?:\\.|[^'\\])*'|"(?:\\.|[^"\\])*"|\x60(?:\\.|[^\x60\\])*\x60)|//[^\n]*|/\*[\s\S]*?\*/""")


def without_comments(source):
    return SOURCE_TOKEN.sub(lambda match: match.group() if match.group("quoted") else " ", source)


def label_keys(source):
    mapping = re.search(r"\bconst\s+ERROR_KIND_LABELS\s*=\s*new\s+Map\s*\(\s*\[(.*?)\]\s*\)", without_comments(source), re.S)
    if not mapping:
        raise ValueError("could not find the ERROR_KIND_LABELS Map")
    entries = re.compile(r"""\[\s*(['"])([A-Za-z0-9_-]+)\1\s*,\s*(['"])(?:\\.|(?!\3).)+\3\s*\]""")
    body = mapping.group(1)
    keys = [match.group(2) for match in entries.finditer(body)]
    if not keys or entries.sub("", body).strip(" \r\n\t,"):
        raise ValueError("could not parse all ERROR_KIND_LABELS entries")
    return keys


def serde_wire_case(variant, rename_all):
    # Serde inserts an underscore before each uppercase after the first letter.
    snake = re.sub(r"(?<!^)([A-Z])", r"_\1", variant).lower()
    cases = {
        None: variant, "PascalCase": variant, "camelCase": variant[0].lower() + variant[1:],
        "lowercase": variant.lower(), "UPPERCASE": variant.upper(), "snake_case": snake,
        "SCREAMING_SNAKE_CASE": snake.upper(), "kebab-case": snake.replace("_", "-"),
        "SCREAMING-KEBAB-CASE": snake.upper().replace("_", "-"),
    }
    if rename_all not in cases:
        raise ValueError(f"unsupported Serde rename_all {rename_all!r}")
    return cases[rename_all]


def rust_variant_keys(source):
    match = re.search(
        r"(?P<attrs>(?:#\[(?:[^\[\]]|\[[^\[\]]*\])*\]\s*)*)"
        r"\bpub\s+enum\s+WritingIssueKind\s*\{(?P<body>[^}]*)\}",
        without_comments(source),
        re.S,
    )
    if not match:
        raise ValueError("could not find the WritingIssueKind enum")
    rename_all = re.search(
        r'\bserde\s*\([^\]]*?\brename_all\s*(?:=\s*|\(\s*serialize\s*=\s*)"([^"]+)"',
        match["attrs"],
    )
    wire_case = rename_all.group(1) if rename_all else None
    keys = []
    body = match["body"].strip()
    variant = re.compile(r"(?P<attrs>(?:#\[[^\]]+\]\s*)*)(?P<name>[A-Z][A-Za-z0-9]*)\s*(?:,\s*|$)")
    while body:
        item = variant.match(body)
        if not item:
            raise ValueError("could not parse all WritingIssueKind unit variants")
        rename = re.search(
            r'\bserde\s*\([^\]]*?\brename\s*(?:=\s*|\(\s*serialize\s*=\s*)"([^"]+)"',
            item["attrs"],
        )
        keys.append(rename.group(1) if rename else serde_wire_case(item["name"], wire_case))
        body = body[item.end():]
    if not keys:
        raise ValueError("WritingIssueKind has no variants")
    return keys


def check_label_contract(labels, rust, errors):
    try:
        keys = label_keys(labels.read_text(encoding="utf-8"))
        variants = rust_variant_keys(rust.read_text(encoding="utf-8"))
    except (OSError, ValueError) as exc:
        errors.append(f"{labels} / {rust}: {exc}")
        return
    check_unique(keys, str(labels), errors)
    missing = sorted(set(variants) - set(keys))
    extra = sorted(set(keys) - set(variants))
    if missing or extra:
        errors.append(f"{labels}: label keys differ from {rust}; missing {missing}; extra {extra}")


def main(argv=None):
    script_dir = Path(__file__).resolve().parent
    repo_root = next(parent for parent in script_dir.parents if (parent / "src-tauri").is_dir())
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--asset-dir", type=Path, default=repo_root / "assets/writing")
    parser.add_argument("--labels", type=Path, default=repo_root / "apps/writing-vue/src/modules/writing/errorKinds.js")
    parser.add_argument("--rust", type=Path, default=repo_root / "crates/ielts-domain/src/dto/writing_feedback.rs")
    args = parser.parse_args(argv)
    errors = []
    check_groups(args.asset_dir / "task1-language.v1.json", errors, task1=True)
    check_groups(args.asset_dir / "topic-chunks.v1.json", errors, task1=False)
    check_basic_words(args.asset_dir / "basic-words.v1.json", errors)
    check_label_contract(args.labels, args.rust, errors)
    if errors:
        print("\n".join(errors), file=sys.stderr)
        return 1
    print("Writing feedback assets and issue labels passed.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
