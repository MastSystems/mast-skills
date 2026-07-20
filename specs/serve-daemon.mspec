spec: serve-daemon
title: mast serve HTTP daemon exposing the projection-schema GraphQL surface and embedded web frontend assets
status: active
version: 4
archetype: feature

uses { component:ServeDaemon, component:GraphQLResolver, component:ProjectionSchema, component:WebFrontend } from serve-web
uses { component:Dispatch } from cli
uses { component:CorpusHandle } from persist
uses { component:ManagerApply } from manager
uses { component:Corpus } from store

References
  $cli_command_tree @file=cli/src/lib.rs
  $spec_access_pipeline @file=cli/src/spec.rs

Targets
  $serve_crate @file=serve/src/lib.rs
  $load_corpus @file=serve/src/lib.rs#load_corpus
  $reconcile_test @file=serve/tests/it/r_stale_snapshot_test.rs
  $serve_handler @file=serve/src/handler.rs
  $serve_assets @file=serve/src/assets.rs
  $serve_cors @file=serve/src/cors.rs
  $serve_cli_dispatch @file=cmd/mast-server/src/serve.rs
  $serve_handler_test @file=serve/tests/it/r_graphql_handler_test.rs
  $serve_embed_test @file=serve/tests/it/r_asset_embed_test.rs
  $serve_archtest @file=BUILD.bazel
  $idle_watchdog @file=serve/src/lib.rs#spawn_watchdog
  $idle_activity_refresh @file=serve/src/lib.rs#touch_activity
  $idle_serve_test @file=serve/tests/it/r_idle_lifecycle_test.rs

Depends on
  projection-schema >= 1
  data-plane >= 3
  cli-api-contract >= 2
  spec-access >= 1
  build-topology >= 3

Exports
  serve_crate
  serve_subcommand
  graphql_endpoint
  queries_only_no_mutations
  embedded_assets
  port_and_root_flags
  cors_localhost_only
  no_authentication_v1
  subscriptions_deferred

Define
  serve_crate:
    | a workspace-private crate at serve/ named mast-serve that owns the HTTP daemon implementing the projection-schema GraphQL surface ; depends on mast-schema , mast-store ,
    | mast-inspect , mast-index , the workspace-shared tokio , the workspace-shared serde and serde_json , and the third-party axum , tower-http , and rust-embed crates ; the crate
    | root carries forbid-unsafe-code per the workspace-wide invariant ; the crate exposes a single public entry point pub fn run that takes a Config struct and returns a Result so
    | that the mast-server binary can dispatch to it from the mast-server serve subcommand ; per ADR-009-A1 mast-serve is linked only into the cmd/mast-server binary -- the pure
    | in-process mast client links no part of the serve stack
  serve_subcommand:
    | the top-level subcommand mast-server serve that starts the HTTP daemon ; the subcommand accepts --port , --root , --bind , --open , --cors-origin , --db , --idle-timeout ,
    | --dev flags (the --dev flag enables GraphiQL on GET /graphql per R3 get_introspection_dev_only) ; it joins the closed mast-server command set per cli-api-contract R26 ; the
    | subcommand blocks until SIGINT or SIGTERM is received , logs to stderr in the existing CLI logging style , and emits no stdout output beyond the initial server-started banner
    | unless --quiet is set
  graphql_endpoint:
    | a single HTTP route POST /graphql that accepts a GraphQL-over-HTTP request body per the graphql-over-http specification , executes the request against the in-process
    | projection-schema Schema instance , and returns the response as application/json ; the route also accepts GET /graphql for GraphiQL or schema introspection in development
    | mode ; the production deployment serves only POST and rejects GET with 405 Method Not Allowed
  queries_only_no_mutations:
    | the v1 constraint that the daemon exposed only Query operations ; amended in v2 to permit Mutation operations that route through manager apply per presentation-layer R4 ;
    | Subscription operations remain rejected
  embedded_assets:
    | the requirement that the web frontend build artifact at web/dist/ is embedded into the mast binary at build time via rust-embed ; the daemon serves the embedded assets at the
    | root path / and falls back to index.html for any path not matching /graphql or /api so that the client-side router in the web frontend can handle deep links ; the asset
    | serving is one HTTP handler in the daemon and is independent of the GraphQL endpoint
  port_and_root_flags:
    | the contract that --port defaults to 3030 , --bind defaults to 127.0.0.1 , --root defaults to . (the current working directory) , and --open defaults to false ; the daemon
    | respects the global --root flag from the existing CLI flag set and uses it to discover specs via index-discovery ; the port is configurable so multiple daemons can run on the
    | same host ; the bind address is 127.0.0.1 by default per cors_localhost_only
  cors_localhost_only:
    | the security commitment that the daemon binds to 127.0.0.1 by default and does NOT permit cross-origin requests in v1 ; the daemon emits Access-Control-Allow-Origin headers
    | only for explicitly-allowed origins listed via a --cors-origin repeatable flag ; without --cors-origin flags the daemon accepts same-origin requests only ; this preserves
    | localhost-first semantics for a research-grade prototype
  no_authentication_v1:
    | the architectural commitment that the daemon implements NO authentication , NO authorization , and NO rate limiting in v1 ; the daemon binds to 127.0.0.1 by default per
    | cors_localhost_only so the absence of authentication is acceptable for the local-developer-tool surface ; downstream specs that expose the daemon over a network MUST land
    | authentication before that exposure ; this commitment is recorded as an explicit out-of-scope item not as an oversight
  subscriptions_deferred:
    | the explicit deferral of GraphQL Subscriptions to a follow-up spec ; the mast loop watch push-stream surface is a candidate consumer of GraphQL Subscriptions but is not in
    | projection-schema today ; if a follow-up spec lifts mast loop watch into the schema , this spec is amended to add a Subscriptions root and a websocket transport ; until then
    | the daemon serves only HTTP

