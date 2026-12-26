-- Rows of a Hermes Agent 1.1.1 `state.db` (schema version 35); see README.md of the fixtures.
CREATE TABLE schema_version (
    version INTEGER NOT NULL
);
CREATE TABLE system_prompts (
    hash TEXT PRIMARY KEY,
    prompt TEXT NOT NULL
);
CREATE TABLE sessions (
    id TEXT PRIMARY KEY,
    runtime_revision INTEGER NOT NULL DEFAULT 0,
    runtime_generation INTEGER NOT NULL DEFAULT 0,
    source TEXT NOT NULL,
    created_source TEXT,
    user_id TEXT,
    session_key TEXT,
    chat_id TEXT,
    chat_type TEXT,
    thread_id TEXT,
    display_name TEXT,
    origin_json TEXT,
    expiry_finalized INTEGER DEFAULT 0,
    model TEXT,
    model_config TEXT,
    system_prompt TEXT,
    system_prompt_hash TEXT,
    parent_session_id TEXT,
    started_at REAL NOT NULL,
    ended_at REAL,
    end_reason TEXT,
    message_count INTEGER DEFAULT 0,
    tool_call_count INTEGER DEFAULT 0,
    input_tokens INTEGER DEFAULT 0,
    output_tokens INTEGER DEFAULT 0,
    cache_read_tokens INTEGER DEFAULT 0,
    cache_write_tokens INTEGER DEFAULT 0,
    reasoning_tokens INTEGER DEFAULT 0,
    cwd TEXT,
    git_branch TEXT,
    git_repo_root TEXT,
    git_metadata_generation INTEGER NOT NULL DEFAULT 0,
    billing_provider TEXT,
    billing_base_url TEXT,
    billing_mode TEXT,
    estimated_cost_usd REAL,
    actual_cost_usd REAL,
    cost_status TEXT,
    cost_source TEXT,
    pricing_version TEXT,
    title TEXT,
    title_source TEXT,
    last_activity_at REAL,
    last_activity_description TEXT,
    last_activity_provenance TEXT,
    api_call_count INTEGER DEFAULT 0,
    handoff_state TEXT,
    handoff_platform TEXT,
    handoff_error TEXT,
    compression_failure_cooldown_until REAL,
    compression_failure_error TEXT,
    compression_fallback_streak INTEGER NOT NULL DEFAULT 0,
    compression_ineffective_count INTEGER NOT NULL DEFAULT 0,
    compression_recovery_deadline REAL,
    compression_overload_streak INTEGER NOT NULL DEFAULT 0,
    profile_name TEXT,
    transport_profile TEXT,
    rewind_count INTEGER NOT NULL DEFAULT 0,
    archived INTEGER NOT NULL DEFAULT 0,
    auto_archived INTEGER NOT NULL DEFAULT 0,
    pinned INTEGER NOT NULL DEFAULT 0,
    hidden INTEGER NOT NULL DEFAULT 0,
    last_read_at REAL,
    tool_names TEXT,
    transcript_revision INTEGER NOT NULL DEFAULT 0,
    prompt_cache_clock TEXT,
    project_id TEXT,
    FOREIGN KEY (parent_session_id) REFERENCES sessions(id),
    FOREIGN KEY (system_prompt_hash) REFERENCES system_prompts(hash)
);
CREATE TABLE messages (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    session_id TEXT NOT NULL REFERENCES sessions(id),
    role TEXT NOT NULL,
    content TEXT,
    tool_call_id TEXT,
    tool_calls TEXT,
    tool_name TEXT,
    effect_disposition TEXT,
    timestamp REAL NOT NULL,
    token_count INTEGER,
    finish_reason TEXT,
    reasoning TEXT,
    reasoning_content TEXT,
    reasoning_details TEXT,
    codex_reasoning_items TEXT,
    codex_message_items TEXT,
    platform_message_id TEXT,
    observed INTEGER DEFAULT 0,
    _compressed_summary INTEGER NOT NULL DEFAULT 0,
    active INTEGER NOT NULL DEFAULT 1,
    compacted INTEGER NOT NULL DEFAULT 0,
    api_content TEXT,
    display_kind TEXT,
    display_metadata TEXT,
    display_identity BLOB,
    display_order INTEGER,
    message_uid TEXT,
    absorbed_message_uids TEXT,
    tool_call_uids TEXT,
    tool_call_uid TEXT
);
CREATE TABLE session_model_usage (
    session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    model TEXT NOT NULL,
    billing_provider TEXT NOT NULL DEFAULT '',
    billing_base_url TEXT NOT NULL DEFAULT '',
    billing_mode TEXT NOT NULL DEFAULT '',
    task TEXT NOT NULL DEFAULT '',
    api_call_count INTEGER NOT NULL DEFAULT 0,
    input_tokens INTEGER NOT NULL DEFAULT 0,
    output_tokens INTEGER NOT NULL DEFAULT 0,
    cache_read_tokens INTEGER NOT NULL DEFAULT 0,
    cache_write_tokens INTEGER NOT NULL DEFAULT 0,
    reasoning_tokens INTEGER NOT NULL DEFAULT 0,
    estimated_cost_usd REAL NOT NULL DEFAULT 0,
    actual_cost_usd REAL NOT NULL DEFAULT 0,
    cost_status TEXT,
    cost_source TEXT,
    first_seen REAL,
    last_seen REAL,
    PRIMARY KEY (session_id, model, billing_provider, billing_base_url, billing_mode, task)
);
INSERT INTO schema_version VALUES (35);
INSERT INTO sessions (id, source, created_source, model, model_config, parent_session_id, started_at, ended_at, end_reason, message_count, cwd, title, title_source, rewind_count, transcript_revision) VALUES ('local-85a8a7c9bd00c21ad511e6cd0cee4140e43c081bbd7257095501500781c0a317', 'local', 'cli', 'journey-model-2', '{}', NULL, 1798269917.497407, NULL, NULL, 6, '/work/app', '로그인 카드 만들기', 'llm', 0, 0);
INSERT INTO messages (id, session_id, role, content, timestamp, active, display_metadata, display_order) VALUES (1, 'local-85a8a7c9bd00c21ad511e6cd0cee4140e43c081bbd7257095501500781c0a317', 'user', 'OK라고만 답해. 하나', 1798269918.169919, 1, '{"submission_id": "c8d550d9029346d585f576a57f9530d1", "presentation": "user"}', 1);
INSERT INTO messages (id, session_id, role, content, timestamp, finish_reason, active, display_metadata, display_order) VALUES (2, 'local-85a8a7c9bd00c21ad511e6cd0cee4140e43c081bbd7257095501500781c0a317', 'assistant', 'OK', 1798269918.476761, 'stop', 1, '{"reasoning_tokens": 10}', 2);
INSERT INTO messages (id, session_id, role, content, timestamp, active, api_content, display_metadata, display_order) VALUES (3, 'local-85a8a7c9bd00c21ad511e6cd0cee4140e43c081bbd7257095501500781c0a317', 'user', 'OK라고만 답해. 둘', 1798269943.4951, 1, '[Note: model was just switched from journey-model to journey-model-2 via Custom endpoint. Adjust your self-identification accordingly.]

OK라고만 답해. 둘', '{"submission_id": "9d3ce3289cb6439282804a0a376e731d", "presentation": "user"}', 3);
INSERT INTO messages (id, session_id, role, content, timestamp, finish_reason, active, display_metadata, display_order) VALUES (4, 'local-85a8a7c9bd00c21ad511e6cd0cee4140e43c081bbd7257095501500781c0a317', 'assistant', 'OK', 1798269943.60153, 'stop', 1, '{"reasoning_tokens": 10}', 4);
INSERT INTO messages (id, session_id, role, content, timestamp, active, display_metadata, display_order) VALUES (5, 'local-85a8a7c9bd00c21ad511e6cd0cee4140e43c081bbd7257095501500781c0a317', 'user', '실패할 말', 1798269961.067249, 1, '{"submission_id": "1b4bbb4ada2e45f0949af3fef1133821", "presentation": "user"}', 5);
INSERT INTO messages (id, session_id, role, content, timestamp, active, display_kind, display_metadata, display_order) VALUES (6, 'local-85a8a7c9bd00c21ad511e6cd0cee4140e43c081bbd7257095501500781c0a317', 'assistant', 'Your request was not processed. Send it again if you still want me to carry it out.', 1798269961.283249, 1, 'failed_turn', '{"error": "HTTP 400: the model refused this request", "error_surface": {"layer": "provider", "code": "format_error", "retryable": false, "provider": "custom", "model": "journey-model-2", "provider_label": "custom"}}', 6);
INSERT INTO session_model_usage (session_id, model, billing_provider, billing_base_url, billing_mode, task, api_call_count, input_tokens, output_tokens, cache_read_tokens, cache_write_tokens, reasoning_tokens, estimated_cost_usd, actual_cost_usd, cost_status, cost_source, first_seen, last_seen) VALUES ('local-85a8a7c9bd00c21ad511e6cd0cee4140e43c081bbd7257095501500781c0a317', 'journey-model', 'custom', 'http://127.0.0.1/v1', '', '', 1, 800, 50, 200, 0, 10, 0.0, 0.0, 'unknown', 'none', 1798269918.479622, 1798269918.479622);
INSERT INTO session_model_usage (session_id, model, billing_provider, billing_base_url, billing_mode, task, api_call_count, input_tokens, output_tokens, cache_read_tokens, cache_write_tokens, reasoning_tokens, estimated_cost_usd, actual_cost_usd, first_seen, last_seen) VALUES ('local-85a8a7c9bd00c21ad511e6cd0cee4140e43c081bbd7257095501500781c0a317', 'journey-model', 'custom', 'http://127.0.0.1/v1', '', 'title_generation', 1, 800, 50, 200, 0, 10, 0.0, 0.0, 1798269918.49684, 1798269918.49684);
INSERT INTO session_model_usage (session_id, model, billing_provider, billing_base_url, billing_mode, task, api_call_count, input_tokens, output_tokens, cache_read_tokens, cache_write_tokens, reasoning_tokens, estimated_cost_usd, actual_cost_usd, cost_status, cost_source, first_seen, last_seen) VALUES ('local-85a8a7c9bd00c21ad511e6cd0cee4140e43c081bbd7257095501500781c0a317', 'journey-model-2', 'custom', 'http://127.0.0.1/v1', '', '', 1, 800, 50, 200, 0, 10, 0.0, 0.0, 'unknown', 'none', 1798269943.6033092, 1798269943.6033092);
