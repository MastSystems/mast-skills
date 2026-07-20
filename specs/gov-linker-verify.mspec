spec: gov-linker-verify
title: Governance linker verify: GovernanceIndex, roots overlap, compliance check, coverage
status: active
version: 1

uses { component:LinkerVerify, component:Linker } from lint

Targets
  $verify_graph @file=lint/src/lib.rs#verify_graph
  $governance_mod @file=lint/src/lib.rs#governance
  $governance_index @file=lint/src/gov_verify.rs#GovernanceIndex
  $roots_overlap @file=lint/src/gov_verify.rs#roots_overlap_check
  $enforces_target_valid @file=lint/src/gov_verify.rs#enforces_target_valid_check
  $compliance_check @file=lint/src/gov_verify.rs#compliance_check
  $coverage_check @file=lint/src/gov_verify.rs#coverage_check
  $structural_constraint @file=lint/src/gov_verify.rs#structural_constraint_check
  $compliance_severity @file=lint/src/gov_verify.rs#compliance_severity_fn
  $verify_governance @file=lint/src/gov_verify.rs#verify_governance
  $normalize_file_ref @file=lint/src/gov_verify.rs#normalize_file_ref

Depends on
  gov-constitution >= 1
  lint-kind-dispatch >= 1
  gov-domain-enforcement >= 1
  gov-compliance >= 1
  lint-linker-phases >= 2
  lint-linker-verify >= 1

Define
  governance_index:
    | a transient struct built once at the start of the verify phase alongside the targets and references indices ; it aggregates constitution views , domain enforcement records ,
    | and a roots prefix inverted index ; it lives in the VerifyCtx and is not persisted
  constitution_view:
    | a struct within the {governance_index} keyed by spec ID that captures the tier entries , the set of rule IDs declared in the constitution , and the constitution spec
    | lifecycle status
  domain_enforcement:
    | a struct within the {governance_index} keyed by domain spec ID that captures the roots directory prefixes and the list of enforcement records declared by the domain's
    | `.march` file
  tier_entry:
    | a struct within a {constitution_view} that holds the tier name , its ordinal position in the total order , and the resolved rule set expanded from `+` references and `R*`
    | wildcards
  enforcement_record:
    | a struct within a {domain_enforcement} that holds the referenced constitution spec ID , the tier name , and the three compliance sets (certified , pending , waived with
    | justification strings)
  roots_prefix_index:
    | an inverted index within the {governance_index} mapping normalized directory prefixes to domain spec IDs , sorted longest-first so that the first matching prefix is the most
    | specific domain
  verify_governance:
    | the LinkVerifier entry point for governance checks that receives the VerifyCtx containing the {governance_index} and dispatches to {roots_overlap_check} ,
    | {enforces_target_valid_check} , and per-enforcement {compliance_check} and {coverage_check}
  roots_overlap_check:
    | the verify sub-check that detects two `.march` files declaring roots values where one is a prefix of the other or they are identical ; ensures every source file maps to at
    | most one domain
  enforces_target_valid_check:
    | the verify sub-check that validates every `enforces:` header references a spec with `kind: constitution` and names a tier declared in that constitution's Tiers block
  compliance_check:
    | the core verify sub-check that collects governed specs via Targets path matching against roots and evaluates per-spec enforcement and domain-level attestation for each
    | enforcement relationship
  governed_spec_collection:
    | the algorithm within {compliance_check} that collects all `.mspec` specs whose Targets `@file=` paths prefix-match any of a domain's roots directory prefixes using the
    | {roots_prefix_index}
  per_spec_enforcement:
    | the enforcement strategy within {compliance_check} for rules that constrain per-crate or per-component properties ; the linter checks that specs bound to the domain have
    | required blocks , headers , or Targets entries
  domain_level_attestation:
    | the enforcement strategy within {compliance_check} for rules that constrain repository infrastructure ; the linter verifies the constitution spec itself has Targets pointing
    | at the infrastructure files and the enforcement declaration is a domain-level commitment
  coverage_check:
    | the opt-in verify sub-check that warns when a domain does not enforce an active constitution ; enabled via mast.toml or the `--strict` flag and not part of default `mast lint
    | ci .`
  compliance_severity_fn:
    | the function that determines finding severity based on the rule's compliance state , the constitution's lifecycle status , and the individual rule's status chip
  cross_domain_tier_resolution:
    | the algorithm that resolves which tier applies when a spec targets files in multiple domains enforcing the same constitution at different tiers ; uses `max()` over the tier
    | positions in the total order

