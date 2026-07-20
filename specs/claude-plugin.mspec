spec: claude-plugin
title: Package mast skills and PreToolUse hooks as a Claude Code plugin distributed via a checked-in marketplace
status: active
version: 1
archetype: process

uses { component:Plugin, component:SkillSpec, component:PreToolUseHook, component:SubagentContract } from agent-experience

References
  $cargo_toml @file=Cargo.toml
  $cli_lint @file=cli/src/lint.rs#run_lint_ci
  $version_gate @file=cli/src/lint.rs#run_plugin_version_gate
  $init_cmd @file=cli/src/init.rs

Targets
  $marketplace_manifest @file=.claude-plugin/marketplace.json
  $plugin_manifest @file=plugins/mast/.claude-plugin/plugin.json
  $plugin_hooks @file=plugins/mast/hooks/hooks.json
  $plugin_shim @file=plugins/mast/bin/mast
  $plugin_version_pin @file=plugins/mast/.mast-version
  $plugin_skill_spec @file=plugins/mast/skills/spec/SKILL.md
  $plugin_skill_check @file=plugins/mast/skills/check/SKILL.md
  $plugin_skill_orient @file=plugins/mast/skills/orient/SKILL.md
  $plugin_skill_start @file=plugins/mast/skills/start/SKILL.md
  $plugin_skill_mine @file=plugins/mast/skills/mine/SKILL.md
  $plugin_skill_dag_plan @file=plugins/mast/skills/dag-plan/SKILL.md
  $plugin_skill_guide @file=plugins/mast/skills/guide/SKILL.md
  $plugin_agent_spec_author @file=plugins/mast/agents/spec-author.md
  $plugin_agent_spec_explorer @file=plugins/mast/agents/spec-explorer.md
  $plugin_agent_spec_red_team @file=plugins/mast/agents/spec-red-team.md
  $plugin_agent_spec_refactor @file=plugins/mast/agents/spec-refactor.md
  $release_please_config @file=release-please-config.json
  $project_settings @file=.claude/settings.json
  $agents_md @file=AGENTS.md
  $readme @file=README.md

Depends on
  agent-onboarding >= 1
  spec-access >= 1
  claude-code >= 1
  cli-api-contract >= 1
  release-conventions >= 1
  subagent-contract >= 1
  spec-access-enforcement >= 1

