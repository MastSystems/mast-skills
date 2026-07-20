spec: gov-compliance
title: Compliance certification: certify/pending/waive states, ratchet invariant, severity modulation
status: active
version: 1

uses { component:PerFileLint, component:LinkerVerify, component:Linker } from lint
uses { component:Parser } from lang

References
  $march_ast @file=lang/ast/src/lib.rs
  $grammar @file=grammar/spec.ebnf

Targets
  $linter @file=lint/src/lib.rs#lint
  $linker @file=lint/src/lib.rs#verify_graph
  $collect_compliance @file=lint/src/lib.rs#check_compliance_block
  $parse_compliance_prefix @file=lang/parser/src/lib.rs#parse_compliance_block
  $compliance_severity @file=lint/src/gov_verify.rs#compliance_severity_fn
  $compliance_check @file=lint/src/gov_verify.rs#compliance_check

Depends on
  gov-constitution >= 1
  gov-domain-enforcement >= 1
  lint-linker-phases >= 2
  lint-linker-verify >= 1

Define
  compliance_block:
    | a set of per-constitution compliance header fields on a `.march` file that declare rule-level certification states ; for a constitution with ID `C` the fields are
    | `certify-C:` , `pending-C:` , and `waive-C:` where C is the constitution spec ID ; parsed by the existing `header_field` production (`identifier ":" text_to_eol`) with no
    | grammar additions
  compliance_state:
    | one of three per-rule states within a {compliance_block} that determines how violations of the referenced constitutional rule are reported ; the states are certified ,
    | pending , and waived
  certified_state:
    | the {compliance_state} denoted by the `certify-<C>:` header field , indicating the domain asserts full compliance with the listed rule IDs ; violations produce error-severity
    | findings and the state is subject to the {ratchet_invariant}
  pending_state:
    | the {compliance_state} denoted by the `pending-<C>:` header field or implied by the absence of any compliance entry for a rule ID , indicating the domain has not yet
    | certified compliance ; violations produce warning-severity findings
  waived_state:
    | the {compliance_state} denoted by the `waive-<C>:` header field , indicating the domain has determined the rule does not apply ; the entry requires a {waive_justification}
    | and violations produce info-severity findings
  uncertified_rule:
    | a rule ID included in the enforced tier's resolved rule set but not listed in any `certify-<C>:` , `pending-<C>:` , or `waive-<C>:` entry within the {compliance_block} ;
    | treated identically to {pending_state}
  ratchet_invariant:
    | the forward-only invariant stating that once a rule ID appears in a `certify-<C>:` entry on a base branch , it cannot be removed or moved to `pending-<C>:` or `waive-<C>:` in
    | a subsequent commit ; enforced by the `enforces/certify-ratchet` linker check
  waive_justification:
    | a quoted string following one or more rule IDs in a `waive-<C>:` entry , providing the rationale for non-compliance ; the linter rejects bare `waive-<C>:` entries without
    | this string
  full_certification:
    | the state in which every rule in the enforced tier's resolved rule set appears in `certify-<C>:` entries with none in `pending-<C>:` or `waive-<C>:` ; indicates complete
    | compliance
  severity_modulation:
    | the mechanism by which the linter adjusts the severity of a constitutional compliance finding based on the {compliance_state} of the rule , the constitution's spec status ,
    | and the individual rule's status chip
  draft_cap: the severity ceiling applied when the constitution spec has `status: draft` ; all compliance findings are capped at info regardless of {compliance_state}
  new_chip_cap:
    | the severity ceiling applied when a constitutional rule carries a `[pending]` status chip ; compliance findings for that rule are capped at warning regardless of
    | {compliance_state}

Boundary
  in:
    | the three compliance states (certify , pending , waive) and their per-rule semantics in `.march` files ; the {ratchet_invariant} for certified rules ; {severity_modulation}
    | based on compliance state , constitution status , and rule chip ; the four compliance lint checks (`enforces/compliance-valid` , `enforces/waive-reason-required` ,
    | `enforces/certify-ratchet` , `enforces/compliance-severity`) ; the {waive_justification} requirement ; {full_certification} semantics ; the {uncertified_rule}
    | default-to-pending behavior
  out:
    | the `enforces:` header syntax and bracket validation which are owned by gov-domain-enforcement ; the Tiers block syntax and tier value validation which are owned by
    | gov-constitution ; governance binding through Targets path matching which is owned by gov-domain-enforcement ; the `kind: constitution` header field definition which is owned
    | by gov-constitution ; CLI discoverability commands for compliance status (`mast list constitutions` , `mast describe governance`) ; store facet methods for compliance indices
    | ; base-branch corpus loading infrastructure required by the {ratchet_invariant} check which is a prerequisite implementation detail not owned by this spec

Compliance mast-governance
  certified: yes

