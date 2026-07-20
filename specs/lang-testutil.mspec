spec: lang-testutil
title: Fixture conventions and test embedding
status: active
version: 1

uses { component:Testutil } from lang

Targets
  $read_fixture @file=lang/testutil/src/lib.rs#read_fixture
  $write_file @file=lang/testutil/src/lib.rs#write_file
  $write_mast_toml @file=lang/testutil/src/lib.rs
  $fixtures_fs @file=lang/testutil/src/lib.rs
  $testdata_tree @file=lang/testutil/testdata/valid/minimal.mspec
  $parse_all_goldens @file=lang/parser/tests/it/parser_test.rs
  $lint_helpers @file=lint/tests/it/lint_test.rs

Depends on
  lang-parser >= 1

Define
  fixture_match_table:
    | the closed `match` block inside the {Testutil.read_fixture} that maps each known fixture path to a `&'static str` produced by an {include_str_macro} invocation , with an
    | unmatched arm that panics
  include_str_macro:
    | the Rust standard `include_str!` macro that the compiler resolves at build time to a `&'static str` containing the literal contents of a fixture file , with the path argument
    | resolved relative to the source file
  valid_minimal_fixture:
    | the fixture covering only the five core colon-delimited header fields (lang , spec , title , status , version ; lang is optional in mast/3) , used to assert minimal parser
    | acceptance
  write_mast_toml_function:
    | the test helper that stages a minimal mast.toml file at a supplied directory with a specs_dir key pointing at a relative spec root , used by lint and store tests that
    | exercise the config-discovery path without hand-rolling a TOML writer
  valid_full_fixture: the fixture exercising every block and rule construct at once , used to assert that the parser produces a complete AST
  goldens_category:
    | the subdirectory `lang/testutil/testdata/valid/goldens/` that holds one comprehensive `.mspec` per file ; the current population is 14 files but the number is NOT pinned by a
    | hard-coded equality test in Rust -- enforcement is by byte-equality on each golden's matching `.sexp` companion in `lang/debug/tests/dump_test.rs::corpus_goldens` , so adding
    | a fixture without producing its companion fails CI even though no single test asserts the count
  golden_count_test:
    | the historical Go-era `TestParseAllValidGoldens` that pinned the golden count by hard-coded equality ; the Rust replacement is the iterating `corpus_goldens` byte-equality
    | test described in {goldens_category} and the `corpus_no_parse_errors` sweep in `lang/parser/tests/parse_test.rs` that walks the live `specs/` tree ; the historical hard-coded
    | count test is NOT carried over to Rust because per-fixture byte-equality plus the missing-companion failure path is strictly stronger
  invalid_category: the subdirectory under the testdata root whose files are each a deliberately malformed spec , with each filename naming the failure mode it targets
  failure_mode_name: the shape of invalid-fixture filenames -- one or more underscore-separated lowercase words that describe the parser or linter error the fixture triggers
  lint_filter_helpers: the per-package test helpers that partition a lint result slice by severity , one for errors and one for warnings
  shared_test_fixtures: the convention that the lint package reuses the lang test-utility helpers rather than defining its own file-writing or fixture-reading primitives

Boundary
  in: contract of the {Testutil.read_fixture} for reading embedded fixtures by path
  in: contract of the {Testutil.write_file} for on-disk test setup , as used by lint tests
  in: the {fixture_match_table} declaring , via {include_str_macro} arms , that fixtures are compiled into the test binary , so tests do not read disk at runtime
  in: the three fixture categories , namely the {valid_minimal_fixture} , the {valid_full_fixture} , and the {goldens_category} , plus the {invalid_category}
  in: the invariant that each invalid fixture is named after its {failure_mode_name}
  in: the reuse of {lint_filter_helpers} inside the lint package and the reuse of the {Testutil.write_file} across lint tests
  out: the contents of any individual fixture file
  out: which validator each invalid fixture exercises , since that mapping is owned by the per-file lint specs
  out: a hard-coded golden-count assertion ; the Rust regression strategy is per-fixture byte-equality rather than count parity

Compliance mast-governance
  certified: yes

Invariant I1.compile_time_fixtures [active]
  | every fixture path passed to the {Testutil.read_fixture} MUST be served by a compile-time {include_str_macro} arm inside the {fixture_match_table} , never by reading the
  | operating system filesystem at test runtime

Invariant I2.golden_sexp_companion [active]
  | every committed `.mspec` file under {goldens_category} MUST have a companion `.sexp` file under `lang/debug/testdata/goldens/` so the `corpus_goldens` byte-equality test in
  | `lang/debug/tests/dump_test.rs` can verify it

Invariant I3.invalid_naming_convention [active]
  every filename in the {invalid_category} MUST end with the .mspec extension and MUST match its {failure_mode_name} convention

