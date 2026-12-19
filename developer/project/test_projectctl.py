"""Lifecycle safety tests. No network calls or real GitHub mutations."""
import copy
import datetime as dt
import json
import unittest
from contextlib import redirect_stdout
from io import StringIO
from unittest.mock import Mock, patch

from projectctl import ACCEPTANCE, START, Gh, GuardError, LABELS, Project, SELECTS, VIEWS, check_dates, main, marker


class MemoryGh:
    def __init__(self, project):
        self.project = project

    def rest(self, path, method="GET", data=None):
        if method == "GET" and "/actions/workflows?" in path:
            return {"workflows": []}
        if method != "GET":
            self.project.log.append(("rest", path, data))
            if self.project.fail_write:
                self.project.fail_write = False
                raise GuardError("simulated transient API failure")
        if "/milestones/" in path:
            number = int(path.rsplit("/", 1)[1])
            next(m for m in self.project.milestones if m["number"] == number).update(data)
            return {}
        raise AssertionError((path, method, data))

    def pages(self, path):
        if path.endswith("/dependencies/blocked_by"):
            return self.project.native_dependencies.get(int(path.split("/")[-3]), [])
        return []


class MemoryProject(Project):
    def __init__(self):
        self.config = {"coordinator": "owner", "phases": [
            {"key": "P1", "name": "First", "depends_on": [], "historical": True, "tasks": [{"key": "P1-01"}]},
            {"key": "P2", "name": "Second", "depends_on": ["P1"], "tasks": [{"key": "P2-01"}]}]}
        self.phases = {p["key"]: p for p in self.config["phases"]}
        self.repo = "owner/repo"
        self.base = "repos/owner/repo"
        self.project = {"id": "project", "readme": "Preserve this manual description", "url": "https://github.com/users/owner/projects/1", "public": True, "closed": False,
                        "repositories": {"nodes": [{"nameWithOwner": "owner/repo"}]},
                        "views": {"nodes": [{"name": n, "layout": v} for n, v in VIEWS.items()]},
                        "workflows": {"nodes": [{"name": n, "enabled": True} for n in ("Item added to project", "Pull request merged", "Auto-add to project")]}}
        self.fields = {key: {"id": key, "options": [{"id": f"{key}-{value}", "name": value} for value in options]} for key, options in SELECTS.items()}
        self.fields.update({key: {"id": key} for key in ("Start date", "Target date")})
        self.log, self.fail_write, self.bad_readback = [], False, False
        self.milestones = [{"number": 1, "title": "Phase 1 — First", "description": marker("P1"), "state": "closed", "html_url": "https://github.com/milestone/1"}]
        self.by_key = {}
        self.items = {}
        for number, key in enumerate(("P1", "P2", "P2-01", "P1-01"), 1):
            historical = key.startswith("P1")
            issue = {"number": number, "id": number, "node_id": str(number), "body": marker(key) + ("\n" + ACCEPTANCE + "\nhttps://github.com/evidence" if historical else ""),
                     "state": "closed" if historical else "open", "state_reason": "completed" if historical else None,
                     "milestone": self.milestones[0] if historical else None, "assignees": [], "labels": [{"name": "kind:delivery" if "-" in key else "kind:phase"}],
                     "html_url": f"https://github.com/owner/repo/issues/{number}", "updated_at": "2026-12-19T00:00:00Z"}
            self.by_key[key] = issue
            self.items[number] = {"id": str(number), "values": {"Status": "Done" if historical else "Backlog", "Phase": key.split("-")[0], "Health": "On track"}}
        self.issues = list(self.by_key.values())
        self.all_issues = list(self.issues)
        self.native_children = [self.by_key["P2-01"]]
        self.native_dependencies = {2: [self.by_key["P1"]]}
        self.gh = MemoryGh(self)

    def reload(self):
        self.log.append(("readback",))
        if self.bad_readback:
            self.issue("P2-01")["milestone"] = None

    def children(self, issue):
        if issue["number"] == 1:
            return [self.by_key["P1-01"]]
        return self.native_children if issue["number"] == 2 else []

    def ensure_milestone(self, phase):
        existing = self.milestone(phase)
        if existing:
            return existing
        self.log.append(("create-milestone", phase["key"]))
        value = {"number": 2, "title": "Phase 2 — Second", "description": marker("P2"), "state": "open", "html_url": "https://github.com/milestone/2"}
        self.milestones.append(value)
        return value

    def patch(self, issue, **changes):
        self.log.append(("patch", issue["number"], copy.deepcopy(changes)))
        if "milestone" in changes:
            changes["milestone"] = next(m for m in self.milestones if m["number"] == changes["milestone"])
        if "assignees" in changes:
            changes["assignees"] = [{"login": v} for v in changes["assignees"]]
        issue.update(changes)

    def set_value(self, issue, field, value, missing_only=False):
        values = self.items.setdefault(issue["number"], {"id": str(issue["number"]), "values": {}})["values"]
        if values.get(field) == value or (missing_only and values.get(field)):
            return
        self.log.append(("field", issue["number"], field, value))
        values[field] = value

    def set_values(self, issue, values, missing_only=False):
        for field, value in values.items():
            self.set_value(issue, field, value, missing_only)


