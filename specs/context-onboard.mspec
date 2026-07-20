spec: context-onboard
title: CLI context onboard: idempotently insert mast-managed sentinel zone into AGENTS.md
status: active
version: 1
extends: cli-api-contract >= 1

uses { component:ContextOnboard } from agent-experience
uses { component:Context } from cli

References
  $discover_with_filter @file=index/src/lib.rs#discover_with_filter
  $compare_and_maybe_write @file=cli/src/fs_write.rs#compare_and_maybe_write
  $context_error @file=cli/src/context.rs#ContextError
  $atomic_write @file=internal/utils/src/fs.rs#atomic_write
  $ensure_within_root @file=internal/utils/src/path.rs#ensure_within_root

Targets
  $context_onboard @file=cli/src/context.rs#run_context_onboard
  $sentinel_begin @file=cli/src/context.rs#SENTINEL_BEGIN
  $placeholder_marker @file=cli/src/context.rs#PLACEHOLDER_MARKER
  $initial_zone_body @file=cli/src/context.rs#INITIAL_ZONE_BODY

Depends on
  spec-access >= 1
  index-discovery >= 1
  agents-import >= 1

Exports
  sentinel_begin_grammar
  sentinel_end_grammar
  code_block_context
  onboarded_state
  placeholder_marker

