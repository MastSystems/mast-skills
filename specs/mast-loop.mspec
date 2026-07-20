spec: mast-loop
title: mast loop: context-aware autonomous iteration DAG with event-sourced session state and AI-agnostic schedule contract
status: retired
version: 1
archetype: feature

uses { component:Config, component:EventLog, component:Schedule, component:Runner, component:Session, component:Onboard, component:Status } from loop

Depends on
  cli-api-contract >= 1
  agent-onboarding >= 1
  data-plane >= 1
  cmd-mast-entrypoint >= 1
  spec-access >= 1

Define
  mast_loop_namespace:
    | the top-level `mast loop` subcommand tree comprising the context-aware root invocation , the `run` implementation leaf , the `onboard` corpus-onboarding mini-loop , the
    | `spec` exploration subgroup with `explore` , `write` , and `ready` leaves , the `schedule` subgroup with `next` and `add` leaves , the `event` subgroup with `graduate` ,
    | `steering` , `escalate` , `replan-request` , `gate-skip` , `pause` , `resume` , and `abort` leaves , the `watch` push-event-stream leaf , and the `status` snapshot leaf ; the
    | namespace surface comprises exactly eighteen invocations enumerated by this Define
  corpus_state_predicate:
    | the pure function `detect_corpus_state()` at loop/src/lib.rs that inspects the configured root and returns one of the five closed values `OnboardingInFlight` (specs dir empty
    | AND `session.json` references a session whose last event in {events_jsonl} is an onboard-mode `IterStart` without a matching `Onboarded` event) , `AlreadyOnboarded` (a
    | `session.json` under {loop_state_dir} indicates an in-progress or paused session for this root that is not in the OnboardingInFlight state) , `HasReady` (at least one rule
    | with status chip new and a corresponding entry visible to `mast list pending`) , `HasSpecs` (specs exist but no ready work surfaces) , or `Empty` (no `.mspec` files under the
    | configured specs directory) ; the values are checked in this strict precedence order and the first match wins , so OnboardingInFlight outranks AlreadyOnboarded outranks
    | HasReady outranks HasSpecs outranks Empty
  entry_dag:
    | the branching behavior of the bare `mast loop` invocation (no subcommand) ; on `OnboardingInFlight` the entry resumes the {onboard_miniloop} at the last completed mode ; on
    | `AlreadyOnboarded` the entry routes to `mast loop run --resume <session-id>` ; on `HasReady` the entry presents a picklist composed from `mast list pending` and routes to
    | `mast loop run --spec <id>` ; on `HasSpecs` the entry presents a 3-way prompt routing to `loop spec explore` , `loop spec write` , or `loop spec ready` ; on `Empty` the entry
    | routes to {onboard_miniloop}
  iter_runner_trait:
    | the synchronous trait at loop/src/runner.rs exposing `run_iter(&mut self, ctx: &IterContext, prompt: &str) -> Result<IterOutcome, Self::Error>` with an associated `Error`
    | type bounded by `std::error::Error + Send + Sync + 'static` ; the trait is the sole boundary between {mast_loop_namespace} and any LLM harness ; the trait is public and
    | re-exported from loop/src/lib.rs so post-MVP harnesses other than Claude Code can implement it
  claude_runner:
    | the v1 implementation of {iter_runner_trait} at loop/src/runner.rs that spawns `claude -p --dangerously-skip-permissions --model <m> --output-format json` via
    | `std::process::Command` , writes the assembled prompt to stdin , reads raw stdout , and returns an `IterOutcome` with the transcript path written under {transcript_dir} and
    | optional metrics parsed from the `--output-format json` envelope
  dry_run_runner:
    | the v1 implementation of {iter_runner_trait} at loop/src/runner.rs that performs no subprocess spawn , emits a synthesized `IterOutcome` whose raw stdout is a deterministic
    | stub , and is the runner used for unit tests , `--dry-run` invocations of `mast loop run` , and CI smoke verification
  iter_outcome:
    | the plain Rust struct returned by {iter_runner_trait} carrying `raw_stdout: String` , `transcript_path: PathBuf` , and `metrics: Option<RunnerMetrics>` ; the runner does not
    | interpret the stdout payload ; sentinel detection , stuck-streak comparison , and event emission are owned by `mast loop run` not the runner
  loop_state_dir:
    | the on-disk state directory rooted at .mast/loop , defaulting to `.mast/loop/` relative to the configured root ; holds {events_jsonl} , `session.json` , the
    | `sessions/<sid>.json` per-session metadata files , the {transcript_dir} subtree , the {loop_lock_file} advisory lock file , and the regenerated `plan.md` and `progress.md`
    | views
  loop_lock_file:
    | the advisory exclusive lock file at `{loop_state_dir}/loop.lock` acquired by `mast loop run` at session start using the platform-appropriate advisory lock primitive
    | (`fcntl(F_SETLK)` on Unix , `LockFileEx` on Windows) ; held for the entire duration of the run ; concurrent `mast loop run` invocations targeting the same {loop_state_dir}
    | fail fast with the user-error exit code per cli-api-contract R7 and a diagnostic referencing the holding PID
  events_jsonl:
    | the append-only newline-delimited JSON log at `{loop_state_dir}/events.jsonl` ; one Rust enum value per line serialized via serde ; this file is the sole authority for loop
    | state ; no git-grep , filesystem inspection , or runner introspection substitutes for reading {events_jsonl}
  event_log:
    | the Rust enum at loop/src/event.rs whose variants include `SessionStart` , `SessionStop` , `IterStart` , `IterEnd` , `Strategize` , `Build` , `Inspect` , `Curate` , `Compact`
    | , `EscalateBuild` , `Steering` , `Graduate` , `PendingEscalation` , `ReplanRequest` , `Onboarded { spec_ids: Vec<String> }` , and `RunnerMetrics` ; every variant carries an
    | `iter: u32` field , a `ts: i64` epoch-second timestamp , an `event_id: u64` monotonic per-session counter , and a `session_id: String` ; appended to {events_jsonl} write-once
  session_id:
    | the opaque short identifier emitted by `SessionStart` events , generated by {mast_loop_namespace} at session creation and used as the directory name under
    | `{loop_state_dir}/sessions/` and `{loop_state_dir}/transcripts/`
  iter_context:
    | the per-iteration context struct at loop/src/lib.rs composed from {events_jsonl} replay plus the `ScheduleEntry` returned by {precedence_cascade} ; carries `iter: u32` ,
    | `mode: Mode` , `model: Model` , `work_unit: Option<WorkUnit>` , `trigger: Trigger` , reopen counter , stuck counter , and recent steering notes ; serialized to
    | {xml_context_block} for stdin assembly
  xml_context_block:
    | the textual `<ralph-context iter="N" mode="X" model="Y" trigger="Z" .../>` block emitted from {iter_context} via a `to_xml_block()` method ; appended last in the
    | {cache_prefix_order} stdin assembly so the prompt and skill contents stay cache-prefix-stable across iterations ; the angle-bracket form is preserved verbatim from the bash
    | incumbent so the embedded {singular_skill} parses it identically to the legacy run.sh activation
  precedence_cascade:
    | the pure function at loop/src/schedule.rs named `next_iter(state, config) -> Option<ScheduleEntry>` that reproduces the arm-ordering and threshold semantics encoded at the
    | retired bash incumbent (commit history references lines 500 to 514) , but consumes {events_jsonl} replay rather than git-log subject grep ; the cascade returns `None` when
    | `state.iter >= max_iter` ; otherwise on `iter == 0` with no prior `Strategize` event in {events_jsonl} the cascade returns the {iter_zero_kickoff} entry ; otherwise the
    | cascade selects the first matching arm in the fixed order compact-cadence , {pending_escalation} , {strategize_trigger} , inspect-cadence , curate-cadence , build-default ,
    | faithfully matching the bash conditional ladder where `compact` short-circuits any escalation and where `inspect` precedes `curate`
  iter_zero_kickoff:
    | the special-case `ScheduleEntry { iter: 0 , mode: Mode::Strategize , model: Model::Opus , work_unit: None , trigger: Trigger::Iter0Kickoff }` that {precedence_cascade}
    | returns when no `Strategize` event yet exists in {events_jsonl} ; this entry is off-budget for cadence counters
  four_arm_model_dispatch:
    | the closed match expression at loop/src/schedule.rs that maps every `Mode` value to a `Model` value ; `EscalateBuild` and `Strategize` MUST map to `Model::Opus` ; `Build` ,
    | `Inspect` , `Curate` , and `Compact` map to `config.model_default` ; `OnboardSurvey` , `OnboardCategorize` , `OnboardDraft` , and `OnboardComplete` map to
    | `config.model_default`
  pending_escalation:
    | a `PendingEscalation` event present in {events_jsonl} since the most recent `IterEnd` ; when present the {precedence_cascade} sets the next `Mode` to `EscalateBuild` and the
    | trigger to `Trigger::PendingEscalation`
  strategize_trigger:
    | a `ReplanRequest { reason: String }` event present in {events_jsonl} since the most recent `Strategize` event ; when present the {precedence_cascade} sets the next `Mode` to
    | `Strategize` and the trigger to `Trigger::StrategizeRequested { reason }`
  stuck_streak:
    | the in-process counter maintained by `mast loop run` (not by {iter_runner_trait}) ; incremented when the post-iteration `git rev-parse HEAD` succeeds AND matches the
    | pre-iteration value AND the {complete_sentinel} did not match ; reset to zero on any HEAD advance , on a sentinel match , or when `git rev-parse HEAD` fails (interpreted as
    | progress-made for non-git or pre-initial-commit working trees) ; the loop exits with the stuck exit code (per cli-api-contract R7 {exit_finding}) when the counter reaches
    | `config.stuck_limit` (default 3)
  cache_prefix_order:
    | the load-bearing stdin assembly order for {iter_runner_trait} invocations performed by `mast loop run` ; first the embedded `prompt.md` payload , then the embedded
    | `RALPH_LOOP.md` payload , then the rendered {xml_context_block} ; the order is fixed because the prompt cache hit rate depends on byte-stable prefixes across consecutive
    | iterations
  complete_sentinel:
    | the per-line regex `^WS*<promise>COMPLETE</promise>WS*$` (where `WS` denotes the POSIX space class spelled out by character name) evaluated **per line** of `raw_stdout` after
    | newline-splitting , matching only when the entire line consists of the literal token `<promise>COMPLETE</promise>` surrounded by optional ASCII whitespace and **nothing
    | else** ; embedded mentions of the literal token inside prose , code fences , triple-backtick blocks , or backtick-delimited inline spans MUST NOT match ; `mast loop run`
    | evaluates this regex against the runner's `raw_stdout` ; a line-isolated match combined with `mast list pending --count == 0` AND a `Graduate` event recorded in the iter
    | window causes the loop to emit an `IterEnd` event and exit with the success code
  reopen_cap:
    | the per-rule reopen counter ceiling of 2 , preserved verbatim from the bash incumbent ; when an inspector iteration emits a `Reopen` decision on a rule that already carries
    | two prior reopens within the session , `mast loop run` records a `PendingEscalation` event and the next iteration runs in `EscalateBuild` mode
  chore_commit_prefixes:
    | the literal git-commit-subject prefix strings emitted by {singular_skill} mode playbooks per the legacy L3 skill at the retired legacy L3 skill (commit history references
    | lines 320 to 333) (for example `chore(loop): inspector report` , `chore(loop): strategize` , `chore(loop): curate`) ; these are commit-subject text fragments observed by the
    | bash incumbent's `commits_since_subject` function and humans browsing git log ; the prefix strings are MUST NOT renamed
  chore_work_unit_kind:
    | the synthetic `WorkUnit` kind value `chore` accepted by `mast loop schedule add --kind chore` and produced by {onboard_miniloop} ; chore work units carry a free-form ID and
    | do not require a corresponding `Rule` chip transition ; this is a typed enum value distinct from {chore_commit_prefixes}
  singular_skill:
    | the single Claude Code skill at plugins/mast/skills/mast-loop/SKILL.md with line budget less than or equal to 320 lines ; sections in fixed order are Identity , Activation ,
    | Mode playbooks , Tripwires , Invariants , and MUST-NOT ; replaces both the legacy L3 skill at the retired legacy L3 skill and the legacy L1 orchestrator skill at the retired
    | legacy L1 orchestrator skill ; mode playbooks are lifted verbatim from the legacy L3 skill for build , escalate-build , strategize , inspect , curate , and compact modes plus
    | an additional onboard playbook ; the Tripwire section enumerates the seven tripwires T1 through T7 lifted from the legacy L3 skill
  onboard_miniloop:
    | the corpus-onboarding mini-loop entered when {corpus_state_predicate} returns `Empty` or `OnboardingInFlight` ; iterates through the closed mode sequence `OnboardSurvey` ,
    | `OnboardCategorize` , `OnboardDraft` (one drafted spec per iteration) , `OnboardComplete` ; emits `Onboarded { spec_ids }` to {events_jsonl} on completion ; auto-transitions
    | back to {entry_dag} by re-running {corpus_state_predicate} ; on `OnboardingInFlight` the mini-loop reads {events_jsonl} to determine the last completed onboard mode and
    | resumes at the next mode in the sequence ; the term "corpus onboarding" distinguishes this from the harness-onboarding scope of agent-onboarding (which installs harness
    | skills via `mast agent init`)
  loop_config:
    | the typed configuration record at loop/src/config.rs with fields `model_default: Model` , `max_iter: u32` , `stuck_limit: u32` , `compact_every: u32` , `curate_every: u32` ,
    | `inspect_every: u32` , `transcript_dir: PathBuf` , and `state_dir: PathBuf` ; precedence is CLI flags then environment variables prefixed `MAST_LOOP_` then the
    | {mast_toml_loop_table} then defaults ; defaults match the bash incumbent values for `stuck_limit` and the cadence counters
  mast_toml_loop_table:
    | the optional table named `loop` at cfg/src/lib.rs expressed in TOML using the bracketed-header form ; keys are the lowercase forms of the {loop_config} field names ; absent
    | keys fall through to environment then defaults ; presence of unknown keys under the loop table is a warning not an error
  transcript_dir:
    | the directory at `{loop_state_dir}/transcripts/<session-id>/` containing one pair of files per iteration named `iter-<NN>.txt` (raw stdout) and `iter-<NN>.json` (parsed JSON
    | envelope when present) ; the {claude_runner} writes both files ; the `transcript_path` field of {iter_outcome} points at the `.txt` file
  metrics_event:
    | the `RunnerMetrics` variant of {event_log} carrying the optional fields `input_tokens` , `output_tokens` , `cache_read_input_tokens` , `cache_creation_input_tokens` , and
    | `wall_clock_ms` ; emitted by `mast loop run` after each iteration when the runner returns a populated `metrics` field on {iter_outcome}
  schedule_next_contract:
    | the public AI-agnostic structured-text output produced by `mast loop schedule next` ; one `key=value` line per field sorted by key , covering at minimum `iter` (integer) ,
    | `mode` (string from the closed mode set) , `model` (string from the closed model set) , `work_unit` (a single-line summary or the literal `none`) , `trigger.kind` (string
    | discriminator) , `session_id` (string identifying the queried session) , and the cadence counters from `state_summary` flattened with `state_summary.` key prefixes ; this
    | output is the queryable surface that non-Claude harnesses parse to drive the loop without invoking `mast loop run`
  schedule_add_contract:
    | the `mast loop schedule add` subcommand that appends a single human-injected work unit to the in-memory queue persisted via a `ScheduleAdded` event in {events_jsonl} ;
    | together with the `mast loop event` subcommands , `schedule add` is the only path by which loop state is mutated outside `mast loop run`
  event_stream:
    | the public push-stream contract emitted by `mast loop watch` ; each notable event in {events_jsonl} appears as exactly one line on stdout , serialized as the same
    | `EventEnvelope` JSON shape that is persisted in {events_jsonl} (one JSON object per line , newline-terminated , no surrounding array) ; the stream blocks on `--follow` until
    | a terminal event (`SessionStop`) is observed or stdin closes ; this stream is the AI-agnostic alternative to polling-based consumers and is consumed by Claude Code
    | orchestrators , third-party harnesses (Cursor , Aider , scripts) , and human operators alike
  dashboard_snapshot:
    | the public AI-agnostic structured-text output produced by `mast loop status` ; one `key=value` line per field sorted by key , covering at minimum `session_id` (string) ,
    | `started_at` (i64 epoch seconds) , `elapsed_seconds` (i64) , `current_iter` (integer) , `current_mode` (string from the closed mode set or empty when between iterations) ,
    | `last_event_id` (u64) , `last_event_at` (i64 epoch seconds) , `last_event_kind` (string from the closed event-variant set) , `stuck_streak` (integer) , `pending_escalations`
    | (integer count of `PendingEscalation` events without matching resolution) , `queue_depth` (integer count of queued `WorkUnit` entries) , `recent_graduations` (integer count
    | over the last `N` iters where `N` defaults to 5) , `eta_seconds` (i64 or empty) , and `reopens_near_cap` (integer count of rules whose reopen_count equals or exceeds
    | {reopen_cap} minus 1 , i.e. rules at exactly one reopen approaching the cap) ; the `eta_seconds` field is computed as `pending_rules / (graduations_so_far / elapsed_seconds)`
    | capped at `86400` and is empty until at least one `Graduate` event has been recorded ; the field is documented as a noisy estimator and consumers MUST handle the empty value
    | gracefully ; the output is the public contract for dashboard consumers
  session_id_canonical:
    | the load-bearing assertion that {dashboard_snapshot} and {event_stream} use `session_id` as the canonical primary key for identifying a loop session ; the `--spec <spec-id>`
    | flag accepted by `mast loop status` and `mast loop watch` is a **filter** that resolves to a single `session_id` by selecting the active session targeting that spec ;
    | ambiguous resolution (multiple active sessions targeting one spec) exits with the user-error exit code per cli-api-contract R7 with a diagnostic enumerating candidate session
    | IDs ; absent resolution (no active session for that spec) exits with the user-error exit code per cli-api-contract R7 with a diagnostic
  dry_run_flag:
    | the boolean flag `--dry-run` accepted exclusively by `mast loop run` ; when set , the runner is replaced with {dry_run_runner} ; this flag is not declared in the global flag
    | set of cli-api-contract R2 and applies only to the `run` leaf
  gate_violation_event:
    | a runtime event of kind `GateViolation` appended to {events_jsonl} when `mast loop run` detects a forbidden state mutation by an iter (currently the post-iter amend detection
    | per R20) ; carries `reason: String` , `iter: IterIndex` , and the offending sha pair for forensics
  preflight_failed_event:
    | a runtime event of kind `PreflightFailed` appended to {events_jsonl} when `mast loop run` rejects an iter at startup before invoking the runner (per R21) ; carries `reason:
    | String` and `check: String` (one of `xml_context_block` , `queue_head_match` , `dirty_tree` , `default_branch` , or `operator_pause`)
  gate_skip_event:
    | a runtime event of kind `GateSkip` appended to {events_jsonl} when an operator explicitly bypasses the lint-first commit gate (per R22) via `mast loop event gate-skip
    | --reason <text>` ; carries `reason: String` and `iter: IterIndex` ; bypass via env var or unrecorded mechanism is forbidden
  iteration_cap_warning_event:
    | a runtime event of kind `IterationCapWarning` appended to {events_jsonl} when an active session crosses {mast_toml_loop_iter_cap} iters without a `Graduate` event (per R23) ;
    | carries `cap: u32` and `iter: IterIndex` ; subsequent iters refuse to advance until `mast loop schedule add --confirm-resume` is invoked
  mast_toml_loop_gate:
    | the `loop.gate` table in `mast.toml` declaring the project-specific commit-acceptance command (for example `command = "cargo test --workspace && target/release/mast lint ci
    | ."`) consumed by R22 ; absent table means default-to-no-gate ; presence opts the project into mandatory pre-graduation validation
  mast_toml_loop_iter_cap:
    | the `iter_cap_no_graduate: u32` key under the `loop` table in `mast.toml` defaulting to 50 ; declares the soft circuit-breaker threshold for {iteration_cap_warning_event}
    | (per R23)
  events_lock_file:
    | the advisory exclusive lock file at `{loop_state_dir}/events.lock` , distinct from {loop_lock_file} ; acquired via `fs2::FileExt::lock_exclusive` for the duration of every
    | (read_max_event_id , append) critical section on {events_jsonl} ; serializes the runner's appends with concurrent `mast loop event` and `mast loop schedule add` invocations
    | from external shells ; held briefly (microseconds) so the lock is non-contentious
  stale_write_forced_event:
    | a runtime event of kind `StaleWriteForced` appended to {events_jsonl} when an external writer overrides the R25 stale_session_writer_refused check via the `--force-stale`
    | recovery flag ; carries `pid_observed: Option<u32>` and `reason: String` ; the audit trail for emergency operator overrides
  operator_pause_event:
    | a runtime event of kind `OperatorPause` appended to {events_jsonl} via `mast loop event pause [--reason <text>]` ; carries `reason: String` ; consumed by R21 preflight which
    | refuses to advance the next iter while an unmatched `OperatorPause` is the most recent operator-directive event
  operator_resume_event:
    | a runtime event of kind `OperatorResume` appended to {events_jsonl} via `mast loop event resume [--reason <text>]` ; carries `reason: String` ; clears the pause condition
    | checked by R21 preflight
  operator_abort_event:
    | a runtime event of kind `OperatorAbort` appended to {events_jsonl} via `mast loop event abort [--reason <text>]` ; carries `reason: String` ; consumed by `mast loop run` at
    | the next iter boundary which emits `SessionStop` , releases {loop_lock_file} , deletes `session.json` , and exits with the success exit code
  terminal_inspect_scheduled_event:
    | a runtime event of kind `TerminalInspectScheduled` appended to {events_jsonl} by `mast loop run` immediately before invoking an off-budget terminal-inspect iter (per R27) ;
    | carries `trigger: String` set to `max_iter` or `complete_sentinel` ; presence in {events_jsonl} since the current session's `SessionStart` blocks the runner from scheduling a
    | second terminal inspect (R27 single_shot_guard)
  queue_drained_predicate:
    | the boolean condition that holds when , at the moment a `Mode::Build` iter emits `IterEnd` , (a) `mast list pending --count` for the active spec returns zero AND (b) no
    | `Graduate` event was appended to {events_jsonl} between the iter's `IterStart` and `IterEnd` ; checked by `mast loop run` after every build-mode IterEnd to detect "queue
    | exhausted , this iter produced nothing" cleanly without waiting for `stuck_streak` to climb

