//! `mast explain` — binary-embedded teaching reference.
//!
//! Foreign consumers get skills + the binary only; the most reliable channel
//! for reference text is the binary itself (pull-based, arrives exactly when
//! needed, never skimmed). `mast explain` serves two entry kinds:
//!
//! - **Finding codes** — every `FindingCode` in the `mast-lint-export`
//!   registry (`NAMED_CODES`, plus the `schema/*` sub-codes). The teaching
//!   entry DERIVES from the registry accessors (`as_str` / `hint` /
//!   `example` / `barrier`) so there is a single source of truth for the
//!   text that already exists there. Two axes the registry does NOT carry —
//!   per-code severity (set per emit site in `mast-lint`) and the remedy
//!   command line — are curated here. If the registry later grows
//!   `severity()` / `remedy()` accessors, delete the local tables and
//!   forward (noted as a follow-up unification in the shipping PR).
//! - **Topics** — six curated language-topic references (`pipe-blocks`,
//!   `placeholders`, `cites`, `graduation`, `statuses`, `file-kinds`), each
//!   a terse ≤40-line body verified against the binary's actual behavior.
//!
//! All forms accept `--format json`.

use mast_lint::{Barrier, FindingCode, NAMED_CODES};
use std::io::Write;
use std::str::FromStr;
use thiserror::Error;

/// Lookup failure for `mast explain <entry>`: the argument is neither a
/// registered finding code nor a curated topic. Rendered as a teaching
/// error that points back at the bare `mast explain` listing.
#[derive(Error, Debug, PartialEq, Eq)]
pub enum ExplainError {
    #[error(
        "unknown entry {entry:?} — not a finding code or a topic; \
         run `mast explain` (bare) to list every explainable entry, \
         or `mast explain {suggestion}` for the nearest topic"
    )]
    UnknownWithSuggestion { entry: String, suggestion: String },
    #[error(
        "unknown entry {entry:?} — not a finding code or a topic; \
         run `mast explain` (bare) to list every explainable entry \
         (finding codes are the bracketed word in lint output, e.g. \
         error[unresolved-reference])"
    )]
    Unknown { entry: String },
}

// ── severity (curated: the registry carries kind + barrier, not severity) ──

/// Severity class for a finding code. `Severity` in `mast-lint` is a
/// per-finding wire field set at each emit site, not a per-code registry
/// fact; this table mirrors the emit sites in `lint/src/*.rs`. `Varies`
/// covers the governance codes whose severity is modulated by
/// `compliance_severity_fn` (certified → error, pending → warning,
/// waived → info; draft constitutions cap at info).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SeverityClass {
    Error,
    Warning,
    Varies,
}

impl SeverityClass {
    fn as_str(self) -> &'static str {
        match self {
            SeverityClass::Error => "error",
            SeverityClass::Warning => "warning",
            SeverityClass::Varies => "varies",
        }
    }
}

/// Per-code severity, mirroring the emit sites in `lint/src/lib.rs`,
/// `lint/src/cite.rs`, and `lint/src/gov_verify.rs`. Default is `Error`
/// (the dominant tier); the warning set and the two modulated governance
/// codes are enumerated explicitly.
fn severity_of(code: &FindingCode) -> SeverityClass {
    match code {
        // Per-file warning tier (emitted via `warning_at_range`).
        FindingCode::UnknownExtensionField
        | FindingCode::OpenMarker
        | FindingCode::RationaleKey
        | FindingCode::NewSpecMissingOpenMarkers
        | FindingCode::ConditionalGivenSuggestWhen
        | FindingCode::MustWithStyleLanguage
        | FindingCode::GraduationReady
        | FindingCode::SuccessCriterionNotFalsifiable
        | FindingCode::StaleDesignHeader
        // Linker warning tier (LinkError { severity: Warning, .. }).
        | FindingCode::CiteStalePin
        | FindingCode::CiteNeedsReack
        | FindingCode::CiteDanglingPin
        | FindingCode::ComponentTypeUndeclared
        | FindingCode::CoverageGap
        | FindingCode::DefineShadowsImport
        | FindingCode::EdgeProofMethodNotFound
        | FindingCode::EdgeProofPathMissing
        | FindingCode::EdgeTypeUndeclared
        | FindingCode::EdgeUnproven
        | FindingCode::FileRefMethodNotFound
        | FindingCode::RefTargetOverlap
        | FindingCode::TargetConflict
        | FindingCode::UsesUnknownKind => SeverityClass::Warning,
        // Governance codes modulated by `compliance_severity_fn`.
        FindingCode::ComplianceViolation | FindingCode::StructuralConstraintViolation => {
            SeverityClass::Varies
        }
        _ => SeverityClass::Error,
    }
}

