spec: lint-linker-verify
title: Verify-phase sub-check catalog: missing deps, unresolved refs, target conflicts, ref/target overlap, shadowing, and file ref paths
status: active
version: 3

uses { component:LinkerVerify } from lint

Targets
  $verify_graph @file=lint/src/lib.rs#verify_graph
  $verify_missing_deps @file=lint/src/lib.rs#verify_missing_deps
  $verify_spec_ref_resolution @file=lint/src/lib.rs#verify_spec_ref_resolution
  $verify_spec_constraint_resolution @file=lint/src/lib.rs#verify_spec_constraint_resolution
  $verify_unresolved_refs @file=lint/src/lib.rs#verify_unresolved_refs
  $verify_target_conflicts @file=lint/src/lib.rs#verify_target_conflicts
  $verify_ref_target_overlap @file=lint/src/lib.rs#verify_ref_target_overlap
  $verify_shadowing @file=lint/src/lib.rs#verify_shadowing
  $verify_file_ref_paths @file=lint/src/lib.rs#verify_file_ref_paths
  $any_depends_on @file=lint/src/lib.rs#any_depends_on
  $any_depends_on_from @file=lint/src/lib.rs#any_depends_on_from
  $file_ref_path @file=lint/src/lib.rs#FileRefPath

Depends on
  lint-linker-phases >= 1
  lang-ast >= 1

Define
  verify_phase:
    | the ordered pipeline of sub-checks run by verify_graph once the resolve phase has populated the spec_graph ; produces link_error values attributed to specs
  missing_dep_check:
    | the sub-check verify_missing_deps that flags a Depends on or extends target absent from the resolved Specs map
  spec_ref_resolution_check:
    | the sub-check verify_spec_ref_resolution that flags every spec-ref typed extension header field whose value does not resolve to a spec in the corpus ; for
    | multiple-cardinality extension fields each comma-separated element is resolved independently
  spec_constraint_resolution_check:
    | the sub-check verify_spec_constraint_resolution that flags every spec-constraint typed extension header field whose value fails to parse as `identifier [ ">=" integer ]` ,
    | whose identifier does not resolve to a spec in the corpus , or whose minimum-version constraint is not satisfied by the resolved spec 's version ; this sub-check replaces the
    | former standalone extends-resolution sub-check which is now folded into missing_dep_check for the core `extends` field
  unresolved_ref_check: the sub-check verify_unresolved_refs that flags any placeholder collected from rules or invariants that did not land in the spec Resolved map
  target_conflict_check: the sub-check verify_target_conflicts that flags same-granularity Targets claims on one normalized file path across two or more distinct specs
  ref_target_overlap_check: the sub-check verify_ref_target_overlap that flags a file targeted by one spec and referenced at an overlapping granularity by a different spec
  shadowing_check: the sub-check verify_shadowing that flags a local Define name equal to the spec ID of any Depends on entry
  file_ref_path_check: the sub-check verify_file_ref_paths that stats every @file= path from References and Targets and substring-searches for a declared Method symbol when present
  dependency_aware_suppression:
    | the behavior where target_conflict_check and ref_target_overlap_check drop diagnostics entirely when a Depends on edge connects the involved specs ; suppression is one-hop
    | only and never downgrades severity
  file_ref_path_normalization:
    | the transformation applied by file_ref_path that strips an @file= prefix and truncates at the first # or : character , yielding the on-disk path used for index keys and stat
    | calls
  target_set: the map built by build_file_index from normalized file path to the set of spec IDs that declared that file in Targets
  reference_set: the map built by build_file_index from normalized file path to the set of spec IDs that declared that file in References
  link_error_attribution: the rule that assigns a SpecID to every link_error ; cycle errors use an empty SpecID and every verify diagnostic names a specific spec
  status_new_skip: the exemption that removes a spec entirely from file_ref_path_check when its Status field equals new , recognizing that implementation files may not yet exist
  link_error_line:
    | the Line field on the link_error struct that carries the 1-based source line number of the offending construct when a verify sub-check can attribute its finding to a specific
    | line ; zero means unknown and is used only for graph-level findings such as cycle detection that have no single-line source
  finding_barrier:
    | the second validation axis carried per FindingCode , orthogonal to Severity and never rewritten downstream : Write means the finding blocks the write gate , Link means it
    | blocks the corpus gate ( mast lint check and CI ) but not the write , and Report means it holds no gate and is surfaced for a maintainer 's attention ; the barrier is static
    | per finding code and decoupled from both severity and the phase that computes it ; how much a finding matters stays on Severity , what it blocks is the barrier