Boundary
  in:
    | {mast_loop_namespace} as exactly eighteen invocations ; {entry_dag} branching on {corpus_state_predicate} ; the {iter_runner_trait} contract and its v1 {claude_runner} and
    | {dry_run_runner} implementations ; {events_jsonl} as sole authority and the {event_log} variant catalog ; {iter_context} composition and the {xml_context_block} format ; the
    | {precedence_cascade} arm ordering and {iter_zero_kickoff} ; {four_arm_model_dispatch} ; {stuck_streak} ownership by `mast loop run` ; the {cache_prefix_order} stdin assembly
    | ; the {complete_sentinel} regex ; the {reopen_cap} of 2 ; the {singular_skill} structure and line budget ; the {onboard_miniloop} mode sequence and auto-transition ; the
    | {loop_config} field set and precedence chain ; the {mast_toml_loop_table} keys ; the {transcript_dir} layout ; the {metrics_event} field set ; the {schedule_next_contract}
    | structured-text output ; the {schedule_add_contract} mutation surface ; the {event_stream} push-stream contract ; the {dashboard_snapshot} structured-text output ; the
    | {session_id_canonical} primary-key invariant ; the {loop_lock_file} single-writer advisory lock ; the four exit codes mapped onto cli-api-contract R7 outcomes
  out:
    | per-mode prompt content (lifted from the legacy L3 skill into {singular_skill} but not redefined here) ; the bash-to-Rust migration plan and tooling ; multi-worktree spawn
    | orchestration ; TUI views over {events_jsonl} ; session export , import , and attach commands ; the `event drift` , `loop replay` , `loop bisect` , `loop spawn` , and `loop
    | research` subcommands ; the runtime async or threading model beyond the synchronous `std::process::Command` invocation ; user-level Claude Code settings ; LLM provider
    | integrations beyond {claude_runner} ; the harness-onboarding install flow which is contracted by agent-onboarding