Boundary
  in:
    | the GovernanceIndex construction from corpus data during the verify phase ; the four verify sub-checks ({roots_overlap_check} , {enforces_target_valid_check} ,
    | {compliance_check} , {coverage_check}) ; {governed_spec_collection} via Targets path matching against {roots_prefix_index} ; {per_spec_enforcement} and
    | {domain_level_attestation} strategies ; {compliance_severity_fn} modulation based on compliance state and constitution status ; {cross_domain_tier_resolution} via max() over
    | tier positions ; the VerifyGovernance LinkVerifier entry as a single unit in the verify phase
  out:
    | the Tiers block syntax and semantics which are owned by gov-constitution ; the `enforces:` and `roots:` header syntax and per-file validation which are owned by
    | gov-domain-enforcement ; the three compliance states (certify , pending , waive) and their per-rule semantics which are owned by gov-compliance ; the SpecKind enum and
    | kind-indexed dispatch which are owned by lint-kind-dispatch ; the three-phase linker contract which is owned by lint-linker-phases ; the existing non-governance verify
    | sub-checks which are owned by lint-linker-verify ; CLI discoverability commands for governance which are owned by gov-cli ; store facet methods for enforcement indices

Compliance mast-governance
  certified: yes

Invariant I1.no_fourth_phase [active]
  governance verification fits within the existing verify phase of the three-phase linker ; no fourth linker phase is introduced

Invariant I2.transient_index [active]
  the {governance_index} lives in the VerifyCtx for the duration of the verify phase and is not persisted to disk or stored in the Corpus

Invariant I3.single_verifier_entry [active]
  governance stays as one LinkVerifier entry ({verify_governance}) that dispatches internally to sub-checks ; it is not split into multiple top-level verifiers

Invariant I4.enforcement_iteration [active]
  {verify_governance} iterates over enforcement relationships (domain-constitution-tier triples) rather than iterating individual specs

Invariant I5.severity_no_rewrite [active]
  the severity assigned by {compliance_severity_fn} is final ; no downstream consumer rewrites it per lint-linker-verify invariant.severity_preservation

Rule R1 [active $governance_index]
  Given the linker verify phase constructs indices at verify-phase start
  Then the {governance_index} MUST be built once alongside the targets and references indices at the start of verify_graph in $verify_graph
    MUST single_construction: the {governance_index} is built exactly once per Link invocation during the verify phase
    MUST alongside_indices: construction happens at the same point where target_set and reference_set are built by buildFileIndex
    MUST conditional_presence: the {governance_index} is present when the corpus contains at least one `.march` file with `enforces:` or `roots:` headers and absent otherwise
    MUST threaded_via_ctx: the built index is stored in the VerifyCtx and passed to {verify_governance} by reference

Rule R2 [active $governance_index]
  Given the corpus contains specs with `kind: constitution`
  Then the {governance_index} MUST populate a {constitution_view} for each constitution spec keyed by spec ID
    MUST tiers: the {constitution_view} contains the ordered list of {tier_entry} values from the constitution's Tiers block
    MUST rule_ids: the {constitution_view} contains the set of all rule IDs declared in the constitution spec
    MUST status: the {constitution_view} captures the constitution spec's lifecycle status (draft , pending , active , retired) for use in {compliance_severity_fn}
    MUST resolved_rules:
      | each {tier_entry} within the view has its resolved rule set already expanded from `+` references and `R*` wildcards ; these are read from the pre-computed `resolved_rules:
      | Vec<RuleId>` stored on each TierEntry node by the per-file linter per gov-constitution

