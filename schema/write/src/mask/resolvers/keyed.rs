//! `KeyedLeafCollection<P, K, To, Wire>` — the ONE keyed-leaf merge mechanism (P2-T9 / HARD-3).
//!
//! # The single mechanism (seam S3, swarm-execution-guide §3)
//!
//! Rules, invariants, defines, components, and edges are all *keyed leaf collections*: a
//! parent (`SpecFile`/`MarchFile`/…) owns a `Vec<To>` where each `To` carries a key `K`.  The
//! merge contract is identical across all of them — only the `source` fn and the parent
//! accessors (`upsert`/`remove`) differ.  `KeyedLeafCollection` factors that contract out as
//! a struct of `fn` pointers, so the business logic (which constructor, which `Vec`) enters
//! ONLY at the registry boundary; the merge edge-matrix is proven once, against fakes.
//!
//! # Leaf construction modes: `LeafSource<To, Wire>`
//!
//! Leaves arrive in TWO distinct forms at the merge boundary:
//!
//! - **`Parse`** — the body is a raw text fragment (`&str`) that must be parsed into `To`
//!   (rules, invariants).  The `ParseError` propagates as `GateError::Parse`.
//! - **`Structured`** — the body is a typed wire value (`Wire`) that is directly converted
//!   to `To` without string round-tripping (defines — `name` + `value` arrive pre-structured
//!   on the wire).
//!
//! ```text
//! enum LeafSource<To, Wire> {
//!     Parse(fn(&str) -> Result<To, PatchParseError>),
//!     Structured(fn(Wire) -> To),
//! }
//! ```
//!
//! The `Wire` type parameter defaults to `()` so that collections using `Parse` mode do
//! not need to specify a wire type: `KeyedLeafCollection<SpecFile, RuleId, Rule>` is still
//! valid (Wire = ()).  Collections using `Structured` mode name their wire type explicitly:
//! `KeyedLeafCollection<SpecFile, String, DefineEntry, DefineEntryPayload>`.
//!
//! # `LeafBody<Wire>` — the body carried by each `LeafEntry`
//!
//! Each `LeafEntry` carries an `Option<LeafBody<Wire>>` rather than an `Option<String>`.
//! The two variants mirror the two `LeafSource` modes:
//!
//! - `LeafBody::Text(String)` — fed into `LeafSource::Parse`.
//! - `LeafBody::Structured(Wire)` — fed into `LeafSource::Structured`.
//!
//! Passing a `Text` body when the collection uses `Structured` mode (or vice-versa) is a
//! logic error and will panic — the body kind MUST match the source mode.  This invariant
//! is maintained at the registry boundary (`apply.rs`) and enforced by the type system when
//! a concrete `Wire` is non-unit.
//!
//! # The `(body, delete)` quadrant table
//!
//! Each `LeafEntry` carries `{ id: Option<K>, body: Option<LeafBody<Wire>>, delete: bool }`.
//! The four `(body, delete)` quadrants resolve as:
//!
//! | `body`      | `delete` | outcome                                                       |
//! |-------------|----------|---------------------------------------------------------------|
//! | `Some(_)`   | `true`   | `GateError::Entry { DeleteWithBody }` — body + delete mutually exclusive |
//! | `None`      | `false`  | `GateError::Entry { KeyOnly }` — key with neither body nor delete |
//! | `None`      | `true`   | tombstone — `remove(parent, &id)` (id required)               |
//! | `Some(b)`   | `false`  | `source(b)` then `upsert(parent, key_of(result), result)`     |
//!
//! Upsert is "replace-or-push": absent key ⇒ create, present key ⇒ replace in place.  This is
//! `RuleAdd`/`RuleUpdate` unified (the key is read off the *constructed* body via `key_of`, so
//! the create-vs-replace decision lives in the parent's `upsert` closure).
//!
//! # FAKE-infra note (load-bearing testing principle)
//!
//! Because every field is a `fn` pointer, the entire quadrant matrix is exercised in
//! `schema/write/tests/it.rs` against a FAKE parent (a plain struct) and a FAKE leaf (`String`),
//! with a trivial identity `source` using `LeafSource::Parse` — zero `SpecFile`/parse/lint/IO.
//! By parametricity (`TYPE_SYSTEMS_REFLEXES.md` §2) the contract proven over
//! `KeyedLeafCollection<FakeParent, …>` holds for the real `SpecFile` carrier.
//!
//! # Macro-friendliness (P3 note)
//!
//! The `maskable_field!` macro (P3) generates one `KeyedLeafCollection` per keyed-leaf
//! field.  To emit the correct mode, the macro inspects whether the field's leaf type has
//! a text-parse function or a structured-wire constructor and emits:
//!
//! - `LeafSource::Parse(parse_fn)` for text-parsed leaves (rules, invariants).
//! - `LeafSource::Structured(wire_fn)` for structured wire leaves (defines).
//!
//! The uniform `LeafSource` enum and the `Wire` type parameter give the macro a single
//! `KeyedLeafCollection` shape to emit regardless of mode — no special-casing required.

use crate::mask::field::{EntryFault, GateError};
use mast_manager_core::patch::PatchParseError;

// ─── LeafSource ───────────────────────────────────────────────────────────────

/// How a leaf body is constructed from wire input.
///
/// - `Parse` — the body is a raw text fragment that is parsed into `To`.  Used for
///   rules and invariants whose wire representation is spec-fragment text.
/// - `Structured` — the body is a typed `Wire` value that is directly converted to
///   `To` without text round-tripping.  Used for defines whose `name` + `value` arrive
///   pre-structured from the wire.
pub enum LeafSource<To, Wire = ()> {
    /// Parse a raw text fragment into `To`.
    Parse(fn(&str) -> Result<To, PatchParseError>),
    /// Convert a structured wire value directly into `To` (no text codec involved).
    Structured(fn(Wire) -> To),
}

