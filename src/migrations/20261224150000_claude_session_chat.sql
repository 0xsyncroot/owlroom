-- Which prompt of Claude's transcript a stored one is, and whether it was
-- sent on this machine. NULL and 0 in what was stored before.
ALTER TABLE claude_session_prompts ADD COLUMN prompt_id TEXT;
ALTER TABLE claude_session_prompts ADD COLUMN from_host INTEGER NOT NULL DEFAULT 0;

-- Where Claude keeps the transcript of a session's conversation, as it said
-- itself. Needed to show the chat of a session that no longer runs.
CREATE TABLE IF NOT EXISTS claude_session_transcripts (
    chat_session_id   TEXT PRIMARY KEY REFERENCES chat_sessions(id) ON DELETE CASCADE,
    claude_session_id TEXT NOT NULL,
    path              TEXT NOT NULL
);
