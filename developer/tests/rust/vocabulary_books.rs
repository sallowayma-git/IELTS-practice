use super::*;
use crate::{backup, migrate::migrate, vocab::{get_vocab, review_word}};
use ielts_domain::srs::Grade;

fn database() -> Connection {
    let mut conn = Connection::open_in_memory().unwrap();
    conn.execute_batch("PRAGMA foreign_keys=ON").unwrap();
    migrate(&mut conn).unwrap();
    conn
}

fn input(book: &str, unit: &str, terms: &[&str]) -> UnitImport {
    UnitImport {
        provider: "idictation".into(), owner_key: "test-owner-hash".into(),
        book_source_id: book.into(), book_title: format!("Book {book}"),
        unit_source_id: unit.into(), unit_title: format!("Unit {unit}"), unit_position: 0,
        words: terms.iter().enumerate().map(|(n, term)| SourceWord {
            source_id: n.to_string(), term: (*term).into(), definition: Some("source definition".into()),
            phonetic: None, example: None,
        }).collect(),
    }
}

#[test]
fn builtin_reading_book_shares_ids_and_keeps_personal_definitions() {
    let conn = database();
    let prior = import_unit(&conn, &input("personal", "first", &["remain"])).unwrap();
    let personal = list_words(&conn, &prior.book_id, None, 1, 0).unwrap();
    initialize_reading_book(&conn).unwrap();
    initialize_reading_book(&conn).unwrap();
    let books = list_books(&conn).unwrap();
    let reading: Vec<_> = books.iter().filter(|b| b.provider == "builtin-reading").collect();
    assert_eq!(reading.len(), 1);
    let book = reading[0];
    assert_eq!(book.unit_count, 25);
    let units = list_units(&conn, &book.id).unwrap();
    assert_eq!(units.iter().map(|u| u.word_count).sum::<u32>(), 1135);
    let rows = list_words(&conn, &book.id, None, 1, 0).unwrap();
    assert_eq!(rows[0], personal[0]);
    let pairs = crate::vocab::expressions::expressions(&conn, None, false).unwrap();
    assert_eq!(pairs.len(), 109);
    assert_eq!(pairs.iter().filter(|r| r.core).count(), 96);
}

#[test]
fn books_share_words_without_overwriting_user_data_or_reviews() {
    let mut conn = database();
    let item = upsert_vocab(&conn, &UpsertVocabCommand {
        id: None, term: "Apple".into(), definition: Some("my definition".into()),
        phonetic: None, part_of_speech: None, example: None, source_asset_id: None,
        source_attempt_id: None, tags: vec!["reading".into()],
    }).unwrap();
    review_word(&conn, &item.id, Grade::Good, chrono::Utc::now()).unwrap();
    let reviewed = get_vocab(&conn, &item.id).unwrap();
    let first = import_unit(&mut conn, &input("1", "1", &["apple", "banana"])).unwrap();
    import_unit(&mut conn, &input("1", "2", &["APPLE"])).unwrap();
    let second = import_unit(&mut conn, &input("2", "1", &["apple"])).unwrap();
    import_unit(&mut conn, &input("1", "1", &["apple", "banana"])).unwrap();
    assert_eq!(get_vocab(&conn, &item.id).unwrap(), reviewed);
    assert_eq!(list_books(&conn).unwrap().len(), 2);
    assert_eq!(list_units(&conn, &first.book_id).unwrap().len(), 2);
    assert_eq!(list_words(&conn, &first.book_id, None, 500, 0).unwrap().len(), 2);
    assert_eq!(list_words(&conn, &second.book_id, None, 500, 0).unwrap()[0].id, item.id);
}

