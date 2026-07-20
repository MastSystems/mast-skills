#![forbid(unsafe_code)]
use serde::{Deserialize, Serialize};
use std::borrow::Borrow;

pub mod patch;

pub const CORE_HEADER_KEYS: &[&str] = &["lang", "spec", "title", "status", "version", "extends"];

/// Canonical list of normative prefixes recognised on constraints.
///
/// Ordered longest-first so that prefix-matching consumers (the parser; the
/// `mast context import` markdown classifier) accept `MUST NOT` and `SHOULD
/// NOT` before falling through to `MUST` / `SHOULD`. Single source of truth
/// per `agents-import` R3 (`shared_prefix_const`).
pub const NORMATIVE_PREFIXES: &[&str] = &["MUST NOT", "MUST", "SHOULD NOT", "SHOULD", "MAY"];

// ── SpecId / RuleId newtypes (M7 / synthesis-notes.md §1.1 + §2 Move 3 + §8.1) ─
//
// `SpecId(String)` and `RuleId(u32)` (inner fields private — reach them via
// `as_str()`/`into_inner()` and `get()`) exist to catch a real argument-swap
// bug class (rule_id and min_version are both `u32` at the type level pre-M7),
// and to make `HashMap<SpecId, _>` keys distinct from `HashMap<String, _>` so
// `corpus.specs_by_id.get(some_random_string)` can no longer happen. The
// private field is what makes the anti-swap guarantee load-bearing: callers
// cannot bypass the newtype by poking `.0`, matching `ComponentKind`.
//
// **§8.1 contract**: both newtypes are PERMISSIVE at construction. There is no
// parse-time validation. `SpecId::from("invalid id with spaces")` MUST succeed.
// Validation, when needed, lives in the lint validators, not the constructor.
// This mirrors the Direction/Lifecycle treatment in M1 and M6 — the parser
// must produce a partial AST on invalid input, so the typed wrapper can never
// reject a value it might be handed.
//
// JSON shape: `#[serde(transparent)]` so the wire emits a bare `"my_spec_id"`
// string (or bare integer for RuleId), not a `{"0": "my_spec_id"}` tuple-struct
// wrapper. This is byte-equal to Go's `type SpecID string` / `type RuleID
// uint32` shape — the Go side never marshals the wrapper, just the raw value.
//
// `Borrow<str>` impl on `SpecId` is the ergonomic load-bearing trick: it lets
// `HashMap<SpecId, _>::get(&str)` work without allocating a fresh `SpecId` for
// every lookup. Without it, every lookup site would need
// `map.get(&SpecId::from(s))` which is both verbose and an unnecessary alloc.

/// Spec identifier. Permissive constructor (§8.1) — accepts any String;
/// validation lives in lint validators (today, the schema-driven `spec-ref`
/// and `spec-constraint` checks), not at parse time.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SpecId(String);

impl SpecId {
    pub fn new(s: impl Into<String>) -> Self {
        Self(s.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Returns the inner String, consuming the wrapper.
    pub fn into_inner(self) -> String {
        self.0
    }
}

impl std::fmt::Display for SpecId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::str::FromStr for SpecId {
    type Err = std::convert::Infallible;
    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        Ok(SpecId(s.to_string()))
    }
}

impl AsRef<str> for SpecId {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl From<String> for SpecId {
    fn from(s: String) -> Self {
        SpecId(s)
    }
}

impl From<&str> for SpecId {
    fn from(s: &str) -> Self {
        SpecId(s.to_string())
    }
}

// Borrow<str> is the load-bearing impl: lets `HashMap<SpecId, V>::get(&str)`
// work without allocating a SpecId wrapper for the lookup. Required for byte-
// for-byte parity with the existing `HashMap<String, _>` lookup ergonomics.
impl Borrow<str> for SpecId {
    fn borrow(&self) -> &str {
        &self.0
    }
}

impl PartialEq<str> for SpecId {
    fn eq(&self, other: &str) -> bool {
        self.0 == other
    }
}

impl PartialEq<&str> for SpecId {
    fn eq(&self, other: &&str) -> bool {
        self.0 == *other
    }
}

impl PartialEq<String> for SpecId {
    fn eq(&self, other: &String) -> bool {
        &self.0 == other
    }
}

/// Rule identifier. Permissive constructor (§8.1) — accepts any u32; numeric
/// validation (e.g. "rule_id must be positive") lives in `check_rule_ids`, not
/// at construction time.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default, Serialize, Deserialize,
)]
#[serde(transparent)]
pub struct RuleId(u32);

impl RuleId {
    pub fn new(n: u32) -> Self {
        Self(n)
    }

    pub fn get(self) -> u32 {
        self.0
    }
}

impl std::fmt::Display for RuleId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl std::str::FromStr for RuleId {
    type Err = std::num::ParseIntError;
    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        s.parse::<u32>().map(RuleId)
    }
}

impl From<u32> for RuleId {
    fn from(n: u32) -> Self {
        RuleId(n)
    }
}

impl From<RuleId> for u32 {
    fn from(r: RuleId) -> u32 {
        r.0
    }
}

impl PartialEq<u32> for RuleId {
    fn eq(&self, other: &u32) -> bool {
        self.0 == *other
    }
}

/// A set of [`RuleId`]s, kept SORTED and DEDUPED behind a private field.
///
/// One representation for the cross-layer "set of rule ids" concept: the shared
/// `MarchEnforcementView::rule_id_sets()` projection (lang-ast), the lint-layer
/// governance index (`gov_verify::EnforcementRecord` / `MspecCertRecord`), and
/// the data plane (`store::DomainEnforcementRecord`) all carry this newtype
/// instead of the three primitive-obsessed shapes (`Vec<u32>`, `HashSet<u32>`)
/// they used before — `type-reflexes` R2 `success.rule_set_typed` and the
/// round-2 "one representation per cross-layer concept" candidate rule.
///
/// The inner [`RuleId`] vector is private (R9 `private_field`), so the only
/// construction door is [`RuleIdSet::from_iter`] / [`RuleIdSet::new`], which
/// sort and dedup. `RuleId` is carried internally; the value lowers to `u32`
/// ONLY at the serde/wire boundary via [`RuleIdSet::iter_u32`] (the
/// newtype-roundtrip rule). `Serialize` emits a JSON array of bare numbers,
/// byte-identical to the prior `Vec<u32>` wire shape (the vector is sorted, so
/// element order is deterministic).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RuleIdSet(Vec<RuleId>);

impl RuleIdSet {
    /// Build a sorted, deduped set from any iterator of [`RuleId`].
    pub fn new(ids: impl IntoIterator<Item = RuleId>) -> Self {
        let mut v: Vec<RuleId> = ids.into_iter().collect();
        v.sort_unstable();
        v.dedup();
        RuleIdSet(v)
    }

    /// True when `id` is a member.
    pub fn contains(&self, id: RuleId) -> bool {
        self.0.binary_search(&id).is_ok()
    }

    /// Iterate the members as [`RuleId`], in sorted order.
    pub fn iter(&self) -> impl Iterator<Item = RuleId> + '_ {
        self.0.iter().copied()
    }

    /// Iterate the members as bare `u32` — the wire/boundary lowering. Use this
    /// ONLY when crossing the serde or display boundary; carry [`RuleId`]
    /// internally everywhere else.
    pub fn iter_u32(&self) -> impl Iterator<Item = u32> + '_ {
        self.0.iter().map(|r| r.get())
    }

    /// True when the set holds no rule IDs.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Number of distinct rule IDs.
    pub fn len(&self) -> usize {
        self.0.len()
    }
}

impl FromIterator<RuleId> for RuleIdSet {
    fn from_iter<I: IntoIterator<Item = RuleId>>(iter: I) -> Self {
        RuleIdSet::new(iter)
    }
}

impl FromIterator<u32> for RuleIdSet {
    fn from_iter<I: IntoIterator<Item = u32>>(iter: I) -> Self {
        RuleIdSet::new(iter.into_iter().map(RuleId::new))
    }
}

impl Serialize for RuleIdSet {
    /// Emit a JSON array of bare numbers (the `u32` lowering), byte-identical to
    /// the prior `Vec<u32>` wire shape. The vector is sorted, so order is stable.
    fn serialize<Ser>(&self, serializer: Ser) -> std::result::Result<Ser::Ok, Ser::Error>
    where
        Ser: serde::Serializer,
    {
        use serde::ser::SerializeSeq;
        let mut seq = serializer.serialize_seq(Some(self.0.len()))?;
        for r in &self.0 {
            seq.serialize_element(&r.get())?;
        }
        seq.end()
    }
}

/// Extracts the canonical file path from a `@file=path[#Symbol|:Method]`
/// literal, stripping both fragment forms and any leading `./` segments.
///
/// The `./` stripping is what makes this canonical: corpus path-index keys
/// never carry a `./` prefix, and the linker compares ref/target paths by
/// exact byte equality for target-conflict and ref/target-overlap detection.
/// Without this normalization, `@file=./AGENTS.md` and `@file=AGENTS.md`
/// would produce distinct index keys and the cross-spec checks would miss
/// the conflict — the bug Copilot flagged on the first review round of
/// agents-import.
///
/// Returns a borrowed slice. A lone `.` (or `./`) collapses to an empty
/// string; the empty case is rare and the linker's `FileRefPath::Empty`
/// variant handles it explicitly. `..` segments pass through unchanged so
/// `FileRefPath::TraversesUp` continues to reject them.
pub fn file_ref_path(file_ref: &str) -> &str {
    let path = file_ref.strip_prefix("@file=").unwrap_or(file_ref);
    let path = if let Some(idx) = path.find('#') {
        &path[..idx]
    } else {
        path
    };
    let path = if let Some(idx) = path.find(':') {
        &path[..idx]
    } else {
        path
    };
    // Strip leading `./` segments iteratively so `./`, `././`, `./foo` all
    // canonicalize. A lone `.` collapses to empty.
    let mut path = path;
    while let Some(rest) = path.strip_prefix("./") {
        path = rest;
    }
    if path == "." {
        ""
    } else {
        path
    }
}

/// Extract the `#Symbol` or `:Method` fragment from a file reference,
/// returning `None` when no fragment is present.
///
/// Mirrors the fragment-stripping logic in [`file_ref_path`] in reverse:
/// `@file=path#Sym` → `Some("Sym")`, `@file=path:meth` → `Some("meth")`,
/// `@file=path` → `None`.
pub fn file_ref_fragment(file_ref: &str) -> Option<&str> {
    let path = file_ref.strip_prefix("@file=").unwrap_or(file_ref);
    // `#` takes priority (symbol fragment); `:` is a method fragment.
    if let Some(idx) = path.find('#') {
        let frag = &path[idx + 1..];
        if frag.is_empty() {
            None
        } else {
            Some(frag)
        }
    } else if let Some(idx) = path.find(':') {
        let frag = &path[idx + 1..];
        if frag.is_empty() {
            None
        } else {
            Some(frag)
        }
    } else {
        None
    }
}

pub fn is_core_header_key(key: &str) -> bool {
    CORE_HEADER_KEYS.contains(&key)
}

// ── Serialize derive policy (M3 / synthesis-notes.md §1.7) ──────────────────
//
// Every public type in this module derives `Serialize` so downstream consumers
// (M5 store/inspect, M19 TextRow trait pair) can call `serde_json::to_value`
// instead of hand-shaping JSON. **No JSON output of any existing subcommand
// changes in M3** — this milestone is purely additive: it makes the producer
// side capable of serialization without migrating any consumer.
//
// JSON shape choices, opinionated and documented:
//
//   * **camelCase field names everywhere.** Go's `lang/ast` package has no
//     `json:` tags and never marshals AST nodes (Go AST is internal-only;
//     `lang/debug/` emits S-expressions, not JSON). There is therefore no
//     pre-existing wire shape to mirror byte-for-byte. We pick camelCase for
//     stylistic consistency with the broader Rust ecosystem and stability
//     across the repo.
//   * **`Pos { line, col }`** → `{"line": N, "col": N}`.
//   * **`Direction`** is `#[serde(untagged)]` with per-variant `rename` so
//     that `In`/`Out`/`Unknown(s)` all serialize as a bare string (`"in"`,
//     `"out"`, or the raw unknown literal). This mirrors Go's `type
//     Direction string` shape from `lang/ast/ast.go:142`.
//   * **`SegmentKind`** is `#[serde(rename_all = "lowercase")]` so it
//     serializes as `"text"` / `"placeholder"` — matching Go's `type
//     SegmentKind string` constants at `lang/ast/ast.go:194-197`.
//
// Deferred to later milestones:
//   * M4: `Serialize` on `mast_lint::Result`, `LinkError`, schema types.
//   * M5: `Serialize` on `mast_store` records + `mast_inspect` outputs;
//     CLI hand-rolled JSON collapse.
//   * M19: `trait TextRow` paired with `Serialize` to collapse the 24+
//     `match fmt { Json => …, Text => … }` arms in CLI runners.

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pos {
    pub line: usize,
    pub col: usize,
}

/// `diagnostic-surface` R1 `range_type` (v2): the source extent that
/// `lint::Result.span` carries through to LSP `Range`. A named pair of
/// `start` and `end` [`Pos`] values where `end` points **one position
/// past the last character covered**, matching LSP `Range` exclusive-end
/// semantics so the projection at `diagnostic-surface` R4
/// `projection_only` is mechanical (no length-to-end computation).
///
/// `invariant.single_positional_vocabulary` makes this the only extent
/// type in the workspace: `Pos` is a point, `Range` is an extent, and no
/// third positional shape (e.g. `Pos + len`) is admitted. The historical
/// `lint::Span { line, col, len }` newtype is retired in lockstep.
///
/// Multi-line tokens (e.g. `PipeString`) span naturally:
/// `end.line > start.line` is the canonical multi-line shape.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Range {
    pub start: Pos,
    pub end: Pos,
}

impl Range {
    /// Constructs a zero-extent `Range` at `pos` (start == end). Used by
    /// emit sites that have a single [`Pos`] but no token extent — the
    /// editor renders a point anchor on the right line and column. As
    /// validators learn to thread token extents this fades into real
    /// non-zero ranges.
    pub fn point(pos: Pos) -> Self {
        Range {
            start: pos.clone(),
            end: pos,
        }
    }

    /// Constructs a `Range` from explicit `start` and `end`. The caller
    /// is responsible for `end >= start` — the type carries no source
    /// text to assert against.
    pub fn new(start: Pos, end: Pos) -> Self {
        Range { start, end }
    }

    /// True when `self` is the all-zero default (origin → origin) sentinel
    /// — i.e. the parser did not populate it and the node was hand-built or
    /// synthesized in-memory. Public companion to the internal
    /// `is_zero_range` helper used by `skip_serializing_if`; consumers (lint
    /// emit sites in particular) need this to decide between the
    /// `*_at_range` and point-anchor emit helpers per `diagnostic-surface`
    /// R1 `range_threading`.
    pub fn is_zero(&self) -> bool {
        is_zero_range(self)
    }
}

impl From<Pos> for Range {
    /// Ergonomic shorthand for [`Range::point`]; lets emit helpers pass
    /// a `Pos` where a `Range` is required during the migration from
    /// the v1 line-only Pos shape to the v2 extent-bearing Range.
    fn from(pos: Pos) -> Self {
        Range::point(pos)
    }
}

/// True when `r` is the all-zero default (origin → origin) sentinel. Used
/// as the `#[serde(skip_serializing_if = ...)]` predicate on the optional
/// `*_range: Range` companion fields the parser populates (e.g.
/// [`Rule::rule_id_range`], [`DefineEntry::name_range`],
/// [`HeaderField::key_range`]). Skipping the field when unset preserves
/// byte-identical JSON for callers that built AST nodes by hand without
/// supplying a token extent.
fn is_zero_range(r: &Range) -> bool {
    r.start.line == 0 && r.start.col == 0 && r.end.line == 0 && r.end.col == 0
}

/// Returns `true` when `b` is `false` — used as `skip_serializing_if`
/// predicate to omit the `multiline` field on the wire when it is the
/// default (`false`), preserving byte-identical JSON for existing
/// single-line header fields.
fn is_false(b: &bool) -> bool {
    !b
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HeaderField {
    pub key: String,
    pub value: String,
    pub pos: Pos,
    /// True when this field was originally written as a `|`-prefixed pipe
    /// block body (multiple `  | line` lines after a bare `key:` line).
    /// The formatter consults this field to re-emit the `| ` framing on
    /// round-trip so that `format(parse(format(x)))` is idempotent.
    /// Mirrors `DefineEntry.multiline` and `BoundaryEntry.multiline`.
    /// Set by the parser; never mutated downstream. Additive — defaults to
    /// `false` so existing single-line header fields round-trip byte-identically.
    #[serde(default, skip_serializing_if = "is_false")]
    pub multiline: bool,
    /// `diagnostic-surface` R1 (v2): source extent covering the header
    /// field's key identifier (e.g. the `lang` in `lang: mast/2`).
    /// Populated by the parser via `Parser::range_of(&key_tok)`;
    /// `Range::default()` when the node was synthesized in-memory.
    /// Consumed by `lint::Result.span` emitters for findings whose
    /// natural anchor is the header key (`DuplicateHeaderField`,
    /// `UnknownExtensionField`, `ExtensionKeyNotLowercase`).
    #[serde(default, skip_serializing_if = "is_zero_range")]
    pub key_range: Range,
}

/// Parsed `extends <id>[ >= N]` header clause.
///
/// `None` on `SpecFile.extends` means the header line was absent;
/// `Some(_)` means it was present. The optional `min_version` carries
/// the `>= N` constraint when written (`None` when the header is
/// `extends <id>` without a version clause).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExtendsClause {
    pub spec_id: SpecId,
    /// `None` when the source said `extends <id>` without `>= N`.
    pub min_version: Option<u32>,
    pub pos: Pos,
}

// ── Compliance block (mast/3 PR6 / gov-compliance R1) ──────────────────────
//
// The `Compliance <C>` block replaces the mast/2 top-level `certify-<C>:` /
// `pending-<C>:` / `waive-<C>:` header fields and the `.march` `enforces:`
// header. One block per constitution. The attribute payload is a SUM type so
// that several illegal states are *unrepresentable*
// (docs/TYPE_SYSTEMS_REFLEXES.md §1/§5 — make illegal states unrepresentable):
//
//   * "enforces on a `.mspec`" — the `MspecCertification` variant carries no
//     tier; it wraps a nested `MspecCert` sum.
//   * "certify: yes AND pending/waive on the same `.mspec` constitution" — the
//     `MspecCert::All` arm (`certified: yes`) holds no pending/waive fields at
//     all, so the combination cannot be written; per-rule pending/waive lives
//     only inside `MspecCert::PerRule`.
//   * "waive without a justification" — both `MarchEnforcement.waived` and
//     `MspecCert::PerRule.waived` pair each waived `RuleId` with a
//     *non-optional* `String` justification.

/// The per-rule certification states of an `.mspec` `Compliance` block.
///
/// A nested SUM type so that "certify: yes AND pending/waive" is
/// *unrepresentable* (docs/TYPE_SYSTEMS_REFLEXES.md §1):
/// - `All` — the `certified: yes` shorthand certifying every rule in the spec.
///   It carries NO pending/waive fields, so the combination cannot be written.
/// - `PerRule { .. }` — explicit per-rule states: a comma-separated `certified:`
///   list plus optional `pending:` and `waive:` lists. This is the
///   `MarchEnforcement` shape minus the `tier`. `waived` pairs each waived
///   `RuleId` with a NON-OPTIONAL justification (`gov-compliance` R4).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MspecCert {
    /// `certified: yes` — certify all rules; no per-rule pending/waive possible.
    All,
    /// Explicit per-rule certification states.
    PerRule {
        certified: Vec<RuleId>,
        pending: Vec<RuleId>,
        waived: Vec<(RuleId, String)>,
    },
}

