#![forbid(unsafe_code)]
use mast_lang_ast::Pos;
use serde::Serialize;
use std::collections::HashMap;
use std::fmt::{self, Display};

// ── Serialize derive policy (M4 / synthesis-notes.md §1.7) ──────────────────
//
// `Severity`, `FieldType`, `Cardinality`, `FieldDef`, and `Schema` all derive
// `Serialize` so downstream consumers (M5 store/inspect, M19 TextRow trait
// pair) can call `serde_json::to_value` instead of hand-shaping JSON.
//
// JSON shape choices:
//
//   * **`Severity`** is `#[serde(rename_all = "lowercase")]` so it serializes
//     as the bare strings `"info"`, `"warning"`, or `"error"`. This matches
//     the strings produced by Go's `cli/lint.go:32-37` JSON output for
//     findings (Go currently emits only "error"/"warning"; "info" is reserved
//     for schema info-level findings and matches the existing
//     `mast_store::LoadIssue.severity` stringification at
//     `rust/store/src/lib.rs:175-179`).
//   * **`FieldType`** is `#[serde(rename_all = "kebab-case")]` so the
//     variants render as the same lowercase tokens accepted by the
//     extension-schema parser (`text`, `integer`, `enum`, `spec-ref`,
//     `spec-constraint`).
//   * **`Cardinality`** is `#[serde(rename_all = "lowercase")]` so it
//     renders as `"single"` / `"multiple"`, matching the parser tokens.
//   * **`FieldDef`** uses camelCase field names (`fieldType`, `enumValues`)
//     for stylistic consistency with `mast_lang_ast` (M3).
//   * **`Schema`** uses default field names (`core`, `extension`) — already
//     lowercase, no rename needed.
//
// **No JSON output of any existing subcommand changes in M4** — this
// milestone is purely additive: it makes the producer side capable of
// serialization without migrating any consumer.

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum FieldType {
    Text,
    Integer,
    Enum,
    SpecRef,
    SpecConstraint,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Cardinality {
    Single,
    Multiple,
}

// ── SchemaCode (M10 / synthesis-notes.md §1.2 + §8.1) ──────────────────────
//
// Closed 22-variant vocabulary for the `code` field on `schema::Result`.
// Replaces the open `String` shape, which leaked identity through ad-hoc
// substring comparison and made it structurally possible for a non-vocabulary
// literal to slip into the wire output. Per §8.1 we follow the same
// partial-AST contract as `Direction` and `Lifecycle` — but here the producer
// is closed by construction (every emit site is in this crate), so an
// `Unknown(String)` escape hatch is **not** needed at this level. The §8.1
// escape hatch lives one layer up at `mast_lint::FindingCode::Unknown(...)`
// where the consumer side might encounter codes we missed at enumeration time.
//
// Wire bytes: `Display` and `Serialize` both emit the bare string token
// (`"schema/empty-element"`, etc.) matching Go's
// `lint/schema/{validate,extension,schema}.go:Code` literals. `FromStr` is
// the inverse, returning `UnknownSchemaCode` on a non-vocabulary input — this
// is only reachable via callers parsing wire input (none today).
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SchemaCode {
    EmptyElement,
    EmptyText,
    InvalidInteger,
    InvalidEnum,
    InvalidSpecRef,
    InvalidSpecConstraint,
    NoExtension,
    DuplicateField,
    CoreKeyCollision,
    MalformedLine,
    OrphanAttribute,
    BadIndent,
    UnknownAttribute,
    /// Emitted in Go from `extension.go:303` on `bufio.Scanner.Err()`. Not
    /// reachable from the Rust impl today (we use `lines()` which cannot
    /// fail) but enumerated for parity with the Go vocabulary.
    IoError,
    MissingType,
    UnknownType,
    MissingRequired,
    InvalidRequired,
    InvalidCardinality,
    MissingValues,
    InvalidValues,
    UnexpectedValues,
}

mast_internal_convert::str_enum! {
    impl SchemaCode {
        EmptyElement => "schema/empty-element",
        EmptyText => "schema/empty-text",
        InvalidInteger => "schema/invalid-integer",
        InvalidEnum => "schema/invalid-enum",
        InvalidSpecRef => "schema/invalid-spec-ref",
        InvalidSpecConstraint => "schema/invalid-spec-constraint",
        NoExtension => "schema/no-extension",
        DuplicateField => "schema/duplicate-field",
        CoreKeyCollision => "schema/core-key-collision",
        MalformedLine => "schema/malformed-line",
        OrphanAttribute => "schema/orphan-attribute",
        BadIndent => "schema/bad-indent",
        UnknownAttribute => "schema/unknown-attribute",
        IoError => "schema/io-error",
        MissingType => "schema/missing-type",
        UnknownType => "schema/unknown-type",
        MissingRequired => "schema/missing-required",
        InvalidRequired => "schema/invalid-required",
        InvalidCardinality => "schema/invalid-cardinality",
        MissingValues => "schema/missing-values",
        InvalidValues => "schema/invalid-values",
        UnexpectedValues => "schema/unexpected-values",
    }
    strict(UnknownSchemaCode);
}

mast_internal_convert::str_enum_serialize!(SchemaCode);

impl SchemaCode {
    /// `diagnostic-surface` R1 `hint_present` + R7 `quality_gate`: one-line
    /// root-cause text for this schema-validation code. Non-empty by
    /// construction — every variant returns a static literal.
    ///
    /// Hints describe **what went wrong**; the corrective form lives in
    /// [`Self::example`]. Mirrors the seeded-hint voice in
    /// `mast_lint::FindingCode::diagnostic_text`.
    pub fn hint(&self) -> &'static str {
        match self {
            SchemaCode::EmptyElement => {
                "a comma-separated multi-value field has an element that is empty after trim"
            }
            SchemaCode::EmptyText => "a required text field is blank or whitespace-only",
            SchemaCode::InvalidInteger => {
                "an integer field value is not a parseable non-negative integer"
            }
            SchemaCode::InvalidEnum => {
                "an enum field value is not one of the declared `values` choices"
            }
            SchemaCode::InvalidSpecRef => {
                "a spec-ref field value is not a valid spec identifier \
                 (lowercase letter followed by letters, digits, or hyphens)"
            }
            SchemaCode::InvalidSpecConstraint => {
                "a spec-constraint field value is not `<identifier>` or \
                 `<identifier> >= <non-negative-int>`"
            }
            SchemaCode::NoExtension => {
                "no mspec.schema extension schema was found; only the core six fields are validated"
            }
            SchemaCode::DuplicateField => {
                "an extension schema declares the same field name in more than one stanza"
            }
            SchemaCode::CoreKeyCollision => {
                "an extension field name collides with one of the six immutable core schema keys"
            }
            SchemaCode::MalformedLine => {
                "an mspec.schema line is not a well-formed `field <name>` header or `key: value` attribute"
            }
            SchemaCode::OrphanAttribute => {
                "an indented attribute appears before any `field <name>` stanza header"
            }
            SchemaCode::BadIndent => {
                "an attribute line must be indented by exactly two spaces under its `field` header"
            }
            SchemaCode::UnknownAttribute => {
                "an attribute key is not one of `type`, `required`, `cardinality`, or `values`"
            }
            SchemaCode::IoError => {
                "the extension schema file could not be read because of an underlying I/O failure"
            }
            SchemaCode::MissingType => {
                "an extension field stanza is missing the required `type` attribute"
            }
            SchemaCode::UnknownType => {
                "an extension field `type` value is not one of \
                 `text`, `integer`, `enum`, `spec-ref`, or `spec-constraint`"
            }
            SchemaCode::MissingRequired => {
                "an extension field stanza is missing the required `required` attribute"
            }
            SchemaCode::InvalidRequired => {
                "an extension field `required` attribute value is not `true` or `false`"
            }
            SchemaCode::InvalidCardinality => {
                "an extension field `cardinality` attribute value is not `single` or `multiple`"
            }
            SchemaCode::MissingValues => {
                "an extension field declared as `type: enum` has no `values` attribute listing its choices"
            }
            SchemaCode::InvalidValues => {
                "an extension field `values` list is empty or contains an empty entry"
            }
            SchemaCode::UnexpectedValues => {
                "a non-enum extension field declares a `values` attribute, which is only allowed on `type: enum`"
            }
        }
    }

    /// `diagnostic-surface` R1 `example_present` + R7 `quality_gate`: a
    /// minimal snippet showing the error in its natural shape (or the
    /// corrective form when the error is "missing" something). Non-empty
    /// by construction. Mirrors the seeded-example voice in
    /// `mast_lint::FindingCode::diagnostic_text` (mspec.schema-shaped
    /// snippets for stanza-level codes, header-shaped snippets for
    /// `.mspec` field codes).
    pub fn example(&self) -> &'static str {
        match self {
            SchemaCode::EmptyElement => "tracks: tooling, , benchmarks",
            SchemaCode::EmptyText => "title:   ",
            SchemaCode::InvalidInteger => "priority: high",
            SchemaCode::InvalidEnum => "status: shipped",
            SchemaCode::InvalidSpecRef => "epic: MyEpic",
            SchemaCode::InvalidSpecConstraint => "descends-from: parent-spec >=",
            SchemaCode::NoExtension => "# mspec.schema not found at project root",
            SchemaCode::DuplicateField => {
                "field priority\n  type: integer\n  required: true\n\nfield priority\n  type: integer\n  required: false"
            }
            SchemaCode::CoreKeyCollision => "field title\n  type: text\n  required: true",
            SchemaCode::MalformedLine => "fild owner",
            SchemaCode::OrphanAttribute => "  type: text\nfield owner\n  required: true",
            SchemaCode::BadIndent => "field owner\n    type: text\n    required: true",
            SchemaCode::UnknownAttribute => "field owner\n  type: text\n  defaul: nobody",
            SchemaCode::IoError => "# permission denied reading mspec.schema",
            SchemaCode::MissingType => "field owner\n  required: true",
            SchemaCode::UnknownType => "field owner\n  type: blob\n  required: true",
            SchemaCode::MissingRequired => "field owner\n  type: text",
            SchemaCode::InvalidRequired => "field owner\n  type: text\n  required: maybe",
            SchemaCode::InvalidCardinality => {
                "field tracks\n  type: text\n  required: false\n  cardinality: many"
            }
            SchemaCode::MissingValues => "field phase\n  type: enum\n  required: true",
            SchemaCode::InvalidValues => {
                "field phase\n  type: enum\n  required: true\n  values: alpha, , gamma"
            }
            SchemaCode::UnexpectedValues => {
                "field owner\n  type: text\n  required: true\n  values: alice, bob"
            }
        }
    }
}

