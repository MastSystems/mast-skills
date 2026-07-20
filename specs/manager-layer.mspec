spec: manager-layer
title: Manager layer: Repository access control, Manager trait, apply envelope, org policies, evolution constraints
status: active
version: 4

uses { component:ManagerCore, component:ManagerApply } from manager
uses { component:Corpus } from store
uses { component:PersistLayer } from persist
uses { component:PerFileLint, component:Check } from lint

Targets
  $manager_crate @file=manager/src/lib.rs
  $manager_apply @file=manager/src/lib.rs#apply
  $manager_repo @file=manager/src/lib.rs#Repository
  $access_markers @file=manager/src/access.rs#sealed::Access
  $read_only_type @file=manager/src/access.rs#ReadOnly
  $read_write_type @file=manager/src/access.rs#ReadWrite
  $repo_read_impl @file=manager/src/lib.rs#get_spec
  $repo_write_impl @file=manager/src/lib.rs#corpus_repo
  $reader_method @file=manager/src/lib.rs#reader
  $manager_trait @file=manager/src/apply.rs#Manager
  $org_policy_trait @file=manager/src/policy.rs#OrgPolicy
  $evolution_fn @file=manager/src/apply.rs#run_evolution_constraints
  $is_legal_transition @file=manager/src/apply.rs#is_legal_transition
  $is_active_constitution @file=manager/src/apply.rs#is_active_constitution
  $mutation_outcome @file=manager/src/lib.rs#MutationOutcome
  $manager_error @file=manager/src/lib.rs#ManagerError

Depends on
  lint-kind-dispatch >= 1
  data-plane >= 3
  persist-layer >= 1
  lint-check >= 1
  build-topology >= 9

