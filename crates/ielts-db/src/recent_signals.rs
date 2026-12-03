//! Recent signals: what the learner told the coach lately, sliced from the
//! coach's own teaching notes at the moment a profile is built.
//!
//! Long-term memory is written by the weekly consolidation only, so what the
//! learner says today would otherwise reach no other thread for days. This is
//! the working layer in front of that. It is the top of
//! [`crate::coach_signal_digest`] (which owns what a note is, which notes count,
//! how they are merged and ranked) cut to [`RECENT_SIGNAL_MAX`] statements. It
//! writes nothing, calls no model, and its output is frozen on the new thread
//! with the rest of the profile, so a thread's prompt prefix stays byte-stable.
//!
//! A signal tied to a question type (its skill maps to one through
//! [`crate::question_type::question_type_of`]) never enters that frozen profile.
//! It reaches a turn only through [`question_type_signals`], when the learner is
//! working on that type, so a TFNG note does not show up while the learner asks
//! about matching headings.
//!
//! A note stays a signal for `RECENT_SIGNAL_RECENT_DAYS` days, or for
//! `RECENT_SIGNAL_DURABLE_DAYS` when it declared `horizon = durable`
//! (see [`crate::coach_signal_digest`]).

use std::collections::HashSet;

use chrono::{DateTime, Duration, Utc};
use rusqlite::Connection;

use crate::coach::ProfileStatement;
use crate::coach_signal_digest::{
    digest_notes, read_coach_notes_for_activity, NoteRange, SignalDigestEntry, COACH_SIGNAL_WINDOWS, RECENT_SIGNAL_DURABLE_DAYS,
};
use crate::question_type::question_type_of;
use crate::sqlite::DbResult;
use crate::system_context::identity;

/// Most signals one profile carries.
pub const RECENT_SIGNAL_MAX: usize = 4;
/// Most question-type signals one turn carries, across all the turn's types.
pub const QUESTION_TYPE_SIGNAL_MAX: usize = 2;

/// The strongest signals of the windows ending at `now`, at most
/// [`RECENT_SIGNAL_MAX`]. Ids are `signal:<messageId>:<noteIndex>` of the signal's
/// newest note, which never starts with `mem-`, so a signal is not a recalled
/// memory; the statement is that note's text.
pub fn recent_signals(conn: &Connection, now: DateTime<Utc>) -> DbResult<Vec<ProfileStatement>> {
    recent_signals_for_activity(conn, now, "reading")
}

/// The strongest distinct signals not tied to a question type, at most
/// [`RECENT_SIGNAL_MAX`]; a repeated statement does not take a slot.
pub(crate) fn recent_signals_for_activity(conn: &Connection, now: DateTime<Utc>, activity: &str) -> DbResult<Vec<ProfileStatement>> {
    select_signals(conn, now, activity, RECENT_SIGNAL_MAX, |question_type| question_type.is_none())
}

/// The strongest distinct signals tied to one of `types`, at most
/// [`QUESTION_TYPE_SIGNAL_MAX`]. Same windows, merging, order and ids as the frozen
/// signals; empty when `types` is.
pub(crate) fn question_type_signals(
    conn: &Connection,
    now: DateTime<Utc>,
    activity: &str,
    types: &[String],
) -> DbResult<Vec<ProfileStatement>> {
    if types.is_empty() {
        return Ok(Vec::new());
    }
    select_signals(conn, now, activity, QUESTION_TYPE_SIGNAL_MAX, |question_type| {
        question_type.is_some_and(|question_type| types.iter().any(|wanted| wanted.as_str() == question_type))
    })
}

/// The shared selection: filter by each note's question type before merging,
/// then identity dedupe, then the cap. A signal `keep` refuses takes no slot and
/// does not claim its identity.
fn select_signals(
    conn: &Connection,
    now: DateTime<Utc>,
    activity: &str,
    max: usize,
    keep: impl Fn(Option<&str>) -> bool,
) -> DbResult<Vec<ProfileStatement>> {
    let since = (now - Duration::days(RECENT_SIGNAL_DURABLE_DAYS)).to_rfc3339();
    let notes = read_coach_notes_for_activity(conn, NoteRange::since(&since), activity)?;
    let mut scoped = Vec::new();
    for note in notes {
        let question_type = match note.content.skill_key.as_deref() {
            Some(skill) => question_type_of(conn, skill)?,
            None => None,
        };
        if keep(question_type.as_deref()) {
            scoped.push(note);
        }
    }
    let digest = digest_notes(&scoped, now, COACH_SIGNAL_WINDOWS);
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for signal in digest {
        if out.len() == max {
            break;
        }
        let key = identity(&signal.text);
        if key.is_empty() || seen.insert(key) {
            out.push(statement(signal));
        }
    }
    Ok(out)
}

fn statement(signal: SignalDigestEntry) -> ProfileStatement {
    ProfileStatement {
        id: format!("signal:{}:{}", signal.best_message_id, signal.best_note_index),
        statement: signal.text,
    }
}