/// `diagnostic-surface` R7 `exhaustive_variant_enumeration`: every
/// `SchemaCode` variant. The R7 burndown test iterates this slice and asserts
/// `hint()` and `example()` are non-empty for every entry. All variants are
/// included because `SchemaCode` is a closed-by-construction producer set —
/// the §8.1 escape hatch lives one layer up at `mast_lint::FindingCode::Unknown`.
///
/// **Maintenance contract:** adding a new variant to `SchemaCode` MUST
/// append it here and update [`EXPECTED_SCHEMA_NAMED_COUNT`]. The exhaustive
/// `match` arms in [`SchemaCode::as_str`], [`SchemaCode::hint`], and
/// [`SchemaCode::example`] force the diagnostic side at compile time; the
/// unit test `schema_code_count_matches_expected` catches the catalog side.
pub const NAMED_SCHEMA_CODES: &[SchemaCode] = &[
    SchemaCode::EmptyElement,
    SchemaCode::EmptyText,
    SchemaCode::InvalidInteger,
    SchemaCode::InvalidEnum,
    SchemaCode::InvalidSpecRef,
    SchemaCode::InvalidSpecConstraint,
    SchemaCode::NoExtension,
    SchemaCode::DuplicateField,
    SchemaCode::CoreKeyCollision,
    SchemaCode::MalformedLine,
    SchemaCode::OrphanAttribute,
    SchemaCode::BadIndent,
    SchemaCode::UnknownAttribute,
    SchemaCode::IoError,
    SchemaCode::MissingType,
    SchemaCode::UnknownType,
    SchemaCode::MissingRequired,
    SchemaCode::InvalidRequired,
    SchemaCode::InvalidCardinality,
    SchemaCode::MissingValues,
    SchemaCode::InvalidValues,
    SchemaCode::UnexpectedValues,
];