class LifecycleTests(unittest.TestCase):
    def setUp(self):
        self.project = MemoryProject()

    def start(self):
        return self.project.start_phase("P2", "2026-12-21", "2027-01-08", "owner")

    def prepare_close(self):
        self.start()
        self.project.set_value(self.project.issue("P2"), "Status", "In Review")
        child = self.project.issue("P2-01")
        child.update(state="closed", state_reason="completed", body=child["body"] + "\n" + ACCEPTANCE + "\nhttps://github.com/evidence")
        self.project.set_value(child, "Status", "Done")
        self.project.log.clear()

    def test_dates_and_owner_rejected_before_mutation(self):
        for start, target, owner in ((None, None, "owner"), ("bad", "2027-01-01", "owner"), ("2027-01-02", "2027-01-01", "owner"), ("2027-01-01", "2027-01-02", "")):
            with self.subTest(start=start, target=target, owner=owner), self.assertRaises(GuardError):
                self.project.start_phase("P2", start, target, owner)
            self.assertEqual(self.project.log, [])

    def test_predecessor_and_parent_links_are_preflight_guards(self):
        self.project.issue("P1")["state"] = "open"
        with self.assertRaises(GuardError):
            self.start()
        self.assertEqual(self.project.log, [])
        self.project.issue("P1")["state"] = "closed"
        self.project.native_children = []
        with self.assertRaises(GuardError):
            self.start()
        self.assertEqual(self.project.log, [])

    def test_milestone_and_readback_precede_todo(self):
        result = self.start()
        self.assertEqual(self.project.log[0], ("create-milestone", "P2"))
        self.assertEqual(result["status"], "Todo")
        self.assertEqual(self.project.log[-2], ("field", 2, "Status", "Todo"))
        self.assertEqual(self.project.log[-1], ("readback",))
        self.assertLess(self.project.log.index(("readback",)), self.project.log.index(("field", 2, "Status", "Todo")))
        self.assertEqual(self.project.issue("P2-01")["milestone"]["number"], 2)
        self.assertEqual(self.project.values(self.project.issue("P2-01"))["Status"], "Backlog")
        self.assertEqual(self.project.issue("P2-01")["assignees"], [])

    def test_api_failure_and_retry_reuse_milestone(self):
        self.project.fail_write = True
        with self.assertRaises(GuardError):
            self.start()
        self.assertEqual(self.project.values(self.project.issue("P2"))["Status"], "Backlog")
        self.start()
        self.start()
        self.assertEqual(sum(row[0] == "create-milestone" for row in self.project.log), 1)
        self.assertEqual(self.project.values(self.project.issue("P2"))["Status"], "Todo")

    def test_failed_binding_readback_never_promotes_phase(self):
        self.project.bad_readback = True
        with self.assertRaises(GuardError):
            self.start()
        self.assertEqual(self.project.values(self.project.issue("P2"))["Status"], "Backlog")
        self.project.bad_readback = False
        self.start()
        self.assertEqual(len(self.project.milestones), 2)

    def test_existing_dates_and_owner_are_not_overwritten(self):
        self.project.items[2]["values"]["Target date"] = "2028-01-01"
        with self.assertRaises(GuardError):
            self.start()
        self.assertEqual(self.project.log, [])
        del self.project.items[2]["values"]["Target date"]
        self.project.issue("P2")["assignees"] = [{"login": "someone-else"}]
        with self.assertRaises(GuardError):
            self.start()
        self.assertEqual(self.project.log, [])

    def test_close_rejects_missing_evidence(self):
        self.prepare_close()
        with self.assertRaises(GuardError):
            self.project.close_phase("P2", [])
        self.project.issue("P2-01")["body"] = marker("P2-01")
        with self.assertRaises(GuardError):
            self.project.close_phase("P2", ["https://github.com/phase-evidence"])
        self.assertEqual(self.project.log, [])

    def test_cancelled_or_blocked_delivery_prevents_close(self):
        for mode in ("cancelled", "blocked", "open"):
            self.setUp()
            self.prepare_close()
            if mode == "cancelled":
                self.project.issue("P2-01")["state_reason"] = "not_planned"
            elif mode == "blocked":
                self.project.items[3]["values"]["Health"] = "Blocked"
            else:
                self.project.issue("P2-01")["state"] = "open"
            with self.subTest(mode=mode), self.assertRaises(GuardError):
                self.project.close_phase("P2", ["https://github.com/phase-evidence"])
            self.assertEqual(self.project.log, [])

    def test_additional_open_milestone_work_prevents_close(self):
        self.prepare_close()
        extra = copy.deepcopy(self.project.issue("P2-01"))
        extra.update(number=5, state="open", body="New independent defect")
        self.project.issues.append(extra)
        self.project.items[5] = {"values": {"Phase": "P2", "Status": "Backlog"}}
        with self.assertRaises(GuardError):
            self.project.close_phase("P2", ["https://github.com/phase-evidence"])
        self.assertEqual(self.project.log, [])

    def test_open_pr_prevents_close_and_success_closes_milestone_last(self):
        self.prepare_close()
        self.project.all_issues.append({"number": 5, "state": "open", "pull_request": {}, "milestone": {"number": 2}})
        with self.assertRaises(GuardError):
            self.project.close_phase("P2", ["https://github.com/phase-evidence"])
        self.project.all_issues.pop()
        self.project.close_phase("P2", ["https://github.com/phase-evidence"])
        self.assertEqual(self.project.log[-2], ("rest", "repos/owner/repo/milestones/2", {"state": "closed"}))
        self.assertEqual(self.project.issue("P2")["state_reason"], "completed")

    def test_empty_acceptance_marker_is_completed_before_close(self):
        self.prepare_close()
        parent = self.project.issue("P2")
        parent["body"] += "\n" + ACCEPTANCE
        self.project.close_phase("P2", ["https://github.com/phase-evidence"])
        self.assertIn("https://github.com/phase-evidence", parent["body"])

    def test_open_phase_pr_without_milestone_prevents_close(self):
        self.prepare_close()
        self.project.all_issues.append({"number": 5, "state": "open", "pull_request": {}, "milestone": None})
        self.project.items[5] = {"values": {"Phase": "P2"}}
        with self.assertRaises(GuardError):
            self.project.close_phase("P2", ["https://github.com/phase-evidence"])
        self.assertEqual(self.project.log, [])

    def test_audit_detects_removed_owner_and_mismatched_milestone_date(self):
        self.start()
        self.project.items[3]["values"]["Status"] = "Todo"
        self.project.issue("P2-01")["assignees"] = []
        result = self.project.audit()
        self.assertTrue(any(x["code"] == "missing-assignee" and x["issue"] == 3 for x in result["findings"]))
        self.project.milestones[1]["due_on"] = "2028-01-01T00:00:00Z"
        result = self.project.audit()
        self.assertTrue(any(x["code"] == "invalid-kickoff" and "target dates differ" in x["detail"] for x in result["findings"]))

    def test_audit_is_read_only_and_detects_manual_bypass(self):
        self.project.items[2]["values"]["Status"] = "In Progress"
        result = self.project.audit(dt.datetime(2026, 12, 19, tzinfo=dt.timezone.utc))
        self.assertEqual(self.project.log, [])
        self.assertIn("kickoff-bypass", {x["code"] for x in result["findings"]})
        self.assertIn("invalid-kickoff", {x["code"] for x in result["findings"]})

    def test_cancellation_is_not_delivery_credit(self):
        self.prepare_close()
        self.project.issue("P2-01")["state_reason"] = "not_planned"
        result = self.project.audit(dt.datetime(2026, 12, 19, tzinfo=dt.timezone.utc))
        self.assertEqual(result["progress"]["P2"]["accepted_deliveries"], 0)
        self.assertIn("false-completion", {x["code"] for x in result["findings"]})

    def test_audit_revalidates_manually_closed_phase_deliveries(self):
        for mode in ("open", "cancelled", "blocked", "no-evidence", "extra-issue", "open-pr"):
            self.setUp()
            self.prepare_close()
            self.project.close_phase("P2", ["https://github.com/phase-evidence"])
            child = self.project.issue("P2-01")
            if mode == "open":
                child["state"] = "open"
            elif mode == "cancelled":
                child["state_reason"] = "not_planned"
            elif mode == "blocked":
                self.project.items[3]["values"]["Health"] = "Blocked"
            elif mode == "no-evidence":
                child["body"] = marker("P2-01")
            else:
                extra = copy.deepcopy(child)
                extra.update(number=5, state="open", body="Additional work")
                self.project.all_issues.append(extra)
                self.project.items[5] = {"values": {"Phase": "P2", "Status": "Backlog"}}
                if mode == "open-pr":
                    extra["pull_request"] = {}
                else:
                    self.project.issues.append(extra)
            self.project.log.clear()
            result = self.project.audit()
            with self.subTest(mode=mode):
                self.assertIn("invalid-phase-acceptance", {x["code"] for x in result["findings"]})
                self.assertEqual(self.project.log, [])

    def test_reopened_predecessor_delivery_prevents_kickoff(self):
        self.project.issue("P1-01")["state"] = "open"
        with self.assertRaises(GuardError):
            self.start()
        self.assertEqual(self.project.log, [])

    def test_optional_target_and_partial_start_preserve_backlog(self):
        child = self.project.issue("P2-01")
        before = copy.deepcopy(self.project.values(child))
        self.project.start_phase("P2", "2026-12-21", None, "owner")
        self.assertEqual(self.project.issue("P2")["assignees"], [{"login": "owner"}])
        self.assertNotIn("Target date", self.project.values(self.project.issue("P2")))
        self.assertIsNone(self.project.milestones[1].get("due_on"))
        self.assertEqual(self.project.values(child), before)
        self.assertEqual(child["assignees"], [])
        self.project.log.clear()
        self.project.items[2]["values"]["Status"] = "In Progress"
        findings = self.project.audit()["findings"]
        self.assertFalse(any(x["code"] in {"invalid-kickoff", "kickoff-bypass", "missing-assignee", "invalid-dispatch"} for x in findings))
        self.assertEqual(self.project.log, [])

    def test_backlog_blocker_does_not_prevent_phase_preparation(self):
        self.project.items[3]["values"]["Health"] = "Blocked"
        self.project.native_dependencies[3] = [self.project.issue("P2")]
        self.start()
        self.assertEqual(self.project.values(self.project.issue("P2"))["Status"], "Todo")
        self.assertEqual(self.project.values(self.project.issue("P2-01"))["Status"], "Backlog")
        self.assertEqual(self.project.issue("P2-01")["assignees"], [])

    def test_start_preserves_existing_delivery_assignees_and_dates(self):
        child = self.project.issue("P2-01")
        child["assignees"] = [{"login": "implementer"}, {"login": "helper"}]
        self.project.items[3]["values"].update({"Start date": "2026-12-23", "Target date": "2027-01-02", "Priority": "P0"})
        before = copy.deepcopy(self.project.values(child))
        self.start()
        self.assertEqual(child["assignees"], [{"login": "implementer"}, {"login": "helper"}])
        self.assertEqual(self.project.values(child), before)

    def test_repeated_kickoff_without_target_preserves_existing_schedule(self):
        self.start()
        self.project.log.clear()
        self.project.start_phase("P2", "2026-12-21", None, "owner")
        self.assertEqual(self.project.values(self.project.issue("P2"))["Target date"], "2027-01-08")
        self.assertEqual(self.project.milestones[1]["due_on"], "2027-01-08T00:00:00Z")
        self.assertTrue(all(row == ("readback",) for row in self.project.log))
        self.assertEqual(self.project.issue("P2")["body"].count(START), 1)
        self.assertEqual(self.project.milestones[1]["description"].count(START), 1)

    def test_conflicting_or_one_sided_schedule_is_not_silently_repaired(self):
        for project_target, milestone_target in (("2027-01-08", None), (None, "2027-01-08"), ("2027-01-08", "2027-01-09")):
            with self.subTest(project_target=project_target, milestone_target=milestone_target):
                self.setUp()
                milestone = self.project.ensure_milestone(self.project.phases["P2"])
                self.project.items[2]["values"]["Target date"] = project_target
                milestone["due_on"] = milestone_target + "T00:00:00Z" if milestone_target else None
                self.project.log.clear()
                with self.assertRaisesRegex(GuardError, "target dates differ"):
                    self.project.start_phase("P2", "2026-12-21", None, "owner")
                self.assertEqual(self.project.log, [])

    def test_explicit_target_can_resume_a_partially_written_schedule(self):
        for existing_side in ("project", "milestone"):
            with self.subTest(existing_side=existing_side):
                self.setUp()
                milestone = self.project.ensure_milestone(self.project.phases["P2"])
                if existing_side == "project":
                    self.project.items[2]["values"]["Target date"] = "2027-01-08"
                else:
                    milestone["due_on"] = "2027-01-08T00:00:00Z"
                self.start()
                self.assertEqual(self.project.values(self.project.issue("P2"))["Target date"], "2027-01-08")
                self.assertEqual(milestone["due_on"], "2027-01-08T00:00:00Z")
                self.assertEqual(self.project.values(self.project.issue("P2"))["Status"], "Todo")

    def test_retained_target_before_start_is_rejected_before_writes(self):
        milestone = self.project.ensure_milestone(self.project.phases["P2"])
        milestone["due_on"] = "2026-12-20T00:00:00Z"
        self.project.items[2]["values"]["Target date"] = "2026-12-20"
        self.project.log.clear()
        with self.assertRaisesRegex(GuardError, "must not precede"):
            self.project.start_phase("P2", "2026-12-21", None, "owner")
        self.assertEqual(self.project.log, [])

    def test_audit_checks_optional_dates_without_mutations(self):
        cases = ((None, None, False), ("", "", False), ("2027-01-08", None, True),
                 (None, "2027-01-08", True), ("2027-01-08", "2027-01-09", True),
                 ("2026-12-20", "2026-12-20", True), ("bad", None, True))
        for project_target, milestone_target, invalid in cases:
            with self.subTest(project_target=project_target, milestone_target=milestone_target):
                self.setUp()
                self.project.start_phase("P2", "2026-12-21", None, "owner")
                self.project.items[2]["values"]["Target date"] = project_target
                self.project.milestones[1]["due_on"] = milestone_target + "T00:00:00Z" if milestone_target else milestone_target
                self.project.log.clear()
                findings = self.project.audit()["findings"]
                self.assertEqual(any(x["code"] == "invalid-kickoff" for x in findings), invalid)
                self.assertEqual(self.project.log, [])

    def test_dispatched_delivery_requires_owner_and_accepted_native_dependencies(self):
        for mode in ("no-owner", "missing-link", "open", "cancelled", "no-evidence", "not-done", "blocked"):
            with self.subTest(mode=mode):
                self.setUp()
                child, dependency = self.project.issue("P2-01"), copy.deepcopy(self.project.issue("P1-01"))
                self.project.items[3]["values"]["Status"] = "Todo"
                child["assignees"] = [{"login": "implementer"}]
                self.project.phases["P2"]["tasks"][0]["depends_on"] = ["P1-01"]
                self.project.native_dependencies[3] = [dependency]
                if mode == "no-owner":
                    child["assignees"] = []
                elif mode == "missing-link":
                    self.project.native_dependencies[3] = []
                elif mode == "open":
                    dependency["state"] = "open"
                elif mode == "cancelled":
                    dependency["state_reason"] = "not_planned"
                elif mode == "no-evidence":
                    dependency["body"] = ""
                elif mode == "not-done":
                    self.project.items[4]["values"]["Status"] = "Backlog"
                else:
                    self.project.items[4]["values"]["Health"] = "Blocked"
                with self.assertRaises(GuardError):
                    self.start()
                self.assertEqual(self.project.log, [])
                self.assertIn("invalid-dispatch", {x["code"] for x in self.project.audit()["findings"]})
                self.assertEqual(self.project.log, [])

    def test_dispatched_delivery_with_accepted_dependency_keeps_its_owner(self):
        child = self.project.issue("P2-01")
        child["assignees"] = [{"login": "implementer"}]
        self.project.items[3]["values"]["Status"] = "Todo"
        self.project.phases["P2"]["tasks"][0]["depends_on"] = ["P1-01"]
        self.project.native_dependencies[3] = [self.project.issue("P1-01")]
        self.start()
        self.assertEqual(child["assignees"], [{"login": "implementer"}])
        self.assertEqual(self.project.values(child)["Status"], "Todo")
        self.assertNotIn("invalid-dispatch", {x["code"] for x in self.project.audit()["findings"]})

    def test_active_or_completed_phase_cannot_be_reset_by_kickoff(self):
        for status in ("In Progress", "In Review", "Done", "Cancelled"):
            with self.subTest(status=status):
                self.setUp()
                self.project.items[2]["values"]["Status"] = status
                with self.assertRaises(GuardError):
                    self.start()
                self.assertEqual(self.project.log, [])

    def test_concurrent_phase_progress_is_not_overwritten(self):
        original_reload = self.project.reload
        def advance_phase():
            original_reload()
            self.project.items[2]["values"]["Status"] = "In Progress"
        with patch.object(self.project, "reload", side_effect=advance_phase):
            with self.assertRaisesRegex(GuardError, "state changed"):
                self.start()
        self.assertNotIn(("field", 2, "Status", "Todo"), self.project.log)
        self.assertEqual(self.project.values(self.project.issue("P2"))["Status"], "In Progress")

    def test_final_status_is_read_back(self):
        original_set_value = self.project.set_value
        def drop_status_write(issue, field, value, missing_only=False):
            if field != "Status":
                original_set_value(issue, field, value, missing_only)
        with patch.object(self.project, "set_value", side_effect=drop_status_write):
            with self.assertRaisesRegex(GuardError, "status readback failed"):
                self.start()

    def test_active_phase_requires_start_date_and_kickoff_record(self):
        for missing in ("date", "record"):
            with self.subTest(missing=missing):
                self.setUp()
                self.project.start_phase("P2", "2026-12-21", None, "owner")
                if missing == "date":
                    del self.project.items[2]["values"]["Start date"]
                else:
                    self.project.issue("P2")["body"] = marker("P2")
                self.project.log.clear()
                self.assertIn("invalid-kickoff", {x["code"] for x in self.project.audit()["findings"]})
                self.assertEqual(self.project.log, [])

    def test_active_pr_and_governance_work_require_an_owner(self):
        for kind in ("pr", "governance"):
            with self.subTest(kind=kind):
                self.setUp()
                self.start()
                item = copy.deepcopy(self.project.issue("P2-01"))
                item.update(number=5, body="Dispatched work", labels=[{"name": "kind:governance"}])
                if kind == "pr":
                    item["pull_request"] = {}
                self.project.all_issues.append(item)
                self.project.items[5] = {"values": {"Phase": "Unscheduled", "Status": "In Review"}}
                self.project.log.clear()
                self.assertTrue(any(x["code"] == "missing-assignee" and x["issue"] == 5 for x in self.project.audit()["findings"]))
                self.assertEqual(self.project.log, [])

    def test_audit_reports_missing_options_and_unsupported_item_status(self):
        self.project.fields["Status"]["options"] = [{"id": "old-todo", "name": "Todo"}, {"id": "old-ready", "name": "Ready"}]
        self.project.items[3]["values"]["Status"] = "Ready"
        findings = self.project.audit()["findings"]
        self.assertEqual({x["detail"] for x in findings if x["code"] == "missing-status-option"},
                         {"Backlog", "In Progress", "In Review", "Done", "Cancelled"})
        self.assertTrue(any(x["code"] == "invalid-status" and x["issue"] == 3 for x in findings))
        self.assertEqual(self.project.log, [])

    def test_audit_rejects_non_select_status_field(self):
        self.project.fields["Status"] = {"id": "status"}
        self.assertIn("invalid-status-field", {x["code"] for x in self.project.audit()["findings"]})
        self.assertEqual(self.project.log, [])


