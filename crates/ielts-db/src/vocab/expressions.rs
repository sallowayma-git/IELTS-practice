//! One read model for contextual alternatives and definitions. Only immutable
//! bundled notes are indexed in TEMP. User edits and restores are live reads.
use crate::{normalize_term, DbResult};
use rusqlite::{params, Connection};
use serde::Serialize;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Expression {
    pub source: String,
    pub source_id: String,
    pub title: String,
    pub question: String,
    pub term: String,
    pub alternative: String,
    pub gloss: String,
    pub core: bool,
    pub category: String,
    pub frequency: String,
    pub difficulty: String,
    pub detail: Option<serde_json::Value>,
}

fn index_notes(conn: &Connection) -> DbResult<()> {
    if conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_temp_master WHERE name='expression_notes')",
        [],
        |r| r.get::<_, bool>(0),
    )? {
        return Ok(());
    }
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        include_str!("expression_index.sql"),
        params![
            include_str!("../../../../assets/wordlists/reading-language.json"),
            super::books::READING_CONTEXT,
        ],
    )?;
    tx.execute_batch(
        "CREATE INDEX temp.expression_term ON expression_notes(term COLLATE NOCASE);
         CREATE INDEX temp.expression_alt ON expression_notes(alternative COLLATE NOCASE);",
    )?;
    tx.commit()?;
    Ok(())
}

pub fn expressions(
    conn: &Connection,
    term: Option<&str>,
    words: bool,
) -> DbResult<Vec<Expression>> {
    let query = term.map(normalize_term);
    if query.as_deref() == Some("") {
        return Ok(vec![]);
    }
    index_notes(conn)?;
    let mut stmt = conn.prepare_cached(include_str!("expressions.sql"))?;
    let rows = stmt.query_map(params![query, words], |r| {
        Ok(Expression {
            source: r.get(0)?,
            source_id: r.get(1)?,
            title: r.get(2)?,
            question: r.get(3)?,
            term: r.get(4)?,
            alternative: r.get(5)?,
            gloss: r.get(6)?,
            core: r.get(7)?,
            category: r.get(8)?,
            frequency: r.get(9)?,
            difficulty: r.get(10)?,
            detail: r.get::<_, Option<String>>(11)?
                .map(|text| serde_json::from_str(&text))
                .transpose()
                .map_err(|e| rusqlite::Error::FromSqlConversionFailure(
                    11, rusqlite::types::Type::Text, Box::new(e)
                ))?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

#[test]
fn shared_expression_lookup_keeps_senses_and_sources_live() {
    let mut conn = Connection::open_in_memory().unwrap();
    crate::migrate(&mut conn).unwrap();
    index_notes(&conn).unwrap();
    conn.execute_batch(r#"
        INSERT INTO practice_assets(id,activity,source_kind,title,schema_version,fingerprint,metadata_json,created_at,updated_at)
        SELECT DISTINCT asset,'reading','builtin',asset,1,'test',json_object('sha256',hash),'','' FROM expression_notes WHERE hash IS NOT NULL;
        INSERT INTO attempts(id,activity,mode,status,started_at,schema_version,created_at,updated_at)
        VALUES('essay','writing','single','completed','',1,'','');
        INSERT INTO writing_evaluations(id,attempt_id,status,stage,rubric_version,prompt_version,result_json,updated_at)
        VALUES('eval','essay','done','done','','','{"lexical":{"synonyms":[{"term":"centre","alternatives":["middle"]}]}}','');
        INSERT INTO vocabulary_items(id,term,normalized_term,definition,created_at,updated_at)
        VALUES ('x','centre','centre','中心','',''), ('y','hub','hub','枢纽','','');
        INSERT INTO settings VALUES ('vocabulary-list-content','book','{"x":{"synonymGroup":"focus"},"y":{"synonymGroup":"focus"}}',''),
                                    ('vocabulary-spelling','x','{}','');
    "#).unwrap();
    let rows = expressions(&conn, Some(" Centre! "), false).unwrap();
    for source in ["writing", "reading", "listening", "vocabulary"] {
        assert!(rows.iter().any(|r| r.source == source), "{source}");
    }
    assert!(expressions(&conn, Some("middle"), false).unwrap().iter().any(|r| r.term == "centre"));
    assert!(expressions(&conn, None, true)
        .unwrap()
        .iter()
        .all(|r| r.alternative.is_empty()));
    let pairs = expressions(&conn, None, false).unwrap();
    assert!(pairs.iter().all(|r| !r.alternative.is_empty()));
    assert!(pairs.iter().any(|r| r.source == "reading" && !r.question.is_empty()));
    conn.execute("UPDATE practice_assets SET metadata_json='{}'", [])
        .unwrap();
    assert!(!expressions(&conn, None, false)
        .unwrap()
        .iter()
        .any(|r| r.source == "reading" && !r.question.is_empty()));
}
