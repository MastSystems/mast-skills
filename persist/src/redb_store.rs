use crate::{
    store::{CorpusData, CorpusStore, EntityWrite, SnapshotWrite},
    PersistError,
};
use mast_internal_entity_core::EntityKind;
use mast_store::{CrossLayerLink, SpecId};
use redb::{Database, ReadableDatabase, ReadableTable, ReadableTableMetadata, TableDefinition};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

// ── Schema ────────────────────────────────────────────────────────────────────

/// Bump when the on-disk layout of any table changes. Existing databases at
/// an older version are rejected on connect; recovery is a fresh `mast sync`.
const SCHEMA_VERSION: u64 = 1;

/// Content-addressed payload store: `content_hash -> serde_json blob`.
const PAYLOADS: TableDefinition<u64, &[u8]> = TableDefinition::new("payloads");

/// Per-snapshot manifest: `(snapshot_name, entity_kind_str) -> serde_json(Vec<(entity_id, content_hash)>)`.
/// Entries are sorted by `entity_id` at write time so `load_corpus` returns
/// payloads in stable order.
const MANIFEST: TableDefinition<(&str, &str), &[u8]> = TableDefinition::new("manifest");

/// Ordered commit log: `commit_id -> snapshot_name`. `latest_snapshot` is
/// the value of the largest key (`last()`).
const COMMITS: TableDefinition<u64, &str> = TableDefinition::new("commits");

/// Reverse index for commit-name uniqueness: `snapshot_name -> commit_id`.
/// `write_snapshot` short-circuits when a name is already present (matches
/// the prior `INSERT OR IGNORE INTO commits`).
const COMMIT_IDS: TableDefinition<&str, u64> = TableDefinition::new("commit_ids");

/// Per-snapshot cross-layer links: `snapshot_name -> serde_json(Vec<CrossLayerLink>)`.
/// Written as a single blob since callers never query individual links.
const LINKS: TableDefinition<&str, &[u8]> = TableDefinition::new("links");

/// Misc counters: `"next_commit_id" -> u64`, `"schema_version" -> u64`.
const META: TableDefinition<&str, u64> = TableDefinition::new("meta");

const META_NEXT_COMMIT_ID: &str = "next_commit_id";
const META_SCHEMA_VERSION: &str = "schema_version";

// ── RedbStore ─────────────────────────────────────────────────────────────────

/// redb-backed `CorpusStore`.
///
/// One pure-Rust embedded file replaces the prior `libsqlite3-sys` + `sqlx`
/// stack. The `Database` is shared via `Arc` so the handle is cheaply
/// cloneable across the daemon and its poll task. A Postgres backend would
/// be a separate struct with the same trait impl — callers are unchanged.
#[derive(Clone)]
pub struct RedbStore {
    db: Arc<Database>,
}

impl RedbStore {
    /// Open or create a database at the given filesystem path. Initialises
    /// every table on first call so subsequent reads never hit an "open
    /// non-existent table" path.
    pub async fn connect(path: impl AsRef<Path>) -> Result<Self, PersistError> {
        let path: PathBuf = path.as_ref().to_path_buf();
        spawn_blocking(move || {
            let db = Database::create(&path).map_err(redb::Error::from)?;
            initialize(&db)?;
            Ok(Self { db: Arc::new(db) })
        })
        .await
    }

    /// Single-process in-memory store for tests.
    pub async fn connect_in_memory() -> Result<Self, PersistError> {
        spawn_blocking(|| {
            let db = Database::builder()
                .create_with_backend(redb::backends::InMemoryBackend::new())
                .map_err(redb::Error::from)?;
            initialize(&db)?;
            Ok(Self { db: Arc::new(db) })
        })
        .await
    }

    /// Test helper: how many committed snapshots are in the log.
    pub async fn commit_count(&self) -> Result<u64, PersistError> {
        let db = Arc::clone(&self.db);
        spawn_blocking(move || {
            let txn = db.begin_read()?;
            let table = txn.open_table(COMMITS)?;
            Ok(table.len().map_err(redb::Error::from)?)
        })
        .await
    }
}

