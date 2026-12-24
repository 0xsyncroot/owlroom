-- Who a scheduled prompt is from, when a paired machine created or last changed
-- it. Such a prompt only goes into a session that is shared when it fires.
ALTER TABLE agent_scheduled_tasks ADD COLUMN from_remote INTEGER NOT NULL DEFAULT 0;
ALTER TABLE agent_scheduled_tasks ADD COLUMN remote_name TEXT NOT NULL DEFAULT '';
ALTER TABLE agent_scheduled_tasks ADD COLUMN remote_role TEXT NOT NULL DEFAULT '';
-- A one-off prompt that found Claude busy is tried again until then.
ALTER TABLE agent_scheduled_tasks ADD COLUMN retry_until TEXT;
