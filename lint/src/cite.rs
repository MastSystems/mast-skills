//! Canonical-body construction and BLAKE3 hashing for rule citations (R8).
//!
//! Lockfile parsing and the linker-verify cite sub-checks (R7, R9) live here
//! too, keeping all cite-related logic out of the zero-dep store crate.

use mast_lang_ast::{ConstraintItem, Invariant, OpenMarker, Rule, RuleSegment};
use std::path::{Path, PathBuf};

pub const CITE_HASH_PREFIX: &str = "blake3-v1+fmt-v3:";
/// Older prefix registered for `needs_reack` detection (fmt-v2 rows — pipe-block reflow added).
pub const CITE_HASH_PREFIX_V2: &str = "blake3-v1+fmt-v2:";
/// Older prefix registered for `needs_reack` detection (fmt-v1 rows).
pub const CITE_HASH_PREFIX_V1: &str = "blake3-v1+fmt-v1:";

/// Returns the formatter-canonical body of a rule for hashing.
///
/// Replicates `lang/format/src/lib.rs::fmt_rule` for the body portion only:
/// `  Given …`, optional `  When …`, `  Then …`, constraints, open markers.
/// The rule header (`Rule R<n> [chip]`), the trailing newline after the chip,
/// and the `Cites` clause are all excluded, consistent with R8's
/// `exclude_chip` and `exclude_own_cites` constraints.
pub fn canonical_body(rule: &Rule) -> String {
    let mut b = String::new();
    b.push_str("  Given ");
    b.push_str(&render_segs(&rule.given));
    if !rule.when.is_empty() {
        b.push('\n');
        b.push_str("  When ");
        b.push_str(&render_segs(&rule.when));
    }
    b.push('\n');
    b.push_str("  Then ");
    b.push_str(&render_segs(&rule.then));
    for c in &rule.constraints {
        b.push('\n');
        b.push_str("    ");
        b.push_str(&fmt_constraint(c));
    }
    for m in &rule.open_markers {
        b.push('\n');
        b.push_str("    ");
        b.push_str(&fmt_open_marker(m));
    }
    b
}

/// Returns `blake3-v1+fmt-v2:` + 64 lowercase hex chars of the BLAKE3-256
/// digest of the UTF-8 bytes of `canonical_body(rule)`.
pub fn cite_hash(rule: &Rule) -> String {
    let body = canonical_body(rule);
    let digest = blake3::hash(body.as_bytes());
    format!("{}{}", CITE_HASH_PREFIX, digest.to_hex())
}

/// Returns the formatter-canonical body of a rules-section [`Invariant`] for
/// content-pinning, the invariant analogue of [`canonical_body`].
///
/// Mirrors the body portion of `lang/format/src/lib.rs::fmt_invariant_decl`:
/// the `  <prose>` body line (continuation re-indented) followed by any inline
/// `    <constraint>` lines. The `Invariant I<n>[.name] [chip]` header line and
/// the chip are excluded — same exclusion contract as [`canonical_body`] — so
/// renumbering the `I<n>` or flipping the chip never moves the hash; only the
/// asserted text and constraints do.
pub fn invariant_canonical_body(inv: &Invariant) -> String {
    let mut b = String::new();
    let body = render_segs(&inv.text);
    if !body.is_empty() {
        b.push_str("  ");
        b.push_str(&with_continuation(&body, "    "));
    }
    for c in &inv.constraints {
        if !b.is_empty() {
            b.push('\n');
        }
        b.push_str("    ");
        b.push_str(&fmt_constraint(c));
    }
    b
}

/// Returns `blake3-v1+fmt-v2:` + 64 lowercase hex chars of the BLAKE3-256
/// digest of the UTF-8 bytes of [`invariant_canonical_body`].
pub fn invariant_cite_hash(inv: &Invariant) -> String {
    let body = invariant_canonical_body(inv);
    let digest = blake3::hash(body.as_bytes());
    format!("{}{}", CITE_HASH_PREFIX, digest.to_hex())
}

