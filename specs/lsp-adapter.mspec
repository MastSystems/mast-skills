spec: lsp-adapter
title: LSP adapter wire-protocol contract: lifecycle, document sync, diagnostics projection, and code-action handler shape
status: active
version: 1

References
  $result_type @file=lint/src/lib.rs#Result
  $range_type @file=lang/ast/src/lib.rs#Range
  $pos_type @file=lang/ast/src/lib.rs#Pos
  $fix_type @file=lint/src/lib.rs#Fix
  $check_entry @file=lint/src/lib.rs#check
  $diagnostic_text @file=lint/src/lib.rs#DiagnosticText
  $lsp_run @file=lsp/src/lib.rs#run
  $lsp_capabilities @file=lsp/src/capabilities.rs#server_capabilities
  $lsp_lifecycle @file=lsp/src/lifecycle.rs#initialize
  $lsp_sync @file=lsp/src/sync.rs#dispatch_notification
  $lsp_diagnostics @file=lsp/src/diagnostics.rs#publish_for_all_open
  $lsp_code_action @file=lsp/src/code_action.rs#handle
  $lsp_cli @file=cmd/mast-server/src/cli.rs#LspArgs

Depends on
  cli-api-contract >= 2
  diagnostic-surface >= 2
  lang-ast >= 2
  lang-march >= 1
  lint-check >= 1

