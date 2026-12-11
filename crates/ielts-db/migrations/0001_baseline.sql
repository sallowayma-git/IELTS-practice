-- Initial database schema and seed data (schema version 8).
-- The runner records the schema version in schema_migrations.

-- ===== tables =====

CREATE TABLE attempt_answers (
  attempt_id TEXT NOT NULL,
  question_id TEXT NOT NULL,
  answer_json TEXT NOT NULL,
  is_correct INTEGER,
  weight REAL NOT NULL DEFAULT 1,
  question_kind TEXT,
  change_count INTEGER NOT NULL DEFAULT 0,
  visit_count INTEGER NOT NULL DEFAULT 0,
  elapsed_ms INTEGER NOT NULL DEFAULT 0,
  marked INTEGER NOT NULL DEFAULT 0 CHECK (marked IN (0, 1)),
  answered_at TEXT,
  PRIMARY KEY (attempt_id, question_id),
  FOREIGN KEY (attempt_id) REFERENCES attempts(id) ON DELETE CASCADE
);

CREATE TABLE attempt_annotations (
  id TEXT PRIMARY KEY NOT NULL,
  attempt_id TEXT,
  asset_id TEXT NOT NULL,
  scope TEXT NOT NULL,
  question_id TEXT,
  kind TEXT NOT NULL,
  anchor_json TEXT NOT NULL,
  note_text TEXT,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  FOREIGN KEY (attempt_id) REFERENCES attempts(id) ON DELETE CASCADE
);

CREATE TABLE reading_suites (
  id TEXT PRIMARY KEY NOT NULL,
  flow_mode TEXT NOT NULL,
  status TEXT NOT NULL,
  current_index INTEGER NOT NULL DEFAULT 0,
  frequency_scope TEXT NOT NULL DEFAULT 'all',
  workflow_json TEXT,
  completed_at TEXT,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);

CREATE TABLE reading_suite_items (
  suite_id TEXT NOT NULL REFERENCES reading_suites(id) ON DELETE CASCADE,
  item_index INTEGER NOT NULL,
  asset_id TEXT NOT NULL REFERENCES practice_assets(id),
  attempt_id TEXT REFERENCES attempts(id) ON DELETE SET NULL,
  status TEXT NOT NULL CHECK (status IN ('pending', 'active', 'submitted')),
  fingerprint TEXT,
  PRIMARY KEY (suite_id, item_index)
);

CREATE TABLE coach_threads (
  id TEXT PRIMARY KEY NOT NULL,
  attempt_id TEXT,
  asset_id TEXT,
  status TEXT NOT NULL,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
, kind TEXT NOT NULL DEFAULT 'chat', last_error_json TEXT, learner_profile_json TEXT
  CHECK (learner_profile_json IS NULL OR json_valid(learner_profile_json)),
  title TEXT, title_source TEXT CHECK(title_source IN ('auto','user')),
  pinned INTEGER NOT NULL DEFAULT 0 CHECK(pinned IN (0,1)), last_message_at TEXT);

CREATE TABLE coach_messages (
  id TEXT PRIMARY KEY NOT NULL,
  thread_id TEXT NOT NULL,
  role TEXT NOT NULL,
  content TEXT NOT NULL,
  structured_payload TEXT,
  status TEXT NOT NULL,
  created_at TEXT NOT NULL, sequence INTEGER NOT NULL DEFAULT 0,
  FOREIGN KEY (thread_id) REFERENCES coach_threads(id) ON DELETE CASCADE
);

CREATE TABLE settings (
  namespace TEXT NOT NULL,
  key TEXT NOT NULL,
  value_json TEXT NOT NULL CHECK (json_valid(value_json)),
  updated_at TEXT NOT NULL,
  PRIMARY KEY (namespace, key)
);

CREATE TABLE writing_drafts (
  attempt_id TEXT PRIMARY KEY NOT NULL,
  content_text TEXT NOT NULL DEFAULT '',
  prompt_snapshot TEXT,
  word_count INTEGER NOT NULL DEFAULT 0,
  idempotency_key TEXT,
  updated_at TEXT NOT NULL,
  FOREIGN KEY (attempt_id) REFERENCES attempts(id) ON DELETE CASCADE
);

CREATE TABLE attempt_idempotency (
  scope TEXT NOT NULL,
  idempotency_key TEXT NOT NULL,
  attempt_id TEXT NOT NULL,
  evaluation_id TEXT,
  response_json TEXT,
  created_at TEXT NOT NULL,
  PRIMARY KEY (scope, idempotency_key),
  FOREIGN KEY (attempt_id) REFERENCES attempts(id) ON DELETE CASCADE
);

CREATE TABLE evaluation_events (
  evaluation_id TEXT NOT NULL,
  sequence INTEGER NOT NULL,
  revision INTEGER NOT NULL,
  event_type TEXT NOT NULL,
  stage TEXT,
  payload_json TEXT NOT NULL,
  created_at TEXT NOT NULL,
  PRIMARY KEY (evaluation_id, sequence),
  FOREIGN KEY (evaluation_id) REFERENCES writing_evaluations(id) ON DELETE CASCADE
);

CREATE TABLE "writing_evaluations" (
  id TEXT PRIMARY KEY NOT NULL,
  attempt_id TEXT NOT NULL,
  status TEXT NOT NULL,
  stage TEXT NOT NULL,
  retry_of TEXT REFERENCES writing_evaluations(id) ON DELETE SET NULL,
  provider_id TEXT,
  model TEXT,
  rubric_version TEXT NOT NULL,
  prompt_version TEXT NOT NULL,
  result_json TEXT,
  degradation_json TEXT,
  error_json TEXT,
  started_at TEXT,
  completed_at TEXT,
  updated_at TEXT NOT NULL,
  FOREIGN KEY (attempt_id) REFERENCES attempts(id) ON DELETE CASCADE
);

CREATE TABLE endless_sessions (
  id TEXT PRIMARY KEY NOT NULL,
  status TEXT NOT NULL,
  pool_policy_json TEXT NOT NULL,
  pool_json TEXT NOT NULL,
  current_asset_id TEXT,
  current_attempt_id TEXT,
  completed_asset_ids_json TEXT NOT NULL DEFAULT '[]',
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);

CREATE TABLE mode_idempotency (
  scope TEXT NOT NULL,
  idempotency_key TEXT NOT NULL,
  entity_id TEXT NOT NULL,
  response_json TEXT,
  created_at TEXT NOT NULL,
  -- The attempt this replay returns; NULL for suite/session-level rows (keyed by entity_id).
  attempt_id TEXT REFERENCES attempts(id) ON DELETE CASCADE,
  PRIMARY KEY (scope, idempotency_key)
);

CREATE TABLE vocabulary_items (
  id TEXT PRIMARY KEY NOT NULL,
  term TEXT NOT NULL,
  normalized_term TEXT NOT NULL,
  definition TEXT,
  phonetic TEXT,
  part_of_speech TEXT,
  example TEXT,
  source_asset_id TEXT,
  source_attempt_id TEXT REFERENCES attempts(id) ON DELETE SET NULL,
  tags_json TEXT,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);

CREATE TABLE dictionary_entries (
  term TEXT PRIMARY KEY NOT NULL,
  normalized_term TEXT NOT NULL,
  definition TEXT NOT NULL,
  phonetic TEXT,
  part_of_speech TEXT,
  example TEXT,
  source_label TEXT,
  license TEXT,
  payload_json TEXT
);

CREATE TABLE writing_topics (
  asset_id TEXT PRIMARY KEY NOT NULL,
  task_type TEXT NOT NULL CHECK (task_type IN ('task1', 'task2')),
  title_json TEXT NOT NULL,
  image_path TEXT,
  is_official INTEGER NOT NULL DEFAULT 0 CHECK (is_official IN (0, 1)),
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  chart_facts TEXT,
  FOREIGN KEY (asset_id) REFERENCES practice_assets(id) ON DELETE CASCADE
);

CREATE TABLE reading_timer_states (
  attempt_id TEXT UNIQUE REFERENCES attempts(id) ON DELETE CASCADE,
  endless_id TEXT UNIQUE REFERENCES endless_sessions(id) ON DELETE CASCADE,
  suite_id TEXT UNIQUE REFERENCES reading_suites(id) ON DELETE CASCADE,
  state_json TEXT NOT NULL CHECK (json_valid(state_json)),
  updated_at TEXT NOT NULL,
  CHECK ((attempt_id IS NOT NULL) + (endless_id IS NOT NULL) + (suite_id IS NOT NULL) = 1)
);

CREATE TABLE agent_runs (
  id TEXT PRIMARY KEY NOT NULL,
  provider_id TEXT NOT NULL,
  model TEXT NOT NULL,
  status TEXT NOT NULL CHECK(status IN (
    'running', 'completed', 'failed', 'limit_exceeded', 'interrupted'
  )),
  rounds INTEGER NOT NULL DEFAULT 0 CHECK(rounds >= 0),
  tool_call_count INTEGER NOT NULL DEFAULT 0 CHECK(tool_call_count >= 0),
  result_json TEXT,
  error_json TEXT,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  completed_at TEXT
);

CREATE TABLE agent_tool_calls (
  run_id TEXT NOT NULL,
  call_id TEXT NOT NULL,
  sequence INTEGER NOT NULL CHECK(sequence > 0),
  round_index INTEGER NOT NULL CHECK(round_index > 0),
  tool_name TEXT NOT NULL,
  status TEXT NOT NULL CHECK(status IN (
    'running', 'succeeded', 'rejected', 'failed', 'interrupted'
  )),
  arguments_json TEXT NOT NULL,
  result_json TEXT,
  error_json TEXT,
  started_at TEXT NOT NULL,
  completed_at TEXT,
  PRIMARY KEY(run_id, sequence),
  FOREIGN KEY(run_id) REFERENCES agent_runs(id) ON DELETE CASCADE
);

CREATE TABLE learner_observations (
  id TEXT PRIMARY KEY NOT NULL,
  user_id TEXT NOT NULL DEFAULT 'local',
  observation_type TEXT NOT NULL,
  namespace TEXT NOT NULL,
  scope_kind TEXT NOT NULL,
  scope_key TEXT NOT NULL,
  polarity TEXT,
  value_num REAL,
  value_text TEXT,
  payload_json TEXT NOT NULL,
  confidence REAL NOT NULL DEFAULT 1.0,
  evidence_strength REAL NOT NULL DEFAULT 1.0,
  observed_at TEXT NOT NULL,
  projector_key TEXT NOT NULL,
  projector_version INTEGER NOT NULL,
  source_fingerprint TEXT NOT NULL,
  created_at TEXT NOT NULL,
  UNIQUE(projector_key, projector_version, source_fingerprint)
);

CREATE TABLE learner_observation_evidence (
  observation_id TEXT NOT NULL,
  event_id TEXT NOT NULL,
  evidence_role TEXT NOT NULL DEFAULT 'support',
  ordinal INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY (observation_id, event_id, evidence_role),
  FOREIGN KEY (observation_id) REFERENCES learner_observations(id) ON DELETE CASCADE,
  FOREIGN KEY (event_id) REFERENCES learning_events(id) ON DELETE CASCADE
);

