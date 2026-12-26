//! Mesa de colaboração: pesquisar → criticar → escrever.
//! Inspirado em Parley/Trident (papéis distintos) e no juiz do Multi/TypingMind.

use crate::error::{AppError, AppResult};
use crate::llm::{self, ChatResult};
use crate::vault;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoleAssign {
    pub research_id: String,
    pub critique_id: String,
    pub write_id: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StageState {
    pub id: String,
    pub title: String,
    pub status: String,
    pub agent_label: String,
    pub provider: String,
    pub model: String,
    pub text: String,
    pub error: Option<String>,
    pub latency_ms: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CouncilRun {
    pub id: String,
    pub task: String,
    pub status: String,
    pub stages: Vec<StageState>,
    pub compare: Vec<ChatResult>,
    pub final_text: String,
    pub error: Option<String>,
}

#[derive(Clone)]
pub struct CouncilHub {
    inner: Arc<Mutex<HashMap<String, CouncilRun>>>,
}

impl CouncilHub {
    pub fn new() -> Self {
        Self { inner: Arc::new(Mutex::new(HashMap::new())) }
    }

    pub fn get(&self, id: &str) -> Option<CouncilRun> {
        self.inner.lock().expect("council lock").get(id).cloned()
    }

    fn put(&self, run: CouncilRun) {
        self.inner.lock().expect("council lock").insert(run.id.clone(), run);
    }

    fn update<F: FnOnce(&mut CouncilRun)>(&self, id: &str, f: F) {
        if let Some(run) = self.inner.lock().expect("council lock").get_mut(id) {
            f(run);
        }
    }
}

fn new_id() -> String {
    format!("run-{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0))
}

pub fn start_pipeline(
    hub: CouncilHub,
    http: reqwest::Client,
    db_path_hint: PathBuf,
    db: crate::db::Database,
    task: String,
    roles: RoleAssign,
) -> AppResult<CouncilRun> {
    let task = task.trim().to_string();
    if task.len() < 4 {
        return Err(AppError::Invalid("Descreva a tarefa com um pouco mais de detalhe.".into()));
    }
    let research = db.vault_index_get(&roles.research_id)?.ok_or_else(|| AppError::Invalid("Escolha a IA pesquisadora.".into()))?;
    let critique = db.vault_index_get(&roles.critique_id)?.ok_or_else(|| AppError::Invalid("Escolha a IA crítica.".into()))?;
    let writer = db.vault_index_get(&roles.write_id)?.ok_or_else(|| AppError::Invalid("Escolha a IA redatora.".into()))?;

    let run = CouncilRun {
        id: new_id(),
        task: task.clone(),
        status: "running".into(),
        stages: vec![
            StageState { id: "research".into(), title: "Pesquisar".into(), status: "running".into(), agent_label: research.label.clone(), provider: research.provider.clone(), model: research.model.clone(), text: String::new(), error: None, latency_ms: None },
            StageState { id: "critique".into(), title: "Criticar".into(), status: "waiting".into(), agent_label: critique.label.clone(), provider: critique.provider.clone(), model: critique.model.clone(), text: String::new(), error: None, latency_ms: None },
            StageState { id: "write".into(), title: "Escrever".into(), status: "waiting".into(), agent_label: writer.label.clone(), provider: writer.provider.clone(), model: writer.model.clone(), text: String::new(), error: None, latency_ms: None },
        ],
        compare: vec![],
        final_text: String::new(),
        error: None,
    };
    hub.put(run.clone());

    let hub2 = hub.clone();
    let run_id = run.id.clone();
    tauri::async_runtime::spawn(async move {
        let data_dir = db_path_hint;
        let research_key = match vault::read_secret(&data_dir, &research.id) {
            Ok(k) => k,
            Err(e) => {
                hub2.update(&run_id, |r| { r.status = "error".into(); r.error = Some(e.to_string()); });
                return;
            }
        };
        let research_prompt = format!(
            "Tarefa do usuário:\n{task}\n\nPesquise o tema. Traga fatos, ângulos, restrições e o que ainda é incerto. Não escreva a resposta final."
        );
        let r1 = llm::chat(
            &http,
            &research.provider,
            &research_key,
            &research.model,
            "Você é a IA pesquisadora de uma mesa com outras IAs. Seja precisa, cite incertezas e organize em tópicos.",
            &research_prompt,
            1200,
        ).await;
        drop(research_key);
        if !r1.ok {
            hub2.update(&run_id, |run| {
                run.status = "error".into();
                run.error = r1.error.clone();
                run.stages[0].status = "error".into();
                run.stages[0].error = r1.error.clone();
                run.stages[0].latency_ms = Some(r1.latency_ms);
            });
            return;
        }
        hub2.update(&run_id, |run| {
            run.stages[0].status = "done".into();
            run.stages[0].text = r1.reply.clone();
            run.stages[0].latency_ms = Some(r1.latency_ms);
            run.stages[1].status = "running".into();
        });

        let critique_key = match vault::read_secret(&data_dir, &critique.id) {
            Ok(k) => k,
            Err(e) => {
                hub2.update(&run_id, |r| { r.status = "error".into(); r.error = Some(e.to_string()); });
                return;
            }
        };
        let critique_prompt = format!(
            "Tarefa do usuário:\n{task}\n\nPesquisa recebida:\n{}\n\nCritique: aponte furos, vieses, o que falta e o que deve ser corrigido antes da redação.",
            r1.reply
        );
        let r2 = llm::chat(
            &http,
            &critique.provider,
            &critique_key,
            &critique.model,
            "Você é a IA crítica. Seja rigorosa, específica e útil. Não reescreva o texto final.",
            &critique_prompt,
            1000,
        ).await;
        drop(critique_key);
        if !r2.ok {
            hub2.update(&run_id, |run| {
                run.status = "error".into();
                run.error = r2.error.clone();
                run.stages[1].status = "error".into();
                run.stages[1].error = r2.error.clone();
                run.stages[1].latency_ms = Some(r2.latency_ms);
            });
            return;
        }
        hub2.update(&run_id, |run| {
            run.stages[1].status = "done".into();
            run.stages[1].text = r2.reply.clone();
            run.stages[1].latency_ms = Some(r2.latency_ms);
            run.stages[2].status = "running".into();
        });

        let write_key = match vault::read_secret(&data_dir, &writer.id) {
            Ok(k) => k,
            Err(e) => {
                hub2.update(&run_id, |r| { r.status = "error".into(); r.error = Some(e.to_string()); });
                return;
            }
        };
        let write_prompt = format!(
            "Tarefa do usuário:\n{task}\n\nPesquisa:\n{}\n\nCrítica:\n{}\n\nEscreva a resposta final em português, clara e completa, incorporando a crítica.",
            r1.reply, r2.reply
        );
        let r3 = llm::chat(
            &http,
            &writer.provider,
            &write_key,
            &writer.model,
            "Você é a IA redatora. Entregue só a resposta final, bem escrita, sem narrar o processo.",
            &write_prompt,
            1600,
        ).await;
        drop(write_key);
        hub2.update(&run_id, |run| {
            if r3.ok {
                run.stages[2].status = "done".into();
                run.stages[2].text = r3.reply.clone();
                run.stages[2].latency_ms = Some(r3.latency_ms);
                run.final_text = r3.reply;
                run.status = "done".into();
            } else {
                run.stages[2].status = "error".into();
                run.stages[2].error = r3.error.clone();
                run.stages[2].latency_ms = Some(r3.latency_ms);
                run.status = "error".into();
                run.error = r3.error;
            }
        });
    });

    Ok(run)
}

pub fn start_compare(
    hub: CouncilHub,
    http: reqwest::Client,
    data_dir: PathBuf,
    db: crate::db::Database,
    task: String,
    ids: Vec<String>,
) -> AppResult<CouncilRun> {
    let task = task.trim().to_string();
    if task.len() < 4 {
        return Err(AppError::Invalid("Descreva a tarefa com um pouco mais de detalhe.".into()));
    }
    if ids.is_empty() {
        return Err(AppError::Invalid("Conecte pelo menos uma IA para comparar.".into()));
    }
    let mut agents = Vec::new();
    for id in &ids {
        let row = db.vault_index_get(id)?.ok_or_else(|| AppError::Invalid("Uma das IAs escolhidas não está no cofre.".into()))?;
        agents.push(row);
    }
    let run = CouncilRun {
        id: new_id(),
        task: task.clone(),
        status: "running".into(),
        stages: vec![],
        compare: vec![],
        final_text: String::new(),
        error: None,
    };
    hub.put(run.clone());
    let hub2 = hub.clone();
    let run_id = run.id.clone();
    tauri::async_runtime::spawn(async move {
        let mut results = Vec::new();
        for agent in agents {
            let key = match vault::read_secret(&data_dir, &agent.id) {
                Ok(k) => k,
                Err(e) => {
                    results.push(ChatResult {
                        ok: false,
                        provider: agent.provider.clone(),
                        provider_name: crate::providers::display_name(&agent.provider).into(),
                        model: agent.model.clone(),
                        latency_ms: 0,
                        reply: String::new(),
                        error: Some(e.to_string()),
                    });
                    continue;
                }
            };
            let result = llm::chat(
                &http,
                &agent.provider,
                &key,
                &agent.model,
                "Responda em português, com clareza. Esta é uma comparação lado a lado com outras IAs.",
                &task,
                900,
            ).await;
            drop(key);
            results.push(result);
            hub2.update(&run_id, |run| {
                run.compare = results.clone();
            });
        }
        hub2.update(&run_id, |run| {
            run.compare = results;
            run.status = "done".into();
        });
    });
    Ok(run)
}
