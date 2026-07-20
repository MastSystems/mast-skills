//! ADR-009 dependency-topology RATCHET for `mast-cli`.
//!
//! `build-topology` R5 (`allowed_cli_imports`) freezes the closed set of crates
//! the `mast-cli` crate MAY depend on. This test enforces that rule going
//! forward by a SOURCE-TEXT scan of `cli/Cargo.toml` (the same workspace-root
//! read pattern `doctor_catalog.rs` uses): every dependency name MUST be a
//! member of `ALLOWED_CLI_IMPORTS ∪ WORKSPACE_SHARED ∪ KNOWN_VIOLATIONS`.
//!
//! A NEW dependency that is neither allowed nor a grandfathered known-violation
//! FAILS the test — this freezes the dependency surface while the rest of
//! ADR-009 (the client slimming lanes) is executed.
//!
//! `KNOWN_VIOLATIONS` is the grandfathered set: deps that violate R5 today but
//! are tolerated until the ADR-009 lane that removes each one lands. It SHRINKS
//! as Lane B/C land; the goal state is an EMPTY `KNOWN_VIOLATIONS`. Each entry
//! carries a trailing-comment hint of the lane that retires it. The hygiene
//! asserts below ensure the list cannot silently overlap the allowlist or go
//! stale (an entry that is no longer a cli dep must be removed from the set).
//!
//! # ADR-009 A2 — generalized dependency-topology fitness function
//!
//! Beyond the cli ratchet, this file is the LIVE checker that `build-topology`
//! `@file=`-anchors (the original `internal/archtest/.../dep_graph.rs` enforcer
//! was deleted and the spec referenced it only in PROSE, so the linker never
//! flagged the dead reference and the client drifted into violation undetected
//! — ADR §5.2). It now also enforces the spec's "allowed importers" rules: for
//! each governed target crate it scans EVERY workspace member's
//! `[dependencies]` and asserts that the set of crates importing the target is
//! a subset of `build-topology`'s declared importer allowlist for that crate.
//! A NEW disallowed importer turns this test red.

use mast_lang_testutil::introspect_source;

/// `build-topology` R5 `allowed_cli_imports`: the closed allowlist of internal
/// crates `mast-cli` MAY depend on, names exactly as they appear in
/// `cli/Cargo.toml`, plus `clap`. The Rust stdlib is not a Cargo dep so it does
/// not appear here.
const ALLOWED_CLI_IMPORTS: &[&str] = &[
    "mast-lint",
    "mast-inspect",
    "mast-store",
    "mast-lang-parser",
    "mast-lang-debug",
    "mast-lang-ast",
    "mast-lang-layer-dispatch",
    "mast-index",
    "mast-config",
    "mast-internal-utils",
    "mast-internal-onboarding-core",
    // ADR-009 B1: `mast ci` is the spec-mandated local gate runner (env R6
    // bans justfiles and names `mast ci <gate>` a canonical entrypoint), so its
    // serde-only `mast-bench` perf-threshold crate is a legitimate client dep.
    "mast-bench",
    // ADR-009-A1 Phase 2: `graphql_client` is NO LONGER allowed. build-topology
    // v12 R5 forbids it — mast-cli is a pure in-process library; the
    // daemon-dispatch HTTP transport and the `--endpoint` flag are removed
    // (presentation-layer v3 read_dispatch executes every read in-process).
    "clap",
];

/// The small set of workspace-shared utility crates that `build-topology` R5
/// `imports.forbidden` explicitly carves out ("any third-party crate other than
/// {clap_lib} and the small set of workspace-shared utilities declared in
/// cli/Cargo.toml"). These are the `[workspace.dependencies]` allowlist members
/// (`serde`, `serde_json`, `thiserror`, `toml`) and are conventionally
/// permitted across crates.
const WORKSPACE_SHARED: &[&str] = &["serde", "serde_json", "thiserror", "toml"];