Boundary
  in:
    | the semantics , severity , barrier , and suppression logic of each non-cite verify sub-check ; the relative ordering of the eight sub-checks this spec owns within
    | verify_graph up to and including file_ref_path_check ; link_error attribution and link_error_line population for every verify diagnostic ; the status new exemption on
    | file_ref_path_check ; and the IO semantics of file_ref_path_check including missing files , unreadable files , and substring search for a declared Method symbol
  out:
    | phase one collect semantics and phase two resolve semantics , which are governed by lint-linker-phases ; dependency graph construction and cycle detection , which are
    | governed by lint-linker-graph ; per-file lint validators run on a single spec , which are governed by lint-per-file ; the unified Check library entry point , which is
    | governed by lint-check ; CLI output formatting , which is governed by lint-link ; the cite verify sub-checks , their ordering after file_ref_path_check , the no-suppression
    | rule for stale pins , the retired-rule skip behavior , and the $cite_module layout including lockfile parsing and BLAKE3 hashing , all of which are governed by cites

Compliance mast-governance
  certified: yes

Invariant I1.verify_ordering [active]
  | verify_graph runs the eight sub-checks this spec owns in the fixed relative order missing_dep_check then spec_ref_resolution_check then spec_constraint_resolution_check then
  | unresolved_ref_check then target_conflict_check then ref_target_overlap_check then shadowing_check then file_ref_path_check ; the LINK_VERIFIERS registry interleaves checks
  | from other specs ( VerifyComponentBindings owned by march-typing and VerifyGovernance owned by gov-linker-verify run after shadowing_check and before file_ref_path_check ;
  | VerifyHeaderPaths , the cite sub-checks , and VerifyEdgeProofs slot after file_ref_path_check ) ; this spec constrains only the relative order of its own eight checks and
  | treats file_ref_path_check as the terminal check in its own catalog

Invariant I2.severity_preservation [active]
  no downstream consumer rewrites the Severity recorded by a sub-check ; suppression is all-or-nothing and never a severity downgrade

Invariant I3.spec_id_attribution [active]
  every link_error returned by a verify sub-check carries a non-empty SpecID naming a spec present in the graph

Invariant I4.suppression_one_hop [active]
  dependency_aware_suppression inspects only direct Depends on edges and never transitively walks the dependency graph

Invariant I5.file_ref_severity_table [active]
  the per-outcome severities of file_ref_path_check are missing path is error , unreadable file is error , and Method symbol absent from file bytes is warning

Invariant I6.severity_catalog [active]
  | missing_dep_check is error , spec_ref_resolution_check is error , spec_constraint_resolution_check is error , unresolved_ref_check is error , target_conflict_check is warning ,
  | ref_target_overlap_check is warning , shadowing_check is warning , and file_ref_path_check is error for missing paths and read errors and warning for symbol not found

Invariant I7.line_attribution [active]
  | every verify sub-check populates the {link_error_line} field with the source line of the offending construct when available ; sub-checks MUST NOT emit a zero Line for a finding
  | whose source position is known

