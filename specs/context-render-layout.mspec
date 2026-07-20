spec: context-render-layout
title: AGENTS.md zone layout DSL: root, per-domain, target sections, table rows, footer
status: active
version: 1

uses { component:ContextLayoutDsl } from agent-experience

References
  $all_specs @file=store/src/lib.rs#all_specs
  $specs_by_file_prefix @file=store/src/lib.rs#specs_by_file_prefix
  $all_targets @file=store/src/lib.rs#all_targets
  $generated_marker @file=cli/src/context.rs#GENERATED_MARKER

Targets
  $title_max_len @file=cli/src/context.rs#TITLE_MAX_LEN
  $row_limit_per_group @file=cli/src/context.rs#ROW_LIMIT_PER_GROUP
  $sparse_threshold @file=cli/src/context.rs#SPARSE_THRESHOLD
  $status_group_order @file=cli/src/context.rs#STATUS_GROUP_ORDER
  $footer_template @file=cli/src/context.rs#FOOTER_TEMPLATE
  $render_help_discovery @file=cli/src/context.rs#render_help_discovery

Depends on
  data-plane >= 1

Exports
  target_specs
  status_group
  table_row
  truncated_title
  sparse_form
  overflow_line
  root_layout
  per_domain_layout
  target_section
  target_file_block
  help_discovery_block
  discovery_pointers_block
  footer_template

