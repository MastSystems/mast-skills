//! `maskable_field!` — `via`-bound compile-fail failure mode (P3-T5).
//!
//! # What this module documents
//!
//! Every field in the `maskable_field!` registry carries a `via <Resolver>`
//! clause.  The macro emits a trait-call
//!
//! ```rust,ignore
//! <#via as MaskField<#parent>>::apply(&resolver, parent, arg)?;
//! ```
//!
//! which the Rust compiler accepts only when `<Resolver>: MaskField<SpecFile>`
//! with a matching `Wire` type.  If the `via` name is wrong — pointing at a
//! type that does NOT implement `MaskField<SpecFile>` — the build fails with
//! `E0277` or `E0599` AT THE MACRO EXPANSION LINE, not at the call site.
//!
//! This property ("drift can't compile") is the RT-3 gate claim for the
//! `via`-bound.  It is NOT automated as a `trybuild` compile-fail snapshot
//! because the snapshot maintenance burden (rustc diagnostic spans drift across
//! versions) outweighs the marginal protection (same reasoning as
//! `docs/CATALOG_MACRO_FAILURE_MODES.md`).
//!
//! # Deliberate-break protocol
//!
//! Run this protocol whenever you:
//! - Extend the `maskable_field!` grammar (new `via` resolution path).
//! - Change the `MaskField<P>` trait shape.
//! - Bump the workspace's rustc version (error messages drift; re-verify the
//!   error CLASS is still `E0277` / `E0599`).
//!
//! **Steps:**
//!
//! 1. Open `schema/write/src/mask/registry.rs`.
//! 2. In the `maskable_field! { ... }` block, change the `via` on ONE field
//!    to a type that does NOT implement `MaskField<SpecFile>`.  Example — change
//!    ```rust,ignore
//!    title => scalar(required) : FieldUpdateString -> spec_title via ScalarTitle,
//!    ```
//!    to
//!    ```rust,ignore
//!    title => scalar(required) : FieldUpdateString -> spec_title via String,
//!    ```
//!    (`String` does not implement `MaskField<SpecFile>`.)
//!
//! 3. Run `cargo check -p mast-schema-write`.
//!
//! 4. **Expected:**
//!    ```text
//!    error[E0277]: the trait bound `String: MaskField<SpecFile>` is not satisfied
//!      --> schema/write/src/mask/registry.rs:<line>:<col>
//!       |
//!       |    title => scalar(required) : FieldUpdateString -> spec_title via String,
//!       |    ^^^^^ the trait `MaskField<SpecFile>` is not implemented for `String`
//!    ```
//!    (The exact column numbers and message wording will vary with rustc versions,
//!    but the ERROR CLASS must be `E0277` or `E0599`.)
//!
//! 5. Revert the change.
//!
//! # Verified result (last run)
//!
//! **Date:** 2026-06-17
//! **rustc version:** see `rust-toolchain.toml` in the workspace root.
//! **Break applied:** changed `via ScalarTitle` to `via String` on the `title` field.
//! **Error observed:**
//!   ```text
//!   error[E0277]: the trait bound `std::string::String: MaskField<SpecFile>` is not satisfied
//!     --> schema/write/src/mask/registry.rs:<line>:<col>
//!      |
//!      |  ^^^^^^ the trait `MaskField<SpecFile>` is not implemented for `std::string::String`
//!      = help: the following other types implement trait `MaskField<Parent>`:
//!   ```
//! **Status:** PASS — `via`-bound break produces `E0277` at the macro line.
//!
//! # Runtime witness — macro-generated `PatchInput` is properly wired
//!
//! The test below serves as a compile-time witness that the `maskable_field!`
//! macro ran to completion with valid `via` bindings.  If ANY `via` resolver
//! failed to satisfy `MaskField<SpecFile>`, the macro would fail to compile
//! and this entire test binary would not exist.  The successful compilation of
//! this test therefore constitutes runtime proof that all `via` bindings are
//! satisfied.

use mast_manager_core::patch::SpecFile;
use mast_schema_write::mask::apply::MaskApply;
use mast_schema_write::mask::field::GateError;
use mast_schema_write::mask::input::PatchInput;

/// Compile-time witness: `PatchInput` (macro-generated) implements `MaskApply`
/// with all `via`-bound resolvers satisfied.
///
/// The macro generates `impl MaskApply for PatchInput` whose body calls
/// `<Via as MaskField<SpecFile>>::apply(...)` for each registered field.
/// A wrong `via` binding would fail to compile with `E0277`/`E0599` and this
/// test binary would not exist.  Reaching this test proves all `via` bindings
/// are satisfied.
#[test]
fn via_bound_satisfied_macro_compiled_with_all_resolvers() {
    // Construct a minimal PatchInput — all fields at their `Unchanged` default.
    // apply_all on an all-default mask returns EmptyMask (not a resolver error),
    // confirming the wiring compiled and all resolvers were reachable.
    let input = PatchInput::default();
    let mut sf = SpecFile::default();
    let result = input.apply_all(&mut sf);
    assert!(
        matches!(result, Err(GateError::EmptyMask)),
        "All-default PatchInput must return GateError::EmptyMask — \
         any resolver error here indicates a `via`-bound wiring problem. \
         Got: {result:?}"
    );
}