/// Human phrasing for the registry's `Barrier` (which gate the code holds).
fn barrier_text(b: Barrier) -> &'static str {
    match b {
        Barrier::Write => "write-gate (blocks `mast spec write/patch`)",
        Barrier::Link => "link-gate (corpus check: `mast lint check` / `mast lint ci`)",
        Barrier::Report => "report-only (surfaced, never gates)",
    }
}

fn barrier_word(b: Barrier) -> &'static str {
    match b {
        Barrier::Write => "write",
        Barrier::Link => "link",
        Barrier::Report => "report",
    }
}

// ── remedies (curated: the registry has hint + example, not commands) ──────

/// Exact remedy command line(s) for the codes where a specific command
/// sequence unblocks the author. Codes without a specific entry fall back
/// to [`DEFAULT_REMEDY`]. This text lives here (not in `lint/export`)
/// because that crate does not carry remedies today; unifying it into the
/// registry is a candidate follow-up.
fn remedy_of(code: &FindingCode) -> &'static str {
    match code {
        FindingCode::UnresolvedPlaceholder => {
            "add a Define entry for the term (`mast spec write <id>` with a Define block), or \
             remove the braces. For a regex like `{3,32}`: `{...}` always parses as a \
             placeholder (no escape) — pin the exact regex in a Define entry value (Define \
             values are not placeholder-parsed) and reference it as `{term}`. \
             See `mast explain placeholders`."
        }
        FindingCode::UnresolvedReference => {
            "for `{spec-id.term}`: add the source spec under `Depends on` (`<id> >= <n>`), \
             confirm the term exists in its Define block and is exported (Exports block, when \
             present, whitelists). For `{domain.Component}`: import it first with \
             `uses { component:<Name> } from <domain>`. See `mast explain placeholders`."
        }
        FindingCode::UndeclaredImport => {
            "the `Depends on` entry names a spec that is not in the corpus — fix the ID \
             (`mast list specs` to enumerate) or create it (`mast spec create <id>`)."
        }
        FindingCode::MissingRuleStatusChip => {
            "append a chip to the rule header: `[pending]` (unimplemented), \
             `[active $sym]` / `[amended $sym]` (anchored to code), or `[retired]`. \
             See `mast explain statuses`."
        }
        FindingCode::InvalidRuleStatus => {
            "rule chips accept only pending/active/amended/retired — `draft` and `queued` are \
             spec-level statuses. `mast spec patch <id> rule set-status <n> --status <chip>`."
        }
        FindingCode::NewRuleHasAnchors => {
            "either drop the `$sym` anchors from the `[pending]` chip, or graduate the rule: \
             `mast spec patch <id> rule set-status <n> --status active --anchor <sym>`."
        }
        FindingCode::ImplementedRuleMissingAnchor => {
            "bind an anchor: `mast spec patch <id> rule set-status <n> --status active \
             --anchor <sym>` where `<sym>` is a Targets/References $name (without the $)."
        }
        FindingCode::UndeclaredRuleAnchor => {
            "declare the anchor first: add `$<sym> @file=<path>#<Symbol>` under Targets (or \
             References), then re-run the rule patch."
        }
        FindingCode::NewSpecHasActiveRule => {
            "a pending/queued spec cannot carry [active] rules. Graduate through \
             `mast spec patch <id> rule set-status <n> --status active --anchor <sym>` — on a \
             pending spec that auto-flips the spec to active. A queued spec never auto-flips: \
             set its status to pending or active first. See `mast explain graduation`."
        }
        FindingCode::CiteMissingLock => {
            "acknowledge the citation to write the lock row: `mast cite ack <spec>.R<n>` \
             (or `mast cite ack --all`). See `mast explain cites`."
        }
        FindingCode::CiteStalePin => {
            "the upstream rule changed since the last ack. Review the upstream diff, update \
             your rule if the change affects it, then re-ack: `mast cite ack --upstream \
             <upstream-spec>.R<n>` (or `mast cite ack <your-spec>.R<n>`)."
        }
        FindingCode::CiteNeedsReack => {
            "the lock row uses an older hash-prefix version — re-ack: `mast cite ack --all`."
        }
        FindingCode::CiteDanglingPin => {
            "a mast.lock row has no matching Cites entry; any `mast cite ack` prunes dangling \
             rows automatically (`mast cite ack --all`)."
        }
        FindingCode::CiteUnknownTarget => {
            "the Cites entry names a spec or rule that does not exist — check with \
             `mast list rules --spec <target-spec>` and fix the `<spec>.R<n>` reference."
        }
        FindingCode::CiteInvariantNeedsName => {
            "cite invariants by their stable handle: `Cites <spec>.I<n>.<name>` — bare `I<n>` \
             numbers are renumbered by the formatter and make a fragile pin."
        }
        FindingCode::TargetConflict => {
            "two specs target the same file with no `Depends on` edge between them. Either add \
             the dependency edge to the downstream spec, or re-scope the Targets. Report-only: \
             it never gates."
        }
        FindingCode::RefTargetOverlap => {
            "one spec references a file another spec targets, with no `Depends on` edge. Add \
             the edge or adjust the References/Targets split. Report-only: it never gates."
        }
        FindingCode::StaleDesignHeader => {
            "the spec is active but still carries `design:`/`plan:` — remove it: \
             `mast spec patch <id> header remove design --confirm`."
        }
        FindingCode::DesignAnchorOnActiveRule => {
            "re-anchor the active rule to code: `mast spec patch <id> rule set-status <n> \
             --status active --anchor <code-sym>` where the symbol's @file= points at source, \
             not a *-design.md/-plan.md doc. See `mast explain graduation`."
        }
        FindingCode::GraduationReady => {
            "every rule is implemented but the spec status lags — graduation already flips the \
             spec automatically; if the status is still behind, patch it via a mask: \
             `printf '{\"status\":{\"set\":\"active\"}}' | mast spec patch <id> mask`."
        }
        FindingCode::ProseLineTooWide => {
            "wrap the prose (a `|` pipe block for multi-line values) or run \
             `mast lint fmt --write --wrap .`. Budget: `line_width` in mast.toml, default 180. \
             See `mast explain pipe-blocks`."
        }
        FindingCode::WeaselWord => {
            "state the behavior declaratively and measurably — the MUST/SHOULD/MAY prefix \
             already carries the obligation. Rewrite via `mast spec write <id>` or \
             `mast spec patch <id> rule update <n>`."
        }
        FindingCode::OpenMarker => {
            "decide the open value, fold the decision into the rule text, and delete the \
             `open:` line (`mast spec patch <id> rule update <n>`) before graduating."
        }
        FindingCode::MissingRule => {
            "active/amended specs need at least one `Rule R<n>` block — add one via \
             `mast spec patch <id> rule add`, or set the status back to draft/pending."
        }
        FindingCode::DuplicateSpecId => {
            "two files declare the same `spec:` value; spec ID must equal the filename — \
             rename or delete one (`mast spec delete <id> --confirm`)."
        }
        FindingCode::CycleDetected => {
            "the `Depends on` graph has a cycle — walk it with \
             `mast graph <id> --edge deps --direction out` and break one edge."
        }
        FindingCode::FileRefPathMissing => {
            "the `@file=` path does not exist on disk (paths are repo-root-relative) — fix the \
             path or create the file before anchoring to it."
        }
        FindingCode::NonAsciiContent => {
            "the corpus is ASCII-only ([0x09,0x0A,0x0D,0x20-0x7E]) — replace smart quotes, \
             em-dashes, and other non-ASCII bytes, then rewrite via `mast spec write <id>`."
        }
        FindingCode::EmptyBlock => {
            "a declared block has zero entries — add at least one entry or delete the block \
             header (`mast spec write <id>`)."
        }
        FindingCode::MarchSpecIdMismatch => {
            "a `.march` `spec:` value must equal the file basename — rename the file or edit \
             the header via `mast spec write <id>`."
        }
        _ => DEFAULT_REMEDY,
    }
}

