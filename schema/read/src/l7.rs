#![forbid(unsafe_code)]

//! L7 spec-text GraphQL object types.
//!
//! Per `projection-schema` R2 the schema declares `Spec`, `Rule`, `Define`,
//! and `Invariant` covering today's `corpus-graph-unification` L7 surface.
//!
//! `Spec` and `Rule` are split into two (or three) `#[Object]` halves that
//! [`async_graphql::MergedObject`] composes:
//!
//! * `SpecCoreFields` / `RuleCoreFields` — hand-written field accessors over
//!   the wrapped data record (`id`, `title`, `status`, `archetype`, …).
//! * `SpecCatalog` / `RuleCatalog` — macro-generated resolvers emitted by
//!   `register_catalog_entries!`, each routing through
//!   `<X as CatalogEntry>::read(corpus, &self.0, &())` for the matching
//!   catalog entry per `projection-schema` v4 `schema_is_derived_shell`.
//! * `SpecCrossLayer` — hand-written cross-layer accessor
//!   (`attachedComponents`) per `projection-schema` `cross_layer_fields`.
//!
//! The MergedObject derive yields a single `type Spec { ... }` /
//! `type Rule { ... }` in SDL with fields in declaration order across the
//! sub-objects, byte-identically to the pre-Phase-6 hand-written impl.

use std::sync::Arc;

use async_graphql::{Context, MergedObject, Object, SimpleObject};
use mast_internal_catalog_core::CatalogEntry;
use mast_internal_catalog_macros::register_catalog_entries;
use mast_internal_graph_core::{
    CiteData, CiteTargetKind, DefineData, DepData, ExtData, InvariantData, Pos, RefData, RuleData,
    SpecData, TargetData,
};
use mast_store::Corpus;

use mast_schema_export::{Lifecycle, SourcePos};

use crate::ids::SpecIdGql;
use crate::l6::Component;

/// Project a raw [`Pos`] into the GraphQL nullable [`SourcePos`].
/// `Pos::default()` (line 0, col 0) means "no on-disk position", which is
/// the documented absence sentinel for synthesized entries per
/// `invariant.resolver_completeness`. A non-default `Pos` always maps to
/// `Some(SourcePos { ... })`.
fn pos_option(p: &Pos) -> Option<SourcePos> {
    if p.line == 0 && p.col == 0 {
        None
    } else {
        Some(p.into())
    }
}

// ─── Spec ─────────────────────────────────────────────────────────────────

// L7 spec node, exposed via [`MergedObject`] composition over three
// sub-objects: hand-written core fields, macro-generated catalog-backed
// fields, and a hand-written cross-layer field. The derive's
// `Self::type_name` resolves to `"Spec"` so the GraphQL SDL still names
// the type `Spec`. The plain `//` comments (not `///`) are deliberate so
// the SDL emission omits a leading type-level docstring, preserving
// byte-parity with the pre-Phase-6 hand-written impl.
#[derive(MergedObject, Clone, Debug)]
pub struct Spec(pub SpecCoreFields, pub SpecCatalog, pub SpecHandWritten);

impl From<SpecData> for Spec {
    fn from(d: SpecData) -> Self {
        let d = Arc::new(d);
        Spec(
            SpecCoreFields(Arc::clone(&d)),
            SpecCatalog(Arc::clone(&d)),
            SpecHandWritten(d),
        )
    }
}

/// Hand-written accessors over the wrapped [`SpecData`]. Field order here
/// is load-bearing — it determines the leading slice of the merged SDL
/// `type Spec { ... }` declaration.
#[derive(Clone, Debug)]
pub struct SpecCoreFields(pub Arc<SpecData>);

