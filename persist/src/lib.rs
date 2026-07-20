#![forbid(unsafe_code)]

//! redb-backed persistence layer for the mast-spec corpus.
//!
//! ## Read path (`read`)
//! 1. Warm `SharedCache` → return `Arc<Corpus>` immediately (no I/O).
//! 2. Cold → `CorpusStore::latest_snapshot` → `load_corpus` → deserialise
//!    aggregates → `Corpus::from_aggregates` → warm cache → return.
//!
//! ## Sync path (`sync_corpus`)
//! 1. `Corpus::to_aggregates` extracts the three aggregate collections.
//! 2. `CorpusStore::snapshot_hashes` loads stored content hashes.
//! 3. If all hashes match → no write; warm cache from the existing aggregates.
//! 4. If anything differs → `CorpusStore::write_snapshot` (one transaction).
//!
//! The parse pipeline (`Corpus::load`, file I/O) is called **only** from the
//! sync side. The read path is pure database.

pub mod error;
pub mod live;
pub mod redb_store;
pub mod store;
pub mod transact;

pub use error::{PersistError, TransactError};
pub use live::{CorpusHandle, DiskHashesFn, ReconcileFn};
pub use redb_store::RedbStore;
pub use store::{CorpusData, CorpusStore, EntityWrite, SnapshotWrite};
pub use transact::{CorpusRepo, MutationKind, ProjectionState};

use mast_internal_entity_core::{Entity, EntityKind};
use mast_store::aggregate::{DomainAggregate, EdgeTypeAggregate, SpecAggregate};
use mast_store::{Corpus, Indexed};
use std::sync::{Arc, RwLock};

// ── SharedCache ───────────────────────────────────────────────────────────────

/// In-process read-through cache for the current `Corpus<Indexed>`.
///
/// `None` → cold; `Some(arc)` → all readers share one allocation.
/// `sync_corpus` holds the write-lock for the duration of its cache update,
/// so readers always see a consistent state.
#[derive(Clone, Default)]
pub struct SharedCache {
    inner: Arc<RwLock<Option<Arc<Corpus<Indexed>>>>>,
}

impl SharedCache {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get(&self) -> Option<Arc<Corpus<Indexed>>> {
        self.inner.read().unwrap().clone()
    }

    pub fn set(&self, corpus: Arc<Corpus<Indexed>>) {
        *self.inner.write().unwrap() = Some(corpus);
    }

    pub fn invalidate(&self) {
        *self.inner.write().unwrap() = None;
    }
}

// ── Read path ─────────────────────────────────────────────────────────────────

/// Load the corpus. Never parses `.mspec` files.
///
/// Returns the cached corpus if warm. Otherwise loads the latest snapshot,
/// deserialises the aggregate blobs, rebuilds `Corpus<Indexed>`, warms the
/// cache, and returns.
pub async fn read(
    store: &impl CorpusStore,
    cache: &SharedCache,
    root: &str,
    specs_dir: &str,
) -> Result<Arc<Corpus<Indexed>>, PersistError> {
    if let Some(c) = cache.get() {
        return Ok(c);
    }

    let snap = store.latest_snapshot().await?.ok_or_else(|| {
        PersistError::NotFound("no snapshot in database — run `mast sync` first".into())
    })?;

    let data = store.load_corpus(&snap).await?;
    let corpus = Arc::new(build_corpus(data, root, specs_dir)?);
    cache.set(Arc::clone(&corpus));
    Ok(corpus)
}

// ── Sync path ─────────────────────────────────────────────────────────────────

/// Persist a freshly-parsed corpus, writing a new snapshot only when content
/// has changed since the last one.
pub async fn sync_corpus(
    store: &impl CorpusStore,
    cache: &SharedCache,
    corpus: Corpus<Indexed>,
    snapshot_name: impl Into<String>,
    specs_dir: &str,
) -> Result<Arc<Corpus<Indexed>>, PersistError> {
    let (specs, domains, edge_types) = corpus.to_aggregates();
    let links = corpus.cross_layer_links();
    let root = corpus.root().to_string();
    sync_aggregates(
        store,
        cache,
        specs,
        domains,
        edge_types,
        links,
        &root,
        snapshot_name,
        specs_dir,
    )
    .await
}

/// Reference-taking variant of [`sync_corpus`] for the daemon's locked
/// reconcile, where the freshly-parsed corpus is borrowed (not owned) inside
/// the transact-lock critical section. Extracts the aggregates by reference
/// and forwards to the shared [`sync_aggregates`] body. Returns `()` — the
/// reconcile caller already holds the corpus it just parsed.
pub async fn sync_corpus_ref(
    store: &impl CorpusStore,
    cache: &SharedCache,
    corpus: &Corpus<Indexed>,
    snapshot_name: impl Into<String>,
    specs_dir: &str,
) -> Result<(), PersistError> {
    let (specs, domains, edge_types) = corpus.to_aggregates();
    let links = corpus.cross_layer_links();
    let root = corpus.root().to_string();
    sync_aggregates(
        store,
        cache,
        specs,
        domains,
        edge_types,
        links,
        &root,
        snapshot_name,
        specs_dir,
    )
    .await
    .map(|_| ())
}

