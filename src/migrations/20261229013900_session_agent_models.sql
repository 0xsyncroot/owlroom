-- Which model an agent uses in a session, and how much it thinks. NULL: as its
-- own settings say, as in all sessions before.
ALTER TABLE session_agents ADD COLUMN model TEXT;
ALTER TABLE session_agents ADD COLUMN effort TEXT;