#[Object]
impl SpecCoreFields {
    async fn id(&self) -> SpecIdGql {
        SpecIdGql(self.0.spec_id.as_str().to_string())
    }
    async fn title(&self) -> &str {
        &self.0.title
    }
    async fn status(&self) -> Lifecycle {
        (&self.0.status).into()
    }
    /// Archetype header value. Sourced from the `archetype:` extension
    /// header surfaced on [`SpecData`]. The `archetype:` header is a
    /// genuinely optional extension header — most specs in the corpus do
    /// not carry it — so the resolver returns `Option<&str>` and the SDL
    /// declares `archetype: String` (without `!`) per
    /// `invariant.resolver_completeness`. `None` means the spec omits the
    /// `archetype:` header entirely; this is the documented absence
    /// semantics for an optional extension header that not every spec
    /// uses.
    async fn archetype(&self) -> Option<&str> {
        if self.0.archetype.is_empty() {
            None
        } else {
            Some(&self.0.archetype)
        }
    }
    async fn version(&self) -> u32 {
        self.0.version
    }
    async fn file_path(&self) -> &str {
        &self.0.file_path
    }
    /// Count of `Rule R<n>` headers under this spec, sourced from
    /// [`SpecData::rule_count`]. Catalog-backed scalar — surfaces on the
    /// `Spec` object so CLI list paths can render `rules=N` without
    /// issuing a second `rules { ... }` round-trip per row.
    async fn rule_count(&self) -> u32 {
        self.0.rule_count as u32
    }
    /// Count of `References` entries under this spec, sourced from
    /// [`SpecData::ref_count`].
    async fn ref_count(&self) -> u32 {
        self.0.ref_count as u32
    }
    /// Count of `Targets` entries under this spec, sourced from
    /// [`SpecData::target_count`].
    async fn target_count(&self) -> u32 {
        self.0.target_count as u32
    }
    /// Canonical formatted source text for this spec. Sourced from
    /// [`SpecData::formatted`], which the corpus pre-renders at ingest
    /// time via `mast_lang_format::format_spec`. The CLI's
    /// `mast spec read` consumes this field through the schema bridge,
    /// honoring the strict invariant that querying never re-reads the
    /// file or re-runs the formatter.
    async fn formatted(&self) -> &str {
        &self.0.formatted
    }
}

/// Macro-generated catalog-backed resolvers for `Spec`. The `#[Object]`
/// impl is emitted by `register_catalog_entries!` below; this declaration
/// names the wrapper struct that owns the per-resolver `SpecData` context.
#[derive(Clone, Debug)]
pub struct SpecCatalog(pub Arc<SpecData>);

/// Hand-written scalar-shaped catalog-backed accessors for `Spec`. The
/// macro-emitted resolvers in [`SpecCatalog`] cover only `Vec<T>`-returning
/// catalog entries; scalar-shaped catalog entries (today: `inbound` whose
/// `Output = InboundData`) keep their resolvers hand-written here per the
/// macro's documented Phase 6 carve-out.
///
/// Routes through [`mast_inspect::catalog::Inbound`] per `projection-schema`
/// v4 R13 `inbound_entry` and `data-plane` v3 R22 `canonical_lives_in_inspect`.
#[derive(Clone, Debug)]
pub struct SpecHandWritten(pub Arc<SpecData>);

#[Object]
impl SpecHandWritten {
    /// Inbound-relationship aggregate per `projection-schema` v4 R13
    /// `inbound_entry`. Routes through the
    /// [`mast_inspect::catalog::Inbound`] catalog entry; the `Inbound`
    /// GraphQL object below projects the five constituent fields
    /// (`dependedOnBy`, `extendedBy`, `sharedTargets`, `referencedBy`,
    /// `citedBy`) onto the wire.
    async fn inbound(&self, ctx: &Context<'_>) -> Inbound {
        let corpus = ctx.data_unchecked::<Arc<Corpus>>();
        let data =
            <mast_inspect::catalog::Inbound as CatalogEntry>::read(corpus.as_ref(), &self.0, &());
        Inbound::from(data)
    }
}

// ─── Rule ─────────────────────────────────────────────────────────────────

// L7 rule node. Two-way merged object: core fields (hand-written) then
// catalog-backed `cites` / `citedBy` (macro-emitted). Plain `//` comment
// (not `///`) so the SDL emission omits a type-level docstring, matching
// the pre-Phase-6 hand-written impl.
#[derive(MergedObject, Clone, Debug)]
pub struct Rule(pub RuleCoreFields, pub RuleCatalog);

