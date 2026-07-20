#![forbid(unsafe_code)]
use clap::{Parser, Subcommand, ValueEnum};
use std::io::{self, BufRead, Write};

mod ci;
mod ci_perf;
mod cite;
mod context;
pub(crate) mod convert;
mod doctor;
mod doctor_checks;
mod explain;
mod facet_select;
mod fs_write;
mod hook;
mod init;
mod inspect;
mod internal;
mod lint;
mod outcome;
mod query;
mod read_transport;
mod safe_text;
mod spec;
mod spec_patch;
mod text_row;

pub use ci::run_ci;
pub use cite::{run_cite_ack, run_cite_list};
pub use doctor::run_doctor;
pub use explain::run_explain;
pub use outcome::CliOutcome;
pub use read_transport::{InProcessExec, StatelessExec};

pub use hook::{run_hook_block_mspec, HookOp};
pub use init::run_init_claude;
pub use inspect::{
    run_describe_attached, run_describe_component, run_describe_constitution, run_describe_domain,
    run_describe_governance, run_describe_governance_for, run_inspect_pending, run_inspect_scope,
    run_inspect_status,
};
pub use lint::{
    run_lint_check, run_lint_check_fmt, run_lint_ci, run_lint_ci_with_opts, run_lint_debug,
    run_lint_fmt, run_lint_fmt_with_root,
};
pub use query::SymbolKind;
pub use query::{
    run_describe_cited_by_ref, run_describe_cites_ref, run_graph_traverse, run_list_cites,
    run_list_component_types, run_list_components, run_list_connections, run_list_constitutions,
    run_list_deps, run_list_domains, run_list_edge_types, run_list_extends, run_list_patterns,
    run_query_cited_by, run_query_defines, run_query_inbound, run_query_invariants, run_query_refs,
    run_query_rules, run_query_specs, run_query_stats, run_query_symbols, run_query_targets,
};
pub use spec::{
    run_mask_patch, run_patch, run_patch_with_exec, run_spec_create, run_spec_delete,
    run_spec_init, run_spec_init_with_exec, run_spec_patch, run_spec_patch_with_exec,
    run_spec_read, run_spec_read_rule, run_spec_read_rule_with_exec, run_spec_write,
};
pub use spec_patch::{parse_stdin_boundary_entry, parse_stdin_rule, Patch, PatchError};

/// R3: closed-set filter for `--status` on list subcommands and `spec create`.
/// One variant per non-`Unset` `Lifecycle` so the conversion in
/// `to_lifecycle` stays total. `Queued` was added when context-render
/// graduated the queued lifecycle through the rendered AGENTS.md
/// overflow hint surface (`mast list specs --status queued
/// --file-prefix <dir>/`) -- without it, the hint would direct users
/// to a clap-rejected command.
#[derive(Clone, Debug, ValueEnum)]
pub enum StatusFilter {
    Draft,
    Pending,
    Queued,
    Active,
    Amended,
    Retired,
}

crate::str_enum! {
    impl StatusFilter {
        Draft => "draft",
        Pending => "pending",
        Queued => "queued",
        Active => "active",
        Amended => "amended",
        Retired => "retired",
    }
    strict(());
}

crate::project_enum! {
    StatusFilter => mast_lang_ast::Lifecycle {
        Draft => Draft,
        Pending => Pending,
        Queued => Queued,
        Active => Active,
        Amended => Amended,
        Retired => Retired,
    }
}

/// R11/R18: which graph to walk; `--edge deps|extends|cites|connects` is required on `mast graph`.
///
/// `Connects` (lang-march R14 `graph_edge_value` + R21
/// `graph_connects_walks_edges`) is the L6 connection-edge traversal: the root
/// is a dotted `<domain>.<component>` identifier, and the output is a sorted
/// list of component IDs reachable along `EdgeKind::L6(L6EdgeKind::Connects)`.
/// The output ID kind is component IDs (not spec IDs) per cli-api-contract R10
/// `graph_returns_ids`.
#[derive(Clone, Debug, ValueEnum)]
pub enum EdgeKind {
    Deps,
    Extends,
    Cites,
    Connects,
    Composes,
}

/// R11: traversal direction for `mast graph`.
#[derive(Clone, Debug, ValueEnum)]
pub enum Direction {
    /// Walk edges pointing at the root (importers / ancestors).
    In,
    /// Walk edges pointing away from the root (importees / descendants); default.
    Out,
}

/// Accepted values for --color; implements R2 color_auto constraint.
#[derive(Clone, Debug, ValueEnum)]
pub enum ColorChoice {
    Auto,
    Always,
    Never,
}

impl ColorChoice {
    /// Resolves the effective color choice given whether NO_COLOR is active.
    pub fn resolve_with_env(&self, no_color: bool) -> ColorChoice {
        match self {
            ColorChoice::Auto if no_color => ColorChoice::Never,
            other => other.clone(),
        }
    }

    /// Resolves the effective color choice by reading the NO_COLOR env var.
    pub fn resolve(&self) -> ColorChoice {
        let no_color = std::env::var("NO_COLOR").is_ok_and(|v| !v.is_empty());
        self.resolve_with_env(no_color)
    }
}

/// Value parser for rule-ID arguments (`spec patch rule update|remove|set-status`).
///
/// Accepts both the bare numeric id (`3`) and the prefixed spelling that spec
/// text itself uses (`R3` / `r3`), so an agent that copies `R1` out of a rule
/// header is not bounced with a raw integer-parse error. A value that still
/// fails to parse gets a teaching diagnostic instead of
/// `invalid digit found in string`.
fn parse_rule_id(s: &str) -> Result<u32, String> {
    let digits = s.strip_prefix(['R', 'r']).unwrap_or(s);
    digits.parse::<u32>().map_err(|_| {
        format!(
            "expected a rule ID like 1 or R1 (the number from the `Rule R<n>` header), got {s:?}"
        )
    })
}

/// R4: value parser that rejects empty strings at parse time.
/// Ensures `--search=` errors before the dispatcher runs, never silently matches all.
fn non_empty_string(s: &str) -> Result<String, String> {
    if s.is_empty() {
        Err("value must not be empty".to_string())
    } else {
        Ok(s.to_string())
    }
}

/// R2: five global flags declared exactly once on the top-level Cli.
/// No subcommand redeclares --root, --quiet, --verbose, --strict, or --color.
#[derive(Parser)]
#[command(
    name = "mast",
    about = "Standalone CLI for the mast spec linter",
    version
)]
pub struct Cli {
    #[arg(
        long,
        short = 'C',
        global = true,
        default_value = ".",
        env = "MAST_ROOT"
    )]
    pub root: String,
    #[arg(long, global = true)]
    pub quiet: bool,
    #[arg(long, global = true)]
    pub verbose: bool,
    #[arg(long, global = true)]
    pub strict: bool,
    #[arg(long, global = true, value_enum, default_value = "auto")]
    pub color: ColorChoice,
    #[command(subcommand)]
    pub command: Commands,
}

/// R1: the visible verb set; `internal` is parsed but hidden from --help.
/// NOTE: `explain` extends the ten-verb closed set of cli-api-contract R1 —
/// a spec amendment adding it to the enumerated verb list is required and
/// tracked with the change that introduced this variant.
#[derive(Subcommand)]
pub enum Commands {
    Lint(LintArgs),
    Spec(SpecArgs),
    List(ListArgs),
    #[command(after_help = GRAPH_AFTER_HELP)]
    Graph(GraphArgs),
    Describe(DescribeArgs),
    Agent(AgentArgs),
    /// Manage rule-to-rule citations and the mast.lock lockfile
    Cite(CiteArgs),
    /// Bridge between AGENTS.md and .mspec (import, onboard, render)
    Context(ContextArgs),
    /// Run the unified CI gate (fmt, clippy, test, machete, keep-sorted, specs, perf).
    ///
    /// Example:
    ///   mast ci          # run every gate over the corpus
    Ci(CiArgs),
    /// Diagnose onboarding state: report the current phase and the next command.
    ///
    /// Example:
    ///   mast doctor      # prints the current phase + the single next command
    Doctor(DoctorArgs),
    /// Explain a lint finding code or a language topic (bare: list all entries).
    ///
    /// Examples:
    ///   mast explain                          # list every finding code + topic
    ///   mast explain unresolved-reference     # one code's full teaching entry
    ///   mast explain pipe-blocks              # curated topic reference
    Explain(ExplainArgs),
    #[command(hide = true)]
    Internal(InternalArgs),
}

// ─── ci ───────────────────────────────────────────────────────────────────────

///   mast ci <gate>           # run one gate (e.g. `mast ci specs`)
#[derive(Parser)]
pub struct CiArgs {
    /// One of fmt, clippy, test, machete, keep-sorted, specs, perf, all (default: all)
    pub gate: Option<String>,
    /// Test phase to run when `gate` is `test`: build | unit | integration | doc.
    /// Ignored for every other gate. Omit to run the full test suite as a
    /// single `cargo test --workspace` invocation.
    #[arg(long, value_parser = ["build", "unit", "integration", "doc"])]
    pub phase: Option<String>,
}

// ─── doctor ─────────────────────────────────────────────────────────────────

/// `mast doctor` -- diagnose onboarding phase and report the next step.
/// Daemon-free and always exits 0 on a successful diagnosis (doctor spec).
///
/// Example:
///   mast doctor
///   mast doctor --format json
#[derive(Parser)]
pub struct DoctorArgs {
    /// Output format. `text` (default) prints human guidance; `json` emits a
    /// machine-readable report.
    #[arg(long, value_parser = ["text", "json"], default_value = "text")]
    pub format: String,
    /// Apply the safe next step automatically (today: run `spec init` at P0).
    /// Read-only without it.
    #[arg(long)]
    pub fix: bool,
    /// Print the full onboarding phase ladder (P0..P7) — each phase's entry
    /// criteria and typical next command — without probing the repo.
    #[arg(long)]
    pub list_phases: bool,
}

// ─── explain ──────────────────────────────────────────────────────────────────

/// Epilog for `mast explain --help`: worked examples and where the entry
/// names come from (the bracketed code in lint output; the topic list).
const EXPLAIN_AFTER_HELP: &str = "\
ENTRIES: a finding code is the bracketed word in lint output (e.g.
`error[unresolved-reference]` -> `mast explain unresolved-reference`); topics
are the curated names printed by the bare listing (pipe-blocks, placeholders,
cites, graduation, statuses, file-kinds).

Examples:
  mast explain                                   # list every code + topic
  mast explain unresolved-reference              # one finding code, full entry
  mast explain graduation                        # curated topic reference
  mast explain cite-stale-pin --format json      # machine-readable entry";

/// `mast explain [entry]` -- binary-embedded teaching reference for lint
/// finding codes and language topics.
#[derive(Parser)]
#[command(after_help = EXPLAIN_AFTER_HELP)]
pub struct ExplainArgs {
    /// Finding code (e.g. `unresolved-reference`) or topic (e.g.
    /// `pipe-blocks`); omit to list every explainable entry
    pub entry: Option<String>,
    /// Output format: text (default) or json
    #[arg(long, value_enum, default_value_t = OutputFormat::Text)]
    pub format: OutputFormat,
}

// ─── context ──────────────────────────────────────────────────────────────────

#[derive(Parser)]
pub struct ContextArgs {
    #[command(subcommand)]
    pub subcommand: ContextCommand,
}

#[derive(Subcommand)]
pub enum ContextCommand {
    /// Import AGENTS.md files into draft .mspec files (deterministic, offline).
    ///
    /// Example (classify drift only, never writes):
    ///   mast context import --check .
    Import {
        /// Positional path (file or directory); defaults to "."
        path: Option<String>,
        /// Drift-detection mode: classify only, never write
        #[arg(long)]
        check: bool,
    },
    /// Insert the mast-managed sentinel zone into AGENTS.md files (idempotent).
    ///
    /// Example (classify drift only, never writes):
    ///   mast context onboard --check .
    Onboard {
        /// Positional path (file or directory); defaults to "."
        path: Option<String>,
        /// Drift-detection mode: classify only, never write
        #[arg(long)]
        check: bool,
    },
    /// Populate mast-managed AGENTS.md zones with a deterministic TOC + footer from the corpus.
    ///
    /// Example (classify drift only, never writes):
    ///   mast context render --check .
    Render {
        /// Positional path (file or directory); defaults to "."
        path: Option<String>,
        /// Drift-detection mode: classify only, never write
        #[arg(long)]
        check: bool,
    },
}

// ─── lint ─────────────────────────────────────────────────────────────────────

#[derive(Parser)]
pub struct LintArgs {
    #[command(subcommand)]
    pub subcommand: LintCommand,
}

/// Shared epilog for `lint check` / `lint ci`: findings carry a bracketed
/// code, and `mast explain <code>` renders its full teaching entry. The
/// pointer lives in the cli-owned help text; lint's finding rendering
/// itself is untouched.
const LINT_FINDINGS_AFTER_HELP: &str = "\
Findings print as severity[code] (e.g. `error[unresolved-reference]`). Run
`mast explain <code>` for the full teaching entry (meaning, example, remedy),
or bare `mast explain` to list every code and topic.";

#[derive(Subcommand)]
pub enum LintCommand {
    /// Run per-file lint rules and the cross-spec linker.
    ///
    /// Example:
    ///   mast lint check .
    ///   mast lint check --format json .
    #[command(after_help = LINT_FINDINGS_AFTER_HELP)]
    Check {
        paths: Vec<String>,
        /// Output format: `text` (default, human-readable) or `json` (structured
        /// findings with stable codes, suitable for programmatic consumers).
        #[arg(long, value_enum, default_value = "text")]
        format: OutputFormat,
    },
    /// Format spec files canonically.
    ///
    /// Bare `mast lint fmt .` prints the formatted content to stdout and
    /// modifies nothing; only `--write` rewrites files in place. `--check`
    /// exits non-zero on drift (read-only), `--diff` previews the changes,
    /// `--wrap` folds over-budget one-liners into continuation form during
    /// migration.
    ///
    /// Examples:
    ///   mast lint fmt --check .    # CI-safe drift check (read-only)
    ///   mast lint fmt --write .    # reformat files in place
    Fmt {
        paths: Vec<String>,
        /// Reformat files in place
        #[arg(long, conflicts_with_all = ["check", "diff", "stdout"])]
        write: bool,
        /// Check formatting; exit non-zero if any file would change
        #[arg(long, conflicts_with_all = ["write", "diff", "stdout"])]
        check: bool,
        /// Show a diff of what would change without modifying files
        #[arg(long, conflicts_with_all = ["write", "check", "stdout"])]
        diff: bool,
        /// Print formatted content to stdout without modifying files
        #[arg(long, conflicts_with_all = ["write", "check", "diff"])]
        stdout: bool,
        /// Also fold over-budget one-line prose into multi-line continuation
        /// form (migration). Without it, fmt only reflows already multi-line
        /// prose and leaves over-budget one-liners for the linter to flag.
        #[arg(long)]
        wrap: bool,
    },
    /// Format-check and lint all specs under a root (CI mode).
    ///
    /// Runs the format-check and the cross-spec linker together; the canonical
    /// gate for CI (including the cite verify-phase). `--allow-empty` lets a
    /// zero-spec discovery pass; without it, finding no specs fails.
    ///
    /// Example:
    ///   mast lint ci .
    #[command(after_help = LINT_FINDINGS_AFTER_HELP)]
    Ci {
        /// Optional root directory override (positional); falls back to global --root
        root: Option<String>,
        /// Permit a discovery of zero spec files to pass. Without this flag,
        /// finding no specs fails the gate so a mangled path or an emptied
        /// specs_dir cannot pass vacuously.
        #[arg(long = "allow-empty", default_value_t = false)]
        allow_empty: bool,
    },
}

// ─── spec ─────────────────────────────────────────────────────────────────────

/// Closed-set lifecycle values accepted by `mast spec patch <id> rule set-status`.
///
/// Rule status chips are more restricted than spec-level statuses: only the
/// four chip values `pending`, `active`, `amended`, `retired` are valid for
/// a rule chip. `draft` and `queued` are valid SPEC statuses but are NOT valid
/// rule chip values (the linter emits "invalid rule status" for them). This
/// separate enum at the clap level rejects those values before any dispatch
/// fires, making the CLI consistent with the linter's own chip-valid-set.
#[derive(Clone, Debug, ValueEnum)]
pub enum RuleStatusFilter {
    Pending,
    Active,
    Amended,
    Retired,
}

crate::str_enum! {
    impl RuleStatusFilter {
        Pending => "pending",
        Active => "active",
        Amended => "amended",
        Retired => "retired",
    }
    strict(());
}

crate::project_enum! {
    RuleStatusFilter => mast_lang_ast::Lifecycle {
        Pending => Pending,
        Active => Active,
        Amended => Amended,
        Retired => Retired,
    }
}

/// R3 `enumerated_flags` / cli-api-contract R16 `scaffold_subcommand`:
/// closed-set file kind for `mast spec create --kind`. Default is `mspec`
/// per R14 `spec_create_kind_flag`. Determines the file extension and
/// template emitted by `run_spec_create`.
#[derive(Clone, Debug, ValueEnum)]
pub enum SpecCreateKind {
    /// Scaffold a .mspec file (default)
    Mspec,
    /// Scaffold a .march L6 architecture file
    March,
    /// Scaffold a .mtypes L5 edge-type vocabulary file
    Mtypes,
}

/// Epilog for `mast spec --help`: the three file kinds, the binary-only
/// discovery flow, and the always-validate write model.
const SPEC_GROUP_AFTER_HELP: &str = "\
Three file kinds (the corpus is one flat specs/ dir; filename = spec ID):
  .mspec   feature/behavior spec -- rules, targets, invariants (default kind)
  .march   L6 architecture -- domains and components (`spec create --kind march`)
  .mtypes  L5 vocabulary -- edge types and component types (`--kind mtypes`)

Discovery flow (binary-only, no source access needed):
  Find specs:                      mast list specs           (also rules|domains|edge-types)
  Scaffold a valid skeleton:       mast spec create <id> --kind mspec|march|mtypes
  Learn body grammar from a peer:  mast spec read <id> --no-inbound   (bytes round-trip to `write`)
  Write a full body from stdin:    mast spec write <id> < body        (see `write --help`)
  Surgical edits (no re-stage):    mast spec patch <id> rule|boundary|header|mask ...
  Delete (gated):                  mast spec delete <id> --confirm

Validation model: every write parses, lints, and formats before bytes land on
disk -- a failure writes nothing and reports `line N col M`. `read` renders a
normalized view; `--lint` on write adds cross-spec link checks (rolled back on
link errors). Run any command from elsewhere with `--root <dir>`.";

/// Epilog for `mast spec write --help`: a minimal valid body, preamble
/// order, and the two-gate validation/barrier model.
const WRITE_AFTER_HELP: &str = "\
Minimal valid .mspec body (preamble blocks are ORDER-SENSITIVE):

  spec: my-feature
  title: One-line responsibility
  status: active
  version: 1

  Targets
    $impl @file=src/feature.rs#entry       (@file= path is repo-root-relative)

  Rule R1.entry [active $impl]             (active/amended rules need >=1 chip anchor)
    Given a precondition holds
    When an optional guard holds
    Then an observable obligation holds
      MUST code: the response code is 200   (MUST/SHOULD/MAY; avoid weasel words)

Preamble order: References, Targets, Depends on, Exports, Define, Boundary,
Tiers -- then the rules section (`Rule R<n>` blocks and `Invariant I<n>.name`
entries; there is no preamble `Invariants` block). `Depends on` is a block
(indented `<id> >= <n>`), not an inline header. Pending rules take NO chip
anchor; active/amended need one.

Cites (optional; one line directly under a `Rule R<n>` header, before `Given`):
  Rule R2.follow-up [pending]
    Cites my-feature.R1, other-spec.I1.no-dup-writes
