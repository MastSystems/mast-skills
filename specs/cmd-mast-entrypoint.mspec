spec: cmd-mast-entrypoint
title: mast binary entrypoint: thin wiring for the cli lint command tree
status: active
version: 1

uses { component:Cmd } from cli

Targets
  $main_fn @file=cmd/mast/src/main.rs

Depends on
  cli-command-tree >= 1

Define
  entrypoint: the fn main function defined in cmd/mast/src/main.rs that the Rust toolchain invokes when the compiled mast binary runs
  clap_root:
    | the top-level clap-derived Cli parser type re-exported from the mast_cli crate whose #[command(...)] attribute sets name to mast and a one-line description, and whose
    | #[command(version)] wires --version from the crate version
  crate_path: the binary crate path mast (package mast at cmd/mast in the workspace) used by cargo to install the binary
  install_target: the cargo install invocation cargo install --path cmd/mast (or cargo install mast once published) that compiles and installs the mast binary
  new_lint_command_fn: the exported function in the cli crate that constructs the lint subcommand tree with children check, fmt, ci, and debug attached to the clap Cli enum
  exit_code_fn: the exported function in the cli crate that maps the outcome of dispatching the parsed Cli to a process exit code
  thin_wiring:
    | the property that {entrypoint} performs no parsing of arguments beyond delegating to clap, no filesystem walking, no linting, and no formatting; its only responsibilities are
    | to call Cli::parse on {clap_root}, dispatch through the cli crate's run function, and translate the returned code into a process exit via std::process::exit

Boundary
  in:
    | the responsibilities and non-responsibilities of the cmd/mast main function, the clap Cli root parser, the delegation to the cli crate for behavior, and the exit code
    | plumbing
  out: the internal shape of the lint subcommands, the fmt and check and ci behavior, the debug subcommand, and any release versioning or build metadata flags

Invariant I1.thin_wiring [active]
  the {entrypoint} contains no business logic beyond {thin_wiring}

Invariant I2.minimal_deps [active]
  the cmd/mast crate depends only on the Rust standard library, the clap crate, and the mast_cli crate of this workspace

Rule R1 [active $main_fn]
  Given the mast binary is invoked by a user on the command line
  Then the {entrypoint} calls Cli::parse on {clap_root} to obtain the parsed Cli value and dispatches it to the cli crate's run function
    derive_parser: {clap_root} is a clap-derived Parser type whose #[command] attribute sets name to mast and a one-line description
    no_runtime_usage_print: clap does not print usage on a runtime error returned from a subcommand handler; runtime failures surface as exit codes
    version_flag: {clap_root} wires --version through clap's #[command(version)] attribute reading the crate version from Cargo.toml

Rule R2 [active $main_fn]
  Given the cli crate's run function returns an i32 exit code after dispatching the parsed Cli
  Then {entrypoint} passes that value to std::process::exit
    zero_success: a successful run returns exit code zero
    non_zero_error: any failure path returns a non-zero exit code as determined by {exit_code_fn}

Rule R3 [active $main_fn]
  Given future maintenance adds or removes a subcommand on the lint command tree
  Then the change is made inside {new_lint_command_fn} and not inside {entrypoint}
    single_source_of_truth: {new_lint_command_fn} is the single authority for the lint subcommand tree shape
