spec: doctor
title: mast doctor -- binary-native onboarding phase diagnosis over the shared Phase ladder
status: active
version: 2

Targets
  $run_doctor @file=cli/src/doctor.rs#run_doctor
  $detect_phase @file=cli/src/doctor.rs#detect_phase
  $phase_ladder @file=internal/onboarding-core/src/lib.rs#Phase
  $guidance @file=internal/onboarding-core/src/lib.rs#guidance
  $doctor_tests @file=cli/tests/it/doctor.rs
  $DOCTOR_CHECKS @file=cli/src/doctor_checks.rs#DOCTOR_CHECKS
  $doctor_catalog_totality @file=cli/tests/it/doctor_catalog.rs#doctor_catalog_totality

Depends on
  cli-api-contract >= 4
  onboarding-testbed >= 1

Define
  phase: one of the eight onboarding-ladder phases P0 Bare .. P7 Linked , identical to the onboarding-testbed phase_ladder and the shared {phase_type}
  phase_type:
    | the closed eight-variant Phase enum in the mast-internal-onboarding-core crate , the single home of the onboarding state machine shared by doctor and the testbed
  signal_cascade:
    | the cheap , daemon-free sequence of checks that classifies a repo's phase -- a mast.toml ancestor walk , then index discovery counts , then a single in-process corpus build
    | for P4+
  guidance_cell: the (human message , next-command) pair doctor emits for a detected {phase}
  advisory_check:
    | a pure check over (corpus , config , root) that emits a `mast_lint::Result` carrying a remediation hint in its `hint` field ; advisory checks are registered in the closed
    | DOCTOR_CHECKS catalog and run only by doctor , never joined to the lint validator or verifier registries
  findings_projection:
    | doctor's corpus-correctness findings as a read-only projection of `mast_lint::check()` output , inheriting the linker's stale-target drift detection rather than re-deriving
    | any check

Boundary
  in:
    | phase classification , per-phase guidance , text and json reporting , the --fix P0-to-P1 action , consumption of the shared Phase ladder , advisory findings over known static
    | paths
  out:
    | the expectation matrix definition (owned by onboarding-testbed) , the daemon and serve path , lint and link semantics (owned by cli-ci and lint specs) , governance
    | certification

Invariant I1.accumulating-diagnosis [pending]
  | doctor accumulates findings instead of short-circuiting on the first failure : a blocker in one input -- a malformed mast.toml -- or an error raised by one {advisory_check}
  | never aborts the remaining checks . doctor partitions checks into filesystem-only , config-dependent , and corpus-dependent tiers and runs every check whose inputs are
  | available , so the advisory finding set stays complete even when an earlier tier is degraded ; phase classification MAY still short-circuit per R1

Rule R1.daemon-free-detection [active $detect_phase $run_doctor]
  Given `mast doctor` runs against any repository root
  Then it MUST classify the {phase} in-process without auto-starting or contacting a daemon
    MUST no_endpoint: doctor never receives the --endpoint flag and never calls the daemon dispatch path ; it routes in-process like ci and sync
    MUST no_hang:
      | a bare repo is classified by a single mast.toml ancestor walk ; there is no five-second daemon timeout on any path , so doctor cannot hang on a daemon
    MUST short_circuit:
      | the {signal_cascade} stops at the first phase it can prove ; P0 builds no corpus , P1 through P3 read only discovery counts , and the linker pass runs only to split P6 from
      | P7
    success.bare_repo_ms: doctor on an empty temp dir reports `P0` and exits `0`

Rule R2.phase-ladder-total [active $phase_ladder $guidance]
  Given the phase classifier and the guidance table
  Then the {phase} domain MUST be the shared {phase_type} and guidance MUST be exhaustive over it
    MUST shared_phase_type:
      | the Phase enum lives in the mast-internal-onboarding-core crate ; doctor and the onboarding testbed import the same type rather than maintaining parallel copies
    MUST exhaustive_guidance: guidance over Phase is a total match with no wildcard arm , so adding a phase forces a guidance entry at compile time
    success.ladder_shape: `Phase::ALL.len() == 8` and `Phase::Bare < Phase::Linked`

Rule R3.single-source-matrix [active $phase_ladder]
  Given doctor reports onboarding state
  Then its phase guidance MUST be a projection of the one shared onboarding state machine , never a private copy
    MUST one_home:
      | the Phase ladder and the guidance table are defined once in mast-internal-onboarding-core ; the onboarding testbed asserts the ladder against the real binary and doctor
      | consumes it
    SHOULD finding_vocabulary:
      | any structured findings doctor emits use the serde-serializable `mast_lint::Result` and the shared `Severity` -- the corpus-wide finding vocabulary -- rather than the
      | unrealized op-core OpFinding , which carries no serde derive and has no emitter