#[test]
fn book_pages_and_inventory_ids_follow_the_first_occurrence_across_unit_boundaries() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static QUERIES: AtomicUsize = AtomicUsize::new(0);
    let mut conn = database();
    conn.execute_batch("
        INSERT INTO vocabulary_books VALUES ('large','test','owner','source','book','now');
        INSERT INTO vocabulary_book_units VALUES
            ('first','large','first','first',0), ('rest','large','rest','rest',1);
        WITH RECURSIVE seq(n) AS (VALUES(0) UNION ALL SELECT n+1 FROM seq WHERE n<9999)
        INSERT INTO vocabulary_items (id,term,normalized_term,created_at,updated_at)
        SELECT n, 'word-' || n, 'word-' || n, 'now', 'now' FROM seq;
        INSERT INTO vocabulary_book_entries
        SELECT CASE WHEN CAST(id AS INTEGER)<500 THEN 'first' ELSE 'rest' END, id, id, CAST(id AS INTEGER)
        FROM vocabulary_items;
        INSERT INTO vocabulary_book_entries VALUES ('rest','duplicate','499',0);
    ").unwrap();
    conn.trace(Some(|_| { QUERIES.fetch_add(1, Ordering::Relaxed); }));
    let ids = list_member_ids(&conn, "large", None).unwrap();
    assert_eq!(QUERIES.swap(0, Ordering::Relaxed), 1);
    assert_eq!(ids.len(), 10_000);
    let subset = list_member_ids(&conn, "large", Some("rest")).unwrap();
    assert_eq!(subset, ids[499..]);
    conn.trace(None);
    review_word(&conn, &ids[499], Grade::Good, chrono::Utc::now()).unwrap();
    let reviewed = get_vocab(&conn, &ids[499]).unwrap();
    assert!(reviewed.review.is_some());
    QUERIES.store(0, Ordering::Relaxed);
    conn.trace(Some(|_| { QUERIES.fetch_add(1, Ordering::Relaxed); }));
    for limit in [499, 500, 501] {
        let page = list_words(&conn, "large", None, limit, 0).unwrap();
        assert_eq!(QUERIES.swap(0, Ordering::Relaxed), 1);
        assert_eq!(page.len(), limit.min(500) as usize);
        assert_eq!(page[498].id, ids[498]);
        if limit >= 500 {
            assert_eq!(page[499], reviewed);
        }
    }
    let mut seen = 0;
    for offset in (0..=10_000).step_by(500) {
        let rows = list_words(&conn, "large", None, 500, offset).unwrap();
        assert_eq!(QUERIES.swap(0, Ordering::Relaxed), 1, "offset {offset}");
        assert_eq!(rows.len(), if offset == 10_000 { 0 } else { 500 });
        for row in rows {
            assert_eq!(row.id, ids[seen]);
            assert_eq!(row.term, format!("word-{seen}"));
            seen += 1;
        }
    }
    assert_eq!(seen, 10_000);
    let first = list_words(&conn, "large", Some("rest"), 1, 0).unwrap();
    assert_eq!(QUERIES.load(Ordering::Relaxed), 1);
    assert_eq!(first[0], reviewed);
}

#[test]
fn invalid_unit_leaves_no_partial_book_or_words() {
    let mut conn = database();
    let mut data = input("1", "1", &["apple", "banana"]);
    data.words[1].source_id = "0".into();
    assert!(import_unit(&mut conn, &data).is_err());
    assert!(list_books(&conn).unwrap().is_empty());
    assert!(crate::list_vocab(&conn, 500, 0).unwrap().is_empty());
}

#[test]
fn account_and_book_identities_are_distinct() {
    let mut conn = database();
    let mut data = input("1", "1", &["apple"]);
    let a = import_unit(&mut conn, &data).unwrap();
    data.owner_key = "another-owner".into();
    let b = import_unit(&mut conn, &data).unwrap();
    assert_ne!(a.book_id, b.book_id);
    assert_ne!(a.unit_id, b.unit_id);
    let source=source_unit(&conn,&a.book_id,&a.unit_id).unwrap();
    assert_eq!(source.provider,"idictation");
    assert_eq!(source.owner_key,"test-owner-hash");
    assert_eq!(source.book_id,"1");
    assert_eq!(source.chapter_id,"1");
    assert!(source_unit(&conn,&a.book_id,&b.unit_id).is_err());
}

#[test]
fn membership_and_progress_survive_backup_restore() {
    let mut conn = database();
    let imported = import_unit(&mut conn, &input("1", "1", &["apple"])).unwrap();
    let word = list_words(&conn, &imported.book_id, None, 500, 0).unwrap().remove(0);
    review_word(&conn, &word.id, Grade::Vague, chrono::Utc::now()).unwrap();
    let reviewed = get_vocab(&conn, &word.id).unwrap();
    let package = backup::create_backup_package(&conn, "test").unwrap();
    backup::validate_backup(&package).unwrap();
    let other = database();
    let report = backup::import_backup(&other, &package, false).unwrap();
    assert!(report.ok, "{:?}", report.errors);
    assert_eq!(list_words(&other, &imported.book_id, Some(&imported.unit_id), 500, 0).unwrap().len(), 1);
    assert_eq!(get_vocab(&other, &word.id).unwrap().review, reviewed.review);
}
