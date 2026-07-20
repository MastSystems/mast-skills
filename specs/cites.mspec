spec: cites
title: Rule-to-rule citations with content-pinning via mast.lock
status: active
version: 1

uses { component:Ast, component:Parser, component:Format } from lang
uses { component:PerFileLint, component:Linker, component:Schema, component:Cite } from lint
uses { component:Corpus } from store
uses { component:Cite } from cli
uses { component:MastTomlLoader } from config

References
  $grammar @file=grammar/spec.ebnf
  $lang_agents @file=lang/AGENTS.md
  $store_agents @file=store/AGENTS.md

Targets
  $ast @file=lang/ast/src/lib.rs
  $parser @file=lang/parser/src/lib.rs
  $formatter @file=lang/format/src/lib.rs
  $linter @file=lint/src/lib.rs
  $linker @file=lint/src/lib.rs
  $store_def @file=store/src/lib.rs
  $cli_cite @file=cli/src/cite.rs
  $config_pkg @file=cfg/src/lib.rs
  $cite_module @file=lint/src/cite.rs
  $lockfile @file=specs/mast.lock

Depends on
  grammar-contract >= 1
  lang-parser >= 1
  lang-ast >= 1
  lang-format >= 1
  lint-per-file >= 1
  lint-linker-verify >= 1
  data-plane >= 1
  cli-command-tree >= 1
  mast-config >= 1