/// Expected length of [`NAMED_SCHEMA_CODES`]. Pinned for drift detection
/// alongside `mast_lint::NAMED_CODES` / `EXPECTED_NAMED_COUNT`.
pub const EXPECTED_SCHEMA_NAMED_COUNT: usize = 22;

/// Error returned by `<SchemaCode as FromStr>::from_str` when the input is
/// not a known schema-code wire string.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownSchemaCode(pub String);

impl From<String> for UnknownSchemaCode {
    fn from(s: String) -> Self {
        UnknownSchemaCode(s)
    }
}

impl Display for UnknownSchemaCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "unknown schema code: {:?}", self.0)
    }
}

impl std::error::Error for UnknownSchemaCode {}

// ── WhenClause (`lint-kind-dispatch` R12–R13) ────────────────────────────────
//
// Optional conditional guard on a `FieldDef`. When present, the field's
// requirements (type, required, cardinality) are enforced by the linter only
// when a specified header field equals a specified value.
//
// Design follows `lint-kind-dispatch` R12 (`schema_conditional`) and R14
// (`schema_code_dividing_line`): field-existence and type/cardinality checks
// that depend on another field's value belong in the schema; block-presence
// and cross-field structural invariants belong in code validators.
//
// Example extension schema syntax (per R12 `syntax`):
//   when kind equals constitution
//     field tiers
//       type: text
//       required: true
//
// The extension-schema loader will parse the `when` clause and attach it to
// each `FieldDef` nested under the clause. Currently the loader stores it
// in `FieldDef.when` but does not enforce conditional validation — that is
// wired by the header-fields validator in Phase 1 of gov-constitution.