Rule R4.diagnostic-exit [active $run_doctor]
  Given doctor completes a diagnosis
  Then it MUST exit 0 regardless of the detected {phase} , reserving non-zero codes for its own operational failures
    MUST always_zero_on_success: a P0 through P7 classification is a successful diagnosis and exits 0 ; repo health rides in the json `healthy` field , not the exit code
    MUST fs_failure_is_internal: an unreadable root exits 3 per cli-api-contract R7
    MUST not_a_gate: doctor MUST NOT exit non-zero for "repo has findings" -- mast lint ci owns the gating exit

Rule R5.output-shapes [active $run_doctor]
  Given `mast doctor --format text` or `--format json`
  Then both formats render the same detected {phase} , guidance , next command , and advisory findings , with json built via serde_json
    MUST text_next_command: text output always ends with a concrete next command for the detected {phase}
    MUST json_via_serde: the json branch uses serde_json rather than hand-rolled escaping
    MUST findings_rendered:
      | each advisory finding renders in both formats -- in text the line ends with its remediation hint , in json it serializes as a `mast_lint::Result` via serde with no
      | hand-rolled escaping
    MUST shape_invariance: the json object key set is invariant across phases ; an absent signal is null , never omitted

Rule R6.narrow-fix [active $run_doctor]
  Given `mast doctor --fix`
  Then the only mutation doctor performs is the idempotent P0-to-P1 `spec init` ; every later phase prints a suggested command and writes nothing
    MUST init_only: --fix at P0 runs run_spec_init through its canonical pipeline then re-diagnoses ; at P1 and beyond it is read-only
    MUST read_only_default: without --fix , doctor never writes to disk
    success.fix_idempotent: `mast doctor --fix` twice on a bare repo leaves one mast.toml , a specs dir , a vocabulary.mtypes , and a placeholder .mastignore , exiting 0 both times

Rule R7.corpus-findings-projection [active $detect_phase]
  Given doctor surfaces a corpus-level finding -- a stale target , an unresolved ref , a broken cross-spec link
  Then that finding MUST be a {findings_projection} of `mast_lint::check()` , never independently re-derived by doctor
    MUST single_pass: doctor calls `mast_lint::check(root, None)` and reads its `Vec<mast_lint::Result>` ; it MUST NOT reimplement any per-file or linker check
    MUST inherits_drift:
      | a target that no longer resolves to code surfaces through the linker's `verify_file_ref_paths` as `FileRefPathMissing` or `FileRefMethodNotFound` , so doctor always
      | surfaces
      | a stale target as a finding ; it counts toward warningCount , and `healthy` reflects blockers and error-severity findings only
    MUST severity_preserved: doctor MUST NOT rewrite the `Severity` of any projected finding
    success.stale_target_surfaced:
      | a spec whose `$target @file=path#symbol` names a missing symbol yields a `FileRefMethodNotFound` finding in doctor output with warningCount >= 1 , never a silent diagnosis

Rule R8.advisory-check-catalog [active $DOCTOR_CHECKS $doctor_catalog_totality]
  Given doctor surfaces an environment finding outside the .mspec corpus -- a missing AGENTS.md , a missing sentinel zone , an unpaired CLAUDE.md , an uninstalled hook , a missing .mastignore , or a missing mast.toml key
  Then that finding MUST come from a closed DOCTOR_CHECKS catalog of {advisory_check} entries , doctor-owned and never wired into the lint pipeline
    MUST pure_checks: each catalog entry is a pure function over (corpus , config , root) returning `Vec<mast_lint::Result>` with the remediation text in the `hint` field
    MUST doctor_only:
      | the DOCTOR_CHECKS catalog MUST NOT be registered in CORE_VALIDATORS or LINK_VERIFIERS ; `mast lint` and `mast lint ci` never emit these advisory findings
    MUST closed_catalog:
      | the catalog is a closed registry guarded by a totality test -- a check struct absent from the registry MUST fail the test , mirroring
      | `schema/tests/it/catalog_registry_totality.rs`
    MUST advisory_severity: an advisory finding MUST NOT affect doctor's exit code ; doctor stays diagnostic-not-a-gate per R4
    success.sentinel_missing_surfaced:
      | a repo whose AGENTS.md lacks the mast sentinel zone yields one advisory finding whose `hint` names `mast context onboard`
