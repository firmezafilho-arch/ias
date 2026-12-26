//! Comandos que a interface pode chamar (`invoke("nome", {...})`).

use crate::council::{self, CouncilRun, RoleAssign};
use crate::detect::{self, PrefixGuess};
use crate::diagnostics::{self, Diagnostics};
use crate::error::{AppError, AppResult};
use crate::llm::{self, ChatResult, ProbeResult};
use crate::settings::AppSettings;
use crate::state::AppState;
use crate::vault::{self, VaultEntry};
use tauri::{AppHandle, State, WebviewWindow};
use tauri_plugin_autostart::ManagerExt;

#[tauri::command]
pub fn app_ready(window: WebviewWindow, state: State<'_, AppState>) -> AppResult<u64> {
    let ms = state.mark_ready();
    let launched_by_autostart = std::env::args().any(|a| a == "--minimized");
    let start_hidden = launched_by_autostart && state.settings().start_minimized;
    if !start_hidden {
        window.show()?;
        window.set_focus()?;
    }
    tracing::info!(startup_ms = ms, start_hidden, "interface pronta");
    Ok(ms)
}

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> AppSettings {
    state.settings()
}

#[tauri::command]
pub fn save_settings(app: AppHandle, state: State<'_, AppState>, settings: AppSettings) -> AppResult<AppSettings> {
    settings.validate()?;
    let previous = state.settings();

    if previous.start_with_windows != settings.start_with_windows {
        let autolaunch = app.autolaunch();
        let result = if settings.start_with_windows { autolaunch.enable() } else { autolaunch.disable() };
        result.map_err(|e| AppError::Invalid(format!("Não consegui alterar o início com o Windows: {e}")))?;
    }

    settings.save(&state.db)?;
    state.set_settings(settings.clone());
    tracing::info!("configurações salvas");
    Ok(settings)
}

#[tauri::command]
pub fn vault_list(state: State<'_, AppState>) -> AppResult<Vec<VaultEntry>> {
    vault::list(&state.db)
}

#[tauri::command]
pub fn vault_detect(key: String) -> PrefixGuess {
    detect::guess_from_key(&key)
}

/// Guarda a chave e faz o probe real para confirmar provedor e modelo.
#[tauri::command]
pub async fn vault_connect(state: State<'_, AppState>, key: String, label: String) -> AppResult<VaultEntry> {
    let entry = vault::add(&state.db, &state.data_dir, &key, &label)?;
    match probe_entry(&state, &entry.id).await {
        Ok(updated) => Ok(updated),
        Err(e) => {
            tracing::warn!(id = %entry.id, error = %detect::scrub(&e.to_string()), "probe inicial falhou; chave ficou guardada");
            Ok(entry)
        }
    }
}

#[tauri::command]
pub fn vault_remove(state: State<'_, AppState>, id: String) -> AppResult<()> {
    vault::remove(&state.db, &state.data_dir, &id)
}

fn clip_note(s: &str) -> String {
    let t = s.trim();
    if t.chars().count() <= 180 { t.to_string() } else { t.chars().take(180).collect::<String>() + "…" }
}

async fn probe_entry(state: &AppState, id: &str) -> AppResult<VaultEntry> {
    let row = state.db.vault_index_get(id)?.ok_or_else(|| AppError::Invalid("Chave não encontrada.".into()))?;
    let secret = vault::read_secret(&state.data_dir, id)?;
    let guess = detect::guess_from_key(&secret);
    let result: ProbeResult = if guess.exclusive {
        llm::probe_one(&state.http, guess.provider.as_deref().unwrap_or(&row.provider), &secret).await
    } else {
        llm::probe_candidates(&state.http, &guess.candidates, &secret).await
    };
    if result.ok {
        drop(secret);
        vault::update_probe(&state.db, id, &result.provider, &result.model, &detect::scrub(&result.note))
    } else {
        let note = result
            .error
            .map(|e| clip_note(&detect::redact(&e, &secret)))
            .unwrap_or_else(|| "Probe não confirmou o provedor.".into());
        drop(secret);
        vault::update_probe(&state.db, id, &row.provider, &row.model, &note)
    }
}

