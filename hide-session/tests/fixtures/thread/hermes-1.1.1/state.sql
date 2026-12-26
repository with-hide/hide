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
INSERT INTO sessions (id, source, created_source, model, model_config, parent_session_id, started_at, ended_at, end_reason, message_count, cwd, title, title_source, rewind_count, transcript_revision) VALUES ('local-6ba66f15e5cfe3a1cfd049ea61276ac6daeb6eb286d048c03f30db9aa7df5e4d', 'local', 'cli', 'journey-model', '{}', NULL, 1798269398.469237, 1798269549.141949, 'cli_close', 18, '/work/app', '로그인 카드 만들기', 'llm', 0, 0);
INSERT INTO messages (id, session_id, role, content, timestamp, active, display_metadata, display_order) VALUES (1, 'local-6ba66f15e5cfe3a1cfd049ea61276ac6daeb6eb286d048c03f30db9aa7df5e4d', 'user', '[The user attached an image. Here''s what it contains:
로그인 카드 만들기]
[If you need a closer look, use vision_analyze with image_url: /work/app/mock.png]

mock.png는 로그인 카드 디자인이야. 먼저 할 일 목록을 만들고 진행해 줘. 1) mock.png를 보고 무엇이 그려져 있는지 짧게 말해 줘. 2) 이 디자인과 같은 login.html을 만들어 줘. 3) app.js의 greet가 "Hi" 대신 "Hello, <name>!"을 돌려주게 고쳐 줘. 4) mock.png를 docs/mock-copy.png로 복사해 줘. 끝나면 한국어로 짧게 정리해 줘.', 1798269406.793626, 1, '{"submission_id": "66dcfd9cccb04f25b9d21146998a8bea", "presentation": "user"}', 1);
INSERT INTO messages (id, session_id, role, content, tool_calls, timestamp, finish_reason, reasoning, reasoning_content, active, display_metadata, display_order) VALUES (2, 'local-6ba66f15e5cfe3a1cfd049ea61276ac6daeb6eb286d048c03f30db9aa7df5e4d', 'assistant', '할 일을 적고 시작합니다.', '[{"id": "call_00110", "call_id": "call_00110", "response_item_id": "fc_00110", "type": "function", "function": {"name": "tool_search", "arguments": "{\"queries\": [\"todo list\"]}"}}]', 1798269407.6965451, 'tool_calls', '먼저 목록을 만든다.', '먼저 목록을 만든다.', 1, '{"reasoning_tokens": 10}', 2);
INSERT INTO messages (id, session_id, role, content, tool_call_id, tool_name, timestamp, active, display_order) VALUES (3, 'local-6ba66f15e5cfe3a1cfd049ea61276ac6daeb6eb286d048c03f30db9aa7df5e4d', 'tool', '{"queries": ["todo list"], "results": []}', 'call_00110', 'tool_search', 1798269407.8606799, 1, 3);
INSERT INTO messages (id, session_id, role, content, tool_calls, timestamp, finish_reason, active, display_metadata, display_order) VALUES (4, 'local-6ba66f15e5cfe3a1cfd049ea61276ac6daeb6eb286d048c03f30db9aa7df5e4d', 'assistant', '', '[{"id": "call_00120", "call_id": "call_00120", "response_item_id": "fc_00120", "type": "function", "function": {"name": "tool_call", "arguments": "{\"calls\": [{\"name\": \"todo_list\", \"arguments\": {\"todos\": [{\"id\": \"1\", \"content\": \"mock.png \ubcf4\uae30\", \"status\": \"in_progress\"}, {\"id\": \"2\", \"content\": \"login.html \ub9cc\ub4e4\uae30\", \"status\": \"pending\"}, {\"id\": \"3\", \"content\": \"app.js \uace0\uce58\uae30\", \"status\": \"pending\"}]}}]}"}}]', 1798269407.929306, 'tool_calls', 1, '{"reasoning_tokens": 10}', 4);
INSERT INTO messages (id, session_id, role, content, tool_call_id, tool_name, timestamp, active, display_order) VALUES (5, 'local-6ba66f15e5cfe3a1cfd049ea61276ac6daeb6eb286d048c03f30db9aa7df5e4d', 'tool', '{"todos": [{"id": "1", "content": "mock.png 보기", "status": "in_progress"}, {"id": "2", "content": "login.html 만들기", "status": "pending"}, {"id": "3", "content": "app.js 고치기", "status": "pending"}], "revision": 1, "summary": {"total": 3, "pending": 2, "in_progress": 1, "completed": 0, "cancelled": 0}}', 'call_00120', 'todo_list', 1798269409.870683, 1, 5);
INSERT INTO messages (id, session_id, role, content, tool_calls, timestamp, finish_reason, active, display_metadata, display_order) VALUES (6, 'local-6ba66f15e5cfe3a1cfd049ea61276ac6daeb6eb286d048c03f30db9aa7df5e4d', 'assistant', '', '[{"id": "call_00190", "call_id": "call_00190", "response_item_id": "fc_00190", "type": "function", "function": {"name": "vision_analyze", "arguments": "{\"image_url\": \"/work/app/mock.png\", \"question\": \"\ubb34\uc5c7\uc774 \uadf8\ub824\uc838 \uc788\ub098?\"}"}}, {"id": "call_00191", "call_id": "call_00191", "response_item_id": "fc_00191", "type": "function", "function": {"name": "read_file", "arguments": "{\"path\": \"app.js\"}"}}]', 1798269409.9810739, 'tool_calls', 1, '{"reasoning_tokens": 10}', 6);
INSERT INTO messages (id, session_id, role, content, tool_call_id, tool_name, timestamp, active, display_order) VALUES (7, 'local-6ba66f15e5cfe3a1cfd049ea61276ac6daeb6eb286d048c03f30db9aa7df5e4d', 'tool', '{
  "success": true,
  "analysis": "로그인 카드 만들기"
}', 'call_00190', 'vision_analyze', 1798269410.296513, 1, 7);
INSERT INTO messages (id, session_id, role, content, tool_call_id, tool_name, timestamp, active, display_order) VALUES (8, 'local-6ba66f15e5cfe3a1cfd049ea61276ac6daeb6eb286d048c03f30db9aa7df5e4d', 'tool', '{"content": "1|export function greet(name) {\n2|  return \"Hi\";\n3|}\n4|\n5|export function total(items) {\n6|  let sum = 0;\n7|  for (const item of items) sum += item.price;\n8|  return sum;\n9|}", "total_lines": 9, "file_size": 157, "truncated": false, "is_binary": false, "is_image": false, "not_found": false}', 'call_00191', 'read_file', 1798269410.4327989, 1, 8);
INSERT INTO messages (id, session_id, role, content, tool_calls, timestamp, finish_reason, active, display_metadata, display_order) VALUES (9, 'local-6ba66f15e5cfe3a1cfd049ea61276ac6daeb6eb286d048c03f30db9aa7df5e4d', 'assistant', '로그인 카드가 보입니다.', '[{"id": "call_00210", "call_id": "call_00210", "response_item_id": "fc_00210", "type": "function", "function": {"name": "write_file", "arguments": "{\"path\": \"login.html\", \"content\": \"<!doctype html>\\n<html lang=\\\"ko\\\">\\n<body><form><input type=\\\"email\\\"><button>Sign in</button></form></body>\\n</html>\\n\"}"}}, {"id": "call_00211", "call_id": "call_00211", "response_item_id": "fc_00211", "type": "function", "function": {"name": "patch", "arguments": "{\"path\": \"app.js\", \"old_string\": \"  return \\\"Hi\\\";\", \"new_string\": \"  return `Hello, ${name}!`;\"}"}}]', 1798269410.470177, 'tool_calls', 1, '{"reasoning_tokens": 10}', 9);
INSERT INTO messages (id, session_id, role, content, tool_call_id, tool_name, timestamp, active, display_order) VALUES (10, 'local-6ba66f15e5cfe3a1cfd049ea61276ac6daeb6eb286d048c03f30db9aa7df5e4d', 'tool', '{"bytes_written": 112, "dirs_created": true, "verified": true, "lint": {"status": "skipped", "message": "No linter for .html files"}, "resolved_path": "/work/app/login.html", "files_modified": ["/work/app/login.html"]}', 'call_00210', 'write_file', 1798269410.697742, 1, 10);
INSERT INTO messages (id, session_id, role, content, tool_call_id, tool_name, timestamp, active, display_order) VALUES (11, 'local-6ba66f15e5cfe3a1cfd049ea61276ac6daeb6eb286d048c03f30db9aa7df5e4d', 'tool', '{"success": true, "diff": "--- a//work/app/app.js\n+++ b//work/app/app.js\n@@ -1,5 +1,5 @@\n export function greet(name) {\n-  return \"Hi\";\n+  return `Hello, ${name}!`;\n }\n \n export function total(items) {\n", "files_modified": ["/work/app/app.js"], "lint": {"status": "ok", "output": ""}, "resolved_path": "/work/app/app.js"}', 'call_00211', 'patch', 1798269411.363216, 1, 11);
INSERT INTO messages (id, session_id, role, content, tool_calls, timestamp, finish_reason, active, display_metadata, display_order) VALUES (12, 'local-6ba66f15e5cfe3a1cfd049ea61276ac6daeb6eb286d048c03f30db9aa7df5e4d', 'assistant', '', '[{"id": "call_00230", "call_id": "call_00230", "response_item_id": "fc_00230", "type": "function", "function": {"name": "terminal", "arguments": "{\"command\": \"mkdir -p docs && cp mock.png docs/mock-copy.png && ls docs\"}"}}, {"id": "call_00231", "call_id": "call_00231", "response_item_id": "fc_00231", "type": "function", "function": {"name": "terminal", "arguments": "{\"command\": \"cat missing.txt\"}"}}, {"id": "call_00232", "call_id": "call_00232", "response_item_id": "fc_00232", "type": "function", "function": {"name": "search_files", "arguments": "{\"pattern\": \"greet\", \"path\": \".\"}"}}]', 1798269411.402886, 'tool_calls', 1, '{"reasoning_tokens": 10}', 12);
INSERT INTO messages (id, session_id, role, content, tool_call_id, tool_name, timestamp, active, display_order) VALUES (13, 'local-6ba66f15e5cfe3a1cfd049ea61276ac6daeb6eb286d048c03f30db9aa7df5e4d', 'tool', '{"output": "mock-copy.png", "exit_code": 0, "error": null}', 'call_00230', 'terminal', 1798269411.763139, 1, 13);
INSERT INTO messages (id, session_id, role, content, tool_call_id, tool_name, timestamp, active, display_order) VALUES (14, 'local-6ba66f15e5cfe3a1cfd049ea61276ac6daeb6eb286d048c03f30db9aa7df5e4d', 'tool', '{"output": "cat: missing.txt: No such file or directory", "exit_code": 1, "error": null}', 'call_00231', 'terminal', 1798269411.897714, 1, 14);
INSERT INTO messages (id, session_id, role, content, tool_call_id, tool_name, timestamp, active, display_order) VALUES (15, 'local-6ba66f15e5cfe3a1cfd049ea61276ac6daeb6eb286d048c03f30db9aa7df5e4d', 'tool', '{"total_count": 1, "matches": [{"path": "./app.js", "line": 1, "content": "export function greet(name) {"}], "complete": "Complete: 1 result rows in 1 files in the requested search scope under . (hidden and gitignored files checked too, except dependency/build trees such as .git, node_modules, .venv, build, dist, vendor): none match among the additional files checked."}', 'call_00232', 'search_files', 1798269412.091991, 1, 15);
INSERT INTO messages (id, session_id, role, content, tool_calls, timestamp, finish_reason, active, display_metadata, display_order) VALUES (16, 'local-6ba66f15e5cfe3a1cfd049ea61276ac6daeb6eb286d048c03f30db9aa7df5e4d', 'assistant', '', '[{"id": "call_00260", "call_id": "call_00260", "response_item_id": "fc_00260", "type": "function", "function": {"name": "tool_call", "arguments": "{\"calls\": [{\"name\": \"todo_list\", \"arguments\": {\"todos\": [{\"id\": \"1\", \"content\": \"mock.png \ubcf4\uae30\", \"status\": \"completed\"}, {\"id\": \"2\", \"content\": \"login.html \ub9cc\ub4e4\uae30\", \"status\": \"completed\"}, {\"id\": \"3\", \"content\": \"app.js \uace0\uce58\uae30\", \"status\": \"completed\"}]}}]}"}}]', 1798269412.1346, 'tool_calls', 1, '{"reasoning_tokens": 10}', 16);
INSERT INTO messages (id, session_id, role, content, tool_call_id, tool_name, timestamp, active, display_order) VALUES (17, 'local-6ba66f15e5cfe3a1cfd049ea61276ac6daeb6eb286d048c03f30db9aa7df5e4d', 'tool', '{"todos": [{"id": "1", "content": "mock.png 보기", "status": "completed"}, {"id": "2", "content": "login.html 만들기", "status": "completed"}, {"id": "3", "content": "app.js 고치기", "status": "completed"}], "revision": 2, "summary": {"total": 3, "pending": 0, "in_progress": 0, "completed": 3, "cancelled": 0}}', 'call_00260', 'todo_list', 1798269412.15563, 1, 17);
INSERT INTO messages (id, session_id, role, content, timestamp, finish_reason, active, display_metadata, display_order) VALUES (18, 'local-6ba66f15e5cfe3a1cfd049ea61276ac6daeb6eb286d048c03f30db9aa7df5e4d', 'assistant', '완료했습니다. login.html을 만들고 greet를 고쳤습니다.', 1798269412.2053041, 'stop', 1, '{"reasoning_tokens": 10}', 18);
INSERT INTO session_model_usage (session_id, model, billing_provider, billing_base_url, billing_mode, task, api_call_count, input_tokens, output_tokens, cache_read_tokens, cache_write_tokens, reasoning_tokens, estimated_cost_usd, actual_cost_usd, cost_status, cost_source, first_seen, last_seen) VALUES ('local-6ba66f15e5cfe3a1cfd049ea61276ac6daeb6eb286d048c03f30db9aa7df5e4d', 'journey-model', 'custom', 'http://127.0.0.1/v1', '', '', 7, 5600, 350, 1400, 0, 70, 0.0, 0.0, 'unknown', 'none', 1798269407.787051, 1798269412.204802);
INSERT INTO session_model_usage (session_id, model, billing_provider, billing_base_url, billing_mode, task, api_call_count, input_tokens, output_tokens, cache_read_tokens, cache_write_tokens, reasoning_tokens, estimated_cost_usd, actual_cost_usd, first_seen, last_seen) VALUES ('local-6ba66f15e5cfe3a1cfd049ea61276ac6daeb6eb286d048c03f30db9aa7df5e4d', 'journey-model', 'custom', 'http://127.0.0.1/v1', '', 'vision', 1, 800, 50, 200, 0, 10, 0.0, 0.0, 1798269410.263344, 1798269410.263344);
INSERT INTO session_model_usage (session_id, model, billing_provider, billing_base_url, billing_mode, task, api_call_count, input_tokens, output_tokens, cache_read_tokens, cache_write_tokens, reasoning_tokens, estimated_cost_usd, actual_cost_usd, first_seen, last_seen) VALUES ('local-6ba66f15e5cfe3a1cfd049ea61276ac6daeb6eb286d048c03f30db9aa7df5e4d', 'journey-model', 'custom', 'http://127.0.0.1/v1', '', 'title_generation', 1, 800, 50, 200, 0, 10, 0.0, 0.0, 1798269412.2429729, 1798269412.2429729);
