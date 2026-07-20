//! Deterministic sort helpers for HashMap-keyed iteration.
//!
//! These exist because Rust's `HashMap` iteration order is non-deterministic;
//! the entire workspace must emit byte-identical output across runs (R17 byte
//! parity). Sorting the keys before iterating is the canonical fix, but doing
//! it inline at every call site multiplied the code-review surface — these
//! helpers consolidate the pattern.

use std::collections::HashMap;

/// Returns the keys of `map` sorted in ascending order by their natural `Ord`.
///
/// Mirrors Go's `slices.Sort(maps.Keys(m))` — deterministic, independent of
/// `HashMap` iteration order.
pub fn sorted_keys<K: Ord + Clone, V>(map: &HashMap<K, V>) -> Vec<K> {
    let mut keys: Vec<K> = map.keys().cloned().collect();
    keys.sort();
    keys
}

/// Returns the keys of `map` sorted in ascending order by the projection
/// `f(&K) -> T: Ord`.
///
/// Use when the natural `Ord` on `K` differs from the byte-parity ordering
/// (e.g. `HashMap<Lifecycle, _>` whose `Lifecycle` `Ord` follows variant
/// declaration order, but the wire-byte order must follow `as_str()`).
pub fn sorted_keys_by<K, V, T, F>(map: &HashMap<K, V>, f: F) -> Vec<K>
where
    K: Clone,
    T: Ord,
    F: for<'a> Fn(&'a K) -> T,
{
    let mut keys: Vec<K> = map.keys().cloned().collect();
    keys.sort_by_key(|a| f(a));
    keys
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_map() {
        let map: HashMap<String, i32> = HashMap::new();
        assert_eq!(sorted_keys(&map), Vec::<String>::new());
    }

    #[test]
    fn sorted_ascending() {
        let mut map = HashMap::new();
        map.insert("c", 3);
        map.insert("a", 1);
        map.insert("b", 2);
        assert_eq!(sorted_keys(&map), vec!["a", "b", "c"]);
    }

    #[test]
    fn sorted_keys_by_projection() {
        let mut map: HashMap<i32, &str> = HashMap::new();
        map.insert(1, "alpha");
        map.insert(2, "beta");
        map.insert(3, "gamma");
        // Sort by reverse: -k. Result: [3,2,1].
        let got = sorted_keys_by(&map, |k| -k);
        assert_eq!(got, vec![3, 2, 1]);
    }

    #[test]
    fn sorted_keys_by_str_projection() {
        // Mirrors the lifecycle case: Ord on the key differs from Ord on its
        // string projection. K = i32 with non-monotonic string label.
        let mut map: HashMap<i32, &str> = HashMap::new();
        map.insert(1, "z");
        map.insert(2, "a");
        map.insert(3, "m");
        let got = sorted_keys_by(&map, |k| map[k].to_string());
        assert_eq!(got, vec![2, 3, 1]);
    }
}