impl Default for MspecCert {
    fn default() -> Self {
        MspecCert::PerRule {
            certified: Vec::new(),
            pending: Vec::new(),
            waived: Vec::new(),
        }
    }
}

/// The attribute payload of a [`ComplianceBlock`].
///
/// A SUM type: a `.mspec` behavioral spec certifies rules but never binds a
/// tier (`MspecCertification`); a `.march` domain binds a tier and carries
/// per-rule certification states (`MarchEnforcement`). The shape makes
/// "enforces on a `.mspec`" and "waive without justification" unrepresentable.
///
/// `Serialize` routes through [`ComplianceAttrWire`] so the JSON projection of
/// every existing certify-only `.mspec` block stays byte-identical: an `All`
/// arm emits `{"kind":"mspecCertification","certified":"yes"}` and a `PerRule`
/// with empty pending/waived emits
/// `{"kind":"mspecCertification","certified":{"rules":[..]}}`. The `pending` /
/// `waived` keys are emitted ONLY when non-empty.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(from = "ComplianceAttrWire")]
pub enum ComplianceAttr {
    /// `.mspec` behavioral spec: certify rules only (with optional per-rule
    /// pending/waive), never enforces a tier.
    MspecCertification(MspecCert),
    /// `.march` domain: binds a tier with per-rule states. `waived` pairs each
    /// rule with a NON-OPTIONAL justification — "waive without justification"
    /// is unrepresentable.
    MarchEnforcement {
        tier: String,
        certified: Vec<RuleId>,
        pending: Vec<RuleId>,
        waived: Vec<(RuleId, String)>,
    },
}

impl Default for ComplianceAttr {
    fn default() -> Self {
        ComplianceAttr::MspecCertification(MspecCert::default())
    }
}

// ── Wire adapter: preserve the pre-restructure JSON shape byte-identically ──
//
// Before the Option-B restructure, `MspecCertification` was a struct variant
// `{ certified: CertifyList }` where `CertifyList` was `Yes` (→ `"yes"`) or
// `Rules(v)` (→ `{"rules":[..]}`). The `ComplianceAttr` enum used
// `#[serde(tag = "kind", rename_all = "camelCase")]`, so the emitted shapes were:
//   * `{"kind":"mspecCertification","certified":"yes"}`
//   * `{"kind":"mspecCertification","certified":{"rules":[1,2]}}`
//   * `{"kind":"marchEnforcement","tier":"...","certified":[..],"pending":[..],"waived":[..]}`
// `ComplianceAttrWire` reproduces those bytes exactly. Per-rule `pending`/`waived`
// on a `.mspec` are NEW keys, emitted only when non-empty so the goldens for the
// (pending/waive-free) corpus do not move.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum CertifyListWire {
    /// Serializes as the bare string `"yes"`.
    Yes,
    /// Serializes as `{"rules":[..]}`.
    Rules(Vec<RuleId>),
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum ComplianceAttrWire {
    MspecCertification {
        certified: CertifyListWire,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pending: Vec<RuleId>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        waived: Vec<(RuleId, String)>,
    },
    MarchEnforcement {
        tier: String,
        certified: Vec<RuleId>,
        pending: Vec<RuleId>,
        waived: Vec<(RuleId, String)>,
    },
}

impl From<&ComplianceAttr> for ComplianceAttrWire {
    fn from(attr: &ComplianceAttr) -> Self {
        match attr {
            ComplianceAttr::MspecCertification(cert) => match cert {
                MspecCert::All => ComplianceAttrWire::MspecCertification {
                    certified: CertifyListWire::Yes,
                    pending: Vec::new(),
                    waived: Vec::new(),
                },
                MspecCert::PerRule {
                    certified,
                    pending,
                    waived,
                } => ComplianceAttrWire::MspecCertification {
                    certified: CertifyListWire::Rules(certified.clone()),
                    pending: pending.clone(),
                    waived: waived.clone(),
                },
            },
            ComplianceAttr::MarchEnforcement {
                tier,
                certified,
                pending,
                waived,
            } => ComplianceAttrWire::MarchEnforcement {
                tier: tier.clone(),
                certified: certified.clone(),
                pending: pending.clone(),
                waived: waived.clone(),
            },
        }
    }
}

impl Serialize for ComplianceAttr {
    fn serialize<S: serde::Serializer>(&self, ser: S) -> std::result::Result<S::Ok, S::Error> {
        ComplianceAttrWire::from(self).serialize(ser)
    }
}

// Reverse adapter: reconstruct the sum-typed payload from the wire shape.
// `CertifyListWire::Yes` → `MspecCert::All` (the `certified: yes` shorthand);
// `CertifyListWire::Rules(v)` → `MspecCert::PerRule { .. }`. Mirror of
// `From<&ComplianceAttr> for ComplianceAttrWire`.
impl From<ComplianceAttrWire> for ComplianceAttr {
    fn from(wire: ComplianceAttrWire) -> Self {
        match wire {
            ComplianceAttrWire::MspecCertification {
                certified,
                pending,
                waived,
            } => match certified {
                CertifyListWire::Yes => ComplianceAttr::MspecCertification(MspecCert::All),
                CertifyListWire::Rules(rules) => {
                    ComplianceAttr::MspecCertification(MspecCert::PerRule {
                        certified: rules,
                        pending,
                        waived,
                    })
                }
            },
            ComplianceAttrWire::MarchEnforcement {
                tier,
                certified,
                pending,
                waived,
            } => ComplianceAttr::MarchEnforcement {
                tier,
                certified,
                pending,
                waived,
            },
        }
    }
}

/// A single `Compliance <constitution>` block.
///
/// `constitution` is the constitution spec ID after the `Compliance` keyword.
/// `attr` is the sum-typed payload (variant selected by the presence of an
/// `enforces:` entry at parse time). `pos` anchors the `Compliance` keyword
/// line for error reporting.
#[derive(Clone, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComplianceBlock {
    pub constitution: String,
    pub attr: ComplianceAttr,
    pub pos: Pos,
}

/// Borrowed projection of a `Compliance <C>` block carrying the
/// `MarchEnforcement` variant: the constitution ID, the enforced tier, and the
/// three per-rule sets (as plain `u32` IDs).
///
/// This is the single shared shape the L6 (`.march`) and L7 (`.mspec`)
/// governance consumers map from when building enforcement records — it
/// replaces the legacy `certify-/pending-/waive-` header sourcing (since
/// removed). `MspecCertification` blocks have no tier and project to `None`.
#[derive(Debug, Clone)]
pub struct MarchEnforcementView<'a> {
    pub constitution_id: &'a str,
    pub tier: &'a str,
    pub certified: &'a [RuleId],
    pub pending: &'a [RuleId],
    pub waived: &'a [(RuleId, String)],
}

impl ComplianceBlock {
    /// Project a `MarchEnforcement` block into the shared
    /// [`MarchEnforcementView`]. Returns `None` for `MspecCertification` blocks
    /// (which bind no tier and flow through the per-spec certification path
    /// instead).
    pub fn as_march_enforcement(&self) -> Option<MarchEnforcementView<'_>> {
        match &self.attr {
            ComplianceAttr::MarchEnforcement {
                tier,
                certified,
                pending,
                waived,
            } => Some(MarchEnforcementView {
                constitution_id: &self.constitution,
                tier,
                certified,
                pending,
                waived,
            }),
            ComplianceAttr::MspecCertification(_) => None,
        }
    }
}

// ── Shared rule-id-set projection ───────────────────────────────────────────
//
// The three per-rule sets of a `MarchEnforcement` block, projected from the
// borrowed `RuleId` slices into owned `Vec<u32>` so both the data plane
// (`store::ingest_arch`) and the lint-layer governance index
// (`gov_verify::enforcement_record_from_block`) build enforcement records from
// ONE place. Before this projection lived here, each consumer re-spelled the
// same `.iter().map(|r| r.0).collect()` idiom (and the `|(r, _)|` form for the
// justification-paired `waived`), inviting drift.

/// The three per-rule ID sets of a `MarchEnforcement` `Compliance` block, each a
/// [`RuleIdSet`] carrying [`RuleId`] values. Justifications on `waived` are
/// dropped — callers building enforcement records only need the IDs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RuleIdSets {
    /// Rule IDs with a `certified:` declaration.
    pub certified: RuleIdSet,
    /// Rule IDs with an explicit `pending:` declaration.
    pub pending: RuleIdSet,
    /// Rule IDs with a `waive:` declaration (justification stripped).
    pub waived: RuleIdSet,
}

impl MarchEnforcementView<'_> {
    /// Project the three borrowed `RuleId` slices into owned [`RuleIdSet`]s.
    ///
    /// The single shared extraction used by `store::ingest_arch` and
    /// `lint::gov_verify::enforcement_record_from_block`. `RuleId` is carried
    /// through (no `.map(|r| r.0)` lowering); the value lowers to `u32` only at
    /// each consumer's serde/wire boundary.
    pub fn rule_id_sets(&self) -> RuleIdSets {
        RuleIdSets {
            certified: self.certified.iter().copied().collect(),
            pending: self.pending.iter().copied().collect(),
            waived: self.waived.iter().map(|(r, _)| *r).collect(),
        }
    }
}

// ── Shared compliance-state ADT ─────────────────────────────────────────────
//
// One total enum for "what is this rule's compliance status against a
// constitution", shared by the data plane (`store::ComplianceKind`, re-export
// alias) and the lint-layer linker (`lint::gov_verify::ComplianceState`,
// re-export alias). Before unification two parallel enums coexisted: store's
// 4-variant `ComplianceKind` (Certified/Pending/Waived/Unclaimed) and
// gov_verify's 3-variant `ComplianceState` that folded "uncertified" into
// `Pending` (its documented `default_pending` rule). The shared enum is the
// 4-variant total form; the lint consumer collapses `Unclaimed → Pending` at
// its boundary via [`ComplianceState::or_pending_default`], preserving its
// `gov-compliance invariant.default_pending` semantics, while the store/schema
// consumers keep `Unclaimed` distinct.
//
// docs/TYPE_SYSTEMS_REFLEXES.md §1: the four variants are the closed set of
// legal states; there is no "certified AND waived" product to mis-handle.

/// Compliance status of a single rule of a governed spec against a
/// constitution.
///
/// The canonical priority ladder (highest wins) is:
///
/// 1. **Waived** — the rule appears in the `waive:`/`waived` set.
/// 2. **Certified** — `certified: yes` (all-rules) OR the rule appears in the
///    per-rule `certified` set.
/// 3. **Pending** — the rule appears in an explicit `pending:` set.
/// 4. **Unclaimed** — no declaration covers this rule.
///
/// Note the ladder places `Waived` above `Certified`: an explicit waiver wins
/// even when the rule is also (redundantly) certified, matching the
/// lint-layer severity router (`gov-linker-verify` R20 step 1) and the store
/// per-rule resolver. Consumers that do not distinguish "pending" from
/// "unclaimed" map both to their default-pending state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComplianceState {
    /// The rule is certified (full `certified: yes` or listed in `certified`).
    Certified,
    /// The rule is explicitly pending.
    Pending,
    /// The rule is waived (overrides certification).
    Waived,
    /// No compliance declaration covers this rule.
    Unclaimed,
}

impl ComplianceState {
    /// Derive the canonical compliance state for `rule_id` from three rule-id
    /// sets plus a "certifies every rule" flag.
    ///
    /// `certifies_all` is the `certified: yes` (`MspecCert::All`) shorthand:
    /// when set, every rule not explicitly waived is `Certified`. The ladder is
    /// `waived > certified(all|set) > pending > unclaimed`.
    ///
    /// This is the SINGLE per-rule derivation; `Corpus::compliance_state` and
    /// the lint-layer `compliance_state_for_rule` both reduce to it. The three
    /// sets are [`RuleIdSet`]s — one representation per cross-layer concept, so
    /// no caller round-trips a `HashSet`/`Vec` to feed this function.
    pub fn derive(
        rule_id: RuleId,
        certifies_all: bool,
        certified: &RuleIdSet,
        pending: &RuleIdSet,
        waived: &RuleIdSet,
    ) -> ComplianceState {
        if waived.contains(rule_id) {
            ComplianceState::Waived
        } else if certifies_all || certified.contains(rule_id) {
            ComplianceState::Certified
        } else if pending.contains(rule_id) {
            ComplianceState::Pending
        } else {
            ComplianceState::Unclaimed
        }
    }

    /// Collapse `Unclaimed` into `Pending` for consumers (the lint linker
    /// verify phase) whose `default_pending` rule treats an undeclared rule as
    /// pending. `Certified`/`Pending`/`Waived` pass through unchanged.
    pub fn or_pending_default(self) -> ComplianceState {
        match self {
            ComplianceState::Unclaimed => ComplianceState::Pending,
            other => other,
        }
    }
}

// ── TierValue / TiersBlock / TierEntry (gov-constitution R4/R5) ─────────────
//
// The `Tiers` block is a preamble block added by `gov-constitution` for specs
// with `kind: constitution`. It contains a named list of tier entries where
// each entry maps a tier name to a structured `TierValue` enum (wildcard `R*`,
// explicit rule list, or additive tier-reference composition). The parser
// produces a `TierValue` variant at parse time; further semantic validation
// (rule-ID existence, monotonicity) is deferred to the linter per R12
// `tier_value_mini_grammar`.

/// The parsed value of a single tier entry in a `Tiers` block.
///
/// Three syntactic forms per gov-constitution R2:
/// - `Wildcard` -- `R*` expands to all rule IDs in the spec at lint time.
/// - `RuleList` -- explicit comma-separated rule IDs, e.g. `R1, R2, R4`.
/// - `Additive` -- extends a named tier with extra rules, e.g. `baseline + R7`.
///
/// **Wire format**: the custom `Serialize` impl emits the canonical source
/// string (e.g. `"R*"`, `"R1, R2"`, `"baseline + R7"`) so JSON output
/// byte-matches the pre-structured `value: String` shape.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TierValue {
    /// `R*` -- resolved at lint time to all rules in the owning spec.
    Wildcard,
    /// Explicit list of rule IDs (sorted ascending, de-duplicated by the parser).
    RuleList(Vec<u32>),
    /// Extends a named tier with additional rule IDs.
    /// `base_tier` is the name of a prior tier in the same `Tiers` block.
    /// `extra_rules` are sorted ascending and de-duplicated.
    Additive {
        base_tier: String,
        extra_rules: Vec<u32>,
    },
}

impl Default for TierValue {
    fn default() -> Self {
        TierValue::RuleList(Vec::new())
    }
}

impl TierValue {
    /// Render this value as its canonical source string.
    ///
    /// - `Wildcard` -> `"R*"`
    /// - `RuleList([1,2,4])` -> `"R1, R2, R4"`
    /// - `Additive { base_tier: "baseline", extra_rules: [7] }` -> `"baseline + R7"`
    pub fn to_source_string(&self) -> String {
        match self {
            TierValue::Wildcard => "R*".to_string(),
            TierValue::RuleList(ids) => ids
                .iter()
                .map(|id| format!("R{}", id))
                .collect::<Vec<_>>()
                .join(", "),
            TierValue::Additive {
                base_tier,
                extra_rules,
            } => {
                let extras = extra_rules
                    .iter()
                    .map(|id| format!("R{}", id))
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("{} + {}", base_tier, extras)
            }
        }
    }

    /// Parse a raw tier-value string into a `TierValue`.
    ///
    /// Returns `None` when the string does not conform to any of the three
    /// valid forms (`R*`, `R<n>, ...`, `<name> + R<n>, ...`). The parser
    /// calls this at parse time; `None` triggers a parse error and the
    /// entry is skipped (partial AST recovery per R9).
    pub fn parse(raw: &str) -> Option<TierValue> {
        let raw = raw.trim();
        if raw == "R*" {
            return Some(TierValue::Wildcard);
        }
        // Check for additive: "name + R1, R2"
        if let Some(plus_pos) = raw.find(" + ") {
            let base_tier = raw[..plus_pos].trim().to_string();
            if base_tier.is_empty() {
                return None;
            }
            let rest = &raw[plus_pos + 3..];
            let rules = Self::parse_rule_ids(rest)?;
            if rules.is_empty() {
                return None;
            }
            return Some(TierValue::Additive {
                base_tier,
                extra_rules: rules,
            });
        }
        // Otherwise explicit rule list: "R1, R2, R4"
        let rules = Self::parse_rule_ids(raw)?;
        if rules.is_empty() {
            return None;
        }
        Some(TierValue::RuleList(rules))
    }

    /// Parse a comma-separated list of `R<n>` rule IDs into a sorted,
    /// de-duplicated `Vec<u32>`. Returns `None` if any token fails to parse.
    ///
    /// Strict collection policy over the shared [`scan_rule_ids`] scanner:
    /// fail-closed on the first malformed token, then sort + dedup.
    fn parse_rule_ids(s: &str) -> Option<Vec<u32>> {
        let mut ids: Vec<u32> = scan_rule_ids(s).collect::<Result<Vec<u32>, &str>>().ok()?;
        ids.sort_unstable();
        ids.dedup();
        Some(ids)
    }

    /// Returns the rule IDs explicitly listed in this value (not including
    /// base-tier references or wildcard expansion).
    pub fn explicit_rule_ids(&self) -> &[u32] {
        match self {
            TierValue::Wildcard => &[],
            TierValue::RuleList(ids) => ids,
            TierValue::Additive { extra_rules, .. } => extra_rules,
        }
    }
}

impl std::fmt::Display for TierValue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.to_source_string())
    }
}

impl serde::Serialize for TierValue {
    fn serialize<S: serde::Serializer>(&self, ser: S) -> std::result::Result<S::Ok, S::Error> {
        // Wire-shape parity: emit the canonical source string so JSON output
        // matches the pre-structured `value: String` shape.
        ser.serialize_str(&self.to_source_string())
    }
}

// Reverse of the string-based `Serialize`: parse the canonical source string
// back through `TierValue::parse`. A string the parser would have rejected
// falls back to the default (`RuleList([])`) so deserialization is total —
// validation of malformed tier values lives in the linter, not here.
impl<'de> serde::Deserialize<'de> for TierValue {
    fn deserialize<D: serde::Deserializer<'de>>(de: D) -> std::result::Result<Self, D::Error> {
        let s = String::deserialize(de)?;
        Ok(TierValue::parse(&s).unwrap_or_default())
    }
}

/// AST node for the `Tiers` preamble block (`gov-constitution` R4 `struct`).
///
/// `None` on `SpecFile.tiers` means the block was absent; `Some` with an empty
/// vec means the keyword appeared but contained no entries (`R4 absent_representation`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TiersBlock {
    /// Tier entries in document order per `R5 document_order`.
    pub entries: Vec<TierEntry>,
    /// Position of the `Tiers` keyword line.
    pub pos: Pos,
}

/// AST node for a single line inside the `Tiers` block
/// (`gov-constitution` R5 `fields`).
///
/// `name` is the literal of the identifier before the colon;
/// `value` is the structured `TierValue` parsed from the text after the colon.
/// Further semantic validation (rule-ID existence, monotonicity) is deferred
/// to the linter per R12 `tier_value_mini_grammar`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TierEntry {
    /// Tier name literal from the source (e.g. `"baseline"`, `"advanced"`).
    pub name: String,
    /// Structured tier value parsed at parse time into one of `Wildcard`,
    /// `RuleList`, or `Additive`.
    pub value: TierValue,
    /// Source position of the IDENT token that opens this entry.
    pub pos: Pos,
}