Define
  target_specs:
    | the spec set rendered into the zone of an AGENTS.md at relative directory D -- when D equals `.` (the corpus root), target_specs is the result of $all_specs ; for any
    | non-root D, target_specs is the result of $specs_by_file_prefix applied to D plus a trailing forward slash ; the corpus's path-index canonicalization (c70e432, file_ref_path
    | strips leading `./`) is relied upon so `lint/` and `./lint/` both resolve to the same target_specs
  status_group:
    | one of `active`, `amended`, `new`, `queued`, `draft`, `retired` ; the canonical iteration order is fixed by $status_group_order to that exact sequence ; `queued` sits between
    | `new` and `draft` because the Lifecycle::Queued variant is a real lifecycle state (per lang-ast Lifecycle enum) and lint treats `{New, Queued}` as related but distinct
  table_row:
    | the canonical 3-tuple emitted for one spec in {root_layout} -- `(spec_id, version, truncated_title)` ; `status` is encoded by the enclosing {status_group} heading in grouped
    | form , or by a `Status` column in {sparse_form} ; {table_row} is emitted ONLY at root , never in {per_domain_layout} ; no count columns are rendered in any layout per
    | invariant.no_count_columns , because the R/T/R triple conflated three unequal quantities (rule_count , target_count , ref_count) under an unlabeled abbreviation that required
    | an out-of-band legend and told the consuming agent nothing it could act on -- the equivalent counts are one CLI call away via `mast describe stats <id>` and `mast list rules
    | --spec <id>`
  truncated_title:
    | a spec's `title` field cleaned to at most $title_max_len characters ; titles longer than that are cut at the last whitespace boundary at or before $title_max_len and the
    | literal three ASCII period characters `...` are appended ; titles at or below the limit are emitted verbatim ; the ellipsis MUST be three literal period bytes (0x2E 0x2E
    | 0x2E), never the U+2026 single-character ellipsis, so byte-diff and grep remain stable
  sparse_form:
    | when the cardinality of {target_specs} is at or below $sparse_threshold and the relative directory is `.` , all status_groups collapse into a single markdown table with four
    | columns (`Spec`, `Status`, `v`, `Title`) ; otherwise root rendering uses grouped form with one H3 heading per non-empty status_group ; {sparse_form} applies only to
    | {root_layout}
  overflow_line:
    | when a status_group in {root_layout} has more than $row_limit_per_group rows, render emits the top $row_limit_per_group rows ranked by `rule_count` descending (ties broken by
    | byte-lex spec ID), followed by a single italic markdown line of the literal form `_... and N more <status_group> specs. Run \`mast list specs --status <status_group>\` for
    | the full list._` where N is the remaining count and the ellipsis is exactly three ASCII period bytes (0x2E 0x2E 0x2E) and never the U+2026 single-character ellipsis ; at
    | non-root prefixes the same line additionally appends ` --file-prefix <dir>/` to the `mast list specs` invocation so the rerun is scoped to the same directory , and at root
    | the `--file-prefix` flag is omitted entirely because the target spec set is already the full corpus ; the rank score uses `rule_count` alone because rules are the
    | load-bearing semantic unit and target / ref counts are linkage telemetry rather than authority
  root_layout:
    | the body emitted when the AGENTS.md's relative directory equals `.` -- the {sparse_form}-or-grouped table of {target_specs} with the {table_row} 3-tuple and the
    | {overflow_line} per group ; the table is a corpus navigation index answering "what specs exist , what is each one called , what is its lifecycle" ; counts are not rendered
    | per invariant.no_count_columns
  per_domain_layout:
    | the body emitted when the AGENTS.md's relative directory is non-root -- exactly two sub-parts in fixed order: {target_section} (the file-to-spec map; omitted when the
    | directory has zero targets) and {footer_template} (which embeds both {help_discovery_block} and {discovery_pointers_block}) ; {per_domain_layout} NEVER emits the
    | {sparse_form} table or status-group H3 headings , and never any numeric-count column per invariant.no_count_columns ; cite tables , inbound ref tables , and the spec roster
    | are NOT pre-cached -- agents discover those via the CLI pointers in {discovery_pointers_block}
  target_section:
    | the leading section of {per_domain_layout} -- an H2 heading of the literal text `## Targets in ` followed by the relative directory wrapped in backticks , a single space ,
    | then the parenthesized cardinality `(N files, M target chips)` where N is the count of distinct files in the directory carrying targets and M is the total target-chip count ;
    | the body emits one {target_file_block} per file in byte-lex order of file path
  target_file_block:
    | the per-file H3 block -- an H3 heading of the file path wrapped in backticks , then a bulleted list of one row per target chip resolving to that file ; each row is of the
    | form `- <spec_id> $<symbol> [<status>] -- <truncated_title>` where spec_id is rendered in backticks , status is the spec's lifecycle in square brackets , and truncated_title
    | applies the same $title_max_len truncation as the root table ; the separator between the status bracket and the truncated title is the two literal ASCII hyphen-minus bytes
    | (0x2D 0x2D) , never the U+2014 em-dash , so the rendered AGENTS.md zone stays byte-stable across locales
  help_discovery_block:
    | the `## Discovering the CLI` sub-block of {footer_template} that teaches the consuming agent to read the CLI surface rather than speculate -- exactly three bullet lines
    | verbatim: (1) `` `mast --help` lists the closed top-level command set (verbs and noun-groups). `` ; (2) `` `mast <command> --help` lists subcommands and flags within a group
    | -- e.g. `mast spec --help`, `mast list --help`, `mast describe --help`, `mast context --help`. `` ; (3) `The closed verb set is normative -- if a command is not surfaced by
    | --help, it does not exist. Agents MUST NOT invent CLI invocations.` ; the block is the canonical substring returned by $render_help_discovery so the help surface can be
    | inspected without parsing the full $footer_template
  discovery_pointers_block:
    | the `## Discovery pointers` sub-block of {footer_template} that names the CLI calls an agent reaches for when investigating spec content -- exactly five bullet lines
    | verbatim:(1) `` `mast spec read <id> [--with-rules]` -- full spec content. `` ; (2) `` `mast describe cited-by <spec> R<n>` -- rules elsewhere that cite this rule
    | (content-pinned). `` ; (3) `` `mast describe cites <spec> R<n>` -- what a rule depends on. `` ; (4) `` `mast describe inbound <id>` -- every inbound relationship for a spec.
    | `` ; (5) `` `mast graph <id> --edge deps --direction out` -- walk the dependency graph. `` ; the block is emitted inline as part of the literal $footer_template constant
    | rather than via a standalone helper -- the helper boundary in code corresponds to {help_discovery_block} only , and the discovery pointers live in $footer_template so the two
    | sub-blocks compose into one ASCII-only literal
  footer_template:
    | the literal markdown block emitted after the last body section and before the closing sentinel -- identical for {root_layout} and {per_domain_layout} -- a single sentence
    | pinning the symmetric "specs MUST be read via `mast spec read` and written via `mast spec write` / `mast spec create` / `mast spec patch` / `mast spec delete`" contract so
    | the parse , lint , and format pipeline runs before bytes land on disk , then the {help_discovery_block} which lists the three `mast --help` lines , then the
    | {discovery_pointers_block} which lists the five CLI pointer lines ; the footer MUST NOT reference harness-internal hook plumbing (the `/spec-read` PreToolUse hook , Claude
    | Code skills , or any agent-specific machinery) because the rendered zone is consumed across multiple AI agents whose harness plumbing varies ; the contract that generalizes
    | is "use the mast CLI" , not "the hook will block you"