Boundary
  in:
    | a new workspace-private crate {serve_crate} at serve/ owning the HTTP daemon ; the new top-level CLI subcommand {serve_subcommand} dispatching to the daemon ; the single
    | {graphql_endpoint} route serving the projection-schema Schema ; the {queries_only_no_mutations} architectural commitment ; the {embedded_assets} contract embedding web/dist/
    | into the binary ; the dedicated cmd/mast-server binary that hosts the serve verb (ADR-009-A1 -- the daemon ships as a separate mast-server release artifact , not from the
    | mast binary) ; the {port_and_root_flags} flag contract ; the {cors_localhost_only} security default ; the {no_authentication_v1} explicit out-of-scope commitment ; the
    | {subscriptions_deferred} explicit deferral ; the build-topology R14 amendment admitting {serve_crate} as an allowed import edge from the cmd/mast-server binary crate (and
    | only from cmd/mast-server , never from mast-cli or cmd/mast) ; the cli-api-contract R26 amendment registering the serve verb in the closed mast-server command set
  out:
    | the GraphQL schema itself (defined in projection-schema , consumed here) ; the web frontend implementation (defined in web-frontend , consumed here via {embedded_assets}) ;
    | GraphQL Subscriptions per {subscriptions_deferred} ; authentication , authorization , rate limiting , JWT , OAuth , session management , and any user-identity surface per
    | {no_authentication_v1} ; multi-tenancy and per-root isolation beyond the single --root flag ; daemon clustering , load balancing , and replica coordination ; metrics ,
    | tracing , and observability integration beyond the standard log-to-stderr surface ; TLS termination (deferred to a reverse proxy if needed) ; the choice of GraphiQL versus
    | another in-browser query editor (out of contract)

Compliance mast-governance
  certified: yes

Invariant I1.writes_through_manager [active]
  | the daemon has exactly two write kinds and only these two paths touch redb ; mutation writes go through manager apply , which preserves the transactional atomicity guarantees
  | of manager-transact -- the daemon never calls lint , parse , format , or atomic_write directly for mutations ; cache-refresh writes re-parse the on-disk .mspec files via
  | index::discover and Corpus::load and reconcile the snapshot on POST /invalidate or poll drift

