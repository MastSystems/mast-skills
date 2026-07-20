spec: rust-rewrite
title: Full-parity Rust port of the mast toolchain
status: retired
version: 1
archetype: feature
phase: planning
milestone: v1.0-rust
tracks: rust, migration

Depends on
  core >= 1
  build-topology >= 1
  grammar-contract >= 1
  lang-token >= 1
  lang-ast >= 1
  lang-lexer >= 1
  lang-parser >= 1
  lang-format >= 1
  lang-testutil >= 1
  debug >= 1
  index-discovery >= 1
  sig >= 1
  mast-config >= 1
  lint-per-file >= 1
  lint-per-file-chips >= 1
  lint-per-file-extends >= 1
  lint-linker-graph >= 1
  lint-linker-phases >= 1
  lint-linker-verify >= 1
  lint-link >= 1
  lint-load >= 1
  lint-check >= 1
  lint-testing >= 1
  data-plane >= 1
  inspector >= 1
  cli-command-tree >= 1
  cli-ci >= 1
  cli-fmt >= 1
  cli-debug >= 1
  cmd-mast-entrypoint >= 1
  spec-access >= 1
  agent-onboarding >= 1
  custom-headers >= 1
  ci-gates >= 1
  release-conventions >= 1

Define
  port_wave:
    | a set of Rust crates whose implementations may proceed in parallel because no crate in the set imports another in the same set; wave 1 contains all leaf crates with no
    | internal dependencies and waves 2-8 follow the topological order of the Cargo workspace dep graph
  oracle: the Go mast binary built from cmd/mast/main.go used as the reference implementation for golden-test diffing against the Rust binary
  golden_test: a binary-level integration test that invokes both the oracle and the Rust mast binary on a shared mspec corpus and asserts byte-identical stdout stderr and exit code
  full_parity:
    | the property that for every mast subcommand and every spec in specs/ the rust-spec binary produces stdout stderr and exit code byte-identical to the oracle; partial coverage
    | does not satisfy this property and is the criterion for the final rule graduation
  stub: a Rust function with a todo!() body that compiles cleanly but panics at runtime; the starting state before a port rule is satisfied

Rule R1 [retired]
  Given wave-1 targets the mast-lang-token crate governed by lang-token
  Then rust/lang/token/src/lib.rs exports Type and Token matching Go's token package
    MUST kinds: Type enum defines Illegal Eof Newline Ident String TripleString Integer FileRef Lbrace Rbrace Lbracket Rbracket Colon Gte Dollar Indent in the same iota order as Go
    MUST no-keywords: no dedicated keyword variant is added; all words tokenize as Ident
    MUST token-struct: Token carries kind literal line and col fields matching Go's Token struct

Rule R2 [retired]
  Given wave-1 targets the mast-lang-ast crate governed by lang-ast
  Then rust/lang/ast/src/lib.rs exports every AST node type matching the Go ast package field-for-field
    MUST types: SpecFile Rule Constraint RefEntry Dependency ExportEntry InvariantEntry DefineEntry BoundaryEntry RuleSegment Pos HeaderField Direction OpenMarker are all pub
    MUST spec-file-fields: SpecFile carries lang spec_id spec_title status version extends fields header_fields rules references targets deps exports invariants defines boundary
    MUST direction: Direction has In and Out variants matching Go's DirectionIn and DirectionOut

Rule R3 [retired]
  Given wave-1 targets the mast-index crate governed by index-discovery and sig
  Then rust/index/src/lib.rs ports the single filesystem traversal mechanism matching Go's index.Discover
    MUST mastignore: .mastignore patterns are applied with the same match logic as Go's matchesIgnore function
    MUST sig-filter: non-.mspec paths and files failing the spec-file-signature check are excluded from discover output