-- One freshness marker per projection. `source_epoch` is the ledger epoch the
-- projection was built from (M2: the epoch after its own writes; M4: the M2
-- marker's `source_epoch`). A projection is fresh when its marker matches.
CREATE TABLE learning_projection_runs (
  projector_key TEXT PRIMARY KEY NOT NULL,
  projector_version INTEGER NOT NULL,
  source_epoch INTEGER NOT NULL,
  finished_at TEXT NOT NULL
);

CREATE TABLE explicit_user_preferences (
  user_id TEXT NOT NULL DEFAULT 'local',
  preference_key TEXT NOT NULL,
  scope TEXT NOT NULL DEFAULT 'global',
  value_json TEXT NOT NULL CHECK (json_valid(value_json)),
  status TEXT NOT NULL DEFAULT 'active'
    CHECK (status IN ('active','disabled','deleted')),
  source TEXT NOT NULL DEFAULT 'user'
    CHECK (source IN ('user','import','product_default')),
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  PRIMARY KEY (user_id, preference_key, scope)
);

CREATE TABLE memory_items (
  id TEXT PRIMARY KEY NOT NULL CHECK (substr(id, 1, 4) = 'mem-'),
  user_id TEXT NOT NULL DEFAULT 'local',
  namespace TEXT NOT NULL
    CHECK (namespace IN (
      'knowledge','language','strategy','behavior','metacognition','preference','goal'
    )),
  scope TEXT NOT NULL,
  canonical_key TEXT NOT NULL,
  normalized_label TEXT NOT NULL,
  subject_key TEXT,
  content TEXT NOT NULL,
  structured_json TEXT CHECK (structured_json IS NULL OR json_valid(structured_json)),
  status TEXT NOT NULL DEFAULT 'active'
    CHECK (status IN ('active','superseded','archived','deleted')),
  source_class TEXT NOT NULL
    CHECK (source_class IN ('user_explicit','consolidated')),
  confidence REAL NOT NULL DEFAULT 0 CHECK (confidence >= 0 AND confidence <= 1),
  improvement_state TEXT NOT NULL DEFAULT 'baseline'
    CHECK (improvement_state IN ('baseline','improved','regressed')),
  valid_to TEXT,
  first_observed_at TEXT,
  last_observed_at TEXT,
  last_recalled_at TEXT,
  recall_count INTEGER NOT NULL DEFAULT 0 CHECK (recall_count >= 0),
  contradicted_count INTEGER NOT NULL DEFAULT 0 CHECK (contradicted_count >= 0),
  version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
  supersedes_id TEXT,
  created_by TEXT NOT NULL,
  content_hash TEXT NOT NULL,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  FOREIGN KEY (supersedes_id) REFERENCES memory_items(id)
    ON DELETE SET NULL DEFERRABLE INITIALLY DEFERRED
);

CREATE TABLE memory_evidence (
  memory_id TEXT NOT NULL,
  observation_id TEXT NOT NULL CHECK (substr(observation_id, 1, 4) = 'obs-'),
  source_fingerprint TEXT NOT NULL,
  projector_key TEXT NOT NULL,
  projector_version INTEGER NOT NULL CHECK (projector_version >= 1),
  evidence_role TEXT NOT NULL DEFAULT 'support'
    CHECK (evidence_role IN ('support','contradict','improvement')),
  event_ids_json TEXT NOT NULL CHECK (json_valid(event_ids_json)),
  evidence_hash TEXT NOT NULL,
  created_at TEXT NOT NULL,
  PRIMARY KEY (memory_id, observation_id, evidence_role),
  FOREIGN KEY (memory_id) REFERENCES memory_items(id) ON DELETE CASCADE
);

CREATE TABLE memory_mutations (
  id TEXT PRIMARY KEY NOT NULL CHECK (substr(id, 1, 5) = 'mmut-'),
  memory_id TEXT,
  operation TEXT NOT NULL
    CHECK (operation IN (
      'create','promote','reinforce','refine','improve','regress','contradict',
      'supersede','archive','delete'
    )),
  actor_type TEXT NOT NULL
    CHECK (actor_type IN ('user','agent','dream','system','developer')),
  actor_id TEXT,
  run_id TEXT,
  before_json TEXT CHECK (before_json IS NULL OR json_valid(before_json)),
  after_json TEXT CHECK (after_json IS NULL OR json_valid(after_json)),
  reason TEXT NOT NULL,
  created_at TEXT NOT NULL,
  FOREIGN KEY (memory_id) REFERENCES memory_items(id) ON DELETE SET NULL,
  FOREIGN KEY (run_id) REFERENCES dream_runs(id) ON DELETE SET NULL
);

CREATE TABLE skill_catalog (
  skill_key TEXT PRIMARY KEY NOT NULL,
  activity TEXT NOT NULL,
  parent_key TEXT,
  label TEXT NOT NULL,
  description TEXT NOT NULL,
  taxonomy_version INTEGER NOT NULL,
  mapping_source TEXT NOT NULL
    CHECK (mapping_source IN ('builtin','content_pack','manual','model_proposed')),
  active INTEGER NOT NULL DEFAULT 1 CHECK (active IN (0, 1)),
  created_at TEXT NOT NULL DEFAULT '2026-08-12T00:00:00Z',
  updated_at TEXT NOT NULL DEFAULT '2026-08-12T00:00:00Z',
  CHECK (active = 0 OR mapping_source <> 'model_proposed'),
  FOREIGN KEY (parent_key) REFERENCES skill_catalog(skill_key)
);

CREATE TABLE question_skill_map (
  asset_id TEXT NOT NULL,
  question_id TEXT NOT NULL,
  skill_key TEXT NOT NULL,
  weight REAL NOT NULL CHECK (weight >= 0 AND weight <= 1),
  mapping_source TEXT NOT NULL
    CHECK (mapping_source IN ('builtin','content_pack','manual','model_proposed')),
  mapping_version INTEGER NOT NULL,
  active INTEGER NOT NULL DEFAULT 1 CHECK (active IN (0, 1)),
  created_at TEXT NOT NULL DEFAULT '2026-08-12T00:00:00Z',
  updated_at TEXT NOT NULL DEFAULT '2026-08-12T00:00:00Z',
  PRIMARY KEY (asset_id, question_id, skill_key),
  CHECK (active = 0 OR mapping_source <> 'model_proposed'),
  FOREIGN KEY (skill_key) REFERENCES skill_catalog(skill_key)
);

CREATE TABLE learner_skill_observations (
  id TEXT PRIMARY KEY NOT NULL,
  user_id TEXT NOT NULL DEFAULT 'local',
  event_id TEXT NOT NULL,
  skill_key TEXT NOT NULL,
  outcome REAL NOT NULL CHECK (outcome >= 0 AND outcome <= 1),
  mapping_weight REAL NOT NULL CHECK (mapping_weight >= 0 AND mapping_weight <= 1),
  evidence_weight REAL NOT NULL CHECK (evidence_weight >= 0 AND evidence_weight <= 1),
  novelty_weight REAL NOT NULL CHECK (novelty_weight >= 0 AND novelty_weight <= 1),
  familiarity_weight REAL NOT NULL CHECK (familiarity_weight >= 0 AND familiarity_weight <= 1),
  time_weight REAL NOT NULL CHECK (time_weight >= 0 AND time_weight <= 1),
  error_type TEXT,
  context_json TEXT NOT NULL,
  observed_at TEXT NOT NULL,
  UNIQUE(event_id, skill_key),
  FOREIGN KEY (event_id) REFERENCES learning_events(id) ON DELETE CASCADE,
  FOREIGN KEY (skill_key) REFERENCES skill_catalog(skill_key)
);

CREATE TABLE learner_skill_state (
  user_id TEXT NOT NULL DEFAULT 'local',
  skill_key TEXT NOT NULL,
  alpha REAL NOT NULL DEFAULT 1 CHECK (alpha >= 1),
  beta REAL NOT NULL DEFAULT 1 CHECK (beta >= 1),
  mastery_mean REAL NOT NULL DEFAULT 0.5 CHECK (mastery_mean >= 0 AND mastery_mean <= 1),
  uncertainty REAL NOT NULL DEFAULT 1 CHECK (uncertainty >= 0 AND uncertainty <= 1),
  evidence_count INTEGER NOT NULL DEFAULT 0 CHECK (evidence_count >= 0),
  distinct_asset_count INTEGER NOT NULL DEFAULT 0 CHECK (distinct_asset_count >= 0),
  recent_error_rate REAL CHECK (recent_error_rate IS NULL OR (recent_error_rate >= 0 AND recent_error_rate <= 1)),
  stability_days REAL CHECK (stability_days IS NULL OR stability_days >= 0),
  last_practiced_at TEXT,
  next_review_at TEXT,
  model_version TEXT NOT NULL,
  explanation_json TEXT NOT NULL,
  PRIMARY KEY (user_id, skill_key),
  FOREIGN KEY (skill_key) REFERENCES skill_catalog(skill_key)
);

CREATE TABLE agent_context_snapshots (
  id TEXT PRIMARY KEY NOT NULL,
  run_id TEXT,
  planner_version TEXT NOT NULL,
  scope TEXT NOT NULL,
  query_plan_json TEXT NOT NULL CHECK (json_valid(query_plan_json)),
  token_budget INTEGER NOT NULL CHECK (token_budget >= 0),
  used_tokens INTEGER NOT NULL CHECK (used_tokens >= 0),
  rendered_context TEXT NOT NULL,
  content_hash TEXT NOT NULL,
  created_at TEXT NOT NULL,
  FOREIGN KEY (run_id) REFERENCES agent_runs(id) ON DELETE SET NULL
);

CREATE TABLE llm_invocations (
  id TEXT PRIMARY KEY NOT NULL,
  run_id TEXT,
  kind TEXT NOT NULL CHECK (kind IN ('completion','embedding')),
  provider TEXT,
  model TEXT,
  request_hash TEXT NOT NULL,
  response_hash TEXT,
  usage_json TEXT CHECK (usage_json IS NULL OR json_valid(usage_json)),
  latency_ms INTEGER CHECK (latency_ms IS NULL OR latency_ms >= 0),
  provider_request_id TEXT,
  error_json TEXT CHECK (error_json IS NULL OR json_valid(error_json)),
  created_at TEXT NOT NULL,
  FOREIGN KEY (run_id) REFERENCES agent_runs(id) ON DELETE SET NULL
);

CREATE TABLE coach_feedback (
  id TEXT PRIMARY KEY NOT NULL,
  user_id TEXT NOT NULL,
  coach_message_id TEXT NOT NULL,
  feedback_kind TEXT NOT NULL CHECK (feedback_kind IN (
    'thumbs_up',
    'thumbs_down',
    'too_long',
    'too_short',
    'too_abstract',
    'need_example',
    'need_step_by_step',
    'incorrect',
    'not_relevant',
    'reask_same_question',
    'style_correction'
  )),
  payload_json TEXT CHECK (payload_json IS NULL OR json_valid(payload_json)),
  created_at TEXT NOT NULL,
  FOREIGN KEY (coach_message_id) REFERENCES coach_messages(id) ON DELETE CASCADE
);

CREATE TABLE coach_reask_links (
  parent_assistant_message_id TEXT NOT NULL,
  new_user_message_id TEXT NOT NULL,
  feedback_kind TEXT NOT NULL CHECK (feedback_kind = 'reask_same_question'),
  created_at TEXT NOT NULL,
  PRIMARY KEY (parent_assistant_message_id, new_user_message_id),
  FOREIGN KEY (parent_assistant_message_id) REFERENCES coach_messages(id) ON DELETE CASCADE,
  FOREIGN KEY (new_user_message_id) REFERENCES coach_messages(id) ON DELETE CASCADE
);

CREATE TABLE coach_strategy_assignments_v0 (
  id TEXT PRIMARY KEY NOT NULL,
  user_id TEXT NOT NULL,
  coach_message_id TEXT NOT NULL,
  strategy_id TEXT NOT NULL CHECK (strategy_id IN (
    'evidence_first_v1',
    'example_first_v1',
    'step_by_step_v1',
    'contrastive_v1',
    'socratic_prompt_v1',
    'concise_direct_v1'
  )),
  skills_addressed_json TEXT NOT NULL CHECK (json_valid(skills_addressed_json)),
  memory_ids_used_json TEXT NOT NULL CHECK (json_valid(memory_ids_used_json)),
  context_snapshot_id TEXT,
  followup_type TEXT NOT NULL CHECK (followup_type IN (
    'explain',
    'example',
    'step_by_step',
    'contrast',
    'socratic_prompt',
    'concise_direct',
    'none'
  )),
  created_at TEXT NOT NULL,
  FOREIGN KEY (coach_message_id) REFERENCES coach_messages(id) ON DELETE CASCADE,
  FOREIGN KEY (context_snapshot_id) REFERENCES agent_context_snapshots(id) ON DELETE SET NULL
);

CREATE TABLE background_jobs (
  id TEXT PRIMARY KEY NOT NULL,
  job_kind TEXT NOT NULL CHECK (job_kind IN (
    'daily_journal'
  )),
  user_id TEXT NOT NULL DEFAULT 'local',
  status TEXT NOT NULL DEFAULT 'queued'
    CHECK (status IN ('queued','running','completed','failed','interrupted')),
  priority INTEGER NOT NULL DEFAULT 0 CHECK (priority >= 0),
  scheduled_at TEXT NOT NULL,
  locked_at TEXT,
  locked_by TEXT,
  heartbeat_at TEXT,
  attempts INTEGER NOT NULL DEFAULT 0 CHECK (attempts >= 0),
  max_attempts INTEGER NOT NULL DEFAULT 3 CHECK (max_attempts >= 1),
  dedupe_key TEXT,
  last_error TEXT,
  checkpoint_json TEXT CHECK (checkpoint_json IS NULL OR json_valid(checkpoint_json)),
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);

CREATE TABLE daily_journals (
  id TEXT PRIMARY KEY NOT NULL,
  user_id TEXT NOT NULL DEFAULT 'local',
  journal_date TEXT NOT NULL,
  version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
  status TEXT NOT NULL DEFAULT 'draft'
    CHECK (status IN ('draft','published','superseded')),
  facts_json TEXT NOT NULL CHECK (json_valid(facts_json)),
  source_hash TEXT NOT NULL,
  rendered_markdown TEXT,
  superseded_by TEXT,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  UNIQUE(user_id, journal_date, version),
  FOREIGN KEY (superseded_by) REFERENCES daily_journals(id)
    ON DELETE SET NULL DEFERRABLE INITIALLY DEFERRED
);

CREATE TABLE dream_runs (
  id TEXT PRIMARY KEY NOT NULL,
  user_id TEXT NOT NULL DEFAULT 'local',
  journal_id TEXT NOT NULL,
  status TEXT NOT NULL DEFAULT 'queued'
    CHECK (status IN ('queued','running','completed','failed')),
  input_hash TEXT,
  output_hash TEXT,
  started_at TEXT,
  finished_at TEXT,
  error_json TEXT CHECK (error_json IS NULL OR json_valid(error_json)),
  attempts INTEGER NOT NULL DEFAULT 0 CHECK (attempts >= 0),
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  FOREIGN KEY (journal_id) REFERENCES daily_journals(id) ON DELETE CASCADE
);

CREATE TABLE memory_relations (
  id TEXT PRIMARY KEY NOT NULL CHECK (substr(id, 1, 5) = 'mrel-'),
  source_memory_id TEXT NOT NULL,
  target_memory_id TEXT NOT NULL,
  relation_kind TEXT NOT NULL
    CHECK (relation_kind IN ('supports_consolidation')),
  created_at TEXT NOT NULL,
  UNIQUE(source_memory_id, target_memory_id, relation_kind),
  FOREIGN KEY (source_memory_id) REFERENCES memory_items(id)
    ON DELETE RESTRICT DEFERRABLE INITIALLY DEFERRED,
  FOREIGN KEY (target_memory_id) REFERENCES memory_items(id)
    ON DELETE RESTRICT DEFERRABLE INITIALLY DEFERRED
);

CREATE TABLE memory_feedback (
  id TEXT PRIMARY KEY NOT NULL CHECK (substr(id, 1, 4) = 'mfb-'),
  memory_id TEXT NOT NULL,
  feedback_kind TEXT NOT NULL
    CHECK (feedback_kind IN ('accurate','inaccurate','outdated','not_about_me')),
  user_id TEXT NOT NULL DEFAULT 'local',
  payload_json TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(payload_json)),
  created_at TEXT NOT NULL,
  FOREIGN KEY (memory_id) REFERENCES memory_items(id)
    ON DELETE RESTRICT DEFERRABLE INITIALLY DEFERRED
);