/// Conditional activation guard for a [`FieldDef`]. When `Some`, the field's
/// requirements are enforced only when the header field named by `field` has
/// the value given by `value`. Per `lint-kind-dispatch` R12.
///
/// Example: `WhenClause { field: "kind".to_string(), value: "constitution".to_string() }`
/// means "this field is required/validated only when `kind: constitution`."
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WhenClause {
    /// The header field whose value is tested (e.g. `"kind"`).
    pub field: String,
    /// The required value of that header field (e.g. `"constitution"`).
    pub value: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FieldDef {
    pub name: String,
    pub field_type: FieldType,
    pub required: bool,
    pub cardinality: Cardinality,
    pub enum_values: Vec<String>,
    /// Optional conditional guard. When `Some`, this field's validation
    /// rules apply only when the referenced header field equals the
    /// specified value. Per `lint-kind-dispatch` R12 (`schema_conditional`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub when: Option<WhenClause>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Schema {
    pub core: Vec<FieldDef>,
    pub extension: Vec<FieldDef>,
    /// Prose line-width budget threaded from `mast.toml` (its single canonical
    /// default lives in `mast_config::DEFAULT_LINE_WIDTH`). `0` means "no budget
    /// set" and the `prose-width` validator is skipped; the CLI `check` path
    /// sets it from the resolved `Config`.
    #[serde(default)]
    pub line_width: u32,
}

impl Schema {
    /// The configured line-width budget, or `0` when none is set (the
    /// `prose-width` validator treats `0` as "no budget" and is skipped).
    pub fn effective_line_width(&self) -> usize {
        self.line_width as usize
    }
}

impl Schema {
    /// Finds a field definition by key. Core always wins on a name collision
    /// with extension fields. Returns (field, is_core).
    pub fn lookup(&self, key: &str) -> Option<(&FieldDef, bool)> {
        if let Some(f) = self.core.iter().find(|f| f.name == key) {
            return Some((f, true));
        }
        if let Some(f) = self.extension.iter().find(|f| f.name == key) {
            return Some((f, false));
        }
        None
    }
}

/// Returns the immutable six-field core schema every .mspec file must satisfy.
pub fn core_schema() -> Schema {
    Schema {
        core: vec![
            FieldDef {
                name: "lang".to_string(),
                field_type: FieldType::Enum,
                // mast/3 PR6c: `lang:` is OPTIONAL. The `FileKind` is derived
                // from the file extension by the caller, so `lang:` is no
                // longer needed to determine kind. When present its value is
                // still validated against `enum_values`; when absent, no
                // finding. (Stripping `lang:` and canonical reformat is a
                // Wave-7 `--migrate-v3` concern, not the default formatter.)
                required: false,
                cardinality: Cardinality::Single,
                // Per `custom-headers` R2 / `lang-march` R20 custom_headers_amendment:
                // `mast/2` for .mspec, `march/1` for .march, `march-types/1` for .mtypes.
                // Per-extension signature enforcement lives in the per-file lint
                // validator (separate from this syntactic enum).
                enum_values: vec![
                    "mast/2".to_string(),
                    "march/1".to_string(),
                    "march-types/1".to_string(),
                ],
                when: None,
            },
            FieldDef {
                name: "spec".to_string(),
                field_type: FieldType::Text,
                required: true,
                cardinality: Cardinality::Single,
                enum_values: vec![],
                when: None,
            },
            FieldDef {
                name: "title".to_string(),
                field_type: FieldType::Text,
                required: true,
                cardinality: Cardinality::Single,
                enum_values: vec![],
                when: None,
            },
            FieldDef {
                name: "status".to_string(),
                field_type: FieldType::Enum,
                required: true,
                cardinality: Cardinality::Single,
                enum_values: vec![
                    "draft".to_string(),
                    "pending".to_string(),
                    "queued".to_string(),
                    "active".to_string(),
                    "amended".to_string(),
                    "retired".to_string(),
                ],
                when: None,
            },
            FieldDef {
                name: "version".to_string(),
                field_type: FieldType::Integer,
                // mast/3 PR6c: `version:` is OPTIONAL and defaults to 1. The
                // parser leaves `SpecFile.version == None` when absent and the
                // formatter emits an explicit `version: 1`. When present its
                // integer value is still validated; when absent, no finding.
                required: false,
                cardinality: Cardinality::Single,
                enum_values: vec![],
                when: None,
            },
            FieldDef {
                name: "extends".to_string(),
                field_type: FieldType::SpecConstraint,
                required: false,
                cardinality: Cardinality::Single,
                enum_values: vec![],
                when: None,
            },
        ],
        // mast/3: the built-in `attached_to` extension field is retired.
        // Attachment derives from `uses { component:X } from <domain>`
        // imports; `attached_to:` is not a recognized schema field and
        // carries no special handling — a residual header is treated as an
        // ordinary unknown extension field.
        extension: vec![],
        // No budget by default; the CLI sets it from mast.toml's line_width.
        line_width: 0,
    }
}

/// Reports whether key is one of the six immutable core header fields.
pub fn is_core(key: &str) -> bool {
    matches!(
        key,
        "lang" | "spec" | "title" | "status" | "version" | "extends"
    )
}

/// Validates a single HeaderField against its FieldDef. For Multiple cardinality
/// the value is split on "," and each element validated individually.
/// Mirrors Go's schema.Validate.
///
/// ── M15 / synthesis-notes.md §6.3 T5 (trait Field) ─────────────────────────
///
/// Internally this dispatches to a `&'static dyn Field` selected from the
/// `(FieldType, Cardinality)` cross-product via `select_field`. The 10-cell
/// grid (5 field types × 2 cardinalities) collapses to one trait impl per
/// cell — see `select_field` below for the full table. All `Multiple` impls
/// share the same comma-split element loop (`split_and_validate_each`) and
/// then delegate to the corresponding `Single` impl per element, so wire
/// behavior is byte-identical to Go's `schema.Validate` (which forks on
/// `Cardinality::Multiple` first, then on `Type` per-element).
///
/// The trait is internal (`pub(crate)`) so this is a zero-API-break refactor.
pub fn validate(key: &str, value: &str, pos: Pos, def: &FieldDef) -> Vec<Result> {
    let field = select_field(&def.field_type, &def.cardinality);
    field.validate(key, value, pos, def)
}

/// Schema-internal trait collapsing the 2-level `(FieldType, Cardinality)`
/// match in `validate` into a `&'static dyn Field` lookup. Each impl handles
/// exactly one cell of the 10-cell `5 × 2` grid; the `Multiple` impls own
/// the comma-split element loop, the `Single` impls own the per-value rule.
///
/// `validate` takes the `FieldDef` so `Enum` impls can read `enum_values`.
/// All other impls ignore the `def` argument; the uniform signature is the
/// price of a single static `select_field` table — the alternative would be
/// per-impl signatures and a hand-rolled match, which is what this trait is
/// replacing.
pub(crate) trait Field: Send + Sync {
    fn validate(&self, key: &str, value: &str, pos: Pos, def: &FieldDef) -> Vec<Result>;
    /// Stable identifier for this `(FieldType, Cardinality)` cell. Used by
    /// the unit test that pins `select_field`'s totality over the closed
    /// 10-cell grid; not consumed in production code today, but kept on
    /// the trait for symmetry with M11's `Validator::name` and M12's
    /// `LinkVerifier::name`.
    #[allow(dead_code)]
    fn name(&self) -> &'static str;
}

// ── Field cell impls (10 cells / 5 types × 2 cardinalities) ────────────────
//
// Production mspec.schema (`/mspec.schema` at repo root) exercises:
//   * text/single (milestone)        — TextSingleField
//   * text/multiple (tracks)         — TextMultipleField
//   * enum/single (archetype, phase) — EnumSingleField
//   * spec-ref/single (epic)         — SpecRefSingleField
//   * spec-ref/multiple (supersedes) — SpecRefMultipleField
//
// The extension-schema test fixtures additionally exercise:
//   * integer/single (priority)      — IntegerSingleField
//   * spec-constraint/single (descends-from) — SpecConstraintSingleField
//
// That's 7 cells with concrete coverage. The remaining 3 cells
// (`integer/multiple`, `enum/multiple`, `spec-constraint/multiple`) are
// reachable via any user-authored mspec.schema, so they MUST be implemented
// for correctness even though the in-tree test corpus does not exercise
// them — they simply route through `split_and_validate_each` over the
// matching `Single` impl, identically to the Go path.

struct TextSingleField;
impl Field for TextSingleField {
    fn validate(&self, key: &str, value: &str, pos: Pos, _def: &FieldDef) -> Vec<Result> {
        validate_text(key, value, pos)
    }
    fn name(&self) -> &'static str {
        "text-single"
    }
}

struct TextMultipleField;
impl Field for TextMultipleField {
    fn validate(&self, key: &str, value: &str, pos: Pos, _def: &FieldDef) -> Vec<Result> {
        split_and_validate_each(key, value, pos, |trimmed, p| validate_text(key, trimmed, p))
    }
    fn name(&self) -> &'static str {
        "text-multiple"
    }
}

struct IntegerSingleField;
impl Field for IntegerSingleField {
    fn validate(&self, key: &str, value: &str, pos: Pos, _def: &FieldDef) -> Vec<Result> {
        validate_integer(key, value, pos)
    }
    fn name(&self) -> &'static str {
        "integer-single"
    }
}

struct IntegerMultipleField;
impl Field for IntegerMultipleField {
    fn validate(&self, key: &str, value: &str, pos: Pos, _def: &FieldDef) -> Vec<Result> {
        split_and_validate_each(key, value, pos, |trimmed, p| {
            validate_integer(key, trimmed, p)
        })
    }
    fn name(&self) -> &'static str {
        "integer-multiple"
    }
}

