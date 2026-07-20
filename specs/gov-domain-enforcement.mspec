spec: gov-domain-enforcement
title: Domain enforcement: roots, enforces headers, governance binding through Targets path matching
status: active
version: 1

uses { component:PerFileLint, component:LinkerVerify, component:Linker } from lint
uses { component:Parser } from lang

References
  $march_ast @file=lang/ast/src/lib.rs
  $grammar @file=grammar/spec.ebnf
  $discover @file=index/src/lib.rs#discover

Targets
  $linter @file=lint/src/lib.rs#lint
  $linker @file=lint/src/lib.rs#verify_graph
  $parser @file=lang/parser/src/lib.rs
  $roots_validators @file=lint/src/lib.rs#check_march_roots_trailing_slash
  $enforces_validators @file=lint/src/lib.rs#check_march_enforces_syntax
  $roots_overlap @file=lint/src/gov_verify.rs#roots_overlap_check
  $enforces_target_valid @file=lint/src/gov_verify.rs#enforces_target_valid_check
  $compliance_check @file=lint/src/gov_verify.rs#compliance_check
  $domain_for_path @file=store/src/lib.rs#governance_for

Depends on
  gov-constitution >= 1
  lang-march >= 1
  lint-per-file >= 2
  lint-linker-verify >= 1
  index-discovery >= 2
  custom-headers >= 2
  data-plane >= 3

Define
  roots_header:
    | a `roots:` header field on a `.march` file declaring a directory prefix relative to the repository root that the domain owns ; the value is a path ending in `/` representing
    | a directory tree ; parsed by the existing `header_field` production (`identifier ":" text_to_eol`) with no grammar additions
  roots_prefix_match:
    | the matching semantics for {roots_header} values ; a file at path P belongs to domain D if any `roots:` value in D's `.march` file is a string prefix of P ; this is O(1) per
    | root and requires no globs or regex
  enforces_header:
    | an `enforces:` header field on a `.march` file declaring that the domain is subject to a constitution at a specific tier ; the value has the form `<constitution-id>` followed
    | by a bracketed `<tier-name>` where the identifier names a spec with `kind: constitution` and the tier name matches a tier declared in that constitution's Tiers block
  governance_binding:
    | the computed relationship between a spec and a domain's constitutional enforcement ; governance binds through {roots_prefix_match} combined with Targets `@file=` path
    | matching only -- a spec is governed by domain D's constitution C at tier T when any of the spec's Targets `@file=` paths prefix-match any of D's {roots_header} values ; only
    | `@file=` entries in the Targets block trigger governance binding ; References `@file=` entries and Targets entries without `@file=` do not trigger governance
  governance_for_resolution:
    | the algorithm for determining which domain governs a given file path ; among all domains whose {roots_header} values are prefixes of the path , the domain with the longest
    | matching prefix wins ; if no domain's roots match , the path is unclaimed
  cross_domain_precedence:
    | the rule applied when a spec's Targets paths fall under multiple domains that enforce the same constitution at different tiers ; the highest-ranked tier wins , where rank is
    | defined by position in the constitution's Tiers block (last = most restrictive) ; because tiers form a total order per gov-constitution , `max()` over the linear chain is
    | well-defined and no incomparable case can arise ; the winning domain's compliance block (its `certify-<C>:` , `pending-<C>:` , `waive-<C>:` entries) is the one applied when
    | evaluating severity modulation for the governed spec
  unclaimed_path: a file path that does not prefix-match any {roots_header} value from any `.march` file in the corpus ; unclaimed paths have no domain governance
  ungoverned_spec: a spec with no Targets block or whose Targets `@file=` paths are all {unclaimed_path} values ; ungoverned specs are not subject to any domain constitution

Boundary
  in:
    | the `roots:` and `enforces:` header field semantics on `.march` files ; {roots_prefix_match} matching ; {governance_binding} through Targets path matching ;
    | {cross_domain_precedence} via tier total order ; per-file lint checks on roots and enforces headers ; linker checks for roots overlap and governance-for resolution ; the
    | separation of `attached_to:` as purely descriptive with no governance effect
  out:
    | the Tiers block syntax and semantics which are owned by gov-constitution ; compliance certification states (certify , pending , waive) which are a separate domain-compliance
    | spec ; CLI discoverability commands (`mast describe governance-for` , `mast describe governance` , `mast list constitutions`) ; store facet methods for enforcement indices ;
    | the substantive content of any constitution spec ; the `kind: constitution` header field definition which is owned by gov-constitution

