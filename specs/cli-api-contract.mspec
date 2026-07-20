spec: cli-api-contract
title: Top-level CLI surface -- namespaces, global flags, exit codes, and uniform conventions
status: active
version: 6
archetype: invariant

uses { component:Dispatch, component:Cmd } from cli

Targets
  $cli @file=cli/src/lib.rs

Depends on
  cites >= 0

Define
  user_facing_verb: a top-level subcommand listed in mast --help; one of lint, spec, list, graph, describe, agent, cite, context, ci, doctor, explain
  internal_namespace: the hidden top-level subcommand named internal whose entries are dev/debug helpers with explicitly unstable surface
  worker_subcommand: a hidden subcommand intended for harness invocation rather than human use; specifically agent hook read and agent hook edit
  global_flag: a CLI argument attached to the top-level Cli that propagates to every subcommand without redeclaration
  list_shaped_subcommand: a subcommand under the list namespace that returns a homogeneous Vec of one record type
  graph_traversal: the mast graph subcommand that walks the deps or extends graph rooted at a spec ID
  closed_set_flag: any flag whose accepted values are a fixed finite set rather than free-form text
  optional_filter: any flag that scopes records by predicate and is absent by default
  stdin_convention: the rule that a command reads stdin iff no --from-file is given AND either stdin is not a TTY or the literal dash is passed as the relevant positional
  exit_success: process exit code 0 indicating completion with no findings of error severity
  exit_user_error: process exit code 1 indicating bad flags, missing required argument, unknown spec ID, or file-not-found
  exit_finding: process exit code 2 indicating at least one validation finding of error severity, or a blocked agent hook call
  exit_internal: process exit code 3 indicating filesystem failure, or panic caught at the top level
  mutator_subcommand:
    | a subcommand whose primary effect is to write to the filesystem ; concretely spec create, spec write, spec patch, spec delete, agent init, lint fmt --write, context import,
    | context onboard, context render

Boundary
  in:
    | the top-level namespace list, the global flag set, the exit code mapping, stdin handling, mutual-exclusion declaration policy, the verb-vs-noun rule per namespace, the clap
    | idiomatic implementation requirement
  out:
    | per-subcommand argument shape covered by per-namespace specs, the JSON wire shape of individual records covered by data-plane, the on-disk effects of mutators covered by
    | spec-access, the underlying Corpus facets covered by data-plane

Compliance mast-governance
  certified: yes

Invariant I1.verb_visibility [active]
  every {user_facing_verb} appears in mast --help; {worker_subcommand} entries and {internal_namespace} do not

Invariant I2.no_empty_sentinel [active]
  no flag in the binary uses the empty string as an absent sentinel

Invariant I3.list_accepts_count [active]
  every {list_shaped_subcommand} accepts --count

Rule R1 [amended $cli]
  Given a caller runs mast --help
  Then exactly the verbs lint, spec, list, graph, describe, agent, cite, context, ci, doctor, and explain appear in the visible command list
    no_inspect: the top-level namespace inspect does not exist; its members are migrated to list, describe, and spec
    no_query: the top-level namespace query does not exist; its members are migrated to list, graph, and describe
    no_top_level_init_or_hook: the top-level commands init and hook do not exist; both live under agent
    internal_hidden: {internal_namespace} is parsed but suppressed from --help
    context_visible: the context namespace is a visible verb; its subcommands are enumerated by R21
    ci_visible: the ci namespace is a visible verb; its gate set and dispatch semantics are enumerated by cli-ci R7
    explain_visible:
      | the explain namespace is a visible , read-only , corpus-independent teaching verb -- bare `mast explain` lists every lint finding code (with severity and gate) and
      | every curated topic ; `mast explain <entry>` renders a registry-derived finding-code entry (hint , example , remedy) or a curated topic ; all forms accept
      | --format json ; an unknown entry exits 1 with a teaching error pointing at the bare listing ; finding-code text derives from the FindingCode registry
    no_serve_or_lsp:
      | per ADR-009-A1 the serve and lsp verbs are NOT on the mast surface ; they move to the separate mast-server binary whose closed verb set is defined by R26
      | mast_server_surface -- the pure in-process mast client carries no daemon or LSP subcommand
    visible_verb_count: the visible verb count is exactly eleven ; adding a twelfth requires amending this rule and the {user_facing_verb} Define entry in lockstep

