"""Export sentence IDs from the passage HTML used by ReadingPassagePane."""
from __future__ import annotations

import argparse
import json
import re
from html.parser import HTMLParser
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
PAYLOADS = ROOT / "assets/resource-pack/reading/payloads"
LABEL = re.compile(r"^\s*([A-Z])[.:]?\s*$")
END = re.compile(r"""[.!?]+["'”’»)\]]*(?=\s|$)""")
PREFIX = re.compile(r"\b(?:Dr|Mr|Mrs|Ms|Prof|St|e\.g|i\.e)\.$", re.I)
CIRCA = re.compile(r"(?<![\w.°])c\.$", re.I)
INITIALISM = re.compile(r"\b(?:[A-Z]\.){2,}$")
# Geographic and era initialisms can supply the final period of a sentence.
TERMINAL_INITIALISM = re.compile(r"\b(?:U\.S\.(?:A\.)?|U\.K\.|U\.N\.|E\.U\.|B\.C\.(?:E\.)?|A\.D\.|C\.E\.)$")
INSTITUTION = re.compile(r"^(?:Army|Congress|Department|Embassy|Government|Navy|Senate|Supreme Court)\b")
# Spaced initials in names, including lower-case surname particles and pseudonyms.
SPACED_INITIALS = re.compile(r"\b[A-Z]\.(?: [A-Z]\.)+(?= (?:[A-Z][a-z]|(?:de|van|von) )|[,;])")
NAME_INITIAL = re.compile(
    r"\b(?!(?:War|Type|Theory) )[A-Z][a-z]+ [A-Z]\.(?= [A-Z][a-z])"
    r"|(?<=[‘“'\"])[A-Z]\.(?= [A-Z][a-z])"
    r"|\b[A-Z]\.(?= [A-Z][a-z]+ [A-Z][a-z])"
)
CONTINUING = re.compile(r"^(?:[a-z,;:]|[”’»])")


class PassageParagraphs(HTMLParser):
    def __init__(self):
        super().__init__(convert_charrefs=True)
        self.paragraphs = []
        self.parts = None
        self.label_parts = None
        self.label = None
        self.emphasis_depth = 0
        self.unformatted_text = False

    def handle_starttag(self, tag, attrs):
        if tag == "p":
            self.handle_endtag("p")
            self.parts = []
            self.label = None
            self.emphasis_depth = 0
            self.unformatted_text = False
        if tag in {"i", "em", "strong", "b"} and self.parts is not None:
            self.emphasis_depth += 1
        if tag in {"strong", "b"} and self.parts == []:
            self.label_parts = []
        if tag == "br" and self.parts is not None:
            self.parts.append(" ")

    def handle_endtag(self, tag):
        if tag in {"i", "em", "strong", "b"} and self.emphasis_depth:
            self.emphasis_depth -= 1
        if tag in {"strong", "b"} and self.label_parts is not None:
            match = LABEL.fullmatch("".join(self.label_parts))
            self.label = match[1] if match else None
            self.label_parts = None
        if tag == "p" and self.parts is not None:
            self.paragraphs.append((
                self.label, " ".join("".join(self.parts).split()), not self.unformatted_text
            ))
            self.parts = None

    def handle_data(self, data):
        if self.parts is not None:
            self.parts.append(data)
            if not self.emphasis_depth and data.strip():
                self.unformatted_text = True
        if self.label_parts is not None:
            self.label_parts.append(data)


def is_abbreviation_period(prefix, following):
    if PREFIX.search(prefix):
        return True
    if CIRCA.search(prefix):
        return following[:1].isdigit()
    if TERMINAL_INITIALISM.search(prefix):
        return bool(CONTINUING.match(following) or following[:1].isdigit() or INSTITUTION.match(following))
    if INITIALISM.search(prefix):
        return True
    return prefix.lower().endswith(("etc.", " et al.")) and bool(CONTINUING.match(following))


def split_sentences(text):
    name_periods = {
        match.start() + offset
        for pattern in (SPACED_INITIALS, NAME_INITIAL)
        for match in pattern.finditer(text)
        for offset, char in enumerate(match[0])
        if char == "."
    }
    start = 0
    for match in END.finditer(text):
        end = match.end()
        if end < len(text) and match[0] == ".":
            prefix = text[start:end]
            following = text[end:].lstrip()
            if match.start() in name_periods or is_abbreviation_period(prefix, following):
                continue
        if match[0][-1] in "\"'”’»" and CONTINUING.match(text[end:].lstrip()):
            continue
        yield text[start:end].strip()
        start = end
    if tail := text[start:].strip():
        yield tail


def paragraph_label(index):
    label = ""
    while index >= 0:
        index, letter = divmod(index, 26)
        label = chr(ord("A") + letter) + label
        index -= 1
    return label


def export_exam(payload):
    parser = PassageParagraphs()
    for block in payload["passage"]["blocks"]:
        parser.feed(block.get("html") or block.get("bodyHtml") or "")
    parser.close()
    parser.handle_endtag("p")
    exam_id = payload["examId"]
    paragraph_index = 0
    indexes = {}
    for explicit, paragraph, emphasized in parser.paragraphs:
        if not paragraph or paragraph.lower().startswith("you should spend about"):
            continue
        label = explicit or paragraph_label(paragraph_index)
        if explicit:
            paragraph = paragraph[1:].lstrip(".: ")
        if not paragraph:
            continue
        paragraph_index += 1
        # Some sources use an emphasized lead paragraph for the subtitle.
        # Reserve its ordinal so heading removal does not renumber body IDs.
        subtitle = paragraph_index == 1 and emphasized and not explicit
        prev = None
        for sentence in split_sentences(paragraph):
            index = indexes.get(label, 0)
            indexes[label] = index + 1
            if subtitle:
                continue
            yield {
                "sentenceId": f"{exam_id}:{label}:{index}",
                "examId": exam_id,
                "paragraph": label,
                "index": index,
                "text": sentence,
                "prev": prev,
            }
            prev = sentence


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--payloads", type=Path, default=PAYLOADS)
    cli.add_argument("--output", type=Path, default=Path("sentences.jsonl"))
    args = cli.parse_args()
    paths = sorted(args.payloads.glob("*.json"))
    if not paths:
        cli.error(f"No payloads in {args.payloads}")
    count = 0
    with args.output.open("w", encoding="utf-8", newline="\n") as output:
        for path in paths:
            for sentence in export_exam(json.loads(path.read_text(encoding="utf-8"))):
                output.write(json.dumps(sentence, ensure_ascii=False, separators=(",", ":")) + "\n")
                count += 1
    print(f"{len(paths)} exams, {count} sentences: {args.output.resolve()}")


if __name__ == "__main__":
    main()