class BootstrapTests(unittest.TestCase):
    def test_new_planning_issues_are_backlog_without_auto_assignment(self):
        for kind in ("roadmap", "phase", "delivery", "governance"):
            with self.subTest(kind=kind):
                project = MemoryProject()
                issue = {"number": 5, "state": "open", "assignees": [], "body": marker("NEW")}
                project.gh.rest = Mock(return_value=issue)
                project.ensure_issue("NEW", "Planned work", "Acceptance", kind)
                self.assertEqual(project.values(issue)["Status"], "Backlog")
                self.assertEqual(issue["assignees"], [])
                self.assertEqual(project.gh.rest.call_args.args[1], "POST")
                self.assertNotIn("assignees", project.gh.rest.call_args.args[2])
                self.assertFalse(any(row[0] == "patch" for row in project.log))
                project.ensure_issue("NEW", "Planned work", "Acceptance", kind)
                self.assertEqual(project.gh.rest.call_count, 1)

    def test_existing_planning_issue_preserves_manual_metadata(self):
        project = MemoryProject()
        parent = project.issue("P2")
        parent["assignees"] = [{"login": "existing-owner"}]
        project.items[2]["values"].update({"Status": "In Review", "Priority": "P0", "Start date": "2026-12-20", "Target date": "2027-01-08"})
        before = copy.deepcopy(project.values(parent))
        project.ensure_issue("P2", "Ignored title", "Ignored body", "phase", "P2", "Reading")
        self.assertEqual(parent["assignees"], [{"login": "existing-owner"}])
        for field, value in before.items():
            self.assertEqual(project.values(parent)[field], value)
        self.assertFalse(any(row[0] == "patch" for row in project.log))

    def test_historical_creation_remains_done_without_assignment(self):
        project = MemoryProject()
        issue = {"number": 5, "state": "open", "assignees": [], "body": marker("HISTORICAL")}
        project.gh.rest = Mock(return_value=issue)
        project.ensure_issue("HISTORICAL", "Historical acceptance", ACCEPTANCE + "\nhttps://github.com/evidence", "phase", historical=True)
        self.assertEqual(project.values(issue)["Status"], "Done")
        self.assertEqual(issue["state_reason"], "completed")
        self.assertEqual(issue["assignees"], [])

    def configured_project(self):
        project = MemoryProject()
        project.gh.rest = Mock(return_value={"node_id": "repo"})
        project.gh.pages = Mock(return_value=[{"name": name} for name in LABELS])
        project.gh.gql = Mock()
        project.gh.call = Mock()
        return project

    def test_configure_reuses_current_status_options_without_reintroducing_ready(self):
        project = self.configured_project()
        self.assertEqual([option["name"] for option in project.fields["Status"]["options"]],
                         ["Backlog", "Todo", "In Progress", "In Review", "Done", "Cancelled"])
        project.fields["Status"]["options"].reverse()
        project.fields["Status"]["options"].append({"id": "custom", "name": "Manual option"})
        before = copy.deepcopy(project.fields)
        project.configure()
        project.gh.gql.assert_not_called()
        project.gh.call.assert_not_called()
        self.assertEqual(project.fields, before)

    def test_adding_missing_option_preserves_existing_option_ids(self):
        project = self.configured_project()
        current = project.fields["Status"]["options"]
        current[:] = [option for option in current if option["name"] != "Todo"]
        current.append({"id": "custom", "name": "Manual option"})
        project.configure()
        project.gh.gql.assert_called_once()
        sent = project.gh.gql.call_args.kwargs["input"]["singleSelectOptions"]
        for existing in current:
            self.assertIn(existing, sent)
        self.assertIn("Todo", {option["name"] for option in sent})
        self.assertNotIn("Ready", {option["name"] for option in sent})