CREATE TABLE agent_threads (
  id TEXT PRIMARY KEY NOT NULL,
  user_id TEXT NOT NULL,
  thread_kind TEXT NOT NULL CHECK (thread_kind IN (
    'workspace',
    'study_plan',
    'coach_review',
    'attempt_review'
  )),
  title TEXT NOT NULL,
  summary TEXT,
  sequence INTEGER NOT NULL DEFAULT 0 CHECK (sequence >= 0),
  last_message_at TEXT,
  status TEXT NOT NULL CHECK (status IN ('active', 'archived'))
    DEFAULT 'active',
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);

CREATE TABLE agent_messages (
  id TEXT PRIMARY KEY NOT NULL,
  thread_id TEXT NOT NULL,
  role TEXT NOT NULL CHECK (role IN ('user', 'assistant', 'tool', 'system')),
  sequence INTEGER NOT NULL CHECK (sequence > 0),
  content TEXT NOT NULL,
  payload_json TEXT CHECK (payload_json IS NULL OR json_valid(payload_json)),
  created_at TEXT NOT NULL,
  UNIQUE(thread_id, sequence),
  FOREIGN KEY (thread_id)
    REFERENCES agent_threads(id) ON DELETE CASCADE
);

CREATE TABLE agent_checkpoints (
  id TEXT PRIMARY KEY NOT NULL,
  thread_id TEXT NOT NULL,
  run_id TEXT,
  stage TEXT NOT NULL CHECK (stage IN (
    'context_built',
    'model_response',
    'tool_before',
    'tool_after',
    'waiting_approval',
    'final'
  )),
  payload_json TEXT CHECK (payload_json IS NULL OR json_valid(payload_json)),
  created_at TEXT NOT NULL,
  FOREIGN KEY (thread_id)
    REFERENCES agent_threads(id) ON DELETE CASCADE
);

CREATE TABLE study_plans (
  id TEXT PRIMARY KEY NOT NULL,
  user_id TEXT NOT NULL,
  goal TEXT NOT NULL,
  available_minutes INTEGER NOT NULL CHECK (available_minutes >= 0),
  target_date TEXT,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);

CREATE TABLE study_plan_items (
  id TEXT PRIMARY KEY NOT NULL,
  plan_id TEXT NOT NULL,
  skill_probe TEXT NOT NULL,
  why_text TEXT NOT NULL,
  estimated_minutes INTEGER NOT NULL CHECK (estimated_minutes >= 0),
  done INTEGER NOT NULL CHECK (done IN (0, 1)) DEFAULT 0,
  created_at TEXT NOT NULL,
  FOREIGN KEY (plan_id)
    REFERENCES study_plans(id) ON DELETE CASCADE
);

CREATE TABLE agent_action_approvals (
  id TEXT PRIMARY KEY NOT NULL,
  thread_id TEXT,
  action_kind TEXT NOT NULL CHECK (action_kind IN (
    'create_study_plan_draft',
    'mark_plan_item_done',
    'archive_memory_with_user_confirmation',
    'set_explicit_preference',
    'bulk_archive',
    'reset_derived_memory',
    'change_personalization_settings',
    'modify_long_term_plan'
  )),
  payload_json TEXT NOT NULL CHECK (json_valid(payload_json)),
  status TEXT NOT NULL CHECK (status IN ('pending', 'approved', 'rejected'))
    DEFAULT 'pending',
  approved_by TEXT,
  created_at TEXT NOT NULL,
  decided_at TEXT,
  FOREIGN KEY (thread_id)
    REFERENCES agent_threads(id) ON DELETE CASCADE
);

CREATE TABLE "learning_events" (
  id TEXT PRIMARY KEY NOT NULL,
  user_id TEXT NOT NULL DEFAULT 'local',
  event_type TEXT NOT NULL,
  source_kind TEXT NOT NULL,
  source_id TEXT,
  idempotency_key TEXT NOT NULL UNIQUE,
  activity TEXT,
  asset_id TEXT,
  attempt_id TEXT,
  question_id TEXT,
  skill_key TEXT,
  occurred_at TEXT NOT NULL,
  payload_json TEXT NOT NULL,
  schema_version INTEGER NOT NULL DEFAULT 1,
  consolidation_state TEXT NOT NULL DEFAULT 'pending'
    CHECK (consolidation_state IN ('pending','processed','ignored','quarantined')),
  sensitivity TEXT NOT NULL DEFAULT 'normal'
    CHECK (sensitivity IN ('normal','private','restricted')),
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  FOREIGN KEY (attempt_id) REFERENCES attempts(id) ON DELETE RESTRICT
);

CREATE TABLE weekly_digests (
  run_id TEXT PRIMARY KEY NOT NULL,
  digest_json TEXT NOT NULL CHECK (json_valid(digest_json)),
  updated_at TEXT NOT NULL,
  FOREIGN KEY (run_id) REFERENCES dream_runs(id) ON DELETE RESTRICT
);

CREATE TABLE delete_gate (
  singleton INTEGER PRIMARY KEY NOT NULL CHECK (singleton = 1),
  open INTEGER NOT NULL DEFAULT 0 CHECK (open IN (0, 1))
);

CREATE TABLE soul_revisions (
  id TEXT PRIMARY KEY NOT NULL,
  user_id TEXT NOT NULL,
  preference_key TEXT NOT NULL CHECK(preference_key LIKE 'soul.%'),
  before_json TEXT NOT NULL CHECK(json_valid(before_json)),
  after_json TEXT NOT NULL CHECK(json_valid(after_json)),
  actor TEXT NOT NULL CHECK(actor IN ('model','user','undo')),
  evidence_ids_json TEXT NOT NULL CHECK(json_valid(evidence_ids_json)),
  reason TEXT NOT NULL,
  run_id TEXT REFERENCES dream_runs(id),
  reverts_id TEXT REFERENCES soul_revisions(id) DEFERRABLE INITIALLY DEFERRED,
  created_at TEXT NOT NULL
);

CREATE TABLE "vocabulary_review_state" (
  item_id TEXT NOT NULL,
  list_id TEXT NOT NULL DEFAULT '' CHECK (length(list_id) <= 512),
  ease_factor REAL,
  interval_days REAL NOT NULL DEFAULT 1,
  repetitions INTEGER NOT NULL DEFAULT 0,
  intra_cycles INTEGER NOT NULL DEFAULT 0,
  correct_count INTEGER NOT NULL DEFAULT 0,
  lapses INTEGER NOT NULL DEFAULT 0,
  due_at TEXT,
  last_reviewed_at TEXT,
  legacy_box INTEGER,
  PRIMARY KEY (item_id, list_id),
  FOREIGN KEY (item_id) REFERENCES vocabulary_items(id) ON DELETE CASCADE
);

