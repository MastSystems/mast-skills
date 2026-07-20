spec: onboarding-testbed
title: Onboarding testbed -- harness crate that synthesizes a foreign host repository, walks it up the onboarding phase ladder, and asserts an expectation matrix against the real mast binary at every phase
status: active
version: 1

Targets
  $ladder @file=testbed/src/phase_ladder.rs
  $scenario @file=testbed/src/scenario.rs#Scenario
  $matrix @file=testbed/src/expectation_matrix.rs#expect
  $bare_cells @file=testbed/src/expectation_matrix.rs#bare_repo_asymmetry
  $engine @file=testbed/src/engine.rs#apply_transition
  $sweep @file=testbed/src/engine.rs#run_scenario
  $runner @file=testbed/src/runner.rs#SubprocessRunner
  $findings @file=testbed/src/finding.rs#Finding
  $matrix_table @file=testbed/src/expectation_matrix.rs#matrix_table
  $crate_manifest @file=testbed/Cargo.toml

Depends on
  cli-api-contract >= 1
  lang-testutil >= 1

Exports
  expectation_matrix
  finding
  phase_ladder
  probe

Define
  host_project: a synthesized non-mast codebase (source files, directories, a README) staged under a fresh temporary root by the testbed -- never the mast-spec repository itself
  phase_ladder:
    | the closed total order of onboarding phases: P0 `Bare` (host project only, no mast artifacts) ; P1 `Initialized` (after the real `mast spec init` -- mast.toml, specs dir,
    | vocabulary.mtypes) ; P2 `Architecture` (first .march domain file) ; P3 `Vocabulary` (populated .mtypes edge-type and component-type vocabulary) ; P4 `Specified` (first .mspec
    | feature specs, unattached) ; P5 `Attached` (specs bound to components via `uses` imports) ; P6 `Governed` (constitution spec plus Compliance blocks on domains) ; P7 `Linked`
    | (fully cross-linked corpus passing `mast lint ci`)
  probe: one CLI invocation from the closed {probe_catalog}, executed against the {host_project} root at a given phase
  probe_catalog:
    | the closed v1 set of probes: `mast lint ci .` ; `mast lint fmt --check .` ; `mast list specs --count` ; `mast list domains --count` ; `mast list edge-types --count` ; `mast
    | describe stats` ; `mast spec read <id>` ; `mast graph <id> --edge deps --direction out` ; `mast spec init` (idempotency re-run)
  expectation_cell:
    | the expected outcome of one (phase, probe) pair -- an exact exit code plus an output shape (exact count integer, exact diagnostic line, parsed JSON shape, or empty)
  expectation_matrix: the total mapping from every (phase, probe) pair to its {expectation_cell}
  transition: the operation that advances the {host_project} from phase N to phase N+1 by staging exactly the artifacts that phase N+1 introduces
  finding: a structured deviation record (code, message, severity) emitted when an observed probe outcome differs from its {expectation_cell}
  scenario_seed:
    | the deterministic seed that fixes every degree of freedom of host synthesis -- file and directory names, nesting depth, spec count, domain count, identifier names, and
    | optional mast.toml keys

Boundary
  in: phase ladder definition, host synthesis, probe execution, expectation matrix, transition engine, ratchet regression detection, findings emission
  out: performance floors (the bench perf harness) and fixture file conventions (lang-testutil)
  out: the `mast doctor` CLI command itself -- a future spec that consumes this crate's matrix
  out: conversational onboarding skills

Invariant I1.sandboxed [pending]
  the testbed MUST NOT write outside its own temporary roots and MUST NOT read or mutate the mast-spec working-tree corpus during a run

Invariant I2.deterministic [pending]
  two runs with the same {scenario_seed} MUST produce byte-identical staged trees and identical probe transcripts up to the absolute temp-root prefix

Invariant I3.total_matrix [pending]
  the {expectation_matrix} MUST define an {expectation_cell} for every (phase, probe) pair -- there is no implicit don't-care cell

Rule R1.phase-ladder [active $ladder]
  Given the testbed models mast onboarding
  Then the {phase_ladder} MUST be a closed ADT of exactly eight ordered phases
    MUST closed_set: phases are a Rust enum with no escape variant, so the compiler exhaustiveness-checks every match over phases
    MUST total_order: the enum derives a total order matching the onboarding sequence P0 through P7
    success.ladder_shape: `Phase::ALL.len() == 8` and `Phase::Bare < Phase::Linked`

Rule R2.host-synthesis [active $scenario]
  Given a {scenario_seed}
  Then the testbed MUST synthesize a {host_project} under a fresh temporary root
    MUST foreign_repo: the {host_project} is generated content, never a copy of or a path into the mast-spec repository -- every probe exercises the binary on a foreign repository
    invariant.deterministic: synthesis is a pure function of the {scenario_seed}
    invariant.sandboxed: every staged file lands under the scenario's temporary root