Rule R4 [retired]
  Given wave-1 targets the mast-config crate governed by mast-config
  Then rust/cfg/src/lib.rs ports Config and load matching Go's config.Config and config.Load behavior
    MUST fields: Config carries path root specs_dir schema_file as absolute paths
    MUST ancestor-walk: load searches ancestor directories for mast.toml with the same walk order as Go's config.discover
    MUST toml: the toml crate is used; rawConfig keys specs_dir and schema_file map to absolute-path semantics identical to Go

Rule R5 [retired]
  Given wave-1 targets the mast-grammar crate governed by grammar-contract
  Then rust/grammar/src/lib.rs exposes an EBNF constant equal to the contents of grammar/spec.ebnf byte-for-byte
    MUST grammar-budget: the grammar source is embedded verbatim via include_str! and no lines are added or removed
    MUST line-cap-test: an integration test asserts the embedded EBNF is no longer than 100 lines mirroring Go's grammar/grammar_test.go

Rule R6 [retired]
  Given wave-1 targets the mast-internal-mapkeys crate
  Then rust/internal/mapkeys/src/lib.rs sorted_keys returns a sorted Vec of cloned HashMap keys in the same ascending order as Go's slices.Sort on the same comparable type

Rule R7 [retired]
  Given the Cargo workspace at rust/Cargo.toml encodes the 19-crate dep graph required by build-topology and ci-gates
  Then cargo check --workspace passes with zero errors at every {port_wave} boundary
    MUST one-to-one: each Rust crate corresponds to exactly one Go package per the build-topology mapping; no merging of Go packages into a single Rust crate is permitted
    MUST dep-graph: each crate Cargo.toml [dependencies] block mirrors the Go internal-import edges for its corresponding Go package
    MUST no-forbidden: no edge absent from the Go internal-import graph is added to any crate Cargo.toml

Rule R8 [retired]
  Given wave-2 targets the mast-lang-lexer crate governed by lang-lexer
  Then rust/lang/lexer/src/lib.rs emits the same token stream as Go's lexer.Lexer on every file in specs/
    MUST soft-keyword: all identifier words are emitted as Ident; no dedicated keyword token kind is introduced
    MUST indent-tokens: INDENT tokens are emitted for each two-space level of leading indentation

Rule R9 [retired]
  Given wave-2 targets the mast-lang-debug crate governed by debug
  Then rust/lang/debug/src/lib.rs dump produces S-expression output matching Go's debug printer on the full specs/ corpus

Rule R10 [retired]
  Given wave-2 targets the mast-lang-format crate governed by lang-format
  Then rust/lang/format/src/lib.rs format produces output matching Go's canonical formatter and the idempotency law from lang-format
    MUST corpus-parity: format output matches Go's format.Spec on every file in specs/
    MUST idempotency: format(parse(format(parse(x)))) equals format(parse(x)) for all x in the corpus
    MUST property-test: idempotency is verified both on the static specs/ corpus and on randomly generated valid inputs via a property-based test
    MUST no-data-loss: no bytes of original spec content are lost or reordered across a parse-format cycle

Rule R11 [retired]
  Given wave-2 targets the mast-lint-schema crate
  Then rust/lint/schema/src/lib.rs exports Schema FieldDef Severity and Result with semantics matching Go's lint/schema package
    MUST severity-order: Severity ordering preserves Info less than Warning less than Error numerically
    MUST core-wins: Schema lookup returns the core FieldDef on key collision between core and extension

Rule R12 [retired]
  Given wave-3 targets the mast-lang-parser crate governed by lang-parser
  Then rust/lang/parser/src/lib.rs parse satisfies the validation deferral principle matching Go's parser.Parse contract
    MUST partial-ast: a non-empty SpecFile is returned even when the error Vec is non-empty
    MUST error-deferral: semantically invalid but syntactically valid input produces a non-empty error Vec
    MUST corpus-parity: the AST produced for every file in specs/ is field-for-field equivalent to Go's parser.Parse output including Pos line and col values