const DEFAULT_REMEDY: &str = "edit the spec via `mast spec write <id>` (full body from stdin) or \
     `mast spec patch <id> rule|boundary|header|mask ...` (surgical), then re-run \
     `mast lint check .`. Write-gated codes block the write itself; link-gated codes \
     gate `mast lint ci .` after the write lands.";

// ── schema/* sub-codes ──────────────────────────────────────────────────────

/// Wire strings of the `schema/*` sub-codes (`mast-lint-schema`'s
/// `NAMED_SCHEMA_CODES`). The slice itself is not re-exported through
/// `mast-lint`, so the wire strings are pinned here and each entry is
/// verified by a unit test to round-trip through `FindingCode::from_str`
/// into `FindingCode::Schema(_)` — a removed code fails that test.
/// (Follow-up: re-export `NAMED_SCHEMA_CODES` and derive this list.)
const SCHEMA_WIRE_CODES: &[&str] = &[
    "schema/empty-element",
    "schema/empty-text",
    "schema/invalid-integer",
    "schema/invalid-enum",
    "schema/invalid-spec-ref",
    "schema/invalid-spec-constraint",
    "schema/no-extension",
    "schema/duplicate-field",
    "schema/core-key-collision",
    "schema/malformed-line",
    "schema/orphan-attribute",
    "schema/bad-indent",
    "schema/unknown-attribute",
    "schema/io-error",
    "schema/missing-type",
    "schema/unknown-type",
    "schema/missing-required",
    "schema/invalid-required",
    "schema/invalid-cardinality",
    "schema/missing-values",
    "schema/invalid-values",
    "schema/unexpected-values",
];

