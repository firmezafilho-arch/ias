//! Chamadas reais às APIs: listar modelos, probe de detecção e Teste/conversa.
//! A chave nunca é logada. Erros passam por `detect::redact`.

use crate::detect;
use crate::error::{AppError, AppResult};
use crate::providers::{self, ApiKind, Provider};
use serde::Serialize;
use serde_json::{json, Value};
use std::time::Instant;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProbeResult {
    pub ok: bool,
    pub provider: String,
    pub provider_name: String,
    pub model: String,
    pub models: Vec<String>,
    pub latency_ms: u64,
    pub note: String,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatResult {
    pub ok: bool,
    pub provider: String,
    pub provider_name: String,
    pub model: String,
    pub latency_ms: u64,
    pub reply: String,
    pub error: Option<String>,
}

fn clip(s: &str, n: usize) -> String {
    let t = s.trim();
    if t.chars().count() <= n {
        t.to_string()
    } else {
        t.chars().take(n).collect::<String>() + "…"
    }
}

fn api_message(body: &str) -> Option<String> {
    let v: Value = serde_json::from_str(body).ok()?;
    v.pointer("/error/message")
        .and_then(|m| m.as_str())
        .or_else(|| v.get("message").and_then(|m| m.as_str()))
        .or_else(|| v.pointer("/error/status").and_then(|m| m.as_str()))
        .map(|s| s.to_string())
}

fn http_error(status: reqwest::StatusCode, body: &str, key: &str) -> String {
    let clean = detect::redact(body, key);
    let detail = api_message(&clean).unwrap_or_else(|| clip(&clean, 180));
    let raw = match status.as_u16() {
        401 | 403 => format!("A API recusou a chave. {detail}"),
        404 => format!("Endpoint não encontrado. {detail}"),
        429 => format!("Limite de uso atingido. {detail}"),
        _ => format!("A API respondeu {}. {detail}", status.as_u16()),
    };
    detect::redact(&raw, key)
}

async fn send(req: reqwest::RequestBuilder, key: &str) -> AppResult<(reqwest::StatusCode, String)> {
    let resp = req.send().await.map_err(|e| {
        AppError::Invalid(detect::redact(&format!("Falha de rede: {e}"), key))
    })?;
    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    Ok((status, body))
}

fn auth_get(client: &reqwest::Client, provider: &Provider, key: &str, url: &str) -> reqwest::RequestBuilder {
    match provider.kind {
        ApiKind::Anthropic => client
            .get(url)
            .header("x-api-key", key)
            .header("anthropic-version", "2023-06-01"),
        ApiKind::Gemini => client.get(url),
        ApiKind::Cohere | ApiKind::OpenAiCompat => client.get(url).bearer_auth(key),
    }
}

fn models_url(provider: &Provider, key: &str) -> String {
    match provider.kind {
        ApiKind::Gemini => format!("{}/models?key={}", provider.base_url, urlencoding_lite(key)),
        ApiKind::Anthropic => format!("{}/v1/models", provider.base_url),
        ApiKind::Cohere => format!("{}/v1/models", provider.base_url),
        ApiKind::OpenAiCompat => format!("{}/models", provider.base_url.trim_end_matches('/')),
    }
}

fn urlencoding_lite(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn parse_models(provider: &Provider, body: &str) -> Vec<String> {
    let Ok(v) = serde_json::from_str::<Value>(body) else { return vec![] };
    match provider.kind {
        ApiKind::Gemini => v
            .get("models")
            .and_then(|m| m.as_array())
            .map(|arr| {
                arr.iter()
                    .filter(|m| {
                        m.get("supportedGenerationMethods")
                            .and_then(|x| x.as_array())
                            .map(|methods| methods.iter().any(|x| x.as_str() == Some("generateContent")))
                            .unwrap_or(true)
                    })
                    .filter_map(|m| m.get("name").and_then(|n| n.as_str()))
                    .map(|n| n.trim_start_matches("models/").to_string())
                    .collect()
            })
            .unwrap_or_default(),
        ApiKind::Cohere => v
            .get("models")
            .and_then(|m| m.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|m| m.get("name").and_then(|n| n.as_str()).map(|s| s.to_string()))
                    .collect()
            })
            .unwrap_or_default(),
        _ => v
            .get("data")
            .and_then(|m| m.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|m| m.get("id").and_then(|n| n.as_str()).map(|s| s.to_string()))
                    .collect()
            })
            .unwrap_or_default(),
    }
}