Compliance mast-governance
  certified: yes

Invariant I1.events_jsonl_authority [retired]
  | {events_jsonl} is the sole authority for loop state ; no consumer reads git history , filesystem timestamps , or runner stdout to reconstruct mode , cadence , or work-unit
  | selection

Invariant I2.commit_prefix_strings [retired]
  | the commit-prefix strings enumerated by {chore_commit_prefixes} (per the legacy L3 skill at the retired legacy L3 skill (commit history references lines 320 to 333)) MUST NOT
  | be renamed ; the bash incumbent at the retired bash incumbent and any future automation parses these prefixes literally

Invariant I3.complete_sentinel_string [retired]
  the {complete_sentinel} regex matches the literal string `<promise>COMPLETE</promise>` line-isolated per the per-line evaluation rule ; no alternate sentinel form is accepted

Invariant I4.cache_prefix_order [retired]
  the {cache_prefix_order} of prompt then RALPH_LOOP.md then {xml_context_block} is fixed ; reordering invalidates the prompt cache and is rejected at code review

Invariant I5.reopen_cap_two [retired]
  the {reopen_cap} value is 2 ; raising or lowering this value requires amending this spec

Invariant I6.escalate_build_uses_opus [retired]
  | a `ScheduleEntry` with `Mode::EscalateBuild` MUST carry `Model::Opus` regardless of {loop_config}.model_default ; the {four_arm_model_dispatch} match expression encodes this
  | without a config-driven override

Invariant I7.singular_skill_budget [retired]
  the canonical {singular_skill} file at plugins/mast/skills/mast-loop/SKILL.md does not exceed 320 lines including its activation block and tripwires

Invariant I8.no_pretooluse_blocker [retired]
  {mast_loop_namespace} adds no PreToolUse hook ; the CLI surface is the only enforcement seam

Invariant I9.runner_trait_visible [retired]
  the {iter_runner_trait} type is `pub` and re-exported from loop/src/lib.rs so post-MVP non-Claude harnesses can implement it without forking the loop crate

Invariant I10.synchronous_invocation [retired]
  | `mast loop run` invokes {iter_runner_trait} synchronously via `std::process::Command` ; no async runtime , thread pool , or coroutine scheduler is introduced , preserving the
  | synchronous mast invariant of cli-api-contract R7

Invariant I11.single_writer [retired]
  | at most one `mast loop run` process writes to {events_jsonl} for a given {loop_state_dir} at any moment ; this is enforced by the advisory exclusive lock at {loop_lock_file} ;
  | concurrent attempts fail fast with the user-error exit code per cli-api-contract R7

Invariant I12.git_optional [retired]
  | `mast loop run` operates on non-git working trees and on git working trees prior to the initial commit ; failure of `git rev-parse HEAD` is treated as progress-made for
  | {stuck_streak} purposes and never as an internal error

Invariant I13.session_id_primary_key [retired]
  | per {session_id_canonical} the `session_id` field is the primary key for loop sessions across {dashboard_snapshot} , {event_stream} , and the on-disk `sessions/<sid>.json`
  | layout ; `--spec` is a filter that resolves to a single `session_id`

Invariant I14.one_commit_per_iter [retired]
  | each build-mode iteration of `mast loop run` produces exactly one git commit between its `IterStart` and `IterEnd` events ; multi-commit iterations are a discipline violation
  | surfaced in inspect-mode audits ; the {singular_skill} mode playbooks lifted from the retired legacy L3 skill preserve this invariant verbatim

Rule R1 [retired]
  Given a caller invokes `mast loop` with no subcommand
  Then {mast_loop_namespace} routes through {entry_dag} by calling {corpus_state_predicate} and dispatching to one of five downstream invocations
    MUST five_arm_routing:
      | the five arms map exactly , {corpus_state_predicate} value `OnboardingInFlight` resumes {onboard_miniloop} at the last completed onboard mode , `AlreadyOnboarded` to `mast
      | loop run --resume <session-id>` , `HasReady` to `mast loop run --spec <id>` after presenting a picklist , `HasSpecs` to a three-way prompt over `loop spec explore` and
      | `loop spec write` and `loop spec ready` , and `Empty` to `mast loop onboard`
    MUST predicate_precedence:
      | {corpus_state_predicate} returns the first matching value in the strict precedence order OnboardingInFlight , AlreadyOnboarded , HasReady , HasSpecs , Empty ; the buckets
      | are not mutually exclusive without this precedence and a single root MUST resolve to exactly one value
    MUST tty_picklist:
      | the picklist on the `HasReady` arm is interactive only when stdout is a TTY ; on a non-TTY invocation the bare `mast loop` invocation exits non-zero with a diagnostic
      | instructing the caller to pass `--spec` explicitly
    MUST no_silent_resume:
      | the `AlreadyOnboarded` arm prompts for confirmation before resuming when stdout is a TTY ; on a non-TTY invocation it requires `--resume <session-id>` to be supplied
      | explicitly
    success.empty_routes_to_onboard: invoking `mast loop` in a directory with no `.mspec` files routes to {onboard_miniloop} without prompting
    invariant.entry_dag_pure: {corpus_state_predicate} performs read-only filesystem and {events_jsonl} inspection ; it MUST NOT mutate state

Rule R2 [retired]
  Given a caller invokes `mast loop run` with a spec or work-unit selector
  Then `mast loop run` drives one or more iterations of {iter_runner_trait} until a terminal condition is reached and exits with one of four codes
    MUST flag_surface:
      | the run subcommand accepts at minimum `--spec <id>` , `--work-unit <id>` , `--resume <session-id>` , `--max-iter <N>` , `--dry-run` , and `--model <name>` ; the global flag
      | set from cli-api-contract R2 propagates without redeclaration
    MUST dry_run_flag:
      | per {dry_run_flag} , `--dry-run` is a boolean flag exclusive to `mast loop run` selecting {dry_run_runner} ; it is not a global flag and is not declared by cli-api-contract
      | R2
    MUST refuse_dirty_tree:
      | `mast loop run` MUST refuse to start a new session when the working tree has uncommitted changes ; the `--force` flag overrides this gate ; refusal exits with the
      | user-error exit code per cli-api-contract R7 {exit_user_error}
    MUST refuse_default_branch:
      | `mast loop run` MUST refuse to start a new session on the repository's default branch (typically `main`) ; the `--allow-default-branch` flag overrides this gate ; refusal
      | exits with the user-error exit code per cli-api-contract R7 {exit_user_error}
    MUST sentinel_detection:
      | after each runner invocation , `mast loop run` evaluates three conditions: (a) {complete_sentinel} matches against per-line newline-split `raw_stdout` (b) `mast list
      | pending --count` returns 0 (c) a `Graduate` event was recorded in the iter window of {events_jsonl} the run concludes as success only when all three hold if (a) holds but
      | (c) does not , `mast loop run` appends a `PendingEscalation` event with reason `sentinel_without_graduate` and continues the loop rather than exiting success
    MUST sentinel_line_isolated:
      | the {complete_sentinel} match is evaluated per line against the regex: ^WS*<promise>COMPLETE</promise>WS*$ where WS is ASCII whitespace embedded mentions of the literal
      | token inside prose , code fences , triple-backtick blocks , or backtick-delimited inline spans MUST NOT count as a match
    MUST stuck_streak_owner:
      | {stuck_streak} is maintained by `mast loop run` , not by {iter_runner_trait} ; the runner returns `raw_stdout` and `mast loop run` performs the pre and post HEAD comparison
      | , treating `git rev-parse HEAD` failure as progress-made
    MUST exit_codes:
      | success on COMPLETE plus zero-pending plus Graduate exits with cli-api-contract R7 {exit_success} ; max-iter exhaustion exits with {exit_user_error} ; stuck-streak reaching
      | `config.stuck_limit` or T4 freeze or finding-equivalent failures exit with {exit_finding} ; runner spawn errors , JSON parse failures , and filesystem errors exit with
      | {exit_internal}
    MUST sha_backfill_via_session_start:
      | when an iteration begins it appends a `SessionStart` event whose payload includes the current `git rev-parse HEAD` (or null when git is unavailable) ; this is the sole
      | sha-backfill mechanism , not a runner callback
    success.dry_run_traversal:
      | `mast loop run --dry-run --spec <id>` selects the {dry_run_runner} , exercises the {precedence_cascade} , appends events to {events_jsonl} , and exits success without
      | spawning Claude