Define
  marketplace_manifest:
    | the file $marketplace_manifest at the repository root that catalogs the in-repo plugins per Claude Code's documented marketplace schema ; required top-level fields are `name`
    | (kebab-case) , `owner.name` , and `plugins` ; the sole entry's `name` is "mast" and `source` is the relative string "./plugins/mast"
  plugin_manifest:
    | the file $plugin_manifest that declares the plugin's identity per Claude Code's documented plugin schema ; required field is `name` (kebab-case , value "mast") ; this spec
    | additionally requires `version` , `description` , `author` , and `repository` populated so consumers can identify the plugin in `/plugin` listings
  plugin_root:
    | the directory `plugins/mast/` that is the install image consumers receive ; only `.claude-plugin/plugin.json` lives under `.claude-plugin/` ; `skills/` , `hooks/` , the
    | `agents/` directory containing {subagent-contract.packaged_agents} , and the `bin/` directory holding {shipped_shim} live at the plugin root per Claude Code's documented
    | plugin layout ; the `skill-reference/` directory ships the cited doctrine reference layer the v2 skills draw from ; the `commands/` directory remains unspecified at this time
  packaged_skills:
    | the SKILL.md files shipped under `plugins/mast/skills/` , a non-exhaustive set including $plugin_skill_spec , $plugin_skill_check , $plugin_skill_orient , $plugin_skill_start
    | , $plugin_skill_mine , $plugin_skill_dag_plan , and $plugin_skill_guide ; the set is open and more skills MAY be added under the same directory without amending this spec ,
    | provided each conforms to {namespaced_invocation} ; after {dogfood_migration} these are the single canonical copies and the sole skill distribution path ; per
    | {init_skill_decoupling} no SKILL.md content is embedded in the `mast` binary
  packaged_hooks:
    | the PreToolUse and SessionStart hook entries at $plugin_hooks ; PreToolUse matchers and exit semantics are byte-equivalent (modulo path differences) to the PreToolUse
    | matchers declared by agent-onboarding R5 ; the PreToolUse commands invoke {shipped_shim} via `${CLAUDE_PLUGIN_ROOT}/bin/mast` ; the SessionStart entry implements
    | {session_start_probe}
  hook_redeclaration:
    | the requirement that plugin hooks be re-declared at the plugin layer ; Claude Code does NOT inherit hooks from $project_settings into plugin installs ; without this
    | re-declaration external installers receive the plugin without spec-access R5 `invariant.enforcement`
  shipped_shim:
    | the POSIX shim at $plugin_shim that the plugin ships in place of a vendored binary ; it fetches the prebuilt `mast` release pinned in $plugin_version_pin from GitHub
    | Releases , verifies SHA-256 , caches it , and execs it with the caller's argv ; unsupported hosts fall back to `cargo run --release -p mast` ; release-please bumps
    | $plugin_version_pin together with $plugin_manifest via $release_please_config `extra-files` , and the public-mirror gate rejects a shipped pin that differs from the source
    | `.mast-version`
  session_start_probe:
    | a SessionStart hook in $plugin_hooks that checks {shipped_shim} is present and executable and prints a reinstall hint to stderr when it is not ; the hook exits 0 in all
    | cases so a missing shim or binary never blocks session start
  version_coupling:
    | the requirement that the `version` field in $plugin_manifest equals the workspace.package.version key in $cargo_toml at every commit ; release-please writes both via
    | $release_please_config `extra-files` so a single bump updates them atomically
  marketplace_version_excluded:
    | the requirement that the per-plugin entry in $marketplace_manifest MUST NOT carry its own `version` field ; per Claude Code's documented plugin reference $plugin_manifest
    | `version` silently wins over any marketplace entry `version` , so two sources of truth would diverge silently
  plugin_root_excluded:
    | the requirement that $marketplace_manifest MUST NOT set `metadata.pluginRoot` ; the per-plugin `source` field already names the full repository-relative path , so prepending
    | a `pluginRoot` would double-resolve to a non-existent directory
  init_skill_decoupling:
    | the architectural decision that `mast agent init` installs hooks only and ships no SKILL.md content ; agent-onboarding R1 skill_read and skill_write sub-constraints are
    | retired by this spec ; agent-onboarding R6 `skill_sync_invariant` and its `embedded_skill_assets` Define are retired ; the `include_str!`-embedded constants and the
    | `cli/assets/spec-*.skill.md` files are deleted from the binary tree ; the plugin becomes the sole skill distribution path and a non-Claude-Code harness using `mast agent
    | init` receives hooks but no skills (skills are a Claude-Code-specific construct and the binary no longer pretends otherwise)
  dogfood_migration:
    | the one-time move of skill files from `.claude/skills/<name>/SKILL.md` to `plugins/mast/skills/<name>/SKILL.md` ; the originals are deleted in the same commit ; the
    | `cli/assets/spec-read.skill.md` and `cli/assets/spec-write.skill.md` files are also deleted along with the `EMBEDDED_SPEC_READ_SKILL` and `EMBEDDED_SPEC_WRITE_SKILL`
    | `include_str!` constants in `cli/src/init.rs` ; the `TestEmbeddedSkillsMatchCanonical` sync test is removed ; the move itself used no symlink transition ; the standing
    | `.claude/skills/<name>` symlinks added afterwards belong to {dogfood_enablement} , not to this migration
  dogfood_enablement:
    | the mechanism by which contributors on a fresh clone consume the plugin ; resolved as two legs : checked-in symlinks at `.claude/skills/<name>` pointing into
    | `plugins/mast/skills/<name>` give contributors the identical canonical bytes without a marketplace registration , and $readme documents the one-time `/plugin marketplace
    | add` opt-in for consumers who install through Claude Code's marketplace flow ; $project_settings carries no `extraKnownMarketplaces` or `enabledPlugins` keys
  install_flow:
    | the user-facing install path ; an external consumer runs `/plugin marketplace add mastsystems/mast-skills` then `/plugin install mast@mastsystems` ; no additional tooling from
    | mast itself is required
  binary_assumed:
    | the provisioning contract for the `mast` binary ; the plugin does not vendor binary bytes ; instead {shipped_shim} provisions the pinned release on first use ; when the shim
    | is absent or cannot provision the binary (offline , unsupported host , fetch failure) {session_start_probe} surfaces a setup-time hint and PreToolUse hook commands
    | fail-execute so per agent-onboarding `permissive_hook_inputs` the tool call proceeds (fail open)
  closed_verb_unchanged:
    | the requirement that this spec adds no top-level CLI verb ; installation is Claude Code's responsibility per cli-api-contract R1's closed verb set (lint , spec , list ,
    | graph , describe , agent , cite , context , ci , doctor , explain) ; the `agent` namespace continues to host `init` and the hidden `hook` subcommands per agent-onboarding R7
  ci_version_gate:
    | a CI sub-check that runs inside cli-api-contract R22's `mast` gate (in-process under $cli_lint , implemented at $version_gate) ; it parses $plugin_manifest and $cargo_toml
    | and exits non-zero when the two `version` fields differ ; placement as a sub-check avoids amending the byte-pinned six-entry gate set of cli-api-contract R22
  parity_chain:
    | the composition of {version_coupling} and {hook_redeclaration} ; after {init_skill_decoupling} no skill-byte sync leg is required because the plugin is the sole skill copy ;
    | together these keep an installed plugin in lockstep with the binary it depends on
  namespaced_invocation:
    | the consequence of plugin packaging that Claude Code namespaces plugin-shipped skills as `<plugin-name>:<skill-name>` ; after {dogfood_migration} every {packaged_skills}
    | entry is invoked under the `/mast:` prefix (for example `/mast:spec` , `/mast:check` , `/mast:orient` , `/mast:start` , and `/mast:mine`) rather than any unprefixed form ;
    | every reference in $agents_md , $readme , prompts , and other skill bodies is updated in the same commit as the move
  fail_open_acknowledged:
    | the deliberate consequence of {binary_assumed} that direct `.mspec` Read or Edit succeeds when the shim cannot provision a binary ; spec-access R5 `invariant.enforcement` is
    | partially abrogated in that state ; the remediation is {session_start_probe}'s setup-time stderr hint , not a hard block