Define
  result_waist:
    | the widened lint Result record per diagnostic-surface R1 ; carries severity , code , message , pos , file , spec_id , hint , example , span (as a Range) , related (Vec of
    | Range) , and an optional fix ; the adapter consumes this value verbatim and adds no parallel finding shape
  lsp_adapter_crate:
    | the future workspace crate (working name `lsp/`) implementing the LSP server entrypoint ; thin shim per diagnostic-surface R4 size_budget (target 300 lines , hard cap 500
    | lines excluding tests) ; depends inward on `lint` and `lang/parser` but never outward on `cli` or `cmd` per build-topology
  lsp_server_crate:
    | the external `lsp-server` crate (rust-analyzer's synchronous JSON-RPC transport) ; chosen per diagnostic-surface R4 lsp_server_shape because the existing lint check API is
    | synchronous ; the alternative async tower-lsp shape is excluded because it forces tokio into the dep tree and grows the LOC budget
  lsp_types_crate:
    | the external `lsp-types` crate ; defines the wire shapes (`InitializeParams` , `Diagnostic` , `Range` , `Position` , `CodeAction` , `WorkspaceEdit`) the adapter mechanically
    | projects {result_waist} into
  server_capabilities:
    | the value the adapter advertises in `InitializeResult.capabilities` ; in v1 the closed set is `text_document_sync` (Full , open/close , no include_text on save) ,
    | `code_action_provider` (true) , and `position_encoding` (UTF-8) ; every other capability field stays at its `Default::default()` value (absent or false) so any addition is a
    | deliberate amendment
  text_document_sync_mode:
    | the document-sync strategy declared in {server_capabilities} ; v1 uses `TextDocumentSyncKind::FULL` so every `didChange` carries the full buffer ; incremental sync requires
    | per-line diff bookkeeping the adapter does not own and is out of scope for v1
  position_encoding:
    | the LSP position encoding the adapter advertises in `ServerCapabilities.position_encoding` ; v1 advertises exactly `PositionEncodingKind::UTF8` (LSP 3.17 or later) ; UTF-8 is
    | the unambiguous choice because {ascii_only_content} makes byte offsets , Unicode code points , and UTF-16 code units one-to-one -- no per-line column reindexing is required
  ascii_only_content:
    | the corpus-wide convention ratified by diagnostic-surface Boundary `out` that `.mspec` , `.march` , and `.mtypes` files contain only the byte range 0x09 (tab) , 0x0A (LF) ,
    | 0x0D (CR) , and 0x20 through 0x7E (printable ASCII) ; the adapter's buffer-boundary filter enforces this restriction so the {position_encoding} math holds without
    | unit-conversion ambiguity
  ascii_filter:
    | the adapter's preprocessing step that scans each buffer received via `textDocument/didOpen` or `textDocument/didChange` for bytes outside {ascii_only_content} ; on the first
    | out-of-range byte the adapter publishes a single Severity::Error diagnostic whose range covers that byte's position , attributes `code` to the wire string
    | `lsp/non-ascii-content` , and skips the lint pass for that buffer until subsequent `didChange` events restore the buffer to ASCII-only
  open_documents:
    | the in-memory map from `Url` to the most recent buffer content ; populated on `textDocument/didOpen` , updated on `textDocument/didChange` (with `contentChanges[0].text` per
    | Full sync) , and removed on `textDocument/didClose`
  workspace_root:
    | the filesystem path the adapter passes to {lint_entry} ; resolved at `initialize` time from `WorkspaceFolders[0]` when present or from `rootUri` / `rootPath` as the fallback
    | chain ; v1 supports exactly one workspace root
  lint_entry:
    | the synchronous `mast_lint::check(root , paths)` library function ; the adapter calls it after staging the buffer content from {open_documents} so the lint pass observes the
    | editor's unsaved bytes rather than disk bytes ; the exact staging mechanism (in-memory override map vs. write-then-restore) is an open marker on R2
  publish_strategy:
    | the trigger set for `textDocument/publishDiagnostics` ; v1 publishes on every `didOpen` , `didChange` , and `didSave` for the document the event names ; the adapter does NOT
    | publish on a timer , on arbitrary `workspace/*` notifications , or for documents outside {open_documents}
  diagnostic_projection:
    | the mechanical projection of a {result_waist} value into an `lsp_types::Diagnostic` ; per diagnostic-surface R4 projection_only the projection has no validation logic of its
    | own and follows the fixed field map enumerated by R3
  code_action_resolution:
    | the adapter's response to `textDocument/codeAction` ; for each finding intersecting the requested range whose `Result.fix` is populated , the adapter returns a `CodeAction`
    | with `kind` set to QuickFix , a `diagnostics` array containing the projected diagnostic , and an `edit` `WorkspaceEdit` built from the typed `Fix` value
  uri_scheme:
    | the URI schemes the adapter accepts in `textDocument/*` requests ; v1 accepts exactly `file://` ; `untitled:` , `vscode-notebook-cell:` , `git:` , `http://` , `https://` and
    | any other scheme are rejected by publishing an empty diagnostics array and logging once per URI
  panic_isolation:
    | the contract that a panic inside parse , lint , or projection MUST be caught at the handler boundary and surfaced as an LSP `window/showMessage` of severity Error with a
    | static one-line summary ; the JSON-RPC connection MUST stay open so the editor does not need to restart the server
  entrypoint:
    | the CLI verb that launches the LSP server ; the current cli-api-contract closed verb set does NOT contain an `lsp` verb ; this spec proposes adding `mast lsp` as a new
    | top-level verb in lockstep with a cli-api-contract R1 amendment ; the verb addition is a graduation prerequisite

Boundary
  in:
    | the LSP server lifecycle contract (initialize handshake , advertised capabilities including {position_encoding} , shutdown / exit) ; the document-sync strategy in v1 (Full
    | sync only) ; the {ascii_filter} preprocessing step ; the in-memory {open_documents} model and {publish_strategy} trigger set ; the mechanical {diagnostic_projection} field
    | map ; the {code_action_resolution} handler shape for findings whose fix is populated ; the {uri_scheme} allowlist ; the {panic_isolation} contract ; the proposed {entrypoint}
    | surface ; the synchronous transport choice via {lsp_server_crate} ; the size_budget reaffirmation
  out:
    | the auto-fixer's on-disk apply semantics , which belong to diagnostic-surface R8 and the future fixer spec ; per-validator diagnostic text and severity , which belong to
    | lint-per-file and lint-linker-verify (the adapter only projects) ; the `lsp-types` wire shapes themselves , which are an external dependency ; the editor-side UX (which
    | diagnostics are folded , which are inline) ; multi-workspace-folder support , which v1 defers ; incremental document-sync , which v1 defers ; non-ASCII content support
    | including Unicode , emoji , and multi-byte scripts , which is out of scope for v1 and is enforced by {ascii_filter} ; the file-path-to-spec-id mapping , which belongs to
    | index-discovery ; the spec-graduation rule lifecycle , which belongs to spec-graduate

Invariant I1.single_diagnostic_waist [active]
  | the adapter consumes {result_waist} verbatim per diagnostic-surface invariant.single_diagnostic_waist ; the adapter MUST NOT build a finding shape from the AST directly , MUST
  | NOT re-run validators , and MUST NOT wrap {result_waist} in a renamed type that drops fields

Invariant I2.synchronous_transport [active]
  | the adapter uses {lsp_server_crate} synchronous JSON-RPC ; tokio MUST NOT appear in the adapter's transitive dependency closure ; `async fn` and `spawn_blocking` MUST NOT
  | appear in the adapter's source

Invariant I3.size_budget_preserved [active]
  | the {lsp_adapter_crate} respects diagnostic-surface R4 size_budget (target 300 lines , hard cap 500 lines excluding tests) ; growth beyond the cap is a signal that logic
  | belonging in `lint` or `lang` has migrated upward and MUST be moved back

Invariant I4.no_writes_on_didchange [active]
  | a `textDocument/didChange` notification MUST NOT cause the adapter to write any file ; the document state lives only in {open_documents} until the editor saves and the explicit
  | fix subcommand (diagnostic-surface R8) is invoked

Invariant I5.no_mutation_capability_advertised [active]
  | the adapter's {server_capabilities} value MUST NOT advertise any capability that would let the editor mutate the workspace without an explicit user action ; specifically
  | `executeCommandProvider` for a non-fix command and `willSaveWaitUntil` are excluded from v1

Invariant I6.ascii_only_content [active]
  | per {ascii_only_content} the adapter enforces a byte-set restriction at the buffer boundary via {ascii_filter} ; a buffer containing any byte outside the byte range 0x09 (tab)
  | , 0x0A (LF) , 0x0D (CR) , and 0x20 through 0x7E (printable ASCII) MUST be rejected with a single Severity::Error diagnostic and MUST NOT be passed to {lint_entry} ; this
  | invariant is what makes the {position_encoding} projection one-to-one across UTF-8 bytes , code points , and UTF-16 code units

Rule R1 [active $lsp_capabilities $lsp_lifecycle]
  Cites diagnostic-surface.R4
  Given the adapter is implemented as the {lsp_adapter_crate} per diagnostic-surface R4
  When the editor opens a JSON-RPC connection on stdio and sends `initialize`
  Then the adapter MUST respond with `InitializeResult` whose `capabilities` field equals {server_capabilities} and whose `serverInfo.name` equals the literal "mast-lsp"
    MUST capabilities_field_set:
      | the `ServerCapabilities.text_document_sync` field carries a `TextDocumentSyncCapability::Options` variant whose `open_close` is populated to `true` , `change` is populated
      | to `TextDocumentSyncKind::FULL` , and `save` is populated to a `SaveOptions` value whose `include_text` is populated to `false` ; `code_action_provider` is populated to
      | `CodeActionProviderCapability::Simple(true)` ; `position_encoding` is populated to `PositionEncodingKind::UTF8` ; every other field on `ServerCapabilities` stays at its
      | `Default::default()` value (absent or false)
    MUST initialized_handshake:
      | the adapter accepts `initialized` (notification , no response) and only then begins processing `textDocument/*` requests ; a `textDocument/*` request received before
      | `initialized` MUST return `ServerNotInitialized` (-32002)
    MUST shutdown_then_exit:
      | on `shutdown` the adapter returns null and refuses subsequent non-`exit` requests with `InvalidRequest` (-32600) ; on `exit` after `shutdown` the process exits 0 ; on
      | `exit` without a prior `shutdown` the process exits 1
    MUST single_workspace_root:
      | per {workspace_root} an `initialize` carrying more than one `workspaceFolders` entry MUST log once on `window/logMessage` at severity Warning and proceed using the first
      | folder ; rejection is not used because editors routinely send multi-folder configurations even for single-root projects
    success.initialize_capabilities_byte_pinned:
      | a snapshot test in the {lsp_adapter_crate} tests directory serializes the advertised `InitializeResult.capabilities` to JSON and compares it byte-for-byte against a
      | checked-in golden ; the golden is updated only when a capability is added or removed in lockstep with an amendment to this rule

Rule R2 [active $lsp_sync $lsp_diagnostics]
  Cites diagnostic-surface.R4
  Given the adapter has transitioned to the post-`initialized` state per R1
  When the editor sends `textDocument/didOpen` , `textDocument/didChange` , `textDocument/didSave` , or `textDocument/didClose`
  Then
    | the adapter MUST update {open_documents} per the LSP Full-sync contract , run {ascii_filter} on the new buffer content , and trigger {publish_strategy} when the event mutates
    | a buffer
    MUST text_document_sync_full:
      | {text_document_sync_mode} is `Full` ; incremental sync is out of scope for v1 ; `didChange.contentChanges[0].text` is the new full buffer , not a delta
    MUST didopen_publish:
      | on `didOpen` the adapter inserts the document into {open_documents} , runs {ascii_filter} on the buffer , and publishes diagnostics for that URI before returning from the
      | notification handler
    MUST didchange_publish:
      | on `didChange` the adapter replaces the entry in {open_documents} , runs {ascii_filter} , and publishes diagnostics for that URI before returning ; per
      | `invariant.no_writes_on_didchange` no file write occurs
    MUST didsave_publish:
      | on `didSave` the adapter re-publishes diagnostics for that URI ; the adapter does NOT request `include_text` from the editor because the saved bytes equal the most recent
      | {open_documents} content
    MUST didclose_clear: on `didClose` the adapter removes the URI from {open_documents} and publishes an empty `diagnostics` array for that URI so the editor clears stale markers
    MUST lint_entry_in_memory_override:
      | per {lint_entry} the adapter passes an in-memory override map (path-to-bytes pairs sourced from {open_documents}) to `mast_lint::check` ; the lint pass reads disk for every
      | other file but consults the override map first for paths in the open set ; the alternative write-then-restore-a-temp-file shape is excluded because it would race with
      | editor save events and violate `invariant.no_writes_on_didchange` ; the override map MUST be threaded through `check` as an additional parameter rather than as a
      | thread-local because the lint pass already exposes a structured entry point and a thread-local would couple the lint crate to the adapter
    success.didchange_publishes_clean:
      | a fixture test that opens a `.mspec` buffer with a missing `lang` header and applies a `didChange` adding the lang header observes a subsequent
      | `textDocument/publishDiagnostics` whose `diagnostics` array is empty for that URI

Rule R3 [active $lsp_diagnostics]
  Cites diagnostic-surface.R1, diagnostic-surface.R4
  Given a {result_waist} value is produced by {lint_entry} over the buffer content in {open_documents} for a URI
  When the adapter publishes diagnostics for that URI
  Then the adapter MUST project each Result into an `lsp_types::Diagnostic` according to a closed field map and MUST NOT invent fields or drop fields beyond what the map allows
    MUST projection_table:
      | Result.severity -> Diagnostic.severity (Error -> Error , Warning -> Warning , Info -> Information) Result.span -> Diagnostic.range (lang-ast Range is exclusive-end ;
      | lsp_types Range is exclusive-end ; the projection is mechanical) Result.code -> Diagnostic.code (wire string from FindingCode::as_str()) Result.message ->
      | Diagnostic.message (line 1) Result.hint -> Diagnostic.message (appended after the literal prefix `\n\nhint: ` when populated) Result.example -> Diagnostic.message (appended
      | after the literal prefix `\n\nexample:\n` when populated) Result.related -> Diagnostic.relatedInformation (one DiagnosticRelatedInformation per Range with an empty
      | `message` string) Result.spec_id -> Diagnostic.source (`mast/<spec-id>` when non-empty , `mast` otherwise) Result.fix -> handled by the code_action handler , NOT embedded
      | in Diagnostic
    MUST byte_indexed_position:
      | per {position_encoding} the adapter advertises UTF-8 ; per `invariant.ascii_only_content` every accepted buffer contains only the byte range 0x09 (tab) , 0x0A (LF) , 0x0D
      | (CR) , and 0x20 through 0x7E (printable ASCII) ; under this restriction one UTF-8 byte equals one Unicode code point equals one UTF-16 code unit equals one LSP `character`
      | count , so the projection `Position { line: pos.line - 1 , character: pos.col - 1 }` is unambiguous ; lint `Pos` is one-indexed (line and col both start at 1) and LSP
      | `Position` is zero-indexed , so the subtraction never underflows because lint Pos values are positive by construction
    MUST empty_span_fallback:
      | when `Result.span` is absent , the projection MUST construct a zero-extent Range at `Result.pos` so every published Diagnostic carries a Range (LSP requires it)
    MUST severity_passthrough:
      | each `Result.severity` maps to the corresponding LSP severity (Error -> Error , Warning -> Warning , Info -> Information) ; the field map MUST NOT be widened to rewrite
      | severity based on any other field ; LSP has four severity levels (Error , Warning , Information , Hint) and lint has three (Error , Warning , Info) , so no drop is required
      | for the v1 wire mapping
    MUST no_extension_fields:
      | the adapter MUST NOT add `data` , `tags` , or `codeDescription` fields to the published Diagnostic in v1 ; adding any of them is an amendment to this spec
    success.projection_is_mechanical:
      | a unit test passing a hand-built `Result` with every field populated produces an `lsp_types::Diagnostic` whose JSON serialization matches a checked-in golden byte-for-byte

Rule R4 [active $lsp_code_action]
  Cites diagnostic-surface.R8
  Given a published Diagnostic on a URI was produced from a Result whose `Result.fix` is populated
  When the editor sends `textDocument/codeAction` with a `range` intersecting the diagnostic's range
  Then the adapter MUST return a `CodeAction` per {code_action_resolution} ; for findings whose `Result.fix` is absent the adapter MUST NOT return a CodeAction for that diagnostic
    MUST code_action_shape:
      | the returned `CodeAction.title` is the wire string `"<code>: apply fix"` where `<code>` is `finding.code.as_str()` ; `CodeAction.kind` is `CodeActionKind::QUICKFIX` ;
      | `CodeAction.diagnostics` contains exactly the one projected diagnostic ; `CodeAction.edit` is a `WorkspaceEdit` whose `changes` map carries the request URI bound to a
      | single-element `Vec<TextEdit>` with `range` equal to `Fix.range` (projected to LSP zero-indexed `Position`) and `new_text` equal to `Fix.replacement` ;
      | `CodeAction.is_preferred` is populated to `true` exactly when the returned list contains a single CodeAction and is otherwise absent
    MUST shared_apply_path:
      | per diagnostic-surface R8 `shared_apply` the adapter MUST NOT carry its own buffer-edit logic ; the `TextEdit.range` and `new_text` come from the typed Fix verbatim and the
      | editor applies the edit ; when the editor sends `applyEdit` back to the workspace , the resulting file write is the editor's responsibility (the adapter does not write
      | through the spec-access whole_file_write_path here ; that path is reserved for the CLI fixer subcommand)
    MUST no_resolve_phase:
      | the v1 adapter does NOT implement `codeAction/resolve` ; the returned `CodeAction` carries the edit eagerly ; this keeps the adapter under the size_budget and aligns with
      | the synchronous transport
    MUST one_action_per_finding:
      | for a given diagnostic the returned list contains at most one CodeAction ; v1 does not generate alternative fixes or multi-step fix combinations ; that is deferred to a
      | future fixer spec
    success.fix_absent_no_action:
      | a Result whose `fix` is absent produces zero CodeActions when the editor's `textDocument/codeAction` range intersects the diagnostic's range ; the array sent back is empty
      | , not absent at the field level