Define
  cite_clause:
    | an optional one-line clause inside a {named_rule} body sitting at one indent between the rule header and the Given clause , introduced by the soft keyword `Cites` followed by
    | a comma-separated list of one or more {cite_entry} items terminated by a newline
  cite_entry:
    | a single citation token of the form `identifier "." "R" integer` where the identifier is a target spec ID and the integer is a target rule numeric ID , for example `core.R3`
  named_rule: a `Rule R<n>` rule with a numeric ID ; `Define` , `Invariants` , and `Exports` blocks are not rules and MUST NOT carry a {cite_clause}
  cite_ast_field:
    | the `Cites` field on the AST `Rule` node , a `Vec<CiteEntry>` that is empty when the {cite_clause} is absent and otherwise holds one entry per parsed token in source order
  cite_pos_field:
    | the `CitesPos` field on the AST `Rule` node , a `Pos` value pointing at the column of the `Cites` keyword on the {cite_clause} line ; zero when the clause is absent
  cite_entry_node: the `CiteEntry` AST struct holding `spec_id: String` , `rule_id: u32` , and `pos: Pos` populated by the parser
  canonical_body:
    | the formatter output of the cited rule's `Given` clause , `When` clause when present , `Then` clause , and all constraint lines under those clauses ; the rule chip , the rule
    | header line , and any {cite_clause} on the cited rule itself are excluded from the {canonical_body}
  cite_hash:
    | a 256-bit BLAKE3 digest of the UTF-8 bytes of the {canonical_body} , rendered in lowercase hexadecimal and prefixed by the literal `blake3-v1+fmt-v1:` ; the prefix carries
    | the algorithm version and the canonicalization version so future canonicalization changes can be detected
  cite_lockfile:
    | the TOML file at `specs/mast.lock` holding one array-of-tables entry per acknowledged citation , each carrying `from` , `to` , `hash` , and `acked_at` keys ; the file header
    | includes a comment marking it auto-generated and a `version = 1` integer key
  cite_lockfile_row:
    | a single array-of-tables entry inside the {cite_lockfile} ; `from` is the citing spec-rule pair as `<spec>.R<n>` , `to` is the cited spec-rule pair as `<spec>.R<n>` , `hash`
    | is a {cite_hash} , and `acked_at` is an RFC 3339 timestamp string
  cite_ack_command:
    | the `mast cite ack` subcommand that recomputes the {cite_hash} for every citation it visits , presents a unified diff of the {canonical_body} when the recomputed hash differs
    | from the lockfile value , and rewrites the matching {cite_lockfile_row} entries in place
  cite_check_mode:
    | the `mast cite ack --check` flag that performs no writes and exits non-zero when any visited citation is in an error-severity state per the cite severity catalog invariant ,
    | specifically `missing-lock` or `unknown` ; `stale` is warning-severity per the catalog and MUST NOT trigger a non-zero exit per R13 exit_code_alignment
  cite_list_command:
    | the `mast cite list` subcommand that prints the inventory of every citation in the corpus together with a state value drawn from the closed set `fresh` , `stale` , `unknown`
    | , `missing-lock`
  empty_cite_finding: a per-file lint error fired when a `Cites` keyword line is present but contains zero {cite_entry} tokens after parsing
  self_cite_finding: a per-file lint error fired when a {cite_entry} names the same spec ID and rule ID as the rule that carries the {cite_clause}
  duplicate_cite_finding: a per-file lint error fired when two {cite_entry} tokens on the same {cite_clause} resolve to the same `<spec>.R<n>` pair
  unnamed_cite_finding: a per-file lint error fired when a {cite_clause} appears under any block other than a {named_rule} , including `Define` , `Invariants` , and `Exports`
  unknown_target_finding:
    | a linker verify error fired when a {cite_entry} names a spec ID absent from the corpus or names a rule numeric ID that does not appear in the resolved target spec
  missing_lock_finding: a linker verify error fired when a {cite_entry} has no matching {cite_lockfile_row} in the {cite_lockfile}
  unknown_prefix_finding:
    | a linker verify error fired when a {cite_lockfile_row} carries a `hash` value whose algorithm-or-canonicalization prefix matches no known prefix in the current binary's
    | prefix registry
  stale_pin_finding:
    | a linker verify warning fired when the {cite_hash} recomputed from the current {canonical_body} differs from the `hash` value in the matching {cite_lockfile_row}
  needs_reack_finding:
    | a linker verify warning fired when a {cite_lockfile_row} carries a `hash` value whose algorithm-or-canonicalization prefix is older than the current `blake3-v1+fmt-v1:`
    | prefix , signalling that the canonicalization rules have changed and the user must re-acknowledge
  dangling_pin_finding:
    | a linker verify warning fired when a {cite_lockfile_row} has no matching {cite_entry} in any spec , typically because a citation was deleted without a corresponding lockfile
    | cleanup
  spec_file_not_allowed_finding:
    | a per-file lint error fired when a `References` entry's `@file=` value ends with the literal `.mspec` extension ; the message instructs the user to use `Depends on` , `Cites`
    | , or a `{spec.name}` placeholder instead
  cites_by_rule_facet: a `Corpus` facet method that returns every {cite_entry_node} declared on a given rule , as a fresh slice of plain records projected from the AST
  cited_by_facet: a `Corpus` facet method that returns every `<spec>.R<n>` pair that cites a given target rule , as a fresh slice of plain records projected from the AST
  cite_subcommand_tree: the `mast cite` subcommand group registered under the root CLI , holding `ack` and `list` as direct children
  cite_lockfile_discovery:
    | the rule that locates the {cite_lockfile} via the `mast.toml` file ; the path is `<specs_dir>/mast.lock` where `specs_dir` is read from the {config_file} declared by
    | mast-config
  formatter_version_segment:
    | the `fmt-vN` segment carried after the algorithm version in the hash prefix ; bumping the canonicalization rules used by the formatter for hashing purposes MUST bump `fmt-vN`
    | in lock-step with the release
  bootstrap_on_absent:
    | the behavior whereby `mast cite ack` creates the {cite_lockfile} when it does not exist , writing the canonical header comment , the `version = 1` integer key , and zero rows
    | through the same atomic-write path as a normal write
  prune_during_ack:
    | the behavior whereby every `mast cite ack` invocation other than `--check` removes dangling rows from the {cite_lockfile} before writing , so stale rows are auto-cleaned on
    | every ack
  idempotent_write:
    | the behavior whereby `mast cite ack` rewrites a {cite_lockfile_row} only when its `hash` value changes ; rows whose hash is unchanged retain their existing `acked_at` value
    | verbatim , and a no-op ack MUST NOT touch the file on disk
  lockfile_within_root:
    | the requirement that the resolved {cite_lockfile} path canonicalizes strictly within the directory containing `mast.toml` ; a `mast.toml` whose `specs_dir` resolves outside
    | the project root is rejected with a config error before any lockfile operation runs
  retired_rule_skip:
    | the behavior whereby the linker MUST NOT run any of the cite verify sub-checks against a citing rule whose chip status is `retired` ; the cites are kept in the AST for
    | archival readability but emit no findings
  ack_by_upstream:
    | the `mast cite ack --upstream <spec>.R<n>` invocation that re-acks every citation in the corpus pointing at the named upstream rule , regardless of which citing spec or rule
    | owns the cite ; output groups the diffs by citing rule
  atomic_landing:
    | the requirement that every clause in R12 together with the new `cite_clause` parser production and the per-file and linker checks introduced by this spec land in a single
    | pull request ; partial landing of any subset is forbidden because the new lint checks would reject existing in-tree content the moment they activate

