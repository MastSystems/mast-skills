//! Integration tests for `mast-schema-export`.
//!
//! Per P2-T1 TDD-red: verify the leaf types are public and constructable.

use mast_schema_export::{Direction, EdgeKind, MutationResult};

/// Construct `MutationResult::ok(vec![])` and assert `.success == true`.
/// References `Direction` and `EdgeKind` to prove they're public.
#[test]
fn export_types_resolve() {
    let result = MutationResult::ok(vec![]);
    assert!(result.success);
    assert!(result.message.is_none());
    assert!(result.warnings.is_empty());

    // Prove Direction and EdgeKind are accessible from the crate root.
    let _dir = Direction::Out;
    let _edge = EdgeKind::DependsOn;
}

/// Verify the failure constructor works as expected.
#[test]
fn mutation_result_err_has_message() {
    let result = MutationResult::err("something went wrong");
    assert!(!result.success);
    assert_eq!(result.message.as_deref(), Some("something went wrong"));
    assert!(result.warnings.is_empty());
}
