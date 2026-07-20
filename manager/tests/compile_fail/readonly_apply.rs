// manager-layer R4 `not_on_read_only`: calling persist_mutation on a
// Repository<ReadOnly> is a compile error because the method does not exist
// in any impl block that covers ReadOnly.
//
// This file is expected to fail compilation.

use mast_manager::{ReadOnly, Repository};

fn needs_persist(repo: &Repository<ReadOnly>) {
    // persist_mutation is pub(crate) on Repository<ReadWrite> only;
    // it doesn't exist at all on Repository<ReadOnly>.
    // This call MUST be a compile error.
    let _ = repo.persist_mutation(&());
}

fn main() {}