Boundary
  in:
    | the {cite_clause} grammar production and its placement between rule header and Given ; the {cite_ast_field} , {cite_pos_field} , and {cite_entry_node} AST shape ; formatter
    | emission of the {cite_clause} ; the four per-file lint findings {empty_cite_finding} , {self_cite_finding} , {duplicate_cite_finding} , and {unnamed_cite_finding} ; the six
    | linker verify findings {unknown_target_finding} , {missing_lock_finding} , {unknown_prefix_finding} , {stale_pin_finding} , {needs_reack_finding} , and {dangling_pin_finding}
    | ; the {canonical_body} algorithm and the {cite_hash} format ; the {cite_lockfile} TOML schema , sort order , and discovery rule ; the {bootstrap_on_absent} ,
    | {prune_during_ack} , {idempotent_write} , and {lockfile_within_root} behaviors of the lockfile path ; the {retired_rule_skip} behavior in the linker verify phase ; the `mast
    | cite ack` , `mast cite ack --all` , `mast cite ack --check` , `mast cite ack --upstream` , and `mast cite list` CLI surfaces ; the {spec_file_not_allowed_finding} per-file
    | lint check ; the {cites_by_rule_facet} and {cited_by_facet} `Corpus` facet methods ; the {atomic_landing} requirement that all R12 clauses ship together
  out:
    | rule chip semantics and chip status transitions which are owned by lint-per-file-chips ; existing reference resolution and `Depends on` resolution which are owned by
    | lint-linker-verify ; AST node creation for non-rule entities ; the formatter's handling of comments , trailing whitespace , and blank lines outside the {cite_clause} ; CLI
    | output formatting conventions which are governed by the broader CLI command tree ; the substantive content of amendments to impacted specs which are enumerated in the final
    | rule but owned by those specs ; transitive citation walks across `extends` chains , because citation does not auto-resolve through inheritance ; lockfile parsing and BLAKE3
    | hashing are out of scope for the {store} crate and live exclusively in the lint crate

Compliance mast-governance
  certified: yes

Invariant I1.grammar_budget [active]
  the grammar line count in $grammar MUST NOT exceed 100 after introducing the {cite_clause} production and its supporting `cite_entry` production

Invariant I2.no_lexer_change [active]
  the lexer MUST NOT be modified ; `Cites` tokenizes as `IDENT` via the existing soft-keyword strategy described in $lang_agents

Invariant I3.chip_independent_parse [active]
  the parser MUST accept a {cite_clause} on every rule chip status , including `pending` , `active` , `amended` , and `retired` ; chip status MUST NOT gate the parse

Invariant I4.lockfile_sort_order [active]
  the {cite_lockfile} array-of-tables rows MUST be sorted by the pair `(from, to)` lexicographically ; writers emit rows in this order and readers MUST tolerate any order on input

Invariant I5.hash_prefix_format [active]
  | the {cite_hash} algorithm-and-canonicalization prefix is `blake3-v1+fmt-v1:` ; the digest is the BLAKE3-256 of the UTF-8 bytes of the {canonical_body} rendered as 64 lowercase
  | hex characters

Invariant I6.verify_check_order [active]
  | the verify-phase sub-check ordering places the cite sub-checks immediately after `file_ref_path_check` , in the order {unknown_target_finding} , {missing_lock_finding} ,
  | {unknown_prefix_finding} , {stale_pin_finding} , {needs_reack_finding} , {dangling_pin_finding} ; the {unknown_prefix_finding} is grouped with the lockfile-validation
  | sub-checks immediately before {stale_pin_finding} so that prefix sanity is established before any hash comparison runs

Invariant I7.no_stale_suppression [active]
  | the {stale_pin_finding} severity MUST NOT be suppressed by `Depends on` edges ; staleness MUST always surface to the citing author regardless of dependency relationships
  | between the citing and cited specs

Invariant I8.severity_catalog [active]
  | the severity catalog for cite findings is fixed: {unknown_target_finding} is error , {missing_lock_finding} is error , {unknown_prefix_finding} is error , {stale_pin_finding}
  | is warning , {needs_reack_finding} is warning , {dangling_pin_finding} is warning , {empty_cite_finding} is error , {self_cite_finding} is error , {duplicate_cite_finding} is
  | error , {unnamed_cite_finding} is error , and {spec_file_not_allowed_finding} is error ; cites are content-pinning and MUST NOT impose any `Depends on` requirement on the
  | citing spec

Invariant I9.no_extends_resolution [active]
  | citation MUST NOT auto-resolve through `extends` inheritance ; a {cite_entry} names the actual rule that holds the cited wording , and the linker MUST NOT walk an extends chain
  | to find a parent rule with the same numeric ID

Invariant I10.hashing_in_lint [active]
  lockfile parsing and BLAKE3 hashing MUST live in the lint crate ; the store crate is zero-deps and MUST NOT add toml or blake3 dependencies

