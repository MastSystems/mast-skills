//! Integration tests for `mast-schema-read`.

/// Verify that `QueryRoot` can be default-constructed, proving the crate links
/// and all its modules compile cleanly.
#[test]
fn query_root_constructs() {
    let _root = mast_schema_read::QueryRoot::default();
}