-- Imported source details of one word inside one study list (frequency, source
-- exam, spelling input...). Written by progress restore, read by the vocabulary UI.
CREATE TABLE vocabulary_list_metadata (
  list_id TEXT NOT NULL CHECK (length(list_id) BETWEEN 1 AND 512),
  item_id TEXT NOT NULL,
  metadata_json TEXT NOT NULL CHECK (json_valid(metadata_json)),
  updated_at TEXT NOT NULL,
  PRIMARY KEY (list_id, item_id),
  FOREIGN KEY (item_id) REFERENCES vocabulary_items(id) ON DELETE CASCADE
);

CREATE TRIGGER trg_delete_gate_vocabulary_list_metadata
BEFORE DELETE ON vocabulary_list_metadata
WHEN COALESCE((SELECT open FROM delete_gate WHERE singleton = 1), 0) = 0
BEGIN
  SELECT RAISE(ABORT, 'delete_gate: vocabulary_list_metadata may only be deleted through an explicit user path');
END;

-- Idempotency receipts of list review requests: a replayed request id returns
-- the stored result instead of scheduling the word twice.
CREATE TABLE vocabulary_review_receipts (
  request_id TEXT PRIMARY KEY NOT NULL,
  item_id TEXT NOT NULL,
  signature_json TEXT NOT NULL CHECK (json_valid(signature_json)),
  review_json TEXT NOT NULL CHECK (json_valid(review_json)),
  created_at TEXT NOT NULL,
  FOREIGN KEY (item_id) REFERENCES vocabulary_items(id) ON DELETE CASCADE
);

CREATE TABLE "practice_assets" (
  id TEXT PRIMARY KEY NOT NULL,
  activity TEXT NOT NULL CHECK (activity IN ('reading','writing','listening','vocabulary')),
  source_kind TEXT NOT NULL CHECK (source_kind IN ('builtin', 'imported', 'freeform')),
  source_key TEXT,
  title TEXT NOT NULL,
  category TEXT,
  difficulty TEXT,
  frequency TEXT,
  content_ref TEXT,
  schema_version INTEGER NOT NULL,
  fingerprint TEXT NOT NULL,
  pdf_only INTEGER NOT NULL DEFAULT 0 CHECK (pdf_only IN (0, 1)),
  metadata_json TEXT,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  question_kinds_json TEXT CHECK(question_kinds_json IS NULL OR json_valid(question_kinds_json))
);

CREATE TABLE "attempts" (
  id TEXT PRIMARY KEY NOT NULL,
  activity TEXT NOT NULL CHECK (activity IN ('reading','writing','listening','vocabulary')),
  asset_id TEXT,
  mode TEXT NOT NULL,
  suite_id TEXT,
  status TEXT NOT NULL,
  started_at TEXT NOT NULL,
  submitted_at TEXT,
  completed_at TEXT,
  duration_ms INTEGER NOT NULL DEFAULT 0,
  score_value REAL,
  score_scale TEXT,
  correct_count REAL,
  question_count INTEGER,
  title_snapshot TEXT,
  prompt_snapshot TEXT,
  content_text TEXT,
  schema_version INTEGER NOT NULL,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  task_type TEXT CHECK (task_type IN ('task1', 'task2')),
  submitted_asset_fingerprint TEXT,
  chart_facts_snapshot TEXT,
  chart_image_snapshot TEXT,
  FOREIGN KEY (asset_id) REFERENCES practice_assets(id) ON DELETE SET NULL
);

CREATE TABLE vocabulary_books (
    id TEXT PRIMARY KEY NOT NULL,
    provider TEXT NOT NULL,
    owner_key TEXT NOT NULL,
    source_id TEXT NOT NULL,
    title TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    UNIQUE(provider, owner_key, source_id)
);

CREATE TABLE vocabulary_book_units (
    id TEXT PRIMARY KEY NOT NULL,
    book_id TEXT NOT NULL REFERENCES vocabulary_books(id) ON DELETE CASCADE,
    source_id TEXT NOT NULL,
    title TEXT NOT NULL,
    position INTEGER NOT NULL CHECK(position >= 0),
    UNIQUE(book_id, source_id)
);

CREATE TABLE vocabulary_book_entries (
    unit_id TEXT NOT NULL REFERENCES vocabulary_book_units(id) ON DELETE CASCADE,
    source_id TEXT NOT NULL,
    item_id TEXT NOT NULL REFERENCES vocabulary_items(id) ON DELETE CASCADE,
    position INTEGER NOT NULL CHECK(position >= 0),
    PRIMARY KEY(unit_id, source_id)
);

CREATE TABLE remote_reading_suites (
    id TEXT PRIMARY KEY NOT NULL,
    owner TEXT NOT NULL,
    request_id TEXT NOT NULL,
    restarted_from TEXT,
    created_at TEXT NOT NULL,
    completed_at TEXT,
    UNIQUE (owner, request_id)
);

CREATE TABLE remote_reading_suite_snapshots (
    id TEXT PRIMARY KEY NOT NULL,
    asset_id TEXT NOT NULL,
    fingerprint TEXT NOT NULL,
    asset_json TEXT CHECK (asset_json IS NULL OR json_type(asset_json) IS 'object'),
    payload_json TEXT NOT NULL CHECK (json_type(payload_json) IS 'object')
);

CREATE TABLE remote_reading_suite_parts (
    suite_id TEXT NOT NULL REFERENCES remote_reading_suites(id) ON DELETE CASCADE,
    part INTEGER NOT NULL CHECK (part BETWEEN 1 AND 3),
    provider TEXT NOT NULL CHECK (provider IN ('local', 'jiufen')),
    unit_id TEXT NOT NULL,
    title TEXT NOT NULL,
    submission_id TEXT NOT NULL UNIQUE,
    snapshot_id TEXT REFERENCES remote_reading_suite_snapshots(id),
    answers_json TEXT NOT NULL DEFAULT '{}' CHECK (json_type(answers_json) IS 'object'),
    duration_ms INTEGER NOT NULL DEFAULT 0 CHECK (duration_ms >= 0),
    load_error TEXT,
    submitting INTEGER NOT NULL DEFAULT 0 CHECK (submitting IN (0, 1)),
    receipt_id TEXT,
    correct_count INTEGER,
    total_count INTEGER,
    review_json TEXT CHECK (review_json IS NULL OR json_type(review_json) IS 'object'),
    PRIMARY KEY (suite_id, part),
    UNIQUE (suite_id, provider, unit_id),
    CHECK (submitting = 0 OR snapshot_id IS NOT NULL),
    CHECK (
        (review_json IS NULL AND correct_count IS NULL AND total_count IS NULL AND receipt_id IS NULL)
        OR
        (review_json IS NOT NULL AND snapshot_id IS NOT NULL AND submitting = 0
         AND correct_count IS NOT NULL AND total_count IS NOT NULL
         AND correct_count BETWEEN 0 AND total_count AND total_count > 0
         AND ((provider = 'jiufen' AND receipt_id IS NOT NULL)
              OR (provider = 'local' AND receipt_id IS NULL)))
    )
);

CREATE TABLE learning_ledger_epoch (
  singleton INTEGER PRIMARY KEY NOT NULL CHECK (singleton = 1),
  epoch INTEGER NOT NULL
);

-- Whole-set profiles of learner guidance appended to built-in prompts.
CREATE TABLE prompt_profiles (
  id TEXT PRIMARY KEY NOT NULL,
  name TEXT,
  is_active INTEGER NOT NULL DEFAULT 0 CHECK (is_active IN (0, 1)),
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);

CREATE TABLE prompt_profile_items (
  profile_id TEXT NOT NULL REFERENCES prompt_profiles(id) ON DELETE CASCADE,
  point_id TEXT NOT NULL,
  body TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  PRIMARY KEY (profile_id, point_id)
);

-- One row per vocabulary answer, including retest answers that do not schedule
-- the word. `id` is the client request UUID, so a replayed request is idempotent.
-- list_id '' is the global scope, as in vocabulary_review_state.
CREATE TABLE vocabulary_answer_log (
  id TEXT PRIMARY KEY NOT NULL,
  item_id TEXT NOT NULL,
  list_id TEXT NOT NULL DEFAULT '' CHECK (length(list_id) <= 512),
  session_id TEXT,
  answered_at TEXT NOT NULL,
  recognition INTEGER NOT NULL CHECK (recognition BETWEEN 0 AND 3),
  grade INTEGER NOT NULL CHECK (grade BETWEEN 0 AND 3),
  spelling_answer TEXT,
  spelling_misses INTEGER NOT NULL DEFAULT 0,
  skipped INTEGER NOT NULL DEFAULT 0 CHECK (skipped IN (0, 1)),
  cycle_type TEXT CHECK (cycle_type IS NULL OR cycle_type IN ('normal', 'easy_verification')),
  intra_cycles INTEGER NOT NULL DEFAULT 0,
  final INTEGER NOT NULL DEFAULT 0 CHECK (final IN (0, 1)),
  answer_mode TEXT NOT NULL DEFAULT 'review' CHECK (answer_mode IN ('review', 'dictation')),
  -- dictation rows only; NULL for review rows.
  practice_mode TEXT CHECK (practice_mode IS NULL OR practice_mode IN ('dictation', 'recall', 'listen_choice', 'word_choice')),
  FOREIGN KEY (item_id) REFERENCES vocabulary_items(id) ON DELETE CASCADE
);

-- Words the learner marked as known; they leave the dictation mistake book.
CREATE TABLE vocabulary_dictation_known (
  item_id TEXT PRIMARY KEY NOT NULL REFERENCES vocabulary_items(id) ON DELETE CASCADE,
  marked_at TEXT NOT NULL
);

-- Deleted from the dictation mistake book: misses at or before dismissed_at no
-- longer count; a later miss reopens the word.
CREATE TABLE vocabulary_dictation_dismissals (
  item_id TEXT PRIMARY KEY NOT NULL REFERENCES vocabulary_items(id) ON DELETE CASCADE,
  dismissed_at TEXT NOT NULL
);

CREATE TABLE writing_feedback_entries (
  id TEXT PRIMARY KEY NOT NULL,
  attempt_id TEXT NOT NULL REFERENCES attempts(id) ON DELETE CASCADE,
  kind TEXT NOT NULL CHECK (kind IN ('note', 'revision')),
  body TEXT NOT NULL CHECK (length(CAST(body AS BLOB)) BETWEEN 1 AND 65536),
  anchor_start INTEGER,
  anchor_end INTEGER,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  revision INTEGER NOT NULL DEFAULT 1 CHECK (typeof(revision) = 'integer' AND revision BETWEEN 1 AND 4294967295),
  CHECK (
    (anchor_start IS NULL AND anchor_end IS NULL) OR
    (anchor_start IS NOT NULL AND anchor_end IS NOT NULL AND
     kind = 'note' AND anchor_start >= 0 AND anchor_start < anchor_end AND anchor_end <= 4294967295)
  )
);

-- A writing simulation owns one clock and two ordinary writing attempts.
-- Keep original topic ids and categories even when the catalog is changed.
CREATE TABLE writing_simulations (
  id TEXT PRIMARY KEY NOT NULL,
  start_request_id TEXT NOT NULL UNIQUE,
  task1_attempt_id TEXT UNIQUE REFERENCES attempts(id) ON DELETE SET NULL,
  task2_attempt_id TEXT UNIQUE REFERENCES attempts(id) ON DELETE SET NULL,
  task1_topic_id TEXT NOT NULL,
  task2_topic_id TEXT NOT NULL,
  task1_topic_category TEXT NOT NULL,
  task2_topic_category TEXT NOT NULL,
  task1_revision INTEGER NOT NULL DEFAULT 0 CHECK (task1_revision >= 0),
  task2_revision INTEGER NOT NULL DEFAULT 0 CHECK (task2_revision >= 0),
  started_at TEXT NOT NULL,
  deadline_at TEXT NOT NULL CHECK (deadline_at > started_at),
  submitted_at TEXT,
  submitted_by TEXT,
  CHECK (task1_attempt_id IS NULL OR task2_attempt_id IS NULL OR task1_attempt_id <> task2_attempt_id),
  CHECK ((submitted_at IS NULL AND submitted_by IS NULL) OR (
    submitted_at IS NOT NULL AND submitted_by IS NOT NULL AND (
      (submitted_by = 'manual' AND submitted_at >= started_at AND submitted_at < deadline_at)
      OR (submitted_by = 'timeout' AND submitted_at = deadline_at)
    )
  ))
);

