spec: index-discovery
title: Spec discovery walker: .mspec/.march/.mtypes file finder with ignore and extension filtering
status: active
version: 3

uses { component:Discover, component:MastIgnore } from index

Targets
  $discover @file=index/src/lib.rs#discover
  $load_ignore @file=index/src/lib.rs#load_ignore_file
  $matches_ignore @file=index/src/lib.rs#matches_ignore

Depends on
  sig >= 1

Define
  discover_fn: the exported function discover that takes a root directory path, walks it recursively, and returns a sorted slice of paths plus an error value
  is_spec_file_fn:
    | the exported predicate IsSpecFile from the index package that returns true when a file path has a basename suffix in {recognized_extensions} ; recognition is by extension
    | alone -- Wave 7.0 retired the first-line `lang:` signature check (PR6c made `lang:` optional) so the predicate performs no file open and reads no first line
  walk_root: the directory path passed into {discover_fn} that serves as the base for the recursive traversal
  mspec_extension: the file suffix .mspec on a file surfaced by {discover_fn} ; selects the L7 .mspec language path through {layer_dispatch}
  march_extension: the file suffix .march on a file surfaced by {discover_fn} ; selects the L6 .march language path through {layer_dispatch} per lang-march R1
  mtypes_extension: the file suffix .mtypes on a file surfaced by {discover_fn} ; selects the L6 .mtypes companion file path through {layer_dispatch} per lang-march R3
  recognized_extensions:
    | the closed three-set {.mspec , .march , .mtypes} ; {discover_fn} accepts a file iff its basename suffix is one of these ; iteration order is .mspec then .march then .mtypes
    | for byte-deterministic discover output
  layer_dispatch:
    | the per-extension routing decision made downstream of {discover_fn} ; .mspec routes to the mast lexer and parser , .march routes to the march lexer and parser , .mtypes
    | routes to the march-types schema parser ; the dispatch lives downstream of {discover_fn} per lang-march R3 resolver_phase
  hidden_dir: a directory whose base name begins with a period, other than the walk root itself, which is pruned from the walk
  testdata_dir: a directory whose base name is testdata, which is pruned from the walk regardless of depth
  mastignore_file: a file named .mastignore placed in the walk root that lists one ignore pattern per line, with blank lines and lines beginning with # treated as comments
  ignore_pattern:
    | one non-empty, non-comment line from the {mastignore_file}; a pattern ending in a forward slash matches a directory and all its contents, and any other pattern is matched
    | against a path relative to the walk root using path.Match glob semantics
  alpha_sort: the ordering applied to the returned paths slice, sorted as byte-wise ascending strings before return
  io_error: any error returned by the directory walk or by the underlying filesystem that is bubbled up to the caller as an `Err(DiscoverError)` from {discover_fn}
  extension_filter:
    | the step in {discover_fn} that accepts a candidate path iff its basename suffix is in {recognized_extensions} via {is_spec_file_fn} and silently skips every other candidate
  load_ignore: the unexported helper load_ignore_file that reads the {mastignore_file} once at the walk root and returns its parsed list of ignore patterns
  matches_ignore:
    | the unexported helper matches_ignore that takes a path relative to the walk root and the loaded pattern list and returns true when the path is pruned by any pattern

Boundary
  in:
    | the recursive walk contract, the closed {recognized_extensions} extension filter, the per-extension {layer_dispatch} routing decision, hidden-directory and testdata pruning,
    | the .mastignore format and matching rules, alphabetical output ordering, extension-based recognition behavior, and IO-error bubble-up
  out:
    | the internal shape of the extension recognition predicate which is specified by sig, the parser and linter that consume the paths, and the specific glob dialect for
    | cross-platform matching

Compliance mast-governance
  certified: yes

Invariant I1.recognized_suffix_only [active]
  every path returned by {discover_fn} has a basename suffix in {recognized_extensions}

Invariant I2.alpha_sorted_output [active]
  the returned path slice obeys {alpha_sort} ordering

Rule R1 [active $discover]
  Given a caller invokes {discover_fn} with a {walk_root}
  Then the function walks the directory tree rooted at {walk_root} recursively and returns a slice of candidate paths along with an {io_error} value
    recursive: subdirectories are descended except where pruning applies
    two_return_values: the function returns a `Result<Vec<String>, DiscoverError>` -- a slice of paths on success or a typed error

