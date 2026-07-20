#![forbid(unsafe_code)]

//! Cargo <-> Bazel first-party dependency-graph parity checker.
//!
//! Third-party crate versions/features cannot drift between Cargo and Bazel:
//! `crate.from_cargo` (MODULE.bazel) derives every `@crates//` target from
//! `Cargo.toml` + `Cargo.lock`. But *first-party* (workspace-internal)
//! dependency edges are authored twice -- once as `foo = { path = "../foo" }`
//! in each crate's `Cargo.toml`, and once as `"//foo:foo"` in its
//! `BUILD.bazel` `deps`. Nothing reconciles the two graphs (the
//! `internal/archtest` dep-graph test that used to was deleted), so they can
//! drift silently. This crate closes that gap.
//!
//! ## What "parity" means here
//!
//! Comparison happens in **crate_name space** (underscored), which is the key
//! that unifies three things a naive label/name compare gets wrong:
//!   1. hyphen vs underscore (`mast-config` <-> `mast_config`),
//!   2. Bazel **feature-variant targets**: a Cargo dep with `features=[..]`
//!      becomes a *separate* Bazel target sharing the base `crate_name`
//!      (e.g. `//internal/utils:mast-internal-utils-serde` has
//!      `crate_name = "mast_internal_utils"`), and
//!   3. Bazel **proc-macro deps** live in `proc_macro_deps`, not `deps`,
//!      while Cargo lists them in `[dependencies]`.
//!
//! Rules implemented (each maps to a real edge case in this repo):
//!   - **Rule 1**: compare Cargo `[dependencies]` (+`[build-dependencies]`)
//!     against Bazel `deps` UNION `proc_macro_deps` over a crate's
//!     library/binary/proc-macro targets.
//!   - **Rule 2**: resolve every Bazel label to the target's `crate_name`
//!     (collapsing feature variants onto the base crate).
//!   - **Rule 3**: scan all test rule kinds (`rust_test`, `rust_test_suite`)
//!     for the dev-dependency comparison.
//!   - **Rule 4**: Cargo `[[bench]]`/`[[example]]` dev-deps have no Bazel
//!     target equivalent, so dev-parity is skipped for [`DEV_PARITY_EXEMPT`]
//!     crates (currently `bench`).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::Serialize;
use thiserror::Error;

/// Workspace members whose `[dev-dependencies]` legitimately have no Bazel
/// counterpart because they feed Cargo-only `[[bench]]`/`[[example]]` targets
/// (criterion benches) that are not modeled as Bazel `rust_test` targets.
/// See Rule 4 in the module docs.
pub const DEV_PARITY_EXEMPT: &[&str] = &["bench"];

#[derive(Debug, Error)]
pub enum ParityError {
    #[error("workspace root not found: no [workspace] Cargo.toml walking up from {0}")]
    NoWorkspaceRoot(PathBuf),
    #[error("reading {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("parsing {path} as TOML: {source}")]
    Toml {
        path: PathBuf,
        #[source]
        source: toml::de::Error,
    },
    #[error("{path}: missing [workspace].members array")]
    NoMembers { path: PathBuf },
    #[error("{path}: missing [workspace.package].version")]
    NoWorkspaceVersion { path: PathBuf },
}

/// A crate_name-space identifier (underscored). The comparison key.
type CrateName = String;

/// Normalize a Cargo package name (the dep key) to crate_name space.
fn to_crate_name(pkg: &str) -> CrateName {
    pkg.replace('-', "_")
}

// ───────────────────────────── workspace discovery ────────────────────────

/// Locate the workspace root by walking up from `start` for the `Cargo.toml`
/// that carries a `[workspace]` table. Mirrors
/// `mast_lang_testutil::workspace_root`'s Cargo path (we deliberately keep
/// this crate free of first-party deps so the parity checker has no edges of
/// its own to drift).
pub fn find_workspace_root(start: &Path) -> Result<PathBuf, ParityError> {
    let mut cur = start.to_path_buf();
    loop {
        let manifest = cur.join("Cargo.toml");
        if manifest.is_file() {
            if let Ok(text) = std::fs::read_to_string(&manifest) {
                if text.contains("[workspace]") {
                    return Ok(cur);
                }
            }
        }
        if !cur.pop() {
            return Err(ParityError::NoWorkspaceRoot(start.to_path_buf()));
        }
    }
}