Rule R2 [active $cli]
  Given the top-level Cli is parsed
  Then exactly the global flags --root, --quiet, --verbose, --strict, --color are declared as {global_flag} and never redeclared on any subcommand
    flag_set: the {global_flag} set has exactly five entries
    no_redeclaration: no subcommand declares its own --root, --quiet, --verbose, --strict, or --color
    color_auto: --color defaults to auto and honors NO_COLOR
    root_alias: --root accepts -C as a short alias so agents can pin the project root with a single character flag
    root_env: --root reads MAST_ROOT from the environment when the flag is absent, falling back to "." when neither is set

Rule R3 [active $cli]
  Cites cites.R1
  Given any {closed_set_flag} on any subcommand
  Then the flag MUST be modeled as a closed value-set type with the accepted values declared at parse time
    enumerated_flags:
      | --status draft|pending|queued|active|amended|retired, --direction in|out, --edge deps|extends|cites|connects|composes, --kind ref|target|all on list targets and list refs,
      | --kind mspec|march|mtypes on spec create, --color auto|always|never
    no_string_match: a String-typed flag with a runtime match on literal values is forbidden for any closed set

Rule R4 [active $cli]
  Given any {optional_filter}
  Then the flag MUST be Option<T> with no default sentinel value
    no_empty_default: no clap argument uses default_value with an empty string
    parse_time_rejection: passing --search= with an empty value errors at parse, never silently matches all

Rule R5 [active $cli]
  Given two flags on the same subcommand are mutually exclusive
  Then they MUST be declared with conflicts_with so the help renderer surfaces the conflict
    no_runtime_only_enforcement: the conflict MUST NOT be enforced solely in the dispatcher body
    fmt_three_way: lint fmt's --check, --diff, and --stdout are pairwise exclusive
    symbols_three_way: list symbols' --name, --prefix, and --search are pairwise exclusive

Rule R6 [active $cli]
  Given a subcommand can read content from stdin
  Then the {stdin_convention} applies uniformly with the worker exception
    auto_detect: stdin is read iff no --from-file is given AND either stdin is not a TTY or the literal dash is passed as the relevant positional
    explicit_file_wins: --from-file PATH takes precedence over stdin
    hook_always_reads: {worker_subcommand} entries read stdin unconditionally and ignore TTY detection
    no_files_from_stdin_flag: the --files-from-stdin flag does not exist on any subcommand

Rule R7 [active $cli]
  Given mast exits to the operating system
  Then the exit code is one of {exit_success}, {exit_user_error}, {exit_finding}, or {exit_internal}
    success_path: {exit_success} on completion with no findings of error severity
    user_error_path: {exit_user_error} on bad flags, missing required arg, unknown spec ID, or file-not-found
    finding_path: {exit_finding} on at least one finding of error severity, or on a blocked {worker_subcommand} call
    internal_path: {exit_internal} on filesystem failure, or panic caught at the top level
    no_other_codes: no subcommand returns any exit code outside this set

Rule R8 [active $cli]
  Given the global --strict flag is set
  Then warnings emitted during validation cause exit code {exit_finding} instead of {exit_success}
    affects_lint_check: lint check with --strict exits with {exit_finding} if any finding has severity Warning or Error
    affects_spec_write: spec write with --strict exits with {exit_finding} if its post-write linker emits any Warning
    no_op_elsewhere: --strict is silently ignored, not an error, on subcommands where it does not apply

