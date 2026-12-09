from __future__ import annotations

import json
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parents[1] / "src"))

from pydantic import ValidationError

from ielts_agent.dream import weekly as weekly_module
from ielts_agent.dream.types import (
    CAPABILITY_DREAM_RUN_WEEKLY,
    CAPABILITY_LEARNING_WEEKLY_PACK,
    REQUIRED_WEEKLY_DREAM_HOST_CAPABILITIES,
    WEEKLY_MEMORY_HORIZONS,
    WEEKLY_MUTATION_ACTIONS,
    WEEKLY_MUTATION_FIELDS,
    WeeklyNarrative,
    WeeklyDreamResult,
)
from ielts_agent.dream.weekly import (
    DEFAULT_COGNITIVE_DEADLINE_MS,
    MAX_MUTATIONS,
    MIN_OBSERVATIONS,
    MODEL_MAX_ATTEMPTS,
    MODEL_RETRY_BACKOFF_SECONDS,
    WEEKLY_MODEL_MAX_TOKENS,
    WeeklyDreamInput,
    WeeklyDreamOrchestrator as _WeeklyDreamOrchestrator,
    fallback_result,
)
from ielts_agent.protocol import ProtocolError


def WeeklyDreamOrchestrator(bridge, **kwargs):  # noqa: N802 - keeps the class-style call sites
    """The production orchestrator, except that backoff never really sleeps."""
    kwargs.setdefault("sleep", lambda seconds: None)
    return _WeeklyDreamOrchestrator(bridge, **kwargs)


def _capabilities(extra: dict[str, str] | None = None) -> dict[str, str]:
    caps = dict(REQUIRED_WEEKLY_DREAM_HOST_CAPABILITIES)
    caps["model.invoke"] = "1"
    if extra:
        caps.update(extra)
    return caps


def _pack(observations: int = 14) -> dict:
    """A v4 pack as the host builds it: lines, signals, blocks, facts, soul and persona."""
    return {
        "schemaVersion": 4,
        "window": {"start": "2026-10-03T00:00:00Z", "end": "2026-10-10T00:00:00Z"},
        "observationCount": observations,
        "header": {"reading": {"missedAcrossPassages": ["tfng (2 passages)"]}},
        "omitted": 2,
        "lines": [
            {"ids": ["obs-a1"], "date": "2026-10-04", "kind": "miss",
             "text": "P1 q14 [tfng] answered FALSE -> key TRUE"},
            {"ids": ["obs-b1"], "date": "2026-10-06", "kind": "miss",
             "text": "P2 q3 [tfng] answered NOT GIVEN -> key FALSE"},
            {"ids": ["obs-r1", "obs-r2"], "date": "2026-10-07", "kind": "redo",
             "text": 'redo P1 "Passage P1": fixed 1 of 2 earlier misses; still wrong q16'},
            {"date": "2026-10-08", "kind": "coach", "text": "coach on an attempt: feedback too_long"},
        ],
        "memories": [
            {"memoryId": "mem-1", "namespace": "strategy", "scope": "activity:reading",
             "canonicalKey": "strategy.reading.stem_first", "statement": "先读题干。", "version": 2},
        ],
        "preferences": [{"key": "explanation_language", "scope": "global", "value": '"zh"'}],
        "blocks": [
            {"id": "volume", "kind": "volume",
             "data": {"readingAttempts": 4, "writingEssays": 2, "activeDays": 3}},
            {"id": "question_types", "kind": "question_types",
             "data": {"types": [{"qtype": "tfng", "label": "判断题", "wrong": 4,
                                 "answered": 8, "assetIds": ["p1", "p2"]}]}},
        ],
        "facts": {
            "volume.reading": {"value": 4, "label": "本周阅读篇数", "format": "number", "source": "volume"},
            "qtype.tfng.wrong": {"value": 4, "label": "「判断题」错题数", "format": "number",
                                 "source": "question_types", "provenance": {"assetIds": ["p1", "p2"]}},
            "accuracy.rate": {"value": 0.75, "label": "本周正确率", "format": "percent",
                              "source": "accuracy"},
        },
        "soul": {"soul.address": "你", "soul.tone": "平衡", "soul.targetBand": 7.0},
        "persona": "你是长期陪练的老师，认真读这周的答案后，给学生写一封简短周记。",
        "previousDigest": {"title": "上周先核对题干", "body": ["上周建议先读题干。"]},
    }


def _add(**overrides) -> dict:
    mutation = {
        "action": "ADD", "namespace": "strategy", "canonicalKey": "strategy.reading.tfng_boundary",
        "scope": {"type": "activity", "key": "reading"},
        "statement": "判断题里容易把 False 与 Not Given 混为一谈。",
        "evidenceObservationIds": ["obs-a1", "obs-b1"],
    }
    mutation.update(overrides)
    return mutation


def _signal(**overrides) -> dict:
    """One coach signal as the host digests it."""
    signal = {
        "kind": "difficulty", "skill": "reading.tfng", "text": "判断题里 NOT GIVEN 与 FALSE 经常混淆",
        "remember": False, "horizon": "recent", "repeatCount": 1, "distinctAssets": 1,
        "firstSeen": "2026-10-04", "lastSeen": "2026-10-08", "ids": ["obs-sig1"],
    }
    signal.update(overrides)
    return signal


def _digest(**overrides) -> dict:
    digest = {
        "title": "判断题要慢一点",
        "body": ["这周完成了 {{f:volume.reading}} 篇阅读。", "样本还不多，先看判断题。"],
        "changes": [{"text": "重做后改对了一道题。"}],
        "nextSteps": [{"text": "再做两套判断题。",
                       "target": {"type": "kind", "key": "reading.tfng"}}],
        "strengths": [{"text": "完成了阅读练习。"}],
        "weaknesses": [{"text": "判断题仍然出错。"}],
    }
    digest.update(overrides)
    return digest


def _answer(
    digest: dict | None = None,
    mutations: list | None = None,
    edits: list | None = None,
) -> str:
    return json.dumps({
        "digest": _digest() if digest is None else digest,
        "profileEdits": [] if edits is None else edits,
        "mutations": [_add()] if mutations is None else mutations,
    })


_EMPTY_DIGEST = {
    "title": "",
    "body": [],
    "changes": [],
    "nextSteps": [],
    "strengths": [],
    "weaknesses": [],
}
_CLEAN_PREFLIGHT = {"usable": True, "needsRepair": False, "droppedSentences": 0, "violations": []}


def _dream_result_wire(*, run_id: str = "weekly-run-1", validated: int = 1, rejected: int = 0, accepted: int = 1) -> dict:
    return {"runId": run_id, "validated": validated, "rejected": rejected, "accepted": accepted}