fn read(path: &Path) -> Result<String, ParityError> {
    std::fs::read_to_string(path).map_err(|source| ParityError::Io {
        path: path.to_path_buf(),
        source,
    })
}

fn parse_toml(path: &Path) -> Result<toml::Value, ParityError> {
    let text = read(path)?;
    toml::from_str(&text).map_err(|source| ParityError::Toml {
        path: path.to_path_buf(),
        source,
    })
}

/// Workspace member directories (relative paths like `"internal/utils"`).
fn workspace_members(root: &Path) -> Result<Vec<String>, ParityError> {
    let path = root.join("Cargo.toml");
    let val = parse_toml(&path)?;
    let members = val
        .get("workspace")
        .and_then(|w| w.get("members"))
        .and_then(|m| m.as_array())
        .ok_or_else(|| ParityError::NoMembers { path: path.clone() })?;
    Ok(members
        .iter()
        .filter_map(|m| m.as_str().map(str::to_string))
        .collect())
}

// ──────────────────────────────── Cargo side ──────────────────────────────

#[derive(Debug, Default)]
struct CargoDeps {
    /// `[dependencies]` + `[build-dependencies]` path-dep crate names.
    normal: BTreeSet<CrateName>,
    /// `[dev-dependencies]` path-dep crate names.
    dev: BTreeSet<CrateName>,
}

/// Returns `(package_name, deps)`. A dependency is "first-party" iff its table
/// form carries a `path` key (`foo = { path = "../foo" }`); plain version
/// strings are third-party and ignored.
fn parse_cargo(dir: &Path) -> Result<(String, CargoDeps), ParityError> {
    let path = dir.join("Cargo.toml");
    let val = parse_toml(&path)?;
    let pkg_name = val
        .get("package")
        .and_then(|p| p.get("name"))
        .and_then(|n| n.as_str())
        .unwrap_or_default()
        .to_string();

    let path_deps = |table: &str| -> BTreeSet<CrateName> {
        val.get(table)
            .and_then(|t| t.as_table())
            .map(|t| {
                t.iter()
                    .filter(|(_, v)| v.as_table().is_some_and(|tt| tt.contains_key("path")))
                    .map(|(k, _)| to_crate_name(k))
                    .collect()
            })
            .unwrap_or_default()
    };

    let mut normal = path_deps("dependencies");
    normal.extend(path_deps("build-dependencies"));
    let deps = CargoDeps {
        normal,
        dev: path_deps("dev-dependencies"),
    };
    Ok((pkg_name, deps))
}

// ──────────────────────────────── Bazel side ──────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// `rust_library` / `rust_binary` / `rust_proc_macro`.
    Lib,
    /// `rust_test` / `rust_test_suite`.
    Test,
}

const LIB_KINDS: &[&str] = &["rust_library", "rust_binary", "rust_proc_macro"];
const TEST_KINDS: &[&str] = &["rust_test", "rust_test_suite"];

#[derive(Debug)]
struct RawTarget {
    kind: Kind,
    name: String,
    crate_name: String,
    /// First-party labels found in `deps` UNION `proc_macro_deps`.
    fp_labels: Vec<String>,
}

/// Minimal Starlark token stream: enough to find rule calls and their
/// scalar/array attributes. Comments (`#`...EOL) and string interiors are
/// stripped so a label or kind name inside a comment/string is never mistaken
/// for structure.
#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Ident(String),
    Str(String),
    P(char),
}

fn is_ident_start(c: u8) -> bool {
    c.is_ascii_alphabetic() || c == b'_'
}
fn is_ident_char(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_'
}

