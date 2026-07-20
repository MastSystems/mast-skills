spec: mast-config
title: Project config file at repo root declaring specs directory and extension schema path
status: active
version: 1

uses { component:MastTomlLoader } from config

Targets
  $config_pkg @file=cfg/src/lib.rs
  $config_file @file=mast.toml

Depends on
  index-discovery >= 1

Define
  config_file:
    | a TOML file named `mast.toml` located at the root of a project that consumes the mast toolchain ; its presence signals the repository root and declares where specs and the
    | optional {extension_schema} live
  specs_dir_key:
    | the required string key `specs_dir` whose value is a path relative to the {config_file} pointing to the directory that `mast_index::discover()` walks for `.mspec` files
  schema_file_key:
    | the optional string key `schema_file` whose value is a path relative to the {config_file} pointing to the {extension_schema} file ; when absent the linter behaves as if no
    | extension schema is present
  config_package:
    | a Rust crate at `cfg/` (workspace member `mast-config` ; the directory is `cfg/` not `config/` to dodge a rules_rust splicer bug) exposing a `Config` struct and a
    | `load(start_dir: &str) -> Result<Config, ConfigError>` function that locates , parses , and validates the {config_file} ; this crate is the sole entry point for config access
    | and is imported by the CLI , `index/` , and `lint/schema/`
  config_discovery:
    | the process of locating the {config_file} ; `load` searches `start_dir` for `mast.toml` and walks upward through parent directories until a match is found or the filesystem
    | root is reached
  relative_path_resolution:
    | every path in the {config_file} is resolved relative to the directory containing the {config_file} itself ; absolute paths in the config are a validation error

Boundary
  in:
    | the {config_file} name and location ; its TOML schema with {specs_dir_key} and {schema_file_key} ; {config_discovery} from a starting directory ; {relative_path_resolution}
    | rules ; the `Config` struct and `load` function contract exposed by {config_package} ; error reporting for missing , malformed , or invalid {config_file} content
  out:
    | the contents of the directory pointed to by {specs_dir_key} which are governed by index-discovery ; the contents of the file pointed to by {schema_file_key} which are
    | governed by custom-headers ; CLI flag overrides for config paths which are deferred to a future spec ; environment variable overrides

Compliance mast-governance
  certified: yes

Invariant I1.toml_only [active]
  the {config_file} format is TOML parsed by the `toml` workspace dependency ; no other config format is supported

Invariant I2.config_mandatory [active]
  | the {config_file} is mandatory for every `mast` subcommand that touches specs or the schema ; absence is reported as an error with a message instructing the user to create a
  | `mast.toml`

Invariant I3.leaf_crate [active]
  {config_package} MUST NOT import `lint/` , `lang/` , `store/` , or `index/` ; it is a leaf crate so any other crate may depend on it without creating an import cycle

Invariant I4.relative_paths [active]
  all paths declared in the {config_file} are relative to the {config_file} location ; {config_package} resolves them to absolute paths before returning the `Config` struct

Invariant I5.exposes_config_path [active]
  the `Config` struct returned by `load` exposes the absolute path to the config file itself so callers can derive additional relative paths if needed

Rule R1 [active $config_pkg]
  Given a project consumes the mast toolchain and declares its layout
  Then the project MUST provide a {config_file} at its root
    MUST file_name: the config file MUST be named exactly `mast.toml`
    MUST location: the config file MUST sit at the directory a user treats as the project root
    MUST format: the file contents MUST be valid TOML parseable by the `toml` workspace dependency
    MUST specs_dir_required: the {specs_dir_key} MUST be present with a non-empty string value
    MAY schema_file_optional: the {schema_file_key} MAY be omitted ; when omitted the linter treats the project as having no extension schema
    MUST no_absolute_paths: values for {specs_dir_key} and {schema_file_key} MUST be relative paths ; absolute paths are a validation error
    MUST unknown_keys_rejected: any top-level TOML key other than the allowlisted set is reported as an error to guard against typos
    MUST allowlist:
      | the current allowlist is exactly `specs_dir` , `schema_file` , and `loop` ; the `loop` table is consumed by `mast-loop` (`loop/src/config.rs::LoopConfig`) and is NOT
      | validated by {config_package} -- its contents are passed through opaquely so a typo inside the `loop` table is a `mast-loop` concern , not a `mast-config` concern
    success.self_describing: a reader of `mast.toml` can locate the spec corpus and the extension schema without inspecting Rust source code

