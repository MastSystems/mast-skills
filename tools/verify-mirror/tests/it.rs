//! Tests for the pure verify-mirror checks (TDD oracle for the bash port).

use mast_tools_verify_mirror as v;

fn s(items: &[&str]) -> Vec<String> {
    items.iter().map(|x| x.to_string()).collect()
}

#[test]
fn pin_epoch_known_anchors() {
    assert_eq!(v::parse_pin_epoch("1970-01-01T00:00:00Z").unwrap(), 0);
    assert_eq!(v::parse_pin_epoch("1970-01-02T00:00:00Z").unwrap(), 86_400);
    assert_eq!(v::parse_pin_epoch("1970-01-01T01:00:00Z").unwrap(), 3_600);
    // Well-known: 2000-01-01T00:00:00Z.
    assert_eq!(
        v::parse_pin_epoch("2000-01-01T00:00:00Z").unwrap(),
        946_684_800
    );
}

#[test]
fn pin_epoch_rejects_garbage() {
    assert!(v::parse_pin_epoch("not-a-date").is_err());
    assert!(v::parse_pin_epoch("2026-13-01T00:00:00Z").is_err());
}

#[test]
fn forbidden_paths_match_real_patterns() {
    let patterns =
        "# comment\n^docs/\n^ci/\n^\\.github/\n^\\.claude/\n^copy\\.bara\\.sky$\n^CHANGELOG\\.md$   # inline note\n";
    let files = s(&[
        "plugins/mast/skills/spec/SKILL.md",
        "docs/open-source-mirror-v2-design.md",
        "ci/mirror/config.env",
        ".github/workflows/public-mirror.yml",
        ".claude/settings.json",
        ".claude-plugin/marketplace.json",
        "copy.bara.sky",
        "CHANGELOG.md",
        "cli/src/main.rs",
        "README.md",
    ]);
    let hits = v::forbidden_path_hits(&files, patterns).unwrap();
    // Every leaky file caught; shipped files (SKILL.md, source, manifests) not.
    assert!(hits.iter().any(|h| h.contains("docs/open-source")));
    assert!(hits.iter().any(|h| h.contains("ci/mirror/config.env")));
    assert!(hits.iter().any(|h| h.contains(".github/workflows")));
    assert!(hits.iter().any(|h| h.contains(".claude/settings.json")));
    assert!(hits.iter().any(|h| h.contains("copy.bara.sky")));
    assert!(hits.iter().any(|h| h.contains("CHANGELOG.md")));
    assert!(!hits.iter().any(|h| h.contains("SKILL.md")));
    assert!(!hits.iter().any(|h| h.contains("cli/src/main.rs")));
    assert!(!hits.iter().any(|h| h.contains(".claude-plugin/")));
    assert!(!hits.iter().any(|h| h.contains("README.md")));
}

#[test]
fn forbidden_paths_anchors_are_respected() {
    // ^cfg/ must NOT match a nested cfg/, and \.rs$ must not match mid-path.
    let files = s(&["x/cfg/foo", "notes.rstxt"]);
    let hits = v::forbidden_path_hits(&files, "^cfg/\n\\.rs$\n").unwrap();
    assert!(hits.is_empty(), "got {hits:?}");
}

#[test]
fn forbidden_paths_exempt_examples() {
    // examples/ is intentional public teaching content. The live ban list no
    // longer contains spec-extension patterns (specs ship now), but the
    // exempt-prefix mechanism stays as belt-and-braces: a future ban can never
    // silently block the example corpus.
    let files = s(&[
        "examples/ledger/specs/transfer-funds.mspec",
        "examples/ledger/docs/notes.md",
        "docs/private-plan.md",
    ]);
    let hits = v::forbidden_path_hits(&files, "\\.mspec$\ndocs/\n").unwrap();
    assert!(
        hits.iter().any(|h| h.contains("docs/private-plan.md")),
        "top-level docs must stay blocked"
    );
    assert!(
        !hits.iter().any(|h| h.contains("examples/")),
        "examples must be exempt, got {hits:?}"
    );
}

