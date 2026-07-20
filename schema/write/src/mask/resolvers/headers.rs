//! `HeadersCollection` — generic extension-header keyed-leaf for all 3 kinds.
//!
//! Card 2.2-pre: a single keyed-leaf collection over arbitrary non-core
//! extension header keys, available on `SpecFile`, `MarchFile`, AND `MtypesFile`.
//! For `.march` / `.mtypes` this is the first mask-mediated header-editing path.
//!
//! # Why not `KeyedLeafCollection`?
//!
//! Headers are not parsed from a text fragment and do not construct a `To` via a
//! `key_of`-derived key — they operate directly on the parent's
//! `Vec<HeaderField>` via the already-tested manager-core helpers
//! `validate_header_set` (R27 key/value validation + BUGFIX-MSPEC empty-value
//! guard) and `upsert_header_field` (in-place upsert / idempotent remove).  The
//! `(value, delete)` quadrant matrix is the same one `KeyedLeafCollection`
//! enforces, so it is reproduced here against the `Vec<HeaderField>` accessor.
//!
//! # Quadrant table (per `HeaderFieldEntryInput`)
//!
//! | `value`   | `delete` | outcome                                                 |
//! |-----------|----------|---------------------------------------------------------|
//! | `Some(_)` | `true`   | `GateError::Entry { DeleteWithBody }`                   |
//! | `None`    | `false`  | `GateError::Entry { KeyOnly }`                          |
//! | `None`    | `true`   | remove the header `key` (idempotent if absent)         |
//! | `Some(v)` | `false`  | `validate_header_set` then upsert (set/replace)        |
//!
//! `validate_header_set` rejects core-key collisions (`CoreHeaderKey`), invalid
//! key charset (`InvalidHeaderKey`), newline-bearing values
//! (`HeaderValueContainsNewline`), and empty / whitespace-only values
//! (`HeaderValueEmpty`) BEFORE any mutation — the same rules the manager's
//! `header set` path enforces.

use mast_manager_core::patch::{
    upsert_header_field, validate_header_set, HeaderField, MarchFile, MtypesFile, SpecFile,
};

use crate::mask::field::{EntryFault, GateError, MaskField};
use crate::mask::input::HeaderFieldEntryInput;

/// The collection name used in `GateError::Entry { coll }` attribution.
const HEADERS_COLL: &str = "headers";

/// Apply a batch of header entries to a parent's `Vec<HeaderField>` in order.
///
/// Reuses `validate_header_set` (R27 + empty-value guard) and
/// `upsert_header_field` (in-place upsert / idempotent remove).  Returns the
/// first gate/apply error encountered; the caller holds the transient and
/// discards it on `Err` (no internal rollback).
pub fn apply_header_entries(
    fields: &mut Vec<HeaderField>,
    entries: Vec<HeaderFieldEntryInput>,
) -> Result<(), GateError> {
    for e in entries {
        match (e.value, e.delete) {
            // value + delete: mutually exclusive.
            (Some(_), true) => {
                return Err(GateError::Entry {
                    coll: HEADERS_COLL,
                    kind: EntryFault::DeleteWithBody,
                });
            }
            // neither value nor delete: key-only is a no-op request — reject.
            (None, false) => {
                return Err(GateError::Entry {
                    coll: HEADERS_COLL,
                    kind: EntryFault::KeyOnly,
                });
            }
            // tombstone: remove the header (idempotent). Still validate the key so
            // a core-key removal request is rejected the same way a set is.
            (None, true) => {
                validate_header_set(&e.key, &None).map_err(GateError::Apply)?;
                upsert_header_field(fields, e.key, None);
            }
            // upsert: validate (R27 + empty guard) then set/replace in place.
            (Some(v), false) => {
                let value = Some(v);
                validate_header_set(&e.key, &value).map_err(GateError::Apply)?;
                upsert_header_field(fields, e.key, value);
            }
        }
    }
    Ok(())
}

/// Generic extension-header keyed-leaf resolver.
///
/// Implements `MaskField` for `SpecFile`, `MarchFile`, and `MtypesFile`; each
/// impl forwards to [`apply_header_entries`] over the parent's `header_fields`.
pub struct HeadersCollection;

impl MaskField<SpecFile> for HeadersCollection {
    type Wire = Vec<HeaderFieldEntryInput>;

    fn apply(
        &self,
        sf: &mut SpecFile,
        entries: Vec<HeaderFieldEntryInput>,
    ) -> Result<(), GateError> {
        apply_header_entries(&mut sf.header_fields, entries)
    }
}

impl MaskField<MarchFile> for HeadersCollection {
    type Wire = Vec<HeaderFieldEntryInput>;

    fn apply(
        &self,
        mf: &mut MarchFile,
        entries: Vec<HeaderFieldEntryInput>,
    ) -> Result<(), GateError> {
        apply_header_entries(&mut mf.header_fields, entries)
    }
}

impl MaskField<MtypesFile> for HeadersCollection {
    type Wire = Vec<HeaderFieldEntryInput>;

    fn apply(
        &self,
        mf: &mut MtypesFile,
        entries: Vec<HeaderFieldEntryInput>,
    ) -> Result<(), GateError> {
        apply_header_entries(&mut mf.header_fields, entries)
    }
}
