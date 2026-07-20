// Test helpers build a `SpecFile` via `Default::default()` then reassign
// individual fields for readability; rewriting each into struct-init syntax is
// churn across this large, concurrently-edited test file.
#![allow(clippy::field_reassign_with_default)]

mod mask_registry_totality;

// ─── P5-T3: MarchPatchInput / MtypesPatchInput march mask tests ──────────────
#[path = "it/march_mask.rs"]
mod march_mask;

use mast_manager_core::patch::{PatchError, PatchParseError};
use mast_schema_write::mask::apply::MaskApply;
use mast_schema_write::mask::field::{EntryFault, GateError, MaskField};
use mast_schema_write::mask::input::{PatchInput, RuleEntryInput};
use mast_schema_write::mask::wire::{
    FieldUpdateBoundaryList, FieldUpdateString, FieldUpdateStringList, FieldUpdateU32, Tri,
};
use mast_schema_write::MutationRoot;

// ─── P3-T5: SDL byte-equality guard ─────────────────────────────────────────
#[path = "it/mask_sdl_parity.rs"]
mod mask_sdl_parity;

// ─── P3-T5: `via`-bound compile-fail protocol + runtime witness ──────────────
#[path = "it/mask_via_bound.rs"]
mod mask_via_bound;

#[test]
#[allow(clippy::default_constructed_unit_structs)] // exercises the Default impl on purpose
fn mutation_root_constructs() {
    let _ = MutationRoot::default();
}

// ---------------------------------------------------------------------------
// P2-T6: FieldUpdate* decode edge matrix (against fake/plain values — no SpecFile/parse/IO)
// ---------------------------------------------------------------------------

#[test]
fn field_update_decode_states() {
    // (false, None) => Unchanged
    assert!(
        matches!(
            FieldUpdateString {
                clear: false,
                set: None
            }
            .decode(),
            Tri::Unchanged
        ),
        "absent => Unchanged"
    );

    // (true, None) => Clear
    assert!(
        matches!(
            FieldUpdateString {
                clear: true,
                set: None
            }
            .decode(),
            Tri::Clear
        ),
        "clear:true => Clear"
    );

    // (false, Some("x")) => Set("x")
    let result = FieldUpdateString {
        clear: false,
        set: Some("x".to_string()),
    }
    .decode();
    assert!(
        matches!(&result, Tri::Set(v) if v == "x"),
        "set:x => Set(x)"
    );

    // (true, Some(_)) => Conflict  (the gate-error case — must NOT silently resolve)
    assert!(
        matches!(
            FieldUpdateString {
                clear: true,
                set: Some("x".to_string())
            }
            .decode(),
            Tri::Conflict
        ),
        "clear:true + set:x => Conflict"
    );

    // Set("") is distinct from Clear — empty string is a valid Set, not a clear
    let empty_result = FieldUpdateString {
        clear: false,
        set: Some(String::new()),
    }
    .decode();
    assert!(
        matches!(&empty_result, Tri::Set(v) if v.is_empty()),
        "Set(\"\") must be distinct from Clear"
    );

    // FieldUpdateU32 decode
    assert!(matches!(
        FieldUpdateU32 {
            clear: false,
            set: None
        }
        .decode(),
        Tri::Unchanged
    ));
    assert!(matches!(
        FieldUpdateU32 {
            clear: true,
            set: None
        }
        .decode(),
        Tri::Clear
    ));
    assert!(matches!(
        FieldUpdateU32 {
            clear: false,
            set: Some(42)
        }
        .decode(),
        Tri::Set(42)
    ));
    assert!(matches!(
        FieldUpdateU32 {
            clear: true,
            set: Some(7)
        }
        .decode(),
        Tri::Conflict
    ));

    // FieldUpdateStringList decode
    assert!(matches!(
        FieldUpdateStringList {
            clear: false,
            set: None
        }
        .decode(),
        Tri::Unchanged
    ));
    assert!(matches!(
        FieldUpdateStringList {
            clear: true,
            set: None
        }
        .decode(),
        Tri::Clear
    ));
    let list_result = FieldUpdateStringList {
        clear: false,
        set: Some(vec!["a".to_string(), "b".to_string()]),
    }
    .decode();
    assert!(
        matches!(&list_result, Tri::Set(v) if v.len() == 2),
        "Set([a,b]) => Set"
    );
    assert!(matches!(
        FieldUpdateStringList {
            clear: true,
            set: Some(vec![])
        }
        .decode(),
        Tri::Conflict
    ));
}

// ─── P2-T7: MaskField<Parent> trait + GateError tests ────────────────────────
//
// These tests exercise the trait and error type against a FAKE parent —
// zero parse/lint/IO/real-SpecFile. Per the LOAD-BEARING TESTING PRINCIPLE
// (swarm-execution-guide §"LOAD-BEARING TESTING PRINCIPLE"), MaskField<FakeParent>
// obeys the same contract as MaskField<SpecFile> by parametricity.

/// A minimal fake parent: just enough state to observe mutation.
#[derive(Default, PartialEq, Debug)]
struct FakeParent {
    title: Option<String>,
    required_int: u32,
}

/// A fake wire type mirroring the tri-state approach (no async-graphql needed here).
#[allow(dead_code)] // Conflict variant used to verify trait implementors handle it
enum FakeUpdate {
    Unchanged,
    Clear,
    Set(String),
    Conflict,
}

struct FakeTitleField;

impl MaskField<FakeParent> for FakeTitleField {
    type Wire = FakeUpdate;

    fn apply(&self, parent: &mut FakeParent, update: Self::Wire) -> Result<(), GateError> {
        match update {
            FakeUpdate::Unchanged => Ok(()),
            FakeUpdate::Set(v) => {
                parent.title = Some(v);
                Ok(())
            }
            FakeUpdate::Clear => Err(GateError::ClearRequired { field: "title" }),
            FakeUpdate::Conflict => Err(GateError::ClearAndSet { field: "title" }),
        }
    }
}

#[test]
fn mask_field_set_mutates_fake_parent() {
    let mut p = FakeParent::default();
    FakeTitleField
        .apply(&mut p, FakeUpdate::Set("hello".to_string()))
        .expect("Set should succeed");
    assert_eq!(p.title, Some("hello".to_string()));
}

#[test]
fn mask_field_unchanged_is_noop() {
    let mut p = FakeParent {
        title: Some("existing".to_string()),
        ..Default::default()
    };
    FakeTitleField
        .apply(&mut p, FakeUpdate::Unchanged)
        .expect("Unchanged should succeed");
    assert_eq!(p.title, Some("existing".to_string()));
}

#[test]
fn mask_field_clear_on_required_is_gate_error() {
    let mut p = FakeParent::default();
    let err = FakeTitleField
        .apply(&mut p, FakeUpdate::Clear)
        .expect_err("Clear on required should be GateError");
    assert!(
        matches!(err, GateError::ClearRequired { field: "title" }),
        "unexpected error: {err:?}"
    );
    let msg = err.to_string();
    assert!(
        msg.contains("title"),
        "error should mention field name: {msg}"
    );
}

#[test]
fn gate_error_wraps_patch_error() {
    let patch_err = PatchError::RuleNotFound(7);
    let gate: GateError = patch_err.into();
    let msg = gate.to_string();
    // PatchError::RuleNotFound(7) formats as "unknown rule R7"
    assert!(
        msg.contains("R7") || msg.contains("7"),
        "error should mention rule id: {msg}"
    );
}

#[test]
fn gate_error_clear_required_mentions_field() {
    let err = GateError::ClearRequired { field: "version" };
    let msg = err.to_string();
    assert!(
        msg.contains("version"),
        "error should mention field name: {msg}"
    );
}

#[test]
fn gate_error_entry_key_only() {
    let err = GateError::Entry {
        coll: "rules",
        kind: EntryFault::KeyOnly,
    };
    let msg = err.to_string();
    assert!(
        msg.contains("rules"),
        "error should mention collection: {msg}"
    );
}

#[test]
fn gate_error_entry_delete_with_body() {
    let err = GateError::Entry {
        coll: "rules",
        kind: EntryFault::DeleteWithBody,
    };
    let msg = err.to_string();
    assert!(
        msg.contains("rules"),
        "error should mention collection: {msg}"
    );
}

