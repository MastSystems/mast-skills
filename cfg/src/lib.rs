#![forbid(unsafe_code)]
use std::path::{Path, PathBuf};

/// Name of the project-level configuration file.
const CONFIG_FILE_NAME: &str = "mast.toml";
const ALLOWED_KEYS: &[&str] = &["specs_dir", "schema_file", "docs_dir", "loop", "line_width"];

/// Default canonical line-width budget for prose lines when `line_width` is
/// absent from `mast.toml`. The prose-width policy (`prose-width` spec) errors
/// on any non-exempt line exceeding this, and the formatter reflows multi-line
/// continuation prose to fit it.
pub const DEFAULT_LINE_WIDTH: u32 = 180;

/// Smallest accepted `line_width`. Values below this are rejected — a budget
/// narrower than this cannot hold a normative prefix plus a single short
/// clause and would make the policy unusable.
const MIN_LINE_WIDTH: u32 = 40;

// ── ConfigError (M29 / synthesis-notes.md §1.7 + §8.4) ────────────────────
//
// Pre-M29 every `mast_config` function returned `Box<dyn std::error::Error>`,
// erasing the structural cause of any failure. The Display string was the
// caller's only handle on the failure mode.
//
// Post-M29: a `#[non_exhaustive]` enum with named variants. Display matches
// the existing wire bytes byte-for-byte. The `Other` §8.1 escape hatch
// preserves arbitrary string-stuffed errors that have not yet been
// migrated to structured variants.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum ConfigError {
    /// `mast.toml` could not be located by walking from `start_dir` upward.
    #[error("no {file} found starting from {start}; create one at your project root with specs_dir = \"specs\"")]
    NoConfigFound { file: &'static str, start: String },
    /// Failed to canonicalize the start directory before the upward walk.
    #[error("resolve start directory: {source}")]
    ResolveStart {
        #[source]
        source: std::io::Error,
    },
    /// Failed to read the `mast.toml` file once located.
    #[error("read {path}: {source}")]
    Read {
        path: String,
        #[source]
        source: std::io::Error,
    },
    /// Failed to parse the `mast.toml` file as TOML.
    #[error("parse {path}: {source}")]
    Parse {
        path: String,
        #[source]
        source: toml::de::Error,
    },
    /// Top-level keys outside the allowed set.
    #[error("{path}: unknown top-level key(s): {keys}; allowed keys are {allowed}")]
    UnknownKeys {
        path: String,
        keys: String,
        allowed: String,
    },
    /// `specs_dir` is missing or non-relative.
    #[error("{message}")]
    InvalidSpecsDir { message: String },
    /// `schema_file` is non-relative.
    #[error("{message}")]
    InvalidSchemaFile { message: String },
    /// `docs_dir` is non-relative.
    #[error("{message}")]
    InvalidDocsDir { message: String },
    /// `line_width` is present but not a usable positive integer.
    #[error("{message}")]
    InvalidLineWidth { message: String },
    /// Resolved path escapes the project root.
    #[error("mast.toml: {key} {rel:?} escapes project root {root}")]
    PathEscapesRoot {
        key: &'static str,
        rel: String,
        root: String,
    },
    /// Stat failure on a resolved path.
    #[error("{message}")]
    StatFailed { message: String },
    /// §8.1 escape hatch — arbitrary failure body.
    #[error("{0}")]
    Other(String),
}

/// Resolved, absolute-path contents of a `mast.toml` file.
///
/// **M20 / synthesis-notes.md §5 dedup #8:** path-typed fields. The four
/// `String` paths were replaced by `PathBuf`; the `String` `schema_file` field
/// with its `""` empty-string sentinel for "absent" was replaced by
/// `Option<PathBuf>` (`None` is the new sentinel). This eliminates the
/// drift surface where downstream code re-checked `is_empty()` on what was
/// nominally a path. Canonicalization at boundaries via
/// [`std::fs::canonicalize`] is preserved (per M20 acceptance: "R4
/// ancestor-walk behavior preserved (Config.discover semantics unchanged)").
#[derive(Debug, Clone)]
pub struct Config {
    /// Absolute path to the `mast.toml` file that was loaded.
    pub path: PathBuf,
    /// Absolute path to the directory that contains `mast.toml`.
    pub root: PathBuf,
    /// Absolute path to the specs directory.
    pub specs_dir: PathBuf,
    /// Absolute path to the optional schema file; `None` when absent.
    pub schema_file: Option<PathBuf>,
    /// Absolute path to the docs directory for design/plan documents.
    /// Defaults to `<root>/docs` when absent from mast.toml.
    pub docs_dir: PathBuf,
    /// Canonical line-width budget for prose lines. Defaults to
    /// [`DEFAULT_LINE_WIDTH`] (180) when absent from mast.toml. Threaded into
    /// the per-file linter (over-budget prose is an error) and the formatter
    /// (multi-line continuation prose is reflowed to this width).
    pub line_width: u32,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            path: PathBuf::new(),
            root: PathBuf::new(),
            specs_dir: PathBuf::new(),
            schema_file: None,
            docs_dir: PathBuf::new(),
            line_width: DEFAULT_LINE_WIDTH,
        }
    }
}