Invariant I11.prefix_version_coupling [active]
  | the hash prefix `blake3-v1+fmt-v1:` couples the algorithm version and the canonicalization version ; a change to either MUST bump the corresponding segment , and lockfile rows
  | under an older segment surface as {needs_reack_finding} (warning) while rows under an unknown segment surface as {unknown_prefix_finding} (error)

Invariant I12.retired_rule_skip [active]
  | the linker MUST NOT emit any cite verify finding attributed to a citing rule whose chip status is `retired` ; archival fidelity of retired rules takes precedence over citation
  | hygiene

Rule R1 [active $grammar]
  Given the grammar at $grammar defines the `rule` production with `rule_header` followed by `given_clause` followed by an optional `when_clause` followed by `then_clause`
  Then
    | $grammar MUST add a {cite_clause} production positioned between `rule_header` and `given_clause` such that the rule production wraps `cites_clause` in optional brackets
    | between the rule header and the `given_clause`
    MUST cites_clause_production: $grammar defines `cites_clause = indent , "Cites" , cite_entry , { "," , cite_entry } , newline ;`
    MUST cite_entry_production: $grammar defines `cite_entry = identifier , "." , "R" , integer ;`
    MUST rule_production_update: the `rule` production wraps `cites_clause` in optional brackets , preserving backward compatibility for rules that omit citations
    MUST budget:
      | the net line count of $grammar after the additions MUST NOT exceed 100 ; the additions add 4 lines and the production may be inlined where line budget pressure requires
    invariant.no_lexer_change:
      | the production uses only existing terminal types `indent` , `identifier` , `integer` , and `newline` plus the existing literal-string facility for `Cites` , `.` , `R` , and
      | `,`

Rule R2 [active $parser]
  Given the parser reads spec files and produces `SpecFile` AST nodes containing `Rule` nodes
  Then
    | $parser MUST recognize a {cite_clause} as the optional first body line of a {named_rule} and populate {cite_ast_field} , {cite_pos_field} , and one {cite_entry_node} per
    | parsed token
    MUST recognition: the parser detects the {cite_clause} when the first non-blank line at one indent inside a rule body starts with the literal `Cites` followed by whitespace
    MUST entry_parsing:
      | each token between commas is split on the literal `.` once , the right-hand side is required to begin with the literal `R` followed by a non-negative integer , and the
      | resulting `(spec_id, rule_id)` pair is stored on a {cite_entry_node}
    MUST position_tracking:
      | the parser populates {cite_pos_field} from the start of the `Cites` keyword and populates the `pos` field of each {cite_entry_node} from the start of its identifier token
    MUST when_clause_compatibility:
      | the parser MUST accept a {cite_clause} whether or not a `When` clause follows ; the {cite_clause} sits before `Given` and is independent of the `When` clause
    MUST chip_status_independence: the parser MUST accept a {cite_clause} on rules whose chip status is `pending` , `active` , `amended` , or `retired`
    MUST NOT semantic_check:
      | the parser MUST NOT validate that cited spec IDs or rule IDs exist , MUST NOT check for duplicates , and MUST NOT check for self-citation ; all such validation is deferred
      | to the linter
    MUST partial_ast:
      | a malformed {cite_clause} produces a parse error and a partial AST with {cite_ast_field} populated up to the point of failure , consistent with the parser's IDE-friendly
      | error recovery contract in $lang_agents

Rule R3 [active $ast]
  Given the AST `Rule` node represents a parsed rule header and body
  Then $ast MUST extend `Rule` with {cite_ast_field} and {cite_pos_field} and MUST define a public {cite_entry_node} struct
    MUST cites_field: `Rule` carries a `cites: Vec<CiteEntry>` field that is empty when no {cite_clause} is present
    MUST cites_pos_field: `Rule` carries a `cites_pos: Pos` field that is the zero `Pos` when no {cite_clause} is present
    MUST cite_entry_struct: `CiteEntry` is a public struct with `spec_id: String` , `rule_id: u32` , and `pos: Pos` fields
    MUST ordering: the order of entries in the `cites` vector matches the source order of tokens on the {cite_clause} line
    invariant.derives: `CiteEntry` derives `Debug` , `Clone` , and `PartialEq` to match the existing AST node conventions in $ast

