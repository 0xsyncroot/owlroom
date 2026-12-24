-- What people sent to a native Claude session, and who sent it. For people
-- only: Claude never sees the names. An empty name means nobody can tell.
CREATE TABLE IF NOT EXISTS claude_session_prompts (
    id              INTEGER PRIMARY KEY,
    chat_session_id TEXT NOT NULL REFERENCES chat_sessions(id) ON DELETE CASCADE,
    sent_at_ms      INTEGER NOT NULL,
    sender_name     TEXT NOT NULL,
    sender_role     TEXT NOT NULL DEFAULT '',
    text            TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_claude_session_prompts_session
    ON claude_session_prompts(chat_session_id, id);