/// Grandfathered R5 violations — deps that are NOT in `allowed_cli_imports` and
/// are NOT workspace-shared, tolerated only until the ADR-009 lane noted in each
/// trailing comment removes them from `cli/Cargo.toml`. Goal state: EMPTY.
// ADR-009-A1 Phase 2 removed the last residual: `graphql_client` (the prior
// `--endpoint` HTTP transport) is deleted from `cli/Cargo.toml`, so it is no
// longer allowlisted NOR grandfathered. No violations remain.
const KNOWN_VIOLATIONS: &[&str] = &[];

/// build-topology v12 R5 (ADR-009-A1 Phase 2): `mast-cli` is a pure in-process
/// library and MUST NOT depend on the third-party `graphql_client` crate. The
/// daemon-dispatch HTTP transport and the `--endpoint` flag are removed. This
/// pins the negative: `graphql_client` is gone from `cli/Cargo.toml`.
#[test]
fn cli_does_not_depend_on_graphql_client() {
    let Some(src) = cli_cargo_toml() else { return };
    let deps = cli_dependency_names(&src);
    assert!(
        !deps.iter().any(|d| d == "graphql_client"),
        "mast-cli must NOT depend on graphql_client (build-topology v12 R5 \
         forbids it — reads execute in-process, no --endpoint daemon dispatch); \
         found it in cli/Cargo.toml deps: {deps:?}"
    );
}

/// `cli/Cargo.toml` source text, or `None` when the checkout is not mounted
/// (hermetic bazel sandbox) -- callers skip in that case.
fn cli_cargo_toml() -> Option<String> {
    introspect_source("cli/Cargo.toml")
}

/// `cli`-specialized wrapper preserving the A1 call site. See
/// [`dependency_names`] for the generalized (any-crate) scanner.
fn cli_dependency_names(src: &str) -> Vec<String> {
    dependency_names(src)
}

/// Extract dependency NAMES from the `[dependencies]` table of any
/// `Cargo.toml` source.
///
/// Dependency-free line scan: we collect the key before `=` for `name = ...`
/// rows, and the `x` in `[dependencies.x]` sub-table headers, between the
/// `[dependencies]` header and the next top-level `[section]`. `[dev-dependencies]`
/// and other tables are excluded.
fn dependency_names(src: &str) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    let mut in_deps = false;
    for raw in src.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix('[') {
            // A table header. `[dependencies]` enters the section;
            // `[dependencies.x]` is a sub-table whose `x` is a dep name;
            // anything else exits the section.
            let header = rest.trim_end_matches(']');
            if header == "dependencies" {
                in_deps = true;
            } else if let Some(sub) = header.strip_prefix("dependencies.") {
                // `[dependencies.x]` declares dep `x` and (re-)enters the table.
                in_deps = true;
                names.push(sub.trim().to_string());
            } else {
                in_deps = false;
            }
            continue;
        }
        if in_deps {
            if let Some((key, _)) = line.split_once('=') {
                // Dotted keys like `clap.workspace = true` name dep `clap`; take
                // the first segment. Strip optional quotes around the key.
                let name = key
                    .trim()
                    .split('.')
                    .next()
                    .unwrap_or("")
                    .trim()
                    .trim_matches('"');
                if !name.is_empty() {
                    names.push(name.to_string());
                }
            }
        }
    }
    names.sort();
    names.dedup();
    names
}

/// ADR-009 ratchet: every `mast-cli` dependency MUST be in
/// `ALLOWED_CLI_IMPORTS ∪ WORKSPACE_SHARED ∪ KNOWN_VIOLATIONS`. A new dep that is
/// none of these FAILS, freezing the dependency surface (`build-topology` R5).
#[test]
fn cli_dependencies_obey_build_topology_r5() {
    let Some(src) = cli_cargo_toml() else { return };
    let deps = cli_dependency_names(&src);
    assert!(
        !deps.is_empty(),
        "expected at least one [dependencies] entry in cli/Cargo.toml"
    );

    for dep in &deps {
        let allowed = ALLOWED_CLI_IMPORTS.contains(&dep.as_str())
            || WORKSPACE_SHARED.contains(&dep.as_str())
            || KNOWN_VIOLATIONS.contains(&dep.as_str());
        assert!(
            allowed,
            "new mast-cli dependency `{dep}` violates build-topology R5 \
             allowed_cli_imports; add it to the allowlist via a build-topology \
             amendment, or it does not belong in the client (see ADR-009)."
        );
    }
}

