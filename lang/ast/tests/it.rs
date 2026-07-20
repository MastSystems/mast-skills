//! Consolidated integration-test entry point for `mast-lang-ast`.
#[path = "it/ast.rs"]
mod ast;
#[path = "it/ast_test.rs"]
mod ast_test;
#[path = "it/block_kind_test.rs"]
mod block_kind_test;
#[path = "it/constraint_item_test.rs"]
mod constraint_item_test;
#[path = "it/serde_test.rs"]
mod serde_test;