-- ===== indexes =====

CREATE INDEX idx_annotations_asset ON attempt_annotations(asset_id);
CREATE INDEX idx_coach_messages_thread_created
  ON coach_messages(thread_id, created_at);
CREATE INDEX idx_writing_evaluations_attempt_updated
  ON writing_evaluations(attempt_id, updated_at DESC);
CREATE INDEX idx_endless_sessions_status
  ON endless_sessions(status, updated_at DESC);
CREATE INDEX idx_vocab_normalized
  ON vocabulary_items(normalized_term);
CREATE INDEX idx_vocab_updated
  ON vocabulary_items(updated_at DESC);
CREATE INDEX idx_dictionary_normalized
  ON dictionary_entries(normalized_term);
CREATE INDEX idx_coach_messages_thread_seq
  ON coach_messages(thread_id, sequence);
CREATE INDEX idx_writing_topics_task_type
  ON writing_topics(task_type, updated_at DESC);
CREATE INDEX idx_reading_suite_items_attempt ON reading_suite_items(attempt_id);

CREATE INDEX idx_reading_timer_states_updated
  ON reading_timer_states(updated_at DESC);
CREATE INDEX idx_agent_runs_status_updated
  ON agent_runs(status, updated_at DESC);
CREATE INDEX idx_agent_tool_calls_run_call_id
  ON agent_tool_calls(run_id, call_id);
CREATE INDEX idx_learner_observations_scope
  ON learner_observations(user_id, namespace, scope_kind, scope_key, observed_at);
CREATE INDEX idx_learner_observations_type_time
  ON learner_observations(observation_type, observed_at);
CREATE INDEX idx_learner_observation_evidence_event
  ON learner_observation_evidence(event_id);
CREATE INDEX idx_memory_active_scope
  ON memory_items(user_id, scope, status);
CREATE INDEX idx_memory_subject
  ON memory_items(subject_key, status);
CREATE INDEX idx_memory_canonical
  ON memory_items(canonical_key, status);
CREATE INDEX idx_memory_recency
  ON memory_items(last_observed_at DESC);
CREATE UNIQUE INDEX uq_memory_active_canonical
  ON memory_items(user_id, scope, canonical_key)
  WHERE status = 'active';
CREATE INDEX idx_memory_mutations_memory
  ON memory_mutations(memory_id, created_at);
CREATE INDEX idx_skill_catalog_activity
  ON skill_catalog(activity, active, taxonomy_version);
CREATE INDEX idx_question_skill_map_lookup
  ON question_skill_map(asset_id, question_id, active, mapping_version);
CREATE INDEX idx_learner_skill_observations_skill_time
  ON learner_skill_observations(user_id, skill_key, observed_at, id);
CREATE INDEX idx_agent_context_snapshots_run
  ON agent_context_snapshots(run_id, created_at);
CREATE INDEX idx_llm_invocations_run
  ON llm_invocations(run_id, created_at);
CREATE UNIQUE INDEX ux_coach_feedback_message_kind
  ON coach_feedback(coach_message_id, feedback_kind);
CREATE INDEX idx_coach_feedback_user
  ON coach_feedback(user_id, created_at);
CREATE INDEX idx_coach_reask_links_parent
  ON coach_reask_links(parent_assistant_message_id);
CREATE UNIQUE INDEX ux_coach_strategy_assignment_message
  ON coach_strategy_assignments_v0(coach_message_id);
CREATE INDEX idx_coach_strategy_assignments_user
  ON coach_strategy_assignments_v0(user_id, created_at);
CREATE INDEX idx_coach_strategy_assignments_strategy
  ON coach_strategy_assignments_v0(strategy_id, created_at);
CREATE INDEX idx_background_jobs_claim
  ON background_jobs(status, scheduled_at, priority DESC);
CREATE INDEX idx_background_jobs_lease
  ON background_jobs(status, heartbeat_at);
CREATE UNIQUE INDEX ux_background_jobs_dedupe_queued
  ON background_jobs(job_kind, user_id, dedupe_key)
  WHERE status = 'queued' AND dedupe_key IS NOT NULL;
CREATE INDEX idx_dream_runs_journal
  ON dream_runs(journal_id);
CREATE INDEX idx_dream_runs_status
  ON dream_runs(user_id, status);
CREATE INDEX idx_memory_relations_source
  ON memory_relations(source_memory_id, relation_kind);
CREATE INDEX idx_memory_relations_target
  ON memory_relations(target_memory_id, relation_kind);
CREATE INDEX idx_memory_feedback_memory
  ON memory_feedback(memory_id, feedback_kind, created_at);
CREATE INDEX idx_memory_feedback_user
  ON memory_feedback(user_id, created_at);
CREATE INDEX idx_agent_threads_user_status
  ON agent_threads(user_id, status, last_message_at DESC);
CREATE INDEX idx_agent_checkpoints_thread_created
  ON agent_checkpoints(thread_id, created_at DESC);
CREATE INDEX idx_study_plans_user_created
  ON study_plans(user_id, created_at DESC);
CREATE INDEX idx_study_plan_items_plan
  ON study_plan_items(plan_id, created_at);
CREATE INDEX idx_agent_action_approvals_status_created
  ON agent_action_approvals(status, created_at DESC);
CREATE INDEX idx_learning_events_time
  ON learning_events(occurred_at, id);
CREATE INDEX idx_learning_events_attempt
  ON learning_events(attempt_id, occurred_at);
CREATE INDEX idx_learning_events_asset
  ON learning_events(asset_id, occurred_at);
CREATE INDEX idx_learning_events_skill
  ON learning_events(skill_key, occurred_at);
CREATE INDEX idx_learning_events_type_time
  ON learning_events(event_type, occurred_at);
CREATE INDEX soul_revisions_user_time ON soul_revisions(user_id, created_at);
CREATE INDEX idx_practice_assets_activity_category
  ON practice_assets(activity, category);
CREATE INDEX idx_practice_assets_source_key
  ON practice_assets(source_key);
CREATE INDEX idx_attempts_activity_submitted
  ON attempts(activity, submitted_at DESC);
CREATE INDEX idx_attempts_history_order
  ON attempts(COALESCE(submitted_at, started_at) DESC, id DESC);
CREATE INDEX idx_attempts_activity_history_order
  ON attempts(activity, COALESCE(submitted_at, started_at) DESC, id DESC);
CREATE INDEX idx_mode_idempotency_attempt ON mode_idempotency(attempt_id) WHERE attempt_id IS NOT NULL;
CREATE INDEX idx_vocabulary_items_source_attempt ON vocabulary_items(source_attempt_id) WHERE source_attempt_id IS NOT NULL;
CREATE INDEX idx_attempts_status ON attempts(status);
CREATE INDEX idx_attempts_suite ON attempts(suite_id);
CREATE INDEX idx_attempts_asset ON attempts(asset_id);
CREATE INDEX idx_attempt_idempotency_attempt
  ON attempt_idempotency(attempt_id, scope, created_at);
CREATE INDEX idx_attempts_writing_task_type_submitted
  ON attempts(task_type, submitted_at DESC)
  WHERE activity = 'writing';
CREATE INDEX vocabulary_book_units_order ON vocabulary_book_units(book_id, position, id);
CREATE INDEX vocabulary_book_entries_item ON vocabulary_book_entries(item_id);
CREATE INDEX vocabulary_book_entries_order ON vocabulary_book_entries(unit_id, position, source_id);
CREATE INDEX idx_annotations_attempt ON attempt_annotations(attempt_id);

CREATE UNIQUE INDEX idx_prompt_profiles_one_active
  ON prompt_profiles(is_active)
  WHERE is_active = 1;

CREATE INDEX idx_vocabulary_answer_log_item
  ON vocabulary_answer_log(item_id, list_id, answered_at);

CREATE INDEX idx_vocabulary_dictation_mistakes
  ON vocabulary_answer_log(item_id, answered_at)
  WHERE answer_mode = 'dictation';

CREATE INDEX idx_vocabulary_dictation_session
  ON vocabulary_answer_log(item_id, session_id)
  WHERE answer_mode = 'dictation';

-- Mistake notes use the existing backup-compatible settings store.
CREATE INDEX idx_mistake_entries_attempt
ON settings(json_extract(value_json, '$.attemptId'))
WHERE namespace = 'mistake_entries';

CREATE INDEX idx_writing_feedback_entries_attempt
ON writing_feedback_entries(attempt_id, updated_at DESC, id);

CREATE INDEX idx_writing_simulations_open_deadline
  ON writing_simulations(deadline_at, id) WHERE submitted_at IS NULL;

-- ===== triggers =====

CREATE TRIGGER trg_learning_observation_evidence_delete
AFTER DELETE ON learner_observation_evidence
BEGIN
  DELETE FROM learner_observations WHERE id = OLD.observation_id;
END;

-- delete gate: raw-truth tables cannot be deleted unless a delete gate is open.
--
-- Raw truth (what the learner did and wrote, and the coach/evaluation text that
-- cost money to produce) is the one class of data this application cannot
-- regenerate. `delete_gate` is a one-row switch. Every table in
-- RAW_TRUTH_TABLES (`crates/ielts-db/src/safety/gate.rs`, pinned to this list
-- by a test) gets a BEFORE DELETE trigger that aborts while the switch is
-- closed. The switch is opened only by `safety::with_delete_gate`, a
-- savepoint-scoped helper used by the explicit user paths (history
-- delete/clear/prune, annotation and vocabulary delete, whole-set replacement of
-- an attempt's answers, backup restore) and restored on every exit, including
-- errors. Foreign-key cascades run child delete triggers too, so deleting
-- `attempts` through the gate is the only way to cascade into answers,
-- annotations, evaluations and drafts. Fail closed: a missing gate row counts
-- as closed.
--
-- WARNING: not covered, by SQLite's own rules: DROP TABLE (its implicit DELETE
-- fires no triggers) and INSERT OR REPLACE (replacement deletes fire no
-- triggers unless recursive triggers are on). A migration that rebuilds a raw
-- table must own the copy and MUST recreate that table's gate trigger, because
-- DROP TABLE removes the table's triggers.

CREATE TRIGGER trg_delete_gate_attempt_answers
BEFORE DELETE ON attempt_answers
WHEN COALESCE((SELECT open FROM delete_gate WHERE singleton = 1), 0) = 0
BEGIN
  SELECT RAISE(ABORT, 'delete_gate: attempt_answers may only be deleted through an explicit user path');
END;

CREATE TRIGGER trg_delete_gate_attempt_annotations
BEFORE DELETE ON attempt_annotations
WHEN COALESCE((SELECT open FROM delete_gate WHERE singleton = 1), 0) = 0
BEGIN
  SELECT RAISE(ABORT, 'delete_gate: attempt_annotations may only be deleted through an explicit user path');
END;

CREATE TRIGGER trg_delete_gate_writing_evaluations
BEFORE DELETE ON writing_evaluations
WHEN COALESCE((SELECT open FROM delete_gate WHERE singleton = 1), 0) = 0
BEGIN
  SELECT RAISE(ABORT, 'delete_gate: writing_evaluations may only be deleted through an explicit user path');