Rule R1 [active $read_fixture]
  Given a test calls the {Testutil.read_fixture} with a path relative to the testdata root
  Then the helper MUST return the file contents as a `&'static str` by dispatching through the {fixture_match_table}
    MUST no_disk_io: the helper reads only from the {fixture_match_table} , whose arms each delegate to an {include_str_macro} invocation resolved at compile time
    MUST fatal_on_missing: a path that does not match any arm of the {fixture_match_table} causes a test-fatal panic rather than returning an empty string

Rule R2 [active $fixtures_fs]
  Given the test-utility file defines the {Testutil.read_fixture} as a closed `match` over fixture paths
  Then the {fixture_match_table} MUST contain one {include_str_macro} arm per committed fixture under the testdata root , with an unmatched arm that panics
    MUST closed_set:
      | every fixture under valid , valid/goldens , and invalid subdirectories of the testdata root has an explicit arm in the {fixture_match_table} , and adding or removing a
      | fixture file requires editing the arm set in the same change
    MUST compile_time:
      | each arm uses {include_str_macro} so the fixture contents are baked into the test binary at compile time and test runs do not depend on the working directory or on disk
      | layout

Rule R3 [active $testdata_tree]
  Given the testdata tree is organized for tests
  Then three fixture categories MUST be available: the {valid_minimal_fixture} , the {valid_full_fixture} , and the {goldens_category} , plus the {invalid_category}
    MUST valid_minimal: the {valid_minimal_fixture} declares only lang , spec , title , status , and version as colon-delimited header fields
    MUST valid_full: the {valid_full_fixture} uses every block type and rule construct the parser supports
    MUST goldens: the {goldens_category} holds comprehensive per-domain specs that the parser MUST accept without errors
    MUST invalid: every file under the {invalid_category} is a deliberately malformed spec paired with its {failure_mode_name}

Rule R4 [active $parse_all_goldens]
  Given the {goldens_category} contains a set of `.mspec` files
  Then
    | a corresponding `.sexp` companion under `lang/debug/testdata/goldens/` MUST exist for every `.mspec` golden , and the `corpus_goldens` byte-equality test in
    | `lang/debug/tests/dump_test.rs` MUST pass against every pair
    MUST byte_equality_enforces:
      | a dropped , added , or renamed golden without its matching `.sexp` companion (or with a stale `.sexp`) fails the `corpus_goldens` test ; this is strictly stronger than the
      | historical Go-era hard-coded count test
    MUST update_policy: any change to the set of goldens MUST be accompanied by the matching `.sexp` regeneration in the same change ; no separate count test needs updating
    MUST corpus_sweep:
      | the live `specs/` tree is additionally swept by `corpus_no_parse_errors` in `lang/parser/tests/parse_test.rs` , which fails on any spec that fails to parse cleanly

Rule R5 [active $testdata_tree]
  Given a file is added under the {invalid_category}
  Then the filename MUST be chosen to match the {failure_mode_name} convention so the intent of each invalid fixture is readable from its name alone
    MUST name_shape: the filename uses lowercase words joined by underscores and ends with the .mspec extension
    MUST one_failure_per_file: each invalid fixture targets a single failure mode named by its filename

Rule R6 [active $lint_helpers]
  Given a lint-package test needs to assert the severity mix of a result slice
  Then the test MUST call the {lint_filter_helpers} rather than filtering inline
    MUST shared_helpers: the lint-package helper file exposes one function that returns error-severity entries and one that returns warning-severity entries
    MUST no_inline_loops: tests use these helpers so a change to the severity representation only requires updating one location

Rule R7 [active $write_file]
  Given a lint test needs to stage a spec file or a supporting source file on disk for use by the linker
  Then the test MUST call the {Testutil.write_file} under a temporary directory rather than hand-rolling directory creation and file writing
    MUST temp_dir: the caller supplies a temporary directory obtained from the testing package
    MUST absolute_path: the helper returns the absolute path of the written file so callers can feed it to the linter entry points
    MUST cross_package_reuse: the lint package reuses this helper from the lang test-utility package , matching the {shared_test_fixtures} convention

Rule R8 [active $write_mast_toml]
  Given a lint or store test needs to stage a mast.toml so that the config-discovery path accepts the test root
  Then the test MUST call the {write_mast_toml_function} under a temporary directory rather than hand-writing a TOML literal
    MUST specs_dir_key: the helper emits a minimal `specs_dir = "<relative-path>"` entry using the argument supplied by the caller
    MUST deterministic: the helper overwrites any pre-existing mast.toml at the same path so repeated calls in table-driven tests produce the same on-disk shape
    MUST shared_helper: lint tests , store tests , and any future test that exercises `config.Load` reuse this helper rather than hand-rolling TOML emission
