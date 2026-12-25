-- Two settings had the app's old name in their key. OR IGNORE: a value under
-- the new key is newer.
UPDATE OR IGNORE app_settings SET key = 'owlroom_mcp_enabled' WHERE key = 'claudette_mcp_enabled';
UPDATE OR IGNORE app_settings SET key = 'owlroom_terminal_enabled' WHERE key = 'claudette_terminal_enabled';
