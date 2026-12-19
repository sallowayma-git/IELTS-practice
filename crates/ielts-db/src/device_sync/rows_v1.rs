//! The original positional row layout shared by wire protocols 3, 4 and 5.
//! Keep this order frozen. A new layout needs negotiation before it can be sent.
use super::{invalid, DbResult, Row, Value};
use rusqlite::{
    params_from_iter,
    types::{Value as Sql, ValueRef},
    Connection,
};

enum Kind {
    Text,
    OptionalText,
    Int,
    OptionalInt,
    Number,
    OptionalNumber,
    Flag,
}

impl Kind {
    fn accepts(&self, value: &Value) -> bool {
        match self {
            Self::Text => value.is_string(),
            Self::OptionalText => value.is_null() || value.is_string(),
            Self::Int => value.is_i64(),
            Self::OptionalInt => value.is_null() || value.is_i64(),
            Self::Number => value.is_number(),
            Self::OptionalNumber => value.is_null() || value.is_number(),
            Self::Flag => matches!(value.as_i64(), Some(0 | 1)),
        }
    }
}

pub(super) struct Table {
    name: &'static str,
    columns: &'static [(&'static str, Kind)],
    predicate: &'static str,
}

// One declaration drives SELECT, INSERT, validation and the named offsets
// used by merge and review. Slot zero is the owning attempt in every table.
macro_rules! layout {
    ($table:ident, $fields:ident, $name:literal, $predicate:literal,
        $($column:ident : $kind:ident $(as $offset:ident)?),+ $(,)?) => {
        pub(super) mod $fields {
            #[allow(non_camel_case_types, dead_code)]
            enum Slot { $($column),+ }
            $($(pub const $offset: usize = Slot::$column as usize;)?)+
        }
        pub(super) const $table: Table = Table {
            name: $name,
            columns: &[$((stringify!($column), Kind::$kind)),+],
            predicate: $predicate,
        };
    };
}

layout!(ATTEMPT, attempt_col, "attempts",
    "id=?1 AND status='completed' AND activity IN ('reading','writing','listening')
    AND suite_id IS NULL AND mode NOT IN ('suite','memorize')
    AND NOT EXISTS(SELECT 1 FROM writing_simulations WHERE task1_attempt_id=?1 OR task2_attempt_id=?1)
    AND (asset_id IS NULL OR EXISTS(SELECT 1 FROM practice_assets p WHERE p.id=attempts.asset_id AND p.activity=attempts.activity
    AND json_extract(p.metadata_json,'$.jiufenOwner') IS NULL AND json_extract(p.metadata_json,'$.idictationTestId') IS NULL))",
    id: Text as ID,
    activity: Text as ACTIVITY,
    asset_id: OptionalText as ASSET,
    mode: Text as MODE,
    status: Text as STATUS,
    started_at: Text,
    submitted_at: OptionalText,
    completed_at: OptionalText,
    duration_ms: Int as DURATION,
    score_value: OptionalNumber as SCORE,
    score_scale: OptionalText as SCALE,
    correct_count: OptionalNumber as CORRECT,
    question_count: OptionalInt as QUESTIONS,
    title_snapshot: OptionalText as TITLE,
    prompt_snapshot: OptionalText,
    content_text: OptionalText as CONTENT,
    schema_version: Int,
    created_at: Text,
    updated_at: Text as UPDATED,
    task_type: OptionalText,
    submitted_asset_fingerprint: OptionalText as FINGERPRINT,
    chart_facts_snapshot: OptionalText,
    chart_image_snapshot: OptionalText as IMAGE,
);
layout!(ANSWER, answer_col, "attempt_answers", "attempt_id=?1 ORDER BY question_id",
    attempt_id: Text,
    question_id: Text as QUESTION,
    answer_json: Text as ANSWER,
    is_correct: OptionalInt,
    weight: Number,
    question_kind: OptionalText,
    change_count: Int,
    visit_count: Int,
    elapsed_ms: Int,
    marked: Flag as MARKED,
    answered_at: OptionalText,
);
layout!(EVALUATION, evaluation_col, "writing_evaluations",
    "attempt_id=?1 AND status IN ('completed','degraded') ORDER BY id",
    attempt_id: Text,
    id: Text as ID,
    status: Text as STATUS,
    stage: Text,
    rubric_version: Text,
    prompt_version: Text,
    result_json: OptionalText as RESULT,
    started_at: OptionalText,
    completed_at: OptionalText,
    updated_at: Text as UPDATED,
);
layout!(EVENT, event_col, "learning_events",
    "attempt_id=?1 AND user_id='local' AND sensitivity='normal'
    AND (source_kind<>'writing_evaluation' OR source_id IN
        (SELECT id FROM writing_evaluations WHERE attempt_id=?1 AND status IN ('completed','degraded'))) AND
    (source_kind,event_type) IN (('reading_attempt','attempt_completed'),('listening_attempt','attempt_completed'),
    ('reading_question','reading_question_outcome'),('listening_question','listening_question_outcome'),
    ('writing_evaluation','writing_evaluation_completed')) ORDER BY id",
    attempt_id: Text,
    id: Text as ID,
    event_type: Text as EVENT_TYPE,
    source_kind: Text as SOURCE_KIND,
    source_id: OptionalText as SOURCE,
    idempotency_key: Text as KEY,
    activity: OptionalText as ACTIVITY,
    asset_id: OptionalText,
    question_id: OptionalText as QUESTION,
    skill_key: OptionalText,
    occurred_at: Text,
    payload_json: Text as PAYLOAD,
    schema_version: Int as VERSION,
    created_at: Text,
    updated_at: Text as UPDATED,
);

