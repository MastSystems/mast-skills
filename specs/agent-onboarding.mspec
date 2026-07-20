spec: agent-onboarding
title: Agent onboarding: harness skill installation and PreToolUse hook worker for CLI-mediated spec access
status: active
version: 1
archetype: process

uses { component:AgentOnboarding } from agent-experience

References
  $main_wiring @file=cmd/mast/src/main.rs#main

Targets
  $init_cmd @file=cli/src/init.rs
  $merge_hooks @file=cli/src/init.rs#merge_claude_hooks
  $ensure_hook @file=cli/src/init.rs#ensure_hook_entry
  $hook_cmd @file=cli/src/hook.rs

Depends on
  spec-access >= 1
  cmd-mast-entrypoint >= 1
  cli-api-contract >= 1

Define
  init_claude_cmd:
    | the agent-init operation at $init_cmd that installs PreToolUse hook entries into a consumer repository at [dir]/.claude/ ; defaults [dir] to "." ; the surface by which this
    | operation is invoked is contracted by cli-api-contract and per-namespace CLI specs
  block_mspec_hook:
    | the PreToolUse worker operation at $hook_cmd that the agent harness invokes ; it reads a PreToolUse JSON payload from stdin and exits 2 with a skill-nudge stderr message when
    | tool_input.file_path ends in .mspec , otherwise exits 0 ; the surface (subcommand placement, op-selection arity) is contracted by cli-api-contract and per-namespace CLI specs
    | ; cli-api-contract R12 names the two visible-to-harness subcommands as agent hook read and agent hook edit
  claude_settings_merge:
    | the behavior of {init_claude_cmd} when updating a consumer repository's `.claude/settings.json` ; existing top-level keys (such as `permissions` and unrelated PreToolUse
    | matchers) are preserved , and the mast hook entries are deduped by their exact command string so re-runs do not duplicate them
  pretooluse_matchers:
    | the two PreToolUse hook entries installed by {init_claude_cmd} ; one entry's matcher is "Read" and runs the hook worker in read mode ; the other's matcher is
    | "Write|Edit|MultiEdit" and runs the hook worker in edit mode ; the exact command strings are contracted by cli-api-contract and per-namespace CLI specs
  idempotent_init:
    | the property that re-running {init_claude_cmd} without --force is a no-op when both {pretooluse_matchers} entries are already present , exiting 0 with "unchanged" status on
    | each artifact
  force_flag:
    | an opt-in mode on {init_claude_cmd} that re-applies hook merging unconditionally ; hook merging is always deduped regardless ; the surface flag is contracted by
    | cli-api-contract and per-namespace CLI specs
  malformed_settings_safety:
    | the requirement that when `.claude/settings.json` contains invalid JSON , {init_claude_cmd} exits 1 with a parse-error diagnostic on stderr and leaves the on-disk file
    | untouched so the user can repair it manually
  block_mspec_exit_two:
    | the contract that {block_mspec_hook} exits 2 for blocked paths ; Claude Code interprets exit 2 as "block this tool call and surface the stderr message to the agent"
  permissive_hook_inputs:
    | the requirement that {block_mspec_hook} does not take tool access away on empty stdin or malformed JSON ; it exits 0 (with a "parse payload" diagnostic to stderr for
    | malformed JSON) so hook wiring errors fail open , not closed
  binary_wiring: the requirement that $main_wiring attaches {init_claude_cmd} and {block_mspec_hook} to the binary's command tree at the placement contracted by cli-api-contract

Boundary
  in:
    | {init_claude_cmd} and {block_mspec_hook} as the two net-new commands ; {claude_settings_merge} semantics including dedup by command string and preservation of unrelated keys
    | ; {pretooluse_matchers} as the concrete hook entries installed ; {idempotent_init} and {force_flag} semantics ; {malformed_settings_safety} and {permissive_hook_inputs}
    | fail-open behaviors ; {block_mspec_exit_two} contract ; {binary_wiring} at $main_wiring
  out:
    | the substantive content of the spec-read and spec-write skills themselves , which is owned by the spec-access spec and distributed via the claude-plugin ; user-level Claude
    | Code settings under `~/.claude/` ; scaffolding an `mspec.schema` in the consumer repository ; onboarding bundles for agent frontends other than Claude Code ; the placement of
    | {init_claude_cmd} and {block_mspec_hook} in the command tree, the visible-vs-hidden distinction, and per-flag surface, all contracted by cli-api-contract and per-namespace
    | CLI specs

Invariant I1.fail_open_hook [active]
  {block_mspec_hook} never exits 1 for a well-formed payload ; malformed or empty stdin is treated as exit 0 so tool calls proceed rather than failing closed

Invariant I2.no_silent_overwrite [active]
  {init_claude_cmd} never silently overwrites `.claude/settings.json` when it cannot parse the existing file

