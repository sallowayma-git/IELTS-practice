use ielts_db::{resolve_anchor, TextAnchor};

#[test]
fn listening_annotations_keep_their_section_and_highlight_level() {
    let (_dir, conn) = super::open_db();
    for scope in ["listening-1", "listening-4"] {
        let mut cmd = super::annotation_command(scope, None, scope, "highlight", "expensive");
        cmd.anchor.secondary = scope == "listening-4";
        ielts_db::upsert_annotation(&conn, &cmd).unwrap();
    }
    let annotations = ielts_db::list_annotations(&conn, "asset-isolated", None).unwrap();
    assert_eq!(annotations.len(), 2);
    for annotation in annotations {
        assert_eq!(annotation.scope, annotation.id);
        assert_eq!(annotation.anchor.secondary, annotation.scope == "listening-4");
    }
}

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
        secondary: false,
    };
    let (start, end) = resolve_anchor(passage, &anchor).expect("the second highlight should resolve");
    assert_eq!(&passage[start..end], "é");
    assert_eq!(start, passage.rfind('é').unwrap());
}