/// Spec file (L7 `.mspec`) AST root.
///
/// Storage migration: the previous parallel `(value, was_set_bool)`
/// field pairs (`version` + `version_set`; the `extends_id` /
/// `extends_min_version` / `extends_has_version` / `extends_set` /
/// `extends_pos` quintuple; `exports_set` paired with `exports_pos`)
/// have been collapsed into `Option<T>` storage. The semantic shape
/// is `Option<T>`; the parser-implementation-convenience parallel
/// flags previously leaked from `lang/parser` into this data model.
///
/// Wire format (JSON via serde) is preserved byte-identical: the
/// `Serialize` impl routes through [`SpecFileWire`] which mirrors the
/// pre-migration field layout, so `versionSet`, `extendsHasVersion`,
/// `extendsSet`, `exportsSet`, the flat `extendsId` / `extendsMinVersion`
/// / `extendsPos`, and `exportsPos` all emit at the same byte positions
/// as before.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(from = "SpecFileWire")]
pub struct SpecFile {
    pub header_fields: Vec<HeaderField>,
    pub lang: String,
    pub spec_id: SpecId,
    pub spec_title: String,
    pub status: Lifecycle,
    /// `None` when the `version` header is absent; `Some(0)` when the
    /// header explicitly said `version 0`. Replaces the pre-migration
    /// `version: u32 + version_set: bool` parallel pair.
    pub version: Option<u32>,
    /// `None` when the `extends` header is absent; `Some(clause)` when
    /// it was present. The clause's own `min_version` is `None` when
    /// the source said `extends <id>` without a `>= N` suffix.
    /// Replaces the pre-migration `extends_id` / `extends_min_version` /
    /// `extends_has_version` / `extends_set` / `extends_pos` field quintuple.
    pub extends: Option<ExtendsClause>,
    pub references: Vec<RefEntry>,
    /// Line-level `uses { kind:name, ... } from <spec-id>` statements.
    /// Layer-agnostic cross-layer import mechanism modelled on
    /// programming-language imports (Python `from X import Y`,
    /// JavaScript `import { Y } from "x"`). Both layers
    /// (`.mspec` and `.march`) consume the same shape.
    pub uses: Vec<UsesStatement>,
    pub targets: Vec<RefEntry>,
    pub deps: Vec<Dependency>,
    pub exports: Vec<ExportEntry>,
    /// `Some(pos)` when the `Exports` block keyword was seen by the
    /// parser; `None` when the block was absent. Doubles as the
    /// "exports block was declared" signal — replaces the
    /// pre-migration `exports_set: bool` plus `exports_pos: Pos` pair.
    pub exports_pos: Option<Pos>,
    pub defines: Vec<DefineEntry>,
    pub boundary: Vec<BoundaryEntry>,
    /// `gov-constitution` R4 `spec_file_field`: `Some(block)` when the `Tiers`
    /// keyword was seen; `None` when absent. The presence check replaces the
    /// pre-pattern `tiers_set: bool` flag — `None` means absent, `Some` with
    /// an empty entry vec means the keyword appeared but had no entries.
    pub tiers: Option<TiersBlock>,
    pub rules: Vec<Rule>,
    /// mast/3 rules-section `Invariant I<n>[.name]` entries. Additive —
    /// defaults to empty, and is skipped on the wire when empty so existing
    /// JSON fixtures round-trip byte-identically.
    pub invariant_entries: Vec<Invariant>,
    /// mast/3 `Compliance <constitution>` blocks (PR6). Additive — defaults to
    /// empty and is skipped on the wire when empty so existing JSON fixtures
    /// round-trip byte-identically.
    pub compliance: Vec<ComplianceBlock>,
    // Source positions for error reporting (zero = absent/unknown).
    pub lang_pos: Pos,
    pub spec_id_pos: Pos,
    pub status_pos: Pos,
    pub version_pos: Pos,
    pub references_pos: Pos,
    pub targets_pos: Pos,
    pub depends_pos: Pos,
    pub define_pos: Pos,
    pub boundary_pos: Pos,
}

// Wire-format adapter: preserves the pre-migration JSON shape byte-identically.
// The `Serialize` impl on `SpecFile` is implemented via `From<SpecFile> for
// SpecFileWire` so that callers' JSON output continues to carry `versionSet`,
// `extendsHasVersion`, `extendsSet`, `exportsSet`, plus the flat
// `extendsId` / `extendsMinVersion` / `extendsPos` / `exportsPos` fields at
// the same byte positions as before the `Option<T>` storage migration.
//
// Verified pinned by `lang/ast/tests/serde_test.rs` (`spec_file_default_serializes`,
// `spec_file_with_payload_serializes`, `rule_default_includes_cites_fields`,
// `rule_with_payload_serializes`).
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SpecFileWire {
    header_fields: Vec<HeaderField>,
    lang: String,
    spec_id: SpecId,
    spec_title: String,
    status: Lifecycle,
    version: u32,
    version_set: bool,
    extends_id: SpecId,
    extends_min_version: u32,
    extends_has_version: bool,
    extends_set: bool,
    extends_pos: Pos,
    references: Vec<RefEntry>,
    uses: Vec<UsesStatement>,
    targets: Vec<RefEntry>,
    deps: Vec<Dependency>,
    exports: Vec<ExportEntry>,
    exports_set: bool,
    exports_pos: Pos,
    defines: Vec<DefineEntry>,
    boundary: Vec<BoundaryEntry>,
    /// `gov-constitution` R4: `None` when absent. Skipped on the wire when
    /// `None` so existing JSON consumers observe byte-identical output for
    /// specs without a `Tiers` block.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    tiers: Option<TiersBlock>,
    rules: Vec<Rule>,
    /// mast/3 rules-section invariants. Skipped on the wire when empty so
    /// existing JSON fixtures (and the `spec_file_default_serializes` canary)
    /// observe byte-identical output.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    invariant_entries: Vec<Invariant>,
    /// mast/3 `Compliance` blocks. Skipped on the wire when empty so existing
    /// JSON fixtures (and the `spec_file_default_serializes` canary) observe
    /// byte-identical output for specs without a `Compliance` block.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    compliance: Vec<ComplianceBlock>,
    lang_pos: Pos,
    spec_id_pos: Pos,
    status_pos: Pos,
    version_pos: Pos,
    references_pos: Pos,
    targets_pos: Pos,
    depends_pos: Pos,
    define_pos: Pos,
    boundary_pos: Pos,
}

impl From<SpecFile> for SpecFileWire {
    fn from(sf: SpecFile) -> Self {
        let (extends_id, extends_min_version, extends_has_version, extends_set, extends_pos) =
            match sf.extends {
                Some(c) => (
                    c.spec_id,
                    c.min_version.unwrap_or(0),
                    c.min_version.is_some(),
                    true,
                    c.pos,
                ),
                None => (SpecId::default(), 0, false, false, Pos::default()),
            };
        let (exports_set, exports_pos) = match sf.exports_pos {
            Some(p) => (true, p),
            None => (false, Pos::default()),
        };
        let (version, version_set) = match sf.version {
            Some(v) => (v, true),
            None => (0, false),
        };
        Self {
            header_fields: sf.header_fields,
            lang: sf.lang,
            spec_id: sf.spec_id,
            spec_title: sf.spec_title,
            status: sf.status,
            version,
            version_set,
            extends_id,
            extends_min_version,
            extends_has_version,
            extends_set,
            extends_pos,
            references: sf.references,
            uses: sf.uses,
            targets: sf.targets,
            deps: sf.deps,
            exports: sf.exports,
            exports_set,
            exports_pos,
            defines: sf.defines,
            boundary: sf.boundary,
            tiers: sf.tiers,
            rules: sf.rules,
            invariant_entries: sf.invariant_entries,
            compliance: sf.compliance,
            lang_pos: sf.lang_pos,
            spec_id_pos: sf.spec_id_pos,
            status_pos: sf.status_pos,
            version_pos: sf.version_pos,
            references_pos: sf.references_pos,
            targets_pos: sf.targets_pos,
            depends_pos: sf.depends_pos,
            define_pos: sf.define_pos,
            boundary_pos: sf.boundary_pos,
        }
    }
}

impl Serialize for SpecFile {
    fn serialize<S: serde::Serializer>(&self, ser: S) -> std::result::Result<S::Ok, S::Error> {
        SpecFileWire::from(self.clone()).serialize(ser)
    }
}

// Reverse wire adapter: reconstruct the `Option<T>` storage model from the
// flat `(value, was_set_bool)` wire pairs. Mirror of `From<SpecFile> for
// SpecFileWire` — `extends`/`exports_pos`/`version` are folded back from the
// `extendsSet`/`exportsSet`/`versionSet` flags plus their flat companions.
// This is the deserialize half of the format-stable round-trip: the
// position fields and defaults are reconstructed so `format_spec` re-emits
// identically.
impl From<SpecFileWire> for SpecFile {
    fn from(w: SpecFileWire) -> Self {
        let extends = if w.extends_set {
            Some(ExtendsClause {
                spec_id: w.extends_id,
                min_version: if w.extends_has_version {
                    Some(w.extends_min_version)
                } else {
                    None
                },
                pos: w.extends_pos,
            })
        } else {
            None
        };
        let exports_pos = if w.exports_set {
            Some(w.exports_pos)
        } else {
            None
        };
        let version = if w.version_set { Some(w.version) } else { None };
        SpecFile {
            header_fields: w.header_fields,
            lang: w.lang,
            spec_id: w.spec_id,
            spec_title: w.spec_title,
            status: w.status,
            version,
            extends,
            references: w.references,
            uses: w.uses,
            targets: w.targets,
            deps: w.deps,
            exports: w.exports,
            exports_pos,
            defines: w.defines,
            boundary: w.boundary,
            tiers: w.tiers,
            rules: w.rules,
            invariant_entries: w.invariant_entries,
            compliance: w.compliance,
            lang_pos: w.lang_pos,
            spec_id_pos: w.spec_id_pos,
            status_pos: w.status_pos,
            version_pos: w.version_pos,
            references_pos: w.references_pos,
            targets_pos: w.targets_pos,
            depends_pos: w.depends_pos,
            define_pos: w.define_pos,
            boundary_pos: w.boundary_pos,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnchorKind {
    #[default]
    Code,
    Design,
    Plan,
    Context,
    Skill,
    Doc,
}

impl AnchorKind {
    pub fn as_str(self) -> &'static str {
        match self {
            AnchorKind::Code => "code",
            AnchorKind::Design => "design",
            AnchorKind::Plan => "plan",
            AnchorKind::Context => "context",
            AnchorKind::Skill => "skill",
            AnchorKind::Doc => "doc",
        }
    }

    pub fn blocks_graduation(self) -> bool {
        matches!(self, AnchorKind::Design | AnchorKind::Plan)
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RefEntry {
    pub symbol: String,
    pub file_ref: String,
    pub method: String,
    pub anchor_kind: AnchorKind,
    pub pos: Pos,
    /// `diagnostic-surface` R1 (v2): source extent covering the `$symbol`
    /// token that opens this References / Targets entry. Populated by the
    /// parser via `Parser::range_of(&name_tok)`; `Range::default()` when
    /// the node was synthesized in-memory. Consumed by `lint::Result.span`
    /// emitters for findings whose natural anchor is the symbol name
    /// (`DuplicateSymbol`, `TargetConflict`, `RefTargetOverlap`).
    #[serde(default, skip_serializing_if = "is_zero_range")]
    pub symbol_range: Range,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Dependency {
    pub spec_id: SpecId,
    pub min_version: u32,
    pub pos: Pos,
    /// `diagnostic-surface` R1 (v2): source extent covering the spec-id
    /// token in a `Depends on` entry (e.g. the `core` in
    /// `core >= 2`). Populated by the parser via
    /// `Parser::range_of(&id_tok)`; `Range::default()` when the node
    /// was synthesized in-memory. Consumed by `lint::Result.span`
    /// emitters for findings whose natural anchor is the depended-on
    /// spec id (`MissingDependency`, `VersionMismatch`).
    #[serde(default, skip_serializing_if = "is_zero_range")]
    pub spec_id_range: Range,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportEntry {
    pub name: String,
    pub pos: Pos,
    /// `diagnostic-surface` R1 (v2): source extent covering the export
    /// name token (e.g. the `Token` in an `Exports` block line).
    /// Populated by the parser via `Parser::range_of(&name_tok)`;
    /// `Range::default()` when the node was synthesized in-memory.
    /// Consumed by `lint::Result.span` emitters for findings whose
    /// natural anchor is the exported name (`ExportNotDefined`).
    #[serde(default, skip_serializing_if = "is_zero_range")]
    pub name_range: Range,
}

/// Closed-sum representation of a prose value (lang-ast R12 / lang-sci R10).
///
/// Every Define, Boundary, and multiline Constraint value is either a single
/// inline line or a `|`-prefixed pipe block whose lines are joined by `\n`.
/// Continuation-line appending is retired in mast/3; this enum makes the two
/// legal shapes unrepresentable as anything else (compile-fail exhaustiveness).
///
/// Consumers pattern-match:
///
/// ```rust,ignore
/// match entry.prose_value() {
///     ProseValue::Inline(s)    => { /* single line */ }
///     ProseValue::PipeBlock(s) => { /* multi-line body, lines joined by \n */ }
/// }
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProseValue<'a> {
    /// A single-line value written inline after `key: `.
    Inline(&'a str),
    /// A pipe-block value, body with lines joined by `\n` (framing `| ` stripped).
    PipeBlock(&'a str),
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DefineEntry {
    pub name: String,
    pub value: String,
    pub pos: Pos,
    /// True when this entry was originally written as a `| block` body. The
    /// formatter consults this field to re-emit the pipe block markers verbatim
    /// so that `format(parse(format(x)))` round-trips. Mirrors
    /// `Constraint.multiline`. Set by the parser; never mutated downstream.
    pub multiline: bool,
    /// `diagnostic-surface` R1 (v2): source extent covering the Define
    /// entry's name identifier (e.g. the `term_a` in
    /// `term_a: description`). Populated by the parser via
    /// `Parser::range_of(&name_tok)`; `Range::default()` when the node
    /// was synthesized in-memory. Consumed by `lint::Result.span`
    /// emitters for findings whose natural anchor is the define name
    /// (`DuplicateDefine`, `DefineUsesFileRef`, `DefineShadowsImport`).
    #[serde(default, skip_serializing_if = "is_zero_range")]
    pub name_range: Range,
}

impl DefineEntry {
    /// Return the value as a typed [`ProseValue`] (lang-ast R12): `Inline`
    /// when `multiline == false`, `PipeBlock` when `multiline == true`.
    /// Callers that match exhaustively will be forced to handle both cases
    /// by the compiler when a third variant is ever added.
    pub fn prose_value(&self) -> ProseValue<'_> {
        if self.multiline {
            ProseValue::PipeBlock(&self.value)
        } else {
            ProseValue::Inline(&self.value)
        }
    }
}

// `Direction` is serialized as the raw literal — `"in"`, `"out"`, or the bad
// literal verbatim — to match Go's `type Direction string` (lang/ast/ast.go:142).
// We implement `Serialize` by hand (rather than deriving) because
// `#[serde(untagged)]` would emit `null` for the unit variants and `derive`
// alone won't collapse three variants to a single bare string. The custom
// impl simply forwards `as_str()` to the serializer, producing a JSON
// string literal in every case.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Direction {
    #[default]
    In,
    Out,
    /// Preserves the raw literal when the parser sees a non-`in`/`out` token.
    /// Required because the parser must produce a partial AST on invalid input,
    /// and the lint validator (`check_boundary_directions`) needs the bad
    /// literal to emit a finding matching Go's `validDirections[b.Direction]`
    /// behavior. See `synthesis-notes.md` §8.1.
    Unknown(String),
}

impl serde::Serialize for Direction {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(self.as_str())
    }
}

// Reverse of the bare-string `Serialize`: route the literal back through
// `from_literal` so `"in"`/`"out"` map to the typed variants and any other
// string is preserved verbatim in `Unknown(s)` (the §8.1 partial-AST escape
// hatch). Total — every string deserializes.
impl<'de> serde::Deserialize<'de> for Direction {
    fn deserialize<D: serde::Deserializer<'de>>(de: D) -> Result<Self, D::Error> {
        let s = String::deserialize(de)?;
        Ok(Direction::from_literal(&s))
    }
}

impl Direction {
    /// Returns the raw direction literal as it appeared in source (or as it
    /// would be rendered by the formatter). Mirrors Go's `string(d)` cast on
    /// `type Direction string`.
    pub fn as_str(&self) -> &str {
        match self {
            Direction::In => "in",
            Direction::Out => "out",
            Direction::Unknown(s) => s.as_str(),
        }
    }

    /// Constructs a Direction from a raw token literal. Maps the two known
    /// values to their typed variants; everything else is preserved in
    /// `Unknown(literal)` so the linter can flag it.
    pub fn from_literal(s: &str) -> Direction {
        match s {
            "in" => Direction::In,
            "out" => Direction::Out,
            other => Direction::Unknown(other.to_string()),
        }
    }
}

// ── Lifecycle (M6 / synthesis-notes.md §1.1 + §8.1) ────────────────────────
//
// Status field shared by `SpecFile.status` and `Rule.rule_status`. The closed
// set of valid spec statuses (per the immutable core schema at
// `lint/schema/src/lib.rs:113-118`) is `{draft, new, active, amended, retired}`,
// plus the empty/unset case. The §8.1 amendment requires `Unknown(String)` so
// the parser preserves bad literals on invalid input — the lint validator
// (`check_header_fields` for spec status, `check_rule_status` for rule status)
// emits a finding from the preserved literal.
//
// Variant declaration order is alphabetical, matching:
//   * Go's `encoding/json.Marshal` of `map[string]int` (sorts keys
//     lexicographically), so `mast query stats --format json` keys come out
//     `active < amended < draft < new < retired` regardless of HashMap
//     iteration order.
//   * The existing `serialize_status_map` in `mast_store` which sorts keys
//     by string for byte parity.
//
// Serialization shape: `Display` produces the bare lowercased literal —
// `Unset → ""`, `Active → "active"`, `Amended → "amended"`, `Draft → "draft"`,
// `Pending → "pending"`, `Retired → "retired"`, `Unknown(s) → s.clone()`. The custom
// `Serialize` impl forwards to `Display` so JSON emits `"active"` (a bare
// string), matching Go's `type Status string` shape at `lang/ast/ast.go`.
//
// Why `Unset` is empty-string (not `null`): Go's parser sets `spec.Status` to
// `""` when the header is missing or empty. The custom serializer emits `""`
// to byte-match Go's default-zero behavior on the wire.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Lifecycle {
    /// Empty / not declared. Matches Go's zero-value `""`.
    #[default]
    Unset,
    Active,
    Amended,
    Draft,
    Pending,
    Queued,
    Retired,
    /// Preserves the raw literal when the parser sees a non-known value.
    /// Required because the parser must produce a partial AST on invalid
    /// input, and the lint validator needs the bad literal to emit a finding
    /// matching Go's `validStatuses[spec.Status]` behavior.
    /// See `synthesis-notes.md` §8.1.
    Unknown(String),
}

impl Lifecycle {
    /// Returns the raw status literal as it appeared in source (or as it
    /// would be rendered by the formatter). Mirrors Go's `string(s)` cast on
    /// `type Status string`. `Unset` returns `""` to match Go's zero value.
    pub fn as_str(&self) -> &str {
        match self {
            Lifecycle::Unset => "",
            Lifecycle::Active => "active",
            Lifecycle::Amended => "amended",
            Lifecycle::Draft => "draft",
            Lifecycle::Pending => "pending",
            Lifecycle::Queued => "queued",
            Lifecycle::Retired => "retired",
            Lifecycle::Unknown(s) => s.as_str(),
        }
    }

    /// Constructs a Lifecycle from a raw token literal. Maps the closed set of
    /// known values to their typed variants; the empty string is Unset;
    /// everything else is preserved in `Unknown(literal)` so the linter can
    /// flag it. Mirrors the §8.1 contract documented for `Direction`.
    pub fn from_literal(s: &str) -> Lifecycle {
        match s {
            "" => Lifecycle::Unset,
            "active" => Lifecycle::Active,
            "amended" => Lifecycle::Amended,
            "draft" => Lifecycle::Draft,
            "pending" => Lifecycle::Pending,
            "queued" => Lifecycle::Queued,
            "retired" => Lifecycle::Retired,
            other => Lifecycle::Unknown(other.to_string()),
        }
    }

    /// True when this status is one of the closed-set valid values OR Unset.
    /// `Unknown(_)` is the only invalid case. Used by the lint validator.
    pub fn is_known(&self) -> bool {
        !matches!(self, Lifecycle::Unknown(_))
    }
}

impl std::fmt::Display for Lifecycle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl std::str::FromStr for Lifecycle {
    type Err = std::convert::Infallible;
    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        Ok(Lifecycle::from_literal(s))
    }
}

impl serde::Serialize for Lifecycle {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(self.as_str())
    }
}

// Reverse of the bare-string `Serialize`: route the literal back through
// `from_literal` so the closed status set maps to typed variants, `""` maps
// to `Unset`, and any other string is preserved in `Unknown(s)` (§8.1).
// Total — every string deserializes.
impl<'de> serde::Deserialize<'de> for Lifecycle {
    fn deserialize<D: serde::Deserializer<'de>>(de: D) -> Result<Self, D::Error> {
        let s = String::deserialize(de)?;
        Ok(Lifecycle::from_literal(&s))
    }
}

