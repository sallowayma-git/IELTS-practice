use super::DbError;
use rusqlite::{ffi, Error};

fn sqlite(code: i32) -> DbError {
    DbError::Sqlite(Error::SqliteFailure(ffi::Error::new(code), None))
}

#[test]
fn recovery_is_decided_by_the_operation_not_the_command_name_or_error_text() {
    for code in ["vocab.error", "enrichment.error", "modes.error", "reading.error", "listening.error"] {
        for (source, kind, retryable) in [
            (sqlite(ffi::SQLITE_BUSY), "temporary", true),
            (sqlite(ffi::SQLITE_LOCKED), "temporary", true),
            (sqlite(ffi::SQLITE_CORRUPT), "other", false),
            (DbError::Validation("database is locked".into()), "invalid_input", false),
            (DbError::Conflict("already submitted".into()), "conflict", false),
            (DbError::WritingSimulationRevisionConflict, "conflict", false),
            (DbError::Message("database is busy".into()), "other", false),
        ] {
            let original = source.to_string();
            let envelope = source.into_envelope(code);
            assert_eq!(envelope.code, code);
            assert_eq!(envelope.message, original);
            assert_eq!(envelope.retryable, retryable);
            assert_eq!(envelope.context.unwrap()["errorKind"], kind);
        }
    }
}

#[test]
fn a_dictation_conflict_keeps_the_existing_dead_letter_code() {
    let error = DbError::DictationRequestConflict.into_envelope("vocab.dictation_invalid_answer");
    assert_eq!(error.code, "vocab.dictation_invalid_answer");
    assert_eq!(error.context.unwrap()["errorKind"], "conflict");
    assert!(!error.retryable);
}
