#[test]
fn companion_card_is_confirmed_by_assistant_message_and_note_zero() {
    use ielts_db::coach::companion;

    let dir = tempfile::tempdir().unwrap();
    let db = crate::app::state::test_support::test_db(dir.path());
    let text = "阅读判断题里请先给例子";
    let sent = db
        .with_conn(|conn| {
            let turn = companion::start_turn(conn, None, text, None)?;
            companion::finish_turn(
                conn,
                turn,
                "好，我先给例子。",
                "completed",
                companion::card_payload(text),
            )
        })
        .unwrap();
    let message = sent.assistant_message;
    let card = message.memory_card.unwrap();
    assert_eq!(card.state, "pending");
    assert_eq!(
        confirm(&db, &card.id, 0, &card.text).unwrap_err().code,
        "memory_card.not_found"
    );
    assert_eq!(
        confirm(&db, &message.id, 1, &card.text).unwrap_err().code,
        "memory_card.not_found"
    );
    confirm(&db, &message.id, 0, &card.text).unwrap();
    let reopened = db
        .with_conn(|conn| companion::get_detail(conn, &sent.thread.id, None, None))
        .unwrap();
    let card = reopened.messages[1].memory_card.as_ref().unwrap();
    assert_eq!(card.text, text);
    assert_eq!(card.state, "confirmed");
}
