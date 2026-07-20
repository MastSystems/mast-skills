use crate::PersistError;
use mast_internal_entity_core::EntityKind;
use mast_store::CrossLayerLink;
use std::collections::HashMap;

// ── Data shapes ───────────────────────────────────────────────────────────────

/// Raw payload blobs for one snapshot, ready for `Corpus::from_aggregates`.
pub struct CorpusData {
    pub spec_payloads: Vec<Vec<u8>>,
    pub domain_payloads: Vec<Vec<u8>>,
    pub edge_type_payloads: Vec<Vec<u8>>,
    pub links: Vec<CrossLayerLink>,
}

/// One entity's data within a `SnapshotWrite`.
pub struct EntityWrite {
    pub entity_id: String,
    pub hash: u64,
    pub payload: Vec<u8>,
}

/// All data for a new snapshot, passed atomically to `write_snapshot`.
pub struct SnapshotWrite {
    pub name: String,
    pub specs: Vec<EntityWrite>,
    pub domains: Vec<EntityWrite>,
    pub edge_types: Vec<EntityWrite>,
    pub links: Vec<CrossLayerLink>,
}

// ── CorpusStore trait ─────────────────────────────────────────────────────────

/// Storage backend for the corpus persistence layer.
///
/// Three methods map directly onto the two public operations (`read` and
/// `sync_corpus`) without exposing any SQL or storage semantics to callers:
///
/// - `latest_snapshot` — the dynamic pointer to the current live state.
/// - `load_corpus` — cold-read path; returns all data needed to rebuild
///   `Corpus<Indexed>` via `Corpus::from_aggregates`.
/// - `snapshot_hashes` — lightweight diff check for `sync_corpus`; avoids
///   loading full payloads when content hasn't changed.
/// - `write_snapshot` — atomic write of a new snapshot (objects + manifest
///   + links + commit log entry) in one transaction.
///
/// Implementations: `RedbStore` today. A `PostgresStore` or `CassandraStore`
/// adds a new `impl` block without touching any caller.
pub trait CorpusStore: Send + Sync {
    fn latest_snapshot(&self) -> impl Future<Output = Result<Option<String>, PersistError>> + Send;

    fn load_corpus(
        &self,
        snapshot: &str,
    ) -> impl Future<Output = Result<CorpusData, PersistError>> + Send;

    fn snapshot_hashes(
        &self,
        snapshot: &str,
    ) -> impl Future<Output = Result<HashMap<(EntityKind, String), u64>, PersistError>> + Send;

    fn write_snapshot(
        &self,
        snap: SnapshotWrite,
    ) -> impl Future<Output = Result<(), PersistError>> + Send;
}

use std::future::Future;