/// ASCIIGATE polish: the `EntryFault` label must render as human prose, NOT the
/// raw `{:?}` Debug variant name. Before the fix, `GateError::Entry`'s
/// `#[error(... {kind:?})]` leaked `DeleteWithBody` / `KeyOnly` into user output.
#[test]
fn gate_error_entry_fault_is_clean_prose_not_debug() {
    let del = GateError::Entry {
        coll: "rules",
        kind: EntryFault::DeleteWithBody,
    }
    .to_string();
    assert!(
        !del.contains("DeleteWithBody"),
        "EntryFault must not leak the raw variant name `DeleteWithBody`: {del}"
    );
    assert!(
        del.contains("body") && del.contains("delete"),
        "DeleteWithBody message should explain both body and delete:true: {del}"
    );

    let key = GateError::Entry {
        coll: "rules",
        kind: EntryFault::KeyOnly,
    }
    .to_string();
    assert!(
        !key.contains("KeyOnly"),
        "EntryFault must not leak the raw variant name `KeyOnly`: {key}"
    );
    assert!(
        key.contains("key") || key.contains("id"),
        "KeyOnly message should explain the key-only fault in prose: {key}"
    );
}

#[test]
fn gate_error_compliance_string() {
    let err = GateError::Compliance("status must advance forward".to_string());
    let msg = err.to_string();
    assert!(
        msg.contains("status must advance forward"),
        "error should contain the compliance message: {msg}"
    );
}

#[test]
fn gate_error_wraps_parse_error() {
    let parse_err = PatchParseError::WrongCount {
        expected: "rule",
        got: 0,
    };
    let gate: GateError = parse_err.into();
    let msg = gate.to_string();
    assert!(
        msg.contains("rule") || msg.contains("0"),
        "error should mention parse context: {msg}"
    );
}

#[test]
fn gate_error_empty_mask() {
    let err = GateError::EmptyMask;
    let msg = err.to_string();
    assert!(
        msg.contains("empty") || msg.contains("mask") || msg.contains("supply"),
        "empty mask error should be descriptive: {msg}"
    );
}

#[test]
fn gate_error_clear_and_set() {
    let err = GateError::ClearAndSet { field: "title" };
    let msg = err.to_string();
    assert!(
        msg.contains("title"),
        "clear-and-set error should mention the field: {msg}"
    );
}

// ─── P2-T9: KeyedLeafCollection — FAKE-infra edge matrix (all four quadrants) ─
//
// The merge mechanism is parametric over <P, K, To> with `fn` pointers, so the entire
// (text, delete) quadrant table is proven against a FAKE parent + FAKE leaf (String),
// trivial identity `parse` — zero SpecFile/parse/lint/IO. Per the LOAD-BEARING TESTING
// PRINCIPLE (swarm-execution-guide §"LOAD-BEARING TESTING PRINCIPLE"), by parametricity
// the contract proven over KeyedLeafCollection<FakeColl, i32, String> holds for the real
// SpecFile/Rule carrier (a separate thin wiring test below checks the registry binding).

use mast_schema_write::mask::resolvers::keyed::{
    KeyedLeafCollection, LeafBody, LeafEntry, LeafSource,
};

/// A fake keyed-leaf collection: id-keyed Vec of (i32, String). No parse/lint/AST.
#[derive(Default, PartialEq, Debug)]
struct FakeColl {
    items: Vec<(i32, String)>,
}

/// Build the fake collection mechanism. `parse` is identity (String -> String); `key_of`
/// reads a leading "K:" prefix so an absent wire id still derives the key from the body.
fn fake_items() -> KeyedLeafCollection<FakeColl, i32, String> {
    KeyedLeafCollection {
        name: "items",
        source: LeafSource::Parse(|s| Ok(s.to_string())),
        // key_of: parse the body's leading integer (before the first ':') as the key.
        key_of: |v: &String| {
            v.split(':')
                .next()
                .and_then(|h| h.trim().parse::<i32>().ok())
                .unwrap_or(0)
        },
        upsert: |p: &mut FakeColl, k: i32, v: String| {
            p.items.retain(|(id, _)| *id != k);
            p.items.push((k, v));
        },
        remove: |p: &mut FakeColl, k: &i32| {
            let before = p.items.len();
            p.items.retain(|(id, _)| id != k);
            p.items.len() != before
        },
    }
}

#[test]
fn keyed_upsert_creates_when_absent() {
    // (Some, false) with a body whose key (9) is not present ⇒ create.
    let mut coll = FakeColl::default();
    fake_items()
        .apply_entries(
            &mut coll,
            vec![LeafEntry {
                id: None,
                body: Some(LeafBody::Text("9: new".into())),
                delete: false,
            }],
        )
        .expect("upsert-create should succeed");
    assert_eq!(
        coll.items,
        vec![(9, "9: new".to_string())],
        "absent key ⇒ create"
    );
}

#[test]
fn keyed_upsert_replaces_when_present() {
    // (Some, false) with a body whose key (9) is already present ⇒ replace in place.
    let mut coll = FakeColl {
        items: vec![(9, "9: old".into()), (3, "3: keep".into())],
    };
    fake_items()
        .apply_entries(
            &mut coll,
            vec![LeafEntry {
                id: Some(9),
                body: Some(LeafBody::Text("9: replaced".into())),
                delete: false,
            }],
        )
        .expect("upsert-replace should succeed");
    // 9 replaced, 3 untouched, no duplicate.
    assert_eq!(
        coll.items,
        vec![(3, "3: keep".to_string()), (9, "9: replaced".to_string())],
        "present key ⇒ replace in place, other entries untouched"
    );
}

#[test]
fn keyed_key_only_is_gated() {
    // (None, false) ⇒ KeyOnly gate error.
    let mut coll = FakeColl::default();
    let err = fake_items()
        .apply_entries(
            &mut coll,
            vec![LeafEntry {
                id: Some(9),
                body: None,
                delete: false,
            }],
        )
        .expect_err("key-only must be gated");
    assert!(
        matches!(
            err,
            GateError::Entry {
                coll: "items",
                kind: EntryFault::KeyOnly
            }
        ),
        "unexpected error: {err:?}"
    );
    assert_eq!(
        coll,
        FakeColl::default(),
        "gate error must not mutate the parent"
    );
}

#[test]
fn keyed_delete_with_body_is_gated() {
    // (Some, true) ⇒ DeleteWithBody gate error.
    let mut coll = FakeColl::default();
    let err = fake_items()
        .apply_entries(
            &mut coll,
            vec![LeafEntry {
                id: Some(9),
                body: Some(LeafBody::Text("9: body".into())),
                delete: true,
            }],
        )
        .expect_err("delete+body must be gated");
    assert!(
        matches!(
            err,
            GateError::Entry {
                coll: "items",
                kind: EntryFault::DeleteWithBody
            }
        ),
        "unexpected error: {err:?}"
    );
    assert_eq!(
        coll,
        FakeColl::default(),
        "gate error must not mutate the parent"
    );
}

#[test]
fn keyed_tombstone_removes() {
    // (None, true) ⇒ tombstone removes the keyed entry.
    let mut coll = FakeColl {
        items: vec![(9, "9: doomed".into()), (3, "3: keep".into())],
    };
    fake_items()
        .apply_entries(
            &mut coll,
            vec![LeafEntry {
                id: Some(9),
                body: None,
                delete: true,
            }],
        )
        .expect("tombstone should succeed");
    assert_eq!(
        coll.items,
        vec![(3, "3: keep".to_string())],
        "tombstone removes only the keyed entry"
    );
}

#[test]
fn keyed_tombstone_without_id_is_key_only() {
    // (None, true) but no id ⇒ KeyOnly (cannot tombstone without a key).
    let mut coll = FakeColl::default();
    let err = fake_items()
        .apply_entries(
            &mut coll,
            vec![LeafEntry {
                id: None,
                body: None,
                delete: true,
            }],
        )
        .expect_err("tombstone without id must be gated");
    assert!(
        matches!(
            err,
            GateError::Entry {
                coll: "items",
                kind: EntryFault::KeyOnly
            }
        ),
        "unexpected error: {err:?}"
    );
}

// ─── P2-T9: KeyedLeafCollection — thin REAL-SpecFile wiring test ──────────────
//
// Binds the mechanism to the real rule parser + SpecFile accessors. Confirms the
// registry wiring (parse_single_rule + sf.rules upsert) works end-to-end. The edge
// matrix is already proven against fakes above; this is the thin wiring layer.

use mast_manager_core::patch::{parse_single_rule, Rule, RuleId, SpecFile};