Compliance mast-governance
  certified: yes

Invariant I1.disjoint_ownership [active]
  | every source file in the repository maps to at most one domain via {roots_prefix_match} ; the `roots/overlap` linker check in R14 enforces this by rejecting prefix-overlapping
  | roots across `.march` files

Invariant I2.governance_is_computed [active]
  | {governance_binding} is derived from {roots_prefix_match} and Targets path matching at lint time ; it is never declared explicitly on a spec and cannot be overridden by any
  | header field

Invariant I3.attached_to_no_governance [active]
  | the `attached_to:` header field on `.mspec` files has no governance effect ; it remains purely descriptive for `mast describe attached` and X-Ray graph edges ; adding an
  | attachment MUST NOT subject a spec to a domain's constitution

Invariant I4.no_grammar_additions [active]
  `roots:` and `enforces:` are parsed by the existing `header_field` production in the grammar ; no new grammar lines are consumed

Rule R1 [active $roots_validators]
  Given a `.march` file declares a `roots:` header field
  Then the value MUST be a directory prefix relative to the repository root ending in a forward slash
    MUST trailing_slash: every {roots_header} value ends with the `/` character to disambiguate directories from files
    MUST relative_path: the value is relative to the repository root with no leading `/` or `./` prefix
    MUST no_globs: the value contains no glob characters (`*` , `?` , `[` , `]`) ; every real domain maps to directory trees , not file patterns
    MUST no_regex: the value is not interpreted as a regular expression ; matching is pure string prefix comparison
    MUST parsed_as_header: the parser captures `roots:` via the existing `header_field` production ; no new parser production is required

Rule R2 [active $domain_for_path]
  Given a domain D declares `roots: <prefix>/` in its `.march` file
  When a file exists at path P in the repository
  Then P belongs to domain D if and only if D's {roots_header} value is a string prefix of P
    MUST prefix_semantics: the match is a byte-wise string prefix comparison ; `roots: lang/` matches `lang/parser/src/lib.rs` but not `language/foo.rs`
    MUST exact_boundary: the trailing `/` ensures that `store/` does not match `store-utils/foo.rs`
    MUST new_files_auto_match: adding a file under a claimed directory requires zero governance updates ; the prefix match covers it automatically

Rule R3 [active $roots_validators]
  Given a `.march` file may own multiple directory trees
  Then multiple `roots:` header lines are allowed , one per directory tree
    MUST multiple_roots: a `.march` file MAY declare more than one `roots:` line ; each line declares one directory prefix
    MUST one_per_line: each `roots:` line declares exactly one directory prefix ; comma-separated or space-separated lists within a single line are not supported
    MUST union_semantics: a file belongs to the domain if it matches any of the domain's `roots:` values
    MUST multi_value_preserved:
      | the store preserves every `roots:` line by walking the raw header_fields Vec rather than the collapsed custom_fields map ; the `domain_roots` index in store/src/lib.rs
      | holds a Vec of prefixes per domain
    success.multiple_roots_indexed: a `.march` file declaring `roots: lint/` and `roots: lint/export/` yields both prefixes from `Corpus::domain_roots_for`

Rule R4 [active $roots_validators]
  Given the {roots_prefix_match} semantics use pure string prefix comparison
  Then `roots:` values MUST NOT contain glob or regex syntax ; the linter rejects values containing wildcard characters
    MUST no_star: a `roots:` value containing `*` is rejected
    MUST no_question: a `roots:` value containing `?` is rejected
    MUST no_brackets: a `roots:` value containing `[` or `]` is rejected
    MUST prefix_match_only: matching is O(1) per root and straightforward to reason through

Rule R5 [active $roots_validators]
  Given the per-file linter validates `.march` header fields
  Then the linter MUST emit an error finding with code `roots/trailing-slash` for any `roots:` value that does not end with `/`
    MUST severity: the finding carries Severity error
    MUST message: the message names the offending `roots:` value and states that directory prefixes must end with a forward slash
    MUST per_value: one error finding per non-conforming `roots:` line , not a single summary