impl Table {
    fn names(&self) -> String {
        self.columns.iter().map(|(name, _)| *name).collect::<Vec<_>>().join(",")
    }

    pub(super) fn assignments(&self, only: Option<&[usize]>) -> String {
        self.columns.iter().enumerate().skip(1)
            .filter(|(i, _)| only.is_none_or(|cols| cols.contains(i)))
            .map(|(i, (name, _))| format!("{name}=json_extract(?1,'$[{i}]')"))
            .collect::<Vec<_>>().join(",")
    }

    pub(super) fn validate(&self, id: &str, row: &[Value]) -> DbResult<()> {
        if row.len() != self.columns.len()
            || row.first().and_then(Value::as_str) != Some(id)
            || self.columns.iter().zip(row).any(|((_, kind), value)| !kind.accepts(value))
        {
            return Err(invalid());
        }
        Ok(())
    }

    pub(super) fn read(&self, c: &Connection, id: &str) -> DbResult<Vec<Row>> {
        let mut q = c.prepare_cached(&format!(
            "SELECT {} FROM {} WHERE {}", self.names(), self.name, self.predicate
        ))?;
        let mut rows = q.query([id])?;
        let mut result = Vec::new();
        while let Some(r) = rows.next()? {
            let mut values = Vec::with_capacity(self.columns.len());
            for i in 0..r.as_ref().column_count() {
                values.push(match r.get_ref(i)? {
                    ValueRef::Integer(n) => Value::from(n),
                    ValueRef::Real(n) if n.is_finite() => Value::from(n),
                    ValueRef::Text(s) => Value::from(std::str::from_utf8(s).map_err(|_| invalid())?),
                    ValueRef::Null => Value::Null,
                    _ => return Err(invalid()),
                });
            }
            self.validate(id, &values)?;
            result.push(values);
        }
        Ok(result)
    }

    fn bind(&self, id: &str, row: &[Value]) -> DbResult<Vec<Sql>> {
        self.validate(id, row)?;
        row.iter()
            .map(|v| match v {
                Value::Null => Ok(Sql::Null),
                Value::String(s) => Ok(Sql::Text(s.clone())),
                Value::Number(n) => n.as_i64().map(Sql::Integer)
                    .or_else(|| n.as_f64().map(Sql::Real)).ok_or_else(invalid),
                _ => Err(invalid()),
            })
            .collect()
    }

    pub(super) fn insert(&self, c: &Connection, id: &str, row: &[Value]) -> DbResult<()> {
        self.write(c, id, row, None)
    }

    pub(super) fn upsert(&self, c: &Connection, id: &str, row: &[Value], key: &'static str) -> DbResult<()> {
        self.write(c, id, row, Some(key))
    }

    fn write(&self, c: &Connection, id: &str, row: &[Value], key: Option<&str>) -> DbResult<()> {
        let args = self.bind(id, row)?;
        let mut sql = format!(
            "INSERT INTO {} ({}) VALUES ({})", self.name, self.names(), vec!["?"; args.len()].join(",")
        );
        if let Some(key) = key {
            let sets = self.columns.iter().map(|(col, _)| *col).filter(|col| *col != key)
                .map(|col| format!("{col}=excluded.{col}")).collect::<Vec<_>>().join(",");
            // Evaluation and event IDs are global. Merging one attempt must
            // never move a row from an unrelated local attempt.
            sql.push_str(&format!(
                " ON CONFLICT({key}) DO UPDATE SET {sets} WHERE {}.attempt_id=excluded.attempt_id",
                self.name
            ));
        }
        if c.prepare_cached(&sql)?.execute(params_from_iter(args))? != 1 {
            return Err(invalid());
        }
        Ok(())
    }
}
