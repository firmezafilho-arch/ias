//! Banco de dados local (SQLite, arquivo `nexus.db` na pasta de dados do app).
//!
//! - WAL ligado: leituras não bloqueiam escritas.
//! - Migrações versionadas por `PRAGMA user_version`.
//! - O índice do cofre guarda só metadados. A chave em si nunca entra no banco.

use crate::error::AppResult;
use rusqlite::{params, Connection, OptionalExtension};
use std::path::Path;
use std::sync::{Arc, Mutex};

const MIGRATIONS: &[&str] = &[
    // v1 — Etapa 0: configurações e índice do cofre
    r#"
    CREATE TABLE IF NOT EXISTS kv (
        key        TEXT PRIMARY KEY,
        value      TEXT NOT NULL,
        updated_at INTEGER NOT NULL DEFAULT (unixepoch())
    );
    CREATE TABLE IF NOT EXISTS vault_index (
        id         TEXT PRIMARY KEY,
        provider   TEXT NOT NULL,
        label      TEXT NOT NULL,
        hint       TEXT NOT NULL,
        created_at INTEGER NOT NULL DEFAULT (unixepoch())
    );
    "#,
    // v2 — núcleo de IA: modelo detectado e último teste
    r#"
    ALTER TABLE vault_index ADD COLUMN model TEXT NOT NULL DEFAULT '';
    ALTER TABLE vault_index ADD COLUMN last_ok INTEGER;
    ALTER TABLE vault_index ADD COLUMN last_error TEXT;
    ALTER TABLE vault_index ADD COLUMN last_tested_at INTEGER;
    ALTER TABLE vault_index ADD COLUMN last_latency_ms INTEGER;
    ALTER TABLE vault_index ADD COLUMN last_reply TEXT;
    ALTER TABLE vault_index ADD COLUMN detect_note TEXT NOT NULL DEFAULT '';
    "#,
];

#[derive(Debug, Clone)]
pub struct VaultRow {
    pub id: String,
    pub provider: String,
    pub label: String,
    pub hint: String,
    pub created_at: i64,
    pub model: String,
    pub last_ok: Option<bool>,
    pub last_error: Option<String>,
    pub last_tested_at: Option<i64>,
    pub last_latency_ms: Option<i64>,
    pub last_reply: Option<String>,
    pub detect_note: String,
}

#[derive(Clone)]
pub struct Database {
    conn: Arc<Mutex<Connection>>,
}