pub async fn list_models(client: &reqwest::Client, provider: &Provider, key: &str) -> AppResult<Vec<String>> {
    let url = models_url(provider, key);
    let (status, body) = send(auth_get(client, provider, key, &url), key).await?;
    if !status.is_success() {
        return Err(AppError::Invalid(http_error(status, &body, key)));
    }
    Ok(parse_models(provider, &body))
}

/// Tenta um provedor: lista modelos e escolhe um padrão.
pub async fn probe_one(client: &reqwest::Client, provider_id: &str, key: &str) -> ProbeResult {
    let started = Instant::now();
    let Some(provider) = providers::by_id(provider_id) else {
        return ProbeResult {
            ok: false,
            provider: provider_id.into(),
            provider_name: provider_id.into(),
            model: String::new(),
            models: vec![],
            latency_ms: started.elapsed().as_millis() as u64,
            note: String::new(),
            error: Some("Provedor desconhecido.".into()),
        };
    };
    match list_models(client, provider, key).await {
        Ok(models) => {
            let model = providers::pick_model(&models, provider.fallback_model);
            ProbeResult {
                ok: true,
                provider: provider.id.into(),
                provider_name: provider.name.into(),
                model,
                models,
                latency_ms: started.elapsed().as_millis() as u64,
                note: format!("A API de {} aceitou a chave.", provider.name),
                error: None,
            }
        }
        Err(e) => ProbeResult {
            ok: false,
            provider: provider.id.into(),
            provider_name: provider.name.into(),
            model: String::new(),
            models: vec![],
            latency_ms: started.elapsed().as_millis() as u64,
            note: String::new(),
            error: Some(detect::redact(&e.to_string(), key)),
        },
    }
}

/// Probe em sequência pelos candidatos. Para no primeiro que aceitar a chave.
pub async fn probe_candidates(client: &reqwest::Client, candidates: &[String], key: &str) -> ProbeResult {
    let mut last_err = None;
    for id in candidates {
        let result = probe_one(client, id, key).await;
        if result.ok {
            return result;
        }
        last_err = result.error.clone();
        tracing::info!(provider = %id, "probe recusou a chave");
    }
    ProbeResult {
        ok: false,
        provider: candidates.first().cloned().unwrap_or_else(|| "desconhecido".into()),
        provider_name: "Desconhecido".into(),
        model: String::new(),
        models: vec![],
        latency_ms: 0,
        note: "Nenhum provedor candidato aceitou esta chave.".into(),
        error: last_err.or_else(|| Some("Nenhum provedor reconheceu a chave.".into())),
    }
}

fn extract_openai_text(v: &Value) -> String {
    v.pointer("/choices/0/message/content")
        .and_then(|c| c.as_str())
        .or_else(|| v.pointer("/choices/0/text").and_then(|c| c.as_str()))
        .unwrap_or("")
        .to_string()
}

fn extract_anthropic_text(v: &Value) -> String {
    v.get("content")
        .and_then(|c| c.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|b| b.get("text").and_then(|t| t.as_str()))
                .collect::<Vec<_>>()
                .join("")
        })
        .unwrap_or_default()
}

fn extract_gemini_text(v: &Value) -> String {
    v.pointer("/candidates/0/content/parts/0/text")
        .and_then(|t| t.as_str())
        .unwrap_or("")
        .to_string()
}

fn extract_cohere_text(v: &Value) -> String {
    v.pointer("/message/content/0/text")
        .and_then(|t| t.as_str())
        .or_else(|| v.get("text").and_then(|t| t.as_str()))
        .unwrap_or("")
        .to_string()
}

