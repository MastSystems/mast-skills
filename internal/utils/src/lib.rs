#![forbid(unsafe_code)]

//! Workspace-internal utilities shared across crates.
//!
//! Modules:
//! - [`sort`] — deterministic key sorting helpers (replaces the original
//!   `mast-internal-mapkeys` crate's `sorted_keys`; `sorted_keys_by` adds a
//!   key-projection variant for typed-key maps such as `HashMap<Lifecycle, _>`).
//! - [`path`] — slash/canonical path helpers consolidated from
//!   `inspect/`, `config/`, and `cli/init.rs` (all stdlib-only, no FS access
//!   for normalization helpers). Also exposes `ensure_within_root`, the
//!   containment gate every writer should call before [`fs::atomic_write`].
//! - [`fs`] — single atomic-write primitive shared by every writer in the
//!   workspace. Replaces the prior duplicated implementations in
//!   `cli/src/spec.rs` and `lint/src/cite.rs`.
//! - [`serde_ext`] — feature-gated `serde` adapters for serializing
//!   HashMaps in deterministic key order (replaces hand-rolled
//!   `serialize_lifecycle_map` and `serialize_sorted_str_vec_map`). Behind
//!   `--features serde`.
//!
//! Source-compat: `pub use sort::sorted_keys;` so the original
//! `mast_internal_mapkeys::sorted_keys` import path keeps working under the
//! renamed crate name `mast-internal-utils`.

pub mod fs;
pub mod path;
pub mod sort;

#[cfg(feature = "serde")]
pub mod serde_ext;

pub use fs::{lock_spec_writes, WriteLockGuard};
pub use sort::sorted_keys;

// ── Content fingerprint (FNV-1a 64-bit) ──────────────────────────────────────

/// Compute a content fingerprint for lost-update detection (NOT cryptographic).
///
/// Uses FNV-1a 64-bit (std-only, deterministic). The result is a 16-character
/// lowercase hex string. Intended for compare-and-swap writes:
/// `spec read` records the fingerprint; `spec write --base-fingerprint <hex>`
/// passes it back; the pipeline rejects the write if the on-disk content has
/// changed since the read.
///
/// An empty input (`b""`) has a well-defined fingerprint (the FNV offset basis
/// in hex) and is NOT treated as "no fingerprint". A `--base-fingerprint` write
/// against a missing file always fails — see `pipeline_tail` for the missing-file
/// mismatch rule.
pub fn content_fingerprint(bytes: &[u8]) -> String {
    const FNV_OFFSET: u64 = 14_695_981_039_346_656_037;
    const FNV_PRIME: u64 = 1_099_511_628_211;
    let mut h: u64 = FNV_OFFSET;
    for &b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(FNV_PRIME);
    }
    format!("{:016x}", h)
}

#[cfg(test)]
mod fingerprint_tests {
    use super::content_fingerprint;

    /// Pinned vector: FNV-1a 64 of b"hello" must always equal this hex string.
    /// If this test fails the hash algorithm or its constants have changed.
    #[test]
    fn content_fingerprint_hello_pinned() {
        assert_eq!(
            content_fingerprint(b"hello"),
            "a430d84680aabd0b",
            "FNV-1a 64 of b\"hello\" is pinned to a430d84680aabd0b"
        );
    }

    #[test]
    fn content_fingerprint_empty_is_deterministic() {
        // Empty has a defined value (the FNV offset basis); calling twice returns same.
        let a = content_fingerprint(b"");
        let b = content_fingerprint(b"");
        assert_eq!(a, b);
        assert_eq!(a.len(), 16);
    }

    #[test]
    fn content_fingerprint_different_inputs_differ() {
        assert_ne!(content_fingerprint(b"hello"), content_fingerprint(b"world"));
        assert_ne!(content_fingerprint(b"abc"), content_fingerprint(b"ABC"));
    }
}