Rule R4 [active $formatter]
  Given the formatter produces canonical text from a `SpecFile` AST
  Then
    | $formatter MUST emit a {cite_clause} line as the first body line of any rule whose {cite_ast_field} is non-empty , positioned after the rule header and before the `Given`
    | line
    MUST emission_position: the {cite_clause} is emitted immediately after the rule header line at one indent , preceding the `Given` line
    MUST separator: entries are joined by the literal `, ` with one space after each comma
    MUST single_line: the {cite_clause} is emitted on a single line ; line continuation across multiple physical lines is not supported in this version
    MUST omit_when_empty: a `Rule` whose {cite_ast_field} is empty MUST NOT produce any `Cites` line in the output
    MUST idempotent: formatting a spec that contains a {cite_clause} and reformatting again produces identical output
    open: multi-line continuation for rules with long citation lists is deferred to a future version pending corpus evidence that the single-line limit hurts readability

Rule R5 [active $linter]
  Given the per-file linter validates a parsed spec AST in isolation
  Then $linter MUST emit {empty_cite_finding} , {self_cite_finding} , {duplicate_cite_finding} , and {unnamed_cite_finding} per the conditions defined in this spec
    MUST empty_clause:
      | a {cite_clause} with zero entries , detected by a non-zero {cite_pos_field} and an empty {cite_ast_field} , produces one {empty_cite_finding} attributed to the
      | {cite_pos_field} line
    MUST self_reference:
      | a {cite_entry} whose `spec_id` equals the owning spec's ID and whose `rule_id` equals the owning rule's numeric ID produces one {self_cite_finding} per offending entry
    MUST duplicate:
      | when two {cite_entry_node} entries on the same {cite_clause} share a `(spec_id, rule_id)` pair , the second and any subsequent occurrences each produce one
      | {duplicate_cite_finding}
    MUST unnamed_rule_check:
      | a {cite_clause} appearing inside any block other than a {named_rule} produces one {unnamed_cite_finding} ; this includes `Define` , `Invariants` , and `Exports` blocks
    MUST severity_error: every finding emitted by this rule carries error severity per the cite severity catalog invariant
    MUST line_attribution: every finding's line points at the {cite_pos_field} line for clause-level findings or at the offending {cite_entry_node} `pos` for entry-level findings

Rule R6 [active $linter]
  Given a `References` block entry whose `@file=` value ends with the literal `.mspec` extension
  Then $linter MUST emit a {spec_file_not_allowed_finding} attributed to the offending entry's source line
    MUST extension_match: the check fires when the trimmed `@file=` path ends with `.mspec` after suffix comparison , with no further path normalization required
    MUST message_shape:
      | the message instructs the user to use `Depends on` for spec-to-spec linkage , `Cites` for rule-to-rule pinning , or a `{spec.name}` placeholder for cross-spec defines
    MUST severity_error: the finding carries error severity per the cite severity catalog invariant
    MUST migration_target:
      | the existing `References` entry on `index-discovery` named `$sig_spec @file=specs/spec-file-signature.mspec` MUST be removed as part of the implementation work for this
      | spec , because that entry will trip this check immediately

Rule R7 [active $linker $cite_module]
  Given the linker verify phase has completed `file_ref_path_check`
  Then
    | $linker MUST run the cite verify sub-checks in the order {unknown_target_finding} , {missing_lock_finding} , {unknown_prefix_finding} , {stale_pin_finding} ,
    | {needs_reack_finding} , {dangling_pin_finding}
    MUST unknown_target: a {cite_entry} naming a spec ID absent from the corpus , or a rule numeric ID absent from the resolved target spec , produces one {unknown_target_finding}
    MUST NOT depends_on_coupling:
      | the linker MUST NOT emit any finding that requires a citing spec to declare a `Depends on` edge for a cited spec ; cites are content-pinning via {cite_hash} and are
      | independent of the resolution-order graph that `Depends on` drives
    MUST missing_lock: a {cite_entry} with no matching {cite_lockfile_row} in the {cite_lockfile} produces one {missing_lock_finding}
    MUST unknown_prefix: a {cite_lockfile_row} whose `hash` prefix matches no entry in the current binary's prefix registry produces one {unknown_prefix_finding} per row
    MUST stale_pin: a {cite_entry} whose recomputed {cite_hash} differs from the matching {cite_lockfile_row} `hash` value produces one {stale_pin_finding}
    MUST needs_reack: a {cite_lockfile_row} whose `hash` algorithm-or-canonicalization prefix is older than `blake3-v1+fmt-v1:` produces one {needs_reack_finding}
    MUST dangling_pin: a {cite_lockfile_row} whose `(from, to)` pair has no matching {cite_entry} in any spec produces one {dangling_pin_finding}
    MUST NOT suppress_stale:
      | {stale_pin_finding} MUST NOT be suppressed by any `Depends on` edge between the citing and cited specs , consistent with the cite severity catalog invariant
    MUST retired_rule_skip:
      | when the citing rule's chip status is `retired` , the linker MUST NOT run any of the cite verify sub-checks against that rule per the {retired_rule_skip} behavior ; the
      | cites are kept in the AST for archival readability but emit no findings
    MUST attribution:
      | every emitted error or warning carries the citing spec ID as `SpecID` for citation-source findings and the cited spec ID as `SpecID` for {dangling_pin_finding} , with the
      | line pointing at the offending {cite_entry_node} or the {cite_pos_field} line