Define
  agents_md_file:
    | a regular file whose base name is exactly `AGENTS.md` (case-sensitive), discovered under the operation's positional root using the same walker semantics as index-discovery
    | (mastignore entries, hidden-directory pruning, testdata pruning) ; directories and other non-regular files (FIFOs, sockets, device nodes) with the base name `AGENTS.md` are
    | filtered out at discovery time and never surfaced to classification
  named_file_arg:
    | a positional path that resolves to a regular file whose base name is NOT `AGENTS.md` ; the file-short-circuit branch of R2 admits these for explicit testing or staging
    | purposes ; they are NOT considered {agents_md_file} and the R4 symlink-target-basename refusal does NOT apply to them (because R4's trigger is "an {agents_md_file} whose
    | apparent base name is `AGENTS.md`", which {named_file_arg} is not)
  input_file:
    | any file the operation processes -- either an {agents_md_file} surfaced by discovery or {named_file_arg} surfaced by the file-short-circuit branch of R2 ; classification
    | (R3), append construction (R4 EOL / BOM / empty-input rules), and write routing (R5) apply uniformly to {input_file} regardless of which kind it is , so the spec's mutation
    | contract covers both branches with one rule set
  sentinel_begin_grammar:
    | the canonical byte sequence emitted into $sentinel_begin and accepted during classification ; the literal `<!--`, then zero or more space (0x20) or tab (0x09) bytes, then
    | `MAST:BEGIN`, then zero or more space or tab bytes, then `-->` ; classification accepts the whitespace-tolerant form (`<!--MAST:BEGIN-->` and `<!-- MAST:BEGIN -->` are
    | equivalent) but emission uses exactly `<!-- MAST:BEGIN -->`
  sentinel_end_grammar: the corresponding canonical form for END ; `<!-- MAST:END -->` on emission ; whitespace-tolerant `<!--\s*MAST:END\s*-->` on classification
  code_block_context:
    | any line that lies inside a markdown fenced code block (opened by a line whose first non-whitespace bytes are three or more consecutive backticks (0x60) or three or more
    | consecutive tildes (0x7E), and closed by a line at the same or shallower indent containing only the same fence character repeated at least the same number of times) , OR
    | inside a four-space (or one-tab) indented code block (a contiguous run of lines each beginning with at least four spaces or one tab character, separated optionally by blank
    | lines, that follows a blank line and is not itself inside a list item) ; classification tracks this context line by line and MUST NOT recognize a sentinel pattern that
    | appears inside {code_block_context}
  placeholder_marker:
    | the literal byte sequence `<!-- MAST:PLACEHOLDER -->` emitted on its own line inside {initial_zone_body} ; the structural marker that lets context-render recognize "zone
    | still contains the onboard placeholder, treat as empty for first populate" without text-comparing the human-readable prompt line ; render's contract MUST treat any zone whose
    | content contains $placeholder_marker as equivalent to an empty zone for the purposes of its drift / write decision
  initial_zone_body:
    | the literal bytes appended when an {input_file} is in {unonboarded_state} -- an LF (0x0A) separator (omitted only when the file is empty, see R4), then `<!-- MAST:BEGIN -->`,
    | LF, `<!-- MAST:PLACEHOLDER -->`, LF, the literal human-readable prompt line ``Run `mast context render` to populate.``, LF, `<!-- MAST:END -->`, LF -- ASCII-only,
    | locale-independent, version-pinned via the $initial_zone_body constant ; the bytes are byte-for-byte fixed and MUST NOT vary by environment
  onboarded_state:
    | the property that an {input_file} contains exactly one line matching {sentinel_begin_grammar} and exactly one line matching {sentinel_end_grammar} , both outside any
    | {code_block_context} , both at column 0 of their respective lines , with the BEGIN line at a lower byte offset than the END line
  unonboarded_state:
    | the property that an {input_file} contains zero matches of {sentinel_begin_grammar} and zero matches of {sentinel_end_grammar} at column 0 outside {code_block_context} ;
    | indented sentinel-shaped lines and sentinel-shaped lines inside code blocks do NOT count as matches and do NOT push the file into {malformed_state} (they are ordinary content
    | per R3 column_zero_required)
  malformed_state:
    | the property that an {input_file} contains one or more sentinel matches at column 0 outside {code_block_context} but is not in {onboarded_state} ; concretely: an orphan BEGIN
    | without a matching END (or vice versa), an END appearing at a lower byte offset than the BEGIN, two or more matches of BEGIN at column 0, or two or more matches of END at
    | column 0 ; indented sentinel-shaped lines are NOT part of this definition (see R3 column_zero_required)
  race_window:
    | the contiguous interval between the operation's read of an {input_file} and its atomic rename of the post-mutation bytes over the same path ; the operation re-stats the
    | target before rename and compares the captured (inode , size , mtime) triple ; on any mismatch the per-file write is aborted with the finding exit code

Boundary
  in:
    | the `mast context onboard` operation surface ; discovery and regular-file filtering of {agents_md_file} via $discover_with_filter ; admission of {named_file_arg} via the
    | file-short-circuit branch of R2 ; structural classification of every {input_file} as {onboarded_state} , {unonboarded_state} , or {malformed_state} per
    | {sentinel_begin_grammar} , {sentinel_end_grammar} , and {code_block_context} ; append-only insertion of {initial_zone_body} (containing $placeholder_marker) when in
    | {unonboarded_state} ; EOL preservation and BOM preservation per R4 ; write routing through $compare_and_maybe_write ; race-window detection per {race_window} (the (inode ,
    | size , mtime) stat triple) ; symlink-target basename validation per R4 (applied only to {agents_md_file} , not to {named_file_arg}) ; positional-path containment via
    | $ensure_within_root ; the `--check` drift-detection mode
  out:
    | rendering content into the zone delimited by the sentinel pair , which belongs to a forthcoming context-render spec (which MUST honor $placeholder_marker per its definition
    | above) ; multi-zone support inside a single {input_file} ; reformatting , reflowing , whitespace normalization , or any modification of bytes outside the appended region ;
    | the `mast context import` operation surface , owned by agents-import ; canonical formatting of the inserted bytes (they are literal and bypass any formatter) ; localization
    | or per-locale text variation of $initial_zone_body ; advisory file locks (flock) , whose adoption is an open question and a follow-up to this spec ; cryptographic-strength
    | race detection (a full content-hash compare every read-classify-write cycle is
    | out of scope ; race detection here is best-effort metadata-based per the (inode , size , mtime) check) ; user-facing documentation updates required by cli-api-contract R17 ,
    | which land alongside the cli-api-contract amendment PR enumerated by the agents-import R1 open markers

Invariant I1.deterministic_offline [active]
  | $context_onboard performs no network I/O , no subprocess execution beyond the in-process $atomic_write rename, no clock reads , and no RNG ; identical input file bytes produce
  | byte-identical output bytes across runs, machines, and locales

Invariant I2.idempotent [active]
  | re-running $context_onboard over any {input_file} already in {onboarded_state} leaves the file byte-identical and is reported as `unchanged` ; the operation reaches a fixed
  | point after one successful run on each file

Invariant I3.outside_zone_preserved [active]
  | for every {input_file} the operation mutates , every byte of the pre-existing file content appears in the output at the same byte offset , unchanged ; only the appended region
  | (everything at and after the original end-of-file) is new ; the operation MUST NOT modify , reorder , or insert into any pre-existing byte range

Invariant I4.agents_md_exception [active]
  | this spec is the explicit narrow exception to agents-import invariant.agents_md_read_only ; onboard is the one operation in the `mast context` family that opens an
  | {agents_md_file} (or {named_file_arg}) for writing , and its writes are confined to appending {initial_zone_body} to a file in {unonboarded_state}

Invariant I5.race_detect_best_effort [active]
  | $context_onboard MUST re-stat the target before rename and compare the captured (inode , size , mtime) triple ; on any mismatch the per-file write is aborted with the finding
  | exit code and the file is reported as `raced` with the source path named in the diagnostic ; this is a best-effort metadata-based check and not a content hash -- concurrent
  | edits that preserve inode, size, and mtime (an attacker rewriting the file with identical-length bytes inside the timestamp granularity window, or a filesystem with
  | second-resolution mtimes seeing two writes inside the same second) are NOT guaranteed to be detected ; the guarantee is that ordinary editor saves and most filesystem mutations
  | are caught

Invariant I6.placeholder_structural [active]
  | the contract between onboard and render is structural via $placeholder_marker , not textual via the human-readable prompt line ; render MUST treat any zone containing
  | $placeholder_marker as equivalent to an empty zone ; the human-readable prompt line MAY change in a future version without breaking render's drift detection , as long as
  | $placeholder_marker remains a literal substring of the zone

Rule R1 [active $context_onboard]
  Given a user invokes `mast context onboard` with at most one positional path and an optional `--check` flag
  Then the operation accepts no flags beyond `--check` and the globals inherited from cli-api-contract
    MUST one_positional: passing two or more positional paths exits with the user-error code from cli-api-contract R7 before any walk begins
    MUST no_force_no_dry_run: no `--force` and no `--dry-run` flags exist ; `--check` is the sole non-writing mode , matching the sibling `mast context import` flag surface
    MUST surface_enumerated: cli-api-contract R21 enumerates `onboard` as a context subcommand ; the visible-verb set is pinned there
    MUST no_advisory_lock:
      | $context_onboard takes no advisory file lock (flock) ; it relies solely on invariant.race_detect_best_effort (detect-and-abort on (inode, size, mtime) mismatch) , because
      | flock semantics differ enough across network filesystems and Windows to make portability hostile

Rule R2 [active $context_onboard]
  Given the operation resolves the positional path (defaulting to `.`)
  Then it dispatches by path kind and validates containment before any classification
    MUST within_root:
      | every {input_file} the operation touches MUST pass $ensure_within_root against the configured root ; positional paths that resolve outside the root exit with the user-error
      | code naming the path
    MUST file_short_circuit:
      | a positional path that resolves to a regular file is processed as a single-element set without invoking $discover_with_filter ; the file's apparent base name is not
      | required to equal `AGENTS.md` (the {named_file_arg} branch), so an operator may target a renamed fixture explicitly ; the R4 symlink-target-basename refusal does NOT apply
      | to {named_file_arg} because R4's trigger is restricted to files whose apparent base name is `AGENTS.md`
    MUST file_missing_error: a positional path that does not exist exits with the user-error code from cli-api-contract R7 with a diagnostic naming the path
    MUST dir_via_shared_walker:
      | a positional path that resolves to a directory is walked via $discover_with_filter with a filename predicate matching `AGENTS.md` , in byte-wise ascending path order ; the
      | operation MUST NOT inline a walker or copy ignore-rule logic from index-discovery ; $discover_with_filter is responsible for the regular-file filter (per {agents_md_file})
    MUST sorted_consumption: discovered paths are consumed in the ascending order $discover_with_filter returns ; no re-sort
    MUST cold_start_scaffold:
      | a directory walk that discovers zero AGENTS.md files scaffolds a minimal ./AGENTS.md (an H1 heading plus the sentinel zone via the shared onboarded-bytes path ,
      | so a re-run is an idempotent no-op) and reports `created ./AGENTS.md` ; under `--check` nothing is written and an explicit no-AGENTS.md notice is printed at exit 0 ,
      | because zone presence is a doctor advisory , not a lint gate

Rule R3 [active $context_onboard]
  Given $context_onboard has read the bytes of one {input_file}
  Then it classifies the file by structural scan into {onboarded_state} , {unonboarded_state} , or {malformed_state}
    MUST structural_classification:
      | classification walks the file line by line , tracking {code_block_context} state ; sentinel matches inside {code_block_context} are ignored for classification (this lets
      | AGENTS.md safely document mast's own onboarding behavior in a fenced code block without false-positive onboarded detection)
    MUST grammar_tolerant_match:
      | classification accepts any line whose contents (trimmed of trailing newline) match {sentinel_begin_grammar} or {sentinel_end_grammar} as a sentinel match , when the line
      | begins at column 0 (no leading whitespace) and lies outside {code_block_context} ; the whitespace-tolerant grammar means `<!--MAST:BEGIN-->` and `<!-- MAST:BEGIN -->` are
      | both accepted as the BEGIN sentinel
    MUST column_zero_required:
      | a sentinel-shaped line indented by any number of space or tab bytes is NOT classified as a sentinel and does NOT contribute to {malformed_state} ; such lines are treated as
      | ordinary content ; this rule and the {malformed_state} definition agree -- indented sentinels are explicitly excluded from both onboarded and malformed classification (this
      | prevents misclassification of sentinels nested inside list items or block quotes)
    MUST onboarded_unchanged:
      | an {input_file} in {onboarded_state} produces no mutation and is reported as `unchanged` ; the file's existing zone content (between BEGIN and END) is left intact even if
      | it differs from {initial_zone_body} (the user may have curated the placeholder text further; onboard does not overwrite curated content)
    MUST unonboarded_appends_initial_zone:
      | an {input_file} in {unonboarded_state} is mutated by appending {initial_zone_body} to its existing bytes (with R4's empty-input and EOL rules applied) ; no other byte in
      | the file is changed (per invariant.outside_zone_preserved) ; this applies uniformly to {agents_md_file} surfaced by discovery and {named_file_arg} surfaced by R2
      | file_short_circuit
    MUST malformed_refuses_mutation:
      | an {input_file} in {malformed_state} is left untouched ; the operation continues processing subsequent files in the run , aggregates malformed cases into the per-file
      | diagnostic list , and exits the overall run with the user-error code ; the diagnostic for each malformed file names the path and the specific malformation kind (orphan
      | BEGIN , orphan END , inverted order , duplicate BEGIN , duplicate END) ; indented sentinel-shaped lines do NOT appear in this diagnostic list because they are not part of
      | {malformed_state}

Rule R4 [active $context_onboard]
  Given $context_onboard has determined that an {input_file} requires the append of {initial_zone_body}
  Then it constructs the post-mutation bytes per the EOL , BOM , empty-input , and symlink rules below
    MUST empty_input_no_leading_lf:
      | when the input file is exactly 0 bytes , the appended region MUST NOT include the leading LF separator ; the file's first byte after mutation is `<` (the start of
      | $sentinel_begin)
    MUST eol_preservation:
      | the LF separators inside $initial_zone_body MUST be replaced with the dominant EOL convention of the input (either LF or CRLF) ; the dominant convention is whichever EOL
      | byte sequence occurs more frequently in the input file ; ties resolve to LF ; an empty file defaults to LF ; a file with no EOL at all (no `\n` or `\r\n`) is treated as
      | LF-dominant
    MUST trailing_eol_alignment:
      | when the input file does not end with the dominant EOL byte sequence , the appended region prepends one instance of the dominant EOL sequence before $sentinel_begin to
      | ensure the BEGIN sentinel appears at column 0 of its own line
    MUST bom_preservation:
      | a UTF-8 BOM (0xEF 0xBB 0xBF) at the start of the input is preserved verbatim ; the appended region MUST NOT introduce a second BOM or modify the existing one
    MUST symlink_target_basename:
      | when an {agents_md_file} (a file whose apparent base name is `AGENTS.md`) is a symlink whose resolved target has a base name other than `AGENTS.md` , the operation MUST
      | refuse to mutate the file ; the diagnostic names the original path , the resolved target path , and instructs the operator to remove the symlink , run onboard on the
      | canonical file , and re-create the symlink afterwards if needed ; this refusal does NOT apply to {named_file_arg} (per R2 file_short_circuit) , because R4's trigger is
      | specifically "apparent base name is `AGENTS.md` and resolved base name differs"

Rule R5 [active $context_onboard]
  Given $context_onboard has determined the post-mutation bytes for one {input_file}
  Then the on-disk write is routed through $compare_and_maybe_write with race-window detection and `--check` purity enforced
    MUST via_compare_helper:
      | write classification MUST come from $compare_and_maybe_write ; the operation MUST NOT inline a read-then-compare-then-write loop ; the verdict variants (Unchanged / Wrote /
      | WouldChange / Missing) are the sole drift surface for the per-file decision ; this applies uniformly to {agents_md_file} and {named_file_arg}
    MUST race_check:
      | between the read in R3 and the rename inside $compare_and_maybe_write , the operation MUST re-stat the target path and confirm that the (inode , size , mtime) triple equals
      | the values captured at read time ; on any mismatch the per-file write is aborted and the file is reported as `raced` per invariant.race_detect_best_effort ; this check is
      | best-effort metadata-based and is in addition to whatever atomicity $atomic_write provides
    MUST check_no_tempfile:
      | with `--check` set , the operation MUST NOT create temporary files , MUST NOT call $atomic_write , and MUST NOT open any {input_file} for writing ; classification reads
      | only ; the on-disk state is provably unchanged after the run
    MUST exit_code_table:
      | the exit code from $context_onboard is the maximum severity of any per-file outcome , per the following table -- `unchanged` exits with the success code , `Wrote` exits
      | with the success code , `WouldChange` (under --check) exits with the finding code from cli-api-contract R7 , {malformed_state} exits with the user-error code , `raced`
      | exits with the finding code , symlink-target-basename refusal exits with the user-error code , filesystem I/O failure exits with the internal-error code from
      | cli-api-contract R7 internal_path (matching the rule that filesystem failure is classified as exit_internal, not user-error)
    MUST error_type:
      | errors surfaced by this operation are $context_error variants (for example `Malformed` and `OnboardWouldChange`) , so the `mast context` family presents one error surface
      | to the top-level CLI ; onboard adds no separate error enum
