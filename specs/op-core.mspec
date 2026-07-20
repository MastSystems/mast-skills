spec: op-core
title: Operation core: infrastructure vocabulary for the operation lifecycle, context propagation, entity model, and dispatch contract
status: pending
version: 5

uses { component:EntityCore } from internal

Targets
  $op_core_crate @file=internal/op-core/src/lib.rs

Depends on
  build-topology >= 9
  data-plane >= 3

Define
  op_core_crate:
    | a workspace-private leaf crate at internal/op-core/ named mast-internal-op-core that defines the infrastructure vocabulary for the entire operation lifecycle ; the crate has
    | zero internal workspace dependencies ; allowed external dependencies are std , thiserror , and tokio (rt feature only) following the same leaf pattern as entity-core and
    | graph-core ; it owns the Context envelope , the OpDispatcher trait , the typed operation vocabulary , the structured diagnostic types , and the entity model contracts that
    | manager and persist consume
  context:
    | the top-level envelope type carrying {caller} identity and {correlation} fields ; constructed once at the {boundary_layer} via {scope_fn} and accessible from any point in the
    | call stack via {current_fn} without appearing in function signatures ; this is the single carve-out from function purity per {context_purity_carveout}
  caller:
    | a sum type representing who submitted the operation ; variants are Cli (local OS user) , Http (authenticated web request) , Machine (CI pipeline or service account) , and
    | System (internal operations like hot-reload or scheduled sync) ; future variants carry identity details resolved by the {boundary_layer}
  correlation: the tracing and audit fields on {context} including a unique request_id for log correlation and an optional trace_id for distributed tracing integration
  boundary_layer:
    | the single layer in each transport stack responsible for constructing {context} and establishing it via {scope_fn} ; for CLI this is the dispatch function in cli/ ; for HTTP
    | this is the request handler in serve/ ; the boundary may perform async work (JWT validation , database queries) but once the context is scoped it is immutable
  scope_fn:
    | the function that establishes a {context} as the ambient context for the duration of a closure or future ; uses task-local storage for async paths and thread-local storage
    | for sync paths ; the primary entry point at the {boundary_layer}
  current_fn:
    | the function that returns a reference to the ambient {context} ; callable from anywhere without the context appearing in function signatures ; panics if called outside a
    | scope
  context_spawn:
    | the context-propagating spawn function that replaces bare tokio::spawn throughout the workspace ; captures the ambient {context} via {current_fn} and re-scopes it in the
    | spawned task automatically ; bare tokio::spawn is banned by archtest outside of internal/op-core
  context_spawn_blocking:
    | the context-propagating spawn_blocking function that replaces bare tokio::task::spawn_blocking ; captures the ambient {context} and sets it via thread-local storage in the
    | blocking thread so that {current_fn} works in both async and blocking contexts transparently
  dual_storage:
    | the implementation strategy where {current_fn} checks task-local storage first and thread-local storage second ; the caller never knows which storage mechanism is active ;
    | {scope_fn} sets task-local , {context_spawn} propagates via task-local , {context_spawn_blocking} propagates via thread-local ; a closure inside spawn_blocking is classified
    | as sync-path and uses thread-local ; if that closure enters a nested tokio runtime , scope_fn switches to task-local for the nested async context
  context_purity_carveout:
    | the explicit architectural exception that {context} propagation uses task-local and thread-local storage rather than explicit function parameters ; context is automatically
    | propagated across all spawn boundaries via {context_spawn} and {context_spawn_blocking} which replace bare tokio spawn functions ; bare tokio::spawn is banned by archtest ;
    | this eliminates the footgun of forgetting to propagate context at spawn boundaries
  op_dispatcher:
    | the trait with a single submit method accepting an {op_kind} and returning a future of Result of {op_result} or {op_error} ; the ambient {context} is captured automatically
    | by the implementation ; the trait is object-safe (Pin Box dyn Future) because callers hold Arc dyn OpDispatcher
  op_kind:
    | the closed sum of mutation operations ; v1 variants are Write (spec_id , content , origin_hint) and Delete (spec_id) ; patch and create operations are decomposed by the
    | caller into a Write with pre-prepared content per the {caller_prepares} discipline
  origin_hint:
    | an optional string tag on the Write variant that records the provenance of the content (full_replace , patch , scaffold) for audit trails without giving the dispatcher
    | structural knowledge of the operation
  caller_prepares:
    | the discipline that callers (CLI , GraphQL handler) decompose patch and create operations into a Write with fully-prepared content before submission ; the dispatcher and
    | op-core vocabulary carry no AST , patch , or scaffold types
  op_result: the success return type carrying non-blocking warnings as a Vec of {op_finding}
  op_error: the error enum with variants for validation failure (carrying a Vec of {op_finding}) , persistence failure (message string) , and shutdown (dispatcher closed)
  op_finding:
    | the structured diagnostic type carrying code (String) , message (String) , and severity ({severity_enum}) ; the message includes formatted span location when available ; the
    | translation from lint Finding to OpFinding happens at the manager boundary ; op-core carries no lint types
  severity_enum: the three-variant enum Error , Warning , Info owned by op-core ; enables severity-based filtering and exit codes without importing lint
  aggregate_root:
    | the architectural commitment that only aggregate root types implement the Entity trait from entity-core ; sub-entities (rules , defines , targets , boundary entries ,
    | invariants , components , edges) are plain structs owned by the aggregate root ; they carry a local_id for addressing but no EntityId and no ContentHash of their own
  sub_entity_identity:
    | the composite identity scheme for sub-entities ; a sub-entity is addressed as (entity_id , local_id) where entity_id comes from the aggregate root and local_id is a string
    | encoding the sub-entity addressing scheme (e.g. R3 for rules , define:token_stream for defines , boundary:in:0 for boundary entries)
  sub_entity_ref:
    | a struct carrying kind (sub_entity_ref: a struct carrying kind (&str) , local_id (SmolStr) , and content_hash (ContentHash)str) , local_id (String) , and content_hash ([u8;
    | 32]) ; the raw byte hash avoids importing ContentHash from entity-core and callers convert at the boundary ; returned by aggregate roots to enable structured diffing between
    | versions without deserializing full blobs
  patch_ref: a struct carrying local_id (SmolStr) and op ({patch_op}) ; attached to mutations as optional audit metadata recording which sub-entity operation produced the mutation
  patch_op: the three-variant enum Add , Remove , Update representing the sub-entity operation kind for audit trails
  channel_dispatcher:
    | the tokio mpsc channel-backed implementation of {op_dispatcher} that lives in manager/ ; submit captures the ambient {context} and sends it alongside the operation ; the
    | single consumer loop re-establishes context via {scope_fn} before calling the manager pipeline
  direct_dispatcher: the synchronous implementation of {op_dispatcher} that lives in manager/ ; executes the manager pipeline inline ; the ambient {context} flows through naturally
  consumer_liveness:
    | the protocol for monitoring the {channel_dispatcher} consumer ; Mutex poison from a consumer panic is fatal and not respawnable ; non-Mutex failures (channel disconnect ,
    | I/O) use a 3-per-minute budget with exponential backoff (1s base) ; budget exhaustion surfaces a fatal diagnostic