Boundary
  in:
    | {marketplace_manifest} , {plugin_manifest} , and {plugin_root} as the three net-new declarative artifacts ; {packaged_skills} as the sole canonical skill copies after
    | {dogfood_migration} ; {packaged_hooks} including {hook_redeclaration} and {session_start_probe} ; {shipped_shim} and $plugin_version_pin as the binary-provisioning surface ;
    | the packaging and distribution of {subagent-contract.packaged_agents} as plugin-shipped subagent files at $plugin_agent_spec_author , $plugin_agent_spec_explorer ,
    | $plugin_agent_spec_red_team , and $plugin_agent_spec_refactor ; {init_skill_decoupling} as the contract change that retires the embedded-skill-asset leg ; {version_coupling}
    | and the {ci_version_gate} that enforces it ; {marketplace_version_excluded} and {plugin_root_excluded} as the two configuration-conflict prohibitions ; {dogfood_migration} as
    | the one-time filesystem move and deletion ; {dogfood_enablement} as the checked-in symlink dogfood plus documented opt-in ; {install_flow} as the documented user-facing path
    | ; {binary_assumed} and {fail_open_acknowledged} as the explicit provisioning and partial-enforcement disclosures ; {closed_verb_unchanged} as the CLI surface stability
    | commitment ; {namespaced_invocation} as the documented UX consequence
  out:
    | the underlying schema of `.claude-plugin/marketplace.json` and $plugin_manifest themselves , which are normatively defined by Claude Code's plugin reference and not
    | re-specified here ; the implementation of `agent init` after the amendment which remains owned by agent-onboarding ; MCP server packaging , which is a parallel distribution
    | surface and out of scope ; user-level (`~/.claude/`) plugin defaults per claude-code `invariant.user_config_excluded` ; embedding binary bytes in the repository , which
    | {shipped_shim} replaces with a pinned fetch ; bridges to non-Claude-Code editors , covered by separate context-bridge work ; skill delivery to non-Claude-Code agent
    | harnesses , which becomes explicitly unsupported under {init_skill_decoupling} ; the role-and-tools contract that each agent file obeys , which is owned by subagent-contract
    | ; subagent prompt content beyond that contract , which evolves freely under each agent's body without re-specification ; the public-mirror pipeline that ships
    | `plugins/**` to the public repo , which is owned by the mirror tooling and its workflow