Rule R3 [retired]
  Given a caller invokes `mast loop schedule next`
  Then the subcommand emits the structured-text output defined by {schedule_next_contract} on stdout
    MUST one_line_per_field: the output is one `key=value` line per field sorted by key ; progress and diagnostics route to stderr
    MUST closed_value_sets: the `mode` and `model` values are strings drawn from closed sets matching the Rust enum variants ; unknown values are not emitted
    MUST queryable_purity: invoking `mast loop schedule next` is read-only ; it MUST NOT append to {events_jsonl} , spawn a runner , or modify session state
    MUST session_selection:
      | the subcommand accepts `--session <sid>` to select the queried session ; absent the flag , the subcommand reads `session.json` under {loop_state_dir} for the active session
      | ID ; if `session.json` is absent or empty the subcommand exits {exit_user_error} with a diagnostic instructing the caller to pass `--session` or to start a session via
      | `mast loop run`
    MUST session_id_in_payload: the emitted output includes the resolved `session_id` so consumers correlating multiple `schedule next` calls can detect drift across sessions
    MUST ai_agnostic:
      | the structured-text shape is the public contract relied upon by non-Claude harnesses ; renaming a key or changing a value-set member is a breaking change requiring a spec
      | amendment
    success.harness_can_drive:
      | a non-Claude harness reading `mast loop schedule next` , invoking its own LLM , then calling `mast loop event` subcommands to record outcomes can drive the loop end-to-end
      | without invoking `mast loop run`

Rule R4 [retired]
  Given a caller invokes one of `mast loop event graduate` , `mast loop event steering` , `mast loop event escalate` , or `mast loop event replan-request`
  Then the subcommand appends exactly one corresponding event to {events_jsonl} with write-once append-only semantics
    MUST one_event_per_invocation: each subcommand invocation appends exactly one event variant ; partial writes leave {events_jsonl} unchanged
    MUST write_once_no_edit: events are never edited or removed in place ; corrections are recorded as additional events with their own timestamps
    MUST event_kind_mapping:
      | `event graduate` emits `Graduate` , `event steering` emits `Steering` , `event escalate` emits `PendingEscalation` , and `event replan-request` emits `ReplanRequest`
    MUST per_iter_escalation_cap:
      | at most one `PendingEscalation` event MAY be appended between any pair of `IterStart` and `IterEnd` events ; subsequent `mast loop event escalate` invocations within the
      | same iter MUST exit {exit_user_error} per cli-api-contract R7 and append no event ; this cap is enforced by `mast loop event escalate` reading {events_jsonl} for the
      | current iter window
    MUST atomic_append: the append uses `std::fs::OpenOptions::append(true)` with a single `write_all` call so concurrent readers never observe a partial line
    success.replan_triggers_strategize:
      | appending a `ReplanRequest` event causes the next {precedence_cascade} call to return a `ScheduleEntry` with `Mode::Strategize` and `Trigger::StrategizeRequested`

Rule R5 [retired]
  Given any code path mutates loop state outside an `IterEnd` event emitted by `mast loop run`
  Then the mutation MUST flow through `mast loop schedule add` or one of the `mast loop event` subcommands
    MUST single_mutation_surface:
      | no library function exposed from loop/src/lib.rs accepts an arbitrary `Event` value for direct append ; mutations are typed and routed via the CLI subcommands
    MUST no_filesystem_mutation:
      | callers MUST NOT write to {events_jsonl} , `session.json` , or `sessions/<sid>.json` directly ; all writes flow through the CLI subcommands or `mast loop run`
    MUST schedule_add_kind:
      | `mast loop schedule add` accepts a `--kind` argument from the closed set comprising at minimum `rule` and {chore_work_unit_kind} ; per {chore_work_unit_kind} the chore kind
      | allows work units that do not correspond to a rule chip transition
    success.no_event_smuggling:
      | a developer reading loop/src/lib.rs can confirm that no `pub fn append_event` or equivalent escape hatch exists ; mutation is exclusively via subcommand entry points

Rule R6 [retired]
  Given the {precedence_cascade} is invoked by `mast loop run` or by `mast loop schedule next`
  Then
    | the cascade MUST evaluate arms in the arm-ordering and threshold semantics encoded at the retired bash incumbent (commit history references lines 500 to 514) , consuming
    | {events_jsonl} replay rather than git-log subject grep
    MUST arm_order:
      | the evaluation order is iter-bound check , {iter_zero_kickoff} , compact-cadence , {pending_escalation} , {strategize_trigger} , inspect-cadence , curate-cadence ,
      | build-default ; this matches the bash conditional ladder where the `progress_n > CURATE_HARD_LINES` check that selects `compact` mode short-circuits all subsequent arms ,
      | and where `inspect` precedes `curate` in evaluation order
    MUST compact_outranks_escalate:
      | when the compact-cadence threshold is met (progress.md exceeds the curate-hard-lines budget) the cascade returns `Mode::Compact` even if {pending_escalation} is also set ;
      | this matches the bash incumbent where the `compact` arm is the first non-iter-bound arm and short-circuits the escalate arm
    MUST events_jsonl_only_inputs:
      | the cascade reads inputs exclusively from {events_jsonl} replay and {loop_config} ; it MUST NOT shell out to git , inspect commit subjects , scan the filesystem , or read
      | transcripts to determine arm selection ; per invariant.events_jsonl_authority , the bash-era reliance on `commits_since_subject` is replaced by event-counter accumulation
      | over {events_jsonl}
    MUST iter_zero_kickoff_unconditional:
      | when `iter == 0` and no `Strategize` event yet exists in {events_jsonl} , the cascade returns the {iter_zero_kickoff} entry regardless of cadence counters
    MUST off_budget_kickoff:
      | the {iter_zero_kickoff} entry does not increment any cadence counter ; subsequent cadence checks treat iteration zero as if it had not occurred for cadence purposes
    MUST pending_escalation_short_circuit:
      | when {pending_escalation} is set AND the compact-cadence threshold is not met , the cascade returns immediately with `Mode::EscalateBuild` ; cadence arms below escalate are
      | not evaluated for that iteration
    success.compact_outranks_replan:
      | when both a `ReplanRequest` event and a compact-cadence due-condition are present , the cascade returns `Mode::Compact` not `Mode::Strategize` , matching the bash incumbent
      | ordering

Rule R7 [retired]
  Given a `ScheduleEntry` is constructed by {precedence_cascade}
  Then {four_arm_model_dispatch} MUST select the `Model` value via a closed match expression
    MUST escalate_uses_opus: `Mode::EscalateBuild` MUST map to `Model::Opus` , never to `config.model_default`
    MUST strategize_uses_opus: `Mode::Strategize` MUST map to `Model::Opus` , never to `config.model_default`
    MUST other_modes_use_default: `Mode::Build` , `Mode::Inspect` , `Mode::Curate` , `Mode::Compact` , and the four onboard modes map to `config.model_default`
    MUST no_runtime_override:
      | there is no CLI flag or environment variable that changes the `EscalateBuild` to `Opus` mapping ; the invariant is encoded in the match expression at loop/src/schedule.rs
    invariant.no_silent_downgrade: per invariant.escalate_build_uses_opus , a developer cannot configure escalate-mode iterations to run under Sonnet or Haiku

Rule R8 [retired]
  Given any consumer needs to determine current loop mode , cadence position , reopen counters , or pending escalations
  Then the consumer MUST read {events_jsonl} as the sole authority
    MUST no_git_grep:
      | no consumer parses git log output or commit messages to reconstruct loop state ; the {chore_commit_prefixes} exist for human and skill consumption , not for automated
      | cadence detection
    MUST no_runner_introspection: no consumer parses runner `raw_stdout` to determine mode or cadence ; sentinel detection (per R2) is the only stdout-driven signal
    MUST plan_progress_one_way: `plan.md` and `progress.md` under {loop_state_dir} are regenerated from {events_jsonl} ; edits to these files are not reflected back into loop state
    success.replay_idempotent: re-replaying {events_jsonl} from any point produces the identical {iter_context} sequence as the original run

Rule R9 [retired]
  Given `mast loop run` invokes {iter_runner_trait}
  Then the stdin payload MUST be assembled in the {cache_prefix_order} of embedded prompt , then embedded RALPH_LOOP.md , then rendered {xml_context_block}
    MUST assembly_in_run: stdin assembly lives in `mast loop run` at cli/src/loop_cmd.rs , not in the runner ; the runner accepts the fully assembled prompt as a single string
    MUST byte_stable_prefix: the embedded prompt and RALPH_LOOP.md payloads are byte-stable across iterations of a session ; only the {xml_context_block} suffix varies
    MUST suffix_only_variability:
      | changes to {iter_context} affect only the trailing {xml_context_block} ; a change that perturbs prompt or RALPH_LOOP.md mid-session is rejected at code review
    success.cache_hit_observable: the cache-read-input-tokens field of {metrics_event} reaches a positive steady state by iteration two of a session , confirming prefix stability