Rule R5 [active $lsp_sync]
  Given the adapter receives a `textDocument/*` request whose `textDocument.uri` carries a non-`file://` scheme
  When the URI scheme is not in {uri_scheme}
  Then the adapter MUST publish an empty `diagnostics` array for that URI and log once per URI on `window/logMessage` at severity Info
    MUST scheme_allowlist:
      | v1 {uri_scheme} is exactly `file://` ; `untitled:` , `vscode-notebook-cell:` , `git:` , `http://` , `https://` , and any other scheme are out of scope for the adapter
    MUST log_dedup:
      | the `window/logMessage` log fires exactly once per offending URI per server lifetime ; the dedup key is the full URI string ; the seen-URI set is cleared on `shutdown`
    MUST no_diagnostic_silence:
      | even when the scheme is rejected , the adapter publishes an explicit empty `diagnostics` array so any stale markers from a previous server invocation are cleared
    success.untitled_scheme_handled:
      | a `textDocument/didOpen` carrying `untitled:Untitled-1` produces no parse error , publishes an empty diagnostics array for that URI , and emits exactly one
      | `window/logMessage` at severity Info naming the URI

Rule R6 [active $lsp_lifecycle]
  Cites diagnostic-surface.R4
  Given a panic occurs inside the adapter while handling a request (parse , lint , projection , or code-action assembly)
  When the panic unwinds to the handler boundary
  Then
    | the adapter MUST catch the panic , log a single line on `window/showMessage` at severity Error , and keep the JSON-RPC connection open so the editor does not need to restart
    | the server
    MUST catch_unwind: every handler entry uses `std::panic::catch_unwind` at the dispatch boundary so the panic does not propagate into the {lsp_server_crate} main loop
    MUST showmessage_shape:
      | the `window/showMessage` payload is `MessageType::ERROR` and the body matches the literal template mast-lsp: internal error handling <method>; see CLI logs. Server is still
      | running. with `<method>` substituted by the LSP method name (e.g. `textDocument/didChange`) ; the message MUST NOT include the panic payload or stack-trace fragments
      | because those may leak file paths or buffer content
    MUST connection_stays_open:
      | after surfacing the message the adapter returns a normal response (or no response for notifications) and the {lsp_server_crate} main loop continues to receive subsequent
      | requests ; the adapter does NOT call `shutdown` or `exit` in response to a caught panic
    MUST no_panic_in_initialize:
      | a panic during the `initialize` handler is the exception -- the adapter cannot meaningfully continue without an `Initialized` state ; in that case the adapter returns
      | `InternalError` (-32603) and the process exits with code 3 per cli-api-contract R7 `internal_path` after the response is flushed
    success.panic_recovery:
      | a fixture test that injects a synthetic panic inside the parse step of a `didChange` handler observes one `window/showMessage` at Error severity and a subsequent
      | `didChange` on the same document is handled normally