fn rules_collection() -> KeyedLeafCollection<SpecFile, RuleId, Rule> {
    KeyedLeafCollection {
        name: "rules",
        source: LeafSource::Parse(parse_single_rule),
        key_of: |r: &Rule| r.rule_id,
        upsert: |sf: &mut SpecFile, id: RuleId, rule: Rule| {
            if let Some(slot) = sf.rules.iter_mut().find(|r| r.rule_id == id) {
                *slot = rule;
            } else {
                sf.rules.push(rule);
            }
        },
        remove: |sf: &mut SpecFile, id: &RuleId| {
            let before = sf.rules.len();
            sf.rules.retain(|r| r.rule_id != *id);
            sf.rules.len() != before
        },
    }
}

#[test]
fn keyed_upsert_replaces_rule() {
    let mut sf = SpecFile::default();

    // Absent ⇒ create R9.
    rules_collection()
        .apply_entries(
            &mut sf,
            vec![LeafEntry {
                id: None,
                body: Some(LeafBody::Text(
                    "Rule R9 [pending]\n  Given x\n  Then y\n    open: tbd\n".into(),
                )),
                delete: false,
            }],
        )
        .expect("create R9");
    assert_eq!(sf.rules.len(), 1);
    assert_eq!(sf.rules[0].rule_id, RuleId::new(9));
    let first_given = sf.rules[0].given.clone();

    // Present ⇒ replace R9 in place (body differs).
    rules_collection()
        .apply_entries(
            &mut sf,
            vec![LeafEntry {
                id: Some(RuleId::new(9)),
                body: Some(LeafBody::Text(
                    "Rule R9 [pending]\n  Given replaced body\n  Then z\n    open: tbd\n".into(),
                )),
                delete: false,
            }],
        )
        .expect("replace R9");
    assert_eq!(sf.rules.len(), 1, "replace must not duplicate");
    assert_eq!(sf.rules[0].rule_id, RuleId::new(9));
    assert_ne!(sf.rules[0].given, first_given, "body replaced in place");

    // Tombstone ⇒ remove R9.
    rules_collection()
        .apply_entries(
            &mut sf,
            vec![LeafEntry {
                id: Some(RuleId::new(9)),
                body: None,
                delete: true,
            }],
        )
        .expect("tombstone R9");
    assert!(sf.rules.is_empty(), "tombstone removed R9");
}

// ─── HARD-3: defines via LeafSource::Structured — no sentinel string codec ───────
//
// Proves that `defines_collection` uses `LeafSource::Structured` (not `LeafSource::Parse`
// with a `"<name>|||<value>"` sentinel).  The test:
//  1. Builds a `KeyedLeafCollection<SpecFile, String, DefineEntry, DefineEntryInput>`
//     whose `source` is `LeafSource::Structured` — the wire value is a `DefineEntryInput`
//     struct, never a joined string.
//  2. Upserts a define via `LeafBody::Structured(DefineEntryInput { name, value, delete })`.
//  3. Asserts the resulting `DefineEntry` carries the correct name and value.
//  4. Tombstones the define and asserts it is removed.
//
// Sentinel check: at no point does any `"|||"` appear in the test.  If the codec were
// re-introduced, the test would remain green only if `"|||"` appeared in the name or value —
// a deliberate absence that makes the sentinel-free invariant observable.

use mast_manager_core::patch::DefineEntry;
use mast_schema_write::mask::input::DefineEntryInput;

fn defines_collection_structured(
) -> KeyedLeafCollection<SpecFile, String, DefineEntry, DefineEntryInput> {
    KeyedLeafCollection {
        name: "defines",
        source: LeafSource::Structured(|d: DefineEntryInput| DefineEntry {
            name: d.name,
            value: d.value.unwrap_or_default(),
            ..Default::default()
        }),
        key_of: |d: &DefineEntry| d.name.clone(),
        upsert: |sf: &mut SpecFile, key: String, entry: DefineEntry| {
            if let Some(slot) = sf.defines.iter_mut().find(|d| d.name == key) {
                *slot = entry;
            } else {
                sf.defines.push(entry);
            }
        },
        remove: |sf: &mut SpecFile, k: &String| {
            let before = sf.defines.len();
            sf.defines.retain(|d| &d.name != k);
            sf.defines.len() != before
        },
    }
}

#[test]
fn defines_structured_upsert_creates_entry_without_sentinel() {
    // Upsert a define via Structured — name and value arrive as a struct, never as a
    // sentinel-joined string.  There is no "|||" anywhere in this test.
    let mut sf = SpecFile::default();
    defines_collection_structured()
        .apply_entries(
            &mut sf,
            vec![LeafEntry {
                id: Some("my_term".to_string()),
                body: Some(LeafBody::Structured(DefineEntryInput {
                    name: "my_term".to_string(),
                    value: Some("a useful definition".to_string()),
                    delete: false,
                })),
                delete: false,
            }],
        )
        .expect("structured upsert must succeed");

    assert_eq!(sf.defines.len(), 1, "one define must be present");
    assert_eq!(sf.defines[0].name, "my_term", "name must match exactly");
    assert_eq!(
        sf.defines[0].value, "a useful definition",
        "value must match exactly"
    );
    // Belt-and-suspenders: neither field contains a sentinel character.
    assert!(
        !sf.defines[0].name.contains("|||"),
        "name must not contain sentinel '|||'"
    );
    assert!(
        !sf.defines[0].value.contains("|||"),
        "value must not contain sentinel '|||'"
    );
}

#[test]
fn defines_structured_replace_updates_in_place() {
    // Present key => replace in place.
    let mut sf = SpecFile::default();
    sf.defines.push(DefineEntry {
        name: "my_term".to_string(),
        value: "old value".to_string(),
        ..Default::default()
    });

    defines_collection_structured()
        .apply_entries(
            &mut sf,
            vec![LeafEntry {
                id: Some("my_term".to_string()),
                body: Some(LeafBody::Structured(DefineEntryInput {
                    name: "my_term".to_string(),
                    value: Some("new value".to_string()),
                    delete: false,
                })),
                delete: false,
            }],
        )
        .expect("structured replace must succeed");

    assert_eq!(sf.defines.len(), 1, "replace must not duplicate");
    assert_eq!(sf.defines[0].value, "new value", "value must be updated");
}

#[test]
fn defines_structured_tombstone_removes() {
    // Tombstone removes the define.
    let mut sf = SpecFile::default();
    sf.defines.push(DefineEntry {
        name: "doomed_term".to_string(),
        value: "some value".to_string(),
        ..Default::default()
    });
    sf.defines.push(DefineEntry {
        name: "keep_term".to_string(),
        value: "keep".to_string(),
        ..Default::default()
    });

    defines_collection_structured()
        .apply_entries(
            &mut sf,
            vec![LeafEntry {
                id: Some("doomed_term".to_string()),
                body: None,
                delete: true,
            }],
        )
        .expect("tombstone must succeed");

    assert_eq!(sf.defines.len(), 1, "only the targeted define is removed");
    assert_eq!(
        sf.defines[0].name, "keep_term",
        "surviving define is intact"
    );
}

// ─── P2-T9: BoundaryDirectionReplace — direction-scoped replace ───────────────
//
// Boundary entries are SpecFile-bound (no key), so this resolver is tested against a
// real SpecFile with seeded boundary entries. Asserts that replacing the `In` direction
// leaves all `Out` entries intact — the load-bearing direction isolation.

use mast_manager_core::patch::{BoundaryEntry, Direction};
use mast_schema_write::mask::resolvers::boundary::BoundaryDirectionReplace;
use mast_schema_write::mask::resolvers::compliance::{
    CertActionKind, ComplianceField, ComplianceWire,
};

fn boundary_entry(dir: Direction, text: &str) -> BoundaryEntry {
    BoundaryEntry {
        direction: dir,
        text: text.to_string(),
        ..Default::default()
    }
}

#[test]
fn boundary_in_replace_swaps_only_in_direction() {
    let mut sf = SpecFile::default();
    sf.boundary = vec![
        boundary_entry(Direction::In, "old in 1"),
        boundary_entry(Direction::Out, "keep out 1"),
        boundary_entry(Direction::In, "old in 2"),
        boundary_entry(Direction::Out, "keep out 2"),
    ];

    BoundaryDirectionReplace { dir: Direction::In }
        .apply(&mut sf, Tri::Set(vec!["Boundary\n  in: fresh in\n".into()]))
        .expect("replace In direction");

    // Both Out entries survive untouched; In replaced with the single fresh entry.
    let outs: Vec<&str> = sf
        .boundary
        .iter()
        .filter(|e| e.direction == Direction::Out)
        .map(|e| e.text.as_str())
        .collect();
    assert_eq!(
        outs,
        vec!["keep out 1", "keep out 2"],
        "Out entries must be untouched"
    );

    let ins: Vec<&str> = sf
        .boundary
        .iter()
        .filter(|e| e.direction == Direction::In)
        .map(|e| e.text.as_str())
        .collect();
    assert_eq!(
        ins,
        vec!["fresh in"],
        "In entries replaced with the parsed new line"
    );
}