Invariant I1.no_embedded_skills [active]
  no SKILL.md content is embedded in the `mast` binary ; the plugin is the sole distribution path for skill files ; `mast agent init` writes hooks only

Invariant I2.hook_byte_parity [active]
  $plugin_hooks PreToolUse matchers and command-exit semantics are byte-equivalent (modulo path differences) to the PreToolUse matchers declared by agent-onboarding R5

Invariant I3.version_lockstep [active]
  the `version` field in $plugin_manifest equals the workspace.package.version key in $cargo_toml at every commit pushed to main

Invariant I4.single_skill_source [active]
  | the canonical copy of every {packaged_skills} entry lives only at the $plugin_skill_* paths ; the checked-in `.claude/skills/<name>` entries are symlinks that resolve into
  | `plugins/mast/skills/` , never a second copy , so a contributor and an external user see identical bytes

Invariant I5.never_exit_two_on_missing [active]
  | $plugin_hooks SessionStart entry never exits 2 ; the PreToolUse plugin hooks never exit 2 when the `mast` binary is absent or unreachable ; absence surfaces as a stderr hint ,
  | never as a blocked tool call

Invariant I6.no_config_conflicts [active]
  | $marketplace_manifest does not set `metadata.pluginRoot` and the per-plugin entry does not carry its own `version` field ; both prohibitions exist to avoid silent precedence
  | with $plugin_manifest

Rule R1 [active $marketplace_manifest]
  Given an external consumer of the `mast` binary wants the spec , check , orient , start , mine , dag-plan , and guide skills plus PreToolUse hooks installed declaratively
  Then this repository MUST publish $marketplace_manifest and $plugin_manifest so {install_flow} works without additional tooling from mast itself
    MUST marketplace_at_root: $marketplace_manifest exists at `.claude-plugin/marketplace.json` relative to the repository root
    MUST single_plugin_entry: $marketplace_manifest lists exactly one plugin whose `name` is "mast" and whose `source` is the relative string "./plugins/mast"
    MUST owner_populated: $marketplace_manifest declares `owner.name` as "mastsystems"
    MUST plugin_root_excluded: {plugin_root_excluded} holds ; $marketplace_manifest does not set `metadata.pluginRoot`
    MUST marketplace_version_excluded: {marketplace_version_excluded} holds ; the per-plugin entry in $marketplace_manifest does not carry a `version` field
    MUST plugin_manifest_at_root: $plugin_manifest exists at `plugins/mast/.claude-plugin/plugin.json`
    MUST plugin_identity_fields: $plugin_manifest declares `name` "mast" , `version` , `description` , `author` , and `repository`
    success.external_install_flow:
      | a user running `/plugin marketplace add mastsystems/mast-skills` followed by `/plugin install mast@mastsystems` receives every member of {packaged_skills} , every member of
      | {subagent-contract.packaged_agents} , every entry from {packaged_hooks} , and {shipped_shim}