Rule R9 [active $cli]
  Given any {list_shaped_subcommand} is invoked
  Then it MUST accept --count and return the integer count instead of records when --count is present
    uniform_count: every {list_shaped_subcommand} accepts --count; no list subcommand omits it
    count_short_circuit: --count skips record materialization where the underlying Corpus method permits

Rule R10 [active $cli]
  Given any subcommand under list, graph, or describe
  Then the output shape for that subcommand MUST be invariant across all flag combinations
    list_returns_records: every list subcommand returns a Vec of one record type
    graph_returns_ids:
      | mast graph returns spec IDs for --edge deps|extends, component IDs for --edge connects per lang-march R14 and R21, and rule IDs for --edge cites; the output ID kind is
      | selected by --edge and is invariant for that edge value
    describe_invariant: each describe subcommand returns one stable structured shape; --with adds optional sections only
    no_morphing: a subcommand MUST NOT change its output type based on flag presence

Rule R11 [active $cli]
  Given {graph_traversal} is invoked
  Then direction is given by --direction in|out and bound by --depth N over the graph selected by --edge
    direction_in: --direction in walks edges pointing at the root spec, namely importers and ancestors
    direction_out: --direction out walks edges pointing away from the root spec, namely importees and descendants; this is the default
    depth_unbounded: --depth defaults to unbounded; --depth 1 returns direct neighbors only
    edge_required: --edge deps|extends|cites|connects|composes is required and selects which graph to walk
    no_legacy_traversal_flags: the flags --transitive, --reverse, --ancestors, --descendants are not accepted by any subcommand

Rule R12 [active $cli]
  Given the agent namespace is invoked
  Then it provides exactly the user-facing init subcommand and the hidden hook subgroup
    init_user_facing: agent init is listed in mast agent --help, marked [DEPRECATED] in favor of the Claude Code plugin at plugins/mast/; it is parsed but superseded
    hook_hidden: agent hook read and agent hook edit are not listed in --help and ignore TTY detection
    no_top_level_hook: the top-level mast hook command does not exist
    no_top_level_init: the top-level mast init command does not exist

Rule R13 [active $cli]
  Given a destructive operation that removes a spec from disk
  Then explicit --confirm is required and no shorter alias is accepted
    spec_delete_only: spec delete with --confirm is the only path that removes a .mspec file
    no_y_alias: --yes is not accepted as a substitute for --confirm
    no_force_alias: --force is not accepted as a substitute for --confirm

Rule R15 [active $cli]
  Given the CLI is implemented in Rust using clap
  Then the implementation MUST follow clap's declarative idioms
    derive_macros: every Cli, Args, and Subcommand type is built via the Parser, Args, or Subcommand derive macros rather than clap's builder API
    doc_comment_help:
      | per-flag and per-subcommand help text is supplied via triple-slash doc comments on fields and variants; the help attribute is not used as a parallel source of truth
    arg_action_correctness:
      | boolean flags use ArgAction SetTrue, count flags use ArgAction Count for verbose-style increments, and repeated flags use ArgAction Append with a Vec field
    no_arg_reinvention: argument parsing MUST NOT bypass clap via std env args or hand-rolled tokenizers; every flag and positional is declared on a clap-derived type
    no_custom_help: the CLI MUST NOT replace clap's --help output with a hand-rolled equivalent
    declarative_first:
      | features that clap provides declaratively (closed-value enums per R3, optional flags per R4, mutual exclusion per R5, subcommand hiding per R12) MUST be implemented via
      | clap attributes, not via runtime branches in dispatcher bodies
    success.attribute_navigable:
      | a developer searching for the --status flag finds it as a clap arg attribute on a derived field; they do not find it via std env args, RawArgs, or runtime string matching
      | against argv

