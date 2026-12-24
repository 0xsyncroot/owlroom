-- What native Claude sessions used, read from Claude's own transcripts: one
-- row per message of the API, whatever session or copy of it was read first.
-- No foreign keys on purpose: usage must outlive the workspace and the chat
-- session it was recorded against. No cost means that no list price is known.
CREATE TABLE IF NOT EXISTS claude_message_usage (
    message_id            TEXT PRIMARY KEY,
    chat_session_id       TEXT NOT NULL,
    workspace_id          TEXT NOT NULL,
    repository_id         TEXT NOT NULL,
    turn                  TEXT, -- the prompt that it answers, if known
    model                 TEXT NOT NULL,
    input_tokens          INTEGER NOT NULL,
    output_tokens         INTEGER NOT NULL,
    cache_read_tokens     INTEGER NOT NULL,
    cache_creation_tokens INTEGER NOT NULL,
    cost_usd              REAL,
    created_at            TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_claude_message_usage_created
    ON claude_message_usage(created_at);
CREATE INDEX IF NOT EXISTS idx_claude_message_usage_workspace
    ON claude_message_usage(workspace_id);
CREATE INDEX IF NOT EXISTS idx_claude_message_usage_session
    ON claude_message_usage(chat_session_id, created_at);

-- How far each transcript was read. `guard` is what stands before `offset`:
-- when it is no longer there, the file is another one. `turn` is the last
-- prompt before it.
CREATE TABLE IF NOT EXISTS claude_usage_places (
    path   TEXT PRIMARY KEY,
    offset INTEGER NOT NULL,
    guard  BLOB NOT NULL,
    turn   TEXT
);

-- Conversations whose process runs now, by the id of their `agent_sessions`
-- row. What is left here when the app starts is from one that crashed.
-- `outcome` is the reason that holds if the process ends now.
CREATE TABLE IF NOT EXISTS claude_open_runs (
    claude_session_id TEXT PRIMARY KEY,
    chat_session_id   TEXT NOT NULL,
    outcome           TEXT
);
