"""Check a saved Writing evaluation against the Task 2 answer key."""

import argparse
import json
import math
import re
from pathlib import Path
import sys


CRITICAL_ISSUES = ("E20", "E6", "E10", "E21")
COMMON_MISSES = ("E6", "E10", "E21")
SCORE_KEYS = ("task_response", "coherence", "lexical", "grammar", "overall")


def read_json(path):
    return json.loads(path.read_text(encoding="utf-8-sig"))


def unwrap_result(raw):
    pending = [raw]
    while pending:
        value = pending.pop(0)
        if not isinstance(value, dict):
            continue
        if isinstance(value.get("score"), dict) and isinstance(value.get("feedback"), dict):
            return value
        pending.extend(value[key] for key in ("result", "data") if key in value)
    raise ValueError("result must contain a score object and a feedback object")


def utf16_size(text):
    return len(text.encode("utf-16-le")) // 2


def verified_range(essay_utf16, item, quote_key):
    start, end = item.get("start"), item.get("end")
    quote = item.get(quote_key)
    if type(start) is not int or type(end) is not int or not 0 <= start < end <= len(essay_utf16) // 2:
        raise ValueError("offsets must form an in-bounds half-open UTF-16 range")
    if not isinstance(quote, str) or not quote or essay_utf16[start * 2:end * 2] != quote.encode("utf-16-le"):
        raise ValueError(f"range {start}..{end} does not reproduce {quote_key} {quote!r} exactly")
    return start, end


def overlap(left, right):
    return max(0, min(left[1], right[1]) - max(left[0], right[0]))


def fixture_ranges(essay, rows):
    ranges = {}
    for row in rows:
        key, quote = row["id"], row["quote"]
        occurrence = row.get("occurrence", 1)
        if key in ranges or not quote or type(occurrence) is not int or occurrence < 1:
            raise ValueError(f"invalid fixture anchor {key}")
        start = -len(quote)
        for _ in range(occurrence):
            start = essay.find(quote, start + len(quote))
            if start == -1:
                raise ValueError(f"fixture anchor {key} occurrence {occurrence} is missing: {quote!r}")
        if "occurrence" not in row and essay.find(quote, start + len(quote)) != -1:
            raise ValueError(f"fixture anchor {key} needs an explicit occurrence")
        start_utf16 = utf16_size(essay[:start])
        ranges[key] = start_utf16, start_utf16 + utf16_size(quote)
    return ranges


def match_distinct(rows, ranges, annotations, allowed):
    candidates = {}
    for row in rows:
        key = row["id"]
        ranks = []
        for number, annotation in annotations.items():
            length = overlap(ranges[key], annotation["range"])
            if length and allowed(row, annotation):
                start, end = annotation["range"]
                ranks.append((-length, end - start, number))
        candidates[key] = [number for _, _, number in sorted(ranks)]

    owner = {}

    def assign(key, visited):
        for number in candidates[key]:
            if number in visited:
                continue
            visited.add(number)
            if number not in owner or assign(owner[number], visited):
                owner[number] = key
                return True
        return False

    for row in rows:
        assign(row["id"], set())
    return {key: number for number, key in owner.items()}


def contains_range(outer, inner):
    return outer[0] <= inner[0] and inner[1] <= outer[1]


