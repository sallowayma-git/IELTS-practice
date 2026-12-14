-- Part of schema 11.
-- Immutable, shared by all receipts for the same ordered pool.
CREATE TABLE receipt_pools (
    session_id TEXT NOT NULL REFERENCES endless_sessions(id) ON DELETE CASCADE,
    digest TEXT NOT NULL,
    pool_json TEXT NOT NULL CHECK(json_valid(pool_json)),
    PRIMARY KEY(session_id,digest)
);
CREATE TABLE chart_files (
    digest TEXT PRIMARY KEY NOT NULL CHECK(length(digest)=64 AND digest NOT GLOB '*[^a-f0-9]*'),
    mime TEXT NOT NULL CHECK(mime IN ('image/png','image/jpeg','image/jpg','image/webp')),
    byte_count INTEGER NOT NULL CHECK(byte_count BETWEEN 1 AND 5242880)
);
