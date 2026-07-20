//! Pure functional core for the public-mirror anonymization + integrity gate.
//!
//! Every function here is a total, side-effect-free check over in-memory data:
//! file lists, commit metadata, file contents. The imperative shell (`main.rs`)
//! gathers those inputs by running copybara/git and reading files, then calls
//! these to decide pass/fail. Keeping the checks pure makes them unit-testable
//! without a git tree or copybara binary -- see `tests/it.rs`.
//!
//! Mirrors the invariants of the retired `ci/mirror/verify-mirror.sh`.

use std::collections::BTreeSet;

/// Skills the mirrored plugin MUST ship (invariant 9).
pub const REQUIRED_SKILLS: &[&str] = &[
    "spec", "orient", "start", "mine", "check", "dag-plan", "guide",
];

/// Subagents the mirrored plugin MUST ship (invariant 9).
pub const REQUIRED_AGENTS: &[&str] = &[
    "spec-author",
    "spec-explorer",
    "spec-refactor",
    "spec-red-team",
];

/// Top-level entries allowed in the mirror (invariant 2): the full Rust
/// workspace, specs/, web/, the plugin + marketplace manifests, and the
/// agent-context files. `docs` is allowed at top level ONLY because of the
/// `EXEMPT_EXACT` carve-out -- the `^docs/` forbidden-path ban plus that exact
/// list is what narrows it to the four shipped files.
pub const ALLOWED_TOP_LEVEL: &[&str] = &[
    // directories
    ".claude-plugin",
    ".copilot-plugin",
    "bench",
    "bin",
    "cfg",
    "cli",
    "cmd",
    "docs",
    "editors",
    "examples",
    "executor",
    "grammar",
    "index",
    "inspect",
    "internal",
    "lang",
    "lint",
    "lsp",
    "manager",
    "parity",
    "persist",
    "plugins",
    "schema",
    "serve",
    "specs",
    "store",
    "testbed",
    "tools",
    "web",
    // files
    ".bazelignore",
    ".bazelrc",
    ".bazelversion",
    ".gitattributes",
    ".gitignore",
    ".mast-version",
    ".mastignore",
    "AGENTS.md",
    "BUILD.bazel",
    "CLAUDE.md",
    "CONTRIBUTING.md",
    "Cargo.lock",
    "Cargo.toml",
    "LICENSE",
    "MODULE.bazel",
    "MODULE.bazel.lock",
    "PRINCIPLES.md",
    "README.md",
    "deny.toml",
    "lefthook.yml",
    "mast.toml",
    "mise.toml",
    "mspec.schema",
    "schema.graphql",
];

/// Path prefixes exempt from the forbidden-path bans: intentional public
/// teaching content (the worked corpus the shipped skills point at) ships its
/// own specs/source. Now that the Rust/spec bans are gone this is belt-and-
/// braces, kept so a future ban can never silently block the example corpus.
/// The forbidden-STRING scan still covers these files, so no private value can
/// leak through the exemption.
pub const EXEMPT_PREFIXES: &[&str] = &["examples/"];

/// Exact paths exempt from the forbidden-path bans: the four clean docs/ files
/// that shipped context (AGENTS.md, README.md, web/AGENTS.md) links point at.
/// Everything else under `docs/` stays private via the `^docs/` ban. The
/// forbidden-STRING scan still covers these files.
pub const EXEMPT_EXACT: &[&str] = &[
    "docs/TYPE_SYSTEMS_REFLEXES.md",
    "docs/TECH_DEBT.md",
    "docs/adrs/001-three-phase-linker.md",
    "docs/web-frontend-design.md",
];

/// Root files the mirrored source tree MUST ship (invariant 10): the build
/// entrypoints a public `cargo build` / `bazel test` needs, plus the committed
/// GraphQL schema the drift gate checks against. (Cargo.toml, LICENSE and
/// README.md are covered by their own dedicated checks.)
pub const REQUIRED_ROOT_FILES: &[&str] = &[
    "MODULE.bazel",
    "BUILD.bazel",
    ".bazelrc",
    ".bazelversion",
    "Cargo.lock",
    "schema.graphql",
];

#[derive(thiserror::Error, Debug)]
pub enum VerifyError {
    #[error("invalid forbidden-path pattern {pat:?}: {msg}")]
    BadPattern { pat: String, msg: String },
    #[error("invalid pin date {0:?} (want YYYY-MM-DDTHH:MM:SSZ)")]
    BadDate(String),
}