Rule R3 [active $governance_index]
  Given the corpus contains `.march` files with `enforces:` headers
  Then the {governance_index} MUST populate a {domain_enforcement} for each domain keyed by domain spec ID
    MUST roots: the {domain_enforcement} contains the list of `roots:` directory prefixes from the `.march` file
    MUST enforcements: the {domain_enforcement} contains the list of {enforcement_record} values parsed from `enforces:` headers
    MUST compliance_sets: each {enforcement_record} captures the certified , pending , and waived rule ID sets from the compliance block under its `enforces:` line

Rule R4 [active $governance_index]
  Given each {tier_entry} in a {constitution_view} has a name and position
  Then the {tier_entry} MUST carry the ordinal position and the fully resolved rule set
    MUST name: the tier name string from the Tiers block
    MUST position: the zero-based ordinal position of the tier in the Tiers block total order where position 0 is the least restrictive
    MUST resolved_rules:
      | the concrete set of rule IDs produced by expanding `+` tier references and the `R*` wildcard per gov-constitution ; read from the pre-computed resolved_rules Vec on the
      | TierEntry node

Rule R5 [active $governance_index]
  Given the {governance_index} needs to match file paths to domains efficiently
  Then the {roots_prefix_index} MUST be an inverted index of normalized directory prefixes sorted longest-first
    MUST inverted: the index maps each normalized roots prefix string to the domain spec ID that declared it
    MUST sorted_longest_first: entries are sorted by prefix length descending so the first match in a linear scan is the most specific (longest) prefix
    MUST normalized: prefix strings are normalized consistently with the file_ref_path_normalization from lint-linker-verify R8
    MUST disjoint_assumption:
      | the index assumes roots are non-overlapping per {roots_overlap_check} ; if overlap exists the check fires before the index is used for governance binding

Rule R6 [active $governance_index]
  Given the {governance_index} is built during the verify phase
  Then the index MUST be a transient structure that lives only in the VerifyCtx
    MUST not_persisted: the {governance_index} is not written to disk or SQLite
    MUST not_in_corpus: the {governance_index} is not stored in the Corpus or SpecGraph data structures
    MUST rebuilt_each_link: a fresh {governance_index} is built on every Link invocation ; there is no caching across invocations

Rule R7 [active $roots_overlap]
  Given the corpus contains multiple `.march` files each declaring `roots:` values
  Then {roots_overlap_check} MUST emit an error finding when two `.march` files declare `roots:` values where one is a prefix of the other or they are identical
    MUST severity: the finding carries Severity error
    MUST prefix_overlap: `roots: lang/` in one `.march` and `roots: lang/parser/` in another is an overlap because one is a prefix of the other
    MUST identity_overlap: `roots: store/` declared in two different `.march` files is an overlap
    MUST pairwise: the check is pairwise across all `.march` files in the corpus ; it does not compare roots within a single `.march` file that declares multiple roots
    MUST message: the finding message names both `.march` files and the overlapping roots values
    MUST disjoint_enforcement: this check enforces that every source file maps to at most one domain per gov-domain-enforcement invariant.disjoint_ownership

Rule R8 [active $enforces_target_valid]
  Given a `.march` file declares `enforces:` headers
  Then {enforces_target_valid_check} MUST validate that each `enforces:` reference points to a valid constitution at a valid tier
    MUST constitution_exists: the constitution identifier must resolve to a spec in the corpus ; an unresolved identifier is an error
    MUST constitution_kind: the resolved spec must have `kind: constitution` ; a spec without this kind is an error
    MUST tier_exists: the bracketed tier name must match a tier declared in the constitution's Tiers block ; an unrecognized tier name is an error
    MUST severity: all three sub-checks carry Severity error
    MUST per_enforces_line: each `enforces:` header is checked independently ; one finding per invalid reference

Rule R9 [active $compliance_check]
  Given a domain D enforces constitution C at tier T
  Then {compliance_check} MUST collect governed specs via {governed_spec_collection} and evaluate enforcement for each
    MUST collect_governed: the check uses the {roots_prefix_index} to find all `.mspec` specs whose Targets `@file=` paths prefix-match any of D's roots
    MUST targets_only: governance binds through Targets `@file=` paths only ; References paths do not trigger governance binding per gov-domain-enforcement R10
    MUST ungoverned_skip: specs with no Targets block or whose Targets paths do not match any domain roots are not subject to any domain constitution
    MUST per_enforcement: the check iterates each {enforcement_record} in each {domain_enforcement} rather than iterating individual specs

