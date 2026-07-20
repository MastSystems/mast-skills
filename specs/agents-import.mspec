spec: agents-import
title: CLI context import: deterministic AGENTS.md to .mspec via AST construction and WritePipeline
status: active
version: 1
extends: cli-api-contract >= 1

uses { component:AgentsImport } from agent-experience
uses { component:Context } from cli

References
  $from_stdin @file=manager/core/src/write.rs#write_spec
  $from_ast @file=manager/core/src/write.rs#write_from_ast
  $visible_verbs_test @file=cli/tests/it/cli_api_contract/r1_visible_verbs.rs
  $format_fn @file=lang/format/src/lib.rs#format
  $spec_file_ast @file=lang/ast/src/lib.rs#SpecFile
  $ensure_within_root @file=internal/utils/src/path.rs#ensure_within_root
  $discover_with_filter @file=index/src/lib.rs#discover_with_filter
  $compare_and_maybe_write @file=cli/src/fs_write.rs#compare_and_maybe_write
  $normative_prefixes @file=lang/ast/src/lib.rs#NORMATIVE_PREFIXES

Targets
  $context_import @file=cli/src/context.rs#run_context_import
  $context_parse @file=cli/src/context.rs#parse_agents_md
  $context_render @file=cli/src/context.rs#render_draft_ast

Depends on
  spec-access >= 1
  index-discovery >= 1
  lang-format >= 1
  lang-ast >= 1

Define
  agents_md_file:
    | a markdown file named `AGENTS.md` (case-sensitive base name), discovered under the operation's positional root using the same walker semantics as index-discovery (mastignore
    | entries, hidden-directory pruning, testdata pruning)
  spec_id_derivation:
    | the spec ID computed from the relative directory of an {agents_md_file} by lowercasing, replacing each path separator with a single hyphen, and appending the literal suffix
    | `-agents-md` ; the relative directory `.` derives `agents-md` ; the relative directory `lint` derives `lint-agents-md` ; the relative directory `lang/parser` derives
    | `lang-parser-agents-md`
  import_provenance:
    | a custom header field emitted into every draft (per the synthesize-from-arguments provenance contract in spec-access) recording the relative path of the source
    | {agents_md_file}, so re-runs can distinguish import-owned drafts from hand-authored specs that happen to share an ID

Boundary
  in:
    | the `mast context import` operation surface ; discovery of {agents_md_file} via $discover_with_filter ; AST-based mapping of markdown headings and normative-prefix bullets
    | into a $spec_file_ast value ; {spec_id_derivation} and collision handling ; emission of {import_provenance} and synthetic Targets anchoring the draft to its source directory
    | ; AST handoff to the pipeline via $from_ast ; the explicit produce-AST-then-classify-then-write sequencing per R5 ; drift / write routing via $compare_and_maybe_write ; the
    | `--check` drift-detection mode ; strict read-only treatment of every source AGENTS.md (the import operation MUST NOT modify, append to, rewrite, or delete any AGENTS.md it
    | discovers) ; positional path-kind validation per R2
  out:
    | rendering of `.mspec` back to AGENTS.md , which belongs to a forthcoming context-render spec ; the AGENTS.md anchor / sentinel protocol that lets render replace only a
    | designated autogen zone and preserve human-authored content alongside it , which also belongs to the render side ; any first-run injection of an anchor into an existing
    | AGENTS.md , which belongs to context-onboard ; parsing of CLAUDE.md , `.cursor/rules` , or any agent-context convention other than AGENTS.md ; canonical formatting , per-file
    | lint , atomic write , and ID-format validation of emitted drafts , all delegated to spec-access ; the normative-prefix token vocabulary , owned by lang-ast via
    | $normative_prefixes ; user-facing documentation updates (README , AGENTS.md tooling section , spec-read / spec-write skill docs) which are required by cli-api-contract R17
    | only when the CLI surface contract itself changes ; the surface contract change is owned by the cli-api-contract amendment PR enumerated in the R1 open markers , and the R17
    | doc updates land in that PR alongside the contract amendment

Compliance mast-governance
  certified: yes

Invariant I1.deterministic_offline [active]
  | `mast context import` performs no network I/O , no subprocess execution beyond the in-process WritePipeline , no clock reads , and no RNG ; identical input trees produce
  | byte-identical output across runs and machines

Invariant I2.normative_preservation [active]
  | every markdown list bullet in a source {agents_md_file} whose body begins with any token in $normative_prefixes appears as a constraint with the same prefix in the emitted
  | draft ; this scope deliberately matches R3 so a free-standing normative paragraph is neither imported nor required by the invariant ; this is the round-trip precondition that
  | makes a future `mast context render` tractable

