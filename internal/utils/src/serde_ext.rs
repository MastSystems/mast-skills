//! Feature-gated `serde` adapters that emit HashMap entries in deterministic
//! key order — matching Go's `encoding/json` behavior, which sorts map keys
//! lexicographically (Go 1.12+).
//!
//! Replaces the hand-rolled `serialize_lifecycle_map` (formerly in
//! `store/src/lib.rs`) and `serialize_sorted_str_vec_map` (formerly in
//! `cli/src/query.rs`).

use serde::ser::{Serialize, SerializeMap, Serializer};
use std::collections::HashMap;

/// Serializes a `HashMap<K, V>` whose keys project to `&str` (via
/// `K::AsRef<str>` or an equivalent accessor) in lexicographic key order.
///
/// Pass the projection as `key_str: fn(&K) -> &str` so the helper works
/// for both `HashMap<String, V>` (identity projection) and
/// `HashMap<Lifecycle, V>` (`Lifecycle::as_str` projection) without
/// trait bounds the call sites would otherwise have to satisfy.
///
/// The serialized key is the projected `&str`; this matches Go's
/// `map[string]V` JSON shape.
pub fn serialize_map_sorted_by_str<K, V, F, S>(
    m: &HashMap<K, V>,
    key_str: F,
    s: S,
) -> Result<S::Ok, S::Error>
where
    V: Serialize,
    F: Fn(&K) -> &str,
    S: Serializer,
{
    let mut entries: Vec<(&K, &V)> = m.iter().collect();
    entries.sort_by(|a, b| key_str(a.0).cmp(key_str(b.0)));
    let mut map = s.serialize_map(Some(entries.len()))?;
    for (k, v) in entries {
        map.serialize_entry(key_str(k), v)?;
    }
    map.end()
}