Rule R10 [active $compliance_check $normalize_file_ref]
  Given {governed_spec_collection} uses the {roots_prefix_index} to match specs to domains
  Then every Targets `@file=` path in every spec MUST be checked against the {roots_prefix_index}
    MUST all_targets: every `@file=` path in a spec's Targets block is checked , not just the first match
    MUST normalized_path: the Targets path is normalized by stripping `@file=` prefix and truncating at `#` or `:` per lint-linker-verify R8 before prefix matching
    MUST prefix_match: a spec is governed by domain D when a normalized Targets path has D's roots prefix as a string prefix
    MUST multi_domain: a spec whose Targets paths fall under multiple domains is subject to each domain's enforcement independently per the {cross_domain_tier_resolution} algorithm

Rule R11 [active $structural_constraint]
  Given {compliance_check} evaluates a governed spec against an enforcement relationship
  Then {per_spec_enforcement} applies structural checks on governed specs for rules that constrain per-crate or per-component properties
    MUST structural_checks: the linter checks that governed specs have required blocks , headers , or Targets entries as demanded by the constitution's rules
    MUST tier_scoped: only rules in the enforced tier's resolved rule set are checked ; rules outside the tier are ignored
    MUST compliance_aware: the severity of each finding is determined by {compliance_severity_fn} based on the rule's compliance state in the enforcement record

Rule R12 [active $compliance_check]
  Given {compliance_check} evaluates rules that constrain repository infrastructure
  Then {domain_level_attestation} verifies the constitution spec itself has Targets pointing at the infrastructure files
    MUST constitution_targets:
      | the linter checks that the constitution spec declares Targets entries pointing at the infrastructure files (CI workflows , release config , branch protection) that the rule
      | governs
    MUST not_per_spec: infrastructure rules are NOT checked per governed spec ; asking a data-plane spec to prove the PR title workflow exists is incorrect
    MUST enforcement_is_commitment:
      | the domain's `enforces:` declaration is a domain-level attestation that the infrastructure complies ; the linter validates the constitution's anchoring , not each governed
      | spec's

Rule R13 [active $coverage_check]
  Given the {coverage_check} evaluates unenforced constitutions
  Then the check MUST warn when a domain does not enforce an active constitution
    MUST severity: the finding carries Severity warning
    MUST active_only: the check considers only constitutions with `status: active` ; draft and new constitutions are not flagged
    MUST opt_in: the check is not part of default `mast lint ci .` ; it is enabled via `mast.toml` configuration or the `--strict` flag
    MUST per_domain: one warning finding per domain-constitution pair where the domain lacks an `enforces:` line for the constitution
    MUST useful_for_audits: the check supports governance audits by surfacing domains that have not adopted active constitutions

Rule R14 [active $compliance_check]
  Given a spec targets files in multiple domains enforcing the same constitution at different tiers
  Then {cross_domain_tier_resolution} MUST select the highest-ranked tier via `max()` over tier positions
    MUST max_over_positions: the winning tier is the one with the highest ordinal position in the constitution's Tiers block total order
    MUST superset_guarantee:
      | because tiers form a monotonically increasing chain per gov-constitution , the winning tier's resolved rule set is guaranteed to be a superset of every lower tier
    MUST report_winning: the linter reports which domain triggered the enforcement at the winning tier
    MUST well_defined: because tiers form a total order per gov-constitution , `max()` is always well-defined and no incomparable case can arise

Rule R15 [active $verify_governance]
  Given the three-phase linker contract defines collect , resolve , and verify
  Then governance verification MUST fit within the existing verify phase with no fourth phase
    MUST verify_only: all governance checks run inside the verify phase after resolve completes
    MUST no_new_phase: no fourth linker phase is introduced for governance
    MUST graph_available: the {governance_index} is built from the fully resolved SpecGraph which is available only after resolve completes
    MUST existing_contract: the governance checks conform to the LinkVerifier trait and the verify phase ordering per lint-linker-verify