/// Every explainable finding code: the registry's `NAMED_CODES`, the
/// `schema/*` sub-codes, plus any emitted codes the registry slice does not
/// (yet) enumerate (today: `graduation-ready`, `cite/invariant-needs-name`).
/// The extras are appended only when absent so a future registry update
/// cannot double-list them.
fn all_codes() -> Vec<FindingCode> {
    let mut codes: Vec<FindingCode> = NAMED_CODES.to_vec();
    for extra in [
        FindingCode::GraduationReady,
        FindingCode::CiteInvariantNeedsName,
    ] {
        if !codes.contains(&extra) {
            codes.push(extra);
        }
    }
    for wire in SCHEMA_WIRE_CODES {
        if let Ok(code @ FindingCode::Schema(_)) = FindingCode::from_str(wire) {
            codes.push(code);
        }
    }
    codes.sort_by(|a, b| a.as_str().cmp(b.as_str()));
    codes
}

/// One-line summary for the bare listing, derived from the registry hint:
/// the first `;`/` -- `-delimited clause, truncated to `max` chars.
fn summary_of(code: &FindingCode, max: usize) -> String {
    let hint = code.hint().unwrap_or("(no registry hint yet)");
    let first = hint
        .split(';')
        .next()
        .unwrap_or(hint)
        .split(" -- ")
        .next()
        .unwrap_or(hint)
        .trim();
    if first.len() <= max {
        first.to_string()
    } else {
        let mut cut = max.saturating_sub(3);
        while cut > 0 && !first.is_char_boundary(cut) {
            cut -= 1;
        }
        format!("{}...", &first[..cut])
    }
}

// ── topics ──────────────────────────────────────────────────────────────────

struct Topic {
    name: &'static str,
    title: &'static str,
    summary: &'static str,
    body: &'static str,
}