Rule R6 [active $enforces_validators]
  Given a `.march` file declares an `enforces:` header field
  Then the value MUST have the form `<constitution-id>` followed by a bracketed `<tier-name>` where brackets are mandatory and no space appears before the opening bracket
    MUST bracket_required: the bracket characters are mandatory ; a bare `enforces: ci-gates` without brackets is rejected by the linter
    MUST no_space_before_bracket: no whitespace is permitted between the constitution identifier and the opening bracket ; the linter splits on bracket characters
    MUST single_tier: the brackets contain exactly one tier name ; comma-separated tier lists within brackets are not supported
    MUST parsed_as_header: the parser captures `enforces:` via the existing `header_field` production ; no new parser production is required

Rule R7 [active $enforces_validators]
  Given the {enforces_header} value structure
  Then the linter MUST validate bracket presence and reject values without brackets
    MUST bracket_presence: an `enforces:` value that contains no bracket character is an error with code `enforces/target-valid`
    MUST bracket_closure: an `enforces:` value with an opening bracket but no closing bracket is an error with code `enforces/target-valid`
    MUST empty_tier: an `enforces:` value with empty brackets is an error with code `enforces/target-valid`

Rule R8 [active $enforces_validators]
  Given a `.march` file may enforce multiple constitutions
  Then multiple `enforces:` header lines are allowed , one per constitution
    MUST multiple_enforces: a `.march` file MAY declare more than one `enforces:` line
    MUST one_per_line: each `enforces:` line references exactly one constitution at one tier
    SHOULD distinct_constitutions: the linter emits a warning when two `enforces:` lines reference the same constitution ID , since a domain enforces one tier per constitution
    MUST mast3_block_form:
      | in mast/3 a domain enforcing multiple constitutions declares one `Compliance <constitution>` block per constitution , each carrying its own `enforces: <tier>` entry ; the
      | linker GovernanceIndex reads enforcement records from these blocks , so multi-constitution enforcement does not depend on multi-valued header fields

Rule R9 [active $enforces_target_valid]
  Given the per-file linter validates `.march` header fields
  Then
    | the linker MUST emit an error finding when an `enforces:` declaration references a non-existent constitution , a spec without `kind: constitution` , or a tier not declared
    | in the constitution's Tiers block
    MUST constitution_exists: the constitution identifier must resolve to a spec in the corpus ; an unresolved identifier is an error
    MUST constitution_kind: the resolved spec must have `kind: constitution` ; a spec without this kind is an error
    MUST tier_exists: the bracketed tier name must match a tier declared in the constitution's Tiers block ; an unrecognized tier name is an error
    MUST severity: all three sub-checks carry Severity error
    MUST cross_spec_resolution: this check requires cross-spec resolution and runs in the linker verify phase , not the per-file lint layer
    MUST resolution_code:
      | the linker resolution failures (unknown constitution , non-constitution kind , unknown tier) all emit the single code `enforces/unknown-constitution` with message
      | differentiation per case ; `enforces/target-valid` is reserved for the per-file bracket-syntax errors of R7

Rule R10 [active $compliance_check]
  Given domain D declares an {enforces_header} and a spec S declares Targets with `@file=` paths
  When one or more of S's Targets file paths prefix-match any of D's {roots_header} values
  Then S is governed by domain D at the declared tier of the declared constitution
    MUST targets_only: governance binds through Targets `@file=` paths , NOT through References `@file=` paths ; References are context , not ownership
    MUST prefix_match_reuse: the same {roots_prefix_match} semantics from R2 apply to Targets path matching
    MUST all_targets_checked: every `@file=` path in S's Targets block is checked against every domain's {roots_header} values
    MUST normalized_path:
      | the Targets path is normalized per lint-linker-verify R8 (strip `@file=` prefix and truncate at `#` or `:`) before prefix matching against {roots_header} values