Rule R16 [active $verify_governance]
  Given the verify phase runs a fixed sequence of sub-checks
  Then {verify_governance} MUST be one LinkVerifier entry in the verify sequence positioned last among the pure (non-IO) verifiers
    MUST single_entry: governance is registered as one LinkVerifier implementation , not split across multiple verifier entries
    MUST last_in_sequence:
      | {verify_governance} is the terminal entry of the pure slice of the LINK_VERIFIERS registry , running after all resolution checks (missing deps , spec ref and constraint
      | resolution , unresolved refs , target conflicts , ref/target overlap , shadowing , component bindings) and before the IO-touching verifiers (VerifyFileRefPaths ,
      | VerifyHeaderPaths , VerifyCites , VerifyEdgeProofs) per lint-linker-verify invariant.verify_ordering ; staying inside the pure slice guarantees governance sub-checks also
      | run under verify_graph_pure
    MUST internal_dispatch:
      | {verify_governance} dispatches internally to {roots_overlap_check} , {enforces_target_valid_check} , {compliance_check} , and optionally {coverage_check}
    MUST accumulation: the verify_governance entry appends zero or more link_error values to the verify phase diagnostics per lint-linker-verify R1

Rule R17 [active $verify_governance]
  Given {verify_governance} receives the VerifyCtx
  Then the verifier MUST iterate enforcement relationships rather than individual specs
    MUST enforcement_driven: the outer iteration walks domains and their enforcement records , not the full spec list
    MUST per_domain_per_constitution: for each domain D and each enforcement record in D's {domain_enforcement} , the verifier evaluates governance for the relevant governed specs
    MUST avoids_n_squared:
      | iterating by enforcement relationship avoids an N-specs times M-constitutions cross product ; each spec is checked only against the domains whose roots match its Targets
      | paths

Rule R18 [active $governance_index]
  Given the governance system must scale to new spec kinds
  Then adding a new kind MUST require only O(1) architectural changes
    MUST new_scan: adding a new kind requires one new scan pass in the {governance_index} builder to collect views for specs of that kind
    MUST new_relationship: adding a new kind requires one new relationship type in the {governance_index} data structures
    MUST new_verify: adding a new kind requires one new verify function called from {verify_governance}
    MUST no_phase_change: adding a new kind does not introduce a new linker phase
    MUST no_existing_change: existing verifiers and existing kind-specific scans are not modified when a new kind is added

Rule R19 [active $governance_index]
  Given the {governance_index} aggregates all governance data
  Then the index MUST be the extensible seam for adding new governance kinds
    MUST single_extension_point: new governance kinds extend the {governance_index} struct with new fields rather than creating parallel index structures
    MUST o1_architectural: each new kind adds one HashMap field , one scan pass , and one verify function ; the number of changes is constant regardless of corpus size
    MUST composable: the {verify_governance} dispatch can call the new verify function alongside existing checks without restructuring the dispatch logic

Rule R20 [active $compliance_severity]
  Given the linter evaluates a constitutional compliance finding
  Then {compliance_severity_fn} MUST determine the finding severity from the rule's compliance state , the constitution status , and the rule chip
    MUST waived_info: when the rule is in the waived set of the enforcement record the severity is info
    MUST draft_caps_non_certified:
      | when the constitution spec has `status: draft` the severity for pending and uncertified rules is capped at info ; certified rules retain error severity per gov-compliance
      | R9 because explicit certification signals intent to enforce
    MUST certified_error: when the rule is in the certified set of the enforcement record and a violation is found the severity is error regardless of constitution status
    MUST default_warning: when the rule is pending or uncertified (not in any compliance set) the severity is warning
    MUST evaluation_order: the function checks waived first , then certified , then draft constitution status cap on non-certified , then defaults to warning
    MUST new_chip_cap:
      | when an individual constitutional rule carries a `[pending]` status chip the severity is capped at warning regardless of compliance state per gov-compliance R12
