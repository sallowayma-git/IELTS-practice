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