// Convenience: any `String` produced from a parser literal can become a
// Lifecycle. Equivalent to `Lifecycle::from_literal(&s)`.
impl From<String> for Lifecycle {
    fn from(s: String) -> Self {
        Lifecycle::from_literal(&s)
    }
}

impl From<&str> for Lifecycle {
    fn from(s: &str) -> Self {
        Lifecycle::from_literal(s)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BoundaryEntry {
    pub direction: Direction,
    pub text: String,
    pub pos: Pos,
    /// True when this entry was originally written as a `| block` body. The
    /// formatter consults this field to re-emit the pipe block markers verbatim
    /// so that `format(parse(format(x)))` round-trips. Mirrors
    /// `Constraint.multiline`. Set by the parser; never mutated downstream.
    pub multiline: bool,
    /// `diagnostic-surface` R1 (v2): source extent covering this boundary
    /// entry's direction token (the `in` or `out` literal). Populated by
    /// the parser via `Parser::range_of(&dir_tok)`; `Range::default()`
    /// when the node was synthesized in-memory. Consumed by
    /// `lint::Result.span` emitters for findings whose natural anchor is
    /// the boundary direction (`InvalidBoundaryDirection`).
    #[serde(default, skip_serializing_if = "is_zero_range")]
    pub entry_range: Range,
}

impl Default for BoundaryEntry {
    fn default() -> Self {
        BoundaryEntry {
            direction: Direction::In,
            text: String::new(),
            pos: Pos::default(),
            multiline: false,
            entry_range: Range::default(),
        }
    }
}

impl BoundaryEntry {
    /// Return the value as a typed [`ProseValue`] (lang-ast R12).
    pub fn prose_value(&self) -> ProseValue<'_> {
        if self.multiline {
            ProseValue::PipeBlock(&self.text)
        } else {
            ProseValue::Inline(&self.text)
        }
    }
}

/// mast/3 Phase 4b: a `.march`-layer binding appearing inside a rule's
/// status chip alongside (or instead of) `$file` anchors.
///
/// The grammar's `binding` production is `"$" identifier | component_ref`,
/// where `component_ref = identifier "." identifier [ "." identifier ]`.
/// A bare `$file` anchor stays in [`Rule::anchors`] (a `Vec<String>`) for
/// byte-identical wire compatibility; the richer L6-layer references land
/// here so consumers can tell a file path from a component/port/edge ref.
///
/// The two non-file shapes are kept distinct ([`ComponentBinding`] vs.
/// [`EdgeBinding`]) because they resolve through different `.march`
/// entities — a component (with optional port) vs. a named edge. The
/// parser cannot always tell them apart syntactically (`store.Corpus` is
/// a 2-segment component ref; `store.e1` is a 2-segment edge ref), so the
/// disambiguation is deferred to the linker which consults the imported
/// domain's `.march`. The parser therefore models every 2-segment ref as
/// a [`RuleBinding::Component`] with `port = None`; a 3-segment ref is
/// unambiguously `Component.port`. The linker reclassifies a 2-segment
/// ref that matches an edge id rather than a component name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum RuleBinding {
    /// `domain.Component` or `domain.Component.port` — a reference to an
    /// L6 component, optionally narrowed to one of its ports.
    Component(ComponentBinding),
    /// `domain.edge_id` — a reference to a named edge (connection) in the
    /// domain's `.march`. Produced only by the linker's reclassification
    /// pass; the parser never emits this variant directly (it cannot
    /// distinguish a 2-segment edge ref from a 2-segment component ref).
    Edge(EdgeBinding),
}

/// `domain.Component[.port]` rule-chip binding payload.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComponentBinding {
    /// The domain id (first dotted segment) — the `.march` file / domain
    /// that owns the component. Matched against `uses { component:X } from
    /// <domain>` imports by the linker.
    pub domain: String,
    /// The component name (second dotted segment).
    pub component: String,
    /// The optional port name (third dotted segment); `None` for a bare
    /// `domain.Component` ref.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port: Option<String>,
    /// Source position of the binding's opening token (the `domain.Component`
    /// IDENT). `Pos::default()` for in-memory synthesized rules.
    #[serde(skip)]
    pub pos: Pos,
}

/// `domain.edge_id` rule-chip binding payload.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EdgeBinding {
    /// The domain id (first dotted segment).
    pub domain: String,
    /// The named edge id (second dotted segment).
    pub edge: String,
    /// Source position of the binding's opening token.
    #[serde(skip)]
    pub pos: Pos,
}

/// Parsed `Rule R<n>` block.
///
/// Storage migration: the previous `cites_set: bool` flag paired with
/// `cites_pos: Pos` has been collapsed into a single
/// `cites_pos: Option<Pos>`. `None` means the rule had no `Cites`
/// clause; `Some(pos)` means the parser saw the `Cites` keyword.
/// Wire format is preserved byte-identical via [`RuleWire`].
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(from = "RuleWire")]
pub struct Rule {
    pub rule_id: RuleId,
    /// mast/3 optional `.name` suffix on the rule header (`Rule R1.load-once`).
    /// `None` for the bare `Rule R1` form (still valid). The stored name
    /// excludes the leading dot. Additive — defaults to `None` so existing
    /// mast/2 rules parse and serialize unchanged.
    pub name_suffix: Option<String>,
    pub rule_id_pos: Pos,
    /// `diagnostic-surface` R1 (v2): source extent covering the rule's
    /// `R<n>` identifier token (e.g. the `R5` in `Rule R5 [active]`).
    /// Populated by the parser via `Parser::range_of(&id_tok)`;
    /// `Range::default()` when the rule was synthesized in-memory
    /// (e.g. by `mast spec patch`). Companion to the existing
    /// `rule_id_pos` point anchor — both are preserved so downstream
    /// callers migrate from `pos` to `range` incrementally. Consumed by
    /// `lint::Result.span` emitters for findings whose natural anchor
    /// is the rule ID (`DuplicateRuleId`, `NonPositiveRuleId`,
    /// `MissingRuleStatusChip`, `InvalidRuleStatus`, `NewRuleHasAnchors`,
    /// `ImplementedRuleMissingAnchor`, `UndeclaredRuleAnchor`,
    /// `NewSpecHasActiveRule`).
    pub rule_id_range: Range,
    pub rule_status: Lifecycle,
    pub anchors: Vec<String>,
    /// mast/3 Phase 4b: `.march`-layer component/port/edge bindings appearing
    /// in the status chip alongside `$file` anchors (e.g.
    /// `[active store.Corpus.load]`). Additive — defaults to empty so mast/2
    /// rules (file anchors only) round-trip byte-identically. Skipped on the
    /// wire when empty (see [`RuleWire`]).
    pub bindings: Vec<RuleBinding>,
    pub rule_stat_pos: Pos,
    pub cites: Vec<CiteEntry>,
    /// `Some(pos)` when the parser saw the `Cites` keyword; `None`
    /// when the rule had no `Cites` clause. Doubles as the "Cites
    /// clause was declared" signal — replaces the pre-migration
    /// `cites_set: bool` plus `cites_pos: Pos` pair. Lint gates on
    /// `cites_pos.is_some()` so programmatically constructed rules
    /// (e.g. from `mast spec patch`) are validated identically to
    /// parser-produced rules.
    pub cites_pos: Option<Pos>,
    pub given: Vec<RuleSegment>,
    pub given_pos: Pos,
    pub when: Vec<RuleSegment>,
    pub when_pos: Pos,
    pub then: Vec<RuleSegment>,
    pub then_pos: Pos,
    pub constraints: Vec<Constraint>,
    pub open_markers: Vec<OpenMarker>,
}

// Wire-format adapter for `Rule` — preserves the pre-migration shape so the
// `citesPos` and `citesSet` JSON fields keep emitting at the same byte
// positions. Mirrors the pattern used for `SpecFileWire`. Pinned by
// `lang/ast/tests/serde_test.rs::rule_default_includes_cites_fields` and
// `rule_with_payload_serializes`.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RuleWire {
    rule_id: RuleId,
    /// mast/3 `.name` suffix. Skipped on the wire when `None` so default
    /// (mast/2) rules preserve byte-identical JSON output.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    name_suffix: Option<String>,
    rule_id_pos: Pos,
    /// `diagnostic-surface` R1 (v2) extent for the rule-ID token. Skipped
    /// on the wire when zero so default `Rule`s preserve byte-identical
    /// JSON output (the existing `rule_default_includes_cites_fields`
    /// canary test would otherwise see an additional `ruleIdRange` key).
    #[serde(default, skip_serializing_if = "is_zero_range")]
    rule_id_range: Range,
    rule_status: Lifecycle,
    anchors: Vec<String>,
    /// mast/3 Phase 4b component/port/edge bindings. Skipped on the wire when
    /// empty so default (mast/2) rules preserve byte-identical JSON output.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    bindings: Vec<RuleBinding>,
    rule_stat_pos: Pos,
    cites: Vec<CiteEntry>,
    cites_pos: Pos,
    cites_set: bool,
    given: Vec<RuleSegment>,
    given_pos: Pos,
    when: Vec<RuleSegment>,
    when_pos: Pos,
    then: Vec<RuleSegment>,
    then_pos: Pos,
    constraints: Vec<Constraint>,
    open_markers: Vec<OpenMarker>,
}

impl From<Rule> for RuleWire {
    fn from(r: Rule) -> Self {
        let (cites_set, cites_pos) = match r.cites_pos {
            Some(p) => (true, p),
            None => (false, Pos::default()),
        };
        Self {
            rule_id: r.rule_id,
            name_suffix: r.name_suffix,
            rule_id_pos: r.rule_id_pos,
            rule_id_range: r.rule_id_range,
            rule_status: r.rule_status,
            anchors: r.anchors,
            bindings: r.bindings,
            rule_stat_pos: r.rule_stat_pos,
            cites: r.cites,
            cites_pos,
            cites_set,
            given: r.given,
            given_pos: r.given_pos,
            when: r.when,
            when_pos: r.when_pos,
            then: r.then,
            then_pos: r.then_pos,
            constraints: r.constraints,
            open_markers: r.open_markers,
        }
    }
}

impl Serialize for Rule {
    fn serialize<S: serde::Serializer>(&self, ser: S) -> std::result::Result<S::Ok, S::Error> {
        RuleWire::from(self.clone()).serialize(ser)
    }
}

// Reverse wire adapter: fold the `(cites_pos, cites_set)` wire pair back into
// the `Option<Pos>` storage model. Mirror of `From<Rule> for RuleWire`.
impl From<RuleWire> for Rule {
    fn from(w: RuleWire) -> Self {
        let cites_pos = if w.cites_set { Some(w.cites_pos) } else { None };
        Rule {
            rule_id: w.rule_id,
            name_suffix: w.name_suffix,
            rule_id_pos: w.rule_id_pos,
            rule_id_range: w.rule_id_range,
            rule_status: w.rule_status,
            anchors: w.anchors,
            bindings: w.bindings,
            rule_stat_pos: w.rule_stat_pos,
            cites: w.cites,
            cites_pos,
            given: w.given,
            given_pos: w.given_pos,
            when: w.when,
            when_pos: w.when_pos,
            then: w.then,
            then_pos: w.then_pos,
            constraints: w.constraints,
            open_markers: w.open_markers,
        }
    }
}

/// mast/3 invariant identifier (`I<n>[.name]`), the rules-section analogue of
/// [`RuleId`] for `Invariant I<n>.single-source` entries. Permissive by
/// construction (§8.1): the parser accepts any `n` and optional name; numbering
/// and uniqueness validation lives in the linter (a later migration slice),
/// not here.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InvariantId {
    /// The numeric component (the `1` in `I1.single-source`).
    pub n: u32,
    /// The optional `.name` suffix (the `single-source` in `I1.single-source`),
    /// excluding the leading dot. `None` for the bare `I1` form.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// Parsed mast/3 `Invariant I<n>[.name] [status]` entry in the rules section.
///
/// An invariant is a spec-wide assertion that always holds — there is no
/// `Given`/`When`/`Then`. The body is indented prose (the same
/// [`RuleSegment`] model as rule clauses) plus optional inline
/// `MUST`/`SHOULD`/`MAY` [`Constraint`]s at the same indentation as rule
/// constraints. Reuses [`Constraint`] (and its [`ConstraintItem`] impl) so
/// the lint validators that run over rule constraints apply to invariant
/// constraints without duplication.
///
/// The mast/3 rules-section invariant entry (`Invariant I<n>[.name]`).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(from = "InvariantWire")]
pub struct Invariant {
    pub id: InvariantId,
    pub status: Lifecycle,
    pub text: Vec<RuleSegment>,
    /// `true` when the body was authored as a bare `|` pipe block (the same
    /// multi-line escape hatch clause bodies use); `false` for plain prose
    /// continuation lines. Set by the parser, consumed by the formatter to
    /// choose `| `-framed vs plain re-emission (`lang-sci` R11). Mirrors
    /// [`Constraint.multiline`]; intentionally absent from the wire shape.
    pub multiline: bool,
    pub constraints: Vec<Constraint>,
    pub pos: Pos,
}

// Wire-format adapter for `Invariant` — flattens the structured `text`
// segments to a plain string (mirroring how `Constraint` flattens its value)
// so the JSON shape is `{ id, status, text, constraints, pos }`. The custom
// `Serialize` impl routes through this struct.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct InvariantWire {
    id: InvariantId,
    status: Lifecycle,
    text: String,
    constraints: Vec<Constraint>,
    pos: Pos,
}

impl From<Invariant> for InvariantWire {
    fn from(i: Invariant) -> Self {
        Self {
            id: i.id,
            status: i.status,
            text: render_segments(&i.text),
            constraints: i.constraints,
            pos: i.pos,
        }
    }
}

impl Serialize for Invariant {
    fn serialize<S: serde::Serializer>(&self, ser: S) -> std::result::Result<S::Ok, S::Error> {
        InvariantWire::from(self.clone()).serialize(ser)
    }
}

// Reverse wire adapter. **Lossy field**: `text` flattened the segment vector
// to a single string via `render_segments`, so the original segment structure
// is unrecoverable. Reconstruct it as ONE `RuleSegment::Text { value, gap: 0 }`
// — this is format-stable for the *value* because
// `render_segments(&[Text{value, gap:0}])` returns the string verbatim.
//
// `multiline` is also absent from the wire shape, yet the formatter consults
// it to choose `| `-framed pipe-block re-emission vs. plain prose. A pipe
// block flattens to a string carrying interior `\n` line joins; a plain inline
// body never does. So `multiline` is recovered as `text.contains('\n')`,
// which keeps the formatter's output byte-stable across the round-trip.
impl From<InvariantWire> for Invariant {
    fn from(w: InvariantWire) -> Self {
        let multiline = w.text.contains('\n');
        Invariant {
            id: w.id,
            status: w.status,
            text: vec![RuleSegment::Text {
                value: w.text,
                gap: 0,
            }],
            multiline,
            constraints: w.constraints,
            pos: w.pos,
        }
    }
}

// `SegmentKind` serializes as the raw lowercased identifier — `"text"`,
// `"placeholder"`, `"symbol"`, `"fileRef"`, or `"quotedString"` — mirroring
// the `RuleSegment` variants. Retained as a public type so callers that
// previously matched on `seg.kind` can still discriminate via
// `RuleSegment::kind()`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SegmentKind {
    Text,
    Placeholder,
    Symbol,
    FileRef,
    QuotedString,
}

// ── RuleSegment: sum-of-products (M26 / synthesis-notes.md §1.4) ────────────
//
// `RuleSegment` was a flag-bag pre-M26: a `SegmentKind` discriminant plus
// always-populated `text` AND `placeholder` fields, with the unused field set
// to `""`. ~10 consumer sites in lint/, store/, format/, debug/ defensively
// branched on `seg.kind` and read whichever sibling field happened to be
// populated. The post-M26 enum makes the variant carry only the data it
// actually uses — a `Placeholder` cannot carry a non-empty text value, by
// construction.
//
// **Wire-shape parity** (load-bearing): `RuleSegment` was previously serialized
// as `{kind, text, placeholder, gap}` with ALL four keys present in every
// segment (the unused string field defaulting to `""`). The custom Serialize
// impl below reproduces that shape exactly so the serde wire bytes — and
// existing serde tests at `rust/lang/ast/tests/serde_test.rs:204-243` — stay
// stable. `#[serde(tag = "kind")]` would emit a different shape (only the
// active field present) and break parity.
//
// Construction helpers (`RuleSegment::text(...)`, `RuleSegment::placeholder(...)`)
// keep call-site noise minimal. `kind()` returns the matching `SegmentKind`
// for callers that just want the discriminant.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum RuleSegment {
    Text {
        value: String,
        gap: usize,
    },
    Placeholder {
        name: String,
        gap: usize,
    },
    /// `$<name>` symbol reference — tokenized at the lexer boundary so the
    /// linter can match structurally instead of byte-scanning for `$`. The
    /// stored `name` excludes the leading `$`; the formatter and debug
    /// printer re-emit the marker verbatim.
    Symbol {
        name: String,
        gap: usize,
    },
    /// `@file=<path>[#Symbol|:Method]` atomic file reference. The stored
    /// `path` carries the full literal including the `@file=` prefix so
    /// the formatter reproduces source bytes verbatim.
    FileRef {
        path: String,
        gap: usize,
    },
    /// `"..."` double-quoted span. The stored `value` includes the
    /// surrounding double quotes (the lexer's `String` literal shape) so
    /// the formatter reproduces source bytes verbatim.
    QuotedString {
        value: String,
        gap: usize,
    },
}