struct EnumSingleField;
impl Field for EnumSingleField {
    fn validate(&self, key: &str, value: &str, pos: Pos, def: &FieldDef) -> Vec<Result> {
        validate_enum(key, value, pos, &def.enum_values)
    }
    fn name(&self) -> &'static str {
        "enum-single"
    }
}

struct EnumMultipleField;
impl Field for EnumMultipleField {
    fn validate(&self, key: &str, value: &str, pos: Pos, def: &FieldDef) -> Vec<Result> {
        let enum_values = &def.enum_values;
        split_and_validate_each(key, value, pos, |trimmed, p| {
            validate_enum(key, trimmed, p, enum_values)
        })
    }
    fn name(&self) -> &'static str {
        "enum-multiple"
    }
}

struct SpecRefSingleField;
impl Field for SpecRefSingleField {
    fn validate(&self, key: &str, value: &str, pos: Pos, _def: &FieldDef) -> Vec<Result> {
        validate_spec_ref(key, value, pos)
    }
    fn name(&self) -> &'static str {
        "spec-ref-single"
    }
}

struct SpecRefMultipleField;
impl Field for SpecRefMultipleField {
    fn validate(&self, key: &str, value: &str, pos: Pos, _def: &FieldDef) -> Vec<Result> {
        split_and_validate_each(key, value, pos, |trimmed, p| {
            validate_spec_ref(key, trimmed, p)
        })
    }
    fn name(&self) -> &'static str {
        "spec-ref-multiple"
    }
}

struct SpecConstraintSingleField;
impl Field for SpecConstraintSingleField {
    fn validate(&self, key: &str, value: &str, pos: Pos, _def: &FieldDef) -> Vec<Result> {
        validate_spec_constraint(key, value, pos)
    }
    fn name(&self) -> &'static str {
        "spec-constraint-single"
    }
}

struct SpecConstraintMultipleField;
impl Field for SpecConstraintMultipleField {
    fn validate(&self, key: &str, value: &str, pos: Pos, _def: &FieldDef) -> Vec<Result> {
        split_and_validate_each(key, value, pos, |trimmed, p| {
            validate_spec_constraint(key, trimmed, p)
        })
    }
    fn name(&self) -> &'static str {
        "spec-constraint-multiple"
    }
}

/// Selects the `Field` impl for a given `(FieldType, Cardinality)` cell.
/// Total over the closed grid — every variant pair maps to exactly one impl.
pub(crate) fn select_field(t: &FieldType, c: &Cardinality) -> &'static dyn Field {
    match (t, c) {
        (FieldType::Text, Cardinality::Single) => &TextSingleField,
        (FieldType::Text, Cardinality::Multiple) => &TextMultipleField,
        (FieldType::Integer, Cardinality::Single) => &IntegerSingleField,
        (FieldType::Integer, Cardinality::Multiple) => &IntegerMultipleField,
        (FieldType::Enum, Cardinality::Single) => &EnumSingleField,
        (FieldType::Enum, Cardinality::Multiple) => &EnumMultipleField,
        (FieldType::SpecRef, Cardinality::Single) => &SpecRefSingleField,
        (FieldType::SpecRef, Cardinality::Multiple) => &SpecRefMultipleField,
        (FieldType::SpecConstraint, Cardinality::Single) => &SpecConstraintSingleField,
        (FieldType::SpecConstraint, Cardinality::Multiple) => &SpecConstraintMultipleField,
    }
}

/// Comma-splits `value`, trims each element, emits an `EmptyElement` finding
/// for blank trimmed elements, and otherwise delegates the per-element
/// validation to the supplied closure. Mirrors Go's `validateMultiple` byte
/// for byte (the empty-element message uses the same `"field %q element %d
/// is empty after trim"` template, and elements are 1-indexed).
fn split_and_validate_each<F>(key: &str, value: &str, pos: Pos, mut per_element: F) -> Vec<Result>
where
    F: FnMut(&str, Pos) -> Vec<Result>,
{
    let mut results = Vec::new();
    for (i, part) in value.split(',').enumerate() {
        let trimmed = part.trim();
        if trimmed.is_empty() {
            results.push(Result {
                severity: Severity::Error,
                code: SchemaCode::EmptyElement,
                message: format!("field {:?} element {} is empty after trim", key, i + 1),
                pos: pos.clone(),
            });
            continue;
        }
        results.extend(per_element(trimmed, pos.clone()));
    }
    results
}

fn validate_text(key: &str, value: &str, pos: Pos) -> Vec<Result> {
    if value.trim().is_empty() {
        vec![Result {
            severity: Severity::Error,
            code: SchemaCode::EmptyText,
            message: format!("field {:?} requires a non-empty text value", key),
            pos,
        }]
    } else {
        vec![]
    }
}

fn validate_integer(key: &str, value: &str, pos: Pos) -> Vec<Result> {
    let ok = value.parse::<i64>().map(|n| n >= 0).unwrap_or(false);
    if !ok {
        vec![Result {
            severity: Severity::Error,
            code: SchemaCode::InvalidInteger,
            message: format!(
                "field {:?} has invalid integer value {:?} (want non-negative integer)",
                key, value
            ),
            pos,
        }]
    } else {
        vec![]
    }
}

fn validate_enum(key: &str, value: &str, pos: Pos, enum_values: &[String]) -> Vec<Result> {
    if enum_values.iter().any(|v| v == value) {
        vec![]
    } else {
        vec![Result {
            severity: Severity::Error,
            code: SchemaCode::InvalidEnum,
            message: format!(
                "field {:?} has invalid value {:?}; want one of: {}",
                key,
                value,
                enum_values.join(", ")
            ),
            pos,
        }]
    }
}

fn is_valid_identifier(s: &str) -> bool {
    mast_lang_ast::ident::is_valid_extension_field_name(s)
}

