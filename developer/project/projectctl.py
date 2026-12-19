#!/usr/bin/env python3
"""Repository-specific delivery tracking through the locally authenticated gh CLI."""
from __future__ import annotations

import argparse
import datetime as dt
import json
from pathlib import Path
import re
import subprocess
import sys
import time
from urllib.parse import urlparse

HERE = Path(__file__).resolve().parent
ACTIVE = {"Todo", "In Progress", "In Review"}
STATUSES = ["Backlog", "Todo", "In Progress", "In Review", "Done", "Cancelled"]
SELECTS = {
    "Status": STATUSES,
    "Phase": ["Unscheduled"] + [f"P{i}" for i in range(1, 9)],
    "Workstream": ["Governance", "Infrastructure", "Reading", "Data", "Learning", "Listening", "Writing / AI", "Release"],
    "Priority": ["P0", "P1", "P2"],
    "Health": ["On track", "At risk", "Blocked"],
}
VIEWS = {"Overview": "TABLE_LAYOUT", "Delivery Board": "BOARD_LAYOUT", "Roadmap": "ROADMAP_LAYOUT", "Review Queue": "TABLE_LAYOUT", "Risks & Blockers": "TABLE_LAYOUT"}
VIEW_FILTERS = {"Overview": "", "Delivery Board": '-label:"kind:roadmap" -label:"kind:phase"', "Roadmap": 'label:"kind:phase"', "Review Queue": 'status:"In Review"', "Risks & Blockers": 'health:"At risk",Blocked'}
VIEW_COLUMNS = {
    "Overview": ["Title", "Status", "Phase", "Workstream", "Priority", "Health", "Assignees", "Milestone", "Start date", "Target date", "Linked pull requests", "Sub-issues progress"],
    "Delivery Board": ["Title", "Assignees", "Phase", "Priority", "Health", "Milestone"],
    "Roadmap": ["Title", "Status", "Health", "Assignees", "Milestone"],
    "Review Queue": ["Title", "Phase", "Assignees", "Milestone", "Health", "Linked pull requests", "Target date"],
    "Risks & Blockers": ["Title", "Phase", "Status", "Health", "Assignees", "Target date"],
}
LABELS = {"kind:roadmap": "5319e7", "kind:phase": "7057ff", "kind:delivery": "0e8a16", "kind:governance": "1d76db"}
ACCEPTANCE = "<!-- evo-acceptance -->"
START = "<!-- evo-phase-start -->"


class GuardError(RuntimeError):
    pass


def require(condition, message):
    if not condition:
        raise GuardError(message)


def marker(key):
    return f"<!-- evo-project:{key} -->"


def key_of(issue):
    match = re.search(r"<!-- evo-project:([A-Z0-9-]+) -->", issue.get("body") or "")
    return match.group(1) if match else None


def unique(rows, description):
    require(len(rows) <= 1, f"Ambiguous {description}: resolve duplicates before continuing")
    return rows[0] if rows else None


def check_dates(start, target=None):
    try:
        first = dt.date.fromisoformat(start)
        last = dt.date.fromisoformat(target) if target is not None else None
    except (ValueError, TypeError):
        raise GuardError("Start and any target must be ISO dates (YYYY-MM-DD)") from None
    require(last is None or last >= first, "Target date must not precede start date")
    return first.isoformat(), last.isoformat() if last is not None else None


def check_evidence(urls):
    require(bool(urls), "At least one acceptance evidence URL is required")
    for value in urls:
        parsed = urlparse(value)
        require(parsed.scheme == "https" and parsed.hostname and not parsed.username and not parsed.password,
                "Evidence must use an HTTPS URL without embedded credentials")


def has_acceptance(issue):
    body = issue.get("body") or ""
    return ACCEPTANCE in body and bool(re.search(r"https://\S+", body.split(ACCEPTANCE, 1)[1]))


class Gh:
    def call(self, args, payload=None, read_only=False):
        for attempt in range(3 if read_only else 1):
            result = subprocess.run(["gh", *args], input=json.dumps(payload) if payload is not None else None,
                                    capture_output=True, text=True, encoding="utf-8")
            if not result.returncode:
                if not read_only:
                    time.sleep(1)  # Space writes as recommended for GitHub secondary limits.
                return json.loads(result.stdout) if result.stdout.strip() else None
            message = result.stderr.strip() or "GitHub CLI failed"
            transient = message.lower().endswith(": eof") or any(value in message.lower() for value in ("unexpected eof", "connection reset", "timed out", "timeout", "http 502", "http 503", "http 504"))
            if not read_only or not transient or attempt == 2:
                raise GuardError(message)
            time.sleep(attempt + 1)

    def rest(self, path, method="GET", data=None):
        args = ["api", path, "--method", method]
        if data is not None:
            args += ["--input", "-"]
        return self.call(args, data, read_only=method == "GET")

    def pages(self, path):
        rows, page = [], 1
        while True:
            sep = "&" if "?" in path else "?"
            batch = self.rest(f"{path}{sep}per_page=100&page={page}")
            require(isinstance(batch, list), f"Expected a list from {path}")
            rows.extend(batch)
            if len(batch) < 100:
                return rows
            page += 1

    def gql(self, query, **variables):
        response = self.call(["api", "graphql", "--input", "-"], {"query": query, "variables": variables}, read_only=query.lstrip().startswith("query"))
        require(not response.get("errors"), f"GraphQL request failed: {response.get('errors')}")
        return response["data"]


