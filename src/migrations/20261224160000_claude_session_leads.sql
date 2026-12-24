-- A lead session opens others with its tool: they name it as their parent.
-- `claude_name` is what other Claude sessions call a session. All of this is
-- empty for the sessions that were there before.
ALTER TABLE chat_sessions ADD COLUMN parent_session_id TEXT
    REFERENCES chat_sessions(id) ON DELETE SET NULL;
ALTER TABLE chat_sessions ADD COLUMN is_lead INTEGER NOT NULL DEFAULT 0;
ALTER TABLE chat_sessions ADD COLUMN claude_name TEXT;

-- Who did and decided what in a native Claude session. Rows are only added.
-- Messages stay in `claude_session_prompts`. For people only: Claude never
-- sees this. Without a name nobody can tell who it was.
CREATE TABLE IF NOT EXISTS claude_session_events (
    id              INTEGER PRIMARY KEY,
    chat_session_id TEXT NOT NULL REFERENCES chat_sessions(id) ON DELETE CASCADE,
    at_ms           INTEGER NOT NULL,
    kind            TEXT NOT NULL,
    who_name        TEXT,
    who_role        TEXT,
    from_host       INTEGER NOT NULL DEFAULT 0,
    text            TEXT NOT NULL DEFAULT '',
    detail          TEXT,
    prompt_id       TEXT
);

CREATE INDEX IF NOT EXISTS idx_claude_session_events_session
    ON claude_session_events(chat_session_id, at_ms, id);
CREATE INDEX IF NOT EXISTS idx_claude_session_prompts_time
    ON claude_session_prompts(chat_session_id, sent_at_ms, id);
CREATE INDEX IF NOT EXISTS idx_chat_sessions_parent
    ON chat_sessions(parent_session_id) WHERE parent_session_id IS NOT NULL;