Rule R2 [pending]
  Given Claude Code does NOT inherit $project_settings hooks into a plugin install
  Then {hook_redeclaration} MUST hold ; $plugin_hooks declares the PreToolUse entries byte-equivalent (modulo path differences) to agent-onboarding R5 hook matchers
    MUST hook_read_entry:
      | $plugin_hooks contains a PreToolUse entry whose matcher is "Read" and whose `command` invokes the worker in read mode , matching agent-onboarding R5 hook_read_entry
    MUST hook_edit_entry:
      | $plugin_hooks contains a PreToolUse entry whose matcher is "Write|Edit|MultiEdit" and whose `command` invokes the worker in edit mode , matching agent-onboarding R5
      | hook_edit_entry
    MUST exit_two_on_mspec:
      | the {packaged_hooks} worker honors agent-onboarding R5 block_mspec_exit_two ; an `.mspec` Read or Write request exits 2 with the spec-read or spec-write nudge stderr
    MUST permissive_on_missing_payload: the {packaged_hooks} worker honors agent-onboarding R5 permissive_on_empty and permissive_on_malformed ; never fails closed
    MUST hooks_json_validates:
      | $plugin_hooks parses as valid JSON ; a malformed `hooks/hooks.json` prevents the entire plugin from loading per Claude Code's documented plugin reference , so a CI check
      | parses $plugin_hooks and exits non-zero on syntax errors
    invariant.enforcement_parity:
      | an external user enabling the plugin receives the same spec-access R5 `invariant.enforcement` that a contributor working in this repository receives , subject to
      | {fail_open_acknowledged}
    open: the hooks_json_validates leg has no implementation yet ; `tools/verify-mirror` `check_json` parses the two plugin manifests but asserts only the PRESENCE of
    open: $plugin_hooks ; extend `check_json` (or add a cargo test) to parse $plugin_hooks before graduating this rule

Rule R3 [active $plugin_hooks $plugin_shim]
  Given the `mast` binary may be unavailable in the user's session (fresh install , offline host , unsupported platform)
  Then {session_start_probe} MUST hold ; $plugin_hooks declares a SessionStart hook that checks {shipped_shim} and {binary_assumed} fail-open semantics apply
    SHOULD probe_emits_hint:
      | when $plugin_shim is absent or not executable , the SessionStart hook prints an install hint to stderr that names the missing shim , the reinstall command (`/plugin
      | install mast@mastsystems`) , and the project installation URL
    MUST probe_never_blocks: the SessionStart hook exits 0 in all cases ; a missing shim or binary never aborts session start
    MUST hook_failure_fail_open:
      | when a PreToolUse hook command cannot execute (shim missing , exec error , or non-zero exit before the worker runs) , the tool call proceeds per agent-onboarding
      | `permissive_hook_inputs`
    MUST skew_prevented_by_pin:
      | binary/plugin version skew is prevented by construction rather than probed at session start ; {shipped_shim} fetches exactly the release pinned in $plugin_version_pin ,
      | release-please bumps that pin together with $plugin_manifest via $release_please_config `extra-files` , and the public-mirror gate rejects a shipped pin that differs from
      | the source `.mast-version`
    invariant.fail_open_documented:
      | {fail_open_acknowledged} is documented as a deliberate trade-off ; spec-access R5 `invariant.enforcement` is partially abrogated when no binary can be provisioned

Rule R4 [active $version_gate]
  Given the plugin is the sole skill distribution path per {init_skill_decoupling} and an external user may run a binary whose CLI surface is older than the plugin expects
  Then {parity_chain} MUST hold ; {version_coupling} keeps the binary and plugin versions in lockstep
    MUST version_field_equal: the `version` field in $plugin_manifest equals the workspace.package.version key in $cargo_toml at every commit pushed to main
    MUST ci_version_check: {ci_version_gate} runs at $version_gate as a sub-check inside cli-api-contract R22's `mast` gate and exits non-zero when the two fields differ
    MUST release_please_extra_files:
      | $release_please_config declares $plugin_manifest and $plugin_version_pin under `extra-files` so a `feat:` or `fix:` release PR per release-conventions R3 updates them and
      | $cargo_toml in the same diff
    MUST no_embedded_skill_leg:
      | the parity chain has no skill-byte-sync leg ; per {init_skill_decoupling} there is only one copy of each skill (the $plugin_skill_* path) , so agent-onboarding R6
      | `skill_sync_invariant` no longer applies and is retired by this spec

Rule R5 [active $readme]
  Given this repository ships its own plugin and contributors must consume the same skill bytes external users receive
  Then {dogfood_enablement} MUST hold ; contributors on a fresh clone receive the plugin via a documented mechanism
    MUST plugin_registered_or_documented_opt_in:
      | $readme documents the one-time `/plugin marketplace add mastsystems/mast-skills` and `/plugin install mast@mastsystems` steps ; $project_settings declares no
      | `extraKnownMarketplaces` or `enabledPlugins` keys , so the documented opt-in is the marketplace path
    MUST dogfood_symlinks:
      | contributors on a fresh clone consume the identical skill bytes via checked-in symlinks at `.claude/skills/<name>` resolving into `plugins/mast/skills/<name>` ; no
      | divergent second copy of any {packaged_skills} entry exists in the repository
    MUST single_settings_file:
      | $project_settings remains the only checked-in Claude Code settings file per claude-code R6 `settings_location` ; `.claude/settings.local.json` stays gitignored and
      | uncommitted
    invariant.user_config_excluded: user-level `~/.claude/` plugin defaults remain out of scope per claude-code `invariant.user_config_excluded`