/// Hygiene: `KNOWN_VIOLATIONS` must not overlap the allowlist — a grandfathered
/// entry that is actually allowed is a contradiction.
#[test]
fn known_violations_do_not_overlap_allowlist() {
    for v in KNOWN_VIOLATIONS {
        assert!(
            !ALLOWED_CLI_IMPORTS.contains(v),
            "KNOWN_VIOLATIONS entry `{v}` is ALSO in ALLOWED_CLI_IMPORTS; \
             remove it from the grandfathered set."
        );
        assert!(
            !WORKSPACE_SHARED.contains(v),
            "KNOWN_VIOLATIONS entry `{v}` is ALSO in WORKSPACE_SHARED; \
             remove it from the grandfathered set."
        );
    }
}

/// Hygiene: every `KNOWN_VIOLATIONS` entry must STILL be a real cli dep, so the
/// frozen set cannot go stale. When an ADR-009 lane removes a dep from
/// `cli/Cargo.toml`, this nudges removing it from `KNOWN_VIOLATIONS` (goal:
/// empty set).
#[test]
fn known_violations_are_still_cli_deps() {
    let Some(src) = cli_cargo_toml() else { return };
    let deps = cli_dependency_names(&src);
    let mut stale: Vec<&str> = Vec::new();
    for v in KNOWN_VIOLATIONS {
        if !deps.iter().any(|d| d == v) {
            stale.push(v);
        }
    }
    assert!(
        stale.is_empty(),
        "stale KNOWN_VIOLATIONS entries no longer present in cli/Cargo.toml \
         (an ADR-009 lane removed them — delete from the frozen set): {stale:?}"
    );
}

// ---------------------------------------------------------------------------
// ADR-009 A2 — generalized importer-set fitness function over build-topology's
// `allowed_*_importers` allowlists. For each governed target crate we walk
// every workspace member's [dependencies] and assert the actual importer set is
// a subset of the spec's declared allowlist. Same dependency-free Cargo.toml
// line-scan as the cli ratchet above.
// ---------------------------------------------------------------------------

/// One governed "allowed importers" rule from `build-topology`.
struct ImporterRule {
    /// The Cargo package name of the target crate whose importers are governed.
    target: &'static str,
    /// `build-topology` Define naming the rule (for failure messages).
    define: &'static str,
    /// The closed set of package names that MAY depend on `target`. A workspace
    /// member outside this set that declares a dependency on `target` fails.
    allowed_importers: &'static [&'static str],
}

/// `build-topology`'s `allowed_*_importers` Defines, transcribed as closed
/// allowlists. Each entry mirrors the spec Define exactly (build-topology v14
/// reconciled the prior post-split drift additively), so the test is a faithful
/// subset check that turns red on a NEW disallowed importer.
const IMPORTER_RULES: &[ImporterRule] = &[
    // I5 / R12 `allowed_lint_types_importers`: build-topology v14 lists
    // mast-lint, mast-store, mast-inspect (v1) plus mast-manager, mast-manager-core
    // (per manager-layer `allowed_manager_imports`) and mast-store-export (the
    // store export crate) as the v14 additive amendment. This list mirrors that
    // Define exactly — no drift remains.
    ImporterRule {
        target: "mast-lint-export",
        define: "allowed_lint_types_importers",
        allowed_importers: &[
            "mast-lint",
            "mast-store",
            "mast-inspect",
            "mast-manager",
            "mast-manager-core",
            "mast-store-export",
        ],
    },
    // I3 / R8 `allowed_graph_core_importers`: build-topology v13 amended this
    // Define additively — mast-store (v1) plus mast-schema-export, mast-schema-read
    // (post P2-T1/T2 crate split), and mast-store-export. The pre-split monolith
    // (mast-schema) no longer imports graph-core directly, so the facade is not an
    // importer. This list mirrors the spec Define exactly — no drift remains.
    ImporterRule {
        target: "mast-internal-graph-core",
        define: "allowed_graph_core_importers",
        allowed_importers: &[
            "mast-store",
            "mast-schema-export",
            "mast-schema-read",
            "mast-store-export",
        ],
    },
    // I4 / R2 `allowed_layer_dispatch_importers`: spec names mast-cli ONLY in
    // v1. The cmd/converter crate (mast-converter) was the prior direct importer
    // but was deleted when the mast/2->mast/3 migration completed; the allowlist
    // now matches the v1 Define exactly.
    ImporterRule {
        target: "mast-lang-layer-dispatch",
        define: "allowed_layer_dispatch_importers",
        allowed_importers: &["mast-cli"],
    },
];

