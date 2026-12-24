-- Which pairing a scheduled prompt came through, so that it ends together
-- with that pairing. Empty for this computer's own, and for older ones.
ALTER TABLE agent_scheduled_tasks ADD COLUMN remote_pairing TEXT NOT NULL DEFAULT '';