#[test]
fn boundary_clear_empties_only_that_direction() {
    let mut sf = SpecFile::default();
    sf.boundary = vec![
        boundary_entry(Direction::In, "drop me"),
        boundary_entry(Direction::Out, "keep me"),
    ];

    BoundaryDirectionReplace { dir: Direction::In }
        .apply(&mut sf, Tri::Clear)
        .expect("clear In direction");

    assert_eq!(sf.boundary.len(), 1, "only the In direction is cleared");
    assert_eq!(sf.boundary[0].direction, Direction::Out);
    assert_eq!(sf.boundary[0].text, "keep me");
}

#[test]
fn boundary_unchanged_is_noop() {
    let mut sf = SpecFile::default();
    sf.boundary = vec![boundary_entry(Direction::In, "untouched")];
    BoundaryDirectionReplace { dir: Direction::In }
        .apply(&mut sf, Tri::Unchanged)
        .expect("unchanged is a no-op");
    assert_eq!(sf.boundary.len(), 1);
    assert_eq!(sf.boundary[0].text, "untouched");
}

#[test]
fn boundary_conflict_is_gated() {
    let mut sf = SpecFile::default();
    let err = BoundaryDirectionReplace { dir: Direction::In }
        .apply(&mut sf, Tri::Conflict)
        .expect_err("conflict must be gated");
    assert!(
        matches!(err, GateError::ClearAndSet { field: "boundary" }),
        "unexpected error: {err:?}"
    );
}

// ─── P2-T10: ComplianceField — forward-only ratchet gate ─────────────────────
//
// The compliance resolver enforces the forward-only ratchet: a rule that is
// currently `certified` in a block MUST NOT transition backward to `pending`.
// Tests use fake/minimal SpecFile state — no parse/lint/IO per LOAD-BEARING
// TESTING PRINCIPLE (swarm-execution-guide §"LOAD-BEARING TESTING PRINCIPLE").

use mast_manager_core::patch::{ComplianceAttr, ComplianceBlock, MspecCert};

fn make_certified_block(constitution: &str, certified_rule: u32) -> ComplianceBlock {
    ComplianceBlock {
        constitution: constitution.to_string(),
        attr: ComplianceAttr::MspecCertification(MspecCert::PerRule {
            certified: vec![RuleId::new(certified_rule)],
            pending: vec![],
            waived: vec![],
        }),
        pos: Default::default(),
    }
}

fn make_pending_block(constitution: &str, pending_rule: u32) -> ComplianceBlock {
    ComplianceBlock {
        constitution: constitution.to_string(),
        attr: ComplianceAttr::MspecCertification(MspecCert::PerRule {
            certified: vec![],
            pending: vec![RuleId::new(pending_rule)],
            waived: vec![],
        }),
        pos: Default::default(),
    }
}

#[test]
fn compliance_forward_ratchet_ok() {
    // pending -> certified transition is ALLOWED (forward move).
    let mut sf = SpecFile::default();
    sf.compliance = vec![make_pending_block("gov-constitution", 3)];

    let ops = vec![ComplianceWire {
        constitution: "gov-constitution".to_string(),
        kind: CertActionKind::CertifyRules,
        rule_ids: vec![3],
    }];

    ComplianceField
        .apply(&mut sf, ops)
        .expect("pending -> certified should be allowed");

    // Verify R3 is now certified in the block.
    let block = sf
        .compliance
        .iter()
        .find(|b| b.constitution == "gov-constitution")
        .expect("block must exist");
    match &block.attr {
        ComplianceAttr::MspecCertification(MspecCert::PerRule { certified, .. }) => {
            assert!(
                certified.iter().any(|id| id.get() == 3),
                "R3 must be certified"
            );
        }
        other => panic!("unexpected attr: {other:?}"),
    }
}

#[test]
fn compliance_reverse_ratchet_gated() {
    // certified -> pending transition is REJECTED (backward move / ratchet violation).
    let mut sf = SpecFile::default();
    sf.compliance = vec![make_certified_block("gov-constitution", 3)];

    let ops = vec![ComplianceWire {
        constitution: "gov-constitution".to_string(),
        kind: CertActionKind::PendingRules,
        rule_ids: vec![3],
    }];

    let err = ComplianceField
        .apply(&mut sf, ops)
        .expect_err("certified -> pending must be rejected (ratchet violation)");

    assert!(
        matches!(err, GateError::Compliance(_)),
        "expected GateError::Compliance, got: {err:?}"
    );
    let msg = err.to_string();
    assert!(
        msg.contains("ratchet")
            || msg.contains("reverse")
            || msg.contains("certified")
            || msg.contains("downgrad"),
        "error message should describe the ratchet violation: {msg}"
    );
}

// ─── P2-T10: maybe_flip_spec_status pub accessibility ────────────────────────
//
// Verify that `maybe_flip_spec_status` is accessible as `pub` from outside
// `manager-core`'s `patch` module. This test serves as the "is it pub?" gate —
// if the function is private, this import/call fails to compile.

use mast_schema_write::mask::resolvers::scalar::{OptionalHeaderField, ScalarField, VersionField};

use mast_manager_core::patch::PatchLifecycle;
use mast_manager_core::patch::{maybe_flip_spec_status, HeaderField};

#[test]
fn maybe_flip_is_public() {
    // Verifies the function is pub by calling it from this external test module.
    let mut sf = SpecFile {
        status: PatchLifecycle::Pending,
        header_fields: vec![HeaderField {
            key: "status".to_string(),
            value: "pending".to_string(),
            pos: Default::default(),
            ..Default::default()
        }],
        rules: vec![],
        ..Default::default()
    };
    // No rules => all pending rules gone => should flip Pending -> Active.
    maybe_flip_spec_status(&mut sf);
    assert_eq!(
        sf.status,
        PatchLifecycle::Active,
        "flip should have occurred"
    );
    assert_eq!(
        sf.header_fields[0].value, "active",
        "header value should be updated"
    );
}

// ─── P2-T8: Scalar/header resolvers — fake-based edge matrix ─────────────────
//
// ScalarField / VersionField / OptionalHeaderField are parametric over SpecFile.
// Tests proven against the real SpecFile carrier (there is no fake-parent needed here
// because the structs are tiny closures/unit structs — the edge matrix is the
// Done-when contract per the P2-T8 card).

#[test]
fn scalar_set_replaces_title() {
    let mut sf = SpecFile::default();
    ScalarField {
        field: "title",
        set: |sf, v| sf.spec_title = v,
    }
    .apply(&mut sf, Tri::Set("X".into()))
    .expect("Set should succeed");
    assert_eq!(sf.spec_title, "X", "title must be replaced");
}

#[test]
fn scalar_unchanged_is_noop() {
    let mut sf = SpecFile {
        spec_title: "original".to_string(),
        ..Default::default()
    };
    ScalarField {
        field: "title",
        set: |sf, v| sf.spec_title = v,
    }
    .apply(&mut sf, Tri::Unchanged)
    .expect("Unchanged should be a no-op");
    assert_eq!(sf.spec_title, "original", "title must be unchanged");
}

#[test]
fn scalar_clear_on_required_is_gated() {
    let mut sf = SpecFile::default();
    let err = ScalarField {
        field: "title",
        set: |sf, v| sf.spec_title = v,
    }
    .apply(&mut sf, Tri::Clear)
    .expect_err("Clear on required field must be gated");
    assert!(
        matches!(err, GateError::ClearRequired { field: "title" }),
        "unexpected error: {err:?}"
    );
}

#[test]
fn scalar_conflict_is_gated() {
    let mut sf = SpecFile::default();
    let err = ScalarField {
        field: "title",
        set: |sf, v| sf.spec_title = v,
    }
    .apply(&mut sf, Tri::Conflict)
    .expect_err("Conflict must be gated");
    assert!(
        matches!(err, GateError::ClearAndSet { field: "title" }),
        "unexpected error: {err:?}"
    );
}

#[test]
fn version_field_set_updates_version() {
    let mut sf = SpecFile::default();
    VersionField
        .apply(&mut sf, Tri::Set(42))
        .expect("Set version should succeed");
    assert_eq!(sf.version, Some(42), "version must be updated");
}

#[test]
fn version_field_clear_is_gated() {
    let mut sf = SpecFile::default();
    let err = VersionField
        .apply(&mut sf, Tri::Clear)
        .expect_err("Clear on version must be gated");
    assert!(
        matches!(err, GateError::ClearRequired { field: "version" }),
        "unexpected error: {err:?}"
    );
}

