#!/usr/bin/env python3
"""Offline generator for assets/wordlists/word_dimensions.json.

Static per-word dimensions (level, frequency rank, long-word flag, dominant
part of speech, affix families, exam tags, optional topics) for every term the
app cares about: the union of
  * the "w" terms in assets/wordlists/ecdict_reading.bundle.js, and
  * the "word" fields of assets/wordlists/ielts_core.json.

The full ECDICT CSV (MIT, https://github.com/skywind3000/ECDICT) is raw
material only. It is read from --ecdict and never copied into the repo or the
app bundle. Python stdlib only.

Usage:
  python assets/scripts/build_word_dimensions.py --ecdict <ecdict.csv> \
      [--topics-dir <dir with chunk-*.json>] \
      --out assets/wordlists/word_dimensions.json

Keys per word (omitted when unknown/false):
  l level 1-5      r frequency rank   g long-word flag   p dominant POS
  x affix families e exam tags        t topic ids (1..len(TOPICS), at most 3; [] = general word, no t)

Long word (g=1): >= 10 letters, or >= 4 syllables. Syllables = vowel groups
([aeiouy]+) per alphabetic token, minus one for a silent trailing "e"
(not "le" after a consonant, not a lone "e" group) and for a silent trailing
"es"/"ed" (not after s/x/z/c/g/t/d). Never below 1 per token. A heuristic.

Affixes: suffix families need a stem of >= 3 letters, and (stricter than the
bare rule, to avoid "animal" -> -al) the stem must itself reduce to an ECDICT
headword via a small repair set (stem, +e, +te, +t, +y, +le, i->y, undoubled
final consonant). Prefix families need a remainder of >= 3 letters that is an
ECDICT headword. At most one prefix and one suffix per word, longest first.
Only purely alphabetic terms are analysed.
"""
import argparse
import csv
import datetime
import glob
import json
import os
import sys

csv.field_size_limit(1 << 30)

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
WORDLISTS = os.path.join(ROOT, "assets", "wordlists")

LEVELS = {"1": "基础", "2": "进阶", "3": "雅思核心", "4": "学术高阶", "5": "罕见"}
TOPICS = {
    "1": "环境生态", "2": "教育", "3": "科技", "4": "健康医疗", "5": "历史考古",
    "6": "动植物生物", "7": "心理行为", "8": "经济商业", "9": "城市建筑",
    "10": "文化艺术", "11": "天文物理", "12": "农业食物", "13": "语言",
    "14": "交通能源", "15": "户外地理", "16": "社会法律",
}
FIELDS = {
    "l": "level 1-5 (1基础 2进阶 3雅思核心 4学术高阶 5罕见); absent = not in ECDICT",
    "r": "frequency rank = smallest non-zero of ECDICT frq/bnc; absent = unknown",
    "g": "1 = long word (>= 10 letters or >= 4 syllables, vowel-group heuristic)",
    "p": "dominant part of speech: n/v/adj/adv/prep/conj/pron/other",
    "x": "affix families, e.g. '-tion', '-able', 'un-', 'in-' (in-/im-/il-/ir-)",
    "e": "exam tags kept from ECDICT tag: cet4 cet6 ky ielts toefl gre",
    "t": "topic ids (see topics), at most 3, only for curated core words",
}
EXAM_TAGS = ("cet4", "cet6", "ky", "ielts", "toefl", "gre")

# (suffix, family). Longer suffixes first so "-ness" wins over "-s" style clashes.
SUFFIXES = sorted([
    ("tion", "-tion"), ("sion", "-tion"), ("ment", "-ment"), ("ness", "-ness"),
    ("ity", "-ity"), ("ize", "-ize"), ("ise", "-ize"), ("ify", "-ify"),
    ("ous", "-ous"), ("ive", "-ive"), ("al", "-al"), ("able", "-able"),
    ("ible", "-able"), ("ful", "-ful"), ("less", "-less"), ("ence", "-ence"),
    ("ance", "-ence"), ("ism", "-ism"), ("ist", "-ist"),
], key=lambda s: -len(s[0]))
PREFIXES = sorted([
    ("un", "un-"), ("in", "in-"), ("im", "in-"), ("il", "in-"), ("ir", "in-"),
    ("dis", "dis-"), ("re", "re-"), ("pre", "pre-"), ("mis", "mis-"),
    ("over", "over-"), ("under", "under-"), ("inter", "inter-"),
    ("trans", "trans-"), ("sub", "sub-"), ("anti", "anti-"), ("non", "non-"),
    ("co", "co-"),
], key=lambda s: -len(s[0]))