#[test]
fn forbidden_paths_exempt_exact_docs_carveout() {
    // The four clean docs/ files shipped context links point at ship; every
    // other docs/ path stays behind the ^docs/ ban.
    let files = s(&[
        "docs/TYPE_SYSTEMS_REFLEXES.md",
        "docs/TECH_DEBT.md",
        "docs/adrs/001-three-phase-linker.md",
        "docs/web-frontend-design.md",
        "docs/open-source-mirror-v2-design.md",
        "docs/adrs/002-anything-else.md",
    ]);
    let hits = v::forbidden_path_hits(&files, "^docs/\n").unwrap();
    assert_eq!(hits.len(), 2, "got {hits:?}");
    assert!(hits.iter().any(|h| h.contains("open-source-mirror")));
    assert!(hits.iter().any(|h| h.contains("002-anything-else")));
}

#[test]
fn real_forbidden_paths_allow_the_source_tree() {
    // Exercise the COMMITTED ban list against representative shipped paths.
    // Under `cargo test` the file sits two levels up from the crate; bazel's
    // hermetic runner does not stage it, so the test no-ops there (the pattern
    // semantics are covered by the inline tests above either way).
    let Ok(dir) = std::env::var("CARGO_MANIFEST_DIR") else {
        return;
    };
    let path = std::path::Path::new(&dir).join("../../ci/mirror/forbidden-paths.txt");
    let Ok(patterns) = std::fs::read_to_string(path) else {
        return;
    };
    let shipped = s(&[
        "cli/src/main.rs",
        "lang/parser/src/lib.rs",
        "Cargo.toml",
        "Cargo.lock",
        "BUILD.bazel",
        "MODULE.bazel",
        ".bazelrc",
        "specs/core.mspec",
        "web/src/App.tsx",
        "AGENTS.md",
        "lang/AGENTS.md",
        "bin/mast",
        ".mast-version",
        ".mastignore",
        ".claude-plugin/marketplace.json",
        "docs/TYPE_SYSTEMS_REFLEXES.md",
        "docs/TECH_DEBT.md",
        "docs/adrs/001-three-phase-linker.md",
        "docs/web-frontend-design.md",
    ]);
    let hits = v::forbidden_path_hits(&shipped, &patterns).unwrap();
    assert!(
        hits.is_empty(),
        "shipped paths must not be banned: {hits:?}"
    );

    let private = s(&[
        "docs/open-source-mirror-v2-design.md",
        "ci/mirror/config.env",
        ".github/workflows/public-mirror.yml",
        "copy.bara.sky",
        "cloudbuild.yaml",
        ".claude/settings.json",
        ".mcp.json",
        ".mast/state.json",
        "CHANGELOG.md",
        "release-please-config.json",
        ".release-please-manifest.json",
        ".dockerignore",
        ".gcloudignore",
    ]);
    let hits = v::forbidden_path_hits(&private, &patterns).unwrap();
    for f in &private {
        assert!(
            hits.iter().any(|h| h.contains(f.as_str())),
            "private path {f} must be banned, got {hits:?}"
        );
    }
}

#[test]
fn forbidden_paths_bad_regex_errors() {
    assert!(v::forbidden_path_hits(&s(&["a"]), "(unclosed\n").is_err());
}