END;

CREATE TRIGGER trg_delete_gate_writing_drafts
BEFORE DELETE ON writing_drafts
WHEN COALESCE((SELECT open FROM delete_gate WHERE singleton = 1), 0) = 0
BEGIN
  SELECT RAISE(ABORT, 'delete_gate: writing_drafts may only be deleted through an explicit user path');
END;

CREATE TRIGGER trg_delete_gate_coach_threads
BEFORE DELETE ON coach_threads
WHEN COALESCE((SELECT open FROM delete_gate WHERE singleton = 1), 0) = 0
BEGIN
  SELECT RAISE(ABORT, 'delete_gate: coach_threads may only be deleted through an explicit user path');
END;

CREATE TRIGGER trg_delete_gate_coach_messages
BEFORE DELETE ON coach_messages
WHEN COALESCE((SELECT open FROM delete_gate WHERE singleton = 1), 0) = 0
BEGIN
  SELECT RAISE(ABORT, 'delete_gate: coach_messages may only be deleted through an explicit user path');
END;

CREATE TRIGGER trg_delete_gate_explicit_user_preferences
BEFORE DELETE ON explicit_user_preferences
WHEN COALESCE((SELECT open FROM delete_gate WHERE singleton = 1), 0) = 0
BEGIN
  SELECT RAISE(ABORT, 'delete_gate: explicit_user_preferences may only be deleted through an explicit user path');
END;

CREATE TRIGGER trg_delete_gate_vocabulary_items
BEFORE DELETE ON vocabulary_items
WHEN COALESCE((SELECT open FROM delete_gate WHERE singleton = 1), 0) = 0
BEGIN
  SELECT RAISE(ABORT, 'delete_gate: vocabulary_items may only be deleted through an explicit user path');
END;

CREATE TRIGGER trg_delete_gate_vocabulary_review_state
BEFORE DELETE ON vocabulary_review_state
WHEN COALESCE((SELECT open FROM delete_gate WHERE singleton = 1), 0) = 0
BEGIN
  SELECT RAISE(ABORT, 'delete_gate: vocabulary_review_state may only be deleted through an explicit user path');
END;

CREATE TRIGGER trg_delete_gate_attempts
BEFORE DELETE ON attempts
WHEN COALESCE((SELECT open FROM delete_gate WHERE singleton = 1), 0) = 0
BEGIN
  SELECT RAISE(ABORT, 'delete_gate: attempts may only be deleted through an explicit user path');
END;

CREATE TRIGGER trg_delete_gate_remote_reading_suites
BEFORE DELETE ON remote_reading_suites
WHEN COALESCE((SELECT open FROM delete_gate WHERE singleton = 1), 0) = 0
BEGIN
  SELECT RAISE(ABORT, 'delete_gate: remote reading suites require an explicit user deletion');
END;

CREATE TRIGGER trg_delete_gate_remote_reading_suite_parts
BEFORE DELETE ON remote_reading_suite_parts
WHEN COALESCE((SELECT open FROM delete_gate WHERE singleton = 1), 0) = 0
BEGIN
  SELECT RAISE(ABORT, 'delete_gate: remote passage results require an explicit user deletion');
END;

CREATE TRIGGER trg_delete_gate_remote_reading_suite_snapshots
BEFORE DELETE ON remote_reading_suite_snapshots
WHEN COALESCE((SELECT open FROM delete_gate WHERE singleton = 1), 0) = 0
BEGIN
  SELECT RAISE(ABORT, 'delete_gate: remote passage snapshots require an explicit user deletion');
END;

CREATE TRIGGER trg_delete_gate_writing_topics
BEFORE DELETE ON writing_topics
WHEN OLD.is_official = 0
 AND COALESCE((SELECT open FROM delete_gate WHERE singleton = 1), 0) = 0
BEGIN
  SELECT RAISE(ABORT, 'delete_gate: writing_topics may only be deleted through an explicit user path');
END;

CREATE TRIGGER trg_delete_gate_agent_threads
BEFORE DELETE ON agent_threads
WHEN COALESCE((SELECT open FROM delete_gate WHERE singleton = 1), 0) = 0
BEGIN
  SELECT RAISE(ABORT, 'delete_gate: agent_threads may only be deleted through an explicit user path');
END;

CREATE TRIGGER trg_delete_gate_agent_messages
BEFORE DELETE ON agent_messages
WHEN COALESCE((SELECT open FROM delete_gate WHERE singleton = 1), 0) = 0
BEGIN
  SELECT RAISE(ABORT, 'delete_gate: agent_messages may only be deleted through an explicit user path');
END;

CREATE TRIGGER trg_delete_gate_daily_journals
BEFORE DELETE ON daily_journals
WHEN COALESCE((SELECT open FROM delete_gate WHERE singleton = 1), 0) = 0
BEGIN
  SELECT RAISE(ABORT, 'delete_gate: daily_journals may only be deleted through an explicit user path');
END;

CREATE TRIGGER trg_delete_gate_study_plans
BEFORE DELETE ON study_plans
WHEN COALESCE((SELECT open FROM delete_gate WHERE singleton = 1), 0) = 0
BEGIN
  SELECT RAISE(ABORT, 'delete_gate: study_plans may only be deleted through an explicit user path');
END;

CREATE TRIGGER trg_delete_gate_study_plan_items
BEFORE DELETE ON study_plan_items
WHEN COALESCE((SELECT open FROM delete_gate WHERE singleton = 1), 0) = 0
BEGIN
  SELECT RAISE(ABORT, 'delete_gate: study_plan_items may only be deleted through an explicit user path');
END;

CREATE TRIGGER trg_delete_gate_soul_revisions
BEFORE DELETE ON soul_revisions
WHEN COALESCE((SELECT open FROM delete_gate WHERE singleton = 1), 0) = 0
BEGIN
  SELECT RAISE(ABORT, 'delete_gate: soul_revisions may only be deleted through an explicit user path');
END;

CREATE TRIGGER trg_delete_gate_vocabulary_books
BEFORE DELETE ON vocabulary_books
WHEN COALESCE((SELECT open FROM delete_gate WHERE singleton = 1), 0) = 0
BEGIN
  SELECT RAISE(ABORT, 'delete_gate: vocabulary_books may only be deleted through an explicit user path');
END;

CREATE TRIGGER trg_delete_gate_vocabulary_book_units
BEFORE DELETE ON vocabulary_book_units
WHEN COALESCE((SELECT open FROM delete_gate WHERE singleton = 1), 0) = 0
BEGIN
  SELECT RAISE(ABORT, 'delete_gate: vocabulary_book_units may only be deleted through an explicit user path');
END;

CREATE TRIGGER trg_delete_gate_vocabulary_book_entries
BEFORE DELETE ON vocabulary_book_entries
WHEN COALESCE((SELECT open FROM delete_gate WHERE singleton = 1), 0) = 0
BEGIN
  SELECT RAISE(ABORT, 'delete_gate: vocabulary_book_entries may only be deleted through an explicit user path');
END;

CREATE TRIGGER trg_delete_gate_memory_items
BEFORE DELETE ON memory_items
WHEN OLD.source_class = 'user_explicit'
 AND COALESCE((SELECT open FROM delete_gate WHERE singleton = 1), 0) = 0
BEGIN
  SELECT RAISE(ABORT, 'delete_gate: memory_items may only be deleted through an explicit user path');
END;

-- learning ledger epoch: O(1) freshness check for the observation projection.
--
-- The projection (learner_observations) is a pure function of learning_events.
-- `learning_ledger_epoch` is a one-row change counter bumped by these triggers
-- on every INSERT/UPDATE/DELETE of either table, so "nothing changed since the
-- last completed run" is one integer comparison against
-- `learning_projection_runs.source_epoch`. The counter is not backed up; a
-- restore writes through these triggers and so leaves any stored run stale.
--
-- WARNING: DROP TABLE removes a table's triggers. Any future migration that
-- rebuilds learning_events or learner_observations (create/copy/drop/rename)
-- MUST recreate the six trg_ledger_epoch_* triggers, or reads will treat a
-- stale projection as fresh. tests/cognitive_read.rs pins them.

-- Changes to M4 output, observation evidence, or mapping inputs invalidate the verified epoch.
CREATE TRIGGER trg_ledger_epoch_events_insert
AFTER INSERT ON learning_events
BEGIN
  UPDATE learning_ledger_epoch SET epoch = epoch + 1 WHERE singleton = 1;
END;

CREATE TRIGGER trg_ledger_epoch_events_update
AFTER UPDATE ON learning_events
BEGIN
  UPDATE learning_ledger_epoch SET epoch = epoch + 1 WHERE singleton = 1;
END;

CREATE TRIGGER trg_ledger_epoch_events_delete
AFTER DELETE ON learning_events
BEGIN
  UPDATE learning_ledger_epoch SET epoch = epoch + 1 WHERE singleton = 1;
END;

CREATE TRIGGER trg_ledger_epoch_observations_insert
AFTER INSERT ON learner_observations
BEGIN
  UPDATE learning_ledger_epoch SET epoch = epoch + 1 WHERE singleton = 1;
END;

CREATE TRIGGER trg_ledger_epoch_observations_update
AFTER UPDATE ON learner_observations
BEGIN
  UPDATE learning_ledger_epoch SET epoch = epoch + 1 WHERE singleton = 1;
END;

CREATE TRIGGER trg_ledger_epoch_observations_delete
AFTER DELETE ON learner_observations
BEGIN
  UPDATE learning_ledger_epoch SET epoch = epoch + 1 WHERE singleton = 1;
END;

-- ===== seed data =====

INSERT INTO delete_gate (singleton, open) VALUES
  (1, 0);

INSERT INTO learning_ledger_epoch (singleton, epoch) VALUES
  (1, 0);