TRANSLATION_POS = (  # longest prefixes first
    ("adj.", "adj"), ("adv.", "adv"), ("prep.", "prep"), ("conj.", "conj"),
    ("pron.", "pron"), ("vt.", "v"), ("vi.", "v"), ("n.", "n"), ("v.", "v"),
    ("a.", "adj"), ("ad.", "adv"),
)
POS_CODES = {
    "n": "n", "v": "v", "adj": "adj", "a": "adj", "adv": "adv", "ad": "adv",
    "prep": "prep", "conj": "conj", "pron": "pron", "vt": "v", "vi": "v",
}
VOWELS = "aeiouy"
EDGE_PUNCT = ".,;:!?\"'()[]“”‘’"


def normalize_term(term):
    """Mirror crates/ielts-db vocab::normalize_term: trim whitespace/edge
    punctuation, ASCII-lowercase only."""
    s = term.strip(" \t\r\n\f\v" + EDGE_PUNCT)
    return "".join(c.lower() if "A" <= c <= "Z" else c for c in s)


# ---------------------------------------------------------------- word scope
def load_bundle_terms(path):
    text = open(path, encoding="utf-8").read()
    marker = "entries:"
    start = text.index(marker) + len(marker)
    while text[start] != "[":
        start += 1
    entries, _ = json.JSONDecoder().raw_decode(text, start)
    return [e["w"] for e in entries if e.get("w")]


def load_core_terms(path):
    with open(path, encoding="utf-8") as f:
        return [e["word"] for e in json.load(f) if e.get("word")]


# ------------------------------------------------------------------- ECDICT
def read_ecdict(path, needed):
    """Return (headword set, rows for needed terms). Only a handful of columns
    are retained per needed word."""
    heads = set()
    rows = {}
    with open(path, encoding="utf-8", newline="") as f:
        reader = csv.DictReader(f)
        expected = ["word", "phonetic", "definition", "translation", "pos",
                    "collins", "oxford", "tag", "bnc", "frq", "exchange",
                    "detail", "audio"]
        if reader.fieldnames != expected:
            sys.exit("unexpected ECDICT header: %r" % (reader.fieldnames,))
        for row in reader:
            w = row["word"]
            key = normalize_term(w)
            heads.add(key)
            if key in needed and (key not in rows or w == key):
                rows[key] = row
    return heads, rows


def to_int(s):
    try:
        return int(s)
    except (TypeError, ValueError):
        return 0


def rank_of(row):
    ranks = [n for n in (to_int(row["frq"]), to_int(row["bnc"])) if n > 0]
    return min(ranks) if ranks else 0


def level_of(row, rank, in_core):
    tags = set(row["tag"].split())
    collins = to_int(row["collins"])
    if (rank and rank <= 3000) or collins >= 4 or tags & {"zk", "gk"}:
        return 1
    if (rank and rank <= 6000) or collins == 3 or tags & {"cet4", "cet6"}:
        return 2
    if ((rank and rank <= 10000) or collins == 2
            or tags & {"ielts", "ky"} or in_core):
        return 3
    if (rank and rank <= 20000) or collins == 1 or tags & {"toefl", "gre"}:
        return 4
    return 5


# ----------------------------------------------------------- long-word flag
def syllables(token):
    t = "".join(c for c in token if c.isalpha()).lower()
    if not t:
        return 0
    n, prev = 0, False
    for c in t:
        v = c in VOWELS
        if v and not prev:
            n += 1
        prev = v
    if n > 1:
        if t.endswith("e") and not (t.endswith("le") and len(t) > 2 and t[-3] not in VOWELS):
            n -= 1
        elif t.endswith("es") and len(t) > 2 and t[-3] not in "sxzcgh" + VOWELS:
            n -= 1
        elif t.endswith("ed") and len(t) > 2 and t[-3] not in "td" + VOWELS:
            n -= 1
    return max(n, 1)


def is_long(term):
    letters = sum(c.isalpha() for c in term)
    if letters >= 10:
        return True
    tokens = term.replace("-", " ").split()
    return sum(syllables(t) for t in tokens) >= 4


# -------------------------------------------------------------- part of speech
def dominant_pos(row):
    best, best_share = None, -1
    for part in row["pos"].split("/"):
        code, _, share = part.partition(":")
        code = POS_CODES.get(code.strip().lower())
        share = to_int(share)
        if code and share > best_share:
            best, best_share = code, share
    if best:
        return best
    for line in row["translation"].replace("\\n", "\n").split("\n"):
        line = line.strip()
        for prefix, code in TRANSLATION_POS:
            if line.startswith(prefix):
                return code
    return "other" if (row["pos"] or row["translation"]) else None


# --------------------------------------------------------------------- affix
def stem_is_word(stem, heads):
    if len(stem) < 3:
        return False
    cands = [stem, stem + "e", stem + "te", stem + "t", stem + "y", stem + "le"]
    if stem.endswith("i"):
        cands.append(stem[:-1] + "y")
    if len(stem) > 3 and stem[-1] == stem[-2]:
        cands.append(stem[:-1])
    return any(c in heads for c in cands)