Each comma-separated entry is `<spec>.R<n>` (a rule) or `<spec>.I<n>.<name>`
(an invariant); a bare `<spec>.I<n>` is rejected. Land the line with a plain
`spec write`, then `mast cite ack` pins it in mast.lock (`mast explain cites`).
Tip: `mast spec read <peer> --no-inbound` prints a body in exactly this format.
Non-mspec kinds: scaffold first with `mast spec create <id> --kind march|mtypes`;
`spec write` then infers the kind from the existing file (a brand-new id always
parses as .mspec).

.march shape: a component is `<kind> <Name>` + attrs; every edge needs a label
and a proof. A cross-domain edge imports the foreign component, then uses its
BARE name (dotted `domain.Comp` is rejected); `uses` goes after the headers,
before the component decls:
  uses { component:Catalog } from inventory-domain
  service OrderService
    port: http
  Edges
    edge e1: OrderService -[Reads]-> Catalog @file=src/orders.rs#lookup

Validation barriers (two gates, only the first is mandatory):
  1. PER-FILE lint runs on EVERY write. Any error -- bad syntax, weasel word,
     missing chip anchor, non-ASCII -- blocks the write (exit 2). Nothing lands.
       e.g. spec write: error: weasel word \"should\" in constraint \"code\"
  2. CROSS-SPEC + structural link checks (missing `Depends on` target, unknown
     `extends`, broken {foreign.ref}, bad expose/edge endpoint, self-connection,
     cross-domain endpoint, @file= path-missing) run ONLY with --lint. A PLAIN
     write is PER-FILE only and LANDS even with these errors -- they are a
     property of the corpus, not the file; run `mast lint check .` to see them.
     --lint runs them post-write and ROLLS BACK on any link error (exit 2),
     printing each blocking finding before the rollback notice:
       spec write: error: my-spec: unresolved reference {other.term}
       spec write: error: cross-spec link errors after write; rolled back
  --strict additionally escalates post-write linker WARNINGS to a rollback
  (exit 2). Informational findings (target-conflict, ref/target-overlap) never
  block either gate.";

/// Epilog for `mast spec patch --help`: the closed op set, kind
/// restrictions, --confirm gating, and per-kind addressing.
const PATCH_AFTER_HELP: &str = "\
Typed patch ops -- a closed sum over the AST construct being mutated:
  rule add|update|remove|set-status   .mspec ONLY (rule blocks via stdin)
  boundary add|remove                 .mspec ONLY (Boundary in:/out: entries)
  header set|remove                   ALL kinds (.mspec, .march, .mtypes)
  mask                                escape hatch -- kind-dispatched JSON
                                      patch for .march / .mtypes

rule/boundary on a .march or .mtypes file are rejected at dispatch; use
`header` for those kinds, or `mask` for structural edits beyond headers.
Destructive ops (rule remove, boundary remove, header remove) require
--confirm or fail with exit 1 before any write.
Addressing differs per kind: rules by rule ID (`3` or `R3`), boundary
entries by (--direction, 0-based index), headers by key.";

/// Epilog for `mast spec patch <id> mask --help`: the JSON merge-patch
/// model, tri-state scalars, keyed-leaf quadrants, and CAS.
const MASK_AFTER_HELP: &str = "\
MASK MODEL -- a JSON merge-patch read from stdin, kind-dispatched from the corpus:
  PatchInput (.mspec) | MarchPatchInput (.march) | MtypesPatchInput (.mtypes).
Merge order is fixed: scalars -> collections -> boundaries -> compliance.

