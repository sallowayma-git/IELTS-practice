use super::*;
use crate::{backup, migrate::migrate, vocab::review_word};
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
