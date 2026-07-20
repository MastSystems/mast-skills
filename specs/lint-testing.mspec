spec: lint-testing
title: Lint test harness discipline: in-memory per-file fixtures, TempProject staging for linker and check tests
status: active
version: 2

uses { component:PerFileLint, component:Linker, component:Check } from lint

References
  $temp_project @file=lang/testutil/src/lib.rs#TempProject
  $write_file @file=lang/testutil/src/lib.rs#write_file

Targets
  $parse_spec @file=lint/tests/it/lint_test.rs#parse_spec
  $link_tests @file=lint/tests/it/link_test.rs

Depends on
  corpus-encoding >= 1
  lang-testutil >= 1
  lint-check >= 1
  lint-per-file >= 2

Define
  in_memory_fixture: an inline string literal parsed into an ast SpecFile value inside the test body, with no filesystem involvement
  parse_spec_helper:
    | the test-only wrapper defined once in the per-file lint suite that wraps a string in AsciiBuffer and calls the refined parser entry, keeping the ASCII input boundary explicit
    | at the test edge per corpus-encoding
  temp_staging: a TempProject temporary directory seeded with mast.toml under which linker and check tests stage real spec files via the testutil file writer

Boundary
  in: the fixture discipline for per-file lint tests, linker tests, and check tests under lint/tests/
  out: the testutil helpers themselves and the embedded golden fixtures, both owned by lang-testutil
  out: which validator each fixture exercises, owned by the per-file lint specs

Rule R1 [active $parse_spec]
  Given a test exercises a per-file validator
  Then the test MUST build its fixture as an {in_memory_fixture} via the {parse_spec_helper} and call the per-file lint entry directly
    MUST no_filesystem: per-file lint tests do not touch the filesystem ; the fixture is an inline string parsed by the {parse_spec_helper}
    MUST ascii_boundary: the {parse_spec_helper} wraps input in AsciiBuffer so the corpus-encoding refinement stays explicit at the test boundary
    success.helper_resident: `fn parse_spec` is defined exactly once under lint/tests/it/ and reused across the per-file suite

Rule R2 [active $link_tests]
  Cites lang-testutil.R7
  Given a test exercises the linker, the check entry, or any path that requires discovery over real files
  Then the test MUST stage its specs as {temp_staging} rather than hand-rolling directory creation and file writing
    MUST temp_project: staging uses a fresh TempProject per test so cases are isolated and discovery-sensitive ordering is reproducible
    MUST shared_writer: file writes go through the lang-testutil file writer per lang-testutil R7 ; no test re-rolls its own write helper
    success.no_bespoke_writes:
      | `grep -c "fs::write" lint/tests/it/link_test.rs` and `grep -c "fs::write" lint/tests/it/check_test.rs` both return 0 ; the per-file lint suite carries 5 legacy direct
      | writes tracked as drift
