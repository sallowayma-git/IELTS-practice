use ielts_db::{resolve_anchor, TextAnchor};

#[test]
fn revalidates_the_second_unicode_highlight_from_its_context() {
    let passage = "é unmarked b你你你你 X é Y 你你你你b";
    let anchor = TextAnchor {
        text: "é".into(),
        before: Some("X".into()),
        after: Some("Y".into()),
        occurrence: 1,
        start_offset: None,
        end_offset: None,
        content_fingerprint: None,
    };
    let (start, end) = resolve_anchor(passage, &anchor).expect("the second highlight should resolve");
    assert_eq!(&passage[start..end], "é");
    assert_eq!(start, passage.rfind('é').unwrap());
}
