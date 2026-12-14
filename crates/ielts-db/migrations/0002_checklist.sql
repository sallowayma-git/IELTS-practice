-- Schema version 10: the checklist. Adds tables only; every shipped (v9) table
-- and row stays as it is. Rows are carried over by 0002_checklist_carry.sql.

CREATE TABLE checklist_lists (
  -- Built-in lists use fixed ids; those ids double as the practice category.
  id TEXT PRIMARY KEY NOT NULL,
  name TEXT NOT NULL CHECK (trim(name) <> ''),
  color TEXT NOT NULL,
  builtin INTEGER NOT NULL DEFAULT 0 CHECK (builtin IN (0, 1)),
  position INTEGER NOT NULL,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);

CREATE TABLE checklist_tasks (
  id TEXT PRIMARY KEY NOT NULL,
  list_id TEXT NOT NULL REFERENCES checklist_lists(id),
  -- One level only; enforced by the write path.
  parent_id TEXT REFERENCES checklist_tasks(id) ON DELETE CASCADE,
  -- An empty title on a probe task means "show the skill label".
  title TEXT NOT NULL,
  note TEXT NOT NULL DEFAULT '',
  due_date TEXT CHECK (due_date IS NULL OR due_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
  -- Minute of the local day it starts at; it runs for estimated_minutes.
  start_minute INTEGER CHECK (start_minute BETWEEN 0 AND 1439),
  -- The weekdays it returns on, Monday = 1: '1234567' is daily, '135' Mon/Wed/Fri.
  repeat_days TEXT CHECK (repeat_days <> '' AND repeat_days NOT GLOB '*[^1-7]*'),
  -- The last day it may return; NULL = never ends.
  repeat_until TEXT CHECK (repeat_until GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
  priority INTEGER NOT NULL DEFAULT 0 CHECK (priority BETWEEN 0 AND 3),
  pinned INTEGER NOT NULL DEFAULT 0 CHECK (pinned IN (0, 1)),
  -- The learner's own order, across every list. Only comparisons matter.
  position INTEGER NOT NULL DEFAULT 0,
  estimated_minutes INTEGER CHECK (estimated_minutes IS NULL OR estimated_minutes >= 0),
  origin TEXT NOT NULL CHECK (origin IN ('user', 'rule', 'nina')),
  skill_probe TEXT CHECK (skill_probe IS NULL OR json_valid(skill_probe)),
  why_text TEXT,
  status TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'done', 'abandoned')),
  closed_at TEXT,
  -- Submissions after this instant may complete the task; NULL = only by hand.
  armed_at TEXT,
  -- The attempt or dictation session that completed the task.
  receipt_id TEXT UNIQUE,
  focus_seconds INTEGER NOT NULL DEFAULT 0 CHECK (focus_seconds >= 0),
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  CHECK (trim(title) <> '' OR skill_probe IS NOT NULL),
  CHECK (repeat_days IS NULL OR due_date IS NOT NULL),
  CHECK (start_minute IS NULL OR due_date IS NOT NULL),
  CHECK (repeat_until IS NULL OR repeat_days IS NOT NULL),
  CHECK ((status = 'open') = (closed_at IS NULL)),
  CHECK (receipt_id IS NULL OR status = 'done')
);

CREATE INDEX idx_checklist_tasks_status_due ON checklist_tasks(status, due_date);
CREATE INDEX idx_checklist_tasks_list ON checklist_tasks(list_id);
CREATE INDEX idx_checklist_tasks_parent ON checklist_tasks(parent_id);
CREATE INDEX idx_checklist_tasks_closed ON checklist_tasks(closed_at);

CREATE TRIGGER trg_delete_gate_checklist_lists
BEFORE DELETE ON checklist_lists
WHEN COALESCE((SELECT open FROM delete_gate WHERE singleton = 1), 0) = 0
BEGIN
  SELECT RAISE(ABORT, 'delete_gate: checklist_lists may only be deleted through an explicit user path');
END;

CREATE TRIGGER trg_delete_gate_checklist_tasks
BEFORE DELETE ON checklist_tasks
WHEN COALESCE((SELECT open FROM delete_gate WHERE singleton = 1), 0) = 0
BEGIN
  SELECT RAISE(ABORT, 'delete_gate: checklist_tasks may only be deleted through an explicit user path');
END;
