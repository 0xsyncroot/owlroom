-- Which agent holds a native session, and what is known of each that did.
-- A session without a row is Claude's, as all were before.
CREATE TABLE IF NOT EXISTS session_agents (
    chat_session_id  TEXT NOT NULL REFERENCES chat_sessions(id) ON DELETE CASCADE,
    -- 'claude', 'codex' or 'antigravity'.
    agent            TEXT NOT NULL,
    is_current       INTEGER NOT NULL DEFAULT 0,
    -- The agent's own id for its conversation. For Claude: the copy that
    -- Owlroom made, where the words of the other agents are added.
    conversation_id  TEXT,
    -- The file that the agent keeps of it, and how much of that is in the
    -- session's own conversation file. For Claude: not used.
    transcript_path  TEXT,
    read_to          INTEGER NOT NULL DEFAULT 0,
    -- When it said that its usage limit is reached, and until when. NULL:
    -- it did not, or did not say.
    limited_at_ms    INTEGER,
    limited_until_ms INTEGER,
    PRIMARY KEY (chat_session_id, agent)
);