Invariant I8.barrier_catalog [active]
  | the {finding_barrier} of each verify sub-check this spec owns is missing_dep_check Link , spec_ref_resolution_check Link , spec_constraint_resolution_check Link ,
  | unresolved_ref_check Link , file_ref_path_check Link for missing paths and read errors , target_conflict_check Report , ref_target_overlap_check Report , shadowing_check Report
  | , and file_ref_path_check Report for a Method symbol absent from file bytes ; no verify sub-check holds the Write barrier , because a cross-spec finding gates the corpus and
  | never the write ( text is the source of truth , so a transiently unlinked corpus is visible and recoverable ) ; this companion to severity_catalog is a per-check catalog , not
  | a function of severity

Invariant I9.barrier_preservation [active]
  | the {finding_barrier} of a finding is fixed by its FindingCode and is never rewritten by a downstream consumer ; exactly as severity_preservation holds for severity , the
  | barrier is read , not mutated , and the write gate consults it without recomputation

Rule R1 [active $verify_graph]
  Given the resolve phase completes without a cycle
  Then {verify_phase} runs its sub-checks in the fixed ordering captured by invariant verify_ordering and accumulates each diagnostic into spec_graph Errors
    MUST single_invocation: each sub-check runs exactly once per Link call
    MUST accumulation: each sub-check appends zero or more link_error values ; none replace or rewrite entries from earlier sub-checks
    MUST helper_reuse: target_conflict_check and ref_target_overlap_check share the target_set and reference_set built once by build_file_index

Rule R2 [active $verify_missing_deps]
  Given a spec Depends on or extends target is absent from the resolved Specs map
  Then {missing_dep_check} emits a link_error attributed to the importing or extending spec
    MUST severity: the emitted link_error carries Severity error
    MUST message_shape: the message is "depends on unknown spec" followed by the quoted missing spec ID , or "extends unknown spec" followed by the quoted missing spec ID
    MUST scope: the check visits every Depends on entry and the ExtendsID of every unlinked spec , not only specs that also reached the resolve phase

Rule R3 [active $verify_unresolved_refs]
  Given a placeholder collected from rules or invariants does not appear in a spec Resolved map after resolve completes
  Then {unresolved_ref_check} emits a link_error attributed to that spec
    MUST severity: the emitted link_error carries Severity error
    MUST message_shape: the message is "unresolved reference" followed by the raw placeholder wrapped in braces , including any dotted prefix
    MUST coverage: the collector visits Given , When , Then , and Invariants segments and deduplicates by placeholder name

Rule R4 [active $verify_target_conflicts]
  Given two or more distinct specs claim the same normalized file path at the same granularity , meaning an identical # or : fragment or at least one fragment-less whole-file claim
  Then {target_conflict_check} evaluates {dependency_aware_suppression} pairwise per granularity group and either emits a single link_error over the surviving specs or drops the conflict
    MUST severity: the surviving link_error carries Severity warning
    MUST fragment_scope:
      | targets with distinct fragments on the same file do not conflict ; a fragment-less target is a whole-file claim and conflicts with every other claim on that file
    MUST per_file_emission:
      | at most one link_error is emitted per file : the union of survivors across granularity groups forms the reported cluster , and the fragment is appended to the path in the
      | message only when exactly one fragment-scoped group survives
    MUST suppression:
      | suppression is pairwise : a (from , to) pair is dropped when from directly Depends on to or to directly Depends on from ; a granularity group is dropped entirely only when
      | fewer than two specs survive , so an unrelated third spec keeps its warning
    MUST attribution: the surviving diagnostic uses the first spec ID in the sorted surviving set as SpecID
    MUST message_shape: the message names the normalized file path , with the fragment appended when the conflict is fragment-scoped , and the sorted list of surviving spec IDs
    MUST dedup: granularity groups are computed over unique spec IDs so a single spec targeting the same file with multiple # or : fragments is never a self-conflict

