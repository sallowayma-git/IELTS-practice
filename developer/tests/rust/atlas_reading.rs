mod atlas_reading {
    use super::*;
    use crate::reading::{load_answer_key, load_controls, load_kinds};
    use serde_json::json;

    fn exam(id: &str) -> Value {
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets/resource-pack/reading/payloads")
            .join(format!("{id}.json"));
        serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap()
    }

    fn marks(id: &str, input: Value) -> f64 {
        let payload = exam(id);
        let key = load_answer_key(&payload);
        let mut answers = input.as_object().unwrap().clone();
        align_checkbox_answers(&payload, &key, &mut answers);
        score_attempt(
            &key,
            &answers,
            &load_controls(&payload),
            &load_kinds(&payload),
        )
        .0
        .correct
    }

    #[test]
    fn numeric_completions_keep_decimals_ranges_and_units() {
        let id = "p2-high-21";
        let payload = exam(id);
        assert_eq!(payload["questionDisplayMap"]["q10"], "23");
        assert_eq!(payload["answerKey"]["q10"], "16.6 weeks");
        assert_eq!(marks(id, json!({"q10": "16.6 weeks"})), 1.);
        assert_eq!(marks(id, json!({"q10": "166 weeks"})), 0.);
        assert_eq!(marks(id, json!({"q11": "7"})), 0.);
        for (actual, expected) in [
            ("16.6WEEKS", "16.6 weeks"),
            ("10–12 kg", "10 - 12kg"),
            ("20,000", "20000"),
            ("1,234,567.8", "1234567.8"),
            ("7 %", "7%"),
            ("science-fiction", "Science fiction"),
            ("C) supporting text", "c"),
            ("NO", "false"),
            ("ng", "not given"),
        ] {
            assert_eq!(compare_answer(&json!(actual), &json!(expected), None).0, Some(true), "{actual}");
        }
        for (actual, expected) in [
            ("1012", "10–12"),
            ("10 12", "1012"),
            ("2,00,00", "20000"),
            ("20,00", "2000"),
            ("16,6", "166"),
            ("-5 kg", "5 kg"),
            (".5 kg", "5 kg"),
            ("10 cm", "10 m"),
            ("5/10", "510"),
        ] {
            assert_eq!(compare_answer(&json!(actual), &json!(expected), None).0, Some(false), "{actual}");
        }
        let (ok, ..) = compare_answer(&json!(["20,000", "20000"]), &json!(["20000", "30"]), Some("checkbox"));
        assert_eq!(ok, Some(false));
    }

    #[test]
    fn shared_choices_score_each_letter_once_in_either_order() {
        let id = "p2-medium-213";
        assert_eq!(marks(id, json!({"q8":"B", "q9":"D"})), 2.);
        assert_eq!(marks(id, json!({"q8":"D", "q9":"B"})), 2.);
        assert_eq!(marks(id, json!({"q8":"B", "q9":"B"})), 1.);
        assert_eq!(marks(id, json!({"q8":"B", "q9":"C"})), 1.);
        assert_eq!(marks(id, json!({"q8":"B"})), 1.);
        assert_eq!(marks("p3-high-221", json!({"q11":"D","q12":"B"})), 0.);
    }

    #[test]
    fn authoritative_answers_and_alternatives() {
        for (id, question, answer) in [
            ("p1-low-34", "q11", "4"),
            ("p1-low-34", "q11", "four"),
            ("p1-high-24", "q2", "TRUE"),
            ("p1-medium-29", "q11", "Europe"),
            ("p3-low-186", "q5", "equal"),
        ] {
            assert_eq!(marks(id, json!({(question):answer})), 1., "{id}");
        }
    }
}