impl RuleSegment {
    /// Constructs a `Text` segment. Equivalent to the pre-M26
    /// `RuleSegment { kind: SegmentKind::Text, text: value, placeholder: "", gap }`.
    pub fn text(value: impl Into<String>, gap: usize) -> Self {
        RuleSegment::Text {
            value: value.into(),
            gap,
        }
    }

    /// Constructs a `Placeholder` segment.
    pub fn placeholder(name: impl Into<String>, gap: usize) -> Self {
        RuleSegment::Placeholder {
            name: name.into(),
            gap,
        }
    }

    /// Constructs a `Symbol` segment. `name` excludes the leading `$`.
    pub fn symbol(name: impl Into<String>, gap: usize) -> Self {
        RuleSegment::Symbol {
            name: name.into(),
            gap,
        }
    }

    /// Constructs a `FileRef` segment. `path` carries the full literal
    /// including the `@file=` prefix.
    pub fn file_ref(path: impl Into<String>, gap: usize) -> Self {
        RuleSegment::FileRef {
            path: path.into(),
            gap,
        }
    }

    /// Constructs a `QuotedString` segment. `value` carries the literal
    /// including the surrounding double quotes.
    pub fn quoted_string(value: impl Into<String>, gap: usize) -> Self {
        RuleSegment::QuotedString {
            value: value.into(),
            gap,
        }
    }

    /// Returns the discriminant. Convenience for callers that previously
    /// pattern-matched on `seg.kind` and now want the same boolean check
    /// without an explicit `match`.
    pub fn kind(&self) -> SegmentKind {
        match self {
            RuleSegment::Text { .. } => SegmentKind::Text,
            RuleSegment::Placeholder { .. } => SegmentKind::Placeholder,
            RuleSegment::Symbol { .. } => SegmentKind::Symbol,
            RuleSegment::FileRef { .. } => SegmentKind::FileRef,
            RuleSegment::QuotedString { .. } => SegmentKind::QuotedString,
        }
    }

    /// Returns the leading whitespace gap before this segment.
    pub fn gap(&self) -> usize {
        match self {
            RuleSegment::Text { gap, .. }
            | RuleSegment::Placeholder { gap, .. }
            | RuleSegment::Symbol { gap, .. }
            | RuleSegment::FileRef { gap, .. }
            | RuleSegment::QuotedString { gap, .. } => *gap,
        }
    }
}

// Custom Serialize: reproduces the pre-M26 flat shape and extends it
// additively for the Phase B variants. Pre-M26 emitted four keys (`kind`,
// `text`, `placeholder`, `gap`); Phase B adds three more (`symbol`,
// `fileRef`, `quoted`). Every key is always present in every variant; the
// inactive string fields default to `""`. `kind` is one of `"text"`,
// `"placeholder"`, `"symbol"`, `"fileRef"`, `"quotedString"`.
impl serde::Serialize for RuleSegment {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        use serde::ser::SerializeStruct;
        let mut state = serializer.serialize_struct("RuleSegment", 7)?;
        match self {
            RuleSegment::Text { value, gap } => {
                state.serialize_field("kind", "text")?;
                state.serialize_field("text", value)?;
                state.serialize_field("placeholder", "")?;
                state.serialize_field("symbol", "")?;
                state.serialize_field("fileRef", "")?;
                state.serialize_field("quoted", "")?;
                state.serialize_field("gap", gap)?;
            }
            RuleSegment::Placeholder { name, gap } => {
                state.serialize_field("kind", "placeholder")?;
                state.serialize_field("text", "")?;
                state.serialize_field("placeholder", name)?;
                state.serialize_field("symbol", "")?;
                state.serialize_field("fileRef", "")?;
                state.serialize_field("quoted", "")?;
                state.serialize_field("gap", gap)?;
            }
            RuleSegment::Symbol { name, gap } => {
                state.serialize_field("kind", "symbol")?;
                state.serialize_field("text", "")?;
                state.serialize_field("placeholder", "")?;
                state.serialize_field("symbol", name)?;
                state.serialize_field("fileRef", "")?;
                state.serialize_field("quoted", "")?;
                state.serialize_field("gap", gap)?;
            }
            RuleSegment::FileRef { path, gap } => {
                state.serialize_field("kind", "fileRef")?;
                state.serialize_field("text", "")?;
                state.serialize_field("placeholder", "")?;
                state.serialize_field("symbol", "")?;
                state.serialize_field("fileRef", path)?;
                state.serialize_field("quoted", "")?;
                state.serialize_field("gap", gap)?;
            }
            RuleSegment::QuotedString { value, gap } => {
                state.serialize_field("kind", "quotedString")?;
                state.serialize_field("text", "")?;
                state.serialize_field("placeholder", "")?;
                state.serialize_field("symbol", "")?;
                state.serialize_field("fileRef", "")?;
                state.serialize_field("quoted", value)?;
                state.serialize_field("gap", gap)?;
            }
        }
        state.end()
    }
}

// Custom Deserialize: mirror of the flat 7-key wire shape above. The `kind`
// discriminant selects the variant; the matching active string field carries
// the payload (inactive fields are `""` on the wire and ignored here). This
// reverses the custom `Serialize` exactly, so a serialize → deserialize
// round-trip reproduces the original segment.
impl<'de> serde::Deserialize<'de> for RuleSegment {
    fn deserialize<D: serde::Deserializer<'de>>(de: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct RuleSegmentWire {
            kind: String,
            #[serde(default)]
            text: String,
            #[serde(default)]
            placeholder: String,
            #[serde(default)]
            symbol: String,
            #[serde(rename = "fileRef", default)]
            file_ref: String,
            #[serde(default)]
            quoted: String,
            #[serde(default)]
            gap: usize,
        }
        let w = RuleSegmentWire::deserialize(de)?;
        Ok(match w.kind.as_str() {
            "text" => RuleSegment::Text {
                value: w.text,
                gap: w.gap,
            },
            "placeholder" => RuleSegment::Placeholder {
                name: w.placeholder,
                gap: w.gap,
            },
            "symbol" => RuleSegment::Symbol {
                name: w.symbol,
                gap: w.gap,
            },
            "fileRef" => RuleSegment::FileRef {
                path: w.file_ref,
                gap: w.gap,
            },
            "quotedString" => RuleSegment::QuotedString {
                value: w.quoted,
                gap: w.gap,
            },
            other => {
                return Err(serde::de::Error::custom(format!(
                    "unknown RuleSegment kind: {other:?}"
                )))
            }
        })
    }
}

/// Normative prefix on a constraint, mirroring the `NORMATIVE_PREFIXES` table
/// at the top of this file in the type system. `None` represents an
/// unprefixed constraint — semantically equivalent to the pre-enum
/// `normative: ""` shape.
///
/// **Wire format**: a custom `Serialize` impl emits the canonical wire string
/// (`""`, `"MUST"`, `"MUST NOT"`, `"SHOULD"`, `"SHOULD NOT"`, `"MAY"`) so that
/// JSON output byte-matches the pre-enum `Constraint.normative: String`
/// shape. `Display` and `as_str()` return the same canonical strings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub enum Normative {
    #[default]
    None,
    Must,
    MustNot,
    Should,
    ShouldNot,
    May,
}

impl Normative {
    /// Canonical wire string for this prefix. `None` returns `""` to byte-match
    /// the pre-enum `normative: String` shape.
    pub fn as_str(self) -> &'static str {
        match self {
            Normative::None => "",
            Normative::Must => "MUST",
            Normative::MustNot => "MUST NOT",
            Normative::Should => "SHOULD",
            Normative::ShouldNot => "SHOULD NOT",
            Normative::May => "MAY",
        }
    }

    /// Parse a normative prefix from its canonical wire string. Returns
    /// `Some(Normative::None)` for the empty string and `None` for any
    /// unrecognised input. Used by the parser to convert a matched
    /// `NORMATIVE_PREFIXES` literal into a typed value.
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "" => Some(Normative::None),
            "MUST" => Some(Normative::Must),
            "MUST NOT" => Some(Normative::MustNot),
            "SHOULD" => Some(Normative::Should),
            "SHOULD NOT" => Some(Normative::ShouldNot),
            "MAY" => Some(Normative::May),
            _ => None,
        }
    }

    /// `true` for `Normative::None` (no prefix). Mirrors the pre-enum
    /// `c.normative.is_empty()` check at every read site.
    pub fn is_empty(self) -> bool {
        matches!(self, Normative::None)
    }
}

impl std::fmt::Display for Normative {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

// Custom Serialize: emit the bare canonical wire string so JSON byte-matches
// the pre-enum `Constraint.normative: String` shape (e.g. `"MUST"` and `""`,
// not `"Must"` or `{ "MustNot": null }`). See `lang/ast/tests/serde_test.rs`.
impl Serialize for Normative {
    fn serialize<S: serde::Serializer>(&self, ser: S) -> std::result::Result<S::Ok, S::Error> {
        ser.serialize_str(self.as_str())
    }
}

// Reverse of the bare-string `Serialize`: route the canonical wire string back
// through `Normative::parse`. `""` maps to `None`; the closed prefix set maps
// to its variant. Unrecognized strings error — `Normative` is a closed
// vocabulary with no §8.1 escape hatch.
impl<'de> serde::Deserialize<'de> for Normative {
    fn deserialize<D: serde::Deserializer<'de>>(de: D) -> std::result::Result<Self, D::Error> {
        let s = String::deserialize(de)?;
        Normative::parse(&s)
            .ok_or_else(|| serde::de::Error::custom(format!("unknown normative prefix: {s:?}")))
    }
}

/// A constraint inside a rule's `Then` block (e.g. `MUST foo: ...`).
///
/// **`value` is structured, not flat.** Per the `diagnostic-surface` v2
/// design, constraint values share the [`RuleSegment`] shape used by
/// Given/When/Then clauses so the linter can match structurally
/// (`{placeholder}` becomes [`RuleSegment::Placeholder`], not a byte
/// scan for `{` ... `}`) rather than re-scan the value text for
/// patterns the lexer already recognized.
///
/// Triple-quote bodies (`multiline: true`) carry the raw body as a
/// single [`RuleSegment::Text`] — interior tokenization would break
/// verbatim semantics. Inline bodies are tokenized into the same
/// `Text` / `Placeholder` (and future) variants the rule clauses use.
///
/// **Wire format**: the custom [`Serialize`] impl emits the pre-segment
/// shape `{ key, value: String, normative, multiline, pos }`, flattening
/// segments via [`Constraint::value_text`] so downstream JSON consumers
/// observe byte-identical output.
#[derive(Debug, Clone, Default)]
pub struct Constraint {
    pub key: String,
    pub value: Vec<RuleSegment>,
    pub normative: Normative,
    pub multiline: bool,
    pub pos: Pos,
    /// `diagnostic-surface` R1 (v2): source extent covering this
    /// constraint's key token, including any normative prefix (`MUST`,
    /// `MUST NOT`, `SHOULD`, `SHOULD NOT`, `MAY`) that precedes it.
    /// Populated by the parser; `Range::default()` when the node was
    /// synthesized in-memory. Consumed by `lint::Result.span` emitters
    /// for findings whose natural anchor is the constraint key (e.g.
    /// `MustWithStyleLanguage`, reserved-prefix validators). Not part
    /// of the byte-equal serialised shape — `Constraint` has a custom
    /// `Serialize` impl that emits the pre-segment wire form and ignores
    /// this field.
    pub key_range: Range,
}

impl Constraint {
    /// Flattens the structured value back into a plain string, mirroring
    /// the byte shape produced by `lang-format::render_segments`. Used
    /// by callers that need flat text (e.g. cite-hash computation,
    /// JSON wire-shape preservation, validators that haven't yet
    /// migrated to structural matching).
    pub fn value_text(&self) -> String {
        render_segments(&self.value)
    }
}

/// Read-only view over a constraint's shape, decoupling consumers (today the
/// `lint` per-file validators) from the concrete [`Constraint`] struct.
///
/// In mast/3 the same trait is implemented by both inline `Constraint`s and
/// `Invariant`-block constraints, so a validator written against
/// `&dyn ConstraintItem` (or a `<C: ConstraintItem>` bound) validates both
/// shapes without duplication. This is the blast-radius-reducer half of the
/// mast/3 migration Prep 1 step: validators stop naming `Constraint` directly
/// and instead read through this narrow accessor surface.
///
/// The accessors mirror the public [`Constraint`] fields exactly:
/// [`key`](ConstraintItem::key) / [`value_segments`](ConstraintItem::value_segments)
/// / [`normative`](ConstraintItem::normative) / [`pos`](ConstraintItem::pos)
/// / [`key_range`](ConstraintItem::key_range) / [`multiline`](ConstraintItem::multiline).
/// [`value_text`](ConstraintItem::value_text) is a provided method flattening
/// the segments byte-identically to [`Constraint::value_text`], so callers that
/// need flat text do not have to special-case the trait object.
pub trait ConstraintItem {
    /// The constraint key (left of the `:`), e.g. `success.parses`. Excludes
    /// any normative prefix.
    fn key(&self) -> &str;

    /// The structured constraint value as a slice of [`RuleSegment`]s.
    fn value_segments(&self) -> &[RuleSegment];

    /// The normative prefix (`MUST`, `SHOULD`, ...) or [`Normative::None`].
    fn normative(&self) -> Normative;

    /// The source position of the constraint key token.
    fn pos(&self) -> Pos;

    /// The source extent covering the constraint key token (including any
    /// normative prefix). `Range::default()` when synthesized in-memory.
    fn key_range(&self) -> Range;

    /// True when the value was written as a `| block` body.
    fn multiline(&self) -> bool;

    /// Flattened plain-text rendering of
    /// [`value_segments`](ConstraintItem::value_segments), byte-identical to
    /// [`Constraint::value_text`]. Provided so consumers can read flat text
    /// through the trait object without down-casting.
    fn value_text(&self) -> String {
        render_segments(self.value_segments())
    }
}

impl ConstraintItem for Constraint {
    fn key(&self) -> &str {
        &self.key
    }

    fn value_segments(&self) -> &[RuleSegment] {
        &self.value
    }

    fn normative(&self) -> Normative {
        self.normative
    }

    fn pos(&self) -> Pos {
        self.pos.clone()
    }

    fn key_range(&self) -> Range {
        self.key_range.clone()
    }

    fn multiline(&self) -> bool {
        self.multiline
    }
}

/// Canonical flattening of a [`RuleSegment`] slice into its flat text shape.
///
/// This is the single source of truth for the segment byte form: `lang-ast`
/// is the leaf crate, so the renderer lives here and `lang-format`
/// re-exports it as `render_segments` rather than maintaining a second
/// copy. [`Constraint::value_text`], the formatter, and the GraphQL
/// projection all agree because they all funnel through this function.
pub fn render_segments(segs: &[RuleSegment]) -> String {
    let mut b = String::new();
    for seg in segs {
        match seg {
            RuleSegment::Text { value, gap } => {
                for _ in 0..*gap {
                    b.push(' ');
                }
                b.push_str(value);
            }
            RuleSegment::Placeholder { name, gap } => {
                for _ in 0..*gap {
                    b.push(' ');
                }
                b.push('{');
                b.push_str(name);
                b.push('}');
            }
            RuleSegment::Symbol { name, gap } => {
                for _ in 0..*gap {
                    b.push(' ');
                }
                b.push('$');
                b.push_str(name);
            }
            RuleSegment::FileRef { path, gap } => {
                for _ in 0..*gap {
                    b.push(' ');
                }
                // `path` carries the full `@file=...` literal.
                b.push_str(path);
            }
            RuleSegment::QuotedString { value, gap } => {
                for _ in 0..*gap {
                    b.push(' ');
                }
                // `value` includes the surrounding `"..."` quotes.
                b.push_str(value);
            }
        }
    }
    b
}

impl serde::Serialize for Constraint {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        use serde::ser::SerializeStruct;
        let mut state = serializer.serialize_struct("Constraint", 5)?;
        state.serialize_field("key", &self.key)?;
        // Pre-segment wire shape: `value` is a flat string. Segments
        // are internal-only.
        state.serialize_field("value", &self.value_text())?;
        state.serialize_field("normative", &self.normative)?;
        state.serialize_field("multiline", &self.multiline)?;
        state.serialize_field("pos", &self.pos)?;
        state.end()
    }
}

// Custom Deserialize: mirror of the pre-segment wire shape.
// **Lossy field**: `value` was flattened to a flat string by `value_text`,
// so the original segment vector is unrecoverable. Reconstruct it as ONE
// `RuleSegment::Text { value, gap: 0 }` — format-stable because
// `render_segments(&[Text{value, gap:0}])` returns the string verbatim and
// the formatter (`render_segments(&c.value)`) re-emits identically.
// `key_range` is absent from the wire shape (the custom Serialize omits it);
// it defaults to `Range::default()`, which the formatter does not consult.
impl<'de> serde::Deserialize<'de> for Constraint {
    fn deserialize<D: serde::Deserializer<'de>>(de: D) -> std::result::Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct ConstraintWire {
            key: String,
            value: String,
            normative: Normative,
            multiline: bool,
            pos: Pos,
        }
        let w = ConstraintWire::deserialize(de)?;
        Ok(Constraint {
            key: w.key,
            value: vec![RuleSegment::Text {
                value: w.value,
                gap: 0,
            }],
            normative: w.normative,
            // `multiline` IS on the constraint wire shape, so it round-trips
            // directly (unlike `Invariant`, whose wire form drops it).
            multiline: w.multiline,
            pos: w.pos,
            key_range: Range::default(),
        })
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenMarker {
    pub value: String,
    pub pos: Pos,
}

/// What a [`CiteEntry`] points at: a rule (`spec.R<n>`) or a rules-section
/// invariant (`spec.I<n>.name`). Modelled as a closed sum so the linker
/// resolves the right facet and the F12 "invariant cites need a name" check is
/// a structural `match`, not a string sniff.
///
/// The numeric component (`n`) lives on [`CiteEntry::rule_id`] for both
/// variants, so existing `spec.R<n>` consumers (store graph nodes, `mast cite`)
/// keep reading `rule_id` unchanged. The `Invariant` variant adds the required
/// `.name` handle (F12): auto-assigned `I<n>` numbers get renumbered by the
/// formatter during migration, so a bare number is a fragile pin — the name
/// content-pins to a stable handle.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum CiteTarget {
    /// A `spec.R<n>` rule citation. The default — a bare cite without an
    /// `I<n>` prefix.
    #[default]
    Rule,
    /// A `spec.I<n>[.name]` invariant citation. `name` is `None` for the
    /// bare `spec.I<n>` form (which the linter rejects via F12); `Some` for
    /// the well-formed `spec.I<n>.name`.
    Invariant {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
    },
}

/// A single entry in a `Cites` clause (e.g. `core.R3` or `core.I2.single-source`).
/// Holds the target spec ID, target numeric ID, the cite [`CiteTarget`] kind,
/// and source position.
/// The `pos` points at the start of the `identifier` token in the `cite_entry`
/// grammar production (`identifier "." ("R" | "I") integer [ "." name ]`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CiteEntry {
    pub spec_id: String,
    /// The numeric ID — the `<n>` in `R<n>` or `I<n>`.
    pub rule_id: u32,
    /// Discriminates a rule cite from an invariant cite. Defaults to
    /// [`CiteTarget::Rule`]; skipped on the wire for rule cites so existing
    /// `{specId, ruleId, pos}` JSON stays byte-identical.
    #[serde(default, skip_serializing_if = "CiteTarget::is_rule")]
    pub target: CiteTarget,
    pub pos: Pos,
}