Rule R10 [retired]
  Given {corpus_state_predicate} returns `Empty` or `OnboardingInFlight` and `mast loop onboard` is invoked
  Then {onboard_miniloop} runs the closed mode sequence and auto-transitions on completion
    MUST mode_sequence:
      | iterations execute `OnboardSurvey` first , then `OnboardCategorize` , then one or more `OnboardDraft` iterations (one drafted spec per iteration) , then `OnboardComplete`
    MUST onboard_resume:
      | on `OnboardingInFlight` the mini-loop reads {events_jsonl} for the most recent onboard-mode `IterStart` and resumes at the next mode in the sequence ; if the most recent
      | onboard-mode `IterStart` is itself `OnboardComplete` without a matching `Onboarded` event the mini-loop replays `OnboardComplete` ; the mini-loop never silently skips a
      | mode
    MUST shared_runner: {onboard_miniloop} reuses {iter_runner_trait} ; no parallel runner is introduced for onboarding
    MUST shared_session: {onboard_miniloop} writes to the same {events_jsonl} and uses the same {session_id} as a subsequent main-loop run
    MUST onboarded_event: completion appends an `Onboarded { spec_ids }` event listing every spec ID drafted during the mini-loop
    MUST auto_transition:
      | on completion the entry-DAG is re-evaluated by re-running {corpus_state_predicate} and the loop continues into the appropriate downstream arm without a fresh CLI invocation
    MUST loop_spec_write_delegates:
      | `mast loop spec write` MUST internally invoke the same code path as the top-level `mast spec write` per spec-access ; it is a contextual entry point that delegates to the
      | existing implementation , not a parallel implementation that could diverge
    SHOULD halt_after_categorize: the subcommand accepts a `--halt-after-categorize` flag for human review of proposed spec IDs before draft iterations begin
    success.empty_to_ready:
      | a directory with no `.mspec` files invoking `mast loop` reaches a state where {corpus_state_predicate} returns `HasReady` without an interactive operator session

Rule R11 [retired]
  Given `mast agent init` installs harness assets per agent-onboarding R1
  Then a {singular_skill} asset MUST be embedded into the binary and installed to plugins/mast/skills/mast-loop/SKILL.md alongside the unified `/mast:spec` skill
    MUST embedded_payload:
      | the {singular_skill} payload is bundled into the binary via `include_str!` at cli/src/init.rs and the canonical asset at cli/assets/mast-loop.skill.md is byte-identical to
      | plugins/mast/skills/mast-loop/SKILL.md
    MUST section_order: the skill file contains , in order , Identity , Activation , Mode playbooks , Tripwires , Invariants , and MUST-NOT
    MUST line_budget: the file does not exceed 320 lines per invariant.singular_skill_budget
    MUST mode_playbooks_lifted:
      | the build , escalate-build , strategize , inspect , curate , and compact playbooks are lifted verbatim from the legacy L3 skill at the retired legacy L3 skill ; the onboard
      | playbook is added new
    MUST tripwires_lifted: the seven tripwires T1 through T7 are lifted from the legacy L3 skill ; renaming or renumbering tripwires is rejected at code review
    MUST replaces_legacy:
      | the retired legacy L3 skill and the retired legacy L1 orchestrator skill are both replaced by {singular_skill} ; consumer repos receive only the singular skill on `mast
      | agent init`
    MUST one_commit_invariant_lifted:
      | the {singular_skill} body MUST include the invariant that each build-mode iteration produces exactly one git commit between its `IterStart` and `IterEnd` events ;
      | multi-commit iterations are a discipline violation surfaced by inspect-mode audits and by parsing of {chore_commit_prefixes}
    success.single_install: after `mast agent init` a consumer repo contains exactly one mast-loop-related skill file and no L1 or L3 legacy files

Rule R12 [retired]
  Given a non-Claude harness intends to drive `mast loop`
  Then it implements {iter_runner_trait} with the trait's exact signature and v1 ships {claude_runner} and {dry_run_runner}
    MUST trait_signature: `run_iter(&mut self, ctx: &IterContext, prompt: &str) -> Result<IterOutcome, Self::Error>` is the sole entry point ; no async variant is added in v1
    MUST associated_error: the associated `Error` type is bounded `std::error::Error + Send + Sync + 'static`
    MUST claude_runner_command:
      | {claude_runner} spawns `claude -p --dangerously-skip-permissions --model <m> --output-format json` via `std::process::Command` ; output format JSON is required for
      | {metrics_event} extraction
    MUST dry_run_runner_no_spawn: {dry_run_runner} performs no subprocess invocation and returns a deterministic stub `IterOutcome` for unit and CI use
    MUST trait_reexport:
      | `IterRunner` , `IterContext` , `IterOutcome` , and `RunnerMetrics` are re-exported from loop/src/lib.rs so post-MVP harness crates can implement the trait without depending
      | on internal modules
    MUST argv0_descriptive_label:
      | any IterRunner implementation that spawns an OS subprocess MUST set the spawned process argv-0 slot to the string returned by `IterContext::process_label()` ; the label
      | format is `mast-loop-<mode-kebab>-iter-<NN-zero-padded>` derived from {iter_context} mode and iter fields ; on unix this uses `std::os::unix::process::CommandExt::arg0` ;
      | the goal is process listings , Activity Monitor entries , and operator commands like `pkill -f mast-loop-` can disambiguate concurrent or backgrounded iters
    success.harness_pluggability: a harness crate adding a `BedrockRunner` or `OllamaRunner` implementation compiles against the public surface of loop/src/lib.rs alone

Rule R13 [retired]
  Given `mast loop run` initializes a new session
  Then it creates the on-disk layout under {loop_state_dir} per the contracted directory shape
    MUST root_dir: {loop_state_dir} is `.mast/loop/` relative to the configured root ; absent components are created with `std::fs::create_dir_all`
    MUST events_file: {events_jsonl} is at `{loop_state_dir}/events.jsonl` ; opened append-only ; one event per line
    MUST session_files:
      | a `session.json` at `{loop_state_dir}/session.json` records the active session ID ; per-session state at `{loop_state_dir}/sessions/<sid>.json` records stable session
      | metadata
    MUST transcripts_dir: per-iteration transcripts live under {transcript_dir} as `iter-NN.txt` and `iter-NN.json` pairs
    MUST plan_progress_files: `plan.md` and `progress.md` under {loop_state_dir} are regenerated from {events_jsonl} on every iteration ; they are never the source of truth
    MUST single_writer_lock:
      | `mast loop run` acquires the {loop_lock_file} advisory exclusive lock at session start before any append to {events_jsonl} ; concurrent invocations targeting the same
      | {loop_state_dir} fail fast with {exit_user_error} and a diagnostic referencing the holding PID ; the lock is released on normal exit and on signal-driven termination
    success.layout_is_inspectable:
      | a developer reading `.mast/loop/` after a paused session can identify the active session ID , every recorded event , and every transcript without running the binary

Rule R14 [retired]
  Given `mast.toml` contains a TOML table named `loop` or environment variables prefixed `MAST_LOOP_` are set
  Then {loop_config} resolution applies the precedence chain CLI flags then environment then {mast_toml_loop_table} then defaults
    MUST cli_first: a CLI flag value supplied to `mast loop run` overrides any environment or toml value for the same field
    MUST env_second: environment variables prefixed `MAST_LOOP_` (for example `MAST_LOOP_STUCK_LIMIT`) override toml values
    MUST toml_third: {mast_toml_loop_table} keys override the in-code defaults
    MUST defaults_last:
      | defaults are stuck_limit equals 3 , compact_every equals 6 , curate_every equals 8 , inspect_every equals 4 , and max_iter equals 50 , matching the bash incumbent
    MUST unknown_keys_warn: unknown keys under the loop TOML table emit a warning via the lint pipeline rather than an error
    success.flag_overrides_toml: `mast loop run --max-iter 10` invoked under a `mast.toml` declaring `max_iter = 50` exits after at most ten iterations

Rule R15 [retired]
  Given the `mast loop` namespace surface is added to the CLI binary
  Then cli-api-contract R1 MUST be amended so that the top-level verb list explicitly enumerates `loop`
    MUST contract_amendment: cli-api-contract R1 lists the verbs lint , spec , list , graph , describe , agent , and loop ; the seven-verb list is the new authoritative enumeration
    MUST help_visible: `loop` appears in `mast --help` per cli-api-contract R1 ; no part of {mast_loop_namespace} is hidden under the internal namespace
    MUST same_change_doc_update:
      | per cli-api-contract R17 documents-in-scope , the README , AGENTS.md tooling section , and the relevant skill assets are updated in the same change as the contract
      | amendment
    success.help_lists_seven: invoking `mast --help` after this spec graduates surfaces exactly the seven user-facing verbs

Rule R16 [retired]
  Given a Claude Code orchestrator , a third-party harness (Cursor , Aider , scripts) , or a human operator wishes to observe loop progress without polling
  Then the caller invokes `mast loop watch` and consumes one JSON line per notable event on stdout per the {event_stream} contract
    MUST verb_surface:
      | `mast loop watch` is one of the eighteen invocations of {mast_loop_namespace} and accepts at minimum `--session <sid>` , `--spec <spec-id>` , `--follow` (alias `-f`) ,
      | `--no-follow` , and `--since <event-id>`
    MUST default_follow_true:
      | `--follow` defaults to true so a bare `mast loop watch` invocation streams events until the session emits `SessionStop` ; passing `--no-follow` prints existing events from
      | `--since` (or session start) and exits
    MUST since_resume:
      | passing `--since <event-id>` starts the stream at the first event whose `event_id` is strictly greater than `<event-id>` ; this is the resume mechanism for harnesses that
      | disconnected and need to catch up without replaying earlier events
    MUST attach_semantics:
      | `mast loop watch` MUST be usable to attach to a session that was started by another process (for example a cron job invoking `mast loop run`) ; this is the load-bearing
      | rationale for separating `watch` from `run` rather than folding it in
    MUST session_resolution:
      | per {session_id_canonical} the session is resolved by `--session <sid>` if provided , else by `--spec <spec-id>` resolving to a single active session targeting that spec ,
      | else from `session.json` ; ambiguous or absent resolution exits {exit_user_error}
    MUST exit_codes:
      | clean termination on `SessionStop` or stdin-close exits {exit_success} ; missing or corrupt {events_jsonl} exits {exit_finding} ; filesystem or serialization errors exit
      | {exit_internal}
    MUST ai_agnostic:
      | per {event_stream} the JSON envelope shape is the public contract ; renaming a key or removing an event variant is a breaking change requiring a spec amendment
    success.harness_attaches:
      | a harness invoking `mast loop watch --since 0` against a {loop_state_dir} whose `mast loop run` was started by an unrelated process consumes the full event history and then
      | blocks streaming new events until `SessionStop`
    success.no_polling:
      | a Claude Code orchestrator using `mast loop watch` does NOT need to `tail` , `grep` , or otherwise poll {events_jsonl} ; it consumes the push stream on stdout instead

