-- OpenCode 2.0.29's own tables, as `sqlite3 opencode.db .schema` prints them
-- (`project` cut to the column a session's key needs; `session_pending` and
-- `session_inbox` hold prompts not yet admitted as messages and stay empty).
CREATE TABLE `project` (`id` text PRIMARY KEY);
INSERT INTO project VALUES ('global');
CREATE TABLE `session_v2` (
          `id` text PRIMARY KEY,
          `project_id` text NOT NULL,
          `workspace_id` text,
          `parent_id` text,
          `fork_session_id` text,
          `fork_boundary` text,
          `slug` text NOT NULL,
          `directory` text NOT NULL,
          `path` text,
          `title` text,
          `version` text NOT NULL,
          `share_url` text,
          `summary_additions` integer,
          `summary_deletions` integer,
          `summary_files` integer,
          `summary_diffs` text,
          `metadata` text,
          `cost` real DEFAULT 0 NOT NULL,
          `tokens_input` integer DEFAULT 0 NOT NULL,
          `tokens_output` integer DEFAULT 0 NOT NULL,
          `tokens_reasoning` integer DEFAULT 0 NOT NULL,
          `tokens_cache_read` integer DEFAULT 0 NOT NULL,
          `tokens_cache_write` integer DEFAULT 0 NOT NULL,
          `revert` text,
          `permission` text,
          `agent` text,
          `model` text,
          `time_created` integer NOT NULL,
          `time_updated` integer NOT NULL,
          `time_idle` integer,
          `time_viewed` integer,
          `idle_outcome` text,
          `time_compacting` integer,
          `time_archived` integer,
          `time_suspended` integer,
          `resume_attempts` integer DEFAULT 0 NOT NULL,
          CONSTRAINT `fk_session_v2_project_id_project_id_fk` FOREIGN KEY (`project_id`) REFERENCES `project`(`id`) ON DELETE CASCADE
        );
CREATE INDEX `session_v2_project_idx` ON `session_v2` (`project_id`);
CREATE INDEX `session_v2_workspace_idx` ON `session_v2` (`workspace_id`);
CREATE INDEX `session_v2_parent_idx` ON `session_v2` (`parent_id`);
CREATE INDEX `session_v2_time_suspended_idx` ON `session_v2` (`time_suspended`) WHERE "session_v2"."time_suspended" is not null;
CREATE TABLE `session_message` (
          `id` text PRIMARY KEY,
          `session_id` text NOT NULL,
          `type` text NOT NULL,
          `seq` integer NOT NULL,
          `time_created` integer NOT NULL,
          `time_updated` integer NOT NULL,
          `data` text NOT NULL,
          CONSTRAINT `fk_session_message_session_id_session_v2_id_fk` FOREIGN KEY (`session_id`) REFERENCES `session_v2`(`id`) ON DELETE CASCADE
        );
CREATE UNIQUE INDEX `session_message_session_seq_idx` ON `session_message` (`session_id`,`seq`);
CREATE INDEX `session_message_session_type_seq_idx` ON `session_message` (`session_id`,`type`,`seq`);
CREATE INDEX `session_message_session_time_created_id_idx` ON `session_message` (`session_id`,`time_created`,`id`);
CREATE INDEX `session_message_time_created_idx` ON `session_message` (`time_created`);
CREATE TABLE `session_pending` (
          `id` text PRIMARY KEY,
          `session_id` text NOT NULL,
          `type` text NOT NULL,
          `data` text NOT NULL,
          `delivery` text,
          `admitted_seq` integer NOT NULL,
          `time_created` integer NOT NULL,
          CONSTRAINT `fk_session_pending_session_id_session_v2_id_fk` FOREIGN KEY (`session_id`) REFERENCES `session_v2`(`id`) ON DELETE CASCADE
        );