impl CiteTarget {
    /// True for the [`CiteTarget::Rule`] variant.
    pub fn is_rule(&self) -> bool {
        matches!(self, CiteTarget::Rule)
    }
}

// ── BlockKind + Block trait + ORDER constants (M13 / synthesis-notes.md §6.1 Move 10 + §6.4) ─
//
// **Why this exists:** the closed 7-element vocabulary `{References, Targets,
// Depends, Exports, Defines, Boundary, Invariants}` was hand-spelled in three
// separate orderings before M13 — once in the parser at
// `rust/lang/parser/src/lib.rs:196-204`, once in the formatter at
// `rust/lang/format/src/lib.rs:12-69`, and once in the lint validator at
// `rust/lint/src/lib.rs` (the `check_non_empty_blocks` array). 21 string-keyed
// dispatches all referencing the *same* closed vocabulary. The only thing
// keeping the three orderings consistent was corpus byte-parity tests.
//
// `BlockKind` is the single source of truth. `PARSE_ORDER`, `FORMAT_ORDER`,
// and `VALIDATOR_ORDER` are three `[BlockKind; 7]` arrays that document the
// legacy dispatch order at each site. Adding a new block to the vocabulary
// forces every consumer to pattern-match on the new variant — a compile-time
// gate.
//
// **The three orderings DIVERGE today:**
//   * `PARSE_ORDER`:     R, T, Depends, Exports, Defines, Boundary, Invariants
//   * `FORMAT_ORDER`:    R, T, Depends, Exports, Defines, Boundary, Invariants
//   * `VALIDATOR_ORDER`: R, T, Depends, Defines, Boundary, Exports, Invariants
//
// The validator order (from `check_non_empty_blocks`'s 7-tuple array) puts
// Exports *after* Defines+Boundary, while the parser and formatter put it
// *before*. This is a load-bearing legacy quirk: the wire output of
// `check_non_empty_blocks` lists block findings in this exact order, and Go's
// `lint.go` does the same. Byte-parity depends on preserving it. The three
// constants are kept distinct so nobody can accidentally "normalize" them.
//
// **What `trait Block` gives us:** a uniform shape for parser/formatter/lint
// dispatch. `BlockKind::keyword()` returns the wire string for the grammar
// keyword + format header; `Block::pos()` returns the source position; each
// of the seven block entry types implements `Block` returning its own kind.
// The trait is intentionally minimal — render and parse are not on the trait
// because they take additional arguments (formatter buffer, parser cursor)
// that don't fit a uniform signature.

/// Closed 7-element vocabulary of top-level spec blocks. Single source of
/// truth for parse / format / validator orderings — see `PARSE_ORDER`,
/// `FORMAT_ORDER`, `VALIDATOR_ORDER` consts. Adding a block here forces every
/// consumer to pattern-match on the new variant (compile-time gate).
///
/// Wire shape: `Serialize` and `Display` produce the canonical lowercased
/// keyword (`"references"`, `"targets"`, `"depends"`, `"exports"`,
/// `"defines"`, `"boundary"`, `"invariants"`). `keyword()` returns the
/// PascalCase grammar keyword used by the parser and formatter
/// (`"References"`, `"Targets"`, `"Depends"`, `"Exports"`, `"Define"`,
/// `"Boundary"`, `"Invariants"`).
///
/// **Caveat for `Defines` vs `Define`**: the variant is `Defines` (plural,
/// matching its peers `References`, `Targets`, etc.) but the grammar keyword
/// at the top of a Define block is the singular `Define` (per Go's
/// `KW_DEFINE` and `lang/ast/ast.go`). `keyword()` returns `"Define"`, not
/// `"Defines"`, to byte-match the formatter and parser; `Display` returns
/// `"defines"` (the variant name, lowercased).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum BlockKind {
    References,
    Targets,
    Depends,
    Exports,
    Defines,
    Boundary,
    /// `gov-constitution` R7: the `Tiers` preamble block, phase 7 after
    /// Boundary (phase 6). Soft keyword — parsed as an IDENT by the lexer
    /// and matched by string comparison per R3.
    Tiers,
}

impl BlockKind {
    /// Returns the PascalCase grammar keyword for this block — the literal
    /// the parser sees as a header and the formatter emits when rendering a
    /// non-empty block. **Note:** `Defines` returns `"Define"` (singular);
    /// every other variant is its variant name verbatim.
    pub fn keyword(&self) -> &'static str {
        match self {
            BlockKind::References => "References",
            BlockKind::Targets => "Targets",
            BlockKind::Depends => "Depends",
            BlockKind::Exports => "Exports",
            BlockKind::Defines => "Define",
            BlockKind::Boundary => "Boundary",
            BlockKind::Tiers => "Tiers",
        }
    }

    /// All seven variants in canonical declaration order. Useful for
    /// exhaustiveness tests and for callers that need to walk the closed set.
    pub const ALL: [BlockKind; 7] = [
        BlockKind::References,
        BlockKind::Targets,
        BlockKind::Depends,
        BlockKind::Exports,
        BlockKind::Defines,
        BlockKind::Boundary,
        BlockKind::Tiers,
    ];
}

impl std::fmt::Display for BlockKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = match self {
            BlockKind::References => "references",
            BlockKind::Targets => "targets",
            BlockKind::Depends => "depends",
            BlockKind::Exports => "exports",
            BlockKind::Defines => "defines",
            BlockKind::Boundary => "boundary",
            BlockKind::Tiers => "tiers",
        };
        f.write_str(s)
    }
}

/// Error returned by `BlockKind::from_str` when the input does not match any
/// known variant. Carries the unrecognized literal so the caller can include
/// it in a diagnostic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownBlockKind(pub String);

impl std::fmt::Display for UnknownBlockKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "unknown block kind: {:?}", self.0)
    }
}

impl std::error::Error for UnknownBlockKind {}

impl std::str::FromStr for BlockKind {
    type Err = UnknownBlockKind;
    /// Parses the canonical lowercased name (matches `Display`). The
    /// PascalCase grammar keyword (e.g. `"References"`) is intentionally not
    /// accepted here — use `keyword()` for that direction. This split mirrors
    /// the M1/M6/M7 pattern (`Lifecycle`, `Direction`, `SpecId` round-trip
    /// via their `Display` form, not via wire-string aliases).
    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        match s {
            "references" => Ok(BlockKind::References),
            "targets" => Ok(BlockKind::Targets),
            "depends" => Ok(BlockKind::Depends),
            "exports" => Ok(BlockKind::Exports),
            "defines" => Ok(BlockKind::Defines),
            "boundary" => Ok(BlockKind::Boundary),
            "tiers" => Ok(BlockKind::Tiers),
            other => Err(UnknownBlockKind(other.to_string())),
        }
    }
}

/// Order in which the parser dispatches block headers (R12 phase order).
/// Mirrors the `block_order` array at `rust/lang/parser/src/lib.rs` exactly —
/// the parser walks this list to assign a phase number to each header, and
/// emits "out of order" errors when a header appears with a lower phase than
/// the previous one. Any change to this array changes accepted-input shape.
/// `gov-constitution` R7: `Tiers` is the final phase, after `Boundary`.
pub const PARSE_ORDER: [BlockKind; 7] = [
    BlockKind::References,
    BlockKind::Targets,
    BlockKind::Depends,
    BlockKind::Exports,
    BlockKind::Defines,
    BlockKind::Boundary,
    BlockKind::Tiers,
];

/// Order in which the formatter emits non-empty blocks (R10 byte-parity).
/// Today this happens to be **identical to `PARSE_ORDER`** — both put
/// `Exports` before `Defines`, `Boundary`, and `Tiers`. The two arrays are
/// kept separate even though they are equal: divergence would be an invariant
/// violation, not a refactor opportunity, and a single shared constant would
/// silently let one site change without the other.
///
/// `gov-constitution` R11: `Tiers` is emitted last, after `Boundary`.
pub const FORMAT_ORDER: [BlockKind; 7] = [
    BlockKind::References,
    BlockKind::Targets,
    BlockKind::Depends,
    BlockKind::Exports,
    BlockKind::Defines,
    BlockKind::Boundary,
    BlockKind::Tiers,
];

/// Order in which the lint non-empty-blocks validator emits findings (R13
/// finding order). **Diverges from `PARSE_ORDER` and `FORMAT_ORDER`:** this
/// array puts `Exports` *after* `Defines`+`Boundary`+`Tiers`, mirroring the
/// legacy `check_non_empty_blocks` 7-tuple array's iteration order. Go's
/// `lint.go` (validator 2) emits findings in this exact order; byte-parity
/// against the Go oracle depends on preserving it. Do not "normalize" this
/// to match the parse/format order without first changing the Go side.
///
/// `Tiers` follows `Boundary` (inheriting its position) and precedes
/// `Exports` to minimize disruption to the existing finding-order positions.
pub const VALIDATOR_ORDER: [BlockKind; 7] = [
    BlockKind::References,
    BlockKind::Targets,
    BlockKind::Depends,
    BlockKind::Defines,
    BlockKind::Boundary,
    BlockKind::Tiers,
    BlockKind::Exports,
];

// ── FileKind (`lang-march` R3 / R4: layer-dispatch discriminant) ────────────
//
// `FileKind` tags which top-level AST file type a parse produced. The unified
// parser entry (`lang-march` R4) takes `kind: FileKind` and forks on it
// internally; the layer-dispatch shim (`lang-march` R3) derives the kind from
// the file extension and passes it down. Placed in `lang/ast` because both
// `lang/parser` and the future `lang/layer-dispatch` crate already import this
// crate, and `FileKind` is the discriminant for which top-level AST type
// (`SpecFile` / `MarchFile` / `MtypesFile`) a parse produced.
//
// `Display` is intentionally NOT implemented; Phase 2's layer-dispatch and
// parser will add wire-string conversions when concrete needs arise.

/// Closed three-element vocabulary tagging the top-level file kind a parse
/// produced. Per `lang-march` R3 the layer-dispatch shim maps the file
/// extension to a value of this enum and passes it to the unified parser
/// entry, which forks on it per `lang-march` R4.
#[derive(Debug, Clone, Copy, Eq, PartialEq, Hash, PartialOrd, Ord)]
pub enum FileKind {
    /// `.mspec` — L7 specifications (rules, constraints, citations).
    Mspec,
    /// `.march` — L6 architecture (domains, components, edge declarations).
    March,
    /// `.mtypes` — project-global edge-type vocabulary; declared once per
    /// project per `lang-march` R9.
    MarchTypes,
}

// ── L6 AST node types (`lang-march` R5: new_node_types) ─────────────────────
//
// These struct types extend `lang/ast` additively to represent `.march` file
// contents. Per R5 `single_ast_surface`, the L6 types share a single AST
// crate with the L7 types so the unified parser writes to one surface and
// cross-layer references stay non-cyclic. The `Connection` corpus payload
// lives in `internal/graph-core/` per `corpus-graph-unification` — it is
// NOT an AST type. The edge-declaration struct is named `EdgeDecl` (not
// `Edge`) to avoid collision with the `Edge` ADT owned by graph-core per
// R5's wording.
//
// Every new node carries a `Pos` field per `lang-ast` R1
// (`position_tracking`). Parsing logic for these nodes is deferred to
// Phase 2 (lang-march Task 2.3, etc.); this module declares only the
// data shapes.

/// Top-level AST for an L6 `.march` file. Shape parallels `SpecFile` —
/// the shared front-end (header, References, Targets, Depends on,
/// Exports, Define, Boundary, Invariants) is reused verbatim per
/// `lang-march` R4 `shared_front_end`. The body fields (`components`,
/// `edges`) carry the L6-specific declarations.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MarchFile {
    pub header_fields: Vec<HeaderField>,
    pub references: Vec<RefEntry>,
    pub uses: Vec<UsesStatement>,
    pub targets: Vec<RefEntry>,
    pub deps: Vec<Dependency>,
    pub defines: Vec<DefineEntry>,
    pub exports: Vec<ExportEntry>,
    pub boundary: Vec<BoundaryEntry>,
    /// mast/3 `Compliance <constitution>` blocks on a `.march` domain (the
    /// `MarchEnforcement` variant). Additive — defaults to empty and is skipped
    /// on the wire when empty so existing `.march` JSON fixtures round-trip
    /// byte-identically. Populated by the unified parser's
    /// `parse_compliance_block` (forwarded through `spec_file_into_march`) when
    /// it converts `enforces:` /
    /// `certify-<C>:` / `pending-<C>:` / `waive-<C>:` headers.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub compliance: Vec<ComplianceBlock>,
    /// L6 component declarations (`component <Name> [: TypeName] [extends Base]`).
    pub components: Vec<Component>,
    /// L6 edge declarations within the `Edges` block (`edge <id>: <from> -[Type]-> <to>`).
    pub edges: Vec<EdgeDecl>,
    pub pos: Pos,
}

/// L6 domain node. Exactly one domain is declared per `.march` file; its ID
/// is the value of the `spec:` header field per `lang-march` R20
/// `spec_value_is_domain_id` / `one_domain_per_file`. The domain is the
/// first-class corpus node for the file (files themselves are not corpus
/// nodes per R15 `domain_is_node`).
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Domain {
    pub id: SpecId,
    pub pos: Pos,
}

/// L6 component declaration. Carries `component_kind` (keyword-position
/// kind from `march-typing`), the optional `extends BaseComponent` clause,
/// and the indented `port:` and `expose:` attribute lines collected as raw
/// strings. Per R5 `component_struct_shape`, ports are `Vec<String>` —
/// NOT a separate Port AST type. Resolution of `exposes` is deferred to
/// the linker (R12). `composes:` refs are collected into [`Component::composes`]
/// as [`ComponentRef`] values (parsed via `KW_COMPOSES` in `mast_lang_parser`).
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Component {
    pub name: String,
    /// Keyword-position component kind. Phase 1 of `march-typing` keeps this
    /// additive while parser/formatter migration happens in later phases; the
    /// generic fallback is always `component`. Generic values are omitted from
    /// serialized output so legacy JSON consumers keep the previous shape
    /// unless a declaration uses a non-generic kind.
    #[serde(skip_serializing_if = "ComponentKind::is_generic")]
    pub component_kind: ComponentKind,
    /// Optional `: TypeName` suffix on the component header line — the
    /// {component_type_tag}. `None` when omitted.
    pub component_type: Option<String>,
    /// Optional `extends BaseComponent` suffix. Stored as a raw name;
    /// resolution is deferred to the linker per R6 `extends_optional`.
    pub extends: Option<String>,
    /// Port names attached to this component, one per `port:` attribute
    /// line. Per R5: ports are payload attributes, NOT first-class corpus
    /// nodes.
    pub ports: Vec<String>,
    /// Dotted refs from `expose:` lines (e.g. `expose: subcomponent.port`).
    /// Raw strings; the linker resolves them per R12.
    pub exposes: Vec<String>,
    /// Component refs from `composes:` lines, parsed by `parse_component_refs`
    /// (`KW_COMPOSES`) in `mast_lang_parser`. Strongly wrapped so composition
    /// names are not silently interchanged with ports, exposes, or edge ids.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub composes: Vec<ComponentRef>,
    pub pos: Pos,
}

pub const GENERIC_COMPONENT_KIND: &str = "component";

/// Component-kind keyword from a `.march` component declaration. Permissive by
/// construction: the parser accepts any identifier and the linker validates it
/// against the `.mtypes` vocabulary, matching the existing §8.1 pattern.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ComponentKind(String);

impl ComponentKind {
    pub fn new(s: impl Into<String>) -> Self {
        Self(s.into())
    }

    pub fn generic() -> Self {
        Self(GENERIC_COMPONENT_KIND.to_string())
    }