/// Parse `YYYY-MM-DDTHH:MM:SSZ` into epoch seconds (UTC).
pub fn parse_pin_epoch(pin: &str) -> Result<i64, VerifyError> {
    let bad = || VerifyError::BadDate(pin.to_string());
    let b = pin.as_bytes();
    if pin.len() != 20
        || b[4] != b'-'
        || b[7] != b'-'
        || b[10] != b'T'
        || b[13] != b':'
        || b[16] != b':'
        || b[19] != b'Z'
    {
        return Err(bad());
    }
    let num = |a: usize, z: usize| pin[a..z].parse::<i64>().map_err(|_| bad());
    let (y, mo, d) = (num(0, 4)?, num(5, 7)?, num(8, 10)?);
    let (h, mi, se) = (num(11, 13)?, num(14, 16)?, num(17, 19)?);
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) || h > 23 || mi > 59 || se > 60 {
        return Err(bad());
    }
    // days_from_civil (Howard Hinnant), 1970-01-01 = day 0.
    let yy = if mo <= 2 { y - 1 } else { y };
    let era = (if yy >= 0 { yy } else { yy - 399 }) / 400;
    let yoe = yy - era * 400;
    let doy = (153 * (if mo > 2 { mo - 3 } else { mo + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    Ok(days * 86400 + h * 3600 + mi * 60 + se)
}

/// Strip a forbidden-paths.txt line to its pattern: `""` for a full-line `#`
/// comment, otherwise the text before the first whitespace-then-`#` inline note.
fn pattern_of(raw: &str) -> &str {
    if raw.trim_start().starts_with('#') {
        return "";
    }
    let bytes = raw.as_bytes();
    for i in 1..bytes.len() {
        if bytes[i] == b'#' && bytes[i - 1].is_ascii_whitespace() {
            return raw[..i].trim();
        }
    }
    raw.trim()
}

/// Files (from `git ls-files`) matching any forbidden-path regex (invariant 1).
pub fn forbidden_path_hits(
    files: &[String],
    patterns_txt: &str,
) -> Result<Vec<String>, VerifyError> {
    let mut hits = Vec::new();
    for raw in patterns_txt.lines() {
        let pat = pattern_of(raw);
        if pat.is_empty() {
            continue;
        }
        let re = regex::Regex::new(pat).map_err(|e| VerifyError::BadPattern {
            pat: pat.to_string(),
            msg: e.to_string(),
        })?;
        for f in files {
            if EXEMPT_PREFIXES.iter().any(|p| f.starts_with(p))
                || EXEMPT_EXACT.contains(&f.as_str())
            {
                continue;
            }
            if re.is_match(f) {
                hits.push(format!("forbidden path matches /{pat}/ : {f}"));
            }
        }
    }
    Ok(hits)
}

/// Top-level entries outside the allowlist (invariant 2).
pub fn unexpected_top_level(files: &[String]) -> Vec<String> {
    let tops: BTreeSet<&str> = files
        .iter()
        .map(|f| f.split('/').next().unwrap_or(f))
        .collect();
    tops.into_iter()
        .filter(|t| !ALLOWED_TOP_LEVEL.contains(t))
        .map(|t| format!("unexpected top-level entry '{t}'"))
        .collect()
}

/// Author/committer identity that is not the anonymous identity (invariant 3).
pub fn identity_violations(
    author_name: &str,
    author_email: &str,
    committer_name: &str,
    committer_email: &str,
    anon_name: &str,
    anon_email: &str,
) -> Vec<String> {
    let mut v = Vec::new();
    if author_name != anon_name {
        v.push(format!("author name '{author_name}'"));
    }
    if author_email != anon_email {
        v.push(format!("author email '{author_email}'"));
    }
    if committer_name != anon_name {
        v.push(format!("committer name '{committer_name}'"));
    }
    if committer_email != anon_email {
        v.push(format!("committer email '{committer_email}'"));
    }
    v
}

/// Author/committer dates that differ from the pinned epoch (invariant 4).
pub fn date_violations(author_epoch: i64, committer_epoch: i64, want: i64) -> Vec<String> {
    let mut v = Vec::new();
    if author_epoch != want {
        v.push("author-date != pinned".to_string());
    }
    if committer_epoch != want {
        v.push("committer-date != pinned".to_string());
    }
    v
}

/// Forbidden strings present (case-insensitive) in the tree or log (invariant 5).
pub fn forbidden_string_hits(tree_text: &str, log_text: &str, needles: &[String]) -> Vec<String> {
    let (tree, log) = (tree_text.to_lowercase(), log_text.to_lowercase());
    let mut v = Vec::new();
    for n in needles {
        if n.is_empty() {
            continue;
        }
        let nl = n.to_lowercase();
        if tree.contains(&nl) {
            v.push(format!("forbidden string in tree: {n}"));
        }
        if log.contains(&nl) {
            v.push(format!("forbidden string in log: {n}"));
        }
    }
    v
}

/// Whether `content` parses as JSON (invariant 6).
pub fn json_valid(content: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(content).is_ok()
}

/// Shipped shim must point at the public mirror and equal the source shim modulo
/// the `src_slug` -> `dst_slug` repoint (invariant 8).
pub fn shim_repoint_violations(
    plugin_shim: &str,
    source_shim: &str,
    src_slug: &str,
    dst_slug: &str,
) -> Vec<String> {
    let mut v = Vec::new();
    if !plugin_shim.contains(&format!("REPO=\"{dst_slug}\"")) {
        v.push(format!("shipped shim must point REPO at {dst_slug}"));
    }
    if plugin_shim.replace(dst_slug, src_slug) != source_shim {
        v.push("shipped shim drifts from source bin/mast beyond the repoint".to_string());
    }
    v
}

/// Workspace members declared by the mirrored root `Cargo.toml` whose own
/// `Cargo.toml` is missing from the mirror (invariant 10): a structural guard
/// against allowlist drift breaking the public `cargo build`.
pub fn workspace_member_violations(root_manifest: &str, files: &[String]) -> Vec<String> {
    let parsed: toml::Value = match root_manifest.parse() {
        Ok(val) => val,
        Err(e) => {
            return vec![format!(
                "mirrored root Cargo.toml does not parse as TOML: {e}"
            )]
        }
    };
    let members = parsed
        .get("workspace")
        .and_then(|w| w.get("members"))
        .and_then(toml::Value::as_array);
    let Some(members) = members else {
        return vec!["mirrored root Cargo.toml has no [workspace] members array".to_string()];
    };
    let present: BTreeSet<&str> = files.iter().map(String::as_str).collect();
    let mut v = Vec::new();
    for m in members {
        match m.as_str() {
            Some(member) => {
                let manifest = format!("{member}/Cargo.toml");
                if !present.contains(manifest.as_str()) {
                    v.push(format!(
                        "workspace member '{member}' has no {manifest} in the mirror"
                    ));
                }
            }
            None => v.push(format!("non-string [workspace] members entry: {m}")),
        }
    }
    v
}

/// `REQUIRED_ROOT_FILES` absent from the mirrored tree (invariant 10).
pub fn missing_required_files(files: &[String]) -> Vec<String> {
    let present: BTreeSet<&str> = files.iter().map(String::as_str).collect();
    REQUIRED_ROOT_FILES
        .iter()
        .filter(|f| !present.contains(**f))
        .map(|f| format!("missing required root file {f}"))
        .collect()
}

/// Mirrored root README must equal the source README modulo the
/// `src_slug` -> `dst_slug` repoint, in BOTH slug casings -- copybara rewrites
/// `MastSystems/mast-skills` and `mastsystems/mast-skills` alike (invariant 6).
pub fn readme_repoint_violations(
    mirror_readme: &str,
    source_readme: &str,
    src_slug: &str,
    dst_slug: &str,
) -> Vec<String> {
    let mut v = Vec::new();
    // Equality-modulo-repoint alone would trivially pass a README the
    // transform never touched, so any surviving private-slug reference is
    // itself a violation.
    if mirror_readme.contains(src_slug) || mirror_readme.contains(&src_slug.to_lowercase()) {
        v.push(format!("root README.md still references {src_slug}"));
    }
    let restored = mirror_readme
        .replace(dst_slug, src_slug)
        .replace(&dst_slug.to_lowercase(), &src_slug.to_lowercase());
    if restored != source_readme {
        v.push("root README.md drifts from source README.md beyond the repoint".to_string());
    }
    v
}

/// Whether two version pins match modulo surrounding whitespace.
pub fn pins_match(a: &str, b: &str) -> bool {
    let strip = |s: &str| s.split_whitespace().collect::<String>();
    strip(a) == strip(b)
}

/// Parse a shell env file (`KEY=VALUE` lines) into a map.
///
/// Rules (matching the format emitted by `ci/mirror/defs.bzl`):
/// - Lines whose trimmed form starts with `#` are skipped (comments).
/// - Blank lines are skipped.
/// - The key is the text before the first `=`, trimmed.
/// - The value is everything after the first `=`, kept verbatim (no quoting is applied).
pub fn parse_env(content: &str) -> std::collections::HashMap<String, String> {
    let mut map = std::collections::HashMap::new();
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some(eq) = line.find('=') {
            let key = line[..eq].trim().to_string();
            let value = line[eq + 1..].to_string();
            map.insert(key, value);
        }
    }
    map
}