fn tokenize(s: &str) -> Vec<Tok> {
    let b = s.as_bytes();
    let mut i = 0;
    let mut out = Vec::new();
    while i < b.len() {
        let c = b[i];
        if c == b'#' {
            while i < b.len() && b[i] != b'\n' {
                i += 1;
            }
        } else if c.is_ascii_whitespace() {
            i += 1;
        } else if c == b'"' {
            // Triple-quoted string?
            if i + 2 < b.len() && b[i + 1] == b'"' && b[i + 2] == b'"' {
                i += 3;
                let start = i;
                while i + 2 < b.len() && !(b[i] == b'"' && b[i + 1] == b'"' && b[i + 2] == b'"') {
                    i += 1;
                }
                out.push(Tok::Str(s[start..i.min(s.len())].to_string()));
                i = (i + 3).min(b.len());
            } else {
                i += 1;
                let start = i;
                while i < b.len() && b[i] != b'"' {
                    i += if b[i] == b'\\' && i + 1 < b.len() {
                        2
                    } else {
                        1
                    };
                }
                out.push(Tok::Str(s[start..i.min(s.len())].to_string()));
                i = (i + 1).min(b.len());
            }
        } else if is_ident_start(c) {
            let start = i;
            i += 1;
            while i < b.len() && is_ident_char(b[i]) {
                i += 1;
            }
            out.push(Tok::Ident(s[start..i].to_string()));
        } else if matches!(c, b'(' | b')' | b'[' | b']' | b'=' | b',') {
            out.push(Tok::P(c as char));
            i += 1;
        } else {
            i += 1;
        }
    }
    out
}

/// Given the index of an opening `(` (or `[`), return the index just past its
/// matching close, balancing nested brackets of the same family.
fn match_close(toks: &[Tok], open: usize, oc: char, cc: char) -> usize {
    let mut depth = 0;
    let mut j = open;
    while j < toks.len() {
        if let Tok::P(p) = toks[j] {
            if p == oc {
                depth += 1;
            } else if p == cc {
                depth -= 1;
                if depth == 0 {
                    return j + 1;
                }
            }
        }
        j += 1;
    }
    toks.len()
}

/// Value of a scalar string attribute (`name = "..."`) within a rule body.
fn str_attr(body: &[Tok], attr: &str) -> Option<String> {
    for i in 0..body.len() {
        if matches!(&body[i], Tok::Ident(w) if w == attr)
            && matches!(body.get(i + 1), Some(Tok::P('=')))
        {
            if let Some(Tok::Str(s)) = body.get(i + 2) {
                return Some(s.clone());
            }
        }
    }
    None
}

/// All string elements of a list attribute (`attr = [ "..", "..", ]`).
fn list_attr(body: &[Tok], attr: &str) -> Vec<String> {
    for i in 0..body.len() {
        if matches!(&body[i], Tok::Ident(w) if w == attr)
            && matches!(body.get(i + 1), Some(Tok::P('=')))
            && matches!(body.get(i + 2), Some(Tok::P('[')))
        {
            let end = match_close(body, i + 2, '[', ']');
            return body[i + 3..end.saturating_sub(1)]
                .iter()
                .filter_map(|t| match t {
                    Tok::Str(s) => Some(s.clone()),
                    _ => None,
                })
                .collect();
        }
    }
    Vec::new()
}

fn is_first_party(label: &str) -> bool {
    label.starts_with("//") || label.starts_with(':')
}