Rule R16 [amended $cli]
  Given the spec namespace exposes spec-mutating operations
  Then it surfaces exactly three subcommands mapping to the three provenances contracted by spec-access R8 distinct_provenances
    scaffold_subcommand:
      | a subcommand surfaces the synthesize-from-arguments provenance ; today's spec create occupies this slot ; spec create accepts a closed-set --kind flag (mspec|march|mtypes
      | per R3 enumerated_flags) selecting which layer file type to scaffold ; default is mspec
    replace_subcommand: a subcommand surfaces the receive-bytes provenance ; today's spec write occupies this slot
    patch_subcommand:
      | a subcommand surfaces the patch provenance ; per ADR-015 the patch surface is two-layer over one merge-mask , not a tree of discrete write paths ; the canonical complete
      | layer is a mask JSON on stdin (mast spec patch <id> --base-fingerprint <fp> < mask.json) and the optional sugar layer is thin flags that ASSEMBLE the same mask -- --set k=v
      | , --clear k , --rule R<n>=@file , and --boundary-in / --boundary-out -- adding zero new write paths ; --set and --clear are the only two verbs and keep omit-not-equals
      | -clear distinct on the command line (omission IS the Unchanged encoding) ; core header keys are rejected ; the per-kind addressing is contracted by per-namespace CLI specs
    cas_selector:
      | the patch selector is the positional <id> plus --base-fingerprint <fp> (the compare-and-swap token) ; <id> can never appear inside the mask (setting spec: is a gate
      | rejection) ; --base-fingerprint is REQUIRED for patch in agent contexts to close the lost-update race , with an explicit --force-no-cas escape for last-writer-wins
      | interactive use ; the first fingerprint comes from a spec read --format json and every subsequent one from the returned baseFingerprint of the preceding write , so the loop
      | is read -> write -> write without an intervening re-read
    destructive_confirm:
      | a mask that tombstones a rule (a delete entry) or clears an optional header (a clear field) is destructive and the thin wrapper requires --confirm before applying it ,
      | consistent with R13 (no --yes / --force alias) ; --confirm lives in the CLI adapter , never in the mask payload
    dry_run_flag:
      | spec patch accepts --dry-run , which renders the MutationResult formattedPreview (the exact bytes the merge would land) plus the would-be baseFingerprint without committing
      | ; this lets an agent diff the canonicalized output and pre-fetch the next fingerprint before an opaque ruleText commit
    no_fourth_mutating_provenance:
      | no other spec-mutating subcommand creates on-disk content via a path of its own ; spec delete is removal-only ; spec graduate composes the patch provenance by applying a
      | batch of typed update-rule-status patches and any spec-status header transition through the same pipeline
    success.three_doors: `mast spec --help` lists `create`, `write`, and `patch` as the three subcommands that produce or modify on-disk spec content
    success.canonical_layer: `echo '{...mask...}' | mast spec patch <id> --base-fingerprint <fp>` applies the mask and `mast lint fmt --check .` passes right after

Rule R17 [active $cli]
  Given a change to this CLI surface contract is committed
  Then the user-facing documentation MUST be updated in the same change to reflect the new contract
    documents_in_scope:
      | the user-facing CLI documentation set, comprising the project README, the AGENTS.md tooling section, and the spec-access skill at plugins/mast/skills/spec/SKILL.md
      | distributed via the Claude Code plugin at plugins/mast/
    same_change: doc updates land in the same commit or PR series as the contract change ; orphan terminology in user-facing docs is a contract bug, not a doc bug
    skill_doc_priority:
      | the spec-access skill doc is the highest-priority artifact in scope because the plugin re-installs it into consumer harnesses ; stale skill content propagates to every
      | consumer on the next install
    deprecated_paths_marked:
      | when a contract change retires a CLI surface (a verb, a flag, or a subcommand), every doc reference to the retired surface MUST be removed or replaced ; the doc set MUST
      | NOT describe a CLI surface that no longer exists in the contract
    success.no_orphan_docs:
      | the AGENTS.md tooling-zone drift gate (`mast context render --check`, run by the cli-ci R6 context_phase) fails when a rendered AGENTS.md zone diverges from corpus state ;
      | a reader of README, AGENTS.md, or the skill doc cannot infer a CLI surface or flag this contract has retired