Boundary
  in:
    | the {op_core_crate} at internal/op-core/ ; the {context} envelope with task-local propagation ({scope_fn} , {current_fn}) and the {context_purity_carveout} ; the {caller} and
    | {correlation} types ; the {op_dispatcher} trait ; the {op_kind} , {op_result} , {op_error} , {op_finding} , {severity_enum} vocabulary ; the {aggregate_root} commitment and
    | {sub_entity_identity} scheme ; the {sub_entity_ref} and {patch_ref} types for diffing and audit ; the {caller_prepares} discipline ; the {consumer_liveness} protocol ; the
    | build-topology amendment
  out:
    | the OpDispatcher implementations ({channel_dispatcher} , {direct_dispatcher}) which live in manager/ ; the manager validation pipeline (org policies , evolution constraints ,
    | kind-dispatched validators , business rules) which is owned by manager-layer ; the MutationCodec trait and concrete codecs which are owned by manager-layer ; the persistence
    | layer (transact , CorpusHandle , CorpusStore) which is owned by persist-layer ; the write_kind_dispatch registry which is owned by manager-layer ; JWT validation and user
    | resolution which are future boundary-layer concerns ; the aggregate builder pattern which is an internal ergonomic in store/

Compliance mast-governance
  certified: yes

Invariant I1.zero_internal_deps [active]
  {op_core_crate} has zero internal workspace dependencies ; allowed external dependencies are std , thiserror , and tokio (rt feature only) ; enforced by archtest