Rule R1 [active $init_cmd]
  Given an agent or contributor invokes {init_claude_cmd} in a target directory
  Then {init_claude_cmd} MUST merge {pretooluse_matchers} under the target directory's `.claude/`
    MUST hook_read_entry:
      | the target directory's `.claude/settings.json` contains a PreToolUse entry whose matcher is "Read" and whose command invokes the hook worker in read mode ; the exact
      | command string is contracted by cli-api-contract and per-namespace CLI specs
    MUST hook_edit_entry:
      | the target directory's `.claude/settings.json` contains a PreToolUse entry whose matcher is "Write|Edit|MultiEdit" and whose command invokes the hook worker in edit mode ;
      | the exact command string is contracted by cli-api-contract and per-namespace CLI specs
    success.default_dir: invoking the init operation with no argument installs into the current directory's `.claude/`

Rule R2 [active $merge_hooks]
  Given a consumer repository already contains `.claude/settings.json` with unrelated hooks and permissions
  Then {claude_settings_merge} MUST preserve the existing content and only append missing mast entries
    MUST preserve_permissions: a top-level `permissions` block present before the run is byte-equivalent after the run
    MUST preserve_other_matchers: PreToolUse entries whose matcher is not `Read` or `Write|Edit|MultiEdit` are left untouched
    MUST dedup_by_command: a matching (matcher , command) PreToolUse entry is not duplicated on re-run ; $ensure_hook checks for an existing command match before appending
    success.third_party_hook_intact: a pre-existing `Bash` PreToolUse hook still appears in settings.json after the init operation runs

Rule R3 [active $init_cmd]
  Given {init_claude_cmd} has already been run
  Then {idempotent_init} MUST hold ; re-running without {force_flag} rewrites nothing and reports "unchanged" for each artifact
    MUST no_settings_rewrite: when both {pretooluse_matchers} entries are already present , $merge_hooks does not write settings.json
    success.byte_stable_rerun:
      | a second run leaves settings.json byte-identical to the first and $merge_hooks returns the `unchanged` verdict, printing the literal "unchanged" status line

Rule R4 [active $init_cmd]
  Given `.claude/settings.json` exists but contains invalid JSON
  Then {malformed_settings_safety} MUST hold ; {init_claude_cmd} exits 1 with a parse-error diagnostic and leaves the malformed file untouched
    MUST parse_error_to_stderr: the stderr diagnostic contains the word "parse" so the user can identify the cause
    MUST file_unchanged: the malformed file bytes after the failed run equal the bytes before the run
    invariant.no_silent_overwrite: a malformed settings.json is never replaced with a fresh mast-managed file

Rule R5 [active $hook_cmd]
  Given the agent harness invokes {block_mspec_hook} as a PreToolUse worker with a JSON payload on stdin
  Then the command MUST honor {block_mspec_exit_two} for `.mspec` paths and {permissive_hook_inputs} otherwise
    MUST block_on_mspec_read:
      | when tool_input.file_path ends in `.mspec` and the worker is in read mode , exit 2 with a stderr message referencing the spec-read skill and the blocked path
    MUST block_on_mspec_edit:
      | when tool_input.file_path ends in `.mspec` and the worker is in edit mode , exit 2 with a stderr message referencing the spec-write skill and the blocked path
    MUST allow_non_mspec: when the file path does not end in `.mspec` , exit 0 with empty stderr
    MUST permissive_on_empty: empty stdin exits 0 so a missing payload does not revoke tool access
    MUST permissive_on_malformed: malformed JSON exits 0 with a "parse payload" stderr diagnostic so hook wiring errors fail open , not closed
    MUST invalid_mode_fails: an unrecognized mode value exits 1 ; a missing mode is rejected before stdin is read

Rule R7 [pending]
  Given the standalone `mast` binary is built from $main_wiring
  Then {binary_wiring} MUST hold ; {init_claude_cmd} and {block_mspec_hook} are attached to the binary's command tree at the placement contracted by cli-api-contract
    MUST init_attached: $main_wiring attaches {init_claude_cmd} to the binary command tree at the placement contracted by cli-api-contract
    MUST hook_attached: $main_wiring attaches {block_mspec_hook} to the binary command tree at the placement contracted by cli-api-contract
    success.install_workflow:
      | a fresh install of the `mast` binary followed by invocation of {init_claude_cmd} in another repo produces a working hook-blocking workflow without any mast-spec source
      | checkout
    open: whether {init_claude_cmd} grows a user-level mode that writes to `~/.claude/` for user-level installation in addition to the current project-level install
    open: per-namespace CLI specs for the agent namespace are still pending; the `agent init` surface is currently DEPRECATED in favor of the Claude Code plugin at plugins/mast/
