//! Connection pragmas and embedded schema migrations.
//!
//! Migrations are the SQL files in `migrations/`, in order. `PRAGMA user_version`
//! is the applied version and moves forward in the same transaction as each file.

use rusqlite::{Connection, TransactionBehavior};

use crate::Error;

const MIGRATIONS: &[&str] = &[include_str!("migrations/001_init.sql")];

/// SQLite's `synchronous=FULL` level.
const FULL_SYNCHRONOUS: i64 = 2;

pub(crate) fn configure(conn: &Connection) -> Result<(), Error> {
    // `journal_mode` is stored in the file. `synchronous`, `foreign_keys`, and
    // `busy_timeout` are per connection, so every open sets them again.
    // `synchronous` is applied after WAL because changing the journal mode can
    // reset it.
    conn.execute_batch(
        "
        PRAGMA journal_mode = WAL;
        PRAGMA synchronous = FULL;
        PRAGMA foreign_keys = ON;
        PRAGMA busy_timeout = 5000;
        ",
    )?;

    let journal: String = conn.query_row("PRAGMA journal_mode", [], |row| row.get(0))?;
    if !journal.eq_ignore_ascii_case("wal") {
        return Err(Error::JournalMode(journal));
    }
    let synchronous: i64 = conn.query_row("PRAGMA synchronous", [], |row| row.get(0))?;
    if synchronous != FULL_SYNCHRONOUS {
        return Err(Error::Synchronous(synchronous));
    }
    let foreign_keys: i64 = conn.query_row("PRAGMA foreign_keys", [], |row| row.get(0))?;
    if foreign_keys != 1 {
        return Err(Error::ForeignKeysDisabled);
    }
    Ok(())
}

pub(crate) fn migrate(conn: &mut Connection) -> Result<(), Error> {
    let current = user_version(conn)?;
    let latest = latest_version();
    if current > latest {
        return Err(Error::FutureSchema(current));
    }
    for (index, sql) in MIGRATIONS.iter().enumerate() {
        let version = i32::try_from(index + 1).expect("migration version fits in i32");
        if current >= version {
            continue;
        }
        apply_migration(conn, version, sql)?;
    }
    Ok(())
}

pub(crate) fn user_version(conn: &Connection) -> Result<i32, Error> {
    let version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    if version < 0 {
        return Err(Error::Corrupt {
            field: "user_version",
        });
    }
    i32::try_from(version).map_err(|_| Error::Corrupt {
        field: "user_version",
    })
}

fn latest_version() -> i32 {
    i32::try_from(MIGRATIONS.len()).expect("migration count fits in i32")
}

fn apply_migration(conn: &mut Connection, version: i32, sql: &str) -> Result<(), Error> {
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|source| Error::migration(version, source))?;
    tx.execute_batch(sql)
        .map_err(|source| Error::migration(version, source))?;
    // PRAGMA does not accept a bound parameter. `version` is the migration index.
    tx.pragma_update(None, "user_version", version)
        .map_err(|source| Error::migration(version, source))?;
    tx.commit()
        .map_err(|source| Error::migration(version, source))?;
    Ok(())
}