Rule R6 [active $plugin_skill_spec]
  Given the pre-migration `.claude/skills/<name>/SKILL.md` files , the `cli/assets/spec-*.skill.md` embed sources , and the `plugins/mast/skills/<name>/SKILL.md` plugin paths
  Then {dogfood_migration} MUST hold ; the move is a single atomic commit with no symlink transition
    MUST single_source:
      | after the migration commit lands , the canonical copy of each skill lives only at the $plugin_skill_* paths ; the `.claude/skills/<name>` entries later added by
      | {dogfood_enablement} are symlinks into `plugins/mast/skills/` , not a second copy
    MUST atomic_commit:
      | the skill move , the deletion of `cli/assets/spec-read.skill.md` and `cli/assets/spec-write.skill.md` , the removal of the `EMBEDDED_SPEC_READ_SKILL` and
      | `EMBEDDED_SPEC_WRITE_SKILL` constants from `cli/src/init.rs` , the removal of the `TestEmbeddedSkillsMatchCanonical` sync test , the deletion of the original
      | `.claude/skills/<name>/` directories , and the documentation updates required by {namespaced_invocation} all land in a single commit
    MUST no_symlink_transition:
      | the migration itself MUST NOT use filesystem symlinks as a transition mechanism between the old and new canonical locations ; the standing {dogfood_enablement} symlinks
      | are a post-migration dogfood mechanism , live outside `plugins/` , and are never part of the shipped install image
    MUST embedded_asset_removal:
      | the `cli/assets/` skill files and the `include_str!` constants are deleted (not re-pointed) ; agent-onboarding R6 is retired in the same commit per {init_skill_decoupling}
    MUST namespaced_invocation_documented:
      | {namespaced_invocation} is reflected in $agents_md , $readme , and every skill body that references another skill ; skills are invoked with the `/mast:` prefix (for
      | example `/mast:spec` , `/mast:check` , `/mast:orient` , `/mast:start` , `/mast:mine`)
    success.byte_stable_after_move: the bytes of each $plugin_skill_* file after the move equal the bytes of the corresponding `.claude/skills/<name>/SKILL.md` file before the move

Rule R7 [active $plugin_manifest $plugin_shim]
  Given the `mast` binary is the distribution boundary and the plugin is a parallel surface that wraps it
  Then {closed_verb_unchanged} MUST hold ; this spec adds no top-level CLI verb and does not alter the visible command tree
    MUST no_plugin_verb:
      | the closed verb set of cli-api-contract R1 (lint , spec , list , graph , describe , agent , cite , context , ci , doctor , explain) is not amended by this spec
    MUST no_top_level_init_or_hook:
      | installation remains Claude Code's responsibility ; agent-onboarding R7 `binary_wiring` continues to host `agent init` (visible) and the hidden `agent hook` subcommands
      | per cli-api-contract R12
    MUST cli_is_contract:
      | the CLI surface that the {packaged_skills} and {subagent-contract.packaged_agents} invoke (`spec read` , `spec write` , `spec patch` , `spec delete` , `agent hook read` ,
      | `agent hook edit` , `list` , `graph` , `describe`) remains the stable interface per spec-access `invariant.cli_is_contract`
    MUST binary_not_embedded:
      | no binary bytes are vendored in the repository or the install image ; {shipped_shim} provisions the release pinned in $plugin_version_pin at first use , and
      | {binary_assumed} fail-open semantics stand when it cannot