#[test]
fn top_level_allowlist() {
    let ok = s(&[
        // plugin + marketplace surface (unchanged)
        ".claude-plugin/marketplace.json",
        ".copilot-plugin/marketplace.json",
        "plugins/mast/x",
        "examples/ledger/specs/transfer-funds.mspec",
        "README.md",
        "LICENSE",
        // source scope: workspace crates, specs, web, context, build files
        "cli/src/main.rs",
        "lang/parser/src/lib.rs",
        "internal/utils/src/lib.rs",
        "specs/core.mspec",
        "web/src/App.tsx",
        "docs/TYPE_SYSTEMS_REFLEXES.md",
        "bin/mast",
        "Cargo.toml",
        "Cargo.lock",
        "BUILD.bazel",
        "MODULE.bazel",
        "MODULE.bazel.lock",
        ".bazelrc",
        ".bazelversion",
        ".bazelignore",
        "deny.toml",
        "mise.toml",
        "lefthook.yml",
        "mast.toml",
        "mspec.schema",
        "schema.graphql",
        ".mastignore",
        ".mast-version",
        "AGENTS.md",
        "CLAUDE.md",
        "PRINCIPLES.md",
        "CONTRIBUTING.md",
        ".gitattributes",
        ".gitignore",
    ]);
    assert!(v::unexpected_top_level(&ok).is_empty());

    let bad = v::unexpected_top_level(&s(&[
        "target/debug/mast",
        "secrets/key.pem",
        "plugins/mast/x",
    ]));
    assert_eq!(bad.len(), 2, "got {bad:?}");
    assert!(bad.iter().any(|b| b.contains("target")));
    assert!(bad.iter().any(|b| b.contains("secrets")));
}

#[test]
fn workspace_members_must_all_ship() {
    let manifest = "[workspace]\nmembers = [\"cli\", \"lang/parser\", \"tools/verify-mirror\"]\n";
    let complete = s(&[
        "Cargo.toml",
        "cli/Cargo.toml",
        "cli/src/main.rs",
        "lang/parser/Cargo.toml",
        "tools/verify-mirror/Cargo.toml",
    ]);
    assert!(v::workspace_member_violations(manifest, &complete).is_empty());

    // A member whose manifest is missing from the mirror is an error.
    let missing = s(&[
        "Cargo.toml",
        "cli/Cargo.toml",
        "tools/verify-mirror/Cargo.toml",
    ]);
    let viol = v::workspace_member_violations(manifest, &missing);
    assert_eq!(viol.len(), 1, "got {viol:?}");
    assert!(viol[0].contains("lang/parser"));
}

#[test]
fn workspace_members_bad_manifest() {
    assert!(!v::workspace_member_violations("not [[ toml", &[]).is_empty());
    assert!(!v::workspace_member_violations("[package]\nname = \"x\"\n", &[]).is_empty());
}

#[test]
fn required_root_files_presence() {
    let full = s(&[
        "MODULE.bazel",
        "BUILD.bazel",
        ".bazelrc",
        ".bazelversion",
        "Cargo.lock",
        "schema.graphql",
        "cli/src/main.rs",
    ]);
    assert!(v::missing_required_files(&full).is_empty());

    let partial = s(&["BUILD.bazel", ".bazelrc", ".bazelversion", "Cargo.lock"]);
    let viol = v::missing_required_files(&partial);
    assert_eq!(viol.len(), 2, "got {viol:?}");
    assert!(viol.iter().any(|m| m.contains("MODULE.bazel")));
    assert!(viol.iter().any(|m| m.contains("schema.graphql")));
}

#[test]
fn readme_repoint_both_casings() {
    let src_slug = "MastSystems/mast-skills";
    let dst_slug = "MastSystems/mast-skills";
    let source = "release at MastSystems/mast-skills\nmarketplace add mastsystems/mast-skills\n";
    let mirrored = "release at MastSystems/mast-skills\nmarketplace add mastsystems/mast-skills\n";
    assert!(v::readme_repoint_violations(mirrored, source, src_slug, dst_slug).is_empty());

    // Drift beyond the repoint fails.
    let drifted = "release at MastSystems/mast-skills\nEXTRA LINE\n";
    assert!(!v::readme_repoint_violations(drifted, source, src_slug, dst_slug).is_empty());

    // A README that never got repointed fails too.
    assert!(!v::readme_repoint_violations(source, source, src_slug, dst_slug).is_empty());
}

