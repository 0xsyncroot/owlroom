-- Through which pairing somebody sent or decided something: names are what
-- people call themselves, and may change or be taken by someone else. A hash
-- that opens nothing, and only for the computer that runs the session. Empty
-- for whoever sits there, and in what was stored before.
ALTER TABLE claude_session_prompts ADD COLUMN sender_pairing TEXT NOT NULL DEFAULT '';
ALTER TABLE claude_session_events ADD COLUMN who_pairing TEXT NOT NULL DEFAULT '';