Rule R8 [active $cite_module]
  Given a {cite_entry} resolves to an existing rule in the corpus
  Then
    | the {canonical_body} for that rule is constructed from the formatter output of the cited rule's `Given` clause , `When` clause when present , `Then` clause , and all
    | constraint lines under those clauses , and the {cite_hash} is `blake3-v1+fmt-v1:` followed by the lowercase hexadecimal BLAKE3-256 digest of the UTF-8 bytes of that body
    MUST exclude_chip: the rule chip line and any tokens on the rule header MUST NOT contribute to the {canonical_body}
    MUST exclude_own_cites: the cited rule's own {cite_clause} when present MUST NOT contribute to the {canonical_body}
    MUST formatter_output:
      | the {canonical_body} is the formatter's output for those segments , so trivial formatting differences such as whitespace or constraint reordering do not affect the hash
      | beyond what the formatter itself canonicalizes
    MUST hex_lowercase: the digest is rendered as exactly 64 lowercase hexadecimal characters
    MUST prefix_literal: the rendered hash MUST begin with the literal string `blake3-v1+fmt-v1:` and contain exactly one colon separating the prefix from the digest
    MUST formatter_version_segment:
      | the hash prefix carries a `fmt-vN` segment after the algorithm version per the {formatter_version_segment} definition ; bumping the canonicalization rules used by the
      | formatter for hashing purposes MUST bump `fmt-vN` in lock-step with the same release that ships the canonicalization change

Rule R9 [active $cite_module $lockfile $config_pkg]
  Given the {cite_lockfile} stores acknowledged citations as TOML
  Then the {cite_lockfile} MUST conform to the schema defined in this rule and MUST be located via {cite_lockfile_discovery}
    MUST file_path: the {cite_lockfile} path is `<specs_dir>/mast.lock` where `specs_dir` is the value declared by the {config_file} per mast-config
    MUST top_level_keys: the file declares one integer key `version = 1` at the top level and one or more array-of-tables entries
    MUST row_keys:
      | each {cite_lockfile_row} declares exactly these four keys, shaped as: [[entry]] from = "<spec>.R<n>" to = "<spec>.R<n>" hash = "blake3-v1+fmt-v1:<64-hex>" acked_at =
      | "<RFC-3339-timestamp>" unknown keys are reported as a lockfile parse error
    MUST from_format: the `from` value is the citing spec-rule pair as `<spec>.R<n>` matching the same syntax as a {cite_entry}
    MUST to_format: the `to` value is the cited spec-rule pair as `<spec>.R<n>`
    MUST hash_format: the `hash` value MUST begin with `blake3-v1+fmt-v1:` and be followed by 64 lowercase hexadecimal characters
    MUST acked_at_format: the `acked_at` value MUST be a valid RFC 3339 timestamp string ; the linker MUST NOT read the value for any verify-phase decision
    MUST sort_order: writers MUST emit rows sorted by the pair `(from, to)` lexicographically ; readers MUST tolerate any input order
    MUST header_comment: the file MUST begin with a comment line stating that it is auto-generated by `mast cite ack` and MUST NOT be edited by hand
    MUST atomic_write: the {cite_ack_command} writes the lockfile via tempfile-plus-rename so a partial write never corrupts the existing file
    MUST formatter_version_pinned:
      | the canonicalization version segment is part of the hash format and changes lock-step with the formatter ; lockfile rows record the segment under which they were acked , so
      | a row's prefix uniquely identifies the canonicalization rules in force when the row was written
    MUST bootstrap_on_absent:
      | when `mast cite ack` runs and the {cite_lockfile} does not exist , the file MUST be created with the canonical header comment , the `version = 1` integer key , and zero
      | rows per the {bootstrap_on_absent} behavior ; the file MUST be written through the same atomic-write path as a normal write
    MUST prune_during_ack:
      | every `mast cite ack` invocation other than `--check` MUST remove dangling rows (those with no matching {cite_entry} in any spec) from the lockfile before writing per the
      | {prune_during_ack} behavior ; pruning is part of every ack and is not a separate command
    MUST idempotent_write:
      | `mast cite ack` MUST rewrite a {cite_lockfile_row} only when its `hash` value changes per the {idempotent_write} behavior ; rows whose hash is unchanged retain their
      | existing `acked_at` value verbatim , and if no row in the lockfile changes the file MUST NOT be rewritten on disk so there is no mtime change and no PR diff churn
    MUST lockfile_within_root:
      | the resolved {cite_lockfile} path MUST canonicalize to a path strictly within the directory containing `mast.toml` per the {lockfile_within_root} requirement ; a
      | `mast.toml` whose `specs_dir` resolves outside the project root MUST be rejected with a config error before any lockfile operation runs