Rule R17 [retired]
  Given an operator or orchestrator wants a single-shot snapshot of the active loop session
  Then the caller invokes `mast loop status` and receives the structured-text output defined by {dashboard_snapshot} on stdout
    MUST verb_surface: `mast loop status` is one of the eighteen invocations of {mast_loop_namespace} and accepts at minimum `--session <sid>` and `--spec <spec-id>`
    MUST one_line_per_field:
      | the output is one `key=value` line per field sorted by key per {dashboard_snapshot} ; this single text format serves both human operators and machine consumers
    MUST snapshot_fields:
      | the output contains exactly the fields enumerated by {dashboard_snapshot} ; consumers MUST be tolerant of empty values on `current_mode` (between iterations) and
      | `eta_seconds` (insufficient samples)
    MUST eta_documented_noisy:
      | per {dashboard_snapshot} the `eta_seconds` field is computed as `pending_rules / (graduations_so_far / elapsed_seconds)` capped at `86400` and is documented as a noisy
      | estimator ; consumers MUST NOT use `eta_seconds` for hard deadlines or SLAs
    MUST reopens_near_cap_field:
      | per {dashboard_snapshot} the `reopens_near_cap` field is an integer count of rules at exactly `{reopen_cap} - 1` reopens (rules one reopen away from the cap) ; this field
      | gives operators visibility that the bash incumbent surfaced only by scanning plan.md
    MUST session_resolution:
      | per {session_id_canonical} the session is resolved by `--session <sid>` if provided , else by `--spec <spec-id>` resolving to a single active session targeting that spec ,
      | else from `session.json` for the active session ; ambiguous or absent resolution exits {exit_user_error}
    MUST exit_codes:
      | success exits {exit_success} ; missing active session or ambiguous `--spec` resolution exits {exit_user_error} ; corrupt {events_jsonl} exits {exit_finding} ; filesystem or
      | serialization errors exit {exit_internal}
    MUST ai_agnostic: per {dashboard_snapshot} the structured-text shape is the public contract ; renaming a key or removing a field is a breaking change requiring a spec amendment
    MUST session_id_primary:
      | per {session_id_canonical} `session_id` is the canonical primary key in the snapshot ; `--spec` is a filter that resolves to one `session_id` ; multiple active sessions
      | targeting one spec yield {exit_user_error} not silent disambiguation
    success.single_shot_dashboard:
      | a human operator invoking `mast loop status` against a running session sees current iter , current mode , elapsed seconds , last event , stuck streak , and queue depth in
      | one command without grepping plan.md or chaining four list invocations
    success.machine_consumer:
      | an orchestrator invoking `mast loop status` parses the {dashboard_snapshot} structured-text output and uses `session_id` as the correlation key against a subsequent `mast
      | loop watch --session <sid>` invocation
    success.reopens_visible:
      | an operator invoking `mast loop status` against a session where one rule has accumulated a single reopen (one short of {reopen_cap}) sees `reopens_near_cap` equal to one
      | without scanning plan.md or the regenerated progress.md

Rule R18 [retired]
  Given the {singular_skill} is in place at plugins/mast/skills/mast-loop/SKILL.md and the {claude_runner} successfully completes at least one session against {events_jsonl}
  Then the legacy bash-era ralph artifacts MUST be deleted from the repository in the same change-set or after the change-set that lands the {singular_skill}
    MUST delete_l3_legacy: the file at the retired legacy L3 skill MUST be deleted from the repository
    MUST delete_l1_legacy: the file at the retired legacy L1 orchestrator skill MUST be deleted from the repository
    MUST bash_incumbent_retired:
      | the file at the retired bash incumbent and the supporting markdown files at `scripts/mast-ralph-loop/plan.md` , `scripts/mast-ralph-loop/progress.md` , and
      | `scripts/mast-ralph-loop/prompt.md` MUST also be deleted in the same change-set , since the Rust crate replaces them
    MUST content_lifted_first:
      | the deletion MUST occur in the same change-set or after the change-set that lands the {singular_skill} ; the legacy skills MUST NOT be deleted before their load-bearing
      | content (mode playbooks , tripwires T1 through T7 , MUST-NOT list , and {chore_commit_prefixes} invariants) is present in the {singular_skill}
    success.legacy_absent:
      | after the migration change-set lands , listing `.claude/skills/mast-ralph-loop/` , `.claude/skills/run-mast-ralph-loop/` , and `scripts/mast-ralph-loop/` returns a
      | not-found error for all three paths
    invariant.no_dual_implementations:
      | at no point after R18 graduates may both the bash incumbent at the retired bash incumbent and the Rust `mast loop` crate exist simultaneously in the repository ; the
      | migration change-set is atomic

Rule R19 [retired]
  Given an L1 orchestrator intends to ship `mast loop run` to consumers
  Then the dry-run mode MUST satisfy seven parity checks against the bash incumbent's behavior at retirement-time
    MUST dry_run_no_spawn:
      | `mast loop run --dry-run` MUST NOT spawn `claude -p` ; the {dry_run_runner} returns a synthesized stub `IterOutcome` ; verified by spawning under `strace -f -e execve` and
      | confirming no `claude` process appears
    MUST dry_run_event_envelopes:
      | `mast loop run --dry-run --max-iter 3` produces `SessionStart` , three `IterStart` , three `IterEnd` , and `SessionStop` envelopes in {events_jsonl} with monotonic
      | `event_id` and consistent `session_id` ; advisory {loop_lock_file} is acquired and released
    MUST schedule_next_six_modes:
      | `mast loop schedule next` against a dry-run session synthesizes correct payloads conforming to {schedule_next_contract} for each of the six precedence-cascade modes Build ,
      | EscalateBuild , Strategize , Inspect , Curate , and Compact ; the {four_arm_model_dispatch} maps each correctly
    MUST status_snapshot_complete: `mast loop status` against an in-flight dry-run reports all fields enumerated by {dashboard_snapshot}
    MUST watch_emits_envelopes: `mast loop watch --no-follow --since 0` against a dry-run session emits one JSON line per envelope in monotonic `event_id` order
    MUST concurrent_run_refused: spawning two `mast loop run` against the same {loop_state_dir} refuses the second with {exit_user_error} per R13 {single_writer_lock}
    MUST sentinel_no_false_positive:
      | `mast loop run` does not terminate on iters whose stdout contains the {complete_sentinel} string only inside prose , code fences , or backtick spans (per R2
      | sentinel_line_isolated) ; verified by replay against captured transcripts that tripped the bash incumbent
    success.dry_run_traversal: a single `cargo test --workspace --release` invocation passes all seven parity checks in `cli/tests/r19_dry_run_parity_test.rs`

Rule R20 [retired]
  Given a build iter outcome
  Then `mast loop run` MUST refuse iter outcomes whose post-iter `git log` shows an amend (parent sha rewrite) of any commit observed at iter-start
    MUST amend_detected:
      | `mast loop run` records the SHA chain reachable from HEAD at iter-start and compares against the post-iter chain ; any rewrite of a pre-existing SHA is an amend
    MUST gate_violation_emitted:
      | on amend detection `mast loop run` MUST append a {gate_violation_event} envelope with `reason = "amend_forbidden"` and the offending pre and post SHA pair
    MUST exit_user_error_on_amend: on amend detection the iter exits {exit_user_error} ; the iter outcome is NOT recorded as graduated
    success.amend_refused:
      | a fixture iter that runs `git commit --amend --no-edit` mid-flight triggers a `GateViolation` event and a non-zero exit ; verified in
      | `cli/tests/r20_amend_forbidden_test.rs`
    invariant.no_pubfn_amend_helper: loop/src/lib.rs MUST NOT expose a public function that orchestrates an amend ; the rule is a runtime-side gate not a library affordance

Rule R21 [retired]
  Given `mast loop run` will invoke a runner for an iter
  Then it MUST validate four preconditions before any tokens are spent and refuse with {preflight_failed_event} on any failure
    MUST xml_context_block_validates:
      | the {xml_context_block} that will be appended to stdin parse-validates against the {iter_context} schema ; missing required attributes (`iter` , `mode` , `model` ,
      | `session`) is a preflight failure
    MUST queue_head_matches:
      | `mast list pending <spec>` returns at least one work-unit AND the queue head matches the iter's intended target work-unit ; absent or mismatched is a preflight failure
    MUST clean_tree_refused: per R2 `refuse_dirty_tree` the working tree is empty ; a stray staged file is a preflight failure NOT silently swept into the iter's commit
    MUST preflight_failed_event_emitted:
      | on any of these preconditions failing , or on the R26 operator-pause check , `mast loop run` MUST append a {preflight_failed_event} envelope with `check` set to the failed
      | precondition name and exit {exit_user_error} BEFORE spawning the runner
    success.malformed_context_block_rejected:
      | a fixture invocation with a malformed `<ralph-context .../>` block exits user-error with a `PreflightFailed` event in {events_jsonl} and zero `claude -p` invocations ;
      | verified in `cli/tests/r21_preflight_test.rs`

Rule R22 [retired]
  Given the project's `mast.toml` declares a {mast_toml_loop_gate} command
  Then `mast loop run` MUST run the gate against the post-iter working tree before recording the iter as graduated and refuse on non-zero exit
    MUST gate_loaded_from_toml:
      | `mast loop run` reads the gate command from the `mast.toml` `loop.gate` table's `command` key ; absent table means default-to-no-gate (no behavior change)
    MUST gate_runs_post_iter: the gate runs after the inner runner returns and before the iter is recorded as graduated in {events_jsonl}
    MUST gate_failure_blocks_graduation:
      | a non-zero gate exit MUST refuse to record the iter as graduated ; the iter outcome is preserved on disk for inspection but no `Graduate` event is appended
    MUST bypass_via_event_only:
      | an explicit operator bypass for one iter MUST be recorded via `mast loop event gate-skip --reason <text>` producing a {gate_skip_event} envelope ; an env var or
      | undocumented mechanism MUST NOT silently skip the gate
    success.failing_gate_refused:
      | a fixture iter against a `mast.toml` whose `loop.gate.command` exits 1 produces no `Graduate` event in {events_jsonl} ; verified in `cli/tests/r22_lint_first_gate_test.rs`
    invariant.no_silent_bypass: there is no env var , feature flag , or undocumented affordance that skips the gate without a {gate_skip_event} record