// ── Formatting helpers (mirrors lang/format/src/lib.rs, no import allowed) ──

fn render_segs(segs: &[RuleSegment]) -> String {
    let mut b = String::new();
    for seg in segs {
        match seg {
            RuleSegment::Text { value, gap } => {
                for _ in 0..*gap {
                    b.push(' ');
                }
                b.push_str(value);
            }
            RuleSegment::Placeholder { name, gap } => {
                for _ in 0..*gap {
                    b.push(' ');
                }
                b.push('{');
                b.push_str(name);
                b.push('}');
            }
            // Phase B (1B): the three new variants render byte-identically
            // to what their previous `Text`-segment shape produced (the
            // `path` literal already carries `@file=`, the quoted-string
            // literal includes its surrounding `"..."`, the symbol's
            // canonical wire form is `$<name>`). Hash output is stable
            // for all existing source content.
            RuleSegment::Symbol { name, gap } => {
                for _ in 0..*gap {
                    b.push(' ');
                }
                b.push('$');
                b.push_str(name);
            }
            RuleSegment::FileRef { path, gap } => {
                for _ in 0..*gap {
                    b.push(' ');
                }
                b.push_str(path);
            }
            RuleSegment::QuotedString { value, gap } => {
                for _ in 0..*gap {
                    b.push(' ');
                }
                b.push_str(value);
            }
        }
    }
    b
}

fn fmt_constraint(c: &dyn ConstraintItem) -> String {
    let mut b = String::new();
    if !c.normative().is_empty() {
        b.push_str(c.normative().as_str());
        b.push(' ');
    }
    b.push_str(c.key());
    b.push_str(": ");
    let value = c.value_text();
    if c.multiline() {
        b.push_str("\"\"\"\n");
        b.push_str(&value);
        if !value.ends_with('\n') {
            b.push('\n');
        }
        b.push_str("    \"\"\"");
    } else {
        b.push_str(&with_continuation(&value, "      "));
    }
    b
}

fn fmt_open_marker(m: &OpenMarker) -> String {
    format!("open: {}", m.value)
}

fn with_continuation(value: &str, indent: &str) -> String {
    let lines: Vec<&str> = value.split('\n').collect();
    if lines.len() <= 1 {
        return value.to_string();
    }
    let mut b = String::new();
    b.push_str(lines[0]);
    for line in &lines[1..] {
        b.push('\n');
        b.push_str(indent);
        b.push_str(line);
    }
    b
}

// ── Lockfile (R9) ─────────────────────────────────────────────────────────────

/// First line of every `specs/mast.lock` file.
pub const LOCKFILE_HEADER: &str = "# auto-generated by mast cite ack \u{2014} do not edit by hand";

const LOCK_ALLOWED_KEYS: &[&str] = &["from", "to", "hash", "acked_at"];

/// One row in `specs/mast.lock`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LockRow {
    pub from: String,
    pub to: String,
    pub hash: String,
    pub acked_at: String,
}

/// Parsed content of `specs/mast.lock`.
#[derive(Debug, Clone)]
pub struct LockFile {
    pub version: u32,
    pub rows: Vec<LockRow>,
}

