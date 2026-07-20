#[derive(Debug, thiserror::Error)]
pub enum PersistError {
    #[error("database: {0}")]
    Db(#[from] redb::Error),

    #[error("serialize: {0}")]
    Serialize(#[from] serde_json::Error),

    #[error("not found: {0}")]
    NotFound(String),

    /// A task join error (e.g. `spawn_blocking` panic or cancellation).
    #[error("task error: {0}")]
    Task(String),

    /// An I/O error from the transact disk-write or rollback path.
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),

    /// A rebuild failure occurred after the disk write.  The corpus rebuild
    /// callback returned an error; the file has been rolled back.
    ///
    /// manager-transact R5 `err_persist`.
    #[error("rebuild failed: {0}")]
    Rebuild(String),
}

macro_rules! impl_redb_from {
    ($($t:ty),* $(,)?) => {
        $(
            impl From<$t> for PersistError {
                fn from(e: $t) -> Self {
                    PersistError::Db(e.into())
                }
            }
        )*
    };
}

impl_redb_from!(
    redb::DatabaseError,
    redb::TransactionError,
    redb::TableError,
    redb::StorageError,
    redb::CommitError,
);

/// Error returned by [`crate::transact`].
///
/// Three variants per manager-transact R5 (`err_rejected`, `err_io`,
/// `err_persist`).
#[derive(Debug, thiserror::Error)]
pub enum TransactError {
    /// The validate callback rejected the mutation (validation or post-write
    /// linker errors).  Carries a human-readable reason string; the manager
    /// layer wraps the actual `Vec<Finding>` around this.
    ///
    /// manager-transact R5 `err_rejected`, R16 `findings_returned`.
    #[error("validation rejected: {0}")]
    Rejected(String),

    /// An I/O error occurred during the disk write or rollback.
    ///
    /// manager-transact R5 `err_io`, R17 `io_error_returned`.
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),

    /// A rebuild failure occurred after the disk write.  The corpus rebuild
    /// callback returned an error; the file has been rolled back.
    ///
    /// manager-transact R5 `err_persist`.
    #[error("rebuild failed: {0}")]
    Rebuild(String),
}
