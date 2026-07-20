//! SDL byte-equality guard for the mask input types (P3-T5).
//!
//! The `maskable_field!` macro (P3-T3) must emit `PatchInput` and its related
//! wire-input types byte-identically to the committed snapshot.  This test
//! CODIFIES that invariant and guards against future drift.
//!
//! ## Why read from `schema.graphql` rather than calling `mast_schema::build_schema()`?
//!
//! `mast-schema` depends on `mast-schema-write`, so `mast-schema-write`'s test
//! suite cannot depend on `mast-schema` (that would be a circular dependency).
//! The existing `schema/tests/it/schema_graphql_drift.rs` gate already asserts
//! byte-equality between `build_schema()` output and the committed
//! `schema.graphql`; this test therefore reads `schema.graphql` directly and
//! extracts the relevant slice.
//!
//! ## Snapshot
//!
//! `schema/write/tests/snapshots/mask_input.graphql` — the mask input-type
//! blocks.  To regenerate after an intentional schema change:
//!
//! ```sh
//! # 1. Update schema.graphql:
//! cargo run -q -p mast -- internal schema-dump > schema.graphql
//! # 2. Regenerate the slice snapshot (Python helper):
//! python3 tools/regen_mask_snapshot.py   # or run the extraction block below manually
//! # 3. Commit both files together.
//! ```
//!
//! The eleven types guarded here (Card 2.2-pre widened the surface):
//! - `input PatchInput`                 — 12 fields, camelCase `boundaryIn`/`boundaryOut`
//! - `input FieldUpdateString`          — `clear: Boolean! = false, set: String`
//! - `input FieldUpdateU32`             — `clear: Boolean! = false, set: Int`
//! - `input FieldUpdateBoundaryList`    — `clear: Boolean! = false, set: [BoundaryEntryInput!]`
//! - `input BoundaryEntryInput`         — `{ text, multiline }` (multiline-preserving replace)
//! - `input HeaderFieldEntryInput`      — `{ key, value, delete }` (generic ext-header keyed-leaf)
//! - `input RuleEntryInput`             — `{ id, ruleText, status, anchors, delete }`
//! - `input InvariantEntryInput`
//! - `input DefineEntryInput`
//! - `input ComplianceWire`
//! - `input SpecSelectorInput`

use std::fs;

use mast_lang_testutil::workspace_root;

/// The mask-input type names guarded by the byte-parity snapshot.
const MASK_INPUT_TYPES: &[&str] = &[
    "PatchInput",
    "FieldUpdateString",
    "FieldUpdateU32",
    "FieldUpdateBoundaryList",
    "BoundaryEntryInput",
    "HeaderFieldEntryInput",
    "RuleEntryInput",
    "InvariantEntryInput",
    "DefineEntryInput",
    "ComplianceWire",
    "SpecSelectorInput",
];

/// Extract one `input <TypeName> { ... }` block from the SDL text, including
/// any immediately-preceding triple-quoted doc comment.
///
/// Returns `None` if the type is not found.
fn extract_input_block<'a>(sdl: &'a str, type_name: &str) -> Option<&'a str> {
    let needle = format!("input {type_name} {{");
    let start_of_input = sdl.find(needle.as_str())?;

    // Walk back in the ORIGINAL text (before any trim) past whitespace and
    // any preceding triple-quoted doc comment.
    //
    // Strategy:
    //   1. From `start_of_input`, scan backwards past whitespace.
    //   2. If the character just before the whitespace ends with `"""` (a
    //      closing triple-quote), scan further back to find the opening `"""`.
    //   3. The block starts at that opening `"""`.
    let before = &sdl[..start_of_input];

    let block_start = {
        // Position just before the `input` keyword (after trimming trailing
        // whitespace/newlines from `before`).
        let trimmed_end = before.trim_end_matches(|c: char| c.is_ascii_whitespace());
        if let Some(search_in) = trimmed_end.strip_suffix("\"\"\"") {
            // There is a closing triple-quote immediately before the `input`
            // keyword (modulo whitespace).  Find the matching opening `"""`.
            // `search_in` is `trimmed_end` excluding the closing triple-quote.
            if let Some(open_pos) = search_in.rfind("\"\"\"") {
                // `open_pos` is the byte offset of the opening `"""` within
                // the slice `&sdl[..start_of_input]`.  The doc block starts
                // at `open_pos` in `sdl`.
                open_pos
            } else {
                start_of_input
            }
        } else {
            start_of_input
        }
    };

    // Find the matching closing `}`.
    let mut depth = 0usize;
    let mut end = start_of_input;
    for (i, ch) in sdl[start_of_input..].char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    end = start_of_input + i + 1;
                    break;
                }
            }
            _ => {}
        }
    }

    Some(&sdl[block_start..end])
}