pub async fn chat(
    client: &reqwest::Client,
    provider_id: &str,
    key: &str,
    model: &str,
    system: &str,
    user: &str,
    max_tokens: u32,
) -> ChatResult {
    let started = Instant::now();
    let Some(provider) = providers::by_id(provider_id) else {
        return ChatResult {
            ok: false,
            provider: provider_id.into(),
            provider_name: provider_id.into(),
            model: model.into(),
            latency_ms: 0,
            reply: String::new(),
            error: Some("Provedor desconhecido.".into()),
        };
    };
    let model = if model.trim().is_empty() { provider.fallback_model } else { model };

    let result = match provider.kind {
        ApiKind::OpenAiCompat => {
            let url = format!("{}/chat/completions", provider.base_url.trim_end_matches('/'));
            let mut body = json!({
                "model": model,
                "messages": [
                    {"role": "system", "content": system},
                    {"role": "user", "content": user}
                ],
                "max_tokens": max_tokens,
                "temperature": 0.2
            });
            if provider.id == "openrouter" {
                body["provider"] = json!({"allow_fallbacks": true});
            }
            let req = client
                .post(url)
                .bearer_auth(key)
                .header("HTTP-Referer", "https://ias-nexus.local")
                .header("X-Title", "IAS Nexus")
                .json(&body);
            match send(req, key).await {
                Ok((status, text)) if status.is_success() => {
                    let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
                    Ok(extract_openai_text(&v))
                }
                Ok((status, text)) => Err(http_error(status, &text, key)),
                Err(e) => Err(e.to_string()),
            }
        }
        ApiKind::Anthropic => {
            let url = format!("{}/v1/messages", provider.base_url);
            let body = json!({
                "model": model,
                "max_tokens": max_tokens,
                "system": system,
                "messages": [{"role": "user", "content": user}]
            });
            let req = client
                .post(url)
                .header("x-api-key", key)
                .header("anthropic-version", "2023-06-01")
                .json(&body);
            match send(req, key).await {
                Ok((status, text)) if status.is_success() => {
                    let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
                    Ok(extract_anthropic_text(&v))
                }
                Ok((status, text)) => Err(http_error(status, &text, key)),
                Err(e) => Err(e.to_string()),
            }
        }
        ApiKind::Gemini => {
            let url = format!(
                "{}/models/{}:generateContent?key={}",
                provider.base_url,
                model,
                urlencoding_lite(key)
            );
            let body = json!({
                "systemInstruction": {"parts": [{"text": system}]},
                "contents": [{"role": "user", "parts": [{"text": user}]}],
                "generationConfig": {"maxOutputTokens": max_tokens, "temperature": 0.2}
            });
            match send(client.post(url).json(&body), key).await {
                Ok((status, text)) if status.is_success() => {
                    let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
                    Ok(extract_gemini_text(&v))
                }
                Ok((status, text)) => Err(http_error(status, &text, key)),
                Err(e) => Err(e.to_string()),
            }
        }
        ApiKind::Cohere => {
            let url = format!("{}/v2/chat", provider.base_url);
            let body = json!({
                "model": model,
                "messages": [
                    {"role": "system", "content": system},
                    {"role": "user", "content": user}
                ],
                "max_tokens": max_tokens
            });
            match send(client.post(url).bearer_auth(key).json(&body), key).await {
                Ok((status, text)) if status.is_success() => {
                    let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
                    Ok(extract_cohere_text(&v))
                }
                Ok((status, text)) => Err(http_error(status, &text, key)),
                Err(e) => Err(e.to_string()),
            }
        }
    };

    match result {
        Ok(reply) => ChatResult {
            ok: true,
            provider: provider.id.into(),
            provider_name: provider.name.into(),
            model: model.into(),
            latency_ms: started.elapsed().as_millis() as u64,
            reply: detect::redact(reply.trim(), key),
            error: None,
        },
        Err(error) => ChatResult {
            ok: false,
            provider: provider.id.into(),
            provider_name: provider.name.into(),
            model: model.into(),
            latency_ms: started.elapsed().as_millis() as u64,
            reply: String::new(),
            error: Some(detect::redact(&error, key)),
        },
    }
}