fn parse_build_targets(text: &str) -> Vec<RawTarget> {
    let toks = tokenize(text);
    let mut out = Vec::new();
    let mut i = 0;
    while i < toks.len() {
        if let Tok::Ident(w) = &toks[i] {
            let kind = if LIB_KINDS.contains(&w.as_str()) {
                Some(Kind::Lib)
            } else if TEST_KINDS.contains(&w.as_str()) {
                Some(Kind::Test)
            } else {
                None
            };
            if let Some(kind) = kind {
                if matches!(toks.get(i + 1), Some(Tok::P('('))) {
                    let end = match_close(&toks, i + 1, '(', ')');
                    let body = &toks[i + 2..end.saturating_sub(1)];
                    let name = str_attr(body, "name").unwrap_or_default();
                    let crate_name =
                        str_attr(body, "crate_name").unwrap_or_else(|| name.replace('-', "_"));
                    let mut fp_labels: Vec<String> = list_attr(body, "deps");
                    fp_labels.extend(list_attr(body, "proc_macro_deps"));
                    fp_labels.retain(|l| is_first_party(l));
                    out.push(RawTarget {
                        kind,
                        name,
                        crate_name,
                        fp_labels,
                    });
                    i = end;
                    continue;
                }
            }
        }
        i += 1;
    }
    out
}

// ─────────────────────────────── the check ────────────────────────────────

/// One crate's first-party edge sets, in crate_name space.
#[derive(Debug, Default)]
struct CrateGraph {
    own: CrateName,
    cargo_normal: BTreeSet<CrateName>,
    cargo_dev: BTreeSet<CrateName>,
    bazel_lib: BTreeSet<CrateName>,
    bazel_test: BTreeSet<CrateName>,
}

/// A first-party dependency-graph divergence for a single crate.
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct CrateDrift {
    pub member: String,
    /// Declared in Cargo `[dependencies]` but absent from Bazel `deps`.
    pub lib_only_cargo: Vec<CrateName>,
    /// Present in Bazel `deps`/`proc_macro_deps` but absent from Cargo.
    pub lib_only_bazel: Vec<CrateName>,
    /// In Cargo `[dev-dependencies]` but no Bazel test target carries it.
    pub dev_only_cargo: Vec<CrateName>,
    /// In a Bazel test target but absent from Cargo `[dev-dependencies]`.
    pub dev_only_bazel: Vec<CrateName>,
}

#[derive(Debug, Serialize)]
pub struct Report {
    pub crates_checked: usize,
    pub drifts: Vec<CrateDrift>,
    /// crate_name -> canonical providing Bazel label (`//member:pkg`). Used to
    /// print correct remediation hints; not part of the serialized surface.
    #[serde(skip)]
    labels: BTreeMap<CrateName, String>,
}

impl Report {
    pub fn has_drift(&self) -> bool {
        !self.drifts.is_empty()
    }

    /// Human-readable, per-crate, per-direction drift with the exact edit.
    pub fn render(&self) -> String {
        use std::fmt::Write;
        let mut s = String::new();
        if !self.has_drift() {
            let _ = write!(
                s,
                "cargo<->bazel first-party dep parity: OK ({} crates)",
                self.crates_checked
            );
            return s;
        }
        let _ = writeln!(
            s,
            "cargo<->bazel first-party dependency drift ({} crate(s)):\n",
            self.drifts.len()
        );
        for d in &self.drifts {
            let _ = writeln!(s, "  crate `{}`:", d.member);
            for c in &d.lib_only_cargo {
                let label = self
                    .labels
                    .get(c)
                    .cloned()
                    .unwrap_or_else(|| format!("//?:{}", c.replace('_', "-")));
                let _ = writeln!(
                    s,
                    "    [dependencies] has `{c}` but BUILD.bazel deps does not \
                     (add `\"{label}\"` to the rust_library deps)"
                );
            }
            for c in &d.lib_only_bazel {
                let _ = writeln!(
                    s,
                    "    BUILD.bazel deps has `{c}` but [dependencies] does not \
                     (add `{t} = {{ path = ... }}` to Cargo.toml or drop the Bazel edge)",
                    t = c.replace('_', "-")
                );
            }
            for c in &d.dev_only_cargo {
                let _ = writeln!(
                    s,
                    "    [dev-dependencies] has `{c}` but no rust_test/rust_test_suite \
                     target carries it"
                );
            }
            for c in &d.dev_only_bazel {
                let _ = writeln!(
                    s,
                    "    a rust_test target has `{c}` but [dev-dependencies] does not"
                );
            }
        }
        let _ = write!(
            s,
            "\nReconcile the Cargo.toml/BUILD.bazel first-party edges so they match, \
             then re-run `bazel run //parity/cargo-bazel:check` (or `cargo test -p \
             mast-parity-cargo-bazel`)."
        );
        s
    }
}