impl Database {
    pub fn open(path: &Path) -> AppResult<Self> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let conn = Connection::open(path)?;
        Self::init(conn)
    }

    #[cfg(test)]
    pub fn open_in_memory() -> AppResult<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> AppResult<Self> {
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA foreign_keys = ON;
             PRAGMA busy_timeout = 3000;",
        )?;
        let db = Self { conn: Arc::new(Mutex::new(conn)) };
        db.migrate()?;
        Ok(db)
    }

    fn migrate(&self) -> AppResult<()> {
        let mut conn = self.conn.lock().expect("db lock");
        let current: usize = conn.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))? as usize;
        for (i, sql) in MIGRATIONS.iter().enumerate().skip(current) {
            let tx = conn.transaction()?;
            tx.execute_batch(sql)?;
            tx.pragma_update(None, "user_version", (i + 1) as i64)?;
            tx.commit()?;
            tracing::info!(version = i + 1, "migração aplicada");
        }
        Ok(())
    }

    pub fn schema_version(&self) -> AppResult<i64> {
        let conn = self.conn.lock().expect("db lock");
        Ok(conn.query_row("PRAGMA user_version", [], |r| r.get(0))?)
    }

    pub fn kv_get(&self, key: &str) -> AppResult<Option<String>> {
        let conn = self.conn.lock().expect("db lock");
        Ok(conn
            .query_row("SELECT value FROM kv WHERE key = ?1", params![key], |r| r.get(0))
            .optional()?)
    }

    pub fn kv_set(&self, key: &str, value: &str) -> AppResult<()> {
        let conn = self.conn.lock().expect("db lock");
        conn.execute(
            "INSERT INTO kv (key, value, updated_at) VALUES (?1, ?2, unixepoch())
             ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn vault_index_upsert(
        &self,
        id: &str,
        provider: &str,
        label: &str,
        hint: &str,
        model: &str,
        detect_note: &str,
    ) -> AppResult<()> {
        let conn = self.conn.lock().expect("db lock");
        conn.execute(
            "INSERT INTO vault_index (id, provider, label, hint, model, detect_note)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(id) DO UPDATE SET
               provider = excluded.provider,
               label = excluded.label,
               hint = excluded.hint,
               model = excluded.model,
               detect_note = excluded.detect_note",
            params![id, provider, label, hint, model, detect_note],
        )?;
        Ok(())
    }

    pub fn vault_index_set_probe(
        &self,
        id: &str,
        provider: &str,
        model: &str,
        detect_note: &str,
    ) -> AppResult<()> {
        let conn = self.conn.lock().expect("db lock");
        let detect_note = crate::detect::scrub(detect_note);
        conn.execute(
            "UPDATE vault_index SET provider = ?2, model = ?3, detect_note = ?4 WHERE id = ?1",
            params![id, provider, model, detect_note],
        )?;
        Ok(())
    }

    pub fn vault_index_set_test(
        &self,
        id: &str,
        ok: bool,
        error: Option<&str>,
        latency_ms: i64,
        reply: Option<&str>,
        provider: &str,
        model: &str,
    ) -> AppResult<()> {
        let conn = self.conn.lock().expect("db lock");
        let error = error.map(crate::detect::scrub);
        let reply = reply.map(crate::detect::scrub);
        conn.execute(
            "UPDATE vault_index SET
               last_ok = ?2,
               last_error = ?3,
               last_tested_at = unixepoch(),
               last_latency_ms = ?4,
               last_reply = ?5,
               provider = ?6,
               model = ?7
             WHERE id = ?1",
            params![id, ok as i64, error, latency_ms, reply, provider, model],
        )?;
        Ok(())
    }

    pub fn vault_index_remove(&self, id: &str) -> AppResult<()> {
        let conn = self.conn.lock().expect("db lock");
        conn.execute("DELETE FROM vault_index WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn vault_index_get(&self, id: &str) -> AppResult<Option<VaultRow>> {
        Ok(self.vault_index_list()?.into_iter().find(|r| r.id == id))
    }

    pub fn vault_index_list(&self) -> AppResult<Vec<VaultRow>> {
        let conn = self.conn.lock().expect("db lock");
        let mut stmt = conn.prepare(
            "SELECT id, provider, label, hint, created_at, model, last_ok, last_error,
                    last_tested_at, last_latency_ms, last_reply, detect_note
             FROM vault_index ORDER BY created_at, id",
        )?;
        let rows = stmt
            .query_map([], |r| {
                let last_ok: Option<i64> = r.get(6)?;
                Ok(VaultRow {
                    id: r.get(0)?,
                    provider: r.get(1)?,
                    label: r.get(2)?,
                    hint: r.get(3)?,
                    created_at: r.get(4)?,
                    model: r.get(5)?,
                    last_ok: last_ok.map(|v| v != 0),
                    last_error: r.get(7)?,
                    last_tested_at: r.get(8)?,
                    last_latency_ms: r.get(9)?,
                    last_reply: r.get(10)?,
                    detect_note: r.get(11)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migra_e_guarda_valores() {
        let db = Database::open_in_memory().unwrap();
        assert_eq!(db.schema_version().unwrap(), MIGRATIONS.len() as i64);
        assert_eq!(db.kv_get("x").unwrap(), None);
        db.kv_set("x", "1").unwrap();
        db.kv_set("x", "2").unwrap();
        assert_eq!(db.kv_get("x").unwrap().as_deref(), Some("2"));
    }

    #[test]
    fn migracao_e_idempotente_em_arquivo() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.db");
        {
            let db = Database::open(&path).unwrap();
            db.kv_set("a", "b").unwrap();
        }
        let db = Database::open(&path).unwrap();
        assert_eq!(db.kv_get("a").unwrap().as_deref(), Some("b"));
        assert_eq!(db.schema_version().unwrap(), MIGRATIONS.len() as i64);
    }

    #[test]
    fn indice_do_cofre_guarda_modelo_e_teste() {
        let db = Database::open_in_memory().unwrap();
        db.vault_index_upsert("k1", "anthropic", "Pessoal", "sk-a…9xYz", "claude", "prefixo").unwrap();
        db.vault_index_set_test("k1", true, None, 120, Some("ok"), "anthropic", "claude-haiku").unwrap();
        let list = db.vault_index_list().unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].model, "claude-haiku");
        assert_eq!(list[0].last_ok, Some(true));
        db.vault_index_remove("k1").unwrap();
        assert!(db.vault_index_list().unwrap().is_empty());
    }
}
