CREATE INDEX events_history_provider ON session_events (provider, receipt_order DESC);
CREATE INDEX notifications_priority_history ON notifications (priority, receipt_order DESC);
CREATE INDEX notifications_priority_active ON notifications (priority, receipt_order DESC)
    WHERE dismissed_at_utc IS NULL;
CREATE INDEX notifications_by_session ON notifications (provider, provider_session_id);
CREATE INDEX sessions_history_workspace ON sessions (workspace_id, last_seen_utc DESC, id DESC);