impl Config {
    /// Returns the canonical path of the citation lockfile: `<specs_dir>/mast.lock`.
    ///
    /// The path is always within the project root because `specs_dir` is
    /// already validated to be within root during `Config::load`. No additional
    /// filesystem check is performed; the lockfile may or may not exist yet.
    pub fn lockfile_path(&self) -> std::path::PathBuf {
        self.specs_dir.join("mast.lock")
    }
}

/// Locates `mast.toml` by walking upward from `start_dir`, parses it, and
/// returns the resolved Config. Mirrors Go's `config.Load`.
///
/// **M29:** error type is now the typed `ConfigError` enum (was
/// `Box<dyn std::error::Error>`).
pub fn load(start_dir: &str) -> Result<Config, ConfigError> {
    let abs_start =
        std::fs::canonicalize(start_dir).map_err(|e| ConfigError::ResolveStart { source: e })?;

    let config_path = discover(&abs_start)?;
    let root = config_path
        .parent()
        .expect("config path has parent")
        .to_path_buf();

    let raw_text = std::fs::read_to_string(&config_path).map_err(|e| ConfigError::Read {
        path: config_path.display().to_string(),
        source: e,
    })?;

    let raw = parse_toml(&raw_text, &config_path)?;
    validate_relative(&raw)?;

    let specs_dir = resolve_and_verify_dir(&root, &raw.specs_dir, "specs_dir")?;

    // M20: empty-string sentinel collapses to Option::None at the boundary.
    let schema_file = if raw.schema_file.is_empty() {
        None
    } else {
        Some(resolve_and_verify_file(
            &root,
            &raw.schema_file,
            "schema_file",
        )?)
    };

    let docs_dir = if raw.docs_dir.is_empty() {
        resolve_path(&root, "docs", "docs_dir")?
    } else {
        resolve_and_verify_dir(&root, &raw.docs_dir, "docs_dir")?
    };

    Ok(Config {
        path: config_path,
        root,
        specs_dir,
        schema_file,
        docs_dir,
        line_width: raw.line_width.unwrap_or(DEFAULT_LINE_WIDTH),
    })
}

struct RawConfig {
    specs_dir: String,
    schema_file: String,
    docs_dir: String,
    line_width: Option<u32>,
}

fn parse_toml(text: &str, path: &Path) -> Result<RawConfig, ConfigError> {
    let table: toml::Table = text
        .parse::<toml::Table>()
        .map_err(|e| ConfigError::Parse {
            path: path.display().to_string(),
            source: e,
        })?;

    // Reject unknown top-level keys.
    let unknown: Vec<&str> = table
        .keys()
        .map(|k| k.as_str())
        .filter(|k| !ALLOWED_KEYS.contains(k))
        .collect();
    if !unknown.is_empty() {
        return Err(ConfigError::UnknownKeys {
            path: path.display().to_string(),
            keys: unknown.join(", "),
            allowed: ALLOWED_KEYS.join(", "),
        });
    }

    let specs_dir = table
        .get("specs_dir")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    let schema_file = table
        .get("schema_file")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    let docs_dir = table
        .get("docs_dir")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    // `line_width` is optional; when present it must be a positive integer no
    // smaller than MIN_LINE_WIDTH. A present-but-wrong-typed value (string,
    // float, negative) is rejected rather than silently defaulted.
    let line_width = match table.get("line_width") {
        None => None,
        Some(v) => {
            let n = v
                .as_integer()
                .ok_or_else(|| ConfigError::InvalidLineWidth {
                    message: format!("mast.toml: line_width must be a positive integer, got {v}"),
                })?;
            if n < i64::from(MIN_LINE_WIDTH) {
                return Err(ConfigError::InvalidLineWidth {
                    message: format!(
                        "mast.toml: line_width must be at least {MIN_LINE_WIDTH}, got {n}"
                    ),
                });
            }
            if n > i64::from(u32::MAX) {
                return Err(ConfigError::InvalidLineWidth {
                    message: format!("mast.toml: line_width {n} is too large"),
                });
            }
            Some(n as u32)
        }
    };

    Ok(RawConfig {
        specs_dir,
        schema_file,
        docs_dir,
        line_width,
    })
}

