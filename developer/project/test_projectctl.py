"""Lifecycle safety tests. No network calls or real GitHub mutations."""
import copy
import datetime as dt
import json
import unittest
from unittest.mock import Mock, patch

from projectctl import ACCEPTANCE, START, Gh, GuardError, Project, SELECTS, VIEWS, check_dates, marker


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
        return []


class MemoryProject(Project):
    def __init__(self):
        self.config = {"coordinator": "owner", "phases": [
            {"key": "P1", "name": "First", "depends_on": [], "historical": True, "tasks": [{"key": "P1-01"}]},
            {"key": "P2", "name": "Second", "depends_on": ["P1"], "tasks": [{"key": "P2-01"}]}]}
        self.phases = {p["key"]: p for p in self.config["phases"]}
        self.repo = "owner/repo"
        self.base = "repos/owner/repo"
        self.project = {"url": "https://github.com/users/owner/projects/1", "public": True, "closed": False,
                        "repositories": {"nodes": [{"nameWithOwner": "owner/repo"}]},
                        "views": {"nodes": [{"name": n, "layout": v} for n, v in VIEWS.items()]},
                        "workflows": {"nodes": [{"name": n, "enabled": True} for n in ("Item added to project", "Pull request merged", "Auto-add to project")]}}
        self.fields = {key: {} for key in [*SELECTS, "Start date", "Target date"]}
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
            self.items[number] = {"id": str(number), "values": {"Status": "Done" if historical else "Todo", "Phase": key.split("-")[0], "Health": "On track"}}
        self.issues = list(self.by_key.values())
        self.all_issues = list(self.issues)
        self.native_children = [self.by_key["P2-01"]]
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
        self.log.append(("field", issue["number"], field, value))
        self.items[issue["number"]]["values"][field] = value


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

    def test_milestone_and_readback_precede_ready(self):
        self.start()
        self.assertEqual(self.project.log[0], ("create-milestone", "P2"))
        self.assertEqual(self.project.log[-1], ("field", 2, "Status", "Ready"))
        self.assertLess(self.project.log.index(("readback",)), len(self.project.log) - 1)
        self.assertEqual(self.project.issue("P2-01")["milestone"]["number"], 2)
        self.assertEqual(self.project.values(self.project.issue("P2-01"))["Status"], "Todo")

    def test_api_failure_and_retry_reuse_milestone(self):
        self.project.fail_write = True
        with self.assertRaises(GuardError):
            self.start()
        self.assertEqual(self.project.values(self.project.issue("P2"))["Status"], "Todo")
        self.start()
        self.start()
        self.assertEqual(sum(row[0] == "create-milestone" for row in self.project.log), 1)
        self.assertEqual(self.project.values(self.project.issue("P2"))["Status"], "Ready")

    def test_failed_binding_readback_never_promotes_phase(self):
        self.project.bad_readback = True
        with self.assertRaises(GuardError):
            self.start()
        self.assertEqual(self.project.values(self.project.issue("P2"))["Status"], "Todo")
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
        self.project.items[5] = {"values": {"Phase": "P2", "Status": "Todo"}}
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
        self.project.issue("P2-01")["assignees"] = []
        result = self.project.audit()
        self.assertTrue(any(x["code"] == "invalid-kickoff" and "owner" in x["detail"] for x in result["findings"]))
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
                self.project.items[5] = {"values": {"Phase": "P2", "Status": "Todo"}}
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


class TransportTests(unittest.TestCase):
    def test_bootstrap_defaults_preserve_manual_field_values(self):
        project = Project.__new__(Project)
        project.items = {1: {"values": {"Status": "In Review", "Priority": "P0", "Target date": "2027-06-01"}}}
        project.fields = {}
        project.gh = Mock()
        project.set_values({"number": 1}, {"Status": "Todo", "Priority": "P1", "Target date": "2026-12-31"}, missing_only=True)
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
