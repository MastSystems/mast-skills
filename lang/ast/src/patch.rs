#![forbid(unsafe_code)]

//! Typed patch vocabulary for `.mspec` files.
//!
//! Narrow-waist relocation: the `Patch` enum, the `PatchError` enum, and the
//! pure `apply_*` mutation helpers live here in `mast-lang-ast` because they
//! depend only on lang-ast value types (`Rule`, `RuleId`, `BoundaryEntry`,
//! `Direction`, `Lifecycle`, `HeaderField`, `SpecFile`). This lets the CLI
//! re-export `Patch`/`PatchError` from `mast-lang-ast` and shed its dependency
//! on the heavy `mast-manager-core` engine crate.
//!
//! The text-driven constructors (`parse_single_rule`, `parse_single_boundary`,
//! ...) and the `PatchParseError` they return still live in `mast-manager-core`
//! because they depend on `mast-lang-parser`, which `mast-lang-ast` must not
//! depend on (it is the language-frontend leaf). `mast-manager-core::patch`
//! re-exports `Patch`/`PatchError`/the `apply_*` helpers from here so existing
//! importers (`mast-schema-write`, the `mast-cli` patch surface) keep working
//! through the same path.

use crate::{BoundaryEntry, Direction, HeaderField, Lifecycle, Rule, RuleId, SpecFile};
use thiserror::Error;

#[derive(Debug, Clone)]
pub enum Patch {
    RuleAdd(Rule),
    RuleUpdate {
        rule_id: RuleId,
        rule: Rule,
    },
    RuleRemove(RuleId),
    RuleSetStatus {
        rule_id: RuleId,
        status: Lifecycle,
        anchors: Vec<String>,
    },
    BoundaryAdd(BoundaryEntry),
    BoundaryRemove {
        direction: Direction,
        index: usize,
    },
    /// Upsert (`Some`) or remove (`None`) a single extension header field by
    /// key. The mast/3 design lifecycle (`design-lifecycle` R7/R8) authors the
    /// `design:` / `plan:` headers this way; the per-file linter then validates
    /// the value (suffix, docs_dir containment, existence). Setting `value` to
    /// `None` removes the header (idempotent if already absent).
    HeaderSet {
        key: String,
        value: Option<String>,
    },
}

#[derive(Debug, Error)]
pub enum PatchError {
    #[error("unknown rule R{0}")]
    RuleNotFound(u32),
    #[error("rule R{0} already exists")]
    RuleIdCollision(u32),
    #[error("rule ID in body (R{got}) does not match argument (R{expected})")]
    RuleIdMismatch { expected: u32, got: u32 },
    #[error("rule ID must be positive (got R0)")]
    RuleIdMustBePositive,
    #[error("boundary {} index {index} out of bounds (have {len})", direction.as_str())]
    BoundaryIndexOutOfBounds {
        direction: Direction,
        index: usize,
        len: usize,
    },
    #[error(
        "header key {0:?} is a core field and cannot be set via header-set; use spec create/write"
    )]
    CoreHeaderKey(String),
    /// manager-layer R27 `key_charset`: key must match `[a-z][a-z0-9-]*`.
    #[error(
        "header key {0:?} is invalid: must match [a-z][a-z0-9-]* (lowercase letter, then \
         lowercase letters, digits, or hyphens)"
    )]
    InvalidHeaderKey(String),
    /// manager-layer R27 `value_no_newline`: value must not contain a newline.
    #[error("header value for key {0:?} must not contain a newline character")]
    HeaderValueContainsNewline(String),
    /// Header field values must be non-empty (whitespace-only is also rejected,
    /// matching the parser's `value.is_empty()` check on the trimmed inline
    /// text -- lang/parser/src/lib.rs ~2045). This blocks the write-gate leak
    /// where `mast spec patch <id> header set design ""` would persist `design: `
    /// (empty) and then fail `lint check` (exit 2).
    #[error(
        "header value for key {0:?} must not be empty or whitespace-only; \
         use `header set {0} <value>` to set a non-empty value, \
         or `header set {0}` (without a value) to remove the field"
    )]
    HeaderValueEmpty(String),
    /// Attempted a rule/boundary/status patch on a non-mspec file kind
    /// (`.march` or `.mtypes`). Only `HeaderSet` is supported on these kinds.
    #[error(
        "patch kind {0:?} is not supported for .{1} files; \
         only `header set`/`header remove` are valid for this file kind"
    )]
    UnsupportedPatchKind(String, String),
}