    pub fn from_literal(s: &str) -> Self {
        Self(s.to_string())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn is_generic(&self) -> bool {
        self.0 == GENERIC_COMPONENT_KIND
    }

    pub fn into_inner(self) -> String {
        self.0
    }
}

impl Default for ComponentKind {
    fn default() -> Self {
        Self::generic()
    }
}

impl std::fmt::Display for ComponentKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl From<&str> for ComponentKind {
    fn from(value: &str) -> Self {
        Self::from_literal(value)
    }
}

impl From<String> for ComponentKind {
    fn from(value: String) -> Self {
        Self::new(value)
    }
}

impl AsRef<str> for ComponentKind {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

/// Name reference parsed from a component's `composes:` attribute (see
/// `parse_component_refs` / `KW_COMPOSES` in `mast_lang_parser`, populating
/// [`Component::composes`]). Kept separate from plain `String` to prevent
/// accidental mixing with component kinds, ports, or edge ids during
/// composition validation and graph lowering.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ComponentRef(String);

impl ComponentRef {
    pub fn new(s: impl Into<String>) -> Self {
        Self(s.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<&str> for ComponentRef {
    fn from(value: &str) -> Self {
        Self::new(value)
    }
}

impl From<String> for ComponentRef {
    fn from(value: String) -> Self {
        Self::new(value)
    }
}

impl AsRef<str> for ComponentRef {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

/// L6 edge declaration parsed from the `Edges` block. Per R5
/// `edge_decl_struct_shape`: `edge_type: None` indicates the empty-bracket
/// case requiring {default_edge_type} resolution by the linker. There is
/// NO `bidirectional` field (directed-only in v1 per R7 `NOT bidirectional`)
/// and NO `chain` field (mixins dropped per the Boundary out clause).
///
/// Named `EdgeDecl` (not `Edge`) to avoid colliding with the `Edge` ADT
/// owned by `internal/graph-core/` per `corpus-graph-unification`.
///
/// `proof` carries the optional source-link or justification that
/// makes an edge well-formed (R23). An edge with `proof: None` is
/// flagged by the linter as `edge-unproven` at warning severity.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EdgeDecl {
    pub id: String,
    pub from: String,
    pub to: String,
    /// `None` means empty brackets `-[]->` — defaults are resolved by the
    /// linker against the project's `.mtypes` `default-edge-type:` per
    /// R7 `empty_bracket_requires_default`.
    pub edge_type: Option<String>,
    /// Optional R23 edge-proof. `FileRef` and `Note` are mutually
    /// exclusive at the surface (the grammar's `edge_proof` alternation
    /// guarantees it), so modelling them as a single sum-typed Option
    /// makes that exclusion structural — the linter cannot accidentally
    /// see "both proof and note set" on a single edge.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub proof: Option<EdgeProof>,
    /// Zero-or-more `!<type>[(status)]` edge-debt annotations appended after
    /// the optional proof (mast/3 `edge_debt` production). Empty for edges
    /// carrying no debt; `skip_serializing_if` keeps the wire format parity
    /// with pre-debt fixtures (no `debt: []` noise), matching the PR5a
    /// empty-vec convention.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub debt: Vec<EdgeDebt>,
    /// Optional `reason:` continuation line at the body indent. MANDATORY for
    /// a `!debt` annotation (linter-enforced), optional for the four specific
    /// debt types. `None` when no continuation line follows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    pub pos: Pos,
}

/// R23 `edge_proof`: the trailing justification on an L6 edge line.
/// Closed sum — the grammar admits exactly two shapes and the parser
/// constructs only these variants. Making it a sum (rather than two
/// parallel `Option<String>` fields) eliminates the eight-state
/// "both set / both unset / left set / right set" product and the
/// associated defensive matching downstream.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", content = "value", rename_all = "camelCase")]
pub enum EdgeProof {
    /// `@file=<path>[#Symbol|:Method]` — the raw FileRef literal,
    /// including the `@file=` prefix so it round-trips through the
    /// formatter byte-identically. The linker validates path existence
    /// and the `#Symbol` / `:Method` substring against the file's
    /// contents.
    FileRef(String),
    /// `note: <text>` — free-form prose justification for an edge that
    /// is real but not source-linkable (workflows, config, runtime).
    Note(String),
}

/// Edge-debt classifier (`!<type>`) parsed from a `.march` edge line per
/// the mast/3 `debt_type` production. The closed vocabulary is the five
/// specific markers below; `Unknown(String)` is the §8.1 permissive escape
/// hatch — the parser preserves whatever token it saw (e.g. `!frobnicate`)
/// so the linter can reject it with `edge-debt/unknown-type` rather than
/// the parser swallowing or crashing on out-of-vocab input. This mirrors
/// the `Direction::Unknown` / `Lifecycle::Unknown` permissive pattern.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DebtType {
    /// `!bypass` — edge bypasses an expected intermediate layer.
    Bypass,
    /// `!dep-inversion` — edge direction violates intended dependency flow.
    DepInversion,
    /// `!dup-path` — duplicate path; same data reachable via a shorter route.
    DupPath,
    /// `!overreach` — component accesses more of the target than its role warrants.
    Overreach,
    /// `!debt` — generic technical-debt marker. REQUIRES a `reason:` per the
    /// migration plan ([F12]): the catch-all must carry prose.
    Debt,
    /// Out-of-vocabulary debt token preserved verbatim for the linter to
    /// reject (`edge-debt/unknown-type`). Never produced by a valid file.
    Unknown(String),
}

impl DebtType {
    /// The canonical wire/source string for the type (without the leading
    /// `!`). Round-trips through the formatter byte-identically.
    pub fn as_str(&self) -> &str {
        match self {
            DebtType::Bypass => "bypass",
            DebtType::DepInversion => "dep-inversion",
            DebtType::DupPath => "dup-path",
            DebtType::Overreach => "overreach",
            DebtType::Debt => "debt",
            DebtType::Unknown(s) => s.as_str(),
        }
    }

    /// Permissive parse: maps a debt-type word to a variant, preserving any
    /// out-of-vocab literal in `Unknown` so the linter can flag it.
    pub fn from_str_permissive(s: &str) -> Self {
        match s {
            "bypass" => DebtType::Bypass,
            "dep-inversion" => DebtType::DepInversion,
            "dup-path" => DebtType::DupPath,
            "overreach" => DebtType::Overreach,
            "debt" => DebtType::Debt,
            other => DebtType::Unknown(other.to_string()),
        }
    }

    /// True for the closed five in-vocab markers; false for `Unknown`.
    pub fn is_known(&self) -> bool {
        !matches!(self, DebtType::Unknown(_))
    }
}

impl Serialize for DebtType {
    fn serialize<S>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(self.as_str())
    }
}

/// Edge-debt status lifecycle (`(status)`) parsed from a `.march` edge line
/// per the mast/3 `debt_status` production. `Ack` is the default when the
/// parenthesised status is omitted. `Unknown(String)` preserves out-of-vocab
/// status literals for the linter, mirroring `DebtType::Unknown`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DebtStatus {
    /// `ack` — acknowledged; default when parens are omitted.
    Ack,
    /// `pending` — fix is in progress or planned.
    Pending,
    /// `resolved` — debt addressed; annotation kept for history.
    Resolved,
    /// Out-of-vocabulary status literal preserved verbatim for the linter.
    Unknown(String),
}

impl DebtStatus {
    /// The canonical wire/source string for the status.
    pub fn as_str(&self) -> &str {
        match self {
            DebtStatus::Ack => "ack",
            DebtStatus::Pending => "pending",
            DebtStatus::Resolved => "resolved",
            DebtStatus::Unknown(s) => s.as_str(),
        }
    }

    /// Permissive parse preserving out-of-vocab literals in `Unknown`.
    pub fn from_str_permissive(s: &str) -> Self {
        match s {
            "ack" => DebtStatus::Ack,
            "pending" => DebtStatus::Pending,
            "resolved" => DebtStatus::Resolved,
            other => DebtStatus::Unknown(other.to_string()),
        }
    }
}

impl Serialize for DebtStatus {
    fn serialize<S>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(self.as_str())
    }
}

/// One edge-debt annotation: a `!<type>[(status)]` token on a `.march` edge
/// line. Modelled as a product of the (permissive) classifier and status so
/// that the linter validates each independently. Status defaults to
/// [`DebtStatus::Ack`] when the parenthesised form is omitted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EdgeDebt {
    pub kind: DebtType,
    pub status: DebtStatus,
}

/// `.mtypes` edge-type declaration. Carries the edge-type name and the
/// indented `<attr-key>: <value>` attribute body lines verbatim per
/// R9 `edge_types_block`.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EdgeTypeDecl {
    pub name: String,
    /// Attribute body lines as `(key, value)` pairs in document order.
    pub attrs: Vec<(String, String)>,
    pub pos: Pos,
}

/// `.mtypes` component-type declaration. Structurally parallel to
/// [`EdgeTypeDecl`] but uses [`ComponentKind`] for the declared vocabulary key
/// so component-kind values cannot be confused with edge-type names.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ComponentTypeDecl {
    pub name: ComponentKind,
    /// Attribute body lines as `(key, value)` pairs in document order.
    pub attrs: Vec<(String, String)>,
    pub pos: Pos,
}

/// Line-level `uses { kind:name, ... } from <spec-id>` statement. Models a
/// programming-language-style import: a typed list of entities pulled
/// into the importing file's local namespace from a target spec or
/// domain identified by its `spec:` header value. Layer-agnostic — both
/// `.mspec` and `.march` files consume the same shape.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsesStatement {
    /// Entries between `{` and `}`. Order is preserved for diagnostics.
    pub entries: Vec<UsesEntry>,
    /// The `<spec-id>` after `from`. References the target spec by its
    /// `spec:` header value — not a file path. Resolver maps it to a
    /// file via the corpus discovery walker.
    pub from: String,
    pub pos: Pos,
}

/// One entry in a `uses { ... }` list — a `kind:name` pair. `kind`
/// is a [`UsesKind`] closed enum (open registry escape hatch via
/// `Unknown(String)` per §8.1); `name` is the entity identifier in the
/// target file.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsesEntry {
    pub kind: UsesKind,
    pub name: String,
    pub pos: Pos,
}

impl Default for UsesEntry {
    fn default() -> Self {
        UsesEntry {
            kind: UsesKind::Unknown(String::new()),
            name: String::new(),
            pos: Pos::default(),
        }
    }
}

/// Closed kind taxonomy for [`UsesEntry`]. The grammar restricts the
/// `kind` slot to `component | edge | edge-type | rule | define | spec`;
/// anything outside that set parses but lands in `Unknown(literal)` so
/// the linter can flag it (`uses/unknown-kind`). This mirrors the
/// permissive-constructor pattern used by `Direction` / `Lifecycle` per
/// §8.1: the parser MUST produce a partial AST on invalid input, so the
/// typed wrapper carries an escape hatch rather than refusing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UsesKind {
    Component,
    Edge,
    EdgeType,
    Rule,
    Define,
    Spec,
    /// §8.1 escape hatch — preserves the source literal so the linter
    /// can name the bad value in the diagnostic. In-crate producers
    /// never construct `Unknown(_)` for a value that matches the
    /// closed set; `from_literal` routes known names to the typed
    /// variants.
    Unknown(String),
}

impl UsesKind {
    /// Wire-string for a kind, used by the formatter, debug printer,
    /// and serializer. Round-trips with `from_literal`.
    pub fn as_str(&self) -> &str {
        match self {
            UsesKind::Component => "component",
            UsesKind::Edge => "edge",
            UsesKind::EdgeType => "edge-type",
            UsesKind::Rule => "rule",
            UsesKind::Define => "define",
            UsesKind::Spec => "spec",
            UsesKind::Unknown(s) => s.as_str(),
        }
    }

    /// Parse a kind literal from the source. Unknown values land in
    /// `Unknown(literal)` so the linter can name the bad value.
    pub fn from_literal(s: &str) -> Self {
        match s {
            "component" => UsesKind::Component,
            "edge" => UsesKind::Edge,
            "edge-type" => UsesKind::EdgeType,
            "rule" => UsesKind::Rule,
            "define" => UsesKind::Define,
            "spec" => UsesKind::Spec,
            other => UsesKind::Unknown(other.to_string()),
        }
    }

    /// True when this kind lies inside the closed grammar set.
    pub fn is_known(&self) -> bool {
        !matches!(self, UsesKind::Unknown(_))
    }
}

impl Serialize for UsesKind {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

// Reverse of the bare-string `Serialize`: route the literal back through
// `from_literal` so the closed kind set maps to typed variants and any other
// string is preserved in `Unknown(s)` (§8.1). Total — every string
// deserializes.
impl<'de> serde::Deserialize<'de> for UsesKind {
    fn deserialize<D: serde::Deserializer<'de>>(de: D) -> std::result::Result<Self, D::Error> {
        let s = String::deserialize(de)?;
        Ok(UsesKind::from_literal(&s))
    }
}

/// Top-level AST for an L5 `.mtypes` file. Shape parallels `MarchFile` —
/// the shared front-end (header, References, Targets, Depends on,
/// Define, Exports, Boundary, Invariants) is reused verbatim per
/// `lang-march` R4 `shared_front_end`. The body field (`edge_types`)
/// carries the L5-specific edge-type vocabulary per `lang-march` R9.
///
/// Phase 2 Task 2.2 introduces this struct as the third arm of the
/// {ast_sum_type}; the `edge_types` body is populated by Task 2.4's
/// `parse_mtypes_body` helper. Until then, `parse_tokens(_, FileKind::MarchTypes)`
/// returns an `MtypesFile` with the shared front-end populated and an empty
/// `edge_types` vec.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MtypesFile {
    pub header_fields: Vec<HeaderField>,
    pub references: Vec<RefEntry>,
    pub uses: Vec<UsesStatement>,
    pub targets: Vec<RefEntry>,
    pub deps: Vec<Dependency>,
    pub defines: Vec<DefineEntry>,
    pub exports: Vec<ExportEntry>,
    pub boundary: Vec<BoundaryEntry>,
    /// L5 edge-type declarations within the `EdgeTypes` block per
    /// `lang-march` R9. Empty until Task 2.4 lands the body parser.
    pub edge_types: Vec<EdgeTypeDecl>,
    /// L5 component-type declarations within the future `ComponentTypes` block
    /// from `march-typing`. Empty until the parser phase wires that block.
    pub component_types: Vec<ComponentTypeDecl>,
    pub pos: Pos,
}

// ── Ast sum-type (`lang-march` R4: unified_parser_entry) ───────────────────
//
// `Ast` is the return type of the unified parser entry `parse_tokens(tokens,
// kind)`. Per `lang-march` R4's `one_parser_entry` invariant, `lang/parser`
// exposes exactly one signature that produces all three top-level AST shapes
// — distinguishing which shape was produced via this sum type. The variants
// align 1:1 with `FileKind` so the dispatching layer can pattern-match on
// either side without a translation layer.
//
// The legacy `parse(input: &str) -> (SpecFile, Vec<ParseError>)` convenience
// wrapper narrows `Ast::Mspec(sf)` back to `SpecFile` for the ~30 existing
// callers that have not been migrated to the typed-`Ast` surface.

/// Top-level AST sum produced by `parse_tokens(tokens, kind)`. Variants align
/// with `FileKind` 1:1; the wrapper for `FileKind::Mspec` is `SpecFile`, for
/// `FileKind::March` it is `MarchFile`, and for `FileKind::MarchTypes` it is
/// `MtypesFile`.
///
/// `clippy::large_enum_variant` is allowed here intentionally: `SpecFile` is
/// the load-bearing variant (~544 bytes) and is constructed on every parse,
/// so boxing it would impose a heap allocation on the dominant code path
/// (the legacy `parse(input)` wrapper). The other variants are similarly
/// front-end-heavy by design and benefit from staying inline for the same
/// reason. The size disparity mirrors the existing `clippy::result_large_err`
/// allow on the parser's `Result<Parser<Active>, Parser<Bailed>>` typestate.
#[derive(Debug, Clone, Serialize)]
#[serde(untagged)]
#[allow(clippy::large_enum_variant)]
pub enum Ast {
    Mspec(SpecFile),
    March(MarchFile),
    MarchTypes(MtypesFile),
}

impl Ast {
    /// Returns the `FileKind` tag for this AST. Convenient for callers that
    /// want to round-trip through the dispatch layer without an explicit
    /// pattern match.
    pub fn kind(&self) -> FileKind {
        match self {
            Ast::Mspec(_) => FileKind::Mspec,
            Ast::March(_) => FileKind::March,
            Ast::MarchTypes(_) => FileKind::MarchTypes,
        }
    }

    /// Narrows to `&SpecFile` when this is an `Mspec` variant; returns `None`
    /// otherwise. Used by the legacy `parse(input)` wrapper.
    pub fn as_mspec(&self) -> Option<&SpecFile> {
        match self {
            Ast::Mspec(s) => Some(s),
            _ => None,
        }
    }

    /// Consumes the `Ast` and returns the inner `SpecFile` if this is an
    /// `Mspec` variant. Used by the legacy `parse(input)` wrapper to narrow
    /// back to the pre-march entry shape.
    pub fn into_mspec(self) -> Option<SpecFile> {
        match self {
            Ast::Mspec(s) => Some(s),
            _ => None,
        }
    }

    /// Narrows to `&MarchFile` when this is a `March` variant.
    pub fn as_march(&self) -> Option<&MarchFile> {
        match self {
            Ast::March(m) => Some(m),
            _ => None,
        }
    }

    /// Narrows to `&MtypesFile` when this is a `MarchTypes` variant.
    pub fn as_mtypes(&self) -> Option<&MtypesFile> {
        match self {
            Ast::MarchTypes(m) => Some(m),
            _ => None,
        }
    }
}

impl Default for Ast {
    fn default() -> Self {
        Ast::Mspec(SpecFile::default())
    }
}

// ── AsciiBuffer: corpus-wide ASCII-only input refinement ────────────────────
//
// `specs/lsp-adapter.mspec` ratifies a corpus-wide ASCII-only content
// convention. Pre-refinement, every `.mspec` / `.march` / `.mtypes` file
// flowed into the lexer as a raw `&str`; any non-ASCII byte slipped through
// silently and broke downstream tools that assume one byte == one Unicode
// code point == one UTF-16 code unit (e.g. the LSP `Position.character`
// UTF-16 default; `Pos.col` byte counts).
//
// `AsciiBuffer` is the parse-don't-validate enforcement: every lexer and
// parser entry point now takes `&AsciiBuffer`, not `&str`, so the type
// system proves the input was checked exactly once at the file-read
// boundary. The private inner `String` field is the load-bearing piece:
// no `From<String>`, no `From<&str>`, no `Deref<Target = String>`, no
// public field — construction goes through `AsciiBuffer::parse` only.

/// A buffer whose contents have been verified to contain only the byte
/// set `[0x09, 0x0A, 0x0D, 0x20..=0x7E]` (tab, LF, CR, printable ASCII).
/// Under this restriction one UTF-8 byte equals one Unicode code point
/// equals one UTF-16 code unit, so byte offsets, `Pos.col` counts, and
/// LSP `Position.character` counts are observationally identical.
///
/// Constructed only via [`AsciiBuffer::parse`]. The private inner field
/// is the load-bearing piece — no `From<String>`, no `From<&str>`, no
/// `Deref<Target = String>`, no public field. Downstream consumers
/// (`mast_lang_lexer`, `mast_lang_parser`, `mast_lint`, `mast_cli`) take
/// `&AsciiBuffer` and the type system proves the input was checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AsciiBuffer(String);

/// Error returned by [`AsciiBuffer::parse`] when the input contains any
/// byte outside the allowed set. Carries the offending byte plus its
/// `(offset, line, col)` position for diagnostic attribution.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("non-ASCII byte 0x{byte:02x} at offset {offset} (line {line}, col {col})")]
pub struct NonAsciiByte {
    /// The first byte whose value is outside `[0x09, 0x0A, 0x0D, 0x20..=0x7E]`.
    pub byte: u8,
    /// 0-based byte offset into the original input where the violation was
    /// detected.
    pub offset: usize,
    /// 1-based line number (counted across `\n` separators) where the
    /// violation was detected.
    pub line: usize,
    /// 1-based column within the line, in bytes. Under the ASCII-only
    /// convention this equals the UTF-16 / Unicode column.
    pub col: usize,
}

impl AsciiBuffer {
    /// Returns the input wrapped in an `AsciiBuffer` if every byte is in
    /// the allowed set `[0x09, 0x0A, 0x0D, 0x20..=0x7E]` (tab, LF, CR,
    /// printable ASCII), or `NonAsciiByte` naming the first violation.
    ///
    /// Walks the input once. Hot path is the common case (all ASCII):
    /// the loop body is a single range check per byte plus a branch on
    /// `\n` to keep the line/col counters accurate.
    pub fn parse(s: String) -> std::result::Result<Self, NonAsciiByte> {
        let mut line: usize = 1;
        let mut col: usize = 1;
        for (offset, &b) in s.as_bytes().iter().enumerate() {
            let ok = b == 0x09 || b == 0x0A || b == 0x0D || (0x20..=0x7E).contains(&b);
            if !ok {
                return Err(NonAsciiByte {
                    byte: b,
                    offset,
                    line,
                    col,
                });
            }
            if b == b'\n' {
                line += 1;
                col = 1;
            } else {
                col += 1;
            }
        }
        Ok(AsciiBuffer(s))
    }

    /// Returns a `&str` view over the verified contents. The lexer reads
    /// the underlying string via this accessor; downstream code threads
    /// the typed `&AsciiBuffer` until the final read site.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Length in bytes of the verified buffer. Equal to the character
    /// count and the UTF-16 code-unit count under the ASCII-only
    /// invariant.
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Returns `true` if the buffer is empty. Provided alongside
    /// [`AsciiBuffer::len`] to satisfy the conventional clippy lint.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

#[cfg(test)]
mod file_ref_tests {
    use super::*;

    #[test]
    fn fragment_hash_symbol() {
        assert_eq!(file_ref_fragment("a/b.rs#Sym"), Some("Sym"));
    }

    #[test]
    fn fragment_colon_method() {
        assert_eq!(file_ref_fragment("a/b.rs:meth"), Some("meth"));
    }

    #[test]
    fn fragment_none_plain_path() {
        assert_eq!(file_ref_fragment("a/b.rs"), None);
    }

    #[test]
    fn fragment_with_atfile_prefix_hash() {
        assert_eq!(file_ref_fragment("@file=a/b.rs#Sym"), Some("Sym"));
    }

    #[test]
    fn fragment_with_atfile_prefix_colon() {
        assert_eq!(file_ref_fragment("@file=a/b.rs:meth"), Some("meth"));
    }

    #[test]
    fn fragment_with_atfile_prefix_none() {
        assert_eq!(file_ref_fragment("@file=a/b.rs"), None);
    }

    #[test]
    fn path_unchanged_hash() {
        assert_eq!(file_ref_path("a/b.rs#Sym"), "a/b.rs");
    }

    #[test]
    fn path_unchanged_colon() {
        assert_eq!(file_ref_path("a/b.rs:meth"), "a/b.rs");
    }