Rule R7 [active $lsp_run $lsp_cli]
  Cites cli-api-contract.R26
  Given the adapter ships as the `lsp` subcommand of the `mast-server` binary
  When a user invokes the adapter from the command line
  Then the launch surface adds `mast-server lsp` to the cli-api-contract R26 closed mast-server verb set, in lockstep with this spec graduating from `new` to `active`
    MUST verb_set_amendment:
      | per cli-api-contract R26 the closed mast-server verb set {serve, lsp} is normative ; adding or moving `lsp` requires an explicit amendment to cli-api-contract R26 ; the
      | adapter MUST NOT be invoked through an undocumented or hidden verb
    MUST dedicated_server_binary:
      | per ADR-009-A1 the `mast-server lsp` form is hosted by the dedicated cmd/mast-server binary -- not the pure in-process mast client -- so the heavy lsp-server + lsp-types
      | transport stack links only into mast-server ; cmd/mast-server/src/main.rs wires the runtime
    MUST stdio_transport: the adapter uses stdio for the JSON-RPC transport per {lsp_server_crate}'s default ; TCP , WebSocket , and pipes are out of scope for v1
    MUST help_visibility:
      | `mast-server --help` MUST list `lsp` in the verb set per cli-api-contract R26 , and `mast-server lsp --help` MUST describe the stdio-only contract and the
      | single-workspace-root constraint
    MUST workspace_root_from_lsp:
      | per {workspace_root} the `mast-server lsp` invocation takes no positional argument and no `--root` flag ; the workspace root is resolved exclusively from the LSP
      | `initialize` handshake (`workspaceFolders[0]` , then `rootUri` , then `rootPath`) ; a `--root` flag is excluded because it duplicates `initialize.workspaceFolders` ,
      | introduces two sources of truth , and would force editors to either inject the flag or ignore the LSP-standard handshake
    MUST window_logmessage_only:
      | the v1 adapter logs exclusively via `window/logMessage` ; logging to a file under `${XDG_STATE_HOME:-$HOME/.local/state}/mast/lsp.log` or any other on-disk location is out
      | of scope ; editors already capture LSP traffic in their LSP output channel so the file path would duplicate that surface ; a follow-up spec can revisit file logging if a
      | use case appears that the LSP output channel cannot serve

Rule R8 [pending]
  Given the adapter has transitioned to the post-initialized Running state per R1
  When the editor sends a request whose method is not advertised in {server_capabilities} -- any method other than `textDocument/codeAction`
  Then the adapter MUST respond with a JSON-RPC error carrying code -32601 (MethodNotFound) and MUST keep the connection open
    MUST method_not_found_code: the response error code is -32601 , surfaced as the `ERROR_CODE_METHOD_NOT_FOUND` constant in the lifecycle module dispatch arm
    MUST advertised_only:
      | in the Running state only `textDocument/codeAction` is dispatched ; every other method falls through to the MethodNotFound arm , consistent with the capability set
      | advertised in R1
    MUST connection_stays_open: returning MethodNotFound does not call `shutdown` or `exit` ; subsequent requests continue to be handled normally
    MUST message_shape: the error body is the literal `method not found: <method>` with the offending method name substituted