/// Errors from lockfile parse or I/O operations.
#[derive(Debug, thiserror::Error)]
pub enum LockfileError {
    #[error("mast.lock: {0}")]
    Parse(String),
    #[error("mast.lock: invalid version: expected 1, got {0}")]
    InvalidVersion(i64),
    #[error("mast.lock: row {index}: unknown key '{key}'")]
    UnknownRowKey { index: usize, key: String },
    #[error("mast.lock: row {index}: missing required key '{key}'")]
    MissingRowKey { index: usize, key: &'static str },
    #[error("mast.lock: row {index}: invalid hash format")]
    InvalidHash { index: usize },
    #[error("mast.lock: row {index}: invalid acked_at format")]
    InvalidAckedAt { index: usize },
    #[error("mast.lock: unknown top-level key '{0}'")]
    UnknownTopLevelKey(String),
    #[error("mast.lock: {0}")]
    Io(#[from] std::io::Error),
}

/// Returns the lockfile path for a loaded config: `<specs_dir>/mast.lock`.
///
/// Thin wrapper over [`mast_config::Config::lockfile_path`]. The returned
/// path is always within the project root because `specs_dir` is already
/// validated to be within root by `mast_config::load`.
pub fn lockfile_path(config: &mast_config::Config) -> PathBuf {
    config.lockfile_path()
}

/// Parses a TOML lockfile from its text content.
///
/// Validates schema strictly per R9: only `version` and `entry` at the top
/// level; each `[[entry]]` row must have exactly `from`, `to`, `hash`,
/// `acked_at`; hash must carry the `blake3-v1+fmt-v3:` prefix (or the older
/// `blake3-v1+fmt-v2:` / `blake3-v1+fmt-v1:` prefixes, which trigger a
/// `needs_reack` warning); `acked_at` must look like an RFC 3339 timestamp.
/// Readers tolerate any row order.
pub fn parse_lockfile(text: &str) -> Result<LockFile, LockfileError> {
    let table: toml::Table = text
        .parse()
        .map_err(|e: toml::de::Error| LockfileError::Parse(e.to_string()))?;

    for key in table.keys() {
        if key != "version" && key != "entry" {
            return Err(LockfileError::UnknownTopLevelKey(key.clone()));
        }
    }

    let version = match table.get("version") {
        Some(toml::Value::Integer(v)) => {
            if *v != 1 {
                return Err(LockfileError::InvalidVersion(*v));
            }
            1u32
        }
        Some(_) => {
            return Err(LockfileError::Parse(
                "version must be an integer".to_string(),
            ))
        }
        None => {
            return Err(LockfileError::Parse(
                "missing required key 'version'".to_string(),
            ))
        }
    };

    let mut rows = Vec::new();
    if let Some(entries) = table.get("entry") {
        let arr = match entries {
            toml::Value::Array(a) => a,
            _ => {
                return Err(LockfileError::Parse(
                    "'entry' must be an array of tables".to_string(),
                ))
            }
        };
        for (idx, item) in arr.iter().enumerate() {
            let row_table = match item {
                toml::Value::Table(t) => t,
                _ => {
                    return Err(LockfileError::Parse(format!(
                        "entry[{idx}] must be a table"
                    )))
                }
            };
            for key in row_table.keys() {
                if !LOCK_ALLOWED_KEYS.contains(&key.as_str()) {
                    return Err(LockfileError::UnknownRowKey {
                        index: idx,
                        key: key.clone(),
                    });
                }
            }
            let from = get_str(row_table, idx, "from")?;
            let to = get_str(row_table, idx, "to")?;
            let hash = get_str(row_table, idx, "hash")?;
            let acked_at = get_str(row_table, idx, "acked_at")?;

            if !is_valid_cite_hash(&hash) {
                return Err(LockfileError::InvalidHash { index: idx });
            }
            if !is_valid_rfc3339(&acked_at) {
                return Err(LockfileError::InvalidAckedAt { index: idx });
            }
            rows.push(LockRow {
                from,
                to,
                hash,
                acked_at,
            });
        }
    }

    Ok(LockFile { version, rows })
}

/// Loads the lockfile from `path`.
///
/// Returns `None` when the file does not yet exist (bootstrap scenario).
/// Returns `Err` on parse failures or unexpected I/O errors.
pub fn load_lockfile(path: &Path) -> Result<Option<LockFile>, LockfileError> {
    match std::fs::read_to_string(path) {
        Ok(text) => parse_lockfile(&text).map(Some),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(LockfileError::Io(e)),
    }
}

/// Writes the lockfile to `path` atomically.
///
/// Sorts `rows` by `(from, to)` before writing. Returns `Ok(false)` when
/// the file already contains the exact same content (idempotent skip — no
/// mtime change, no PR diff churn). Returns `Ok(true)` when the file was
/// written. Creates the file if absent (bootstrap).
///
/// Atomicity is delegated to `mast_internal_utils::fs::atomic_write`: an
/// `O_CREAT|O_EXCL` tempfile in the destination's parent dir, `fsync`,
/// rename-over-target, and best-effort tempfile cleanup on the error path.
/// This is the same primitive that `mast spec write` and `mast init` use,
/// so all writers in the workspace share one crash-safety contract.
pub fn write_lockfile(path: &Path, mut rows: Vec<LockRow>) -> Result<bool, LockfileError> {
    rows.sort_by(|a, b| a.from.cmp(&b.from).then(a.to.cmp(&b.to)));
    let content = format_lockfile_content(&rows);

    if let Ok(existing) = std::fs::read_to_string(path) {
        if existing == content {
            return Ok(false);
        }
    }

    mast_internal_utils::fs::atomic_write(path, content.as_bytes())?;
    Ok(true)
}

fn format_lockfile_content(rows: &[LockRow]) -> String {
    let mut s = String::new();
    s.push_str(LOCKFILE_HEADER);
    s.push('\n');
    s.push_str("version = 1\n");
    for row in rows {
        s.push('\n');
        s.push_str("[[entry]]\n");
        s.push_str(&format!("from = \"{}\"\n", row.from));
        s.push_str(&format!("to = \"{}\"\n", row.to));
        s.push_str(&format!("hash = \"{}\"\n", row.hash));
        s.push_str(&format!("acked_at = \"{}\"\n", row.acked_at));
    }
    s
}

/// Returns the current UTC time formatted as an RFC 3339 timestamp string.
pub fn now_rfc3339() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let (y, mo, d, h, mi, s) = unix_to_datetime(secs);
    format!("{y:04}-{mo:02}-{d:02}T{h:02}:{mi:02}:{s:02}Z")
}

fn unix_to_datetime(secs: u64) -> (u32, u32, u32, u32, u32, u32) {
    let s = (secs % 60) as u32;
    let m = ((secs / 60) % 60) as u32;
    let h = ((secs / 3600) % 24) as u32;
    let days = secs / 86400;
    let (y, mo, d) = days_to_ymd(days);
    (y, mo, d, h, m, s)
}

// Hinnant's civil-from-days algorithm (public domain).
fn days_to_ymd(days: u64) -> (u32, u32, u32) {
    let z = days as i64 + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y as u32, m as u32, d as u32)
}