Invariant I1.default_pending [active]
  | any rule in the enforced tier not listed in `certify-<C>:` , `pending-<C>:` , or `waive-<C>:` is {uncertified_rule} and treated as {pending_state} ; a bare `enforces:` with no
  | {compliance_block} produces warnings for all violations and never errors

Invariant I2.ratchet_forward_only [active]
  the {ratchet_invariant} is enforced in a single direction ; certified rules can be added but never removed , moved to pending , or moved to waived

Invariant I3.grammar_zero_cost [active]
  | in mast/3 compliance entries are NOT top-level header fields ; the indented `Compliance <constitution>` block is parsed by a dedicated `compliance_block` production in
  | `grammar/spec-v3.ebnf` carrying a small bounded grammar cost , rather than reusing the `header_field` production for `certify-<C>:` , `pending-<C>:` , `waive-<C>:` fields at
  | zero grammar cost as mast/2 did

Invariant I4.severity_table [active]
  | the complete severity mapping is certified plus violation equals error (regardless of constitution status or rule chip) , pending plus violation equals warning , waived equals
  | info , constitution status draft caps non-certified at info , rule new chip caps non-certified at warning

Rule R1 [active $collect_compliance]
  Given a `.march` file declares an `enforces:` header referencing constitution C
  Then the {compliance_block} MUST be expressed as separate header fields keyed by constitution ID
    MUST three_prefixes: the three field prefixes are `certify-<C>:` , `pending-<C>:` , and `waive-<C>:` where `<C>` is the constitution spec ID
    MUST certify_semantics: the `certify-<C>:` field declares rule IDs the domain asserts full compliance with ; violations produce error-severity findings
    MUST pending_semantics: the `pending-<C>:` field declares rule IDs the domain has not yet certified ; violations produce warning-severity findings
    MUST waive_semantics:
      | the `waive-<C>:` field declares rule IDs the domain has determined do not apply ; it requires a {waive_justification} and violations produce info-severity findings
    MUST top_level_headers:
      | in mast/3 compliance entries are indented sub-entries under a `Compliance <constitution>` block header (one block per constitution) , NOT top-level header fields ; the
      | block carries `enforces:` (on `.march`) plus indented `certified:` , `pending:` , and `waive:` entries per the "Compliance Block Patterns" section of docs/MAST_V3_SPEC.md ;
      | this is intentionally spec-ahead-of-code and supersedes the mast/2 top-level `certify-<C>:` / `pending-<C>:` / `waive-<C>:` header-field form

Rule R2 [active $compliance_check]
  Given a `.march` file declares `enforces:` with no {compliance_block}
  Then every rule in the enforced tier's resolved rule set is {uncertified_rule} and treated as {pending_state}
    MUST default_pending:
      | a bare `enforces: ci-gates[strict]` with no corresponding `certify-ci-gates:` , `pending-ci-gates:` , or `waive-ci-gates:` fields treats all rules as pending
    MUST warning_not_error: violations of {uncertified_rule} rules produce warning-severity findings and never errors
    MUST backward_compatible:
      | existing `.march` files that declare `enforces:` without compliance entries continue to function without modification ; they see warnings for all violations

Rule R3 [active $compliance_check]
  Given a `.march` file declares `enforces:` with a {compliance_block} that does not list every rule in the enforced tier
  Then any rule in the tier not listed in `certify-<C>:` , `pending-<C>:` , or `waive-<C>:` is {uncertified_rule} and defaults to {pending_state}
    MUST implicit_pending: rule IDs not mentioned in any compliance entry are treated identically to explicitly listed `pending-<C>:` rule IDs
    MUST no_exhaustive_requirement: the {compliance_block} is not required to list every rule in the tier ; unlisted rules default to pending

Rule R4 [active $compliance_check]
  Given a constitution adds a new rule to a tier
  Then every domain enforcing that tier sees the new rule as {uncertified_rule} with {pending_state}
    MUST ci_safe: adding a new constitutional rule to a tier MUST NOT break CI for any domain that enforces that tier
    MUST warning_on_violation: violations of the new rule produce warnings until the domain explicitly certifies it
    MUST no_domain_update_required: domains are not required to update their {compliance_block} when a new rule is added to the constitution ; the rule enters as pending-by-default

Rule R5 [active $collect_compliance]
  Given a domain's `certify-<C>:` entry in a {compliance_block}
  Then `certify-<C>:` lists comma-separated rule IDs that the domain asserts compliance with
    MUST rule_id_list: the value after `certify-<C>:` is a comma-separated list of rule IDs of the form `R` followed by a positive integer
    MUST error_on_violation: any violation of a certified rule produces an error-severity finding that blocks CI
    MUST multiple_entries: a {compliance_block} MAY contain multiple `certify-<C>:` lines ; the union of all listed rule IDs forms the certified set