Rule R11 [active $compliance_check]
  Given the `attached_to:` header field on `.mspec` files
  Then `attached_to:` stays purely descriptive and has no governance effect
    MUST no_governance: adding or removing `attached_to:` values MUST NOT change which constitutions govern a spec
    MUST descriptive_only: `attached_to:` powers `mast describe attached` , X-Ray graph edges , and GraphQL `attachedComponents` ; it does not participate in {governance_binding}
    MUST no_perverse_incentive: authors can declare attachments freely without worrying that adding a component will subject them to the component's domain constitution

Rule R12 [active $compliance_check]
  Given a spec declares no Targets block or declares Targets with no `@file=` entries
  Then the spec is {ungoverned_spec} by domain constitutions
    MUST no_targets_ungoverned: a spec without a Targets block is not subject to any domain's constitutional enforcement
    MUST aspirational_ok: aspirational or architectural specs without implementation anchors are correctly ungoverned
    MUST references_insufficient: a spec with only References and no Targets is ungoverned ; References do not trigger {governance_binding}

Rule R13 [active $compliance_check]
  Given a spec's Targets paths fall under multiple domains that enforce the same constitution at different tiers
  Then the highest-ranked tier wins per {cross_domain_precedence}
    MUST max_over_chain: the winning tier is the one that appears latest in the constitution's Tiers block per the total order defined by gov-constitution
    MUST superset_guarantee:
      | because tiers form a monotonically increasing chain per gov-constitution , the winning tier's rule set is guaranteed to be a superset of every lower tier ; no phantom union
      | or incomparable-set problem can arise
    MUST report_winning_domain: the linter reports which domain triggered the enforcement at the winning tier
    MUST single_tier_trivial: when all matching domains enforce the same tier , that tier wins trivially

Rule R14 [active $roots_overlap]
  Given the corpus contains multiple `.march` files each declaring `roots:` values
  Then the linker MUST emit an error finding with code `roots/overlap` when two `.march` files declare `roots:` values where one is a prefix of the other or they are identical
    MUST severity: the finding carries Severity error
    MUST prefix_overlap: `roots: lang/` in one `.march` file and `roots: lang/parser/` in another is an overlap because one is a prefix of the other
    MUST identity_overlap: `roots: store/` declared in two different `.march` files is an overlap
    MUST pairwise: the check is pairwise across all `.march` files in the corpus ; it does not compare roots within a single file
    MUST disjoint_enforcement: this check enforces invariant.disjoint_ownership -- every source file maps to at most one domain

Rule R15 [active $roots_validators]
  Given the per-file linter validates `.march` header fields
  Then the linter MUST emit a warning finding with code `roots/directory-exists` for any `roots:` value whose directory does not exist on disk
    MUST severity: the finding carries Severity warning , not error , because a missing directory may be a stale root after a rename or a directory that will be created
    MUST stat_check: the check stats the directory path relative to the project root
    MUST catches_stale: this check catches stale roots after directory renames
    MUST status_new_exemption: when the `.march` file's status is `new` , this check MAY be skipped to allow forward-looking domain declarations

Rule R16 [active $domain_for_path]
  Given a file path does not prefix-match any {roots_header} value from any `.march` file in the corpus
  Then the path is an {unclaimed_path} with no domain governance
    MUST no_default_domain: there is no fallback or default domain for unclaimed paths
    MUST correct_exclusions: paths like `Cargo.toml` , `docs/` , `specs/` , `bin/` , and `target/` are correctly unclaimed when no domain roots cover them
    MUST specs_unclaimed: the `specs/` directory stays unclaimed because spec governance flows through Targets path matching , not directory membership of `.mspec` files themselves

Rule R17 [active $domain_for_path]
  Given multiple domains declare {roots_header} values and a file path must be resolved to its governing domain
  Then {governance_for_resolution} selects the domain with the longest matching prefix among all {roots_header} values in the corpus
    MUST longest_prefix:
      | when multiple roots from different domains are prefixes of a path , the domain whose root is the longest prefix wins ; however the `roots/overlap` check in R14 rejects this
      | configuration , so in practice every path maps to exactly one domain or none
    MUST deterministic: the resolution is deterministic for a given corpus state ; repeated queries for the same path yield the same domain
    MUST no_match_unclaimed: when no {roots_header} value is a prefix of the path , the path is {unclaimed_path}