#[tauri::command]
pub async fn vault_probe(state: State<'_, AppState>, id: String) -> AppResult<VaultEntry> {
    probe_entry(&state, &id).await
}

/// Teste real: envia um pedido mínimo à API e devolve o resultado.
#[tauri::command]
pub async fn vault_test(state: State<'_, AppState>, id: String) -> AppResult<ChatResult> {
    let mut row = state.db.vault_index_get(&id)?.ok_or_else(|| AppError::Invalid("Chave não encontrada.".into()))?;
    if row.provider == "desconhecido" || row.model.is_empty() {
        let _ = probe_entry(&state, &id).await?;
        row = state.db.vault_index_get(&id)?.ok_or_else(|| AppError::Invalid("Chave não encontrada.".into()))?;
    }
    if row.provider == "desconhecido" {
        return Err(AppError::Invalid("Ainda não reconheci o provedor desta chave. Tente detectar de novo.".into()));
    }
    let secret = vault::read_secret(&state.data_dir, &id)?;
    let mut result = llm::test_connection(&state.http, &row.provider, &secret, &row.model).await;
    result.reply = detect::redact(&result.reply, &secret);
    result.error = result.error.map(|e| detect::redact(&e, &secret));
    drop(secret);
    state.db.vault_index_set_test(
        &id,
        result.ok,
        result.error.as_deref(),
        result.latency_ms as i64,
        if result.reply.is_empty() { None } else { Some(result.reply.as_str()) },
        &result.provider,
        &result.model,
    )?;
    tracing::info!(%id, ok = result.ok, provider = %result.provider, model = %result.model, latency_ms = result.latency_ms, "teste de conexão");
    Ok(result)
}

#[tauri::command]
pub fn council_start(state: State<'_, AppState>, task: String, roles: RoleAssign) -> AppResult<CouncilRun> {
    council::start_pipeline(
        state.council.clone(),
        state.http.clone(),
        state.data_dir.clone(),
        state.db.clone(),
        task,
        roles,
    )
}

#[tauri::command]
pub fn council_compare(state: State<'_, AppState>, task: String, ids: Vec<String>) -> AppResult<CouncilRun> {
    council::start_compare(
        state.council.clone(),
        state.http.clone(),
        state.data_dir.clone(),
        state.db.clone(),
        task,
        ids,
    )
}

#[tauri::command]
pub fn council_status(state: State<'_, AppState>, id: String) -> AppResult<CouncilRun> {
    state.council.get(&id).ok_or_else(|| AppError::Invalid("Essa execução não foi encontrada.".into()))
}

#[tauri::command]
pub async fn get_diagnostics(state: State<'_, AppState>) -> AppResult<Diagnostics> {
    let (memory_mb, process_count) = tauri::async_runtime::spawn_blocking(diagnostics::memory_tree_mb)
        .await
        .map_err(|e| AppError::Invalid(e.to_string()))?;
    Ok(Diagnostics {
        version: env!("CARGO_PKG_VERSION").into(),
        startup_ms: state.startup_ms(),
        memory_mb,
        process_count,
        cpu_cores: std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1),
        os: diagnostics::os_label(),
        data_dir: state.data_dir.display().to_string(),
        log_dir: state.log_dir.display().to_string(),
        db_schema: state.db.schema_version()?,
        uptime_s: state.uptime_s(),
    })
}

#[tauri::command]
pub fn log_from_ui(level: String, message: String) {
    let message: String = detect::scrub(&message).chars().take(2000).collect();
    match level.as_str() {
        "error" => tracing::error!(target: "ui", "{message}"),
        "warn" => tracing::warn!(target: "ui", "{message}"),
        _ => tracing::info!(target: "ui", "{message}"),
    }
}

#[tauri::command]
pub fn open_folder(state: State<'_, AppState>, which: String) -> AppResult<()> {
    let path = match which.as_str() {
        "data" => &state.data_dir,
        "logs" => &state.log_dir,
        _ => return Err(AppError::Invalid("Pasta desconhecida".into())),
    };
    #[cfg(windows)]
    let program = "explorer";
    #[cfg(target_os = "macos")]
    let program = "open";
    #[cfg(all(unix, not(target_os = "macos")))]
    let program = "xdg-open";
    std::process::Command::new(program).arg(path).spawn()?;
    Ok(())
}