/// Root workspace manifest source text, or `None` when the checkout is not
/// mounted (hermetic bazel sandbox).
fn root_cargo_toml() -> Option<String> {
    introspect_source("Cargo.toml")
}

/// Extract the workspace-relative member directories from the root
/// `Cargo.toml`'s `[workspace] members = [ ... ]` array. Dependency-free line
/// scan: between the `members = [` line and the closing `]`, each quoted token
/// is a member path.
fn workspace_member_dirs(src: &str) -> Vec<String> {
    let mut dirs: Vec<String> = Vec::new();
    let mut in_members = false;
    for raw in src.lines() {
        let line = raw.trim();
        if line.starts_with('#') {
            continue;
        }
        if !in_members {
            if line.starts_with("members") && line.contains('[') {
                in_members = true;
                // `members = ["a", "b"]` may close on the same line.
                if line.contains(']') {
                    collect_quoted(line, &mut dirs);
                    in_members = false;
                }
            }
            continue;
        }
        collect_quoted(line, &mut dirs);
        if line.contains(']') {
            in_members = false;
        }
    }
    dirs
}

/// Push every double-quoted token on `line` into `out`.
fn collect_quoted(line: &str, out: &mut Vec<String>) {
    let mut rest = line;
    while let Some(open) = rest.find('"') {
        let after = &rest[open + 1..];
        if let Some(close) = after.find('"') {
            out.push(after[..close].to_string());
            rest = &after[close + 1..];
        } else {
            break;
        }
    }
}

/// Read the `[package] name` of a member crate from its `Cargo.toml` source.
fn package_name(src: &str) -> Option<String> {
    let mut in_package = false;
    for raw in src.lines() {
        let line = raw.trim();
        if let Some(rest) = line.strip_prefix('[') {
            in_package = rest.trim_end_matches(']') == "package";
            continue;
        }
        if in_package {
            if let Some((key, val)) = line.split_once('=') {
                if key.trim() == "name" {
                    return Some(val.trim().trim_matches('"').to_string());
                }
            }
        }
    }
    None
}

/// `(package_name, [dependency names])` for every workspace member crate, or
/// `None` when the root manifest is not mounted (hermetic bazel sandbox) so the
/// caller skips. Each member manifest is read through the same loader; a member
/// that is absent is skipped individually.
fn workspace_crates() -> Option<Vec<(String, Vec<String>)>> {
    let root_src = root_cargo_toml()?;
    let mut out: Vec<(String, Vec<String>)> = Vec::new();
    for dir in workspace_member_dirs(&root_src) {
        let Some(src) = introspect_source(&format!("{dir}/Cargo.toml")) else {
            continue;
        };
        let Some(name) = package_name(&src) else {
            continue;
        };
        out.push((name, dependency_names(&src)));
    }
    Some(out)
}

/// ADR-009 A2 generalized fitness function: for each governed target in
/// `IMPORTER_RULES`, the set of workspace crates depending on it MUST be a
/// subset of the spec's declared importer allowlist. A NEW disallowed importer
/// FAILS, naming the offending crate and the `build-topology` Define.
#[test]
fn workspace_importers_obey_build_topology_allowlists() {
    let Some(crates) = workspace_crates() else {
        return;
    };
    assert!(
        crates.len() > 10,
        "expected to scan the full workspace; only found {} member crates — \
         the member-list scan likely broke",
        crates.len()
    );

    for rule in IMPORTER_RULES {
        // Sanity: the target itself is a real workspace crate.
        assert!(
            crates.iter().any(|(name, _)| name == rule.target),
            "build-topology target `{}` ({}) is not a workspace member — \
             the allowlist is stale",
            rule.target,
            rule.define
        );

        let mut violators: Vec<&str> = Vec::new();
        for (name, deps) in &crates {
            if name == rule.target {
                continue; // a crate may not import itself
            }
            if deps.iter().any(|d| d == rule.target)
                && !rule.allowed_importers.contains(&name.as_str())
            {
                violators.push(name);
            }
        }
        violators.sort();
        assert!(
            violators.is_empty(),
            "crate(s) {violators:?} import `{}` but are NOT in build-topology \
             {} ; add to the spec's allowed-importers set via a build-topology \
             amendment, or remove the dependency (ADR-009 A2 topology fitness)",
            rule.target,
            rule.define
        );
    }
}