Invariant I3.shared_infrastructure [active]
  | every duplication-prone surface used by this operation -- file discovery via $discover_with_filter , drift detection via $compare_and_maybe_write , atomic write and spec-body
  | composition via $from_ast , and the normative-prefix vocabulary via $normative_prefixes -- is consumed from a single owning crate ; the import operation MUST NOT add a fourth
  | drift-detection loop, a parallel walker, a hand-rolled spec-body emitter, or a local copy of the normative-prefix list

Invariant I4.agents_md_read_only [active]
  | the import operation MUST NOT open any source AGENTS.md for writing ; the AGENTS.md file system stays exactly as the user left it , including any anchor / sentinel markers
  | placed by context-onboard

Invariant I5.single_pipeline_boundary [active]
  | $context_render produces a $spec_file_ast value ; it MUST NOT call $format_fn , $atomic_write , parse , lint , or any other pipeline stage directly ; the pipeline boundary is
  | $from_ast , which owns lint -> format -> write atomically ; this makes R4 (AST construction) and R5 (pipeline routing) non-overlapping rather than redundantly mandating the
  | format step

Rule R1 [active $context_import]
  Given a user invokes `mast context import` with at most one positional path and an optional `--check` flag
  Then the operation accepts no flags beyond `--check` and the globals inherited from cli-api-contract
    MUST one_positional: passing two or more positional paths exits with the user-error code from cli-api-contract R7 before any walk begins
    MUST no_force_no_dry_run: no `--force` and no `--dry-run` flags exist ; existing-spec conflicts are errors per R5 ; `--check` is the sole non-writing mode
    MUST surface_enumerated: cli-api-contract R1 lists `context` as a visible verb and R21 enumerates `import` as a context subcommand ; $visible_verbs_test pins the visible set

Rule R2 [active $context_import]
  Given the operation resolves the positional path (defaulting to `.`) and the path's kind is determined
  Then
    | it dispatches by path kind , validates containment via $ensure_within_root before any classification , and rejects paths that do not exist or are not regular files or
    | directories
    MUST within_root:
      | every path the operation touches MUST pass $ensure_within_root against the configured root ; positional paths that resolve outside the root exit with the user-error code
      | from cli-api-contract R7 naming the path
    MUST path_missing_error: a positional path that does not exist exits with the user-error code from cli-api-contract R7 with a diagnostic naming the path
    MUST file_short_circuit:
      | a positional path that resolves to a regular file is processed as a single-element set without invoking $discover_with_filter ; the file's base name MUST equal `AGENTS.md`
      | (case-sensitive) ; a regular file with any other base name exits with the user-error code naming the path and a diagnostic stating that import operates only on files named
      | `AGENTS.md`
    MUST dir_via_shared_walker:
      | a positional path that resolves to a directory is walked via $discover_with_filter with a filename predicate matching `AGENTS.md` , in byte-wise ascending path order ; the
      | operation MUST NOT inline a walker or copy ignore-rule logic from index-discovery
    MUST other_path_kinds:
      | a positional path that resolves to a non-regular non-directory entry (symlink loops , devices , sockets , FIFOs) exits with the user-error code naming the path and a
      | diagnostic stating the unsupported file kind
    MUST sorted_consumption: paths surfaced by $discover_with_filter are consumed in the byte-wise ascending order it returns ; no re-sort

Rule R3 [active $context_parse]
  Given the operation reads the bytes of one {agents_md_file}
  Then
    | $context_parse maps the file into an in-memory representation using only literal heading levels and tokens from $normative_prefixes ; no regex on prose , no LLM , no keyword
    | inference
    MUST title_from_h1:
      | the body of the first level-one heading becomes the draft's `title:` field ; a file with no level-one heading aborts processing of that file with a diagnostic
    MUST normative_to_constraint:
      | each markdown list bullet whose body begins with any token in $normative_prefixes becomes one constraint on the draft's single Rule R1 , with the prefix preserved verbatim
      | and the remainder of the bullet body becoming the constraint value
    MUST other_content_open:
      | a file with at least one heading but zero normative bullets produces a draft containing one Rule R1 with an `open:` marker citing the source path , so the human author
      | graduates it explicitly
    MUST no_inference:
      | text outside the first h1 and normative-prefix bullets MUST NOT influence emitted spec structure ; such text is carried as non-normative Then-clause prose in document order
      | , preserved without reinterpretation
    MUST shared_prefix_const: $context_parse MUST consume $normative_prefixes ; it MUST NOT hard-code the prefix list locally
    MUST nested_bullets_parent_prose: a sub-bullet under a normative bullet is carried into the parent constraint's prose, not parsed as a separate constraint

