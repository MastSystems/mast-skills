spec: lint-reserved-prefixes
title: Per-file lint validator: reserved dotted constraint prefixes (success.*, invariant.*)
status: active
version: 1

uses { component:PerFileLint } from lint

Targets
  $reserved_check @file=lint/src/lib.rs#check_reserved_constraint_prefixes

Depends on
  lint-per-file >= 2
  lang-sci >= 2

Define
  reserved_prefix: a dotted constraint key whose first segment is either success or invariant ; the linter enforces placement , name shape , and uniqueness for these prefixes
  dotted_key:
    | a constraint key containing exactly one period , produced when the lexer absorbs an interior dot followed by an identifier-start character into a single IDENT token ; enables
    | reserved prefixes without adding keyword tokens or a DOT token type

Boundary
  in:
    | per-file validation of constraint keys carrying the reserved success or invariant first segment ; shape , placement , and uniqueness checks emitted as error findings against
    | the check_reserved_constraint_prefixes validator
  out:
    | the lexer absorption of dotted identifiers and the grammar of pipe-block multi-line bodies which are owned by lang-sci ; the broader per-file validator catalog and severity
    | table which are owned by lint-per-file ; cross-spec linker resolution of dotted placeholders ; semantic evaluation of whether named success criteria are satisfied

Compliance mast-governance
  certified: yes

Rule R1 [active $reserved_check]
  Cites lang-sci.R1
  Given a constraint key of the form "success.name : value" recognized as a {lang-sci.success_criterion} with a {reserved_prefix}
  Then the reserved-prefix validator validates the suffix shape and rejects a duplicate dotted name within the same rule
    MUST key_shape: the suffix after the dot starts with a lowercase letter and contains only lowercase letters , digits , and underscores , enforced by is_valid_suffix
    MUST bad_suffix_code: a suffix that does not match the identifier rule emits a FindingCode::ReservedKeyBadSuffix error
    MUST dedup: two success entries with the same dotted name within the same rule emit a FindingCode::DuplicateReservedKey error on the second occurrence , citing the first line
    MUST no_clause_placement:
      | the validator does not enforce clause placement because mast/3 attaches constraints as a flat list on the rule with no Given / When / Then association ; a success key is
      | not rejected for the clause it sits under

Rule R2 [active $reserved_check]
  Cites lang-sci.R1
  Given a constraint key of the form "invariant.name : value" recognized as a {lang-sci.invariant_criterion} with a {reserved_prefix}
  Then the reserved-prefix validator applies the same suffix-shape and duplicate checks to the invariant prefix that it applies to the success prefix
    MUST symmetric_shape: invariant suffixes are validated by the same is_valid_suffix rule as success suffixes ; the two prefixes share one name-shape contract with no asymmetry
    MUST symmetric_dedup: a duplicate invariant.name within the same rule emits FindingCode::DuplicateReservedKey on the second occurrence , exactly as for success keys
    MAY coexistence: per-clause invariant entries may appear alongside success entries and ordinary constraint keys without ordering requirements

Rule R3 [active $reserved_check]
  Cites lang-sci.R1
  Given one or more invariant-prefixed entries of the form "invariant.name : value" recognized as {lang-sci.invariant_criterion} entries
  Then the existing weasel-word and rationale-key validators scan their values and the reserved-prefix finding codes are wired to the two FindingCode variants
    MUST finding_codes: a bad suffix emits FindingCode::ReservedKeyBadSuffix and a duplicate emits FindingCode::DuplicateReservedKey , both at error severity
    MUST weasel_coverage: check_weasel_words scans {lang-sci.invariant_criterion} entry values for banned weasel words
    MUST rationale_coverage: check_rationale_keys scans {lang-sci.invariant_criterion} entry values for rationale and reason keys