fn validate_spec_ref(key: &str, value: &str, pos: Pos) -> Vec<Result> {
    if is_valid_identifier(value) {
        vec![]
    } else {
        vec![Result {
            severity: Severity::Error,
            code: SchemaCode::InvalidSpecRef,
            message: format!(
                "field {:?} value {:?} is not a valid spec identifier \
                 (want lowercase letter followed by letters, digits, or hyphens)",
                key, value
            ),
            pos,
        }]
    }
}

fn is_valid_spec_constraint(s: &str) -> bool {
    let rest = s.trim();
    let (ident, tail) = match rest.split_once(|c: char| c.is_whitespace()) {
        Some((i, t)) => (i, t.trim()),
        None => (rest, ""),
    };
    if !is_valid_identifier(ident) {
        return false;
    }
    if tail.is_empty() {
        return true;
    }
    let tail = tail.strip_prefix(">=").unwrap_or(tail);
    let tail = tail.trim();
    if tail.is_empty() {
        return false;
    }
    tail.parse::<i64>().map(|n| n >= 0).unwrap_or(false)
}

fn validate_spec_constraint(key: &str, value: &str, pos: Pos) -> Vec<Result> {
    if is_valid_spec_constraint(value) {
        vec![]
    } else {
        vec![Result {
            severity: Severity::Error,
            code: SchemaCode::InvalidSpecConstraint,
            message: format!(
                "field {:?} value {:?} is not a valid spec constraint \
                 (want <identifier> or <identifier> >= <non-negative-int>)",
                key, value
            ),
            pos,
        }]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Info,
    Warning,
    Error,
}

/// The gate a finding holds — the second validation axis, orthogonal to
/// [`Severity`] (ADR-014 D5 `barrier`).
///
/// `severity` answers *how much does it matter* (and is never rewritten —
/// `lint-linker-verify` I2). `barrier` answers *what does it block*. It is
/// **static per finding code** (a pure function of [`FindingCode`], no
/// per-write diffing) and **decoupled from both severity and catch-stage**:
/// e.g. `unresolved_ref` is a genuine `Error` that gates the *corpus*
/// (`Link`), not the *write*.
///
/// The write gate is one static rule: **a write is blocked iff some finding
/// has `barrier == Write`.** Because text is the source of truth (ADR-013), a
/// `Link`/`Report` finding is reported loudly but a transiently-unlinked
/// corpus stays visible and recoverable.
///
/// Ordering runs least-blocking → most-blocking (`Report < Link < Write`),
/// so `Write` is the maximum.
///
/// The barrier *values* are assigned in [`FindingCode::barrier`]. In Phase P
/// they default by emit origin (parser / per-file lint → `Write`; linker →
/// `Link`); Phase 4 reclassifies the handful that should be `Report`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Barrier {
    /// Holds no gate — neither the write nor the corpus check fails on it.
    /// Surfaced (not suppressed) for a maintainer's attention; how much it
    /// matters is carried by `severity`, NOT by this being `Report`. (Renamed
    /// from `Advisory`, which wrongly read as "ignorable".)
    Report,
    /// Blocks the corpus gate (`mast lint check`, CI) but NOT the write —
    /// cross-spec linker findings.
    Link,
    /// Blocks the write gate: the candidate file MUST NOT land while present
    /// (parse / per-file lint / manager evolution constraints).
    Write,
}

#[derive(Debug, Clone)]
pub struct Result {
    pub severity: Severity,
    pub code: SchemaCode,
    pub message: String,
    pub pos: Pos,
}

// ── Extension schema loader ──────────────────────────────────────────────────────

/// Failure modes for [`load_extension`]. M29: typed enum replacing
/// `Box<dyn std::error::Error>`. Display preserves Go's wire bytes.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum SchemaParseError {
    /// IO error reading the extension schema file (other than NotFound,
    /// which is treated as an Info-level result, not an error).
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

/// Reads and parses an mspec.schema file at the given absolute path and
/// combines it with the core schema. Mirrors Go's schema.LoadExtension.
///
/// Return semantics:
/// - `abs_path` empty or file absent → `(Some(core_schema), [info_result], None)`
/// - IO error (other than not-found) → `(None, [], Some(error))`
/// - Parse/validation errors → `(None, error_results, None)`
/// - Success → `(Some(schema_with_extension), any_info_results, None)`
///
/// **M29:** the optional error in the third tuple slot is now a typed
/// `SchemaParseError` enum (was `Box<dyn std::error::Error>`).
pub fn load_extension(abs_path: &str) -> (Option<Schema>, Vec<Result>, Option<SchemaParseError>) {
    if abs_path.is_empty() {
        return (
            Some(core_schema()),
            vec![Result {
                severity: Severity::Info,
                code: SchemaCode::NoExtension,
                message: "no mspec.schema extension schema loaded".to_string(),
                pos: Pos::default(),
            }],
            None,
        );
    }

    let content = match std::fs::read_to_string(abs_path) {
        Ok(c) => c,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return (
                Some(core_schema()),
                vec![Result {
                    severity: Severity::Info,
                    code: SchemaCode::NoExtension,
                    message: format!("no mspec.schema extension schema at {abs_path}"),
                    pos: Pos::default(),
                }],
                None,
            );
        }
        Err(e) => return (None, vec![], Some(SchemaParseError::from(e))),
    };

    let (entries, parse_results) = parse_extension_lines(&content);

    let mut results: Vec<Result> = parse_results;
    let mut seen: HashMap<String, Pos> = HashMap::new();
    let mut extensions: Vec<FieldDef> = Vec::new();

    for mut entry in entries {
        let field_results = finalize_entry(&mut entry);
        let has_errors = field_results.iter().any(|r| r.severity == Severity::Error);
        results.extend(field_results);

        if let Some(prev_pos) = seen.get(&entry.name) {
            results.push(Result {
                severity: Severity::Error,
                code: SchemaCode::DuplicateField,
                message: format!(
                    "duplicate field {:?} (first declared at line {})",
                    entry.name, prev_pos.line
                ),
                pos: entry.pos.clone(),
            });
            continue;
        }
        if is_core(&entry.name) {
            results.push(Result {
                severity: Severity::Error,
                code: SchemaCode::CoreKeyCollision,
                message: format!(
                    "extension field {:?} collides with core schema key",
                    entry.name
                ),
                pos: entry.pos.clone(),
            });
            seen.insert(entry.name.clone(), entry.pos.clone());
            continue;
        }
        seen.insert(entry.name.clone(), entry.pos.clone());

        if !has_errors {
            extensions.push(FieldDef {
                name: entry.name,
                field_type: entry.field_type,
                required: entry.required,
                cardinality: entry.cardinality,
                enum_values: entry.values,
                // Extension schema v1 does not parse `when` clauses yet;
                // the field is reserved for the `lint-kind-dispatch` R12
                // conditional enforcement feature.
                when: None,
            });
        }
    }

    if results.iter().any(|r| r.severity == Severity::Error) {
        return (None, results, None);
    }

    let mut s = core_schema();
    s.extension = extensions;
    (Some(s), results, None)
}