/// Compare the first-party Cargo and Bazel dependency graphs across the whole
/// workspace rooted at `root`. Returns a [`Report`]; `report.has_drift()` is
/// the gate signal.
pub fn check_workspace(root: &Path) -> Result<Report, ParityError> {
    let members = workspace_members(root)?;

    // Pass 1: global label -> crate_name index over every target, so a dep
    // label (including a feature-variant target) resolves to its base crate.
    let mut index: BTreeMap<String, CrateName> = BTreeMap::new();
    // crate_name -> canonical providing label, for remediation hints.
    let mut labels: BTreeMap<CrateName, String> = BTreeMap::new();
    let mut per_crate: Vec<(String, String, CargoDeps, Vec<RawTarget>)> = Vec::new();
    for member in &members {
        let dir = root.join(member);
        let (pkg, cargo) = parse_cargo(&dir)?;
        let build_path = dir.join("BUILD.bazel");
        let targets = if build_path.is_file() {
            parse_build_targets(&read(&build_path)?)
        } else {
            Vec::new()
        };
        for t in &targets {
            index.insert(format!("//{member}:{}", t.name), t.crate_name.clone());
        }
        // The canonical library target name is the package name; record its
        // label as the provider for this crate_name.
        labels
            .entry(to_crate_name(&pkg))
            .or_insert_with(|| format!("//{member}:{pkg}"));
        per_crate.push((member.clone(), pkg, cargo, targets));
    }

    // Pass 2: resolve and compare per crate.
    let resolve = |label: &str, member: &str| -> Option<CrateName> {
        let full = if let Some(rest) = label.strip_prefix(':') {
            format!("//{member}:{rest}")
        } else if label.starts_with("//") {
            label.to_string()
        } else {
            return None;
        };
        index.get(&full).cloned()
    };

    let mut drifts = Vec::new();
    for (member, pkg, cargo, targets) in &per_crate {
        let mut g = CrateGraph {
            own: to_crate_name(pkg),
            cargo_normal: cargo.normal.clone(),
            cargo_dev: cargo.dev.clone(),
            ..Default::default()
        };
        for t in targets {
            let dst = match t.kind {
                Kind::Lib => &mut g.bazel_lib,
                Kind::Test => &mut g.bazel_test,
            };
            for label in &t.fp_labels {
                if let Some(cn) = resolve(label, member) {
                    if cn != g.own {
                        dst.insert(cn);
                    }
                }
            }
        }

        // Rule 1+2: library parity (exact set equality in crate_name space).
        let lib_only_cargo: Vec<_> = g.cargo_normal.difference(&g.bazel_lib).cloned().collect();
        let lib_only_bazel: Vec<_> = g.bazel_lib.difference(&g.cargo_normal).cloned().collect();

        // Rule 3+4: dev parity (subset both ways; lib edges satisfy test
        // needs via Bazel's `crate = ":lib"` shorthand). Exempt crates skip.
        let (dev_only_cargo, dev_only_bazel) = if DEV_PARITY_EXEMPT.contains(&member.as_str()) {
            (Vec::new(), Vec::new())
        } else {
            let cargo_only: Vec<_> = g
                .cargo_dev
                .iter()
                .filter(|c| !g.bazel_test.contains(*c) && !g.bazel_lib.contains(*c))
                .cloned()
                .collect();
            let bazel_only: Vec<_> = g
                .bazel_test
                .iter()
                .filter(|c| !g.cargo_dev.contains(*c) && !g.cargo_normal.contains(*c))
                .cloned()
                .collect();
            (cargo_only, bazel_only)
        };

        if !lib_only_cargo.is_empty()
            || !lib_only_bazel.is_empty()
            || !dev_only_cargo.is_empty()
            || !dev_only_bazel.is_empty()
        {
            drifts.push(CrateDrift {
                member: member.clone(),
                lib_only_cargo,
                lib_only_bazel,
                dev_only_cargo,
                dev_only_bazel,
            });
        }
    }

    Ok(Report {
        crates_checked: per_crate.len(),
        drifts,
        labels,
    })
}

