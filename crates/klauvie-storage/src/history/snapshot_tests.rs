use super::*;

#[test]
fn consistent_read_keeps_one_commit_across_notification_edits_and_retention() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("private");
    let mut writer = Storage::open(&path).unwrap();
    let reader = Storage::open(&path).unwrap();
    writer
        .connection
        .execute_batch(
            "
        INSERT INTO sessions(provider, provider_session_id, state, lifecycle, last_seen_utc)
        VALUES (1, 'snapshot-fixture', 3, 0, 10);
        INSERT INTO session_events(provider, provider_session_id, kind, evidence, received_utc)
        VALUES (1, 'snapshot-fixture', 1, 1, 10);
        INSERT INTO notifications VALUES (1, 1, 'snapshot-fixture', 2, 0, 10, NULL, NULL);",
        )
        .unwrap();
    let now = SystemTime::now();
    let filter = NotificationHistoryFilter::default();
    let (sessions, notices) = reader
        .read_consistent(|database| {
            let sessions = database.session_history(&HistoryFilter::default(), None, None)?;
            writer.transaction(|tx| {
                assert!(tx.mark_notification_read(1, now)?);
                assert!(tx.dismiss_notification(1, now)?);
                Ok(())
            })?;
            assert_eq!(writer.retention_step(now, 64)?.removed_events, [1]);
            let notices = database.notification_history(&filter, None, None)?;
            Ok((sessions.records, notices.records))
        })
        .unwrap();
    assert_eq!(sessions.len(), 1);
    assert_eq!(notices.len(), 1);
    assert_eq!(notices[0].session, sessions[0].session.key);
    assert_eq!(notices[0].read_at, None);
    assert_eq!(notices[0].dismissed_at, None);
    let current = reader.history_snapshot(None, None, &filter).unwrap();
    assert!(current.sessions.records.is_empty());
    assert!(current.notifications.records.is_empty());
}