Define
  sealed_access:
    | a sealed trait Access inside a private mod sealed in the manager crate that serves as the compile-time marker for repository access levels ; the trait has no methods and
    | cannot be implemented outside the manager crate because the module is private
  read_only:
    | a zero-sized struct implementing {sealed_access} that marks a {repository} as having read-only access ; a {repository} parameterised with {read_only} exposes only read
    | methods and has no write surface
  read_write:
    | a zero-sized struct implementing {sealed_access} that marks a {repository} as having read-write access ; a {repository} parameterised with {read_write} exposes both read and
    | write methods
  repository:
    | a generic struct Repository parameterised over an access level A bounded by {sealed_access} that wraps shared state via Arc and carries PhantomData of A for compile-time
    | access control ; the default type parameter is {read_write}
  repo_inner: the shared inner state wrapped in Arc inside {repository} containing a boxed CorpusStore , a SharedCache , the repository root path , and org policy storage
  manager_trait:
    | the Manager trait with an associated type Entity that provides the {business_rules} hook for per-entity-kind validation ; concrete managers implement only this trait method
  business_rules:
    | the single method on {manager_trait} that accepts a reference to a Mutation of the associated Entity type and a reference to an indexed Corpus and returns a Findings
    | collection ; this is the per-entity-kind validation hook that concrete managers fill in
  apply_fn:
    | the free function apply that is the only way to execute a mutation ; it is not a trait method and cannot be overridden ; it composes org policies , evolution constraints ,
    | and {business_rules} into a validation pipeline and gates persistence on zero error-severity findings
  mutation_outcome: the success return type of {apply_fn} carrying a warnings field with any non-error findings that passed through the gate
  manager_error:
    | the thiserror-derived error enum returned by {apply_fn} with at least two variants -- ValidationFailed carrying the Findings collection when the gate blocks persistence , and
    | Persist wrapping the underlying persistence error
  org_policy:
    | the trait OrgPolicy requiring Send plus Sync with a name method returning a string slice and a check method accepting a mutation reference and a corpus reference and
    | returning Findings ; org policies are cross-cutting validators injected at construction
  org_policy_injection:
    | the mechanism by which org policies are injected into the manager layer at construction time as a Vec of boxed dyn {org_policy} values loaded from mast.toml configuration
  evolution_constraints:
    | the set of hardcoded invariant checks in {apply_fn} that compare the proposed mutation against the current corpus state to enforce temporal consistency rules including rule
    | status ratchet , version monotonicity , status transition legality , and constitutional amendment restrictions
  rule_status_ratchet:
    | the {evolution_constraints} rule that prevents certified rule status chips from regressing on a spec ; once a rule carries a certified chip in the corpus it cannot be deleted
    | or have its chip status revoked ; this is distinct from the ratchet invariant in gov-compliance R6 which governs `.march` compliance entries (`certify-<C>:`) rather than
    | `.mspec` rule status chips
  version_monotonicity:
    | the {evolution_constraints} rule that prevents the version field of a spec from decreasing ; a mutation that sets version to a value lower than the current version is
    | rejected with an error finding
  status_transitions:
    | the {evolution_constraints} rule that restricts lifecycle status changes to the legal directed paths draft to new , new to active , and active to retired ; any other
    | transition is rejected with an error finding
  constitutional_amendment:
    | the {evolution_constraints} rule that prevents deletion of rules from an active constitution spec ; active constitutions may amend or retire rules but not remove them
  validation_pipeline:
    | the ordered sequence of validation phases inside {apply_fn} -- first {org_policy} checks , then {evolution_constraints} , then {business_rules} , then the error-severity gate
    | , then persistence ; the ordering is fixed and not overridable
  persist_pub_crate:
    | the visibility constraint that the persist method on Repository of {read_write} is pub(crate) so that no code outside the manager crate can call it directly ; this ensures
    | persistence is reachable only through {apply_fn}
  write_pipeline_ownership:
    | the architectural commitment that the manager crate owns the complete write pipeline for spec mutations ; the pipeline has one shared tail (lint AST then format AST then
    | transact) and three entry adapters (text to AST , patch to AST , scaffold to AST) ; CLI and serve are presentation layers that call manager functions without touching lint ,
    | parse , or format directly
  write_kind_dispatch:
    | the static dispatch function that maps EntityKind to a slice of WriteValidator trait objects ; mirrors the read-side kind_dispatch in lint/ ; an exhaustive match on
    | EntityKind with no wildcard arm ensures a compile error when a new EntityKind variant is added without registering validators ; for EntityKind::Spec the dispatch sub-routes
    | on SpecKind to select constitution-specific or feature-specific validators
  mutation_codec:
    | the trait MutationCodec parameterized over E: Entity with methods file_path (root , id to PathBuf) , serialize (entity to bytes) , and rebuild (root to Corpus) ; concrete
    | codecs (SpecCodec , future MarchCodec) provide the entity-kind-specific parse/format/rebuild wiring that makes apply() generic ; lives in manager/ because it depends on lang
    | parser and formatter
  mutation_struct:
    | the Mutation struct parameterized over E: Entity carrying spec_id , content , mutation_kind , patch_origin , version , status , and retained_rule_ids ; the MutationKind field
    | (Create , Update , Delete) determines rollback semantics per manager-transact R20 ; the patch_origin field (Option of PatchRef) records the sub-entity operation for audit ;
    | the struct supports type erasure via Mutation of () for OrgPolicy cross-cutting checks
  mask_applier:
    | the ADR-015 merge-mask apply path , a PEER of the typed-Patch patch_fn (R23) , not a replacement . it loads the existing SpecFile AST from the corpus formatted text , applies
    | the selected merge-mask (the tri-state FieldUpdate fields and keyed opaque-leaf collections of spec-access R8) as one merge over the AST , and hands the result to the SAME
    | R23 shared tail as patch_fn (lint , format , transact ; one transact , all-or-nothing) . the typed Patch sum stays the CLI op vocabulary and the internal apply target , so
    | the mask is a second producer of a SpecFile for the one tail , never a second write path . its field vocabulary is single-sourced by {write_args_single_owned}
  write_args_single_owned:
    | the maskable_field! registry that is the single source of truth for the write-side field vocabulary the {mask_applier} merges , the write-side analogue of the read-side
    | catalog_args_single_owned (data-plane) : one declaration per parent (SpecFile , MarchFile , MtypesFile) lists each maskable field with its tri-state wire type and merge
    | strategy , and the mask input type plus the applier are GENERATED from it (not from SpecFile , not from the Patch sum) ; compile-time parity (a via-resolver bound plus a
    | syn-walk totality test) fails the build when a maskable field is added without a registry line ; lives in the schema-write crate per build-topology {schema_tree} , and the
    | manager exposes the apply primitives (parse_single_rule , Patch::HeaderSet::apply , {status_reconciliation}) the registry-generated resolvers call
  status_reconciliation:
    | the post-merge step the {mask_applier} runs after the field and collection merges : it calls maybe_flip_spec_status (pending to active when a rule activates , or when the
    | last pending rule leaves pending)
    | ONLY IF the mask did not explicitly Set the top-level status field , per ADR-015 section 4.3 ; an explicit status in the mask is authoritative and SUPPRESSES the auto-flip ;
    | the flip is a named , visible post-merge step (it appears in the DryRun formattedPreview status header) , not an invisible side effect ; because the mask activates a rule via
    | its rules collection (an upsert with a new chip) rather than the typed RuleSetStatus path , the {mask_applier} MUST call this reconciliation itself
  three_phase_pipeline:
    | the fixed validation ordering inside apply: phase 1 is OrgPolicy (cross-cutting , erased Mutation) , phase 2 is evolution constraints (version monotonicity , status
    | transitions , ratchet , constitutional amendments) , phase 3 is {write_kind_dispatch} returning entity-kind validators composed with the Manager business_rules method ; the
    | error-severity gate follows all three phases ; DryRun returns at the gate without persisting
  downgrade_method:
    | the method on Repository of {read_write} that returns a Repository of {read_only} by cloning the Arc of inner state and replacing the phantom marker ; there is no
    | corresponding upcast from {read_only} to {read_write}
  validator_trait_reuse:
    | the property that {business_rules} returns the same Validator trait objects and FindingCode types used by the lint crate so that the manager layer shares vocabulary with
    | per-file lint and the linker