fn validate_relative(raw: &RawConfig) -> Result<(), ConfigError> {
    if raw.specs_dir.trim().is_empty() {
        return Err(ConfigError::InvalidSpecsDir {
            message: "mast.toml: specs_dir is required and must be a non-empty relative path"
                .to_string(),
        });
    }
    if Path::new(&raw.specs_dir).is_absolute() {
        return Err(ConfigError::InvalidSpecsDir {
            message: format!(
                "mast.toml: specs_dir must be a relative path, got {:?}",
                raw.specs_dir
            ),
        });
    }
    if !raw.schema_file.is_empty() && Path::new(&raw.schema_file).is_absolute() {
        return Err(ConfigError::InvalidSchemaFile {
            message: format!(
                "mast.toml: schema_file must be a relative path, got {:?}",
                raw.schema_file
            ),
        });
    }
    if !raw.docs_dir.is_empty() && Path::new(&raw.docs_dir).is_absolute() {
        return Err(ConfigError::InvalidDocsDir {
            message: format!(
                "mast.toml: docs_dir must be a relative path, got {:?}",
                raw.docs_dir
            ),
        });
    }
    Ok(())
}

fn discover(start: &Path) -> Result<PathBuf, ConfigError> {
    let mut current = start.to_path_buf();
    loop {
        let candidate = current.join(CONFIG_FILE_NAME);
        match std::fs::metadata(&candidate) {
            Ok(m) if !m.is_dir() => return Ok(candidate),
            _ => {}
        }
        let parent = current
            .parent()
            .filter(|p| *p != current)
            .map(|p| p.to_path_buf());
        match parent {
            Some(p) => current = p,
            None => {
                return Err(ConfigError::NoConfigFound {
                    file: CONFIG_FILE_NAME,
                    start: start.display().to_string(),
                });
            }
        }
    }
}

fn resolve_and_verify_dir(
    root: &Path,
    rel: &str,
    key: &'static str,
) -> Result<PathBuf, ConfigError> {
    let resolved = resolve_path(root, rel, key)?;
    let meta = std::fs::metadata(&resolved).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            ConfigError::StatFailed {
                message: format!(
                    "mast.toml: {key} {:?} does not exist (resolved to {})",
                    rel,
                    resolved.display()
                ),
            }
        } else {
            ConfigError::StatFailed {
                message: format!("mast.toml: stat {key} {:?}: {e}", rel),
            }
        }
    })?;
    if !meta.is_dir() {
        return Err(ConfigError::StatFailed {
            message: format!(
                "mast.toml: {key} {:?} is not a directory (resolved to {})",
                rel,
                resolved.display()
            ),
        });
    }
    Ok(resolved)
}

fn resolve_and_verify_file(
    root: &Path,
    rel: &str,
    key: &'static str,
) -> Result<PathBuf, ConfigError> {
    let resolved = resolve_path(root, rel, key)?;
    let meta = std::fs::metadata(&resolved).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            ConfigError::StatFailed {
                message: format!(
                    "mast.toml: {key} {:?} does not exist (resolved to {})",
                    rel,
                    resolved.display()
                ),
            }
        } else {
            ConfigError::StatFailed {
                message: format!("mast.toml: stat {key} {:?}: {e}", rel),
            }
        }
    })?;
    if meta.is_dir() {
        return Err(ConfigError::StatFailed {
            message: format!(
                "mast.toml: {key} {:?} must be a file, not a directory (resolved to {})",
                rel,
                resolved.display()
            ),
        });
    }
    Ok(resolved)
}

fn resolve_path(root: &Path, rel: &str, key: &'static str) -> Result<PathBuf, ConfigError> {
    let joined = root.join(rel);
    let normalized = normalize_path(&joined);
    if !within_root(root, &normalized) {
        return Err(ConfigError::PathEscapesRoot {
            key,
            rel: rel.to_string(),
            root: root.display().to_string(),
        });
    }
    Ok(normalized)
}

/// Resolves `..` and removes `.` without hitting the filesystem (mirrors
/// filepath.Clean). Re-exported from [`mast_internal_utils::path`] so the
/// shared workspace helper is the single source of truth.
fn normalize_path(path: &Path) -> PathBuf {
    mast_internal_utils::path::normalize_lexical(path)
}

fn within_root(root: &Path, candidate: &Path) -> bool {
    mast_internal_utils::path::within_root(root, candidate)
}