Rule R23 [retired]
  Given an active session crosses {mast_toml_loop_iter_cap} iters without a `Graduate` event
  Then `mast loop run` MUST emit an {iteration_cap_warning_event} and refuse to advance the next iter until `mast loop schedule add --confirm-resume` is invoked
    MUST cap_configurable: the cap is read from `mast.toml` `loop.iter_cap_no_graduate` defaulting to 50 ; documented in `cli/AGENTS.md`
    MUST warning_event_emitted:
      | at iter `N` where `N - last_graduate_iter >= cap` and no prior {iteration_cap_warning_event} has been emitted for this session , `mast loop run` MUST append the warning
      | envelope before invoking the runner
    MUST refuse_to_advance:
      | once the warning is emitted , subsequent `mast loop schedule next` returns the synthesized blocked-on-cap entry ; subsequent `mast loop run` exits {exit_user_error} until
      | `mast loop schedule add --confirm-resume` is invoked
    MUST soft_circuit_breaker: the cap does NOT hard-kill the session ; the writer lock releases normally on exit ; the session remains resumable after operator confirmation
    success.synthetic_cap_triggers:
      | a synthetic 50-iter session with no `Graduate` events triggers exactly one `IterationCapWarning` event and refuses iter 51 ; verified in `cli/tests/r23_iter_cap_test.rs`

Rule R24 [retired]
  Given `mast loop` is shipped to consumers
  Then twelve user-journey integration tests MUST exist exercising the protocol behaviors the bash incumbent covered
    success.j1_setup_routing:
      | `cli/tests/r24_j1_setup_journey_test.rs` exercises the 5-arm {corpus_state_predicate} routing on (a) empty corpus routes to onboard ; (b) HasReady routes to picklist ; (c)
      | HasSpecs routes to a 3-way prompt ; (d) AlreadyOnboarded routes to resume confirmation ; (e) OnboardingInFlight routes to onboard resume
    success.j2_kickoff_strategize:
      | `cli/tests/r24_j2_kickoff_strategize_test.rs` exercises {iter_zero_kickoff} ; a fresh session with no prior `Strategize` event in {events_jsonl} emits an iter-0
      | `Strategize` event off-budget per R6
    success.j3_sentinel_positive_negative:
      | `cli/tests/r24_j3_sentinel_test.rs` exercises R2 `sentinel_line_isolated` ; positive case (sentinel on its own line + `Graduate` event + zero pending triggers terminate
      | exit 0) and three negative cases (in prose , in fenced code , and in backtick span do NOT terminate)
    success.j4_steering_note:
      | `cli/tests/r24_j4_steering_test.rs` exercises `mast loop event steering` writing a `Steering` envelope ; `mast loop status` reflects it ; `mast loop schedule next` does NOT
      | consume it
    success.j5_escalation_cap:
      | `cli/tests/r24_j5_escalation_test.rs` exercises {pending_escalation} flow ; `mast loop event escalate` produces the envelope ; the next `schedule next` returns Mode
      | EscalateBuild and Model Opus ; a second escalate within the iter window is refused per R4 {per_iter_escalation_cap}
    success.j6_replan_request:
      | `cli/tests/r24_j6_replan_test.rs` exercises {strategize_trigger} ; `mast loop event replan-request` causes the next `schedule next` to return Mode Strategize regardless of
      | cadence
    success.j7_reopen_cap:
      | `cli/tests/r24_j7_reopen_cap_test.rs` exercises {reopen_cap} ; two `Reopen` events for the same work_unit cause subsequent `schedule next` to mark the work-unit Skipped ;
      | {dashboard_snapshot} `reopens_near_cap` reflects rules at exactly one
    success.j8_watch_attach:
      | `cli/tests/r24_j8_watch_attach_test.rs` exercises {event_stream} ; `mast loop watch --since <event-id>` emits all envelopes after that id in monotonic order ; `--follow`
      | blocks until `SessionStop` ; does NOT take the writer lock
    success.j9_concurrent_refused:
      | `cli/tests/r24_j9_concurrent_test.rs` exercises R13 {single_writer_lock} ; two concurrent `mast loop run` against the same {loop_state_dir} ; the second exits user-error
      | with diagnostic naming the holding PID
    success.j10_transcripts_preserved:
      | `cli/tests/r24_j10_transcripts_test.rs` exercises {transcript_dir} layout ; each iter writes `<sid>/iter-NN.{txt,json}` ; content is preserved across compact-mode iters
    success.j11_skill_activation:
      | `cli/tests/r24_j11_skill_activation_test.rs` exercises the {singular_skill} activation gate ; a `claude -p` invocation receiving an `<ralph-context .../>` block on stdin
      | loads the skill ; absent the block the skill does NOT activate
    success.j12_preflight_malformed:
      | `cli/tests/r24_j12_preflight_test.rs` exercises R21 ; a malformed `<ralph-context .../>` block exits preflight-failed before any runner invocation

Rule R25 [retired]
  Given multiple writers may append to {events_jsonl} concurrently -- `mast loop run` , `mast loop event` , and `mast loop schedule add` from external shells
  Then writers MUST serialize through {events_lock_file} and no writer MAY cache `event_id` allocation across appends
    MUST writer_flock_required:
      | every code path that appends to {events_jsonl} (the `run` loop body , every `mast loop event` subcommand , and `mast loop schedule add`) MUST acquire {events_lock_file} via
      | `fs2::FileExt::lock_exclusive` for the duration of the (read_max_event_id , append) critical section ; the lock is distinct from {loop_lock_file} which remains the
      | single-runner gate per R13
    MUST runner_no_event_id_cache:
      | `mast loop run` MUST NOT cache `next_id` across appends ; it MUST re-derive `event_id` from {events_jsonl} under {events_lock_file} immediately before every append ; the
      | existing in-memory `next_id` cache at cli/src/loop_cmd.rs is removed ; this enforces the "monotonic per-session counter" invariant declared by {event_log}
    MUST stale_session_writer_refused:
      | every external writer (every `mast loop event` subcommand and `mast loop schedule add`) MUST , after taking {events_lock_file} , read {loop_lock_file}'s recorded PID ,
      | probe liveness via `kill(pid , 0)` (Unix) , and refuse with the user-error exit code per cli-api-contract R7 if the PID is gone or {loop_lock_file} is absent ; an explicit
      | `--force-stale` flag overrides the refusal and emits a {stale_write_forced_event} for the audit trail ; the liveness check is `cfg(unix)` only -- Windows builds rely on
      | {loop_lock_file}'s file-handle invalidation per `fs2`
    MUST session_json_cleanup_on_graceful_exit:
      | `mast loop run` MUST delete `session.json` under {loop_state_dir} on every exit path that emits `SessionStop` (max-iter reached , {complete_sentinel} terminate ,
      | {dry_run_flag} completion , {operator_abort_event} consumption) ; crashes leave `session.json` in place ; recovery requires `--force-stale` per stale_session_writer_refused
    success.concurrent_event_safe:
      | a fixture that spawns 32 concurrent `mast loop event steering` processes against an active session produces 32 events in {events_jsonl} with strictly monotonic , contiguous
      | `event_id` values and zero duplicates ; verified in `cli/tests/r25_concurrent_event_safe_test.rs`
    success.event_id_monotonic_under_external_writers:
      | a fixture that interleaves `mast loop run` appends with external `mast loop event steering` appends produces an {events_jsonl} whose `event_id` sequence is strictly
      | monotonic per session_id ; verified in `cli/tests/r25_event_id_monotonic_test.rs`
    success.stale_session_refused:
      | a fixture that kills the runner with `SIGKILL` (leaving `session.json` and a stale {loop_lock_file} on disk) , then invokes `mast loop event steering --reason test` , exits
      | with the user-error exit code with a "stale session" diagnostic and appends nothing to {events_jsonl} ; the same invocation with `--force-stale --reason test` succeeds and
      | emits a {stale_write_forced_event} ; verified in `cli/tests/r25_stale_session_test.rs`
    success.session_json_removed_on_clean_exit:
      | a 3-iter `mast loop run --dry-run` leaves {events_jsonl} and the {transcript_dir} populated but `session.json` removed ; verified in
      | `cli/tests/r25_session_json_cleanup_test.rs`
    invariant.events_lock_distinct:
      | {events_lock_file} and {loop_lock_file} MUST remain distinct files under {loop_state_dir} ; the writer-serialization lock and the single-runner gate are different
      | invariants and conflating them resurrects the runner-vs-external-writer race that R25 closes

Rule R26 [retired]
  Given an operator wants to pause , resume , or abort a running mast loop session from outside
  Then the `mast loop event` subcommand tree MUST expose three operator-directive kinds whose envelopes are consumed by `mast loop run` at well-defined points
    MUST operator_kinds_added:
      | the `mast loop event` subcommand tree MUST gain `pause [--reason <text>]` , `resume [--reason <text>]` , and `abort [--reason <text>]` leaves emitting
      | {operator_pause_event} , {operator_resume_event} , and {operator_abort_event} respectively ; all three subject to the R25 writer_flock_required serialization and
      | stale_session_writer_refused liveness check
    MUST pause_blocks_next_iter:
      | the R21 preflight MUST treat an unmatched {operator_pause_event} (the most recent operator-directive event with no later {operator_resume_event}) as a preflight failure ;
      | `mast loop run` emits a `PreflightFailed` event with `check = "operator_pause"` and refuses to advance the next iter ; subsequent `mast loop run` invocations against the
      | same session likewise refuse until an {operator_resume_event} is appended
    MUST abort_terminates_at_boundary:
      | at the next iter boundary `mast loop run` MUST consume the most recent {operator_abort_event} , emit `SessionStop` , release {loop_lock_file} , delete `session.json` per
      | R25 session_json_cleanup_on_graceful_exit , and exit with the success exit code per cli-api-contract R7 ; mid-iter aborts are deferred to the boundary so the in-flight
      | runner can finish cleanly
    MUST event_stream_documents_kinds:
      | the {event_stream} contract documentation MUST enumerate the three new event variants alongside the existing closed set so non-Claude harnesses consuming `mast loop watch`
      | can decode them
    success.pause_blocks_next_iter:
      | a fixture invokes `mast loop event pause --reason "human break"` mid-session ; the next iter's preflight emits `PreflightFailed` citing `operator_pause` and `mast loop run`
      | exits with the user-error exit code ; a subsequent `mast loop event resume --reason "back"` followed by `mast loop run --resume <sid>` advances normally ; verified in
      | `cli/tests/r26_pause_resume_test.rs`
    success.abort_terminates:
      | a fixture invokes `mast loop event abort --reason "stop now"` mid-session ; within one iter boundary `mast loop run` emits `SessionStop` , releases {loop_lock_file} ,
      | removes `session.json` , and exits with the success code ; verified in `cli/tests/r26_abort_test.rs`
    success.kinds_visible_in_watch:
      | a fixture appends one each of the three new events ; `mast loop watch --no-follow` emits `OperatorPause` , `OperatorResume` , and `OperatorAbort` envelopes with all
      | required fields per {event_stream} ; verified in `cli/tests/r26_watch_operator_kinds_test.rs`