fn get_str(table: &toml::Table, index: usize, key: &'static str) -> Result<String, LockfileError> {
    match table.get(key) {
        Some(toml::Value::String(s)) => Ok(s.clone()),
        Some(_) => Err(LockfileError::Parse(format!(
            "entry[{index}].{key} must be a string"
        ))),
        None => Err(LockfileError::MissingRowKey { index, key }),
    }
}

/// Validates the `<prefix>:<64-lowercase-hex>` shape only — does NOT require
/// `prefix` to match the current `CITE_HASH_PREFIX`.
///
/// Classifying a row's prefix as current / older-known / unknown is the
/// verify phase's job (R7 `unknown_prefix` and `needs_reack` sub-checks); the
/// lockfile parser only enforces the shape so those classifications can
/// actually run on the loaded rows. Strict-prefix parsing here would make
/// both classifications dead code.
fn is_valid_cite_hash(s: &str) -> bool {
    let Some(colon) = s.rfind(':') else {
        return false;
    };
    if colon == 0 {
        return false; // empty prefix
    }
    let hex = &s[colon + 1..];
    hex.len() == 64 && hex.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f'))
}

fn is_valid_rfc3339(s: &str) -> bool {
    if s.len() < 20 {
        return false;
    }
    let b = s.as_bytes();
    b[4] == b'-' && b[7] == b'-' && b[10] == b'T' && b[13] == b':' && b[16] == b':'
}

