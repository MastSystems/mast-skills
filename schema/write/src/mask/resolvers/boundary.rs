//! `BoundaryDirectionReplace` — direction-scoped boundary replace (P2-T9).
//!
//! # Replace-by-direction, not key
//!
//! Boundary entries are NOT keyed (no id), so they cannot reuse `KeyedLeafCollection`.  Instead a
//! `boundaryIn` / `boundaryOut` mask replaces *the whole list for one direction*, leaving the
//! other direction untouched:
//!
//! - `Tri::Unchanged` ⇒ no-op (field absent from the mutation input).
//! - `Tri::Clear`     ⇒ empty this direction (drop all entries for `dir`).
//! - `Tri::Set(lines)`⇒ drop all entries for `dir`, then parse + push each new line.
//! - `Tri::Conflict`  ⇒ `GateError::ClearAndSet { field: "boundary" }`.
//!
//! The parent (`SpecFile`) owns the set: `retain` clears the targeted direction, `push` re-adds.
//! Entries for the *other* direction are never touched.
//!
//! Each line is parsed via `mast_manager_core::patch::parse_single_boundary`, which expects a full
//! `Boundary` block body (e.g. `"Boundary\n  in: <text>\n"`); a parse failure surfaces as
//! `GateError::Parse`.
//!
//! `SpecFile` and `Direction` are named through the `mast-manager-core` re-export surface (the
//! write crate has no `mast-lang-ast` edge — see `manager/core/src/patch.rs` re-exports).

use crate::mask::field::{GateError, MaskField};
use crate::mask::input::BoundaryEntryInput;
use crate::mask::wire::Tri;
use mast_manager_core::patch::{parse_single_boundary, BoundaryEntry, Direction, SpecFile};

/// Replace every boundary entry for one direction with a freshly-parsed list.
///
/// `dir` selects which direction this mask owns; the opposite direction is preserved verbatim.
pub struct BoundaryDirectionReplace {
    /// The direction whose entries this mask replaces (`In` or `Out`).
    pub dir: Direction,
}

impl MaskField<SpecFile> for BoundaryDirectionReplace {
    type Wire = Tri<Vec<String>>;

    fn apply(&self, sf: &mut SpecFile, u: Tri<Vec<String>>) -> Result<(), GateError> {
        let lines = match u {
            Tri::Unchanged => return Ok(()),
            Tri::Clear => Vec::new(), // clear = empty this direction
            Tri::Set(v) => v,
            Tri::Conflict => return Err(GateError::ClearAndSet { field: "boundary" }),
        };
        // Parent clears the targeted direction (other direction untouched)…
        sf.boundary.retain(|e| e.direction != self.dir);
        // …then parses + sets each new line.
        for line in lines {
            let entry = parse_single_boundary(&line).map_err(GateError::Parse)?;
            sf.boundary.push(entry);
        }
        Ok(())
    }
}

/// Multiline-preserving direction-replace for `boundaryIn` / `boundaryOut`.
///
/// Card 2.2-pre: the bare-`[String!]` replace (`BoundaryDirectionReplace`) loses
/// `BoundaryEntry.multiline` because it round-trips each entry through
/// `parse_single_boundary`.  This resolver instead reconstructs each
/// `BoundaryEntry` DIRECTLY from a structured [`BoundaryEntryInput`]
/// (`{ text, multiline }`), so pipe-block (`| body`) entries survive a
/// whole-list replace byte-identically.
///
/// The direction whose entries this mask owns is `dir`; the opposite direction
/// is preserved verbatim.
pub struct BoundaryDirectionReplaceStructured {
    /// The direction whose entries this mask replaces (`In` or `Out`).
    pub dir: Direction,
}

impl MaskField<SpecFile> for BoundaryDirectionReplaceStructured {
    type Wire = Tri<Vec<BoundaryEntryInput>>;

    fn apply(&self, sf: &mut SpecFile, u: Tri<Vec<BoundaryEntryInput>>) -> Result<(), GateError> {
        let entries = match u {
            Tri::Unchanged => return Ok(()),
            Tri::Clear => Vec::new(), // clear = empty this direction
            Tri::Set(v) => v,
            Tri::Conflict => return Err(GateError::ClearAndSet { field: "boundary" }),
        };
        // Parent clears the targeted direction (other direction untouched)…
        sf.boundary.retain(|e| e.direction != self.dir);
        // …then reconstructs each entry faithfully (multiline preserved).
        for entry in entries {
            sf.boundary.push(BoundaryEntry {
                direction: self.dir.clone(),
                text: entry.text,
                multiline: entry.multiline,
                ..Default::default()
            });
        }
        Ok(())
    }
}
