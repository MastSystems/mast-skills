spec: design-lifecycle
title: Design-doc-as-anchor lifecycle: AnchorKind ADT, naming convention, existence validation, graduation gate, and design/plan extension headers
status: active
version: 4

Targets
  $graduate @file=inspect/src/lib.rs#graduate
  $lint_validators @file=lint/src/lib.rs
  $schema @file=mspec.schema
  $inspect_export @file=inspect/export/src/lib.rs
  $config @file=cfg/src/lib.rs
  $ast @file=lang/ast/src/lib.rs
  $parser @file=lang/parser/src/lib.rs

Depends on
  lint-per-file >= 2
  lint-per-file-chips >= 1
  custom-headers >= 2
  lang-ast >= 2
  lang-parser >= 2

Define
  anchor_kind:
    | the ADT enum on every @file= target classifying it at parse time into one of six variants -- Code, Design, Plan, Context, Skill, or Doc -- parsed once at the boundary so all
    | downstream consumers pattern-match on the variant rather than inspecting file path strings
  code_anchor:
    | the AnchorKind::Code variant; the resolved path points to an existing source file (.rs .ts .toml .yml .sh .ebnf or any non-.md/.txt extension); broken code anchors are always
    | errors regardless of spec status; it does not block graduation
  design_anchor: the AnchorKind::Design variant; the resolved path ends in -design.md and points to an existing file; it blocks graduation and is an error on active rules
  plan_anchor:
    | the AnchorKind::Plan variant; the resolved path ends in -plan.md and points to an existing file; like {design_anchor} it blocks graduation and is an error on active rules
  context_anchor:
    | the AnchorKind::Context variant for agent-context files matched by exact filename (AGENTS.md , CLAUDE.md , copilot-instructions.md , .cursorrules); the file must exist; it
    | does not block graduation and is valid on active rules
  skill_anchor: the AnchorKind::Skill variant for skill files matched by the exact filename SKILL.md; the file must exist; it does not block graduation and is valid on active rules
  doc_anchor: the AnchorKind::Doc variant for any other .md or .txt file; the file must exist; it does not block graduation and is valid on active rules
  docs_dir: the directory configured in mast.toml where design and plan documents live; defaults to docs/; resolved and verified like specs_dir
  graduation_gate:
    | the check in graduate() that pattern-matches on {anchor_kind} via blocks_graduation() and rejects any anchor where it holds -- AnchorKind::Design or AnchorKind::Plan --
    | forcing transition to a non-blocking anchor before a rule can reach active status
  naming_convention:
    | the parser-enforced total classification of every @file= target -- paths ending -design.md map to Design , -plan.md map to Plan , the exact context filenames map to Context ,
    | SKILL.md maps to Skill , any other .md or .txt maps to Doc , and every other extension maps to Code ; no .md path is a parse error
  design_header:
    | the spec-level design: extension header naming a -design.md document under {docs_dir}; it is the design-phase channel for a not-yet-built spec and is independent of rule
    | status chips, which never carry anchors while a rule is new

Boundary
  in:
    | the AnchorKind ADT in lang/ast; the parser classification logic in lang/parser; lint validators dispatching on AnchorKind variants; the graduation gate in inspect; design:
    | and plan: extension header fields in mspec.schema; the docs_dir configuration key in mast.toml; the removal of the new-spec existence-check skip for non-blocking anchors
  out:
    | the content format of design documents (freeform markdown); heading anchor validation within markdown files (file existence only, not fragment resolution); the design
    | document authoring workflow itself; the specifics of .march edge proof graduation which is already handled by the note: to @file= transition; rule status chip anchor rules,
    | which are owned by lint-per-file-chips and forbid anchors on new rule chips

Invariant I1.parse_once_classify_at_boundary [active]
  | the parser classifies every @file= target into exactly one of the six AnchorKind variants once at parse time; no downstream consumer inspects file path strings to determine
  | anchor type

Invariant I2.code_anchors_always_exist [active]
  | an AnchorKind::Code target must resolve to an existing file regardless of spec status; the new-spec skip in the linker is removed; a not-yet-built spec expresses its
  | design-phase state through the spec-level {design_header} (or a Design or Plan anchor declared in Targets), never through a new rule status chip, which per lint-per-file-chips
  | carries no anchors

Invariant I3.design_anchors_always_exist [active]
  an AnchorKind::Design or AnchorKind::Plan target must resolve to an existing -design.md or -plan.md file regardless of spec status

Invariant I4.active_rules_no_blocking_anchor [active]
  | a rule with active status must not carry a graduation-blocking anchor; AnchorKind::Design or AnchorKind::Plan on an active rule is an error caught by the linter;
  | AnchorKind::Code , Context , Skill , and Doc are all permitted on active rules

Invariant I5.total_classification [active]
  | every @file= path is classified into exactly one of the six AnchorKind variants by a total parse-time function; no .md or .txt path is a parse error and there is no
  | unclassified category

Invariant I6.chip_anchors_owned_elsewhere [active]
  | rule status chips never carry anchors while a rule is new and must carry only non-blocking anchors once active; the chip anchor rules are owned by lint-per-file-chips, and this
  | spec governs only how @file= targets in Targets and References and the design:/plan: headers are classified and validated

Rule R1 [active $config]
  Given a mast.toml configuration file
  Then it accepts a docs_dir key that specifies where design and plan documents live
    MUST default_value: when docs_dir is absent the default is docs
    MUST resolve_like_specs_dir: docs_dir is resolved relative to the project root and verified as an existing directory following the same pattern as specs_dir
    MUST allowed_key: docs_dir is added to the ALLOWED_KEYS array in cfg/src/lib.rs
    MUST config_struct: Config gains a docs_dir PathBuf field