/// The six curated topics. Every claim in a body was verified against the
/// built binary or the governing source before it was written (probe log in
/// the shipping PR). Bodies are hard-capped at 40 lines by a unit test.
const TOPICS: &[Topic] = &[
    Topic {
        name: "pipe-blocks",
        title: "Multi-line `|` pipe blocks and the split-only reflow",
        summary: "multi-line values: `| ` lines, verbatim content, split-only reflow at line_width (180)",
        body: "\
A `|` pipe block carries a multi-line value under a `key:` line — Define entries,
Boundary entries, and rule constraint values. Each content line starts with `| `
one indent level deeper than the `key:` line; a bare `|` line is a paragraph break.

  Define
    shape:
      | first authored line
      |
      | new paragraph

Content is verbatim: no escapes, and constraint values are NOT placeholder-scanned,
so regex literals like `[a-z]{3,32}` are safe inside a constraint's pipe block
(in Given/When/Then clause text they are not — see `mast explain placeholders`).
The mast/2 triple-quote `\"\"\"` form and 2/3-indent continuation lines are retired;
the parser rejects them with a teaching error.

Reflow is SPLIT-ONLY, budgeted by `line_width` in mast.toml (default 180):
  - authored line breaks and blank `|` paragraph separators within budget are
    preserved byte-for-byte — the formatter never joins short lines;
  - an over-budget line is split at word boundaries into consecutive `| ` lines;
  - the result is a fixed point: reformatting at the same width changes nothing.

Interaction with the write path:
  - `mast spec write` lands pipe bodies verbatim, even over-budget ones;
  - `mast lint fmt --check .` (and `mast lint ci .`) then reports fmt-drift with
    an expected/actual preview;
  - `mast lint fmt --write .` folds the over-budget lines in place.

Do not rely on interior column alignment surviving a corpus-wide fmt.",
    },
    Topic {
        name: "placeholders",
        title: "{placeholder} resolution: Define terms, uses-imports, dotted forms",
        summary: "{term} resolution order, dotted cross-spec/domain forms, the brace-quantifier trap",
        body: "\
`{...}` in Given/When/Then clause text and in `Invariant I<n>` bodies parses as a
placeholder — the same resolution applies to rules and invariants alike.
Resolution order (first match wins):
  1. reserved prefixes: `success.` / `invariant.` (constraint-key namespaces);
  2. `uses`-imported names: `uses { component:Api } from <domain>` makes `{Api}`
     valid in rule AND invariant bodies; the dotted `{<domain>.Api}` form also
     resolves via the import. Pick ONE form per component — mixing `{Api}` and
     `{<domain>.Api}` in the same spec leaves the dotted occurrence unresolved;
  3. the spec's own Define entries: `{term}`.

Cross-spec Define references are ALWAYS dotted: `{<spec-id>.term}` where the
prefix is the literal spec ID of a `Depends on` entry (`<id> >= <n>`); there is
no aliasing. The term must be visible: an Exports block whitelists which Define
entries importers may reference; no Exports block means all are visible.
Two traps:
  - an unqualified `{term}` naming an IMPORTED term fails per-file lint
    (unresolved-placeholder) even though the linker could resolve it — use the
    dotted form;
  - the dotted form never refers to the containing spec: `{<own-id>.term}` is
    unresolved — use the bare `{term}` for local Defines.

The brace-quantifier trap: `{...}` always parses as a placeholder, even inside
backticks, and there is no escape. A regex `[a-z]{3,32}` in clause text lints as
`unresolved placeholder: {3,32}` (the finding carries a teaching hint). Do NOT
weaken the regex — pin it in a Define entry value (Define values are not
placeholder-parsed) and reference `{term}`, or keep the literal in a constraint
value / pipe block, which is not placeholder-scanned.",
    },
    Topic {
        name: "cites",
        title: "Rule-to-rule citations and the mast.lock content pin",
        summary: "Cites line -> write -> `mast cite ack` -> lock row; drift warning; cite list states",
        body: "\
A `Cites <spec>.R<n>` line directly under a `Rule R<n> [...]` header pins this
rule to an upstream rule; invariants are citable too, but need the stable name
handle: `Cites <spec>.I<n>.<name>` (bare I<n> is rejected: cite/invariant-needs-name).

Lifecycle:
  1. author the Cites line and land it with a plain `mast spec write <id>` —
     the write is per-file-gated only, so it lands;
  2. `mast cite list` now shows the row as `missing-lock`, and
     `mast lint check .` errors with cite-missing-lock;
  3. `mast cite ack <spec>.R<n>` (or `--all`) computes a BLAKE3 hash of the cited
     rule's canonical body and writes the row to specs/mast.lock -> `fresh`;
  4. when the UPSTREAM rule's body later changes, the row turns `stale` and the
     linker emits the WARNING cite-stale-pin (`mast lint ci .` still exits 0);
  5. review the upstream change, adjust your rule if affected, then re-ack:
     `mast cite ack --upstream <upstream>.R<n>` (or ack your own rule / --all).

`mast cite list [spec.Rn]` states: fresh | stale | unknown | missing-lock.
Every ack also prunes lock rows whose citation no longer exists in any spec.

Escalation and CI:
  - `--strict` on `mast lint check` escalates warnings (incl. stale pins) to a
    failing exit; `--strict` is a no-op on `lint ci` / `lint fmt`;
  - `mast lint ci .` is the canonical CI gate (it runs the cite verify-phase);
    `mast cite ack --all --check` is a local pre-commit probe — exit non-zero
    only for error states (missing-lock/unknown), zero for stale.

Inspect the graph: `mast describe cites <spec> R<n>` (what a rule cites) and
`mast describe cited-by <spec> R<n>` (who cites it).",
    },
    Topic {
        name: "graduation",
        title: "Graduating rules: anchors, the auto-flip, and its suppressions",
        summary: "set-status ratchet, pending-spec auto-flip, mask/status suppression, queued never flips",
        body: "\
Graduate a rule when its implementation lands:
  mast spec patch <id> rule set-status <n> --status active --anchor <sym>
`<sym>` names a Targets/References `$name` (passed WITHOUT the `$`); --anchor repeats.

Anchor ratchet:
  - `[pending]` rules carry NO anchors; `[active]`/`[amended]` need at least one;
  - anchors must point at CODE. A rule anchored only to a `*-design.md`/`*-plan.md`
    target still lands at patch time, but the corpus gate then fails with the
    link-time ERROR design-anchor-on-active-rule (\"graduate to code anchor\") —
    re-anchor to a source `@file=` before shipping.

Auto-flip: graduating ANY rule to active on a `[pending]` spec flips
the spec itself to active in the same write — a pending spec cannot carry
[active] rules, so partial graduation would otherwise be unwritable. The flip is
printed (`spec status auto-flipped: pending -> active`); sibling `[pending]`
rules stay pending on the now-active spec, which is a legal state.

Suppressions:
  - masks: an explicit `status` field in `mast spec patch <id> mask` is
    authoritative and SUPPRESSES the auto-flip; a mask that pins status
    pending/queued while upserting an [active] rule fails validation;
  - queued NEVER auto-flips: a queued spec cannot carry [active] rules, so the
    set-status patch is rejected outright — move the spec to pending (or active)
    first. See `mast explain statuses`.

Expected follow-on warnings while later rules stay pending:
  - stale-design-header if the now-active spec still carries `design:`/`plan:`
    (remove: `mast spec patch <id> header remove design --confirm`);
  - graduation-ready when every rule is done but the spec status lags.
Check readiness corpus-wide with `mast describe status <id>` and
`mast spec read <id> --with-blocked-by`.",
    },
    Topic {
        name: "statuses",
        title: "Spec statuses vs rule chips",
        summary: "spec: draft/pending/queued/active/amended/retired; chips: pending/active/amended/retired",
        body: "\
SPEC-level `status:` values (six):
  draft    scaffolding; empty spec is fine (`spec create` default); no rule
           obligations.
  pending  authored, awaiting implementation; rules without `open:` markers draw
           an advisory warning; MUST NOT carry [active] rules (graduating one
           auto-flips the spec — see `mast explain graduation`).
  queued   agent-pickup signal: validates EXACTLY like pending but is a distinct,
           filterable value (`mast list specs --status queued`). A queued spec
           also cannot carry [active] rules — and it never auto-flips; a
           graduation patch against it is rejected.
  active   implemented; MUST declare at least one rule; still-pending rules are
           allowed, but a lingering `design:`/`plan:` header draws
           stale-design-header.
  amended  post-amendment active state; same obligations as active (the
           missing-rule completeness check fires on both).
  retired  kept for history; completeness checks do not apply.

RULE chips (four — `draft` and `queued` do NOT exist at rule level; clap rejects
them on `rule set-status` and the linter rejects them in spec text with
invalid-rule-status):
  [pending]           unimplemented; carries NO `$sym` anchors
                      (new-rule-has-anchors otherwise).
  [active $sym ...]   implemented; needs >=1 anchor declared in
                      References/Targets (implemented-rule-missing-anchor).
  [amended $sym ...]  changed after activation; same anchor rule as active.
  [retired]           dead rule kept for numbering stability; no anchors needed.

Invariant chips (`Invariant I<n>.name [status]`) use the same four-value set.
Set a chip: `mast spec patch <id> rule set-status <n> --status <chip> [--anchor <sym>]`.",
    },
    Topic {
        name: "file-kinds",
        title: "The three file kinds: .mspec / .march / .mtypes",
        summary: ".mspec feature specs, .march domains, one .mtypes vocabulary per project",
        body: "\
A mast corpus is one flat specs/ directory holding three file kinds; the kind is
inferred from the EXTENSION (there is no `lang:` header) and filename = spec ID.

  .mspec  (L7) feature/behavior spec — the default kind. `Rule R<n>` blocks with
          Given/When/Then and MUST/SHOULD/MAY constraints; References, Targets,
          Depends on, Exports, Define, Boundary preamble blocks; `Invariant I<n>`
          entries. One feature per file.
  .march  (L6) architecture — one DOMAIN per file: component declarations
          (`service Api` + `port:`/`expose:`/`composes:` attrs) and typed
          `Edges` between them (`edge e1: A -[Reads]-> B @file=...` — every edge
          needs a label and a proof or note).
  .mtypes (L5) vocabulary — the edge-type and component-type alphabet the .march
          files draw on (`EdgeTypes` / `ComponentTypes`). ONE per project;
          `mast spec init` seeds specs/vocabulary.mtypes.

Small projects often need only .mspec files.

Authoring flow:
  - scaffold: `mast spec create <id> --kind mspec|march|mtypes` (default mspec);
  - then `mast spec write <id> < body` — write infers the kind from the EXISTING
    file, so scaffold non-mspec kinds first (a brand-new id parses as .mspec);
  - surgical edits: `mast spec patch <id> header ...` works on all three kinds;
    `rule`/`boundary` are .mspec-only; `mask` covers .march/.mtypes structure.

Cross-layer wiring: a .mspec imports architecture entities with
`uses { component:<Name> } from <domain>` and references them as `{Name}`
placeholders; attachment is DERIVED from those imports
(`mast describe attached <spec-id>`), never declared by hand.
Explore: `mast list domains|components|edge-types|component-types` and
`mast graph <domain>.<Component> --edge connects`.",
    },
];

fn find_topic(name: &str) -> Option<&'static Topic> {
    TOPICS.iter().find(|t| t.name == name)
}

