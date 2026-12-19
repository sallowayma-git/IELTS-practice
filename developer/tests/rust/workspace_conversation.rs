mod tests {
    use super::*;

    #[tokio::test]
    async fn workspace_turns_survive_grant_renewal_and_are_scoped_to_thread_and_directory() {
        let conversations = WorkspaceConversations::default();
        let root = Path::new("workspace");
        let id = Uuid::new_v4();
        let first = conversations.open(id, root).unwrap();
        let mut active = first.lock().await;
        let next = conversations.open(id, root).unwrap();
        assert!(next.try_lock().is_err());
        assert!(conversations.open(id, Path::new("other")).is_err());
        let other = conversations.open(Uuid::new_v4(), root).unwrap();
        assert!(other.lock().await.history().is_empty());
        for i in 0..10 {
            active.remember(&format!("question-{i}"), "answer");
        }
        drop(active);
        let turns = next.lock().await.history();
        assert_eq!(turns.len(), HISTORY_TURNS);
        assert_eq!(turns[0].question, "question-2");
        assert_eq!(turns.last().unwrap().question, "question-9");
        assert!(other.lock().await.history().is_empty());
    }
}