class CliTests(unittest.TestCase):
    @patch("projectctl.Project")
    def test_start_phase_accepts_omitted_target(self, project):
        project.return_value.start_phase.return_value = {"phase": "P2", "status": "Todo"}
        with patch("sys.argv", ["projectctl.py", "start-phase", "P2", "--start", "2026-12-21", "--owner", "owner"]), redirect_stdout(StringIO()) as output:
            self.assertEqual(main(), 0)
        project.return_value.start_phase.assert_called_once_with("P2", "2026-12-21", None, "owner")
        self.assertEqual(json.loads(output.getvalue())["status"], "Todo")


class TransportTests(unittest.TestCase):
    def test_bootstrap_defaults_preserve_manual_field_values(self):
        project = Project.__new__(Project)
        project.items = {1: {"values": {"Status": "In Review", "Priority": "P0", "Target date": "2027-06-01"}}}
        project.fields = {}
        project.gh = Mock()
        project.set_values({"number": 1}, {"Status": "Backlog", "Priority": "P1", "Target date": "2026-12-31"}, missing_only=True)
        project.gh.gql.assert_not_called()
        self.assertEqual(project.items[1]["values"]["Status"], "In Review")
        self.assertEqual(project.items[1]["values"]["Target date"], "2027-06-01")

    @patch("projectctl.time.sleep")
    @patch("projectctl.subprocess.run")
    def test_only_reads_retry_transport_failure(self, run, sleep):
        failure = Mock(returncode=1, stderr='Get "https://api.github.com": EOF', stdout="")
        success = Mock(returncode=0, stdout='{"ok":true}')
        run.side_effect = [failure, success]
        self.assertEqual(Gh().rest("user"), {"ok": True})
        self.assertEqual(run.call_count, 2)
        run.reset_mock()
        run.side_effect = [failure, success]
        with self.assertRaises(GuardError):
            Gh().rest("repos/owner/repo/issues", "POST", {"title": "Delivery"})
        self.assertEqual(run.call_count, 1)

    @patch("projectctl.subprocess.run")
    def test_json_stdin_preserves_english_body_and_does_not_use_shell(self, run):
        run.return_value.returncode = 0
        run.return_value.stdout = '{"number":1}'
        Gh().rest("repos/owner/repo/issues", "POST", {"body": "line one\nline two `literal` $(literal)"})
        call = run.call_args
        self.assertEqual(call.args[0], ["gh", "api", "repos/owner/repo/issues", "--method", "POST", "--input", "-"])
        self.assertNotIn("shell", call.kwargs)
        self.assertEqual(json.loads(call.kwargs["input"])["body"], "line one\nline two `literal` $(literal)")

    def test_pagination_reads_all_pages(self):
        client = Gh()
        with patch.object(client, "rest", side_effect=[list(range(100)), [100]]) as request:
            self.assertEqual(len(client.pages("repos/owner/repo/issues?state=all")), 101)
            self.assertTrue(request.call_args.args[0].endswith("per_page=100&page=2"))


if __name__ == "__main__":
    unittest.main()