Rule R4 [active $context_render]
  Given $context_parse has produced an in-memory representation for one {agents_md_file}
  Then
    | $context_render constructs a $spec_file_ast value carrying every element the draft needs -- header fields (including {import_provenance}) , Targets , Defines , and the single
    | Rule R1 with constraints -- and that AST value is the deliverable of R4 ; canonical bytes are NOT produced at this stage and $context_render MUST NOT call $format_fn ,
    | $atomic_write , parse , lint , or any other pipeline stage directly
    MUST ast_only:
      | $context_render returns a $spec_file_ast value to its caller ; it MUST NOT return canonical bytes , a formatted string , or a path on disk ; the format / write stages are
      | owned exclusively by the pipeline (R5) per invariant.single_pipeline_boundary
    MUST no_text_templating:
      | $context_render MUST NOT use string concatenation , `format!` , `write!` , or `push_str` to assemble `.mspec` body fragments ; all structure goes through $spec_file_ast
      | field assignment
    MUST single_target:
      | the constructed $spec_file_ast contains exactly one Targets entry `$dir @file=<relative-dir>/AGENTS.md` for sources below the root ; a root-level source emits `$dir
      | @file=AGENTS.md` (no `./` prefix) to match the linker's canonical file-reference normalization so that target-conflict and ref/target-overlap detection treats both forms as
      | the same key
    MUST provenance_emitted: $context_render adds {import_provenance} as a custom header field on the $spec_file_ast value ; it MUST NOT be appended as a free-text fragment
    MUST collision_error:
      | when two distinct {agents_md_file} paths derive the same spec ID via {spec_id_derivation} , the operation exits with the user-error code from cli-api-contract R7 before any
      | AST is built for either source , and the diagnostic names both source paths
    MUST id_format:
      | the operation reuses the existing spec-id validation surface owned by spec-access ; it MUST NOT re-implement ID-format checks ; a derived ID that fails validation exits
      | with the user-error code , naming the offending source path

Rule R5 [active $context_import]
  Given $context_render has produced a $spec_file_ast value for one {agents_md_file}
  Then
    | $context_import hands that AST to $from_ast , which internally runs lint -> format -> write atomically ; $compare_and_maybe_write classifies the on-disk state before the
    | write stage commits ; only then is the atomic rename either performed or suppressed
    MUST via_from_ast:
      | $context_import MUST pass the $spec_file_ast to $from_ast as a single handoff ; it MUST NOT call $format_fn , atomic_write , parse , or lint independently of $from_ast ;
      | $from_ast is the sole pipeline entry point for AST-shaped input , complementing $from_stdin for bytes-shaped input from `spec write`
    MUST classify_before_write:
      | inside the pipeline, $compare_and_maybe_write performs the on-disk classification (unchanged / drift / foreign-conflict / missing) BEFORE the atomic-write stage of
      | $from_ast commits ; a classification of foreign-conflict , raced , malformed (or `--check` mode) suppresses the rename so no bytes ever land on disk for those cases
    MUST via_compare_helper:
      | drift classification MUST come from $compare_and_maybe_write ; the operation MUST NOT inline a read-then-compare-then-write loop ; the verdict variants are the sole drift
      | surface
    MUST idempotent_match:
      | when the existing spec's canonical bytes equal the bytes the current run would produce for the same source , the file is left untouched and reported as `unchanged`
    MUST drift_error:
      | when the existing spec carries {import_provenance} and its canonical bytes differ from the current run's output , the operation exits with the finding exit code from
      | cli-api-contract R7 , naming the source AGENTS.md and the on-disk spec path
    MUST foreign_conflict_error:
      | when the existing spec lacks {import_provenance} , the operation exits with the user-error code from cli-api-contract R7 , refuses to overwrite , and the diagnostic
      | instructs the operator to remove or rename the conflicting spec ; this classification is mode-invariant -- the exit-code class is user-error in both write and `--check`
      | mode , because foreign conflicts represent operator misconfiguration rather than drift state
    MUST check_purity:
      | with `--check` set , zero `.mspec` files are created , modified , or deleted under any combination of inputs ; the operation exits with the success code when every source
      | is `unchanged` ; with the finding code when any source would have produced a drift-error or missing case ; with the user-error code when any source would have produced a
      | foreign-conflict-error , collision-error , or id-format error (matching the non-check exit-code class for each per-file verdict)