#[cfg(test)]
mod tests {
    use super::*;
    use mast_lang_ast::{
        CiteEntry, Constraint, Invariant, InvariantId, Lifecycle, Normative, Pos, Rule, RuleId,
        RuleSegment,
    };

    fn text_rule(given: &str, then: &str) -> Rule {
        Rule {
            rule_id: RuleId::new(1),
            rule_status: Lifecycle::Active,
            given: vec![RuleSegment::text(given, 0)],
            then: vec![RuleSegment::text(then, 0)],
            ..Rule::default()
        }
    }

    fn text_invariant(n: u32, name: &str, body: &str) -> Invariant {
        Invariant {
            id: InvariantId {
                n,
                name: Some(name.to_string()),
            },
            status: Lifecycle::Active,
            text: vec![RuleSegment::text(body, 0)],
            ..Invariant::default()
        }
    }

    #[test]
    fn invariant_canonical_body_excludes_header_and_chip() {
        let inv = text_invariant(3, "zero-deps", "the store crate MUST NOT take any dep");
        let body = invariant_canonical_body(&inv);
        assert!(!body.contains("Invariant I"), "header must not appear");
        assert!(!body.contains("[active]"), "chip must not appear");
        assert!(!body.contains("zero-deps"), "name handle must not appear");
        assert_eq!(body, "  the store crate MUST NOT take any dep");
    }