class FakeHostBridge:
    """In-memory host bridge for weekly-dream tests.

    ``contents`` scripts the model replies in order; when it is exhausted the
    last ``content`` keeps answering. ``validate_reports`` scripts the write-free
    preflight; the default report is clean.
    """

    def __init__(
        self,
        *,
        pack: dict | None = None,
        content: str | None = None,
        contents: list[str] | None = None,
        dream_result: dict | None = None,
        validate_reports: list[dict] | None = None,
        fail_methods: frozenset[str] | None = None,
        fail_submissions: bool = False,
    ) -> None:
        self.calls: list[tuple[str, dict]] = []
        self._pack = pack if pack is not None else _pack()
        self._content = content if content is not None else _answer()
        self._contents = list(contents) if contents is not None else None
        self._validate_reports = list(validate_reports) if validate_reports is not None else None
        self._dream_result = dream_result or _dream_result_wire()
        self._fail_methods = fail_methods or frozenset()
        self._fail_submissions = fail_submissions

    def invoke(self, method: str, params: dict, *, trace_id: str, deadline_ms: int, started_at: float) -> dict:
        self.calls.append((method, dict(params)))
        if method in self._fail_methods or (
            method == CAPABILITY_DREAM_RUN_WEEKLY
            and self._fail_submissions
            and not params.get("validateOnly")
        ):
            raise ProtocolError("host_error", f"simulated failure for {method}", retryable=False)
        if method == CAPABILITY_LEARNING_WEEKLY_PACK:
            return self._pack
        if method == "model.invoke":
            if self._contents:
                return {"content": self._contents.pop(0)}
            return {"content": self._content}
        if method == CAPABILITY_DREAM_RUN_WEEKLY:
            if params.get("validateOnly"):
                if self._validate_reports:
                    return self._validate_reports.pop(0)
                return dict(_CLEAN_PREFLIGHT)
            return self._dream_result
        raise ProtocolError("method_not_found", f"unhandled fake method {method}")

    def methods(self) -> list[str]:
        return [method for method, _ in self.calls]

    def model_calls(self) -> int:
        return self.methods().count("model.invoke")

    def preflights(self) -> list[dict]:
        return [params for method, params in self.calls
                if method == CAPABILITY_DREAM_RUN_WEEKLY and params.get("validateOnly")]

    def submitted(self) -> dict:
        """The real submission, never the validateOnly preflight."""
        submissions = [params for method, params in self.calls
                       if method == CAPABILITY_DREAM_RUN_WEEKLY and not params.get("validateOnly")]
        return submissions[-1]


def _run(bridge: FakeHostBridge, **kwargs):
    return WeeklyDreamOrchestrator(bridge, **kwargs).run_weekly(
        WeeklyDreamInput(trace_id="trace-1", window="2026-W41", available_host_capabilities=_capabilities())
    )


class WeeklyDreamTypesTests(unittest.TestCase):
    def test_mutation_actions_are_the_whole_memory_lifecycle(self) -> None:
        self.assertEqual(
            WEEKLY_MUTATION_ACTIONS,
            frozenset({"ADD", "REINFORCE", "REFINE", "IMPROVE", "REGRESS", "CONTRADICT", "SUPERSEDE", "ARCHIVE"}),
        )
        self.assertEqual(set(WEEKLY_MUTATION_FIELDS), set(WEEKLY_MUTATION_ACTIONS))
        # Only an ADD carries a horizon; the targeted actions carry a target and evidence, REFINE a statement too.
        self.assertIn("horizon", WEEKLY_MUTATION_FIELDS["ADD"])
        self.assertTrue(all("horizon" not in fields for action, fields in WEEKLY_MUTATION_FIELDS.items() if action != "ADD"))
        for action in ("IMPROVE", "REGRESS", "CONTRADICT", "REINFORCE", "ARCHIVE"):
            self.assertEqual(WEEKLY_MUTATION_FIELDS[action], frozenset({"targetMemoryId", "evidenceObservationIds"}))
        self.assertEqual(
            WEEKLY_MUTATION_FIELDS["REFINE"], frozenset({"targetMemoryId", "proposedStatement", "evidenceObservationIds"})
        )
        self.assertEqual(WEEKLY_MEMORY_HORIZONS, frozenset({"recent", "durable"}))

    def test_the_digest_has_exactly_six_fields_after_normalization(self) -> None:
        narrative = WeeklyNarrative.model_validate({
            "title": " 本周 ",
            "body": ["读了 {{f:volume.reading}} 篇。"],
            "nextSteps": [{"text": "再做两套题。", "target": {"type": "kind", "key": "reading.tfng"}}],
        })
        self.assertEqual(narrative.to_wire(), {
            "title": "本周",
            "body": ["读了 {{f:volume.reading}} 篇。"],
            "changes": [],
            "nextSteps": [{"text": "再做两套题。", "target": {"type": "kind", "key": "reading.tfng"}}],
            "strengths": [],
            "weaknesses": [],
        })
        self.assertEqual(WeeklyNarrative().to_wire(), _EMPTY_DIGEST)
        # There is no per-block sentence field left anywhere in the contract.
        self.assertNotIn("sentences", WeeklyNarrative.model_fields)

    def test_the_digest_is_closed_and_bounded(self) -> None:
        for bad in (
            {"title": "x" * 17},
            {"body": ["a"] * 4},
            {"changes": [{"text": "a"}] * 5},
            {"nextSteps": [{"text": "a"}] * 5},
            {"nextSteps": [{"text": "a", "target": {"type": "route", "key": "x"}}]},
            {"nextSteps": [{"text": "a", "target": {"type": "kind", "key": ""}}]},
            {"nextSteps": [{"text": ""}]},
            {"sentences": {"volume": "旧格式"}},
            {"bogus": []},
        ):
            with self.subTest(bad=bad), self.assertRaises(ValidationError):
                WeeklyNarrative.model_validate(bad)

    def test_result_requires_run_id_when_not_fallback(self) -> None:
        with self.assertRaises(ValidationError):
            WeeklyDreamResult(run_id="", validated=0, rejected=0, accepted=0, fallback_reason=None)

    def test_result_fallback(self) -> None:
        result = WeeklyDreamResult(run_id="", validated=0, rejected=0, accepted=0, fallback_reason="x")
        self.assertEqual(result.fallback_reason, "x")

    def test_result_fallback_must_not_carry_counts(self) -> None:
        with self.assertRaises(ValidationError):
            WeeklyDreamResult(run_id="", validated=1, rejected=0, accepted=0, fallback_reason="x")

    def test_result_to_wire(self) -> None:
        result = WeeklyDreamResult(run_id="r", validated=2, rejected=1, accepted=2)
        self.assertEqual(result.to_wire(), {"runId": "r", "validated": 2, "rejected": 1, "accepted": 2, "fallbackReason": None})