// ─── LeafBody ─────────────────────────────────────────────────────────────────

/// The body carried by a `LeafEntry` — either raw text or a structured wire value.
///
/// Mirrors the two `LeafSource` modes.  `Wire` defaults to `()` for collections
/// that use `Parse` mode exclusively (rules, invariants, fake-infra tests).
pub enum LeafBody<Wire = ()> {
    /// A raw text fragment to be parsed by `LeafSource::Parse`.
    Text(String),
    /// A structured wire value to be converted by `LeafSource::Structured`.
    Structured(Wire),
}

// ─── LeafEntry ────────────────────────────────────────────────────────────────

/// One wire entry targeting a keyed-leaf collection.
///
/// - `id` — the key, when the wire supplied one.  Tombstones (`delete: true`) require it; for an
///   upsert the authoritative key is read off the *constructed* body (`key_of`), so a wire `id` on
///   an upsert is advisory only.
/// - `body` — the leaf body to construct and upsert, when present.
/// - `delete` — tombstone flag.
///
/// `Wire` defaults to `()` for text-only collections (rules, invariants, fakes).
pub struct LeafEntry<K, Wire = ()> {
    /// The key (id) the wire supplied, if any. Required for tombstones.
    pub id: Option<K>,
    /// The leaf body — either raw text (`Text`) or a structured wire value (`Structured`).
    pub body: Option<LeafBody<Wire>>,
    /// When `true`, remove the keyed entry (tombstone).
    pub delete: bool,
}

// ─── KeyedLeafCollection ──────────────────────────────────────────────────────

/// The single keyed-leaf merge mechanism for rules/invariants/defines/components/edges.
///
/// `P` is the parent AST node that OWNS the set (`SpecFile`), `K` the key type (`RuleId`,
/// `String`, …), `To` the leaf body type (`Rule`, `Invariant`, `DefineEntry`, …), and
/// `Wire` the structured input type for `Structured` mode (defaults to `()` for text-only
/// collections).
///
/// Only the `source`, `key_of`, `upsert`, and `remove` `fn` pointers carry business logic;
/// the `apply_entries` merge edge-matrix is fixed.
pub struct KeyedLeafCollection<P, K, To, Wire = ()> {
    /// Collection name for `GateError::Entry { coll }` attribution (e.g. `"rules"`).
    pub name: &'static str,
    /// How to construct a `To` from the incoming leaf body (text-parse or structured-wire).
    pub source: LeafSource<To, Wire>,
    /// Read the key off a constructed body (e.g. `|r| r.rule_id`).
    pub key_of: fn(&To) -> K,
    /// Upsert (replace-or-push) the constructed body into the parent. The PARENT owns the set.
    pub upsert: fn(&mut P, K, To),
    /// Remove the keyed entry from the parent (tombstone). Returns `true` if anything was removed.
    pub remove: fn(&mut P, &K) -> bool,
}

impl<P, K, To, Wire> KeyedLeafCollection<P, K, To, Wire> {
    /// Apply a batch of wire entries to the parent in document order.
    ///
    /// Resolves each entry by its `(body, delete)` quadrant (see module doc).  Returns the first
    /// gate/parse error encountered; on error the caller is responsible for rollback (the
    /// `apply_all` step in P2-T11 applies against a clone and only commits on full success).
    pub fn apply_entries(
        &self,
        parent: &mut P,
        entries: Vec<LeafEntry<K, Wire>>,
    ) -> Result<(), GateError> {
        for e in entries {
            match (e.body, e.delete) {
                // body + delete: mutually exclusive.
                (Some(_), true) => {
                    return Err(GateError::Entry {
                        coll: self.name,
                        kind: EntryFault::DeleteWithBody,
                    });
                }
                // neither body nor delete: key-only is a no-op request — reject.
                (None, false) => {
                    return Err(GateError::Entry {
                        coll: self.name,
                        kind: EntryFault::KeyOnly,
                    });
                }
                // tombstone: requires a key.
                (None, true) => {
                    let k = e.id.ok_or(GateError::Entry {
                        coll: self.name,
                        kind: EntryFault::KeyOnly,
                    })?;
                    (self.remove)(parent, &k);
                }
                // upsert: construct the body from the LeafSource, read its key, replace-or-push.
                (Some(b), false) => {
                    let constructed = match (&self.source, b) {
                        (LeafSource::Parse(parse_fn), LeafBody::Text(t)) => {
                            parse_fn(&t).map_err(GateError::Parse)?
                        }
                        (LeafSource::Structured(struct_fn), LeafBody::Structured(w)) => {
                            struct_fn(w)
                        }
                        // Mismatched body kind and source mode — logic error at the registry.
                        (LeafSource::Parse(_), LeafBody::Structured(_)) => {
                            panic!(
                                "KeyedLeafCollection '{}': LeafBody::Structured supplied but \
                                 source is LeafSource::Parse — registry wiring error",
                                self.name
                            );
                        }
                        (LeafSource::Structured(_), LeafBody::Text(_)) => {
                            panic!(
                                "KeyedLeafCollection '{}': LeafBody::Text supplied but \
                                 source is LeafSource::Structured — registry wiring error",
                                self.name
                            );
                        }
                    };
                    let k = (self.key_of)(&constructed);
                    (self.upsert)(parent, k, constructed);
                }
            }
        }
        Ok(())
    }
}