Boundary
  in:
    | the {sealed_access} trait and its two marker types ; the {repository} generic struct with PhantomData-based access control ; the read methods available on all access levels ;
    | the write methods restricted to {read_write} ; the one-way {downgrade_method} ; the {manager_trait} with its {business_rules} hook ; the {apply_fn} free function as the sole
    | mutation entry point ; the {validation_pipeline} ordering ; the {org_policy} trait and injection mechanism ; the {evolution_constraints} catalog (rule status ratchet ,
    | version monotonicity , status transitions , constitutional amendment) ; the {persist_pub_crate} visibility constraint ; the crate topology positioning of manager alongside
    | cli and serve
  out:
    | the specific concrete Manager implementations beyond ConstitutionManager which are owned by their respective domain specs ; the persistence layer internals including SQLite
    | storage and SharedCache which are owned by persist-layer ; the per-file lint validators and linker phases which are owned by lint-per-file and lint-linker-phases ; the CLI
    | surface that exposes mutations which is owned by cli-api-contract and spec-access ; the Corpus data model and facet methods which are owned by data-plane ; batch transaction
    | semantics which are deferred to a future version

Compliance mast-governance
  certified: yes

Invariant I1.validation_unskippable [active]
  | every mutation that reaches persistence has passed through {apply_fn} which runs all three validation phases ({org_policy} checks , {evolution_constraints} , {business_rules})
  | unconditionally ; there is no code path that writes to disk without passing through this envelope

Invariant I2.persist_unreachable [active]
  the persist method on {repository} is pub(crate) ; code outside the manager crate cannot call it , whether directly or via trait method dispatch