impl Patch {
    /// Return a clean human-readable label for this patch kind, used in
    /// `UnsupportedPatchKind` error messages instead of truncated `{:?}` debug
    /// output.  Each label matches the CLI verb (e.g. `"rule add"`,
    /// `"boundary remove"`, `"header set"`) so error messages are actionable.
    pub fn kind_label(&self) -> &'static str {
        match self {
            Patch::RuleAdd(_) => "rule add",
            Patch::RuleUpdate { .. } => "rule update",
            Patch::RuleRemove(_) => "rule remove",
            Patch::RuleSetStatus { .. } => "rule set-status",
            Patch::BoundaryAdd(_) => "boundary add",
            Patch::BoundaryRemove { .. } => "boundary remove",
            Patch::HeaderSet { .. } => "header set",
        }
    }

    pub fn apply(self, sf: &mut SpecFile) -> Result<(), PatchError> {
        match self {
            Patch::RuleAdd(rule) => apply_rule_add(sf, rule),
            Patch::RuleUpdate { rule_id, rule } => apply_rule_update(sf, rule_id, rule),
            Patch::RuleRemove(rule_id) => apply_rule_remove(sf, rule_id),
            Patch::RuleSetStatus {
                rule_id,
                status,
                anchors,
            } => apply_rule_set_status(sf, rule_id, status, anchors),
            Patch::BoundaryAdd(entry) => apply_boundary_add(sf, entry),
            Patch::BoundaryRemove { direction, index } => {
                apply_boundary_remove(sf, direction, index)
            }
            Patch::HeaderSet { key, value } => apply_header_set(sf, key, value),
        }
    }
}

pub fn apply_rule_add(sf: &mut SpecFile, rule: Rule) -> Result<(), PatchError> {
    if rule.rule_id.get() == 0 {
        return Err(PatchError::RuleIdMustBePositive);
    }
    if sf.rules.iter().any(|r| r.rule_id == rule.rule_id) {
        return Err(PatchError::RuleIdCollision(rule.rule_id.get()));
    }
    sf.rules.push(rule);
    Ok(())
}

pub fn apply_rule_update(sf: &mut SpecFile, rule_id: RuleId, rule: Rule) -> Result<(), PatchError> {
    if rule_id.get() == 0 {
        return Err(PatchError::RuleIdMustBePositive);
    }
    if rule.rule_id != rule_id {
        return Err(PatchError::RuleIdMismatch {
            expected: rule_id.get(),
            got: rule.rule_id.get(),
        });
    }
    let idx = sf
        .rules
        .iter()
        .position(|r| r.rule_id == rule_id)
        .ok_or(PatchError::RuleNotFound(rule_id.get()))?;
    sf.rules[idx] = rule;
    Ok(())
}

pub fn apply_rule_remove(sf: &mut SpecFile, rule_id: RuleId) -> Result<(), PatchError> {
    if rule_id.get() == 0 {
        return Err(PatchError::RuleIdMustBePositive);
    }
    let idx = sf
        .rules
        .iter()
        .position(|r| r.rule_id == rule_id)
        .ok_or(PatchError::RuleNotFound(rule_id.get()))?;
    sf.rules.remove(idx);
    Ok(())
}

fn apply_rule_set_status(
    sf: &mut SpecFile,
    rule_id: RuleId,
    status: Lifecycle,
    anchors: Vec<String>,
) -> Result<(), PatchError> {
    if rule_id.get() == 0 {
        return Err(PatchError::RuleIdMustBePositive);
    }
    let idx = sf
        .rules
        .iter()
        .position(|r| r.rule_id == rule_id)
        .ok_or(PatchError::RuleNotFound(rule_id.get()))?;
    sf.rules[idx].rule_status = status;
    sf.rules[idx].anchors = anchors;
    maybe_flip_spec_status(sf);
    Ok(())
}