Rule R13 [retired]
  Given wave-4 targets per-file lint governed by lint-per-file lint-per-file-chips and lint-per-file-extends
  Then rust/lint/src/lib.rs lint and lint_with_schema produce identical findings to Go's lint.Lint on every spec in specs/
    MUST finding-parity: code severity and line match Go for every finding across the full corpus
    MUST schema-checks: lint_with_schema enforces extension-field rules from mspec.schema identically to Go's LintWithSchema

Rule R14 [retired]
  Given wave-4 targets the cross-spec linker governed by lint-linker-graph lint-linker-phases lint-linker-verify and lint-link
  Then rust/lint/src/lib.rs link and SpecGraph resolve the full corpus with the same topological order and error set as Go's lint.Link
    MUST topo-order: SpecGraph order matches Go's linker topological sort on specs/
    MUST deterministic-comparator:
      | the topological-sort tie-breaker uses byte-lexicographic ordering on spec_id matching Go's sort.Strings semantics; HashMap iteration is never used as input to ordering
    MUST error-parity: LinkError code severity spec_id and line match Go for every broken-corpus fixture

Rule R15 [retired]
  Given wave-4 targets the Load entry point governed by lint-load
  Then rust/lint/src/lib.rs Load performs a single-parse pass returning SpecGraph and per-file Results matching Go's lint.Load
    MUST single-pass: each .mspec file is parsed exactly once per Load invocation
    MUST aggregate: combined Load output equals separately calling lint then link on the same inputs

Rule R16 [retired]
  Given wave-4 targets the Check entry point governed by lint-check
  Then rust/lint/src/lib.rs Check output matches Go's lint.Check on the full specs/ corpus in code severity spec_id and line

Rule R17 [retired]
  Given wave-5 targets the mast-store crate governed by data-plane
  Then
    | rust/store/src/lib.rs Corpus serves as the read-only data plane with all seven record types mirroring Go's store.Corpus and respects the data-plane zero-dependency invariant
    | subject only to the serialization carve-out from data-plane R13
    MUST facet-parity: specs rules refs targets deps defs invs return fresh slices matching Go's Corpus facet methods
    MUST deterministic-iteration: every facet method that traverses a HashMap sorts keys explicitly before iteration so output ordering is stable across runs
    MUST query-parity: mast query output for all subcommands is byte-identical to the {oracle} on the full corpus
    MUST zero-third-party:
      | mast-store Cargo.toml [dependencies] contains only Rust stdlib types , other workspace crates , and entries permitted by the serialization carve-out from data-plane R13 ;
      | no other third-party crate may appear
    MUST serde-only-for-serialization:
      | when mast-store exercises the data-plane R13 serialization carve-out it adds at most serde and serde_derive as third-party direct dependencies and uses them solely to
      | derive Serialize and Deserialize on data-plane record types ; the carve-out does NOT permit adding tokio , async-std , reqwest , clap , regex , serde_json , serde_yaml ,
      | toml , or any other third-party crate to mast-store ; format-specific serializers stay in caller crates such as mast-cli

Rule R18 [retired]
  Given wave-6 targets the mast-inspect crate governed by inspector
  Then rust/inspect/src/lib.rs scope pending status and graduate match Go's inspect output on the full corpus
    MUST scope-parity: scope output matches Go for all root and changed_files pairs in the test fixture set
    MUST graduate-parity: GraduationResult matches Go for every valid linked spec and anchor map combination

Rule R19 [retired]
  Given wave-7 targets all subcommand implementations governed by cli-command-tree cli-ci cli-fmt and cli-debug
  Then rust/cli/src/lib.rs every lint inspect query spec init and hook subcommand produces byte-identical stdout stderr and exit codes to the {oracle}
    MUST subcommand-parity: lint ci lint fmt lint check and lint debug satisfy their cli-ci cli-fmt cli-command-tree and cli-debug contracts
    MUST flag-parity: every long flag (--name) and short flag (-x) accepted by the oracle on a given subcommand is also accepted by the Rust binary with the same default value
    MUST format-flag: --format text and --format json produce identical output to the oracle for every query subcommand that supports it