Invariant I3.no_upcast [active]
  there is no conversion from Repository of {read_only} to Repository of {read_write} ; the only direction is downgrade via {downgrade_method}

Invariant I4.apply_not_overridable [active]
  {apply_fn} is a free function , not a trait method ; there is no vtable through which a consumer can substitute a different validation pipeline

Invariant I5.org_policies_always_run [active]
  org policies are hardcoded in the {apply_fn} body outside any trait method ; a concrete Manager cannot suppress or skip them

Invariant I6.evolution_always_run [active]
  {evolution_constraints} are hardcoded in the {apply_fn} body outside any trait method ; a concrete Manager cannot suppress or skip them

Invariant I7.corpus_read_only [active]
  the {repository} wraps the Corpus but never exposes a mutation API on it ; the Corpus stays read-only and zero-deps per data-plane invariant.no_writeback

Rule R1 [active $access_markers]
  Given the manager crate defines access control markers
  Then the crate MUST declare a sealed Access trait with ReadOnly and ReadWrite marker types
    MUST sealed_module: the Access trait lives inside a private mod sealed so it cannot be implemented outside the crate
    MUST no_methods: the Access trait has no required methods ; it exists solely as a type-level marker
    MUST read_only_marker: ReadOnly is a public zero-sized struct that implements sealed::Access
    MUST read_write_marker: ReadWrite is a public zero-sized struct that implements sealed::Access

Rule R2 [active $manager_repo]
  Given the manager crate provides a Repository type
  Then Repository MUST be generic over an access level A bounded by sealed::Access and carry PhantomData of A
    MUST generic_param: the struct is declared as Repository with a type parameter A bounded by sealed::Access and a default of ReadWrite
    MUST phantom_data: the struct carries a PhantomData of A field to enforce the access level at compile time without runtime cost
    MUST arc_inner: the struct wraps shared state in an Arc so that Repository values can be cloned cheaply and shared across threads

Rule R3 [active $repo_read_impl]
  Given a Repository of any access level
  Then read methods MUST be available on Repository parameterised with any type implementing sealed::Access
    MUST generic_impl: the read methods are defined in an impl block bounded by A colon sealed::Access so they compile for both ReadOnly and ReadWrite
    MUST get_spec: a get_spec method accepts a spec ID and returns an optional SpecRecord
    MUST list_specs: a list_specs method returns a Vec of SpecRecord values
    MUST corpus: a corpus method returns an Arc of Corpus Indexed for read-only access to the full corpus

Rule R4 [active $repo_write_impl]
  Given a Repository parameterised with ReadWrite
  Then write methods MUST exist only on Repository of ReadWrite
    MUST write_impl: the persist method is defined in an impl block specific to Repository of ReadWrite with no generic access parameter
    MUST pub_crate: persist is declared pub(crate) so it is unreachable from outside the manager crate per {persist_pub_crate}
    MUST not_on_read_only: calling persist on a Repository of ReadOnly is a compile error because the method does not exist in any impl block that covers ReadOnly

Rule R5 [active $reader_method]
  Given a Repository of ReadWrite
  Then the repository MUST provide a one-way downgrade to ReadOnly with no reverse path
    MUST reader_method: a public method named reader returns a Repository of ReadOnly by cloning the Arc inner state and constructing a new Repository with PhantomData of ReadOnly
    MUST no_upcast: there is no method , trait implementation , or From conversion that produces a Repository of ReadWrite from a Repository of ReadOnly
    MUST arc_sharing: the downgraded Repository shares the same Arc inner state as the original so reads see the same data

Rule R6 [active $manager_trait]
  Given the manager crate defines a Manager trait
  Then the trait MUST declare an associated type Entity and a single business_rules method
    MUST associated_type: the trait declares type Entity as an associated type so each concrete manager operates on a specific entity kind
    MUST business_rules_signature:
      | the trait declares a business_rules method accepting a reference to Mutation of Self Entity and a reference to Corpus of Indexed and returning Findings
    MUST single_method: the trait declares exactly one required method ; all other validation phases are composed by {apply_fn} outside the trait