Rule R3.expectation-matrix [active $matrix]
  Given the {phase_ladder} and the {probe_catalog}
  Then the {expectation_matrix} MUST pin an {expectation_cell} for every pair
    invariant.total_matrix: totality is compiler-enforced by an exhaustive match over the (phase, probe) product
    MUST exit_code_exact: each cell pins the expected exit code exactly, drawn from the CLI exit-code contract
    MUST output_shape_exact: each cell pins the output shape with exact matching -- an exact count integer, an exact diagnostic line, or a parsed JSON shape -- never a substring
    open: the v1 {probe_catalog} may grow architecture probes (describe attached, graph connects) once P2+ scenario content stabilizes

Rule R4.preinit-asymmetry [active $bare_cells]
  Given the {host_project} is at phase P0 with no mast.toml anywhere above its root
  Then the {expectation_matrix} MUST encode the documented bare-repo asymmetry of the CLI
    MUST lint_reports_noconfig: `mast lint ci .` exits 3 on a bare repo -- the fmt phase tolerates the bare walk, but the context-drift phase propagates the missing-config error
    MUST read_path_fails: `mast list`, `mast describe`, `mast graph`, and `mast spec read` exit 1 on a bare repo
    success.noconfig_diagnostic: the read-path stderr carries the exact diagnostic `no mast.toml found starting from` followed by the probed root

Rule R5.transition-engine [active $engine]
  Cites lang-testutil.R7
  Given the {host_project} sits at phase N
  When the engine applies the {transition} to phase N+1
  Then the engine MUST stage exactly the artifacts that phase N+1 introduces
    MUST cli_mediated_init: the P0 to P1 transition runs the real `mast spec init` as a subprocess rather than hand-writing mast.toml, so init behavior is itself under test
    MUST shared_helpers: file staging goes through the shared testutil helpers (`TempProject`, `write_file`) rather than hand-rolled filesystem writes
    MUST ordered: transitions apply strictly in ladder order and the engine MUST NOT skip a phase

Rule R6.monotonic-ratchet [active $sweep]
  Given the engine has advanced the {host_project} to phase N
  Then every {probe} in the {probe_catalog} MUST be re-run at phase N, not only the cells phase N introduces
    MUST regression_is_finding: a cell that was satisfied at an earlier phase and fails after a later {transition} emits a {finding} at error severity
    success.full_sweep: one scenario run executes `8 * 9 == 72` probe evaluations against the v1 catalog

Rule R7.real-binary [active $runner]
  Given a {probe} executes
  Then the probe MUST run the actual compiled mast binary as a subprocess rooted inside the {host_project} -- working directory set to the host root , with probe argv carrying no explicit --root
    MUST subprocess_truth: in-process dispatch MAY supplement for speed but MUST NOT replace the subprocess path -- the foreign-repo guarantee holds only for the real binary
    MUST binary_locator: the binary is located via the shared testutil locator `mast_binary()`, and under bazel the test target declares the binary as runfiles data
    MUST graceful_skip: when no binary is built the test prints a `skip:` line and returns success rather than failing, matching the perf-floor harness convention
    open: whether in-process dispatch supplementation ships in v1 or is deferred

Rule R8.findings [active $findings]
  Given an observed probe outcome differs from its {expectation_cell}
  Then the testbed MUST emit a structured {finding}
    MUST finding_shape: a finding carries a stable snake_case code, a human message naming the phase and the probe, and a severity drawn from `error | warning | info`
    MUST machine_readable: the run report serializes findings to JSON via serde_json with no hand-rolled JSON escaping

Rule R9.doctor-groundwork [active $matrix_table]
  Given a future `mast doctor` command will diagnose a repository's onboarding state
  Then the {expectation_matrix} MUST be exported as serializable data consumable outside the test harness
    MUST single_source: doctor's phase-detection table and the testbed's assertion table are the same data -- the matrix is defined once and consumed by both
    SHOULD finding_vocabulary: finding shapes align with the op-core operation-finding vocabulary so doctor can reuse them unchanged

Rule R10.fuzzed-freedom [pending]
  Given the degrees of freedom of host synthesis
  Then the {expectation_matrix} MUST hold for every generated {scenario_seed}
    SHOULD freedom_axes: seeds vary spec count, domain count, identifier names, nested directory depth, and optional mast.toml keys
    SHOULD property_tested: seed generation goes through proptest strategies rather than a hand-picked scenario list
    invariant.deterministic: every generated seed replays to an identical transcript when re-run
    open: seeds do not yet vary spec count, domain count, or optional mast.toml keys -- current axes are flavor, names, nesting, vocabulary size

Rule R11.crate-shape [active $crate_manifest]
  Given the testbed lands as a workspace crate
  Then the crate MUST follow the workspace conventions for a leaf harness crate
    MUST naming: the crate is `mast-testbed` at directory `testbed/`, imported as `mast_testbed`
    MUST single_test_binary: integration tests aggregate into a single test binary so the workspace test-binary cap is respected
    MUST no_unsafe: the crate root carries `#![forbid(unsafe_code)]`
    MUST dep_budget: third-party dependencies come only from the workspace allowlist