// ───────────────────────────── lockfile freshness ──────────────────────────

/// A workspace member whose `Cargo.lock` entry records a version different
/// from the shared `[workspace.package].version` in the root `Cargo.toml`.
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct LockDrift {
    pub package: String,
    pub lock_version: String,
    pub workspace_version: String,
}

impl std::fmt::Display for LockDrift {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}: Cargo.lock has {} but [workspace.package].version is {}",
            self.package, self.lock_version, self.workspace_version
        )
    }
}

/// Check `Cargo.lock` freshness against the root manifest: every
/// workspace-member `[[package]]` entry (identified by the absence of a
/// `source` field — path dependencies have none) must record exactly
/// `[workspace.package].version`.
///
/// This is the gate for the release-bump class of drift: release-please
/// rewrites `[workspace.package].version` via `extra-files` but never
/// regenerates `Cargo.lock`, and the bazel build ignores the lockfile, so a
/// stale lock otherwise lands silently and surfaces only as phantom `cargo`
/// churn. A pure TOML comparison needs no cargo resolution, no git, and no
/// network — unlike `cargo update --offline`, which fails outright on a cold
/// registry. Assumes the single-version workspace policy (every member uses
/// `version.workspace = true`), which this gate also happens to enforce.
///
/// Pure string-in/data-out; the filesystem wrapper is [`check_lockfile_at`].
pub fn check_lockfile(cargo_toml: &str, cargo_lock: &str) -> Result<Vec<LockDrift>, ParityError> {
    let toml_path = || PathBuf::from("Cargo.toml");
    let manifest: toml::Value = toml::from_str(cargo_toml).map_err(|source| ParityError::Toml {
        path: toml_path(),
        source,
    })?;
    let workspace_version = manifest
        .get("workspace")
        .and_then(|w| w.get("package"))
        .and_then(|p| p.get("version"))
        .and_then(|v| v.as_str())
        .ok_or_else(|| ParityError::NoWorkspaceVersion { path: toml_path() })?
        .to_string();

    let lock: toml::Value = toml::from_str(cargo_lock).map_err(|source| ParityError::Toml {
        path: PathBuf::from("Cargo.lock"),
        source,
    })?;
    let packages = lock
        .get("package")
        .and_then(|p| p.as_array())
        .map(|a| a.as_slice())
        .unwrap_or_default();

    let mut drifts = Vec::new();
    for pkg in packages {
        // Registry/git packages carry a `source`; workspace members do not.
        if pkg.get("source").is_some() {
            continue;
        }
        let (Some(name), Some(version)) = (
            pkg.get("name").and_then(|v| v.as_str()),
            pkg.get("version").and_then(|v| v.as_str()),
        ) else {
            continue;
        };
        if version != workspace_version {
            drifts.push(LockDrift {
                package: name.to_string(),
                lock_version: version.to_string(),
                workspace_version: workspace_version.clone(),
            });
        }
    }
    Ok(drifts)
}