/// Hygiene: every `IMPORTER_RULES` target is a real workspace crate AND every
/// declared allowed-importer is also a real crate, so the allowlists cannot
/// silently rot (a renamed/deleted crate must be updated here).
#[test]
fn importer_rules_reference_live_crates() {
    let Some(crates) = workspace_crates() else {
        return;
    };
    let names: Vec<String> = crates.into_iter().map(|(n, _)| n).collect();
    for rule in IMPORTER_RULES {
        assert!(
            names.iter().any(|n| n == rule.target),
            "IMPORTER_RULES target `{}` ({}) is not a live workspace crate",
            rule.target,
            rule.define
        );
        for imp in rule.allowed_importers {
            assert!(
                names.iter().any(|n| n == imp),
                "allowed importer `{imp}` for `{}` ({}) is not a live workspace \
                 crate — the allowlist is stale",
                rule.target,
                rule.define
            );
        }
    }
}

// ---------------------------------------------------------------------------
// HARD-4 / RT-2a / P2-T5 — Schema-crate CQRS fence (positive archtest)
//
// The schema crate split mandates a hard CQRS boundary:
//
//   • `mast-schema-read`   — ZERO direct `mast-manager*` deps (query side)
//   • `mast-schema-export` — ZERO direct `mast-manager*` deps (shared types)
//   • `mast-schema-write`  — EXACTLY one manager edge: `mast-manager-core`
//                            (NOT the full `mast-manager` facade)
//   • `mast-schema`        — ZERO DIRECT `mast-manager*` deps
//                            (reaches manager only transitively via `-write`)
//
// Previously enforced only by Bazel visibility + the graph-core allowlist
// above; this is the missing POSITIVE Rust archtest mandated by RT-2a.
// ---------------------------------------------------------------------------

/// Returns the direct dependency names for a specific workspace-relative
/// crate path (e.g. `"schema/read"`), or `None` when the manifest is absent.
fn schema_crate_deps(workspace_rel_dir: &str) -> Option<Vec<String>> {
    let src = introspect_source(&format!("{workspace_rel_dir}/Cargo.toml"))?;
    Some(dependency_names(&src))
}

/// Returns `true` if `dep_name` matches the `mast-manager*` prefix.
fn is_manager_dep(dep_name: &str) -> bool {
    dep_name.starts_with("mast-manager")
}

/// schema/read/Cargo.toml — the query side of the CQRS split MUST have ZERO
/// direct `mast-manager*` dependencies. Adding a manager dep here collapses
/// the CQRS boundary and allows writes to be triggered from the read path
/// (projection-schema RT-2a, P2-T5).
#[test]
fn schema_read_has_no_manager_deps() {
    let Some(deps) = schema_crate_deps("schema/read") else {
        return;
    };
    let manager_deps: Vec<&str> = deps
        .iter()
        .filter(|d| is_manager_dep(d))
        .map(String::as_str)
        .collect();
    assert!(
        manager_deps.is_empty(),
        "mast-schema-read MUST NOT depend on any mast-manager* crate \
         (projection-schema RT-2a / CQRS fence); found: {manager_deps:?}. \
         Read-path types must not gain write-side access — add the \
         dependency to mast-schema-write instead."
    );
}