impl From<RuleData> for Rule {
    fn from(d: RuleData) -> Self {
        Rule(RuleCoreFields(d.clone()), RuleCatalog(d))
    }
}

#[derive(Clone, Debug)]
pub struct RuleCoreFields(pub RuleData);

#[Object]
impl RuleCoreFields {
    async fn spec_id(&self) -> SpecIdGql {
        SpecIdGql(self.0.spec_id.as_str().to_string())
    }
    async fn rule_id(&self) -> u32 {
        self.0.rule_id.get()
    }
    async fn status(&self) -> Lifecycle {
        (&self.0.status).into()
    }
    /// Normative prefix shared by every constraint on this rule (`MUST`,
    /// `MUST NOT`, `SHOULD`, `SHOULD NOT`, or `MAY`), sourced from
    /// [`RuleData::normative_prefix`]. `None` when the rule has no
    /// constraints carrying a normative prefix or when constraints disagree
    /// on a prefix — `None` is meaningful (mixed-prefix rules exist in the
    /// corpus) and is preserved across the wire per
    /// `invariant.resolver_completeness`.
    async fn normative_prefix(&self) -> Option<String> {
        self.0.normative_prefix.clone()
    }
    /// Distinct normative prefixes used across this rule's constraints,
    /// sourced from [`RuleData::normative_prefixes`] in canonical
    /// longest-first order (`MUST NOT`, `MUST`, `SHOULD NOT`, `SHOULD`,
    /// `MAY`). Empty list when no constraint carries a normative prefix.
    ///
    /// Renamed from `chips` in the Wave 2 chips-semantics carryforward:
    /// `Rule.chips` is now reserved for lifecycle markers per
    /// `lint-per-file-chips`. The pre-rename field name is preserved on
    /// the wire as `normativePrefixes`.
    async fn normative_prefixes(&self) -> Vec<String> {
        self.0.normative_prefixes.clone()
    }
    /// Lifecycle chip(s) for this rule per `lint-per-file-chips` —
    /// the bracket-form status marker(s) emitted on rule headers in
    /// `.mspec` source. Each rule has a single status (one of `[pending]`,
    /// `[active <anchor>]`, `[amended <anchor>]`, `[retired]`) so this
    /// resolver always returns a one-element `Vec`.
    ///
    /// Current implementation emits just `[<status>]` because anchors
    /// are not tracked on [`RuleData`] today — TODO: extend `RuleData`
    /// with an `anchor: Option<String>` field (sourced from the
    /// `[active <anchor>]` / `[amended <anchor>]` rule headers) and
    /// thread it through to the projection here. The data plane
    /// widening is deferred per the Wave 2 chips-carryforward; the
    /// `[<status>]` form is the documented absence semantics until
    /// the anchor surfaces in `mast-internal-graph-core::RuleData`.
    async fn chips(&self) -> Vec<String> {
        let marker = match self.0.status {
            mast_store::Lifecycle::Pending => "[pending]".to_string(),
            mast_store::Lifecycle::Active => "[active]".to_string(),
            mast_store::Lifecycle::Amended => "[amended]".to_string(),
            mast_store::Lifecycle::Retired => "[retired]".to_string(),
            mast_store::Lifecycle::Draft => "[draft]".to_string(),
            mast_store::Lifecycle::Queued => "[queued]".to_string(),
            mast_store::Lifecycle::Unset => "[unset]".to_string(),
            mast_store::Lifecycle::Unknown(ref s) => format!("[{}]", s),
        };
        vec![marker]
    }
    /// Count of constraints under this rule, sourced from
    /// [`RuleData::constraint_count`]. Catalog-backed scalar surfaced on
    /// `Rule` so CLI list paths can render `constraints=N` without a
    /// second round-trip.
    async fn constraint_count(&self) -> u32 {
        self.0.constraint_count as u32
    }
}

#[derive(Clone, Debug)]
pub struct RuleCatalog(pub RuleData);

// ─── Macro-generated catalog resolvers ───────────────────────────────────