Rule R7 [active $manager_trait]
  Given a concrete type implements the Manager trait
  Then the implementor provides only the business_rules method as a per-entity-kind validation hook
    MUST template_method: the Manager trait follows the template method pattern where {apply_fn} provides the fixed algorithm and business_rules is the customisation point
    MUST entity_specific: the body of business_rules contains only validation logic specific to the associated Entity kind
    MUST findings_return: business_rules returns a Findings collection that may contain zero or more findings at any severity level
    MUST no_lint_duplication:
      | business_rules MUST NOT duplicate checks already performed by the per-file lint layer or the linker ; per-file lint runs as part of the spec-access write pipeline wrapped
      | by {apply_fn} and does not need to be re-implemented in business_rules

Rule R8 [active $manager_trait]
  Given the Manager trait uses Findings and severity levels
  Then the manager layer MUST reuse the same Validator trait and FindingCode types as the lint crate per {validator_trait_reuse}
    MUST shared_vocabulary: the Findings type and Severity enum used by {business_rules} are the same types used by per-file lint validators
    MUST no_parallel_hierarchy: the manager crate MUST NOT declare its own finding or severity types that duplicate the lint vocabulary
    MUST import_path: the shared types reach the manager crate through the lint-export crate or through the lint crate itself per the build-topology import rules

Rule R9 [active $manager_apply]
  Given the manager crate provides an apply function
  Then apply MUST be a free function and not a trait method
    MUST free_function: apply is declared as a standalone pub fn generic over M colon Manager , not as a method on any trait or struct
    MUST not_overridable:
      | because apply is a free function there is no vtable through which a consumer can substitute an alternative implementation per invariant.apply_not_overridable
    MUST signature:
      | apply accepts a reference to M , a reference to Repository of ReadWrite , and a Mutation of M Entity by value , and returns Result of MutationOutcome comma ManagerError

Rule R10 [active $repo_write_impl]
  Given the manager crate restricts access to persistence
  Then persist MUST be pub(crate) and unreachable from outside the manager crate
    MUST visibility: the persist method on Repository of ReadWrite is declared pub(crate)
    MUST sole_caller: within the manager crate only {apply_fn} calls persist ; no other function or method in the crate invokes it directly
    MUST external_unreachable: code in cli , serve , or any other crate cannot call persist because the visibility restriction makes it invisible outside the manager crate

Rule R11 [active $manager_apply]
  Given the apply function executes a mutation
  Then apply MUST run the validation pipeline in a fixed order: org policies then evolution constraints then business_rules then gate then persist
    MUST phase_one: the first phase runs all registered {org_policy} checks against the mutation and corpus
    MUST phase_two: the second phase runs all {evolution_constraints} against the mutation and corpus
    MUST phase_three: the third phase calls business_rules on the Manager reference
    MUST accumulate: findings from all three phases are accumulated into a single Findings collection before the gate check
    MUST fixed_order: the three phases execute in the documented order and the order is not configurable or overridable
    MUST wraps_spec_access:
      | the manager wraps the spec-access write pipeline internally ; the apply function invokes parse then lint then format then write as part of its persist step , ensuring
      | canonical formatting before bytes land on disk per spec-access and lang-format invariant.idempotent

Rule R12 [active $manager_apply]
  Given the validation pipeline has accumulated findings
  Then any error-severity finding MUST abort before persistence
    MUST gate_check: after accumulating findings from all three validation phases , apply checks whether any finding has Severity Error
    MUST abort_on_error:
      | if at least one error-severity finding exists , apply returns Err of ManagerError ValidationFailed carrying the full Findings collection without calling persist
    MUST no_partial: the gate is all-or-nothing ; there is no mode that persists despite errors