    #[test]
    fn invariant_cite_hash_prefix_and_length() {
        let inv = text_invariant(3, "zero-deps", "the store crate MUST NOT take any dep");
        let hash = invariant_cite_hash(&inv);
        assert!(hash.starts_with(CITE_HASH_PREFIX), "prefix: {hash}");
        let digest = &hash[CITE_HASH_PREFIX.len()..];
        assert_eq!(digest.len(), 64);
        assert!(digest.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f')));
    }

    #[test]
    fn invariant_cite_hash_changes_on_text_change_but_not_name_or_chip() {
        let base = text_invariant(3, "zero-deps", "the store crate MUST NOT take any dep");
        // Renaming the handle and flipping the chip must NOT move the hash.
        let mut renamed =
            text_invariant(3, "no-third-party", "the store crate MUST NOT take any dep");
        renamed.status = Lifecycle::Amended;
        assert_eq!(invariant_cite_hash(&base), invariant_cite_hash(&renamed));
        // Changing the asserted text MUST move the hash.
        let changed = text_invariant(3, "zero-deps", "the store crate MAY take a dep");
        assert_ne!(invariant_cite_hash(&base), invariant_cite_hash(&changed));
    }

    #[test]
    fn canonical_body_given_then() {
        let rule = text_rule("the system is running", "it MUST respond");
        assert_eq!(
            canonical_body(&rule),
            "  Given the system is running\n  Then it MUST respond"
        );
    }

    #[test]
    fn canonical_body_with_when() {
        let mut rule = text_rule("the system is running", "it MUST respond");
        rule.when = vec![RuleSegment::text("the flag is set", 0)];
        assert_eq!(
            canonical_body(&rule),
            "  Given the system is running\n  When the flag is set\n  Then it MUST respond"
        );
    }

    #[test]
    fn canonical_body_excludes_rule_header() {
        let rule = text_rule("input provided", "output produced");
        let body = canonical_body(&rule);
        assert!(!body.contains("Rule R"), "header must not appear");
        assert!(!body.contains("[active]"), "chip must not appear");
    }

    #[test]
    fn canonical_body_excludes_cites_clause() {
        let mut rule = text_rule("input provided", "output produced");
        rule.cites = vec![CiteEntry {
            spec_id: "core".to_string(),
            rule_id: 3,
            target: mast_lang_ast::CiteTarget::Rule,
            pos: Pos::default(),
        }];
        rule.cites_pos = Some(Pos { line: 2, col: 1 });
        let body = canonical_body(&rule);
        assert!(!body.contains("Cites"), "Cites keyword must be excluded");
        assert!(!body.contains("core.R3"), "cite entry must be excluded");
    }

    #[test]
    fn canonical_body_with_constraint() {
        let mut rule = text_rule("a request arrives", "the handler processes it");
        rule.constraints = vec![Constraint {
            key: "latency".to_string(),
            value: vec![RuleSegment::text("under 100ms", 0)],
            normative: Normative::Must,
            multiline: false,
            pos: Pos::default(),
            ..Default::default()
        }];
        let body = canonical_body(&rule);
        assert!(body.ends_with("\n    MUST latency: under 100ms"));
    }

    #[test]
    fn canonical_body_with_open_marker() {
        let mut rule = text_rule("a request arrives", "the handler processes it");
        rule.open_markers = vec![OpenMarker {
            value: "async variant deferred".to_string(),
            pos: Pos::default(),
        }];
        let body = canonical_body(&rule);
        assert!(body.ends_with("\n    open: async variant deferred"));
    }

    #[test]
    fn cite_hash_prefix_and_length() {
        let rule = text_rule("the input is valid", "the output is correct");
        let hash = cite_hash(&rule);
        assert!(
            hash.starts_with(CITE_HASH_PREFIX),
            "hash must start with prefix: {}",
            hash
        );
        let digest = &hash[CITE_HASH_PREFIX.len()..];
        assert_eq!(digest.len(), 64, "digest must be exactly 64 hex chars");
        assert!(
            digest.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f')),
            "digest must be lowercase hex: {}",
            digest
        );
    }

    #[test]
    fn cite_hash_deterministic() {
        let rule = text_rule("the input is valid", "the output is correct");
        assert_eq!(cite_hash(&rule), cite_hash(&rule));
    }

    #[test]
    fn cite_hash_changes_on_given_change() {
        let r1 = text_rule("given A", "then B");
        let r2 = text_rule("given A modified", "then B");
        assert_ne!(cite_hash(&r1), cite_hash(&r2));
    }

    #[test]
    fn cite_hash_changes_on_then_change() {
        let r1 = text_rule("given A", "then B");
        let r2 = text_rule("given A", "then B modified");
        assert_ne!(cite_hash(&r1), cite_hash(&r2));
    }

    #[test]
    fn cite_hash_unchanged_when_only_chip_differs() {
        let mut r1 = text_rule("given A", "then B");
        r1.rule_status = Lifecycle::Active;
        let mut r2 = text_rule("given A", "then B");
        r2.rule_status = Lifecycle::Amended;
        // Chip is excluded from canonical body, so hash must match
        assert_eq!(cite_hash(&r1), cite_hash(&r2));
    }

    #[test]
    fn cite_hash_unchanged_when_only_cites_differ() {
        let mut r1 = text_rule("given A", "then B");
        r1.cites = vec![CiteEntry {
            spec_id: "other".to_string(),
            rule_id: 5,
            target: mast_lang_ast::CiteTarget::Rule,
            pos: Pos::default(),
        }];
        r1.cites_pos = Some(Pos { line: 2, col: 1 });
        let r2 = text_rule("given A", "then B");
        // Cites clause excluded from canonical body, so hash must match
        assert_eq!(cite_hash(&r1), cite_hash(&r2));
    }

    // ── R9: lockfile schema, parse, write ─────────────────────────────────────

    const SAMPLE_HASH: &str =
        "blake3-v1+fmt-v1:0000000000000000000000000000000000000000000000000000000000000001";
    const SAMPLE_TS: &str = "2026-04-26T20:14:06Z";

    fn sample_lockfile_text() -> String {
        format!(
            "{header}\nversion = 1\n\n[[entry]]\nfrom = \"cites.R1\"\nto = \"core.R3\"\nhash = \"{hash}\"\nacked_at = \"{ts}\"\n",
            header = LOCKFILE_HEADER,
            hash = SAMPLE_HASH,
            ts = SAMPLE_TS,
        )
    }

    fn tmp_path(tag: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!(
            "mast_lock_test_{pid}_{tag}.lock",
            pid = std::process::id()
        ))
    }