Rule R5 [active $verify_ref_target_overlap]
  Given one spec declares a file in References and a different spec declares the same normalized file path in Targets at an overlapping granularity
  Then {ref_target_overlap_check} evaluates {dependency_aware_suppression} per cross-reference and either emits a single link_error per file or drops the overlap
    MUST severity: the surviving link_error carries Severity warning
    MUST fragment_scope:
      | a fragment-less reference overlaps any target on the file ; a fragment-bearing reference overlaps only same-fragment targets or fragment-less whole-file targets ;
      | references and targets with distinct fragments do not overlap
    MUST per_file_emission:
      | at most one link_error is emitted per file : surviving cross-references and the union of the targets they overlap form a single aggregate diagnostic
    MUST suppression:
      | when the referencing spec directly Depends on any of the targeting specs it overlaps , that cross-reference is dropped entirely ; the check is asymmetric and only
      | suppresses in the reference-to-target direction
    MUST same_spec_allowed:
      | a spec that references and targets the same file is never flagged because the check excludes IDs that appear in both target_set and reference_set for that file
    MUST attribution: the surviving diagnostic uses the first targeting spec ID in the sorted implicated set as SpecID
    MUST message_shape: the message names the normalized file path , the sorted list of implicated targeting specs , and the sorted list of surviving referencing specs

Rule R6 [active $verify_shadowing]
  Given a spec has a local Define name that matches the spec ID of one of its Depends on entries
  Then {shadowing_check} emits a link_error attributed to the shadowing spec
    MUST severity: the emitted link_error carries Severity warning
    MUST message_shape: the message is "local Define" followed by the quoted name followed by "shadows imported spec ID"
    MUST attribution: the emitted link_error carries the shadowing spec ID as SpecID

Rule R7 [active $verify_file_ref_paths]
  Given a spec has References or Targets with @file= entries and its Status is not new
  Then {file_ref_path_check} stats each normalized path relative to the linker root and produces diagnostics per invariant file_ref_severity_table
    MUST status_new_exemption: when the spec Status equals new the spec is skipped entirely to implement {status_new_skip}
    MUST missing_file: when os.Stat reports the path does not exist the diagnostic severity is error and the message names the missing path
    MUST read_error: when the file exists but cannot be read the diagnostic severity is error and the message names the path and underlying error
    MUST symbol_missing:
      | when the file exists and a Method symbol is declared but the file bytes do not contain the Method literal as a substring the diagnostic severity is warning and the message
      | names the symbol and the file
    MUST substring_heuristic: the symbol check is a cheap substring match and does not parse the file , so a symbol name appearing inside a comment or string literal is accepted
    MUST attribution: every emitted link_error carries the declaring spec ID as SpecID

Rule R8 [active $file_ref_path]
  Given an @file= literal is used as a key in target_set or reference_set
  Then {file_ref_path_normalization} strips the @file= prefix and truncates at the first # or : character , yielding the shared key used for conflict and overlap detection
    MUST multi_fragment:
      | two Targets in one spec that differ only in # or : fragment share the same normalized key , so a single spec holding both remains a single entry in the target_set for that
      | file
    MUST idempotent: repeated application of the normalization produces the same path

Rule R9 [active $any_depends_on $any_depends_on_from]
  Given two sub-checks evaluate {dependency_aware_suppression}
  Then target_conflict_check filters its cluster pairwise via classify_pair_symmetric and ref_target_overlap_check uses any_depends_on_from with explicit directionality
    MUST pairwise_target_conflict:
      | target_conflict_check filters the conflicting ID set pairwise before emitting , dropping only the (from , to) pairs where from Depends on to or to Depends on from ; an
      | unrelated third spec in the cluster keeps its warning
    MUST any_depends_on_from_shape: any_depends_on_from returns true when the given source spec directly depends on any spec in the provided target ID set
    MUST one_hop_scope: the symmetric pair classifier and any_depends_on_from inspect only direct Depends on edges and never walk the dependency graph transitively
    MUST NOT no_downgrade:
      | both helpers implement suppression , not severity downgrade ; the caller drops the suppressed pair or diagnostic entirely when the helper returns true , and MUST NOT mutate
      | severity