INSERT INTO skill_catalog (skill_key, activity, parent_key, label, description, taxonomy_version, mapping_source, active, created_at, updated_at) VALUES
  ('listening.diagram_completion', 'listening', NULL, 'Diagram labelling', 'Match local description and label the diagram correctly.', 1, 'builtin', 1, '2026-08-12T00:00:00Z', '2026-08-12T00:00:00Z'),
  ('listening.flow_chart_completion', 'listening', NULL, 'Flow-chart completion', 'Follow sequence and causal transitions in the recording.', 1, 'builtin', 1, '2026-08-12T00:00:00Z', '2026-08-12T00:00:00Z'),
  ('listening.form_completion', 'listening', NULL, 'Form completion', 'Track spoken detail into a form and keep spelling and the word limit.', 1, 'builtin', 1, '2026-08-12T00:00:00Z', '2026-08-12T00:00:00Z'),
  ('listening.map_labelling', 'listening', NULL, 'Map labelling', 'Follow spatial language and orient the map before the answer passes.', 1, 'builtin', 1, '2026-08-12T00:00:00Z', '2026-08-12T00:00:00Z'),
  ('listening.matching', 'listening', NULL, 'Matching', 'Match statements to options while the recording moves on.', 1, 'builtin', 1, '2026-08-12T00:00:00Z', '2026-08-12T00:00:00Z'),
  ('listening.multi_choice', 'listening', NULL, 'Multiple choice', 'Locate evidence and eliminate plausible distractors across several options.', 1, 'builtin', 1, '2026-08-12T00:00:00Z', '2026-08-12T00:00:00Z'),
  ('listening.notes_completion', 'listening', NULL, 'Note completion', 'Capture the exact detail required by notes while following the talk.', 1, 'builtin', 1, '2026-08-12T00:00:00Z', '2026-08-12T00:00:00Z'),
  ('listening.plan_labelling', 'listening', NULL, 'Plan labelling', 'Follow spatial language and label the plan without losing the sequence.', 1, 'builtin', 1, '2026-08-12T00:00:00Z', '2026-08-12T00:00:00Z'),
  ('listening.sentence_completion', 'listening', NULL, 'Sentence completion', 'Match spoken paraphrase and keep grammatical fit.', 1, 'builtin', 1, '2026-08-12T00:00:00Z', '2026-08-12T00:00:00Z'),
  ('listening.short_answer', 'listening', NULL, 'Short answer', 'Locate detail and respect the word limit.', 1, 'builtin', 1, '2026-08-12T00:00:00Z', '2026-08-12T00:00:00Z'),
  ('listening.single_choice', 'listening', NULL, 'Single choice', 'Locate evidence and eliminate plausible distractors.', 1, 'builtin', 1, '2026-08-12T00:00:00Z', '2026-08-12T00:00:00Z'),
  ('listening.summary_completion', 'listening', NULL, 'Summary completion', 'Track paraphrase evidence across a bounded summary.', 1, 'builtin', 1, '2026-08-12T00:00:00Z', '2026-08-12T00:00:00Z'),
  ('listening.table_completion', 'listening', NULL, 'Table completion', 'Track detail and grammatical fit inside a table.', 1, 'builtin', 1, '2026-08-12T00:00:00Z', '2026-08-12T00:00:00Z'),
  ('reading.classification', 'reading', NULL, 'Classification', 'Track entities and map evidence to the correct class.', 1, 'builtin', 1, '2026-08-12T00:00:00Z', '2026-08-12T00:00:00Z'),
  ('reading.diagram_completion', 'reading', NULL, 'Diagram completion', 'Match local evidence and grammatical fit in a diagram.', 1, 'builtin', 1, '2026-08-12T00:00:00Z', '2026-08-12T00:00:00Z'),
  ('reading.flow_chart_completion', 'reading', NULL, 'Flow-chart completion', 'Track sequence and causal transitions.', 1, 'builtin', 1, '2026-08-12T00:00:00Z', '2026-08-12T00:00:00Z'),
  ('reading.matching', 'reading', NULL, 'Matching', 'Match statements to options when the matching sub-type is not known.', 1, 'builtin', 1, '2026-08-12T00:00:00Z', '2026-08-12T00:00:00Z'),
  ('reading.matching_features', 'reading', NULL, 'Matching features', 'Attribute statements to the right person, place, date or category.', 1, 'builtin', 1, '2026-08-12T00:00:00Z', '2026-08-12T00:00:00Z'),
  ('reading.matching_headings', 'reading', NULL, 'Matching headings', 'Match paragraph purpose without relying on isolated keywords.', 1, 'builtin', 1, '2026-08-12T00:00:00Z', '2026-08-12T00:00:00Z'),
  ('reading.matching_headings.distractor_keyword_overlap', 'reading', 'reading.matching_headings', 'Distractor keyword overlap', 'Reject headings that match only a local keyword.', 1, 'builtin', 1, '2026-08-12T00:00:00Z', '2026-08-12T00:00:00Z'),
  ('reading.matching_headings.evidence_completeness', 'reading', 'reading.matching_headings', 'Evidence completeness', 'Require the complete paragraph purpose to be supported.', 1, 'builtin', 1, '2026-08-12T00:00:00Z', '2026-08-12T00:00:00Z'),
  ('reading.matching_headings.global_main_idea', 'reading', 'reading.matching_headings', 'Global main idea', 'Summarise paragraph purpose before selecting an option.', 1, 'builtin', 1, '2026-08-12T00:00:00Z', '2026-08-12T00:00:00Z'),
  ('reading.matching_headings.paragraph_scope_control', 'reading', 'reading.matching_headings', 'Paragraph scope control', 'Keep the heading broad enough for the whole paragraph.', 1, 'builtin', 1, '2026-08-12T00:00:00Z', '2026-08-12T00:00:00Z'),
  ('reading.matching_information', 'reading', NULL, 'Matching information', 'Locate the paragraph or section that contains a stated detail.', 1, 'builtin', 1, '2026-08-12T00:00:00Z', '2026-08-12T00:00:00Z'),
  ('reading.matching_sentence_endings', 'reading', NULL, 'Matching sentence endings', 'Complete a sentence with the ending the passage supports.', 1, 'builtin', 1, '2026-08-12T00:00:00Z', '2026-08-12T00:00:00Z'),
  ('reading.multi_choice', 'reading', NULL, 'Multiple choice', 'Locate evidence and eliminate plausible distractors.', 1, 'builtin', 1, '2026-08-12T00:00:00Z', '2026-08-12T00:00:00Z'),
  ('reading.multi_choice.distractor_elimination', 'reading', 'reading.multi_choice', 'Distractor elimination', 'Reject options that match only a local keyword.', 1, 'builtin', 1, '2026-08-12T00:00:00Z', '2026-08-12T00:00:00Z'),
  ('reading.multi_choice.evidence_completeness', 'reading', 'reading.multi_choice', 'Evidence completeness', 'Require all parts of an option to be supported.', 1, 'builtin', 1, '2026-08-12T00:00:00Z', '2026-08-12T00:00:00Z'),
  ('reading.notes_completion', 'reading', NULL, 'Notes completion', 'Extract the exact bounded detail required by notes.', 1, 'builtin', 1, '2026-08-12T00:00:00Z', '2026-08-12T00:00:00Z'),
  ('reading.sentence_completion', 'reading', NULL, 'Sentence completion', 'Match paraphrase evidence and keep grammatical fit.', 1, 'builtin', 1, '2026-08-12T00:00:00Z', '2026-08-12T00:00:00Z'),
  ('reading.short_answer', 'reading', NULL, 'Short answer', 'Locate detail and respect answer boundaries.', 1, 'builtin', 1, '2026-08-12T00:00:00Z', '2026-08-12T00:00:00Z'),
  ('reading.single_choice', 'reading', NULL, 'Single choice', 'Locate evidence and eliminate plausible distractors.', 1, 'builtin', 1, '2026-08-12T00:00:00Z', '2026-08-12T00:00:00Z'),
  ('reading.summary_completion', 'reading', NULL, 'Summary completion', 'Track paraphrase evidence across a bounded summary.', 1, 'builtin', 1, '2026-08-12T00:00:00Z', '2026-08-12T00:00:00Z'),
  ('reading.table_completion', 'reading', NULL, 'Table completion', 'Track detail and grammatical fit in a table.', 1, 'builtin', 1, '2026-08-12T00:00:00Z', '2026-08-12T00:00:00Z'),
  ('reading.tfng', 'reading', NULL, 'True / False / Not Given', 'Separate proposition boundaries from missing evidence.', 1, 'builtin', 1, '2026-08-12T00:00:00Z', '2026-08-12T00:00:00Z'),
  ('reading.tfng.false_vs_not_given', 'reading', 'reading.tfng', 'False versus Not Given', 'Distinguish contradiction from missing evidence.', 1, 'builtin', 1, '2026-08-12T00:00:00Z', '2026-08-12T00:00:00Z'),
  ('reading.tfng.proposition_boundary', 'reading', 'reading.tfng', 'Proposition boundary', 'Keep subject, predicate, and scope aligned.', 1, 'builtin', 1, '2026-08-12T00:00:00Z', '2026-08-12T00:00:00Z'),
  ('reading.tfng.quantifier_check', 'reading', 'reading.tfng', 'Quantifier check', 'Check quantity, frequency, and strength of the claim.', 1, 'builtin', 1, '2026-08-12T00:00:00Z', '2026-08-12T00:00:00Z'),
  ('reading.tfng.subject_scope', 'reading', 'reading.tfng', 'Subject scope', 'Keep the claim subject aligned with the evidence subject.', 1, 'builtin', 1, '2026-08-12T00:00:00Z', '2026-08-12T00:00:00Z'),
  ('reading.yng', 'reading', NULL, 'Yes / No / Not Given', 'Separate writer claims from missing evidence.', 1, 'builtin', 1, '2026-08-12T00:00:00Z', '2026-08-12T00:00:00Z'),
  ('writing.coherence', 'writing', NULL, 'Coherence and cohesion', 'Organise ideas into a clear progression and link them naturally.', 1, 'builtin', 1, '2026-08-12T00:00:00Z', '2026-08-12T00:00:00Z'),
  ('writing.grammar', 'writing', NULL, 'Grammatical range and accuracy', 'Use a range of structures with errors that rarely impede meaning.', 1, 'builtin', 1, '2026-08-12T00:00:00Z', '2026-08-12T00:00:00Z'),
  ('writing.lexical', 'writing', NULL, 'Lexical resource', 'Use a wide enough range of vocabulary precisely and naturally.', 1, 'builtin', 1, '2026-08-12T00:00:00Z', '2026-08-12T00:00:00Z'),
  ('writing.taskResponse', 'writing', NULL, 'Task response', 'Answer every part of the task and keep a clear position throughout.', 1, 'builtin', 1, '2026-08-12T00:00:00Z', '2026-08-12T00:00:00Z');

-- Invalidate M4 when projection evidence, skill rows, or mapping changes.
-- The rebuild writes the marker after replacing the derived rows.
CREATE TRIGGER trg_learner_marker_learner_skill_observations_insert
AFTER INSERT ON learner_skill_observations
BEGIN
  DELETE FROM learning_projection_runs WHERE projector_key = 'learner_model_v1';
END;

CREATE TRIGGER trg_learner_marker_learner_skill_observations_update
AFTER UPDATE ON learner_skill_observations
BEGIN
  DELETE FROM learning_projection_runs WHERE projector_key = 'learner_model_v1';
END;

CREATE TRIGGER trg_learner_marker_learner_skill_observations_delete
AFTER DELETE ON learner_skill_observations
BEGIN
  DELETE FROM learning_projection_runs WHERE projector_key = 'learner_model_v1';
END;

CREATE TRIGGER trg_learner_marker_learner_skill_state_insert
AFTER INSERT ON learner_skill_state
BEGIN
  DELETE FROM learning_projection_runs WHERE projector_key = 'learner_model_v1';
END;

CREATE TRIGGER trg_learner_marker_learner_skill_state_update
AFTER UPDATE ON learner_skill_state
BEGIN
  DELETE FROM learning_projection_runs WHERE projector_key = 'learner_model_v1';
END;

CREATE TRIGGER trg_learner_marker_learner_skill_state_delete
AFTER DELETE ON learner_skill_state
BEGIN
  DELETE FROM learning_projection_runs WHERE projector_key = 'learner_model_v1';
END;

CREATE TRIGGER trg_learner_marker_question_skill_map_insert
AFTER INSERT ON question_skill_map
BEGIN
  DELETE FROM learning_projection_runs WHERE projector_key = 'learner_model_v1';
END;

CREATE TRIGGER trg_learner_marker_question_skill_map_update
AFTER UPDATE ON question_skill_map
BEGIN
  DELETE FROM learning_projection_runs WHERE projector_key = 'learner_model_v1';
END;

CREATE TRIGGER trg_learner_marker_question_skill_map_delete
AFTER DELETE ON question_skill_map
BEGIN
  DELETE FROM learning_projection_runs WHERE projector_key = 'learner_model_v1';
END;

CREATE TRIGGER trg_learner_marker_skill_catalog_insert
AFTER INSERT ON skill_catalog
BEGIN
  DELETE FROM learning_projection_runs WHERE projector_key = 'learner_model_v1';
END;

CREATE TRIGGER trg_learner_marker_skill_catalog_update
AFTER UPDATE ON skill_catalog
BEGIN
  DELETE FROM learning_projection_runs WHERE projector_key = 'learner_model_v1';