Rule R13 [active $manager_apply]
  Cites manager-transact.R7
  Given the validation pipeline passes the gate with no error-severity findings
  Then apply MUST persist the mutation and return MutationOutcome with any accumulated warnings
    MUST persist_after_gate: persist is called only after the gate confirms zero error-severity findings
    MUST warnings_preserved: non-error findings (warnings and info) accumulated during validation are returned in MutationOutcome warnings so the caller can display them
    MUST persist_error_propagation: if persist returns an error , apply propagates it as ManagerError Persist
    MUST validation_in_lock:
      | apply runs validation inside the persistence layer transact critical section so evolution-constraint checks see the same corpus snapshot that is persisted ; this closes the
      | TOCTOU gap per manager-transact R7 rather than relying on single-process Mutex serialization alone

Rule R14 [active $org_policy_trait]
  Given the manager crate defines an OrgPolicy trait
  Then OrgPolicy MUST require Send plus Sync and declare a name method and a check method
    MUST send_sync: the trait bound includes Send plus Sync so policies can be shared across threads
    MUST name_method: the trait declares a name method returning a string slice that identifies the policy for diagnostic messages
    MUST check_method: the trait declares a check method accepting a mutation reference and a corpus reference and returning Findings
    MUST cross_cutting: org policies apply to every mutation regardless of entity kind ; the check method is generic over the entity type

Rule R15 [active $manager_apply]
  Given org policies are injected at construction
  Then the manager layer MUST accept policies as a Vec of boxed dyn OrgPolicy values
    MUST vec_of_boxed: the policies are stored as Vec of Box of dyn OrgPolicy enabling dynamic dispatch over heterogeneous policy implementations
    MUST construction_time: the policy collection is provided when the manager context is constructed and is immutable after construction
    MUST iteration: the {apply_fn} iterates the policy collection and calls check on each policy , accumulating findings

Rule R16 [active $manager_crate]
  Given org policies are loaded from configuration
  Then org policies MUST be loaded from mast.toml at startup
    MUST config_source: the mast.toml configuration file is the source of truth for which org policies are active
    MUST startup_load: policies are instantiated from configuration values during application startup before any mutation is processed
    MUST extensible: new policy implementations can be registered by adding entries to the configuration ; the policy registry is not a closed set
    open: whether org policies are a fixed built-in registry keyed by name in mast.toml or a dynamically loadable plugin system ; v1 assumes a fixed registry

Rule R17 [active $evolution_fn]
  Given the evolution constraints are hardcoded in apply
  Then the rule status ratchet MUST prevent removal of certified rules
    MUST compare_current: the constraint reads the current spec state from the corpus and compares it against the proposed mutation
    MUST certified_preserved: if a rule is certified in the current corpus and the mutation removes it , the constraint emits an error finding
    MUST error_severity: violations of the rule status ratchet are error severity and block persistence via the gate

Rule R18 [active $evolution_fn]
  Given the evolution constraints are hardcoded in apply
  Then version monotonicity MUST prevent the version from decreasing
    MUST current_version: the constraint reads the current version of the spec from the corpus
    MUST no_decrease: if the mutation sets a version lower than the current version , the constraint emits an error finding
    MUST equal_allowed: setting the same version as the current version is not a violation ; only strictly lower values are rejected

Rule R19 [active $is_legal_transition]
  Given the evolution constraints are hardcoded in apply
  Then status transitions MUST follow only the legal directed paths
    MUST legal_paths: the only permitted transitions are draft to new , new to active , and active to retired
    MUST illegal_rejected: any transition not in the legal set emits an error finding that names both the current and proposed status values
    MUST identity_allowed: a mutation that does not change the status is not a violation

Rule R20 [active $is_active_constitution]
  Given the evolution constraints are hardcoded in apply
  Then constitutional amendment restrictions MUST prevent deletion of rules from active constitutions
    MUST active_constitution: the constraint applies only to specs whose kind is constitution and whose status is active
    MUST no_rule_deletion: a mutation that removes a rule from an active constitution emits an error finding
    MUST amend_allowed: amending or retiring a rule within an active constitution is permitted ; only deletion is restricted