Rule R2 [active $discover]
  Given the walker encounters a {hidden_dir} during traversal
  Then the walker prunes that subtree and does not descend into it
    root_exception: the walk root itself is not pruned even when its base name begins with a period

Rule R3 [active $discover]
  Given the walker encounters a {testdata_dir}
  Then the walker prunes that subtree and does not descend into it regardless of the directory depth
    unconditional: the pruning applies whether or not a .mastignore file is present

Rule R4 [active $discover]
  Given the walker encounters any file during traversal
  Then it is included in the returned slice only when its basename suffix is in {recognized_extensions} per the {extension_filter}
    extension_check: files whose suffix is not in {recognized_extensions} are skipped silently
    no_signature:
      | recognition is by extension alone ; a recognized-extension file is included regardless of whether it carries a `lang:` first-line header , so migrated mast/3 specs (which
      | omit `lang:`) stay discoverable
    layer_dispatch_attribution: the per-extension language dispatch is made downstream of {discover_fn} by {layer_dispatch} ; this rule constrains only the discover contract

Rule R5 [active $load_ignore]
  Given the walk root contains a {mastignore_file}
  Then {discover_fn} loads the file once via {load_ignore} and applies each non-empty non-comment line as one {ignore_pattern}
    comments: lines whose first non-whitespace character is # are ignored
    blank_lines: lines that are empty or whitespace-only after trimming are ignored
    file_absent: an absent .mastignore file causes zero patterns to be applied and is not an error

Rule R6 [active $matches_ignore]
  Given the walker evaluates a directory or file path against the loaded patterns
  Then
    | {matches_ignore} treats a pattern ending in / as a directory pattern that prunes the subtree matching that name, and treats every other pattern as a glob evaluated against
    | the path relative to the walk root
    directory_pattern: a pattern foo/ prunes any directory whose relative path is foo or begins with foo followed by a path separator
    file_pattern: a pattern without a trailing slash is matched with path.Match against the relative path
    invalid_pattern: a pattern that path.Match reports as invalid does not match any path and is silently ignored

Rule R7 [active $discover]
  Given the walk completes without a filesystem error
  Then {discover_fn} returns the paths sorted according to {alpha_sort} and an `Ok` value
    deterministic: repeated calls on the same tree return the same slice order

Rule R8 [active $discover]
  Given the filesystem returns an error during the walk or during a subdirectory read
  Then {discover_fn} stops the walk and returns the {io_error} to the caller as an `Err(DiscoverError)`
    MUST propagation:
      | a returned `Err` carries no path payload ; callers that need partial results MUST use `discover_entries` which surfaces a typed `Issue` variant per path rather than
      | aborting the walk
    MUST no_wrapping: the underlying `std::io::Error` is preserved as the `source` of the `DiscoverError` variant ; its message is not rewritten by the discover layer

Rule R9 [active $discover]
  Given a caller reads the {discover_fn} signature
  Then the function returns a plain slice of paths and an error value
    MUST current_signature:
      | `discover` in `index/src/lib.rs` returns `Result<Vec<String>, DiscoverError>` with no `DiscoverResult` wrapper and no `Warnings` companion ; the Rust idiom is to use
      | `Result<T, E>` rather than the Go-style `(T, error)` tuple but the contract is otherwise identical
    MUST no_warning_surface: files skipped by the {extension_filter} are skipped silently and no diagnostic is surfaced to the caller
    MUST partial_results_on_error:
      | when an IO error aborts the walk , the `DiscoverError` is returned and any paths collected up to the failure point are NOT returned to the caller (the `Err` arm carries no
      | payload) -- this differs from the legacy Go `(partial_paths, error)` shape and is the deliberate Rust port behavior

Rule R10 [retired]
  Given the cites spec introduces a per-file lint error for References entries whose @file= value ends with the `.mspec` extension
  Then index-discovery MUST NOT declare any `@file=*.mspec` entry in its References or Targets blocks
    MUST no_mspec_refs:
      | no entry in the References or Targets blocks of this spec carries an `@file=` value ending in `.mspec` ; spec-to-spec relationships are declared via `Depends on` or `Cites`
      | , never via direct file references
    MUST migration_complete:
      | the former `$sig_spec @file=specs/spec-file-signature.mspec` References entry that existed prior to the cites spec adoption has been removed ; this rule confirms the
      | cleanup and prevents re-introduction
    MUST depends_on_sig: the `Depends on sig >= 1` entry is the correct mechanism for expressing the dependency on the spec file recognition contract