Boundary
  in:
    | the layout DSL that names the rendered shapes a `mast context render` operation emits into the mast-managed zone of an AGENTS.md ; the dispatch rule between {root_layout} and
    | {per_domain_layout} keyed on relative-directory-equals-`.` ; the {sparse_form} threshold check , the grouped-vs-sparse table shape at root , the {overflow_line}
    | rank-and-truncate behavior per status_group ; the {target_section} cardinality header and {target_file_block} per-file emission for non-root directories ; the byte-pinned
    | constants $title_max_len , $row_limit_per_group , $sparse_threshold , $status_group_order , and the verbatim text of $footer_template (which embeds {help_discovery_block} and
    | {discovery_pointers_block}) ; the {truncated_title} ellipsis rules (three ASCII period bytes , never U+2026)
  out:
    | the CLI surface and flag set of `mast context render` (owned by the parent context-render spec) ; discovery of AGENTS.md files , mast-managed-zone structural classification ,
    | and the placeholder/generated/foreign/malformed state machine (all owned by the parent) ; write routing through compare-and-maybe-write and the `--check` mode (owned by the
    | parent) ; localization of any rendered byte (the layout is ASCII-only and version-pinned by definition) ; rule-level target granularity in {target_file_block} (today targets
    | bind to spec-level symbols ; rule-level binding is a data-plane follow-up tracked on the parent) ; pre-caching inbound or outbound cite tables , inbound ref tables , or a
    | spec roster into {per_domain_layout} (ablated in context-render v4 -- agents reach those via the {footer_template} CLI pointers)

Invariant I1.layout_fork [active]
  | the body layout dispatches purely on whether the AGENTS.md's relative directory equals `.` -- root yields {root_layout} , non-root yields {per_domain_layout} ; the two layouts
  | share only the {footer_template} suffix ; no other input (target_specs cardinality , status mix , file count) influences which layout is selected

Invariant I2.no_count_columns [active]
  | no rendered table , at root or per-domain , contains a numeric-count column ; rule_count appears only as the {overflow_line} rank score ; agents who need counts call `mast
  | describe stats <id>` or `mast list rules --spec <id>`

Invariant I3.byte_pinned_constants [active]
  | $title_max_len equals exactly 72 , $row_limit_per_group equals exactly 25 , $sparse_threshold equals exactly 4 , and $status_group_order equals exactly the six-element sequence
  | `active`, `amended`, `new`, `queued`, `draft`, `retired` ; changing any of these values is a spec amendment

Invariant I4.per_domain_target_only [active]
  | {per_domain_layout} emits at most one body section -- {target_section} -- before {footer_template} ; no cite tables , no inbound ref tables , no spec roster , and no other
  | auto-generated body sub-block is rendered ; the ablation is intentional , trading pre-cached data dumps for one-line CLI discovery pointers in the footer

Rule R1 [active $status_group_order]
  Given a renderer has identified one AGENTS.md and needs to compute the spec set rendered into its zone
  Then it selects and sorts {target_specs} for the file's relative directory in the canonical render order
    MUST root_uses_all_specs:
      | when the AGENTS.md's relative directory equals `.` (the corpus root) , {target_specs} is the result of calling $all_specs on the corpus ; passing the empty string or `.` as
      | a prefix to $specs_by_file_prefix is NOT used , because the corpus's path-index keys never carry a `./` segment and an empty-prefix match returns specs that have file
      | entries rather than every spec
    MUST nonroot_uses_prefix:
      | when the AGENTS.md's relative directory is non-root , {target_specs} is the result of $specs_by_file_prefix called with the relative directory plus a trailing forward slash
      | (e.g. `lint/`) ; the canonicalization fix c70e432 ensures `./lint/` and `lint/` resolve identically , so render emits the form without the `./` prefix
    MUST canonical_sort:
      | target_specs are sorted first by $status_group_order position (active < amended < new < queued < draft < retired) , then by byte-lex spec ID within each group ; the sort is
      | stable and matches `mast list specs` default ordering
    MUST sparse_form_threshold:
      | at root , when the cardinality of {target_specs} is less than or equal to $sparse_threshold (4) , the renderer emits {sparse_form} ; otherwise root emits grouped form ;
      | {sparse_form} does NOT apply to non-root directories , which always use {per_domain_layout} regardless of cardinality