pub async fn test_connection(
    client: &reqwest::Client,
    provider_id: &str,
    key: &str,
    model: &str,
) -> ChatResult {
    chat(
        client,
        provider_id,
        key,
        model,
        "Você é um verificador de conexão. Responda de forma mínima.",
        "Responda apenas com a palavra ok.",
        16,
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use wiremock::matchers::{header, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    #[tokio::test]
    async fn probe_openai_compativel_com_mock() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/models"))
            .and(header("authorization", "Bearer test-key-123456"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "data": [{"id": "gpt-4o"}, {"id": "gpt-4o-mini"}]
            })))
            .mount(&server)
            .await;

        // Usa o parser e o seletor com a URL do mock, sem chamar a internet.
        let client = reqwest::Client::new();
        let url = format!("{}/models", server.uri());
        let resp = client.get(url).bearer_auth("test-key-123456").send().await.unwrap();
        assert!(resp.status().is_success());
        let body = resp.text().await.unwrap();
        let provider = providers::by_id("openai").unwrap();
        let models = parse_models(provider, &body);
        assert_eq!(providers::pick_model(&models, "x"), "gpt-4o-mini");
    }

    #[tokio::test]
    async fn teste_real_falha_quando_a_api_recusa() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/chat/completions"))
            .respond_with(ResponseTemplate::new(401).set_body_string("invalid api key"))
            .mount(&server)
            .await;

        let client = reqwest::Client::new();
        let url = format!("{}/chat/completions", server.uri());
        let resp = client
            .post(url)
            .bearer_auth("bad-key-xxxxxx")
            .json(&json!({"model":"x","messages":[]}))
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), 401);
        let body = resp.text().await.unwrap();
        let msg = http_error(reqwest::StatusCode::UNAUTHORIZED, &body, "bad-key-xxxxxx");
        assert!(msg.contains("recusou"));
        assert!(!msg.contains("bad-key-xxxxxx"));
        assert!(!msg.contains("{"));
    }

    #[tokio::test]
    async fn chave_no_erro_upstream_nao_aparece_no_resultado() {
        let server = MockServer::start().await;
        let key = "sk-proj-FULLSECRETKEYVALUE1234567890abcd";
        Mock::given(method("POST"))
            .and(path("/chat/completions"))
            .respond_with(ResponseTemplate::new(401).set_body_json(json!({
                "error": {
                    "message": format!("Incorrect API key provided: {key}. You can find your API key at https://platform.openai.com/account/api-keys."),
                    "type": "invalid_request_error",
                    "code": "invalid_api_key"
                }
            })))
            .mount(&server)
            .await;

        let client = reqwest::Client::new();
        let url = format!("{}/chat/completions", server.uri());
        let resp = client
            .post(url)
            .bearer_auth(key)
            .json(&json!({"model":"gpt-4o-mini","messages":[{"role":"user","content":"ok"}]}))
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), 401);
        let body = resp.text().await.unwrap();
        assert!(body.contains(key), "o mock precisa ecoar a chave para o teste valer");

        let shown = http_error(reqwest::StatusCode::UNAUTHORIZED, &body, key);
        assert!(!shown.contains(key), "a chave vazou no texto da interface: {shown}");
        assert!(!shown.contains("FULLSECRETKEYVALUE"), "um trecho da chave vazou: {shown}");
        assert!(shown.contains("recusou") || shown.contains("[chave]"), "{shown}");
    }

    #[test]
    fn parse_gemini_models() {
        let provider = providers::by_id("google").unwrap();
        let body = r#"{"models":[{"name":"models/gemini-2.0-flash","supportedGenerationMethods":["generateContent"]},{"name":"models/embedding-001","supportedGenerationMethods":["embedContent"]}]}"#;
        let models = parse_models(provider, body);
        assert_eq!(models, vec!["gemini-2.0-flash"]);
    }

    #[tokio::test]
    async fn probe_real_openai_recusa_chave_falsa() {
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(20))
            .build()
            .unwrap();
        let fake = "sk-ias-nexus-fake-key-not-valid-0001";
        let result = probe_one(&client, "openai", fake).await;
        assert!(!result.ok, "uma chave falsa não pode passar no probe real");
        let err = result.error.unwrap_or_default();
        assert!(!err.contains(fake), "o erro não pode vazar a chave");
        assert!(
            err.contains("recusou") || err.contains("401") || err.contains("403") || err.contains("API"),
            "erro inesperado: {err}"
        );
    }
}