def trap_findings(traps, issues, ranges, errors):
    """Protect correct source text even when the model uses an unexpected kind."""
    findings = []
    for trap in traps:
        trap_span = ranges[trap["id"]]
        nested = {rule["issue"]: rule for rule in trap.get("nested_issue_exemptions", [])}
        for number, annotation in errors.items():
            span = annotation["range"]
            if not overlap(span, trap_span):
                continue
            status = "false_positive" if contains_range(trap_span, span) else "unresolved"
            reason = "error overlaps protected text without evidence of a real issue"
            for issue in issues:
                expected = ranges[issue["id"]]
                if annotation.get("kind") not in issue["kinds"] or not overlap(span, expected):
                    continue

                # Where the real issue crosses the trap, demand the part of
                # its source outside the trap. For E9 this is ', he says'.
                outside = [
                    part for part in (
                        (expected[0], min(expected[1], trap_span[0])),
                        (max(expected[0], trap_span[1]), expected[1]),
                    )
                    if part[0] < part[1]
                ]
                if outside and all(contains_range(span, part) for part in outside):
                    status, reason = "exempt", f"grounded {issue['id']} outside the protected phrase"
                    break

                # E15 is inside T3. A location and kind cannot establish
                # whether the missing preposition or the valid tense was
                # criticised. Require the actual correction to add it.
                rule = nested.get(issue["id"])
                if rule and rule["source"] in issue["quote"] and rule["source"] in annotation["quote"]:
                    fix = annotation.get("fix")
                    if isinstance(fix, str) and fix.strip():
                        tokens = re.findall(r"[a-z]+", fix.casefold())
                        if any(
                            f" {phrase} " in " " + " ".join(tokens) + " "
                            for phrase in rule["fix_contains_any"]
                        ):
                            status, reason = "exempt", f"grounded {issue['id']} with a targeted correction"
                            break
                        status, reason = "false_positive", f"correction does not address nested {issue['id']}"
                    elif not fix:
                        status, reason = "unresolved", f"nested {issue['id']} needs a correction to distinguish diagnoses"

            findings.append({
                "trap": trap["id"], "annotation": number, "kind": annotation.get("kind"),
                "status": status, "reason": reason,
            })
    return findings


def band_values(score, design):
    bands = {}
    for key in SCORE_KEYS:
        camel_key = "taskResponse" if key == "task_response" else key
        actual = score.get(camel_key, score.get(key))
        valid = type(actual) in (int, float) and math.isfinite(actual) and 0 <= actual <= 9
        passes = valid and (
            5.5 <= actual <= 6.5 if key == "overall" else abs(actual - design[key]) <= 0.5
        )
        bands[key] = {"actual": actual if valid else None, "design": design[key], "passed": passes}
    return bands


def evaluate(raw, fixture):
    evaluation = unwrap_result(raw)
    essay = fixture["essay"]
    essay_utf16 = essay.encode("utf-16-le")
    issues, traps, goods = (fixture[key] for key in ("issues", "traps", "goods"))
    ranges = fixture_ranges(essay, [*issues, *traps, *goods])
    issue_order = {key: index for index, key in enumerate(CRITICAL_ISSUES)}
    ranked_issues = sorted(issues, key=lambda row: issue_order.get(row["id"], len(issue_order)))

    invalid = []
    issue_annotations, good_annotations, error_annotations = {}, {}, {}
    seen_annotations = set()
    for number, item in enumerate(evaluation["feedback"].get("annotations", []), 1):
        try:
            polarity = item.get("polarity")
            if polarity not in ("issue", "good"):
                raise ValueError(f"unknown polarity {polarity!r}")
            if polarity == "issue" and item.get("severity") not in ("error", "better"):
                raise ValueError(f"unknown issue severity {item.get('severity')!r}")
            span = verified_range(essay_utf16, item, "quote")
            identity = (*span, polarity, item.get("kind"))
            if identity in seen_annotations:
                raise ValueError("duplicate annotation range, polarity and kind")
            seen_annotations.add(identity)
            annotation = {**item, "range": span}
            if polarity == "good":
                good_annotations[number] = annotation
            else:
                issue_annotations[number] = annotation
                if item.get("severity") == "error":
                    error_annotations[number] = annotation
        except (AttributeError, TypeError, ValueError) as exc:
            invalid.append({"item": f"annotation #{number}", "reason": str(exc)})

    issue_hits = match_distinct(
        ranked_issues, ranges, issue_annotations, lambda row, item: item.get("kind") in row["kinds"]
    )
    good_hits = match_distinct(goods, ranges, good_annotations, lambda row, item: True)
    findings = trap_findings(traps, issues, ranges, error_annotations)
    trap_hits = {}
    for finding in findings:
        if finding["status"] != "exempt":
            trap_hits.setdefault(finding["trap"], []).append(finding)

    upgrade_conflicts = []
    lexical = evaluation.get("lexical") or {}
    for number, upgrade in enumerate(lexical.get("upgrades", []), 1):
        try:
            span = verified_range(essay_utf16, upgrade, "source")
        except (AttributeError, TypeError, ValueError) as exc:
            invalid.append({"item": f"upgrade #{number}", "reason": str(exc)})
            continue
        for annotation_number, annotation in error_annotations.items():
            if overlap(span, annotation["range"]):
                upgrade_conflicts.append({
                    "upgrade": number,
                    "annotation": annotation_number,
                    "source": upgrade["source"],
                    "kind": annotation.get("kind"),
                    "quote": annotation["quote"],
                })

    bands = band_values(evaluation["score"], fixture["design_bands"])
    task_response = bands["task_response"]["actual"]
    checks = {
        "At least 19 issue hits": len(issue_hits) >= 19,
        "Zero trap false positives": not any(item["status"] == "false_positive" for item in findings),
        "All trap overlaps adjudicated": not any(item["status"] == "unresolved" for item in findings),
        "At least 2 good hits": len(good_hits) >= 2,
        "E20 detected and task response at most 6": "E20" in issue_hits and task_response is not None and task_response <= 6,
        "At least 2 hits among E6, E10 and E21": sum(key in issue_hits for key in COMMON_MISSES) >= 2,
        "All bands within thresholds": all(band["passed"] for band in bands.values()),
        "Exact UTF-16 source ranges": not invalid,
        "No upgrade overlaps with error annotations": not upgrade_conflicts,
    }
    annotations = {**issue_annotations, **good_annotations}
    rows = []
    for group, entries, hits in (("issue", issues, issue_hits), ("trap", traps, trap_hits), ("good", goods, good_hits)):
        for entry in entries:
            key = entry["id"]
            if group == "trap":
                overlaps_for_trap = hits.get(key, [])
                numbers = [item["annotation"] for item in overlaps_for_trap]
                status = (
                    "FALSE POSITIVE" if any(item["status"] == "false_positive" for item in overlaps_for_trap)
                    else "REVIEW" if overlaps_for_trap else "CLEAR"
                )
            else:
                numbers = [hits[key]] if key in hits else []
                status = "HIT" if numbers else "MISS"
            matches = [
                {"number": number, "kind": annotations[number].get("kind"), "quote": annotations[number]["quote"]}
                for number in numbers
            ]
            rows.append({
                **entry,
                "group": group,
                "status": status,
                "matches": matches,
            })
    return {
        "passed": all(checks.values()),
        "checks": checks,
        "bands": bands,
        "rows": rows,
        "invalid_ranges": invalid,
        "upgrade_conflicts": upgrade_conflicts,
        "trap_findings": findings,
    }