    #[test]
    fn parse_lockfile_valid_with_rows() {
        let text = sample_lockfile_text();
        let lf = parse_lockfile(&text).expect("valid lockfile");
        assert_eq!(lf.version, 1);
        assert_eq!(lf.rows.len(), 1);
        assert_eq!(lf.rows[0].from, "cites.R1");
        assert_eq!(lf.rows[0].to, "core.R3");
        assert_eq!(lf.rows[0].hash, SAMPLE_HASH);
        assert_eq!(lf.rows[0].acked_at, SAMPLE_TS);
    }

    #[test]
    fn parse_lockfile_bootstrap_zero_rows() {
        let text = format!("{}\nversion = 1\n", LOCKFILE_HEADER);
        let lf = parse_lockfile(&text).expect("bootstrapped lockfile has zero rows");
        assert_eq!(lf.version, 1);
        assert!(lf.rows.is_empty());
    }

    #[test]
    fn parse_lockfile_wrong_version() {
        let text = format!("{}\nversion = 2\n", LOCKFILE_HEADER);
        let err = parse_lockfile(&text).unwrap_err();
        assert!(matches!(err, LockfileError::InvalidVersion(2)), "got {err}");
    }

    #[test]
    fn parse_lockfile_unknown_top_level_key() {
        let text = format!("{}\nversion = 1\nextra = true\n", LOCKFILE_HEADER);
        let err = parse_lockfile(&text).unwrap_err();
        assert!(
            matches!(err, LockfileError::UnknownTopLevelKey(ref k) if k == "extra"),
            "got {err}"
        );
    }

    #[test]
    fn parse_lockfile_unknown_row_key() {
        let text = format!(
            "{header}\nversion = 1\n\n[[entry]]\nfrom = \"a.R1\"\nto = \"b.R2\"\nhash = \"{hash}\"\nacked_at = \"{ts}\"\nextra = \"bad\"\n",
            header = LOCKFILE_HEADER,
            hash = SAMPLE_HASH,
            ts = SAMPLE_TS,
        );
        let err = parse_lockfile(&text).unwrap_err();
        assert!(
            matches!(err, LockfileError::UnknownRowKey { index: 0, ref key } if key == "extra"),
            "got {err}"
        );
    }

    #[test]
    fn parse_lockfile_missing_row_key() {
        let text = format!(
            "{header}\nversion = 1\n\n[[entry]]\nfrom = \"a.R1\"\nto = \"b.R2\"\nhash = \"{hash}\"\n",
            header = LOCKFILE_HEADER,
            hash = SAMPLE_HASH,
        );
        let err = parse_lockfile(&text).unwrap_err();
        assert!(
            matches!(
                err,
                LockfileError::MissingRowKey {
                    index: 0,
                    key: "acked_at"
                }
            ),
            "got {err}"
        );
    }

    #[test]
    fn parse_lockfile_invalid_hash_format() {
        let text = format!(
            "{header}\nversion = 1\n\n[[entry]]\nfrom = \"a.R1\"\nto = \"b.R2\"\nhash = \"sha256:abc\"\nacked_at = \"{ts}\"\n",
            header = LOCKFILE_HEADER,
            ts = SAMPLE_TS,
        );
        let err = parse_lockfile(&text).unwrap_err();
        assert!(
            matches!(err, LockfileError::InvalidHash { index: 0 }),
            "got {err}"
        );
    }

    #[test]
    fn load_lockfile_absent_returns_none() {
        let p = tmp_path("absent");
        let _ = std::fs::remove_file(&p);
        let result = load_lockfile(&p).expect("absent file returns None not error");
        assert!(result.is_none());
    }