Invariant I2.context_immutable_below_boundary [active]
  once {context} is established by {scope_fn} at the {boundary_layer} no downstream layer modifies it

Invariant I3.boundary_constructs_once [active]
  | each transport stack has exactly one {boundary_layer} that calls {scope_fn} ; the {channel_dispatcher} consumer re-scopes captured context as a mechanical consequence of
  | channel crossing , not as a new identity-resolution point

Invariant I4.single_carveout [active]
  | {context} is the only type propagated via task-local storage in the mast workspace ; no other cross-cutting concern uses this pattern ; additional ambient state requires an
  | explicit amendment

Invariant I5.strings_not_types [active]
  | {op_finding} carries diagnostic information as strings and a severity enum , not as re-exported lint Finding or ManagerError types ; the translation happens at the manager
  | boundary

Invariant I6.aggregate_root_only [active]
  | only aggregate root types implement Entity ; sub-entities are plain structs with no Entity impl , no independent persistence , and no content hash of their own ; their identity
  | is always composite per {sub_entity_identity}

Invariant I7.no_parent_pointers [active]
  | entities do not carry runtime parent pointers ; upward navigation is provided by denormalized parent IDs on sub-entity records and by Corpus facet indices ; this avoids
  | fighting the borrow checker and keeps entities plain value types

Invariant I8.no_recursive_validation [active]
  | validation is pipeline-oriented not entity-oriented ; validators receive full aggregate context plus Corpus for cross-spec checks ; individual sub-entities do not validate
  | themselves because validators need sibling and corpus context

Invariant I9.corpus_is_projection [active]
  | Corpus is a read-only projection rebuilt from individual aggregate root blobs ; it is never persisted as a unit ; the persist layer stores per-aggregate blobs and a snapshot
  | manifest

Rule R1 [pending]
  Given the workspace needs shared infrastructure vocabulary
  Then {op_core_crate} MUST exist at internal/op-core/ with zero internal dependencies
    MUST crate_path: the crate root is internal/op-core/Cargo.toml with the package name mast-internal-op-core
    MUST forbid_unsafe: the crate root carries forbid-unsafe-code
    MUST leaf_deps: allowed dependencies are std , thiserror , and tokio (rt feature only) ; no workspace crate in Cargo.toml dependencies
    MUST archtest: internal/archtest gains a test verifying zero internal deps
    open: internal/archtest does not exist yet ; the crate at internal/op-core/ ships , but the archtest guard and per-rule anchors are pending , blocking graduation

Rule R2 [pending]
  Given {context} is propagated via task-local storage as the single purity carve-out
  Then op-core MUST export {scope_fn} and {current_fn} as the only API for ambient context
    MUST scope_api: a public function scope that accepts a {context} and a closure or future
    MUST current_api: a public function current that returns a reference to the ambient {context} ; panics outside a scope
    MUST try_current_api: a public function try_current that returns Option
    MUST no_signature_pollution:
      | no function in manager , persist , store , lint , or lang takes Context as an explicit parameter ; no code outside internal/op-core calls bare tokio::spawn or
      | tokio::task::spawn_blocking

Rule R3 [pending]
  Given the {caller} type represents who submitted the operation
  Then {caller} MUST be a sum type covering CLI , HTTP , Machine , and System origins
    MUST cli_variant: Cli variant for local CLI invocations
    MUST http_variant: Http variant for authenticated HTTP requests
    MUST machine_variant: Machine variant for CI pipelines and service accounts
    MUST system_variant: System variant for internal operations
    MUST no_identity_fields: the Caller variants are unit variants carrying no identity payload in v1 ; principal identity is deferred to a future authentication spec

Rule R4 [pending]
  Given {op_dispatcher} is the submission interface for all mutations
  Then {op_dispatcher} MUST have a single submit method accepting only {op_kind} with ambient {context} captured automatically
    MUST single_method: exactly one required method named submit
    MUST op_param_only: accepts only an {op_kind} ; {context} is not a parameter
    MUST future_return: returns Pin Box dyn Future of Result plus Send for object safety
    SHOULD impl_propagates_context:
      | implementations that cross task boundaries (e.g. channel-backed dispatchers) capture and re-establish the ambient context ; the mechanism is implementation-specific and
      | owned by the implementing crate