Rule R20 [retired]
  Given wave-7 targets spec CRUD commands governed by spec-access
  Then rust/cli/src/lib.rs mast spec create read write and delete satisfy the spec-access write pipeline contract
    MUST write-pipeline: write performs parse then per-file lint then format then atomic rename; a lint error triggers file rollback
    MUST atomic-rename: write uses a tempfile in the same directory followed by std::fs::rename for POSIX atomic-rename semantics; Windows is out of scope for this port
    MUST inbound: mast spec read output includes inbound relation data matching Go's augmented read

Rule R21 [retired]
  Given wave-8 targets the rust-spec binary entrypoint governed by cmd-mast-entrypoint and achieves {full_parity}
  Then rust/cmd/rust-spec/src/main.rs wires clap to mast_cli::run and exits with the same integer as Go's cli.ExitCode on every subcommand result
    MUST exit-code: std::process::exit receives the same integer for every result variant as Go's cli.ExitCode mapping
    MUST help-sections: rust-spec --help output contains Usage Commands and Options sections naming every subcommand and flag the oracle exposes

Rule R22 [retired]
  Given the Rust workspace dep graph must honor the import-layer constraints from build-topology
  Then no Cargo.toml in the workspace introduces a dependency edge forbidden by build-topology
    MUST no-upward: no crate in lang/ imports store/ or lint/; no crate in lint/ imports lang-format
    MUST ci-gate: cargo check --workspace is a required CI check at every {port_wave} boundary per ci-gates

Rule R23 [retired]
  Given the formatter idempotency law from lang-format must hold in the Rust port
  Then a property-based integration test verifies format(parse(format(parse(x)))) equals format(parse(x)) for all x in the corpus and on a generated input sampler
    MUST corpus-coverage: the test runs on every file returned by discover over specs/
    MUST proptest: a property-based test using proptest or equivalent generates valid mast/2 inputs and asserts idempotency on each

Rule R24 [retired]
  Given {golden_test} infrastructure is required for {port_wave} boundary gating
  Then a Rust integration test suite under rust/ invokes both the {oracle} and the Rust binary on shared corpus fixtures
    MUST wave-gate: golden tests covering completed crates must pass before the next {port_wave} begins
    MUST fixture-set: fixtures include every file from specs/ every file under lang/testutil/testdata/ every file under lint/testdata/ plus targeted broken-corpus inputs
    MUST diff-channel: stdout stderr and exit code are diffed independently; any non-zero diff fails the test
    MUST manual-parity:
      | in addition to golden tests every wave-7 and wave-8 release candidate is manually exercised side-by-side against the oracle on a curated set of representative commands
      | before each release
    MUST final-equivalence:
      | the final rule graduation in this spec requires {full_parity} verified across every mast subcommand and every spec in specs/; no rule reaches [active] without this
      | end-to-end equivalence demonstrated

Rule R25 [retired]
  Given wave-7 targets extension-header handling governed by custom-headers
  Then rust/cli/src/lib.rs extension-field validation produces identical findings to Go on all valid and invalid mspec.schema combinations
    MUST custom-headers: all custom-headers constraints are enforced with the same severity and error codes as Go's linter

Rule R26 [retired]
  Given wave-1 targets the mast-lang-testutil crate governed by lang-testutil
  Then rust/lang/testutil/src/lib.rs ports write_file and temp_project test helpers matching Go's testutil package
    MUST write-file: write_file creates a file under a temp directory and returns its absolute path
    MUST temp-project: temp_project creates an isolated test project root with cleanup tied to the test lifecycle
    MUST embed-fixtures: testdata fixtures are embedded via include_str! or include_bytes! at compile time so tests work without an on-disk testdata/ tree