Rule R2 [active $ast]
  Given the lang/ast crate
  Then it defines an AnchorKind enum with six variants
    MUST code_variant: AnchorKind::Code for source code anchors (any non-.md/.txt extension); it is the default variant
    MUST design_plan_variants: AnchorKind::Design for -design.md and AnchorKind::Plan for -plan.md; both return true from blocks_graduation()
    MUST context_skill_doc_variants:
      | AnchorKind::Context , AnchorKind::Skill , and AnchorKind::Doc for agent-context , skill , and other markdown/text files; all return false from blocks_graduation()
    MUST exhaustive_match: every consumer of an anchor pattern-matches on AnchorKind; no consumer inspects the file_ref path to determine anchor type
    MUST on_ref_entry: the RefEntry struct in the AST carries an anchor_kind: AnchorKind field alongside the file_ref: String field

Rule R3 [active $parser]
  Given the parser processing an @file= target in Targets or References
  Then it classifies the target into one of the six AnchorKind variants at parse time via a total function
    MUST design_classification: a path ending in -design.md is classified AnchorKind::Design
    MUST plan_classification: a path ending in -plan.md is classified AnchorKind::Plan
    MUST context_classification: an exact filename of AGENTS.md , CLAUDE.md , copilot-instructions.md , or .cursorrules is classified AnchorKind::Context
    MUST skill_classification: an exact filename of SKILL.md is classified AnchorKind::Skill
    MUST doc_classification: any other path ending in .md or .txt is classified AnchorKind::Doc
    MUST code_classification: every other path is classified AnchorKind::Code
    MUST total_no_parse_error: the classifier is total; no .md or .txt path produces a parse error

Rule R4 [active $lint_validators]
  Given a lint run over a spec with non-blocking anchors (Code , Context , Skill , or Doc)
  Then the linter validates file existence for all specs including new specs
    MUST no_status_skip: the linker verify phase validates non-blocking anchor existence on every spec regardless of status; the previous new-spec skip is removed
    MUST error_severity: a non-blocking anchor pointing to a non-existent file is an error at any spec status
    MUST fragment_validation: when the anchor has a fragment the linter checks that the fragment substring exists in the target file

Rule R5 [active $lint_validators]
  Given a lint run over a spec with graduation-blocking anchors (Design or Plan) declared in Targets or References
  Then the linter validates file existence for these anchors regardless of spec status
    MUST existence_always: the Design or Plan anchor file must exist on disk; missing design or plan docs are errors not warnings even on new specs
    MUST no_fragment_validation: the linter does not validate heading fragments within -design.md or -plan.md files; fragments are navigational hints for humans
    MUST design_phase_signal:
      | a Design or Plan anchor declared in Targets or References, or a spec-level design: or plan: header, marks the design phase; the linker accepts it on a new spec rather than
      | demanding code, while lint-per-file-chips independently forbids any anchor on a new rule status chip
    MUST active_rule_error:
      | an active rule with a Design or Plan anchor emits a DesignAnchorOnActiveRule error; the rule must graduate its anchor to a non-blocking kind before reaching active status

Rule R6 [active $graduate]
  Given a call to graduate() for a spec rules
  When any rule anchor returns true from blocks_graduation() (AnchorKind::Design or AnchorKind::Plan)
  Then graduate() rejects the graduation
    MUST pattern_match: graduate() matches on anchor_kind via blocks_graduation(); Design and Plan variants trigger rejection without inspecting file paths
    MUST error_variant: GraduateError gains a DesignDocAnchors variant listing the rule IDs and anchor symbols that carry graduation-blocking anchors
    MUST block_before_flip: the blocks_graduation() check runs before any status flip; no partial graduation occurs

Rule R7 [active $lint_validators $schema]
  Given a spec with a design: extension header
  Then the header value is a relative file path under {docs_dir} ending in -design.md and the file must exist
    MUST path_under_docs_dir: the design: value must resolve to a path under the configured docs_dir
    MUST suffix_design_md: the design: value must end in -design.md
    MUST existence_error: if the file does not exist the linter emits an error
    MUST single_cardinality: at most one design: header per spec

Rule R8 [active $lint_validators $schema]
  Given a spec with a plan: extension header
  Then the header value is a relative file path under {docs_dir} ending in -plan.md and the file must exist
    MUST path_under_docs_dir: the plan: value must resolve to a path under the configured docs_dir
    MUST suffix_plan_md: the plan: value must end in -plan.md
    MUST existence_error: if the file does not exist the linter emits an error
    MUST single_cardinality: at most one plan: header per spec

Rule R9 [active $lint_validators]
  Given a spec with active status that carries a design: or plan: header
  Then the linter emits a warning indicating the design link is stale
    MUST stale_warning: severity is warning not error; the design doc may have been intentionally preserved as an ADR
    MUST actionable_hint: the finding message suggests archiving the doc or removing the header

Rule R10 [active $parser]
  Given a .march edge declaration during the design phase
  When the edge has no @file= proof because the code does not exist yet
  Then the edge uses a note: proof referencing the design document
    MUST note_proof_valid: note: proofs are accepted without file existence checks providing the design-phase escape for edges
    MUST graduation_to_file: when code is implemented the edge proof transitions from note: to @file= pointing to real code; this is existing behavior requiring no new mechanism