Rule R21 [active $manager_crate]
  Given the manager crate is introduced into the workspace
  Then build-topology MUST be amended to admit the manager crate alongside cli and serve in the import graph as a direct consumer of lint and persistence
    MUST topology_amendment: build-topology MUST be amended (version >= 9) to include the manager crate in its allowed-edge catalog at the same architectural level as cli and serve
    MUST peer_of_cli:
      | per the topology amendment , manager sits at the same architectural level as cli and serve ; neither cli nor serve depends on manager in the initial version ; both cli and
      | serve call through manager for mutations
    MUST not_imported_by_lint:
      | per the topology amendment , the lint crate MUST NOT depend on manager ; lint is a sibling below manager not a consumer of it ; this constraint cites build-topology's
      | acyclicity invariant
    MUST not_imported_by_store: per the topology amendment , the store crate MUST NOT depend on manager ; store is a sibling below manager not a consumer of it

Rule R22 [active $manager_crate]
  Given the manager crate declares its dependencies
  Then build-topology MUST be amended to admit the following downward edges from manager to lint , persistence , lang-format , and lang-parser
    MUST lint_dep: per the topology amendment , manager depends on the lint crate for per-file validation via lint::lint() and for the shared Validator and Finding types
    MUST persist_dep: per the topology amendment , manager depends on the persistence crate for CorpusStore , SharedCache , and the transact method
    MUST format_dep: per the topology amendment , manager depends on lang-format for canonical output formatting before persistence
    MUST parser_dep: per the topology amendment , manager depends on lang-parser for parsing spec content in the write pipeline
    MUST downward_only:
      | all dependency edges from manager point to crates lower in the layer diagram ; no upward edge to cli , serve , or cmd/mast exists per build-topology's directional
      | constraint
    MUST acyclic: introducing manager does not create a cycle in the workspace import graph per build-topology invariant.acyclic_graph

Rule R23 [active $manager_apply]
  Given the manager crate owns the apply envelope and the write pipeline
  Then the manager MUST expose entry-adapter functions that compose parsing , patching , or scaffolding with the shared validation-format-transact tail
    MUST write_fn: the manager exposes a write function that accepts a spec ID and raw text , parses the text to a SpecFile AST , and passes it through lint , format , and transact
    MUST create_fn: the manager exposes a create function that accepts header arguments , synthesizes a SpecFile AST , and passes it through lint , format , and transact
    MUST patch_fn:
      | the manager exposes a patch function that accepts a spec ID and a typed Patch value , loads the existing AST , applies the patch , and passes the result through lint ,
      | format , and transact
    MUST delete_fn: the manager exposes a delete function that accepts a spec ID , removes the file , rebuilds the corpus , and syncs the database
    MUST shared_tail: all four functions share a single validation-format-transact tail ; no function bypasses lint or format
    MUST callers_thin: CLI and serve call these functions as thin adapters ; neither calls lint , parse , or format directly for write operations

Rule R24 [active $manager_apply]
  Given the validation pipeline must be generic over entity types
  Then {write_kind_dispatch} MUST map EntityKind to static WriteValidator slices with exhaustive matching
    MUST static_dispatch: the function returns &'static [&'static dyn WriteValidator] per EntityKind variant
    MUST exhaustive_match: the match has no wildcard arm ; adding a new EntityKind variant is a compile error until a validator slice is registered
    MUST spec_sub_dispatch: for EntityKind::Spec the function sub-dispatches on SpecKind to select constitution-specific or feature-specific write validators
    MUST mirrors_read_side: the naming convention (write_kind_dispatch , SPEC_WRITE_VALIDATORS , CONSTITUTION_WRITE_VALIDATORS) mirrors the read-side lint kind_dispatch pattern