Rule R27 [retired]
  Given `mast loop run` has reached an exit condition that would emit `SessionStop` due to `max_iter` ceiling reached or {complete_sentinel} match
  Then
    | the runner MUST schedule exactly one off-budget terminal Inspect iter covering all graduations since the most recent prior `Inspect` or `Strategize` event before emitting
    | `SessionStop` , unless that drain would inspect zero new graduations
    MUST terminal_inspect_triggers:
      | terminal inspect MUST run when {precedence_cascade} would return `None` due to `max_iter` reached AND when {complete_sentinel} fires per R2 sentinel_detection ; terminal
      | inspect MUST NOT run on {operator_abort_event} consumption per R26 , on {stuck_streak} ceiling per R2 , on {preflight_failed_event} per R21 , or on {gate_violation_event}
      | per R20 ; on those exit paths the runner emits `SessionStop` directly
    MUST off_budget_iter:
      | terminal inspect counts as off-budget in the same sense as {iter_zero_kickoff} -- it does NOT count against `max_iter` and does NOT advance any cadence counter ; the runner
      | increments `iter` by one to give the entry a unique value but the cascade consults {terminal_inspect_scheduled_event} (not the iter ceiling) to decide whether to emit it
    MUST single_shot_guard:
      | before scheduling , the runner MUST scan {events_jsonl} for an existing {terminal_inspect_scheduled_event} since the current session's `SessionStart` ; if present , the
      | runner MUST NOT schedule another terminal inspect ; it emits `SessionStop` directly ; this prevents infinite re-trigger on resumed sessions and on replayed exit conditions
    MUST skip_when_empty:
      | if no `Graduate` event exists in {events_jsonl} after the most recent `Inspect` or `Strategize` event , the terminal inspect is skipped -- there is nothing for the
      | inspector to audit ; the runner emits `SessionStop` directly without scheduling a terminal inspect
    MUST sentinel_exempt:
      | terminal-inspect mode is exempt from R2 sentinel_detection ; the runner does NOT scan the terminal-inspect runner's `raw_stdout` for {complete_sentinel} and does NOT emit
      | `PendingEscalation` from a terminal-inspect iter ; the loop is already terminating
    MUST cadence_no_recurse:
      | after the terminal-inspect iter's `IterEnd` the runner MUST emit `SessionStop` unconditionally ; the cascade MUST NOT re-evaluate compact-cadence , inspect-cadence ,
      | curate-cadence , {pending_escalation} , or {strategize_trigger} for the post-drain iter ; this closes the recursion door even if a steering note or replan request was filed
      | during the terminal inspect
    MUST event_envelope:
      | before invoking the terminal-inspect runner the runner MUST append {terminal_inspect_scheduled_event} to {events_jsonl} carrying the `trigger` value ; after the runner
      | returns the runner appends the standard `IterEnd` followed by `SessionStop` ; both appends are subject to R25 writer_flock_required serialization
    success.terminal_inspect_runs_on_max_iter:
      | a fixture that runs `mast loop run --max-iter 5` against a session where iter 4 graduated something but iter 5 did not graduate produces , in order , an `IterEnd` for iter
      | 5 , a {terminal_inspect_scheduled_event} with `trigger = "max_iter"` , one Inspect iter covering iter 4's graduation , an `IterEnd` for the inspect , then `SessionStop` ;
      | verified in `cli/tests/r27_terminal_inspect_max_iter_test.rs`
    success.terminal_inspect_runs_on_sentinel:
      | a fixture that triggers {complete_sentinel} match in iter 5 produces a {terminal_inspect_scheduled_event} with `trigger = "complete_sentinel"` and one Inspect iter before
      | `SessionStop` ; verified in `cli/tests/r27_terminal_inspect_sentinel_test.rs`
    success.terminal_inspect_skipped_on_abort:
      | a fixture that triggers {operator_abort_event} consumption produces `SessionStop` directly with no {terminal_inspect_scheduled_event} ; verified in
      | `cli/tests/r27_terminal_inspect_abort_skip_test.rs`
    success.terminal_inspect_single_shot:
      | a fixture with an existing {terminal_inspect_scheduled_event} in {events_jsonl} (simulating a resumed session that already drained) produces `SessionStop` directly with no
      | second drain , even if `max_iter` is again reached ; verified in `cli/tests/r27_terminal_inspect_single_shot_test.rs`
    success.terminal_inspect_skipped_when_empty:
      | a fixture where the most recent event before exit is an `Inspect` (no `Graduate` events since) produces `SessionStop` directly with no terminal-inspect drain ; verified in
      | `cli/tests/r27_terminal_inspect_empty_skip_test.rs`
    invariant.no_recursive_drain:
      | after emitting {terminal_inspect_scheduled_event} the runner schedules at most one Inspect iter and then exits ; the cascade MUST NOT re-evaluate any cadence arm or trigger
      | arm for the post-drain iter ; this is the single-shot guarantee that prevents the infinite-loop failure mode terminal inspect was added to enable

Rule R28 [retired]
  Given a `Mode::Build` iter has just emitted `IterEnd` AND {queue_drained_predicate} holds for that iter
  Then
    | `mast loop run` MUST treat the condition as a synthesized completion equivalent to a {complete_sentinel} match , emit `SessionStop` immediately , release {loop_lock_file} ,
    | delete `session.json` per R25 session_json_cleanup_on_graceful_exit , and exit with the success exit code per cli-api-contract R7 -- without spawning another runner
    | invocation and without waiting for {stuck_streak} to climb to `config.stuck_limit`
    MUST predicate_check_after_build_iterend:
      | `mast loop run` MUST evaluate {queue_drained_predicate} after every `Mode::Build` iter's `IterEnd` ; the evaluation MUST NOT run for `Inspect` , `Curate` , `Compact` ,
      | `EscalateBuild` , `Strategize` , or any onboard-mode iter -- those modes do not graduate work and their `IterEnd` does not constitute a productive-build attempt
    MUST mode_build_only:
      | the trigger is restricted to `Mode::Build` because only build iters are expected to graduate work-units ; cadence-mode iters legitimately produce no `Graduate` and the
      | queue may legitimately be empty during onboard or strategize phases without indicating completion
    MUST drain_terminates_success:
      | when {queue_drained_predicate} holds the runner MUST exit with the success exit code identifying the same outcome as a {complete_sentinel} match -- the work-unit set has
      | been exhausted ; downstream consumers (CI , reporting tools) MUST NOT distinguish queue-drained termination from sentinel-driven termination at the exit-code level
    MUST graduate_window_scan:
      | the "no `Graduate` event between `IterStart` and `IterEnd`" half of {queue_drained_predicate} is evaluated by scanning {events_jsonl} for `Graduate` envelopes whose `iter`
      | field equals the just-completed iter's iter number ; the scan MUST NOT depend on the in-memory state derived earlier in the iter and MUST NOT skip events appended by
      | sub-process writers (per R25 writer_flock_required ordering) ; this catches the race where sonnet's `mast loop event graduate` from the inner runner subprocess appends the
      | `Graduate` after the runner's last cached state read
    MUST pending_count_via_inspect_api:
      | the "pending == 0" half of {queue_drained_predicate} is computed via the same code path as `mast list pending --count <spec>` (the existing inspect API) ; the runner MUST
      | NOT shell out to itself to compute this -- the in-process inspect call avoids fork overhead and avoids any race against a concurrent `mast spec write` the operator may have
      | made
    MUST interaction_with_terminal_inspect:
      | when {queue_drained_predicate} fires AND R27 terminal_inspect_triggers would also fire (because at least one Graduate exists since the most recent prior `Inspect` or
      | `Strategize` event) , R27 wins -- the runner schedules the terminal-inspect iter first , then emits `SessionStop` ; this preserves the audit pass on the final batch of
      | graduations
    success.empty_build_terminates:
      | a fixture that runs `mast loop run --spec <id>` against a corpus where the build iter graduates the only remaining work-unit (queue depth goes from 1 to 0 in a single iter)
      | , then runs the next build iter where the queue is empty and produces no graduation , exits with the success exit code via `SessionStop` after that empty iter -- without
      | escalation , without stuck_streak climb , without waiting for `max_iter` ; verified in `cli/tests/r28_empty_build_terminates_test.rs`
    success.cadence_iter_does_not_terminate:
      | a fixture where pending == 0 but the just-completed iter was `Mode::Inspect` (or `Curate` or `Compact`) does NOT terminate ; the loop continues to the next cascade arm ;
      | verified in `cli/tests/r28_cadence_iter_does_not_terminate_test.rs`
    success.graduation_in_iter_does_not_terminate:
      | a fixture where pending becomes 0 mid-iter (sonnet graduates the last work-unit) and the iter's `Graduate` event is present does NOT terminate via R28 -- instead the
      | standard {complete_sentinel} match path takes over per R2 ; R28 only fires on the *next* build iter ; verified in
      | `cli/tests/r28_graduation_in_iter_does_not_terminate_test.rs`
    success.terminal_inspect_runs_first:
      | a fixture where R27 terminal_inspect_triggers and R28 {queue_drained_predicate} both hold produces , in order , a {terminal_inspect_scheduled_event} , an Inspect iter , an
      | `IterEnd` , then `SessionStop` -- the terminal inspect happens before R28's drain-terminate ; verified in `cli/tests/r28_terminal_inspect_precedence_test.rs`
    success.session_json_removed_on_drain:
      | after R28 drain-termination , `session.json` is removed from {loop_state_dir} per R25 session_json_cleanup_on_graceful_exit ; verified in
      | `cli/tests/r28_session_json_cleanup_test.rs`
    invariant.no_token_burn_on_drain:
      | when {queue_drained_predicate} fires the runner MUST NOT spawn another runner invocation ; the empty-build iter that triggered detection is the LAST iter that consumes
      | claude tokens for this session
