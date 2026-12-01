-- NULL identifies existing sequential suites. New sessions persist versioned
-- composition metadata and per-passage progress without changing asset IDs.
ALTER TABLE reading_suites ADD COLUMN workflow_json TEXT;