/// schema/export/Cargo.toml — the shared-types crate MUST have ZERO direct
/// `mast-manager*` dependencies (same CQRS fence; projection-schema RT-2a).
#[test]
fn schema_export_has_no_manager_deps() {
    let Some(deps) = schema_crate_deps("schema/export") else {
        return;
    };
    let manager_deps: Vec<&str> = deps
        .iter()
        .filter(|d| is_manager_dep(d))
        .map(String::as_str)
        .collect();
    assert!(
        manager_deps.is_empty(),
        "mast-schema-export MUST NOT depend on any mast-manager* crate \
         (projection-schema RT-2a / CQRS fence); found: {manager_deps:?}. \
         Export types are shared across the CQRS split; manager access \
         must not be smuggled in via the shared-types crate."
    );
}

/// schema/write/Cargo.toml — the mutation side MUST have EXACTLY one manager
/// edge (`mast-manager-core`) and MUST NOT depend on the full `mast-manager`
/// facade (projection-schema RT-2a / P2-T5).
///
/// • At least one `mast-manager-core` dep ensures the write side has the
///   manager access it needs.
/// • No `mast-manager` dep ensures the facade is not re-introduced,
///   which would pull in the full manager surface and break the split.
#[test]
fn schema_write_has_exactly_manager_core_dep() {
    let Some(deps) = schema_crate_deps("schema/write") else {
        return;
    };
    let manager_deps: Vec<&str> = deps
        .iter()
        .filter(|d| is_manager_dep(d))
        .map(String::as_str)
        .collect();

    // POSITIVE: must contain exactly `mast-manager-core`.
    assert!(
        manager_deps.contains(&"mast-manager-core"),
        "mast-schema-write MUST depend on `mast-manager-core` \
         (projection-schema RT-2a / CQRS fence); the mutation resolvers \
         require manager access, but none was found: {manager_deps:?}"
    );

    // NEGATIVE: must NOT contain the full `mast-manager` facade.
    assert!(
        !manager_deps.contains(&"mast-manager"),
        "mast-schema-write MUST NOT depend on the full `mast-manager` \
         facade (projection-schema RT-2a / CQRS fence); only \
         `mast-manager-core` is allowed. Found: {manager_deps:?}"
    );

    // EXACT COUNT: exactly one manager edge total.
    assert_eq!(
        manager_deps.len(),
        1,
        "mast-schema-write MUST have EXACTLY one mast-manager* dep \
         (`mast-manager-core`); found {}: {manager_deps:?}",
        manager_deps.len()
    );
}

/// schema/Cargo.toml (the facade) MUST have ZERO direct `mast-manager*`
/// dependencies. The facade reaches manager capability only transitively
/// through `mast-schema-write` — never directly. A direct manager dep here
/// would bypass the CQRS split entirely (projection-schema RT-2a / P2-T5).
#[test]
fn schema_facade_has_no_direct_manager_deps() {
    let Some(deps) = schema_crate_deps("schema") else {
        return;
    };
    let manager_deps: Vec<&str> = deps
        .iter()
        .filter(|d| is_manager_dep(d))
        .map(String::as_str)
        .collect();
    assert!(
        manager_deps.is_empty(),
        "mast-schema (facade) MUST NOT have any DIRECT mast-manager* dep \
         (projection-schema RT-2a / CQRS fence); found: {manager_deps:?}. \
         Manager access is reached only transitively via mast-schema-write — \
         a direct edge collapses the CQRS boundary."
    );
}

/// Hygiene: all four schema crates (`mast-schema`, `mast-schema-read`,
/// `mast-schema-export`, `mast-schema-write`) are live workspace members,
/// so these tests cannot silently no-op on a renamed or deleted crate.
#[test]
fn schema_split_crates_are_live_workspace_members() {
    let Some(crates) = workspace_crates() else {
        return;
    };
    let names: Vec<String> = crates.into_iter().map(|(n, _)| n).collect();
    for expected in &[
        "mast-schema",
        "mast-schema-read",
        "mast-schema-export",
        "mast-schema-write",
    ] {
        assert!(
            names.iter().any(|n| n == expected),
            "schema CQRS archtest: expected workspace member `{expected}` \
             is not present — update the HARD-4 tests if the crate was \
             renamed or restructured (projection-schema RT-2a / P2-T5)"
        );
    }
}