/// Nearest-topic suggestion for the unknown-entry teaching error: exact
/// prefix or containment match on topic names only (finding codes are too
/// numerous to fuzz cheaply and are usually copied verbatim from lint output).
fn suggest_topic(entry: &str) -> Option<&'static str> {
    let lower = entry.to_ascii_lowercase();
    fn common_prefix(a: &str, b: &str) -> usize {
        a.bytes().zip(b.bytes()).take_while(|(x, y)| x == y).count()
    }
    TOPICS
        .iter()
        .filter(|t| {
            lower.contains(t.name) || t.name.contains(&lower) || common_prefix(t.name, &lower) >= 4
        })
        .max_by_key(|t| common_prefix(t.name, &lower))
        .map(|t| t.name)
}

// ── rendering ───────────────────────────────────────────────────────────────

fn render_listing(json: bool, out: &mut dyn Write) -> i32 {
    let codes = all_codes();
    if json {
        let payload = serde_json::json!({
            "codes": codes.iter().map(|c| serde_json::json!({
                "code": c.as_str(),
                "severity": severity_of(c).as_str(),
                "barrier": barrier_word(c.barrier()),
                "summary": summary_of(c, usize::MAX),
            })).collect::<Vec<_>>(),
            "topics": TOPICS.iter().map(|t| serde_json::json!({
                "topic": t.name,
                "summary": t.summary,
            })).collect::<Vec<_>>(),
        });
        writeln!(
            out,
            "{}",
            serde_json::to_string(&payload).expect("static payload serializes")
        )
        .ok();
        return 0;
    }
    writeln!(
        out,
        "Finding codes ({}) -- `mast explain <code>` for the full teaching entry:\n",
        codes.len()
    )
    .ok();
    let width = codes.iter().map(|c| c.as_str().len()).max().unwrap_or(0);
    for c in &codes {
        writeln!(
            out,
            "  {:<w$}  {:<7}  {:<6}  {}",
            c.as_str(),
            severity_of(c).as_str(),
            barrier_word(c.barrier()),
            summary_of(c, 76),
            w = width,
        )
        .ok();
    }
    writeln!(
        out,
        "\nTopics ({}) -- `mast explain <topic>`:\n",
        TOPICS.len()
    )
    .ok();
    let twidth = TOPICS.iter().map(|t| t.name.len()).max().unwrap_or(0);
    for t in TOPICS {
        writeln!(out, "  {:<w$}  {}", t.name, t.summary, w = twidth).ok();
    }
    writeln!(
        out,
        "\nColumns: severity (error|warning|varies) and gate \
         (write = blocks spec write; link = gates lint check/ci; report = never gates)."
    )
    .ok();
    0
}

