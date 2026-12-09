"""Assess saved T10b reports without running an evaluation or contacting an API."""

import argparse
import json
from pathlib import Path
import re
import sys

from writing_answer_key_probe import (
    fixture_ranges, match_distinct, overlap, read_json, trap_findings, unwrap_result, verified_range,
)


CASES = (
    ("task2-band6", None),
    ("task2-smoke", "writing_task2_smoke.json"),
    ("task1-facts", "writing_task1_smoke.json"),
    ("task1-no-facts", "writing_task1_smoke_no_facts.json"),
)
OVERVIEW_MISSING = re.compile(
    r"(?:缺少|缺乏|未提供|没有|未写|未能给出|欠缺)[^。；\n]{0,30}(?:概述|总览|总述|总体概括)"
    r"|(?:概述|总览|总述|总体概括)[^。；\n]{0,16}(?:缺失|缺少|未写|没有)"
    r"|\b(?:no|missing|lacks?(?: an?)?)\s+(?:(?:clear|overall)\s+)?overview\b",
    re.IGNORECASE,
)
MANUAL_CHECKS = [
    "Check every annotation for false diagnoses beyond the seeded traps.",
    "Read the proposed upgrades in context and check that they avoid artificial or obscure vocabulary.",
    "Open the Task 1 result with no chart facts and verify the score card displays the data accuracy warning.",
]


def facts_overview_evidence(result):
    feedback = result.get("feedback", {})
    diagnosis = result.get("diagnosis") or {}
    sources = [
        diagnosis.get("ceilings"),
        (diagnosis.get("task") or {}).get("overview_quality"),
        (diagnosis.get("rationale") or {}).get("task_achievement"),
        (feedback.get("criteria") or {}).get("task"),
        [row.get("note") for row in feedback.get("annotations", []) if row.get("kind") == "overview"],
    ]
    return next((source for source in sources if source and OVERVIEW_MISSING.search(str(source))), None)


def summarize_timing(timing):
    calls = timing.get("calls") or []
    phases = {phase: [row for row in calls if row["phase"] == phase] for phase in ("score", "review", "lexical")}
    windows = lambda phase: (
        (row["offsetMicros"], row["offsetMicros"] + row["durationMicros"])
        for row in phases[phase]
    )
    rate_data = timing.get("reviewAnchors") or {}
    located, suggested = rate_data.get("located"), rate_data.get("suggested")
    rate = (
        located / suggested
        if type(located) is int and type(suggested) is int and 0 <= located <= suggested and suggested > 0
        else None
    )
    counts = {phase: len(rows) for phase, rows in phases.items()}
    successes = {phase: sum(row.get("success") is True for row in rows) for phase, rows in phases.items()}
    phase_responses_succeeded = all(successes.values())
    auth_rejected = timing.get("accessRejected")
    checks = {
        "callBudget": 2 <= counts["score"] <= 3 and counts["review"] == counts["lexical"] == 1
        and len(calls) == sum(counts.values()),
        "scoreLexicalOverlap": any(overlap(sample, lexical) for sample in windows("score") for lexical in windows("lexical")),
        "chartPromptMatches": timing.get("chartPromptMatches") is True,
        "providerAccess": phase_responses_succeeded and auth_rejected is False,
        "phaseResponsesSucceeded": phase_responses_succeeded,
        "annotationLocalizationAtLeast90Percent": rate is not None and rate >= 0.9,
    }
    return {
        "checks": checks,
        "counts": counts,
        "successfulResponsesByPhase": successes,
        "providerAuthRejected": auth_rejected,
        "reviewAnchors": {"located": located, "suggested": suggested, "rate": rate},
    }