def affixes(term, heads):
    if not term.isalpha() or not term.isascii():
        return []
    out = []
    for p, fam in PREFIXES:
        rest = term[len(p):]
        if term.startswith(p) and len(rest) >= 3 and rest in heads:
            out.append(fam)
            break
    for s, fam in SUFFIXES:
        stem = term[:-len(s)]
        if term.endswith(s) and len(stem) >= 3 and stem_is_word(stem, heads):
            out.append(fam)
            break
    return out


# -------------------------------------------------------------------- topics
def load_topics(topics_dir, scope):
    topics, bad = {}, []
    for path in sorted(glob.glob(os.path.join(topics_dir, "chunk-*.json"))):
        with open(path, encoding="utf-8") as f:
            data = json.load(f)
        for raw, ids in data.items():
            term = normalize_term(raw)
            ok = (isinstance(ids, list) and len(ids) <= 3
                  and len(set(ids)) == len(ids)
                  and all(isinstance(i, int) and not isinstance(i, bool) and 1 <= i <= len(TOPICS) for i in ids))
            if term not in scope:
                bad.append((os.path.basename(path), raw, ids, "word not in scope"))
            elif not ok:
                bad.append((os.path.basename(path), raw, ids, "invalid topic ids"))
            else:
                merged = topics.setdefault(term, [])
                merged.extend(i for i in ids if i not in merged)
    for term, ids in list(topics.items()):
        if len(ids) > 3:
            bad.append(("(merged)", term, ids, "union exceeds 3, kept first 3"))
            topics[term] = ids[:3]
        elif not ids:
            del topics[term]
    return topics, bad


# ---------------------------------------------------------------------- main
def build(args):
    bundle = load_bundle_terms(os.path.join(WORDLISTS, "ecdict_reading.bundle.js"))
    core = load_core_terms(os.path.join(WORDLISTS, "ielts_core.json"))
    core_set = {normalize_term(w) for w in core}
    scope = {normalize_term(w) for w in bundle} | core_set
    scope.discard("")

    heads, rows = read_ecdict(args.ecdict, scope)
    topics, bad = ({}, [])
    if args.topics_dir and os.path.isdir(args.topics_dir):
        topics, bad = load_topics(args.topics_dir, scope)

    words = {}
    for term in sorted(scope):
        entry = {}
        row = rows.get(term)
        if row:
            rank = rank_of(row)
            entry["l"] = level_of(row, rank, term in core_set)
            if rank:
                entry["r"] = rank
            pos = dominant_pos(row)
            if pos:
                entry["p"] = pos
            exam = [t for t in EXAM_TAGS if t in row["tag"].split()]
            if exam:
                entry["e"] = exam
        if is_long(term):
            entry["g"] = 1
        fam = affixes(term, heads)
        if fam:
            entry["x"] = fam
        if term in topics:
            entry["t"] = topics[term]
        words[term] = entry

    source = {
        "ecdict": "MIT, skywind3000/ECDICT",
        "url": "https://github.com/skywind3000/ECDICT",
        "license": "assets/wordlists/ECDICT_LICENSE.txt",
        "scope": "ecdict_reading.bundle.js terms union ielts_core.json words",
        "generator": "assets/scripts/build_word_dimensions.py",
    }
    doc = {
        "version": 1,
        "generatedAt": datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "source": source,
        "levels": LEVELS,
        "topics": TOPICS,
        "fields": FIELDS,
        "words": words,
    }
    return doc, rows, bad


def dumps(doc):
    words = doc.pop("words")
    head = json.dumps(doc, ensure_ascii=False, separators=(",", ":"))
    body = json.dumps(words, ensure_ascii=False, separators=(",", ":"), sort_keys=True)
    return head[:-1] + ',"words":' + body + "}"


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--ecdict", required=True, help="path to the full ECDICT CSV")
    ap.add_argument("--topics-dir", help="dir with chunk-*.json ({word: [topicIds]})")
    ap.add_argument("--out", required=True, help="output JSON path")
    args = ap.parse_args()

    doc, rows, bad = build(args)
    n_words = len(doc["words"])
    text = dumps(doc)
    with open(args.out, "w", encoding="utf-8", newline="\n") as f:
        f.write(text)
    print("words=%d matched_in_ecdict=%d bytes=%d" % (n_words, len(rows), len(text.encode("utf-8"))))
    if bad:
        print("TOPIC VALIDATION FAILURES (%d), these words got no 't':" % len(bad), file=sys.stderr)
        for chunk, word, ids, why in bad:
            print("  %s: %r %r -> %s" % (chunk, word, ids, why), file=sys.stderr)


if __name__ == "__main__":
    main()