impl CorpusStore for RedbStore {
    async fn latest_snapshot(&self) -> Result<Option<String>, PersistError> {
        let db = Arc::clone(&self.db);
        spawn_blocking(move || {
            let txn = db.begin_read()?;
            let table = txn.open_table(COMMITS)?;
            let last = table.last().map_err(redb::Error::from)?;
            let name = last.map(|(_, v)| v.value().to_string());
            Ok(name)
        })
        .await
    }

    async fn load_corpus(&self, snapshot: &str) -> Result<CorpusData, PersistError> {
        let db = Arc::clone(&self.db);
        let snapshot = snapshot.to_string();
        spawn_blocking(move || {
            let txn = db.begin_read()?;
            let manifest = txn.open_table(MANIFEST)?;
            let payloads = txn.open_table(PAYLOADS)?;
            let links_t = txn.open_table(LINKS)?;

            let load_kind = |kind: EntityKind| -> Result<Vec<Vec<u8>>, PersistError> {
                let entries = read_manifest_entries(&manifest, &snapshot, kind)?;
                let mut out = Vec::with_capacity(entries.len());
                for (entity_id, hash) in entries {
                    let p = payloads.get(hash).map_err(redb::Error::from)?.ok_or_else(|| {
                        PersistError::NotFound(format!(
                            "snapshot {snapshot}: missing payload for {kind:?}/{entity_id} (hash={hash})"
                        ))
                    })?;
                    out.push(p.value().to_vec());
                }
                Ok(out)
            };

            let spec_payloads = load_kind(EntityKind::Spec)?;
            let domain_payloads = load_kind(EntityKind::Domain)?;
            let edge_type_payloads = load_kind(EntityKind::EdgeType)?;

            let links: Vec<CrossLayerLink> = match links_t
                .get(snapshot.as_str())
                .map_err(redb::Error::from)?
            {
                Some(blob) => decode_links(blob.value())?,
                None => Vec::new(),
            };

            Ok(CorpusData {
                spec_payloads,
                domain_payloads,
                edge_type_payloads,
                links,
            })
        })
        .await
    }

    async fn snapshot_hashes(
        &self,
        snapshot: &str,
    ) -> Result<HashMap<(EntityKind, String), u64>, PersistError> {
        let db = Arc::clone(&self.db);
        let snapshot = snapshot.to_string();
        spawn_blocking(move || {
            let txn = db.begin_read()?;
            let manifest = txn.open_table(MANIFEST)?;

            let mut map = HashMap::new();
            for kind in [EntityKind::Spec, EntityKind::Domain, EntityKind::EdgeType] {
                for (entity_id, hash) in read_manifest_entries(&manifest, &snapshot, kind)? {
                    map.insert((kind, entity_id), hash);
                }
            }
            Ok(map)
        })
        .await
    }

    async fn write_snapshot(&self, snap: SnapshotWrite) -> Result<(), PersistError> {
        let db = Arc::clone(&self.db);
        spawn_blocking(move || {
            let txn = db.begin_write()?;
            {
                let mut payloads = txn.open_table(PAYLOADS)?;
                let mut manifest = txn.open_table(MANIFEST)?;
                let mut commits = txn.open_table(COMMITS)?;
                let mut commit_ids = txn.open_table(COMMIT_IDS)?;
                let mut links_t = txn.open_table(LINKS)?;
                let mut meta = txn.open_table(META)?;

                for (kind, writes) in [
                    (EntityKind::Spec, &snap.specs),
                    (EntityKind::Domain, &snap.domains),
                    (EntityKind::EdgeType, &snap.edge_types),
                ] {
                    for ew in writes {
                        payloads
                            .insert(ew.hash, ew.payload.as_slice())
                            .map_err(redb::Error::from)?;
                    }

                    // Sort manifest entries by entity_id so `load_corpus` is
                    // deterministic. The prior SQL leaned on `ORDER BY entity_id`.
                    let mut entries: Vec<(String, u64)> = writes
                        .iter()
                        .map(|w| (w.entity_id.clone(), w.hash))
                        .collect();
                    entries.sort_by(|a, b| a.0.cmp(&b.0));
                    let blob = serde_json::to_vec(&entries)?;
                    manifest
                        .insert((snap.name.as_str(), kind.as_str()), blob.as_slice())
                        .map_err(redb::Error::from)?;
                }

                // Replace the link blob for this snapshot wholesale, matching
                // the prior `DELETE WHERE snapshot_name = ?` + bulk-insert.
                let links_blob = serde_json::to_vec(&snap.links)?;
                links_t
                    .insert(snap.name.as_str(), links_blob.as_slice())
                    .map_err(redb::Error::from)?;

                // INSERT OR IGNORE on snapshot_name (commits.unique).
                let already_committed = commit_ids
                    .get(snap.name.as_str())
                    .map_err(redb::Error::from)?
                    .is_some();
                if !already_committed {
                    let next_id = meta
                        .get(META_NEXT_COMMIT_ID)
                        .map_err(redb::Error::from)?
                        .map(|g| g.value())
                        .unwrap_or(1);
                    commits
                        .insert(next_id, snap.name.as_str())
                        .map_err(redb::Error::from)?;
                    commit_ids
                        .insert(snap.name.as_str(), next_id)
                        .map_err(redb::Error::from)?;
                    meta.insert(META_NEXT_COMMIT_ID, next_id + 1)
                        .map_err(redb::Error::from)?;
                }
            }
            txn.commit()?;
            Ok(())
        })
        .await
    }
}

