//! The delete gate covers user-authored truth beyond attempts: agent chat,
//! journals, study plans, soul history, vocabulary books and user memories.

use ielts_db::{migrate, open_connection, with_delete_gate, DbOpenOptions};
use rusqlite::Connection;
use tempfile::tempdir;

const T: &str = "'2026-10-01T00:00:00Z'";

fn open_db() -> (tempfile::TempDir, Connection) {
    let dir = tempdir().unwrap();
    let mut conn = open_connection(&DbOpenOptions::create(dir.path().join("v2.db"))).unwrap();
    migrate(&mut conn).unwrap();
    (dir, conn)
}

fn seed(conn: &Connection) {
    conn.execute_batch(&format!(
        "INSERT INTO agent_threads (id,user_id,thread_kind,title,created_at,updated_at)
           VALUES ('th1','local','workspace','t',{T},{T});
         INSERT INTO agent_messages (id,thread_id,role,sequence,content,created_at)
           VALUES ('am1','th1','user',1,'hi',{T});
         INSERT INTO daily_journals (id,facts_json,source_hash,journal_date,created_at,updated_at)
           VALUES ('dj1','{{}}','h','2026-10-01',{T},{T});
         INSERT INTO study_plans (id,user_id,goal,available_minutes,created_at,updated_at)
           VALUES ('sp1','local','g',30,{T},{T});
         INSERT INTO study_plan_items (id,plan_id,skill_probe,why_text,estimated_minutes,created_at)
           VALUES ('spi1','sp1','p','w',5,{T});
         INSERT INTO soul_revisions (id,user_id,preference_key,before_json,after_json,actor,evidence_ids_json,reason,created_at)
           VALUES ('sr1','local','soul.x','{{}}','{{}}','user','[]','r',{T});
         INSERT INTO vocabulary_books (id,provider,owner_key,source_id,title,updated_at)
           VALUES ('vb1','p','o','s','b',{T});
         INSERT INTO vocabulary_book_units (id,book_id,source_id,title,position)
           VALUES ('vu1','vb1','s','u',0);"
    ))
    .unwrap();
    for (id, class) in [("mem-user", "user_explicit"), ("mem-obs", "observed")] {
        conn.execute(
            "INSERT INTO memory_items (id,namespace,scope,memory_type,canonical_key,normalized_label,content,status,
               source_class,created_by,content_hash,created_at,updated_at)
             VALUES (?1,'preference','activity:reading','semantic',?1,?1,'c','active',?2,'test',?1,
               '2026-10-01T00:00:00Z','2026-10-01T00:00:00Z')",
            rusqlite::params![id, class],
        )
        .unwrap();
    }
}

fn count(conn: &Connection, table: &str) -> i64 {
    conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0)).unwrap()
}

#[test]
fn ungated_deletes_of_user_truth_fail_and_gated_deletes_work() {
    let (_dir, conn) = open_db();
    seed(&conn);
    let deletes = [
        ("agent_messages", "id='am1'"),
        ("agent_threads", "id='th1'"),
        ("daily_journals", "id='dj1'"),
        ("study_plan_items", "id='spi1'"),
        ("study_plans", "id='sp1'"),
        ("soul_revisions", "id='sr1'"),
        ("vocabulary_book_units", "id='vu1'"),
        ("vocabulary_books", "id='vb1'"),
        ("memory_items", "id='mem-user'"),
    ];
    for (table, filter) in deletes {
        let sql = format!("DELETE FROM {table} WHERE {filter}");
        assert!(conn.execute(&sql, []).is_err(), "{table} must be gated");
        assert_eq!(count(&conn, table), if table == "memory_items" { 2 } else { 1 }, "{table}");
    }
    // Cascades are gated too: the parent delete aborts before any child goes.
    assert!(conn.execute("DELETE FROM study_plans", []).is_err());
    with_delete_gate(&conn, || {
        for (table, filter) in deletes {
            conn.execute(&format!("DELETE FROM {table} WHERE {filter}"), [])?;
        }
        Ok(())
    })
    .unwrap();
    for (table, _) in deletes {
        assert_eq!(count(&conn, table), if table == "memory_items" { 1 } else { 0 }, "{table}");
    }
}

#[test]
fn only_user_explicit_memories_are_gated() {
    let (_dir, conn) = open_db();
    seed(&conn);
    conn.execute("DELETE FROM memory_items WHERE id='mem-obs'", []).unwrap();
    assert!(conn.execute("DELETE FROM memory_items WHERE id='mem-user'", []).is_err());
}

#[test]
fn restore_style_gated_cascade_from_parent_works() {
    let (_dir, conn) = open_db();
    seed(&conn);
    with_delete_gate(&conn, || {
        conn.execute("DELETE FROM agent_threads", [])?;
        conn.execute("DELETE FROM study_plans", [])?;
        conn.execute("DELETE FROM vocabulary_books", [])?;
        Ok(())
    })
    .unwrap();
    assert_eq!(count(&conn, "agent_messages"), 0);
    assert_eq!(count(&conn, "study_plan_items"), 0);
    assert_eq!(count(&conn, "vocabulary_book_units"), 0);
}