Rule R10 [active $verify_graph]
  Given any verify sub-check other than cycle detection emits a link_error
  Then
    | the error conforms to invariant spec_id_attribution with the SpecID populated according to {link_error_attribution} and the {link_error_line} populated with the source line
    | of the offending construct when known
    MUST missing_dep: attributed to the importing or extending spec
    MUST unresolved_ref: attributed to the spec containing the placeholder
    MUST target_conflict: attributed to the first spec ID in the sorted conflicting set
    MUST ref_target_overlap: attributed to the first spec ID in the sorted targeting set
    MUST shadowing: attributed to the spec defining the shadow
    MUST file_ref_path: attributed to the spec declaring the reference or target
    MUST spec_ref_resolution: attributed to the spec declaring the extension header field , with the Line pointing at the offending HeaderField source line
    MUST spec_constraint_resolution: attributed to the spec declaring the extension header field , with the Line pointing at the offending HeaderField source line

Rule R11 [active $verify_spec_ref_resolution]
  Cites custom-headers.R8
  Given a spec has an extension header field whose schema type is spec-ref
  Then {spec_ref_resolution_check} resolves each value element against the graph and emits a link_error per unresolved element
    severity: error
    multiple_cardinality: for a field declared `multiple` the value is split on commas and each element is resolved independently so a single field can contribute multiple errors
    single_cardinality: for a field declared `single` the entire value is treated as one spec ID and any comma is part of the value
    skip_core_only: when the effective schema is the core schema alone with no extension fields the sub-check is a no-op
    attribution: every emitted link_error names the declaring spec as SpecID and the HeaderField source line as {link_error_line}

Rule R12 [active $verify_spec_constraint_resolution]
  Cites custom-headers.R8
  Given a spec has an extension header field whose schema type is spec-constraint
  Then
    | {spec_constraint_resolution_check} parses the value as identifier optionally followed by `>=` and a non-negative integer , resolves the identifier , and checks the version
    | constraint when present
    severity: error
    malformed_value: a value that fails the identifier regex emits one link_error with a message naming the bad value
    unresolved_spec_id: a value whose identifier does not match any spec in the graph emits one link_error with a message naming the missing spec
    version_mismatch:
      | when the identifier resolves but the target spec 's version is less than the required minimum a link_error is emitted with a message that cites the required and actual
      | versions
    core_extends_exemption:
      | the core `extends` field is not re-checked here ; missing_dep_check and resolveSpec handle the core extends field exclusively to avoid duplicate diagnostics
    attribution: every emitted link_error names the declaring spec as SpecID and the HeaderField source line as {link_error_line}

Rule R13 [retired]
  Cites cites.R7
  Given the verify phase has completed file_ref_path_check
  Then the cite verify sub-checks run per cites.R7
    retired: cite verify sub-check semantics , ordering , and suppression are owned by cites and MUST NOT be duplicated here

Rule R14 [retired]
  Cites cites.R8
  Given the cite sub-checks require lockfile parsing and BLAKE3 hashing
  Then these responsibilities live in the lint cite module per cites.R8 and the cites zero-deps invariant
    retired: cite module layout , canonical body construction , and hash prefix format are owned by cites and MUST NOT be duplicated here

Rule R15.constitution-exemption [active $verify_target_conflicts $verify_ref_target_overlap]
  Given a spec whose kind header resolves to constitution declares Targets or References
  Then its targets and references MUST be excluded from target-conflict and ref/target-overlap set formation before granularity grouping
    MUST set_formation:
      | the exclusion happens at claimant-set construction in both sub-checks , so a constitution footprint spanning the repository generates no conflict or overlap noise
    MUST kind_source: constitution detection uses the SpecKind header classification , not a hand-rolled header scan
    MUST non_constitution_unaffected: conflicts and overlaps among the remaining non-constitution specs on the same file still fire
    MUST NOT suppression_not_downgrade: the exemption drops findings entirely and never mutates severity