// ── Private helpers ──────────────────────────────────────────────────────────────

struct RawEntry {
    name: String,
    pos: Pos,
    type_set: bool,
    type_value: String,
    type_pos: Pos,
    required_set: bool,
    required_value: String,
    required_pos: Pos,
    cardinality_set: bool,
    card_value: String,
    card_pos: Pos,
    values_set: bool,
    values_value: String,
    values_pos: Pos,
    // Populated by finalize_entry.
    field_type: FieldType,
    required: bool,
    cardinality: Cardinality,
    values: Vec<String>,
}

impl RawEntry {
    fn new(name: String, pos: Pos) -> Self {
        RawEntry {
            name,
            pos,
            type_set: false,
            type_value: String::new(),
            type_pos: Pos::default(),
            required_set: false,
            required_value: String::new(),
            required_pos: Pos::default(),
            cardinality_set: false,
            card_value: String::new(),
            card_pos: Pos::default(),
            values_set: false,
            values_value: String::new(),
            values_pos: Pos::default(),
            field_type: FieldType::Text,
            required: false,
            cardinality: Cardinality::Single,
            values: Vec::new(),
        }
    }
}

const KNOWN_ATTRS: &[&str] = &["type", "required", "cardinality", "values"];

fn parse_extension_lines(content: &str) -> (Vec<RawEntry>, Vec<Result>) {
    let mut entries: Vec<RawEntry> = Vec::new();
    let mut results: Vec<Result> = Vec::new();
    let mut current_idx: Option<usize> = None;

    for (zero_based, raw) in content.lines().enumerate() {
        let line_no = zero_based + 1;

        let trimmed_left = raw.trim_start_matches([' ', '\t']);
        let trimmed = raw.trim();

        if trimmed.is_empty() {
            current_idx = None;
            continue;
        }
        if trimmed_left.starts_with('#') {
            continue;
        }

        // Measure indent in bytes (ASCII spaces/tabs).
        let indent = raw.len() - trimmed_left.len();
        let pos = Pos {
            line: line_no,
            col: 1,
        };

        if indent == 0 {
            let fields: Vec<&str> = trimmed.split_whitespace().collect();
            if fields.len() < 2 || fields[0] != "field" {
                results.push(Result {
                    severity: Severity::Error,
                    code: SchemaCode::MalformedLine,
                    message: format!(
                        "expected \"field <name>\" at line {line_no}, got {trimmed:?}"
                    ),
                    pos: pos.clone(),
                });
                current_idx = None;
                continue;
            }
            if fields.len() > 2 {
                results.push(Result {
                    severity: Severity::Error,
                    code: SchemaCode::MalformedLine,
                    message: format!(
                        "unexpected tokens after field name at line {line_no}: {trimmed:?}"
                    ),
                    pos: pos.clone(),
                });
                // Still start stanza so orphan errors are not emitted for its attributes.
            }
            entries.push(RawEntry::new(fields[1].to_string(), pos));
            current_idx = Some(entries.len() - 1);
            continue;
        }

        // Indented line.
        if current_idx.is_none() {
            results.push(Result {
                severity: Severity::Error,
                code: SchemaCode::OrphanAttribute,
                message: format!("attribute at line {line_no} is not inside a field stanza"),
                pos: pos.clone(),
            });
            continue;
        }
        if indent != 2 {
            results.push(Result {
                severity: Severity::Error,
                code: SchemaCode::BadIndent,
                message: format!(
                    "attribute at line {line_no} must be indented by exactly 2 spaces (got {indent})"
                ),
                pos: pos.clone(),
            });
            continue;
        }

        let (key, value) = match split_attribute(trimmed) {
            Some(kv) => kv,
            None => {
                results.push(Result {
                    severity: Severity::Error,
                    code: SchemaCode::MalformedLine,
                    message: format!(
                        "attribute at line {line_no} must be \"key: value\", got {trimmed:?}"
                    ),
                    pos: pos.clone(),
                });
                continue;
            }
        };

        if !KNOWN_ATTRS.contains(&key) {
            let current_name = entries[current_idx.unwrap()].name.clone();
            results.push(Result {
                severity: Severity::Error,
                code: SchemaCode::UnknownAttribute,
                message: format!("unknown attribute {key:?} on field {current_name:?}"),
                pos: pos.clone(),
            });
            continue;
        }

        let entry = &mut entries[current_idx.unwrap()];
        match key {
            "type" => {
                entry.type_set = true;
                entry.type_value = value.to_string();
                entry.type_pos = pos;
            }
            "required" => {
                entry.required_set = true;
                entry.required_value = value.to_string();
                entry.required_pos = pos;
            }
            "cardinality" => {
                entry.cardinality_set = true;
                entry.card_value = value.to_string();
                entry.card_pos = pos;
            }
            "values" => {
                entry.values_set = true;
                entry.values_value = value.to_string();
                entry.values_pos = pos;
            }
            _ => unreachable!(),
        }
    }

    (entries, results)
}

