spec: mast-governance
title: mast-spec project governance constitution
status: active
version: 1
kind: constitution

Targets
  $archtest @file=MODULE.bazel
  $dep_graph @file=BUILD.bazel
  $import_layer @file=BUILD.bazel
  $lexer @file=lang/lexer/src/lib.rs
  $parser @file=lang/parser/src/lib.rs
  $store @file=store/src/lib.rs
  $formatter @file=lang/format/src/lib.rs
  $grammar_cap @file=grammar/tests/line_cap.rs
  $index @file=index/src/lib.rs
  $lint @file=lint/src/lib.rs
  $cli @file=cli/src/lib.rs
  $config @file=cfg/src/lib.rs
  $bench @file=bench/src/lib.rs
  $release_please @file=.github/workflows/release-please.yml
  $pr_title @file=.github/workflows/pr-title.yml

Depends on
  build-topology >= 8
  ci-gates >= 3
  release-conventions >= 1
  data-plane >= 3
  lang-lexer >= 2
  lang-parser >= 2
  lang-format >= 1
  lang-ast >= 2
  lint-per-file >= 2
  lint-linker-phases >= 2
  lint-linker-verify >= 1
  lint-check >= 1
  index-discovery >= 2
  custom-headers >= 2
  gov-constitution >= 1

Tiers
  baseline: R1, R2, R3, R4, R5, R6, R7, R8, R9, R10, R11, R12
  standard: baseline + R13, R14, R15, R16, R17, R18, R19, R20, R21, R22, R23, R24
  extended: R*

Rule R1 [active $archtest]
  Given a crate in the workspace
  Then it MUST declare forbid(unsafe_code) on its crate root
    MUST no_circular_imports: it MUST NOT have circular imports with other workspace crates

Rule R2 [active $dep_graph]
  Given a workspace crate dependency edge
  Then it MUST be permitted by the build-topology spec
    MUST dep_graph_archtest: it MUST NOT import a crate it is not allowed to import per the dep_graph archtest

Rule R3 [active $lexer]
  Given the lexer crate
  Then it MUST NOT define keyword token types for reserved words
    MUST string_comparison: all spec keywords MUST be recognized by the parser via string comparison on IDENT tokens

Rule R4 [active $parser]
  Given a parser implementation
  Then it MUST produce a non-nil partial AST even on parse error
    MUST no_semantic_validation: it MUST NOT validate semantics (that MUST be done by the linter)

Rule R5 [active $store]
  Given a caller querying spec data
  Then it MUST go through Corpus facet methods
    MUST no_direct_ast_traversal: it MUST NOT traverse AST or SpecGraph directly outside the store crate

Rule R6 [active $dep_graph]
  Given the store crate
  Then it MUST NOT depend on any third-party crate beyond the workspace
    MUST readonly_corpus: it MUST expose read-only Corpus with fresh-vec returns

Rule R7 [active $formatter]
  Given a formatted spec file
  Then formatting it a second time MUST produce identical bytes
    MUST no_value_mutation: the formatter MUST NOT alter values , only whitespace and structure

Rule R8 [active $grammar_cap]
  Given the grammar/spec.ebnf file
  Then it MUST NOT exceed 200 lines
    MUST compile_time_enforcement: the line count MUST be enforced by a compile-time test

Rule R9 [active $index]
  Given file-system traversal for spec files
  Then it MUST go through index::discover()
    MUST no_direct_walk: no caller MUST walk the filesystem directly for spec discovery

Rule R10 [active $lint]
  Given a lint finding produced by a validator
  Then its severity MUST NOT be rewritten downstream of the emitter
    MUST check_copies_severity: check() MUST copy severities from lint() and the linker without inspection

Rule R11 [active $cli]
  Given a CLI subcommand
  Then it MUST appear in `mast --help` output
    MUST exit_codes: it MUST return the documented exit codes (0=success, 1=lint error, 2=usage error)

Rule R12 [active $cli]
  Given a CLI subcommand with --format json
  Then it MUST use serde_json::json!() or serde_json::to_string for serialization
    MUST no_hand_rolled_json: it MUST NOT hand-roll JSON strings

Rule R13 [active $pr_title]
  Given a pull request to main
  Then it MUST pass all checks defined in ci-gates spec
    MUST clippy_deny_warnings: it MUST run clippy with -D warnings

Rule R14 [active $pr_title]
  Given a commit to main
  Then its title MUST match the conventional commit pattern
    MUST release_triggers: only feat: and fix: commits MUST trigger releases

Rule R15 [active $lint]
  Given a spec file parsed by the linter
  Then every MUST constraint in lint-per-file MUST be checked
    MUST correct_finding_codes: findings MUST be emitted with the correct FindingCode

Rule R16 [active $lint]
  Given the linker running against a corpus
  Then it MUST execute collect , resolve , and verify phases in order
    MUST suppressor_scope: verify-phase findings MUST be suppressible only by dep-declared suppressors

Rule R17 [active $cli]
  Given a tool reading or writing a .mspec file
  Then it MUST go through `mast spec read|create|write|patch|delete`
    MUST hook_enforcement: direct file I/O on .mspec MUST be mediated by the spec-access PreToolUse hook

Rule R18 [active $config]
  Given the config crate loading mast.toml
  Then it MUST walk ancestor directories to find the nearest mast.toml
    MUST no_cwd_requirement: it MUST NOT require the file to be in the current working directory

Rule R19 [active $bench]
  Given the bench crate running against the specs/ corpus
  Then `mast lint check` MUST complete under 500ms
    MUST bench_harness: regressions MUST be caught by the bench/ harness

Rule R20 [active $release_please]
  Given a feat: or fix: commit merged to main
  Then release-please MUST open a release PR
    MUST version_bump: the workspace version MUST be bumped in Cargo.toml

Rule R21 [active $lint]
  Given a spec file with kind: constitution
  Then kind_dispatch() MUST return the CONSTITUTION_VALIDATORS slice
    MUST tiers_constitution_only: Tiers blocks MUST be forbidden for non-constitution kinds

Rule R22 [active $lint]
  Given a constitution spec with N tiers
  Then each tier MUST be a strict superset of the previous tier's resolved rule set
    MUST linker_error_on_violation: a tier that is not a strict superset MUST produce a linker error

Rule R23 [active $lint]
  Given a certified rule in a governed spec
  Then it MUST NOT be removable without a linker error
    MUST proposed_state_check: the ratchet MUST check the proposed state , not the current Corpus snapshot

Rule R24 [active $import_layer]
  Given the persist crate
  Then it MUST NOT import mast-lint or any lang crate directly
    MUST manager_callbacks: lint callbacks MUST be provided by the manager layer via function pointers