Rule R10 [active $cli_cite]
  Given the user invokes a citation management command
  Then the {cite_subcommand_tree} MUST register `mast cite ack` and `mast cite list` per the contract defined in this rule
    MUST ack_single:
      | `mast cite ack <spec>.R<n>` recomputes the {cite_hash} for every {cite_entry} declared on the named rule , presents a unified diff of the {canonical_body} for any entry
      | whose hash differs from the lockfile value , and rewrites the matching {cite_lockfile_row} entries
    MUST ack_all: `mast cite ack --all` performs the same operation across every {named_rule} in the corpus
    MUST ack_by_upstream:
      | `mast cite ack --upstream <spec>.R<n>` re-acks every citation in the corpus that points at the named upstream rule per the {ack_by_upstream} definition , regardless of
      | which citing spec or rule owns the cite ; output groups the diffs by citing rule
    MUST check_mode:
      | `mast cite ack --check` performs no writes and exits non-zero when any visited citation is in an error-severity state (`missing-lock` or `unknown`) per the
      | {cite_check_mode} contract ; `stale` is warning-severity and MUST NOT trigger a non-zero exit , consistent with R13 exit_code_alignment and the cite severity catalog
      | invariant
    MUST list_command: `mast cite list` prints every citation in the corpus together with its state value drawn from the closed set `fresh` , `stale` , `unknown` , `missing-lock`
    MUST list_filter: `mast cite list <spec>.R<n>` restricts the output to citations declared on the named rule
    MUST format_flag: every cite subcommand emits text output , consistent with other corpus query commands
    MUST exit_codes:
      | `ack` and `list` exit zero on success , exit one on any error condition such as an unknown target or a malformed lockfile , and `ack --check` exits non-zero only when an
      | error-severity citation finding is present (`missing-lock` or `unknown`) per R13 exit_code_alignment
    MUST prune_documentation:
      | the `mast cite ack` user-facing help text MUST surface the {prune_during_ack} behavior so users understand stale rows are auto-cleaned on every ack and there is no separate
      | prune command
    open: an interactive prompt that lets the user accept or reject each diff one at a time is deferred ; v1 ships as a non-interactive batch acknowledger
    open: a flag to query a specific rule together with the transitive expansion of its citations is deferred pending a parallel CLI redesign ; the expansion verb and its Corpus
    open: counterpart land in a follow-up amendment after the CLI surface stabilizes

Rule R11 [active $store_def]
  Given the `Corpus` data plane exposes named facet methods over the seven entity kinds
  Then $store_def MUST expose {cites_by_rule_facet} and {cited_by_facet} for citation traversal , projecting only data derivable from the in-memory AST
    MUST cites_by_rule:
      | `Corpus` exposes a method that accepts a `(spec_id, rule_id)` pair and returns a fresh slice of records describing each {cite_entry_node} declared on that rule , projected
      | only from the AST `Rule.Cites` field with no lockfile state and no hash values in the result
    MUST cited_by:
      | `Corpus` exposes a method that accepts a `(spec_id, rule_id)` pair and returns a fresh slice of records naming each `<spec>.R<n>` pair that cites the queried rule ,
      | projected only from the AST `Rule.Cites` field with no lockfile state and no hash values in the result
    MUST fresh_slice: both methods return a freshly allocated slice so callers cannot mutate corpus state , consistent with the data-plane fresh-vec invariant in $store_agents
    MUST zero_dep:
      | the {store} crate MUST NOT add new third-party dependencies to expose these methods ; record types and methods use only stdlib and project-internal types per the data-plane
      | zero-dependency invariant
    MUST corpus_no_lockfile:
      | the `Corpus` data plane MUST NOT parse , read , or hash the {cite_lockfile} ; lockfile I/O and BLAKE3 hashing live exclusively in the lint crate , in the new $cite_module
      | sibling module under lint