#[test]
fn identity_must_be_anonymous() {
    let anon = ("Mast Mirror Bot", "mirror@users.noreply.github.com");
    assert!(v::identity_violations(anon.0, anon.1, anon.0, anon.1, anon.0, anon.1).is_empty());

    let bad = v::identity_violations(
        "Real Person",
        "real@corp.com",
        anon.0,
        anon.1,
        anon.0,
        anon.1,
    );
    assert_eq!(bad.len(), 2); // author name + author email
}

#[test]
fn dates_must_be_pinned() {
    assert!(v::date_violations(100, 100, 100).is_empty());
    assert_eq!(v::date_violations(101, 100, 100).len(), 1);
    assert_eq!(v::date_violations(101, 102, 100).len(), 2);
}

#[test]
fn forbidden_strings_case_insensitive() {
    let needles = s(&["John Doe", "Secret Corp"]);
    assert!(v::forbidden_string_hits("clean tree", "clean log", &needles).is_empty());
    assert_eq!(
        v::forbidden_string_hits("authored by john doe", "log", &needles).len(),
        1
    );
    assert_eq!(
        v::forbidden_string_hits("tree", "at SECRET CORP", &needles).len(),
        1
    );
}

#[test]
fn json_validity() {
    assert!(v::json_valid("{\"a\": 1}"));
    assert!(!v::json_valid("{not json"));
}

#[test]
fn shim_repoint_ok_and_drift() {
    let src = "#!/bin/sh\nREPO=\"MastSystems/mast-skills\"\necho hi\n";
    let plugin = "#!/bin/sh\nREPO=\"MastSystems/mast-skills\"\necho hi\n";
    assert!(v::shim_repoint_violations(
        plugin,
        src,
        "MastSystems/mast-skills",
        "MastSystems/mast-skills"
    )
    .is_empty());

    // Plugin not repointed to the public mirror.
    let not_repointed = src;
    assert!(!v::shim_repoint_violations(
        not_repointed,
        src,
        "MastSystems/mast-skills",
        "MastSystems/mast-skills"
    )
    .is_empty());

    // Plugin drifts beyond the repoint.
    let drifted = "#!/bin/sh\nREPO=\"MastSystems/mast-skills\"\necho DIFFERENT\n";
    assert!(!v::shim_repoint_violations(
        drifted,
        src,
        "MastSystems/mast-skills",
        "MastSystems/mast-skills"
    )
    .is_empty());
}

#[test]
fn pins_match_modulo_whitespace() {
    assert!(v::pins_match("v1.2.3\n", "  v1.2.3 "));
    assert!(!v::pins_match("v1.2.3", "v1.2.4"));
}

#[test]
fn parse_env_basic() {
    let input = "# This is a comment\n\
        MIRROR_ANON_NAME=Mast Mirror Bot\n\
        MIRROR_ANON_EMAIL=mirror@users.noreply.github.com\n\
        \n\
        MIRROR_ASSET_FLOOR=12\n\
        MIRROR_ANON=Mast Mirror Bot <mirror@users.noreply.github.com>\n";
    let map = v::parse_env(input);
    assert_eq!(
        map.get("MIRROR_ANON_NAME").map(|s| s.as_str()),
        Some("Mast Mirror Bot")
    );
    assert_eq!(
        map.get("MIRROR_ANON_EMAIL").map(|s| s.as_str()),
        Some("mirror@users.noreply.github.com"),
    );
    assert_eq!(
        map.get("MIRROR_ASSET_FLOOR").map(|s| s.as_str()),
        Some("12")
    );
    // Value containing spaces and angle brackets is kept verbatim
    assert_eq!(
        map.get("MIRROR_ANON").map(|s| s.as_str()),
        Some("Mast Mirror Bot <mirror@users.noreply.github.com>"),
    );
    // Comment line is not a key
    assert!(!map.contains_key("# This is a comment"));
    // Blank lines produce no entries
    assert_eq!(map.len(), 4);
}