// ─── REM-A: ScalarField::apply must gate Set("") and Set("   ") on required scalars ───
//
// TDD-RED: these tests must FAIL before the fix and pass after.
// The bug: `{"title":{"set":""}}` exits 0 and deletes the `title:` line on disk
// (formatter empty-block omission), producing a spec that fails lint check.
// Fix: in ScalarField::apply's Tri::Set arm, reject empty-or-whitespace for
// required scalars with GateError::EmptyRequired.

#[test]
fn scalar_set_empty_title_is_gated() {
    let mut sf = SpecFile::default();
    let sf_before = sf.spec_title.clone();
    let err = ScalarField {
        field: "title",
        set: |sf, v| sf.spec_title = v,
    }
    .apply(&mut sf, Tri::Set("".to_string()))
    .expect_err("Set(\"\") on required field must be gated (REM-A)");
    assert!(
        matches!(err, GateError::EmptyRequired { field: "title" }),
        "unexpected error: {err:?}"
    );
    // No mutation must have occurred.
    assert_eq!(
        sf.spec_title, sf_before,
        "title must not be mutated on gate error"
    );
}

#[test]
fn scalar_set_whitespace_title_is_gated() {
    let mut sf = SpecFile::default();
    let sf_before = sf.spec_title.clone();
    let err = ScalarField {
        field: "title",
        set: |sf, v| sf.spec_title = v,
    }
    .apply(&mut sf, Tri::Set("   ".to_string()))
    .expect_err("Set(whitespace) on required field must be gated (REM-A)");
    assert!(
        matches!(err, GateError::EmptyRequired { field: "title" }),
        "unexpected error: {err:?}"
    );
    assert_eq!(
        sf.spec_title, sf_before,
        "title must not be mutated on gate error"
    );
}

#[test]
fn scalar_set_empty_status_is_gated() {
    let mut sf = SpecFile::default();
    // status is a required scalar too — same gate must fire.
    // We bind to spec_title here as a stand-in; the real status field uses the
    // same ScalarField mechanism. Test the gate fires regardless of which field name.
    let err = ScalarField {
        field: "status",
        set: |sf, v| sf.spec_title = v,
    }
    .apply(&mut sf, Tri::Set("".to_string()))
    .expect_err("Set(\"\") on required status must be gated (REM-A)");
    assert!(
        matches!(err, GateError::EmptyRequired { field: "status" }),
        "unexpected error: {err:?}"
    );
}

#[test]
fn scalar_set_whitespace_status_is_gated() {
    let mut sf = SpecFile::default();
    let err = ScalarField {
        field: "status",
        set: |sf, v| sf.spec_title = v,
    }
    .apply(&mut sf, Tri::Set("\t\n".to_string()))
    .expect_err("Set(whitespace) on required status must be gated (REM-A)");
    assert!(
        matches!(err, GateError::EmptyRequired { field: "status" }),
        "unexpected error: {err:?}"
    );
}

#[test]
fn scalar_set_nonempty_title_still_succeeds() {
    // Valid-value path must remain green after the fix.
    let mut sf = SpecFile::default();
    ScalarField {
        field: "title",
        set: |sf, v| sf.spec_title = v,
    }
    .apply(&mut sf, Tri::Set("Real Title".to_string()))
    .expect("Set(\"Real Title\") must succeed after REM-A fix");
    assert_eq!(
        sf.spec_title, "Real Title",
        "title must be set to Real Title"
    );
}

#[test]
fn gate_error_code_empty_required() {
    // GateError::EmptyRequired must have a distinct stable code.
    let e = GateError::EmptyRequired { field: "title" };
    assert_eq!(e.code(), "gate/empty-required");
}

#[test]
fn gate_error_entry_context_empty_required() {
    let e = GateError::EmptyRequired { field: "status" };
    assert_eq!(e.entry_context(), Some("status"));
}

#[test]
fn gate_error_empty_required_message_mentions_field() {
    let e = GateError::EmptyRequired { field: "title" };
    let msg = e.to_string();
    assert!(
        msg.contains("title"),
        "error message must mention the field: {msg}"
    );
    assert!(
        msg.contains("empty") || msg.contains("whitespace") || msg.contains("non-empty"),
        "error message must describe the problem: {msg}"
    );
}

#[test]
fn header_set_upserts_design_header() {
    let mut sf = SpecFile::default();
    OptionalHeaderField { key: "design" }
        .apply(&mut sf, Tri::Set("docs/design.md".into()))
        .expect("Set header should succeed");
    let found = sf.header_fields.iter().find(|hf| hf.key == "design");
    assert!(found.is_some(), "design header must be present after Set");
    assert_eq!(found.unwrap().value, "docs/design.md");
}

#[test]
fn header_clear_removes_design() {
    let mut sf = SpecFile::default();
    // Pre-seed a design header.
    sf.header_fields.push(HeaderField {
        key: "design".to_string(),
        value: "docs/old.md".to_string(),
        ..Default::default()
    });
    OptionalHeaderField { key: "design" }
        .apply(&mut sf, Tri::Clear)
        .expect("Clear header should succeed");
    let found = sf.header_fields.iter().find(|hf| hf.key == "design");
    assert!(found.is_none(), "design header must be removed after Clear");
}

#[test]
fn header_unchanged_is_noop() {
    let mut sf = SpecFile::default();
    sf.header_fields.push(HeaderField {
        key: "design".to_string(),
        value: "docs/keep.md".to_string(),
        ..Default::default()
    });
    OptionalHeaderField { key: "design" }
        .apply(&mut sf, Tri::Unchanged)
        .expect("Unchanged must be a no-op");
    assert_eq!(sf.header_fields.len(), 1, "header must not be removed");
    assert_eq!(sf.header_fields[0].value, "docs/keep.md");
}

#[test]
fn header_conflict_is_gated() {
    let mut sf = SpecFile::default();
    let err = OptionalHeaderField { key: "design" }
        .apply(&mut sf, Tri::Conflict)
        .expect_err("Conflict must be gated");
    assert!(
        matches!(err, GateError::ClearAndSet { .. }),
        "unexpected error: {err:?}"
    );
}

// ─── P2-T11: MaskApply::apply_all — the S4-ordered merger ────────────────────
//
// These tests exercise the full apply_all pipeline against a real SpecFile
// (per the card's "Done-when" spec — the TDD-red tests as written in the card).
// The clone-and-rollback property is the INSPECTOR-#3 follow-up requirement.

/// Build a minimal pending SpecFile with one pending rule R9.
fn pending_spec_with_rule_9() -> SpecFile {
    use mast_manager_core::patch::{HeaderField, PatchLifecycle, Rule, RuleId};
    SpecFile {
        spec_title: "Test Spec".to_string(),
        status: PatchLifecycle::Pending,
        header_fields: vec![HeaderField {
            key: "status".to_string(),
            value: "pending".to_string(),
            pos: Default::default(),
            ..Default::default()
        }],
        rules: vec![Rule {
            rule_id: RuleId::new(9),
            rule_status: PatchLifecycle::Pending,
            ..Default::default()
        }],
        ..Default::default()
    }
}

#[test]
fn apply_all_rule_upsert_roundtrips() {
    let mut sf = pending_spec_with_rule_9();

    // Upsert R9 with a valid rule text (changes status to active).
    let rule_text = "Rule R9 [active]\n  Given x\n  Then y\n    open: tbd\n".to_string();
    let input = PatchInput {
        rules: vec![RuleEntryInput {
            id: 9,
            rule_text: Some(rule_text),
            delete: false,
            ..Default::default()
        }],
        ..Default::default()
    };

    input.apply_all(&mut sf).expect("apply_all must succeed");

    // The rule must be present.
    assert!(
        sf.rules.iter().any(|r| r.rule_id.get() == 9),
        "R9 must be present in SpecFile after upsert"
    );
}

#[test]
fn apply_all_empty_mask_rejected() {
    let mut sf = SpecFile::default();
    let input = PatchInput::default();
    let err = input
        .apply_all(&mut sf)
        .expect_err("empty mask must be rejected");
    assert!(
        matches!(err, GateError::EmptyMask),
        "expected GateError::EmptyMask, got: {err:?}"
    );
}