/// [`check_lockfile`] over the real files at the workspace root.
pub fn check_lockfile_at(root: &Path) -> Result<Vec<LockDrift>, ParityError> {
    let cargo_toml = read(&root.join("Cargo.toml"))?;
    let cargo_lock = read(&root.join("Cargo.lock"))?;
    check_lockfile(&cargo_toml, &cargo_lock)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crate_name_normalizes_hyphens() {
        assert_eq!(to_crate_name("mast-internal-utils"), "mast_internal_utils");
    }

    const WS_MANIFEST: &str =
        "[workspace]\nmembers = [\"a\"]\n[workspace.package]\nversion = \"0.2.0\"\n";

    #[test]
    fn lockfile_in_sync_reports_no_drift() {
        let lock = "version = 3\n\n[[package]]\nname = \"mast-a\"\nversion = \"0.2.0\"\n\n\
                    [[package]]\nname = \"serde\"\nversion = \"1.0.0\"\nsource = \"registry+https://github.com/rust-lang/crates.io-index\"\n";
        assert!(check_lockfile(WS_MANIFEST, lock).unwrap().is_empty());
    }

    #[test]
    fn lockfile_stale_member_reports_drift() {
        let lock = "[[package]]\nname = \"mast-a\"\nversion = \"0.1.0\"\n";
        let drifts = check_lockfile(WS_MANIFEST, lock).unwrap();
        assert_eq!(
            drifts,
            vec![LockDrift {
                package: "mast-a".to_string(),
                lock_version: "0.1.0".to_string(),
                workspace_version: "0.2.0".to_string(),
            }]
        );
    }

    #[test]
    fn lockfile_third_party_versions_are_ignored() {
        // A registry package at any version is not workspace drift.
        let lock = "[[package]]\nname = \"toml\"\nversion = \"0.8.0\"\nsource = \"registry+https://github.com/rust-lang/crates.io-index\"\n";
        assert!(check_lockfile(WS_MANIFEST, lock).unwrap().is_empty());
    }

    #[test]
    fn lockfile_missing_workspace_version_errors() {
        let err = check_lockfile("[workspace]\nmembers = []\n", "").unwrap_err();
        assert!(matches!(err, ParityError::NoWorkspaceVersion { .. }));
    }

    #[test]
    fn tokenize_skips_comments_and_strings() {
        // The `rust_library(` inside a comment and string must not be seen as
        // a rule call.
        let toks = tokenize("# rust_library( in a comment\nx = \"rust_test(\"\n");
        assert!(toks
            .iter()
            .all(|t| !matches!(t, Tok::Ident(w) if w == "rust_library")));
    }

    #[test]
    fn parses_deps_and_proc_macro_deps_union() {
        let build = r#"
rust_library(
    name = "mast-inspect",
    crate_name = "mast_inspect",
    proc_macro_deps = [
        "//internal/catalog-macros:mast-internal-catalog-macros",
    ],
    deps = [
        "//store:mast-store",
        "@crates//:serde",  # third-party, ignored
    ],
)
rust_test(
    name = "it",
    deps = [":mast-inspect", "//lang/ast:mast-lang-ast"],
)
"#;
        let targets = parse_build_targets(build);
        assert_eq!(targets.len(), 2);
        let lib = &targets[0];
        assert_eq!(lib.kind, Kind::Lib);
        assert_eq!(lib.crate_name, "mast_inspect");
        // proc_macro_deps + deps, first-party only (@crates dropped).
        assert_eq!(
            lib.fp_labels,
            vec![
                "//store:mast-store".to_string(),
                "//internal/catalog-macros:mast-internal-catalog-macros".to_string(),
            ]
        );
        let test = &targets[1];
        assert_eq!(test.kind, Kind::Test);
        assert_eq!(
            test.fp_labels,
            vec![
                ":mast-inspect".to_string(),
                "//lang/ast:mast-lang-ast".to_string()
            ]
        );
    }

    #[test]
    fn rust_test_suite_is_a_test_kind() {
        let build = r#"
rust_test_suite(
    name = "suite",
    deps = ["//internal/catalog-core:mast-internal-catalog-core"],
)
"#;
        let targets = parse_build_targets(build);
        assert_eq!(targets.len(), 1);
        assert_eq!(targets[0].kind, Kind::Test);
    }

    #[test]
    fn crate_name_substring_not_matched_as_kind() {
        // `proc_macro_deps` contains no kind ident; ensure `deps` attr lookup
        // does not get confused by the `_deps` suffix.
        let build = r#"
rust_library(
    name = "x",
    proc_macro_deps = ["//a:b"],
    deps = ["//c:d"],
)
"#;
        let t = &parse_build_targets(build)[0];
        assert_eq!(t.fp_labels, vec!["//c:d".to_string(), "//a:b".to_string()]);
    }
}