register_catalog_entries! {
    parent_impl SpecCatalog {
        mast_store::catalog::SpecRules => rules: Vec<Rule>,
        mast_store::catalog::SpecRefs => refs: Vec<RefEntry>,
        mast_store::catalog::SpecTargets => targets: Vec<TargetEntry>,
        mast_store::catalog::SpecDeps => deps: Vec<Dep>,
        mast_store::catalog::SpecDefines => defines: Vec<Define>,
        mast_store::catalog::SpecInvariants => invariants: Vec<Invariant>,
        mast_store::catalog::SpecExtends => extends: Vec<Extends>,
        mast_store::catalog::SpecImporters => importers: Vec<SpecIdGql>,
        mast_store::catalog::SpecImportees => importees: Vec<SpecIdGql>,
        mast_store::catalog::SpecCitedBy => cited_by: Vec<Cite>,
        mast_store::catalog::AttachedComponents => attached_components: Vec<Component>,
        mast_store::catalog::SpecBlockedBy => blocked_by: Vec<Spec>,
    }
    parent_impl RuleCatalog {
        mast_store::catalog::RuleCites => cites: Vec<Cite>,
        mast_store::catalog::RuleCitedBy => cited_by: Vec<Cite>,
    }
}

// ─── Define ───────────────────────────────────────────────────────────────

#[derive(Clone, Debug)]
pub struct Define(pub DefineData);

impl From<DefineData> for Define {
    fn from(d: DefineData) -> Self {
        Define(d)
    }
}

#[Object]
impl Define {
    async fn spec_id(&self) -> SpecIdGql {
        SpecIdGql(self.0.spec_id.as_str().to_string())
    }
    async fn key(&self) -> &str {
        &self.0.name
    }
    async fn value(&self) -> &str {
        &self.0.value
    }
    /// Source position of the Define entry. `None` only when the underlying
    /// `Pos` is the default zero-valued position — this happens when the
    /// entry was synthesized by the loader rather than read from a file,
    /// matching the documented absence semantics under
    /// `invariant.resolver_completeness`.
    async fn pos(&self) -> Option<SourcePos> {
        pos_option(&self.0.pos)
    }
}

// ─── Invariant ────────────────────────────────────────────────────────────

#[derive(Clone, Debug)]
pub struct Invariant(pub InvariantData);

impl From<InvariantData> for Invariant {
    fn from(d: InvariantData) -> Self {
        Invariant(d)
    }
}

#[Object]
impl Invariant {
    async fn spec_id(&self) -> SpecIdGql {
        SpecIdGql(self.0.spec_id.as_str().to_string())
    }
    async fn key(&self) -> String {
        format!("invariant.{}", self.0.ordinal)
    }
    async fn value(&self) -> &str {
        &self.0.text
    }
    /// mast/3 invariant number (the `1` in `Invariant I1.name`). `0` for a
    /// legacy preamble `Invariants` block entry. Exposed so consumers can
    /// address a specific invariant by `(invId, name)` per the
    /// `describe cited-by <spec> I<n>.name` form (ADR-009 Lane U / US-C).
    async fn inv_id(&self) -> u32 {
        self.0.inv_id
    }
    /// mast/3 optional `.name` suffix (the `single-source` in `I1.single-source`).
    /// `None` for the bare `I<n>` form and for legacy preamble entries.
    async fn name(&self) -> Option<&str> {
        self.0.name.as_deref()
    }
    /// mast/3 status chip (`[pending]`, `[active]`, ...). `Lifecycle::Unset` for
    /// legacy preamble `Invariants` block entries (which carry no chip). Exposed
    /// so the status/graduation projections (`describe status`, `list pending`)
    /// can surface a `[pending]` invariant the same way they surface a
    /// `[pending]` rule.
    async fn status(&self) -> Lifecycle {
        (&self.0.status).into()
    }
    /// Source position of the Invariant entry. `None` only when the entry
    /// was synthesized by the loader (e.g. a parser-recovery placeholder)
    /// and so has no on-disk pos, per `invariant.resolver_completeness`.
    async fn pos(&self) -> Option<SourcePos> {
        pos_option(&self.0.pos)
    }
    /// Every inbound citation edge whose target is this invariant
    /// (`spec.I<n>.name`). Routes through the
    /// [`mast_store::catalog::InvariantCitedBy`] catalog entry. Backs
    /// `mast describe cited-by <spec> I<n>.name` (ADR-009 Lane U / US-C).
    async fn cited_by(&self, ctx: &Context<'_>) -> Vec<Cite> {
        let corpus = ctx.data_unchecked::<Arc<Corpus>>();
        <mast_store::catalog::InvariantCitedBy as CatalogEntry>::read(corpus.as_ref(), &self.0, &())
            .into_iter()
            .map(Cite::from)
            .collect()
    }
}

