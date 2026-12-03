"""Replay identical host snapshots against a pinned Atlas planner and this checkout.

Run with Python 3.11+ and the agent-runtime-python dependencies installed.
Use --blind to print paired explanations without version labels for review.
"""
import argparse
import io
import json
import os
from pathlib import Path
import random
import subprocess
import sys
import tempfile
import zipfile

ROOT = Path(__file__).resolve().parents[3]
BASE = "3134e66973cb5642d3dbba21602a3a52e7f5e177"
PACKAGE = Path("agent-runtime-python/src")
DAY = "2026-11-25"
DUE = DAY + "T00:00:00Z"


def need(count, assets, reasons, probe="novel_item", band="watch", priority=0):
    row = dict(skillKey="reading.tfng", priority=priority, priorityBand=band,
               dueAt=DUE, preferredProbe=probe, reasonCodes=reasons, evidenceCount=count)
    if assets is not None:
        row["distinctAssetCount"] = assets
    return row


single = need(1, 1, ["insufficient_evidence", "recent_errors"])
repeated = need(3, 1, ["insufficient_evidence", "recent_errors"])
mixed = need(3, 2, ["recent_errors"], "contrastive_pair", "high", 0.61)
stable = need(6, 3, ["stability_check"], "novel_item", "moderate", 0.30)
legacy = need(2, None, ["review_due"], "same_item_retention")
drill = need(4, 2, ["low_mastery_estimate"], "coach_micro_drill", "high", 0.55)
rewrite = dict(need(4, 3, ["review_due"], "writing_rewrite"), skillKey="writing.task2")
# Synthetic host projections after practice, including a later snapshot of the same skill.
CASES = {
    "空历史": [],
    "单次失误": [single],
    "同材料重复": [repeated],
    "跨材料重复": [mixed],
    "后续稳定性复测": [stable],
    "旧快照": [legacy],
    "多项排序": [rewrite, drill],
}
EXPECTED = {
    "单次失误": ["1 条练习记录", "1 份材料", "还不足", "同类新题"],
    "同材料重复": ["3 条练习记录", "1 份材料", "还不足", "同类新题"],
    "跨材料重复": ["3 条练习记录", "2 份材料", "出现过错误", "对照题"],
    "后续稳定性复测": ["6 条练习记录", "3 份材料", "稳定运用", "同类新题"],
    "旧快照": ["2 条练习记录", "复习时间", "再做一次"],
    "多项排序": ["需要巩固", "短练习"],
}


def run_planner():
    # Import after the worker starts, from the selected historical or current checkout.
    from ielts_agent.planner.study_plan import PlannerRunInput, StudyPlannerOrchestrator
    from ielts_agent.planner.types import PlannerInput, REQUIRED_STUDY_PLANNER_HOST_CAPABILITIES

    class Host:
        def __init__(self, needs):
            self.needs = needs

        def invoke(self, method, params, **context):
            if method == "learning.learner_skill_state":
                return {"needs": self.needs, "states": []}
            if method == "study_plan.create":
                return {"planId": "replay"}
            raise AssertionError(method)

    results = {}
    for label, needs in CASES.items():
        planner = StudyPlannerOrchestrator(Host(needs))
        request = PlannerInput(traceId="replay", userGoal="安排今日练习", availableMinutes=60, planDate=DAY)
        proposal = planner.plan(PlannerRunInput(request, REQUIRED_STUDY_PLANNER_HOST_CAPABILITIES))
        assert proposal.fallback_reason is None, proposal.fallback_reason
        results[label] = proposal.to_wire()
    print(json.dumps(results))


def replay(source):
    env = dict(os.environ, PYTHONPATH=str(source), PYTHONIOENCODING="utf-8")
    data = subprocess.check_output([sys.executable, __file__, "--worker"], env=env)
    return json.loads(data)


def main(blind):
    archive = subprocess.check_output(["git", "archive", "--format=zip", BASE, PACKAGE.as_posix()], cwd=ROOT)
    with tempfile.TemporaryDirectory() as directory:
        with zipfile.ZipFile(io.BytesIO(archive)) as sources:
            sources.extractall(directory)
        baseline = replay(Path(directory) / PACKAGE)
    candidate = replay(ROOT / PACKAGE)
    assert candidate == replay(ROOT / PACKAGE)
    shuffle = random.Random(29)
    for label in CASES:
        original, current = baseline[label], candidate[label]
        assert len(current["items"]) == len(CASES[label])
        for index, item in enumerate(current["items"]):
            before = original["items"][index]["whyText"]
            after = item["whyText"]
            tokens = EXPECTED[label] if index == 0 else ["改写", "复习时间"]
            assert all(token in after for token in tokens), (label, after)
            assert "错了" not in after and "已经掌握" not in after
            if label == "旧快照":
                assert "份材料" not in after
            if label == "后续稳定性复测":
                assert "错误" not in after
            pair = [before, after]
            if blind:
                shuffle.shuffle(pair)
            print(label, *pair, sep="\n  ")
            item["whyText"] = before
        assert current == original, label
        if not current["items"]:
            print(label, "（两版均为空计划）")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--blind", action="store_true")
    parser.add_argument("--worker", action="store_true", help=argparse.SUPPRESS)
    args = parser.parse_args()
    if args.worker:
        run_planner()
    else:
        main(args.blind)