Rule R12 [active $lockfile]
  Given this spec introduces a new clause , a new lockfile , a new CLI surface , and new lint sub-checks
  Then the following specs MUST be amended before or alongside implementation of this spec
    MUST atomic_landing:
      | every clause in this rule (the eleven sibling spec amendments and the `index-discovery` cleanup) , together with the new `cite_clause` parser production and the per-file
      | and linker checks introduced by this spec , MUST land in a single pull request per the {atomic_landing} requirement ; partial landing of any subset is forbidden because the
      | new lint checks would reject existing in-tree content the moment they activate
    MUST amend_grammar_contract:
      | grammar-contract MUST acknowledge the {cite_clause} and {cite_entry} productions as additions to the EBNF and confirm the 100-line budget invariant still holds
    MUST amend_lang_parser: lang-parser MUST recognize the {cite_clause} as the optional first body line of a {named_rule}
    MUST amend_lang_ast: lang-ast MUST add the `cites` and `cites_pos` fields to the `Rule` node and define the `CiteEntry` struct
    MUST amend_lang_format: lang-format MUST emit the {cite_clause} line in its canonical position between rule header and `Given`
    MUST amend_lint_per_file:
      | lint-per-file MUST add the {empty_cite_finding} , {self_cite_finding} , {duplicate_cite_finding} , {unnamed_cite_finding} , and {spec_file_not_allowed_finding} validators
      | to its catalog and update its closed-set rule
    MUST amend_lint_linker_verify:
      | lint-linker-verify MUST extend `verify_ordering` and `severity_catalog` invariants with the six cite verify sub-checks (including {unknown_prefix_finding}) and document the
      | no-suppression rule for {stale_pin_finding} and the {retired_rule_skip} behavior
    MUST amend_lint_module_layout:
      | lint-linker-verify MUST acknowledge the new $cite_module sibling module under the lint crate and its responsibility for {cite_lockfile} parsing and BLAKE3 hashing , so the
      | data-plane zero-dependency invariant on the {store} crate is preserved
    MUST amend_lint_testing:
      | lint-testing and lang-testutil MUST add fixtures covering parser acceptance , formatter emission , per-file lint findings , and linker verify findings for the new clause
    MUST amend_data_plane:
      | data-plane MUST add the {cites_by_rule_facet} and {cited_by_facet} methods to the `Corpus` API and document the new citation index built at load time , with both facets
      | projecting only from the AST and never touching the {cite_lockfile}
    MUST amend_cli_command_tree:
      | cli-command-tree MUST register the {cite_subcommand_tree} with `ack` and `list` as direct children of `mast cite` , and the user-facing help text MUST distinguish `mast
      | cite ack --check` as a local-use convenience from `mast lint ci` as the canonical CI gate per R13
    MUST amend_mast_config:
      | mast-config MUST declare the {cite_lockfile_discovery} rule so the {config_file} surfaces the lockfile path alongside `specs_dir` and `schema_file` , and MUST enforce the
      | {lockfile_within_root} containment requirement
    MUST amend_index_discovery:
      | index-discovery MUST remove the existing `References` entry naming `specs/spec-file-signature.mspec` because that path will trip the {spec_file_not_allowed_finding} check
      | immediately on adoption

Rule R13 [active $cli_cite]
  Given continuous integration validates the spec corpus on every pull request
  Then
    | `mast lint ci` MUST be the canonical CI gate for citation correctness ; `mast cite ack --check` is a local-use convenience for pre-commit hooks and is not part of the CI
    | critical path
    MUST canonical_gate: `mast lint ci` runs the verify-phase sub-checks defined in R7 and surfaces every error and warning attributable to citations
    MUST local_check:
      | `mast cite ack --check` is documented as a local-use command for developers running pre-commit checks ; CI workflows MUST NOT call it as their only citation gate because
      | verify-phase findings already cover the same ground with attributed line numbers
    MUST exit_code_alignment:
      | when `mast cite ack --check` and `mast lint ci` are run on the same corpus state , they MUST agree on whether citations are clean : both return zero exit codes when no
      | error-severity citation finding is present
    MUST documentation:
      | the `amend_cli_command_tree` clause in R12 MUST surface this distinction in user-facing help text so end users understand which command to wire into CI and which to wire
      | into local pre-commit hooks

Rule R14 [active $cite_module]
  Given the cite hash lock format is updated for the pipe-or-fail cutover
  Then the hash prefix MUST be `blake3-v1+fmt-v2:` for all newly-generated cite entries
    MUST prefix_v2: hashes written to mast.lock after the cutover carry `blake3-v1+fmt-v2:`; `blake3-v1+fmt-v1:` is the legacy prefix
    MUST canonical_body_pipe: for a pipe-block constraint value, canonical_body joins the body lines verbatim with `\n`; no pipe framing chars appear in the hashed bytes
    MUST fmt_v1_needs_reack: a lock row with a `blake3-v1+fmt-v1:` prefix MUST yield a `needs_reack` finding and must be re-acknowledged under fmt-v2
