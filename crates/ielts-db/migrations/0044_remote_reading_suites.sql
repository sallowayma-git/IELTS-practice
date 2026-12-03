CREATE TABLE remote_reading_suites (
    id TEXT PRIMARY KEY NOT NULL,
    owner TEXT NOT NULL,
    request_id TEXT NOT NULL,
    restarted_from TEXT,
    created_at TEXT NOT NULL,
    completed_at TEXT,
    UNIQUE (owner, request_id)
);

CREATE TABLE remote_reading_suite_snapshots (
    id TEXT PRIMARY KEY NOT NULL,
    asset_id TEXT NOT NULL,
    fingerprint TEXT NOT NULL,
    asset_json TEXT CHECK (asset_json IS NULL OR json_type(asset_json) IS 'object'),
    payload_json TEXT NOT NULL CHECK (json_type(payload_json) IS 'object')
);

CREATE TABLE remote_reading_suite_parts (
    suite_id TEXT NOT NULL REFERENCES remote_reading_suites(id) ON DELETE CASCADE,
    part INTEGER NOT NULL CHECK (part BETWEEN 1 AND 3),
    provider TEXT NOT NULL CHECK (provider IN ('local', 'jiufen')),
    unit_id TEXT NOT NULL,
    title TEXT NOT NULL,
    submission_id TEXT NOT NULL UNIQUE,
    snapshot_id TEXT REFERENCES remote_reading_suite_snapshots(id),
    answers_json TEXT NOT NULL DEFAULT '{}' CHECK (json_type(answers_json) IS 'object'),
    duration_ms INTEGER NOT NULL DEFAULT 0 CHECK (duration_ms >= 0),
    load_error TEXT,
    submitting INTEGER NOT NULL DEFAULT 0 CHECK (submitting IN (0, 1)),
    receipt_id TEXT,
    correct_count INTEGER,
    total_count INTEGER,
    review_json TEXT CHECK (review_json IS NULL OR json_type(review_json) IS 'object'),
    PRIMARY KEY (suite_id, part),
    UNIQUE (suite_id, provider, unit_id),
    CHECK (submitting = 0 OR snapshot_id IS NOT NULL),
    CHECK (
        (review_json IS NULL AND correct_count IS NULL AND total_count IS NULL AND receipt_id IS NULL)
        OR
        (review_json IS NOT NULL AND snapshot_id IS NOT NULL AND submitting = 0
         AND correct_count IS NOT NULL AND total_count IS NOT NULL
         AND correct_count BETWEEN 0 AND total_count AND total_count > 0
         AND ((provider = 'jiufen' AND receipt_id IS NOT NULL)
              OR (provider = 'local' AND receipt_id IS NULL)))
    )
);

CREATE TRIGGER trg_delete_gate_remote_reading_suites
BEFORE DELETE ON remote_reading_suites
WHEN COALESCE((SELECT open FROM delete_gate WHERE singleton = 1), 0) = 0
BEGIN
  SELECT RAISE(ABORT, 'delete_gate: remote reading suites require an explicit user deletion');
END;

CREATE TRIGGER trg_delete_gate_remote_reading_suite_parts
BEFORE DELETE ON remote_reading_suite_parts
WHEN COALESCE((SELECT open FROM delete_gate WHERE singleton = 1), 0) = 0
BEGIN
  SELECT RAISE(ABORT, 'delete_gate: remote passage results require an explicit user deletion');
END;

CREATE TRIGGER trg_delete_gate_remote_reading_suite_snapshots
BEFORE DELETE ON remote_reading_suite_snapshots
WHEN COALESCE((SELECT open FROM delete_gate WHERE singleton = 1), 0) = 0
BEGIN
  SELECT RAISE(ABORT, 'delete_gate: remote passage snapshots require an explicit user deletion');
END;
