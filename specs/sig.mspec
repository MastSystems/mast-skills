spec: sig
title: Spec file recognition: extension-based identification of .mspec/.march/.mtypes
status: active
version: 3

uses { component:Signature } from index

Targets
  $is_spec_file @file=index/src/lib.rs#is_spec_file

Depends on
  grammar-contract >= 1

Define
  recognized_extensions:
    | the closed three-set of file suffixes {`.mspec` , `.march` , `.mtypes`} that {is_spec_file} accepts ; recognition is by basename extension alone -- Wave 7.0 retired the
    | per-extension first-line `lang:` signature check because PR6c made the `lang:` header optional and a migrated lang-less spec MUST stay discoverable
  is_spec_file:
    | a function `is_spec_file(path: &str) -> bool` that returns true when the file's basename extension is in {recognized_extensions} and false otherwise ; it performs NO file
    | open and reads NO first line -- the kind is carried by the extension and any `lang:`/`kind:` validation is the linter's job , not discovery's
  extension_dispatch:
    | the per-extension routing decision -- a `.mspec` selects the L7 mast parser , a `.march` the L6 march parser , and a `.mtypes` the L5 march-types schema parser per
    | `lang-march` R3 ; the dispatch lives downstream of recognition

Boundary
  in: the per-extension recognition predicate used during spec file discovery and shared across the lint and cli packages
  in: the closed three-set of {recognized_extensions} and the extension-based recognition contract
  out:
    | changes to the grammar , changes to the parser or lexer , breaking existing valid specs , the surrounding discovery walk and skip policy (owned by index-discovery) , and the
    | linker function or SpecGraph shape (owned by lint-linker-phases and lint-linker-graph)

Compliance mast-governance
  certified: yes

Invariant I1.extension_only [active]
  {is_spec_file} recognizes a candidate by basename extension alone ; it MUST NOT open the file or sniff a first-line `lang:` header

Invariant I2.recognized_set_pinned [active]
  a file whose basename extension is in {recognized_extensions} MUST be recognized by {is_spec_file} ; a file with any other extension MUST NOT

Invariant I3.shared_location [active]
  {is_spec_file} lives in the index package so that both the lint and cli packages can reach it indirectly through index.Discover without introducing a circular import edge

Rule R1 [active $is_spec_file]
  Given a file whose basename ends with one of the {recognized_extensions} (`.mspec` , `.march` , or `.mtypes`)
  Then {is_spec_file} MUST return true
    MUST extension_only: recognition is by basename extension alone ; no file is opened and no first line is read
    MUST no_signature: a recognized-extension file is accepted regardless of whether it carries a `lang:` header -- migrated mast/3 specs omit `lang:` and MUST stay discoverable
    success.recognized_suffix: the function returns true when the basename ends with `.mspec` , `.march` , or `.mtypes`

Rule R2 [active $is_spec_file]
  Given a file whose basename extension is not in {recognized_extensions}
  Then {is_spec_file} MUST return false
    MUST unrecognized_extension: an extension outside `{.mspec , .march , .mtypes}` returns false without any I/O attempt
    MUST no_open: the predicate never opens the file ; an unreadable but recognized-extension file is still recognized so downstream readers surface a visible IO error
    success.correct_rejection: `is_spec_file("notes.md")` and `is_spec_file("lib.rs")` both return `false` ; any extension outside `{.mspec , .march , .mtypes}` is rejected

Rule R3 [retired]
  Given index.Discover walks a directory for spec files
  Then discovery recognition has moved to extension-based filtering and the first-line `lang:` signature check was retired in Wave 7.0
    removed: the per-extension first-line `lang:` signature check is gone ; recognition is by extension alone per {is_spec_file}
    archival: this rule body is retained for history ; the live walk and sort order are owned by index-discovery

Rule R4 [retired]
  Given {is_spec_file} lives in the index package
  Then both the lint and cli packages use it indirectly via index.Discover without introducing circular dependencies
    location: index is already imported by both lint and cli, making it the natural shared location for the check
    shared_walker: lint.Link and any cli subcommand that needs spec discovery delegate to index.Discover rather than reimplementing the walk

Rule R5 [retired]
  Given lint.Link discovers spec files
  Then Link delegates to index.Discover and inherits its extension-based recognition
    dedup: lint does not reimplement filesystem walking or extension checking
    archival: this rule body is retained for history

Rule R6 [retired]
  Given Link has finished running
  Then the returned SpecGraph carries only Specs, Order, and Errors fields as currently declared in lint/linker.go
    no_warnings_field: SpecGraph has no Warnings field and no skip diagnostic is surfaced through the linker output
    future_extension: adding a Warnings channel in the future would be a new amendment of this spec, not an invariant of the current API