fn render_code(code: &FindingCode, json: bool, out: &mut dyn Write) -> i32 {
    let severity = severity_of(code);
    let barrier = code.barrier();
    let hint = code.hint();
    let example = code.example();
    let remedy = remedy_of(code);
    if json {
        let payload = serde_json::json!({
            "kind": "finding-code",
            "code": code.as_str(),
            "severity": severity.as_str(),
            "barrier": barrier_word(barrier),
            "hint": hint,
            "example": example,
            "remedy": remedy,
        });
        writeln!(
            out,
            "{}",
            serde_json::to_string(&payload).expect("static payload serializes")
        )
        .ok();
        return 0;
    }
    writeln!(out, "{} ({})", code.as_str(), severity.as_str()).ok();
    writeln!(out, "gate: {}", barrier_text(barrier)).ok();
    writeln!(out, "\nwhat it means / why it fires:").ok();
    match hint {
        Some(h) => {
            writeln!(out, "  {}", h).ok();
        }
        None => {
            writeln!(
                out,
                "  (no registry hint yet -- this code is still in the diagnostic-surface burndown)"
            )
            .ok();
        }
    }
    if let Some(e) = example {
        writeln!(out, "\nexample:").ok();
        for line in e.lines() {
            writeln!(out, "  {}", line).ok();
        }
    }
    writeln!(out, "\nremedy:").ok();
    writeln!(out, "  {}", remedy).ok();
    0
}