Invariant I2.localhost_default [active]
  | the daemon binds to 127.0.0.1 by default per {cors_localhost_only} ; binding to a non-loopback address requires an explicit --bind flag and emits a warning to stderr on startup
  | ; the warning text names {no_authentication_v1} so the operator is aware of the security trade

Invariant I3.single_binary [retired]
  | retired at v4 by ADR-009-A1 ; the single-binary dispatch model is superseded -- the daemon no longer ships from the mast binary but from a dedicated cmd/mast-server release
  | artifact , so the prior no-new-release-artifact commitment no longer holds

Invariant I4.no_internal_state_leak [active]
  | the daemon exposes no diagnostic , health , metrics , or debug endpoints ; the GraphQL endpoint at /graphql and the embedded SPA assets served via {embedded_assets} are the
  | only public surfaces ; internal Corpus state , adjacency tables , and walk-engine queues are NOT exposed

Rule R1 [amended $serve_crate $serve_archtest]
  Given the mast-spec workspace with the projection-schema spec landed
  Then a new workspace-private crate {serve_crate} is created at serve/ owning the HTTP daemon
    MUST crate_path:
      | the crate root is serve/Cargo.toml with the package name mast-serve and the library entry at serve/src/lib.rs ; the crate exposes a single public entry point pub fn run
      | taking a Config struct per {serve_crate}
    MUST forbid_unsafe: the crate root carries forbid-unsafe-code and the prohibition is verified by internal/archtest/tests/forbid_unsafe.rs
    MUST allowed_deps:
      | the crate Cargo.toml declares only mast-schema , mast-store , mast-inspect , mast-index , the workspace-shared tokio , the workspace-shared serde and serde_json , and the
      | third-party axum , tower-http , and rust-embed crates ; no other third-party crate is permitted in v1
    MUST consumers:
      | the only intra-workspace consumer of mast-serve is the mast-server binary crate at cmd/mast-server/ via the {serve_subcommand} dispatch arm in cmd/mast-server/src/serve.rs
      | , dispatched directly from cmd/mast-server/src/main.rs (ADR-009-A1) ; no crate under cli/ , under lang/ , under store/ , under lint/ , under inspect/ , under index/ , under
      | schema/ , or under internal/ MAY depend on mast-serve ; mast-cli and the cmd/mast binary MUST NOT depend on mast-serve because the HTTP daemon dependency closure (axum ,
      | tokio , tower-http , rust-embed) is on the critical path of every CLI iteration and dragging it through the client costs forty-six seconds of release compile time as
      | measured by cargo build --timings
    MUST archtest: BUILD.bazel gains a test serve_imports_required_edges that asserts the allowed and forbidden import edges per this rule

Rule R2 [amended $serve_cli_dispatch $serve_crate]
  Given the {serve_crate} is created
  Then the {serve_subcommand} on the mast-server binary dispatches to the daemon
    MUST verb_registered:
      | cli-api-contract R26 registers the serve verb in the closed mast-server command set ; that rule names this spec as the authority for the serve verb's behavior
    MUST flag_set:
      | the subcommand accepts --port , --bind , --root , --open , --cors-origin , and --dev flags per {port_and_root_flags} , {cors_localhost_only} , and R3
      | get_introspection_dev_only
    MUST defaults: --port defaults to 3030 , --bind defaults to 127.0.0.1 , --root defaults to . , and --open defaults to false per {port_and_root_flags}
    MUST dedicated_binary:
      | per ADR-009-A1 the subcommand dispatches via cmd/mast-server/src/main.rs to mast_serve::run ; a dedicated mast-server release artifact IS introduced , distinct from the
      | pure in-process mast binary , so the daemon transport stack never links into the client
    MUST exit_codes:
      | the subcommand follows the existing cli-api-contract exit-code convention ; 0 on clean SIGINT or SIGTERM , 1 on user error (invalid flag value , port in use) , 3 on
      | internal error
    MUST signal_handling:
      | the subcommand blocks until SIGINT or SIGTERM is received , then drains in-flight requests with a five-second timeout , then exits ; the drain timeout is hard-coded per the
      | localhost-first scope of v1

