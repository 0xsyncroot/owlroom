//! Usage of native Claude sessions next to that of the app's own engine.

/// Every message with its usage: `chat_messages`, and what was read from the
/// transcripts of native sessions. The latter stays when its workspace is
/// deleted, so `deleted_workspace_summaries` must not have it as well.
pub(super) const USAGE_ROWS: &str = "(
    SELECT workspace_id, chat_session_id, role, created_at, cost_usd, input_tokens,
           output_tokens, cache_read_tokens, cache_creation_tokens
    FROM chat_messages
    UNION ALL
    SELECT workspace_id, chat_session_id, 'assistant', created_at, cost_usd, input_tokens,
           output_tokens, cache_read_tokens, cache_creation_tokens
    FROM claude_message_usage
)";

/// What says which model and backend a session used: turns of the app's own
/// engine, and messages of native sessions.
pub(super) const MODEL_ROWS: &str = "(
    SELECT workspace_id, chat_session_id, model, backend_kind, created_at
    FROM turn_usage
    UNION ALL
    SELECT workspace_id, chat_session_id, model, 'anthropic', created_at
    FROM claude_message_usage
)";