fn apply_boundary_add(sf: &mut SpecFile, entry: BoundaryEntry) -> Result<(), PatchError> {
    sf.boundary.push(entry);
    Ok(())
}

fn apply_boundary_remove(
    sf: &mut SpecFile,
    direction: Direction,
    index: usize,
) -> Result<(), PatchError> {
    let mut matched = 0usize;
    let mut absolute: Option<usize> = None;
    for (i, e) in sf.boundary.iter().enumerate() {
        if e.direction == direction {
            if matched == index {
                absolute = Some(i);
                break;
            }
            matched += 1;
        }
    }
    let len = sf
        .boundary
        .iter()
        .filter(|e| e.direction == direction)
        .count();
    let abs = absolute.ok_or(PatchError::BoundaryIndexOutOfBounds {
        direction,
        index,
        len,
    })?;
    sf.boundary.remove(abs);
    Ok(())
}

/// Returns `true` when `key` matches `[a-z][a-z0-9-]*` as required by
/// manager-layer R27 `key_charset`.
fn is_valid_header_key(key: &str) -> bool {
    let mut chars = key.chars();
    match chars.next() {
        Some(c) if c.is_ascii_lowercase() => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// Validate the key/value pair for a header-set operation, returning an error
/// if any constraint is violated. Shared between `apply_header_set` (mspec)
/// and `apply_header_set_fields` (march/mtypes) so the write-gate guards
/// are not duplicated.
///
/// Validation order (all checked before any mutation):
/// 1. Core key rejection (`lang`, `spec`, `title`, `status`, `version`, `extends`).
/// 2. Key charset (`[a-z][a-z0-9-]*`, manager-layer R27 `key_charset`).
/// 3. Value newline rejection (manager-layer R27 `value_no_newline`).
/// 4. Empty/whitespace-only value rejection (BUGFIX-MSPEC write-gate).
pub fn validate_header_set(key: &str, value: &Option<String>) -> Result<(), PatchError> {
    if crate::is_core_header_key(key) {
        return Err(PatchError::CoreHeaderKey(key.to_string()));
    }
    if !is_valid_header_key(key) {
        return Err(PatchError::InvalidHeaderKey(key.to_string()));
    }
    if let Some(ref v) = value {
        if v.contains('\n') {
            return Err(PatchError::HeaderValueContainsNewline(key.to_string()));
        }
    }
    if let Some(ref v) = value {
        if v.trim().is_empty() {
            return Err(PatchError::HeaderValueEmpty(key.to_string()));
        }
    }
    Ok(())
}

/// Upsert or remove a single extension header field in a `Vec<HeaderField>`.
/// Used by `apply_header_set` (mspec) and the march/mtypes patch paths in
/// `manager/core/src/write.rs` (REM-C) to avoid duplicating the mutation
/// logic. Callers MUST run `validate_header_set` before calling this.
pub fn upsert_header_field(fields: &mut Vec<HeaderField>, key: String, value: Option<String>) {
    match value {
        Some(v) => {
            if let Some(hf) = fields.iter_mut().find(|hf| hf.key == key) {
                hf.value = v;
            } else {
                fields.push(HeaderField {
                    key,
                    value: v,
                    ..Default::default()
                });
            }
        }
        None => {
            fields.retain(|hf| hf.key != key);
        }
    }
}

/// Upsert or remove an extension header field by key. Core header keys
/// (`lang`, `spec`, `title`, `status`, `version`, `extends`) are rejected --
/// they have dedicated authoring paths and typed projections on the AST.
/// On upsert, an existing field with the same key has its value replaced in
/// place (preserving document position); otherwise the field is appended.
/// `value == None` removes the field, leaving the spec unchanged if absent.
///
/// Per manager-layer R27: keys must match `[a-z][a-z0-9-]*` and values
/// must not contain a newline. Both validations run before any write occurs.
fn apply_header_set(
    sf: &mut SpecFile,
    key: String,
    value: Option<String>,
) -> Result<(), PatchError> {
    validate_header_set(&key, &value)?;
    upsert_header_field(&mut sf.header_fields, key, value);
    Ok(())
}

/// Flip the spec's lifecycle from `Pending` to `Active` when its rules signal
/// implementation has started or finished.  Called by `RuleSetStatus` (the
/// existing `Patch` arm) and by `MaskApply::apply_all` (P2-T11) after all rule
/// upserts complete -- the §4.3 auto-flip.  Making this `pub` lets
/// `schema-write` call it without duplicating the logic (P2-T10 seam contract).
///
/// Two triggers, either flips a `Pending` spec to `Active`:
///
/// 1. **First graduation** -- any rule is `[active]`.  The per-file linter
///    rejects `[active]` rules on a pending spec (`NewSpecHasActiveRule`), so
///    without this trigger a partial graduation (`rule set-status R<n>
///    --status active` while sibling rules stay `[pending]`) was impossible:
///    the write itself failed lint.  Flipping on the first graduated rule
///    makes the documented mental model ("graduation activates the spec")
///    true for every rule, not just the last one.  Remaining `[pending]`
///    rules stay pending on the now-active spec, which is a legal state.
/// 2. **Last pending rule leaves** -- no rule is `[pending]` anymore (the
///    original behavior; covers e.g. a lone rule set to `[retired]`).
pub fn maybe_flip_spec_status(sf: &mut SpecFile) {
    let any_pending = sf
        .rules
        .iter()
        .any(|r| r.rule_id.get() != 0 && r.rule_status == Lifecycle::Pending);
    let any_active = sf.rules.iter().any(|r| {
        r.rule_id.get() != 0 && matches!(r.rule_status, Lifecycle::Active | Lifecycle::Amended)
    });
    if (!any_pending || any_active) && sf.status == Lifecycle::Pending {
        sf.status = Lifecycle::Active;
        for hf in &mut sf.header_fields {
            if hf.key == "status" {
                hf.value = "active".to_string();
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fresh_rule(n: u32, status: Lifecycle) -> Rule {
        Rule {
            rule_id: RuleId::new(n),
            rule_status: status,
            ..Default::default()
        }
    }

    #[test]
    fn rule_add_collision_detected() {
        let mut sf = SpecFile::default();
        sf.rules.push(fresh_rule(1, Lifecycle::Pending));
        let p = Patch::RuleAdd(fresh_rule(1, Lifecycle::Pending));
        let err = p.apply(&mut sf).unwrap_err();
        assert!(matches!(err, PatchError::RuleIdCollision(1)));
    }

    #[test]
    fn rule_update_mismatch_rejected() {
        let mut sf = SpecFile::default();
        sf.rules.push(fresh_rule(1, Lifecycle::Pending));
        let p = Patch::RuleUpdate {
            rule_id: RuleId::new(1),
            rule: fresh_rule(2, Lifecycle::Pending),
        };
        let err = p.apply(&mut sf).unwrap_err();
        assert!(matches!(
            err,
            PatchError::RuleIdMismatch {
                expected: 1,
                got: 2
            }
        ));
    }

    #[test]
    fn rule_remove_unknown_id_rejected() {
        let mut sf = SpecFile::default();
        let p = Patch::RuleRemove(RuleId::new(7));
        let err = p.apply(&mut sf).unwrap_err();
        assert!(matches!(err, PatchError::RuleNotFound(7)));
    }

    #[test]
    fn rule_set_status_flips_spec_status_when_no_new_remain() {
        let mut sf = SpecFile {
            status: Lifecycle::Pending,
            header_fields: vec![crate::HeaderField {
                key: "status".to_string(),
                value: "pending".to_string(),
                pos: Default::default(),
                ..Default::default()
            }],
            rules: vec![fresh_rule(1, Lifecycle::Pending)],
            ..Default::default()
        };
        let p = Patch::RuleSetStatus {
            rule_id: RuleId::new(1),
            status: Lifecycle::Active,
            anchors: vec!["anchor".to_string()],
        };
        p.apply(&mut sf).unwrap();
        assert_eq!(sf.status, Lifecycle::Active);
        assert_eq!(sf.header_fields[0].value, "active");
    }

    /// First-graduation flip: graduating ONE of several `[pending]` rules to
    /// `[active]` flips the pending spec to active in the same apply (a
    /// pending spec cannot carry `[active]` rules per the per-file linter),
    /// while the sibling rules stay `[pending]`.
    #[test]
    fn rule_set_status_flips_spec_status_on_first_graduation() {
        let mut sf = SpecFile {
            status: Lifecycle::Pending,
            header_fields: vec![crate::HeaderField {
                key: "status".to_string(),
                value: "pending".to_string(),
                pos: Default::default(),
                ..Default::default()
            }],
            rules: vec![
                fresh_rule(1, Lifecycle::Pending),
                fresh_rule(2, Lifecycle::Pending),
            ],
            ..Default::default()
        };
        let p = Patch::RuleSetStatus {
            rule_id: RuleId::new(1),
            status: Lifecycle::Active,
            anchors: vec!["anchor".to_string()],
        };
        p.apply(&mut sf).unwrap();
        assert_eq!(sf.status, Lifecycle::Active, "first graduation must flip");
        assert_eq!(sf.header_fields[0].value, "active");
        assert_eq!(
            sf.rules[1].rule_status,
            Lifecycle::Pending,
            "sibling rules stay pending on the now-active spec"
        );
    }

    /// Retiring a non-last rule leaves a `[pending]` sibling and no `[active]`
    /// rule — neither flip trigger fires; the spec stays pending.
    #[test]
    fn rule_set_status_retire_non_last_does_not_flip() {
        let mut sf = SpecFile {
            status: Lifecycle::Pending,
            rules: vec![
                fresh_rule(1, Lifecycle::Pending),
                fresh_rule(2, Lifecycle::Pending),
            ],
            ..Default::default()
        };
        let p = Patch::RuleSetStatus {
            rule_id: RuleId::new(1),
            status: Lifecycle::Retired,
            anchors: vec![],
        };
        p.apply(&mut sf).unwrap();
        assert_eq!(
            sf.status,
            Lifecycle::Pending,
            "no active rule and a pending sibling remains — no flip"
        );
    }

    #[test]
    fn header_set_appends_new_extension_field() {
        let mut sf = SpecFile::default();
        Patch::HeaderSet {
            key: "design".to_string(),
            value: Some("docs/x-design.md".to_string()),
        }
        .apply(&mut sf)
        .unwrap();
        assert_eq!(sf.header_fields.len(), 1);
        assert_eq!(sf.header_fields[0].key, "design");
        assert_eq!(sf.header_fields[0].value, "docs/x-design.md");
    }

    #[test]
    fn header_set_replaces_existing_value_in_place() {
        let mut sf = SpecFile {
            header_fields: vec![HeaderField {
                key: "design".to_string(),
                value: "docs/old-design.md".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        };
        Patch::HeaderSet {
            key: "design".to_string(),
            value: Some("docs/new-design.md".to_string()),
        }
        .apply(&mut sf)
        .unwrap();
        assert_eq!(sf.header_fields.len(), 1, "upsert must not duplicate");
        assert_eq!(sf.header_fields[0].value, "docs/new-design.md");
    }

    #[test]
    fn header_remove_drops_field_and_is_idempotent() {
        let mut sf = SpecFile {
            header_fields: vec![HeaderField {
                key: "plan".to_string(),
                value: "docs/x-plan.md".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        };
        Patch::HeaderSet {
            key: "plan".to_string(),
            value: None,
        }
        .apply(&mut sf)
        .unwrap();
        assert!(sf.header_fields.is_empty());
        // Removing an absent key is a no-op, not an error.
        Patch::HeaderSet {
            key: "plan".to_string(),
            value: None,
        }
        .apply(&mut sf)
        .unwrap();
        assert!(sf.header_fields.is_empty());
    }

    #[test]
    fn header_set_rejects_core_keys() {
        let mut sf = SpecFile::default();
        let err = Patch::HeaderSet {
            key: "status".to_string(),
            value: Some("active".to_string()),
        }
        .apply(&mut sf)
        .unwrap_err();
        assert!(matches!(err, PatchError::CoreHeaderKey(k) if k == "status"));
        assert!(sf.header_fields.is_empty());
    }

    #[test]
    fn header_set_rejects_invalid_key_uppercase() {
        let mut sf = SpecFile::default();
        let err = Patch::HeaderSet {
            key: "Bad-Key".to_string(),
            value: Some("value".to_string()),
        }
        .apply(&mut sf)
        .unwrap_err();
        assert!(
            matches!(err, PatchError::InvalidHeaderKey(ref k) if k == "Bad-Key"),
            "unexpected error: {err:?}"
        );
        assert!(
            sf.header_fields.is_empty(),
            "no field must be written on rejection"
        );
    }

    #[test]
    fn header_set_rejects_invalid_key_starts_with_digit() {
        let mut sf = SpecFile::default();
        let err = Patch::HeaderSet {
            key: "1bad".to_string(),
            value: Some("value".to_string()),
        }
        .apply(&mut sf)
        .unwrap_err();
        assert!(matches!(err, PatchError::InvalidHeaderKey(_)));
        assert!(
            sf.header_fields.is_empty(),
            "no field must be written on rejection"
        );
    }

    #[test]
    fn header_set_rejects_invalid_key_with_space() {
        let mut sf = SpecFile::default();
        let err = Patch::HeaderSet {
            key: "bad key".to_string(),
            value: Some("value".to_string()),
        }
        .apply(&mut sf)
        .unwrap_err();
        assert!(matches!(err, PatchError::InvalidHeaderKey(_)));
        assert!(
            sf.header_fields.is_empty(),
            "no field must be written on rejection"
        );
    }

    #[test]
    fn header_set_accepts_valid_keys() {
        for key in &["design", "plan", "x-custom", "a1b2c3", "foo-bar-baz"] {
            let mut sf = SpecFile::default();
            Patch::HeaderSet {
                key: key.to_string(),
                value: Some("some-value".to_string()),
            }
            .apply(&mut sf)
            .unwrap_or_else(|e| panic!("key {key:?} should be valid but got: {e}"));
        }
    }

    #[test]
    fn header_set_rejects_value_with_newline() {
        let mut sf = SpecFile::default();
        let err = Patch::HeaderSet {
            key: "design".to_string(),
            value: Some("val\nnewline".to_string()),
        }
        .apply(&mut sf)
        .unwrap_err();
        assert!(
            matches!(err, PatchError::HeaderValueContainsNewline(ref k) if k == "design"),
            "unexpected error: {err:?}"
        );
        assert!(
            sf.header_fields.is_empty(),
            "no field must be written on rejection"
        );
    }

    // TDD-RED: apply_header_set must reject empty (or whitespace-only) values
    // before any bytes land -- matching the parser's invariant that header field
    // values MUST be non-empty (lang/parser/src/lib.rs ~2034/2047).
    #[test]
    fn header_set_rejects_empty_value() {
        let mut sf = SpecFile::default();
        let err = Patch::HeaderSet {
            key: "design".to_string(),
            value: Some("".to_string()),
        }
        .apply(&mut sf)
        .unwrap_err();
        assert!(
            matches!(err, PatchError::HeaderValueEmpty(ref k) if k == "design"),
            "expected HeaderValueEmpty(\"design\"), got {err:?}"
        );
        assert!(
            sf.header_fields.is_empty(),
            "no field must be written on rejection"
        );
    }

    #[test]
    fn header_set_rejects_whitespace_only_value() {
        let mut sf = SpecFile::default();
        let err = Patch::HeaderSet {
            key: "plan".to_string(),
            value: Some("   ".to_string()),
        }
        .apply(&mut sf)
        .unwrap_err();
        assert!(
            matches!(err, PatchError::HeaderValueEmpty(ref k) if k == "plan"),
            "expected HeaderValueEmpty(\"plan\"), got {err:?}"
        );
        assert!(
            sf.header_fields.is_empty(),
            "no field must be written on rejection"
        );
    }

    #[test]
    fn header_set_rejects_tab_only_value() {
        let mut sf = SpecFile::default();
        let err = Patch::HeaderSet {
            key: "custom".to_string(),
            value: Some("\t".to_string()),
        }
        .apply(&mut sf)
        .unwrap_err();
        assert!(
            matches!(err, PatchError::HeaderValueEmpty(ref k) if k == "custom"),
            "expected HeaderValueEmpty(\"custom\"), got {err:?}"
        );
        assert!(
            sf.header_fields.is_empty(),
            "no field must be written on rejection"
        );
    }

    #[test]
    fn header_set_rejects_empty_value_does_not_overwrite_existing() {
        // If the field already exists with a valid value, an empty-value set
        // must NOT mutate the existing value (write-gate: no bytes land).
        let mut sf = SpecFile {
            header_fields: vec![HeaderField {
                key: "design".to_string(),
                value: "docs/x-design.md".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        };
        let err = Patch::HeaderSet {
            key: "design".to_string(),
            value: Some("".to_string()),
        }
        .apply(&mut sf)
        .unwrap_err();
        assert!(matches!(err, PatchError::HeaderValueEmpty(_)));
        // Original value must survive unchanged.
        assert_eq!(sf.header_fields[0].value, "docs/x-design.md");
    }

    #[test]
    fn header_set_rejects_value_with_carriage_return_newline() {
        let mut sf = SpecFile::default();
        let err = Patch::HeaderSet {
            key: "design".to_string(),
            value: Some("val\r\nnewline".to_string()),
        }
        .apply(&mut sf)
        .unwrap_err();
        // \r\n contains a \n so the check fires
        assert!(matches!(err, PatchError::HeaderValueContainsNewline(_)));
        assert!(
            sf.header_fields.is_empty(),
            "no field must be written on rejection"
        );
    }

    #[test]
    fn boundary_remove_out_of_bounds_rejected() {
        let mut sf = SpecFile::default();
        sf.boundary.push(BoundaryEntry {
            direction: Direction::In,
            text: "one".to_string(),
            ..Default::default()
        });
        let p = Patch::BoundaryRemove {
            direction: Direction::In,
            index: 5,
        };
        let err = p.apply(&mut sf).unwrap_err();
        assert!(matches!(
            err,
            PatchError::BoundaryIndexOutOfBounds {
                direction: _,
                index: 5,
                len: 1
            }
        ));
    }

    fn new_spec_with_single_new_rule() -> SpecFile {
        SpecFile {
            status: Lifecycle::Pending,
            header_fields: vec![crate::HeaderField {
                key: "status".to_string(),
                value: "pending".to_string(),
                pos: Default::default(),
                ..Default::default()
            }],
            rules: vec![fresh_rule(1, Lifecycle::Pending)],
            ..Default::default()
        }
    }

    #[test]
    fn rule_add_does_not_flip_spec_status() {
        let mut sf = new_spec_with_single_new_rule();
        let p = Patch::RuleAdd(fresh_rule(2, Lifecycle::Pending));
        p.apply(&mut sf).unwrap();
        assert_eq!(sf.status, Lifecycle::Pending);
        assert_eq!(sf.header_fields[0].value, "pending");
    }

    #[test]
    fn rule_remove_does_not_flip_spec_status() {
        let mut sf = new_spec_with_single_new_rule();
        let p = Patch::RuleRemove(RuleId::new(1));
        p.apply(&mut sf).unwrap();
        assert_eq!(sf.status, Lifecycle::Pending);
        assert_eq!(sf.header_fields[0].value, "pending");
    }

    #[test]
    fn rule_update_does_not_flip_spec_status() {
        let mut sf = new_spec_with_single_new_rule();
        let p = Patch::RuleUpdate {
            rule_id: RuleId::new(1),
            rule: fresh_rule(1, Lifecycle::Active),
        };
        p.apply(&mut sf).unwrap();
        assert_eq!(sf.status, Lifecycle::Pending);
        assert_eq!(sf.header_fields[0].value, "pending");
    }

    #[test]
    fn boundary_remove_addresses_by_direction_local_index() {
        let mut sf = SpecFile::default();
        for (dir, text) in [
            (Direction::In, "in0"),
            (Direction::Out, "out0"),
            (Direction::In, "in1"),
            (Direction::Out, "out1"),
        ] {
            sf.boundary.push(BoundaryEntry {
                direction: dir,
                text: text.to_string(),
                ..Default::default()
            });
        }
        let p = Patch::BoundaryRemove {
            direction: Direction::In,
            index: 1,
        };
        p.apply(&mut sf).unwrap();
        assert_eq!(sf.boundary.len(), 3);
        let texts: Vec<&str> = sf.boundary.iter().map(|e| e.text.as_str()).collect();
        assert_eq!(texts, vec!["in0", "out0", "out1"]);
    }
}