Tri-state scalar fields:
  omitted, or {\"set\":null,\"clear\":false}  = Unchanged (NOT patched)
  {\"set\":\"v\"}                            = set to v  (version is Int: {\"version\":{\"set\":2}})
  {\"clear\":true}                          = clear
  {\"clear\":true,\"set\":\"v\"}              = gate/clear-and-set (rejected)
  Scalars are KIND-SCOPED: title/status/version exist ONLY on the .mspec
  PatchInput -- .march/.mtypes reject them (unknown field); change a .march/
  .mtypes core header via a `spec read --no-inbound | edit | spec write` round-trip.
  Required (.mspec title/status/version): clear is gate/clear-required, an empty/
  whitespace set is gate/empty-required. Optional headers (design/plan, any kind):
  clear removes; a set value must end in `-design.md` / `-plan.md`.

Keyed-leaf collections default to [] = no-op:
  .mspec: rules / invariants / defines    .march: components / edges
  .mtypes: edgeTypes / componentTypes      (+ headers on every kind)
  Each entry, keyed by id/name, resolves by quadrant:
    delete:true                  = tombstone (remove)
    <kind>Text present           = parse + upsert
    (rules only) status, no text = set-status on the EXISTING rule
    neither text nor delete      = gate/entry-key-only fault
    text AND delete:true         = gate/entry-key-only/DeleteWithBody fault

All-default mask = EmptyMask / gate/empty-mask (\"mask is empty -- supply at least one field
  to patch\"), exit 1.

Preview & CAS:
  --dry-run                 print the post-patch body + baseFingerprint, no write
  --base-fingerprint <HEX>  gate the write; HEX from `spec read <id> --format
                            json`. Stale value => baseline mismatch, exit 1.
                            Absent = last-writer-wins.
";

/// Epilog for `mast list --help`: shared flags, format support, and the
/// facet map across the L7 / L6 / governance surfaces.
const LIST_GROUP_AFTER_HELP: &str = "\
EVERY list subcommand accepts:
  --count            print just the integer tally instead of rows (cheap pipeline gate)
  --root <DIR>       run against a corpus other than the cwd (global flag)

Output is tab-separated text by default. Only `connections`, `patterns`, and
`constitutions` accept `--format json`; the other facets are text-only.

Facet map -- L7 specs:   specs rules refs targets defines invariants symbols
                         deps extends cites pending scope
             L6 arch:    components connections domains edge-types component-types
                         patterns
             governance: constitutions

Selector flags marked mutually exclusive in a subcommand's --help must be passed
one at a time (e.g. `rules --spec` XOR `--status`; `defines --spec|--name|--search`).

LIMITATION — rule body text is not indexed: `list rules` exposes only IDs, status,
and constraint counts. The `--search` flag on `list specs` matches spec ID and title
only. Until full-text search over rule bodies lands, use `rg <query> specs/` (or
the specs directory root) as a fallback. Note: a zero-hit result from that grep
proves a wording mismatch, not absence — the concept may exist under a different
term. Use `mast list specs --search <term>` to orient first.";

/// Epilog for `mast describe --help`: worked examples and where the IDs
/// come from (list/graph), plus the structured-projection contract.
const DESCRIBE_GROUP_AFTER_HELP: &str = "\
EXAMPLES:
  mast describe stats                                        corpus-wide counts
  mast describe inbound cites                                inbound edges for a spec
  mast describe cited-by release-conventions R1              who cites this rule
  mast describe cites ci-gates R4                            what this rule cites
  mast describe component cli.Describe                       one L6 component (dotted id)
  mast describe domain cli                                   one L6 domain
  mast describe attached cli-api-contract                    a spec's L6 attachment set
  mast describe governance-for cli/src/lib.rs               which domain governs a path
  mast describe constitution mast-governance --format json   tiers + compliance table

`describe` returns STRUCTURED projections (one record); use `mast list <noun>` for
breadth and `mast graph <id> --edge ...` to walk edges. IDs come from those:
`list domains` (domain ids), `list components` (dotted <domain>.<component> ids),
`list specs` (spec ids). The gov-* subcommands (governance, governance-for,
constitution) read the L6 Compliance blocks in .march files. Subcommands with a
format flag accept `--format json` for machine-readable output.";

/// Epilog for `mast graph --help`: the four edge kinds, direction
/// semantics, and worked traversal examples.
const GRAPH_AFTER_HELP: &str = "\
EDGE KINDS:
  deps      spec-level `Depends on` graph; root and walk are spec IDs.
  extends   spec inheritance (parent spec) graph.
  cites     rule-to-rule citation graph (content-pinned via mast.lock).
  connects  L6 component-connection graph; root is a dotted <domain>.<component>
            and the walk yields component IDs.

DIRECTION: --direction out walks importees/descendants (default); in walks importers/ancestors.

Examples:
  mast graph cli-api-contract --edge deps --direction out     # what this spec depends on
  mast graph cites --edge deps --direction in                 # who depends on `cites`
  mast graph agent-experience.PreToolUseHook --edge connects   # downstream components";

#[derive(Parser)]
#[command(after_help = SPEC_GROUP_AFTER_HELP)]
pub struct SpecArgs {
    #[command(subcommand)]
    pub subcommand: SpecCommand,
}

#[derive(Subcommand)]
pub enum SpecCommand {
    /// Initialize a mast project root (creates mast.toml + the configured specs directory, idempotent)
    ///
    /// Run once at the repo root before any other spec command. Creates
    /// mast.toml, the specs dir, a placeholder .mastignore, and a seeded
    /// specs/vocabulary.mtypes (starter EdgeTypes + ComponentTypes vocabulary
    /// with a default-edge-type header). Idempotent -- a second run prints
    /// `already initialized` and exits 0.
    ///
    /// Example:
    ///   mast spec init
    Init,
    /// Scaffold a new spec file (synthesize-from-arguments provenance).
    ///
    /// Scaffolds are header-only; populate the body with `spec write`. Leave
    /// --status at the default (draft) and graduate later -- creating an empty
    /// scaffold `--status active` fails lint (exit 2), since active rules need
    /// anchors. `--kind` picks the file: mspec (default), march (L6 domain),
    /// or mtypes (L5 edge/component vocabulary). Note: `queued` is a
    /// spec-level status; rule chips use pending/active/amended/retired.
    ///
    /// Examples:
    ///   mast spec create orders --title "Order lifecycle" --status draft
    ///   mast spec create commerce --kind march --title "Commerce domain"
    ///   mast spec create payments --title "Payments" --status pending   # graduate to active after write
    Create {
        spec_id: String,
        #[arg(long, value_parser = non_empty_string)]
        title: Option<String>,
        #[arg(long, value_enum)]
        status: Option<StatusFilter>,
        /// File kind to scaffold (default: mspec)
        #[arg(long, value_enum, default_value_t = SpecCreateKind::Mspec)]
        kind: SpecCreateKind,
    },
    /// Read and display a spec with optional augmentation
    ///
    /// Default output appends an `--- Inbound ---` section (who depends on / cites
    /// / shares targets with this spec). `--no-inbound` prints the bare normalized
    /// body, which round-trips: its bytes are exactly what `spec write` accepts.
    /// Also renders .march and .mtypes files. `--format json` adds the content
    /// fingerprint for compare-and-swap writes (see `write --base-fingerprint`).
    ///
    /// Examples:
    ///   mast spec read orders
    ///   mast spec read orders --no-inbound        # bare body; feed back to `spec write`
    ///   mast spec read orders --with-rules         # expand rule bodies
    ///   mast spec read orders --format json        # {content, fingerprint}
    Read {
        spec_id: String,
        #[arg(long)]
        no_inbound: bool,
        #[arg(long)]
        with_stats: bool,
        #[arg(long, value_parser = non_empty_string)]
        with_cited_by: Option<String>,
        #[arg(long)]
        with_rules: bool,
        #[arg(long)]
        with_blocked_by: bool,
        /// Output format: text (default) or json (content + fingerprint)
        #[arg(long, value_enum, default_value_t = OutputFormat::Text)]
        format: OutputFormat,
    },
    /// Write a spec from stdin through parse-lint-format pipeline (receive-bytes provenance)
    ///
    /// Reads the full body from stdin (use a heredoc), then parses, lints, and
    /// formats before bytes land on disk; a parse/lint failure writes nothing.
    /// `--lint` adds cross-spec link checks and rolls the write back on link
    /// errors. `--base-fingerprint` is compare-and-swap (obtain via
    /// `read --format json`); a stale value is rejected without writing.
    ///
    /// Example:
    ///   mast spec write orders <<'EOF'
    ///   spec: orders
    ///   title: Order lifecycle
    ///   status: active
    ///   version: 1
    ///
    ///   Targets
    ///     $place @file=src/orders.rs#place_order
    ///
    ///   Rule R1.place [active $place]
    ///     Given a customer has a populated cart
    ///     Then an order is created
    ///       MUST code: the response code is 201
    ///   EOF
    #[command(after_help = WRITE_AFTER_HELP)]
    Write {
        spec_id: String,
        #[arg(long)]
        lint: bool,
        /// Compare-and-swap: reject the write if the on-disk fingerprint differs from this value.
        /// Obtain the fingerprint from `mast spec read <id> --format json`.  Absent means last-writer-wins.
        #[arg(long, value_name = "HEX")]
        base_fingerprint: Option<String>,
    },
    /// Apply a typed patch to a spec without replacing its full content (apply-typed-patch provenance)
    Patch(PatchArgs),
    /// Delete a spec file
    ///
    /// Destructive and gated: without `--confirm` it refuses and exits 1
    /// (`--confirm is required`). Deletes the .mspec/.march/.mtypes file from
    /// the specs dir; inbound references from other specs are NOT rewritten,
    /// so check `mast describe inbound <id>` first.
    ///
    /// Example:
    ///   mast spec delete payments --confirm
    Delete {
        spec_id: String,
        #[arg(long)]
        confirm: bool,
    },
}

/// Arguments for `mast spec patch <spec_id> <kind>`.
#[derive(Parser)]
#[command(after_help = PATCH_AFTER_HELP)]
pub struct PatchArgs {
    pub spec_id: String,
    #[command(subcommand)]
    pub kind: PatchKind,
}

/// Per-edit-kind subtree for `mast spec patch`. Second-level grouping is
/// by the AST construct being mutated (rule, boundary, ...). Each group
/// defines its own addressing scheme (per `spec-access` R10
/// `addressing_per_kind`) because the natural-key shape differs across
/// kinds — rules have `RuleId`, boundary entries have only positional
/// `(direction, index)`.
#[derive(Subcommand)]
pub enum PatchKind {
    /// Rule-level CRUD (add, update, remove, set-status)
    Rule(RulePatchArgs),
    /// Boundary entry CRUD (add, remove) — there is no update op; use
    /// remove + add to replace an entry.
    Boundary(BoundaryPatchArgs),
    /// Extension header CRUD (set, remove). Authors the `design:` / `plan:`
    /// design-lifecycle headers on an existing spec.
    Header(HeaderPatchArgs),
    /// Apply a JSON merge-patch (mask) from stdin via the write path (agent-facing).
    ///
    /// Kind-dispatched from the corpus: PatchInput (.mspec) / MarchPatchInput
    /// (.march) / MtypesPatchInput (.mtypes). Omitted fields are Unchanged; an
    /// all-default mask is rejected (gate/empty-mask). See the epilog below for
    /// the full tri-state / keyed-leaf model. Examples:
    ///
    ///   # .mspec batch -- set title, upsert a rule, clear the design header in one mask
    ///   printf '%s' '{"title":{"set":"Order lifecycle v2"},"design":{"clear":true},"rules":[{"id":2,"ruleText":"Rule R2 [pending]\n  Given a cancel request arrives\n  Then the order MUST be voided\n"}]}' | mast spec patch orders mask
    ///
    ///   # .march -- add two components + an edge between them in one mask
    ///   printf '%s' '{"components":[{"id":"Gateway","componentText":"gateway Gateway\n  port: charge\n"},{"id":"Ledger","componentText":"store Ledger\n  port: record\n"}],"edges":[{"id":"e1","edgeText":"Edges\n  edge e1: Gateway -[Connects]-> Ledger note: gateway records each charge\n"}]}' | mast spec patch payments mask
    ///
    ///   # .mtypes -- declare an edge-type + a component-type in one mask
    ///   printf '%s' '{"edgeTypes":[{"name":"Connects","edgeTypeText":"EdgeTypes\n  edge-type Connects\n    semantics: synchronous request dependency\n"}],"componentTypes":[{"name":"queue","componentTypeText":"ComponentTypes\n  component-type queue\n    description: buffers messages between producers and consumers\n"}]}' | mast spec patch vocabulary mask
    ///
    /// Preview first with --dry-run (prints the post-patch body + baseFingerprint);
    /// gate the write with --base-fingerprint <HEX> from `spec read <id> --format json`.
    Mask(MaskPatchArgs),
}

/// Arguments for `mast spec patch <id> mask`.
#[derive(Parser)]
#[command(after_help = MASK_AFTER_HELP)]
pub struct MaskPatchArgs {
    /// Preview the result without writing (dry-run mode).
    /// Prints the formatted preview and the new baseFingerprint for chaining.
    #[arg(long)]
    pub dry_run: bool,
    /// Compare-and-swap guard: reject the write if the on-disk fingerprint
    /// differs from this value. Obtain from `mast spec read <id> --format json`.
    /// Absent means last-writer-wins.
    #[arg(long, value_name = "HEX")]
    pub base_fingerprint: Option<String>,
}

/// Arguments for `mast spec patch <id> rule <op>`.
#[derive(Parser)]
pub struct RulePatchArgs {
    #[command(subcommand)]
    pub op: RulePatchOp,
}

/// Rule-level patch operations. Addressing uses `RuleId` (the natural key).
#[derive(Subcommand)]
pub enum RulePatchOp {
    /// Append a new rule from stdin (bare `Rule R<n> [chip]` block).
    ///
    /// Body is the rule block ONLY (no spec header). A `[pending]` rule takes
    /// no anchor; an `[active $name]` rule needs a code-anchor chip. Example:
    ///   mast spec patch orders rule add <<'EOF'
    ///   Rule R3.refund [pending]
    ///     Given a confirmed order
    ///     Then a refund can be issued
    ///   EOF
    Add,
    /// Replace a rule by ID with the rule block read from stdin.
    ///
    /// Whole-block swap (Given/When/Then + constraints) for the addressed R<n>.
    /// Example -- add a `When` guard to R2:
    ///   mast spec patch orders rule update 2 <<'EOF'
    ///   Rule R2.cancel [pending]
    ///     Given an open order
    ///     When the cancel window is still open
    ///     Then the order can be cancelled
    ///   EOF
    Update {
        /// Rule ID to replace; both spellings work (e.g. 16 or R16)
        #[arg(value_parser = parse_rule_id)]
        rule_id: u32,
    },
    /// Remove a rule by ID. Destructive -- requires --confirm.
    ///
    /// Example:  mast spec patch orders rule remove 3 --confirm
    /// Without --confirm: `spec patch: --confirm is required` (exit 1).
    Remove {
        /// Rule ID to remove; both spellings work (e.g. 3 or R3)
        #[arg(value_parser = parse_rule_id)]
        rule_id: u32,
        /// Explicit confirmation for the destructive operation
        #[arg(long)]
        confirm: bool,
    },
    /// Update a rule's status chip in place (replaces the flat
    /// `update-rule-status` subcommand).
    ///
    /// Valid rule chip statuses: `pending`, `active`, `amended`, `retired`.
    /// `draft` and `queued` are valid SPEC statuses but are not valid rule
    /// chip values -- the linter rejects them. Clap enforces this at parse
    /// time via the restricted `RuleStatusFilter` enum.
    ///
    /// `--anchor` names a Targets/References `$name` already declared in the
    /// spec (NOT a raw code symbol). Graduating to `active`/`amended` requires
    /// at least one code anchor: a rule still bound to a `*-design.md` /
    /// `*-plan.md` anchor is rejected (`graduate to code anchor`). Graduating
    /// ANY rule to `active` on a `[pending]` spec auto-flips the spec to
    /// `active` in the same write (a pending spec cannot carry [active]
    /// rules); remaining `[pending]` rules are unchanged. The flip is printed.
    ///
    /// Example -- graduate R2 to active on the `$cancel` code target:
    ///   mast spec patch orders rule set-status 2 --status active --anchor cancel
    /// (`cancel` is a Targets `$name`, passed WITHOUT the `$`; --anchor repeats.)
    SetStatus {
        /// Rule ID; both spellings work (e.g. 2 or R2)
        #[arg(value_parser = parse_rule_id)]
        rule_id: u32,
        /// New chip status (pending | active | amended | retired)
        #[arg(long, value_enum)]
        status: RuleStatusFilter,
        /// Targets/References `$name` to bind in the chip (NOT a code symbol); may repeat
        #[arg(long, action = clap::ArgAction::Append)]
        anchor: Vec<String>,
    },
}

/// Arguments for `mast spec patch <id> boundary <op>`.
#[derive(Parser)]
pub struct BoundaryPatchArgs {
    #[command(subcommand)]
    pub op: BoundaryPatchOp,
}

/// Boundary-level patch operations. Addressing uses `(direction, index)`
/// because boundary entries have no natural identifier; addressing is per-
/// direction (the index counts only entries in the matching direction).
#[derive(Subcommand)]
pub enum BoundaryPatchOp {
    /// Append a boundary entry from stdin (a `Boundary` block with one
    /// `in:` or `out:` line).
    ///
    /// Example -- append one outbound boundary:
    ///   mast spec patch orders boundary add <<'EOF'
    ///   Boundary
    ///     out: orders emits an order-confirmed event
    ///   EOF
    Add,
    /// Remove a boundary entry by `(direction, index)`. Destructive --
    /// requires --confirm.
    ///
    /// Index is 0-based WITHIN the chosen direction. Example:
    ///   mast spec patch orders boundary remove 0 --direction out --confirm
    Remove {
        /// 0-based index of the entry within the chosen direction
        index: usize,
        /// Direction to address (`in` or `out`)
        #[arg(long, value_enum)]
        direction: BoundaryDirection,
        /// Explicit confirmation for the destructive operation
        #[arg(long)]
        confirm: bool,
    },
}

/// Arguments for `mast spec patch <id> header <op>`.
#[derive(Parser)]
pub struct HeaderPatchArgs {
    #[command(subcommand)]
    pub op: HeaderPatchOp,
}

/// Extension-header patch operations. Addressing uses the header `key` (its
/// natural identifier). Only extension keys are accepted — core header fields
/// (`lang`, `spec`, `title`, `status`, `version`, `extends`) are rejected
/// because they have dedicated authoring paths.
#[derive(Subcommand)]
pub enum HeaderPatchOp {
    /// Set (upsert) an extension header `key: value`. Replaces the existing
    /// value in place when the key is already present.
    ///
    /// Works on .mspec, .march, AND .mtypes (the only typed op that does).
    /// Core fields (lang/spec/title/status/version/extends) are rejected.
    /// Example:  mast spec patch orders header set design docs/orders-design.md
    Set {
        /// Header key (e.g. `design`, `plan`)
        key: String,
        /// Header value (e.g. `docs/feature-design.md`)
        value: String,
    },
    /// Remove an extension header by key. Idempotent if already absent.
    /// Destructive -- requires --confirm.
    ///
    /// Example:  mast spec patch orders header remove design --confirm
    /// Without --confirm: `spec patch: --confirm is required` (exit 1).
    Remove {
        /// Header key to remove (e.g. `design`, `plan`)
        key: String,
        /// Explicit confirmation for the destructive operation
        #[arg(long)]
        confirm: bool,
    },
}

/// Closed-set direction for boundary addressing. Mirrors
/// `mast_lang_ast::Direction` minus the `Unknown(String)` escape hatch —
/// the CLI surface accepts only `in` / `out`.
#[derive(Clone, Debug, ValueEnum)]
pub enum BoundaryDirection {
    In,
    Out,
}

crate::project_enum! {
    BoundaryDirection => mast_lang_ast::Direction {
        In => In,
        Out => Out,
    }
}

// ─── list ─────────────────────────────────────────────────────────────────────

#[derive(Parser)]
#[command(after_help = LIST_GROUP_AFTER_HELP)]
pub struct ListArgs {
    #[command(subcommand)]
    pub subcommand: ListCommand,
}

#[derive(Subcommand)]
pub enum ListCommand {
    /// List specs, optionally filtered.
    ///
    /// Filter by lifecycle and tally:  mast list specs --status active --count
    /// Full-text search title+id:        mast list specs --search projection
    /// Scope to a file path / prefix:    mast list specs --file specs/cites.mspec | --file-prefix specs/
    Specs {
        #[arg(long, value_enum)]
        status: Option<StatusFilter>,
        #[arg(long, value_parser = non_empty_string)]
        file: Option<String>,
        #[arg(long = "file-prefix", value_parser = non_empty_string)]
        file_prefix: Option<String>,
        #[arg(long, value_parser = non_empty_string)]
        search: Option<String>,
        #[arg(long)]
        count: bool,
    },
    /// List rules, optionally filtered.
    ///
    /// All active rules, count only:  mast list rules --status active --count
    /// One spec's rules + chips:       mast list rules --spec cites
    /// Note: --spec and --status are mutually exclusive.
    /// Note: rule body text is not indexed -- use `rg <query> specs/` to search
    /// rule bodies; a zero-hit result means a wording mismatch, not absence.
    Rules {
        #[arg(long, value_parser = non_empty_string)]
        spec: Option<String>,
        #[arg(long, value_enum)]
        status: Option<StatusFilter>,
        #[arg(long)]
        count: bool,
    },
    /// List Reference ($symbol @file=) entries.
    ///
    /// One spec's references, count only:  mast list refs --spec cites --count
    /// Substring-match the symbol/path:     mast list refs --search grammar
    Refs {
        #[arg(long, value_parser = non_empty_string)]
        spec: Option<String>,
        #[arg(long, value_parser = non_empty_string)]
        search: Option<String>,
        #[arg(long)]
        count: bool,
    },
    /// List Target ($symbol @file=) entries.
    ///
    /// One spec's targets, count only:  mast list targets --spec cites --count
    /// Substring-match the path:          mast list targets --search lib.rs
    Targets {
        #[arg(long, value_parser = non_empty_string)]
        spec: Option<String>,
        #[arg(long, value_parser = non_empty_string)]
        search: Option<String>,
        #[arg(long)]
        count: bool,
    },
    /// List Define (glossary term) entries.
    ///
    /// Search definition text, count only:  mast list defines --search hash --count
    /// Note: --spec, --name, and --search are mutually exclusive selectors.
    Defines {
        #[arg(long, value_parser = non_empty_string)]
        spec: Option<String>,
        #[arg(long, value_parser = non_empty_string)]
        name: Option<String>,
        #[arg(long, value_parser = non_empty_string)]
        search: Option<String>,
        #[arg(long)]
        count: bool,
    },
    /// List Invariant (spec-wide assertion) entries.
    ///
    /// One spec's invariants, count only:  mast list invariants --spec cites --count
    Invariants {
        #[arg(long, value_parser = non_empty_string)]
        spec: Option<String>,
        #[arg(long)]
        count: bool,
    },
    /// List $symbol declarations across References and Targets.
    ///
    /// Prefix-match, count only:  mast list symbols --prefix cite --count
    /// Restrict to one kind:       mast list symbols --kind target
    /// Note: --name, --prefix, --search are mutually exclusive; --kind is all|reference|target.
    Symbols {
        #[arg(long, value_parser = non_empty_string, conflicts_with_all = ["prefix", "search"])]
        name: Option<String>,
        #[arg(long, value_parser = non_empty_string, conflicts_with_all = ["name", "search"])]
        prefix: Option<String>,
        #[arg(long, value_parser = non_empty_string, conflicts_with_all = ["name", "prefix"])]
        search: Option<String>,
        #[arg(long, value_enum, default_value_t = SymbolKind::All)]
        kind: SymbolKind,
        #[arg(long)]
        count: bool,
    },
    /// List spec dependency (Depends on) edges.
    ///
    /// One spec's outbound deps:  mast list deps --spec cites
    /// Whole-corpus edge count:    mast list deps --count
    Deps {
        #[arg(long, value_parser = non_empty_string)]
        spec: Option<String>,
        #[arg(long)]
        count: bool,
    },
    /// List spec inheritance (extends) edges.
    ///
    /// One spec's parent chain:  mast list extends --spec context-onboard
    /// Whole-corpus edge count:   mast list extends --count
    Extends {
        #[arg(long, value_parser = non_empty_string)]
        spec: Option<String>,
        #[arg(long)]
        count: bool,
    },
    /// List rule-to-rule citation edges.
    ///
    /// Citations made by a spec/rule:  mast list cites --from ci-gates --count
    /// Citations pointing at a target:  mast list cites --to cites.R1
    /// Args accept a bare spec id or a dotted spec.Rn rule.
    Cites {
        /// Restrict to citations from this spec (e.g. spec-a) or rule (e.g. spec-a.R1)
        #[arg(long, value_parser = non_empty_string)]
        from: Option<String>,
        /// Restrict to citations pointing at this spec (e.g. spec-b) or rule (e.g. spec-b.R2)
        #[arg(long, value_parser = non_empty_string)]
        to: Option<String>,
        #[arg(long)]
        count: bool,
    },
    /// List rules carrying a [pending] status chip, as `<spec>#R<n>`.
    ///
    /// Every pending rule in the corpus:  mast list pending
    /// Restrict to named specs:            mast list pending cli-api-contract data-plane
    /// Whole-corpus pending count:         mast list pending --count
    /// For the full tabular rule view, use `mast list rules --status pending`.
    Pending {
        /// Restrict to rules in these specs; omit for every pending rule in the corpus
        spec_ids: Vec<String>,
        #[arg(long)]
        count: bool,
    },
    /// Print specs in inspector scope for a set of changed files.
    ///
    /// Specs touched by a file:  mast list scope --file cli/src/cite.rs
    /// Repeat --file per path, or stream from a diff: git diff --name-only | mast list scope --file -
    Scope {
        /// File path to include in scope; use `-` to read paths from stdin
        #[arg(long = "file", action = clap::ArgAction::Append)]
        files: Vec<String>,
        #[arg(long)]
        count: bool,
    },
    /// List L6 components, optionally filtered by domain.
    ///
    /// Components in one domain of a given kind:  mast list components --domain lang --type library
    /// Whole-corpus component count:               mast list components --count
    Components {
        /// Restrict to components in the given L6 domain (spec ID of a `.march` file)
        #[arg(long, value_parser = non_empty_string)]
        domain: Option<String>,
        /// Filter by component kind keyword
        #[arg(long, value_parser = non_empty_string)]
        r#type: Option<String>,
        #[arg(long)]
        count: bool,
    },
    /// List L6 connections (edge declarations between components).
    ///
    /// All connections as JSON:        mast list connections --format json
    /// Only edges carrying edge-debt:   mast list connections --with-debt --count
    Connections {
        /// Restrict to connections carrying >=1 edge-debt annotation, and
        /// surface the debt token(s) in each row
        #[arg(long)]
        with_debt: bool,
        /// Output format: text (default) or json
        #[arg(long, value_enum, default_value = "text")]
        format: OutputFormat,
        #[arg(long)]
        count: bool,
    },
    /// List L6 domains declared by `.march` files.
    ///
    /// Count the architecture domains:  mast list domains --count
    Domains {
        #[arg(long)]
        count: bool,
    },
    /// List L6 edge-types declared by the project's `.mtypes` file.
    ///
    /// Count the declared edge vocabulary:  mast list edge-types --count
    EdgeTypes {
        #[arg(long)]
        count: bool,
    },
    /// List L6 component-types declared by the project's `.mtypes` file.
    ///
    /// Count the declared component vocabulary:  mast list component-types --count
    ComponentTypes {
        #[arg(long)]
        count: bool,
    },
    /// List detected architecture patterns (fan-out hubs, cycles, trios...).
    ///
    /// Only one pattern kind:  mast list patterns --kind fan-out-hub
    /// Machine-readable output:  mast list patterns --format json
    Patterns {
        /// Filter by pattern kind (e.g., fan-out-hub, circular-dependency)
        #[arg(long, value_parser = non_empty_string)]
        kind: Option<String>,
        /// Output format: text (default) or json
        #[arg(long, value_enum, default_value = "text")]
        format: PatternFormat,
        #[arg(long)]
        count: bool,
    },
    /// List all constitution specs in the corpus.
    ///
    /// Count constitutions:        mast list constitutions --count
    /// Machine-readable output:     mast list constitutions --format json
    Constitutions {
        /// Output format: text (default) or json
        #[arg(long, value_enum, default_value_t = OutputFormat::Text)]
        format: OutputFormat,
        #[arg(long)]
        count: bool,
    },
}

/// Output format for patterns listing
#[derive(Clone, Debug, ValueEnum)]
pub enum PatternFormat {
    Text,
    Json,
}

/// R3 `enumerated_flags`: closed-set output format for governance
/// subcommands. Replaces the prior `String` format flag per
/// cli-api-contract R3.
#[derive(Clone, Debug, Default, ValueEnum)]
pub enum OutputFormat {
    #[default]
    Text,
    Json,
}

// ─── graph ────────────────────────────────────────────────────────────────────

/// Walk a relationship graph outward from a root spec or component ID.
/// `--edge` is required; `--direction` defaults to `out`; `--depth` is unbounded by default.
///
/// Example:
///   mast graph cli-api-contract --edge deps --direction out
///   mast graph agent-experience.PreToolUseHook --edge connects
#[derive(Parser)]
pub struct GraphArgs {
    /// Spec ID to use as the traversal root
    pub spec: String,
    /// Which graph to walk
    #[arg(long, value_enum, required = true)]
    pub edge: EdgeKind,
    /// Direction: 'out' follows outbound edges (importees / descendants); 'in' follows inbound edges (importers / ancestors)
    #[arg(long, value_enum, default_value = "out")]
    pub direction: Direction,
    /// Maximum hop depth; omit for unbounded traversal
    #[arg(long)]
    pub depth: Option<u32>,
}

// ─── describe ─────────────────────────────────────────────────────────────────

#[derive(Parser)]
#[command(after_help = DESCRIBE_GROUP_AFTER_HELP)]
pub struct DescribeArgs {
    #[command(subcommand)]
    pub subcommand: DescribeCommand,
}

#[derive(Subcommand)]
pub enum DescribeCommand {
    /// Print corpus statistics (spec/rule counts by status).
    ///
    /// Example:
    ///   mast describe stats
    Stats,
    /// Show all inbound relationships for a spec (depended-on-by, extended-by, cited-by).
    ///
    /// Example:
    ///   mast describe inbound cites
    Inbound { spec_id: String },
    /// Show rules citing a Define entry, or — when `cite_ref` is given — rules
    /// elsewhere that cite a rule (`R<n>`) or invariant (`I<n>.name`).
    ///
    /// Examples:
    ///   mast describe cited-by release-conventions R1   (rules that cite a rule)
    ///   mast describe cited-by binary_wiring            (rules that cite a Define)
    CitedBy {
        /// A Define entry name, or (with `cite_ref`) the target spec ID.
        target: String,
        /// Optional `R<n>` or `I<n>.name` reference naming a rule or invariant
        cite_ref: Option<String>,
        /// Output format: text (default) or json
        #[arg(long, value_enum, default_value_t = OutputFormat::Text)]
        format: OutputFormat,
    },
    /// Show what a rule cites — its rule (`R<n>`) and invariant (`I<n>.name`)
    /// citation targets.
    ///
    /// Example:
    ///   mast describe cites ci-gates R4   (<spec> <R<n>>; the inverse of cited-by)
    Cites {
        /// Target spec ID
        spec: String,
        /// `R<n>` reference of the citing rule
        cite_ref: String,
        /// Output format: text (default) or json
        #[arg(long, value_enum, default_value_t = OutputFormat::Text)]
        format: OutputFormat,
    },
    /// Print graduation-relevant state for specs (pending rule list, full/graduate flags).
    ///
    /// Example:
    ///   mast describe status cites web-frontend   (one or more spec IDs)
    Status { spec_ids: Vec<String> },
    /// Print the canonical spec text with [pending] chips graduated to [active].
    ///
    /// --anchor takes `R<n>=symbol` (a Target symbol without `$`), repeatable;
    /// every pending rule must be anchored or the projection fails.
    ///
    /// Examples:
    ///   mast describe graduate cites                                     (already-active: canonical text)
    ///   mast describe graduate subagent-contract --anchor R1=plugin_agent_spec_author
    Graduate {
        spec_id: String,
        #[arg(long = "anchor", action = clap::ArgAction::Append)]
        anchors: Vec<String>,
    },
    /// Show a structured projection of one L6 component.
    ///
    /// ID is dotted `<domain>.<component>`. Lists ports, exposes, and in/out connections.
    ///
    /// Example:
    ///   mast describe component cli.Describe
    Component {
        /// Dotted `<domain>.<component>` identifier
        id: String,
    },
    /// Show a structured projection of one L6 domain.
    ///
    /// ID is the `spec:` value of a .march file. Lists components, edge count, imports/importers.
    ///
    /// Example:
    ///   mast describe domain cli
    Domain {
        /// Domain spec ID (the `spec:` value of a `.march` file)
        id: String,
    },
    /// Show the L6 attachment set for a spec.
    ///
    /// Reports explicit `attached_to:` values or implicit cross-layer refs, and the source.
    ///
    /// Example:
    ///   mast describe attached cli-api-contract
    Attached {
        /// Spec ID to query (explicit attached_to: values or implicit cross-layer refs)
        spec_id: String,
    },
    /// Show a domain's governance configuration.
    ///
    /// Lists enforced constitutions, certified tier ranges, CERTIFIED/PENDING status,
    /// and the governed-spec count for the domain. Add `--format json` for machine output.
    ///
    /// Example:
    ///   mast describe governance cli
    Governance {
        /// Domain spec ID (the spec: value of a .march file)
        domain_id: String,
        /// Output format: text (default) or json
        #[arg(long, value_enum, default_value_t = OutputFormat::Text)]
        format: OutputFormat,
    },
    /// Resolve which domain governs a file path.
    ///
    /// Pass a repo-relative path, or `--all` to list every domain with its roots.
    ///
    /// Examples:
    ///   mast describe governance-for cli/src/lib.rs   (which domain owns this file)
    ///   mast describe governance-for --all            (all domains -> roots)
    GovernanceFor {
        /// File path to resolve (mutually exclusive with --all)
        path: Option<String>,
        /// Show all domains with their roots instead of resolving a single path
        #[arg(long, conflicts_with = "path")]
        all: bool,
        /// Output format: text (default) or json
        #[arg(long, value_enum, default_value_t = OutputFormat::Text)]
        format: OutputFormat,
    },
    /// Show a constitution's tier definitions and per-domain compliance table.
    ///
    /// Prints Tiers (baseline/standard/extended rule ranges) and a per-domain
    /// certified/pending/waived table. Add `--format json` for machine output.
    ///
    /// Example:
    ///   mast describe constitution mast-governance
    Constitution {
        /// Constitution spec ID
        id: String,
        /// Output format: text (default) or json
        #[arg(long, value_enum, default_value_t = OutputFormat::Text)]
        format: OutputFormat,
    },
}

// ─── agent ────────────────────────────────────────────────────────────────────

#[derive(Parser)]
pub struct AgentArgs {
    #[command(subcommand)]
    pub subcommand: AgentCommand,
}

#[derive(Subcommand)]
pub enum AgentCommand {
    /// [DEPRECATED] In Claude Code, run `/plugin marketplace add mastsystems/mast-skills`
    /// then `/plugin install mast@mastsystems`. The plugin at plugins/mast/ supersedes this command.
    Init {
        dir: Option<String>,
        #[arg(long)]
        force: bool,
    },
    #[command(hide = true)]
    Hook(AgentHookArgs),
}

#[derive(Parser)]
pub struct AgentHookArgs {
    #[command(subcommand)]
    pub subcommand: AgentHookCommand,
}

#[derive(Subcommand)]
pub enum AgentHookCommand {
    #[command(hide = true)]
    Read,
    #[command(hide = true)]
    Edit,
}

// ─── cite ─────────────────────────────────────────────────────────────────────

/// Epilog for `mast cite --help`: where the `Cites` clause is authored (in a
/// spec body, not via this command group) and the two-form entry arity.
const CITE_GROUP_AFTER_HELP: &str = "\
This group manages the mast.lock content pins; the `Cites` clause itself is
authored in a spec body, one line directly under a `Rule R<n>` header, before
`Given`:
  Rule R2.follow-up [pending]
    Cites my-feature.R1, other-spec.I1.no-dup-writes
Each comma-separated entry is `<spec>.R<n>` (a rule) or `<spec>.I<n>.<name>`
(an invariant); a bare `<spec>.I<n>` is rejected. Land the line with `mast spec
write`, then `mast cite ack` here pins the cited content hash into mast.lock.
Full lifecycle and states: `mast explain cites`.";

#[derive(Parser)]
#[command(after_help = CITE_GROUP_AFTER_HELP)]
pub struct CiteArgs {
    #[command(subcommand)]
    pub subcommand: CiteCommand,
}

#[derive(Subcommand)]
pub enum CiteCommand {
    /// Acknowledge citations and update mast.lock (local-use convenience).
    ///
    /// Recomputes the BLAKE3 hash for each cited rule and writes updated rows
    /// to mast.lock. Stale rows are replaced; rows for citations that no longer
    /// exist in any spec are automatically pruned on every ack -- there is no
    /// separate prune command.
    ///
    /// Example (CI-safe drift check, never writes):
    ///   mast cite ack --all --check
    ///
    /// For CI, use `mast lint ci` instead -- it runs the same cite verify-phase
    /// sub-checks with attributed line numbers and is the canonical CI gate.
    /// Wire `mast cite ack --check` into local pre-commit hooks only, never as
    /// the sole CI citation gate.
    Ack(AckArgs),
    /// List all citations in the corpus with their current state.
    ///
    /// State values: fresh, stale, unknown, missing-lock.
    ///
    /// Example:
    ///   mast cite list
    ///   mast cite list cli-api-contract.R3
    List {
        /// Restrict output to citations declared on this rule (e.g. spec-a.R1)
        rule: Option<String>,
    },
}

/// Arguments for `mast cite ack`.
#[derive(Parser)]
pub struct AckArgs {
    /// Acknowledge citations declared on a single rule (e.g. spec-a.R1)
    pub rule: Option<String>,
    /// Acknowledge all citations in the corpus
    #[arg(long, conflicts_with_all = ["rule", "upstream"])]
    pub all: bool,
    /// Re-acknowledge all citations pointing at the given upstream rule
    #[arg(long, value_name = "RULE", conflicts_with_all = ["rule", "all"])]
    pub upstream: Option<String>,
    /// Check citation state without writing; exits non-zero only for
    /// error-severity states (missing-lock, unknown). Stale citations are
    /// warning-severity and exit zero — matching `mast lint ci` behavior.
    /// Defaults to corpus-wide scope when no other scope flag is given.
    /// For CI, use `mast lint ci` as the canonical gate, not this flag.
    #[arg(long)]
    pub check: bool,
}

// ─── internal (hidden) ────────────────────────────────────────────────────────

#[derive(Parser)]
pub struct InternalArgs {
    #[command(subcommand)]
    pub subcommand: InternalCommand,
}

#[derive(Subcommand)]
pub enum InternalCommand {
    /// Print the AST of a spec file as an S-expression (unstable dev tool)
    Debug { path: String },
    /// Print the GraphQL projection-schema SDL to stdout (per projection-schema R7)
    SchemaDump,
}

// ─── top-level dispatch ───────────────────────────────────────────────────────
//
// ADR-009 D2 / build-topology v12 R14: the `serve` and `lsp` verbs no longer
// live on the shared `mast_cli::Cli`. They are owned exclusively by the PURE
// `mast-server` daemon binary (`cmd/mast-server`, its own `ServerCli`). The
// thin `mast` client (`cmd/mast`) therefore has no serve/lsp handlers to plug
// in — only the GraphQL schema-dump + in-process executor (client read
// capabilities) remain pluggable here.

/// Default handler for the hidden `mast internal schema-dump` subcommand.
/// The GraphQL projection schema lives in `mast-schema`, which the
/// `mast-cli` library deliberately does not link -- the entire
/// async-graphql closure (~40 s on the clean-build critical path) would
/// otherwise gate every cli compile. The `mast` binary at `cmd/mast/`
/// provides the real handler via [`run_with_handlers`]; integration
/// tests get this stub.
pub fn default_schema_dump_handler(_: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let _ = writeln!(
        err,
        "mast: `internal schema-dump` is unavailable in this build (mast-cli compiled without a schema-dump handler)"
    );
    127
}

/// Default in-process GraphQL executor. The `mast-cli` library does not link
/// `mast-schema` (the async-graphql closure would gate every cli compile), so
/// the real executor is injected from `cmd/mast` via [`run_with_handlers`].
/// Without it, the unified in-process read path is unavailable: this stub
/// returns an error string, which the read arm surfaces on stderr.
pub fn default_in_process_exec(
    _query: &str,
    _vars: serde_json::Value,
    _root: &str,
) -> Result<serde_json::Value, String> {
    Err("in-process GraphQL execution is unavailable in this build (mast-cli compiled without an in-process executor)".to_string())
}

/// Default corpus-free GraphQL executor. Like [`default_in_process_exec`], the
/// `mast-cli` library does not link `mast-schema`, so the real stateless
/// executor (`mast_executor::run_in_process_stateless`) is injected from
/// `cmd/mast` via [`run_with_handlers`]. Without it, the stateless format path
/// (`lint fmt` / `lint ci` Phase-1) is unavailable: this stub returns an error
/// string, which the fmt helper surfaces on stderr.
pub fn default_stateless_exec(
    _query: &str,
    _vars: serde_json::Value,
) -> Result<serde_json::Value, String> {
    Err("stateless GraphQL execution is unavailable in this build (mast-cli compiled without a stateless executor)".to_string())
}

pub fn run(cli: Cli) -> i32 {
    run_with_handlers(
        cli,
        default_schema_dump_handler,
        &default_in_process_exec,
        &default_stateless_exec,
    )
}

/// Dispatch entry point that lets the caller plug in the `internal
/// schema-dump` and GraphQL executor bodies. `cmd/mast/src/main.rs` uses this to
/// provide all three -- the GraphQL schema (for `schema-dump`, the corpus-backed
/// in-process read transport via `in_process_exec`, and the corpus-free
/// stateless transport via `stateless_exec`) lives behind handlers/callbacks so
/// the `mast-cli` library's dependency closure stays narrow (no `mast-schema`,
/// no tokio). The corpus-free `stateless_exec` (Cards F3+F4) serves `formatText`
/// for the `lint fmt` / `lint ci` Phase-1 paths, which must format even where no
/// `mast.toml` resolves. The `serve`/`lsp` verbs are NOT on this surface: they
/// belong to the `mast-server` daemon binary (ADR-009 D2).
pub fn run_with_handlers<H>(
    cli: Cli,
    schema_dump_handler: H,
    in_process_exec: &InProcessExec,
    stateless_exec: &StatelessExec,
) -> i32
where
    H: FnOnce(&mut dyn Write, &mut dyn Write) -> i32,
{
    use std::io::IsTerminal;
    // ADR-009-A1 Phase 2: every read executes in-process (presentation-layer v3
    // `read_dispatch`). There is no `--endpoint` and no client-side daemon
    // dispatch — the in-process executor is the sole read transport.
    let mut out = io::stdout();
    let mut err = io::stderr();
    let stdin = io::stdin();
    let stdin_is_tty = stdin.is_terminal();
    let mut inn = stdin;
    dispatch(
        cli,
        &mut out,
        &mut err,
        &mut inn,
        stdin_is_tty,
        schema_dump_handler,
        in_process_exec,
        stateless_exec,
    )
}

/// Test-only dispatcher entry point. Mirrors `run` but lets callers
/// inject their own stdout/stderr/stdin streams instead of binding to
/// process I/O. Stdin-TTY detection defaults to false (matching the
/// piped-input case most integration tests want). Public so integration
/// tests under `cli/tests/` can exercise the full clap → dispatch path
/// without spawning a subprocess.
pub fn dispatch_for_test(
    cli: Cli,
    out: &mut dyn Write,
    err: &mut dyn Write,
    inn: &mut dyn io::Read,
) -> i32 {
    dispatch(
        cli,
        out,
        err,
        inn,
        false,
        default_schema_dump_handler,
        &default_in_process_exec,
        &default_stateless_exec,
    )
}

#[allow(clippy::too_many_arguments)]
fn dispatch<H>(
    cli: Cli,
    out: &mut dyn Write,
    err: &mut dyn Write,
    inn: &mut dyn io::Read,
    stdin_is_tty: bool,
    schema_dump_handler: H,
    in_process_exec: &InProcessExec,
    stateless_exec: &StatelessExec,
) -> i32
where
    H: FnOnce(&mut dyn Write, &mut dyn Write) -> i32,
{
    let root = cli.root;
    let strict = cli.strict;
    match cli.command {
        Commands::Lint(args) => dispatch_lint(
            args,
            &root,
            strict,
            out,
            err,
            in_process_exec,
            stateless_exec,
        ),
        Commands::Spec(args) => dispatch_spec(
            args,
            &root,
            strict,
            out,
            err,
            inn,
            in_process_exec,
            stateless_exec,
        ),
        Commands::List(args) => {
            dispatch_list(args, &root, out, err, inn, stdin_is_tty, in_process_exec)
        }
        Commands::Graph(args) => dispatch_graph(args, &root, out, err, in_process_exec),
        Commands::Describe(args) => dispatch_describe(args, &root, out, err, in_process_exec),
        Commands::Agent(args) => dispatch_agent(args, out, err, inn),
        Commands::Cite(args) => dispatch_cite(args, &root, out, err),
        Commands::Context(args) => {
            dispatch_context(args, &root, out, err, in_process_exec, stateless_exec)
        }
        Commands::Ci(args) => ci::run_ci(
            &root,
            args.gate.as_deref(),
            args.phase.as_deref(),
            out,
            err,
            in_process_exec,
            stateless_exec,
        ),
        // doctor is daemon-free by construction: it routes in-process like ci.
        // Card 2.5a: thread the in-process exec so doctor's corpus-backed lint
        // pass routes through the GraphQL `lintCheck` resolver (transport only).
        Commands::Doctor(args) => doctor::run_doctor(
            &root,
            args.format == "json",
            args.fix,
            args.list_phases,
            out,
            err,
            in_process_exec,
        ),
        Commands::Explain(args) => explain::run_explain(
            args.entry.as_deref(),
            matches!(args.format, OutputFormat::Json),
            out,
            err,
        ),
        Commands::Internal(args) => dispatch_internal(args, schema_dump_handler, out, err),
    }
}

fn dispatch_context(
    args: ContextArgs,
    root: &str,
    out: &mut dyn Write,
    err: &mut dyn Write,
    in_process_exec: &InProcessExec,
    stateless_exec: &StatelessExec,
) -> i32 {
    match args.subcommand {
        ContextCommand::Import { path, check } => context::run_context_import(
            root,
            path.as_deref(),
            check,
            out,
            err,
            in_process_exec,
            stateless_exec,
        ),
        ContextCommand::Onboard { path, check } => {
            context::run_context_onboard(root, path.as_deref(), check, out, err)
        }
        ContextCommand::Render { path, check } => {
            context::run_context_render(root, path.as_deref(), check, out, err)
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn dispatch_lint(
    args: LintArgs,
    root: &str,
    strict: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
    in_process_exec: &InProcessExec,
    stateless_exec: &StatelessExec,
) -> i32 {
    match args.subcommand {
        // R8: strict applies to lint check only; lint fmt/ci are no_op_elsewhere.
        LintCommand::Check { paths, format } => {
            lint::run_lint_check_fmt(root, &paths, strict, &format, out, err, in_process_exec)
        }
        LintCommand::Fmt {
            paths,
            write,
            check,
            diff,
            stdout,
            wrap,
        } => lint::run_lint_fmt_with_root(
            &paths,
            write,
            check,
            diff,
            stdout,
            wrap,
            root,
            out,
            err,
            stateless_exec,
        ),
        LintCommand::Ci {
            root: ci_root,
            allow_empty,
        } => {
            let effective_root = ci_root.as_deref().unwrap_or(root);
            run_lint_ci_with_opts(
                effective_root,
                allow_empty,
                out,
                err,
                in_process_exec,
                stateless_exec,
            )
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn dispatch_spec(
    args: SpecArgs,
    root: &str,
    strict: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
    inn: &mut dyn io::Read,
    in_process_exec: &InProcessExec,
    stateless_exec: &StatelessExec,
) -> i32 {
    match args.subcommand {
        // Card F5: the scaffold's `.mtypes` canonicalization routes through the
        // corpus-free `formatText` resolver via the injected `stateless_exec`,
        // so `spec init` formats the scaffold even on a bare root (no mast.toml).
        SpecCommand::Init => run_spec_init_with_exec(root, out, err, stateless_exec),
        SpecCommand::Create {
            spec_id,
            title,
            status,
            kind,
        } => {
            let title_str = title.as_deref().unwrap_or("");
            let status_str = status.as_ref().map(|s| s.as_str()).unwrap_or("");
            run_spec_create(
                root,
                &spec_id,
                title_str,
                status_str,
                kind,
                out,
                err,
                in_process_exec,
            )
        }
        SpecCommand::Read {
            spec_id,
            no_inbound,
            with_stats,
            with_cited_by,
            with_rules,
            with_blocked_by,
            format,
        } => {
            let cited_by_str = with_cited_by.as_deref().unwrap_or("");
            let json_output = matches!(format, OutputFormat::Json);
            // ADR-009-A1 Phase 2: `spec read` always executes in-process
            // (presentation-layer v3 `read_dispatch`). No daemon dispatch.
            run_spec_read(
                root,
                &spec_id,
                no_inbound,
                with_stats,
                cited_by_str,
                with_rules,
                with_blocked_by,
                json_output,
                out,
                err,
            )
        }
        SpecCommand::Write {
            spec_id,
            lint,
            base_fingerprint,
        } => {
            let fp = base_fingerprint.as_deref();
            run_spec_write(
                root,
                &spec_id,
                inn,
                lint,
                strict,
                fp,
                out,
                err,
                in_process_exec,
            )
        }
        SpecCommand::Patch(patch_args) => dispatch_spec_patch(
            patch_args,
            root,
            out,
            err,
            inn,
            in_process_exec,
            stateless_exec,
        ),
        SpecCommand::Delete { spec_id, confirm } => {
            run_spec_delete(root, &spec_id, confirm, out, err, in_process_exec)
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn dispatch_spec_patch(
    args: PatchArgs,
    root: &str,
    out: &mut dyn Write,
    err: &mut dyn Write,
    inn: &mut dyn io::Read,
    in_process_exec: &InProcessExec,
    stateless_exec: &StatelessExec,
) -> i32 {
    match args.kind {
        PatchKind::Rule(rule_args) => dispatch_spec_patch_rule(
            &args.spec_id,
            rule_args,
            root,
            out,
            err,
            inn,
            in_process_exec,
            stateless_exec,
        ),
        PatchKind::Boundary(b_args) => dispatch_spec_patch_boundary(
            &args.spec_id,
            b_args,
            root,
            out,
            err,
            inn,
            in_process_exec,
            stateless_exec,
        ),
        PatchKind::Header(h_args) => dispatch_spec_patch_header(
            &args.spec_id,
            h_args,
            root,
            out,
            err,
            in_process_exec,
            stateless_exec,
        ),
        PatchKind::Mask(mask_args) => run_mask_patch(
            root,
            &args.spec_id,
            mask_args.base_fingerprint.as_deref(),
            mask_args.dry_run,
            false, // confirm (reserved for future destructive mask ops)
            false, // force_no_cas
            inn,
            out,
            err,
            in_process_exec,
        ),
    }
}

#[allow(clippy::too_many_arguments)]
fn dispatch_spec_patch_header(
    spec_id: &str,
    args: HeaderPatchArgs,
    root: &str,
    out: &mut dyn Write,
    err: &mut dyn Write,
    in_process_exec: &InProcessExec,
    stateless_exec: &StatelessExec,
) -> i32 {
    match args.op {
        HeaderPatchOp::Set { key, value } => run_patch_with_exec(
            root,
            spec_id,
            Patch::HeaderSet {
                key,
                value: Some(value),
            },
            out,
            err,
            in_process_exec,
            stateless_exec,
        ),
        HeaderPatchOp::Remove { key, confirm } => {
            if !confirm {
                writeln!(err, "spec patch: --confirm is required").ok();
                return 1;
            }
            run_patch_with_exec(
                root,
                spec_id,
                Patch::HeaderSet { key, value: None },
                out,
                err,
                in_process_exec,
                stateless_exec,
            )
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn dispatch_spec_patch_rule(
    spec_id: &str,
    args: RulePatchArgs,
    root: &str,
    out: &mut dyn Write,
    err: &mut dyn Write,
    inn: &mut dyn io::Read,
    in_process_exec: &InProcessExec,
    stateless_exec: &StatelessExec,
) -> i32 {
    match args.op {
        RulePatchOp::Add => {
            let mut raw = String::new();
            if let Err(e) = inn.read_to_string(&mut raw) {
                writeln!(err, "spec patch: stdin: {}", e).ok();
                return 3;
            }
            let rule = match parse_stdin_rule(&raw, err) {
                Ok(r) => r,
                Err(code) => return code,
            };
            run_patch_with_exec(
                root,
                spec_id,
                Patch::RuleAdd(rule),
                out,
                err,
                in_process_exec,
                stateless_exec,
            )
        }
        RulePatchOp::Update { rule_id } => {
            let mut raw = String::new();
            if let Err(e) = inn.read_to_string(&mut raw) {
                writeln!(err, "spec patch: stdin: {}", e).ok();
                return 3;
            }
            let rule = match parse_stdin_rule(&raw, err) {
                Ok(r) => r,
                Err(code) => return code,
            };
            run_patch_with_exec(
                root,
                spec_id,
                Patch::RuleUpdate {
                    rule_id: mast_lang_ast::RuleId::new(rule_id),
                    rule,
                },
                out,
                err,
                in_process_exec,
                stateless_exec,
            )
        }
        RulePatchOp::Remove { rule_id, confirm } => {
            if !confirm {
                writeln!(err, "spec patch: --confirm is required").ok();
                return 1;
            }
            run_patch_with_exec(
                root,
                spec_id,
                Patch::RuleRemove(mast_lang_ast::RuleId::new(rule_id)),
                out,
                err,
                in_process_exec,
                stateless_exec,
            )
        }
        RulePatchOp::SetStatus {
            rule_id,
            status,
            anchor,
        } => run_patch_with_exec(
            root,
            spec_id,
            Patch::RuleSetStatus {
                rule_id: mast_lang_ast::RuleId::new(rule_id),
                status: status.into(),
                anchors: anchor,
            },
            out,
            err,
            in_process_exec,
            stateless_exec,
        ),
    }
}

#[allow(clippy::too_many_arguments)]
fn dispatch_spec_patch_boundary(
    spec_id: &str,
    args: BoundaryPatchArgs,
    root: &str,
    out: &mut dyn Write,
    err: &mut dyn Write,
    inn: &mut dyn io::Read,
    in_process_exec: &InProcessExec,
    stateless_exec: &StatelessExec,
) -> i32 {
    match args.op {
        BoundaryPatchOp::Add => {
            let mut raw = String::new();
            if let Err(e) = inn.read_to_string(&mut raw) {
                writeln!(err, "spec patch: stdin: {}", e).ok();
                return 3;
            }
            let entry = match parse_stdin_boundary_entry(&raw, err) {
                Ok(e) => e,
                Err(code) => return code,
            };
            run_patch_with_exec(
                root,
                spec_id,
                Patch::BoundaryAdd(entry),
                out,
                err,
                in_process_exec,
                stateless_exec,
            )
        }
        BoundaryPatchOp::Remove {
            index,
            direction,
            confirm,
        } => {
            if !confirm {
                writeln!(err, "spec patch: --confirm is required").ok();
                return 1;
            }
            run_patch_with_exec(
                root,
                spec_id,
                Patch::BoundaryRemove {
                    direction: direction.into(),
                    index,
                },
                out,
                err,
                in_process_exec,
                stateless_exec,
            )
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn dispatch_list(
    args: ListArgs,
    root: &str,
    out: &mut dyn Write,
    err: &mut dyn Write,
    inn: &mut dyn io::Read,
    stdin_is_tty: bool,
    in_process_exec: &InProcessExec,
) -> i32 {
    // ADR-009 Lane U: every `list` subcommand is now on the unified
    // GraphQL-query + single-renderer read path (35/35 read subcommands). Each
    // routes through the `ReadTransport` seam regardless of endpoint: an
    // `http://` endpoint dispatches to a daemon; anything else (absent / `auto`
    // / unix) runs the query in-process via the injected `mast_schema`
    // executor. One renderer per response shape (in `read_transport`) drives
    // byte-identical output on both transports.
    //
    // `patterns` (text AND json) was the final gap, closed in US-U: rather than
    // mirror the retired `#[serde(tag = "shape")]` 17-variant `Participants`
    // union, the json contract is the deliberately *flat*
    // `{kind, participants:[ids], summary, confidence}` record over the GraphQL
    // `PatternMatch` fields (`participants` is the flat `[String]` of IDs). The
    // json shape therefore CHANGED vs the old direct-Corpus oracle — transport
    // parity (in-process == HTTP) replaces oracle byte-parity for the json
    // body; text is unchanged. `scope` was unified in US-scope (the CLI owns
    // the changed-file collection, then hands the file list to the resolver).
    //
    // Unified in ADR-009 Lane U / US-A (renderer-only reshape over existing
    // GraphQL fields): `connections --format json` (→ the `ConnectionData` wire
    // shape) and `constitutions` (text + json, over the constitution compliance
    // count fields).
    //
    // `list specs` keeps its dedicated runner (it owns the file/file-prefix
    // filter passthrough); the rest share `select_read_transport` + the
    // per-shape unified runners.
    if let ListCommand::Specs {
        status,
        file,
        file_prefix,
        search,
        count,
    } = &args.subcommand
    {
        return run_list_specs_unified(
            root,
            status.as_ref(),
            file.as_deref(),
            file_prefix.as_deref(),
            search.as_deref(),
            *count,
            out,
            err,
            in_process_exec,
        );
    }

    // ADR-009 Lane U / US-scope: `list scope` is now on the unified GraphQL
    // read path. The CLI still owns the changed-file collection (stdin / `-` /
    // `--file`), then hands `root` + the file list to the `scope(root:, files:)`
    // resolver as query vars; the single `render_list_scope` renderer drives
    // byte-identical text on both transports. The `run_inspect_scope` oracle
    // stays `pub` as the parity reference.
    if let ListCommand::Scope { files, count } = &args.subcommand {
        let transport = select_read_transport(root, in_process_exec);
        let mut all_files: Vec<String> = Vec::new();
        let need_stdin = files.iter().any(|f| f == "-") || (files.is_empty() && !stdin_is_tty);
        for f in files {
            if f != "-" {
                all_files.push(f.clone());
            }
        }
        if need_stdin {
            let reader = io::BufReader::new(inn);
            for line in reader.lines().map_while(io::Result::ok) {
                if !line.is_empty() {
                    all_files.push(line);
                }
            }
        }
        let count = *count;
        let vars = serde_json::json!({ "root": root, "files": all_files });
        return query_and_render(
            &transport,
            LIST_SCOPE_QUERY,
            vars,
            |d| read_transport::render_list_scope(d, count),
            out,
            err,
        );
    }

    let transport = select_read_transport(root, in_process_exec);
    // Read projections that can surface an edge endpoint no declaration
    // resolves warn (stderr) on a link-broken corpus. Scoped to the L6
    // component/connection/pattern lists — the L7 spec/rule/ref lists cannot
    // materialize a phantom component so they stay quiet.
    if matches!(
        &args.subcommand,
        ListCommand::Components { .. }
            | ListCommand::Connections { .. }
            | ListCommand::Patterns { .. }
    ) {
        if let Some(corpus) = read_diagnostics_corpus(root) {
            warn_link_errors(&corpus, err);
        }
    }
    match &args.subcommand {
        ListCommand::Rules {
            spec,
            status,
            count,
        } => {
            let status_str = status.as_ref().map(|s| s.as_str()).unwrap_or("");
            if let Err(rc) = reject_conflicting_filters(
                "query rules",
                &[
                    ("--spec", spec.as_deref().unwrap_or("")),
                    ("--status", status_str),
                ],
                err,
            ) {
                return rc;
            }
            return run_list_rules_unified(
                &transport,
                spec.as_deref(),
                status.as_ref(),
                *count,
                out,
                err,
            );
        }
        ListCommand::Refs {
            spec,
            search,
            count,
        } => {
            if let Err(rc) = reject_conflicting_filters(
                "query refs",
                &[
                    ("--spec", spec.as_deref().unwrap_or("")),
                    ("--search", search.as_deref().unwrap_or("")),
                ],
                err,
            ) {
                return rc;
            }
            return run_symbol_table_unified(
                &transport,
                LIST_REFS_QUERY,
                "listRefs",
                spec.as_deref(),
                search.as_deref(),
                *count,
                out,
                err,
            );
        }
        ListCommand::Targets {
            spec,
            search,
            count,
        } => {
            if let Err(rc) = reject_conflicting_filters(
                "query targets",
                &[
                    ("--spec", spec.as_deref().unwrap_or("")),
                    ("--search", search.as_deref().unwrap_or("")),
                ],
                err,
            ) {
                return rc;
            }
            return run_symbol_table_unified(
                &transport,
                LIST_TARGETS_QUERY,
                "listTargets",
                spec.as_deref(),
                search.as_deref(),
                *count,
                out,
                err,
            );
        }
        ListCommand::Defines {
            spec,
            name,
            search,
            count,
        } => {
            if let Err(rc) = reject_conflicting_filters(
                "query defines",
                &[
                    ("--spec", spec.as_deref().unwrap_or("")),
                    ("--name", name.as_deref().unwrap_or("")),
                    ("--search", search.as_deref().unwrap_or("")),
                ],
                err,
            ) {
                return rc;
            }
            let vars = serde_json::json!({
                "spec": spec.as_deref(),
                "name": name.as_deref(),
                "search": search.as_deref(),
            });
            let count = *count;
            return query_and_render(
                &transport,
                LIST_DEFINES_QUERY,
                vars,
                |d| read_transport::render_list_defines(d, count),
                out,
                err,
            );
        }
        ListCommand::Invariants { spec, count } => {
            let vars = serde_json::json!({ "spec": spec.as_deref() });
            let count = *count;
            return query_and_render(
                &transport,
                LIST_INVARIANTS_QUERY,
                vars,
                |d| read_transport::render_list_invariants(d, count),
                out,
                err,
            );
        }
        ListCommand::Deps { spec, count } => {
            let vars = serde_json::json!({ "spec": spec.as_deref() });
            let count = *count;
            return query_and_render(
                &transport,
                LIST_DEPS_QUERY,
                vars,
                |d| read_transport::render_list_deps(d, count),
                out,
                err,
            );
        }
        ListCommand::Extends { spec, count } => {
            let vars = serde_json::json!({ "spec": spec.as_deref() });
            let count = *count;
            return query_and_render(
                &transport,
                LIST_EXTENDS_QUERY,
                vars,
                |d| read_transport::render_list_extends(d, count),
                out,
                err,
            );
        }
        ListCommand::Cites { from, to, count } => {
            return run_list_cites_unified(
                &transport,
                from.as_deref(),
                to.as_deref(),
                *count,
                out,
                err,
            )
        }
        ListCommand::Pending { spec_ids, count } => {
            return run_list_pending_unified(&transport, spec_ids, *count, out, err)
        }
        ListCommand::Symbols {
            name,
            prefix,
            search,
            kind,
            count,
        } => {
            return run_list_symbols_unified(
                &transport,
                name.as_deref(),
                prefix.as_deref(),
                search.as_deref(),
                kind,
                *count,
                out,
                err,
            )
        }
        ListCommand::Components {
            domain,
            r#type,
            count,
        } => {
            return run_list_components_unified(
                &transport,
                domain.as_deref(),
                r#type.as_deref(),
                *count,
                out,
                err,
            )
        }
        ListCommand::Connections {
            with_debt,
            format: OutputFormat::Text,
            count,
        } => return run_list_connections_unified(&transport, *with_debt, *count, out, err),
        ListCommand::Connections {
            with_debt,
            format: OutputFormat::Json,
            count,
        } => return run_list_connections_json_unified(&transport, *with_debt, *count, out, err),
        ListCommand::Constitutions { format, count } => {
            return run_list_constitutions_unified(
                &transport,
                matches!(format, OutputFormat::Json),
                *count,
                out,
                err,
            )
        }
        ListCommand::Domains { count } => {
            let count = *count;
            return query_and_render(
                &transport,
                LIST_DOMAINS_QUERY,
                serde_json::Value::Null,
                |d| read_transport::render_list_domains(d, count),
                out,
                err,
            );
        }
        ListCommand::EdgeTypes { count } => {
            let count = *count;
            return query_and_render(
                &transport,
                LIST_EDGE_TYPES_QUERY,
                serde_json::Value::Null,
                |d| read_transport::render_list_edge_types(d, count),
                out,
                err,
            );
        }
        ListCommand::ComponentTypes { count } => {
            let count = *count;
            return query_and_render(
                &transport,
                LIST_COMPONENT_TYPES_QUERY,
                serde_json::Value::Null,
                |d| read_transport::render_list_component_types(d, count),
                out,
                err,
            );
        }
        // ADR-009 Lane U / US-U: `list patterns` (text AND json) is on the
        // unified GraphQL read path, executed in-process. The json shape is the
        // deliberately *flat* `{kind, participants:[ids], summary, confidence}`
        // record (NOT the retired tagged-union wire shape); see
        // `render_list_patterns`. Handled by the in-process tail below.
        ListCommand::Patterns { .. } => {}
        ListCommand::Scope { .. } => {
            unreachable!("list scope is handled by the unified path before this match")
        }
        // `Specs` is handled by `run_list_specs_unified` above.
        ListCommand::Specs { .. } => {
            unreachable!("list specs is handled by run_list_specs_unified before this match")
        }
    }

    // ADR-009-A1 Phase 2: `patterns` runs in-process like every other `list`
    // subcommand (presentation-layer v3 `read_dispatch`). The bare-repo
    // `no mast.toml` error surfaces fast via the in-process executor.
    match args.subcommand {
        ListCommand::Patterns {
            kind,
            format,
            count,
        } => run_list_patterns_unified(
            &select_read_transport(root, in_process_exec),
            kind.as_deref().unwrap_or(""),
            matches!(format, PatternFormat::Json),
            count,
            out,
            err,
        ),
        _ => unreachable!("only list patterns reaches the in-process tail"),
    }
}

/// Map a `StatusFilter` to its GraphQL `Lifecycle` SDL enum name (the
/// SCREAMING_SNAKE form async-graphql expects in JSON query variables).
fn status_filter_to_gql(status: &StatusFilter) -> &'static str {
    match status {
        StatusFilter::Draft => "DRAFT",
        StatusFilter::Pending => "PENDING",
        StatusFilter::Queued => "QUEUED",
        StatusFilter::Active => "ACTIVE",
        StatusFilter::Amended => "AMENDED",
        StatusFilter::Retired => "RETIRED",
    }
}

/// Unified `mast list specs` read path (ADR-009 Lane U, U0).
///
/// Builds the canonical `listSpecs` GraphQL query, executes it in-process via
/// the injected executor (ADR-009-A1 Phase 2: every read runs in-process), and
/// renders the GraphQL `Response`'s `data` object through the single
/// `render_list_specs` renderer.
#[allow(clippy::too_many_arguments)]
fn run_list_specs_unified(
    root: &str,
    status: Option<&StatusFilter>,
    file: Option<&str>,
    file_prefix: Option<&str>,
    search: Option<&str>,
    count: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
    in_process_exec: &InProcessExec,
) -> i32 {
    use read_transport::{render_list_specs, ReadTransport};

    // The canonical query document (mirrors cli/src/gql/list_specs.graphql).
    const LIST_SPECS_QUERY: &str = "query ListSpecs($status: Lifecycle, $file: String, $filePrefix: String, $search: String) {\n  listSpecs(filter: { status: $status, file: $file, filePrefix: $filePrefix, search: $search }) {\n    id\n    title\n    status\n    version\n    filePath\n    ruleCount\n  }\n}\n";

    let vars = serde_json::json!({
        "status": status.map(status_filter_to_gql),
        "file": file,
        "filePrefix": file_prefix,
        "search": search,
    });

    // ADR-009-A1 Phase 2: in-process execution is the sole read transport. The
    // bare-repo policy surfaces from the executor (`no mast.toml …`).
    let transport = ReadTransport::InProcess {
        exec: in_process_exec,
        root,
    };

    match transport.query(LIST_SPECS_QUERY, vars) {
        Ok(data) => {
            if out
                .write_all(render_list_specs(&data, count).as_bytes())
                .is_err()
            {
                return 3;
            }
            0
        }
        Err(msg) => {
            writeln!(err, "mast: {}", msg).ok();
            1
        }
    }
}

// ── Unified `list` read path (ADR-009 Lane U / U1) ───────────────────────
//
// Every remaining `list` subcommand (specs landed in U0) builds its canonical
// GraphQL query, executes it in-process, and renders the GraphQL `data` object
// through a single shape-specific renderer in `read_transport`. The `.graphql`
// doc files are reused verbatim via `include_str!`.

/// Select the read transport for a single unified `list` invocation. ADR-009-A1
/// Phase 2: every read executes in-process via the injected executor
/// (presentation-layer v3 `read_dispatch` — there is no `--endpoint` and no
/// daemon dispatch). The bare-repo policy surfaces from the executor (`no
/// mast.toml …`).
/// Best-effort corpus load for read-path diagnostics (the link-error warning
/// and the `graph` unresolved-endpoint marking). Reuses the single-parse
/// `load()` path via [`crate::spec::load_corpus`]; on any config/IO failure it
/// returns `None` so the caller stays silent and lets the real read transport
/// surface the fatal error (no double reporting). This is intentionally
/// separate from the GraphQL executor's own corpus load — the executor returns
/// only GraphQL `data`, so the CLI cannot otherwise see how many link errors
/// the corpus carried.
fn read_diagnostics_corpus(root: &str) -> Option<mast_store::Corpus> {
    crate::spec::load_corpus(root)
        .ok()
        .map(|(corpus, _issues)| corpus)
}

/// Emit the shared read-projection warning when the corpus is link-broken.
/// Goes to stderr only; stdout stays machine-stable and the exit code is
/// unchanged (projections still run — refusing would be too strict for
/// exploratory use). Read projections that can materialize an unresolved
/// endpoint (`graph`, `list components|connections|patterns`) call this.
fn warn_link_errors(corpus: &mast_store::Corpus, err: &mut dyn Write) {
    let n = corpus.link_error_count();
    if n > 0 {
        writeln!(
            err,
            "warning: corpus has {} link error(s); output may include unresolved endpoints",
            n
        )
        .ok();
    }
}

fn select_read_transport<'a>(
    root: &'a str,
    in_process_exec: &'a InProcessExec<'a>,
) -> read_transport::ReadTransport<'a> {
    use read_transport::ReadTransport;
    ReadTransport::InProcess {
        exec: in_process_exec,
        root,
    }
}

/// Enforce the at-most-one mutual-exclusion contract the direct-Corpus path
/// applies to multi-filter subcommands (`rules`, `refs`, `targets`, `defines`),
/// reusing `facet_select`'s exact stderr wording so the unified path rejects an
/// invalid flag combo byte-for-byte like the oracle. Returns `Err(1)` (after
/// writing the message) when more than one filter is set, `Ok(())` otherwise.
fn reject_conflicting_filters(
    subcommand: &'static str,
    flags: &[(&'static str, &str)],
    err: &mut dyn Write,
) -> Result<(), i32> {
    match facet_select::select_or_exit(subcommand, flags, err) {
        Some(_) => Ok(()),
        None => Err(1),
    }
}

/// Execute `query`/`vars` through `transport` and write `render(data)` to
/// `out`. Returns the R7 CLI exit code (0 ok, 1 query error, 3 stdout IO
/// failure). The shared tail of every unified `list` runner.
fn query_and_render(
    transport: &read_transport::ReadTransport,
    query: &str,
    vars: serde_json::Value,
    render: impl FnOnce(&serde_json::Value) -> String,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    match transport.query(query, vars) {
        Ok(data) => {
            if out.write_all(render(&data).as_bytes()).is_err() {
                return 3;
            }
            0
        }
        Err(msg) => {
            writeln!(err, "mast: {}", msg).ok();
            1
        }
    }
}

const LIST_RULES_QUERY: &str = include_str!("gql/list_rules.graphql");
const RULES_BY_SPEC_QUERY: &str = include_str!("gql/rules_by_spec.graphql");
const LIST_REFS_QUERY: &str = include_str!("gql/list_refs.graphql");
const LIST_TARGETS_QUERY: &str = include_str!("gql/list_targets.graphql");
const LIST_DEFINES_QUERY: &str = include_str!("gql/list_defines.graphql");
const LIST_INVARIANTS_QUERY: &str = include_str!("gql/list_invariants.graphql");
const LIST_DEPS_QUERY: &str = include_str!("gql/list_deps.graphql");
const LIST_EXTENDS_QUERY: &str = include_str!("gql/list_extends.graphql");
const LIST_CITES_QUERY: &str = include_str!("gql/list_cites.graphql");
const LIST_PENDING_QUERY: &str = include_str!("gql/list_pending.graphql");
const LIST_SYMBOLS_REFS_QUERY: &str = include_str!("gql/list_symbols_refs.graphql");
const LIST_SYMBOLS_TARGETS_QUERY: &str = include_str!("gql/list_symbols_targets.graphql");
const LIST_COMPONENTS_QUERY: &str = include_str!("gql/list_components.graphql");
const LIST_CONNECTIONS_QUERY: &str = include_str!("gql/list_connections.graphql");
const LIST_CONSTITUTIONS_QUERY: &str = include_str!("gql/list_constitutions.graphql");
const LIST_DOMAINS_QUERY: &str = include_str!("gql/list_domains.graphql");
const LIST_EDGE_TYPES_QUERY: &str = include_str!("gql/list_edge_types.graphql");
const LIST_COMPONENT_TYPES_QUERY: &str = include_str!("gql/list_component_types.graphql");
const LIST_SCOPE_QUERY: &str = include_str!("gql/list_scope.graphql");
const LIST_PATTERNS_QUERY: &str = include_str!("gql/list_patterns.graphql");

/// `mast list rules` unified runner. A `--spec` filter switches to the
/// `rulesBySpec` query (which projects `spec.rules`); without it the global
/// `listRules` query is used. The `--status` filter maps to the SDL `Lifecycle`
/// enum for the global query, and is applied client-side (mirroring the daemon)
/// for the spec-scoped query, whose argument list has no status field.
#[allow(clippy::too_many_arguments)]
fn run_list_rules_unified(
    transport: &read_transport::ReadTransport,
    spec: Option<&str>,
    status: Option<&StatusFilter>,
    count: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    use read_transport::render_list_rules;
    if let Some(spec_id) = spec {
        let vars = serde_json::json!({ "specId": spec_id });
        match transport.query(RULES_BY_SPEC_QUERY, vars) {
            Ok(data) => {
                let spec_obj = data.get("spec");
                if spec_obj.map(|v| v.is_null()).unwrap_or(true) {
                    writeln!(err, "list rules: unknown spec {:?}", spec_id).ok();
                    return 1;
                }
                // Normalize `spec.rules[]` into the `listRules` shape the shared
                // renderer consumes: inject the (constant) specId and keep
                // ruleId/status/constraintCount. Apply the client-side --status
                // filter exactly as the daemon path does.
                let wanted = status.map(StatusFilter::as_str);
                let mut normalized = Vec::new();
                if let Some(rules) = spec_obj
                    .and_then(|s| s.get("rules"))
                    .and_then(|r| r.as_array())
                {
                    for r in rules {
                        if let Some(w) = wanted {
                            let st = r.get("status").and_then(|v| v.as_str()).unwrap_or("");
                            if !st.eq_ignore_ascii_case(w) {
                                continue;
                            }
                        }
                        normalized.push(serde_json::json!({
                            "specId": spec_id,
                            "ruleId": r.get("ruleId").cloned().unwrap_or(serde_json::Value::Null),
                            "status": r.get("status").cloned().unwrap_or(serde_json::Value::Null),
                            "constraintCount": r.get("constraintCount").cloned().unwrap_or(serde_json::Value::Null),
                        }));
                    }
                }
                let shaped = serde_json::json!({ "listRules": normalized });
                if out
                    .write_all(render_list_rules(&shaped, count).as_bytes())
                    .is_err()
                {
                    return 3;
                }
                0
            }
            Err(msg) => {
                writeln!(err, "mast: {}", msg).ok();
                1
            }
        }
    } else {
        let vars = serde_json::json!({
            "status": status.map(status_filter_to_gql),
            "spec": serde_json::Value::Null,
        });
        query_and_render(
            transport,
            LIST_RULES_QUERY,
            vars,
            |d| render_list_rules(d, count),
            out,
            err,
        )
    }
}

/// Shared `list refs` / `list targets` unified runner (identical shape; the
/// query and response root differ only by `listRefs`/`listTargets`).
#[allow(clippy::too_many_arguments)]
fn run_symbol_table_unified(
    transport: &read_transport::ReadTransport,
    query: &str,
    root_key: &'static str,
    spec: Option<&str>,
    search: Option<&str>,
    count: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let vars = serde_json::json!({ "spec": spec, "search": search });
    query_and_render(
        transport,
        query,
        vars,
        |d| read_transport::render_symbol_table(d, root_key, count),
        out,
        err,
    )
}

/// `mast list symbols` unified runner. Composes `listRefs` + `listTargets`
/// (filtered by `--kind`), applies `--name` / `--prefix` client-side, and
/// renders the merged `kind`-discriminated table — mirroring the daemon and
/// the direct-Corpus `run_query_symbols` body.
#[allow(clippy::too_many_arguments)]
fn run_list_symbols_unified(
    transport: &read_transport::ReadTransport,
    name: Option<&str>,
    prefix: Option<&str>,
    search: Option<&str>,
    kind: &query::SymbolKind,
    count: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    use query::SymbolKind;
    use read_transport::{render_list_symbols, SymbolRow};
    let include_refs = matches!(kind, SymbolKind::Ref | SymbolKind::All);
    let include_targets = matches!(kind, SymbolKind::Target | SymbolKind::All);
    let vars = serde_json::json!({ "search": search });

    let keep = |sym: &str| -> bool {
        if let Some(n) = name {
            if sym != n {
                return false;
            }
        }
        if let Some(p) = prefix {
            if !sym.starts_with(p) {
                return false;
            }
        }
        true
    };

    let mut symbols: Vec<SymbolRow> = Vec::new();
    if include_refs {
        let data = match transport.query(LIST_SYMBOLS_REFS_QUERY, vars.clone()) {
            Ok(d) => d,
            Err(msg) => {
                writeln!(err, "mast: {}", msg).ok();
                return 1;
            }
        };
        if let Some(arr) = data.get("listRefs").and_then(|v| v.as_array()) {
            for r in arr {
                let symbol = r.get("symbol").and_then(|v| v.as_str()).unwrap_or("");
                if !keep(symbol) {
                    continue;
                }
                symbols.push(SymbolRow {
                    spec_id: r
                        .get("specId")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    kind: "ref",
                    symbol: symbol.to_string(),
                    file_path: r
                        .get("filePath")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                });
            }
        }
    }
    if include_targets {
        let data = match transport.query(LIST_SYMBOLS_TARGETS_QUERY, vars) {
            Ok(d) => d,
            Err(msg) => {
                writeln!(err, "mast: {}", msg).ok();
                return 1;
            }
        };
        if let Some(arr) = data.get("listTargets").and_then(|v| v.as_array()) {
            for t in arr {
                let symbol = t.get("symbol").and_then(|v| v.as_str()).unwrap_or("");
                if !keep(symbol) {
                    continue;
                }
                symbols.push(SymbolRow {
                    spec_id: t
                        .get("specId")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    kind: "target",
                    symbol: symbol.to_string(),
                    file_path: t
                        .get("filePath")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                });
            }
        }
    }
    if out
        .write_all(render_list_symbols(&symbols, count).as_bytes())
        .is_err()
    {
        return 3;
    }
    0
}

/// `mast list cites` unified runner. The GraphQL `cites` field returns every
/// edge; `--from` / `--to` filtering is applied client-side (mirroring the
/// daemon), matching `spec` or `spec.R<n>` forms.
fn run_list_cites_unified(
    transport: &read_transport::ReadTransport,
    from: Option<&str>,
    to: Option<&str>,
    count: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    use read_transport::render_list_cites;
    match transport.query(LIST_CITES_QUERY, serde_json::Value::Null) {
        Ok(mut data) => {
            if let Some(arr) = data.get_mut("cites").and_then(|v| v.as_array_mut()) {
                if let Some(f) = from {
                    arr.retain(|r| cite_endpoint_matches(r, "citingSpec", "citingRule", f));
                }
                if let Some(t) = to {
                    arr.retain(|r| cite_endpoint_matches(r, "targetSpec", "targetRule", t));
                }
            }
            if out
                .write_all(render_list_cites(&data, count).as_bytes())
                .is_err()
            {
                return 3;
            }
            0
        }
        Err(msg) => {
            writeln!(err, "mast: {}", msg).ok();
            1
        }
    }
}

/// True iff a cite row's `<spec_key>` (or `<spec_key>.R<rule_key>`) equals the
/// filter token. Mirrors the daemon's `--from` / `--to` retain predicates.
fn cite_endpoint_matches(
    row: &serde_json::Value,
    spec_key: &str,
    rule_key: &str,
    want: &str,
) -> bool {
    let spec = row.get(spec_key).and_then(|v| v.as_str()).unwrap_or("");
    let rule = row.get(rule_key).and_then(|v| v.as_i64()).unwrap_or(0);
    spec == want || format!("{}.R{}", spec, rule) == want
}

/// `mast list pending` unified runner. The GraphQL `pendingRules` field returns
/// every pending rule; the runner filters to the requested spec IDs (an empty
/// list short-circuits to no output / `0`), mirroring the daemon.
fn run_list_pending_unified(
    transport: &read_transport::ReadTransport,
    spec_ids: &[String],
    count: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    use read_transport::render_list_pending;
    match transport.query(LIST_PENDING_QUERY, serde_json::Value::Null) {
        Ok(mut data) => {
            // No positional specs => corpus-wide (every pending rule and every
            // pending rules-section invariant), matching the default-wide
            // behavior of the other `list` subcommands. When specs are named,
            // narrow both row sets to that set client-side.
            if !spec_ids.is_empty() {
                for key in ["pendingRules", "invariants"] {
                    if let Some(arr) = data.get_mut(key).and_then(|v| v.as_array_mut()) {
                        arr.retain(|r| {
                            let sid = r.get("specId").and_then(|v| v.as_str()).unwrap_or("");
                            spec_ids.iter().any(|s| s == sid)
                        });
                    }
                }
            }
            if out
                .write_all(render_list_pending(&data, count).as_bytes())
                .is_err()
            {
                return 3;
            }
            0
        }
        Err(msg) => {
            writeln!(err, "mast: {}", msg).ok();
            1
        }
    }
}

/// `mast list components` unified runner. `--domain` / `--type` filters are
/// applied client-side (the GraphQL `components` field is unfiltered),
/// mirroring the daemon and `run_list_components`.
fn run_list_components_unified(
    transport: &read_transport::ReadTransport,
    domain: Option<&str>,
    type_filter: Option<&str>,
    count: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    use read_transport::render_list_components;
    match transport.query(LIST_COMPONENTS_QUERY, serde_json::Value::Null) {
        Ok(data) => {
            let empty = Vec::new();
            let mut items: Vec<serde_json::Value> = data
                .get("components")
                .and_then(|v| v.as_array())
                .unwrap_or(&empty)
                .clone();
            if let Some(d) = domain {
                items.retain(|r| r.get("domain").and_then(|v| v.as_str()) == Some(d));
            }
            if let Some(t) = type_filter {
                items.retain(|r| r.get("componentKind").and_then(|v| v.as_str()) == Some(t));
            }
            if out
                .write_all(render_list_components(&items, count).as_bytes())
                .is_err()
            {
                return 3;
            }
            0
        }
        Err(msg) => {
            writeln!(err, "mast: {}", msg).ok();
            1
        }
    }
}

/// `mast list connections` (text) unified runner. `--with-debt` filters to
/// connections carrying >=1 debt annotation; rows are sorted by (domain, id)
/// before rendering, mirroring the daemon. `--format json` does NOT route here
/// (the GraphQL projection cannot reproduce `ConnectionData`'s serde wire shape
/// byte-for-byte); the caller keeps that branch on the direct-Corpus path.
fn run_list_connections_unified(
    transport: &read_transport::ReadTransport,
    with_debt: bool,
    count: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    use read_transport::render_list_connections;
    match transport.query(LIST_CONNECTIONS_QUERY, serde_json::Value::Null) {
        Ok(data) => {
            let empty = Vec::new();
            let mut items: Vec<serde_json::Value> = data
                .get("connections")
                .and_then(|v| v.as_array())
                .unwrap_or(&empty)
                .clone();
            if with_debt {
                items.retain(|c| {
                    c.get("debt")
                        .and_then(|v| v.as_array())
                        .map(|a| !a.is_empty())
                        .unwrap_or(false)
                });
            }
            items.sort_by(|a, b| {
                let da = a.get("domain").and_then(|v| v.as_str()).unwrap_or("");
                let db = b.get("domain").and_then(|v| v.as_str()).unwrap_or("");
                let ia = a.get("id").and_then(|v| v.as_str()).unwrap_or("");
                let ib = b.get("id").and_then(|v| v.as_str()).unwrap_or("");
                da.cmp(db).then_with(|| ia.cmp(ib))
            });
            if out
                .write_all(render_list_connections(&items, with_debt, count).as_bytes())
                .is_err()
            {
                return 3;
            }
            0
        }
        Err(msg) => {
            writeln!(err, "mast: {}", msg).ok();
            1
        }
    }
}

/// `mast list connections --format json` unified runner (ADR-009 Lane U / US-A).
/// `--with-debt` filters to connections carrying >=1 debt annotation; `--count`
/// short-circuits to the row count. Row order is the GraphQL `connections`
/// resolver order, which equals the oracle's `Corpus::connections()` order — the
/// JSON oracle does NOT sort, so this path does not either (unlike the text path,
/// which sorts by `(domain, id)` to mirror the daemon's text dispatch).
fn run_list_connections_json_unified(
    transport: &read_transport::ReadTransport,
    with_debt: bool,
    count: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    use read_transport::render_list_connections_json;
    match transport.query(LIST_CONNECTIONS_QUERY, serde_json::Value::Null) {
        Ok(data) => {
            let empty = Vec::new();
            let mut items: Vec<serde_json::Value> = data
                .get("connections")
                .and_then(|v| v.as_array())
                .unwrap_or(&empty)
                .clone();
            if with_debt {
                items.retain(|c| {
                    c.get("debt")
                        .and_then(|v| v.as_array())
                        .map(|a| !a.is_empty())
                        .unwrap_or(false)
                });
            }
            if count {
                if writeln!(out, "{}", items.len()).is_err() {
                    return 3;
                }
                return 0;
            }
            if out
                .write_all(render_list_connections_json(&items).as_bytes())
                .is_err()
            {
                return 3;
            }
            0
        }
        Err(msg) => {
            writeln!(err, "mast: {}", msg).ok();
            1
        }
    }
}

/// `mast list constitutions` unified runner (ADR-009 Lane U / US-A). Routes BOTH
/// text and JSON through the GraphQL `constitutions` query + single renderer.
/// `--count` short-circuits to the row count. Draft constitutions render
/// `certified`/`certifying`/`unclaimed` as `"-"`; otherwise each is the
/// `"{count}/{governed}"` string from the compliance-rollup count fields.
fn run_list_constitutions_unified(
    transport: &read_transport::ReadTransport,
    json: bool,
    count: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    query_and_render(
        transport,
        LIST_CONSTITUTIONS_QUERY,
        serde_json::Value::Null,
        |d| read_transport::render_list_constitutions(d, json, count),
        out,
        err,
    )
}

/// `mast list patterns` unified runner (ADR-009 Lane U / US-U — the final read
/// subcommand routed through GraphQL). Both text and JSON go through the
/// `patterns` query + single `render_list_patterns` renderer. `--kind` applies
/// the oracle's substring match (computed CLI-side over the kebab kind, since
/// the GraphQL `patterns` field takes no filter argument), and `--count`
/// short-circuits to the post-filter row count.
///
/// The JSON record is the deliberately *flat* `{kind, participants:[ids],
/// summary, confidence}` shape (the retired tagged-union shape is gone — the
/// flat GraphQL `participants` is the new stable contract).
fn run_list_patterns_unified(
    transport: &read_transport::ReadTransport,
    kind: &str,
    json: bool,
    count: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    match transport.query(LIST_PATTERNS_QUERY, serde_json::Value::Null) {
        Ok(data) => {
            let filtered = read_transport::filter_patterns_by_kind(&data, kind);
            if count {
                let n = filtered
                    .get("patterns")
                    .and_then(|v| v.as_array())
                    .map(|a| a.len())
                    .unwrap_or(0);
                if writeln!(out, "{}", n).is_err() {
                    return 3;
                }
                return 0;
            }
            if out
                .write_all(read_transport::render_list_patterns(&filtered, json).as_bytes())
                .is_err()
            {
                return 3;
            }
            0
        }
        Err(msg) => {
            writeln!(err, "mast: {}", msg).ok();
            1
        }
    }
}

// ── Unified `describe` read path (ADR-009 Lane U / U2) ────────────────────
//
// Mirrors the U1 `list` pattern: each routed `describe` subcommand builds its
// canonical GraphQL query from `cli/src/gql/<sub>.graphql` (via `include_str!`),
// selects the in-process transport with `select_read_transport`, executes, and
// renders the `data` object through one shape-specific renderer in
// `read_transport`. The direct-Corpus `run_describe_*` / `run_query_*` bodies
// stay `pub` as parity oracles (ADR-009-A1 Phase 2: in-process only).

const DESCRIBE_STATS_QUERY: &str = include_str!("gql/describe_stats.graphql");
const DESCRIBE_STATUS_QUERY: &str = include_str!("gql/describe_status.graphql");
const DESCRIBE_CITED_BY_QUERY: &str = include_str!("gql/describe_cited_by.graphql");
const DESCRIBE_COMPONENT_QUERY: &str = include_str!("gql/describe_component.graphql");
const DESCRIBE_DOMAIN_GOVERNANCE_QUERY: &str = include_str!("gql/describe_governance.graphql");
const DESCRIBE_GOVERNANCE_FOR_QUERY: &str = include_str!("gql/describe_governance_for.graphql");
const DESCRIBE_GOVERNANCE_FOR_DOMAINS_QUERY: &str =
    include_str!("gql/describe_governance_for_domains.graphql");
const DESCRIBE_GOVERNANCE_FOR_ROOTS_QUERY: &str =
    include_str!("gql/describe_governance_for_roots.graphql");
const DESCRIBE_ATTACHED_QUERY: &str = include_str!("gql/describe_attached.graphql");
const DESCRIBE_INBOUND_QUERY: &str = include_str!("gql/describe_inbound.graphql");
const DESCRIBE_DOMAIN_QUERY: &str = include_str!("gql/describe_domain.graphql");
const DESCRIBE_CONSTITUTION_QUERY: &str = include_str!("gql/describe_constitution.graphql");
const DESCRIBE_CITES_REF_QUERY: &str = include_str!("gql/describe_cites_ref.graphql");
const DESCRIBE_CITED_BY_REF_QUERY: &str = include_str!("gql/describe_cited_by_ref.graphql");
const DESCRIBE_INVARIANT_CITED_BY_QUERY: &str =
    include_str!("gql/describe_invariant_cited_by.graphql");
const DESCRIBE_GRADUATE_QUERY: &str = include_str!("gql/describe_graduate.graphql");
const LIST_TARGETS_PATHS_QUERY: &str = include_str!("gql/list_targets_paths.graphql");
// ADR-009 Lane U / U3: graph traversal queries, executed in-process.
const GRAPH_TRAVERSE_QUERY: &str = include_str!("gql/graph_traverse.graphql");
const GRAPH_COMPONENT_WALK_QUERY: &str = include_str!("gql/graph_component_walk.graphql");

/// `mast describe graduate` unified runner (ADR-009 Lane U / US-D).
///
/// The CLI owns anchor-flag parsing (`parse_anchors` — it emits the exact
/// malformed-flag stderr + exit 1), then hands `specId` + the parsed anchors
/// as `[AnchorInput!]!` query vars to the `graduate(specId:, anchors:)`
/// resolver. On success the resolver returns the canonical re-formatted spec
/// text, which is written WITHOUT a trailing newline (the oracle uses
/// `write!`, not `writeln!`). Graduation/lookup errors arrive as GraphQL field
/// errors carrying the oracle's exact wording (`graduate: …`, `inspect
/// graduate: unknown spec …`, `… is not an .mspec file`); the `"graphql: "`
/// transport prefix is stripped so stderr is byte-identical to the legacy
/// `run_inspect_graduate` path.
fn run_describe_graduate_unified(
    transport: &read_transport::ReadTransport,
    spec_id: &str,
    anchor_flags: &[String],
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    // CLI-side anchor parse: owns the malformed-flag error wording + exit 1.
    let anchors = match crate::inspect::parse_anchors(anchor_flags) {
        Ok(a) => a,
        Err(e) => {
            writeln!(err, "{}", e).ok();
            return 1;
        }
    };
    // Project the parsed `RuleId -> symbols` map into the GraphQL
    // `[AnchorInput!]!` var shape.
    let anchor_inputs: Vec<serde_json::Value> = anchors
        .iter()
        .map(|(rid, syms)| serde_json::json!({ "ruleId": rid.get(), "symbols": syms }))
        .collect();
    let vars = serde_json::json!({ "specId": spec_id, "anchors": anchor_inputs });
    match transport.query(DESCRIBE_GRADUATE_QUERY, vars) {
        Ok(data) => {
            let text = data
                .get("graduate")
                .and_then(|g| g.get("canonicalText"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            // Oracle emits the canonical text with `write!` (no trailing \n).
            if out.write_all(text.as_bytes()).is_err() {
                return 3;
            }
            0
        }
        Err(msg) => {
            // Strip the `"graphql: "` transport prefix so the graduate error
            // wording matches the legacy `run_inspect_graduate` stderr exactly.
            let raw = msg.strip_prefix("graphql: ").unwrap_or(&msg);
            writeln!(err, "{}", raw).ok();
            1
        }
    }
}

/// `mast describe stats` unified runner.
fn run_describe_stats_unified(
    transport: &read_transport::ReadTransport,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    query_and_render(
        transport,
        DESCRIBE_STATS_QUERY,
        serde_json::Value::Null,
        read_transport::render_describe_stats,
        out,
        err,
    )
}

/// `mast describe status <spec-ids...>` unified runner. Validates every
/// requested ID against the corpus (emitting the `inspect status: unknown spec`
/// stderr line per missing ID, exit 1 if any are missing) before rendering,
/// mirroring `run_inspect_status`.
fn run_describe_status_unified(
    transport: &read_transport::ReadTransport,
    spec_ids: &[String],
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    match transport.query(DESCRIBE_STATUS_QUERY, serde_json::Value::Null) {
        Ok(data) => {
            let empty = Vec::new();
            let specs = data
                .get("specs")
                .and_then(|v| v.as_array())
                .unwrap_or(&empty);
            let mut missing = 0usize;
            let mut present: Vec<String> = Vec::new();
            for sid in spec_ids {
                let exists = specs
                    .iter()
                    .any(|s| s.get("id").and_then(|v| v.as_str()) == Some(sid.as_str()));
                if exists {
                    present.push(sid.clone());
                } else {
                    writeln!(err, "inspect status: unknown spec {:?}", sid).ok();
                    missing += 1;
                }
            }
            if out
                .write_all(read_transport::render_describe_status(&data, &present).as_bytes())
                .is_err()
            {
                return 3;
            }
            if missing > 0 {
                1
            } else {
                0
            }
        }
        Err(msg) => {
            writeln!(err, "mast: {}", msg).ok();
            1
        }
    }
}

/// `mast describe cited-by <name>` unified runner (the Define form). The
/// caller routes only the no-cite-ref form here; the `R<n>`/`I<n>.name` cite
/// form stays on the in-process corpus cite index (mast/3 4c).
fn run_describe_cited_by_unified(
    transport: &read_transport::ReadTransport,
    name: &str,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let vars = serde_json::json!({ "name": name });
    query_and_render(
        transport,
        DESCRIBE_CITED_BY_QUERY,
        vars,
        read_transport::render_describe_cited_by,
        out,
        err,
    )
}

/// `mast describe inbound <spec-id>` unified runner (ADR-009 Lane U / US-B).
/// Validates the spec exists (the `spec(args:)` resolver returns null for an
/// unknown ID; the oracle emits `describe inbound: unknown spec {:?}` + exit 1),
/// then renders the multi-line inbound report. The `Cited by:` cite-kind label
/// is now reproducible via the `Cite.targetKind`/`targetName` scalars.
fn run_describe_inbound_unified(
    transport: &read_transport::ReadTransport,
    spec_id: &str,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let vars = serde_json::json!({ "id": spec_id });
    match transport.query(DESCRIBE_INBOUND_QUERY, vars) {
        Ok(data) => {
            let spec = data.get("spec").cloned().unwrap_or(serde_json::Value::Null);
            if spec.is_null() {
                writeln!(err, "describe inbound: unknown spec {:?}", spec_id).ok();
                return 1;
            }
            if out
                .write_all(read_transport::render_describe_inbound(&spec).as_bytes())
                .is_err()
            {
                return 3;
            }
            0
        }
        Err(msg) => {
            writeln!(err, "mast: {}", msg).ok();
            1
        }
    }
}

/// `mast describe domain <id>` unified runner (ADR-009 Lane U / US-C).
/// Validates the domain exists (the `domain(args:)` resolver returns null for an
/// unknown ID; the oracle emits `describe domain: unknown domain {:?}` + exit 1),
/// then renders the multi-line projection. `imports`/`importers` are now
/// reproducible via the `DomainImports`/`DomainImporters` catalog entries.
fn run_describe_domain_unified(
    transport: &read_transport::ReadTransport,
    id: &str,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let vars = serde_json::json!({ "id": id });
    match transport.query(DESCRIBE_DOMAIN_QUERY, vars) {
        Ok(data) => {
            let domain = data.get("domain");
            if domain.map(|v| v.is_null()).unwrap_or(true) {
                writeln!(err, "describe domain: unknown domain {:?}", id).ok();
                return 1;
            }
            if out
                .write_all(read_transport::render_describe_domain(domain.unwrap()).as_bytes())
                .is_err()
            {
                return 3;
            }
            0
        }
        Err(msg) => {
            writeln!(err, "mast: {}", msg).ok();
            1
        }
    }
}

/// `mast describe constitution <id> [--format json]` unified runner (ADR-009
/// Lane U / US-C). Queries the `constitutions` projection, finds the entry whose
/// `id` matches, and renders byte-identically to
/// `inspect::run_describe_constitution`. An ID absent from the constitution set
/// reproduces the oracle's `describe constitution: unknown constitution {:?}`
/// + exit 1.
fn run_describe_constitution_unified(
    transport: &read_transport::ReadTransport,
    id: &str,
    json: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    match transport.query(DESCRIBE_CONSTITUTION_QUERY, serde_json::Value::Null) {
        Ok(data) => {
            let found = data
                .get("constitutions")
                .and_then(|v| v.as_array())
                .and_then(|arr| {
                    arr.iter()
                        .find(|c| c.get("id").and_then(|x| x.as_str()) == Some(id))
                });
            let Some(c) = found else {
                writeln!(err, "describe constitution: unknown constitution {:?}", id).ok();
                return 1;
            };
            if out
                .write_all(read_transport::render_describe_constitution(c, json).as_bytes())
                .is_err()
            {
                return 3;
            }
            0
        }
        Err(msg) => {
            writeln!(err, "mast: {}", msg).ok();
            1
        }
    }
}

/// Which rule cite-ref direction `run_describe_cite_ref_unified` renders: the
/// outbound `cites` set or the inbound `citedBy` set. Pairs the `.graphql` doc
/// with the `rule.<field>` selection key so the runner stays one function.
#[derive(Clone, Copy)]
enum CiteRefDir {
    /// `describe cites <spec> R<n>` — `rule.cites`.
    Cites,
    /// `describe cited-by <spec> R<n>` — `rule.citedBy`.
    CitedBy,
}

impl CiteRefDir {
    fn query(self) -> &'static str {
        match self {
            CiteRefDir::Cites => DESCRIBE_CITES_REF_QUERY,
            CiteRefDir::CitedBy => DESCRIBE_CITED_BY_REF_QUERY,
        }
    }
    fn field(self) -> &'static str {
        match self {
            CiteRefDir::Cites => "cites",
            CiteRefDir::CitedBy => "citedBy",
        }
    }
}

/// `mast describe cites <spec> R<n>` / `mast describe cited-by <spec> R<n>`
/// unified runner — the *rule* cite-ref forms (ADR-009 Lane U / US-B). The
/// invariant form (`I<n>.name`) is NOT routed here (no GraphQL field for the
/// invariant cited-by index — deferred to US-C); the caller only routes the
/// `R<n>` form. The cite-pair array is read off `rule.{cites,citedBy}` and
/// rendered byte-identically to `query::render_cite_pairs`. The error wording on
/// an invalid ref stays on the direct-Corpus oracle (the caller parsed `R<n>`).
fn run_describe_cite_ref_unified(
    transport: &read_transport::ReadTransport,
    dir: CiteRefDir,
    spec: &str,
    rule_id: u32,
    json: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let field = dir.field();
    let vars = serde_json::json!({ "spec": spec, "ruleId": rule_id as i64 });
    match transport.query(dir.query(), vars) {
        Ok(data) => {
            // A nonexistent spec/rule yields a null `rule`; the oracle treats an
            // unknown rule as an empty cite set (no error), so render the empty
            // list rather than failing.
            let empty = Vec::new();
            let cites = data
                .get("rule")
                .and_then(|r| r.get(field))
                .and_then(|v| v.as_array())
                .unwrap_or(&empty);
            if out
                .write_all(read_transport::render_cite_pairs(cites, json).as_bytes())
                .is_err()
            {
                return 3;
            }
            0
        }
        Err(msg) => {
            writeln!(err, "mast: {}", msg).ok();
            1
        }
    }
}

/// `mast describe cited-by <spec> I<n>.name` unified runner — the *invariant*
/// cite-ref form (ADR-009 Lane U / US-C). Queries the `invariants` projection,
/// finds the entry matching `(spec, inv_id, name)`, reads its `citedBy` cite
/// set, and renders byte-identically to `query::render_cite_pairs`. An unknown
/// invariant matches nothing → empty cite set → exit 0 (mirrors the oracle,
/// which queries the cite index and returns empty for an unknown invariant).
fn run_describe_invariant_cited_by_unified(
    transport: &read_transport::ReadTransport,
    spec: &str,
    inv_id: u32,
    name: &str,
    json: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let vars = serde_json::json!({ "spec": spec });
    match transport.query(DESCRIBE_INVARIANT_CITED_BY_QUERY, vars) {
        Ok(data) => {
            let empty = Vec::new();
            let cites = data
                .get("listInvariants")
                .and_then(|v| v.as_array())
                .and_then(|arr| {
                    arr.iter().find(|inv| {
                        inv.get("specId").and_then(|x| x.as_str()) == Some(spec)
                            && inv.get("invId").and_then(|x| x.as_i64()) == Some(inv_id as i64)
                            && inv.get("name").and_then(|x| x.as_str()) == Some(name)
                    })
                })
                .and_then(|inv| inv.get("citedBy"))
                .and_then(|v| v.as_array())
                .unwrap_or(&empty);
            if out
                .write_all(read_transport::render_cite_pairs(cites, json).as_bytes())
                .is_err()
            {
                return 3;
            }
            0
        }
        Err(msg) => {
            writeln!(err, "mast: {}", msg).ok();
            1
        }
    }
}

/// `mast describe component <domain>.<name>` unified runner. The dotted-id
/// split + malformed/unknown error wording mirror `run_describe_component`.
fn run_describe_component_unified(
    transport: &read_transport::ReadTransport,
    id: &str,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let Some(dot) = id.rfind('.') else {
        writeln!(
            err,
            "describe component: expected dotted <domain>.<component>; got {:?}",
            id
        )
        .ok();
        return 1;
    };
    let (domain_str, rest) = id.split_at(dot);
    let component_name = &rest[1..];
    if domain_str.is_empty() || component_name.is_empty() {
        writeln!(
            err,
            "describe component: expected dotted <domain>.<component>; got {:?}",
            id
        )
        .ok();
        return 1;
    }
    let vars = serde_json::json!({ "domain": domain_str, "name": component_name });
    match transport.query(DESCRIBE_COMPONENT_QUERY, vars) {
        Ok(data) => {
            let comp = data.get("component");
            if comp.map(|v| v.is_null()).unwrap_or(true) {
                writeln!(err, "describe component: unknown component {:?}", id).ok();
                return 1;
            }
            if out
                .write_all(read_transport::render_describe_component(comp.unwrap()).as_bytes())
                .is_err()
            {
                return 3;
            }
            0
        }
        Err(msg) => {
            writeln!(err, "mast: {}", msg).ok();
            1
        }
    }
}

/// `mast describe attached <spec-id>` unified runner. Unknown-spec wording
/// mirrors `run_describe_attached`.
fn run_describe_attached_unified(
    transport: &read_transport::ReadTransport,
    spec_id: &str,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let vars = serde_json::json!({ "id": spec_id });
    match transport.query(DESCRIBE_ATTACHED_QUERY, vars) {
        Ok(data) => {
            let spec = data.get("spec");
            if spec.map(|v| v.is_null()).unwrap_or(true) {
                writeln!(err, "describe attached: unknown spec {:?}", spec_id).ok();
                return 1;
            }
            if out
                .write_all(
                    read_transport::render_describe_attached(spec_id, spec.unwrap()).as_bytes(),
                )
                .is_err()
            {
                return 3;
            }
            0
        }
        Err(msg) => {
            writeln!(err, "mast: {}", msg).ok();
            1
        }
    }
}

/// `mast describe governance <domain>` unified runner (ADR-009 Lane U / U2 +
/// US-A). Builds the neutral `GovernanceDetailView` from the
/// `domainGovernanceDetail` projection and renders it through the shared
/// `inspect::render_governance_detail` (text), or — with `json` — through
/// `read_transport::render_describe_governance_json` (the oracle's JSON shape).
/// Both transports share the same renderer, so bytes are identical to the
/// direct-Corpus path.
fn run_describe_governance_unified(
    transport: &read_transport::ReadTransport,
    domain_id: &str,
    json: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let vars = serde_json::json!({ "domainId": domain_id });
    match transport.query(DESCRIBE_DOMAIN_GOVERNANCE_QUERY, vars) {
        Ok(data) => {
            let detail = data.get("domainGovernanceDetail");
            if detail.map(|v| v.is_null()).unwrap_or(true) {
                writeln!(err, "describe governance: unknown domain {:?}", domain_id).ok();
                return 1;
            }
            let detail = detail.unwrap();
            if json {
                let rendered = read_transport::render_describe_governance_json(domain_id, detail);
                if out.write_all(rendered.as_bytes()).is_err() {
                    return 3;
                }
                return 0;
            }
            let to_u32 = |key: &str, e: &serde_json::Value| -> Vec<u32> {
                e.get(key)
                    .and_then(|v| v.as_array())
                    .map(|a| {
                        a.iter()
                            .filter_map(|x| x.as_i64())
                            .map(|x| x as u32)
                            .collect()
                    })
                    .unwrap_or_default()
            };
            let enforcements = detail
                .get("enforcements")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .map(|e| crate::inspect::GovernanceEnforcementView {
                            constitution_id: e
                                .get("constitutionId")
                                .and_then(|v| v.as_str())
                                .unwrap_or("")
                                .to_string(),
                            tier_name: e
                                .get("tierName")
                                .and_then(|v| v.as_str())
                                .unwrap_or("")
                                .to_string(),
                            certified_rules: to_u32("certifiedRules", e),
                            pending_rules: to_u32("pendingRules", e),
                            waived_rules: to_u32("waivedRules", e),
                            tier_total: e.get("tierTotal").and_then(|v| v.as_i64()).unwrap_or(0)
                                as usize,
                            status: e
                                .get("status")
                                .and_then(|v| v.as_str())
                                .unwrap_or("")
                                .to_string(),
                        })
                        .collect()
                })
                .unwrap_or_default();
            let str_vec = |key: &str| -> Vec<String> {
                detail
                    .get(key)
                    .and_then(|v| v.as_array())
                    .map(|a| {
                        a.iter()
                            .filter_map(|x| x.as_str())
                            .map(|s| s.to_string())
                            .collect()
                    })
                    .unwrap_or_default()
            };
            let view = crate::inspect::GovernanceDetailView {
                domain_id: domain_id.to_string(),
                march_file: detail
                    .get("marchFile")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                roots: str_vec("roots"),
                enforcements,
                unenforced_active_constitutions: str_vec("unenforcedActiveConstitutions"),
                governed_spec_count: detail
                    .get("governedSpecCount")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0) as usize,
            };
            crate::inspect::render_governance_detail(&view, out);
            0
        }
        Err(msg) => {
            writeln!(err, "mast: {}", msg).ok();
            1
        }
    }
}

/// `mast describe governance-for <path>` / `--all` (text) unified runner.
/// `--format json` does NOT route here (deferred — see `dispatch_describe`).
fn run_describe_governance_for_unified(
    transport: &read_transport::ReadTransport,
    path: Option<&str>,
    all: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    if all {
        return run_describe_governance_for_all_text(transport, out, err);
    }
    let p = path.unwrap_or("");
    let vars = serde_json::json!({ "path": p });
    match transport.query(DESCRIBE_GOVERNANCE_FOR_QUERY, vars) {
        Ok(data) => {
            let result = data
                .get("governanceFor")
                .cloned()
                .unwrap_or(serde_json::Value::Null);
            let file = result.get("file").and_then(|v| v.as_str()).unwrap_or(p);
            writeln!(out, "File: {}", file).ok();
            let Some(did) = result.get("domain").and_then(|v| v.as_str()) else {
                writeln!(out, "Domain: (none)").ok();
                return 0;
            };
            let mf = result
                .get("marchFile")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            writeln!(out, "Domain: {} ({})", did, mf).ok();
            if let Some(r) = result.get("root").and_then(|v| v.as_str()) {
                writeln!(out, "Root: {}", r).ok();
            }
            writeln!(out).ok();
            writeln!(out, "Enforced constitutions:").ok();
            if let Some(arr) = result
                .get("enforcedConstitutions")
                .and_then(|v| v.as_array())
            {
                for e in arr {
                    writeln!(
                        out,
                        "  {} [{}] {}",
                        e.get("constitutionId")
                            .and_then(|v| v.as_str())
                            .unwrap_or(""),
                        e.get("tierName").and_then(|v| v.as_str()).unwrap_or(""),
                        e.get("ruleRange").and_then(|v| v.as_str()).unwrap_or("")
                    )
                    .ok();
                }
            }
            0
        }
        Err(msg) => {
            writeln!(err, "mast: {}", msg).ok();
            1
        }
    }
}

/// `--all` text branch of `describe governance-for`: a DOMAIN/ROOTS table plus
/// the unclaimed-top-level-paths summary. Composes the domains query, a
/// per-domain roots query, and the targets-paths query, mirroring the daemon
/// and `run_describe_governance_for`.
fn run_describe_governance_for_all_text(
    transport: &read_transport::ReadTransport,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let domains_data = match transport.query(
        DESCRIBE_GOVERNANCE_FOR_DOMAINS_QUERY,
        serde_json::Value::Null,
    ) {
        Ok(d) => d,
        Err(msg) => {
            writeln!(err, "mast: {}", msg).ok();
            return 1;
        }
    };
    let mut domain_ids: Vec<String> = domains_data
        .get("domains")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|d| d.get("id").and_then(|v| v.as_str()).map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default();
    domain_ids.sort();

    let mut domain_roots: Vec<(String, Vec<String>)> = Vec::new();
    for did in &domain_ids {
        let vars = serde_json::json!({ "domainId": did });
        let roots = match transport.query(DESCRIBE_GOVERNANCE_FOR_ROOTS_QUERY, vars) {
            Ok(d) => d
                .get("domainGovernanceDetail")
                .and_then(|v| v.get("roots"))
                .and_then(|v| v.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str())
                        .map(|s| s.to_string())
                        .collect()
                })
                .unwrap_or_default(),
            Err(_) => Vec::new(),
        };
        domain_roots.push((did.clone(), roots));
    }

    writeln!(out, "DOMAIN\tROOTS").ok();
    for (id, roots) in &domain_roots {
        writeln!(out, "{}\t{}", id, roots.join(", ")).ok();
    }

    let all_roots: std::collections::BTreeSet<String> = domain_roots
        .iter()
        .flat_map(|(_, roots)| roots.iter().cloned())
        .collect();
    let targets_data = match transport.query(LIST_TARGETS_PATHS_QUERY, serde_json::Value::Null) {
        Ok(d) => d,
        Err(_) => return 0,
    };
    let mut unclaimed: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    if let Some(arr) = targets_data.get("targets").and_then(|v| v.as_array()) {
        for t in arr {
            let fp = t.get("filePath").and_then(|v| v.as_str()).unwrap_or("");
            let fp = fp.strip_prefix("@file=").unwrap_or(fp);
            let fp = fp.split('#').next().unwrap_or(fp);
            let fp = fp.split(':').next().unwrap_or(fp);
            let fp = fp.strip_prefix("./").unwrap_or(fp);
            let fp = if fp == "." { "" } else { fp };
            let covered = all_roots.iter().any(|r| fp.starts_with(r.as_str()));
            if !covered && !fp.is_empty() {
                let top = fp.split('/').next().unwrap_or(fp);
                if !top.is_empty() {
                    unclaimed.insert(top.to_string());
                }
            }
        }
    }
    if !unclaimed.is_empty() {
        writeln!(
            out,
            "Unclaimed top-level paths: {}",
            unclaimed.into_iter().collect::<Vec<_>>().join(", ")
        )
        .ok();
    }
    0
}

/// Map a clap [`EdgeKind`] to its GraphQL `EdgeKind` SDL enum name (the
/// SCREAMING_SNAKE form async-graphql serializes, e.g. `Deps` → `"DEPENDS_ON"`).
/// Passed as a JSON string variable; `Variables::from_json` coerces it into the
/// schema enum.
fn edge_sdl_name(edge: &EdgeKind) -> &'static str {
    match edge {
        EdgeKind::Deps => "DEPENDS_ON",
        EdgeKind::Extends => "EXTENDS",
        EdgeKind::Cites => "CITES",
        EdgeKind::Connects => "CONNECTS",
        // `Composes` now has a distinct `TraversalEdge::Composes` backed by
        // `Corpus::composes_components` (ADR-009 Lane U / US-C), so it routes
        // through the unified component-walk path like `Connects`.
        EdgeKind::Composes => "COMPOSES",
    }
}

/// Map a clap [`Direction`] to its GraphQL `Direction` SDL enum name.
fn direction_sdl_name(dir: &Direction) -> &'static str {
    match dir {
        Direction::In => "IN",
        Direction::Out => "OUT",
    }
}

/// `mast graph <spec> --edge deps|extends|cites` unified runner (ADR-009 Lane
/// U / U3). Runs the canonical `traverse` GraphQL query through the selected
/// transport and renders the resolver's string list once. The unknown-spec
/// stderr wording (`graph: unknown spec {:?}`) mirrors `run_graph_traverse`.
fn run_graph_traverse_unified(
    transport: &read_transport::ReadTransport,
    spec_id: &str,
    edge: &EdgeKind,
    direction: &Direction,
    depth: Option<u32>,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let vars = serde_json::json!({
        "spec": spec_id,
        "edge": edge_sdl_name(edge),
        "direction": direction_sdl_name(direction),
        "depth": depth.map(|d| d as i64),
    });
    match transport.query(GRAPH_TRAVERSE_QUERY, vars) {
        Ok(data) => {
            // The projection's `traverse` resolver returns an empty list for an
            // unknown seed; the direct-Corpus oracle instead emits a
            // `graph: unknown spec` line and exits 1. Reproduce that check via
            // the corpus-backed `listSpecs` existence probe so the two paths
            // agree on the error case byte-for-byte.
            if !spec_exists(transport, spec_id) {
                writeln!(err, "graph: unknown spec {:?}", spec_id).ok();
                return 1;
            }
            if out
                .write_all(read_transport::render_graph_traverse(&data).as_bytes())
                .is_err()
            {
                return 3;
            }
            0
        }
        Err(msg) => {
            writeln!(err, "mast: {}", msg).ok();
            1
        }
    }
}

/// `mast graph <domain>.<component> --edge connects` unified runner (ADR-009
/// Lane U / U3). Splits the dotted argument on the LAST `.` (multi-segment
/// domains), validates the component exists via the `component` projection
/// field, then walks `component.connected` and renders once. The malformed-id
/// and unknown-component stderr wording mirror `run_graph_component_walk`.
#[allow(clippy::too_many_arguments)]
fn run_graph_connects_unified(
    transport: &read_transport::ReadTransport,
    raw: &str,
    edge: &EdgeKind,
    direction: &Direction,
    depth: Option<u32>,
    diag: Option<&mast_store::Corpus>,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let Some(idx) = raw.rfind('.') else {
        writeln!(
            err,
            "graph: expected dotted <domain>.<component>; got {:?}",
            raw
        )
        .ok();
        return 1;
    };
    let (domain, rest) = raw.split_at(idx);
    let name = &rest[1..];
    if domain.is_empty() || name.is_empty() {
        writeln!(
            err,
            "graph: expected dotted <domain>.<component>; got {:?}",
            raw
        )
        .ok();
        return 1;
    }
    let vars = serde_json::json!({
        "domain": domain,
        "name": name,
        "edge": edge_sdl_name(edge),
        "direction": direction_sdl_name(direction),
        "depth": depth.map(|d| d as i64),
    });
    match transport.query(GRAPH_COMPONENT_WALK_QUERY, vars) {
        Ok(data) => {
            let component = data.get("component");
            if component.map(|v| v.is_null()).unwrap_or(true) {
                writeln!(err, "graph: unknown component {:?}", raw).ok();
                return 1;
            }
            let connected = component
                .and_then(|c| c.get("connected"))
                .cloned()
                .unwrap_or(serde_json::Value::Array(Vec::new()));
            // Mark endpoints the walk reached but no `Component` declaration
            // resolves — a dangling `.march` edge on a link-broken corpus. When
            // no diagnostics corpus is available (load failed), treat every
            // endpoint as resolved so the render is unchanged.
            let rendered = read_transport::render_graph_connected(&connected, |domain, name| {
                diag.map(|c| c.component_by_id(domain, name).is_some())
                    .unwrap_or(true)
            });
            if out.write_all(rendered.as_bytes()).is_err() {
                return 3;
            }
            0
        }
        Err(msg) => {
            writeln!(err, "mast: {}", msg).ok();
            1
        }
    }
}

/// True iff `spec_id` exists in the corpus, probed through the unified
/// transport via the canonical `listSpecs` query (same projection both
/// transports share). Used to reproduce the `graph: unknown spec` error path
/// without a direct-Corpus dependency.
fn spec_exists(transport: &read_transport::ReadTransport, spec_id: &str) -> bool {
    // `listSpecs(filter:)` is non-null; pass an all-null (unfiltered) facet so
    // every spec — draft included — is returned for the existence probe.
    const LIST_SPECS_IDS_QUERY: &str =
        "query ListSpecIds {\n  listSpecs(filter: {}) {\n    id\n  }\n}\n";
    match transport.query(LIST_SPECS_IDS_QUERY, serde_json::Value::Null) {
        Ok(data) => data
            .get("listSpecs")
            .and_then(|v| v.as_array())
            .map(|specs| {
                specs
                    .iter()
                    .any(|s| s.get("id").and_then(|v| v.as_str()) == Some(spec_id))
            })
            .unwrap_or(false),
        Err(_) => false,
    }
}

fn dispatch_graph(
    args: GraphArgs,
    root: &str,
    out: &mut dyn Write,
    err: &mut dyn Write,
    in_process_exec: &InProcessExec,
) -> i32 {
    // ADR-009 Lane U / U3 + US-C: ALL five edge kinds route through the unified
    // GraphQL read path, executed in-process (ADR-009-A1 Phase 2: every read
    // runs in-process). `deps`/`extends`/`cites` walk via `traverse`;
    // `connects`/`composes` walk via the L6 `Component.connected(args:)` field.
    let transport = select_read_transport(root, in_process_exec);
    // Warn once (stderr) if the corpus is link-broken — a `graph` walk can
    // reach an edge endpoint that no component declaration resolves. The same
    // diagnostics corpus doubles as the resolver that marks such endpoints
    // `(unresolved)` in the connects/composes render below.
    let diag = read_diagnostics_corpus(root);
    if let Some(corpus) = &diag {
        warn_link_errors(corpus, err);
    }
    match args.edge {
        // `connects` and `composes` are L6 component walks bound to
        // `Component.connected(args:)`; the edge kind selects the underlying
        // `Corpus` walk (connected_components vs composes_components).
        EdgeKind::Connects | EdgeKind::Composes => run_graph_connects_unified(
            &transport,
            &args.spec,
            &args.edge,
            &args.direction,
            args.depth,
            diag.as_ref(),
            out,
            err,
        ),
        EdgeKind::Deps | EdgeKind::Extends | EdgeKind::Cites => run_graph_traverse_unified(
            &transport,
            &args.spec,
            &args.edge,
            &args.direction,
            args.depth,
            out,
            err,
        ),
    }
}

fn dispatch_describe(
    args: DescribeArgs,
    root: &str,
    out: &mut dyn Write,
    err: &mut dyn Write,
    in_process_exec: &InProcessExec,
) -> i32 {
    // ADR-009 Lane U / U2 + ADR-009-A1 Phase 2: the routed `describe`
    // subcommands below are on the unified GraphQL-query + single-renderer read
    // path, executed in-process via the injected `mast_schema` executor (there
    // is no `--endpoint` and no daemon dispatch). One renderer per response
    // shape (in `read_transport`) drives the output.
    //
    // Still on the direct-Corpus path (not unified — schema/format gaps):
    //   - `cites` / `cited-by <ref>` malformed forms — the mast/3 4c rule/
    //     invariant cite read surface runs in-process over the corpus cite index.
    //   - `governance-for` `--format json` — the json serde shape is not yet
    //     reproduced through the projection. STOP.
    let routed = describe_is_routed(&args.subcommand);
    if routed {
        // Every routed subcommand runs in-process. `describe graduate` needs the
        // linked-spec AST context the in-process executor injects (US-D); the
        // rest project the pure `Corpus`.
        let transport = select_read_transport(root, in_process_exec);
        return dispatch_describe_unified(&args.subcommand, &transport, out, err);
    }

    // ADR-009 Lane U / U2: routed subcommands are intercepted above and never
    // reach this match; their `run_query_*` / `run_describe_*` bodies stay `pub`
    // as parity oracles. Only the not-yet-unified arms (inbound, domain,
    // graduate, constitution, the cite-ref forms, and `governance-for
    // --format json`) retain live arms here.
    match args.subcommand {
        DescribeCommand::Stats => {
            unreachable!("describe stats is handled by the unified path before this match")
        }
        DescribeCommand::Inbound { .. } => {
            unreachable!("describe inbound is handled by the unified path before this match")
        }
        DescribeCommand::CitedBy {
            target,
            cite_ref,
            format,
        } => match cite_ref {
            // The Define form (None), the rule cite-ref form (`R<n>`, US-B), and
            // the invariant cite-ref form (`I<n>.name`, US-C) are all unified
            // above; only a MALFORMED ref reaches here — the direct-Corpus oracle
            // owns the `invalid cite reference` error wording.
            Some(r) => run_describe_cited_by_ref(root, &target, &r, &format, out, err),
            None => unreachable!("describe cited-by (define form) is handled by the unified path"),
        },
        // The rule (`R<n>`) form is unified above; only a malformed ref reaches
        // here, where the oracle owns the `invalid rule reference` error wording.
        DescribeCommand::Cites {
            spec,
            cite_ref,
            format,
        } => run_describe_cites_ref(root, &spec, &cite_ref, &format, out, err),
        DescribeCommand::Status { .. } => {
            unreachable!("describe status is handled by the unified path before this match")
        }
        DescribeCommand::Graduate { .. } => {
            unreachable!("describe graduate is handled by the unified path before this match")
        }
        DescribeCommand::Component { .. } => {
            unreachable!("describe component is handled by the unified path before this match")
        }
        DescribeCommand::Domain { .. } => {
            unreachable!("describe domain is handled by the unified path before this match")
        }
        DescribeCommand::Attached { .. } => {
            unreachable!("describe attached is handled by the unified path before this match")
        }
        DescribeCommand::Governance { .. } => {
            unreachable!(
                "describe governance (text + json) is handled by the unified path before this match"
            )
        }
        DescribeCommand::GovernanceFor { path, all, format } => {
            // Only `--format json` reaches here; the text path is unified above.
            let path_str = path.as_deref().unwrap_or("");
            run_describe_governance_for(root, path_str, all, &format, out, err)
        }
        DescribeCommand::Constitution { .. } => {
            unreachable!("describe constitution is handled by the unified path before this match")
        }
    }
}

/// True iff a `describe` subcommand is on the unified GraphQL read path
/// (ADR-009 Lane U / U2). The deferred subcommands (see `dispatch_describe`)
/// return false and stay on the direct-Corpus path.
fn describe_is_routed(cmd: &DescribeCommand) -> bool {
    match cmd {
        DescribeCommand::Stats
        | DescribeCommand::Status { .. }
        | DescribeCommand::Component { .. }
        | DescribeCommand::Attached { .. } => true,
        // `inbound` is unified in ADR-009 Lane U / US-B (the `Cite.targetKind`/
        // `targetName` scalars make the `Cited by:` cite-kind label reproducible).
        DescribeCommand::Inbound { .. } => true,
        // The Define form (no cite-ref) is unified; the rule (`R<n>`) cite-ref
        // form is unified (US-B); the invariant (`I<n>.name`) cite-ref form is
        // unified in US-C via the `Invariant.citedBy` catalog field. A malformed
        // ref stays on the direct-Corpus oracle, which owns the error wording.
        DescribeCommand::CitedBy { cite_ref, .. } => match cite_ref {
            None => true,
            Some(r) => is_rule_cite_ref(r) || parse_invariant_cite_ref(r).is_some(),
        },
        // `cites <spec> <ref>` is always the rule (`R<n>`) namespace; unify it.
        DescribeCommand::Cites { cite_ref, .. } => is_rule_cite_ref(cite_ref),
        // `governance` is unified for both text and `--format json` (ADR-009
        // Lane U / US-A). `governance-for` json stays direct-Corpus.
        DescribeCommand::Governance { .. } => true,
        DescribeCommand::GovernanceFor { format, .. } => {
            matches!(format, OutputFormat::Text)
        }
        // `domain` is unified in ADR-009 Lane U / US-C (the `Domain.imports`/
        // `importers` catalog entries make the cross-domain edge lines
        // reproducible).
        DescribeCommand::Domain { .. } => true,
        // `constitution` is unified in ADR-009 Lane U / US-C: the
        // `ConstitutionTier.position`/`rules` (US-B) + `Constitution`
        // `enforcingDomains`/`unenforcedDomains` (US-C) fields supply the full
        // tier + per-domain compliance breakdown.
        DescribeCommand::Constitution { .. } => true,
        // `graduate` is unified in ADR-009 Lane U / US-D via a documented thin
        // pass-through resolver (`Query.graduate`): graduation needs the live
        // `Spec<Linked>` AST (it re-formats a mutated `SpecFile`), which the
        // pure-`Corpus` projection layer cannot reach, so the resolver pulls
        // the linked-spec map from the injected `GraduateContext` and delegates
        // to `mast_inspect::graduate_by_id`. In-process only — the `mast serve`
        // daemon does not inject the linked-spec context, matching the legacy
        // behaviour where `describe graduate` was never daemon-routed.
        DescribeCommand::Graduate { .. } => true,
    }
}

/// Parse a `describe cites|cited-by` cite-ref into a rule ID, returning `None`
/// when the ref is malformed OR addresses the invariant namespace (`I<n>.name`).
/// The `R<n>` rule form routes to the unified GraphQL `rule.{cites,citedBy}`
/// field; the `I<n>.name` form parses via [`parse_invariant_cite_ref`].
fn parse_rule_cite_ref(cite_ref: &str) -> Option<u32> {
    cite_ref.strip_prefix('R')?.parse::<u32>().ok()
}

/// Parse a `describe cited-by` invariant cite-ref of the form `I<n>.name` into
/// its `(inv_id, name)` pair. Returns `None` for any other shape (the rule form,
/// a bare `I<n>` with no name, an empty name, or a malformed number) — those
/// stay on the rule path or the direct-Corpus oracle. Mirrors the invariant arm
/// of `query::parse_cite_ref`. The `I<n>.name` form is the unified-path
/// namespace for `Invariant.citedBy` (ADR-009 Lane U / US-C).
fn parse_invariant_cite_ref(cite_ref: &str) -> Option<(u32, String)> {
    let rest = cite_ref.strip_prefix('I')?;
    let (num, name) = rest.split_once('.')?;
    let id: u32 = num.parse().ok()?;
    if name.is_empty() {
        return None;
    }
    Some((id, name.to_string()))
}

/// True iff the cite-ref is a well-formed rule reference (`R<n>`).
fn is_rule_cite_ref(cite_ref: &str) -> bool {
    parse_rule_cite_ref(cite_ref).is_some()
}

/// Dispatch a routed `describe` subcommand through the unified transport. The
/// caller has confirmed `describe_is_routed(cmd)`.
fn dispatch_describe_unified(
    cmd: &DescribeCommand,
    transport: &read_transport::ReadTransport,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    match cmd {
        DescribeCommand::Stats => run_describe_stats_unified(transport, out, err),
        DescribeCommand::Status { spec_ids } => {
            run_describe_status_unified(transport, spec_ids, out, err)
        }
        DescribeCommand::Inbound { spec_id } => {
            run_describe_inbound_unified(transport, spec_id, out, err)
        }
        // The Define form routes to the cited-by-define renderer; the rule
        // cite-ref form (`R<n>`) routes to the cite-pair renderer. The invariant
        // form never reaches here (describe_is_routed returns false for it).
        DescribeCommand::CitedBy {
            target,
            cite_ref,
            format,
        } => match cite_ref {
            None => run_describe_cited_by_unified(transport, target, out, err),
            Some(r) => match parse_rule_cite_ref(r) {
                Some(rule_id) => run_describe_cite_ref_unified(
                    transport,
                    CiteRefDir::CitedBy,
                    target,
                    rule_id,
                    matches!(format, OutputFormat::Json),
                    out,
                    err,
                ),
                // Not a rule ref → must be the invariant `I<n>.name` form
                // (describe_is_routed only routed it if one of the two parses).
                None => match parse_invariant_cite_ref(r) {
                    Some((inv_id, name)) => run_describe_invariant_cited_by_unified(
                        transport,
                        target,
                        inv_id,
                        &name,
                        matches!(format, OutputFormat::Json),
                        out,
                        err,
                    ),
                    None => unreachable!(
                        "describe cited-by malformed cite-ref is not routed; \
                         describe_is_routed returns false"
                    ),
                },
            },
        },
        DescribeCommand::Cites {
            spec,
            cite_ref,
            format,
        } => match parse_rule_cite_ref(cite_ref) {
            Some(rule_id) => run_describe_cite_ref_unified(
                transport,
                CiteRefDir::Cites,
                spec,
                rule_id,
                matches!(format, OutputFormat::Json),
                out,
                err,
            ),
            None => unreachable!(
                "describe cites with a malformed/invariant ref is not routed; \
                 describe_is_routed returns false"
            ),
        },
        DescribeCommand::Component { id } => {
            run_describe_component_unified(transport, id, out, err)
        }
        DescribeCommand::Attached { spec_id } => {
            run_describe_attached_unified(transport, spec_id, out, err)
        }
        DescribeCommand::Governance { domain_id, format } => run_describe_governance_unified(
            transport,
            domain_id,
            matches!(format, OutputFormat::Json),
            out,
            err,
        ),
        DescribeCommand::GovernanceFor { path, all, .. } => {
            run_describe_governance_for_unified(transport, path.as_deref(), *all, out, err)
        }
        DescribeCommand::Domain { id } => run_describe_domain_unified(transport, id, out, err),
        DescribeCommand::Graduate { spec_id, anchors } => {
            run_describe_graduate_unified(transport, spec_id, anchors, out, err)
        }
        DescribeCommand::Constitution { id, format } => run_describe_constitution_unified(
            transport,
            id,
            matches!(format, OutputFormat::Json),
            out,
            err,
        ),
    }
}

fn dispatch_agent(
    args: AgentArgs,
    out: &mut dyn Write,
    err: &mut dyn Write,
    inn: &mut dyn io::Read,
) -> i32 {
    match args.subcommand {
        AgentCommand::Init { dir, force } => {
            let dir_str = dir.as_deref().unwrap_or(".");
            run_init_claude(dir_str, force, out, err)
        }
        AgentCommand::Hook(hook_args) => dispatch_agent_hook(hook_args, out, err, inn),
    }
}

fn dispatch_agent_hook(
    args: AgentHookArgs,
    out: &mut dyn Write,
    err: &mut dyn Write,
    inn: &mut dyn io::Read,
) -> i32 {
    match args.subcommand {
        AgentHookCommand::Read => run_hook_block_mspec(HookOp::Read, inn, out, err),
        AgentHookCommand::Edit => run_hook_block_mspec(HookOp::Edit, inn, out, err),
    }
}

fn dispatch_cite(args: CiteArgs, root: &str, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    match args.subcommand {
        CiteCommand::Ack(ack) => {
            let rule = ack.rule.as_deref().unwrap_or("");
            let upstream = ack.upstream.as_deref().unwrap_or("");
            run_cite_ack(root, rule, ack.all, upstream, ack.check, out, err)
        }
        CiteCommand::List { rule } => run_cite_list(root, rule.as_deref().unwrap_or(""), out, err),
    }
}

fn dispatch_internal<H>(
    args: InternalArgs,
    schema_dump_handler: H,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32
where
    H: FnOnce(&mut dyn Write, &mut dyn Write) -> i32,
{
    match args.subcommand {
        InternalCommand::Debug { path } => internal::run_internal_debug(&path, out, err),
        InternalCommand::SchemaDump => schema_dump_handler(out, err),
    }
}