CREATE INDEX `session_pending_session_delivery_seq_idx` ON `session_pending` (`session_id`,`delivery`,`admitted_seq`);
CREATE UNIQUE INDEX `session_pending_session_compaction_idx` ON `session_pending` (`session_id`) WHERE "session_pending"."type" = 'compaction';
CREATE UNIQUE INDEX `session_pending_session_admitted_seq_idx` ON `session_pending` (`session_id`,`admitted_seq`);
CREATE TABLE `session_inbox` (
          `id` text PRIMARY KEY,
          `session_id` text NOT NULL,
          `type` text NOT NULL,
          `payload` text NOT NULL,
          `delivery` text NOT NULL,
          `enqueued_seq` integer NOT NULL,
          `time_created` integer NOT NULL,
          CONSTRAINT `fk_session_inbox_session_id_session_v2_id_fk` FOREIGN KEY (`session_id`) REFERENCES `session_v2`(`id`) ON DELETE CASCADE
        );
CREATE INDEX `session_inbox_session_delivery_seq_idx` ON `session_inbox` (`session_id`,`delivery`,`enqueued_seq`);
CREATE UNIQUE INDEX `session_inbox_session_enqueued_seq_idx` ON `session_inbox` (`session_id`,`enqueued_seq`);

-- The root session of a headless run made for this sample: its background
-- jobs end as `synthetic` messages; the subagent's own session stays out.
INSERT INTO session_v2 VALUES('ses_dd10d283bffe9fM4AyWyapa3SC','global',NULL,NULL,NULL,NULL,'kind-harbor','/work/app','','Background commands and subagent exit codes','2.0.29',NULL,NULL,NULL,NULL,NULL,NULL,0.0,19936,463,74,39936,0,NULL,NULL,NULL,NULL,1796083996704,1796084028285,1796084028287,NULL,'succeeded',NULL,NULL,NULL,0);
INSERT INTO session_message VALUES('msg_22ef2d8270018N1n5xhANI5H4V','ses_dd10d283bffe9fM4AyWyapa3SC','user',4,1796083997076,1796083997077,'{"time":{"created":1796083997076},"text":"\"Do these steps in order. 1) Run the shell command ''sleep 4; echo built; exit 3'' in the background. 2) Run the shell command ''sleep 2; echo ok'' in the background. 3) Start a subagent in the background with the task: ''Reply with the single word: ready''. 4) Run ''sleep 25'' in the foreground. 5) Report the exit code of each background command and what the subagent replied.\"","files":[]}');
INSERT INTO session_message VALUES('msg_22ef2d99a0013fGqbmfKbAgAMa','ses_dd10d283bffe9fM4AyWyapa3SC','assistant',5,1796083997087,1796083999307,'{"time":{"created":1796083997087,"streamed":1796083999251,"completed":1796083999306},"agent":"build","model":{"id":"deepseek-v4.1-flash","providerID":"bai"},"content":[{"type":"text","text":"I''ll run these in order. Steps 1–3 can start together, then the foreground sleep, then I''ll gather results."},{"type":"tool","id":"call_00_rkccpbq5sqczsooayddapxqb","name":"shell","executed":false,"state":{"status":"completed","input":{"command":"sleep 4; echo built; exit 3","background":true},"content":[{"type":"text","text":"Command moved to the background (shell ID: sh_22ef2e2280011ls7rUGDThI6HO).\nOutput is streaming to: /home/user/.local/share/opencode/shell/global/sh_22ef2e2280011ls7rUGDThI6HO.out"},{"type":"text","text":"You will be notified automatically when the command finishes. The notification will include the command''s output. Unless the user explicitly asks otherwise, DO NOT poll for completion, even if you need the final result to continue. Repeatedly sleeping and reading or searching the output file is polling, not useful work. You may read the current output if it lets you do useful work now, but do not repeatedly check it while waiting for the command to finish. Keep working on anything that does not depend on the result. If you have nothing else to do, end your response; you will be resumed automatically when the command finishes."}],"metadata":{"status":"running","truncated":false,"shellID":"sh_22ef2e2280011ls7rUGDThI6HO"}},"time":{"created":1796083998668,"ran":1796083999246,"completed":1796083999274}},{"type":"tool","id":"call_01_m57iqp654qc5yznxf0dkkjg4","name":"shell","executed":false,"state":{"status":"completed","input":{"command":"sleep 2; echo ok","background":true},"content":[{"type":"text","text":"Command moved to the background (shell ID: sh_22ef2e228002b6q3hfu68y0zVd).\nOutput is streaming to: /home/user/.local/share/opencode/shell/global/sh_22ef2e228002b6q3hfu68y0zVd.out"},{"type":"text","text":"You will be notified automatically when the command finishes. The notification will include the command''s output. Unless the user explicitly asks otherwise, DO NOT poll for completion, even if you need the final result to continue. Repeatedly sleeping and reading or searching the output file is polling, not useful work. You may read the current output if it lets you do useful work now, but do not repeatedly check it while waiting for the command to finish. Keep working on anything that does not depend on the result. If you have nothing else to do, end your response; you will be resumed automatically when the command finishes."}],"metadata":{"status":"running","truncated":false,"shellID":"sh_22ef2e228002b6q3hfu68y0zVd"}},"time":{"created":1796083998807,"ran":1796083999247,"completed":1796083999275}},{"type":"tool","id":"call_02_hplcbvun8kd7nmqvbouu5fx2","name":"subagent","executed":false,"state":{"status":"completed","input":{"agent":"general","description":"Reply ready","background":true,"prompt":"Reply with the single word: ready"},"content":[{"type":"text","text":"The subagent is working in the background (sessionID: ses_dd10d1decffeoHJP1JGrUZLpU5). You will be notified automatically when it finishes.\nDO NOT sleep, poll for progress, ask the subagent for status, or duplicate this subagent''s work; avoid working with the same files or topics it is using.\nWork on non-overlapping tasks, or briefly tell the user what you launched and end your response."}],"metadata":{"sessionID":"ses_dd10d1decffeoHJP1JGrUZLpU5","status":"running","truncated":false}},"time":{"created":1796083998969,"ran":1796083999248,"completed":1796083999286}}],"snapshot":{"start":"4b825dc642cb6eb9a060e54bf8d69288fbee4904","end":"4b825dc642cb6eb9a060e54bf8d69288fbee4904","files":[]},"finish":"tool-calls","rawFinish":"tool_calls","cost":0,"tokens":{"input":19027,"output":220,"reasoning":0,"cache":{"read":128,"write":0}}}');
INSERT INTO session_message VALUES('msg_22ef2e24f001bz7CoT6X26jNmt','ses_dd10d283bffe9fM4AyWyapa3SC','assistant',24,1796083999315,1796084025900,'{"time":{"created":1796083999315,"streamed":1796084000870,"completed":1796084025900},"agent":"build","model":{"id":"deepseek-v4.1-flash","providerID":"bai"},"content":[{"type":"reasoning","text":"Now step 4: foreground sleep 25.","state":{"reasoningField":"reasoning_content"},"time":{"created":1796084000701,"completed":1796084000868}},{"type":"tool","id":"call_00_zcqm6f4czpfwkr0hu691145e","name":"shell","executed":false,"state":{"status":"completed","input":{"command":"sleep 25","timeout":60000},"content":[{"type":"text","text":"(no output)"}],"metadata":{"status":"completed","truncated":false,"exit":0}},"time":{"created":1796084000709,"ran":1796084000870,"completed":1796084025887}}],"snapshot":{"start":"4b825dc642cb6eb9a060e54bf8d69288fbee4904","end":"4b825dc642cb6eb9a060e54bf8d69288fbee4904","files":[]},"finish":"tool-calls","rawFinish":"tool_calls","cost":0,"tokens":{"input":599,"output":57,"reasoning":10,"cache":{"read":19328,"write":0}}}');
INSERT INTO session_message VALUES('msg_22ef2e236001ScDbfX2XIZxRep','ses_dd10d283bffe9fM4AyWyapa3SC','synthetic',36,1796084025904,1796084025904,'{"metadata":{"source":"subagent","childID":"ses_dd10d1decffeoHJP1JGrUZLpU5","agent":"General","state":"completed"},"time":{"created":1796084025904},"text":"<subagent sessionID=\"ses_dd10d1decffeoHJP1JGrUZLpU5\" state=\"completed\" description=\"Reply ready\">\nready\n</subagent>","description":"Reply ready"}');
INSERT INTO session_message VALUES('msg_22ef2e22b003WKH2ih16zupm3A','ses_dd10d283bffe9fM4AyWyapa3SC','synthetic',37,1796084025905,1796084025905,'{"metadata":{"source":"shell","shellID":"sh_22ef2e228002b6q3hfu68y0zVd","jobID":"sh_22ef2e228002b6q3hfu68y0zVd","state":"completed","truncated":false,"exit":0},"time":{"created":1796084025905},"text":"<shell id=\"sh_22ef2e228002b6q3hfu68y0zVd\" state=\"completed\" command=\"sleep 2; echo ok\">\nok\n\n</shell>","description":"sleep 2; echo ok"}');
INSERT INTO session_message VALUES('msg_22ef2e22a0018WSAYegzEyrW6X','ses_dd10d283bffe9fM4AyWyapa3SC','synthetic',38,1796084025905,1796084025905,'{"metadata":{"source":"shell","shellID":"sh_22ef2e2280011ls7rUGDThI6HO","jobID":"sh_22ef2e2280011ls7rUGDThI6HO","state":"completed","truncated":false,"exit":3},"time":{"created":1796084025905},"text":"<shell id=\"sh_22ef2e2280011ls7rUGDThI6HO\" state=\"completed\" command=\"sleep 4; echo built; exit 3\">\nbuilt\n\n\nExited with code 3\n</shell>","description":"sleep 4; echo built; exit 3"}');
INSERT INTO session_message VALUES('msg_22ef34a330015MYgpuWHPng9TM','ses_dd10d283bffe9fM4AyWyapa3SC','assistant',39,1796084025913,1796084028286,'{"time":{"created":1796084025913,"streamed":1796084028275,"completed":1796084028285},"agent":"build","model":{"id":"deepseek-v4.1-flash","providerID":"bai"},"content":[{"type":"text","text":"All steps are done.\n\n**Background command 1** — `sleep 4; echo built; exit 3`\n- Output: `built`\n- Exit code: **3** (non-zero, as instructed)\n\n**Background command 2** — `sleep 2; echo ok`\n- Output: `ok`\n- Exit code: **0**\n\n**Subagent** — replied: **ready**\n\n**Step 4** — foreground `sleep 25` completed with no output.\n\nNote: both background commands were started at the same time as the subagent (steps 1–3 launched in parallel), so the \"in order\" sequence holds for launching, but they ran concurrently rather than strictly one after another. If you wanted strict serialization (command 1 fully finished before command 2 started, etc.), let me know and I can re-run that way."}],"snapshot":{"start":"4b825dc642cb6eb9a060e54bf8d69288fbee4904","end":"4b825dc642cb6eb9a060e54bf8d69288fbee4904","files":[]},"finish":"stop","rawFinish":"stop","cost":0,"tokens":{"input":176,"output":178,"reasoning":0,"cache":{"read":19968,"write":0}}}');
INSERT INTO session_message VALUES('msg_22ef3537f002ISzLBX0LgpgZZj','ses_dd10d283bffe9fM4AyWyapa3SC','idle',44,1796084028287,1796084028287,'{"time":{"created":1796084028287},"outcome":"succeeded"}');