class Project:
    def __init__(self, config, gh=None):
        self.config, self.gh = config, gh or Gh()
        self.repo = config["repository"]
        self.base = f"repos/{self.repo}"
        self.phases = {p["key"]: p for p in config["phases"]}
        self.project = self.gh.gql('''query($owner:String!,$number:Int!){user(login:$owner){projectV2(number:$number){
            id number title url public closed readme repositories(first:100){nodes{nameWithOwner}}
            fields(first:100){nodes{... on ProjectV2Field{id name dataType} ... on ProjectV2SingleSelectField{id name options{id name color description}}}}
            views(first:100){nodes{id name layout filter}} workflows(first:100){nodes{id name enabled}}
        }}}''', owner=config["owner"], number=config["project_number"])["user"]["projectV2"]
        require(self.project is not None, "Create the named Project with gh project create, then record project_number in roadmap.json")
        require(self.project["title"] == config["project_title"], "Configured Project title does not match; refusing another project")
        self.fields = {x["name"]: x for x in self.project["fields"]["nodes"]}
        self.reload()

    def reload(self):
        self.all_issues = self.gh.pages(f"{self.base}/issues?state=all")
        self.issues = [x for x in self.all_issues if "pull_request" not in x]
        self.by_key = {}
        for issue in self.issues:
            key = key_of(issue)
            if key:
                require(key not in self.by_key, f"Duplicate stable marker {key}")
                self.by_key[key] = issue
        self.milestones = self.gh.pages(f"{self.base}/milestones?state=all")
        self.items, cursor = {}, None
        while True:
            data = self.gh.gql('''query($id:ID!,$cursor:String){node(id:$id){... on ProjectV2{items(first:100,after:$cursor){
                pageInfo{hasNextPage endCursor} nodes{id content{... on Issue{number repository{nameWithOwner}} ... on PullRequest{number repository{nameWithOwner}}}
                fieldValues(first:100){nodes{... on ProjectV2ItemFieldSingleSelectValue{name field{... on ProjectV2SingleSelectField{name}}}
                ... on ProjectV2ItemFieldDateValue{date field{... on ProjectV2Field{name}}}}}}
            }}}}''', id=self.project["id"], cursor=cursor)["node"]["items"]
            for item in data["nodes"]:
                content = item.get("content")
                if content and content["repository"]["nameWithOwner"].lower() == self.repo.lower():
                    item["values"] = {v["field"]["name"]: v.get("name", v.get("date")) for v in item["fieldValues"]["nodes"] if v}
                    self.items[content["number"]] = item
            if not data["pageInfo"]["hasNextPage"]:
                break
            cursor = data["pageInfo"]["endCursor"]

    def issue(self, key):
        require(key in self.by_key, f"Missing registered issue {key}; run bootstrap after updating the roadmap")
        return self.by_key[key]

    def values(self, issue):
        return self.items.get(issue["number"], {}).get("values", {})

    def patch(self, issue, **data):
        issue.update(self.gh.rest(f"{self.base}/issues/{issue['number']}", "PATCH", data))

    def add_item(self, issue):
        if issue["number"] not in self.items:
            value = self.gh.gql('''mutation($project:ID!,$content:ID!){addProjectV2ItemById(input:{projectId:$project,contentId:$content}){item{id}}}''',
                                project=self.project["id"], content=issue["node_id"])["addProjectV2ItemById"]["item"]
            self.items[issue["number"]] = {"id": value["id"], "values": {}}

    def set_value(self, issue, field, value, missing_only=False):
        self.set_values(issue, {field: value}, missing_only)

    def set_values(self, issue, values, missing_only=False):
        self.add_item(issue)
        item = self.items[issue["number"]]
        pending, variables, definitions, operations = {}, {}, [], []
        for field, value in values.items():
            if item["values"].get(field) == value or (missing_only and item["values"].get(field)):
                continue
            require(field in self.fields, f"Missing project field {field}")
            definition = self.fields[field]
            if "options" in definition:
                option = unique([o for o in definition["options"] if o["name"] == value], f"option {field}/{value}")
                require(option, f"Missing option {field}/{value}")
                data = {"singleSelectOptionId": option["id"]}
            else:
                data = {"date": value}
            name = f"v{len(variables)}"
            definitions.append(f"${name}:UpdateProjectV2ItemFieldValueInput!")
            operations.append(f"{name}:updateProjectV2ItemFieldValue(input:${name}){{projectV2Item{{id}}}}")
            variables[name] = {"projectId": self.project["id"], "itemId": item["id"], "fieldId": definition["id"], "value": data}
            pending[field] = value
        if variables:
            self.gh.gql("mutation(" + ",".join(definitions) + "){" + " ".join(operations) + "}", **variables)
            item["values"].update(pending)

    def children(self, issue):
        return self.gh.pages(f"{self.base}/issues/{issue['number']}/sub_issues")

    def link_child(self, parent, child):
        if child["id"] not in {x["id"] for x in self.children(parent)}:
            self.gh.rest(f"{self.base}/issues/{parent['number']}/sub_issues", "POST", {"sub_issue_id": child["id"]})

    def block_by(self, issue, dependency):
        existing = self.gh.pages(f"{self.base}/issues/{issue['number']}/dependencies/blocked_by")
        if dependency["id"] not in {x["id"] for x in existing}:
            self.gh.rest(f"{self.base}/issues/{issue['number']}/dependencies/blocked_by", "POST", {"issue_id": dependency["id"]})

    def milestone(self, phase):
        title = f"Phase {phase['key'][1:]} — {phase['name']}"
        return unique([m for m in self.milestones if marker(phase["key"]) in (m.get("description") or "") or m["title"] == title], f"milestone {phase['key']}")

    def ensure_milestone(self, phase):
        found = self.milestone(phase)
        if found:
            return found
        body = f"{marker(phase['key'])}\n\n{phase['summary']}\n\nPhase: {self.issue(phase['key'])['html_url']}\nCoordinator: @{self.config['coordinator']}\nDependencies: {', '.join(phase['depends_on']) or 'None'}\nTarget date: unset until agreed.\n\nAcceptance:\n" + "\n".join(f"- {x}" for x in phase["acceptance"])
        if phase.get("historical"):
            body += "\n\nRetrospective record of the 2026-12-19 branch acceptance. Main integration is P2.\n" + "\n".join(phase["evidence"])
        found = self.gh.rest(f"{self.base}/milestones", "POST", {"title": f"Phase {phase['key'][1:]} — {phase['name']}", "description": body})
        self.milestones.append(found)
        return found

    def ensure_issue(self, key, title, body, kind, phase="Unscheduled", workstream="Governance", historical=False):
        issue = self.by_key.get(key)
        created = issue is None
        if created:
            issue = self.gh.rest(f"{self.base}/issues", "POST", {"title": title, "body": f"{marker(key)}\n\n{body}", "labels": [f"kind:{kind}"]})
            self.by_key[key] = issue
            self.issues.append(issue)
        if created and historical:
            self.patch(issue, state="closed", state_reason="completed")
        status = "Done" if historical and issue["state"] == "closed" else "Backlog"
        self.set_values(issue, {"Phase": phase, "Workstream": workstream, "Priority": "P1", "Health": "On track", "Status": status}, missing_only=True)
        # A new historical record must override the asynchronous item-added Backlog default.
        if created and historical:
            self.set_value(issue, "Status", "Done")
        return issue

    def configure(self):
        if not self.project["public"]:
            self.gh.gql('''mutation($id:ID!){updateProjectV2(input:{projectId:$id,public:true}){projectV2{id}}}''', id=self.project["id"])
        repo = self.gh.rest(self.base)
        if self.repo not in {r["nameWithOwner"] for r in self.project["repositories"]["nodes"]}:
            self.gh.gql('''mutation($project:ID!,$repo:ID!){linkProjectV2ToRepository(input:{projectId:$project,repositoryId:$repo}){repository{id}}}''', project=self.project["id"], repo=repo["node_id"])
        for name, options in SELECTS.items():
            if name not in self.fields:
                print(f"Creating field: {name}", file=sys.stderr, flush=True)
                self.fields[name] = self.gh.call(["project", "field-create", str(self.config["project_number"]), "--owner", self.config["owner"], "--name", name, "--data-type", "SINGLE_SELECT", "--single-select-options", ",".join(options), "--format", "json"])
            else:
                current = self.fields[name].get("options")
                require(current is not None, f"Field {name} has an unexpected type")
                additions = [v for v in options if v not in {o["name"] for o in current}]
                if additions:
                    known = {o["name"]: o for o in current}
                    ordered = [known.get(v, {"name": v, "color": "GRAY", "description": ""}) for v in options]
                    ordered += [o for o in current if o["name"] not in options]
                    self.gh.gql('''mutation($input:UpdateProjectV2FieldInput!){updateProjectV2Field(input:$input){projectV2Field{... on ProjectV2SingleSelectField{id}}}}''',
                                input={"fieldId": self.fields[name]["id"], "singleSelectOptions": ordered})
        for name in ("Start date", "Target date"):
            if name not in self.fields:
                print(f"Creating field: {name}", file=sys.stderr, flush=True)
                self.fields[name] = self.gh.call(["project", "field-create", str(self.config["project_number"]), "--owner", self.config["owner"], "--name", name, "--data-type", "DATE", "--format", "json"])
        current_labels = {x["name"] for x in self.gh.pages(f"{self.base}/labels")}
        for name, color in LABELS.items():
            if name not in current_labels:
                self.gh.rest(f"{self.base}/labels", "POST", {"name": name, "color": color, "description": "Unified development tracking: " + name.split(":")[1]})
        # Preserve existing views; grouping and roadmap date mapping are configured in the UI.
        views = self.project["views"]["nodes"]
        for name, layout in VIEWS.items():
            found = unique([v for v in views if v["name"] == name], f"view {name}")
            if not found:
                print(f"Creating view: {name}", file=sys.stderr, flush=True)
                configuration = {} if layout == "ROADMAP_LAYOUT" else {"visibleFieldIds": [self.fields[field]["id"] for field in VIEW_COLUMNS[name]]}
                empty_default = next((v for v in views if v["name"] == "View 1"), None) if name == "Overview" else None
                if empty_default:
                    self.gh.gql('''mutation($input:UpdateProjectV2ViewInput!){updateProjectV2View(input:$input){projectV2View{id}}}''', input={"viewId": empty_default["id"], "name": name, "layout": layout, "filter": VIEW_FILTERS[name], "configuration": configuration})
                else:
                    created = self.gh.gql('''mutation($input:CreateProjectV2ViewInput!){createProjectV2View(input:$input){projectV2View{id}}}''', input={"projectId": self.project["id"], "name": name, "layout": layout, "configuration": configuration})["createProjectV2View"]["projectV2View"]
                    self.gh.gql('''mutation($input:UpdateProjectV2ViewInput!){updateProjectV2View(input:$input){projectV2View{id}}}''', input={"viewId": created["id"], "filter": VIEW_FILTERS[name]})
        if not self.project.get("readme"):
            self.gh.gql('''mutation($input:UpdateProjectV2Input!){updateProjectV2(input:$input){projectV2{id}}}''', input={"projectId": self.project["id"], "readme": (HERE / "PROJECT.md").read_text(encoding="utf-8")})

    def bootstrap(self):
        self.configure()
        refreshed = Project(self.config, self.gh)
        self.__dict__.update(refreshed.__dict__)
        root = self.ensure_issue("ROADMAP", "[Roadmap] EVO-in-Android product delivery", (HERE / "PROJECT.md").read_text(encoding="utf-8"), "roadmap")
        governance = self.ensure_issue("GOVERNANCE", "[Governance] Deploy unified project management", "Deploy the public Project, roadmap, lifecycle tooling and weekly read-only audit.\n\nAcceptance: verify fields, views, hierarchy, milestones, built-in workflows, idempotency, lifecycle guards and the Friday 18:00 Asia/Shanghai heartbeat. Review and integration of the tooling PR remain separately tracked. This cross-phase management item has no product milestone and does not start P2.", "governance")
        self.link_child(root, governance)
        for phase in self.config["phases"]:
            print(f"Preparing phase: {phase['key']}", file=sys.stderr, flush=True)
            body = phase["summary"] + "\n\n## Acceptance\n\n" + "\n".join(f"- {x}" for x in phase["acceptance"])
            body += "\n\n## Kickoff\n\nVerify the milestone, delivery breakdown, phase owner and actual start date before Todo. A target date is optional until agreed. Creation alone means Backlog; assign each delivery when dispatched."
            if phase.get("historical"):
                body += "\n\n" + ACCEPTANCE + "\nHistorical branch acceptance (2026-12-19); main integration belongs to P2.\n" + "\n".join(phase["evidence"])
            parent = self.ensure_issue(phase["key"], f"[{phase['key']}] {phase['name']}", body, "phase", phase["key"], phase["workstream"], phase.get("historical", False))
            self.link_child(root, parent)
            for task in phase["tasks"]:
                body = "## Acceptance\n\n" + "\n".join(f"- {x}" for x in task["acceptance"])
                if phase.get("historical"):
                    body += "\n\n" + ACCEPTANCE + "\n" + "\n".join(phase["evidence"])
                child = self.ensure_issue(task["key"], f"[{task['key']}] {task['title']}", body, "delivery", phase["key"], task.get("workstream", phase["workstream"]), phase.get("historical", False))
                self.link_child(parent, child)
            if phase["key"] in {"P1", "P2"}:
                milestone = self.ensure_milestone(phase)
                for key in [phase["key"]] + [t["key"] for t in phase["tasks"]]:
                    issue = self.issue(key)
                    if not issue.get("milestone"):
                        self.patch(issue, milestone=milestone["number"])
                if phase.get("historical") and milestone["state"] != "closed" and all(self.issue(k)["state"] == "closed" for k in [phase["key"]] + [t["key"] for t in phase["tasks"]]):
                    self.gh.rest(f"{self.base}/milestones/{milestone['number']}", "PATCH", {"state": "closed"})
        for phase in self.config["phases"]:
            for dep in phase["depends_on"]:
                self.block_by(self.issue(phase["key"]), self.issue(dep))
            for task in phase["tasks"]:
                for dep in task["depends_on"]:
                    self.block_by(self.issue(task["key"]), self.issue(dep))
        self.reload()
        for issue in self.all_issues:
            self.add_item(issue)
        return {"project": self.project["url"], "issues": {key: issue["html_url"] for key, issue in self.by_key.items()}, "milestones": [{"title": m["title"], "url": m["html_url"], "state": m["state"]} for m in self.milestones]}

    def deliveries(self, phase):
        parent = self.issue(phase["key"])
        children = self.children(parent)
        registered = {t["key"] for t in phase["tasks"]}
        require(registered, f"{phase['key']} needs a reviewed delivery breakdown in roadmap.json")
        require(registered.issubset({key_of(c) for c in children}), "Registered deliveries are missing native parent links")
        numbers = {c["number"] for c in children}
        milestone = self.milestone(phase)
        for issue in self.issues:
            if issue["number"] != parent["number"] and (self.values(issue).get("Phase") == phase["key"] or (milestone and (issue.get("milestone") or {}).get("number") == milestone["number"])):
                numbers.add(issue["number"])
        require(numbers.issubset(self.items), "Every delivery must belong to the unified Project")
        return [x for x in self.issues if x["number"] in numbers]

    def check_predecessors(self, phase):
        for key in phase["depends_on"]:
            parent, milestone = self.issue(key), self.milestone(self.phases[key])
            require(parent["state"] == "closed" and parent.get("state_reason") == "completed" and self.values(parent).get("Status") == "Done"
                    and has_acceptance(parent) and milestone and milestone["state"] == "closed", f"Predecessor {key} has not been accepted")
            require(self.values(parent).get("Health") != "Blocked", f"Predecessor {key} remains blocked")
            self.check_delivery_acceptance(self.phases[key], milestone)

    def check_delivery_acceptance(self, phase, milestone):
        require(milestone, "Phase milestone is missing")
        for issue in self.deliveries(phase):
            require(issue["state"] == "closed" and issue.get("state_reason") == "completed" and self.values(issue).get("Status") == "Done", f"Delivery #{issue['number']} is not completed and accepted")
            require(has_acceptance(issue), f"Delivery #{issue['number']} lacks acceptance evidence in its body")
            require(self.values(issue).get("Health") != "Blocked", f"Delivery #{issue['number']} remains blocked")
            require((issue.get("milestone") or {}).get("number") == milestone["number"], f"Delivery #{issue['number']} has a different milestone")
        require(not any(x["state"] == "open" and "pull_request" in x and ((x.get("milestone") or {}).get("number") == milestone["number"] or self.values(x).get("Phase") == phase["key"]) for x in self.all_issues), "Phase still has open pull requests")

    def check_dispatch(self, issue, phase):
        require(issue.get("assignees"), f"Delivery #{issue['number']} needs an owner")
        dependencies = self.gh.pages(f"{self.base}/issues/{issue['number']}/dependencies/blocked_by")
        linked = {x["number"] for x in dependencies}
        definition = next((task for task in phase["tasks"] if task["key"] == key_of(issue)), {})
        for key in definition.get("depends_on", []):
            require(key in self.by_key and self.by_key[key]["number"] in linked,
                    f"Delivery #{issue['number']} is missing native dependency {key}")
        for dependency in dependencies:
            require(dependency["state"] == "closed" and dependency.get("state_reason") == "completed"
                    and self.values(dependency).get("Status") == "Done" and has_acceptance(dependency)
                    and self.values(dependency).get("Health") != "Blocked",
                    f"Delivery #{issue['number']} dependency #{dependency['number']} has not been accepted")

    def start_phase(self, key, start, target, owner):
        start, target = check_dates(start, target)
        require(owner and re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9-]*", owner), "A GitHub phase owner is required")
        phase, parent = self.phases[key], self.issue(key)
        require(not phase.get("historical"), "Historical phases cannot be started")
        require(parent["state"] == "open", "Cannot start a closed phase")
        self.check_predecessors(phase)
        children = self.deliveries(phase)
        require(self.values(parent).get("Status") in {"Backlog", "Todo"}, "Phase must be Backlog or Todo; dispatch further work without resetting an active or completed phase")
        existing = self.milestone(phase)
        require(not existing or existing["state"] == "open", "Phase milestone is closed")
        project_target = self.values(parent).get("Target date") or None
        milestone_target = ((existing or {}).get("due_on") or "")[:10] or None
        if target is None:
            require(project_target == milestone_target, "Milestone and phase target dates differ; reconcile them explicitly")
            target = project_target
        else:
            require(project_target in (None, target), "Existing Target date differs; reconcile the schedule explicitly")
            require(milestone_target in (None, target), "Existing milestone target differs; reconcile it explicitly")
        start, target = check_dates(start, target)
        require(not parent.get("assignees") or owner in {x["login"] for x in parent["assignees"]}, "Existing phase owner differs; reconcile ownership explicitly")
        for issue in [parent, *children]:
            require(self.values(issue).get("Phase") == key, f"Issue #{issue['number']} has a different Phase")
            if issue == parent or self.values(issue).get("Status") in ACTIVE:
                require(self.values(issue).get("Health") != "Blocked", f"Issue #{issue['number']} is blocked")
                if issue != parent:
                    self.check_dispatch(issue, phase)
            assigned = issue.get("milestone")
            require(not assigned or (existing and assigned["number"] == existing["number"]), f"Issue #{issue['number']} belongs to another milestone")
        require((self.values(parent).get("Start date") or None) in (None, start), "Existing Start date differs; reconcile the schedule explicitly")
        # Everything above is read-only. Publish milestone and links before changing lifecycle state.
        milestone = self.ensure_milestone(phase)
        description = milestone.get("description") or ""
        changes = {}
        if START not in description:
            changes["description"] = description + f"\n\n{START}\nStart: {start}\nTarget date: {target or 'not scheduled'}\nPhase owner: @{owner}\nDeliveries are assigned individually when dispatched.\n"
        if target is not None and (milestone.get("due_on") or "")[:10] != target:
            changes["due_on"] = target + "T00:00:00Z"
        if changes:
            self.gh.rest(f"{self.base}/milestones/{milestone['number']}", "PATCH", changes)
        for issue in [parent, *children]:
            changes = {}
            if (issue.get("milestone") or {}).get("number") != milestone["number"]:
                changes["milestone"] = milestone["number"]
            if issue == parent and not issue.get("assignees"):
                changes["assignees"] = [owner]
            if changes:
                self.patch(issue, **changes)
        self.set_value(parent, "Start date", start)
        if target is not None:
            self.set_value(parent, "Target date", target)
        if START not in parent["body"]:
            self.patch(parent, body=parent["body"] + f"\n\n{START}\nStart: {start}\nTarget: {target or 'not scheduled'}\nPhase owner: @{owner}\nDeliveries are assigned individually when dispatched.\n")
        self.reload()
        parent = self.issue(key)
        milestone = self.milestone(phase)
        require(milestone["state"] == "open" and ((milestone.get("due_on") or "")[:10] or None) == target, "Milestone schedule readback failed")
        for issue in [parent, *self.deliveries(phase)]:
            require((issue.get("milestone") or {}).get("number") == milestone["number"], f"Issue #{issue['number']} binding readback failed")
            if issue != parent and self.values(issue).get("Status") in ACTIVE:
                self.check_dispatch(issue, phase)
        require(owner in {x["login"] for x in parent.get("assignees", [])}, "Phase owner readback failed")
        require(self.values(parent).get("Start date") == start and (self.values(parent).get("Target date") or None) == target and START in parent["body"], "Phase schedule readback failed")
        require(self.values(parent).get("Status") in {"Backlog", "Todo"}, "Phase state changed during kickoff; read its state before continuing")
        self.set_value(parent, "Status", "Todo")
        self.reload()
        require(self.values(self.issue(key)).get("Status") == "Todo", "Phase status readback failed")
        return {"phase": key, "status": "Todo", "milestone": milestone["html_url"]}

    def close_phase(self, key, evidence):
        check_evidence(evidence)
        phase, parent = self.phases[key], self.issue(key)
        self.check_predecessors(phase)
        milestone = self.milestone(phase)
        require(milestone, "Phase milestone is missing")
        require((parent.get("milestone") or {}).get("number") == milestone["number"], "Phase parent has a different milestone")
        require(parent.get("state_reason") != "not_planned", "A cancelled phase cannot be accepted")
        require(self.values(parent).get("Status") in {"In Review", "Done"}, "Phase must be In Review before acceptance")
        require(phase.get("historical") or START in (parent.get("body") or ""), "Phase kickoff was not recorded")
        require(self.values(parent).get("Health") != "Blocked", "Phase is blocked")
        self.check_delivery_acceptance(phase, milestone)
        if not has_acceptance(parent):
            self.patch(parent, body=parent["body"] + "\n\n" + ACCEPTANCE + "\nPhase acceptance evidence:\n" + "\n".join(evidence))
        if parent["state"] != "closed":
            self.patch(parent, state="closed", state_reason="completed")
        self.set_value(parent, "Status", "Done")
        self.gh.rest(f"{self.base}/milestones/{milestone['number']}", "PATCH", {"state": "closed"})
        self.reload()
        parent = self.issue(key)
        require(self.milestone(phase)["state"] == "closed" and self.values(parent).get("Status") == "Done"
                and parent["state"] == "closed" and parent.get("state_reason") == "completed" and has_acceptance(parent), "Phase closure readback failed")
        return {"phase": key, "status": "Done", "milestone": milestone["html_url"]}

    def audit(self, now=None):
        now = now or dt.datetime.now(dt.timezone.utc)
        findings = []
        def report(code, issue, detail, severity="error"):
            findings.append({"code": code, "severity": severity, "issue": issue.get("number") if issue else None, "url": issue.get("html_url") if issue else self.project["url"], "detail": detail})
        if not self.project["public"] or self.project["closed"]:
            report("project-state", None, "Project must remain public and open")
        if self.repo not in {r["nameWithOwner"] for r in self.project["repositories"]["nodes"]}:
            report("missing-repository-link", None, self.repo)
        for name in [*SELECTS, "Start date", "Target date"]:
            if name not in self.fields:
                report("missing-field", None, name)
        if "Status" in self.fields:
            options = self.fields["Status"].get("options")
            if options is None:
                report("invalid-status-field", None, "Status must be a single-select field")
            else:
                for status in STATUSES:
                    if not any(option["name"] == status for option in options):
                        report("missing-status-option", None, status)
        for name, layout in VIEWS.items():
            if not any(v["name"] == name and v["layout"] == layout for v in self.project["views"]["nodes"]):
                report("missing-view", None, name)
        workflows = {w["name"]: w["enabled"] for w in self.project["workflows"]["nodes"]}
        for name in ("Item added to project", "Pull request merged", "Auto-add to project"):
            if not workflows.get(name):
                report("workflow-disabled", None, name)
        for name in ("Auto-close issue", "Item closed", "Pull request linked to issue"):
            if workflows.get(name):
                report("unsafe-status-workflow", None, name)
        root = self.by_key.get("ROADMAP")
        if root:
            root_children = {x["number"] for x in self.children(root)}
            for key in ["GOVERNANCE", *self.phases]:
                if key not in self.by_key or self.by_key[key]["number"] not in root_children:
                    report("missing-roadmap-child", root, key)
        else:
            report("missing-roadmap", None, "Overall roadmap issue is missing")
        for phase in self.config["phases"]:
            parent = self.by_key.get(phase["key"])
            if not parent:
                continue
            children = {x["number"] for x in self.children(parent)}
            for task in phase["tasks"]:
                child = self.by_key.get(task["key"])
                if not child or child["number"] not in children:
                    report("missing-delivery-child", parent, task["key"])
                elif self.values(child).get("Phase") != phase["key"]:
                    report("wrong-delivery-phase", child, f"Registry requires {phase['key']}")
            for definition in [phase, *phase["tasks"]]:
                issue = self.by_key.get(definition["key"])
                dependencies = definition.get("depends_on", [])
                if issue and dependencies:
                    linked = {x["number"] for x in self.gh.pages(f"{self.base}/issues/{issue['number']}/dependencies/blocked_by")}
                    for dependency in dependencies:
                        if dependency not in self.by_key or self.by_key[dependency]["number"] not in linked:
                            report("missing-native-dependency", issue, dependency)
            milestone = self.milestone(phase)
            if milestone and milestone["state"] == "closed" and (self.values(parent).get("Status") != "Done" or not has_acceptance(parent)):
                report("premature-milestone-close", parent, "Closed milestone needs recorded phase acceptance and Done")
        for issue in self.all_issues:
            values, key = self.values(issue), key_of(issue)
            labels = {x["name"] for x in issue.get("labels", [])}
            management = key in {"ROADMAP", "GOVERNANCE"} or "kind:governance" in labels
            if issue["number"] not in self.items:
                report("missing-project", issue, "Item is outside the unified Project")
                continue
            phase_key, status = values.get("Phase"), values.get("Status")
            if not status:
                report("missing-status", issue, "Set an explicit lifecycle state")
            elif status not in STATUSES:
                report("invalid-status", issue, f"Unsupported lifecycle state: {status}")
            if status in ACTIVE and not issue.get("assignees"):
                report("missing-assignee", issue, "Dispatched work requires an owner")
            if not management and phase_key not in self.phases:
                report("missing-phase", issue, "Triage the item into a phase")
            phase = self.phases.get(phase_key)
            if phase:
                milestone = self.milestone(phase)
                parent = self.by_key.get(phase_key)
                started = parent and self.values(parent).get("Status") in ACTIVE | {"Done"}
                if milestone and (issue.get("milestone") or {}).get("number") != milestone["number"]:
                    report("milestone-mismatch", issue, f"Expected {phase_key} milestone")
                if status in ACTIVE and (not milestone or not started or not issue.get("assignees")):
                    report("kickoff-bypass", issue, "Active work requires an active phase, milestone and owner")
                if parent == issue and status in ACTIVE:
                    try:
                        check_dates(values.get("Start date"), values.get("Target date") or None)
                        require(START in (issue.get("body") or ""), "Missing recorded kickoff")
                        require(milestone and milestone["state"] == "open", "Active phase needs an open milestone")
                        require(((milestone.get("due_on") or "")[:10] or None) == (values.get("Target date") or None), "Milestone and phase target dates differ")
                        self.check_predecessors(phase)
                        self.deliveries(phase)
                    except GuardError as exc:
                        report("invalid-kickoff", issue, str(exc))
                elif parent != issue and status in ACTIVE and "pull_request" not in issue:
                    try:
                        self.check_dispatch(issue, phase)
                    except GuardError as exc:
                        report("invalid-dispatch", issue, str(exc))
                if parent == issue and (status == "Done" or (issue["state"] == "closed" and issue.get("state_reason") == "completed")):
                    if not milestone or milestone["state"] != "closed" or status != "Done":
                        report("incomplete-phase-close", issue, "Phase closure requires Done and a closed milestone")
                    try:
                        self.check_delivery_acceptance(phase, milestone)
                    except GuardError as exc:
                        report("invalid-phase-acceptance", issue, str(exc))
            if values.get("Health") in {"Blocked", "At risk"}:
                report("delivery-risk", issue, values["Health"], "warning")
            if status in ACTIVE:
                if values.get("Target date") and values["Target date"] < now.date().isoformat():
                    report("overdue", issue, "Target date has passed", "warning")
                updated = dt.datetime.fromisoformat(issue["updated_at"].replace("Z", "+00:00"))
                if status == "In Progress" and now - updated >= dt.timedelta(days=7):
                    report("stale", issue, "No issue/PR update for seven days; check project activity before escalating", "warning")
            if "pull_request" not in issue:
                if status == "Done" and (issue["state"] != "closed" or issue.get("state_reason") != "completed"):
                    report("false-completion", issue, "Done requires a completed issue, not cancellation")
                if (status == "Done" or (issue["state"] == "closed" and issue.get("state_reason") == "completed")) and not has_acceptance(issue):
                    report("missing-acceptance", issue, "Record acceptance URLs after <!-- evo-acceptance --> in the issue body")
                if issue["state"] == "closed" and issue.get("state_reason") == "not_planned" and status != "Cancelled":
                    report("cancellation-state", issue, "Cancelled work must not count as delivered")
        progress = {}
        for phase in self.config["phases"]:
            leaves = [x for x in self.issues if "kind:delivery" in {v["name"] for v in x.get("labels", [])} and self.values(x).get("Phase") == phase["key"]]
            accepted = [x for x in leaves if x["state"] == "closed" and x.get("state_reason") == "completed" and self.values(x).get("Status") == "Done" and self.values(x).get("Health") != "Blocked" and has_acceptance(x)]
            progress[phase["key"]] = {"accepted_deliveries": len(accepted), "deliveries": len(leaves), "status": self.values(self.by_key[phase["key"]]).get("Status") if phase["key"] in self.by_key else "Missing"}
            if phase["key"] not in self.by_key:
                report("missing-phase-issue", None, phase["key"])
        latest = {}
        workflows = self.gh.rest(f"{self.base}/actions/workflows?per_page=100")["workflows"]
        for workflow in workflows:
            if workflow["name"] not in {"Android", "Publish original commits to Base"}:
                continue
            runs = self.gh.rest(f"{self.base}/actions/workflows/{workflow['id']}/runs?per_page=30")["workflow_runs"]
            for run in runs:
                group = f"{run['name']} / {run['head_branch']}"
                latest.setdefault(group, {"status": run["status"], "conclusion": run["conclusion"], "url": run["html_url"], "sha": run["head_sha"]})
        findings.sort(key=lambda x: (x["code"], x["issue"] or 0))
        return {"project": self.project["url"], "findings": findings, "progress": progress, "latest_workflows": latest}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--config", type=Path, default=HERE / "roadmap.json")
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("bootstrap", help="Idempotently seed tracking; never start a phase")
    commands.add_parser("audit", help="Read-only JSON audit; exit 1 when structural errors exist")
    start = commands.add_parser("start-phase", help="Verify phase readiness before Todo; dispatch deliveries individually")
    start.add_argument("phase")
    start.add_argument("--start", required=True)
    start.add_argument("--target", help="Agreed target date; omit to preserve the existing schedule or leave it unset")
    start.add_argument("--owner", required=True)
    close = commands.add_parser("close-phase", help="Accept a reviewed phase and close its milestone")
    close.add_argument("phase")
    close.add_argument("--evidence", action="append", required=True)
    args = parser.parse_args()
    try:
        config = json.loads(args.config.read_text(encoding="utf-8"))
        require(config["version"] == 1, "Unsupported roadmap version")
        if hasattr(args, "phase"):
            require(args.phase in {p["key"] for p in config["phases"]}, "Unknown phase")
        if args.command == "start-phase":
            check_dates(args.start, args.target)
        if args.command == "close-phase":
            check_evidence(args.evidence)
        project = Project(config)
        if args.command == "bootstrap":
            result = project.bootstrap()
        elif args.command == "start-phase":
            result = project.start_phase(args.phase, args.start, args.target, args.owner)
        elif args.command == "close-phase":
            result = project.close_phase(args.phase, args.evidence)
        else:
            result = project.audit()
        print(json.dumps(result, indent=2, ensure_ascii=False))
        return int(any(x["severity"] == "error" for x in result.get("findings", [])))
    except (GuardError, KeyError, FileNotFoundError) as exc:
        print(f"projectctl: {exc}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8")
    raise SystemExit(main())