fn render_topic(topic: &Topic, json: bool, out: &mut dyn Write) -> i32 {
    if json {
        let payload = serde_json::json!({
            "kind": "topic",
            "topic": topic.name,
            "title": topic.title,
            "body": topic.body,
        });
        writeln!(
            out,
            "{}",
            serde_json::to_string(&payload).expect("static payload serializes")
        )
        .ok();
        return 0;
    }
    writeln!(out, "{} -- {}\n", topic.name, topic.title).ok();
    writeln!(out, "{}", topic.body).ok();
    0
}

/// Entry point for `mast explain [entry] [--format json]`.
///
/// - bare: list every finding code (with severity + gate + one-line summary)
///   and every curated topic;
/// - `<finding-code>`: the full teaching entry derived from the registry
///   (hint/example/barrier) plus the curated severity and remedy;
/// - `<topic>`: the curated reference body;
/// - anything else: a teaching error suggesting bare `mast explain`, exit 1.
pub fn run_explain(
    entry: Option<&str>,
    json: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let Some(entry) = entry else {
        return render_listing(json, out);
    };
    if let Some(topic) = find_topic(entry) {
        return render_topic(topic, json, out);
    }
    // `FromStr` on FindingCode is total: unknown strings round-trip through
    // `Unknown(...)`, which is exactly the "not a registered code" signal.
    match FindingCode::from_str(entry) {
        Ok(FindingCode::Unknown(_)) | Err(_) => {
            let e = match suggest_topic(entry) {
                Some(s) => ExplainError::UnknownWithSuggestion {
                    entry: entry.to_string(),
                    suggestion: s.to_string(),
                },
                None => ExplainError::Unknown {
                    entry: entry.to_string(),
                },
            };
            writeln!(err, "explain: error: {}", e).ok();
            1
        }
        Ok(code) => render_code(&code, json, out),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Curated topic bodies stay terse: hard cap of 40 lines each.
    #[test]
    fn topic_bodies_within_40_lines() {
        for t in TOPICS {
            let lines = t.body.lines().count();
            assert!(
                lines <= 40,
                "topic {:?} body is {} lines; the cap is 40",
                t.name,
                lines
            );
        }
    }

    /// Every pinned `schema/*` wire string must round-trip into
    /// `FindingCode::Schema(_)` — a schema code removed upstream fails here
    /// instead of silently vanishing from the listing.
    #[test]
    fn schema_wire_codes_round_trip() {
        for wire in SCHEMA_WIRE_CODES {
            let code = FindingCode::from_str(wire).expect("FromStr is total");
            assert!(
                matches!(code, FindingCode::Schema(_)),
                "{wire:?} no longer parses as a schema code"
            );
            assert_eq!(code.as_str(), *wire, "wire string must round-trip");
        }
    }

    /// The listing is registry-derived and deduplicated: every entry is
    /// unique and every non-schema registry code appears.
    #[test]
    fn listing_covers_registry_without_duplicates() {
        let codes = all_codes();
        let mut wires: Vec<&str> = codes.iter().map(|c| c.as_str()).collect();
        let before = wires.len();
        wires.sort_unstable();
        wires.dedup();
        assert_eq!(before, wires.len(), "listing contains duplicate codes");
        for c in NAMED_CODES {
            assert!(codes.contains(c), "registry code {:?} missing", c.as_str());
        }
    }

    /// Severity spot-checks against known emit sites: the write gate's most
    /// common error, a linker warning, and a modulated governance code.
    #[test]
    fn severity_table_spot_checks() {
        assert_eq!(
            severity_of(&FindingCode::UnresolvedPlaceholder),
            SeverityClass::Error
        );
        assert_eq!(
            severity_of(&FindingCode::TargetConflict),
            SeverityClass::Warning
        );
        assert_eq!(
            severity_of(&FindingCode::CiteStalePin),
            SeverityClass::Warning
        );
        assert_eq!(
            severity_of(&FindingCode::ComplianceViolation),
            SeverityClass::Varies
        );
    }
}