// ── Helpers ───────────────────────────────────────────────────────────────────

fn initialize(db: &Database) -> Result<(), PersistError> {
    let txn = db.begin_write()?;
    {
        // Touch every table so opens on a fresh DB always succeed.
        let _ = txn.open_table(PAYLOADS)?;
        let _ = txn.open_table(MANIFEST)?;
        let _ = txn.open_table(COMMITS)?;
        let _ = txn.open_table(COMMIT_IDS)?;
        let _ = txn.open_table(LINKS)?;
        let mut meta = txn.open_table(META)?;

        let stored_version = meta
            .get(META_SCHEMA_VERSION)
            .map_err(redb::Error::from)?
            .map(|g| g.value());
        match stored_version {
            None => {
                meta.insert(META_SCHEMA_VERSION, SCHEMA_VERSION)
                    .map_err(redb::Error::from)?;
                meta.insert(META_NEXT_COMMIT_ID, 1u64)
                    .map_err(redb::Error::from)?;
            }
            Some(v) if v == SCHEMA_VERSION => {}
            Some(v) => {
                return Err(PersistError::NotFound(format!(
                    "database schema version {v} != expected {SCHEMA_VERSION} -- delete and re-sync"
                )));
            }
        }
    }
    txn.commit()?;
    Ok(())
}

fn read_manifest_entries(
    manifest: &redb::ReadOnlyTable<(&str, &str), &[u8]>,
    snapshot: &str,
    kind: EntityKind,
) -> Result<Vec<(String, u64)>, PersistError> {
    let key = (snapshot, kind.as_str());
    match manifest.get(key).map_err(redb::Error::from)? {
        Some(blob) => Ok(serde_json::from_slice(blob.value())?),
        None => Ok(Vec::new()),
    }
}

fn decode_links(bytes: &[u8]) -> Result<Vec<CrossLayerLink>, PersistError> {
    #[derive(serde::Deserialize)]
    struct Wire {
        importing_spec_id: String,
        alias: String,
        dotted_path: Vec<String>,
        resolved_node_id: mast_store::NodeId,
        #[serde(default)]
        file_path: String,
    }
    let wires: Vec<Wire> = serde_json::from_slice(bytes)?;
    Ok(wires
        .into_iter()
        .map(|w| CrossLayerLink {
            importing_spec_id: SpecId::from(w.importing_spec_id.as_str()),
            alias: w.alias,
            dotted_path: w.dotted_path,
            resolved_node_id: w.resolved_node_id,
            pos: Default::default(),
            file_path: w.file_path,
        })
        .collect())
}

async fn spawn_blocking<F, T>(f: F) -> Result<T, PersistError>
where
    F: FnOnce() -> Result<T, PersistError> + Send + 'static,
    T: Send + 'static,
{
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|e| PersistError::Task(e.to_string()))?
}

// ── EntityWrite helpers ───────────────────────────────────────────────────────

pub fn serialise<T: serde::Serialize>(
    entity_id: String,
    hash: u64,
    value: &T,
) -> Result<EntityWrite, PersistError> {
    Ok(EntityWrite {
        entity_id,
        hash,
        payload: serde_json::to_vec(value)?,
    })
}