Rule R6 [active $linker]
  Given a rule ID appears in `certify-<C>:` on the base branch of a repository
  Then the {ratchet_invariant} prevents removal or regression of that certification
    MUST no_removal: a rule ID present in `certify-<C>:` on the base branch cannot be removed from `certify-<C>:` in a subsequent commit
    MUST no_regression_to_pending: a rule ID present in `certify-<C>:` on the base branch cannot be moved to `pending-<C>:` in a subsequent commit
    MUST no_regression_to_waived: a rule ID present in `certify-<C>:` on the base branch cannot be moved to `waive-<C>:` in a subsequent commit
    MUST linker_phase: the ratchet check runs in the linker verify phase where base-branch comparison is available
    MUST base_branch_comparison: the check compares the current branch's compliance entries against the base branch's compliance entries for the same `enforces:` line
    open: the ratchet check requires base-branch corpus loading which is new infrastructure ; the check is skipped when no base branch is available (initial commit or non-CI
    open: context) and is a CI-only feature

Rule R7 [active $collect_compliance]
  Given a domain's `waive-<C>:` entry in a {compliance_block}
  Then `waive-<C>:` MUST include both rule IDs and a quoted {waive_justification} string
    MUST justification_required: every `waive-<C>:` entry MUST include a quoted string explaining why the domain does not comply
    MUST quoted_string: the justification is a double-quoted string following the rule ID or rule ID list
    MUST bare_waive_rejected: a `waive-<C>:` entry with rule IDs but no quoted justification is rejected by the linter
    MUST info_severity: violations of waived rules produce info-severity findings that never block CI
    MUST waive_removable: unlike `certify-<C>:` , removing a `waive-<C>:` entry is permitted and indicates the domain is ready to comply with the rule

Rule R8 [active $compliance_check]
  Given a domain's {compliance_block} lists every rule in the enforced tier under `certify-<C>:`
  When no rules appear in `pending-<C>:` or `waive-<C>:` entries
  Then the domain achieves {full_certification} for that constitution at that tier
    MUST all_certified: {full_certification} requires every rule in the tier's resolved rule set to appear in `certify-<C>:` entries
    MUST none_pending: {full_certification} requires zero rules in `pending-<C>:` entries
    MUST none_waived: {full_certification} requires zero rules in `waive-<C>:` entries
    MUST error_on_any_violation: under {full_certification} any constitutional violation is an immediate error

Rule R9 [active $compliance_severity]
  Given the linter evaluates a constitutional compliance finding for a certified rule
  Then the finding severity MUST be error
    MUST certified_error: a violation of a rule listed in `certify-<C>:` always produces an error-severity finding
    MUST overrides_draft_cap:
      | the certified-equals-error mapping overrides {draft_cap} ; a domain that explicitly certifies a rule in a draft constitution has accepted error-severity consequences and
      | the draft cap does not apply to certified rules
    success.certified_overrides_draft:
      | the `severity_certified_is_always_error` test in lint/src/gov_verify.rs asserts `compliance_severity_fn` returns Error for a certified rule across every constitution
      | lifecycle including Draft

Rule R10 [active $compliance_severity]
  Given the linter evaluates a constitutional compliance finding for a pending or uncertified rule
  Then the finding severity MUST be warning
    MUST pending_warning: a violation of a rule in `pending-<C>:` or an {uncertified_rule} produces a warning-severity finding
    MUST never_error: pending rules never produce error-severity findings regardless of the constitution's status
    MUST ci_non_blocking: warnings do not block CI in the default `mast lint ci .` configuration

Rule R11 [active $compliance_severity]
  Given the linter evaluates a constitutional compliance finding for a waived rule
  Then the finding severity MUST be info
    MUST waived_info: a violation of a rule in `waive-<C>:` produces an info-severity finding
    MUST advisory_only: info-severity findings are advisory and never block CI
    MUST justification_visible: the info finding MUST include or reference the {waive_justification} text so reviewers understand why the rule is waived

Rule R12 [active $compliance_severity]
  Given the linter evaluates a constitutional compliance finding and the constitution spec has `status: draft` or the individual rule carries a new status chip
  Then {severity_modulation} applies the {draft_cap} or {new_chip_cap} ceiling
    MUST draft_caps_non_certified:
      | when the constitution spec has `status: draft` compliance findings for pending and uncertified rules are capped at info ; certified rules retain error severity per R9
      | because explicit certification signals intent to enforce
    MUST new_chip_caps_warning:
      | when an individual constitutional rule carries a new status chip compliance findings for that rule are capped at warning regardless of {compliance_state}
    MUST cap_is_ceiling: the cap is a ceiling not a floor ; a waived rule in a draft constitution remains info , not elevated
    MUST cap_precedence: {draft_cap} takes precedence over {new_chip_cap} when both apply ; draft caps at info which is lower than warning