Rule R5 [pending]
  Given {op_kind} is the transport-level mutation vocabulary
  Then {op_kind} MUST be a closed sum with Write and Delete variants
    MUST write_variant: Write carries spec_id (String) , content (String) , and {origin_hint} (Option String)
    MUST delete_variant: Delete carries spec_id (String)
    MUST caller_prepares: patch and create operations are decomposed by the caller per {caller_prepares}
    MUST sync_outside_dispatcher: Sync is not an OpKind variant ; corpus reconciliation stays outside the dispatcher so the closed sum remains exactly Write and Delete

Rule R6 [pending]
  Given {op_finding} is the structured diagnostic vocabulary
  Then {op_finding} MUST carry code , message , and {severity_enum} without importing lint types
    MUST finding_shape: OpFinding has code (String) , message (String) , severity ({severity_enum})
    MUST severity_shape: Severity is an enum with Error , Warning , Info variants
    MUST message_includes_span: the message field includes formatted span location when the source Finding carried positional information
    MUST translation_at_boundary: the manager boundary translates lint Finding to OpFinding ; op-core never sees Finding

Rule R7 [pending]
  Given the entity model uses the {aggregate_root} pattern
  Then only aggregate root types implement Entity and sub-entities are owned children
    MUST root_only: Entity trait is implemented only by aggregate root types (SpecAggregate , DomainAggregate , EdgeTypeAggregate , ComponentTypeAggregate)
    MUST children_owned: sub-entities (rules , defines , targets , refs , invariants , boundary entries , components , edges) are plain structs owned by Vec fields on the aggregate
    MUST composite_identity: sub-entities are addressed by {sub_entity_identity} using (entity_id , local_id) pairs
    MUST no_sub_entity_persistence: sub-entities have no rows in spec_objects ; they persist only as part of the aggregate blob
    MUST sub_entity_ref: aggregate roots expose children as Vec of {sub_entity_ref} for structured diffing
    MUST recursive_hash: the aggregate root content_hash is computed as hash(self_fields || sorted(child content hashes)) enabling change detection at the sub-entity level

Rule R8 [pending]
  Given each transport stack has one {boundary_layer}
  Then the boundary MUST call {scope_fn} before any operation processing
    MUST cli_boundary: CLI dispatch calls {scope_fn} with Caller::Cli and a generated request_id
    MUST http_boundary: HTTP handler calls {scope_fn} with Caller::Http before dispatching
    MUST system_boundary: internal operations call {scope_fn} with Caller::System
    MUST scope_before_submit: {scope_fn} is called before {op_dispatcher} submit
    MUST no_nested_scope: no code below the {boundary_layer} calls {scope_fn} except the {channel_dispatcher} consumer which re-scopes per invariant.boundary_constructs_once

Rule R9 [pending]
  Given the {consumer_liveness} protocol monitors the {channel_dispatcher}
  Then Mutex poison MUST be fatal and non-Mutex failures MUST use a bounded retry budget
    MUST poison_fatal: a consumer panic inside the Mutex critical section is not respawnable ; the dispatcher surfaces a fatal diagnostic immediately
    MUST non_mutex_budget: panics or crashes outside the critical section use a 3-per-minute retry budget with exponential backoff (1s , 2s , 4s base)
    MUST budget_exhaustion: after budget exhaustion the dispatcher enters permanent shutdown and surfaces OpError::Shutdown to all subsequent submissions
    MUST joinhandle_monitor: the {channel_dispatcher} checks the consumer JoinHandle before every send ; if the consumer has exited , submit returns OpError::Shutdown immediately

Rule R10 [pending]
  Given context must propagate automatically across all task and thread boundaries
  Then {context_spawn} and {context_spawn_blocking} MUST be the only spawn functions used in the workspace
    MUST spawn_replaces_tokio: op-core exports a spawn function that captures the ambient {context} and re-scopes it in the spawned task via {scope_fn}
    MUST spawn_blocking_replaces_tokio:
      | op-core exports a spawn_blocking function that captures the ambient {context} and sets it via thread-local storage so {current_fn} works in blocking threads
    MUST dual_storage_transparent: {current_fn} checks task-local first then thread-local ; the caller never knows which storage mechanism is active
    MUST archtest_ban_bare_spawn:
      | internal/archtest gains a test that greps for tokio::spawn and tokio::task::spawn_blocking in non-test src/ modules outside internal/op-core/ and fails on any match ; test
      | code and bench code are excluded from the ban
    MUST automatic_propagation: context propagation requires zero developer effort at spawn sites ; the safe path is the only path