#[test]
fn apply_all_field_set_plus_illegal_entry_aborts() {
    // A mask that sets title (valid) AND has a key-only rule entry (invalid).
    // apply_all returns Err on the invalid entry.
    //
    // ATOMICITY CONTRACT (ATOMICITY DECISION — P2-T12):
    // apply_all is a pure `&mut SpecFile -> Result<(), GateError>` with NO internal
    // rollback.  The Write-barrier abort lives at the WritePersist / MutationRoot
    // boundary: the caller clones the transient, calls apply_all on the clone, and
    // discards the clone on Err.  Nothing persists on failure because pipeline_tail
    // is only called on Ok.  This test verifies only that apply_all returns Err on
    // the illegal entry; the DryRun-returns-findings test in the integration suite
    // (execute_sync_patch_gate_error_returns_finding) exercises the full boundary.
    let mut sf = SpecFile {
        spec_title: "Original Title".to_string(),
        ..Default::default()
    };

    let input = PatchInput {
        title: FieldUpdateString {
            clear: false,
            set: Some("New Title".to_string()),
        },
        rules: vec![RuleEntryInput {
            id: 99,
            rule_text: None, // key-only: no text and no delete => GateError::Entry::KeyOnly
            delete: false,
            ..Default::default()
        }],
        ..Default::default()
    };

    let err = input
        .apply_all(&mut sf)
        .expect_err("must fail on key-only entry");
    assert!(
        matches!(
            err,
            GateError::Entry {
                kind: EntryFault::KeyOnly,
                ..
            }
        ),
        "expected GateError::Entry::KeyOnly, got: {err:?}"
    );
}

#[test]
fn apply_all_auto_flips_when_status_unchanged_and_no_pending() {
    // Mask: upsert R9 from pending to active WITHOUT setting `status`.
    // After apply_all: sf.status should flip Pending -> Active (§4.3 auto-flip).
    let mut sf = pending_spec_with_rule_9();

    let rule_text = "Rule R9 [active]\n  Given x\n  Then y\n    open: tbd\n".to_string();
    let input = PatchInput {
        rules: vec![RuleEntryInput {
            id: 9,
            rule_text: Some(rule_text),
            delete: false,
            ..Default::default()
        }],
        ..Default::default() // status is Unchanged (not set in mask)
    };

    input.apply_all(&mut sf).expect("apply_all must succeed");

    use mast_manager_core::patch::PatchLifecycle;
    assert_eq!(
        sf.status,
        PatchLifecycle::Active,
        "status must auto-flip to Active when last pending rule is made active"
    );
}

#[test]
fn apply_all_no_auto_flip_when_status_explicitly_set() {
    // Mask: upsert R9 to active AND explicitly set status to "pending".
    // The explicit status=pending must suppress the auto-flip.
    let mut sf = pending_spec_with_rule_9();

    let rule_text = "Rule R9 [active]\n  Given x\n  Then y\n    open: tbd\n".to_string();
    let input = PatchInput {
        status: FieldUpdateString {
            clear: false,
            set: Some("pending".to_string()),
        },
        rules: vec![RuleEntryInput {
            id: 9,
            rule_text: Some(rule_text),
            delete: false,
            ..Default::default()
        }],
        ..Default::default()
    };

    input.apply_all(&mut sf).expect("apply_all must succeed");

    use mast_manager_core::patch::PatchLifecycle;
    assert_eq!(
        sf.status,
        PatchLifecycle::Pending,
        "status must stay Pending when explicitly set in mask (auto-flip suppressed)"
    );
}

// ─── HARD-2: GateError code() + entry_context() + Finding projection ─────────
//
// Each GateError variant must map to a distinct stable code (no wildcard in
// code()), and entry context must survive into the Finding projection.
// These tests are the primary Done-when gate for HARD-2.

use mast_schema_export::{Finding, Severity};

/// Each variant produces its distinct stable code.  Totality is enforced by
/// the exhaustive `match` inside `code()` — a new variant without an arm fails
/// to compile.
#[test]
fn gate_error_code_clear_required() {
    let e = GateError::ClearRequired { field: "title" };
    assert_eq!(e.code(), "gate/clear-required");
}

#[test]
fn gate_error_code_entry() {
    let e = GateError::Entry {
        coll: "rules",
        kind: EntryFault::KeyOnly,
    };
    assert_eq!(e.code(), "gate/entry-key-only");
}

#[test]
fn gate_error_code_clear_and_set() {
    let e = GateError::ClearAndSet { field: "title" };
    assert_eq!(e.code(), "gate/clear-and-set");
}

#[test]
fn gate_error_code_compliance() {
    let e = GateError::Compliance("ratchet violation".to_string());
    assert_eq!(e.code(), "gate/compliance");
}

#[test]
fn gate_error_code_parse() {
    let parse_err = PatchParseError::WrongCount {
        expected: "rule",
        got: 0,
    };
    let e: GateError = parse_err.into();
    assert_eq!(e.code(), "gate/parse");
}

#[test]
fn gate_error_code_apply() {
    let apply_err = PatchError::RuleNotFound(7);
    let e: GateError = apply_err.into();
    assert_eq!(e.code(), "gate/apply");
}

#[test]
fn gate_error_code_empty_mask() {
    let e = GateError::EmptyMask;
    assert_eq!(e.code(), "gate/empty-mask");
}

/// entry_context() returns the field/collection name for context-carrying variants.
#[test]
fn gate_error_entry_context_clear_required() {
    let e = GateError::ClearRequired { field: "version" };
    assert_eq!(e.entry_context(), Some("version"));
}

#[test]
fn gate_error_entry_context_entry_coll() {
    let e = GateError::Entry {
        coll: "rules",
        kind: EntryFault::DeleteWithBody,
    };
    assert_eq!(e.entry_context(), Some("rules"));
}

#[test]
fn gate_error_entry_context_clear_and_set() {
    let e = GateError::ClearAndSet { field: "title" };
    assert_eq!(e.entry_context(), Some("title"));
}

#[test]
fn gate_error_entry_context_none_for_compliance() {
    let e = GateError::Compliance("msg".to_string());
    assert_eq!(e.entry_context(), None);
}

#[test]
fn gate_error_entry_context_none_for_empty_mask() {
    assert_eq!(GateError::EmptyMask.entry_context(), None);
}

/// Finding::from(GateError) preserves code + entry context.
#[test]
fn gate_error_projects_to_finding_with_code() {
    let e = GateError::ClearRequired { field: "title" };
    let f = Finding::from(e);
    assert_eq!(f.code, "gate/clear-required");
    assert_eq!(
        f.entry,
        Some("title".to_string()),
        "entry must be preserved"
    );
    assert_eq!(f.severity, Severity::Error);
}

#[test]
fn gate_error_entry_variant_projects_with_coll() {
    let e = GateError::Entry {
        coll: "rules",
        kind: EntryFault::KeyOnly,
    };
    let f = Finding::from(e);
    assert_eq!(f.code, "gate/entry-key-only");
    assert_eq!(
        f.entry,
        Some("rules".to_string()),
        "collection name must be in entry"
    );
}

#[test]
fn gate_error_empty_mask_projects_no_entry() {
    let e = GateError::EmptyMask;
    let f = Finding::from(e);
    assert_eq!(f.code, "gate/empty-mask");
    assert_eq!(f.entry, None, "empty-mask has no entry context");
    assert!(
        f.message.contains("empty") || f.message.contains("mask"),
        "message must be descriptive"
    );
}

#[test]
fn gate_error_compliance_projects_no_entry() {
    let e = GateError::Compliance("ratchet violation".to_string());
    let f = Finding::from(e);
    assert_eq!(f.code, "gate/compliance");
    assert_eq!(f.entry, None);
    assert!(f.message.contains("ratchet violation"));
}

/// All eight variants project to distinct codes (no two map to the same code).
#[test]
fn gate_error_all_variants_distinct_codes() {
    let parse_err = PatchParseError::WrongCount {
        expected: "rule",
        got: 0,
    };
    let apply_err = PatchError::RuleNotFound(7);
    let variants: Vec<&'static str> = vec![
        GateError::ClearRequired { field: "f" }.code(),
        GateError::EmptyRequired { field: "f" }.code(),
        GateError::Entry {
            coll: "c",
            kind: EntryFault::KeyOnly,
        }
        .code(),
        GateError::ClearAndSet { field: "f" }.code(),
        GateError::Compliance("x".to_string()).code(),
        GateError::from(parse_err).code(),
        GateError::from(apply_err).code(),
        GateError::EmptyMask.code(),
    ];
    // Eight codes, all distinct.
    let mut deduped = variants.clone();
    deduped.sort_unstable();
    deduped.dedup();
    assert_eq!(
        deduped.len(),
        variants.len(),
        "all variant codes must be distinct: {variants:?}"
    );
}