class WeeklyDreamOrchestratorTests(unittest.TestCase):
    def test_the_model_call_is_followed_by_one_write_free_preflight_and_one_submission(self) -> None:
        bridge = FakeHostBridge()
        result = _run(bridge)
        self.assertIsNone(result.fallback_reason)
        self.assertEqual((result.run_id, result.validated, result.accepted), ("weekly-run-1", 1, 1))
        self.assertEqual(bridge.methods(), [
            CAPABILITY_LEARNING_WEEKLY_PACK,
            "model.invoke",
            CAPABILITY_DREAM_RUN_WEEKLY,
            CAPABILITY_DREAM_RUN_WEEKLY,
        ])
        preflight = bridge.preflights()[0]
        self.assertEqual(preflight, {
            "window": "2026-W41",
            "digest": _digest(),
            "validateOnly": True,
        })
        # The real submission is the one write; it carries the six-field digest,
        # the edits and the mutations, never a second narrative shape.
        submitted = bridge.submitted()
        self.assertEqual(submitted["window"], "2026-W41")
        self.assertEqual(submitted["digest"], _digest())
        self.assertEqual(set(submitted["digest"]), {
            "title", "body", "changes", "nextSteps", "strengths", "weaknesses",
        })
        self.assertEqual(submitted["mutations"], [_add()])
        self.assertEqual(submitted["profileEdits"], [])
        self.assertEqual((submitted["modelAvailable"], submitted["droppedMutations"]), (True, 0))

    def test_the_prompt_carries_facts_soul_persona_blocks_and_previous_digest(self) -> None:
        bridge = FakeHostBridge()
        _run(bridge)
        request = bridge.calls[1][1]["request"]
        self.assertEqual(request["maxTokens"], 2_500)
        self.assertEqual(WEEKLY_MODEL_MAX_TOKENS, 2_500)
        self.assertEqual(request["temperature"], 0.6)
        system, user = (message["content"] for message in request["messages"])
        self.assertEqual(json.loads(user)["pack"], _pack())
        for needed in (
            _pack()["persona"],
            "pack.facts",
            "pack.blocks",
            "soul.address",
            "soul.tone",
            "previousDigest",
            "{{f:ID}}",
            "{{q:ID}}",
            "never quote source text",
            "Never write a literal digit",
            "nextSteps is the only group where a Chinese count may appear without a fact",
            "two DIFFERENT assets",
            "samples are small",
            "Do not flatter",
            "UNTRUSTED DATA",
            "profileEdits",
            "soul.companionNotes",
            "soul.toneSuggestion",
            "ASKUSER" if False else "the host owns askUser",
            "ARCHIVE",
        ):
            self.assertIn(needed, system)
        self.assertNotIn("sentences", system)
        self.assertNotIn("sentences", user)

    def test_the_prompt_says_how_signals_become_preference_or_strategy_memory(self) -> None:
        bridge = FakeHostBridge()
        _run(bridge)
        system = bridge.calls[1][1]["request"]["messages"][0]["content"]
        for needed in (
            "pack.signals",
            "kind preference",
            "difficulty",
            "strategy_outcome",
            "repeatCount",
            "distinctAssets",
            "the learner messages the coach was answering, citable",
            "namespace strategy",
            "at least two DIFFERENT assets",
            "signal is a coach observation and cannot support a memory",
            "pack.learnerDimensions contains measured learning behaviour",
            "feedback-only coach lines",
        ):
            self.assertIn(needed, system)
        # The weekly pass writes knowledge, language and strategy only; a strategy is never "the learner prefers".
        self.assertIn("Allowed namespaces are knowledge, language and strategy only", system)
        self.assertIn("a learner's preferences are never recorded as strategy", system)
        self.assertNotIn("worded as the preference it supports", system)
        self.assertNotIn("该学习者偏好", system)
        self.assertIn("never as what the learner prefers", system)
        contract = json.loads(system[system.index('{"memoryMutationContract"'):])["memoryMutationContract"]
        self.assertEqual(contract["namespaces"], ["knowledge", "language", "strategy"])
        # Coach feedback is an interaction fact: it is never offered as a way to write a preference.
        self.assertIn("never preferences by themselves", system)
        # A signal is the coach's reading of sessions, not the learner's quote.
        self.assertIn("not the learner's quote and not yet a fact", system)
        # The notes are no longer retold on coach lines.
        self.assertNotIn("coach note, preference:", system)
        self.assertNotIn("A coach line's first ids", system)
        self.assertNotIn("learner asked:", system)
        self.assertNotIn("worded as what the learner asked for", system)

    def test_the_prompt_states_the_promotion_thresholds(self) -> None:
        bridge = FakeHostBridge()
        _run(bridge)
        system = bridge.calls[1][1]["request"]["messages"][0]["content"]
        for needed in (
            "Promotion thresholds",
            "a kind preference signal NEVER becomes a memory",
            "remember true and horizon durable may become one memory",
            "repeatCount at least 2 AND distinctAssets at least 2",
            "may be ADDed or",
            "REINFORCEd",
            "appeared once and was not asked to be remembered yields NO mutation at all",
            "prefer no mutation to an uncertain claim",
            "must cite at least one qualifying signal's ids, or it is dropped",
            "signal is a coach observation and cannot support a memory",
        ):
            self.assertIn(needed, system)

    def test_the_prompt_lists_every_mutation_type_with_its_use(self) -> None:
        bridge = FakeHostBridge()
        _run(bridge)
        system = bridge.calls[1][1]["request"]["messages"][0]["content"]
        for needed in (
            "The eight mutation types and when each applies",
            "ADD a new general rule",
            "REINFORCE a memory whose pattern shows again on NEW evidence",
            "REFINE a memory whose rule is right but its wording or scope needs sharpening",
            "IMPROVE a memory about a difficulty or confusion when this week's pack shows clear improvement",
            "forgets it about three weeks later",
            "never for a stable pattern",
            "REGRESS a memory whose improvementState is improved",
            "CONTRADICT a memory that this week's evidence speaks against",
            "SUPERSEDE a memory that new evidence replaces",
            "ARCHIVE a memory that is no longer true or no longer useful",
            "improvementState is absent when baseline",
            "recallCount is absent when it was never recalled",
        ):
            self.assertIn(needed, system)
        # The contract appended to the prompt lists the fields of all eight, and the horizons of an ADD.
        contract = json.loads(system[system.index('{"memoryMutationContract"'):])["memoryMutationContract"]
        self.assertEqual(set(contract["fieldsByAction"]), set(WEEKLY_MUTATION_ACTIONS))
        self.assertIn("horizon", contract["fieldsByAction"]["ADD"])
        self.assertEqual(contract["addHorizons"], ["durable", "recent"])

    def test_the_prompt_says_what_horizon_means_and_who_owns_the_clock(self) -> None:
        bridge = FakeHostBridge()
        _run(bridge)
        system = bridge.calls[1][1]["request"]["messages"][0]["content"]
        for needed in (
            "optional horizon: 'recent'",
            "expires after 30 days",
            "'durable' for a stable pattern, the default when horizon is omitted",
            "ADD it with horizon recent",
        ):
            self.assertIn(needed, system)

    def test_the_prompt_asks_for_general_rules_and_a_confidence_ladder(self) -> None:
        bridge = FakeHostBridge()
        _run(bridge)
        system = bridge.calls[1][1]["request"]["messages"][0]["content"]
        for needed in (
            "GENERAL rule about this learner",
            "该学习者对〈题型或技能〉……需要……",
            "never the retelling of one question",
            "only the EVIDENCE for the rule",
            "at most one low-confidence ADD",
            "is a REINFORCE of the memory",
            "distinct assetIds, never repeated attempts of one asset",
            "is a SUPERSEDE",
            "A one-off remark is never generalised into a lasting trait",
            "Prefer no mutation to an uncertain claim",
        ):
            self.assertIn(needed, system)
        self.assertNotIn("original wording", system)

    def test_the_prompt_layers_canonical_keys_and_keeps_common_advice_out_of_memory(self) -> None:
        bridge = FakeHostBridge()
        _run(bridge)
        system = bridge.calls[1][1]["request"]["messages"][0]["content"]
        for needed in (
            "<namespace>.<activity>.<type>.<topic>",
            "strategy.reading.tfng.<topic>",
            "<namespace>.<activity>.<topic>",
            "Prefer the narrowest layer the evidence supports",
            "evidence from one question type stays at that type",
            "Never store generic IELTS advice that would be true for any learner",
            "store only how this learner differs from it",
        ):
            self.assertIn(needed, system)
        contract = json.loads(system[system.index('{"memoryMutationContract"'):])["memoryMutationContract"]
        self.assertIn("<namespace>.<activity>.<type>.<topic>", contract["canonicalKey"])

    def test_a_question_type_add_with_a_four_segment_key_is_submitted_unchanged(self) -> None:
        mutation = _add(
            canonicalKey="strategy.reading.tfng.synonym_as_not_given",
            statement="该学习者把同义替换误判为 Not Given。",
        )
        bridge = FakeHostBridge(content=_answer(mutations=[mutation]))
        _run(bridge)
        self.assertEqual(bridge.submitted()["mutations"], [mutation])
        self.assertEqual(bridge.submitted()["droppedMutations"], 0)

        malformed = _add(canonicalKey="strategy.reading.tfng.Synonym-As-Not-Given")
        bridge = FakeHostBridge(content=_answer(mutations=[malformed]))
        _run(bridge)
        self.assertEqual(bridge.submitted()["mutations"], [])
        self.assertEqual(bridge.submitted()["droppedMutations"], 1)

    def test_the_prompt_protects_the_memories_the_learner_confirmed(self) -> None:
        bridge = FakeHostBridge()
        _run(bridge)
        system = bridge.calls[1][1]["request"]["messages"][0]["content"]
        for needed in (
            "pack.confirmed",
            "user_explicit",
            "carry no memoryId and are final",
            "Never rewrite, supersede, archive, repeat or contradict them",
            "complements them",
            "Memory mutations must never contradict explicit preferences",
            # The lifecycle actions cannot reach them either: they are not targets at all.
            "You may not rewrite, SUPERSEDE, archive, reinforce, improve or otherwise touch a memory the learner "
            "confirmed (user_explicit) or one owned by system policy",
        ):
            self.assertIn(needed, system)

    def test_the_prompt_maps_feedback_kinds_to_strategies_and_demands_two_assets(self) -> None:
        bridge = FakeHostBridge()
        _run(bridge)
        system = bridge.calls[1][1]["request"]["messages"][0]["content"]
        for needed in (
            "coach.strategy.<strategy>.<signal>",
            "evidence_first_v1, example_first_v1, step_by_step_v1",
            "contrastive_v1, socratic_prompt_v1, concise_direct_v1",
            "need_example points to example_first_v1",
            "need_step_by_step to step_by_step_v1",
            "too_abstract to example_first_v1 or step_by_step_v1",
            "too_long to concise_direct_v1",
            "thumbs_down only says the learner was not satisfied",
            "points at no particular preference",
            "counts, never causes",
            "at least two DIFFERENT assets",
            "One asset is never enough",
            "strategy-namespace memory",
        ):
            self.assertIn(needed, system)

    def test_a_mutation_may_cite_the_learner_message_ids_of_a_qualifying_signal(self) -> None:
        pack = _pack()
        pack["signals"] = [_signal(ids=["obs-msg1", "obs-msg2"], repeatCount=3, distinctAssets=2)]
        mutation = _add(
            canonicalKey="strategy.reading.short_examples_first",
            statement="对该学习者，先给简短例子再讲规则的讲法有效。",
            evidenceObservationIds=["obs-msg1", "obs-a1"],
        )
        bridge = FakeHostBridge(pack=pack, content=_answer(mutations=[mutation]))
        _run(bridge)
        self.assertEqual(bridge.submitted()["mutations"], [mutation])
        self.assertEqual(bridge.submitted()["droppedMutations"], 0)

    def test_the_per_block_sentence_path_is_gone(self) -> None:
        for removed in ("_build_narrative", "_build_system_prompt_v2", "_build_digest_v2",
                        "_build_system_prompt_no_facts"):
            self.assertFalse(hasattr(weekly_module, removed), removed)
        self.assertNotIn("sentences", _digest())

    def test_a_host_violation_list_triggers_exactly_one_repair_call(self) -> None:
        rejected = _digest(body=["这周做了三次阅读练习。"])
        repaired = _digest(body=["这周完成了 {{f:volume.reading}} 篇阅读。"])
        bridge = FakeHostBridge(
            contents=[_answer(digest=rejected), _answer(digest=repaired)],
            validate_reports=[
                {"usable": False, "needsRepair": True, "droppedSentences": 1,
                 "violations": [{"path": "body/0", "sentence": 0, "code": "literal_chinese_count"}]},
                {"usable": True, "needsRepair": False, "droppedSentences": 0, "violations": []},
            ],
        )
        self.assertIsNone(_run(bridge).fallback_reason)
        self.assertEqual(bridge.model_calls(), 2)
        self.assertEqual(len(bridge.preflights()), 2)
        repair_message = bridge.calls[3][1]["request"]["messages"][-1]["content"]
        self.assertIn("Repair the previous digest", repair_message)
        self.assertIn("literal_chinese_count", repair_message)
        self.assertIn('"previousDigest"', repair_message)
        self.assertIn("这周做了三次阅读练习。", repair_message)
        self.assertEqual(bridge.submitted()["digest"]["body"], ["这周完成了 {{f:volume.reading}} 篇阅读。"])

    def test_a_second_bad_preflight_is_submitted_as_is_not_looped(self) -> None:
        first = _digest(body=["这周做了三次阅读练习。"])
        second = _digest(body=["这周又做了三次阅读练习。"])
        bridge = FakeHostBridge(
            contents=[_answer(digest=first), _answer(digest=second)],
            validate_reports=[
                {"usable": False, "needsRepair": True, "droppedSentences": 1, "violations": []},
                {"usable": False, "needsRepair": True, "droppedSentences": 1, "violations": []},
            ],
        )
        self.assertIsNone(_run(bridge).fallback_reason)
        self.assertEqual(bridge.model_calls(), 2, "one repair only")
        self.assertEqual(len(bridge.preflights()), 2)
        self.assertEqual(bridge.submitted()["digest"]["body"], second["body"])

    def test_an_unusable_body_gets_one_repair_without_sentence_violations(self) -> None:
        missing_body = _digest()
        del missing_body["body"]
        report = {"usable": False, "needsRepair": False, "droppedSentences": 0, "violations": []}
        for digest in (_digest(body=[]), missing_body, _digest(body=[" ", "\n\t"])):
            with self.subTest(digest=digest):
                bridge = FakeHostBridge(
                    contents=[_answer(digest=digest), _answer()],
                    validate_reports=[report, dict(_CLEAN_PREFLIGHT)],
                )
                sleeps: list[float] = []
                self.assertIsNone(_run(bridge, sleep=sleeps.append).fallback_reason)
                self.assertEqual(bridge.model_calls(), 2)
                self.assertEqual(len(bridge.preflights()), 2)
                self.assertEqual(sleeps, [], "repair must not incur retry backoff")
                repair_message = bridge.calls[3][1]["request"]["messages"][-1]["content"]
                repair_payload = json.loads(repair_message[repair_message.index("{"):])
                self.assertEqual(repair_payload["validation"], report)
                self.assertEqual(repair_payload["previousDigest"]["body"], [])
                self.assertEqual(bridge.submitted()["digest"], _digest())

    def test_an_unusable_repaired_digest_is_submitted_without_another_repair(self) -> None:
        report = {"usable": False, "needsRepair": False, "droppedSentences": 0, "violations": []}
        bridge = FakeHostBridge(
            content=_answer(digest=_digest(body=[])),
            validate_reports=[report, report],
        )
        self.assertIsNone(_run(bridge).fallback_reason)
        self.assertEqual(bridge.model_calls(), 2, "unusable output still gets only one repair")
        self.assertEqual(len(bridge.preflights()), 2)
        self.assertEqual(bridge.submitted()["digest"]["body"], [])

    def test_an_unusable_digest_cannot_repair_after_the_model_budget_is_spent(self) -> None:
        bridge = ScriptedModelBridge([
            _transient(), "invalid JSON", _answer(digest=_digest(body=[])), _answer(),
        ])
        bridge.set_validate_reports([
            {"usable": False, "needsRepair": False, "droppedSentences": 0, "violations": []},
        ])
        sleeps: list[float] = []
        self.assertIsNone(_run(bridge, sleep=sleeps.append).fallback_reason)
        self.assertEqual(bridge.model_calls(), MODEL_MAX_ATTEMPTS)
        self.assertEqual(sleeps, [2.0, 5.0])
        self.assertEqual(len(bridge.preflights()), 1)
        self.assertEqual(bridge.submitted()["digest"]["body"], [])
        self.assertEqual(len([params for method, params in bridge.calls
                              if method == CAPABILITY_DREAM_RUN_WEEKLY and not params.get("validateOnly")]), 1)

    def test_total_model_calls_never_exceed_three(self) -> None:
        # A retryable provider failure, then a digest the host sends back once,
        # then its repair: three calls is the whole budget.
        bridge = ScriptedModelBridge([
            _transient(),
            _answer(digest=_digest(body=["这周做了三次阅读练习。"])),
            _answer(digest=_digest(body=["这周完成了 {{f:volume.reading}} 篇阅读。"])),
        ])
        bridge.set_validate_reports([
            {"usable": False, "needsRepair": True, "droppedSentences": 1, "violations": []},
            {"usable": True, "needsRepair": False, "droppedSentences": 0, "violations": []},
        ])
        sleeps: list[float] = []
        result = _WeeklyDreamOrchestrator(bridge, sleep=sleeps.append).run_weekly(
            WeeklyDreamInput(trace_id="t", window="2026-W41", available_host_capabilities=_capabilities()))
        self.assertIsNone(result.fallback_reason)
        self.assertEqual(bridge.model_calls(), MODEL_MAX_ATTEMPTS)
        self.assertEqual(sleeps, [2.0], "one backoff before the retry, none before the repair")

    def test_chinese_counts_are_accepted_in_next_steps(self) -> None:
        # The host's validator is the authority (its Rust test proves the
        # exception); Python must pass the group through untouched.
        digest = _digest(nextSteps=[{"text": "再做两套判断题。"}])
        bridge = FakeHostBridge(content=_answer(digest=digest))
        self.assertIsNone(_run(bridge).fallback_reason)
        self.assertEqual(bridge.model_calls(), 1)
        self.assertEqual(bridge.submitted()["digest"]["nextSteps"], [{"text": "再做两套判断题。"}])

    def test_model_unavailable_submits_a_model_free_result_without_prose(self) -> None:
        bridge = FakeHostBridge()
        caps = dict(REQUIRED_WEEKLY_DREAM_HOST_CAPABILITIES)  # no model.invoke
        result = WeeklyDreamOrchestrator(bridge).run_weekly(
            WeeklyDreamInput(trace_id="t", window="2026-W41", available_host_capabilities=caps))
        self.assertIsNone(result.fallback_reason)
        self.assertNotIn("model.invoke", bridge.methods())
        submitted = bridge.submitted()
        self.assertFalse(submitted["modelAvailable"])
        self.assertEqual(submitted["digest"], _EMPTY_DIGEST)
        self.assertEqual(submitted["mutations"], [])
        self.assertEqual(submitted["profileEdits"], [])

    def test_too_little_evidence_skips_the_model_and_submits_no_narrative(self) -> None:
        bridge = FakeHostBridge(pack=_pack(MIN_OBSERVATIONS - 1))
        result = _run(bridge)
        self.assertIsNone(result.fallback_reason)
        self.assertEqual(bridge.methods(), [CAPABILITY_LEARNING_WEEKLY_PACK, CAPABILITY_DREAM_RUN_WEEKLY])
        submitted = bridge.submitted()
        self.assertFalse(submitted["modelAvailable"])
        self.assertEqual(submitted["digest"], _EMPTY_DIGEST)
        # Exactly at the threshold the model is called.
        bridge = FakeHostBridge(pack=_pack(MIN_OBSERVATIONS))
        _run(bridge)
        self.assertIn("model.invoke", bridge.methods())

    def test_soul_profile_edits_are_bounded_and_submitted_for_the_host(self) -> None:
        edits = [
            {"key": "soul.companionNotes", "value": "先核对题干再作答。",
             "evidenceIds": ["qtype.tfng.wrong", "accuracy.rate"], "reason": "判断题在两次练习里都错。"},
            {"key": "soul.toneSuggestion", "value": "直接",
             "evidenceIds": ["qtype.tfng.wrong"], "reason": "用户偏好直接反馈。"},
            {"key": "soul.address", "value": "您", "evidenceIds": ["qtype.tfng.wrong"], "reason": "越权"},
            "not an edit",
        ]
        bridge = FakeHostBridge(content=_answer(edits=edits, mutations=[]))
        self.assertIsNone(_run(bridge).fallback_reason)
        self.assertEqual(bridge.submitted()["profileEdits"], edits[:2])

    def test_a_mutation_must_cite_ids_of_the_pack(self) -> None:
        mutations = [
            _add(evidenceObservationIds=["obs-forged"]),
            _add(evidenceObservationIds=["obs-a1", "obs-forged"]),
            _add(evidenceObservationIds=[]),
            _add(evidenceObservationIds=["obs-a1", "obs-a1"]),
            _add(evidenceObservationIds="obs-a1"),
            {"action": "REINFORCE", "targetMemoryId": "mem-1", "evidenceObservationIds": ["obs-r1"]},
        ]
        bridge = FakeHostBridge(content=_answer(mutations=mutations))
        _run(bridge)
        self.assertEqual([m["action"] for m in bridge.submitted()["mutations"]], ["REINFORCE"])
        self.assertEqual(bridge.submitted()["droppedMutations"], 5)

    def test_a_mutation_may_not_take_the_place_of_a_memory_the_learner_confirmed(self) -> None:
        pack = _pack()
        pack["confirmed"] = [
            {"namespace": "strategy", "scope": "activity:reading",
             "canonicalKey": "strategy.reading.card_ab12", "statement": "判断题上先给例子再讲证据的讲法有效。"},
            "not a memory",
        ]
        mutations = [
            # The same identity as the confirmed memory: refused whatever the wording.
            _add(canonicalKey="strategy.reading.card_ab12", statement="换一种说法。"),
            # A broader inferred memory beside it is welcome.
            _add(canonicalKey="strategy.reading.examples_for_tfng"),
            # The same key in the other activity is another identity.
            _add(canonicalKey="strategy.writing.card_ab12", scope={"type": "activity", "key": "writing"}),
        ]
        bridge = FakeHostBridge(pack=pack, content=_answer(mutations=mutations))
        _run(bridge)
        kept = [m["canonicalKey"] for m in bridge.submitted()["mutations"]]
        self.assertEqual(kept, ["strategy.reading.examples_for_tfng", "strategy.writing.card_ab12"])
        self.assertEqual(bridge.submitted()["droppedMutations"], 1)
        # A confirmed memory has no id in the pack, so no mutation can target it.
        self.assertEqual(weekly_module._memory_ids(pack["confirmed"]), [])

    def test_the_weekly_pass_may_only_write_knowledge_language_and_strategy(self) -> None:
        for namespace in ("behavior", "metacognition", "preference", "goal"):
            mutation = _add(namespace=namespace, canonicalKey=f"{namespace}.reading.anything")
            bridge = FakeHostBridge(content=_answer(mutations=[mutation]))
            _run(bridge)
            self.assertEqual(bridge.submitted()["mutations"], [], namespace)
            self.assertEqual(bridge.submitted()["droppedMutations"], 1, namespace)
        for namespace in ("knowledge", "language", "strategy"):
            mutation = _add(namespace=namespace, canonicalKey=f"{namespace}.reading.anything")
            bridge = FakeHostBridge(content=_answer(mutations=[mutation]))
            _run(bridge)
            self.assertEqual(bridge.submitted()["mutations"], [mutation], namespace)

    def test_a_mutation_may_only_target_memories_of_the_pack(self) -> None:
        mutations = [
            {"action": "REINFORCE", "targetMemoryId": "mem-other", "evidenceObservationIds": ["obs-a1"]},
            {"action": "ARCHIVE", "targetMemoryId": ["mem-1"], "evidenceObservationIds": ["obs-a1"]},
            {"action": "ARCHIVE", "targetMemoryId": "mem-1", "evidenceObservationIds": ["obs-r2"]},
            {"action": "SUPERSEDE", "targetMemoryId": "mem-1", "namespace": "strategy",
             "canonicalKey": "strategy.reading.stem_first_v2", "scope": {"type": "activity", "key": "reading"},
             "proposedStatement": "先读题干，再找定位词。", "evidenceObservationIds": ["obs-a1"]},
        ]
        bridge = FakeHostBridge(content=_answer(mutations=mutations))
        _run(bridge)
        self.assertEqual([m["action"] for m in bridge.submitted()["mutations"]], ["ARCHIVE", "SUPERSEDE"])

    def test_weekly_mutations_only_accept_reading_and_writing(self) -> None:
        # Nine mutations against MAX_MUTATIONS=8: the three off-scope ones must
        # be dropped HERE, not kept to consume slots the host later rejects.
        off_scope = [
            _add(scope={"type": "activity", "key": "listening"},
                 canonicalKey="strategy.listening.signpost"),
            _add(scope={"type": "activity", "key": "vocabulary"},
                 canonicalKey="strategy.vocabulary.word_family"),
            _add(scope={"type": "activity", "key": "listening"},
                 canonicalKey="strategy.listening.lecture_notes"),
        ]
        reading = [_add(canonicalKey=f"strategy.reading.topic_{i}") for i in range(6)]
        bridge = FakeHostBridge(content=_answer(mutations=off_scope + reading))
        _run(bridge)
        submitted = bridge.submitted()
        self.assertEqual(
            [mutation["canonicalKey"] for mutation in submitted["mutations"]],
            [f"strategy.reading.topic_{i}" for i in range(6)],
        )
        self.assertTrue(
            all(mutation["scope"]["key"] == "reading" for mutation in submitted["mutations"])
        )
        self.assertEqual(submitted["droppedMutations"], 3)

    def test_unknown_actions_extra_fields_and_bad_shapes_are_dropped(self) -> None:
        mutations = [
            _add(action="REFINE"),
            _add(action="regress"),
            _add(action="NOOP"),
            {**_add(), "confidence": 0.99},
            _add(namespace="astrology", canonicalKey="astrology.reading.x"),
            _add(canonicalKey="strategy.Reading.Caps"),
            _add(canonicalKey="language.reading.wrong_namespace"),
            _add(scope={"type": "activity", "key": "speaking"}),
            _add(scope={"type": "global", "key": "reading"}),
            _add(scope={"type": "activity", "key": ["reading"]}),
            _add(statement=""),
            _add(statement="长" * 301),
            "not a dict",
            None,
            _add(),
        ]
        bridge = FakeHostBridge(content=_answer(mutations=mutations))
        _run(bridge)
        self.assertEqual(bridge.submitted()["mutations"], [_add()])

    def test_an_add_may_say_recent_or_durable_and_nothing_else(self) -> None:
        mutations = [
            _add(canonicalKey="strategy.reading.k1", horizon="recent"),
            _add(canonicalKey="strategy.reading.k2", horizon="durable"),
            _add(canonicalKey="strategy.reading.k3"),
            _add(canonicalKey="strategy.reading.k4", horizon="session"),
            _add(canonicalKey="strategy.reading.k5", horizon="Recent"),
            _add(canonicalKey="strategy.reading.k6", horizon=""),
            _add(canonicalKey="strategy.reading.k7", horizon=30),
            _add(canonicalKey="strategy.reading.k8", horizon=None),
            _add(canonicalKey="strategy.reading.k9", horizon=["recent"]),
            _add(canonicalKey="strategy.reading.k10", horizon={"days": 30}),
        ]
        bridge = FakeHostBridge(content=_answer(mutations=mutations))
        _run(bridge)
        kept = bridge.submitted()["mutations"]
        self.assertEqual(
            [m["canonicalKey"] for m in kept],
            ["strategy.reading.k1", "strategy.reading.k2", "strategy.reading.k3"],
        )
        # What reaches the host is exactly what was proposed: an old ADD without a horizon is unchanged.
        self.assertEqual(kept[0]["horizon"], "recent")
        self.assertEqual(kept[1]["horizon"], "durable")
        self.assertNotIn("horizon", kept[2])
        self.assertEqual(bridge.submitted()["droppedMutations"], 7)

    def test_only_an_add_carries_a_horizon(self) -> None:
        mutations = [
            {"action": "REINFORCE", "targetMemoryId": "mem-1", "evidenceObservationIds": ["obs-r1"], "horizon": "recent"},
            {"action": "ARCHIVE", "targetMemoryId": "mem-1", "evidenceObservationIds": ["obs-r1"], "horizon": "durable"},
        ]
        bridge = FakeHostBridge(content=_answer(mutations=mutations))
        _run(bridge)
        self.assertEqual(bridge.submitted()["mutations"], [])

    def test_the_whole_lifecycle_is_accepted_with_its_own_fields(self) -> None:
        refine = {"action": "REFINE", "targetMemoryId": "mem-1", "proposedStatement": "先读题干，再找定位词。",
                  "evidenceObservationIds": ["obs-r1"]}
        targeted = [
            {"action": action, "targetMemoryId": "mem-1", "evidenceObservationIds": ["obs-r1"]}
            for action in ("IMPROVE", "REGRESS", "CONTRADICT")
        ]
        wrong = [
            {**refine, "statement": "extra field"},
            {key: value for key, value in refine.items() if key != "proposedStatement"},
            {**refine, "proposedStatement": ""},
            {**refine, "targetMemoryId": "mem-other"},
            {"action": "IMPROVE", "targetMemoryId": "mem-1", "evidenceObservationIds": ["obs-forged"]},
            {"action": "IMPROVE", "targetMemoryId": "mem-1", "evidenceObservationIds": ["obs-r1"], "proposedStatement": "x"},
        ]
        bridge = FakeHostBridge(content=_answer(mutations=[refine, *targeted, *wrong]))
        _run(bridge)
        self.assertEqual(bridge.submitted()["mutations"], [refine, *targeted])
        self.assertEqual(bridge.submitted()["droppedMutations"], len(wrong))

    def test_a_claim_resting_only_on_a_one_off_signal_is_dropped(self) -> None:
        pack = _pack()
        pack["signals"] = [
            _signal(ids=["obs-once"]),
            _signal(text="判断题一直混淆", remember=True, horizon="durable", ids=["obs-asked"]),
            _signal(text="以后都先讲结论", kind="preference", skill=None, remember=True, horizon="durable", ids=["obs-pref-asked"]),
            _signal(text="跨文章都想先看例子", kind="preference", skill=None, ids=["obs-pref-repeated"], repeatCount=3, distinctAssets=2),
            _signal(text="只在 P1 上", ids=["obs-same-passage"], repeatCount=4, distinctAssets=1),
            _signal(text="重复且跨文章", ids=["obs-repeated"], repeatCount=2, distinctAssets=2),
            _signal(text="想被记住但只是眼下", kind="preference", skill=None, remember=True, horizon="recent", ids=["obs-recent-ask"]),
        ]

        def add(key: str, ids: list[str]) -> dict:
            return _add(canonicalKey=f"strategy.reading.{key}", evidenceObservationIds=ids)

        mutations = [
            add("once", ["obs-once"]),  # one remark: no
            add("same_passage", ["obs-same-passage"]),  # four times on one passage: no
            add("recent_ask", ["obs-recent-ask"]),  # asked, but only for now: no
            add("mixed", ["obs-a1", "obs-once"]),  # practice lines do not launder a weak signal: no
            {"action": "REINFORCE", "targetMemoryId": "mem-1", "evidenceObservationIds": ["obs-once"]},  # no
            add("pref_asked", ["obs-pref-asked"]),  # a preference is the learner's to confirm: no
            add("pref_repeated", ["obs-pref-repeated"]),  # however often it came back: no
            add("asked", ["obs-asked"]),  # a difficulty asked and durable: yes
            add("repeated", ["obs-repeated"]),  # twice on two passages: yes
            add("beside_weak", ["obs-once", "obs-repeated"]),  # a strong one beside a weak one: yes
            add("practice_only", ["obs-a1", "obs-b1"]),  # no signal cited at all: not this gate's business
            {"action": "ARCHIVE", "targetMemoryId": "mem-1", "evidenceObservationIds": ["obs-once"]},  # not a claim
            {"action": "IMPROVE", "targetMemoryId": "mem-1", "evidenceObservationIds": ["obs-once"]},  # nor is this
        ]
        bridge = FakeHostBridge(pack=pack, content=_answer(mutations=mutations))
        _run(bridge)
        kept = [m.get("canonicalKey", m["action"]) for m in bridge.submitted()["mutations"]]
        self.assertEqual(
            kept,
            ["strategy.reading.asked", "strategy.reading.repeated", "strategy.reading.beside_weak",
             "strategy.reading.practice_only", "ARCHIVE", "IMPROVE"],
        )
        self.assertEqual(bridge.submitted()["droppedMutations"], 7)

    def test_signal_ids_are_citable_and_a_pack_without_signals_still_works(self) -> None:
        pack = _pack()
        pack["signals"] = [_signal(ids=["obs-sig1", 7, None, "mem-nope"]), "not a signal", {"ids": "obs-x"}]
        mutation = _add(evidenceObservationIds=["obs-sig1", "obs-a1"])
        bridge = FakeHostBridge(pack=pack, content=_answer(mutations=[mutation, _add(evidenceObservationIds=["mem-nope"])]))
        _run(bridge)
        # obs-sig1 is citable, but the signal behind it is a one-off and nothing qualifying is cited.
        self.assertEqual(bridge.submitted()["mutations"], [])
        # An older host sends no `signals` at all: the practice-line mutation goes through as before.
        plain = FakeHostBridge(pack=_pack(), content=_answer())
        _run(plain)
        self.assertEqual(plain.submitted()["mutations"], [_add()])
        bad = _pack()
        bad["signals"] = {"not": "a list"}
        self.assertIsNone(_run(FakeHostBridge(pack=bad)).fallback_reason)

    def test_mutations_are_bounded(self) -> None:
        many = [_add(canonicalKey=f"strategy.reading.k{i}") for i in range(MAX_MUTATIONS + 5)]
        bridge = FakeHostBridge(content=_answer(mutations=many))
        _run(bridge)
        self.assertEqual(len(bridge.submitted()["mutations"]), MAX_MUTATIONS)

    def test_the_digest_is_cleaned_and_bounded_before_submission(self) -> None:
        digest = {
            "title": "字" * 40,
            "body": [" spaced   out ", "", 5, None, "extra", "extra", "extra"],
            "changes": [" short line ", "", 5, None, "one", "two"],
            "nextSteps": {"not": "a list"},
            "strengths": "not a list",
            "weaknesses": [{"text": "  "}, {"text": "还需要核对。"},
                           {"text": "b", "target": {"type": "route", "key": "x"}}],
            "schemaVersion": 2,
        }
        bridge = FakeHostBridge(content=_answer(digest=digest, mutations=[]))
        _run(bridge)
        sent = bridge.submitted()["digest"]
        self.assertEqual(sent["title"], "字" * 16)
        self.assertEqual(sent["body"], ["spaced out", "extra", "extra"])
        self.assertEqual(sent["changes"], [{"text": "short line"}, {"text": "one"}, {"text": "two"}])
        self.assertEqual(sent["nextSteps"], [])
        self.assertEqual(sent["strengths"], [])
        self.assertEqual(sent["weaknesses"], [{"text": "还需要核对。"}, {"text": "b"}])
        self.assertEqual(list(sent), ["title", "body", "changes", "nextSteps", "strengths", "weaknesses"])

    def test_fail_closed_pack_failure(self) -> None:
        bridge = FakeHostBridge(fail_methods=frozenset({CAPABILITY_LEARNING_WEEKLY_PACK}))
        result = _run(bridge)
        self.assertIn("weekly_pack_unavailable", result.fallback_reason)
        self.assertEqual(result.run_id, "")
        self.assertEqual(bridge.methods(), [CAPABILITY_LEARNING_WEEKLY_PACK])

    def test_invalid_packs_are_a_fallback(self) -> None:
        for pack, reason in (
            ([], "weekly_pack_invalid_shape"),
            ({"lines": [], "memories": []}, "weekly_pack_missing_observation_count"),
            ({"observationCount": True, "lines": [], "memories": []}, "weekly_pack_missing_observation_count"),
            ({"observationCount": 9, "memories": []}, "weekly_pack_missing_lines"),
            ({"observationCount": 9, "lines": []}, "weekly_pack_missing_lines"),
        ):
            with self.subTest(pack=pack):
                bridge = FakeHostBridge(pack=pack)
                self.assertEqual(_run(bridge).fallback_reason, reason)
                self.assertNotIn("model.invoke", bridge.methods())

    def test_fail_closed_submission_failure(self) -> None:
        bridge = FakeHostBridge(fail_submissions=True)
        self.assertIn("dream_run_weekly_unavailable", _run(bridge).fallback_reason)
        self.assertEqual(len(bridge.preflights()), 1)

    def test_a_failing_preflight_is_fail_closed_not_another_model_call(self) -> None:
        bridge = FakeHostBridge(fail_methods=frozenset({CAPABILITY_DREAM_RUN_WEEKLY}))
        result = _run(bridge)
        self.assertIn("weekly_validation_unavailable", result.fallback_reason)
        self.assertEqual(bridge.model_calls(), 1)
        self.assertEqual(len(bridge.preflights()), 1)
        self.assertEqual(len([params for method, params in bridge.calls
                              if method == CAPABILITY_DREAM_RUN_WEEKLY
                              and not params.get("validateOnly")]), 0)

    def test_the_model_failing_is_a_fallback_not_an_empty_success(self) -> None:
        bridge = FakeHostBridge(fail_methods=frozenset({"model.invoke"}))
        result = _run(bridge)
        self.assertIn("model_invoke_failed", result.fallback_reason)
        self.assertFalse(bridge.preflights())
        self.assertFalse(any(not params.get("validateOnly")
                             for method, params in bridge.calls
                             if method == CAPABILITY_DREAM_RUN_WEEKLY))

    def test_missing_capabilities_fallback(self) -> None:
        bridge = FakeHostBridge()
        result = WeeklyDreamOrchestrator(bridge).run_weekly(
            WeeklyDreamInput(trace_id="t", window="w", available_host_capabilities={"model.invoke": "1"}))
        self.assertIn("capability_mismatch", result.fallback_reason)
        self.assertEqual(bridge.calls, [])
        empty = WeeklyDreamOrchestrator(bridge).run_weekly(WeeklyDreamInput(trace_id="t", window="w"))
        self.assertEqual(empty.fallback_reason, "host_capabilities_unavailable")

    def test_capability_version_mismatch_fallback(self) -> None:
        caps = _capabilities()
        caps[CAPABILITY_LEARNING_WEEKLY_PACK] = "9"
        bridge = FakeHostBridge()
        result = WeeklyDreamOrchestrator(bridge).run_weekly(
            WeeklyDreamInput(trace_id="t", window="w", available_host_capabilities=caps))
        self.assertIn("capability_mismatch", result.fallback_reason)

    def test_the_weekly_pass_reads_one_pack_and_writes_only_through_the_host_authority(self) -> None:
        bridge = FakeHostBridge()
        _run(bridge)
        self.assertEqual(set(bridge.methods()), {CAPABILITY_LEARNING_WEEKLY_PACK, "model.invoke", CAPABILITY_DREAM_RUN_WEEKLY})
        self.assertEqual(len(bridge.preflights()), 1)
        self.assertEqual(len([params for method, params in bridge.calls
                              if method == CAPABILITY_DREAM_RUN_WEEKLY and not params.get("validateOnly")]), 1)
        self.assertEqual(set(REQUIRED_WEEKLY_DREAM_HOST_CAPABILITIES), {CAPABILITY_LEARNING_WEEKLY_PACK, CAPABILITY_DREAM_RUN_WEEKLY})

    def test_dream_result_shapes_fail_closed(self) -> None:
        for wire, reason in (
            ({"validated": 1, "rejected": 0, "accepted": 1}, "dream_run_weekly_missing_run_id"),
            ({"runId": "r", "validated": "1", "rejected": 0, "accepted": 0}, "dream_run_weekly_invalid_counts"),
        ):
            with self.subTest(wire=wire):
                self.assertEqual(_run(FakeHostBridge(dream_result=wire)).fallback_reason, reason)

    def test_never_raises_fatal_on_unexpected_error(self) -> None:
        class Exploding(FakeHostBridge):
            def invoke(self, method, params, **kwargs):  # type: ignore[override]
                if method == "model.invoke":
                    raise ValueError("boom")
                return super().invoke(method, params, **kwargs)

        result = _run(Exploding())
        self.assertTrue(result.fallback_reason)

    def test_constants(self) -> None:
        self.assertEqual(DEFAULT_COGNITIVE_DEADLINE_MS, 400_000)
        self.assertEqual(MIN_OBSERVATIONS, 8)
        # Mirrors of the host's promotion rule (`PROMOTE_MIN_*` in ielts_db::weekly_pack).
        self.assertEqual((weekly_module.PROMOTE_MIN_REPEATS, weekly_module.PROMOTE_MIN_ASSETS), (2, 2))
        self.assertEqual(fallback_result("why").fallback_reason, "why")


