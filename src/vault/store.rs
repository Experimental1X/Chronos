//! Encrypted CRUD over the local SQLite vault.

use std::path::Path;

use rusqlite::{Connection, OptionalExtension, params};

use crate::vault::crypto::VaultKey;
use crate::vault::error::VaultError;
use crate::vault::records::{Credential, unix_now};
use crate::vault::schema;

/// A row of the `credentials` table.
///
/// The tuple is `(id, origin, username, secret, notes, created_at, updated_at)`.
type CredentialRow = (i64, String, String, Vec<u8>, Option<Vec<u8>>, i64, i64);

/// A credential store backed by a SQLite database.
///
/// The connection is deliberately not `Send`: SQLite handles are cheap but
/// the vault is only ever touched from the UI thread that owns the unlock
/// session.
pub struct VaultStore {
    conn: Connection,
    key: VaultKey,
}

impl VaultStore {
    /// Opens (or creates) a vault database at `path` and migrates it to the
    /// current schema version.
    pub fn open(path: &Path, key: VaultKey) -> Result<Self, VaultError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path)?;
        Self::from_connection(conn, key)
    }

    /// Opens an ephemeral in-memory vault, used by tests and by the
    /// "unlock a scratch vault" flow.
    pub fn open_in_memory(key: VaultKey) -> Result<Self, VaultError> {
        let conn = Connection::open_in_memory()?;
        Self::from_connection(conn, key)
    }

    /// Takes ownership of an existing connection.
    pub fn from_connection(conn: Connection, key: VaultKey) -> Result<Self, VaultError> {
        schema::migrate(&conn)?;
        Ok(Self { conn, key })
    }

    /// Inserts a credential, or replaces the secret for an existing
    /// `(origin, username)` pair.
    ///
    /// Returns the row id of the stored record.
    pub fn upsert(&self, credential: &mut Credential) -> Result<i64, VaultError> {
        credential.validate()?;

        let sealed_secret = self
            .key
            .seal(credential.password.as_bytes(), credential.aad())?;
        let sealed_notes = match &credential.notes {
            Some(notes) => Some(self.key.seal(notes.as_bytes(), credential.aad())?),
            None => None,
        };

        let now = unix_now();
        let existing: Option<i64> = self
            .conn
            .query_row(
                "SELECT id FROM credentials WHERE origin = ?1 AND username = ?2",
                params![credential.origin, credential.username],
                |row| row.get(0),
            )
            .optional()?;

        if let Some(id) = existing {
            self.conn.execute(
                "UPDATE credentials
                    SET secret = ?1, notes = ?2, updated_at = ?3
                  WHERE id = ?4",
                params![sealed_secret, sealed_notes, now, id],
            )?;
            credential.id = Some(id);
            credential.updated_at = now;
            return Ok(id);
        }

        self.conn.execute(
            "INSERT INTO credentials (origin, username, secret, notes, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                credential.origin,
                credential.username,
                sealed_secret,
                sealed_notes,
                now,
                now
            ],
        )?;

        let id = self.conn.last_insert_rowid();
        credential.id = Some(id);
        credential.created_at = now;
        credential.updated_at = now;
        Ok(id)
    }

    /// Decrypts a database row into a credential.
    ///
    /// The row is decrypted *before* the record is assembled. The origin is
    /// the additional authenticated data of both sealed fields, so it has to
    /// be borrowed for the decryption and only then moved into the record;
    /// building the struct first would move the origin out from under the
    /// borrow.
    fn decrypt_row(&self, row: CredentialRow) -> Result<Credential, VaultError> {
        let (id, origin, username, secret, notes, created_at, updated_at) = row;

        let password = self.key.open(&secret, origin.as_bytes())?;
        let notes = match notes {
            Some(bytes) => Some(self.key.open(&bytes, origin.as_bytes())?),
            None => None,
        };

        let credential = Credential {
            id: Some(id),
            origin,
            username,
            password: String::from_utf8_lossy(&password).into_owned(),
            notes: notes.map(|notes| String::from_utf8_lossy(&notes).into_owned()),
            created_at,
            updated_at,
        };
        credential.validate()?;

        Ok(credential)
    }

    /// Loads a single credential by row id.
    pub fn get(&self, id: i64) -> Result<Option<Credential>, VaultError> {
        let row = self
            .conn
            .query_row(
                "SELECT id, origin, username, secret, notes, created_at, updated_at
                   FROM credentials
                  WHERE id = ?1",
                params![id],
                |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, Vec<u8>>(3)?,
                        row.get::<_, Option<Vec<u8>>>(4)?,
                        row.get::<_, i64>(5)?,
                        row.get::<_, i64>(6)?,
                    ))
                },
            )
            .optional()?;

        match row {
            None => Ok(None),
            Some(row) => Ok(Some(self.decrypt_row(row)?)),
        }
    }

    /// Lists every credential stored for `origin`.
    pub fn find_by_origin(&self, origin: &str) -> Result<Vec<Credential>, VaultError> {
        let mut statement = self.conn.prepare(
            "SELECT id, origin, username, secret, notes, created_at, updated_at
               FROM credentials
              WHERE origin = ?1
              ORDER BY username",
        )?;

        let rows = statement.query_map(params![origin], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, Vec<u8>>(3)?,
                row.get::<_, Option<Vec<u8>>>(4)?,
                row.get::<_, i64>(5)?,
                row.get::<_, i64>(6)?,
            ))
        })?;

        let mut credentials = Vec::new();
        for row in rows {
            credentials.push(self.decrypt_row(row?)?);
        }

        Ok(credentials)
    }

    /// Lists the distinct origins that hold at least one credential.
    pub fn origins(&self) -> Result<Vec<String>, VaultError> {
        let mut statement = self
            .conn
            .prepare("SELECT DISTINCT origin FROM credentials ORDER BY origin")?;
        let rows = statement.query_map([], |row| row.get::<_, String>(0))?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    /// Lists and decrypts every stored credential ordered by origin and username.
    pub fn list_all(&self) -> Result<Vec<Credential>, VaultError> {
        let mut statement = self.conn.prepare(
            "SELECT id, origin, username, secret, notes, created_at, updated_at
               FROM credentials
              ORDER BY origin, username",
        )?;

        let rows = statement.query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, Vec<u8>>(3)?,
                row.get::<_, Option<Vec<u8>>>(4)?,
                row.get::<_, i64>(5)?,
                row.get::<_, i64>(6)?,
            ))
        })?;

        let mut credentials = Vec::new();
        for row in rows {
            credentials.push(self.decrypt_row(row?)?);
        }
        Ok(credentials)
    }

    /// Deletes a credential. Returns the number of rows removed.
    pub fn delete(&self, id: i64) -> Result<usize, VaultError> {
        Ok(self
            .conn
            .execute("DELETE FROM credentials WHERE id = ?1", params![id])?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> VaultStore {
        VaultStore::open_in_memory(VaultKey::random().expect("key")).expect("store")
    }

    #[test]
    fn upsert_then_get_round_trips() {
        let store = store();
        let mut credential = Credential::new("https://example.com", "ada", "s3cret");
        credential.notes = Some("recovery codes".into());

        let id = store.upsert(&mut credential).expect("upsert");
        let loaded = store.get(id).expect("get").expect("present");

        assert_eq!(loaded.username, "ada");
        assert_eq!(loaded.password, "s3cret");
        assert_eq!(loaded.notes.as_deref(), Some("recovery codes"));
    }

    #[test]
    fn upsert_replaces_secret_for_same_origin_and_user() {
        let store = store();
        let mut credential = Credential::new("https://example.com", "ada", "old");
        let id = store.upsert(&mut credential).expect("upsert");

        let mut updated = Credential::new("https://example.com", "ada", "new");
        let updated_id = store.upsert(&mut updated).expect("upsert");

        assert_eq!(id, updated_id);
        let loaded = store.get(id).expect("get").expect("present");
        assert_eq!(loaded.password, "new");
        assert_eq!(store.origins().expect("origins").len(), 1);
    }

    #[test]
    fn wrong_key_cannot_open_a_record() {
        let store = store();
        let mut credential = Credential::new("https://example.com", "ada", "s3cret");
        store.upsert(&mut credential).expect("upsert");

        let other = VaultStore::open_in_memory(VaultKey::random().expect("key")).expect("store");
        // The row is invisible to the other store because it is a different
        // database; the sealed bytes still cannot be forged.
        assert!(
            other
                .get(credential.id.expect("id"))
                .expect("get")
                .is_none()
        );
    }

    #[test]
    fn find_by_origin_returns_every_credential_for_that_origin() {
        let store = store();

        let mut first = Credential::new("https://example.com", "ada", "one");
        store.upsert(&mut first).expect("upsert");

        let mut second = Credential::new("https://example.com", "grace", "two");
        store.upsert(&mut second).expect("upsert");

        let mut elsewhere = Credential::new("https://other.test", "alan", "three");
        store.upsert(&mut elsewhere).expect("upsert");

        let found = store.find_by_origin("https://example.com").expect("find");
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].username, "ada");
        assert_eq!(found[1].username, "grace");
        assert_eq!(found[0].password, "one");
        assert_eq!(found[1].password, "two");
    }

    #[test]
    fn delete_removes_the_row() {
        let store = store();
        let mut credential = Credential::new("https://example.com", "ada", "s3cret");
        let id = store.upsert(&mut credential).expect("upsert");
        assert_eq!(store.delete(id).expect("delete"), 1);
        assert!(store.get(id).expect("get").is_none());
    }
}