// ─── Supporting record types (refs, targets, deps, extends, cites) ───────

#[derive(Clone, Debug)]
pub struct RefEntry(pub RefData);

impl From<RefData> for RefEntry {
    fn from(d: RefData) -> Self {
        RefEntry(d)
    }
}

#[Object]
impl RefEntry {
    async fn spec_id(&self) -> SpecIdGql {
        SpecIdGql(self.0.spec_id.as_str().to_string())
    }
    async fn symbol(&self) -> &str {
        &self.0.symbol
    }
    async fn file_path(&self) -> &str {
        &self.0.file_path
    }
    async fn method(&self) -> Option<&str> {
        if self.0.method.is_empty() {
            None
        } else {
            Some(&self.0.method)
        }
    }
    async fn anchor_kind(&self) -> &str {
        self.0.anchor_kind.as_str()
    }
}

#[derive(Clone, Debug)]
pub struct TargetEntry(pub TargetData);

impl From<TargetData> for TargetEntry {
    fn from(d: TargetData) -> Self {
        TargetEntry(d)
    }
}

#[Object]
impl TargetEntry {
    async fn spec_id(&self) -> SpecIdGql {
        SpecIdGql(self.0.spec_id.as_str().to_string())
    }
    async fn symbol(&self) -> &str {
        &self.0.symbol
    }
    async fn file_path(&self) -> &str {
        &self.0.file_path
    }
    async fn method(&self) -> Option<&str> {
        if self.0.method.is_empty() {
            None
        } else {
            Some(&self.0.method)
        }
    }
    async fn anchor_kind(&self) -> &str {
        self.0.anchor_kind.as_str()
    }
}

#[derive(Clone, Debug)]
pub struct Dep(pub DepData);

impl From<DepData> for Dep {
    fn from(d: DepData) -> Self {
        Dep(d)
    }
}

#[Object]
impl Dep {
    async fn importer(&self) -> SpecIdGql {
        SpecIdGql(self.0.importer_spec_id.as_str().to_string())
    }
    async fn imported(&self) -> SpecIdGql {
        SpecIdGql(self.0.imported_spec_id.as_str().to_string())
    }
    async fn min_version(&self) -> u32 {
        self.0.min_version
    }
}

#[derive(Clone, Debug)]
pub struct Extends(pub ExtData);

impl From<ExtData> for Extends {
    fn from(d: ExtData) -> Self {
        Extends(d)
    }
}

#[Object]
impl Extends {
    async fn child(&self) -> SpecIdGql {
        SpecIdGql(self.0.child_spec_id.as_str().to_string())
    }
    async fn parent(&self) -> SpecIdGql {
        SpecIdGql(self.0.parent_spec_id.as_str().to_string())
    }
}

#[derive(Clone, Debug)]
pub struct Cite(pub CiteData);

impl From<CiteData> for Cite {
    fn from(d: CiteData) -> Self {
        Cite(d)
    }
}