Rule R25 [active $manager_apply]
  Given the pipeline must support multiple entity types
  Then {mutation_codec} MUST be a trait parameterized over E: Entity providing parse/format/rebuild wiring
    MUST file_path_method: a method returning the storage path for an entity given root and entity ID
    MUST serialize_method: a method converting the entity to canonical bytes (via the lang formatter for file-backed entities)
    MUST rebuild_method: a method rebuilding the Corpus from the root directory after a write
    MUST codec_in_manager: the trait and its implementations live in manager/ because they depend on lang parser and formatter

Rule R26 [active $manager_apply]
  Given apply() composes three validation phases plus persistence
  Then the {three_phase_pipeline} ordering MUST be fixed and the DryRun seam MUST exist at the error gate
    MUST phase_order: phase 1 OrgPolicy then phase 2 evolution constraints then phase 3 write_kind_dispatch plus business_rules ; the order is not configurable
    MUST accumulate_findings: findings from all three phases are accumulated before the error-severity gate
    MUST dry_run_seam: when dry_run is true , apply returns accumulated findings after the gate without calling transact
    MUST generic_over_entity: apply is parameterized over M: Manager and uses the Manager associated Entity type throughout

Rule R27 [active $manager_apply]
  Given the manager receives a header set operation via apply
  Then the header set pipeline MUST validate key and value before bytes land on disk
    MUST key_charset: any header key not matching `[a-z][a-z0-9-]*` MUST be rejected with a ValidationFailed error before any write occurs
    MUST value_no_newline: any header value containing a newline character MUST be rejected with a ValidationFailed error before any write occurs
    MUST reject_before_write: both validations run in the org-policy or business-rules phase so the error-severity gate blocks persistence

Rule R28 [active $manager_apply]
  Given the manager runs the pre-write lint step in the pipeline
  Then the lint step MUST run with the configured `line_width` from mast.toml
    MUST width_from_config: the pre-write lint MUST load the effective line_width from the active Config; passing 0 or a hard-coded default is not permitted
    MUST reject_over_budget: if the lint step reports a prose-line-too-wide error, the pipeline MUST reject the mutation before bytes land on disk
    MUST daemon_parity: the daemon write path and the direct CLI write path MUST both enforce width at write; they share the same manager pipeline

Rule R29.mask_apply_peer [active $manager_apply]
  Given the ADR-015 merge-mask write surface lands alongside the typed-Patch op path per docs/unified-write-dispatch-plan.md
  Then the {mask_applier} MUST be a peer of the typed-Patch patch_fn that shares the R23 validation-format-transact tail and runs {status_reconciliation} post-merge
    MUST peer_not_replacement:
      | the {mask_applier} is a SECOND producer of a SpecFile AST for the R23 shared_tail , NOT a second write path and NOT a replacement of patch_fn ; the typed Patch sum remains
      | the CLI op vocabulary and the internal apply target , and the mask applies as a direct AST merge whose result enters the same lint then format then transact tail
    MUST shared_tail:
      | the masked merge passes through the identical R23 shared tail as the other entry adapters -- per-file lint , canonical format , then one transact , all-or-nothing -- so a
      | valid field-set plus an illegal collection entry rolls back both ; no mask bypasses lint or format
    MUST single_owned_vocabulary:
      | the field vocabulary the {mask_applier} merges is single-sourced by {write_args_single_owned} (the maskable_field! registry , the write-side analogue of
      | catalog_args_single_owned) ; the mask input type and the applier are generated from the registry , and adding a maskable field without a registry line fails the build
    MUST status_reconciliation_post_merge:
      | after the field and collection merges the {mask_applier} runs {status_reconciliation} , calling maybe_flip_spec_status ONLY IF the mask did not explicitly Set the top-level
      | status field (ADR-015 section 4.3) ; an explicit status Set is authoritative and suppresses the auto-flip , and the flip is a named , visible step in the DryRun preview
    MUST error_gate_unchanged:
      | the mask path reuses the R12 error-severity gate and R11 fixed-phase ordering without modification ; this rule adds a producer , it does NOT alter the gate , the phase
      | order , or the barrier axis
