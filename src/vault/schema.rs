//! Database schema and forward-only migrations.
//!
//! The vault deliberately keeps a single logical table. Every column that
//! holds secret material stores an opaque sealed blob; nothing sensitive is
//! ever written in the clear.

use rusqlite::{Connection, OptionalExtension};

/// Current schema version. Bump this whenever a migration is appended.
pub const SCHEMA_VERSION: i64 = 1;

/// Forward-only migrations, applied in order.
///
/// Index `i` migrates the database from version `i` to version `i + 1`.
pub const MIGRATIONS: &[&str] = &[
    // v0 -> v1: initial credential table.
    r#"
    CREATE TABLE IF NOT EXISTS credentials (
        id          INTEGER PRIMARY KEY AUTOINCREMENT,
        origin      TEXT    NOT NULL,
        username    TEXT    NOT NULL,
        secret      BLOB    NOT NULL,
        notes       BLOB,
        created_at  INTEGER NOT NULL,
        updated_at  INTEGER NOT NULL
    );

    CREATE UNIQUE INDEX IF NOT EXISTS credentials_origin_username
        ON credentials (origin, username);

    CREATE INDEX IF NOT EXISTS credentials_origin
        ON credentials (origin);
    "#,
];

/// Creates the bookkeeping table that tracks the applied schema version.
fn create_meta_table(conn: &Connection) -> Result<(), rusqlite::Error> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS vault_meta (
             key   TEXT PRIMARY KEY,
             value BLOB NOT NULL
         );",
    )
}

/// Reads the schema version currently stored in the database.
fn read_version(conn: &Connection) -> Result<i64, rusqlite::Error> {
    conn.query_row(
        "SELECT value FROM vault_meta WHERE key = 'schema_version'",
        [],
        |row| row.get::<_, i64>(0),
    )
    .optional()
    .map(|value| value.unwrap_or(0))
}

/// Writes the schema version into the bookkeeping table.
fn write_version(conn: &Connection, version: i64) -> Result<(), rusqlite::Error> {
    conn.execute(
        "INSERT INTO vault_meta (key, value) VALUES ('schema_version', ?1)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        [version],
    )?;
    Ok(())
}

/// Brings `conn` up to [`SCHEMA_VERSION`].
pub fn migrate(conn: &Connection) -> Result<(), rusqlite::Error> {
    create_meta_table(conn)?;

    let current = read_version(conn)?;
    if current > SCHEMA_VERSION {
        return Err(rusqlite::Error::InvalidParameterName(
            format!(
                "vault schema version {current} is newer than this build supports ({SCHEMA_VERSION})"
            ),
        ));
    }

    for (index, statement) in MIGRATIONS.iter().enumerate() {
        let version = index as i64 + 1;
        if version <= current {
            continue;
        }
        conn.execute_batch(statement)?;
        write_version(conn, version)?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrate_is_idempotent() {
        let conn = Connection::open_in_memory().expect("in-memory db");
        migrate(&conn).expect("first migrate");
        migrate(&conn).expect("second migrate");
        assert_eq!(read_version(&conn).expect("version"), SCHEMA_VERSION);
    }

    #[test]
    fn migrate_creates_credential_table() {
        let conn = Connection::open_in_memory().expect("in-memory db");
        migrate(&conn).expect("migrate");
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM credentials", [], |row| row.get(0))
            .expect("count");
        assert_eq!(count, 0);
    }
}