def summarize_result(fixture, raw):
    result = unwrap_result(raw)
    essay = fixture["essay"]
    essay_utf16 = essay.encode("utf-16-le")
    annotations = result["feedback"].get("annotations", [])
    lexical = result.get("lexical") or {}
    issues = fixture["issues"]
    traps = fixture.get("traps", [])
    ranges = fixture_ranges(essay, [*issues, *traps])
    located = {}
    invalid = []
    for number, row in enumerate(annotations, 1):
        try:
            located[number] = {**row, "range": verified_range(essay_utf16, row, "quote")}
        except (AttributeError, TypeError, ValueError) as error:
            invalid.append({"annotation": number, "reason": str(error)})
    issue_annotations = {number: row for number, row in located.items() if row.get("polarity") == "issue"}
    errors = {number: row for number, row in issue_annotations.items() if row.get("severity") == "error"}
    eligible = errors if fixture.get("chart_facts") else issue_annotations
    hits = match_distinct(issues, ranges, eligible, lambda expected, got: got.get("kind") in expected["kinds"])
    findings = trap_findings(traps, issues, ranges, errors)
    false_positives = [row for row in findings if row["status"] == "false_positive"]
    unresolved = [row for row in findings if row["status"] == "unresolved"]

    conflicts = []
    for number, upgrade in enumerate(lexical.get("upgrades", []), 1):
        try:
            span = verified_range(essay_utf16, upgrade, "source")
        except (AttributeError, TypeError, ValueError) as error:
            invalid.append({"upgrade": number, "reason": str(error)})
            continue
        for issue_number, issue in issue_annotations.items():
            if issue.get("severity") == "error" and overlap(span, issue["range"]):
                conflicts.append({"upgrade": number, "annotation": issue_number})

    checks = {
        "exactPersistedRanges": not invalid,
        "seededTrapsAvoided": not false_positives,
        "trapOverlapsAdjudicated": not unresolved,
        "noUpgradeErrorOverlap": not conflicts,
        "twoToFourTopicGroups": 2 <= len(lexical.get("topics", [])) <= 4,
        "completeEvaluation": result.get("status") == "completed" and not result.get("degradation")
        and lexical.get("source") == "ai",
    }
    evidence = None
    if fixture.get("chart_facts"):
        checks["allChartMistakesFlagged"] = len(hits) == 3
        evidence = facts_overview_evidence(result)
        checks["taskFeedbackMentionsMissingOverview"] = bool(evidence)
    elif fixture.get("task_type") == "task1":
        checks["noDataAccuracyAnnotations"] = not any(row.get("kind") == "data_accuracy" for row in annotations)
    return {
        "checks": checks,
        "seededIssueHits": hits,
        "seededIssueMisses": [row["id"] for row in issues if row["id"] not in hits],
        "trapFalsePositives": false_positives,
        "trapOverlapsRequiringReview": unresolved,
        "invalidRanges": invalid,
        "upgradeConflicts": conflicts,
        "overviewEvidence": evidence,
    }


def evaluate_directory(results, fixtures):
    cases = {}
    for name, fixture_name in CASES:
        case = {}
        try:
            case = summarize_timing(read_json(results / f"{name}-calls.json"))
            if fixture_name:
                review = summarize_result(read_json(fixtures / fixture_name), read_json(results / f"{name}.json"))
                checks = {**case["checks"], **review.pop("checks")}
                case.update(review, checks=checks)
        except (OSError, KeyError, TypeError, ValueError) as error:
            case["inputError"] = str(error)
            case.setdefault("checks", {})["inputsReadable"] = False
        cases[name] = case

    return {
        "automaticPassed": all(all(case["checks"].values()) for case in cases.values()),
        "cases": cases,
        "manualReviewPending": MANUAL_CHECKS,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("report_dir", type=Path, help="writing-live-<id> report directory")
    parser.add_argument("--fixture-dir", type=Path, default=Path(__file__).with_name("fixtures"))
    parser.add_argument("--json-out", type=Path, help="defaults to smoke-report.json in the report directory")
    args = parser.parse_args()
    report = evaluate_directory(args.report_dir, args.fixture_dir)
    for name, case in report["cases"].items():
        if "inputError" in case:
            print(f"{name}: {case['inputError']}")
        for check, passed in case["checks"].items():
            print(f"{'PASS' if passed else 'FAIL'}  {name}  {check}")
    print("Manual review still required:")
    for item in MANUAL_CHECKS:
        print(f"  - {item}")
    output = args.json_out or args.report_dir / "smoke-report.json"
    try:
        output.write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    except OSError as error:
        print(f"Cannot write report: {error}", file=sys.stderr)
        return 2
    return 0 if report["automaticPassed"] else 1


if __name__ == "__main__":
    sys.exit(main())