Rule R3 [active $serve_handler $serve_handler_test]
  Given the daemon is running
  When a client issues an HTTP request to POST /graphql with a valid GraphQL-over-HTTP body
  Then the daemon executes the request against the in-process projection-schema Schema and returns the response
    MUST graphql_over_http:
      | the request body shape conforms to the graphql-over-http specification ; the response shape is the standard application/json document with data and errors top-level keys
    MUST queries_only:
      | the daemon rejects Subscription operations with an explicit error response ; Mutation operations are permitted in v2 when routed through manager per R6 and
      | {queries_only_no_mutations} amendment
    MUST get_introspection_dev_only:
      | GET /graphql serves GraphiQL or schema introspection in development mode ; production deployment serves only POST and rejects GET with 405 Method Not Allowed ; development
      | mode is selected by a --dev flag
    MUST response_content_type:
      | the response Content-Type header is application/json ; the daemon does NOT use the application/graphql-response+json content type until graphql-over-http stabilizes that
      | header
    MUST shared_schema_instance: the daemon constructs the Schema once at startup and reuses it across all requests for the lifetime of the process

Rule R4 [active $serve_assets $serve_embed_test]
  Given the daemon is running
  When a client issues an HTTP request to any path other than /graphql
  Then the daemon serves embedded web frontend assets per {embedded_assets}
    MUST rust_embed:
      | web/dist/ is embedded into the mast binary at build time via rust-embed ; the include is keyed off CARGO_MANIFEST_DIR so cargo build from the workspace root finds the
      | assets
    MUST root_serves_index: GET / serves the embedded index.html
    MUST static_assets: GET /assets/* serves the embedded asset files (JavaScript , CSS , fonts , images) with the appropriate Content-Type header per the file extension
    MUST spa_fallback:
      | any GET request whose path does not match a known asset and is not /graphql falls back to serving index.html ; this enables the client-side router in the web frontend to
      | handle deep links
    MUST missing_dist_warning:
      | if web/dist/ is empty at build time (the web frontend has not been built) the binary still compiles and the daemon serves a placeholder index.html stating the web frontend
      | has not been built ; the placeholder is one HTML file checked into serve/assets/placeholder.html

Rule R5 [active $serve_cors $serve_cli_dispatch]
  Given the daemon binds to 127.0.0.1 by default per {cors_localhost_only}
  When the operator passes --bind to a non-loopback address
  Then the daemon binds to the requested address and emits an explicit security warning on stderr
    MUST loopback_default: --bind defaults to 127.0.0.1 ; without --bind the daemon refuses to bind to any other address
    MUST warn_on_non_loopback:
      | --bind to any non-loopback address (0.0.0.0 , a public IP , a hostname) emits a warning to stderr naming {no_authentication_v1} so the operator is aware that the endpoint
      | will accept unauthenticated requests
    MUST cors_origin_flag:
      | --cors-origin is a repeatable flag that names allowed Origin header values ; the daemon emits Access-Control-Allow-Origin headers only for explicitly-listed origins per
      | {cors_localhost_only}
    MUST no_wildcard_cors: --cors-origin does NOT accept the wildcard value * in v1 ; a wildcard value is rejected with a user-error exit code on startup
    MUST preflight: OPTIONS requests to /graphql respect the same --cors-origin allowlist ; preflight is handled by tower-http's CorsLayer with the configured origin list

Rule R6 [active $serve_handler]
  Given the daemon gains write capability per presentation-layer R4
  Then the daemon MUST route all mutations through manager apply and never write to disk directly
    MUST manager_dependency: the serve crate gains mast-manager as a dependency per build-topology
    MUST mutation_operations: the daemon accepts GraphQL Mutation operations for createSpec , writeSpec , patchSpec , and deleteSpec
    MUST manager_delegates: every mutation handler calls the corresponding manager function ; the serve crate never calls lint , parse , or format directly
    MUST corpus_swap: after a successful mutation , the in-memory corpus is swapped immediately via CorpusHandle
    MUST subscription_still_rejected: Subscription operations remain rejected with an explicit error response per {subscriptions_deferred}

Rule R7 [active $serve_handler]
  Given the daemon scaffolds a new spec via the spec create path
  Then the scaffold MUST be identical to the in-process manager path and MUST omit any hardcoded `lang:` field
    MUST no_hardcoded_lang: the daemon scaffold MUST NOT hardcode `lang: mast/3`; the manager scaffold function controls the lang header
    MUST byte_identical_scaffold: the daemon spec create output MUST be byte-identical to the direct manager path for the same inputs

Rule R8.stale-snapshot-fallback [amended $load_corpus $reconcile_test]
  Given `<root>/mast.redb` is auto-detected (no explicit `--db`) , and one of the three re-derive triggers fires -- daemon boot , a poll tick , or a POST /invalidate
  When the snapshot content differs from the corpus parsed live from disk , or the snapshot cannot be read
  Then the daemon MUST serve the disk-parsed corpus and reconcile the snapshot from disk under the transact lock , with the poll loop started ; this rule is the single home of the re-derive contract shared by boot , poll , and /invalidate
    MUST content_addressed:
      | staleness is decided by comparing corpus content hashes against the snapshot , never by comparing file modification times -- an mtime is a clock , staleness is a content
      | question
    MUST reconcile_on_divergence:
      | a divergent auto-detected snapshot is overwritten from the live disk corpus so the daemon never serves content the disk no longer has ; an identical snapshot is left
      | untouched
    MUST source_of_truth: the on-disk `.mspec` files are the single source of truth ; the redb is a derived cache , authoritative only when its content hash matches disk
    MUST invalidate_trigger:
      | POST /invalidate forces the same content-hash reconcile as the poll tick rather than waiting for the next poll backstop ; boot , poll , and /invalidate all run this one
      | re-derive path
    MUST pinned_db_no_op:
      | in pinned `--db` mode POST /invalidate is a no-op -- an explicitly-pinned snapshot is shipped content and is never clobbered by a re-derive ; the same `--db` argument also
      | bypasses boot reconciliation and serves the pinned snapshot as-is , semantics unchanged
    MUST single_writer_lock:
      | the re-derive snapshot write goes through the SAME transact lock as a manager-apply mutation , so no two-writer race occurs inside the daemon ; the re-derive and a
      | concurrent mutation cannot interleave their redb writes
    MUST fail_safe: a snapshot that cannot be read degrades to the safe live-parse path
    MUST discovery: spec files are enumerated via the index discover walker , never a hand-rolled filesystem walk

Rule R9.idle-lifecycle [amended $idle_watchdog $idle_activity_refresh $idle_serve_test]
  Given the daemon was started with a non-zero idle timeout
  When no request arrives within the timeout window
  Then the daemon MUST exit cleanly on its own
    MUST idle_flag: the {serve_subcommand} accepts `--idle-timeout <SECS>` where `0` means run until signalled, and `0` is the default for an explicitly started `mast-server serve`
    MUST activity_refresh: every served request resets the idle clock, so a warm daemon under steady use never self-terminates
    MUST root_watchdog: independently of the idle timeout, the daemon exits cleanly when its --root directory no longer exists, instead of serving a deleted tree
    MUST clean_exit: idle and root-watchdog exits remove the unix socket file and exit with code 0, matching the signal-shutdown success path of R2
    success.idle_exit: a daemon started with `--idle-timeout 1` and no traffic exits by itself within `3` seconds and its socket file is gone
    success.orphan_prevented: deleting the daemon's root directory causes self-exit within the watchdog tick, leaving zero `mast-server serve` processes