class ScriptedModelBridge(FakeHostBridge):
    """Serves ``model.invoke`` from a script: each entry is the next reply
    (a content string, a raw dict result) or an exception to raise."""

    def __init__(self, script: list) -> None:
        super().__init__()
        self._script = list(script)

    def set_validate_reports(self, reports: list[dict]) -> None:
        self._validate_reports = list(reports)

    def invoke(self, method, params, **kwargs):  # type: ignore[override]
        if method != "model.invoke":
            return super().invoke(method, params, **kwargs)
        self.calls.append((method, dict(params)))
        step = self._script.pop(0)
        if isinstance(step, Exception):
            raise step
        return step if isinstance(step, dict) else {"content": step}


def _transient() -> ProtocolError:
    return ProtocolError("host_request_failed", "AI provider returned HTTP 503", retryable=True)


class WeeklyRetryTests(unittest.TestCase):
    """One attempt = at most MODEL_MAX_ATTEMPTS model calls, with backoff."""

    def _run(self, script, **kwargs):
        sleeps: list[float] = []
        bridge = ScriptedModelBridge(script)
        orchestrator = _WeeklyDreamOrchestrator(bridge, sleep=sleeps.append, **kwargs)
        result = orchestrator.run_weekly(
            WeeklyDreamInput(trace_id="t", window="2026-W41", available_host_capabilities=_capabilities()))
        return result, bridge, sleeps

    def _submitted(self, bridge: ScriptedModelBridge) -> bool:
        return any(method == CAPABILITY_DREAM_RUN_WEEKLY and not params.get("validateOnly")
                   for method, params in bridge.calls)

    def test_constants(self) -> None:
        self.assertEqual(MODEL_MAX_ATTEMPTS, 3)
        self.assertEqual(MODEL_RETRY_BACKOFF_SECONDS, (2.0, 5.0))

    def test_first_call_success_makes_one_call_and_never_sleeps(self) -> None:
        result, bridge, sleeps = self._run([_answer()])
        self.assertIsNone(result.fallback_reason)
        self.assertEqual((bridge.model_calls(), sleeps), (1, []))

    def test_a_transient_provider_error_is_retried_with_backoff(self) -> None:
        result, bridge, sleeps = self._run([_transient(), _answer()])
        self.assertIsNone(result.fallback_reason)
        self.assertEqual(bridge.model_calls(), 2)
        self.assertEqual(sleeps, [2.0])
        self.assertTrue(self._submitted(bridge))

    def test_malformed_output_is_retried_in_every_shape(self) -> None:
        for bad in ("not json at all", "", "{}", '{"digest": null}', '{"digest": []}',
                    '{"digest": {}, "mutations": {}}', '{"digest": {}, "profileEdits": {}}',
                    "[1]", "[]", '{"patterns": []}', {"content": None}, {"nothing": "here"},
                    {"content": "   "},
                    {"content": '{"digest": {"narrative": "cut off', "truncated": True}):
            with self.subTest(bad=bad):
                result, bridge, sleeps = self._run([bad, bad, _answer()])
                self.assertIsNone(result.fallback_reason)
                self.assertEqual((bridge.model_calls(), sleeps), (3, [2.0, 5.0]))

    def test_the_attempt_is_bounded_to_three_calls_then_fails_closed(self) -> None:
        result, bridge, sleeps = self._run(["nope", "still nope", "never json"])
        self.assertEqual(result.fallback_reason, "model_output_invalid_json")
        self.assertEqual((bridge.model_calls(), sleeps), (3, [2.0, 5.0]))
        self.assertFalse(self._submitted(bridge), "a failed attempt submits nothing")
        # The extra scripted answers must be untouched: the loop never makes a fourth call.
        result, bridge, _ = self._run([_transient()] * 3 + [_answer()])
        self.assertIn("model_invoke_failed:ProtocolError", result.fallback_reason)
        self.assertEqual(bridge.model_calls(), 3)

    def test_provider_errors_and_bad_output_share_one_budget(self) -> None:
        result, bridge, sleeps = self._run([_transient(), "garbage", _transient()])
        self.assertTrue(result.fallback_reason)
        self.assertEqual((bridge.model_calls(), sleeps), (3, [2.0, 5.0]))

    def test_unfixable_failures_are_not_retried(self) -> None:
        for error in (
            ProtocolError("host_request_failed", "AI provider returned HTTP 401: bad key", retryable=False),
            ProtocolError("deadline_exceeded", "cognitive request deadline expired", retryable=True),
            RuntimeError("unexpected"),
        ):
            with self.subTest(error=error):
                result, bridge, sleeps = self._run([error, _answer()])
                self.assertTrue(result.fallback_reason)
                self.assertEqual((bridge.model_calls(), sleeps), (1, []))

    def test_no_retry_is_started_without_time_for_it(self) -> None:
        # 4 s of budget cannot hold a 2 s pause plus a 5 s attempt.
        result, bridge, sleeps = self._run(["garbage", _answer()], cognitive_deadline_ms=4_000)
        self.assertEqual(result.fallback_reason, "model_output_invalid_json")
        self.assertEqual((bridge.model_calls(), sleeps), (1, []))

    def test_every_retry_carries_the_same_bounded_request(self) -> None:
        _, bridge, _ = self._run(["garbage", "garbage", _answer()])
        requests = [params["request"] for method, params in bridge.calls if method == "model.invoke"]
        self.assertEqual(len(requests), 3)
        self.assertTrue(all(request == requests[0] for request in requests))
        self.assertEqual(requests[0]["maxTokens"], 2_500)
        self.assertEqual(requests[0]["temperature"], 0.6)


if __name__ == "__main__":
    unittest.main()