Rule R13 [active $compliance_check]
  Given the per-file linter validates `.march` compliance entries
  Then
    | the linter MUST emit an error finding with code `enforces/compliance-valid` when a rule ID in `certify-<C>:` , `pending-<C>:` , or `waive-<C>:` does not exist in the
    | referenced constitution or is not included in the enforced tier
    MUST rule_exists: every rule ID in a compliance entry must correspond to a Rule declared in the referenced constitution spec
    MUST rule_in_tier:
      | every rule ID in a compliance entry must be included in the enforced tier's resolved rule set ; a rule that exists in the constitution but is not in the enforced tier is
      | rejected
    MUST severity: the finding carries Severity error
    MUST cross_spec_resolution: this check requires cross-spec resolution and runs in the linker verify phase
    MUST per_entry: one error finding per invalid rule ID , not a single summary

Rule R14 [active $compliance_check]
  Given the per-file linter validates `.march` compliance entries
  Then the linter MUST emit an error finding with code `enforces/waive-reason-required` when a `waive:` entry lacks a quoted {waive_justification}
    MUST bare_waive_error: a `waive-<C>:` entry with rule IDs but no quoted string is an error
    MUST severity: the finding carries Severity error
    MUST message: the message names the `waive-<C>:` entry and states that a quoted justification is required
    MUST per_entry: one error finding per `waive-<C>:` line that lacks a justification

Rule R15 [active $linker]
  Given the linker verify phase compares compliance entries against the base branch
  Then
    | the linker MUST emit an error finding with code `enforces/certify-ratchet` when a rule ID present in `certify-<C>:` on the base branch is absent from `certify-<C>:` on the
    | current branch
    MUST severity: the finding carries Severity error
    MUST forward_only: the check enforces the {ratchet_invariant} ; regression from certified to pending or waived is an error
    MUST base_branch_required:
      | the check is skipped when no base branch is available (initial commit or non-CI context) ; base-branch corpus loading is new infrastructure and this check is a CI-only
      | feature
    MUST per_rule: one error finding per rule ID that regresses , not a single summary
    MUST message: the message names the rule ID and states that certified rules cannot regress
    open: base-branch corpus loading requires new infrastructure to load and parse the base branch's `.march` files for comparison ; this is a prerequisite implementation detail

Rule R16 [active $compliance_severity]
  Given the linker evaluates constitutional compliance findings per domain
  Then the linker MUST apply {severity_modulation} to each finding based on the rule's {compliance_state} , the constitution's spec status , and the rule's status chip
    MUST lookup_state:
      | for each rule violation the linker determines the rule's {compliance_state} by checking the domain's {compliance_block} entries ; rules not listed default to
      | {pending_state}
    MUST apply_table: the severity is set per invariant.severity_table: certified equals error , pending equals warning , waived equals info
    MUST apply_caps: after setting base severity the linker applies {draft_cap} and {new_chip_cap} ceilings per R12
    MUST finding_code: the modulated findings carry the code `enforces/compliance-severity`
    MUST replaces_bare: this check replaces bare `constitution/compliance` findings with compliance-aware severity per the modulation table

Rule R17 [active $compliance_severity]
  Given the linter evaluates a constitutional finding for a violation of an `Invariant I<n>` declared by a constitution in a domain that enforces it
  Then the finding severity MUST be error independent of the domain's {compliance_state}
    MUST always_error:
      | a violation of an enforced constitutional `Invariant I<n>` is always error-severity and blocks CI , regardless of any compliance state , constitution status , or rule chip
      | (Decision D1 , Option A -- invariants are non-certifiable always-error)
    MUST not_certifiable:
      | invariants are excluded from tier rule sets and cannot appear in any `certified:` , `pending:` , or `waive:` entry of a {compliance_block} ; there is therefore no
      | compliance state that could modulate their severity
    MUST no_modulation: {severity_modulation} , {draft_cap} , and {new_chip_cap} do not apply to invariant violations ; the always-error severity is fixed per gov-constitution I4

Rule R18 [pending]
  Given a `.mspec` behavioral spec declares a `Compliance <C>` block without an `enforces:` entry
  Then the block MAY carry per-rule `pending:` and `waive:` entries alongside `certified:`
    MUST mspec_per_rule:
      | the indented `certified:` , `pending:` , and `waive:` entries declare disjoint rule-ID sets of constitution C ; a rule ID MUST appear in at most one of the three states
    MUST mspec_waive_justification: every `.mspec` `waive:` entry MUST include a quoted {waive_justification} string
    MUST yes_excludes_per_rule: the `certified: yes` shorthand MUST NOT be combined with `pending:` or `waive:` entries
    MUST existence_checked: every rule ID listed MUST exist in the constitution declared rule set
