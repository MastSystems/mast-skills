//! Consolidated integration-test entry point for `mast-lint-schema`.
#[path = "it/core_schema.rs"]
mod core_schema;
#[path = "it/extension_schema.rs"]
mod extension_schema;
#[path = "it/field_trait.rs"]
mod field_trait;
#[path = "it/r7_burndown.rs"]
mod r7_burndown;