Rule R18 [active $cli]
  Cites cites.R1
  Given the user invokes `mast graph <spec> --edge cites`
  Then the graph traversal walks the rule-to-rule citation edges rooted at the spec, with --direction and --depth honored as in R11
    MUST edge_cites_value: --edge cites is one member of the closed value-set declared in R3's enumerated_flags; clap rejects every value outside that set
    MUST direction_out: --direction out walks citations leaving the root spec -- rules in the root that cite into other specs -- and surfaces every reachable cited <spec>.R<n>
    MUST direction_in: --direction in walks citations pointing at the root spec -- rules in other specs that cite into the root -- and surfaces every reachable citing <spec>.R<n>
    MUST rule_granularity:
      | results are <spec>.R<n> identifiers because citations are rule-to-rule, not spec-to-spec; this distinguishes the cites graph from the deps and extends graphs whose nodes
      | are spec IDs
    MUST transitive_walk_facet:
      | the traversal calls a new Corpus facet that walks rule-to-rule citation edges across spec boundaries; the existing one-hop facets cites_by_rule and cited_by are
      | insufficient
    MUST output_shape_invariance:
      | per R10, the subcommand output shape is invariant across flag combinations; the cites edge variant returns Vec<rule-id-string> just as the deps and extends variants return
      | Vec<spec-id-string>
    MUST honors_depth: --depth N bounds the citation walk to N hops; --depth 1 returns direct neighbors only
    open: text-mode rendering of <spec>.R<n> identifiers (versus the current spec-ID-only rendering for deps and extends) is an open question; the rule-granularity output may
    open: motivate a uniform "qualified node" rendering across all three edge types

Rule R19 [active $cli]
  Cites cites.R1
  Given the user invokes `mast list cites`
  Then the subcommand returns the inventory of every rule-to-rule citation in the corpus as a list-shaped record, mirroring the shape of `mast list deps` and `mast list extends`
    MUST record_shape:
      | each record carries `from` (citing <spec>.R<n>) and `to` (cited <spec>.R<n>); no hash, no acked_at, and no lockfile state appears in the output, because those views belong
      | to the `mast cite` subcommand tree not the structural list namespace
    MUST filter_from: --from <spec> restricts to citations declared by any rule in the named spec; --from <spec>.R<n> restricts to citations declared by the named rule
    MUST filter_to: --to <spec> restricts to citations pointing at any rule in the named spec; --to <spec>.R<n> restricts to citations pointing at the named rule
    MUST inherits_count: per R9, --count returns the integer count instead of records
    MUST inherits_invariance: per R10, the output shape is invariant across all flag combinations
    MUST distinct_from_cite_list:
      | `mast cite list` is the operational view that adds lockfile state (fresh / stale / unknown / missing-lock); `mast list cites` is the structural view that mirrors the rest
      | of the list namespace; the two MUST coexist with non-overlapping responsibilities
    MUST list_namespace_count:
      | `mast list cites` joins the structural list namespace alongside the L6 subcommands (components, connections, domains, edge-types, component-types per lang-march R14 and
      | march-typing R7); the {list_shaped_subcommand} definition and R9 uniform_count constraint cover every list subcommand, however many the namespace grows to

Rule R20 [active $cli]
  Cites cites.R1
  Given the user invokes `mast describe inbound <spec>`
  Then
    | the output MUST include a Cited-by section listing every <spec>.R<n> that cites a rule in the queried spec, alongside the existing Depended-by, Extended-by, Shares-targets,
    | and Referenced-by sections
    MUST section_position:
      | the Cited-by section is rendered after Referenced-by and before any future sections; absence of citations renders an empty Cited-by section, never omits it
    MUST record_shape:
      | text-mode entries are `<citing-spec>.R<n> -> R<m>` (citing rule and the cited rule numeric ID) grouped by the cited rule when more than one citation lands on the same rule
    MUST output_invariance: per R10 describe_invariant, this addition is non-breaking -- every existing field keeps its type and presence semantics; cited_by is purely additive
    MUST symmetric_with_outbound:
      | the existing spec body already shows OUTBOUND citations via the `Cites` clause on each rule; describe inbound makes the inverse view explicit, completing the symmetry that
      | Depended-by and Extended-by already provide for those edge types