#[Object]
impl Cite {
    async fn citing_spec(&self) -> SpecIdGql {
        SpecIdGql(self.0.citing_spec_id.as_str().to_string())
    }
    async fn citing_rule(&self) -> u32 {
        self.0.citing_rule_id.get()
    }
    async fn target_spec(&self) -> SpecIdGql {
        SpecIdGql(self.0.target_spec_id.as_str().to_string())
    }
    async fn target_rule(&self) -> u32 {
        self.0.target_rule_id.get()
    }
    /// The cite target's kind: `"rule"` for a `spec.R<n>` rule citation,
    /// `"invariant"` for a `spec.I<n>.name` rules-section invariant citation.
    /// Read directly off the wrapped [`CiteData::target_kind`] sum (I10:
    /// scalar accessor over a field already on the wrapped data record — no
    /// new catalog entry). Drives the `describe inbound` / `describe cites`
    /// `to`-label split the CLI oracle (`CitePairRecord::from_cite`) performs.
    async fn target_kind(&self) -> &'static str {
        match &self.0.target_kind {
            CiteTargetKind::Rule => "rule",
            CiteTargetKind::Invariant { .. } => "invariant",
        }
    }
    /// The dotted `.name` handle for an invariant cite (`spec.I<n>.name`).
    /// Genuinely optional: `None` for a rule cite (no name component), and the
    /// CLI renders `R<n>` vs `I<n>.name` off this absence per I3
    /// `resolver_completeness`.
    async fn target_name(&self) -> Option<&str> {
        match &self.0.target_kind {
            CiteTargetKind::Rule => None,
            CiteTargetKind::Invariant { name } => Some(name.as_str()),
        }
    }
    async fn pos(&self) -> SourcePos {
        (&self.0.pos).into()
    }
}

// ─── Inbound (Spec.inbound projection) ────────────────────────────────────
//
// GraphQL projection of [`mast_inspect::InboundData`] for the `Spec.inbound`
// field per `projection-schema` v4 R2 `spec_type` and R13 `inbound_entry`.
// Backed by the [`mast_inspect::catalog::Inbound`] catalog entry which lives
// in `mast-inspect::catalog` per `data-plane` v3 R22
// `canonical_lives_in_inspect`. The hand-written `SpecHandWritten::inbound`
// resolver above drives the catalog entry; this object projects each field
// to GraphQL.

#[derive(Clone, Debug)]
pub struct Inbound(pub mast_inspect::InboundData);

impl From<mast_inspect::InboundData> for Inbound {
    fn from(d: mast_inspect::InboundData) -> Self {
        Inbound(d)
    }
}

#[Object]
impl Inbound {
    /// Spec IDs that import this spec one hop out.
    async fn depended_on_by(&self) -> Vec<SpecIdGql> {
        self.0
            .depended_on_by
            .iter()
            .map(|s| SpecIdGql(s.clone()))
            .collect()
    }
    /// Spec IDs whose `extends` header points at this spec one hop out.
    async fn extended_by(&self) -> Vec<SpecIdGql> {
        self.0
            .extended_by
            .iter()
            .map(|s| SpecIdGql(s.clone()))
            .collect()
    }
    /// Other specs that ALSO target the same anchor files as this spec,
    /// keyed by file path.
    async fn shared_targets(&self) -> Vec<InboundFileGroup> {
        file_groups(&self.0.shared_targets)
    }
    /// Other specs that reference (but do not target) the same anchor files
    /// as this spec, keyed by file path. Disjoint from `sharedTargets`.
    async fn referenced_by(&self) -> Vec<InboundFileGroup> {
        file_groups(&self.0.referenced_by)
    }
    /// Citation edges whose `targetSpec` matches this spec.
    async fn cited_by(&self) -> Vec<Cite> {
        self.0.cited_by.iter().cloned().map(Cite).collect()
    }
}

/// One `(file_path, spec_ids)` pair from the `sharedTargets` or
/// `referencedBy` groupings on [`Inbound`]. Surfaced as a list of objects
/// rather than a JSON scalar map so async-graphql can derive a stable wire
/// shape.
#[derive(SimpleObject, Clone, Debug)]
pub struct InboundFileGroup {
    pub file_path: String,
    pub spec_ids: Vec<SpecIdGql>,
}

// ─── XrayEdge ─────────────────────────────────────────────────────────────────
//
// Aggregated edge record for the X-Ray view. `from` and `to` are node IDs
// (spec IDs for L7 nodes, `"<domain>/<component>"` for L6 component nodes).
// `kind` mirrors the frontend's `EdgeKind` union: one of the 7 canonical
// strings the filter rail understands.

