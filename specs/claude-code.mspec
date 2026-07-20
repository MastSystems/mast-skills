spec: claude-code
title: Claude Code configuration and CI integration
status: active
version: 2

References
  $agents_md @file=AGENTS.md
  $claude_md @file=CLAUDE.md
  $setup_sh @file=.claude/setup.sh

Targets
  $settings @file=.claude/settings.json

Depends on
  ci-gates >= 1

Define
  project_settings:
    | the checked-in file $settings that configures Claude Code hooks for all contributors ; today it declares exactly one `SessionStart` hook that runs $setup_sh , and no other
    | hook category
  claude_md_delegation:
    | the pattern where $claude_md contains `@AGENTS.md` and `@docs/TYPE_SYSTEMS_REFLEXES.md` directives , deferring agent guidance to the comprehensive $agents_md file and
    | design-reflex documentation rather than duplicating content
  per_package_agents:
    | the convention that packages `lang/` , `lint/` , `inspect/` , and `store/` each maintain their own `AGENTS.md` file referenced from $agents_md for package-specific guidance
  session_start_probe:
    | the `SessionStart` hook in $settings that runs $setup_sh , the sole hook category $settings declares ; the spec-access PreToolUse guard is NOT here -- it ships in the mast
    | plugin (`plugins/mast/hooks/hooks.json`) , owned by spec-access-enforcement and claude-plugin
  agents_md_additions:
    | the five additions to $agents_md derived from friction analysis: commit workflow , action-over-clarification , autonomous loop advancement , the CI verification checklist ,
    | and testing philosophy
  commit_workflow_guidance:
    | the directive that when asked to commit Claude commits all changes without asking for confirmation unless there are untracked files that appear unrelated to the task
  action_bias_guidance:
    | the directive that when exploring a codebase or answering research questions Claude uses subagents to explore rather than asking clarifying questions , biasing toward action
    | over clarification
  loop_advancement_guidance:
    | the directive that when running autonomous loops with a progress file Claude must actually advance to the next task after completing one and never declare DONE without
    | checking if remaining tasks exist
  ci_verification_checklist:
    | the directive that for CI workflow changes Claude must verify GITHUB_TOKEN has required permissions , git operations work in CI detached HEAD state , and if-condition logic
    | is correct , and must push CI fixes as single atomic commits to minimize fix cycles
  testing_philosophy:
    | the directive that for E2E and integration tests Claude uses real backend logic with fakes at external boundaries instead of seeded or mocked data and never uses substring
    | matching when exact matching is needed
  loop_scope_guard:
    | the constraints on autonomous loop workflows requiring concrete done-when verification , stall detection after two iterations without progress , and a soft limit of ten files
    | touched per task

Boundary
  in:
    | the settings in $settings including the {session_start_probe} ; the $claude_md to $agents_md delegation pattern and {per_package_agents} convention ; {agents_md_additions}
    | derived from friction analysis ; {loop_scope_guard} constraints for autonomous workflows
  out:
    | user-level settings (model , plugins , status line , voice) not checked in ; custom user skills ; the PreToolUse spec-access guard and plugin packaging , owned by
    | spec-access-enforcement and claude-plugin ; the content of $agents_md and per-package AGENTS.md beyond the delegation pattern and {agents_md_additions} ; MCP server configs ;
    | keybindings ; GitHub Actions CI workflow configuration owned by ci-gates

Compliance mast-governance
  certified: yes

Invariant I1.sole_config_file [active]
  $settings is the sole project-level Claude Code configuration file checked into the repository

Invariant I2.claude_md_delegation [active]
  $claude_md delegates agent guidance to $agents_md via directives without adding inline content

Invariant I3.spec_first_evolution [active]
  Claude Code configuration evolves based on periodic review of usage insights , with proposed improvements entering this spec as new rules before implementation

Rule R2 [active $claude_md $agents_md]
  Given a contributor or AI agent opens the repository
  Then $claude_md MUST contain directives that delegate all guidance to $agents_md and design-reflex documentation
    MUST delegation_directives: the file $claude_md consists of `@AGENTS.md` and `@docs/TYPE_SYSTEMS_REFLEXES.md` directives
    MUST agents_structure: $agents_md documents the repository layout , per-package AGENTS.md references , tooling commands , commit conventions , and anti-patterns
    MUST package_agents: the packages `lang/` , `lint/` , `inspect/` , and `store/` each have their own `AGENTS.md` referenced from the layout table in $agents_md
    success.delegation_resolves: an AI agent reading $claude_md is directed to $agents_md which contains all necessary project context
    invariant.no_inline_guidance: $claude_md does not contain inline instructions , definitions , or rules beyond the delegation directives

Rule R6 [active $settings $setup_sh]
  Given the repository defines project-level Claude Code configuration
  Then $settings MUST be the only Claude Code configuration file checked into the repository , declaring only the {session_start_probe}
    MUST no_mcp: the project settings do not configure MCP servers
    MUST settings_location: the configuration file resides at `.claude/settings.json`
    MUST session_start_only:
      | the `hooks` block in $settings declares a single `SessionStart` hook running $setup_sh and no `PreToolUse` guard ; the spec-access guard ships in the plugin , not here
    SHOULD controlled_additions: any hook or skill added to the `.claude/` directory is specified by a rule in this spec and not introduced ad hoc
    success.minimal_footprint:
      | the `.claude/` directory contains only `settings.json` , `setup.sh` , and the `skills/` directory ; `settings.json` declares exactly one `SessionStart` hook
    invariant.user_config_excluded: user-level settings at `~/.claude/settings.json` are not checked into the repository and are not specified by this spec

Rule R7 [active $agents_md]
  Given recurring friction patterns have been identified across Claude Code sessions
  Then $agents_md MUST be augmented with {agents_md_additions} covering five directives derived from the highest-frequency friction sources
    MUST commit_directive:
      | $agents_md includes {commit_workflow_guidance} so that Claude commits all changes without asking for confirmation unless there are untracked files that appear unrelated
    MUST action_directive: $agents_md includes {action_bias_guidance} so that Claude uses subagents to explore rather than asking clarifying questions when researching a codebase
    MUST loop_directive:
      | $agents_md includes {loop_advancement_guidance} so that Claude advances to the next task after completing one and never declares DONE without checking for remaining tasks
    MUST ci_directive:
      | $agents_md includes {ci_verification_checklist} so that Claude verifies token permissions , detached HEAD state , and if-condition logic before pushing CI changes
    MUST testing_directive:
      | $agents_md includes {testing_philosophy} so that Claude uses real backend logic with fakes at external boundaries and uses exact matching over substring matching
    success.five_directives_present:
      | $agents_md contains the five directive sections -- "Commit without asking" , "Bias toward action" , "Autonomous loop advancement" , the "CI workflow changes" checklist ,
      | and the "Testing" real-backend-with-fakes rule
    invariant.agents_md_is_source: the directives are added to $agents_md and not to $claude_md which remains a delegation file
