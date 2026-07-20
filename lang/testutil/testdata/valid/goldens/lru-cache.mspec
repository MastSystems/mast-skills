lang: mast/2
spec: cache
title: Least recently used cache with bounded capacity
status: amended
version: 4

Targets
  $cache_impl @file=src/cache/lru.go#LRUCache

Exports
  cache
  entry

Define
  cache: the LRU cache instance
  entry: a key-value pair stored in the cache
  capacity: the maximum number of entries the cache holds
  eviction: removal of the least recently used entry when at capacity

Invariant I1 [active]
  {cache} size never exceeds {capacity}

Invariant I2 [active]
  every {entry} has a unique key within the {cache}

Rule R1 [amended $cache_impl]
  Given {cache} receives a get request for an existing {entry}
  Then return the value and mark the {entry} as most recently used
    MUST timing: O(1) average time
    MAY concurrency: safe for concurrent readers

Rule R2 [amended $cache_impl]
  Given {cache} receives a get request for a missing key
  Then return a miss indicator without modifying {cache} state
    MUST timing: O(1) average time
    concurrency: safe for concurrent readers

Rule R3 [amended $cache_impl]
  Given {cache} receives a put request and is below {capacity}
  When the key does not already exist in {cache}
  Then insert the {entry} as most recently used
    SHOULD count: cache size increases by 1
    MUST concurrency: exclusive write lock required

Rule R4 [amended $cache_impl]
  Given {cache} receives a put request and is at {capacity}
  Then perform {eviction} and insert the new {entry}
    MUST count: cache size remains at capacity
    MUST ordering: evict the least recently used entry
    SHOULD concurrency: exclusive write lock required
    MAY timing: O(1) average time including eviction