/// One aggregated edge in the X-Ray graph. Fields are `String` to
/// accommodate both L7 spec IDs and L6 component IDs on either endpoint.
#[derive(SimpleObject, Clone, Debug)]
pub struct XrayEdge {
    pub from: String,
    pub to: String,
    pub kind: String,
}

// ─── ScopeEntry (Query.scope projection) ──────────────────────────────────
//
// GraphQL projection of [`mast_inspect::ScopeEntry`] for the `Query.scope`
// field per ADR-009 Lane U / US-scope. Backed by the
// [`mast_inspect::catalog::Scope`] catalog entry which lives in
// `mast-inspect::catalog` per `data-plane` v3 R22 `canonical_lives_in_inspect`.
// `reason` is the kebab-case label (`"spec-touched"` / `"target-touched"`)
// matching the legacy CLI wire shape; `path` is the spec's `.mspec` path
// (target-touched entries report their spec path, not the touched target file).

/// One inspector-scope row: the spec brought into scope by a changed file,
/// its `.mspec` path, and why it was matched.
#[derive(SimpleObject, Clone, Debug)]
pub struct ScopeEntry {
    pub spec_id: SpecIdGql,
    pub path: String,
    pub reason: String,
}

// ─── Graduate (Query.graduate projection) ─────────────────────────────────
//
// GraphQL projection of [`mast_inspect::GraduationResult`] for the
// `Query.graduate` field per ADR-009 Lane U / US-D. Unlike every other read
// surface this is NOT backed by a pure-`Corpus` catalog entry: graduation
// re-formats a mutated `SpecFile` AST and so requires the live
// `Spec<Linked>` (the documented `graduate` exception). The resolver is a
// documented thin pass-through to `mast_inspect::graduate` (I10 carve-out).

/// One rule anchor mapping for graduation: the `[pending]` rule `ruleId` and the
/// `symbols` (References/Targets entries) that anchor it. Mirrors the CLI
/// `--anchor R<n>=symbol[,symbol]` flag.
#[derive(async_graphql::InputObject, Clone, Debug)]
pub struct AnchorInput {
    pub rule_id: i32,
    pub symbols: Vec<String>,
}

/// Preview of a spec after graduating its `[pending]` rule chips to
/// `[active $anchor ...]`: the canonical re-formatted `.mspec` text and the
/// list of rule IDs that were graduated.
#[derive(SimpleObject, Clone, Debug)]
pub struct GraduatePreview {
    pub canonical_text: String,
    pub graduated_ids: Vec<i32>,
}

impl From<mast_inspect::GraduationResult> for GraduatePreview {
    fn from(r: mast_inspect::GraduationResult) -> Self {
        GraduatePreview {
            canonical_text: r.canonical_text,
            graduated_ids: r.graduated_ids.iter().map(|id| id.get() as i32).collect(),
        }
    }
}

impl From<mast_inspect::ScopeEntry> for ScopeEntry {
    fn from(e: mast_inspect::ScopeEntry) -> Self {
        let reason = match e.reason() {
            mast_inspect::Reason::SpecTouched => "spec-touched",
            mast_inspect::Reason::TargetTouched => "target-touched",
        };
        ScopeEntry {
            spec_id: SpecIdGql(e.spec_id().as_str().to_string()),
            path: e.path().to_string(),
            reason: reason.to_string(),
        }
    }
}

impl From<mast_store::catalog::XrayEdgeItem> for XrayEdge {
    fn from(e: mast_store::catalog::XrayEdgeItem) -> Self {
        XrayEdge {
            from: e.from,
            to: e.to,
            kind: e.kind.to_string(),
        }
    }
}

/// Project a `HashMap<file_path, Vec<spec_id>>` into a sorted list of
/// [`InboundFileGroup`]s for deterministic wire-shape ordering.
fn file_groups(map: &std::collections::HashMap<String, Vec<String>>) -> Vec<InboundFileGroup> {
    let mut keys: Vec<&String> = map.keys().collect();
    keys.sort();
    keys.into_iter()
        .map(|k| InboundFileGroup {
            file_path: k.clone(),
            spec_ids: map[k].iter().map(|s| SpecIdGql(s.clone())).collect(),
        })
        .collect()
}