Rule R21 [active $cli]
  Given the context namespace is invoked
  Then it provides exactly the user-facing import, onboard, and render subcommands
    MUST import_user_facing: context import is listed in mast --help and mast context --help ; it imports AGENTS.md files into draft .mspec via the agents-import pipeline
    MUST onboard_user_facing: context onboard is listed in mast --help and mast context --help ; it inserts the mast-managed sentinel zone into AGENTS.md per context-onboard
    MUST render_user_facing: context render is listed in mast --help and mast context --help ; it populates the mast-managed AGENTS.md zone from corpus state per context-render
    MUST check_flag_uniform:
      | context import, onboard, and render each accept --check (drift-detection mode that never writes) as the sole non-writing mode ; none accepts --force or --dry-run
    MUST no_top_level_context_aliases: the top-level mast import, mast onboard, and mast render commands do not exist ; all three live under context

Rule R22 [retired]
  Given the ci namespace is invoked
  Then
    | it provides exactly the unified CI gate that GitHub Actions , lefthook pre-push , and local dev all delegate to ; the gate set is byte-pinned in code as the
    | `mast_cli::ci::GATES` slice and is the single source of truth for what counts as "ci passing"
    MUST gate_set:
      | the gate set is exactly the six entries `fmt` , `clippy` , `test` , `machete` , `keep-sorted` , `mast` ; iteration order matches that slice ; adding or removing a gate is a
      | one-line edit to `mast_cli::ci::GATES` and a synchronized R22 amendment
    MUST optional_positional:
      | `mast ci` accepts at most one positional argument naming a gate ; when absent or equal to the string `all` , every gate runs sequentially with fail-fast ; when present and
      | recognized , that single gate runs
    MUST unknown_gate_rejected:
      | an unrecognized positional value exits with the user-error code from R7 and prints the available gate list to stderr ; the error MUST NOT silently fall back to running
      | everything
    MUST mast_gate_in_process:
      | the `mast` gate calls `run_lint_ci` directly (in-process) ; the other five gates spawn subprocesses (`cargo fmt` , `cargo clippy` , `cargo test` , `cargo machete` ,
      | `keep-sorted`) via `std::process::Command` ; this is the one mast subcommand that is permitted subprocess execution , because its role is to orchestrate external toolchain
      | calls
    MUST fail_fast_serial:
      | when running every gate sequentially , the first non-zero exit code aborts the remaining gates ; CI workflows that invoke `mast ci <single-gate>` see no fail-fast effect
      | because exactly one gate runs per invocation
    MUST exit_max_severity:
      | when more than one gate runs , the overall exit code equals the maximum gate exit code per R7 ; combined with fail-fast , this means the overall exit equals the first
      | non-zero gate's code
    MUST single_source_contract:
      | GitHub Actions workflows (.github/workflows/) , lefthook pre-push commands (lefthook.yml) , and contributor docs (CONTRIBUTING.md) MUST invoke `mast ci <gate>` rather than
      | inlining the underlying tool invocation ; this is the contract that makes the gate set unified across the three call sites

Rule R23 [active $cli]
  Given the L6 architecture layer is enabled via lang-march
  Then the describe namespace surfaces the L6-shaped subcommands enumerated here, alongside the L7 subcommands governed by R10 describe_invariant
    MUST describe_component:
      | mast describe component <spec>.<component> returns the structured projection of a single L6 Component node, including its ports, connections, attached domain, and source
      | attribution
    MUST describe_domain:
      | mast describe domain <spec>.<domain> returns the structured projection of a single L6 Domain node, including the components attached to it and any cross-domain connections
    MUST describe_attached:
      | mast describe attached <spec>.<component> returns the cross-layer-link projection enumerating every L7 Define name (and, prospectively, every L5 infrastructure node) that
      | resolves into this component via a uses-statement name per lang-march R20 attached_clause
    MUST inherits_invariance: per R10 describe_invariant, each of these subcommands returns one stable structured shape across all flag combinations