    #[test]
    fn write_lockfile_creates_and_roundtrips() {
        let p = tmp_path("roundtrip");
        let _ = std::fs::remove_file(&p);
        let rows = vec![LockRow {
            from: "cites.R1".into(),
            to: "core.R3".into(),
            hash: SAMPLE_HASH.into(),
            acked_at: SAMPLE_TS.into(),
        }];
        let written = write_lockfile(&p, rows.clone()).expect("write succeeds");
        assert!(written, "new file must be written");

        let lf = load_lockfile(&p).expect("load ok").expect("file present");
        assert_eq!(lf.rows, rows);
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn write_lockfile_sorts_rows() {
        let p = tmp_path("sort");
        let _ = std::fs::remove_file(&p);
        let rows = vec![
            LockRow {
                from: "cites.R2".into(),
                to: "core.R1".into(),
                hash: SAMPLE_HASH.into(),
                acked_at: SAMPLE_TS.into(),
            },
            LockRow {
                from: "cites.R1".into(),
                to: "core.R3".into(),
                hash: SAMPLE_HASH.into(),
                acked_at: SAMPLE_TS.into(),
            },
        ];
        write_lockfile(&p, rows).expect("write ok");
        let lf = load_lockfile(&p).expect("load ok").expect("present");
        assert_eq!(lf.rows[0].from, "cites.R1", "first row must sort earlier");
        assert_eq!(lf.rows[1].from, "cites.R2");
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn write_lockfile_idempotent_no_change() {
        let p = tmp_path("idempotent");
        let _ = std::fs::remove_file(&p);
        let rows = vec![LockRow {
            from: "cites.R1".into(),
            to: "core.R3".into(),
            hash: SAMPLE_HASH.into(),
            acked_at: SAMPLE_TS.into(),
        }];
        let first = write_lockfile(&p, rows.clone()).expect("first write ok");
        assert!(first, "first write must return true");
        let second = write_lockfile(&p, rows).expect("second write ok");
        assert!(!second, "identical content must not be re-written");
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn write_lockfile_rewrites_when_content_differs() {
        let p = tmp_path("rewrite");
        let _ = std::fs::remove_file(&p);
        let row1 = LockRow {
            from: "cites.R1".into(),
            to: "core.R3".into(),
            hash: SAMPLE_HASH.into(),
            acked_at: SAMPLE_TS.into(),
        };
        let row2 = LockRow {
            from: "cites.R1".into(),
            to: "core.R3".into(),
            hash:
                "blake3-v1+fmt-v1:ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff"
                    .into(),
            acked_at: SAMPLE_TS.into(),
        };
        write_lockfile(&p, vec![row1]).expect("first write ok");
        let rewritten = write_lockfile(&p, vec![row2]).expect("second write ok");
        assert!(rewritten, "changed content must be written");
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn write_lockfile_bootstrap_empty() {
        let p = tmp_path("bootstrap");
        let _ = std::fs::remove_file(&p);
        let written = write_lockfile(&p, vec![]).expect("bootstrap write ok");
        assert!(written, "bootstrapped file must be written");
        let text = std::fs::read_to_string(&p).expect("file present");
        assert!(
            text.starts_with(LOCKFILE_HEADER),
            "must begin with header comment"
        );
        assert!(text.contains("version = 1"), "must contain version");
        assert!(!text.contains("[[entry]]"), "no rows in empty lockfile");
        let lf = parse_lockfile(&text).expect("parses ok");
        assert!(lf.rows.is_empty());
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn now_rfc3339_is_valid_format() {
        let ts = now_rfc3339();
        assert!(
            is_valid_rfc3339(&ts),
            "now_rfc3339 must be valid RFC 3339: {ts}"
        );
        assert!(ts.ends_with('Z'), "must be UTC: {ts}");
        assert_eq!(ts.len(), 20, "YYYY-MM-DDTHH:MM:SSZ is 20 chars: {ts}");
    }

    #[test]
    fn lockfile_header_begins_with_hash() {
        assert!(
            LOCKFILE_HEADER.starts_with('#'),
            "header must be a TOML comment line"
        );
    }
}
