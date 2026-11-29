use super::*;

fn global(conn: &Connection, id: &str, content: &str) {
    memory(conn, id, "strategy", content, "consolidated", 0.9, "active");
    conn.execute("UPDATE memory_items SET scope='global' WHERE id=?1", [id]).unwrap();
}

#[test]
fn every_scene_has_six_module_slots_even_without_global_memories() {
    for activity in [ielts_domain::Activity::Reading, ielts_domain::Activity::Writing,
        ielts_domain::Activity::Listening, ielts_domain::Activity::Vocabulary] {
        let (_dir, conn) = open();
        let scope = ielts_domain::MemoryScope::Activity { key: activity }.storage_key();
        for i in 0..8 {
            memory(&conn, &format!("mem-module-{i}"), "strategy", "Check the evidence.", "inferred", 0.8, "active");
        }
        conn.execute("UPDATE memory_items SET scope=?1", [scope]).unwrap();
        let select = || system_context::build_coach_system_context_for_activity(&conn, "local", activity).unwrap();
        assert_eq!(select().memories.len(), 6, "{activity:?}");
        global(&conn, "mem-global-a", "Prefer concrete examples.");
        global(&conn, "mem-global-b", "Review before noon.");
        global(&conn, "mem-global-c", "Check progress weekly.");
        let snapshot = select();
        assert_eq!(snapshot.memories.len(), 8);
        assert_eq!(&ids(&snapshot.memories)[6..], ["mem-global-a", "mem-global-b"]);
    }
}

#[test]
fn real_selection_drops_long_module_memories_before_short_global_memories() {
    let (_dir, conn) = open();
    for i in 0..8 {
        memory(&conn, &format!("mem-module-{i}"), "strategy", &"学习".repeat(125), "inferred", 0.8, "active");
    }
    global(&conn, "mem-global-a", "Explain with one concrete example.");
    global(&conn, "mem-global-b", "Compare similar ideas.");
    let snapshot = profile(&conn);
    let kept = ids(&snapshot.memories);
    assert_eq!(&kept[kept.len() - 2..], ["mem-global-a", "mem-global-b"]);
    assert!(kept.iter().any(|id| id.starts_with("mem-module-")));
    assert!(kept.len() < 8);
    assert!(ielts_domain::estimate_tokens(&serde_json::to_string(&snapshot).unwrap()) <= PROFILE_TOKEN_BUDGET);
}

#[test]
fn global_memories_survive_preference_pressure_but_still_obey_the_budget() {
    let (_dir, conn) = open();
    for i in 0..5 {
        preference(&conn, &format!("coach.{i}"), json!("学习".repeat(125)));
    }
    global(&conn, "mem-global-a", "Explain with one concrete example.");
    global(&conn, "mem-global-b", "Compare similar ideas.");
    let snapshot = profile(&conn);
    assert_eq!(ids(&snapshot.memories), ["mem-global-a", "mem-global-b"]);
    assert!(snapshot.preferences.len() < 5);
    assert!(ielts_domain::estimate_tokens(&serde_json::to_string(&snapshot).unwrap()) <= PROFILE_TOKEN_BUDGET);
}
