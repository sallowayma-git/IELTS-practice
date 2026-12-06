-- Version 45: O(1) freshness check for the learning observation projection.
--
-- The projection (learner_observations) is a pure function of learning_events.
-- Proving it current used to mean loading and hashing both tables on every
-- read. `learning_ledger_epoch` is a one-row change counter bumped by triggers
-- on every INSERT/UPDATE/DELETE of either table, so "nothing changed since the
-- last completed run" is a single integer comparison.
--
-- The projector stores the epoch (after its own derived-row writes) on the
-- completed run in `learning_projection_runs.ledger_epoch`. Existing runs have
-- NULL, which counts as stale: exactly one rebuild after upgrade. The counter is
-- not backed up; a restore writes through these triggers and so also leaves any
-- stored run stale.
--
-- WARNING: DROP TABLE removes a table's triggers. Any future migration that
-- rebuilds learning_events or learner_observations (create/copy/drop/rename,
-- as 0028 did) MUST recreate the six trg_ledger_epoch_* triggers, or reads
-- will treat a stale projection as fresh. tests/cognitive_read.rs pins them.

CREATE TABLE IF NOT EXISTS learning_ledger_epoch (
  singleton INTEGER PRIMARY KEY NOT NULL CHECK (singleton = 1),
  epoch INTEGER NOT NULL
);

INSERT OR IGNORE INTO learning_ledger_epoch (singleton, epoch) VALUES (1, 0);

ALTER TABLE learning_projection_runs ADD COLUMN ledger_epoch INTEGER;

CREATE TRIGGER IF NOT EXISTS trg_ledger_epoch_events_insert
AFTER INSERT ON learning_events
BEGIN
  UPDATE learning_ledger_epoch SET epoch = epoch + 1 WHERE singleton = 1;
END;

CREATE TRIGGER IF NOT EXISTS trg_ledger_epoch_events_update
AFTER UPDATE ON learning_events
BEGIN
  UPDATE learning_ledger_epoch SET epoch = epoch + 1 WHERE singleton = 1;
END;

CREATE TRIGGER IF NOT EXISTS trg_ledger_epoch_events_delete
AFTER DELETE ON learning_events
BEGIN
  UPDATE learning_ledger_epoch SET epoch = epoch + 1 WHERE singleton = 1;
END;

CREATE TRIGGER IF NOT EXISTS trg_ledger_epoch_observations_insert
AFTER INSERT ON learner_observations
BEGIN
  UPDATE learning_ledger_epoch SET epoch = epoch + 1 WHERE singleton = 1;
END;

CREATE TRIGGER IF NOT EXISTS trg_ledger_epoch_observations_update
AFTER UPDATE ON learner_observations
BEGIN
  UPDATE learning_ledger_epoch SET epoch = epoch + 1 WHERE singleton = 1;
END;

CREATE TRIGGER IF NOT EXISTS trg_ledger_epoch_observations_delete
AFTER DELETE ON learner_observations
BEGIN
  UPDATE learning_ledger_epoch SET epoch = epoch + 1 WHERE singleton = 1;
END;
