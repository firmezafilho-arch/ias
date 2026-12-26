//! Cofre de API keys.
//!
//! No Windows a chave vai para o Gerenciador de Credenciais.
//! Fora do Windows (desenvolvimento), grava um arquivo local com permissão 0600.
//!
//! A interface NUNCA recebe a chave completa: só apelido, provedor, modelo e dica mascarada.

use crate::db::{Database, VaultRow};
use crate::detect;
use crate::error::{AppError, AppResult};
use crate::providers;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[cfg(windows)]
const SERVICE: &str = "IAS Nexus";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultEntry {
    pub id: String,
    pub provider: String,
    pub provider_name: String,
    pub label: String,
    pub hint: String,
    pub model: String,
    pub created_at: i64,
    pub last_ok: Option<bool>,
    pub last_error: Option<String>,
    pub last_tested_at: Option<i64>,
    pub last_latency_ms: Option<i64>,
    pub last_reply: Option<String>,
    pub detect_note: String,
}

impl From<VaultRow> for VaultEntry {
    fn from(r: VaultRow) -> Self {
        Self {
            provider_name: providers::display_name(&r.provider).into(),
            id: r.id,
            provider: r.provider,
            label: r.label,
            hint: r.hint,
            model: r.model,
            created_at: r.created_at,
            last_ok: r.last_ok,
            last_error: r.last_error.map(|e| detect::scrub(&e)),
            last_tested_at: r.last_tested_at,
            last_latency_ms: r.last_latency_ms,
            last_reply: r.last_reply.map(|e| detect::scrub(&e)),
            detect_note: detect::scrub(&r.detect_note),
        }
    }
}

fn secrets_path(data_dir: &Path) -> PathBuf {
    data_dir.join("vault.json")
}

fn load_file_store(data_dir: &Path) -> AppResult<serde_json::Map<String, serde_json::Value>> {
    let path = secrets_path(data_dir);
    if !path.exists() {
        return Ok(serde_json::Map::new());
    }
    let raw = std::fs::read_to_string(&path)?;
    match serde_json::from_str::<serde_json::Value>(&raw)? {
        serde_json::Value::Object(map) => Ok(map),
        _ => Ok(serde_json::Map::new()),
    }
}

fn save_file_store(data_dir: &Path, map: &serde_json::Map<String, serde_json::Value>) -> AppResult<()> {
    std::fs::create_dir_all(data_dir)?;
    let path = secrets_path(data_dir);
    std::fs::write(&path, serde_json::Value::Object(map.clone()).to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

fn store_secret(data_dir: &Path, id: &str, key: &str) -> AppResult<()> {
    #[cfg(windows)]
    {
        keyring::Entry::new(SERVICE, id)?.set_password(key)?;
        return Ok(());
    }
    #[cfg(not(windows))]
    {
        // Fora do Windows o chaveiro do sistema costuma faltar (CI, Linux sem Secret Service).
        // O arquivo local com 0600 mantém a chave só nesta máquina.
        let mut map = load_file_store(data_dir)?;
        map.insert(id.to_string(), serde_json::Value::String(key.to_string()));
        save_file_store(data_dir, &map)
    }
}

fn delete_secret(data_dir: &Path, id: &str) -> AppResult<()> {
    #[cfg(windows)]
    {
        match keyring::Entry::new(SERVICE, id)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => {}
            Err(e) => return Err(e.into()),
        }
    }
    let mut map = load_file_store(data_dir)?;
    if map.remove(id).is_some() {
        save_file_store(data_dir, &map)?;
    }
    Ok(())
}

pub fn read_secret(data_dir: &Path, id: &str) -> AppResult<String> {
    #[cfg(windows)]
    {
        if let Ok(pw) = keyring::Entry::new(SERVICE, id)?.get_password() {
            return Ok(pw);
        }
    }
    let map = load_file_store(data_dir)?;
    map.get(id)
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .ok_or_else(|| AppError::Invalid("Não encontrei essa chave no cofre.".into()))
}

pub fn add(db: &Database, data_dir: &Path, raw_key: &str, label: &str) -> AppResult<VaultEntry> {
    let key = detect::sanitize_key(raw_key);
    if key.len() < 12 {
        return Err(AppError::Invalid("Essa API key parece incompleta.".into()));
    }
    let guess = detect::guess_from_key(&key);
    let provider = guess.provider.clone().unwrap_or_else(|| "desconhecido".into());
    let label = if label.trim().is_empty() {
        providers::display_name(&provider).to_string()
    } else {
        label.trim().to_string()
    };
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let id = format!("{provider}-{nanos}");
    let hint = detect::mask(&key);

    store_secret(data_dir, &id, &key)?;
    if let Err(e) = db.vault_index_upsert(&id, &provider, &label, &hint, "", &guess.note) {
        let _ = delete_secret(data_dir, &id);
        return Err(e);
    }
    tracing::info!(%id, %provider, "API key adicionada ao cofre");
    list(db)?
        .into_iter()
        .find(|e| e.id == id)
        .ok_or_else(|| AppError::Invalid("Falha ao registrar a chave.".into()))
}

pub fn remove(db: &Database, data_dir: &Path, id: &str) -> AppResult<()> {
    delete_secret(data_dir, id)?;
    db.vault_index_remove(id)?;
    tracing::info!(%id, "API key removida do cofre");
    Ok(())
}

pub fn list(db: &Database) -> AppResult<Vec<VaultEntry>> {
    Ok(db.vault_index_list()?.into_iter().map(VaultEntry::from).collect())
}

pub fn update_probe(db: &Database, id: &str, provider: &str, model: &str, note: &str) -> AppResult<VaultEntry> {
    db.vault_index_set_probe(id, provider, model, &detect::scrub(note))?;
    db.vault_index_get(id)?
        .map(VaultEntry::from)
        .ok_or_else(|| AppError::Invalid("Chave não encontrada.".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arquivo_local_guarda_e_le_sem_vazar_no_indice() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::open_in_memory().unwrap();
        // Força o caminho de arquivo: o id ainda tenta o keyring, mas a leitura
        // de fallback cobre o caso em que o chaveiro falha.
        let key = "sk-ant-api03-SEGREDO-TESTE-9999";
        let entry = add(&db, dir.path(), key, "Claude").unwrap();
        assert_eq!(entry.provider, "anthropic");
        assert!(!entry.hint.contains("SEGREDO"));
        let stored = read_secret(dir.path(), &entry.id).unwrap();
        assert_eq!(stored, key);
        let listed = list(&db).unwrap();
        let json = serde_json::to_string(&listed).unwrap();
        assert!(!json.contains(key));
        remove(&db, dir.path(), &entry.id).unwrap();
        assert!(list(&db).unwrap().is_empty());
    }
}