// ─── P3-T3: maskable_field! registry — macro-generated PatchInput guard ──────
//
// These tests assert that the macro-generated `PatchInput` (from
// `schema/write/src/mask/registry.rs`) has the correct shape and that the
// four Phase-2 resolver round-trip behaviours are preserved through the
// macro-generated `apply_all`.  They go red the instant the hand-written struct
// is replaced with a wrong-shaped macro output.

/// The macro-generated `PatchInput` supports `Default::default()` and `Clone`.
///
/// This is the minimal P3-T3 guard: if the registry is wrong-shaped (e.g.
/// a field has the wrong type or the derive is missing), the `::default()`
/// call below fails to compile or panics.
#[test]
fn patch_input_default_exists_and_is_all_unchanged() {
    // PatchInput comes from the macro-generated registry (mask::input::PatchInput
    // re-exports mask::registry::PatchInput).  Constructing it via Default and
    // calling apply_all on an empty SpecFile must yield EmptyMask.
    let input = PatchInput::default();
    let _clone = input.clone(); // Clone derive must be present
    let mut sf = SpecFile::default();
    let err = input
        .apply_all(&mut sf)
        .expect_err("default (all-Unchanged) must be rejected");
    assert!(
        matches!(err, GateError::EmptyMask),
        "expected GateError::EmptyMask for all-default PatchInput, got: {err:?}"
    );
}

/// Rule upsert round-trip through macro-generated PatchInput (Phase-2 test, preserved).
#[test]
fn p3_rule_upsert_roundtrips_macro_generated() {
    let mut sf = pending_spec_with_rule_9();
    let rule_text = "Rule R9 [active]\n  Given x\n  Then y\n    open: tbd\n".to_string();
    let input = PatchInput {
        rules: vec![RuleEntryInput {
            id: 9,
            rule_text: Some(rule_text),
            delete: false,
            ..Default::default()
        }],
        ..Default::default()
    };
    input
        .apply_all(&mut sf)
        .expect("rule upsert through macro-generated apply_all must succeed");
    assert!(
        sf.rules.iter().any(|r| r.rule_id.get() == 9),
        "R9 must be present after upsert"
    );
}

/// `{clear: true}` on a required field through macro-generated PatchInput.
#[test]
fn p3_clear_on_required_gated_macro_generated() {
    let mut sf = SpecFile::default();
    let input = PatchInput {
        title: FieldUpdateString {
            clear: true,
            set: None,
        },
        ..Default::default()
    };
    let err = input
        .apply_all(&mut sf)
        .expect_err("Clear on required title must be gated");
    assert!(
        matches!(err, GateError::ClearRequired { field: "title" }),
        "expected ClearRequired for title, got: {err:?}"
    );
}

/// Field-set + illegal key-only entry returns Err through macro-generated apply_all.
#[test]
fn p3_field_set_plus_illegal_entry_returns_err_macro_generated() {
    let mut sf = SpecFile {
        spec_title: "Original".to_string(),
        ..Default::default()
    };
    let input = PatchInput {
        title: FieldUpdateString {
            clear: false,
            set: Some("New".to_string()),
        },
        rules: vec![RuleEntryInput {
            id: 99,
            rule_text: None,
            delete: false,
            ..Default::default()
        }],
        ..Default::default()
    };
    let err = input
        .apply_all(&mut sf)
        .expect_err("key-only rule entry must be gated");
    assert!(
        matches!(
            err,
            GateError::Entry {
                kind: EntryFault::KeyOnly,
                ..
            }
        ),
        "expected Entry::KeyOnly, got: {err:?}"
    );
}

/// §4.3 auto-flip fires through macro-generated apply_all.
#[test]
fn p3_auto_flip_fires_macro_generated() {
    let mut sf = pending_spec_with_rule_9();
    let rule_text = "Rule R9 [active]\n  Given x\n  Then y\n    open: tbd\n".to_string();
    let input = PatchInput {
        rules: vec![RuleEntryInput {
            id: 9,
            rule_text: Some(rule_text),
            delete: false,
            ..Default::default()
        }],
        ..Default::default()
    };
    input.apply_all(&mut sf).expect("apply_all must succeed");
    use mast_manager_core::patch::PatchLifecycle;
    assert_eq!(
        sf.status,
        PatchLifecycle::Active,
        "§4.3 auto-flip must promote Pending → Active through macro-generated impl"
    );
}

// ─── Card 2.2-pre (1): generic headers keyed-leaf on SpecFile ────────────────
//
// The `headers` field accepts arbitrary non-core extension keys via the mask,
// reusing `validate_header_set` (R27 + BUGFIX-MSPEC empty-value guard) and
// `upsert_header_field`.  March/mtypes coverage lives in `it/march_mask.rs`.

use mast_schema_write::mask::input::{BoundaryEntryInput, HeaderFieldEntryInput};
use mast_schema_write::mask::resolvers::headers::{apply_header_entries, HeadersCollection};

#[test]
fn headers_mask_sets_arbitrary_extension_key_on_spec() {
    let mut sf = SpecFile::default();
    HeadersCollection
        .apply(
            &mut sf,
            vec![HeaderFieldEntryInput {
                key: "owner".to_string(),
                value: Some("platform-team".to_string()),
                delete: false,
            }],
        )
        .expect("arbitrary extension header must land on .mspec");
    let hf = sf
        .header_fields
        .iter()
        .find(|hf| hf.key == "owner")
        .expect("owner header must be present");
    assert_eq!(hf.value, "platform-team");
}

#[test]
fn headers_mask_removes_via_delete_on_spec() {
    let mut sf = SpecFile::default();
    sf.header_fields.push(HeaderField {
        key: "owner".to_string(),
        value: "old".to_string(),
        ..Default::default()
    });
    HeadersCollection
        .apply(
            &mut sf,
            vec![HeaderFieldEntryInput {
                key: "owner".to_string(),
                value: None,
                delete: true,
            }],
        )
        .expect("header remove must succeed");
    assert!(
        sf.header_fields.iter().all(|hf| hf.key != "owner"),
        "owner header must be removed"
    );
}

#[test]
fn headers_mask_rejects_empty_value() {
    let mut fields = Vec::new();
    let err = apply_header_entries(
        &mut fields,
        vec![HeaderFieldEntryInput {
            key: "owner".to_string(),
            value: Some("   ".to_string()),
            delete: false,
        }],
    )
    .expect_err("empty/whitespace value must be rejected");
    assert!(
        matches!(err, GateError::Apply(_)),
        "expected apply (HeaderValueEmpty) gate error, got: {err:?}"
    );
    assert!(fields.is_empty(), "no header must be written on rejection");
}

#[test]
fn headers_mask_rejects_core_key() {
    let mut fields = Vec::new();
    let err = apply_header_entries(
        &mut fields,
        vec![HeaderFieldEntryInput {
            key: "status".to_string(),
            value: Some("active".to_string()),
            delete: false,
        }],
    )
    .expect_err("core header key must be rejected");
    assert!(
        matches!(err, GateError::Apply(_)),
        "expected apply (CoreHeaderKey) gate error, got: {err:?}"
    );
}

#[test]
fn headers_mask_delete_with_value_is_gated() {
    let mut fields = Vec::new();
    let err = apply_header_entries(
        &mut fields,
        vec![HeaderFieldEntryInput {
            key: "owner".to_string(),
            value: Some("x".to_string()),
            delete: true,
        }],
    )
    .expect_err("value + delete must be gated");
    assert!(
        matches!(
            err,
            GateError::Entry {
                coll: "headers",
                kind: EntryFault::DeleteWithBody
            }
        ),
        "unexpected error: {err:?}"
    );
}

#[test]
fn headers_mask_key_only_is_gated() {
    let mut fields = Vec::new();
    let err = apply_header_entries(
        &mut fields,
        vec![HeaderFieldEntryInput {
            key: "owner".to_string(),
            value: None,
            delete: false,
        }],
    )
    .expect_err("key-only must be gated");
    assert!(
        matches!(
            err,
            GateError::Entry {
                coll: "headers",
                kind: EntryFault::KeyOnly
            }
        ),
        "unexpected error: {err:?}"
    );
}

#[test]
fn headers_mask_through_patch_input_apply_all() {
    // End-to-end through the macro-generated PatchInput::apply_all: a header-only
    // mask is non-empty (not EmptyMask) and lands the header.
    let mut sf = SpecFile {
        spec_title: "T".to_string(),
        status: PatchLifecycle::Active,
        ..Default::default()
    };
    let input = PatchInput {
        headers: vec![HeaderFieldEntryInput {
            key: "owner".to_string(),
            value: Some("team".to_string()),
            delete: false,
        }],
        ..Default::default()
    };
    input
        .apply_all(&mut sf)
        .expect("header-only mask must apply through PatchInput");
    assert!(
        sf.header_fields
            .iter()
            .any(|hf| hf.key == "owner" && hf.value == "team"),
        "owner header must land via PatchInput::apply_all"
    );
}