Rule R2 [active $footer_template]
  Given a renderer has selected and sorted {target_specs} for one AGENTS.md and is constructing the bytes of the mast-managed zone
  Then
    | the zone body emission follows the canonical order -- $generated_marker on its own line at column 0 , then a human-readable "do not edit" HTML comment , then the heading ,
    | then the body chosen per invariant.layout_fork , then {footer_template}
    MUST generated_marker_first:
      | the first non-empty line inside the zone is exactly $generated_marker on its own line at column 0 ; this marker is what distinguishes the generated state from placeholder
      | and foreign zones on re-render
    MUST layout_dispatch:
      | when the AGENTS.md's relative directory equals `.` , the body is {root_layout} ; otherwise the body is {per_domain_layout} ; the dispatch is pure on relative directory per
      | invariant.layout_fork
    MUST root_heading:
      | at root , the H2 heading is the literal text `## Specs governing ` followed by the relative directory wrapped in backticks (the literal `.`) , a single space , then the
      | parenthesized cardinality `(N of TOTAL)` where N is the count of {target_specs} and TOTAL is the total spec count in the corpus
    MUST root_grouped_body:
      | at root , for non-{sparse_form} renders the body emits one `### <Status>` H3 heading per non-empty {status_group} followed by a markdown pipe table with three columns --
      | `Spec`, `v`, `Title` ; empty status_groups are omitted entirely (no heading and no empty table)
    MUST root_sparse_body:
      | at root , for {sparse_form} renders the body emits a single markdown pipe table with four columns -- `Spec`, `Status`, `v`, `Title` ; no status_group H3 headings are
      | emitted
    MUST root_table_row_format:
      | at root , each {table_row} renders the spec ID in backticks , the version as a bare integer , and the title via {truncated_title} ; retired specs render their spec ID
      | wrapped in markdown strikethrough markers (`~~id~~`) ; no other {status_group} applies strikethrough ; no count column is rendered , per invariant.no_count_columns
    MUST root_overflow_emission:
      | at root , a {status_group} whose row count exceeds $row_limit_per_group renders the top $row_limit_per_group rows ranked by `rule_count` descending (ties broken by byte-lex
      | spec ID) followed by an {overflow_line} ; the overflow line is the only deterministic exception to the byte-lex sort within a group
    MUST footer_emission:
      | $footer_template is emitted verbatim after the last body section and before the closing sentinel line ; the footer bytes are pinned in code as a `pub const` and are
      | ASCII-only ; the footer MUST NOT mention harness-internal hook plumbing (per the {footer_template} Define) ; the footer MUST include both the {help_discovery_block} and the
      | {discovery_pointers_block} verbatim , in that order

Rule R3 [pending]
  Given a renderer is emitting the body of an AGENTS.md whose relative directory is non-root , and {target_specs} has been computed for that directory
  Then
    | it emits {per_domain_layout} -- the file-anchored body that answers "which rules bind the file under modification" via a single {target_section} -- followed by
    | {footer_template}
    MUST target_section_emitted:
      | {target_section} is the sole body section ; its body emits one {target_file_block} per file in byte-lex order of file path ; the file set is computed by iterating
      | $all_targets , filtering by `file_path.starts_with(rel_dir + "/")` , and grouping the resulting `TargetRecord` slice by `file_path`
    MUST target_file_block_format:
      | each {target_file_block} renders an H3 heading of the file path wrapped in backticks , then one bullet per target chip resolving to that file ; each bullet is the literal
      | form `- ` followed by the spec ID in backticks , a space , the target chip's `$<symbol>` , a space , the spec status in square brackets , a space-dash-space , and the
      | {truncated_title} of the owning spec
    MUST per_domain_no_count_column:
      | {per_domain_layout} MUST NOT render any numeric-count column in any of its sections ; this is the per-domain restatement of invariant.no_count_columns
    open: a Corpus facet `targets_under_prefix(path_prefix: &str) -> Vec<TargetRecord>` is planned for a follow-up amendment to data-plane to replace the current scan over
    open: $all_targets ; the scan is O(total targets) which is acceptable at the current corpus size (~200 targets) but the facet would make the join intent explicit
    open: rule-level target granularity in {target_file_block} (e.g. listing `mast-loop R8` next to `$loop_event` rather than just the target symbol) requires a constraint-text
    open: scan that joins each rule's constraint text to the target symbols it mentions ; this is a follow-up amendment to data-plane (a `rule_target_refs(spec_id, rule_id)` facet)
    open: is intentionally NOT in this spec's scope ; the current rule renders at spec/symbol granularity