Rule R8 [pending]
  Given the repository ships releases via release-please and Conventional Commits per release-conventions R3
  Then
    | commits that change {packaged_skills} bytes , {subagent-contract.packaged_agents} contracts , $plugin_hooks matchers , or $plugin_manifest content other than typo fixes MUST
    | use a release-cutting type so {ci_version_gate} stays green
    MUST plugin_changes_release_typed:
      | a commit that edits $plugin_manifest , $plugin_hooks , any $plugin_skill_* file , or any $plugin_agent_* file in a way that changes observable plugin behavior MUST use
      | `feat:` or `fix:` per release-conventions R3 ; typo-only fixes MAY use `docs:` and do not trigger a release
    MUST extra_files_on_release_pr: the release-please release PR amends $cargo_toml , $plugin_manifest , and $plugin_version_pin in the same diff per {version_coupling}
    SHOULD breaking_marker_on_invocation_change:
      | a change to {namespaced_invocation} (e.g. renaming the plugin and thereby changing the skill prefix) carries the `!` breaking-change marker per release-conventions R5
    open: whether the plugin splits into two distinct plugins (one load-bearing for spec-access enforcement , one for productivity skills and agents) once the productivity bundle
    open: grows beyond what a single plugin can sensibly carry
    open: whether the plugin ships a separate marketplace entry as a `release` channel pointing at a tagged ref so external users can opt out of HEAD-of-main auto-updates per
    open: Claude Code's documented channels mechanism
    open: whether $marketplace_manifest pins a `$schema` field to a versioned Claude Code plugin schema URL so future schema evolution is detectable at validate time

Rule R9 [active $init_cmd]
  Given the architectural decision that skills flow only through the plugin
  Then {init_skill_decoupling} MUST hold ; `mast agent init` writes hooks only and the binary embeds no SKILL.md content
    MUST init_hooks_only:
      | the `mast agent init` command merges the two PreToolUse hook entries into `.claude/settings.json` under the target directory and prints a deprecation warning steering
      | Claude Code users to the plugin install ; it does not write any file under `.claude/skills/`
    MUST embedded_constants_removed:
      | the `EMBEDDED_SPEC_READ_SKILL` and `EMBEDDED_SPEC_WRITE_SKILL` `include_str!` constants are deleted from `cli/src/init.rs` ; the `write_skill_if_changed` helper and any
      | `--force` flag plumbing tied to skill writes are deleted with them
    MUST cli_assets_deleted: the files `cli/assets/spec-read.skill.md` and `cli/assets/spec-write.skill.md` are deleted from the repository
    MUST agent_onboarding_amended:
      | agent-onboarding R1 skill_read and skill_write MUST sub-constraints are retired by this spec ; agent-onboarding R6 `skill_sync_invariant` is retired ; the
      | `embedded_skill_assets` Define and the `$read_asset` and `$write_asset` Reference targets are removed from agent-onboarding in the same commit as {dogfood_migration}
    MUST sync_test_removed:
      | the `TestEmbeddedSkillsMatchCanonical` test is deleted ; no equivalent replacement is required because there is only one copy of each skill after {dogfood_migration}
    invariant.single_skill_path:
      | the plugin at $plugin_skill_* is the sole distribution path for SKILL.md files ; no SKILL.md is embedded in the `mast` binary , and `mast agent init` does not install
      | skill files into a consumer repository
    invariant.harness_scope_narrowed:
      | skill delivery to non-Claude-Code agent harnesses is now explicitly out of scope ; a harness without plugin support gets hooks (via `mast agent init`) but no skills ; the
      | hooks still enforce spec-access R5 at the tooling layer for any agent that respects PreToolUse exit codes

Rule R10 [retired]
  Given the subagent role-and-tool-allowlist contract has been extracted to subagent-contract
  Then
    | this rule MUST defer to subagent-contract R1 ; the four agent files at $plugin_agent_spec_author , $plugin_agent_spec_explorer , $plugin_agent_spec_red_team , and
    | $plugin_agent_spec_refactor remain plugin Targets so the packaging boundary still owns their on-disk location
    MUST agent_dir_location:
      | the four agent files exist at $plugin_agent_spec_author , $plugin_agent_spec_explorer , $plugin_agent_spec_red_team , and $plugin_agent_spec_refactor under
      | `plugins/mast/agents/`
    MUST contract_owned_elsewhere: the role-and-tool-allowlist contract for these files is normatively owned by subagent-contract ; this spec does not re-specify it