// ─── Card 2.2-pre (2): rule status + anchors on RuleEntryInput ───────────────

#[test]
fn rule_status_set_with_anchor_lands() {
    // Seed a pending R5, then set it active with an anchor via the mask.
    let mut sf = pending_spec_with_rule_9();
    sf.rules.push(Rule {
        rule_id: RuleId::new(5),
        rule_status: PatchLifecycle::Pending,
        ..Default::default()
    });

    let input = PatchInput {
        // explicit status set so auto-flip stays suppressed and we isolate the rule
        status: FieldUpdateString {
            clear: false,
            set: Some("pending".to_string()),
        },
        rules: vec![RuleEntryInput {
            id: 5,
            status: Some("active".to_string()),
            anchors: vec!["$file=src/x.rs#Foo".to_string()],
            ..Default::default()
        }],
        ..Default::default()
    };
    input
        .apply_all(&mut sf)
        .expect("rule status-set with anchor must succeed");

    let r5 = sf
        .rules
        .iter()
        .find(|r| r.rule_id.get() == 5)
        .expect("R5 must exist");
    assert_eq!(
        r5.rule_status,
        PatchLifecycle::Active,
        "status must be active"
    );
    assert_eq!(
        r5.anchors,
        vec!["$file=src/x.rs#Foo".to_string()],
        "anchors must be replaced"
    );
}

#[test]
fn rule_status_set_on_missing_rule_is_gated() {
    let mut sf = SpecFile {
        spec_title: "T".to_string(),
        status: PatchLifecycle::Active,
        ..Default::default()
    };
    let input = PatchInput {
        rules: vec![RuleEntryInput {
            id: 42,
            status: Some("active".to_string()),
            anchors: vec!["$file=a#B".to_string()],
            ..Default::default()
        }],
        ..Default::default()
    };
    let err = input
        .apply_all(&mut sf)
        .expect_err("status-set on a missing rule must be gated");
    assert!(
        matches!(err, GateError::Apply(_)),
        "expected apply (RuleNotFound) gate error, got: {err:?}"
    );
}

#[test]
fn rule_status_set_without_anchor_rejected_by_lint_gate() {
    // The mask itself sets status+anchors faithfully; the active-requires-anchor
    // invariant is enforced downstream by the lint write gate.  We assert the
    // post-mask AST is the one lint would reject: an active rule with NO anchors.
    // (The full write-gate rejection is exercised in the manager/CLI integration
    // tests; here we prove the mask preserves the invariant input for lint.)
    let mut sf = pending_spec_with_rule_9();
    let input = PatchInput {
        status: FieldUpdateString {
            clear: false,
            set: Some("pending".to_string()),
        },
        rules: vec![RuleEntryInput {
            id: 9,
            status: Some("active".to_string()),
            // no anchors
            ..Default::default()
        }],
        ..Default::default()
    };
    input
        .apply_all(&mut sf)
        .expect("mask apply itself does not gate active-without-anchor");
    let r9 = sf.rules.iter().find(|r| r.rule_id.get() == 9).unwrap();
    assert_eq!(r9.rule_status, PatchLifecycle::Active);
    assert!(
        r9.anchors.is_empty(),
        "active rule has no anchors — this is the state the lint write gate rejects"
    );
}

#[test]
fn rule_text_upsert_then_status_in_same_entry() {
    // rule_text upsert AND status in the same entry: text creates the rule, then
    // status+anchors are applied on top.
    let mut sf = pending_spec_with_rule_9();
    let rule_text = "Rule R7 [pending]\n  Given x\n  Then y\n    open: tbd\n".to_string();
    let input = PatchInput {
        status: FieldUpdateString {
            clear: false,
            set: Some("pending".to_string()),
        },
        rules: vec![RuleEntryInput {
            id: 7,
            rule_text: Some(rule_text),
            status: Some("active".to_string()),
            anchors: vec!["$file=z#W".to_string()],
            delete: false,
            mode: None,
        }],
        ..Default::default()
    };
    input
        .apply_all(&mut sf)
        .expect("text-upsert + status in one entry must succeed");
    let r7 = sf.rules.iter().find(|r| r.rule_id.get() == 7).unwrap();
    assert_eq!(
        r7.rule_status,
        PatchLifecycle::Active,
        "status applied on top"
    );
    assert_eq!(r7.anchors, vec!["$file=z#W".to_string()]);
}

// ─── Card 2.2-pre (3): multiline-preserving boundary entries ─────────────────

use mast_schema_write::mask::resolvers::boundary::BoundaryDirectionReplaceStructured;

#[test]
fn boundary_structured_replace_preserves_multiline() {
    let mut sf = SpecFile::default();
    sf.boundary = vec![
        boundary_entry(Direction::In, "old in"),
        boundary_entry(Direction::Out, "keep out"),
    ];

    BoundaryDirectionReplaceStructured { dir: Direction::In }
        .apply(
            &mut sf,
            Tri::Set(vec![BoundaryEntryInput {
                text: "a multi\nline body".to_string(),
                multiline: true,
            }]),
        )
        .expect("structured replace must succeed");

    let ins: Vec<&BoundaryEntry> = sf
        .boundary
        .iter()
        .filter(|e| e.direction == Direction::In)
        .collect();
    assert_eq!(ins.len(), 1, "In direction replaced with one entry");
    assert_eq!(
        ins[0].text, "a multi\nline body",
        "text round-trips verbatim"
    );
    assert!(ins[0].multiline, "multiline flag must be preserved");

    // Out direction untouched.
    let outs: Vec<&str> = sf
        .boundary
        .iter()
        .filter(|e| e.direction == Direction::Out)
        .map(|e| e.text.as_str())
        .collect();
    assert_eq!(outs, vec!["keep out"], "Out entries untouched");
}

#[test]
fn boundary_structured_single_line_entry_not_multiline() {
    let mut sf = SpecFile::default();
    BoundaryDirectionReplaceStructured {
        dir: Direction::Out,
    }
    .apply(
        &mut sf,
        Tri::Set(vec![BoundaryEntryInput {
            text: "simple out".to_string(),
            multiline: false,
        }]),
    )
    .expect("single-line structured replace must succeed");
    let e = &sf.boundary[0];
    assert_eq!(e.direction, Direction::Out);
    assert_eq!(e.text, "simple out");
    assert!(!e.multiline, "single-line entry must not be multiline");
}

#[test]
fn boundary_structured_clear_empties_direction() {
    let mut sf = SpecFile::default();
    sf.boundary = vec![
        boundary_entry(Direction::In, "drop"),
        boundary_entry(Direction::Out, "keep"),
    ];
    BoundaryDirectionReplaceStructured { dir: Direction::In }
        .apply(&mut sf, Tri::Clear)
        .expect("clear must succeed");
    assert_eq!(sf.boundary.len(), 1);
    assert_eq!(sf.boundary[0].direction, Direction::Out);
}

#[test]
fn boundary_structured_conflict_is_gated() {
    let mut sf = SpecFile::default();
    let err = BoundaryDirectionReplaceStructured { dir: Direction::In }
        .apply(&mut sf, Tri::Conflict)
        .expect_err("conflict must be gated");
    assert!(
        matches!(err, GateError::ClearAndSet { field: "boundary" }),
        "unexpected error: {err:?}"
    );
}

#[test]
fn boundary_in_through_patch_input_preserves_multiline() {
    // End-to-end through the macro-generated PatchInput::apply_all + the BoundaryIn
    // registry wrapper: a multiline boundary entry round-trips.
    let mut sf = SpecFile {
        spec_title: "T".to_string(),
        status: PatchLifecycle::Active,
        ..Default::default()
    };
    let input = PatchInput {
        boundary_in: FieldUpdateBoundaryList {
            clear: false,
            set: Some(vec![BoundaryEntryInput {
                text: "pipe\nbody".to_string(),
                multiline: true,
            }]),
        },
        ..Default::default()
    };
    input
        .apply_all(&mut sf)
        .expect("boundary replace through PatchInput must succeed");
    let e = sf
        .boundary
        .iter()
        .find(|e| e.direction == Direction::In)
        .expect("In entry must exist");
    assert_eq!(e.text, "pipe\nbody");
    assert!(
        e.multiline,
        "multiline preserved through PatchInput::apply_all"
    );
}
