spec: spec-access-enforcement
title: PreToolUse hook enforcement and CLI-mediated spec access skill files
status: pending
version: 1

uses { component:PreToolUseHook, component:Plugin } from agent-experience

Targets
  $spec_skill @file=plugins/mast/skills/spec/SKILL.md
  $hooks @file=plugins/mast/hooks/hooks.json

Depends on
  cli-api-contract >= 1
  claude-code >= 1
  spec-access >= 1

Define
  read_hook: a PreToolUse hook in $hooks that blocks the Read tool when the file path ends in `.mspec` and directs the agent to use the /mast:spec skill
  write_hook: a PreToolUse hook in $hooks that blocks the Write , Edit , and MultiEdit tools when the file path ends in `.mspec` and directs the agent to use the /mast:spec skill
  unified_spec_skill:
    | a Claude Code skill at $spec_skill that instructs the agent to use the spec read , write , create , and patch operations contracted by spec-access with appropriate
    | augmentations instead of reading or writing `.mspec` files directly ; this skill consolidates the former separate spec-read , spec-write , and spec-patch skills into a single
    | entry point

Boundary
  in:
    | the {read_hook} and {write_hook} enforcement in $hooks ; the {unified_spec_skill} agent guidance as the single skill file that instructs agents to prefer CLI-mediated access
    | for all spec operations
  out:
    | the CLI surface for spec CRUD itself , contracted by spec-access and cli-api-contract ; the substantive in-memory validation pipeline owned by spec-access ; user-level Claude
    | Code settings ; the PreToolUse hook worker binary itself , contracted by agent-onboarding

Invariant I1.enforcement_at_tooling [active]
  | the hooks enforce CLI-mediated spec access at the tooling layer ; an agent attempting direct Read , Write , Edit , or MultiEdit on a `.mspec` file is blocked before the tool
  | call completes

Rule R1 [pending]
  Cites agent-onboarding.R5
  Given the project enforces CLI-mediated spec access for AI agents
  Then $hooks MUST include {read_hook} and {write_hook} that block direct `.mspec` file access
    MUST read_hook_trigger: a PreToolUse hook with matcher `Read` fires before every Read tool invocation
    MUST read_hook_filter:
      | the hook reads the harness PreToolUse JSON payload on stdin and inspects `tool_input.file_path` to check whether the target path ends in `.mspec` ; the suffix check is
      | exact-suffix , not substring
    MUST read_hook_block: if the file is `.mspec` the hook exits non-zero with a message directing the agent to use the /mast:spec skill
    MUST write_hook_trigger: a PreToolUse hook with matcher `Write|Edit|MultiEdit` fires before every Write , Edit , or MultiEdit tool invocation
    MUST write_hook_filter:
      | the hook reads the harness PreToolUse JSON payload on stdin and inspects `tool_input.file_path` to check whether the target path ends in `.mspec` ; the suffix check is
      | exact-suffix , not substring
    MUST write_hook_block: if the file is `.mspec` the hook exits non-zero with a message directing the agent to use the /mast:spec skill
    MUST fail_closed:
      | the hook fails CLOSED on a malformed payload ; an empty stdin , an over-1-MiB payload , or unparseable JSON exits non-zero (blocking the tool call) rather than allowing it
      | ; a payload with no `tool_input.file_path` or a non-`.mspec` path exits 0 (allow)
    SHOULD no_false_positives: the hooks do not fire on non-`.mspec` files such as `.go` , `.yml` , or `.md`
    success.redirect:
      | an agent attempting to Read a `.mspec` file is blocked (exit 2) and sees the stderr message `Direct Read of <path> is blocked. Use /mast:spec (runs mast spec read)` ; the
      | edit hook surfaces the parallel `Direct Write/Edit of <path> is blocked. Use /mast:spec` message
    invariant.enforcement: the hooks enforce {invariant.enforcement_at_tooling} at the tooling layer

Rule R2 [pending]
  Given an agent needs guidance on reading , writing , or patching specs through the CLI
  Then {unified_spec_skill} at $spec_skill instructs the agent to use the spec read , write , create , and patch operations contracted by spec-access with appropriate augmentations
    MUST explain_read: the skill documents the read operation and its augmentation flags as contracted by cli-api-contract and per-namespace CLI specs
    MUST default_augmentation:
      | the skill explains that inbound relationships are included by default and documents how to suppress them per cli-api-contract and per-namespace CLI specs
    MUST explain_write: the skill documents the write and create operations as contracted by cli-api-contract and per-namespace CLI specs
    MUST explain_patch: the skill documents the nested patch subtree (rule and boundary subcommands) as contracted by cli-api-contract R16 and spec-access R10 nested_subtree
    MUST stdin_pattern: the skill documents the input convention for supplying replacement content as contracted by cli-api-contract R6 and per-namespace CLI specs
    MUST validation_guarantee: the skill explains that write and patch operations validate and format content before writing so the agent does not need to run formatting separately
    MUST error_handling:
      | the skill instructs the agent to read stderr diagnostics on a non-zero exit and fix the content before retrying ; on any failure the file on disk is byte-identical to its
      | pre-operation state
    MUST no_direct_access:
      | the skill states that direct Read , Edit , and Write of `.mspec` files is blocked by {read_hook} and {write_hook} and explains why CLI-mediated access is preferred
    MUST bracket_caveat:
      | the skill documents that the literal square-bracket characters are reserved for rule status chips on Rule headers ; rule body text (Given, When, Then), constraint values,
      | and open-marker text MUST NOT contain raw square brackets ; agents referencing rule lifecycle within those contexts use prose such as "active-chipped rule" or "rule with
      | chip new" rather than the bracket-chip notation
    MUST confirm_destructive: the skill documents that `rule remove` and `boundary remove` are destructive and require `--confirm` per cli-api-contract R13
    success.agent_uses_cli: an agent invoking /mast:spec follows the skill and runs CLI operations instead of using direct Read , Edit , or Write tools on `.mspec` files
    open: per-namespace CLI specs for spec CRUD pending
