use sha2::{Digest, Sha256};

use crate::error::StoreError;

/// Highest schema migration version understood by this binary.
pub const MAX_SCHEMA_VERSION: u32 = 1;

/// Embedded forward-only SQL migration for both Postgres and SQLite.
#[derive(Debug, Clone, Copy)]
pub struct Migration {
    pub version: u32,
    pub name: &'static str,
    pub pg_sql: &'static str,
    pub sqlite_sql: &'static str,
}

static MIGRATIONS: [Migration; 1] = [Migration {
    version: 1,
    name: "001_privacy_audit",
    pg_sql: include_str!("schema/pg/001_privacy_audit.sql"),
    sqlite_sql: include_str!("schema/sqlite/001_privacy_audit.sql"),
}];

#[must_use]
pub fn migrations() -> &'static [Migration] {
    &MIGRATIONS
}

#[must_use]
pub fn migration_checksum(sql: &str) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(sql.as_bytes());
    hasher.finalize().into()
}

/// Validates existing applied migrations and returns pending migrations in ascending order.
///
/// Fails closed with [`StoreError::SchemaTooNew`] if the database contains any version
/// greater than [`MAX_SCHEMA_VERSION`], or [`StoreError::Conflict`] if an applied checksum
/// diverges from the embedded migration text.
pub fn pending_migrations(
    applied: &[(u32, Vec<u8>)],
    is_postgres: bool,
) -> Result<Vec<&'static Migration>, StoreError> {
    for (version, checksum) in applied {
        if *version > MAX_SCHEMA_VERSION {
            return Err(StoreError::SchemaTooNew {
                found: *version,
                max: MAX_SCHEMA_VERSION,
            });
        }
        let m = MIGRATIONS
            .iter()
            .find(|m| m.version == *version)
            .ok_or_else(|| {
                StoreError::Conflict(format!("unknown applied migration version {version}"))
            })?;
        let sql = if is_postgres { m.pg_sql } else { m.sqlite_sql };
        let expected = migration_checksum(sql);
        if checksum.as_slice() != expected {
            return Err(StoreError::Conflict(format!(
                "checksum mismatch for migration v{version} ({})",
                m.name
            )));
        }
    }

    let pending = MIGRATIONS
        .iter()
        .filter(|m| !applied.iter().any(|(v, _)| *v == m.version))
        .collect();
    Ok(pending)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pending_migrations_validates_versions_and_checksums() {
        assert_eq!(migrations().len(), 1);
        let p_pg = pending_migrations(&[], true).unwrap();
        assert_eq!(p_pg.len(), 1);
        let p_sq = pending_migrations(&[], false).unwrap();
        assert_eq!(p_sq.len(), 1);

        let sum_pg = migration_checksum(migrations()[0].pg_sql).to_vec();
        assert!(pending_migrations(&[(1, sum_pg)], true).unwrap().is_empty());

        let too_new = pending_migrations(&[(MAX_SCHEMA_VERSION + 1, vec![0; 32])], true);
        assert!(matches!(too_new, Err(StoreError::SchemaTooNew { .. })));

        let unknown = pending_migrations(&[(0, vec![0; 32])], false);
        assert!(matches!(unknown, Err(StoreError::Conflict(_))));

        let mismatch = pending_migrations(&[(1, vec![0xFF; 32])], false);
        assert!(matches!(mismatch, Err(StoreError::Conflict(_))));
    }
}