Rule R27 [retired]
  Given wave-1 targets the mast-internal-archtest crate
  Then rust/BUILD.bazel provides architectural import-graph assertions
    MUST assert-no-import: assert_no_import takes a crate name and a list of forbidden crate paths and panics when any are present in the actual cargo metadata for that crate
    MUST cargo-metadata: the implementation discovers actual dep edges by reading cargo metadata rather than by parsing Cargo.toml directly

Rule R28 [retired]
  Given wave-7 targets the mast hook subcommand governed by agent-onboarding
  Then rust/cli/src/lib.rs implements mast hook with the spec-read and spec-write PreToolUse worker subcommands
    MUST hook-protocol: hook stdin reads JSON tool input; stdout writes the hook decision JSON
    MUST exit-codes: exit code 0 allows the tool call; exit code 2 blocks the tool call with the message routed to stderr
    MUST init-claude: mast init claude installs the spec-read spec-write skills and PreToolUse hook entries identically to Go's init-claude command

Rule R29 [retired]
  Given the Rust toolchain CI must mirror the golangci-lint and gofmt gates from ci-gates
  Then cargo clippy --workspace --all-targets and cargo fmt --check are required CI gates on every pull request that touches rust/
    MUST clippy: cargo clippy --workspace --all-targets passes with -D warnings at every {port_wave} boundary
    MUST rustfmt: cargo fmt --check passes on the entire rust/ tree
    MUST cargo-test: cargo test --workspace is a required CI gate alongside go test ./...

Rule R30 [retired]
  Given the Rust port must not introduce memory-safety risks beyond the Go baseline
  Then every crate in the rust/ workspace forbids unsafe code at the crate root
    MUST forbid-attribute: every src/lib.rs and src/main.rs in the workspace begins with a #![forbid(unsafe_code)] crate-level attribute
    MUST ci-check: a workspace test asserts the attribute is present in every crate root file and fails CI if any crate is missing it

Rule R31 [retired]
  Given the Rust lexer and parser must emit Pos values numerically equal to Go's lexer for the same input
  Then column counting in Pos uses Unicode codepoint offsets matching Go's rune-indexed columns rather than UTF-8 byte offsets
    MUST codepoint-cols: col is incremented per Unicode codepoint not per UTF-8 byte; Rust char iteration is used not byte indexing
    MUST multibyte-fixture:
      | a test fixture containing multi-byte UTF-8 characters in spec text is included; lexer Pos.col output for that fixture must match Go's column values exactly
    MUST line-numbering: lines are 1-indexed and columns are 1-indexed as in Go

Rule R32 [retired]
  Given the Go and Rust binaries ship in parallel as separate CLIs to enable permanent side-by-side comparison
  Then mast and rust-spec coexist in the repository indefinitely; Go sources are not removed when the Rust binary achieves {full_parity}
    MUST coexistence: both go test ./... and cargo test --workspace pass on every pull request
    MUST distinct-binaries:
      | the Go binary is named mast and the Rust binary is named rust-spec; both consume the same specs/ tree at the repo root and ship together in every release
    MUST parallel-ci: CI invokes the same subcommand on both binaries on every release candidate and diffs stdout stderr and exit code
    MUST commit-conventions: commits in the port branch follow Conventional Commits per release-conventions
    MUST no-ffi-shim: the Rust binary never calls into the Go codebase via FFI or subprocess shim; every wave port replaces Go behavior in pure Rust

Rule R33 [retired]
  Given the Rust port wall-time performance is benchmarked against the Go binary baseline
  Then a benchmark suite under rust/ measures end-to-end mast lint check on the full specs/ corpus for both binaries
    MUST baseline-snapshot: the benchmark records elapsed wall time for both the {oracle} and the Rust binary on identical hardware in CI
    MUST perf-floor: the Rust binary's wall time on mast lint check over specs/ is no worse than 2x the {oracle} on the same hardware