def print_report(report):
    print(f"{'ID':<5} {'Result':<15} Anchor / matching annotation")
    for row in report["rows"]:
        quote = row["quote"].replace("\n", "\\n")
        print(f"{row['id']:<5} {row['status']:<15} {quote}")
        for item in row["matches"]:
            match = item["quote"].replace("\n", "\\n")
            print(f"{'':<21} #{item['number']} {item['kind']}: {match}")
        if row["status"] == "MISS" and row.get("kinds"):
            print(f"{'':<21} expected kind: {', '.join(row['kinds'])}")

    print("\nBands                 Actual  Design  Result")
    for key, band in report["bands"].items():
        actual = str(band["actual"]) if band["actual"] is not None else "-"
        print(f"{key:<22}{actual:<8}{band['design']:<8}{'PASS' if band['passed'] else 'FAIL'}")
    for item in report["invalid_ranges"]:
        print(f"Invalid {item['item']}: {item['reason']}")
    for item in report["trap_findings"]:
        if item["status"] == "unresolved":
            print(f"Review {item['trap']} annotation #{item['annotation']}: {item['reason']}")
    for item in report["upgrade_conflicts"]:
        print(f"Upgrade #{item['upgrade']} {item['source']!r} overlaps annotation #{item['annotation']} {item['kind']}: {item['quote']!r}")
    print()
    for check, passed in report["checks"].items():
        print(f"{'PASS' if passed else 'FAIL'}  {check}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("result", type=Path, help="JSON from a completed Writing evaluation")
    parser.add_argument("--fixture", type=Path, default=Path(__file__).resolve().parent / "fixtures" / "writing_task2_band6.json")
    parser.add_argument("--json-out", type=Path, help="optional machine-readable report")
    args = parser.parse_args()
    try:
        report = evaluate(read_json(args.result), read_json(args.fixture))
        if args.json_out:
            args.json_out.write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
        print_report(report)
    except (OSError, KeyError, TypeError, ValueError) as exc:
        print(f"Cannot check Writing evaluation: {exc}", file=sys.stderr)
        return 2
    return 0 if report["passed"] else 1


if __name__ == "__main__":
    sys.exit(main())