#[allow(clippy::too_many_arguments)]
async fn sync_aggregates(
    store: &impl CorpusStore,
    cache: &SharedCache,
    specs: Vec<SpecAggregate>,
    domains: Vec<DomainAggregate>,
    edge_types: Vec<EdgeTypeAggregate>,
    links: Vec<mast_store::CrossLayerLink>,
    root: &str,
    snapshot_name: impl Into<String>,
    specs_dir: &str,
) -> Result<Arc<Corpus<Indexed>>, PersistError> {
    let snapshot_name = snapshot_name.into();
    let root = root.to_string();

    // Diff check against the current snapshot.
    if let Some(current) = store.latest_snapshot().await? {
        let stored = store.snapshot_hashes(&current).await?;
        if !corpus_differs(&stored, &specs, &domains, &edge_types) {
            let arc = Arc::new(Corpus::from_aggregates(
                specs, domains, edge_types, links, &root, specs_dir,
            ));
            cache.set(Arc::clone(&arc));
            return Ok(arc);
        }
    }

    // Serialise aggregates into the write batch.
    let spec_writes = serialise_all(EntityKind::Spec, &specs)?;
    let domain_writes = serialise_all(EntityKind::Domain, &domains)?;
    let edge_type_writes = serialise_all(EntityKind::EdgeType, &edge_types)?;

    store
        .write_snapshot(SnapshotWrite {
            name: snapshot_name,
            specs: spec_writes,
            domains: domain_writes,
            edge_types: edge_type_writes,
            links: links.clone(),
        })
        .await?;

    let arc = Arc::new(Corpus::from_aggregates(
        specs, domains, edge_types, links, &root, specs_dir,
    ));
    cache.set(Arc::clone(&arc));
    Ok(arc)
}

// ── Internal helpers ──────────────────────────────────────────────────────────

fn build_corpus(
    data: CorpusData,
    root: &str,
    specs_dir: &str,
) -> Result<Corpus<Indexed>, PersistError> {
    let specs = data
        .spec_payloads
        .iter()
        .map(|b| serde_json::from_slice::<SpecAggregate>(b))
        .collect::<Result<Vec<_>, _>>()?;
    let domains = data
        .domain_payloads
        .iter()
        .map(|b| serde_json::from_slice::<DomainAggregate>(b))
        .collect::<Result<Vec<_>, _>>()?;
    let edge_types = data
        .edge_type_payloads
        .iter()
        .map(|b| serde_json::from_slice::<EdgeTypeAggregate>(b))
        .collect::<Result<Vec<_>, _>>()?;

    Ok(Corpus::from_aggregates(
        specs, domains, edge_types, data.links, root, specs_dir,
    ))
}

fn serialise_all<E>(_kind: EntityKind, entities: &[E]) -> Result<Vec<EntityWrite>, PersistError>
where
    E: Entity + serde::Serialize,
    E::Id: std::fmt::Display,
{
    entities
        .iter()
        .map(|e| {
            Ok(EntityWrite {
                entity_id: e.entity_id().to_string(),
                hash: e.content_hash().0,
                payload: serde_json::to_vec(e)?,
            })
        })
        .collect()
}

/// Content-hash fingerprint of a corpus, keyed identically to
/// [`CorpusStore::snapshot_hashes`] so the two can be compared directly. The
/// daemon's poll uses this to detect on-disk `.mspec` drift against the live
/// snapshot (`persist-layer` R11 `disk_primary`).
pub fn corpus_hashes(
    corpus: &Corpus<Indexed>,
) -> std::collections::HashMap<(EntityKind, String), u64> {
    let (specs, domains, edge_types) = corpus.to_aggregates();
    let mut map = std::collections::HashMap::new();
    for agg in &specs {
        map.insert(
            (EntityKind::Spec, agg.spec_id.to_string()),
            agg.content_hash().0,
        );
    }
    for agg in &domains {
        map.insert(
            (EntityKind::Domain, agg.spec_id.to_string()),
            agg.content_hash().0,
        );
    }
    for agg in &edge_types {
        map.insert(
            (EntityKind::EdgeType, agg.name.clone()),
            agg.content_hash().0,
        );
    }
    map
}

fn corpus_differs(
    stored: &std::collections::HashMap<(EntityKind, String), u64>,
    specs: &[SpecAggregate],
    domains: &[DomainAggregate],
    edge_types: &[EdgeTypeAggregate],
) -> bool {
    let new_count = specs.len() + domains.len() + edge_types.len();
    if stored.len() != new_count {
        return true;
    }
    for agg in specs {
        let key = (EntityKind::Spec, agg.spec_id.to_string());
        if stored.get(&key) != Some(&agg.content_hash().0) {
            return true;
        }
    }
    for agg in domains {
        let key = (EntityKind::Domain, agg.spec_id.to_string());
        if stored.get(&key) != Some(&agg.content_hash().0) {
            return true;
        }
    }
    for agg in edge_types {
        let key = (EntityKind::EdgeType, agg.name.clone());
        if stored.get(&key) != Some(&agg.content_hash().0) {
            return true;
        }
    }
    false
}