Rule R2 [active $config_pkg]
  Given a user invokes a `mast` subcommand that reads specs or the schema
  Then {config_package} MUST locate the {config_file} via {config_discovery}
    MUST start_dir: `load` accepts a `start_dir: &str` argument ; the CLI passes the directory named by the `--root` flag or the current working directory when the flag is absent
    MUST upward_walk: `load` checks `start_dir` for `mast.toml` ; if not found it walks upward through parent directories until it finds one or reaches the filesystem root
    MUST hard_fail:
      | when no {config_file} is found anywhere in the upward walk `load` returns a `ConfigError::NoConfigFound` whose message instructs the user to create a `mast.toml` at the
      | project root
    MUST deterministic: once found the located {config_file} defines the project root for the rest of the invocation ; no further discovery is performed
    invariant.single_source: a single invocation of any `mast` subcommand consults exactly one {config_file}

Rule R3 [active $config_pkg]
  Given {config_package} has located and parsed a {config_file}
  Then it MUST resolve all declared paths to absolute paths before returning the `Config` struct
    MUST resolve_specs_dir:
      | the absolute path of {specs_dir_key} is computed as `std::path::Path::join(config_dir , config.specs_dir)` followed by lexical normalization that removes `.` and resolves
      | `..`
    MUST resolve_schema_file: when {schema_file_key} is present the absolute path is computed the same way as {specs_dir_key}
    MUST validate_existence: {config_package} MUST verify the resolved {specs_dir_key} path is an existing directory ; a missing directory is reported as an error
    MAY validate_schema_existence:
      | when {schema_file_key} is present {config_package} MAY verify the resolved path is an existing regular file ; a missing file is reported as an error
    MUST NOT symlink_escape:
      | neither resolved path may escape the directory tree rooted at the {config_file} location via `..` or symlinks that point outside it ; such cases are reported as errors
    invariant.idempotent: a second call to `load` from any subdirectory of the project root returns identical resolved paths

Rule R4 [active $config_pkg]
  Given consumers of {config_package} need the resolved paths
  Then the `Config` struct MUST expose a stable public API
    MUST fields:
      | `Config` has public fields `path: PathBuf` (absolute path to the `mast.toml` file) , `root: PathBuf` (absolute path to the directory containing the file) , `specs_dir:
      | PathBuf` (absolute) , and `schema_file: Option<PathBuf>` (absolute ; `None` when the key is absent)
    MUST immutable: the returned `Config` is not mutated by {config_package} after `load` returns ; callers MUST treat it as read-only
    MUST consumers:
      | `mast_index::discover()` uses `Config.specs_dir` as its walk root ; `mast_lint_schema::load_extension()` reads from `Config.schema_file` when the field is present
    success.consumer_contract:
      | a test double that constructs a `Config` directly without touching disk can drive `mast_index::discover()` and `mast_lint_schema::load_extension()` end to end
    invariant.no_side_effects: `load` performs only filesystem reads ; it never writes files , mutates environment , or logs to stdout

Rule R5 [active $config_file]
  Given the {config_file} declares project layout
  Then the repository containing this spec MUST ship its own `mast.toml` as the reference example
    MUST this_repo: the mast-spec repository itself contains a `mast.toml` at its root with `specs_dir = "specs"` and no `schema_file` key since the project has no extension fields
    MUST ci_gates:
      | the CI spec-lint gate (`mast ci specs`, orchestrated by `cloudbuild.yaml`) MUST run from the repository root so {config_discovery} succeeds without flag overrides
    success.dogfooding:
      | the repository root `mast.toml` declares `specs_dir = "specs"` and is the same config file format downstream consumers ship; `mast lint check .` resolves it with no
      | `--root` override

Rule R6 [retired]
  Cites cites.R1
  Given a caller invokes a `mast cite` subcommand that reads or writes the citation lockfile
  Then {config_package} MUST expose the resolved lockfile path as part of the `Config` struct and MUST enforce that the path canonicalizes strictly within the project root
    MUST lockfile_path_key:
      | the `Config` struct exposes a `lockfile_path` accessor that returns the absolute path to `<specs_dir>/mast.lock` ; the path is derived by joining `Config.specs_dir` with
      | the literal filename `mast.lock`
    MUST lockfile_within_root:
      | the resolved lockfile path MUST canonicalize to a path strictly within the directory containing `mast.toml` ; a `specs_dir` that resolves outside the project root causes
      | `Load` to return a config error before any lockfile operation runs
    MUST lockfile_discovery:
      | `mast cite ack` and `mast cite list` locate the lockfile via `Config::lockfile_path` ; no subcommand constructs the lockfile path independently of {config_package}
    MUST no_create_on_load: `Load` does not create the lockfile ; the lockfile is created by `mast cite ack` when it is absent per the bootstrap-on-absent behavior
    MUST relative_derivation:
      | `lockfile_path` is derived from `specs_dir` which is already resolved to an absolute path by R3 ; no additional user-supplied key is needed in `mast.toml`
