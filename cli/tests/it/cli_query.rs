//! Consolidated entry for query-surface tests: `mast list`, `mast graph`,
//! `mast describe`, `mast cite`, and the broader read-only subcommand
//! parity coverage.
//!
//! See `cli/tests/r24_journey.rs` for the rationale behind collapsing
//! per-test files into one cargo binary. Each `mod <name>` corresponds
//! to a former standalone test file in `cli/tests/`; behavior is
//! unchanged.

#[path = "cli_query/cite.rs"]
mod cite;
#[path = "cli_query/cli.rs"]
mod cli;
#[path = "cli_query/r11_graph_traversal.rs"]
mod r11_graph_traversal;
#[path = "cli_query/r18_r19_r20_cites_graph.rs"]
mod r18_r19_r20_cites_graph;
