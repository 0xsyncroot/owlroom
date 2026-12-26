-- Whether people on other machines may see a session, all sessions of a
-- workspace, or all of a project. NULL: nobody chose, so the wider choice
-- counts. It stands in the row it is about and goes with it.
ALTER TABLE chat_sessions ADD COLUMN remote_shared INTEGER;
ALTER TABLE workspaces ADD COLUMN remote_shared INTEGER;
ALTER TABLE repositories ADD COLUMN remote_shared INTEGER;