    #[test]
    fn path_unchanged_plain() {
        assert_eq!(file_ref_path("a/b.rs"), "a/b.rs");
    }
}

#[cfg(test)]
mod ascii_buffer_tests {
    use super::*;

    #[test]
    fn empty_string_is_ascii() {
        let b = AsciiBuffer::parse(String::new()).expect("empty is ASCII");
        assert_eq!(b.as_str(), "");
        assert!(b.is_empty());
    }

    #[test]
    fn pure_ascii_round_trips() {
        let s = "lang: mast/2\nspec: x\nstatus: pending\nversion: 1\n";
        let b = AsciiBuffer::parse(s.to_string()).expect("pure ASCII");
        assert_eq!(b.as_str(), s);
        assert_eq!(b.len(), s.len());
    }

    #[test]
    fn tab_lf_cr_allowed() {
        let s = "a\tb\nc\rd";
        let b = AsciiBuffer::parse(s.to_string()).expect("tab/lf/cr OK");
        assert_eq!(b.as_str(), s);
    }

    #[test]
    fn all_printable_ascii_allowed() {
        let mut s = String::new();
        for b in 0x20u8..=0x7Eu8 {
            s.push(b as char);
        }
        let buf = AsciiBuffer::parse(s.clone()).expect("printable ASCII");
        assert_eq!(buf.as_str(), s);
    }

    #[test]
    fn smart_quote_rejected() {
        // U+2019 RIGHT SINGLE QUOTATION MARK, UTF-8 bytes 0xE2 0x80 0x99.
        let s = "hello \u{2019}world".to_string();
        let err = AsciiBuffer::parse(s).expect_err("smart quote rejected");
        assert_eq!(err.byte, 0xE2);
        assert_eq!(err.offset, 6);
        assert_eq!(err.line, 1);
        assert_eq!(err.col, 7);
    }

    #[test]
    fn nul_byte_rejected() {
        let s = "ok\0bad".to_string();
        let err = AsciiBuffer::parse(s).expect_err("NUL rejected");
        assert_eq!(err.byte, 0x00);
        assert_eq!(err.offset, 2);
        assert_eq!(err.line, 1);
        assert_eq!(err.col, 3);
    }

    #[test]
    fn delete_byte_rejected() {
        // 0x7F (DEL) is outside the printable range.
        let s = "x\x7Fy".to_string();
        let err = AsciiBuffer::parse(s).expect_err("DEL rejected");
        assert_eq!(err.byte, 0x7F);
        assert_eq!(err.offset, 1);
    }

    #[test]
    fn line_col_tracks_across_newlines() {
        // Non-ASCII byte on line 3, col 2.
        let s = "ok\nfine\nx\u{00A9}".to_string();
        let err = AsciiBuffer::parse(s).expect_err("copyright rejected");
        assert_eq!(err.byte, 0xC2); // UTF-8 lead byte for U+00A9
        assert_eq!(err.line, 3);
        assert_eq!(err.col, 2);
    }

    #[test]
    fn error_display_contains_position() {
        let err = AsciiBuffer::parse("\u{2019}".to_string()).expect_err("non-ASCII");
        let msg = err.to_string();
        assert!(msg.contains("0xe2"), "msg = {msg:?}");
        assert!(msg.contains("offset 0"), "msg = {msg:?}");
        assert!(msg.contains("line 1"), "msg = {msg:?}");
        assert!(msg.contains("col 1"), "msg = {msg:?}");
    }

    #[test]
    fn clone_preserves_contents() {
        let b = AsciiBuffer::parse("abc".to_string()).expect("ASCII");
        let c = b.clone();
        assert_eq!(b, c);
    }
}

// ── SpecKind (`lint-kind-dispatch` R1–R3) ─────────────────────────────────────
//
// Six-variant closed enum tagging the value of the `kind:` header field on a
// `.mspec` file. The enum drives per-file lint dispatch: `kind_dispatch(kind)`
// in `mast_lint` routes each variant to its own static validator slice.
//
// Design mirrors `Lifecycle` / `Direction` (§8.1 contract): the constructor is
// permissive — `from_spec` accepts any `&str` and folds unrecognized values
// into `Unknown(literal)` so the linter can name the bad value. `effective()`
// maps `Unset → Feature` so the absent-kind case preserves backward
// compatibility with specs written before `kind:` was introduced.
//
// Note: `Unknown` carries a `String` payload (R1 `unknown_payload`) so the
// linter finding can name the literal. The variant is NOT `Copy` because of
// that owned `String`.

/// Closed six-variant enum representing the value of the `kind:` header field
/// on a `.mspec` file. Per `lint-kind-dispatch` R1.
///
/// Variants:
/// - `Feature` — `kind: feature` (or the effective default when the header
///   is absent, per `effective()`).
/// - `Constitution` — `kind: constitution`
/// - `Workflow` — `kind: workflow`
/// - `Component` — `kind: component`
/// - `Unset` — the `kind:` header is absent or has an empty value; treated
///   as `Feature` by `effective()`.
/// - `Unknown(String)` — the header is present but the value is not in the
///   recognized set; carries the literal for diagnostic emission.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum SpecKind {
    Feature,
    Constitution,
    Workflow,
    Component,
    /// `kind:` header absent (or empty). Treated as `Feature` by `effective()`.
    Unset,
    /// `kind:` present but value not in the recognized set. The unrecognized
    /// literal is preserved so the linter can name it in the finding message.
    Unknown(String),
}

impl SpecKind {
    /// Read the `kind:` field from a `SpecFile`'s header fields and return
    /// the matching variant. Per `lint-kind-dispatch` R2:
    ///
    /// - No `kind` field found → `Unset`
    /// - `kind` field present but trimmed value is empty → `Unset`
    /// - `"feature"` → `Feature`
    /// - `"constitution"` → `Constitution`
    /// - `"workflow"` → `Workflow`
    /// - `"component"` → `Component`
    /// - Anything else → `Unknown(literal.to_string())`
    // lint-kind-dispatch R2: SpecKind::from_spec
    pub fn from_spec(header_fields: &[HeaderField]) -> Self {
        let value = header_fields
            .iter()
            .find(|hf| hf.key == "kind")
            .map(|hf| hf.value.trim());
        match value {
            None | Some("") => SpecKind::Unset,
            Some("feature") => SpecKind::Feature,
            Some("constitution") => SpecKind::Constitution,
            Some("workflow") => SpecKind::Workflow,
            Some("component") => SpecKind::Component,
            Some(other) => SpecKind::Unknown(other.to_string()),
        }
    }

    /// Resolve `Unset` to the default kind (`Feature`), returning all other
    /// variants unchanged. Per `lint-kind-dispatch` R3.
    ///
    /// Used by the lint dispatcher to normalize the absent-kind case before
    /// routing to the per-kind validator slice.
    // lint-kind-dispatch R3: SpecKind::effective
    pub fn effective(self) -> Self {
        match self {
            SpecKind::Unset => SpecKind::Feature,
            other => other,
        }
    }
}

/// Well-formedness predicates for spec/rule identifiers, schema field names,
/// and reserved-prefix dotted keys.
///
/// These predicates centralize the inline `is_ascii_lowercase()` /
/// `is_ascii_alphanumeric()` char-class checks that previously lived in
/// `cli/src/spec.rs::valid_spec_id`, `lint/schema/src/lib.rs::is_valid_identifier`,
/// `lint/src/lib.rs::is_valid_suffix` (and others), and `lang/parser/src/lib.rs`'s
/// `parse_extends_value` body.
///
/// Lint-time-only contract (§8.1): `SpecId::from(invalid)` and
/// `RuleId::from(0)` MUST still construct, so these predicates are NEVER
/// invoked at parse time. They are called by the lint validators only.
pub mod ident {
    /// Spec identifier well-formedness: `[a-z0-9][a-z0-9-]*`.
    ///
    /// Mirrors `cli/src/spec.rs::valid_spec_id` and the parser's
    /// `parse_extends_value` char-class accept set.
    pub fn is_valid_spec_id(s: &str) -> bool {
        let mut chars = s.chars();
        match chars.next() {
            Some(c) if c.is_ascii_lowercase() || c.is_ascii_digit() => {}
            _ => return false,
        }
        chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    }

    /// Schema-extension field-name well-formedness: `[a-z][a-z0-9-]*`.
    ///
    /// Mirrors `lint/schema/src/lib.rs::is_valid_identifier`.
    pub fn is_valid_extension_field_name(s: &str) -> bool {
        let mut chars = s.chars();
        match chars.next() {
            Some(c) if c.is_ascii_lowercase() => {}
            _ => return false,
        }
        chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    }

    /// Reserved constraint-prefix suffix well-formedness: `[a-z][a-z0-9_]*`
    /// (note: underscore allowed, hyphen not — diverges from the spec-id
    /// shape).
    ///
    /// Mirrors `lint/src/lib.rs::is_valid_suffix` for `success.<name>` /
    /// `invariant.<name>` reserved-prefix dotted constraint keys.
    pub fn is_reserved_suffix(s: &str) -> bool {
        let mut chars = s.chars();
        match chars.next() {
            Some(c) if c.is_ascii_lowercase() => {}
            _ => return false,
        }
        chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
    }

    /// Decimal integer literal well-formedness — non-empty, all ASCII digits.
    ///
    /// Used as a pre-parse check before delegating to `str::parse::<u32>`
    /// (which also accepts leading `+`/`-` and handles overflow). This
    /// mirrors the inline `chars().all(is_ascii_digit)` used in lint and
    /// parser char-class scans.
    pub fn is_decimal(s: &str) -> bool {
        !s.is_empty() && s.chars().all(|c| c.is_ascii_digit())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn spec_id_examples() {
            assert!(is_valid_spec_id("core"));
            assert!(is_valid_spec_id("data-plane"));
            assert!(is_valid_spec_id("a"));
            assert!(is_valid_spec_id("9livesmaybe"));
            assert!(!is_valid_spec_id(""));
            assert!(!is_valid_spec_id("Bad"));
            assert!(!is_valid_spec_id("with space"));
            assert!(!is_valid_spec_id("-leading"));
        }

        #[test]
        fn extension_field_examples() {
            assert!(is_valid_extension_field_name("owner"));
            assert!(is_valid_extension_field_name("on-call"));
            assert!(!is_valid_extension_field_name(""));
            assert!(!is_valid_extension_field_name("9first"));
            assert!(!is_valid_extension_field_name("Capital"));
        }

        #[test]
        fn reserved_suffix_examples() {
            assert!(is_reserved_suffix("happy"));
            assert!(is_reserved_suffix("foo_bar"));
            assert!(is_reserved_suffix("a1"));
            assert!(!is_reserved_suffix(""));
            assert!(!is_reserved_suffix("Foo"));
            assert!(!is_reserved_suffix("foo-bar"));
        }

        #[test]
        fn decimal_examples() {
            assert!(is_decimal("0"));
            assert!(is_decimal("123"));
            assert!(!is_decimal(""));
            assert!(!is_decimal("-1"));
            assert!(!is_decimal("12a"));
        }
    }
}

#[cfg(test)]
mod compliance_state_tests {
    use super::*;

    /// Build a `RuleIdSet` from bare `u32`s for terse test setup.
    fn rs(ids: &[u32]) -> RuleIdSet {
        ids.iter().copied().collect()
    }

    #[test]
    fn derive_priority_ladder_waived_over_certified() {
        // A rule both certified AND waived resolves to Waived (waiver wins).
        let s = ComplianceState::derive(RuleId::new(7), false, &rs(&[7]), &rs(&[]), &rs(&[7]));
        assert_eq!(s, ComplianceState::Waived);
    }

    #[test]
    fn derive_certified_via_all_flag() {
        // `certified: yes` certifies every non-waived rule, even one not listed.
        let s = ComplianceState::derive(RuleId::new(42), true, &rs(&[]), &rs(&[]), &rs(&[]));
        assert_eq!(s, ComplianceState::Certified);
        // ...but an explicit waiver still overrides the all-flag.
        let w = ComplianceState::derive(RuleId::new(42), true, &rs(&[]), &rs(&[]), &rs(&[42]));
        assert_eq!(w, ComplianceState::Waived);
    }

    #[test]
    fn derive_certified_pending_unclaimed() {
        assert_eq!(
            ComplianceState::derive(RuleId::new(1), false, &rs(&[1]), &rs(&[2]), &rs(&[])),
            ComplianceState::Certified
        );
        assert_eq!(
            ComplianceState::derive(RuleId::new(2), false, &rs(&[1]), &rs(&[2]), &rs(&[])),
            ComplianceState::Pending
        );
        assert_eq!(
            ComplianceState::derive(RuleId::new(3), false, &rs(&[1]), &rs(&[2]), &rs(&[])),
            ComplianceState::Unclaimed
        );
    }

    #[test]
    fn or_pending_default_folds_only_unclaimed() {
        assert_eq!(
            ComplianceState::Unclaimed.or_pending_default(),
            ComplianceState::Pending
        );
        assert_eq!(
            ComplianceState::Certified.or_pending_default(),
            ComplianceState::Certified
        );
        assert_eq!(
            ComplianceState::Pending.or_pending_default(),
            ComplianceState::Pending
        );
        assert_eq!(
            ComplianceState::Waived.or_pending_default(),
            ComplianceState::Waived
        );
    }

    #[test]
    fn rule_id_sets_from_march_enforcement_view() {
        let block = ComplianceBlock {
            constitution: "c".to_string(),
            attr: ComplianceAttr::MarchEnforcement {
                tier: "baseline".to_string(),
                certified: vec![RuleId(1), RuleId(2)],
                pending: vec![RuleId(3)],
                waived: vec![(RuleId(4), "reason".to_string())],
            },
            pos: Pos::default(),
        };
        let view = block.as_march_enforcement().expect("march enforcement");
        let sets = view.rule_id_sets();
        assert_eq!(sets.certified, rs(&[1, 2]));
        assert_eq!(sets.pending, rs(&[3]));
        assert_eq!(sets.waived, rs(&[4]));
    }
}

// ── gov-compliance: compliance value-field utilities ───────────────────────────
//
// NOTE: the legacy mast/2 `.march` compliance-HEADER model
// (`ComplianceStatus` / `ComplianceEntry` / `ComplianceHeaders`,
// `parse_compliance_prefix`, `collect_compliance_block`) was removed once both
// the `.march` (L6) and `.mspec` (L7) governance consumers migrated to reading
// the mast/3 `Compliance <C>` block ([`ComplianceBlock`] /
// [`ComplianceAttr::MarchEnforcement`]) via
// [`ComplianceBlock::as_march_enforcement`]. The remaining helpers below
// (`parse_rule_id_list`, `strip_waive_justification`) are still consumed by the
// unified `Compliance` block parser.

/// Scan a comma-separated `R<n>, R<n>, …` surface, yielding one result per
/// non-empty token in source order.
///
/// This is the single tokenizer behind both rule-ID list parsers; each caller
/// applies its own collection policy (strict fail-closed vs. lossy drop).
/// Empty tokens (e.g. trailing commas) are skipped entirely so neither caller
/// sees a spurious item. A well-formed token `R<digits>` yields `Ok(n)`; any
/// other token yields `Err(original_token)` carrying the offending slice.
pub(crate) fn scan_rule_ids(s: &str) -> impl Iterator<Item = Result<u32, &str>> {
    s.split(',').filter_map(|part| {
        let trimmed = part.trim();
        if trimmed.is_empty() {
            return None;
        }
        Some(
            trimmed
                .strip_prefix('R')
                .and_then(|digits| digits.parse::<u32>().ok())
                .ok_or(trimmed),
        )
    })
}

/// Parse a comma-separated list of rule IDs from a compliance value field.
///
/// Strips any trailing quoted justification before splitting.  Each token is
/// trimmed and must match the pattern `R<digits>` (case-sensitive `R` prefix).
/// Malformed tokens (including `R` with no digits) are silently dropped — the
/// caller handles semantic validation.
///
/// Lossy collection policy over the shared [`scan_rule_ids`] scanner: keep the
/// `Ok` IDs in source order, drop the `Err` tokens, no sort or dedup. The
/// justification stripping happens up front as a separate step.
///
/// # Examples
/// ```
/// use mast_lang_ast::parse_rule_id_list;
/// assert_eq!(parse_rule_id_list("R1, R3, R7"), vec![1, 3, 7]);
/// assert_eq!(parse_rule_id_list("R2 \"justification\""), vec![2]);
/// assert_eq!(parse_rule_id_list(""), vec![]);
/// ```
pub fn parse_rule_id_list(value: &str) -> Vec<u32> {
    let (rules_part, _) = strip_waive_justification(value);
    scan_rule_ids(rules_part).flatten().collect()
}

/// Split a `waive-<C>:` value into the rule-ID list and an optional quoted
/// justification string.
///
/// The justification, if present, is the text enclosed between the outermost
/// pair of `"` quotes that appears after the rule IDs.  Returns the slice of
/// the value up to the justification (for rule-ID parsing) and the inner
/// content of the quotes.
///
/// If no closing `"` is found the entire value is returned as the first element
/// and `None` as the second.
///
/// # Examples
/// ```
/// use mast_lang_ast::strip_waive_justification;
/// let (rules, just) = strip_waive_justification("R1, R3 \"not applicable\"");
/// assert_eq!(rules, "R1, R3");
/// assert_eq!(just, Some("not applicable".to_string()));
///
/// let (rules, just) = strip_waive_justification("R1");
/// assert_eq!(rules, "R1");
/// assert_eq!(just, None);
/// ```
pub fn strip_waive_justification(value: &str) -> (&str, Option<String>) {
    let trimmed = value.trim_end();
    if !trimmed.ends_with('"') {
        return (value, None);
    }
    // Walk backward from the penultimate character to find the opening quote.
    let bytes = trimmed.as_bytes();
    if bytes.len() < 2 {
        return (value, None);
    }
    let mut i = bytes.len() - 2;
    loop {
        if bytes[i] == b'"' {
            let justification = &trimmed[i + 1..trimmed.len() - 1];
            let rules_part = trimmed[..i].trim_end();
            return (rules_part, Some(justification.to_string()));
        }
        if i == 0 {
            break;
        }
        i -= 1;
    }
    (value, None)
}

#[cfg(test)]
mod rule_id_scanner_tests {
    use super::*;

    // A malformed input exercising every scanner edge: a good ID, a bad token
    // (`RX`), an empty token (double comma), a non-`R` token, and a trailing
    // good ID — plus an out-of-order/duplicate pair so strict sort+dedup shows.
    const MALFORMED: &str = "R3, RX, , 9, R3, R1";

    #[test]
    fn strict_fail_closes_on_bad_token() {
        // The bad `RX`/`9` tokens make the strict parser reject the whole list.
        assert_eq!(TierValue::parse_rule_ids(MALFORMED), None);
        // A clean (but unsorted, duplicated) list still sorts + dedups.
        assert_eq!(
            TierValue::parse_rule_ids("R3, R1, R3, R2"),
            Some(vec![1, 2, 3])
        );
        // Empty / comma-only input is a valid empty list, not a failure.
        assert_eq!(TierValue::parse_rule_ids(" , "), Some(Vec::new()));
    }

    #[test]
    fn lossy_drops_bad_tokens_and_preserves_order() {
        // Malformed tokens vanish; order and duplicates are preserved (no dedup).
        assert_eq!(parse_rule_id_list(MALFORMED), vec![3, 3, 1]);
        // Trailing justification is stripped before scanning.
        assert_eq!(parse_rule_id_list("R5, R2 \"because\""), vec![5, 2]);
    }
}