END;

CREATE TRIGGER trg_learner_marker_skill_catalog_delete
AFTER DELETE ON skill_catalog
BEGIN
  DELETE FROM learning_projection_runs WHERE projector_key = 'learner_model_v1';
END;

CREATE TRIGGER trg_learner_marker_evidence_insert
AFTER INSERT ON learner_observation_evidence
BEGIN
  DELETE FROM learning_projection_runs WHERE projector_key = 'learner_model_v1';
END;

CREATE TRIGGER trg_learner_marker_evidence_update
AFTER UPDATE ON learner_observation_evidence
BEGIN
  DELETE FROM learning_projection_runs WHERE projector_key = 'learner_model_v1';
END;

CREATE TRIGGER trg_learner_marker_evidence_delete
AFTER DELETE ON learner_observation_evidence
BEGIN
  DELETE FROM learning_projection_runs WHERE projector_key = 'learner_model_v1';
END;

-- ===== practice history triggers =====

CREATE TRIGGER trg_mistake_entries_delete_attempt
AFTER DELETE ON attempts
BEGIN
    DELETE FROM settings
    WHERE namespace = 'mistake_entries'
      AND json_extract(value_json, '$.attemptId') = OLD.id;
END;

CREATE TRIGGER trg_mistake_entries_delete_remote_part
AFTER DELETE ON remote_reading_suite_parts
BEGIN
    DELETE FROM settings
    WHERE namespace = 'mistake_entries'
      AND json_extract(value_json, '$.attemptId') = OLD.submission_id;
END;

CREATE TRIGGER trg_writing_simulation_protect_open_attempt
BEFORE DELETE ON attempts
WHEN EXISTS (
  SELECT 1 FROM writing_simulations
  WHERE submitted_at IS NULL AND (task1_attempt_id = OLD.id OR task2_attempt_id = OLD.id)
)
BEGIN
  SELECT RAISE(ABORT, 'active writing simulation attempts cannot be deleted');
END;

CREATE TRIGGER trg_writing_simulation_remove_empty
AFTER UPDATE OF task1_attempt_id, task2_attempt_id ON writing_simulations
WHEN NEW.task1_attempt_id IS NULL AND NEW.task2_attempt_id IS NULL
BEGIN
  DELETE FROM writing_simulations WHERE id = NEW.id;
END;

-- The recall index is a projection of canonical learner records.
CREATE INDEX idx_coach_threads_companion_page
  ON coach_threads(pinned DESC,last_message_at DESC,id DESC);
CREATE INDEX idx_coach_threads_kind_page
  ON coach_threads(kind,pinned DESC,last_message_at DESC,id DESC);
CREATE VIRTUAL TABLE recall_fts USING fts5(
  source UNINDEXED, ref_id UNINDEXED, thread_id UNINDEXED, occurred_at UNINDEXED,
  title, body, tokenize='trigram'
);
CREATE VIEW recall_sources(source,ref_id,thread_id,occurred_at,title,body) AS
  SELECT 'thread',t.id,NULL,t.last_message_at,coalesce(t.title,a.title_snapshot,p.title),
    coalesce(t.title,a.title_snapshot,p.title) FROM coach_threads t
  LEFT JOIN attempts a ON a.id=t.attempt_id
  LEFT JOIN practice_assets p ON p.id=coalesce(a.asset_id,t.asset_id)
  WHERE coalesce(t.title,a.title_snapshot,p.title) IS NOT NULL
  UNION ALL
  SELECT 'message',id,thread_id,created_at,'',coalesce(content,'') FROM coach_messages
  WHERE status='completed' AND role IN ('user','assistant')
  UNION ALL
  SELECT 'memory',id,NULL,updated_at,normalized_label,coalesce(content,'') FROM memory_items
  WHERE status='active' AND user_id='local'
  UNION ALL
  SELECT 'journal',id,NULL,updated_at,journal_date,coalesce(rendered_markdown,'') FROM daily_journals
  WHERE user_id='local' AND rendered_markdown IS NOT NULL
  UNION ALL
  SELECT 'weekly',run_id,NULL,updated_at,'周记',coalesce(digest_json,'') FROM weekly_digests
  WHERE 1
  UNION ALL
  SELECT 'writing',id,NULL,updated_at,'写作反馈',coalesce(body,'') FROM writing_feedback_entries
  WHERE 1
  UNION ALL
  SELECT 'mistake',key,NULL,updated_at,'错题本',coalesce(coalesce(value_json->>'$.note','') || ' ' || coalesce((SELECT r.value_json->>'$' FROM settings r WHERE r.namespace='mistake_reasons' AND r.key=settings.value_json->>'$.reasonId'),''),'') FROM settings
  WHERE namespace='mistake_entries';

CREATE TRIGGER recall_thread_insert AFTER INSERT ON coach_threads
BEGIN
  INSERT INTO recall_fts SELECT * FROM recall_sources WHERE source='thread' AND ref_id=new.id;
END;

CREATE TRIGGER recall_thread_update AFTER UPDATE OF title,last_message_at ON coach_threads
BEGIN
  DELETE FROM recall_fts WHERE source='thread' AND ref_id=old.id;
  INSERT INTO recall_fts SELECT * FROM recall_sources WHERE source='thread' AND ref_id=new.id;
END;

CREATE TRIGGER recall_thread_delete AFTER DELETE ON coach_threads
BEGIN
  DELETE FROM recall_fts WHERE source='thread' AND ref_id=old.id;
END;

CREATE TRIGGER recall_message_insert AFTER INSERT ON coach_messages
BEGIN
  INSERT INTO recall_fts SELECT * FROM recall_sources WHERE source='message' AND ref_id=new.id;
END;

CREATE TRIGGER recall_message_update AFTER UPDATE OF status,role,content,created_at,thread_id ON coach_messages
BEGIN
  DELETE FROM recall_fts WHERE source='message' AND ref_id=old.id;
  INSERT INTO recall_fts SELECT * FROM recall_sources WHERE source='message' AND ref_id=new.id;
END;

CREATE TRIGGER recall_message_delete AFTER DELETE ON coach_messages
BEGIN
  DELETE FROM recall_fts WHERE source='message' AND ref_id=old.id;
END;

CREATE TRIGGER recall_memory_insert AFTER INSERT ON memory_items
BEGIN
  INSERT INTO recall_fts SELECT * FROM recall_sources WHERE source='memory' AND ref_id=new.id;
END;

CREATE TRIGGER recall_memory_update AFTER UPDATE OF status,content,normalized_label,updated_at ON memory_items
BEGIN
  DELETE FROM recall_fts WHERE source='memory' AND ref_id=old.id;
  INSERT INTO recall_fts SELECT * FROM recall_sources WHERE source='memory' AND ref_id=new.id;
END;

CREATE TRIGGER recall_memory_delete AFTER DELETE ON memory_items
BEGIN
  DELETE FROM recall_fts WHERE source='memory' AND ref_id=old.id;
END;

CREATE TRIGGER recall_journal_insert AFTER INSERT ON daily_journals
BEGIN
  INSERT INTO recall_fts SELECT * FROM recall_sources WHERE source='journal' AND ref_id=new.id;
END;

CREATE TRIGGER recall_journal_update AFTER UPDATE OF status,rendered_markdown,updated_at ON daily_journals
BEGIN
  DELETE FROM recall_fts WHERE source='journal' AND ref_id=old.id;
  INSERT INTO recall_fts SELECT * FROM recall_sources WHERE source='journal' AND ref_id=new.id;
END;

CREATE TRIGGER recall_journal_delete AFTER DELETE ON daily_journals
BEGIN
  DELETE FROM recall_fts WHERE source='journal' AND ref_id=old.id;
END;

CREATE TRIGGER recall_weekly_insert AFTER INSERT ON weekly_digests
BEGIN
  INSERT INTO recall_fts SELECT * FROM recall_sources WHERE source='weekly' AND ref_id=new.run_id;
END;

CREATE TRIGGER recall_weekly_update AFTER UPDATE OF digest_json,updated_at ON weekly_digests
BEGIN
  DELETE FROM recall_fts WHERE source='weekly' AND ref_id=old.run_id;
  INSERT INTO recall_fts SELECT * FROM recall_sources WHERE source='weekly' AND ref_id=new.run_id;
END;

CREATE TRIGGER recall_weekly_delete AFTER DELETE ON weekly_digests
BEGIN
  DELETE FROM recall_fts WHERE source='weekly' AND ref_id=old.run_id;
END;

CREATE TRIGGER recall_writing_insert AFTER INSERT ON writing_feedback_entries
BEGIN
  INSERT INTO recall_fts SELECT * FROM recall_sources WHERE source='writing' AND ref_id=new.id;
END;

CREATE TRIGGER recall_writing_update AFTER UPDATE OF body,updated_at ON writing_feedback_entries
BEGIN
  DELETE FROM recall_fts WHERE source='writing' AND ref_id=old.id;
  INSERT INTO recall_fts SELECT * FROM recall_sources WHERE source='writing' AND ref_id=new.id;
END;

CREATE TRIGGER recall_writing_delete AFTER DELETE ON writing_feedback_entries
BEGIN
  DELETE FROM recall_fts WHERE source='writing' AND ref_id=old.id;
END;

CREATE TRIGGER recall_mistake_insert AFTER INSERT ON settings WHEN new.namespace='mistake_entries'
BEGIN
  INSERT INTO recall_fts SELECT * FROM recall_sources WHERE source='mistake' AND ref_id=new.key;
END;

CREATE TRIGGER recall_mistake_update AFTER UPDATE OF namespace,key,value_json,updated_at ON settings WHEN old.namespace='mistake_entries' OR new.namespace='mistake_entries'
BEGIN
  DELETE FROM recall_fts WHERE source='mistake' AND ref_id=old.key;
  INSERT INTO recall_fts SELECT * FROM recall_sources WHERE source='mistake' AND ref_id=new.key;
END;

CREATE TRIGGER recall_mistake_delete AFTER DELETE ON settings WHEN old.namespace='mistake_entries'
BEGIN
  DELETE FROM recall_fts WHERE source='mistake' AND ref_id=old.key;
END;

-- The timestamp is owned by the turn/message rows even for practice writers.
CREATE TRIGGER coach_threads_last_message_insert AFTER INSERT ON coach_messages
WHEN new.role IN ('user','assistant')
BEGIN
  UPDATE coach_threads
  SET last_message_at=(SELECT created_at FROM coach_messages
                       WHERE thread_id=new.thread_id AND role IN ('user','assistant')
                       ORDER BY sequence DESC LIMIT 1)
  WHERE id=new.thread_id;
END;
CREATE TRIGGER coach_threads_last_message_delete AFTER DELETE ON coach_messages
WHEN old.role IN ('user','assistant')
BEGIN
  UPDATE coach_threads
  SET last_message_at=(SELECT created_at FROM coach_messages
                       WHERE thread_id=old.thread_id AND role IN ('user','assistant')
                       ORDER BY sequence DESC LIMIT 1)
  WHERE id=old.thread_id;
END;

CREATE TRIGGER recall_mistake_reason_update AFTER UPDATE OF value_json ON settings
WHEN new.namespace='mistake_reasons'
BEGIN
  DELETE FROM recall_fts WHERE source='mistake' AND ref_id IN
    (SELECT key FROM settings WHERE namespace='mistake_entries' AND value_json->>'$.reasonId'=new.key);
  INSERT INTO recall_fts SELECT * FROM recall_sources WHERE source='mistake' AND ref_id IN
    (SELECT key FROM settings WHERE namespace='mistake_entries' AND value_json->>'$.reasonId'=new.key);
END;