Rule R24 [active $cli]
  Given the `mast lint fmt` or `mast lint ci` command is invoked
  Then the command MUST load the mast.toml config exactly once per invocation and MUST propagate ConfigError
    MUST config_once: config is loaded once at startup; duplicate loads within the same invocation are forbidden
    MUST propagate_config_error: a ConfigError (including InvalidLineWidth) causes the command to exit with code 3; the command MUST NOT default to 180 on error
    MUST wrap_is_converter: the `--wrap` flag on `mast lint fmt` runs the one-shot continuation-to-pipe converter and MUST NOT be implied by plain `mast lint fmt`

Rule R25.cas-write-surface [active $cli]
  Given an agent or tool performs a read-modify-write round-trip on a spec
  Then `mast spec read <id> --format json` emits a single-line JSON object with `content` and `fingerprint` fields , and `mast spec write <id> --base-fingerprint <hex>` gates the write on the on-disk content still matching that fingerprint
    MUST json_via_serde: the JSON branch is rendered with serde_json , never hand-rolled escaping
    MUST mismatch_exit: a baseline mismatch exits 1 , the existing user-error class ; the closed exit-code set is unchanged
    MUST mismatch_message:
      | the stderr line is exactly `spec write: baseline mismatch -- spec changed since read (expected <hex>, found <hex>)` with the same text on the daemon and in-process paths ;
      | when the target file is missing the found slot carries the literal token `missing` instead of a hex fingerprint
    MUST opt_in: `spec write` without the flag retains last-writer-wins behavior
    success.round_trip:
      | a write presenting the fingerprint from an immediately preceding read succeeds ; a write presenting a stale fingerprint after an out-of-band edit exits 1 and leaves the
      | file untouched

Rule R26.mast_server_surface [active $cli]
  Given a caller runs mast-server --help
  Then exactly the verbs serve and lsp appear in the visible mast-server command list
    closed_verb_set:
      | the mast-server binary (cmd/mast-server) exposes a closed top-level verb set of exactly {serve, lsp} and nothing else ; the in-process corpus verbs (lint, spec, list,
      | graph, describe, agent, cite, context, ci, doctor) live on the mast binary per R1 and are NOT parseable by mast-server -- a corpus verb passed to mast-server is an unknown
      | subcommand
    serve_verb: the serve verb launches the projection-schema HTTP daemon per serve-daemon R2 ; its behavior and flag set are owned by serve-daemon
    lsp_verb:
      | the lsp verb launches the Language Server Protocol adapter on stdio per lsp-adapter R7 ; the subcommand takes no positional argument and resolves its workspace root from
      | the LSP initialize handshake (`workspaceFolders[0]` , then `rootUri`)
    flag_set:
      | the mast-server flags are --port , --bind , --socket , --db , --idle-timeout , --cors-origin , and --dev (the serve verb's flags per serve-daemon R2 and persist-layer) plus
      | the global --root ; the lsp verb takes no --root flag per lsp-adapter R7 workspace_root_from_lsp
    exit_codes:
      | mast-server reuses the R7 exit-code mapping unchanged -- {exit_success} on clean shutdown , {exit_user_error} on bad flags or a port-in-use error , {exit_finding} where
      | applicable , and {exit_internal} on filesystem failure or a top-level panic ; no mast-server verb returns a code outside the R7 set
    closed_set_normative:
      | the {serve, lsp} verb set is closed and normative -- adding a third mast-server verb requires amending this rule ; agents MUST NOT invent mast-server invocations beyond
      | serve and lsp