fn split_attribute(line: &str) -> Option<(&str, &str)> {
    let i = line.find(':')?;
    let key = line[..i].trim();
    let value = line[i + 1..].trim();
    if key.is_empty() {
        return None;
    }
    Some((key, value))
}

fn finalize_entry(e: &mut RawEntry) -> Vec<Result> {
    let mut results: Vec<Result> = Vec::new();

    // type: required.
    if !e.type_set {
        results.push(Result {
            severity: Severity::Error,
            code: SchemaCode::MissingType,
            message: format!("field {:?} is missing required attribute \"type\"", e.name),
            pos: e.pos.clone(),
        });
    } else {
        match e.type_value.as_str() {
            "text" => e.field_type = FieldType::Text,
            "integer" => e.field_type = FieldType::Integer,
            "enum" => e.field_type = FieldType::Enum,
            "spec-ref" => e.field_type = FieldType::SpecRef,
            "spec-constraint" => e.field_type = FieldType::SpecConstraint,
            other => {
                results.push(Result {
                    severity: Severity::Error,
                    code: SchemaCode::UnknownType,
                    message: format!("field {:?} has unknown type {:?}", e.name, other),
                    pos: e.type_pos.clone(),
                });
            }
        }
    }

    // required: required.
    if !e.required_set {
        results.push(Result {
            severity: Severity::Error,
            code: SchemaCode::MissingRequired,
            message: format!(
                "field {:?} is missing required attribute \"required\"",
                e.name
            ),
            pos: e.pos.clone(),
        });
    } else {
        match e.required_value.as_str() {
            "true" => e.required = true,
            "false" => e.required = false,
            other => {
                results.push(Result {
                    severity: Severity::Error,
                    code: SchemaCode::InvalidRequired,
                    message: format!(
                        "field {:?} has invalid \"required\" value {:?} (want true|false)",
                        e.name, other
                    ),
                    pos: e.required_pos.clone(),
                });
            }
        }
    }

    // cardinality: optional, default single.
    if e.cardinality_set {
        match e.card_value.as_str() {
            "single" => e.cardinality = Cardinality::Single,
            "multiple" => e.cardinality = Cardinality::Multiple,
            other => {
                results.push(Result {
                    severity: Severity::Error,
                    code: SchemaCode::InvalidCardinality,
                    message: format!(
                        "field {:?} has invalid \"cardinality\" value {:?} (want single|multiple)",
                        e.name, other
                    ),
                    pos: e.card_pos.clone(),
                });
                e.cardinality = Cardinality::Single;
            }
        }
    } else {
        e.cardinality = Cardinality::Single;
    }

    // values: required iff type == enum.
    match e.field_type {
        FieldType::Enum => {
            if !e.values_set {
                results.push(Result {
                    severity: Severity::Error,
                    code: SchemaCode::MissingValues,
                    message: format!(
                        "field {:?} is declared as enum but has no \"values\" attribute",
                        e.name
                    ),
                    pos: e.pos.clone(),
                });
            } else {
                match split_values(&e.values_value) {
                    Ok(vs) => e.values = vs,
                    Err(msg) => {
                        results.push(Result {
                            severity: Severity::Error,
                            code: SchemaCode::InvalidValues,
                            message: format!("field {:?} has invalid \"values\": {msg}", e.name),
                            pos: e.values_pos.clone(),
                        });
                    }
                }
            }
        }
        _ => {
            if e.values_set {
                results.push(Result {
                    severity: Severity::Error,
                    code: SchemaCode::UnexpectedValues,
                    message: format!(
                        "field {:?} is not an enum but has a \"values\" attribute",
                        e.name
                    ),
                    pos: e.values_pos.clone(),
                });
            }
        }
    }

    results
}

fn split_values(v: &str) -> std::result::Result<Vec<String>, String> {
    let parts: Vec<&str> = v.split(',').collect();
    let mut out = Vec::with_capacity(parts.len());
    for p in &parts {
        let trimmed = p.trim();
        if trimmed.is_empty() {
            return Err("empty entry in values list".to_string());
        }
        out.push(trimmed.to_string());
    }
    if out.is_empty() {
        return Err("values list is empty".to_string());
    }
    Ok(out)
}

// ── M15 unit tests ─────────────────────────────────────────────────────────

#[cfg(test)]
mod m15_field_trait_tests {
    use super::*;
    use std::collections::HashSet;

    /// Pins the contract that `select_field` is total over the 10-cell
    /// grid AND that every cell resolves to a uniquely-named impl. This
    /// is the trait-internal equivalent of `validator_names_are_unique`
    /// from M11 and `link_verifier_names_are_unique` from M12.
    #[test]
    fn select_field_returns_unique_named_impls_for_every_cell() {
        let cells: Vec<(FieldType, Cardinality)> = vec![
            (FieldType::Text, Cardinality::Single),
            (FieldType::Text, Cardinality::Multiple),
            (FieldType::Integer, Cardinality::Single),
            (FieldType::Integer, Cardinality::Multiple),
            (FieldType::Enum, Cardinality::Single),
            (FieldType::Enum, Cardinality::Multiple),
            (FieldType::SpecRef, Cardinality::Single),
            (FieldType::SpecRef, Cardinality::Multiple),
            (FieldType::SpecConstraint, Cardinality::Single),
            (FieldType::SpecConstraint, Cardinality::Multiple),
        ];
        let mut names: HashSet<&'static str> = HashSet::new();
        for (ft, card) in cells {
            let f = select_field(&ft, &card);
            let n = f.name();
            assert!(
                !n.is_empty(),
                "Field::name() must not be empty for ({:?}, {:?})",
                ft,
                card,
            );
            assert!(
                names.insert(n),
                "Field::name() must be unique across cells; duplicate {:?} for ({:?}, {:?})",
                n,
                ft,
                card,
            );
        }
        assert_eq!(names.len(), 10, "all 10 cells named distinctly");
    }
}