/// Collect all guarded mask-input blocks from the SDL, joining with `\n`.
fn collect_mask_blocks(sdl: &str) -> String {
    let mut parts = Vec::new();
    for type_name in MASK_INPUT_TYPES {
        let block = extract_input_block(sdl, type_name)
            .unwrap_or_else(|| panic!("mask_sdl_parity: `input {type_name}` not found in SDL"));
        parts.push(block);
    }
    parts.join("\n")
}

/// Read the committed snapshot from `schema/write/tests/snapshots/mask_input.graphql`.
fn read_snapshot() -> String {
    // The snapshot lives adjacent to this test file in source.  At runtime
    // the workspace root is available via `mast_lang_testutil::workspace_root()`.
    let path = workspace_root()
        .join("schema")
        .join("write")
        .join("tests")
        .join("snapshots")
        .join("mask_input.graphql");
    fs::read_to_string(&path).unwrap_or_else(|e| {
        panic!(
            "mask_sdl_parity: failed to read snapshot {}: {e}",
            path.display()
        )
    })
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

/// The guarded mask-input types in the live `schema.graphql` must byte-match
/// the committed snapshot in `schema/write/tests/snapshots/mask_input.graphql`.
///
/// If this test fails after an intentional SDL change, regenerate the snapshot:
///
/// ```sh
/// cargo run -q -p mast -- internal schema-dump > schema.graphql
/// # then re-run the snapshot extraction (see doc at top of this module)
/// ```
#[test]
fn mask_input_types_match_snapshot() {
    let schema_path = workspace_root().join("schema.graphql");
    let sdl = fs::read_to_string(&schema_path)
        .unwrap_or_else(|e| panic!("mask_sdl_parity: failed to read schema.graphql: {e}"));

    let live_slice = collect_mask_blocks(&sdl);
    let snapshot = read_snapshot();

    // The snapshot ends with a newline; trim for a clean comparison.
    let snapshot_trimmed = snapshot.trim_end_matches('\n');

    assert_eq!(
        live_slice, snapshot_trimmed,
        "\n\nSDL PARITY FAILURE — mask input types in schema.graphql differ from snapshot.\n\
         If this is intentional, regenerate the snapshot:\n\
         1. cargo run -q -p mast -- internal schema-dump > schema.graphql\n\
         2. Regenerate schema/write/tests/snapshots/mask_input.graphql\n\
         3. Commit both.\n\n\
         Diff hint — snapshot (expected):\n{snapshot_trimmed}\n\n\
         Live (actual):\n{live_slice}\n"
    );
}

/// Each guarded mask-input type is individually findable in `schema.graphql`.
///
/// This guards against a type being dropped entirely from the schema.
#[test]
fn all_mask_input_types_present_in_schema() {
    let schema_path = workspace_root().join("schema.graphql");
    let sdl = fs::read_to_string(&schema_path)
        .unwrap_or_else(|e| panic!("mask_sdl_parity: failed to read schema.graphql: {e}"));

    for type_name in MASK_INPUT_TYPES {
        assert!(
            extract_input_block(&sdl, type_name).is_some(),
            "mask_sdl_parity: `input {type_name}` is MISSING from schema.graphql — \
             the maskable_field! registry may have dropped a type",
        );
    }
}

/// `PatchInput` has exactly 12 fields in the snapshot.
///
/// Card 2.2-pre added the generic `headers` keyed-leaf field (12th field), so
/// the original 11-field INV-1 count is now 12.
///
/// Counts occurrences of `\t` at the start of field lines (SDL field lines
/// inside an input block are indented with one tab).
#[test]
fn patch_input_has_exactly_12_fields() {
    let snapshot = read_snapshot();
    let patch_block =
        extract_input_block(&snapshot, "PatchInput").expect("PatchInput must be in snapshot");

    // Extract the body between the outer braces of `input PatchInput { ... }`.
    // GraphQL field declaration lines look like:
    //   `\ttitle: FieldUpdateString! = {clear: false, set: null}`
    // Doc comment lines look like:
    //   `\t"""`   or   `\tSpec title (required field — ...)`
    //
    // A field line starts with exactly one tab, followed by a lowercase/camel
    // identifier (no `"`, no uppercase at the start), then `: `.
    let field_lines: Vec<&str> = patch_block
        .lines()
        .filter(|l| {
            // Must start with exactly one tab.
            if !l.starts_with('\t') {
                return false;
            }
            let rest = &l[1..]; // strip the leading tab
                                // Must NOT be a doc-comment line (starts with `"""`) or continuation.
            if rest.starts_with('"') {
                return false;
            }
            // Must NOT be an empty line.
            if rest.is_empty() {
                return false;
            }
            // A field line's first character is a lowercase letter (GraphQL field
            // names start lowercase).
            let first = rest.chars().next().unwrap();
            if !first.is_ascii_lowercase() {
                return false;
            }
            // Must contain `: ` (field type separator).
            rest.contains(": ")
        })
        .collect();

    assert_eq!(
        field_lines.len(),
        12,
        "PatchInput must have exactly 12 fields (11 original + `headers`), found {}.\n\
         Field lines detected:\n{}",
        field_lines.len(),
        field_lines.join("\n")
    );
}

/// `PatchInput` contains `boundaryIn` and `boundaryOut` (camelCase) — not
/// `boundary_in` / `boundary_out` (snake_case).
///
/// This guards async-graphql's automatic snake→camelCase renaming for those
/// two fields specifically (since the macro uses Rust snake_case identifiers).
#[test]
fn patch_input_boundary_fields_are_camel_case() {
    let snapshot = read_snapshot();
    let patch_block =
        extract_input_block(&snapshot, "PatchInput").expect("PatchInput must be in snapshot");

    assert!(
        patch_block.contains("boundaryIn:"),
        "PatchInput must have `boundaryIn` (camelCase), not `boundary_in`"
    );
    assert!(
        patch_block.contains("boundaryOut:"),
        "PatchInput must have `boundaryOut` (camelCase), not `boundary_out`"
    );
    assert!(
        !patch_block.contains("boundary_in:"),
        "PatchInput must NOT have `boundary_in` (snake_case)"
    );
    assert!(
        !patch_block.contains("boundary_out:"),
        "PatchInput must NOT have `boundary_out` (snake_case)"
    );
}

/// `FieldUpdateString` has `clear: Boolean! = false, set: String` (no `!` on `set`).
#[test]
fn field_update_string_shape() {
    let snapshot = read_snapshot();
    let block = extract_input_block(&snapshot, "FieldUpdateString")
        .expect("FieldUpdateString must be in snapshot");
    assert!(
        block.contains("clear: Boolean! = false"),
        "FieldUpdateString must have `clear: Boolean! = false`"
    );
    assert!(
        block.contains("set: String"),
        "FieldUpdateString must have `set: String` (nullable — no `!`)"
    );
    assert!(
        !block.contains("set: String!"),
        "FieldUpdateString.set must be nullable (no `!`)"
    );
}
